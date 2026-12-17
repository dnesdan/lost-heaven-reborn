//! `C_Debris` runtime state and `C_Debris::GenerateDebris` (PC `0x564890`–`0x56615c`;
//! `mafia-re` `game/vehicles/VE_Debris.{h,cpp}`).
//!
//! Game.exe SHA-256 `08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`,
//! base `0x400000`:
//! - `C_Debris::Init` (`0x564890`): sets `gravity = (0, -gravity, 0)` (called with `10.0f`
//!   during `C_game::Init` / `InitStep::CameraAndChase`), clears `debris` and `flashes`,
//!   returns `true`.
//! - `C_Debris::Done` (`0x564920`): unlinks and releases each debris frame in reverse order,
//!   clears `debris` and `flashes`, returns `true`.
//! - `C_Debris::Tick` (`0x5649d0`): clamps frame delta to `1..=83` ms (`t = ms * 0.001f`),
//!   integrates falling/rolling debris pieces until `velocity.y < -20.0f`, and advances
//!   explosion flash lines (`head` immediately, `tail` after `0.05s`, both drifting) emitting
//!   `AddLine(head, tail, 0xbfffffae, 0x9fffffae)` until `time > life_time`.
//! - `C_Debris::GenerateDebris` (`0x565060`, PS2 `GenerateDebris__8C_Debris` `0x3bc110`):
//!   the zero-count profile returns void before any manager, point, parameter, random, factory
//!   or floating-point operation. Live generation through `VehicleInitBackend` remains an
//!   explicit dependency, rather than fake debris.
#![forbid(unsafe_code)]

use std::f32::consts::TAU;

use crate::{
    frame_transform::FrameKey,
    model_loading::{ModelArena, ModelError},
    native_precision::{add, mul, sub},
    vehicle_init::VehicleInitBackend,
};

/// Default gravity magnitude passed by `C_game::Init` (`game.cpp:608`, `debris.Init(10.0f)`).
pub const DEFAULT_DEBRIS_GRAVITY: f32 = 10.0;
/// Minimum clamped tick interval in milliseconds (`VE_Debris.cpp:44-45`).
pub const DEBRIS_MIN_TICK_MS: u32 = 1;
/// Maximum clamped tick interval in milliseconds (`VE_Debris.cpp:46-47`).
pub const DEBRIS_MAX_TICK_MS: u32 = 83;
/// Downward velocity threshold at which a debris piece expires (`VE_Debris.cpp:64`).
pub const DEBRIS_TERMINAL_FALL_SPEED: f32 = -20.0;
/// Delay in seconds before a flash tail begins accelerating under gravity (`VE_Debris.cpp:83`).
pub const FLASH_TAIL_DELAY_SECONDS: f32 = 0.05;
/// Head vertex ARGB color passed to `AddLine` (`VE_Debris.cpp:91`).
pub const FLASH_COLOR_HEAD: u32 = 0xbfff_ffae;
/// Tail vertex ARGB color passed to `AddLine` (`VE_Debris.cpp:91`).
pub const FLASH_COLOR_TAIL: u32 = 0x9fff_ffae;

/// Single flying debris piece (`S_DEBRIS`, `VE_Debris.h:15-22`, 0x1c bytes natively).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DebrisPiece {
    /// Optional `ModelArena` visual frame (`S_DEBRIS::frame`, +0x0).
    pub frame: Option<FrameKey>,
    /// Tracked local position mirrored with `frame` when arena-backed.
    pub position: [f32; 3],
    /// Tracked local direction mirrored with `frame` when arena-backed.
    pub direction: [f32; 3],
    /// Linear velocity in m/s (`S_DEBRIS::velocity`, +0x4).
    pub velocity: [f32; 3],
    /// Roll angle in radians, wrapped into `[0, 2*pi]` (`S_DEBRIS::roll`, +0x10).
    pub roll: f32,
    /// Angular roll speed in rad/s (`S_DEBRIS::roll_speed`, +0x14).
    pub roll_speed: f32,
    /// Alive flag (`S_DEBRIS::alive`, +0x18); cleared once `velocity[1] < -20.0`.
    pub alive: bool,
}

impl DebrisPiece {
    /// Construct a live debris piece with default forward direction `[0.0, 0.0, 1.0]`.
    pub fn new(
        frame: Option<FrameKey>,
        position: [f32; 3],
        direction: [f32; 3],
        velocity: [f32; 3],
        roll_speed: f32,
    ) -> Self {
        Self {
            frame,
            position,
            direction,
            velocity,
            roll: 0.0,
            roll_speed,
            alive: true,
        }
    }
}

