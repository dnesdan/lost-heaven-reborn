#![forbid(unsafe_code)]

//! Persistent user-configurable game options and Czech options menu helpers.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

const OPTIONS_HEADER_V1: &str = "LHR_OPTIONS_V1";
const OPTIONS_HEADER_V2: &str = "LHR_OPTIONS_V2";
const OPTIONS_FILENAME: &str = "options.lhropt";

const DEFAULT_MUSIC_VOLUME: f32 = 0.75;
const DEFAULT_SFX_VOLUME: f32 = 0.85;
const DEFAULT_MOUSE_SENSITIVITY: f32 = 1.0;
const VOLUME_STEP: f32 = 0.1;
const ANISOTROPY_STEPS: [u16; 3] = [1, 4, 16];
const DRAW_DISTANCE_STEPS: [f32; 3] = [0.75, 1.0, 1.5];
const MOUSE_SENSITIVITY_STEPS: [f32; 5] = [0.5, 0.75, 1.0, 1.5, 2.0];

/// Persistent player preferences for audio, HUD units, driving assists, effects, graphics, and controls.
#[derive(Clone, Debug, PartialEq)]
pub struct GameOptions {
    pub music_volume: f32,
    pub sfx_volume: f32,
    pub speedometer_mph: bool,
    pub speed_limiter_default: bool,
    pub rain_effects_enabled: bool,
    pub freeride_preset_index: usize,
    pub msaa_samples: u32,
    pub anisotropy: u16,
    pub draw_distance_multiplier: f32,
    pub mouse_sensitivity: f32,
    pub invert_mouse_y: bool,
    pub manual_transmission: bool,
    pub sun_shadows: bool,
    pub planar_reflections: bool,
}

impl Default for GameOptions {
    fn default() -> Self {
        Self {
            music_volume: DEFAULT_MUSIC_VOLUME,
            sfx_volume: DEFAULT_SFX_VOLUME,
            speedometer_mph: false,
            speed_limiter_default: false,
            rain_effects_enabled: true,
            freeride_preset_index: 0,
            msaa_samples: 1,
            anisotropy: 1,
            draw_distance_multiplier: 1.0,
            mouse_sensitivity: DEFAULT_MOUSE_SENSITIVITY,
            invert_mouse_y: false,
            manual_transmission: false,
            sun_shadows: true,
            planar_reflections: true,
        }
    }
}

fn sanitize_msaa(samples: u32) -> u32 {
    if samples == 4 {
        4
    } else {
        1
    }
}

fn sanitize_anisotropy(clamp: u16) -> u16 {
    match clamp {
        16 => 16,
        4 => 4,
        _ => 1,
    }
}

fn sanitize_draw_distance(mult: f32) -> f32 {
    if !mult.is_finite() {
        return 1.0;
    }
    if mult < 0.875 {
        0.75
    } else if mult > 1.25 {
        1.5
    } else {
        1.0
    }
}

/// Sanitizes mouse sensitivity to one of the allowed discrete steps
/// `[0.5, 0.75, 1.0, 1.5, 2.0]`, falling back to `1.0` for non-finite values.
#[must_use]
pub fn sanitize_mouse_sensitivity(value: f32) -> f32 {
    if !value.is_finite() {
        return DEFAULT_MOUSE_SENSITIVITY;
    }
    let mut best = MOUSE_SENSITIVITY_STEPS[0];
    let mut best_dist = (value - best).abs();
    for &step in &MOUSE_SENSITIVITY_STEPS[1..] {
        let dist = (value - step).abs();
        if dist < best_dist {
            best = step;
            best_dist = dist;
        }
    }
    best
}

fn cycle_index(current: usize, len: usize, delta: i32) -> usize {
    let step = if delta < 0 { -1 } else { 1 };
    (current as isize + step).rem_euclid(len as isize) as usize
}

fn sanitize_volume(value: f32, fallback: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        fallback
    }
}

