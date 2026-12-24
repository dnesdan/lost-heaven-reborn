//! Campaign mission runtime state machines for playable story chapters.
//!
//! Pure `#![forbid(unsafe_code)]`, zero-external-dependency module providing:
//! - [`AutodromRaceState`] — Fairplay 3-lap circuit race (`mise06-autodrom`).
//! - [`Mise02aTaxiState`] — Chapter 2 "Uprchlík — Taxikářská směna" (`mise02a-taxi`).

#![forbid(unsafe_code)]

/// Total laps required to complete the Fairplay Autodrom race (`mise06-autodrom`).
pub const AUTODROM_TOTAL_LAPS: u32 = 3;
/// Number of ordered checkpoints around the closed Fairplay Autodrom circuit.
pub const AUTODROM_CHECKPOINTS_PER_LAP: usize = 6;
/// Arrival radius (meters) for clearing an Autodrom checkpoint.
pub const AUTODROM_CHECKPOINT_RADIUS_M: f32 = 24.0;

/// Rival progression speeds in checkpoints per millisecond.
const AUTODROM_RIVAL_PACES_CP_PER_MS: [f32; 3] = [0.00018, 0.00016, 0.00014];
/// Initial staggered grid head-start for the 3 AI rivals so Tommy starts 4th.
const AUTODROM_RIVAL_INITIAL_PROGRESS: [f32; 3] = [0.30, 0.22, 0.14];
/// Default banner display duration (milliseconds) for race start and lap announcements.
const AUTODROM_BANNER_DURATION_MS: u32 = 2500;
/// Banner display duration (milliseconds) when crossing the finish line.
const AUTODROM_FINISH_BANNER_DURATION_MS: u32 = 4000;

/// Closed 6-checkpoint oval circuit offsets `(forward_m, right_m)` relative to start pose.
///
/// Forms a smooth ~110–120 m radius loop with checkpoint 0 straight ahead along `start_yaw`
/// (~105 m) and ~112–117 m segment spacing between consecutive checkpoints.
const AUTODROM_LOOP_LOCAL: [[f32; 2]; AUTODROM_CHECKPOINTS_PER_LAP] = [
    [105.0, 0.0],
    [200.0, 65.0],
    [175.0, 175.0],
    [65.0, 215.0],
    [-25.0, 145.0],
    [-5.0, 35.0],
];

/// Total passengers required to finish Tommy's Chapter 2 taxi shift (`mise02a-taxi`).
pub const TAXI_SHIFT_TOTAL_CUSTOMERS: usize = 5;
/// Cash payout in US dollars awarded on each completed taxi shift dropoff.
pub const TAXI_SHIFT_PAYOUT_USD: i32 = 100;
/// Distance ahead (meters) for the first passenger pickup waypoint.
pub const TAXI_SHIFT_INITIAL_PICKUP_M: f32 = 75.0;
/// Distance ahead (meters) for a passenger's dropoff destination.
pub const TAXI_SHIFT_DROPOFF_M: f32 = 105.0;
/// Distance ahead (meters) for subsequent passenger pickup waypoints.
pub const TAXI_SHIFT_NEXT_PICKUP_M: f32 = 85.0;
/// Arrival radius (meters) for picking up a waiting passenger.
pub const TAXI_SHIFT_PICKUP_RADIUS_M: f32 = 18.0;
/// Arrival radius (meters) for dropping off a passenger at their destination.
pub const TAXI_SHIFT_DROPOFF_RADIUS_M: f32 = 20.0;

struct TaxiCustomerSpec {
    pickup_label: &'static str,
    pickup_subtitle: &'static str,
    dropoff_subtitle: &'static str,
}

const TAXI_SHIFT_CUSTOMERS: [TaxiCustomerSpec; TAXI_SHIFT_TOTAL_CUSTOMERS] = [
    TaxiCustomerSpec {
        pickup_label: "Kněz u kostela",
        pickup_subtitle: "Dispečer: U kostela čeká kněz, vyzvedni ho včas.",
        dropoff_subtitle:
            "Kněz: Dobrý den, synu. Zavezte mě prosím ke kostelu v Oakwoodu, ale opatrně.",
    },
    TaxiCustomerSpec {
        pickup_label: "Úředník z Central Islandu",
        pickup_subtitle: "Dispečer: Na Central Islandu mává úředník, spěchá do banky.",
        dropoff_subtitle: "Úředník: Šlápněte na to, pane taxikáři — za chvíli mi začíná schůzka!",
    },
    TaxiCustomerSpec {
        pickup_label: "Dáma z New Arku",
        pickup_subtitle: "Dispečer: V New Arku u nemocnice čeká dáma na odvoz.",
        dropoff_subtitle: "Dáma: Prosím do Little Italy, ale jeďte slušně, žádnou divokou jízdu.",
    },
    TaxiCustomerSpec {
        pickup_label: "Dělník z Works Quarter",
        pickup_subtitle: "Dispečer: Ve Works Quarter u přístavu čeká dělník po směně.",
        dropoff_subtitle:
            "Dělník: Hoď mě k baru v China Townu, chlape, mám toho dneska až nad hlavu.",
    },
    TaxiCustomerSpec {
        pickup_label: "Hudebník z divadla",
        pickup_subtitle: "Dispečer: Poslední jízda směny — jazzový hudebník před divadlem.",
        dropoff_subtitle: "Hudebník: Rychle do klubu v Hobokenu, kapela už ladí nástroje!",
    },
];

