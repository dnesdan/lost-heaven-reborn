//! Named script controls over the existing C_car / C_Vehicle storage.
//! Only this adapter translates the embedded vehicle's layout.
#![forbid(unsafe_code)]

use super::{ActorReferenceId, CarActorServices, CarActorState};
use crate::vehicle_engine_state::{vehicle_lock_vehicle, VEHF_LOCKED};
use crate::vehicle_small_accessors::{car_lock, car_set_enter_protect1};

#[path = "energy.rs"]
mod energy;
pub(crate) use energy::CarriedEnergy;

// mafia-re 2a0d9f5 game/vehicles/C_car.h:847-884 and
// game/vehicles/C_Vehicle.h:1621,1660,1983. Relative to the embedded vehicle.
const VEHICLE_LOCKS: usize = 0xc0;
const VEHICLE_FLAGS: usize = 0x1a4;
const WAKE_REQUEST: u32 = 0xc60;
// mafia-re 2a0d9f5 game/vehicles/C_car.h:669-672,782,908-911.
const MUST_STEAL: u32 = 0x2086;
const SEAT_OBJECTS: u32 = 0x2150;
const SEAT_MASK: u32 = 0x2154;
const LOCKS: u32 = 0x216c;
const DESTROY_MOTOR: u32 = 0x219a;
const DESTROY_MOTOR_BRAKING: u32 = 0x219b;
const INVISIBLE: u32 = 0x21aa;

impl CarActorState {
    /// GameInit reset, before the first GameInitEnd script.
    pub(crate) fn reset_script_controls(&mut self) -> Result<(), String> {
        self.write_vehicle_word(LOCKS, 0)?;
        self.write_vehicle_word(VEHICLE_LOCKS as u32, 0)?;
        self.set_destroy_motor(false)?;
        self.write_vehicle_byte(DESTROY_MOTOR_BRAKING, 0)?;
        self.set_invisible(false)?;
        self.seat_owners.clear();
        Ok(())
    }

    pub fn invisible(&self) -> bool {
        self.known_vehicle_range(INVISIBLE as usize, 1)
            .is_some_and(|b| b[0] != 0)
    }

    pub fn must_steal(&self) -> Option<bool> {
        Some(self.known_vehicle_range(MUST_STEAL as usize, 1)?[0] != 0)
    }

    pub(crate) fn set_must_steal(&mut self, enabled: bool) -> Result<(), String> {
        self.write_vehicle_byte(MUST_STEAL, u8::from(enabled))
    }

    pub(crate) fn set_invisible(&mut self, hidden: bool) -> Result<(), String> {
        self.write_vehicle_byte(INVISIBLE, u8::from(hidden))
    }

    pub fn destroy_motor(&self) -> bool {
        self.known_vehicle_range(DESTROY_MOTOR as usize, 1)
            .is_some_and(|b| b[0] != 0)
    }

    pub(crate) fn set_destroy_motor(&mut self, enabled: bool) -> Result<(), String> {
        self.write_vehicle_byte(DESTROY_MOTOR, u8::from(enabled))
    }

    /// C_car::AI compares the velocity magnitude even in reverse. The
    /// latch survives toggling destroy_motor off and on (mafia-re 2a0d9f5
    /// game/vehicles/C_car.cpp:1289-1302, game/vehicles/C_Vehicle.h:1233-1242).
    pub(crate) fn destroy_motor_brakes(&mut self, speed: f32) -> Result<bool, String> {
        if !self.destroy_motor() {
            return Ok(false);
        }
        let speed = speed.abs();
        let braking = self
            .known_vehicle_range(DESTROY_MOTOR_BRAKING as usize, 1)
            .ok_or("car brake latch unavailable")?[0]
            != 0;
        if (!braking && speed > 4.0) || (braking && speed < 1.0) {
            self.write_vehicle_byte(DESTROY_MOTOR_BRAKING, u8::from(!braking))?;
            return Ok(!braking);
        }
        Ok(braking)
    }

    pub fn car_lock_count(&self) -> Option<i32> {
        self.known_vehicle_word(LOCKS as usize).map(|v| v as i32)
    }

    pub(crate) fn lock_car(&mut self, lock: bool) -> Result<(), String> {
        let count = self.car_lock_count().ok_or("car lock count unavailable")?;
        self.write_vehicle_word(LOCKS, car_lock(count, lock) as u32)
    }

    pub fn vehicle_lock_count(&self) -> Option<i32> {
        self.known_vehicle_word(VEHICLE_LOCKS).map(|v| v as i32)
    }

    pub fn vehicle_locked(&self) -> bool {
        self.known_vehicle_word(VEHICLE_FLAGS)
            .is_some_and(|flags| flags & VEHF_LOCKED != 0)
    }

    pub(crate) fn lock_vehicle(
        &mut self,
        services: &mut CarActorServices,
        lock: bool,
    ) -> Result<(), String> {
        let mut scratch = self.storage().scratch;
        let memory = self
            .vehicle_state_mut()
            .and_then(|v| v.car_live_memory(&mut scratch))
            .ok_or("vehicle lock storage unavailable")?;
        let vehicle = memory.vehicle_address();
        let mut projected = crate::vehicle_bodycol::VehicleBodycolProjection::projected(
            services.memory_mut(),
            memory,
        );
        vehicle_lock_vehicle(&mut projected, vehicle, lock)
            .map_err(|error| format!("LockVehicle: {error:?}"))
    }

