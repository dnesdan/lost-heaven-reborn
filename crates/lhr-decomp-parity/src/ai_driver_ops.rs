#![forbid(unsafe_code)]
//! `C_driver` AI vehicle driver operations (`Game.exe`), ported from `mafia-re`.
//!
//! Reference: `mafia-re` `game/ai/C_driver.h` and `game/ai/C_driver.cpp`:
//! - `0x3bd90` (`0x0043bd90`) `C_driver::C_driver` -> [`Driver::new`]
//! - `0x3bee0` (`0x0043bee0`) `C_driver::~C_driver` -> [`Driver::destroy`]
//! - `0x3bf70` (`0x0043bf70`) `C_driver::ComputeRadius` -> [`Driver::compute_radius`]
//! - `0x3c180` (`0x0043c180`) `C_driver::Reset` -> [`Driver::reset`]
//! - `0x3c350` (`0x0043c350`) `C_driver::SetCar` -> [`Driver::set_car`]
//! - `0x3f050` (`0x0043f050`) `C_driver::FillStartValues` -> [`Driver::fill_start_values`]
//! - `0x3f330` (`0x0043f330`) `C_driver::OptimizeNextCheckpoints` -> [`Driver::optimize_next_checkpoints`]
//! - `0x3f5b0` (`0x0043f5b0`) `C_driver::NevimJakToNazvat` -> [`Driver::nevim_jak_to_nazvat`]
//! - `0x3f920` (`0x0043f920`) `C_driver::TakNaCemToUbrzdim` -> [`Driver::tak_na_cem_to_ubrzdim`]
//! - `0x3f9f0` (`0x0043f9f0`) `C_driver::LastRouteInBrakePathPlusToleranciaLaskaASvoboda` -> [`Driver::last_route_in_brake_path_plus_tolerancia_laska_a_svoboda`]
//! - `0x3fba0` (`0x0043fba0`) `C_driver::MinSOld` -> [`Driver::min_s_old`]
//! - `0x3fc20` (`0x0043fc20`) `C_driver::LastRouteInBrakePath` -> [`Driver::last_route_in_brake_path`]
//! - `0x3fd40` (`0x0043fd40`) `C_driver::MinV` -> [`Driver::min_v`]
//! - `0x3ff30` (`0x0043ff30`) `C_driver::PathCorrection` -> [`Driver::path_correction`]
//! - `0x408b0` (`0x004408b0`) `C_driver::PrejezdZPruhuDoPruhuAParkovani` -> [`Driver::prejezd_z_pruhu_do_pruhu_a_parkovani`]
//! - `0x40f50` (`0x00440f50`) `C_driver::PredvidaciKoulePripPrejezduMeziPruhy` -> [`Driver::predvidaci_koule_prip_prejezdu_mezi_pruhy`]
//! - `0x41420` (`0x00441420`) `C_driver::PredvidaciKolize` -> [`Driver::predvidaci_kolize`]
//! - `0x42300` (`0x00442300`) `C_driver::SnizRychlostVzatacce` -> [`Driver::sniz_rychlost_vzatacce`]
//! - `0x426c0` (`0x004426c0`) `C_driver::UtekloPraseZase` -> [`Driver::uteklo_prase_zase`]
//! - `0x428c0` (`0x004428c0`) `C_driver::Zatoc` -> [`Driver::zatoc`]
//! - `0x42e30` (`0x00442e30`) `C_driver::DoLights` -> [`Driver::do_lights`]
//! - `0x430e0` (`0x004430e0`) `C_driver::DoSounds` -> [`Driver::do_sounds`]

// ---------------------------------------------------------------------------
// Constants (`C_driver.h`, `road_web.h`, `C_Vehicle.h`, `C_actor.h`, `game.h`)
// ---------------------------------------------------------------------------

/// Marginal-zero threshold from `ls3df/ls3df.h`.
pub const MRG_ZERO: f32 = 1e-8;

/// Straight-ahead sentinel turn radius from `C_driver::ComputeRadius`.
pub const TURN_RADIUS_STRAIGHT: f32 = 999_999.0;

/// Sentinel distance returned by `Vec3::distance_to_line` for a zero direction.
pub const DISTANCE_TO_LINE_NULL: f32 = -1e16;

/// `C_driver::state` bit flags (`C_driver.h:21-43`).
pub const DRIVER_STATE_REVERSING: u32 = 0x1;
pub const DRIVER_STATE_LANE_CHANGE: u32 = 0x2;
pub const DRIVER_STATE_SKIP_NODE: u32 = 0x4;
pub const DRIVER_STATE_PARKING: u32 = 0x8;
pub const DRIVER_STATE_REVERSE_TO_NODE: u32 = 0x10;
pub const DRIVER_STATE_SIGNAL_LEFT: u32 = 0x100;
pub const DRIVER_STATE_SIGNAL_RIGHT: u32 = 0x200;
pub const DRIVER_STATE_UNKNOWN_1000: u32 = 0x1000;
pub const DRIVER_STATE_CROSSING_PASSED: u32 = 0x1_0000;
pub const DRIVER_STATE_TURN_LEFT: u32 = 0x100_0000;
pub const DRIVER_STATE_TURN_RIGHT: u32 = 0x200_0000;
pub const DRIVER_STATE_BLOCKED: u32 = 0x4000_0000;
pub const DRIVER_STATE_ONCOMING: u32 = 0x8000_0000;

/// `C_driver::traffic_orders` bit flags (`C_driver.h:47-48`).
pub const DRIVER_ORDER_FORCE_LANE_CHANGE: i32 = 0x1;
pub const DRIVER_ORDER_PARK: i32 = 0x2;

/// `C_driver::flags` bit flags (`C_driver.h:49-52`).
pub const DRIVER_FLAGS_PARK_BLOCKED: u32 = 0x1;
pub const DRIVER_FLAGS_PARKED: u32 = 0x2;
pub const DRIVER_FLAGS_CHASED_IN_WAY: u32 = 0x1000;
pub const DRIVER_FLAGS_INSERTED_NODE: u32 = 0x1000_0000;

/// `C_driver::mode` values (`C_driver.h:55-57`).
pub const DRIVER_MODE_TRAFFIC: i32 = 0;
pub const DRIVER_MODE_CHASE: i32 = 1;
pub const DRIVER_MODE_RACE: i32 = 2;

/// `C_driver::signals` bit flags (`C_driver.h:84-88`).
pub const DRIVER_SIGNAL_LEFT: u32 = 0x1;
pub const DRIVER_SIGNAL_RIGHT: u32 = 0x2;
pub const DRIVER_SIGNAL_BRAKE: u32 = 0x100;
pub const DRIVER_SIGNAL_FLASH: u32 = 0x100_0000;
pub const DRIVER_SIGNAL_HORN: u32 = 0x200_0000;

/// Road node flags (`road_web.h:109-112`).
pub const NEARNODE_INDEX: u16 = 0x7fff;
pub const NEARNODE_FLAG: u16 = 0x8000;
pub const NEARNODE_NONE: u16 = 0xffff;

/// Semaphore color bitmasks (`game.h:48-50`) and 10-phase table (`C_driver.cpp:153`).
pub const SEMAPHORE_RED: i32 = 1;
pub const SEMAPHORE_ORANGE: i32 = 2;
pub const SEMAPHORE_GREEN: i32 = 4;

pub const SEMAPHORE_COLORS: [i32; 10] = [
    SEMAPHORE_RED,
    SEMAPHORE_RED,
    SEMAPHORE_RED,
    SEMAPHORE_RED,
    SEMAPHORE_RED,
    SEMAPHORE_GREEN,
    SEMAPHORE_GREEN,
    SEMAPHORE_GREEN,
    SEMAPHORE_GREEN,
    SEMAPHORE_ORANGE,
];

/// Vehicle detail and actor type constants (`C_Vehicle.h`, `C_actor.h`).
pub const VEHDETAIL_BODY_COLLS: i32 = 0x10;
pub const ACTOR_PLAYER: u32 = 2;
pub const ACTOR_CAR: u32 = 4;

/// Vehicle light bit flags (`C_Vehicle.h:275-288`).
pub const VLIGHT_INDICATOR_L: u32 = 0x1;
pub const VLIGHT_INDICATOR_R: u32 = 0x2;
pub const VLIGHT_INDICATOR_AUTO: u32 = 0x8;
pub const VLIGHT_LIGHT_L: u32 = 0x10;
pub const VLIGHT_LIGHT_R: u32 = 0x20;
pub const VLIGHT_LIGHT: u32 = 0x80;
pub const VLIGHT_BRAKE: u32 = 0x100;
pub const VLIGHT_BRAKE_AUTO: u32 = 0x800;
pub const VLIGHT_REVERSE: u32 = 0x1000;
pub const VLIGHT_REVERSE_AUTO: u32 = 0x8000;
pub const VLIGHT_MAIN: u32 = 0x1_0000;

/// Sentinel actor handle matching traffic mode's `(C_actor *)1`.
pub const ACTOR_ID_SENTINEL: u32 = 1;

// ---------------------------------------------------------------------------
// Math Primitives (`I3d_math.h` / `I3d_math.cpp`)
// ---------------------------------------------------------------------------

#[inline]
fn sanitize_f32(v: f32, fallback: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        fallback
    }
}

#[inline]
fn safe_curve_speed(grip: f32, radius: f32, mass: f32) -> f32 {
    if !grip.is_finite() || !radius.is_finite() || !mass.is_finite() || mass <= MRG_ZERO {
        return 1000.0;
    }
    let ratio = (grip * radius) / mass;
    if !ratio.is_finite() || ratio <= 0.0 {
        0.0
    } else {
        ratio.sqrt()
    }
}

#[inline]
fn semaphore_color(phase: usize) -> i32 {
    SEMAPHORE_COLORS
        .get(phase)
        .copied()
        .unwrap_or(SEMAPHORE_RED)
}

/// 2D vector matching `S_vector2`.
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
}

/// 3D vector matching `S_vector`.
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

    pub fn zero(&mut self) {
        self.x = 0.0;
        self.y = 0.0;
        self.z = 0.0;
    }

    pub fn add_vec(self, other: Self) -> Self {
        Self {
            x: self.x + other.x,
            y: self.y + other.y,
            z: self.z + other.z,
        }
    }

    pub fn sub_vec(self, other: Self) -> Self {
        Self {
            x: self.x - other.x,
            y: self.y - other.y,
            z: self.z - other.z,
        }
    }

    pub fn neg_vec(self) -> Self {
        Self {
            x: -self.x,
            y: -self.y,
            z: -self.z,
        }
    }

    pub fn scale(self, factor: f32) -> Self {
        Self {
            x: self.x * factor,
            y: self.y * factor,
            z: self.z * factor,
        }
    }

    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    pub fn cross(self, other: Self) -> Self {
        Self {
            x: self.y * other.z - self.z * other.y,
            y: self.z * other.x - self.x * other.z,
            z: self.x * other.y - self.y * other.x,
        }
    }

    pub fn square(self) -> f32 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }

    /// Mirrors `S_vector::Magnitude` (`I3d_math.h:220-228`).
    pub fn magnitude(self) -> f32 {
        let sq = self.square();
        if !sq.is_finite() || sq < MRG_ZERO {
            return 0.0;
        }
        if (sq - 1.0).abs() < MRG_ZERO {
            return 1.0;
        }
        sq.sqrt()
    }

    /// Mirrors `S_vector::Normalize` (`I3d_math.h:239-257`).
    pub fn normalize(&mut self) {
        let sq = self.square();
        if !sq.is_finite() {
            self.x = 0.0;
            self.y = 1.0;
            self.z = 0.0;
            return;
        }
        if (sq - 1.0).abs() < MRG_ZERO {
            return;
        }
        if sq < MRG_ZERO {
            if self.x != 0.0 {
                self.x = if self.x < 0.0 { -1.0 } else { 1.0 };
            } else if self.z != 0.0 {
                self.z = if self.z < 0.0 { -1.0 } else { 1.0 };
            } else {
                self.y = if self.y < 0.0 { -1.0 } else { 1.0 };
            }
            return;
        }
        let inv = 1.0 / sq.sqrt();
        self.x *= inv;
        self.y *= inv;
        self.z *= inv;
    }

    /// Mirrors `S_vector::AngleTo` (`I3d_math.cpp:802-809`).
    pub fn angle_to(self, other: Self) -> f32 {
        let denom = self.magnitude() * other.magnitude();
        if !denom.is_finite() || denom < MRG_ZERO {
            return 0.0;
        }
        let cos_val = self.dot(other) / denom;
        if !cos_val.is_finite() {
            return 0.0;
        }
        cos_val.clamp(-1.0, 1.0).acos()
    }

    /// Mirrors `S_vector::DistanceToLine` (`I3d_math.h:316-323`).
    pub fn distance_to_line(self, p: Self, dir: Self) -> f32 {
        let len_sq = dir.square();
        if !len_sq.is_finite() || len_sq < MRG_ZERO {
            return DISTANCE_TO_LINE_NULL;
        }
        let u = dir.dot(self.sub_vec(p)) / len_sq;
        if !u.is_finite() {
            return DISTANCE_TO_LINE_NULL;
        }
        p.add_vec(dir.scale(u)).sub_vec(self).magnitude()
    }
}

