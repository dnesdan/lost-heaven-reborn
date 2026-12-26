//! Freeride taxi economy, passenger pickup/dropoff loop, and Lost Heaven
//! police fine / escalation gameplay.
//!
//! Pure `#![forbid(unsafe_code)]` gameplay module with zero external crate
//! dependencies.

#![forbid(unsafe_code)]

use crate::session_hud_overlay::PoliceAlertKind;

/// Default starting cash in US dollars.
pub const DEFAULT_STARTING_CASH_USD: i32 = 500;
/// Payout in US dollars for each completed taxi fare.
pub const TAXI_FARE_PAYOUT_USD: i32 = 200;
/// Traffic speeding fine in US dollars.
pub const SPEEDING_FINE_USD: i32 = 20;
/// Cooldown (milliseconds) after paying a speeding fine before another can trigger.
pub const POLICE_FINE_COOLDOWN_MS: u32 = 4000;

/// Distance ahead (meters) for the initial taxi passenger pickup waypoint.
pub const INITIAL_PICKUP_DISTANCE_M: f32 = 85.0;
/// Distance ahead (meters) for a dropoff destination waypoint.
pub const DROPOFF_DISTANCE_M: f32 = 110.0;
/// Distance ahead (meters) for subsequent passenger pickup waypoints.
pub const NEXT_PICKUP_DISTANCE_M: f32 = 95.0;
/// Arrival radius (meters) for picking up a waiting passenger.
pub const PICKUP_RADIUS_M: f32 = 16.0;
/// Arrival radius (meters) for completing a passenger dropoff.
pub const DROPOFF_RADIUS_M: f32 = 18.0;

/// Current phase of the Freeride taxi fare loop.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TaxiFarePhase {
    #[default]
    Idle,
    PickupPassenger,
    DropoffPassenger,
}

/// Persistent Freeride economy, taxi fare, and police fine state.
#[derive(Clone, Debug, PartialEq)]
pub struct FreerideEconomyState {
    pub active: bool,
    pub cash_usd: i32,
    pub fares_completed: u32,
    pub fines_paid: u32,
    pub taxi_phase: TaxiFarePhase,
    pub waypoint_xz: [f32; 2],
    pub distance_to_waypoint_m: f32,
    pub fare_index: u32,
    pub police_fine_cooldown_ms: u32,
    pub toast: Option<(String, u32)>,
}

impl Default for FreerideEconomyState {
    fn default() -> Self {
        Self {
            active: false,
            cash_usd: DEFAULT_STARTING_CASH_USD,
            fares_completed: 0,
            fines_paid: 0,
            taxi_phase: TaxiFarePhase::Idle,
            waypoint_xz: [0.0, 0.0],
            distance_to_waypoint_m: 0.0,
            fare_index: 0,
            police_fine_cooldown_ms: 0,
            toast: None,
        }
    }
}

/// Per-tick event summary returned by [`FreerideEconomyState::tick`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FreerideTickOutput {
    pub passenger_picked_up: bool,
    pub fare_completed: bool,
    pub fine_paid: bool,
    pub escalated_to_wanted: bool,
}

fn project_waypoint_xz(origin_xz: [f32; 2], yaw_rad: f32, distance_m: f32) -> [f32; 2] {
    let ox = if origin_xz[0].is_finite() {
        origin_xz[0]
    } else {
        0.0
    };
    let oz = if origin_xz[1].is_finite() {
        origin_xz[1]
    } else {
        0.0
    };
    let yaw = if yaw_rad.is_finite() { yaw_rad } else { 0.0 };
    let dist = if distance_m.is_finite() {
        distance_m
    } else {
        0.0
    };
    [ox + yaw.sin() * dist, oz + yaw.cos() * dist]
}

fn distance_xz(a: [f32; 2], b: [f32; 2]) -> f32 {
    if !a[0].is_finite() || !a[1].is_finite() || !b[0].is_finite() || !b[1].is_finite() {
        return f32::INFINITY;
    }
    (b[0] - a[0]).hypot(b[1] - a[1])
}

