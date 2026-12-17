//! Mission weather quality scaling (`OsefujPocasi`) and script weather buffer
//! handling (`InitStep::MarkInitialized`).
//!
//! Reference: mafia-re `c894500`, `game/mission/game.cpp:265-267, 988-989,
//! 1435-1436, 1889-1901, 6932-6967`, `game/mission/game.h:661-667`.
//! Pinned `Game.exe` SHA-256
//! `08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`
//! (base `0x400000`):
//! - `C_game::OsefujPocasi`: VA `0x5b9540` (RVA `0x1b9540`)
#![forbid(unsafe_code)]

use crate::mission_options::{OPTION_HIGH, OPTION_LOW, OPTION_MEDIUM};
use crate::scene_weather::{
    get_weather_system_param, set_weather_system_param, weather_system_reset, WeatherParamEffect,
    WeatherResetUnavailable, WsParam, SCENE_WORDS,
};

/// Divisor applied to `weather_count` when `game_effects == OPTION_LOW` (`game.cpp:6956`).
pub const WEATHER_LOW_DIVISOR: i32 = 20;
/// Divisor applied to `weather_count` when `game_effects == OPTION_MEDIUM` (`game.cpp:6960`).
pub const WEATHER_MEDIUM_DIVISOR: i32 = 8;
/// Divisor applied to `weather_count` when `game_effects == OPTION_HIGH` (`game.cpp:6964`).
pub const WEATHER_HIGH_DIVISOR: i32 = 1;

/// Pure particle-count scaling rule of `C_game::OsefujPocasi` (`0x5b9540`,
/// `game.cpp:6952-6966`):
/// - `OPTION_LOW` (0): `weather_count / 20`
/// - `OPTION_MEDIUM` (1): `weather_count / 8`
/// - `OPTION_HIGH` (2): `weather_count / 1`
/// - Any other option value: `None` (native `switch` has no default arm).
pub const fn scaled_weather_count(weather_count: i32, game_effects: i32) -> Option<i32> {
    match game_effects {
        OPTION_LOW => Some(weather_count / WEATHER_LOW_DIVISOR),
        OPTION_MEDIUM => Some(weather_count / WEATHER_MEDIUM_DIVISOR),
        OPTION_HIGH => Some(weather_count / WEATHER_HIGH_DIVISOR),
        _ => None,
    }
}

/// Scene weather parameter read/write/reset backend for [`WeatherApplyState`].
pub trait WeatherSceneBackend {
    fn get_weather_param(&self, param: WsParam) -> u32;
    fn set_weather_param(&mut self, param: WsParam, value: u32);
    fn reset_weather_system(&mut self) -> Result<(), WeatherResetUnavailable>;
}

/// Direct adapter over the canonical LS3DF scene word buffer
/// (`crate::scene_weather`).
pub struct SceneWeatherWordBackend<'a> {
    pub scene: &'a mut [u32; SCENE_WORDS],
    pub shared_max: &'a mut u32,
    pub effects: Vec<WeatherParamEffect>,
}

impl<'a> SceneWeatherWordBackend<'a> {
    pub fn new(scene: &'a mut [u32; SCENE_WORDS], shared_max: &'a mut u32) -> Self {
        Self {
            scene,
            shared_max,
            effects: Vec::new(),
        }
    }
}

impl WeatherSceneBackend for SceneWeatherWordBackend<'_> {
    fn get_weather_param(&self, param: WsParam) -> u32 {
        get_weather_system_param(self.scene, param as u32)
    }

    fn set_weather_param(&mut self, param: WsParam, value: u32) {
        let effect = set_weather_system_param(self.scene, param as u32, value, self.shared_max);
        if effect != WeatherParamEffect::None {
            self.effects.push(effect);
        }
    }

    fn reset_weather_system(&mut self) -> Result<(), WeatherResetUnavailable> {
        weather_system_reset(self.scene)
    }
}

