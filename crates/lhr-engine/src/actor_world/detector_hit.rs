//! Detector collision storage belongs to the actor. GameCollision stores only
//! references to those entries, shared with the other dynamic object queries.
#![forbid(unsafe_code)]

use super::{
    door_game_init::inline_magnitude, live_frame_key, ActorReferenceId, ActorWorld, DetectorState,
    FrameReferenceId, ACTSTATE_ACTIVE, ACTSTATE_INACTIVE,
};
use crate::frame_lookup::{enum_subtree, ENUM_OK, MAX_LOOKUP_VISITS};
use crate::frame_transform::{FrameKey, FrameKind};
use crate::game_collision::{
    DynamicCollisionKey, DynamicCollisionMatrix, DynamicCollisionObject, GameCollision,
    DYNCOLLF_TRIGGER, DYNCOLLF_UPPER, DYNCOLL_OBB,
};
use crate::model_loading::ModelArena;
use crate::native_precision::{add, mul, sub};
use crate::native_transform::SMatrix;
use crate::original_program::{RuntimeStage, EVENT_DETECTOR_HIT};

#[derive(Debug)]
struct DetectorCollision {
    object: DynamicCollisionObject,
    matrix: SMatrix,
    inverse: SMatrix,
}

#[derive(Debug, Default)]
pub(super) struct DetectorCollisions {
    entries: Vec<DetectorCollision>,
    // Keep an interrupted prefix for teardown, never for a later shot.
    complete: bool,
    // A projectile selected before a hit or an erase must not hit a later
    // registration reusing the same slot of this same actor incarnation.
    generation: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DetectorHit {
    key: DynamicCollisionKey,
    generation: u64,
    pub(crate) frame: FrameReferenceId,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DetectorHitSource {
    Projectile,
    Explosion,
}

impl DetectorHit {
    // A rescan may choose another collision of the same live registration.
    // A new wait or actor incarnation in the old slot is a different target.
    pub(crate) fn replaces(self, previous: Self) -> bool {
        self.actor().identity() == previous.actor().identity()
            && (self.actor() != previous.actor()
                || self.frame != previous.frame
                || self.generation != previous.generation)
    }

    pub(crate) fn actor(self) -> ActorReferenceId {
        let DynamicCollisionKey::Actor { actor, .. } = self.key else {
            unreachable!("detector_hit_target only accepts actor collisions")
        };
        actor
    }
}

impl DetectorState {
    pub fn collision_count(&self) -> usize {
        self.hit_collisions.entries.len()
    }

    fn ready_for_hit(&self, actor: ActorReferenceId) -> bool {
        self.program()
            .filter(|program| program.owner() == Some(actor))
            .and_then(|program| program.runtime())
            .is_some_and(|runtime| runtime.stage == RuntimeStage::Ready)
    }
}

impl DetectorCollisions {
    pub(super) fn object(&self, index: usize) -> Option<&DynamicCollisionObject> {
        self.entries.get(index).map(|entry| &entry.object)
    }

    pub(super) fn matrix(
        &self,
        index: usize,
        generation: u64,
        inverse: bool,
    ) -> Result<[f32; 16], String> {
        if self.generation != generation || !self.complete {
            return Err("expired or interrupted detector collision matrix".into());
        }
        let entry = self
            .entries
            .get(index)
            .ok_or("missing detector collision matrix")?;
        Ok(if inverse { entry.inverse } else { entry.matrix }.elements)
    }

    // mafia-re 2a0d9f5 game/actors/C_detector.cpp:228-275,293-326.
    // The box is scaled once. Its initial matrix contains only the world
    // rotation and translation, even for a detector which will later move.
    fn insert(
        &mut self,
        arena: &mut ModelArena,
        game: &mut GameCollision,
        actor: ActorReferenceId,
        root: FrameReferenceId,
        frame: FrameKey,
        child: bool,
    ) -> Result<(), String> {
        let bbox = if child || arena.state(frame).map_err(frame_error)?.kind == FrameKind::Dummy {
            arena.dummy_bound_box(frame).map_err(frame_error)?
        } else {
            arena.hr_bound_volume(frame).map_err(frame_error)?.bbox
        };
        let index = self.entries.len();
        let key = DynamicCollisionKey::Actor {
            actor,
            slot: u32::try_from(index).map_err(|_| "too many detector collisions")?,
        };
        let mut object = DynamicCollisionObject::zeroed(key);
        object.kind = DYNCOLL_OBB;
        object.flags = DYNCOLLF_TRIGGER;
        if child {
            // The dummy's origin, even when the box is off center. The PC
            // halves the length here, versus halving each extent below.
            let radius = mul(inline_magnitude(extent(bbox)), 0.5);
            object.sphere_radius = mul(radius, scale(arena, frame)?[1]);
            object.sphere_pos = arena.frame_world_position(frame).map_err(frame_error)?;
        } else {
            object.flags |= DYNCOLLF_UPPER;
            set_hierarchy_sphere(&mut object, arena, frame, bbox)?;
        }
        let scale = scale(arena, frame)?;
        object.bbox = bbox.map(|corner| std::array::from_fn(|i| mul(corner[i], scale[i])));
        let mut matrix = arena
            .graph
            .frame_world_rotation(frame)
            .map_err(frame_error)?
            .rotation_matrix();
        matrix.elements[12..15]
            .copy_from_slice(&arena.frame_world_position(frame).map_err(frame_error)?);
        let (inverse, _) = matrix.inverse().map_err(frame_error)?;
        let reference = |inverse| DynamicCollisionMatrix::DetectorMatrix {
            actor,
            index,
            generation: self.generation,
            inverse,
        };
        object.matrix = Some(reference(false));
        object.inv_matrix = Some(reference(true));
        object.frame = Some(root);
        object.owner = Some(actor);
        game.dyn_insert(&mut object).map_err(frame_error)?;
        self.entries.push(DetectorCollision {
            object,
            matrix,
            inverse,
        });
        Ok(())
    }

    // mafia-re 2a0d9f5 game/actors/C_detector.cpp:293-326, GAME 0x433670.
    fn cb_dummy_create(
        &mut self,
        arena: &mut ModelArena,
        game: &mut GameCollision,
        actor: ActorReferenceId,
        root: FrameReferenceId,
        frame: FrameKey,
    ) -> Result<(), String> {
        if is_collision_dummy(arena, frame)? {
            self.insert(arena, game, actor, root, frame, true)?;
        }
        Ok(())
    }
}

fn frame_error(error: impl std::fmt::Debug) -> String {
    format!("detector collision: {error:?}")
}

fn scale(arena: &mut ModelArena, frame: FrameKey) -> Result<[f32; 3], String> {
    arena.graph.frame_world_scale(frame).map_err(frame_error)
}

fn extent([min, max]: [[f32; 3]; 2]) -> [f32; 3] {
    std::array::from_fn(|axis| sub(max[axis], min[axis]))
}

// PC24/RN. GAME 0x432e59, 0x4331f7 and 0x4336eb sum squares in Z,Y,X
// order with the same tiny/unit gates as the shared door magnitude helper.
fn set_hierarchy_sphere(
    object: &mut DynamicCollisionObject,
    arena: &mut ModelArena,
    frame: FrameKey,
    bbox: [[f32; 3]; 2],
) -> Result<(), String> {
    let half = extent(bbox).map(|lane| mul(lane, 0.5));
    let radius = mul(inline_magnitude(half), scale(arena, frame)?[1]);
    object.sphere_pos = std::array::from_fn(|i| add(half[i], bbox[0][i]));
    object.sphere_pos = arena
        .world_matrix(frame)
        .map_err(frame_error)?
        .try_transform_point(object.sphere_pos)
        .map_err(frame_error)?;
    object.sphere_radius = radius;
    Ok(())
}

fn is_collision_dummy(arena: &ModelArena, frame: FrameKey) -> Result<bool, String> {
    Ok(arena
        .frame_property_or_empty(frame)
        .map_err(frame_error)?
        .starts_with(b"DYNB"))
}

// EnumFrames visits descendants, excluding the root. The detector callbacks
// do not change links. Keep only the keys, reading bounds at insertion time.
fn dummies(arena: &ModelArena, root: FrameKey) -> Result<Vec<FrameKey>, String> {
    let mut keys = Vec::new();
    enum_subtree(
        arena,
        root,
        &mut |key| {
            if key != root {
                keys.push(key);
            }
            ENUM_OK
        },
        0x20,
        None,
        MAX_LOOKUP_VISITS,
    )
    .map_err(frame_error)?;
    Ok(keys)
}

impl ActorWorld {
    // mafia-re 2a0d9f5 game/actors/C_detector.cpp:228-287.
    pub(crate) fn detector_create_colls(
        &mut self,
        arena: &mut ModelArena,
        game: &mut GameCollision,
        actor: ActorReferenceId,
        dynamic: bool,
    ) -> Result<(), String> {
        let index = self.ready(actor).map_err(frame_error)?;
        let entry = &mut self.actors[index];
        let reference = entry.state.frame.ok_or("detector has no frame")?;
        let frame = live_frame_key(arena, reference)?;
        let detector = entry.detector.as_mut().ok_or("missing detector owner")?;
        let storage = &mut detector.hit_collisions;
        if !storage.entries.is_empty() {
            return Err("detector collisions still registered".into());
        }
        storage.complete = false;
        let mut count = 0;
        if !dynamic {
            for key in dummies(arena, frame)? {
                if is_collision_dummy(arena, key)? {
                    count += 1;
                }
            }
        }
        storage
            .entries
            .try_reserve_exact(count.max(1))
            .map_err(frame_error)?;
        storage.generation = storage
            .generation
            .checked_add(1)
            .ok_or("detector collision generation exhausted")?;
        if count == 0 {
            storage.insert(arena, game, actor, reference, frame, false)?;
        } else {
            for key in dummies(arena, frame)? {
                storage.cb_dummy_create(arena, game, actor, reference, key)?;
            }
        }
        storage.complete = true;
        Ok(())
    }

    // mafia-re 2a0d9f5 game/actors/C_detector.cpp:331-351. A failed removal
    // keeps the object and all earlier slots attached for explicit teardown.
    pub(crate) fn detector_erase_colls(
        &mut self,
        actor: ActorReferenceId,
        mut game: Option<&mut GameCollision>,
    ) -> Result<(), String> {
        let index = self.ready(actor).map_err(frame_error)?;
        let detector = self.actors[index]
            .detector
            .as_mut()
            .ok_or("missing detector owner")?;
        let entries = &mut detector.hit_collisions.entries;
        while let Some(last) = entries.last_mut() {
            let grid = game
                .as_deref_mut()
                .ok_or("detector collision owner unavailable")?;
            if last.object.in_cell() && grid.dynamic_cell(&last.object).is_none() {
                return Err("detector collision belongs to another grid".into());
            }
            grid.dyn_erase(&mut last.object).map_err(frame_error)?;
            detector.hit_collisions.complete = false;
            entries.pop();
        }
        *entries = Vec::new();
        detector.collisions = Default::default();
        Ok(())
    }

    pub(crate) fn release_detector_collisions(
        &mut self,
        game: &mut GameCollision,
    ) -> Result<(), String> {
        for i in 0..self.actors.len() {
            let entry = &self.actors[i];
            let Some(detector) = &entry.detector else {
                continue;
            };
            if detector.collision_count() != 0 {
                if detector
                    .program()
                    .is_none_or(|program| program.runtime().is_some())
                {
                    return Err("detector collision still has a live or detached program".into());
                }
                self.detector_erase_colls(entry.lifetime.reference(), Some(game))?;
            }
        }
        Ok(())
    }

    // mafia-re 2a0d9f5 game/actors/C_detector.cpp:177-198, GAME 0x432db0.
    // Update uses GetHRBoundVolume even for dummy roots. Only the sphere
    // and the matrix pair are replaced, leaving the creation-time box alone.
    pub(crate) fn detector_update(
        &mut self,
        arena: &mut ModelArena,
        game: &mut GameCollision,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        let index = self.ready(actor).map_err(frame_error)?;
        let entry = &mut self.actors[index];
        let detector = entry.detector.as_mut().ok_or("missing detector owner")?;
        if !detector.dyn_colls || detector.collision_count() == 0 {
            return Ok(());
        }
        if !detector.hit_collisions.complete {
            return Err("detector collision update was interrupted".into());
        }
        detector.hit_collisions.complete = false;
        for slot in detector.hit_collisions.entries.iter_mut().rev() {
            let reference = entry.state.frame.ok_or("detector has no frame")?;
            if slot.object.frame != Some(reference) {
                return Err("detector frame changed while armed".into());
            }
            let frame = live_frame_key(arena, reference)?;
            let bbox = arena.hr_bound_volume(frame).map_err(frame_error)?.bbox;
            set_hierarchy_sphere(&mut slot.object, arena, frame, bbox)?;
            slot.matrix = arena.world_matrix(frame).map_err(frame_error)?;
            slot.inverse = slot.matrix;
            slot.inverse = slot.inverse.inverse().map_err(frame_error)?.0;
            // GAME 0x5c3ac0, mafia-re 2a0d9f5 game/collision/g_c_glob.cpp:395
            // (90.54%, REA ev_64e852cc03d600cf1138b93017893a475075c1da93bd1405c4d89a49dd18251b).
            // A missing grid normally means no update. A live cell in that
            // case belongs to a different host owner, which cannot be moved.
            if slot.object.in_cell() && game.dynamic_grid().is_none() {
                return Err("detector collision belongs to another grid".into());
            }
            game.dyn_update(&mut slot.object).map_err(frame_error)?;
        }
        detector.hit_collisions.complete = true;
        Ok(())
    }

    pub(crate) fn detector_hit_parked(&self, actor: ActorReferenceId) -> bool {
        self.detector(actor).is_ok_and(|detector| {
            detector.wait_for_hit
                && detector.hit_collisions.complete
                && detector.ready_for_hit(actor)
                && self
                    .state(actor)
                    .is_ok_and(|base| base.act_state() == ACTSTATE_INACTIVE)
        })
    }

    pub(crate) fn detector_hit_target(&self, key: DynamicCollisionKey) -> Option<DetectorHit> {
        let DynamicCollisionKey::Actor { actor, slot } = key else {
            return None;
        };
        let entry = &self.actors[self.ready(actor).ok()?];
        let detector = entry.detector.as_ref()?;
        let storage = &detector.hit_collisions;
        let object = storage.object(slot as usize)?;
        if !storage.complete
            || object.frame != entry.state.frame
            || !detector.ready_for_hit(actor)
            || !(detector.wait_for_hit || detector.dyn_colls)
        {
            return None;
        }
        Some(DetectorHit {
            key,
            generation: storage.generation,
            frame: object.frame?,
        })
    }

    pub(crate) fn detector_hit(
        &mut self,
        arena: &ModelArena,
        game: &mut GameCollision,
        hit: DetectorHit,
        changed: &mut bool,
    ) -> Result<bool, String> {
        if self.detector_hit_target(hit.key) != Some(hit) {
            return Ok(false);
        }
        self.commit_detector_hit(arena, game, hit, changed, DetectorHitSource::Projectile)
    }

    // mafia-re 2a0d9f5 game/mission/game.cpp:3168-3200,3267-3295.
    // NewExplosion selects an actor, even when DynInsert found no grid.
    // Use the first owned registration once for the whole detector.
    pub(crate) fn detector_explosion_hit(
        &mut self,
        arena: &ModelArena,
        game: &mut GameCollision,
        actor: ActorReferenceId,
        changed: &mut bool,
    ) -> Result<bool, String> {
        let key = DynamicCollisionKey::Actor { actor, slot: 0 };
        let Some(hit) = self.detector_hit_target(key) else {
            return Ok(false);
        };
        self.commit_detector_hit(arena, game, hit, changed, DetectorHitSource::Explosion)
    }

    // mafia-re 2a0d9f5 game/actors/C_detector.cpp:203-221, GAME 0x433020.
    fn commit_detector_hit(
        &mut self,
        arena: &ModelArena,
        game: &mut GameCollision,
        hit: DetectorHit,
        changed: &mut bool,
        source: DetectorHitSource,
    ) -> Result<bool, String> {
        let actor = hit.actor();
        let index = self.ready(actor).map_err(frame_error)?;
        self.guard_program_dispatch(actor).map_err(frame_error)?;
        let object = self
            .resolve_dynamic_collision_object(hit.key)
            .ok_or("missing detector collision")?;
        // A selected projectile must still be in the selecting grid.
        // A direct actor hit can have no cell, but never a foreign one.
        if (source == DetectorHitSource::Projectile || object.in_cell())
            && !game
                .dynamic_cell(object)
                .is_some_and(|cell| cell.objects.contains(&hit.key))
        {
            return Err("detector hit outside its registered grid".into());
        }
        live_frame_key(arena, hit.frame)?;
        let entry = &mut self.actors[index];
        let detector = entry.detector.as_mut().ok_or("missing detector owner")?;
        if detector.wait_for_hit {
            let program = detector
                .program
                .as_mut()
                .ok_or("detector program unavailable")?;
            let runtime = program.runtime().ok_or("detector runtime unavailable")?;
            if runtime
                .instructions
                .active()
                .get(runtime.fields.program_counter() as usize)
                .is_some_and(|instruction| instruction.opcode == 33)
            {
                program.next_detector_command();
            }
            detector.wait_for_hit = false;
            entry
                .state
                .set_act_state(ACTSTATE_ACTIVE, Some(changed))
                .map_err(frame_error)?;
            self.detector_erase_colls(actor, Some(game))?;
            return Ok(true);
        }
        if detector.dyn_colls {
            // An absent or already busy event still consumes the shot.
            self.program_set_event(actor, EVENT_DETECTOR_HIT, Some(changed))
                .map_err(frame_error)?;
            return Ok(true);
        }
        Ok(false)
    }
}
