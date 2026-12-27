//! Live vehicle storage touched when a script changes the actor's frame.
#![forbid(unsafe_code)]

use super::*;
use crate::car_actor::CarActorServices;
use crate::frame_transform::FrameKey;
use crate::model_loading::ModelArena;
use crate::scene_ownership::SceneKey;
use crate::script_scheduler::ActorReferenceId;
use crate::using_object::{UsingObjectEntry, UsingObjectId, UsingObjects};
use crate::vehicle_bodycol::{transform_in_place, VehicleBodycolProjection};
use crate::vehicle_frame_backend::{VehicleFrameBackend, VehicleFrameMemory};
use crate::vehicle_init::VehicleInitBackend;
use crate::vehicle_small_accessors::{
    USING_ACTION_GET_IN_BACK, USING_ACTION_GET_IN_FRONT, USING_ACTION_HIJACK_CAR,
};

// mafia-re 2a0d9f5 game/vehicles/C_Vehicle.h:1614-1648,1674,1731-1736,
// 1756-1772,1842-1853,1983,2031 and game/vehicles/C_car.h:742-758,847-885.
// The compatibility image starts at the embedded vehicle, car + 0x70.
const MODEL_SECTOR: u32 = 0xac;
const LAMPS: usize = 0x100;
const PROJECTORS: usize = 0x110;
const HANDBRAKE_SOUND: u32 = 0x154;
const SMOKE_TIMER: u32 = 0x1dc;
const MODEL_FRAME: usize = 0x34c;
const DRIVE_WHEEL_GROUNDED: u32 = 0x394;
const FORWARD: u32 = 0x3a4;
const REVERSE: u32 = 0x3a8;
const ANGULAR_VELOCITY: u32 = 0x420;
const SIREN: u32 = 0x431;
const SOUNDS_ENABLED: u32 = 0x432;
const EXHAUST_TIMER: u32 = 0x464;
const BRAKE: u32 = 0x5b8;
const CLUTCH: u32 = 0x5e0;
const CLUTCH_SMOOTHED: u32 = 0x5e4;
const WAKE_REQUEST: u32 = 0xc60;
const SEATS: usize = 0xca4;
const SEAT_BYTES: u32 = 0x24;
const SEAT_MASS: u32 = 0x18;
const SHADOW_ON: u32 = 0x200c;
const SOUNDS_ON: u32 = 0x2041;
const COLLISION_ACTOR: u32 = 0x205c;
const IN_TUNNEL: u32 = 0x2064;
const ENTER_PROTECT: u32 = 0x2154;
const INPOINTS: usize = 0x215c;
const DEATH_FADE_TIME: u32 = 0x21a0;
const RESET_AT_REST: u32 = 0x21a8;
const COLLIDED: u32 = 0x21ab;

type FrameBackend<'a> = VehicleFrameBackend<'a, VehicleFrameMemory>;

#[path = "placement_exit.rs"]
mod exit;

#[cfg(test)]
#[path = "placement_tests.rs"]
mod tests;

impl CarActorState {
    fn placement_word(&self, field: usize) -> Result<u32, String> {
        self.known_vehicle_word(field)
            .ok_or_else(|| format!("vehicle placement field {field:#x} unavailable"))
    }

    fn placement_count(&self, vector: usize, stride: u32) -> Result<u32, String> {
        let first = self.placement_word(vector)?;
        if first == 0 {
            return Ok(0);
        }
        let bytes = self
            .placement_word(vector + 4)?
            .checked_sub(first)
            .filter(|n| *n <= i32::MAX as u32 && n.is_multiple_of(stride))
            .ok_or("invalid vehicle placement vector extent")?;
        Ok(bytes / stride)
    }

    // Unlike a driving step, this changes coordinate spaces without deriving
    // velocity from speed or overwriting a lateral or angular component.
    // Both calls use the mutating vector transform (LS3DF RVA 0x2e920,
    // mafia-re 2a0d9f5 ls3df/I3D/I3d_math.cpp:847-857). It has a different
    // addition order from the centre-of-mass transform below.
    fn rotate_placement_motion(
        &mut self,
        services: &mut CarActorServices,
        field: u32,
    ) -> Result<(), String> {
        let mut scratch = self.storage().scratch;
        let memory = self
            .vehicle_state_mut()
            .and_then(|vehicle| vehicle.car_live_memory(&mut scratch))
            .ok_or("missing vehicle motion during placement")?;
        let base = memory.vehicle_address();
        let mut projection = VehicleBodycolProjection::projected(services.memory_mut(), memory);
        for offset in [ANGULAR_VELOCITY, VELOCITY] {
            transform_in_place(&mut projection, base + offset, base + field)
                .map_err(|e| format!("vehicle placement velocity: {e:?}"))?;
        }
        Ok(())
    }

