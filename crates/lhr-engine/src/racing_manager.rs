//! Ported `C_racing` race manager core (`Game.exe`) from `mafia-re`.
//!
//! Covers the 33 `C_racing` management, opponent, segment, profile, and best-time
//! functions from `game/ui/racing.h`, `game/ui/racing.cpp`, and
//! `game/ui/C_racing_optimal_path.cpp` (`mafia-re` commit `c894500`).
#![forbid(unsafe_code)]

use std::cmp::Ordering;
use std::collections::BTreeMap;

/// Maximum number of AI opponents in a race (`MAX_OPPONENTS`).
pub const MAX_OPPONENTS: usize = 20;
/// Maximum number of racers in a championship (AI opponents + human, `CHAMP_RACERS`).
pub const CHAMP_RACERS: usize = MAX_OPPONENTS + 1;
/// Number of car-class optimal-path segment buckets (`RACING_SEGMENT_IDS`).
pub const RACING_SEGMENT_IDS: usize = 0x2c;
/// Maximum number of sample points stored in one `C_racing_osegment`.
pub const SEGMENT_POINTS_MAX: usize = 10;
/// Path index stride between consecutive overlapping optimal-path segments.
pub const SEGMENT_POINT_STRIDE: usize = 9;
/// Current binary version written by `C_racing::SaveSegments`.
pub const SEGMENT_FILE_VERSION: u32 = 1;
/// Default segment point width / target speed initialized by `C_racing::CreateSegments`.
pub const SEGMENT_DEFAULT_WIDTH: f32 = 1000.0;
/// Sentinel segment time meaning "no recorded time yet" (`(uint)-1`).
pub const INVALID_SEGMENT_TIME: u32 = u32::MAX;
/// Sentinel car ID meaning "no car selected" (`(uint)-1`).
pub const INVALID_CAR_ID: u32 = u32::MAX;
/// Sentinel opponent name index requesting random unique selection (`(uint)-1`).
pub const RANDOM_NAME_INDEX: u32 = u32::MAX;
/// Sentinel opponent count requesting `current_circuit.racer_count` (`(uint)-1`).
pub const CIRCUIT_DEFAULT_OPPONENT_COUNT: u32 = u32::MAX;

/// Binary record size of `S_circuit_def` in `tables\circuits.def`.
pub const CIRCUIT_DEF_RECORD_BYTES: usize = 0x88;
/// Binary record size of `S_champ_def` in `tables\championship.def`.
pub const CHAMP_DEF_RECORD_BYTES: usize = 0xb8;
/// Maximum circuits inline in one `S_champ_def` record.
pub const CHAMP_DEF_MAX_CIRCUITS: usize = 10;
/// Maximum opponents inline in one `S_champ_def` record.
pub const CHAMP_DEF_MAX_OPPONENTS: usize = 10;
/// Number of preset opponent identities in `C_racing::FillOpponentNameModel`.
pub const OPPONENT_NAMES_COUNT: usize = 14;
/// Number of podium places (`PODIUM_PLACES`).
pub const PODIUM_PLACES: usize = 3;

/// Default driver model index (`DEFAULT_DRIVER_MODEL`, `tables\playerindex.def`).
pub const DEFAULT_DRIVER_MODEL: u32 = 0x3a;
/// Car ID forced for slot 0 in mission 6's race (`MISSION_RACE_CAR`).
pub const MISSION_RACE_CAR: u32 = 0x2b;
/// Carcyclopedia mask enabling class-based opponent car expansion.
pub const CARCYCLOPEDIA_CLASS_MASK: u32 = 0x0200_0000;
/// Animation ID requested by `C_racing::PlaceCars` (`ANIM_AUTO_RIDIC_STATIV`).
pub const ANIM_AUTO_RIDIC_STATIV: u32 = 0xf6;
/// Camera mode selected by `C_racing::SetRCamIndex` (`CAMERA_C_RACING`).
pub const CAMERA_C_RACING: u32 = 20;
/// Marginal zero threshold matching `ls3df.h` `MRG_ZERO` (`1e-8f`).
pub const MRG_ZERO: f32 = 1e-8;
/// Racing mission number (`RACING_MISSION_NUMBER`).
pub const RACING_MISSION_NUMBER: u32 = 0x75b3;

/// Circuit/championship lock state: passed (`ER_LOCK_PASSED`).
pub const ER_LOCK_PASSED: i32 = 0;
/// Circuit/championship lock state: open (`ER_LOCK_OPEN`).
pub const ER_LOCK_OPEN: i32 = 1;
/// Circuit/championship lock state: locked (`ER_LOCK_LOCKED`).
pub const ER_LOCK_LOCKED: i32 = 2;

/// Racing difficulty levels (`RACING_DIFFICULTY_*`).
pub const RACING_DIFFICULTY_VERY_EASY: i32 = 0;
pub const RACING_DIFFICULTY_EASY: i32 = 1;
pub const RACING_DIFFICULTY_NORMAL: i32 = 2;
pub const RACING_DIFFICULTY_HARD: i32 = 3;
pub const RACING_DIFFICULTY_EXTREME: i32 = 4;

/// Race types (`RACE_TYPE_*`).
pub const RACE_TYPE_CHAMPIONSHIP: i32 = 1;
pub const RACE_TYPE_SINGLE: i32 = 2;
pub const RACE_TYPE_REPLAY: i32 = 3;

/// Race modes (`RACE_MODE_*`).
pub const RACE_MODE_PRACTICE: i32 = 1;
pub const RACE_MODE_QUALIFYING: i32 = 2;
pub const RACE_MODE_RACE: i32 = 3;

/// Race states (`RACE_STATE_*`).
pub const RACE_STATE_START: i32 = 0;
pub const RACE_STATE_RUN: i32 = 1;

/// Relative data paths used by `C_racing` (matching `Game.exe` literals).
pub const CIRCUITS_DEF_PATH: &str = "tables\\circuits.def";
pub const CHAMPIONSHIP_DEF_PATH: &str = "tables\\championship.def";
pub const BEST_TIMES_CIRCUITS_PATH: &str = "savegame\\mrtimes.sav";
pub const BEST_TIMES_CHAMPS_PATH: &str = "savegame\\mrtimesch.sav";

/// Default name stored by `C_best_time::C_best_time`.
pub const DEFAULT_BEST_TIME_DRIVER: &[u8] = b"mafia test driver";
/// Default best time value stored by `C_best_time::C_best_time`.
pub const DEFAULT_BEST_TIME_VALUE: u32 = 100;

/// Anti-OOM bounds for untrusted binary inputs and iterative loops.
pub const MAX_CIRCUITS: usize = 4096;
pub const MAX_CHAMPS: usize = 4096;
pub const MAX_SEGMENTS_PER_CLASS: usize = 8192;
pub const MAX_BEST_TIMES_PER_LIST: usize = 4096;
pub const MAX_GENERATED_CAR_POOL: usize = 4096;
pub const MAX_CAR_COLOR_INDEX: u32 = 255;
pub const MAX_TICK_SEGMENT_STEPS: usize = 4096;
pub const MAX_TICK_SEGMENT_DEPTH: usize = 32;

/// Fixed-size 32-byte C string buffer type alias.
pub type FixedName32 = [u8; 0x20];

/// Preset opponent identity entry used by `C_racing::FillOpponentNameModel`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OpponentPreset {
    pub name: &'static [u8],
    pub model: u32,
    pub speed: f32,
}

/// The 14 opponent presets from `C_racing::FillOpponentNameModel` (`Game.exe` `0x552630`).
///
/// Entry 3 preserves the original PC Windows-1252 `0xe4` (`\344`) byte in `"Peter T\xe4gtgren"`.
pub const OPPONENT_PRESETS: [OpponentPreset; OPPONENT_NAMES_COUNT] = [
    OpponentPreset {
        name: b"Martin Lichtenberg",
        model: 0x3d,
        speed: 1.05,
    },
    OpponentPreset {
        name: b"Mark Greenway",
        model: 0x3b,
        speed: 1.04,
    },
    OpponentPreset {
        name: b"David Vincent",
        model: 0x3c,
        speed: 1.03,
    },
    OpponentPreset {
        name: b"Peter T\xe4gtgren",
        model: 0x3d,
        speed: 1.02,
    },
    OpponentPreset {
        name: b"Bill Steer",
        model: 0x3a,
        speed: 1.01,
    },
    OpponentPreset {
        name: b"Chris Barnes",
        model: 0x39,
        speed: 1.00,
    },
    OpponentPreset {
        name: b"Kirk Windstein",
        model: 0x3b,
        speed: 1.00,
    },
    OpponentPreset {
        name: b"Thomas Warrior",
        model: 0x3c,
        speed: 1.00,
    },
    OpponentPreset {
        name: b"Page Hamilton",
        model: 0x3d,
        speed: 0.99,
    },
    OpponentPreset {
        name: b"Mick Harris",
        model: 0x3a,
        speed: 0.98,
    },
    OpponentPreset {
        name: b"Will Rahmer",
        model: 0x39,
        speed: 0.97,
    },
    OpponentPreset {
        name: b"Ron Royce",
        model: 0x3b,
        speed: 0.96,
    },
    OpponentPreset {
        name: b"Georgio Popino",
        model: 0x3c,
        speed: 1.05,
    },
    OpponentPreset {
        name: b"John Perez",
        model: 0x3d,
        speed: 0.95,
    },
];

/// Returns `true` when `|v| < MRG_ZERO` or `v` is non-finite.
#[inline]
pub fn is_abs_mrg_zero(v: f32) -> bool {
    !v.is_finite() || v.abs() < MRG_ZERO
}

/// 3D vector matching `S_vector`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    #[inline]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    #[inline]
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    #[inline]
    pub fn midpoint(self, other: Self) -> Self {
        Self {
            x: self.x + (other.x - self.x) * 0.5,
            y: self.y + (other.y - self.y) * 0.5,
            z: self.z + (other.z - self.z) * 0.5,
        }
    }
}

/// Timer matching `C_racing_timer` (`racing.h:430-468`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RacingTimer {
    pub time: u32,
    pub period: u32,
}

impl Default for RacingTimer {
    fn default() -> Self {
        Self::new()
    }
}

impl RacingTimer {
    pub const fn new() -> Self {
        Self {
            time: 0,
            period: 200,
        }
    }

    pub fn set(&mut self, new_period: u32) {
        self.time = 0;
        self.period = new_period;
    }

    pub fn tick(&mut self, frame_time: u32) -> bool {
        self.time = self.time.saturating_add(frame_time);
        if self.time > self.period {
            self.time = self.time.saturating_sub(self.period);
            return true;
        }
        false
    }
}

fn copy_c_str_bounded(dest: &mut FixedName32, src: &[u8], max_chars: usize) {
    dest.fill(0);
    let src_end = src.iter().position(|&b| b == 0).unwrap_or(src.len());
    let limit = max_chars.min(dest.len().saturating_sub(1));
    let len = src_end.min(limit);
    dest[..len].copy_from_slice(&src[..len]);
}

fn c_str_bytes(buf: &[u8]) -> &[u8] {
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    &buf[..end]
}

fn c_strncmp_eq(a: &[u8], b: &[u8], n: usize) -> bool {
    let a_slice = c_str_bytes(a);
    let b_slice = c_str_bytes(b);
    let a_prefix = &a_slice[..a_slice.len().min(n)];
    let b_prefix = &b_slice[..b_slice.len().min(n)];
    a_prefix == b_prefix
}

/// Points awarded for a finishing place (`C_opponent::GetRacePoints(uint place)`, `0x5516e0`).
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

/// Safe little-endian byte reader for binary `.def` and `.sav` payloads.
struct ByteReader<'a> {
    data: &'a [u8],
    offset: usize,
}

