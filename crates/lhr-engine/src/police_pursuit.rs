//! Host gameplay rules for the three police alert tiers. The session owns
//! road navigation, live officers and presentation. The thresholds and
//! timings here are gameplay tuning, without original-function credit.
//!
//! Pure `#![forbid(unsafe_code)]` gameplay module modeling Lost Heaven's three escalation tiers:
//! 1. **Tier 1 (`PoliceTier::Ticket` / Pokuta)**: triggered by sustained speeding (`> 50 km/h`)
//!    when fine cooldown is zero. Stopping (`< 5 km/h` or on foot) for 800 ms inside the 6 s
//!    compliance window pays `$20` peacefully and clears the alert with a 4 s cooldown.
//!    Exceeding 6 s, accelerating past `65 km/h`, or ramming police escalates to Tier 2.
//! 2. **Tier 2 (`PoliceTier::Arrest` / Zatčení)**: siren active. If an officer closes within
//!    `6.5 m` while the player is slow (`< 5 km/h`), `arrest_progress` fills over `2.5 s`
//!    (`"ZATČENÍ..."`) until `>= 1.0` triggers `busted = true`. Staying `> 85 m` away drains
//!    the 25 s wanted timer and clears the pursuit.
//! 3. **Tier 3 (`PoliceTier::Shootout` / Střelba & Zátarasy)**: triggered by weapon fire,
//!    nearby explosion, or killing an officer. Requests a 3D police roadblock once per escalation
//!    and armed officers (`POLICE_HOSTILE_ID_BASE..`). Evading `> 95 m` for 45 s clears the
//!    pursuit and requests roadblock teardown.

#![forbid(unsafe_code)]

use crate::session_hud_overlay::PoliceAlertKind;

/// Standard Lost Heaven speeding ticket fine in US dollars.
pub const TICKET_FINE_USD: i32 = 20;
/// Compliance window (ms) to pull over and pay a speeding ticket before escalating to Arrest.
pub const TICKET_COMPLIANCE_WINDOW_MS: u32 = 6_000;
/// Continuous low-speed hold duration (ms) required to pay a speeding ticket peacefully.
pub const TICKET_STOP_HOLD_MS: u32 = 800;
/// Duration (ms) for an officer within proximity to fill the arrest meter from `0.0` to `1.0`.
pub const ARREST_FILL_DURATION_MS: u32 = 2_500;
/// Base hostile actor ID reserved for dynamically spawned armed police officers.
pub const POLICE_HOSTILE_ID_BASE: u32 = 300_000;

/// Speed threshold (km/h) above which sustained driving triggers a Tier 1 speeding ticket.
pub const SPEEDING_THRESHOLD_KMH: f32 = 50.0;
/// Sustained speeding duration (ms) above [`SPEEDING_THRESHOLD_KMH`] before issuing a ticket.
pub const SPEEDING_SUSTAIN_MS: u32 = 800;
/// Speed threshold (km/h) during Tier 1 that immediately escalates fleeing to Tier 2 (`Arrest`).
pub const TICKET_FLEE_SPEED_KMH: f32 = 65.0;
/// Speed threshold (km/h) below which the player counts as stopped / slow.
pub const STOP_SPEED_THRESHOLD_KMH: f32 = 5.0;
/// Grace cooldown (ms) after peacefully paying a ticket before speeding can trigger again.
pub const TICKET_COOLDOWN_MS: u32 = 4_000;
/// Maximum officer distance (m) for actively filling the Tier 2 arrest meter.
pub const ARREST_PROXIMITY_M: f32 = 6.5;
/// Decay duration (ms) for the Tier 2 arrest meter when moving away or accelerating.
pub const ARREST_DECAY_DURATION_MS: u32 = 1_500;
/// Minimum officer distance (m) required to decay Tier 2 (`Arrest`) wanted time.
pub const ARREST_EVASION_DISTANCE_M: f32 = 85.0;
/// Evasion duration (ms) required to clear a Tier 2 (`Arrest`) pursuit.
pub const ARREST_EVASION_DURATION_MS: u32 = 25_000;
/// Minimum officer distance (m) required to decay Tier 3 (`Shootout`) wanted time.
pub const SHOOTOUT_EVASION_DISTANCE_M: f32 = 95.0;
/// Evasion duration (ms) required to clear a Tier 3 (`Shootout`) pursuit and pull roadblocks.
pub const SHOOTOUT_EVASION_DURATION_MS: u32 = 45_000;
/// Maximum police witness distance (m) for speeding and red-light ticket offenses.
pub const POLICE_WITNESS_RANGE_M: f32 = 70.0;
/// Horizontal half-width (m) of a deployed `C_irenka` roadblock spike strip.
pub const SPIKE_STRIP_HALF_WIDTH_M: f32 = 3.2;
/// Minimum vehicle rolling speed (m/s) required to puncture tires across a spike strip.
pub const SPIKE_STRIP_MIN_SPEED_MPS: f32 = 1.5;

/// Authentic Czech HUD prompt while pulling over for a Tier 1 speeding ticket.
pub const PROMPT_TICKET: &str = "POLICIE — ZASTAVTE A ZAPLAŤTE POKUTU ($20)";
/// Authentic Czech HUD prompt when witnessed running a red light.
pub const PROMPT_RED_LIGHT_TICKET: &str =
    "POLICIE — JÍZDA NA ČERVENOU! ZASTAVTE A ZAPLAŤTE POKUTU ($20)";
/// Authentic Czech HUD prompt when striking a pedestrian (hit-and-run escalation).
pub const PROMPT_HIT_AND_RUN: &str = "POLICIE — UJETÍ OD NEHODY (SRAŽENÍ CHODCE)!";
/// Authentic Czech HUD prompt while an officer is actively arresting Tommy.
pub const PROMPT_ARRESTING: &str = "ZATČENÍ...";
/// Authentic Czech HUD prompt while wanted for arrest (Tier 2).
pub const PROMPT_ARREST_PURSUIT: &str = "POLICIE — ZATČENÍ!";
/// Authentic Czech HUD prompt during a Tier 3 police shootout & roadblock pursuit.
pub const PROMPT_SHOOTOUT: &str = "POLICIE — STŘELBA A ZÁTARASY!";
/// Authentic Czech HUD prompt once Tommy has been busted.
pub const PROMPT_BUSTED: &str = "ZATČEN!";

/// Escalation level used by the live session, HUD and savegame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum PoliceTier {
    #[default]
    Clear = 0,
    Ticket = 1,
    Arrest = 2,
    Shootout = 3,
}

impl PoliceTier {
    /// Convert from persisted numeric tier (`0..=3`), clamping unknown values to `Clear`.
    pub const fn from_u8(raw: u8) -> Self {
        match raw {
            1 => Self::Ticket,
            2 => Self::Arrest,
            3 => Self::Shootout,
            _ => Self::Clear,
        }
    }

    /// Numeric representation (`0..=3`) for HUD/savegame serialization.
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}

/// Per-frame sensory and gameplay inputs fed into [`PolicePursuitState::tick`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PolicePursuitInput {
    pub dt_ms: u32,
    pub enabled: bool,
    pub in_car: bool,
    pub speed_kmh: f32,
    pub player_pos: [f32; 3],
    pub fired_weapon: bool,
    pub explosion_near: bool,
    pub rammed_police: bool,
    pub killed_officer: bool,
    pub nearest_officer_dist_m: Option<f32>,
    pub cash_usd: i32,
}