/// Owned `C_game` weather state (`game.h:663-667`, plus host `force_rain`
/// override).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WeatherApplyState {
    /// `C_game::initialized` (`+0x40`): `OsefujPocasi` is a no-op while false.
    pub initialized: bool,
    /// `C_game::weather_on` (`+0x3630`): mission's base `WS_PARAM_ON` flag.
    pub weather_on: bool,
    /// `C_game::weather_count` (`+0x3634`): mission's base `WS_PARAM_COUNT`
    /// (signed `int`, matching `OsefujPocasi`'s signed division).
    pub weather_count: i32,
    /// `C_game::weather_buffer` (`+0x3638`): `WEATHER_PREPAREBUFFER` pending
    /// particle count (`> 0` arms weather on next tick and clears to `0`; `0`
    /// turns weather off on next tick and sets `-1`; `-1` is idle).
    pub weather_buffer: i32,
    /// Optional override forcing rain on during `osefuj_pocasi` even when the
    /// mission's stored `weather_on` flag is `false`. Defaults to `false` for
    /// exact native behavior.
    pub force_rain: bool,
}

impl Default for WeatherApplyState {
    fn default() -> Self {
        Self::new()
    }
}

impl WeatherApplyState {
    pub const fn new() -> Self {
        Self {
            initialized: false,
            weather_on: false,
            weather_count: 0,
            weather_buffer: -1,
            force_rain: false,
        }
    }

    /// Captures the mission's initial scene weather parameters as `C_game::Init`
    /// does at `game.cpp:265-267`.
    pub fn capture_initial_weather<B: WeatherSceneBackend>(&mut self, scene: &B) {
        self.weather_on = scene.get_weather_param(WsParam::On) != 0;
        self.weather_count = scene.get_weather_param(WsParam::Count) as i32;
        self.weather_buffer = -1;
    }

    /// `InitStep::MarkInitialized` weather tail (`game.cpp:988-989`): marks
    /// `initialized = true` and runs `osefuj_pocasi(false, u32::MAX, ...)`.
    pub fn mark_initialized_and_apply<B: WeatherSceneBackend>(
        &mut self,
        game_effects: i32,
        scene: &mut B,
    ) -> bool {
        self.initialized = true;
        self.osefuj_pocasi(false, u32::MAX, game_effects, scene)
    }

    /// `C_game::OsefujPocasi(bool read, uint param)` (VA `0x5b9540`,
    /// `game.cpp:6932-6967`).
    ///
    /// - Returns `false` without touching `scene` when `!initialized`.
    /// - When `read` is `true`, refreshes `weather_on` (`WS_PARAM_ON = 0`) or
    ///   `weather_count` (`WS_PARAM_COUNT = 10`) from `scene`, then recursively
    ///   applies with `read = false, param = u32::MAX`.
    /// - When neither `weather_on` nor `force_rain` is set, returns `false`.
    /// - Otherwise applies `WS_PARAM_ON = 1` and `WS_PARAM_COUNT = scaled`
    ///   according to `game_effects` (`OPTION_LOW` `/20`, `OPTION_MEDIUM` `/8`,
    ///   `OPTION_HIGH` `/1`).
    pub fn osefuj_pocasi<B: WeatherSceneBackend>(
        &mut self,
        read: bool,
        param: u32,
        game_effects: i32,
        scene: &mut B,
    ) -> bool {
        if !self.initialized {
            return false;
        }
        if read {
            if param == WsParam::On as u32 {
                self.weather_on = scene.get_weather_param(WsParam::On) != 0;
            } else if param == WsParam::Count as u32 {
                self.weather_count = scene.get_weather_param(WsParam::Count) as i32;
            }
            return self.osefuj_pocasi(false, u32::MAX, game_effects, scene);
        }
        if !self.weather_on && !self.force_rain {
            return false;
        }
        if let Some(scaled) = scaled_weather_count(self.weather_count, game_effects) {
            scene.set_weather_param(WsParam::On, 1);
            scene.set_weather_param(WsParam::Count, scaled as u32);
            true
        } else {
            false
        }
    }

    /// `C_game::SetWeatherBuffer` (`CMD_WEATHER_PREPAREBUFFER`, `game.h:667`,
    /// `C_program.cpp:7442-7444`).
    pub fn set_weather_buffer(&mut self, count: i32) {
        self.weather_buffer = count;
    }

