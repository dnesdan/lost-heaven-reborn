//! 3-race Lost Heaven Grand Prix Racing Championship mode.
//!
//! Pure `#![forbid(unsafe_code)]` championship controller built on the authentic
//! `C_racing` points table ([`crate::racing_manager::race_points_for_place`]) and
//! preset rival roster ([`crate::racing_manager::OPPONENT_PRESETS`]).
//!
//! Features:
//! - **3 Rounds**:
//!   1. *Autodrom — Klasický okruh* (3 kola, forward loop)
//!   2. *Autodrom — Obrácený okruh* (3 kola, reversed checkpoint order)
//!   3. *Velká cena Lost Heaven (Finále)* (5 kol, faster rival pace)
//! - **3 Difficulty Tiers** (`Easy` 0.85x, `Normal` 1.00x, `Hard` 1.18x)
//! - **4 Car Classes** (`Brubaker 4WD`, `Carrozella C-Series`, `Trautenberg Model J`, `Caesar 8C Mostro`)
//! - **4 Competitors**: `"Tommy Angelo"` + 3 drivers from [`OPPONENT_PRESETS`]
//! - Live lap timer, best lap tracking, sorted standings `(points DESC, best_lap_ms ASC)`,
//!   and podium trophy ceremony.

#![forbid(unsafe_code)]

use std::cmp::Ordering;

use crate::racing_manager::{race_points_for_place, OPPONENT_PRESETS};

/// Total number of races in the Lost Heaven Grand Prix Championship.
pub const CHAMPIONSHIP_ROUND_COUNT: usize = 3;
/// Total number of competitors (Tommy Angelo + 3 AI rivals).
pub const CHAMPIONSHIP_COMPETITOR_COUNT: usize = 4;
/// Number of ordered checkpoints around the closed Autodrom circuit.
pub const CHAMPIONSHIP_CHECKPOINTS_PER_LAP: usize = 6;
/// Arrival radius (meters) for clearing a championship checkpoint.
pub const CHAMPIONSHIP_CHECKPOINT_RADIUS_M: f32 = 24.0;

const CHAMPIONSHIP_BANNER_DURATION_MS: u32 = 2_800;
const CHAMPIONSHIP_FINISH_BANNER_DURATION_MS: u32 = 4_200;

/// Base closed 6-checkpoint Autodrom oval loop offsets `(forward_m, right_m)` relative to start pose.
const CHAMPIONSHIP_LOOP_LOCAL: [[f32; 2]; CHAMPIONSHIP_CHECKPOINTS_PER_LAP] = [
    [105.0, 0.0],
    [200.0, 65.0],
    [175.0, 175.0],
    [65.0, 215.0],
    [-25.0, 145.0],
    [-5.0, 35.0],
];

/// Base rival pace in checkpoints per millisecond before difficulty, round, and preset speed scaling.
const BASE_RIVAL_PACE_CP_PER_MS: f32 = 0.00016;
/// Initial staggered grid head-start for the 3 AI rivals so Tommy starts 4th on the grid.
const INITIAL_RIVAL_GRID_PROGRESS: [f32; 3] = [0.30, 0.22, 0.14];

/// Championship AI difficulty tiers matching `C_racing` pace scaling.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChampionshipDifficulty {
    Easy,
    #[default]
    Normal,
    Hard,
}

impl ChampionshipDifficulty {
    /// Rival pace multiplier (`0.85x / 1.00x / 1.18x`).
    pub const fn pace_multiplier(self) -> f32 {
        match self {
            Self::Easy => 0.85,
            Self::Normal => 1.00,
            Self::Hard => 1.18,
        }
    }

    /// Authentic Czech display label for pre-race setup UI.
    pub const fn czech_name(self) -> &'static str {
        match self {
            Self::Easy => "Snadná (0.85x)",
            Self::Normal => "Střední (1.00x)",
            Self::Hard => "Těžká (1.18x)",
        }
    }

    /// Cycle to the next difficulty tier.
    pub const fn cycle_next(self) -> Self {
        match self {
            Self::Easy => Self::Normal,
            Self::Normal => Self::Hard,
            Self::Hard => Self::Easy,
        }
    }

    /// Cycle to the previous difficulty tier.
    pub const fn cycle_prev(self) -> Self {
        match self {
            Self::Easy => Self::Hard,
            Self::Normal => Self::Easy,
            Self::Hard => Self::Normal,
        }
    }
}

/// Playable 1930s Grand Prix car classes for the Lost Heaven Championship.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChampionshipCarClass {
    #[default]
    Brubaker4wd,
    CarrozellaCOtto4wd,
    TrautenbergRacer4wd,
    Caesar8cMostro,
}

