//! The forced offense in the records phase of C_shvestky::Tick. The live
//! patrol controller supplies responding units. Its vehicles and combat
//! officers have frame identities, never synthetic mission actor handles.
#![forbid(unsafe_code)]

use super::{release_wanted_human, PoliceGameInitState, WantedClockAction, SHVSTATE_NONE};
use crate::ai_manager::AiPoliceNastenka;
use crate::game_housekeeping::GameInlineState;
use crate::police_bulletin::POLICE_RECENT_SIGHT_WINDOW_MS;
use crate::script_scheduler::{ActorReferenceId, FrameReferenceId};

/// A manager case may start a pursuit or join one already underway. Only
/// the first kind may withdraw the response when its record goes away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PatrolOrigin {
    Ordinary,
    ForceArrest,
    Shared,
}

/// Host patrol action on the mission's police board. Keep a last sighting
/// only for units still assigned to this suspect, like the member-log walk
/// in mafia-re 2a0d9f5 game/ai/jp_ai_prislusnici.cpp:1522-1535.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PatrolAction {
    pub(crate) suspect: ActorReferenceId,
    pub(crate) origin: PatrolOrigin,
    known_car: Option<ActorReferenceId>,
    known_on_foot: bool,
    witnesses: Vec<(FrameReferenceId, Option<u32>)>,
}

impl PatrolAction {
    pub(crate) fn new(
        suspect: ActorReferenceId,
        car: Option<ActorReferenceId>,
        origin: PatrolOrigin,
    ) -> Self {
        Self {
            suspect,
            origin,
            known_car: car,
            known_on_foot: car.is_none(),
            witnesses: Vec::new(),
        }
    }

    pub(crate) fn manager_requested(&self) -> bool {
        self.origin != PatrolOrigin::Ordinary
    }

    pub(crate) fn retain_independent_pursuit(&mut self) {
        if self.origin == PatrolOrigin::ForceArrest {
            self.origin = PatrolOrigin::Shared;
        }
    }

    pub(crate) fn observe(&mut self, now: u32, units: &[(FrameReferenceId, bool)]) {
        self.witnesses
            .retain(|(id, _)| units.iter().any(|u| u.0 == *id));
        for &(id, visible) in units {
            if let Some((_, time)) = self.witnesses.iter_mut().find(|w| w.0 == id) {
                if visible {
                    *time = Some(now);
                }
            } else {
                self.witnesses.push((id, visible.then_some(now)));
            }
        }
    }

    /// Vehicle identification is shared across actions for this suspect,
    /// independently of each member's personal last sighting.
    /// mafia-re 2a0d9f5 game/ai/jp_ai_prislusnici.cpp:1495-1519.
    pub(crate) fn note_suspect_vehicle(&mut self, car: Option<ActorReferenceId>) {
        self.known_car = car;
        self.known_on_foot |= car.is_none();
    }

    pub(crate) fn pursuing(&self, player: ActorReferenceId) -> bool {
        self.suspect == player && !self.witnesses.is_empty()
    }

    fn recognizes(&self, car: Option<ActorReferenceId>) -> bool {
        car == self.known_car || (car.is_none() && self.known_on_foot)
    }

    pub(crate) fn recently_seen(&self, player: ActorReferenceId, now: u32) -> bool {
        self.suspect == player
            && self.witnesses.iter().any(|(_, time)| {
                time.is_some_and(|then| now.wrapping_sub(then) < POLICE_RECENT_SIGHT_WINDOW_MS)
            })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ArrestRequest {
    Unchanged,
    Local,
    Dispatch,
    StandDown,
}

impl PoliceGameInitState {
    pub(crate) fn release_script_arrest(&mut self, suspect: ActorReferenceId, count: bool) {
        let id = suspect.identity();
        release_wanted_human(&mut self.records, id, id, self.unknown_38, count);
    }

    /// Only the forced offense is evaluated here. The other crime inputs,
    /// movement, arrest meter and evasion still belong to the host pursuit.
    /// mafia-re 2a0d9f5 game/ai/C_shvestky.cpp:225-249,356-393,585-589,
    /// 664-718,727-752,767. The flag survives while init_frames < 10. An
    /// unobserved, unstaffed case can show level 5 without a filed state.
    pub(crate) fn tick_forced_arrests(
        &mut self,
        game: &GameInlineState,
        board: &AiPoliceNastenka,
        car: Option<ActorReferenceId>,
        elapsed: u32,
    ) -> ArrestRequest {
        if !self.active {
            return ArrestRequest::StandDown;
        }
        if game.get_cheats_bit6() || game.get_init_frames() < 10 {
            return ArrestRequest::Unchanged;
        }
        let player = game.get_player();
        if board.on_duty() != 0 {
            if let Some(id) = player.filter(|id| {
                self.has_force_arrest_flag_for_human(id.identity())
                    || board
                        .patrol_action
                        .as_ref()
                        .is_some_and(PatrolAction::manager_requested)
            }) {
                self.release_script_arrest(id, false);
            }
            return ArrestRequest::StandDown;
        }
        if !self.records_timer.tick(elapsed) {
            return ArrestRequest::Unchanged;
        }
        let period = self.records_timer.period_ms();
        let mut order = ArrestRequest::Unchanged;
        for record in self.records.iter_mut().rev() {
            let is_player = player.is_some_and(|id| id.identity() == record.human);
            let action = board
                .patrol_action
                .as_ref()
                .filter(|a| is_player && Some(a.suspect) == player);
            let forced = record.has_force_arrest();
            let responding = action.is_some_and(|a| a.pursuing(a.suspect));
            if !forced && !action.is_some_and(PatrolAction::manager_requested) {
                // Ordinary traffic police also recognize the last vehicle
                // they saw. Their pursuit must not consume pending offenses.
                // mafia-re 2a0d9f5 game/ai/C_shvestky.cpp:727-737.
                if let Some(action) = action.filter(|_| responding) {
                    record.nevi = !action.recognizes(car);
                }
                continue;
            }
            let unattended = record.pursuers.is_empty() && !responding;
            if record.update_wanted_clock(period, unattended, is_player)
                == WantedClockAction::Release
            {
                let id = record.human;
                release_wanted_human(
                    std::slice::from_mut(record),
                    id,
                    player.map_or(0, ActorReferenceId::identity),
                    self.unknown_38,
                    true,
                );
                if is_player {
                    order = ArrestRequest::StandDown;
                }
                continue;
            }
            record.raise_pending_for_force_arrest();
            if record.new_state > record.state
                && (unattended
                    || !record.nevi
                    || action
                        .is_some_and(|a| a.recently_seen(a.suspect, game.get_game_time() as u32)))
            {
                record.state = record.new_state;
            }
            if unattended && record.wanted_time < 0 {
                record.state = SHVSTATE_NONE;
            }
            if is_player {
                if forced {
                    order = if record.alerted || !unattended {
                        ArrestRequest::Dispatch
                    } else {
                        ArrestRequest::Local
                    };
                    if record.alerted {
                        record.support_level = record.support_level.max(1);
                    }
                } else if unattended && record.state == SHVSTATE_NONE {
                    order = ArrestRequest::StandDown;
                }
                if let Some(action) = action.filter(|_| responding) {
                    record.nevi = !action.recognizes(car);
                }
            }
            record.clear_pending_state();
        }
        order
    }
}