/// Row-major 4x4 affine matrix matching `S_matrix` (`v * m`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat4 {
    pub m: [[f32; 4]; 4],
}

impl Default for Mat4 {
    fn default() -> Self {
        Self::identity()
    }
}

impl Mat4 {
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

    /// Mirrors `S_vector::operator*(const S_matrix &m)` (`I3d_math.cpp:827-866`).
    pub fn transform_point(&self, v: Vec3) -> Vec3 {
        Vec3 {
            x: v.x * self.m[0][0] + v.y * self.m[1][0] + v.z * self.m[2][0] + self.m[3][0],
            y: v.x * self.m[0][1] + v.y * self.m[1][1] + v.z * self.m[2][1] + self.m[3][1],
            z: v.x * self.m[0][2] + v.y * self.m[1][2] + v.z * self.m[2][2] + self.m[3][2],
        }
    }
}

/// Deterministic MSVC-compatible LCG (`rand()` / `RAND_MAX = 32767`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DriverRng {
    seed: u32,
}

impl Default for DriverRng {
    fn default() -> Self {
        Self { seed: 1 }
    }
}

impl DriverRng {
    pub const RAND_MAX: u32 = 32_767;

    pub const fn new(seed: u32) -> Self {
        Self { seed }
    }

    pub fn next_raw(&mut self) -> u32 {
        self.seed = self.seed.wrapping_mul(214_013).wrapping_add(2_531_011);
        (self.seed >> 16) & Self::RAND_MAX
    }

    pub fn next_unit_f32(&mut self) -> f32 {
        (self.next_raw() as f32) / (Self::RAND_MAX as f32)
    }
}

/// Mirrors `TestSphereSphereInline` (`C_driver.cpp:1168-1190`).
pub fn test_sphere_sphere(p0: Vec3, d0: Vec3, r0: f32, p1: Vec3, d1: Vec3, r1: f32) -> f32 {
    let dp = p1.sub_vec(p0);
    let dv = d1.sub_vec(d0);
    let rr = (r0 + r1) * (r0 + r1);
    let dp_sq = dp.dot(dp);
    if !dp_sq.is_finite() || !rr.is_finite() {
        return -1.0;
    }
    if dp_sq <= rr {
        return 0.0;
    }
    let a = dv.dot(dv);
    if !a.is_finite() || a <= 0.0 {
        return -1.0;
    }
    let b = 2.0 * dv.dot(dp);
    let disc = b * b - 4.0 * a * (dp_sq - rr);
    if !disc.is_finite() {
        return -1.0;
    }
    if disc < 0.0 {
        return disc;
    }
    let s = disc.sqrt();
    let inv = 1.0 / (2.0 * a);
    let t1 = (s - b) * inv;
    let t2 = (-b - s) * inv;
    if t1 < t2 {
        t1
    } else {
        t2
    }
}

// ---------------------------------------------------------------------------
// Driver Auxiliary Types (`C_driver.h`, `g_c_glob.h`)
// ---------------------------------------------------------------------------

/// Mirrors `S_LOCKCROSS` (`C_driver.h:13-18`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LockCross {
    pub first: [[u8; 4]; 4],
    pub second: [[u8; 4]; 4],
    pub crossing: u16,
}

/// Mirrors `S_DRIVER_FLASH_LIGHTS` (`C_driver.h:67-73`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DriverFlashLights {
    pub on: [u16; 6],
    pub off: [u16; 6],
    pub count: u16,
    pub limit: u16,
}

/// Mirrors `S_DRIVER_FLASH_HORN` (`C_driver.h:75-81`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DriverFlashHorn {
    pub on: [u16; 4],
    pub off: [u16; 4],
    pub count: u16,
    pub limit: u16,
}

/// Mirrors `g_collision::gcol_CurveSphereStruct` (`g_c_glob.h:284-288`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CurveSphere {
    pub pos: Vec3,
    pub t: f32,
}

/// Mirrors `S_car_node` (`C_driver.h:94-123`).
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
    pub straight_count: Option<u8>,
    pub turn_count: Option<u8>,
    pub road_node: u16,
    pub semaphore_phase: Option<usize>,
    pub fixed: bool,
}

impl CarNode {
    #[inline]
    pub fn lane_slot(lane: u8) -> usize {
        (lane as usize).min(3)
    }

    #[inline]
    pub fn pos_at(&self, lane: u8) -> Vec3 {
        self.pos[Self::lane_slot(lane)]
    }

    #[inline]
    pub fn cur_pos(&self) -> Vec3 {
        self.pos_at(self.cur_lane)
    }

    #[inline]
    pub fn cur_distance(&self) -> f32 {
        self.distance[Self::lane_slot(self.cur_lane)]
    }
}

/// Actor snapshot returned by collision queries (`C_actor` / `C_car`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ObstacleActor {
    pub id: u32,
    pub actor_type: u32,
    pub pos: Vec3,
    pub dir: Vec3,
    pub velocity: Vec3,
}

/// Result of `C_actor::IsPossibleCollAll` as consumed by `C_driver`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CollisionHit {
    pub hit_pos: Vec3,
    pub actor: Option<ObstacleActor>,
}

/// Collision query boundary for `PrejezdZPruhuDoPruhuAParkovani` and `PredvidaciKolize`.
pub trait DriverCollisionQuery {
    /// Mirrors `car->IsPossibleCollAll(from, dir, radius, hit_pos, &actor)`.
    fn is_possible_coll_all(&mut self, from: Vec3, dir: Vec3, radius: f32) -> Option<CollisionHit>;

    /// Mirrors `CRacing->TestniPredvidaciKolize(car, driver)`.
    fn test_race_predictive_collision(&mut self, car_id: u32) -> Option<ObstacleActor>;
}

/// No-op collision query that reports clear paths.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoopCollisionQuery;

impl DriverCollisionQuery for NoopCollisionQuery {
    fn is_possible_coll_all(
        &mut self,
        _from: Vec3,
        _dir: Vec3,
        _radius: f32,
    ) -> Option<CollisionHit> {
        None
    }

    fn test_race_predictive_collision(&mut self, _car_id: u32) -> Option<ObstacleActor> {
        None
    }
}

/// Safe Rust representation of the `C_car` / `C_Vehicle` state read and mutated by `C_driver`.
#[derive(Clone, Debug, PartialEq)]
pub struct DriverCarState {
    pub id: u32,
    pub dir: Vec3,
    pub model_dir: Vec3,
    pub model_right: Vec3,
    pub model_up: Vec3,
    pub world_pos: Vec3,
    pub ai_point_front_world: Vec3,
    pub ai_point_back_world: Vec3,
    pub velocity: Vec3,
    pub angular_velocity: Vec3,
    pub inv_model_matrix: Mat4,
    pub wheel_ground_velocities: [Vec3; 4],
    pub num_wheels: usize,
    pub vehicle_size: Vec3,
    pub vehicle_size_2: Vec3,
    pub pivot_pos: Vec3,
    pub pivot_pos_2: Vec3,
    pub mass: f32,
    pub speed: f32,
    pub steer_max: f32,
    pub min_turn_radius: f32,
    pub side_force_max: f32,
    pub brake_force_max: f32,
    pub forward_force_max: f32,
    pub gear: i32,
    pub clutch: f32,
    pub handbrake: bool,
    pub horn: bool,
    pub driver_killed: bool,
    pub lights: u32,
    pub main_lights_manual: bool,
    pub blink_on_time: f32,
    pub blink_off_time: f32,
    pub lane_change: bool,
    pub lane_change_pos: Vec3,
    pub steer_point: Vec3,
    pub steer_to_point: bool,
}

impl Default for DriverCarState {
    fn default() -> Self {
        Self {
            id: 100,
            dir: Vec3::new(0.0, 0.0, 1.0),
            model_dir: Vec3::new(0.0, 0.0, 1.0),
            model_right: Vec3::new(1.0, 0.0, 0.0),
            model_up: Vec3::new(0.0, 1.0, 0.0),
            world_pos: Vec3::ZERO,
            ai_point_front_world: Vec3::ZERO,
            ai_point_back_world: Vec3::ZERO,
            velocity: Vec3::ZERO,
            angular_velocity: Vec3::ZERO,
            inv_model_matrix: Mat4::identity(),
            wheel_ground_velocities: [Vec3::new(0.0, 0.0, 1.0); 4],
            num_wheels: 4,
            vehicle_size: Vec3::new(1.8, 1.5, 4.4),
            vehicle_size_2: Vec3::new(1.8, 1.5, 4.4),
            pivot_pos: Vec3::new(0.9, 0.75, 2.2),
            pivot_pos_2: Vec3::new(0.9, 0.75, 2.2),
            mass: 1200.0,
            speed: 0.0,
            steer_max: 0.6,
            min_turn_radius: 5.0,
            side_force_max: 9000.0,
            brake_force_max: 8000.0,
            forward_force_max: 7000.0,
            gear: 1,
            clutch: 1.0,
            handbrake: false,
            horn: false,
            driver_killed: false,
            lights: 0,
            main_lights_manual: false,
            blink_on_time: 0.5,
            blink_off_time: 0.4,
            lane_change: false,
            lane_change_pos: Vec3::ZERO,
            steer_point: Vec3::ZERO,
            steer_to_point: false,
        }
    }
}

impl DriverCarState {
    pub fn get_vehicle_size(&self, second: bool) -> Vec3 {
        if second {
            self.vehicle_size_2
        } else {
            self.vehicle_size
        }
    }

    pub fn get_vehicle_pivot_pos(&self, second: bool) -> Vec3 {
        if second {
            self.pivot_pos_2
        } else {
            self.pivot_pos
        }
    }

    pub fn get_ai_pos(&self, front: bool) -> Vec3 {
        if front {
            self.ai_point_front_world
        } else {
            self.ai_point_back_world
        }
    }

    pub fn get_inv_model_matrix(&self, _update: bool) -> Mat4 {
        self.inv_model_matrix
    }

    pub fn wheel_ground_velocity(&self, index: usize) -> Option<Vec3> {
        if index < self.num_wheels && index < self.wheel_ground_velocities.len() {
            Some(self.wheel_ground_velocities[index])
        } else {
            None
        }
    }

    pub fn set_gear(&mut self, gear: i32) {
        self.gear = gear;
    }

    pub fn set_clutch(&mut self, clutch: f32) {
        self.clutch = clutch;
    }

    pub fn set_handbrake(&mut self, on: bool) {
        self.handbrake = on;
    }

    pub fn set_horn(&mut self, on: bool) {
        self.horn = on;
    }

    pub fn set_lane_change(&mut self, on: bool) {
        self.lane_change = on;
    }

    pub fn set_lane_change_pos(&mut self, pos: Vec3) {
        self.lane_change_pos = pos;
    }

    pub fn set_steer_point(&mut self, point: Vec3) {
        self.steer_point = point;
    }

    pub fn set_steer_to_point(&mut self, on: bool) {
        self.steer_to_point = on;
    }

    pub fn set_blink_times(&mut self, on: f32, off: f32) {
        self.blink_off_time = off;
        self.blink_on_time = on;
    }

    pub fn set_indicator_auto(&mut self, on: bool) {
        if on {
            self.lights |= VLIGHT_INDICATOR_AUTO;
        } else {
            self.lights &= !VLIGHT_INDICATOR_AUTO;
        }
    }

