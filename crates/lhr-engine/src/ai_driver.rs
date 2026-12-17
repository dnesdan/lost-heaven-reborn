//! `C_driver` initialization, teardown, reset and vehicle-binding owner.
//!
//! Ported from `mafia-re` (`c894500`, `game/ai/C_driver.{h,cpp}`) and verified
//! instruction-by-instruction against pinned `Game.exe`
//! (SHA-256 `08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`,
//! base `0x400000`):
//! - `C_driver::C_driver()` at VA `0x43bd90` (`RVA 0x3bd90`)
//! - `C_driver::~C_driver()` at VA `0x43bee0` (`RVA 0x3bee0`)
//! - `C_driver::Reset()` at VA `0x43c180` (`RVA 0x3c180`)
//! - `C_driver::SetCar(C_car*)` at VA `0x43c350` (`RVA 0x3c350`)
//!
//! Arithmetic follows the game's single-precision x87 PC24 pipeline via
//! [`crate::native_precision`] using the exact IEEE-754 binary32 constants
//! stored in `.rdata`.
#![forbid(unsafe_code)]

use crate::game_housekeeping::GameRandomSource;
use crate::native_precision::{add, mul, sub};
use crate::script_scheduler::ActorReferenceId;

/// Entry point of `C_driver::C_driver` (GAME VA `0x43bd90`, RVA `0x3bd90`).
pub const DRIVER_CTOR_ENTRY: u32 = 0x43bd90;
/// Entry point of `C_driver::~C_driver` (GAME VA `0x43bee0`, RVA `0x3bee0`).
pub const DRIVER_DTOR_ENTRY: u32 = 0x43bee0;
/// Entry point of `C_driver::Reset` (GAME VA `0x43c180`, RVA `0x3c180`).
pub const DRIVER_RESET_ENTRY: u32 = 0x43c180;
/// Entry point of `C_driver::SetCar` (GAME VA `0x43c350`, RVA `0x3c350`).
pub const DRIVER_SET_CAR_ENTRY: u32 = 0x43c350;
/// Desired initial gear passed to `C_car::SetGear(1)` by `C_driver::SetCar`
/// (`Game.exe 0x43c4ca`: `push 1; call 0x4cb070`).
pub const DRIVER_INITIAL_GEAR: i32 = 1;

/// `C_driver::mode` values (`C_driver.h:55-57`).
pub const DRIVER_MODE_TRAFFIC: i32 = 0;
pub const DRIVER_MODE_CHASE: i32 = 1;
pub const DRIVER_MODE_RACE: i32 = 2;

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
pub const DRIVER_STATE_TURN_LEFT: u32 = 0x0100_0000;
pub const DRIVER_STATE_TURN_RIGHT: u32 = 0x0200_0000;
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

/// `C_driver::signals` bit flags (`C_driver.h:84-88`).
pub const DRIVER_SIGNAL_LEFT: u32 = 0x1;
pub const DRIVER_SIGNAL_RIGHT: u32 = 0x2;
pub const DRIVER_SIGNAL_BRAKE: u32 = 0x100;
pub const DRIVER_SIGNAL_FLASH: u32 = 0x0100_0000;
pub const DRIVER_SIGNAL_HORN: u32 = 0x0200_0000;

/// Exact binary32 constants from `Game.exe` `.rdata`:
/// - `1.0f / 32767.0f` at `0x623304` (`0x38000100`, multiplied in `Reset` at `0x43c2c0`/`0x43c2ed`)
const INV_RAND_MAX: f32 = f32::from_bits(0x3800_0100);
/// - `0.4f` at `0x6236c0` (`0x3ecccccd`)
const BLINK_SCALE: f32 = f32::from_bits(0x3ecc_cccd);
/// - `0.2f` at `0x6232f8` (`0x3e4ccccd`)
const BLINK_OFF_MIN: f32 = f32::from_bits(0x3e4c_cccd);
/// - `0.3f` at `0x6233e4` (`0x3e99999a`)
const BLINK_ON_MIN: f32 = f32::from_bits(0x3e99_999a);
/// - `0.7f` at `0x6233c0` (`0x3f333333`, multiplied in `SetCar` at `0x43c3be`)
const PROBE_RADIUS_SCALE: f32 = f32::from_bits(0x3f33_3333);
/// - `0.5f` at `0x6232fc` (`0x3f000000`, multiplied in `SetCar` at `0x43c3e6`/`0x43c3fb`/`0x43c441`/`0x43c456`)
const HALF: f32 = f32::from_bits(0x3f00_0000);

