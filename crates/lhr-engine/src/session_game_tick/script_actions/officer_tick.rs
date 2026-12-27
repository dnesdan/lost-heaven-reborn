//! Host pursuit for a real scripted officer. Uses the same on-foot sweep,
//! visibility ray and surrender meter as the rest of the session. This is
//! not the native police action planner, dialogue or car interception AI.
#![forbid(unsafe_code)]

use super::super::pursuit::visible;
use super::{
    actor_error, actor_key, flags, frame_position, live_human, separation, ActorProgramKind,
    ActorReferenceId, ActorWorld, MissionLoadSession, MissionScriptTickReport,
    MissionScriptTickState, ModelArena, ACTSTATE_ACTIVE, RUN,
};
use crate::ai_entity_core::{
    AISTATEF_DISMISSED, ENTITY_STATE_BLOCKED, ENTITY_STATE_POLICE, ENTITY_SUB_POLICE_ACTION,
    ENTITY_SUB_POLICE_GET_OUT, ENTITY_SUB_POLICE_IDLE, ENTITY_SUB_POLICE_IN_CAR, ESCRIPTF_HIDDEN,
};
use crate::entity_actor::game_init::OfficerOrder;
use crate::police_bulletin::{PoliceAction, POLICEACT_ARREST_CAR, POLICEACT_ARREST_FOOT};

#[path = "officer_car.rs"]
mod officer_car;
use officer_car::driving;

// Each EntityBlock level adds ENTITY_STATE_BLOCKED to the live state.
// The owner survives nested blocks, while position() requires an awake AI.
fn police_state(state: u32) -> bool {
    state % ENTITY_STATE_BLOCKED == ENTITY_STATE_POLICE
}

fn assignment(action: &PoliceAction) -> Option<(ActorReferenceId, ActorReferenceId)> {
    if !matches!(action.state, POLICEACT_ARREST_CAR | POLICEACT_ARREST_FOOT) {
        return None;
    }
    let &[officer] = action.members.as_slice() else {
        return None;
    };
    Some((officer, action.suspect?))
}

fn position(
    world: &ActorWorld,
    arena: &mut ModelArena,
    action: &PoliceAction,
    officer: ActorReferenceId,
) -> Result<Option<[f32; 3]>, String> {
    let entity = world.entity(officer).map_err(actor_error)?;
    let ai = entity.game_init_state();
    if ai.police_action_id != action.id
        || ai.ai_state != ENTITY_STATE_POLICE
        || entity.script_flags() & ESCRIPTF_HIDDEN != 0
        || world.actor_act_state_word(officer).map_err(actor_error)? != ACTSTATE_ACTIVE
        || live_human(world, officer).is_err()
    {
        return Ok(None);
    }
    let human = world.human(officer).map_err(actor_error)?;
    let actor = match driving(action) {
        Some(car)
            if ai.ai_substate == ENTITY_SUB_POLICE_IN_CAR
                && human.car() == Some(car)
                && !world.actor_dead(car).map_err(actor_error)? =>
        {
            car
        }
        None if ai.ai_substate == ENTITY_SUB_POLICE_ACTION && human.car().is_none() => officer,
        _ => return Ok(None),
    };
    let frame = actor_key(world, arena, actor)?;
    if !arena.graph.frame_is_on(frame).unwrap_or(false) {
        return Ok(None);
    }
    frame_position(arena, frame).map(Some)
}

impl MissionLoadSession {
    pub(in crate::mission_load_session::game_tick) fn has_ordered_arrest(&self) -> bool {
        let (Some(player), Some(loader)) = (self.game_inline.get_player(), self.loader.as_ref())
        else {
            return false;
        };
        let world = &loader.content.actors.world;
        self.ai_manager.police.actions().iter().any(|action| {
            let Some((officer, suspect)) = assignment(action) else {
                return false;
            };
            suspect == player
                && live_human(world, officer).is_ok()
                && world.entity(officer).is_ok_and(|entity| {
                    let ai = entity.game_init_state();
                    ai.police_action_id == action.id && police_state(ai.ai_state)
                })
        })
    }

