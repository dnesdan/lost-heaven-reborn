//! An entity can order its own arrest action without a C_shvestky case.
//! Keep the action on the AI manager and its jobs on the issuing entity.
#![forbid(unsafe_code)]

use super::super::script_vehicle::ScriptVehicleOwners;
use super::{
    actor_error, actor_key, flags, frame_position, stop_order, ActionOwners, ActorReferenceId,
    ActorWorld, ModelArena, TALKING,
};
use crate::actor_world::ACTSTATE_ACTIVE;
use crate::ai_entity_core::{
    AIACTION_CARJUMP, AIACTION_POLICEACTION, AISTATEF_DISMISSED, CARJUMPF_ASKED,
    ENTITYF_NOSTATESWITCH, ENTITY_AI_WEBF, ENTITY_STATE_PANIC, ENTITY_STATE_POLICE,
    ENTITY_SUB_POLICE_ACTION, ENTITY_SUB_POLICE_IDLE, ENTITY_SUB_POLICE_IN_CAR,
    ESCRIPTF_AZ_PO_PANICE, ESCRIPTF_JOB_DONE,
};
use crate::ai_logs_fight_police::LOGREL_ENEMY;
use crate::ai_manager::AiPoliceNastenka;
use crate::entity_actor::game_init::{
    AiActionRecord, AiCharacterLog, OfficerOrder, ENTITY_STATE_SCRIPT, ENTITY_SUB_SCRIPT,
    FIGHTMODE_CORNER, FIGHTMODE_CROUCH,
};
use crate::game_housekeeping::GameInlineState;
use crate::human_actor::{blob_log_get, ACTOR_CAR, ACTOR_ENTITY, ACTOR_PLAYER};
use crate::indicators::{IndicatorsState, INDF_SYMBOL};
use crate::original_program::{ScriptEventProgram, SetEventOutcome};
use crate::police_bulletin::{
    PoliceAction, SuspectVehicle, POLICEACTION_MODE_ARREST, POLICEACT_ARREST_CAR,
    POLICEACT_ARREST_FOOT, POLICEACT_SUB_CAR, POLICEACT_SUB_FOOT,
};
use crate::sledovacka::SLEDF_ROBERTEK;

// mafia-re 2a0d9f5 game/actors/C_actor.cpp:1745-1751. Both the dispatch
// delay and a new foot job's look delay draw from the shared game stream.
fn draw(game: &GameInlineState, bound: u32) -> Result<u32, String> {
    game.random_source()
        .next_raw()
        .map(|n| n % bound)
        .ok_or_else(|| "officer arrest lost game random owner".into())
}