/// Discrete gameplay events emitted by [`PolicePursuitState::tick`] and
/// [`PolicePursuitState::step_with_witness`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PolicePursuitEvent {
    pub fine_paid: bool,
    pub fine_deducted_usd: i32,
    pub busted: bool,
    pub escalated_to: Option<PoliceTier>,
    pub spawn_roadblock_requested: bool,
    pub clear_roadblock_requested: bool,
    pub hit_and_run: bool,
    pub red_light_ticket: bool,
    pub toast: Option<&'static str>,
}

/// Alias for [`PolicePursuitEvent`] used by witness-gated pursuit callers.
pub type PolicePursuitEvents = PolicePursuitEvent;

/// Persistent 3-tier Mafia 1 police pursuit controller.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PolicePursuitState {
    tier: PoliceTier,
    speeding_sustain_ms: u32,
    ticket_timer_ms: u32,
    ticket_stop_hold_ms: u32,
    cooldown_ms: u32,
    arrest_progress: f32,
    wanted_time_ms: u32,
    roadblock_active: bool,
    busted: bool,
    fines_paid_count: u32,
    last_crime_pos: Option<[f32; 3]>,
    /// World-space `[x, y, z]` position of an active `C_irenka` roadblock spike strip.
    pub spike_strip_pos: Option<[f32; 3]>,
    /// `true` while a `C_irenka` spike strip is armed across a Tier 3 police roadblock.
    pub spike_strip_active: bool,
}

fn finite_nonneg_f32(value: f32) -> f32 {
    if value.is_finite() {
        value.abs()
    } else {
        0.0
    }
}

fn finite_pos3(pos: [f32; 3]) -> Option<[f32; 3]> {
    (pos[0].is_finite() && pos[1].is_finite() && pos[2].is_finite()).then_some(pos)
}

impl PolicePursuitState {
    /// Construct a fresh, clear police pursuit state.
    pub const fn new() -> Self {
        Self {
            tier: PoliceTier::Clear,
            speeding_sustain_ms: 0,
            ticket_timer_ms: 0,
            ticket_stop_hold_ms: 0,
            cooldown_ms: 0,
            arrest_progress: 0.0,
            wanted_time_ms: 0,
            roadblock_active: false,
            busted: false,
            fines_paid_count: 0,
            last_crime_pos: None,
            spike_strip_pos: None,
            spike_strip_active: false,
        }
    }

