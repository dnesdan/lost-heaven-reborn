//! `C_game` actor state list owner (`InitStep::ActorLists`).
//!
//! Reference: mafia-re `c894500`, `game/mission/game.cpp:589-595, 1849-1879,
//! 6971-6993`, `game/mission/game.h:453-460`, and `game/actors/C_actor.h:66-68`.
//! Pinned `Game.exe` SHA-256
//! `08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`
//! (base `0x400000`):
//! - `C_game::ChangeActState`: VA `0x5a5070` (RVA `0x1a5070`)
//! - `C_game::AddDeadHumanForTick`: VA `0x5b9690` (RVA `0x1b9690`)
//! - `C_game::DelDeadHumanForTick`: VA `0x5b9850` (RVA `0x1b9850`)
#![forbid(unsafe_code)]

pub use crate::actor_world::{ACTSTATE_ACTIVE, ACTSTATE_INACTIVE, ACTSTATE_NONE};
use crate::script_scheduler::ActorReferenceId;

/// Host/dead-human convenience state word distinct from the three native
/// `C_actor::act_state` values (`ACTSTATE_ACTIVE = 0`, `ACTSTATE_INACTIVE = 1`,
/// `ACTSTATE_NONE = 2`). Natively dead humans transition to `ACTSTATE_NONE`
/// and enter `dead_humans` via `AddDeadHumanForTick` (`0x5b9690`); if a caller
/// stages `ACTSTATE_DEAD`, [`GameActorLists::change_act_state`] moves the actor
/// out of its active/inactive list and registers it in `dead_humans` without
/// bouncing it into the opposite list.
pub const ACTSTATE_DEAD: u32 = 3;

/// Typed view of an actor's state word used by [`GameActorLists::change_act_state`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ActorActState {
    Active,
    Inactive,
    None,
    Dead,
    Other(u32),
}

impl ActorActState {
    pub const fn from_raw(value: u32) -> Self {
        match value {
            ACTSTATE_ACTIVE => Self::Active,
            ACTSTATE_INACTIVE => Self::Inactive,
            ACTSTATE_NONE => Self::None,
            ACTSTATE_DEAD => Self::Dead,
            other => Self::Other(other),
        }
    }

    pub const fn to_raw(self) -> u32 {
        match self {
            Self::Active => ACTSTATE_ACTIVE,
            Self::Inactive => ACTSTATE_INACTIVE,
            Self::None => ACTSTATE_NONE,
            Self::Dead => ACTSTATE_DEAD,
            Self::Other(other) => other,
        }
    }
}

/// Live actor-state read/notify contract for `C_game::ChangeActState` (`0x5a5070`).
///
/// Native `ChangeActState` reads `GetActState()`, invokes the virtual
/// `ChangeState()`, and then rereads `GetActState()` before deciding whether
/// to move the actor into the opposite list or drop it (`ACTSTATE_NONE`).
pub trait ActorStateBackend {
    fn act_state(&self, actor: ActorReferenceId) -> u32;
    fn change_state(&mut self, actor: ActorReferenceId);
}

/// Summary of one `C_game::ChangeActState` (`0x5a5070`) pass.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ChangeActStateReport {
    pub moved_to_inactive: usize,
    pub moved_to_active: usize,
    pub moved_to_dead: usize,
    pub dropped_none: usize,
    pub change_state_calls: usize,
}

/// Owned `C_game` actor lists (`game.h:456-460`):
/// - `active_actors` (`+0xec`): actors in `ACTSTATE_ACTIVE`, rebuilt in reverse
///   from `C_mission::actors` during `InitStep::ActorLists`.
/// - `inactive_actors` (`+0xfc`): actors in `ACTSTATE_INACTIVE`.
/// - `dead_humans` (`+0x110`): dead humans ticked by `TickDeadHumanForTick`.
/// - `act_state_changed` (`+0x10c`): dirty flag set by `C_actor::SetActState`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct GameActorLists {
    pub active_actors: Vec<ActorReferenceId>,
    pub inactive_actors: Vec<ActorReferenceId>,
    pub dead_humans: Vec<ActorReferenceId>,
    act_state_changed: bool,
    mission_actors_initialized: bool,
}

impl GameActorLists {
    pub fn new() -> Self {
        Self::default()
    }

    /// Clears all three lists and resets `act_state_changed`.
    pub fn clear(&mut self) {
        self.active_actors.clear();
        self.inactive_actors.clear();
        self.dead_humans.clear();
        self.act_state_changed = false;
        self.mission_actors_initialized = false;
    }

