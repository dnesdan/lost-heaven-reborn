//! Playable First Mission (`MISE01` — "Nabídka, která se neodmítá") state machine.
//!
//! Tracks Tommy Angelo's progression from boarding the cab with Paulie and Sam,
//! shaking off Morello's pursuers through Lost Heaven, reaching Salieri's Bar,
//! and completing the mission, alongside authentic Czech HUD prompts, subtitles,
//! and radar waypoint / pursuer coordinates.
#![forbid(unsafe_code)]

/// Active phase of `MISE01` ("Nabídka, která se neodmítá").
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Mise01Phase {
    #[default]
    BoardTaxi,
    EscapeMorello,
    ReachSalieriBar,
    MissionComplete,
}

/// Initial distance ahead of start pose for Salieri's Bar before boarding.
const INITIAL_BAR_DISTANCE_M: f32 = 140.0;
/// Distance ahead of the taxi along Tommy's heading when boarding starts the chase.
const BOARDED_BAR_DISTANCE_M: f32 = 135.0;
/// Spawn distance behind Tommy's taxi for Morello's pursuer.
const PURSUER_SPAWN_BEHIND_M: f32 = 26.0;
/// Initial pursuer speed upon spawning (km/h).
const PURSUER_INITIAL_SPEED_KMH: f32 = 34.0;
/// Maximum pursuer speed cap (km/h) so a fast driver opens a gap.
const PURSUER_MAX_SPEED_KMH: f32 = 42.0;
/// Pursuer speed factor relative to player speed.
const PURSUER_SPEED_FACTOR: f32 = 0.85;
/// Distance threshold from pursuer (m) that advances escape progress.
const ESCAPE_GAP_DISTANCE_M: f32 = 32.0;
/// Player speed threshold (km/h) that advances escape progress.
const ESCAPE_SPEED_THRESHOLD_KMH: f32 = 25.0;
/// Milliseconds of sustained gap/speed required to shake off Morello's men.
const ESCAPE_DURATION_MS: f32 = 2200.0;
/// Arrival radius (m) around Salieri's Bar that completes the mission.
const SALIERI_BAR_ARRIVAL_RADIUS_M: f32 = 24.0;
/// Duration (ms) for which the chase banner remains displayed in `EscapeMorello`.
const CHASE_BANNER_DURATION_MS: u32 = 2500;

/// Live runtime state machine for `MISE01` ("Nabídka, která se neodmítá").
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mise01MissionState {
    pub active: bool,
    pub phase: Mise01Phase,
    pub taxi_xz: [f32; 2],
    pub salieri_bar_xz: [f32; 2],
    pub pursuer_active: bool,
    pub pursuer_xz: [f32; 2],
    pub pursuer_yaw: f32,
    pub pursuer_speed_kmh: f32,
    pub escape_progress: f32,
    pub distance_to_target_m: f32,
    pub phase_elapsed_ms: u32,
    pub total_elapsed_ms: u32,
}

fn dist_xz(a: [f32; 2], b: [f32; 2]) -> f32 {
    let dx = a[0] - b[0];
    let dz = a[1] - b[1];
    (dx * dx + dz * dz).sqrt()
}

fn finite_or_zero(value: f32) -> f32 {
    if value.is_finite() {
        value
    } else {
        0.0
    }
}

impl Mise01MissionState {
    /// Create mission state for `mission_name`.
    ///
    /// Activates only when `mission_name` matches `"mise01"` case-insensitively;
    /// otherwise returns an inactive default state.
    pub fn for_mission(mission_name: &str, start_pos: [f32; 3], start_yaw: f32) -> Self {
        if !mission_name.eq_ignore_ascii_case("mise01") {
            return Self::default();
        }
        let start_x = finite_or_zero(start_pos[0]);
        let start_z = finite_or_zero(start_pos[2]);
        let yaw = finite_or_zero(start_yaw);
        let (sin_y, cos_y) = yaw.sin_cos();

        Self {
            active: true,
            phase: Mise01Phase::BoardTaxi,
            taxi_xz: [start_x, start_z],
            salieri_bar_xz: [
                start_x + sin_y * INITIAL_BAR_DISTANCE_M,
                start_z + cos_y * INITIAL_BAR_DISTANCE_M,
            ],
            pursuer_active: false,
            pursuer_xz: [0.0, 0.0],
            pursuer_yaw: 0.0,
            pursuer_speed_kmh: 0.0,
            escape_progress: 0.0,
            distance_to_target_m: 0.0,
            phase_elapsed_ms: 0,
            total_elapsed_ms: 0,
        }
    }

