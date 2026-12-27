//! Temporary C_public_physics actors belong to the same arena, collision
//! grid and game state lists as the mission's permanent actors.
#![forbid(unsafe_code)]

use super::*;
use crate::actor_frames::ModelActorFrames;
use crate::actor_world::{ACTSTATE_INACTIVE, ACTSTATE_NONE};
use crate::game_actor_lists::GameActorLists;
use crate::game_collision::GameCollision;
use crate::mission_content_loading::ContentMemory;
use crate::native_precision::{add, mul, sub};
use crate::original_program::ProgramActorRegisters;
use crate::ph_thing_state::ThingBox;

// mafia-re 2a0d9f5 game/actors/C_public_physics.h:7.
const MAX_SPAWNED_THINGS: usize = 30;

pub(super) fn create_box_sound(
    presentation: &mut PresentationOwners<'_>,
    arena: &mut ModelArena,
    scene: SceneKey,
) -> Result<crate::frame_sound::SoundKey, String> {
    presentation
        .driver
        .create_sound_frame(arena, presentation.resources, scene)
        .map_err(|failure| {
            let mut detail = format!("{:?}", failure.error);
            if let Some(frame) = failure.frame {
                if let Err(error) = arena.release(frame.frame()) {
                    detail.push_str(&format!("; releasing its frame: {error:?}"));
                }
            }
            detail
        })
}

#[derive(Default)]
pub(in crate::mission_load_session) struct TemporaryPhysics {
    // GameInit counts only objects created while the game is initialized.
    pub(in crate::mission_load_session) spawned: Vec<ActorReferenceId>,
    pub(super) temporary: Vec<ActorReferenceId>,
    removed: Vec<ActorReferenceId>,
    interrupted: Option<ActorReferenceId>,
}

impl TemporaryPhysics {
    // mafia-re 2a0d9f5 game/actors/C_public_physics.cpp:64-82,
    // game/mission/game.cpp:2468-2477. Only the spawn list loses the
    // oldest entry here. Its frame and grid cell remain owned until Tick.
    fn register_spawn(
        &mut self,
        world: &mut ActorWorld,
        actor: ActorReferenceId,
        changed: &mut bool,
        registers: Option<ProgramActorRegisters<'_>>,
    ) -> Result<(), String> {
        if !self.spawned.contains(&actor) {
            self.spawned.push(actor);
        }
        if self.spawned.len() > MAX_SPAWNED_THINGS {
            let oldest = self.spawned[0];
            world.invalidate_temporary_links(oldest, registers)?;
            if !self.removed.contains(&oldest) {
                world
                    .set_actor_act_state(oldest, ACTSTATE_NONE, Some(changed))
                    .map_err(|error| format!("RemoveTemporaryActor: {error:?}"))?;
                self.removed.push(oldest);
            }
            self.spawned.remove(0);
        }
        Ok(())
    }
}

impl ObjectOwners<'_> {
    // mafia-re 2a0d9f5 game/mission/C_program.cpp:6040-6063,
    // game/mission/game.cpp:2452-2465 and game/actors/C_public_physics.cpp:59-84.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn create_physical_object(
        &mut self,
        world: &mut ActorWorld,
        arena: &mut ModelArena,
        scene: SceneKey,
        factory: &mut ContentMemory,
        lists: &mut GameActorLists,
        game: &mut GameInlineState,
        collision: &mut GameCollision,
        presentation: &mut PresentationOwners<'_>,
        frame: FrameReferenceId,
        impulse: bool,
        vertical_speed: f32,
        weight: f32,
        registers: Option<ProgramActorRegisters<'_>>,
    ) -> Result<Option<ActorReferenceId>, String> {
        let actor =
            factory.new_temporary_box(world, crate::actor_world::TemporaryBoxKind::Public)?;
        let mut frames = ModelActorFrames::borrow(arena, true);
        let init = world.init(actor, Some(frame), &mut frames);
        if !matches!(init, Ok(true)) {
            // An occupied frame declines Init. Release the new actor without
            // touching the old owner, the state lists or the random stream.
            world
                .delete_public_physics(actor, &mut frames, factory)
                .map_err(|error| format!("C_public_physics Release: {error:?}"))?;
            return init
                .map(|_| None)
                .map_err(|error| format!("C_public_physics Init: {error:?}"));
        }
        let params = ThingBox {
            weight: if weight > 1.0 { weight } else { 1.0 },
            velocity: [0.0, -vertical_speed, 0.0],
            friction: 0.45,
        };
        let publication = (|| {
            world.init_temporary_box(
                arena,
                scene,
                actor,
                params,
                None,
                collision,
                &mut |arena| create_box_sound(presentation, arena, scene),
                game.act_state_changed_mut(),
            )?;
            if self.initialized {
                self.physics.register_spawn(
                    world,
                    actor,
                    game.act_state_changed_mut(),
                    registers,
                )?;
            }
            world
                .actor_act_state_word(actor)
                .map_err(|e| format!("AddTemporaryActor: {e:?}"))
        })();
        let state = match publication {
            Ok(state) => state,
            Err(error) => {
                // Never strand an unpublished actor or its retained frame
                // if the host loses a required owner during GameInit.
                if self.physics.spawned.last() == Some(&actor) {
                    self.physics.spawned.pop();
                }
                let cleanup = world
                    .release_public_physics(actor, arena, collision)
                    .and_then(|_| {
                        world
                            .delete_public_physics(
                                actor,
                                &mut ModelActorFrames::borrow(arena, true),
                                factory,
                            )
                            .map_err(|e| format!("C_public_physics Release: {e:?}"))
                    });
                return Err(match cleanup {
                    Ok(()) => error,
                    Err(detail) => format!("{error}, cleanup: {detail}"),
                });
            }
        };
        match state {
            ACTSTATE_ACTIVE => lists.active_actors.push(actor),
            ACTSTATE_INACTIVE => lists.inactive_actors.push(actor),
            _ => {}
        }
        self.physics.temporary.push(actor);

        if impulse {
            // The PC constructs the point from right to left. Sample after
            // AddTemporaryActor, including its initial inactive-list insertion.
            let mut rng = game.random_source();
            let mut component = || -> Result<f32, String> {
                let raw = rng
                    .next_raw()
                    .ok_or("CREATE_PHYSICALOBJECT random source expired")?;
                let value = mul(raw as f32, 1.0 / 32767.0);
                Ok(sub(add(value, value), 1.0))
            };
            let z = component()?;
            let y = component()?;
            let x = component()?;
            world.public_physics_impulse(
                actor,
                [0.0, mul(params.weight, 0.01), 0.0],
                [x, y, z],
                game.act_state_changed_mut(),
            )?;
        }
        Ok(Some(actor))
    }
}