impl ActionOwners<'_> {
    /// Single-member, known-suspect branch of MamProVasAkciHosi,
    /// mafia-re 2a0d9f5 game/ai/jp_ai_prislusnici.cpp:1072-1131,1188-1215.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::mission_load_session) fn arrest_player(
        &mut self,
        world: &mut ActorWorld,
        arena: &mut ModelArena,
        vehicles: &mut ScriptVehicleOwners<'_>,
        game: &mut GameInlineState,
        board: &mut AiPoliceNastenka,
        mut hud: Option<&mut IndicatorsState>,
        officer: ActorReferenceId,
        mut program: ScriptEventProgram<'_>,
    ) -> Result<(), String> {
        let player = game
            .get_player()
            .ok_or("ENEMY_ARREST_PLAYER without a player")?;
        if world.actor_type_word(officer).map_err(actor_error)? != ACTOR_ENTITY {
            return Err("ENEMY_ARREST_PLAYER requires an entity".into());
        }
        world.entity(officer).map_err(actor_error)?;
        let now = game.get_game_time() as u32;
        if world.actor_type_word(player).map_err(actor_error)? != ACTOR_PLAYER {
            return Err("ENEMY_ARREST_PLAYER requires a player actor".into());
        }
        let suspect_car = world.human(player).map_err(actor_error)?.car();
        board.note_suspect_vehicle(player, suspect_car);
        let delay = draw(game, 15_000)?;
        let mut action = PoliceAction {
            members: vec![officer],
            suspect: Some(player),
            suspect_car: SuspectVehicle::Known(suspect_car),
            on_foot: suspect_car.is_none(),
            start_time: now,
            last_seen: now,
            block_way_time: (game.get_game_time() as u32).wrapping_add(60_000 + delay),
            id: board.allocate_action_id(),
            ..Default::default()
        };
        let mut group = None;
        for prior in board.actions().iter().filter(|a| a.suspect == Some(player)) {
            let Some(&leader) = prior.members.first() else {
                continue;
            };
            let id = world
                .entity(leader)
                .map_err(actor_error)?
                .game_init_state()
                .group_id;
            if self.groups.groups().iter().any(|g| g.id == id) {
                group = Some(id);
                break;
            }
        }
        let ai = world
            .entity_mut(officer)
            .map_err(actor_error)?
            .game_init_state_mut();
        self.groups.add_officer(group, officer, &mut ai.group_id);
        if let Some(car) = world.human(officer).map_err(actor_error)?.car() {
            if world.actor_type_word(car).map_err(actor_error)? == ACTOR_CAR {
                action.car = Some(car);
            }
        }
        (action.state, action.substate) = if action.car.is_some() {
            (POLICEACT_ARREST_CAR, POLICEACT_SUB_CAR)
        } else {
            (POLICEACT_ARREST_FOOT, POLICEACT_SUB_FOOT)
        };
        let accepted = self.spawn_arrest(
            world,
            arena,
            game,
            officer,
            player,
            &action,
            Some(&mut program),
        )?;
        let mut active = accepted;
        if let Some(car) = action.car.filter(|_| accepted) {
            // Host ownership: a repeated order may retain its own controller.
            // A CAR_HUNT on the same actor, vehicle and target is independent.
            if let Some(entry) = self
                .chase
                .elements_mut()
                .iter_mut()
                .rfind(|entry| entry.car == car)
            {
                active = entry.script_owner == Some(officer)
                    && entry.target == Some(player)
                    && entry.police_action_id.is_some_and(|id| {
                        board.actions().iter().any(|old| {
                            old.id == id
                                && old.members == [officer]
                                && old.car == Some(car)
                                && old.suspect == Some(player)
                                && old.substate == POLICEACT_SUB_CAR
                        })
                    });
                if active {
                    entry.police_action_id = Some(action.id);
                }
            } else {
                self.chase.enable_change_tables(true);
                self.hunt(
                    world,
                    arena,
                    vehicles,
                    hud.as_deref_mut(),
                    officer,
                    car,
                    player,
                    SLEDF_ROBERTEK,
                    30,
                    board.speed_factor(),
                )?;
                let entry = self
                    .chase
                    .elements_mut()
                    .last_mut()
                    .filter(|entry| entry.car == car && entry.script_owner == Some(officer))
                    .ok_or("missing officer chase")?;
                entry.police_action_id = Some(action.id);
            }
            if active {
                world
                    .car_mut(car)
                    .map_err(actor_error)?
                    .set_police_siren(true)?;
            } else {
                let ai = world
                    .entity_mut(officer)
                    .map_err(actor_error)?
                    .game_init_state_mut();
                ai.ai_substate = ENTITY_SUB_POLICE_IDLE;
                ai.ai_state_flags |= AISTATEF_DISMISSED;
            }
        }
        // A refused foot job still exists on the action manager. A refused
        // car order owns no job, vehicle, siren or pursuit.
        if active || action.car.is_none() {
            board.actions_mut().push(action);
        }

        // C_entity::Process, mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:11311-11321.
        // REA ev_de8ea02106 GAME RVAs 0x1225a9-0x122651. ForceAI can have
        // changed the active program and its callback flags in the meantime.
        let entity = world.entity_mut(officer).map_err(actor_error)?;
        entity.program_and_process_mut().1.visibility_bits |= ENTITYF_NOSTATESWITCH;
        let hud = hud.ok_or("ENEMY_ARREST_PLAYER requires session indicators")?;
        hud.add_flags(INDF_SYMBOL);
        hud.set_symbol(2, 1.0);
        if active {
            // The M45 host handles movement, surrender and evasion. This is
            // a direct officer order, independent of the force-arrest bit.
            let gt = &mut vehicles.gameplay;
            gt.police.request_script_arrest(game.player_pos());
            if let Some(patrol) = board.patrol_action.as_mut().filter(|p| p.suspect == player) {
                // Removing a manager case must not withdraw this order too.
                patrol.retain_independent_pursuit();
            }
            gt.police_alert = gt.police.alert_kind();
            gt.police_progress = gt.police.progress();
        }
        Ok(())
    }

    /// mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:14405-14422,14441-14455.
    /// SpawnPolice checked at GAME RVAs 0x1297e0-0x1299c3 (REA
    /// ev_137e475e5973). Event 0x14 takes the log-only exit at 0x1245db
    /// (ev_de8ea02106, 0x1240a0-0x1240d9, 0x1245e4-0x124647).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn spawn_arrest(
        &mut self,
        world: &mut ActorWorld,
        arena: &mut ModelArena,
        game: &mut GameInlineState,
        officer: ActorReferenceId,
        player: ActorReferenceId,
        action: &PoliceAction,
        program: Option<&mut ScriptEventProgram<'_>>,
    ) -> Result<bool, String> {
        let now = game.get_game_time() as u32;
        let ai = world
            .entity_mut(officer)
            .map_err(actor_error)?
            .game_init_state_mut();
        // mafia-re 2a0d9f5 game/ai/jp_ai_actor_history.cpp:19-43,124-135,260-267,300-302
        // and game/ai/jp_ai_entity.cpp:16409-16416,16600-16605.
        let logs = &mut ai.logs.logs;
        if let Some(log) = logs.iter_mut().find(|l| l.character == Some(player)) {
            log.event_time = now;
            log.relation = LOGREL_ENEMY;
        } else {
            logs.push(AiCharacterLog {
                character: Some(player),
                event_time: now,
                tick_time: now,
                relation: LOGREL_ENEMY,
                ..Default::default()
            });
        }
        let fight = &mut ai.fight_modes;
        if fight.enemy != Some(player) {
            fight.invalidate();
            fight.enemy = Some(player);
            for (index, weight) in [(FIGHTMODE_CORNER, 5.0), (FIGHTMODE_CROUCH, 1.5)] {
                let mode = &mut fight.modes[index as usize];
                mode.preffer = weight;
                mode.preffer_time = now;
            }
        }
        ai.police_action_id = action.id;
        // AnalyzeBlob creates a full-strength NEW contact, just like the
        // script path (mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:534-542).
        if let Some(blob) = blob_log_get(
            &world.human(player).map_err(actor_error)?.runtime.blob_log,
            0,
        ) {
            world
                .entity_mut(officer)
                .map_err(actor_error)?
                .game_init_state_mut()
                .sensors
                .sniff_script_blob(player, blob, now)?;
        }
        let manager = &world
            .entity(officer)
            .map_err(actor_error)?
            .game_init_state()
            .action_manager;
        let seated = action.substate == POLICEACT_SUB_CAR;
        if seated || manager.arrest_range(player).is_none() {
            let job = if !seated {
                let target = actor_key(world, arena, player)?;
                Some(OfficerOrder::PoliceAction {
                    target: player,
                    mode: POLICEACTION_MODE_ARREST,
                    target_pos: frame_position(arena, target)?,
                    path_range: 5.0,
                    way_mode: ENTITY_AI_WEBF,
                    start_time: now,
                    look_delay: draw(game, 4_000)?,
                })
            } else {
                None
            };
            if manager.script_job.is_some() {
                stop_order(world, self.follow, officer);
            }
            let manager = &mut world
                .entity_mut(officer)
                .map_err(actor_error)?
                .game_init_state_mut()
                .action_manager;
            manager.clear(false);
            if let Some(officer_order) = job {
                let uid = manager.gen_uid();
                manager.jobs.push(AiActionRecord {
                    action_type: AIACTION_POLICEACTION,
                    uid,
                    officer_order,
                    ..Default::default()
                });
                let modifier = manager.gen_uid();
                manager.modifiers.push(AiActionRecord {
                    action_type: AIACTION_CARJUMP,
                    uid: modifier,
                    parent_uid: uid,
                    officer_order: OfficerOrder::CarJump {
                        flags: CARJUMPF_ASKED,
                    },
                    ..Default::default()
                });
            }
        }
        force_police_ai(
            world,
            game,
            officer,
            program,
            if seated {
                ENTITY_SUB_POLICE_IN_CAR
            } else {
                ENTITY_SUB_POLICE_ACTION
            },
        )
    }
}