fn step_volume(current: f32, fallback: f32, delta: i32) -> f32 {
    let base = sanitize_volume(current, fallback);
    let next = (base + VOLUME_STEP * delta as f32).clamp(0.0, 1.0);
    (next * 100.0).round() / 100.0
}

impl GameOptions {
    /// Returns the 14 Czech options menu rows in display order.
    pub fn menu_items(&self) -> Vec<String> {
        let music = sanitize_volume(self.music_volume, DEFAULT_MUSIC_VOLUME);
        let sfx = sanitize_volume(self.sfx_volume, DEFAULT_SFX_VOLUME);
        let msaa = sanitize_msaa(self.msaa_samples);
        let aniso = sanitize_anisotropy(self.anisotropy);
        let draw_dist = sanitize_draw_distance(self.draw_distance_multiplier);
        let mouse_sens = sanitize_mouse_sensitivity(self.mouse_sensitivity);
        vec![
            format!("Hlasitost hudby: {} %", (music * 100.0).round() as u32),
            format!("Hlasitost zvuků: {} %", (sfx * 100.0).round() as u32),
            format!(
                "Jednotky rychlosti: {}",
                if self.speedometer_mph { "MPH" } else { "KM/H" }
            ),
            format!(
                "Omezovač rychlosti (F5): {}",
                if self.speed_limiter_default {
                    "ZAPNUTO"
                } else {
                    "VYPNUTO"
                }
            ),
            format!(
                "Efekty počasí a částic: {}",
                if self.rain_effects_enabled {
                    "ZAPNUTO"
                } else {
                    "VYPNUTO"
                }
            ),
            format!(
                "Vyhlazování (MSAA): {}",
                if msaa == 4 { "4x" } else { "VYPNUTO" }
            ),
            format!(
                "Anizotropní filtrování: {}",
                match aniso {
                    16 => "16x",
                    4 => "4x",
                    _ => "VYPNUTO",
                }
            ),
            format!("Dohlednost: {} %", (draw_dist * 100.0).round() as u32),
            format!("Citlivost myši: {} %", (mouse_sens * 100.0).round() as u32),
            format!(
                "Invertovat osu Y: {}",
                if self.invert_mouse_y {
                    "Zapnuto"
                } else {
                    "Vypnuto"
                }
            ),
            format!(
                "Převodovka: {}",
                if self.manual_transmission {
                    "Manuální"
                } else {
                    "Automatická"
                }
            ),
            format!(
                "Sluneční stíny: {}",
                if self.sun_shadows {
                    "Zapnuto"
                } else {
                    "Vypnuto"
                }
            ),
            format!(
                "Odrazy vody/zrcadel: {}",
                if self.planar_reflections {
                    "Zapnuto"
                } else {
                    "Vypnuto"
                }
            ),
            "Zpět".to_string(),
        ]
    }