fn finite_or_zero(value: f32) -> f32 {
    if value.is_finite() {
        value
    } else {
        0.0
    }
}

fn dist_xz(a: [f32; 2], b: [f32; 2]) -> f32 {
    if !a[0].is_finite() || !a[1].is_finite() || !b[0].is_finite() || !b[1].is_finite() {
        return f32::INFINITY;
    }
    (b[0] - a[0]).hypot(b[1] - a[1])
}

fn project_waypoint_xz(origin_xz: [f32; 2], yaw_rad: f32, distance_m: f32) -> [f32; 2] {
    let ox = finite_or_zero(origin_xz[0]);
    let oz = finite_or_zero(origin_xz[1]);
    let yaw = finite_or_zero(yaw_rad);
    let dist = finite_or_zero(distance_m);
    let (sin_y, cos_y) = yaw.sin_cos();
    [ox + sin_y * dist, oz + cos_y * dist]
}

fn interpolate_loop_xz(
    checkpoints_xz: &[[f32; 2]; AUTODROM_CHECKPOINTS_PER_LAP],
    progress: f32,
) -> [f32; 2] {
    let p = finite_or_zero(progress).max(0.0);
    let wrapped = p.rem_euclid(AUTODROM_CHECKPOINTS_PER_LAP as f32);
    let seg_idx = (wrapped.floor() as usize) % AUTODROM_CHECKPOINTS_PER_LAP;
    let frac = (wrapped - wrapped.floor()).clamp(0.0, 1.0);
    let prev_idx = (seg_idx + AUTODROM_CHECKPOINTS_PER_LAP - 1) % AUTODROM_CHECKPOINTS_PER_LAP;
    let a = checkpoints_xz[prev_idx];
    let b = checkpoints_xz[seg_idx];
    [a[0] + (b[0] - a[0]) * frac, a[1] + (b[1] - a[1]) * frac]
}

/// Live runtime state machine for the Fairplay 3-lap Autodrom race (`mise06-autodrom`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AutodromRaceState {
    pub active: bool,
    pub checkpoints_xz: [[f32; 2]; AUTODROM_CHECKPOINTS_PER_LAP],
    pub current_lap: u32,
    pub checkpoint_index: usize,
    pub checkpoints_passed: u32,
    pub race_elapsed_ms: u32,
    pub position: u32,
    pub rival_progress: [f32; 3],
    pub rival_xz: [[f32; 2]; 3],
    pub distance_to_checkpoint_m: f32,
    pub finished: bool,
    pub won: bool,
    pub banner_timer_ms: u32,
    pub last_banner: Option<String>,
}

impl AutodromRaceState {
    /// Construct initial Autodrom race state for `mission_name`.
    ///
    /// Activates only when `mission_name` matches `"mise06-autodrom"` case-insensitively;
    /// otherwise returns an inactive default state.
    pub fn for_mission(mission_name: &str, start_pos: [f32; 3], start_yaw: f32) -> Self {
        if !mission_name.eq_ignore_ascii_case("mise06-autodrom") {
            return Self::default();
        }
        let start_x = finite_or_zero(start_pos[0]);
        let start_z = finite_or_zero(start_pos[2]);
        let yaw = finite_or_zero(start_yaw);
        let (sin_y, cos_y) = yaw.sin_cos();
        let fwd = [sin_y, cos_y];
        let right = [cos_y, -sin_y];

        let mut checkpoints_xz = [[0.0_f32; 2]; AUTODROM_CHECKPOINTS_PER_LAP];
        for (slot, [fwd_m, right_m]) in checkpoints_xz.iter_mut().zip(AUTODROM_LOOP_LOCAL) {
            *slot = [
                start_x + fwd[0] * fwd_m + right[0] * right_m,
                start_z + fwd[1] * fwd_m + right[1] * right_m,
            ];
        }

        let rival_progress = AUTODROM_RIVAL_INITIAL_PROGRESS;
        let rival_xz = [
            interpolate_loop_xz(&checkpoints_xz, rival_progress[0]),
            interpolate_loop_xz(&checkpoints_xz, rival_progress[1]),
            interpolate_loop_xz(&checkpoints_xz, rival_progress[2]),
        ];
        let distance_to_checkpoint_m = dist_xz([start_x, start_z], checkpoints_xz[0]);

        Self {
            active: true,
            checkpoints_xz,
            current_lap: 1,
            checkpoint_index: 0,
            checkpoints_passed: 0,
            race_elapsed_ms: 0,
            position: 4,
            rival_progress,
            rival_xz,
            distance_to_checkpoint_m,
            finished: false,
            won: false,
            banner_timer_ms: AUTODROM_BANNER_DURATION_MS,
            last_banner: Some("ZÁVOD FAIRPLAY — START!".to_string()),
        }
    }