/// One sphere along the driver's predicted collision curve (`C_driver::curve`,
/// `g_collision::gcol_CurveSphereStruct`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DriverCurveSphere {
    pub pos: [f32; 3],
    pub radius: f32,
}

/// One node of `C_driver::path` (`S_car_node`, 0x70 bytes in `C_driver.h:94-123`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DriverPathNode {
    pub pos: [[f32; 3]; 4],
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

/// Crossing lock record held in `C_driver::lock_crosses` (`S_LOCKCROSS`, 0x22
/// bytes in `C_driver.h:13-18`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DriverLockCross {
    pub first: [[u8; 4]; 4],
    pub second: [[u8; 4]; 4],
    pub crossing: u16,
}

/// Car-side effects produced by `C_driver::Reset()` (`Game.exe 0x43c1fc..0x43c305`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DriverResetCarEffects {
    pub lane_change: bool,
    pub indicator_auto: bool,
    pub brake_light_auto: bool,
    pub reverse_light_auto: bool,
    pub brake_light: bool,
    pub indicator_left: bool,
    pub indicator_right: bool,
    pub blink_on_time: f32,
    pub blink_off_time: f32,
}

/// Callback sink for applying [`DriverResetCarEffects`] to a live car owner in
/// the exact `C_driver::Reset()` order (`Game.exe 0x43c1fc..0x43c305`).
pub trait DriverResetBackend {
    fn set_lane_change(&mut self, on: bool);
    fn set_indicator_auto(&mut self, on: bool);
    fn set_brake_light_auto(&mut self, on: bool);
    fn set_reverse_light_auto(&mut self, on: bool);
    fn set_brake_light(&mut self, on: bool);
    fn set_indicator_left(&mut self, on: bool);
    fn set_indicator_right(&mut self, on: bool);
    fn set_blink_times(&mut self, on_time: f32, off_time: f32);
}

