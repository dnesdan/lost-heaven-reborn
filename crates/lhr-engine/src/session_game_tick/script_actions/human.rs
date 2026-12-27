//! Immediate VM commands shared by global scripts and actor dispatch.
#![forbid(unsafe_code)]

use super::super::script_vehicle::ScriptVehicleOwners;
use super::{actor_error, flags, frame_key, ActorReferenceId, ActorWorld, FrameKey, ModelArena};
use crate::entity_actor::game_init::ENTITY_FACTION_FRIEND;
use crate::human_actor::{blob_log_get, ACTOR_ENTITY, ACTOR_PLAYER};
use crate::mission_load_session::entity_game_init::{register_entity_action_button, EVENT_USE_AB};
use crate::original_program::{program_is_event_id, InstructionStorage, ScriptHumanAction};
use crate::using_object::UsingObjects;

pub(in crate::mission_load_session) fn apply_human_action(
    world: &mut ActorWorld,
    arena: &mut ModelArena,
    vehicles: &mut ScriptVehicleOwners<'_>,
    now: u32,
    actor: ActorReferenceId,
    action: ScriptHumanAction<'_>,
) -> Result<(), String> {
    use ScriptHumanAction::*;
    let kind = world.actor_type_word(actor).map_err(actor_error)?;
    match action {
        // mafia-re 2a0d9f5 game/mission/C_program.cpp:5860-5868 and
        // game/actors/C_human.h:1169-1173. No alive or animation-state gate.
        SetNoAnimHit(enabled) => {
            if matches!(kind, ACTOR_PLAYER | ACTOR_ENTITY) {
                world
                    .human_mut(actor)
                    .map_err(actor_error)?
                    .set_no_anim_hit(enabled);
            }
        }
        // mafia-re 2a0d9f5 game/mission/C_program.cpp:6324-6334.
        ResetActions => {
            if matches!(kind, ACTOR_PLAYER | ACTOR_ENTITY) {
                reset_actions(
                    world,
                    arena,
                    vehicles.collision,
                    actor,
                    kind == ACTOR_PLAYER,
                )?;
            }
        }
        // mafia-re 2a0d9f5 game/mission/C_program.cpp:5258-5282 and
        // game/ai/jp_ai_entity.h:1978-1983. Even CREATE first removes the
        // previous registration. An entity without the event still sets
        // ab_created, but has no entry in the game's using-object list.
        EraseActionButton | CreateActionButton { .. } if kind == ACTOR_ENTITY => {
            let objects = &mut *vehicles.using_objects;
            crate::ai_driver_tick::del_using_object_entity(actor, objects)?;
            let create = matches!(action, CreateActionButton { .. });
            if let CreateActionButton { own_program } = action {
                add_action_button(world, arena, objects, actor, own_program)?;
            }
            world
                .human_mut(actor)
                .map_err(actor_error)?
                .runtime
                .ab_created = create;
        }
        EraseActionButton | CreateActionButton { .. } => {}
        // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:9923-9930 (Process
        // is incomplete), jp_ai_entity.h:109-116. Game.exe RVAs
        // 0x11ffe7-0x12000f: clear anim_id, Do_Breath, clear only ANIM.
        StopEntityAnimation => {
            let (human, entity) = world.human_and_entity_mut(actor).map_err(actor_error)?;
            human.stop_entity_animation();
            flags(entity, crate::ai_entity_core::ESCRIPTF_ANIM, 0);
        }
        // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:12021-12026,12060-12073,
        // Game.exe RVAs 0x1240a0-0x1240ca,0x124267-0x1242c8,0x12462c.
        // Both events first update character history. UNDER_ATTACK has no
        // additional Event arm. SNIFF also transfers the latest blob copy.
        UnderAttack { target, damage } => {
            let faction = match world.actor_type_word(target).map_err(actor_error)? {
                ACTOR_PLAYER => Some(ENTITY_FACTION_FRIEND),
                ACTOR_ENTITY => Some(
                    world
                        .entity(target)
                        .map_err(actor_error)?
                        .game_init_state()
                        .faction,
                ),
                _ => None,
            };
            if target != actor {
                let init = world
                    .entity_mut(actor)
                    .map_err(actor_error)?
                    .game_init_state_mut();
                init.logs
                    .note_script_attack(target, init.faction, faction, damage, now)?;
            }
        }
        SniffLatest { target } => {
            if matches!(
                world.actor_type_word(target).map_err(actor_error)?,
                ACTOR_PLAYER | ACTOR_ENTITY
            ) {
                // The live human owns its own log. Keep that scoped reference,
                // never resolve a new actor from the blob's opaque owner word.
                let log = &world.human(target).map_err(actor_error)?.runtime.blob_log;
                if let Some(blob) = blob_log_get(log, 0) {
                    let init = world
                        .entity_mut(actor)
                        .map_err(actor_error)?
                        .game_init_state_mut();
                    if actor != target {
                        let contact = init
                            .logs
                            .logs
                            .iter_mut()
                            .find(|l| l.character == Some(target))
                            .ok_or("NASERSE: attack contact disappeared")?;
                        contact.event_time = now;
                    }
                    init.sensors.sniff_script_blob(target, blob, now)?;
                }
            }
        }
    }
    Ok(())
}

