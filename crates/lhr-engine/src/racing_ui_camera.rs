//! Ported `C_racing` UI, camera, gates, podium, and race-loop subsystem (`Game.exe`)
//! from `mafia-re` (`c894500`, `game/ui/racing.h`, `game/ui/racing.cpp`,
//! `game/ui/g_m_race.h`, `game/ui/g_indicators.h`, `game/collision/g_c_sph.cpp`).
//!
//! Pinned `Game.exe` SHA-256
//! `08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27` (base `0x400000`),
//! covering all 32 `C_racing` functions in RVAs `0x152e40`..`0x158f10`
//! (VAs `0x552e40`..`0x558f10`).
#![forbid(unsafe_code)]

use std::cmp::Ordering;

/// Native `MRG_ZERO` (`ls3df.h:48-49`, `1e-8f` bit pattern `0x322bcc77`).
pub const MRG_ZERO: f32 = f32::from_bits(0x322b_cc77);

/// Maximum number of AI opponents in a race (`MAX_OPPONENTS`, `racing.h:252`).
pub const MAX_OPPONENTS: usize = 20;
/// Maximum number of championship racers including the human (`CHAMP_RACERS`, `racing.h:253`).
pub const CHAMP_RACERS: usize = MAX_OPPONENTS + 1;
/// Number of car segment classes (`RACING_SEGMENT_IDS`, `racing.h:816`).
pub const RACING_SEGMENT_IDS: usize = 0x2c;
/// Number of podium places (`PODIUM_PLACES`, `racing.h:844`).
pub const PODIUM_PLACES: usize = 3;
/// Total podium actor/frame slots (`PODIUM_PLACES * 2`: 3 humans + 3 cars).
pub const PODIUM_SLOTS: usize = PODIUM_PLACES * 2;
/// Maximum best lap records kept per circuit (`CIRCUIT_BEST_TIMES`, `racing.cpp:45`).
pub const CIRCUIT_BEST_TIMES: usize = 12;
/// Maximum best race records kept per championship circuit (`CHAMP_CIRCUIT_BEST_TIMES`, `racing.cpp:46`).
pub const CHAMP_CIRCUIT_BEST_TIMES: usize = 10;
/// Number of built-in opponent driver profiles (`OPPONENT_NAMES`, `racing.cpp:49`).
pub const OPPONENT_NAMES: usize = 14;
/// Maximum number of points per optimal-path segment (`C_racing_osegment`, `racing.h:768`).
pub const OSEGMENT_MAX_POINTS: usize = 10;
/// Replay buffer header size in bytes (laps + race_mode).
pub const REPLAY_HEADER_BYTES: usize = 8;
/// Replay buffer per-racer record size in bytes (9 dwords = `0x24`).
pub const REPLAY_RECORD_BYTES: usize = 0x24;
/// Anti-OOM / infinite-loop cap on driver lookahead curve points.
const MAX_DRIVER_CURVE_POINTS: usize = 1024;
/// Safety bound on results menu loop iterations in `end_race`.
const MAX_END_RACE_MENU_STEPS: usize = 16;

/// `C_racing::TestGate` return value when the car is not in the current/next/prev gate (`racing.cpp:52`).
pub const GATE_NOT_FOUND: i32 = -100;

/// Path-web node IDs for circuit track edges (`racing.cpp:57-58`).
pub const CIRCUIT_PATH_A_NODE: u32 = 2;
pub const CIRCUIT_PATH_B_NODE: u32 = 3;
/// Web-path resize target passed by `C_racing::GameInit` (`racing.cpp:1755`).
pub const RACING_WEB_PATH_RESIZE: usize = 15_000;

/// Lock states (`ER_LOCK_*`, `racing.h:247-249`).
pub const ER_LOCK_PASSED: i32 = 0;
pub const ER_LOCK_OPEN: i32 = 1;
pub const ER_LOCK_LOCKED: i32 = 2;

/// Difficulty levels (`RACING_DIFFICULTY_*`, `racing.h:819-823`).
pub const RACING_DIFFICULTY_VERY_EASY: i32 = 0;
pub const RACING_DIFFICULTY_EASY: i32 = 1;
pub const RACING_DIFFICULTY_NORMAL: i32 = 2;
pub const RACING_DIFFICULTY_HARD: i32 = 3;
pub const RACING_DIFFICULTY_EXTREME: i32 = 4;

/// Race types (`RACE_TYPE_*`, `racing.h:826-828`).
pub const RACE_TYPE_CHAMPIONSHIP: i32 = 1;
pub const RACE_TYPE_SINGLE: i32 = 2;
pub const RACE_TYPE_REPLAY: i32 = 3;

/// Race modes (`RACE_MODE_*`, `racing.h:835-837`).
pub const RACE_MODE_PRACTICE: i32 = 1;
pub const RACE_MODE_QUALIFYING: i32 = 2;
pub const RACE_MODE_RACE: i32 = 3;

/// Race states (`RACE_STATE_*`, `racing.h:840-841`).
pub const RACE_STATE_START: i32 = 0;
pub const RACE_STATE_RUN: i32 = 1;

/// Start countdown completion step (`RACE_START_DONE`, `g_indicators.h:83`).
pub const RACE_START_DONE: i32 = 4;

/// HUD indicator flag bits (`INDF_*`, `g_indicators.h:36-63`).
pub const INDF_TACHOMETR: u32 = 0x2;
pub const INDF_PLAYER: u32 = 0x4;
pub const INDF_CROSSHAIR: u32 = 0x20;
pub const INDF_CAR_DAMAGE: u32 = 0x1_0000;
pub const INDF_RADAR: u32 = 0x8_0000;
pub const INDF_RACE: u32 = 0x10_0000;
pub const INDF_RACE_WRONG: u32 = 0x80_0000;

/// Text database IDs flashed during races (`RACING_TEXT_*`, `racing.cpp:38-42`).
pub const RACING_TEXT_DNF: u32 = 0x21b;
pub const RACING_TEXT_LAST_LAP: u32 = 0x320;
pub const RACING_TEXT_CHECKPOINT: u32 = 0x321;
pub const RACING_TEXT_BEST_LAP: u32 = 0x322;
pub const RACING_TEXT_LAP_TIME: u32 = 0x323;

/// Racing menu return codes (`RACEMENU_RESULT_*`, `g_m_race.h:16-21`).
pub const RACEMENU_RESULT_CONTINUE: u32 = 0x2f;
pub const RACEMENU_RESULT_RETRY: u32 = 0x32;
pub const RACEMENU_RESULT_CHAMP_CONTINUE: u32 = 0x33;
pub const RACEMENU_RESULT_BONUS_CAR: u32 = 0x34;

/// Vehicle/actor constants (`C_Vehicle.h:351`, `C_car.h:315`, `C_actor.h:68`).
pub const CARF_UNBREAKABLE: u32 = 0x4000;
pub const ACTSTATE_ACTIVE: u32 = 0;
pub const ACTSTATE_NONE: u32 = 2;
pub const ACTOR_CAR: u32 = 4;

/// Default driver model index (`DEFAULT_DRIVER_MODEL`, `racing.cpp:62`).
pub const DEFAULT_DRIVER_MODEL: u32 = 0x3a;

/// Built-in opponent driver roster (`FillOpponentNameModel`, `racing.cpp:1410-1464`).
const OPPONENT_ROSTER: [(&str, u32, f32); OPPONENT_NAMES] = [
    ("Martin Lichtenberg", 0x3d, 1.05),
    ("Mark Greenway", 0x3b, 1.04),
    ("David Vincent", 0x3c, 1.03),
    ("Peter T\u{e4}gtgren", 0x3d, 1.02),
    ("Bill Steer", 0x3a, 1.01),
    ("Chris Barnes", 0x39, 1.00),
    ("Kirk Windstein", 0x3b, 1.00),
    ("Thomas Warrior", 0x3c, 1.00),
    ("Page Hamilton", 0x3d, 0.99),
    ("Mick Harris", 0x3a, 0.98),
    ("Will Rahmer", 0x39, 0.97),
    ("Ron Royce", 0x3b, 0.96),
    ("Georgio Popino", 0x3c, 1.05),
    ("John Perez", 0x3d, 0.95),
];

/// 3D vector (`S_vector`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn vec_add(self, rhs: Self) -> Self {
        Self {
            x: self.x + rhs.x,
            y: self.y + rhs.y,
            z: self.z + rhs.z,
        }
    }

    pub fn vec_sub(self, rhs: Self) -> Self {
        Self {
            x: self.x - rhs.x,
            y: self.y - rhs.y,
            z: self.z - rhs.z,
        }
    }

    pub fn scale(self, s: f32) -> Self {
        Self {
            x: self.x * s,
            y: self.y * s,
            z: self.z * s,
        }
    }

    pub fn dot(self, rhs: Self) -> f32 {
        self.x * rhs.x + self.y * rhs.y + self.z * rhs.z
    }

    pub fn magnitude_sq(self) -> f32 {
        self.dot(self)
    }

    pub fn magnitude(self) -> f32 {
        let sq = self.magnitude_sq();
        if sq.is_finite() && sq > 0.0 {
            sq.sqrt()
        } else {
            0.0
        }
    }

    pub fn normalize_or_zero(self) -> Self {
        let len = self.magnitude();
        if len.is_finite() && len > MRG_ZERO {
            Self {
                x: self.x / len,
                y: self.y / len,
                z: self.z / len,
            }
        } else {
            Self::ZERO
        }
    }
}

/// 2D vector (`S_vector2`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    pub fn vec_sub(self, rhs: Self) -> Self {
        Self {
            x: self.x - rhs.x,
            y: self.y - rhs.y,
        }
    }

    pub fn dot(self, rhs: Self) -> f32 {
        self.x * rhs.x + self.y * rhs.y
    }

    pub fn magnitude(self) -> f32 {
        let sq = self.x * self.x + self.y * self.y;
        if sq.is_finite() && sq > 0.0 {
            sq.sqrt()
        } else {
            0.0
        }
    }

    pub fn normalize_in_place(&mut self) {
        let len = self.magnitude();
        if len.is_finite() && len > MRG_ZERO {
            self.x /= len;
            self.y /= len;
        }
    }
}

/// Point along a car's lookahead sphere curve (`g_collision::gcol_CurveSphereStruct`, 0x10 bytes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CurveSpherePoint {
    pub pos: Vec3,
    pub t: f32,
}

/// Periodic millisecond timer (`C_racing_timer`, `racing.h:430-468`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RacingTimer {
    pub time: u32,
    pub period: u32,
}

impl Default for RacingTimer {
    fn default() -> Self {
        Self {
            time: 0,
            period: 200,
        }
    }
}

impl RacingTimer {
    pub const fn new(period: u32) -> Self {
        Self { time: 0, period }
    }

    pub fn set(&mut self, new_period: u32) {
        self.time = 0;
        self.period = new_period;
    }

    /// Adds `frame_time` ms; returns `true` and subtracts `period` once `time > period`.
    pub fn advance(&mut self, frame_time: u32) -> bool {
        self.time = self.time.saturating_add(frame_time);
        if self.time > self.period {
            self.time -= self.period;
            true
        } else {
            false
        }
    }
}

/// Circuit or championship best time entry (`C_best_time`, `racing.h:26-61`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BestTime {
    pub name: String,
    pub time: u32,
    pub name_index: u32,
}

impl Default for BestTime {
    fn default() -> Self {
        Self {
            name: "mafia test driver".to_string(),
            time: 100,
            name_index: 0,
        }
    }
}

impl BestTime {
    pub fn new(driver_name: &str, driver_time: u32, index: u32) -> Self {
        Self {
            name: driver_name.chars().take(31).collect(),
            time: driver_time,
            name_index: index,
        }
    }
}

/// A gate in a circuit ring (`C_racing_gate`, `racing.h:65-138`).
#[derive(Clone, Debug, PartialEq)]
pub struct RacingGate {
    pub node_pos: Vec3,
    pub side_node_pos: Vec3,
    pub pos: Vec3,
    pub next: usize,
    pub prev: usize,
    pub number: u32,
    pub timed: bool,
    pub pass_time: u32,
    pub distance: f32,
}

impl RacingGate {
    pub fn new(
        node_pos: Vec3,
        side_node_pos: Vec3,
        number: u32,
        next: usize,
        prev: usize,
        timed: bool,
        distance: f32,
    ) -> Self {
        let pos = node_pos.vec_add(side_node_pos.vec_sub(node_pos).scale(0.5));
        Self {
            node_pos,
            side_node_pos,
            pos,
            next,
            prev,
            number,
            timed,
            pass_time: 0,
            distance,
        }
    }
}

/// Race camera gate span (`S_circuit_race_cam`, `racing.h:142-155`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CircuitRaceCam {
    pub node_id: u32,
    pub gate_from: Option<usize>,
    pub gate_to: Option<usize>,
}

/// A racing circuit (`C_circuit`, `racing.h:160-243`).
#[derive(Clone, Debug, PartialEq)]
pub struct Circuit {
    pub name: String,
    pub mission_name: String,
    pub gates: Vec<RacingGate>,
    pub lock_state: i32,
    pub best_times: Vec<BestTime>,
    pub racer_count: i32,
    pub left_path: Vec<Vec3>,
    pub right_path: Vec<Vec3>,
    pub race_cams: Vec<CircuitRaceCam>,
}

impl Circuit {
    pub fn new(name: &str, mission_name: &str) -> Self {
        Self {
            name: name.to_string(),
            mission_name: mission_name.to_string(),
            gates: Vec::new(),
            lock_state: ER_LOCK_LOCKED,
            best_times: Vec::new(),
            racer_count: 7,
            left_path: Vec::new(),
            right_path: Vec::new(),
            race_cams: Vec::new(),
        }
    }

    pub fn clear_gates(&mut self) {
        self.gates.clear();
    }

    pub fn clear_paths(&mut self) {
        self.left_path.clear();
        self.right_path.clear();
    }

    pub fn clear_race_cams(&mut self) {
        self.race_cams.clear();
    }
}

/// Identifies either the human racer or one of the championship AI opponents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RacerSlot {
    Human,
    ChampOpponent(usize),
}

/// A circuit entry within a championship (`C_champ_circuit`, `racing.h:257-309`).
#[derive(Clone, Debug, PartialEq)]
pub struct ChampCircuit {
    pub circuit_idx: usize,
    pub final_positions_set: bool,
    pub lock_state: i32,
    pub final_positions: [u32; CHAMP_RACERS],
    pub laps: i32,
    pub best_times: Vec<BestTime>,
}

impl ChampCircuit {
    pub fn new(circuit_idx: usize, laps: i32) -> Self {
        Self {
            circuit_idx,
            final_positions_set: false,
            lock_state: ER_LOCK_LOCKED,
            final_positions: [0; CHAMP_RACERS],
            laps,
            best_times: Vec::new(),
        }
    }

    pub fn set_final_pos(&mut self, index: usize, position: u32) {
        if index < CHAMP_RACERS {
            self.final_positions[index] = position;
        }
    }
}

/// Championship standings row (`S_champ_result`, `racing.h:312-316`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChampResult {
    pub racer: Option<RacerSlot>,
    pub points: u32,
}

/// A racing championship (`C_championship`, `racing.h:327-407`).
#[derive(Clone, Debug, PartialEq)]
pub struct Championship {
    pub name_id: u32,
    pub results: Vec<ChampResult>,
    pub circuits: Vec<ChampCircuit>,
    pub lock_state: i32,
    pub difficulty: i32,
    pub opponent_count: u32,
    pub car_classes: u32,
    pub bonus_car: u32,
}

impl Championship {
    pub fn new(name_id: u32) -> Self {
        Self {
            name_id,
            results: vec![ChampResult::default(); CHAMP_RACERS],
            circuits: Vec::new(),
            lock_state: ER_LOCK_LOCKED,
            difficulty: RACING_DIFFICULTY_EASY,
            opponent_count: 0,
            car_classes: 0,
            bonus_car: 0,
        }
    }
}

/// Optimal-path circuit segment (`C_racing_osegment`, `racing.h:761-813`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RacingSegment {
    pub pos: [Vec3; OSEGMENT_MAX_POINTS],
    pub width: [f32; OSEGMENT_MAX_POINTS],
    pub count: u32,
    pub time: u32,
}

impl Default for RacingSegment {
    fn default() -> Self {
        Self {
            pos: [Vec3::ZERO; OSEGMENT_MAX_POINTS],
            width: [0.0; OSEGMENT_MAX_POINTS],
            count: 0,
            time: u32::MAX,
        }
    }
}

/// AI driver waypoint (`S_car_node` subset read by `FillDriverCurve`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DriverPathNode {
    pub pos: Vec3,
    pub speed: f32,
}

/// AI driver state attached to an opponent (`C_driver` subset).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DriverState {
    pub next_node: usize,
    pub path: Vec<DriverPathNode>,
    pub power_coeff: f32,
    pub hidden_power_coeff: f32,
}

/// Vehicle actor state read/mutated by `C_racing`.
#[derive(Clone, Debug, PartialEq)]
pub struct CarActor {
    pub actor_id: u32,
    pub actor_type: u32,
    pub act_state: u32,
    pub pos: Vec3,
    pub dir: Vec3,
    pub velocity: Vec3,
    pub speed: f32,
    pub ai_pos_front: Vec3,
    pub ai_pos_rear: Vec3,
    pub locks: i32,
    pub unbreakable: u32,
    pub power: f32,
    pub brake: f32,
    pub energy: f32,
    pub collision_actor_id: Option<u32>,
    pub collision_actor_type: u32,
    pub hit_front: bool,
    pub active_player_refreshed: bool,
    pub owner_cleared_slot0: bool,
    pub owner_cleared_slot1: bool,
}

impl Default for CarActor {
    fn default() -> Self {
        Self {
            actor_id: 0,
            actor_type: ACTOR_CAR,
            act_state: ACTSTATE_ACTIVE,
            pos: Vec3::ZERO,
            dir: Vec3::new(0.0, 0.0, 1.0),
            velocity: Vec3::ZERO,
            speed: 0.0,
            ai_pos_front: Vec3::ZERO,
            ai_pos_rear: Vec3::ZERO,
            locks: 0,
            unbreakable: 0,
            power: 0.0,
            brake: 0.0,
            energy: 1.0,
            collision_actor_id: None,
            collision_actor_type: 0,
            hit_front: false,
            active_player_refreshed: false,
            owner_cleared_slot0: false,
            owner_cleared_slot1: false,
        }
    }
}

/// Human actor state read/mutated by `C_racing`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HumanActor {
    pub actor_id: u32,
    pub dead: bool,
    pub controls_locked: bool,
}

