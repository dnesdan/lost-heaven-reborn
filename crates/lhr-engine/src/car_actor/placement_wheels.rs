//! Wheel storage for the vehicle reset used by actor placement.
#![forbid(unsafe_code)]

use super::*;
use crate::native_precision::{add, mul};
use crate::scene_ownership::SceneKey;
use crate::vehicle_frame_backend::VehicleFrameBackend;

// mafia-re 2a0d9f5 game/vehicles/C_Vehicle.h:88-154 and
// game/vehicles/C_Vehicle.cpp:1497-1513. PC Game 0x4c35c5..0x4c370c
// clears the ground reference before storing the masked flags.
const WORLD_POS: u32 = 0x1c;
const CONTACT_POS: u32 = 0x28;
const GROUND_COLL: u32 = 0x124;
const SLAIFS: u32 = 0x12c;
const SLAIF_BYTES: u32 = 0x14;
const ROLL_DIRECTION: u32 = 0x58;
const ROLL_TRAVEL: u32 = 0x64;
const ROLL_ANGLE: u32 = 0x114;
const BEND_ANGLE: u32 = 0x188;
const WHEEL_ENERGY: u32 = 0x18c;
const MAX_WHEEL_ENERGY: u32 = 0x190;

impl Wheel {
    fn write_word(
        &self,
        memory: &mut VehicleFrameMemory,
        field: u32,
        value: u32,
    ) -> Result<(), String> {
        memory
            .write_word(self.0.wrapping_add(field), value)
            .map_err(|e| format!("vehicle wheel field {field:#x}: {e:?}"))
    }

    fn write_position(
        &self,
        memory: &mut VehicleFrameMemory,
        field: u32,
        point: [f32; 3],
    ) -> Result<(), String> {
        for (i, value) in point.into_iter().enumerate() {
            self.write_word(memory, field + 4 * i as u32, value.to_bits())?;
        }
        Ok(())
    }

    fn place(
        &self,
        backend: &mut VehicleFrameBackend<'_, VehicleFrameMemory>,
        scene: SceneKey,
        up: [f32; 3],
    ) -> Result<(), String> {
        let frame = backend
            .frame_key(self.word(backend.host(), WHEEL_FRAME)?)
            .map_err(|e| format!("Reset1 wheel frame: {e:?}"))?;
        let pos = backend
            .arena_mut()
            .frame_world_position(frame)
            .map_err(|e| format!("Reset1 wheel GetWorldPos: {e:?}"))?;
        let down = -f32::from_bits(self.word(backend.host(), RADIUS)?);
        self.write_position(backend.host_mut(), WORLD_POS, pos)?;
        let contact = std::array::from_fn(|i| add(pos[i], mul(up[i], down)));
        self.write_position(backend.host_mut(), CONTACT_POS, contact)?;

        let first = self.word(backend.host(), SLAIFS)?;
        if first != 0 {
            let bytes = self
                .word(backend.host(), SLAIFS + 4)?
                .checked_sub(first)
                .filter(|n| *n <= i32::MAX as u32 && n.is_multiple_of(SLAIF_BYTES))
                .ok_or("Reset1 invalid skid mark extent")?;
            for index in (0..bytes / SLAIF_BYTES).rev() {
                for field in [0, 8] {
                    let base = self.word(backend.host(), SLAIFS)?;
                    let address = backend
                        .host()
                        .checked_word(base.wrapping_add(index * SLAIF_BYTES + field))
                        .map_err(|e| format!("Reset1 skid mark: {e:?}"))?;
                    let model = backend
                        .frame_key(address)
                        .map_err(|e| format!("Reset1 skid mark frame: {e:?}"))?;
                    let sector = backend
                        .arena()
                        .scene_primary_sector(scene)
                        .map_err(|e| format!("Reset1 primary sector: {e:?}"))?;
                    backend
                        .arena_mut()
                        .link_frame(model, Some(sector.frame()), 0)
                        .map_err(|e| format!("Reset1 skid mark LinkTo: {e:?}"))?;
                }
            }
        }
        // Clear collision, damage, recorded skid, spinning and skidding.
        // A wheel that dropped out is still missing after the reset.
        let keep = self.word(backend.host(), FLAGS)? & 0xeeff_ff67;
        self.write_word(backend.host_mut(), GROUND_COLL, 0)?;
        self.set_flags(backend.host_mut(), keep)
    }
}

