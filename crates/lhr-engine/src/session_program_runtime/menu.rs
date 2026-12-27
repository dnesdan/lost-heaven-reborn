//! A single synchronous script menu owns the session until it returns.
//! Neither menu state nor suspended scripts belong to a saved garage roster.
#![forbid(unsafe_code)]

use super::{garage::GarageManagerRequest, gun_shop::GunShopRequest, MissionLoadSession};
use crate::original_program::{RuntimeError, ScriptMenuTicket};
use crate::script_scheduler::ActorReferenceId;

#[path = "menu/global.rs"]
mod global;

#[derive(Default)]
pub(crate) struct ScriptMenuSession {
    pub(super) state: MenuState,
    global: Option<global::SuspendedGlobal>,
}

#[derive(Default)]
pub(super) enum MenuState {
    #[default]
    Idle,
    Garage(GarageManagerRequest),
    GunShop(GunShopRequest),
    /// GM_GameFailed blocks the VM until the host leaves this scene.
    Failed {
        text_id: i32,
    },
    /// Retire the menu before any irreversible return effects. Unwinding
    /// cannot replay the callback or deliver a false successful response.
    Closing,
    Returned {
        ticket: ScriptMenuTicket,
        result: Result<(), String>,
    },
}

impl ScriptMenuSession {
    pub(crate) fn game_failed(&mut self, text_id: i32) -> Result<(), String> {
        if !matches!(self.state, MenuState::Idle) {
            return Err("mission failure while a script menu is already active".into());
        }
        self.state = MenuState::Failed { text_id };
        Ok(())
    }

    pub(super) fn global_suspended(&self) -> bool {
        self.global.is_some()
    }

    fn active_ticket(&self) -> Option<&ScriptMenuTicket> {
        match &self.state {
            MenuState::Garage(request) => Some(&request.ticket),
            MenuState::GunShop(request) => Some(&request.ticket),
            _ => None,
        }
    }

    fn returned_ticket(&self) -> Option<&ScriptMenuTicket> {
        match &self.state {
            MenuState::Returned { ticket, .. } => Some(ticket),
            _ => None,
        }
    }

    pub(super) fn is_open(&self) -> bool {
        self.active_ticket().is_some()
            || matches!(self.state, MenuState::Closing | MenuState::Failed { .. })
    }

    /// Input runs before the VM. Even after close, a shot or horn must
    /// not redirect the caller's PC before it consumes the menu reply.
    pub(super) fn blocks_player_input(&self) -> bool {
        !matches!(self.state, MenuState::Idle)
    }

    /// A caller later in the actor list must consume its result before
    /// earlier actors get a chance to change the inventory or open a menu.
    pub(crate) fn blocks_actor(&self, actor: ActorReferenceId) -> bool {
        self.is_open()
            || self
                .returned_ticket()
                .is_some_and(|ticket| ticket.owner() != Some(actor))
    }

    /// Once the active list has been visited, an unclaimed reply means
    /// the exact caller disappeared, stopped or was replaced. Retire only
    /// that reply so a lost actor cannot keep the whole session blocked.
    pub(super) fn finish_actor_pass(&mut self) -> Result<(), String> {
        let Some(ticket) = self.returned_ticket() else {
            return Ok(());
        };
        let Some(owner) = ticket.owner() else {
            return Err("unclaimed global script menu return".into());
        };
        let pc = ticket.pc();
        let MenuState::Returned { result, .. } = std::mem::take(&mut self.state) else {
            unreachable!()
        };
        result?;
        Err(format!(
            "script menu caller unavailable: {owner:?} at PC {pc}"
        ))
    }

    pub(super) fn take_return(
        &mut self,
        expected: &ScriptMenuTicket,
    ) -> Result<bool, RuntimeError> {
        if self.returned_ticket() != Some(expected) {
            return Ok(false);
        }
        let MenuState::Returned { result, .. } = std::mem::take(&mut self.state) else {
            unreachable!()
        };
        result.map_err(RuntimeError::Effect)?;
        Ok(true)
    }
}

impl MissionLoadSession {
    /// Text ID from the blocked ENDOFMISSION. Zero still opens the menu.
    pub fn mission_failure(&self) -> Option<i32> {
        match self.script_menu.state {
            MenuState::Failed { text_id } => Some(text_id),
            _ => None,
        }
    }

    /// The original failure dialog returns into ENDOFMISSION. The window
    /// host also presents these choices on a campaign death without a VM
    /// dialog. Both paths close this session before any further actor pass.
    /// mafia-re 2a0d9f5 game/mission/C_program.cpp:4939-4957.
    pub fn choose_failure_action(&mut self, retry: bool) -> bool {
        if !self.campaign_failed()
            || self.game_inline.mission_end_flags().game_done
            || !matches!(
                self.script_menu.state,
                MenuState::Idle | MenuState::Failed { .. }
            )
        {
            return false;
        }
        self.script_menu.state = MenuState::Closing;
        // Death can supersede a CHANGE_MISSION issued in the same frame.
        self.game_inline.set_mission_passed(false);
        self.game_inline.set_mission_end(if retry { 2 } else { 1 });
        if let Some(hud) = &mut self.indicators {
            hud.fade_in_out(false, 0, 0);
        }
        true
    }

    pub(super) fn return_script_menu(
        &mut self,
        ticket: ScriptMenuTicket,
        finish: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        self.script_menu.state = MenuState::Closing;
        let result = finish(self);
        self.script_menu.state = MenuState::Returned {
            ticket,
            result: result.clone(),
        };
        // Global callers continue synchronously. An embedded program consumes
        // its ticket on its next dispatch through the normal actor lease.
        self.resume_script_menu_global()?;
        result
    }
}