/// Typed owner of `C_driver` (`0x29c` bytes in `C_driver.h:129-242`).
#[derive(Clone, Debug, PartialEq)]
pub struct AiDriver {
    /// `+0x00`: predicted path spheres (`curve`).
    pub curve: Vec<DriverCurveSphere>,
    /// `+0x10`: driven car actor handle (`car`).
    pub car: Option<ActorReferenceId>,
    /// `+0x14`: `0.4f` (`0x3ecccccd`, `least_brake_share`).
    pub least_brake_share: f32,
    /// `+0x18`: `0.7f` (`0x3f333333`, `brake_share`).
    pub brake_share: f32,
    /// `+0x1c`: front collision probe point in car space (`front_probe`).
    pub front_probe: [f32; 3],
    /// `+0x28`: rear collision probe point in car space (`rear_probe`).
    pub rear_probe: [f32; 3],
    /// `+0x34`: `min(size.x, size.y, size.z) * 0.7f` (`probe_radius`).
    pub probe_radius: f32,
    /// `+0x7c`: `1.0f` (`power_coeff`).
    pub power_coeff: f32,
    /// `+0x80`: `1.0f` (`hidden_power_coeff`).
    pub hidden_power_coeff: f32,
    /// `+0x84`: `1.0f` (`power_factor`).
    pub power_factor: f32,
    /// `+0x10c`: zeroed by constructor (`last_look_ahead`).
    pub last_look_ahead: [f32; 3],
    /// `+0x124`: previous path node position (`prev_pos`).
    pub prev_pos: [f32; 3],
    /// `+0x160`: driver path nodes (`path`).
    pub path: Vec<DriverPathNode>,
    /// `+0x170`: current target node index (`next_node`).
    pub next_node: u32,
    /// `+0x174`: previous path node index (`prev_node`).
    pub prev_node: i32,
    /// `+0x178`: path-ending flag (`path_ending`).
    pub path_ending: bool,
    /// `+0x17c`: `17.0f` (`0x41880000`, `speed_limit`).
    pub speed_limit: f32,
    /// `+0x184`: end lane index (`end_lane`).
    pub end_lane: i32,
    /// `+0x188`: end crossing connection (`end_conn`).
    pub end_conn: u16,
    /// `+0x18a`: current road connection (`road_conn`).
    pub road_conn: u16,
    /// `+0x18c`: current road crossing (`road_crossing`).
    pub road_crossing: u16,
    /// `+0x190`: direction of last road in path (`end_dir`).
    pub end_dir: [f32; 2],
    /// `+0x19c`: `DRIVER_STATE_*` bitmask (`state`).
    pub state: u32,
    /// `+0x1a0`: blocking car handle (`blocking_car`).
    pub blocking_car: Option<ActorReferenceId>,
    /// `+0x1a4`: lane blocker actor handle (`lane_blocker`).
    pub lane_blocker: Option<ActorReferenceId>,
    /// `+0x1ac`: locked crossings (`lock_crosses`).
    pub lock_crosses: Vec<DriverLockCross>,
    /// `+0x1c4`: car axis (`car_axis`).
    pub car_axis: i32,
    /// `+0x1c8`: `1.0f` (`speed_factor`).
    pub speed_factor: f32,
    /// `+0x1cc`: `5000.0f` (`0x459c4000`, `speed_factor_period`).
    pub speed_factor_period: f32,
    /// `+0x1d0`: `0.0f` (`speed_factor_time`).
    pub speed_factor_time: f32,
    /// `+0x1d4`: `30.0f` (`0x41f00000`, `lane_change_distance`).
    pub lane_change_distance: f32,
    /// `+0x1d8`: `DRIVER_ORDER_*` bitmask (`traffic_orders`).
    pub traffic_orders: i32,
    /// `+0x1dc`: `DRIVER_FLAGS_*` bitmask (`flags`).
    pub flags: u32,
    /// `+0x1e0`: `0.0f` (`steer`).
    pub steer: f32,
    /// `+0x1e4`: `DRIVER_SIGNAL_*` bitmask (`signals`).
    pub signals: u32,
    /// `+0x1e8`: `0` (`stopped_time`).
    pub stopped_time: u32,
    /// `+0x1ec`: `0` (`flash_time`).
    pub flash_time: u32,
    /// `+0x1f0`: `0` (`flash_index`).
    pub flash_index: u16,
    /// `+0x1fc`: ignored target actor (`ignored_target`).
    pub ignored_target: Option<ActorReferenceId>,
    /// `+0x200`: ignored chased actor (`ignored_chased`).
    pub ignored_chased: Option<ActorReferenceId>,
    /// `+0x204`: chased actor (`chased`).
    pub chased: Option<ActorReferenceId>,
    /// `+0x208`: `DRIVER_MODE_*` (`mode`).
    pub mode: i32,
    /// `+0x20c`: `2000` (`0x7d0`, `clear_time`).
    pub clear_time: u32,
    /// `+0x210`: `0.0f` (`brake_path`).
    pub brake_path: f32,
    /// `+0x214`: `true` (`follow_path`).
    pub follow_path: bool,
    /// `+0x218`: `0.0f` (`end_speed`).
    pub end_speed: f32,
    /// `+0x21c`: `1` (`drive_time`).
    pub drive_time: i32,
    /// `+0x220`: `0` (`moving_time`).
    pub moving_time: u32,
    /// `+0x224`: `-1` (`stop_node`).
    pub stop_node: i32,
    /// `+0x298`: `false` (`road_speeds`).
    pub road_speeds: bool,
}

impl Default for AiDriver {
    fn default() -> Self {
        Self::new()
    }
}

