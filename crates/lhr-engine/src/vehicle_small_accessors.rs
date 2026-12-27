//! Small `C_Vehicle` / `C_car` getters, setters, state bits, and lifecycle ports.
//!
//! Pure rewrites of the inline accessors in `C_Vehicle.h` / `C_car.h` plus the
//! graduated `C_Vehicle` / `C_car` methods from `C_Vehicle.cpp`,
//! `C_Vehicle_sounds.cpp`, and `C_car.cpp`. Each function documents its
//! original GAME RVA (VA = RVA + 0x400000) and the mafia-re source lines.
//! Light setters return the wake-up edge explicitly: the original calls the
//! `wake_up` callback through `callback_context` (`C_Vehicle.h:308`), which
//! the dynamics/collision owner performs. No callback is invoked here.

#![forbid(unsafe_code)]

/// `VLIGHT_INDICATOR_AUTO` bit (mafia-re 113b5b6 `game/vehicles/C_Vehicle.h:105`).
pub const VLIGHT_INDICATOR_AUTO: u32 = 0x8;
/// `VLIGHT_LIGHT` bit (mafia-re 113b5b6 `game/vehicles/C_Vehicle.h:107`).
pub const VLIGHT_LIGHT: u32 = 0x80;
/// `VLIGHT_INDICATOR_L` bit (mafia-re 113b5b6 `game/vehicles/C_Vehicle.h:102`).
pub const VLIGHT_INDICATOR_L: u32 = 0x1;
/// `VLIGHT_INDICATOR_R` bit (mafia-re 113b5b6 `game/vehicles/C_Vehicle.h:103`).
pub const VLIGHT_INDICATOR_R: u32 = 0x2;
/// `VLIGHT_MAIN` bit (mafia-re 113b5b6 `game/vehicles/C_Vehicle.h:113`).
pub const VLIGHT_MAIN: u32 = 0x10000;
/// `VLIGHT_PROJECTORS` mask (mafia-re 113b5b6 `game/vehicles/C_Vehicle.h:117`).
pub const VLIGHT_PROJECTORS: u32 = 0xff00000;

/// RVA 0x7b1f0, VA 0x47b1f0 (`C_Vehicle::GetNumSeats`,
/// mafia-re 113b5b6 `game/vehicles/C_Vehicle.h:179-183`).
/// Returns the seat count as the original `int` return.
pub fn vehicle_get_num_seats(seat_count: usize) -> i32 {
    seat_count as i32
}

/// RVA 0x7b220, VA 0x47b220 (`C_Vehicle::SetIndicatorAuto`,
/// mafia-re 113b5b6 `game/vehicles/C_Vehicle.h:286-293`).
/// Sets or clears `VLIGHT_INDICATOR_AUTO`. Never wakes the vehicle.
pub fn vehicle_set_indicator_auto(lights: u32, on: bool) -> u32 {
    if on {
        lights | VLIGHT_INDICATOR_AUTO
    } else {
        lights & !VLIGHT_INDICATOR_AUTO
    }
}

/// RVA 0x7b250, VA 0x47b250 (`C_Vehicle::SetLight`,
/// mafia-re 113b5b6 `game/vehicles/C_Vehicle.h:333-342`).
/// Sets or clears `VLIGHT_LIGHT`. The boolean is the deferred wake-up edge.
pub fn vehicle_set_light(lights: u32, on: bool) -> (u32, bool) {
    let next = if on {
        lights | VLIGHT_LIGHT
    } else {
        lights & !VLIGHT_LIGHT
    };
    (next, true)
}

/// RVA 0x7b280, VA 0x47b280 (`C_Vehicle::SetIndicatorL`,
/// mafia-re 113b5b6 `game/vehicles/C_Vehicle.h:345-357`).
/// No-op while `VLIGHT_INDICATOR_AUTO` is set. Wakes only when switching on.
pub fn vehicle_set_indicator_l(lights: u32, on: bool) -> (u32, bool) {
    if lights & VLIGHT_INDICATOR_AUTO != 0 {
        return (lights, false);
    }
    if on {
        (lights | VLIGHT_INDICATOR_L, true)
    } else {
        (lights & !VLIGHT_INDICATOR_L, false)
    }
}

/// RVA 0x7b2c0, VA 0x47b2c0 (`C_Vehicle::SetIndicatorR`,
/// mafia-re 113b5b6 `game/vehicles/C_Vehicle.h:359-371`).
/// Mirrors `SetIndicatorL` for the right indicator.
pub fn vehicle_set_indicator_r(lights: u32, on: bool) -> (u32, bool) {
    if lights & VLIGHT_INDICATOR_AUTO != 0 {
        return (lights, false);
    }
    if on {
        (lights | VLIGHT_INDICATOR_R, true)
    } else {
        (lights & !VLIGHT_INDICATOR_R, false)
    }
}

/// RVA 0x7b300, VA 0x47b300 (`C_Vehicle::SetMainLights`,
/// mafia-re 113b5b6 `game/vehicles/C_Vehicle.h:372-381`).
/// Sets or clears `VLIGHT_MAIN`. The boolean is the deferred wake-up edge.
pub fn vehicle_set_main_lights(lights: u32, on: bool) -> (u32, bool) {
    let next = if on {
        lights | VLIGHT_MAIN
    } else {
        lights & !VLIGHT_MAIN
    };
    (next, true)
}

/// RVA 0x7b340, VA 0x47b340 (`C_Vehicle::SetProjectors`,
/// mafia-re 113b5b6 `game/vehicles/C_Vehicle.h:384-391`).
/// Replaces the `VLIGHT_PROJECTORS` field with the masked input, as the
/// original's two statements do. The boolean is the deferred wake-up edge.
pub fn vehicle_set_projectors(lights: u32, projectors: u32) -> (u32, bool) {
    let next = (lights & !VLIGHT_PROJECTORS) | (projectors & VLIGHT_PROJECTORS);
    (next, true)
}

/// RVA 0x7b380, VA 0x47b380 (`C_Vehicle::GetProjectors`,
/// mafia-re 113b5b6 `game/vehicles/C_Vehicle.h:392-396`).
/// Returns the masked projector field.
pub fn vehicle_get_projectors(lights: u32) -> u32 {
    lights & VLIGHT_PROJECTORS
}

/// RVA 0x7b390, VA 0x47b390 (`C_Vehicle::GetNumWheels`,
/// mafia-re 113b5b6 `game/vehicles/C_Vehicle.h:397-401`).
/// Returns the stored wheel count.
pub fn vehicle_get_num_wheels(num_wheels: i32) -> i32 {
    num_wheels
}

/// Tank-hit store written by `C_car::SetTankHitCount`
/// (mafia-re 113b5b6 `game/vehicles/C_car.h:287-289`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CarTankHits {
    /// `tank_hits_left` (mafia-re 113b5b6 `game/vehicles/C_car.h:289`).
    pub left: i32,
    /// `tank_hit_count` (mafia-re 113b5b6 `game/vehicles/C_car.h:290`).
    pub count: i32,
}

/// RVA 0x7b3a0, VA 0x47b3a0 (`C_car::SetTankHitCount`,
/// mafia-re 113b5b6 `game/vehicles/C_car.h:177-181`).
/// Stores `count` into both tank-hit words.
pub fn car_set_tank_hit_count(hits: &mut CarTankHits, count: i32) {
    hits.left = count;
    hits.count = count;
}

/// RVA 0x7b3c0, VA 0x47b3c0 (`C_car::SetMustSteal`,
/// mafia-re 113b5b6 `game/vehicles/C_car.h:182-186`).
/// Stores the must-steal flag.
pub fn car_set_must_steal(slot: &mut bool, on: bool) {
    *slot = on;
}

/// RVA 0x7b3d0, VA 0x47b3d0 (`C_car::SetDestroyMotor`,
/// mafia-re 113b5b6 `game/vehicles/C_car.h:187-191`).
/// Stores the destroy-motor flag.
pub fn car_set_destroy_motor(slot: &mut bool, destroy: bool) {
    *slot = destroy;
}

/// RVA 0x7b400, VA 0x47b400 (`C_car::SetShowDamage`,
/// mafia-re 113b5b6 `game/vehicles/C_car.h:202-206`).
/// Stores the show-damage flag.
pub fn car_set_show_damage(slot: &mut bool, show: bool) {
    *slot = show;
}

/// RVA 0x7b490, VA 0x47b490 (`C_car::SetUnbreakable`,
/// mafia-re 113b5b6 `game/vehicles/C_car.h:238-242`).
/// Stores the raw `CARF_UNBREAKABLE` flags word.
pub fn car_set_unbreakable(slot: &mut u32, flags: u32) {
    *slot = flags;
}

/// RVA 0x7b4a0, VA 0x47b4a0 (`SetRecordPlaying`,
/// mafia-re 113b5b6 `game/vehicles/C_car.h:340-344`).
/// Stores the global cutscene-record flag.
pub fn car_set_record_playing(slot: &mut bool, on: bool) {
    *slot = on;
}

/// RVA 0x7b0e0, VA 0x47b0e0 (`C_Vehicle::GetSpecialDynamicColls`,
/// mafia-re 113b5b6 `game/vehicles/C_Vehicle.h:260-264`).
/// Reads the `special_dynamic_colls` flag at 0x1faa.
pub fn vehicle_get_special_dynamic_colls(flag: bool) -> bool {
    flag
}

/// RVA 0x7b100, VA 0x47b100 (`C_Vehicle::SetVelocity`,
/// mafia-re 113b5b6 `game/vehicles/C_Vehicle.h:270-277`).
/// Stores the velocity vector and refreshes `speed` as its magnitude.
/// Returns the new speed and the deferred wake-up edge (always requested;
/// the owner invokes `wake_up` through `callback_context` when present).
pub fn vehicle_set_velocity(velocity: [f32; 3]) -> ([f32; 3], f32, bool) {
    let speed =
        (velocity[0] * velocity[0] + velocity[1] * velocity[1] + velocity[2] * velocity[2]).sqrt();
    (velocity, speed, true)
}

/// RVA 0x7b1b0, VA 0x47b1b0 (`C_Vehicle::SetAngularVelocity`,
/// mafia-re 113b5b6 `game/vehicles/C_Vehicle.h:278-284`).
/// Stores the angular velocity. The boolean is the deferred wake-up edge
/// (always requested; the owner invokes `wake_up` when present).
pub fn vehicle_set_angular_velocity(angular_velocity: [f32; 3]) -> ([f32; 3], bool) {
    (angular_velocity, true)
}

/// RVA 0x7b3f0, VA 0x47b3f0 (`C_car::GetModelName`,
/// mafia-re 113b5b6 `game/vehicles/C_car.h:197-201`).
/// Returns the model-name field up to the first NUL byte, mirroring the
/// original `char *` return without exposing the trailing fill.
pub fn car_get_model_name(model_name: &[u8]) -> &[u8] {
    let end = model_name
        .iter()
        .position(|&b| b == 0)
        .unwrap_or(model_name.len());
    &model_name[..end]
}

/// RVA 0x7b410, VA 0x47b410 (`C_car::Lock`,
/// mafia-re 113b5b6 `game/vehicles/C_car.h:207-214`).
/// Counts the `CAR_LOCK` locks up or down with wrapping `i32` arithmetic.
pub fn car_lock(locks: i32, lock: bool) -> i32 {
    if lock {
        locks.wrapping_add(1)
    } else {
        locks.wrapping_sub(1)
    }
}

/// RVA 0x7b440, VA 0x47b440 (`C_car::SetTemporary`,
/// mafia-re 113b5b6 `game/vehicles/C_car.h:215-219`).
/// Stores the temporary-car flag.
pub fn car_set_temporary(slot: &mut bool, temporary: bool) {
    *slot = temporary;
}

/// RVA 0x7b450, VA 0x47b450 (`C_car::SetShowEnergy`,
/// mafia-re 113b5b6 `game/vehicles/C_car.h:221-227`).
/// Stores the new value and returns the previous one.
pub fn car_set_show_energy(slot: &mut i32, show: i32) -> i32 {
    let old = *slot;
    *slot = show;
    old
}

/// RVA 0x7b470, VA 0x47b470 (`C_car::SetUnknown217c`,
/// mafia-re 113b5b6 `game/vehicles/C_car.h:228-232`).
/// Stores the flag at 0x217c.
pub fn car_set_unknown_217c(slot: &mut bool, on: bool) {
    *slot = on;
}

/// RVA 0x7b480, VA 0x47b480 (`C_car::SetAxis`,
/// mafia-re 113b5b6 `game/vehicles/C_car.h:233-237`).
/// Stores the axis word (`CAR_SETAXIS` sets 1).
pub fn car_set_axis(slot: &mut i32, value: i32) {
    *slot = value;
}

/// RVA 0x7b4b0, VA 0x47b4b0 (`C_car::SetDynamicCollsOff`,
/// mafia-re 113b5b6 `game/vehicles/C_car.h:246-250`).
/// Maps to `SetDynamicCollsOn(!off, GetUnknown1fac())`: returns the
/// `(on, unknown)` pair the owner stores. Collider attach/detach and the
/// wake-up edge stay deferred to the collision owner.
pub fn car_set_dynamic_colls_off(off: bool, keep_unknown: bool) -> (bool, bool) {
    (!off, keep_unknown)
}

/// RVA 0xa9bf0, VA 0x4a9bf0 (`C_Vehicle::GetEngineOn`,
/// mafia-re 113b5b6 `game/vehicles/C_Vehicle.h:404-408`).
/// Reads the engine-running flag.
pub fn vehicle_get_engine_on(engine_on: bool) -> bool {
    engine_on
}

/// RVA 0xa9c00, VA 0x4a9c00 (`C_Vehicle::SetAutoGearing`,
/// mafia-re 113b5b6 `game/vehicles/C_Vehicle.h:409-413`).
/// Stores the automatic-gearing flag.
pub fn vehicle_set_auto_gearing(slot: &mut bool, automatic: bool) {
    *slot = automatic;
}

/// RVA 0xa9c10, VA 0x4a9c10 (`C_Vehicle::SetHorn`,
/// mafia-re 113b5b6 `game/vehicles/C_Vehicle.h:414-418`).
/// Stores the horn flag.
pub fn vehicle_set_horn(slot: &mut bool, on: bool) {
    *slot = on;
}

/// RVA 0xa9c20, VA 0x4a9c20 (`C_Vehicle::GetSiren`,
/// mafia-re 113b5b6 `game/vehicles/C_Vehicle.h:419-423`).
/// Reads the siren flag.
pub fn vehicle_get_siren(siren: bool) -> bool {
    siren
}

/// RVA 0xa9c30, VA 0x4a9c30 (`C_Vehicle::GetVelocityRef`,
/// mafia-re 113b5b6 `game/vehicles/C_Vehicle.h:424-428`).
/// Returns the stored velocity vector by reference.
pub fn vehicle_velocity_ref(velocity: &[f32; 3]) -> &[f32; 3] {
    velocity
}

/// RVA 0xa9c40, VA 0x4a9c40 (`C_Vehicle::IsUnknown540`,
/// mafia-re 113b5b6 `game/vehicles/C_Vehicle.h:429-435`).
/// True while either of the 0x540/0x544 words is nonzero. The comparison is
/// the IEEE `!=` against 0.0, so NaN counts as nonzero exactly like the
/// original float comparison.
pub fn vehicle_is_unknown_540(first: f32, second: f32) -> bool {
    first != 0.0 || second != 0.0
}

/// RVA 0xa9c70, VA 0x4a9c70 (`C_Vehicle::GetUnknownC48`,
/// mafia-re 113b5b6 `game/vehicles/C_Vehicle.h:436-440`).
/// Returns the stored 0xc48 vector by reference.
pub fn vehicle_unknown_c48(stored: &[f32; 3]) -> &[f32; 3] {
    stored
}

/// RVA 0xa9c80, VA 0x4a9c80 (`C_Vehicle::GetUp`,
/// mafia-re 113b5b6 `game/vehicles/C_Vehicle.h:441-445`).
/// Returns the stored up-axis vector by reference.
pub fn vehicle_up(up: &[f32; 3]) -> &[f32; 3] {
    up
}

/// RVA 0xa9c90, VA 0x4a9c90 (`C_Vehicle::GetWheel`,
/// mafia-re 113b5b6 `game/vehicles/C_Vehicle.h:446-450`).
/// Returns the opaque identity of wheel `index`. In-range indices mirror the
/// original `wheels[i]` read; out-of-range indices yield `None` instead of
/// the native out-of-bounds read. Wheel identities never cross as pointers.
pub fn vehicle_get_wheel(wheels: &[u32], index: i32) -> Option<u32> {
    if index < 0 {
        return None;
    }
    wheels.get(index as usize).copied()
}

/// `S_wheel::flags` collision bit copied by `GetCarWheelColl` and
/// `SetCarWheelColl` (mafia-re 113b5b6 `game/vehicles/C_Vehicle.h:90`).
pub const WHEELF_COLLISION: u32 = 8;

/// RVA 0x1e9c0, VA 0x41e9c0 (`C_car::GetLevelsCount`,
/// mafia-re 113b5b6 `game/vehicles/C_car.cpp:340-345`).
/// Returns the tuning-level count as the original `int` return.
pub fn car_levels_count(level_count: usize) -> i32 {
    level_count as i32
}

/// RVA 0x1e9f0, VA 0x41e9f0 (`C_car::GetActualLevel`,
/// mafia-re 113b5b6 `game/vehicles/C_car.cpp:347-351`).
/// Reads the stored tuning level.
pub fn car_actual_level(actual_level: i32) -> i32 {
    actual_level
}

/// One seat latch projected for `C_car::GetOwner`: the occupancy flag plus
/// the opaque owner identity (`S_car_seat` at mafia-re 113b5b6
/// `game/vehicles/C_car.h:44-51`). Pointers never cross this boundary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CarSeatSlot {
    pub occupied: bool,
    pub owner: u32,
}

/// RVA 0x1dec0, VA 0x41dec0 (`C_car::GetOwner`,
/// mafia-re 113b5b6 `game/vehicles/C_car.cpp:325-332`).
/// Returns the seat owner's opaque identity, or `None` for the original
/// NULL: a negative seat, a seat past the vector, or an unoccupied seat.
pub fn car_get_owner(seats: &[CarSeatSlot], seat: i32) -> Option<u32> {
    if seat < 0 {
        return None;
    }
    let slot = seats.get(seat as usize)?;
    if slot.occupied {
        Some(slot.owner)
    } else {
        None
    }
}

/// RVA 0x29770, VA 0x429770 (`C_car::SetEnterProtect1`,
/// mafia-re 113b5b6 `game/vehicles/C_car.cpp:430-441`).
/// Sets or clears the seat bit in `enter_protect` and raises
/// `wake_request`. The `SetActState(ACTSTATE_ACTIVE)` call stays with the
/// actor owner. The shift is `wrapping_shl`, so huge seats wrap instead of
/// the native shift overflow; negative seats cannot be expressed.
pub fn car_set_enter_protect1(
    enter_protect: &mut u32,
    wake_request: &mut bool,
    seat: u32,
    on: bool,
) {
    let bit = 1u32.wrapping_shl(seat);
    if on {
        *enter_protect |= bit;
    } else {
        *enter_protect &= !bit;
    }
    *wake_request = true;
}

/// RVA 0x297b0, VA 0x4297b0 (`C_car::GetCarWheelColl`,
/// mafia-re 113b5b6 `game/vehicles/C_car.cpp:443-450`).
/// Copies each wheel's `WHEELF_COLLISION` flag into `out`, over the shared
/// prefix of both slices (the original bounds by `min(num, num_wheels)`).
pub fn car_get_wheel_coll(flags: &[u32], out: &mut [bool]) {
    let count = flags.len().min(out.len());
    for (index, slot) in out.iter_mut().enumerate().take(count) {
        *slot = flags[index] & WHEELF_COLLISION != 0;
    }
}

/// RVA 0x29800, VA 0x429800 (`C_car::SetCarWheelColl`,
/// mafia-re 113b5b6 `game/vehicles/C_car.cpp:452-464`).
/// Writes each input flag into the matching wheel's `WHEELF_COLLISION` bit,
/// over the shared prefix of both slices.
pub fn car_set_wheel_coll(flags: &mut [u32], colls: &[bool]) {
    let count = flags.len().min(colls.len());
    for (index, flag) in flags.iter_mut().enumerate().take(count) {
        if colls[index] {
            *flag |= WHEELF_COLLISION;
        } else {
            *flag &= !WHEELF_COLLISION;
        }
    }
}

/// RVA 0x29dd0, VA 0x429dd0 (`C_car::GetActorSpeed`,
/// mafia-re 113b5b6 `game/vehicles/C_car.cpp:593-597`).
/// Copies the stored velocity into the caller's speed vector.
pub fn car_get_actor_speed(velocity: [f32; 3]) -> [f32; 3] {
    velocity
}

/// RVA 0x29e50, VA 0x429e50 (`C_car::GetTimeParking`,
/// mafia-re 113b5b6 `game/vehicles/C_car.cpp:479-484`).
/// Elapsed milliseconds since `parking_time` as the original unsigned
/// subtraction (`GetGameTime() - parking_time` with 32-bit wrapping). The
/// mission-clock read stays with the mission owner; only the arithmetic
/// leaf lives here.
pub fn car_parked_duration(game_time: u32, parking_time: u32) -> u32 {
    game_time.wrapping_sub(parking_time)
}

/// Force-feedback profile scales stored by `C_car::SetForceFeedback`
/// (mafia-re 113b5b6 `game/vehicles/C_car.cpp:24-34`, globals at GAME
/// 0x6322dc-0x6322ec).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarForceFeedbackScales {
    pub volume: f32,
    pub tire_grip: f32,
    pub collisions: f32,
    pub suspension: f32,
    pub revs: f32,
}

/// RVA 0x2bb90, VA 0x42bb90 (`C_car::SetForceFeedback`,
/// mafia-re 113b5b6 `game/vehicles/C_car.cpp:485-493`).
/// Stores the five profile scales in argument order.
pub fn car_set_force_feedback(
    slot: &mut CarForceFeedbackScales,
    volume: f32,
    tire_grip: f32,
    collisions: f32,
    suspension: f32,
    revs: f32,
) {
    slot.volume = volume;
    slot.tire_grip = tire_grip;
    slot.collisions = collisions;
    slot.suspension = suspension;
    slot.revs = revs;
}

/// RVA 0xef0d0, VA 0x4ef0d0 (`C_Vehicle::SetSoundVolume`,
/// mafia-re `game/vehicles/C_Vehicle_sounds.cpp:1655-1658`).
/// Stores the vehicle-sound volume (`C_Vehicle::sound_volume`, GAME 0x634b00,
/// default 1.0).
pub fn vehicle_set_sound_volume(slot: &mut f32, volume: f32) {
    *slot = volume;
}

/// Explicit boundary for the still-unimplemented small vehicle setters and
/// queries below. The entries name the original PC addresses (VA); the
/// actor/scene/frame/sound/device owners stay outside this contract, so each
/// reports the boundary instead of staging a value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum VehicleSmallStubError {
    Unsupported { entry: u32 },
}

/// `C_car::SetOwner` 0x41d810: seats an actor, NULL clears it.
pub const CAR_SET_OWNER_ENTRY: u32 = 0x41d810;
/// `C_car::SetActualLevel` 0x41ea00: selects the tuning level.
pub const CAR_SET_ACTUAL_LEVEL_ENTRY: u32 = 0x41ea00;
/// `C_car::InitFFEffects` 0x41eb00: builds force-feedback effects.
pub const CAR_INIT_FF_EFFECTS_ENTRY: u32 = 0x41eb00;
/// `C_car::DoneFFEffects` 0x41eca0: frees force-feedback effects.
pub const CAR_DONE_FF_EFFECTS_ENTRY: u32 = 0x41eca0;
/// `C_Vehicle::SetPower` 0x4cb130: engine power input.
pub const VEHICLE_SET_POWER_ENTRY: u32 = 0x4cb130;
/// `C_Vehicle::SetBrake` 0x4cb2d0: brake input.
pub const VEHICLE_SET_BRAKE_ENTRY: u32 = 0x4cb2d0;
/// `C_Vehicle::SetProjectorSize` 0x4cd640: projector-light size.
pub const VEHICLE_SET_PROJECTOR_SIZE_ENTRY: u32 = 0x4cd640;
/// `C_Vehicle::SetSteeringLinearity` 0x4cb570: steering linearity.
pub const VEHICLE_SET_STEERING_LINEARITY_ENTRY: u32 = 0x4cb570;
/// `C_Vehicle::SetSpeedLimit` 0x4cb6a0: speed limiter.
pub const VEHICLE_SET_SPEED_LIMIT_ENTRY: u32 = 0x4cb6a0;
/// `C_Vehicle::EnableSounds` 0x4cb780: vehicle sounds on/off.
pub const VEHICLE_ENABLE_SOUNDS_ENTRY: u32 = 0x4cb780;
/// `C_car::IsSeatLeft` 0x42ba10: whether a seat is on the left.
pub const CAR_IS_SEAT_LEFT_ENTRY: u32 = 0x42ba10;
/// `C_car::GetSeatProperty` 0x41dc30: seat flags query.
pub const CAR_GET_SEAT_PROPERTY_ENTRY: u32 = 0x41dc30;
/// `C_car::GetPlacementFromTCK` 0x41c550: seat animation placement query.
pub const CAR_GET_PLACEMENT_FROM_TCK_ENTRY: u32 = 0x41c550;
/// `C_car::SetEnterProtect` 0x429580: keeps humans from getting in or out.
pub const CAR_SET_ENTER_PROTECT_ENTRY: u32 = 0x429580;
/// `C_car::ShowCarEnergy` 0x429450: the car's energy for the HUD.
pub const CAR_SHOW_CAR_ENERGY_ENTRY: u32 = 0x429450;
/// `C_car::_RepairPosition` 0x41e690: repairs the car position.
pub const CAR_REPAIR_POSITION_ENTRY: u32 = 0x41e690;
/// `C_car::GetPlacementFromTCK1` 0x41c680: place by the car and direction.
pub const CAR_GET_PLACEMENT_FROM_TCK1_ENTRY: u32 = 0x41c680;
/// `C_car::GetMaterialID` 0x423540: material id of a frame, base-delegating.
pub const CAR_GET_MATERIAL_ID_ENTRY: u32 = 0x423540;
/// `C_car::ChangeState` 0x429a80: state switch, base-delegating.
pub const CAR_CHANGE_STATE_ENTRY: u32 = 0x429a80;
/// `C_car::SoundsChange` 0x429df0: sound change dispatch, base-delegating.
pub const CAR_SOUNDS_CHANGE_ENTRY: u32 = 0x429df0;
/// `C_car::SaveGameLoad` 0x42bdc0: savegame load, base-delegating.
pub const CAR_SAVE_GAME_LOAD_ENTRY: u32 = 0x42bdc0;
/// `C_car::RecordKey` 0x42c010: cutscene record key, base-delegating.
pub const CAR_RECORD_KEY_ENTRY: u32 = 0x42c010;
/// `C_car::PlayRecord` 0x42c220: cutscene record playback, base-delegating.
pub const CAR_PLAY_RECORD_ENTRY: u32 = 0x42c220;
/// `C_car::PlayStep` 0x42c3e0: cutscene record step, base-delegating.
pub const CAR_PLAY_STEP_ENTRY: u32 = 0x42c3e0;
/// `C_car::AddToCutscene` 0x42c7b0: cutscene membership, base-delegating.
pub const CAR_ADD_TO_CUTSCENE_ENTRY: u32 = 0x42c7b0;
/// `C_car::GetInvModelMatrix` 0x4293e0: inverse model matrix, cached or
/// refreshed from the model frame.
pub const CAR_GET_INV_MODEL_MATRIX_ENTRY: u32 = 0x4293e0;
/// `C_Vehicle::Deactivate` 0x4c31e0: deactivates the vehicle with flags.
pub const VEHICLE_DEACTIVATE_ENTRY: u32 = 0x4c31e0;
/// `C_Vehicle::ExternalImpuls` 0x4cb7e0: impulse push at a position.
pub const VEHICLE_EXTERNAL_IMPULS_ENTRY: u32 = 0x4cb7e0;
/// `C_Vehicle::CalmVehicle` 0x4ce960: settles the vehicle.
pub const VEHICLE_CALM_VEHICLE_ENTRY: u32 = 0x4ce960;
/// `C_car::CarExplosion` 0x421d60: blows the car up.
pub const CAR_EXPLOSION_ENTRY: u32 = 0x421d60;
/// `C_car::DeactivateCar` 0x422ad0: takes the car out of the game.
pub const CAR_DEACTIVATE_CAR_ENTRY: u32 = 0x422ad0;
/// `C_car::Reset` 0x422be0: resets the car.
pub const CAR_RESET_ENTRY: u32 = 0x422be0;
/// `C_car::ResetCar` 0x422ee0: resets the car after scripts.
pub const CAR_RESET_CAR_ENTRY: u32 = 0x422ee0;
/// `C_car::IsPossibleColl` 0x4248e0: collision query, base-delegating.
pub const CAR_IS_POSSIBLE_COLL_ENTRY: u32 = 0x4248e0;
/// `C_car::PrepareCarToShow` 0x429e70: readies a model for the encyclopedia.
pub const CAR_PREPARE_CAR_TO_SHOW_ENTRY: u32 = 0x429e70;
/// `C_car::OdjebajTuStrechu` 0x42ba70: takes the roof off or puts it back.
pub const CAR_ODJEBAJ_TU_STRECHU_ENTRY: u32 = 0x42ba70;
/// `C_car::SaveGameGetSize` 0x42bbd0: savegame size, base-delegating.
pub const CAR_SAVE_GAME_GET_SIZE_ENTRY: u32 = 0x42bbd0;
/// `C_car::SaveGameSave` 0x42bbf0: savegame save, base-delegating.
pub const CAR_SAVE_GAME_SAVE_ENTRY: u32 = 0x42bbf0;
/// `C_car::PlaceAtTime` 0x42c7d0: cutscene placement, base-delegating.
pub const CAR_PLACE_AT_TIME_ENTRY: u32 = 0x42c7d0;
/// `C_car::GetRecordPos` 0x42cad0: cutscene record position, base-delegating.
pub const CAR_GET_RECORD_POS_ENTRY: u32 = 0x42cad0;

