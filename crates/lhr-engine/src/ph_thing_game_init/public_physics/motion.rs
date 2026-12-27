//! Box-only AI and frame publication for scene and temporary C_PhThings. The
//! actor, including its collision descriptor, stays in ActorWorld throughout
//! each query. The only saved pose is MoveBox's own contact rollback.
#![forbid(unsafe_code)]

use super::*;
use crate::collision_query::{CollisionLineOutputs, CollisionLineRequest, CollisionTraversalState};
use crate::game_collision::{SessionLineHitTarget, DYNCOLLF_UPPER};
use crate::native_precision::{add, mul, sub};
use crate::native_transform::SMatrix;
use crate::ph_thing_response::live::{BoxContact, BoxPose};
use crate::ph_thing_response::{ph_thing_norm_squared, ph_thing_wide_div};
use crate::ph_thing_state::{SurroundingActor, PHTHING_BOX, PHTHING_BOX_POINTS};
use crate::ph_thing_update::length_at_least;

struct Contact {
    geometry: BoxContact,
    owner: Option<ActorReferenceId>,
}

struct BoxTick<'a> {
    world: &'a mut ActorWorld,
    arena: &'a mut ModelArena,
    collision: &'a mut GameCollision,
    frame: FrameKey,
    index: usize,
}

impl ActorWorld {
    pub(crate) fn invalidate_weapon_links(
        &mut self,
        weapon: ActorReferenceId,
    ) -> Result<(), String> {
        self.invalidate_temporary_links(weapon, None)
    }

    // mafia-re 2a0d9f5 game/mission/game.cpp:2536-2554,4380-4417 (InvalidateActor
    // 80.82%, GAME 0x5afe40, REA/Ghidra 0x5afe77..0x5aff5c,
    // ev_e9582437be6994b9303fb561876a1693840196452c3d5544531fc29e327e17a9).
    // Only live actor links. Other AI, sound, shot and event owners are
    // outside this binding.
    pub(crate) fn invalidate_temporary_links(
        &mut self,
        target: ActorReferenceId,
        mut registers: Option<crate::original_program::ProgramActorRegisters<'_>>,
    ) -> Result<(), String> {
        // Global slots can swap on removal, while ActorWorld slots are
        // stable throughout this walk. Resolve their scoped identities
        // once to keep repeated evictions linear in the mission size.
        let slots: std::collections::HashMap<_, _> = self
            .actors
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.phase != ActorPhase::Dead)
            .map(|(index, entry)| (entry.lifetime.reference(), index))
            .collect();
        for actor in self.static_actors.values.iter().rev().flatten() {
            let &i = slots
                .get(actor)
                .ok_or_else(|| format!("stale temporary actor reference holder: {actor:?}"))?;
            let owner = &mut self.actors[i];
            let program = if let Some(detector) = &mut owner.detector {
                Some(&mut detector.program)
            } else {
                owner.entity.as_mut().map(|entity| &mut entity.program)
            };
            if let Some(program) = program {
                // Invalidate the executing program at its slot in the
                // global walk, before it can read a register again.
                match (program.as_mut(), owner.program_dispatch_leased) {
                    (Some(program), false) => program.invalidate_actor_reg(target),
                    (None, true) => registers
                        .take()
                        .ok_or("missing leased program during actor invalidation")?
                        .invalidate(target),
                    _ => return Err("unavailable program during actor invalidation".into()),
                }
            }
            if let (ActorVtable::Entity | ActorVtable::Player, Some(human)) =
                (owner.state.vtable, &mut owner.human)
            {
                if owner.entity.is_some() {
                    human.runtime.move_coll = 0;
                }
                if human.runtime.killer == Some(target) {
                    human.runtime.killer = None;
                }
                if human.car() == Some(target) {
                    human.set_car(None);
                }
                if human.using_car() == Some(target) {
                    human.set_using_car(None);
                }
            }
            // mafia-re 2a0d9f5 game/actors/C_PhThings.cpp:996-1006.
            if let Some(physics) = owner.physical_thing_mut() {
                let contacts = &mut physics.surrounding;
                for index in (0..contacts.len()).rev() {
                    if contacts[index].actor == target {
                        contacts.swap_remove(index);
                    }
                }
            }
        }
        Ok(())
    }

    // LoadData alone has no live box. GameInit selects the shape and
    // binds the collision owner. Wheels have a separate MoveWheel path.
    // mafia-re 2a0d9f5 game/actors/C_box_new.cpp:46-74,
    // game/actors/C_PhThings.cpp:170-212.
    pub(crate) fn active_scene_boxes(&self) -> Vec<ActorReferenceId> {
        self.actors
            .iter()
            .filter_map(|entry| {
                let body = &entry.box_new.as_ref()?.thing;
                let actor = entry.lifetime.reference();
                (entry.phase == ActorPhase::Ready
                    && entry.state.act_state() == ACTSTATE_ACTIVE
                    && body.thing_type == PHTHING_BOX
                    && body.coll.owner == Some(actor))
                .then_some(actor)
            })
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn tick_box_physics(
        &mut self,
        arena: &mut ModelArena,
        scene: SceneKey,
        collision: &mut GameCollision,
        actor: ActorReferenceId,
        dt_ms: u32,
        changed: &mut bool,
        mut impact: impl FnMut(&mut ModelArena, &mut PhThingState, u32) -> Result<(), String>,
    ) -> Result<(), String> {
        let index = self
            .index(actor)
            .map_err(|e| arena_error("C_PhThing actor", e))?;
        if self.actors[index].state.act_state() != ACTSTATE_ACTIVE {
            return Ok(());
        }
        let frame = match self.actors[index].state.vtable {
            ActorVtable::BoxNew => self.box_frame_key(arena, actor)?,
            _ => self.public_physics_frame(arena, actor)?,
        };
        let mut tick = BoxTick {
            world: self,
            arena,
            collision,
            frame,
            index,
        };
        tick.advance(dt_ms)?;
        tick.update(scene, actor, dt_ms.min(83), changed, &mut impact)
    }
}

