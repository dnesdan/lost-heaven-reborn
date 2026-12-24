//! Campaign mission runtime state machines for playable story chapters.
//!
//! Pure `#![forbid(unsafe_code)]`, zero-external-dependency module providing:
//! - [`AutodromRaceState`] — Fairplay 3-lap circuit race (`mise06-autodrom`).
//! - [`Mise02aTaxiState`] — Chapter 2 "Uprchlík — Taxikářská směna" (`mise02a-taxi`).
//! - [`Mise03MorelloState`] — Chapter 3 "Molotov Party" (`mise03-morello`).
//! - [`Mise14ParnikState`] — Chapter 14 "Všechno nejlepší — Parník" (`mise14-parnik`).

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

/// Total Morello cars to destroy in Chapter 3 "Molotov Party" (`mise03-morello`).
pub const MORELLO_TOTAL_CARS: usize = 3;
/// Attack reach (meters) for destroying a Morello car with bat / Molotov.
pub const MORELLO_CAR_ATTACK_RADIUS_M: f32 = 10.0;
/// Direct collision/ramming radius (meters) for smashing a Morello car.
pub const MORELLO_CAR_CONTACT_RADIUS_M: f32 = 4.5;
/// Distance back along `-start_yaw` (meters) to Salieri's bar escape zone.
pub const MORELLO_ESCAPE_DISTANCE_M: f32 = 110.0;
/// Arrival radius (meters) for reaching Salieri's bar escape zone.
pub const MORELLO_ESCAPE_RADIUS_M: f32 = 22.0;

/// Staggered courtyard offsets `(forward_m, right_m)` for the 3 Morello target cars.
const MORELLO_CAR_LOCAL: [[f32; 2]; MORELLO_TOTAL_CARS] = [[16.0, -5.0], [26.0, 5.0], [36.0, -4.0]];

/// Distance ahead along `start_yaw` (meters) to the councilman on the upper deck stage.
pub const PARNIK_COUNCILMAN_DISTANCE_M: f32 = 24.0;
/// Distance behind along `-start_yaw` (meters) to Paulie's stern escape boat.
pub const PARNIK_BOAT_DISTANCE_M: f32 = 18.0;
/// Approach radius (meters) to spot the councilman on stage.
pub const PARNIK_SPOT_RADIUS_M: f32 = 16.0;
/// Attack reach (meters) to eliminate the councilman on stage.
pub const PARNIK_ELIMINATE_RADIUS_M: f32 = 24.0;
/// Arrival radius (meters) to board Paulie's escape boat at the stern.
pub const PARNIK_BOAT_RADIUS_M: f32 = 10.0;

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

fn morello_guard_patrol_xz(car_xz: &[[f32; 2]; MORELLO_TOTAL_CARS], elapsed_ms: u32) -> [f32; 2] {
    let first = [finite_or_zero(car_xz[0][0]), finite_or_zero(car_xz[0][1])];
    let last = [
        finite_or_zero(car_xz[MORELLO_TOTAL_CARS - 1][0]),
        finite_or_zero(car_xz[MORELLO_TOTAL_CARS - 1][1]),
    ];
    let center = [(first[0] + last[0]) * 0.5, (first[1] + last[1]) * 0.5];
    let dx = last[0] - first[0];
    let dz = last[1] - first[1];
    let len = dx.hypot(dz);
    let (dir_x, dir_z) = if len > 1e-3 && len.is_finite() {
        (dx / len, dz / len)
    } else {
        (0.0, 1.0)
    };
    let (norm_x, norm_z) = (-dir_z, dir_x);
    let patrol_offset = ((elapsed_ms as f32) * 0.0008).sin() * 6.0;
    let lateral_offset = 5.5;
    [
        center[0] + dir_x * patrol_offset + norm_x * lateral_offset,
        center[1] + dir_z * patrol_offset + norm_z * lateral_offset,
    ]
}

/// Active phase of Chapter 3 "Molotov Party" (`mise03-morello`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MorelloPhase {
    #[default]
    SmashCars,
    EscapeToSalieri,
    MissionComplete,
}

