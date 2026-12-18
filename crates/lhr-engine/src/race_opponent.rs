//! Ported `C_opponent` race AI opponent (`Game.exe`) from `mafia-re`.
//!
//! Reference: `mafia-re` `c894500`, `game/ui/racing.h` and `game/ui/racing.cpp`
//! (`C_opponent`, `0x1ac` bytes on PC `Game.exe`, SHA-256
//! `08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`, base `0x400000`).
//!
//! Ported `Game.exe` functions (all 30 entries, VA = `0x400000 + RVA`):
//! - `0x7a370` (`0x47a370`) `C_opponent::GetId` -> [`RaceOpponent::get_id`]
//! - `0x14e930` (`0x54e930`) `C_opponent::C_opponent(void)` -> [`RaceOpponent::new_default`]
//! - `0x14ea00` (`0x54ea00`) `C_opponent::C_opponent(unsigned int)` -> [`RaceOpponent::new_with_car_id`]
//! - `0x14eab0` (`0x54eab0`) `C_opponent::GameDone` -> [`RaceOpponent::game_done`]
//! - `0x14eb40` (`0x54eb40`) `C_opponent::GameInit` -> [`RaceOpponent::game_init`]
//! - `0x14fc00` (`0x54fc00`) `C_opponent::CreateDriver` -> [`RaceOpponent::create_driver`]
//! - `0x14fcd0` (`0x54fcd0`) `C_opponent::Recover` -> [`RaceOpponent::recover`]
//! - `0x150690` (`0x550690`) `C_opponent::DoRecover` -> [`RaceOpponent::do_recover`]
//! - `0x1507c0` (`0x5507c0`) `C_opponent::TickRecover` -> [`RaceOpponent::tick_recover`]
//! - `0x1508f0` (`0x5508f0`) `C_opponent::CreateDriverPath` -> [`RaceOpponent::create_driver_path`]
//! - `0x151670` (`0x551670`) `C_opponent::GetRacePoints(void)` -> [`RaceOpponent::get_race_points`]
//! - `0x1516e0` (`0x5516e0`) `C_opponent::GetRacePoints(unsigned int)` -> [`RaceOpponent::get_race_points_for_place`]
//! - `0x151750` (`0x551750`) `C_opponent::SetDeath` -> [`RaceOpponent::set_death`]
//! - `0x153240` (`0x553240`) `C_opponent::PlayDeath` -> [`RaceOpponent::play_death`]
//! - `0x153310` (`0x553310`) `C_opponent::Tick` -> [`RaceOpponent::tick`]
//! - `0x1534b0` (`0x5534b0`) `C_opponent::TickObjizdecka` -> [`RaceOpponent::tick_objizdecka`]
//! - `0x153b70` (`0x553b70`) `C_opponent::EndOjed` -> [`RaceOpponent::end_ojed`]
//! - `0x153d50` (`0x553d50`) `C_opponent::ObjzTestNodeValidCars` -> [`RaceOpponent::objz_test_node_valid_cars`]
//! - `0x153ec0` (`0x553ec0`) `C_opponent::ObjzTestNodeValid` -> [`RaceOpponent::objz_test_node_valid`]
//! - `0x154050` (`0x554050`) `C_opponent::OjedMeZePredu` -> [`RaceOpponent::ojed_me_ze_predu`]
//! - `0x154360` (`0x554360`) `C_opponent::OjedMeZleva` -> [`RaceOpponent::ojed_me_zleva`]
//! - `0x154680` (`0x554680`) `C_opponent::OjedMeZprava` -> [`RaceOpponent::ojed_me_zprava`]
//! - `0x1549a0` (`0x5549a0`) `C_opponent::OjedMeZeZadu` -> [`RaceOpponent::ojed_me_ze_zadu`]
//! - `0x154cc0` (`0x554cc0`) `C_opponent::Ojed` -> [`RaceOpponent::ojed`]
//! - `0x155c40` (`0x555c40`) `C_opponent::FillObjzNode` -> [`RaceOpponent::fill_objz_node`]
//! - `0x155d00` (`0x555d00`) `C_opponent::GetNextDriverRoute(void)` -> [`RaceOpponent::get_next_driver_route`]
//! - `0x155d50` (`0x555d50`) `C_opponent::GetPrevDriverRoute(void)` -> [`RaceOpponent::get_prev_driver_route`]
//! - `0x155da0` (`0x555da0`) `C_opponent::GetNextDriverRoute(unsigned int)` -> [`RaceOpponent::get_next_driver_route_from`]
//! - `0x155df0` (`0x555df0`) `C_opponent::GetPrevDriverRoute(unsigned int)` -> [`RaceOpponent::get_prev_driver_route_from`]
//! - `0x1564e0` (`0x5564e0`) `C_opponent::Finish` -> [`RaceOpponent::finish`]

#![forbid(unsafe_code)]

use std::cmp::Ordering;
use std::f32::consts::PI;
use std::ops::{Add, Sub};

// ============================================================================
// Native Constants (`racing.h`, `racing.cpp`, `C_driver.h`, `C_actor.h`, `C_car.h`)
// ============================================================================

/// Maximum AI opponents in a race (`racing.h:252`).
pub const MAX_OPPONENTS: usize = 20;
/// Maximum racers in a championship: opponents + player (`racing.h:253`).
pub const CHAMP_RACERS: usize = MAX_OPPONENTS + 1;

/// Default driver model index in `tables\playerindex.def` (`racing.cpp:62`).
pub const DEFAULT_DRIVER_MODEL: u32 = 0x3a;
/// Text DB ID for `"DNF"` flashed by `C_opponent::SetDeath` (`racing.cpp:38`).
pub const RACING_TEXT_DNF: u32 = 0x21b;

/// `C_opponent::recover_step` terminal value (`racing.h:417`).
pub const RECOVER_DONE: u8 = 5;
/// Start light terminal count (`g_indicators.h:83`).
pub const RACE_START_DONE: u8 = 4;

/// `C_racing::race_state` values (`racing.h:840-841`).
pub const RACE_STATE_START: i32 = 0;
pub const RACE_STATE_RUN: i32 = 1;

/// `C_racing::race_type` values (`racing.h:826-828`).
pub const RACE_TYPE_CHAMPIONSHIP: i32 = 1;
pub const RACE_TYPE_SINGLE: i32 = 2;
pub const RACE_TYPE_REPLAY: i32 = 3;

/// `C_racing::race_mode` values (`racing.h:835-837`).
pub const RACE_MODE_PRACTICE: i32 = 1;
pub const RACE_MODE_QUALIFYING: i32 = 2;
pub const RACE_MODE_RACE: i32 = 3;

/// `C_racing::difficulty` values (`racing.h:819-823`).
pub const RACING_DIFFICULTY_VERY_EASY: i32 = 0;
pub const RACING_DIFFICULTY_EASY: i32 = 1;
pub const RACING_DIFFICULTY_NORMAL: i32 = 2;
pub const RACING_DIFFICULTY_HARD: i32 = 3;
pub const RACING_DIFFICULTY_EXTREME: i32 = 4;

/// `C_opponent::ojed_state` and `ojed_flags` bitmasks (`racing.h:409-422`).
pub const OJED_NONE: u32 = 0x0;
pub const OJED_BEHIND_LEFT: u32 = 0x1;
pub const OJED_BEHIND_RIGHT: u32 = 0x20;
pub const OJED_FRONT_LEFT: u32 = 0x40;
pub const OJED_FRONT_RIGHT: u32 = 0x80;
pub const OJED_LEFT_REAR: u32 = 0x100;
pub const OJED_RIGHT_REAR: u32 = 0x200;
pub const OJED_LEFT_FRONT: u32 = 0x400;
pub const OJED_RIGHT_FRONT: u32 = 0x800;

/// `C_driver::mode` for racing (`C_driver.h:57`).
pub const DRIVER_MODE_RACE: i32 = 2;
/// `C_driver::flags` bit for back-out inserted nodes (`C_driver.h:52`).
pub const DRIVER_FLAGS_INSERTED_NODE: u32 = 0x1000_0000;

/// Actor / vehicle / human constants (`C_actor.h`, `C_car.h`, `C_Vehicle.h`, `C_human.h`).
pub const ACTOR_CAR: u32 = 4;
pub const ACTSTATE_ACTIVE: u32 = 0;
pub const ACTSTATE_NONE: u32 = 2;
pub const VEHDETAIL_BODY_COLLS_EACH_STEP: u32 = 0x400;
pub const VEHDETAIL_WHEEL_RAYS: u32 = 0x800;
pub const CARF_UNBREAKABLE: u32 = 0x4000;
pub const HUMAN_PROPERTY_ENERGY: u32 = 1;
pub const HIT_IN_CAR: u32 = 5;
pub const HIT_PART_BODY: u32 = 5;

/// Native `MRG_ZERO` threshold (`ls3df.h`, `1e-8f`).
pub const MRG_ZERO: f32 = f32::from_bits(0x322b_cc77);

/// Anti-OOM cap on driver path nodes allocated by `CreateDriverPath` / `Ojed`.
pub const MAX_PATH_NODES: usize = 65_536;
/// Cycle cap on `Ojed` retry loop (only 8 distinct `OJED_*` states exist).
const MAX_OJED_ITERATIONS: usize = 32;

/// Fixed 32-byte C string buffer matching `C_opponent::name[0x20]`.
pub type NameBuf = [u8; 0x20];

// ============================================================================
// Math & Geometry Primitives (`I3d_math.h`, `I3d_math.cpp`, `C_actor.cpp`, `racing.cpp`)
// ============================================================================

/// 2D vector (`S_vector2`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0 };

    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    pub fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s)
    }

    pub fn dot(self, rhs: Self) -> f32 {
        self.x * rhs.x + self.y * rhs.y
    }

    pub fn magnitude(self) -> f32 {
        let sq = self.x * self.x + self.y * self.y;
        if sq.is_finite() && sq >= 0.0 {
            sq.sqrt()
        } else {
            0.0
        }
    }

    pub fn normalize(&mut self) {
        let len = self.magnitude();
        if len > MRG_ZERO && len.is_finite() {
            self.x /= len;
            self.y /= len;
        }
    }

    /// Signed distance from `self` to line through `p` along `dir` (`I3d_math.h:661`).
    pub fn distance_to_line(self, p: Self, dir: Self) -> f32 {
        let mut n = Self::new(-dir.y, dir.x);
        n.normalize();
        let dist = self.dot(n) - p.dot(n);
        if dist.is_finite() {
            dist
        } else {
            0.0
        }
    }

    /// Line-line intersection (`road_web.h:96`, `S_vector2::Intersection`).
    pub fn intersection(&mut self, p1: Self, d1: Self, p2: Self, d2: Self) -> bool {
        let cross = d1.x * d2.y - d1.y * d2.x;
        if !cross.is_finite() || cross.abs() < MRG_ZERO {
            return false;
        }
        let t = ((p1.y - p2.y) * d2.x - (p1.x - p2.x) * d2.y) / cross;
        if !t.is_finite() {
            return false;
        }
        let ix = p1.x + d1.x * t;
        let iy = p1.y + d1.y * t;
        if !ix.is_finite() || !iy.is_finite() {
            return false;
        }
        self.x = ix;
        self.y = iy;
        true
    }
}

impl Add for Vec2 {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y)
    }
}

impl Sub for Vec2 {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y)
    }
}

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

    pub fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }

    pub fn dot(self, rhs: Self) -> f32 {
        self.x * rhs.x + self.y * rhs.y + self.z * rhs.z
    }

    pub fn square(self) -> f32 {
        let sq = self.x * self.x + self.y * self.y + self.z * self.z;
        if sq.is_finite() {
            sq
        } else {
            f32::MAX
        }
    }

    pub fn magnitude(self) -> f32 {
        let sq = self.x * self.x + self.y * self.y + self.z * self.z;
        if sq.is_finite() && sq >= 0.0 {
            sq.sqrt()
        } else {
            0.0
        }
    }

    /// Row-vector affine transform `self * m` (`I3d_math.cpp:813`).
    pub fn transform(self, m: &AffineMatrix) -> Self {
        let fx = self.x * m.m[0][0] + self.y * m.m[1][0] + self.z * m.m[2][0] + m.m[3][0];
        let fy = self.x * m.m[0][1] + self.y * m.m[1][1] + self.z * m.m[2][1] + m.m[3][1];
        let fz = self.x * m.m[0][2] + self.y * m.m[1][2] + self.z * m.m[2][2] + m.m[3][2];
        Self::new(fx, fy, fz)
    }
}

impl Add for Vec3 {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }
}

impl Sub for Vec3 {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }
}

/// Quaternion (`S_quat`, `(s, x, y, z)`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quat4 {
    pub s: f32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Default for Quat4 {
    fn default() -> Self {
        Self {
            s: 1.0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }
    }
}

/// 4x4 row-major affine matrix (`S_matrix`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AffineMatrix {
    pub m: [[f32; 4]; 4],
}

impl Default for AffineMatrix {
    fn default() -> Self {
        Self::identity()
    }
}

impl AffineMatrix {
    pub const fn identity() -> Self {
        Self {
            m: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }

    pub const fn translation(x: f32, y: f32, z: f32) -> Self {
        Self {
            m: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [x, y, z, 1.0],
            ],
        }
    }

    /// Affine matrix inverse matching `S_matrix::Inverse` (`I3d_math.cpp:221`).
    /// Returns `(inverse, true)` on success or `(identity, false)` when singular.
    pub fn inverse(&self) -> (Self, bool) {
        let mat = &self.m;
        let c00 = mat[1][1] * mat[2][2] - mat[2][1] * mat[1][2];
        let c10 = mat[2][2] * mat[1][0] - mat[2][0] * mat[1][2];
        let c20 = mat[2][1] * mat[1][0] - mat[1][1] * mat[2][0];
        let det = mat[0][0] * c00 - c10 * mat[0][1] + c20 * mat[0][2];
        if !det.is_finite() || det.abs() < MRG_ZERO {
            return (Self::identity(), false);
        }
        let inv_det = 1.0 / det;
        if !inv_det.is_finite() {
            return (Self::identity(), false);
        }
        let mut out = [[0.0_f32; 4]; 4];
        out[0][0] = inv_det * c00;
        out[0][1] = -(mat[2][2] * mat[0][1] - mat[2][1] * mat[0][2]) * inv_det;
        out[0][2] = (mat[1][2] * mat[0][1] - mat[0][2] * mat[1][1]) * inv_det;
        out[0][3] = 0.0;
        out[1][0] = -inv_det * c10;
        out[1][1] = (mat[0][0] * mat[2][2] - mat[0][2] * mat[2][0]) * inv_det;
        out[1][2] = -(mat[0][0] * mat[1][2] - mat[0][2] * mat[1][0]) * inv_det;
        out[1][3] = 0.0;
        out[2][0] = inv_det * c20;
        out[2][1] = -(mat[2][1] * mat[0][0] - mat[2][0] * mat[0][1]) * inv_det;
        out[2][2] = (mat[1][1] * mat[0][0] - mat[1][0] * mat[0][1]) * inv_det;
        out[2][3] = 0.0;
        out[3][0] = -(mat[3][0] * out[0][0] + mat[3][1] * out[1][0] + mat[3][2] * out[2][0]);
        out[3][1] = -(mat[3][0] * out[0][1] + mat[3][1] * out[1][1] + mat[3][2] * out[2][1]);
        out[3][2] = -(mat[3][0] * out[0][2] + mat[3][1] * out[1][2] + mat[3][2] * out[2][2]);
        out[3][3] = 1.0;
        (Self { m: out }, true)
    }
}

/// Axis-aligned bounding box (`I3D_bbox`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BBox3 {
    pub min: Vec3,
    pub max: Vec3,
}

/// Signed angle from `a` to `b` in `[-PI, PI]` (`C_actor.cpp:1758`, `AngleTo2`).
pub fn angle_to_2(a: Vec2, b: Vec2) -> f32 {
    if !a.x.is_finite() || !a.y.is_finite() || !b.x.is_finite() || !b.y.is_finite() {
        return 0.0;
    }
    let aa = a.y.atan2(a.x);
    let ab = b.y.atan2(b.x);
    let mut angle = ab - aa;
    if angle < -PI {
        angle += PI * 2.0;
    }
    if angle > PI {
        angle -= PI * 2.0;
    }
    if angle.is_finite() {
        angle
    } else {
        0.0
    }
}

/// Line-line intersection returning `(hit, t, s)` (`racing.cpp:3013`, `PrusecikPrimek`).
pub fn prusecik_primek(p: Vec2, p_dir: Vec2, q: Vec2, q_dir: Vec2) -> Option<(Vec2, f32, f32)> {
    let cross = p_dir.x * q_dir.y - p_dir.y * q_dir.x;
    if !cross.is_finite() || cross.abs() < MRG_ZERO {
        return None;
    }
    let t = ((p.y - q.y) * q_dir.x - (p.x - q.x) * q_dir.y) / cross;
    if !t.is_finite() {
        return None;
    }
    let hit = Vec2::new(p.x + p_dir.x * t, p.y + p_dir.y * t);
    if !hit.x.is_finite() || !hit.y.is_finite() {
        return None;
    }
    let s = if q_dir.x != 0.0 {
        (hit.x - q.x) / q_dir.x
    } else if q_dir.y != 0.0 {
        (hit.y - q.y) / q_dir.y
    } else {
        return None;
    };
    if !s.is_finite() {
        return None;
    }
    Some((hit, t, s))
}

/// Segment-segment intersection within `(t_min, t_max)` and `(s_min, s_max)`
/// (`racing.cpp:3036`, `PrusecikUsecek`).
#[allow(clippy::too_many_arguments)]
pub fn prusecik_usecek(
    p: Vec2,
    p_dir: Vec2,
    q: Vec2,
    q_dir: Vec2,
    t_min: f32,
    t_max: f32,
    s_min: f32,
    s_max: f32,
) -> Option<Vec2> {
    let cross = q_dir.y * p_dir.x - q_dir.x * p_dir.y;
    if !cross.is_finite() || cross.abs() < MRG_ZERO {
        return None;
    }
    let t = ((p.y - q.y) * q_dir.x - (p.x - q.x) * q_dir.y) / cross;
    if !t.is_finite() || !(t > t_min && t < t_max) {
        return None;
    }
    let hit = Vec2::new(p.x + p_dir.x * t, p.y + p_dir.y * t);
    if !hit.x.is_finite() || !hit.y.is_finite() {
        return None;
    }
    let s = if q_dir.x != 0.0 {
        (hit.x - q.x) / q_dir.x
    } else if q_dir.y != 0.0 {
        (hit.y - q.y) / q_dir.y
    } else {
        return None;
    };
    if s.is_finite() && s > s_min && s < s_max {
        Some(hit)
    } else {
        None
    }
}

// ============================================================================
// Domain Handles & Structs
// ============================================================================

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct CarId(pub u32);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct HumanId(pub u32);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct ModelId(pub u32);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct FrameId(pub u32);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct AnimSetId(pub u32);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct BestTimeId(pub u32);