impl FreerideEconomyState {
    /// Construct initial Freeride economy state for a loaded mission.
    ///
    /// Activates the taxi fare loop when `mission_name` starts with `"free"`
    /// (case-insensitive) and spawns the first pickup waypoint ~85 m ahead of
    /// `start_xz` along `start_yaw`.
    pub fn for_mission(mission_name: &str, start_xz: [f32; 2], start_yaw: f32) -> Self {
        let active = mission_name.to_ascii_lowercase().starts_with("free");
        if !active {
            return Self::default();
        }
        let waypoint_xz = project_waypoint_xz(start_xz, start_yaw, INITIAL_PICKUP_DISTANCE_M);
        let distance_to_waypoint_m = distance_xz(start_xz, waypoint_xz);
        Self {
            active: true,
            cash_usd: DEFAULT_STARTING_CASH_USD,
            fares_completed: 0,
            fines_paid: 0,
            taxi_phase: TaxiFarePhase::PickupPassenger,
            waypoint_xz,
            distance_to_waypoint_m,
            fare_index: 0,
            police_fine_cooldown_ms: 0,
            toast: None,
        }
    }

    /// Active Czech economy/police status toast, if its timer has not expired.
    pub fn active_toast(&self) -> Option<&str> {
        self.toast
            .as_ref()
            .and_then(|(msg, remaining_ms)| (*remaining_ms > 0).then_some(msg.as_str()))
    }

    /// Set a transient localized Czech economy/police status toast for `duration_ms`.
    pub fn set_toast(&mut self, msg: impl Into<String>, duration_ms: u32) {
        if duration_ms == 0 {
            self.toast = None;
        } else {
            self.toast = Some((msg.into(), duration_ms));
        }
    }

    /// Apply a fine event emitted by [`crate::police_pursuit::PolicePursuitState`]
    /// without double-charging through the legacy inline police rules.
    pub fn record_police_fine(&mut self, fine_deducted_usd: i32, toast: Option<&str>) {
        let deduction = fine_deducted_usd.max(0);
        self.cash_usd = (self.cash_usd - deduction).max(0);
        self.fines_paid = self.fines_paid.saturating_add(1);
        self.police_fine_cooldown_ms = POLICE_FINE_COOLDOWN_MS;
        self.set_toast(toast.unwrap_or("Pokuta zaplacena (-$20)"), 2800);
    }

