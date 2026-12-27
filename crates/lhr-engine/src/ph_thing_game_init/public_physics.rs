//! Script-created C_public_physics and C_drop_in_weapon use the existing C_PhThing body.
//! Keep their frame retention separate from the C_actor own-frame flag.
#![forbid(unsafe_code)]

use super::*;
use crate::game_collision::DynamicCollisionKey;
use crate::ph_thing_state::{PhThingState, ThingBox};

#[path = "public_physics/motion.rs"]
mod motion;

#[derive(Clone, Copy)]
pub(crate) enum TemporaryBoxKind {
    Public,
    DroppedWeapon,
}

#[derive(Debug)]
pub(in crate::actor_world) struct PublicPhysics {
    thing: PhThingState,
    init_entered: bool,
    retained: Option<FrameReferenceId>,
}

impl OwnedActor {
    pub(in crate::actor_world) fn physical_thing(&self) -> Option<&PhThingState> {
        self.box_new
            .as_ref()
            .map(|bx| &bx.thing)
            .or_else(|| self.public_physics.as_ref().map(|physics| &physics.thing))
    }

    pub(in crate::actor_world) fn physical_thing_mut(&mut self) -> Option<&mut PhThingState> {
        self.physical_parts_mut().map(|(_, body)| body)
    }

    fn physical_parts_mut(&mut self) -> Option<(&mut BaseActorState, &mut PhThingState)> {
        let body = match &mut self.box_new {
            Some(bx) => &mut bx.thing,
            None => &mut self.public_physics.as_mut()?.thing,
        };
        Some((&mut self.state, body))
    }
}

impl ActorWorld {
    pub(crate) fn public_physics_actors(&self) -> Vec<ActorReferenceId> {
        self.actors
            .iter()
            .filter(|entry| {
                entry.phase != ActorPhase::Dead && entry.state.vtable == ActorVtable::PublicPhysics
            })
            .map(|entry| entry.lifetime.reference())
            .collect()
    }

    // mafia-re 2a0d9f5 game/actors/C_public_physics.cpp:13-16 and
    // game/actors/C_public_physics.h:9-14. The session's normal zero seed
    // policy applies only to constructor-unwritten allocation fields.
    pub(crate) fn construct_temporary_box(
        &mut self,
        identity: u32,
        seed: BaseActorSeed,
        kind: TemporaryBoxKind,
        heap: &mut impl ActorCollectionBackend,
    ) -> Result<ActorReferenceId, ActorCreationError> {
        let actor = self.construct_base(identity, seed, heap)?;
        let i = self.index(actor).expect("new public physics actor");
        let key = DynamicCollisionKey::Actor { actor, slot: 0 };
        let base = &mut self.actors[i];
        base.public_physics = Some(Box::new(PublicPhysics {
            thing: PhThingState::construct(&[0; 0x38c], key),
            init_entered: false,
            retained: None,
        }));
        // mafia-re 2a0d9f5 game/actors/C_drop_in_weapon.cpp:12-16,
        // game/actors/C_actor.h:56.
        (base.state.vtable, base.state.word_10) = match kind {
            TemporaryBoxKind::Public => (
                ActorVtable::PublicPhysics,
                crate::game_actors_misc::ACTOR_PUBLIC_PHYSICS,
            ),
            TemporaryBoxKind::DroppedWeapon => (
                ActorVtable::DropInWeapon,
                crate::game_mission_core::ACTOR_DROP_IN_WEAPON,
            ),
        };
        Ok(actor)
    }

    /// Borrow the actual temporary body identified by this actor lifetime.
    pub fn public_physics(&self, actor: ActorReferenceId) -> Result<&PhThingState, String> {
        let i = self
            .index(actor)
            .map_err(|e| arena_error("C_public_physics", e))?;
        self.actors[i]
            .public_physics
            .as_ref()
            .map(|physics| &physics.thing)
            .ok_or_else(|| "C_public_physics owner unavailable".into())
    }