    /// Camera-independent proximity of active actors, measured from their
    /// current scene frames. A seated officer can keep contact but cannot
    /// fill the arrest meter from a cruiser.
    pub(in crate::mission_load_session::game_tick) fn nearest_ordered_officer(
        &mut self,
        player_pos: [f32; 3],
        in_car: bool,
    ) -> Option<f32> {
        let player = self.game_inline.get_player()?;
        let world = &self.loader.as_ref()?.content.actors.world;
        let mut nearest = None::<f32>;
        for action in self.ai_manager.police.actions() {
            let Some((officer, suspect)) = assignment(action) else {
                continue;
            };
            if suspect != player || driving(action).is_some() != in_car {
                continue;
            }
            let Ok(Some(pos)) = position(world, &mut self.arena, action, officer) else {
                continue;
            };
            if (pos[1] - player_pos[1]).abs() > 2.5 || !visible(&self.collision, pos, player_pos) {
                continue;
            }
            if let Ok((_, sq, _)) = separation(pos, player_pos) {
                nearest = Some(nearest.map_or(sq, |best| best.min(sq)));
            }
        }
        nearest.map(f32::sqrt)
    }

    /// Run before movement, even for an isolated program. Suspending a
    /// script must not leave a dead or superseded owner driving its car.
    pub(super) fn retire_lost_officer_orders(
        &mut self,
        state: &mut MissionScriptTickState,
        report: &mut MissionScriptTickReport,
    ) {
        for index in (0..self.ai_manager.police.actions().len()).rev() {
            let action = &self.ai_manager.police.actions()[index];
            let Some((officer, player)) = assignment(action) else {
                continue;
            };
            let result = match self.officer_order_ended(action, officer, player) {
                Ok(false) => continue,
                Ok(true) => self.finish_officer_arrest(index, officer),
                Err(reason) => Err(reason),
            };
            if let Err(reason) = result {
                self.record_action_error(state, report, officer, None, reason);
            }
        }
    }

    fn officer_order_ended(
        &self,
        action: &PoliceAction,
        officer: ActorReferenceId,
        player: ActorReferenceId,
    ) -> Result<bool, String> {
        let world = self.action_world()?;
        let ai = world
            .entity(officer)
            .map_err(actor_error)?
            .game_init_state();
        let police = police_state(ai.ai_state);
        if ai.police_action_id != action.id
            || self.game_inline.get_player() != Some(player)
            || live_human(world, officer).is_err()
            || world.actor_dead(player).map_err(actor_error)?
            || self.gameplay_tick.combat.game_over
            || (police && !self.gameplay_tick.police.siren_active())
        {
            return Ok(true);
        }
        if let Some(car) = action.car {
            if !police {
                return Ok(true);
            }
            if driving(action).is_some() || ai.ai_substate == ENTITY_SUB_POLICE_GET_OUT {
                return Ok(!self.officer_still_seated(action, officer, car)?);
            }
        }
        Ok(ai.action_manager.arrest_range(player).is_none())
    }

    pub(super) fn tick_officer_arrests(
        &mut self,
        state: &mut MissionScriptTickState,
        report: &mut MissionScriptTickReport,
        dt_ms: u32,
    ) {
        for index in (0..self.ai_manager.police.actions().len()).rev() {
            let Some((officer, player)) = assignment(&self.ai_manager.police.actions()[index])
            else {
                continue;
            };
            if state.is_actor_paused(officer, ActorProgramKind::Entity) {
                continue;
            }
            if let Err(reason) = self.advance_officer_arrest(index, officer, player, dt_ms) {
                self.record_action_error(state, report, officer, None, reason);
            }
        }
    }

