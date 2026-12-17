//! `AddCheatCarDetector` (`GAME 0x5a3990`) and `TimeTransparentObjects` (`GAME 0x5457a0` /
//! `0x5459b0`) for `InitStep::BaseBlocks` and mission tick/teardown.
//!
//! Game.exe SHA-256 `08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`,
//! base `0x400000`:
//! - `AddCheatCarDetector` (`mafia-re` `game/mission/game.cpp:1047-1069`, VA `0x5a3990`):
//!   spawns a 1×1×1 dummy detector at `(-1517.0, 9.5, -294.7)` with script source at VA
//!   `0x6376f0`: `"Detector_WaitForHit\r\nZatmySe 0, 500\r\nDan_Internal_1\r\nEnd\r\n"`,
//!   owns its frame (`SetOwnFrame(true)`), and registers via `InternTempActAdd`.
//! - `C_mission::AddTimeTransparentObject` (`mafia-re` `game/mission/Mission.cpp:1715-1728`,
//!   VA `0x5457a0`): rejects `fade_time < 83`, increments object refcount, sets transparency
//!   to `0.0`, and appends `{ object, time: 0, fade_time }`.
//! - `C_mission::Tick` fade loop (`Mission.cpp:576-591`): advances `time += dt`, sets
//!   transparency to `1.0` and releases + swap-removes when `time >= fade_time`, otherwise
//!   sets transparency to `time as f32 / fade_time as f32`.
//! - `C_mission::FinishTimeTransparentObjects` (`Mission.cpp:1732-1740`, VA `0x5459b0`):
//!   iterates backwards, setting transparency to `1.0` and releasing every entry, then clears.
#![forbid(unsafe_code)]

use crate::{
    frame_transform::FrameKey,
    model_loading::{ModelArena, ModelError},
};

/// Dummy bounding box of the city cheat car detector (`game.cpp:1058`).
pub const CHEAT_CAR_DETECTOR_BBOX: [[f32; 3]; 2] = [[-0.5, -0.5, -0.5], [0.5, 0.5, 0.5]];
/// World position of the city cheat car detector (`game.cpp:1059`).
pub const CHEAT_CAR_DETECTOR_POS: [f32; 3] = [-1517.0, 9.5, -294.7];
/// Forward direction of the city cheat car detector (`game.cpp:1060`).
pub const CHEAT_CAR_DETECTOR_DIR: [f32; 3] = [0.0, 0.0, 1.0];
/// Scale of the city cheat car detector (`game.cpp:1061`).
pub const CHEAT_CAR_DETECTOR_SCALE: [f32; 3] = [1.0, 1.0, 1.0];
/// Exact CRLF script source verified at `Game.exe` VA `0x6376f0` (`game.cpp:1065`).
pub const CHEAT_CAR_DETECTOR_SCRIPT: &str =
    "Detector_WaitForHit\r\nZatmySe 0, 500\r\nDan_Internal_1\r\nEnd\r\n";

/// Minimum fade duration admitted by `C_mission::AddTimeTransparentObject` (`Mission.cpp:1719`).
pub const MIN_TIME_TRANSPARENT_FADE_MS: i16 = 83;

/// Complete descriptor of `AddCheatCarDetector` (`GAME 0x5a3990`, `game.cpp:1047-1069`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CheatCarDetectorSpec {
    pub bbox: [[f32; 3]; 2],
    pub pos: [f32; 3],
    pub dir: [f32; 3],
    pub roll: f32,
    pub scale: [f32; 3],
    pub source_code: &'static str,
    pub own_frame: bool,
}

impl CheatCarDetectorSpec {
    /// Exact native specification from `AddCheatCarDetector` (`0x5a3990`).
    pub const fn native() -> Self {
        Self {
            bbox: CHEAT_CAR_DETECTOR_BBOX,
            pos: CHEAT_CAR_DETECTOR_POS,
            dir: CHEAT_CAR_DETECTOR_DIR,
            roll: 0.0,
            scale: CHEAT_CAR_DETECTOR_SCALE,
            source_code: CHEAT_CAR_DETECTOR_SCRIPT,
            own_frame: true,
        }
    }