    /// Advance the `MISE01` mission state machine by `dt_ms`.
    pub fn tick(
        &mut self,
        dt_ms: u32,
        player_pos: [f32; 3],
        player_yaw: f32,
        player_in_car: bool,
        speed_kmh: f32,
    ) {
        if !self.active {
            return;
        }
        let player_xz = [finite_or_zero(player_pos[0]), finite_or_zero(player_pos[2])];
        let yaw = finite_or_zero(player_yaw);
        let speed_kmh = finite_or_zero(speed_kmh).max(0.0);

        self.total_elapsed_ms = self.total_elapsed_ms.saturating_add(dt_ms);

        match self.phase {
            Mise01Phase::BoardTaxi => {
                self.distance_to_target_m = dist_xz(player_xz, self.taxi_xz);
                if player_in_car {
                    let (sin_y, cos_y) = yaw.sin_cos();
                    self.phase = Mise01Phase::EscapeMorello;
                    self.phase_elapsed_ms = 0;
                    self.salieri_bar_xz = [
                        player_xz[0] + sin_y * BOARDED_BAR_DISTANCE_M,
                        player_xz[1] + cos_y * BOARDED_BAR_DISTANCE_M,
                    ];
                    self.pursuer_active = true;
                    self.pursuer_xz = [
                        player_xz[0] - sin_y * PURSUER_SPAWN_BEHIND_M,
                        player_xz[1] - cos_y * PURSUER_SPAWN_BEHIND_M,
                    ];
                    self.pursuer_yaw = yaw;
                    self.pursuer_speed_kmh = PURSUER_INITIAL_SPEED_KMH;
                    self.escape_progress = 0.0;
                    self.distance_to_target_m = dist_xz(player_xz, self.salieri_bar_xz);
                } else {
                    self.phase_elapsed_ms = self.phase_elapsed_ms.saturating_add(dt_ms);
                }
            }
            Mise01Phase::EscapeMorello => {
                self.phase_elapsed_ms = self.phase_elapsed_ms.saturating_add(dt_ms);

                let pursuer_kmh =
                    (speed_kmh * PURSUER_SPEED_FACTOR).clamp(0.0, PURSUER_MAX_SPEED_KMH);
                self.pursuer_speed_kmh = pursuer_kmh;

                let dx = player_xz[0] - self.pursuer_xz[0];
                let dz = player_xz[1] - self.pursuer_xz[1];
                let dist_before = (dx * dx + dz * dz).sqrt();
                if dist_before > 1e-4 {
                    self.pursuer_yaw = finite_or_zero(dx.atan2(dz));
                }
                let step_m = (pursuer_kmh / 3.6) * (dt_ms as f32 * 0.001);
                if dist_before > 1e-4 && step_m > 0.0 {
                    let move_m = step_m.min(dist_before);
                    let inv = 1.0 / dist_before;
                    self.pursuer_xz[0] += dx * inv * move_m;
                    self.pursuer_xz[1] += dz * inv * move_m;
                }

                let dist_to_pursuer = dist_xz(player_xz, self.pursuer_xz);
                let dist_to_bar = dist_xz(player_xz, self.salieri_bar_xz);
                self.distance_to_target_m = dist_to_bar;

                if dist_to_pursuer > ESCAPE_GAP_DISTANCE_M || speed_kmh > ESCAPE_SPEED_THRESHOLD_KMH
                {
                    self.escape_progress =
                        (self.escape_progress + dt_ms as f32 / ESCAPE_DURATION_MS).clamp(0.0, 1.0);
                }

                if dist_to_bar <= SALIERI_BAR_ARRIVAL_RADIUS_M {
                    self.phase = Mise01Phase::MissionComplete;
                    self.phase_elapsed_ms = 0;
                    self.pursuer_active = false;
                    self.pursuer_speed_kmh = 0.0;
                    self.distance_to_target_m = 0.0;
                } else if self.escape_progress >= 1.0 {
                    self.phase = Mise01Phase::ReachSalieriBar;
                    self.phase_elapsed_ms = 0;
                    self.pursuer_active = false;
                    self.pursuer_speed_kmh = 0.0;
                }
            }
            Mise01Phase::ReachSalieriBar => {
                self.phase_elapsed_ms = self.phase_elapsed_ms.saturating_add(dt_ms);
                self.distance_to_target_m = dist_xz(player_xz, self.salieri_bar_xz);
                if self.distance_to_target_m <= SALIERI_BAR_ARRIVAL_RADIUS_M {
                    self.phase = Mise01Phase::MissionComplete;
                    self.phase_elapsed_ms = 0;
                    self.pursuer_active = false;
                    self.pursuer_speed_kmh = 0.0;
                    self.distance_to_target_m = 0.0;
                }
            }
            Mise01Phase::MissionComplete => {
                self.distance_to_target_m = 0.0;
                self.pursuer_active = false;
                self.pursuer_speed_kmh = 0.0;
                self.phase_elapsed_ms = self.phase_elapsed_ms.saturating_add(dt_ms);
            }
        }
    }