impl MissionLoadSession {
    pub(super) fn tick_script_physics(&mut self, dt_ms: u32) -> Result<(), String> {
        let scene_boxes = self
            .loader
            .as_ref()
            .ok_or("C_PhThing actor world unavailable")?
            .content
            .actors
            .world
            .active_scene_boxes();
        if scene_boxes.is_empty() && self.script_physics.temporary.is_empty() {
            return Ok(());
        }
        let scene = self
            .scene()
            .map_err(|e| format!("C_PhThing scene: {e:?}"))?
            .ok_or("C_PhThing scene unavailable")?;
        for actor in scene_boxes {
            self.tick_physical_actor(scene, actor, dt_ms)?;
        }
        // A resting weapon is removed synchronously. Visit the next live
        // entry at this same index after such a handoff.
        let mut index = 0;
        while let Some(&actor) = self.script_physics.temporary.get(index) {
            self.tick_physical_actor(scene, actor, dt_ms)?;
            if self.script_physics.temporary.get(index) == Some(&actor) {
                index += 1;
            }
        }
        Ok(())
    }

    fn tick_physical_actor(
        &mut self,
        scene: SceneKey,
        actor: ActorReferenceId,
        dt_ms: u32,
    ) -> Result<(), String> {
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("C_PhThing actor world unavailable")?
            .content
            .actors
            .world;
        let weapon = world
            .state(actor)
            .map_err(|e| format!("C_PhThing actor: {e:?}"))?
            .vtable
            == crate::actor_world::ActorVtable::DropInWeapon;
        let mut presentation = presentation::borrow_presentation!(self);
        let random = self.game_inline.random_source();
        let definitions = &self.definition_tables;
        world.tick_box_physics(
            &mut self.arena,
            scene,
            &mut self.collision,
            actor,
            dt_ms,
            self.game_inline.act_state_changed_mut(),
            |arena, body, ms| presentation.play_thing_impact(arena, definitions, &random, body, ms),
        )?;
        if weapon {
            self.update_weapon_item(actor)?;
        }
        Ok(())
    }

    // mafia-re 2a0d9f5 game/mission/game.cpp:2034-2035,2071-2076,2536-2554.
    // Tick (82.37%), REA/Ghidra GAME 0x5a5735 then 0x5a58bf..0x5a58d3,
    // ev_4781bf42f258bc711157bba65859fd7e3717d52dbe5617683ae7f7659b410dd1.
    // ChangeActState has run and all VM leases have been returned. The
    // second invalidation also reaches links made after the initial one.
    pub(in crate::mission_load_session) fn retire_public_physics(&mut self) -> Result<(), String> {
        let physics = &mut self.script_physics;
        if let Some(actor) = physics.interrupted {
            return Err(format!("interrupted C_public_physics release: {actor:?}"));
        }
        while let Some(actor) = physics.removed.pop() {
            let Some(index) = physics.temporary.iter().rposition(|&id| id == actor) else {
                continue;
            };
            physics.interrupted = Some(actor);
            physics.temporary.swap_remove(index);
            let content = &mut self
                .loader
                .as_mut()
                .ok_or("missing C_public_physics owner")?
                .content;
            let world = &mut content.actors.world;
            world.invalidate_temporary_links(actor, None)?;
            self.actor_lists.remove_actor(actor);
            world.release_public_physics(actor, &mut self.arena, &mut self.collision)?;
            content.delete_temporary_box(&mut self.arena, actor)?;
            physics.interrupted = None;
        }
        Ok(())
    }

    // Called in the session's terminal PC24 scope, before the scene and
    // actor leases are retired. Also covers failures before list insertion.
    pub(in crate::mission_load_session) fn release_script_physics(&mut self) -> Result<(), String> {
        if let Some(loader) = &mut self.loader {
            let world = &mut loader.content.actors.world;
            for actor in world.public_physics_actors().into_iter().rev() {
                world.release_public_physics(actor, &mut self.arena, &mut self.collision)?;
                self.actor_lists.remove_actor(actor);
            }
        }
        self.script_physics.temporary.clear();
        self.script_physics.spawned.clear();
        self.script_physics.removed.clear();
        self.script_physics.interrupted = None;
        Ok(())
    }
}