/// A racer in the race (`C_opponent`, `racing.h:473-756`).
#[derive(Clone, Debug, PartialEq)]
pub struct Opponent {
    pub name: String,
    pub driver_model: u32,
    pub car_id: u32,
    pub car: Option<CarActor>,
    pub human: Option<HumanActor>,
    pub car_model_file: Option<String>,
    pub human_model_file: Option<String>,
    pub qtime: i32,
    pub lap_start_time: u32,
    pub finished: bool,
    pub starting: bool,
    pub lap_started: bool,
    pub recreate_path: bool,
    pub driver: Option<DriverState>,
    pub gate_progress: f32,
    pub power_coeff: f32,
    pub gate_index: Option<usize>,
    pub is_player: bool,
    pub position: u32,
    pub id: i32,
    pub lap: u32,
    pub best_lap_record: Option<BestTime>,
    pub best_race_record: Option<BestTime>,
    pub best_lap_time: u32,
    pub race_time: i32,
    pub dead: bool,
    pub ojed_car_id: Option<u32>,
}

impl Default for Opponent {
    fn default() -> Self {
        Self {
            name: String::new(),
            driver_model: DEFAULT_DRIVER_MODEL,
            car_id: u32::MAX,
            car: None,
            human: None,
            car_model_file: None,
            human_model_file: None,
            qtime: 0,
            lap_start_time: 0,
            finished: false,
            starting: true,
            lap_started: false,
            recreate_path: false,
            driver: None,
            gate_progress: 0.0,
            power_coeff: 1.0,
            gate_index: None,
            is_player: false,
            position: 0,
            id: 0,
            lap: 0,
            best_lap_record: None,
            best_race_record: None,
            best_lap_time: 0,
            race_time: 0,
            dead: false,
            ojed_car_id: None,
        }
    }
}

impl Opponent {
    pub fn with_car_id(car_id: u32) -> Self {
        Self {
            name: "***".to_string(),
            car_id,
            ..Self::default()
        }
    }

    /// Mirrors `C_opponent::SetBestLapRecord` (`racing.h:515-521`).
    pub fn set_best_lap_record(&mut self, record: BestTime) {
        match &self.best_lap_record {
            None => self.best_lap_record = Some(record),
            Some(existing) if existing.time > record.time => self.best_lap_record = Some(record),
            Some(_) => {}
        }
    }

    /// Mirrors `C_opponent::SetBestRaceRecord` (`racing.h:514`).
    pub fn set_best_race_record(&mut self, record: BestTime) {
        self.best_race_record = Some(record);
    }

    /// Mirrors `C_opponent::GetRacePoints(uint place)` (`racing.cpp:1032-1046`).
    pub fn race_points_for_place(place: u32) -> u32 {
        match place {
            1 => 10,
            2 => 8,
            3 => 7,
            4 => 5,
            5 => 4,
            6 => 3,
            7 => 2,
            8 => 1,
            _ => 0,
        }
    }

    /// Mirrors `C_opponent::GameDone` (`racing.cpp:563-586`).
    pub fn game_done(&mut self) {
        self.car = None;
        self.human_model_file = None;
        self.car_model_file = None;
        self.driver = None;
        self.human = None;
    }
}

/// Podium actor spawned by `C_racing::CreatePodium`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PodiumActor {
    pub frame_name: String,
    pub model_file: String,
    pub place: usize,
    pub is_car: bool,
}

/// Podium model frame handle created by `C_racing::CreatePodium`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PodiumFrame {
    pub frame_name: String,
    pub model_file: String,
}

/// Menu screens executed by `C_racing::EndRace`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndRaceMenu {
    SingleRaceResults,
    ChampionshipResults,
    BonusCar(u32),
}

/// Captured HUD indicator state driven by `C_racing`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RacingIndicators {
    pub show_flags: u32,
    pub car_damage: f32,
    pub race_start_flag: u32,
    pub race_time: u32,
    pub race_lap_time: u32,
    pub race_best_time: u32,
    pub race_position: u32,
    pub race_position_count: u32,
    pub race_lap: u32,
    pub race_laps: i32,
    pub radar_player_car: Option<u32>,
    pub radar_cars: Vec<(Option<u32>, u32)>,
    pub radar_left_edge_len: usize,
    pub radar_right_edge_len: usize,
    pub flashed_texts: Vec<(String, f32)>,
}

impl RacingIndicators {
    pub fn radar_clear(&mut self) {
        self.radar_cars.clear();
        self.radar_player_car = None;
    }

    pub fn race_flash_text(&mut self, text: String, alpha: f32) {
        self.flashed_texts.push((text, alpha));
    }
}

/// Camera and game-session bindings written by `ActivateRacers`, `SetRCamIndex`, and `GameInit`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RacingCameraBindings {
    pub race_cameras_initialized: bool,
    pub web_path_capacity: usize,
    pub active_human_id: Option<u32>,
    pub active_player_id: Option<u32>,
    pub camera_human_id: Option<u32>,
    pub camera_player_id: Option<u32>,
    pub camera_car_id: Option<u32>,
    pub camera_mode_changed: bool,
    pub camera_racing_mode_active: bool,
}

/// Host services used by `C_racing` runtime methods (time, RNG, text DB, menus, persistence, models).
pub trait RacingHost {
    /// Mirrors `timeGetTime()`.
    fn time_get_time(&mut self) -> u32 {
        0
    }

    /// Mirrors `rnd(max)` returning an integer in `0..max` (`0` when `max == 0`).
    fn rnd_u32(&mut self, max: u32) -> u32 {
        let _ = max;
        0
    }

    /// Mirrors `rnd()` returning a float in `[0.0, 1.0)`.
    fn rnd_unit(&mut self) -> f32 {
        0.0
    }

    /// Mirrors `textDatabase.GetText(id)`.
    fn get_text(&self, text_id: u32) -> String {
        match text_id {
            RACING_TEXT_DNF => "DNF".to_string(),
            RACING_TEXT_LAST_LAP => "LAST LAP".to_string(),
            RACING_TEXT_CHECKPOINT => "CHECKPOINT".to_string(),
            RACING_TEXT_BEST_LAP => "BEST LAP".to_string(),
            RACING_TEXT_LAP_TIME => "LAP TIME".to_string(),
            _ => String::new(),
        }
    }

    /// Mirrors `GetSegmentIdFromCarIdG(car_id)`.
    fn get_segment_id_from_car_id(&self, car_id: u32) -> usize {
        (car_id as usize) % RACING_SEGMENT_IDS
    }

    /// Mirrors `current_circuit->LoadGatesFromScene()`, `LoadPaths(...)`, `DetermineRaceCams()`.
    fn load_circuit_scene_data(&mut self, _circuit: &mut Circuit) {}

    /// Mirrors `C_racing::LoadSegments(false)`. Returning `false` triggers `ClearSegments` + `CreateSegments`.
    fn load_segments(&mut self, _osegments: &mut [Vec<RacingSegment>]) -> bool {
        false
    }

    /// Mirrors `C_racing::SaveSegments()`.
    fn save_segments(&mut self, _osegments: &[Vec<RacingSegment>]) -> bool {
        true
    }

    /// Mirrors `C_racing::TickSegments(time, pos, move, speed)`.
    fn tick_segments(&mut self, _time: u32, _pos: Vec3, _delta: Vec3, _speed: f32) -> bool {
        true
    }

    /// Mirrors `C_racing::PlaceCars()`.
    fn place_cars(&mut self, _racing: &mut RacingUiCamera) {}

    /// Mirrors `C_opponent::Tick(time)`.
    fn tick_opponent(&mut self, _slot: RacerSlot, _time: u32) {}

    /// Mirrors `C_game::DelDriverMan(...)`.
    fn del_driver_man(&mut self, _slot: RacerSlot) {}

    /// Mirrors `GM_Menu::ExecuteMenu(new GM_DamageDifficulty, false, true)`.
    fn execute_damage_difficulty_menu(&mut self, _damage: &mut bool, _difficulty: &mut i32) {}

    /// Mirrors `GM_Menu::ExecuteMenu(menu, true, true)` in `C_racing::EndRace`.
    fn execute_end_race_menu(&mut self, _menu: EndRaceMenu) -> u32 {
        RACEMENU_RESULT_CONTINUE
    }

    /// Mirrors `C_racing::SaveBestTimes()`.
    fn save_best_times(&mut self) -> bool {
        true
    }

    /// Mirrors `C_racing::SaveChampsProfile()`.
    fn save_champs_profile(&mut self) -> bool {
        true
    }

    /// Mirrors `mafiaLoadSave.RaceCarsAddWin(bonus_car)`.
    fn race_cars_add_win(&mut self, _bonus_car: u32) {}

    /// Mirrors `mafiaCarDatabase.LoadDetails()` / `UnloadDetails()`.
    fn load_car_details(&mut self) {}
    fn unload_car_details(&mut self) {}

    /// Mirrors `model_cache.Open(...) == I3D_OK` and `actor->Init(...)` in `CreatePodium`.
    fn open_podium_model(&mut self, _file: &str, _is_car: bool) -> bool {
        true
    }

    fn init_podium_actor(&mut self, _frame_name: &str, _file: &str, _is_car: bool) -> bool {
        true
    }

    /// Mirrors `DeletePodium` actor teardown (`InvalidateActor`, `InternTempActDel`, `GameDone`, `DelActor`).
    fn on_delete_podium_actor(&mut self, _actor: &PodiumActor) {}

    /// Mirrors `podium_frames[i]->Release()` in `DeletePodium`.
    fn on_release_podium_frame(&mut self, _frame: &PodiumFrame) {}
}

/// Default no-op host useful for unit tests and headless execution.
#[derive(Clone, Debug, Default)]
pub struct NullRacingHost;

impl RacingHost for NullRacingHost {}

/// Mirrors `g_collision::TestSphereSphere` (`g_colls.h:328-351`, `GAME 0x429c60`).
pub fn test_sphere_sphere(p0: Vec3, d0: Vec3, r0: f32, p1: Vec3, d1: Vec3, r1: f32) -> f32 {
    let dp = p1.vec_sub(p0);
    let dv = d1.vec_sub(d0);
    let r = r0 + r1;
    let r_sq = r * r;
    if !r_sq.is_finite() {
        return -1.0;
    }
    let c0 = dp.dot(dp);
    if !c0.is_finite() {
        return -1.0;
    }
    if c0 <= r_sq {
        return 0.0;
    }
    let a = dv.dot(dv);
    if !a.is_finite() || a <= 0.0 {
        return -1.0;
    }
    let b = 2.0 * dv.dot(dp);
    let c = c0 - r_sq;
    let disc = b * b - 4.0 * a * c;
    if !disc.is_finite() || disc < 0.0 {
        return if disc.is_finite() { disc } else { -1.0 };
    }
    let s = disc.sqrt();
    let denom = 2.0 * a;
    if !denom.is_finite() || denom <= MRG_ZERO {
        return -1.0;
    }
    let inv = 1.0 / denom;
    let t1 = (-b + s) * inv;
    let t2 = (-b - s) * inv;
    if t1 < t2 {
        t1
    } else {
        t2
    }
}

/// Mirrors `g_collision::TestCurveCurve` (`g_c_sph.cpp:1568-1611`, `GAME 0x5d4a00`).
pub fn test_curve_curve(c0: &[CurveSpherePoint], r0: f32, c1: &[CurveSpherePoint], r1: f32) -> f32 {
    let mut best = f32::MAX;
    if c0.len() < 2 || c1.len() < 2 {
        return best;
    }
    let mut i0 = 0usize;
    let mut i1 = 0usize;
    while i0 + 1 < c0.len() && i1 + 1 < c1.len() {
        let a = c0[i0];
        let a1 = c0[i0 + 1];
        let b = c1[i1];
        let b1 = c1[i1 + 1];

        let dt0 = a1.t - a.t;
        let dt1 = b1.t - b.t;
        if dt0.is_finite() && dt1.is_finite() && dt0.abs() > MRG_ZERO && dt1.abs() > MRG_ZERO {
            let f0 = 1.0 / dt0;
            let f1 = 1.0 / dt1;
            let d0 = a1.pos.vec_sub(a.pos).scale(f0);
            let d1 = b1.pos.vec_sub(b.pos).scale(f1);
            let p0 = a.pos.vec_sub(d0.scale(a.t));
            let p1 = b.pos.vec_sub(d1.scale(b.t));
            let t = test_sphere_sphere(p0, d0, r0, p1, d1, r1);
            if t.is_finite() && t >= a.t && t >= b.t {
                if t <= a1.t && t <= b1.t {
                    if t < best {
                        best = t;
                    } else {
                        break;
                    }
                } else if t > best {
                    break;
                }
            }
        }
        if a1.t < b1.t {
            i0 += 1;
        } else {
            i1 += 1;
        }
    }
    best
}

/// Safe Rust port of `C_racing` UI, camera, gate, podium, and race-loop state.
#[derive(Clone, Debug)]
pub struct RacingUiCamera {
    pub results_visible: bool,
    pub mission_race: bool,
    pub damage_asked: bool,
    pub repeat_race: bool,
    pub circuits: Vec<Circuit>,
    pub champs: Vec<Championship>,
    pub race_type: i32,
    pub race_mode: i32,
    pub current_circuit: Option<usize>,
    pub current_champ: Option<usize>,
    pub current_champ_circuit: Option<usize>,
    pub difficulty: i32,
    pub human_opponent: Opponent,
    pub champ_opponents: Vec<Opponent>,
    pub opponents: Vec<RacerSlot>,
    pub laps: i32,
    pub saved_laps: i32,
    pub champ_opponent_count: u32,
    pub opponent_count: u32,
    pub num_opponents: u32,
    pub race_time: u32,
    pub pause_time: u32,
    pub start_time: u32,
    pub tick_timer: RacingTimer,
    pub race_state: i32,
    pub start_step: i32,
    pub wrong_way_time: i32,
    pub bonus_car: i32,
    pub mirror: bool,
    pub replay: bool,
    pub keep_best_segments: bool,
    pub damage: bool,
    pub rcam_index: u32,
    pub rcam_timer: RacingTimer,
    pub osegments: Vec<Vec<RacingSegment>>,
    pub current_segment: RacingSegment,
    pub segment_index: usize,
    pub point_index: usize,
    pub prev_car_pos: Vec3,
    pub podium_actors: Vec<Option<PodiumActor>>,
    pub podium_frames: Vec<Option<PodiumFrame>>,
    pub power_timer: RacingTimer,
    pub indicators: RacingIndicators,
    pub camera: RacingCameraBindings,
}

impl Default for RacingUiCamera {
    fn default() -> Self {
        Self {
            results_visible: false,
            mission_race: false,
            damage_asked: false,
            repeat_race: false,
            circuits: Vec::new(),
            champs: Vec::new(),
            race_type: 0,
            race_mode: 0,
            current_circuit: None,
            current_champ: None,
            current_champ_circuit: None,
            difficulty: RACING_DIFFICULTY_NORMAL,
            human_opponent: Opponent::default(),
            champ_opponents: Vec::new(),
            opponents: Vec::new(),
            laps: 3,
            saved_laps: 3,
            champ_opponent_count: 0,
            opponent_count: 0,
            num_opponents: 0,
            race_time: 0,
            pause_time: 0,
            start_time: 0,
            tick_timer: RacingTimer::default(),
            race_state: RACE_STATE_START,
            start_step: 0,
            wrong_way_time: 0,
            bonus_car: 0,
            mirror: false,
            replay: false,
            keep_best_segments: false,
            damage: true,
            rcam_index: 0,
            rcam_timer: RacingTimer::default(),
            osegments: vec![Vec::new(); RACING_SEGMENT_IDS],
            current_segment: RacingSegment::default(),
            segment_index: 0,
            point_index: 0,
            prev_car_pos: Vec3::ZERO,
            podium_actors: vec![None; PODIUM_SLOTS],
            podium_frames: vec![None; PODIUM_SLOTS],
            power_timer: RacingTimer::default(),
            indicators: RacingIndicators::default(),
            camera: RacingCameraBindings::default(),
        }
    }
}

impl RacingUiCamera {
    /// Creates a new `RacingUiCamera` with native `C_racing` default field values.
    pub fn new() -> Self {
        Self::default()
    }

    // =========================================================================
    // Internal helpers (mirroring companion C_racing / C_opponent routines)
    // =========================================================================

    fn ensure_internal_buffers(&mut self) {
        if self.osegments.len() < RACING_SEGMENT_IDS {
            self.osegments.resize_with(RACING_SEGMENT_IDS, Vec::new);
        }
        if self.podium_actors.len() < PODIUM_SLOTS {
            self.podium_actors.resize(PODIUM_SLOTS, None);
        }
        if self.podium_frames.len() < PODIUM_SLOTS {
            self.podium_frames.resize(PODIUM_SLOTS, None);
        }
    }

    fn opponent_ref(&self, slot: RacerSlot) -> Option<&Opponent> {
        match slot {
            RacerSlot::Human => Some(&self.human_opponent),
            RacerSlot::ChampOpponent(idx) => self.champ_opponents.get(idx),
        }
    }

    fn opponent_mut(&mut self, slot: RacerSlot) -> Option<&mut Opponent> {
        match slot {
            RacerSlot::Human => Some(&mut self.human_opponent),
            RacerSlot::ChampOpponent(idx) => self.champ_opponents.get_mut(idx),
        }
    }

    fn active_opponent_len(&self) -> usize {
        (self.opponent_count as usize).min(self.opponents.len())
    }

    fn champ_opponent_len(&self) -> usize {
        (self.champ_opponent_count as usize).min(self.champ_opponents.len())
    }

    fn current_circuit_ref(&self) -> Option<&Circuit> {
        let idx = self.current_circuit?;
        self.circuits.get(idx)
    }

    fn current_circuit_mut(&mut self) -> Option<&mut Circuit> {
        let idx = self.current_circuit?;
        self.circuits.get_mut(idx)
    }

    fn current_champ_circuit_mut(&mut self) -> Option<&mut ChampCircuit> {
        let champ_idx = self.current_champ?;
        let cc_idx = self.current_champ_circuit?;
        self.champs.get_mut(champ_idx)?.circuits.get_mut(cc_idx)
    }

    fn set_champ_circuit_lock_state(&mut self, champ_idx: usize, cc_idx: usize, state: i32) {
        let linked_circuit = if let Some(champ) = self.champs.get_mut(champ_idx) {
            if let Some(cc) = champ.circuits.get_mut(cc_idx) {
                cc.lock_state = state;
                Some(cc.circuit_idx)
            } else {
                None
            }
        } else {
            None
        };
        if let Some(c_idx) = linked_circuit {
            if state == ER_LOCK_OPEN || state == ER_LOCK_PASSED {
                if let Some(circuit) = self.circuits.get_mut(c_idx) {
                    circuit.lock_state = state;
                }
            }
        }
    }

    fn clear_segments_internal(&mut self) {
        self.ensure_internal_buffers();
        for list in &mut self.osegments {
            list.clear();
        }
    }