    /// Create and initialize the dummy frame in `ModelArena` (`game.cpp:1049-1062`).
    /// The caller still attaches a `C_detector` actor with `self.source_code`,
    /// `self.own_frame`, and `InternTempActAdd`.
    pub fn spawn_dummy_in_arena(&self, arena: &mut ModelArena) -> Result<FrameKey, ModelError> {
        let frame = arena.create_dummy_frame()?;
        let setup = (|| -> Result<(), ModelError> {
            arena.set_dummy_bound_box(frame, self.bbox)?;
            arena.set_frame_position(frame, self.pos)?;
            arena.set_frame_direction(frame, self.dir, self.roll)?;
            arena.update_frame(frame)?;
            Ok(())
        })();
        if let Err(error) = setup {
            let _ = arena.release(frame);
            return Err(error);
        }
        Ok(frame)
    }
}

impl Default for CheatCarDetectorSpec {
    fn default() -> Self {
        Self::native()
    }
}

/// One active fade entry (`C_mission::S_t_transparent`, `Mission.h:102-107`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TimeTransparentEntry {
    pub object: FrameKey,
    pub time: i16,
    pub fade_time: i16,
}

/// Per-entry transparency transition produced by `TimeTransparentObjects::tick`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimeTransparentUpdate {
    pub object: FrameKey,
    pub transparency: f32,
    pub finished: bool,
}

/// Host callbacks mirroring `I3D_object::{m_RefCount++, SetTransparency, Release}`.
pub trait TimeTransparentHost {
    fn add_ref(&mut self, object: FrameKey);
    fn set_transparency(&mut self, object: FrameKey, transparency: f32);
    fn release(&mut self, object: FrameKey);
}

/// Owned list of fading objects (`C_mission::t_transparent`, `Mission.h:163`).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TimeTransparentObjects {
    entries: Vec<TimeTransparentEntry>,
}

impl TimeTransparentObjects {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn entries(&self) -> &[TimeTransparentEntry] {
        &self.entries
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// `C_mission::AddTimeTransparentObject` (`GAME 0x5457a0`, `Mission.cpp:1715-1728`)
    /// without host callbacks. Returns `false` when `fade_time_ms < 83`.
    pub fn add(&mut self, object: FrameKey, fade_time_ms: i16) -> bool {
        if fade_time_ms < MIN_TIME_TRANSPARENT_FADE_MS {
            return false;
        }
        self.entries.push(TimeTransparentEntry {
            object,
            time: 0,
            fade_time: fade_time_ms,
        });
        true
    }

    /// `C_mission::AddTimeTransparentObject` (`GAME 0x5457a0`) with live refcount and
    /// initial `SetTransparency(0.0f)` calls.
    pub fn add_with_host<H: TimeTransparentHost + ?Sized>(
        &mut self,
        object: FrameKey,
        fade_time_ms: i16,
        host: &mut H,
    ) -> bool {
        if fade_time_ms < MIN_TIME_TRANSPARENT_FADE_MS {
            return false;
        }
        host.add_ref(object);
        host.set_transparency(object, 0.0);
        self.entries.push(TimeTransparentEntry {
            object,
            time: 0,
            fade_time: fade_time_ms,
        });
        true
    }

    /// `C_mission::Tick` fade loop (`Mission.cpp:576-591`), returning each entry's
    /// transparency update in native visitation order (with `swap_remove` on completion).
    pub fn tick(&mut self, dt_ms: u32) -> Vec<TimeTransparentUpdate> {
        let step = dt_ms.min(i16::MAX as u32) as i16;
        let mut updates = Vec::with_capacity(self.entries.len());
        let mut j = 0;
        while j < self.entries.len() {
            self.entries[j].time = self.entries[j].time.saturating_add(step);
            if self.entries[j].time >= self.entries[j].fade_time {
                let done = self.entries.swap_remove(j);
                updates.push(TimeTransparentUpdate {
                    object: done.object,
                    transparency: 1.0,
                    finished: true,
                });
            } else {
                let alpha = f32::from(self.entries[j].time) / f32::from(self.entries[j].fade_time);
                updates.push(TimeTransparentUpdate {
                    object: self.entries[j].object,
                    transparency: alpha,
                    finished: false,
                });
                j += 1;
            }
        }
        updates
    }

