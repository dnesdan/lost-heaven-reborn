//! C_ff_manager force-feedback subsystem, PC Game.exe RVAs `0x44430`..`0x45200`,
//! `0x185b20` (VAs `0x444430`..`0x445200`, `0x585b20`), SHA-256
//! 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27.
//! Reference: mafia-re `game/input/C_ff_manager.h`, `game/input/C_ff_manager.cpp`,
//! `ijoy/ijoy.h`, `game/tools.h`, and fresh REA
//! ev_a75ff6c6299369b9dc4944bb4f236873af70a89f07873fd1d2b471dcb35bd8cb.
//!
//! `ForceFeedbackState` preserves the `C_ff_manager::GameInit` (`0x446b0`) scalar
//! state surface used by mission startup, while `ForceFeedbackManager` and its
//! effect types port all 28 remaining `C_ff_manager` functions into safe Rust.

#![forbid(unsafe_code)]

use crate::game_controls::GameControls;

/// DirectInput / IJoy effect type constants (`ijoy/ijoy.h`).
pub const FF_CONSTANT_FORCE: i32 = 0;
pub const FF_RAMP_FORCE: i32 = 1;
pub const FF_SQUARE: i32 = 2;
pub const FF_SINE: i32 = 3;
pub const FF_TRIANGLE: i32 = 4;
pub const FF_SAWTOOTH_UP: i32 = 5;
pub const FF_SAWTOOTH_DOWN: i32 = 6;
pub const FF_SPRING: i32 = 7;
pub const FF_DAMPER: i32 = 8;
pub const FF_INERTIA: i32 = 9;
pub const FF_FRICTION: i32 = 10;
pub const FF_FILE: i32 = 11;
pub const FF_NONE: i32 = 12;

/// `C_FF_effect::GetStatus` flags (`ijoy/ijoy.h`).
pub const FF_STATUS_PLAYING: u32 = 1;
pub const FF_STATUS_EMULATED: u32 = 2;

/// `S_joy_info::type` device subtype constants (`ijoy/ijoy.h`).
pub const JOY_TYPE_NONE: i32 = 0;
pub const JOY_TYPE_UNKNOWN: i32 = 1;
pub const JOY_TYPE_TRADITIONAL: i32 = 2;
pub const JOY_TYPE_FLIGHTSTICK: i32 = 3;
pub const JOY_TYPE_GAMEPAD: i32 = 4;
pub const JOY_TYPE_RUDDER: i32 = 5;
pub const JOY_TYPE_WHEEL: i32 = 6;
pub const JOY_TYPE_HEADTRACKER: i32 = 7;

/// Control device code for a joystick binding (`CONTROL_JOY`).
pub const CONTROL_JOY: u16 = 3;
/// `CTRL_FORWARD + CTRL_SECONDARY` (0x00 + 1).
pub const CTRL_FORWARD_SECONDARY: usize = 0x01;
/// `CTRL_STEER_LEFT + CTRL_SECONDARY` (0x25 + 1).
pub const CTRL_STEER_LEFT_SECONDARY: usize = 0x26;

pub trait JoystickInfoBackend {
    type Error;
    fn force_feedback(
        &mut self,
        global_index: i32,
        controls: &mut GameControls,
    ) -> Result<u8, Self::Error>;
}

#[derive(Debug, PartialEq, Eq)]
pub enum ForceFeedbackFailure<Error> {
    MissingFirstBinding,
    Backend(Error),
}

#[derive(Debug, PartialEq, Eq)]
pub struct ForceFeedbackState {
    human_effects: u8,
    car_effects: u8,
    reset_value: i32,
    game_init_complete: bool,
}

impl ForceFeedbackState {
    /// Caller-supplied process state. The session supplies the zeroed global
    /// and InitSystem::Reset state; this is not the native constructor.
    pub fn from_process_state(human_effects: u8, car_effects: u8, reset_value: i32) -> Self {
        Self {
            human_effects,
            car_effects,
            reset_value,
            game_init_complete: false,
        }
    }

    pub fn human_effects(&self) -> bool {
        self.human_effects != 0
    }
    pub fn car_effects(&self) -> bool {
        self.car_effects != 0
    }
    pub fn effect_flag_bytes(&self) -> [u8; 2] {
        [self.human_effects, self.car_effects]
    }
    pub fn reset_value(&self) -> i32 {
        self.reset_value
    }
    pub fn game_init_complete(&self) -> bool {
        self.game_init_complete
    }

    pub fn game_init<Backend: JoystickInfoBackend>(
        &mut self,
        controls: &mut GameControls,
        backend: &mut Backend,
    ) -> Result<(), ForceFeedbackFailure<Backend::Error>> {
        self.game_init_complete = false;
        let mut binding = controls
            .binding(1)
            .ok_or(ForceFeedbackFailure::MissingFirstBinding)?;
        self.human_effects = if binding.device == 3 {
            backend
                .force_feedback(binding.joystick_index, controls)
                .map_err(ForceFeedbackFailure::Backend)?
        } else {
            0
        };
        controls.copy_control(0x26, Some(&mut binding));
        if binding.device == 3 {
            let car_effects = backend
                .force_feedback(binding.joystick_index, controls)
                .map_err(ForceFeedbackFailure::Backend)?;
            self.reset_value = 0;
            self.car_effects = car_effects;
        } else {
            self.car_effects = 0;
            self.reset_value = 0;
        }
        self.game_init_complete = true;
        Ok(())
    }
}

/// Opaque handle to a joystick-owned `C_FF_effect`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ForceFeedbackEffectHandle(pub u64);

/// Subset of `S_joy_info` read by `C_ff_manager`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct JoystickDeviceInfo {
    pub force_feedback: bool,
    pub device_type: i32,
}

/// `S_condition` (`ijoy/ijoy.h`), fields of `DICONDITION` scaled to `-1..1`
/// (saturations and dead band to `0..1`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ForceFeedbackCondition {
    pub offset: f32,
    pub pos_coeff: f32,
    pub neg_coeff: f32,
    pub pos_sat: f32,
    pub neg_sat: f32,
    pub dead_band: f32,
}

impl ForceFeedbackCondition {
    pub fn is_finite(&self) -> bool {
        self.offset.is_finite()
            && self.pos_coeff.is_finite()
            && self.neg_coeff.is_finite()
            && self.pos_sat.is_finite()
            && self.neg_sat.is_finite()
            && self.dead_band.is_finite()
    }
}

/// Safe Rust abstraction over `C_Joy` and `C_FF_effect` operations used by `C_ff_manager`.
pub trait ForceFeedbackBackend {
    fn joystick_info(&mut self, joystick_index: i32) -> Option<JoystickDeviceInfo>;
    fn create_effect(&mut self, joystick_index: i32) -> Option<ForceFeedbackEffectHandle>;
    fn release_effect(&mut self, handle: ForceFeedbackEffectHandle);
    fn play_effect(
        &mut self,
        handle: ForceFeedbackEffectHandle,
        iterations: u32,
        solo: bool,
    ) -> bool;
    fn stop_effect(&mut self, handle: ForceFeedbackEffectHandle, unload: bool);
    fn effect_status(&mut self, handle: ForceFeedbackEffectHandle) -> u32;
    fn set_effect(
        &mut self,
        handle: ForceFeedbackEffectHandle,
        effect_type: i32,
        direction: f32,
        duration: u32,
        gain: f32,
    );
    fn update_effect(&mut self, handle: ForceFeedbackEffectHandle);
    fn set_direction(&mut self, handle: ForceFeedbackEffectHandle, direction: f32, update: bool);
    fn set_gain(&mut self, handle: ForceFeedbackEffectHandle, gain: f32, update: bool);
    fn set_duration(&mut self, handle: ForceFeedbackEffectHandle, duration: u32, update: bool);
    fn set_constant_force(
        &mut self,
        handle: ForceFeedbackEffectHandle,
        magnitude: f32,
        update: bool,
    );
    fn set_ramp_force(
        &mut self,
        handle: ForceFeedbackEffectHandle,
        start: f32,
        end: f32,
        update: bool,
    );
    #[allow(clippy::too_many_arguments)] // Mirrors C_FF_effect::SetPeriodic + explicit handle.
    fn set_periodic_force(
        &mut self,
        handle: ForceFeedbackEffectHandle,
        magnitude: f32,
        offset: f32,
        invert: f32,
        period: u32,
        update: bool,
    );
    fn set_condition(
        &mut self,
        handle: ForceFeedbackEffectHandle,
        condition_0: Option<&ForceFeedbackCondition>,
        condition_1: Option<&ForceFeedbackCondition>,
        update: bool,
    );
}

#[inline]
fn sanitize_finite(value: f32) -> f32 {
    if value.is_finite() {
        value
    } else {
        0.0
    }
}

#[inline]
fn is_periodic_type(effect_type: i32) -> bool {
    matches!(
        effect_type,
        FF_SQUARE | FF_SINE | FF_TRIANGLE | FF_SAWTOOTH_UP | FF_SAWTOOTH_DOWN
    )
}

