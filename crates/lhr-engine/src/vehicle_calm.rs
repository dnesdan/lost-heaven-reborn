//! `C_Vehicle::CalmVehicle(uint time)` — GAME `0x4ce960..0x4ceb25`
//! (SHA-256 `08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`,
//! mafia-re c894500 `game/vehicles/C_Vehicle.cpp:5086-5113`).
//!
//! Runs isolated `83 ms` (`0x53`) settling ticks with only
//! `VEHDETAIL_WHEEL_RAYS | VEHDETAIL_AXLES` (`0x801`) and `VEHF_AWAKE` (`0x1`)
//! until `VEHF_AT_REST` (`0x2`) is raised, the `timeGetTime()` budget elapses,
//! or an optional host tick cap is reached, then restores flags, runs
//! `Update(83)`, and clears angular velocity, linear velocity, and speed.

/// `VEHDETAIL_AXLES` (`C_Vehicle.h:335`).
pub const VEHDETAIL_AXLES: u32 = 0x1;
/// `VEHDETAIL_WHEEL_RAYS` (`C_Vehicle.h:349`).
pub const VEHDETAIL_WHEEL_RAYS: u32 = 0x800;
/// Detail mask installed while settling (`0x4ce984`: `0x801`).
pub const VEHDETAIL_CALM: u32 = VEHDETAIL_WHEEL_RAYS | VEHDETAIL_AXLES;
/// `VEHF_AWAKE` (`C_Vehicle.h:302`, `0x4ce999`).
pub const VEHF_AWAKE: u32 = 0x1;
/// `VEHF_AT_REST` (`C_Vehicle.h:309`, tested at `0x4ce9bc`).
pub const VEHF_AT_REST: u32 = 0x2;
/// Fixed step duration passed to `Tick` (`0x4ce9b3`) and `Update` (`0x4cea01`).
pub const CALM_VEHICLE_DT_MS: u32 = 83;
/// Upward `velocity.y` threshold (`0x4ce9cb`: `fcomp dword ptr [0x623238]` = `1.0f`).
pub const CALM_UPWARD_VELOCITY_THRESHOLD: f32 = 1.0_f32;

/// Outcome of [`calm_vehicle`].
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CalmVehicleReport {
    /// Original `bool` return value (`true` iff `VEHF_AT_REST` was observed).
    pub calm: bool,
    /// Number of `tick(83)` steps executed.
    pub ticks: u32,
}

/// Abstract vehicle dynamics/state backend for [`calm_vehicle`].
pub trait VehicleCalmBackend {
    /// Reads `C_Vehicle::detail_flags` (`vehicle + 0xc68`).
    fn detail_flags(&self) -> u32;
    /// Writes `C_Vehicle::detail_flags` (`vehicle + 0xc68`) directly (no wake-up).
    fn set_detail_flags(&mut self, flags: u32);
    /// Reads `C_Vehicle::vehicle_flags` (`vehicle + 0x1a4`).
    fn vehicle_flags(&self) -> u32;
    /// Writes `C_Vehicle::vehicle_flags` (`vehicle + 0x1a4`).
    fn set_vehicle_flags(&mut self, flags: u32);
    /// Writes `C_Vehicle::wake_request` (`vehicle + 0xc60`).
    fn set_wake_request(&mut self, on: bool);
    /// Reads `C_Vehicle::velocity` (`vehicle + 0x1f90`).
    fn velocity(&self) -> [f32; 3];
    /// Writes `C_Vehicle::velocity` (`vehicle + 0x1f90`) directly without
    /// updating `speed` or invoking `wake_up` (`velocity.Zero()` at `0x4ce9dc`).
    fn set_velocity_raw(&mut self, velocity: [f32; 3]);
    /// Calls `C_Vehicle::SetAngularVelocity` (`vehicle + 0x420` + `wake_up` at
    /// `0x4cea10..0x4cea52`).
    fn set_angular_velocity(&mut self, angular_velocity: [f32; 3]);
    /// Calls `C_Vehicle::SetVelocity` (`vehicle + 0x1f90` + `speed` magnitude
    /// + `wake_up` at `0x4cea54..0x4ceb04`).
    fn set_velocity_with_speed(&mut self, velocity: [f32; 3]);
    /// Writes `C_Vehicle::speed` (`vehicle + 0x59c`) directly (`0x4ceb0e`).
    fn set_speed(&mut self, speed: f32);
    /// Calls `C_Vehicle::Tick(dt_ms)` (`0x4df9a0`).
    fn tick(&mut self, dt_ms: u32) -> Result<(), String>;
    /// Calls `C_Vehicle::Update(dt_ms)` (`0x4e0a70`).
    fn update(&mut self, dt_ms: u32) -> Result<(), String>;
    /// Queries host monotonic milliseconds (`timeGetTime` at `0x4ce9a3`,
    /// `0x4ce9a7`, `0x4ce9ee`).
    fn now_ms(&mut self) -> u32;
}