    fn create_segments_internal(&mut self) {
        self.ensure_internal_buffers();
        let (left_path, right_path) = match self.current_circuit_ref() {
            Some(c) if !c.left_path.is_empty() && c.left_path.len() == c.right_path.len() => {
                (c.left_path.clone(), c.right_path.clone())
            }
            _ => return,
        };
        const MAX_SEGMENTS_PER_CLASS: usize = 8192;
        for seg_list in &mut self.osegments[..RACING_SEGMENT_IDS] {
            let mut seg = RacingSegment::default();
            let mut n = 0usize;
            let mut i = 0usize;
            while i < left_path.len() && seg_list.len() < MAX_SEGMENTS_PER_CLASS {
                let a = left_path[i];
                let b = right_path[i];
                let mid = a.vec_add(b.vec_sub(a).scale(0.5));
                seg.pos[n] = mid;
                seg.width[n] = 1000.0;
                n += 1;
                seg.count = n as u32;
                if n == OSEGMENT_MAX_POINTS {
                    n = 0;
                    seg_list.push(seg);
                    seg = RacingSegment::default();
                    continue;
                }
                i += 1;
            }
            if n < OSEGMENT_MAX_POINTS && seg_list.len() < MAX_SEGMENTS_PER_CLASS {
                let a = left_path[0];
                let b = right_path[0];
                seg.pos[n] = a.vec_add(b.vec_sub(a).scale(0.5));
                seg.width[n] = 1000.0;
                n += 1;
                seg.count = n as u32;
            }
            if seg.count > 0 && seg_list.len() < MAX_SEGMENTS_PER_CLASS {
                seg_list.push(seg);
            }
        }
    }

    fn get_segment_total_time_internal(&self, segment: usize) -> u32 {
        if segment >= self.osegments.len() {
            return u32::MAX;
        }
        let mut total = 0u32;
        for seg in &self.osegments[segment] {
            if seg.time != u32::MAX {
                total = total.saturating_add(seg.time);
            }
        }
        total
    }

    fn set_rcam_index_internal(&mut self, index: u32) {
        let count = self.active_opponent_len() as u32;
        if count == 0 {
            self.rcam_index = 0;
            return;
        }
        if index >= count {
            self.rcam_index = 0;
        } else {
            self.rcam_index = index;
        }
        let slot = self.opponents[self.rcam_index as usize];
        let (is_dead, car_id) = match self.opponent_ref(slot) {
            Some(opp) => (opp.dead, opp.car.as_ref().map(|c| c.actor_id)),
            None => (false, None),
        };
        if is_dead {
            self.rcam_timer.set(1000);
        } else {
            self.rcam_timer.set(10_000);
        }
        self.camera.camera_car_id = car_id;
        self.camera.camera_racing_mode_active = true;
    }

    fn init_racers_internal(&mut self) {
        self.opponents.clear();
        self.opponents.push(RacerSlot::Human);
        self.opponent_count = 1;
        self.num_opponents = 1;
        self.human_opponent.is_player = true;
        self.human_opponent.finished = false;
        self.human_opponent.dead = false;

        let champ_n = self.champ_opponent_len();
        if self.race_mode == RACE_MODE_RACE || self.race_mode == RACE_MODE_QUALIFYING {
            self.num_opponents = (champ_n + 1).min(CHAMP_RACERS) as u32;
        }
        if self.race_mode == RACE_MODE_RACE {
            let max_ai = champ_n.min(MAX_OPPONENTS);
            self.opponent_count = (max_ai + 1) as u32;
            for i in 0..max_ai {
                self.opponents.push(RacerSlot::ChampOpponent(i));
                if let Some(opp) = self.champ_opponents.get_mut(i) {
                    opp.finished = false;
                    opp.dead = false;
                    if self.mission_race {
                        opp.qtime = i as i32;
                    }
                }
            }
            if self.mission_race {
                self.human_opponent.qtime = 5;
            }
            self.sort_opponents_by_qtime(self.active_opponent_len());
        } else {
            self.human_opponent.qtime = -1;
        }

        let first_gate = self.current_circuit_ref().and_then(|c| {
            if c.gates.is_empty() {
                None
            } else {
                Some(0usize)
            }
        });
        let count = self.active_opponent_len();
        for i in 0..count {
            let slot = self.opponents[i];
            if let Some(opp) = self.opponent_mut(slot) {
                opp.lap = 0;
                opp.position = (i + 1) as u32;
                opp.gate_index = first_gate;
                opp.best_lap_record = None;
                opp.best_race_record = None;
                opp.finished = false;
                opp.starting = true;
                opp.lap_start_time = 0;
                opp.race_time = 0;
                opp.id = 0;
            }
        }
        self.wrong_way_time = 0;
    }

    fn compare_qtime(&self, a: RacerSlot, b: RacerSlot) -> Ordering {
        let (x, y) = match (self.opponent_ref(a), self.opponent_ref(b)) {
            (Some(x), Some(y)) => (x, y),
            (Some(_), None) => return Ordering::Less,
            (None, Some(_)) => return Ordering::Greater,
            (None, None) => return Ordering::Equal,
        };
        if x.dead && y.dead {
            return Ordering::Equal;
        }
        if x.dead {
            return Ordering::Greater;
        }
        if y.dead {
            return Ordering::Less;
        }
        if x.qtime == -1 {
            return if y.qtime != -1 {
                Ordering::Greater
            } else {
                Ordering::Equal
            };
        }
        if y.qtime == -1 {
            return Ordering::Less;
        }
        x.qtime.cmp(&y.qtime)
    }

    fn sort_opponents_by_qtime(&mut self, len: usize) {
        let n = len.min(self.opponents.len());
        let mut slots = self.opponents[..n].to_vec();
        slots.sort_by(|&a, &b| self.compare_qtime(a, b));
        self.opponents[..n].copy_from_slice(&slots);
    }

    fn compare_pos(&self, a: RacerSlot, b: RacerSlot) -> Ordering {
        let (x, y) = match (self.opponent_ref(a), self.opponent_ref(b)) {
            (Some(x), Some(y)) => (x, y),
            (Some(_), None) => return Ordering::Less,
            (None, Some(_)) => return Ordering::Greater,
            (None, None) => return Ordering::Equal,
        };
        if x.dead && y.dead {
            return x.id.cmp(&y.id);
        }
        if x.dead {
            return Ordering::Greater;
        }
        if y.dead {
            return Ordering::Less;
        }
        if x.lap != y.lap {
            return y.lap.cmp(&x.lap);
        }
        if !y.starting && x.starting {
            return Ordering::Greater;
        }
        if y.starting && !x.starting {
            return Ordering::Less;
        }
        let gate_num = |opp: &Opponent| -> u32 {
            let Some(circuit) = self.current_circuit_ref() else {
                return 0;
            };
            let Some(gi) = opp.gate_index else {
                return 0;
            };
            circuit.gates.get(gi).map_or(0, |g| g.number)
        };
        let gx = gate_num(x);
        let gy = gate_num(y);
        if gx != gy {
            if gy == 0 && !y.starting {
                return Ordering::Greater;
            }
            if gx == 0 && !x.starting {
                return Ordering::Less;
            }
            return gy.cmp(&gx);
        }
        let px = if x.gate_progress.is_finite() {
            x.gate_progress
        } else {
            f32::NEG_INFINITY
        };
        let py = if y.gate_progress.is_finite() {
            y.gate_progress
        } else {
            f32::NEG_INFINITY
        };
        py.total_cmp(&px)
    }

    fn sort_opponents_by_pos(&mut self) {
        let n = self.active_opponent_len();
        let mut slots = self.opponents[..n].to_vec();
        slots.sort_by(|&a, &b| self.compare_pos(a, b));
        self.opponents[..n].copy_from_slice(&slots);
    }

    fn set_opponent_death<H: RacingHost>(&mut self, slot: RacerSlot, dead: bool, host: &H) {
        let already_finished = self.opponent_ref(slot).is_none_or(|o| o.finished);
        if already_finished {
            return;
        }
        if let Some(opp) = self.opponent_mut(slot) {
            opp.dead = dead;
        }
        if !dead {
            return;
        }
        if let Some(opp) = self.opponent_mut(slot) {
            opp.finished = true;
        }
        let n = self.active_opponent_len();
        let mut place = 0u32;
        for i in (0..n).rev() {
            let s = self.opponents[i];
            let is_alive_or_self = self.opponent_ref(s).is_some_and(|o| !o.dead || s == slot);
            if is_alive_or_self {
                place = (i + 1) as u32;
                break;
            }
        }
        let name = if let Some(opp) = self.opponent_mut(slot) {
            opp.id = place as i32;
            opp.race_time = 0;
            opp.name.clone()
        } else {
            String::new()
        };
        self.sort_opponents_by_pos();
        if !self.human_opponent.finished {
            let dnf = host.get_text(RACING_TEXT_DNF);
            let text = format!("{place} {name} {dnf}");
            self.indicators.race_flash_text(text, 2.0);
        }
    }

    fn fill_champ_results_internal(&mut self) {
        let Some(champ_idx) = self.current_champ else {
            return;
        };
        if champ_idx >= self.champs.len() {
            return;
        }
        let stop_cc = self.current_champ_circuit;
        let ai_count = self.champ_opponent_len().min(MAX_OPPONENTS);
        let champ = &mut self.champs[champ_idx];
        if champ.results.len() < ai_count + 1 {
            champ.results.resize(ai_count + 1, ChampResult::default());
        }
        for i in 0..ai_count {
            let mut pts = 0u32;
            for (j, cc) in champ.circuits.iter().enumerate() {
                pts = pts.saturating_add(Opponent::race_points_for_place(cc.final_positions[i]));
                if Some(j) == stop_cc {
                    break;
                }
            }
            champ.results[i] = ChampResult {
                racer: Some(RacerSlot::ChampOpponent(i)),
                points: pts,
            };
        }
        let mut human_pts = 0u32;
        for (j, cc) in champ.circuits.iter().enumerate() {
            human_pts = human_pts.saturating_add(Opponent::race_points_for_place(
                cc.final_positions[ai_count],
            ));
            if Some(j) == stop_cc {
                break;
            }
        }
        champ.results[ai_count] = ChampResult {
            racer: Some(RacerSlot::Human),
            points: human_pts,
        };
        champ.results[..=ai_count].sort_by_key(|a| std::cmp::Reverse(a.points));
    }

    fn final_positions_set_internal(&mut self) {
        let Some(champ_idx) = self.current_champ else {
            return;
        };
        let Some(cc_idx) = self.current_champ_circuit else {
            return;
        };
        let ai_count = self.champ_opponent_len().min(MAX_OPPONENTS);
        let mut place = 0u32;
        for i in 0..ai_count {
            let opp = &self.champ_opponents[i];
            if !opp.dead && opp.id >= 0 && place <= opp.id as u32 {
                place = (opp.id as u32).saturating_add(1);
            }
        }
        if !self.human_opponent.dead
            && self.human_opponent.id >= 0
            && place <= self.human_opponent.id as u32
        {
            place = (self.human_opponent.id as u32).saturating_add(1);
        }
        let mut positions = [0u32; CHAMP_RACERS];
        for (pos_slot, opp) in positions
            .iter_mut()
            .zip(self.champ_opponents.iter_mut())
            .take(ai_count)
        {
            if !opp.finished {
                opp.finished = true;
                opp.id = place as i32;
                place = place.saturating_add(1);
            }
            *pos_slot = if opp.dead || opp.id < 0 {
                0
            } else {
                opp.id as u32
            };
        }
        positions[ai_count] = if self.human_opponent.dead || self.human_opponent.id < 0 {
            0
        } else {
            self.human_opponent.id as u32
        };
        if let Some(champ) = self.champs.get_mut(champ_idx) {
            if let Some(cc) = champ.circuits.get_mut(cc_idx) {
                cc.final_positions_set = true;
                for (slot_idx, &pos) in positions.iter().enumerate().take(ai_count + 1) {
                    cc.set_final_pos(slot_idx, pos);
                }
            }
        }
    }

    fn finish_opponent_internal(&mut self, slot: RacerSlot, place: u32, time: u32) {
        let (name, is_dead) = match self.opponent_mut(slot) {
            Some(opp) => {
                opp.finished = true;
                opp.id = place as i32;
                opp.race_time = time as i32;
                (opp.name.clone(), opp.dead)
            }
            None => return,
        };
        if self.race_type == RACE_TYPE_CHAMPIONSHIP && self.race_mode == RACE_MODE_RACE {
            let champ_idx = match slot {
                RacerSlot::ChampOpponent(i) => i.min(MAX_OPPONENTS),
                RacerSlot::Human => self.champ_opponent_len().min(MAX_OPPONENTS),
            };
            let recorded_pos = if is_dead { 0 } else { place };
            if let Some(cc) = self.current_champ_circuit_mut() {
                cc.set_final_pos(champ_idx, recorded_pos);
            }
            self.fill_champ_results_internal();
        }
        if !self.human_opponent.finished {
            self.indicators
                .race_flash_text(format!("{place} {name}"), 2.0);
        }
    }

    fn fill_opponent_name_model_internal<H: RacingHost>(
        &self,
        opponent: &mut Opponent,
        index: u32,
        host: &mut H,
    ) -> usize {
        let mut chosen = (host.rnd_u32(OPPONENT_NAMES as u32) as usize) % OPPONENT_NAMES;
        if index == u32::MAX {
            let ai_count = self.champ_opponent_len();
            for _ in 0..OPPONENT_NAMES {
                let candidate_prefix: String = OPPONENT_ROSTER[chosen].0.chars().take(14).collect();
                let collision = self.champ_opponents[..ai_count].iter().any(|existing| {
                    let existing_prefix: String = existing.name.chars().take(14).collect();
                    existing_prefix == candidate_prefix
                });
                if !collision {
                    break;
                }
                chosen = (chosen + 1) % OPPONENT_NAMES;
            }
        } else {
            chosen = (index as usize) % OPPONENT_NAMES;
        }
        let (name, model, speed) = OPPONENT_ROSTER[chosen];
        opponent.name = name.chars().take(30).collect();
        opponent.driver_model = model;
        opponent.power_coeff = speed;
        chosen
    }

    fn get_opponent_from_car(&self, car_actor_id: u32) -> Option<&Opponent> {
        let count = self.active_opponent_len();
        for i in (0..count).rev() {
            let slot = self.opponents[i];
            if let Some(opp) = self.opponent_ref(slot) {
                if let Some(car) = &opp.car {
                    if car.actor_id == car_actor_id {
                        return Some(opp);
                    }
                }
            }
        }
        None
    }

    // =========================================================================
    // The 32 ported C_racing functions (RVAs 0x152e40..0x158f10)
    // =========================================================================

    /// `C_racing::GameInit` (`Game.exe` RVA `0x152e40`, VA `0x552e40`, `racing.cpp:1746-1780`).
    pub fn game_init<H: RacingHost>(&mut self, host: &mut H) {
        self.ensure_internal_buffers();
        self.power_timer.set(2000);
        for i in 0..PODIUM_SLOTS {
            self.podium_actors[i] = None;
            self.podium_frames[i] = None;
        }
        self.rcam_timer.set(0);
        self.camera.web_path_capacity = RACING_WEB_PATH_RESIZE;
        if let Some(circuit) = self.current_circuit_mut() {
            host.load_circuit_scene_data(circuit);
        }
        self.camera.race_cameras_initialized = true;
        self.tick_timer.set(500);
        self.race_time = 0;
        self.start_step = 0;
        self.race_state = RACE_STATE_START;
        self.repeat_race = false;
        self.bonus_car = 0;

        if !host.load_segments(&mut self.osegments) {
            self.clear_segments_internal();
            self.create_segments_internal();
        }
        self.current_segment.time = 0;
        self.segment_index = 0;
        self.point_index = 0;

        self.init_racers_internal();
        host.place_cars(self);
        self.activate_racers();

        let seg_id = host.get_segment_id_from_car_id(self.human_opponent.car_id);
        if let Some(first_seg) = self.osegments.get(seg_id).and_then(|v| v.first()) {
            self.current_segment = *first_seg;
        }
        if let Some(car) = &self.human_opponent.car {
            self.prev_car_pos = car.pos;
        }
    }

    /// `C_racing::GameDone` (`Game.exe` RVA `0x152f90`, VA `0x552f90`, `racing.cpp:1783-1798`).
    pub fn game_done<H: RacingHost>(&mut self, host: &mut H) {
        let _ = host.save_segments(&self.osegments);
        if let Some(circuit) = self.current_circuit_mut() {
            circuit.clear_gates();
            circuit.clear_race_cams();
        }
        self.human_opponent.game_done();
        let ai_count = self.champ_opponent_len();
        for i in 0..ai_count {
            self.champ_opponents[i].game_done();
        }
        self.clear_segments_internal();
        if let Some(circuit) = self.current_circuit_mut() {
            circuit.clear_paths();
        }
    }

    /// `C_racing::ActivateRacers` (`Game.exe` RVA `0x153040`, VA `0x553040`, `racing.cpp:1801-1840`).
    pub fn activate_racers(&mut self) {
        let count = self.active_opponent_len();
        for i in 0..count {
            let slot = self.opponents[i];
            if let Some(opp) = self.opponent_mut(slot) {
                opp.position = (i + 1) as u32;
            }
        }
        let human_id = self.human_opponent.human.map(|h| h.actor_id);
        let human_car_id = self.human_opponent.car.as_ref().map(|c| c.actor_id);
        self.camera.active_human_id = human_id;
        self.camera.camera_human_id = human_id;
        self.camera.active_player_id = human_id;
        self.camera.camera_player_id = human_id;
        self.camera.camera_car_id = human_car_id;
        if let Some(car) = &mut self.human_opponent.car {
            car.active_player_refreshed = true;
        }
        self.camera.camera_mode_changed = true;

        let best_time = self
            .current_circuit_ref()
            .and_then(|c| c.best_times.first())
            .map_or(0, |bt| bt.time);
        self.indicators.race_best_time = best_time;
        self.indicators.race_lap = self.human_opponent.lap.saturating_add(1);
        self.indicators.race_laps = self.laps;
        self.indicators.race_position = self.human_opponent.position;
        self.indicators.race_position_count = self.opponent_count;
        self.indicators.race_time = self.race_time;
        self.indicators.race_lap_time = self
            .race_time
            .saturating_sub(self.human_opponent.lap_start_time);

        self.indicators.radar_clear();
        self.indicators.radar_player_car = human_car_id;
        for i in 0..count {
            let slot = self.opponents[i];
            let car_id = self
                .opponent_ref(slot)
                .and_then(|o| o.car.as_ref())
                .map(|c| c.actor_id);
            self.indicators.radar_cars.push((car_id, u32::MAX));
            if let Some(opp) = self.opponent_mut(slot) {
                if let Some(car) = &mut opp.car {
                    car.locks = car.locks.saturating_add(1);
                }
            }
        }
        let edge_lens = self
            .current_circuit_ref()
            .map(|c| (c.left_path.len(), c.right_path.len()));
        if let Some((left_len, right_len)) = edge_lens {
            self.indicators.radar_left_edge_len = left_len;
            self.indicators.radar_right_edge_len = right_len;
        }
        self.indicators.show_flags |= INDF_TACHOMETR | INDF_PLAYER | INDF_RADAR | INDF_RACE;
        self.indicators.show_flags &= !INDF_CROSSHAIR;
        if self.damage {
            self.indicators.show_flags |= INDF_CAR_DAMAGE;
            self.indicators.car_damage = 0.0;
        } else {
            self.indicators.show_flags &= !INDF_CAR_DAMAGE;
        }
    }