impl CarActorState {
    // The session initializes its cars without the full vehicle GameInit
    // worker. Establish wheel motion here, before any script can run Reset1.
    // Reset1 itself consumes existing travel and angle. It must not clear
    // them on a second placement. PC Game 0x4c4e9d..0x4c4f82, checked against
    // mafia-re 2a0d9f5 game/vehicles/C_Vehicle.cpp:1919-1942.
    pub(crate) fn init_wheel_motion(
        &self,
        services: &mut CarActorServices,
        arena: &mut ModelArena,
    ) -> Result<(), String> {
        let mut backend = services.init_backend(arena, None);
        for index in (0..self.wheel_count()?).rev() {
            let wheel = self.wheel(backend.host(), index)?;
            let frame = backend
                .frame_key(wheel.word(backend.host(), WHEEL_FRAME)?)
                .map_err(|e| format!("GameInit wheel frame: {e:?}"))?;
            let pos = backend
                .arena_mut()
                .frame_world_position(frame)
                .map_err(|e| format!("GameInit wheel GetWorldPos: {e:?}"))?;
            wheel.write_position(backend.host_mut(), WORLD_POS, pos)?;
            let flags = wheel.word(backend.host(), FLAGS)? & 0x2eff_ff07;
            wheel.set_flags(backend.host_mut(), flags)?;
            wheel.write_position(backend.host_mut(), ROLL_DIRECTION, [0.; 3])?;
            wheel.write_word(backend.host_mut(), ROLL_ANGLE, 0)?;
            wheel.write_word(backend.host_mut(), GROUND_COLL, 0)?;
            let frame = backend
                .frame_key(wheel.word(backend.host(), WHEEL_FRAME)?)
                .map_err(|e| format!("GameInit wheel visibility: {e:?}"))?;
            backend
                .arena_mut()
                .set_frame_on(frame, 1)
                .map_err(|e| format!("GameInit wheel SetOn: {e:?}"))?;
            wheel.write_position(backend.host_mut(), ROLL_TRAVEL, [0.; 3])?;
        }
        Ok(())
    }

    // InitDamage visits the wheel array forwards. UpdateRotationWheels
    // reads this angle even on an undamaged car.
    // mafia-re 2a0d9f5 game/vehicles/C_Vehicle_effects.cpp:316-325.
    pub(crate) fn init_wheel_damage(&self, services: &mut CarActorServices) -> Result<(), String> {
        let memory = services.memory_mut();
        let mut index = 0;
        while index < self.wheel_count()? {
            self.wheel(memory, index)?
                .write_word(memory, BEND_ANGLE, 0)?;
            let wheel = self.wheel(memory, index)?;
            let full = wheel.word(memory, MAX_WHEEL_ENERGY)?;
            wheel.write_word(memory, WHEEL_ENERGY, full)?;
            index += 1;
        }
        Ok(())
    }

    pub(in crate::car_actor) fn place_wheels(
        &self,
        backend: &mut VehicleFrameBackend<'_, VehicleFrameMemory>,
        scene: SceneKey,
        up: [f32; 3],
    ) -> Result<(), String> {
        let mut index = 0;
        while index < self.wheel_count()? {
            self.wheel(backend.host(), index)?
                .place(backend, scene, up)?;
            index += 1;
        }
        Ok(())
    }

    pub(in crate::car_actor) fn rotate_placed_wheels(
        &mut self,
        backend: &mut VehicleFrameBackend<'_, VehicleFrameMemory>,
    ) -> Result<(), String> {
        if self.wheel_count()? == 0 {
            return Ok(());
        }
        let vehicle = self.vehicle_state_mut().ok_or("Reset1 missing vehicle")?;
        vehicle
            .known_bytes()
            .ok_or("Reset1 wheel rotation requires initialized storage")?;
        vehicle
            .wheel_pose()
            .update_rotation_wheels(1.0, backend)
            .map_err(|e| format!("Reset1 UpdateRotationWheels: {e:?}"))
    }
}

#[cfg(test)]
impl CarActorState {
    // A real frame and a checked S_wheel allocation. Leave roll_travel
    // and bend_angle unreadable until their GameInit owners write them.
    pub(crate) fn install_placement_test_wheel(
        &mut self,
        services: &mut CarActorServices,
        arena: &mut ModelArena,
        key: crate::frame_transform::FrameKey,
    ) {
        assert_eq!(self.wheel_count().unwrap(), 0);
        let frame = services
            .init_backend(arena, None)
            .frame_address(key)
            .unwrap();
        let memory = services.memory_mut();
        let order = memory.allocate(4).unwrap();
        let wheel = Wheel(memory.allocate(0x1d4).unwrap());
        memory.write_word(order, wheel.0).unwrap();
        for (field, value) in [
            (WHEEL_FRAME, frame),
            (RADIUS, 0.5f32.to_bits()),
            (MAX_WHEEL_ENERGY, 25f32.to_bits()),
            (FLAGS, WHEELF_COLLISION | WHEELF_DROPPED_OUT),
            (SLAIFS, 0),
        ] {
            wheel.write_word(memory, field, value).unwrap();
        }
        for field in [ROLL_TRAVEL + 8, BEND_ANGLE] {
            assert!(wheel.word(memory, field).is_err());
        }
        for ratio in [0x56c, 0x570, 0x574] {
            self.write_vehicle_word(ratio, 1f32.to_bits()).unwrap();
        }
        self.write_vehicle_word(WHEEL_ORDER as u32, order).unwrap();
        self.write_vehicle_word(WHEEL_COUNT as u32, 1).unwrap();
    }