    /// Advance the Fairplay Autodrom race by `dt_ms`.
    pub fn tick(&mut self, dt_ms: u32, player_pos: [f32; 3], speed_kmh: f32) {
        if !self.active {
            return;
        }
        let _ = finite_or_zero(speed_kmh).max(0.0);
        self.banner_timer_ms = self.banner_timer_ms.saturating_sub(dt_ms);

        if self.finished {
            return;
        }

        self.race_elapsed_ms = self.race_elapsed_ms.saturating_add(dt_ms);

        // Advance all 3 AI rivals smoothly along the closed 6-checkpoint loop.
        let dt_f = dt_ms as f32;
        for ((progress, xz), pace) in self
            .rival_progress
            .iter_mut()
            .zip(self.rival_xz.iter_mut())
            .zip(AUTODROM_RIVAL_PACES_CP_PER_MS)
        {
            let current = finite_or_zero(*progress).max(0.0);
            *progress = current + pace * dt_f;
            *xz = interpolate_loop_xz(&self.checkpoints_xz, *progress);
        }

        let pos_valid = player_pos[0].is_finite() && player_pos[2].is_finite();
        let player_xz = [player_pos[0], player_pos[2]];

        let mut lap_just_finished = false;
        if pos_valid {
            let target_cp =
                self.checkpoints_xz[self.checkpoint_index % AUTODROM_CHECKPOINTS_PER_LAP];
            let dist = dist_xz(player_xz, target_cp);
            self.distance_to_checkpoint_m = dist;

            if dist <= AUTODROM_CHECKPOINT_RADIUS_M {
                self.checkpoints_passed = self.checkpoints_passed.saturating_add(1);
                self.checkpoint_index = (self.checkpoint_index + 1) % AUTODROM_CHECKPOINTS_PER_LAP;

                if self.checkpoint_index == 0 {
                    if self.current_lap >= AUTODROM_TOTAL_LAPS {
                        self.finished = true;
                        self.distance_to_checkpoint_m = 0.0;
                        lap_just_finished = true;
                    } else {
                        self.current_lap = self.current_lap.saturating_add(1);
                        self.banner_timer_ms = AUTODROM_BANNER_DURATION_MS;
                        self.last_banner = Some(if self.current_lap >= AUTODROM_TOTAL_LAPS {
                            "POSLEDNÍ KOLO!".to_string()
                        } else {
                            format!("KOLO {} / {}", self.current_lap, AUTODROM_TOTAL_LAPS)
                        });
                    }
                }

                if !self.finished {
                    let next_cp =
                        self.checkpoints_xz[self.checkpoint_index % AUTODROM_CHECKPOINTS_PER_LAP];
                    self.distance_to_checkpoint_m = dist_xz(player_xz, next_cp);
                }
            }
        }

        // Compute live race position (1..=4) against the 3 AI rivals.
        let segment_fraction = if self.finished || !pos_valid {
            0.0
        } else {
            let next_idx = self.checkpoint_index % AUTODROM_CHECKPOINTS_PER_LAP;
            let prev_idx =
                (next_idx + AUTODROM_CHECKPOINTS_PER_LAP - 1) % AUTODROM_CHECKPOINTS_PER_LAP;
            let seg_len =
                dist_xz(self.checkpoints_xz[prev_idx], self.checkpoints_xz[next_idx]).max(1.0);
            let dist_to_next = finite_or_zero(self.distance_to_checkpoint_m).max(0.0);
            (1.0 - dist_to_next / seg_len).clamp(0.0, 0.999)
        };
        let player_progress = self.checkpoints_passed as f32 + segment_fraction;
        let rivals_ahead = self
            .rival_progress
            .iter()
            .filter(|&&r| finite_or_zero(r) > player_progress)
            .count() as u32;
        self.position = (1 + rivals_ahead).clamp(1, 4);

        if lap_just_finished {
            self.won = self.position == 1;
            self.banner_timer_ms = AUTODROM_FINISH_BANNER_DURATION_MS;
            self.last_banner = Some(if self.won {
                "VÍTĚZSTVÍ V ZÁVODĚ!".to_string()
            } else {
                format!("DOJEL JSI NA {}. MÍSTĚ", self.position)
            });
        }
    }