/// Explosion flash streak (`S_FLASH`, `VE_Debris.h:26-35`, 0x44 bytes natively).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DebrisFlash {
    pub head_speed: [f32; 3],
    pub tail_speed: [f32; 3],
    pub drift: [f32; 3],
    pub head: [f32; 3],
    pub tail: [f32; 3],
    pub time: f32,
    pub life_time: f32,
}

/// Line primitive emitted by `C_Debris::Tick` (`AddLine`, `VE_Debris.cpp:91`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DebrisFlashLine {
    pub head: [f32; 3],
    pub tail: [f32; 3],
    pub color_head: u32,
    pub color_tail: u32,
}

/// Observable summary of a single `DebrisState::tick` / `tick_in_arena` step.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DebrisTickOutcome {
    pub clamped_ms: u32,
    pub dt_seconds: f32,
    pub lines: Vec<DebrisFlashLine>,
    pub expired_frames: Vec<FrameKey>,
    pub removed_debris: usize,
    pub removed_flashes: usize,
}

/// Typed Rust owner of `C_Debris` (`C_game+0x240`, `VE_Debris.{h,cpp}`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DebrisState {
    debris: Vec<DebrisPiece>,
    flashes: Vec<DebrisFlash>,
    gravity: [f32; 3],
}

impl DebrisState {
    /// Create an uninitialized `C_Debris` owner (matching compiler-generated default ctor).
    pub fn new() -> Self {
        Self::default()
    }

    /// `C_Debris::Init(float gravity)` (`GAME 0x564890`, `VE_Debris.cpp:15-21`).
    /// Sets `gravity = [0.0, -gravity, 0.0]`, clears debris and flashes, returns `true`.
    pub fn init(&mut self, gravity: f32) -> bool {
        self.gravity = [0.0, -gravity, 0.0];
        self.debris.clear();
        self.flashes.clear();
        true
    }

    /// Convenience `C_game::Init` call (`debris.Init(10.0f)` -> `gravity = [0.0, -10.0, 0.0]`).
    pub fn init_default(&mut self) -> bool {
        self.init(DEFAULT_DEBRIS_GRAVITY)
    }

    /// Current gravity vector (`[0.0, -10.0, 0.0]` after `init(10.0)`).
    pub fn gravity(&self) -> [f32; 3] {
        self.gravity
    }

    /// Active debris pieces.
    pub fn debris(&self) -> &[DebrisPiece] {
        &self.debris
    }

    /// Active flash lines.
    pub fn flashes(&self) -> &[DebrisFlash] {
        &self.flashes
    }

    /// True when neither debris pieces nor flashes are active.
    pub fn is_empty(&self) -> bool {
        self.debris.is_empty() && self.flashes.is_empty()
    }

    /// Append a debris piece to the active simulation list.
    pub fn push_debris(&mut self, piece: DebrisPiece) {
        self.debris.push(piece);
    }

    /// Append an explosion flash to the active simulation list.
    pub fn push_flash(&mut self, flash: DebrisFlash) {
        self.flashes.push(flash);
    }

    /// `C_Debris::Done()` (`GAME 0x564920`, `VE_Debris.cpp:24-34`) standalone teardown.
    /// Returns any attached `FrameKey`s in reverse (native release) order and clears both lists.
    pub fn done(&mut self) -> Vec<FrameKey> {
        let mut released = Vec::new();
        for piece in self.debris.drain(..).rev() {
            if let Some(frame) = piece.frame {
                released.push(frame);
            }
        }
        self.flashes.clear();
        released
    }

    /// `C_Debris::Done()` (`GAME 0x564920`) wired to `ModelArena`: unlinks (`LinkTo(NULL, 0)`)
    /// and releases (`Release()`) each debris frame in reverse order, then clears both lists.
    pub fn done_in_arena(&mut self, arena: &mut ModelArena) -> Result<bool, ModelError> {
        for i in (0..self.debris.len()).rev() {
            if let Some(frame) = self.debris[i].frame {
                arena.link_frame(frame, None, 0)?;
                arena.release(frame)?;
            }
        }
        self.debris.clear();
        self.flashes.clear();
        Ok(true)
    }