// ---------------------------------------------------------------------------
// Exact native constants shared across the graduated C_Vehicle / C_car ports
// ---------------------------------------------------------------------------

/// `MRG_ZERO` threshold (`ls3df/ls3df.h:48`).
const MRG_ZERO: f32 = 1e-8;
/// Native `PI` macro (`ls3df/I3D/I3d_math.h:12`).
const PI_F32: f32 = core::f32::consts::PI;
/// Row-major 4x4 identity matrix.
const IDENTITY_MAT4: [[f32; 4]; 4] = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

/// `VEHDEACT_UNLINK` (`game/vehicles/C_Vehicle.h:361`).
pub const VEHDEACT_UNLINK: u32 = 0x1;
/// `VEHDEACT_SLAIFS_OFF` (`game/vehicles/C_Vehicle.h:362`).
pub const VEHDEACT_SLAIFS_OFF: u32 = 0x2;
/// `LIGHTF_SPECIAL_PROJECTOR` (`game/vehicles/C_Vehicle.h:735`).
pub const LIGHTF_SPECIAL_PROJECTOR: u32 = 0x8000_0000;

/// Additional `C_Vehicle::lights` bits (`game/vehicles/C_Vehicle.h:282-295`).
pub const VLIGHT_LIGHT_L: u32 = 0x10;
pub const VLIGHT_LIGHT_R: u32 = 0x20;
pub const VLIGHT_BRAKE: u32 = 0x100;
pub const VLIGHT_BRAKE_AUTO: u32 = 0x800;
pub const VLIGHT_REVERSE: u32 = 0x1000;
pub const VLIGHT_REVERSE_AUTO: u32 = 0x8000;
pub const VLIGHT_PROJECTOR_INDICATOR: u32 = 0x10_0000;
pub const VLIGHT_PROJECTOR_LIGHT: u32 = 0x20_0000;
pub const VLIGHT_PROJECTOR_BACK_INDICATOR: u32 = 0x40_0000;
pub const VLIGHT_PROJECTOR_MAIN: u32 = 0x80_0000;
pub const VLIGHT_PROJECTOR_BRAKE: u32 = 0x100_0000;
pub const VLIGHT_PROJECTOR_REVERSE: u32 = 0x200_0000;

/// `LIGHTTYPE_*` values (`game/vehicles/C_Vehicle.h:723-731`).
pub const LIGHTTYPE_INDICATOR_L: u16 = 1;
pub const LIGHTTYPE_INDICATOR_R: u16 = 2;
pub const LIGHTTYPE_BACK_INDICATOR_L: u16 = 3;
pub const LIGHTTYPE_BACK_INDICATOR_R: u16 = 4;
pub const LIGHTTYPE_LIGHT_L: u16 = 5;
pub const LIGHTTYPE_LIGHT_R: u16 = 6;
pub const LIGHTTYPE_REAR: u16 = 7;
pub const LIGHTTYPE_BRAKE: u16 = 8;
pub const LIGHTTYPE_REVERSE: u16 = 9;

/// `WHEELF_SKIDDING` (`game/vehicles/C_Vehicle.h:194`).
pub const WHEELF_SKIDDING: u32 = 0x10;
/// `WHEELF_DROPPED_OUT` (`game/vehicles/C_Vehicle.h:204`).
pub const WHEELF_DROPPED_OUT: u32 = 0x4000_0000;

/// `INITCARF_SOUNDS` (`game/vehicles/C_Vehicle.h:323`).
pub const INITCARF_SOUNDS: u32 = 0x2;
/// `VEHINITF_NO_SLAIFS` (`game/vehicles/C_Vehicle.h:357`).
pub const VEHINITF_NO_SLAIFS: u32 = 0x1;
/// `VEHINITF_NO_RUNNING_GEAR` (`game/vehicles/C_Vehicle.h:358`).
pub const VEHINITF_NO_RUNNING_GEAR: u32 = 0x2;

/// `DEFZONEF_HIDDEN` (`game/vehicles/C_Vehicle.h:774`).
pub const DEFZONEF_HIDDEN: u16 = 0x1;
/// `DEFZONE_*` kinds (`game/vehicles/C_Vehicle.h:784-792`).
pub const DEFZONE_BODY: u16 = 1;
pub const DEFZONE_BUMPER: u16 = 2;
pub const DEFZONE_GLASS: u16 = 3;
pub const DEFZONE_MIRROR: u16 = 4;
pub const DEFZONE_LIGHT: u16 = 5;
pub const DEFZONE_WING: u16 = 6;
pub const DEFZONE_SPZ: u16 = 7;
pub const DEFZONE_DOOR: u16 = 8;
pub const DEFZONE_ROOF: u16 = 9;

/// `C_car` sound / action / actor / material / collision / FF constants.
pub const CAR_SOUND_PRIORITY_PLAYER: i32 = 0x14;
pub const USING_ACTION_GET_IN_FRONT: i32 = 2003;
pub const USING_ACTION_GET_IN_BACK: i32 = 2004;
pub const USING_ACTION_HIJACK_CAR: i32 = 2009;
pub const ACTSTATE_ACTIVE: i32 = 0;
pub const ACTSTATE_INACTIVE: i32 = 1;
pub const ACTSTATE_NONE: i32 = 2;
pub const ACTF_CUTSCENE_PLAYED: u32 = 0x1;
pub const ACTF_CUTSCENE_PLAY: u32 = 0x4;
pub const ACTOR_PLAYER: i32 = 2;
pub const ACTOR_ENTITY: i32 = 0x1b;
pub const SOUNDS_ON: i32 = 0x7b;
pub const COLF_ALL: u32 = 0xffff_ffff;
pub const CAR_EXPLOSION_RANGE: f32 = 10.0;
pub const CAR_EXPLOSION_POWER: f32 = 200.0;
pub const CAR_EXPLOSION_SOUND: i32 = 0xb7;
pub const MAT_CARPET: i32 = 0x12;
pub const MAT_METAL_STRUCTURE: i32 = 19;
pub const MAT_SHEET_METAL: i32 = 20;
pub const MAT_GLASS: i32 = 24;

/// Force-feedback effect type IDs (`ijoy/ijoy.h:134-145`).
pub const FF_SQUARE: i32 = 2;
pub const FF_SINE: i32 = 3;
pub const FF_SPRING: i32 = 7;
pub const FF_FRICTION: i32 = 10;

/// Packed `S_car_savegame` header version and exact size (`game/vehicles/C_car.h:412-463`).
pub const CAR_SAVEGAME_VERSION: u16 = 3;
pub const CAR_SAVEGAME_SIZE: usize = 0x7b;
/// Upper bound on caller-supplied vehicle state chunk bytes during save to prevent OOM.
const MAX_VEHICLE_STATE_SAVE_BYTES: usize = 16 * 1024 * 1024;

/// Cutscene record constants (`game/vehicles/C_car.h:394-407`, `game/actors/C_DropOut.h:19-25`).
pub const CAR_REC_TYPE_PLAIN: i32 = 1;
pub const CAR_REC_TYPE_PART: i32 = 2;
pub const CAR_REC_SIZE_PLAIN: usize = 0x2c;
pub const CAR_REC_SIZE_PART: usize = 0x38;
pub const CAR_REC_MIN_TIME: i32 = 50;
pub const CAR_REC_MAX_WHEELS: usize = 8;
pub const CAR_REC_GEAR_SHIFT: u32 = 24;
pub const CAR_REC_STEER_SHIFT: u32 = 16;
pub const CAR_PART_KIND: u32 = 7;
pub const CAR_PART_INDEX_SHIFT: u32 = 8;
pub const DROPOUT_WHEEL: u32 = 1;
pub const DROPOUT_BUMPER: u32 = 2;
pub const DROPOUT_LIGHT: u32 = 3;
pub const DROPOUT_SPZ: u32 = 4;
pub const DROPOUT_MIRROR: u32 = 5;
pub const DROPOUT_WING: u32 = 6;
pub const DROPOUT_DOOR: u32 = 7;

// ---------------------------------------------------------------------------
// Private LS3DF math helpers (matching I3d_math.h / I3d_math.cpp / g_colls.h)
// ---------------------------------------------------------------------------

#[inline]
fn vec3_add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[inline]
fn vec3_sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
fn vec3_scale(v: [f32; 3], s: f32) -> [f32; 3] {
    [v[0] * s, v[1] * s, v[2] * s]
}

#[inline]
fn vec3_mul_elem(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] * b[0], a[1] * b[1], a[2] * b[2]]
}

#[inline]
fn vec3_dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
fn vec3_cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[inline]
fn vec3_mag(v: [f32; 3]) -> f32 {
    let sq = vec3_dot(v, v);
    if sq < MRG_ZERO {
        return 0.0;
    }
    if (sq - 1.0).abs() < MRG_ZERO {
        return 1.0;
    }
    sq.sqrt()
}

/// Exact `S_vector::Normalize` (`ls3df/I3D/I3d_math.h:239-256`).
fn vec3_normalize(mut v: [f32; 3]) -> [f32; 3] {
    let sq = vec3_dot(v, v);
    if (sq - 1.0).abs() < MRG_ZERO {
        return v;
    }
    if sq < MRG_ZERO {
        if v[0] != 0.0 {
            v[0] = if v[0] < 0.0 { -1.0 } else { 1.0 };
        } else if v[2] != 0.0 {
            v[2] = if v[2] < 0.0 { -1.0 } else { 1.0 };
        } else {
            v[1] = if v[1] < 0.0 { -1.0 } else { 1.0 };
        }
        return v;
    }
    let inv = 1.0 / sq.sqrt();
    [v[0] * inv, v[1] * inv, v[2] * inv]
}

/// Row-vector affine multiply `v * m` (`S_vector::operator*(const S_matrix &)`).
fn vec3_mul_mat4(v: [f32; 3], m: [[f32; 4]; 4]) -> [f32; 3] {
    [
        v[0] * m[0][0] + v[1] * m[1][0] + v[2] * m[2][0] + m[3][0],
        v[0] * m[0][1] + v[1] * m[1][1] + v[2] * m[2][1] + m[3][1],
        v[0] * m[0][2] + v[1] * m[1][2] + v[2] * m[2][2] + m[3][2],
    ]
}

/// Affine 4x4 row-major product `a * b` (`S_matrix::Make`, `I3d_math.cpp:254`).
fn mat4_mul_affine(a: [[f32; 4]; 4], b: [[f32; 4]; 4]) -> [[f32; 4]; 4] {
    let mut out = [[0.0f32; 4]; 4];
    for r in 0..3 {
        for c in 0..3 {
            out[r][c] = a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c];
        }
        out[r][3] = 0.0;
    }
    for c in 0..3 {
        out[3][c] = a[3][0] * b[0][c] + a[3][1] * b[1][c] + a[3][2] * b[2][c] + b[3][c];
    }
    out[3][3] = 1.0;
    out
}

/// Exact `S_matrix::Inverse` (`ls3df/I3D/I3d_math.cpp:221-249`).
fn mat4_invert(mat: [[f32; 4]; 4]) -> ([[f32; 4]; 4], bool) {
    let c00 = mat[1][1] * mat[2][2] - mat[2][1] * mat[1][2];
    let c10 = mat[2][2] * mat[1][0] - mat[2][0] * mat[1][2];
    let c20 = mat[2][1] * mat[1][0] - mat[1][1] * mat[2][0];
    let det = mat[0][0] * c00 - c10 * mat[0][1] + c20 * mat[0][2];
    if det.abs() < MRG_ZERO || !det.is_finite() {
        return (IDENTITY_MAT4, false);
    }
    let inv_det = 1.0 / det;
    let mut m = [[0.0f32; 4]; 4];
    m[0][0] = inv_det * c00;
    m[0][1] = -(mat[2][2] * mat[0][1] - mat[2][1] * mat[0][2]) * inv_det;
    m[0][2] = (mat[1][2] * mat[0][1] - mat[0][2] * mat[1][1]) * inv_det;
    m[0][3] = 0.0;
    m[1][0] = -inv_det * c10;
    m[1][1] = (mat[0][0] * mat[2][2] - mat[0][2] * mat[2][0]) * inv_det;
    m[1][2] = -(mat[0][0] * mat[1][2] - mat[0][2] * mat[1][0]) * inv_det;
    m[1][3] = 0.0;
    m[2][0] = inv_det * c20;
    m[2][1] = -(mat[2][1] * mat[0][0] - mat[2][0] * mat[0][1]) * inv_det;
    m[2][2] = (mat[1][1] * mat[0][0] - mat[1][0] * mat[0][1]) * inv_det;
    m[2][3] = 0.0;
    m[3][0] = -(mat[3][0] * m[0][0] + mat[3][1] * m[1][0] + mat[3][2] * m[2][0]);
    m[3][1] = -(mat[3][0] * m[0][1] + mat[3][1] * m[1][1] + mat[3][2] * m[2][1]);
    m[3][2] = -(mat[3][0] * m[0][2] + mat[3][1] * m[1][2] + mat[3][2] * m[2][2]);
    m[3][3] = 1.0;
    (m, true)
}

/// Exact `S_quat::Slerp(q, t, true)` (`ls3df/I3D/I3d_math.cpp:1188-1223`),
/// `[x, y, z, s]` layout.
fn quat_slerp_short(first: [f32; 4], second: [f32; 4], fraction: f32) -> [f32; 4] {
    let mut cosom =
        first[0] * second[0] + first[1] * second[1] + first[2] * second[2] + first[3] * second[3];
    let mut to = second;
    if cosom < 0.0 {
        cosom = -cosom;
        to = [-second[0], -second[1], -second[2], -second[3]];
    }
    let (scale0, scale1) = if f64::from(1.0 - cosom) > 0.0001 {
        let omega = cosom.clamp(-1.0, 1.0).acos();
        let sinom = omega.sin();
        if sinom.abs() > MRG_ZERO {
            (
                ((1.0 - fraction) * omega).sin() / sinom,
                (fraction * omega).sin() / sinom,
            )
        } else {
            (1.0 - fraction, fraction)
        }
    } else {
        (1.0 - fraction, fraction)
    };
    [
        scale0 * first[0] + scale1 * to[0],
        scale0 * first[1] + scale1 * to[1],
        scale0 * first[2] + scale1 * to[2],
        scale0 * first[3] + scale1 * to[3],
    ]
}

/// Exact `g_collision::TestSphereSphere` (`game/collision/g_colls.h:328-351`).
fn test_sphere_sphere(
    p0: [f32; 3],
    d0: [f32; 3],
    r0: f32,
    p1: [f32; 3],
    d1: [f32; 3],
    r1: f32,
) -> f32 {
    let dp = vec3_sub(p1, p0);
    let dv = vec3_sub(d1, d0);
    let radius_sum = r0 + r1;
    let dp_sq = vec3_dot(dp, dp);
    if dp_sq <= radius_sum * radius_sum {
        return 0.0;
    }
    let a = vec3_dot(dv, dv);
    if a <= 0.0 {
        return -1.0;
    }
    let b = 2.0 * vec3_dot(dv, dp);
    let c = dp_sq - radius_sum * radius_sum;
    let disc = b * b - 4.0 * a * c;
    if disc < 0.0 {
        return disc;
    }
    let s = disc.sqrt();
    let inv = 1.0 / (2.0 * a);
    let t1 = (-b + s) * inv;
    let t2 = (-b - s) * inv;
    if t1 < t2 {
        t1
    } else {
        t2
    }
}

/// Safe C `atoi` subset: optional ASCII whitespace, optional sign, ASCII digits.
fn parse_c_atoi(s: &str) -> i32 {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    let mut neg = false;
    if i < bytes.len() {
        if bytes[i] == b'-' {
            neg = true;
            i += 1;
        } else if bytes[i] == b'+' {
            i += 1;
        }
    }
    let mut acc: i64 = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        acc = acc
            .saturating_mul(10)
            .saturating_add((bytes[i] - b'0') as i64);
        i += 1;
    }
    if neg {
        (-acc).clamp(i32::MIN as i64, i32::MAX as i64) as i32
    } else {
        acc.clamp(i32::MIN as i64, i32::MAX as i64) as i32
    }
}

/// Parses `sscanf(prop + k + 1, " %f %f %f", ...)` after the first `'['` and scales by `0.01`.
fn parse_bracket_offset_cm(prop: &str) -> [f32; 3] {
    let mut out = [0.0f32; 3];
    if prop.len() <= 2 {
        return out;
    }
    let bracket = match prop.find('[') {
        Some(idx) => idx,
        None => return out,
    };
    let rest = &prop[bracket + 1..];
    let mut parsed_any = false;
    for (slot, tok) in out.iter_mut().zip(rest.split_whitespace()) {
        let clean =
            tok.trim_end_matches(|c: char| !c.is_ascii_digit() && c != '.' && c != '-' && c != '+');
        if let Ok(val) = clean.parse::<f32>() {
            *slot = val;
            parsed_any = true;
        } else {
            break;
        }
    }
    if parsed_any {
        out = vec3_scale(out, 0.01);
    }
    out
}

/// Exact `CbEnumRoof` (`game/vehicles/C_car.cpp:4959-4989`): checks for a
/// `[DEFORM ROOF...]` bracket tag in a frame property string.
fn is_deform_roof_property(prop: &str) -> bool {
    let bytes = prop.as_bytes();
    if bytes.len() <= 11 {
        return false;
    }
    let mut i = 0;
    while i < bytes.len() && bytes[i] != b'[' {
        i += 1;
    }
    if i >= bytes.len() {
        return false;
    }
    i += 1;
    let start = i;
    while i < bytes.len() && bytes[i] != b']' {
        i += 1;
    }
    if i >= bytes.len() {
        return false;
    }
    let tag = &bytes[start..i];
    tag.len() >= 11 && &tag[..11] == b"DEFORM ROOF"
}

// ---------------------------------------------------------------------------
// Graduated C_Vehicle ports (6 newly graduated + SetSoundVolume above = 7)
// ---------------------------------------------------------------------------

/// One skid-mark pair owned by a wheel (`S_SLAIF`, `C_Vehicle.h:75-84`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VehicleSlaifState {
    pub model_1: u32,
    pub model_2: u32,
    pub laying: bool,
}

/// Per-wheel skid-mark slice read by `C_Vehicle::Deactivate`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VehicleDeactivateWheel {
    pub slaifs: Vec<VehicleSlaifState>,
}

/// Lamp projector handles unlinked by `C_Vehicle::Deactivate`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VehicleLampDeactivate {
    pub flags: u32,
    pub projector: Option<u32>,
    pub projector_light: Option<u32>,
}

/// Special light-projector entry (`S_LPROJECTOR`, `C_Vehicle.h:739-748`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VehicleLightProjector {
    pub projector: u32,
    pub light: Option<u32>,
}

/// State mutated by `C_Vehicle::Deactivate` (`C_Vehicle.cpp:1427-1472`).
#[derive(Clone, Debug, PartialEq)]
pub struct VehicleDeactivateState {
    pub wheels: Vec<VehicleDeactivateWheel>,
    pub angular_velocity: [f32; 3],
    pub velocity: [f32; 3],
    pub inv_model_rot_matrix: [[f32; 4]; 4],
    pub lamps: Vec<VehicleLampDeactivate>,
    pub light_projectors: Vec<VehicleLightProjector>,
}

impl Default for VehicleDeactivateState {
    fn default() -> Self {
        Self {
            wheels: Vec::new(),
            angular_velocity: [0.0; 3],
            velocity: [0.0; 3],
            inv_model_rot_matrix: IDENTITY_MAT4,
            lamps: Vec::new(),
            light_projectors: Vec::new(),
        }
    }
}

/// Scene/collision/audio backend callbacks for `C_Vehicle::Deactivate`.
pub trait VehicleDeactivateBackend {
    fn set_frame_on(&mut self, frame: u32, on: bool);
    fn link_frame_to(&mut self, frame: u32, parent: Option<u32>, flags: u32);
    fn slaif_end(&mut self, wheel_index: usize);
    fn set_dynamic_colls_on(&mut self, on: bool, unknown: bool);
    fn sound_off(&mut self);
}

/// RVA 0xc31e0, VA 0x4c31e0 (`C_Vehicle::Deactivate`,
/// mafia-re `game/vehicles/C_Vehicle.cpp:1427-1472`).
/// Switches off wheel skid marks (`VEHDEACT_SLAIFS_OFF`), ends and unlinks
/// skid-mark frames (`VEHDEACT_UNLINK`), transforms angular and linear velocity
/// into vehicle space via `inv_model_rot_matrix`, unlinks non-special lamp
/// projectors and all special light projectors, disables dynamic collisions,
/// and silences vehicle sounds.
pub fn vehicle_deactivate(
    state: &mut VehicleDeactivateState,
    flags: u32,
    backend: &mut impl VehicleDeactivateBackend,
) {
    if flags & VEHDEACT_SLAIFS_OFF != 0 {
        for wheel in &mut state.wheels {
            for slaif in wheel.slaifs.iter_mut().rev() {
                slaif.laying = false;
                backend.set_frame_on(slaif.model_1, false);
            }
        }
    }
    if flags & VEHDEACT_UNLINK != 0 {
        for (i, wheel) in state.wheels.iter().enumerate() {
            backend.slaif_end(i);
            for slaif in wheel.slaifs.iter().rev() {
                backend.link_frame_to(slaif.model_1, None, 0);
                backend.link_frame_to(slaif.model_2, None, 0);
            }
        }
    }
    state.angular_velocity = vec3_mul_mat4(state.angular_velocity, state.inv_model_rot_matrix);
    state.velocity = vec3_mul_mat4(state.velocity, state.inv_model_rot_matrix);
    for lamp in state.lamps.iter().rev() {
        if lamp.flags & LIGHTF_SPECIAL_PROJECTOR == 0 {
            if let Some(proj) = lamp.projector {
                backend.link_frame_to(proj, None, 0);
                if let Some(proj_light) = lamp.projector_light {
                    backend.link_frame_to(proj_light, None, 0);
                }
            }
        }
    }
    for lp in state.light_projectors.iter().rev() {
        backend.link_frame_to(lp.projector, None, 0);
        if let Some(light) = lp.light {
            backend.link_frame_to(light, None, 0);
        }
    }
    backend.set_dynamic_colls_on(false, false);
    backend.sound_off();
}

/// RVA 0xcb570, VA 0x4cb570 (`C_Vehicle::SetSteeringLinearity`,
/// mafia-re `game/vehicles/C_Vehicle.cpp:4130-4136`).
/// Accepts steering linearity in `[0.0, 1.0]`; returns `false` without
/// modifying `slot` for out-of-range or NaN values.
pub fn vehicle_set_steering_linearity(slot: &mut f32, linearity: f32) -> bool {
    if !(0.0..=1.0).contains(&linearity) {
        return false;
    }
    *slot = linearity;
    true
}

/// RVA 0xcb6a0, VA 0x4cb6a0 (`C_Vehicle::SetSpeedLimit`,
/// mafia-re `game/vehicles/C_Vehicle.cpp:4197-4203`).
/// Stores `limit`, adding `0.5` when `limit > 0.0`, and always returns `true`.
pub fn vehicle_set_speed_limit(slot: &mut f32, limit: f32) -> bool {
    *slot = if limit > 0.0 { limit + 0.5 } else { limit };
    true
}

/// RVA 0xcb780, VA 0x4cb780 (`C_Vehicle::EnableSounds`,
/// mafia-re `game/vehicles/C_Vehicle.cpp:4234-4239`).
/// When switching sounds off while currently enabled, invokes `on_sound_off`
/// before updating `sounds_enabled`. Returns `true` iff `on_sound_off` ran.
pub fn vehicle_enable_sounds(
    sounds_enabled: &mut bool,
    on: bool,
    on_sound_off: impl FnOnce(),
) -> bool {
    let silenced = !on && *sounds_enabled;
    if silenced {
        on_sound_off();
    }
    *sounds_enabled = on;
    silenced
}

/// Rigid-body state updated by `C_Vehicle::ExternalImpuls`.
#[derive(Clone, Debug, PartialEq)]
pub struct VehicleImpulseState {
    pub world_pos: [f32; 3],
    pub velocity: [f32; 3],
    pub velocity_dir: [f32; 3],
    pub angular_velocity: [f32; 3],
    pub mass: f32,
    pub inv_inertia: [f32; 3],
    pub model_matrix: [[f32; 4]; 4],
    pub inv_model_matrix: [[f32; 4]; 4],
    pub wake_request: bool,
}

impl Default for VehicleImpulseState {
    fn default() -> Self {
        Self {
            world_pos: [0.0; 3],
            velocity: [0.0; 3],
            velocity_dir: [0.0; 3],
            angular_velocity: [0.0; 3],
            mass: 1.0,
            inv_inertia: [1.0, 1.0, 1.0],
            model_matrix: IDENTITY_MAT4,
            inv_model_matrix: IDENTITY_MAT4,
            wake_request: false,
        }
    }
}

/// RVA 0xcb7e0, VA 0x4cb7e0 (`C_Vehicle::ExternalImpuls`,
/// mafia-re `game/vehicles/C_Vehicle.cpp:4253-4288`).
/// Applies a world-space impulse `impuls` at `pos`: bit 0 of `flags` skips the
/// linear velocity update, bit 1 skips the angular velocity update (scaled by
/// `inv_inertia` and `axis_scale` in model space). Always sets `wake_request`
/// and invokes `wake_up` when present.
pub fn vehicle_external_impuls(
    state: &mut VehicleImpulseState,
    impuls: [f32; 3],
    pos: [f32; 3],
    flags: u32,
    axis_scale: [f32; 3],
    wake_up: Option<&mut dyn FnMut()>,
) {
    let r = vec3_sub(pos, state.world_pos);
    if flags & 1 == 0 {
        let inv_mass = if state.mass != 0.0 && state.mass.is_finite() {
            1.0 / state.mass
        } else {
            0.0
        };
        state.velocity = vec3_add(state.velocity, vec3_scale(impuls, inv_mass));
        state.velocity_dir = vec3_normalize(state.velocity);
    }
    if flags & 2 == 0 {
        let mut m = state.inv_model_matrix;
        m[0][0] *= state.inv_inertia[0];
        m[1][0] *= state.inv_inertia[0];
        m[2][0] *= state.inv_inertia[0];
        m[0][1] *= state.inv_inertia[1];
        m[1][1] *= state.inv_inertia[1];
        m[2][1] *= state.inv_inertia[1];
        m[0][2] *= state.inv_inertia[2];
        m[1][2] *= state.inv_inertia[2];
        m[2][2] *= state.inv_inertia[2];
        m = mat4_mul_affine(m, state.model_matrix);
        let c = vec3_cross(r, impuls);
        let mut a = state.inv_model_matrix;
        a[3][0] = 0.0;
        a[3][1] = 0.0;
        a[3][2] = 0.0;
        let mut b = state.model_matrix;
        b[3][0] = 0.0;
        b[3][1] = 0.0;
        b[3][2] = 0.0;
        let mut t = vec3_mul_mat4(vec3_mul_mat4(c, m), a);
        t = vec3_mul_elem(t, axis_scale);
        t = vec3_mul_mat4(t, b);
        state.angular_velocity = vec3_sub(state.angular_velocity, t);
    }
    state.wake_request = true;
    if let Some(cb) = wake_up {
        cb();
    }
}

/// One lamp entry sized by `C_Vehicle::SetProjectorSize`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VehicleProjectorLamp {
    pub light_type: u16,
    pub projector: Option<u32>,
    pub scale: [f32; 3],
}