    /// Czech HUD objective text for the active Fairplay race.
    pub fn objective_text(&self) -> Option<String> {
        if !self.active {
            return None;
        }
        if self.finished {
            Some("Závod Fairplay dokončen!".to_string())
        } else {
            Some(format!(
                "Závod Fairplay — Kolo {}/{} | Pozice {}/4",
                self.current_lap.min(AUTODROM_TOTAL_LAPS),
                AUTODROM_TOTAL_LAPS,
                self.position
            ))
        }
    }

    /// Active center-screen Czech banner text while its timer is non-zero.
    pub fn active_banner(&self) -> Option<&str> {
        if !self.active || self.banner_timer_ms == 0 {
            return None;
        }
        self.last_banner.as_deref()
    }

    /// Authentic Czech Fairplay race commentary / dialogue subtitle for the current lap or finish.
    pub fn subtitle_text(&self) -> Option<&'static str> {
        if !self.active {
            return None;
        }
        if self.finished {
            return Some(if self.won {
                "Ralph: Dokázal jsi to, Tommy! Celý autodrom šílí, Don Salieri bude nadšený!"
            } else {
                "Ralph: Dobrá jízda, Tommy, ale na první místo to tentokrát nestačilo."
            });
        }
        Some(match self.current_lap {
            1 => "Komentátor: Závod na autodromu v Lost Heaven odstartoval — drž se v zatáčkách!",
            2 => "Komentátor: Druhé kolo! Závodní speciál drží stopu, dožeň čelo závodu!",
            _ => "Komentátor: Poslední kolo! Šlápni na plyn a dojeď pro vítězství!",
        })
    }

    /// World-space `[x, z]` coordinates of the player's next checkpoint, if racing.
    pub fn next_checkpoint_xz(&self) -> Option<[f32; 2]> {
        if !self.active || self.finished {
            return None;
        }
        Some(self.checkpoints_xz[self.checkpoint_index % AUTODROM_CHECKPOINTS_PER_LAP])
    }

    /// World-space `[x, z]` positions of the 3 AI race rivals.
    pub fn rival_positions_xz(&self) -> &[[f32; 2]; 3] {
        &self.rival_xz
    }
}

/// Active phase of Chapter 2's taxi shift (`mise02a-taxi`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TaxiShiftPhase {
    #[default]
    Pickup,
    Dropoff,
    ShiftComplete,
}

/// Live runtime state machine for Chapter 2 "Uprchlík — Taxikářská směna" (`mise02a-taxi`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mise02aTaxiState {
    pub active: bool,
    pub phase: TaxiShiftPhase,
    pub customer_index: usize,
    pub customers_completed: u32,
    pub earnings_usd: i32,
    pub waypoint_xz: [f32; 2],
    pub distance_to_waypoint_m: f32,
    pub elapsed_ms: u32,
    pub toast: Option<(String, u32)>,
}

impl Mise02aTaxiState {
    /// Construct initial Chapter 2 taxi shift state for `mission_name`.
    ///
    /// Activates only when `mission_name` matches `"mise02a-taxi"` case-insensitively,
    /// spawning the first passenger pickup waypoint ~75 m ahead along `start_yaw`.
    pub fn for_mission(mission_name: &str, start_pos: [f32; 3], start_yaw: f32) -> Self {
        if !mission_name.eq_ignore_ascii_case("mise02a-taxi") {
            return Self::default();
        }
        let start_xz = [finite_or_zero(start_pos[0]), finite_or_zero(start_pos[2])];
        let yaw = finite_or_zero(start_yaw);
        let waypoint_xz = project_waypoint_xz(start_xz, yaw, TAXI_SHIFT_INITIAL_PICKUP_M);
        let distance_to_waypoint_m = dist_xz(start_xz, waypoint_xz);

        Self {
            active: true,
            phase: TaxiShiftPhase::Pickup,
            customer_index: 0,
            customers_completed: 0,
            earnings_usd: 0,
            waypoint_xz,
            distance_to_waypoint_m,
            elapsed_ms: 0,
            toast: None,
        }
    }

