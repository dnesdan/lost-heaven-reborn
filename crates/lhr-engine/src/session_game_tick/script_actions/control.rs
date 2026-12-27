//! Immediate AI and chase commands shared by globals and actor scripts.
//! Borrow the actor's current state even when its program is on the VM stack.
#![forbid(unsafe_code)]

use super::super::script_vehicle::ScriptVehicleOwners;
use super::drive::restore_car;
use super::{
    actor_error, flags, stop_order, ActionOwners, ActorReferenceId, ActorWorld, ModelArena,
};
use crate::actor_world::ACTSTATE_ACTIVE;
use crate::ai_entity_core::{ENTITY_STATE_PANIC, ESCRIPTF_NEXT, ESCRIPTF_NONEXT};
use crate::ai_manager::AiFollowManager;
use crate::entity_actor::game_init::{
    ENTITYF_NORETURNFROMPANIC, ENTITY_FACTION_DEFAULT, ENTITY_STATE_NONE, ENTITY_STATE_SCRIPT,
    ENTITY_SUB_SCRIPT,
};
use crate::human_actor::{ACTOR_CAR, ACTOR_ENTITY};
use crate::original_program::{
    ScriptControl, ScriptEventProgram, SetEventOutcome, EVENT_ENEMY_TO_SCRIPT,
};

/// The actor already owns the change. The caller owns the current pass's
/// wait list and any lock writes still awaiting publication.
pub(in crate::mission_load_session) enum ControlUpdate {
    DetectorUsed(ActorReferenceId),
    LocksCleared(ActorReferenceId),
}

impl ActionOwners<'_> {
    /// Outside a gameplay pass the session still owns the detector wait list.
    pub(in crate::mission_load_session) fn control(
        &mut self,
        world: &mut ActorWorld,
        arena: &mut ModelArena,
        vehicles: &mut ScriptVehicleOwners<'_>,
        act_state_changed: &mut bool,
        command: ScriptControl<'_>,
    ) -> Result<(), String> {
        if let Some(ControlUpdate::DetectorUsed(actor)) =
            self.apply_control(world, arena, vehicles, act_state_changed, command)?
        {
            let scripts = &mut vehicles.gameplay.mission_scripts;
            scripts.waiting_for_use.retain(|entry| entry.actor != actor);
            scripts.pending_detector_uses.retain(|&id| id != actor);
        }
        Ok(())
    }

    pub(in crate::mission_load_session) fn apply_control(
        &mut self,
        world: &mut ActorWorld,
        arena: &mut ModelArena,
        vehicles: &mut ScriptVehicleOwners<'_>,
        act_state_changed: &mut bool,
        command: ScriptControl<'_>,
    ) -> Result<Option<ControlUpdate>, String> {
        match command {
            // mafia-re 2a0d9f5 game/actors/C_detector.cpp:380-389. Use the
            // same embedded program and using object as the player action.
            ScriptControl::UseDetector { detector } => {
                if world.use_waiting_detector(
                    detector,
                    vehicles.using_objects,
                    act_state_changed,
                )? {
                    vehicles.gameplay.retire_detector_prompt(detector);
                    return Ok(Some(ControlUpdate::DetectorUsed(detector)));
                }
            }
            // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:11220-11229,403-424.
            // REA ev_de8ea02106, Game.exe RVAs 0x122383-0x122412. This
            // leaves visibility history, the current AI state and jobs intact.
            ScriptControl::Brainwash { actor } => {
                let ai = world
                    .entity_mut(actor)
                    .map_err(actor_error)?
                    .game_init_state_mut();
                ai.logs.clear();
                ai.sensors.init(Some(actor));
                ai.locked_state = ENTITY_STATE_NONE;
                ai.locked_substate = 0;
                ai.substate_locks.clear();
                return Ok(Some(ControlUpdate::LocksCleared(actor)));
            }
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:4579-4586,5671-5678.
            // Only GetType gates a present actor. The command ignores ForceScript's
            // Boolean and RemoveCar never releases seats, the radar or a VM wait.
            ScriptControl::RemoveDriver { car } => {
                if world.actor_type_word(car).map_err(actor_error)? == ACTOR_CAR {
                    restore_car(self.chase, world, arena, vehicles, car)?;
                }
            }
            ScriptControl::ForceScript { actor, active } => {
                if world.actor_type_word(actor).map_err(actor_error)? != ACTOR_ENTITY {
                    return Ok(None);
                }
                // ForceScript(false), Game.exe RVA 0x123f80. See mafia-re
                // 2a0d9f5 game/ai/jp_ai_entity.cpp:11975-12006. The raw
                // state is tested here, before any follow-group mutation.
                let entity = world.entity(actor).map_err(actor_error)?;
                let ai = entity.game_init_state();
                if ai.faction == ENTITY_FACTION_DEFAULT
                    && ai.ai_state == ENTITY_STATE_PANIC
                    && entity.ai_flags() & ENTITYF_NORETURNFROMPANIC != 0
                {
                    return Ok(None);
                }
                // mafia-re 2a0d9f5 game/ai/jp_ai_groups.cpp:1012-1036.
                // A missing binding here is a broken driving-group invariant.
                // The native path dereferences the leader's car unconditionally.
                self.follow.release_follower_drive(actor, |leader| {
                    let car = world
                        .human(leader)
                        .map_err(actor_error)?
                        .car()
                        .ok_or("driving follow leader has no car")?;
                    if world.actor_type_word(car).map_err(actor_error)? != ACTOR_CAR {
                        return Ok(false);
                    }
                    restore_car(self.chase, world, arena, vehicles, car)?;
                    Ok(true)
                })?;
                resume_script(world, self.follow, actor, active, act_state_changed)?;
            }
        }
        Ok(None)
    }
}

