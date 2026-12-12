//! Host owner for `IGraph::ProcessWinMessages` (PC LS3DF.dll
//! e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6, RVA
//! 0x6ca40, VA 0x1006ca40; mafia-re c894500 ls3df/IGraph/IGraph.cpp:711-770).
//!
//! Natively the call drains the thread's message queue with `PeekMessageA`:
//! a dialog takes its own messages, an unreleased `WM_CHAR` fills the IGraph
//! key buffer, and with `KBINIT_WINMESSAGES` arrow and editing keys set the
//! last key; it returns once the queue is empty, except that it waits there
//! while `m_Sleeping` is set (`WM_ACTIVATE` sets it when the window is
//! minimized or loses the foreground under `IGRAPH_SLEEP`,
//! IGraph.cpp:1258-1312). That wait is not modelled: a windowless host never
//! sleeps, and the one-shot window below is never pumped.
//!
//! The session has no Win32 queue of its own, so the presentation that hosts
//! it selects what a pump means, explicitly; an unselected pump is refused:
//! - [`HostMessagePumpMode::NoWindow`]: a host configuration, not an
//!   original state (natively the IGraph window always exists before
//!   loading). The headless probe and the offscreen capture create no
//!   window, so the queue is empty, no key is buffered and the call returns
//!   at once. Each such pump is counted.
//! - [`HostMessagePumpMode::NotPumpedOneShotWindow`]: the one-shot winit
//!   window runs the whole probe inside one `RedrawRequested` and exits
//!   afterwards, ignoring later events. Its queue is not pumped during the
//!   run, and events queued meanwhile are discarded at exit, reaching
//!   neither the host nor an IGraph key buffer. Each such pump is counted
//!   and disclosed as not pumped.
//!
//! Neither mode invents key input.
#![forbid(unsafe_code)]

/// What one `ProcessWinMessages` call does on this host.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HostMessagePumpMode {
    /// No window at all (host configuration): an empty drain.
    NoWindow,
    /// The one-shot window: not pumped during the run; events queued
    /// meanwhile are discarded at exit.
    NotPumpedOneShotWindow,
}

/// Pumps run so far, by mode.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct HostMessagePumpCounts {
    pub empty_drains: u32,
    pub not_pumped_one_shot_window: u32,
}

/// The session's host message pump: an explicitly selected mode and the
/// pumps it ran.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct HostMessagePump {
    mode: Option<HostMessagePumpMode>,
    counts: HostMessagePumpCounts,
}

impl HostMessagePump {
    /// Selects the mode once; a different later selection is refused, so
    /// the counts always describe one host.
    pub fn select(&mut self, mode: HostMessagePumpMode) -> Result<(), String> {
        match self.mode {
            Some(selected) if selected != mode => Err(format!(
                "host message pump already selected as {selected:?}, not {mode:?}"
            )),
            _ => {
                self.mode = Some(mode);
                Ok(())
            }
        }
    }

    pub fn mode(&self) -> Option<HostMessagePumpMode> {
        self.mode
    }

    pub fn counts(&self) -> HostMessagePumpCounts {
        self.counts
    }

    /// One `pGlobalIGraph->ProcessWinMessages()`.
    pub fn process_win_messages(&mut self) -> Result<(), String> {
        let counter = match self.mode {
            None => return Err(
                "IGraph::ProcessWinMessages (LS3DF 0x1006ca40): no host message pump mode selected"
                    .into(),
            ),
            Some(HostMessagePumpMode::NoWindow) => &mut self.counts.empty_drains,
            Some(HostMessagePumpMode::NotPumpedOneShotWindow) => {
                &mut self.counts.not_pumped_one_shot_window
            }
        };
        *counter = counter.saturating_add(1);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unselected_pump_refuses_and_selected_modes_count() {
        let mut pump = HostMessagePump::default();
        assert!(pump.process_win_messages().is_err());
        assert_eq!(pump.counts(), HostMessagePumpCounts::default());
        pump.select(HostMessagePumpMode::NoWindow).unwrap();
        pump.process_win_messages().unwrap();
        pump.process_win_messages().unwrap();
        assert_eq!(pump.counts().empty_drains, 2);
        assert!(pump
            .select(HostMessagePumpMode::NotPumpedOneShotWindow)
            .is_err());
        pump.select(HostMessagePumpMode::NoWindow).unwrap();

        let mut window = HostMessagePump::default();
        window
            .select(HostMessagePumpMode::NotPumpedOneShotWindow)
            .unwrap();
        window.process_win_messages().unwrap();
        assert_eq!(
            window.counts(),
            HostMessagePumpCounts {
                empty_drains: 0,
                not_pumped_one_shot_window: 1
            }
        );
    }
}
