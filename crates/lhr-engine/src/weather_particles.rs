#![forbid(unsafe_code)]

//! Lightweight weather and vehicle/weapon particle state simulation.

const RAIN_TARGET_INTENSITY: f32 = 0.65;
const EXHAUST_MIN_ALPHA: f32 = 0.25;
const EXHAUST_MAX_ALPHA: f32 = 0.60;
const SMOOTH_WINDOW_MS: f32 = 250.0;

/// Particle categories tracked by the lightweight weather/particle subsystem.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleKind {
    RainStreak,
    ExhaustSmoke,
    MuzzleSpark,
}

/// Smoothed per-frame weather and exhaust particle parameters for a mission.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct WeatherParticleState {
    pub rain_scene: bool,
    pub rain_intensity: f32,
    pub exhaust_smoke_alpha: f32,
    pub tick_counter: u64,
}

/// Returns `true` if `mission_name` corresponds to a rainy Lost Heaven scene.
pub fn is_rainy_mission(mission_name: &str) -> bool {
    matches!(
        mission_name.trim().to_ascii_lowercase().as_str(),
        "freekrajinanoc" | "mise09-krajina" | "mise04-krajina" | "mise16-krajina"
    )
}

fn sanitize_unit(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn approach(current: f32, target: f32, blend: f32) -> f32 {
    let next = (current + (target - current) * blend).clamp(0.0, 1.0);
    if (next - target).abs() < 1e-4 {
        target
    } else {
        next
    }
}

impl WeatherParticleState {
    /// Initializes weather particle state for the given mission identifier.
    pub fn for_mission(mission_name: &str) -> Self {
        let rain_scene = is_rainy_mission(mission_name);
        Self {
            rain_scene,
            rain_intensity: if rain_scene {
                RAIN_TARGET_INTENSITY
            } else {
                0.0
            },
            exhaust_smoke_alpha: 0.0,
            tick_counter: 0,
        }
    }

    /// Advances weather and exhaust particle smoothing by `dt_ms` milliseconds.
    pub fn tick(&mut self, dt_ms: u32, in_car: bool, speed_kmh: f32, enabled: bool) {
        self.tick_counter = self.tick_counter.wrapping_add(1);

        let blend = (dt_ms as f32 / SMOOTH_WINDOW_MS).clamp(0.0, 1.0);

        let target_rain = if enabled && self.rain_scene {
            RAIN_TARGET_INTENSITY
        } else {
            0.0
        };
        let current_rain = sanitize_unit(self.rain_intensity);
        self.rain_intensity = approach(current_rain, target_rain, blend);

        let target_smoke = if enabled && in_car {
            let speed_norm = if speed_kmh.is_finite() {
                (speed_kmh.abs() / 100.0).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let pulse = 0.5 + 0.5 * (self.tick_counter as f32 * 0.35).sin();
            (EXHAUST_MIN_ALPHA + 0.20 * pulse + 0.15 * speed_norm)
                .clamp(EXHAUST_MIN_ALPHA, EXHAUST_MAX_ALPHA)
        } else {
            0.0
        };
        let current_smoke = sanitize_unit(self.exhaust_smoke_alpha);
        self.exhaust_smoke_alpha = approach(current_smoke, target_smoke, blend);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rainy_mission_detection_is_case_insensitive() {
        assert!(is_rainy_mission("freekrajinanoc"));
        assert!(is_rainy_mission("FREEKRAJINANOC"));
        assert!(is_rainy_mission("mise09-krajina"));
        assert!(is_rainy_mission("Mise04-Krajina"));
        assert!(is_rainy_mission("  MISE16-KRAJINA  "));

        assert!(!is_rainy_mission("freeride"));
        assert!(!is_rainy_mission("mise01-mesto"));
        assert!(!is_rainy_mission(""));
    }

    #[test]
    fn particle_kind_variants_are_distinct() {
        let kinds = [
            ParticleKind::RainStreak,
            ParticleKind::ExhaustSmoke,
            ParticleKind::MuzzleSpark,
        ];
        assert_ne!(kinds[0], kinds[1]);
        assert_ne!(kinds[1], kinds[2]);
        assert_ne!(kinds[0], kinds[2]);
    }

    #[test]
    fn rain_intensity_smooths_with_enabled_flag() {
        let mut state = WeatherParticleState::for_mission("mise04-krajina");
        assert!(state.rain_scene);
        assert!((state.rain_intensity - 0.65).abs() < 1e-6);

        // Disabling smoothly reduces rain intensity toward 0.0.
        state.tick(50, false, 0.0, false);
        assert_eq!(state.tick_counter, 1);
        assert!(state.rain_intensity < 0.65);
        assert!(state.rain_intensity > 0.0);

        for _ in 0..40 {
            state.tick(50, false, 0.0, false);
        }
        assert_eq!(state.rain_intensity, 0.0);

        // Re-enabling smoothly climbs back to 0.65.
        for _ in 0..50 {
            state.tick(50, false, 0.0, true);
        }
        assert!((state.rain_intensity - 0.65).abs() < 1e-3);
    }

    #[test]
    fn exhaust_smoke_pulses_in_range_when_in_car_and_fades_out_otherwise() {
        let mut state = WeatherParticleState::for_mission("freeride");
        assert!(!state.rain_scene);
        assert_eq!(state.rain_intensity, 0.0);

        // Warm up into steady-state pulse while driving.
        for _ in 0..30 {
            state.tick(50, true, 60.0, true);
        }
        for _ in 0..20 {
            state.tick(50, true, 60.0, true);
            assert!(
                (0.25..=0.60).contains(&state.exhaust_smoke_alpha),
                "unexpected exhaust_smoke_alpha={}",
                state.exhaust_smoke_alpha
            );
            assert_eq!(state.rain_intensity, 0.0);
        }

        // Exiting the car fades exhaust smoke back to 0.0.
        for _ in 0..50 {
            state.tick(50, false, 0.0, true);
        }
        assert_eq!(state.exhaust_smoke_alpha, 0.0);
    }
}