/// Periodic millisecond timer (`C_racing_timer`, `racing.h:430-468`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RacingTimer {
    time: u32,
    period: u32,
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
    pub fn set(&mut self, new_period: u32) {
        self.time = 0;
        self.period = new_period;
    }

    pub fn tick(&mut self, frame_time: u32) -> bool {
        self.time = self.time.saturating_add(frame_time);
        if self.time > self.period {
            self.time -= self.period;
            true
        } else {
            false
        }
    }

    pub fn time(&self) -> u32 {
        self.time
    }

    pub fn period(&self) -> u32 {
        self.period
    }
}

/// Path waypoint node (`S_car_node`, `C_driver.h:94-123`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarNode {
    pub pos: [Vec3; 4],
    pub distance: [f32; 4],
    pub lane: [u8; 4],
    pub cur_lane: u8,
    pub num_lanes: u8,
    pub num_type2: u8,
    pub speed: f32,
    pub reach_radius: f32,
    pub turn_radius: f32,
    pub priority: bool,
    pub road_node: u16,
    pub fixed: bool,
}

/// Driver state owned by a race opponent (`C_driver` subset used by `C_opponent`).
#[derive(Clone, Debug, PartialEq)]
pub struct RaceDriverState {
    pub car: Option<CarId>,
    pub path: Vec<CarNode>,
    pub next_node: u32,
    pub end_speed: f32,
    pub mode: i32,
    pub power_coeff: f32,
    pub hidden_power_coeff: f32,
    pub flags: u32,
    pub blocking_car: Option<CarId>,
    pub ignored_target: Option<CarId>,
    pub follow_path: bool,
    pub moving_time: u32,
}

impl Default for RaceDriverState {
    fn default() -> Self {
        Self {
            car: None,
            path: Vec::new(),
            next_node: 0,
            end_speed: 0.0,
            mode: 0,
            power_coeff: 1.0,
            hidden_power_coeff: 1.0,
            flags: 0,
            blocking_car: None,
            ignored_target: None,
            follow_path: true,
            moving_time: 0,
        }
    }
}

/// Circuit gate (`C_racing_gate`, `racing.h:65-138`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RacingGate {
    pub node_pos: Vec3,
    pub side_node_pos: Vec3,
    pub pos: Vec3,
    pub number: u32,
    pub prev_index: usize,
    pub next_index: usize,
}

/// Optimal-path racing segment (`C_racing_osegment`, `racing.h:761-813`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RacingOsegment {
    pub pos: [Vec3; 10],
    pub width: [f32; 10],
    pub count: u32,
    pub time: u32,
}

impl Default for RacingOsegment {
    fn default() -> Self {
        Self {
            pos: [Vec3::ZERO; 10],
            width: [0.0; 10],
            count: 0,
            time: u32::MAX,
        }
    }
}

/// Circuit paths, gates, and optimal-path segments read by `C_opponent`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CircuitGeometry {
    pub left_path: Vec<Vec3>,
    pub right_path: Vec<Vec3>,
    pub gates: Vec<RacingGate>,
    pub osegments: Vec<RacingOsegment>,
}

/// Starting grid frame metadata (`start<index>`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StartFrameInfo {
    pub id: FrameId,
    pub pos: Vec3,
    pub rot: Quat4,
}

/// Result of `mafiaCarDatabase.GetCarParams`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CarParams {
    pub car_index: u32,
    pub level: u32,
    pub variant: u32,
}

/// Snapshot of a vehicle needed for overtaking / navigation geometry.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarNavState {
    pub id: CarId,
    pub actor_type: u32,
    pub pos: Vec3,
    pub dir: Vec3,
    pub velocity: Vec3,
    pub speed: f32,
    pub ai_pos_front: Vec3,
    pub ai_point_front: Vec3,
    pub vehicle_size_2: Vec3,
    pub pivot_pos_2: Vec3,
    pub frame_matrix: AffineMatrix,
}

impl CarNavState {
    /// Four local-space navigation corners (`C_car::GetNavigationPoints`, `C_car.cpp:4184`).
    pub fn navigation_points(&self, margin: f32) -> (Vec3, Vec3, Vec3, Vec3) {
        let y = self.ai_point_front.y;
        let x_left = -(margin + self.pivot_pos_2.x);
        let x_right = self.vehicle_size_2.x - self.pivot_pos_2.x + margin;
        let z_front = self.vehicle_size_2.z - self.pivot_pos_2.z + margin;
        let z_rear = -(margin + self.pivot_pos_2.z);
        (
            Vec3::new(x_left, y, z_front),
            Vec3::new(x_right, y, z_front),
            Vec3::new(x_left, y, z_rear),
            Vec3::new(x_right, y, z_rear),
        )
    }
}

/// Global car actor entry checked by `C_opponent::ObjzTestNodeValidCars`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ActorCarObstacle {
    pub id: CarId,
    pub actor_type: u32,
    pub frame_matrix: AffineMatrix,
    pub hr_bbox: BBox3,
}

/// Lightweight standings snapshot used by `SetDeath` and `compare_pos`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RacerStandingSnapshot {
    pub is_self: bool,
    pub dead: bool,
    pub id: i32,
    pub lap: u32,
    pub starting: bool,
    pub gate_number: u32,
    pub gate_progress: f32,
}

/// Host environment boundary for `C_opponent` engine interactions.
pub trait RaceOpponentEnv {
    // --- Scene / Models / Car Database ---
    fn rnd_int(&mut self, max_exclusive: i32) -> i32;
    fn find_start_frame(&self, name: &str) -> Option<StartFrameInfo>;
    fn create_frame_model(&mut self) -> ModelId;
    fn open_model(&mut self, model: ModelId, model_name: &str) -> bool;
    fn release_model(&mut self, model: ModelId);
    fn set_model_name(&mut self, model: ModelId, name: &str);
    fn set_model_on(&mut self, model: ModelId, on: bool);
    fn set_model_pos(&mut self, model: ModelId, pos: Vec3);
    fn set_model_rot(&mut self, model: ModelId, rot: Quat4);
    fn set_model_dir(&mut self, model: ModelId, dir: Vec3, roll: f32);
    fn update_model(&mut self, model: ModelId);
    fn link_model_to_none(&mut self, model: ModelId);
    fn link_model_to_car(&mut self, model: ModelId, car: CarId);
    fn set_model_animation(
        &mut self,
        model: ModelId,
        anim: AnimSetId,
        slot: u32,
        scale: f32,
        flags: u32,
    );
    fn tick_model(&mut self, model: ModelId, time: u32);
    fn stop_model_animation(&mut self, model: ModelId, slot: u32);
    fn debustize_frame(&mut self, model: ModelId);
    fn no_shadow_frame(&mut self, model: ModelId);
    fn del_driver_man(&mut self, model: ModelId);
    fn del_frame_placement(&mut self, model: ModelId);
    fn add_driver_man(&mut self, model: ModelId, car: CarId, seat: u32, is_formula: bool);

    fn get_car_params(&self, car_id: u32) -> CarParams;
    fn get_car_model_name(&self, car_id: u32, low_detail: bool) -> String;
    fn get_player_model_name(&self, driver_model: u32) -> String;

    // --- Car Actor ---
    fn create_car(&mut self) -> CarId;
    fn release_car(&mut self, car: CarId);
    fn car_clear_detail_flags(&mut self, car: CarId, mask: u32);
    fn car_enable_sounds(&mut self, car: CarId, enabled: bool);
    fn car_set_traffic_car(&mut self, car: CarId, traffic: bool);
    fn init_car(&mut self, car: CarId, model: ModelId) -> bool;
    fn car_adjust_start_back(&mut self, car: CarId);
    fn add_temporary_car(&mut self, car: CarId);
    fn car_set_act_state(&mut self, car: CarId, state: u32);
    fn car_set_actual_level(&mut self, car: CarId, level: u32);
    fn car_set_unbreakable(&mut self, car: CarId, flags: u32);
    fn car_calm_vehicle(&mut self, car: CarId, steps: u32);
    fn car_set_engine_on(&mut self, car: CarId, on: bool, instant: bool);
    fn car_set_show_energy(&mut self, car: CarId, show: u8);
    fn car_seat0_pos(&self, car: CarId) -> Vec3;
    fn car_set_driver(&mut self, car: CarId, has_driver: bool);
    fn car_set_seat_mass(&mut self, car: CarId, seat: u32, mass: f32);
    fn car_is_formula(&self, car: CarId) -> bool;
    fn car_refill_fuel(&mut self, car: CarId);
    fn car_is_usable(&self, car: CarId, level: u32) -> bool;
    fn car_is_rendered(&self, car: CarId) -> bool;
    fn car_deactivate(&mut self, car: CarId, flags: u32);
    fn car_set_frame_pos_dir(&mut self, car: CarId, pos: Vec3, dir: Vec3);
    fn car_set_pos_dir(&mut self, car: CarId, pos: Vec3, dir: Vec3);
    fn car_reset(&mut self, car: CarId, speed: f32, keep_damage: bool);
    fn car_repair_position(&mut self, car: CarId, keep_vel: bool);
    fn car_inc_locks(&mut self, car: CarId);
    fn car_dec_locks(&mut self, car: CarId);
    fn car_set_invisible(&mut self, car: CarId, invisible: bool);
    fn car_set_dynamic_colls_off(&mut self, car: CarId, off: bool);
    fn car_set_transparency(&mut self, car: CarId, alpha: f32);
    fn car_nav_state(&self, car: CarId) -> Option<CarNavState>;

    // --- Human / Player Actor ---
    fn create_player(&mut self) -> HumanId;
    fn release_human(&mut self, human: HumanId);
    fn init_human(&mut self, human: HumanId, model: ModelId) -> bool;
    fn human_set_max_property(&mut self, human: HumanId, prop: u32, value: f32);
    fn human_get_property(&self, human: HumanId, prop: u32) -> f32;
    fn add_temporary_human(&mut self, human: HumanId);
    fn human_set_act_state(&mut self, human: HumanId, state: u32);
    fn human_intern_use_car(&mut self, human: HumanId, car: CarId, seat: u32);
    #[allow(clippy::too_many_arguments)]
    fn human_hit_in_car(
        &mut self,
        human: HumanId,
        hit_type: u32,
        v1: Vec3,
        v2: Vec3,
        v3: Vec3,
        damage: f32,
        hit_part: u32,
    );
    fn human_get_active_anim_time(&self, human: HumanId) -> (u32, u32);
    fn human_tick_anim_machine(&mut self, human: HumanId, time: u32);
    fn human_tick_frame(&mut self, human: HumanId, time: u32);

    // --- Driver / Camera / Racing Manager / Indicators ---
    fn tick_driver(&mut self, driver: &mut RaceDriverState, time: u32);
    fn camera_car(&self) -> Option<CarId>;
    fn set_camera_car(&mut self, car: Option<CarId>);
    fn is_damage(&self) -> bool;
    fn race_state(&self) -> i32;
    fn race_type(&self) -> i32;
    fn race_mode(&self) -> i32;
    fn power_coeff_by_difficulty(&self) -> (f32, f32);
    fn circuit(&self, car_id: u32) -> CircuitGeometry;
    fn global_car_obstacles(&self) -> Vec<ActorCarObstacle>;
    fn racer_standings(&self) -> Vec<RacerStandingSnapshot>;
    fn sort_opponents_by_pos(&mut self);
    fn get_text(&self, text_id: u32) -> String;
    fn is_human_opponent_finished(&self) -> bool;
    fn indicator_race_flash_text(&mut self, text: &str, duration: f32);
    fn indicator_race_set_start_flag(&mut self, step: u8);
    fn champ_opponent_index(&self, opponent_name: &str, car_id: u32, is_player: bool) -> usize;
    fn set_current_champ_circuit_final_pos(&mut self, index: usize, place: u32);
    fn fill_champ_results(&mut self);
}

// ============================================================================
// String Helpers
// ============================================================================

/// Copy a UTF-8 string into a 32-byte NUL-terminated buffer (`char name[0x20]`).
pub fn write_name_buf(src: &str) -> NameBuf {
    let mut buf = [0u8; 0x20];
    let bytes = src.as_bytes();
    let len = bytes.len().min(0x1f);
    buf[..len].copy_from_slice(&bytes[..len]);
    buf
}

/// Read a NUL-terminated ASCII/UTF-8 string from a `NameBuf`.
pub fn read_name_buf(buf: &NameBuf) -> &str {
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    std::str::from_utf8(&buf[..end]).unwrap_or("")
}

/// Truncate formatted HUD text to at most `max_bytes` bytes on a UTF-8 boundary.
fn truncate_c_text(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_string();
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_string()
}

// ============================================================================
// `C_opponent` Port (`racing.h:473-756`, `racing.cpp:490-2590`)
// ============================================================================

/// Ported `C_opponent` race car & AI opponent (`0x1ac` bytes in `Game.exe`).
#[derive(Clone, Debug, PartialEq)]
pub struct RaceOpponent {
    /// `+0x00`: Opponent name (`char name[0x20]`).
    pub name: NameBuf,
    /// `+0x20`: Driver model index in `tables\playerindex.def` (`DEFAULT_DRIVER_MODEL = 0x3a`).
    pub driver_model: u32,
    /// `+0x24`: Car ID in `mafiaCarDatabase` (`u32::MAX` for unset).
    pub car_id: u32,
    /// `+0x28`: Active vehicle actor handle.
    pub car: Option<CarId>,
    /// `+0x2c`: Seated player/human actor handle.
    pub human: Option<HumanId>,
    /// `+0x30`: Car `I3D_model` handle.
    pub car_model: Option<ModelId>,
    /// `+0x34`: Human/driver `I3D_model` handle.
    pub human_model: Option<ModelId>,
    /// `+0x38`: Qualifying time in ms.
    pub qtime: i32,
    /// `+0x3c`: Start timestamp of the current lap.
    pub lap_start_time: u32,
    /// `+0x44`: Out of the race (finished or DNF).
    pub finished: bool,
    /// `+0x45`: True until two gates past the start line.
    pub starting: bool,
    /// `+0x46`: True after first start-line crossing.
    pub lap_started: bool,
    /// `+0x47`: Flag requesting `CreateDriverPath` on next `TickObjizdecka`.
    pub recreate_path: bool,
    /// `+0x48`: Owned AI driver state.
    pub driver: Option<RaceDriverState>,
    /// `+0x4c`: Progress `[0, 1]` between current gate and next gate.
    pub gate_progress: f32,
    /// `+0x50`: Driver power coefficient (`1.0`).
    pub power_coeff: f32,
    /// `+0x54`: Index of the last passed gate in `CircuitGeometry::gates`.
    pub gate: Option<usize>,
    /// `+0x58`: True for the human player's opponent slot.
    pub is_player: bool,
    /// `+0x5c`: Current race standing position (1-based).
    pub position: u32,
    /// `+0x60`: Opponent ID / final race place (`GetId`).
    pub id: i32,
    /// `+0x64`: Current lap counter.
    pub lap: u32,
    /// `+0x68`: Best lap record handle.
    pub best_lap_record: Option<BestTimeId>,
    /// `+0x6c`: Best race record handle.
    pub best_race_record: Option<BestTimeId>,
    /// `+0x70`: Best lap time in ms.
    pub best_lap_time: u32,
    /// `+0x74`: Total race time in ms.
    pub race_time: i32,
    /// `+0x78`: Dead / DNF flag.
    pub dead: bool,
    /// `+0x7c`: Milliseconds car failed `IsCarUsable(2)`.
    pub unusable_timer: u32,
    /// `+0x80`: Milliseconds car stayed within 1m of `start_pos`.
    pub still_timer: u32,
    /// `+0x84`: Reference position for stuck detection / start frame position.
    pub start_pos: Vec3,
    /// `+0x90`: 1-second step timer for `TickRecover`.
    pub recover_timer: RacingTimer,
    /// `+0x98`: Recovery countdown step (`0..=RECOVER_DONE`).
    pub recover_step: u8,
    /// `+0x9c`: First inserted overtaking node.
    pub ojed_node1: CarNode,
    /// `+0x10c`: Second inserted overtaking node.
    pub ojed_node2: CarNode,
    /// `+0x17c`: Blocking car being overtaken.
    pub ojed_car: Option<CarId>,
    /// `+0x180`: Active overtaking maneuver (`OJED_*`).
    pub ojed_state: u32,
    /// `+0x184`: Rejected overtaking maneuver bitmask (`OJED_*`).
    pub ojed_flags: u32,
    /// `+0x188`: Nodes immediately advanced past blocking car (at most 2).
    pub ojed_steps: u8,
    /// `+0x189`: Path nodes skipped when inserting overtake nodes.
    pub ojed_skipped: u8,
    /// `+0x18c`: First original node index after the 2 inserted nodes.
    pub ojed_end_node: u32,
    /// `+0x190`: Insertion index of `ojed_node1` in driver path.
    pub ojed_route: u32,
    /// `+0x194`: Squared distance to blocking car when `Ojed` began.
    pub ojed_dist_sq: f32,
    /// `+0x198`: Reference path node for `ObjzTestNodeValid`.
    pub ojed_test_node: u32,
    /// `+0x19c`: Starting grid frame handle (`start<index>`).
    pub start_frame: Option<FrameId>,
    /// `+0x1a0`: Lateral lane fraction across track (`0..1`, default `1/3`).
    pub track_pos: f32,
    /// `+0x1a4`: Reserved native field (`0` in default constructor).
    pub unknown_1a4: i32,
    /// `+0x1a8`: Squared-distance start lane length before blending over 500.
    pub start_lane_length: i32,
}

impl Default for RaceOpponent {
    fn default() -> Self {
        Self::new_default("")
    }
}

impl RaceOpponent {
    /// Returns the NUL-terminated opponent name as `&str`.
    pub fn name_str(&self) -> &str {
        read_name_buf(&self.name)
    }

    // ------------------------------------------------------------------------
    // 1. `C_opponent::GetId` — RVA `0x7a370`, VA `0x47a370` (`racing.h:594`)
    // ------------------------------------------------------------------------

    /// Returns `C_opponent::id` (`Game.exe` `0x47a370`).
    pub fn get_id(&self) -> i32 {
        self.id
    }

    // ------------------------------------------------------------------------
    // 2. `C_opponent::C_opponent(void)` — RVA `0x14e930`, VA `0x54e930` (`racing.cpp:491`)
    // ------------------------------------------------------------------------

    /// Default constructor copying the active profile name (`Game.exe` `0x54e930`).
    pub fn new_default(profile_name: &str) -> Self {
        Self {
            name: write_name_buf(profile_name),
            driver_model: DEFAULT_DRIVER_MODEL,
            car_id: u32::MAX,
            car: None,
            human: None,
            car_model: None,
            human_model: None,
            qtime: 0,
            lap_start_time: 0,
            finished: false,
            starting: true,
            lap_started: false,
            recreate_path: false,
            driver: None,
            gate_progress: 0.0,
            power_coeff: 1.0,
            gate: None,
            is_player: false,
            position: 0,
            id: 0,
            lap: 0,
            best_lap_record: None,
            best_race_record: None,
            best_lap_time: 0,
            race_time: 0,
            dead: false,
            unusable_timer: 0,
            still_timer: 0,
            start_pos: Vec3::ZERO,
            recover_timer: RacingTimer::default(),
            recover_step: 0,
            ojed_node1: CarNode::default(),
            ojed_node2: CarNode::default(),
            ojed_car: None,
            ojed_state: OJED_NONE,
            ojed_flags: OJED_NONE,
            ojed_steps: 0,
            ojed_skipped: 0,
            ojed_end_node: 0,
            ojed_route: 0,
            ojed_dist_sq: 0.0,
            ojed_test_node: 0,
            start_frame: None,
            track_pos: 1.0 / 3.0,
            unknown_1a4: 0,
            start_lane_length: 1000,
        }
    }