#[inline]
fn is_condition_type(effect_type: i32) -> bool {
    matches!(
        effect_type,
        FF_SPRING | FF_DAMPER | FF_INERTIA | FF_FRICTION
    )
}

/// `C_ff_manager::S_envelope` (`0x10` bytes).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ForceFeedbackEnvelope {
    pub attack_level: f32,
    pub attack_time: u32,
    pub fade_level: f32,
    pub fade_time: u32,
}

impl ForceFeedbackEnvelope {
    /// Port of `C_ff_manager::S_envelope::S_envelope` (Game.exe RVA `0x44430`, VA `0x444430`).
    pub fn new() -> Self {
        Self {
            attack_level: 0.0,
            attack_time: 0,
            fade_level: 0.0,
            fade_time: 0,
        }
    }
}

impl Default for ForceFeedbackEnvelope {
    fn default() -> Self {
        Self::new()
    }
}

/// Subclass-specific state for `S_effect`'s four concrete derivations.
#[derive(Debug, Clone, PartialEq)]
pub enum ForceFeedbackPayload {
    Base,
    Constant {
        magnitude: f32,
    },
    Ramp {
        start: f32,
        end: f32,
    },
    Periodic {
        magnitude: f32,
        offset: f32,
        invert: f32,
        period: u32,
    },
    Condition {
        condition_0: Option<ForceFeedbackCondition>,
        condition_1: Option<ForceFeedbackCondition>,
    },
}

/// `C_ff_manager::S_effect` and its four concrete effect kinds.
#[derive(Debug, Clone, PartialEq)]
pub struct ForceFeedbackEffect {
    pub envelope: ForceFeedbackEnvelope,
    pub effect_type: i32,
    pub direction: f32,
    pub gain: f32,
    pub duration: u32,
    pub priority: u32,
    pub human: bool,
    pub waiting: bool,
    pub joy: Option<i32>,
    pub id: i32,
    pub effect: Option<ForceFeedbackEffectHandle>,
    pub payload: ForceFeedbackPayload,
}

impl ForceFeedbackEffect {
    /// Port of `C_ff_manager::S_effect::S_effect` (Game.exe RVA `0x44440`, VA `0x444440`).
    pub fn new(
        effect_type: i32,
        direction: f32,
        duration: u32,
        gain: f32,
        priority: u32,
        human: bool,
    ) -> Self {
        Self {
            envelope: ForceFeedbackEnvelope::new(),
            effect_type,
            direction: sanitize_finite(direction),
            gain: sanitize_finite(gain),
            duration,
            priority,
            human,
            waiting: false,
            joy: None,
            id: 0,
            effect: None,
            payload: ForceFeedbackPayload::Base,
        }
    }

    /// Port of `C_ff_manager::S_constant_effect::S_constant_effect`.
    pub fn new_constant(
        direction: f32,
        duration: u32,
        gain: f32,
        priority: u16,
        human: bool,
    ) -> Self {
        let mut effect = Self::new(
            FF_CONSTANT_FORCE,
            direction,
            duration,
            gain,
            u32::from(priority),
            human,
        );
        effect.payload = ForceFeedbackPayload::Constant { magnitude: 0.0 };
        effect
    }

    /// Port of `C_ff_manager::S_ramp_effect::S_ramp_effect`.
    pub fn new_ramp(direction: f32, duration: u32, gain: f32, priority: u16, human: bool) -> Self {
        let mut effect = Self::new(
            FF_RAMP_FORCE,
            direction,
            duration,
            gain,
            u32::from(priority),
            human,
        );
        effect.payload = ForceFeedbackPayload::Ramp {
            start: 0.0,
            end: 0.0,
        };
        effect
    }

    /// Port of `C_ff_manager::S_periodic_effect::S_periodic_effect`
    /// (Game.exe RVA `0x44570`, VA `0x444570`).
    ///
    /// A type that is not one of `FF_SQUARE..=FF_SAWTOOTH_DOWN` becomes `FF_NONE`.
    pub fn new_periodic(
        effect_type: i32,
        direction: f32,
        duration: u32,
        gain: f32,
        priority: u16,
        human: bool,
    ) -> Self {
        let mut effect = Self::new(
            effect_type,
            direction,
            duration,
            gain,
            u32::from(priority),
            human,
        );
        if !is_periodic_type(effect.effect_type) {
            effect.effect_type = FF_NONE;
        }
        effect.payload = ForceFeedbackPayload::Periodic {
            magnitude: 0.0,
            offset: 0.0,
            invert: 0.0,
            period: 0,
        };
        effect
    }

    /// Port of `C_ff_manager::S_condition_effect::S_condition_effect`.
    pub fn new_condition(
        effect_type: i32,
        direction: f32,
        duration: u32,
        gain: f32,
        priority: u16,
        human: bool,
    ) -> Self {
        let mut effect = Self::new(
            effect_type,
            direction,
            duration,
            gain,
            u32::from(priority),
            human,
        );
        effect.payload = ForceFeedbackPayload::Condition {
            condition_0: None,
            condition_1: None,
        };
        effect
    }

    /// Port of `C_ff_manager::S_effect::Update` (Game.exe RVA `0x44490`, VA `0x444490`).
    pub fn update<B: ForceFeedbackBackend>(&self, backend: &mut B) {
        if let Some(handle) = self.effect {
            backend.set_direction(handle, self.direction, true);
            backend.set_gain(handle, self.gain, true);
            backend.set_duration(handle, self.duration, true);
        }
    }

    /// Virtual `S_effect::Update` dispatch matching the concrete subclass vtable override.
    pub fn update_for_kind<B: ForceFeedbackBackend>(&self, backend: &mut B) {
        match &self.payload {
            ForceFeedbackPayload::Base => self.update(backend),
            ForceFeedbackPayload::Constant { magnitude } => {
                if let Some(handle) = self.effect {
                    backend.set_constant_force(handle, *magnitude, true);
                }
            }
            ForceFeedbackPayload::Ramp { start, end } => {
                if let Some(handle) = self.effect {
                    backend.set_ramp_force(handle, *start, *end, true);
                }
            }
            ForceFeedbackPayload::Periodic {
                magnitude,
                offset,
                invert,
                period,
            } => {
                if let Some(handle) = self.effect {
                    backend.set_periodic_force(handle, *magnitude, *offset, *invert, *period, true);
                }
            }
            ForceFeedbackPayload::Condition {
                condition_0,
                condition_1,
            } => {
                if let Some(handle) = self.effect {
                    backend.set_condition(handle, condition_0.as_ref(), condition_1.as_ref(), true);
                }
            }
        }
    }

    /// Port of `C_ff_manager::S_effect::IsPlaying` (Game.exe RVA `0x444d0`, VA `0x4444d0`).
    pub fn is_playing<B: ForceFeedbackBackend>(&self, backend: &mut B) -> bool {
        if let Some(handle) = self.effect {
            if backend.effect_status(handle) == FF_STATUS_PLAYING {
                return true;
            }
        }
        false
    }

    /// Port of `C_ff_manager::S_effect::SetType` (Game.exe RVA `0x44500`, VA `0x444500`).
    pub fn set_type<B: ForceFeedbackBackend>(&self, backend: &mut B) {
        if let Some(handle) = self.effect {
            backend.set_effect(
                handle,
                self.effect_type,
                self.direction,
                self.duration,
                self.gain,
            );
        }
    }

    pub fn ff_effect(&self) -> Option<ForceFeedbackEffectHandle> {
        self.effect
    }
}

/// `S_timer` (`game/tools.h`) used by `C_ff_manager::wait_timer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ForceFeedbackTimer {
    pub time: u32,
    pub period: u32,
}

impl ForceFeedbackTimer {
    pub fn new() -> Self {
        Self {
            time: 0,
            period: 200,
        }
    }

    pub fn reset(&mut self, period: u32) {
        self.time = 0;
        self.period = period;
    }

    pub fn tick(&mut self, delta: u32) -> bool {
        self.time = self.time.saturating_add(delta);
        if self.time <= self.period {
            return false;
        }
        self.time -= self.period;
        true
    }
}

impl Default for ForceFeedbackTimer {
    fn default() -> Self {
        Self::new()
    }
}

/// Full safe Rust port of `C_ff_manager` (`game/input/C_ff_manager.h`, `C_ff_manager.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct ForceFeedbackManager {
    effects: Vec<ForceFeedbackEffect>,
    started_effects: Vec<ForceFeedbackEffect>,
    next_id: i32,
    wait_timer: ForceFeedbackTimer,
    human_effects: bool,
    car_effects: bool,
}

impl ForceFeedbackManager {
    /// Port of `C_ff_manager::C_ff_manager` (Game.exe RVA `0x44630`, VA `0x444630`).
    pub fn new() -> Self {
        let mut wait_timer = ForceFeedbackTimer::new();
        wait_timer.reset(1000);
        Self {
            effects: Vec::new(),
            started_effects: Vec::new(),
            next_id: 0,
            wait_timer,
            human_effects: false,
            car_effects: false,
        }
    }