impl<'a> ByteReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, offset: 0 }
    }

    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.offset)
    }

    fn read_bytes(&mut self, len: usize) -> Option<&'a [u8]> {
        let end = self.offset.checked_add(len)?;
        let slice = self.data.get(self.offset..end)?;
        self.offset = end;
        Some(slice)
    }

    fn read_u32(&mut self) -> Option<u32> {
        let b = self.read_bytes(4)?;
        Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_i32(&mut self) -> Option<i32> {
        let b = self.read_bytes(4)?;
        Some(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_f32(&mut self) -> Option<f32> {
        let b = self.read_bytes(4)?;
        Some(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_fixed32(&mut self) -> Option<FixedName32> {
        let b = self.read_bytes(0x20)?;
        let mut out = [0u8; 0x20];
        out.copy_from_slice(b);
        Some(out)
    }

    fn read_vec3(&mut self) -> Option<Vec3> {
        let x = self.read_f32()?;
        let y = self.read_f32()?;
        let z = self.read_f32()?;
        Some(Vec3::new(x, y, z))
    }
}

fn write_best_times(buf: &mut Vec<u8>, list: &[BestTime]) {
    let count = list.len().min(u32::MAX as usize) as u32;
    buf.extend_from_slice(&count.to_le_bytes());
    for entry in list.iter().take(count as usize) {
        buf.extend_from_slice(&entry.name);
        buf.extend_from_slice(&entry.name_index.to_le_bytes());
        buf.extend_from_slice(&entry.time.to_le_bytes());
    }
}

fn read_best_times(reader: &mut ByteReader<'_>, dest: &mut Vec<BestTime>) -> bool {
    let count = match reader.read_u32() {
        Some(c) => c as usize,
        None => return false,
    };
    if count > MAX_BEST_TIMES_PER_LIST || reader.remaining() < count.saturating_mul(40) {
        return false;
    }
    let mut staged = Vec::new();
    if staged.try_reserve_exact(count).is_err() {
        return false;
    }
    for _ in 0..count {
        let name = match reader.read_fixed32() {
            Some(v) => v,
            None => return false,
        };
        let name_index = match reader.read_u32() {
            Some(v) => v,
            None => return false,
        };
        let time = match reader.read_u32() {
            Some(v) => v,
            None => return false,
        };
        staged.push(BestTime {
            name,
            time,
            name_index,
        });
    }
    *dest = staged;
    true
}

/// Best time record matching `C_best_time` (`0x28` bytes, `racing.h:26-61`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BestTime {
    pub name: FixedName32,
    pub time: u32,
    pub name_index: u32,
}

impl Default for BestTime {
    fn default() -> Self {
        Self::new()
    }
}

impl BestTime {
    pub fn new() -> Self {
        let mut name = [0u8; 0x20];
        copy_c_str_bounded(&mut name, DEFAULT_BEST_TIME_DRIVER, 0x20);
        Self {
            name,
            time: DEFAULT_BEST_TIME_VALUE,
            name_index: 0,
        }
    }

    pub fn with_driver(driver_name: &[u8], driver_time: u32, index: u32) -> Self {
        let mut name = [0u8; 0x20];
        copy_c_str_bounded(&mut name, driver_name, 0x20);
        Self {
            name,
            time: driver_time,
            name_index: index,
        }
    }

    pub fn name_bytes(&self) -> &[u8] {
        c_str_bytes(&self.name)
    }
}

/// Optimal-path circuit segment matching `C_racing_osegment` (`0xa8` bytes).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RacingSegment {
    pub pos: [Vec3; SEGMENT_POINTS_MAX],
    pub width: [f32; SEGMENT_POINTS_MAX],
    pub count: u32,
    pub time: u32,
}

impl Default for RacingSegment {
    fn default() -> Self {
        Self::new()
    }
}

impl RacingSegment {
    pub const fn new() -> Self {
        Self {
            pos: [Vec3::new(0.0, 0.0, 0.0); SEGMENT_POINTS_MAX],
            width: [0.0; SEGMENT_POINTS_MAX],
            count: 0,
            time: INVALID_SEGMENT_TIME,
        }
    }
}

/// Parsed record of `tables\circuits.def` (`S_circuit_def`, `0x88` bytes).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CircuitDef {
    pub name: FixedName32,
    pub mission_name: FixedName32,
    pub racer_count: i32,
    pub unknown_44: u32,
    pub fast_times: [u32; 8],
    pub slow_times: [u32; 8],
}

impl CircuitDef {
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < CIRCUIT_DEF_RECORD_BYTES {
            return None;
        }
        let mut r = ByteReader::new(bytes);
        let name = r.read_fixed32()?;
        let mission_name = r.read_fixed32()?;
        let racer_count = r.read_i32()?;
        let unknown_44 = r.read_u32()?;
        let mut fast_times = [0u32; 8];
        for slot in &mut fast_times {
            *slot = r.read_u32()?;
        }
        let mut slow_times = [0u32; 8];
        for slot in &mut slow_times {
            *slot = r.read_u32()?;
        }
        Some(Self {
            name,
            mission_name,
            racer_count,
            unknown_44,
            fast_times,
            slow_times,
        })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(CIRCUIT_DEF_RECORD_BYTES);
        out.extend_from_slice(&self.name);
        out.extend_from_slice(&self.mission_name);
        out.extend_from_slice(&self.racer_count.to_le_bytes());
        out.extend_from_slice(&self.unknown_44.to_le_bytes());
        for v in self.fast_times {
            out.extend_from_slice(&v.to_le_bytes());
        }
        for v in self.slow_times {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out
    }
}

/// Parsed record of `tables\championship.def` (`S_champ_def`, `0xb8` bytes).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ChampDef {
    pub name_text: u32,
    pub count: u32,
    pub difficulty: u32,
    pub car_classes: u32,
    pub bonus_car: u32,
    pub circuit_count: u32,
    pub circuits: [u32; CHAMP_DEF_MAX_CIRCUITS],
    pub laps: [u32; CHAMP_DEF_MAX_CIRCUITS],
    pub opponent_cars: [u32; CHAMP_DEF_MAX_OPPONENTS],
    pub opponent_names: [u32; CHAMP_DEF_MAX_OPPONENTS],
}

impl ChampDef {
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < CHAMP_DEF_RECORD_BYTES {
            return None;
        }
        let mut r = ByteReader::new(bytes);
        let name_text = r.read_u32()?;
        let count = r.read_u32()?;
        let difficulty = r.read_u32()?;
        let car_classes = r.read_u32()?;
        let bonus_car = r.read_u32()?;
        let circuit_count = r.read_u32()?;
        let mut circuits = [0u32; CHAMP_DEF_MAX_CIRCUITS];
        for slot in &mut circuits {
            *slot = r.read_u32()?;
        }
        let mut laps = [0u32; CHAMP_DEF_MAX_CIRCUITS];
        for slot in &mut laps {
            *slot = r.read_u32()?;
        }
        let mut opponent_cars = [0u32; CHAMP_DEF_MAX_OPPONENTS];
        for slot in &mut opponent_cars {
            *slot = r.read_u32()?;
        }
        let mut opponent_names = [0u32; CHAMP_DEF_MAX_OPPONENTS];
        for slot in &mut opponent_names {
            *slot = r.read_u32()?;
        }
        Some(Self {
            name_text,
            count,
            difficulty,
            car_classes,
            bonus_car,
            circuit_count,
            circuits,
            laps,
            opponent_cars,
            opponent_names,
        })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(CHAMP_DEF_RECORD_BYTES);
        out.extend_from_slice(&self.name_text.to_le_bytes());
        out.extend_from_slice(&self.count.to_le_bytes());
        out.extend_from_slice(&self.difficulty.to_le_bytes());
        out.extend_from_slice(&self.car_classes.to_le_bytes());
        out.extend_from_slice(&self.bonus_car.to_le_bytes());
        out.extend_from_slice(&self.circuit_count.to_le_bytes());
        for v in self.circuits {
            out.extend_from_slice(&v.to_le_bytes());
        }
        for v in self.laps {
            out.extend_from_slice(&v.to_le_bytes());
        }
        for v in self.opponent_cars {
            out.extend_from_slice(&v.to_le_bytes());
        }
        for v in self.opponent_names {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out
    }
}

/// Racing circuit matching `C_circuit` (`racing.h:160-243`).
#[derive(Clone, Debug, PartialEq)]
pub struct Circuit {
    pub name: FixedName32,
    pub mission_name: FixedName32,
    pub first_gate_id: Option<u32>,
    pub lock_state: i32,
    pub best_times: Vec<BestTime>,
    pub racer_count: i32,
    pub fast_times: [u32; 8],
    pub slow_times: [u32; 8],
    pub left_path: Vec<Vec3>,
    pub right_path: Vec<Vec3>,
}

impl Circuit {
    /// Mirrors `C_circuit::C_circuit` (`0x54d350`): copies the first 7 fast/slow times
    /// and sets `lock_state = ER_LOCK_LOCKED`.
    pub fn from_def(def: &CircuitDef) -> Self {
        let mut fast_times = [0u32; 8];
        let mut slow_times = [0u32; 8];
        fast_times[..7].copy_from_slice(&def.fast_times[..7]);
        slow_times[..7].copy_from_slice(&def.slow_times[..7]);
        Self {
            name: def.name,
            mission_name: def.mission_name,
            first_gate_id: None,
            lock_state: ER_LOCK_LOCKED,
            best_times: Vec::new(),
            racer_count: def.racer_count,
            fast_times,
            slow_times,
            left_path: Vec::new(),
            right_path: Vec::new(),
        }
    }

    pub fn name_bytes(&self) -> &[u8] {
        c_str_bytes(&self.name)
    }

    pub fn mission_name_bytes(&self) -> &[u8] {
        c_str_bytes(&self.mission_name)
    }
}

/// Championship circuit slot matching `C_champ_circuit` (`racing.h:257-309`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChampCircuit {
    pub circuit_index: usize,
    pub final_positions_set: bool,
    pub lock_state: i32,
    pub final_positions: [u32; CHAMP_RACERS],
    pub laps: i32,
    pub best_times: Vec<BestTime>,
}

impl ChampCircuit {
    pub fn new(circuit_index: usize) -> Self {
        Self {
            circuit_index,
            final_positions_set: false,
            lock_state: ER_LOCK_LOCKED,
            final_positions: [0; CHAMP_RACERS],
            laps: 3,
            best_times: Vec::new(),
        }
    }

    pub fn set_lock_state(&mut self, state: i32, circuits: &mut [Circuit]) {
        self.lock_state = state;
        if (state == ER_LOCK_OPEN || state == ER_LOCK_PASSED) && self.circuit_index < circuits.len()
        {
            circuits[self.circuit_index].lock_state = state;
        }
    }

    fn load_profile(
        &mut self,
        reader: &mut ByteReader<'_>,
        opponent_count: u32,
        circuits: &mut [Circuit],
    ) -> bool {
        let state = match reader.read_i32() {
            Some(v) => v,
            None => return false,
        };
        self.lock_state = state;
        if state == ER_LOCK_PASSED || state == ER_LOCK_OPEN {
            let slots = match (opponent_count as usize).checked_add(1) {
                Some(n) if n <= CHAMP_RACERS => n,
                _ => return false,
            };
            for slot in self.final_positions.iter_mut().take(slots) {
                match reader.read_u32() {
                    Some(v) => *slot = v,
                    None => return false,
                }
            }
            if let Some(circuit) = circuits.get_mut(self.circuit_index) {
                circuit.lock_state = state;
            }
        }
        true
    }

    fn save_profile(&self, out: &mut Vec<u8>, opponent_count: u32) -> bool {
        out.extend_from_slice(&self.lock_state.to_le_bytes());
        if self.lock_state == ER_LOCK_PASSED || self.lock_state == ER_LOCK_OPEN {
            let slots = match (opponent_count as usize).checked_add(1) {
                Some(n) if n <= CHAMP_RACERS => n,
                _ => return false,
            };
            for &pos in self.final_positions.iter().take(slots) {
                out.extend_from_slice(&pos.to_le_bytes());
            }
        }
        true
    }
}

/// Identifies a racer in `RacingManager` without raw pointers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RacerSlot {
    Human,
    Opponent(usize),
}

/// Championship standings entry matching `S_champ_result`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ChampResult {
    pub racer: Option<RacerSlot>,
    pub points: u32,
}

/// Championship opponent definition matching `S_champ_opponent`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ChampOpponentSpec {
    pub car_id: u32,
    pub name_index: u32,
}

/// Championship definition and progression matching `C_championship` (`racing.h:327-407`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Championship {
    pub results: [ChampResult; CHAMP_RACERS],
    pub name_id: u32,
    pub circuits: Vec<ChampCircuit>,
    pub opponents: Vec<ChampOpponentSpec>,
    pub lock_state: i32,
    pub difficulty: i32,
    pub opponent_count: u32,
    pub car_classes: u32,
    pub bonus_car: u32,
}

impl Championship {
    pub fn new(name_id: u32) -> Self {
        Self {
            results: [ChampResult::default(); CHAMP_RACERS],
            name_id,
            circuits: Vec::new(),
            opponents: Vec::new(),
            lock_state: ER_LOCK_LOCKED,
            difficulty: RACING_DIFFICULTY_EASY,
            opponent_count: 0,
            car_classes: 0,
            bonus_car: 0,
        }
    }

    fn load_profile(&mut self, reader: &mut ByteReader<'_>, circuits: &mut [Circuit]) -> bool {
        let state = match reader.read_i32() {
            Some(v) => v,
            None => return false,
        };
        self.lock_state = state;
        for champ_circuit in &mut self.circuits {
            if !champ_circuit.load_profile(reader, self.opponent_count, circuits) {
                return false;
            }
        }
        true
    }

    fn save_profile(&self, out: &mut Vec<u8>) -> bool {
        out.extend_from_slice(&self.lock_state.to_le_bytes());
        for champ_circuit in &self.circuits {
            if !champ_circuit.save_profile(out, self.opponent_count) {
                return false;
            }
        }
        true
    }
}

/// Racer state managed by `C_racing` (subset of `C_opponent` accessed by `C_racing`).
#[derive(Clone, Debug, PartialEq)]
pub struct OpponentProfile {
    pub name: FixedName32,
    pub driver_model: u32,
    pub car_id: u32,
    pub car_handle: Option<u32>,
    pub qtime: i32,
    pub lap_start_time: u32,
    pub finished: bool,
    pub starting: bool,
    pub lap_started: bool,
    pub power_coeff: f32,
    pub gate: Option<u32>,
    pub is_player: bool,
    pub position: u32,
    pub id: i32,
    pub lap: u32,
    pub best_lap_record: Option<usize>,
    pub best_race_record: Option<usize>,
    pub race_time: i32,
    pub dead: bool,
    pub start_lane_length: i32,
    pub track_pos: f32,
}