impl AiDriver {
    /// Port of `C_driver::C_driver()` (GAME VA `0x43bd90`, RVA `0x3bd90`;
    /// mafia-re `game/ai/C_driver.cpp:20-57`).
    pub fn new() -> Self {
        Self {
            curve: Vec::new(),
            car: None,
            least_brake_share: f32::from_bits(0x3ecc_cccd), // 0.4f
            brake_share: f32::from_bits(0x3f33_3333),       // 0.7f
            front_probe: [0.0; 3],
            rear_probe: [0.0; 3],
            probe_radius: 0.0,
            power_coeff: 1.0,
            hidden_power_coeff: 1.0,
            power_factor: 1.0,
            last_look_ahead: [0.0; 3],
            prev_pos: [0.0; 3],
            path: Vec::new(),
            next_node: 0,
            prev_node: 0,
            path_ending: false,
            speed_limit: f32::from_bits(0x4188_0000), // 17.0f
            end_lane: 0,
            end_conn: 0,
            road_conn: 0,
            road_crossing: 0,
            end_dir: [0.0; 2],
            state: 0,
            blocking_car: None,
            lane_blocker: None,
            lock_crosses: Vec::new(),
            car_axis: 0,
            speed_factor: 1.0,
            speed_factor_period: f32::from_bits(0x459c_4000), // 5000.0f
            speed_factor_time: 0.0,
            lane_change_distance: f32::from_bits(0x41f0_0000), // 30.0f
            traffic_orders: 0,
            flags: 0,
            steer: 0.0,
            signals: 0,
            stopped_time: 0,
            flash_time: 0,
            flash_index: 0,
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
        }
    }

    /// Port of `C_driver::~C_driver()` (GAME VA `0x43bee0`, RVA `0x3bee0`;
    /// mafia-re `game/ai/C_driver.cpp:60-63`): empties `path`, then releases
    /// `lock_crosses`, `path` and `curve` storage.
    pub fn destroy(&mut self) {
        self.path.clear();
        self.lock_crosses.clear();
        self.curve.clear();
    }

    /// Port of `C_driver::Reset()` (GAME VA `0x43c180`, RVA `0x3c180`;
    /// mafia-re `game/ai/C_driver.cpp:98-128`).
    ///
    /// `rand_off` and `rand_on` are the two raw CRT `rand()` values (`0..=32767`)
    /// drawn in native call order (`0x43c2b3` for `blink_off_time`, then
    /// `0x43c2d6` for `blink_on_time`). Returns the car-side light/blink updates
    /// to apply to the bound `C_car`.
    pub fn reset(&mut self, rand_off: u32, rand_on: u32) -> DriverResetCarEffects {
        if let Some(first) = self.path.first() {
            let lane = usize::from(first.cur_lane).min(3);
            self.prev_pos = first.pos[lane];
        } else {
            self.prev_pos = [0.0; 3];
        }
        self.lane_change_distance = f32::from_bits(0x41f0_0000); // 30.0f
        self.state = 0;
        self.flags = 0;
        self.traffic_orders = 0;

        // Exact Game.exe 0x43c2bc..0x43c305 PC24 sequence:
        //   b = ((float)rand_off * (1/32767)) * 0.4f + 0.2f   (blink_off_time)
        //   a = ((float)rand_on  * (1/32767)) * 0.4f + 0.3f   (blink_on_time)
        let rb = mul(rand_off as i32 as f32, INV_RAND_MAX);
        let blink_off_time = add(mul(rb, BLINK_SCALE), BLINK_OFF_MIN);
        let ra = mul(rand_on as i32 as f32, INV_RAND_MAX);
        let blink_on_time = add(mul(ra, BLINK_SCALE), BLINK_ON_MIN);

        self.signals = 0;
        self.brake_path = 0.0;
        self.end_speed = 0.0;
        self.drive_time = 1;
        self.moving_time = 0;
        self.power_factor = 1.0;
        self.power_coeff = 1.0;
        self.hidden_power_coeff = 1.0;
        self.road_speeds = false;

        DriverResetCarEffects {
            lane_change: false,
            indicator_auto: false,
            brake_light_auto: false,
            reverse_light_auto: true,
            brake_light: false,
            indicator_left: false,
            indicator_right: false,
            blink_on_time,
            blink_off_time,
        }
    }

    /// Convenience wrapper over [`Self::reset`] drawing the two CRT `rand()`
    /// words in exact native order (`rand_off`, then `rand_on`) from the shared
    /// [`GameRandomSource`].
    pub fn reset_with_random(
        &mut self,
        random: &mut GameRandomSource,
    ) -> Option<DriverResetCarEffects> {
        let rand_off = random.next_raw()?;
        let rand_on = random.next_raw()?;
        Some(self.reset(rand_off, rand_on))
    }

