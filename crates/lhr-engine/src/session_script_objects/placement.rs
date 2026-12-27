//! C_program placement instructions on the live C_actor and I3D_frame.
#![forbid(unsafe_code)]

use super::ScriptVehicleOwners;
use super::{
    scene_key, ActorReferenceId, ActorWorld, FrameReferenceId, GameInlineState, ModelArena,
};
use crate::actor_world::ActorWorldError;
use crate::frame_transform::FrameKey;
use crate::human_actor::{ACTOR_CAR, ACTOR_ENTITY, ACTOR_PLAYER};
use crate::native_precision::{add, sub};
use crate::native_transform::vector_set_normalized;
use crate::original_program::{ScriptActorPlacement, ScriptPresentationWorld};

#[path = "placement_exit.rs"]
mod exit;
pub(super) use exit::car_exit;

fn actor_error(error: ActorWorldError) -> String {
    format!("script placement actor: {error:?}")
}

fn attached(
    world: &ActorWorld,
    actor: ActorReferenceId,
) -> Result<Option<FrameReferenceId>, String> {
    world
        .lookup_actor_frame(actor)
        .map_err(|error| format!("script placement actor: {error:?}"))
}

fn live_frame(arena: &ModelArena, reference: FrameReferenceId) -> Result<FrameKey, String> {
    let key = FrameKey(reference.identity());
    if arena.lookup_reference(key) != reference || arena.frame(key).is_err() {
        return Err(format!("stale script placement frame {reference:?}"));
    }
    Ok(key)
}

fn world_position(arena: &mut ModelArena, key: FrameKey) -> Result<[f32; 3], String> {
    arena
        .frame_world_position(key)
        .map_err(|e| format!("script placement GetWorldPos: {e:?}"))
}

// The movement owner still reads its own view of the C_actor pose. Publish
// each component on its native store, including on an interrupted frame update.
fn set_pos(world: &mut ActorWorld, actor: ActorReferenceId, pos: [f32; 3]) -> Result<(), String> {
    world
        .state_mut_inner(actor)
        .map_err(actor_error)?
        .set_pos(pos);
    if let Ok(human) = world.human_mut(actor) {
        human.runtime.pos = pos;
    }
    Ok(())
}

fn set_dir(world: &mut ActorWorld, actor: ActorReferenceId, dir: [f32; 3]) -> Result<(), String> {
    world
        .state_mut_inner(actor)
        .map_err(actor_error)?
        .set_dir(dir);
    if let Ok(human) = world.human_mut(actor) {
        human.set_dir(dir);
    }
    Ok(())
}

// Both SetPlacement paths publish each actor field before the frame write.
// In particular, Intern_FromCar does not guard the actor's frame in advance.
fn copy_target(
    view: &mut ScriptPresentationWorld<'_>,
    actor: ActorReferenceId,
    target: FrameReferenceId,
    copy_direction: bool,
) -> Result<FrameKey, String> {
    let target = live_frame(view.arena, target)?;
    let pos = world_position(view.arena, target)?;
    set_pos(view.actors, actor, pos)?;
    if copy_direction {
        let dir = view
            .arena
            .frame_world_direction(target)
            .map_err(|e| format!("ACTOR_SETPLACEMENT GetWorldDir: {e:?}"))?;
        set_dir(view.actors, actor, dir)?;
    }
    let reference = attached(view.actors, actor)?.ok_or("script placement missing actor frame")?;
    let frame = live_frame(view.arena, reference)?;
    let state = view.actors.state(actor).map_err(actor_error)?;
    view.arena
        .set_frame_position(frame, state.pos())
        .map_err(|e| format!("script placement SetPos: {e:?}"))?;
    if copy_direction {
        view.arena
            .set_frame_direction(frame, state.dir(), 0.0)
            .map_err(|e| format!("ACTOR_SETPLACEMENT SetDir: {e:?}"))?;
    }
    Ok(frame)
}