    // ------------------------------------------------------------------------
    // 3. `C_opponent::C_opponent(unsigned int)` — RVA `0x14ea00`, VA `0x54ea00` (`racing.cpp:529`)
    // ------------------------------------------------------------------------

    /// Constructor for an AI opponent with a given `car_id` and placeholder name `"***"`
    /// (`Game.exe` `0x54ea00`).
    pub fn new_with_car_id(car_id: u32) -> Self {
        Self {
            name: write_name_buf("***"),
            driver_model: DEFAULT_DRIVER_MODEL,
            car_id,
            car: None,
            human: None,
            car_model: None,
            human_model: None,
            qtime: 0,
            lap_start_time: 0,
            finished: false,
            starting: true,
            lap_started: false,
            recreate_path: false,
            driver: None,
            gate_progress: 0.0,
            power_coeff: 1.0,
            gate: None,
            is_player: false,
            position: 0,
            id: 0,
            lap: 0,
            best_lap_record: None,
            best_race_record: None,
            best_lap_time: 0,
            race_time: 0,
            dead: false,
            unusable_timer: 0,
            still_timer: 0,
            start_pos: Vec3::ZERO,
            recover_timer: RacingTimer::default(),
            recover_step: 0,
            ojed_node1: CarNode::default(),
            ojed_node2: CarNode::default(),
            ojed_car: None,
            ojed_state: OJED_NONE,
            ojed_flags: OJED_NONE,
            ojed_steps: 0,
            ojed_skipped: 0,
            ojed_end_node: 0,
            ojed_route: 0,
            ojed_dist_sq: 0.0,
            ojed_test_node: 0,
            start_frame: None,
            track_pos: 0.0,
            unknown_1a4: 0,
            start_lane_length: 0,
        }
    }

    // ------------------------------------------------------------------------
    // 4. `C_opponent::GameDone` — RVA `0x14eab0`, VA `0x54eab0` (`racing.cpp:563`)
    // ------------------------------------------------------------------------

    /// Releases models, deletes driver, and clears actor references (`Game.exe` `0x54eab0`).
    pub fn game_done<E: RaceOpponentEnv>(&mut self, env: &mut E) {
        self.car = None;
        if let Some(hm) = self.human_model.take() {
            env.del_driver_man(hm);
            env.del_frame_placement(hm);
            env.link_model_to_none(hm);
            env.release_model(hm);
        }
        if let Some(cm) = self.car_model.take() {
            env.del_frame_placement(cm);
            env.release_model(cm);
        }
        self.driver = None;
        self.human = None;
    }

    // ------------------------------------------------------------------------
    // 5. `C_opponent::GameInit` — RVA `0x14eb40`, VA `0x54eb40` (`racing.cpp:589`)
    // ------------------------------------------------------------------------

    /// Initializes the opponent's grid placement, car actor, and human/AI driver
    /// (`Game.exe` `0x54eb40`).
    pub fn game_init<E: RaceOpponentEnv>(
        &mut self,
        anim_set: Option<AnimSetId>,
        index: u32,
        env: &mut E,
    ) {
        self.ojed_car = None;
        self.ojed_state = OJED_NONE;
        let delay = env.rnd_int(600).clamp(0, 599);
        self.dead = false;
        self.lap_started = false;
        self.unusable_timer = 0;
        self.lap_start_time = 0;
        self.best_lap_time = 0;
        self.race_time = 0;
        self.best_race_record = None;
        let base_lane = index
            .saturating_mul(5)
            .saturating_add(10)
            .saturating_mul(10)
            .min(i32::MAX as u32) as i32;
        self.start_lane_length = delay.saturating_add(base_lane);
        self.recover_step = RECOVER_DONE;

        let start_name = format!("start{}", index);
        let start_info = env.find_start_frame(&start_name);
        self.start_frame = start_info.map(|info| info.id);
        let start_pos = start_info.map_or(Vec3::ZERO, |info| info.pos);
        let start_rot = start_info.map_or(Quat4::default(), |info| info.rot);

        let circuit = env.circuit(self.car_id);
        if !circuit.left_path.is_empty() && !circuit.right_path.is_empty() {
            let left0 = circuit.left_path[0];
            let right0 = circuit.right_path[0];
            let p = Vec2::new(left0.x, left0.z);
            let d = Vec2::new(right0.x - left0.x, right0.z - left0.z);
            let n = Vec2::new(-d.y, d.x);
            let q = Vec2::new(start_pos.x, start_pos.z);
            if let Some((_, t, _)) = prusecik_primek(p, d, q, n) {
                self.track_pos = t;
            } else {
                self.track_pos = 0.5;
            }
        } else {
            self.track_pos = 0.5;
        }

        let human_car = self.is_player;
        let car_model = env.create_frame_model();
        self.car_model = Some(car_model);

        let car_params = env.get_car_params(self.car_id);
        let low_detail_model = env.get_car_model_name(self.car_id, !human_car);
        let mut opened = env.open_model(car_model, &low_detail_model);
        if !opened {
            let full_detail_model = env.get_car_model_name(self.car_id, false);
            opened = env.open_model(car_model, &full_detail_model);
        }

        if opened {
            let car_name = format!("racing_car{}", index);
            env.set_model_name(car_model, &car_name);
            env.set_model_on(car_model, true);
            env.set_model_pos(car_model, start_pos);
            self.start_pos = start_pos;
            env.set_model_rot(car_model, start_rot);

            let car = env.create_car();
            self.car = Some(car);
            env.car_clear_detail_flags(car, VEHDETAIL_BODY_COLLS_EACH_STEP | VEHDETAIL_WHEEL_RAYS);
            env.car_enable_sounds(car, true);
            env.car_set_traffic_car(car, false);
            if env.init_car(car, car_model) {
                env.car_adjust_start_back(car);
                env.add_temporary_car(car);
                env.car_set_act_state(car, ACTSTATE_ACTIVE);
                env.car_set_actual_level(car, car_params.level);
                if !env.is_damage() {
                    env.car_set_unbreakable(car, CARF_UNBREAKABLE);
                }
                env.car_calm_vehicle(car, 20);
                env.car_set_engine_on(car, true, false);
                env.car_set_show_energy(car, 1);
            } else {
                env.release_car(car);
                self.car = None;
                env.release_model(car_model);
                self.car_model = None;
            }
        } else {
            env.release_model(car_model);
            self.car_model = None;
            self.car = None;
        }

        let person_model = env.create_frame_model();
        let person = if human_car {
            Some(env.create_player())
        } else {
            None
        };
        let person_name = env.get_player_model_name(self.driver_model);
        if env.open_model(person_model, &person_name) {
            if human_car {
                env.set_model_name(person_model, "racing_player");
                env.set_model_on(person_model, true);
                env.set_model_pos(person_model, start_pos);
                env.set_model_rot(person_model, start_rot);
                env.update_model(person_model);
                if let Some(human_id) = person {
                    if env.init_human(human_id, person_model) {
                        env.human_set_max_property(human_id, HUMAN_PROPERTY_ENERGY, 100.0);
                        env.add_temporary_human(human_id);
                        env.human_set_act_state(human_id, ACTSTATE_ACTIVE);
                        if let Some(car_id) = self.car {
                            env.human_intern_use_car(human_id, car_id, 0);
                        }
                        self.human = Some(human_id);
                        self.human_model = Some(person_model);
                    } else {
                        env.release_human(human_id);
                        env.release_model(person_model);
                    }
                }
            } else {
                let driver_name = format!("racing_driver{}", index);
                env.set_model_name(person_model, &driver_name);
                env.set_model_on(person_model, true);
                env.debustize_frame(person_model);
                env.no_shadow_frame(person_model);
                if let Some(car_id) = self.car {
                    env.link_model_to_car(person_model, car_id);
                    let seat_pos = env.car_seat0_pos(car_id);
                    env.set_model_pos(person_model, seat_pos);
                    env.car_set_driver(car_id, true);
                    env.car_set_seat_mass(car_id, 0, 10.0);
                }
                env.set_model_dir(person_model, Vec3::new(0.0, 0.0, 1.0), 0.0);
                env.update_model(person_model);
                if let Some(anim) = anim_set {
                    env.set_model_animation(person_model, anim, 0, 1.0, 0);
                    env.tick_model(person_model, 100);
                    env.stop_model_animation(person_model, 0);
                }
                self.human_model = Some(person_model);
                if let Some(car_id) = self.car {
                    let is_formula = env.car_is_formula(car_id);
                    env.add_driver_man(person_model, car_id, 0, is_formula);
                }
                self.create_driver(true, env);
                if let Some(drv) = self.driver.as_mut() {
                    drv.next_node = 0;
                }
            }
        } else {
            if let Some(human_id) = person {
                env.release_human(human_id);
            }
            env.release_model(person_model);
            self.human_model = None;
            self.human = None;
        }
    }

    // ------------------------------------------------------------------------
    // 6. `C_opponent::CreateDriver` — RVA `0x14fc00`, VA `0x54fc00` (`racing.cpp:754`)
    // ------------------------------------------------------------------------

    /// Creates the racing AI driver, configures difficulty power coefficients, and
    /// builds its racing path (`Game.exe` `0x54fc00`).
    pub fn create_driver<E: RaceOpponentEnv>(&mut self, at_start: bool, env: &mut E) {
        if let Some(car_id) = self.car {
            let (power, hidden_power) = env.power_coeff_by_difficulty();
            self.driver = Some(RaceDriverState {
                car: Some(car_id),
                end_speed: 1000.0,
                mode: DRIVER_MODE_RACE,
                power_coeff: power,
                hidden_power_coeff: hidden_power,
                ..RaceDriverState::default()
            });
            let circuit = env.circuit(self.car_id);
            self.create_driver_path(at_start, &circuit);
        }
    }

    // ------------------------------------------------------------------------
    // 7. `C_opponent::Recover` — RVA `0x14fcd0`, VA `0x54fcd0` (`racing.cpp:771`)
    // ------------------------------------------------------------------------

    /// Computes a safe recovery position and heading on the circuit between the
    /// left and right boundaries and initiates recovery (`Game.exe` `0x54fcd0`).
    pub fn recover<E: RaceOpponentEnv>(&mut self, env: &mut E) {
        let Some(car_id) = self.car else {
            return;
        };
        if self.recover_step != RECOVER_DONE || env.race_state() != RACE_STATE_RUN || self.finished
        {
            return;
        }
        let circuit = env.circuit(self.car_id);
        let Some(gate_idx) = self.gate else {
            return;
        };
        if gate_idx >= circuit.gates.len()
            || circuit.left_path.len() < 2
            || circuit.right_path.len() < circuit.left_path.len()
        {
            return;
        }
        let cur_gate = circuit.gates[gate_idx];
        if cur_gate.prev_index >= circuit.gates.len() {
            return;
        }
        let prev_gate = circuit.gates[cur_gate.prev_index];
        let Some(car_nav) = env.car_nav_state(car_id) else {
            return;
        };

        let progress_rem = if self.gate_progress.is_finite() {
            1.0 - self.gate_progress
        } else {
            1.0
        };

        let a = Vec2::new(cur_gate.node_pos.x, cur_gate.node_pos.z);
        let d1 = prev_gate.node_pos.sub(cur_gate.node_pos);
        let p1 = Vec2::new(d1.x, d1.z).scale(progress_rem).add(a);

        let b = Vec2::new(cur_gate.side_node_pos.x, cur_gate.side_node_pos.z);
        let d2 = prev_gate.side_node_pos.sub(cur_gate.side_node_pos);
        let p2 = Vec2::new(d2.x, d2.z).scale(progress_rem).add(b);

        let left_len = circuit.left_path.len();
        let s = Vec2::new(prev_gate.side_node_pos.x, prev_gate.side_node_pos.z);
        let t_dir = Vec2::new(
            prev_gate.node_pos.x - prev_gate.side_node_pos.x,
            prev_gate.node_pos.z - prev_gate.side_node_pos.z,
        );

        let mut prev = circuit.left_path[0];
        let mut i = 1usize;
        while i < left_len {
            let cur = circuit.left_path[i];
            let q = Vec2::new(prev.x, prev.z);
            let r = Vec2::new(cur.x, cur.z);
            if prusecik_usecek(q, r.sub(q), s, t_dir, 0.0, 1.0, 0.0, 1.0).is_some() {
                break;
            }
            prev = cur;
            i += 1;
        }

        let p_span = p2.sub(p1);
        prev = circuit.left_path[i - 1];
        while i < left_len {
            let cur = circuit.left_path[i];
            let q = Vec2::new(prev.x, prev.z);
            let r = Vec2::new(cur.x, cur.z);
            if let Some(hit) = prusecik_usecek(q, r.sub(q), p1, p_span, 0.0, 1.0, -1.0, 2.0) {
                let prev_b = circuit.right_path[i - 1];
                let cur_b = circuit.right_path[i];
                let y = Vec2::new(prev_b.x, prev_b.z);
                let z = Vec2::new(cur_b.x, cur_b.z);
                let mut hit_b = hit;
                hit_b.intersection(y, z.sub(y), p1, p_span);
                let pos = Vec3::new(
                    (hit_b.x - hit.x) * 0.5 + hit.x,
                    car_nav.pos.y,
                    (hit_b.y - hit.y) * 0.5 + hit.y,
                );
                let dir = Vec3::new(r.x - q.x, car_nav.dir.y, r.y - q.y);
                self.do_recover(pos, dir, env);
                if let Some(drv) = self.driver.as_mut() {
                    drv.next_node = i as u32;
                }
                return;
            }
            prev = cur;
            i += 1;
        }

        // Wrap-around segment from last left-path node back to node 0.
        let first = circuit.left_path[0];
        let q = Vec2::new(prev.x, prev.z);
        let r = Vec2::new(first.x, first.z);
        if let Some(hit) = prusecik_usecek(q, r.sub(q), p1, p_span, 0.0, 1.0, -1.0, 2.0) {
            let prev_b = circuit.right_path[i - 1];
            let first_b = circuit.right_path[0];
            let y = Vec2::new(prev_b.x, prev_b.z);
            let z = Vec2::new(first_b.x, first_b.z);
            let mut hit_b = hit;
            hit_b.intersection(y, z.sub(y), p1, p_span);
            let pos = Vec3::new(
                (hit_b.x - hit.x) * 0.5 + hit.x,
                car_nav.pos.y,
                (hit_b.y - hit.y) * 0.5 + hit.y,
            );
            let dir = Vec3::new(r.x - q.x, car_nav.dir.y, r.y - q.y);
            self.do_recover(pos, dir, env);
            if let Some(drv) = self.driver.as_mut() {
                drv.next_node = i as u32;
            }
        }
    }

    // ------------------------------------------------------------------------
    // 8. `C_opponent::DoRecover` — RVA `0x150690`, VA `0x550690` (`racing.cpp:849`)
    // ------------------------------------------------------------------------

    /// Teleports and resets the car into ghosted recovery state (`Game.exe` `0x550690`).
    pub fn do_recover<E: RaceOpponentEnv>(&mut self, pos: Vec3, dir: Vec3, env: &mut E) {
        if let Some(car_id) = self.car {
            env.car_deactivate(car_id, 0);
            env.car_set_frame_pos_dir(car_id, pos, dir);
            env.car_set_pos_dir(car_id, pos, dir);
            env.car_reset(car_id, 0.0, false);
            env.car_repair_position(car_id, false);
            env.car_inc_locks(car_id);
            env.car_set_invisible(car_id, true);
            env.car_set_dynamic_colls_off(car_id, true);
            env.car_set_transparency(car_id, 0.2);
            self.recover_timer.set(1000);
            self.recover_step = 0;
        }
        if self.car.is_some() && env.camera_car() == self.car {
            env.set_camera_car(self.car);
        }
    }

    // ------------------------------------------------------------------------
    // 9. `C_opponent::TickRecover` — RVA `0x1507c0`, VA `0x5507c0` (`racing.cpp:872`)
    // ------------------------------------------------------------------------

    /// Advances the recovery countdown timer, fades opacity from 0.2 to 1.0, and
    /// restores collisions and controls at `RACE_START_DONE` (`Game.exe` `0x5507c0`).
    pub fn tick_recover<E: RaceOpponentEnv>(&mut self, time: u32, env: &mut E) {
        if self.recover_timer.tick(time) {
            if self.is_player {
                env.indicator_race_set_start_flag(self.recover_step);
            }
            self.recover_step = self.recover_step.saturating_add(1);
            if self.recover_step == RACE_START_DONE {
                if let Some(car_id) = self.car {
                    env.car_set_invisible(car_id, false);
                    env.car_set_dynamic_colls_off(car_id, false);
                    env.car_set_transparency(car_id, 1.0);
                    env.car_dec_locks(car_id);
                    self.recover_step = RECOVER_DONE;
                }
            } else {
                self.recover_timer.set(1000);
            }
        }
        let elapsed_ms = (self.recover_step as u32)
            .saturating_mul(1000)
            .saturating_add(self.recover_timer.time());
        let t = elapsed_ms as f32 / 4000.0;
        let alpha = (t * 0.8 + 0.2).clamp(0.2, 1.0);
        if let Some(car_id) = self.car {
            env.car_set_transparency(car_id, alpha);
        }
    }

    // ------------------------------------------------------------------------
    // 10. `C_opponent::CreateDriverPath` — RVA `0x1508f0`, VA `0x5508f0` (`racing.cpp:904`)
    // ------------------------------------------------------------------------