    /// `C_Debris::Tick(uint time)` (`GAME 0x5649d0`, `VE_Debris.cpp:42-101`) without arena I/O.
    /// Integrates piece positions, velocities, wrapped roll angles, and flashes; removes expired
    /// entries with native reverse swap-remove order and returns emitted flash lines and any
    /// expired frame handles.
    pub fn tick(&mut self, time_ms: u32) -> DebrisTickOutcome {
        let clamped_ms = time_ms.clamp(DEBRIS_MIN_TICK_MS, DEBRIS_MAX_TICK_MS);
        let t = mul(clamped_ms as f32, 0.001);
        let g = self.gravity;
        let mut outcome = DebrisTickOutcome {
            clamped_ms,
            dt_seconds: t,
            ..DebrisTickOutcome::default()
        };

        for i in (0..self.debris.len()).rev() {
            let d = &mut self.debris[i];
            for ((vel, pos), &grav) in d.velocity.iter_mut().zip(&mut d.position).zip(&g) {
                *vel = add(*vel, mul(grav, t));
                *pos = add(*pos, mul(*vel, t));
            }
            d.roll = add(d.roll, mul(d.roll_speed, t));
            if d.roll > TAU {
                d.roll = sub(d.roll, TAU);
            }
            if d.roll < 0.0 {
                d.roll = add(d.roll, TAU);
            }
            if d.velocity[1] < DEBRIS_TERMINAL_FALL_SPEED {
                d.alive = false;
            }
        }

        for i in (0..self.debris.len()).rev() {
            if !self.debris[i].alive {
                let removed = self.debris.swap_remove(i);
                outcome.removed_debris += 1;
                if let Some(frame) = removed.frame {
                    outcome.expired_frames.push(frame);
                }
            }
        }

        self.tick_flashes(t, &mut outcome);
        outcome
    }

    /// `C_Debris::Tick(uint time)` (`GAME 0x5649d0`) wired to `ModelArena`: reads/writes each
    /// attached frame's position/direction/roll, calls `update_frame`, and unlinks+releases
    /// expired debris frames in native order.
    pub fn tick_in_arena(
        &mut self,
        arena: &mut ModelArena,
        time_ms: u32,
    ) -> Result<DebrisTickOutcome, ModelError> {
        let clamped_ms = time_ms.clamp(DEBRIS_MIN_TICK_MS, DEBRIS_MAX_TICK_MS);
        let t = mul(clamped_ms as f32, 0.001);
        let g = self.gravity;
        let mut outcome = DebrisTickOutcome {
            clamped_ms,
            dt_seconds: t,
            ..DebrisTickOutcome::default()
        };

        for i in (0..self.debris.len()).rev() {
            let d = &mut self.debris[i];
            let mut pos = match d.frame {
                Some(frame) => arena.frame_local_position(frame)?,
                None => d.position,
            };
            for ((vel, coord), &grav) in d.velocity.iter_mut().zip(&mut pos).zip(&g) {
                *vel = add(*vel, mul(grav, t));
                *coord = add(*coord, mul(*vel, t));
            }
            d.position = pos;
            d.roll = add(d.roll, mul(d.roll_speed, t));
            if let Some(frame) = d.frame {
                arena.set_frame_position(frame, pos)?;
                let dir = arena.frame_local_direction(frame)?;
                d.direction = dir;
                arena.set_frame_direction(frame, dir, d.roll)?;
            }
            if d.roll > TAU {
                d.roll = sub(d.roll, TAU);
            }
            if d.roll < 0.0 {
                d.roll = add(d.roll, TAU);
            }
            if let Some(frame) = d.frame {
                arena.update_frame(frame)?;
            }
            if d.velocity[1] < DEBRIS_TERMINAL_FALL_SPEED {
                d.alive = false;
            }
        }

        for i in (0..self.debris.len()).rev() {
            if !self.debris[i].alive {
                if let Some(frame) = self.debris[i].frame {
                    arena.link_frame(frame, None, 0)?;
                    arena.release(frame)?;
                    outcome.expired_frames.push(frame);
                }
                self.debris.swap_remove(i);
                outcome.removed_debris += 1;
            }
        }

        self.tick_flashes(t, &mut outcome);
        Ok(outcome)
    }

