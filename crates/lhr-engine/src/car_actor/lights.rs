//! Light requests and the manual main-light switch belong to the live car.
#![forbid(unsafe_code)]

use super::{CarActorServices, CarActorState, FrameKey, ModelArena};
use crate::car_actor_methods::{
    CAR_MAX_STEP, VEHDETAIL_LIGHTS, VEHDETAIL_PROJECTORS, VEHDETAIL_PROJECTOR_LIGHTS,
};
use crate::vehicle_init::{
    vehicle_game_init_resource_dependency, VehicleGameInitResourceDependency,
};
use crate::vehicle_small_accessors::{
    vehicle_set_main_lights, vehicle_set_projectors, LIGHTTYPE_REAR, VLIGHT_BRAKE_AUTO,
    VLIGHT_INDICATOR_AUTO, VLIGHT_MAIN, VLIGHT_PROJECTORS, VLIGHT_REVERSE_AUTO,
};

// mafia-re 2a0d9f5 game/vehicles/C_Vehicle.h:1632-1633 and
// game/vehicles/C_car.h:835. Offsets relative to the embedded vehicle.
const LIGHTS: u32 = 0x11c;
const OLD_LIGHTS: u32 = 0x120;
const MAIN_LIGHTS_MANUAL: u32 = 0x217c - 0x70;
const IN_TUNNEL: u32 = 0x20d4 - 0x70;
const HIDDEN_BY_CAMERA: usize = 0x2119 - 0x70;
const NO_PROJECTOR_LIGHTS: usize = 0x20b3 - 0x70;
const UNBREAKABLE: usize = 0x20fc - 0x70;
const MODEL_SECTOR: usize = 0xac;
const MODEL_FRAME: usize = 0x34c;
const LAMPS: usize = 0x100;
const LAMP_BYTES: u32 = 0x20;
const ENGINE_ON: u32 = 0xc2c;
const BRAKE_VALUE: u32 = 0x5b8;
const STEERING: u32 = 0x628;

impl CarActorState {
    // The session GameInit shares the same initial requests as the full
    // vehicle owner (mafia-re 2a0d9f5 game/vehicles/C_car.cpp:1053-1067,1134-1136,1160-1167).
    pub(crate) fn reset_light_controls(&mut self, night: bool) -> Result<(), String> {
        let automatic = VLIGHT_INDICATOR_AUTO | VLIGHT_BRAKE_AUTO | VLIGHT_REVERSE_AUTO;
        self.store_light_requests(automatic | if night { VLIGHT_PROJECTORS } else { 0 })?;
        self.write_vehicle_word(OLD_LIGHTS, 0)?;
        // These are also read by DoLights on the first frame, before
        // a driver has supplied brake or steering input.
        self.write_vehicle_word(BRAKE_VALUE, 0)?;
        self.write_vehicle_word(STEERING, 0)?;
        self.write_vehicle_byte(ENGINE_ON, 0)?;
        self.set_axis(0)?;
        self.write_vehicle_word(UNBREAKABLE as u32, 0)?;
        self.write_vehicle_byte(NO_PROJECTOR_LIGHTS as u32, 0)?;
        self.write_vehicle_byte(IN_TUNNEL, 0)?;
        self.write_vehicle_byte(HIDDEN_BY_CAMERA as u32, 0)?;
        self.set_main_lights_manual(false)
    }

    pub(crate) fn owns_light_frames(&self) -> bool {
        self.game_init_entered()
            && self.known_vehicle_word(LAMPS).is_some_and(|first| {
                first != 0
                    && self
                        .known_vehicle_word(LAMPS + 4)
                        .is_some_and(|end| end > first)
            })
    }

    pub(crate) fn set_driver_light_inputs(
        &mut self,
        braking: bool,
        steering: f32,
    ) -> Result<(), String> {
        self.write_vehicle_word(BRAKE_VALUE, if braking { 1_f32.to_bits() } else { 0 })?;
        self.write_vehicle_word(STEERING, steering.to_bits())
    }

