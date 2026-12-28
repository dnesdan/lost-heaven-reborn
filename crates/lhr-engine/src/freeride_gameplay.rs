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

/// Maximum vehicle speed (km/h) allowed to board or alight a taxi passenger.
pub const TAXI_BOARD_MAX_SPEED_KMH: f32 = 8.0;
/// Minimum speed bonus in USD when delivering a passenger before the timer expires.
pub const TAXI_SPEED_BONUS_MIN_USD: i32 = 50;
/// Maximum speed bonus in USD for a rapid fare delivery.
pub const TAXI_SPEED_BONUS_MAX_USD: i32 = 150;
/// Minimum fare countdown timer budget (milliseconds).
pub const TAXI_FARE_TIMER_MIN_MS: u32 = 45_000;
/// Maximum fare countdown timer budget (milliseconds).
pub const TAXI_FARE_TIMER_MAX_MS: u32 = 180_000;
/// Localized Czech hint when trying to run Freeride taxi fares outside a taxi.
pub const TAXI_NEED_CAB_HINT: &str = "Pro rozvoz pasažérů nastup do taxíku!";
/// Localized Czech hint when inside the pickup/dropoff zone above 8 km/h.
pub const TAXI_SLOW_DOWN_HINT: &str = "Zpomal pod 8 km/h pro nástup/výstup pasažéra.";

/// Authentic Lost Heaven city district landmark used by the Freeride taxi fare loop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LostHeavenDistrictLandmark {
    pub id: &'static str,
    pub czech_name: &'static str,
    /// Authentic world-space `[x, y, z]` curbside waypoint in Lost Heaven.
    pub pos: [f32; 3],
}

impl LostHeavenDistrictLandmark {
    /// Horizontal `[x, z]` coordinates of this district landmark.
    pub const fn xz(self) -> [f32; 2] {
        [self.pos[0], self.pos[2]]
    }
}

/// Little Italy curbside anchor (near Salieri's Bar).
pub const LITTLE_ITALY: LostHeavenDistrictLandmark = LostHeavenDistrictLandmark {
    id: "LITTLE_ITALY",
    czech_name: "Malá Itálie",
    pos: [-1783.0, -5.5, 20.0],
};
/// Central Island plaza anchor.
pub const CENTRAL_ISLAND: LostHeavenDistrictLandmark = LostHeavenDistrictLandmark {
    id: "CENTRAL_ISLAND",
    czech_name: "Centrální ostrov",
    pos: [-980.0, -5.0, -100.0],
};
/// Chinatown northern avenue anchor.
pub const CHINATOWN: LostHeavenDistrictLandmark = LostHeavenDistrictLandmark {
    id: "CHINATOWN",
    czech_name: "Čínská čtvrť",
    pos: [-1480.0, -5.0, 380.0],
};
/// Hoboken cinema & boulevard anchor.
pub const HOBOKEN: LostHeavenDistrictLandmark = LostHeavenDistrictLandmark {
    id: "HOBOKEN",
    czech_name: "Hoboken",
    pos: [-158.0, 8.0, -45.0],
};
/// Works Quarter industrial/harbor anchor.
pub const WORKS_QUARTER: LostHeavenDistrictLandmark = LostHeavenDistrictLandmark {
    id: "WORKS_QUARTER",
    czech_name: "Dělnická čtvrť",
    pos: [-1783.7, -4.9, -212.4],
};
/// Oakwood residential east avenue anchor.
pub const OAKWOOD: LostHeavenDistrictLandmark = LostHeavenDistrictLandmark {
    id: "OAKWOOD",
    czech_name: "Oakwood",
    pos: [490.0, 6.0, 14.0],
};
/// New Ark hospital & hillside boulevard anchor.
pub const NEW_ARK: LostHeavenDistrictLandmark = LostHeavenDistrictLandmark {
    id: "NEW_ARK",
    czech_name: "New Ark",
    pos: [-345.0, 14.0, 170.0],
};
/// Downtown financial district anchor.
pub const DOWNTOWN: LostHeavenDistrictLandmark = LostHeavenDistrictLandmark {
    id: "DOWNTOWN",
    czech_name: "Downtown",
    pos: [-415.0, 4.0, -215.0],
};