    /// Port of `C_ff_manager::~C_ff_manager` (Game.exe RVA `0x44670`, VA `0x444670`).
    ///
    /// Releases all remaining effect handles before clearing both effect vectors.
    pub fn destroy<B: ForceFeedbackBackend>(&mut self, backend: &mut B) {
        self.release_all_effects(backend);
    }

    /// Port of `C_ff_manager::Reset` (Game.exe RVA `0x446a0`, VA `0x4446a0`).
    ///
    /// Releases any active handles before resetting `next_id` to `0`.
    pub fn reset<B: ForceFeedbackBackend>(&mut self, backend: &mut B) {
        self.release_all_effects(backend);
        self.next_id = 0;
    }

    /// Port of `C_ff_manager::GameDone` (Game.exe RVA `0x44740`, VA `0x444740`).
    ///
    /// Releases stopped effects, stops and releases started effects, and clears both lists.
    pub fn game_done<B: ForceFeedbackBackend>(&mut self, backend: &mut B) {
        self.release_all_effects(backend);
    }

    fn release_all_effects<B: ForceFeedbackBackend>(&mut self, backend: &mut B) {
        for effect in self.effects.drain(..) {
            if let Some(handle) = effect.ff_effect() {
                backend.release_effect(handle);
            }
        }
        for effect in self.started_effects.drain(..) {
            if let Some(handle) = effect.ff_effect() {
                backend.stop_effect(handle, true);
                backend.release_effect(handle);
            }
        }
    }

    /// Synchronizes `human_effects`, `car_effects`, and `next_id` from a completed
    /// `ForceFeedbackState` produced by `C_ff_manager::GameInit`.
    pub fn sync_from_init_state(&mut self, state: &ForceFeedbackState) {
        self.human_effects = state.human_effects();
        self.car_effects = state.car_effects();
        self.next_id = state.reset_value();
    }

    pub fn set_effect_flags(&mut self, human_effects: bool, car_effects: bool) {
        self.human_effects = human_effects;
        self.car_effects = car_effects;
    }

    pub fn effects(&self) -> &[ForceFeedbackEffect] {
        &self.effects
    }

    pub fn started_effects(&self) -> &[ForceFeedbackEffect] {
        &self.started_effects
    }

    pub fn next_id(&self) -> i32 {
        self.next_id
    }

    pub fn wait_timer(&self) -> ForceFeedbackTimer {
        self.wait_timer
    }

    /// Port of `C_ff_manager::CreateEffect` (Game.exe RVA `0x44810`, VA `0x444810`).
    ///
    /// Returns `None` for an unknown `effect_type` or if `next_id` would overflow,
    /// guarding against the original C++ null dereference on unknown types and
    /// unguarded `UpdateEffect()` call when joystick creation fails.
    #[allow(clippy::too_many_arguments)] // Mirrors C_ff_manager::CreateEffect + controls/backend.
    pub fn create_effect<B: ForceFeedbackBackend>(
        &mut self,
        effect_type: i32,
        direction: f32,
        duration: u32,
        gain: f32,
        priority: u16,
        human: bool,
        controls: &GameControls,
        backend: &mut B,
    ) -> Option<i32> {
        let next_after = self.next_id.checked_add(1)?;
        let mut effect = match effect_type {
            FF_CONSTANT_FORCE => {
                ForceFeedbackEffect::new_constant(direction, duration, gain, priority, human)
            }
            FF_RAMP_FORCE => {
                ForceFeedbackEffect::new_ramp(direction, duration, gain, priority, human)
            }
            FF_SQUARE | FF_SINE | FF_TRIANGLE | FF_SAWTOOTH_UP | FF_SAWTOOTH_DOWN => {
                ForceFeedbackEffect::new_periodic(
                    effect_type,
                    direction,
                    duration,
                    gain,
                    priority,
                    human,
                )
            }
            FF_SPRING | FF_DAMPER | FF_INERTIA | FF_FRICTION => ForceFeedbackEffect::new_condition(
                effect_type,
                direction,
                duration,
                gain,
                priority,
                human,
            ),
            _ => return None,
        };
        let id = self.next_id;
        self.next_id = next_after;
        effect.id = id;
        effect.joy = None;

        let control_slot = if effect.human {
            CTRL_FORWARD_SECONDARY
        } else {
            CTRL_STEER_LEFT_SECONDARY
        };
        if let Some(binding) = controls.binding(control_slot) {
            if binding.device == CONTROL_JOY && binding.joystick_index >= 0 {
                if let Some(joy_effect) = backend.create_effect(binding.joystick_index) {
                    effect.effect = Some(joy_effect);
                    effect.joy = Some(binding.joystick_index);
                }
            }
        }

        self.effects.push(effect);
        if let Some(pushed) = self.effects.last() {
            pushed.set_type(backend);
            if let Some(handle) = pushed.ff_effect() {
                backend.update_effect(handle);
            }
        }
        Some(id)
    }

    /// Port of `C_ff_manager::GetEffect` (Game.exe RVA `0x44a70`, VA `0x444a70`).
    pub fn get_effect(&self, id: i32) -> Option<&ForceFeedbackEffect> {
        self.effects
            .iter()
            .find(|effect| effect.id == id)
            .or_else(|| self.started_effects.iter().find(|effect| effect.id == id))
    }

    /// Mutable counterpart to [`Self::get_effect`].
    pub fn get_effect_mut(&mut self, id: i32) -> Option<&mut ForceFeedbackEffect> {
        if let Some(effect) = self.effects.iter_mut().find(|effect| effect.id == id) {
            return Some(effect);
        }
        self.started_effects
            .iter_mut()
            .find(|effect| effect.id == id)
    }

    /// Port of `C_ff_manager::SetConstantForce` (Game.exe RVA `0x44ae0`, VA `0x444ae0`).
    pub fn set_constant_force<B: ForceFeedbackBackend>(
        &mut self,
        id: i32,
        magnitude: f32,
        backend: &mut B,
    ) {
        if !magnitude.is_finite() {
            return;
        }
        if let Some(effect) = self.get_effect_mut(id) {
            if effect.effect_type == FF_CONSTANT_FORCE {
                if let ForceFeedbackPayload::Constant {
                    magnitude: ref mut slot,
                } = effect.payload
                {
                    *slot = magnitude;
                    if effect.is_playing(backend) {
                        effect.update_for_kind(backend);
                    }
                }
            }
        }
    }

    /// Port of `C_ff_manager::SetRampForce` (Game.exe RVA `0x44b20`, VA `0x444b20`).
    pub fn set_ramp_force<B: ForceFeedbackBackend>(
        &mut self,
        id: i32,
        start: f32,
        end: f32,
        backend: &mut B,
    ) {
        if !start.is_finite() || !end.is_finite() {
            return;
        }
        if let Some(effect) = self.get_effect_mut(id) {
            if effect.effect_type == FF_RAMP_FORCE {
                if let ForceFeedbackPayload::Ramp {
                    start: ref mut start_slot,
                    end: ref mut end_slot,
                } = effect.payload
                {
                    *start_slot = start;
                    *end_slot = end;
                    if effect.is_playing(backend) {
                        effect.update_for_kind(backend);
                    }
                }
            }
        }
    }

    /// Port of `C_ff_manager::SetPeriodicForce` (Game.exe RVA `0x44b60`, VA `0x444b60`).
    #[allow(clippy::too_many_arguments)] // Mirrors C_ff_manager::SetPeriodicForce + backend.
    pub fn set_periodic_force<B: ForceFeedbackBackend>(
        &mut self,
        id: i32,
        magnitude: f32,
        offset: f32,
        invert: f32,
        period: u32,
        backend: &mut B,
    ) {
        if !magnitude.is_finite() || !offset.is_finite() || !invert.is_finite() {
            return;
        }
        if let Some(effect) = self.get_effect_mut(id) {
            if is_periodic_type(effect.effect_type) {
                if let ForceFeedbackPayload::Periodic {
                    magnitude: ref mut mag_slot,
                    offset: ref mut off_slot,
                    invert: ref mut inv_slot,
                    period: ref mut per_slot,
                } = effect.payload
                {
                    *mag_slot = magnitude;
                    *off_slot = offset;
                    *inv_slot = invert;
                    *per_slot = period;
                    if effect.is_playing(backend) {
                        effect.update_for_kind(backend);
                    }
                }
            }
        }
    }