    pub(crate) fn light_requests(&self) -> Result<u32, String> {
        self.known_vehicle_word(LIGHTS as usize)
            .ok_or_else(|| "vehicle light requests unavailable".into())
    }

    pub(crate) fn store_light_requests(&mut self, requests: u32) -> Result<(), String> {
        self.write_vehicle_word(LIGHTS, requests)
    }

    pub(crate) fn main_lights_manual(&self) -> Result<bool, String> {
        self.known_vehicle_range(MAIN_LIGHTS_MANUAL as usize, 1)
            .map(|bytes| bytes[0] != 0)
            .ok_or_else(|| "car manual light switch unavailable".into())
    }

    pub(crate) fn set_main_lights_manual(&mut self, manual: bool) -> Result<(), String> {
        self.write_vehicle_byte(MAIN_LIGHTS_MANUAL, u8::from(manual))
    }

    // Only the three light detail bits belong to this pass. C_car::Update
    // tests distance before applying axis and unbreakable. The recording
    // assignment then overrides all three (PC Game 0x41fb70..0x41febd).
    pub(crate) fn select_light_detail(
        &mut self,
        position: [f32; 3],
        camera: Option<[f32; 3]>,
        driving: bool,
        recording: bool,
    ) -> Result<(), String> {
        const VISUAL: u32 = VEHDETAIL_LIGHTS | VEHDETAIL_PROJECTORS;
        const MASK: u32 = VISUAL | VEHDETAIL_PROJECTOR_LIGHTS;
        let current = self.detail_flags().ok_or("missing light detail flags")?;
        if recording {
            return self.set_detail_flags((current & !MASK) | VISUAL);
        }
        // A host scene without an active camera retains its visual detail.
        let mut bits = current & VISUAL;
        if let Some(eye) = camera {
            let d = [
                position[0] - eye[0],
                position[1] - eye[1],
                position[2] - eye[2],
            ];
            let distance = crate::native_transform::vector_square(d);
            bits = if distance < 10_000.0 {
                VISUAL
            } else if distance < 22_500.0 {
                VEHDETAIL_LIGHTS
            } else {
                0
            };
        }
        if bits & VEHDETAIL_PROJECTORS != 0
            && driving
            && !self.v_seats.is_empty()
            && self
                .known_vehicle_range(NO_PROJECTOR_LIGHTS, 1)
                .ok_or("missing projector light switch")?[0]
                == 0
        {
            bits |= VEHDETAIL_PROJECTOR_LIGHTS;
        }
        let axis = self.axis().ok_or("missing detail overrides")? as u32;
        let excluded = self
            .known_vehicle_word(UNBREAKABLE)
            .ok_or("missing detail exclusions")?;
        self.set_detail_flags((current & !MASK) | ((bits | axis) & !excluded & MASK))
    }

    pub(crate) fn lighting_model(
        &self,
        services: &mut CarActorServices,
        arena: &mut ModelArena,
        actor_frame: FrameKey,
    ) -> Result<FrameKey, String> {
        if !self.vehicle_returned_initialized {
            return Ok(actor_frame);
        }
        services
            .init_backend(arena, None)
            .frame_key(
                self.known_vehicle_word(MODEL_FRAME)
                    .ok_or("missing vehicle model")?,
            )
            .map_err(|e| format!("DoLights model: {e:?}"))
    }

    fn in_tunnel(&self) -> Result<bool, String> {
        self.known_vehicle_range(IN_TUNNEL as usize, 1)
            .map(|bytes| bytes[0] != 0)
            .ok_or_else(|| "car tunnel flag unavailable".into())
    }

    pub(crate) fn visible_to_lights(
        &self,
        arena: &ModelArena,
        model: FrameKey,
    ) -> Result<bool, String> {
        Ok(arena
            .graph
            .frame_is_on(model)
            .map_err(|e| format!("DoLights IsOn: {e:?}"))?
            || self
                .known_vehicle_range(HIDDEN_BY_CAMERA, 1)
                .ok_or("car camera flag unavailable")?[0]
                != 0)
    }