/// RVA 0xcd640, VA 0x4cd640 (`C_Vehicle::SetProjectorSize`,
/// mafia-re `game/vehicles/C_Vehicle.cpp:4747-4805`).
/// Scales every matching lamp projector in reverse order for each set bit in
/// `projector` (`VLIGHT_PROJECTOR_*`), invoking `on_set_scale(projector_id, size)`.
pub fn vehicle_set_projector_size(
    lamps: &mut [VehicleProjectorLamp],
    projector: u32,
    size: [f32; 3],
    mut on_set_scale: impl FnMut(u32, [f32; 3]),
) {
    let groups: [(u32, &[u16]); 6] = [
        (
            VLIGHT_PROJECTOR_INDICATOR,
            &[LIGHTTYPE_INDICATOR_L, LIGHTTYPE_INDICATOR_R],
        ),
        (
            VLIGHT_PROJECTOR_LIGHT,
            &[LIGHTTYPE_LIGHT_L, LIGHTTYPE_LIGHT_R],
        ),
        (
            VLIGHT_PROJECTOR_BACK_INDICATOR,
            &[LIGHTTYPE_BACK_INDICATOR_L, LIGHTTYPE_BACK_INDICATOR_R],
        ),
        (VLIGHT_PROJECTOR_MAIN, &[LIGHTTYPE_REAR]),
        (VLIGHT_PROJECTOR_BRAKE, &[LIGHTTYPE_BRAKE]),
        (VLIGHT_PROJECTOR_REVERSE, &[LIGHTTYPE_REVERSE]),
    ];
    for &(mask, types) in &groups {
        if projector & mask != 0 {
            for lamp in lamps.iter_mut().rev() {
                if types.contains(&lamp.light_type) {
                    if let Some(proj_id) = lamp.projector {
                        lamp.scale = size;
                        on_set_scale(proj_id, size);
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Graduated C_car ports (28 methods)
// ---------------------------------------------------------------------------

/// Seat placement record read by `C_car::GetPlacementFromTCK1`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarSeatPlacement {
    pub occupied: bool,
    pub owner: Option<u32>,
    pub place_a: [f32; 3],
    pub place_b: [f32; 3],
}

/// RVA 0x1c680, VA 0x41c680 (`C_car::GetPlacementFromTCK1`,
/// mafia-re `game/vehicles/C_car.cpp:327-338`).
/// Computes the world position (`place_a * model_matrix`) and direction
/// (`place_b * rot(model_matrix)`) for `seat`. Returns `None` if `seat` is
/// out of range, not occupied/valid, or already owned when `only_free` is set.
pub fn car_get_placement_from_tck1(
    seats: &[CarSeatPlacement],
    model_matrix: [[f32; 4]; 4],
    seat: i32,
    only_free: bool,
) -> Option<([f32; 3], [f32; 3])> {
    let idx = usize::try_from(seat).ok()?;
    let slot = seats.get(idx)?;
    if !slot.occupied {
        return None;
    }
    if only_free && slot.owner.is_some() {
        return None;
    }
    let pos = vec3_mul_mat4(slot.place_a, model_matrix);
    let mut rot_only = model_matrix;
    rot_only[3][0] = 0.0;
    rot_only[3][1] = 0.0;
    rot_only[3][2] = 0.0;
    let dir = vec3_mul_mat4(slot.place_b, rot_only);
    Some((pos, dir))
}

/// Force-feedback condition parameters (`S_condition`, `ijoy/ijoy.h:170-177`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FfCondition {
    pub offset: f32,
    pub pos_coeff: f32,
    pub neg_coeff: f32,
    pub pos_sat: f32,
    pub neg_sat: f32,
    pub dead_band: f32,
}

/// The five car force-feedback effect IDs managed by `InitFFEffects` /
/// `DoneFFEffects` and stopped by `SetOwner`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CarFfEffectIds {
    pub tires: i32,
    pub steering: i32,
    pub impact: i32,
    pub road: i32,
    pub engine: i32,
}

/// Per-seat state mutated by `C_car::SetOwner`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarOwnerSeat {
    pub occupied: bool,
    pub owner: Option<u32>,
    pub mass: f32,
    pub using_action: i32,
    pub using_object_id: u32,
    pub using_object_2_id: u32,
}

/// Car state mutated by `C_car::SetOwner` (`C_car.cpp:614-710`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CarSetOwnerState {
    pub seats: Vec<CarOwnerSeat>,
    pub has_driver: bool,
    pub driven_by_player: bool,
    pub driver_killed: bool,
    pub horn: bool,
    pub enter_protected: bool,
    pub enter_protect: u32,
    pub wake_request: bool,
    pub act_state: i32,
    pub ff_impact_force: f32,
    pub ff_tire_gain: f32,
    pub ff_steering_strength: f32,
    pub ff_steer_offset: f32,
    pub engine_snd_1_a_priority: [Option<i32>; 5],
    pub engine_snd_2_a_priority: [Option<i32>; 5],
    pub engine_snd_reverse_a_priority: [Option<i32>; 5],
    pub idle_snd_a_priority: Option<i32>,
    pub ff_effects: CarFfEffectIds,
}

/// Game/audio/FF backend callbacks for `C_car::SetOwner`.
pub trait CarSetOwnerBackend {
    fn player_actor(&self) -> Option<u32>;
    fn set_seat_mass(&mut self, seat: usize, mass: f32);
    fn del_using_object(&mut self, obj_id: u32);
    fn add_using_object(&mut self, obj_id: u32);
    fn stop_ff_effect(&mut self, effect_id: i32);
    fn set_act_state(&mut self, state: i32);
}

fn set_car_engine_sound_priorities(state: &mut CarSetOwnerState, priority: i32) {
    for p in state.engine_snd_1_a_priority.iter_mut().flatten() {
        *p = priority;
    }
    for p in state.engine_snd_2_a_priority.iter_mut().flatten() {
        *p = priority;
    }
    for p in state.engine_snd_reverse_a_priority.iter_mut().flatten() {
        *p = priority;
    }
    if let Some(p) = &mut state.idle_snd_a_priority {
        *p = priority;
    }
}

/// RVA 0x1d810, VA 0x41d810 (`C_car::SetOwner`,
/// mafia-re `game/vehicles/C_car.cpp:614-710`).
/// Seats `actor` (`None` clears) in `seat` with `mass`, updating driver state,
/// player sound priorities, force-feedback stops, seat using-object actions,
/// actor activation, and `wake_request`.
pub fn car_set_owner(
    state: &mut CarSetOwnerState,
    actor: Option<u32>,
    seat: i32,
    mass: f32,
    backend: &mut impl CarSetOwnerBackend,
) -> bool {
    let idx = match usize::try_from(seat) {
        Ok(i) if i < state.seats.len() && state.seats[i].occupied => i,
        _ => return false,
    };
    if let Some(act_id) = actor {
        if state.seats[idx].owner.is_some() {
            return false;
        }
        state.seats[idx].mass = mass;
        backend.set_seat_mass(idx, mass);
        if idx == 0 {
            state.has_driver = true;
            if backend.player_actor() == Some(act_id) {
                state.ff_impact_force = 0.0;
                state.ff_tire_gain = 0.0;
                state.ff_steering_strength = 0.0;
                state.ff_steer_offset = 0.0;
                state.driven_by_player = true;
                set_car_engine_sound_priorities(state, CAR_SOUND_PRIORITY_PLAYER);
            } else {
                set_car_engine_sound_priorities(state, 0);
                state.driven_by_player = false;
            }
        }
        state.seats[idx].using_action = USING_ACTION_HIJACK_CAR;
        if idx < 2 && state.seats.len() > 1 && state.seats[1].occupied {
            backend.del_using_object(state.seats[1].using_object_2_id);
        }
    } else {
        state.seats[idx].mass = 0.0;
        backend.set_seat_mass(idx, 0.0);
        if idx == 0 {
            if state.seats[0].owner.is_some() && state.driven_by_player {
                backend.stop_ff_effect(state.ff_effects.tires);
                backend.stop_ff_effect(state.ff_effects.steering);
                backend.stop_ff_effect(state.ff_effects.road);
                backend.stop_ff_effect(state.ff_effects.impact);
                backend.stop_ff_effect(state.ff_effects.engine);
            }
            state.driven_by_player = false;
            state.has_driver = false;
            state.driver_killed = false;
            state.horn = false;
            state.seats[0].using_action = USING_ACTION_GET_IN_FRONT;
            set_car_engine_sound_priorities(state, 0);
        } else if idx > 1 {
            state.seats[idx].using_action = USING_ACTION_GET_IN_BACK;
        } else {
            state.seats[idx].using_action = USING_ACTION_GET_IN_FRONT;
        }
        if idx < 2
            && state.seats.len() > 1
            && state.seats[1].occupied
            && state.seats[0].mass <= 0.0
            && state.seats[1].mass <= 0.0
            && !state.enter_protected
            && (state.enter_protect & 2) != 0
        {
            backend.add_using_object(state.seats[1].using_object_2_id);
        }
    }
    state.seats[idx].owner = actor;
    state.act_state = ACTSTATE_ACTIVE;
    backend.set_act_state(ACTSTATE_ACTIVE);
    state.wake_request = true;
    true
}

/// Position/direction state mutated by `C_car::_RepairPosition`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarRepairPositionState {
    pub pos: [f32; 3],
    pub world_pos: [f32; 3],
    pub dir: [f32; 3],
}

/// Collision/frame/vehicle backend for `C_car::_RepairPosition`.
pub trait CarRepairPositionBackend {
    fn test_line_v(
        &mut self,
        from: [f32; 3],
        ray: [f32; 3],
        flags: u32,
        extra: u32,
    ) -> Option<([f32; 3], [f32; 3])>;
    fn model_frame_set_dir1(&mut self, dir: [f32; 3], up: [f32; 3]);
    fn model_frame_set_pos(&mut self, pos: [f32; 3]);
    fn model_frame_update(&mut self);
    fn vehicle_deactivate(&mut self, flags: u32);
    fn reset(&mut self, new_speed: f32, repair: bool);
    fn set_engine_on(&mut self, on: bool, immediate: bool);
}

/// RVA 0x1e690, VA 0x41e690 (`C_car::_RepairPosition`,
/// mafia-re `game/vehicles/C_car.cpp:886-905`).
/// Traces down 200 m from 1 m above `world_pos` (falling back to 2000 m down
/// from `y = 1000.0`), projects `dir` perpendicular to the ground normal,
/// places the model frame 0.3 m above the hit point, deactivates the vehicle,
/// resets with `repair`, and immediately starts the engine.
pub fn car_repair_position(
    state: &mut CarRepairPositionState,
    repair: bool,
    backend: &mut impl CarRepairPositionBackend,
) {
    let mut normal = [0.0f32, 1.0, 0.0];
    let mut hit = state.pos;
    let mut from = state.world_pos;
    from[1] += 1.0;
    if let Some((h, n)) = backend.test_line_v(from, [0.0, -200.0, 0.0], COLF_ALL, 0) {
        hit = h;
        normal = n;
    } else {
        from[1] = 1000.0;
        if let Some((h, n)) = backend.test_line_v(from, [0.0, -2000.0, 0.0], COLF_ALL, 0) {
            hit = h;
            normal = n;
        }
    }
    state.dir = vec3_normalize(vec3_cross(vec3_cross(normal, state.dir), normal));
    backend.model_frame_set_dir1(state.dir, normal);
    backend.model_frame_set_pos([hit[0], hit[1] + 0.3, hit[2]]);
    backend.model_frame_update();
    backend.vehicle_deactivate(0);
    backend.reset(0.0, repair);
    backend.set_engine_on(true, true);
}

/// Car energy tuning block copied by `C_car::SetActualLevel`
/// (`S_CARINIT_CAR::S_tuning`, `C_car.h:344-350`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarTuningBlock {
    pub car_energy_params: [f32; 3],
    pub car_absorb_pct: f32,
    pub car_energy: f32,
    pub car_energy_taken: bool,
}

/// One tuning level entry (`S_CARINIT_CAR`, `C_car.h:340-351`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarTuningLevel {
    pub moment_at_idle: f32,
    pub tuning: CarTuningBlock,
}

/// State mutated by `C_car::SetActualLevel` (`C_car.cpp:928-946`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CarLevelState {
    pub levels: Vec<CarTuningLevel>,
    pub actual_level: i32,
    pub moment_peak: f32,
    pub gear_ratio_first: f32,
    pub mass: f32,
    pub drive_wheel_radius: f32,
    pub tuning: CarTuningBlock,
    pub first_gear_accel: f32,
}

/// Sector-sound and init callbacks for `C_car::SetActualLevel`.
pub trait CarSetActualLevelBackend {
    fn delete_sounds_from_sectors(&mut self);
    fn init_car(&mut self, level: usize, moment_at_idle: f32, flags: u32) -> bool;
    fn add_sounds_to_sectors(&mut self);
}

/// RVA 0x1ea00, VA 0x41ea00 (`C_car::SetActualLevel`,
/// mafia-re `game/vehicles/C_car.cpp:928-946`).
/// Selects tuning `level`, temporarily detaching sector sounds around
/// `InitCar(..., INITCARF_SOUNDS)`, preserving current `car_energy`, and
/// recomputing `first_gear_accel`.
pub fn car_set_actual_level(
    state: &mut CarLevelState,
    level: i32,
    backend: &mut impl CarSetActualLevelBackend,
) -> bool {
    let idx = match usize::try_from(level) {
        Ok(i) if i < state.levels.len() => i,
        _ => return false,
    };
    backend.delete_sounds_from_sectors();
    let moment_at_idle = state.moment_peak - 1.0;
    state.levels[idx].moment_at_idle = moment_at_idle;
    if !backend.init_car(idx, moment_at_idle, INITCARF_SOUNDS) {
        backend.add_sounds_to_sectors();
        return false;
    }
    backend.add_sounds_to_sectors();
    let keep = state.tuning.car_energy;
    state.tuning = state.levels[idx].tuning;
    state.tuning.car_energy = keep;
    let denom = state.mass * state.drive_wheel_radius;
    state.first_gear_accel = if denom != 0.0 && denom.is_finite() {
        state.gear_ratio_first * state.moment_peak / denom
    } else {
        0.0
    };
    state.actual_level = level;
    true
}

/// Force-feedback manager callbacks for `C_car::InitFFEffects` and `DoneFFEffects`.
pub trait CarFfManagerBackend {
    fn create_effect(
        &mut self,
        effect_type: i32,
        direction: f32,
        duration: u32,
        gain: f32,
        priority: u32,
        human: bool,
    ) -> i32;
    fn set_condition(&mut self, id: i32, c0: FfCondition, c1: FfCondition);
    fn set_periodic_force(
        &mut self,
        id: i32,
        magnitude: f32,
        offset: f32,
        invert: u32,
        period: u32,
    );
    fn set_gain(&mut self, id: i32, gain: f32);
    fn delete_effect(&mut self, id: i32);
}

/// RVA 0x1eb00, VA 0x41eb00 (`C_car::InitFFEffects`,
/// mafia-re `game/vehicles/C_car.cpp:951-973`).
/// Creates the five car force-feedback effects (`ff_tires`, `ff_steering`,
/// `ff_impact`, `ff_road`, `ff_engine`) with exact native types, directions,
/// durations, priorities, conditions, periodic parameters, and initial gains.
pub fn car_init_ff_effects(effects: &mut CarFfEffectIds, backend: &mut impl CarFfManagerBackend) {
    let zero_cond = FfCondition::default();
    effects.tires = backend.create_effect(FF_FRICTION, 0.0, 0, 1.0, 10, false);
    backend.set_condition(effects.tires, zero_cond, zero_cond);

    effects.steering = backend.create_effect(FF_SPRING, 0.0, 0, 1.0, 300, false);
    backend.set_condition(effects.steering, zero_cond, zero_cond);

    let half_pi = PI_F32 / 2.0;
    effects.impact = backend.create_effect(FF_SQUARE, half_pi, 300_000, 1.0, 201, false);
    backend.set_periodic_force(effects.impact, 1.0, 0.0, 0, 90_000);
    backend.set_gain(effects.impact, 0.0);

    effects.road = backend.create_effect(FF_SINE, half_pi, 0, 1.0, 200, false);
    backend.set_periodic_force(effects.road, 1.0, 0.0, 0, 100_000);
    backend.set_gain(effects.road, 0.0);

    effects.engine = backend.create_effect(FF_SINE, half_pi, 0, 1.0, 0, false);
    backend.set_periodic_force(effects.engine, 1.0, 0.0, 0, 140_000);
    backend.set_gain(effects.engine, 0.0);
}

/// RVA 0x1eca0, VA 0x41eca0 (`C_car::DoneFFEffects`,
/// mafia-re `game/vehicles/C_car.cpp:976-983`).
/// Deletes the five car force-feedback effects in exact native order.
pub fn car_done_ff_effects(effects: &CarFfEffectIds, backend: &mut impl CarFfManagerBackend) {
    backend.delete_effect(effects.tires);
    backend.delete_effect(effects.steering);
    backend.delete_effect(effects.impact);
    backend.delete_effect(effects.road);
    backend.delete_effect(effects.engine);
}

/// Per-wheel snapshot used by `C_car::CarExplosion`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarExplosionWheel {
    pub flags: u32,
    pub world_pos: [f32; 3],
}

/// Per-deform-zone snapshot used by `C_car::CarExplosion`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarExplosionDeformZone {
    pub zone_type: u16,
    pub flags: u16,
    pub world_pos: [f32; 3],
    pub energy: f32,
}

/// State mutated by `C_car::CarExplosion` (`C_car.cpp:1874-2022`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CarExplosionState {
    pub car_actor_id: u32,
    pub world_pos: [f32; 3],
    pub lights: u32,
    pub net_direct: bool,
    pub mass: f32,
    pub model_name: String,
    pub velocity: [f32; 3],
    pub angular_velocity: [f32; 3],
    pub car_energy: f32,
    pub motor_energy: f32,
    pub gearbox_energy: f32,
    pub sounds_on: bool,
    pub sounds_enabled: bool,
    pub traffic_car: bool,
    pub replaced_by_wreck: bool,
    pub dead: bool,
    pub explosion_pending: bool,
    pub wheels: Vec<CarExplosionWheel>,
    pub deform_zones: Vec<CarExplosionDeformZone>,
    /// `(actor_id, actor_type)` per seat.
    pub seat_owners: Vec<Option<(u32, i32)>>,
}

/// Mission/world/camera/physics callbacks for `C_car::CarExplosion`.
pub trait CarExplosionBackend {
    fn new_explosion(
        &mut self,
        actor_id: u32,
        pos: [f32; 3],
        range: f32,
        power: f32,
        push_bodies: bool,
        sound_id: i32,
    );
    fn is_score_on(&self) -> bool;
    fn get_score(&self) -> i32;
    fn set_score(&mut self, score: i32);
    fn external_impuls(
        &mut self,
        impuls: [f32; 3],
        pos: [f32; 3],
        flags: u32,
        axis_scale: [f32; 3],
    );
    fn generate_debris(
        &mut self,
        pos: [f32; 3],
        count: i32,
        min_scale: f32,
        max_scale: f32,
        speed: f32,
    );
    /// Attempts to create and initialize the replacement wreck car, returning
    /// its actor id on success or `None` if allocation/model load/init failed.
    fn spawn_wreck(
        &mut self,
        model_name: &str,
        init_flags: u32,
        velocity: [f32; 3],
        angular_velocity: [f32; 3],
    ) -> Option<u32>;
    fn shadow_car_on(&mut self, on: bool);
    fn drop_out_wheel(&mut self, wheel_index: usize, dir: [f32; 3]);
    fn deform_glass(&mut self, zone_index: usize, impulse: [f32; 3]);
    fn drop_out_deform_zone(&mut self, zone_index: usize, dir: [f32; 3]);
    fn sound_off(&mut self);
    fn deactivate_car(&mut self, flags: u32);
    fn camera_car(&self) -> Option<u32>;
    fn camera_set_car(&mut self, car_id: u32);
    fn hide_and_update_model_frame(&mut self);
    fn add_do_rici_actor(&mut self, wreck_id: u32);
    fn throw_human_in_air(&mut self, human_id: u32, source_car_id: u32);
    fn set_engine_on(&mut self, on: bool, immediate: bool);
}

const EXPLOSION_CLEAR_LIGHTS_MASK: u32 = VLIGHT_INDICATOR_AUTO
    | VLIGHT_BRAKE_AUTO
    | VLIGHT_REVERSE_AUTO
    | VLIGHT_LIGHT
    | VLIGHT_LIGHT_L
    | VLIGHT_LIGHT_R
    | VLIGHT_INDICATOR_L
    | VLIGHT_INDICATOR_R
    | VLIGHT_MAIN
    | VLIGHT_BRAKE
    | VLIGHT_REVERSE;

/// RVA 0x21d60, VA 0x421d60 (`C_car::CarExplosion`,
/// mafia-re `game/vehicles/C_car.cpp:1874-2022`).
/// Clears lights, spawns the explosion/debris/score, applies upward impulse
/// unless `net_direct`, spawns and hands off to the wreck (throwing wheels and
/// deform zones outward unless `net_direct`), ejects seated players/entities
/// into the air, and marks the car dead with the engine off.
pub fn car_explosion(
    state: &mut CarExplosionState,
    _unused: u32,
    backend: &mut impl CarExplosionBackend,
) -> bool {
    let pos = state.world_pos;
    state.lights &= !EXPLOSION_CLEAR_LIGHTS_MASK;
    backend.new_explosion(
        state.car_actor_id,
        pos,
        CAR_EXPLOSION_RANGE,
        CAR_EXPLOSION_POWER,
        !state.net_direct,
        CAR_EXPLOSION_SOUND,
    );
    if backend.is_score_on() {
        let next_score = backend.get_score().wrapping_add(100);
        backend.set_score(next_score);
    }
    if !state.net_direct {
        backend.external_impuls([0.0, state.mass, 0.0], pos, 0, [1.0, 1.0, 1.0]);
    }
    backend.generate_debris(pos, 30, 0.1, 0.5, 10.0);

    let throw_source = if let Some(wreck_id) = backend.spawn_wreck(
        &state.model_name,
        VEHINITF_NO_SLAIFS | VEHINITF_NO_RUNNING_GEAR,
        state.velocity,
        state.angular_velocity,
    ) {
        backend.shadow_car_on(false);
        state.car_energy = 0.0;
        state.motor_energy = 0.0;
        state.gearbox_energy = 0.0;
        if !state.net_direct {
            for (i, wheel) in state.wheels.iter().enumerate().rev() {
                if wheel.flags & WHEELF_DROPPED_OUT == 0 {
                    let mut dir = vec3_normalize(vec3_sub(wheel.world_pos, state.world_pos));
                    dir = vec3_scale(dir, 90.0);
                    dir[1] = dir[1].abs();
                    backend.drop_out_wheel(i, dir);
                }
            }
            for (i, zone) in state.deform_zones.iter_mut().enumerate().rev() {
                if zone.flags & DEFZONEF_HIDDEN == 0 {
                    let mut dir = vec3_normalize(vec3_sub(zone.world_pos, state.world_pos));
                    dir = vec3_scale(dir, 90.0);
                    dir[1] = dir[1].abs();
                    if zone.zone_type == DEFZONE_GLASS {
                        backend.deform_glass(i, vec3_scale(dir, 0.1));
                    } else {
                        backend.drop_out_deform_zone(i, dir);
                    }
                    zone.energy = 0.0;
                }
            }
        }
        state.lights &= !EXPLOSION_CLEAR_LIGHTS_MASK;
        state.sounds_on = false;
        vehicle_enable_sounds(&mut state.sounds_enabled, false, || backend.sound_off());
        backend.deactivate_car(0);
        backend.shadow_car_on(false);
        if backend.camera_car() == Some(state.car_actor_id) {
            backend.camera_set_car(wreck_id);
        }
        backend.hide_and_update_model_frame();
        if !state.traffic_car {
            state.replaced_by_wreck = true;
        }
        backend.add_do_rici_actor(wreck_id);
        wreck_id
    } else {
        state.car_actor_id
    };

    for owner in state.seat_owners.iter().rev() {
        if let Some((human_id, actor_type)) = *owner {
            if actor_type == ACTOR_PLAYER || actor_type == ACTOR_ENTITY {
                backend.throw_human_in_air(human_id, throw_source);
            }
        }
    }
    state.motor_energy = 0.0;
    state.dead = true;
    backend.set_engine_on(false, true);
    state.explosion_pending = false;
    true
}

/// Seat using-object descriptor used by `DeactivateCar` and `ChangeState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CarDeactivateSeat {
    pub occupied: bool,
    pub using_object_id: u32,
    pub using_object_2_id: u32,
}

/// State mutated by `C_car::DeactivateCar` (`C_car.cpp:2027-2048`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CarDeactivateState {
    pub sounds_enabled: bool,
    pub seat_objects: u32,
    pub seats: Vec<CarDeactivateSeat>,
    pub locks: i32,
    pub traffic_car: bool,
    pub lights: u32,
}

/// Callbacks for `C_car::DeactivateCar`.
pub trait CarDeactivateBackend {
    fn sound_off(&mut self);
    fn del_using_object(&mut self, obj_id: u32);
    fn shadow_car_on(&mut self, on: bool);
    fn vehicle_deactivate(&mut self, flags: u32);
    fn is_night_mission(&self) -> bool;
    fn wake_up(&mut self);
}

/// RVA 0x22ad0, VA 0x422ad0 (`C_car::DeactivateCar`,
/// mafia-re `game/vehicles/C_car.cpp:2027-2048`).
/// Silences sounds, removes all occupied seats' using objects, disables the car
/// shadow, delegates to `C_Vehicle::Deactivate(flags)`, clears `locks`, and
/// turns off projectors on daytime traffic cars.
pub fn car_deactivate_car(
    state: &mut CarDeactivateState,
    flags: u32,
    backend: &mut impl CarDeactivateBackend,
) {
    vehicle_enable_sounds(&mut state.sounds_enabled, false, || backend.sound_off());
    state.seat_objects = 0;
    for (i, seat) in state.seats.iter().enumerate().rev() {
        if seat.occupied {
            backend.del_using_object(seat.using_object_id);
            if i == 1 {
                backend.del_using_object(seat.using_object_2_id);
            }
        }
    }
    backend.shadow_car_on(false);
    backend.vehicle_deactivate(flags);
    state.locks = 0;
    if state.traffic_car && !backend.is_night_mission() {
        let (next_lights, wake) = vehicle_set_projectors(state.lights, 0);
        state.lights = next_lights;
        if wake {
            backend.wake_up();
        }
    }
}

/// Per-seat state used by `C_car::Reset` and `C_car::ResetCar`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarResetSeat {
    pub occupied: bool,
    pub mass: f32,
    pub using_action: i32,
    pub using_object_id: u32,
    pub using_object_2_id: u32,
}

/// State mutated by `C_car::Reset` and `C_car::ResetCar`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CarResetState {
    pub reset_at_rest: bool,
    pub enter_protect: u32,
    pub enter_protected: bool,
    pub speed: f32,
    pub seat_objects: u32,
    pub seats: Vec<CarResetSeat>,
    pub num_doors: usize,
    pub sounds_enabled: bool,
    pub sounds_on: bool,
    pub car_energy: f32,
    pub car_energy_max: f32,
    pub dead: bool,
    pub explosion_pending: bool,
    pub explosion_time: i32,
    pub driver_killed: bool,
    pub destroy_motor_braking: bool,
    pub tank_hits_left: i32,
    pub tank_hit_count: i32,
    pub break_motor: bool,
    pub traffic_car: bool,
    pub model_sector: Option<u32>,
    pub mafia_car: bool,
    pub act_state: i32,
    pub quiet_timer: u32,
    pub death_fade_time: i32,
    pub in_water: bool,
    pub door_lock_time: i32,
    pub door_locked: bool,
    pub lock_count: i32,
    pub collision_actor: Option<u32>,
    pub dir: [f32; 3],
    pub model_dir: [f32; 3],
    pub in_tunnel: bool,
    pub replaced_by_wreck: bool,
    pub collided: bool,
    pub hidden_by_camera: bool,
}

/// Callbacks for `C_car::Reset`.
pub trait CarResetBackend {
    fn vehicle_reset(&mut self, new_speed: f32, repair: bool) -> f32;
    fn add_using_object(&mut self, obj_id: u32);
    fn del_using_object(&mut self, obj_id: u32);
    fn sound_off(&mut self);
    fn open_door(&mut self, door: usize, open: f32, at_once: bool);
    fn shadow_car_on(&mut self, on: bool);
    fn is_night_mission(&self) -> bool;
    fn primary_sector(&self) -> Option<u32>;
    fn set_act_state(&mut self, state: i32);
    fn lock_vehicle(&mut self, lock: bool);
}

