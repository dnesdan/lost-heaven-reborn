//! Host adapter for live Windows XInput gamepads and force-feedback (rumble).
//!
//! Replaces the legacy DirectInput / `IJoy.dll` controller path for interactive
//! gameplay sessions without adding any external crate dependencies:
//! - On Windows (`#[cfg(windows)]`), dynamically loads `xinput1_4.dll` (falling
//!   back to `xinput9_1_0.dll`) via `LoadLibraryA` + `GetProcAddress`,
//!   gracefully degrading to a no-op if no XInput DLL or controller is present.
//! - On non-Windows targets (`#[cfg(not(windows))]`), compiles with zero
//!   `unsafe` code and returns clean no-op results.
//! - All stick deadzone normalization, trigger thresholding, input merging,
//!   rising-edge detection, and rumble clamping are pure-safe and unit-tested
//!   on every platform.

use lhr_engine::mission_load_session::GameplayInputState;
use lhr_engine::vc6_ijoy_parity::{
    create_joy_base, DirectInputBackend, FfEffect, JoyBase, JoyDevice, LeakDetector,
    SoftwareGamepadInput, SoftwareJoystickBackend, FF_CONSTANT_FORCE, JOY_BACKGROUND,
    JOY_UPDATE_RESET,
};
use std::sync::{Arc, Mutex};

/// Standard XInput left thumbstick deadzone (`XINPUT_GAMEPAD_LEFT_THUMB_DEADZONE`).
#[cfg_attr(not(windows), allow(dead_code))]
pub const LEFT_THUMB_DEADZONE: i16 = 7849;
/// Standard XInput right thumbstick deadzone (`XINPUT_GAMEPAD_RIGHT_THUMB_DEADZONE`).
#[cfg_attr(not(windows), allow(dead_code))]
pub const RIGHT_THUMB_DEADZONE: i16 = 8689;
/// Standard XInput analog trigger threshold (`XINPUT_GAMEPAD_TRIGGER_THRESHOLD`).
#[cfg_attr(not(windows), allow(dead_code))]
pub const TRIGGER_THRESHOLD: u8 = 30;
/// Normalized trigger level treated as a digital press (e.g., on-foot fire / block).
pub const TRIGGER_DIGITAL_THRESHOLD: f32 = 0.25;
/// Maximum number of XInput controller slots (`0..4`).
pub const XUSER_MAX_COUNT: u32 = 4;

/// Right-stick camera yaw speed in radians per 16 ms (~60 Hz) tick at full deflection.
pub const RIGHT_STICK_YAW_RAD_PER_TICK: f32 = 0.045;
/// Right-stick camera pitch speed in radians per 16 ms (~60 Hz) tick at full deflection.
pub const RIGHT_STICK_PITCH_RAD_PER_TICK: f32 = 0.032;

/// Standard XInput digital button bitmask flags.
pub mod buttons {
    pub const DPAD_UP: u16 = 0x0001;
    pub const DPAD_DOWN: u16 = 0x0002;
    pub const DPAD_LEFT: u16 = 0x0004;
    pub const DPAD_RIGHT: u16 = 0x0008;
    pub const START: u16 = 0x0010;
    pub const BACK: u16 = 0x0020;
    pub const LEFT_THUMB: u16 = 0x0040;
    pub const RIGHT_THUMB: u16 = 0x0080;
    pub const LEFT_SHOULDER: u16 = 0x0100;
    pub const RIGHT_SHOULDER: u16 = 0x0200;
    pub const A: u16 = 0x1000;
    pub const B: u16 = 0x2000;
    pub const X: u16 = 0x4000;
    pub const Y: u16 = 0x8000;
}

/// Normalized analog stick and trigger state for one gamepad poll.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GamepadAxisState {
    /// Left stick horizontal axis in `-1.0..=1.0` (`-1.0` left, `+1.0` right).
    pub left_x: f32,
    /// Left stick vertical axis in `-1.0..=1.0` (`+1.0` up/forward, `-1.0` down/back).
    pub left_y: f32,
    /// Right stick horizontal axis in `-1.0..=1.0` (`-1.0` left, `+1.0` right).
    pub right_x: f32,
    /// Right stick vertical axis in `-1.0..=1.0` (`+1.0` up, `-1.0` down).
    pub right_y: f32,
    /// Left trigger (`LT`) normalized in `0.0..=1.0`.
    pub left_trigger: f32,
    /// Right trigger (`RT`) normalized in `0.0..=1.0`.
    pub right_trigger: f32,
}

/// Immutable snapshot of one gamepad's connection, buttons, and normalized axes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GamepadSnapshot {
    pub connected: bool,
    pub buttons: u16,
    pub axes: GamepadAxisState,
}

