//! A scripted arrest borrows one live hunt. An action can still refer to
//! its cruiser after the chase has ended and the officer has dismounted.
#![forbid(unsafe_code)]

use super::super::borrow_actions;
use super::{actor_error, ActorReferenceId, MissionLoadSession, PoliceAction};
use crate::ai_entity_core::{ENTITY_SUB_POLICE_GET_OUT, ENTITY_SUB_POLICE_IN_CAR};
use crate::police_bulletin::{POLICEACT_SUB_CAR, POLICEACT_SUB_FOOT};
use crate::sledovacka::{SledovackaElement, SledovackaStatus};

pub(super) fn driving(action: &PoliceAction) -> Option<ActorReferenceId> {
    action.car.filter(|_| action.substate == POLICEACT_SUB_CAR)
}

fn owns_hunt(action: &PoliceAction, officer: ActorReferenceId, entry: &SledovackaElement) -> bool {
    entry.police_action_id == Some(action.id)
        && entry.script_owner == Some(officer)
        && entry.target == action.suspect
}

impl MissionLoadSession {
    /// Validate the assignment before the host driver can spend another
    /// frame moving a vehicle on a superseded order.
    pub(super) fn officer_still_seated(
        &self,
        action: &PoliceAction,
        officer: ActorReferenceId,
        car: ActorReferenceId,
    ) -> Result<bool, String> {
        let world = self.action_world()?;
        let ai = world
            .entity(officer)
            .map_err(actor_error)?
            .game_init_state();
        if world.actor_dead(car).map_err(actor_error)?
            || self
                .resolve_live_actor_frame(car)
                .is_some_and(|frame| self.gameplay_tick.vehicle_disabled(frame))
            || world.human(officer).map_err(actor_error)?.car() != Some(car)
            || self.script_human_seat(officer).is_none()
        {
            return Ok(false);
        }
        let entry = self
            .sledovacka
            .elements()
            .iter()
            .rfind(|entry| entry.car == car);
        Ok(if action.substate == POLICEACT_SUB_CAR {
            ai.ai_substate == ENTITY_SUB_POLICE_IN_CAR
                && entry.is_some_and(|e| owns_hunt(action, officer, e))
        } else {
            ai.ai_substate == ENTITY_SUB_POLICE_GET_OUT && entry.is_none()
        })
    }

    pub(super) fn release_officer_car(
        &mut self,
        index: usize,
        officer: ActorReferenceId,
    ) -> Result<(), String> {
        let action = &self.ai_manager.police.actions()[index];
        let Some(car) = driving(action) else {
            return Ok(());
        };
        let entry = self
            .sledovacka
            .elements()
            .iter()
            .rfind(|entry| entry.car == car);
        let owned = entry.is_some_and(|e| owns_hunt(action, officer, e));
        if !owned && entry.is_some_and(|e| e.police_action_id.is_some()) {
            // A replacement police action now owns both the siren and radar.
            return Ok(());
        }
        let clear_radar = owned || entry.is_none();
        if owned {
            self.sledovacka.enable_change_tables(true);
            self.retire_script_drive(car)?;
        }
        self.action_world_mut()?
            .car_mut(car)
            .map_err(actor_error)?
            .set_police_siren(false)?;
        if clear_radar {
            if let Some(hud) = &mut self.indicators {
                hud.radar_remove_car(car);
            }
        }
        Ok(())
    }

    /// mafia-re 2a0d9f5 game/ai/jp_ai_prislusnici.cpp:704-735.
    /// REA ev_06d09bb3b315 GAME RVAs 0x13aff8-0x13b13b, table 0x13b228.
    /// A failed chase ends the order. The other terminal states request
    /// GET_OUT below 0.5 m/s, once, before the live door/seat check.
    pub(super) fn advance_officer_car(
        &mut self,
        index: usize,
        officer: ActorReferenceId,
        player: ActorReferenceId,
    ) -> Result<bool, String> {
        let action = &self.ai_manager.police.actions()[index];
        let Some(car) = action.car else {
            return Ok(true);
        };
        let world = self.action_world()?;
        let entity = world.entity(officer).map_err(actor_error)?;
        if entity.is_ai_blocked() {
            return Ok(false);
        }
        if action.substate == POLICEACT_SUB_CAR {
            let status = self.sledovacka.action_status(car);
            if status == SledovackaStatus::Failed as u32 {
                self.finish_officer_arrest(index, officer)?;
                return Ok(false);
            }
            let stranded = status == SledovackaStatus::DriverDead as u32
                || status == SledovackaStatus::NoEnergy as u32;
            if !stranded && status != SledovackaStatus::Done as u32 {
                return Ok(true);
            }
            let speed = world
                .car_speed(car)
                .map_err(actor_error)?
                .ok_or("missing officer car speed")?;
            if !speed.is_finite() || speed >= 0.5 {
                return Ok(true);
            }
            self.release_officer_car(index, officer)?;
            // ENTITY_EVENT_POLICE_GET_OUT, mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:12125-12128.
            // REA ev_de8ea02106 GAME RVAs 0x12444b-0x124462.
            self.action_world_mut()?
                .entity_mut(officer)
                .map_err(actor_error)?
                .game_init_state_mut()
                .ai_substate = ENTITY_SUB_POLICE_GET_OUT;
            self.ai_manager.police.actions_mut()[index].substate = POLICEACT_SUB_FOOT;
            if stranded {
                self.police_init
                    .apply_block_way_for_alerted_kill(player.identity());
            }
            self.action_world_mut()?
                .car_mut(car)
                .map_err(actor_error)?
                .set_must_steal(true)?;
        } else if entity.game_init_state().ai_substate != ENTITY_SUB_POLICE_GET_OUT {
            return Ok(true);
        }

        // The host runs the existing safe USECAR exit in place of the
        // native unlink job. A blocked door keeps GET_OUT for the next tick.
        // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:1641-1682.
        // REA ev_57d105ea74da GAME RVAs 0x109637-0x1096e4.
        let human = self.action_world()?.human(officer).map_err(actor_error)?;
        let blocking = human
            .animation_machine()
            .playback()
            .is_some_and(|p| p.ext_on && p.ext_blocks_ready);
        if !human.is_ready(blocking) || !self.exit_script_passenger(officer, car)? {
            return Ok(false);
        }
        self.release_actor_script_activity(officer);
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("officer world unavailable")?
            .content
            .actors
            .world;
        let accepted = borrow_actions!(self).spawn_arrest(
            world,
            &mut self.arena,
            &mut self.game_inline,
            officer,
            player,
            &self.ai_manager.police.actions()[index],
            None,
        )?;
        if !accepted {
            self.finish_officer_arrest(index, officer)?;
        }
        Ok(accepted)
    }
}