    pub fn set_brake_light_auto(&mut self, on: bool) {
        if on {
            self.lights |= VLIGHT_BRAKE_AUTO;
        } else {
            self.lights &= !VLIGHT_BRAKE_AUTO;
        }
    }

    pub fn set_reverse_light_auto(&mut self, on: bool) {
        if on {
            self.lights |= VLIGHT_REVERSE_AUTO;
        } else {
            self.lights &= !VLIGHT_REVERSE_AUTO;
        }
    }

    pub fn set_brake_light(&mut self, on: bool) {
        if (self.lights & VLIGHT_BRAKE_AUTO) != 0 {
            return;
        }
        if on {
            self.lights |= VLIGHT_BRAKE;
        } else {
            self.lights &= !VLIGHT_BRAKE;
        }
    }

    pub fn set_indicator_l(&mut self, on: bool) {
        if (self.lights & VLIGHT_INDICATOR_AUTO) != 0 {
            return;
        }
        if on {
            self.lights |= VLIGHT_INDICATOR_L;
        } else {
            self.lights &= !VLIGHT_INDICATOR_L;
        }
    }

    pub fn set_indicator_r(&mut self, on: bool) {
        if (self.lights & VLIGHT_INDICATOR_AUTO) != 0 {
            return;
        }
        if on {
            self.lights |= VLIGHT_INDICATOR_R;
        } else {
            self.lights &= !VLIGHT_INDICATOR_R;
        }
    }

    pub fn set_main_lights(&mut self, on: bool) {
        if on {
            self.lights |= VLIGHT_MAIN;
        } else {
            self.lights &= !VLIGHT_MAIN;
        }
    }

    pub fn set_main_lights_manual(&mut self, on: bool) {
        self.main_lights_manual = on;
    }
}

// ---------------------------------------------------------------------------
// `C_driver` State & Methods (`game/ai/C_driver.h`, `game/ai/C_driver.cpp`)
// ---------------------------------------------------------------------------

/// Port of `C_driver` (`C_driver.h:129-482`).
#[derive(Clone, Debug, PartialEq)]
pub struct Driver {
    pub curve: Vec<CurveSphere>,
    pub car_id: Option<u32>,
    pub least_brake_share: f32,
    pub brake_share: f32,
    pub front_probe: Vec3,
    pub rear_probe: Vec3,
    pub probe_radius: f32,
    pub node_distance: f32,
    pub brake_distance: f32,
    pub hit_pos: Vec3,
    pub look_ahead: Vec3,
    pub look_from: Vec3,
    pub num_nodes: u32,
    pub following_node: i32,
    pub target_pos: Vec3,
    pub inserted_node: u32,
    pub power_coeff: f32,
    pub hidden_power_coeff: f32,
    pub power_factor: f32,
    pub to_target: Vec3,
    pub forward: Vec3,
    pub side: Vec3,
    pub up: Vec3,
    pub car_pos: Vec3,
    pub steer_dir: Vec3,
    pub brake: f32,
    pub curve_point: Vec3,
    pub brake_force: f32,
    pub braking_force: f32,
    pub least_brake_force: f32,
    pub forward_force: f32,
    pub grip: f32,
    pub brake_force_max: f32,
    pub throttle: f32,
    pub brake_node: i32,
    pub last_look_ahead: Vec3,
    pub last_look_from: Vec3,
    pub prev_pos: Vec3,
    pub lights_flash: DriverFlashLights,
    pub horn_flash: DriverFlashHorn,
    pub path: Vec<CarNode>,
    pub next_node: u32,
    pub prev_node: i32,
    pub path_ending: bool,
    pub speed_limit: f32,
    pub unknown_180: i32,
    pub end_lane: i32,
    pub end_conn: u16,
    pub road_conn: u16,
    pub road_crossing: u16,
    pub end_dir: Vec2,
    pub state: u32,
    pub blocking_car: Option<u32>,
    pub lane_blocker: Option<u32>,
    pub lock_crosses: Vec<LockCross>,
    pub tolerance_node: i32,
    pub max_speed: f32,
    pub car_axis: i32,
    pub speed_factor: f32,
    pub speed_factor_period: f32,
    pub speed_factor_time: f32,
    pub lane_change_distance: f32,
    pub traffic_orders: i32,
    pub flags: u32,
    pub steer: f32,
    pub signals: u32,
    pub stopped_time: u32,
    pub flash_time: u32,
    pub flash_index: u16,
    pub horn_time: u32,
    pub horn_index: u16,
    pub ignored_target: Option<u32>,
    pub ignored_chased: Option<u32>,
    pub chased: Option<u32>,
    pub mode: i32,
    pub clear_time: u32,
    pub brake_path: f32,
    pub follow_path: bool,
    pub end_speed: f32,
    pub drive_time: i32,
    pub moving_time: u32,
    pub stop_node: i32,
    pub road_speeds: bool,
    pub rng: DriverRng,
}

impl Default for Driver {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Driver {
    fn drop(&mut self) {
        self.destroy();
    }
}

impl Driver {
    #[inline]
    fn effective_num_nodes(&self) -> u32 {
        let len = self.path.len().min(u32::MAX as usize) as u32;
        if self.num_nodes > 0 && self.num_nodes <= len {
            self.num_nodes
        } else {
            len
        }
    }

    /// `C_driver::C_driver` (`0x3bd90` / `0x0043bd90`, `C_driver.cpp:20-57`).
    pub fn new() -> Self {
        Self {
            curve: Vec::new(),
            car_id: None,
            least_brake_share: 0.4,
            brake_share: 0.7,
            front_probe: Vec3::ZERO,
            rear_probe: Vec3::ZERO,
            probe_radius: 0.0,
            node_distance: 0.0,
            brake_distance: 0.0,
            hit_pos: Vec3::ZERO,
            look_ahead: Vec3::ZERO,
            look_from: Vec3::ZERO,
            num_nodes: 0,
            following_node: 0,
            target_pos: Vec3::ZERO,
            inserted_node: 0,
            power_coeff: 1.0,
            hidden_power_coeff: 1.0,
            power_factor: 1.0,
            to_target: Vec3::ZERO,
            forward: Vec3::ZERO,
            side: Vec3::ZERO,
            up: Vec3::ZERO,
            car_pos: Vec3::ZERO,
            steer_dir: Vec3::ZERO,
            brake: 0.0,
            curve_point: Vec3::ZERO,
            brake_force: 0.0,
            braking_force: 0.0,
            least_brake_force: 0.0,
            forward_force: 0.0,
            grip: 0.0,
            brake_force_max: 0.0,
            throttle: 0.0,
            brake_node: 0,
            last_look_ahead: Vec3::ZERO,
            last_look_from: Vec3::ZERO,
            prev_pos: Vec3::ZERO,
            lights_flash: DriverFlashLights::default(),
            horn_flash: DriverFlashHorn::default(),
            path: Vec::new(),
            next_node: 0,
            prev_node: 0,
            path_ending: false,
            speed_limit: 17.0,
            unknown_180: 0,
            end_lane: 0,
            end_conn: 0,
            road_conn: 0,
            road_crossing: 0,
            end_dir: Vec2::ZERO,
            state: 0,
            blocking_car: None,
            lane_blocker: None,
            lock_crosses: Vec::new(),
            tolerance_node: 0,
            max_speed: 0.0,
            car_axis: 0,
            speed_factor: 1.0,
            speed_factor_period: 5000.0,
            speed_factor_time: 0.0,
            lane_change_distance: 30.0,
            traffic_orders: 0,
            flags: 0,
            steer: 0.0,
            signals: 0,
            stopped_time: 0,
            flash_time: 0,
            flash_index: 0,
            horn_time: 0,
            horn_index: 0,
            ignored_target: None,
            ignored_chased: None,
            chased: None,
            mode: DRIVER_MODE_TRAFFIC,
            clear_time: 2000,
            brake_path: 0.0,
            follow_path: true,
            end_speed: 0.0,
            drive_time: 1,
            moving_time: 0,
            stop_node: -1,
            road_speeds: false,
            rng: DriverRng::default(),
        }
    }

    /// `C_driver::~C_driver` (`0x3bee0` / `0x0043bee0`, `C_driver.cpp:60-63`).
    pub fn destroy(&mut self) {
        self.path.clear();
        self.curve.clear();
        self.lock_crosses.clear();
        self.num_nodes = 0;
    }

    /// `C_driver::ComputeRadius` (`0x3bf70` / `0x0043bf70`, `C_driver.cpp:69-93`).
    pub fn compute_radius(&mut self, car: &DriverCarState, _from: i32, _to: i32) {
        if self.path.is_empty() {
            return;
        }
        let mut i = self.next_node as usize;
        if i >= self.path.len() {
            return;
        }
        let last = self.path.len() - 1;
        let mut dir = car.dir;
        while i < last {
            let v = self.path[i].cur_pos().sub_vec(self.path[i + 1].cur_pos());
            let mut len = v.magnitude();
            if len > self.path[i].reach_radius {
                len = self.path[i].reach_radius;
            }
            let mut angle = v.angle_to(dir);
            if angle < 3.05 {
                if angle < 1.57 && self.mode == DRIVER_MODE_CHASE {
                    angle = 1.57;
                }
                if angle < 0.034 {
                    angle = 0.034;
                }
                let radius = (angle * 0.5 - 0.0001).tan() * len;
                self.path[i].turn_radius = if radius.is_finite() {
                    radius
                } else {
                    TURN_RADIUS_STRAIGHT
                };
            } else {
                self.path[i].turn_radius = TURN_RADIUS_STRAIGHT;
            }
            dir = v.neg_vec();
            i += 1;
        }
        self.path[i].turn_radius = TURN_RADIUS_STRAIGHT;
    }

    /// `C_driver::Reset` (`0x3c180` / `0x0043c180`, `C_driver.cpp:98-128`).
    pub fn reset(&mut self, car: &mut DriverCarState) {
        if !self.path.is_empty() {
            self.prev_pos = self.path[0].cur_pos();
        } else {
            self.prev_pos.zero();
        }
        self.lane_change_distance = 30.0;
        car.set_lane_change(false);
        self.state = 0;
        self.flags = 0;
        self.traffic_orders = 0;
        car.set_indicator_auto(false);
        car.set_brake_light_auto(false);
        car.set_reverse_light_auto(true);
        car.set_brake_light(false);
        car.set_indicator_l(false);
        car.set_indicator_r(false);
        let rb = self.rng.next_unit_f32();
        let b = rb * 0.4 + 0.2;
        let ra = self.rng.next_unit_f32();
        car.set_blink_times(ra * 0.4 + 0.3, b);
        self.signals = 0;
        self.brake_path = 0.0;
        self.end_speed = 0.0;
        self.drive_time = 1;
        self.moving_time = 0;
        self.power_factor = 1.0;
        self.power_coeff = 1.0;
        self.hidden_power_coeff = 1.0;
        self.road_speeds = false;
    }

    /// `C_driver::SetCar` (`0x3c350` / `0x0043c350`, `C_driver.cpp:133-149`).
    pub fn set_car(&mut self, car: &mut DriverCarState) {
        self.car_id = Some(car.id);
        let size = car.get_vehicle_size(false);
        let sx = sanitize_f32(size.x, 0.0);
        let sy = sanitize_f32(size.y, 0.0);
        let sz = sanitize_f32(size.z, 0.0);
        let mut r = sx;
        if sy < r {
            r = sy;
        }
        if sz < r {
            r = sz;
        }
        self.probe_radius = r * 0.7;
        let pivot = car.get_vehicle_pivot_pos(false);
        self.front_probe = Vec3::new(sx * 0.5, sy * 0.5, sz - self.probe_radius).sub_vec(pivot);
        self.rear_probe = Vec3::new(sx * 0.5, sy * 0.5, self.probe_radius).sub_vec(pivot);
        car.set_gear(1);
        self.stop_node = -1;
    }