impl GamepadSnapshot {
    /// Returns `true` when this snapshot is connected and every bit in `mask` is held.
    #[must_use]
    pub const fn is_pressed(&self, mask: u16) -> bool {
        self.connected && (self.buttons & mask) == mask
    }

    /// Returns `true` when `mask` transitioned from unpressed in `prev` to pressed in `self`.
    #[must_use]
    pub const fn rising_edge(&self, prev: Self, mask: u16) -> bool {
        self.is_pressed(mask) && !prev.is_pressed(mask)
    }
}

/// Side-channel host events produced by polling a gamepad on a tick.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct GamepadPollOutcome {
    /// `true` when the gamepad `Start` button fired a rising edge to open Pause.
    pub pause_pressed: bool,
}

/// Normalize a signed 16-bit XInput thumbstick axis into `-1.0..=1.0` after
/// applying a radial-axis `deadzone`.
#[cfg_attr(not(windows), allow(dead_code))]
#[must_use]
pub fn normalize_stick(raw: i16, deadzone: i16) -> f32 {
    let dz = i32::from(deadzone).max(0);
    let value = i32::from(raw);
    let magnitude = value.abs();
    if magnitude <= dz || dz >= i32::from(i16::MAX) {
        return 0.0;
    }
    let max_range = if value < 0 { 32768 } else { 32767 };
    let span = (max_range - dz).max(1) as f32;
    let normalized = ((magnitude - dz) as f32 / span).clamp(0.0, 1.0);
    if value < 0 {
        -normalized
    } else {
        normalized
    }
}

/// Normalize an unsigned 8-bit XInput trigger reading into `0.0..=1.0` after
/// applying `threshold`.
#[cfg_attr(not(windows), allow(dead_code))]
#[must_use]
pub fn normalize_trigger(raw: u8, threshold: u8) -> f32 {
    if raw <= threshold || threshold == u8::MAX {
        return 0.0;
    }
    let span = f32::from(u8::MAX - threshold);
    (f32::from(raw - threshold) / span).clamp(0.0, 1.0)
}

/// Clamp a normalized motor intensity in `0.0..=1.0` to an XInput `u16` motor speed.
#[cfg_attr(not(windows), allow(dead_code))]
#[must_use]
pub fn clamp_rumble_motor(intensity: f32) -> u16 {
    if !intensity.is_finite() || intensity <= 0.0 {
        return 0;
    }
    if intensity >= 1.0 {
        return u16::MAX;
    }
    (intensity * f32::from(u16::MAX)).round() as u16
}

/// Returns `true` when the gamepad `Start` button fired a rising edge.
#[must_use]
pub const fn pause_pressed(prev: GamepadSnapshot, curr: GamepadSnapshot) -> bool {
    curr.rising_edge(prev, buttons::START)
}

/// Merge a polled gamepad snapshot pair into `input` using on-foot defaults.
///
/// For vehicle-aware trigger mapping (`RT` accelerate / `LT` brake in car vs.
/// `RT` fire / `LT` melee block on foot), call [`merge_gamepad_into_input_for_mode`].
#[allow(dead_code)]
pub fn merge_gamepad_into_input(
    input: &mut GameplayInputState,
    prev: GamepadSnapshot,
    curr: GamepadSnapshot,
) {
    merge_gamepad_into_input_for_mode(input, prev, curr, false);
}