    /// Current Czech HUD objective prompt, if the mission is active.
    pub fn objective_text(&self) -> Option<&'static str> {
        if !self.active {
            return None;
        }
        Some(match self.phase {
            Mise01Phase::BoardTaxi => "Nastup do taxíku (E) — Paulie a Sam potřebují odvoz!",
            Mise01Phase::EscapeMorello => "Setřes Morellovy gangstery a jeď k Salieriho baru!",
            Mise01Phase::ReachSalieriBar => "Gangsteři jsou pryč! Dojeď k Salieriho baru.",
            Mise01Phase::MissionComplete => "MISE SPLNĚNA — Nabídka, která se neodmítá",
        })
    }

    /// Current Czech dialogue/story subtitle line, if the mission is active.
    pub fn subtitle_text(&self) -> Option<&'static str> {
        if !self.active {
            return None;
        }
        Some(match self.phase {
            Mise01Phase::BoardTaxi => "Podzim 1930 — Nabídka, která se neodmítá",
            Mise01Phase::EscapeMorello => "Paulie: Šlápni na to, jedou po nás Morellovi chlapi!",
            Mise01Phase::ReachSalieriBar => "Sam: Dobrá jízda, teď rovně k Salieriho baru!",
            Mise01Phase::MissionComplete => "Don Salieri: Dobrá práce, chlapče. Máš u mě dluh.",
        })
    }

    /// Center-screen Czech mission banner text when applicable.
    pub fn banner_text(&self) -> Option<&'static str> {
        if !self.active {
            return None;
        }
        match self.phase {
            Mise01Phase::MissionComplete => Some("MISE SPLNĚNA"),
            Mise01Phase::EscapeMorello if self.phase_elapsed_ms < CHASE_BANNER_DURATION_MS => {
                Some("PRONÁSLEDOVÁNÍ MORELLOVÝCH GANGSTERŮ")
            }
            _ => None,
        }
    }

    /// World XZ coordinates of the current objective waypoint, if any.
    pub fn objective_world_xz(&self) -> Option<[f32; 2]> {
        if !self.active {
            return None;
        }
        match self.phase {
            Mise01Phase::BoardTaxi => Some(self.taxi_xz),
            Mise01Phase::EscapeMorello | Mise01Phase::ReachSalieriBar => Some(self.salieri_bar_xz),
            Mise01Phase::MissionComplete => None,
        }
    }

    /// World XZ coordinates of Morello's pursuing car when active.
    pub fn pursuer_world_xz(&self) -> Option<[f32; 2]> {
        (self.active && self.pursuer_active).then_some(self.pursuer_xz)
    }

    /// Whether `MISE01` has reached [`Mise01Phase::MissionComplete`].
    pub fn is_complete(&self) -> bool {
        self.active && self.phase == Mise01Phase::MissionComplete
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_mise01_mission_stays_inactive() {
        let mut state = Mise01MissionState::for_mission("freeride", [10.0, 0.0, 20.0], 0.0);
        assert!(!state.active);
        assert_eq!(state.objective_text(), None);
        assert_eq!(state.subtitle_text(), None);
        assert_eq!(state.banner_text(), None);
        assert_eq!(state.objective_world_xz(), None);
        assert_eq!(state.pursuer_world_xz(), None);
        assert!(!state.is_complete());

        state.tick(500, [10.0, 0.0, 20.0], 0.0, true, 60.0);
        assert!(!state.active);
        assert_eq!(state.phase, Mise01Phase::BoardTaxi);
        assert_eq!(state.total_elapsed_ms, 0);
    }

    #[test]
    fn mise01_case_insensitive_activation_and_initial_layout() {
        let state = Mise01MissionState::for_mission("MISE01", [10.0, 1.5, 20.0], 0.0);
        assert!(state.active);
        assert_eq!(state.phase, Mise01Phase::BoardTaxi);
        assert_eq!(state.taxi_xz, [10.0, 20.0]);
        assert!((state.salieri_bar_xz[0] - 10.0).abs() < 1e-4);
        assert!((state.salieri_bar_xz[1] - 160.0).abs() < 1e-4);
        assert!(!state.pursuer_active);
        assert_eq!(state.objective_world_xz(), Some([10.0, 20.0]));
        assert_eq!(state.pursuer_world_xz(), None);
        assert_eq!(
            state.objective_text(),
            Some("Nastup do taxíku (E) — Paulie a Sam potřebují odvoz!")
        );
        assert_eq!(
            state.subtitle_text(),
            Some("Podzim 1930 — Nabídka, která se neodmítá")
        );
        assert_eq!(state.banner_text(), None);
    }

    #[test]
    fn full_progression_board_escape_reach_bar_complete() {
        let mut state = Mise01MissionState::for_mission("mise01", [0.0, 0.0, 0.0], 0.0);

        // On foot approaching taxi.
        state.tick(100, [3.0, 0.0, 4.0], 0.0, false, 0.0);
        assert_eq!(state.phase, Mise01Phase::BoardTaxi);
        assert!((state.distance_to_target_m - 5.0).abs() < 1e-4);
        assert_eq!(state.phase_elapsed_ms, 100);
        assert_eq!(state.total_elapsed_ms, 100);

        // Board taxi facing +Z (yaw = 0.0) at (0, 0, 10).
        state.tick(16, [0.0, 0.0, 10.0], 0.0, true, 0.0);
        assert_eq!(state.phase, Mise01Phase::EscapeMorello);
        assert!(state.pursuer_active);
        assert_eq!(state.phase_elapsed_ms, 0);
        assert!((state.salieri_bar_xz[0] - 0.0).abs() < 1e-4);
        assert!((state.salieri_bar_xz[1] - 145.0).abs() < 1e-4);
        assert!((state.pursuer_xz[0] - 0.0).abs() < 1e-4);
        assert!((state.pursuer_xz[1] - (-16.0)).abs() < 1e-4);
        assert!(state.pursuer_yaw.is_finite());
        assert!(state.pursuer_yaw.abs() < 1e-4);
        assert!((state.pursuer_speed_kmh - 34.0).abs() < 1e-4);
        assert_eq!(state.objective_world_xz(), Some(state.salieri_bar_xz));
        assert_eq!(state.pursuer_world_xz(), Some(state.pursuer_xz));
        assert_eq!(
            state.objective_text(),
            Some("Setřes Morellovy gangstery a jeď k Salieriho baru!")
        );
        assert_eq!(
            state.subtitle_text(),
            Some("Paulie: Šlápni na to, jedou po nás Morellovi chlapi!")
        );
        assert_eq!(
            state.banner_text(),
            Some("PRONÁSLEDOVÁNÍ MORELLOVÝCH GANGSTERŮ")
        );

        // Drive fast (54 km/h = 15 m/s) along +Z; pursuer is capped at min(54*0.85, 42) = 42 km/h.
        let mut z = 10.0_f32;
        for _ in 0..4 {
            z += 15.0 * 0.5;
            state.tick(500, [0.0, 0.0, z], 0.0, true, 54.0);
        }
        assert_eq!(state.phase, Mise01Phase::EscapeMorello);
        assert!(state.escape_progress > 0.85 && state.escape_progress < 1.0);
        assert!((state.pursuer_speed_kmh - 42.0).abs() < 1e-4);
        assert!(state.pursuer_xz[1] > -16.0 && state.pursuer_xz[1] < z);
        assert!(state.pursuer_yaw.is_finite());
        assert!(state.pursuer_yaw.abs() < 1e-4);

        // One more 500ms tick pushes escape_progress >= 1.0 -> ReachSalieriBar.
        z += 15.0 * 0.5;
        state.tick(500, [0.0, 0.0, z], 0.0, true, 54.0);
        assert_eq!(state.phase, Mise01Phase::ReachSalieriBar);
        assert!(!state.pursuer_active);
        assert_eq!(state.pursuer_world_xz(), None);
        assert_eq!(state.objective_world_xz(), Some(state.salieri_bar_xz));
        assert_eq!(
            state.objective_text(),
            Some("Gangsteři jsou pryč! Dojeď k Salieriho baru.")
        );
        assert_eq!(
            state.subtitle_text(),
            Some("Sam: Dobrá jízda, teď rovně k Salieriho baru!")
        );
        assert_eq!(state.banner_text(), None);

        // Approach Salieri's Bar within 24m (bar is at z = 145).
        state.tick(50, [0.0, 0.0, 125.0], 0.0, true, 40.0);
        assert_eq!(state.phase, Mise01Phase::MissionComplete);
        assert!(state.is_complete());
        assert_eq!(state.distance_to_target_m, 0.0);
        assert!(!state.pursuer_active);
        assert_eq!(state.objective_world_xz(), None);
        assert_eq!(
            state.objective_text(),
            Some("MISE SPLNĚNA — Nabídka, která se neodmítá")
        );
        assert_eq!(
            state.subtitle_text(),
            Some("Don Salieri: Dobrá práce, chlapče. Máš u mě dluh.")
        );
        assert_eq!(state.banner_text(), Some("MISE SPLNĚNA"));

        // MissionComplete accumulates phase_elapsed_ms cleanly.
        state.tick(250, [0.0, 0.0, 125.0], 0.0, true, 0.0);
        assert_eq!(state.phase_elapsed_ms, 250);
        assert!(state.is_complete());
    }

    #[test]
    fn reaching_salieri_bar_during_chase_completes_mission_directly() {
        let mut state = Mise01MissionState::for_mission("mise01", [0.0, 0.0, 0.0], 0.0);
        state.tick(16, [0.0, 0.0, 0.0], 0.0, true, 0.0);
        assert_eq!(state.phase, Mise01Phase::EscapeMorello);

        // Banner expires after 2500ms if still in EscapeMorello while stationary.
        state.tick(2500, [0.0, 0.0, 0.0], 0.0, true, 0.0);
        assert_eq!(state.phase, Mise01Phase::EscapeMorello);
        assert_eq!(state.banner_text(), None);

        // Reaching within 24m of salieri_bar_xz (0, 135) transitions straight to MissionComplete.
        state.tick(16, [0.0, 0.0, 120.0], 0.0, true, 30.0);
        assert_eq!(state.phase, Mise01Phase::MissionComplete);
        assert!(state.is_complete());
        assert!(!state.pursuer_active);
        assert_eq!(state.banner_text(), Some("MISE SPLNĚNA"));
    }

    #[test]
    fn pursuer_yaw_points_toward_tommy_on_angled_chase() {
        let mut state = Mise01MissionState::for_mission("mise01", [0.0, 0.0, 0.0], 0.0);
        // Board facing +Z -> pursuer spawns at (0, -26).
        state.tick(16, [0.0, 0.0, 0.0], 0.0, true, 0.0);
        assert_eq!(state.phase, Mise01Phase::EscapeMorello);
        assert!(state.pursuer_yaw.is_finite());
        assert!(state.pursuer_yaw.abs() < 1e-4);

        // Tommy turns east to (26, 0, -26): vector from pursuer (0, -26) to Tommy is (+26, 0),
        // so yaw should point toward +X (+PI/2).
        state.tick(
            16,
            [26.0, 0.0, -26.0],
            std::f32::consts::FRAC_PI_2,
            true,
            10.0,
        );
        assert!(state.pursuer_yaw.is_finite());
        assert!(
            (state.pursuer_yaw - std::f32::consts::FRAC_PI_2).abs() < 1e-4,
            "expected pursuer_yaw ~ FRAC_PI_2, got {}",
            state.pursuer_yaw
        );
    }
}
