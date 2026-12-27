//! Transfer the host player's live pedestrian spheres across a tram ride.
#![forbid(unsafe_code)]

use super::{ActorReferenceId, FrameKey, GameplaySessionState, MissionLoadSession};
use crate::actor_world::{ActorWorld, ActorWorldError};
use crate::game_collision::{DynamicCollisionKey, DYNCOLLF_LOWER, DYNCOLLF_UPPER};
use crate::human_actor::{DynCollUpdateSlot, ACTOR_RAILWAY};

#[cfg(test)]
#[path = "tram_collision_tests.rs"]
mod tests;

/// Keep the transferred keys even if the wagon disappears. Host railways
/// without GameInit have no vehicle list. Neither case may revive slots
/// that were already absent from the pedestrian grid when boarding.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct TramRider {
    actor: ActorReferenceId,
    railway: ActorReferenceId,
    wagon: usize,
    keys: Vec<DynamicCollisionKey>,
}

impl TramRider {
    fn wagon_list<'a>(
        &self,
        world: &'a mut ActorWorld,
    ) -> Option<&'a mut Vec<DynamicCollisionKey>> {
        world
            .railway_mut(self.railway)
            .ok()?
            .runtime_mut()?
            .dyn_colls
            .get_mut(self.wagon)
    }

    fn unlink(&self, world: &mut ActorWorld) {
        if let Some(list) = self.wagon_list(world) {
            list.retain(|key| !self.keys.contains(key));
        }
        if let Ok(human) = world.human_mut(self.actor) {
            if human.car() == Some(self.railway) {
                human.set_car(None);
                human.set_using_car(None);
            }
        }
    }
}

impl GameplaySessionState {
    /// Forced transfer to a car and terminal release have no on-foot step.
    pub(super) fn discard_tram_rider(&mut self, world: &mut ActorWorld) {
        if let Some(rider) = self.tram_rider.take() {
            rider.unlink(world);
        }
    }
}

impl MissionLoadSession {
    // mafia-re 2a0d9f5 game/actors/C_human.cpp:2184-2205,
    // game/collision/g_c_glob.cpp:523-528. Transfer after LinkTo and Update.
    pub(super) fn board_tram_collisions(
        &mut self,
        player: Option<ActorReferenceId>,
        railway: ActorReferenceId,
        frame: FrameKey,
    ) -> Result<(), String> {
        let Some(actor) = player else { return Ok(()) };
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("missing tram world")?
            .content
            .actors
            .world;
        let wagon = world
            .railway(railway)
            .map_err(tram_error)?
            .runtime()
            .and_then(|rt| rt.wagon_frames.iter().position(|&f| f == Some(frame)))
            .map_or(0, |i| i + 1);
        let human = match world.human_mut(actor) {
            Ok(human) => human,
            Err(ActorWorldError::NotHuman) => return Ok(()),
            Err(error) => return Err(tram_error(error)),
        };
        let objects = &mut human.runtime.coll_objects;
        if objects.iter().all(Option::is_none) {
            return Ok(());
        }
        for (index, object) in objects.iter().enumerate() {
            let Some(object) = object else { continue };
            let expected = DynamicCollisionKey::Actor {
                actor,
                slot: index as u32,
            };
            if object.owner != Some(actor)
                || object.key() != expected
                || (object.in_cell() && self.collision.dynamic_cell(object).is_none())
            {
                return Err("foreign tram passenger collision".into());
            }
        }
        let mut rider = TramRider {
            actor,
            railway,
            wagon,
            keys: Vec::new(),
        };
        for object in objects.iter_mut().rev().flatten().filter(|o| o.in_cell()) {
            self.collision
                .dyn_get_in(object, &mut rider.keys)
                .map_err(tram_error)?;
        }
        human.set_car(Some(railway));
        human.set_using_car(None);
        human.set_wagon(wagon as i32);
        if let Some(list) = rider.wagon_list(world) {
            list.extend_from_slice(&rider.keys);
        }
        self.gameplay_tick.tram_rider = Some(rider);
        Ok(())
    }

    // mafia-re 2a0d9f5 game/actors/C_human.cpp:3708-3721. The wagon
    // owns local spheres. No DynUpdate may put them back at the stop.
    pub(super) fn update_tram_collisions(&mut self, frame: FrameKey) -> Result<(), String> {
        let Some(rider) = &self.gameplay_tick.tram_rider else {
            return Ok(());
        };
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("missing tram world")?
            .content
            .actors
            .world;
        let (base, human) = world
            .human_animation_owners(rider.actor)
            .map_err(tram_error)?;
        if human.car() != Some(rider.railway) {
            return Err("tram passenger owner changed".into());
        }
        human.runtime.pos = base.pos();
        human.set_dir(base.dir());
        let mut slots = [None; 2];
        for (index, slot) in slots.iter_mut().enumerate() {
            let Some(object) = &human.runtime.coll_objects[index] else {
                continue;
            };
            if !rider.keys.contains(&object.key()) {
                continue;
            }
            let bone = human.runtime.coll_frames[index].ok_or("missing tram passenger frame")?;
            *slot = Some(DynCollUpdateSlot {
                flags: object.flags,
                frame_world_pos: self.arena.frame_world_position(bone).map_err(tram_error)?,
                sphere_pos: object.sphere_pos,
            });
        }
        let elements = self.arena.world_matrix(frame).map_err(tram_error)?.elements;
        let matrix = std::array::from_fn(|r| std::array::from_fn(|c| elements[r * 4 + c]));
        human.update_dyn_coll(
            &mut slots,
            Some(ACTOR_RAILWAY),
            Some(matrix),
            &mut |_, _| {},
        );
        for (object, slot) in human.runtime.coll_objects.iter_mut().zip(slots) {
            if let (Some(object), Some(slot)) = (object, slot) {
                object.sphere_pos = slot.sphere_pos;
            }
        }
        Ok(())
    }

    // mafia-re 2a0d9f5 game/actors/C_human.cpp:2217-2239,
    // game/collision/g_c_glob.cpp:532-543. Use the actual host exit pose
    // before insertion, including the two different bone height offsets.
    pub(super) fn restore_tram_collisions(&mut self) -> Result<(), String> {
        let Some(rider) = &mut self.gameplay_tick.tram_rider else {
            return Ok(());
        };
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("missing tram world")?
            .content
            .actors
            .world;
        rider.unlink(world);
        let (base, human) = world
            .human_animation_owners(rider.actor)
            .map_err(tram_error)?;
        human.runtime.pos = base.pos();
        human.set_dir(base.dir());
        world.sync_on_foot_collisions(&mut self.arena, &mut self.collision, rider.actor)?;
        let human = world.human_mut(rider.actor).map_err(tram_error)?;
        let active = human.runtime.colls_active && human.colls_active();
        for object in human.runtime.coll_objects.iter_mut().rev().flatten() {
            if !rider.keys.contains(&object.key())
                || (human.runtime.lower_coll_off && object.flags & DYNCOLLF_LOWER != 0)
                || (!active && !(human.runtime.dead && object.flags & DYNCOLLF_UPPER != 0))
            {
                continue;
            }
            self.collision
                .dyn_get_out(object, &mut rider.keys)
                .map_err(tram_error)?;
        }
        self.gameplay_tick.tram_rider = None;
        Ok(())
    }
}

fn tram_error(error: impl std::fmt::Debug) -> String {
    format!("tram passenger collision: {error:?}")
}