/// RVA 0x22be0, VA 0x422be0 (`C_car::Reset`,
/// mafia-re `game/vehicles/C_car.cpp:2054-2130`).
/// Resets the vehicle, restores seat using objects when slow (`speed < 0.3`),
/// closes all doors immediately, optionally repairs energy/tank/motor state,
/// restores shadow and daytime traffic sector, clears transient flags, and
/// re-enables sounds.
pub fn car_reset(
    state: &mut CarResetState,
    new_speed: f32,
    repair: bool,
    backend: &mut impl CarResetBackend,
) {
    state.reset_at_rest = new_speed == 0.0;
    state.speed = backend.vehicle_reset(new_speed, repair);
    state.enter_protect = u32::MAX;
    state.enter_protected = false;
    if state.speed < 0.3 {
        let seat0_occupied_mass = state.seats.first().is_some_and(|s| s.mass > 0.0);
        let seat1_occupied_mass = state.seats.get(1).is_some_and(|s| s.mass > 0.0);
        for i in (0..state.seats.len()).rev() {
            if state.seats[i].occupied {
                let mask = if i < 32 { 1u32 << i } else { 0 };
                if (state.seat_objects & mask) == 0 && (state.enter_protect & mask) != 0 {
                    if state.seats[i].mass > 0.0 {
                        state.seats[i].using_action = USING_ACTION_HIJACK_CAR;
                    } else if i < 2 {
                        state.seats[i].using_action = USING_ACTION_GET_IN_FRONT;
                    } else {
                        state.seats[i].using_action = USING_ACTION_GET_IN_BACK;
                    }
                    if i == 1 {
                        if !seat0_occupied_mass && !seat1_occupied_mass {
                            backend.add_using_object(state.seats[1].using_object_2_id);
                        } else {
                            backend.del_using_object(state.seats[1].using_object_2_id);
                        }
                    }
                    backend.add_using_object(state.seats[i].using_object_id);
                    state.seat_objects |= mask;
                }
            }
        }
    }
    vehicle_enable_sounds(&mut state.sounds_enabled, false, || backend.sound_off());
    for door in (0..state.num_doors).rev() {
        backend.open_door(door, 0.0, true);
    }
    if repair {
        state.car_energy = state.car_energy_max;
        state.dead = false;
        state.explosion_pending = false;
        state.explosion_time = 0;
        state.driver_killed = false;
        state.destroy_motor_braking = false;
        state.tank_hits_left = state.tank_hit_count;
        state.break_motor = false;
    }
    if !state.dead {
        backend.shadow_car_on(true);
    }
    if state.traffic_car && !backend.is_night_mission() {
        state.model_sector = backend.primary_sector();
    }
    state.mafia_car = false;
    state.act_state = ACTSTATE_ACTIVE;
    backend.set_act_state(ACTSTATE_ACTIVE);
    state.quiet_timer = 0;
    state.death_fade_time = 0;
    state.in_water = false;
    state.door_lock_time = 0;
    state.door_locked = false;
    state.lock_count = 1;
    backend.lock_vehicle(false);
    state.collision_actor = None;
    state.dir = state.model_dir;
    state.in_tunnel = false;
    state.replaced_by_wreck = false;
    state.collided = false;
    state.hidden_by_camera = false;
    state.sounds_on = true;
    vehicle_enable_sounds(&mut state.sounds_enabled, true, || backend.sound_off());
}

/// Callbacks for `C_car::ResetCar`.
pub trait CarResetCarBackend {
    fn vehicle_reset1(&mut self) -> f32;
    fn add_using_object(&mut self, obj_id: u32);
    fn del_using_object(&mut self, obj_id: u32);
    fn sound_off(&mut self);
    fn shadow_car_on(&mut self, on: bool);
    fn is_night_mission(&self) -> bool;
    fn primary_sector(&self) -> Option<u32>;
    fn set_act_state(&mut self, state: i32);
}

/// RVA 0x22ee0, VA 0x422ee0 (`C_car::ResetCar`,
/// mafia-re `game/vehicles/C_car.cpp:2136-2179`).
/// Lightweight post-script car reset: calls `Reset1`, unconditionally offers
/// every occupied seat's using object while `speed < 0.3`, restores shadow and
/// daytime traffic sector, reactivates the actor, and turns sounds on.
pub fn car_reset_car(state: &mut CarResetState, backend: &mut impl CarResetCarBackend) {
    state.reset_at_rest = true;
    state.speed = backend.vehicle_reset1();
    state.enter_protect = u32::MAX;
    state.enter_protected = false;
    if state.speed < 0.3 {
        let seat0_occupied_mass = state.seats.first().is_some_and(|s| s.mass > 0.0);
        let seat1_occupied_mass = state.seats.get(1).is_some_and(|s| s.mass > 0.0);
        for i in (0..state.seats.len()).rev() {
            if state.seats[i].occupied {
                if state.seats[i].mass > 0.0 {
                    state.seats[i].using_action = USING_ACTION_HIJACK_CAR;
                } else if i < 2 {
                    state.seats[i].using_action = USING_ACTION_GET_IN_FRONT;
                } else {
                    state.seats[i].using_action = USING_ACTION_GET_IN_BACK;
                }
                backend.add_using_object(state.seats[i].using_object_id);
                if i == 1 {
                    if !seat0_occupied_mass && !seat1_occupied_mass {
                        backend.add_using_object(state.seats[1].using_object_2_id);
                    } else {
                        backend.del_using_object(state.seats[1].using_object_2_id);
                    }
                }
                if i < 32 {
                    state.seat_objects |= 1u32 << i;
                }
            }
        }
    }
    if !state.dead {
        backend.shadow_car_on(true);
    }
    if state.traffic_car && !backend.is_night_mission() {
        state.model_sector = backend.primary_sector();
    }
    state.act_state = ACTSTATE_ACTIVE;
    backend.set_act_state(ACTSTATE_ACTIVE);
    state.death_fade_time = 0;
    state.collision_actor = None;
    state.dir = state.model_dir;
    state.in_tunnel = false;
    state.collided = false;
    state.sounds_on = true;
    vehicle_enable_sounds(&mut state.sounds_enabled, true, || backend.sound_off());
}

/// Deform-zone descriptor inspected by `C_car::GetMaterialID`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CarMaterialDeformZone {
    pub frame: u32,
    pub zone_type: u16,
    pub flags: u16,
}

/// RVA 0x23540, VA 0x423540 (`C_car::GetMaterialID`,
/// mafia-re `game/vehicles/C_car.cpp:2281-2306`).
/// Returns `-1` if `shot_forwarded` is set; otherwise scans visible deform
/// zones in reverse (`DEFZONE_GLASS` -> `MAT_GLASS`, `DEFZONE_ROOF` ->
/// `MAT_CARPET`), then wheel frames (`MAT_METAL_STRUCTURE`), falling back to
/// `MAT_SHEET_METAL`.
pub fn car_get_material_id(
    shot_forwarded: bool,
    deform_zones: &[CarMaterialDeformZone],
    wheel_frames: &[u32],
    frame: u32,
) -> i32 {
    if shot_forwarded {
        return -1;
    }
    for zone in deform_zones.iter().rev() {
        if (zone.flags & DEFZONEF_HIDDEN) == 0 && zone.frame == frame {
            if zone.zone_type == DEFZONE_GLASS {
                return MAT_GLASS;
            }
            if zone.zone_type == DEFZONE_ROOF {
                return MAT_CARPET;
            }
        }
    }
    for &wheel_frame in wheel_frames.iter().rev() {
        if wheel_frame == frame {
            return MAT_METAL_STRUCTURE;
        }
    }
    MAT_SHEET_METAL
}

/// Car kinematics/geometry snapshot for `C_car::IsPossibleColl`.
#[derive(Clone, Debug, PartialEq)]
pub struct CarPossibleCollState {
    pub car_actor_id: u32,
    pub velocity: [f32; 3],
    pub forward_force_max: f32,
    pub speed: f32,
    pub lane_change: bool,
    pub lane_change_pos: [f32; 3],
    pub world_pos: [f32; 3],
    pub entry_pos: [f32; 3],
    pub ai_point_front: [f32; 3],
    pub ai_point_back: [f32; 3],
    pub model_matrix: [[f32; 4]; 4],
}

impl Default for CarPossibleCollState {
    fn default() -> Self {
        Self {
            car_actor_id: 0,
            velocity: [0.0; 3],
            forward_force_max: 1.0,
            speed: 0.0,
            lane_change: false,
            lane_change_pos: [0.0; 3],
            world_pos: [0.0; 3],
            entry_pos: [0.0, -200_000.0, 0.0],
            ai_point_front: [0.0; 3],
            ai_point_back: [0.0; 3],
            model_matrix: IDENTITY_MAT4,
        }
    }
}

/// Return bundle for `C_car::IsPossibleColl`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarPossibleCollResult {
    pub hit: bool,
    pub dist: f32,
    pub coll_actor: u32,
}

/// RVA 0x248e0, VA 0x4248e0 (`C_car::IsPossibleColl`,
/// mafia-re `game/vehicles/C_car.cpp:2550-2598`).
/// Tests a moving sphere `(pos, dir, radius)` against the car's lane-change
/// sphere, optional entry-pos sphere, front AI point, center, and rear AI
/// point, returning the earliest intersection fraction in `[0, 1]` (or `2.0`).
pub fn car_is_possible_coll(
    state: &CarPossibleCollState,
    pos: [f32; 3],
    dir: [f32; 3],
    radius: f32,
) -> CarPossibleCollResult {
    if state.forward_force_max < 0.0001 {
        return CarPossibleCollResult {
            hit: false,
            dist: 2.0,
            coll_actor: state.car_actor_id,
        };
    }
    let margin = state.speed * 6.0 + 0.1;
    let mut dist = 2.0f32;
    if state.lane_change {
        let t = test_sphere_sphere(pos, dir, radius, state.lane_change_pos, [0.0; 3], 0.9);
        if (0.0..=1.0).contains(&t) && t < dist {
            dist = t;
        }
    }
    let len = vec3_mag(dir) + margin + 4.0;
    let delta = vec3_sub(state.world_pos, pos);
    if vec3_dot(delta, delta) > len * len {
        return CarPossibleCollResult {
            hit: dist >= 0.0,
            dist,
            coll_actor: state.car_actor_id,
        };
    }
    let vel = vec3_scale(vec3_normalize(state.velocity), margin);
    if state.entry_pos[1] > -100_000.0 {
        let t = test_sphere_sphere(pos, dir, radius, state.entry_pos, vel, 1.2);
        if (0.0..=1.0).contains(&t) && t < dist {
            dist = t;
        }
    }
    let front_world = vec3_mul_mat4(state.ai_point_front, state.model_matrix);
    let t_front = test_sphere_sphere(pos, dir, radius, front_world, vel, 0.9);
    if (0.0..=1.0).contains(&t_front) && t_front < dist {
        dist = t_front;
    }
    let t_mid = test_sphere_sphere(pos, dir, radius, state.world_pos, vel, 0.9);
    if (0.0..=1.0).contains(&t_mid) && t_mid < dist {
        dist = t_mid;
    }
    let back_world = vec3_mul_mat4(state.ai_point_back, state.model_matrix);
    let t_back = test_sphere_sphere(pos, dir, radius, back_world, vel, 0.9);
    if (0.0..=1.0).contains(&t_back) && t_back < dist {
        dist = t_back;
    }
    CarPossibleCollResult {
        hit: dist >= 0.0,
        dist,
        coll_actor: state.car_actor_id,
    }
}

/// Cached model matrix and its inverse owned by `C_car::GetInvModelMatrix`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarModelMatrixCache {
    pub model_matrix: [[f32; 4]; 4],
    pub inv_model_matrix: [[f32; 4]; 4],
}

impl Default for CarModelMatrixCache {
    fn default() -> Self {
        Self {
            model_matrix: IDENTITY_MAT4,
            inv_model_matrix: IDENTITY_MAT4,
        }
    }
}

/// RVA 0x293e0, VA 0x4293e0 (`C_car::GetInvModelMatrix`,
/// mafia-re `game/vehicles/C_car.cpp:3992-4001`).
/// When `update` is `true`, reads the model frame's world matrix into
/// `cache.model_matrix` and computes its exact affine inverse (`S_matrix::Inverse`)
/// into `cache.inv_model_matrix` (falling back to identity if singular).
pub fn car_get_inv_model_matrix(
    cache: &mut CarModelMatrixCache,
    update: bool,
    frame_world_matrix: impl FnOnce() -> [[f32; 4]; 4],
) -> [[f32; 4]; 4] {
    if update {
        cache.model_matrix = frame_world_matrix();
        let (inv, _invertible) = mat4_invert(cache.model_matrix);
        cache.inv_model_matrix = inv;
    }
    cache.inv_model_matrix
}

/// Deform-zone energy record read by `C_car::ShowCarEnergy`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarEnergyDeformZone {
    pub zone_type: u16,
    pub energy: f32,
    pub max_energy: f32,
}

/// Car health/HUD selector read by `C_car::ShowCarEnergy`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CarEnergyState {
    pub dead: bool,
    pub show_energy: i32,
    pub gearbox_energy: f32,
    pub gearbox_max_energy: f32,
    pub motor_energy: f32,
    pub motor_max_energy: f32,
    pub car_energy: f32,
    pub car_max_energy: f32,
    pub deform_zones: Vec<CarEnergyDeformZone>,
}

/// GAME RVA 0x29450, C_car::ShowCarEnergy. Read only the selected part.
/// mafia-re 2a0d9f5 game/vehicles/C_car.cpp:4008-4032. The PC uses the
/// last body zone and an unguarded division, including for a zero maximum.
pub(crate) trait CarEnergySource {
    type Error;
    fn selector(&self) -> Result<i32, Self::Error>;
    fn gearbox(&self) -> Result<(f32, f32), Self::Error>;
    fn motor(&self) -> Result<(f32, f32), Self::Error>;
    fn car_body(&self) -> Result<(f32, f32), Self::Error>;
    fn last_body_zone(&mut self) -> Result<Option<(f32, f32)>, Self::Error>;

    fn show(&mut self, dead: bool) -> Result<f32, Self::Error> {
        if dead {
            return Ok(0.0);
        }
        let pair = match self.selector()? {
            0 => Some(self.gearbox()?),
            1 => Some(self.motor()?),
            2 => Some(self.car_body()?),
            3 => self.last_body_zone()?,
            _ => None,
        };
        Ok(pair.map_or(1.0, |(energy, full)| {
            crate::native_precision::div(energy, full)
        }))
    }
}

impl CarEnergySource for &CarEnergyState {
    type Error = std::convert::Infallible;
    fn selector(&self) -> Result<i32, Self::Error> {
        Ok(self.show_energy)
    }
    fn gearbox(&self) -> Result<(f32, f32), Self::Error> {
        Ok((self.gearbox_energy, self.gearbox_max_energy))
    }
    fn motor(&self) -> Result<(f32, f32), Self::Error> {
        Ok((self.motor_energy, self.motor_max_energy))
    }
    fn car_body(&self) -> Result<(f32, f32), Self::Error> {
        Ok((self.car_energy, self.car_max_energy))
    }
    fn last_body_zone(&mut self) -> Result<Option<(f32, f32)>, Self::Error> {
        Ok(self
            .deform_zones
            .iter()
            .rev()
            .find(|zone| zone.zone_type == DEFZONE_BODY)
            .map(|zone| (zone.energy, zone.max_energy)))
    }
}

/// C_car::ShowCarEnergy for the standalone typed vehicle state.
pub fn car_show_car_energy(mut state: &CarEnergyState) -> f32 {
    let Ok(value) = state.show(state.dead);
    value
}

/// State mutated by `C_car::ChangeState` (`C_car.cpp:4203-4244`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CarChangeStateData {
    pub act_state: i32,
    pub act_flags: u32,
    pub sounds_on: bool,
    pub sounds_enabled: bool,
    pub explosion_pending: bool,
    pub wake_request: bool,
    pub seat_objects: u32,
    pub seats: Vec<CarDeactivateSeat>,
}

/// Callbacks for `C_car::ChangeState`.
pub trait CarChangeStateBackend {
    fn sound_off(&mut self);
    fn deactivate_car(&mut self, flags: u32);
    fn del_using_object(&mut self, obj_id: u32);
    fn shadow_car_on(&mut self, on: bool);
    fn set_act_state(&mut self, state: i32);
    fn set_wake_up_callback(&mut self, enabled: bool);
}

/// RVA 0x29a80, VA 0x429a80 (`C_car::ChangeState`,
/// mafia-re `game/vehicles/C_car.cpp:4203-4244`).
/// Handles transitions into `ACTSTATE_NONE` (deactivates car, strips seat using
/// objects and shadow), `ACTSTATE_INACTIVE` (reactivates on cutscene or pending
/// explosion, otherwise installs the wake-up callback), and `ACTSTATE_ACTIVE`
/// (re-enables sounds if `sounds_on` and clears the wake-up callback).
pub fn car_change_state(state: &mut CarChangeStateData, backend: &mut impl CarChangeStateBackend) {
    if state.act_state == ACTSTATE_NONE {
        state.sounds_on = false;
        vehicle_enable_sounds(&mut state.sounds_enabled, false, || backend.sound_off());
        backend.deactivate_car(0);
        for (i, seat) in state.seats.iter().enumerate().rev() {
            if seat.occupied {
                backend.del_using_object(seat.using_object_id);
                if i == 1 {
                    backend.del_using_object(seat.using_object_2_id);
                }
            }
        }
        state.seat_objects = 0;
        backend.shadow_car_on(false);
    } else if state.act_state == ACTSTATE_INACTIVE {
        if state.act_flags & (ACTF_CUTSCENE_PLAYED | ACTF_CUTSCENE_PLAY) != 0 {
            state.wake_request = true;
            state.act_state = ACTSTATE_ACTIVE;
            backend.set_act_state(ACTSTATE_ACTIVE);
        }
        if state.explosion_pending {
            state.wake_request = true;
            state.act_state = ACTSTATE_ACTIVE;
            backend.set_act_state(ACTSTATE_ACTIVE);
        } else {
            backend.set_wake_up_callback(true);
        }
    } else if state.act_state == ACTSTATE_ACTIVE {
        if state.sounds_on {
            vehicle_enable_sounds(&mut state.sounds_enabled, true, || backend.sound_off());
        }
        backend.set_wake_up_callback(false);
    }
}

/// RVA 0x29df0, VA 0x429df0 (`C_car::SoundsChange`,
/// mafia-re `game/vehicles/C_car.cpp:4282-4294`).
/// Enables sounds when `command == SOUNDS_ON` (`0x7b`), disables them for any
/// other command, keeping `sounds_on` synchronized.
pub fn car_sounds_change(
    sounds_on: &mut bool,
    sounds_enabled: &mut bool,
    command: i32,
    on_sound_off: impl FnOnce(),
) {
    if command == SOUNDS_ON {
        vehicle_enable_sounds(sounds_enabled, true, on_sound_off);
        *sounds_on = true;
    } else {
        vehicle_enable_sounds(sounds_enabled, false, on_sound_off);
        *sounds_on = false;
    }
}

/// One frame in a car encyclopedia model prepared by `C_car::PrepareCarToShow`.
#[derive(Clone, Debug, PartialEq)]
pub struct ShowModelFrame {
    pub id: u32,
    pub name: String,
    pub property: String,
    pub parent_id: Option<u32>,
    pub pos: [f32; 3],
    pub dir: [f32; 3],
    pub up: [f32; 3],
    pub scale: [f32; 3],
    pub local_matrix: [[f32; 4]; 4],
    pub on: bool,
    pub updated: bool,
}

impl Default for ShowModelFrame {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            property: String::new(),
            parent_id: None,
            pos: [0.0; 3],
            dir: [0.0, 0.0, 1.0],
            up: [0.0, 1.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            local_matrix: IDENTITY_MAT4,
            on: true,
            updated: false,
        }
    }
}

/// Model hierarchy prepared by `C_car::PrepareCarToShow` (`C_car.cpp:4314-4539`).
#[derive(Clone, Debug, PartialEq)]
pub struct ShowCarModel {
    pub name: String,
    pub world_pos: [f32; 3],
    pub matrix: [[f32; 4]; 4],
    pub updated: bool,
    pub light_frames: Vec<u32>,
    pub wheel_frames: Vec<u32>,
    pub axis_frames: Vec<u32>,
    pub frames: Vec<ShowModelFrame>,
}