/// Port of `C_Vehicle::CalmVehicle(uint time)` (GAME `0x4ce960..0x4ceb25`).
///
/// `max_ticks` is an optional host safety cap for deterministic/mock clocks
/// (pass `None` for the exact native `timeGetTime()`-only termination check).
pub fn calm_vehicle<B: VehicleCalmBackend + ?Sized>(
    backend: &mut B,
    time: u32,
    max_ticks: Option<u32>,
) -> Result<CalmVehicleReport, String> {
    let old_details = backend.detail_flags();
    let old_flags = backend.vehicle_flags();
    let mut calm = false;

    backend.set_detail_flags(VEHDETAIL_CALM);
    backend.set_wake_request(true);
    backend.set_vehicle_flags(VEHF_AWAKE);

    let start = backend.now_ms();
    let mut ticks = 0u32;
    while max_ticks.is_none_or(|limit| ticks < limit) && backend.now_ms().wrapping_sub(start) < time
    {
        backend.tick(CALM_VEHICLE_DT_MS)?;
        ticks = ticks.wrapping_add(1);
        if backend.vehicle_flags() & VEHF_AT_REST != 0 {
            calm = true;
            break;
        }
        if backend.velocity()[1] > CALM_UPWARD_VELOCITY_THRESHOLD {
            backend.set_velocity_raw([0.0; 3]);
        }
    }

    backend.set_vehicle_flags(old_flags);
    backend.update(CALM_VEHICLE_DT_MS)?;
    backend.set_angular_velocity([0.0; 3]);
    backend.set_velocity_with_speed([0.0; 3]);
    backend.set_speed(0.0);
    backend.set_detail_flags(old_details);

    Ok(CalmVehicleReport { calm, ticks })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq)]
    enum Event {
        SetDetailFlags(u32),
        SetVehicleFlags(u32),
        SetWakeRequest(bool),
        SetVelocityRaw([f32; 3]),
        SetAngularVelocity([f32; 3]),
        SetVelocityWithSpeed([f32; 3]),
        SetSpeed(f32),
        Tick(u32),
        Update(u32),
        NowMs(u32),
    }

    struct MockVehicle {
        detail_flags: u32,
        vehicle_flags: u32,
        wake_request: bool,
        velocity: [f32; 3],
        angular_velocity: [f32; 3],
        speed: f32,
        clock: Vec<u32>,
        clock_cursor: usize,
        tick_velocities: Vec<[f32; 3]>,
        rest_on_tick: Option<u32>,
        fail_tick: Option<u32>,
        fail_update: bool,
        ticks_seen: u32,
        events: Vec<Event>,
    }

    impl MockVehicle {
        fn new(detail_flags: u32, vehicle_flags: u32, clock: Vec<u32>) -> Self {
            Self {
                detail_flags,
                vehicle_flags,
                wake_request: false,
                velocity: [0.0; 3],
                angular_velocity: [1.0, 2.0, 3.0],
                speed: 9.0,
                clock,
                clock_cursor: 0,
                tick_velocities: Vec::new(),
                rest_on_tick: None,
                fail_tick: None,
                fail_update: false,
                ticks_seen: 0,
                events: Vec::new(),
            }
        }
    }

    impl VehicleCalmBackend for MockVehicle {
        fn detail_flags(&self) -> u32 {
            self.detail_flags
        }
        fn set_detail_flags(&mut self, flags: u32) {
            self.detail_flags = flags;
            self.events.push(Event::SetDetailFlags(flags));
        }
        fn vehicle_flags(&self) -> u32 {
            self.vehicle_flags
        }
        fn set_vehicle_flags(&mut self, flags: u32) {
            self.vehicle_flags = flags;
            self.events.push(Event::SetVehicleFlags(flags));
        }
        fn set_wake_request(&mut self, on: bool) {
            self.wake_request = on;
            self.events.push(Event::SetWakeRequest(on));
        }
        fn velocity(&self) -> [f32; 3] {
            self.velocity
        }
        fn set_velocity_raw(&mut self, velocity: [f32; 3]) {
            self.velocity = velocity;
            self.events.push(Event::SetVelocityRaw(velocity));
        }
        fn set_angular_velocity(&mut self, angular_velocity: [f32; 3]) {
            self.angular_velocity = angular_velocity;
            self.events
                .push(Event::SetAngularVelocity(angular_velocity));
        }
        fn set_velocity_with_speed(&mut self, velocity: [f32; 3]) {
            self.velocity = velocity;
            self.speed =
                (velocity[0] * velocity[0] + velocity[1] * velocity[1] + velocity[2] * velocity[2])
                    .sqrt();
            self.events.push(Event::SetVelocityWithSpeed(velocity));
        }
        fn set_speed(&mut self, speed: f32) {
            self.speed = speed;
            self.events.push(Event::SetSpeed(speed));
        }
        fn tick(&mut self, dt_ms: u32) -> Result<(), String> {
            self.events.push(Event::Tick(dt_ms));
            self.ticks_seen += 1;
            if self.fail_tick == Some(self.ticks_seen) {
                return Err(format!("tick {} failed", self.ticks_seen));
            }
            if let Some(&vel) = self.tick_velocities.get(self.ticks_seen as usize - 1) {
                self.velocity = vel;
            }
            if self.rest_on_tick == Some(self.ticks_seen) {
                self.vehicle_flags |= VEHF_AT_REST;
            }
            Ok(())
        }
        fn update(&mut self, dt_ms: u32) -> Result<(), String> {
            self.events.push(Event::Update(dt_ms));
            if self.fail_update {
                return Err("update failed".into());
            }
            Ok(())
        }
        fn now_ms(&mut self) -> u32 {
            let value = *self
                .clock
                .get(self.clock_cursor)
                .or_else(|| self.clock.last())
                .unwrap_or(&0);
            self.clock_cursor += 1;
            self.events.push(Event::NowMs(value));
            value
        }
    }

    #[test]
    fn exact_binary_order_and_early_settle_on_vehf_at_rest() {
        let mut vehicle = MockVehicle::new(0xdfff, 0x1000_0000, vec![100, 100, 105]);
        vehicle.tick_velocities = vec![[1.0, 2.5, 3.0], [4.0, 5.0, 6.0]];
        vehicle.rest_on_tick = Some(2);

        let report = calm_vehicle(&mut vehicle, 20, None).unwrap();
        assert_eq!(
            report,
            CalmVehicleReport {
                calm: true,
                ticks: 2
            }
        );
        assert_eq!(vehicle.detail_flags, 0xdfff);
        assert_eq!(vehicle.vehicle_flags, 0x1000_0000);
        assert!(vehicle.wake_request);
        assert_eq!(vehicle.angular_velocity, [0.0; 3]);
        assert_eq!(vehicle.velocity, [0.0; 3]);
        assert_eq!(vehicle.speed, 0.0);

        // Tick 2 raised VEHF_AT_REST so it breaks before clamping velocity or polling now_ms again.
        assert_eq!(
            vehicle.events,
            vec![
                Event::SetDetailFlags(0x801),
                Event::SetWakeRequest(true),
                Event::SetVehicleFlags(1),
                Event::NowMs(100),
                Event::NowMs(100),
                Event::Tick(83),
                Event::SetVelocityRaw([0.0; 3]),
                Event::NowMs(105),
                Event::Tick(83),
                Event::SetVehicleFlags(0x1000_0000),
                Event::Update(83),
                Event::SetAngularVelocity([0.0; 3]),
                Event::SetVelocityWithSpeed([0.0; 3]),
                Event::SetSpeed(0.0),
                Event::SetDetailFlags(0xdfff),
            ]
        );
    }

    #[test]
    fn upward_velocity_clamp_is_strictly_greater_than_one_and_ignores_nan() {
        let mut vehicle = MockVehicle::new(0x00ff, 0x8, vec![0, 0, 1, 2, 3, 4, 25]);
        vehicle.tick_velocities = vec![
            [1.0, 1.0, 1.0],      // == 1.0: NOT zeroed
            [1.0, 1.0001, 1.0],   // > 1.0: zeroed
            [1.0, -3.0, 1.0],     // < 1.0: NOT zeroed
            [1.0, f32::NAN, 1.0], // NaN (unordered): NOT zeroed
            [1.0, 0.9999, 1.0],   // < 1.0: NOT zeroed
        ];

        let report = calm_vehicle(&mut vehicle, 20, None).unwrap();
        assert_eq!(
            report,
            CalmVehicleReport {
                calm: false,
                ticks: 5
            }
        );
        let raw_clears = vehicle
            .events
            .iter()
            .filter(|event| matches!(event, Event::SetVelocityRaw(_)))
            .count();
        assert_eq!(raw_clears, 1);
    }

    #[test]
    fn wrapping_u32_clock_budget_and_zero_time_and_max_ticks_guard() {
        // Unsigned wraparound across u32::MAX -> 0: start = u32::MAX - 5, time = 20.
        let start = u32::MAX - 5;
        let mut wrapping = MockVehicle::new(0x42, 0x80, vec![start, start, 4, 14]);
        // elapsed: 0 (<20) -> tick 1; (4 - start) = 10 (<20) -> tick 2; (14 - start) = 20 (>=20) -> stop.
        let report = calm_vehicle(&mut wrapping, 20, None).unwrap();
        assert_eq!(
            report,
            CalmVehicleReport {
                calm: false,
                ticks: 2
            }
        );
        assert_eq!(wrapping.detail_flags, 0x42);
        assert_eq!(wrapping.vehicle_flags, 0x80);

        // time == 0 runs zero ticks but still saves/restores flags and calls Update(83).
        let mut zero_time = MockVehicle::new(0x11, 0x22, vec![500, 500]);
        let report = calm_vehicle(&mut zero_time, 0, None).unwrap();
        assert_eq!(
            report,
            CalmVehicleReport {
                calm: false,
                ticks: 0
            }
        );
        assert!(zero_time.events.contains(&Event::Update(83)));
        assert!(!zero_time.events.iter().any(|e| matches!(e, Event::Tick(_))));

        // Optional max_ticks guard terminates a frozen clock cleanly.
        let mut frozen = MockVehicle::new(0x33, 0x44, vec![10]);
        let report = calm_vehicle(&mut frozen, 20, Some(3)).unwrap();
        assert_eq!(
            report,
            CalmVehicleReport {
                calm: false,
                ticks: 3
            }
        );
        assert_eq!(frozen.detail_flags, 0x33);
        assert_eq!(frozen.vehicle_flags, 0x44);
    }

    #[test]
    fn tick_and_update_errors_stop_without_fabricating_later_effects() {
        let mut tick_fail = MockVehicle::new(0x7, 0x9, vec![0, 0, 0]);
        tick_fail.fail_tick = Some(2);
        let err = calm_vehicle(&mut tick_fail, 20, None).unwrap_err();
        assert_eq!(err, "tick 2 failed");
        assert!(!tick_fail
            .events
            .iter()
            .any(|e| matches!(e, Event::Update(_))));
        assert_eq!(tick_fail.detail_flags, VEHDETAIL_CALM);

        let mut update_fail = MockVehicle::new(0x7, 0x9, vec![0, 20]);
        update_fail.fail_update = true;
        let err = calm_vehicle(&mut update_fail, 20, None).unwrap_err();
        assert_eq!(err, "update failed");
        assert_eq!(update_fail.vehicle_flags, 0x9);
        assert!(!update_fail
            .events
            .iter()
            .any(|e| matches!(e, Event::SetAngularVelocity(_))));
    }
}