    /// A host can enter gameplay directly after Open. An initialized list
    /// stays authoritative even if ChangeActState has removed its last actor.
    pub(crate) fn needs_mission_init(&self) -> bool {
        !self.mission_actors_initialized
            && self.active_actors.is_empty()
            && self.inactive_actors.is_empty()
            && self.dead_humans.is_empty()
    }

    /// Marks `act_state_changed = true`, as `C_actor::SetActState` does.
    pub fn mark_act_state_changed(&mut self) {
        self.act_state_changed = true;
    }

    /// Current value of `C_game::act_state_changed` (`+0x10c`).
    pub fn act_state_changed(&self) -> bool {
        self.act_state_changed
    }

    /// Reverse-copy rebuild from `C_mission::actors` (`game.cpp:589-593`):
    /// clears `active_actors`, `inactive_actors`, and `dead_humans`, then
    /// pushes every mission actor from the last entry down to index 0.
    pub fn rebuild_from_mission_actors(&mut self, mission_actors: &[ActorReferenceId]) {
        self.active_actors.clear();
        self.inactive_actors.clear();
        self.dead_humans.clear();
        self.active_actors.reserve(mission_actors.len());
        for &actor in mission_actors.iter().rev() {
            self.active_actors.push(actor);
        }
        self.mission_actors_initialized = true;
    }

    /// Full `InitStep::ActorLists` body (`game.cpp:589-595`): rebuilds the
    /// active list in reverse order from `mission_actors`, then runs
    /// [`Self::change_act_state`] when `act_state_changed` is set.
    pub fn init_from_mission_actors<B: ActorStateBackend>(
        &mut self,
        mission_actors: &[ActorReferenceId],
        backend: &mut B,
    ) -> Option<ChangeActStateReport> {
        self.rebuild_from_mission_actors(mission_actors);
        if self.act_state_changed {
            Some(self.change_act_state(backend))
        } else {
            None
        }
    }

    /// `C_game::ChangeActState` (VA `0x5a5070`, `game.cpp:1849-1879`).
    ///
    /// Clears `act_state_changed`, then walks `active_actors` followed by
    /// `inactive_actors` with swap-with-back removal (`swap_remove`) and no
    /// index advance on removal, rereading `act_state` after `change_state`:
    /// - `ACTSTATE_ACTIVE` stays in `active_actors` and moves from
    ///   `inactive_actors` to `active_actors`.
    /// - `ACTSTATE_INACTIVE` stays in `inactive_actors` and moves from
    ///   `active_actors` to `inactive_actors`.
    /// - `ACTSTATE_NONE` leaves its list and is not pushed to the other list.
    /// - `ACTSTATE_DEAD` leaves its list and is registered in `dead_humans`.
    pub fn change_act_state<B: ActorStateBackend>(
        &mut self,
        backend: &mut B,
    ) -> ChangeActStateReport {
        self.act_state_changed = false;
        let mut report = ChangeActStateReport::default();

        let mut i = 0;
        while i < self.active_actors.len() {
            let actor = self.active_actors[i];
            if backend.act_state(actor) != ACTSTATE_ACTIVE {
                backend.change_state(actor);
                report.change_state_calls += 1;
                let post_state = backend.act_state(actor);
                let removed = self.active_actors.swap_remove(i);
                match post_state {
                    ACTSTATE_NONE => {
                        report.dropped_none += 1;
                    }
                    ACTSTATE_DEAD => {
                        self.add_dead_human_for_tick(removed);
                        report.moved_to_dead += 1;
                    }
                    _ => {
                        self.inactive_actors.push(removed);
                        report.moved_to_inactive += 1;
                    }
                }
            } else {
                i += 1;
            }
        }

        let mut i = 0;
        while i < self.inactive_actors.len() {
            let actor = self.inactive_actors[i];
            if backend.act_state(actor) != ACTSTATE_INACTIVE {
                backend.change_state(actor);
                report.change_state_calls += 1;
                let post_state = backend.act_state(actor);
                let removed = self.inactive_actors.swap_remove(i);
                match post_state {
                    ACTSTATE_NONE => {
                        report.dropped_none += 1;
                    }
                    ACTSTATE_DEAD => {
                        self.add_dead_human_for_tick(removed);
                        report.moved_to_dead += 1;
                    }
                    _ => {
                        self.active_actors.push(removed);
                        report.moved_to_active += 1;
                    }
                }
            } else {
                i += 1;
            }
        }

        report
    }

    /// `C_game::AddDeadHumanForTick` (VA `0x5b9690`, `game.cpp:6971-6978`):
    /// reverse duplicate scan, then push if absent. Returns `true` if inserted.
    pub fn add_dead_human_for_tick(&mut self, human: ActorReferenceId) -> bool {
        for index in (0..self.dead_humans.len()).rev() {
            if self.dead_humans[index] == human {
                return false;
            }
        }
        self.dead_humans.push(human);
        true
    }