    /// `C_racing::Tick` (`Game.exe` RVA `0x155e40`, VA `0x555e40`, `racing.cpp:2421-2565`).
    pub fn tick<H: RacingHost>(&mut self, time: u32, host: &mut H) {
        let count = self.active_opponent_len();
        if self.race_mode == RACE_MODE_QUALIFYING {
            host.tick_opponent(RacerSlot::Human, time);
        } else {
            for i in 0..count {
                let slot = self.opponents[i];
                host.tick_opponent(slot, time);
            }
        }

        match self.race_state {
            RACE_STATE_START => {
                if self.mission_race && !self.damage_asked {
                    host.execute_damage_difficulty_menu(&mut self.damage, &mut self.difficulty);
                    self.damage_asked = true;
                    let num = (self.num_opponents as usize).min(self.opponents.len());
                    for i in 0..num {
                        let slot = self.opponents[i];
                        if !self.damage {
                            if let Some(opp) = self.opponent_mut(slot) {
                                if let Some(car) = &mut opp.car {
                                    car.unbreakable = CARF_UNBREAKABLE;
                                }
                            }
                        }
                    }
                    if self.damage {
                        self.indicators.show_flags |= INDF_CAR_DAMAGE;
                        self.indicators.car_damage = 0.0;
                    } else {
                        self.indicators.show_flags &= !INDF_CAR_DAMAGE;
                    }
                }
                if self.tick_timer.advance(time) {
                    self.indicators.race_start_flag = self.start_step as u32;
                    self.start_step = self.start_step.saturating_add(1);
                    if self.start_step == RACE_START_DONE {
                        for i in 0..count {
                            let slot = self.opponents[i];
                            if let Some(opp) = self.opponent_mut(slot) {
                                if let Some(car) = &mut opp.car {
                                    car.locks = car.locks.saturating_sub(1);
                                }
                            }
                        }
                        self.race_state = RACE_STATE_RUN;
                        self.start_time = host.time_get_time();
                        if self.mission_race && count > 0 {
                            let first_slot = self.opponents[0];
                            let had_driver = self
                                .opponent_ref(first_slot)
                                .is_some_and(|o| o.driver.is_some());
                            if had_driver {
                                if let Some(opp) = self.opponent_mut(first_slot) {
                                    opp.driver = None;
                                    if let Some(car) = &mut opp.car {
                                        car.power = 0.0;
                                        car.brake = 0.0;
                                    }
                                }
                                host.del_driver_man(first_slot);
                            }
                            self.set_opponent_death(first_slot, true, host);
                        }
                    }
                    self.tick_timer.set(1000);
                }
            }
            RACE_STATE_RUN => {
                self.race_time = host.time_get_time().wrapping_sub(self.start_time);
                self.indicators.race_time = self.race_time;
                self.indicators.race_lap_time = self
                    .race_time
                    .saturating_sub(self.human_opponent.lap_start_time);
                if self.tick_timer.advance(time) {
                    self.tick_timer.set(500);
                    if self.race_mode == RACE_MODE_QUALIFYING {
                        self.do_gates(RacerSlot::Human, host);
                        self.human_opponent.position = 1;
                        self.indicators.race_position = 1;
                        self.indicators.race_position_count = self.opponent_count;
                        let should_die = !self.human_opponent.dead
                            && self.human_opponent.human.is_some_and(|h| {
                                h.dead
                                    || self
                                        .human_opponent
                                        .car
                                        .as_ref()
                                        .is_some_and(|c| c.act_state == ACTSTATE_NONE)
                            });
                        if should_die {
                            self.set_opponent_death(RacerSlot::Human, true, host);
                        }
                    } else {
                        for i in 0..count {
                            let slot = self.opponents[i];
                            self.do_gates(slot, host);
                        }
                        self.sort_opponents_by_pos();
                        for i in 0..count {
                            let slot = self.opponents[i];
                            if let Some(opp) = self.opponent_mut(slot) {
                                opp.position = (i + 1) as u32;
                            }
                            if slot == RacerSlot::Human {
                                self.indicators.race_position = self.human_opponent.position;
                                self.indicators.race_position_count = self.opponent_count;
                            }
                        }
                        // Death scan restarts from index 0 after each death (matching racing.cpp:2511-2528),
                        // bounded by count * (count + 1) iterations for total termination safety.
                        let max_iters = count.saturating_mul(count.saturating_add(1));
                        let mut i = 0usize;
                        let mut iters = 0usize;
                        while i < count && iters < max_iters {
                            iters += 1;
                            let slot = self.opponents[i];
                            let human_died = self.opponent_ref(slot).is_some_and(|o| {
                                o.human.is_some()
                                    && !o.dead
                                    && !o.finished
                                    && (o.human.is_some_and(|h| h.dead)
                                        || o.car
                                            .as_ref()
                                            .is_some_and(|c| c.act_state == ACTSTATE_NONE))
                            });
                            if human_died {
                                self.set_opponent_death(slot, true, host);
                                i = 0;
                                continue;
                            }
                            let slot = self.opponents[i];
                            let driver_died = self.opponent_ref(slot).is_some_and(|o| {
                                o.driver.is_some()
                                    && !o.dead
                                    && !o.finished
                                    && o.car.as_ref().is_some_and(|c| c.act_state == ACTSTATE_NONE)
                            });
                            if driver_died {
                                self.set_opponent_death(slot, true, host);
                                i = 0;
                                continue;
                            }
                            i += 1;
                        }
                    }

                    // Wrong-way detection (racing.cpp:2530-2540).
                    let wrong_way = self
                        .current_circuit_ref()
                        .and_then(|c| {
                            self.human_opponent
                                .gate_index
                                .and_then(|gi| c.gates.get(gi))
                        })
                        .and_then(|gate| {
                            self.human_opponent
                                .car
                                .as_ref()
                                .map(|car| gate.pos.vec_sub(car.pos).dot(car.velocity) < 0.0)
                        })
                        .unwrap_or(false);
                    if wrong_way {
                        if self.wrong_way_time == 0 {
                            self.wrong_way_time = self.race_time as i32;
                        }
                    } else {
                        self.wrong_way_time = 0;
                    }
                    if self.wrong_way_time != 0
                        && self.race_time.wrapping_sub(self.wrong_way_time as u32) > 5000
                        && !self.human_opponent.finished
                    {
                        self.indicators.show_flags |= INDF_RACE_WRONG;
                    } else {
                        self.indicators.show_flags &= !INDF_RACE_WRONG;
                    }
                    if self.damage {
                        if let Some(car) = &self.human_opponent.car {
                            let dmg = 1.0 - car.energy;
                            self.indicators.car_damage = if dmg.is_finite() { dmg } else { 0.0 };
                        }
                    }
                }
                if self.power_timer.advance(time) {
                    self.power_timer.set(500);
                    self.update_driver_power_c();
                }
            }
            _ => {}
        }

        if !self.human_opponent.finished {
            if let Some(car) = &self.human_opponent.car {
                let pos = car.pos;
                let delta = self.prev_car_pos.vec_sub(pos);
                let speed = car.speed;
                host.tick_segments(time, pos, delta, speed);
            }
        }
        if count > 0 {
            if let Some(car) = &self.human_opponent.car {
                self.prev_car_pos = car.pos;
            }
        }
        if self.rcam_timer.period != 0 && self.rcam_timer.advance(time) {
            let next = self.rcam_index.wrapping_add(1);
            self.set_rcam_index_internal(next);
        }
    }

    /// `C_racing::FlushText` (`Game.exe` RVA `0x156590`, VA `0x556590`, `racing.cpp:2593-2611`).
    pub fn flush_text<H: RacingHost>(
        &mut self,
        text: Option<&str>,
        text_id: u32,
        time: u32,
        host: &H,
    ) -> String {
        let minutes = time / 1000 / 60;
        let seconds = (time / 1000) % 60;
        let millis = time % 1000;
        let label = host.get_text(text_id);
        let buffer = match text {
            Some(prefix) => format!("{prefix}~{label} {minutes}:{seconds:02}:{millis:03}"),
            None => format!("{label} {minutes}:{seconds:02}:{millis:03}"),
        };
        if !self.human_opponent.finished {
            self.indicators.race_flash_text(buffer.clone(), 2.0);
        }
        buffer
    }

    /// `C_racing::TestBestLap` (`Game.exe` RVA `0x156640`, VA `0x556640`, `racing.cpp:2615-2668`).
    pub fn test_best_lap<H: RacingHost>(&mut self, slot: RacerSlot, time: u32, host: &H) -> bool {
        let (lap_time, opp_lap, opp_name, opp_car_id, opp_finished) = match self.opponent_mut(slot)
        {
            Some(opp) => {
                let lt = time.saturating_sub(opp.lap_start_time);
                if lt < opp.best_lap_time || opp.best_lap_time == 0 {
                    opp.best_lap_time = lt;
                }
                (lt, opp.lap, opp.name.clone(), opp.car_id, opp.finished)
            }
            None => return false,
        };
        let is_human = slot == RacerSlot::Human;
        let last_lap_text = if self.laps > 0 && opp_lap == (self.laps - 1) as u32 {
            Some(host.get_text(RACING_TEXT_LAST_LAP))
        } else {
            None
        };
        let last_lap_opt = last_lap_text.as_deref();

        let Some(circuit_idx) = self.current_circuit else {
            return false;
        };
        if circuit_idx >= self.circuits.len() {
            return false;
        }

        if self.circuits[circuit_idx].best_times.is_empty() {
            let best = BestTime::new(&opp_name, lap_time, opp_car_id);
            self.circuits[circuit_idx].best_times.push(best.clone());
            if let Some(opp) = self.opponent_mut(slot) {
                opp.set_best_lap_record(best);
            }
            if is_human && !opp_finished {
                self.flush_text(last_lap_opt, RACING_TEXT_BEST_LAP, lap_time, host);
            }
            self.indicators.race_best_time = self.circuits[circuit_idx].best_times[0].time;
            return true;
        }

        let insert_pos = self.circuits[circuit_idx]
            .best_times
            .iter()
            .position(|entry| lap_time < entry.time);

        if let Some(pos) = insert_pos {
            let best = BestTime::new(&opp_name, lap_time, opp_car_id);
            if is_human {
                if pos == 0 && !opp_finished {
                    self.flush_text(last_lap_opt, RACING_TEXT_BEST_LAP, best.time, host);
                } else {
                    self.flush_text(last_lap_opt, RACING_TEXT_LAP_TIME, best.time, host);
                }
            }
            let times = &mut self.circuits[circuit_idx].best_times;
            times.insert(pos, best.clone());
            if times.len() > CIRCUIT_BEST_TIMES {
                times.pop();
            }
            let top_time = times[0].time;
            if let Some(opp) = self.opponent_mut(slot) {
                opp.set_best_lap_record(best);
            }
            self.indicators.race_best_time = top_time;
            return true;
        }

        if self.circuits[circuit_idx].best_times.len() < CIRCUIT_BEST_TIMES {
            let best = BestTime::new(&opp_name, lap_time, opp_car_id);
            if let Some(opp) = self.opponent_mut(slot) {
                opp.set_best_lap_record(best.clone());
            }
            let times = &mut self.circuits[circuit_idx].best_times;
            times.push(best.clone());
            let top_time = times[0].time;
            self.indicators.race_best_time = top_time;
            if is_human {
                self.flush_text(last_lap_opt, RACING_TEXT_LAP_TIME, best.time, host);
            }
            return true;
        }

        if is_human && !opp_finished {
            self.flush_text(last_lap_opt, RACING_TEXT_LAP_TIME, lap_time, host);
        }
        false
    }

    /// `C_racing::TestBestRace` (`Game.exe` RVA `0x156960`, VA `0x556960`, `racing.cpp:2671-2702`).
    pub fn test_best_race(&mut self, slot: RacerSlot) -> bool {
        let (opp_name, opp_car_id) = match self.opponent_ref(slot) {
            Some(opp) => (opp.name.clone(), opp.car_id),
            None => return false,
        };
        let race_time = self.race_time;
        let Some(champ_idx) = self.current_champ else {
            return false;
        };
        let Some(cc_idx) = self.current_champ_circuit else {
            return false;
        };
        if champ_idx >= self.champs.len() || cc_idx >= self.champs[champ_idx].circuits.len() {
            return false;
        }

        let times = &mut self.champs[champ_idx].circuits[cc_idx].best_times;
        if times.is_empty() {
            let best = BestTime::new(&opp_name, race_time, opp_car_id);
            times.push(best.clone());
            if let Some(opp) = self.opponent_mut(slot) {
                opp.set_best_race_record(best);
            }
            return true;
        }

        if let Some(pos) = times.iter().position(|entry| race_time < entry.time) {
            let best = BestTime::new(&opp_name, race_time, opp_car_id);
            times.insert(pos, best.clone());
            if times.len() > CHAMP_CIRCUIT_BEST_TIMES {
                times.pop();
            }
            if let Some(opp) = self.opponent_mut(slot) {
                opp.set_best_race_record(best);
            }
            return true;
        }

        if times.len() < CHAMP_CIRCUIT_BEST_TIMES {
            let best = BestTime::new(&opp_name, race_time, opp_car_id);
            times.push(best.clone());
            if let Some(opp) = self.opponent_mut(slot) {
                opp.set_best_race_record(best);
            }
            return true;
        }

        false
    }

    /// `C_racing::EndRace` (`Game.exe` RVA `0x156b20`, VA `0x556b20`, `racing.cpp:2709-2837`).
    pub fn end_race<H: RacingHost>(&mut self, host: &mut H) -> bool {
        let has_first_car = self
            .opponents
            .first()
            .and_then(|&slot| self.opponent_ref(slot))
            .is_some_and(|o| o.car.is_some());
        if has_first_car {
            self.set_rcam_index_internal(0);
        }
        if self.human_opponent.car.is_some() {
            if !self.human_opponent.dead {
                let mut power = 1.0;
                let mut hidden_power = 1.0;
                self.get_power_coeff_by_difficulty(&mut power, &mut hidden_power);
                self.human_opponent.driver = Some(DriverState {
                    next_node: 1,
                    path: Vec::new(),
                    power_coeff: power,
                    hidden_power_coeff: hidden_power,
                });
            }
            if let Some(human) = &mut self.human_opponent.human {
                human.controls_locked = true;
            }
            if let Some(car) = &mut self.human_opponent.car {
                car.owner_cleared_slot0 = true;
                car.owner_cleared_slot1 = true;
            }
        }
        self.replay = false;
        let _ = host.save_best_times();

        match self.race_mode {
            RACE_MODE_PRACTICE => {
                self.laps = self.saved_laps;
                self.repeat_race = false;
                return true;
            }
            RACE_MODE_QUALIFYING => {
                self.generate_qualification(host);
                if self.human_opponent.dead {
                    self.human_opponent.qtime = -1;
                }
                let total = (self.champ_opponent_len() + 1).min(CHAMP_RACERS);
                self.num_opponents = total as u32;
                self.sort_opponents_by_qtime(total);
                for i in 0..total.min(self.opponents.len()) {
                    let slot = self.opponents[i];
                    if let Some(opp) = self.opponent_mut(slot) {
                        opp.position = (i + 1) as u32;
                        opp.id = (i + 1) as i32;
                        opp.finished = true;
                    }
                }
            }
            RACE_MODE_RACE
                if self.race_type == RACE_TYPE_CHAMPIONSHIP
                    && (self.human_opponent.id as u32) < 4 =>
            {
                if let (Some(champ_idx), Some(cc_idx)) =
                    (self.current_champ, self.current_champ_circuit)
                {
                    if champ_idx < self.champs.len()
                        && cc_idx < self.champs[champ_idx].circuits.len()
                    {
                        self.set_champ_circuit_lock_state(champ_idx, cc_idx, ER_LOCK_PASSED);
                        let circuits_len = self.champs[champ_idx].circuits.len();
                        if cc_idx + 1 < circuits_len {
                            if self.champs[champ_idx].circuits[cc_idx + 1].lock_state != 0 {
                                self.set_champ_circuit_lock_state(
                                    champ_idx,
                                    cc_idx + 1,
                                    ER_LOCK_OPEN,
                                );
                            }
                        } else {
                            let human_won_champ = self.champs[champ_idx]
                                .results
                                .first()
                                .is_some_and(|r| r.racer == Some(RacerSlot::Human));
                            if human_won_champ {
                                if champ_idx + 1 < self.champs.len() {
                                    if self.champs[champ_idx + 1].lock_state != 0 {
                                        self.champs[champ_idx + 1].lock_state = ER_LOCK_OPEN;
                                    }
                                    if !self.champs[champ_idx + 1].circuits.is_empty()
                                        && self.champs[champ_idx + 1].circuits[0].lock_state != 0
                                    {
                                        self.set_champ_circuit_lock_state(
                                            champ_idx + 1,
                                            0,
                                            ER_LOCK_OPEN,
                                        );
                                    }
                                }
                                self.champs[champ_idx].lock_state = ER_LOCK_PASSED;
                                self.bonus_car = self.champs[champ_idx].bonus_car as i32;
                            }
                        }
                    }
                }
            }
            _ => {}
        }

        let mut menu = Some(EndRaceMenu::SingleRaceResults);
        let mut steps = 0usize;
        while let Some(active_menu) = menu {
            if steps >= MAX_END_RACE_MENU_STEPS {
                break;
            }
            steps += 1;
            match host.execute_end_race_menu(active_menu) {
                RACEMENU_RESULT_CONTINUE => {
                    self.laps = self.saved_laps;
                    if self.race_mode == RACE_MODE_QUALIFYING {
                        self.race_mode = RACE_MODE_RACE;
                        self.repeat_race = true;
                        return true;
                    }
                    if self.race_type == RACE_TYPE_SINGLE || self.race_mode == RACE_MODE_PRACTICE {
                        self.repeat_race = false;
                        return true;
                    }
                    menu = Some(EndRaceMenu::ChampionshipResults);
                }
                RACEMENU_RESULT_RETRY => {
                    self.repeat_race = true;
                    return true;
                }
                RACEMENU_RESULT_CHAMP_CONTINUE => {
                    self.final_positions_set_internal();
                    self.fill_champ_results_internal();
                    let _ = host.save_champs_profile();
                    if self.bonus_car != 0 && self.bonus_car != -1 {
                        host.race_cars_add_win(self.bonus_car as u32);
                        menu = Some(EndRaceMenu::BonusCar(self.bonus_car as u32));
                    } else {
                        self.repeat_race = false;
                        return true;
                    }
                }
                RACEMENU_RESULT_BONUS_CAR => {
                    self.repeat_race = false;
                    return true;
                }
                _ => {
                    return true;
                }
            }
        }
        true
    }