    /// Adjusts the selected options row.
    ///
    /// Returns `true` only when row `13` (`"Zpět"`) is confirmed with `delta == 0`.
    pub fn adjust_item(&mut self, index: usize, delta: i32) -> bool {
        match index {
            0 => {
                self.music_volume = step_volume(self.music_volume, DEFAULT_MUSIC_VOLUME, delta);
                false
            }
            1 => {
                self.sfx_volume = step_volume(self.sfx_volume, DEFAULT_SFX_VOLUME, delta);
                false
            }
            2 => {
                self.speedometer_mph = !self.speedometer_mph;
                false
            }
            3 => {
                self.speed_limiter_default = !self.speed_limiter_default;
                false
            }
            4 => {
                self.rain_effects_enabled = !self.rain_effects_enabled;
                false
            }
            5 => {
                self.msaa_samples = if sanitize_msaa(self.msaa_samples) == 4 {
                    1
                } else {
                    4
                };
                false
            }
            6 => {
                let current = ANISOTROPY_STEPS
                    .iter()
                    .position(|&v| v == sanitize_anisotropy(self.anisotropy))
                    .unwrap_or(0);
                self.anisotropy =
                    ANISOTROPY_STEPS[cycle_index(current, ANISOTROPY_STEPS.len(), delta)];
                false
            }
            7 => {
                let snapped = sanitize_draw_distance(self.draw_distance_multiplier);
                let current = DRAW_DISTANCE_STEPS
                    .iter()
                    .position(|&v| (v - snapped).abs() < 1e-4)
                    .unwrap_or(1);
                self.draw_distance_multiplier =
                    DRAW_DISTANCE_STEPS[cycle_index(current, DRAW_DISTANCE_STEPS.len(), delta)];
                false
            }
            8 => {
                let snapped = sanitize_mouse_sensitivity(self.mouse_sensitivity);
                let current = MOUSE_SENSITIVITY_STEPS
                    .iter()
                    .position(|&v| (v - snapped).abs() < 1e-4)
                    .unwrap_or(2);
                self.mouse_sensitivity = MOUSE_SENSITIVITY_STEPS
                    [cycle_index(current, MOUSE_SENSITIVITY_STEPS.len(), delta)];
                false
            }
            9 => {
                self.invert_mouse_y = !self.invert_mouse_y;
                false
            }
            10 => {
                self.manual_transmission = !self.manual_transmission;
                false
            }
            11 => {
                self.sun_shadows = !self.sun_shadows;
                false
            }
            12 => {
                self.planar_reflections = !self.planar_reflections;
                false
            }
            13 => delta == 0,
            _ => false,
        }
    }

    /// Serializes options into the deterministic `LHR_OPTIONS_V2` key=value format.
    pub fn serialize(&self) -> String {
        let music = sanitize_volume(self.music_volume, DEFAULT_MUSIC_VOLUME);
        let sfx = sanitize_volume(self.sfx_volume, DEFAULT_SFX_VOLUME);
        let msaa = sanitize_msaa(self.msaa_samples);
        let aniso = sanitize_anisotropy(self.anisotropy);
        let draw_dist = sanitize_draw_distance(self.draw_distance_multiplier);
        let mouse_sens = sanitize_mouse_sensitivity(self.mouse_sensitivity);
        let mut out = String::with_capacity(384);
        let _ = writeln!(out, "{OPTIONS_HEADER_V2}");
        let _ = writeln!(out, "music_volume={music:.4}");
        let _ = writeln!(out, "sfx_volume={sfx:.4}");
        let _ = writeln!(out, "speedometer_mph={}", self.speedometer_mph);
        let _ = writeln!(out, "speed_limiter_default={}", self.speed_limiter_default);
        let _ = writeln!(out, "rain_effects_enabled={}", self.rain_effects_enabled);
        let _ = writeln!(out, "freeride_preset_index={}", self.freeride_preset_index);
        let _ = writeln!(out, "msaa_samples={msaa}");
        let _ = writeln!(out, "anisotropy={aniso}");
        let _ = writeln!(out, "draw_distance_multiplier={draw_dist:.2}");
        let _ = writeln!(out, "mouse_sensitivity={mouse_sens:.2}");
        let _ = writeln!(out, "invert_mouse_y={}", self.invert_mouse_y);
        let _ = writeln!(out, "manual_transmission={}", self.manual_transmission);
        let _ = writeln!(out, "sun_shadows={}", self.sun_shadows);
        let _ = writeln!(out, "planar_reflections={}", self.planar_reflections);
        out
    }