impl Default for ShowCarModel {
    fn default() -> Self {
        Self {
            name: String::new(),
            world_pos: [0.0; 3],
            matrix: IDENTITY_MAT4,
            updated: false,
            light_frames: Vec::new(),
            wheel_frames: Vec::new(),
            axis_frames: Vec::new(),
            frames: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct ShowAxle {
    frame_idx: usize,
    index: usize,
    pos: [f32; 3],
    left: bool,
    single: bool,
}

fn find_show_frame_idx(frames: &[ShowModelFrame], id: u32) -> Option<usize> {
    frames.iter().position(|f| f.id == id)
}

/// RVA 0x29e70, VA 0x429e70 (`C_car::PrepareCarToShow`,
/// mafia-re `game/vehicles/C_car.cpp:4314-4539`).
/// Readies a car model for the encyclopedia: turns off `LIGHT*` frames,
/// validates and sorts `WH*` wheels under `.DWHL`/`.DWHR` parents, lowers wheel
/// parents by `0.13`, lifts the model by `0.13` along its up axis (`matrix[1]`),
/// and scales/orients `AXIS0*` (middle) and `AXISL*`/`AXISR*` (side) axles.
/// Returns `true` if preparation completed, `false` if wheel naming validation
/// aborted early.
pub fn car_prepare_car_to_show(model: &mut ShowCarModel) -> bool {
    for &light_id in &model.light_frames {
        if let Some(idx) = find_show_frame_idx(&model.frames, light_id) {
            model.frames[idx].on = false;
            model.frames[idx].updated = true;
        }
    }

    let mut wheel_indices: Vec<usize> = Vec::with_capacity(model.wheel_frames.len());
    for &wheel_id in &model.wheel_frames {
        if let Some(idx) = find_show_frame_idx(&model.frames, wheel_id) {
            wheel_indices.push(idx);
        } else {
            return false;
        }
    }

    let name_len = model.name.len();
    let dwhr_prefix = format!("{}.DWHR", model.name);
    let dwhl_prefix = format!("{}.DWHL", model.name);
    for &w_idx in wheel_indices.iter().rev() {
        let w_name = model.frames[w_idx].name.as_bytes();
        let alpha_pos = match name_len.checked_add(3) {
            Some(p) if p < w_name.len() => p,
            _ => return false,
        };
        if !w_name[alpha_pos].is_ascii_alphabetic() {
            return false;
        }
        let parent_id = match model.frames[w_idx].parent_id {
            Some(pid) => pid,
            None => return false,
        };
        let parent_idx = match find_show_frame_idx(&model.frames, parent_id) {
            Some(pi) => pi,
            None => return false,
        };
        let parent_name = &model.frames[parent_idx].name;
        if !parent_name.starts_with(&dwhr_prefix) && !parent_name.starts_with(&dwhl_prefix) {
            return false;
        }
    }

    let n = wheel_indices.len();
    let half = n / 2;
    let mut sorted: Vec<usize> = Vec::with_capacity(n);
    let mut left = true;
    for _ in 0..n {
        let mut best = -1000.0f64;
        let mut chosen: Option<usize> = None;
        for (j, &w_idx) in wheel_indices.iter().enumerate().rev() {
            let parent_idx = match model.frames[w_idx]
                .parent_id
                .and_then(|pid| find_show_frame_idx(&model.frames, pid))
            {
                Some(pi) => pi,
                None => continue,
            };
            let p_pos = model.frames[parent_idx].pos;
            if best < f64::from(p_pos[2]) {
                let side_ok = if left { p_pos[0] < 0.0 } else { p_pos[0] > 0.0 };
                if side_ok {
                    best = f64::from(p_pos[2]);
                    chosen = Some(j);
                }
            }
        }
        if let Some(j) = chosen {
            sorted.push(wheel_indices.remove(j));
        } else if let Some(last) = wheel_indices.pop() {
            sorted.push(last);
        }
        left = !left;
    }

    for &w_idx in sorted.iter().rev() {
        if let Some(p_idx) = model.frames[w_idx]
            .parent_id
            .and_then(|pid| find_show_frame_idx(&model.frames, pid))
        {
            model.frames[p_idx].pos[1] -= 0.13;
        }
    }

    let up_row = [model.matrix[1][0], model.matrix[1][1], model.matrix[1][2]];
    let shift = vec3_scale(up_row, 0.13);
    model.world_pos = vec3_add(shift, model.world_pos);
    model.updated = true;

    let mut remaining_axes: Vec<usize> = model
        .axis_frames
        .iter()
        .filter_map(|&id| find_show_frame_idx(&model.frames, id))
        .collect();
    let mut middle: Vec<ShowAxle> = Vec::new();
    let mut side: Vec<ShowAxle> = Vec::new();
    let base = match name_len.checked_add(6) {
        Some(b) => b,
        None => return true,
    };

    for i in (0..remaining_axes.len()).rev() {
        let f_idx = remaining_axes[i];
        let fname = &model.frames[f_idx].name;
        let bytes = fname.as_bytes();
        if bytes.len() > base && bytes[base - 1] == b'0' {
            let axle_index = parse_c_atoi(&fname[base..]);
            if axle_index >= 0 && (axle_index as usize) < half {
                let pos = parse_bracket_offset_cm(&model.frames[f_idx].property);
                middle.push(ShowAxle {
                    frame_idx: f_idx,
                    index: axle_index as usize,
                    pos,
                    left: false,
                    single: true,
                });
                remaining_axes.remove(i);
            }
        }
    }

    let mut left_count = [0i32; 20];
    let mut right_count = [0i32; 20];
    for i in (0..remaining_axes.len()).rev() {
        let f_idx = remaining_axes[i];
        let fname = &model.frames[f_idx].name;
        let bytes = fname.as_bytes();
        if bytes.len() <= base {
            continue;
        }
        let axle_index = parse_c_atoi(&fname[base..]);
        if axle_index < 0 || (axle_index as usize) >= half || (axle_index as usize) >= 20 {
            continue;
        }
        let idx_u = axle_index as usize;
        let mut pos = parse_bracket_offset_cm(&model.frames[f_idx].property);
        if bytes[base - 1] == b'L' {
            side.push(ShowAxle {
                frame_idx: f_idx,
                index: idx_u,
                pos,
                left: true,
                single: false,
            });
            remaining_axes.remove(i);
            left_count[idx_u] = left_count[idx_u].saturating_add(1);
        } else if bytes[base - 1] == b'R' {
            pos[0] = -pos[0];
            side.push(ShowAxle {
                frame_idx: f_idx,
                index: idx_u,
                pos,
                left: false,
                single: false,
            });
            remaining_axes.remove(i);
            right_count[idx_u] = right_count[idx_u].saturating_add(1);
        }
    }

    for axle in side.iter_mut().rev() {
        if axle.left {
            if left_count[axle.index] == 1 {
                axle.single = true;
            }
        } else if right_count[axle.index] == 1 {
            axle.single = true;
        }
    }

    for axle in side.iter().rev() {
        model.frames[axle.frame_idx].on = true;
    }
    for axle in middle.iter().rev() {
        model.frames[axle.frame_idx].on = true;
    }

    for axle in side.iter().rev() {
        let k = if axle.left {
            axle.index.saturating_mul(2)
        } else {
            axle.index.saturating_mul(2).saturating_add(1)
        };
        let w_idx = match sorted.get(k).copied() {
            Some(idx) => idx,
            None => continue,
        };
        let p_idx = match model.frames[w_idx]
            .parent_id
            .and_then(|pid| find_show_frame_idx(&model.frames, pid))
        {
            Some(pi) => pi,
            None => continue,
        };
        let wheel_world_local =
            vec3_mul_mat4(model.frames[w_idx].pos, model.frames[p_idx].local_matrix);
        let axle_pos = model.frames[axle.frame_idx].pos;
        let d_raw = vec3_sub(vec3_add(axle.pos, wheel_world_local), axle_pos);
        model.frames[axle.frame_idx].scale = [1.0, 1.0, vec3_mag(d_raw)];
        let d = vec3_normalize(d_raw);
        model.frames[axle.frame_idx].dir = d;
        if axle.single {
            let ref_axis = if axle.left {
                [0.0, 0.0, 1.0]
            } else {
                [0.0, 0.0, -1.0]
            };
            model.frames[p_idx].up = vec3_cross(d, ref_axis);
        }
    }

    for axle in middle.iter().rev() {
        let k = axle.index.saturating_mul(2);
        let (w0_idx, w1_idx) = match (sorted.get(k).copied(), sorted.get(k + 1).copied()) {
            (Some(a), Some(b)) => (a, b),
            _ => continue,
        };
        let p0_idx = match model.frames[w0_idx]
            .parent_id
            .and_then(|pid| find_show_frame_idx(&model.frames, pid))
        {
            Some(pi) => pi,
            None => continue,
        };
        let p1_idx = match model.frames[w1_idx]
            .parent_id
            .and_then(|pid| find_show_frame_idx(&model.frames, pid))
        {
            Some(pi) => pi,
            None => continue,
        };
        let off = [-axle.pos[0], axle.pos[1], axle.pos[2]];
        let p1 = vec3_add(
            off,
            vec3_mul_mat4(model.frames[w1_idx].pos, model.frames[p1_idx].local_matrix),
        );
        let p0 = vec3_add(
            axle.pos,
            vec3_mul_mat4(model.frames[w0_idx].pos, model.frames[p0_idx].local_matrix),
        );
        let dv = vec3_sub(p0, p1);
        model.frames[axle.frame_idx].pos = p1;
        let d_raw = vec3_sub(model.frames[p0_idx].pos, model.frames[p1_idx].pos);
        model.frames[axle.frame_idx].scale = [1.0, 1.0, vec3_mag(dv)];
        let d = vec3_normalize(d_raw);
        model.frames[axle.frame_idx].dir = d;
        if axle.single {
            let c = vec3_cross(d, [0.0, 0.0, 1.0]);
            model.frames[p0_idx].up = c;
            model.frames[p1_idx].up = c;
        }
    }

    for axle in side.iter().rev() {
        model.frames[axle.frame_idx].updated = true;
    }
    for axle in middle.iter().rev() {
        model.frames[axle.frame_idx].updated = true;
    }
    true
}

/// RVA 0x2ba10, VA 0x42ba10 (`C_car::IsSeatLeft`,
/// mafia-re `game/vehicles/C_car.cpp:4544-4550`).
/// Returns `false` iff `seat` is in range and `pos.x > 0.0`; seats outside the
/// vector or with `x <= 0.0` return `true` (matching the native unsigned
/// `v_seats.size() > seat` check).
pub fn car_is_seat_left(seat_positions: &[[f32; 3]], seat: i32) -> bool {
    let idx = match usize::try_from(seat) {
        Ok(i) => i,
        Err(_) => return true,
    };
    !matches!(seat_positions.get(idx), Some(pos) if pos[0] > 0.0)
}

/// Visual frame inspected by `C_car::OdjebajTuStrechu`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CarRoofFrame {
    pub id: u32,
    pub property: String,
    pub on: bool,
}

/// RVA 0x2ba70, VA 0x42ba70 (`C_car::OdjebajTuStrechu`,
/// mafia-re `game/vehicles/C_car.cpp:4555-4566`, `CbEnumRoof` at `4959-4989`).
/// Finds all frames whose property contains a `[DEFORM ROOF...]` tag, sets each
/// frame's visibility to `!off` in reverse order, and returns `true` iff at
/// least one roof frame was found.
pub fn car_odjebaj_tu_strechu(frames: &mut [CarRoofFrame], off: bool) -> bool {
    let roof_indices: Vec<usize> = frames
        .iter()
        .enumerate()
        .filter_map(|(idx, frame)| {
            if is_deform_roof_property(&frame.property) {
                Some(idx)
            } else {
                None
            }
        })
        .collect();
    if roof_indices.is_empty() {
        return false;
    }
    for idx in roof_indices.into_iter().rev() {
        frames[idx].on = !off;
    }
    true
}

/// All 44 car fields serialized in packed `S_car_savegame` (`0x7b` = 123 bytes,
/// `game/vehicles/C_car.h:415-462`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarSaveGameState {
    pub reset_at_rest: bool,
    pub enter_protected: bool,
    pub police_watched: bool,
    pub break_motor: bool,
    pub break_motor_period: u32,
    pub break_motor_timer: u32,
    pub break_motor_running: bool,
    pub cache_flags: i32,
    pub on_road: bool,
    pub driver_killed: bool,
    pub tank_hits_left: i32,
    pub tank_hit_count: i32,
    pub illegal_path: bool,
    pub traffic_car: bool,
    pub actual_level: i32,
    pub seat_objects: i32,
    pub locks: i32,
    pub destroy_motor: bool,
    pub destroy_motor_braking: bool,
    pub temporary: bool,
    pub death_fade_time: i32,
    pub hit_front_static: bool,
    pub hit_rear_static: bool,
    pub no_projector_lights: bool,
    pub driver_power_coeff: f32,
    pub slope_power_coeff: f32,
    pub quiet_timer: u32,
    pub explosion_time: i32,
    pub explosion_delay: i32,
    pub explosion_pending: bool,
    pub show_damage: bool,
    pub mafia_car: bool,
    pub must_steal: bool,
    pub axis: i32,
    pub unbreakable: u32,
    pub max_cut_time: f32,
    pub police_car: bool,
    pub mafia_driven: bool,
    pub replaced_by_wreck: bool,
    pub door_lock_time: i32,
    pub door_locked: bool,
    pub main_lights_manual: bool,
    pub invisible: bool,
    pub car_energy_block: [u8; 24],
}

impl Default for CarSaveGameState {
    fn default() -> Self {
        Self {
            reset_at_rest: false,
            enter_protected: false,
            police_watched: false,
            break_motor: false,
            break_motor_period: 0,
            break_motor_timer: 0,
            break_motor_running: false,
            cache_flags: 0,
            on_road: false,
            driver_killed: false,
            tank_hits_left: 0,
            tank_hit_count: 0,
            illegal_path: false,
            traffic_car: false,
            actual_level: -1,
            seat_objects: 0,
            locks: 0,
            destroy_motor: false,
            destroy_motor_braking: false,
            temporary: false,
            death_fade_time: 0,
            hit_front_static: false,
            hit_rear_static: false,
            no_projector_lights: false,
            driver_power_coeff: 1.0,
            slope_power_coeff: 1.0,
            quiet_timer: 0,
            explosion_time: 0,
            explosion_delay: 0,
            explosion_pending: false,
            show_damage: false,
            mafia_car: false,
            must_steal: false,
            axis: 0,
            unbreakable: 0,
            max_cut_time: 0.0,
            police_car: false,
            mafia_driven: false,
            replaced_by_wreck: false,
            door_lock_time: 0,
            door_locked: false,
            main_lights_manual: false,
            invisible: false,
            car_energy_block: [0u8; 24],
        }
    }
}

/// RVA 0x2bbd0, VA 0x42bbd0 (`C_car::SaveGameGetSize`,
/// mafia-re `game/vehicles/C_car.cpp:4590-4593`).
/// Returns `vehicle_state_size + actor_save_size + sizeof(S_car_savegame)`
/// (`0x7b` = 123), or `None` on negative inputs or signed 32-bit overflow.
pub fn car_save_game_get_size(vehicle_state_size: i32, actor_save_size: i32) -> Option<i32> {
    if vehicle_state_size < 0 || actor_save_size < 0 {
        return None;
    }
    let car_size = i32::try_from(CAR_SAVEGAME_SIZE).ok()?;
    vehicle_state_size
        .checked_add(actor_save_size)?
        .checked_add(car_size)
}

/// Backend for `C_car::SaveGameSave`.
pub trait CarSaveGameSaveBackend {
    fn save_actor(&mut self, out: &mut Vec<u8>) -> bool;
    fn vehicle_state_size(&self) -> usize;
    fn save_vehicle_state(&mut self, out: &mut [u8]) -> bool;
}

/// RVA 0x2bbf0, VA 0x42bbf0 (`C_car::SaveGameSave`,
/// mafia-re `game/vehicles/C_car.cpp:4597-4651`).
/// Writes `C_actor::SaveGameSave`, `SaveVehicleState`, and the packed 123-byte
/// `S_car_savegame` (version 3) in exact little-endian layout. Rejects oversized
/// vehicle-state sizes to prevent OOM.
pub fn car_save_game_save(
    state: &CarSaveGameState,
    backend: &mut impl CarSaveGameSaveBackend,
    out: &mut Vec<u8>,
) -> bool {
    let start_len = out.len();
    if !backend.save_actor(out) {
        out.truncate(start_len);
        return false;
    }
    let veh_size = backend.vehicle_state_size();
    if veh_size > MAX_VEHICLE_STATE_SAVE_BYTES {
        out.truncate(start_len);
        return false;
    }
    let extra = match veh_size.checked_add(CAR_SAVEGAME_SIZE) {
        Some(total) => total,
        None => {
            out.truncate(start_len);
            return false;
        }
    };
    if out.try_reserve(extra).is_err() {
        out.truncate(start_len);
        return false;
    }
    let veh_start = out.len();
    out.resize(veh_start + veh_size, 0);
    if !backend.save_vehicle_state(&mut out[veh_start..veh_start + veh_size]) {
        out.truncate(start_len);
        return false;
    }
    out.extend_from_slice(&CAR_SAVEGAME_VERSION.to_le_bytes());
    out.push(u8::from(state.reset_at_rest));
    out.push(u8::from(state.enter_protected));
    out.push(u8::from(state.police_watched));
    out.push(u8::from(state.break_motor));
    out.extend_from_slice(&state.break_motor_period.to_le_bytes());
    out.extend_from_slice(&state.break_motor_timer.to_le_bytes());
    out.push(u8::from(state.break_motor_running));
    out.extend_from_slice(&state.cache_flags.to_le_bytes());
    out.push(u8::from(state.on_road));
    out.push(u8::from(state.driver_killed));
    out.extend_from_slice(&state.tank_hits_left.to_le_bytes());
    out.extend_from_slice(&state.tank_hit_count.to_le_bytes());
    out.push(u8::from(state.illegal_path));
    out.push(u8::from(state.traffic_car));
    out.extend_from_slice(&state.actual_level.to_le_bytes());
    out.extend_from_slice(&state.seat_objects.to_le_bytes());
    out.extend_from_slice(&state.locks.to_le_bytes());
    out.push(u8::from(state.destroy_motor));
    out.push(u8::from(state.destroy_motor_braking));
    out.push(u8::from(state.temporary));
    out.extend_from_slice(&state.death_fade_time.to_le_bytes());
    out.push(u8::from(state.hit_front_static));
    out.push(u8::from(state.hit_rear_static));
    out.push(u8::from(state.no_projector_lights));
    out.extend_from_slice(&state.driver_power_coeff.to_le_bytes());
    out.extend_from_slice(&state.slope_power_coeff.to_le_bytes());
    out.extend_from_slice(&state.quiet_timer.to_le_bytes());
    out.extend_from_slice(&state.explosion_time.to_le_bytes());
    out.extend_from_slice(&state.explosion_delay.to_le_bytes());
    out.push(u8::from(state.explosion_pending));
    out.push(u8::from(state.show_damage));
    out.push(u8::from(state.mafia_car));
    out.push(u8::from(state.must_steal));
    out.extend_from_slice(&state.axis.to_le_bytes());
    out.extend_from_slice(&state.unbreakable.to_le_bytes());
    out.extend_from_slice(&state.max_cut_time.to_le_bytes());
    out.push(u8::from(state.police_car));
    out.push(u8::from(state.mafia_driven));
    out.push(u8::from(state.replaced_by_wreck));
    out.extend_from_slice(&state.door_lock_time.to_le_bytes());
    out.push(u8::from(state.door_locked));
    out.push(u8::from(state.main_lights_manual));
    out.push(u8::from(state.invisible));
    out.extend_from_slice(&state.car_energy_block);
    true
}

/// Backend for `C_car::SaveGameLoad`.
pub trait CarSaveGameLoadBackend {
    fn seat_count(&self) -> usize;
    fn clear_seat_owner(&mut self, seat: usize);
    fn load_actor(&mut self, input: &[u8]) -> Option<usize>;
    fn load_vehicle_state(&mut self, input: &[u8]) -> Option<usize>;
    fn set_enter_protect(&mut self, protect: bool);
    fn set_actual_level(&mut self, level: i32);
    fn act_state(&self) -> i32;
    fn change_state(&mut self);
}

fn read_u16_le(bytes: &[u8], off: usize) -> Option<u16> {
    let slice = bytes.get(off..off.checked_add(2)?)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(bytes: &[u8], off: usize) -> Option<u32> {
    let slice = bytes.get(off..off.checked_add(4)?)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_i32_le(bytes: &[u8], off: usize) -> Option<i32> {
    let slice = bytes.get(off..off.checked_add(4)?)?;
    Some(i32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_f32_le(bytes: &[u8], off: usize) -> Option<f32> {
    Some(f32::from_bits(read_u32_le(bytes, off)?))
}

fn read_bool_u8(bytes: &[u8], off: usize) -> Option<bool> {
    Some(*bytes.get(off)? != 0)
}

/// RVA 0x2bdc0, VA 0x42bdc0 (`C_car::SaveGameLoad`,
/// mafia-re `game/vehicles/C_car.cpp:4656-4717`).
/// Empties all seats, loads actor and vehicle state, validates the 123-byte
/// `S_car_savegame` header (`version == 3`) without panicking on truncated
/// input, restores all 44 fields (invoking `SetEnterProtect` and
/// `SetActualLevel` at exact native points), and re-runs `ChangeState` if the
/// loaded `act_state` is `ACTSTATE_NONE`. Returns total bytes consumed.
pub fn car_save_game_load(
    state: &mut CarSaveGameState,
    backend: &mut impl CarSaveGameLoadBackend,
    input: &[u8],
) -> Option<usize> {
    for i in 0..backend.seat_count() {
        backend.clear_seat_owner(i);
    }
    let actor_consumed = backend.load_actor(input)?;
    let after_actor = input.get(actor_consumed..)?;
    let veh_consumed = backend.load_vehicle_state(after_actor)?;
    let car_bytes = after_actor.get(veh_consumed..)?;
    if car_bytes.len() < CAR_SAVEGAME_SIZE {
        return None;
    }
    let version = read_u16_le(car_bytes, 0x00)?;
    if version != CAR_SAVEGAME_VERSION {
        return None;
    }
    state.reset_at_rest = read_bool_u8(car_bytes, 0x02)?;
    state.enter_protected = read_bool_u8(car_bytes, 0x03)?;
    backend.set_enter_protect(state.enter_protected);
    state.police_watched = read_bool_u8(car_bytes, 0x04)?;
    state.break_motor = read_bool_u8(car_bytes, 0x05)?;
    state.break_motor_period = read_u32_le(car_bytes, 0x06)?;
    state.break_motor_timer = read_u32_le(car_bytes, 0x0a)?;
    state.break_motor_running = read_bool_u8(car_bytes, 0x0e)?;
    state.cache_flags = read_i32_le(car_bytes, 0x0f)?;
    state.on_road = read_bool_u8(car_bytes, 0x13)?;
    state.driver_killed = read_bool_u8(car_bytes, 0x14)?;
    state.tank_hits_left = read_i32_le(car_bytes, 0x15)?;
    state.tank_hit_count = read_i32_le(car_bytes, 0x19)?;
    state.illegal_path = read_bool_u8(car_bytes, 0x1d)?;
    state.traffic_car = read_bool_u8(car_bytes, 0x1e)?;
    state.actual_level = read_i32_le(car_bytes, 0x1f)?;
    backend.set_actual_level(state.actual_level);
    state.seat_objects = read_i32_le(car_bytes, 0x23)?;
    state.locks = read_i32_le(car_bytes, 0x27)?;
    state.destroy_motor = read_bool_u8(car_bytes, 0x2b)?;
    state.destroy_motor_braking = read_bool_u8(car_bytes, 0x2c)?;
    state.temporary = read_bool_u8(car_bytes, 0x2d)?;
    state.death_fade_time = read_i32_le(car_bytes, 0x2e)?;
    state.hit_front_static = read_bool_u8(car_bytes, 0x32)?;
    state.hit_rear_static = read_bool_u8(car_bytes, 0x33)?;
    state.no_projector_lights = read_bool_u8(car_bytes, 0x34)?;
    state.driver_power_coeff = read_f32_le(car_bytes, 0x35)?;
    state.slope_power_coeff = read_f32_le(car_bytes, 0x39)?;
    state.quiet_timer = read_u32_le(car_bytes, 0x3d)?;
    state.explosion_time = read_i32_le(car_bytes, 0x41)?;
    state.explosion_delay = read_i32_le(car_bytes, 0x45)?;
    state.explosion_pending = read_bool_u8(car_bytes, 0x49)?;
    state.show_damage = read_bool_u8(car_bytes, 0x4a)?;
    state.mafia_car = read_bool_u8(car_bytes, 0x4b)?;
    state.must_steal = read_bool_u8(car_bytes, 0x4c)?;
    state.axis = read_i32_le(car_bytes, 0x4d)?;
    state.unbreakable = read_u32_le(car_bytes, 0x51)?;
    state.max_cut_time = read_f32_le(car_bytes, 0x55)?;
    state.police_car = read_bool_u8(car_bytes, 0x59)?;
    state.mafia_driven = read_bool_u8(car_bytes, 0x5a)?;
    state.replaced_by_wreck = read_bool_u8(car_bytes, 0x5b)?;
    state.door_lock_time = read_i32_le(car_bytes, 0x5c)?;
    state.door_locked = read_bool_u8(car_bytes, 0x60)?;
    state.main_lights_manual = read_bool_u8(car_bytes, 0x61)?;
    state.invisible = read_bool_u8(car_bytes, 0x62)?;
    state
        .car_energy_block
        .copy_from_slice(car_bytes.get(0x63..0x7b)?);

    let total = actor_consumed
        .checked_add(veh_consumed)?
        .checked_add(CAR_SAVEGAME_SIZE)?;
    if backend.act_state() == ACTSTATE_NONE {
        backend.change_state();
    }
    Some(total)
}

/// Pending dropped part queued for cutscene recording (`S_car_dropped_part`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CarDroppedPart {
    pub record_name: [u8; 8],
    pub part: u32,
}

/// One recorded cutscene key (`S_car_record`, `C_car.h:374-390`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarRecordEntry {
    pub time: i32,
    pub rec_type: i32,
    pub pos: [f32; 3],
    /// `[x, y, z, s]` quaternion layout matching LS3DF `S_quat`.
    pub rot: [f32; 4],
    pub state: u32,
    pub broken_wheels: u32,
    pub part: u32,
    pub name: [u8; 8],
}

/// Recorded cutscene track for a car (`C_actor::records`).
#[derive(Clone, Debug, PartialEq)]
pub struct CarRecordTrack {
    pub records: Vec<CarRecordEntry>,
    pub last_key_time: i32,
    pub cur_index: usize,
}

impl Default for CarRecordTrack {
    fn default() -> Self {
        Self {
            records: Vec::new(),
            last_key_time: i32::MIN / 2,
            cur_index: 0,
        }
    }
}

/// Car telemetry snapshot encoded by `C_car::RecordKey`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CarRecordKeyInput {
    pub frame_pos: [f32; 3],
    pub frame_rot: [f32; 4],
    pub wheel_flags: Vec<u32>,
    pub steer: f32,
    pub steer_max_slow: f32,
    pub engine_on: bool,
    pub rotations: f32,
    pub max_rotations: f32,
    pub gear: i32,
}

fn encode_car_record_telemetry(input: &CarRecordKeyInput) -> (u32, u32) {
    let n = input.wheel_flags.len().min(CAR_REC_MAX_WHEELS);
    let mut broken = 0u8;
    for (i, &flags) in input.wheel_flags.iter().take(n).enumerate() {
        if (flags & WHEELF_SKIDDING) != 0 && (flags & WHEELF_COLLISION) != 0 {
            broken |= 1u8 << i;
        }
    }
    let steer_norm = if input.steer_max_slow != 0.0 && input.steer_max_slow.is_finite() {
        input.steer / input.steer_max_slow
    } else {
        0.0
    };
    let steering = (steer_norm * 127.0) as i32 as u8;
    let revs = if input.engine_on && input.max_rotations != 0.0 && input.max_rotations.is_finite() {
        (input.rotations / input.max_rotations * 65535.0) as i32
    } else {
        0
    };
    let state = ((input.gear.wrapping_add(1) as u32) << CAR_REC_GEAR_SHIFT)
        | ((steering as u32) << CAR_REC_STEER_SHIFT)
        | ((revs as u32) & 0xffff);
    (state, u32::from(broken))
}

/// RVA 0x2c010, VA 0x42c010 (`C_car::RecordKey`,
/// mafia-re `game/vehicles/C_car.cpp:4723-4772`).
/// Drains any pending dropped parts in exact recursive order (earliest part at
/// `time + 1`, next at `time + 2`, ..., last at `time + count`, written
/// iteratively to avoid stack overflow), or emits a plain key when at least
/// `CAR_REC_MIN_TIME` (50 ms) has elapsed since `last_key_time`. Returns the
/// recorded type (`CAR_REC_TYPE_PLAIN` / `CAR_REC_TYPE_PART`) or `-1`.
pub fn car_record_key(
    track: &mut CarRecordTrack,
    dropouts: &mut Vec<CarDroppedPart>,
    input: &CarRecordKeyInput,
    time: i32,
) -> i32 {
    let (packed_state, broken_wheels) = encode_car_record_telemetry(input);
    if !dropouts.is_empty() {
        let pending: Vec<CarDroppedPart> = core::mem::take(dropouts);
        for (idx, item) in pending.into_iter().enumerate() {
            let offset = i32::try_from(idx.saturating_add(1)).unwrap_or(i32::MAX);
            let rec_time = time.wrapping_add(offset);
            track.records.push(CarRecordEntry {
                time: rec_time,
                rec_type: CAR_REC_TYPE_PART,
                pos: input.frame_pos,
                rot: input.frame_rot,
                state: packed_state,
                broken_wheels,
                part: item.part,
                name: item.record_name,
            });
            track.last_key_time = rec_time;
        }
        return CAR_REC_TYPE_PART;
    }
    if time.wrapping_sub(track.last_key_time) < CAR_REC_MIN_TIME {
        return -1;
    }
    track.records.push(CarRecordEntry {
        time,
        rec_type: CAR_REC_TYPE_PLAIN,
        pos: input.frame_pos,
        rot: input.frame_rot,
        state: packed_state,
        broken_wheels,
        part: 0,
        name: [0u8; 8],
    });
    track.last_key_time = time;
    CAR_REC_TYPE_PLAIN
}

/// Wheel state mutated by `C_car::PlayRecord`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CarPlayRecordWheel {
    pub frame: u32,
    pub flags: u32,
    pub on: bool,
    pub updated: bool,
}

/// Deform-zone state mutated by `C_car::PlayRecord`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CarPlayRecordZone {
    pub frame: u32,
    pub flags: u16,
    pub on: bool,
    pub updated: bool,
}

/// Car parts hidden during `C_car::PlayRecord`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CarPlayRecordState {
    pub wheels: Vec<CarPlayRecordWheel>,
    pub deform_zones: Vec<CarPlayRecordZone>,
}

/// Cutscene/actor callbacks for `C_car::PlayRecord`.
pub trait CarPlayRecordBackend {
    fn create_dropout(&mut self) -> Option<u32>;
    fn init_dropout_with_frame(&mut self, drop_id: u32, frame: u32);
    fn find_zone_by_pos(&self, mask: u32, index: u32, zone_type: u16, visible_only: bool) -> i32;
    fn add_temporary_actor(&mut self, actor_id: u32);
    fn cutscene_attach_actor(&mut self, actor_id: u32, name: &[u8; 8]);
    fn cutscene_set_actor_record(&mut self, actor_id: u32, record: bool);
}

/// RVA 0x2c220, VA 0x42c220 (`C_car::PlayRecord`,
/// mafia-re `game/vehicles/C_car.cpp:4777-4830`).
/// Spawns a `C_DropOut` when the current record is `CAR_REC_TYPE_PART`, hides
/// the source wheel or deform-zone frame, adds the dropout as a temporary
/// actor, and attaches it to the cutscene under `rec.name`.
pub fn car_play_record(
    track: &CarRecordTrack,
    state: &mut CarPlayRecordState,
    _time: i32,
    backend: &mut impl CarPlayRecordBackend,
) -> bool {
    let rec = match track.records.get(track.cur_index) {
        Some(r) if r.rec_type == CAR_REC_TYPE_PART => r,
        _ => return false,
    };
    let drop_id = match backend.create_dropout() {
        Some(id) => id,
        None => return false,
    };
    let kind = rec.part & CAR_PART_KIND;
    let index = rec.part >> CAR_PART_INDEX_SHIFT;
    if kind == DROPOUT_WHEEL {
        if let Some(wheel) = state.wheels.get_mut(index as usize) {
            backend.init_dropout_with_frame(drop_id, wheel.frame);
            wheel.flags |= WHEELF_DROPPED_OUT;
            wheel.on = false;
            wheel.updated = true;
        }
    } else {
        let defzone_id = match kind {
            DROPOUT_BUMPER => DEFZONE_BUMPER,
            DROPOUT_LIGHT => DEFZONE_LIGHT,
            DROPOUT_SPZ => DEFZONE_SPZ,
            DROPOUT_MIRROR => DEFZONE_MIRROR,
            DROPOUT_WING => DEFZONE_WING,
            DROPOUT_DOOR => DEFZONE_DOOR,
            _ => 0,
        };
        let zone_idx = backend.find_zone_by_pos(0x18, index, defzone_id, true);
        if let Ok(z_u) = usize::try_from(zone_idx) {
            if let Some(zone) = state.deform_zones.get_mut(z_u) {
                backend.init_dropout_with_frame(drop_id, zone.frame);
                zone.flags |= DEFZONEF_HIDDEN;
                zone.on = false;
                zone.updated = true;
            }
        }
    }
    backend.add_temporary_actor(drop_id);
    backend.cutscene_attach_actor(drop_id, &rec.name);
    backend.cutscene_set_actor_record(drop_id, false);
    true
}

/// Playback state updated by `C_car::PlayStep` (`C_car.cpp:4835-4872`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarPlayStepState {
    pub record_pos: [f32; 3],
    pub velocity: [f32; 3],
    pub model_pos: [f32; 3],
    pub pos: [f32; 3],
    pub record_state: u32,
    pub record_broken_wheels: u32,
}

/// Frame/scene callbacks for `C_car::PlayStep` and `C_car::PlaceAtTime`.
pub trait CarPlayStepBackend {
    fn set_frame_pos(&mut self, pos: [f32; 3]);
    fn set_frame_rot(&mut self, rot: [f32; 4]);
    fn frame_world_pos(&self) -> [f32; 3];
    fn set_frame_sector_pos(&mut self, world_pos: [f32; 3]);
    fn update_frame(&mut self);
}

/// RVA 0x2c3e0, VA 0x42c3e0 (`C_car::PlayStep`,
/// mafia-re `game/vehicles/C_car.cpp:4835-4872`).
/// Interpolates position (linear) and rotation (`Slerp`) between `cur` and
/// `next` at `cutscene_scaled_time`, computes velocity from `delta_time_ms`,
/// updates sector placement and frame transforms, and latches `record_state`
/// and `record_broken_wheels`.
pub fn car_play_step(
    track: &CarRecordTrack,
    state: &mut CarPlayStepState,
    cutscene_scaled_time: i32,
    delta_time_ms: i32,
    backend: &mut impl CarPlayStepBackend,
) -> bool {
    let rec = match track.records.get(track.cur_index) {
        Some(r) => r,
        None => return false,
    };
    let next_idx = if track.cur_index + 1 < track.records.len() {
        track.cur_index + 1
    } else {
        track.cur_index
    };
    let next = &track.records[next_idx];
    if cutscene_scaled_time <= rec.time {
        backend.set_frame_pos(rec.pos);
        backend.set_frame_rot(rec.rot);
    } else if next_idx != track.cur_index && cutscene_scaled_time <= next.time {
        let span = (next.time.wrapping_sub(rec.time)) as f32;
        let f = if span != 0.0 {
            (cutscene_scaled_time.wrapping_sub(rec.time)) as f32 / span
        } else {
            0.0
        };
        let pos = vec3_add(vec3_scale(rec.pos, 1.0 - f), vec3_scale(next.pos, f));
        if delta_time_ms > 0 {
            let dt_s = delta_time_ms as f32 * 0.001;
            state.velocity = vec3_scale(vec3_sub(pos, state.record_pos), 1.0 / dt_s);
        } else {
            state.velocity = [0.0; 3];
        }
        state.record_pos = pos;
        backend.set_frame_pos(pos);
        let rot = quat_slerp_short(rec.rot, next.rot, f);
        backend.set_frame_rot(rot);
    } else {
        backend.set_frame_pos(next.pos);
        backend.set_frame_rot(next.rot);
    }
    let wp = backend.frame_world_pos();
    backend.set_frame_sector_pos(wp);
    backend.update_frame();
    let updated_wp = backend.frame_world_pos();
    state.model_pos = updated_wp;
    state.pos = updated_wp;
    state.record_state = rec.state;
    state.record_broken_wheels = rec.broken_wheels;
    true
}

/// RVA 0x2c7b0, VA 0x42c7b0 (`C_car::AddToCutscene`,
/// mafia-re `game/vehicles/C_car.cpp:4876-4880`).
/// Registers `actor_id` with the cutscene recorder using the native record
/// sizes (`CAR_REC_SIZE_PLAIN = 0x2c`, `sizeof(S_car_record) = 0x38`, `0x38`).
pub fn car_add_to_cutscene(
    actor_id: u32,
    add_actor: impl FnOnce(u32, usize, usize, usize),
) -> bool {
    add_actor(
        actor_id,
        CAR_REC_SIZE_PLAIN,
        CAR_REC_SIZE_PART,
        CAR_REC_SIZE_PART,
    );
    true
}

fn car_record_bracket(records: &[CarRecordEntry], last_key_time: i32, time: i32) -> (usize, usize) {
    let mut prev = 0usize;
    for (i, rec) in records.iter().enumerate() {
        if rec.time > last_key_time {
            break;
        }
        if rec.time <= time {
            prev = i;
        }
        if rec.time >= last_key_time {
            break;
        }
    }
    let next = if records[prev].time < last_key_time && prev + 1 < records.len() {
        prev + 1
    } else {
        prev
    };
    (prev, next)
}

/// RVA 0x2c7d0, VA 0x42c7d0 (`C_car::PlaceAtTime`,
/// mafia-re `game/vehicles/C_car.cpp:4885-4925`).
/// Walks the car's record track up to `last_key_time`, brackets `time`, places
/// and slerps the frame (using `cutscene_scaled_time` for the interpolation
/// fraction exactly as original `Game.exe` does), and refreshes its sector.
pub fn car_place_at_time(
    track: Option<&CarRecordTrack>,
    time: i32,
    cutscene_scaled_time: i32,
    backend: &mut impl CarPlayStepBackend,
) -> bool {
    let track = match track {
        Some(t) if !t.records.is_empty() => t,
        _ => return true,
    };
    let (prev_idx, next_idx) = car_record_bracket(&track.records, track.last_key_time, time);
    let prev = &track.records[prev_idx];
    let next = &track.records[next_idx];
    if time <= prev.time {
        backend.set_frame_pos(prev.pos);
        backend.set_frame_rot(prev.rot);
    } else if next_idx != prev_idx && time <= next.time {
        let span = (next.time.wrapping_sub(prev.time)) as f32;
        let f = if span != 0.0 {
            (cutscene_scaled_time.wrapping_sub(prev.time)) as f32 / span
        } else {
            0.0
        };
        let pos = vec3_add(vec3_scale(prev.pos, 1.0 - f), vec3_scale(next.pos, f));
        backend.set_frame_pos(pos);
        let rot = quat_slerp_short(prev.rot, next.rot, f);
        backend.set_frame_rot(rot);
    } else {
        backend.set_frame_pos(next.pos);
        backend.set_frame_rot(next.rot);
    }
    let wp = backend.frame_world_pos();
    backend.set_frame_sector_pos(wp);
    backend.update_frame();
    true
}