    /// `C_racing::SetCurrentCircuit` (`Game.exe` RVA `0x156f60`, VA `0x556f60`, `racing.cpp:2840-2844`).
    pub fn set_current_circuit(&mut self, circuit_idx: Option<usize>) {
        self.current_circuit = circuit_idx.filter(|&idx| idx < self.circuits.len());
        self.human_opponent.qtime = -1;
    }

    /// `C_racing::GenerateQualification` (`Game.exe` RVA `0x156f80`, VA `0x556f80`, `racing.cpp:2847-2861`).
    pub fn generate_qualification<H: RacingHost>(&mut self, host: &mut H) {
        host.load_car_details();
        let diff2 = self.get_difficulty2();
        let ai_count = self.champ_opponent_len().min(MAX_OPPONENTS);
        if self.opponents.is_empty() {
            self.opponents.push(RacerSlot::Human);
        }
        if self.opponents.len() < ai_count + 1 {
            self.opponents.resize(ai_count + 1, RacerSlot::Human);
        }
        for i in 0..ai_count {
            let car_id = self.champ_opponents[i].car_id;
            let seg_id = host.get_segment_id_from_car_id(car_id);
            let base_time = self.get_segment_total_time_internal(seg_id);
            let rnd_val = host.rnd_unit();
            let rnd_clamped = if rnd_val.is_finite() {
                rnd_val.clamp(0.0, 1.0)
            } else {
                0.0
            };
            let spread = diff2 * 0.15 + rnd_clamped * 0.15;
            let scaled = ((f64::from(spread) + 0.85) * f64::from(base_time))
                .clamp(0.0, f64::from(i32::MAX)) as u32;
            self.champ_opponents[i].qtime = scaled as i32;
            self.champ_opponents[i].race_time = scaled as i32;
            self.opponents[i + 1] = RacerSlot::ChampOpponent(i);
        }
        host.unload_car_details();
    }

    /// `C_racing::GetDifficulty2` (`Game.exe` RVA `0x157030`, VA `0x557030`, `racing.cpp:2864-2880`).
    pub fn get_difficulty2(&self) -> f32 {
        match self.difficulty {
            RACING_DIFFICULTY_VERY_EASY => 0.0,
            RACING_DIFFICULTY_EASY => 0.2,
            RACING_DIFFICULTY_NORMAL => 0.5,
            RACING_DIFFICULTY_HARD => 0.8,
            RACING_DIFFICULTY_EXTREME => 1.0,
            _ => 1.0,
        }
    }

    /// `C_racing::GetPowerCoeffByDifficulty` (`Game.exe` RVA `0x157080`, VA `0x557080`, `racing.cpp:2883-2908`).
    pub fn get_power_coeff_by_difficulty(&self, power: &mut f32, hidden_power: &mut f32) {
        match self.difficulty {
            RACING_DIFFICULTY_VERY_EASY => {
                *power = 0.6;
                *hidden_power = 0.6;
            }
            RACING_DIFFICULTY_EASY => {
                *power = 0.8;
                *hidden_power = 0.8;
            }
            RACING_DIFFICULTY_NORMAL => {
                *power = 1.0;
                *hidden_power = 1.0;
            }
            RACING_DIFFICULTY_HARD => {
                *power = 1.2;
                *hidden_power = 1.3;
            }
            RACING_DIFFICULTY_EXTREME => {
                *power = 1.3;
                *hidden_power = 1.4;
            }
            _ => {}
        }
    }

    /// `C_racing::StartTimer` (`Game.exe` RVA `0x157120`, VA `0x557120`, `racing.cpp:2911-2914`).
    pub fn start_timer<H: RacingHost>(&mut self, host: &mut H) {
        self.pause_time = host.time_get_time();
    }

    /// `C_racing::AddElapsedTime` (`Game.exe` RVA `0x157140`, VA `0x557140`, `racing.cpp:2917-2921`).
    pub fn add_elapsed_time<H: RacingHost>(&mut self, host: &mut H) {
        self.pause_time = host.time_get_time().wrapping_sub(self.pause_time);
        self.start_time = self.start_time.wrapping_add(self.pause_time);
    }

    /// `C_racing::GMenuTogleResultsVisibility` (`Game.exe` RVA `0x157170`, VA `0x557170`, `racing.cpp:2924-2927`).
    pub fn gmenu_toggle_results_visibility(&mut self) {
        self.results_visible = !self.results_visible;
    }

    /// `C_racing::GMenuGetResultsVisibility` (`Game.exe` RVA `0x157180`, VA `0x557180`, `racing.cpp:2930-2933`).
    pub fn gmenu_get_results_visibility(&self) -> bool {
        self.results_visible
    }

    /// `C_racing::LoadReplay` (`Game.exe` RVA `0x1571d0`, VA `0x5571d0`, `racing.cpp:2958-2981`).
    ///
    /// Reads laps, race mode, human car/model, and AI opponent records from a replay header buffer,
    /// writing each newly assigned opponent `driver_model` back into the buffer as the native binary does.
    pub fn load_replay<H: RacingHost>(&mut self, data: &mut [u8], host: &mut H) -> bool {
        if data.len() < REPLAY_HEADER_BYTES + REPLAY_RECORD_BYTES {
            return false;
        }
        let read_u32 = |buf: &[u8], off: usize| -> u32 {
            u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
        };
        let total_records = (data.len() - REPLAY_HEADER_BYTES) / REPLAY_RECORD_BYTES;
        let ai_count = total_records.saturating_sub(1).min(MAX_OPPONENTS);

        self.laps = read_u32(data, 0) as i32;
        self.race_mode = read_u32(data, 4) as i32;
        self.human_opponent.car_id = read_u32(data, 8);
        self.human_opponent.driver_model = read_u32(data, 12);

        self.champ_opponents.clear();
        if self.champ_opponents.try_reserve(ai_count).is_err() {
            return false;
        }
        self.champ_opponent_count = 0;
        self.opponent_count = 0;
        self.num_opponents = 0;

        for i in 0..ai_count {
            let off = REPLAY_HEADER_BYTES + (i + 1) * REPLAY_RECORD_BYTES;
            let car_id = read_u32(data, off);
            let mut opponent = Opponent::with_car_id(car_id);
            self.fill_opponent_name_model_internal(&mut opponent, u32::MAX, host);
            let model_bytes = opponent.driver_model.to_le_bytes();
            data[off + 4..off + 8].copy_from_slice(&model_bytes);
            self.champ_opponents.push(opponent);
            self.champ_opponent_count = self.champ_opponent_count.saturating_add(1);
        }
        true
    }

    /// `C_racing::GetCurrentCircuitID` (`Game.exe` RVA `0x157280`, VA `0x557280`, `racing.cpp:2984-2992`).
    pub fn get_current_circuit_id(&self) -> i32 {
        match self.current_circuit {
            Some(idx) if idx < self.circuits.len() => idx as i32,
            _ => -1,
        }
    }

    /// `C_racing::GetCurrentChampID` (`Game.exe` RVA `0x1572b0`, VA `0x5572b0`, `racing.cpp:2995-3003`).
    pub fn get_current_champ_id(&self) -> i32 {
        match self.current_champ {
            Some(idx) if idx < self.champs.len() => idx as i32,
            _ => -1,
        }
    }

    /// `C_racing::SetDamage` (`Game.exe` RVA `0x1574d0`, VA `0x5574d0`, `racing.cpp:3061-3064`).
    pub fn set_damage(&mut self, damage: bool) {
        self.damage = damage;
    }

    /// `C_racing::CreatePodium` (`Game.exe` RVA `0x1574e0`, VA `0x5574e0`, `racing.cpp:3067-3154`).
    pub fn create_podium<H: RacingHost>(&mut self, host: &mut H) {
        self.ensure_internal_buffers();
        let count = self.active_opponent_len();

        // First pass: podium human actors ("FMVZavod01".."FMVZavod03") in slots 0..3.
        for place in 1..=PODIUM_PLACES {
            for i in 0..count {
                let slot = self.opponents[i];
                let Some(opp) = self.opponent_ref(slot) else {
                    continue;
                };
                if opp.id != place as i32 {
                    continue;
                }
                let file_opt = opp
                    .human_model_file
                    .as_deref()
                    .and_then(|name| name.rsplit_once('\\').map(|(_, tail)| tail))
                    .map(str::to_string);
                let idx = place - 1;
                if let Some(file) = file_opt {
                    let frame_name = format!("FMVZavod0{place}");
                    if host.open_podium_model(&file, false)
                        && host.init_podium_actor(&frame_name, &file, false)
                    {
                        self.podium_frames[idx] = Some(PodiumFrame {
                            frame_name: frame_name.clone(),
                            model_file: file.clone(),
                        });
                        self.podium_actors[idx] = Some(PodiumActor {
                            frame_name,
                            model_file: file,
                            place,
                            is_car: false,
                        });
                    } else {
                        self.podium_frames[idx] = None;
                        self.podium_actors[idx] = None;
                    }
                } else {
                    self.podium_frames[idx] = None;
                    self.podium_actors[idx] = None;
                }
                break;
            }
        }

        // Second pass: podium car actors ("FMVcar01".."FMVcar03") in slots 3..6.
        for place in 1..=PODIUM_PLACES {
            for i in 0..count {
                let slot = self.opponents[i];
                let Some(opp) = self.opponent_ref(slot) else {
                    continue;
                };
                if opp.id != place as i32 {
                    continue;
                }
                let file_opt = opp
                    .car_model_file
                    .as_deref()
                    .and_then(|name| name.rsplit_once('\\').map(|(_, tail)| tail))
                    .map(str::to_string);
                let idx = place + 2;
                if let Some(file) = file_opt {
                    let frame_name = format!("FMVcar0{place}");
                    if host.open_podium_model(&file, true)
                        && host.init_podium_actor(&frame_name, &file, true)
                    {
                        self.podium_frames[idx] = Some(PodiumFrame {
                            frame_name: frame_name.clone(),
                            model_file: file.clone(),
                        });
                        self.podium_actors[idx] = Some(PodiumActor {
                            frame_name,
                            model_file: file,
                            place,
                            is_car: true,
                        });
                    } else {
                        self.podium_frames[idx] = None;
                        self.podium_actors[idx] = None;
                    }
                } else {
                    self.podium_frames[idx] = None;
                    self.podium_actors[idx] = None;
                }
                break;
            }
        }
    }

    /// `C_racing::DeletePodium` (`Game.exe` RVA `0x157d00`, VA `0x557d00`, `racing.cpp:3157-3175`).
    pub fn delete_podium<H: RacingHost>(&mut self, host: &mut H) {
        self.ensure_internal_buffers();
        for i in 0..PODIUM_SLOTS {
            if let Some(actor) = self.podium_actors[i].take() {
                host.on_delete_podium_actor(&actor);
            }
            if let Some(frame) = self.podium_frames[i].take() {
                host.on_release_podium_frame(&frame);
            }
        }
    }

    /// `C_racing::FakeFinalPositions` (`Game.exe` RVA `0x157d70`, VA `0x557d70`, `racing.cpp:3178-3198`).
    pub fn fake_final_positions(&mut self) {
        let count = self.active_opponent_len();
        let mut place = 0u32;
        for i in 0..count {
            let slot = self.opponents[i];
            if let Some(opp) = self.opponent_ref(slot) {
                if !opp.dead && opp.id >= 0 && place <= opp.id as u32 {
                    place = (opp.id as u32).saturating_add(1);
                }
            }
        }
        for j in 0..count {
            let slot = self.opponents[j];
            if let Some(opp) = self.opponent_mut(slot) {
                if !opp.finished {
                    opp.finished = true;
                    opp.id = place as i32;
                    place = place.saturating_add(1);
                }
            }
        }
    }

    /// `C_racing::TestGate` (`Game.exe` RVA `0x157dd0`, VA `0x557dd0`, `racing.cpp:3201-3217`).
    pub fn test_gate(&mut self, slot: RacerSlot) -> i32 {
        let (pos, gate_idx) = match self.opponent_ref(slot) {
            Some(opp) => match (&opp.car, opp.gate_index) {
                (Some(car), Some(gi)) => (car.ai_pos_front, gi),
                _ => return GATE_NOT_FOUND,
            },
            None => return GATE_NOT_FOUND,
        };
        let (next_idx, prev_idx) = match self
            .current_circuit_ref()
            .and_then(|c| c.gates.get(gate_idx))
        {
            Some(g) => (g.next, g.prev),
            None => return GATE_NOT_FOUND,
        };

        let mut progress = 0.0f32;
        if self.intern_test_gate(gate_idx, pos, &mut progress) {
            if let Some(opp) = self.opponent_mut(slot) {
                opp.gate_progress = progress;
            }
            return 0;
        }
        if self.intern_test_gate(next_idx, pos, &mut progress) {
            if let Some(opp) = self.opponent_mut(slot) {
                opp.gate_progress = progress;
            }
            return 1;
        }
        if self.intern_test_gate(prev_idx, pos, &mut progress) {
            if let Some(opp) = self.opponent_mut(slot) {
                opp.gate_progress = progress;
            }
            return -1;
        }
        GATE_NOT_FOUND
    }

    /// `C_racing::TestAllGates` (`Game.exe` RVA `0x157e80`, VA `0x557e80`, `racing.cpp:3220-3230`).
    pub fn test_all_gates(&mut self, slot: RacerSlot) -> i32 {
        let pos = match self.opponent_ref(slot).and_then(|o| o.car.as_ref()) {
            Some(car) => car.ai_pos_front,
            None => return -1,
        };
        let gate_count = match self.current_circuit_ref() {
            Some(c) => c.gates.len(),
            None => return -1,
        };
        let mut progress = 0.0f32;
        for i in 0..gate_count {
            if self.intern_test_gate(i, pos, &mut progress) {
                if let Some(opp) = self.opponent_mut(slot) {
                    opp.gate_progress = progress;
                }
                return i as i32;
            }
        }
        -1
    }

    /// `C_racing::InternTestGate` (`Game.exe` RVA `0x157f00`, VA `0x557f00`, `racing.cpp:3233-3260`).
    pub fn intern_test_gate(&self, gate_idx: usize, pos: Vec3, t: &mut f32) -> bool {
        let Some(circuit) = self.current_circuit_ref() else {
            return false;
        };
        let Some(gate) = circuit.gates.get(gate_idx) else {
            return false;
        };
        let Some(prev) = circuit.gates.get(gate.prev) else {
            return false;
        };

        let a = Vec2::new(prev.side_node_pos.x, prev.side_node_pos.z);
        let b = Vec2::new(gate.node_pos.x, gate.node_pos.z);

        let dir1 = prev.side_node_pos.vec_sub(prev.node_pos);
        let mut n1 = Vec2::new(dir1.z, -dir1.x);
        n1.normalize_in_place();

        let dir2 = gate.side_node_pos.vec_sub(gate.node_pos);
        let mut n2 = Vec2::new(-dir2.z, dir2.x);
        n2.normalize_in_place();

        let p = Vec2::new(pos.x, pos.z);
        let da = p.vec_sub(a);
        let d1 = n1.dot(da);
        let d2 = n2.dot(p.vec_sub(b));
        let denom = d1 + d2;
        if !denom.is_finite() || denom.abs() <= MRG_ZERO {
            return false;
        }
        let r = d1 / denom;
        if r.is_finite() && (0.0..=1.0).contains(&r) {
            *t = r;
            return true;
        }
        false
    }