/// Live runtime state machine for Chapter 3 "Molotov Party" (`mise03-morello`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mise03MorelloState {
    pub active: bool,
    pub phase: MorelloPhase,
    pub car_xz: [[f32; 2]; MORELLO_TOTAL_CARS],
    pub car_destroyed: [bool; MORELLO_TOTAL_CARS],
    pub cars_destroyed_count: usize,
    pub escape_xz: [f32; 2],
    pub guard_xz: [f32; 2],
    pub distance_to_target_m: f32,
    pub elapsed_ms: u32,
    pub toast: Option<(String, u32)>,
}

impl Mise03MorelloState {
    /// Construct initial Chapter 3 "Molotov Party" state for `mission_name`.
    ///
    /// Activates only when `mission_name` matches `"mise03-morello"` case-insensitively,
    /// placing 3 Morello target cars ahead in the courtyard (`16 m`, `26 m`, `36 m` staggered
    /// offsets along `start_yaw`), a patrolling Morello guard nearby, and Salieri's bar escape
    /// point `110 m` back along `-start_yaw`.
    pub fn for_mission(mission_name: &str, start_pos: [f32; 3], start_yaw: f32) -> Self {
        if !mission_name.eq_ignore_ascii_case("mise03-morello") {
            return Self::default();
        }
        let start_xz = [finite_or_zero(start_pos[0]), finite_or_zero(start_pos[2])];
        let yaw = finite_or_zero(start_yaw);
        let (sin_y, cos_y) = yaw.sin_cos();
        let fwd = [sin_y, cos_y];
        let right = [cos_y, -sin_y];

        let mut car_xz = [[0.0_f32; 2]; MORELLO_TOTAL_CARS];
        for (slot, [fwd_m, right_m]) in car_xz.iter_mut().zip(MORELLO_CAR_LOCAL) {
            *slot = [
                start_xz[0] + fwd[0] * fwd_m + right[0] * right_m,
                start_xz[1] + fwd[1] * fwd_m + right[1] * right_m,
            ];
        }

        let escape_xz = project_waypoint_xz(start_xz, yaw, -MORELLO_ESCAPE_DISTANCE_M);
        let guard_xz = morello_guard_patrol_xz(&car_xz, 0);
        let distance_to_target_m = dist_xz(start_xz, car_xz[0]);

        Self {
            active: true,
            phase: MorelloPhase::SmashCars,
            car_xz,
            car_destroyed: [false; MORELLO_TOTAL_CARS],
            cars_destroyed_count: 0,
            escape_xz,
            guard_xz,
            distance_to_target_m,
            elapsed_ms: 0,
            toast: None,
        }
    }

