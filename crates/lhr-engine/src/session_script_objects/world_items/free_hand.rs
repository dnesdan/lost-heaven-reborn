//! The non-inventory part of C_human::FreeHand. Transfer the actual prop
//! to public physics. It is neither a weapon pickup nor a box placement.
#![forbid(unsafe_code)]

use super::*;
use crate::frame_lookup::{find_child_frame, MAX_LOOKUP_VISITS};
use crate::human_actor::HumanGameInitValue;
use crate::mission_load_session::script_objects::borrow_objects;

impl MissionLoadSession {
    // mafia-re 2a0d9f5 game/actors/C_human.cpp:9666-9708. The two
    // reverse walks process the left hand first, in sibling order.
    // Look up the hands themselves, not the gun1/gun2 weapon sockets.
    pub(in crate::mission_load_session) fn free_death_hand_props(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        let world = &self
            .loader
            .as_ref()
            .ok_or("missing FreeHand world")?
            .content
            .actors
            .world;
        let Some(model) = world.state(actor).map_err(frame_error)?.frame else {
            return Ok(());
        };
        let root = live_frame_key(&self.arena, model)?;
        let human = world.human(actor).map_err(frame_error)?;
        let runtime = &human.runtime;
        // ChangeWeaponModel and the host's equipped mesh own their model
        // references. Never recycle one of those as a second physical gun.
        let equipment = [
            runtime.weapon_model.map(ModelKey::root),
            runtime.weapon_model2.map(ModelKey::root),
            runtime.hand_clip,
            self.gameplay_tick.weapon_visual.weapon_model_frame,
        ];
        let clip = match human.game_init_fields().hand_clip {
            HumanGameInitValue::Established(clip) => clip,
            HumanGameInitValue::Unestablished => None,
        };
        let mut props = Vec::new();
        for name in [b"l_hand", b"r_hand"] {
            let Some(hand) =
                find_child_frame(&self.arena, root, Some(name), 0xffff, MAX_LOOKUP_VISITS)
                    .map_err(frame_error)?
            else {
                continue;
            };
            let mut child = self.arena.links(hand).map_err(frame_error)?.child;
            for _ in 0..self.arena.links(hand).map_err(frame_error)?.child_count {
                let key = child.ok_or("incomplete FreeHand child list")?;
                let reference = self.arena.lookup_reference(key);
                if self.arena.state(key).map_err(frame_error)?.kind == FrameKind::Model
                    && !equipment.contains(&Some(key))
                    && clip != Some(reference)
                {
                    props.push(reference);
                }
                child = self.arena.links(key).map_err(frame_error)?.next;
            }
        }
        for prop in props {
            self.drop_hand_prop(prop)?;
        }
        Ok(())
    }

    // mafia-re 2a0d9f5 game/actors/C_human.cpp:9688-9705 and
    // game/actors/C_public_physics.cpp:59-84. Keep the scene model,
    // including on an Init refusal, and give physics its own reference.
    fn drop_hand_prop(&mut self, prop: FrameReferenceId) -> Result<(), String> {
        let scene = scene_key(&self.arena, self.scene.ok_or("missing FreeHand scene")?)?;
        let key = live_frame_key(&self.arena, prop)?;
        save_placement(&mut self.arena, &mut self.game_lists.frame_placements, key)?;
        place_in_sector(&mut self.arena, scene, key, None)?;
        let (world, factory) = self
            .loader
            .as_mut()
            .ok_or("missing FreeHand world")?
            .content
            .script_actor_owners();
        let actor = borrow_objects!(self).create_physical_object(
            world,
            &mut self.arena,
            scene,
            factory.ok_or("missing FreeHand actor factory")?,
            &mut self.actor_lists,
            &mut self.game_inline,
            &mut self.collision,
            &mut presentation::borrow_presentation!(self),
            prop,
            false,
            0.1,
            5.0,
            None,
        )?;
        match actor {
            Some(actor) => world.mark_dropped_hand_prop(actor),
            None => self.arena.set_frame_on(key, 0).map_err(frame_error),
        }
    }
}