    fn advance_officer_arrest(
        &mut self,
        index: usize,
        officer: ActorReferenceId,
        player: ActorReferenceId,
        dt_ms: u32,
    ) -> Result<(), String> {
        if !self.advance_officer_car(index, officer, player)? {
            return Ok(());
        }
        let world = &self
            .loader
            .as_ref()
            .ok_or("officer world unavailable")?
            .content
            .actors
            .world;
        let action = &self.ai_manager.police.actions()[index];
        let ai = world
            .entity(officer)
            .map_err(actor_error)?
            .game_init_state();
        let foot_job = ai.action_manager.arrest_range(player);
        let Some(from) = position(world, &mut self.arena, action, officer)? else {
            return Ok(());
        };
        let suspect_car = world.human(player).map_err(actor_error)?.car();
        let target = suspect_car.unwrap_or(player);
        if world.actor_dead(target).map_err(actor_error)? {
            return Ok(());
        }
        let target_frame = actor_key(world, &self.arena, target)?;
        let goal = frame_position(&mut self.arena, target_frame)?;
        let (_, sq, _) = separation(from, goal)?;
        let on_foot = driving(action).is_none();
        // Host observation uses the same local range as a recruited patrol.
        // Dispatch alone must never fabricate a visual contact for VLVP.
        if sq <= 45.0 * 45.0 && visible(&self.collision, from, goal) {
            let now = self.game_inline.get_game_time() as u32;
            self.ai_manager
                .police
                .note_suspect_vehicle(player, suspect_car);
            let action = &mut self.ai_manager.police.actions_mut()[index];
            action.last_seen = now;
            action.last_pos = goal;
            action.last_pos_time = now;
            let ai = self
                .action_world_mut()?
                .entity_mut(officer)
                .map_err(actor_error)?
                .game_init_state_mut();
            if let Some(log) = ai
                .logs
                .logs
                .iter_mut()
                .find(|log| log.character == Some(player))
            {
                log.seen_time = now;
            }
        }
        if on_foot {
            let frame = actor_key(self.action_world()?, &self.arena, officer)?;
            if !self.animation_holds_order(officer, frame) {
                self.walk_script_order(
                    officer,
                    goal,
                    foot_job.ok_or("missing officer job")?,
                    false,
                    true,
                    dt_ms,
                )?;
            }
        }
        Ok(())
    }

    pub(super) fn release_officer_arrests(&mut self) {
        for index in (0..self.ai_manager.police.actions().len()).rev() {
            if let Some((officer, _)) = assignment(&self.ai_manager.police.actions()[index]) {
                // Preserve a failed vehicle restore for the drive release path.
                let _ = self.finish_officer_arrest(index, officer);
            }
        }
    }

    fn finish_officer_arrest(
        &mut self,
        index: usize,
        officer: ActorReferenceId,
    ) -> Result<(), String> {
        self.release_officer_car(index, officer)?;
        let action = &self.ai_manager.police.actions()[index];
        let id = action.id;
        if let Some(car) = action.car {
            let world = self.action_world()?;
            if world.actor_dead(car).map_err(actor_error)?
                && world.human(officer).map_err(actor_error)?.car() == Some(car)
            {
                let ride = world
                    .entity(officer)
                    .map_err(actor_error)?
                    .game_init_state()
                    .script_passenger;
                if let Some(ride) = ride.filter(|r| r.car == car) {
                    self.release_script_passenger(officer, ride);
                } else if self.script_human_seat(officer).is_some() {
                    self.leave_gameplay_seat(Some(officer))?;
                }
            }
        }
        let world = self.action_world_mut()?;
        // Foot POLICE_NOCAR -> POLICE_LEAVE. See mafia-re 2a0d9f5
        // game/ai/jp_ai_prislusnici.cpp:37-61 and game/ai/jp_ai_entity.cpp:12075-12100,12134-12140.
        // REA ev_de8ea02106 GAME RVAs 0x1240da-0x124119, 0x1242cf-0x12438f.
        // The host also retires a car order when the whole response ends.
        let (human, entity) = world.human_and_entity_mut(officer).map_err(actor_error)?;
        let ai = entity.game_init_state_mut();
        if ai.police_action_id == id {
            if police_state(ai.ai_state)
                && matches!(
                    ai.ai_substate,
                    ENTITY_SUB_POLICE_IN_CAR | ENTITY_SUB_POLICE_GET_OUT | ENTITY_SUB_POLICE_ACTION
                )
            {
                ai.action_manager.clear(false);
                ai.ai_substate = ENTITY_SUB_POLICE_IDLE;
                ai.ai_state_flags |= AISTATEF_DISMISSED;
                ai.walk_dir = [0.0; 3];
                ai.script_walking = 0;
                human.stop_script_motion();
                flags(entity, RUN, 0);
            } else {
                // The priority gate can reject ForceAI after queuing a job.
                // A later ForceScript or replacement job owns its own motion.
                let manager = &mut ai.action_manager;
                manager
                    .jobs
                    .retain(|job| !matches!(job.officer_order, OfficerOrder::PoliceAction { .. }));
                manager
                    .modifiers
                    .retain(|job| !matches!(job.officer_order, OfficerOrder::CarJump { .. }));
            }
        }
        self.ai_manager.police.actions_mut().remove(index);
        Ok(())
    }
}