impl ChampionshipCarClass {
    /// Czech/retail display name of the selected racing special.
    pub const fn czech_name(self) -> &'static str {
        match self {
            Self::Brubaker4wd => "Brubaker 4WD",
            Self::CarrozellaCOtto4wd => "Carrozella C-Otto 4WD",
            Self::TrautenbergRacer4wd => "Trautenberg Racer 4WD",
            Self::Caesar8cMostro => "Caesar 8C Mostro",
        }
    }

    /// Top-speed physics multiplier for this racing class.
    pub const fn top_speed_multiplier(self) -> f32 {
        match self {
            Self::Brubaker4wd => 1.00,
            Self::CarrozellaCOtto4wd => 1.06,
            Self::TrautenbergRacer4wd => 1.03,
            Self::Caesar8cMostro => 1.10,
        }
    }

    /// Acceleration physics multiplier for this racing class.
    pub const fn acceleration_multiplier(self) -> f32 {
        match self {
            Self::Brubaker4wd => 1.04,
            Self::CarrozellaCOtto4wd => 1.00,
            Self::TrautenbergRacer4wd => 1.08,
            Self::Caesar8cMostro => 1.05,
        }
    }

    /// Retail Mafia 1 car model identifier associated with this class.
    pub const fn model_id(self) -> &'static str {
        match self {
            Self::Brubaker4wd => "miller00",
            Self::CarrozellaCOtto4wd => "bugatti00",
            Self::TrautenbergRacer4wd => "duesenberg00",
            Self::Caesar8cMostro => "alfa8c00",
        }
    }

    /// Cycle to the next car class.
    pub const fn cycle_next(self) -> Self {
        match self {
            Self::Brubaker4wd => Self::CarrozellaCOtto4wd,
            Self::CarrozellaCOtto4wd => Self::TrautenbergRacer4wd,
            Self::TrautenbergRacer4wd => Self::Caesar8cMostro,
            Self::Caesar8cMostro => Self::Brubaker4wd,
        }
    }

    /// Cycle to the previous car class.
    pub const fn cycle_prev(self) -> Self {
        match self {
            Self::Brubaker4wd => Self::Caesar8cMostro,
            Self::CarrozellaCOtto4wd => Self::Brubaker4wd,
            Self::TrautenbergRacer4wd => Self::CarrozellaCOtto4wd,
            Self::Caesar8cMostro => Self::TrautenbergRacer4wd,
        }
    }
}

/// Static specification of one Lost Heaven Grand Prix round.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChampionshipRoundSpec {
    pub round_index: usize,
    pub czech_name: &'static str,
    pub laps: u32,
    pub reversed: bool,
    pub rival_pace_multiplier: f32,
}

/// The 3 authoritative Lost Heaven Grand Prix Championship rounds.
pub const CHAMPIONSHIP_ROUNDS: [ChampionshipRoundSpec; CHAMPIONSHIP_ROUND_COUNT] = [
    ChampionshipRoundSpec {
        round_index: 0,
        czech_name: "Autodrom — Klasický okruh",
        laps: 3,
        reversed: false,
        rival_pace_multiplier: 1.00,
    },
    ChampionshipRoundSpec {
        round_index: 1,
        czech_name: "Autodrom — Obrácený okruh",
        laps: 3,
        reversed: true,
        rival_pace_multiplier: 1.06,
    },
    ChampionshipRoundSpec {
        round_index: 2,
        czech_name: "Velká cena Lost Heaven (Finále)",
        laps: 5,
        reversed: false,
        rival_pace_multiplier: 1.14,
    },
];

/// High-level lifecycle phase of [`RacingChampionshipState`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChampionshipPhase {
    #[default]
    PreRaceSetup,
    Racing,
    RoundStandings,
    PodiumFinish,
}

/// Per-competitor cumulative championship statistics.
#[derive(Clone, Debug, PartialEq)]
pub struct ChampionshipCompetitor {
    pub index: usize,
    pub name: String,
    pub is_player: bool,
    pub preset_speed: f32,
    pub points: u32,
    pub best_lap_ms: Option<u32>,
    pub last_round_place: u32,
    pub last_round_points: u32,
}

/// Sorted championship standings row returned by [`RacingChampionshipState::standings`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChampionshipStanding {
    pub rank: u32,
    pub competitor_index: usize,
    pub name: String,
    pub is_player: bool,
    pub points: u32,
    pub best_lap_ms: Option<u32>,
    pub last_round_place: u32,
    pub last_round_points: u32,
}