    /// `C_game::DelDeadHumanForTick` (VA `0x5b9850`, `game.cpp:6982-6993`):
    /// reverse scan and swap-remove the first match. Returns `true` if removed.
    pub fn del_dead_human_for_tick(&mut self, human: ActorReferenceId) -> bool {
        for index in (0..self.dead_humans.len()).rev() {
            if self.dead_humans[index] == human {
                self.dead_humans.swap_remove(index);
                return true;
            }
        }
        false
    }

    /// Adds a newly spawned actor to `active_actors` if not already present.
    pub fn add_new_actor_to_active(&mut self, actor: ActorReferenceId) -> bool {
        for index in (0..self.active_actors.len()).rev() {
            if self.active_actors[index] == actor {
                return false;
            }
        }
        self.active_actors.push(actor);
        true
    }

    /// Removes an actor from `active_actors`, `inactive_actors`, and
    /// `dead_humans` using native reverse scan + swap-remove.
    pub fn remove_actor(&mut self, actor: ActorReferenceId) {
        swap_remove_from_back(&mut self.active_actors, actor);
        swap_remove_from_back(&mut self.inactive_actors, actor);
        swap_remove_from_back(&mut self.dead_humans, actor);
    }

    pub fn active_actors(&self) -> &[ActorReferenceId] {
        &self.active_actors
    }

    pub fn inactive_actors(&self) -> &[ActorReferenceId] {
        &self.inactive_actors
    }

    pub fn dead_humans(&self) -> &[ActorReferenceId] {
        &self.dead_humans
    }
}