    // FreeHand sets this after AddTemporaryActor, independently of
    // C_drop_in_weapon (mafia-re 2a0d9f5 game/actors/C_human.cpp:9698-9700).
    pub(crate) fn mark_dropped_hand_prop(&mut self, actor: ActorReferenceId) -> Result<(), String> {
        let i = self.index(actor).map_err(|e| arena_error("FreeHand", e))?;
        self.actors[i]
            .public_physics
            .as_mut()
            .ok_or("FreeHand physics owner unavailable")?
            .thing
            .coll
            .flags = crate::game_collision::DYNCOLLF_DROPPED;
        Ok(())
    }

    pub(super) fn public_physics_frame(
        &self,
        arena: &ModelArena,
        actor: ActorReferenceId,
    ) -> Result<FrameKey, String> {
        self.public_physics(actor)?;
        let frame = self
            .state(actor)
            .map_err(|e| arena_error("C_public_physics", e))?
            .frame
            .ok_or("C_public_physics has no frame")?;
        live_frame_key(arena, frame)
    }

    // Use the existing PC24 InitBox and GameInit implementations. Their REA
    // checks are recorded in ph_thing_state.rs and ph_thing_game_init.rs.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn init_temporary_box(
        &mut self,
        arena: &mut ModelArena,
        scene: SceneKey,
        actor: ActorReferenceId,
        params: ThingBox,
        drop_sound: Option<i32>,
        collision: &mut GameCollision,
        create_sound: &mut PhThingSoundCreator<'_>,
        changed: &mut bool,
    ) -> Result<(), String> {
        self.ph_thing_init(arena, actor)?;
        let key = self.public_physics_frame(arena, actor)?;
        let i = self
            .index(actor)
            .map_err(|e| arena_error("C_public_physics", e))?;
        let mut body = self.actors[i]
            .public_physics
            .take()
            .ok_or("C_public_physics detached")?;
        // As for C_box_new, keep the partially initialized body on the actor
        // on every returned error, including a failure after DynInsert.
        let result = (|| {
            if let Some(hit_sound) = drop_sound {
                body.thing.hit_sound = hit_sound;
            }
            body.thing.init_box(
                params,
                &mut || {
                    self.set_actor_act_state(actor, ACTSTATE_INACTIVE, Some(&mut *changed))
                        .map(|_| ())
                        .map_err(|e| arena_error("InitBox SetActState", e))
                },
                &mut || {
                    arena
                        .hr_bound_volume(key)
                        .map(|bound| bound.bbox)
                        .map_err(|e| arena_error("InitBox GetHRBoundVolume", e))
                },
            )?;
            body.init_entered = true;
            self.ph_thing_game_init(
                arena,
                scene,
                actor,
                key,
                &mut body.thing,
                collision,
                create_sound,
                changed,
            )?;
            if self.actors[i].state.vtable == ActorVtable::DropInWeapon {
                // mafia-re 2a0d9f5 game/actors/C_drop_in_weapon.cpp:109-125.
                // The new weapon already holds the model's creator reference.
                body.thing.coll.flags = crate::game_collision::DYNCOLLF_DROPPED;
                return Ok(());
            }
            // mafia-re 2a0d9f5 game/actors/C_public_physics.cpp:59-64.
            self.actors[i].state.set_not_saved(true);
            arena
                .retain(key)
                .map_err(|e| arena_error("C_public_physics frame retain", e))?;
            body.retained = Some(arena.lookup_reference(key));
            Ok(())
        })();
        self.actors[i].public_physics = Some(body);
        result
    }

    // mafia-re 2a0d9f5 game/actors/C_PhThings.cpp:981-993. An impulse
    // wakes the body even when InitBox and GameInit both put it at rest.
    // Transform the torque into body space for the diagonal inverse inertia.
    pub(crate) fn public_physics_impulse(
        &mut self,
        actor: ActorReferenceId,
        impulse: [f32; 3],
        point: [f32; 3],
        changed: &mut bool,
    ) -> Result<(), String> {
        self.public_physics(actor)?;
        self.apply_physical_impulse(actor, impulse, point, changed)
    }

    fn apply_physical_impulse(
        &mut self,
        actor: ActorReferenceId,
        impulse: [f32; 3],
        point: [f32; 3],
        changed: &mut bool,
    ) -> Result<(), String> {
        self.set_actor_act_state(actor, ACTSTATE_ACTIVE, Some(changed))
            .map_err(|e| arena_error("ExternalImpuls SetActState", e))?;
        let i = self
            .index(actor)
            .map_err(|e| arena_error("ExternalImpuls", e))?;
        let body = self.actors[i]
            .physical_thing_mut()
            .ok_or("ExternalImpuls body unavailable")?;
        body.still_time = 0;
        body.rest_time = 0.0;
        body.add_box_impulse(point, impulse).map_err(String::from)
    }

    // mafia-re 2a0d9f5 game/actors/C_box_new.cpp:168-172. A hit,
    // unlike a plain ExternalImpuls, also sets the box's hit marker.
    pub(crate) fn explosion_impulse(
        &mut self,
        actor: ActorReferenceId,
        impulse: [f32; 3],
        point: [f32; 3],
        changed: &mut bool,
    ) -> Result<(), String> {
        let i = self
            .index(actor)
            .map_err(|e| arena_error("C_PhThing::Hit", e))?;
        if let Some(bx) = self.actors[i].box_new.as_mut() {
            bx.hit = 1;
        } else if self.actors[i].state.vtable != ActorVtable::PublicPhysics {
            return Err("unsupported C_PhThing::Hit owner".into());
        }
        self.apply_physical_impulse(actor, impulse, point, changed)
    }

    // mafia-re 2a0d9f5 game/actors/C_public_physics.cpp:88-92,
    // game/actors/C_PhThings.cpp:158-165. Unpublished partial initializations
    // also pass through this terminal release, but own only the reached prefix.
    pub(crate) fn release_public_physics(
        &mut self,
        actor: ActorReferenceId,
        arena: &mut ModelArena,
        collision: &mut GameCollision,
    ) -> Result<(), String> {
        let i = self
            .index(actor)
            .map_err(|e| arena_error("C_public_physics", e))?;
        let body = self.actors[i]
            .public_physics
            .as_ref()
            .ok_or("missing public physics")?;
        if body.init_entered {
            if self.actors[i].state.vtable == ActorVtable::DropInWeapon {
                // mafia-re 2a0d9f5 game/actors/C_drop_in_weapon.cpp:131-139.
                // The base GameDone must restore the reached pose, even for
                // a frame being transferred to a stationary using object.
                let key = self.public_physics_frame(arena, actor)?;
                if let Some(saved) = &mut self.actors[i].state.saved_placement {
                    saved.pos = arena
                        .frame_local_position(key)
                        .map_err(|e| arena_error("weapon position", e))?;
                    saved.rot = arena
                        .graph
                        .frame_rotation(key)
                        .map_err(|e| arena_error("weapon rotation", e))?;
                    saved.parent = arena
                        .links(key)
                        .map_err(|e| arena_error("weapon parent", e))?
                        .parent
                        .map(|p| arena.lookup_reference(p));
                }
            }
            self.base_game_done(arena, actor)?;
            self.actors[i].public_physics.as_mut().unwrap().init_entered = false;
        }
        self.release_ph_thing_game_init(arena, collision, actor)?;
        let body = self.actors[i].public_physics.as_mut().unwrap();
        if let Some(frame) = body.retained {
            let key = live_frame_key(arena, frame)?;
            arena
                .release(key)
                .map_err(|e| arena_error("public physics frame release", e))?;
            body.retained = None;
        }
        Ok(())
    }

    pub(crate) fn delete_public_physics(
        &mut self,
        actor: ActorReferenceId,
        frames: &mut impl ActorFrameBackend,
        heap: &mut impl ActorDeallocationBackend,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        let body = self.actors[i]
            .public_physics
            .as_ref()
            .ok_or(ActorWorldError::UnsupportedVtable)?;
        if !matches!(
            self.actors[i].phase,
            ActorPhase::Ready | ActorPhase::InitializationInterrupted
        ) || body.init_entered
            || body.retained.is_some()
            || body.thing.coll.in_cell()
            || matches!(body.thing.sound, PhThingSound::Frame(_))
        {
            return Err(ActorWorldError::Busy(actor));
        }
        self.destroy_base_inner(actor, frames)?;
        // ActorWorld keeps the dead identity slot. Free the body's storage
        // and any contact capacity when the game retires the actor.
        self.actors[i].public_physics = None;
        heap.free_actor(self, actor.identity())
            .map_err(|detail| ActorWorldError::Effect {
                stage: "free_public_physics",
                detail,
            })
    }
}
