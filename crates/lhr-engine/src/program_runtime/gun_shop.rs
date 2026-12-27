//! GUNSHOP_MENU in C_program::Process (GAME RVA 0x6d3b0).
#![forbid(unsafe_code)]

use super::menu::ScriptMenuKind;
use super::{
    ActorReferenceId, Process, ResetState, RuntimeBackend, RuntimeError, ScriptMenuTicket,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ScriptGunShopCall {
    Open {
        ticket: ScriptMenuTicket,
        player: ActorReferenceId,
    },
    Resume(ScriptMenuTicket),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GunShopStatus {
    Open,
    Returned,
}

impl<B: RuntimeBackend> Process<'_, B> {
    /// mafia-re 2a0d9f5 game/mission/C_program.cpp:4553-4561. ExecuteMenu
    /// holds the original inventory. ConsoleClear and the fresh player read
    /// for ChangeWeaponModel are part of the session's return, before NextCommand.
    pub(super) fn dispatch_gun_shop(&mut self, state: &ResetState) -> Result<(), RuntimeError> {
        let call = match &self.flags.script_menu {
            Some(ticket) => ScriptGunShopCall::Resume(ticket.clone()),
            None => {
                let Some(player) = self.backend.script_player()? else {
                    return Ok(());
                };
                let ticket = ScriptMenuTicket::new(
                    ScriptMenuKind::GunShop,
                    *self.owner,
                    state.program_counter,
                );
                ScriptGunShopCall::Open { ticket, player }
            }
        };
        let result = self.backend.script_gun_shop(&call)?;
        self.flags.script_menu = match (result, call) {
            (GunShopStatus::Open, ScriptGunShopCall::Open { ticket, .. })
            | (GunShopStatus::Open, ScriptGunShopCall::Resume(ticket)) => Some(ticket),
            (GunShopStatus::Returned, _) => None,
        };
        Ok(())
    }
}