    pub(crate) fn start_test_wheel_roll(&self, services: &mut CarActorServices) {
        let memory = services.memory_mut();
        let wheel = self.wheel(memory, 0).unwrap();
        assert_eq!(wheel.word(memory, FLAGS).unwrap(), 0);
        assert_eq!(wheel.word(memory, WHEEL_ENERGY).unwrap(), 25f32.to_bits());
        assert_eq!(wheel.word(memory, BEND_ANGLE).unwrap(), 0);
        assert_eq!(wheel.word(memory, ROLL_ANGLE).unwrap(), 0);
        for vector in [ROLL_DIRECTION, ROLL_TRAVEL] {
            for offset in [0, 4, 8] {
                assert_eq!(wheel.word(memory, vector + offset).unwrap(), 0);
            }
        }
        wheel
            .write_position(memory, ROLL_DIRECTION, [0., 0., 1.])
            .unwrap();
        wheel
            .write_position(memory, ROLL_TRAVEL, [0., 0., 0.25])
            .unwrap();
        wheel
            .write_word(memory, ROLL_ANGLE, 0.75f32.to_bits())
            .unwrap();
    }

    pub(crate) fn remove_placement_test_wheel(&mut self, services: &mut CarActorServices) -> f32 {
        let memory = services.memory_mut();
        let wheel = self.wheel(memory, 0).unwrap();
        let angle = f32::from_bits(wheel.word(memory, ROLL_ANGLE).unwrap());
        for offset in [0, 4, 8] {
            assert_eq!(wheel.word(memory, ROLL_TRAVEL + offset).unwrap(), 0);
        }
        memory.free(wheel.0).unwrap();
        memory
            .free(self.known_vehicle_word(WHEEL_ORDER).unwrap())
            .unwrap();
        self.write_vehicle_word(WHEEL_ORDER as u32, 0).unwrap();
        self.write_vehicle_word(WHEEL_COUNT as u32, 0).unwrap();
        angle
    }
}

#[test]
fn wheel_placement_moves_each_skid_model_before_retiring_the_ground_contact() {
    for broken_second in [true, false] {
        let mut arena = ModelArena::default();
        let scene = arena.construct_scene_owner_prefix().unwrap();
        let primary = arena.scene_primary_sector(scene).unwrap().frame();
        let [frame, mark, continuation] = [(); 3].map(|_| arena.create_model().unwrap().root());
        arena.set_frame_position(frame, [5., 1., -2.]).unwrap();
        let mut memory = VehicleFrameMemory::default();
        let wheel = Wheel(memory.allocate(0x1d4).unwrap());
        let marks = memory.allocate(SLAIF_BYTES).unwrap();
        let mut backend = VehicleFrameBackend::new(&mut arena, &mut memory);
        let wheel_key = backend.frame_address(frame).unwrap();
        let first = backend.frame_address(mark).unwrap();
        let second = if broken_second {
            0
        } else {
            backend.frame_address(continuation).unwrap()
        };
        for (field, value) in [
            (WHEEL_FRAME, wheel_key),
            (RADIUS, 0.75f32.to_bits()),
            (SLAIFS, marks),
            (SLAIFS + 4, marks + SLAIF_BYTES),
            (FLAGS, u32::MAX),
            (GROUND_COLL, 0x1234),
        ] {
            backend
                .host_mut()
                .write_word(wheel.0 + field, value)
                .unwrap();
        }
        backend.host_mut().write_word(marks, first).unwrap();
        backend.host_mut().write_word(marks + 8, second).unwrap();
        let result = wheel.place(&mut backend, scene, [0., 0., -1.]);
        assert_eq!(result.is_err(), broken_second);
        let point = |field: u32| {
            [0, 4, 8].map(|offset| f32::from_bits(wheel.word(&memory, field + offset).unwrap()))
        };
        assert_eq!(point(WORLD_POS), [5., 1., -2.]);
        assert_eq!(point(CONTACT_POS), [5., 1., -1.25]);
        assert_eq!(arena.links(mark).unwrap().parent, Some(primary));
        if broken_second {
            assert!(result.unwrap_err().contains("skid mark frame"));
            assert_eq!(arena.links(continuation).unwrap().parent, None);
            assert_eq!(wheel.word(&memory, GROUND_COLL).unwrap(), 0x1234);
            assert_eq!(wheel.word(&memory, FLAGS).unwrap(), u32::MAX);
        } else {
            assert_eq!(arena.links(continuation).unwrap().parent, Some(primary));
            assert_eq!(wheel.word(&memory, GROUND_COLL).unwrap(), 0);
            assert_eq!(wheel.word(&memory, FLAGS).unwrap(), 0xeeff_ff67);
        }
        memory.free(marks).unwrap();
        memory.free(wheel.0).unwrap();
        assert_eq!(memory.allocations().count(), 0);
    }
}