    /// `C_driver::FillStartValues` (`0x3f050` / `0x0043f050`, `C_driver.cpp:745-795`).
    pub fn fill_start_values(&mut self, car: &DriverCarState, time: i32, first: bool) {
        let n = self.effective_num_nodes();
        if n == 0 || self.next_node >= n {
            return;
        }
        self.num_nodes = n;
        self.prev_node = if self.next_node == 0 {
            (n - 1) as i32
        } else {
            (self.next_node - 1) as i32
        };
        let mut fol = (self.next_node as i64).saturating_add(1);
        if fol >= n as i64 {
            fol = 0;
        }
        self.following_node = fol as i32;

        if self.mode == DRIVER_MODE_TRAFFIC {
            self.speed_factor_time += time as f32;
            if self.speed_factor_time > self.speed_factor_period {
                self.speed_factor_time = 0.0;
                let r = (self.rng.next_raw() % 100) as f32 * 0.01;
                self.speed_factor = r * 0.35 + 0.65;
            }
            self.speed_limit = self.path[self.next_node as usize].speed * self.speed_factor;
        } else {
            self.speed_limit = 1000.0;
        }

        self.compute_radius(car, 0, 0);

        self.brake_force_max = sanitize_f32(car.brake_force_max, 0.0);
        self.grip = sanitize_f32(car.side_force_max, 0.0);
        self.forward_force = sanitize_f32(car.forward_force_max, 0.0);
        self.brake_force = self.forward_force;

        if self.brake_force > self.grip {
            let limit = self.grip * 0.9;
            if self.brake_force.abs() > MRG_ZERO {
                self.brake_force = (limit / self.brake_force) * self.brake_force;
            } else {
                self.brake_force = limit;
            }
        }
        if self.brake_force < 1.0 {
            self.brake_force = 1.0;
        }
        if self.brake_force > self.brake_force_max {
            let limit = self.brake_force_max * 0.9;
            if self.brake_force.abs() > MRG_ZERO {
                self.brake_force = (limit / self.brake_force) * self.brake_force;
            } else {
                self.brake_force = limit;
            }
        }
        if self.brake_force < 1.0 {
            self.brake_force = 1.0;
        }

        self.braking_force = self.brake_share * self.brake_force;
        self.least_brake_force = self.least_brake_share * self.brake_force;
        self.forward = car.dir;
        self.up = car.model_up;
        self.side = car.model_right;
        self.car_pos = car.get_ai_pos(first);

        let prev_idx = self.prev_node as usize;
        let next_idx = self.next_node as usize;
        if (self.path[prev_idx].road_node & NEARNODE_FLAG) != 0
            && (self.path[next_idx].road_node & NEARNODE_FLAG) != 0
        {
            self.target_pos = self.path[next_idx].pos_at(self.path[prev_idx].cur_lane);
        } else {
            self.target_pos = self.path[next_idx].cur_pos();
        }
        self.to_target = self.target_pos.sub_vec(self.car_pos);
    }

    /// `C_driver::OptimizeNextCheckpoints` (`0x3f330` / `0x0043f330`, `C_driver.cpp:800-824`).
    pub fn optimize_next_checkpoints(&mut self, car: &DriverCarState) {
        let n = self.effective_num_nodes();
        if n == 0
            || self.prev_node < 0
            || (self.prev_node as u32) >= n
            || self.next_node >= n
            || self.following_node < 0
            || (self.following_node as u32) >= n
        {
            return;
        }
        let prev_idx = self.prev_node as usize;
        let next_idx = self.next_node as usize;
        let fol_idx = self.following_node as usize;

        self.prev_pos = self.path[prev_idx].cur_pos();
        if (self.state & (DRIVER_STATE_REVERSING | DRIVER_STATE_REVERSE_TO_NODE)) == 0
            && (self.flags & DRIVER_FLAGS_INSERTED_NODE) == 0
        {
            if self.to_target.dot(self.forward) < 0.0
                && self.path[fol_idx]
                    .cur_pos()
                    .sub_vec(self.car_pos)
                    .dot(self.forward)
                    > 0.0
                && self.path[prev_idx]
                    .cur_pos()
                    .sub_vec(self.car_pos)
                    .dot(self.to_target)
                    > 0.0
            {
                self.state |= DRIVER_STATE_SKIP_NODE;
            }
            if (self.mode == DRIVER_MODE_CHASE
                || (self.mode == DRIVER_MODE_RACE && !self.path[next_idx].priority))
                && self.next_node < n - 1
            {
                let vel = car.velocity;
                let angle = self.to_target.angle_to(vel);
                let angle2 = vel.angle_to(self.path[fol_idx].cur_pos().sub_vec(self.car_pos));
                if angle > 0.7 && angle > angle2 && self.to_target.square() < 900.0 {
                    self.state |= DRIVER_STATE_SKIP_NODE;
                }
            }
        }
    }

    /// `C_driver::NevimJakToNazvat` (`0x3f5b0` / `0x0043f5b0`, `C_driver.cpp:830-876`).
    pub fn nevim_jak_to_nazvat(&mut self) {
        let n = self.effective_num_nodes();
        if n == 0 || self.next_node >= n || self.prev_node < 0 || (self.prev_node as u32) >= n {
            return;
        }
        let next_idx = self.next_node as usize;
        let prev_idx = self.prev_node as usize;
        let skip = (self.state & DRIVER_STATE_SKIP_NODE) != 0;

        if self.to_target.magnitude() < self.path[next_idx].reach_radius || skip {
            let waiting_semaphore = !skip
                && self.path[next_idx]
                    .semaphore_phase
                    .map(|p| (semaphore_color(p) & SEMAPHORE_GREEN) == 0)
                    .unwrap_or(false);
            let waiting_straight = !skip
                && (self.state & (DRIVER_STATE_SIGNAL_LEFT | DRIVER_STATE_SIGNAL_RIGHT)) == 0
                && self.path[next_idx]
                    .straight_count
                    .map(|c| c > 0)
                    .unwrap_or(false);
            let waiting_turn = !skip
                && (self.state & (DRIVER_STATE_SIGNAL_LEFT | DRIVER_STATE_SIGNAL_RIGHT)) != 0
                && self.path[next_idx]
                    .turn_count
                    .map(|c| c > 0)
                    .unwrap_or(false);
            let waiting_stop = self.stop_node == self.next_node as i32;

            if waiting_semaphore || waiting_straight || waiting_turn || waiting_stop {
                self.throttle = 0.0;
            } else {
                if (self.path[prev_idx].road_node & NEARNODE_FLAG) == 0 {
                    self.state |= DRIVER_STATE_CROSSING_PASSED;
                    self.signals &= !(DRIVER_SIGNAL_LEFT | DRIVER_SIGNAL_RIGHT);
                }
                self.next_node = self.next_node.wrapping_add(1);
                if self.next_node >= n {
                    self.next_node = 0;
                }
                self.prev_node = if self.next_node == 0 {
                    (n - 1) as i32
                } else {
                    (self.next_node - 1) as i32
                };
                let new_prev = self.prev_node as usize;
                let new_next = self.next_node as usize;
                if (self.path[new_prev].road_node & NEARNODE_FLAG) != 0 {
                    self.target_pos = self.path[new_next].pos_at(self.path[new_prev].cur_lane);
                } else {
                    self.target_pos = self.path[new_next].cur_pos();
                }
                self.to_target = self.target_pos.sub_vec(self.car_pos);
                if self.path[new_next].cur_lane != self.path[new_prev].cur_lane {
                    let len = self.path[new_prev]
                        .pos_at(self.path[new_next].cur_lane)
                        .sub_vec(self.target_pos)
                        .magnitude();
                    let pct = ((self.rng.next_raw() % 40) + 20) as f32;
                    self.lane_change_distance = pct * len * 0.01;
                    if self.lane_change_distance < 25.0 {
                        self.lane_change_distance = 25.0;
                    }
                }
                self.prev_pos = self.path[new_prev].cur_pos();
            }
            self.state &= !DRIVER_STATE_SKIP_NODE;
        }
        if self.next_node.saturating_add(2) >= n {
            self.path_ending = true;
        }
    }

    /// `C_driver::TakNaCemToUbrzdim` (`0x3f920` / `0x0043f920`, `C_driver.cpp:880-896`).
    pub fn tak_na_cem_to_ubrzdim(&mut self, car: &DriverCarState) {
        let mut v = self.forward;
        v.y = 0.0;
        let mass = sanitize_f32(car.mass, 0.0);
        let mut force = v.angle_to(self.forward).sin() * mass * 10.0;
        if self.forward.y < 0.0 {
            force = -force;
        }
        let a = force + sanitize_f32(self.braking_force, 0.0);
        if a > 0.1 && mass > MRG_ZERO {
            let decel = a / mass;
            if decel.is_finite() && decel > MRG_ZERO {
                let speed = sanitize_f32(car.speed, 0.0);
                self.node_distance = speed / decel;
                self.brake_distance = (self.node_distance * self.node_distance * decel * 0.5) * 1.1;
                if !self.node_distance.is_finite() || !self.brake_distance.is_finite() {
                    self.node_distance = 1e9;
                    self.brake_distance = 1e9;
                }
            } else {
                self.node_distance = 1e9;
                self.brake_distance = 1e9;
            }
        } else {
            self.node_distance = 1e9;
            self.brake_distance = 1e9;
        }
    }

    /// `C_driver::LastRouteInBrakePathPlusToleranciaLaskaASvoboda` (`0x3f9f0` / `0x0043f9f0`, `C_driver.cpp:900-921`).
    pub fn last_route_in_brake_path_plus_tolerancia_laska_a_svoboda(&mut self, tolerance: f32) {
        let n = self.effective_num_nodes();
        self.tolerance_node = self.prev_node;
        let limit = sanitize_f32(tolerance, 0.0) + sanitize_f32(self.brake_distance, 0.0);
        let mut len = self.to_target.magnitude();
        if len < limit && n >= 2 {
            let mut i = self.next_node as usize;
            let last = (n - 1) as usize;
            while i < last {
                len += self.path[i + 1]
                    .cur_pos()
                    .sub_vec(self.path[i].cur_pos())
                    .magnitude();
                self.tolerance_node = self.tolerance_node.saturating_add(1);
                if len > limit {
                    break;
                }
                i += 1;
            }
        }
        if self.tolerance_node < 0 {
            self.tolerance_node = 0;
        }
    }

    /// `C_driver::MinSOld` (`0x3fba0` / `0x0043fba0`, `C_driver.cpp:925-939`).
    pub fn min_s_old(&mut self, s: f32) {
        if !s.is_finite() || !self.brake_distance.is_finite() {
            return;
        }
        if !self.brake_path.is_finite() {
            self.brake_path = self.brake_distance;
            return;
        }
        if self.brake_path < self.brake_distance {
            self.brake_path += s * 5.0;
            if self.brake_path > self.brake_distance {
                self.brake_path = self.brake_distance;
            }
        } else if self.brake_path > self.brake_distance {
            self.brake_path -= s * 15.0;
            if self.brake_path < self.brake_distance {
                self.brake_path = self.brake_distance;
            }
        }
    }

    /// `C_driver::LastRouteInBrakePath` (`0x3fc20` / `0x0043fc20`, `C_driver.cpp:943-960`).
    pub fn last_route_in_brake_path(&mut self, car: &DriverCarState) -> f32 {
        let n = self.effective_num_nodes();
        let mut len = self.to_target.magnitude();
        self.brake_node = self.next_node as i32;
        if len < self.brake_path && n > 0 {
            let mut i = self.next_node.saturating_add(1);
            while i < n {
                len += self.path[i as usize].cur_distance();
                self.brake_node = i as i32;
                if len > self.brake_path {
                    break;
                }
                i += 1;
            }
            if car.speed > 3.0 && self.brake_node >= (n as i32) - 1 {
                self.path_ending = true;
            }
        }
        len
    }

    /// `C_driver::MinV` (`0x3fd40` / `0x0043fd40`, `C_driver.cpp:965-1007`).
    pub fn min_v(&mut self, car: &DriverCarState) {
        let n = self.effective_num_nodes();
        self.max_speed = 1000.0;
        let mut first = 1000.0_f32;
        if n == 0 || self.next_node >= n {
            return;
        }
        let mass = sanitize_f32(car.mass, 0.0);
        if self.brake_node >= 0 && self.brake_node < (n as i32) - 1 {
            let mut i = self.next_node as i32;
            while i <= self.brake_node {
                let node = &self.path[i as usize];
                if self.mode != DRIVER_MODE_TRAFFIC && !self.road_speeds {
                    if node.turn_radius > 4.0 {
                        let mut v = safe_curve_speed(self.grip, node.turn_radius, mass);
                        if self.mode == DRIVER_MODE_RACE && node.speed - v < 500.0 {
                            v = node.speed;
                        }
                        if v < self.max_speed {
                            self.max_speed = v;
                        }
                    } else if self.max_speed > 5.0 {
                        self.max_speed = 5.0;
                    }
                } else {
                    if self.max_speed > node.speed {
                        self.max_speed = node.speed;
                    }
                    if node.turn_radius > 4.0 {
                        let v = safe_curve_speed(self.grip, node.turn_radius, mass);
                        if v < self.max_speed {
                            self.max_speed = v;
                        }
                    } else if self.max_speed > 5.0 {
                        self.max_speed = 5.0;
                    }
                }
                if i == self.next_node as i32 {
                    first = self.max_speed;
                }
                i += 1;
            }
        }
        self.node_distance =
            self.to_target.magnitude() - self.path[self.next_node as usize].reach_radius;
        if self.node_distance > self.brake_path {
            self.max_speed = first;
        }
    }