// ForceAI's police transition, mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:11898-11941.
fn force_police_ai(
    world: &mut ActorWorld,
    game: &mut GameInlineState,
    officer: ActorReferenceId,
    program: Option<&mut ScriptEventProgram<'_>>,
    substate: i32,
) -> Result<bool, String> {
    // Process leases the issuer's program. A dismount runs after dispatch
    // and can read the returned program on the entity itself.
    let priority = match &program {
        Some(active) => active.ai_priority(),
        None => world
            .entity(officer)
            .map_err(actor_error)?
            .program()
            .and_then(|p| p.runtime())
            .ok_or("officer program unavailable after exit")?
            .fields
            .ai_priority(),
    };
    if priority.is_nan() || priority >= 0.75 {
        return Ok(false);
    }
    let (human, entity) = world.human_and_entity_mut(officer).map_err(actor_error)?;
    let state = entity.game_init_state().ai_state;
    if state == ENTITY_STATE_PANIC && entity.script_flags() & ESCRIPTF_AZ_PO_PANICE != 0 {
        return Ok(false);
    }
    if state == ENTITY_STATE_SCRIPT {
        if human.carrying_box() {
            return Err("ForceAI requires a carried box drop".into());
        }
        if entity.script_flags() & ESCRIPTF_JOB_DONE == 0
            && entity
                .game_init_state()
                .script_speech
                .is_some_and(|(speaker, _)| speaker == officer)
        {
            entity.game_init_state_mut().script_speech = None;
            flags(entity, TALKING, 0);
        }
        if entity.game_init_state().ai_substate == ENTITY_SUB_SCRIPT
            && program
                .ok_or("ForceAI requires the active script")?
                .begin_ai(entity.program_and_process_mut().1)?
                == SetEventOutcome::Started
        {
            world
                .set_actor_act_state(officer, ACTSTATE_ACTIVE, Some(game.act_state_changed_mut()))
                .map_err(actor_error)?;
        }
    }
    let (human, entity) = world.human_and_entity_mut(officer).map_err(actor_error)?;
    let ai = entity.game_init_state_mut();
    if ai.ai_state != ENTITY_STATE_POLICE {
        ai.ai_state_flags = 0;
        if human.runtime.anim_set == 3 {
            human.apply_do_shock_up();
        }
        human.runtime.anim_set = 0;
        human.pose_null_rotate();
    }
    ai.ai_state = ENTITY_STATE_POLICE;
    ai.ai_substate = substate;
    ai.ai_state_priority = 1.0;
    ai.ai_state_param = 0.0;
    Ok(true)
}