    /// Cleanly reset all pursuit timers, meters, roadblock flags, and busted state (e.g. on retry `R`).
    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// Restore saved pursuit tier and normalized progress (`0.0..=1.0`) from a savegame snapshot.
    pub fn restore_from_save(&mut self, tier_raw: u8, progress: f32) {
        self.reset();
        let p = if progress.is_finite() {
            progress.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.tier = PoliceTier::from_u8(tier_raw);
        match self.tier {
            PoliceTier::Clear => {}
            PoliceTier::Ticket => {
                let elapsed = (p * (TICKET_COMPLIANCE_WINDOW_MS as f32)).round() as u32;
                self.ticket_timer_ms = TICKET_COMPLIANCE_WINDOW_MS.saturating_sub(elapsed).max(1);
            }
            PoliceTier::Arrest => {
                let remaining = (p * (ARREST_EVASION_DURATION_MS as f32)).round() as u32;
                self.wanted_time_ms = remaining.clamp(1, ARREST_EVASION_DURATION_MS);
            }
            PoliceTier::Shootout => {
                let remaining = (p * (SHOOTOUT_EVASION_DURATION_MS as f32)).round() as u32;
                self.wanted_time_ms = remaining.clamp(1, SHOOTOUT_EVASION_DURATION_MS);
                // Keep `roadblock_active = false` until live 3D roadblock entities are
                // actually spawned so state never desyncs from the scene.
                self.roadblock_active = false;
            }
        }
    }

    /// Update whether a live 3D Tier 3 police roadblock is currently deployed in the world.
    pub fn set_roadblock_active(&mut self, active: bool) {
        self.roadblock_active = active;
        if !active {
            self.clear_spike_strip();
        }
    }

    /// Deploy an armed `C_irenka` spike strip at `pos` (typically ahead of a Tier 3 roadblock).
    pub fn deploy_spike_strip(&mut self, pos: [f32; 3]) -> bool {
        if let Some(valid) = finite_pos3(pos) {
            self.spike_strip_pos = Some(valid);
            self.spike_strip_active = true;
            true
        } else {
            false
        }
    }

    /// Disarm and clear any active `C_irenka` spike strip.
    pub fn clear_spike_strip(&mut self) {
        self.spike_strip_active = false;
        self.spike_strip_pos = None;
    }

    /// Check whether a moving vehicle at `car_pos` crosses an armed `C_irenka` spike strip,
    /// puncturing tires once on contact and disarming the strip.
    pub fn check_spike_strip_puncture(&mut self, car_pos: [f32; 3], speed_mps: f32) -> bool {
        if !self.spike_strip_active {
            return false;
        }
        let Some(strip_pos) = self.spike_strip_pos.and_then(finite_pos3) else {
            return false;
        };
        let Some(pos) = finite_pos3(car_pos) else {
            return false;
        };
        if !speed_mps.is_finite() || speed_mps.abs() < SPIKE_STRIP_MIN_SPEED_MPS {
            return false;
        }
        if (pos[1] - strip_pos[1]).abs() > 2.5 {
            return false;
        }
        let dist_xz = (pos[0] - strip_pos[0]).hypot(pos[2] - strip_pos[2]);
        if dist_xz.is_finite() && dist_xz <= SPIKE_STRIP_HALF_WIDTH_M {
            self.spike_strip_active = false;
            true
        } else {
            false
        }
    }

    /// Witness-gated police pursuit step.
    ///
    /// - Speeding tickets (Tier 1) and red-light offenses only escalate when a police
    ///   officer/cruiser is within [`POLICE_WITNESS_RANGE_M`] (`<= 70.0 m`).
    /// - `hit_pedestrian` triggers immediate Tier 2 (`Arrest`) hit-and-run escalation.
    /// - `gun_fired` triggers immediate Tier 3 (`Shootout`) escalation and roadblock request.
    #[allow(clippy::too_many_arguments)]
    pub fn step_with_witness(
        &mut self,
        dt_ms: u32,
        speed_kmh: f32,
        limit_kmh: f32,
        nearest_police_dist_m: f32,
        gun_fired: bool,
        hit_pedestrian: bool,
        ran_red_light: bool,
    ) -> PolicePursuitEvents {
        self.step_with_witness_with_cash(
            dt_ms,
            speed_kmh,
            limit_kmh,
            nearest_police_dist_m,
            gun_fired,
            hit_pedestrian,
            ran_red_light,
            TICKET_FINE_USD,
        )
    }

    /// Witness-gated police pursuit step with explicit `$20` fine cash guard
    /// (`cash_usd >= 20` for full fine, never deducting below `$0`).
    #[allow(clippy::too_many_arguments)]
    pub fn step_with_witness_with_cash(
        &mut self,
        dt_ms: u32,
        speed_kmh: f32,
        limit_kmh: f32,
        nearest_police_dist_m: f32,
        gun_fired: bool,
        hit_pedestrian: bool,
        ran_red_light: bool,
        cash_usd: i32,
    ) -> PolicePursuitEvents {
        let mut event = PolicePursuitEvent::default();
        if self.busted {
            return event;
        }

        let speed = finite_nonneg_f32(speed_kmh);
        let limit = if limit_kmh.is_finite() && limit_kmh > 0.0 {
            limit_kmh
        } else {
            SPEEDING_THRESHOLD_KMH
        };
        let police_dist = (nearest_police_dist_m.is_finite() && nearest_police_dist_m >= 0.0)
            .then_some(nearest_police_dist_m);
        let witnessed = police_dist.is_some_and(|d| d <= POLICE_WITNESS_RANGE_M);

        self.cooldown_ms = self.cooldown_ms.saturating_sub(dt_ms);

        // 1. Gunfire escalates immediately to Tier 3 (`Shootout`) and requests roadblock/spikes.
        if gun_fired {
            let was_shootout = self.tier == PoliceTier::Shootout;
            self.tier = PoliceTier::Shootout;
            self.speeding_sustain_ms = 0;
            self.ticket_timer_ms = 0;
            self.ticket_stop_hold_ms = 0;
            self.arrest_progress = 0.0;
            self.wanted_time_ms = SHOOTOUT_EVASION_DURATION_MS;
            if !self.roadblock_active {
                self.roadblock_active = true;
                event.spawn_roadblock_requested = true;
            }
            if !was_shootout {
                event.escalated_to = Some(PoliceTier::Shootout);
                event.toast = Some("POLICIE: STŘELBA — ZÁTARASY AKTIVNÍ!");
            }
            return event;
        }

        // 2. Hit-and-run (`hit_pedestrian`) escalates immediately to Tier 2 (`Arrest`).
        if hit_pedestrian {
            event.hit_and_run = true;
            match self.tier {
                PoliceTier::Clear | PoliceTier::Ticket => {
                    self.enter_arrest(&mut event, PROMPT_HIT_AND_RUN);
                    return event;
                }
                PoliceTier::Arrest => {
                    self.wanted_time_ms = ARREST_EVASION_DURATION_MS;
                }
                PoliceTier::Shootout => {
                    self.wanted_time_ms = SHOOTOUT_EVASION_DURATION_MS;
                }
            }
        }

        // 3. Witness-gated red-light infraction triggers Tier 1 Ticket only if police <= 70m.
        if ran_red_light && witnessed && self.tier == PoliceTier::Clear && self.cooldown_ms == 0 {
            self.tier = PoliceTier::Ticket;
            self.speeding_sustain_ms = 0;
            self.ticket_timer_ms = TICKET_COMPLIANCE_WINDOW_MS;
            self.ticket_stop_hold_ms = 0;
            event.escalated_to = Some(PoliceTier::Ticket);
            event.red_light_ticket = true;
            event.toast = Some(PROMPT_RED_LIGHT_TICKET);
            return event;
        }

        if dt_ms == 0 {
            return event;
        }

        match self.tier {
            PoliceTier::Clear => {
                if self.cooldown_ms == 0 && witnessed && speed > limit {
                    self.speeding_sustain_ms = self.speeding_sustain_ms.saturating_add(dt_ms);
                    if self.speeding_sustain_ms >= SPEEDING_SUSTAIN_MS {
                        self.tier = PoliceTier::Ticket;
                        self.speeding_sustain_ms = 0;
                        self.ticket_timer_ms = TICKET_COMPLIANCE_WINDOW_MS;
                        self.ticket_stop_hold_ms = 0;
                        event.escalated_to = Some(PoliceTier::Ticket);
                        event.toast = Some(PROMPT_TICKET);
                    }
                } else {
                    self.speeding_sustain_ms = self
                        .speeding_sustain_ms
                        .saturating_sub(dt_ms.saturating_mul(2));
                }
            }
            PoliceTier::Ticket => {
                let flee_threshold = (limit + 15.0).max(TICKET_FLEE_SPEED_KMH);
                if speed > flee_threshold {
                    self.enter_arrest(&mut event, "POLICIE: ÚTĚK — ZATČENÍ!");
                    return event;
                }

                if speed < STOP_SPEED_THRESHOLD_KMH {
                    self.ticket_stop_hold_ms = self.ticket_stop_hold_ms.saturating_add(dt_ms);
                } else {
                    self.ticket_stop_hold_ms = self.ticket_stop_hold_ms.saturating_sub(dt_ms);
                }

                self.ticket_timer_ms = self.ticket_timer_ms.saturating_sub(dt_ms);

                if self.ticket_stop_hold_ms >= TICKET_STOP_HOLD_MS {
                    let fine_deducted = if cash_usd >= TICKET_FINE_USD {
                        TICKET_FINE_USD
                    } else {
                        cash_usd.max(0)
                    };
                    self.tier = PoliceTier::Clear;
                    self.ticket_timer_ms = 0;
                    self.ticket_stop_hold_ms = 0;
                    self.speeding_sustain_ms = 0;
                    self.cooldown_ms = TICKET_COOLDOWN_MS;
                    self.fines_paid_count = self.fines_paid_count.saturating_add(1);
                    event.fine_paid = true;
                    event.fine_deducted_usd = fine_deducted;
                    event.toast = Some(if fine_deducted >= TICKET_FINE_USD {
                        "Pokuta zaplacena (-$20)"
                    } else {
                        "Pokuta zaplacena"
                    });
                } else if self.ticket_timer_ms == 0 {
                    self.enter_arrest(&mut event, "POLICIE: ZATČENÍ!");
                }
            }
            PoliceTier::Arrest => {
                let officer_close = police_dist.is_some_and(|dist| dist <= ARREST_PROXIMITY_M);
                let player_slow = speed < STOP_SPEED_THRESHOLD_KMH;
                if officer_close && player_slow {
                    let delta = (dt_ms as f32) / (ARREST_FILL_DURATION_MS as f32);
                    self.arrest_progress = (self.arrest_progress + delta).clamp(0.0, 1.0);
                    self.wanted_time_ms = ARREST_EVASION_DURATION_MS;
                    if self.arrest_progress >= 1.0 {
                        self.busted = true;
                        event.busted = true;
                        event.toast = Some("ZATČEN! Stiskni R pro opakování.");
                        return event;
                    }
                } else {
                    let decay = (dt_ms as f32) / (ARREST_DECAY_DURATION_MS as f32);
                    self.arrest_progress = (self.arrest_progress - decay).clamp(0.0, 1.0);
                }

                let evading = police_dist.is_none_or(|dist| dist > ARREST_EVASION_DISTANCE_M);
                if evading {
                    self.wanted_time_ms = self.wanted_time_ms.saturating_sub(dt_ms);
                    if self.wanted_time_ms == 0 {
                        self.tier = PoliceTier::Clear;
                        self.arrest_progress = 0.0;
                        event.toast = Some("Policii jsi unikl.");
                    }
                } else {
                    self.wanted_time_ms = ARREST_EVASION_DURATION_MS;
                }
            }
            PoliceTier::Shootout => {
                let evading = police_dist.is_none_or(|dist| dist > SHOOTOUT_EVASION_DISTANCE_M);
                if evading {
                    self.wanted_time_ms = self.wanted_time_ms.saturating_sub(dt_ms);
                    if self.wanted_time_ms == 0 {
                        self.tier = PoliceTier::Clear;
                        self.arrest_progress = 0.0;
                        if self.roadblock_active {
                            self.roadblock_active = false;
                            self.clear_spike_strip();
                            event.clear_roadblock_requested = true;
                        }
                        event.toast = Some("Policii jsi unikl — zátarasy staženy.");
                    }
                } else {
                    self.wanted_time_ms = SHOOTOUT_EVASION_DURATION_MS;
                }
            }
        }

        event
    }

    /// Unified live-session automatic pursuit step combining:
    /// - Witness-gated Tier 1 speeding (`nearest_witness_dist_m <= POLICE_WITNESS_RANGE_M`),
    /// - Immediate Tier 2 hit-and-run escalation from Clear/Ticket,
    /// - Tier 2/3 hit-and-run routed cleanly through [`Self::tick_with_patrol_distance`] so
    ///   ONLY dismounted officers (`input.nearest_officer_dist_m`) can advance arrest bars
    ///   (unoccupied parked police cruisers never advance arrest progress), and
    /// - Cash-guarded `$20` fine deduction (`cash_usd >= 20`, never deducting below `$0`).
    pub(crate) fn tick_with_witness_and_patrol(
        &mut self,
        input: PolicePursuitInput,
        patrol_distance_m: Option<f32>,
        nearest_witness_dist_m: Option<f32>,
        hit_pedestrian: bool,
    ) -> PolicePursuitEvent {
        if !input.enabled || self.busted {
            return PolicePursuitEvent::default();
        }

        // Immediate Tier 3 triggers always take priority via `tick_with_patrol_distance`.
        if input.fired_weapon || input.explosion_near || input.killed_officer {
            return self.tick_with_patrol_distance(input, patrol_distance_m);
        }

        if hit_pedestrian {
            if matches!(self.tier, PoliceTier::Clear | PoliceTier::Ticket) {
                let mut event = PolicePursuitEvent {
                    hit_and_run: true,
                    ..Default::default()
                };
                self.cooldown_ms = self.cooldown_ms.saturating_sub(input.dt_ms);
                if let Some(pos) = finite_pos3(input.player_pos) {
                    self.last_crime_pos = Some(pos);
                }
                self.enter_arrest(&mut event, PROMPT_HIT_AND_RUN);
                return event;
            }
            // Tier 2 (`Arrest`) / Tier 3 (`Shootout`): route cleanly through
            // `tick_with_patrol_distance` so officer-only arrest proximity applies,
            // then refresh wanted duration for the hit-and-run offense.
            let mut event = self.tick_with_patrol_distance(input, patrol_distance_m);
            event.hit_and_run = true;
            if let Some(pos) = finite_pos3(input.player_pos) {
                self.last_crime_pos = Some(pos);
            }
            if !event.busted {
                match self.tier {
                    PoliceTier::Arrest => {
                        self.wanted_time_ms = ARREST_EVASION_DURATION_MS;
                    }
                    PoliceTier::Shootout => {
                        self.wanted_time_ms = SHOOTOUT_EVASION_DURATION_MS;
                    }
                    PoliceTier::Clear | PoliceTier::Ticket => {
                        self.enter_arrest(&mut event, PROMPT_HIT_AND_RUN);
                    }
                }
            }
            return event;
        }

        // Witness-gate Tier 1 speeding in `Clear` state without bypassing
        // `tick_with_patrol_distance` for active Ticket/Arrest/Shootout tiers.
        if self.tier == PoliceTier::Clear && !input.rammed_police {
            let witnessed = nearest_witness_dist_m
                .is_some_and(|d| d.is_finite() && (0.0..=POLICE_WITNESS_RANGE_M).contains(&d));
            let mut gated = input;
            if !witnessed {
                gated.speed_kmh = 0.0;
            }
            return self.tick_with_patrol_distance(gated, patrol_distance_m);
        }

        self.tick_with_patrol_distance(input, patrol_distance_m)
    }

    /// Advance the 3-tier police pursuit state machine by one frame.
    pub fn tick(&mut self, input: PolicePursuitInput) -> PolicePursuitEvent {
        self.tick_with_patrol_distance(input, None)
    }

    /// An occupied cruiser can keep a pursuit alive. Only an officer on
    /// foot can make an arrest, and only while the player is stationary.
    pub(crate) fn tick_with_patrol_distance(
        &mut self,
        input: PolicePursuitInput,
        patrol_distance_m: Option<f32>,
    ) -> PolicePursuitEvent {
        let mut event = PolicePursuitEvent::default();

        if !input.enabled || self.busted {
            return event;
        }

        let dt_ms = input.dt_ms;
        let speed_kmh = finite_nonneg_f32(input.speed_kmh);
        let nearest_officer_dist_m = input
            .nearest_officer_dist_m
            .filter(|d| d.is_finite() && *d >= 0.0);
        let nearest_response_m = nearest_officer_dist_m
            .into_iter()
            .chain(patrol_distance_m.filter(|d| d.is_finite() && *d >= 0.0))
            .reduce(f32::min);

        self.cooldown_ms = self.cooldown_ms.saturating_sub(dt_ms);

        // 1. Immediate Tier 3 (`Shootout`) triggers: weapon discharge, nearby explosion, or officer killed.
        if input.fired_weapon || input.explosion_near || input.killed_officer {
            if let Some(pos) = finite_pos3(input.player_pos) {
                self.last_crime_pos = Some(pos);
            }
            let was_shootout = self.tier == PoliceTier::Shootout;
            self.tier = PoliceTier::Shootout;
            self.speeding_sustain_ms = 0;
            self.ticket_timer_ms = 0;
            self.ticket_stop_hold_ms = 0;
            self.arrest_progress = 0.0;
            self.wanted_time_ms = SHOOTOUT_EVASION_DURATION_MS;
            if !self.roadblock_active {
                self.roadblock_active = true;
                event.spawn_roadblock_requested = true;
            }
            if !was_shootout {
                event.escalated_to = Some(PoliceTier::Shootout);
                event.toast = Some("POLICIE: STŘELBA — ZÁTARASY AKTIVNÍ!");
            }
            return event;
        }

        // 2. Police vehicle ramming immediately escalates Clear/Ticket to Tier 2 (`Arrest`)
        //    and refreshes wanted duration when already pursued.
        if input.rammed_police {
            if let Some(pos) = finite_pos3(input.player_pos) {
                self.last_crime_pos = Some(pos);
            }
            match self.tier {
                PoliceTier::Clear | PoliceTier::Ticket => {
                    self.enter_arrest(&mut event, "POLICIE: ZATČENÍ!");
                    return event;
                }
                PoliceTier::Arrest => {
                    self.wanted_time_ms = ARREST_EVASION_DURATION_MS;
                }
                PoliceTier::Shootout => {
                    self.wanted_time_ms = SHOOTOUT_EVASION_DURATION_MS;
                }
            }
        }

        // 3. Zero-dt ticks do not advance continuous timers or meters.
        if dt_ms == 0 {
            return event;
        }

        match self.tier {
            PoliceTier::Clear => {
                if self.cooldown_ms == 0 && input.in_car && speed_kmh > SPEEDING_THRESHOLD_KMH {
                    self.speeding_sustain_ms = self.speeding_sustain_ms.saturating_add(dt_ms);
                    if self.speeding_sustain_ms >= SPEEDING_SUSTAIN_MS {
                        self.tier = PoliceTier::Ticket;
                        self.speeding_sustain_ms = 0;
                        self.ticket_timer_ms = TICKET_COMPLIANCE_WINDOW_MS;
                        self.ticket_stop_hold_ms = 0;
                        if let Some(pos) = finite_pos3(input.player_pos) {
                            self.last_crime_pos = Some(pos);
                        }
                        event.escalated_to = Some(PoliceTier::Ticket);
                        event.toast = Some(PROMPT_TICKET);
                    }
                } else {
                    self.speeding_sustain_ms = self
                        .speeding_sustain_ms
                        .saturating_sub(dt_ms.saturating_mul(2));
                }
            }
            PoliceTier::Ticket => {
                // Accelerating past 65 km/h while pulled over counts as fleeing -> Tier 2 Arrest.
                if input.in_car && speed_kmh > TICKET_FLEE_SPEED_KMH {
                    if let Some(pos) = finite_pos3(input.player_pos) {
                        self.last_crime_pos = Some(pos);
                    }
                    self.enter_arrest(&mut event, "POLICIE: ÚTĚK — ZATČENÍ!");
                    return event;
                }

                let compliant_stop = !input.in_car || speed_kmh < STOP_SPEED_THRESHOLD_KMH;
                if compliant_stop {
                    self.ticket_stop_hold_ms = self.ticket_stop_hold_ms.saturating_add(dt_ms);
                } else {
                    self.ticket_stop_hold_ms = self.ticket_stop_hold_ms.saturating_sub(dt_ms);
                }

                self.ticket_timer_ms = self.ticket_timer_ms.saturating_sub(dt_ms);

                if self.ticket_stop_hold_ms >= TICKET_STOP_HOLD_MS {
                    let fine_deducted = if input.cash_usd >= TICKET_FINE_USD {
                        TICKET_FINE_USD
                    } else {
                        input.cash_usd.max(0)
                    };
                    self.tier = PoliceTier::Clear;
                    self.ticket_timer_ms = 0;
                    self.ticket_stop_hold_ms = 0;
                    self.speeding_sustain_ms = 0;
                    self.cooldown_ms = TICKET_COOLDOWN_MS;
                    self.fines_paid_count = self.fines_paid_count.saturating_add(1);
                    event.fine_paid = true;
                    event.fine_deducted_usd = fine_deducted;
                    event.toast = Some(if fine_deducted >= TICKET_FINE_USD {
                        "Pokuta zaplacena (-$20)"
                    } else {
                        "Pokuta zaplacena"
                    });
                } else if self.ticket_timer_ms == 0 {
                    if let Some(pos) = finite_pos3(input.player_pos) {
                        self.last_crime_pos = Some(pos);
                    }
                    self.enter_arrest(&mut event, "POLICIE: ZATČENÍ!");
                }
            }
            PoliceTier::Arrest => {
                let officer_close =
                    nearest_officer_dist_m.is_some_and(|dist| dist <= ARREST_PROXIMITY_M);
                let player_slow = speed_kmh < STOP_SPEED_THRESHOLD_KMH;

                if officer_close && player_slow {
                    let delta = (dt_ms as f32) / (ARREST_FILL_DURATION_MS as f32);
                    self.arrest_progress = (self.arrest_progress + delta).clamp(0.0, 1.0);
                    self.wanted_time_ms = ARREST_EVASION_DURATION_MS;
                    if self.arrest_progress >= 1.0 {
                        self.busted = true;
                        event.busted = true;
                        event.toast = Some("ZATČEN! Stiskni R pro opakování.");
                        return event;
                    }
                } else {
                    let decay = (dt_ms as f32) / (ARREST_DECAY_DURATION_MS as f32);
                    self.arrest_progress = (self.arrest_progress - decay).clamp(0.0, 1.0);
                }

                let evading =
                    nearest_response_m.is_none_or(|dist| dist > ARREST_EVASION_DISTANCE_M);
                if evading {
                    self.wanted_time_ms = self.wanted_time_ms.saturating_sub(dt_ms);
                    if self.wanted_time_ms == 0 {
                        self.tier = PoliceTier::Clear;
                        self.arrest_progress = 0.0;
                        event.toast = Some("Policii jsi unikl.");
                    }
                } else {
                    self.wanted_time_ms = ARREST_EVASION_DURATION_MS;
                }
            }
            PoliceTier::Shootout => {
                let evading =
                    nearest_response_m.is_none_or(|dist| dist > SHOOTOUT_EVASION_DISTANCE_M);
                if evading {
                    self.wanted_time_ms = self.wanted_time_ms.saturating_sub(dt_ms);
                    if self.wanted_time_ms == 0 {
                        self.tier = PoliceTier::Clear;
                        self.arrest_progress = 0.0;
                        if self.roadblock_active {
                            self.roadblock_active = false;
                            self.clear_spike_strip();
                            event.clear_roadblock_requested = true;
                        }
                        event.toast = Some("Policii jsi unikl — zátarasy staženy.");
                    }
                } else {
                    self.wanted_time_ms = SHOOTOUT_EVASION_DURATION_MS;
                }
            }
        }

        event
    }

    /// A manager request can upgrade a ticket. Repeated orders must not
    /// restart an arrest meter or demote a shootout.
    pub(crate) fn request_script_arrest(&mut self, pos: [f32; 3]) -> bool {
        if self.busted || self.tier >= PoliceTier::Arrest {
            return false;
        }
        self.last_crime_pos = finite_pos3(pos);
        self.start_arrest();
        true
    }

    pub(crate) fn withdraw_script_arrest(&mut self) -> bool {
        if self.busted || self.tier != PoliceTier::Arrest {
            return false;
        }
        self.tier = PoliceTier::Clear;
        self.arrest_progress = 0.0;
        self.wanted_time_ms = 0;
        true
    }

    fn start_arrest(&mut self) {
        self.tier = PoliceTier::Arrest;
        self.speeding_sustain_ms = 0;
        self.ticket_timer_ms = 0;
        self.ticket_stop_hold_ms = 0;
        self.arrest_progress = 0.0;
        self.wanted_time_ms = ARREST_EVASION_DURATION_MS;
    }

    fn enter_arrest(&mut self, event: &mut PolicePursuitEvent, toast: &'static str) {
        self.start_arrest();
        event.escalated_to = Some(PoliceTier::Arrest);
        event.toast = Some(toast);
    }

    /// Current police escalation tier.
    pub const fn tier(&self) -> PoliceTier {
        self.tier
    }

    /// Mapped HUD badge alert kind for [`crate::session_hud_overlay::LiveHudTelemetry`].
    pub const fn alert_kind(&self) -> PoliceAlertKind {
        match self.tier {
            PoliceTier::Clear => PoliceAlertKind::None,
            PoliceTier::Ticket => PoliceAlertKind::Speeding,
            PoliceTier::Arrest | PoliceTier::Shootout => PoliceAlertKind::Wanted,
        }
    }

    /// Normalized pursuit meter (`0.0..=1.0`) for the top-center Mafia police HUD badge.
    pub fn progress(&self) -> f32 {
        match self.tier {
            PoliceTier::Clear => 0.0,
            PoliceTier::Ticket => {
                let elapsed = TICKET_COMPLIANCE_WINDOW_MS.saturating_sub(self.ticket_timer_ms);
                ((elapsed as f32) / (TICKET_COMPLIANCE_WINDOW_MS as f32)).clamp(0.0, 1.0)
            }
            PoliceTier::Arrest => {
                let wanted_ratio = ((self.wanted_time_ms as f32)
                    / (ARREST_EVASION_DURATION_MS as f32))
                    .clamp(0.0, 1.0);
                wanted_ratio.max(self.arrest_progress.clamp(0.0, 1.0))
            }
            PoliceTier::Shootout => ((self.wanted_time_ms as f32)
                / (SHOOTOUT_EVASION_DURATION_MS as f32))
                .clamp(0.0, 1.0),
        }
    }

    /// Normalized Tier 2 arrest meter fill (`0.0..=1.0`).
    pub fn arrest_progress(&self) -> f32 {
        self.arrest_progress.clamp(0.0, 1.0)
    }

    /// Active localized Czech police prompt for HUD display.
    pub fn prompt(&self) -> Option<&'static str> {
        if self.busted {
            return Some(PROMPT_BUSTED);
        }
        match self.tier {
            PoliceTier::Clear => None,
            PoliceTier::Ticket => Some(PROMPT_TICKET),
            PoliceTier::Arrest => {
                if self.arrest_progress > 0.0 {
                    Some(PROMPT_ARRESTING)
                } else {
                    Some(PROMPT_ARREST_PURSUIT)
                }
            }
            PoliceTier::Shootout => Some(PROMPT_SHOOTOUT),
        }
    }