    /// Builds `driver.path` from the circuit's optimal-path segments and left/right
    /// track bounds, blending from the start lane into the racing line (`Game.exe` `0x5508f0`).
    pub fn create_driver_path(&mut self, at_start: bool, circuit: &CircuitGeometry) {
        let Some(drv) = self.driver.as_mut() else {
            return;
        };
        drv.path.clear();

        let pa = &circuit.left_path;
        let pb = &circuit.right_path;
        let segs = &circuit.osegments;
        if pa.is_empty() || pb.len() < pa.len() || segs.is_empty() || pa.len() > MAX_PATH_NODES {
            return;
        }
        if drv.path.try_reserve(pa.len()).is_err() {
            return;
        }

        let half = (circuit.gates.len() / 2) as u32;
        let gate_number = self
            .gate
            .and_then(|idx| circuit.gates.get(idx))
            .map_or(0, |g| g.number);
        let track_pos = if self.track_pos.is_finite() {
            self.track_pos
        } else {
            0.5
        };
        let start_lane_f = (self.start_lane_length as u32) as f32;
        let blend_end_f = (self.start_lane_length.wrapping_add(500) as u32) as f32;

        let mut last_pos = Vec3::ZERO;
        let mut total = 0.0_f32;
        let mut seg_i: usize = 0;
        let mut j: usize = 0;

        for i in 0..pa.len() {
            let mut prev_pos = Vec3::ZERO;
            let mut prev_width = 0.0_f32;
            let mut first = false;

            if j == 0 {
                first = true;
                let p = if seg_i == 0 {
                    segs.len() - 1
                } else {
                    seg_i - 1
                };
                let ps = &segs[p];
                let ps_last = (ps.count as usize).saturating_sub(1).min(9);
                prev_pos = ps.pos[ps_last];
                prev_width = ps.width[ps_last];
            }

            let seg = &segs[seg_i % segs.len()];
            let j_clamped = j.min(9);
            let mut cur_width = seg.width[j_clamped];
            let mut cur_pos = seg.pos[j_clamped];
            j += 1;
            let seg_steps = (seg.count as usize).saturating_sub(1);
            if seg_steps == 0 || j >= seg_steps {
                seg_i = (seg_i + 1) % segs.len();
                j = 0;
            }

            if first {
                cur_pos = prev_pos.sub(cur_pos).scale(0.5).add(cur_pos);
                cur_width = (prev_width - cur_width) * 0.5 + cur_width;
            }

            let mut node = CarNode::default();
            if at_start && (i == 0 || i == pa.len() - 1) {
                let mut pos0 = pa[i].add(pb[i].sub(pa[i]).scale(track_pos));
                pos0.y = cur_pos.y;
                node.pos[0] = pos0;
            } else if self.lap <= 1 && gate_number < half && start_lane_f > total {
                let mut pos0 = pa[i].add(pb[i].sub(pa[i]).scale(track_pos));
                pos0.y = cur_pos.y;
                node.pos[0] = pos0;
                total += node.pos[0].sub(last_pos).square();
            } else if self.lap <= 1 && gate_number < half && blend_end_f > total {
                let k = (total - start_lane_f) / 500.0;
                let mid = pa[i].add(pb[i].sub(pa[i]).scale(track_pos));
                let mut pos0 = cur_pos.sub(mid).scale(k).add(mid);
                pos0.y = cur_pos.y;
                node.pos[0] = pos0;
                total += node.pos[0].sub(last_pos).square();
            } else {
                node.pos[0] = cur_pos;
            }

            node.speed = cur_width;
            if i != 0 {
                node.distance[0] = last_pos.sub(node.pos[0]).magnitude();
            }
            last_pos = node.pos[0];
            node.pos[1] = pa[i];
            node.pos[2] = pb[i];
            node.cur_lane = 0;
            node.num_lanes = 1;
            node.num_type2 = 1;
            node.reach_radius = 3.0;
            node.priority = false;
            drv.path.push(node);
        }

        if !drv.path.is_empty() {
            drv.path[0].distance[0] = last_pos.sub(drv.path[0].pos[0]).magnitude();
            if drv.next_node as usize >= drv.path.len() {
                drv.next_node = 0;
            }
        }
    }

    // ------------------------------------------------------------------------
    // 11. `C_opponent::GetRacePoints(void)` — RVA `0x151670`, VA `0x551670` (`racing.cpp:1012`)
    // ------------------------------------------------------------------------

