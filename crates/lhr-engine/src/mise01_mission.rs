//! Read-only first mission phase for diagnostics and the audio host.
//! The script owns progress, objectives, cutscenes and scene changes.
#![forbid(unsafe_code)]

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mise01Phase {
    #[default]
    BoardTaxi,
    EscapeMorello,
    ReachSalieriBar,
    MissionComplete,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mise01MissionState {
    pub active: bool,
    pub phase: Mise01Phase,
}

impl Mise01MissionState {
    pub(crate) fn for_mission(name: &str) -> Self {
        Self {
            active: name.eq_ignore_ascii_case("mise01"),
            ..Self::default()
        }
    }

    /// The player can leave a moving chase or a mission can temporarily hide
    /// the compass. Neither of those events completes or restarts a mission.
    pub(crate) fn observe(
        &mut self,
        seated: bool,
        hunted: bool,
        destination: bool,
        changing_scene: bool,
    ) {
        if !self.active {
            return;
        }
        if changing_scene {
            self.phase = Mise01Phase::MissionComplete;
        } else if hunted {
            self.phase = Mise01Phase::EscapeMorello;
        } else if destination {
            self.phase = Mise01Phase::ReachSalieriBar;
        } else if seated && self.phase == Mise01Phase::BoardTaxi {
            self.phase = Mise01Phase::EscapeMorello;
        }
    }

    pub fn is_complete(&self) -> bool {
        self.active && self.phase == Mise01Phase::MissionComplete
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unrelated_scenes_cannot_acquire_a_first_mission_phase() {
        let mut state = Mise01MissionState::for_mission("freeride");
        state.observe(true, true, true, true);
        assert_eq!(state, Mise01MissionState::default());
        assert!(!state.is_complete());
    }

    #[test]
    fn briefing_and_boarding_never_invent_an_arrival() {
        let mut state = Mise01MissionState::for_mission("MISE01");
        assert!(state.active);
        assert_eq!(state.phase, Mise01Phase::BoardTaxi);
        state.observe(true, true, false, false);
        assert_eq!(state.phase, Mise01Phase::EscapeMorello);
        for _ in 0..10_000 {
            state.observe(true, false, false, false);
        }
        assert_eq!(state.phase, Mise01Phase::EscapeMorello);
        state.observe(true, false, true, false);
        assert_eq!(state.phase, Mise01Phase::ReachSalieriBar);
        state.observe(false, false, false, false);
        assert!(!state.is_complete());
        state.observe(false, false, false, true);
        assert!(state.is_complete());
    }
}