    /// Whether Tommy has been arrested (`arrest_progress >= 1.0`).
    pub const fn is_busted(&self) -> bool {
        self.busted
    }

    /// Whether police sirens should actively wail (Tier 2 `Arrest` and Tier 3 `Shootout`).
    pub const fn siren_active(&self) -> bool {
        matches!(self.tier, PoliceTier::Arrest | PoliceTier::Shootout) && !self.busted
    }

    /// Whether a Tier 3 police roadblock is currently deployed in the world.
    pub const fn roadblock_active(&self) -> bool {
        self.roadblock_active
    }

    /// Remaining Tier 1 ticket compliance countdown in milliseconds.
    pub const fn ticket_remaining_ms(&self) -> u32 {
        self.ticket_timer_ms
    }

    /// Remaining Tier 2/3 wanted evasion countdown in milliseconds.
    pub const fn wanted_remaining_ms(&self) -> u32 {
        self.wanted_time_ms
    }

    /// Remaining post-ticket grace cooldown in milliseconds.
    pub const fn cooldown_remaining_ms(&self) -> u32 {
        self.cooldown_ms
    }

    /// Total number of speeding tickets paid peacefully during this session.
    pub const fn fines_paid_count(&self) -> u32 {
        self.fines_paid_count
    }

    /// Last finite world position where a crime/escalation occurred.
    pub const fn last_crime_pos(&self) -> Option<[f32; 3]> {
        self.last_crime_pos
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_input(dt_ms: u32) -> PolicePursuitInput {
        PolicePursuitInput {
            dt_ms,
            enabled: true,
            in_car: true,
            speed_kmh: 0.0,
            player_pos: [10.0, 0.0, 20.0],
            fired_weapon: false,
            explosion_near: false,
            rammed_police: false,
            killed_officer: false,
            nearest_officer_dist_m: None,
            cash_usd: 500,
        }
    }

    #[test]
    fn tier1_speeding_compliance_pays_fine_and_sets_cooldown() {
        let mut police = PolicePursuitState::new();
        assert_eq!(police.tier(), PoliceTier::Clear);
        assert_eq!(police.alert_kind(), PoliceAlertKind::None);
        assert!(!police.siren_active());
        assert_eq!(police.prompt(), None);

        // Drive 58 km/h for 400 ms -> not yet sustained enough.
        let mut inp = base_input(400);
        inp.speed_kmh = 58.0;
        let ev1 = police.tick(inp);
        assert_eq!(ev1.escalated_to, None);
        assert_eq!(police.tier(), PoliceTier::Clear);

        // Another 400 ms at 58 km/h -> reaches SPEEDING_SUSTAIN_MS -> Tier 1 Ticket!
        let ev2 = police.tick(inp);
        assert_eq!(ev2.escalated_to, Some(PoliceTier::Ticket));
        assert_eq!(police.tier(), PoliceTier::Ticket);
        assert_eq!(police.alert_kind(), PoliceAlertKind::Speeding);
        assert_eq!(police.prompt(), Some(PROMPT_TICKET));
        assert_eq!(police.ticket_remaining_ms(), TICKET_COMPLIANCE_WINDOW_MS);
        assert!(!police.siren_active());

        // Slow down and hold < 5 km/h for 400 ms -> still paying.
        let mut stop_inp = base_input(400);
        stop_inp.speed_kmh = 2.0;
        let ev3 = police.tick(stop_inp);
        assert!(!ev3.fine_paid);
        assert_eq!(police.tier(), PoliceTier::Ticket);

        // Another 400 ms stopped -> reaches 800 ms hold inside 6 s window -> fine paid!
        let ev4 = police.tick(stop_inp);
        assert!(ev4.fine_paid);
        assert_eq!(ev4.fine_deducted_usd, TICKET_FINE_USD);
        assert_eq!(police.tier(), PoliceTier::Clear);
        assert_eq!(police.alert_kind(), PoliceAlertKind::None);
        assert_eq!(police.cooldown_remaining_ms(), TICKET_COOLDOWN_MS);
        assert_eq!(police.fines_paid_count(), 1);

        // Speeding immediately during 4 s cooldown must NOT re-trigger a ticket.
        let mut cooldown_speed = base_input(1_500);
        cooldown_speed.speed_kmh = 60.0;
        let ev5 = police.tick(cooldown_speed);
        assert_eq!(ev5.escalated_to, None);
        assert_eq!(police.tier(), PoliceTier::Clear);
    }

    #[test]
    fn tier1_fleeing_or_timeout_or_ramming_escalates_to_tier2_arrest() {
        // Case A: Accelerating > 65 km/h escalates immediately to Arrest.
        let mut police = PolicePursuitState::new();
        let mut speed = base_input(SPEEDING_SUSTAIN_MS);
        speed.speed_kmh = 56.0;
        let _ = police.tick(speed);
        assert_eq!(police.tier(), PoliceTier::Ticket);

        let mut flee = base_input(100);
        flee.speed_kmh = 72.0;
        let ev_flee = police.tick(flee);
        assert_eq!(ev_flee.escalated_to, Some(PoliceTier::Arrest));
        assert_eq!(police.tier(), PoliceTier::Arrest);
        assert_eq!(police.alert_kind(), PoliceAlertKind::Wanted);
        assert!(police.siren_active());

        // Case B: Exceeding 6 s compliance window without stopping escalates to Arrest.
        police.reset();
        let _ = police.tick(speed);
        assert_eq!(police.tier(), PoliceTier::Ticket);
        let mut cruise = base_input(TICKET_COMPLIANCE_WINDOW_MS);
        cruise.speed_kmh = 35.0;
        let ev_timeout = police.tick(cruise);
        assert_eq!(ev_timeout.escalated_to, Some(PoliceTier::Arrest));
        assert_eq!(police.tier(), PoliceTier::Arrest);
        assert!(police.siren_active());

        // Case C: Ramming police escalates directly to Arrest.
        police.reset();
        let mut ram = base_input(100);
        ram.rammed_police = true;
        let ev_ram = police.tick(ram);
        assert_eq!(ev_ram.escalated_to, Some(PoliceTier::Arrest));
        assert_eq!(police.tier(), PoliceTier::Arrest);
    }

    #[test]
    fn tier2_arrest_meter_fills_to_busted_and_decays_on_escape() {
        let mut police = PolicePursuitState::new();
        let mut ram = base_input(100);
        ram.rammed_police = true;
        let _ = police.tick(ram);
        assert_eq!(police.tier(), PoliceTier::Arrest);
        assert_eq!(police.arrest_progress(), 0.0);

        // Officer approaches within 6.5 m while Tommy is stopped (< 5 km/h).
        let mut close_stop = base_input(1_250);
        close_stop.speed_kmh = 1.0;
        close_stop.nearest_officer_dist_m = Some(4.0);
        let ev_half = police.tick(close_stop);
        assert!(!ev_half.busted);
        assert!((police.arrest_progress() - 0.5).abs() < 1e-3);
        assert_eq!(police.prompt(), Some(PROMPT_ARRESTING));

        // Tommy floors the gas (30 km/h) -> arrest meter decays cleanly.
        let mut escape_fast = base_input(750);
        escape_fast.speed_kmh = 30.0;
        escape_fast.nearest_officer_dist_m = Some(5.0);
        let _ = police.tick(escape_fast);
        assert!(police.arrest_progress() < 0.05);

        // Stay > 85 m away for 25 s -> pursuit clears cleanly!
        let mut evade = base_input(ARREST_EVASION_DURATION_MS);
        evade.speed_kmh = 40.0;
        evade.nearest_officer_dist_m = Some(92.0);
        let ev_clear = police.tick(evade);
        assert!(!ev_clear.busted);
        assert_eq!(police.tier(), PoliceTier::Clear);
        assert!(!police.siren_active());

        // Re-enter Arrest and stay cornered for 2.5 s -> Busted!
        let _ = police.tick(ram);
        let mut cornered = base_input(ARREST_FILL_DURATION_MS);
        cornered.speed_kmh = 0.0;
        cornered.nearest_officer_dist_m = Some(3.0);
        let ev_busted = police.tick(cornered);
        assert!(ev_busted.busted);
        assert!(police.is_busted());
        assert_eq!(police.prompt(), Some(PROMPT_BUSTED));
        assert!(!police.siren_active());

        // Reset restores clean Clear state for retry (`R`).
        police.reset();
        assert!(!police.is_busted());
        assert_eq!(police.tier(), PoliceTier::Clear);
        assert_eq!(police.arrest_progress(), 0.0);
    }

    #[test]
    fn occupied_cruiser_keeps_contact_but_cannot_arrest_from_the_driver_seat() {
        let mut police = PolicePursuitState::new();
        police.restore_from_save(PoliceTier::Arrest.as_u8(), 0.25);
        let stopped = base_input(ARREST_FILL_DURATION_MS);
        let ev = police.tick_with_patrol_distance(stopped, Some(2.0));
        assert!(!ev.busted);
        assert_eq!(police.arrest_progress(), 0.0);
        assert_eq!(police.wanted_remaining_ms(), ARREST_EVASION_DURATION_MS);
        let mut running = stopped;
        running.in_car = false;
        running.nearest_officer_dist_m = Some(2.0);
        running.speed_kmh = 14.0;
        assert!(!police.tick_with_patrol_distance(running, Some(6.0)).busted);
        assert_eq!(police.arrest_progress(), 0.0);
        police.tick_with_patrol_distance(stopped, Some(f32::NAN));
        assert_eq!(
            police.wanted_remaining_ms(),
            ARREST_EVASION_DURATION_MS - ARREST_FILL_DURATION_MS
        );
        running.speed_kmh = 0.0;
        assert!(police.tick_with_patrol_distance(running, None).busted);
    }

    #[test]
    fn tier3_weapon_fire_requests_roadblock_once_and_clears_after_evasion() {
        let mut police = PolicePursuitState::new();
        let mut shot = base_input(100);
        shot.fired_weapon = true;
        let ev1 = police.tick(shot);
        assert_eq!(ev1.escalated_to, Some(PoliceTier::Shootout));
        assert!(ev1.spawn_roadblock_requested);
        assert!(!ev1.clear_roadblock_requested);
        assert_eq!(police.tier(), PoliceTier::Shootout);
        assert!(police.roadblock_active());
        assert!(police.siren_active());
        assert_eq!(police.prompt(), Some(PROMPT_SHOOTOUT));

        // Firing again while already in Shootout must NOT spam roadblock spawn requests.
        let ev2 = police.tick(shot);
        assert_eq!(ev2.escalated_to, None);
        assert!(!ev2.spawn_roadblock_requested);

        // Staying within 95 m refreshes the 45 s timer instead of decaying.
        let mut spotted = base_input(10_000);
        spotted.nearest_officer_dist_m = Some(60.0);
        let _ = police.tick(spotted);
        assert_eq!(police.wanted_remaining_ms(), SHOOTOUT_EVASION_DURATION_MS);

        // Evading > 95 m for 45 s clears Shootout and requests roadblock removal.
        let mut evade = base_input(SHOOTOUT_EVASION_DURATION_MS);
        evade.nearest_officer_dist_m = Some(110.0);
        let ev_clear = police.tick(evade);
        assert_eq!(police.tier(), PoliceTier::Clear);
        assert!(!police.roadblock_active());
        assert!(ev_clear.clear_roadblock_requested);
    }

    #[test]
    fn nan_inf_and_zero_dt_inputs_stay_finite_and_safe() {
        let mut police = PolicePursuitState::new();
        let bad = PolicePursuitInput {
            dt_ms: 0,
            enabled: true,
            in_car: true,
            speed_kmh: f32::NAN,
            player_pos: [f32::NAN, f32::INFINITY, f32::NEG_INFINITY],
            fired_weapon: false,
            explosion_near: false,
            rammed_police: false,
            killed_officer: false,
            nearest_officer_dist_m: Some(f32::NAN),
            cash_usd: -100,
        };
        let ev0 = police.tick(bad);
        assert_eq!(ev0, PolicePursuitEvent::default());
        assert!(police.progress().is_finite());
        assert!(police.arrest_progress().is_finite());

        // Non-finite officer distance during Arrest treats officer as not within 6.5 m and stays finite.
        let mut ram = base_input(100);
        ram.rammed_police = true;
        let _ = police.tick(ram);
        let mut nan_arrest = base_input(500);
        nan_arrest.speed_kmh = f32::INFINITY;
        nan_arrest.nearest_officer_dist_m = Some(f32::NAN);
        let _ = police.tick(nan_arrest);
        assert!(police.progress().is_finite());
        assert!(police.arrest_progress().is_finite());
        assert!(!police.is_busted());

        // Disabled police system leaves state untouched.
        let mut disabled = base_input(1_000);
        disabled.enabled = false;
        disabled.fired_weapon = true;
        let prev = police;
        let ev_dis = police.tick(disabled);
        assert_eq!(ev_dis, PolicePursuitEvent::default());
        assert_eq!(police, prev);
    }

    #[test]
    fn tier3_restore_leaves_roadblock_inactive_and_partial_fine_omits_20_dollar_label() {
        // B8: Tier 3 save restore keeps roadblock_active = false until spawned.
        let mut police = PolicePursuitState::new();
        police.restore_from_save(PoliceTier::Shootout.as_u8(), 0.75);
        assert_eq!(police.tier(), PoliceTier::Shootout);
        assert!(!police.roadblock_active());
        assert!(police.siren_active());

        // Subsequent gunfire while in restored Tier 3 spawns a roadblock cleanly once.
        let mut shot = base_input(100);
        shot.fired_weapon = true;
        let ev_spawn = police.tick(shot);
        assert!(ev_spawn.spawn_roadblock_requested);
        assert!(police.roadblock_active());
        let ev_again = police.tick(shot);
        assert!(!ev_again.spawn_roadblock_requested);

        // B11: Paying a ticket with less than $20 cash uses "Pokuta zaplacena" without "(-$20)".
        police.reset();
        let mut speed = base_input(SPEEDING_SUSTAIN_MS);
        speed.speed_kmh = 58.0;
        speed.cash_usd = 5;
        let _ = police.tick(speed);
        assert_eq!(police.tier(), PoliceTier::Ticket);

        let mut stop = base_input(TICKET_STOP_HOLD_MS);
        stop.speed_kmh = 0.0;
        stop.cash_usd = 5;
        let ev_paid = police.tick(stop);
        assert!(ev_paid.fine_paid);
        assert_eq!(ev_paid.fine_deducted_usd, 5);
        assert_eq!(ev_paid.toast, Some("Pokuta zaplacena"));
    }

    #[test]
    fn witness_gated_speeding_and_red_light_require_police_within_70m() {
        let mut police = PolicePursuitState::new();

        // Speeding at 75 km/h with nearest police at 95 m (> 70 m) must NOT issue a ticket.
        let ev_far = police.step_with_witness(1_200, 75.0, 50.0, 95.0, false, false, false);
        assert_eq!(ev_far.escalated_to, None);
        assert_eq!(police.tier(), PoliceTier::Clear);

        // Running a red light with nearest police at 85 m (> 70 m) must NOT issue a ticket.
        let ev_red_far = police.step_with_witness(16, 40.0, 50.0, 85.0, false, false, true);
        assert_eq!(ev_red_far.escalated_to, None);
        assert!(!ev_red_far.red_light_ticket);
        assert_eq!(police.tier(), PoliceTier::Clear);

        // Speeding at 62 km/h when a patrol cruiser is within 70 m (55 m) triggers Tier 1 Ticket!
        let ev_near =
            police.step_with_witness(SPEEDING_SUSTAIN_MS, 62.0, 50.0, 55.0, false, false, false);
        assert_eq!(ev_near.escalated_to, Some(PoliceTier::Ticket));
        assert_eq!(police.tier(), PoliceTier::Ticket);

        // Reset and verify red-light offense witnessed at exact 70.0 m boundary triggers Tier 1.
        police.reset();
        let ev_red_near = police.step_with_witness(16, 35.0, 50.0, 70.0, false, false, true);
        assert_eq!(ev_red_near.escalated_to, Some(PoliceTier::Ticket));
        assert!(ev_red_near.red_light_ticket);
        assert_eq!(police.tier(), PoliceTier::Ticket);
    }

    #[test]
    fn hit_and_run_escalates_immediately_to_tier2_arrest() {
        let mut police = PolicePursuitState::new();
        let ev = police.step_with_witness(16, 45.0, 50.0, 120.0, false, true, false);
        assert_eq!(ev.escalated_to, Some(PoliceTier::Arrest));
        assert!(ev.hit_and_run);
        assert_eq!(police.tier(), PoliceTier::Arrest);
        assert!(police.siren_active());
        assert_eq!(ev.toast, Some(PROMPT_HIT_AND_RUN));
    }

    #[test]
    fn c_irenka_spike_strip_punctures_crossing_vehicle_once_and_clears_with_roadblock() {
        let mut police = PolicePursuitState::new();
        assert!(!police.spike_strip_active);
        assert_eq!(police.spike_strip_pos, None);

        // Escalate to Tier 3 Shootout and deploy a C_irenka spike strip across the roadblock.
        let ev = police.step_with_witness(16, 40.0, 50.0, 40.0, true, false, false);
        assert_eq!(ev.escalated_to, Some(PoliceTier::Shootout));
        assert!(ev.spawn_roadblock_requested);
        assert!(police.deploy_spike_strip([100.0, 2.0, 200.0]));
        assert!(police.spike_strip_active);
        assert_eq!(police.spike_strip_pos, Some([100.0, 2.0, 200.0]));

        // Car far away does not puncture.
        assert!(!police.check_spike_strip_puncture([100.0, 2.0, 180.0], 18.0));
        // Stationary car on strip (< 1.5 m/s) does not false-puncture.
        assert!(!police.check_spike_strip_puncture([100.0, 2.0, 200.0], 0.5));
        // Car on overpass (+6 m above strip) does not puncture.
        assert!(!police.check_spike_strip_puncture([100.0, 8.0, 200.0], 20.0));
        assert!(police.spike_strip_active);

        // Rolling vehicle crossing within 3.2 m punctures tires and disarms strip!
        assert!(police.check_spike_strip_puncture([101.5, 2.1, 200.5], 16.0));
        assert!(!police.spike_strip_active);
        // Second call does not double-puncture the same consumed strip.
        assert!(!police.check_spike_strip_puncture([101.5, 2.1, 200.5], 16.0));

        // Re-deploying and then evading Tier 3 clears the spike strip with roadblock teardown.
        assert!(police.deploy_spike_strip([120.0, 2.0, 220.0]));
        let ev_clear = police.step_with_witness(
            SHOOTOUT_EVASION_DURATION_MS,
            40.0,
            50.0,
            120.0,
            false,
            false,
            false,
        );
        assert!(ev_clear.clear_roadblock_requested);
        assert!(!police.spike_strip_active);
        assert_eq!(police.spike_strip_pos, None);
    }

    #[test]
    fn zero_cash_fine_guard_and_tier2_hit_and_run_officer_only_arrest() {
        // 1. $0 cash never deducts below $0 and omits "(-$20)" label in both witness & tick paths.
        let mut police = PolicePursuitState::new();
        let ev_ticket = police.step_with_witness_with_cash(
            SPEEDING_SUSTAIN_MS,
            62.0,
            50.0,
            40.0,
            false,
            false,
            false,
            0,
        );
        assert_eq!(ev_ticket.escalated_to, Some(PoliceTier::Ticket));
        let ev_paid = police.step_with_witness_with_cash(
            TICKET_STOP_HOLD_MS,
            0.0,
            50.0,
            40.0,
            false,
            false,
            false,
            0,
        );
        assert!(ev_paid.fine_paid);
        assert_eq!(ev_paid.fine_deducted_usd, 0);
        assert_eq!(ev_paid.toast, Some("Pokuta zaplacena"));

        // 2. Tier 2 Arrest hit-and-run near an unoccupied parked cruiser (witness <= 3m,
        //    but nearest_officer_dist_m = None) must NOT advance arrest_progress.
        police.reset();
        let mut inp = base_input(16);
        inp.speed_kmh = 30.0;
        let ev_hr1 = police.tick_with_witness_and_patrol(inp, None, Some(3.0), true);
        assert_eq!(ev_hr1.escalated_to, Some(PoliceTier::Arrest));
        assert!(ev_hr1.hit_and_run);

        let mut stopped = base_input(ARREST_FILL_DURATION_MS);
        stopped.speed_kmh = 0.0;
        stopped.nearest_officer_dist_m = None;
        let ev_hr2 = police.tick_with_witness_and_patrol(stopped, None, Some(2.0), true);
        assert!(!ev_hr2.busted);
        assert!(ev_hr2.hit_and_run);
        assert_eq!(
            police.arrest_progress(),
            0.0,
            "unoccupied parked police cruiser must never advance Tier 2 arrest meter"
        );
        assert_eq!(police.wanted_remaining_ms(), ARREST_EVASION_DURATION_MS);
    }
}
