//! A modal menu can interrupt CALLSUBROUTINE several globals deep.
//! Keep the original return tickets alive, then continue the exact leaf.
//! This is host scheduling support for the synchronous PC menu call.
#![forbid(unsafe_code)]

use super::{MenuState, MissionLoadSession, ScriptMenuSession, ScriptMenuTicket};
use crate::mission_content_loading::NamedGlobalProgramError;
use crate::mission_load_session::{
    GameInitProgramDiagnostic, SessionGameDiffPrograms, GAME_INIT_PROGRAM_LOCALES,
};
use crate::original_program::GlobalReturn;
use crate::script_scheduler::DispatchBudget;

pub(crate) struct SuspendedGlobal {
    name: Box<[u8]>,
    remaining: usize,
    pub(crate) index: usize,
    pub(crate) callers: Vec<(usize, GlobalReturn)>,
    pub(crate) ticket: ScriptMenuTicket,
}

impl ScriptMenuSession {
    pub(crate) fn suspend_global(
        &mut self,
        name: &[u8],
        index: usize,
        callers: Vec<(usize, GlobalReturn)>,
        ticket: &ScriptMenuTicket,
        remaining: usize,
    ) -> Result<(), NamedGlobalProgramError> {
        if self.global.is_some() || self.active_ticket() != Some(ticket) {
            return Err(NamedGlobalProgramError::SuspendedCallerUnavailable);
        }
        self.global = Some(SuspendedGlobal {
            name: name.into(),
            remaining,
            index,
            callers,
            ticket: ticket.clone(),
        });
        Ok(())
    }

    pub(crate) fn resume_global(
        &mut self,
        name: &[u8],
    ) -> Result<Option<SuspendedGlobal>, NamedGlobalProgramError> {
        let Some(global) = self.global.as_ref() else {
            if !matches!(self.state, MenuState::Idle) {
                return Err(NamedGlobalProgramError::GameOwner(
                    "an actor script menu is blocking global dispatch".into(),
                ));
            }
            return Ok(None);
        };
        if self.returned_ticket() != Some(&global.ticket) || global.name.as_ref() != name {
            return Err(NamedGlobalProgramError::GameOwner(
                "script menu is blocking the current global program".into(),
            ));
        }
        Ok(self.global.take())
    }
}

impl MissionLoadSession {
    pub(super) fn resume_script_menu_global(&mut self) -> Result<(), String> {
        let Some(global) = &self.script_menu.global else {
            return Ok(());
        };
        let name = global.name.clone();
        // The outstanding instruction was already charged on entry. Only
        // its ticket check is free on return, even after nested menu calls.
        let mut budget = DispatchBudget::new(global.remaining + 1)
            .map_err(|error| format!("script menu dispatch budget: {error:?}"))?;
        let initial = self.game_init_programs.initialized
            && self.game_init_programs.game_init_start.is_none()
            && name.as_ref() == b"GameInitStart";
        let result = self
            .run_owned_global_program_in_world(
                &name,
                &mut SessionGameDiffPrograms,
                &mut budget,
                &mut GameInitProgramDiagnostic,
                GAME_INIT_PROGRAM_LOCALES,
            )
            .map_err(|error| format!("script menu global continuation: {error:?}"));
        if initial {
            self.game_init_programs.budget_remaining = Some(budget.remaining());
            if result.is_err() || !self.script_menu.global_suspended() {
                self.game_init_programs.game_init_start = Some(result.clone());
                if result.is_ok() && self.game_init_programs.end_requested {
                    return self.run_game_init_end();
                }
            }
        } else if name.as_ref() == b"GameInitEnd" && self.game_init_programs.end_requested {
            return self.record_game_init_end(result, budget.remaining());
        }
        result.map(|_| ())
    }
}