    /// Advance the Chapter 2 taxi shift by `dt_ms`.
    ///
    /// Returns the cash delta (`+$100`) earned on a passenger dropoff during this tick,
    /// or `0` otherwise.
    pub fn tick(&mut self, dt_ms: u32, player_pos: [f32; 3], player_yaw: f32, in_car: bool) -> i32 {
        if !self.active {
            return 0;
        }

        if let Some((_, remaining)) = &mut self.toast {
            *remaining = remaining.saturating_sub(dt_ms);
            if *remaining == 0 {
                self.toast = None;
            }
        }

        self.elapsed_ms = self.elapsed_ms.saturating_add(dt_ms);

        if self.phase == TaxiShiftPhase::ShiftComplete {
            self.distance_to_waypoint_m = 0.0;
            return 0;
        }

        if !player_pos[0].is_finite() || !player_pos[2].is_finite() {
            return 0;
        }
        let player_xz = [player_pos[0], player_pos[2]];
        let yaw = finite_or_zero(player_yaw);
        self.distance_to_waypoint_m = dist_xz(player_xz, self.waypoint_xz);

        if !in_car {
            return 0;
        }

        match self.phase {
            TaxiShiftPhase::Pickup => {
                if self.distance_to_waypoint_m <= TAXI_SHIFT_PICKUP_RADIUS_M {
                    let dropoff_yaw = yaw + 0.30 * (self.customer_index as f32);
                    self.waypoint_xz =
                        project_waypoint_xz(player_xz, dropoff_yaw, TAXI_SHIFT_DROPOFF_M);
                    self.distance_to_waypoint_m = dist_xz(player_xz, self.waypoint_xz);
                    self.phase = TaxiShiftPhase::Dropoff;
                    self.toast = Some((
                        format!(
                            "Zákazník nastoupil ({}/{})! Odvez ho k cíli.",
                            self.customer_index.min(TAXI_SHIFT_TOTAL_CUSTOMERS - 1) + 1,
                            TAXI_SHIFT_TOTAL_CUSTOMERS
                        ),
                        2800,
                    ));
                }
                0
            }
            TaxiShiftPhase::Dropoff => {
                if self.distance_to_waypoint_m <= TAXI_SHIFT_DROPOFF_RADIUS_M {
                    self.earnings_usd = self.earnings_usd.saturating_add(TAXI_SHIFT_PAYOUT_USD);
                    self.customers_completed = self.customers_completed.saturating_add(1);

                    if (self.customers_completed as usize) >= TAXI_SHIFT_TOTAL_CUSTOMERS {
                        self.phase = TaxiShiftPhase::ShiftComplete;
                        self.distance_to_waypoint_m = 0.0;
                        self.toast = Some((
                            format!(
                                "Směna dokončena! (+${}, celkem ${})",
                                TAXI_SHIFT_PAYOUT_USD, self.earnings_usd
                            ),
                            3500,
                        ));
                    } else {
                        self.customer_index =
                            (self.customer_index + 1).min(TAXI_SHIFT_TOTAL_CUSTOMERS - 1);
                        let next_pickup_yaw = yaw - 0.25 * (self.customer_index as f32);
                        self.waypoint_xz = project_waypoint_xz(
                            player_xz,
                            next_pickup_yaw,
                            TAXI_SHIFT_NEXT_PICKUP_M,
                        );
                        self.distance_to_waypoint_m = dist_xz(player_xz, self.waypoint_xz);
                        self.phase = TaxiShiftPhase::Pickup;
                        self.toast = Some((
                            format!(
                                "Jízdné vyplaceno (+${})! Další zákazník čeká.",
                                TAXI_SHIFT_PAYOUT_USD
                            ),
                            2800,
                        ));
                    }
                    return TAXI_SHIFT_PAYOUT_USD;
                }
                0
            }
            TaxiShiftPhase::ShiftComplete => 0,
        }
    }

    /// Czech HUD objective text for the active taxi shift.
    pub fn objective_text(&self) -> Option<String> {
        if !self.active {
            return None;
        }
        let idx = self.customer_index.min(TAXI_SHIFT_TOTAL_CUSTOMERS - 1);
        match self.phase {
            TaxiShiftPhase::Pickup => Some(format!(
                "Taxikářská směna ({}/{}): Vyzvedni zákazníka — {}",
                idx + 1,
                TAXI_SHIFT_TOTAL_CUSTOMERS,
                TAXI_SHIFT_CUSTOMERS[idx].pickup_label
            )),
            TaxiShiftPhase::Dropoff => Some(format!(
                "Taxikářská směna ({}/{}): Odvez zákazníka k cíli",
                idx + 1,
                TAXI_SHIFT_TOTAL_CUSTOMERS
            )),
            TaxiShiftPhase::ShiftComplete => Some(format!(
                "Směna dokončena! (${} vyděláno)",
                self.earnings_usd
            )),
        }
    }