    /// Port of `C_ff_manager::SetCondition` (Game.exe RVA `0x44bc0`, VA `0x444bc0`).
    pub fn set_condition<B: ForceFeedbackBackend>(
        &mut self,
        id: i32,
        condition_0: ForceFeedbackCondition,
        condition_1: ForceFeedbackCondition,
        backend: &mut B,
    ) {
        if !condition_0.is_finite() || !condition_1.is_finite() {
            return;
        }
        if let Some(effect) = self.get_effect_mut(id) {
            if is_condition_type(effect.effect_type) {
                if let ForceFeedbackPayload::Condition {
                    condition_0: ref mut slot_0,
                    condition_1: ref mut slot_1,
                } = effect.payload
                {
                    *slot_0 = Some(condition_0);
                    *slot_1 = Some(condition_1);
                    if effect.is_playing(backend) {
                        effect.update_for_kind(backend);
                    }
                }
            }
        }
    }

    /// Port of `C_ff_manager::SetGain` (Game.exe RVA `0x44c40`, VA `0x444c40`).
    pub fn set_gain<B: ForceFeedbackBackend>(&mut self, id: i32, gain: f32, backend: &mut B) {
        if !gain.is_finite() {
            return;
        }
        if let Some(effect) = self.get_effect_mut(id) {
            if effect.effect_type != FF_NONE {
                effect.gain = gain;
                if let Some(handle) = effect.ff_effect() {
                    backend.set_gain(handle, gain, true);
                }
            }
        }
    }

    /// Port of `C_ff_manager::SetDirection` (Game.exe RVA `0x44c70`, VA `0x444c70`).
    pub fn set_direction<B: ForceFeedbackBackend>(
        &mut self,
        id: i32,
        direction: f32,
        backend: &mut B,
    ) {
        if !direction.is_finite() {
            return;
        }
        if let Some(effect) = self.get_effect_mut(id) {
            if effect.effect_type != FF_NONE {
                effect.direction = direction;
                if let Some(handle) = effect.ff_effect() {
                    backend.set_direction(handle, direction, true);
                }
            }
        }
    }

    /// Port of `C_ff_manager::SetDuration` (Game.exe RVA `0x44ca0`, VA `0x444ca0`).
    pub fn set_duration<B: ForceFeedbackBackend>(
        &mut self,
        id: i32,
        duration: u32,
        backend: &mut B,
    ) {
        if let Some(effect) = self.get_effect_mut(id) {
            if effect.effect_type != FF_NONE {
                effect.duration = duration;
                if let Some(handle) = effect.ff_effect() {
                    backend.set_duration(handle, duration, true);
                }
            }
        }
    }

    /// Port of `C_ff_manager::IsWheel` (Game.exe RVA `0x44ce0`, VA `0x444ce0`).
    ///
    /// Guards missing effect IDs and out-of-range joystick indices safely.
    pub fn is_wheel<B: ForceFeedbackBackend>(&self, id: i32, backend: &mut B) -> bool {
        let effect = match self.get_effect(id) {
            Some(effect) => effect,
            None => return false,
        };
        let joy_index = match effect.joy {
            Some(index) if index >= 0 => index,
            _ => return false,
        };
        match backend.joystick_info(joy_index) {
            Some(info) => info.device_type == JOY_TYPE_WHEEL,
            None => false,
        }
    }

    /// Port of `C_ff_manager::Start` (Game.exe RVA `0x44d20`, VA `0x444d20`).
    pub fn start<B: ForceFeedbackBackend>(&mut self, id: i32, backend: &mut B) -> bool {
        let (handle, priority) = match self.get_effect(id) {
            Some(effect) if effect.effect_type != FF_NONE => {
                if effect.is_playing(backend) {
                    if let Some(handle) = effect.ff_effect() {
                        backend.stop_effect(handle, true);
                    }
                }
                if effect.is_playing(backend) {
                    return false;
                }
                let handle = match effect.ff_effect() {
                    Some(handle) => handle,
                    None => return false,
                };
                effect.update_for_kind(backend);
                (handle, effect.priority)
            }
            _ => return false,
        };

        loop {
            if backend.play_effect(handle, 0, false) {
                break;
            }
            let lowest_info = self
                .get_lowest(backend)
                .map(|lowest| (lowest.id, lowest.priority));
            let (lowest_id, lowest_priority) = match lowest_info {
                Some(info) => info,
                None => {
                    if let Some(effect) = self.get_effect_mut(id) {
                        effect.waiting = true;
                    }
                    return false;
                }
            };
            let lowest_playing = self
                .get_effect(lowest_id)
                .map(|lowest| lowest.is_playing(backend))
                .unwrap_or(false);
            if lowest_priority >= priority && lowest_playing {
                if let Some(effect) = self.get_effect_mut(id) {
                    effect.waiting = true;
                }
                return false;
            }
            self.stop(lowest_id, backend);
        }

        if let Some(pos) = self.effects.iter().position(|effect| effect.id == id) {
            let effect = self.effects.remove(pos);
            self.started_effects.push(effect);
        }
        true
    }

    /// Port of `C_ff_manager::DeleteEffect` (Game.exe RVA `0x44fb0`, VA `0x444fb0`).
    pub fn delete_effect<B: ForceFeedbackBackend>(&mut self, id: i32, backend: &mut B) {
        if let Some(pos) = self.effects.iter().position(|effect| effect.id == id) {
            let removed = self.effects.remove(pos);
            if let Some(handle) = removed.ff_effect() {
                backend.release_effect(handle);
            }
        }
        if let Some(pos) = self
            .started_effects
            .iter()
            .position(|effect| effect.id == id)
        {
            let removed = self.started_effects.remove(pos);
            if let Some(handle) = removed.ff_effect() {
                backend.stop_effect(handle, true);
                backend.release_effect(handle);
            }
        }
        self.start_waiting(backend);
    }

    /// Port of `C_ff_manager::Stop` (Game.exe RVA `0x45080`, VA `0x445080`).
    pub fn stop<B: ForceFeedbackBackend>(&mut self, id: i32, backend: &mut B) {
        if let Some(pos) = self
            .started_effects
            .iter()
            .position(|effect| effect.id == id)
        {
            let effect = self.started_effects.remove(pos);
            if let Some(handle) = effect.ff_effect() {
                backend.stop_effect(handle, true);
            }
            self.effects.push(effect);
        }
    }

    /// Port of `C_ff_manager::GetLowest` (Game.exe RVA `0x450e0`, VA `0x4450e0`).
    ///
    /// Picks a stopped started-effect over a playing one regardless of priority;
    /// when both have the same playing state, picks the strictly lower priority.
    pub fn get_lowest<B: ForceFeedbackBackend>(
        &self,
        backend: &mut B,
    ) -> Option<&ForceFeedbackEffect> {
        let first = self.started_effects.first()?;
        let mut lowest_index = 0usize;
        let mut lowest_priority = first.priority;
        for index in 1..self.started_effects.len() {
            let current = &self.started_effects[index];
            let lowest = &self.started_effects[lowest_index];
            let current_playing = current.is_playing(backend);
            let lowest_playing = lowest.is_playing(backend);
            if current_playing == lowest_playing {
                if current.priority < lowest_priority {
                    lowest_priority = current.priority;
                    lowest_index = index;
                }
            } else if !current_playing {
                lowest_priority = current.priority;
                lowest_index = index;
            }
        }
        self.started_effects.get(lowest_index)
    }

    /// Port of `C_ff_manager::GetWaiting` (Game.exe RVA `0x451a0`, VA `0x4451a0`).
    ///
    /// Returns the waiting endless (`duration == 0`) unstarted effect with the
    /// highest strictly-positive priority.
    pub fn get_waiting(&self) -> Option<&ForceFeedbackEffect> {
        let mut best: u32 = 0;
        let mut found: Option<&ForceFeedbackEffect> = None;
        for effect in &self.effects {
            if effect.priority > best && effect.waiting && effect.duration == 0 {
                best = effect.priority;
                found = Some(effect);
            }
        }
        found
    }

    /// Port of `C_ff_manager::Tick` (Game.exe RVA `0x451e0`, VA `0x4451e0`).
    ///
    /// Advances `wait_timer` by 1000 ms regardless of `_time`, matching the
    /// original Game.exe behavior where waiting effects are retried from the
    /// second tick onward.
    pub fn tick<B: ForceFeedbackBackend>(&mut self, _time: u32, backend: &mut B) {
        if self.wait_timer.tick(1000) {
            self.start_waiting(backend);
        }
    }

    /// Port of `C_ff_manager::StartWaiting` (Game.exe RVA `0x45200`, VA `0x445200`).
    pub fn start_waiting<B: ForceFeedbackBackend>(&mut self, backend: &mut B) {
        let mut next_id = self.get_waiting().map(|effect| effect.id);
        let mut started = true;
        while let Some(id) = next_id {
            if !started {
                break;
            }
            started = self.start(id, backend);
            next_id = self.get_waiting().map(|effect| effect.id);
        }
    }

    /// Port of `C_ff_manager::HasEffects` (Game.exe RVA `0x185b20`, VA `0x585b20`).
    pub fn has_effects(&self, human: bool) -> bool {
        if human {
            self.human_effects
        } else {
            self.car_effects
        }
    }
}