    /// Advance Chapter 3 "Molotov Party" by `dt_ms`.
    pub fn tick(&mut self, dt_ms: u32, player_pos: [f32; 3], attack_triggered: bool, in_car: bool) {
        if !self.active {
            return;
        }
        let _ = in_car;

        if let Some((_, remaining)) = &mut self.toast {
            *remaining = remaining.saturating_sub(dt_ms);
            if *remaining == 0 {
                self.toast = None;
            }
        }

        self.elapsed_ms = self.elapsed_ms.saturating_add(dt_ms);
        self.guard_xz = morello_guard_patrol_xz(&self.car_xz, self.elapsed_ms);

        if self.phase == MorelloPhase::MissionComplete {
            self.distance_to_target_m = 0.0;
            return;
        }

        if !player_pos[0].is_finite() || !player_pos[2].is_finite() {
            return;
        }
        let player_xz = [player_pos[0], player_pos[2]];

        match self.phase {
            MorelloPhase::SmashCars => {
                let mut nearest: Option<(usize, f32)> = None;
                for (i, (&car, &destroyed)) in self
                    .car_xz
                    .iter()
                    .zip(self.car_destroyed.iter())
                    .enumerate()
                {
                    if destroyed {
                        continue;
                    }
                    let d = dist_xz(player_xz, car);
                    if nearest.is_none_or(|(_, best_d)| d < best_d) {
                        nearest = Some((i, d));
                    }
                }

                let Some((idx, nearest_dist)) = nearest else {
                    self.cars_destroyed_count = MORELLO_TOTAL_CARS;
                    self.phase = MorelloPhase::EscapeToSalieri;
                    self.distance_to_target_m = dist_xz(player_xz, self.escape_xz);
                    self.toast = Some((
                        "Všechna auta hoří! Utíkej k Salieriho baru!".to_string(),
                        3200,
                    ));
                    return;
                };

                self.distance_to_target_m = nearest_dist;

                let hit_by_attack = attack_triggered && nearest_dist <= MORELLO_CAR_ATTACK_RADIUS_M;
                let hit_by_contact = nearest_dist <= MORELLO_CAR_CONTACT_RADIUS_M;
                if hit_by_attack || hit_by_contact {
                    self.car_destroyed[idx] = true;
                    self.cars_destroyed_count = self.car_destroyed.iter().filter(|&&d| d).count();

                    if self.cars_destroyed_count >= MORELLO_TOTAL_CARS {
                        self.phase = MorelloPhase::EscapeToSalieri;
                        self.distance_to_target_m = dist_xz(player_xz, self.escape_xz);
                        self.toast = Some((
                            "Všechna auta hoří! Utíkej k Salieriho baru!".to_string(),
                            3200,
                        ));
                    } else {
                        self.toast = Some((
                            format!(
                                "Morellovo auto zničeno ({}/{})!",
                                self.cars_destroyed_count, MORELLO_TOTAL_CARS
                            ),
                            2800,
                        ));
                        let next_dist = self
                            .car_xz
                            .iter()
                            .zip(self.car_destroyed.iter())
                            .filter(|&(_, &destroyed)| !destroyed)
                            .map(|(&car, _)| dist_xz(player_xz, car))
                            .fold(f32::INFINITY, f32::min);
                        if next_dist.is_finite() {
                            self.distance_to_target_m = next_dist;
                        }
                    }
                }
            }
            MorelloPhase::EscapeToSalieri => {
                self.distance_to_target_m = dist_xz(player_xz, self.escape_xz);
                if self.distance_to_target_m <= MORELLO_ESCAPE_RADIUS_M {
                    self.phase = MorelloPhase::MissionComplete;
                    self.distance_to_target_m = 0.0;
                    self.toast = Some((
                        "Dojel jsi zpět k Salieriho baru! Mise splněna!".to_string(),
                        3500,
                    ));
                }
            }
            MorelloPhase::MissionComplete => {}
        }
    }

    /// Czech HUD objective text for Chapter 3 "Molotov Party".
    pub fn objective_text(&self) -> Option<String> {
        if !self.active {
            return None;
        }
        match self.phase {
            MorelloPhase::SmashCars => Some(format!(
                "Molotov Party: Znič Morellova auta na dvoře ({}/{})",
                self.cars_destroyed_count.min(MORELLO_TOTAL_CARS),
                MORELLO_TOTAL_CARS
            )),
            MorelloPhase::EscapeToSalieri => {
                Some("Molotov Party: Utíkej zpět k Salieriho baru!".to_string())
            }
            MorelloPhase::MissionComplete => {
                Some("Molotov Party dokončena — Morellova auta jsou v plamenech!".to_string())
            }
        }
    }

