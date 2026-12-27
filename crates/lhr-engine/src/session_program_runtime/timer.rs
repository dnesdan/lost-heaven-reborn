//! The script sets the clock. The indicator tick owns its elapsed time and
//! delivers the event once when the remaining interval crosses zero.
#![forbid(unsafe_code)]

use super::MissionLoadSession;
use crate::game_housekeeping::{GameInlineState, GameScriptEvent};
use crate::indicators::{IndicatorsState, INDF_TIMER};
use crate::original_program::{RuntimeStage, ScriptRegisterSource};

pub(super) fn start(
    game: &mut GameInlineState,
    indicators: Option<&mut IndicatorsState>,
    hour: u32,
    minute: u32,
    second: u32,
    interval: u32,
) -> Result<(), String> {
    // mafia-re 2a0d9f5 game/mission/C_program.cpp:3780-3789.
    let panel = indicators.ok_or("session mafiaIndicators unavailable")?;
    panel.timer_set_time(hour, minute, second);
    panel.timer_set_interval(interval);
    panel.add_flags(INDF_TIMER);
    game.timer_on(hour, minute, second, interval);

    // The host traffic pool currently has no C_traffic_generator waving
    // element registrations. Preserve the refusal if that ceases to be true.
    struct NoPedestrians;
    impl crate::traffic_generator::TrafficElementBackend for NoPedestrians {}
    crate::traffic_generator::zrus_vsechny_mavajici(&[], &mut NoPedestrians)
        .map_err(|error| format!("timer traffic wave-cancel: {error}"))
}

impl MissionLoadSession {
    pub(super) fn tick_script_indicators(&mut self, dt_ms: u32) -> Result<(), String> {
        // mafia-re 2a0d9f5 game/Main.cpp:601, game/mission/game.cpp:4553-4557.
        // Confirmed on the pinned Game.exe by REA/Ghidra ev_f0f3b074:
        // unsigned crossing at RVA 0x202868, nonzero test at 0x20287e,
        // call to Timer_TimeOut at 0x20288a. This is the existing HUD tick.
        let Some(indicators) = &mut self.indicators else {
            return Ok(());
        };
        if !indicators.tick(dt_ms, None).timer_timed_out {
            return Ok(());
        }
        self.dispatch_script_event(GameScriptEvent::Timeout)
    }

    /// The script observes the shot, not a held trigger, and the rising
    /// edge of the driver's horn even when sound is disabled.
    pub(super) fn player_action_events(
        &mut self,
        player: Option<crate::script_scheduler::ActorReferenceId>,
        fired: bool,
        horn: bool,
    ) -> Result<(), String> {
        // mafia-re 2a0d9f5 game/actors/C_player.cpp:721-739,1587-1589.
        // Game.exe (08398317…), REA/Ghidra ev_6787257a, RVAs
        // 0x191d62..0x191e0e confirm the latch and the PHorn_Horn call.
        if let Some(player) = player {
            let world = &mut self
                .loader
                .as_mut()
                .ok_or("horn input has no actor world")?
                .content
                .actors
                .world;
            let controls = &mut world
                .player_mut(player)
                .map_err(|e| format!("horn driver {player:?}: {e:?}"))?
                .runtime;
            if !std::mem::replace(&mut controls.horn, horn) && horn {
                self.dispatch_script_event(GameScriptEvent::PlayerHorn)?;
            }
        }
        if fired {
            self.dispatch_script_event(GameScriptEvent::PlayerFire)?;
        }
        Ok(())
    }

    // mafia-re 2a0d9f5 game/mission/game.cpp:4553-4571. A callback can
    // decline a nested event. Do not retry or remove the registration.
    fn dispatch_script_event(&mut self, kind: GameScriptEvent) -> Result<(), String> {
        let Some((actor, event)) = self.game_inline.script_recipient(kind) else {
            return Ok(());
        };
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("script event has no actor world")?
            .content
            .actors
            .world;
        // These notifications have no issuing script to interrupt. Leave a
        // failed recipient at its frontier, including its PC and event stack.
        // Stale identities and errors entering a healthy program still fail.
        if let Ok(ScriptRegisterSource::Stored(program)) = world.program_register_source(actor) {
            if matches!(
                program.runtime().map(|runtime| runtime.stage),
                Some(RuntimeStage::CompileInterrupted | RuntimeStage::ProcessInterrupted)
            ) {
                return Ok(());
            }
        }
        world
            .program_set_event(actor, event, Some(self.game_inline.act_state_changed_mut()))
            .map_err(|e| format!("{kind:?} callback {actor:?} event {event}: {e:?}"))?;
        Ok(())
    }
}
