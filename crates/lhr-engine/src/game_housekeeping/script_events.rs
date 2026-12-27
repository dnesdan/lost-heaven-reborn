//! The event address belongs to the caller's backend. A live actor slot
//! always carries its generation. It cannot alias an external program key.
#![forbid(unsafe_code)]

use super::{GameInlineState, ScriptEventBackend};
use crate::script_scheduler::ActorReferenceId;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GameScriptEvent {
    Timeout,
    PlayerFire,
    PlayerHorn,
    WaterFall,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Recipient {
    External(u32),
    Actor(ActorReferenceId),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct EventBinding {
    recipient: Option<Recipient>,
    event: i32,
}

impl EventBinding {
    pub(super) fn external(program: u32, event: i32) -> Self {
        Self {
            recipient: (program != 0).then_some(Recipient::External(program)),
            event,
        }
    }

    pub(super) fn external_pair(self) -> (u32, i32) {
        let program = match self.recipient {
            Some(Recipient::External(key)) => key,
            _ => 0,
        };
        (program, self.event)
    }

    pub(super) fn fire_external(self, backend: &mut impl ScriptEventBackend) -> bool {
        let Some(Recipient::External(key)) = self.recipient else {
            return false;
        };
        backend.set_event(key, self.event);
        true
    }
}

impl GameInlineState {
    pub(crate) fn register_script_event(
        &mut self,
        kind: GameScriptEvent,
        actor: Option<ActorReferenceId>,
        event: i32,
    ) {
        let binding = match kind {
            GameScriptEvent::Timeout => &mut self.timeout,
            GameScriptEvent::PlayerFire => &mut self.player_fire,
            GameScriptEvent::PlayerHorn => &mut self.player_horn,
            GameScriptEvent::WaterFall => &mut self.player_wfall,
        };
        *binding = EventBinding {
            recipient: actor.map(Recipient::Actor),
            event: if actor.is_some() { event } else { 0 },
        };
    }

    pub(crate) fn script_recipient(
        &self,
        kind: GameScriptEvent,
    ) -> Option<(ActorReferenceId, i32)> {
        let binding = match kind {
            GameScriptEvent::Timeout => self.timeout,
            GameScriptEvent::PlayerFire => self.player_fire,
            GameScriptEvent::PlayerHorn => self.player_horn,
            GameScriptEvent::WaterFall => self.player_wfall,
        };
        match binding.recipient {
            Some(Recipient::Actor(actor)) => Some((actor, binding.event)),
            _ => None,
        }
    }

    // mafia-re 2a0d9f5 game/mission/game.cpp:4457-4472.
    // Game.exe RVAs 0x1b0137..0x1b0169 (REA/Ghidra ev_e9582437).
    // Removing the actor clears only matching owners, leaving event IDs.
    pub(crate) fn retire_script_recipient(&mut self, actor: ActorReferenceId) {
        self.clear_recipients(|candidate| candidate == actor);
    }

    pub(crate) fn retire_script_recipients(&mut self) {
        self.clear_recipients(|_| true);
    }

    fn clear_recipients(&mut self, retire: impl Fn(ActorReferenceId) -> bool) {
        for binding in [
            &mut self.timeout,
            &mut self.player_fire,
            &mut self.player_horn,
            &mut self.player_wfall,
        ] {
            if matches!(binding.recipient, Some(Recipient::Actor(actor)) if retire(actor)) {
                binding.recipient = None;
            }
        }
    }
}