    /// Authentic Czech dialogue subtitle for Chapter 3 "Molotov Party".
    pub fn subtitle_text(&self) -> Option<&'static str> {
        if !self.active {
            return None;
        }
        Some(match self.phase {
            MorelloPhase::SmashCars => match self.cars_destroyed_count {
                0 => "Paulie: Tady máš pálku a Molotovy, Tommy — rozmlať Morellovi všechny tři káry na dvoře!",
                1 => "Paulie: Pěkná práce! Jedna kára hoří, teď se pusť do zbývajících dvou!",
                _ => "Paulie: Už jen poslední auto! Hoď tam Molotov a mizíme!",
            },
            MorelloPhase::EscapeToSalieri => {
                "Paulie: Výborně, dvůr je v plamenech! Šlápni na plyn a jedeme zpátky k Salieriho baru!"
            }
            MorelloPhase::MissionComplete => {
                "Don Salieri: Dobrá práce, hoši. Morello si teď dobře rozmyslí, komu bude vyhrožovat."
            }
        })
    }

    /// Center-screen Czech mission completion banner when Tommy escapes back to Salieri's bar.
    pub fn mission_banner(&self) -> Option<&'static str> {
        (self.active && self.phase == MorelloPhase::MissionComplete)
            .then_some("MISE SPLNĚNA — MOLOTOV PARTY!")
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

    /// World-space `[x, z]` coordinates of all remaining intact Morello cars during `SmashCars`.
    pub fn remaining_car_targets(&self) -> Vec<[f32; 2]> {
        if !self.active || self.phase != MorelloPhase::SmashCars {
            return Vec::new();
        }
        self.car_xz
            .iter()
            .zip(self.car_destroyed.iter())
            .filter(|&(_, &destroyed)| !destroyed)
            .map(|(&pos, _)| pos)
            .collect()
    }

    /// World-space `[x, z]` coordinates of Salieri's bar escape point during `EscapeToSalieri`.
    pub fn escape_target_xz(&self) -> Option<[f32; 2]> {
        (self.active && self.phase == MorelloPhase::EscapeToSalieri).then_some(self.escape_xz)
    }
}

/// Active phase of Chapter 14 "Všechno nejlepší — Parník" (`mise14-parnik`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ParnikPhase {
    #[default]
    FindCouncilman,
    EliminateCouncilman,
    EscapeToBoat,
    MissionComplete,
}

/// Live runtime state machine for Chapter 14 "Všechno nejlepší — Parník" (`mise14-parnik`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mise14ParnikState {
    pub active: bool,
    pub phase: ParnikPhase,
    pub councilman_xz: [f32; 2],
    pub boat_xz: [f32; 2],
    pub distance_to_target_m: f32,
    pub elapsed_ms: u32,
    pub toast: Option<(String, u32)>,
}

impl Mise14ParnikState {
    /// Construct initial Chapter 14 "Všechno nejlepší — Parník" state for `mission_name`.
    ///
    /// Activates only when `mission_name` matches `"mise14-parnik"` case-insensitively,
    /// placing the councilman `24 m` ahead along `start_yaw` (upper deck stage) and Paulie's
    /// escape boat `18 m` behind along `-start_yaw` (stern).
    pub fn for_mission(mission_name: &str, start_pos: [f32; 3], start_yaw: f32) -> Self {
        if !mission_name.eq_ignore_ascii_case("mise14-parnik") {
            return Self::default();
        }
        let start_xz = [finite_or_zero(start_pos[0]), finite_or_zero(start_pos[2])];
        let yaw = finite_or_zero(start_yaw);
        let councilman_xz = project_waypoint_xz(start_xz, yaw, PARNIK_COUNCILMAN_DISTANCE_M);
        let boat_xz = project_waypoint_xz(start_xz, yaw, -PARNIK_BOAT_DISTANCE_M);
        let distance_to_target_m = dist_xz(start_xz, councilman_xz);

        Self {
            active: true,
            phase: ParnikPhase::FindCouncilman,
            councilman_xz,
            boat_xz,
            distance_to_target_m,
            elapsed_ms: 0,
            toast: None,
        }
    }