/// Merge a polled gamepad snapshot pair into `input`, adapting analog triggers
/// to `in_car` (`RT` accelerate / `LT` brake in vehicle; `RT` fire / `LT` melee
/// block on foot).
pub fn merge_gamepad_into_input_for_mode(
    input: &mut GameplayInputState,
    prev: GamepadSnapshot,
    curr: GamepadSnapshot,
    in_car: bool,
) {
    if !curr.connected {
        return;
    }

    let sanitize_axis = |v: f32| {
        if v.is_finite() {
            v.clamp(-1.0, 1.0)
        } else {
            0.0
        }
    };
    let sanitize_trigger = |v: f32| {
        if v.is_finite() {
            v.clamp(0.0, 1.0)
        } else {
            0.0
        }
    };

    let lx = sanitize_axis(curr.axes.left_x);
    let ly = sanitize_axis(curr.axes.left_y);
    let rx = sanitize_axis(curr.axes.right_x);
    let ry = sanitize_axis(curr.axes.right_y);
    let lt = sanitize_trigger(curr.axes.left_trigger);
    let rt = sanitize_trigger(curr.axes.right_trigger);

    // Left stick X/Y + D-pad -> movement / steering.
    let dpad_up = if curr.is_pressed(buttons::DPAD_UP) {
        1.0
    } else {
        0.0
    };
    let dpad_down = if curr.is_pressed(buttons::DPAD_DOWN) {
        1.0
    } else {
        0.0
    };
    let dpad_left = if curr.is_pressed(buttons::DPAD_LEFT) {
        1.0
    } else {
        0.0
    };
    let dpad_right = if curr.is_pressed(buttons::DPAD_RIGHT) {
        1.0
    } else {
        0.0
    };

    let mut forward = ly.max(0.0).max(dpad_up);
    let mut backward = (-ly).max(0.0).max(dpad_down);
    let left = (-lx).max(0.0).max(dpad_left);
    let right = lx.max(0.0).max(dpad_right);

    // Triggers: accelerate / brake in car, fire / melee block on foot.
    if in_car {
        forward = forward.max(rt);
        backward = backward.max(lt);
    } else {
        if rt >= TRIGGER_DIGITAL_THRESHOLD {
            input.fire_weapon = true;
            input.fire_held = true;
        }
        if lt >= TRIGGER_DIGITAL_THRESHOLD {
            input.melee_block_held = true;
            input.aim_held = true;
        }
    }

    input.forward = input.forward.max(forward).clamp(0.0, 1.0);
    input.backward = input.backward.max(backward).clamp(0.0, 1.0);
    input.left = input.left.max(left).clamp(0.0, 1.0);
    input.right = input.right.max(right).clamp(0.0, 1.0);

    // A -> jump (rising edge) + sprint / handbrake (held).
    if curr.rising_edge(prev, buttons::A) {
        input.jump_pressed = true;
    }
    if curr.is_pressed(buttons::A) {
        input.sprint_or_handbrake = true;
        input.handbrake = true;
    }

    // Y -> enter/exit car / interact (rising edge).
    if curr.rising_edge(prev, buttons::Y) {
        input.enter_exit_car_pressed = true;
    }

    // X -> reload weapon (rising edge).
    if curr.rising_edge(prev, buttons::X) {
        input.reload_weapon = true;
    }

    // B -> crouch (held).
    if curr.is_pressed(buttons::B) {
        input.crouch = true;
    }

    // LB / RB -> cycle weapon delta (-1 / +1 on rising edge).
    if curr.rising_edge(prev, buttons::LEFT_SHOULDER) {
        input.cycle_weapon_delta = input.cycle_weapon_delta.saturating_sub(1).clamp(-1, 1);
    }
    if curr.rising_edge(prev, buttons::RIGHT_SHOULDER) {
        input.cycle_weapon_delta = input.cycle_weapon_delta.saturating_add(1).clamp(-1, 1);
    }

    // Back -> cycle camera mode (rising edge).
    if curr.rising_edge(prev, buttons::BACK) {
        input.camera_cycle_pressed = true;
    }

    // LeftThumb -> vehicle horn (held).
    if curr.is_pressed(buttons::LEFT_THUMB) {
        input.horn_pressed = true;
    }

    // RightThumb -> toggle vehicle headlights (rising edge).
    if curr.rising_edge(prev, buttons::RIGHT_THUMB) {
        input.toggle_headlights = true;
    }

    // Right stick X/Y -> smooth 60 Hz camera look deltas.
    input.look_yaw_delta += rx * RIGHT_STICK_YAW_RAD_PER_TICK;
    input.look_pitch_delta += ry * RIGHT_STICK_PITCH_RAD_PER_TICK;
}

struct IJoyParityBridge {
    backend: Arc<Mutex<SoftwareJoystickBackend>>,
    leaks: Arc<Mutex<LeakDetector>>,
    base: JoyBase,
    device: JoyDevice,
    rumble_effect: Option<FfEffect>,
}

impl IJoyParityBridge {
    fn new() -> Option<Self> {
        let backend = Arc::new(Mutex::new(SoftwareJoystickBackend::new(
            XUSER_MAX_COUNT as usize,
        )));
        let leaks = Arc::new(Mutex::new(LeakDetector::new()));
        let di_backend = Arc::clone(&backend) as Arc<Mutex<dyn DirectInputBackend>>;
        let base = create_joy_base(di_backend, Arc::clone(&leaks), 1, 1, None, 0)?;
        let device = base.create_joy(0, JOY_BACKGROUND)?;
        let rumble_effect = device.create_effect();
        if let Some(effect) = &rumble_effect {
            let _ = effect.set_effect(FF_CONSTANT_FORCE, 0.0, 0, 1.0, None, None);
        }
        Some(Self {
            backend,
            leaks,
            base,
            device,
            rumble_effect,
        })
    }