fn swap_remove_from_back(list: &mut Vec<ActorReferenceId>, actor: ActorReferenceId) -> bool {
    for index in (0..list.len()).rev() {
        if list[index] == actor {
            list.swap_remove(index);
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn actor(id: u32) -> ActorReferenceId {
        ActorReferenceId::from_existing(id)
    }

    struct MockBackend {
        states: BTreeMap<u32, u32>,
        on_change_override: BTreeMap<u32, u32>,
        changed_order: Vec<u32>,
    }

    impl MockBackend {
        fn new(entries: &[(u32, u32)]) -> Self {
            Self {
                states: entries.iter().copied().collect(),
                on_change_override: BTreeMap::new(),
                changed_order: Vec::new(),
            }
        }
    }

    impl ActorStateBackend for MockBackend {
        fn act_state(&self, id: ActorReferenceId) -> u32 {
            *self.states.get(&id.identity()).unwrap_or(&ACTSTATE_ACTIVE)
        }

        fn change_state(&mut self, id: ActorReferenceId) {
            self.changed_order.push(id.identity());
            if let Some(&next) = self.on_change_override.get(&id.identity()) {
                self.states.insert(id.identity(), next);
            }
        }
    }

    #[test]
    fn rebuild_reverse_copies_mission_actors_and_clears_other_lists() {
        let mut lists = GameActorLists::new();
        lists.inactive_actors.push(actor(99));
        lists.dead_humans.push(actor(88));

        let mission = [actor(1), actor(2), actor(3), actor(4)];
        lists.rebuild_from_mission_actors(&mission);

        assert_eq!(
            lists.active_actors,
            vec![actor(4), actor(3), actor(2), actor(1)]
        );
        assert!(lists.inactive_actors.is_empty());
        assert!(lists.dead_humans.is_empty());
    }

    #[test]
    fn init_skips_change_act_state_when_flag_is_clear() {
        let mut lists = GameActorLists::new();
        let mut backend = MockBackend::new(&[(1, ACTSTATE_INACTIVE), (2, ACTSTATE_NONE)]);

        let report = lists.init_from_mission_actors(&[actor(1), actor(2)], &mut backend);
        assert_eq!(report, None);
        assert_eq!(lists.active_actors, vec![actor(2), actor(1)]);
        assert!(backend.changed_order.is_empty());
    }

    #[test]
    fn change_act_state_dispatches_active_inactive_none_and_dead_with_swap_remove() {
        let mut lists = GameActorLists::new();
        let mission = [actor(1), actor(2), actor(3), actor(4), actor(5)];
        // Reverse copy => active = [5, 4, 3, 2, 1]
        lists.mark_act_state_changed();
        let mut backend = MockBackend::new(&[
            (5, ACTSTATE_ACTIVE),
            (4, ACTSTATE_INACTIVE),
            (3, ACTSTATE_NONE),
            (2, ACTSTATE_DEAD),
            (1, ACTSTATE_ACTIVE),
        ]);

        let report = lists
            .init_from_mission_actors(&mission, &mut backend)
            .expect("dirty flag must invoke ChangeActState");

        assert!(!lists.act_state_changed());
        // Walk of [5, 4, 3, 2, 1]:
        // i=0: 5 (ACTIVE) -> keep, i=1
        // i=1: 4 (INACTIVE) -> change_state(4), push to inactive, swap_remove(1) => [5, 1, 3, 2]
        // i=1: 1 (ACTIVE) -> keep, i=2
        // i=2: 3 (NONE) -> change_state(3), drop, swap_remove(2) => [5, 1, 2]
        // i=2: 2 (DEAD) -> change_state(2), dead_humans.push(2), swap_remove(2) => [5, 1]
        assert_eq!(lists.active_actors, vec![actor(5), actor(1)]);
        assert_eq!(lists.inactive_actors, vec![actor(4)]);
        assert_eq!(lists.dead_humans, vec![actor(2)]);
        assert_eq!(backend.changed_order, vec![4, 3, 2]);
        assert_eq!(
            report,
            ChangeActStateReport {
                moved_to_inactive: 1,
                moved_to_active: 0,
                moved_to_dead: 1,
                dropped_none: 1,
                change_state_calls: 3,
            }
        );
    }

    #[test]
    fn change_act_state_rereads_state_after_change_state_callback() {
        let mut lists = GameActorLists::new();
        lists.active_actors = vec![actor(10), actor(20)];
        lists.inactive_actors = vec![actor(30), actor(40)];
        lists.mark_act_state_changed();

        let mut backend = MockBackend::new(&[
            (10, ACTSTATE_INACTIVE), // ChangeState promotes to NONE -> dropped
            (20, ACTSTATE_ACTIVE),
            (30, ACTSTATE_ACTIVE),   // Moves back to active
            (40, ACTSTATE_INACTIVE), // Stays inactive
        ]);
        backend.on_change_override.insert(10, ACTSTATE_NONE);

        let report = lists.change_act_state(&mut backend);
        assert_eq!(lists.active_actors, vec![actor(20), actor(30)]);
        assert_eq!(lists.inactive_actors, vec![actor(40)]);
        assert_eq!(report.dropped_none, 1);
        assert_eq!(report.moved_to_active, 1);
        assert_eq!(report.moved_to_inactive, 0);
    }

    #[test]
    fn active_to_inactive_to_active_same_pass_when_change_state_flips_back() {
        // Matches 0x5a5070: an actor moved into inactive_actors whose post-state
        // is ACTSTATE_ACTIVE is visited again in the second loop and moves back.
        let mut lists = GameActorLists::new();
        lists.active_actors = vec![actor(7)];
        let mut backend = MockBackend::new(&[(7, ACTSTATE_INACTIVE)]);
        backend.on_change_override.insert(7, ACTSTATE_ACTIVE);

        let report = lists.change_act_state(&mut backend);
        assert_eq!(lists.active_actors, vec![actor(7)]);
        assert!(lists.inactive_actors.is_empty());
        assert_eq!(backend.changed_order, vec![7, 7]);
        assert_eq!(report.moved_to_inactive, 1);
        assert_eq!(report.moved_to_active, 1);
    }

    #[test]
    fn dead_human_add_and_del_preserve_native_semantics() {
        let mut lists = GameActorLists::new();
        assert!(lists.add_dead_human_for_tick(actor(1)));
        assert!(lists.add_dead_human_for_tick(actor(2)));
        assert!(lists.add_dead_human_for_tick(actor(3)));
        assert!(!lists.add_dead_human_for_tick(actor(2)));

        assert!(lists.del_dead_human_for_tick(actor(1)));
        // Swap-remove puts last element (3) in slot 0.
        assert_eq!(lists.dead_humans, vec![actor(3), actor(2)]);
        assert!(!lists.del_dead_human_for_tick(actor(99)));
    }

    #[test]
    fn act_state_enum_roundtrips_all_values() {
        assert_eq!(
            ActorActState::from_raw(ACTSTATE_ACTIVE),
            ActorActState::Active
        );
        assert_eq!(
            ActorActState::from_raw(ACTSTATE_INACTIVE),
            ActorActState::Inactive
        );
        assert_eq!(ActorActState::from_raw(ACTSTATE_NONE), ActorActState::None);
        assert_eq!(ActorActState::from_raw(ACTSTATE_DEAD), ActorActState::Dead);
        assert_eq!(ActorActState::from_raw(42), ActorActState::Other(42));
        assert_eq!(ActorActState::None.to_raw(), ACTSTATE_NONE);
        assert_eq!(ActorActState::Dead.to_raw(), ACTSTATE_DEAD);
    }
}