    /// `C_driver::PathCorrection` (`0x3ff30` / `0x0043ff30`, `C_driver.cpp:1012-1066`).
    pub fn path_correction(&mut self) {
        let n = self.effective_num_nodes();
        if n == 0 || self.next_node >= n {
            return;
        }
        let next_idx = self.next_node as usize;
        let dist = self.car_pos.sub_vec(self.target_pos).magnitude();
        let mut acc = dist;

        if self.path[next_idx].priority && self.mode == DRIVER_MODE_RACE {
            if dist > 10.0 {
                let mut dir = self.prev_pos.sub_vec(self.target_pos);
                dir.normalize();
                self.target_pos = self.target_pos.add_vec(dir.scale(dist - 10.0));
            }
        } else if self.mode != DRIVER_MODE_TRAFFIC
            && (self.flags & DRIVER_FLAGS_INSERTED_NODE) == 0
            && self.follow_path
        {
            let mut i = next_idx;
            let last = (n - 1) as usize;
            if dist < 10.0 && i < last {
                loop {
                    acc += self.path[i + 1]
                        .cur_pos()
                        .sub_vec(self.path[i].cur_pos())
                        .magnitude();
                    if acc >= 10.0 {
                        break;
                    }
                    i += 1;
                    if i >= last {
                        break;
                    }
                }
                if acc >= 10.0 {
                    let mut dir = self.path[i].cur_pos().sub_vec(self.path[i + 1].cur_pos());
                    dir.normalize();
                    self.target_pos = dir.scale(acc - 10.0).add_vec(self.path[i + 1].cur_pos());
                } else {
                    self.target_pos = self.path[i].cur_pos();
                }
            } else {
                let mut dir = self.prev_pos.sub_vec(self.target_pos);
                dir.normalize();
                self.target_pos = self.target_pos.add_vec(dir.scale(dist - 10.0));
            }
        } else {
            let v = self.prev_pos.sub_vec(self.target_pos);
            let mut dir = v;
            if dist > 11.0 && v.square() > dist * dist {
                dir.normalize();
                self.target_pos = dir.scale(dist - 6.0).add_vec(self.target_pos);
            }
        }
    }

    /// `C_driver::PrejezdZPruhuDoPruhuAParkovani` (`0x408b0` / `0x004408b0`, `C_driver.cpp:1071-1126`).
    pub fn prejezd_z_pruhu_do_pruhu_a_parkovani(&mut self, query: &mut dyn DriverCollisionQuery) {
        let n = self.effective_num_nodes();
        if n == 0 || self.next_node >= n || self.prev_node < 0 || (self.prev_node as u32) >= n {
            return;
        }
        let next_idx = self.next_node as usize;
        let prev_idx = self.prev_node as usize;
        let next_lane = self.path[next_idx].cur_lane;
        let prev_lane = self.path[prev_idx].cur_lane;
        let next_pos = self.path[next_idx].pos_at(next_lane);
        let to_car = self.car_pos.sub_vec(next_pos);
        let step = self.path[prev_idx].pos_at(next_lane).sub_vec(next_pos);
        self.lane_blocker = None;

        if next_lane != prev_lane
            && (self.path[next_idx].road_node & NEARNODE_FLAG) != 0
            && self.next_node > 0
            && self.lane_change_distance * self.lane_change_distance > to_car.square()
        {
            if (self.signals & (DRIVER_SIGNAL_LEFT | DRIVER_SIGNAL_RIGHT)) == 0 {
                self.signals &= !(DRIVER_SIGNAL_LEFT | DRIVER_SIGNAL_RIGHT);
                if next_lane < prev_lane {
                    self.signals |= DRIVER_SIGNAL_LEFT;
                } else {
                    self.signals |= DRIVER_SIGNAL_RIGHT;
                }
            }
            self.look_ahead = step;
            self.look_ahead.normalize();
            if (self.traffic_orders & DRIVER_ORDER_PARK) != 0 {
                self.look_from = next_pos;
                self.look_ahead = self.look_ahead.scale(to_car.magnitude() + 2.0);
            } else {
                self.look_ahead = self
                    .look_ahead
                    .scale(self.car_pos.sub_vec(self.target_pos).magnitude() + 2.0);
                self.look_from = self.target_pos;
            }
            let force_change = (self.traffic_orders & DRIVER_ORDER_FORCE_LANE_CHANGE) != 0;
            let clear = if force_change {
                true
            } else {
                match query.is_possible_coll_all(self.look_from, self.look_ahead, 0.6) {
                    Some(hit) => {
                        self.hit_pos = hit.hit_pos;
                        self.lane_blocker = hit.actor.map(|a| a.id);
                        false
                    }
                    None => true,
                }
            };
            if clear && self.blocking_car.is_none() {
                self.path[prev_idx].cur_lane = next_lane;
                self.prev_pos = self.path[prev_idx].pos_at(next_lane);
                self.target_pos = self.path[next_idx].pos_at(next_lane);
                self.state |= DRIVER_STATE_LANE_CHANGE;
                return;
            }
            if (self.traffic_orders & DRIVER_ORDER_PARK) != 0 {
                self.flags |= DRIVER_FLAGS_PARK_BLOCKED;
            }
            if self.max_speed > 6.0 {
                self.max_speed = 6.0;
                self.to_target.normalize();
                self.to_target = self.to_target.scale(self.brake_distance);
            }
            if to_car.square() < 225.0 {
                self.max_speed = 0.0;
                self.to_target.zero();
                self.throttle = 0.0;
            }
        }
    }

    /// `C_driver::PredvidaciKoulePripPrejezduMeziPruhy` (`0x40f50` / `0x00440f50`, `C_driver.cpp:1131-1164`).
    pub fn predvidaci_koule_prip_prejezdu_mezi_pruhy(&mut self, car: &mut DriverCarState) {
        if (self.state & DRIVER_STATE_LANE_CHANGE) != 0 {
            let mut dir = self.target_pos.sub_vec(self.prev_pos);
            dir.normalize();
            let ai_pos = car.get_ai_pos(false);
            let dist = ai_pos.distance_to_line(self.prev_pos, dir).abs();
            if dist > 0.6 {
                dir = Vec3::new(dir.z, dir.y, -dir.x);
                if dir.dot(car.model_dir) < 0.0 {
                    dir = dir.scale(-1.0);
                }
                dir = dir.scale(dist).add_vec(ai_pos);
                car.set_lane_change_pos(dir);
                car.set_lane_change(true);
                if self.max_speed > 10.0 {
                    self.max_speed = 10.0;
                    self.to_target.normalize();
                    let f = self.brake_distance * 0.8;
                    self.to_target = self.to_target.scale(f);
                }
            } else {
                car.set_lane_change(false);
                self.state &= !DRIVER_STATE_LANE_CHANGE;
                self.signals &= !(DRIVER_SIGNAL_LEFT | DRIVER_SIGNAL_RIGHT);
                if (self.traffic_orders & DRIVER_ORDER_PARK) != 0 {
                    self.state |= DRIVER_STATE_PARKING;
                }
            }
        }
    }

    /// `C_driver::PredvidaciKolize` (`0x41420` / `0x00441420`, `C_driver.cpp:1197-1333`).
    pub fn predvidaci_kolize(
        &mut self,
        car: &DriverCarState,
        time: f32,
        query: &mut dyn DriverCollisionQuery,
    ) {
        let time = sanitize_f32(time, 0.0);
        self.blocking_car = None;
        self.look_from = self.car_pos;
        self.state &= !(DRIVER_STATE_ONCOMING | DRIVER_STATE_BLOCKED);

        if car.speed > 0.1 {
            self.look_ahead = car.velocity;
            self.look_ahead.normalize();
            self.look_ahead = self.look_ahead.scale((time + 0.1).abs());
            if car.velocity.angle_to(car.dir) > 1.57 {
                self.look_from = car.get_ai_pos(false);
            }
        } else {
            self.look_ahead = self.to_target;
            self.look_ahead.normalize();
            self.look_ahead = self.look_ahead.scale((time + 0.1).abs());
            if car.gear < 0 {
                self.look_from = car.get_ai_pos(false);
            }
        }

        if self.mode == DRIVER_MODE_RACE {
            let hit = query.test_race_predictive_collision(car.id);
            self.blocking_car = hit.map(|a| a.id);
            if let Some(bid) = self.blocking_car {
                if self.chased == Some(bid) {
                    self.max_speed = 0.0;
                    self.throttle = 0.0;
                    self.flags |= DRIVER_FLAGS_CHASED_IN_WAY;
                }
            }
            return;
        }

        let mut blocking_actor: Option<ObstacleActor> = None;
        if let Some(hit) = query.is_possible_coll_all(self.look_from, self.look_ahead, 0.9) {
            self.hit_pos = hit.hit_pos;
            blocking_actor = hit.actor;
            self.blocking_car = blocking_actor.map(|a| a.id);

            if self.look_from.sub_vec(self.hit_pos).magnitude() < self.brake_path + 1.0
                && self.blocking_car != self.ignored_target
                && self.blocking_car != self.ignored_chased
            {
                if self.chased == self.blocking_car {
                    self.flags |= DRIVER_FLAGS_CHASED_IN_WAY;
                }
                if self.mode != DRIVER_MODE_CHASE || self.chased == self.blocking_car {
                    self.max_speed = 0.0;
                    self.throttle = 0.0;
                }
                self.to_target.normalize();
                self.to_target = self
                    .to_target
                    .scale(self.hit_pos.sub_vec(self.look_from).magnitude());
                if self.to_target.square() < 3.0 {
                    self.car_axis |= VEHDETAIL_BODY_COLLS;
                }
                if let Some(actor) = blocking_actor {
                    if self.look_ahead.dot(actor.dir) < 0.0 {
                        self.state |= DRIVER_STATE_ONCOMING;
                    }
                    if actor.actor_type == ACTOR_CAR
                        && (self.flags & DRIVER_FLAGS_CHASED_IN_WAY) == 0
                    {
                        self.state |= DRIVER_STATE_BLOCKED;
                    }
                }
            }
        }

        if let Some(actor) = blocking_actor {
            if self.mode != DRIVER_MODE_TRAFFIC {
                self.curve.clear();
                self.curve.push(CurveSphere {
                    pos: self.car_pos,
                    t: 0.0,
                });
                let n = self.effective_num_nodes();
                if n > 0 && self.next_node < n {
                    let next_p = self.path[self.next_node as usize].cur_pos();
                    let mut acc = next_p.sub_vec(self.car_pos).magnitude();
                    if acc > time {
                        let frac = if acc > MRG_ZERO { time / acc } else { 0.0 };
                        self.curve.push(CurveSphere {
                            pos: self
                                .car_pos
                                .add_vec(next_p.sub_vec(self.car_pos).scale(frac)),
                            t: 1.0,
                        });
                    } else {
                        let mut i = self.next_node.saturating_add(1);
                        while i < n {
                            let prev = self.path[(i - 1) as usize].cur_pos();
                            let cur = self.path[i as usize].cur_pos();
                            let len = cur.sub_vec(prev).magnitude();
                            let total = acc + len;
                            if total <= time {
                                acc = total;
                                let t_val = if time.abs() > MRG_ZERO {
                                    acc / time
                                } else {
                                    1.0
                                };
                                self.curve.push(CurveSphere { pos: cur, t: t_val });
                            } else {
                                let frac = if len > MRG_ZERO {
                                    (time - acc) / len
                                } else {
                                    0.0
                                };
                                self.curve.push(CurveSphere {
                                    pos: prev.add_vec(cur.sub_vec(prev).scale(frac)),
                                    t: 1.0,
                                });
                                break;
                            }
                            i += 1;
                        }
                        if i >= n && i > 0 {
                            self.curve.push(CurveSphere {
                                pos: self.path[(i - 1) as usize].cur_pos(),
                                t: 1.0,
                            });
                        }
                    }
                }

                let vel = actor.velocity.scale(6.0);
                let bpos = actor.pos;
                let mut best = 1000.0_f32;
                if self.curve.len() >= 2 {
                    for pair in self.curve.windows(2) {
                        let a = pair[0];
                        let a1 = pair[1];
                        let dt = a1.t - a.t;
                        let seg = a1.pos.sub_vec(a.pos);
                        let t = test_sphere_sphere(
                            bpos.add_vec(vel.scale(a.t)),
                            vel.scale(dt),
                            0.9,
                            a.pos,
                            seg,
                            0.9,
                        ) * dt
                            + a.t;
                        if t >= 0.0 {
                            if t < best {
                                best = t;
                            } else {
                                break;
                            }
                        }
                    }
                }
                if best * time > self.brake_path + 1.0 {
                    self.blocking_car = None;
                    self.state &=
                        !(DRIVER_STATE_ONCOMING | DRIVER_STATE_BLOCKED | DRIVER_STATE_UNKNOWN_1000);
                }
            }
        }

        self.last_look_ahead = self.look_ahead;
        self.last_look_from = self.look_from;
    }