impl OpponentProfile {
    /// Mirrors `C_opponent::C_opponent()` (`0x54e930`) for `human_opponent`.
    pub fn new_human(profile_name: &[u8]) -> Self {
        let mut name = [0u8; 0x20];
        copy_c_str_bounded(&mut name, profile_name, 0x20);
        Self {
            name,
            driver_model: DEFAULT_DRIVER_MODEL,
            car_id: INVALID_CAR_ID,
            car_handle: None,
            qtime: 0,
            lap_start_time: 0,
            finished: false,
            starting: true,
            lap_started: false,
            power_coeff: 1.0,
            gate: None,
            is_player: false,
            position: 0,
            id: 0,
            lap: 0,
            best_lap_record: None,
            best_race_record: None,
            race_time: 0,
            dead: false,
            start_lane_length: 1000,
            track_pos: 1.0 / 3.0,
        }
    }

    /// Mirrors `C_opponent::C_opponent(uint car_id)` (`0x54ea00`) for AI opponents.
    pub fn new_ai(car_id: u32) -> Self {
        let mut name = [0u8; 0x20];
        copy_c_str_bounded(&mut name, b"***", 0x20);
        Self {
            name,
            driver_model: DEFAULT_DRIVER_MODEL,
            car_id,
            car_handle: None,
            qtime: 0,
            lap_start_time: 0,
            finished: false,
            starting: true,
            lap_started: false,
            power_coeff: 1.0,
            gate: None,
            is_player: false,
            position: 0,
            id: 0,
            lap: 0,
            best_lap_record: None,
            best_race_record: None,
            race_time: 0,
            dead: false,
            start_lane_length: 0,
            track_pos: 0.0,
        }
    }

    pub fn name_bytes(&self) -> &[u8] {
        c_str_bytes(&self.name)
    }
}

/// File storage abstraction replacing `dtaOpen`/`dtaOpenWrite`/`dtaRead`/`dtaWrite`.
pub trait RacingStorage {
    fn read_file(&mut self, path: &str) -> Option<Vec<u8>>;
    fn write_file(&mut self, path: &str, data: &[u8]) -> bool;
}

/// Simple in-memory `RacingStorage` implementation for deterministic operation and tests.
#[derive(Clone, Debug, Default)]
pub struct MemoryRacingStorage {
    pub files: BTreeMap<String, Vec<u8>>,
    pub fail_writes: bool,
}

impl MemoryRacingStorage {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, path: impl Into<String>, data: Vec<u8>) {
        self.files.insert(path.into(), data);
    }

    pub fn get(&self, path: &str) -> Option<&[u8]> {
        self.files.get(path).map(Vec::as_slice)
    }
}

impl RacingStorage for MemoryRacingStorage {
    fn read_file(&mut self, path: &str) -> Option<Vec<u8>> {
        self.files.get(path).cloned()
    }

    fn write_file(&mut self, path: &str, data: &[u8]) -> bool {
        if self.fail_writes {
            return false;
        }
        self.files.insert(path.to_owned(), data.to_vec());
        true
    }
}

/// Car database query interface replacing `mafiaCarDatabase` calls in `C_racing`.
pub trait RacingCarDatabase {
    fn load_details(&mut self) {}
    fn unload_details(&mut self) {}
    fn segment_id_for_car(&self, car_id: u32) -> u32;
    fn carcyclopedia_mask(&self, car_id: u32) -> Option<u32>;
    fn car_class(&self, car_id: u32) -> u32;
    fn cars_by_class(&self, car_class: u32) -> Vec<u32>;
    fn car_max_color(&self, car_index: u32) -> u32;
    fn id_by_params(&self, car_index: u32, level: u32, color: u32) -> u32;
}

/// Ground projection callback replacing `gifCollision.TestLineV` in `C_racing::NextSegment`.
pub trait SegmentGroundProbe {
    fn snap_to_ground(&mut self, from: Vec3, dir: Vec3) -> Option<Vec3>;
}

/// No-op ground probe that leaves segment points unchanged.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoopGroundProbe;

impl SegmentGroundProbe for NoopGroundProbe {
    fn snap_to_ground(&mut self, _from: Vec3, _dir: Vec3) -> Option<Vec3> {
        None
    }
}

/// Camera sink replacing `act_mission->GetGame()->GetCamera()` in `C_racing::SetRCamIndex`.
pub trait RacingCameraSink {
    fn set_car(&mut self, car_handle: Option<u32>);
    fn set_mode(&mut self, mode: u32, immediate: bool);
}

/// Animation & car placement sink replacing `GetAnimIndex`/`anim_cache`/`GameInit` in `PlaceCars`.
pub trait RacingPlacementSink {
    fn lookup_anim_index(&self, anim_id: u32) -> Option<u32>;
    fn create_anim_set(&mut self, anim_index: u32) -> Option<u32>;
    fn release_anim_set(&mut self, anim_set: u32);
    fn init_opponent(
        &mut self,
        slot: RacerSlot,
        opponent: &mut OpponentProfile,
        anim_set: Option<u32>,
        grid_index: u32,
    );
}

/// RNG interface replacing `rnd(n)` in `C_racing::FillOpponentNameModel`.
pub trait RacingRng {
    fn next_below(&mut self, upper: u32) -> u32;
}

/// Deterministic MSVC-style LCG RNG (`rnd(n)`).
#[derive(Clone, Copy, Debug)]
pub struct DeterministicRng {
    state: u32,
}

impl DeterministicRng {
    pub const fn new(seed: u32) -> Self {
        Self { state: seed }
    }
}

impl RacingRng for DeterministicRng {
    fn next_below(&mut self, upper: u32) -> u32 {
        if upper == 0 {
            return 0;
        }
        self.state = self.state.wrapping_mul(214_013).wrapping_add(2_531_011);
        ((self.state >> 16) & 0x7fff) % upper
    }
}

/// Safe Rust port of `C_racing` (`Game.exe`, `0x688` bytes).
#[derive(Clone, Debug)]
pub struct RacingManager {
    pub results_visible: bool,
    pub mission_race: bool,
    pub damage_asked: bool,
    pub repeat_race: bool,
    pub circuits: Vec<Circuit>,
    pub champs: Vec<Championship>,
    pub race_type: i32,
    pub race_mode: i32,
    pub current_circuit: Option<usize>,
    pub current_champ_circuit: Option<usize>,
    pub current_champ: Option<usize>,
    pub difficulty: i32,
    pub human_opponent: OpponentProfile,
    pub champ_opponents: [Option<OpponentProfile>; MAX_OPPONENTS],
    pub opponents: [Option<RacerSlot>; MAX_OPPONENTS],
    pub unknown_288: i32,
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
    pub segment_index: u32,
    pub point_index: u32,
    pub prev_car_pos: Vec3,
    pub power_timer: RacingTimer,
}

impl Drop for RacingManager {
    fn drop(&mut self) {
        self.shutdown();
    }
}

impl RacingManager {
    /// Port of `C_racing::C_racing` (`Game.exe` `0x551830`, RVA `0x151830`).
    pub fn new(profile_name: &[u8], profile_number: u32, storage: &mut dyn RacingStorage) -> Self {
        let mut mgr = Self {
            results_visible: false,
            mission_race: false,
            damage_asked: false,
            repeat_race: false,
            circuits: Vec::new(),
            champs: Vec::new(),
            race_type: 0,
            race_mode: 0,
            current_circuit: None,
            current_champ_circuit: None,
            current_champ: None,
            difficulty: RACING_DIFFICULTY_NORMAL,
            human_opponent: OpponentProfile::new_human(profile_name),
            champ_opponents: std::array::from_fn(|_| None),
            opponents: [None; MAX_OPPONENTS],
            unknown_288: 0,
            laps: 3,
            saved_laps: 3,
            champ_opponent_count: 0,
            opponent_count: 0,
            num_opponents: 0,
            race_time: 0,
            pause_time: 0,
            start_time: 0,
            tick_timer: RacingTimer::new(),
            race_state: RACE_STATE_START,
            start_step: 0,
            wrong_way_time: 0,
            bonus_car: 0,
            mirror: true,
            replay: false,
            keep_best_segments: false,
            damage: true,
            rcam_index: 0,
            rcam_timer: RacingTimer::new(),
            osegments: vec![Vec::new(); RACING_SEGMENT_IDS],
            current_segment: RacingSegment::new(),
            segment_index: 0,
            point_index: 0,
            prev_car_pos: Vec3::default(),
            power_timer: RacingTimer::new(),
        };

        mgr.load_circuits(storage);
        mgr.load_champs(storage);
        if !mgr.load_best_times(storage) {
            mgr.save_best_times(storage);
        }
        if !mgr.champs.is_empty() {
            mgr.champs[0].lock_state = ER_LOCK_OPEN;
            if !mgr.champs[0].circuits.is_empty() {
                mgr.champs[0].circuits[0].set_lock_state(ER_LOCK_OPEN, &mut mgr.circuits);
            }
        }
        if !mgr.load_champs_profile(profile_number, storage) {
            mgr.save_champs_profile(profile_number, storage);
        }
        mgr.race_time = 0;
        mgr.pause_time = 0;
        mgr.mirror = false;
        mgr.repeat_race = false;
        mgr.replay = false;
        if !mgr.champs.is_empty() && !mgr.champs[0].circuits.is_empty() && !mgr.circuits.is_empty()
        {
            let first_circuit_index = mgr.champs[0].circuits[0].circuit_index;
            if first_circuit_index < mgr.circuits.len() {
                mgr.current_circuit = Some(first_circuit_index);
            }
        }
        mgr.mission_race = false;
        mgr.damage_asked = false;
        mgr.human_opponent.driver_model = DEFAULT_DRIVER_MODEL;
        mgr.keep_best_segments = false;
        mgr
    }

    /// Port of `C_racing::~C_racing` (`Game.exe` `0x551a70`, RVA `0x151a70`).
    pub fn shutdown(&mut self) {
        self.circuits.clear();
        self.champs.clear();
        self.clear_opponents();
        self.current_circuit = None;
        self.current_champ = None;
        self.current_champ_circuit = None;
    }

    /// Port of `C_racing::GetOpponents` (`Game.exe` `0x47a380`, RVA `0x7a380`).
    pub fn get_opponents(&self) -> &[Option<RacerSlot>] {
        &self.opponents
    }

    /// Port of `C_racing::GetRacerCount` (`Game.exe` `0x47a390`, RVA `0x7a390`).
    pub fn get_racer_count(&self) -> i32 {
        self.opponent_count as i32
    }

    /// Resolves a `RacerSlot` to an immutable `OpponentProfile`.
    pub fn racer(&self, slot: RacerSlot) -> Option<&OpponentProfile> {
        match slot {
            RacerSlot::Human => Some(&self.human_opponent),
            RacerSlot::Opponent(idx) => self.champ_opponents.get(idx)?.as_ref(),
        }
    }

    /// Resolves a `RacerSlot` to a mutable `OpponentProfile`.
    pub fn racer_mut(&mut self, slot: RacerSlot) -> Option<&mut OpponentProfile> {
        match slot {
            RacerSlot::Human => Some(&mut self.human_opponent),
            RacerSlot::Opponent(idx) => self.champ_opponents.get_mut(idx)?.as_mut(),
        }
    }

    fn current_circuit_id(&self) -> i32 {
        match self.current_circuit {
            Some(idx) if idx < self.circuits.len() => idx as i32,
            _ => -1,
        }
    }

    fn segment_file_path(&self) -> String {
        let id = self.current_circuit_id();
        if self.mirror {
            format!("system\\ddsegmentm{id}.sav")
        } else {
            format!("system\\ddsegment{id}.sav")
        }
    }

    /// Port of `C_racing::TickSegments` (`Game.exe` `0x481950`, RVA `0x81950`).
    pub fn tick_segments(
        &mut self,
        time: u32,
        pos: Vec3,
        move_vec: Vec3,
        speed: f32,
        car_db: &dyn RacingCarDatabase,
        ground: &mut dyn SegmentGroundProbe,
    ) -> bool {
        let mut budget = MAX_TICK_SEGMENT_STEPS;
        self.tick_segments_bounded(time, pos, move_vec, speed, car_db, ground, 0, &mut budget)
    }