    /// Championship points earned by this opponent (0 if dead or outside top 8)
    /// (`Game.exe` `0x551670`).
    pub fn get_race_points(&self) -> u32 {
        if self.dead {
            return 0;
        }
        match self.id {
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

    // ------------------------------------------------------------------------
    // 12. `C_opponent::GetRacePoints(unsigned int)` — RVA `0x1516e0`, VA `0x5516e0` (`racing.cpp:1032`)
    // ------------------------------------------------------------------------

    /// Championship points table by finishing place 1..=8 (`Game.exe` `0x5516e0`).
    pub fn get_race_points_for_place(place: u32) -> u32 {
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

    // ------------------------------------------------------------------------
    // 13. `C_opponent::SetDeath` — RVA `0x151750`, VA `0x551750` (`racing.cpp:1049`)
    // ------------------------------------------------------------------------

    /// Marks the opponent dead/DNF if not already finished, assigns the last
    /// non-dead place, resorts standings, and flashes the DNF banner (`Game.exe` `0x551750`).
    pub fn set_death<E: RaceOpponentEnv>(&mut self, dead: bool, env: &mut E) {
        if self.finished {
            return;
        }
        self.dead = dead;
        if !dead {
            return;
        }
        self.finished = true;
        let standings = env.racer_standings();
        let mut place = 0u32;
        for idx in (0..standings.len()).rev() {
            if !standings[idx].dead || standings[idx].is_self {
                place = (idx + 1) as u32;
                break;
            }
        }
        self.id = place as i32;
        env.sort_opponents_by_pos();
        let dnf_text = env.get_text(RACING_TEXT_DNF);
        let text = truncate_c_text(&format!("{} {} {}", place, self.name_str(), dnf_text), 39);
        let human_finished = self.is_player || env.is_human_opponent_finished();
        if !human_finished {
            env.indicator_race_flash_text(&text, 2.0);
        }
        self.race_time = 0;
    }

    // ------------------------------------------------------------------------
    // 14. `C_opponent::PlayDeath` — RVA `0x153240`, VA `0x553240` (`racing.cpp:1843`)
    // ------------------------------------------------------------------------

    /// Kills the seated human actor via `HitInCar` and advances the death animation
    /// to completion (`Game.exe` `0x553240`).
    pub fn play_death<E: RaceOpponentEnv>(&mut self, env: &mut E) {
        if let Some(human_id) = self.human {
            let energy = env.human_get_property(human_id, HUMAN_PROPERTY_ENERGY);
            let damage = if energy.is_finite() {
                energy + 1.0
            } else {
                1.0
            };
            env.human_hit_in_car(
                human_id,
                HIT_IN_CAR,
                Vec3::ZERO,
                Vec3::ZERO,
                Vec3::ZERO,
                damage,
                HIT_PART_BODY,
            );
            let (_anim_time, length) = env.human_get_active_anim_time(human_id);
            env.human_tick_anim_machine(human_id, length);
            env.human_tick_frame(human_id, length);
        }
    }

    // ------------------------------------------------------------------------
    // 15. `C_opponent::Tick` — RVA `0x153310`, VA `0x553310` (`racing.cpp:1860`)
    // ------------------------------------------------------------------------

    /// Per-frame race opponent update: refuels car, runs overtaking and AI driver,
    /// checks car usability/stuck timers, and steps recovery (`Game.exe` `0x553310`).
    pub fn tick<E: RaceOpponentEnv>(&mut self, time: u32, env: &mut E) {
        if let Some(car_id) = self.car {
            env.car_refill_fuel(car_id);
        }
        if self.driver.is_some() {
            self.tick_objizdecka(time, env);
            if let Some(drv) = self.driver.as_mut() {
                env.tick_driver(drv, time);
            }
            if let Some(car_id) = self.car {
                if !env.car_is_usable(car_id, 1) {
                    self.driver = None;
                    self.set_death(true, env);
                    self.play_death(env);
                }
            }
            if let Some(car_id) = self.car {
                if !env.car_is_usable(car_id, 2) {
                    self.unusable_timer = self.unusable_timer.saturating_add(time);
                } else {
                    self.unusable_timer = 0;
                }
                if self.unusable_timer > 5000 {
                    self.unusable_timer = 0;
                    if !env.car_is_rendered(car_id) {
                        env.car_repair_position(car_id, false);
                    }
                }
            }
            if self.recover_step == RECOVER_DONE {
                if let Some(moving_time) = self.driver.as_ref().map(|d| d.moving_time) {
                    if moving_time > 15_000 {
                        self.recover(env);
                        if let Some(drv) = self.driver.as_mut() {
                            drv.moving_time = 0;
                        }
                    }
                }
                if let Some(car_id) = self.car {
                    if let Some(nav) = env.car_nav_state(car_id) {
                        let d = nav.pos.sub(self.start_pos);
                        if d.square() > 1.0 {
                            self.start_pos = nav.pos;
                            self.still_timer = 0;
                        } else {
                            self.still_timer = self.still_timer.saturating_add(time);
                            if self.still_timer > 15_000 {
                                self.recover(env);
                                self.still_timer = 0;
                            }
                        }
                    }
                }
            }
        }
        if self.recover_step != RECOVER_DONE {
            self.tick_recover(time, env);
        }
    }

    // ------------------------------------------------------------------------
    // 16. `C_opponent::TickObjizdecka` — RVA `0x1534b0`, VA `0x5534b0` (`racing.cpp:1918`)
    // ------------------------------------------------------------------------

    /// Per-frame overtaking state machine ("objizdecka") that monitors blocking
    /// cars, triggers `Ojed`, and cleans up temporary waypoints (`Game.exe` `0x5534b0`).
    pub fn tick_objizdecka<E: RaceOpponentEnv>(&mut self, _time: u32, env: &mut E) {
        let (Some(car_id), Some(drv_blocking), drv_flags) = (
            self.car,
            self.driver.as_ref().map(|d| d.blocking_car),
            self.driver.as_ref().map_or(0, |d| d.flags),
        ) else {
            return;
        };

        if let Some(blocker) = drv_blocking {
            if let Some(blocker_nav) = env.car_nav_state(blocker) {
                if blocker_nav.actor_type == ACTOR_CAR {
                    if let Some(cur_ojed) = self.ojed_car {
                        if let (Some(ojed_nav), Some(my_nav)) =
                            (env.car_nav_state(cur_ojed), env.car_nav_state(car_id))
                        {
                            let d1 = my_nav.pos.sub(ojed_nav.pos);
                            let d2 = blocker_nav.pos.sub(ojed_nav.pos);
                            if d2.square() <= d1.square() {
                                self.ojed_car = Some(blocker);
                                if let Some(drv) = self.driver.as_mut() {
                                    drv.ignored_target = Some(blocker);
                                }
                            }
                        }
                    } else {
                        self.ojed_car = Some(blocker);
                        if let Some(drv) = self.driver.as_mut() {
                            drv.ignored_target = Some(blocker);
                        }
                    }
                }
            }
        }

        if (drv_flags & DRIVER_FLAGS_INSERTED_NODE) != 0 {
            return;
        }

        match self.ojed_state {
            OJED_NONE => {
                if self.recreate_path {
                    let circuit = env.circuit(self.car_id);
                    self.create_driver_path(self.starting, &circuit);
                    self.recreate_path = false;
                }
                let blocking = self.driver.as_ref().and_then(|d| d.blocking_car);
                if let Some(blocker) = blocking {
                    let (Some(my_nav), Some(blocker_nav)) =
                        (env.car_nav_state(car_id), env.car_nav_state(blocker))
                    else {
                        return;
                    };
                    if blocker_nav.actor_type == ACTOR_CAR {
                        let dist = my_nav.pos.sub(blocker_nav.pos).magnitude();
                        let speed = my_nav.velocity.sub(blocker_nav.velocity).magnitude();
                        if speed == 0.0 || !speed.is_finite() || !dist.is_finite() {
                            return;
                        }
                        if dist / speed < 2.7 {
                            let path_len = self.driver.as_ref().map_or(0, |d| d.path.len());
                            if path_len == 0 {
                                return;
                            }
                            if let Some(drv) = self.driver.as_mut() {
                                if drv.next_node as usize >= path_len {
                                    drv.next_node = 0;
                                }
                                if drv.next_node == u32::MAX {
                                    drv.next_node = (path_len - 1) as u32;
                                }
                                self.ojed_skipped = 0;
                                self.ojed_route = drv.next_node;
                                self.ojed_test_node = drv.next_node;
                            }
                            self.ojed(blocker, env);
                            let d = blocker_nav.pos.sub(my_nav.pos);
                            self.ojed_dist_sq = d.square();
                        }
                    }
                }
            }
            OJED_BEHIND_LEFT | OJED_BEHIND_RIGHT | OJED_FRONT_LEFT | OJED_FRONT_RIGHT
            | OJED_LEFT_REAR | OJED_RIGHT_REAR | OJED_LEFT_FRONT | OJED_RIGHT_FRONT => {
                let route_idx = self.ojed_route as usize;
                if let Some(drv) = self.driver.as_mut() {
                    if route_idx.saturating_add(2) <= drv.path.len() {
                        drv.path.drain(route_idx..route_idx + 2);
                    }
                }
                let prev = self.get_prev_driver_route_from(self.ojed_route) as usize;
                if let Some(drv) = self.driver.as_mut() {
                    if route_idx < drv.path.len() && prev < drv.path.len() {
                        let dist = drv.path[route_idx].pos[0]
                            .sub(drv.path[prev].pos[0])
                            .magnitude();
                        drv.path[route_idx].distance[0] = dist;
                    }
                }
                if self.recreate_path {
                    let circuit = env.circuit(self.car_id);
                    self.create_driver_path(self.starting, &circuit);
                    self.recreate_path = false;
                }
                let next_node = self.driver.as_ref().map_or(0, |d| d.next_node);
                if next_node > self.ojed_route.saturating_add(1) {
                    self.end_ojed(env);
                    return;
                }
                if let Some(drv) = self.driver.as_mut() {
                    drv.next_node = self.ojed_route;
                }
                let blocking = self.driver.as_ref().and_then(|d| d.blocking_car);
                if blocking.is_none() {
                    if let (Some(ojed_car), Some(my_nav)) =
                        (self.ojed_car, env.car_nav_state(car_id))
                    {
                        if let Some(ojed_nav) = env.car_nav_state(ojed_car) {
                            let d = ojed_nav.pos.sub(my_nav.pos);
                            if d.square() > 16.0
                                && self.ojed_steps == 0
                                && ojed_nav.speed * 1.2 > my_nav.speed
                            {
                                self.end_ojed(env);
                                return;
                            }
                        }
                    }
                }
                if let Some(ojed_car) = self.ojed_car {
                    self.ojed(ojed_car, env);
                }
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------------
    // 17. `C_opponent::EndOjed` — RVA `0x153b70`, VA `0x553b70` (`racing.cpp:2017`)
    // ------------------------------------------------------------------------

    /// Exits an overtaking maneuver and snaps `driver.next_node` back to the best
    /// waypoint on the primary racing path (`Game.exe` `0x553b70`).
    pub fn end_ojed<E: RaceOpponentEnv>(&mut self, env: &E) {
        self.ojed_state = OJED_NONE;
        self.ojed_car = None;
        let (Some(car_id), Some(path_len)) = (self.car, self.driver.as_ref().map(|d| d.path.len()))
        else {
            if let Some(drv) = self.driver.as_mut() {
                drv.next_node = self.ojed_route;
                drv.follow_path = true;
                drv.ignored_target = None;
            }
            return;
        };
        if path_len == 0 {
            if let Some(drv) = self.driver.as_mut() {
                drv.next_node = 0;
                drv.follow_path = true;
                drv.ignored_target = None;
            }
            return;
        }

        let start_node = if (self.ojed_route as usize) < path_len {
            self.ojed_route
        } else {
            0
        };
        if let Some(drv) = self.driver.as_mut() {
            drv.next_node = start_node;
            drv.follow_path = true;
            drv.ignored_target = None;
        }

        let ai_pos = env
            .car_nav_state(car_id)
            .map_or(Vec3::ZERO, |n| n.ai_pos_front);
        let mut best = self.driver.as_ref().map_or(f32::MAX, |d| {
            d.path[start_node as usize].pos[0].sub(ai_pos).square()
        });
        let mut best_node = start_node;
        let mut node = self.get_prev_driver_route();

        for _ in 0..self.ojed_skipped {
            let idx = node as usize;
            if let Some(drv) = self.driver.as_ref() {
                if idx < drv.path.len() {
                    let dist = drv.path[idx].pos[0].sub(ai_pos).square();
                    if dist < best {
                        best = dist;
                        best_node = node;
                    }
                }
            }
            node = self.get_prev_driver_route_from(node);
        }

        if let Some(drv) = self.driver.as_mut() {
            drv.next_node = best_node;
        }
        let next = self.get_next_driver_route();
        if let Some(drv) = self.driver.as_mut() {
            let cur_idx = drv.next_node as usize;
            let next_idx = next as usize;
            if cur_idx < drv.path.len() && next_idx < drv.path.len() {
                let dir = drv.path[cur_idx].pos[0].sub(drv.path[next_idx].pos[0]);
                if dir.dot(drv.path[cur_idx].pos[0].sub(ai_pos)) > 0.0 {
                    drv.next_node = next;
                }
            }
        }
    }

    // ------------------------------------------------------------------------
    // 18. `C_opponent::ObjzTestNodeValidCars` — RVA `0x153d50`, VA `0x553d50` (`racing.cpp:2045`)
    // ------------------------------------------------------------------------

    /// Marks the active `ojed_state` invalid if `node.pos[0]` falls inside the
    /// expanded local bounding box of any other car actor (`Game.exe` `0x553d50`).
    pub fn objz_test_node_valid_cars(
        &mut self,
        node: &CarNode,
        my_car_width: f32,
        global_actors: &[ActorCarObstacle],
    ) {
        let margin = if my_car_width.is_finite() {
            my_car_width * 1.2
        } else {
            0.0
        };
        for actor in global_actors {
            if actor.actor_type == ACTOR_CAR
                && Some(actor.id) != self.car
                && Some(actor.id) != self.ojed_car
            {
                let (inv, _ok) = actor.frame_matrix.inverse();
                let p = node.pos[0].transform(&inv);
                let bbox = actor.hr_bbox;
                if bbox.min.x - margin < p.x
                    && bbox.max.x + margin > p.x
                    && bbox.min.z - margin < p.z
                    && bbox.max.z + margin > p.z
                {
                    self.ojed_flags |= self.ojed_state;
                    return;
                }
            }
        }
    }

    // ------------------------------------------------------------------------
    // 19. `C_opponent::ObjzTestNodeValid` — RVA `0x153ec0`, VA `0x553ec0` (`racing.cpp:2070`)
    // ------------------------------------------------------------------------

    /// Marks the active `ojed_state` invalid if the segment from `path[index]` to
    /// `node.pos[0]` crosses the left or right track boundary (`Game.exe` `0x553ec0`).
    pub fn objz_test_node_valid(&mut self, node: &CarNode, index: u32, circuit: &CircuitGeometry) {
        let Some(drv) = self.driver.as_ref() else {
            return;
        };
        let idx = index as usize;
        let prev = self.get_prev_driver_route_from(index) as usize;
        if idx >= drv.path.len()
            || idx >= circuit.left_path.len()
            || prev >= circuit.left_path.len()
            || idx >= circuit.right_path.len()
            || prev >= circuit.right_path.len()
        {
            return;
        }

        let base = drv.path[idx].pos[0];
        let pos = Vec2::new(base.x, base.z);
        let rel = Vec2::new(node.pos[0].x - base.x, node.pos[0].z - base.z);
        let a1 = circuit.left_path[idx];
        let a2 = circuit.left_path[prev];
        let b1 = circuit.right_path[idx];
        let b2 = circuit.right_path[prev];

        let left_hit = prusecik_usecek(
            pos,
            rel,
            Vec2::new(a1.x, a1.z),
            Vec2::new(a2.x - a1.x, a2.z - a1.z),
            -0.1,
            1.1,
            0.0,
            1.0,
        );
        let right_hit = prusecik_usecek(
            pos,
            rel,
            Vec2::new(b1.x, b1.z),
            Vec2::new(b2.x - b1.x, b2.z - b1.z),
            -0.1,
            1.1,
            0.0,
            1.0,
        );
        if left_hit.is_some() || right_hit.is_some() {
            self.ojed_flags |= self.ojed_state;
        }
    }

    // Helper computing world-space nav corners and target overtaking speed.
    fn compute_ojed_nav_corners<E: RaceOpponentEnv>(
        &self,
        other: CarId,
        env: &E,
    ) -> Option<OjedNavCorners> {
        let my_car = self.car?;
        let ojed_car = self.ojed_car?;
        let my_nav = env.car_nav_state(my_car)?;
        let other_nav = env.car_nav_state(other)?;
        let ojed_nav = env.car_nav_state(ojed_car)?;
        let drv = self.driver.as_ref()?;
        let route_idx = self.ojed_route as usize;
        if route_idx >= drv.path.len() {
            return None;
        }
        let prev_idx = self.get_prev_driver_route_from(self.ojed_route) as usize;
        if prev_idx >= drv.path.len() {
            return None;
        }
        let prev_pos = drv.path[prev_idx].pos[0];
        let width = other_nav.speed.max(drv.path[route_idx].speed);
        let margin = my_nav.vehicle_size_2.x + 0.3;
        let (lp1, lp2, lp3, lp4) = ojed_nav.navigation_points(margin);
        let mat = &ojed_nav.frame_matrix;
        Some(OjedNavCorners {
            my_nav,
            other_nav,
            p1: lp1.transform(mat),
            p2: lp2.transform(mat),
            p3: lp3.transform(mat),
            p4: lp4.transform(mat),
            prev_pos,
            width,
        })
    }

    // ------------------------------------------------------------------------
    // 20. `C_opponent::OjedMeZePredu` — RVA `0x154050`, VA `0x554050` (`racing.cpp:2090`)
    // ------------------------------------------------------------------------

    /// Plans an overtaking path passing an oncoming car from the front
    /// (`OJED_FRONT_LEFT` or `OJED_FRONT_RIGHT`) (`Game.exe` `0x554050`).
    pub fn ojed_me_ze_predu<E: RaceOpponentEnv>(&mut self, other: CarId, env: &E) {
        let Some(c) = self.compute_ojed_nav_corners(other, env) else {
            self.end_ojed(env);
            return;
        };
        if (self.ojed_flags & OJED_FRONT_LEFT) != 0 && (self.ojed_flags & OJED_FRONT_RIGHT) != 0 {
            self.end_ojed(env);
            return;
        }
        let me = Vec2::new(c.my_nav.pos.x, c.my_nav.pos.z);
        let pos = Vec2::new(c.other_nav.pos.x, c.other_nav.pos.z);
        let dir = Vec2::new(c.other_nav.dir.x, c.other_nav.dir.z);
        if (me.distance_to_line(pos, dir) > 0.0 && (self.ojed_flags & OJED_FRONT_LEFT) == 0)
            || (self.ojed_flags & OJED_FRONT_RIGHT) != 0
        {
            self.ojed_state = OJED_FRONT_LEFT;
            let mut n1 = CarNode::default();
            let mut n2 = CarNode::default();
            self.fill_objz_node(c.p1, c.width, c.prev_pos, &mut n1);
            self.fill_objz_node(c.p3, c.width, c.p1, &mut n2);
            self.ojed_node1 = n1;
            self.ojed_node2 = n2;
        } else {
            self.ojed_state = OJED_FRONT_RIGHT;
            let mut n1 = CarNode::default();
            let mut n2 = CarNode::default();
            self.fill_objz_node(c.p2, c.width, c.prev_pos, &mut n1);
            self.fill_objz_node(c.p4, c.width, c.p2, &mut n2);
            self.ojed_node1 = n1;
            self.ojed_node2 = n2;
        }
    }

    // ------------------------------------------------------------------------
    // 21. `C_opponent::OjedMeZleva` — RVA `0x154360`, VA `0x554360` (`racing.cpp:2123`)
    // ------------------------------------------------------------------------

    /// Plans an overtaking path around a car approached from its left flank
    /// (`OJED_LEFT_REAR` or `OJED_LEFT_FRONT`) (`Game.exe` `0x554360`).
    pub fn ojed_me_zleva<E: RaceOpponentEnv>(&mut self, other: CarId, env: &E) {
        let Some(c) = self.compute_ojed_nav_corners(other, env) else {
            self.end_ojed(env);
            return;
        };
        if (self.ojed_flags & OJED_LEFT_REAR) != 0 && (self.ojed_flags & OJED_LEFT_FRONT) != 0 {
            self.end_ojed(env);
            return;
        }
        let me = Vec2::new(c.my_nav.pos.x, c.my_nav.pos.z);
        let pos = Vec2::new(c.other_nav.pos.x, c.other_nav.pos.z);
        let dir = Vec2::new(c.other_nav.dir.z, -c.other_nav.dir.x);
        if (me.distance_to_line(pos, dir) < 0.0 && (self.ojed_flags & OJED_LEFT_REAR) == 0)
            || (self.ojed_flags & OJED_LEFT_FRONT) != 0
        {
            self.ojed_state = OJED_LEFT_REAR;
            let mut n1 = CarNode::default();
            let mut n2 = CarNode::default();
            self.fill_objz_node(c.p3, c.width, c.prev_pos, &mut n1);
            self.fill_objz_node(c.p4, c.width, c.p3, &mut n2);
            self.ojed_node1 = n1;
            self.ojed_node2 = n2;
        } else {
            self.ojed_state = OJED_LEFT_FRONT;
            let mut n1 = CarNode::default();
            let mut n2 = CarNode::default();
            self.fill_objz_node(c.p1, c.width, c.prev_pos, &mut n1);
            self.fill_objz_node(c.p2, c.width, c.p1, &mut n2);
            self.ojed_node1 = n1;
            self.ojed_node2 = n2;
        }
    }

    // ------------------------------------------------------------------------
    // 22. `C_opponent::OjedMeZprava` — RVA `0x154680`, VA `0x554680` (`racing.cpp:2156`)
    // ------------------------------------------------------------------------

    /// Plans an overtaking path around a car approached from its right flank
    /// (`OJED_RIGHT_FRONT` or `OJED_RIGHT_REAR`) (`Game.exe` `0x554680`).
    pub fn ojed_me_zprava<E: RaceOpponentEnv>(&mut self, other: CarId, env: &E) {
        let Some(c) = self.compute_ojed_nav_corners(other, env) else {
            self.end_ojed(env);
            return;
        };
        if (self.ojed_flags & OJED_RIGHT_FRONT) != 0 && (self.ojed_flags & OJED_RIGHT_REAR) != 0 {
            self.end_ojed(env);
            return;
        }
        let me = Vec2::new(c.my_nav.pos.x, c.my_nav.pos.z);
        let pos = Vec2::new(c.other_nav.pos.x, c.other_nav.pos.z);
        let dir = Vec2::new(c.other_nav.dir.z, -c.other_nav.dir.x);
        if (me.distance_to_line(pos, dir) > 0.0 && (self.ojed_flags & OJED_RIGHT_FRONT) == 0)
            || (self.ojed_flags & OJED_RIGHT_REAR) != 0
        {
            self.ojed_state = OJED_RIGHT_FRONT;
            let mut n1 = CarNode::default();
            let mut n2 = CarNode::default();
            self.fill_objz_node(c.p2, c.width, c.prev_pos, &mut n1);
            self.fill_objz_node(c.p1, c.width, c.p2, &mut n2);
            self.ojed_node1 = n1;
            self.ojed_node2 = n2;
        } else {
            self.ojed_state = OJED_RIGHT_REAR;
            let mut n1 = CarNode::default();
            let mut n2 = CarNode::default();
            self.fill_objz_node(c.p4, c.width, c.prev_pos, &mut n1);
            self.fill_objz_node(c.p3, c.width, c.p4, &mut n2);
            self.ojed_node1 = n1;
            self.ojed_node2 = n2;
        }
    }

    // ------------------------------------------------------------------------
    // 23. `C_opponent::OjedMeZeZadu` — RVA `0x1549a0`, VA `0x5549a0` (`racing.cpp:2189`)
    // ------------------------------------------------------------------------

    /// Plans an overtaking path around a car approached from behind
    /// (`OJED_BEHIND_RIGHT` or `OJED_BEHIND_LEFT`) (`Game.exe` `0x5549a0`).
    pub fn ojed_me_ze_zadu<E: RaceOpponentEnv>(&mut self, other: CarId, env: &E) {
        let Some(c) = self.compute_ojed_nav_corners(other, env) else {
            self.end_ojed(env);
            return;
        };
        if (self.ojed_flags & OJED_BEHIND_RIGHT) != 0 && (self.ojed_flags & OJED_BEHIND_LEFT) != 0 {
            self.end_ojed(env);
            return;
        }
        let me = Vec2::new(c.my_nav.pos.x, c.my_nav.pos.z);
        let pos = Vec2::new(c.other_nav.pos.x, c.other_nav.pos.z);
        let dir = Vec2::new(c.other_nav.dir.x, c.other_nav.dir.z);
        if (me.distance_to_line(pos, dir) < 0.0 && (self.ojed_flags & OJED_BEHIND_RIGHT) == 0)
            || (self.ojed_flags & OJED_BEHIND_LEFT) != 0
        {
            self.ojed_state = OJED_BEHIND_RIGHT;
            let mut n1 = CarNode::default();
            let mut n2 = CarNode::default();
            self.fill_objz_node(c.p4, c.width, c.prev_pos, &mut n1);
            self.fill_objz_node(c.p2, c.width, c.p4, &mut n2);
            self.ojed_node1 = n1;
            self.ojed_node2 = n2;
        } else {
            self.ojed_state = OJED_BEHIND_LEFT;
            let mut n1 = CarNode::default();
            let mut n2 = CarNode::default();
            self.fill_objz_node(c.p3, c.width, c.prev_pos, &mut n1);
            self.fill_objz_node(c.p1, c.width, c.p3, &mut n2);
            self.ojed_node1 = n1;
            self.ojed_node2 = n2;
        }
    }

    // ------------------------------------------------------------------------
    // 24. `C_opponent::Ojed` — RVA `0x154cc0`, VA `0x554cc0` (`racing.cpp:2222`)
    // ------------------------------------------------------------------------

    /// Selects a valid side-pass maneuver around `other`, validates it against
    /// track boundaries and other cars, and splices the two overtaking waypoints
    /// into `driver.path` (`Game.exe` `0x554cc0`).
    pub fn ojed<E: RaceOpponentEnv>(&mut self, other: CarId, env: &E) {
        self.ojed_flags = OJED_NONE;
        self.ojed_car = Some(other);

        let (Some(my_car), Some(path_len)) = (self.car, self.driver.as_ref().map(|d| d.path.len()))
        else {
            return;
        };
        if path_len == 0 {
            return;
        }
        let circuit = env.circuit(self.car_id);
        let global_actors = env.global_car_obstacles();

        let q1 = PI * 0.25;
        let q3 = PI * 0.75;
        let q5 = PI * 1.25;
        let q7 = PI * 1.75;

        let mut iter_count = 0usize;
        loop {
            iter_count += 1;
            if iter_count > MAX_OJED_ITERATIONS {
                self.end_ojed(env);
                return;
            }
            let (Some(my_nav), Some(ojed_nav)) =
                (env.car_nav_state(my_car), env.car_nav_state(other))
            else {
                self.end_ojed(env);
                return;
            };

            let v_rel = Vec2::new(ojed_nav.pos.x - my_nav.pos.x, ojed_nav.pos.z - my_nav.pos.z);
            let other_dir = Vec2::new(ojed_nav.dir.x, ojed_nav.dir.z);
            let mut angle1 = angle_to_2(other_dir, v_rel);
            if angle1 < 0.0 {
                angle1 += 2.0 * PI;
            }
            let v_dir = Vec2::new(my_nav.dir.x, my_nav.dir.z);
            let mut angle2 = angle_to_2(other_dir, v_dir);
            if angle2 < 0.0 {
                angle2 += 2.0 * PI;
            }

            if angle1 < q1 || angle1 > q7 {
                // Note: `racing.cpp:2239` and `:2245` both test `(q5, q7)`; the first
                // branch terminates via `EndOjed`, leaving the duplicate dead.
                if angle2 > q5 && angle2 < q7 {
                    self.end_ojed(env);
                    return;
                } else if angle2 > q1 && angle2 < q3 {
                    self.ojed_me_zprava(other, env);
                } else {
                    self.ojed_me_ze_zadu(other, env);
                }
            } else if angle1 > q1 && angle1 < q3 {
                if angle2 < q1 || angle2 > q7 {
                    self.ojed_me_ze_zadu(other, env);
                } else if angle2 > q1 && angle2 < q3 {
                    self.ojed_me_zprava(other, env);
                } else if angle2 > q3 && angle2 < q5 {
                    self.ojed_me_ze_predu(other, env);
                } else {
                    self.end_ojed(env);
                    return;
                }
            } else if angle1 > q3 && angle1 < q5 {
                if angle2 < q1 || angle2 > q7 {
                    self.end_ojed(env);
                    return;
                } else if angle2 > q1 && angle2 < q3 {
                    self.ojed_me_zprava(other, env);
                } else if angle2 > q5 && angle2 < q7 {
                    self.ojed_me_zleva(other, env);
                } else {
                    self.ojed_me_ze_predu(other, env);
                }
            } else if angle2 < q1 || angle2 > q7 {
                self.ojed_me_ze_zadu(other, env);
            } else if angle2 > q3 && angle2 < q5 {
                self.ojed_me_ze_predu(other, env);
            } else if angle2 > q1 && angle2 < q3 {
                self.end_ojed(env);
                return;
            } else {
                self.ojed_me_zleva(other, env);
            }

            if self.ojed_state == OJED_NONE {
                return;
            }

            let cur_path_len = self.driver.as_ref().map_or(0, |d| d.path.len());
            if cur_path_len == 0 {
                return;
            }

            let ojed_to_car_sq = ojed_nav.pos.sub(my_nav.pos).square();
            let mut skip_guard = 0usize;
            while skip_guard < cur_path_len {
                let (dot, node_dist2, car_dist2) = {
                    let next_r = self.get_next_driver_route() as usize;
                    let Some(drv) = self.driver.as_ref() else {
                        return;
                    };
                    let cur_idx = (drv.next_node as usize).min(drv.path.len() - 1);
                    let next_idx = next_r.min(drv.path.len() - 1);
                    let cur_pos = drv.path[cur_idx].pos[0];
                    let next_pos = drv.path[next_idx].pos[0];
                    let dot = next_pos
                        .sub(cur_pos)
                        .dot(cur_pos.sub(self.ojed_node2.pos[0]));
                    let node_dist2 = cur_pos.sub(self.ojed_node2.pos[0]).square();
                    let car_dist2 = cur_pos.sub(my_nav.pos).square() - ojed_to_car_sq;
                    (dot, node_dist2, car_dist2)
                };
                if (dot < 0.0 || node_dist2 < 64.0) && car_dist2 < 400.0 {
                    let next_r = self.get_next_driver_route();
                    if let Some(drv) = self.driver.as_mut() {
                        drv.next_node = next_r;
                    }
                    self.ojed_skipped = self.ojed_skipped.saturating_add(1);
                    skip_guard += 1;
                } else {
                    break;
                }
            }

            let mut k = self.ojed_test_node;
            let mut k_guard = 0usize;
            while k_guard < cur_path_len {
                let next_k = self.get_next_driver_route_from(k);
                let Some(drv) = self.driver.as_ref() else {
                    return;
                };
                let ki = (k as usize).min(drv.path.len() - 1);
                let nki = (next_k as usize).min(drv.path.len() - 1);
                let dp = drv.path[nki].pos[0]
                    .sub(drv.path[ki].pos[0])
                    .dot(drv.path[ki].pos[0].sub(self.ojed_node2.pos[0]));
                if dp < 0.0 {
                    k = next_k;
                    k_guard += 1;
                } else {
                    break;
                }
            }

            let mut m = self.ojed_test_node;
            let mut m_guard = 0usize;
            while m_guard < cur_path_len {
                let next_m = self.get_next_driver_route_from(m);
                let Some(drv) = self.driver.as_ref() else {
                    return;
                };
                let mi = (m as usize).min(drv.path.len() - 1);
                let nmi = (next_m as usize).min(drv.path.len() - 1);
                let dp = drv.path[nmi].pos[0]
                    .sub(drv.path[mi].pos[0])
                    .dot(drv.path[mi].pos[0].sub(self.ojed_node1.pos[0]));
                if dp < 0.0 {
                    m = next_m;
                    m_guard += 1;
                } else {
                    break;
                }
            }

            self.ojed_test_node = m;
            let node1 = self.ojed_node1;
            let node2 = self.ojed_node2;
            self.objz_test_node_valid(&node1, m, &circuit);
            self.objz_test_node_valid(&node2, k, &circuit);
            self.objz_test_node_valid_cars(&node1, my_nav.vehicle_size_2.x, &global_actors);
            self.objz_test_node_valid_cars(&node2, my_nav.vehicle_size_2.x, &global_actors);

            if (self.ojed_flags & self.ojed_state) == 0 {
                break;
            }
        }

        let Some(my_nav) = env.car_nav_state(my_car) else {
            return;
        };
        let node1 = self.ojed_node1;
        let node2 = self.ojed_node2;

        let insert_idx = {
            let Some(drv) = self.driver.as_mut() else {
                return;
            };
            if drv.path.len().saturating_add(2) > MAX_PATH_NODES || drv.path.try_reserve(2).is_err()
            {
                return;
            }
            drv.ignored_target = drv.blocking_car;
            let idx = (drv.next_node as usize).min(drv.path.len());
            drv.path.insert(idx, node2);
            drv.path.insert(idx, node1);
            drv.next_node = idx as u32;
            self.ojed_end_node = drv.next_node.saturating_add(2);
            drv.follow_path = false;
            self.ojed_route = drv.next_node;
            let end_idx = self.ojed_end_node as usize;
            if end_idx < drv.path.len() {
                drv.path[end_idx].distance[0] =
                    drv.path[end_idx].pos[0].sub(node2.pos[0]).magnitude();
            }
            idx
        };

        let prev_route = self.get_prev_driver_route_from(self.ojed_route) as usize;
        if let Some(drv) = self.driver.as_mut() {
            if insert_idx < drv.path.len() && prev_route < drv.path.len() {
                drv.path[insert_idx].distance[0] = drv.path[prev_route].pos[0]
                    .sub(drv.path[insert_idx].pos[0])
                    .magnitude();
            }

            let cur_idx = (drv.next_node as usize).min(drv.path.len() - 1);
            let node_pos = drv.path[cur_idx].pos[0];
            let mut dist2 = node_pos.sub(my_nav.ai_pos_front).square();
            let mut to_node = node_pos.sub(my_nav.pos);
            self.ojed_steps = 0;
            let reach = drv.path[cur_idx].reach_radius;
            let reach2 = reach * reach;

            while dist2 < reach2 || to_node.dot(my_nav.velocity) < 0.0 {
                drv.next_node = drv.next_node.wrapping_add(1);
                if drv.next_node as usize >= drv.path.len() {
                    drv.next_node = 0;
                }
                let next_pos = drv.path[drv.next_node as usize].pos[0];
                dist2 = next_pos.sub(my_nav.ai_pos_front).square();
                to_node = next_pos.sub(my_nav.ai_pos_front);
                self.ojed_steps = self.ojed_steps.saturating_add(1);
                if self.ojed_steps == 2 {
                    break;
                }
            }
        }
    }

    // ------------------------------------------------------------------------
    // 25. `C_opponent::FillObjzNode` — RVA `0x155c40`, VA `0x555c40` (`racing.cpp:2356`)
    // ------------------------------------------------------------------------

    /// Populates a temporary overtaking `CarNode` with priority flag and 0.7m reach
    /// radius (`Game.exe` `0x555c40`).
    pub fn fill_objz_node(&self, pos: Vec3, speed: f32, prev_pos: Vec3, node: &mut CarNode) {
        *node = CarNode::default();
        node.pos[0] = pos;
        node.speed = speed;
        node.distance[0] = pos.sub(prev_pos).magnitude();
        node.cur_lane = 0;
        node.num_lanes = 1;
        node.num_type2 = 1;
        node.reach_radius = 0.7;
        node.priority = true;
    }

    // ------------------------------------------------------------------------
    // 26. `C_opponent::GetNextDriverRoute(void)` — RVA `0x155d00`, VA `0x555d00` (`racing.cpp:2370`)
    // ------------------------------------------------------------------------

    /// Returns the next circular path index after `driver.next_node`, or 0 if no
    /// driver/path exists (`Game.exe` `0x555d00`).
    pub fn get_next_driver_route(&self) -> u32 {
        let Some(drv) = self.driver.as_ref() else {
            return 0;
        };
        if drv.path.is_empty() {
            return 0;
        }
        let result = drv.next_node.wrapping_add(1);
        if result as usize >= drv.path.len() {
            0
        } else {
            result
        }
    }

    // ------------------------------------------------------------------------
    // 27. `C_opponent::GetPrevDriverRoute(void)` — RVA `0x155d50`, VA `0x555d50` (`racing.cpp:2383`)
    // ------------------------------------------------------------------------

    /// Returns the previous circular path index before `driver.next_node`, or 0 if
    /// no driver/path exists (`Game.exe` `0x555d50`).
    pub fn get_prev_driver_route(&self) -> u32 {
        let Some(drv) = self.driver.as_ref() else {
            return 0;
        };
        if drv.path.is_empty() {
            return 0;
        }
        let result = drv.next_node.wrapping_sub(1);
        if result == u32::MAX {
            (drv.path.len() - 1) as u32
        } else {
            result
        }
    }

    // ------------------------------------------------------------------------
    // 28. `C_opponent::GetNextDriverRoute(unsigned int)` — RVA `0x155da0`, VA `0x555da0` (`racing.cpp:2396`)
    // ------------------------------------------------------------------------

    /// Returns the next circular path index after `index` (or `index` if no driver)
    /// (`Game.exe` `0x555da0`).
    pub fn get_next_driver_route_from(&self, index: u32) -> u32 {
        let Some(drv) = self.driver.as_ref() else {
            return index;
        };
        if drv.path.is_empty() {
            return 0;
        }
        let result = index.wrapping_add(1);
        if result as usize >= drv.path.len() {
            0
        } else {
            result
        }
    }

    // ------------------------------------------------------------------------
    // 29. `C_opponent::GetPrevDriverRoute(unsigned int)` — RVA `0x155df0`, VA `0x555df0` (`racing.cpp:2409`)
    // ------------------------------------------------------------------------

    /// Returns the previous circular path index before `index` (or `index` if no driver)
    /// (`Game.exe` `0x555df0`).
    pub fn get_prev_driver_route_from(&self, index: u32) -> u32 {
        let Some(drv) = self.driver.as_ref() else {
            return index;
        };
        if drv.path.is_empty() {
            return 0;
        }
        let result = index.wrapping_sub(1);
        if result == u32::MAX {
            (drv.path.len() - 1) as u32
        } else {
            result
        }
    }

    // ------------------------------------------------------------------------
    // 30. `C_opponent::Finish` — RVA `0x1564e0`, VA `0x5564e0` (`racing.cpp:2568`)
    // ------------------------------------------------------------------------

    /// Marks the opponent finished at `place` and `time`, updates championship
    /// standings when in a championship race, and flashes the finish text
    /// (`Game.exe` `0x5564e0`).
    pub fn finish<E: RaceOpponentEnv>(&mut self, place: u32, time: u32, env: &mut E) {
        self.finished = true;
        self.id = place as i32;
        self.race_time = time as i32;
        let text = truncate_c_text(&format!("{} {}", place, self.name_str()), 39);
        if env.race_type() == RACE_TYPE_CHAMPIONSHIP && env.race_mode() == RACE_MODE_RACE {
            let champ_idx = env.champ_opponent_index(self.name_str(), self.car_id, self.is_player);
            let recorded_place = if self.dead { 0 } else { place };
            env.set_current_champ_circuit_final_pos(champ_idx, recorded_place);
            env.fill_champ_results();
        }
        let human_finished = self.is_player || env.is_human_opponent_finished();
        if !human_finished {
            env.indicator_race_flash_text(&text, 2.0);
        }
    }
}

/// Intermediate world-space navigation corners for `OjedMe*` helpers.
struct OjedNavCorners {
    my_nav: CarNavState,
    other_nav: CarNavState,
    p1: Vec3,
    p2: Vec3,
    p3: Vec3,
    p4: Vec3,
    prev_pos: Vec3,
    width: f32,
}

/// Race standing comparator matching `comparePos` (`racing.cpp:1588-1622`).
pub fn compare_pos(x: &RacerStandingSnapshot, y: &RacerStandingSnapshot) -> Ordering {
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
    if x.gate_number != y.gate_number {
        if y.gate_number == 0 && !y.starting {
            return Ordering::Greater;
        }
        if x.gate_number == 0 && !x.starting {
            return Ordering::Less;
        }
        return y.gate_number.cmp(&x.gate_number);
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

// ============================================================================
// Comprehensive Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    struct MockCar {
        nav: CarNavState,
        detail_flags: u32,
        sounds_enabled: bool,
        traffic_car: bool,
        act_state: u32,
        actual_level: u32,
        unbreakable: u32,
        calm_steps: u32,
        engine_on: bool,
        show_energy: u8,
        seat0_pos: Vec3,
        has_driver: bool,
        seat0_mass: f32,
        is_formula: bool,
        fuel_refills: u32,
        usable1: bool,
        usable2: bool,
        rendered: bool,
        locks: i32,
        invisible: bool,
        dynamic_colls_off: bool,
        transparency: f32,
        repair_count: u32,
        reset_count: u32,
        deactivate_count: u32,
        adjust_start_back_count: u32,
    }

    impl MockCar {
        fn new(id: CarId) -> Self {
            Self {
                nav: CarNavState {
                    id,
                    actor_type: ACTOR_CAR,
                    pos: Vec3::ZERO,
                    dir: Vec3::new(0.0, 0.0, 1.0),
                    velocity: Vec3::new(0.0, 0.0, 20.0),
                    speed: 20.0,
                    ai_pos_front: Vec3::ZERO,
                    ai_point_front: Vec3::new(0.0, 0.5, 2.0),
                    vehicle_size_2: Vec3::new(2.0, 1.5, 4.0),
                    pivot_pos_2: Vec3::new(1.0, 0.0, 2.0),
                    frame_matrix: AffineMatrix::identity(),
                },
                detail_flags: VEHDETAIL_BODY_COLLS_EACH_STEP | VEHDETAIL_WHEEL_RAYS | 0x1,
                sounds_enabled: false,
                traffic_car: true,
                act_state: ACTSTATE_NONE,
                actual_level: 0,
                unbreakable: 0,
                calm_steps: 0,
                engine_on: false,
                show_energy: 0,
                seat0_pos: Vec3::new(0.0, 0.8, -0.2),
                has_driver: false,
                seat0_mass: 0.0,
                is_formula: true,
                fuel_refills: 0,
                usable1: true,
                usable2: true,
                rendered: false,
                locks: 0,
                invisible: false,
                dynamic_colls_off: false,
                transparency: 1.0,
                repair_count: 0,
                reset_count: 0,
                deactivate_count: 0,
                adjust_start_back_count: 0,
            }
        }
    }

    struct MockHuman {
        energy: f32,
        max_energy: f32,
        act_state: u32,
        used_car: Option<(CarId, u32)>,
        hits: Vec<(u32, f32, u32)>,
        anim_length: u32,
        anim_ticks: Vec<u32>,
        frame_ticks: Vec<u32>,
    }

    impl Default for MockHuman {
        fn default() -> Self {
            Self {
                energy: 100.0,
                max_energy: 100.0,
                act_state: ACTSTATE_NONE,
                used_car: None,
                hits: Vec::new(),
                anim_length: 750,
                anim_ticks: Vec::new(),
                frame_ticks: Vec::new(),
            }
        }
    }

    struct MockRaceEnv {
        next_model_id: u32,
        next_car_id: u32,
        next_human_id: u32,
        rnd_value: i32,
        start_frames: BTreeMap<String, StartFrameInfo>,
        open_model_failures: Vec<String>,
        fail_car_init: bool,
        fail_human_init: bool,
        cars: BTreeMap<CarId, MockCar>,
        humans: BTreeMap<HumanId, MockHuman>,
        model_names: BTreeMap<ModelId, String>,
        released_models: Vec<ModelId>,
        released_cars: Vec<CarId>,
        released_humans: Vec<HumanId>,
        driver_men_added: Vec<(ModelId, CarId, bool)>,
        driver_men_deleted: Vec<ModelId>,
        frame_placements_deleted: Vec<ModelId>,
        model_anim_ticks: Vec<(ModelId, u32)>,
        driver_ticks: u32,
        camera_car: Option<CarId>,
        camera_set_calls: Vec<Option<CarId>>,
        damage: bool,
        race_state: i32,
        race_type: i32,
        race_mode: i32,
        power_coeffs: (f32, f32),
        circuit: CircuitGeometry,
        obstacles: Vec<ActorCarObstacle>,
        standings: Vec<RacerStandingSnapshot>,
        sort_calls: u32,
        human_finished: bool,
        flashed_texts: Vec<(String, f32)>,
        start_flags: Vec<u8>,
        champ_indices: BTreeMap<String, usize>,
        champ_final_positions: Vec<(usize, u32)>,
        fill_champ_results_calls: u32,
    }

    impl Default for MockRaceEnv {
        fn default() -> Self {
            Self {
                next_model_id: 1,
                next_car_id: 1,
                next_human_id: 1,
                rnd_value: 120,
                start_frames: BTreeMap::new(),
                open_model_failures: Vec::new(),
                fail_car_init: false,
                fail_human_init: false,
                cars: BTreeMap::new(),
                humans: BTreeMap::new(),
                model_names: BTreeMap::new(),
                released_models: Vec::new(),
                released_cars: Vec::new(),
                released_humans: Vec::new(),
                driver_men_added: Vec::new(),
                driver_men_deleted: Vec::new(),
                frame_placements_deleted: Vec::new(),
                model_anim_ticks: Vec::new(),
                driver_ticks: 0,
                camera_car: None,
                camera_set_calls: Vec::new(),
                damage: true,
                race_state: RACE_STATE_RUN,
                race_type: RACE_TYPE_SINGLE,
                race_mode: RACE_MODE_RACE,
                power_coeffs: (1.0, 1.0),
                circuit: build_straight_circuit(8, 20.0),
                obstacles: Vec::new(),
                standings: Vec::new(),
                sort_calls: 0,
                human_finished: false,
                flashed_texts: Vec::new(),
                start_flags: Vec::new(),
                champ_indices: BTreeMap::new(),
                champ_final_positions: Vec::new(),
                fill_champ_results_calls: 0,
            }
        }
    }

    impl MockRaceEnv {
        fn insert_car(&mut self, car: MockCar) -> CarId {
            let id = car.nav.id;
            self.cars.insert(id, car);
            id
        }
    }

    impl RaceOpponentEnv for MockRaceEnv {
        fn rnd_int(&mut self, max_exclusive: i32) -> i32 {
            if max_exclusive <= 0 {
                0
            } else {
                self.rnd_value.rem_euclid(max_exclusive)
            }
        }

        fn find_start_frame(&self, name: &str) -> Option<StartFrameInfo> {
            self.start_frames.get(name).copied()
        }

        fn create_frame_model(&mut self) -> ModelId {
            let id = ModelId(self.next_model_id);
            self.next_model_id += 1;
            id
        }

        fn open_model(&mut self, _model: ModelId, model_name: &str) -> bool {
            !self.open_model_failures.iter().any(|f| f == model_name)
        }

        fn release_model(&mut self, model: ModelId) {
            self.released_models.push(model);
        }

        fn set_model_name(&mut self, model: ModelId, name: &str) {
            self.model_names.insert(model, name.to_string());
        }

        fn set_model_on(&mut self, _model: ModelId, _on: bool) {}
        fn set_model_pos(&mut self, _model: ModelId, _pos: Vec3) {}
        fn set_model_rot(&mut self, _model: ModelId, _rot: Quat4) {}
        fn set_model_dir(&mut self, _model: ModelId, _dir: Vec3, _roll: f32) {}
        fn update_model(&mut self, _model: ModelId) {}
        fn link_model_to_none(&mut self, _model: ModelId) {}
        fn link_model_to_car(&mut self, _model: ModelId, _car: CarId) {}
        fn set_model_animation(
            &mut self,
            _model: ModelId,
            _anim: AnimSetId,
            _slot: u32,
            _scale: f32,
            _flags: u32,
        ) {
        }

        fn tick_model(&mut self, model: ModelId, time: u32) {
            self.model_anim_ticks.push((model, time));
        }

        fn stop_model_animation(&mut self, _model: ModelId, _slot: u32) {}
        fn debustize_frame(&mut self, _model: ModelId) {}
        fn no_shadow_frame(&mut self, _model: ModelId) {}

        fn del_driver_man(&mut self, model: ModelId) {
            self.driver_men_deleted.push(model);
        }

        fn del_frame_placement(&mut self, model: ModelId) {
            self.frame_placements_deleted.push(model);
        }

        fn add_driver_man(&mut self, model: ModelId, car: CarId, _seat: u32, is_formula: bool) {
            self.driver_men_added.push((model, car, is_formula));
        }

        fn get_car_params(&self, car_id: u32) -> CarParams {
            CarParams {
                car_index: car_id,
                level: 2,
                variant: 0,
            }
        }

        fn get_car_model_name(&self, car_id: u32, low_detail: bool) -> String {
            if low_detail {
                format!("car_{}_low.i3d", car_id)
            } else {
                format!("car_{}.i3d", car_id)
            }
        }

        fn get_player_model_name(&self, driver_model: u32) -> String {
            format!("driver_{}.i3d", driver_model)
        }

        fn create_car(&mut self) -> CarId {
            let id = CarId(self.next_car_id);
            self.next_car_id += 1;
            self.cars.insert(id, MockCar::new(id));
            id
        }

        fn release_car(&mut self, car: CarId) {
            self.released_cars.push(car);
        }

        fn car_clear_detail_flags(&mut self, car: CarId, mask: u32) {
            if let Some(c) = self.cars.get_mut(&car) {
                c.detail_flags &= !mask;
            }
        }

        fn car_enable_sounds(&mut self, car: CarId, enabled: bool) {
            if let Some(c) = self.cars.get_mut(&car) {
                c.sounds_enabled = enabled;
            }
        }

        fn car_set_traffic_car(&mut self, car: CarId, traffic: bool) {
            if let Some(c) = self.cars.get_mut(&car) {
                c.traffic_car = traffic;
            }
        }

        fn init_car(&mut self, _car: CarId, _model: ModelId) -> bool {
            !self.fail_car_init
        }

        fn car_adjust_start_back(&mut self, car: CarId) {
            if let Some(c) = self.cars.get_mut(&car) {
                c.adjust_start_back_count += 1;
            }
        }

        fn add_temporary_car(&mut self, _car: CarId) {}

        fn car_set_act_state(&mut self, car: CarId, state: u32) {
            if let Some(c) = self.cars.get_mut(&car) {
                c.act_state = state;
            }
        }

        fn car_set_actual_level(&mut self, car: CarId, level: u32) {
            if let Some(c) = self.cars.get_mut(&car) {
                c.actual_level = level;
            }
        }

        fn car_set_unbreakable(&mut self, car: CarId, flags: u32) {
            if let Some(c) = self.cars.get_mut(&car) {
                c.unbreakable = flags;
            }
        }

        fn car_calm_vehicle(&mut self, car: CarId, steps: u32) {
            if let Some(c) = self.cars.get_mut(&car) {
                c.calm_steps = steps;
            }
        }

        fn car_set_engine_on(&mut self, car: CarId, on: bool, _instant: bool) {
            if let Some(c) = self.cars.get_mut(&car) {
                c.engine_on = on;
            }
        }

        fn car_set_show_energy(&mut self, car: CarId, show: u8) {
            if let Some(c) = self.cars.get_mut(&car) {
                c.show_energy = show;
            }
        }

        fn car_seat0_pos(&self, car: CarId) -> Vec3 {
            self.cars.get(&car).map_or(Vec3::ZERO, |c| c.seat0_pos)
        }

        fn car_set_driver(&mut self, car: CarId, has_driver: bool) {
            if let Some(c) = self.cars.get_mut(&car) {
                c.has_driver = has_driver;
            }
        }

        fn car_set_seat_mass(&mut self, car: CarId, _seat: u32, mass: f32) {
            if let Some(c) = self.cars.get_mut(&car) {
                c.seat0_mass = mass;
            }
        }

        fn car_is_formula(&self, car: CarId) -> bool {
            self.cars.get(&car).is_some_and(|c| c.is_formula)
        }

        fn car_refill_fuel(&mut self, car: CarId) {
            if let Some(c) = self.cars.get_mut(&car) {
                c.fuel_refills += 1;
            }
        }

        fn car_is_usable(&self, car: CarId, level: u32) -> bool {
            self.cars
                .get(&car)
                .is_some_and(|c| if level == 1 { c.usable1 } else { c.usable2 })
        }

        fn car_is_rendered(&self, car: CarId) -> bool {
            self.cars.get(&car).is_some_and(|c| c.rendered)
        }

        fn car_deactivate(&mut self, car: CarId, _flags: u32) {
            if let Some(c) = self.cars.get_mut(&car) {
                c.deactivate_count += 1;
            }
        }

        fn car_set_frame_pos_dir(&mut self, _car: CarId, _pos: Vec3, _dir: Vec3) {}

        fn car_set_pos_dir(&mut self, car: CarId, pos: Vec3, dir: Vec3) {
            if let Some(c) = self.cars.get_mut(&car) {
                c.nav.pos = pos;
                c.nav.dir = dir;
            }
        }

        fn car_reset(&mut self, car: CarId, _speed: f32, _keep_damage: bool) {
            if let Some(c) = self.cars.get_mut(&car) {
                c.reset_count += 1;
            }
        }

        fn car_repair_position(&mut self, car: CarId, _keep_vel: bool) {
            if let Some(c) = self.cars.get_mut(&car) {
                c.repair_count += 1;
            }
        }

        fn car_inc_locks(&mut self, car: CarId) {
            if let Some(c) = self.cars.get_mut(&car) {
                c.locks += 1;
            }
        }

        fn car_dec_locks(&mut self, car: CarId) {
            if let Some(c) = self.cars.get_mut(&car) {
                c.locks -= 1;
            }
        }

        fn car_set_invisible(&mut self, car: CarId, invisible: bool) {
            if let Some(c) = self.cars.get_mut(&car) {
                c.invisible = invisible;
            }
        }

        fn car_set_dynamic_colls_off(&mut self, car: CarId, off: bool) {
            if let Some(c) = self.cars.get_mut(&car) {
                c.dynamic_colls_off = off;
            }
        }

        fn car_set_transparency(&mut self, car: CarId, alpha: f32) {
            if let Some(c) = self.cars.get_mut(&car) {
                c.transparency = alpha;
            }
        }

        fn car_nav_state(&self, car: CarId) -> Option<CarNavState> {
            self.cars.get(&car).map(|c| c.nav)
        }

        fn create_player(&mut self) -> HumanId {
            let id = HumanId(self.next_human_id);
            self.next_human_id += 1;
            self.humans.insert(id, MockHuman::default());
            id
        }

        fn release_human(&mut self, human: HumanId) {
            self.released_humans.push(human);
        }

        fn init_human(&mut self, _human: HumanId, _model: ModelId) -> bool {
            !self.fail_human_init
        }

        fn human_set_max_property(&mut self, human: HumanId, prop: u32, value: f32) {
            if prop == HUMAN_PROPERTY_ENERGY {
                if let Some(h) = self.humans.get_mut(&human) {
                    h.max_energy = value;
                }
            }
        }

        fn human_get_property(&self, human: HumanId, prop: u32) -> f32 {
            if prop == HUMAN_PROPERTY_ENERGY {
                self.humans.get(&human).map_or(0.0, |h| h.energy)
            } else {
                0.0
            }
        }

        fn add_temporary_human(&mut self, _human: HumanId) {}

        fn human_set_act_state(&mut self, human: HumanId, state: u32) {
            if let Some(h) = self.humans.get_mut(&human) {
                h.act_state = state;
            }
        }

        fn human_intern_use_car(&mut self, human: HumanId, car: CarId, seat: u32) {
            if let Some(h) = self.humans.get_mut(&human) {
                h.used_car = Some((car, seat));
            }
        }

        fn human_hit_in_car(
            &mut self,
            human: HumanId,
            hit_type: u32,
            _v1: Vec3,
            _v2: Vec3,
            _v3: Vec3,
            damage: f32,
            hit_part: u32,
        ) {
            if let Some(h) = self.humans.get_mut(&human) {
                h.hits.push((hit_type, damage, hit_part));
            }
        }

        fn human_get_active_anim_time(&self, human: HumanId) -> (u32, u32) {
            let len = self.humans.get(&human).map_or(0, |h| h.anim_length);
            (0, len)
        }

        fn human_tick_anim_machine(&mut self, human: HumanId, time: u32) {
            if let Some(h) = self.humans.get_mut(&human) {
                h.anim_ticks.push(time);
            }
        }

        fn human_tick_frame(&mut self, human: HumanId, time: u32) {
            if let Some(h) = self.humans.get_mut(&human) {
                h.frame_ticks.push(time);
            }
        }

        fn tick_driver(&mut self, _driver: &mut RaceDriverState, _time: u32) {
            self.driver_ticks += 1;
        }

        fn camera_car(&self) -> Option<CarId> {
            self.camera_car
        }

        fn set_camera_car(&mut self, car: Option<CarId>) {
            self.camera_car = car;
            self.camera_set_calls.push(car);
        }

        fn is_damage(&self) -> bool {
            self.damage
        }

        fn race_state(&self) -> i32 {
            self.race_state
        }

        fn race_type(&self) -> i32 {
            self.race_type
        }

        fn race_mode(&self) -> i32 {
            self.race_mode
        }

        fn power_coeff_by_difficulty(&self) -> (f32, f32) {
            self.power_coeffs
        }

        fn circuit(&self, _car_id: u32) -> CircuitGeometry {
            self.circuit.clone()
        }

        fn global_car_obstacles(&self) -> Vec<ActorCarObstacle> {
            self.obstacles.clone()
        }

        fn racer_standings(&self) -> Vec<RacerStandingSnapshot> {
            self.standings.clone()
        }

        fn sort_opponents_by_pos(&mut self) {
            self.sort_calls += 1;
        }

        fn get_text(&self, text_id: u32) -> String {
            if text_id == RACING_TEXT_DNF {
                "DNF".to_string()
            } else {
                format!("TXT_{}", text_id)
            }
        }

        fn is_human_opponent_finished(&self) -> bool {
            self.human_finished
        }

        fn indicator_race_flash_text(&mut self, text: &str, duration: f32) {
            self.flashed_texts.push((text.to_string(), duration));
        }

        fn indicator_race_set_start_flag(&mut self, step: u8) {
            self.start_flags.push(step);
        }

        fn champ_opponent_index(
            &self,
            opponent_name: &str,
            _car_id: u32,
            is_player: bool,
        ) -> usize {
            if is_player {
                self.champ_indices.len()
            } else {
                *self.champ_indices.get(opponent_name).unwrap_or(&0)
            }
        }

        fn set_current_champ_circuit_final_pos(&mut self, index: usize, place: u32) {
            self.champ_final_positions.push((index, place));
        }

        fn fill_champ_results(&mut self) {
            self.fill_champ_results_calls += 1;
        }
    }

    fn build_straight_circuit(num_nodes: usize, step_z: f32) -> CircuitGeometry {
        let mut left_path = Vec::with_capacity(num_nodes);
        let mut right_path = Vec::with_capacity(num_nodes);
        let mut gates = Vec::with_capacity(num_nodes);
        for i in 0..num_nodes {
            let z = i as f32 * step_z;
            let lp = Vec3::new(-10.0, 0.0, z);
            let rp = Vec3::new(10.0, 0.0, z);
            left_path.push(lp);
            right_path.push(rp);
            // Gates span slightly wider than left/right track boundaries and sit inside
            // each segment (like scene pathweb gates) so strict PrusecikUsecek (0, 1) matches.
            let gz = z + step_z * 0.25;
            gates.push(RacingGate {
                node_pos: Vec3::new(-12.0, 0.0, gz),
                side_node_pos: Vec3::new(12.0, 0.0, gz),
                pos: Vec3::new(0.0, 0.0, gz),
                number: i as u32,
                prev_index: if i == 0 { num_nodes - 1 } else { i - 1 },
                next_index: (i + 1) % num_nodes,
            });
        }
        let mut seg = RacingOsegment::default();
        let seg_points = num_nodes.min(9);
        seg.count = (seg_points + 1) as u32;
        for i in 0..=seg_points {
            seg.pos[i] = Vec3::new(0.0, 0.5, i as f32 * step_z);
            seg.width[i] = 35.0;
        }
        CircuitGeometry {
            left_path,
            right_path,
            gates,
            osegments: vec![seg],
        }
    }

    #[test]
    fn constructors_and_get_id() {
        let def = RaceOpponent::new_default("Tommy");
        assert_eq!(def.name_str(), "Tommy");
        assert_eq!(def.car_id, u32::MAX);
        assert_eq!(def.driver_model, DEFAULT_DRIVER_MODEL);
        assert_eq!(def.start_lane_length, 1000);
        assert!((def.track_pos - 1.0 / 3.0).abs() < 1e-6);
        assert!(def.starting);
        assert!(!def.finished);
        assert_eq!(def.power_coeff, 1.0);
        assert_eq!(def.get_id(), 0);

        let mut ai = RaceOpponent::new_with_car_id(42);
        assert_eq!(ai.name_str(), "***");
        assert_eq!(ai.car_id, 42);
        assert_eq!(ai.driver_model, DEFAULT_DRIVER_MODEL);
        assert!(ai.starting);
        assert_eq!(ai.power_coeff, 1.0);
        ai.id = 7;
        assert_eq!(ai.get_id(), 7);
    }

    #[test]
    fn race_points_instance_and_static() {
        let expected = [0, 10, 8, 7, 5, 4, 3, 2, 1, 0, 0];
        for (place, &pts) in expected.iter().enumerate() {
            assert_eq!(RaceOpponent::get_race_points_for_place(place as u32), pts);
            let mut opp = RaceOpponent::new_with_car_id(1);
            opp.id = place as i32;
            assert_eq!(opp.get_race_points(), pts);
            opp.dead = true;
            assert_eq!(opp.get_race_points(), 0);
        }
    }

    #[test]
    fn game_init_ai_and_game_done_lifecycle() {
        let mut env = MockRaceEnv {
            damage: false,
            power_coeffs: (1.2, 1.3),
            ..MockRaceEnv::default()
        };
        env.start_frames.insert(
            "start2".to_string(),
            StartFrameInfo {
                id: FrameId(77),
                pos: Vec3::new(-5.0, 0.0, 0.0),
                rot: Quat4::default(),
            },
        );
        // Force low-detail fallback to full-detail car model.
        env.open_model_failures.push("car_9_low.i3d".to_string());

        let mut opp = RaceOpponent::new_with_car_id(9);
        opp.game_init(Some(AnimSetId(5)), 2, &mut env);

        assert_eq!(opp.start_frame, Some(FrameId(77)));
        // Left is x=-10, right is x=+10, start is x=-5 -> t = 0.25.
        assert!((opp.track_pos - 0.25).abs() < 1e-5);
        // delay=120 + (2*5 + 10)*10 = 120 + 200 = 320.
        assert_eq!(opp.start_lane_length, 320);
        assert_eq!(opp.recover_step, RECOVER_DONE);

        let car_id = opp.car.expect("car should be initialized");
        let car = env.cars.get(&car_id).unwrap();
        assert_eq!(
            car.detail_flags & (VEHDETAIL_BODY_COLLS_EACH_STEP | VEHDETAIL_WHEEL_RAYS),
            0
        );
        assert!(car.sounds_enabled);
        assert!(!car.traffic_car);
        assert_eq!(car.act_state, ACTSTATE_ACTIVE);
        assert_eq!(car.unbreakable, CARF_UNBREAKABLE);
        assert_eq!(car.calm_steps, 20);
        assert!(car.engine_on);
        assert_eq!(car.show_energy, 1);
        assert!(car.has_driver);
        assert_eq!(car.seat0_mass, 10.0);
        assert_eq!(env.driver_men_added.len(), 1);
        assert_eq!(env.model_anim_ticks.len(), 1);
        assert_eq!(env.model_anim_ticks[0].1, 100);

        let drv = opp.driver.as_ref().expect("AI driver created");
        assert_eq!(drv.mode, DRIVER_MODE_RACE);
        assert_eq!(drv.end_speed, 1000.0);
        assert_eq!(drv.power_coeff, 1.2);
        assert_eq!(drv.hidden_power_coeff, 1.3);
        assert_eq!(drv.next_node, 0);
        assert_eq!(drv.path.len(), 8);

        let hm = opp.human_model.unwrap();
        let cm = opp.car_model.unwrap();
        opp.game_done(&mut env);
        assert!(opp.car.is_none());
        assert!(opp.driver.is_none());
        assert!(opp.human.is_none());
        assert!(opp.human_model.is_none());
        assert!(opp.car_model.is_none());
        assert_eq!(env.driver_men_deleted, vec![hm]);
        assert_eq!(env.frame_placements_deleted, vec![hm, cm]);
        assert_eq!(env.released_models, vec![hm, cm]);
    }

    #[test]
    fn game_init_player_and_init_failure_paths() {
        let mut env = MockRaceEnv::default();
        env.start_frames.insert(
            "start0".to_string(),
            StartFrameInfo {
                id: FrameId(1),
                pos: Vec3::new(0.0, 0.0, 0.0),
                rot: Quat4::default(),
            },
        );
        let mut player = RaceOpponent::new_default("Tommy");
        player.is_player = true;
        player.car_id = 3;
        player.game_init(None, 0, &mut env);

        assert!(player.driver.is_none());
        let h_id = player.human.expect("player human created");
        let c_id = player.car.expect("player car created");
        assert_eq!(env.humans[&h_id].used_car, Some((c_id, 0)));
        assert_eq!(env.humans[&h_id].max_energy, 100.0);
        assert_eq!(
            env.model_names[&player.human_model.unwrap()],
            "racing_player"
        );

        // Failure path: car init fails and player model open fails.
        env.fail_car_init = true;
        env.open_model_failures
            .push(format!("driver_{}.i3d", DEFAULT_DRIVER_MODEL));
        let mut bad = RaceOpponent::new_with_car_id(5);
        bad.game_init(None, 1, &mut env);
        assert!(bad.car.is_none());
        assert!(bad.car_model.is_none());
        assert!(bad.human.is_none());
        assert!(bad.human_model.is_none());
        assert!(!env.released_cars.is_empty());
    }

    #[test]
    fn create_driver_path_start_lane_and_blend() {
        let circuit = build_straight_circuit(8, 10.0);
        let mut opp = RaceOpponent::new_with_car_id(1);
        opp.track_pos = 0.25; // x = -10 + 20*0.25 = -5.0
        opp.start_lane_length = 250;
        opp.lap = 1;
        opp.gate = Some(0);
        opp.driver = Some(RaceDriverState::default());

        opp.create_driver_path(true, &circuit);
        let path = &opp.driver.as_ref().unwrap().path;
        assert_eq!(path.len(), 8);
        // i=0 uses start lane (x=-5), y from cur_pos (0.5)
        assert!((path[0].pos[0].x - (-5.0)).abs() < 1e-5);
        assert!((path[0].pos[0].y - 0.5).abs() < 1e-5);
        // i=7 (last node) with at_start=true also uses start lane (x=-5)
        assert!((path[7].pos[0].x - (-5.0)).abs() < 1e-5);
        // Wrap-around distance stored on node 0
        assert!(path[0].distance[0] > 0.0);
        assert_eq!(path[0].reach_radius, 3.0);
        assert!(!path[0].priority);
        assert_eq!(path[0].pos[1], circuit.left_path[0]);
        assert_eq!(path[0].pos[2], circuit.right_path[0]);
    }

    #[test]
    fn recover_do_recover_and_tick_recover_sequence() {
        let mut env = MockRaceEnv::default();
        let car_id = env.insert_car(MockCar::new(CarId(10)));
        env.camera_car = Some(car_id);

        let mut opp = RaceOpponent::new_default("Player");
        opp.is_player = true;
        opp.car = Some(car_id);
        opp.driver = Some(RaceDriverState::default());
        opp.gate = Some(2);
        opp.gate_progress = 0.5;
        opp.recover_step = RECOVER_DONE;

        opp.recover(&mut env);
        assert_eq!(opp.recover_step, 0);
        assert_eq!(opp.recover_timer.period(), 1000);
        assert_eq!(opp.driver.as_ref().unwrap().next_node, 2);
        assert_eq!(env.camera_set_calls, vec![Some(car_id)]);

        let c = &env.cars[&car_id];
        assert!(c.invisible);
        assert!(c.dynamic_colls_off);
        assert_eq!(c.locks, 1);
        assert!((c.transparency - 0.2).abs() < 1e-5);
        // Midpoint between x=-10 and x=+10 at z=35 (halfway between gate 1 z=25 and gate 2 z=45)
        assert!(c.nav.pos.x.abs() < 1e-4);
        assert!((c.nav.pos.z - 35.0).abs() < 1e-4);

        // Step recovery 4 times (1001ms each) until RACE_START_DONE -> RECOVER_DONE
        for expected_step in 0..4u8 {
            opp.tick_recover(1001, &mut env);
            assert_eq!(env.start_flags.last().copied(), Some(expected_step));
        }
        assert_eq!(opp.recover_step, RECOVER_DONE);
        let c = &env.cars[&car_id];
        assert!(!c.invisible);
        assert!(!c.dynamic_colls_off);
        assert_eq!(c.locks, 0);
        assert!((c.transparency - 1.0).abs() < 1e-5);
    }

    #[test]
    fn set_death_play_death_and_finish() {
        let mut env = MockRaceEnv {
            race_type: RACE_TYPE_CHAMPIONSHIP,
            race_mode: RACE_MODE_RACE,
            ..MockRaceEnv::default()
        };
        env.standings = vec![
            RacerStandingSnapshot {
                is_self: false,
                dead: false,
                ..RacerStandingSnapshot::default()
            },
            RacerStandingSnapshot {
                is_self: true,
                dead: false,
                ..RacerStandingSnapshot::default()
            },
            RacerStandingSnapshot {
                is_self: false,
                dead: false,
                ..RacerStandingSnapshot::default()
            },
            RacerStandingSnapshot {
                is_self: false,
                dead: true,
                ..RacerStandingSnapshot::default()
            },
        ];
        env.champ_indices.insert("RacerB".to_string(), 1);

        let human_id = env.create_player();
        let mut opp = RaceOpponent::new_default("RacerB");
        opp.human = Some(human_id);

        opp.set_death(true, &mut env);
        assert!(opp.dead);
        assert!(opp.finished);
        // Index 3 is already dead; index 2 is alive -> place = 3.
        assert_eq!(opp.id, 3);
        assert_eq!(opp.race_time, 0);
        assert_eq!(env.sort_calls, 1);
        assert_eq!(env.flashed_texts.len(), 1);
        assert_eq!(env.flashed_texts[0].0, "3 RacerB DNF");

        opp.play_death(&mut env);
        let h = &env.humans[&human_id];
        assert_eq!(h.hits, vec![(HIT_IN_CAR, 101.0, HIT_PART_BODY)]);
        assert_eq!(h.anim_ticks, vec![750]);
        assert_eq!(h.frame_ticks, vec![750]);

        // Finish on a living championship opponent records place & fills results.
        let mut winner = RaceOpponent::new_default("RacerB");
        winner.finish(1, 91_234, &mut env);
        assert!(winner.finished);
        assert_eq!(winner.id, 1);
        assert_eq!(winner.race_time, 91_234);
        assert_eq!(env.champ_final_positions, vec![(1, 1)]);
        assert_eq!(env.fill_champ_results_calls, 1);
        assert_eq!(env.flashed_texts.last().unwrap().0, "1 RacerB");
    }

    #[test]
    fn tick_refuel_unusable_stuck_and_death() {
        let mut env = MockRaceEnv::default();
        let car_id = env.insert_car(MockCar::new(CarId(20)));
        let human_id = env.create_player();

        let mut opp = RaceOpponent::new_default("AI1");
        opp.car = Some(car_id);
        opp.human = Some(human_id);
        opp.gate = Some(2);
        opp.gate_progress = 0.5;
        opp.recover_step = RECOVER_DONE;
        opp.driver = Some(RaceDriverState::default());

        // Car unusable(2) for >5000ms while not rendered triggers _RepairPosition
        env.cars.get_mut(&car_id).unwrap().usable2 = false;
        opp.tick(3000, &mut env);
        assert_eq!(env.cars[&car_id].fuel_refills, 1);
        assert_eq!(env.cars[&car_id].repair_count, 0);
        opp.tick(2500, &mut env);
        assert_eq!(env.cars[&car_id].repair_count, 1);

        // Stuck >15000ms triggers Recover; same tick steps TickRecover(10_000) -> recover_step == 1
        env.cars.get_mut(&car_id).unwrap().usable2 = true;
        opp.tick(10_000, &mut env);
        assert_eq!(opp.recover_step, 1);

        // Moving >1m resets still_timer and updates start_pos
        opp.recover_step = RECOVER_DONE;
        env.cars.get_mut(&car_id).unwrap().nav.pos = Vec3::new(5.0, 0.0, 0.0);
        opp.tick(100, &mut env);
        assert_eq!(opp.still_timer, 0);
        assert_eq!(opp.start_pos, Vec3::new(5.0, 0.0, 0.0));

        // driver.moving_time > 15000 also triggers Recover and resets moving_time
        opp.driver.as_mut().unwrap().moving_time = 15_001;
        opp.tick(50, &mut env);
        assert_eq!(opp.recover_step, 0);
        assert_eq!(opp.driver.as_ref().unwrap().moving_time, 0);

        // Make car unusable(1) -> deletes driver, marks dead, plays death
        opp.recover_step = RECOVER_DONE;
        env.cars.get_mut(&car_id).unwrap().usable1 = false;
        opp.tick(50, &mut env);
        assert!(opp.driver.is_none());
        assert!(opp.dead);
        assert_eq!(env.humans[&human_id].hits.len(), 1);
    }

    #[test]
    fn route_navigation_helpers() {
        let mut opp = RaceOpponent::new_with_car_id(1);
        // No driver -> 0 for void overloads, unchanged index for indexed overloads.
        assert_eq!(opp.get_next_driver_route(), 0);
        assert_eq!(opp.get_prev_driver_route(), 0);
        assert_eq!(opp.get_next_driver_route_from(3), 3);
        assert_eq!(opp.get_prev_driver_route_from(3), 3);

        let drv = RaceDriverState {
            path: vec![CarNode::default(); 5],
            next_node: 4,
            ..RaceDriverState::default()
        };
        opp.driver = Some(drv);

        assert_eq!(opp.get_next_driver_route(), 0);
        assert_eq!(opp.get_prev_driver_route(), 3);
        assert_eq!(opp.get_next_driver_route_from(4), 0);
        assert_eq!(opp.get_next_driver_route_from(2), 3);
        assert_eq!(opp.get_prev_driver_route_from(0), 4);
        assert_eq!(opp.get_prev_driver_route_from(2), 1);

        opp.driver.as_mut().unwrap().next_node = 0;
        assert_eq!(opp.get_prev_driver_route(), 4);
    }

    #[test]
    fn fill_objz_node_and_validation_checks() {
        let circuit = build_straight_circuit(6, 20.0);
        let mut opp = RaceOpponent::new_with_car_id(1);
        opp.car = Some(CarId(1));
        opp.ojed_car = Some(CarId(2));
        opp.driver = Some(RaceDriverState::default());
        opp.create_driver_path(false, &circuit);

        let mut node = CarNode::default();
        opp.fill_objz_node(
            Vec3::new(3.0, 0.5, 20.0),
            25.0,
            Vec3::new(0.0, 0.5, 16.0),
            &mut node,
        );
        assert_eq!(node.pos[0], Vec3::new(3.0, 0.5, 20.0));
        assert_eq!(node.speed, 25.0);
        assert!((node.distance[0] - 5.0).abs() < 1e-5);
        assert_eq!(node.reach_radius, 0.7);
        assert!(node.priority);

        // Inside track (x=3 vs walls at x=-10,+10) -> valid.
        opp.ojed_state = OJED_BEHIND_RIGHT;
        opp.ojed_flags = OJED_NONE;
        opp.objz_test_node_valid(&node, 1, &circuit);
        assert_eq!(opp.ojed_flags, OJED_NONE);

        // Outside right wall (x=15, z=10 crosses right wall segment (10,20)->(10,0)) -> flagged!
        let mut outside = node;
        outside.pos[0] = Vec3::new(15.0, 0.5, 10.0);
        opp.objz_test_node_valid(&outside, 1, &circuit);
        assert_eq!(opp.ojed_flags, OJED_BEHIND_RIGHT);

        // Third car obstacle occupying (3, 0.5, 20) -> flagged!
        opp.ojed_flags = OJED_NONE;
        let third_car = ActorCarObstacle {
            id: CarId(3),
            actor_type: ACTOR_CAR,
            frame_matrix: AffineMatrix::translation(3.0, 0.0, 20.0),
            hr_bbox: BBox3 {
                min: Vec3::new(-1.0, 0.0, -2.0),
                max: Vec3::new(1.0, 1.5, 2.0),
            },
        };
        opp.objz_test_node_valid_cars(&node, 2.0, &[third_car]);
        assert_eq!(opp.ojed_flags, OJED_BEHIND_RIGHT);
    }

    #[test]
    fn all_four_ojed_direction_methods_and_end_ojed() {
        let mut env = MockRaceEnv::default();
        let mut my_car = MockCar::new(CarId(1));
        my_car.nav.pos = Vec3::new(0.5, 0.0, 10.0);
        my_car.nav.ai_pos_front = Vec3::new(0.5, 0.0, 12.0);
        env.insert_car(my_car);

        let mut other = MockCar::new(CarId(2));
        other.nav.pos = Vec3::new(0.0, 0.0, 20.0);
        other.nav.dir = Vec3::new(0.0, 0.0, 1.0);
        other.nav.speed = 12.0;
        other.nav.frame_matrix = AffineMatrix::translation(0.0, 0.0, 20.0);
        env.insert_car(other);

        let mut opp = RaceOpponent::new_with_car_id(1);
        opp.car = Some(CarId(1));
        opp.ojed_car = Some(CarId(2));
        opp.driver = Some(RaceDriverState::default());
        opp.create_driver_path(false, &env.circuit);
        opp.ojed_route = 1;

        opp.ojed_me_ze_zadu(CarId(2), &env);
        assert!(opp.ojed_state == OJED_BEHIND_RIGHT || opp.ojed_state == OJED_BEHIND_LEFT);

        opp.ojed_flags = OJED_NONE;
        opp.ojed_me_ze_predu(CarId(2), &env);
        assert!(opp.ojed_state == OJED_FRONT_LEFT || opp.ojed_state == OJED_FRONT_RIGHT);

        opp.ojed_flags = OJED_NONE;
        opp.ojed_me_zleva(CarId(2), &env);
        assert!(opp.ojed_state == OJED_LEFT_REAR || opp.ojed_state == OJED_LEFT_FRONT);

        opp.ojed_flags = OJED_NONE;
        opp.ojed_me_zprava(CarId(2), &env);
        assert!(opp.ojed_state == OJED_RIGHT_FRONT || opp.ojed_state == OJED_RIGHT_REAR);

        // Both sides blocked -> calls EndOjed
        opp.ojed_flags = OJED_BEHIND_RIGHT | OJED_BEHIND_LEFT;
        opp.ojed_me_ze_zadu(CarId(2), &env);
        assert_eq!(opp.ojed_state, OJED_NONE);
        assert!(opp.ojed_car.is_none());
        assert!(opp.driver.as_ref().unwrap().follow_path);
    }

    #[test]
    fn tick_objizdecka_and_ojed_full_overtake_cycle() {
        let mut env = MockRaceEnv::default();

        // My car approaching slower blocker from behind along +Z.
        let mut my_car = MockCar::new(CarId(1));
        my_car.nav.pos = Vec3::new(0.2, 0.0, 12.0);
        my_car.nav.ai_pos_front = Vec3::new(0.2, 0.0, 14.0);
        my_car.nav.dir = Vec3::new(0.0, 0.0, 1.0);
        my_car.nav.velocity = Vec3::new(0.0, 0.0, 25.0);
        my_car.nav.speed = 25.0;
        env.insert_car(my_car);

        let mut blocker = MockCar::new(CarId(2));
        blocker.nav.pos = Vec3::new(0.0, 0.0, 22.0);
        blocker.nav.dir = Vec3::new(0.0, 0.0, 1.0);
        blocker.nav.velocity = Vec3::new(0.0, 0.0, 5.0);
        blocker.nav.speed = 5.0;
        blocker.nav.frame_matrix = AffineMatrix::translation(0.0, 0.0, 22.0);
        env.insert_car(blocker);

        let mut opp = RaceOpponent::new_with_car_id(1);
        opp.car = Some(CarId(1));
        opp.create_driver(false, &mut env);
        let initial_len = opp.driver.as_ref().unwrap().path.len();
        opp.driver.as_mut().unwrap().next_node = 1;
        opp.driver.as_mut().unwrap().blocking_car = Some(CarId(2));

        // Time-to-collision = 10m / 20m/s = 0.5s < 2.7s -> starts Ojed and inserts 2 nodes!
        opp.tick_objizdecka(16, &mut env);
        assert_ne!(opp.ojed_state, OJED_NONE);
        assert_eq!(opp.ojed_car, Some(CarId(2)));
        assert_eq!(opp.driver.as_ref().unwrap().path.len(), initial_len + 2);
        assert!(!opp.driver.as_ref().unwrap().follow_path);
        assert!(opp.ojed_dist_sq > 0.0);

        // Simulate driver passing both inserted nodes -> next TickObjizdecka ends Ojed & erases 2 nodes.
        opp.driver.as_mut().unwrap().next_node = opp.ojed_route + 2;
        opp.tick_objizdecka(16, &mut env);
        assert_eq!(opp.ojed_state, OJED_NONE);
        assert!(opp.ojed_car.is_none());
        assert_eq!(opp.driver.as_ref().unwrap().path.len(), initial_len);
        assert!(opp.driver.as_ref().unwrap().follow_path);
    }

    #[test]
    fn math_and_safety_guards() {
        // Singular matrix inverse returns identity + false without NaN.
        let zero_mat = AffineMatrix { m: [[0.0; 4]; 4] };
        let (inv, ok) = zero_mat.inverse();
        assert!(!ok);
        assert_eq!(inv, AffineMatrix::identity());

        // Parallel lines return None.
        assert!(prusecik_primek(
            Vec2::new(0.0, 0.0),
            Vec2::new(1.0, 0.0),
            Vec2::new(0.0, 5.0),
            Vec2::new(1.0, 0.0),
        )
        .is_none());
        assert!(prusecik_usecek(
            Vec2::new(0.0, 0.0),
            Vec2::new(1.0, 0.0),
            Vec2::new(0.0, 5.0),
            Vec2::new(1.0, 0.0),
            0.0,
            1.0,
            0.0,
            1.0,
        )
        .is_none());

        // NaN inputs guarded in angle_to_2 and distance_to_line.
        assert_eq!(
            angle_to_2(Vec2::new(f32::NAN, 1.0), Vec2::new(1.0, 0.0)),
            0.0
        );
        assert_eq!(
            Vec2::new(f32::NAN, 0.0).distance_to_line(Vec2::ZERO, Vec2::new(0.0, 0.0)),
            0.0
        );

        // compare_pos ordering: alive ahead of dead; higher lap ahead of lower lap.
        let alive_lap2 = RacerStandingSnapshot {
            lap: 2,
            ..RacerStandingSnapshot::default()
        };
        let alive_lap1 = RacerStandingSnapshot {
            lap: 1,
            ..RacerStandingSnapshot::default()
        };
        let dead_racer = RacerStandingSnapshot {
            dead: true,
            id: 5,
            lap: 3,
            ..RacerStandingSnapshot::default()
        };
        assert_eq!(compare_pos(&alive_lap2, &alive_lap1), Ordering::Less);
        assert_eq!(compare_pos(&alive_lap1, &dead_racer), Ordering::Less);
    }

    #[test]
    fn ojed_quadrants_wall_fallback_and_pullaway_abort() {
        let mut env = MockRaceEnv::default();

        // Blocker sits close to right wall (x=8.5) so right pass crosses x=10 wall and Ojed
        // retries and selects OJED_BEHIND_LEFT instead!
        let mut my_car = MockCar::new(CarId(1));
        my_car.nav.pos = Vec3::new(8.7, 0.0, 12.0);
        my_car.nav.ai_pos_front = Vec3::new(8.7, 0.0, 14.0);
        my_car.nav.dir = Vec3::new(0.0, 0.0, 1.0);
        my_car.nav.velocity = Vec3::new(0.0, 0.0, 25.0);
        my_car.nav.speed = 25.0;
        env.insert_car(my_car);

        let mut blocker = MockCar::new(CarId(2));
        blocker.nav.pos = Vec3::new(8.5, 0.0, 22.0);
        blocker.nav.dir = Vec3::new(0.0, 0.0, 1.0);
        blocker.nav.velocity = Vec3::new(0.0, 0.0, 10.0);
        blocker.nav.speed = 10.0;
        blocker.nav.frame_matrix = AffineMatrix::translation(8.5, 0.0, 22.0);
        env.insert_car(blocker);

        let mut opp = RaceOpponent::new_with_car_id(1);
        opp.car = Some(CarId(1));
        opp.create_driver(false, &mut env);
        opp.driver.as_mut().unwrap().next_node = 1;
        opp.ojed_route = 1;
        opp.ojed_test_node = 1;
        opp.ojed(CarId(2), &env);
        assert_eq!(opp.ojed_state, OJED_BEHIND_LEFT);

        // If blocker pulls away (>4m away, faster * 1.2 > my_speed, ojed_steps == 0, no blocking_car),
        // TickObjizdecka ends the overtake.
        opp.ojed_steps = 0;
        opp.driver.as_mut().unwrap().blocking_car = None;
        env.cars.get_mut(&CarId(2)).unwrap().nav.pos = Vec3::new(0.0, 0.0, 30.0);
        env.cars.get_mut(&CarId(2)).unwrap().nav.speed = 30.0;
        env.cars.get_mut(&CarId(1)).unwrap().nav.speed = 20.0;
        opp.tick_objizdecka(16, &mut env);
        assert_eq!(opp.ojed_state, OJED_NONE);
        assert!(opp.ojed_car.is_none());

        // Oncoming head-on car (angle1 ~ PI, angle2 ~ PI) invokes OjedMeZePredu.
        env.cars.get_mut(&CarId(1)).unwrap().nav.pos = Vec3::new(0.0, 0.0, 10.0);
        env.cars.get_mut(&CarId(1)).unwrap().nav.dir = Vec3::new(0.0, 0.0, 1.0);
        env.cars.get_mut(&CarId(2)).unwrap().nav.pos = Vec3::new(0.0, 0.0, 25.0);
        env.cars.get_mut(&CarId(2)).unwrap().nav.dir = Vec3::new(0.0, 0.0, -1.0);
        env.cars.get_mut(&CarId(2)).unwrap().nav.frame_matrix =
            AffineMatrix::translation(0.0, 0.0, 25.0);
        opp.ojed_route = 1;
        opp.ojed_test_node = 1;
        opp.driver.as_mut().unwrap().next_node = 1;
        opp.ojed(CarId(2), &env);
        assert!(opp.ojed_state == OJED_FRONT_LEFT || opp.ojed_state == OJED_FRONT_RIGHT);
    }

    #[test]
    fn tick_objizdecka_guards_and_finish_dead_champ() {
        let mut env = MockRaceEnv {
            race_type: RACE_TYPE_CHAMPIONSHIP,
            race_mode: RACE_MODE_RACE,
            human_finished: true,
            ..MockRaceEnv::default()
        };
        let mut my_car = MockCar::new(CarId(1));
        my_car.nav.velocity = Vec3::new(0.0, 0.0, 15.0);
        env.insert_car(my_car);
        let mut blocker = MockCar::new(CarId(2));
        blocker.nav.pos = Vec3::new(0.0, 0.0, 10.0);
        blocker.nav.velocity = Vec3::new(0.0, 0.0, 15.0); // zero relative speed!
        env.insert_car(blocker);

        let mut opp = RaceOpponent::new_with_car_id(1);
        opp.car = Some(CarId(1));
        opp.create_driver(false, &mut env);
        opp.driver.as_mut().unwrap().blocking_car = Some(CarId(2));

        // Zero relative speed must safely return without starting Ojed or dividing by zero.
        opp.tick_objizdecka(16, &mut env);
        assert_eq!(opp.ojed_state, OJED_NONE);

        // DRIVER_FLAGS_INSERTED_NODE prevents overtaking state transitions.
        opp.recreate_path = true;
        opp.driver.as_mut().unwrap().flags = DRIVER_FLAGS_INSERTED_NODE;
        opp.tick_objizdecka(16, &mut env);
        assert!(opp.recreate_path);

        // Dead opponent finishing championship records place 0, and human_finished suppresses flash.
        opp.dead = true;
        opp.finish(4, 0, &mut env);
        assert_eq!(env.champ_final_positions, vec![(0, 0)]);
        assert!(env.flashed_texts.is_empty());
    }

    #[test]
    fn create_driver_path_blend_and_post_blend_phases() {
        let circuit = build_straight_circuit(8, 20.0);
        let mut opp = RaceOpponent::new_with_car_id(1);
        opp.track_pos = 0.25; // start lane x = -5.0; optimal cur_pos x = 0.0
        opp.start_lane_length = 450; // node 0->1 adds 400 (still in start lane), node 1->2 adds 400 -> 800 (blend), node 2->3 -> 1200 (optimal)
        opp.lap = 1;
        opp.gate = Some(0);
        opp.driver = Some(RaceDriverState::default());

        opp.create_driver_path(false, &circuit);
        let path = &opp.driver.as_ref().unwrap().path;
        assert_eq!(path.len(), 8);
        // First node uses start lane x = -5.0
        assert!((path[0].pos[0].x - (-5.0)).abs() < 1e-4);
        // Later nodes after total >= start_lane_length + 500 use pure optimal cur_pos x = 0.0
        assert!(path[5].pos[0].x.abs() < 1e-4);

        // When lap > 1, all non-at_start nodes follow optimal cur_pos directly.
        opp.lap = 2;
        opp.create_driver_path(false, &circuit);
        let path2 = &opp.driver.as_ref().unwrap().path;
        assert!(path2[1].pos[0].x.abs() < 1e-4);
    }

    #[test]
    fn recover_guards_and_wraparound_segment() {
        let mut env = MockRaceEnv {
            race_state: RACE_STATE_START,
            ..MockRaceEnv::default()
        };
        let car_id = env.insert_car(MockCar::new(CarId(55)));

        let mut opp = RaceOpponent::new_with_car_id(1);
        opp.car = Some(car_id);
        opp.gate = Some(0);
        opp.gate_progress = 0.5;
        opp.recover_step = RECOVER_DONE;

        // RACE_STATE_START blocks recovery.
        opp.recover(&mut env);
        assert_eq!(opp.recover_step, RECOVER_DONE);

        // Finished opponent also skips recovery.
        env.race_state = RACE_STATE_RUN;
        opp.finished = true;
        opp.recover(&mut env);
        assert_eq!(opp.recover_step, RECOVER_DONE);
    }
}