    /// `C_driver::SnizRychlostVzatacce` (`0x42300` / `0x00442300`, `C_driver.cpp:1337-1360`).
    pub fn sniz_rychlost_vzatacce(&mut self, car: &DriverCarState) -> bool {
        let mass = sanitize_f32(car.mass, 0.0);
        let speed = sanitize_f32(car.speed, 0.0);
        let grip = sanitize_f32(self.grip, 0.0);
        let min_turn = sanitize_f32(car.min_turn_radius, 0.0);

        let mut v = if grip.abs() > MRG_ZERO {
            (mass * speed * speed) / grip
        } else {
            min_turn
        };
        if !v.is_finite() || v < min_turn {
            v = min_turn;
        }

        let veh_pos = car.world_pos;
        let d = self.target_pos.sub_vec(veh_pos);
        if d.dot(self.side) > 0.0 {
            self.curve_point = veh_pos.add_vec(self.side.scale(v));
        } else {
            self.curve_point = veh_pos.sub_vec(self.side.scale(v));
        }

        if self.curve_point.sub_vec(self.target_pos).square() < v * v {
            let radius = self.curve_point.sub_vec(self.target_pos).magnitude() * 0.85;
            let limit_speed = safe_curve_speed(grip, radius, mass);
            if speed > limit_speed {
                self.max_speed = limit_speed;
                self.to_target.normalize();
                self.to_target = self.to_target.scale(self.brake_distance);
                return true;
            }
        }
        false
    }

    /// `C_driver::UtekloPraseZase` (`0x426c0` / `0x004426c0`, `C_driver.cpp:1364-1384`).
    pub fn uteklo_prase_zase(&mut self, car: &DriverCarState) {
        let speed = sanitize_f32(car.speed, 0.0);
        let max_speed = sanitize_f32(self.max_speed, 0.0);
        let excess = speed - max_speed;
        if excess > 0.0 {
            let mass = sanitize_f32(car.mass, 0.0);
            let fwd = sanitize_f32(self.forward_force, 0.0);
            if mass <= MRG_ZERO || self.braking_force <= MRG_ZERO || fwd.abs() <= MRG_ZERO {
                self.brake = if fwd.abs() > MRG_ZERO {
                    self.brake_force / fwd
                } else {
                    1.0
                };
                return;
            }
            let m = self.braking_force / mass;
            let t = excess / m;
            let dist = speed * t - t * t * m * 0.5;
            let reach = self
                .path
                .get(self.next_node as usize)
                .map(|node| node.reach_radius)
                .unwrap_or(0.0);
            let rem = self.to_target.magnitude() - reach;
            if rem > dist && rem > MRG_ZERO {
                let mut b = ((dist / rem) * m) * mass;
                if b > self.brake_force {
                    b = self.brake_force;
                } else if b < self.least_brake_force {
                    b = 0.0;
                }
                self.brake = b / fwd;
            } else {
                self.brake = self.brake_force / fwd;
            }
        }
    }

    /// `C_driver::Zatoc` (`0x428c0` / `0x004428c0`, `C_driver.cpp:1389-1444`).
    pub fn zatoc(&mut self, car: &mut DriverCarState) {
        let mut back = false;
        self.to_target = self.target_pos.sub_vec(self.car_pos);
        car.set_clutch(1.0);
        if car.speed > 2.0 {
            let mut m = car.get_inv_model_matrix(false);
            m.m[3][2] = 0.0;
            m.m[3][1] = 0.0;
            m.m[3][0] = 0.0;
            let loc = m.transform_point(car.angular_velocity);
            if (loc.y > 0.0 && self.steer > 0.0) || (loc.y < 0.0 && self.steer < 0.0) {
                car.set_handbrake(false);
            }
            let mut limit = 0.7_f32;
            if loc.y.abs() > 1.5 {
                limit = 0.6;
            }
            if let Some(wheel2_vel) = car.wheel_ground_velocity(2) {
                if car.model_dir.angle_to(wheel2_vel) > limit {
                    self.to_target = car.velocity;
                    self.brake = 0.0;
                    car.set_handbrake(false);
                    car.set_clutch(0.0);
                }
            }
        }
        let steer_max = sanitize_f32(car.steer_max, 0.0);
        if self.to_target.magnitude() > 0.2 {
            let t = self.up.cross(self.to_target);
            self.steer_dir = t.cross(self.up);
            self.steer = self.steer_dir.angle_to(self.forward);
            if self.steer > steer_max {
                self.steer = steer_max;
                if self.side.dot(self.to_target) < 0.0 {
                    back = true;
                }
            } else {
                if car.gear == -1 {
                    car.set_gear(1);
                }
                if self.side.dot(self.to_target) < 0.0 {
                    back = true;
                }
            }
        }
        if self.mode == DRIVER_MODE_RACE || self.mode == DRIVER_MODE_CHASE {
            self.steer_dir.normalize();
            self.steer_dir = self.steer_dir.scale(20.0);
            car.set_steer_point(self.car_pos.add_vec(self.steer_dir));
            car.set_steer_to_point(true);
        }
        if steer_max.abs() > MRG_ZERO {
            if back {
                self.steer = -self.steer / steer_max;
            } else {
                self.steer /= steer_max;
            }
        } else {
            self.steer = 0.0;
        }
    }

    /// `C_driver::DoLights` (`0x42e30` / `0x00442e30`, `C_driver.cpp:1449-1501`).
    pub fn do_lights(&mut self, car: &mut DriverCarState, time: u32, braking: f32) {
        if !car.driver_killed {
            self.stopped_time = self.stopped_time.saturating_add(time);
            if braking > 0.0 {
                self.stopped_time = 0;
                if (self.signals & DRIVER_SIGNAL_BRAKE) == 0 {
                    self.signals |= DRIVER_SIGNAL_BRAKE;
                    car.set_brake_light(true);
                }
            }
            if (self.signals & DRIVER_SIGNAL_BRAKE) != 0 && self.stopped_time > 500 {
                self.signals &= !DRIVER_SIGNAL_BRAKE;
                car.set_brake_light(false);
            }
            if (self.signals & DRIVER_SIGNAL_LEFT) != 0 {
                car.set_indicator_l(true);
            } else {
                car.set_indicator_l(false);
            }
            if (self.signals & DRIVER_SIGNAL_RIGHT) != 0 {
                car.set_indicator_r(true);
            } else {
                car.set_indicator_r(false);
            }
            if (self.signals & DRIVER_SIGNAL_FLASH) != 0 {
                car.set_main_lights_manual(true);
                self.flash_time = self.flash_time.saturating_add(time);
                let count = self
                    .lights_flash
                    .count
                    .min(self.lights_flash.on.len() as u16);
                if self.flash_index < count {
                    let idx = self.flash_index as usize;
                    let on_ms = u32::from(self.lights_flash.on[idx]);
                    let total_ms = on_ms.saturating_add(u32::from(self.lights_flash.off[idx]));
                    if self.flash_time < on_ms {
                        car.set_main_lights(true);
                    } else if self.flash_time < total_ms {
                        car.set_main_lights(false);
                    } else {
                        self.flash_time = 0;
                        self.flash_index = self.flash_index.saturating_add(1);
                    }
                } else if self.flash_time > u32::from(self.lights_flash.limit) {
                    self.signals &= !DRIVER_SIGNAL_FLASH;
                }
            } else {
                car.set_main_lights_manual(false);
            }
        } else {
            car.set_main_lights(false);
        }
    }

    /// `C_driver::DoSounds` (`0x430e0` / `0x004430e0`, `C_driver.cpp:1505-1534`).
    pub fn do_sounds(&mut self, car: &mut DriverCarState, time: u32) {
        if !car.driver_killed {
            if (self.signals & DRIVER_SIGNAL_HORN) == 0 {
                return;
            }
            self.horn_time = self.horn_time.saturating_add(time);
            let count = self.horn_flash.count.min(self.horn_flash.on.len() as u16);
            if self.horn_index < count {
                let idx = self.horn_index as usize;
                let on_ms = u32::from(self.horn_flash.on[idx]);
                let total_ms = on_ms.saturating_add(u32::from(self.horn_flash.off[idx]));
                if self.horn_time < on_ms {
                    car.set_horn(true);
                    return;
                }
                if self.horn_time >= total_ms {
                    self.horn_time = 0;
                    self.horn_index = self.horn_index.saturating_add(1);
                    return;
                }
            } else {
                if self.horn_time > u32::from(self.horn_flash.limit) {
                    self.signals &= !DRIVER_SIGNAL_HORN;
                }
                return;
            }
        }
        car.set_horn(false);
    }
}

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    struct MockCollisionQuery {
        coll_hit: Option<CollisionHit>,
        race_hit: Option<ObstacleActor>,
        calls: usize,
    }

    impl MockCollisionQuery {
        fn new(coll_hit: Option<CollisionHit>, race_hit: Option<ObstacleActor>) -> Self {
            Self {
                coll_hit,
                race_hit,
                calls: 0,
            }
        }
    }

    impl DriverCollisionQuery for MockCollisionQuery {
        fn is_possible_coll_all(
            &mut self,
            _from: Vec3,
            _dir: Vec3,
            _radius: f32,
        ) -> Option<CollisionHit> {
            self.calls += 1;
            self.coll_hit
        }

        fn test_race_predictive_collision(&mut self, _car_id: u32) -> Option<ObstacleActor> {
            self.calls += 1;
            self.race_hit
        }
    }

    fn make_node(p: Vec3, speed: f32, reach: f32, dist: f32) -> CarNode {
        CarNode {
            pos: [p, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO],
            distance: [dist, 0.0, 0.0, 0.0],
            cur_lane: 0,
            num_lanes: 1,
            speed,
            reach_radius: reach,
            turn_radius: TURN_RADIUS_STRAIGHT,
            ..Default::default()
        }
    }

    fn assert_near(actual: f32, expected: f32, eps: f32) {
        assert!(
            (actual - expected).abs() <= eps,
            "expected {expected} +- {eps}, got {actual}"
        );
    }

    #[test]
    fn constructor_and_destroy_match_defaults() {
        let mut d = Driver::new();
        assert_eq!(d.car_id, None);
        assert_near(d.least_brake_share, 0.4, 1e-6);
        assert_near(d.brake_share, 0.7, 1e-6);
        assert_near(d.speed_limit, 17.0, 1e-6);
        assert_near(d.speed_factor, 1.0, 1e-6);
        assert_near(d.speed_factor_period, 5000.0, 1e-6);
        assert_eq!(d.mode, DRIVER_MODE_TRAFFIC);
        assert_eq!(d.clear_time, 2000);
        assert!(d.follow_path);
        assert_near(d.lane_change_distance, 30.0, 1e-6);
        assert_eq!(d.drive_time, 1);
        assert_eq!(d.stop_node, -1);
        assert!(!d.road_speeds);

        d.path
            .push(make_node(Vec3::new(1.0, 0.0, 2.0), 10.0, 2.0, 5.0));
        d.curve.push(CurveSphere {
            pos: Vec3::ZERO,
            t: 0.0,
        });
        d.lock_crosses.push(LockCross::default());
        d.num_nodes = 1;
        d.destroy();
        assert!(d.path.is_empty());
        assert!(d.curve.is_empty());
        assert!(d.lock_crosses.is_empty());
        assert_eq!(d.num_nodes, 0);
    }