/// Compose the existing ResetActions latch slice and pose owner in order.
/// mafia-re 2a0d9f5 game/actors/C_human.cpp:9337-9354,6133-6153,4735-4742.
/// PersonAnim remains the pending animation request on the live human.
fn reset_actions(
    world: &mut ActorWorld,
    arena: &mut ModelArena,
    collision: &mut crate::game_collision::GameCollision,
    actor: ActorReferenceId,
    player: bool,
) -> Result<(), String> {
    let human = world.human(actor).map_err(actor_error)?;
    let needs_probe = human.crouching() && !human.carrying_box() && !human.carrying_dead_body();
    let clear = !needs_probe
        || crate::mission_load_session::EntityBlockWorld::actor_headroom_clear(
            world, collision, arena, actor,
        )?;
    let human = world.human_mut(actor).map_err(actor_error)?;
    human.apply_reset_actions(clear);
    human.pose_null_rotate();
    if player {
        // mafia-re 2a0d9f5 game/actors/C_player.h:175-179 and
        // game/actors/C_player.cpp:1807-1815. Leave fade_target alone.
        let player = world.player_mut(actor).map_err(actor_error)?;
        player.set_fade_alpha(1.0);
        let mut result = Ok(());
        player.set_alpha(1.0, |frame, alpha| {
            if result.is_ok() {
                result = set_player_transparency(arena, frame, alpha);
            }
        });
        result?;
    }
    Ok(())
}

fn set_player_transparency(
    arena: &mut ModelArena,
    frame: FrameKey,
    alpha: f32,
) -> Result<(), String> {
    let object = arena
        .frame_object_resources(frame)
        .map_err(|e| format!("HUMAN_RESET alpha frame: {e:?}"))?
        .ok_or("HUMAN_RESET player alpha object unavailable")?;
    arena
        .loaded_visual_resources_mut()
        .ok_or("HUMAN_RESET visual owner unavailable")?
        .set_object_transparency(object, alpha)
        .map_err(|e| format!("HUMAN_RESET player alpha: {e:?}"))
}

/// C_entity::AddUsingObject, GAME RVA 0x129100. See mafia-re 2a0d9f5
/// game/ai/jp_ai_entity.cpp:14184-14200, game/mission/C_program.cpp:2829-2847.
/// Only a matching event requires a frame. Before Init the embedded program
/// has no compiled commands, even when it already owns source text.
fn add_action_button(
    world: &mut ActorWorld,
    arena: &ModelArena,
    objects: &mut UsingObjects,
    actor: ActorReferenceId,
    own_program: Option<&InstructionStorage>,
) -> Result<(), String> {
    let entity = world.entity(actor).map_err(actor_error)?;
    let instructions = match entity.program() {
        Some(program) => {
            let Some(runtime) = program.runtime() else {
                return Ok(());
            };
            &runtime.instructions
        }
        None => own_program.ok_or("HUMAN_CREATEAB: entity program unavailable")?,
    };
    let (present, action) = program_is_event_id(instructions, EVENT_USE_AB);
    if !present {
        return Ok(());
    }
    let action = action.ok_or("HUMAN_CREATEAB: missing event action")?;
    let frame = world
        .state(actor)
        .map_err(actor_error)?
        .frame_id()
        .ok_or("HUMAN_CREATEAB: entity has no frame")?;
    frame_key(arena, frame)?;
    register_entity_action_button(
        world.entity_mut(actor).map_err(actor_error)?,
        objects,
        actor,
        Some(frame),
        action,
    );
    Ok(())
}