impl Default for ForceFeedbackManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_controls::{
        ControlAllocationSeed, ControlBinding, ControlBindingBackend, ControlGraph,
        ControlJoystick, ControlRefBackend, LiveControlBinding,
    };

    struct Backend {
        calls: Vec<i32>,
        replies: std::collections::VecDeque<Result<u8, &'static str>>,
        redirect_second: Option<ControlBinding>,
    }
    impl ControlRefBackend for Backend {
        type Error = &'static str;
        fn add_ref(&mut self, _: ControlJoystick) -> Result<(), Self::Error> {
            Ok(())
        }
        fn release(&mut self, _: ControlJoystick) -> Result<(), Self::Error> {
            Ok(())
        }
    }
    impl ControlBindingBackend for Backend {
        fn define_keys(
            &mut self,
            _: ControlGraph,
            _: &mut GameControls,
        ) -> Result<(), Self::Error> {
            Ok(())
        }
        fn set_axis_mode(
            &mut self,
            _: ControlJoystick,
            _: u16,
            _: u32,
            _: &mut GameControls,
        ) -> Result<(), Self::Error> {
            Ok(())
        }
    }
    impl JoystickInfoBackend for Backend {
        type Error = &'static str;
        fn force_feedback(
            &mut self,
            index: i32,
            controls: &mut GameControls,
        ) -> Result<u8, Self::Error> {
            self.calls.push(index);
            if let Some(binding) = self.redirect_second.take() {
                assert!(controls.replace_binding_slot(0x26, binding));
            }
            self.replies.pop_front().expect("unexpected joystick read")
        }
    }
    fn setup(
        last_slot: Option<i32>,
        replies: Vec<Result<u8, &'static str>>,
    ) -> (GameControls, Backend) {
        let mut backend = Backend {
            calls: Vec::new(),
            replies: replies.into(),
            redirect_second: None,
        };
        let mut controls = GameControls::construct(ControlAllocationSeed {
            last_input: [0; 12],
            keys: [0; 64],
            key_refs: [0; 64],
            mouse_refs: [0; 4],
            key_mask: 0,
            mouse_mask: 0,
            name: [0; 32],
        });
        if let Some(index) = last_slot {
            controls
                .set_control(LiveControlBinding::Null, index, &mut backend)
                .unwrap();
        }
        (controls, backend)
    }
    fn joy(index: i32) -> ControlBinding {
        ControlBinding {
            device: 3,
            code: 0,
            half: 0,
            joystick_index: index,
        }
    }

    #[test]
    fn missing_first_control_is_not_a_zero_binding() {
        let (mut controls, mut backend) = setup(None, vec![]);
        let mut state = ForceFeedbackState::from_process_state(4, 5, 6);
        assert_eq!(
            state.game_init(&mut controls, &mut backend),
            Err(ForceFeedbackFailure::MissingFirstBinding)
        );
        assert_eq!(state.effect_flag_bytes(), [4, 5]);
        assert_eq!(state.reset_value(), 6);
        assert!(!state.game_init_complete());
        assert!(backend.calls.is_empty());
    }

    #[test]
    fn second_out_of_range_control_reuses_first_binding() {
        let (mut controls, mut backend) = setup(Some(1), vec![Ok(0x80), Ok(2)]);
        controls.replace_binding_slot(1, joy(7));
        let mut state = ForceFeedbackState::from_process_state(4, 5, 6);
        state.game_init(&mut controls, &mut backend).unwrap();
        assert_eq!(backend.calls, [7, 7]);
        assert_eq!(state.effect_flag_bytes(), [0x80, 2]);
        assert!(state.human_effects() && state.car_effects());
        assert_eq!(state.reset_value(), 0);
    }

    #[test]
    fn second_binding_is_read_after_first_get_info_callback() {
        let (mut controls, mut backend) = setup(Some(0x26), vec![Ok(1), Ok(0)]);
        controls.replace_binding_slot(1, joy(2));
        backend.redirect_second = Some(joy(9));
        let mut state = ForceFeedbackState::from_process_state(4, 5, 6);
        state.game_init(&mut controls, &mut backend).unwrap();
        assert_eq!(backend.calls, [2, 9]);
        assert_eq!(state.effect_flag_bytes(), [1, 0]);
    }

    #[test]
    fn get_info_failure_preserves_the_reached_store_prefix() {
        for fail_first in [true, false] {
            let replies = if fail_first {
                vec![Err("device")]
            } else {
                vec![Ok(3), Err("device")]
            };
            let (mut controls, mut backend) = setup(Some(0x26), replies);
            controls.replace_binding_slot(1, joy(-1));
            controls.replace_binding_slot(0x26, joy(4));
            let mut state = ForceFeedbackState::from_process_state(4, 5, 6);
            assert_eq!(
                state.game_init(&mut controls, &mut backend),
                Err(ForceFeedbackFailure::Backend("device"))
            );
            assert_eq!(
                state.effect_flag_bytes(),
                [if fail_first { 4 } else { 3 }, 5]
            );
            assert_eq!(state.reset_value(), 6);
            assert!(!state.game_init_complete());
            assert_eq!(
                backend.calls,
                if fail_first { vec![-1] } else { vec![-1, 4] }
            );
        }
    }

    #[test]
    fn non_joystick_bindings_do_not_read_the_global_inventory() {
        let (mut controls, mut backend) = setup(Some(0x26), vec![]);
        let mut state = ForceFeedbackState::from_process_state(4, 5, 6);
        state.game_init(&mut controls, &mut backend).unwrap();
        assert!(backend.calls.is_empty());
        assert_eq!(state.effect_flag_bytes(), [0, 0]);
        assert!(state.game_init_complete());
    }

    #[derive(Debug, Clone, PartialEq)]
    enum BackendEvent {
        CreateEffect(i32, Option<ForceFeedbackEffectHandle>),
        Release(ForceFeedbackEffectHandle),
        Play(ForceFeedbackEffectHandle, u32, bool, bool),
        Stop(ForceFeedbackEffectHandle, bool),
        SetEffect(ForceFeedbackEffectHandle, i32, f32, u32, f32),
        UpdateEffect(ForceFeedbackEffectHandle),
        SetDirection(ForceFeedbackEffectHandle, f32, bool),
        SetGain(ForceFeedbackEffectHandle, f32, bool),
        SetDuration(ForceFeedbackEffectHandle, u32, bool),
        SetConstant(ForceFeedbackEffectHandle, f32, bool),
        SetRamp(ForceFeedbackEffectHandle, f32, f32, bool),
        SetPeriodic(ForceFeedbackEffectHandle, f32, f32, f32, u32, bool),
        SetCondition(
            ForceFeedbackEffectHandle,
            Option<ForceFeedbackCondition>,
            Option<ForceFeedbackCondition>,
            bool,
        ),
    }

    struct MockFfBackend {
        next_handle: u64,
        max_playing: usize,
        fail_create_for_joy: std::collections::HashSet<i32>,
        joysticks: std::collections::HashMap<i32, JoystickDeviceInfo>,
        statuses: std::collections::HashMap<ForceFeedbackEffectHandle, u32>,
        released: Vec<ForceFeedbackEffectHandle>,
        events: Vec<BackendEvent>,
    }

    impl MockFfBackend {
        fn new(max_playing: usize) -> Self {
            let mut joysticks = std::collections::HashMap::new();
            joysticks.insert(
                0,
                JoystickDeviceInfo {
                    force_feedback: true,
                    device_type: JOY_TYPE_GAMEPAD,
                },
            );
            joysticks.insert(
                1,
                JoystickDeviceInfo {
                    force_feedback: true,
                    device_type: JOY_TYPE_WHEEL,
                },
            );
            Self {
                next_handle: 1,
                max_playing,
                fail_create_for_joy: std::collections::HashSet::new(),
                joysticks,
                statuses: std::collections::HashMap::new(),
                released: Vec::new(),
                events: Vec::new(),
            }
        }

        fn playing_count(&self) -> usize {
            self.statuses
                .values()
                .filter(|&&status| status == FF_STATUS_PLAYING)
                .count()
        }

        fn set_status(&mut self, handle: ForceFeedbackEffectHandle, status: u32) {
            self.statuses.insert(handle, status);
        }
    }

    impl ForceFeedbackBackend for MockFfBackend {
        fn joystick_info(&mut self, joystick_index: i32) -> Option<JoystickDeviceInfo> {
            self.joysticks.get(&joystick_index).copied()
        }

        fn create_effect(&mut self, joystick_index: i32) -> Option<ForceFeedbackEffectHandle> {
            if self.fail_create_for_joy.contains(&joystick_index)
                || !self.joysticks.contains_key(&joystick_index)
            {
                self.events
                    .push(BackendEvent::CreateEffect(joystick_index, None));
                return None;
            }
            let handle = ForceFeedbackEffectHandle(self.next_handle);
            self.next_handle += 1;
            self.statuses.insert(handle, 0);
            self.events
                .push(BackendEvent::CreateEffect(joystick_index, Some(handle)));
            Some(handle)
        }

        fn release_effect(&mut self, handle: ForceFeedbackEffectHandle) {
            self.statuses.remove(&handle);
            self.released.push(handle);
            self.events.push(BackendEvent::Release(handle));
        }

        fn play_effect(
            &mut self,
            handle: ForceFeedbackEffectHandle,
            iterations: u32,
            solo: bool,
        ) -> bool {
            let ok = self.playing_count() < self.max_playing;
            if ok {
                self.statuses.insert(handle, FF_STATUS_PLAYING);
            }
            self.events
                .push(BackendEvent::Play(handle, iterations, solo, ok));
            ok
        }

        fn stop_effect(&mut self, handle: ForceFeedbackEffectHandle, unload: bool) {
            if let Some(status) = self.statuses.get_mut(&handle) {
                *status = 0;
            }
            self.events.push(BackendEvent::Stop(handle, unload));
        }

        fn effect_status(&mut self, handle: ForceFeedbackEffectHandle) -> u32 {
            self.statuses.get(&handle).copied().unwrap_or(0)
        }

        fn set_effect(
            &mut self,
            handle: ForceFeedbackEffectHandle,
            effect_type: i32,
            direction: f32,
            duration: u32,
            gain: f32,
        ) {
            self.events.push(BackendEvent::SetEffect(
                handle,
                effect_type,
                direction,
                duration,
                gain,
            ));
        }

        fn update_effect(&mut self, handle: ForceFeedbackEffectHandle) {
            self.events.push(BackendEvent::UpdateEffect(handle));
        }

        fn set_direction(
            &mut self,
            handle: ForceFeedbackEffectHandle,
            direction: f32,
            update: bool,
        ) {
            self.events
                .push(BackendEvent::SetDirection(handle, direction, update));
        }

        fn set_gain(&mut self, handle: ForceFeedbackEffectHandle, gain: f32, update: bool) {
            self.events
                .push(BackendEvent::SetGain(handle, gain, update));
        }

        fn set_duration(&mut self, handle: ForceFeedbackEffectHandle, duration: u32, update: bool) {
            self.events
                .push(BackendEvent::SetDuration(handle, duration, update));
        }

        fn set_constant_force(
            &mut self,
            handle: ForceFeedbackEffectHandle,
            magnitude: f32,
            update: bool,
        ) {
            self.events
                .push(BackendEvent::SetConstant(handle, magnitude, update));
        }

        fn set_ramp_force(
            &mut self,
            handle: ForceFeedbackEffectHandle,
            start: f32,
            end: f32,
            update: bool,
        ) {
            self.events
                .push(BackendEvent::SetRamp(handle, start, end, update));
        }

        fn set_periodic_force(
            &mut self,
            handle: ForceFeedbackEffectHandle,
            magnitude: f32,
            offset: f32,
            invert: f32,
            period: u32,
            update: bool,
        ) {
            self.events.push(BackendEvent::SetPeriodic(
                handle, magnitude, offset, invert, period, update,
            ));
        }

        fn set_condition(
            &mut self,
            handle: ForceFeedbackEffectHandle,
            condition_0: Option<&ForceFeedbackCondition>,
            condition_1: Option<&ForceFeedbackCondition>,
            update: bool,
        ) {
            self.events.push(BackendEvent::SetCondition(
                handle,
                condition_0.copied(),
                condition_1.copied(),
                update,
            ));
        }
    }

    fn setup_ff_controls(human_joy: Option<i32>, car_joy: Option<i32>) -> GameControls {
        let (mut controls, _) = setup(Some(0x26), vec![]);
        if let Some(index) = human_joy {
            controls.replace_binding_slot(CTRL_FORWARD_SECONDARY, joy(index));
        }
        if let Some(index) = car_joy {
            controls.replace_binding_slot(CTRL_STEER_LEFT_SECONDARY, joy(index));
        }
        controls
    }

    #[test]
    fn rva_44430_envelope_ctor_zeroes_all_fields() {
        let env = ForceFeedbackEnvelope::new();
        assert_eq!(env.attack_level, 0.0);
        assert_eq!(env.attack_time, 0);
        assert_eq!(env.fade_level, 0.0);
        assert_eq!(env.fade_time, 0);
        assert_eq!(env, ForceFeedbackEnvelope::default());
    }

    #[test]
    fn rva_44440_effect_ctor_initializes_fields_and_sanitizes_non_finite() {
        let effect = ForceFeedbackEffect::new(FF_CONSTANT_FORCE, 1.5, 2500, 0.75, 10, true);
        assert_eq!(effect.envelope, ForceFeedbackEnvelope::new());
        assert_eq!(effect.effect_type, FF_CONSTANT_FORCE);
        assert_eq!(effect.direction, 1.5);
        assert_eq!(effect.duration, 2500);
        assert_eq!(effect.gain, 0.75);
        assert_eq!(effect.priority, 10);
        assert!(effect.human);
        assert!(!effect.waiting);
        assert_eq!(effect.joy, None);
        assert_eq!(effect.effect, None);

        let sanitized = ForceFeedbackEffect::new(FF_SINE, f32::NAN, 0, f32::INFINITY, 3, false);
        assert_eq!(sanitized.direction, 0.0);
        assert_eq!(sanitized.gain, 0.0);
    }

    #[test]
    fn rva_44490_444d0_44500_effect_update_is_playing_and_set_type() {
        let mut backend = MockFfBackend::new(4);
        let mut effect = ForceFeedbackEffect::new(FF_CONSTANT_FORCE, 0.5, 1000, 0.8, 5, true);

        // Without handle, all three methods are safe no-ops / false.
        effect.update(&mut backend);
        effect.set_type(&mut backend);
        assert!(!effect.is_playing(&mut backend));
        assert!(backend.events.is_empty());

        let handle = backend.create_effect(0).unwrap();
        effect.effect = Some(handle);
        backend.events.clear();

        effect.update(&mut backend);
        assert_eq!(
            backend.events,
            vec![
                BackendEvent::SetDirection(handle, 0.5, true),
                BackendEvent::SetGain(handle, 0.8, true),
                BackendEvent::SetDuration(handle, 1000, true),
            ]
        );

        backend.events.clear();
        effect.set_type(&mut backend);
        assert_eq!(
            backend.events,
            vec![BackendEvent::SetEffect(
                handle,
                FF_CONSTANT_FORCE,
                0.5,
                1000,
                0.8
            )]
        );

        assert!(!effect.is_playing(&mut backend));
        backend.set_status(handle, FF_STATUS_PLAYING);
        assert!(effect.is_playing(&mut backend));
        backend.set_status(handle, FF_STATUS_EMULATED);
        assert!(!effect.is_playing(&mut backend));
        backend.set_status(handle, FF_STATUS_PLAYING | FF_STATUS_EMULATED);
        assert!(!effect.is_playing(&mut backend));
    }

    #[test]
    fn rva_44570_periodic_effect_ctor_validates_type() {
        for valid in [
            FF_SQUARE,
            FF_SINE,
            FF_TRIANGLE,
            FF_SAWTOOTH_UP,
            FF_SAWTOOTH_DOWN,
        ] {
            let eff = ForceFeedbackEffect::new_periodic(valid, 0.25, 500, 0.5, 4, true);
            assert_eq!(eff.effect_type, valid);
            assert_eq!(
                eff.payload,
                ForceFeedbackPayload::Periodic {
                    magnitude: 0.0,
                    offset: 0.0,
                    invert: 0.0,
                    period: 0,
                }
            );
        }

        for invalid in [FF_CONSTANT_FORCE, FF_RAMP_FORCE, FF_SPRING, FF_NONE, -1] {
            let eff = ForceFeedbackEffect::new_periodic(invalid, 0.25, 500, 0.5, 4, false);
            assert_eq!(eff.effect_type, FF_NONE);
        }
    }

    #[test]
    fn rva_44630_44670_446a0_44740_lifecycle_and_handle_release() {
        let mut manager = ForceFeedbackManager::new();
        assert_eq!(
            manager.wait_timer(),
            ForceFeedbackTimer {
                time: 0,
                period: 1000
            }
        );
        assert_eq!(manager.next_id(), 0);
        assert!(manager.effects().is_empty());
        assert!(manager.started_effects().is_empty());

        let controls = setup_ff_controls(Some(0), Some(1));
        let mut backend = MockFfBackend::new(4);

        let id0 = manager
            .create_effect(
                FF_CONSTANT_FORCE,
                0.0,
                0,
                1.0,
                5,
                true,
                &controls,
                &mut backend,
            )
            .unwrap();
        let id1 = manager
            .create_effect(FF_SINE, 0.5, 0, 0.8, 6, false, &controls, &mut backend)
            .unwrap();
        let h0 = manager.get_effect(id0).unwrap().ff_effect().unwrap();
        let h1 = manager.get_effect(id1).unwrap().ff_effect().unwrap();
        assert!(manager.start(id1, &mut backend));

        backend.events.clear();
        manager.game_done(&mut backend);
        assert!(manager.effects().is_empty());
        assert!(manager.started_effects().is_empty());
        assert_eq!(
            backend.events,
            vec![
                BackendEvent::Release(h0),
                BackendEvent::Stop(h1, true),
                BackendEvent::Release(h1),
            ]
        );

        // Reset also releases lingering handles and zeroes next_id.
        let id2 = manager
            .create_effect(FF_SPRING, 0.0, 0, 1.0, 3, false, &controls, &mut backend)
            .unwrap();
        assert_eq!(id2, 2);
        let h2 = manager.get_effect(id2).unwrap().ff_effect().unwrap();
        assert!(manager.start(id2, &mut backend));
        backend.events.clear();
        manager.reset(&mut backend);
        assert_eq!(manager.next_id(), 0);
        assert!(manager.effects().is_empty());
        assert!(manager.started_effects().is_empty());
        assert_eq!(
            backend.events,
            vec![BackendEvent::Stop(h2, true), BackendEvent::Release(h2)]
        );

        // Destroy stops and releases any remaining handles.
        let id3 = manager
            .create_effect(
                FF_RAMP_FORCE,
                0.0,
                100,
                1.0,
                2,
                true,
                &controls,
                &mut backend,
            )
            .unwrap();
        assert_eq!(id3, 0);
        let h3 = manager.get_effect(id3).unwrap().ff_effect().unwrap();
        backend.events.clear();
        manager.destroy(&mut backend);
        assert!(manager.effects().is_empty());
        assert!(manager.started_effects().is_empty());
        assert_eq!(backend.events, vec![BackendEvent::Release(h3)]);
    }

    #[test]
    fn rva_44810_44a70_create_and_get_effect_guards_and_routing() {
        let mut manager = ForceFeedbackManager::new();
        let controls = setup_ff_controls(Some(0), Some(1));
        let mut backend = MockFfBackend::new(4);

        // Unknown type returns None without incrementing next_id.
        assert_eq!(
            manager.create_effect(FF_FILE, 0.0, 0, 1.0, 1, true, &controls, &mut backend),
            None
        );
        assert_eq!(
            manager.create_effect(FF_NONE, 0.0, 0, 1.0, 1, false, &controls, &mut backend),
            None
        );
        assert_eq!(manager.next_id(), 0);

        let id_human = manager
            .create_effect(
                FF_CONSTANT_FORCE,
                f32::NAN,
                1000,
                f32::NEG_INFINITY,
                4,
                true,
                &controls,
                &mut backend,
            )
            .unwrap();
        let id_car = manager
            .create_effect(FF_DAMPER, 0.75, 0, 0.6, 8, false, &controls, &mut backend)
            .unwrap();
        assert_eq!(id_human, 0);
        assert_eq!(id_car, 1);

        let e_human = manager.get_effect(id_human).unwrap();
        assert_eq!(e_human.joy, Some(0));
        assert_eq!(e_human.direction, 0.0);
        assert_eq!(e_human.gain, 0.0);
        assert!(e_human.ff_effect().is_some());

        let e_car = manager.get_effect(id_car).unwrap();
        assert_eq!(e_car.joy, Some(1));
        assert_eq!(e_car.direction, 0.75);
        assert_eq!(e_car.gain, 0.6);

        // Verify SetType followed by UpdateEffect was invoked on creation.
        let h_car = e_car.ff_effect().unwrap();
        assert_eq!(
            backend.events[backend.events.len() - 2..],
            [
                BackendEvent::SetEffect(h_car, FF_DAMPER, 0.75, 0, 0.6),
                BackendEvent::UpdateEffect(h_car),
            ]
        );

        // Out-of-bounds / negative joystick index does not panic or call UpdateEffect.
        let bad_controls = setup_ff_controls(Some(-1), None);
        backend.events.clear();
        let id_no_joy = manager
            .create_effect(
                FF_TRIANGLE,
                0.2,
                500,
                0.5,
                2,
                true,
                &bad_controls,
                &mut backend,
            )
            .unwrap();
        let e_no_joy = manager.get_effect(id_no_joy).unwrap();
        assert_eq!(e_no_joy.joy, None);
        assert_eq!(e_no_joy.effect, None);
        assert!(backend.events.is_empty());

        // Missing ID returns None; started effects are still found by GetEffect.
        assert!(manager.get_effect(999).is_none());
        assert!(manager.start(id_car, &mut backend));
        assert_eq!(manager.get_effect(id_car).unwrap().id, id_car);
    }

    #[test]
    fn rva_44ae0_44b20_44b60_44bc0_force_setters_and_nan_guards() {
        let mut manager = ForceFeedbackManager::new();
        let controls = setup_ff_controls(Some(0), Some(1));
        let mut backend = MockFfBackend::new(8);

        let id_const = manager
            .create_effect(
                FF_CONSTANT_FORCE,
                0.0,
                0,
                1.0,
                5,
                true,
                &controls,
                &mut backend,
            )
            .unwrap();
        let id_ramp = manager
            .create_effect(
                FF_RAMP_FORCE,
                0.0,
                500,
                1.0,
                5,
                true,
                &controls,
                &mut backend,
            )
            .unwrap();
        let id_per = manager
            .create_effect(FF_SINE, 0.0, 0, 1.0, 5, true, &controls, &mut backend)
            .unwrap();
        let id_cond = manager
            .create_effect(FF_SPRING, 0.0, 0, 1.0, 5, false, &controls, &mut backend)
            .unwrap();

        let h_const = manager.get_effect(id_const).unwrap().ff_effect().unwrap();
        let h_ramp = manager.get_effect(id_ramp).unwrap().ff_effect().unwrap();
        let h_per = manager.get_effect(id_per).unwrap().ff_effect().unwrap();
        let h_cond = manager.get_effect(id_cond).unwrap().ff_effect().unwrap();

        backend.events.clear();
        // While stopped: payload updates, backend is NOT called.
        manager.set_constant_force(id_const, 0.4, &mut backend);
        manager.set_ramp_force(id_ramp, -0.5, 0.5, &mut backend);
        manager.set_periodic_force(id_per, 0.7, 0.1, 0.2, 2000, &mut backend);
        let c0 = ForceFeedbackCondition {
            offset: 0.1,
            pos_coeff: 0.8,
            neg_coeff: 0.7,
            pos_sat: 0.9,
            neg_sat: 0.9,
            dead_band: 0.05,
        };
        let c1 = ForceFeedbackCondition {
            offset: -0.1,
            pos_coeff: 0.5,
            neg_coeff: 0.4,
            pos_sat: 0.6,
            neg_sat: 0.6,
            dead_band: 0.02,
        };
        manager.set_condition(id_cond, c0, c1, &mut backend);
        assert!(backend.events.is_empty());

        // Mismatched type is ignored.
        manager.set_constant_force(id_ramp, 0.9, &mut backend);
        manager.set_ramp_force(id_const, 0.1, 0.2, &mut backend);

        // Start all four and verify live updates trigger backend setters.
        assert!(manager.start(id_const, &mut backend));
        assert!(manager.start(id_ramp, &mut backend));
        assert!(manager.start(id_per, &mut backend));
        assert!(manager.start(id_cond, &mut backend));
        backend.events.clear();

        manager.set_constant_force(id_const, 0.85, &mut backend);
        manager.set_ramp_force(id_ramp, -0.2, 0.9, &mut backend);
        manager.set_periodic_force(id_per, 0.6, -0.1, 0.5, 4000, &mut backend);
        manager.set_condition(id_cond, c1, c0, &mut backend);
        assert_eq!(
            backend.events,
            vec![
                BackendEvent::SetConstant(h_const, 0.85, true),
                BackendEvent::SetRamp(h_ramp, -0.2, 0.9, true),
                BackendEvent::SetPeriodic(h_per, 0.6, -0.1, 0.5, 4000, true),
                BackendEvent::SetCondition(h_cond, Some(c1), Some(c0), true),
            ]
        );

        // NaN/Inf inputs are rejected without mutating state or calling backend.
        backend.events.clear();
        manager.set_constant_force(id_const, f32::NAN, &mut backend);
        manager.set_ramp_force(id_ramp, f32::INFINITY, 0.1, &mut backend);
        manager.set_periodic_force(id_per, 0.5, f32::NAN, 0.0, 1000, &mut backend);
        let bad_cond = ForceFeedbackCondition {
            offset: f32::NAN,
            ..c0
        };
        manager.set_condition(id_cond, bad_cond, c1, &mut backend);
        assert!(backend.events.is_empty());
        assert_eq!(
            manager.get_effect(id_const).unwrap().payload,
            ForceFeedbackPayload::Constant { magnitude: 0.85 }
        );
    }

    #[test]
    fn rva_44c40_44c70_44ca0_44ce0_gain_direction_duration_and_is_wheel() {
        let mut manager = ForceFeedbackManager::new();
        let controls = setup_ff_controls(Some(0), Some(1));
        let mut backend = MockFfBackend::new(4);

        let id_pad = manager
            .create_effect(
                FF_CONSTANT_FORCE,
                0.0,
                1000,
                0.5,
                5,
                true,
                &controls,
                &mut backend,
            )
            .unwrap();
        let id_wheel = manager
            .create_effect(FF_SPRING, 0.0, 0, 0.5, 5, false, &controls, &mut backend)
            .unwrap();
        let h_pad = manager.get_effect(id_pad).unwrap().ff_effect().unwrap();

        assert!(!manager.is_wheel(id_pad, &mut backend));
        assert!(manager.is_wheel(id_wheel, &mut backend));
        assert!(!manager.is_wheel(404, &mut backend));

        backend.events.clear();
        manager.set_gain(id_pad, 0.9, &mut backend);
        manager.set_direction(id_pad, 1.25, &mut backend);
        manager.set_duration(id_pad, 2500, &mut backend);
        assert_eq!(
            backend.events,
            vec![
                BackendEvent::SetGain(h_pad, 0.9, true),
                BackendEvent::SetDirection(h_pad, 1.25, true),
                BackendEvent::SetDuration(h_pad, 2500, true),
            ]
        );
        let e_pad = manager.get_effect(id_pad).unwrap();
        assert_eq!(e_pad.gain, 0.9);
        assert_eq!(e_pad.direction, 1.25);
        assert_eq!(e_pad.duration, 2500);

        // Non-finite gain and direction are ignored.
        backend.events.clear();
        manager.set_gain(id_pad, f32::NAN, &mut backend);
        manager.set_gain(id_pad, f32::INFINITY, &mut backend);
        manager.set_direction(id_pad, f32::NEG_INFINITY, &mut backend);
        assert!(backend.events.is_empty());
        assert_eq!(manager.get_effect(id_pad).unwrap().gain, 0.9);
        assert_eq!(manager.get_effect(id_pad).unwrap().direction, 1.25);
    }

    #[test]
    fn rva_44d20_44fb0_45080_450e0_451a0_451e0_45200_priority_queue_and_tick() {
        let mut manager = ForceFeedbackManager::new();
        let controls = setup_ff_controls(Some(0), Some(1));
        // Only 1 hardware playback slot available at a time.
        let mut backend = MockFfBackend::new(1);

        let id_low = manager
            .create_effect(
                FF_CONSTANT_FORCE,
                0.0,
                0,
                1.0,
                2,
                true,
                &controls,
                &mut backend,
            )
            .unwrap();
        let id_mid = manager
            .create_effect(
                FF_CONSTANT_FORCE,
                0.0,
                0,
                1.0,
                5,
                true,
                &controls,
                &mut backend,
            )
            .unwrap();
        let id_high = manager
            .create_effect(
                FF_CONSTANT_FORCE,
                0.0,
                0,
                1.0,
                10,
                true,
                &controls,
                &mut backend,
            )
            .unwrap();
        let id_timed_low = manager
            .create_effect(
                FF_CONSTANT_FORCE,
                0.0,
                500,
                1.0,
                8,
                true,
                &controls,
                &mut backend,
            )
            .unwrap();
        let id_timed_high = manager
            .create_effect(
                FF_CONSTANT_FORCE,
                0.0,
                500,
                1.0,
                20,
                true,
                &controls,
                &mut backend,
            )
            .unwrap();

        assert!(manager.get_lowest(&mut backend).is_none());
        assert!(manager.get_waiting().is_none());

        // Start mid (priority 5).
        assert!(manager.start(id_mid, &mut backend));
        assert_eq!(manager.get_lowest(&mut backend).unwrap().id, id_mid);

        // Low (priority 2) cannot preempt playing mid (priority 5) -> waits.
        assert!(!manager.start(id_low, &mut backend));
        assert!(manager.get_effect(id_low).unwrap().waiting);
        assert_eq!(manager.get_waiting().unwrap().id, id_low);

        // High (priority 10) preempts playing mid (priority 5).
        assert!(manager.start(id_high, &mut backend));
        assert_eq!(manager.started_effects().len(), 1);
        assert_eq!(manager.started_effects()[0].id, id_high);
        // Mid moved back to effects (not waiting since it was preempted by Stop).
        assert!(!manager.get_effect(id_mid).unwrap().waiting);

        // Mid tries to start while high is playing -> waits, and outranks low in GetWaiting.
        assert!(!manager.start(id_mid, &mut backend));
        assert!(manager.get_effect(id_mid).unwrap().waiting);
        assert_eq!(manager.get_waiting().unwrap().id, id_mid);

        // Timed effect with priority 8 fails to start (8 < 10) and sets waiting = true,
        // yet GetWaiting ignores it because duration != 0 (not endless).
        assert!(!manager.start(id_timed_low, &mut backend));
        assert!(manager.get_effect(id_timed_low).unwrap().waiting);
        assert_eq!(manager.get_waiting().unwrap().id, id_mid);

        // Timed effect with priority 20 preempts high (priority 10).
        assert!(manager.start(id_timed_high, &mut backend));
        assert_eq!(manager.started_effects()[0].id, id_timed_high);

        // Mark id_timed_high as finished playing (status = 0), while still in started_effects.
        let h_timed = manager
            .get_effect(id_timed_high)
            .unwrap()
            .ff_effect()
            .unwrap();
        backend.set_status(h_timed, 0);

        // First Tick advances wait_timer from 0 to 1000 (<= 1000 -> false): no StartWaiting yet.
        manager.tick(16, &mut backend);
        assert_eq!(manager.started_effects()[0].id, id_timed_high);

        // Second Tick advances wait_timer from 1000 to 2000 (> 1000 -> true, resets to 1000):
        // StartWaiting picks highest waiting endless effect (id_mid, prio 5),
        // which stops non-playing id_timed_high (even though prio 20 > 5) and starts id_mid!
        manager.tick(16, &mut backend);
        assert_eq!(manager.started_effects().len(), 1);
        assert_eq!(manager.started_effects()[0].id, id_mid);

        // DeleteEffect stops & releases id_mid, then StartWaiting immediately starts id_low!
        let h_mid = manager.get_effect(id_mid).unwrap().ff_effect().unwrap();
        manager.delete_effect(id_mid, &mut backend);
        assert!(manager.get_effect(id_mid).is_none());
        assert!(backend.released.contains(&h_mid));
        assert_eq!(manager.started_effects().len(), 1);
        assert_eq!(manager.started_effects()[0].id, id_low);

        // Stop moves id_low back to effects.
        manager.stop(id_low, &mut backend);
        assert!(manager.started_effects().is_empty());
        assert!(manager.effects().iter().any(|e| e.id == id_low));
    }

    #[test]
    fn rva_450e0_get_lowest_prefers_stopped_over_playing() {
        let mut manager = ForceFeedbackManager::new();
        let controls = setup_ff_controls(Some(0), Some(1));
        let mut backend = MockFfBackend::new(3);

        let id_a = manager
            .create_effect(
                FF_CONSTANT_FORCE,
                0.0,
                0,
                1.0,
                10,
                true,
                &controls,
                &mut backend,
            )
            .unwrap();
        let id_b = manager
            .create_effect(
                FF_CONSTANT_FORCE,
                0.0,
                0,
                1.0,
                3,
                true,
                &controls,
                &mut backend,
            )
            .unwrap();
        let id_c = manager
            .create_effect(
                FF_CONSTANT_FORCE,
                0.0,
                0,
                1.0,
                50,
                true,
                &controls,
                &mut backend,
            )
            .unwrap();

        assert!(manager.start(id_a, &mut backend));
        assert!(manager.start(id_b, &mut backend));
        assert!(manager.start(id_c, &mut backend));

        // All playing: lowest priority is id_b (3).
        assert_eq!(manager.get_lowest(&mut backend).unwrap().id, id_b);

        // Mark id_c (priority 50) as stopped: non-playing beats playing regardless of priority.
        let h_c = manager.get_effect(id_c).unwrap().ff_effect().unwrap();
        backend.set_status(h_c, 0);
        assert_eq!(manager.get_lowest(&mut backend).unwrap().id, id_c);

        // Mark id_a (priority 10) also stopped: among stopped effects, lower priority (10 < 50) wins.
        let h_a = manager.get_effect(id_a).unwrap().ff_effect().unwrap();
        backend.set_status(h_a, 0);
        assert_eq!(manager.get_lowest(&mut backend).unwrap().id, id_a);
    }

    #[test]
    fn rva_185b20_has_effects_reads_human_or_car_flag() {
        let mut manager = ForceFeedbackManager::new();
        assert!(!manager.has_effects(true));
        assert!(!manager.has_effects(false));

        let state = ForceFeedbackState::from_process_state(1, 0, 0);
        manager.sync_from_init_state(&state);
        assert!(manager.has_effects(true));
        assert!(!manager.has_effects(false));

        manager.set_effect_flags(false, true);
        assert!(!manager.has_effects(true));
        assert!(manager.has_effects(false));
    }
}