impl BoxTick<'_> {
    // The actor and frame lifetimes are checked on entry. The geometry
    // callbacks cannot create, destroy, reorder or rebind actors.
    fn body(&self) -> &PhThingState {
        self.world.actors[self.index].physical_thing().unwrap()
    }

    fn parts(&mut self) -> (&mut BaseActorState, &mut PhThingState) {
        self.world.actors[self.index].physical_parts_mut().unwrap()
    }

    fn matrix(&mut self) -> Result<SMatrix, String> {
        self.arena
            .world_matrix(self.frame)
            .map_err(|e| arena_error("C_PhThing GetMatrix", e))
    }

    fn actor_position(&mut self, other: ActorReferenceId) -> Result<[f32; 3], String> {
        let actor = self
            .world
            .state(other)
            .map_err(|e| arena_error("contact actor", e))?;
        let Some(reference) = actor.frame else {
            return Ok(actor.pos());
        };
        let key = live_frame_key(self.arena, reference)?;
        self.arena
            .frame_world_position(key)
            .map_err(|e| arena_error("contact GetWorldPos", e))
    }

    // mafia-re 2a0d9f5 game/actors/C_PhThings.cpp:170-212. Box construction
    // fixes a positive maximum step. Refuse corruption before iterating it.
    fn advance(&mut self, dt_ms: u32) -> Result<(), String> {
        let body = self.parts().1;
        if body.rest_time > body.rest_limit || body.still_time > 4000 {
            return Ok(());
        }
        body.time_scale = if dt_ms > 83 {
            ph_thing_wide_div(83.0, f64::from(dt_ms)) as f32
        } else {
            1.0
        };
        if dt_ms == 0 {
            return Ok(());
        }
        if body.thing_type != PHTHING_BOX || !body.max_step.is_finite() || body.max_step <= 0.0 {
            return Err("C_PhThing MoveBox requires an initialized box".into());
        }
        let dt = mul(dt_ms.min(83) as f32, 0.001);
        let (count, step) = if dt > body.max_step {
            let quotient = ph_thing_wide_div(f64::from(dt), f64::from(body.max_step));
            crate::native_precision::record_precision(quotient.trunc() != quotient);
            let count = (quotient as i32)
                .checked_add(1)
                .ok_or("C_PhThing step count")?;
            (
                count,
                ph_thing_wide_div(f64::from(dt), f64::from(count)) as f32,
            )
        } else {
            (1, dt)
        };
        for _ in 0..count {
            self.step(step)?;
        }
        Ok(())
    }

    fn move_frame(&mut self, dt: f32) -> Result<(), String> {
        let (base, body) = self.parts();
        body.move_box_pose(base, dt)?;
        let (pos, dir, up) = (base.pos(), base.dir(), body.dir_y);
        self.arena
            .set_frame_position(self.frame, pos)
            .map_err(|e| arena_error("MoveCount SetPos", e))?;
        self.arena
            .graph
            .set_frame_dir1(self.frame, dir, up)
            .map_err(|e| arena_error("MoveCount SetDir1", e))
    }

    // mafia-re 2a0d9f5 game/actors/C_PhThings.cpp:544-684, checked against
    // REA ev_6bc0017171c4d0438558c5f97ccd58a78d090bedeb6dbd1af849b0202a1c8581.
    // Test from the *old* centre to the predicted corners, then process
    // contacts in descending order, recomputing velocity for each contact.
    fn step(&mut self, dt: f32) -> Result<(), String> {
        let (base, body) = self.parts();
        body.test_all_points = u8::from(body.test_all_points == 0);
        body.gravity_step(dt)?;
        let old_center = body.center;
        let prior = BoxPose::save(base, body);
        self.move_frame(dt)?;
        let predicted = self.matrix()?;
        let (base, body) = self.parts();
        body.center = if body.has_center_offset != 0 {
            predicted
                .try_transform_point(body.center_offset)
                .map_err(|e| arena_error("MoveBox centre", e))?
        } else {
            base.pos()
        };
        let speed_squared = ph_thing_norm_squared(body.velocity, [0, 1, 2])?.value();
        if speed_squared < 1.0 {
            body.test_all_points = 1;
        }
        body.contact_mask = 0;
        let mut contacts: [Option<Contact>; PHTHING_BOX_POINTS] = std::array::from_fn(|_| None);
        for index in (0..PHTHING_BOX_POINTS).rev() {
            contacts[index] = self.probe(old_center, predicted, index)?;
        }
        let mut push = [0.0; 3];
        if self.body().contact_mask != 0 {
            let mut rollback = (speed_squared > f64::from(0.6f32)).then_some(prior);
            let mut responded = false;
            for (index, contact) in contacts.iter().enumerate().rev() {
                let Some(contact) = contact else { continue };
                let (base, body) = self.parts();
                if body.approaching(&contact.geometry)? {
                    if let Some(pose) = rollback.take() {
                        pose.restore(base, body);
                    }
                    body.respond_to_box_contact(&contact.geometry, index)?;
                    responded = true;
                }
                if let Some(actor) = contact.owner {
                    self.remember(actor)?;
                }
            }
            if responded {
                self.move_frame(dt)?;
            }
            let matrix = self.matrix()?;
            let body = self.parts().1;
            for (index, contact) in contacts.iter().enumerate().rev() {
                let Some(contact) = contact else { continue };
                let point = matrix
                    .try_transform_point(body.box_points[index])
                    .map_err(|e| arena_error("MoveBox corrected point", e))?;
                contact.geometry.correct(
                    point,
                    &mut body.contact_dist,
                    contact.owner.is_none().then_some(&mut push),
                )?;
            }
        }
        let (base, _) = self.parts();
        let position = base.pos();
        let corrected = [0, 1, 2].map(|i| add(position[i], push[i]));
        base.set_pos(corrected);
        self.arena
            .set_frame_position(self.frame, corrected)
            .map_err(|e| arena_error("MoveBox SetPos", e))?;
        self.arena
            .update_frame(self.frame)
            .map_err(|e| arena_error("MoveBox Update", e))?;
        let matrix = self.matrix()?;
        let body = self.parts().1;
        // The intermediate matrices follow the frame, but the normalized
        // axes produced by MoveCount survive until UpdateImportantVariables.
        body.refresh_box_matrices(matrix)?;
        body.place_center(corrected);
        Ok(())
    }

    fn probe(
        &mut self,
        origin: [f32; 3],
        matrix: SMatrix,
        index: usize,
    ) -> Result<Option<Contact>, String> {
        let body = self.body();
        let point = matrix
            .try_transform_point(body.box_points[index])
            .map_err(|e| arena_error("MoveBox corner", e))?;
        let Some(delta) = body.box_ray(origin, point, body.test_all_points != 0)? else {
            return Ok(None);
        };
        let key = body.coll.key();
        let request = CollisionLineRequest {
            origin,
            delta,
            selector: DYNCOLLF_UPPER as i32,
            reject_mask: 0,
        };
        let mut outputs = CollisionLineOutputs {
            point: Some([0.0; 3]),
            normal: Some([0.0; 3]),
        };
        let mut resolver = ActorCollisionResolver {
            world: self.world,
            arena: self.arena,
        };
        self.collision.dyn_set_next_coll_owner(Some(key), 0);
        let result = self.collision.test_line_v(
            &request,
            &mut outputs,
            &mut CollisionTraversalState::default(),
            &mut resolver,
        );
        self.collision.dyn_set_next_coll_owner(None, 0);
        let Some(hit) = result.map_err(|e| arena_error("MoveBox TestLineV", e))? else {
            return Ok(None);
        };
        let normal = outputs.normal.ok_or("MoveBox missing hit normal")?;
        self.parts().1.contact_normal = normal;
        // mafia-re 2a0d9f5 game/actors/C_PhThings.cpp:1009-1015.
        let material = u16::from(self.collision.hit_material(hit));
        if material == crate::ph_things_wagon_seats::MAT_WATER_DEATH {
            return Ok(None);
        }
        let owner = match hit.target {
            SessionLineHitTarget::Dynamic(key) => {
                self.world
                    .resolve_dynamic_collision_object(key)
                    .ok_or("MoveBox dynamic descriptor vanished")?
                    .owner
            }
            SessionLineHitTarget::Static(_) => None,
        };
        let owner = match owner {
            Some(actor)
                if self
                    .world
                    .actor_type_word(actor)
                    .map_err(|e| arena_error("CollisionFilter", e))?
                    == ACTOR_CAR =>
            {
                None
            }
            other => other,
        };
        let geometry = BoxContact {
            point,
            normal,
            hit: outputs.point.ok_or("MoveBox missing hit point")?,
        };
        let body = self.parts().1;
        body.contact_materials[index] = material;
        if !geometry.penetrates(&mut body.contact_dist)? {
            return Ok(None);
        }
        body.contact_mask |= 1 << index;
        Ok(Some(Contact { geometry, owner }))
    }

    fn remember(&mut self, actor: ActorReferenceId) -> Result<(), String> {
        let nearby = &mut self.parts().1.surrounding;
        if let Some(known) = nearby.iter_mut().rev().find(|row| row.actor == actor) {
            known.remaining_ms = 1000;
        } else {
            let position = self.actor_position(actor)?;
            self.parts().1.surrounding.push(SurroundingActor {
                actor,
                position,
                remaining_ms: 1000,
            });
        }
        Ok(())
    }

    // mafia-re 2a0d9f5 game/actors/C_PhThings.cpp:217-272,298-300,1019-1036.
    // REA ev_437de25ed88ea8bcd4cf26a4cbb757a8e071b23a4cb06b1c33f92fc66dda30ca.
    fn update(
        &mut self,
        scene: SceneKey,
        actor: ActorReferenceId,
        ms: u32,
        changed: &mut bool,
        impact: &mut impl FnMut(&mut ModelArena, &mut PhThingState, u32) -> Result<(), String>,
    ) -> Result<(), String> {
        if ms == 0 {
            return Ok(());
        }
        if !self.world.actors[self.index].state.is_net_direct() {
            if self.at_rest(ms)? {
                self.world
                    .set_actor_act_state(actor, ACTSTATE_INACTIVE, Some(&mut *changed))
                    .map_err(|e| arena_error("C_PhThing sleep", e))?;
            }
            if self.body().velocity[1] < -85.0 {
                self.world
                    .set_actor_act_state(actor, ACTSTATE_NONE, Some(changed))
                    .map_err(|e| arena_error("C_PhThing fall", e))?;
            }
        }
        self.arena
            .update_frame(self.frame)
            .map_err(|e| arena_error("C_PhThing Update", e))?;
        self.arena
            .scene_set_frame_sector(scene, self.frame)
            .map_err(|e| arena_error("C_PhThing SetFrameSector", e))?;
        let matrix = self.matrix()?;
        let pos = self
            .arena
            .frame_world_position(self.frame)
            .map_err(|e| arena_error("C_PhThing GetWorldPos", e))?;
        let (base, body) = self.world.actors[self.index].physical_parts_mut().unwrap();
        let dir = body.take_world_matrix(matrix)?;
        body.place_center(pos);
        base.set_pos(pos);
        base.set_dir(dir);
        body.coll.sphere_pos = pos;
        self.collision
            .dyn_update(&mut body.coll)
            .map_err(|e| arena_error("C_PhThing DynUpdate", e))?;
        if body.hit_sound >= 0 && matches!(body.sound, PhThingSound::Frame(_)) {
            impact(self.arena, body, ms)?;
        }
        body.hit_impulse = 0.0;
        body.hit_index = 0;
        Ok(())
    }

    fn at_rest(&mut self, ms: u32) -> Result<bool, String> {
        let (base, body) = self.parts();
        let moving = |v, limit| {
            length_at_least::<()>(v, limit).map_err(|e| arena_error("C_PhThing speed", e))
        };
        body.rest_time = if moving(body.velocity, 0.3)? || moving(body.rot_velocity, 0.1)? {
            0.0
        } else {
            add(body.rest_time, mul(ms as f32, 0.001))
        };
        let position = base.pos();
        let delta = [0, 1, 2].map(|i| sub(position[i], body.rest_pos[i]));
        if ph_thing_norm_squared(delta, [1, 2, 0])?.value() >= f64::from(0.04f32) {
            body.rest_pos = position;
            body.still_time = 0;
        } else {
            body.still_time = body.still_time.wrapping_add(ms);
        }
        if body.rest_time <= body.rest_limit && body.still_time <= 4000 {
            body.surrounding.retain_mut(|entry| {
                entry.remaining_ms -= ms as i32;
                entry.remaining_ms >= 0
            });
            return Ok(false);
        }
        let count = body.surrounding.len();
        for i in (0..count).rev() {
            let row = &self.parts().1.surrounding[i];
            let (actor, old) = (row.actor, row.position);
            let now = self.actor_position(actor)?;
            let delta = [0, 1, 2].map(|i| sub(old[i], now[i]));
            if ph_thing_norm_squared(delta, [2, 1, 0])?.value() > f64::from(0.000016f32) {
                let position = self.actor_position(actor)?;
                let body = self.parts().1;
                body.surrounding[i].position = position;
                body.still_time = 0;
                body.rest_time = 0.0;
                break;
            }
        }
        Ok(count == 0)
    }
}