    /// `C_racing::DoGates` (`Game.exe` RVA `0x158190`, VA `0x558190`, `racing.cpp:3263-3353`).
    pub fn do_gates<H: RacingHost>(&mut self, slot: RacerSlot, host: &H) {
        let Some(circuit_idx) = self.current_circuit else {
            return;
        };
        if circuit_idx >= self.circuits.len() || self.circuits[circuit_idx].gates.is_empty() {
            return;
        }

        match self.test_gate(slot) {
            1 => {
                let Some(old_gate_idx) = self.opponent_ref(slot).and_then(|o| o.gate_index) else {
                    return;
                };
                if old_gate_idx >= self.circuits[circuit_idx].gates.len() {
                    return;
                }
                let gate_count = self.circuits[circuit_idx].gates.len();
                let old_gate_number = self.circuits[circuit_idx].gates[old_gate_idx].number;
                if old_gate_number == (gate_count / 2) as u32 {
                    if let Some(opp) = self.opponent_mut(slot) {
                        opp.recreate_path = true;
                    }
                }

                let is_starting = self.opponent_ref(slot).is_none_or(|o| o.starting);
                if old_gate_idx == 0 && !is_starting {
                    let (new_lap, was_lap_started, old_lap_start, position) =
                        match self.opponent_mut(slot) {
                            Some(opp) => {
                                opp.lap = opp.lap.saturating_add(1);
                                (opp.lap, opp.lap_started, opp.lap_start_time, opp.position)
                            }
                            None => return,
                        };
                    if slot == RacerSlot::Human {
                        self.indicators.race_lap = new_lap.saturating_add(1);
                        self.indicators.race_laps = self.laps;
                    }
                    if was_lap_started {
                        self.test_best_lap(slot, self.race_time, host);
                    } else if let Some(opp) = self.opponent_mut(slot) {
                        opp.lap_started = true;
                    }
                    if self.race_mode == RACE_MODE_QUALIFYING && slot == RacerSlot::Human {
                        self.human_opponent.qtime =
                            self.race_time.saturating_sub(old_lap_start) as i32;
                    }
                    let cur_race_time = self.race_time;
                    if let Some(opp) = self.opponent_mut(slot) {
                        opp.lap_start_time = cur_race_time;
                    }
                    if self.laps >= 0 && new_lap == self.laps as u32 {
                        if self.race_mode == RACE_MODE_RACE
                            && self.race_type == RACE_TYPE_CHAMPIONSHIP
                        {
                            self.test_best_race(slot);
                        }
                        self.finish_opponent_internal(slot, position, self.race_time);
                    }
                    for gate in &mut self.circuits[circuit_idx].gates {
                        gate.pass_time = 0;
                    }
                }

                let cur_gate_idx = self
                    .opponent_ref(slot)
                    .and_then(|o| o.gate_index)
                    .unwrap_or(old_gate_idx);
                if cur_gate_idx < self.circuits[circuit_idx].gates.len()
                    && self.circuits[circuit_idx].gates[cur_gate_idx].timed
                {
                    let (lap_start, opp_finished) = self
                        .opponent_ref(slot)
                        .map_or((0, true), |o| (o.lap_start_time, o.finished));
                    let lap_elapsed = self.race_time.saturating_sub(lap_start);
                    let existing_pass = self.circuits[circuit_idx].gates[cur_gate_idx].pass_time;
                    if existing_pass == 0 {
                        self.circuits[circuit_idx].gates[cur_gate_idx].pass_time = lap_elapsed;
                        if slot == RacerSlot::Human
                            && !opp_finished
                            && !self.human_opponent.finished
                        {
                            let label = host.get_text(RACING_TEXT_CHECKPOINT);
                            let text = format!(
                                "{label} {}:{:02}:{:03}",
                                lap_elapsed / 1000 / 60,
                                (lap_elapsed / 1000) % 60,
                                lap_elapsed % 1000
                            );
                            self.indicators.race_flash_text(text, 2.0);
                        }
                    } else if slot == RacerSlot::Human
                        && !opp_finished
                        && !self.human_opponent.finished
                    {
                        let diff = existing_pass.abs_diff(lap_elapsed);
                        let sign = if lap_elapsed >= existing_pass {
                            '+'
                        } else {
                            '-'
                        };
                        let label = host.get_text(RACING_TEXT_CHECKPOINT);
                        let text = format!(
                            "{label} {}:{:02}:{:03}  {sign}{}:{:02}:{:03}",
                            lap_elapsed / 1000 / 60,
                            (lap_elapsed / 1000) % 60,
                            lap_elapsed % 1000,
                            diff / 1000 / 60,
                            (diff / 1000) % 60,
                            diff % 1000
                        );
                        self.indicators.race_flash_text(text, 2.0);
                    }
                }

                let next_idx = self.circuits[circuit_idx].gates[old_gate_idx].next;
                if let Some(opp) = self.opponent_mut(slot) {
                    opp.gate_index = Some(next_idx);
                }
                let first_next = self.circuits[circuit_idx].gates[0].next;
                let two_past_first = self.circuits[circuit_idx]
                    .gates
                    .get(first_next)
                    .map(|g| g.next);
                if Some(next_idx) == two_past_first {
                    if let Some(opp) = self.opponent_mut(slot) {
                        opp.starting = false;
                        opp.lap_started = true;
                        if opp.driver.is_some() {
                            opp.recreate_path = true;
                        }
                    }
                }
            }
            -1 => {
                let Some(old_gate_idx) = self.opponent_ref(slot).and_then(|o| o.gate_index) else {
                    return;
                };
                if old_gate_idx >= self.circuits[circuit_idx].gates.len() {
                    return;
                }
                let prev_idx = self.circuits[circuit_idx].gates[old_gate_idx].prev;
                if prev_idx == 0 {
                    let new_lap = match self.opponent_mut(slot) {
                        Some(opp) => {
                            opp.lap = opp.lap.saturating_sub(1);
                            opp.starting = false;
                            opp.lap_started = false;
                            opp.lap
                        }
                        None => return,
                    };
                    if slot == RacerSlot::Human {
                        self.indicators.race_lap = new_lap.saturating_add(1);
                        self.indicators.race_laps = self.laps;
                    }
                }
                if let Some(opp) = self.opponent_mut(slot) {
                    opp.gate_index = Some(prev_idx);
                }
            }
            GATE_NOT_FOUND => {
                let idx = self.test_all_gates(slot);
                if idx >= 0 {
                    if let Some(opp) = self.opponent_mut(slot) {
                        opp.gate_index = Some(idx as usize);
                    }
                }
            }
            _ => {}
        }
    }

    /// `C_racing::IsLastChampCircuit` (`Game.exe` RVA `0x1584d0`, VA `0x5584d0`, `racing.cpp:3356-3362`).
    pub fn is_last_champ_circuit(&self) -> bool {
        let Some(champ_idx) = self.current_champ else {
            return false;
        };
        let Some(champ) = self.champs.get(champ_idx) else {
            return false;
        };
        if champ.circuits.is_empty() {
            return false;
        }
        self.current_champ_circuit == Some(champ.circuits.len() - 1)
    }

    /// `C_racing::UpdateDriverPowerC` (`Game.exe` RVA `0x158520`, VA `0x558520`, `racing.cpp:3368-3485`).
    pub fn update_driver_power_c(&mut self) {
        let count = self.active_opponent_len();
        let human_pos = self.human_opponent.position;
        for i in 0..count {
            let slot = self.opponents[i];
            let has_driver = self.opponent_ref(slot).is_some_and(|o| o.driver.is_some());
            if !has_driver {
                continue;
            }
            let mut power = 1.0f32;
            let mut hidden_power = 1.0f32;
            self.get_power_coeff_by_difficulty(&mut power, &mut hidden_power);
            let distance = self.get_distance_by_gates(RacerSlot::Human, slot);
            let d = if distance.is_finite() {
                (distance.clamp(-1e9, 1e9) as i32).saturating_abs()
            } else {
                0
            };
            let (opp_pos, opp_power_coeff) = match self.opponent_ref(slot) {
                Some(opp) => (opp.position, opp.power_coeff),
                None => continue,
            };

            let scale = if opp_pos < human_pos {
                if d > 150 {
                    match self.difficulty {
                        RACING_DIFFICULTY_VERY_EASY => 0.3,
                        RACING_DIFFICULTY_EASY => 0.6,
                        RACING_DIFFICULTY_NORMAL => 0.8,
                        RACING_DIFFICULTY_HARD => 0.9,
                        RACING_DIFFICULTY_EXTREME => 1.0,
                        _ => 1.0,
                    }
                } else if d > 100 {
                    match self.difficulty {
                        RACING_DIFFICULTY_VERY_EASY => 0.4,
                        RACING_DIFFICULTY_EASY => 0.8,
                        RACING_DIFFICULTY_NORMAL => 0.9,
                        RACING_DIFFICULTY_HARD | RACING_DIFFICULTY_EXTREME => 1.0,
                        _ => 1.0,
                    }
                } else {
                    1.0
                }
            } else if d > 300 {
                match self.difficulty {
                    RACING_DIFFICULTY_VERY_EASY => 0.9,
                    RACING_DIFFICULTY_NORMAL => 1.1,
                    RACING_DIFFICULTY_HARD => 1.05,
                    RACING_DIFFICULTY_EXTREME => 1.1,
                    _ => 1.0,
                }
            } else if d > 150 {
                match self.difficulty {
                    RACING_DIFFICULTY_VERY_EASY => 0.9,
                    RACING_DIFFICULTY_NORMAL => 1.05,
                    RACING_DIFFICULTY_HARD => 1.06,
                    RACING_DIFFICULTY_EXTREME => 1.07,
                    _ => 1.0,
                }
            } else {
                1.0
            };

            power *= scale * opp_power_coeff;
            hidden_power *= scale * opp_power_coeff;
            if let Some(opp) = self.opponent_mut(slot) {
                if let Some(driver) = &mut opp.driver {
                    driver.power_coeff = power;
                    driver.hidden_power_coeff = hidden_power;
                }
            }
        }
    }

    /// `C_racing::GetDistanceByGates` (`Game.exe` RVA `0x158790`, VA `0x558790`, `racing.cpp:3488-3526`).
    pub fn get_distance_by_gates(&self, racer_slot: RacerSlot, other_slot: RacerSlot) -> f32 {
        let mut result = 0.0f32;
        let Some(circuit) = self.current_circuit_ref() else {
            return result;
        };
        let Some(racer) = self.opponent_ref(racer_slot) else {
            return result;
        };
        let Some(other) = self.opponent_ref(other_slot) else {
            return result;
        };
        let Some(racer_gate) = racer.gate_index.and_then(|gi| circuit.gates.get(gi)) else {
            return result;
        };
        let Some(other_gate) = other.gate_index.and_then(|gi| circuit.gates.get(gi)) else {
            return result;
        };

        let gate_count = circuit.gates.len();
        let from = (racer_gate.number as usize).min(gate_count);
        let to = (other_gate.number as usize).min(gate_count);

        if racer.lap == other.lap {
            if to > from {
                for gate in &circuit.gates[from..to] {
                    result += gate.distance;
                }
            } else if to < from {
                for gate in &circuit.gates[to..from] {
                    result -= gate.distance;
                }
            }
        } else if racer.lap >= other.lap {
            for gate in &circuit.gates[to..gate_count] {
                result -= gate.distance;
            }
            for gate in &circuit.gates[0..from] {
                result -= gate.distance;
            }
        } else {
            for gate in &circuit.gates[from..gate_count] {
                result += gate.distance;
            }
            for gate in &circuit.gates[0..to] {
                result -= gate.distance;
            }
        }
        result
    }

    /// `C_racing::TestniPredvidaciKolize` (`Game.exe` RVA `0x1588a0`, VA `0x5588a0`, `racing.cpp:3546-3639`).
    pub fn testni_predvidaci_kolize(
        &self,
        car: &mut CarActor,
        driver: Option<&DriverState>,
        active_actors: &[CarActor],
        inactive_actors: &[CarActor],
    ) -> Option<u32> {
        let mut best = f32::MAX;
        let mut result: Option<u32> = None;

        let previous = car.collision_actor_id.take();
        if let Some(prev_id) = previous {
            if car.collision_actor_type == ACTOR_CAR && car.hit_front {
                return Some(prev_id);
            }
        }

        let mut own_curve = Vec::new();
        let mut other_curve = Vec::new();
        self.fill_driver_curve(car, driver, &mut own_curve, true, 0.95);

        for actor in active_actors.iter().rev() {
            if actor.actor_type != ACTOR_CAR || actor.actor_id == car.actor_id {
                continue;
            }
            let car_speed = car.speed * 3.6;
            let other_speed = actor.speed * 3.6;
            if car.pos.vec_sub(actor.pos).magnitude() < other_speed + car_speed {
                let mut other_driver: Option<&DriverState> = None;
                if let Some(opponent) = self.get_opponent_from_car(actor.actor_id) {
                    other_driver = opponent.driver.as_ref();
                    if other_driver.is_some() && opponent.ojed_car_id == Some(car.actor_id) {
                        continue;
                    }
                }
                let radius = if actor.speed < 0.5 { 1.1 } else { 0.95 };
                self.fill_driver_curve(actor, other_driver, &mut other_curve, false, radius);
                let t = test_curve_curve(&own_curve, 0.95, &other_curve, radius);
                if t.is_finite() && t != f32::MAX && (0.0..1.0).contains(&t) && t < best {
                    best = t;
                    result = Some(actor.actor_id);
                }
                self.fill_driver_curve(actor, other_driver, &mut other_curve, true, radius);
                let t = test_curve_curve(&own_curve, 0.95, &other_curve, radius);
                if t.is_finite() && t != f32::MAX && (0.0..1.0).contains(&t) && t < best {
                    best = t;
                    result = Some(actor.actor_id);
                }
            }
        }

        self.fill_driver_curve(car, driver, &mut own_curve, true, 0.95);
        for actor in inactive_actors.iter().rev() {
            if actor.actor_type != ACTOR_CAR || actor.actor_id == car.actor_id {
                continue;
            }
            let car_speed = car.speed * 3.6;
            let other_speed = actor.speed * 3.6;
            if car.pos.vec_sub(actor.pos).magnitude() < other_speed + car_speed {
                let mut other_driver: Option<&DriverState> = None;
                if let Some(opponent) = self.get_opponent_from_car(actor.actor_id) {
                    other_driver = opponent.driver.as_ref();
                    if other_driver.is_some() && opponent.ojed_car_id == Some(car.actor_id) {
                        continue;
                    }
                }
                self.fill_driver_curve(actor, other_driver, &mut other_curve, false, 1.1);
                let t = test_curve_curve(&own_curve, 0.95, &other_curve, 1.1);
                if t.is_finite() && t != f32::MAX && (0.0..1.0).contains(&t) && t < best {
                    best = t;
                    result = Some(actor.actor_id);
                }
                self.fill_driver_curve(actor, other_driver, &mut other_curve, true, 1.1);
                let t = test_curve_curve(&own_curve, 0.95, &other_curve, 1.1);
                if t.is_finite() && t != f32::MAX && (0.0..1.0).contains(&t) && t < best {
                    best = t;
                    result = Some(actor.actor_id);
                }
            }
        }

        result
    }