/// Ordered catalog of all 8 authentic Lost Heaven taxi districts.
pub const LOST_HEAVEN_DISTRICTS: [LostHeavenDistrictLandmark; 8] = [
    LITTLE_ITALY,
    CENTRAL_ISLAND,
    CHINATOWN,
    HOBOKEN,
    WORKS_QUARTER,
    OAKWOOD,
    NEW_ARK,
    DOWNTOWN,
];

/// Rich per-tick event returned by [`FreerideEconomyState::tick_taxi_loop_authentic`],
/// exposing explicit 3D passenger NPC spawn/board/alight coordinates, speed bonus,
/// countdown timer, and Czech driver hints.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TaxiTickEvent {
    pub passenger_spawned_pos: Option<[f32; 3]>,
    pub passenger_boarded_pos: Option<[f32; 3]>,
    pub passenger_alighted_pos: Option<[f32; 3]>,
    pub passenger_picked_up: bool,
    pub fare_completed: bool,
    pub base_fare_usd: i32,
    pub speed_bonus_usd: i32,
    pub total_payout_usd: i32,
    pub fare_timer_remaining_ms: u32,
    pub target_district_name: Option<&'static str>,
    pub hint: Option<&'static str>,
}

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
    /// Index into [`LOST_HEAVEN_DISTRICTS`] of the active authentic taxi district.
    pub current_district_index: Option<usize>,
    /// Full 3D `[x, y, z]` world coordinates of the active taxi pickup/dropoff landmark.
    pub waypoint_pos: [f32; 3],
    /// Remaining fare countdown timer in milliseconds during [`TaxiFarePhase::DropoffPassenger`].
    pub fare_timer_remaining_ms: u32,
    /// Initial fare countdown timer budget (ms) for computing speed bonus (`+$50..+$150`).
    pub fare_timer_total_ms: u32,
    /// World-space 3D position of the currently visible waiting/alighting taxi passenger NPC.
    pub passenger_npc_pos: Option<[f32; 3]>,
    /// `true` once authentic Lost Heaven district waypoints have been initialized.
    pub authentic_taxi_initialized: bool,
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
            current_district_index: None,
            waypoint_pos: [0.0, 0.0, 0.0],
            fare_timer_remaining_ms: 0,
            fare_timer_total_ms: 0,
            passenger_npc_pos: None,
            authentic_taxi_initialized: false,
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
            current_district_index: None,
            waypoint_pos: [waypoint_xz[0], 0.0, waypoint_xz[1]],
            fare_timer_remaining_ms: 0,
            fare_timer_total_ms: 0,
            passenger_npc_pos: None,
            authentic_taxi_initialized: false,
        }
    }

    /// Returns the currently targeted [`LostHeavenDistrictLandmark`] when authentic
    /// district taxi routing is active.
    pub fn current_district(&self) -> Option<LostHeavenDistrictLandmark> {
        self.current_district_index
            .and_then(|idx| LOST_HEAVEN_DISTRICTS.get(idx).copied())
    }

    /// Detailed localized Czech objective banner including the target Lost Heaven
    /// district name when authentic taxi routing is active.
    pub fn objective_text_detailed(&self) -> Option<String> {
        if !self.active {
            return None;
        }
        let district = self.current_district().map(|d| d.czech_name);
        match (self.taxi_phase, district) {
            (TaxiFarePhase::Idle, _) => None,
            (TaxiFarePhase::PickupPassenger, Some(name)) => {
                Some(format!("Vyzvedni pasažéra — {name}"))
            }
            (TaxiFarePhase::DropoffPassenger, Some(name)) => {
                Some(format!("Odvez pasažéra do čtvrti {name}"))
            }
            (TaxiFarePhase::PickupPassenger, None) => {
                Some("Vyzvedni pasažéra (zlatý bod na radaru)".to_string())
            }
            (TaxiFarePhase::DropoffPassenger, None) => Some("Odvez pasažéra k cíli".to_string()),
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

    fn pick_pickup_district_index(
        player_xz: [f32; 2],
        exclude_idx: Option<usize>,
        fare_index: u32,
    ) -> usize {
        let mut best: Option<(usize, f32)> = None;
        for (idx, district) in LOST_HEAVEN_DISTRICTS.iter().enumerate() {
            if Some(idx) == exclude_idx {
                continue;
            }
            let d = distance_xz(player_xz, district.xz());
            if !d.is_finite() || d < 25.0 {
                continue;
            }
            if best.is_none_or(|(_, best_d)| d < best_d) {
                best = Some((idx, d));
            }
        }
        if let Some((idx, _)) = best {
            return idx;
        }
        let count = LOST_HEAVEN_DISTRICTS.len();
        let fallback = (fare_index as usize) % count;
        if Some(fallback) == exclude_idx {
            (fallback + 1) % count
        } else {
            fallback
        }
    }

    fn pick_dropoff_district_index(pickup_idx: usize, fare_index: u32) -> usize {
        let count = LOST_HEAVEN_DISTRICTS.len();
        let stride = 1 + ((fare_index as usize) % (count - 1));
        (pickup_idx + stride) % count
    }

    fn compute_fare_timer_ms(from_xz: [f32; 2], to_xz: [f32; 2]) -> u32 {
        let dist_m = distance_xz(from_xz, to_xz);
        if !dist_m.is_finite() {
            return TAXI_FARE_TIMER_MIN_MS;
        }
        // ~11 m/s (~40 km/h) expected urban taxi pace plus generous margin.
        let raw_ms = ((dist_m / 11.0) * 1000.0).round() as u32;
        raw_ms.clamp(TAXI_FARE_TIMER_MIN_MS, TAXI_FARE_TIMER_MAX_MS)
    }

    fn compute_speed_bonus_usd(remaining_ms: u32, total_ms: u32) -> i32 {
        if remaining_ms == 0 || total_ms == 0 {
            return 0;
        }
        let ratio = (remaining_ms as f32 / total_ms as f32).clamp(0.0, 1.0);
        let span = (TAXI_SPEED_BONUS_MAX_USD - TAXI_SPEED_BONUS_MIN_USD) as f32;
        (TAXI_SPEED_BONUS_MIN_USD + (span * ratio).round() as i32)
            .clamp(TAXI_SPEED_BONUS_MIN_USD, TAXI_SPEED_BONUS_MAX_USD)
    }

    /// Authentic Freeride taxi fare loop using real Lost Heaven district landmarks.
    ///
    /// - Requires driving a taxi (`in_taxi == true`, returning a Czech hint otherwise).
    /// - Requires slowing/stopping (`speed_kmh <= 8.0`) within the pickup or dropoff
    ///   zone before the passenger boards or alights.
    /// - Tracks a fare countdown timer and awards a `+$50..+$150` speed bonus on top
    ///   of the base `$200` fare when arriving before time expires.
    /// - Emits explicit 3D `passenger_spawned_pos`, `passenger_boarded_pos`, and
    ///   `passenger_alighted_pos` coordinates so M61-C can render a visible 3D taxi
    ///   passenger NPC.
    pub fn tick_taxi_loop_authentic(
        &mut self,
        dt_ms: u32,
        player_pos: [f32; 3],
        _player_yaw: f32,
        in_taxi: bool,
        speed_kmh: f32,
    ) -> TaxiTickEvent {
        let mut event = TaxiTickEvent::default();

        // Decay toast and police fine cooldown.
        if let Some((_, remaining)) = &mut self.toast {
            *remaining = remaining.saturating_sub(dt_ms);
            if *remaining == 0 {
                self.toast = None;
            }
        }
        self.police_fine_cooldown_ms = self.police_fine_cooldown_ms.saturating_sub(dt_ms);

        if !self.active {
            return event;
        }

        let player_xz = if player_pos[0].is_finite() && player_pos[2].is_finite() {
            [player_pos[0], player_pos[2]]
        } else {
            [0.0, 0.0]
        };
        let speed = if speed_kmh.is_finite() {
            speed_kmh.abs()
        } else {
            f32::INFINITY
        };

        // Initialize authentic Lost Heaven district waypoint on first authentic tick or Idle.
        if !self.authentic_taxi_initialized || self.taxi_phase == TaxiFarePhase::Idle {
            let pickup_idx = Self::pick_pickup_district_index(
                player_xz,
                self.current_district_index,
                self.fare_index,
            );
            let district = LOST_HEAVEN_DISTRICTS[pickup_idx];
            self.current_district_index = Some(pickup_idx);
            self.waypoint_pos = district.pos;
            self.waypoint_xz = district.xz();
            self.distance_to_waypoint_m = distance_xz(player_xz, self.waypoint_xz);
            self.taxi_phase = TaxiFarePhase::PickupPassenger;
            self.fare_timer_remaining_ms = 0;
            self.fare_timer_total_ms = 0;
            self.passenger_npc_pos = Some(district.pos);
            self.authentic_taxi_initialized = true;
            event.passenger_spawned_pos = Some(district.pos);
        }

        // Tick fare countdown while carrying a passenger.
        if self.taxi_phase == TaxiFarePhase::DropoffPassenger {
            self.fare_timer_remaining_ms = self.fare_timer_remaining_ms.saturating_sub(dt_ms);
        }

        self.distance_to_waypoint_m = distance_xz(player_xz, self.waypoint_xz);
        event.fare_timer_remaining_ms = self.fare_timer_remaining_ms;
        event.target_district_name = self.current_district().map(|d| d.czech_name);

        if !in_taxi {
            event.hint = Some(TAXI_NEED_CAB_HINT);
            return event;
        }

        match self.taxi_phase {
            TaxiFarePhase::Idle => {}
            TaxiFarePhase::PickupPassenger => {
                if self.distance_to_waypoint_m <= PICKUP_RADIUS_M {
                    if speed > TAXI_BOARD_MAX_SPEED_KMH {
                        event.hint = Some(TAXI_SLOW_DOWN_HINT);
                    } else {
                        let pickup_idx = self.current_district_index.unwrap_or(0);
                        let boarded_pos = self.waypoint_pos;
                        let dropoff_idx =
                            Self::pick_dropoff_district_index(pickup_idx, self.fare_index);
                        let dropoff = LOST_HEAVEN_DISTRICTS[dropoff_idx];
                        let timer_ms = Self::compute_fare_timer_ms(player_xz, dropoff.xz());

                        self.current_district_index = Some(dropoff_idx);
                        self.waypoint_pos = dropoff.pos;
                        self.waypoint_xz = dropoff.xz();
                        self.distance_to_waypoint_m = distance_xz(player_xz, self.waypoint_xz);
                        self.taxi_phase = TaxiFarePhase::DropoffPassenger;
                        self.fare_timer_total_ms = timer_ms;
                        self.fare_timer_remaining_ms = timer_ms;
                        self.passenger_npc_pos = None;

                        self.set_toast(
                            format!("Pasažér nastoupil! Cíl: {}.", dropoff.czech_name),
                            3200,
                        );
                        event.passenger_picked_up = true;
                        event.passenger_boarded_pos = Some(boarded_pos);
                        event.fare_timer_remaining_ms = timer_ms;
                        event.target_district_name = Some(dropoff.czech_name);
                    }
                }
            }
            TaxiFarePhase::DropoffPassenger => {
                if self.distance_to_waypoint_m <= DROPOFF_RADIUS_M {
                    if speed > TAXI_BOARD_MAX_SPEED_KMH {
                        event.hint = Some(TAXI_SLOW_DOWN_HINT);
                    } else {
                        let dropoff_idx = self.current_district_index.unwrap_or(0);
                        let alighted_pos = self.waypoint_pos;
                        let speed_bonus = Self::compute_speed_bonus_usd(
                            self.fare_timer_remaining_ms,
                            self.fare_timer_total_ms,
                        );
                        let total_payout = TAXI_FARE_PAYOUT_USD.saturating_add(speed_bonus);

                        self.cash_usd = self.cash_usd.saturating_add(total_payout);
                        self.fares_completed = self.fares_completed.saturating_add(1);
                        self.fare_index = self.fare_index.saturating_add(1);

                        let next_pickup_idx = Self::pick_pickup_district_index(
                            player_xz,
                            Some(dropoff_idx),
                            self.fare_index,
                        );
                        let next_pickup = LOST_HEAVEN_DISTRICTS[next_pickup_idx];
                        self.current_district_index = Some(next_pickup_idx);
                        self.waypoint_pos = next_pickup.pos;
                        self.waypoint_xz = next_pickup.xz();
                        self.distance_to_waypoint_m = distance_xz(player_xz, self.waypoint_xz);
                        self.taxi_phase = TaxiFarePhase::PickupPassenger;
                        self.fare_timer_remaining_ms = 0;
                        self.fare_timer_total_ms = 0;
                        self.passenger_npc_pos = Some(next_pickup.pos);

                        let msg = if speed_bonus > 0 {
                            format!(
                                "Jízdné vyplaceno (+${TAXI_FARE_PAYOUT_USD} + bonus ${speed_bonus})!"
                            )
                        } else {
                            format!("Jízdné vyplaceno (+${TAXI_FARE_PAYOUT_USD})!")
                        };
                        self.set_toast(msg, 3400);

                        event.fare_completed = true;
                        event.base_fare_usd = TAXI_FARE_PAYOUT_USD;
                        event.speed_bonus_usd = speed_bonus;
                        event.total_payout_usd = total_payout;
                        event.passenger_alighted_pos = Some(alighted_pos);
                        event.passenger_spawned_pos = Some(next_pickup.pos);
                        event.fare_timer_remaining_ms = 0;
                        event.target_district_name = Some(next_pickup.czech_name);
                    }
                }
            }
        }

        event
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

    #[test]
    fn authentic_taxi_loop_requires_taxi_stop_speed_real_districts_and_awards_speed_bonus() {
        assert_eq!(LOST_HEAVEN_DISTRICTS.len(), 8);
        assert_eq!(LITTLE_ITALY.czech_name, "Malá Itálie");
        assert_eq!(CENTRAL_ISLAND.czech_name, "Centrální ostrov");
        assert_eq!(CHINATOWN.czech_name, "Čínská čtvrť");
        assert_eq!(HOBOKEN.czech_name, "Hoboken");
        assert_eq!(WORKS_QUARTER.czech_name, "Dělnická čtvrť");
        assert_eq!(OAKWOOD.czech_name, "Oakwood");
        assert_eq!(NEW_ARK.czech_name, "New Ark");
        assert_eq!(DOWNTOWN.czech_name, "Downtown");

        let mut eco = FreerideEconomyState::for_mission("freeride", LITTLE_ITALY.xz(), 0.0);

        // 1. Not driving a taxi -> initializes real Lost Heaven pickup landmark, spawns 3D NPC,
        //    emits Czech hint, and refuses to board even when parked on the pickup spot.
        let ev_no_taxi = eco.tick_taxi_loop_authentic(16, LITTLE_ITALY.pos, 0.0, false, 0.0);
        assert_eq!(ev_no_taxi.hint, Some(TAXI_NEED_CAB_HINT));
        assert!(!ev_no_taxi.passenger_picked_up);
        let pickup_pos = ev_no_taxi
            .passenger_spawned_pos
            .expect("first authentic tick should spawn visible 3D waiting passenger");
        assert!(LOST_HEAVEN_DISTRICTS.iter().any(|d| d.pos == pickup_pos));
        assert_eq!(eco.passenger_npc_pos, Some(pickup_pos));

        let ev_foot_at_pickup = eco.tick_taxi_loop_authentic(16, pickup_pos, 0.0, false, 0.0);
        assert!(!ev_foot_at_pickup.passenger_picked_up);
        assert_eq!(ev_foot_at_pickup.hint, Some(TAXI_NEED_CAB_HINT));

        // 2. Driving a taxi through pickup too fast (> 8 km/h) does NOT board and hints to slow down.
        let ev_fast = eco.tick_taxi_loop_authentic(16, pickup_pos, 0.0, true, 24.0);
        assert!(!ev_fast.passenger_picked_up);
        assert_eq!(ev_fast.hint, Some(TAXI_SLOW_DOWN_HINT));
        assert_eq!(eco.taxi_phase, TaxiFarePhase::PickupPassenger);

        // 3. Slowing to <= 8 km/h boards passenger, returns 3D boarded coords, picks distinct district,
        //    and arms the fare countdown timer.
        let ev_board = eco.tick_taxi_loop_authentic(16, pickup_pos, 0.0, true, 6.5);
        assert!(ev_board.passenger_picked_up);
        assert_eq!(ev_board.passenger_boarded_pos, Some(pickup_pos));
        assert_eq!(eco.taxi_phase, TaxiFarePhase::DropoffPassenger);
        assert_eq!(eco.passenger_npc_pos, None);
        assert!(ev_board.fare_timer_remaining_ms >= TAXI_FARE_TIMER_MIN_MS);
        let dropoff_pos = eco.waypoint_pos;
        assert_ne!(dropoff_pos, pickup_pos);
        assert!(LOST_HEAVEN_DISTRICTS.iter().any(|d| d.pos == dropoff_pos));

        // 4. Driving past dropoff above 8 km/h does not complete fare.
        let ev_drop_fast = eco.tick_taxi_loop_authentic(1_000, dropoff_pos, 0.0, true, 15.0);
        assert!(!ev_drop_fast.fare_completed);
        assert_eq!(ev_drop_fast.hint, Some(TAXI_SLOW_DOWN_HINT));

        // 5. Stopping <= 8 km/h at dropoff before timer expires pays $200 + speed bonus ($50..=$150),
        //    emits explicit 3D alighted + next spawned NPC coords, and starts the next district pickup.
        let cash_before = eco.cash_usd;
        let ev_drop = eco.tick_taxi_loop_authentic(16, dropoff_pos, 0.0, true, 3.0);
        assert!(ev_drop.fare_completed);
        assert_eq!(ev_drop.base_fare_usd, TAXI_FARE_PAYOUT_USD);
        assert!(
            (TAXI_SPEED_BONUS_MIN_USD..=TAXI_SPEED_BONUS_MAX_USD)
                .contains(&ev_drop.speed_bonus_usd),
            "expected speed bonus in 50..=150, got {}",
            ev_drop.speed_bonus_usd
        );
        assert_eq!(
            ev_drop.total_payout_usd,
            TAXI_FARE_PAYOUT_USD + ev_drop.speed_bonus_usd
        );
        assert_eq!(eco.cash_usd, cash_before + ev_drop.total_payout_usd);
        assert_eq!(ev_drop.passenger_alighted_pos, Some(dropoff_pos));
        assert!(ev_drop.passenger_spawned_pos.is_some());
        assert_eq!(eco.taxi_phase, TaxiFarePhase::PickupPassenger);
        assert_eq!(eco.fares_completed, 1);

        // 6. Letting the countdown timer expire yields $0 speed bonus (base $200 only).
        let next_pickup = eco.waypoint_pos;
        let _ = eco.tick_taxi_loop_authentic(16, next_pickup, 0.0, true, 0.0);
        assert_eq!(eco.taxi_phase, TaxiFarePhase::DropoffPassenger);
        let next_dropoff = eco.waypoint_pos;
        let ev_late = eco.tick_taxi_loop_authentic(
            TAXI_FARE_TIMER_MAX_MS + 10_000,
            next_dropoff,
            0.0,
            true,
            0.0,
        );
        assert!(ev_late.fare_completed);
        assert_eq!(ev_late.speed_bonus_usd, 0);
        assert_eq!(ev_late.total_payout_usd, TAXI_FARE_PAYOUT_USD);
    }
}