    /// Advance Chapter 14 "Všechno nejlepší — Parník" by `dt_ms`.
    pub fn tick(&mut self, dt_ms: u32, player_pos: [f32; 3], attack_triggered: bool) {
        if !self.active {
            return;
        }

        if let Some((_, remaining)) = &mut self.toast {
            *remaining = remaining.saturating_sub(dt_ms);
            if *remaining == 0 {
                self.toast = None;
            }
        }

        self.elapsed_ms = self.elapsed_ms.saturating_add(dt_ms);

        if self.phase == ParnikPhase::MissionComplete {
            self.distance_to_target_m = 0.0;
            return;
        }

        if !player_pos[0].is_finite() || !player_pos[2].is_finite() {
            return;
        }
        let player_xz = [player_pos[0], player_pos[2]];

        match self.phase {
            ParnikPhase::FindCouncilman => {
                self.distance_to_target_m = dist_xz(player_xz, self.councilman_xz);
                if self.distance_to_target_m <= PARNIK_SPOT_RADIUS_M {
                    self.phase = ParnikPhase::EliminateCouncilman;
                    self.toast = Some(("Radní je na pódiu! Zneškodni ho!".to_string(), 3000));
                }
            }
            ParnikPhase::EliminateCouncilman => {
                self.distance_to_target_m = dist_xz(player_xz, self.councilman_xz);
                if attack_triggered && self.distance_to_target_m <= PARNIK_ELIMINATE_RADIUS_M {
                    self.phase = ParnikPhase::EscapeToBoat;
                    self.distance_to_target_m = dist_xz(player_xz, self.boat_xz);
                    self.toast = Some((
                        "Radní zneškodněn! Rychle na záď k Paulieho člunu!".to_string(),
                        3200,
                    ));
                }
            }
            ParnikPhase::EscapeToBoat => {
                self.distance_to_target_m = dist_xz(player_xz, self.boat_xz);
                if self.distance_to_target_m <= PARNIK_BOAT_RADIUS_M {
                    self.phase = ParnikPhase::MissionComplete;
                    self.distance_to_target_m = 0.0;
                    self.toast = Some(("Útěk člunem se zdařil! Mise splněna!".to_string(), 3500));
                }
            }
            ParnikPhase::MissionComplete => {}
        }
    }

    /// Czech HUD objective text for Chapter 14 "Všechno nejlepší — Parník".
    pub fn objective_text(&self) -> Option<String> {
        if !self.active {
            return None;
        }
        Some(match self.phase {
            ParnikPhase::FindCouncilman => {
                "Všechno nejlepší: Najdi radního na horní palubě parníku".to_string()
            }
            ParnikPhase::EliminateCouncilman => {
                "Všechno nejlepší: Zneškodni radního na pódiu!".to_string()
            }
            ParnikPhase::EscapeToBoat => {
                "Všechno nejlepší: Uteč na záď k Paulieho člunu!".to_string()
            }
            ParnikPhase::MissionComplete => "Mise splněna — únik z parníku se zdařil!".to_string(),
        })
    }