    // These setters run *inside* the active car pass. Their wake callback
    // only applies to inactive cars. PC Game 0x420e35..0x420ef5.
    pub(crate) fn prepare_main_lights(
        &mut self,
        automatic: Option<bool>,
        driver: Option<bool>,
        engine: bool,
    ) -> Result<(), String> {
        let requested = match driver {
            Some(on) => Some(on),
            None if !self.main_lights_manual()? && !self.in_tunnel()? => automatic,
            None => None,
        };
        if let Some(on) = requested {
            self.store_light_requests(vehicle_set_main_lights(self.light_requests()?, on).0)?;
        }
        if !engine {
            self.write_vehicle_word(BRAKE_VALUE, 0)?;
        }
        Ok(())
    }

    // C_car::Update checks the sector *after* DoLights. These requests
    // first affect the next vehicle update. PC Game 0x420ef5..0x420ff5.
    pub(crate) fn finish_main_lights(
        &mut self,
        changed_sector: Option<&[u8]>,
        night: bool,
        engine: bool,
        visible: bool,
    ) -> Result<(), String> {
        if let Some(name) = changed_sector {
            if name == b"sector tunelmnh" {
                if engine {
                    self.write_vehicle_byte(IN_TUNNEL, 1)?;
                }
            } else {
                if !night {
                    self.store_light_requests(vehicle_set_projectors(self.light_requests()?, 0).0)?;
                }
                self.write_vehicle_byte(IN_TUNNEL, 0)?;
                self.set_main_lights_manual(false)?;
            }
        }
        if self.in_tunnel()? && !self.main_lights_manual()? && visible {
            let requests = vehicle_set_main_lights(self.light_requests()?, true).0;
            self.store_light_requests(vehicle_set_projectors(requests, VLIGHT_PROJECTORS).0)?;
        }
        Ok(())
    }

    // Reuse the projected DoLights over the car's own lamp and projector
    // vectors. PC Game 0x4e0a8e..0x4e0ab9, 0x4e1205..0x4e1211, 0x4e140b..0x4e143d.
    pub(crate) fn update_light_frames(
        &mut self,
        services: &mut CarActorServices,
        arena: &mut ModelArena,
        model: FrameKey,
        elapsed_ms: u32,
    ) -> Result<Option<FrameKey>, String> {
        let parent = arena
            .links(model)
            .map_err(|e| format!("DoLights parent: {e:?}"))?
            .parent;
        if self.known_vehicle_word(MODEL_SECTOR).is_none() {
            self.set_placement_sector(services, arena, parent)?;
        }
        let previous = self.known_vehicle_word(MODEL_SECTOR);
        services.with_precision(|services| {
            // C_car clamps to 83 ms (0x41fb5f), then C_Vehicle raises zero to one.
            let seconds =
                crate::native_precision::mul(elapsed_ms.clamp(1, CAR_MAX_STEP) as f32, 0.001_f32);
            self.light_resource(
                services,
                arena,
                VehicleGameInitResourceDependency::DoLights {
                    seconds: seconds.to_bits(),
                },
            )
        })?;
        self.set_placement_sector(services, arena, parent)?;
        let detail = self.detail_flags().ok_or("missing light detail flags")?;
        self.write_vehicle_word(0xc6c, detail)?;
        Ok(parent.filter(|_| self.known_vehicle_word(MODEL_SECTOR) != previous))
    }

    fn light_resource(
        &mut self,
        services: &mut CarActorServices,
        arena: &mut ModelArena,
        operation: VehicleGameInitResourceDependency,
    ) -> Result<(), String> {
        let mut scratch = self.storage().scratch;
        let stack = scratch.address;
        let memory = self
            .vehicle_state_mut()
            .and_then(|state| state.car_live_memory(&mut scratch))
            .ok_or("missing vehicle for light update")?;
        let vehicle = memory.vehicle_address();
        let mut backend = services.init_backend(arena, None);
        vehicle_game_init_resource_dependency(&mut backend, memory, vehicle, stack, operation)
            .map_err(|error| format!("vehicle {operation:?}: {error:?}"))
    }