    /// `C_game::Tick` weather-buffer preamble (`game.cpp:1890-1901`).
    ///
    /// - `weather_buffer > 0`: calls `WeatherSystemReset()`, sets
    ///   `WS_PARAM_ON = 1` and `WS_PARAM_COUNT = weather_buffer`, then sets
    ///   `weather_buffer = 0`.
    /// - `weather_buffer == 0`: sets `WS_PARAM_ON = 0`, then sets
    ///   `weather_buffer = -1`.
    /// - `weather_buffer < 0`: no-op.
    pub fn tick_weather_buffer<B: WeatherSceneBackend>(
        &mut self,
        scene: &mut B,
    ) -> Result<bool, WeatherResetUnavailable> {
        if self.weather_buffer > 0 {
            scene.reset_weather_system()?;
            scene.set_weather_param(WsParam::On, 1);
            scene.set_weather_param(WsParam::Count, self.weather_buffer as u32);
            self.weather_buffer = 0;
            Ok(true)
        } else if self.weather_buffer == 0 {
            scene.set_weather_param(WsParam::On, 0);
            self.weather_buffer = -1;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// `C_game::Done` weather restore (`game.cpp:1435-1436`): writes the
    /// mission's original `weather_on` and `weather_count` back to the scene
    /// and clears `initialized`.
    pub fn restore_on_done<B: WeatherSceneBackend>(&mut self, scene: &mut B) {
        scene.set_weather_param(WsParam::On, u32::from(self.weather_on));
        scene.set_weather_param(WsParam::Count, self.weather_count as u32);
        self.initialized = false;
    }
}

/// Standalone function wrapper matching `C_game::OsefujPocasi` (`0x5b9540`).
pub fn osefuj_pocasi<B: WeatherSceneBackend>(
    state: &mut WeatherApplyState,
    read: bool,
    param: u32,
    game_effects: i32,
    scene: &mut B,
) -> bool {
    state.osefuj_pocasi(read, param, game_effects, scene)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaled_weather_count_matches_native_divisors() {
        assert_eq!(scaled_weather_count(1000, OPTION_LOW), Some(50));
        assert_eq!(scaled_weather_count(1000, OPTION_MEDIUM), Some(125));
        assert_eq!(scaled_weather_count(1000, OPTION_HIGH), Some(1000));
        // Signed integer division truncates toward zero.
        assert_eq!(scaled_weather_count(19, OPTION_LOW), Some(0));
        assert_eq!(scaled_weather_count(25, OPTION_MEDIUM), Some(3));
        assert_eq!(scaled_weather_count(1000, 99), None);
    }

    #[test]
    fn osefuj_pocasi_is_noop_before_initialized() {
        let mut scene = [0u32; SCENE_WORDS];
        let mut shared_max = 0u32;
        set_weather_system_param(&mut scene, WsParam::On as u32, 1, &mut shared_max);
        set_weather_system_param(&mut scene, WsParam::Count as u32, 1000, &mut shared_max);

        let mut state = WeatherApplyState::new();
        {
            let backend = SceneWeatherWordBackend::new(&mut scene, &mut shared_max);
            state.capture_initial_weather(&backend);
        }
        assert!(state.weather_on);
        assert_eq!(state.weather_count, 1000);
        assert_eq!(state.weather_buffer, -1);

        let mut backend = SceneWeatherWordBackend::new(&mut scene, &mut shared_max);
        assert!(!osefuj_pocasi(
            &mut state,
            false,
            u32::MAX,
            OPTION_LOW,
            &mut backend
        ));
        assert_eq!(backend.get_weather_param(WsParam::Count), 1000);
    }

    #[test]
    fn mark_initialized_applies_low_medium_high_and_read_refresh() {
        let mut scene = [0u32; SCENE_WORDS];
        let mut shared_max = 0u32;
        set_weather_system_param(&mut scene, WsParam::On as u32, 1, &mut shared_max);
        set_weather_system_param(&mut scene, WsParam::Count as u32, 800, &mut shared_max);

        let mut state = WeatherApplyState::new();
        let mut backend = SceneWeatherWordBackend::new(&mut scene, &mut shared_max);
        state.capture_initial_weather(&backend);

        assert!(state.mark_initialized_and_apply(OPTION_LOW, &mut backend));
        assert_eq!(backend.get_weather_param(WsParam::On), 1);
        assert_eq!(backend.get_weather_param(WsParam::Count), 40);

        assert!(state.osefuj_pocasi(false, u32::MAX, OPTION_MEDIUM, &mut backend));
        assert_eq!(backend.get_weather_param(WsParam::Count), 100);

        assert!(state.osefuj_pocasi(false, u32::MAX, OPTION_HIGH, &mut backend));
        assert_eq!(backend.get_weather_param(WsParam::Count), 800);

        // Script updates WS_PARAM_COUNT and invokes OsefujPocasi(true, WS_PARAM_COUNT).
        backend.set_weather_param(WsParam::Count, 400);
        assert!(state.osefuj_pocasi(true, WsParam::Count as u32, OPTION_MEDIUM, &mut backend));
        assert_eq!(state.weather_count, 400);
        assert_eq!(backend.get_weather_param(WsParam::Count), 50);

        // Script turns weather off and invokes OsefujPocasi(true, WS_PARAM_ON).
        backend.set_weather_param(WsParam::On, 0);
        assert!(!state.osefuj_pocasi(true, WsParam::On as u32, OPTION_HIGH, &mut backend));
        assert!(!state.weather_on);
        assert_eq!(backend.get_weather_param(WsParam::On), 0);
    }

    #[test]
    fn force_rain_overrides_weather_off_and_restore_writes_original_back() {
        let mut scene = [0u32; SCENE_WORDS];
        let mut shared_max = 0u32;
        set_weather_system_param(&mut scene, WsParam::On as u32, 0, &mut shared_max);
        set_weather_system_param(&mut scene, WsParam::Count as u32, 400, &mut shared_max);

        let mut state = WeatherApplyState::new();
        let mut backend = SceneWeatherWordBackend::new(&mut scene, &mut shared_max);
        state.capture_initial_weather(&backend);
        assert!(!state.mark_initialized_and_apply(OPTION_MEDIUM, &mut backend));
        assert_eq!(backend.get_weather_param(WsParam::On), 0);

        state.force_rain = true;
        assert!(state.osefuj_pocasi(false, u32::MAX, OPTION_MEDIUM, &mut backend));
        assert_eq!(backend.get_weather_param(WsParam::On), 1);
        assert_eq!(backend.get_weather_param(WsParam::Count), 50);

        state.restore_on_done(&mut backend);
        assert!(!state.initialized);
        assert_eq!(backend.get_weather_param(WsParam::On), 0);
        assert_eq!(backend.get_weather_param(WsParam::Count), 400);
    }

    #[test]
    fn weather_buffer_arms_on_first_tick_and_disables_on_second_tick() {
        let mut scene = [0u32; SCENE_WORDS];
        let mut shared_max = 0u32;
        let mut state = WeatherApplyState::new();
        let mut backend = SceneWeatherWordBackend::new(&mut scene, &mut shared_max);

        // Default -1 is idle.
        assert_eq!(state.tick_weather_buffer(&mut backend), Ok(false));

        // Script executes WEATHER_PREPAREBUFFER 250.
        state.set_weather_buffer(250);
        assert_eq!(state.tick_weather_buffer(&mut backend), Ok(true));
        assert_eq!(state.weather_buffer, 0);
        assert_eq!(backend.get_weather_param(WsParam::On), 1);
        assert_eq!(backend.get_weather_param(WsParam::Count), 250);

        // Next tick sees weather_buffer == 0, turns weather off, resets to -1.
        assert_eq!(state.tick_weather_buffer(&mut backend), Ok(true));
        assert_eq!(state.weather_buffer, -1);
        assert_eq!(backend.get_weather_param(WsParam::On), 0);

        // Subsequent tick is idle again.
        assert_eq!(state.tick_weather_buffer(&mut backend), Ok(false));
    }
}