    #[allow(clippy::too_many_arguments)]
    fn tick_segments_bounded(
        &mut self,
        time: u32,
        pos: Vec3,
        move_vec: Vec3,
        speed: f32,
        car_db: &dyn RacingCarDatabase,
        ground: &mut dyn SegmentGroundProbe,
        depth: usize,
        remaining_steps: &mut usize,
    ) -> bool {
        self.current_segment.time = self.current_segment.time.saturating_add(time);
        if depth >= MAX_TICK_SEGMENT_DEPTH
            || !pos.is_finite()
            || !move_vec.is_finite()
            || !speed.is_finite()
        {
            return true;
        }
        loop {
            if *remaining_steps == 0 {
                return true;
            }
            *remaining_steps -= 1;

            let circuit = match self.get_current_circuit() {
                Some(c) => c,
                None => return true,
            };
            let path_len = circuit.left_path.len().min(circuit.right_path.len());
            if path_len == 0 {
                return true;
            }
            let raw_index = (self.segment_index as usize)
                .checked_mul(SEGMENT_POINT_STRIDE)
                .and_then(|base| base.checked_add(self.point_index as usize));
            let index = match raw_index {
                Some(idx) if idx < path_len => idx,
                _ => 0,
            };

            let na = circuit.left_path[index];
            let nb = circuit.right_path[index];
            if !na.is_finite() || !nb.is_finite() {
                return true;
            }
            let ax = na.x;
            let az = na.z;
            let dx = nb.x - na.x;
            let dz = nb.z - na.z;

            let cross = move_vec.x * dz - move_vec.z * dx;
            if is_abs_mrg_zero(cross) {
                return true;
            }
            let t = ((pos.z - az) * dx - (pos.x - ax) * dz) / cross;
            if t.is_finite() && t > 0.0 && t < 1.0 {
                let ex = pos.x + move_vec.x * t;
                let ez = pos.z + move_vec.z * t;
                let g = if dx != 0.0 && dx.is_finite() {
                    (ex - ax) / dx
                } else if dz != 0.0 && dz.is_finite() {
                    (ez - az) / dz
                } else {
                    return true;
                };
                if g.is_finite() && g > -0.2 && g < 1.2 {
                    let pt_idx = self.point_index as usize;
                    if pt_idx >= SEGMENT_POINTS_MAX {
                        return true;
                    }
                    self.current_segment.pos[pt_idx].x = ex;
                    self.current_segment.pos[pt_idx].z = ez;
                    self.current_segment.width[pt_idx] = speed;
                    self.point_index = self.point_index.saturating_add(1);
                    if self.point_index == self.current_segment.count {
                        let seg_id = self.segment_index;
                        self.next_segment(seg_id, car_db, ground);
                        self.tick_segments_bounded(
                            0,
                            pos,
                            move_vec,
                            speed,
                            car_db,
                            ground,
                            depth + 1,
                            remaining_steps,
                        );
                    }
                    continue;
                }
            }
            return true;
        }
    }

    /// Port of `C_racing::CreateSegments` (`Game.exe` `0x481b80`, RVA `0x81b80`).
    pub fn create_segments(&mut self) {
        let (left_path, right_path) = match self.get_current_circuit() {
            Some(c) if !c.left_path.is_empty() && !c.right_path.is_empty() => {
                (c.left_path.clone(), c.right_path.clone())
            }
            _ => return,
        };
        let path_len = left_path.len().min(right_path.len());
        if self.osegments.len() < RACING_SEGMENT_IDS {
            self.osegments.resize_with(RACING_SEGMENT_IDS, Vec::new);
        }

        for k in 0..RACING_SEGMENT_IDS {
            let mut seg = RacingSegment::new();
            let mut n = 0usize;
            let mut i = 0usize;
            while i < path_len {
                let mid = left_path[i].midpoint(right_path[i]);
                seg.pos[n] = mid;
                seg.width[n] = SEGMENT_DEFAULT_WIDTH;
                n += 1;
                seg.count = n as u32;
                if n == SEGMENT_POINTS_MAX {
                    if self.osegments[k].len() < MAX_SEGMENTS_PER_CLASS {
                        self.osegments[k].push(seg);
                    }
                    seg = RacingSegment::new();
                    n = 0;
                    // Original does `i--` before loop `i++`: repeat index `i` as point 0 of next segment.
                } else {
                    i += 1;
                }
            }
            let close_mid = left_path[0].midpoint(right_path[0]);
            seg.pos[n] = close_mid;
            seg.width[n] = SEGMENT_DEFAULT_WIDTH;
            n += 1;
            seg.count = n as u32;
            if seg.count > 0 && self.osegments[k].len() < MAX_SEGMENTS_PER_CLASS {
                self.osegments[k].push(seg);
            }
        }
    }

    /// Port of `C_racing::SaveSegments` (`Game.exe` `0x481e70`, RVA `0x81e70`).
    pub fn save_segments(&self, storage: &mut dyn RacingStorage) -> bool {
        if self.get_current_circuit().is_none() {
            return false;
        }
        let path = self.segment_file_path();
        let mut buf = Vec::new();
        buf.extend_from_slice(&SEGMENT_FILE_VERSION.to_le_bytes());
        for k in 0..RACING_SEGMENT_IDS {
            let list = self.osegments.get(k).map(Vec::as_slice).unwrap_or(&[]);
            let count = list.len().min(u32::MAX as usize) as u32;
            buf.extend_from_slice(&count.to_le_bytes());
            for seg in list.iter().take(count as usize) {
                let pt_count = (seg.count as usize).min(SEGMENT_POINTS_MAX);
                buf.extend_from_slice(&(pt_count as u32).to_le_bytes());
                buf.extend_from_slice(&seg.time.to_le_bytes());
                for p in seg.pos.iter().take(pt_count) {
                    buf.extend_from_slice(&p.x.to_le_bytes());
                    buf.extend_from_slice(&p.y.to_le_bytes());
                    buf.extend_from_slice(&p.z.to_le_bytes());
                }
                for &w in seg.width.iter().take(pt_count) {
                    buf.extend_from_slice(&w.to_le_bytes());
                }
            }
        }
        storage.write_file(&path, &buf)
    }

    /// Port of `C_racing::LoadSegments` (`Game.exe` `0x482030`, RVA `0x82030`).
    pub fn load_segments(&mut self, unused: bool, storage: &mut dyn RacingStorage) -> bool {
        let _ = unused;
        let expected_path_len = match self.get_current_circuit() {
            Some(c) => c.left_path.len(),
            None => return false,
        };
        let path = self.segment_file_path();
        let bytes = match storage.read_file(&path) {
            Some(b) => b,
            None => return false,
        };
        let mut reader = ByteReader::new(&bytes);
        if reader.read_u32().is_none() {
            return false;
        }
        let mut staged: Vec<Vec<RacingSegment>> =
            (0..RACING_SEGMENT_IDS).map(|_| Vec::new()).collect();
        let mut total: i64 = 0;
        for bucket in &mut staged {
            let count = match reader.read_u32() {
                Some(c) => c as usize,
                None => return false,
            };
            if count > MAX_SEGMENTS_PER_CLASS || reader.remaining() < count.saturating_mul(8) {
                return false;
            }
            if bucket.try_reserve_exact(count).is_err() {
                return false;
            }
            for _ in 0..count {
                let seg_count = match reader.read_u32() {
                    Some(c) if (c as usize) <= SEGMENT_POINTS_MAX => c,
                    _ => return false,
                };
                let seg_time = match reader.read_u32() {
                    Some(t) => t,
                    None => return false,
                };
                let mut seg = RacingSegment::new();
                seg.count = seg_count;
                seg.time = seg_time;
                for i in 0..(seg_count as usize) {
                    seg.pos[i] = match reader.read_vec3() {
                        Some(p) => p,
                        None => return false,
                    };
                }
                for i in 0..(seg_count as usize) {
                    seg.width[i] = match reader.read_f32() {
                        Some(w) => w,
                        None => return false,
                    };
                }
                total = total.saturating_add(i64::from(seg_count));
                bucket.push(seg);
            }
            total = total.saturating_sub(count as i64);
        }

        self.osegments = staged;

        if total < 0 {
            return false;
        }
        let avg = (total as f32) / (RACING_SEGMENT_IDS as f32);
        avg == (expected_path_len as f32)
    }

    /// Port of `C_racing::ClearSegments` (`Game.exe` `0x482250`, RVA `0x82250`).
    pub fn clear_segments(&mut self) {
        for bucket in &mut self.osegments {
            bucket.clear();
        }
    }

    /// Port of `C_racing::GetSegmentIdFromCarId` (`Game.exe` `0x4822b0`, RVA `0x822b0`).
    pub fn get_segment_id_from_car_id(&self, car_db: &dyn RacingCarDatabase) -> u32 {
        car_db.segment_id_for_car(self.human_opponent.car_id)
    }

    /// Port of `C_racing::NextSegment` (`Game.exe` `0x4822c0`, RVA `0x822c0`).
    pub fn next_segment(
        &mut self,
        id: u32,
        car_db: &dyn RacingCarDatabase,
        ground: &mut dyn SegmentGroundProbe,
    ) {
        let seg_class = self.get_segment_id_from_car_id(car_db) as usize;
        if seg_class >= self.osegments.len() || self.osegments[seg_class].is_empty() {
            return;
        }
        let id_usize = id as usize;
        if id_usize < self.osegments[seg_class].len()
            && self.current_segment.time < self.osegments[seg_class][id_usize].time
            && self.keep_best_segments
        {
            self.osegments[seg_class][id_usize] = self.current_segment;
            let seg = &mut self.osegments[seg_class][id_usize];
            let pt_count = (seg.count as usize).min(SEGMENT_POINTS_MAX);
            for p in seg.pos.iter_mut().take(pt_count) {
                let from = Vec3::new(p.x, p.y + 1.0, p.z);
                let dir = Vec3::new(0.0, -10.5, 0.0);
                if let Some(hit_pos) = ground.snap_to_ground(from, dir) {
                    *p = hit_pos;
                }
            }
        }
        self.segment_index = self.segment_index.saturating_add(1);
        self.point_index = 0;
        if (self.segment_index as usize) >= self.osegments[seg_class].len() {
            self.segment_index = 0;
        }
        self.current_segment = self.osegments[seg_class][self.segment_index as usize];
        self.current_segment.time = 0;
    }

    /// Port of `C_racing::GetSegmentTotalTime` (`Game.exe` `0x482460`, RVA `0x82460`).
    pub fn get_segment_total_time(&self, segment: u32) -> u32 {
        let idx = segment as usize;
        if idx >= RACING_SEGMENT_IDS || idx >= self.osegments.len() {
            return INVALID_SEGMENT_TIME;
        }
        let mut total: u32 = 0;
        for seg in &self.osegments[idx] {
            if seg.time != INVALID_SEGMENT_TIME {
                total = total.saturating_add(seg.time);
            }
        }
        total
    }

    /// Port of `C_racing::FillChampResults` (`Game.exe` `0x54e7f0`, RVA `0x14e7f0`).
    pub fn fill_champ_results(&mut self) {
        let champ_idx = match self.current_champ {
            Some(idx) if idx < self.champs.len() => idx,
            _ => return,
        };
        let opp_count = (self.champ_opponent_count as usize).min(MAX_OPPONENTS);
        let stop_circuit = self.current_champ_circuit;
        let champ = &mut self.champs[champ_idx];

        for i in 0..opp_count {
            let mut points: u32 = 0;
            for (j, champ_circuit) in champ.circuits.iter().enumerate() {
                points =
                    points.saturating_add(race_points_for_place(champ_circuit.final_positions[i]));
                if Some(j) == stop_circuit {
                    break;
                }
            }
            champ.results[i] = ChampResult {
                racer: Some(RacerSlot::Opponent(i)),
                points,
            };
        }

        let mut human_points: u32 = 0;
        for (k, champ_circuit) in champ.circuits.iter().enumerate() {
            human_points = human_points.saturating_add(race_points_for_place(
                champ_circuit.final_positions[opp_count],
            ));
            if Some(k) == stop_circuit {
                break;
            }
        }
        champ.results[opp_count] = ChampResult {
            racer: Some(RacerSlot::Human),
            points: human_points,
        };

        let active_racers = opp_count + 1;
        champ.results[..active_racers].sort_by_key(|r| std::cmp::Reverse(r.points));
    }

    /// Port of `C_racing::SetRCamIndex` (`Game.exe` `0x5515e0`, RVA `0x1515e0`).
    pub fn set_rcam_index(&mut self, index: u32, camera: &mut dyn RacingCameraSink) {
        if index >= self.opponent_count {
            self.rcam_index = 0;
        } else {
            self.rcam_index = index;
        }
        let slot = match self
            .opponents
            .get(self.rcam_index as usize)
            .copied()
            .flatten()
        {
            Some(s) => s,
            None => return,
        };
        let (is_dead, car_handle) = match self.racer(slot) {
            Some(opp) => (opp.dead, opp.car_handle),
            None => return,
        };
        if is_dead {
            self.rcam_timer.set(1000);
        } else {
            self.rcam_timer.set(10_000);
        }
        camera.set_car(car_handle);
        camera.set_mode(CAMERA_C_RACING, true);
    }

    /// Port of `C_racing::LoadCircuits` (`Game.exe` `0x551bb0`, RVA `0x151bb0`).
    pub fn load_circuits(&mut self, storage: &mut dyn RacingStorage) -> bool {
        let bytes = match storage.read_file(CIRCUITS_DEF_PATH) {
            Some(b) => b,
            None => return false,
        };
        if bytes.len() % CIRCUIT_DEF_RECORD_BYTES != 0 {
            return false;
        }
        let count = bytes.len() / CIRCUIT_DEF_RECORD_BYTES;
        if count > MAX_CIRCUITS {
            return false;
        }
        if self.circuits.try_reserve(count).is_err() {
            return false;
        }
        for i in 0..count {
            let start = i * CIRCUIT_DEF_RECORD_BYTES;
            let chunk = &bytes[start..start + CIRCUIT_DEF_RECORD_BYTES];
            let def = match CircuitDef::from_bytes(chunk) {
                Some(d) => d,
                None => return false,
            };
            self.circuits.push(Circuit::from_def(&def));
        }
        true
    }