    fn sync_snapshot(&self, slot: u32, snap: GamepadSnapshot) {
        let to_i16 = |v: f32| -> i16 {
            if v.is_finite() {
                (v.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16
            } else {
                0
            }
        };
        let to_u8 = |v: f32| -> u8 {
            if v.is_finite() {
                (v.clamp(0.0, 1.0) * f32::from(u8::MAX)).round() as u8
            } else {
                0
            }
        };
        let input = SoftwareGamepadInput {
            connected: snap.connected,
            left_stick_x: to_i16(snap.axes.left_x),
            left_stick_y: to_i16(snap.axes.left_y),
            right_stick_x: to_i16(snap.axes.right_x),
            right_stick_y: to_i16(snap.axes.right_y),
            left_trigger: to_u8(snap.axes.left_trigger),
            right_trigger: to_u8(snap.axes.right_trigger),
            buttons: snap.buttons,
        };
        let mut guard = match self.backend.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.feed_xinput_snapshot(slot as usize, input);
        drop(guard);
        let _ = self.device.update(JOY_UPDATE_RESET);
    }

    fn play_rumble(&self, left: f32, right: f32, duration_ms: u32) -> (f32, f32) {
        let magnitude = left.max(right).clamp(0.0, 1.0);
        if let Some(effect) = &self.rumble_effect {
            let _ = effect.set_duration(duration_ms.saturating_mul(1000), false);
            let _ = effect.set_constant_force(magnitude, true);
            let _ = effect.play(1, false);
        }
        let guard = match self.backend.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        let (ff_left, ff_right) = guard.compute_rumble_motors(0);
        let ff_mag = ff_left.max(ff_right).clamp(0.0, 1.0);
        if magnitude > 0.0 && ff_mag > 0.0 {
            let eff_left = (ff_mag * (left / magnitude)).clamp(0.0, 1.0);
            let eff_right = (ff_mag * (right / magnitude)).clamp(0.0, 1.0);
            (eff_left, eff_right)
        } else {
            (left, right)
        }
    }

    fn stop_rumble(&self) {
        if let Some(effect) = &self.rumble_effect {
            let _ = effect.stop(false);
        }
    }
}

impl Drop for IJoyParityBridge {
    fn drop(&mut self) {
        if let Some(effect) = self.rumble_effect.take() {
            let _ = effect.stop(true);
            let _ = effect.release();
        }
        let _ = self.device.release();
        let _ = self.base.release();
        let _leaks = match self.leaks.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
    }
}

/// Stateful host gamepad controller managing dynamic XInput polling and timed
/// force-feedback (rumble) decay for interactive gameplay sessions.
pub struct HostGamepad {
    backend: platform::XInputBackend,
    ijoy: Option<IJoyParityBridge>,
    active_user_index: u32,
    prev_snapshot: GamepadSnapshot,
    rumble_remaining_ms: u32,
    rumble_left: f32,
    rumble_right: f32,
}

impl Default for HostGamepad {
    fn default() -> Self {
        Self::new()
    }
}

impl HostGamepad {
    /// Initialize the host gamepad backend. Never fails if XInput is absent.
    #[must_use]
    pub fn new() -> Self {
        Self {
            backend: platform::XInputBackend::load(),
            ijoy: IJoyParityBridge::new(),
            active_user_index: 0,
            prev_snapshot: GamepadSnapshot::default(),
            rumble_remaining_ms: 0,
            rumble_left: 0.0,
            rumble_right: 0.0,
        }
    }

    /// Poll a specific XInput controller slot (`0..4`).
    #[must_use]
    pub fn poll_xinput(&self, user_index: u32) -> Option<GamepadSnapshot> {
        if user_index >= XUSER_MAX_COUNT {
            return None;
        }
        self.backend.poll_xinput(user_index)
    }

    /// Set raw low-frequency (`left_motor`) and high-frequency (`right_motor`)
    /// vibration intensities in `0.0..=1.0` for `user_index`.
    pub fn set_vibration(&self, user_index: u32, left_motor: f32, right_motor: f32) {
        if user_index >= XUSER_MAX_COUNT {
            return;
        }
        self.backend
            .set_vibration(user_index, left_motor, right_motor);
    }

    /// Poll the active connected controller (auto-discovering slots `0..4`),
    /// merge its inputs into `input`, and return host-level edge events.
    pub fn poll_and_merge(
        &mut self,
        input: &mut GameplayInputState,
        in_car: bool,
    ) -> GamepadPollOutcome {
        let polled = self.poll_xinput(self.active_user_index).or_else(|| {
            for idx in 0..XUSER_MAX_COUNT {
                if idx == self.active_user_index {
                    continue;
                }
                if let Some(snap) = self.poll_xinput(idx) {
                    self.active_user_index = idx;
                    return Some(snap);
                }
            }
            None
        });

        let Some(curr) = polled else {
            if let Some(ijoy) = &self.ijoy {
                ijoy.sync_snapshot(self.active_user_index, GamepadSnapshot::default());
            }
            self.prev_snapshot = GamepadSnapshot::default();
            return GamepadPollOutcome::default();
        };

        if let Some(ijoy) = &self.ijoy {
            ijoy.sync_snapshot(self.active_user_index, curr);
        }
        let prev = self.prev_snapshot;
        merge_gamepad_into_input_for_mode(input, prev, curr, in_car);
        let outcome = GamepadPollOutcome {
            pause_pressed: pause_pressed(prev, curr),
        };
        self.prev_snapshot = curr;
        outcome
    }