    /// `C_mission::Tick` fade loop (`Mission.cpp:576-591`) dispatching directly to `host`.
    /// Returns the number of entries that completed and were released during this tick.
    pub fn tick_with_host<H: TimeTransparentHost + ?Sized>(
        &mut self,
        dt_ms: u32,
        host: &mut H,
    ) -> usize {
        let step = dt_ms.min(i16::MAX as u32) as i16;
        let mut completed = 0;
        let mut j = 0;
        while j < self.entries.len() {
            self.entries[j].time = self.entries[j].time.saturating_add(step);
            if self.entries[j].time >= self.entries[j].fade_time {
                let done = self.entries.swap_remove(j);
                host.set_transparency(done.object, 1.0);
                host.release(done.object);
                completed += 1;
            } else {
                let alpha = f32::from(self.entries[j].time) / f32::from(self.entries[j].fade_time);
                host.set_transparency(self.entries[j].object, alpha);
                j += 1;
            }
        }
        completed
    }

    /// `C_mission::FinishTimeTransparentObjects` (`GAME 0x5459b0`, `Mission.cpp:1732-1740`).
    /// Drains all entries in reverse order (last-added first), returning the finished object keys.
    pub fn finish_all(&mut self) -> Vec<FrameKey> {
        let mut finished = Vec::with_capacity(self.entries.len());
        while let Some(entry) = self.entries.pop() {
            finished.push(entry.object);
        }
        finished
    }

    /// `C_mission::FinishTimeTransparentObjects` (`GAME 0x5459b0`) with live host callbacks:
    /// sets transparency to `1.0` and releases every entry in reverse order, then clears.
    pub fn finish_all_with_host<H: TimeTransparentHost + ?Sized>(&mut self, host: &mut H) -> usize {
        let count = self.entries.len();
        while let Some(entry) = self.entries.pop() {
            host.set_transparency(entry.object, 1.0);
            host.release(entry.object);
        }
        count
    }

    /// `C_mission::Close` teardown (`Mission.cpp:545-550`): releases entries in reverse order
    /// without resetting transparency, then clears.
    pub fn close_release_all_with_host<H: TimeTransparentHost + ?Sized>(
        &mut self,
        host: &mut H,
    ) -> usize {
        let count = self.entries.len();
        while let Some(entry) = self.entries.pop() {
            host.release(entry.object);
        }
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Default)]
    struct MockHost {
        events: Vec<(FrameKey, &'static str, Option<f32>)>,
        live_refs: usize,
    }

    impl TimeTransparentHost for MockHost {
        fn add_ref(&mut self, object: FrameKey) {
            self.live_refs += 1;
            self.events.push((object, "add_ref", None));
        }

        fn set_transparency(&mut self, object: FrameKey, transparency: f32) {
            self.events
                .push((object, "set_transparency", Some(transparency)));
        }

        fn release(&mut self, object: FrameKey) {
            self.live_refs -= 1;
            self.events.push((object, "release", None));
        }
    }

    #[test]
    fn cheat_car_detector_spec_matches_game_exe_constants_and_spawns_dummy() {
        let spec = CheatCarDetectorSpec::native();
        assert_eq!(spec, CheatCarDetectorSpec::default());
        assert_eq!(spec.bbox, [[-0.5, -0.5, -0.5], [0.5, 0.5, 0.5]]);
        assert_eq!(spec.pos, [-1517.0, 9.5, -294.7]);
        assert_eq!(spec.dir, [0.0, 0.0, 1.0]);
        assert_eq!(spec.scale, [1.0, 1.0, 1.0]);
        assert_eq!(
            spec.source_code,
            "Detector_WaitForHit\r\nZatmySe 0, 500\r\nDan_Internal_1\r\nEnd\r\n"
        );
        assert!(spec.own_frame);

        let mut arena = ModelArena::default();
        let dummy = spec.spawn_dummy_in_arena(&mut arena).unwrap();
        assert_eq!(arena.dummy_bound_box(dummy).unwrap(), spec.bbox);
        assert_eq!(arena.frame_world_position(dummy).unwrap(), spec.pos);
        let dir = arena.frame_world_direction(dummy).unwrap();
        assert!((dir[0]).abs() < 1e-5);
        assert!((dir[1]).abs() < 1e-5);
        assert!((dir[2] - 1.0).abs() < 1e-5);
        arena.release(dummy).unwrap();
    }