fn resume_script(
    world: &mut ActorWorld,
    follow: &mut AiFollowManager,
    actor: ActorReferenceId,
    mut active: Option<ScriptEventProgram<'_>>,
    act_state_changed: &mut bool,
) -> Result<(), String> {
    let fake = if let Some(program) = &mut active {
        program.is_fake_script()?
    } else {
        let entity = world.entity_mut(actor).map_err(actor_error)?;
        let (program, _) = entity.program_and_process_mut();
        let Some(mut view) = program
            .ok_or("ForceScript: actor program is leased")?
            .event_program()?
        else {
            // Before Init and after Done the instruction list is empty.
            return Ok(());
        };
        view.is_fake_script()?
    };
    if fake {
        return Ok(());
    }

    // mafia-re 2a0d9f5 game/actors/C_human.cpp:8189-8199. PersonAnim
    // remains a request on the live human until the animation owner ticks.
    let human = world.human_mut(actor).map_err(actor_error)?;
    if human.runtime.anim_set == 3 {
        human.apply_do_shock_up();
    }
    human.runtime.anim_set = 0;
    if let Some(mut program) = active {
        let (_, process) = world
            .entity_mut(actor)
            .map_err(actor_error)?
            .program_and_process_mut();
        if program.set_entity_event(EVENT_ENEMY_TO_SCRIPT, process)? == SetEventOutcome::Started {
            world
                .set_actor_act_state(actor, ACTSTATE_ACTIVE, Some(act_state_changed))
                .map_err(actor_error)?;
        }
    } else {
        world
            .program_set_event(actor, EVENT_ENEMY_TO_SCRIPT, Some(act_state_changed))
            .map_err(actor_error)?;
    }

    // SetEvent can be busy or have no matching handler. Both outcomes still
    // reach the reset, with any callback changes visible on the actor.
    let (human, entity) = world.human_and_entity_mut(actor).map_err(actor_error)?;
    let ai = entity.game_init_state_mut();
    ai.ai_state = ENTITY_STATE_SCRIPT;
    ai.ai_substate = ENTITY_SUB_SCRIPT;
    ai.ai_state_flags = 0;
    ai.ai_state_priority = 0.0;
    human.apply_do_aimed(false);

    // The host controller owns motion, fire/reload and follower latches
    // for a script job. Retire only that job, keeping the event, speech and
    // passenger state. stop_order consumes NONEXT, which ForceScript needs.
    let held = entity.script_flags() & ESCRIPTF_NONEXT != 0;
    if entity.game_init_state().action_manager.script_job.is_some() {
        stop_order(world, follow, actor);
    }
    let (human, entity) = world.human_and_entity_mut(actor).map_err(actor_error)?;
    // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:12190-12204 and
    // game/actors/C_human.cpp:5405-5416,4735-4742,6115-6130.
    entity.game_init_state_mut().action_manager.clear(false);
    human.apply_do_breath();
    human.pose_null_rotate();
    human.apply_do_aimed(false);
    entity.game_init_state_mut().command_state = 0;
    if held {
        flags(entity, ESCRIPTF_NONEXT, ESCRIPTF_NEXT);
    }
    Ok(())
}