/// RVA 0x2cad0, VA 0x42cad0 (`C_car::GetRecordPos`,
/// mafia-re `game/vehicles/C_car.cpp:4929-4955`).
/// Returns the interpolated recorded position at `time`, or `[0.0, 0.0, 0.0]`
/// when the track has no records.
pub fn car_get_record_pos(track: &CarRecordTrack, time: i32) -> [f32; 3] {
    if track.records.is_empty() {
        return [0.0, 0.0, 0.0];
    }
    let (prev_idx, next_idx) = car_record_bracket(&track.records, track.last_key_time, time);
    let prev = &track.records[prev_idx];
    let next = &track.records[next_idx];
    if time <= prev.time {
        return prev.pos;
    }
    if next_idx != prev_idx && time <= next.time {
        let len = (next.time.wrapping_sub(prev.time)) as f32;
        if len != 0.0 {
            let f = (time.wrapping_sub(prev.time)) as f32 / len;
            return vec3_add(prev.pos, vec3_scale(vec3_sub(next.pos, prev.pos), f));
        }
        return prev.pos;
    }
    next.pos
}

/// RVA 0xcb130, VA 0x4cb130 (`C_Vehicle::SetPower`,
/// mafia-re 113b5b6 `game/vehicles/C_Vehicle.cpp:130-134`).
/// Already ported in the frozen ledger as
/// `vehicle_controls::VehicleControlState::set_power`, so this spelling
/// carries no new function credit: same native, second host spelling.
/// STUB: engine `power` input with a second flag. The dynamics owner stays
/// outside this contract, so the boundary is explicit.
pub fn vehicle_set_power_unsupported(
    _power: f32,
    _unknown: bool,
) -> Result<(), VehicleSmallStubError> {
    Err(VehicleSmallStubError::Unsupported {
        entry: VEHICLE_SET_POWER_ENTRY,
    })
}

/// RVA 0xcb2d0, VA 0x4cb2d0 (`C_Vehicle::SetBrake`,
/// mafia-re 113b5b6 `game/vehicles/C_Vehicle.cpp:136-140`).
/// Already ported in the frozen ledger as
/// `vehicle_controls::VehicleControlState::set_brake`, so this spelling
/// carries no new function credit: same native, second host spelling.
/// STUB: `brake` input. The dynamics owner stays outside this contract, so
/// the boundary is explicit.
pub fn vehicle_set_brake_unsupported(_brake: f32) -> Result<(), VehicleSmallStubError> {
    Err(VehicleSmallStubError::Unsupported {
        entry: VEHICLE_SET_BRAKE_ENTRY,
    })
}

/// RVA 0x1dc30, VA 0x41dc30 (`C_car::GetSeatProperty`,
/// mafia-re 113b5b6 `game/vehicles/C_car.cpp:690-695`).
/// Already ported in the frozen ledger as `car_effects::car_get_seat_property`,
/// so this spelling carries no new function credit: same native, second host
/// spelling.
/// STUB: reads the four seat-property flags of `seat`. The seat-vector owner
/// stays outside this contract, so no flag is staged and the boundary is
/// explicit; the native `bool` answer is preserved in the return type.
pub fn car_get_seat_property_unsupported(_seat: i32) -> Result<bool, VehicleSmallStubError> {
    Err(VehicleSmallStubError::Unsupported {
        entry: CAR_GET_SEAT_PROPERTY_ENTRY,
    })
}

/// RVA 0x1c550, VA 0x41c550 (`C_car::GetPlacementFromTCK`,
/// mafia-re 113b5b6 `game/vehicles/C_car.cpp:697-702`).
/// Already ported in the frozen ledger as `car_effects::car_get_placement_from_tck`,
/// so this spelling carries no new function credit: same native, second host
/// spelling.
/// STUB: seat-animation start placement for `seat`/`anim`. The
/// frame/seat owners stay outside this contract, so no position is staged
/// and the boundary is explicit; the native `bool` answer is preserved in
/// the return type.
pub fn car_get_placement_from_tck_unsupported(
    _seat: i32,
    _anim: i32,
) -> Result<bool, VehicleSmallStubError> {
    Err(VehicleSmallStubError::Unsupported {
        entry: CAR_GET_PLACEMENT_FROM_TCK_ENTRY,
    })
}

/// RVA 0x29580, VA 0x429580 (`C_car::SetEnterProtect`,
/// mafia-re 113b5b6 `game/vehicles/C_car.cpp:424-429`).
/// STUB: keeps the humans from getting in or out. The enter-protect/actor
/// owners stay outside this contract, so the boundary is explicit.
pub fn car_set_enter_protect_unsupported(_protect: bool) -> Result<(), VehicleSmallStubError> {
    Err(VehicleSmallStubError::Unsupported {
        entry: CAR_SET_ENTER_PROTECT_ENTRY,
    })
}