    // Deactivate detaches both effects without changing the requests.
    // GameDone clears the requests and removes the lights from sectors.
    // mafia-re 2a0d9f5 game/vehicles/C_Vehicle.cpp:1454-1468,2093-2096.
    pub(crate) fn detach_light_frames(
        &self,
        services: &mut CarActorServices,
        arena: &mut ModelArena,
    ) -> Result<(), String> {
        self.link_placement_lights(&mut services.init_backend(arena, None), None)
    }

    pub(crate) fn finish_light_frames(
        &mut self,
        services: &mut CarActorServices,
        arena: &mut ModelArena,
    ) -> Result<(), String> {
        if self.known_vehicle_word(OLD_LIGHTS as usize).is_none() {
            return Ok(()); // GameInit stopped before reaching the lights.
        }
        self.store_light_requests(0)?;
        services.with_precision(|services| {
            self.light_resource(
                services,
                arena,
                VehicleGameInitResourceDependency::DoLights {
                    seconds: 0.1_f32.to_bits(),
                },
            )?;
            self.light_resource(
                services,
                arena,
                VehicleGameInitResourceDependency::RemoveProjectors,
            )
        })
    }

    // The host HUD counts visible main-light billboards, never their
    // transform markers or the two projected effects.
    pub(crate) fn lit_main_lamps(
        &self,
        services: &mut CarActorServices,
        arena: &mut ModelArena,
    ) -> Result<usize, String> {
        if self.light_requests()? & VLIGHT_MAIN == 0 || !self.owns_light_frames() {
            return Ok(0);
        }
        let backend = services.init_backend(arena, None);
        let first = self.known_vehicle_word(LAMPS).ok_or("missing lamps")?;
        let end = self
            .known_vehicle_word(LAMPS + 4)
            .ok_or("missing lamp end")?;
        let mut lit = 0;
        for record in (first..end).step_by(LAMP_BYTES as usize) {
            let word = |offset| {
                backend
                    .host()
                    .checked_word(record + offset)
                    .map_err(|e| format!("lamp record: {e:?}"))
            };
            if word(0x10)? as u16 == LIGHTTYPE_REAR {
                let billboard = word(4)?;
                if billboard != 0 {
                    let frame = backend
                        .frame_key(billboard)
                        .map_err(|e| format!("lamp: {e:?}"))?;
                    lit += usize::from(
                        backend
                            .arena()
                            .graph
                            .frame_is_on(frame)
                            .map_err(|e| format!("lamp IsOn: {e:?}"))?,
                    );
                }
            }
        }
        Ok(lit)
    }

    // Give a construction-only test actor the same owned vector as Init.
    // The vehicle destructor releases the allocation, projectors and lights.
    #[cfg(test)]
    pub(crate) fn install_test_lamps(
        &mut self,
        services: &mut CarActorServices,
        arena: &mut ModelArena,
        records: &[(u16, [FrameKey; 4])],
    ) {
        use crate::vehicle_init::VehicleInitBackend;
        assert_eq!(self.known_vehicle_word(LAMPS), Some(0));
        let bytes = LAMP_BYTES * records.len() as u32;
        let first = services.memory_mut().allocate(bytes).unwrap();
        let mut backend = services.init_backend(arena, None);
        for (i, &(kind, frames)) in records.iter().enumerate() {
            let record = first + i as u32 * LAMP_BYTES;
            let [source, billboard, projector, light] =
                frames.map(|frame| backend.frame_address(frame).unwrap());
            for (j, value) in [
                source,
                billboard,
                projector,
                light,
                u32::from(kind),
                0,
                0,
                0,
            ]
            .into_iter()
            .enumerate()
            {
                backend
                    .host_mut()
                    .write_word(record + j as u32 * 4, value)
                    .unwrap();
            }
        }
        self.write_vehicle_word(LAMPS as u32, first).unwrap();
        self.write_vehicle_word(LAMPS as u32 + 4, first + bytes)
            .unwrap();
        self.write_vehicle_word(LAMPS as u32 + 8, first + bytes)
            .unwrap();
    }
}