    /// Port of `C_racing::LoadChamps` (`Game.exe` `0x551e30`, RVA `0x151e30`).
    pub fn load_champs(&mut self, storage: &mut dyn RacingStorage) -> bool {
        let bytes = match storage.read_file(CHAMPIONSHIP_DEF_PATH) {
            Some(b) => b,
            None => return false,
        };
        if bytes.len() % CHAMP_DEF_RECORD_BYTES != 0 {
            return false;
        }
        let count = bytes.len() / CHAMP_DEF_RECORD_BYTES;
        if count > MAX_CHAMPS {
            return false;
        }
        if self.champs.try_reserve(count).is_err() {
            return false;
        }
        for idx in 0..count {
            let start = idx * CHAMP_DEF_RECORD_BYTES;
            let chunk = &bytes[start..start + CHAMP_DEF_RECORD_BYTES];
            let def = match ChampDef::from_bytes(chunk) {
                Some(d) => d,
                None => return false,
            };
            let mut champ = Championship::new(def.name_text);
            let opp_count = (def.count as usize).min(CHAMP_DEF_MAX_OPPONENTS);
            champ.opponent_count = opp_count as u32;
            for i in 0..opp_count {
                champ.opponents.push(ChampOpponentSpec {
                    car_id: def.opponent_cars[i],
                    name_index: def.opponent_names[i],
                });
            }
            champ.car_classes = def.car_classes;
            champ.bonus_car = def.bonus_car;
            champ.difficulty = def.difficulty as i32;

            let circ_count = (def.circuit_count as usize).min(CHAMP_DEF_MAX_CIRCUITS);
            for j in 0..circ_count {
                let circuit_id = def.circuits[j];
                if self.get_circuit(circuit_id).is_some() {
                    let mut champ_circuit = ChampCircuit::new(circuit_id as usize);
                    champ_circuit.laps = def.laps[j] as i32;
                    champ.circuits.push(champ_circuit);
                }
            }
            self.champs.push(champ);
        }
        true
    }

    /// Port of `C_racing::GetCircuit` (`Game.exe` `0x552160`, RVA `0x152160`).
    pub fn get_circuit(&self, index: u32) -> Option<&Circuit> {
        self.circuits.get(index as usize)
    }

    /// Port of `C_racing::GetCurrentCircuit` (`Game.exe` `0x552190`, RVA `0x152190`).
    pub fn get_current_circuit(&self) -> Option<&Circuit> {
        self.current_circuit.and_then(|idx| self.circuits.get(idx))
    }

    /// Port of `C_racing::SetCurrentChamp` (`Game.exe` `0x5521a0`, RVA `0x1521a0`).
    pub fn set_current_champ(&mut self, champ_index: usize, rng: &mut dyn RacingRng) {
        if champ_index >= self.champs.len() {
            return;
        }
        self.current_champ = Some(champ_index);
        self.difficulty = self.champs[champ_index].difficulty;
        self.clear_opponents();
        let specs: Vec<ChampOpponentSpec> = {
            let champ = &self.champs[champ_index];
            let count = (champ.opponent_count as usize)
                .min(champ.opponents.len())
                .min(MAX_OPPONENTS);
            champ.opponents[..count].to_vec()
        };
        for spec in specs {
            self.add_opponent(spec.car_id, spec.name_index, rng);
        }
        self.human_opponent.car_id = INVALID_CAR_ID;
    }

    /// Port of `C_racing::SetCurrentChampCircuit` (`Game.exe` `0x552200`, RVA `0x152200`).
    pub fn set_current_champ_circuit(&mut self, champ_circuit_index: usize) {
        let champ_idx = match self.current_champ {
            Some(idx) if idx < self.champs.len() => idx,
            _ => return,
        };
        if champ_circuit_index >= self.champs[champ_idx].circuits.len() {
            return;
        }
        let (laps, circuit_idx) = {
            let cc = &self.champs[champ_idx].circuits[champ_circuit_index];
            (cc.laps, cc.circuit_index)
        };
        self.current_champ_circuit = Some(champ_circuit_index);
        self.laps = laps;
        self.current_circuit = if circuit_idx < self.circuits.len() {
            Some(circuit_idx)
        } else {
            None
        };
        let count = (self.champ_opponent_count as usize).min(MAX_OPPONENTS);
        for slot in self.champ_opponents.iter_mut().take(count) {
            if let Some(opp) = slot.as_mut() {
                opp.id = 0;
            }
        }
        self.human_opponent.id = 0;
        self.human_opponent.qtime = -1;
        self.fill_champ_results();
        self.champs[champ_idx].circuits[champ_circuit_index].final_positions_set = false;
    }

    /// Port of `C_racing::AddOpponents` (`Game.exe` `0x552260`, RVA `0x152260`).
    pub fn add_opponents(&mut self, car_ids: &[u32], count: u32, rng: &mut dyn RacingRng) {
        self.champ_opponent_count = 0;
        let limit = (count as usize).min(car_ids.len());
        for &car_id in &car_ids[..limit] {
            if car_id != 0 {
                let n = self.champ_opponent_count as usize;
                if n >= MAX_OPPONENTS {
                    break;
                }
                let mut opponent = OpponentProfile::new_ai(car_id);
                self.fill_opponent_name_model(&mut opponent, RANDOM_NAME_INDEX, rng);
                self.champ_opponents[n] = Some(opponent);
                self.champ_opponent_count += 1;
            }
        }
    }

    /// Port of `C_racing::AddOpponent` (`Game.exe` `0x5522f0`, RVA `0x1522f0`).
    pub fn add_opponent(&mut self, car_id: u32, name_index: u32, rng: &mut dyn RacingRng) {
        let n = self.champ_opponent_count as usize;
        if n >= MAX_OPPONENTS {
            return;
        }
        let mut opponent = OpponentProfile::new_ai(car_id);
        self.fill_opponent_name_model(&mut opponent, name_index, rng);
        self.champ_opponents[n] = Some(opponent);
        self.champ_opponent_count += 1;
    }

    /// Port of `C_racing::GenerateOpponents` (`Game.exe` `0x552360`, RVA `0x152360`).
    pub fn generate_opponents(
        &mut self,
        count: u32,
        car_db: &mut dyn RacingCarDatabase,
        rng: &mut dyn RacingRng,
    ) {
        car_db.load_details();
        let resolved_count = if count == CIRCUIT_DEFAULT_OPPONENT_COUNT {
            match self.get_current_circuit() {
                Some(c) => c.racer_count.max(0) as u32,
                None => {
                    car_db.unload_details();
                    return;
                }
            }
        } else {
            count
        };
        let target_count = (resolved_count as usize).min(MAX_OPPONENTS);
        let human_car = self.human_opponent.car_id;

        if human_car != INVALID_CAR_ID && human_car != 0 {
            let mut cars: Vec<u32> = Vec::new();
            self.champ_opponent_count = 0;

            if car_db.carcyclopedia_mask(human_car) != Some(CARCYCLOPEDIA_CLASS_MASK) {
                cars.push(human_car);
            } else {
                let mut car_class = car_db.car_class(human_car);
                for bit in 0..32u32 {
                    if (car_class & (1u32 << bit)) != 0 {
                        car_class = 1u32 << bit;
                        break;
                    }
                }
                let list = car_db.cars_by_class(car_class);
                let mut color: u32 = 0;
                loop {
                    let mut found = false;
                    for &car_idx in &list {
                        let max_color = car_db.car_max_color(car_idx).min(MAX_CAR_COLOR_INDEX);
                        if color <= max_color {
                            found = true;
                            let id = car_db.id_by_params(car_idx, 0, color);
                            cars.push(id);
                            if cars.len() >= MAX_GENERATED_CAR_POOL {
                                break;
                            }
                        }
                    }
                    if !found || cars.len() >= MAX_GENERATED_CAR_POOL || color == u32::MAX {
                        break;
                    }
                    color += 1;
                }
            }

            if !cars.is_empty() {
                for i in 0..target_count {
                    self.champ_opponents[i] = None;
                    let mut car = cars[i % cars.len()];
                    if self.mission_race && i == 0 {
                        car = MISSION_RACE_CAR;
                    } else if car == 0 {
                        continue;
                    }
                    let mut opponent = OpponentProfile::new_ai(car);
                    let name_idx = if self.mission_race && i == 0 {
                        0
                    } else {
                        RANDOM_NAME_INDEX
                    };
                    self.fill_opponent_name_model(&mut opponent, name_idx, rng);
                    self.champ_opponents[i] = Some(opponent);
                    self.champ_opponent_count += 1;
                }
            }
        }
        car_db.unload_details();
    }

    /// Port of `C_racing::ClearOpponents` (`Game.exe` `0x5525d0`, RVA `0x1525d0`).
    pub fn clear_opponents(&mut self) {
        self.champ_opponents.fill(None);
        self.opponents.fill(None);
        self.champ_opponent_count = 0;
        self.opponent_count = 0;
        self.num_opponents = 0;
    }

    /// Port of `C_racing::GetOpponentCount` (`Game.exe` `0x552620`, RVA `0x152620`).
    pub fn get_opponent_count(&self) -> u32 {
        self.champ_opponent_count
    }

    /// Port of `C_racing::FillOpponentNameModel` (`Game.exe` `0x552630`, RVA `0x152630`).
    pub fn fill_opponent_name_model(
        &self,
        opponent: &mut OpponentProfile,
        index: u32,
        rng: &mut dyn RacingRng,
    ) -> u32 {
        let mut selected =
            (rng.next_below(OPPONENT_NAMES_COUNT as u32) as usize) % OPPONENT_NAMES_COUNT;
        if index == RANDOM_NAME_INDEX {
            let active = (self.champ_opponent_count as usize).min(MAX_OPPONENTS);
            for _ in 0..OPPONENT_NAMES_COUNT {
                let mut collision = false;
                for slot in self.champ_opponents.iter().take(active) {
                    if let Some(existing) = slot.as_ref() {
                        if c_strncmp_eq(&existing.name, OPPONENT_PRESETS[selected].name, 14) {
                            selected = (selected + 1) % OPPONENT_NAMES_COUNT;
                            collision = true;
                            break;
                        }
                    }
                }
                if !collision {
                    break;
                }
            }
        } else {
            selected = (index as usize) % OPPONENT_NAMES_COUNT;
        }

        let preset = OPPONENT_PRESETS[selected];
        copy_c_str_bounded(&mut opponent.name, preset.name, 30);
        opponent.driver_model = preset.model;
        opponent.power_coeff = preset.speed;
        selected as u32
    }

    /// Port of `C_racing::PlaceCars` (`Game.exe` `0x552830`, RVA `0x152830`).
    pub fn place_cars(&mut self, sink: &mut dyn RacingPlacementSink) {
        let mut anim_set: Option<u32> = None;
        for _ in 0..2 {
            if let Some(anim_idx) = sink.lookup_anim_index(ANIM_AUTO_RIDIC_STATIV) {
                if let Some(prev) = anim_set.take() {
                    sink.release_anim_set(prev);
                }
                anim_set = sink.create_anim_set(anim_idx);
            }
        }
        let count = (self.opponent_count as usize).min(MAX_OPPONENTS);
        for i in 0..count {
            if let Some(slot) = self.opponents[i] {
                if let Some(opp) = self.racer_mut(slot) {
                    sink.init_opponent(slot, opp, anim_set, i as u32);
                }
            }
        }
        if let Some(handle) = anim_set {
            sink.release_anim_set(handle);
        }
    }