    #[test]
    fn set_car_computes_probes_and_sets_first_gear() {
        let mut d = Driver::new();
        d.stop_node = 3;
        let mut car = DriverCarState {
            id: 42,
            vehicle_size: Vec3::new(2.0, 1.5, 4.0),
            pivot_pos: Vec3::new(1.0, 0.5, 2.0),
            gear: 0,
            ..Default::default()
        };

        d.set_car(&mut car);
        assert_eq!(d.car_id, Some(42));
        assert_near(d.probe_radius, 1.5 * 0.7, 1e-5);
        assert_near(d.front_probe.x, 0.0, 1e-5);
        assert_near(d.front_probe.y, 0.25, 1e-5);
        assert_near(d.front_probe.z, 4.0 - 1.05 - 2.0, 1e-5);
        assert_near(d.rear_probe.z, 1.05 - 2.0, 1e-5);
        assert_eq!(car.gear, 1);
        assert_eq!(d.stop_node, -1);
    }

    #[test]
    fn reset_restores_state_and_car_lights() {
        let mut d = Driver::new();
        let mut car = DriverCarState {
            lights: VLIGHT_INDICATOR_AUTO | VLIGHT_BRAKE_AUTO | VLIGHT_BRAKE | VLIGHT_INDICATOR_L,
            lane_change: true,
            ..Default::default()
        };
        d.path
            .push(make_node(Vec3::new(10.0, 1.0, 20.0), 15.0, 2.0, 0.0));
        d.state = DRIVER_STATE_PARKING | DRIVER_STATE_BLOCKED;
        d.flags = DRIVER_FLAGS_PARKED;
        d.traffic_orders = DRIVER_ORDER_PARK;
        d.signals = DRIVER_SIGNAL_LEFT | DRIVER_SIGNAL_HORN;
        d.road_speeds = true;

        d.reset(&mut car);
        assert_eq!(d.prev_pos, Vec3::new(10.0, 1.0, 20.0));
        assert!(!car.lane_change);
        assert_eq!(d.state, 0);
        assert_eq!(d.flags, 0);
        assert_eq!(d.traffic_orders, 0);
        assert_eq!(d.signals, 0);
        assert_eq!(car.lights & VLIGHT_INDICATOR_AUTO, 0);
        assert_eq!(car.lights & VLIGHT_BRAKE_AUTO, 0);
        assert_ne!(car.lights & VLIGHT_REVERSE_AUTO, 0);
        assert_eq!(car.lights & VLIGHT_BRAKE, 0);
        assert_eq!(car.lights & VLIGHT_INDICATOR_L, 0);
        assert_eq!(car.lights & VLIGHT_INDICATOR_R, 0);
        assert!(car.blink_on_time >= 0.3 && car.blink_on_time <= 0.7);
        assert!(car.blink_off_time >= 0.2 && car.blink_off_time <= 0.6);
        assert!(!d.road_speeds);
    }

    #[test]
    fn compute_radius_handles_right_angle_and_straight_path() {
        let mut d = Driver::new();
        let car = DriverCarState {
            dir: Vec3::new(0.0, 0.0, 1.0),
            ..Default::default()
        };
        d.path = vec![
            make_node(Vec3::new(0.0, 0.0, 0.0), 15.0, 10.0, 0.0),
            make_node(Vec3::new(20.0, 0.0, 0.0), 15.0, 10.0, 20.0),
            make_node(Vec3::new(40.0, 0.0, 0.0), 15.0, 10.0, 20.0),
        ];
        d.next_node = 0;

        d.compute_radius(&car, 0, 0);
        let expected_r0 = (core::f32::consts::FRAC_PI_2 * 0.5 - 0.0001).tan() * 10.0;
        assert_near(d.path[0].turn_radius, expected_r0, 1e-2);
        assert_near(d.path[1].turn_radius, TURN_RADIUS_STRAIGHT, 1e-3);
        assert_near(d.path[2].turn_radius, TURN_RADIUS_STRAIGHT, 1e-3);
    }

    #[test]
    fn fill_start_values_clamps_brake_force_and_updates_speed_factor() {
        let mut d = Driver::new();
        let car = DriverCarState {
            forward_force_max: 12_000.0,
            side_force_max: 8_000.0,
            brake_force_max: 5_000.0,
            ai_point_front_world: Vec3::new(0.0, 0.0, 1.0),
            ..Default::default()
        };
        d.path = vec![
            make_node(Vec3::new(0.0, 0.0, 0.0), 20.0, 3.0, 0.0),
            make_node(Vec3::new(0.0, 0.0, 30.0), 20.0, 3.0, 30.0),
        ];
        d.next_node = 0;
        d.speed_factor_time = 4990.0;

        d.fill_start_values(&car, 20, true);
        assert_eq!(d.prev_node, 1);
        assert_eq!(d.following_node, 1);
        assert!(d.speed_factor >= 0.65 && d.speed_factor <= 1.0);
        assert_near(d.speed_limit, 20.0 * d.speed_factor, 1e-4);
        assert_near(d.brake_force, 4500.0, 1e-3);
        assert_near(d.braking_force, 4500.0 * 0.7, 1e-3);
        assert_near(d.least_brake_force, 4500.0 * 0.4, 1e-3);
        assert_eq!(d.to_target, Vec3::new(0.0, 0.0, -1.0));
    }

    #[test]
    fn optimize_next_checkpoints_skips_passed_node_and_chase_acute_turn() {
        let mut d = Driver::new();
        let mut car = DriverCarState::default();
        d.path = vec![
            make_node(Vec3::new(0.0, 0.0, 0.0), 20.0, 2.0, 0.0),
            make_node(Vec3::new(0.0, 0.0, 10.0), 20.0, 2.0, 10.0),
            make_node(Vec3::new(0.0, 0.0, 30.0), 20.0, 2.0, 20.0),
        ];
        d.num_nodes = 3;
        d.prev_node = 0;
        d.next_node = 1;
        d.following_node = 2;
        d.forward = Vec3::new(0.0, 0.0, 1.0);
        d.car_pos = Vec3::new(0.0, 0.0, 12.0);
        d.to_target = Vec3::new(0.0, 0.0, -2.0);

        d.optimize_next_checkpoints(&car);
        assert_ne!(d.state & DRIVER_STATE_SKIP_NODE, 0);

        d.state = 0;
        d.mode = DRIVER_MODE_CHASE;
        d.car_pos = Vec3::new(5.0, 0.0, 8.0);
        d.to_target = Vec3::new(-5.0, 0.0, 2.0);
        car.velocity = Vec3::new(0.0, 0.0, 10.0);
        d.optimize_next_checkpoints(&car);
        assert_ne!(d.state & DRIVER_STATE_SKIP_NODE, 0);
    }

    #[test]
    fn nevim_jak_to_nazvat_waits_at_red_light_and_advances_on_green() {
        let mut d = Driver::new();
        let mut n0 = make_node(Vec3::new(0.0, 0.0, 0.0), 15.0, 2.0, 0.0);
        let mut n1 = make_node(Vec3::new(0.0, 0.0, 10.0), 15.0, 3.0, 10.0);
        n1.semaphore_phase = Some(0);
        let n2 = make_node(Vec3::new(0.0, 0.0, 40.0), 15.0, 3.0, 30.0);
        n0.road_node = 5;
        d.path = vec![n0, n1, n2];
        d.num_nodes = 3;
        d.prev_node = 0;
        d.next_node = 1;
        d.car_pos = Vec3::new(0.0, 0.0, 9.0);
        d.to_target = Vec3::new(0.0, 0.0, 1.0);
        d.throttle = 1.0;

        d.nevim_jak_to_nazvat();
        assert_near(d.throttle, 0.0, 1e-6);
        assert_eq!(d.next_node, 1);

        // Straight lane count wait
        d.path[1].semaphore_phase = Some(5);
        d.path[1].straight_count = Some(2);
        d.throttle = 1.0;
        d.nevim_jak_to_nazvat();
        assert_near(d.throttle, 0.0, 1e-6);
        assert_eq!(d.next_node, 1);

        // Clear straight count, advance on green
        d.path[1].straight_count = Some(0);
        d.throttle = 1.0;
        d.signals = DRIVER_SIGNAL_LEFT;
        d.nevim_jak_to_nazvat();
        assert_eq!(d.next_node, 2);
        assert_eq!(d.prev_node, 1);
        assert_ne!(d.state & DRIVER_STATE_CROSSING_PASSED, 0);
        assert_eq!(d.signals & DRIVER_SIGNAL_LEFT, 0);
        assert!(d.path_ending);
    }

    #[test]
    fn braking_distance_tolerance_min_s_old_and_min_v() {
        let mut d = Driver::new();
        let car = DriverCarState {
            mass: 1000.0,
            speed: 20.0,
            ..Default::default()
        };
        d.forward = Vec3::new(0.0, 0.0, 1.0);
        d.braking_force = 5000.0;
        d.grip = 8000.0;

        d.tak_na_cem_to_ubrzdim(&car);
        assert_near(d.node_distance, 4.0, 1e-4);
        assert_near(d.brake_distance, 44.0, 1e-4);

        d.brake_path = 0.0;
        d.min_s_old(2.0);
        assert_near(d.brake_path, 10.0, 1e-4);
        d.brake_distance = 5.0;
        d.min_s_old(1.0);
        assert_near(d.brake_path, 5.0, 1e-4);

        d.brake_distance = 44.0;
        d.brake_path = 40.0;
        let mut n0 = make_node(Vec3::new(0.0, 0.0, 0.0), 15.0, 2.0, 0.0);
        let mut n1 = make_node(Vec3::new(0.0, 0.0, 15.0), 12.0, 2.0, 15.0);
        n1.turn_radius = 10.0;
        let n2 = make_node(Vec3::new(0.0, 0.0, 35.0), 10.0, 2.0, 20.0);
        let n3 = make_node(Vec3::new(0.0, 0.0, 70.0), 25.0, 2.0, 35.0);
        n0.turn_radius = TURN_RADIUS_STRAIGHT;
        d.path = vec![n0, n1, n2, n3];
        d.num_nodes = 4;
        d.prev_node = 0;
        d.next_node = 1;
        d.to_target = Vec3::new(0.0, 0.0, 10.0);

        d.last_route_in_brake_path_plus_tolerancia_laska_a_svoboda(15.0);
        assert_eq!(d.tolerance_node, 2);

        let route_len = d.last_route_in_brake_path(&car);
        assert_near(route_len, 65.0, 1e-4);
        assert_eq!(d.brake_node, 3);
        assert!(d.path_ending);

        d.brake_node = 2;
        d.min_v(&car);
        assert_near(d.max_speed, (80.0_f32).sqrt(), 1e-3);
    }

    #[test]
    fn path_correction_pulls_back_or_advances_target() {
        let mut d = Driver::new();
        d.mode = DRIVER_MODE_TRAFFIC;
        d.path = vec![
            make_node(Vec3::new(0.0, 0.0, 0.0), 15.0, 2.0, 0.0),
            make_node(Vec3::new(0.0, 0.0, 30.0), 15.0, 2.0, 30.0),
        ];
        d.num_nodes = 2;
        d.next_node = 1;
        d.prev_pos = Vec3::new(0.0, 0.0, 0.0);
        d.target_pos = Vec3::new(0.0, 0.0, 30.0);
        d.car_pos = Vec3::new(0.0, 0.0, 10.0);

        d.path_correction();
        assert_near(d.target_pos.z, 16.0, 1e-4);

        d.mode = DRIVER_MODE_CHASE;
        d.path
            .push(make_node(Vec3::new(0.0, 0.0, 50.0), 20.0, 2.0, 20.0));
        d.num_nodes = 3;
        d.target_pos = Vec3::new(0.0, 0.0, 30.0);
        d.car_pos = Vec3::new(0.0, 0.0, 26.0);
        d.path_correction();
        assert_near(d.target_pos.z, 36.0, 1e-4);

        // Race priority node pulls back to 10 m ahead of car
        d.mode = DRIVER_MODE_RACE;
        d.path[1].priority = true;
        d.target_pos = Vec3::new(0.0, 0.0, 30.0);
        d.car_pos = Vec3::new(0.0, 0.0, 5.0);
        d.path_correction();
        assert_near(d.target_pos.z, 15.0, 1e-4);
    }

