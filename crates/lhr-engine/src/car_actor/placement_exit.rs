//! The vehicle side of C_human::Intern_FromCar.
#![forbid(unsafe_code)]

use super::*;
use crate::vehicle_init::{
    vehicle_game_init_resource_dependency, VehicleGameInitResourceDependency,
};

// mafia-re 2a0d9f5 game/vehicles/C_car.h:823-824, C_car + 0x215c.
const DRIVEN_BY_PLAYER: u32 = 0x20ec;

impl CarActorState {
    // mafia-re 2a0d9f5 game/vehicles/C_Vehicle.cpp:4138-4191 and
    // game/vehicles/C_Vehicle_sounds.cpp:321-413. Only a running engine
    // with an active sound cycle reaches the ordinary stop stores. The
    // session owns live sound frames separately from the input controls.
    pub(crate) fn stop_placed_driver_engine(&mut self, arena: &ModelArena) -> Result<(), String> {
        if !self.drive_engine_on()? {
            return Ok(());
        }
        let starting = self
            .known_vehicle_range(ENGINE_STARTING as usize, 1)
            .ok_or("placement engine cycle unavailable")?[0];
        if starting != 0 {
            self.stop_placement_sounds(arena)?;
            self.write_vehicle_byte(ENGINE_ON, 0)?;
            self.write_vehicle_byte(ENGINE_STARTING, 0)?;
            self.write_vehicle_byte(ENGINE_STALLED, 0)?;
        }
        if !self.drive_engine_on()? {
            self.write_vehicle_word(FORWARD, 0)?;
            self.write_vehicle_word(REVERSE, 0)?;
            self.write_vehicle_byte(ENGINE_STALLED, 0)?;
        }
        Ok(())
    }

    // mafia-re 2a0d9f5 game/vehicles/C_Vehicle.cpp:4448-4459. Checked
    // against PC Game RVA 0xcc6e0..0xcca32. Use the existing mass and
    // inertia computation on the same seat and ballast vectors as GameInit.
    fn unload_seat(
        &mut self,
        services: &mut CarActorServices,
        arena: &mut ModelArena,
        seat: u32,
    ) -> Result<(), String> {
        if seat >= self.placement_count(SEATS, SEAT_BYTES)? {
            return Ok(());
        }
        if !self.vehicle_returned_initialized {
            // Construction-only host cars have seats but no chassis data.
            return services
                .memory_mut()
                .write_word(self.seat_mass_address(seat)?, 0)
                .map_err(|e| format!("SetSeatMass host seat: {e:?}"));
        }
        let mut scratch = self.storage().scratch;
        let stack = scratch.address;
        let memory = self
            .vehicle_state_mut()
            .and_then(|state| state.car_live_memory(&mut scratch))
            .ok_or("SetSeatMass missing vehicle")?;
        let vehicle = memory.vehicle_address();
        services.with_precision(|services| {
            let mut backend = services.init_backend(arena, None);
            vehicle_game_init_resource_dependency(
                &mut backend,
                memory,
                vehicle,
                stack,
                VehicleGameInitResourceDependency::SetSeatMass {
                    index: seat as i32,
                    mass: 0,
                },
            )
            .map_err(|e| format!("SetSeatMass: {e:?}"))
        })
    }

    // mafia-re 2a0d9f5 game/vehicles/C_car.cpp:666-705. PC Game
    // RVA 0x1d810..0x1dc29 checks the entry, not the current rider's
    // identity. It reopens just the extra driver action on the right.
    pub(crate) fn clear_placed_seat(
        &mut self,
        services: &mut CarActorServices,
        arena: &mut ModelArena,
        actor: ActorReferenceId,
        seat: i32,
        objects: &mut UsingObjects,
    ) -> Result<bool, String> {
        let Ok(index) = u32::try_from(seat) else {
            return Ok(false);
        };
        if index >= self.placement_count(INPOINTS, 0xa0)? {
            return Ok(false);
        }
        let entry = self.placement_word(INPOINTS)?.wrapping_add(index * 0xa0);
        if services
            .memory_mut()
            .read_byte(entry.wrapping_add(0xc))
            .map_err(|e| format!("SetOwner seat: {e:?}"))?
            == 0
        {
            return Ok(false);
        }
        self.unload_seat(services, arena, index)?;
        if index == 0 {
            self.write_vehicle_byte(DRIVEN_BY_PLAYER, 0)?;
            self.set_drive_has_driver(false)?;
            self.reset_driver_killed()?;
            self.set_drive_horn(false)?;
        }
        let action = if index < 2 {
            USING_ACTION_GET_IN_FRONT
        } else {
            USING_ACTION_GET_IN_BACK
        };
        let memory = services.memory_mut();
        memory
            .write_word(entry.wrapping_add(0x40), action as u32)
            .map_err(|e| format!("SetOwner seat action: {e:?}"))?;
        if index < 2
            && self.placement_count(INPOINTS, 0xa0)? > 1
            && memory
                .read_byte(self.placement_word(INPOINTS)?.wrapping_add(0xac))
                .map_err(|e| format!("SetOwner passenger entry: {e:?}"))?
                != 0
            && !self.seat_has_mass(memory, 0)?
            && !self.seat_has_mass(memory, 1)?
            && !self
                .enter_protect_flag()
                .ok_or("SetOwner entry protection unavailable")?
            && self.placement_word(ENTER_PROTECT as usize)? & 2 != 0
        {
            self.offer_seat_object(objects, actor, 1, true);
        }
        if let Some(owner) = self.seat_owners.get_mut(index as usize) {
            *owner = None;
        }
        Ok(true)
    }

    pub(crate) fn wake_after_placement(&mut self) -> Result<(), String> {
        self.write_vehicle_byte(WAKE_REQUEST, 1)
    }
}
