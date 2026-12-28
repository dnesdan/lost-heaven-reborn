//! The story race suspends its issuing VM instruction across interactive frames.
//!
//! The PC calls a nested race loop. Keep the existing arena, clock, and input
//! path in this host instead. Resume the waiting program once the finish order
//! is known. Championship and direct-start sessions do not enter this loop.
//! mafia-re 2a0d9f5 game/mission/C_program.cpp:5618-5638,
//! game/ui/multiloop.cpp:368-404.
#![forbid(unsafe_code)]

use super::*;
use crate::game_housekeeping::{
    GameInlineState, RACE6_STATE_END, RACE6_STATE_NONE, RACE6_STATE_RUNNING, RACE6_STATE_STARTED,
};
use crate::original_program::{MissionRacePoll, RuntimeError};

use crate::race_course::ScriptRaceSettings;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Issuer {
    actor: Option<ActorReferenceId>,
    pc: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(in crate::mission_load_session) struct ScriptRace {
    settings: Option<ScriptRaceSettings>,
    story: bool,
    issuer: Option<Issuer>,
    result: Option<u32>,
}

impl ScriptRace {
    pub(in crate::mission_load_session) fn configure(
        &mut self,
        laps: u32,
        opponents: u32,
        circuit: u32,
        car: u32,
    ) -> Result<(), String> {
        // RacingMisse06 creates only the first requested race.
        if self.settings.is_none() {
            let settings = ScriptRaceSettings {
                laps,
                opponents,
                circuit,
                car_id: car,
            };
            settings.validate()?;
            self.settings = Some(settings);
        }
        Ok(())
    }

    pub(in crate::mission_load_session) fn poll(
        &mut self,
        game: &mut GameInlineState,
        actor: Option<ActorReferenceId>,
        pc: u32,
        register: Option<u32>,
    ) -> Result<MissionRacePoll, RuntimeError> {
        let issuer = Issuer { actor, pc };
        match game.get_race6_state() {
            RACE6_STATE_NONE => {
                if self.settings.is_none() {
                    return Err(RuntimeError::Domain("mission race not initialized"));
                }
                self.story = true;
                self.issuer = Some(issuer);
                game.set_race6_result(register);
                game.set_race6_state(true);
                Ok(MissionRacePoll::Waiting)
            }
            RACE6_STATE_STARTED | RACE6_STATE_RUNNING => Ok(MissionRacePoll::Waiting),
            RACE6_STATE_END => {
                if self.issuer == Some(issuer) {
                    self.issuer = None;
                    let result = self
                        .result
                        .take()
                        .ok_or(RuntimeError::Domain("race result missing"))?;
                    if let Some(register) = game.race6_result() {
                        game.set_race6_result(None);
                        return Ok(MissionRacePoll::Write { register, result });
                    }
                }
                Ok(MissionRacePoll::Finished)
            }
            _ => Err(RuntimeError::Domain("unknown mission race state")),
        }
    }

    fn finish(&mut self, game: &mut GameInlineState, outcome: u32) {
        self.result = Some(outcome);
        game.leave_mission_race();
    }
}

impl GameplaySessionState {
    pub fn story_race(&self) -> bool {
        self.script_race.story
    }

    /// Direct-start circuits use the same scene as the campaign prelude,
    /// but have no suspended program to restore.
    pub fn can_save_without_vm(&self) -> bool {
        use crate::campaign_missions::{script_owns_chapter, AutodromRaceState};
        !self.story_race()
            && (!script_owns_chapter(&self.active_mission_name)
                || (AutodromRaceState::is_circuit_mission(&self.active_mission_name)
                    && (self.autodrom_race.active || self.championship.active)))
    }
}

impl MissionLoadSession {
    /// Called only on entry from a previous campaign scene. Give the
    /// pre-race script its original recording and wait for its START command.
    pub fn defer_race_to_script(&mut self) -> Result<(), String> {
        let gt = &mut self.gameplay_tick;
        if !gt.autodrom_race.active {
            return Ok(());
        }
        if gt.script_race.settings.is_none() {
            return Err("the circuit's GameInitStart did not configure a race".into());
        }
        gt.script_race.story = true;
        gt.autodrom_race.active = false;
        self.bind_chapter_inventory();
        self.refresh_player_inventory()
    }

    pub(super) fn begin_requested_race(&mut self) -> Result<(), String> {
        if self.game_inline.get_race6_state() != RACE6_STATE_STARTED {
            return Ok(());
        }
        let settings = self
            .gameplay_tick
            .script_race
            .settings
            .ok_or("no mission race configured")?;
        self.gameplay_tick.autodrom_race.active = true;
        self.prepare_script_race(
            settings.laps,
            settings.opponents,
            settings.circuit,
            settings.car_id,
        )?;
        self.game_inline.enter_mission_race();
        Ok(())
    }

    /// Check both owners before initializing a scene or touching its actors.
    pub(super) fn validate_save_target(
        &self,
        snapshot: &crate::binary_savegame::BinarySaveSnapshot,
    ) -> Result<Option<ScriptRaceSettings>, String> {
        use crate::campaign_missions::AutodromRaceState;
        snapshot.validate_gameplay_restore()?;
        let saved = snapshot
            .extensions
            .race
            .as_ref()
            .and_then(|race| race.script);
        let gt = &self.gameplay_tick;
        let Some(settings) = saved else {
            let circuit = snapshot.restores_championship()
                || AutodromRaceState::is_circuit_mission(&snapshot.mission_name);
            if gt.story_race() {
                return Err("save does not match the running mission owner".into());
            }
            if !gt.can_save_without_vm() {
                let same_mission = !gt.active_mission_name.is_empty()
                    && gt
                        .active_mission_name
                        .trim()
                        .eq_ignore_ascii_case(snapshot.mission_name.trim());
                if !snapshot.has_vm_or_world_state() || !same_mission {
                    return Err("save does not match the running mission owner".into());
                }
                return Ok(None);
            }
            if !gt.active_mission_name.is_empty() {
                if circuit != AutodromRaceState::is_circuit_mission(&gt.active_mission_name) {
                    return Err("save does not match the running mission owner".into());
                }
                if crate::campaign_missions::script_owns_chapter(&snapshot.mission_name)
                    && !circuit
                    && !gt
                        .active_mission_name
                        .trim()
                        .eq_ignore_ascii_case(snapshot.mission_name.trim())
                {
                    return Err("save does not match the running mission owner".into());
                }
            }
            return Ok(None);
        };
        if !gt
            .active_mission_name
            .eq_ignore_ascii_case(&snapshot.mission_name)
            || !gt.story_race()
            || gt.script_race.settings != Some(settings)
        {
            return Err("saved race does not match the installed mission setup".into());
        }
        Ok(Some(settings))
    }

    /// Recreate the suspended START instruction before binding a saved
    /// race. A save contains values only, never VM references. Run the
    /// installed prelude with its usual skip path and no driving input.
    pub(super) fn restore_script_race_owner(
        &mut self,
        settings: ScriptRaceSettings,
    ) -> Result<(), String> {
        // A damaged or incompatible script must never hang the load screen.
        const MAX_PRELUDE_TICKS: usize = 600;
        for _ in 0..MAX_PRELUDE_TICKS {
            match self.game_inline.get_race6_state() {
                RACE6_STATE_RUNNING => {
                    return self.prepare_script_race(
                        settings.laps,
                        settings.opponents,
                        settings.circuit,
                        settings.car_id,
                    );
                }
                RACE6_STATE_NONE | RACE6_STATE_STARTED
                    if self.pending_mission_change().is_none() => {}
                _ => return Err("story race program is no longer waiting for a start".into()),
            }
            if self.gameplay_tick.cutscene_host.is_playing() {
                self.skip_active_cutscene();
            }
            self.tick_gameplay(16, &GameplayInputState::default())?;
        }
        Err("the installed prelude did not reach the race start".into())
    }

    /// During the nested race no story programs advance. Finish before
    /// dispatch so the waiting program sees the result on its next read.
    pub(super) fn run_story_scripts_this_tick(&mut self) -> bool {
        let gt = &mut self.gameplay_tick;
        if gt.championship.active {
            return false;
        }
        if gt.race_grid.is_none() {
            return true;
        }
        if !gt.script_race.story {
            return false;
        }
        if self.game_inline.get_race6_state() == RACE6_STATE_RUNNING {
            let outcome = if gt.autodrom_race.finished {
                u32::from(gt.autodrom_race.won)
            } else if gt.combat.game_over {
                2
            } else {
                return false;
            };
            gt.script_race.finish(&mut self.game_inline, outcome);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{open_gameplay_test_session, TestFixture};
    use super::*;
    use MissionRacePoll::{Finished, Waiting, Write};

    #[test]
    fn script_saves_and_mismatched_targets_fail_before_scene_initialization() {
        let fixture = TestFixture::new("save-vm-owner");
        let (mut session, _, _) = open_gameplay_test_session(&fixture);
        let mut saved = session.capture_binary_save_snapshot("mise02a-taxi", &[]);
        saved.cash_usd = 999;
        session.enable_mise01_mission("mise02a-taxi", [0.0; 3], 0.0);
        let live = session.gameplay_tick.clone();
        assert!(!live.initialized_from_scene && !live.can_save_without_vm());
        for mission in ["mise02a-taxi", " MISE01 ", "freeride", "championship"] {
            saved.mission_name = mission.into();
            assert!(session.apply_binary_save_snapshot(&saved).is_err());
            assert_eq!(session.gameplay_tick, live);
        }
        session.enable_mise01_mission("freeride", [0.0; 3], 0.0);
        let free = session.gameplay_tick.clone();
        assert!(free.can_save_without_vm());
        saved.mission_name = "MiSe02A-TaXi".into();
        for championship in [false, true] {
            saved.championship_active = championship;
            assert!(session.apply_binary_save_snapshot(&saved).is_err());
            assert_eq!(session.gameplay_tick, free);
        }
        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
    }

    #[test]
    fn legacy_direct_race_and_championship_are_distinct_from_the_script_prelude() {
        let fixture = TestFixture::new("save-circuit-owner");
        let (mut session, _, _) = open_gameplay_test_session(&fixture);
        session.enable_mise01_mission("mise06-autodrom", [0.0; 3], 0.0);
        let mut saved = session.capture_binary_save_snapshot("mise06-autodrom", &[]);
        assert!(saved.extensions.race.is_none());
        assert!(session.gameplay_tick.can_save_without_vm());
        assert_eq!(session.validate_save_target(&saved).unwrap(), None);
        saved.championship_active = true;
        assert_eq!(session.validate_save_target(&saved).unwrap(), None);
        saved.championship_active = false;
        saved.mission_name = "CHAMPIONSHIP".into();
        assert_eq!(session.validate_save_target(&saved).unwrap(), None);
        session.gameplay_tick.script_race.story = true;
        let prelude = session.gameplay_tick.clone();
        for mission in ["championship", "mise06-autodrom"] {
            saved.mission_name = mission.into();
            assert!(session.apply_binary_save_snapshot(&saved).is_err());
            assert_eq!(session.gameplay_tick, prelude);
        }
        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
    }

    #[test]
    fn start_waits_for_the_race_and_only_its_issuer_can_write_once() {
        let mut game = GameInlineState::default();
        let mut race = ScriptRace::default();
        assert!(race.poll(&mut game, None, 4, Some(0)).is_err());
        race.configure(5, 12, 0, 44).unwrap();
        race.configure(1, 1, 0, 10).unwrap();
        assert_eq!(race.settings.unwrap().opponents, 12);
        assert_eq!(race.poll(&mut game, None, 4, Some(0)).unwrap(), Waiting);
        assert_eq!(game.get_race6_state(), RACE6_STATE_STARTED);
        game.enter_mission_race();
        assert_eq!(race.poll(&mut game, None, 5, Some(1)).unwrap(), Waiting);
        assert_eq!(game.race6_result(), Some(0));
        race.finish(&mut game, 1);
        assert_eq!(race.poll(&mut game, None, 5, Some(1)).unwrap(), Finished);
        assert_eq!(
            race.poll(&mut game, None, 4, Some(0)).unwrap(),
            Write {
                register: 0,
                result: 1
            }
        );
        assert_eq!(race.poll(&mut game, None, 4, Some(0)).unwrap(), Finished);
        assert_eq!(game.race6_result(), None);
    }

    #[test]
    fn missing_result_register_still_runs_the_race() {
        let mut game = GameInlineState::default();
        let mut race = ScriptRace::default();
        race.configure(5, 12, 0, 44).unwrap();
        assert_eq!(race.poll(&mut game, None, 0, None).unwrap(), Waiting);
        race.finish(&mut game, 2);
        assert_eq!(race.poll(&mut game, None, 0, None).unwrap(), Finished);
        assert_eq!(game.race6_result(), None);
    }
}