    /// Trigger or reinforce a timed force-feedback rumble burst.
    pub fn trigger_rumble(&mut self, left_motor: f32, right_motor: f32, duration_ms: u32) {
        if duration_ms == 0 {
            return;
        }
        let left = if left_motor.is_finite() {
            left_motor.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let right = if right_motor.is_finite() {
            right_motor.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if left == 0.0 && right == 0.0 {
            return;
        }
        let (eff_left, eff_right) = self.ijoy.as_ref().map_or((left, right), |ijoy| {
            ijoy.play_rumble(left, right, duration_ms)
        });
        self.rumble_left = self.rumble_left.max(eff_left);
        self.rumble_right = self.rumble_right.max(eff_right);
        self.rumble_remaining_ms = self.rumble_remaining_ms.max(duration_ms);
        if self.prev_snapshot.connected {
            self.set_vibration(self.active_user_index, self.rumble_left, self.rumble_right);
        }
    }

    /// Advance the active rumble timer by `dt_ms` and stop motors once expired.
    pub fn step_rumble(&mut self, dt_ms: u32) {
        if self.rumble_remaining_ms == 0 {
            return;
        }
        self.rumble_remaining_ms = self.rumble_remaining_ms.saturating_sub(dt_ms);
        if self.rumble_remaining_ms == 0 {
            self.stop_rumble();
        }
    }

    /// Immediately silence controller vibration motors.
    pub fn stop_rumble(&mut self) {
        if self.rumble_remaining_ms > 0 || self.rumble_left > 0.0 || self.rumble_right > 0.0 {
            self.rumble_remaining_ms = 0;
            self.rumble_left = 0.0;
            self.rumble_right = 0.0;
            if let Some(ijoy) = &self.ijoy {
                ijoy.stop_rumble();
            }
            self.set_vibration(self.active_user_index, 0.0, 0.0);
        }
    }
}

impl Drop for HostGamepad {
    fn drop(&mut self) {
        self.stop_rumble();
    }
}

#[cfg(windows)]
mod platform {
    use super::{
        clamp_rumble_motor, normalize_stick, normalize_trigger, GamepadAxisState, GamepadSnapshot,
        LEFT_THUMB_DEADZONE, RIGHT_THUMB_DEADZONE, TRIGGER_THRESHOLD,
    };
    use std::ffi::c_void;
    use std::mem::{transmute, MaybeUninit};

    const ERROR_SUCCESS: u32 = 0;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct XInputGamepad {
        w_buttons: u16,
        b_left_trigger: u8,
        b_right_trigger: u8,
        s_thumb_lx: i16,
        s_thumb_ly: i16,
        s_thumb_rx: i16,
        s_thumb_ry: i16,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct XInputState {
        dw_packet_number: u32,
        gamepad: XInputGamepad,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct XInputVibration {
        w_left_motor_speed: u16,
        w_right_motor_speed: u16,
    }

    type HModule = *mut c_void;
    type FarProc = *const c_void;
    type XInputGetStateFn = unsafe extern "system" fn(u32, *mut XInputState) -> u32;
    type XInputSetStateFn = unsafe extern "system" fn(u32, *const XInputVibration) -> u32;

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryA(lp_lib_file_name: *const u8) -> HModule;
        fn GetProcAddress(h_module: HModule, lp_proc_name: *const u8) -> FarProc;
        fn FreeLibrary(h_lib_module: HModule) -> i32;
    }

    pub(super) struct XInputBackend {
        module: HModule,
        get_state: Option<XInputGetStateFn>,
        set_state: Option<XInputSetStateFn>,
    }

    impl XInputBackend {
        pub(super) fn load() -> Self {
            const CANDIDATES: [&[u8]; 2] = [b"xinput1_4.dll\0", b"xinput9_1_0.dll\0"];
            for dll_name in CANDIDATES {
                // SAFETY: `dll_name` is a static, NUL-terminated ASCII string.
                let module = unsafe { LoadLibraryA(dll_name.as_ptr()) };
                if module.is_null() {
                    continue;
                }
                // SAFETY: `module` is a non-null HMODULE returned by `LoadLibraryA`,
                // and both symbol names are static NUL-terminated ASCII C strings.
                let get_proc = unsafe { GetProcAddress(module, c"XInputGetState".as_ptr().cast()) };
                // SAFETY: same as above.
                let set_proc = unsafe { GetProcAddress(module, c"XInputSetState".as_ptr().cast()) };
                if get_proc.is_null() || set_proc.is_null() {
                    // SAFETY: `module` was returned by `LoadLibraryA` above and is not retained.
                    unsafe {
                        let _ = FreeLibrary(module);
                    }
                    continue;
                }
                // SAFETY: Both pointers are non-null exports from `xinput1_4.dll` or
                // `xinput9_1_0.dll` matching the documented Win32 `stdcall` signatures.
                let get_state = unsafe { transmute::<FarProc, XInputGetStateFn>(get_proc) };
                // SAFETY: same as above.
                let set_state = unsafe { transmute::<FarProc, XInputSetStateFn>(set_proc) };
                return Self {
                    module,
                    get_state: Some(get_state),
                    set_state: Some(set_state),
                };
            }
            Self {
                module: std::ptr::null_mut(),
                get_state: None,
                set_state: None,
            }
        }

        pub(super) fn poll_xinput(&self, user_index: u32) -> Option<GamepadSnapshot> {
            let get_state = self.get_state?;
            let mut state = MaybeUninit::<XInputState>::zeroed();
            // SAFETY: `state` is a properly aligned, zero-initialized local of the exact
            // `XINPUT_STATE` ABI layout; the pointer is not retained after the call.
            let status = unsafe { get_state(user_index, state.as_mut_ptr()) };
            if status != ERROR_SUCCESS {
                return None;
            }
            // SAFETY: `XInputGetState` returned `ERROR_SUCCESS` and wrote plain integer fields.
            let state = unsafe { state.assume_init() };
            let pad = state.gamepad;
            Some(GamepadSnapshot {
                connected: true,
                buttons: pad.w_buttons,
                axes: GamepadAxisState {
                    left_x: normalize_stick(pad.s_thumb_lx, LEFT_THUMB_DEADZONE),
                    left_y: normalize_stick(pad.s_thumb_ly, LEFT_THUMB_DEADZONE),
                    right_x: normalize_stick(pad.s_thumb_rx, RIGHT_THUMB_DEADZONE),
                    right_y: normalize_stick(pad.s_thumb_ry, RIGHT_THUMB_DEADZONE),
                    left_trigger: normalize_trigger(pad.b_left_trigger, TRIGGER_THRESHOLD),
                    right_trigger: normalize_trigger(pad.b_right_trigger, TRIGGER_THRESHOLD),
                },
            })
        }

        pub(super) fn set_vibration(&self, user_index: u32, left_motor: f32, right_motor: f32) {
            let Some(set_state) = self.set_state else {
                return;
            };
            let vibration = XInputVibration {
                w_left_motor_speed: clamp_rumble_motor(left_motor),
                w_right_motor_speed: clamp_rumble_motor(right_motor),
            };
            // SAFETY: `vibration` is a live local matching `XINPUT_VIBRATION`;
            // the pointer is not retained after the call.
            let _ = unsafe { set_state(user_index, &vibration) };
        }
    }

    impl Drop for XInputBackend {
        fn drop(&mut self) {
            if !self.module.is_null() {
                // SAFETY: `self.module` was returned by `LoadLibraryA` and is owned
                // exclusively by this `XInputBackend`.
                unsafe {
                    let _ = FreeLibrary(self.module);
                }
                self.module = std::ptr::null_mut();
                self.get_state = None;
                self.set_state = None;
            }
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::GamepadSnapshot;

    pub(super) struct XInputBackend;

    impl XInputBackend {
        pub(super) fn load() -> Self {
            Self
        }

        pub(super) fn poll_xinput(&self, _user_index: u32) -> Option<GamepadSnapshot> {
            None
        }

        pub(super) fn set_vibration(&self, _user_index: u32, _left_motor: f32, _right_motor: f32) {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connected_snapshot(buttons: u16, axes: GamepadAxisState) -> GamepadSnapshot {
        GamepadSnapshot {
            connected: true,
            buttons,
            axes,
        }
    }

    #[test]
    fn normalize_stick_applies_deadzone_and_preserves_sign_at_extremes() {
        assert_eq!(normalize_stick(0, LEFT_THUMB_DEADZONE), 0.0);
        assert_eq!(
            normalize_stick(LEFT_THUMB_DEADZONE, LEFT_THUMB_DEADZONE),
            0.0
        );
        assert_eq!(
            normalize_stick(-LEFT_THUMB_DEADZONE, LEFT_THUMB_DEADZONE),
            0.0
        );
        assert!((normalize_stick(i16::MAX, LEFT_THUMB_DEADZONE) - 1.0).abs() < 1e-6);
        assert!((normalize_stick(i16::MIN, LEFT_THUMB_DEADZONE) + 1.0).abs() < 1e-6);

        let mid_pos = normalize_stick(20_308, LEFT_THUMB_DEADZONE);
        assert!(mid_pos > 0.45 && mid_pos < 0.55, "mid_pos={mid_pos}");
        let mid_neg = normalize_stick(-20_308, LEFT_THUMB_DEADZONE);
        assert!(mid_neg < -0.45 && mid_neg > -0.55, "mid_neg={mid_neg}");

        // Degenerate deadzones never divide by zero or panic.
        assert_eq!(normalize_stick(1000, i16::MAX), 0.0);
        assert!((normalize_stick(i16::MAX, 0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn normalize_trigger_applies_threshold_and_clamps_to_unit_range() {
        assert_eq!(normalize_trigger(0, TRIGGER_THRESHOLD), 0.0);
        assert_eq!(normalize_trigger(TRIGGER_THRESHOLD, TRIGGER_THRESHOLD), 0.0);
        assert!((normalize_trigger(u8::MAX, TRIGGER_THRESHOLD) - 1.0).abs() < 1e-6);
        let half = normalize_trigger(142, TRIGGER_THRESHOLD);
        assert!(half > 0.45 && half < 0.55, "half={half}");
        assert_eq!(normalize_trigger(255, 255), 0.0);
    }

    #[test]
    fn clamp_rumble_motor_handles_out_of_range_and_non_finite_values() {
        assert_eq!(clamp_rumble_motor(-1.0), 0);
        assert_eq!(clamp_rumble_motor(0.0), 0);
        assert_eq!(clamp_rumble_motor(f32::NAN), 0);
        assert_eq!(clamp_rumble_motor(f32::NEG_INFINITY), 0);
        assert_eq!(clamp_rumble_motor(f32::INFINITY), 0);
        assert_eq!(clamp_rumble_motor(1.0), u16::MAX);
        assert_eq!(clamp_rumble_motor(2.5), u16::MAX);
        let half = clamp_rumble_motor(0.5);
        assert!((i32::from(half) - 32768).abs() <= 1, "half={half}");
    }

    #[test]
    fn merge_gamepad_left_stick_dpad_and_right_stick_look() {
        let prev = connected_snapshot(0, GamepadAxisState::default());
        let curr = connected_snapshot(
            buttons::DPAD_RIGHT,
            GamepadAxisState {
                left_x: -0.6,
                left_y: 0.75,
                right_x: 0.5,
                right_y: -0.4,
                left_trigger: 0.0,
                right_trigger: 0.0,
            },
        );
        let mut input = GameplayInputState::default();
        merge_gamepad_into_input(&mut input, prev, curr);

        assert!((input.forward - 0.75).abs() < 1e-6);
        assert_eq!(input.backward, 0.0);
        assert!((input.left - 0.6).abs() < 1e-6);
        assert!((input.right - 1.0).abs() < 1e-6);
        assert!((input.look_yaw_delta - 0.5 * RIGHT_STICK_YAW_RAD_PER_TICK).abs() < 1e-6);
        assert!((input.look_pitch_delta + 0.4 * RIGHT_STICK_PITCH_RAD_PER_TICK).abs() < 1e-6);
    }

    #[test]
    fn merge_gamepad_triggers_switch_between_on_foot_and_in_car_modes() {
        let prev = connected_snapshot(0, GamepadAxisState::default());
        let curr = connected_snapshot(
            0,
            GamepadAxisState {
                left_trigger: 0.8,
                right_trigger: 0.9,
                ..GamepadAxisState::default()
            },
        );

        let mut on_foot = GameplayInputState::default();
        merge_gamepad_into_input_for_mode(&mut on_foot, prev, curr, false);
        assert!(on_foot.fire_weapon);
        assert!(on_foot.melee_block_held);
        assert_eq!(on_foot.forward, 0.0);
        assert_eq!(on_foot.backward, 0.0);

        let mut in_car = GameplayInputState::default();
        merge_gamepad_into_input_for_mode(&mut in_car, prev, curr, true);
        assert!(!in_car.fire_weapon);
        assert!(!in_car.melee_block_held);
        assert!((in_car.forward - 0.9).abs() < 1e-6);
        assert!((in_car.backward - 0.8).abs() < 1e-6);
    }

    #[test]
    fn merge_gamepad_rising_edge_and_held_buttons() {
        let empty = connected_snapshot(0, GamepadAxisState::default());
        let all_actions = connected_snapshot(
            buttons::A
                | buttons::B
                | buttons::X
                | buttons::Y
                | buttons::RIGHT_SHOULDER
                | buttons::BACK
                | buttons::LEFT_THUMB
                | buttons::RIGHT_THUMB
                | buttons::START,
            GamepadAxisState::default(),
        );

        // First tick (rising edge): edge-triggered actions fire and held actions engage.
        let mut first_tick = GameplayInputState::default();
        merge_gamepad_into_input(&mut first_tick, empty, all_actions);
        assert!(first_tick.jump_pressed);
        assert!(first_tick.sprint_or_handbrake);
        assert!(first_tick.handbrake);
        assert!(first_tick.crouch);
        assert!(first_tick.reload_weapon);
        assert!(first_tick.enter_exit_car_pressed);
        assert_eq!(first_tick.cycle_weapon_delta, 1);
        assert!(first_tick.camera_cycle_pressed);
        assert!(first_tick.horn_pressed);
        assert!(first_tick.toggle_headlights);
        assert!(pause_pressed(empty, all_actions));

        // Second tick (held): edge-triggered actions do NOT re-fire; held actions stay true.
        let mut second_tick = GameplayInputState::default();
        merge_gamepad_into_input(&mut second_tick, all_actions, all_actions);
        assert!(!second_tick.jump_pressed);
        assert!(second_tick.sprint_or_handbrake);
        assert!(second_tick.handbrake);
        assert!(second_tick.crouch);
        assert!(!second_tick.reload_weapon);
        assert!(!second_tick.enter_exit_car_pressed);
        assert_eq!(second_tick.cycle_weapon_delta, 0);
        assert!(!second_tick.camera_cycle_pressed);
        assert!(second_tick.horn_pressed);
        assert!(!second_tick.toggle_headlights);
        assert!(!pause_pressed(all_actions, all_actions));

        // LB rising edge cycles weapon backward (-1).
        let lb_pressed = connected_snapshot(buttons::LEFT_SHOULDER, GamepadAxisState::default());
        let mut lb_tick = GameplayInputState::default();
        merge_gamepad_into_input(&mut lb_tick, empty, lb_pressed);
        assert_eq!(lb_tick.cycle_weapon_delta, -1);
    }

    #[test]
    fn merge_gamepad_ignores_disconnected_snapshot_and_preserves_keyboard_input() {
        let disconnected = GamepadSnapshot {
            connected: false,
            buttons: buttons::A | buttons::Y | buttons::START,
            axes: GamepadAxisState {
                left_x: 1.0,
                left_y: 1.0,
                right_x: 1.0,
                right_y: 1.0,
                left_trigger: 1.0,
                right_trigger: 1.0,
            },
        };
        let mut input = GameplayInputState {
            forward: 0.5,
            ..GameplayInputState::default()
        };
        merge_gamepad_into_input(&mut input, GamepadSnapshot::default(), disconnected);
        assert!((input.forward - 0.5).abs() < 1e-6);
        assert!(!input.jump_pressed);
        assert!(!input.enter_exit_car_pressed);
        assert!(!pause_pressed(GamepadSnapshot::default(), disconnected));
    }

    #[test]
    fn host_gamepad_rumble_timer_decays_to_zero() {
        let mut pad = HostGamepad::new();
        pad.trigger_rumble(0.6, 0.9, 100);
        assert_eq!(pad.rumble_remaining_ms, 100);
        assert!((pad.rumble_left - 0.6).abs() < 1e-6);
        assert!((pad.rumble_right - 0.9).abs() < 1e-6);

        pad.step_rumble(40);
        assert_eq!(pad.rumble_remaining_ms, 60);
        pad.step_rumble(60);
        assert_eq!(pad.rumble_remaining_ms, 0);
        assert_eq!(pad.rumble_left, 0.0);
        assert_eq!(pad.rumble_right, 0.0);
    }

    #[test]
    fn host_gamepad_wires_live_ijoy_dll_device_state_and_ff_rumble() {
        let mut pad = HostGamepad::new();
        let ijoy = pad.ijoy.as_ref().expect("IJoy bridge should initialize");
        assert_eq!(ijoy.base.get_device_count(), XUSER_MAX_COUNT as i32);

        let snap = connected_snapshot(
            buttons::A | buttons::X,
            GamepadAxisState {
                left_x: 0.5,
                left_y: -0.75,
                right_x: 0.25,
                right_y: 0.0,
                left_trigger: 0.0,
                right_trigger: 0.8,
            },
        );
        ijoy.sync_snapshot(0, snap);
        let state = ijoy.device.get_state();
        assert!(state.x > 0.4 && state.x < 0.6, "state.x={}", state.x);
        assert!(state.y > 0.65 && state.y < 0.85, "state.y={}", state.y);

        pad.trigger_rumble(0.5, 0.7, 120);
        assert!(pad.rumble_left >= 0.5 && pad.rumble_right >= 0.7);
        pad.stop_rumble();
        assert_eq!(pad.rumble_remaining_ms, 0);
    }
}