/// RVA 0xce960, VA 0x4ce960 (`C_Vehicle::CalmVehicle`,
/// mafia-re 113b5b6 `game/vehicles/C_Vehicle.cpp:260-264`).
/// STUB: settles the vehicle at game start. The dynamics owner stays outside
/// this contract, so the boundary is explicit.
pub fn vehicle_calm_vehicle_unsupported(_time: u32) -> Result<(), VehicleSmallStubError> {
    Err(VehicleSmallStubError::Unsupported {
        entry: VEHICLE_CALM_VEHICLE_ENTRY,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rva_7b1f0_get_num_seats_returns_count() {
        // RVA 0x7b1f0: seats.size() as int.
        assert_eq!(vehicle_get_num_seats(0), 0);
        assert_eq!(vehicle_get_num_seats(4), 4);
    }

    #[test]
    fn rva_7b220_set_indicator_auto_toggles_only_auto_bit() {
        // RVA 0x7b220: other bits preserved, no wake modelled.
        assert_eq!(vehicle_set_indicator_auto(0, true), VLIGHT_INDICATOR_AUTO);
        assert_eq!(
            vehicle_set_indicator_auto(VLIGHT_INDICATOR_AUTO | VLIGHT_LIGHT, false),
            VLIGHT_LIGHT
        );
    }

    #[test]
    fn rva_7b250_set_light_toggles_light_bit_and_wakes() {
        // RVA 0x7b250: always wakes.
        assert_eq!(vehicle_set_light(0, true), (VLIGHT_LIGHT, true));
        assert_eq!(vehicle_set_light(VLIGHT_LIGHT, false), (0, true));
        assert_eq!(
            vehicle_set_light(VLIGHT_MAIN, true),
            (VLIGHT_MAIN | VLIGHT_LIGHT, true)
        );
    }

    #[test]
    fn rva_7b280_set_indicator_l_respects_auto_and_wakes_on_enable() {
        // RVA 0x7b280: AUTO blocks; wake only when switching on.
        assert_eq!(
            vehicle_set_indicator_l(VLIGHT_INDICATOR_AUTO, true),
            (VLIGHT_INDICATOR_AUTO, false)
        );
        assert_eq!(vehicle_set_indicator_l(0, true), (VLIGHT_INDICATOR_L, true));
        assert_eq!(
            vehicle_set_indicator_l(VLIGHT_INDICATOR_L, false),
            (0, false)
        );
    }

    #[test]
    fn rva_7b2c0_set_indicator_r_respects_auto_and_wakes_on_enable() {
        // RVA 0x7b2c0: mirror of the L branch.
        assert_eq!(
            vehicle_set_indicator_r(VLIGHT_INDICATOR_AUTO, true),
            (VLIGHT_INDICATOR_AUTO, false)
        );
        assert_eq!(vehicle_set_indicator_r(0, true), (VLIGHT_INDICATOR_R, true));
        assert_eq!(
            vehicle_set_indicator_r(VLIGHT_INDICATOR_R, false),
            (0, false)
        );
    }

    #[test]
    fn rva_7b300_set_main_lights_toggles_main_bit_and_wakes() {
        // RVA 0x7b300: always wakes.
        assert_eq!(vehicle_set_main_lights(0, true), (VLIGHT_MAIN, true));
        assert_eq!(vehicle_set_main_lights(VLIGHT_MAIN, false), (0, true));
    }

    #[test]
    fn rva_7b340_set_projectors_masks_field_and_wakes() {
        // RVA 0x7b340: field replace with masked input, always wakes.
        assert_eq!(
            vehicle_set_projectors(0, 0xffff_ffff),
            (VLIGHT_PROJECTORS, true)
        );
        assert_eq!(
            vehicle_set_projectors(VLIGHT_PROJECTORS | VLIGHT_LIGHT, 0),
            (VLIGHT_LIGHT, true)
        );
    }

    #[test]
    fn rva_7b380_get_projectors_returns_masked_field() {
        // RVA 0x7b380: lights & VLIGHT_PROJECTORS.
        assert_eq!(vehicle_get_projectors(0), 0);
        assert_eq!(
            vehicle_get_projectors(VLIGHT_PROJECTORS | VLIGHT_LIGHT),
            VLIGHT_PROJECTORS
        );
    }

    #[test]
    fn rva_7b390_get_num_wheels_returns_store() {
        // RVA 0x7b390: plain member read.
        assert_eq!(vehicle_get_num_wheels(4), 4);
        assert_eq!(vehicle_get_num_wheels(0), 0);
    }

    #[test]
    fn rva_7b3a0_set_tank_hit_count_writes_both_words() {
        // RVA 0x7b3a0: tank_hits_left = tank_hit_count = count.
        let mut hits = CarTankHits::default();
        car_set_tank_hit_count(&mut hits, 3);
        assert_eq!(hits, CarTankHits { left: 3, count: 3 });
        car_set_tank_hit_count(&mut hits, -1);
        assert_eq!(
            hits,
            CarTankHits {
                left: -1,
                count: -1
            }
        );
    }

    #[test]
    fn rva_7b3c0_set_must_steal_stores_flag() {
        // RVA 0x7b3c0: plain bool store.
        let mut flag = false;
        car_set_must_steal(&mut flag, true);
        assert!(flag);
        car_set_must_steal(&mut flag, false);
        assert!(!flag);
    }

    #[test]
    fn rva_7b3d0_set_destroy_motor_stores_flag() {
        // RVA 0x7b3d0: plain bool store.
        let mut flag = false;
        car_set_destroy_motor(&mut flag, true);
        assert!(flag);
        car_set_destroy_motor(&mut flag, false);
        assert!(!flag);
    }

    #[test]
    fn rva_7b400_set_show_damage_stores_flag() {
        // RVA 0x7b400: plain bool store.
        let mut flag = true;
        car_set_show_damage(&mut flag, false);
        assert!(!flag);
    }

    #[test]
    fn rva_7b490_set_unbreakable_stores_raw_flags() {
        // RVA 0x7b490: raw uint store, CARF_UNBREAKABLE = 0x4000.
        let mut flags = 0u32;
        car_set_unbreakable(&mut flags, 0x4000);
        assert_eq!(flags, 0x4000);
        car_set_unbreakable(&mut flags, 0);
        assert_eq!(flags, 0);
    }

    #[test]
    fn rva_7b4a0_set_record_playing_stores_global() {
        // RVA 0x7b4a0: global record_playing store.
        let mut flag = false;
        car_set_record_playing(&mut flag, true);
        assert!(flag);
        car_set_record_playing(&mut flag, false);
        assert!(!flag);
    }

    #[test]
    fn rva_7b0e0_get_special_dynamic_colls_reads_flag() {
        // RVA 0x7b0e0: plain member read at 0x1faa.
        assert!(vehicle_get_special_dynamic_colls(true));
        assert!(!vehicle_get_special_dynamic_colls(false));
    }

    #[test]
    fn rva_7b100_set_velocity_stores_vector_speed_and_wakes() {
        // RVA 0x7b100: velocity store + speed = magnitude + wake edge.
        let (velocity, speed, wake) = vehicle_set_velocity([3.0, 4.0, 0.0]);
        assert_eq!(velocity, [3.0, 4.0, 0.0]);
        assert_eq!(speed, 5.0);
        assert!(wake);
        let (_, speed, _) = vehicle_set_velocity([0.0, 0.0, 0.0]);
        assert_eq!(speed, 0.0);
    }

    #[test]
    fn rva_7b1b0_set_angular_velocity_stores_and_wakes() {
        // RVA 0x7b1b0: angular velocity store + wake edge.
        let (stored, wake) = vehicle_set_angular_velocity([1.0, -2.0, 0.5]);
        assert_eq!(stored, [1.0, -2.0, 0.5]);
        assert!(wake);
    }

    #[test]
    fn rva_7b3f0_get_model_name_trims_at_nul() {
        // RVA 0x7b3f0: char * return without trailing fill.
        let mut field = [0x41u8; 32];
        field[4] = 0;
        assert_eq!(car_get_model_name(&field), b"AAAA".as_slice());
        let full = [0x42u8; 8];
        assert_eq!(car_get_model_name(&full), full.as_slice());
        assert!(car_get_model_name(&[]).is_empty());
    }

    #[test]
    fn rva_7b410_lock_counts_up_and_down() {
        // RVA 0x7b410: locks++/locks-- with no saturation.
        assert_eq!(car_lock(0, true), 1);
        assert_eq!(car_lock(1, false), 0);
        assert_eq!(car_lock(i32::MAX, true), i32::MIN);
    }

    #[test]
    fn rva_7b440_set_temporary_stores_flag() {
        // RVA 0x7b440: plain bool store.
        let mut flag = false;
        car_set_temporary(&mut flag, true);
        assert!(flag);
        car_set_temporary(&mut flag, false);
        assert!(!flag);
    }

    #[test]
    fn rva_7b450_set_show_energy_returns_old() {
        // RVA 0x7b450: old value returned, new value stored.
        let mut slot = 0;
        assert_eq!(car_set_show_energy(&mut slot, 1), 0);
        assert_eq!(slot, 1);
        assert_eq!(car_set_show_energy(&mut slot, 5), 1);
        assert_eq!(slot, 5);
    }

    #[test]
    fn rva_7b470_set_unknown_217c_stores_flag() {
        // RVA 0x7b470: plain bool store.
        let mut flag = false;
        car_set_unknown_217c(&mut flag, true);
        assert!(flag);
        car_set_unknown_217c(&mut flag, false);
        assert!(!flag);
    }

    #[test]
    fn rva_7b480_set_axis_stores_word() {
        // RVA 0x7b480: plain int store (CAR_SETAXIS sets 1).
        let mut axis = 0;
        car_set_axis(&mut axis, 1);
        assert_eq!(axis, 1);
        car_set_axis(&mut axis, -1);
        assert_eq!(axis, -1);
    }

    #[test]
    fn rva_7b4b0_set_dynamic_colls_off_negates_and_keeps_second() {
        // RVA 0x7b4b0: SetDynamicCollsOn(!off, GetUnknown1fac()).
        assert_eq!(car_set_dynamic_colls_off(true, true), (false, true));
        assert_eq!(car_set_dynamic_colls_off(false, false), (true, false));
        assert_eq!(car_set_dynamic_colls_off(true, false), (false, false));
    }

    #[test]
    fn rva_a9bf0_get_engine_on_reads_flag() {
        // RVA 0xa9bf0: plain member read.
        assert!(vehicle_get_engine_on(true));
        assert!(!vehicle_get_engine_on(false));
    }

    #[test]
    fn rva_a9c00_set_auto_gearing_stores_flag() {
        // RVA 0xa9c00: plain bool store.
        let mut flag = false;
        vehicle_set_auto_gearing(&mut flag, true);
        assert!(flag);
        vehicle_set_auto_gearing(&mut flag, false);
        assert!(!flag);
    }

    #[test]
    fn rva_a9c10_set_horn_stores_flag() {
        // RVA 0xa9c10: plain bool store.
        let mut flag = false;
        vehicle_set_horn(&mut flag, true);
        assert!(flag);
        vehicle_set_horn(&mut flag, false);
        assert!(!flag);
    }

    #[test]
    fn rva_a9c20_get_siren_reads_flag() {
        // RVA 0xa9c20: plain member read.
        assert!(vehicle_get_siren(true));
        assert!(!vehicle_get_siren(false));
    }

    #[test]
    fn rva_a9c30_get_velocity_ref_returns_stored_vector() {
        // RVA 0xa9c30: const S_vector & return of the stored velocity.
        let velocity = [1.0f32, -2.0, 0.5];
        assert_eq!(vehicle_velocity_ref(&velocity), &[1.0f32, -2.0, 0.5]);
    }

    #[test]
    fn rva_a9c40_is_unknown_540_flags_any_nonzero_word() {
        // RVA 0xa9c40: true when either word is nonzero, IEEE compare.
        assert!(!vehicle_is_unknown_540(0.0, 0.0));
        assert!(!vehicle_is_unknown_540(-0.0, 0.0));
        assert!(vehicle_is_unknown_540(1.0, 0.0));
        assert!(vehicle_is_unknown_540(0.0, -1.0));
        assert!(vehicle_is_unknown_540(f32::NAN, 0.0));
    }

    #[test]
    fn rva_a9c70_get_unknown_c48_returns_stored_vector() {
        // RVA 0xa9c70: const S_vector & return of the 0xc48 vector.
        let stored = [0.25f32, 0.5, 1.0];
        assert_eq!(vehicle_unknown_c48(&stored), &[0.25f32, 0.5, 1.0]);
    }

    #[test]
    fn rva_a9c80_get_up_returns_stored_vector() {
        // RVA 0xa9c80: const S_vector & return of the up axis.
        let up = [0.0f32, 0.0, 1.0];
        assert_eq!(vehicle_up(&up), &[0.0f32, 0.0, 1.0]);
    }

    #[test]
    fn rva_a9c90_get_wheel_returns_identity_or_none() {
        // RVA 0xa9c90: wheels[i]; out-of-range yields None, never OOB.
        let wheels = [11u32, 22, 33];
        assert_eq!(vehicle_get_wheel(&wheels, 0), Some(11));
        assert_eq!(vehicle_get_wheel(&wheels, 2), Some(33));
        assert_eq!(vehicle_get_wheel(&wheels, 3), None);
        assert_eq!(vehicle_get_wheel(&wheels, -1), None);
        assert_eq!(vehicle_get_wheel(&[], 0), None);
    }

    #[test]
    fn rva_1e9c0_get_levels_count_returns_vector_size() {
        // RVA 0x1e9c0: v_levels.size() as int.
        assert_eq!(car_levels_count(0), 0);
        assert_eq!(car_levels_count(4), 4);
    }

    #[test]
    fn rva_1e9f0_get_actual_level_reads_store() {
        // RVA 0x1e9f0: plain member read.
        assert_eq!(car_actual_level(0), 0);
        assert_eq!(car_actual_level(2), 2);
        assert_eq!(car_actual_level(-1), -1);
    }

    #[test]
    fn rva_1dec0_get_owner_gates_seat_and_occupancy() {
        // RVA 0x1dec0: NULL for bad seats and unoccupied seats.
        let seats = [
            CarSeatSlot {
                occupied: true,
                owner: 0x1234,
            },
            CarSeatSlot {
                occupied: false,
                owner: 0x5678,
            },
        ];
        assert_eq!(car_get_owner(&seats, 0), Some(0x1234));
        assert_eq!(car_get_owner(&seats, 1), None);
        assert_eq!(car_get_owner(&seats, 2), None);
        assert_eq!(car_get_owner(&seats, -1), None);
        assert_eq!(car_get_owner(&[], 0), None);
    }

    #[test]
    fn rva_29770_set_enter_protect1_sets_bit_and_wakes() {
        // RVA 0x29770: bit set/clear plus wake_request = true.
        let mut protect = 0u32;
        let mut wake = false;
        car_set_enter_protect1(&mut protect, &mut wake, 2, true);
        assert_eq!(protect, 0b100);
        assert!(wake);
        car_set_enter_protect1(&mut protect, &mut wake, 0, true);
        assert_eq!(protect, 0b101);
        car_set_enter_protect1(&mut protect, &mut wake, 2, false);
        assert_eq!(protect, 0b001);
        assert!(wake);
    }

    #[test]
    fn rva_297b0_get_car_wheel_coll_copies_collision_bits() {
        // RVA 0x297b0: colls[i] = flags & WHEELF_COLLISION, bounded prefix.
        let flags = [WHEELF_COLLISION, 0, 0x40000000 | WHEELF_COLLISION];
        let mut out = [false; 2];
        car_get_wheel_coll(&flags, &mut out);
        assert_eq!(out, [true, false]);
        let mut empty: [bool; 0] = [];
        car_get_wheel_coll(&flags, &mut empty);
    }

    #[test]
    fn rva_29800_set_car_wheel_coll_writes_collision_bits() {
        // RVA 0x29800: set/clear WHEELF_COLLISION, other bits preserved.
        let mut flags = [0u32, WHEELF_COLLISION | 0x10, 0x20];
        car_set_wheel_coll(&mut flags, &[true, false, true]);
        assert_eq!(flags, [WHEELF_COLLISION, 0x10, 0x20 | WHEELF_COLLISION]);
        let mut untouched = [0x10u32];
        car_set_wheel_coll(&mut untouched, &[]);
        assert_eq!(untouched, [0x10]);
    }

    #[test]
    fn rva_29dd0_get_actor_speed_copies_velocity() {
        // RVA 0x29dd0: speed = velocity.
        assert_eq!(car_get_actor_speed([1.0, 2.0, 3.0]), [1.0, 2.0, 3.0]);
        assert_eq!(car_get_actor_speed([0.0, 0.0, 0.0]), [0.0, 0.0, 0.0]);
    }

    #[test]
    fn rva_29e50_parked_duration_wraps_like_unsigned_sub() {
        // RVA 0x29e50: GetGameTime() - parking_time, 32-bit wrapping.
        assert_eq!(car_parked_duration(1000, 400), 600);
        assert_eq!(car_parked_duration(400, 400), 0);
        assert_eq!(car_parked_duration(0, 1), u32::MAX);
    }

    #[test]
    fn rva_2bb90_set_force_feedback_stores_five_scales() {
        // RVA 0x2bb90: five static float stores in argument order.
        let mut scales = CarForceFeedbackScales::default();
        car_set_force_feedback(&mut scales, 1.0, 2.0, 3.0, 4.0, 5.0);
        assert_eq!(
            scales,
            CarForceFeedbackScales {
                volume: 1.0,
                tire_grip: 2.0,
                collisions: 3.0,
                suspension: 4.0,
                revs: 5.0,
            }
        );
    }

    #[test]
    fn rva_ef0d0_set_sound_volume_stores_value() {
        // C_Vehicle::SetSoundVolume GAME RVA 0xef0d0 (VA 0x4ef0d0).
        let mut slot = 1.0f32;
        vehicle_set_sound_volume(&mut slot, 0.5);
        assert_eq!(slot, 0.5);
        vehicle_set_sound_volume(&mut slot, 0.0);
        assert_eq!(slot, 0.0);
    }

    #[test]
    fn set_power_second_spelling_reports_unsupported() {
        // C_Vehicle::SetPower GAME RVA 0xcb130 (VA 0x4cb130; ledger-duplicate).
        assert_eq!(VEHICLE_SET_POWER_ENTRY, 0x4cb130);
        assert_eq!(
            vehicle_set_power_unsupported(1.0, false),
            Err(VehicleSmallStubError::Unsupported { entry: 0x4cb130 })
        );
    }

    #[test]
    fn set_brake_second_spelling_reports_unsupported() {
        // C_Vehicle::SetBrake GAME RVA 0xcb2d0 (VA 0x4cb2d0; ledger-duplicate).
        assert_eq!(VEHICLE_SET_BRAKE_ENTRY, 0x4cb2d0);
        assert_eq!(
            vehicle_set_brake_unsupported(0.5),
            Err(VehicleSmallStubError::Unsupported { entry: 0x4cb2d0 })
        );
    }

    #[test]
    fn get_seat_property_second_spelling_reports_unsupported() {
        // C_car::GetSeatProperty GAME RVA 0x1dc30 (VA 0x41dc30; ledger-duplicate).
        assert_eq!(CAR_GET_SEAT_PROPERTY_ENTRY, 0x41dc30);
        assert_eq!(
            car_get_seat_property_unsupported(1),
            Err(VehicleSmallStubError::Unsupported { entry: 0x41dc30 })
        );
    }

    #[test]
    fn get_placement_from_tck_second_spelling_reports_unsupported() {
        // C_car::GetPlacementFromTCK GAME RVA 0x1c550 (VA 0x41c550; ledger-duplicate).
        assert_eq!(CAR_GET_PLACEMENT_FROM_TCK_ENTRY, 0x41c550);
        assert_eq!(
            car_get_placement_from_tck_unsupported(0, 0),
            Err(VehicleSmallStubError::Unsupported { entry: 0x41c550 })
        );
    }

    #[test]
    fn rva_29580_set_enter_protect_reports_unsupported() {
        // C_car::SetEnterProtect GAME RVA 0x29580 (VA 0x429580).
        assert_eq!(CAR_SET_ENTER_PROTECT_ENTRY, 0x429580);
        assert_eq!(
            car_set_enter_protect_unsupported(true),
            Err(VehicleSmallStubError::Unsupported { entry: 0x429580 })
        );
        assert_eq!(
            car_set_enter_protect_unsupported(false),
            Err(VehicleSmallStubError::Unsupported { entry: 0x429580 })
        );
    }

    #[test]
    fn rva_ce960_calm_vehicle_reports_unsupported() {
        // C_Vehicle::CalmVehicle GAME RVA 0xce960 (VA 0x4ce960).
        assert_eq!(VEHICLE_CALM_VEHICLE_ENTRY, 0x4ce960);
        assert_eq!(
            vehicle_calm_vehicle_unsupported(16),
            Err(VehicleSmallStubError::Unsupported { entry: 0x4ce960 })
        );
    }

    fn assert_vec3_near(a: [f32; 3], b: [f32; 3], eps: f32) {
        for i in 0..3 {
            assert!(
                (a[i] - b[i]).abs() <= eps,
                "vec3 mismatch at [{i}]: got {:?}, expected {:?}",
                a,
                b
            );
        }
    }

    #[test]
    fn rva_c31e0_vehicle_deactivate_handles_slaifs_velocities_and_projectors() {
        assert_eq!(VEHICLE_DEACTIVATE_ENTRY, 0x4c31e0);

        #[derive(Default)]
        struct MockDeact {
            frame_on: Vec<(u32, bool)>,
            unlinked: Vec<(u32, Option<u32>, u32)>,
            slaif_ends: Vec<usize>,
            dyn_colls: Vec<(bool, bool)>,
            sound_off_calls: u32,
        }
        impl VehicleDeactivateBackend for MockDeact {
            fn set_frame_on(&mut self, frame: u32, on: bool) {
                self.frame_on.push((frame, on));
            }
            fn link_frame_to(&mut self, frame: u32, parent: Option<u32>, flags: u32) {
                self.unlinked.push((frame, parent, flags));
            }
            fn slaif_end(&mut self, wheel_index: usize) {
                self.slaif_ends.push(wheel_index);
            }
            fn set_dynamic_colls_on(&mut self, on: bool, unknown: bool) {
                self.dyn_colls.push((on, unknown));
            }
            fn sound_off(&mut self) {
                self.sound_off_calls += 1;
            }
        }

        // 90-degree Y rotation matrix: [x, y, z] -> [z, y, -x]
        let rot_y_90 = [
            [0.0, 0.0, -1.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let mut state = VehicleDeactivateState {
            wheels: vec![VehicleDeactivateWheel {
                slaifs: vec![
                    VehicleSlaifState {
                        model_1: 11,
                        model_2: 12,
                        laying: true,
                    },
                    VehicleSlaifState {
                        model_1: 21,
                        model_2: 22,
                        laying: true,
                    },
                ],
            }],
            angular_velocity: [1.0, 2.0, 3.0],
            velocity: [4.0, 5.0, 6.0],
            inv_model_rot_matrix: rot_y_90,
            lamps: vec![
                VehicleLampDeactivate {
                    flags: 0,
                    projector: Some(100),
                    projector_light: Some(101),
                },
                VehicleLampDeactivate {
                    flags: LIGHTF_SPECIAL_PROJECTOR,
                    projector: Some(200),
                    projector_light: Some(201),
                },
            ],
            light_projectors: vec![VehicleLightProjector {
                projector: 300,
                light: Some(301),
            }],
        };

        let mut backend = MockDeact::default();
        vehicle_deactivate(
            &mut state,
            VEHDEACT_SLAIFS_OFF | VEHDEACT_UNLINK,
            &mut backend,
        );

        assert!(state.wheels[0].slaifs.iter().all(|s| !s.laying));
        assert_eq!(backend.frame_on, vec![(21, false), (11, false)]);
        assert_eq!(backend.slaif_ends, vec![0]);
        assert_vec3_near(state.angular_velocity, [3.0, 2.0, -1.0], 1e-5);
        assert_vec3_near(state.velocity, [6.0, 5.0, -4.0], 1e-5);
        assert_eq!(
            backend.unlinked,
            vec![
                (21, None, 0),
                (22, None, 0),
                (11, None, 0),
                (12, None, 0),
                (100, None, 0),
                (101, None, 0),
                (300, None, 0),
                (301, None, 0),
            ]
        );
        assert_eq!(backend.dyn_colls, vec![(false, false)]);
        assert_eq!(backend.sound_off_calls, 1);
    }

    #[test]
    fn rva_cb570_set_steering_linearity_clamps_range() {
        assert_eq!(VEHICLE_SET_STEERING_LINEARITY_ENTRY, 0x4cb570);
        let mut slot = 0.25f32;
        assert!(vehicle_set_steering_linearity(&mut slot, 0.0));
        assert_eq!(slot, 0.0);
        assert!(vehicle_set_steering_linearity(&mut slot, 1.0));
        assert_eq!(slot, 1.0);
        assert!(!vehicle_set_steering_linearity(&mut slot, -0.01));
        assert!(!vehicle_set_steering_linearity(&mut slot, 1.01));
        assert!(!vehicle_set_steering_linearity(&mut slot, f32::NAN));
        assert_eq!(slot, 1.0);
    }

    #[test]
    fn rva_cb6a0_set_speed_limit_adds_half_when_positive() {
        assert_eq!(VEHICLE_SET_SPEED_LIMIT_ENTRY, 0x4cb6a0);
        let mut slot = 0.0f32;
        assert!(vehicle_set_speed_limit(&mut slot, 16.0));
        assert_eq!(slot, 16.5);
        assert!(vehicle_set_speed_limit(&mut slot, 0.0));
        assert_eq!(slot, 0.0);
        assert!(vehicle_set_speed_limit(&mut slot, -5.0));
        assert_eq!(slot, -5.0);
    }

    #[test]
    fn rva_cb780_enable_sounds_silences_only_on_true_to_false() {
        assert_eq!(VEHICLE_ENABLE_SOUNDS_ENTRY, 0x4cb780);
        let mut enabled = false;
        let mut off_calls = 0;
        assert!(!vehicle_enable_sounds(&mut enabled, false, || off_calls += 1));
        assert_eq!(off_calls, 0);
        assert!(!vehicle_enable_sounds(&mut enabled, true, || off_calls += 1));
        assert!(enabled);
        assert_eq!(off_calls, 0);
        assert!(vehicle_enable_sounds(&mut enabled, false, || off_calls += 1));
        assert!(!enabled);
        assert_eq!(off_calls, 1);
    }

    #[test]
    fn rva_cb7e0_external_impuls_updates_linear_angular_and_flags() {
        assert_eq!(VEHICLE_EXTERNAL_IMPULS_ENTRY, 0x4cb7e0);
        let mut state = VehicleImpulseState {
            world_pos: [1.0, 0.0, 0.0],
            mass: 2.0,
            inv_inertia: [0.5, 0.25, 1.0],
            ..VehicleImpulseState::default()
        };
        let mut woke = 0;
        {
            let mut cb = || woke += 1;
            vehicle_external_impuls(
                &mut state,
                [0.0, 4.0, 0.0],
                [3.0, 0.0, 0.0],
                0,
                [1.0, 1.0, 0.5],
                Some(&mut cb),
            );
        }
        assert_vec3_near(state.velocity, [0.0, 2.0, 0.0], 1e-5);
        assert_vec3_near(state.velocity_dir, [0.0, 1.0, 0.0], 1e-5);
        // r = [2,0,0], r x impuls = [0,0,8], inv_inertia[2]=1.0, axis_scale[2]=0.5 => angular_vel = [0,0,-4]
        assert_vec3_near(state.angular_velocity, [0.0, 0.0, -4.0], 1e-5);
        assert!(state.wake_request);
        assert_eq!(woke, 1);

        // Flags bit 0 skips linear, bit 1 skips angular; zero mass does not produce NaN.
        let prev_v = state.velocity;
        let prev_w = state.angular_velocity;
        state.mass = 0.0;
        vehicle_external_impuls(
            &mut state,
            [10.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            3,
            [1.0; 3],
            None,
        );
        assert_eq!(state.velocity, prev_v);
        assert_eq!(state.angular_velocity, prev_w);
        vehicle_external_impuls(
            &mut state,
            [10.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            2,
            [1.0; 3],
            None,
        );
        assert!(state.velocity.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn rva_cd640_set_projector_size_scales_matching_lamps_in_reverse() {
        assert_eq!(VEHICLE_SET_PROJECTOR_SIZE_ENTRY, 0x4cd640);
        let mut lamps = vec![
            VehicleProjectorLamp {
                light_type: LIGHTTYPE_INDICATOR_L,
                projector: Some(10),
                scale: [1.0; 3],
            },
            VehicleProjectorLamp {
                light_type: LIGHTTYPE_INDICATOR_R,
                projector: Some(11),
                scale: [1.0; 3],
            },
            VehicleProjectorLamp {
                light_type: LIGHTTYPE_LIGHT_L,
                projector: None,
                scale: [1.0; 3],
            },
            VehicleProjectorLamp {
                light_type: LIGHTTYPE_REAR,
                projector: Some(20),
                scale: [1.0; 3],
            },
            VehicleProjectorLamp {
                light_type: LIGHTTYPE_BRAKE,
                projector: Some(30),
                scale: [1.0; 3],
            },
            VehicleProjectorLamp {
                light_type: LIGHTTYPE_REVERSE,
                projector: Some(40),
                scale: [1.0; 3],
            },
        ];
        let mut calls = Vec::new();
        vehicle_set_projector_size(
            &mut lamps,
            VLIGHT_PROJECTOR_INDICATOR | VLIGHT_PROJECTOR_MAIN | VLIGHT_PROJECTOR_REVERSE,
            [2.0, 3.0, 4.0],
            |id, sz| calls.push((id, sz)),
        );
        assert_eq!(
            calls,
            vec![
                (11, [2.0, 3.0, 4.0]),
                (10, [2.0, 3.0, 4.0]),
                (20, [2.0, 3.0, 4.0]),
                (40, [2.0, 3.0, 4.0]),
            ]
        );
        assert_eq!(lamps[4].scale, [1.0; 3]);
    }

    #[test]
    fn rva_1c680_get_placement_from_tck1_transforms_pos_and_rotates_dir() {
        assert_eq!(CAR_GET_PLACEMENT_FROM_TCK1_ENTRY, 0x41c680);
        let seats = vec![
            CarSeatPlacement {
                occupied: true,
                owner: None,
                place_a: [1.0, 0.0, 0.0],
                place_b: [0.0, 0.0, 1.0],
            },
            CarSeatPlacement {
                occupied: true,
                owner: Some(77),
                place_a: [0.0, 1.0, 0.0],
                place_b: [1.0, 0.0, 0.0],
            },
            CarSeatPlacement {
                occupied: false,
                owner: None,
                place_a: [0.0; 3],
                place_b: [0.0; 3],
            },
        ];
        // 90-degree Y rotation plus translation (10, 20, 30)
        let mat = [
            [0.0, 0.0, -1.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [1.0, 0.0, 0.0, 0.0],
            [10.0, 20.0, 30.0, 1.0],
        ];
        let (pos, dir) = car_get_placement_from_tck1(&seats, mat, 0, true).expect("seat 0 free");
        assert_vec3_near(pos, [10.0, 20.0, 29.0], 1e-5);
        assert_vec3_near(dir, [1.0, 0.0, 0.0], 1e-5);
        assert_eq!(car_get_placement_from_tck1(&seats, mat, 1, true), None);
        assert!(car_get_placement_from_tck1(&seats, mat, 1, false).is_some());
        assert_eq!(car_get_placement_from_tck1(&seats, mat, 2, false), None);
        assert_eq!(car_get_placement_from_tck1(&seats, mat, -1, false), None);
        assert_eq!(car_get_placement_from_tck1(&seats, mat, 9, false), None);
    }

    #[test]
    fn rva_1d810_set_owner_manages_driver_priorities_ff_and_using_objects() {
        assert_eq!(CAR_SET_OWNER_ENTRY, 0x41d810);

        #[derive(Default)]
        struct MockOwnerBackend {
            player: Option<u32>,
            masses: Vec<(usize, f32)>,
            del_objs: Vec<u32>,
            add_objs: Vec<u32>,
            stopped_ff: Vec<i32>,
            act_states: Vec<i32>,
        }
        impl CarSetOwnerBackend for MockOwnerBackend {
            fn player_actor(&self) -> Option<u32> {
                self.player
            }
            fn set_seat_mass(&mut self, seat: usize, mass: f32) {
                self.masses.push((seat, mass));
            }
            fn del_using_object(&mut self, obj_id: u32) {
                self.del_objs.push(obj_id);
            }
            fn add_using_object(&mut self, obj_id: u32) {
                self.add_objs.push(obj_id);
            }
            fn stop_ff_effect(&mut self, effect_id: i32) {
                self.stopped_ff.push(effect_id);
            }
            fn set_act_state(&mut self, state: i32) {
                self.act_states.push(state);
            }
        }

        let mut state = CarSetOwnerState {
            seats: vec![
                CarOwnerSeat {
                    occupied: true,
                    using_object_id: 100,
                    using_object_2_id: 101,
                    ..CarOwnerSeat::default()
                },
                CarOwnerSeat {
                    occupied: true,
                    using_object_id: 200,
                    using_object_2_id: 201,
                    ..CarOwnerSeat::default()
                },
                CarOwnerSeat {
                    occupied: true,
                    using_object_id: 300,
                    using_object_2_id: 301,
                    ..CarOwnerSeat::default()
                },
            ],
            enter_protect: 2,
            ff_impact_force: 9.0,
            ff_tire_gain: 8.0,
            ff_steering_strength: 7.0,
            ff_steer_offset: 6.0,
            engine_snd_1_a_priority: [Some(0), None, None, None, None],
            idle_snd_a_priority: Some(0),
            ff_effects: CarFfEffectIds {
                tires: 1,
                steering: 2,
                impact: 3,
                road: 4,
                engine: 5,
            },
            ..CarSetOwnerState::default()
        };
        let mut backend = MockOwnerBackend {
            player: Some(42),
            ..MockOwnerBackend::default()
        };

        assert!(!car_set_owner(&mut state, Some(42), -1, 80.0, &mut backend));
        assert!(car_set_owner(&mut state, Some(42), 0, 80.0, &mut backend));
        assert!(state.has_driver);
        assert!(state.driven_by_player);
        assert_eq!(state.ff_impact_force, 0.0);
        assert_eq!(
            state.engine_snd_1_a_priority[0],
            Some(CAR_SOUND_PRIORITY_PLAYER)
        );
        assert_eq!(state.idle_snd_a_priority, Some(CAR_SOUND_PRIORITY_PLAYER));
        assert_eq!(state.seats[0].using_action, USING_ACTION_HIJACK_CAR);
        assert_eq!(backend.del_objs, vec![201]);
        // Duplicate occupant rejected
        assert!(!car_set_owner(&mut state, Some(99), 0, 70.0, &mut backend));

        // Removing player driver stops all 5 FF effects in native order and restores seat 1 secondary obj
        state.horn = true;
        state.driver_killed = true;
        assert!(car_set_owner(&mut state, None, 0, 0.0, &mut backend));
        assert!(!state.has_driver);
        assert!(!state.driven_by_player);
        assert!(!state.horn);
        assert!(!state.driver_killed);
        assert_eq!(backend.stopped_ff, vec![1, 2, 4, 3, 5]);
        assert_eq!(state.engine_snd_1_a_priority[0], Some(0));
        assert_eq!(state.seats[0].using_action, USING_ACTION_GET_IN_FRONT);
        assert_eq!(backend.add_objs, vec![201]);

        // Clearing rear seat sets GET_IN_BACK
        assert!(car_set_owner(&mut state, Some(55), 2, 60.0, &mut backend));
        assert!(car_set_owner(&mut state, None, 2, 0.0, &mut backend));
        assert_eq!(state.seats[2].using_action, USING_ACTION_GET_IN_BACK);
    }

    #[test]
    fn rva_1e690_repair_position_uses_fallback_ray_and_lifts_car() {
        assert_eq!(CAR_REPAIR_POSITION_ENTRY, 0x41e690);

        #[derive(Default)]
        struct MockRepair {
            rays: Vec<([f32; 3], [f32; 3])>,
            dir_set: Option<([f32; 3], [f32; 3])>,
            pos_set: Option<[f32; 3]>,
            events: Vec<&'static str>,
        }
        impl CarRepairPositionBackend for MockRepair {
            fn test_line_v(
                &mut self,
                from: [f32; 3],
                ray: [f32; 3],
                _flags: u32,
                _extra: u32,
            ) -> Option<([f32; 3], [f32; 3])> {
                self.rays.push((from, ray));
                if self.rays.len() == 1 {
                    None
                } else {
                    Some(([5.0, 12.0, 7.0], [0.0, 1.0, 0.0]))
                }
            }
            fn model_frame_set_dir1(&mut self, dir: [f32; 3], up: [f32; 3]) {
                self.dir_set = Some((dir, up));
                self.events.push("dir1");
            }
            fn model_frame_set_pos(&mut self, pos: [f32; 3]) {
                self.pos_set = Some(pos);
                self.events.push("pos");
            }
            fn model_frame_update(&mut self) {
                self.events.push("update");
            }
            fn vehicle_deactivate(&mut self, flags: u32) {
                assert_eq!(flags, 0);
                self.events.push("deactivate");
            }
            fn reset(&mut self, new_speed: f32, repair: bool) {
                assert_eq!(new_speed, 0.0);
                assert!(repair);
                self.events.push("reset");
            }
            fn set_engine_on(&mut self, on: bool, immediate: bool) {
                assert!(on && immediate);
                self.events.push("engine");
            }
        }

        let mut state = CarRepairPositionState {
            pos: [1.0, 2.0, 3.0],
            world_pos: [5.0, 4.0, 7.0],
            dir: [0.0, 0.6, 0.8],
        };
        let mut backend = MockRepair::default();
        car_repair_position(&mut state, true, &mut backend);

        assert_eq!(backend.rays.len(), 2);
        assert_vec3_near(backend.rays[0].0, [5.0, 5.0, 7.0], 1e-5);
        assert_vec3_near(backend.rays[0].1, [0.0, -200.0, 0.0], 1e-5);
        assert_vec3_near(backend.rays[1].0, [5.0, 1000.0, 7.0], 1e-5);
        assert_vec3_near(backend.rays[1].1, [0.0, -2000.0, 0.0], 1e-5);
        assert_vec3_near(state.dir, [0.0, 0.0, 1.0], 1e-5);
        assert_vec3_near(backend.pos_set.expect("pos set"), [5.0, 12.3, 7.0], 1e-5);
        assert_eq!(
            backend.events,
            vec!["dir1", "pos", "update", "deactivate", "reset", "engine"]
        );
    }

    #[test]
    fn rva_1ea00_set_actual_level_preserves_energy_and_handles_init_failure() {
        assert_eq!(CAR_SET_ACTUAL_LEVEL_ENTRY, 0x41ea00);

        struct MockLevel {
            init_ok: bool,
            events: Vec<&'static str>,
            last_moment: f32,
        }
        impl CarSetActualLevelBackend for MockLevel {
            fn delete_sounds_from_sectors(&mut self) {
                self.events.push("del_snd");
            }
            fn init_car(&mut self, _level: usize, moment_at_idle: f32, flags: u32) -> bool {
                assert_eq!(flags, INITCARF_SOUNDS);
                self.last_moment = moment_at_idle;
                self.events.push("init");
                self.init_ok
            }
            fn add_sounds_to_sectors(&mut self) {
                self.events.push("add_snd");
            }
        }

        let mut state = CarLevelState {
            levels: vec![
                CarTuningLevel::default(),
                CarTuningLevel {
                    moment_at_idle: 0.0,
                    tuning: CarTuningBlock {
                        car_energy_params: [1.0, 2.0, 3.0],
                        car_absorb_pct: 0.25,
                        car_energy: 500.0,
                        car_energy_taken: true,
                    },
                },
            ],
            actual_level: 0,
            moment_peak: 101.0,
            gear_ratio_first: 3.0,
            mass: 10.0,
            drive_wheel_radius: 0.5,
            tuning: CarTuningBlock {
                car_energy: 77.5,
                ..CarTuningBlock::default()
            },
            first_gear_accel: 0.0,
        };

        let mut fail_backend = MockLevel {
            init_ok: false,
            events: Vec::new(),
            last_moment: 0.0,
        };
        assert!(!car_set_actual_level(&mut state, -1, &mut fail_backend));
        assert!(!car_set_actual_level(&mut state, 5, &mut fail_backend));
        assert!(!car_set_actual_level(&mut state, 1, &mut fail_backend));
        assert_eq!(fail_backend.events, vec!["del_snd", "init", "add_snd"]);
        assert_eq!(state.actual_level, 0);

        let mut ok_backend = MockLevel {
            init_ok: true,
            events: Vec::new(),
            last_moment: 0.0,
        };
        assert!(car_set_actual_level(&mut state, 1, &mut ok_backend));
        assert_eq!(ok_backend.last_moment, 100.0);
        assert_eq!(state.actual_level, 1);
        assert_eq!(state.tuning.car_energy, 77.5);
        assert_eq!(state.tuning.car_absorb_pct, 0.25);
        assert!((state.first_gear_accel - (3.0 * 101.0 / 5.0)).abs() < 1e-4);
    }

    #[test]
    fn rva_1eb00_and_1eca0_init_and_done_ff_effects_match_native_spec() {
        assert_eq!(CAR_INIT_FF_EFFECTS_ENTRY, 0x41eb00);
        assert_eq!(CAR_DONE_FF_EFFECTS_ENTRY, 0x41eca0);

        #[derive(Default)]
        struct MockFf {
            next_id: i32,
            created: Vec<(i32, u32, u32, bool)>,
            conditions: Vec<i32>,
            periodics: Vec<(i32, u32)>,
            gains: Vec<(i32, f32)>,
            deleted: Vec<i32>,
        }
        impl CarFfManagerBackend for MockFf {
            fn create_effect(
                &mut self,
                effect_type: i32,
                _direction: f32,
                duration: u32,
                _gain: f32,
                priority: u32,
                human: bool,
            ) -> i32 {
                self.next_id += 1;
                self.created.push((effect_type, duration, priority, human));
                self.next_id
            }
            fn set_condition(&mut self, id: i32, _c0: FfCondition, _c1: FfCondition) {
                self.conditions.push(id);
            }
            fn set_periodic_force(
                &mut self,
                id: i32,
                _magnitude: f32,
                _offset: f32,
                _invert: u32,
                period: u32,
            ) {
                self.periodics.push((id, period));
            }
            fn set_gain(&mut self, id: i32, gain: f32) {
                self.gains.push((id, gain));
            }
            fn delete_effect(&mut self, id: i32) {
                self.deleted.push(id);
            }
        }

        let mut effects = CarFfEffectIds::default();
        let mut backend = MockFf::default();
        car_init_ff_effects(&mut effects, &mut backend);

        assert_eq!(
            effects,
            CarFfEffectIds {
                tires: 1,
                steering: 2,
                impact: 3,
                road: 4,
                engine: 5,
            }
        );
        assert_eq!(
            backend.created,
            vec![
                (FF_FRICTION, 0, 10, false),
                (FF_SPRING, 0, 300, false),
                (FF_SQUARE, 300_000, 201, false),
                (FF_SINE, 0, 200, false),
                (FF_SINE, 0, 0, false),
            ]
        );
        assert_eq!(backend.conditions, vec![1, 2]);
        assert_eq!(
            backend.periodics,
            vec![(3, 90_000), (4, 100_000), (5, 140_000)]
        );
        assert_eq!(backend.gains, vec![(3, 0.0), (4, 0.0), (5, 0.0)]);

        car_done_ff_effects(&effects, &mut backend);
        assert_eq!(backend.deleted, vec![1, 2, 3, 4, 5]);
    }

    #[test]
    fn rva_21d60_car_explosion_spawns_wreck_ejects_occupants_and_handles_net_direct() {
        assert_eq!(CAR_EXPLOSION_ENTRY, 0x421d60);

        #[derive(Default)]
        struct MockExplosion {
            score_on: bool,
            score: i32,
            wreck_to_spawn: Option<u32>,
            cam_car: Option<u32>,
            impulses: usize,
            dropped_wheels: Vec<usize>,
            deformed_glass: Vec<usize>,
            dropped_zones: Vec<usize>,
            thrown: Vec<(u32, u32)>,
            do_rici: Vec<u32>,
            engine_off: bool,
        }
        impl CarExplosionBackend for MockExplosion {
            fn new_explosion(
                &mut self,
                _actor_id: u32,
                _pos: [f32; 3],
                range: f32,
                power: f32,
                _push_bodies: bool,
                sound_id: i32,
            ) {
                assert_eq!(range, CAR_EXPLOSION_RANGE);
                assert_eq!(power, CAR_EXPLOSION_POWER);
                assert_eq!(sound_id, CAR_EXPLOSION_SOUND);
            }
            fn is_score_on(&self) -> bool {
                self.score_on
            }
            fn get_score(&self) -> i32 {
                self.score
            }
            fn set_score(&mut self, score: i32) {
                self.score = score;
            }
            fn external_impuls(
                &mut self,
                _impuls: [f32; 3],
                _pos: [f32; 3],
                _flags: u32,
                _axis_scale: [f32; 3],
            ) {
                self.impulses += 1;
            }
            fn generate_debris(&mut self, _pos: [f32; 3], count: i32, _a: f32, _b: f32, _s: f32) {
                assert_eq!(count, 30);
            }
            fn spawn_wreck(
                &mut self,
                _model_name: &str,
                init_flags: u32,
                _vel: [f32; 3],
                _ang: [f32; 3],
            ) -> Option<u32> {
                assert_eq!(init_flags, VEHINITF_NO_SLAIFS | VEHINITF_NO_RUNNING_GEAR);
                self.wreck_to_spawn
            }
            fn shadow_car_on(&mut self, _on: bool) {}
            fn drop_out_wheel(&mut self, wheel_index: usize, _dir: [f32; 3]) {
                self.dropped_wheels.push(wheel_index);
            }
            fn deform_glass(&mut self, zone_index: usize, _impulse: [f32; 3]) {
                self.deformed_glass.push(zone_index);
            }
            fn drop_out_deform_zone(&mut self, zone_index: usize, _dir: [f32; 3]) {
                self.dropped_zones.push(zone_index);
            }
            fn sound_off(&mut self) {}
            fn deactivate_car(&mut self, _flags: u32) {}
            fn camera_car(&self) -> Option<u32> {
                self.cam_car
            }
            fn camera_set_car(&mut self, car_id: u32) {
                self.cam_car = Some(car_id);
            }
            fn hide_and_update_model_frame(&mut self) {}
            fn add_do_rici_actor(&mut self, wreck_id: u32) {
                self.do_rici.push(wreck_id);
            }
            fn throw_human_in_air(&mut self, human_id: u32, source_car_id: u32) {
                self.thrown.push((human_id, source_car_id));
            }
            fn set_engine_on(&mut self, on: bool, immediate: bool) {
                if !on && immediate {
                    self.engine_off = true;
                }
            }
        }

        let mut state = CarExplosionState {
            car_actor_id: 10,
            world_pos: [0.0, 0.0, 0.0],
            lights: VLIGHT_MAIN | VLIGHT_LIGHT | VLIGHT_PROJECTOR_MAIN,
            mass: 1200.0,
            model_name: "bolt.4ds".into(),
            car_energy: 50.0,
            motor_energy: 50.0,
            gearbox_energy: 50.0,
            sounds_on: true,
            sounds_enabled: true,
            explosion_pending: true,
            wheels: vec![
                CarExplosionWheel {
                    flags: 0,
                    world_pos: [1.0, 0.0, 1.0],
                },
                CarExplosionWheel {
                    flags: WHEELF_DROPPED_OUT,
                    world_pos: [-1.0, 0.0, 1.0],
                },
            ],
            deform_zones: vec![
                CarExplosionDeformZone {
                    zone_type: DEFZONE_GLASS,
                    flags: 0,
                    world_pos: [0.0, 1.0, 1.0],
                    energy: 10.0,
                },
                CarExplosionDeformZone {
                    zone_type: DEFZONE_DOOR,
                    flags: 0,
                    world_pos: [1.0, 0.5, 0.0],
                    energy: 20.0,
                },
            ],
            seat_owners: vec![
                Some((101, ACTOR_PLAYER)),
                Some((102, 999)),
                Some((103, ACTOR_ENTITY)),
            ],
            ..CarExplosionState::default()
        };
        let mut backend = MockExplosion {
            score_on: true,
            score: 250,
            wreck_to_spawn: Some(99),
            cam_car: Some(10),
            ..MockExplosion::default()
        };

        assert!(car_explosion(&mut state, 0, &mut backend));
        assert_eq!(state.lights, VLIGHT_PROJECTOR_MAIN);
        assert_eq!(backend.score, 350);
        assert_eq!(backend.impulses, 1);
        assert_eq!(backend.dropped_wheels, vec![0]);
        assert_eq!(backend.deformed_glass, vec![0]);
        assert_eq!(backend.dropped_zones, vec![1]);
        assert_eq!(backend.cam_car, Some(99));
        assert!(state.replaced_by_wreck);
        assert!(state.dead);
        assert!(!state.explosion_pending);
        assert!(backend.engine_off);
        assert_eq!(backend.do_rici, vec![99]);
        assert_eq!(backend.thrown, vec![(103, 99), (101, 99)]);

        // Net-direct suppresses impulse/dropouts and fallback uses car_actor_id when wreck fails.
        let mut net_state = CarExplosionState {
            car_actor_id: 20,
            net_direct: true,
            seat_owners: vec![Some((201, ACTOR_PLAYER))],
            ..CarExplosionState::default()
        };
        let mut net_backend = MockExplosion::default();
        assert!(car_explosion(&mut net_state, 0, &mut net_backend));
        assert_eq!(net_backend.impulses, 0);
        assert_eq!(net_backend.thrown, vec![(201, 20)]);
    }

    #[test]
    fn rva_22ad0_deactivate_car_clears_seats_locks_and_daytime_traffic_projectors() {
        assert_eq!(CAR_DEACTIVATE_CAR_ENTRY, 0x422ad0);

        #[derive(Default)]
        struct MockDeactCar {
            night: bool,
            sound_offs: u32,
            del_objs: Vec<u32>,
            shadow_off: bool,
            deact_flags: Option<u32>,
            woke: u32,
        }
        impl CarDeactivateBackend for MockDeactCar {
            fn sound_off(&mut self) {
                self.sound_offs += 1;
            }
            fn del_using_object(&mut self, obj_id: u32) {
                self.del_objs.push(obj_id);
            }
            fn shadow_car_on(&mut self, on: bool) {
                if !on {
                    self.shadow_off = true;
                }
            }
            fn vehicle_deactivate(&mut self, flags: u32) {
                self.deact_flags = Some(flags);
            }
            fn is_night_mission(&self) -> bool {
                self.night
            }
            fn wake_up(&mut self) {
                self.woke += 1;
            }
        }

        let mut state = CarDeactivateState {
            sounds_enabled: true,
            seat_objects: 3,
            seats: vec![
                CarDeactivateSeat {
                    occupied: true,
                    using_object_id: 10,
                    using_object_2_id: 11,
                },
                CarDeactivateSeat {
                    occupied: true,
                    using_object_id: 20,
                    using_object_2_id: 21,
                },
            ],
            locks: 4,
            traffic_car: true,
            lights: VLIGHT_PROJECTOR_MAIN | VLIGHT_MAIN,
        };
        let mut backend = MockDeactCar::default();
        car_deactivate_car(&mut state, VEHDEACT_UNLINK, &mut backend);

        assert!(!state.sounds_enabled);
        assert_eq!(backend.sound_offs, 1);
        assert_eq!(state.seat_objects, 0);
        assert_eq!(backend.del_objs, vec![20, 21, 10]);
        assert!(backend.shadow_off);
        assert_eq!(backend.deact_flags, Some(VEHDEACT_UNLINK));
        assert_eq!(state.locks, 0);
        assert_eq!(state.lights, VLIGHT_MAIN);
        assert_eq!(backend.woke, 1);
    }

    #[test]
    fn rva_22be0_and_22ee0_reset_and_reset_car_restore_seats_doors_and_flags() {
        assert_eq!(CAR_RESET_ENTRY, 0x422be0);
        assert_eq!(CAR_RESET_CAR_ENTRY, 0x422ee0);

        #[derive(Default)]
        struct MockReset {
            speed_ret: f32,
            added: Vec<u32>,
            deleted: Vec<u32>,
            doors: Vec<(usize, f32, bool)>,
            shadow_on: u32,
            unlocked: bool,
        }
        impl CarResetBackend for MockReset {
            fn vehicle_reset(&mut self, _new_speed: f32, _repair: bool) -> f32 {
                self.speed_ret
            }
            fn add_using_object(&mut self, obj_id: u32) {
                self.added.push(obj_id);
            }
            fn del_using_object(&mut self, obj_id: u32) {
                self.deleted.push(obj_id);
            }
            fn sound_off(&mut self) {}
            fn open_door(&mut self, door: usize, open: f32, at_once: bool) {
                self.doors.push((door, open, at_once));
            }
            fn shadow_car_on(&mut self, on: bool) {
                if on {
                    self.shadow_on += 1;
                }
            }
            fn is_night_mission(&self) -> bool {
                false
            }
            fn primary_sector(&self) -> Option<u32> {
                Some(555)
            }
            fn set_act_state(&mut self, _state: i32) {}
            fn lock_vehicle(&mut self, lock: bool) {
                self.unlocked = !lock;
            }
        }
        impl CarResetCarBackend for MockReset {
            fn vehicle_reset1(&mut self) -> f32 {
                self.speed_ret
            }
            fn add_using_object(&mut self, obj_id: u32) {
                self.added.push(obj_id);
            }
            fn del_using_object(&mut self, obj_id: u32) {
                self.deleted.push(obj_id);
            }
            fn sound_off(&mut self) {}
            fn shadow_car_on(&mut self, on: bool) {
                if on {
                    self.shadow_on += 1;
                }
            }
            fn is_night_mission(&self) -> bool {
                false
            }
            fn primary_sector(&self) -> Option<u32> {
                Some(777)
            }
            fn set_act_state(&mut self, _state: i32) {}
        }

        let mut state = CarResetState {
            seats: vec![
                CarResetSeat {
                    occupied: true,
                    mass: 0.0,
                    using_object_id: 10,
                    using_object_2_id: 11,
                    ..CarResetSeat::default()
                },
                CarResetSeat {
                    occupied: true,
                    mass: 0.0,
                    using_object_id: 20,
                    using_object_2_id: 21,
                    ..CarResetSeat::default()
                },
            ],
            num_doors: 2,
            car_energy_max: 100.0,
            dead: true,
            tank_hit_count: 3,
            traffic_car: true,
            model_dir: [0.0, 0.0, 1.0],
            ..CarResetState::default()
        };
        let mut backend = MockReset {
            speed_ret: 0.1,
            ..MockReset::default()
        };
        car_reset(&mut state, 0.0, true, &mut backend);
        assert!(state.reset_at_rest);
        assert!(!state.dead);
        assert_eq!(state.car_energy, 100.0);
        assert_eq!(state.tank_hits_left, 3);
        assert_eq!(state.model_sector, Some(555));
        assert_eq!(backend.doors, vec![(1, 0.0, true), (0, 0.0, true)]);
        assert_eq!(backend.added, vec![21, 20, 10]);
        assert!(backend.unlocked);
        assert!(state.sounds_enabled);

        // ResetCar adds seat objects even when seat_objects bits are already set
        let mut backend2 = MockReset {
            speed_ret: 0.0,
            ..MockReset::default()
        };
        state.seats[0].mass = 75.0;
        car_reset_car(&mut state, &mut backend2);
        assert_eq!(backend2.added, vec![20, 10]);
        assert_eq!(backend2.deleted, vec![21]);
        assert_eq!(state.model_sector, Some(777));
    }

    #[test]
    fn rva_23540_get_material_id_matches_glass_roof_wheel_and_fallback() {
        assert_eq!(CAR_GET_MATERIAL_ID_ENTRY, 0x423540);
        let zones = vec![
            CarMaterialDeformZone {
                frame: 1,
                zone_type: DEFZONE_GLASS,
                flags: 0,
            },
            CarMaterialDeformZone {
                frame: 2,
                zone_type: DEFZONE_ROOF,
                flags: 0,
            },
            CarMaterialDeformZone {
                frame: 3,
                zone_type: DEFZONE_GLASS,
                flags: DEFZONEF_HIDDEN,
            },
        ];
        let wheels = [4, 5];
        assert_eq!(car_get_material_id(true, &zones, &wheels, 1), -1);
        assert_eq!(car_get_material_id(false, &zones, &wheels, 1), MAT_GLASS);
        assert_eq!(car_get_material_id(false, &zones, &wheels, 2), MAT_CARPET);
        assert_eq!(
            car_get_material_id(false, &zones, &wheels, 3),
            MAT_SHEET_METAL
        );
        assert_eq!(
            car_get_material_id(false, &zones, &wheels, 4),
            MAT_METAL_STRUCTURE
        );
        assert_eq!(
            car_get_material_id(false, &zones, &wheels, 99),
            MAT_SHEET_METAL
        );
    }

    #[test]
    fn rva_248e0_is_possible_coll_handles_static_broadphase_and_spheres() {
        assert_eq!(CAR_IS_POSSIBLE_COLL_ENTRY, 0x4248e0);
        let mut state = CarPossibleCollState {
            car_actor_id: 77,
            forward_force_max: 0.0,
            ..CarPossibleCollState::default()
        };
        let res_no_force = car_is_possible_coll(&state, [0.0; 3], [0.0, 0.0, 5.0], 0.5);
        assert!(!res_no_force.hit);
        assert_eq!(res_no_force.coll_actor, 77);

        state.forward_force_max = 10.0;
        state.world_pos = [0.0, 0.0, 2.0];
        state.ai_point_front = [0.0, 0.0, 3.0];
        state.ai_point_back = [0.0, 0.0, 1.0];
        let res_hit = car_is_possible_coll(&state, [0.0, 0.0, 0.0], [0.0, 0.0, 4.0], 0.5);
        assert!(res_hit.hit);
        assert!(res_hit.dist >= 0.0 && res_hit.dist <= 1.0);

        state.lane_change = true;
        state.lane_change_pos = [100.0, 0.0, 0.0];
        let res_lane = car_is_possible_coll(&state, [100.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.5);
        assert!(res_lane.hit);
        assert_eq!(res_lane.dist, 0.0);
    }

    #[test]
    fn rva_293e0_get_inv_model_matrix_caches_and_inverts_affine() {
        assert_eq!(CAR_GET_INV_MODEL_MATRIX_ENTRY, 0x4293e0);
        let mut cache = CarModelMatrixCache::default();
        let cached = car_get_inv_model_matrix(&mut cache, false, || panic!("should not query"));
        assert_eq!(cached, IDENTITY_MAT4);

        let mat = [
            [0.0, 0.0, -1.0, 0.0],
            [0.0, 2.0, 0.0, 0.0],
            [1.0, 0.0, 0.0, 0.0],
            [3.0, -4.0, 5.0, 1.0],
        ];
        let inv = car_get_inv_model_matrix(&mut cache, true, || mat);
        let prod = mat4_mul_affine(mat, inv);
        for (r, row) in prod.iter().enumerate() {
            for (c, &val) in row.iter().enumerate() {
                let expected = if r == c { 1.0 } else { 0.0 };
                assert!((val - expected).abs() < 1e-5);
            }
        }

        // Singular matrix falls back to identity without NaN.
        let singular = [[0.0f32; 4]; 4];
        let fallback = car_get_inv_model_matrix(&mut cache, true, || singular);
        assert_eq!(fallback, IDENTITY_MAT4);
    }

    #[test]
    fn rva_29450_show_car_energy_handles_all_selectors_and_dead() {
        assert_eq!(CAR_SHOW_CAR_ENERGY_ENTRY, 0x429450);
        let mut state = CarEnergyState {
            dead: false,
            show_energy: 0,
            gearbox_energy: 25.0,
            gearbox_max_energy: 100.0,
            motor_energy: 50.0,
            motor_max_energy: 100.0,
            car_energy: 75.0,
            car_max_energy: 100.0,
            deform_zones: vec![
                CarEnergyDeformZone {
                    zone_type: DEFZONE_BODY,
                    energy: 10.0,
                    max_energy: 100.0,
                },
                CarEnergyDeformZone {
                    zone_type: DEFZONE_BODY,
                    energy: 80.0,
                    max_energy: 100.0,
                },
            ],
        };
        assert_eq!(car_show_car_energy(&state), 0.25);
        state.show_energy = 1;
        assert_eq!(car_show_car_energy(&state), 0.50);
        state.show_energy = 2;
        assert_eq!(car_show_car_energy(&state), 0.75);
        state.show_energy = 3;
        assert_eq!(car_show_car_energy(&state), 0.80);
        state.show_energy = 99;
        assert_eq!(car_show_car_energy(&state), 1.0);
        state.dead = true;
        assert_eq!(car_show_car_energy(&state), 0.0);
    }

    #[test]
    fn rva_29a80_change_state_handles_none_inactive_and_active() {
        assert_eq!(CAR_CHANGE_STATE_ENTRY, 0x429a80);

        #[derive(Default)]
        struct MockChange {
            sound_offs: u32,
            deactivated: u32,
            del_objs: Vec<u32>,
            shadow_off: u32,
            act_states: Vec<i32>,
            wu_callbacks: Vec<bool>,
        }
        impl CarChangeStateBackend for MockChange {
            fn sound_off(&mut self) {
                self.sound_offs += 1;
            }
            fn deactivate_car(&mut self, _flags: u32) {
                self.deactivated += 1;
            }
            fn del_using_object(&mut self, obj_id: u32) {
                self.del_objs.push(obj_id);
            }
            fn shadow_car_on(&mut self, on: bool) {
                if !on {
                    self.shadow_off += 1;
                }
            }
            fn set_act_state(&mut self, state: i32) {
                self.act_states.push(state);
            }
            fn set_wake_up_callback(&mut self, enabled: bool) {
                self.wu_callbacks.push(enabled);
            }
        }

        let mut state = CarChangeStateData {
            act_state: ACTSTATE_NONE,
            sounds_on: true,
            sounds_enabled: true,
            seat_objects: 3,
            seats: vec![
                CarDeactivateSeat {
                    occupied: true,
                    using_object_id: 1,
                    using_object_2_id: 2,
                },
                CarDeactivateSeat {
                    occupied: true,
                    using_object_id: 3,
                    using_object_2_id: 4,
                },
            ],
            ..CarChangeStateData::default()
        };
        let mut backend = MockChange::default();
        car_change_state(&mut state, &mut backend);
        assert_eq!(backend.sound_offs, 1);
        assert_eq!(backend.deactivated, 1);
        assert_eq!(backend.del_objs, vec![3, 4, 1]);
        assert_eq!(state.seat_objects, 0);
        assert_eq!(backend.shadow_off, 1);

        // Inactive with explosion_pending reactivates and skips wake-up callback
        state.act_state = ACTSTATE_INACTIVE;
        state.explosion_pending = true;
        car_change_state(&mut state, &mut backend);
        assert!(state.wake_request);
        assert_eq!(state.act_state, ACTSTATE_ACTIVE);
        assert_eq!(backend.act_states, vec![ACTSTATE_ACTIVE]);
        assert!(backend.wu_callbacks.is_empty());

        // Inactive without explosion installs wake-up callback
        state.act_state = ACTSTATE_INACTIVE;
        state.explosion_pending = false;
        car_change_state(&mut state, &mut backend);
        assert_eq!(backend.wu_callbacks, vec![true]);

        // Active clears wake-up callback and enables sounds when sounds_on
        state.act_state = ACTSTATE_ACTIVE;
        state.sounds_on = true;
        state.sounds_enabled = false;
        car_change_state(&mut state, &mut backend);
        assert!(state.sounds_enabled);
        assert_eq!(backend.wu_callbacks, vec![true, false]);
    }

    #[test]
    fn rva_29df0_sounds_change_toggles_sounds() {
        assert_eq!(CAR_SOUNDS_CHANGE_ENTRY, 0x429df0);
        let mut sounds_on = false;
        let mut sounds_enabled = false;
        let mut silenced = 0;
        car_sounds_change(&mut sounds_on, &mut sounds_enabled, SOUNDS_ON, || {
            silenced += 1;
        });
        assert!(sounds_on && sounds_enabled);
        assert_eq!(silenced, 0);
        car_sounds_change(&mut sounds_on, &mut sounds_enabled, 0, || {
            silenced += 1;
        });
        assert!(!sounds_on && !sounds_enabled);
        assert_eq!(silenced, 1);
    }

    #[test]
    fn rva_29e70_prepare_car_to_show_positions_wheels_and_axles() {
        assert_eq!(CAR_PREPARE_CAR_TO_SHOW_ENTRY, 0x429e70);
        let mut model = ShowCarModel {
            name: "bolt".into(),
            world_pos: [0.0, 1.0, 0.0],
            matrix: IDENTITY_MAT4,
            updated: false,
            light_frames: vec![1],
            wheel_frames: vec![10, 11],
            axis_frames: vec![30, 31],
            frames: vec![
                ShowModelFrame {
                    id: 1,
                    name: "bolt.LIGHT0".into(),
                    on: true,
                    ..ShowModelFrame::default()
                },
                ShowModelFrame {
                    id: 20,
                    name: "bolt.DWHL0".into(),
                    pos: [-0.8, 0.4, 1.2],
                    local_matrix: [
                        [1.0, 0.0, 0.0, 0.0],
                        [0.0, 1.0, 0.0, 0.0],
                        [0.0, 0.0, 1.0, 0.0],
                        [-0.8, 0.4, 1.2, 1.0],
                    ],
                    ..ShowModelFrame::default()
                },
                ShowModelFrame {
                    id: 21,
                    name: "bolt.DWHR0".into(),
                    pos: [0.8, 0.4, 1.2],
                    local_matrix: [
                        [1.0, 0.0, 0.0, 0.0],
                        [0.0, 1.0, 0.0, 0.0],
                        [0.0, 0.0, 1.0, 0.0],
                        [0.8, 0.4, 1.2, 1.0],
                    ],
                    ..ShowModelFrame::default()
                },
                ShowModelFrame {
                    id: 10,
                    name: "bolt.WHL0".into(),
                    parent_id: Some(20),
                    ..ShowModelFrame::default()
                },
                ShowModelFrame {
                    id: 11,
                    name: "bolt.WHR0".into(),
                    parent_id: Some(21),
                    ..ShowModelFrame::default()
                },
                ShowModelFrame {
                    id: 30,
                    name: "bolt.AXIS00".into(),
                    property: "AXLE [10 0 0]".into(),
                    on: false,
                    ..ShowModelFrame::default()
                },
                ShowModelFrame {
                    id: 31,
                    name: "bolt.AXISL0".into(),
                    pos: [0.0, 0.4, 1.2],
                    on: false,
                    ..ShowModelFrame::default()
                },
            ],
        };

        assert!(car_prepare_car_to_show(&mut model));
        assert!(!model.frames[0].on);
        assert!((model.frames[1].pos[1] - 0.27).abs() < 1e-5);
        assert!((model.frames[2].pos[1] - 0.27).abs() < 1e-5);
        assert_vec3_near(model.world_pos, [0.0, 1.13, 0.0], 1e-5);
        assert!(model.frames[5].on && model.frames[5].updated);
        assert!(model.frames[6].on && model.frames[6].updated);
        assert!(model.frames[5].scale[2] > 1.0);
        assert!((model.frames[6].scale[2] - 0.8).abs() < 1e-5);

        // Invalid parent prefix aborts early returning false.
        model.frames[1].name = "bolt.BAD0".into();
        assert!(!car_prepare_car_to_show(&mut model));
    }

    #[test]
    fn rva_2ba10_is_seat_left_checks_sign_and_bounds() {
        assert_eq!(CAR_IS_SEAT_LEFT_ENTRY, 0x42ba10);
        let seats = [[-0.5, 0.0, 0.0], [0.5, 0.0, 0.0], [0.0, 0.0, 0.0]];
        assert!(car_is_seat_left(&seats, 0));
        assert!(!car_is_seat_left(&seats, 1));
        assert!(car_is_seat_left(&seats, 2));
        assert!(car_is_seat_left(&seats, 3));
        assert!(car_is_seat_left(&seats, -1));
    }

    #[test]
    fn rva_2ba70_odjebaj_tu_strechu_toggles_only_deform_roof_frames() {
        assert_eq!(CAR_ODJEBAJ_TU_STRECHU_ENTRY, 0x42ba70);
        let mut frames = vec![
            CarRoofFrame {
                id: 1,
                property: "part [DEFORM ROOF]".into(),
                on: true,
            },
            CarRoofFrame {
                id: 2,
                property: "part [DEFORM DOOR]".into(),
                on: true,
            },
            CarRoofFrame {
                id: 3,
                property: "[DEFORM ROOF 2]".into(),
                on: true,
            },
        ];
        assert!(car_odjebaj_tu_strechu(&mut frames, true));
        assert!(!frames[0].on);
        assert!(frames[1].on);
        assert!(!frames[2].on);
        assert!(car_odjebaj_tu_strechu(&mut frames, false));
        assert!(frames[0].on && frames[2].on);

        let mut no_roof = vec![CarRoofFrame {
            id: 1,
            property: "[DEFORM BODY]".into(),
            on: true,
        }];
        assert!(!car_odjebaj_tu_strechu(&mut no_roof, true));
    }

    #[test]
    fn rva_2bbd0_2bbf0_2bdc0_save_game_size_round_trip_and_bounds() {
        assert_eq!(CAR_SAVE_GAME_GET_SIZE_ENTRY, 0x42bbd0);
        assert_eq!(CAR_SAVE_GAME_SAVE_ENTRY, 0x42bbf0);
        assert_eq!(CAR_SAVE_GAME_LOAD_ENTRY, 0x42bdc0);

        assert_eq!(car_save_game_get_size(16, 8), Some(16 + 8 + 0x7b));
        assert_eq!(car_save_game_get_size(-1, 8), None);
        assert_eq!(car_save_game_get_size(i32::MAX, 1), None);

        struct MockSave {
            actor_blob: Vec<u8>,
            veh_blob: Vec<u8>,
            veh_size_override: Option<usize>,
        }
        impl CarSaveGameSaveBackend for MockSave {
            fn save_actor(&mut self, out: &mut Vec<u8>) -> bool {
                out.extend_from_slice(&self.actor_blob);
                true
            }
            fn vehicle_state_size(&self) -> usize {
                self.veh_size_override.unwrap_or(self.veh_blob.len())
            }
            fn save_vehicle_state(&mut self, out: &mut [u8]) -> bool {
                out.copy_from_slice(&self.veh_blob);
                true
            }
        }

        struct MockLoad {
            seats: usize,
            cleared: Vec<usize>,
            actor_len: usize,
            veh_len: usize,
            enter_protect_seen: Option<bool>,
            level_seen: Option<i32>,
            act_state_val: i32,
            change_state_calls: u32,
        }
        impl CarSaveGameLoadBackend for MockLoad {
            fn seat_count(&self) -> usize {
                self.seats
            }
            fn clear_seat_owner(&mut self, seat: usize) {
                self.cleared.push(seat);
            }
            fn load_actor(&mut self, input: &[u8]) -> Option<usize> {
                (input.len() >= self.actor_len).then_some(self.actor_len)
            }
            fn load_vehicle_state(&mut self, input: &[u8]) -> Option<usize> {
                (input.len() >= self.veh_len).then_some(self.veh_len)
            }
            fn set_enter_protect(&mut self, protect: bool) {
                self.enter_protect_seen = Some(protect);
            }
            fn set_actual_level(&mut self, level: i32) {
                self.level_seen = Some(level);
            }
            fn act_state(&self) -> i32 {
                self.act_state_val
            }
            fn change_state(&mut self) {
                self.change_state_calls += 1;
            }
        }

        let original = CarSaveGameState {
            reset_at_rest: true,
            enter_protected: true,
            police_watched: true,
            break_motor: true,
            break_motor_period: 1200,
            break_motor_timer: 345,
            break_motor_running: true,
            cache_flags: -7,
            on_road: true,
            driver_killed: true,
            tank_hits_left: 2,
            tank_hit_count: 5,
            illegal_path: true,
            traffic_car: true,
            actual_level: 3,
            seat_objects: 0x15,
            locks: 2,
            destroy_motor: true,
            destroy_motor_braking: true,
            temporary: true,
            death_fade_time: 900,
            hit_front_static: true,
            hit_rear_static: true,
            no_projector_lights: true,
            driver_power_coeff: 0.85,
            slope_power_coeff: 1.15,
            quiet_timer: 42,
            explosion_time: 1000,
            explosion_delay: 2500,
            explosion_pending: true,
            show_damage: true,
            mafia_car: true,
            must_steal: true,
            axis: 1,
            unbreakable: 9,
            max_cut_time: 12.5,
            police_car: true,
            mafia_driven: true,
            replaced_by_wreck: true,
            door_lock_time: 333,
            door_locked: true,
            main_lights_manual: true,
            invisible: true,
            car_energy_block: [0xab; 24],
        };

        let mut save_backend = MockSave {
            actor_blob: vec![1, 2, 3, 4],
            veh_blob: vec![5, 6, 7, 8, 9],
            veh_size_override: None,
        };
        let mut buf = Vec::new();
        assert!(car_save_game_save(&original, &mut save_backend, &mut buf));
        assert_eq!(buf.len(), 4 + 5 + CAR_SAVEGAME_SIZE);
        assert_eq!(u16::from_le_bytes([buf[9], buf[10]]), CAR_SAVEGAME_VERSION);

        let mut loaded = CarSaveGameState::default();
        let mut load_backend = MockLoad {
            seats: 2,
            cleared: Vec::new(),
            actor_len: 4,
            veh_len: 5,
            enter_protect_seen: None,
            level_seen: None,
            act_state_val: ACTSTATE_NONE,
            change_state_calls: 0,
        };
        assert_eq!(
            car_save_game_load(&mut loaded, &mut load_backend, &buf),
            Some(buf.len())
        );
        assert_eq!(loaded, original);
        assert_eq!(load_backend.cleared, vec![0, 1]);
        assert_eq!(load_backend.enter_protect_seen, Some(true));
        assert_eq!(load_backend.level_seen, Some(3));
        assert_eq!(load_backend.change_state_calls, 1);

        // Bad version and truncated input fail safely without panic.
        let mut bad_ver = buf.clone();
        bad_ver[9] = 99;
        assert_eq!(
            car_save_game_load(&mut loaded, &mut load_backend, &bad_ver),
            None
        );
        assert_eq!(
            car_save_game_load(&mut loaded, &mut load_backend, &buf[..buf.len() - 1]),
            None
        );

        // Oversized vehicle state rejected without OOM.
        save_backend.veh_size_override = Some(usize::MAX);
        let mut oom_buf = Vec::new();
        assert!(!car_save_game_save(
            &original,
            &mut save_backend,
            &mut oom_buf
        ));
        assert!(oom_buf.is_empty());
    }

    #[test]
    fn rva_2c010_through_2cad0_cutscene_record_play_place_and_pos() {
        assert_eq!(CAR_RECORD_KEY_ENTRY, 0x42c010);
        assert_eq!(CAR_PLAY_RECORD_ENTRY, 0x42c220);
        assert_eq!(CAR_PLAY_STEP_ENTRY, 0x42c3e0);
        assert_eq!(CAR_ADD_TO_CUTSCENE_ENTRY, 0x42c7b0);
        assert_eq!(CAR_PLACE_AT_TIME_ENTRY, 0x42c7d0);
        assert_eq!(CAR_GET_RECORD_POS_ENTRY, 0x42cad0);

        let mut registered = None;
        assert!(car_add_to_cutscene(7, |id, a, b, c| {
            registered = Some((id, a, b, c));
        }));
        assert_eq!(registered, Some((7, 0x2c, 0x38, 0x38)));

        let mut track = CarRecordTrack::default();
        let mut dropouts = Vec::new();
        let input0 = CarRecordKeyInput {
            frame_pos: [0.0, 0.0, 0.0],
            frame_rot: [0.0, 0.0, 0.0, 1.0],
            wheel_flags: vec![WHEELF_SKIDDING | WHEELF_COLLISION, 0],
            steer: 0.5,
            steer_max_slow: 1.0,
            engine_on: true,
            rotations: 3000.0,
            max_rotations: 6000.0,
            gear: 2,
        };
        assert_eq!(
            car_record_key(&mut track, &mut dropouts, &input0, 100),
            CAR_REC_TYPE_PLAIN
        );
        // Throttled under 50 ms
        assert_eq!(car_record_key(&mut track, &mut dropouts, &input0, 120), -1);

        // Two dropped parts flush in forward order at time+1, time+2
        dropouts.push(CarDroppedPart {
            record_name: *b"WHL0\0\0\0\0",
            part: DROPOUT_WHEEL,
        });
        dropouts.push(CarDroppedPart {
            record_name: *b"DOOR\0\0\0\0",
            part: DROPOUT_DOOR | (2 << CAR_PART_INDEX_SHIFT),
        });
        let input1 = CarRecordKeyInput {
            frame_pos: [10.0, 0.0, 0.0],
            ..input0.clone()
        };
        assert_eq!(
            car_record_key(&mut track, &mut dropouts, &input1, 200),
            CAR_REC_TYPE_PART
        );
        assert!(dropouts.is_empty());
        assert_eq!(track.records.len(), 3);
        assert_eq!(track.records[1].time, 201);
        assert_eq!(track.records[2].time, 202);
        assert_eq!(track.records[0].broken_wheels, 1);

        // PlayRecord replays both wheel and deform-zone dropouts
        #[derive(Default)]
        struct MockPlayRec {
            next_drop: u32,
            inited_frames: Vec<(u32, u32)>,
            attached: Vec<(u32, [u8; 8])>,
        }
        impl CarPlayRecordBackend for MockPlayRec {
            fn create_dropout(&mut self) -> Option<u32> {
                self.next_drop += 1;
                Some(self.next_drop)
            }
            fn init_dropout_with_frame(&mut self, drop_id: u32, frame: u32) {
                self.inited_frames.push((drop_id, frame));
            }
            fn find_zone_by_pos(&self, _m: u32, _idx: u32, zone_type: u16, _vis: bool) -> i32 {
                if zone_type == DEFZONE_DOOR {
                    0
                } else {
                    -1
                }
            }
            fn add_temporary_actor(&mut self, _actor_id: u32) {}
            fn cutscene_attach_actor(&mut self, actor_id: u32, name: &[u8; 8]) {
                self.attached.push((actor_id, *name));
            }
            fn cutscene_set_actor_record(&mut self, _actor_id: u32, _record: bool) {}
        }

        let mut pr_state = CarPlayRecordState {
            wheels: vec![CarPlayRecordWheel {
                frame: 500,
                on: true,
                ..CarPlayRecordWheel::default()
            }],
            deform_zones: vec![CarPlayRecordZone {
                frame: 600,
                on: true,
                ..CarPlayRecordZone::default()
            }],
        };
        let mut pr_backend = MockPlayRec::default();
        track.cur_index = 0;
        assert!(!car_play_record(
            &track,
            &mut pr_state,
            100,
            &mut pr_backend
        ));
        track.cur_index = 1;
        assert!(car_play_record(&track, &mut pr_state, 201, &mut pr_backend));
        assert!(!pr_state.wheels[0].on);
        assert_ne!(pr_state.wheels[0].flags & WHEELF_DROPPED_OUT, 0);
        track.cur_index = 2;
        assert!(car_play_record(&track, &mut pr_state, 202, &mut pr_backend));
        assert!(!pr_state.deform_zones[0].on);
        assert_ne!(pr_state.deform_zones[0].flags & DEFZONEF_HIDDEN, 0);
        assert_eq!(pr_backend.inited_frames, vec![(1, 500), (2, 600)]);

        // PlayStep interpolates pos/rot and computes velocity
        #[derive(Default)]
        struct MockStep {
            pos: [f32; 3],
            rot: [f32; 4],
            sector_pos: [f32; 3],
            updated: u32,
        }
        impl CarPlayStepBackend for MockStep {
            fn set_frame_pos(&mut self, pos: [f32; 3]) {
                self.pos = pos;
            }
            fn set_frame_rot(&mut self, rot: [f32; 4]) {
                self.rot = rot;
            }
            fn frame_world_pos(&self) -> [f32; 3] {
                self.pos
            }
            fn set_frame_sector_pos(&mut self, world_pos: [f32; 3]) {
                self.sector_pos = world_pos;
            }
            fn update_frame(&mut self) {
                self.updated += 1;
            }
        }

        track.cur_index = 0;
        track.records[1].time = 200;
        track.last_key_time = 202;
        let mut step_state = CarPlayStepState::default();
        let mut step_backend = MockStep::default();
        assert!(car_play_step(
            &track,
            &mut step_state,
            150,
            50,
            &mut step_backend
        ));
        assert_vec3_near(step_backend.pos, [5.0, 0.0, 0.0], 1e-5);
        assert_vec3_near(step_state.velocity, [100.0, 0.0, 0.0], 1e-4);
        assert_eq!(step_state.record_broken_wheels, 1);

        // PlaceAtTime & GetRecordPos
        assert!(car_place_at_time(Some(&track), 150, 150, &mut step_backend));
        assert_vec3_near(step_backend.pos, [5.0, 0.0, 0.0], 1e-5);
        assert!(car_place_at_time(None, 150, 150, &mut step_backend));
        assert_vec3_near(car_get_record_pos(&track, 50), [0.0, 0.0, 0.0], 1e-5);
        assert_vec3_near(car_get_record_pos(&track, 150), [5.0, 0.0, 0.0], 1e-5);
        assert_vec3_near(car_get_record_pos(&track, 999), [10.0, 0.0, 0.0], 1e-5);
        assert_eq!(
            car_get_record_pos(&CarRecordTrack::default(), 100),
            [0.0, 0.0, 0.0]
        );
    }
}