    #[test]
    fn lane_change_and_lane_change_guide_spheres() {
        let mut d = Driver::new();
        let mut car = DriverCarState {
            model_dir: Vec3::new(0.0, 0.0, 1.0),
            ai_point_back_world: Vec3::new(0.0, 0.0, 5.0),
            ..Default::default()
        };

        let mut n0 = make_node(Vec3::new(0.0, 0.0, 0.0), 15.0, 2.0, 0.0);
        n0.pos[1] = Vec3::new(3.0, 0.0, 0.0);
        n0.cur_lane = 0;
        n0.road_node = NEARNODE_FLAG | 1;

        let mut n1 = make_node(Vec3::new(0.0, 0.0, 20.0), 15.0, 2.0, 20.0);
        n1.pos[1] = Vec3::new(3.0, 0.0, 20.0);
        n1.cur_lane = 1;
        n1.road_node = NEARNODE_FLAG | 2;

        d.path = vec![n0, n1];
        d.num_nodes = 2;
        d.prev_node = 0;
        d.next_node = 1;
        d.car_pos = Vec3::new(0.0, 0.0, 5.0);
        d.target_pos = Vec3::new(0.0, 0.0, 20.0);
        d.lane_change_distance = 30.0;
        d.max_speed = 15.0;
        d.brake_distance = 10.0;

        // First test blocked parking lane change
        d.traffic_orders = DRIVER_ORDER_PARK;
        let mut blocked_query = MockCollisionQuery::new(
            Some(CollisionHit {
                hit_pos: Vec3::new(3.0, 0.0, 10.0),
                actor: Some(ObstacleActor {
                    id: 55,
                    actor_type: ACTOR_CAR,
                    ..Default::default()
                }),
            }),
            None,
        );
        d.prejezd_z_pruhu_do_pruhu_a_parkovani(&mut blocked_query);
        assert_eq!(d.lane_blocker, Some(55));
        assert_ne!(d.flags & DRIVER_FLAGS_PARK_BLOCKED, 0);
        assert_near(d.max_speed, 6.0, 1e-4);

        // Now clear path succeeds
        d.traffic_orders = 0;
        d.max_speed = 15.0;
        let mut query = NoopCollisionQuery;
        d.prejezd_z_pruhu_do_pruhu_a_parkovani(&mut query);
        assert_ne!(d.signals & DRIVER_SIGNAL_RIGHT, 0);
        assert_ne!(d.state & DRIVER_STATE_LANE_CHANGE, 0);
        assert_eq!(d.path[0].cur_lane, 1);
        assert_eq!(d.prev_pos, Vec3::new(3.0, 0.0, 0.0));
        assert_eq!(d.target_pos, Vec3::new(3.0, 0.0, 20.0));

        d.predvidaci_koule_prip_prejezdu_mezi_pruhy(&mut car);
        assert!(car.lane_change);
        assert_near(d.max_speed, 10.0, 1e-4);

        car.ai_point_back_world = Vec3::new(2.8, 0.0, 10.0);
        d.traffic_orders = DRIVER_ORDER_PARK;
        d.predvidaci_koule_prip_prejezdu_mezi_pruhy(&mut car);
        assert!(!car.lane_change);
        assert_eq!(d.state & DRIVER_STATE_LANE_CHANGE, 0);
        assert_ne!(d.state & DRIVER_STATE_PARKING, 0);
        assert_eq!(d.signals & (DRIVER_SIGNAL_LEFT | DRIVER_SIGNAL_RIGHT), 0);
    }

    #[test]
    fn predvidaci_kolize_handles_traffic_race_and_chase_curve_clear() {
        let mut d = Driver::new();
        let car = DriverCarState {
            speed: 10.0,
            velocity: Vec3::new(0.0, 0.0, 10.0),
            dir: Vec3::new(0.0, 0.0, 1.0),
            ..Default::default()
        };

        d.mode = DRIVER_MODE_TRAFFIC;
        d.ignored_target = Some(ACTOR_ID_SENTINEL);
        d.ignored_chased = Some(ACTOR_ID_SENTINEL);
        d.car_pos = Vec3::ZERO;
        d.to_target = Vec3::new(0.0, 0.0, 20.0);
        d.brake_path = 15.0;
        d.max_speed = 15.0;
        d.throttle = 1.0;

        let oncoming = ObstacleActor {
            id: 77,
            actor_type: ACTOR_CAR,
            pos: Vec3::new(0.0, 0.0, 8.0),
            dir: Vec3::new(0.0, 0.0, -1.0),
            velocity: Vec3::new(0.0, 0.0, -5.0),
        };
        let mut query = MockCollisionQuery::new(
            Some(CollisionHit {
                hit_pos: Vec3::new(0.0, 0.0, 1.5),
                actor: Some(oncoming),
            }),
            None,
        );

        d.predvidaci_kolize(&car, 5.0, &mut query);
        assert_eq!(d.blocking_car, Some(77));
        assert_near(d.max_speed, 0.0, 1e-6);
        assert_near(d.throttle, 0.0, 1e-6);
        assert_ne!(d.state & DRIVER_STATE_ONCOMING, 0);
        assert_ne!(d.state & DRIVER_STATE_BLOCKED, 0);
        assert_ne!(d.car_axis & VEHDETAIL_BODY_COLLS, 0);

        // Race mode delegates to TestniPredvidaciKolize
        d.mode = DRIVER_MODE_RACE;
        d.chased = Some(99);
        d.max_speed = 25.0;
        d.throttle = 1.0;
        let mut race_query = MockCollisionQuery::new(
            None,
            Some(ObstacleActor {
                id: 99,
                actor_type: ACTOR_CAR,
                ..Default::default()
            }),
        );
        d.predvidaci_kolize(&car, 5.0, &mut race_query);
        assert_eq!(d.blocking_car, Some(99));
        assert_ne!(d.flags & DRIVER_FLAGS_CHASED_IN_WAY, 0);
        assert_near(d.max_speed, 0.0, 1e-6);

        // Chase mode: blocker moves perpendicular far away so curve misses => cleared
        d.mode = DRIVER_MODE_CHASE;
        d.chased = None;
        d.flags = 0;
        d.path = vec![
            make_node(Vec3::new(0.0, 0.0, 0.0), 20.0, 2.0, 0.0),
            make_node(Vec3::new(0.0, 0.0, 40.0), 20.0, 2.0, 40.0),
        ];
        d.num_nodes = 2;
        d.next_node = 1;
        let moving_away = ObstacleActor {
            id: 88,
            actor_type: ACTOR_CAR,
            pos: Vec3::new(50.0, 0.0, 5.0),
            dir: Vec3::new(1.0, 0.0, 0.0),
            velocity: Vec3::new(10.0, 0.0, 0.0),
        };
        let mut query2 = MockCollisionQuery::new(
            Some(CollisionHit {
                hit_pos: Vec3::new(0.0, 0.0, 5.0),
                actor: Some(moving_away),
            }),
            None,
        );
        d.predvidaci_kolize(&car, 2.0, &mut query2);
        assert_eq!(d.blocking_car, None);
        assert_eq!(d.state & (DRIVER_STATE_ONCOMING | DRIVER_STATE_BLOCKED), 0);
    }

    #[test]
    fn sniz_rychlost_vzatacce_uteklo_prase_zase_and_zatoc() {
        let mut d = Driver::new();
        let mut car = DriverCarState {
            mass: 1000.0,
            speed: 20.0,
            min_turn_radius: 5.0,
            world_pos: Vec3::ZERO,
            steer_max: 0.5,
            gear: -1,
            ..Default::default()
        };

        d.grip = 8000.0;
        d.side = Vec3::new(1.0, 0.0, 0.0);
        d.forward = Vec3::new(0.0, 0.0, 1.0);
        d.up = Vec3::new(0.0, 1.0, 0.0);
        d.car_pos = Vec3::ZERO;
        d.target_pos = Vec3::new(10.0, 0.0, 5.0);
        d.to_target = d.target_pos;
        d.brake_distance = 12.0;

        assert!(d.sniz_rychlost_vzatacce(&car));
        assert!(d.max_speed < car.speed);

        d.path = vec![make_node(d.target_pos, 15.0, 1.0, 10.0)];
        d.next_node = 0;
        d.brake_force = 6000.0;
        d.braking_force = 4200.0;
        d.least_brake_force = 2400.0;
        d.forward_force = 6000.0;
        d.uteklo_prase_zase(&car);
        assert!(d.brake > 0.0 && d.brake <= 1.0);

        car.speed = 1.0;
        d.target_pos = Vec3::new(2.0, 0.0, 10.0);
        d.mode = DRIVER_MODE_CHASE;
        d.zatoc(&mut car);
        assert!(d.steer > 0.0 && d.steer <= 1.0);
        assert_eq!(car.gear, 1);
        assert!(car.steer_to_point);

        // Skid recovery: wheel 2 ground velocity strongly misaligned releases brake/clutch/handbrake
        car.speed = 10.0;
        car.handbrake = true;
        car.velocity = Vec3::new(3.0, 0.0, 10.0);
        car.wheel_ground_velocities[2] = Vec3::new(1.0, 0.0, 0.0);
        d.brake = 0.8;
        d.zatoc(&mut car);
        assert_near(d.brake, 0.0, 1e-6);
        assert!(!car.handbrake);
        assert_near(car.clutch, 0.0, 1e-6);
    }

    #[test]
    fn do_lights_and_do_sounds_drive_flash_and_horn_patterns() {
        let mut d = Driver::new();
        let mut car = DriverCarState::default();
        d.signals = DRIVER_SIGNAL_LEFT | DRIVER_SIGNAL_FLASH | DRIVER_SIGNAL_HORN;
        d.lights_flash.count = 1;
        d.lights_flash.on[0] = 100;
        d.lights_flash.off[0] = 100;
        d.lights_flash.limit = 200;
        d.horn_flash.count = 1;
        d.horn_flash.on[0] = 100;
        d.horn_flash.off[0] = 100;
        d.horn_flash.limit = 200;

        d.do_lights(&mut car, 50, 0.5);
        assert_ne!(car.lights & VLIGHT_BRAKE, 0);
        assert_ne!(car.lights & VLIGHT_INDICATOR_L, 0);
        assert_ne!(car.lights & VLIGHT_MAIN, 0);
        assert!(car.main_lights_manual);

        d.do_sounds(&mut car, 50);
        assert!(car.horn);

        d.do_lights(&mut car, 100, 0.0);
        assert_eq!(car.lights & VLIGHT_MAIN, 0);
        d.do_sounds(&mut car, 100);
        assert!(!car.horn);

        d.do_lights(&mut car, 500, 0.0);
        assert_eq!(car.lights & VLIGHT_BRAKE, 0);

        car.driver_killed = true;
        car.horn = true;
        car.lights |= VLIGHT_MAIN;
        d.do_lights(&mut car, 16, 0.0);
        d.do_sounds(&mut car, 16);
        assert_eq!(car.lights & VLIGHT_MAIN, 0);
        assert!(!car.horn);
    }

    #[test]
    fn robustness_guards_nan_and_zero_mass_or_steer_max() {
        let mut d = Driver::new();
        let mut car = DriverCarState {
            mass: 0.0,
            steer_max: 0.0,
            speed: f32::NAN,
            ..Default::default()
        };
        d.grip = 0.0;
        d.forward_force = 0.0;
        d.braking_force = 0.0;
        d.brake_distance = f32::NAN;
        d.min_s_old(f32::NAN);
        d.tak_na_cem_to_ubrzdim(&car);
        assert_near(d.brake_distance, 1e9, 1.0);
        assert!(!d.sniz_rychlost_vzatacce(&car));
        d.max_speed = -5.0;
        car.speed = 10.0;
        d.uteklo_prase_zase(&car);
        assert!(d.brake.is_finite());
        d.zatoc(&mut car);
        assert_near(d.steer, 0.0, 1e-6);
    }
}