    #[test]
    fn add_rejects_fade_times_below_83ms_and_ticks_with_swap_remove() {
        let mut list = TimeTransparentObjects::new();
        assert!(!list.add(FrameKey(1), 82));
        assert!(!list.add(FrameKey(1), 0));
        assert!(!list.add(FrameKey(1), -10));
        assert!(list.is_empty());

        assert!(list.add(FrameKey(10), 100));
        assert!(list.add(FrameKey(20), 200));
        assert_eq!(list.len(), 2);

        let u1 = list.tick(50);
        assert_eq!(
            u1,
            vec![
                TimeTransparentUpdate {
                    object: FrameKey(10),
                    transparency: 0.5,
                    finished: false,
                },
                TimeTransparentUpdate {
                    object: FrameKey(20),
                    transparency: 0.25,
                    finished: false,
                },
            ]
        );

        // Next 50ms finishes FrameKey(10), swap-removes FrameKey(20) into slot 0, and ticks it.
        let u2 = list.tick(50);
        assert_eq!(
            u2,
            vec![
                TimeTransparentUpdate {
                    object: FrameKey(10),
                    transparency: 1.0,
                    finished: true,
                },
                TimeTransparentUpdate {
                    object: FrameKey(20),
                    transparency: 0.5,
                    finished: false,
                },
            ]
        );
        assert_eq!(list.len(), 1);
        assert_eq!(list.entries()[0].object, FrameKey(20));

        // Finish remaining via finish_all.
        assert_eq!(list.finish_all(), vec![FrameKey(20)]);
        assert!(list.is_empty());
    }

    #[test]
    fn finish_all_with_host_releases_in_reverse_order_with_zero_ref_leaks() {
        let mut list = TimeTransparentObjects::new();
        let mut host = MockHost::default();

        assert!(!list.add_with_host(FrameKey(99), 82, &mut host));
        assert!(host.events.is_empty());

        assert!(list.add_with_host(FrameKey(1), 100, &mut host));
        assert!(list.add_with_host(FrameKey(2), 200, &mut host));
        assert!(list.add_with_host(FrameKey(3), 300, &mut host));
        assert_eq!(host.live_refs, 3);
        host.events.clear();

        assert_eq!(list.finish_all_with_host(&mut host), 3);
        assert!(list.is_empty());
        assert_eq!(host.live_refs, 0);
        assert_eq!(
            host.events,
            vec![
                (FrameKey(3), "set_transparency", Some(1.0)),
                (FrameKey(3), "release", None),
                (FrameKey(2), "set_transparency", Some(1.0)),
                (FrameKey(2), "release", None),
                (FrameKey(1), "set_transparency", Some(1.0)),
                (FrameKey(1), "release", None),
            ]
        );
    }

    #[test]
    fn tick_with_host_and_close_release_keep_balanced_refcounts() {
        let mut list = TimeTransparentObjects::new();
        let mut host = MockHost::default();
        assert!(list.add_with_host(FrameKey(1), 100, &mut host));
        assert!(list.add_with_host(FrameKey(2), 400, &mut host));
        host.events.clear();

        assert_eq!(list.tick_with_host(100, &mut host), 1);
        assert_eq!(host.live_refs, 1);
        assert_eq!(
            host.events,
            vec![
                (FrameKey(1), "set_transparency", Some(1.0)),
                (FrameKey(1), "release", None),
                (FrameKey(2), "set_transparency", Some(0.25)),
            ]
        );

        host.events.clear();
        assert_eq!(list.close_release_all_with_host(&mut host), 1);
        assert_eq!(host.live_refs, 0);
        assert_eq!(host.events, vec![(FrameKey(2), "release", None)]);
    }
}
