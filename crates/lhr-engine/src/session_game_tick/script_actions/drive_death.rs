//! A lethal hit can release the driver's USECAR seat before the chase
//! manager's next pass. The seat owner and the waiting issuer can differ.
#![forbid(unsafe_code)]

use super::super::{ActorProgramKind, MissionScriptTickReport, MissionScriptTickState};
use super::{actor_error, ActorReferenceId, MissionLoadSession};
use crate::original_program::ScriptDriveDeath;
use crate::sledovacka::SledovackaStatus;

impl MissionLoadSession {
    /// Host ordering around the live seat release. Reference driver death
    /// latch and seat check: mafia-re 2a0d9f5 game/actors/C_human.cpp:4397-4401,
    /// game/ai/C_sledovacka.cpp:1996-2014 (Game.exe RVAs 0xa85c8-0xa864a).
    pub(in crate::mission_load_session::game_tick) fn stop_dying_script_drives(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<Option<ScriptDriveDeath>, String> {
        if self.sledovacka.elements().is_empty() {
            return Ok(None);
        }
        let seated = self
            .action_world()?
            .human(actor)
            .map_err(actor_error)?
            .car();
        let mut held = None;
        for i in (0..self.sledovacka.elements().len()).rev() {
            let entry = &self.sledovacka.elements()[i];
            let Some(owner) = entry.script_owner else {
                continue;
            };
            let car = entry.car;
            let world = self.action_world()?;
            let driving = seated == Some(car)
                && world.car(car).map_err(actor_error)?.seat_owner(0) == Some(actor);
            if owner != actor && !driving {
                continue;
            }
            if owner == actor {
                let entity = world.entity(actor).map_err(actor_error)?;
                if entity.game_init_state().command_state == 1 {
                    if let Some(call) = entity.program().and_then(|p| p.held_drive_death(car)) {
                        held = Some(call);
                    }
                }
            }
            self.sledovacka
                .set_action_status(car, SledovackaStatus::DriverDead);
            // A live issuer polls DRIVER_DEAD. A dying issuer can never
            // poll again, so remove its element before the existing event.
            if owner == actor {
                self.retire_script_drive(car)?;
            } else {
                self.stop_host_drive(car)?;
            }
        }
        Ok(held)
    }

    /// mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:7957-7969,10199-10210,
    /// 10299-10306. Game.exe RVAs 0x120788-0x1207d5 and 0x120a8d-0x120ac2:
    /// Death targets the *issuer*. It does not charge a second lethal hit.
    pub(in crate::mission_load_session) fn script_drive_death(
        &mut self,
        state: &mut MissionScriptTickState,
        report: &mut MissionScriptTickReport,
        call: ScriptDriveDeath,
    ) -> Result<(), String> {
        if !self
            .action_world()?
            .actor_dead(call.issuer)
            .map_err(actor_error)?
        {
            self.finish_human_death(state, report, call.issuer)?;
        }
        self.finish_held_drive_death(state, call)
    }

    pub(in crate::mission_load_session::game_tick) fn finish_held_drive_death(
        &mut self,
        state: &MissionScriptTickState,
        call: ScriptDriveDeath,
    ) -> Result<(), String> {
        if state.is_actor_paused(call.issuer, ActorProgramKind::Entity) {
            return Ok(());
        }
        let entity = self
            .action_world_mut()?
            .entity_mut(call.issuer)
            .map_err(actor_error)?;
        entity.game_init_state_mut().command_state = 0;
        entity
            .program_and_process_mut()
            .0
            .ok_or("drive death program missing")?
            .finish_drive_death(call)
            .map_err(|error| format!("drive death return: {error:?}"))
    }
}