    /// Parses options from `LHR_OPTIONS_V1` (defaulting new graphics fields) or
    /// `LHR_OPTIONS_V2` key=value format with finite/clamped validation.
    pub fn parse(raw: &str) -> Result<Self, String> {
        let mut lines = raw
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'));

        let header = lines
            .next()
            .ok_or_else(|| "options file is empty".to_string())?;
        if header != OPTIONS_HEADER_V1 && header != OPTIONS_HEADER_V2 {
            return Err(format!(
                "invalid options header '{header}': expected '{OPTIONS_HEADER_V1}' or '{OPTIONS_HEADER_V2}'"
            ));
        }

        let mut options = Self::default();
        for line in lines {
            let Some((key, value)) = line.split_once('=') else {
                return Err(format!(
                    "malformed options line '{line}': expected key=value"
                ));
            };
            let key = key.trim();
            let value = value.trim();
            match key {
                "music_volume" => {
                    let parsed = value
                        .parse::<f32>()
                        .map_err(|e| format!("invalid music_volume '{value}': {e}"))?;
                    if !parsed.is_finite() {
                        return Err(format!("non-finite music_volume '{value}'"));
                    }
                    options.music_volume = parsed.clamp(0.0, 1.0);
                }
                "sfx_volume" => {
                    let parsed = value
                        .parse::<f32>()
                        .map_err(|e| format!("invalid sfx_volume '{value}': {e}"))?;
                    if !parsed.is_finite() {
                        return Err(format!("non-finite sfx_volume '{value}'"));
                    }
                    options.sfx_volume = parsed.clamp(0.0, 1.0);
                }
                "speedometer_mph" => {
                    options.speedometer_mph = value
                        .parse::<bool>()
                        .map_err(|e| format!("invalid speedometer_mph '{value}': {e}"))?;
                }
                "speed_limiter_default" => {
                    options.speed_limiter_default = value
                        .parse::<bool>()
                        .map_err(|e| format!("invalid speed_limiter_default '{value}': {e}"))?;
                }
                "rain_effects_enabled" => {
                    options.rain_effects_enabled = value
                        .parse::<bool>()
                        .map_err(|e| format!("invalid rain_effects_enabled '{value}': {e}"))?;
                }
                "freeride_preset_index" => {
                    options.freeride_preset_index = value
                        .parse::<usize>()
                        .map_err(|e| format!("invalid freeride_preset_index '{value}': {e}"))?;
                }
                "msaa_samples" => {
                    let parsed = value
                        .parse::<u32>()
                        .map_err(|e| format!("invalid msaa_samples '{value}': {e}"))?;
                    if !matches!(parsed, 1 | 4) {
                        return Err(format!(
                            "unsupported msaa_samples '{value}': expected 1 or 4"
                        ));
                    }
                    options.msaa_samples = parsed;
                }
                "anisotropy" => {
                    let parsed = value
                        .parse::<u16>()
                        .map_err(|e| format!("invalid anisotropy '{value}': {e}"))?;
                    if !matches!(parsed, 1 | 4 | 16) {
                        return Err(format!(
                            "unsupported anisotropy '{value}': expected 1, 4, or 16"
                        ));
                    }
                    options.anisotropy = parsed;
                }
                "draw_distance_multiplier" => {
                    let parsed = value
                        .parse::<f32>()
                        .map_err(|e| format!("invalid draw_distance_multiplier '{value}': {e}"))?;
                    if !parsed.is_finite() || parsed <= 0.0 {
                        return Err(format!("invalid draw_distance_multiplier '{value}'"));
                    }
                    options.draw_distance_multiplier = sanitize_draw_distance(parsed);
                }
                "mouse_sensitivity" => {
                    let parsed = value
                        .parse::<f32>()
                        .map_err(|e| format!("invalid mouse_sensitivity '{value}': {e}"))?;
                    options.mouse_sensitivity = sanitize_mouse_sensitivity(parsed);
                }
                "invert_mouse_y" => {
                    options.invert_mouse_y = value
                        .parse::<bool>()
                        .map_err(|e| format!("invalid invert_mouse_y '{value}': {e}"))?;
                }
                "manual_transmission" => {
                    options.manual_transmission = value
                        .parse::<bool>()
                        .map_err(|e| format!("invalid manual_transmission '{value}': {e}"))?;
                }
                "sun_shadows" => {
                    options.sun_shadows = value
                        .parse::<bool>()
                        .map_err(|e| format!("invalid sun_shadows '{value}': {e}"))?;
                }
                "planar_reflections" => {
                    options.planar_reflections = value
                        .parse::<bool>()
                        .map_err(|e| format!("invalid planar_reflections '{value}': {e}"))?;
                }
                _ => {}
            }
        }

        Ok(options)
    }