    /// Authentic Czech dialogue subtitle for Chapter 14 "Všechno nejlepší — Parník".
    pub fn subtitle_text(&self) -> Option<&'static str> {
        if !self.active {
            return None;
        }
        Some(match self.phase {
            ParnikPhase::FindCouncilman => {
                "Tommy: Jsem na palubě parníku Lost Heaven Queen. Musím najít radního u pódia."
            }
            ParnikPhase::EliminateCouncilman => {
                "Radní: Dámy a pánové, děkuji vám za toto vřelé přivítání k mým narozeninám!"
            }
            ParnikPhase::EscapeToBoat => {
                "Paulie: Mám nastartovaný člun u zádi, Tommy! Skákej dolů, než se sem seběhnou bodyguardi!"
            }
            ParnikPhase::MissionComplete => {
                "Paulie: To byla jízda, Tommy! Oslava skončila, mizíme přes řeku do přístavu!"
            }
        })
    }

    /// Center-screen Czech mission completion banner once Tommy reaches Paulie's boat.
    pub fn mission_banner(&self) -> Option<&'static str> {
        (self.active && self.phase == ParnikPhase::MissionComplete)
            .then_some("MISE SPLNĚNA — VŠECHNO NEJLEPŠÍ!")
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

    /// World-space `[x, z]` coordinates of the active steamboat mission waypoint.
    pub fn active_waypoint_xz(&self) -> Option<[f32; 2]> {
        if !self.active {
            return None;
        }
        match self.phase {
            ParnikPhase::FindCouncilman | ParnikPhase::EliminateCouncilman => {
                Some(self.councilman_xz)
            }
            ParnikPhase::EscapeToBoat => Some(self.boat_xz),
            ParnikPhase::MissionComplete => None,
        }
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

        let mut morello = Mise03MorelloState::for_mission("mise04-hotel", [10.0, 0.0, 20.0], 0.5);
        assert!(!morello.active);
        assert_eq!(morello.objective_text(), None);
        assert_eq!(morello.subtitle_text(), None);
        assert_eq!(morello.mission_banner(), None);
        assert_eq!(morello.active_toast(), None);
        assert!(morello.remaining_car_targets().is_empty());
        assert_eq!(morello.escape_target_xz(), None);
        morello.tick(1000, [10.0, 0.0, 20.0], true, false);
        assert!(!morello.active);
        assert_eq!(morello.elapsed_ms, 0);

        let mut parnik = Mise14ParnikState::for_mission("mise15-pristav", [10.0, 0.0, 20.0], 0.5);
        assert!(!parnik.active);
        assert_eq!(parnik.objective_text(), None);
        assert_eq!(parnik.subtitle_text(), None);
        assert_eq!(parnik.mission_banner(), None);
        assert_eq!(parnik.active_toast(), None);
        assert_eq!(parnik.active_waypoint_xz(), None);
        parnik.tick(1000, [10.0, 0.0, 20.0], true);
        assert!(!parnik.active);
        assert_eq!(parnik.elapsed_ms, 0);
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

        let mut morello = Mise03MorelloState::for_mission(
            "mise03-morello",
            [f32::NAN, f32::INFINITY, f32::NEG_INFINITY],
            f32::NAN,
        );
        assert!(morello.active);
        assert!(morello.distance_to_target_m.is_finite());
        assert!(morello.escape_xz[0].is_finite() && morello.escape_xz[1].is_finite());
        assert!(morello.guard_xz[0].is_finite() && morello.guard_xz[1].is_finite());
        for car in &morello.car_xz {
            assert!(car[0].is_finite() && car[1].is_finite());
        }

        morello.tick(500, [f32::NAN, 0.0, f32::INFINITY], true, true);
        assert_eq!(morello.phase, MorelloPhase::SmashCars);
        assert_eq!(morello.cars_destroyed_count, 0);
        assert!(morello.distance_to_target_m.is_finite());
        assert!(morello.guard_xz[0].is_finite() && morello.guard_xz[1].is_finite());

        let mut parnik = Mise14ParnikState::for_mission(
            "mise14-parnik",
            [f32::INFINITY, f32::NAN, f32::NEG_INFINITY],
            f32::NEG_INFINITY,
        );
        assert!(parnik.active);
        assert!(parnik.councilman_xz[0].is_finite() && parnik.councilman_xz[1].is_finite());
        assert!(parnik.boat_xz[0].is_finite() && parnik.boat_xz[1].is_finite());
        assert!(parnik.distance_to_target_m.is_finite());

        parnik.tick(500, [f32::NEG_INFINITY, 0.0, f32::NAN], true);
        assert_eq!(parnik.phase, ParnikPhase::FindCouncilman);
        assert!(parnik.distance_to_target_m.is_finite());
        assert!(parnik.councilman_xz[0].is_finite() && parnik.councilman_xz[1].is_finite());
        assert!(parnik.boat_xz[0].is_finite() && parnik.boat_xz[1].is_finite());
    }

    #[test]
    fn mise03_morello_full_playthrough_and_guard_patrol() {
        let mut morello = Mise03MorelloState::for_mission("MISE03-MORELLO", [0.0, 0.0, 0.0], 0.0);
        assert!(morello.active);
        assert_eq!(morello.phase, MorelloPhase::SmashCars);
        assert_eq!(morello.cars_destroyed_count, 0);
        assert_eq!(morello.car_destroyed, [false; MORELLO_TOTAL_CARS]);
        assert_eq!(morello.remaining_car_targets().len(), MORELLO_TOTAL_CARS);
        assert_eq!(morello.escape_target_xz(), None);
        assert_eq!(morello.mission_banner(), None);
        assert_eq!(morello.active_toast(), None);

        // Verify staggered car placement along +Z (start_yaw = 0): 16 m, 26 m, 36 m ahead,
        // and Salieri escape 110 m behind at (0, -110).
        assert!((morello.car_xz[0][1] - 16.0).abs() < 1e-3);
        assert!((morello.car_xz[1][1] - 26.0).abs() < 1e-3);
        assert!((morello.car_xz[2][1] - 36.0).abs() < 1e-3);
        assert!((morello.escape_xz[0]).abs() < 1e-3);
        assert!((morello.escape_xz[1] + 110.0).abs() < 1e-3);

        let initial_guard = morello.guard_xz;
        let sub0 = morello.subtitle_text().expect("smash subtitle 0");
        assert!(morello.objective_text().unwrap().contains("(0/3)"));

        // Attacking from far away (> 10 m) must NOT destroy a car, while guard patrols gently.
        morello.tick(500, [0.0, 0.0, 0.0], true, false);
        assert_eq!(morello.cars_destroyed_count, 0);
        assert_ne!(morello.guard_xz, initial_guard);
        assert!(dist_xz(initial_guard, morello.guard_xz) < 6.5);

        // Destroy car 0 via attack within 10 m (at 8 m away).
        let car0 = morello.car_xz[0];
        morello.tick(200, [car0[0], 0.0, car0[1] - 8.0], true, false);
        assert!(morello.car_destroyed[0]);
        assert_eq!(morello.cars_destroyed_count, 1);
        assert_eq!(morello.phase, MorelloPhase::SmashCars);
        assert_eq!(
            morello.active_toast(),
            Some("Morellovo auto zničeno (1/3)!")
        );
        assert_eq!(morello.remaining_car_targets().len(), 2);
        let sub1 = morello.subtitle_text().expect("smash subtitle 1");
        assert_ne!(sub0, sub1);

        // Destroy car 1 by walking/driving right into it within 4.5 m (no attack button).
        let car1 = morello.car_xz[1];
        morello.tick(200, [car1[0] + 3.0, 0.0, car1[1]], false, true);
        assert!(morello.car_destroyed[1]);
        assert_eq!(morello.cars_destroyed_count, 2);
        assert_eq!(morello.phase, MorelloPhase::SmashCars);
        assert_eq!(
            morello.active_toast(),
            Some("Morellovo auto zničeno (2/3)!")
        );
        assert_eq!(morello.remaining_car_targets().len(), 1);
        let sub2 = morello.subtitle_text().expect("smash subtitle 2");
        assert_ne!(sub1, sub2);

        // Destroy car 2 via attack -> transitions to EscapeToSalieri.
        let car2 = morello.car_xz[2];
        morello.tick(200, [car2[0], 0.0, car2[1] - 9.0], true, false);
        assert!(morello.car_destroyed[2]);
        assert_eq!(morello.cars_destroyed_count, 3);
        assert_eq!(morello.phase, MorelloPhase::EscapeToSalieri);
        assert_eq!(
            morello.active_toast(),
            Some("Všechna auta hoří! Utíkej k Salieriho baru!")
        );
        assert!(morello.remaining_car_targets().is_empty());
        assert_eq!(morello.escape_target_xz(), Some(morello.escape_xz));
        assert!(morello.objective_text().unwrap().contains("Salieriho baru"));
        assert!(morello.subtitle_text().unwrap().contains("Salieriho baru"));

        // Still 30 m away from Salieri's bar -> stays in EscapeToSalieri.
        let esc = morello.escape_xz;
        morello.tick(500, [esc[0], 0.0, esc[1] + 30.0], false, true);
        assert_eq!(morello.phase, MorelloPhase::EscapeToSalieri);
        assert!((morello.distance_to_target_m - 30.0).abs() < 1e-3);

        // Arrive within 22 m of Salieri's bar -> MissionComplete!
        morello.tick(500, [esc[0], 0.0, esc[1] + 15.0], false, true);
        assert_eq!(morello.phase, MorelloPhase::MissionComplete);
        assert_eq!(morello.distance_to_target_m, 0.0);
        assert_eq!(
            morello.mission_banner(),
            Some("MISE SPLNĚNA — MOLOTOV PARTY!")
        );
        assert_eq!(morello.escape_target_xz(), None);
        assert!(morello.subtitle_text().unwrap().contains("Don Salieri"));

        // Toast decays cleanly after sufficient time.
        morello.tick(5000, [esc[0], 0.0, esc[1]], false, true);
        assert_eq!(morello.active_toast(), None);
        assert_eq!(morello.phase, MorelloPhase::MissionComplete);
    }

    #[test]
    fn mise14_parnik_full_playthrough_and_waypoints() {
        let mut parnik = Mise14ParnikState::for_mission("MISE14-PARNIK", [10.0, 2.0, 20.0], 0.0);
        assert!(parnik.active);
        assert_eq!(parnik.phase, ParnikPhase::FindCouncilman);
        assert_eq!(parnik.mission_banner(), None);
        assert_eq!(parnik.active_toast(), None);

        // Verify councilman 24 m ahead along +Z and boat 18 m behind along -Z.
        assert!((parnik.councilman_xz[0] - 10.0).abs() < 1e-3);
        assert!((parnik.councilman_xz[1] - 44.0).abs() < 1e-3);
        assert!((parnik.boat_xz[0] - 10.0).abs() < 1e-3);
        assert!((parnik.boat_xz[1] - 2.0).abs() < 1e-3);
        assert!((parnik.distance_to_target_m - 24.0).abs() < 1e-3);
        assert_eq!(parnik.active_waypoint_xz(), Some(parnik.councilman_xz));

        let find_sub = parnik.subtitle_text().expect("find subtitle");
        assert!(parnik.objective_text().unwrap().contains("Najdi radního"));

        // Still 20 m away (> 16 m) -> stays in FindCouncilman even if attack is pressed.
        parnik.tick(200, [10.0, 2.0, 24.0], true);
        assert_eq!(parnik.phase, ParnikPhase::FindCouncilman);
        assert!((parnik.distance_to_target_m - 20.0).abs() < 1e-3);

        // Approach within 16 m (12 m away) -> transitions to EliminateCouncilman.
        parnik.tick(200, [10.0, 2.0, 32.0], false);
        assert_eq!(parnik.phase, ParnikPhase::EliminateCouncilman);
        assert_eq!(
            parnik.active_toast(),
            Some("Radní je na pódiu! Zneškodni ho!")
        );
        assert_eq!(parnik.active_waypoint_xz(), Some(parnik.councilman_xz));
        let elim_sub = parnik.subtitle_text().expect("eliminate subtitle");
        assert_ne!(find_sub, elim_sub);
        assert!(parnik
            .objective_text()
            .unwrap()
            .contains("Zneškodni radního"));

        // Attacking from too far (> 24 m) must NOT eliminate the councilman.
        parnik.tick(200, [10.0, 2.0, 15.0], true);
        assert_eq!(parnik.phase, ParnikPhase::EliminateCouncilman);

        // Attacking within 24 m (18 m away) eliminates the councilman -> EscapeToBoat.
        parnik.tick(200, [10.0, 2.0, 26.0], true);
        assert_eq!(parnik.phase, ParnikPhase::EscapeToBoat);
        assert_eq!(
            parnik.active_toast(),
            Some("Radní zneškodněn! Rychle na záď k Paulieho člunu!")
        );
        assert_eq!(parnik.active_waypoint_xz(), Some(parnik.boat_xz));
        let escape_sub = parnik.subtitle_text().expect("escape subtitle");
        assert_ne!(elim_sub, escape_sub);
        assert!(parnik.objective_text().unwrap().contains("člunu"));

        // 15 m away from boat (> 10 m) -> stays in EscapeToBoat.
        parnik.tick(200, [10.0, 2.0, 17.0], false);
        assert_eq!(parnik.phase, ParnikPhase::EscapeToBoat);
        assert!((parnik.distance_to_target_m - 15.0).abs() < 1e-3);

        // Arrive within 10 m of Paulie's boat -> MissionComplete!
        parnik.tick(200, [10.0, 2.0, 8.0], false);
        assert_eq!(parnik.phase, ParnikPhase::MissionComplete);
        assert_eq!(parnik.distance_to_target_m, 0.0);
        assert_eq!(
            parnik.mission_banner(),
            Some("MISE SPLNĚNA — VŠECHNO NEJLEPŠÍ!")
        );
        assert_eq!(parnik.active_waypoint_xz(), None);
        assert!(parnik.subtitle_text().unwrap().contains("Paulie"));

        // Toast decays cleanly after sufficient time.
        parnik.tick(5000, [10.0, 2.0, 2.0], false);
        assert_eq!(parnik.active_toast(), None);
        assert_eq!(parnik.phase, ParnikPhase::MissionComplete);
    }
}