    // The optional light is fetched only after its projector has moved.
    // mafia-re 2a0d9f5 game/vehicles/C_Vehicle.cpp:1451-1468,1521-1536.
    pub(in crate::car_actor) fn link_placement_lights(
        &self,
        backend: &mut FrameBackend<'_>,
        parent: Option<FrameKey>,
    ) -> Result<(), String> {
        for (vector, stride, projector) in [(LAMPS, 0x20, 8), (PROJECTORS, 0x1c, 4)] {
            for index in (0..self.placement_count(vector, stride)?).rev() {
                let read = |b: &FrameBackend<'_>, field| {
                    let base = self.placement_word(vector)?;
                    b.host()
                        .checked_word(base.wrapping_add(index * stride + field))
                        .map_err(|e| format!("vehicle projector: {e:?}"))
                };
                let first = read(backend, projector)?;
                if vector == LAMPS && (first == 0 || read(backend, 0x14)? & 0x8000_0000 != 0) {
                    continue;
                }
                let link = |b: &mut FrameBackend<'_>, address| {
                    let key = b
                        .frame_key(address)
                        .map_err(|e| format!("vehicle projector frame: {e:?}"))?;
                    b.arena_mut()
                        .link_frame(key, parent, 0)
                        .map_err(|e| format!("vehicle projector LinkTo: {e:?}"))
                };
                link(backend, first)?;
                let light = read(backend, projector + 4)?;
                if light != 0 {
                    link(backend, light)?;
                }
            }
        }
        Ok(())
    }

    pub(crate) fn detach_placement_motion(
        &mut self,
        services: &mut CarActorServices,
        arena: &mut ModelArena,
    ) -> Result<(), String> {
        self.rotate_placement_motion(services, INV_MODEL_ROT_MATRIX)?;
        self.link_placement_lights(&mut services.init_backend(arena, None), None)
    }

    // Both Deactivate and the driver's engine stop use SoundOff.
    pub(crate) fn stop_placement_sounds(&self, arena: &ModelArena) -> Result<(), String> {
        for sound in &self.session_handles().created_sounds {
            let id = arena
                .sound(*sound)
                .map_err(|e| format!("placement sound: {e:?}"))?
                .audio_id();
            arena
                .host_sound_backend()
                .map_err(|e| format!("placement sound backend: {e:?}"))?
                .audio
                .set_sound_playback(id, false, true)
                .map_err(|e| format!("placement SoundOff: {e:?}"))?;
        }
        Ok(())
    }

    pub(crate) fn set_placement_sector(
        &mut self,
        services: &mut CarActorServices,
        arena: &mut ModelArena,
        sector: Option<FrameKey>,
    ) -> Result<(), String> {
        let backend = services.init_backend(arena, None);
        let address = sector
            .map(|key| backend.frame_address(key))
            .transpose()
            .map_err(|e| format!("ResetCar sector: {e:?}"))?
            .unwrap_or(0);
        self.write_vehicle_word(MODEL_SECTOR, address)
    }

    // mafia-re 2a0d9f5 game/vehicles/C_Vehicle.cpp:1476-1496, verified
    // against PC Game RVA 0xc3420..0xc35c5. The inverse destination holds
    // the forward matrix until Inverse runs. Its boolean result is unused.
    pub(crate) fn reset_placement_frame(
        &mut self,
        services: &mut CarActorServices,
        arena: &mut ModelArena,
        actor_frame: FrameKey,
    ) -> Result<(FrameKey, [f32; 3]), String> {
        self.write_vehicle_byte(RESET_AT_REST, 1)?;
        // Reset1 uses the frame retained by Vehicle::Init, even if the
        // actor has since been reattached. Construction-only host actors
        // have just the session's frame, with no separate vehicle model.
        let frame = if self.vehicle_returned_initialized {
            services
                .init_backend(arena, None)
                .frame_key(self.placement_word(MODEL_FRAME)?)
                .map_err(|e| format!("Reset1 model frame: {e:?}"))?
        } else {
            actor_frame
        };
        arena
            .update_frame(frame)
            .map_err(|e| format!("Reset1 Update: {e:?}"))?;
        let model = arena
            .world_matrix(frame)
            .map_err(|e| format!("Reset1 GetMatrix: {e:?}"))?;
        self.write_drive_floats(MODEL_MATRIX, &model.elements)?;
        self.write_drive_floats(INV_MODEL_MATRIX, &model.elements)?;
        let (mut inverse, _) = model
            .inverse()
            .map_err(|e| format!("Reset1 Inverse: {e:?}"))?;
        self.write_drive_floats(INV_MODEL_MATRIX, &inverse.elements)?;
        let mut rotation = model;
        rotation.elements[12..15].fill(0.0);
        inverse.elements[12..15].fill(0.0);
        self.write_drive_floats(MODEL_ROT_MATRIX, &rotation.elements)?;
        self.write_drive_floats(INV_MODEL_ROT_MATRIX, &inverse.elements)?;
        self.write_drive_floats(MODEL_RIGHT, &model.elements[..3])?;
        self.write_drive_floats(MODEL_UP, &model.elements[4..7])?;
        self.write_drive_floats(MODEL_DIR, &model.elements[8..11])?;
        let origin = arena
            .frame_world_position(frame)
            .map_err(|e| format!("Reset1 GetWorldPos: {e:?}"))?;
        self.write_drive_floats(MODEL_POS, &origin)?;
        let centre = self.drive_position_at(&model)?;
        self.write_drive_floats(VEHICLE_POS as u32, &centre)?;
        let parent = arena
            .links(frame)
            .map_err(|e| format!("Reset1 GetParent: {e:?}"))?
            .parent;
        self.set_placement_sector(services, arena, parent)?;
        Ok((frame, centre))
    }

    // PC Game RVA 0xc35a5..0xc3832. The sector here is the cached parent
    // from before SetFrameSectorPos, even if the frame has since moved.
    pub(crate) fn reset_placement_wheels_and_lights(
        &mut self,
        services: &mut CarActorServices,
        arena: &mut ModelArena,
        scene: SceneKey,
    ) -> Result<(), String> {
        self.rotate_placement_motion(services, MODEL_ROT_MATRIX)?;
        let mut backend = services.init_backend(arena, None);
        let up = self
            .known_vehicle_vec3(MODEL_UP as usize)
            .ok_or("Reset1 missing model up")?;
        self.place_wheels(&mut backend, scene, up)?;
        self.write_vehicle_byte(HANDBRAKE_SOUND, 0)?;
        self.write_vehicle_word(CLUTCH, 1.0_f32.to_bits())?;
        self.write_vehicle_word(CLUTCH_SMOOTHED, 1.0_f32.to_bits())?;
        self.write_vehicle_word(SMOKE_TIMER, 0)?;
        self.write_vehicle_byte(DRIVE_WHEEL_GROUNDED, 0)?;
        self.write_vehicle_word(FORWARD, 0)?;
        self.write_vehicle_word(REVERSE, 0)?;
        self.set_drive_horn(false)?;
        self.write_vehicle_byte(SIREN, 0)?;
        self.write_vehicle_word(EXHAUST_TIMER, 0)?;
        let sector = self.placement_word(MODEL_SECTOR as usize)?;
        let key = (sector != 0)
            .then(|| backend.frame_key(sector))
            .transpose()
            .map_err(|e| format!("Reset1 model sector: {e:?}"))?;
        self.link_placement_lights(&mut backend, key)?;
        self.rotate_placed_wheels(&mut backend)
    }

    pub(crate) fn reset_placement_controls(&mut self) -> Result<(), String> {
        self.write_vehicle_byte(WAKE_REQUEST, 1)?;
        self.write_vehicle_word(BRAKE, 0)?;
        self.write_vehicle_word(REVERSE, 0)?;
        self.write_vehicle_word(FORWARD, 0)?;
        self.write_vehicle_word(ENTER_PROTECT, u32::MAX)?;
        self.set_enter_protect_flag(false)?;
        self.session_handles_mut().deactivated = false;
        self.session_handles_mut().pool_entry_protection = false;
        Ok(())
    }

    fn seat_mass_address(&self, index: u32) -> Result<u32, String> {
        Ok(self
            .placement_word(SEATS)?
            .wrapping_add(index * SEAT_BYTES + SEAT_MASS))
    }

    // mafia-re 2a0d9f5 game/vehicles/C_Vehicle.cpp:2020-2021 and
    // game/vehicles/C_Vehicle.h:259-269. PC Game 0x4c5447..0x4c5484
    // initializes these physical seats in reverse order. ResetCar reads
    // their current masses independently of the car's entry points.
    pub(crate) fn init_seat_masses(&self, services: &mut CarActorServices) -> Result<(), String> {
        let memory = services.memory_mut();
        for seat in (0..self.placement_count(SEATS, SEAT_BYTES)?).rev() {
            memory
                .write_word(self.seat_mass_address(seat)?, 0)
                .map_err(|e| format!("GameInit seat mass: {e:?}"))?;
        }
        Ok(())
    }

    fn seat_has_mass(&self, memory: &VehicleFrameMemory, index: u32) -> Result<bool, String> {
        memory
            .checked_word(self.seat_mass_address(index)?)
            .map(|word| f32::from_bits(word) > 0.0)
            .map_err(|e| format!("ResetCar seat mass: {e:?}"))
    }

    fn offer_seat_object(
        &mut self,
        objects: &mut UsingObjects,
        actor: ActorReferenceId,
        seat: u32,
        as_driver: bool,
    ) {
        let object = UsingObjectId::CarSeat {
            actor,
            seat,
            as_driver,
        };
        objects.add_object(UsingObjectEntry {
            object,
            flags: 0,
            frame: None,
        });
        let handles = &mut self.session_handles_mut().using_objects;
        if !handles.contains(&object) {
            handles.push(object);
        }
    }

    // mafia-re 2a0d9f5 game/vehicles/C_car.cpp:2144-2167. S_INPOINT and
    // seat mass are separate live vectors. The action is the GameItem's
    // ammo_loaded at 0x14 + 0x28 + 4 (game/vehicles/C_car.h:477-487,
    // game/tools.h:77-95, game/actors/g_inventory.h:12-20).
    pub(crate) fn offer_placed_seats(
        &mut self,
        services: &mut CarActorServices,
        actor: ActorReferenceId,
        objects: &mut UsingObjects,
    ) -> Result<(), String> {
        let memory = services.memory_mut();
        for seat in (0..self.placement_count(INPOINTS, 0xa0)?).rev() {
            let entry = self.placement_word(INPOINTS)?.wrapping_add(seat * 0xa0);
            if memory
                .read_byte(entry.wrapping_add(0xc))
                .map_err(|e| format!("ResetCar seat: {e:?}"))?
                == 0
            {
                continue;
            }
            let action = if self.seat_has_mass(memory, seat)? {
                USING_ACTION_HIJACK_CAR
            } else if seat < 2 {
                USING_ACTION_GET_IN_FRONT
            } else {
                USING_ACTION_GET_IN_BACK
            };
            memory
                .write_word(entry.wrapping_add(0x40), action as u32)
                .map_err(|e| format!("ResetCar seat action: {e:?}"))?;
            self.offer_seat_object(objects, actor, seat, false);
            if seat == 1 {
                if !self.seat_has_mass(memory, 0)? && !self.seat_has_mass(memory, 1)? {
                    self.offer_seat_object(objects, actor, seat, true);
                } else {
                    let object = UsingObjectId::CarSeat {
                        actor,
                        seat,
                        as_driver: true,
                    };
                    objects.del_object(object)?;
                    self.session_handles_mut()
                        .using_objects
                        .retain(|entry| *entry != object);
                }
            }
            self.set_seat_listed(seat, true)?;
        }
        Ok(())
    }

    pub(crate) fn mark_placement_shadow_on(&mut self) -> Result<(), String> {
        self.write_vehicle_byte(SHADOW_ON, 1)
    }

    pub(crate) fn reset_placement_direction(&mut self) -> Result<[f32; 3], String> {
        self.write_vehicle_word(DEATH_FADE_TIME, 0)?;
        self.write_vehicle_word(COLLISION_ACTOR, 0)?;
        self.known_vehicle_vec3(MODEL_DIR as usize)
            .ok_or_else(|| "ResetCar missing model direction".into())
    }

    pub(crate) fn finish_placement(&mut self) -> Result<(), String> {
        self.write_vehicle_byte(IN_TUNNEL, 0)?;
        self.write_vehicle_byte(COLLIDED, 0)?;
        self.write_vehicle_byte(SOUNDS_ON, 1)?;
        self.write_vehicle_byte(SOUNDS_ENABLED, 1)
    }

    // CHANGE_MISSION follows ResetCar with Reset(speed, true) only for
    // nonnegative requests. The latter overrides Reset1's at-rest flag and
    // supplies forward motion in the new model basis. mafia-re 2a0d9f5
    // game/vehicles/C_car.cpp:2055-2062, C_Vehicle.cpp:1549-1660.
    pub(crate) fn reset_arrival_motion(&mut self, speed: f32) -> Result<(), String> {
        self.write_vehicle_byte(RESET_AT_REST, u8::from(speed == 0.0))?;
        self.write_drive_floats(ANGULAR_VELOCITY, &[0.0; 3])?;
        self.set_gear(1)?;
        if speed == 0.0 {
            return self.disable_drive();
        }
        self.publish_drive_power(0.0)?;
        self.start_drive_engine()?;
        let direction = self
            .known_vehicle_vec3(MODEL_DIR as usize)
            .ok_or("Reset missing model direction")?;
        self.set_drive_motion(speed, direction)
    }

    #[cfg(test)]
    pub(crate) fn placement_at_rest(&self) -> bool {
        self.known_vehicle_range(RESET_AT_REST as usize, 1).unwrap()[0] != 0
    }

    #[cfg(test)]
    pub(crate) fn placement_velocity(&self) -> [f32; 3] {
        self.known_vehicle_vec3(VELOCITY as usize).unwrap()
    }
}