fn finite_or_zero(v: f32) -> f32 {
    if v.is_finite() {
        v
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

fn build_round_checkpoints(
    origin_xz: [f32; 2],
    yaw_rad: f32,
    reversed: bool,
) -> [[f32; 2]; CHAMPIONSHIP_CHECKPOINTS_PER_LAP] {
    let ox = finite_or_zero(origin_xz[0]);
    let oz = finite_or_zero(origin_xz[1]);
    let yaw = finite_or_zero(yaw_rad);
    let (sin_y, cos_y) = yaw.sin_cos();
    let fwd = [sin_y, cos_y];
    let right = [cos_y, -sin_y];

    let mut cps = [[0.0_f32; 2]; CHAMPIONSHIP_CHECKPOINTS_PER_LAP];
    for (slot, [fwd_m, right_m]) in cps.iter_mut().zip(CHAMPIONSHIP_LOOP_LOCAL) {
        *slot = [
            ox + fwd[0] * fwd_m + right[0] * right_m,
            oz + fwd[1] * fwd_m + right[1] * right_m,
        ];
    }
    if reversed {
        cps.reverse();
    }
    cps
}

fn interpolate_loop_xz(
    checkpoints_xz: &[[f32; 2]; CHAMPIONSHIP_CHECKPOINTS_PER_LAP],
    progress: f32,
) -> [f32; 2] {
    let p = finite_or_zero(progress).max(0.0);
    let wrapped = p.rem_euclid(CHAMPIONSHIP_CHECKPOINTS_PER_LAP as f32);
    let seg_idx = (wrapped.floor() as usize) % CHAMPIONSHIP_CHECKPOINTS_PER_LAP;
    let frac = (wrapped - wrapped.floor()).clamp(0.0, 1.0);
    let prev_idx =
        (seg_idx + CHAMPIONSHIP_CHECKPOINTS_PER_LAP - 1) % CHAMPIONSHIP_CHECKPOINTS_PER_LAP;
    let a = checkpoints_xz[prev_idx];
    let b = checkpoints_xz[seg_idx];
    [a[0] + (b[0] - a[0]) * frac, a[1] + (b[1] - a[1]) * frac]
}

fn default_competitors() -> [ChampionshipCompetitor; CHAMPIONSHIP_COMPETITOR_COUNT] {
    let rival0 = OPPONENT_PRESETS[0];
    let rival1 = OPPONENT_PRESETS[1];
    let rival2 = OPPONENT_PRESETS[2];
    [
        ChampionshipCompetitor {
            index: 0,
            name: "Tommy Angelo".to_string(),
            is_player: true,
            preset_speed: 1.00,
            points: 0,
            best_lap_ms: None,
            last_round_place: 0,
            last_round_points: 0,
        },
        ChampionshipCompetitor {
            index: 1,
            name: String::from_utf8_lossy(rival0.name).into_owned(),
            is_player: false,
            preset_speed: rival0.speed,
            points: 0,
            best_lap_ms: None,
            last_round_place: 0,
            last_round_points: 0,
        },
        ChampionshipCompetitor {
            index: 2,
            name: String::from_utf8_lossy(rival1.name).into_owned(),
            is_player: false,
            preset_speed: rival1.speed,
            points: 0,
            best_lap_ms: None,
            last_round_place: 0,
            last_round_points: 0,
        },
        ChampionshipCompetitor {
            index: 3,
            name: String::from_utf8_lossy(rival2.name).into_owned(),
            is_player: false,
            preset_speed: rival2.speed,
            points: 0,
            best_lap_ms: None,
            last_round_place: 0,
            last_round_points: 0,
        },
    ]
}

/// Complete runtime state for the 3-race Lost Heaven Grand Prix Championship.
#[derive(Clone, Debug, PartialEq)]
pub struct RacingChampionshipState {
    pub active: bool,
    pub phase: ChampionshipPhase,
    pub difficulty: ChampionshipDifficulty,
    pub car_class: ChampionshipCarClass,
    pub round_index: usize,
    pub track_origin_xz: [f32; 2],
    pub track_yaw: f32,
    pub checkpoints_xz: [[f32; 2]; CHAMPIONSHIP_CHECKPOINTS_PER_LAP],
    pub(crate) course_target: Option<[f32; 2]>,
    pub current_lap: u32,
    pub checkpoint_index: usize,
    pub checkpoints_passed: u32,
    pub current_lap_ms: u32,
    pub round_elapsed_ms: u32,
    pub best_lap_ms: Option<u32>,
    pub live_position: u32,
    pub rival_progress: [f32; 3],
    pub rival_xz: [[f32; 2]; 3],
    pub distance_to_checkpoint_m: f32,
    pub competitors: [ChampionshipCompetitor; CHAMPIONSHIP_COMPETITOR_COUNT],
    pub banner_timer_ms: u32,
    pub last_banner: Option<String>,
}

impl Default for RacingChampionshipState {
    fn default() -> Self {
        // Only an explicit championship launch should opt a session in.
        // The same default is used on startup and when loading standalone Fairplay.
        Self::at_start([0.0; 3], 0.0, false)
    }
}

impl RacingChampionshipState {
    /// Create a new Lost Heaven Grand Prix Championship anchored at `(start_pos, start_yaw)`
    /// in [`ChampionshipPhase::PreRaceSetup`].
    pub fn new(start_pos: [f32; 3], start_yaw: f32) -> Self {
        Self::at_start(start_pos, start_yaw, true)
    }

    fn at_start(start_pos: [f32; 3], start_yaw: f32, active: bool) -> Self {
        let origin_xz = [finite_or_zero(start_pos[0]), finite_or_zero(start_pos[2])];
        let yaw = finite_or_zero(start_yaw);
        let checkpoints_xz =
            build_round_checkpoints(origin_xz, yaw, CHAMPIONSHIP_ROUNDS[0].reversed);
        let rival_progress = INITIAL_RIVAL_GRID_PROGRESS;
        let rival_xz = [
            interpolate_loop_xz(&checkpoints_xz, rival_progress[0]),
            interpolate_loop_xz(&checkpoints_xz, rival_progress[1]),
            interpolate_loop_xz(&checkpoints_xz, rival_progress[2]),
        ];
        let distance_to_checkpoint_m = dist_xz(origin_xz, checkpoints_xz[0]);

        Self {
            active,
            phase: ChampionshipPhase::PreRaceSetup,
            difficulty: ChampionshipDifficulty::Normal,
            car_class: ChampionshipCarClass::Brubaker4wd,
            round_index: 0,
            track_origin_xz: origin_xz,
            track_yaw: yaw,
            checkpoints_xz,
            course_target: None,
            current_lap: 1,
            checkpoint_index: 0,
            checkpoints_passed: 0,
            current_lap_ms: 0,
            round_elapsed_ms: 0,
            best_lap_ms: None,
            live_position: 4,
            rival_progress,
            rival_xz,
            distance_to_checkpoint_m,
            competitors: default_competitors(),
            banner_timer_ms: 0,
            last_banner: None,
        }
    }

    /// Cycle AI difficulty during pre-race setup.
    pub fn cycle_difficulty(&mut self) {
        self.difficulty = self.difficulty.cycle_next();
    }

    /// Cycle player car class during pre-race setup.
    pub fn cycle_car_class(&mut self) {
        self.car_class = self.car_class.cycle_next();
    }

    /// Active round specification (`0..3`).
    pub fn current_round_spec(&self) -> &'static ChampionshipRoundSpec {
        &CHAMPIONSHIP_ROUNDS[self.round_index.min(CHAMPIONSHIP_ROUND_COUNT - 1)]
    }

    /// Start the current round (`PreRaceSetup` -> `Racing`).
    pub fn start_race(&mut self) {
        self.setup_round(self.round_index, self.track_origin_xz, self.track_yaw);
    }

    /// Start the current round at an updated track pose (`PreRaceSetup` -> `Racing`).
    pub fn start_race_at(&mut self, start_pos: [f32; 3], start_yaw: f32) {
        let origin_xz = [finite_or_zero(start_pos[0]), finite_or_zero(start_pos[2])];
        let yaw = finite_or_zero(start_yaw);
        self.setup_round(self.round_index, origin_xz, yaw);
    }

    fn setup_round(&mut self, round_idx: usize, origin_xz: [f32; 2], yaw: f32) {
        let clamped = round_idx.min(CHAMPIONSHIP_ROUND_COUNT - 1);
        let spec = &CHAMPIONSHIP_ROUNDS[clamped];
        self.round_index = clamped;
        self.track_origin_xz = origin_xz;
        self.track_yaw = yaw;
        self.checkpoints_xz = build_round_checkpoints(origin_xz, yaw, spec.reversed);
        self.course_target = None;
        self.current_lap = 1;
        self.checkpoint_index = 0;
        self.checkpoints_passed = 0;
        self.current_lap_ms = 0;
        self.round_elapsed_ms = 0;
        self.live_position = 4;
        self.rival_progress = INITIAL_RIVAL_GRID_PROGRESS;
        self.rival_xz = [
            interpolate_loop_xz(&self.checkpoints_xz, self.rival_progress[0]),
            interpolate_loop_xz(&self.checkpoints_xz, self.rival_progress[1]),
            interpolate_loop_xz(&self.checkpoints_xz, self.rival_progress[2]),
        ];
        self.distance_to_checkpoint_m = dist_xz(origin_xz, self.checkpoints_xz[0]);
        self.phase = ChampionshipPhase::Racing;
        self.banner_timer_ms = CHAMPIONSHIP_BANNER_DURATION_MS;
        self.last_banner = Some(format!(
            "ZÁVOD {}/{}: {} — START!",
            clamped + 1,
            CHAMPIONSHIP_ROUND_COUNT,
            spec.czech_name
        ));
    }

    /// Advance from [`ChampionshipPhase::RoundStandings`] to the next round and begin racing.
    ///
    /// Returns `true` if the next round started, or `false` if not in `RoundStandings` or already
    /// past the final round.
    pub fn advance_to_next_round(&mut self) -> bool {
        if self.phase != ChampionshipPhase::RoundStandings {
            return false;
        }
        let next = self.round_index + 1;
        if next >= CHAMPIONSHIP_ROUND_COUNT {
            self.phase = ChampionshipPhase::PodiumFinish;
            return false;
        }
        self.setup_round(next, self.track_origin_xz, self.track_yaw);
        true
    }

    /// Reset all championship rounds, points, and best lap times back to [`ChampionshipPhase::PreRaceSetup`].
    pub fn restart_championship(&mut self) {
        let diff = self.difficulty;
        let car = self.car_class;
        let origin = [self.track_origin_xz[0], 0.0, self.track_origin_xz[1]];
        let yaw = self.track_yaw;
        *self = Self::new(origin, yaw);
        self.difficulty = diff;
        self.car_class = car;
    }

    /// Restore championship round index and cumulative competitor points from a savegame snapshot.
    pub fn restore_progress(
        &mut self,
        round_index: usize,
        points: [u32; CHAMPIONSHIP_COMPETITOR_COUNT],
    ) {
        self.round_index = round_index.min(CHAMPIONSHIP_ROUND_COUNT - 1);
        for (comp, pts) in self.competitors.iter_mut().zip(points) {
            comp.points = pts;
        }
        let spec = self.current_round_spec();
        self.checkpoints_xz =
            build_round_checkpoints(self.track_origin_xz, self.track_yaw, spec.reversed);
    }

    /// Advance the active championship race by `dt_ms`.
    pub fn tick(&mut self, dt_ms: u32, player_pos: [f32; 3], speed_kmh: f32) {
        if !self.active {
            return;
        }
        let _ = finite_or_zero(speed_kmh).max(0.0);
        self.banner_timer_ms = self.banner_timer_ms.saturating_sub(dt_ms);

        if self.phase != ChampionshipPhase::Racing || dt_ms == 0 {
            return;
        }

        let spec = *self.current_round_spec();
        self.round_elapsed_ms = self.round_elapsed_ms.saturating_add(dt_ms);
        self.current_lap_ms = self.current_lap_ms.saturating_add(dt_ms);

        // Advance all 3 AI rivals according to difficulty, round pace, and preset driver speed.
        let dt_f = dt_ms as f32;
        let pace_scale = self.difficulty.pace_multiplier() * spec.rival_pace_multiplier;
        for i in 0..3 {
            let driver_speed = self.competitors[i + 1].preset_speed;
            let pace = BASE_RIVAL_PACE_CP_PER_MS * pace_scale * driver_speed;
            let cur = finite_or_zero(self.rival_progress[i]).max(0.0);
            self.rival_progress[i] = cur + pace * dt_f;
            self.rival_xz[i] = interpolate_loop_xz(&self.checkpoints_xz, self.rival_progress[i]);
        }

        let pos_valid = player_pos[0].is_finite() && player_pos[2].is_finite();
        let player_xz = [player_pos[0], player_pos[2]];

        let mut finished_round = false;
        if pos_valid {
            let target_cp =
                self.checkpoints_xz[self.checkpoint_index % CHAMPIONSHIP_CHECKPOINTS_PER_LAP];
            let dist = dist_xz(player_xz, target_cp);
            self.distance_to_checkpoint_m = dist;

            if dist <= CHAMPIONSHIP_CHECKPOINT_RADIUS_M {
                self.checkpoints_passed = self.checkpoints_passed.saturating_add(1);
                self.checkpoint_index =
                    (self.checkpoint_index + 1) % CHAMPIONSHIP_CHECKPOINTS_PER_LAP;

                if self.checkpoint_index == 0 {
                    // Completed a full lap — record best lap time.
                    let completed_lap_ms = self.current_lap_ms.max(1);
                    self.best_lap_ms = Some(
                        self.best_lap_ms
                            .map_or(completed_lap_ms, |best| best.min(completed_lap_ms)),
                    );
                    self.competitors[0].best_lap_ms = self.best_lap_ms;
                    self.current_lap_ms = 0;

                    if self.current_lap >= spec.laps {
                        finished_round = true;
                        self.distance_to_checkpoint_m = 0.0;
                    } else {
                        self.current_lap = self.current_lap.saturating_add(1);
                        self.banner_timer_ms = CHAMPIONSHIP_BANNER_DURATION_MS;
                        self.last_banner = Some(if self.current_lap >= spec.laps {
                            "POSLEDNÍ KOLO!".to_string()
                        } else {
                            format!("KOLO {} / {}", self.current_lap, spec.laps)
                        });
                    }
                }

                if !finished_round {
                    let next_cp = self.checkpoints_xz
                        [self.checkpoint_index % CHAMPIONSHIP_CHECKPOINTS_PER_LAP];
                    self.distance_to_checkpoint_m = dist_xz(player_xz, next_cp);
                }
            }
        }

        // Compute live player progress and position (1..=4).
        let segment_fraction = if finished_round || !pos_valid {
            0.0
        } else {
            let next_idx = self.checkpoint_index % CHAMPIONSHIP_CHECKPOINTS_PER_LAP;
            let prev_idx = (next_idx + CHAMPIONSHIP_CHECKPOINTS_PER_LAP - 1)
                % CHAMPIONSHIP_CHECKPOINTS_PER_LAP;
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
        self.live_position = (1 + rivals_ahead).clamp(1, CHAMPIONSHIP_COMPETITOR_COUNT as u32);

        if finished_round {
            self.complete_current_round(player_progress, spec);
        }
    }

    fn complete_current_round(&mut self, player_progress: f32, spec: ChampionshipRoundSpec) {
        // Record synthetic best lap times for AI rivals based on their actual pace this round.
        let pace_scale = self.difficulty.pace_multiplier() * spec.rival_pace_multiplier;
        for i in 0..3 {
            let pace_cp_per_ms =
                (BASE_RIVAL_PACE_CP_PER_MS * pace_scale * self.competitors[i + 1].preset_speed)
                    .max(1e-6);
            let est_lap_ms =
                ((CHAMPIONSHIP_CHECKPOINTS_PER_LAP as f32) / pace_cp_per_ms).round() as u32;
            let est = est_lap_ms.max(1);
            self.competitors[i + 1].best_lap_ms = Some(
                self.competitors[i + 1]
                    .best_lap_ms
                    .map_or(est, |prev| prev.min(est)),
            );
        }

        // Synthetic tests rank the competitors by progress only.
        let mut order: [(usize, f32); CHAMPIONSHIP_COMPETITOR_COUNT] = [
            (0, player_progress),
            (1, finite_or_zero(self.rival_progress[0])),
            (2, finite_or_zero(self.rival_progress[1])),
            (3, finite_or_zero(self.rival_progress[2])),
        ];
        order.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

        self.assign_round_points(order.map(|(i, _)| i));
    }

    /// The live circuit records finishing order at the line. Distances
    /// travelled by opponents on their cool-down lap never affect points.
    pub(crate) fn assign_round_points(&mut self, order: [usize; CHAMPIONSHIP_COMPETITOR_COUNT]) {
        for (rank_zero, &comp_idx) in order.iter().enumerate() {
            let place = (rank_zero + 1) as u32;
            let pts = race_points_for_place(place);
            let comp = &mut self.competitors[comp_idx];
            comp.last_round_place = place;
            comp.last_round_points = pts;
            comp.points = comp.points.saturating_add(pts);
        }
        self.live_position = self.competitors[0].last_round_place;

        if self.round_index + 1 >= CHAMPIONSHIP_ROUND_COUNT {
            self.phase = ChampionshipPhase::PodiumFinish;
            self.banner_timer_ms = CHAMPIONSHIP_FINISH_BANNER_DURATION_MS;
            self.last_banner = self.podium_trophy().map(str::to_string);
        } else {
            self.phase = ChampionshipPhase::RoundStandings;
            self.banner_timer_ms = CHAMPIONSHIP_FINISH_BANNER_DURATION_MS;
            self.last_banner = Some(format!(
                "ZÁVOD {}/{} DOKONČEN — {}. MÍSTO (+{} B.)",
                self.round_index + 1,
                CHAMPIONSHIP_ROUND_COUNT,
                self.competitors[0].last_round_place,
                self.competitors[0].last_round_points
            ));
        }
    }

    /// Championship standings sorted by `(points DESC, best_lap_ms ASC, competitor_index ASC)`.
    pub fn standings(&self) -> Vec<ChampionshipStanding> {
        let mut sorted: Vec<&ChampionshipCompetitor> = self.competitors.iter().collect();
        sorted.sort_by(|a, b| {
            b.points
                .cmp(&a.points)
                .then_with(|| match (a.best_lap_ms, b.best_lap_ms) {
                    (Some(ta), Some(tb)) => ta.cmp(&tb),
                    (Some(_), None) => Ordering::Less,
                    (None, Some(_)) => Ordering::Greater,
                    (None, None) => Ordering::Equal,
                })
                .then_with(|| a.index.cmp(&b.index))
        });

        sorted
            .into_iter()
            .enumerate()
            .map(|(i, c)| ChampionshipStanding {
                rank: (i + 1) as u32,
                competitor_index: c.index,
                name: c.name.clone(),
                is_player: c.is_player,
                points: c.points,
                best_lap_ms: c.best_lap_ms,
                last_round_place: c.last_round_place,
                last_round_points: c.last_round_points,
            })
            .collect()
    }

    /// Tommy's current overall championship standing rank (`1..=4`).
    pub fn player_standing_rank(&self) -> u32 {
        self.standings()
            .into_iter()
            .find(|row| row.is_player)
            .map_or(4, |row| row.rank)
    }

    /// Podium trophy ceremony banner when [`ChampionshipPhase::PodiumFinish`] is reached.
    pub fn podium_trophy(&self) -> Option<&'static str> {
        if self.phase != ChampionshipPhase::PodiumFinish {
            return None;
        }
        Some(match self.player_standing_rank() {
            1 => "ZLATÝ POHÁR — ŠAMPION VELKÉ CENY LOST HEAVEN!",
            2 => "STŘÍBRNÝ POHÁR — 2. MÍSTO V ŠAMPIONÁTU!",
            3 => "BRONZOVÝ POHÁR — 3. MÍSTO V ŠAMPIONÁTU!",
            _ => "VELKÁ CENA DOKONČENA — 4. MÍSTO V ŠAMPIONÁTU",
        })
    }

    /// Cumulative points array `[tommy, rival0, rival1, rival2]` for savegame persistence.
    pub fn points_array(&self) -> [u32; CHAMPIONSHIP_COMPETITOR_COUNT] {
        [
            self.competitors[0].points,
            self.competitors[1].points,
            self.competitors[2].points,
            self.competitors[3].points,
        ]
    }

    /// World-space `[x, z]` coordinates of the player's next checkpoint while racing.
    pub fn next_checkpoint_xz(&self) -> Option<[f32; 2]> {
        if !self.active || self.phase != ChampionshipPhase::Racing {
            return None;
        }
        self.course_target.or_else(|| {
            Some(self.checkpoints_xz[self.checkpoint_index % CHAMPIONSHIP_CHECKPOINTS_PER_LAP])
        })
    }

    /// World-space `[x, z]` positions of the 3 AI race rivals.
    pub fn rival_positions_xz(&self) -> &[[f32; 2]; 3] {
        &self.rival_xz
    }

    /// Active center-screen Czech championship banner while its timer is non-zero.
    pub fn active_banner(&self) -> Option<&str> {
        if !self.active || self.banner_timer_ms == 0 {
            return None;
        }
        self.last_banner.as_deref()
    }

    /// Localized Czech HUD objective line for the current championship phase.
    pub fn objective_text(&self) -> Option<String> {
        if !self.active {
            return None;
        }
        let spec = self.current_round_spec();
        Some(match self.phase {
            ChampionshipPhase::PreRaceSetup => format!(
                "Šampionát ({}/{}): {} | {} | {}",
                self.round_index + 1,
                CHAMPIONSHIP_ROUND_COUNT,
                spec.czech_name,
                self.car_class.czech_name(),
                self.difficulty.czech_name()
            ),
            ChampionshipPhase::Racing => format!(
                "Šampionát {}/{} ({}) — Kolo {}/{} | Pozice {}/4",
                self.round_index + 1,
                CHAMPIONSHIP_ROUND_COUNT,
                spec.czech_name,
                self.current_lap.min(spec.laps),
                spec.laps,
                self.live_position
            ),
            ChampionshipPhase::RoundStandings => format!(
                "Pořadí po závodě {}/{}: Tommy {}. ({} b.)",
                self.round_index + 1,
                CHAMPIONSHIP_ROUND_COUNT,
                self.player_standing_rank(),
                self.competitors[0].points
            ),
            ChampionshipPhase::PodiumFinish => format!(
                "Konečné pořadí: Tommy {}. místo ({} bodů)",
                self.player_standing_rank(),
                self.competitors[0].points
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drive_full_round_fast(champ: &mut RacingChampionshipState, ms_per_cp: u32) {
        let total_cps = champ.current_round_spec().laps as usize * CHAMPIONSHIP_CHECKPOINTS_PER_LAP;
        for _ in 0..total_cps {
            let cp = champ
                .next_checkpoint_xz()
                .expect("checkpoint must be active while racing");
            champ.tick(ms_per_cp, [cp[0], 0.0, cp[1]], 155.0);
        }
    }

    #[test]
    fn full_three_round_championship_points_and_podium_trophy() {
        let mut champ = RacingChampionshipState::new([0.0, 0.0, 0.0], 0.0);
        assert_eq!(champ.phase, ChampionshipPhase::PreRaceSetup);
        assert_eq!(champ.competitors[0].name, "Tommy Angelo");
        assert_eq!(champ.competitors[1].name, "Martin Lichtenberg");
        assert_eq!(champ.competitors[2].name, "Mark Greenway");
        assert_eq!(champ.competitors[3].name, "David Vincent");
        assert_eq!(champ.podium_trophy(), None);

        // Round 1: Autodrom — Klasický okruh (3 laps).
        champ.start_race();
        assert_eq!(champ.phase, ChampionshipPhase::Racing);
        assert_eq!(champ.current_round_spec().laps, 3);
        assert!(!champ.current_round_spec().reversed);
        let round1_cps = champ.checkpoints_xz;

        drive_full_round_fast(&mut champ, 200);
        assert_eq!(champ.phase, ChampionshipPhase::RoundStandings);
        assert_eq!(champ.competitors[0].last_round_place, 1);
        assert_eq!(champ.competitors[0].last_round_points, 10);
        assert_eq!(champ.competitors[0].points, 10);
        assert_eq!(champ.best_lap_ms, Some(1_200));

        // Verify authentic C_racing points (10 / 8 / 7 / 5) awarded to all 4 competitors.
        let mut round1_pts: Vec<u32> = champ
            .competitors
            .iter()
            .map(|c| c.last_round_points)
            .collect();
        round1_pts.sort_unstable();
        assert_eq!(round1_pts, vec![5, 7, 8, 10]);

        // Round 2: Autodrom — Obrácený okruh (3 laps, reversed checkpoint order!).
        assert!(champ.advance_to_next_round());
        assert_eq!(champ.phase, ChampionshipPhase::Racing);
        assert_eq!(champ.round_index, 1);
        assert!(champ.current_round_spec().reversed);
        assert_eq!(champ.current_round_spec().laps, 3);
        let mut expected_rev = round1_cps;
        expected_rev.reverse();
        assert_eq!(champ.checkpoints_xz, expected_rev);

        drive_full_round_fast(&mut champ, 180);
        assert_eq!(champ.phase, ChampionshipPhase::RoundStandings);
        assert_eq!(champ.competitors[0].points, 20);
        assert_eq!(champ.best_lap_ms, Some(1_080));

        // Round 3: Velká cena Lost Heaven (Finále, 5 laps).
        assert!(champ.advance_to_next_round());
        assert_eq!(champ.phase, ChampionshipPhase::Racing);
        assert_eq!(champ.round_index, 2);
        assert!(!champ.current_round_spec().reversed);
        assert_eq!(champ.current_round_spec().laps, 5);
        assert_eq!(champ.checkpoints_xz, round1_cps);

        drive_full_round_fast(&mut champ, 150);
        assert_eq!(champ.phase, ChampionshipPhase::PodiumFinish);
        assert_eq!(champ.competitors[0].points, 30);
        assert_eq!(champ.best_lap_ms, Some(900));
        assert_eq!(champ.player_standing_rank(), 1);
        assert_eq!(
            champ.podium_trophy(),
            Some("ZLATÝ POHÁR — ŠAMPION VELKÉ CENY LOST HEAVEN!")
        );

        // Restart championship returns cleanly to PreRaceSetup with zeroed points.
        champ.restart_championship();
        assert_eq!(champ.phase, ChampionshipPhase::PreRaceSetup);
        assert_eq!(champ.round_index, 0);
        assert_eq!(champ.points_array(), [0, 0, 0, 0]);
        assert_eq!(champ.best_lap_ms, None);
    }

    #[test]
    fn standings_tie_breaker_prefers_faster_best_lap() {
        let mut champ = RacingChampionshipState::new([0.0, 0.0, 0.0], 0.0);
        champ.competitors[0].points = 18;
        champ.competitors[0].best_lap_ms = Some(42_500);
        champ.competitors[1].points = 18;
        champ.competitors[1].best_lap_ms = Some(41_200);
        champ.competitors[2].points = 18;
        champ.competitors[2].best_lap_ms = None;
        champ.competitors[3].points = 20;
        champ.competitors[3].best_lap_ms = Some(45_000);

        let table = champ.standings();
        assert_eq!(table[0].competitor_index, 3); // 20 pts
        assert_eq!(table[0].rank, 1);
        assert_eq!(table[1].competitor_index, 1); // 18 pts, 41.2s best lap
        assert_eq!(table[1].rank, 2);
        assert_eq!(table[2].competitor_index, 0); // 18 pts, 42.5s best lap
        assert_eq!(table[2].rank, 3);
        assert_eq!(table[3].competitor_index, 2); // 18 pts, no recorded lap
        assert_eq!(table[3].rank, 4);
        assert_eq!(champ.player_standing_rank(), 3);
    }

    #[test]
    fn difficulty_and_car_class_cycling_and_multipliers() {
        let mut champ = RacingChampionshipState::new([0.0, 0.0, 0.0], 0.0);
        assert_eq!(champ.difficulty, ChampionshipDifficulty::Normal);
        assert!((champ.difficulty.pace_multiplier() - 1.00).abs() < 1e-6);

        champ.cycle_difficulty();
        assert_eq!(champ.difficulty, ChampionshipDifficulty::Hard);
        assert!((champ.difficulty.pace_multiplier() - 1.18).abs() < 1e-6);

        champ.cycle_difficulty();
        assert_eq!(champ.difficulty, ChampionshipDifficulty::Easy);
        assert!((champ.difficulty.pace_multiplier() - 0.85).abs() < 1e-6);

        champ.cycle_difficulty();
        assert_eq!(champ.difficulty, ChampionshipDifficulty::Normal);

        let expected_cars = [
            ChampionshipCarClass::Brubaker4wd,
            ChampionshipCarClass::CarrozellaCOtto4wd,
            ChampionshipCarClass::TrautenbergRacer4wd,
            ChampionshipCarClass::Caesar8cMostro,
        ];
        for expected in expected_cars {
            assert_eq!(champ.car_class, expected);
            assert!(champ.car_class.top_speed_multiplier() >= 1.0);
            assert!(champ.car_class.acceleration_multiplier() >= 1.0);
            assert!(!champ.car_class.czech_name().is_empty());
            champ.cycle_car_class();
        }
        assert_eq!(champ.car_class, ChampionshipCarClass::Brubaker4wd);
    }

    #[test]
    fn nan_and_zero_dt_inputs_stay_finite() {
        let mut champ =
            RacingChampionshipState::new([f32::NAN, f32::INFINITY, f32::NEG_INFINITY], f32::NAN);
        champ.start_race();
        champ.tick(0, [f32::NAN, 0.0, f32::INFINITY], f32::NAN);
        champ.tick(500, [f32::NAN, 0.0, f32::INFINITY], f32::NAN);
        assert!(champ.distance_to_checkpoint_m.is_finite());
        assert!((1..=4).contains(&champ.live_position));
        for pos in champ.rival_positions_xz() {
            assert!(pos[0].is_finite() && pos[1].is_finite());
        }
    }
}