    fn tick_flashes(&mut self, t: f32, outcome: &mut DebrisTickOutcome) {
        let g = self.gravity;
        for i in (0..self.flashes.len()).rev() {
            let f = &mut self.flashes[i];
            for ((vel, head), &grav) in f.head_speed.iter_mut().zip(&mut f.head).zip(&g) {
                *vel = add(*vel, mul(grav, t));
                *head = add(*head, mul(*vel, t));
            }
            f.time = add(f.time, t);
            if f.time >= FLASH_TAIL_DELAY_SECONDS {
                for ((vel, tail), &grav) in f.tail_speed.iter_mut().zip(&mut f.tail).zip(&g) {
                    *vel = add(*vel, mul(grav, t));
                    *tail = add(*tail, mul(*vel, t));
                }
            }
            for ((head, tail), &drift) in f.head.iter_mut().zip(&mut f.tail).zip(&f.drift) {
                let drift_step = mul(drift, t);
                *head = add(*head, drift_step);
                *tail = add(*tail, drift_step);
            }
            outcome.lines.push(DebrisFlashLine {
                head: f.head,
                tail: f.tail,
                color_head: FLASH_COLOR_HEAD,
                color_tail: FLASH_COLOR_TAIL,
            });
        }

        for i in (0..self.flashes.len()).rev() {
            if self.flashes[i].time > self.flashes[i].life_time {
                self.flashes.swap_remove(i);
                outcome.removed_flashes += 1;
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DebrisPoint {
    Address(u32),
    Value([f32; 3]),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DebrisGeneration {
    pub point: DebrisPoint,
    pub count: i32,
    /// Original three scalar arguments, in source order.
    pub scalars: [f32; 3],
    pub velocity: Option<u32>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DebrisUnavailable<E> {
    Effect(E),
    Generation { manager: u32, count: i32 },
}
/// The original 56507c TEST checks exactly zero. A negative count is not a
/// zero-count profile. The return is unit: this source caller observes no bool.
pub fn generate_debris<B: VehicleInitBackend + ?Sized>(
    _backend: &mut B,
    manager: u32,
    call: DebrisGeneration,
) -> Result<(), DebrisUnavailable<B::Error>> {
    if call.count == 0 {
        return Ok(());
    }
    Err(DebrisUnavailable::Generation {
        manager,
        count: call.count,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{native_precision::Pc24PrecisionState, vehicle_frame_backend::VehicleFrameMemory};
    fn call(count: i32) -> DebrisGeneration {
        DebrisGeneration {
            point: DebrisPoint::Address(0),
            count,
            scalars: [f32::NAN, f32::INFINITY, f32::NEG_INFINITY],
            velocity: Some(1),
        }
    }
    #[test]
    fn zero_count_preserves_precision_and_reads_neither_owner_nor_unmapped_operands() {
        for incoming in [false, true] {
            let mut memory = VehicleFrameMemory::default();
            let mut precision = Pc24PrecisionState::new(incoming);
            assert_eq!(
                precision.run(|| generate_debris(&mut memory, 0, call(0))),
                Ok(())
            );
            assert_eq!(precision.precision_raised(), incoming);
            assert_eq!(memory.allocations().count(), 0);
        }
    }
    #[test]
    fn nonzero_and_negative_counts_remain_explicit_generation_dependencies() {
        let mut memory = VehicleFrameMemory::default();
        for count in [-1, 1] {
            assert_eq!(
                generate_debris(&mut memory, 0x1234, call(count)),
                Err(DebrisUnavailable::Generation {
                    manager: 0x1234,
                    count
                })
            );
            assert_eq!(memory.allocations().count(), 0);
        }
    }

    #[test]
    fn init_sets_negative_y_gravity_and_clears_existing_entries() {
        let mut state = DebrisState::new();
        state.push_debris(DebrisPiece::new(
            Some(FrameKey(7)),
            [1.0, 2.0, 3.0],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0],
            1.0,
        ));
        state.push_flash(DebrisFlash {
            head_speed: [1.0, 0.0, 0.0],
            tail_speed: [1.0, 0.0, 0.0],
            drift: [0.0; 3],
            head: [0.0; 3],
            tail: [0.0; 3],
            time: 0.0,
            life_time: 0.2,
        });
        assert!(state.init_default());
        assert_eq!(state.gravity(), [0.0, -10.0, 0.0]);
        assert!(state.is_empty());

        assert!(state.init(9.81));
        assert_eq!(state.gravity(), [0.0, -9.81, 0.0]);
    }

    #[test]
    fn tick_clamps_dt_integrates_debris_wraps_roll_and_expires_past_terminal_speed() {
        let mut state = DebrisState::new();
        state.init_default();

        // Piece 0 starts near terminal fall speed so one 83ms step expires it.
        state.push_debris(DebrisPiece::new(
            Some(FrameKey(10)),
            [0.0, 5.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.0, -19.5, 0.0],
            0.0,
        ));
        // Piece 1 starts stationary with positive roll rate that wraps past TAU.
        state.push_debris(DebrisPiece::new(
            Some(FrameKey(20)),
            [1.0, 2.0, 3.0],
            [0.0, 0.0, 1.0],
            [2.0, 0.0, 0.0],
            100.0,
        ));

        // 200ms clamps to 83ms (0.083s).
        let out = state.tick(200);
        assert_eq!(out.clamped_ms, 83);
        assert_eq!(out.dt_seconds, 83.0_f32 * 0.001_f32);
        assert_eq!(out.removed_debris, 1);
        assert_eq!(out.expired_frames, vec![FrameKey(10)]);
        assert_eq!(state.debris().len(), 1);

        let survivor = state.debris()[0];
        assert_eq!(survivor.frame, Some(FrameKey(20)));
        assert!((survivor.velocity[1] - (-0.83)).abs() < 1e-5);
        assert!((survivor.position[0] - (1.0 + 2.0 * 0.083)).abs() < 1e-5);
        assert!((survivor.roll - (8.3 - TAU)).abs() < 1e-5);

        // Zero ms clamps up to 1ms (0.001s).
        let out_zero = state.tick(0);
        assert_eq!(out_zero.clamped_ms, 1);
        assert_eq!(out_zero.dt_seconds, 0.001);
    }

    #[test]
    fn tick_advances_flashes_with_tail_delay_drift_and_expiration() {
        let mut state = DebrisState::new();
        state.init_default();
        state.push_flash(DebrisFlash {
            head_speed: [10.0, 0.0, 0.0],
            tail_speed: [10.0, 0.0, 0.0],
            drift: [0.0, 0.0, 2.0],
            head: [0.0, 1.0, 0.0],
            tail: [0.0, 1.0, 0.0],
            time: 0.0,
            life_time: 0.07,
        });

        // First tick (30ms < 50ms): head moves by head_speed+gravity+drift, tail only drifts.
        let out1 = state.tick(30);
        assert_eq!(out1.lines.len(), 1);
        assert_eq!(out1.removed_flashes, 0);
        assert_eq!(out1.lines[0].color_head, FLASH_COLOR_HEAD);
        assert_eq!(out1.lines[0].color_tail, FLASH_COLOR_TAIL);
        assert!((out1.lines[0].head[0] - 0.3).abs() < 1e-5);
        assert!((out1.lines[0].tail[0] - 0.0).abs() < 1e-5);
        assert!((out1.lines[0].tail[2] - 0.06).abs() < 1e-5);

        // Second tick (30ms -> time=0.06 >= 0.05): tail now moves under tail_speed + gravity.
        let out2 = state.tick(30);
        assert_eq!(out2.lines.len(), 1);
        assert_eq!(out2.removed_flashes, 0);
        assert!((out2.lines[0].tail[0] - 0.3).abs() < 1e-5);

        // Third tick (20ms -> time=0.08 > 0.07): emits line then expires.
        let out3 = state.tick(20);
        assert_eq!(out3.lines.len(), 1);
        assert_eq!(out3.removed_flashes, 1);
        assert!(state.flashes().is_empty());
    }

    #[test]
    fn done_releases_in_reverse_order_and_arena_teardown_releases_frames() {
        let mut state = DebrisState::new();
        state.init_default();
        state.push_debris(DebrisPiece::new(
            Some(FrameKey(1)),
            [0.0; 3],
            [0.0, 0.0, 1.0],
            [0.0; 3],
            0.0,
        ));
        state.push_debris(DebrisPiece::new(
            Some(FrameKey(2)),
            [0.0; 3],
            [0.0, 0.0, 1.0],
            [0.0; 3],
            0.0,
        ));
        assert_eq!(state.done(), vec![FrameKey(2), FrameKey(1)]);
        assert!(state.is_empty());

        let mut arena = ModelArena::default();
        let f1 = arena.create_dummy_frame().unwrap();
        let f2 = arena.create_dummy_frame().unwrap();
        arena.set_frame_position(f1, [0.0, 10.0, 0.0]).unwrap();
        arena.set_frame_position(f2, [0.0, 5.0, 0.0]).unwrap();
        arena.update_frame(f1).unwrap();
        arena.update_frame(f2).unwrap();

        state.init_default();
        state.push_debris(DebrisPiece::new(
            Some(f1),
            [0.0, 10.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0],
            1.0,
        ));
        state.push_debris(DebrisPiece::new(
            Some(f2),
            [0.0, 5.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.0, -19.8, 0.0],
            -1.0,
        ));

        let tick_out = state.tick_in_arena(&mut arena, 50).unwrap();
        assert_eq!(tick_out.removed_debris, 1);
        assert_eq!(tick_out.expired_frames, vec![f2]);
        assert!(arena.frame(f2).is_err());
        assert!(arena.frame_local_position(f1).unwrap()[1] < 10.0);

        assert!(state.done_in_arena(&mut arena).unwrap());
        assert!(arena.frame(f1).is_err());
        assert!(state.is_empty());
    }
}
