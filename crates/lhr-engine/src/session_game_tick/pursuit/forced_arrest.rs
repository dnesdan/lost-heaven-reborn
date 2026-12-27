//! Host integration of C_shvestky's arrest request with the existing traffic
//! patrols. They own the cars, officers, sight rays and evasion rules.
#![forbid(unsafe_code)]

use super::*;
use crate::police_state::forced_arrest::{ArrestRequest, PatrolAction, PatrolOrigin};

// Arrest's local recruitment range, mafia-re 2a0d9f5
// game/ai/C_shvestky.cpp:2269-2294. The host also uses it to limit sight
// rays from assigned crews until their original AI sensors run here.
const LOCAL_ARREST_RANGE: f32 = 45.0;

impl MissionLoadSession {
    fn patrol_sees_player(&self, from: [f32; 3], player: [f32; 3]) -> bool {
        distance(from, player) <= LOCAL_ARREST_RANGE && visible(&self.collision, from, player)
    }

    /// City movement and foot model binding happen after crew assignment.
    /// Refresh at the new game time before an actor can query either one.
    pub(in crate::mission_load_session) fn refresh_script_patrol(&mut self) {
        if self.gameplay_tick.police.siren_active()
            && !self.gameplay_tick.combat.game_over
            && self.police_enabled()
        {
            self.observe_script_patrol(self.game_inline.player_pos());
        }
    }

    /// Publish the actual M45 crew before the scripts run, regardless of
    /// what started the pursuit. A wanted tier alone is never a witness.
    pub(super) fn observe_script_patrol(&mut self, pos: [f32; 3]) {
        let Some(player) = self.game_inline.get_player() else {
            return;
        };
        let gt = &self.gameplay_tick;
        let mut units = Vec::new();
        for car in gt.police_pursuers() {
            if self.occupied_patrol(car) {
                units.push((
                    self.arena.lookup_reference(car.frame),
                    self.patrol_sees_player(car.pos, pos),
                ));
            }
        }
        for officer in gt.hostile_ai.shooters() {
            if officer.health <= 0 || !is_police_officer(officer.id) {
                continue;
            }
            if let Some(frame) = officer_frame(&self.arena, &gt.hostile_visuals, officer.id) {
                units.push((
                    self.arena.lookup_reference(frame),
                    self.patrol_sees_player(officer.pos, pos),
                ));
            }
        }
        let slot = &mut self.ai_manager.police.patrol_action;
        if slot.as_ref().is_some_and(|a| a.suspect != player) {
            return;
        }
        if units.is_empty() && !slot.as_ref().is_some_and(PatrolAction::manager_requested) {
            *slot = None;
            return;
        }
        let action = slot
            .get_or_insert_with(|| PatrolAction::new(player, gt.in_car, PatrolOrigin::Ordinary));
        if gt.police.tier() == PoliceTier::Shootout {
            action.retain_independent_pursuit();
        }
        action.observe(self.game_inline.get_game_time() as u32, &units);
        if units.iter().any(|&(_, visible)| visible) {
            self.ai_manager
                .police
                .note_suspect_vehicle(player, gt.in_car);
        }
    }

    fn stand_down_script_patrol(&mut self) {
        let Some(mut action) = self.ai_manager.police.patrol_action.take() else {
            return;
        };
        if action.origin == PatrolOrigin::ForceArrest
            && self.gameplay_tick.police.withdraw_script_arrest()
        {
            self.release_police_roadblocks();
            self.gameplay_tick.police_alert = self.gameplay_tick.police.alert_kind();
            self.gameplay_tick.police_progress = self.gameplay_tick.police.progress();
        } else if Some(action.suspect) == self.game_inline.get_player()
            && action.pursuing(action.suspect)
            && self.gameplay_tick.police.siren_active()
            && self.police_enabled()
        {
            action.origin = PatrolOrigin::Ordinary;
            self.ai_manager.police.patrol_action = Some(action);
        }
    }

    /// Once per ordinary game tick, after actor dispatch and ChangeActState.
    /// mafia-re 2a0d9f5 game/mission/game.cpp:1966-1968,2034-2035,2090-2093.
    /// REA ev_4781bf42f258, GAME 0x5a54a5-0x5a54b5, 0x5a5729.
    /// ev_7b58cc8cde24 and ev_34570285bcf4, GAME 0x5a5f2a, 0x5a60eb-0x5a60f5:
    /// the AI board gets the same elapsed time even if C_shvestky is off.
    pub(in crate::mission_load_session) fn tick_script_police(&mut self, dt_ms: u32) {
        self.tick_manager_requests(dt_ms);
        self.ai_manager.police.tick_player_caught_time(dt_ms);
    }

    fn tick_manager_requests(&mut self, dt_ms: u32) {
        let player = self.game_inline.get_player();
        if self
            .ai_manager
            .police
            .patrol_action
            .as_ref()
            .is_some_and(|action| {
                Some(action.suspect) != player
                    || (action.manager_requested()
                        && (!self.police_init.active()
                            || !self
                                .police_init
                                .has_record_for_human(action.suspect.identity())))
            })
        {
            self.stand_down_script_patrol();
        }
        if !self.police_init.active()
            || !self.police_enabled()
            || self.gameplay_tick.combat.game_over
            || self.gameplay_tick.police.is_busted()
        {
            return;
        }
        let request = self.police_init.tick_forced_arrests(
            &self.game_inline,
            &self.ai_manager.police,
            self.gameplay_tick.in_car,
            dt_ms,
        );
        match request {
            ArrestRequest::Unchanged => return,
            ArrestRequest::StandDown => return self.stand_down_script_patrol(),
            ArrestRequest::Local | ArrestRequest::Dispatch => {}
        }
        let Some(player) = player else { return };
        if let Some(action) = &mut self.ai_manager.police.patrol_action {
            if !action.manager_requested() {
                action.origin = PatrolOrigin::Shared;
            }
            return;
        }
        let pos = self.game_inline.player_pos();
        if request == ArrestRequest::Local
            && !self
                .gameplay_tick
                .city_tick
                .traffic_cars
                .iter()
                .any(|car| self.eligible_police_car(car) && self.patrol_sees_player(car.pos, pos))
            && self
                .nearest_police_officer(pos)
                .is_none_or(|d| d > LOCAL_ARREST_RANGE)
        {
            return;
        }
        let gt = &mut self.gameplay_tick;
        let origin = if gt.police.request_script_arrest(pos) {
            PatrolOrigin::ForceArrest
        } else {
            PatrolOrigin::Shared
        };
        self.ai_manager.police.patrol_action = Some(PatrolAction::new(player, gt.in_car, origin));
        gt.police_alert = gt.police.alert_kind();
        gt.police_progress = gt.police.progress();
    }
}