    /// Port of `C_racing::InitRacers` (`Game.exe` `0x5528e0`, RVA `0x1528e0`).
    pub fn init_racers(&mut self) {
        self.opponent_count = 1;
        self.num_opponents = 1;
        self.opponents = [None; MAX_OPPONENTS];
        self.opponents[0] = Some(RacerSlot::Human);
        self.human_opponent.is_player = true;
        self.human_opponent.finished = false;
        self.human_opponent.dead = false;

        if self.race_mode == RACE_MODE_RACE || self.race_mode == RACE_MODE_QUALIFYING {
            self.num_opponents = self.champ_opponent_count.saturating_add(1);
        }

        if self.race_mode == RACE_MODE_RACE {
            let ai_count = (self.champ_opponent_count as usize).min(MAX_OPPONENTS - 1);
            self.opponent_count = (ai_count + 1) as u32;
            for i in 0..ai_count {
                self.opponents[i + 1] = Some(RacerSlot::Opponent(i));
                if let Some(opp) = self.champ_opponents[i].as_mut() {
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
            let total = self.opponent_count as usize;
            let human_dead = self.human_opponent.dead;
            let human_qtime = self.human_opponent.qtime;
            let ai_snapshot: [(bool, i32); MAX_OPPONENTS] = std::array::from_fn(|i| {
                self.champ_opponents[i]
                    .as_ref()
                    .map(|o| (o.dead, o.qtime))
                    .unwrap_or((true, -1))
            });
            self.opponents[..total].sort_by(|a, b| {
                let ka = slot_qtime_key(*a, human_dead, human_qtime, &ai_snapshot);
                let kb = slot_qtime_key(*b, human_dead, human_qtime, &ai_snapshot);
                compare_qtime_keys(ka, kb)
            });
        } else {
            self.human_opponent.qtime = -1;
        }

        let first_gate = self.get_current_circuit().and_then(|c| c.first_gate_id);
        let count = (self.opponent_count as usize).min(MAX_OPPONENTS);
        for i in 0..count {
            if let Some(slot) = self.opponents[i] {
                if let Some(opp) = self.racer_mut(slot) {
                    opp.lap = 0;
                    opp.position = (i + 1) as u32;
                    opp.gate = first_gate;
                    opp.best_lap_record = None;
                    opp.best_race_record = None;
                    opp.finished = false;
                    opp.starting = true;
                    opp.lap_start_time = 0;
                    opp.race_time = 0;
                    opp.id = 0;
                }
            }
        }
        self.wrong_way_time = 0;
    }

    /// Port of `C_racing::LoadChampsProfile` (`Game.exe` `0x552b80`, RVA `0x152b80`).
    pub fn load_champs_profile(
        &mut self,
        profile_number: u32,
        storage: &mut dyn RacingStorage,
    ) -> bool {
        let path = format!("savegame\\mr{profile_number:03}.sav");
        let bytes = match storage.read_file(&path) {
            Some(b) => b,
            None => return false,
        };
        let mut reader = ByteReader::new(&bytes);
        for champ in &mut self.champs {
            if !champ.load_profile(&mut reader, &mut self.circuits) {
                return false;
            }
        }
        true
    }

    /// Port of `C_racing::SaveChampsProfile` (`Game.exe` `0x552c10`, RVA `0x152c10`).
    pub fn save_champs_profile(
        &self,
        profile_number: u32,
        storage: &mut dyn RacingStorage,
    ) -> bool {
        let path = format!("savegame\\mr{profile_number:03}.sav");
        let mut buf = Vec::new();
        for champ in &self.champs {
            if !champ.save_profile(&mut buf) {
                return false;
            }
        }
        storage.write_file(&path, &buf)
    }

    /// Port of `C_racing::LoadBestTimes` (`Game.exe` `0x552ca0`, RVA `0x152ca0`).
    pub fn load_best_times(&mut self, storage: &mut dyn RacingStorage) -> bool {
        let circuit_bytes = match storage.read_file(BEST_TIMES_CIRCUITS_PATH) {
            Some(b) => b,
            None => return false,
        };
        let mut reader = ByteReader::new(&circuit_bytes);
        for circuit in &mut self.circuits {
            if !read_best_times(&mut reader, &mut circuit.best_times) {
                return false;
            }
        }

        let champ_bytes = match storage.read_file(BEST_TIMES_CHAMPS_PATH) {
            Some(b) => b,
            None => return false,
        };
        let mut champ_reader = ByteReader::new(&champ_bytes);
        for champ in &mut self.champs {
            for champ_circuit in &mut champ.circuits {
                if !read_best_times(&mut champ_reader, &mut champ_circuit.best_times) {
                    return false;
                }
            }
        }
        true
    }

    /// Port of `C_racing::SaveBestTimes` (`Game.exe` `0x552d50`, RVA `0x152d50`).
    pub fn save_best_times(&self, storage: &mut dyn RacingStorage) -> bool {
        let mut circuit_buf = Vec::new();
        for circuit in &self.circuits {
            write_best_times(&mut circuit_buf, &circuit.best_times);
        }
        if !storage.write_file(BEST_TIMES_CIRCUITS_PATH, &circuit_buf) {
            return false;
        }

        let mut champ_buf = Vec::new();
        for champ in &self.champs {
            for champ_circuit in &champ.circuits {
                write_best_times(&mut champ_buf, &champ_circuit.best_times);
            }
        }
        storage.write_file(BEST_TIMES_CHAMPS_PATH, &champ_buf)
    }

    /// Port of `C_racing::CanRunRace` (`Game.exe` `0x552e00`, RVA `0x152e00`).
    pub fn can_run_race(&self) -> bool {
        if self.race_type == RACE_TYPE_SINGLE {
            if self.human_opponent.car_id == INVALID_CAR_ID || self.current_circuit.is_none() {
                return false;
            }
            return self.champ_opponent_count != 0;
        }
        if self.race_type == RACE_TYPE_CHAMPIONSHIP {
            if self.human_opponent.car_id == INVALID_CAR_ID || self.current_champ_circuit.is_none()
            {
                return false;
            }
            return self.current_champ.is_some();
        }
        false
    }
}

fn slot_qtime_key(
    slot: Option<RacerSlot>,
    human_dead: bool,
    human_qtime: i32,
    ai_snapshot: &[(bool, i32); MAX_OPPONENTS],
) -> (bool, i32) {
    match slot {
        Some(RacerSlot::Human) => (human_dead, human_qtime),
        Some(RacerSlot::Opponent(idx)) if idx < MAX_OPPONENTS => ai_snapshot[idx],
        _ => (true, -1),
    }
}

/// Exact overflow-safe ordering matching `compareQtime` (`Game.exe` `0x552a20`).
fn compare_qtime_keys(x: (bool, i32), y: (bool, i32)) -> Ordering {
    match (x.0, y.0) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) => match (x.1 == -1, y.1 == -1) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            (false, false) => x.1.cmp(&y.1),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockCarDb {
        segment_ids: BTreeMap<u32, u32>,
        masks: BTreeMap<u32, u32>,
        classes: BTreeMap<u32, u32>,
        by_class: BTreeMap<u32, Vec<u32>>,
        max_colors: BTreeMap<u32, u32>,
        load_calls: usize,
        unload_calls: usize,
    }

    impl MockCarDb {
        fn new() -> Self {
            Self {
                segment_ids: BTreeMap::new(),
                masks: BTreeMap::new(),
                classes: BTreeMap::new(),
                by_class: BTreeMap::new(),
                max_colors: BTreeMap::new(),
                load_calls: 0,
                unload_calls: 0,
            }
        }
    }

    impl RacingCarDatabase for MockCarDb {
        fn load_details(&mut self) {
            self.load_calls += 1;
        }
        fn unload_details(&mut self) {
            self.unload_calls += 1;
        }
        fn segment_id_for_car(&self, car_id: u32) -> u32 {
            self.segment_ids.get(&car_id).copied().unwrap_or(0)
        }
        fn carcyclopedia_mask(&self, car_id: u32) -> Option<u32> {
            self.masks.get(&car_id).copied()
        }
        fn car_class(&self, car_id: u32) -> u32 {
            self.classes.get(&car_id).copied().unwrap_or(0)
        }
        fn cars_by_class(&self, car_class: u32) -> Vec<u32> {
            self.by_class.get(&car_class).cloned().unwrap_or_default()
        }
        fn car_max_color(&self, car_index: u32) -> u32 {
            self.max_colors.get(&car_index).copied().unwrap_or(0)
        }
        fn id_by_params(&self, car_index: u32, level: u32, color: u32) -> u32 {
            (color << 24) | ((level & 0xff) << 16) | (car_index & 0xffff)
        }
    }

    #[derive(Default)]
    struct MockCameraSink {
        last_car: Option<Option<u32>>,
        last_mode: Option<(u32, bool)>,
    }

    impl RacingCameraSink for MockCameraSink {
        fn set_car(&mut self, car_handle: Option<u32>) {
            self.last_car = Some(car_handle);
        }
        fn set_mode(&mut self, mode: u32, immediate: bool) {
            self.last_mode = Some((mode, immediate));
        }
    }

    #[derive(Default)]
    struct MockPlacementSink {
        anim_index: Option<u32>,
        next_handle: u32,
        lookups: Vec<u32>,
        created: Vec<u32>,
        released: Vec<u32>,
        inits: Vec<(RacerSlot, Option<u32>, u32)>,
    }

    impl RacingPlacementSink for MockPlacementSink {
        fn lookup_anim_index(&self, _anim_id: u32) -> Option<u32> {
            self.anim_index
        }
        fn create_anim_set(&mut self, anim_index: u32) -> Option<u32> {
            self.lookups.push(anim_index);
            self.next_handle += 1;
            let h = self.next_handle;
            self.created.push(h);
            Some(h)
        }
        fn release_anim_set(&mut self, anim_set: u32) {
            self.released.push(anim_set);
        }
        fn init_opponent(
            &mut self,
            slot: RacerSlot,
            opponent: &mut OpponentProfile,
            anim_set: Option<u32>,
            grid_index: u32,
        ) {
            opponent.car_handle = Some(100 + grid_index);
            self.inits.push((slot, anim_set, grid_index));
        }
    }

    struct FixedGroundProbe {
        snapped_y: f32,
        calls: Vec<(Vec3, Vec3)>,
    }

    impl SegmentGroundProbe for FixedGroundProbe {
        fn snap_to_ground(&mut self, from: Vec3, dir: Vec3) -> Option<Vec3> {
            self.calls.push((from, dir));
            Some(Vec3::new(from.x, self.snapped_y, from.z))
        }
    }

    fn make_circuit_def(name: &[u8], mission: &[u8], racers: i32) -> CircuitDef {
        let mut cname = [0u8; 0x20];
        let mut mname = [0u8; 0x20];
        copy_c_str_bounded(&mut cname, name, 0x20);
        copy_c_str_bounded(&mut mname, mission, 0x20);
        CircuitDef {
            name: cname,
            mission_name: mname,
            racer_count: racers,
            unknown_44: 0,
            fast_times: [10, 20, 30, 40, 50, 60, 70, 80],
            slow_times: [110, 120, 130, 140, 150, 160, 170, 180],
        }
    }

    fn make_champ_def(
        name_text: u32,
        opp_count: u32,
        difficulty: u32,
        circuits: &[u32],
        laps: &[u32],
    ) -> ChampDef {
        let mut def = ChampDef {
            name_text,
            count: opp_count,
            difficulty,
            car_classes: 0x05,
            bonus_car: 0x33,
            circuit_count: circuits.len() as u32,
            circuits: [0; CHAMP_DEF_MAX_CIRCUITS],
            laps: [0; CHAMP_DEF_MAX_CIRCUITS],
            opponent_cars: [0; CHAMP_DEF_MAX_OPPONENTS],
            opponent_names: [0; CHAMP_DEF_MAX_OPPONENTS],
        };
        for (i, &c) in circuits.iter().take(CHAMP_DEF_MAX_CIRCUITS).enumerate() {
            def.circuits[i] = c;
        }
        for (i, &l) in laps.iter().take(CHAMP_DEF_MAX_CIRCUITS).enumerate() {
            def.laps[i] = l;
        }
        for i in 0..(opp_count as usize).min(CHAMP_DEF_MAX_OPPONENTS) {
            def.opponent_cars[i] = 10 + i as u32;
            def.opponent_names[i] = i as u32;
        }
        def
    }

    fn make_seeded_storage() -> MemoryRacingStorage {
        let mut storage = MemoryRacingStorage::new();
        let mut circuits_raw = Vec::new();
        circuits_raw
            .extend_from_slice(&make_circuit_def(b"Central Island", b"trat01", 7).to_bytes());
        circuits_raw.extend_from_slice(&make_circuit_def(b"Countryside", b"trat02", 5).to_bytes());
        storage.insert(CIRCUITS_DEF_PATH, circuits_raw);

        let mut champs_raw = Vec::new();
        champs_raw.extend_from_slice(&make_champ_def(1001, 3, 2, &[0, 1], &[3, 5]).to_bytes());
        champs_raw.extend_from_slice(&make_champ_def(1002, 2, 3, &[1], &[4]).to_bytes());
        storage.insert(CHAMPIONSHIP_DEF_PATH, champs_raw);
        storage
    }

    fn attach_straight_track(mgr: &mut RacingManager, points: usize) {
        let idx = mgr.current_circuit.expect("current circuit set");
        let c = &mut mgr.circuits[idx];
        c.left_path.clear();
        c.right_path.clear();
        for i in 0..points {
            let z = (i as f32) * 10.0;
            c.left_path.push(Vec3::new(-5.0, 2.0, z));
            c.right_path.push(Vec3::new(5.0, 2.0, z));
        }
    }

    #[test]
    fn constructor_loads_defs_unlocks_first_champ_and_writes_initial_saves() {
        let mut storage = make_seeded_storage();
        let mgr = RacingManager::new(b"Tommy", 7, &mut storage);

        assert_eq!(mgr.circuits.len(), 2);
        assert_eq!(mgr.champs.len(), 2);
        assert_eq!(mgr.circuits[0].name_bytes(), b"Central Island");
        assert_eq!(mgr.circuits[0].mission_name_bytes(), b"trat01");
        // First 7 times copied, 8th remains 0 per C_circuit ctor.
        assert_eq!(mgr.circuits[0].fast_times[6], 70);
        assert_eq!(mgr.circuits[0].fast_times[7], 0);
        assert_eq!(mgr.circuits[0].slow_times[6], 170);
        assert_eq!(mgr.circuits[0].slow_times[7], 0);

        assert_eq!(mgr.champs[0].lock_state, ER_LOCK_OPEN);
        assert_eq!(mgr.champs[0].circuits[0].lock_state, ER_LOCK_OPEN);
        assert_eq!(mgr.circuits[0].lock_state, ER_LOCK_OPEN);
        assert_eq!(mgr.champs[1].lock_state, ER_LOCK_LOCKED);
        assert_eq!(mgr.current_circuit, Some(0));
        assert!(mgr.damage);
        assert!(!mgr.mirror);
        assert!(!mgr.keep_best_segments);
        assert_eq!(mgr.human_opponent.name_bytes(), b"Tommy");
        assert_eq!(mgr.human_opponent.driver_model, DEFAULT_DRIVER_MODEL);

        // Constructor persisted initial best times and profile when missing.
        assert!(storage.get(BEST_TIMES_CIRCUITS_PATH).is_some());
        assert!(storage.get(BEST_TIMES_CHAMPS_PATH).is_some());
        assert!(storage.get("savegame\\mr007.sav").is_some());
    }

    #[test]
    fn load_circuits_and_champs_reject_malformed_or_missing_files() {
        let mut storage = MemoryRacingStorage::new();
        let mut mgr = RacingManager::new(b"P", 0, &mut storage);
        assert!(mgr.circuits.is_empty());
        assert!(mgr.champs.is_empty());

        // Non-multiple size rejected.
        storage.insert(CIRCUITS_DEF_PATH, vec![0u8; CIRCUIT_DEF_RECORD_BYTES + 3]);
        assert!(!mgr.load_circuits(&mut storage));
        storage.insert(CHAMPIONSHIP_DEF_PATH, vec![0u8; CHAMP_DEF_RECORD_BYTES - 1]);
        assert!(!mgr.load_champs(&mut storage));

        // Out-of-range circuit_count and count inside champ def are safely clamped.
        let mut bad_champ = make_champ_def(
            2000,
            99,
            1,
            &[0, 99, 99, 99, 99, 99, 99, 99, 99, 99],
            &[3; 10],
        );
        bad_champ.circuit_count = 99;
        storage.insert(
            CIRCUITS_DEF_PATH,
            make_circuit_def(b"TrackA", b"m1", 4).to_bytes(),
        );
        storage.insert(CHAMPIONSHIP_DEF_PATH, bad_champ.to_bytes());
        assert!(mgr.load_circuits(&mut storage));
        assert!(mgr.load_champs(&mut storage));
        assert_eq!(mgr.champs[0].opponent_count, CHAMP_DEF_MAX_OPPONENTS as u32);
        assert_eq!(mgr.champs[0].circuits.len(), 1);
    }

    #[test]
    fn get_circuit_and_get_current_circuit_and_shutdown() {
        let mut storage = make_seeded_storage();
        let mut mgr = RacingManager::new(b"P", 1, &mut storage);

        assert_eq!(mgr.get_circuit(0).unwrap().name_bytes(), b"Central Island");
        assert_eq!(mgr.get_circuit(1).unwrap().name_bytes(), b"Countryside");
        assert!(mgr.get_circuit(2).is_none());
        assert_eq!(
            mgr.get_current_circuit().unwrap().name_bytes(),
            b"Central Island"
        );

        mgr.shutdown();
        assert!(mgr.circuits.is_empty());
        assert!(mgr.champs.is_empty());
        assert!(mgr.get_current_circuit().is_none());
        assert_eq!(mgr.get_opponent_count(), 0);
        assert_eq!(mgr.get_racer_count(), 0);
    }

    #[test]
    fn set_current_champ_and_circuit_and_fill_champ_results() {
        let mut storage = make_seeded_storage();
        let mut mgr = RacingManager::new(b"Tommy", 1, &mut storage);
        let mut rng = DeterministicRng::new(42);

        mgr.set_current_champ(0, &mut rng);
        assert_eq!(mgr.current_champ, Some(0));
        assert_eq!(mgr.difficulty, 2);
        assert_eq!(mgr.get_opponent_count(), 3);
        assert_eq!(mgr.human_opponent.car_id, INVALID_CAR_ID);
        assert_eq!(
            mgr.champ_opponents[0].as_ref().unwrap().name_bytes(),
            b"Martin Lichtenberg"
        );
        assert_eq!(
            mgr.champ_opponents[1].as_ref().unwrap().name_bytes(),
            b"Mark Greenway"
        );

        // Assign finishing places across 2 circuits:
        // Circuit 0: opp0=1st(10), opp1=2nd(8), opp2=4th(5), human=3rd(7)
        // Circuit 1: opp0=3rd(7),  opp1=1st(10), opp2=2nd(8), human=1st(10)
        mgr.champs[0].circuits[0].final_positions[0] = 1;
        mgr.champs[0].circuits[0].final_positions[1] = 2;
        mgr.champs[0].circuits[0].final_positions[2] = 4;
        mgr.champs[0].circuits[0].final_positions[3] = 3;
        mgr.champs[0].circuits[1].final_positions[0] = 3;
        mgr.champs[0].circuits[1].final_positions[1] = 1;
        mgr.champs[0].circuits[1].final_positions[2] = 2;
        mgr.champs[0].circuits[1].final_positions[3] = 1;

        // Selecting circuit 0 sums only circuit 0.
        mgr.set_current_champ_circuit(0);
        assert_eq!(mgr.laps, 3);
        assert_eq!(mgr.human_opponent.qtime, -1);
        assert!(!mgr.champs[0].circuits[0].final_positions_set);
        assert_eq!(mgr.champs[0].results[0].points, 10);
        assert_eq!(mgr.champs[0].results[0].racer, Some(RacerSlot::Opponent(0)));
        assert_eq!(mgr.champs[0].results[1].points, 8);
        assert_eq!(mgr.champs[0].results[2].points, 7);
        assert_eq!(mgr.champs[0].results[2].racer, Some(RacerSlot::Human));
        assert_eq!(mgr.champs[0].results[3].points, 5);

        // Selecting circuit 1 sums circuits 0 + 1.
        mgr.set_current_champ_circuit(1);
        assert_eq!(mgr.laps, 5);
        assert_eq!(mgr.current_circuit, Some(1));
        assert_eq!(mgr.champs[0].results[0].points, 18); // opp1: 8+10
        assert_eq!(mgr.champs[0].results[0].racer, Some(RacerSlot::Opponent(1)));
        assert_eq!(mgr.champs[0].results[1].points, 17); // opp0 or human: 10+7 / 7+10
        assert_eq!(mgr.champs[0].results[2].points, 17);
        assert_eq!(mgr.champs[0].results[3].points, 13); // opp2: 5+8
    }

    #[test]
    fn add_opponents_and_fill_opponent_name_model_deduplicates_and_terminates() {
        let mut storage = MemoryRacingStorage::new();
        let mut mgr = RacingManager::new(b"Player", 1, &mut storage);
        let mut rng = DeterministicRng::new(123);

        // Skips zero car_ids.
        mgr.add_opponents(&[0, 5, 0, 7, 9], 5, &mut rng);
        assert_eq!(mgr.get_opponent_count(), 3);
        let n0 = mgr.champ_opponents[0].as_ref().unwrap().name_bytes();
        let n1 = mgr.champ_opponents[1].as_ref().unwrap().name_bytes();
        let n2 = mgr.champ_opponents[2].as_ref().unwrap().name_bytes();
        assert_ne!(n0, n1);
        assert_ne!(n1, n2);
        assert_ne!(n0, n2);

        // Explicit index 3 preserves exact Latin-1 byte 0xe4.
        let mut extra = OpponentProfile::new_ai(42);
        let idx = mgr.fill_opponent_name_model(&mut extra, 3, &mut rng);
        assert_eq!(idx, 3);
        assert_eq!(extra.name_bytes(), b"Peter T\xe4gtgren");
        assert_eq!(extra.driver_model, 0x3d);
        assert!((extra.power_coeff - 1.02).abs() < 1e-6);

        // Filling beyond all 14 preset names must terminate cleanly (no infinite loop).
        mgr.clear_opponents();
        for i in 0..MAX_OPPONENTS {
            mgr.add_opponent(100 + i as u32, RANDOM_NAME_INDEX, &mut rng);
        }
        assert_eq!(mgr.get_opponent_count(), MAX_OPPONENTS as u32);
        // Adding past MAX_OPPONENTS is safely ignored.
        mgr.add_opponent(999, 0, &mut rng);
        assert_eq!(mgr.get_opponent_count(), MAX_OPPONENTS as u32);
    }

    #[test]
    fn generate_opponents_handles_single_car_class_expansion_and_mission_race() {
        let mut storage = make_seeded_storage();
        let mut mgr = RacingManager::new(b"Tommy", 1, &mut storage);
        let mut rng = DeterministicRng::new(9);
        let mut db = MockCarDb::new();

        // Non-class car: repeats human's car_id.
        mgr.human_opponent.car_id = 17;
        db.masks.insert(17, 0);
        mgr.generate_opponents(CIRCUIT_DEFAULT_OPPONENT_COUNT, &mut db, &mut rng);
        assert_eq!(mgr.get_opponent_count(), 7);
        assert_eq!(mgr.champ_opponents[0].as_ref().unwrap().car_id, 17);
        assert_eq!(db.load_calls, 1);
        assert_eq!(db.unload_calls, 1);

        // Class-based expansion with mission_race override on slot 0.
        mgr.human_opponent.car_id = 50;
        mgr.mission_race = true;
        db.masks.insert(50, CARCYCLOPEDIA_CLASS_MASK);
        db.classes.insert(50, 0b1100); // lowest set bit is 0b0100 (4)
        db.by_class.insert(4, vec![1, 2]);
        db.max_colors.insert(1, 1); // colors 0, 1
        db.max_colors.insert(2, 0); // color 0
        mgr.generate_opponents(4, &mut db, &mut rng);
        assert_eq!(mgr.get_opponent_count(), 4);
        assert_eq!(
            mgr.champ_opponents[0].as_ref().unwrap().car_id,
            MISSION_RACE_CAR
        );
        assert_eq!(
            mgr.champ_opponents[0].as_ref().unwrap().name_bytes(),
            b"Martin Lichtenberg"
        );
        // Pool order: (1,c=0)=1, (2,c=0)=2, (1,c=1)=0x0100_0001
        assert_eq!(mgr.champ_opponents[1].as_ref().unwrap().car_id, 2);
        assert_eq!(
            mgr.champ_opponents[2].as_ref().unwrap().car_id,
            (1u32 << 24) | 1
        );
        assert_eq!(mgr.champ_opponents[3].as_ref().unwrap().car_id, 1);
        assert_eq!(db.load_calls, 2);
        assert_eq!(db.unload_calls, 2);
    }

    #[test]
    fn init_racers_sorts_by_qtime_and_place_cars_and_set_rcam_index() {
        let mut storage = make_seeded_storage();
        let mut mgr = RacingManager::new(b"Tommy", 1, &mut storage);
        mgr.circuits[0].first_gate_id = Some(42);
        let mut rng = DeterministicRng::new(77);
        mgr.add_opponents(&[11, 12, 13], 3, &mut rng);

        // Practice mode: only human active, qtime reset to -1.
        mgr.race_mode = RACE_MODE_PRACTICE;
        mgr.init_racers();
        assert_eq!(mgr.get_racer_count(), 1);
        assert_eq!(mgr.num_opponents, 1);
        assert_eq!(mgr.get_opponents()[0], Some(RacerSlot::Human));
        assert_eq!(mgr.human_opponent.qtime, -1);
        assert_eq!(mgr.human_opponent.gate, Some(42));

        // Race mode with qualifying times (including -1 = unqualified last).
        mgr.race_mode = RACE_MODE_RACE;
        mgr.human_opponent.qtime = 2500;
        mgr.champ_opponents[0].as_mut().unwrap().qtime = -1;
        mgr.champ_opponents[1].as_mut().unwrap().qtime = 1500;
        mgr.champ_opponents[2].as_mut().unwrap().qtime = 3000;
        mgr.init_racers();

        assert_eq!(mgr.get_racer_count(), 4);
        assert_eq!(mgr.num_opponents, 4);
        assert_eq!(mgr.get_opponents()[0], Some(RacerSlot::Opponent(1))); // 1500
        assert_eq!(mgr.get_opponents()[1], Some(RacerSlot::Human)); // 2500
        assert_eq!(mgr.get_opponents()[2], Some(RacerSlot::Opponent(2))); // 3000
        assert_eq!(mgr.get_opponents()[3], Some(RacerSlot::Opponent(0))); // -1
        assert_eq!(mgr.racer(RacerSlot::Opponent(1)).unwrap().position, 1);
        assert_eq!(mgr.racer(RacerSlot::Human).unwrap().position, 2);

        // PlaceCars invokes anim lookup/create and initializes all 4 racers.
        let mut placement = MockPlacementSink {
            anim_index: Some(9),
            ..Default::default()
        };
        mgr.place_cars(&mut placement);
        assert_eq!(placement.inits.len(), 4);
        assert_eq!(placement.created.len(), 2);
        assert_eq!(placement.released.len(), 2);
        assert_eq!(placement.inits[0].2, 0);
        assert_eq!(placement.inits[3].2, 3);

        // SetRCamIndex sets 10s timer for alive racer, 1s for dead, wraps out-of-range to 0.
        let mut cam = MockCameraSink::default();
        mgr.set_rcam_index(1, &mut cam);
        assert_eq!(mgr.rcam_index, 1);
        assert_eq!(mgr.rcam_timer.period, 10_000);
        assert_eq!(cam.last_car, Some(Some(101)));
        assert_eq!(cam.last_mode, Some((CAMERA_C_RACING, true)));

        mgr.racer_mut(RacerSlot::Opponent(1)).unwrap().dead = true;
        mgr.set_rcam_index(99, &mut cam); // wraps to 0 (Opponent(1))
        assert_eq!(mgr.rcam_index, 0);
        assert_eq!(mgr.rcam_timer.period, 1000);
        assert_eq!(cam.last_car, Some(Some(100)));
    }

    #[test]
    fn segments_create_save_load_tick_next_total_and_clear() {
        let mut storage = make_seeded_storage();
        let mut mgr = RacingManager::new(b"Tommy", 1, &mut storage);
        attach_straight_track(&mut mgr, 12);
        let mut db = MockCarDb::new();
        mgr.human_opponent.car_id = 77;
        db.segment_ids.insert(77, 3);
        assert_eq!(mgr.get_segment_id_from_car_id(&db), 3);

        mgr.create_segments();
        // 12 points => seg0: 0..=9 (10 pts), seg1: 9, 10, 11, 0 (4 pts).
        assert_eq!(mgr.osegments[3].len(), 2);
        assert_eq!(mgr.osegments[3][0].count, 10);
        assert_eq!(mgr.osegments[3][1].count, 4);
        assert_eq!(mgr.osegments[3][0].pos[0], Vec3::new(0.0, 2.0, 0.0));
        assert_eq!(mgr.osegments[3][0].width[0], SEGMENT_DEFAULT_WIDTH);
        assert_eq!(mgr.get_segment_total_time(3), 0);
        assert_eq!(
            mgr.get_segment_total_time(RACING_SEGMENT_IDS as u32),
            INVALID_SEGMENT_TIME
        );

        // Save and reload segments.
        assert!(mgr.save_segments(&mut storage));
        assert!(storage.get("system\\ddsegment0.sav").is_some());
        mgr.clear_segments();
        assert!(mgr.osegments[3].is_empty());
        assert!(mgr.load_segments(false, &mut storage));
        assert_eq!(mgr.osegments[3].len(), 2);
        assert_eq!(mgr.osegments[3][0].count, 10);
        assert_eq!(mgr.osegments[3][1].count, 4);

        // Drive across all 10 cross lines of segment 0 with keep_best_segments = true.
        mgr.keep_best_segments = true;
        mgr.segment_index = 0;
        mgr.point_index = 0;
        mgr.current_segment = mgr.osegments[3][0];
        mgr.current_segment.time = 0;
        let mut probe = FixedGroundProbe {
            snapped_y: 0.5,
            calls: Vec::new(),
        };
        for i in 0..10 {
            let z = (i as f32) * 10.0 - 1.0;
            assert!(mgr.tick_segments(
                100,
                Vec3::new(1.0, 2.0, z),
                Vec3::new(0.0, 0.0, 2.0),
                25.0,
                &db,
                &mut probe,
            ));
        }

        // Segment 0 finished in 1000ms (< u32::MAX), saved, snapped to ground y=0.5, advanced to seg 1.
        // Because segment 1's point 0 shares path index 9 with segment 0's last point, the recursive
        // TickSegments(0, ...) immediately records point 0 of segment 1 and advances point_index to 1.
        assert_eq!(mgr.segment_index, 1);
        assert_eq!(mgr.point_index, 1);
        assert_eq!(mgr.osegments[3][0].time, 1000);
        assert_eq!(mgr.osegments[3][0].pos[0].y, 0.5);
        assert!((mgr.osegments[3][0].width[0] - 25.0).abs() < 1e-6);
        assert!((mgr.current_segment.width[0] - 25.0).abs() < 1e-6);
        assert_eq!(probe.calls.len(), 10);
        assert_eq!(mgr.get_segment_total_time(3), 1000);

        // Non-finite input is safely ignored without panicking.
        assert!(mgr.tick_segments(
            10,
            Vec3::new(f32::NAN, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
            10.0,
            &db,
            &mut probe,
        ));
    }

    #[test]
    fn segments_mirror_path_keep_best_flag_and_corrupt_load_guards() {
        let mut storage = make_seeded_storage();
        let mut mgr = RacingManager::new(b"Tommy", 1, &mut storage);
        attach_straight_track(&mut mgr, 12);
        mgr.mirror = true;
        mgr.create_segments();

        // Mirror mode saves/loads system\ddsegmentm0.sav.
        assert!(mgr.save_segments(&mut storage));
        assert!(storage.get("system\\ddsegmentm0.sav").is_some());

        // Mismatched circuit path length fails LoadSegments check.
        mgr.circuits[0].left_path.pop();
        mgr.clear_segments();
        assert!(!mgr.load_segments(false, &mut storage));

        // Corrupt segment point count (> 10) fails safely.
        let mut corrupt = Vec::new();
        corrupt.extend_from_slice(&1u32.to_le_bytes()); // version
        corrupt.extend_from_slice(&1u32.to_le_bytes()); // class 0 count = 1
        corrupt.extend_from_slice(&99u32.to_le_bytes()); // invalid seg.count > 10
        storage.insert("system\\ddsegmentm0.sav", corrupt);
        mgr.clear_segments();
        assert!(!mgr.load_segments(false, &mut storage));

        // NextSegment with keep_best_segments = false does not overwrite stored segment.
        attach_straight_track(&mut mgr, 12);
        mgr.create_segments();
        let mut db = MockCarDb::new();
        mgr.human_opponent.car_id = 1;
        db.segment_ids.insert(1, 0);
        mgr.keep_best_segments = false;
        mgr.osegments[0][0].time = 5000;
        mgr.current_segment = mgr.osegments[0][0];
        mgr.current_segment.time = 100;
        let mut probe = NoopGroundProbe;
        mgr.next_segment(0, &db, &mut probe);
        assert_eq!(mgr.osegments[0][0].time, 5000);
        assert_eq!(mgr.segment_index, 1);

        // Wrapping segment_index at end of segment list resets to 0.
        mgr.next_segment(1, &db, &mut probe);
        assert_eq!(mgr.segment_index, 0);

        // GetSegmentTotalTime sums valid segments and saturates on u32 overflow.
        mgr.osegments[0][0].time = u32::MAX - 10;
        mgr.osegments[0][1].time = 50;
        assert_eq!(mgr.get_segment_total_time(0), u32::MAX);
    }

    #[test]
    fn init_racers_qualifying_mission_race_and_extreme_qtime_overflow() {
        let mut storage = make_seeded_storage();
        let mut mgr = RacingManager::new(b"Tommy", 1, &mut storage);
        let mut rng = DeterministicRng::new(5);
        mgr.add_opponents(&[10, 20, 30], 3, &mut rng);

        // Qualifying mode: only human active, num_opponents = champ_opponent_count + 1.
        mgr.race_mode = RACE_MODE_QUALIFYING;
        mgr.init_racers();
        assert_eq!(mgr.get_racer_count(), 1);
        assert_eq!(mgr.num_opponents, 4);
        assert_eq!(mgr.human_opponent.qtime, -1);

        // Mission race mode assigns qtime 0..n to AI and 5 to human.
        mgr.race_mode = RACE_MODE_RACE;
        mgr.mission_race = true;
        mgr.init_racers();
        assert_eq!(mgr.get_racer_count(), 4);
        assert_eq!(mgr.get_opponents()[0], Some(RacerSlot::Opponent(0)));
        assert_eq!(mgr.get_opponents()[1], Some(RacerSlot::Opponent(1)));
        assert_eq!(mgr.get_opponents()[2], Some(RacerSlot::Opponent(2)));
        assert_eq!(mgr.get_opponents()[3], Some(RacerSlot::Human));

        // Extreme i32::MIN and i32::MAX qtimes sort without subtraction overflow.
        mgr.mission_race = false;
        mgr.human_opponent.qtime = i32::MAX;
        mgr.champ_opponents[0].as_mut().unwrap().qtime = i32::MIN;
        mgr.champ_opponents[1].as_mut().unwrap().qtime = 0;
        mgr.champ_opponents[2].as_mut().unwrap().qtime = -1;
        mgr.init_racers();
        assert_eq!(mgr.get_opponents()[0], Some(RacerSlot::Opponent(0))); // i32::MIN
        assert_eq!(mgr.get_opponents()[1], Some(RacerSlot::Opponent(1))); // 0
        assert_eq!(mgr.get_opponents()[2], Some(RacerSlot::Human)); // i32::MAX
        assert_eq!(mgr.get_opponents()[3], Some(RacerSlot::Opponent(2))); // -1 (unqualified)
    }

    #[test]
    fn save_and_load_failure_paths_and_replay_can_run_race() {
        let mut storage = make_seeded_storage();
        let mut mgr = RacingManager::new(b"Tommy", 2, &mut storage);

        // Storage write failure propagates cleanly.
        storage.fail_writes = true;
        assert!(!mgr.save_best_times(&mut storage));
        assert!(!mgr.save_champs_profile(2, &mut storage));
        assert!(!mgr.save_segments(&mut storage));
        storage.fail_writes = false;

        // Oversized best-time count is rejected by anti-OOM guard.
        storage.insert(
            BEST_TIMES_CIRCUITS_PATH,
            ((MAX_BEST_TIMES_PER_LIST as u32) + 1)
                .to_le_bytes()
                .to_vec(),
        );
        assert!(!mgr.load_best_times(&mut storage));

        // Replay race type cannot run via CanRunRace.
        mgr.race_type = RACE_TYPE_REPLAY;
        assert!(!mgr.can_run_race());
    }

    #[test]
    fn profile_and_best_times_roundtrip_and_can_run_race() {
        let mut storage = make_seeded_storage();
        let mut mgr = RacingManager::new(b"Tommy", 4, &mut storage);

        // Populate profile progression and best times.
        mgr.champs[0].lock_state = ER_LOCK_PASSED;
        mgr.champs[0].circuits[0].lock_state = ER_LOCK_PASSED;
        mgr.champs[0].circuits[0].final_positions[0] = 2;
        mgr.champs[0].circuits[0].final_positions[1] = 1;
        mgr.champs[0].circuits[0].final_positions[2] = 3;
        mgr.champs[0].circuits[0].final_positions[3] = 4;
        mgr.circuits[0]
            .best_times
            .push(BestTime::with_driver(b"Tommy", 65_432, 0));
        mgr.champs[0].circuits[0]
            .best_times
            .push(BestTime::with_driver(b"Mark Greenway", 61_000, 1));

        assert!(mgr.save_champs_profile(4, &mut storage));
        assert!(mgr.save_best_times(&mut storage));

        // Construct a fresh manager against the same storage: restores saved state.
        let mgr2 = RacingManager::new(b"Tommy", 4, &mut storage);
        assert_eq!(mgr2.champs[0].lock_state, ER_LOCK_PASSED);
        assert_eq!(mgr2.champs[0].circuits[0].lock_state, ER_LOCK_PASSED);
        assert_eq!(mgr2.circuits[0].lock_state, ER_LOCK_PASSED);
        assert_eq!(mgr2.champs[0].circuits[0].final_positions[0], 2);
        assert_eq!(mgr2.champs[0].circuits[0].final_positions[3], 4);
        assert_eq!(mgr2.circuits[0].best_times.len(), 1);
        assert_eq!(mgr2.circuits[0].best_times[0].time, 65_432);
        assert_eq!(mgr2.champs[0].circuits[0].best_times.len(), 1);
        assert_eq!(mgr2.champs[0].circuits[0].best_times[0].name_index, 1);

        // CanRunRace checks for Single, Championship, and invalid types.
        let mut mgr3 = mgr2;
        assert!(!mgr3.can_run_race());

        mgr3.race_type = RACE_TYPE_SINGLE;
        assert!(!mgr3.can_run_race()); // car_id == INVALID_CAR_ID
        mgr3.human_opponent.car_id = 12;
        assert!(!mgr3.can_run_race()); // champ_opponent_count == 0
        let mut rng = DeterministicRng::new(1);
        mgr3.add_opponent(15, 0, &mut rng);
        assert!(mgr3.can_run_race());

        mgr3.race_type = RACE_TYPE_CHAMPIONSHIP;
        assert!(!mgr3.can_run_race()); // no champ/champ_circuit
        mgr3.set_current_champ(0, &mut rng);
        mgr3.set_current_champ_circuit(0);
        assert!(!mgr3.can_run_race()); // SetCurrentChamp resets human car_id to -1
        mgr3.human_opponent.car_id = 20;
        assert!(mgr3.can_run_race());
    }
}