    /// Writes `options.lhropt` into `dir`, creating `dir` if needed.
    pub fn save_to_dir(&self, dir: &Path) -> Result<PathBuf, String> {
        fs::create_dir_all(dir)
            .map_err(|e| format!("failed to create options dir '{}': {e}", dir.display()))?;
        let path = dir.join(OPTIONS_FILENAME);
        fs::write(&path, self.serialize())
            .map_err(|e| format!("failed to write options file '{}': {e}", path.display()))?;
        Ok(path)
    }

    /// Reads `options.lhropt` from `dir`, falling back to [`Self::default`] if absent or invalid.
    pub fn load_from_dir(dir: &Path) -> Self {
        let path = dir.join(OPTIONS_FILENAME);
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        Self::parse(&raw).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "lhr_game_options_{tag}_{}_{nanos}",
            std::process::id()
        ))
    }

    #[test]
    fn defaults_and_menu_items_match_spec() {
        let opts = GameOptions::default();
        assert_eq!(opts.music_volume, 0.75);
        assert_eq!(opts.sfx_volume, 0.85);
        assert!(!opts.speedometer_mph);
        assert!(!opts.speed_limiter_default);
        assert!(opts.rain_effects_enabled);
        assert_eq!(opts.freeride_preset_index, 0);
        assert_eq!(opts.msaa_samples, 1);
        assert_eq!(opts.anisotropy, 1);
        assert_eq!(opts.draw_distance_multiplier, 1.0);
        assert_eq!(opts.mouse_sensitivity, 1.0);
        assert!(!opts.invert_mouse_y);
        assert!(!opts.manual_transmission);
        assert!(opts.sun_shadows);
        assert!(opts.planar_reflections);

        let items = opts.menu_items();
        assert_eq!(items.len(), 14);
        assert_eq!(
            items,
            vec![
                "Hlasitost hudby: 75 %",
                "Hlasitost zvuků: 85 %",
                "Jednotky rychlosti: KM/H",
                "Omezovač rychlosti (F5): VYPNUTO",
                "Efekty počasí a částic: ZAPNUTO",
                "Vyhlazování (MSAA): VYPNUTO",
                "Anizotropní filtrování: VYPNUTO",
                "Dohlednost: 100 %",
                "Citlivost myši: 100 %",
                "Invertovat osu Y: Vypnuto",
                "Převodovka: Automatická",
                "Sluneční stíny: Zapnuto",
                "Odrazy vody/zrcadel: Zapnuto",
                "Zpět",
            ]
        );
    }

    #[test]
    fn adjust_item_updates_volumes_toggles_graphics_controls_and_back_action() {
        let mut opts = GameOptions::default();

        assert!(!opts.adjust_item(0, 1));
        assert!((opts.music_volume - 0.85).abs() < 1e-6);
        assert!(!opts.adjust_item(0, 5));
        assert_eq!(opts.music_volume, 1.0);
        assert!(!opts.adjust_item(0, -12));
        assert_eq!(opts.music_volume, 0.0);

        assert!(!opts.adjust_item(1, -2));
        assert!((opts.sfx_volume - 0.65).abs() < 1e-6);

        assert!(!opts.adjust_item(2, 0));
        assert!(opts.speedometer_mph);
        assert!(!opts.adjust_item(3, 1));
        assert!(opts.speed_limiter_default);
        assert!(!opts.adjust_item(4, -1));
        assert!(!opts.rain_effects_enabled);

        // MSAA toggle 1 <-> 4
        assert!(!opts.adjust_item(5, 1));
        assert_eq!(opts.msaa_samples, 4);
        assert!(!opts.adjust_item(5, 0));
        assert_eq!(opts.msaa_samples, 1);
        assert!(!opts.adjust_item(5, -1));
        assert_eq!(opts.msaa_samples, 4);

        // Anisotropy cycle 1 -> 4 -> 16 -> 1
        assert!(!opts.adjust_item(6, 1));
        assert_eq!(opts.anisotropy, 4);
        assert!(!opts.adjust_item(6, 1));
        assert_eq!(opts.anisotropy, 16);
        assert!(!opts.adjust_item(6, -1));
        assert_eq!(opts.anisotropy, 4);

        // Draw distance cycle 1.0 -> 1.5 -> 0.75 -> 1.0
        assert!(!opts.adjust_item(7, 1));
        assert_eq!(opts.draw_distance_multiplier, 1.5);
        assert!(!opts.adjust_item(7, 1));
        assert_eq!(opts.draw_distance_multiplier, 0.75);
        assert!(!opts.adjust_item(7, -1));
        assert_eq!(opts.draw_distance_multiplier, 1.5);

        // Mouse sensitivity cycle 1.0 -> 1.5 -> 2.0 -> 0.5 -> 0.75 -> 1.0
        assert!(!opts.adjust_item(8, 1));
        assert_eq!(opts.mouse_sensitivity, 1.5);
        assert!(!opts.adjust_item(8, 1));
        assert_eq!(opts.mouse_sensitivity, 2.0);
        assert!(!opts.adjust_item(8, 1));
        assert_eq!(opts.mouse_sensitivity, 0.5);
        assert!(!opts.adjust_item(8, 1));
        assert_eq!(opts.mouse_sensitivity, 0.75);
        assert!(!opts.adjust_item(8, -1));
        assert_eq!(opts.mouse_sensitivity, 0.5);

        // Invert mouse Y toggle
        assert!(!opts.adjust_item(9, 1));
        assert!(opts.invert_mouse_y);
        assert!(!opts.adjust_item(9, 0));
        assert!(!opts.invert_mouse_y);
        assert!(!opts.adjust_item(9, -1));
        assert!(opts.invert_mouse_y);

        // Transmission toggle
        assert!(!opts.adjust_item(10, 1));
        assert!(opts.manual_transmission);
        assert!(!opts.adjust_item(10, 0));
        assert!(!opts.manual_transmission);
        assert!(!opts.adjust_item(10, -1));
        assert!(opts.manual_transmission);

        // Sun shadows toggle (index 11)
        assert!(!opts.adjust_item(11, 1));
        assert!(!opts.sun_shadows);
        assert!(!opts.adjust_item(11, 0));
        assert!(opts.sun_shadows);
        assert!(!opts.adjust_item(11, -1));
        assert!(!opts.sun_shadows);

        // Planar reflections toggle (index 12)
        assert!(!opts.adjust_item(12, 1));
        assert!(!opts.planar_reflections);
        assert!(!opts.adjust_item(12, 0));
        assert!(opts.planar_reflections);
        assert!(!opts.adjust_item(12, -1));
        assert!(!opts.planar_reflections);

        // Back row at index 13
        assert!(!opts.adjust_item(13, 1));
        assert!(!opts.adjust_item(13, -1));
        assert!(opts.adjust_item(13, 0));
        assert!(!opts.adjust_item(99, 0));

        let items = opts.menu_items();
        assert_eq!(items.len(), 14);
        assert_eq!(items[2], "Jednotky rychlosti: MPH");
        assert_eq!(items[3], "Omezovač rychlosti (F5): ZAPNUTO");
        assert_eq!(items[4], "Efekty počasí a částic: VYPNUTO");
        assert_eq!(items[5], "Vyhlazování (MSAA): 4x");
        assert_eq!(items[6], "Anizotropní filtrování: 4x");
        assert_eq!(items[7], "Dohlednost: 150 %");
        assert_eq!(items[8], "Citlivost myši: 50 %");
        assert_eq!(items[9], "Invertovat osu Y: Zapnuto");
        assert_eq!(items[10], "Převodovka: Manuální");
        assert_eq!(items[11], "Sluneční stíny: Vypnuto");
        assert_eq!(items[12], "Odrazy vody/zrcadel: Vypnuto");
        assert_eq!(items[13], "Zpět");
    }

    #[test]
    fn serialize_and_parse_v1_v2_roundtrip_and_validation() {
        let opts = GameOptions {
            music_volume: 0.4,
            sfx_volume: 0.9,
            speedometer_mph: true,
            speed_limiter_default: true,
            rain_effects_enabled: false,
            freeride_preset_index: 3,
            msaa_samples: 4,
            anisotropy: 16,
            draw_distance_multiplier: 1.5,
            mouse_sensitivity: 1.5,
            invert_mouse_y: true,
            manual_transmission: true,
            sun_shadows: false,
            planar_reflections: false,
        };
        let raw = opts.serialize();
        assert!(raw.starts_with("LHR_OPTIONS_V2\n"));
        assert!(raw.contains("sun_shadows=false\n"));
        assert!(raw.contains("planar_reflections=false\n"));
        let parsed = GameOptions::parse(&raw).expect("valid V2 options should parse");
        assert_eq!(parsed, opts);

        // V1 backward compatibility: missing graphics/control/transmission/shadow/reflection fields default cleanly.
        let v1_raw = "LHR_OPTIONS_V1\nmusic_volume=0.5\nspeedometer_mph=true\n";
        let v1_parsed = GameOptions::parse(v1_raw).expect("V1 options should remain readable");
        assert_eq!(v1_parsed.music_volume, 0.5);
        assert!(v1_parsed.speedometer_mph);
        assert_eq!(v1_parsed.msaa_samples, 1);
        assert_eq!(v1_parsed.anisotropy, 1);
        assert_eq!(v1_parsed.draw_distance_multiplier, 1.0);
        assert_eq!(v1_parsed.mouse_sensitivity, 1.0);
        assert!(!v1_parsed.invert_mouse_y);
        assert!(!v1_parsed.manual_transmission);
        assert!(v1_parsed.sun_shadows);
        assert!(v1_parsed.planar_reflections);

        // Earlier V2 files without the newer keys (including sun_shadows & planar_reflections) default cleanly.
        let old_v2_raw =
            "LHR_OPTIONS_V2\nmsaa_samples=4\nanisotropy=16\ndraw_distance_multiplier=1.50\nmanual_transmission=true\n";
        let old_v2_parsed =
            GameOptions::parse(old_v2_raw).expect("legacy V2 options should remain readable");
        assert_eq!(old_v2_parsed.msaa_samples, 4);
        assert_eq!(old_v2_parsed.anisotropy, 16);
        assert_eq!(old_v2_parsed.draw_distance_multiplier, 1.5);
        assert_eq!(old_v2_parsed.mouse_sensitivity, 1.0);
        assert!(!old_v2_parsed.invert_mouse_y);
        assert!(old_v2_parsed.manual_transmission);
        assert!(old_v2_parsed.sun_shadows);
        assert!(old_v2_parsed.planar_reflections);

        // NaN and out-of-range mouse_sensitivity sanitize cleanly to valid steps.
        assert_eq!(sanitize_mouse_sensitivity(f32::NAN), 1.0);
        assert_eq!(sanitize_mouse_sensitivity(f32::INFINITY), 1.0);
        assert_eq!(sanitize_mouse_sensitivity(f32::NEG_INFINITY), 1.0);
        assert_eq!(sanitize_mouse_sensitivity(-5.0), 0.5);
        assert_eq!(sanitize_mouse_sensitivity(0.0), 0.5);
        assert_eq!(sanitize_mouse_sensitivity(0.6), 0.5);
        assert_eq!(sanitize_mouse_sensitivity(0.8), 0.75);
        assert_eq!(sanitize_mouse_sensitivity(1.1), 1.0);
        assert_eq!(sanitize_mouse_sensitivity(1.6), 1.5);
        assert_eq!(sanitize_mouse_sensitivity(99.0), 2.0);

        let sanitized_parse = GameOptions::parse("LHR_OPTIONS_V2\nmouse_sensitivity=NaN\n")
            .expect("NaN mouse_sensitivity should sanitize to default");
        assert_eq!(sanitized_parse.mouse_sensitivity, 1.0);
        let high_parse = GameOptions::parse("LHR_OPTIONS_V2\nmouse_sensitivity=10.0\n")
            .expect("out-of-range high mouse_sensitivity should sanitize to 2.0");
        assert_eq!(high_parse.mouse_sensitivity, 2.0);
        let low_parse = GameOptions::parse("LHR_OPTIONS_V2\nmouse_sensitivity=-2.0\n")
            .expect("out-of-range low mouse_sensitivity should sanitize to 0.5");
        assert_eq!(low_parse.mouse_sensitivity, 0.5);

        // Out-of-range finite volumes clamp to 0.0..=1.0.
        let clamped = GameOptions::parse("LHR_OPTIONS_V1\nmusic_volume=2.5\nsfx_volume=-0.5\n")
            .expect("finite volumes should clamp");
        assert_eq!(clamped.music_volume, 1.0);
        assert_eq!(clamped.sfx_volume, 0.0);

        // Non-finite volumes, invalid graphics values, and bad headers are rejected.
        assert!(GameOptions::parse("LHR_OPTIONS_V1\nmusic_volume=NaN\n").is_err());
        assert!(GameOptions::parse("LHR_OPTIONS_V1\nsfx_volume=inf\n").is_err());
        assert!(GameOptions::parse("LHR_OPTIONS_V2\nmsaa_samples=8\n").is_err());
        assert!(GameOptions::parse("LHR_OPTIONS_V2\nanisotropy=2\n").is_err());
        assert!(GameOptions::parse("LHR_OPTIONS_V2\ndraw_distance_multiplier=NaN\n").is_err());
        assert!(GameOptions::parse("LHR_OPTIONS_V2\ndraw_distance_multiplier=-1.0\n").is_err());
        assert!(GameOptions::parse("LHR_OPTIONS_V2\nsun_shadows=maybe\n").is_err());
        assert!(GameOptions::parse("LHR_OPTIONS_V2\nplanar_reflections=2\n").is_err());
        assert!(GameOptions::parse("WRONG_HEADER\nmusic_volume=0.5\n").is_err());
        assert!(GameOptions::parse("LHR_OPTIONS_V1\nmalformed_line\n").is_err());
    }

    #[test]
    fn save_and_load_from_dir_with_default_fallback() {
        let dir = unique_temp_dir("roundtrip");
        // Missing directory/file falls back to defaults.
        assert_eq!(GameOptions::load_from_dir(&dir), GameOptions::default());

        let expected = GameOptions {
            music_volume: 0.35,
            sfx_volume: 0.6,
            speedometer_mph: true,
            speed_limiter_default: false,
            rain_effects_enabled: false,
            freeride_preset_index: 2,
            msaa_samples: 4,
            anisotropy: 4,
            draw_distance_multiplier: 0.75,
            mouse_sensitivity: 2.0,
            invert_mouse_y: true,
            manual_transmission: true,
            sun_shadows: false,
            planar_reflections: true,
        };
        let path = expected.save_to_dir(&dir).expect("save should succeed");
        assert_eq!(path, dir.join("options.lhropt"));
        assert_eq!(GameOptions::load_from_dir(&dir), expected);

        let _ = fs::remove_dir_all(&dir);
    }
}