    pub(crate) fn enable_seat(&mut self, seat: u32, enabled: bool) -> Result<(), String> {
        let mut mask = self
            .known_vehicle_word(SEAT_MASK as usize)
            .ok_or("car seat mask unavailable")?;
        let mut wake = false;
        car_set_enter_protect1(&mut mask, &mut wake, seat, enabled);
        self.write_vehicle_word(SEAT_MASK, mask)?;
        self.write_vehicle_byte(WAKE_REQUEST, u8::from(wake))
    }

    pub fn seat_enabled(&self, seat: u32) -> bool {
        self.known_vehicle_word(SEAT_MASK as usize)
            .is_some_and(|bits| bits & 1u32.wrapping_shl(seat) != 0)
    }

    pub(crate) fn set_seat_listed(&mut self, seat: u32, listed: bool) -> Result<(), String> {
        let current = self
            .known_vehicle_word(SEAT_OBJECTS as usize)
            .ok_or("car seat objects unavailable")?;
        let bit = 1u32.wrapping_shl(seat);
        let updated = if listed {
            current | bit
        } else {
            current & !bit
        };
        if current != updated {
            self.write_vehicle_word(SEAT_OBJECTS, updated)?;
        }
        Ok(())
    }

    pub fn seat_owner(&self, seat: usize) -> Option<ActorReferenceId> {
        self.seat_owners.get(seat).copied().flatten()
    }

    pub(crate) fn claim_seat(
        &mut self,
        seat: usize,
        human: ActorReferenceId,
    ) -> Result<(), String> {
        if seat >= self.num_seats() {
            return Err(format!("missing vehicle seat {seat}"));
        }
        if self.seat_owner(seat).is_some_and(|owner| owner != human) {
            return Err(format!("vehicle seat {seat} already has an owner"));
        }
        // A newly occupied driver slot must not inherit a previous
        // driver's death, including after loading an unowned vehicle.
        if seat == 0 && self.seat_owner(0).is_none() {
            self.reset_driver_killed()?;
        }
        if self.seat_owners.len() <= seat {
            self.seat_owners.resize(seat + 1, None);
        }
        self.seat_owners[seat] = Some(human);
        self.write_vehicle_byte(WAKE_REQUEST, 1)
    }

    /// mafia-re 2a0d9f5 game/vehicles/C_car.cpp:666-679. SetOwner's seat
    /// zero release clears driver_killed (Game.exe RVA 0x1d9dc). A pending
    /// DRIVER_DEAD result belongs to the chase element, not the next rider.
    pub(crate) fn try_release_seat(&mut self, human: ActorReferenceId) -> Result<(), String> {
        if self.seat_owner(0) == Some(human) {
            self.reset_driver_killed()?;
        }
        for owner in &mut self.seat_owners {
            if *owner == Some(human) {
                *owner = None;
            }
        }
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn release_seat(&mut self, human: ActorReferenceId) {
        self.try_release_seat(human).expect("live test seat");
    }

    #[cfg(test)]
    pub(crate) fn set_test_car_model(&mut self, model: &[u8]) {
        let mut name = [0; 32];
        name[..model.len()].copy_from_slice(model);
        for (i, byte) in name.into_iter().enumerate() {
            self.write_vehicle_byte(0x211c + i as u32, byte).unwrap();
        }
    }

    /// Exercise the production seat-vector decoder with synthetic heap records.
    /// An empty slice releases both test allocations before actor destruction.
    #[cfg(test)]
    pub(crate) fn set_test_seats(
        &mut self,
        services: &mut CarActorServices,
        positions: &[[f32; 3]],
    ) {
        use crate::vehicle_init::VehicleInitBackend;
        let memory = services.memory_mut();
        for (vector, stride) in [(0xca4u32, 0x24u32), (0x215c, 0xa0)] {
            let (begin, end) = if positions.is_empty() {
                let old = self.known_vehicle_word(vector as usize).unwrap();
                memory.free(old).unwrap();
                (0, 0)
            } else {
                let bytes = positions.len() as u32 * stride;
                let begin = memory.allocate(bytes).unwrap();
                for (i, pos) in positions.iter().enumerate() {
                    let base = begin + i as u32 * stride;
                    for (axis, coordinate) in pos.iter().enumerate() {
                        memory
                            .write_word(base + 4 * axis as u32, coordinate.to_bits())
                            .unwrap();
                    }
                    if vector == 0x215c {
                        memory.write_byte(base + 0xc, 1).unwrap();
                    }
                }
                (begin, begin + bytes)
            };
            self.write_vehicle_word(vector, begin).unwrap();
            self.write_vehicle_word(vector + 4, end).unwrap();
            self.write_vehicle_word(vector + 8, end).unwrap();
        }
        self.snapshot_seats(memory);
    }
}