    /// Localized Czech objective banner text for the active taxi fare phase.
    pub fn objective_text(&self) -> Option<&'static str> {
        if !self.active {
            return None;
        }
        match self.taxi_phase {
            TaxiFarePhase::Idle => None,
            TaxiFarePhase::PickupPassenger => Some("Vyzvedni pasažéra (zlatý bod na radaru)"),
            TaxiFarePhase::DropoffPassenger => Some("Odvez pasažéra k cíli"),
        }
    }

    /// World-space `[x, z]` coordinates of the active taxi objective waypoint.
    pub fn objective_waypoint_xz(&self) -> Option<[f32; 2]> {
        if !self.active || self.taxi_phase == TaxiFarePhase::Idle {
            return None;
        }
        Some(self.waypoint_xz)
    }

    /// Evaluate Lost Heaven police fine payment and Wanted escalation.
    ///
    /// Runs in both Freeride and story missions.
    pub fn tick_police_fines_and_escalation(
        &mut self,
        speed_kmh: f32,
        shot_fired: bool,
        police_alert: &mut PoliceAlertKind,
        police_progress: &mut f32,
        output: &mut FreerideTickOutput,
    ) {
        let speed = if speed_kmh.is_finite() {
            speed_kmh.abs()
        } else {
            0.0
        };
        let progress = if police_progress.is_finite() {
            *police_progress
        } else {
            0.0
        };

        if *police_alert == PoliceAlertKind::Speeding {
            if speed < 5.0 && progress >= 0.30 && self.police_fine_cooldown_ms == 0 {
                self.cash_usd = (self.cash_usd - SPEEDING_FINE_USD).max(0);
                self.fines_paid = self.fines_paid.saturating_add(1);
                *police_alert = PoliceAlertKind::None;
                *police_progress = 0.0;
                self.police_fine_cooldown_ms = POLICE_FINE_COOLDOWN_MS;
                self.toast = Some(("Pokuta zaplacena (-$20)".to_string(), 2600));
                output.fine_paid = true;
            } else if progress >= 0.95 {
                *police_alert = PoliceAlertKind::Wanted;
                output.escalated_to_wanted = true;
                self.toast = Some(("POLICIE: HLEDANÝ!".to_string(), 2800));
            }
        }

        if shot_fired {
            if *police_alert != PoliceAlertKind::Wanted {
                output.escalated_to_wanted = true;
            }
            *police_alert = PoliceAlertKind::Wanted;
            let current_progress = if police_progress.is_finite() {
                *police_progress
            } else {
                0.0
            };
            *police_progress = current_progress.max(0.75);
        }
    }

    /// Advance Freeride economy timers and the taxi passenger pickup/dropoff loop
    /// without invoking legacy inline police fine deductions (used when
    /// [`crate::police_pursuit::PolicePursuitState`] is the sole police authority).
    pub fn tick_taxi_only(
        &mut self,
        dt_ms: u32,
        player_xz: [f32; 2],
        player_yaw: f32,
        in_car: bool,
    ) -> FreerideTickOutput {
        let mut output = FreerideTickOutput::default();

        // Decay toast and police fine cooldown.
        if let Some((_, remaining)) = &mut self.toast {
            *remaining = remaining.saturating_sub(dt_ms);
            if *remaining == 0 {
                self.toast = None;
            }
        }
        self.police_fine_cooldown_ms = self.police_fine_cooldown_ms.saturating_sub(dt_ms);

        self.tick_taxi_loop(player_xz, player_yaw, in_car, &mut output);
        output
    }

    fn tick_taxi_loop(
        &mut self,
        player_xz: [f32; 2],
        player_yaw: f32,
        in_car: bool,
        output: &mut FreerideTickOutput,
    ) {
        if !self.active {
            return;
        }

        if in_car {
            match self.taxi_phase {
                TaxiFarePhase::Idle => {
                    self.waypoint_xz =
                        project_waypoint_xz(player_xz, player_yaw, INITIAL_PICKUP_DISTANCE_M);
                    self.distance_to_waypoint_m = distance_xz(player_xz, self.waypoint_xz);
                    self.taxi_phase = TaxiFarePhase::PickupPassenger;
                }
                TaxiFarePhase::PickupPassenger => {
                    self.distance_to_waypoint_m = distance_xz(player_xz, self.waypoint_xz);
                    if self.distance_to_waypoint_m <= PICKUP_RADIUS_M {
                        let dropoff_yaw = player_yaw + 0.35 * (self.fare_index as f32);
                        self.waypoint_xz =
                            project_waypoint_xz(player_xz, dropoff_yaw, DROPOFF_DISTANCE_M);
                        self.distance_to_waypoint_m = distance_xz(player_xz, self.waypoint_xz);
                        self.taxi_phase = TaxiFarePhase::DropoffPassenger;
                        self.toast =
                            Some(("Pasažér nastoupil! Odvez ho k cíli.".to_string(), 3000));
                        output.passenger_picked_up = true;
                    }
                }
                TaxiFarePhase::DropoffPassenger => {
                    self.distance_to_waypoint_m = distance_xz(player_xz, self.waypoint_xz);
                    if self.distance_to_waypoint_m <= DROPOFF_RADIUS_M {
                        self.cash_usd = self.cash_usd.saturating_add(TAXI_FARE_PAYOUT_USD);
                        self.fares_completed = self.fares_completed.saturating_add(1);
                        self.fare_index = self.fare_index.saturating_add(1);
                        self.waypoint_xz =
                            project_waypoint_xz(player_xz, player_yaw, NEXT_PICKUP_DISTANCE_M);
                        self.distance_to_waypoint_m = distance_xz(player_xz, self.waypoint_xz);
                        self.taxi_phase = TaxiFarePhase::PickupPassenger;
                        self.toast = Some(("Jízdné vyplaceno (+$200)!".to_string(), 3000));
                        output.fare_completed = true;
                    }
                }
            }
        } else if self.taxi_phase != TaxiFarePhase::Idle {
            self.distance_to_waypoint_m = distance_xz(player_xz, self.waypoint_xz);
        }
    }

    /// Advance Freeride economy timers, police fine/escalation rules, and the
    /// taxi passenger pickup/dropoff loop for one frame tick.
    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        dt_ms: u32,
        player_xz: [f32; 2],
        player_yaw: f32,
        in_car: bool,
        speed_kmh: f32,
        shot_fired: bool,
        police_alert: &mut PoliceAlertKind,
        police_progress: &mut f32,
    ) -> FreerideTickOutput {
        let mut output = FreerideTickOutput::default();

        // Decay toast and police fine cooldown.
        if let Some((_, remaining)) = &mut self.toast {
            *remaining = remaining.saturating_sub(dt_ms);
            if *remaining == 0 {
                self.toast = None;
            }
        }
        self.police_fine_cooldown_ms = self.police_fine_cooldown_ms.saturating_sub(dt_ms);

        // Legacy police fine/escalation hook retained for standalone `FreerideEconomyState`
        // callers; live gameplay uses [`Self::tick_taxi_only`] with `PolicePursuitState`.
        self.tick_police_fines_and_escalation(
            speed_kmh,
            shot_fired,
            police_alert,
            police_progress,
            &mut output,
        );

        self.tick_taxi_loop(player_xz, player_yaw, in_car, &mut output);
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn for_mission_activates_only_on_free_prefix() {
        let story = FreerideEconomyState::for_mission("mise01", [10.0, 20.0], 0.0);
        assert!(!story.active);
        assert_eq!(story.cash_usd, 500);
        assert_eq!(story.taxi_phase, TaxiFarePhase::Idle);
        assert_eq!(story.objective_text(), None);
        assert_eq!(story.objective_waypoint_xz(), None);

        let freeride = FreerideEconomyState::for_mission("FreeItaly", [10.0, 20.0], 0.0);
        assert!(freeride.active);
        assert_eq!(freeride.cash_usd, 500);
        assert_eq!(freeride.taxi_phase, TaxiFarePhase::PickupPassenger);
        assert!((freeride.waypoint_xz[0] - 10.0).abs() < 1e-4);
        assert!((freeride.waypoint_xz[1] - 105.0).abs() < 1e-4);
        assert_eq!(
            freeride.objective_text(),
            Some("Vyzvedni pasažéra (zlatý bod na radaru)")
        );
        assert_eq!(freeride.objective_waypoint_xz(), Some(freeride.waypoint_xz));
    }

    #[test]
    fn taxi_pickup_and_dropoff_cycle_pays_fare_and_advances() {
        let mut eco = FreerideEconomyState::for_mission("free_day", [0.0, 0.0], 0.0);
        let mut alert = PoliceAlertKind::None;
        let mut progress = 0.0;

        // Drive to pickup waypoint (~[0, 85]).
        let pickup_pos = eco.waypoint_xz;
        let out_pick = eco.tick(
            16,
            [pickup_pos[0], pickup_pos[1] - 10.0], // 10m <= 16m
            0.0,
            true,
            15.0,
            false,
            &mut alert,
            &mut progress,
        );
        assert!(out_pick.passenger_picked_up);
        assert!(!out_pick.fare_completed);
        assert_eq!(eco.taxi_phase, TaxiFarePhase::DropoffPassenger);
        assert_eq!(eco.objective_text(), Some("Odvez pasažéra k cíli"));
        assert_eq!(
            eco.active_toast(),
            Some("Pasažér nastoupil! Odvez ho k cíli.")
        );

        // Dropoff waypoint should be 110m ahead of pickup arrival position.
        let dropoff_pos = eco.waypoint_xz;
        assert!((dropoff_pos[1] - (pickup_pos[1] - 10.0 + 110.0)).abs() < 1e-3);

        // On foot at dropoff does not complete fare.
        let out_foot = eco.tick(
            16,
            dropoff_pos,
            0.0,
            false,
            0.0,
            false,
            &mut alert,
            &mut progress,
        );
        assert!(!out_foot.fare_completed);
        assert_eq!(eco.cash_usd, 500);

        // In car within 18m completes fare (+$200) and spawns next pickup 95m ahead.
        let out_drop = eco.tick(
            16,
            [dropoff_pos[0], dropoff_pos[1] - 15.0],
            0.0,
            true,
            10.0,
            false,
            &mut alert,
            &mut progress,
        );
        assert!(out_drop.fare_completed);
        assert_eq!(eco.cash_usd, 700);
        assert_eq!(eco.fares_completed, 1);
        assert_eq!(eco.fare_index, 1);
        assert_eq!(eco.taxi_phase, TaxiFarePhase::PickupPassenger);
        assert_eq!(eco.active_toast(), Some("Jízdné vyplaceno (+$200)!"));
        assert!((eco.distance_to_waypoint_m - 95.0).abs() < 1e-3);
    }

    #[test]
    fn police_fine_payment_and_cooldown_work_in_story_and_freeride() {
        let mut story = FreerideEconomyState::for_mission("mise02", [0.0, 0.0], 0.0);
        assert!(!story.active);

        let mut alert = PoliceAlertKind::Speeding;
        let mut progress = 0.45;

        // Stopped (< 5 km/h) with progress >= 0.30 pays $20 fine.
        let out = story.tick(
            16,
            [0.0, 0.0],
            0.0,
            true,
            2.0,
            false,
            &mut alert,
            &mut progress,
        );
        assert!(out.fine_paid);
        assert!(!out.escalated_to_wanted);
        assert_eq!(story.cash_usd, 480);
        assert_eq!(story.fines_paid, 1);
        assert_eq!(alert, PoliceAlertKind::None);
        assert_eq!(progress, 0.0);
        assert_eq!(story.police_fine_cooldown_ms, POLICE_FINE_COOLDOWN_MS);
        assert_eq!(story.active_toast(), Some("Pokuta zaplacena (-$20)"));

        // Second speeding stop during cooldown does not double-charge.
        alert = PoliceAlertKind::Speeding;
        progress = 0.50;
        let out_cd = story.tick(
            1000,
            [0.0, 0.0],
            0.0,
            true,
            0.0,
            false,
            &mut alert,
            &mut progress,
        );
        assert!(!out_cd.fine_paid);
        assert_eq!(story.cash_usd, 480);
        assert_eq!(story.fines_paid, 1);
    }

    #[test]
    fn police_escalates_on_high_progress_or_gunfire() {
        let mut eco = FreerideEconomyState::default();
        let mut alert = PoliceAlertKind::Speeding;
        let mut progress = 0.96;

        // Moving fast at >= 0.95 escalates Speeding -> Wanted.
        let out_esc = eco.tick(
            16,
            [0.0, 0.0],
            0.0,
            true,
            80.0,
            false,
            &mut alert,
            &mut progress,
        );
        assert!(out_esc.escalated_to_wanted);
        assert_eq!(alert, PoliceAlertKind::Wanted);
        assert_eq!(eco.active_toast(), Some("POLICIE: HLEDANÝ!"));

        // Firing a weapon escalates None -> Wanted with progress >= 0.75.
        alert = PoliceAlertKind::None;
        progress = 0.1;
        let out_shot = eco.tick(
            16,
            [0.0, 0.0],
            0.0,
            false,
            0.0,
            true,
            &mut alert,
            &mut progress,
        );
        assert!(out_shot.escalated_to_wanted);
        assert_eq!(alert, PoliceAlertKind::Wanted);
        assert!((progress - 0.75).abs() < 1e-6);
    }

    #[test]
    fn idle_freeride_transitions_to_pickup_when_entering_car() {
        let mut eco = FreerideEconomyState {
            active: true,
            taxi_phase: TaxiFarePhase::Idle,
            ..FreerideEconomyState::default()
        };
        let mut alert = PoliceAlertKind::None;
        let mut progress = 0.0;

        let _ = eco.tick(
            16,
            [20.0, 30.0],
            std::f32::consts::FRAC_PI_2,
            true,
            0.0,
            false,
            &mut alert,
            &mut progress,
        );
        assert_eq!(eco.taxi_phase, TaxiFarePhase::PickupPassenger);
        assert!((eco.waypoint_xz[0] - 105.0).abs() < 1e-3);
        assert!((eco.waypoint_xz[1] - 30.0).abs() < 1e-3);
    }
}