    /// Authentic Czech customer / dispatcher subtitle for each of the 5 Lost Heaven passengers.
    pub fn subtitle_text(&self) -> Option<&'static str> {
        if !self.active {
            return None;
        }
        let idx = self.customer_index.min(TAXI_SHIFT_TOTAL_CUSTOMERS - 1);
        Some(match self.phase {
            TaxiShiftPhase::Pickup => TAXI_SHIFT_CUSTOMERS[idx].pickup_subtitle,
            TaxiShiftPhase::Dropoff => TAXI_SHIFT_CUSTOMERS[idx].dropoff_subtitle,
            TaxiShiftPhase::ShiftComplete => {
                "Tommy: Pět zákazníků odvezeno, směna hotová. Dám si chvilku pauzu na kávu."
            }
        })
    }

    /// Center-screen Czech mission completion banner when all 5 customers have been delivered.
    pub fn mission_banner(&self) -> Option<&'static str> {
        (self.active && self.phase == TaxiShiftPhase::ShiftComplete).then_some("SMĚNA DOKONČENA!")
    }

    /// Active Czech toast notification while its timer is non-zero.
    pub fn active_toast(&self) -> Option<&str> {
        if !self.active {
            return None;
        }
        self.toast
            .as_ref()
            .and_then(|(msg, remaining)| (*remaining > 0).then_some(msg.as_str()))
    }

    /// World-space `[x, z]` coordinates of the active pickup or dropoff waypoint.
    pub fn waypoint_xz(&self) -> Option<[f32; 2]> {
        if !self.active || self.phase == TaxiShiftPhase::ShiftComplete {
            return None;
        }
        Some(self.waypoint_xz)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_matching_missions_stay_inactive() {
        let mut race = AutodromRaceState::for_mission("mise01", [10.0, 0.0, 20.0], 0.5);
        assert!(!race.active);
        assert_eq!(race.objective_text(), None);
        assert_eq!(race.active_banner(), None);
        assert_eq!(race.subtitle_text(), None);
        assert_eq!(race.next_checkpoint_xz(), None);
        race.tick(1000, [10.0, 0.0, 20.0], 100.0);
        assert!(!race.active);
        assert_eq!(race.race_elapsed_ms, 0);

        let mut taxi = Mise02aTaxiState::for_mission("freeride", [10.0, 0.0, 20.0], 0.5);
        assert!(!taxi.active);
        assert_eq!(taxi.objective_text(), None);
        assert_eq!(taxi.subtitle_text(), None);
        assert_eq!(taxi.mission_banner(), None);
        assert_eq!(taxi.active_toast(), None);
        assert_eq!(taxi.waypoint_xz(), None);
        let cash = taxi.tick(1000, [10.0, 0.0, 20.0], 0.5, true);
        assert_eq!(cash, 0);
        assert!(!taxi.active);
        assert_eq!(taxi.elapsed_ms, 0);
    }

    #[test]
    fn autodrom_full_three_lap_victory_and_banners() {
        let mut race = AutodromRaceState::for_mission("MISE06-AUTODROM", [0.0, 0.0, 0.0], 0.0);
        assert!(race.active);
        assert_eq!(race.current_lap, 1);
        assert_eq!(race.position, 4);
        assert_eq!(race.banner_timer_ms, 2500);
        assert_eq!(race.active_banner(), Some("ZÁVOD FAIRPLAY — START!"));
        assert_eq!(
            race.objective_text().as_deref(),
            Some("Závod Fairplay — Kolo 1/3 | Pozice 4/4")
        );
        assert!(race.subtitle_text().is_some());
        assert_eq!(race.next_checkpoint_xz(), Some(race.checkpoints_xz[0]));

        // Verify circuit geometry: loop radius around centroid stays in 90..=140 m.
        let mut cx = 0.0_f32;
        let mut cz = 0.0_f32;
        for cp in &race.checkpoints_xz {
            cx += cp[0];
            cz += cp[1];
        }
        cx /= AUTODROM_CHECKPOINTS_PER_LAP as f32;
        cz /= AUTODROM_CHECKPOINTS_PER_LAP as f32;
        for cp in &race.checkpoints_xz {
            let r = dist_xz([cx, cz], *cp);
            assert!(
                (90.0..=140.0).contains(&r),
                "expected checkpoint radius in 90..=140 m, got {r}"
            );
        }

        // Start banner expires after 2500 ms.
        race.tick(2500, [0.0, 0.0, 0.0], 0.0);
        assert_eq!(race.active_banner(), None);
        assert_eq!(race.position, 4);

        // Drive fast through all 18 checkpoints (3 laps * 6 checkpoints) to win in 1st place.
        for lap in 1..=AUTODROM_TOTAL_LAPS {
            for cp_idx in 0..AUTODROM_CHECKPOINTS_PER_LAP {
                let cp = race.checkpoints_xz[cp_idx];
                // Arrive 10m before checkpoint (<= 24m arrival radius).
                race.tick(200, [cp[0] + 10.0, 0.0, cp[1]], 135.0);

                if cp_idx + 1 < AUTODROM_CHECKPOINTS_PER_LAP {
                    assert_eq!(race.current_lap, lap);
                    assert_eq!(race.checkpoint_index, cp_idx + 1);
                } else if lap == 1 {
                    assert_eq!(race.current_lap, 2);
                    assert_eq!(race.checkpoint_index, 0);
                    assert_eq!(race.active_banner(), Some("KOLO 2 / 3"));
                } else if lap == 2 {
                    assert_eq!(race.current_lap, 3);
                    assert_eq!(race.checkpoint_index, 0);
                    assert_eq!(race.active_banner(), Some("POSLEDNÍ KOLO!"));
                } else {
                    assert!(race.finished);
                    assert!(race.won);
                    assert_eq!(race.position, 1);
                    assert_eq!(race.active_banner(), Some("VÍTĚZSTVÍ V ZÁVODĚ!"));
                    assert_eq!(
                        race.objective_text().as_deref(),
                        Some("Závod Fairplay dokončen!")
                    );
                    assert_eq!(race.next_checkpoint_xz(), None);
                }
            }
        }

        assert_eq!(race.checkpoints_passed, 18);
        assert!(race
            .rival_positions_xz()
            .iter()
            .all(|p| p[0].is_finite() && p[1].is_finite()));
        assert!(race.subtitle_text().unwrap().contains("Ralph"));
    }

    #[test]
    fn autodrom_tracks_live_position_and_non_winning_finish() {
        let mut race = AutodromRaceState::for_mission("mise06-autodrom", [0.0, 0.0, 0.0], 0.0);

        // Wait 110 seconds so rival 0 (0.00018/ms -> ~20.1 cp) is ahead of lap 3 finish (18 cp),
        // rival 1 (0.00016/ms -> ~17.82 cp) and rival 2 (0.00014/ms -> ~15.54 cp) are behind 18 cp.
        race.tick(110_000, [0.0, 0.0, 0.0], 0.0);
        assert_eq!(race.position, 4);
        assert!(race.rival_progress[0] > 18.0);
        assert!(race.rival_progress[1] < 18.0);
        assert!(race.rival_progress[2] < 18.0);

        // Now complete all 18 checkpoints quickly (in 18 * 10ms = 180ms).
        for _ in 0..(AUTODROM_TOTAL_LAPS as usize * AUTODROM_CHECKPOINTS_PER_LAP) {
            let cp = race.next_checkpoint_xz().expect("checkpoint active");
            race.tick(10, [cp[0], 0.0, cp[1]], 120.0);
        }

        assert!(race.finished);
        assert!(!race.won);
        assert_eq!(race.position, 2);
        assert_eq!(race.active_banner(), Some("DOJEL JSI NA 2. MÍSTĚ"));

        // Further ticks decay banner but keep finished position/win immutable.
        race.tick(5000, [0.0, 0.0, 0.0], 0.0);
        assert_eq!(race.active_banner(), None);
        assert_eq!(race.position, 2);
        assert!(!race.won);
    }

    #[test]
    fn mise02a_taxi_full_five_passenger_shift_completion() {
        let mut taxi = Mise02aTaxiState::for_mission("MISE02A-TAXI", [0.0, 0.0, 0.0], 0.0);
        assert!(taxi.active);
        assert_eq!(taxi.phase, TaxiShiftPhase::Pickup);
        assert_eq!(taxi.customer_index, 0);
        assert_eq!(taxi.customers_completed, 0);
        assert_eq!(taxi.earnings_usd, 0);
        assert!((taxi.distance_to_waypoint_m - 75.0).abs() < 1e-3);
        assert_eq!(
            taxi.objective_text().as_deref(),
            Some("Taxikářská směna (1/5): Vyzvedni zákazníka — Kněz u kostela")
        );

        let mut total_cash_delta = 0;
        let mut seen_subtitles = Vec::new();

        for idx in 0..TAXI_SHIFT_TOTAL_CUSTOMERS {
            assert_eq!(taxi.phase, TaxiShiftPhase::Pickup);
            assert_eq!(taxi.customer_index, idx);
            let pickup_sub = taxi.subtitle_text().expect("pickup subtitle");
            seen_subtitles.push(pickup_sub);

            let pickup_wp = taxi.waypoint_xz().expect("pickup waypoint");

            // Arriving on foot must NOT pick up the customer.
            let cash_foot = taxi.tick(100, [pickup_wp[0], 0.0, pickup_wp[1]], 0.0, false);
            assert_eq!(cash_foot, 0);
            assert_eq!(taxi.phase, TaxiShiftPhase::Pickup);

            // Arriving in car within 18m picks up the customer.
            let cash_pick = taxi.tick(100, [pickup_wp[0], 0.0, pickup_wp[1] - 10.0], 0.0, true);
            assert_eq!(cash_pick, 0);
            assert_eq!(taxi.phase, TaxiShiftPhase::Dropoff);
            assert!(taxi
                .objective_text()
                .unwrap()
                .contains("Odvez zákazníka k cíli"));
            assert!(taxi.active_toast().is_some());

            let dropoff_sub = taxi.subtitle_text().expect("dropoff subtitle");
            assert_ne!(pickup_sub, dropoff_sub);
            seen_subtitles.push(dropoff_sub);

            let dropoff_wp = taxi.waypoint_xz().expect("dropoff waypoint");
            let cash_drop = taxi.tick(100, [dropoff_wp[0], 0.0, dropoff_wp[1] - 12.0], 0.0, true);
            assert_eq!(cash_drop, 100);
            total_cash_delta += cash_drop;
            assert_eq!(taxi.customers_completed, (idx + 1) as u32);
        }

        assert_eq!(total_cash_delta, 500);
        assert_eq!(taxi.earnings_usd, 500);
        assert_eq!(taxi.phase, TaxiShiftPhase::ShiftComplete);
        assert_eq!(
            taxi.objective_text().as_deref(),
            Some("Směna dokončena! ($500 vyděláno)")
        );
        assert_eq!(taxi.mission_banner(), Some("SMĚNA DOKONČENA!"));
        assert_eq!(taxi.waypoint_xz(), None);
        assert!(taxi.subtitle_text().unwrap().contains("Tommy"));
        // All 10 pickup/dropoff subtitles are distinct across the 5 passengers.
        let unique_count = {
            let mut sorted = seen_subtitles.clone();
            sorted.sort_unstable();
            sorted.dedup();
            sorted.len()
        };
        assert_eq!(unique_count, 10);

        // Toast expires after enough time and no extra cash is awarded post-completion.
        let extra = taxi.tick(5000, [0.0, 0.0, 0.0], 0.0, true);
        assert_eq!(extra, 0);
        assert_eq!(taxi.active_toast(), None);
    }

    #[test]
    fn nan_and_inf_inputs_stay_finite_and_safe() {
        let mut race = AutodromRaceState::for_mission(
            "mise06-autodrom",
            [f32::NAN, f32::INFINITY, f32::NEG_INFINITY],
            f32::NAN,
        );
        assert!(race.active);
        assert!(race.distance_to_checkpoint_m.is_finite());
        for cp in &race.checkpoints_xz {
            assert!(cp[0].is_finite() && cp[1].is_finite());
        }
        for rival in race.rival_positions_xz() {
            assert!(rival[0].is_finite() && rival[1].is_finite());
        }

        race.tick(500, [f32::NAN, 0.0, f32::INFINITY], f32::NAN);
        assert!(race.distance_to_checkpoint_m.is_finite());
        assert_eq!(race.checkpoints_passed, 0);
        assert!((1..=4).contains(&race.position));
        for rival in race.rival_positions_xz() {
            assert!(rival[0].is_finite() && rival[1].is_finite());
        }

        let mut taxi = Mise02aTaxiState::for_mission(
            "mise02a-taxi",
            [f32::INFINITY, f32::NAN, f32::NEG_INFINITY],
            f32::INFINITY,
        );
        assert!(taxi.active);
        assert!(taxi.waypoint_xz[0].is_finite() && taxi.waypoint_xz[1].is_finite());
        assert!(taxi.distance_to_waypoint_m.is_finite());

        let cash = taxi.tick(500, [f32::NAN, 0.0, f32::INFINITY], f32::NAN, true);
        assert_eq!(cash, 0);
        assert_eq!(taxi.phase, TaxiShiftPhase::Pickup);
        assert!(taxi.waypoint_xz[0].is_finite() && taxi.waypoint_xz[1].is_finite());
        assert!(taxi.distance_to_waypoint_m.is_finite());
    }
}