pub(super) fn apply(
    mut view: ScriptPresentationWorld<'_>,
    vehicles: &mut ScriptVehicleOwners<'_>,
    game: &mut GameInlineState,
    shadows: crate::mission_load_session::car_game_init::PlacedCarShadows<'_>,
    actor: ActorReferenceId,
    operation: ScriptActorPlacement,
) -> Result<(), String> {
    use ScriptActorPlacement::*;
    let Some(reference) = attached(view.actors, actor)? else {
        return Ok(());
    };
    let frame = match operation {
        // mafia-re 2a0d9f5 game/mission/C_program.cpp:7418-7428.
        // Both reads are local. GetDir may rebuild a stale matrix after
        // SetPos has already reached the actor. No sector or car effects.
        UpdateFromFrame => {
            let frame = live_frame(view.arena, reference)?;
            let pos = view
                .arena
                .frame_local_position(frame)
                .map_err(|e| format!("ACTORUPDATEPLACEMENT GetPos: {e:?}"))?;
            set_pos(view.actors, actor, pos)?;
            let dir = view
                .arena
                .frame_local_direction(frame)
                .map_err(|e| format!("ACTORUPDATEPLACEMENT GetDir: {e:?}"))?;
            set_dir(view.actors, actor, dir)?;
            return view
                .actors
                .sync_on_foot_collisions(view.arena, vehicles.collision, actor);
        }
        // mafia-re 2a0d9f5 game/mission/C_program.cpp:4728-4756 and
        // ls3df/I3D/I3d_math.h:229-257. Keep the vertical component and
        // the PC24 normalization's tiny-vector and coincident-target cases.
        SetDir(target) => {
            let frame = live_frame(view.arena, reference)?;
            let origin = world_position(view.arena, frame)?;
            let target = live_frame(view.arena, target)?;
            let dest = world_position(view.arena, target)?;
            let delta = std::array::from_fn(|i| sub(dest[i], origin[i]));
            set_dir(view.actors, actor, vector_set_normalized(delta))?;
            let dir = view.actors.state(actor).map_err(actor_error)?.dir();
            view.arena
                .set_frame_direction(frame, dir, 0.0)
                .map_err(|e| format!("ACTOR_SETDIR SetDir: {e:?}"))?;
            frame
        }
        // mafia-re 2a0d9f5 game/mission/C_program.cpp:4757-4828. SetPos
        // receives the target's world position even under a transformed parent.
        SetPos(target) | SetPlacement(target) => copy_target(
            &mut view,
            actor,
            target,
            matches!(operation, SetPlacement(_)),
        )?,
    };
    view.arena
        .update_frame(frame)
        .map_err(|e| format!("script placement Update: {e:?}"))?;
    if matches!(operation, SetPos(_) | SetPlacement(_)) {
        if let Some(reference) = attached(view.actors, actor)? {
            let frame = live_frame(view.arena, reference)?;
            let scene = scene_key(view.arena, view.scene)?;
            view.arena
                .scene_set_frame_sector(scene, frame)
                .map_err(|e| format!("script placement SetFrameSector: {e:?}"))?;
        }
    }
    if view.actors.actor_type_word(actor).map_err(actor_error)? == ACTOR_CAR {
        vehicles.reset_placed_car(&mut view, game, shadows, actor)?;
    }
    if matches!(operation, SetPlacement(_))
        && matches!(
            view.actors.actor_type_word(actor).map_err(actor_error)?,
            ACTOR_PLAYER | ACTOR_ENTITY
        )
    {
        let rider = view.actors.human_mut(actor).map_err(actor_error)?;
        rider.runtime.track_test = 0;
        if let Some(machine) = rider.animation_machine.playback_mut() {
            crate::animation_blending::reset_machine(machine);
        }
    }
    // The first sector update and ResetCar can change the world transform.
    if let Some(reference) = attached(view.actors, actor)? {
        let frame = live_frame(view.arena, reference)?;
        let [x, y, z] = world_position(view.arena, frame)?;
        let raised = [add(x, 0.0), add(y, 0.5), add(z, 0.0)];
        let scene = scene_key(view.arena, view.scene)?;
        view.arena
            .set_frame_sector_pos(scene, frame, raised)
            .map_err(|e| format!("script placement SetFrameSectorPos: {e:?}"))?;
        if game.get_player() == Some(actor) {
            vehicles.sync_foot_placement(
                game,
                (!matches!(operation, SetDir(_))).then_some([x, y, z]),
                (!matches!(operation, SetPos(_)))
                    .then_some(view.actors.state(actor).map_err(actor_error)?.dir()),
            );
        }
    }
    // The host can leave this actor standing after a script placement.
    // Publish the actual world-space bones after all parent/sector changes.
    view.actors
        .sync_on_foot_collisions(view.arena, vehicles.collision, actor)
}