    /// Runs [`Self::reset`] and dispatches the resulting car updates through
    /// `backend` in the exact `Game.exe 0x43c1fc..0x43c305` order.
    pub fn reset_with_backend<B: DriverResetBackend>(
        &mut self,
        backend: &mut B,
        rand_off: u32,
        rand_on: u32,
    ) -> DriverResetCarEffects {
        let effects = self.reset(rand_off, rand_on);
        backend.set_lane_change(effects.lane_change);
        backend.set_indicator_auto(effects.indicator_auto);
        backend.set_brake_light_auto(effects.brake_light_auto);
        backend.set_reverse_light_auto(effects.reverse_light_auto);
        backend.set_brake_light(effects.brake_light);
        backend.set_indicator_left(effects.indicator_left);
        backend.set_indicator_right(effects.indicator_right);
        backend.set_blink_times(effects.blink_on_time, effects.blink_off_time);
        effects
    }

    /// Port of `C_driver::SetCar(C_car *car)` (GAME VA `0x43c350`, RVA
    /// `0x3c350`; mafia-re `game/ai/C_driver.cpp:133-149`).
    ///
    /// Binds `car`, computes `probe_radius`, `front_probe`, and `rear_probe`
    /// from the car's `GetVehicleSize(false)` (`vehicle_size`) and
    /// `GetVehiclePivotPos(false)` (`vehicle_pivot_pos`), resets `stop_node`
    /// to `-1`, and returns the desired initial gear (`1`) for `C_car::SetGear`.
    pub fn set_car(
        &mut self,
        car: Option<ActorReferenceId>,
        vehicle_size: [f32; 3],
        vehicle_pivot_pos: [f32; 3],
    ) -> i32 {
        self.car = car;
        let mut r = vehicle_size[0];
        if vehicle_size[1] < r {
            r = vehicle_size[1];
        }
        if vehicle_size[2] < r {
            r = vehicle_size[2];
        }
        r = mul(r, PROBE_RADIUS_SCALE);
        self.probe_radius = r;

        let half_x = mul(vehicle_size[0], HALF);
        let half_y = mul(vehicle_size[1], HALF);
        let front_z = sub(vehicle_size[2], r);

        self.front_probe = [
            sub(half_x, vehicle_pivot_pos[0]),
            sub(half_y, vehicle_pivot_pos[1]),
            sub(front_z, vehicle_pivot_pos[2]),
        ];
        self.rear_probe = [
            sub(half_x, vehicle_pivot_pos[0]),
            sub(half_y, vehicle_pivot_pos[1]),
            sub(r, vehicle_pivot_pos[2]),
        ];
        self.stop_node = -1;
        DRIVER_INITIAL_GEAR
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_housekeeping::GameRandom;

    #[test]
    fn ctor_0x43bd90_initializes_all_exact_native_defaults() {
        assert_eq!(DRIVER_CTOR_ENTRY, 0x43bd90);
        let d = AiDriver::new();
        assert!(d.curve.is_empty());
        assert!(d.path.is_empty());
        assert!(d.lock_crosses.is_empty());
        assert_eq!(d.car, None);
        assert_eq!(d.least_brake_share.to_bits(), 0x3ecc_cccd);
        assert_eq!(d.brake_share.to_bits(), 0x3f33_3333);
        assert_eq!(d.last_look_ahead, [0.0, 0.0, 0.0]);
        assert_eq!(d.speed_limit.to_bits(), 0x4188_0000);
        assert_eq!(d.speed_factor, 1.0);
        assert_eq!(d.speed_factor_time, 0.0);
        assert_eq!(d.speed_factor_period.to_bits(), 0x459c_4000);
        assert_eq!(d.state, 0);
        assert_eq!(d.flags, 0);
        assert_eq!(d.traffic_orders, 0);
        assert_eq!(d.car_axis, 0);
        assert_eq!(d.steer, 0.0);
        assert_eq!(d.stopped_time, 0);
        assert_eq!(d.flash_time, 0);
        assert_eq!(d.flash_index, 0);
        assert_eq!(d.signals, 0);
        assert_eq!(d.ignored_target, None);
        assert_eq!(d.ignored_chased, None);
        assert_eq!(d.chased, None);
        assert_eq!(d.mode, DRIVER_MODE_TRAFFIC);
        assert_eq!(d.clear_time, 2000);
        assert_eq!(d.brake_path, 0.0);
        assert!(d.follow_path);
        assert_eq!(d.end_speed, 0.0);
        assert_eq!(d.lane_change_distance.to_bits(), 0x41f0_0000);
        assert_eq!(d.blocking_car, None);
        assert_eq!(d.lane_blocker, None);
        assert_eq!(d.drive_time, 1);
        assert_eq!(d.moving_time, 0);
        assert_eq!(d.power_factor, 1.0);
        assert_eq!(d.power_coeff, 1.0);
        assert_eq!(d.hidden_power_coeff, 1.0);
        assert_eq!(d.stop_node, -1);
        assert!(!d.road_speeds);
        assert_eq!(AiDriver::default(), d);
    }

    #[test]
    fn dtor_0x43bee0_clears_path_locks_and_curve() {
        assert_eq!(DRIVER_DTOR_ENTRY, 0x43bee0);
        let mut d = AiDriver::new();
        d.path.push(DriverPathNode::default());
        d.lock_crosses.push(DriverLockCross::default());
        d.curve.push(DriverCurveSphere {
            pos: [1.0, 2.0, 3.0],
            radius: 0.5,
        });
        d.destroy();
        assert!(d.path.is_empty());
        assert!(d.lock_crosses.is_empty());
        assert!(d.curve.is_empty());
    }

    struct ResetRecorder {
        calls: Vec<&'static str>,
        blink_on: f32,
        blink_off: f32,
    }

    impl DriverResetBackend for ResetRecorder {
        fn set_lane_change(&mut self, on: bool) {
            assert!(!on);
            self.calls.push("lane_change");
        }
        fn set_indicator_auto(&mut self, on: bool) {
            assert!(!on);
            self.calls.push("indicator_auto");
        }
        fn set_brake_light_auto(&mut self, on: bool) {
            assert!(!on);
            self.calls.push("brake_light_auto");
        }
        fn set_reverse_light_auto(&mut self, on: bool) {
            assert!(on);
            self.calls.push("reverse_light_auto");
        }
        fn set_brake_light(&mut self, on: bool) {
            assert!(!on);
            self.calls.push("brake_light");
        }
        fn set_indicator_left(&mut self, on: bool) {
            assert!(!on);
            self.calls.push("indicator_l");
        }
        fn set_indicator_right(&mut self, on: bool) {
            assert!(!on);
            self.calls.push("indicator_r");
        }
        fn set_blink_times(&mut self, on_time: f32, off_time: f32) {
            self.blink_on = on_time;
            self.blink_off = off_time;
            self.calls.push("blink_times");
        }
    }

    #[test]
    fn reset_0x43c180_restores_state_and_draws_exact_pc24_blink_times() {
        assert_eq!(DRIVER_RESET_ENTRY, 0x43c180);
        let mut d = AiDriver::new();
        d.prev_pos = [9.0, 8.0, 7.0];
        d.lane_change_distance = 5.0;
        d.state = DRIVER_STATE_BLOCKED | DRIVER_STATE_REVERSING;
        d.flags = DRIVER_FLAGS_PARKED;
        d.traffic_orders = DRIVER_ORDER_PARK;
        d.signals = DRIVER_SIGNAL_HORN;
        d.brake_path = 12.5;
        d.end_speed = 9.0;
        d.drive_time = -500;
        d.moving_time = 999;
        d.power_factor = 0.2;
        d.power_coeff = 0.3;
        d.hidden_power_coeff = 0.4;
        d.road_speeds = true;

        // Empty path zeroes prev_pos; zero randoms give exact minimum blink times.
        let mut recorder = ResetRecorder {
            calls: Vec::new(),
            blink_on: 0.0,
            blink_off: 0.0,
        };
        let fx = d.reset_with_backend(&mut recorder, 0, 0);
        assert_eq!(d.prev_pos, [0.0, 0.0, 0.0]);
        assert_eq!(d.lane_change_distance, 30.0);
        assert_eq!(d.state, 0);
        assert_eq!(d.flags, 0);
        assert_eq!(d.traffic_orders, 0);
        assert_eq!(d.signals, 0);
        assert_eq!(d.brake_path, 0.0);
        assert_eq!(d.end_speed, 0.0);
        assert_eq!(d.drive_time, 1);
        assert_eq!(d.moving_time, 0);
        assert_eq!(d.power_factor, 1.0);
        assert_eq!(d.power_coeff, 1.0);
        assert_eq!(d.hidden_power_coeff, 1.0);
        assert!(!d.road_speeds);
        assert_eq!(fx.blink_off_time.to_bits(), BLINK_OFF_MIN.to_bits());
        assert_eq!(fx.blink_on_time.to_bits(), BLINK_ON_MIN.to_bits());
        assert_eq!(
            recorder.calls,
            vec![
                "lane_change",
                "indicator_auto",
                "brake_light_auto",
                "reverse_light_auto",
                "brake_light",
                "indicator_l",
                "indicator_r",
                "blink_times",
            ]
        );

        // Non-empty path copies path[0].pos[cur_lane] and consumes shared CRT RNG
        // in exact native order (first rand -> off, second rand -> on).
        let mut node = DriverPathNode::default();
        node.pos[2] = [11.0, 22.0, 33.0];
        node.cur_lane = 2;
        d.path.push(node);
        let rng_owner = GameRandom::default(); // seed 1 -> 41, 18467
        let mut source = rng_owner.source();
        let fx_rng = d.reset_with_random(&mut source).unwrap();
        assert_eq!(d.prev_pos, [11.0, 22.0, 33.0]);
        let expected_off = add(mul(mul(41.0_f32, INV_RAND_MAX), BLINK_SCALE), BLINK_OFF_MIN);
        let expected_on = add(
            mul(mul(18467.0_f32, INV_RAND_MAX), BLINK_SCALE),
            BLINK_ON_MIN,
        );
        assert_eq!(fx_rng.blink_off_time.to_bits(), expected_off.to_bits());
        assert_eq!(fx_rng.blink_on_time.to_bits(), expected_on.to_bits());
    }

    #[test]
    fn set_car_0x43c350_computes_probes_and_returns_first_gear() {
        assert_eq!(DRIVER_SET_CAR_ENTRY, 0x43c350);
        let mut d = AiDriver::new();
        d.stop_node = 4;
        let car = ActorReferenceId::from_existing(77);

        // Smallest axis is Y (1.5): probe_radius = 1.5 * 0.7 = 1.05.
        let gear = d.set_car(Some(car), [2.0, 1.5, 4.4], [0.1, 0.2, 2.0]);
        assert_eq!(gear, DRIVER_INITIAL_GEAR);
        assert_eq!(gear, 1);
        assert_eq!(d.car, Some(car));
        assert_eq!(d.stop_node, -1);
        let expected_r = mul(1.5, PROBE_RADIUS_SCALE);
        assert_eq!(d.probe_radius.to_bits(), expected_r.to_bits());
        assert_eq!(
            d.front_probe,
            [
                sub(mul(2.0, HALF), 0.1),
                sub(mul(1.5, HALF), 0.2),
                sub(sub(4.4, expected_r), 2.0),
            ]
        );
        assert_eq!(
            d.rear_probe,
            [
                sub(mul(2.0, HALF), 0.1),
                sub(mul(1.5, HALF), 0.2),
                sub(expected_r, 2.0),
            ]
        );

        // Smallest axis is Z (1.2).
        let gear2 = d.set_car(Some(car), [3.0, 2.5, 1.2], [0.0, 0.0, 0.0]);
        assert_eq!(gear2, 1);
        assert_eq!(
            d.probe_radius.to_bits(),
            mul(1.2, PROBE_RADIUS_SCALE).to_bits()
        );

        // Smallest axis is X (1.0).
        let gear3 = d.set_car(Some(car), [1.0, 2.5, 4.0], [0.0, 0.0, 0.0]);
        assert_eq!(gear3, 1);
        assert_eq!(
            d.probe_radius.to_bits(),
            mul(1.0, PROBE_RADIUS_SCALE).to_bits()
        );
    }
}