    /// `C_racing::FillDriverCurve` (`Game.exe` RVA `0x158f10`, VA `0x558f10`, `racing.cpp:3646-3699`).
    pub fn fill_driver_curve(
        &self,
        car: &CarActor,
        driver: Option<&DriverState>,
        curve: &mut Vec<CurveSpherePoint>,
        from_rear: bool,
        margin: f32,
    ) {
        curve.clear();
        let reach = if car.speed.is_finite() {
            car.speed * 3.6
        } else {
            0.0
        };
        let safe_margin = if margin.is_finite() { margin } else { 0.0 };

        let start_pos = if !from_rear {
            car.ai_pos_rear.vec_add(car.dir.scale(safe_margin))
        } else {
            car.ai_pos_front.vec_sub(car.dir.scale(safe_margin))
        };
        let mut pt = CurveSpherePoint {
            pos: start_pos,
            t: 0.0,
        };
        curve.push(pt);

        if let Some(drv) = driver {
            if !drv.path.is_empty() {
                let mut idx = drv.next_node % drv.path.len();
                let mut rem = reach;
                let mut np = drv.path[idx].pos;
                let mut dist = np.vec_sub(pt.pos).magnitude();
                let mut steps = 0usize;
                while dist < rem && steps < MAX_DRIVER_CURVE_POINTS {
                    rem -= dist;
                    pt.pos = np;
                    pt.t = if reach.abs() > MRG_ZERO {
                        (reach - rem) / reach
                    } else {
                        0.0
                    };
                    curve.push(pt);
                    idx += 1;
                    if idx == drv.path.len() {
                        idx = 0;
                    }
                    np = drv.path[idx].pos;
                    dist = np.vec_sub(pt.pos).magnitude();
                    steps += 1;
                }
                let d = np.vec_sub(pt.pos).normalize_or_zero();
                let ext = (rem + 0.01).abs();
                pt.pos = pt.pos.vec_add(d.scale(ext));
                pt.t = 1.0;
                curve.push(pt);
                return;
            }
        }

        let v = car.velocity.normalize_or_zero().scale((reach + 0.1).abs());
        pt.pos = pt.pos.vec_add(v);
        pt.t = 1.0;
        curve.push(pt);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build an 8-gate closed octagonal loop in XZ (clockwise radial spokes every 45 degrees),
    /// with each gate spaced 100m along the ring so `prev`, `current`, and `next` spans are
    /// strictly disjoint.
    fn make_rect_circuit() -> Circuit {
        let mut c = Circuit::new("Central Island", "trat01");
        let n = 8usize;
        for i in 0..n {
            let angle = -(i as f32) * std::f32::consts::FRAC_PI_4;
            let (sin_a, cos_a) = angle.sin_cos();
            let node = Vec3::new(100.0 * cos_a, 0.0, 100.0 * sin_a);
            let side = Vec3::new(120.0 * cos_a, 0.0, 120.0 * sin_a);
            let next = (i + 1) % n;
            let prev = (i + n - 1) % n;
            let gate = RacingGate::new(node, side, i as u32, next, prev, i == 1, 100.0);
            c.gates.push(gate);
            c.left_path.push(node);
            c.right_path.push(side);
        }
        c.race_cams.push(CircuitRaceCam {
            node_id: 1,
            gate_from: Some(0),
            gate_to: Some(1),
        });
        c
    }

    /// Helper returning a point strictly midway inside gate `gate_idx`'s span on the 8-gate octagon.
    fn octagon_span_point(gate_idx: usize) -> Vec3 {
        let mid_angle = -((gate_idx as f32) - 0.5) * std::f32::consts::FRAC_PI_4;
        let (sin_a, cos_a) = mid_angle.sin_cos();
        Vec3::new(110.0 * cos_a, 0.0, 110.0 * sin_a)
    }

    #[derive(Default)]
    struct TestHost {
        now_ms: u32,
        rnd_seq_u32: Vec<u32>,
        rnd_seq_f32: Vec<f32>,
        menu_results: Vec<u32>,
        menu_calls: Vec<EndRaceMenu>,
        damage_menu_calls: usize,
        damage_menu_choice: Option<(bool, i32)>,
        saved_best_times: usize,
        saved_champs_profile: usize,
        saved_segments: usize,
        loaded_segments: bool,
        bonus_cars_won: Vec<u32>,
        ticked_opponents: Vec<(RacerSlot, u32)>,
        deleted_driver_men: Vec<RacerSlot>,
        tick_segments_calls: usize,
        deleted_podium_actors: Vec<String>,
        released_podium_frames: Vec<String>,
        fail_podium_open_for: Option<String>,
        car_details_loads: usize,
        car_details_unloads: usize,
        place_cars_called: bool,
    }

    impl RacingHost for TestHost {
        fn time_get_time(&mut self) -> u32 {
            self.now_ms
        }

        fn rnd_u32(&mut self, max: u32) -> u32 {
            if max == 0 {
                return 0;
            }
            if !self.rnd_seq_u32.is_empty() {
                self.rnd_seq_u32.remove(0) % max
            } else {
                0
            }
        }

        fn rnd_unit(&mut self) -> f32 {
            if !self.rnd_seq_f32.is_empty() {
                self.rnd_seq_f32.remove(0)
            } else {
                0.5
            }
        }

        fn load_circuit_scene_data(&mut self, circuit: &mut Circuit) {
            if circuit.gates.is_empty() {
                let sample = make_rect_circuit();
                circuit.gates = sample.gates;
                circuit.left_path = sample.left_path;
                circuit.right_path = sample.right_path;
                circuit.race_cams = sample.race_cams;
            }
        }

        fn load_segments(&mut self, _osegments: &mut [Vec<RacingSegment>]) -> bool {
            self.loaded_segments
        }

        fn save_segments(&mut self, _osegments: &[Vec<RacingSegment>]) -> bool {
            self.saved_segments += 1;
            true
        }

        fn tick_segments(&mut self, _time: u32, _pos: Vec3, _delta: Vec3, _speed: f32) -> bool {
            self.tick_segments_calls += 1;
            true
        }

        fn place_cars(&mut self, racing: &mut RacingUiCamera) {
            self.place_cars_called = true;
            racing.human_opponent.car = Some(CarActor {
                actor_id: 100,
                pos: Vec3::new(10.0, 0.0, 5.0),
                ai_pos_front: Vec3::new(10.0, 0.0, 7.0),
                ai_pos_rear: Vec3::new(10.0, 0.0, 3.0),
                energy: 0.75,
                ..CarActor::default()
            });
            racing.human_opponent.human = Some(HumanActor {
                actor_id: 200,
                dead: false,
                controls_locked: false,
            });
            for (idx, opp) in racing.champ_opponents.iter_mut().enumerate() {
                opp.car = Some(CarActor {
                    actor_id: 101 + idx as u32,
                    pos: Vec3::new(10.0, 0.0, 15.0 + idx as f32 * 5.0),
                    ai_pos_front: Vec3::new(10.0, 0.0, 17.0 + idx as f32 * 5.0),
                    ai_pos_rear: Vec3::new(10.0, 0.0, 13.0 + idx as f32 * 5.0),
                    ..CarActor::default()
                });
                opp.driver = Some(DriverState::default());
            }
        }

        fn tick_opponent(&mut self, slot: RacerSlot, time: u32) {
            self.ticked_opponents.push((slot, time));
        }

        fn del_driver_man(&mut self, slot: RacerSlot) {
            self.deleted_driver_men.push(slot);
        }

        fn execute_damage_difficulty_menu(&mut self, damage: &mut bool, difficulty: &mut i32) {
            self.damage_menu_calls += 1;
            if let Some((d, diff)) = self.damage_menu_choice {
                *damage = d;
                *difficulty = diff;
            }
        }

        fn execute_end_race_menu(&mut self, menu: EndRaceMenu) -> u32 {
            self.menu_calls.push(menu);
            if !self.menu_results.is_empty() {
                self.menu_results.remove(0)
            } else {
                RACEMENU_RESULT_CONTINUE
            }
        }

        fn save_best_times(&mut self) -> bool {
            self.saved_best_times += 1;
            true
        }

        fn save_champs_profile(&mut self) -> bool {
            self.saved_champs_profile += 1;
            true
        }

        fn race_cars_add_win(&mut self, bonus_car: u32) {
            self.bonus_cars_won.push(bonus_car);
        }

        fn load_car_details(&mut self) {
            self.car_details_loads += 1;
        }

        fn unload_car_details(&mut self) {
            self.car_details_unloads += 1;
        }

        fn open_podium_model(&mut self, file: &str, _is_car: bool) -> bool {
            self.fail_podium_open_for.as_deref() != Some(file)
        }

        fn on_delete_podium_actor(&mut self, actor: &PodiumActor) {
            self.deleted_podium_actors.push(actor.frame_name.clone());
        }

        fn on_release_podium_frame(&mut self, frame: &PodiumFrame) {
            self.released_podium_frames.push(frame.frame_name.clone());
        }
    }

    #[test]
    fn difficulty_and_power_coeff_tables_match_native() {
        let mut r = RacingUiCamera::new();
        let expected_diff = [
            (RACING_DIFFICULTY_VERY_EASY, 0.0),
            (RACING_DIFFICULTY_EASY, 0.2),
            (RACING_DIFFICULTY_NORMAL, 0.5),
            (RACING_DIFFICULTY_HARD, 0.8),
            (RACING_DIFFICULTY_EXTREME, 1.0),
            (99, 1.0),
        ];
        for (diff, want) in expected_diff {
            r.difficulty = diff;
            assert!((r.get_difficulty2() - want).abs() < 1e-6);
        }

        let expected_power = [
            (RACING_DIFFICULTY_VERY_EASY, 0.6, 0.6),
            (RACING_DIFFICULTY_EASY, 0.8, 0.8),
            (RACING_DIFFICULTY_NORMAL, 1.0, 1.0),
            (RACING_DIFFICULTY_HARD, 1.2, 1.3),
            (RACING_DIFFICULTY_EXTREME, 1.3, 1.4),
        ];
        for (diff, want_p, want_h) in expected_power {
            r.difficulty = diff;
            let mut p = 0.0;
            let mut h = 0.0;
            r.get_power_coeff_by_difficulty(&mut p, &mut h);
            assert!((p - want_p).abs() < 1e-6);
            assert!((h - want_h).abs() < 1e-6);
        }

        // Unknown difficulty leaves outputs untouched (no default branch in native switch).
        r.difficulty = -1;
        let mut p = 0.77;
        let mut h = 0.88;
        r.get_power_coeff_by_difficulty(&mut p, &mut h);
        assert!((p - 0.77).abs() < 1e-6);
        assert!((h - 0.88).abs() < 1e-6);
    }

    #[test]
    fn timer_pause_and_visibility_and_damage_and_ids() {
        let mut r = RacingUiCamera::new();
        let mut host = TestHost {
            now_ms: 1000,
            ..TestHost::default()
        };
        r.start_time = 500;
        r.start_timer(&mut host);
        assert_eq!(r.pause_time, 1000);
        host.now_ms = 1350;
        r.add_elapsed_time(&mut host);
        assert_eq!(r.pause_time, 350);
        assert_eq!(r.start_time, 850);

        assert!(!r.gmenu_get_results_visibility());
        r.gmenu_toggle_results_visibility();
        assert!(r.gmenu_get_results_visibility());
        r.gmenu_toggle_results_visibility();
        assert!(!r.gmenu_get_results_visibility());

        r.set_damage(false);
        assert!(!r.damage);
        r.set_damage(true);
        assert!(r.damage);

        assert_eq!(r.get_current_circuit_id(), -1);
        assert_eq!(r.get_current_champ_id(), -1);
        r.circuits.push(make_rect_circuit());
        r.circuits.push(make_rect_circuit());
        r.human_opponent.qtime = 42_000;
        r.set_current_circuit(Some(1));
        assert_eq!(r.get_current_circuit_id(), 1);
        assert_eq!(r.human_opponent.qtime, -1);

        let mut champ = Championship::new(10);
        champ.circuits.push(ChampCircuit::new(0, 3));
        champ.circuits.push(ChampCircuit::new(1, 5));
        r.champs.push(champ);
        r.current_champ = Some(0);
        assert_eq!(r.get_current_champ_id(), 0);
        r.current_champ_circuit = Some(0);
        assert!(!r.is_last_champ_circuit());
        r.current_champ_circuit = Some(1);
        assert!(r.is_last_champ_circuit());
    }

    #[test]
    fn game_init_activate_racers_and_game_done() {
        let mut r = RacingUiCamera::new();
        r.circuits.push(Circuit::new("Track 1", "trat01"));
        r.current_circuit = Some(0);
        r.race_mode = RACE_MODE_RACE;
        r.human_opponent.car_id = 5;
        r.champ_opponents.push(Opponent::with_car_id(6));
        r.champ_opponent_count = 1;
        r.podium_actors[0] = Some(PodiumActor {
            frame_name: "stale".to_string(),
            model_file: "stale.4ds".to_string(),
            place: 1,
            is_car: false,
        });

        let mut host = TestHost::default();
        r.game_init(&mut host);

        assert!(host.place_cars_called);
        assert_eq!(r.power_timer.period, 2000);
        assert_eq!(r.rcam_timer.period, 0);
        assert_eq!(r.tick_timer.period, 500);
        assert_eq!(r.race_state, RACE_STATE_START);
        assert_eq!(r.camera.web_path_capacity, RACING_WEB_PATH_RESIZE);
        assert!(r.camera.race_cameras_initialized);
        assert!(r.podium_actors[0].is_none());
        assert_eq!(r.opponent_count, 2);
        assert_eq!(r.indicators.radar_cars.len(), 2);
        assert_eq!(r.indicators.radar_player_car, Some(100));
        assert!(
            r.human_opponent
                .car
                .as_ref()
                .unwrap()
                .active_player_refreshed
        );
        assert_eq!(r.human_opponent.car.as_ref().unwrap().locks, 1);
        assert_ne!(r.indicators.show_flags & INDF_RACE, 0);
        assert_ne!(r.indicators.show_flags & INDF_CAR_DAMAGE, 0);
        assert_eq!(r.indicators.show_flags & INDF_CROSSHAIR, 0);
        assert!(!r.osegments[5].is_empty());
        assert_eq!(r.prev_car_pos, Vec3::new(10.0, 0.0, 5.0));

        r.game_done(&mut host);
        assert_eq!(host.saved_segments, 1);
        assert!(r.circuits[0].gates.is_empty());
        assert!(r.circuits[0].race_cams.is_empty());
        assert!(r.circuits[0].left_path.is_empty());
        assert!(r.human_opponent.car.is_none());
        assert!(r.champ_opponents[0].car.is_none());
        assert!(r.osegments[5].is_empty());
    }

    #[test]
    fn tick_countdown_mission_race_wrong_way_and_damage() {
        let mut r = RacingUiCamera::new();
        r.circuits.push(make_rect_circuit());
        r.current_circuit = Some(0);
        r.race_mode = RACE_MODE_RACE;
        r.mission_race = true;
        r.damage = true;
        r.human_opponent.car_id = 1;
        r.champ_opponents.push(Opponent::with_car_id(2));
        r.champ_opponent_count = 1;

        let mut host = TestHost {
            now_ms: 10_000,
            damage_menu_choice: Some((true, RACING_DIFFICULTY_HARD)),
            ..TestHost::default()
        };
        r.game_init(&mut host);
        assert_eq!(r.opponent_count, 2);

        // 4 countdown steps (first period 500ms, then 1000ms each).
        r.tick(600, &mut host);
        assert_eq!(host.damage_menu_calls, 1);
        assert!(r.damage_asked);
        assert_eq!(r.start_step, 1);
        assert_eq!(r.race_state, RACE_STATE_START);

        r.tick(1100, &mut host);
        r.tick(1100, &mut host);
        r.tick(1100, &mut host);
        assert_eq!(r.start_step, RACE_START_DONE);
        assert_eq!(r.race_state, RACE_STATE_RUN);
        assert_eq!(r.start_time, 10_000);
        // Mission race kills opponents[0] at green light and deletes its driver.
        assert_eq!(host.deleted_driver_men.len(), 1);
        let first_slot = r.opponents[0];
        // After SetDeath re-sorts, the dead racer moves to the back; verify one opponent is dead.
        assert!(
            r.human_opponent.dead || r.champ_opponents[0].dead,
            "first_slot={first_slot:?}"
        );

        // Drive the wrong way for > 5 seconds.
        // Gate 1 center is at angle -45 deg (pos ~ (77.8, 0, -77.8)); moving opposite to (gate.pos - car.pos).
        r.human_opponent.dead = false;
        r.human_opponent.finished = false;
        r.human_opponent.gate_index = Some(1);
        if let Some(car) = &mut r.human_opponent.car {
            car.pos = Vec3::new(0.0, 0.0, 0.0);
            car.ai_pos_front = octagon_span_point(1);
            car.velocity = Vec3::new(-10.0, 0.0, 10.0);
            car.energy = 0.6;
        }
        // First periodic tick after countdown has period 1000ms (set at end of RACE_STATE_START).
        host.now_ms = 11_000;
        r.tick(1100, &mut host);
        assert_eq!(r.wrong_way_time, 1000);
        assert_eq!(r.indicators.show_flags & INDF_RACE_WRONG, 0);
        assert!((r.indicators.car_damage - 0.4).abs() < 1e-5);

        // Subsequent periodic ticks have period 500ms; after >5000ms wrong-way flag turns on.
        host.now_ms = 16_500;
        r.tick(600, &mut host);
        assert_ne!(r.indicators.show_flags & INDF_RACE_WRONG, 0);
        assert!(host.tick_segments_calls > 0);
    }

    #[test]
    fn flush_text_and_best_lap_and_best_race_ordering() {
        let mut r = RacingUiCamera::new();
        r.circuits.push(make_rect_circuit());
        r.current_circuit = Some(0);
        r.laps = 3;
        let mut champ = Championship::new(1);
        champ.circuits.push(ChampCircuit::new(0, 3));
        r.champs.push(champ);
        r.current_champ = Some(0);
        r.current_champ_circuit = Some(0);
        r.human_opponent.name = "Tommy".to_string();
        r.human_opponent.car_id = 7;
        r.human_opponent.lap = 2; // laps - 1 -> LAST LAP prefix
        r.human_opponent.lap_start_time = 10_000;

        let host = TestHost::default();
        let s1 = r.flush_text(None, RACING_TEXT_LAP_TIME, 65_123, &host);
        assert_eq!(s1, "LAP TIME 1:05:123");
        let s2 = r.flush_text(Some("LAST LAP"), RACING_TEXT_BEST_LAP, 61_004, &host);
        assert_eq!(s2, "LAST LAP~BEST LAP 1:01:004");

        // First best lap record inserted.
        assert!(r.test_best_lap(RacerSlot::Human, 75_000, &host));
        assert_eq!(r.human_opponent.best_lap_time, 65_000);
        assert_eq!(r.circuits[0].best_times.len(), 1);
        assert_eq!(r.indicators.race_best_time, 65_000);

        // Faster lap beats top record.
        assert!(r.test_best_lap(RacerSlot::Human, 70_000, &host));
        assert_eq!(r.human_opponent.best_lap_time, 60_000);
        assert_eq!(r.circuits[0].best_times[0].time, 60_000);
        assert_eq!(
            r.human_opponent.best_lap_record.as_ref().unwrap().time,
            60_000
        );

        // Fill circuit best times beyond CIRCUIT_BEST_TIMES (12).
        for k in 0..15u32 {
            r.test_best_lap(RacerSlot::Human, 80_000 + k * 1000, &host);
        }
        assert_eq!(r.circuits[0].best_times.len(), CIRCUIT_BEST_TIMES);
        // Slower than all 12 entries returns false.
        assert!(!r.test_best_lap(RacerSlot::Human, 500_000, &host));

        // TestBestRace ordering and CHAMP_CIRCUIT_BEST_TIMES (10) cap.
        r.race_time = 200_000;
        assert!(r.test_best_race(RacerSlot::Human));
        r.race_time = 180_000;
        assert!(r.test_best_race(RacerSlot::Human));
        assert_eq!(r.champs[0].circuits[0].best_times[0].time, 180_000);
        for k in 0..12u32 {
            r.race_time = 190_000 + k * 500;
            r.test_best_race(RacerSlot::Human);
        }
        assert_eq!(
            r.champs[0].circuits[0].best_times.len(),
            CHAMP_CIRCUIT_BEST_TIMES
        );
        r.race_time = 999_999;
        assert!(!r.test_best_race(RacerSlot::Human));
    }

    #[test]
    fn end_race_practice_qualifying_and_championship_unlocks() {
        let mut r = RacingUiCamera::new();
        r.circuits.push(make_rect_circuit());
        r.circuits.push(make_rect_circuit());
        r.current_circuit = Some(0);
        r.laps = 5;
        r.saved_laps = 3;

        // Practice returns immediately and restores saved_laps.
        r.race_mode = RACE_MODE_PRACTICE;
        let mut host = TestHost::default();
        assert!(r.end_race(&mut host));
        assert_eq!(r.laps, 3);
        assert!(!r.repeat_race);
        assert_eq!(host.saved_best_times, 1);

        // Qualifying generates AI times, sorts grid, and transitions to RACE on CONTINUE.
        r.race_mode = RACE_MODE_QUALIFYING;
        r.race_type = RACE_TYPE_SINGLE;
        r.human_opponent.qtime = 50_000;
        r.human_opponent.car_id = 0;
        let mut ai = Opponent::with_car_id(1);
        ai.name = "AI1".to_string();
        r.champ_opponents.push(ai);
        r.champ_opponent_count = 1;
        r.osegments[1].push(RacingSegment {
            time: 60_000,
            ..RacingSegment::default()
        });
        host.menu_results = vec![RACEMENU_RESULT_CONTINUE];
        assert!(r.end_race(&mut host));
        assert_eq!(r.race_mode, RACE_MODE_RACE);
        assert!(r.repeat_race);
        assert_eq!(host.car_details_loads, 1);
        assert_eq!(host.car_details_unloads, 1);

        // Championship final circuit victory unlocks next championship and awards bonus car.
        let mut c0 = Championship::new(1);
        c0.bonus_car = 42;
        c0.circuits.push(ChampCircuit::new(0, 3));
        c0.results[0] = ChampResult {
            racer: Some(RacerSlot::Human),
            points: 10,
        };
        let mut c1 = Championship::new(2);
        c1.circuits.push(ChampCircuit::new(1, 3));
        r.champs = vec![c0, c1];
        r.current_champ = Some(0);
        r.current_champ_circuit = Some(0);
        r.race_type = RACE_TYPE_CHAMPIONSHIP;
        r.race_mode = RACE_MODE_RACE;
        r.human_opponent.id = 1;
        r.human_opponent.dead = false;
        r.human_opponent.car = Some(CarActor::default());
        r.human_opponent.human = Some(HumanActor::default());
        host.menu_results = vec![
            RACEMENU_RESULT_CONTINUE,
            RACEMENU_RESULT_CHAMP_CONTINUE,
            RACEMENU_RESULT_BONUS_CAR,
        ];
        assert!(r.end_race(&mut host));
        assert_eq!(r.champs[0].lock_state, ER_LOCK_PASSED);
        assert_eq!(r.champs[1].lock_state, ER_LOCK_OPEN);
        assert_eq!(r.champs[1].circuits[0].lock_state, ER_LOCK_OPEN);
        assert_eq!(r.circuits[1].lock_state, ER_LOCK_OPEN);
        assert_eq!(r.bonus_car, 42);
        assert_eq!(host.bonus_cars_won, vec![42]);
        assert_eq!(host.saved_champs_profile, 1);
        assert!(r.human_opponent.human.unwrap().controls_locked);
        assert!(r.human_opponent.car.as_ref().unwrap().owner_cleared_slot0);
        assert!(r.human_opponent.car.as_ref().unwrap().owner_cleared_slot1);
    }

    #[test]
    fn load_replay_parses_header_and_writes_back_models() {
        let mut r = RacingUiCamera::new();
        let mut host = TestHost {
            rnd_seq_u32: vec![0, 0], // second collides with first -> advances to index 1
            ..TestHost::default()
        };

        // Too short buffer safely rejected.
        let mut short = vec![0u8; 20];
        assert!(!r.load_replay(&mut short, &mut host));

        // 8 byte header + 3 records (1 human + 2 AI) = 8 + 3 * 0x24 = 116 bytes.
        let mut buf = vec![0u8; REPLAY_HEADER_BYTES + 3 * REPLAY_RECORD_BYTES];
        buf[0..4].copy_from_slice(&5u32.to_le_bytes()); // laps
        buf[4..8].copy_from_slice(&(RACE_MODE_RACE as u32).to_le_bytes()); // race_mode
        buf[8..12].copy_from_slice(&11u32.to_le_bytes()); // human car_id
        buf[12..16].copy_from_slice(&0x3au32.to_le_bytes()); // human driver_model
                                                             // AI 0 car_id at offset 44
        buf[44..48].copy_from_slice(&22u32.to_le_bytes());
        // AI 1 car_id at offset 80
        buf[80..84].copy_from_slice(&33u32.to_le_bytes());

        assert!(r.load_replay(&mut buf, &mut host));
        assert_eq!(r.laps, 5);
        assert_eq!(r.race_mode, RACE_MODE_RACE);
        assert_eq!(r.human_opponent.car_id, 11);
        assert_eq!(r.human_opponent.driver_model, 0x3a);
        assert_eq!(r.champ_opponent_count, 2);
        assert_eq!(r.champ_opponents[0].car_id, 22);
        assert_eq!(r.champ_opponents[1].car_id, 33);
        assert_ne!(r.champ_opponents[0].name, r.champ_opponents[1].name);
        let written_model0 = u32::from_le_bytes([buf[48], buf[49], buf[50], buf[51]]);
        let written_model1 = u32::from_le_bytes([buf[84], buf[85], buf[86], buf[87]]);
        assert_eq!(written_model0, r.champ_opponents[0].driver_model);
        assert_eq!(written_model1, r.champ_opponents[1].driver_model);
    }

    #[test]
    fn create_delete_podium_and_fake_final_positions() {
        let mut r = RacingUiCamera::new();
        r.human_opponent.id = 1;
        r.human_opponent.finished = true;
        r.human_opponent.human_model_file = Some(r"models\tommy.4ds".to_string());
        r.human_opponent.car_model_file = Some(r"models\car1.4ds".to_string());

        let mut ai1 = Opponent::with_car_id(2);
        ai1.id = 0; // unfinished -> FakeFinalPositions assigns place 2
        ai1.human_model_file = Some(r"models\driver2.4ds".to_string());
        ai1.car_model_file = Some(r"models\car2.4ds".to_string());

        let mut ai2 = Opponent::with_car_id(3);
        ai2.id = 0; // unfinished -> FakeFinalPositions assigns place 3
        ai2.human_model_file = Some(r"models\driver3.4ds".to_string());
        ai2.car_model_file = Some(r"models\fail_car.4ds".to_string());

        r.champ_opponents = vec![ai1, ai2];
        r.champ_opponent_count = 2;
        r.opponents = vec![
            RacerSlot::Human,
            RacerSlot::ChampOpponent(0),
            RacerSlot::ChampOpponent(1),
        ];
        r.opponent_count = 3;

        r.fake_final_positions();
        assert_eq!(r.human_opponent.id, 1);
        assert_eq!(r.champ_opponents[0].id, 2);
        assert!(r.champ_opponents[0].finished);
        assert_eq!(r.champ_opponents[1].id, 3);
        assert!(r.champ_opponents[1].finished);

        let mut host = TestHost {
            fail_podium_open_for: Some("fail_car.4ds".to_string()),
            ..TestHost::default()
        };
        r.create_podium(&mut host);
        assert_eq!(
            r.podium_actors[0].as_ref().unwrap().frame_name,
            "FMVZavod01"
        );
        assert_eq!(
            r.podium_actors[1].as_ref().unwrap().frame_name,
            "FMVZavod02"
        );
        assert_eq!(
            r.podium_actors[2].as_ref().unwrap().frame_name,
            "FMVZavod03"
        );
        assert_eq!(r.podium_actors[3].as_ref().unwrap().frame_name, "FMVcar01");
        assert_eq!(r.podium_actors[4].as_ref().unwrap().frame_name, "FMVcar02");
        assert!(r.podium_actors[5].is_none()); // failed open

        r.delete_podium(&mut host);
        assert_eq!(host.deleted_podium_actors.len(), 5);
        assert_eq!(host.released_podium_frames.len(), 5);
        assert!(r.podium_actors.iter().all(Option::is_none));
        assert!(r.podium_frames.iter().all(Option::is_none));
    }

    #[test]
    fn gates_intern_test_all_and_do_gates_lap_and_distance() {
        let mut r = RacingUiCamera::new();
        r.circuits.push(make_rect_circuit());
        r.current_circuit = Some(0);
        r.laps = 2;
        r.race_mode = RACE_MODE_RACE;
        r.race_time = 15_000;
        r.human_opponent.name = "Player".to_string();
        r.human_opponent.gate_index = Some(0);
        r.human_opponent.starting = true;
        r.human_opponent.position = 1;
        r.human_opponent.car = Some(CarActor {
            // Midway between gate 0 and gate 1 on the 8-gate octagon.
            ai_pos_front: octagon_span_point(1),
            ..CarActor::default()
        });

        let mut t = -1.0;
        assert!(r.intern_test_gate(1, octagon_span_point(1), &mut t));
        assert!((t - 0.5).abs() < 1e-4);
        // Gate 1 is next from gate 0 -> TestGate returns 1.
        assert_eq!(r.test_gate(RacerSlot::Human), 1);
        assert!((r.human_opponent.gate_progress - 0.5).abs() < 1e-4);
        assert_eq!(r.test_all_gates(RacerSlot::Human), 1);

        let host = TestHost::default();
        // Advance gate 0 -> 1.
        r.do_gates(RacerSlot::Human, &host);
        assert_eq!(r.human_opponent.gate_index, Some(1));

        // Move into gate 2 -> gate 1 is timed -> flashes checkpoint & clears starting.
        r.human_opponent.car.as_mut().unwrap().ai_pos_front = octagon_span_point(2);
        r.do_gates(RacerSlot::Human, &host);
        assert_eq!(r.human_opponent.gate_index, Some(2));
        assert!(!r.human_opponent.starting);
        assert!(r.human_opponent.lap_started);
        assert!(r
            .indicators
            .flashed_texts
            .iter()
            .any(|(msg, _)| msg.contains("CHECKPOINT")));

        // Advance to half-way gate (8 / 2 = 4) and then into gate 5 -> sets recreate_path.
        for next_g in 3..=5 {
            r.human_opponent.car.as_mut().unwrap().ai_pos_front = octagon_span_point(next_g);
            r.do_gates(RacerSlot::Human, &host);
            assert_eq!(r.human_opponent.gate_index, Some(next_g));
        }
        assert!(r.human_opponent.recreate_path);

        // Test backward gate crossing (5 -> 4).
        r.human_opponent.car.as_mut().unwrap().ai_pos_front = octagon_span_point(4);
        r.do_gates(RacerSlot::Human, &host);
        assert_eq!(r.human_opponent.gate_index, Some(4));

        // Distance by gates & UpdateDriverPowerC rubber-banding.
        let mut ai = Opponent::with_car_id(2);
        ai.gate_index = Some(2);
        ai.lap = 0;
        ai.position = 2;
        ai.power_coeff = 1.0;
        ai.driver = Some(DriverState::default());
        r.champ_opponents.push(ai);
        r.champ_opponent_count = 1;
        r.opponents = vec![RacerSlot::Human, RacerSlot::ChampOpponent(0)];
        r.opponent_count = 2;

        // Human is at gate 4, AI is at gate 2 -> distance = -200m (AI behind by 200m).
        let dist = r.get_distance_by_gates(RacerSlot::Human, RacerSlot::ChampOpponent(0));
        assert!((dist - (-200.0)).abs() < 1e-4);

        r.difficulty = RACING_DIFFICULTY_NORMAL;
        r.update_driver_power_c();
        // Behind by 200m (> 150, <= 300) on NORMAL: base 1.0 * 1.05 = 1.05.
        let drv = r.champ_opponents[0].driver.as_ref().unwrap();
        assert!((drv.power_coeff - 1.05).abs() < 1e-5);
        assert!((drv.hidden_power_coeff - 1.05).abs() < 1e-5);

        // Now place AI ahead (pos 1 vs human pos 2) by 200m (> 150): NORMAL slows to 0.8.
        r.champ_opponents[0].position = 1;
        r.human_opponent.position = 2;
        r.update_driver_power_c();
        let drv = r.champ_opponents[0].driver.as_ref().unwrap();
        assert!((drv.power_coeff - 0.8).abs() < 1e-5);
    }

    #[test]
    fn fill_driver_curve_and_predictive_collision() {
        let mut r = RacingUiCamera::new();
        let mut car_a = CarActor {
            actor_id: 1,
            actor_type: ACTOR_CAR,
            pos: Vec3::new(0.0, 0.0, 0.0),
            dir: Vec3::new(0.0, 0.0, 1.0),
            velocity: Vec3::new(0.0, 0.0, 10.0),
            speed: 10.0, // reach = 36m
            ai_pos_front: Vec3::new(0.0, 0.0, 2.0),
            ai_pos_rear: Vec3::new(0.0, 0.0, -2.0),
            ..CarActor::default()
        };
        let drv_a = DriverState {
            next_node: 0,
            path: vec![
                DriverPathNode {
                    pos: Vec3::new(0.0, 0.0, 15.0),
                    speed: 10.0,
                },
                DriverPathNode {
                    pos: Vec3::new(0.0, 0.0, 30.0),
                    speed: 10.0,
                },
                DriverPathNode {
                    pos: Vec3::new(0.0, 0.0, 50.0),
                    speed: 10.0,
                },
            ],
            power_coeff: 1.0,
            hidden_power_coeff: 1.0,
        };

        let mut curve = Vec::new();
        r.fill_driver_curve(&car_a, Some(&drv_a), &mut curve, true, 0.95);
        assert!(curve.len() >= 3);
        assert!((curve[0].t - 0.0).abs() < 1e-6);
        assert!((curve.last().unwrap().t - 1.0).abs() < 1e-6);
        // Curve without driver uses car velocity.
        let mut no_drv_curve = Vec::new();
        r.fill_driver_curve(&car_a, None, &mut no_drv_curve, false, 0.95);
        assert_eq!(no_drv_curve.len(), 2);
        assert!((no_drv_curve[1].t - 1.0).abs() < 1e-6);

        // Stationary obstacle car straight ahead at z = 12m -> predicted collision returns id 2.
        let car_b = CarActor {
            actor_id: 2,
            actor_type: ACTOR_CAR,
            pos: Vec3::new(0.0, 0.0, 12.0),
            dir: Vec3::new(0.0, 0.0, 1.0),
            velocity: Vec3::ZERO,
            speed: 0.0,
            ai_pos_front: Vec3::new(0.0, 0.0, 14.0),
            ai_pos_rear: Vec3::new(0.0, 0.0, 10.0),
            ..CarActor::default()
        };
        let hit =
            r.testni_predvidaci_kolize(&mut car_a, Some(&drv_a), std::slice::from_ref(&car_b), &[]);
        assert_eq!(hit, Some(2));

        // Inactive car branch also detects stationary obstacle using 1.1m radius.
        let hit_inactive =
            r.testni_predvidaci_kolize(&mut car_a, Some(&drv_a), &[], std::slice::from_ref(&car_b));
        assert_eq!(hit_inactive, Some(2));

        // If other opponent is already overtaking `car_a` (ojed_car_id == Some(1)), it is skipped.
        let mut opp_b = Opponent::with_car_id(2);
        opp_b.car = Some(car_b.clone());
        opp_b.driver = Some(DriverState::default());
        opp_b.ojed_car_id = Some(1);
        r.champ_opponents.push(opp_b);
        r.champ_opponent_count = 1;
        r.opponents = vec![RacerSlot::ChampOpponent(0)];
        r.opponent_count = 1;
        let skipped =
            r.testni_predvidaci_kolize(&mut car_a, Some(&drv_a), std::slice::from_ref(&car_b), &[]);
        assert_eq!(skipped, None);

        // Front hit collision actor shortcut returns immediately and clears collision_actor_id.
        car_a.collision_actor_id = Some(99);
        car_a.collision_actor_type = ACTOR_CAR;
        car_a.hit_front = true;
        assert_eq!(
            r.testni_predvidaci_kolize(&mut car_a, Some(&drv_a), &[], &[]),
            Some(99)
        );
        assert_eq!(car_a.collision_actor_id, None);
    }

    #[test]
    fn nan_and_degenerate_inputs_are_safely_guarded() {
        let mut r = RacingUiCamera::new();
        // Degenerate zero-length gate edges should not divide by zero or panic.
        let mut c = Circuit::new("Degenerate", "deg");
        c.gates
            .push(RacingGate::new(Vec3::ZERO, Vec3::ZERO, 0, 0, 0, false, 0.0));
        r.circuits.push(c);
        r.current_circuit = Some(0);
        let mut t = 0.0;
        assert!(!r.intern_test_gate(0, Vec3::new(f32::NAN, 0.0, f32::INFINITY), &mut t));

        // Coincident driver path nodes with huge speed must terminate safely.
        let car = CarActor {
            speed: f32::INFINITY,
            ..CarActor::default()
        };
        let drv = DriverState {
            next_node: 0,
            path: vec![DriverPathNode {
                pos: Vec3::ZERO,
                speed: 10.0,
            }],
            power_coeff: 1.0,
            hidden_power_coeff: 1.0,
        };
        let mut curve = Vec::new();
        r.fill_driver_curve(&car, Some(&drv), &mut curve, true, f32::NAN);
        assert!(curve.len() <= MAX_DRIVER_CURVE_POINTS + 2);
    }

    #[test]
    fn do_gates_completes_race_qualifying_and_recovers_gate_not_found() {
        let mut r = RacingUiCamera::new();
        r.circuits.push(make_rect_circuit());
        r.current_circuit = Some(0);
        let mut champ = Championship::new(1);
        champ.circuits.push(ChampCircuit::new(0, 1));
        r.champs.push(champ);
        r.current_champ = Some(0);
        r.current_champ_circuit = Some(0);
        r.laps = 1;
        r.race_type = RACE_TYPE_CHAMPIONSHIP;
        r.race_mode = RACE_MODE_RACE;
        r.race_time = 42_000;
        r.human_opponent.name = "Tommy".to_string();
        r.human_opponent.car_id = 3;
        r.human_opponent.gate_index = Some(0);
        r.human_opponent.starting = false;
        r.human_opponent.lap_started = true;
        r.human_opponent.lap = 0;
        r.human_opponent.position = 1;
        r.human_opponent.car = Some(CarActor {
            ai_pos_front: octagon_span_point(1),
            ..CarActor::default()
        });
        let host = TestHost::default();
        // Crossing gate 0 -> 1 with starting == false completes lap 1 of 1 -> finishes race and records best race.
        r.do_gates(RacerSlot::Human, &host);
        assert_eq!(r.human_opponent.lap, 1);
        assert!(r.human_opponent.finished);
        assert_eq!(r.human_opponent.id, 1);
        assert_eq!(r.champs[0].circuits[0].best_times.len(), 1);
        assert_eq!(r.champs[0].circuits[0].best_times[0].time, 42_000);

        // GATE_NOT_FOUND recovery: jump directly to gate 3 from gate 1 -> TestAllGates finds gate 3.
        r.human_opponent.car.as_mut().unwrap().ai_pos_front = octagon_span_point(3);
        assert_eq!(r.test_gate(RacerSlot::Human), GATE_NOT_FOUND);
        r.do_gates(RacerSlot::Human, &host);
        assert_eq!(r.human_opponent.gate_index, Some(3));

        // Backward across gate 0 decrements lap and clears lap_started.
        r.human_opponent.gate_index = Some(1);
        r.human_opponent.lap_started = true;
        r.human_opponent.car.as_mut().unwrap().ai_pos_front = octagon_span_point(0);
        r.do_gates(RacerSlot::Human, &host);
        assert_eq!(r.human_opponent.gate_index, Some(0));
        assert_eq!(r.human_opponent.lap, 0);
        assert!(!r.human_opponent.lap_started);
    }

    #[test]
    fn get_distance_by_gates_across_laps_and_all_difficulty_bands() {
        let mut r = RacingUiCamera::new();
        r.circuits.push(make_rect_circuit());
        r.current_circuit = Some(0);
        r.human_opponent.gate_index = Some(2);
        r.human_opponent.lap = 1;
        r.human_opponent.position = 1;

        let mut ai = Opponent::with_car_id(2);
        ai.gate_index = Some(6);
        ai.lap = 0;
        ai.position = 2;
        ai.power_coeff = 1.0;
        ai.driver = Some(DriverState::default());
        r.champ_opponents.push(ai);
        r.champ_opponent_count = 1;
        r.opponents = vec![RacerSlot::Human, RacerSlot::ChampOpponent(0)];
        r.opponent_count = 2;

        // racer.lap (1) > other.lap (0): -(gates[6..8] + gates[0..2]) = -(200 + 200) = -400m
        let d_ahead = r.get_distance_by_gates(RacerSlot::Human, RacerSlot::ChampOpponent(0));
        assert!((d_ahead - (-400.0)).abs() < 1e-4);

        // AI behind by 400m (> 300) across difficulties.
        let behind_300 = [
            (RACING_DIFFICULTY_VERY_EASY, 0.6 * 0.9),
            (RACING_DIFFICULTY_EASY, 0.8 * 1.0),
            (RACING_DIFFICULTY_NORMAL, 1.0 * 1.1),
            (RACING_DIFFICULTY_HARD, 1.2 * 1.05),
            (RACING_DIFFICULTY_EXTREME, 1.3 * 1.1),
        ];
        for (diff, want) in behind_300 {
            r.difficulty = diff;
            r.update_driver_power_c();
            let p = r.champ_opponents[0].driver.as_ref().unwrap().power_coeff;
            assert!((p - want).abs() < 1e-5, "diff={diff} got={p} want={want}");
        }

        // racer.lap (0) < other.lap (1): +gates[2..8] - gates[0..6] = 600 - 600 = 0
        r.human_opponent.lap = 0;
        r.champ_opponents[0].lap = 1;
        r.champ_opponents[0].gate_index = Some(1);
        let d_behind = r.get_distance_by_gates(RacerSlot::Human, RacerSlot::ChampOpponent(0));
        assert!((d_behind - 500.0).abs() < 1e-4); // 600 - 100 = 500
    }

    #[test]
    fn tick_qualifying_death_power_timer_and_rcam_cycle() {
        let mut r = RacingUiCamera::new();
        r.circuits.push(make_rect_circuit());
        r.current_circuit = Some(0);
        r.race_mode = RACE_MODE_QUALIFYING;
        r.race_state = RACE_STATE_RUN;
        r.tick_timer.set(500);
        r.power_timer.set(500);
        r.rcam_timer.set(500);
        r.human_opponent.name = "Tommy".to_string();
        r.human_opponent.gate_index = Some(0);
        r.human_opponent.human = Some(HumanActor {
            actor_id: 1,
            dead: true,
            controls_locked: false,
        });
        r.human_opponent.car = Some(CarActor {
            actor_id: 10,
            ai_pos_front: octagon_span_point(0),
            ..CarActor::default()
        });
        let mut ai = Opponent::with_car_id(2);
        ai.car = Some(CarActor {
            actor_id: 11,
            ..CarActor::default()
        });
        ai.driver = Some(DriverState::default());
        r.champ_opponents.push(ai);
        r.champ_opponent_count = 1;
        r.opponents = vec![RacerSlot::Human, RacerSlot::ChampOpponent(0)];
        r.opponent_count = 2;

        let mut host = TestHost {
            now_ms: 5000,
            ..TestHost::default()
        };
        r.tick(600, &mut host);
        assert!(r.human_opponent.dead);
        assert!(r.human_opponent.finished);
        // SetDeath sorted the dead human (car 10) to opponents[1]; rcam cycles to index 1 -> dead car timer (1000ms).
        assert_eq!(r.rcam_index, 1);
        assert!(r.camera.camera_racing_mode_active);
        assert_eq!(r.camera.camera_car_id, Some(10));
        assert_eq!(r.rcam_timer.period, 1000);
    }
}
