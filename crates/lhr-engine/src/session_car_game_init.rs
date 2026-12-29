//! Session-level `C_car::GameInit` (`0x41ed00`), `C_car::GameDone` (`0x41f5e0`),
//! `C_car::DeactivateCar` (`0x422ad0`), `C_car::SetEnterProtect` (`0x429580`),
//! and terminal `release_cars_host` cleanup over [`MissionLoadSession`].
//!
//! Verified against pinned PC `Game.exe`
//! (`08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`, base
//! `0x400000`) and corroborated by `mafia-re` (`c894500`,
//! `game/vehicles/C_car.cpp` and `game/vehicles/C_Vehicle.cpp`).
#![forbid(unsafe_code)]

use super::MissionLoadSession;
use crate::actor_world::{debustize_frame, ActorVtable, ACTSTATE_ACTIVE};
use crate::car_actor::calm::{CalmVehicleReport, VEHF_AWAKE};
use crate::car_actor::level_table_host::InstallationLevelTableHost;
use crate::car_actor::CarActorState;
use crate::driver_scene::DriverSceneOwner;
use crate::frame_shadow::UnownedShadowTextures;
use crate::frame_transform::FrameKey;
use crate::game_collision::{
    DynamicCollisionKey, DynamicCollisionMatrix, DynamicCollisionObject, DYNCOLLF_LOWER,
    DYNCOLLF_UPPER, DYNCOLLF_VEHICLE, DYNCOLL_OBB,
};
use crate::game_housekeeping::{
    add_frame_for_shadow_live, del_frame_for_shadow_live, lightness_add_live, lightness_del_live,
    ShadowFrameOwners, LIGHTNESSF_SUBTREE,
};
use crate::model_loading::ModelArena;
use crate::native_precision::{add, mul, sqrt, sub};
use crate::native_transform::SMatrix;
use crate::scene_ownership::SceneKey;
use crate::scene_resources::SceneResources;
use crate::script_scheduler::{ActorReferenceId, FrameReferenceId};
use crate::using_object::{UsingObjectEntry, UsingObjectId};
use crate::vehicle_init::{VehicleComponentTailScratch, VEHICLE_INIT_STACK_BYTES};

/// Non-overlapping scratch stack inside `CarActorServices`' mapped `[0x7f0000, 0x7ffe30)`
/// region for `C_car::LoadLevelTables` (`0x41e270`), covering `[stack - 0x14, stack + 0x22b0)`.
const CAR_LEVEL_TABLE_STACK: u32 = 0x007f_1000;
/// Scratch address for projected `VehicleComponentTailMemory` borrows, disjoint from
/// `CAR_LEVEL_TABLE_STACK` and `CarActorState::INIT_STACK`.
const CAR_GAME_INIT_SCRATCH: u32 = 0x007f_c000;
/// `C_Vehicle::Deactivate` flag: turn skid mark models off (`VEHDEACT_SLAIFS_OFF`).
const VEHDEACT_SLAIFS_OFF: i32 = 0x1;
/// `C_Vehicle::Deactivate` flag: unlink skid mark models (`VEHDEACT_UNLINK`).
const VEHDEACT_UNLINK: i32 = 0x2;
/// `C_game::AddFrameForShadow` `type1` selecting `car_shadow_items` (`C_car::ShadowCarOn`).
const CAR_SHADOW_LIST_TYPE: i32 = 1;
/// Preferred `type2` fallback index in `shadow_temp` (`C_car::ShadowCarOn` passes `4`,
/// `models\alfaS.i3d`, when the full 43-entry `INIT_SHADOW_MODELS` table is loaded).
const CAR_SHADOW_DEFAULT_TEMPLATE: i32 = 4;

// Vehicle-relative offsets (relative to `vehicle = car + 0x70`).
const VEH_OFF_VEHICLE_FLAGS: u32 = 0x1a4;
const VEH_OFF_MODEL_POS: u32 = 0x320;
const VEH_OFF_VELOCITY_DIR: u32 = 0x358;
const VEH_OFF_BOX_MIN: u32 = 0x364;
const VEH_OFF_BOX_MAX: u32 = 0x370;
const VEH_OFF_WORLD_POS: u32 = 0x398;
const VEH_OFF_CENTER_OF_MASS: u32 = 0x3f8;
const VEH_OFF_ANGULAR_VELOCITY: u32 = 0x420;
const VEH_OFF_SPEED: u32 = 0x59c;
const VEH_OFF_MODEL_DIR: u32 = 0xc3c;
const VEH_OFF_MODEL_RIGHT: u32 = 0xc48;
const VEH_OFF_MODEL_UP: u32 = 0xc54;
const VEH_OFF_WAKE_REQUEST: u32 = 0xc60;
const VEH_OFF_MODEL_MATRIX: u32 = 0xce8;
const VEH_OFF_INV_MODEL_MATRIX: u32 = 0xd28;
const VEH_OFF_MODEL_ROT_MATRIX: u32 = 0xd68;
const VEH_OFF_INV_MODEL_ROT_MATRIX: u32 = 0xda8;
const VEH_OFF_VELOCITY: u32 = 0x1f90;
// Car-tail offsets relative to `vehicle = car + 0x70`.
const VEH_OFF_CAR_ACTUAL_LEVEL: u32 = 0x213c; // car + 0x21ac
const VEH_OFF_CAR_V_LEVELS_BEGIN: u32 = 0x2144; // car + 0x21b4
const VEH_OFF_CAR_V_LEVELS_END: u32 = 0x2148; // car + 0x21b8
const VEH_OFF_CAR_SEAT_OBJECTS: u32 = 0x2150; // car + 0x21c0
const VEH_OFF_CAR_ENTER_PROTECT: u32 = 0x2154; // car + 0x21c4

/// Diagnostic report returned by [`MissionLoadSession::car_game_init_in_session`].
#[derive(Clone, Debug, PartialEq)]
pub struct CarGameInitSessionReport {
    pub actor: ActorReferenceId,
    pub model_name: Vec<u8>,
    pub dyn_colls_inserted: usize,
    pub seat_using_objects_added: usize,
    pub shadow_added: bool,
    pub lightness_added: bool,
    pub level_tables_loaded: bool,
    pub calm: Option<CalmVehicleReport>,
}

impl Default for CarGameInitSessionReport {
    fn default() -> Self {
        Self {
            actor: ActorReferenceId::from_existing(0),
            model_name: Vec::new(),
            dyn_colls_inserted: 0,
            seat_using_objects_added: 0,
            shadow_added: false,
            lightness_added: false,
            level_tables_loaded: false,
            calm: None,
        }
    }
}

/// Live [`ShadowFrameOwners`] adapter over `MissionLoadSession`'s arena,
/// driver, scene resources, and optional scene key.
struct SessionCarShadowOwners<'a> {
    arena: &'a mut ModelArena,
    driver: &'a mut DriverSceneOwner,
    resources: &'a SceneResources,
    scene: Option<SceneKey>,
}

/// Script placement borrows the same shadow resources as GameInit. A pool
/// car can have lost its registration during DeactivateCar. Deactivate(0)
/// alone always keeps the existing shadow and its list position.
pub(super) struct PlacedCarShadows<'a> {
    pub(super) driver: &'a mut DriverSceneOwner,
    pub(super) resources: &'a SceneResources,
    pub(super) lists: &'a mut crate::game_housekeeping::GameInitLists,
    pub(super) database: &'a crate::car_database::CarDatabase,
}

impl PlacedCarShadows<'_> {
    // mafia-re 2a0d9f5 game/vehicles/C_car.cpp:4253-4269. The session
    // provides the same template and optional name as car_game_init_in_session.
    pub(super) fn restore(
        self,
        car: &mut CarActorState,
        arena: &mut ModelArena,
        scene: SceneKey,
        frame: FrameKey,
    ) -> Result<(), String> {
        if car.game_init_entered() && car.session_handles().shadow_registered_frame.is_none() {
            if let Some(template) = select_car_shadow_template_index(self.lists.shadow_temp.len()) {
                let name = car
                    .model_name()
                    .and_then(|model| self.database.get_shadow_by_model(model))
                    .filter(|name| !name.is_empty());
                let mut owners = SessionCarShadowOwners {
                    arena,
                    driver: self.driver,
                    resources: self.resources,
                    scene: Some(scene),
                };
                if let Some(shadow) = add_frame_for_shadow_live(
                    self.lists,
                    Some(frame),
                    CAR_SHADOW_LIST_TYPE,
                    template,
                    None,
                    name,
                    &mut owners,
                )? {
                    let handles = car.session_handles_mut();
                    handles.shadow_model = Some(shadow);
                    handles.shadow_registered_frame = Some(frame);
                }
            }
        }
        car.mark_placement_shadow_on()
    }
}

impl ShadowFrameOwners for SessionCarShadowOwners<'_> {
    fn create_shadow_frame(&mut self) -> Result<FrameKey, String> {
        let scene = self
            .scene
            .ok_or("no mission Scene for CreateFrame(FRAME_SHADOW)")?;
        self.driver
            .create_shadow_frame(self.arena, self.resources, scene)
            .map_err(|error| format!("{error:?}"))
    }

    fn unlink_shadow(&mut self, model: FrameKey) -> Result<(), String> {
        self.arena
            .link_shadow_frame(model, None, 0, self.driver.shadow_visuals_mut())
            .map(|_| ())
            .map_err(|error| format!("{error:?}"))
    }

    fn link_shadow_to_frame(&mut self, model: FrameKey, parent: FrameKey) -> Result<(), String> {
        self.arena
            .link_shadow_frame(model, Some(parent), 0, self.driver.shadow_visuals_mut())
            .map(|_| ())
            .map_err(|error| format!("{error:?}"))
    }

    fn close_shadow(&mut self, model: FrameKey) -> Result<(), String> {
        self.arena
            .shadow_close(model, &mut UnownedShadowTextures)
            .map_err(|error| format!("{error:?}"))
    }

    fn release_shadow(&mut self, model: FrameKey) -> Result<(), String> {
        self.arena
            .release_shadow_frame(
                model,
                self.driver.shadow_visuals_mut(),
                &mut UnownedShadowTextures,
            )
            .map_err(|error| format!("{error:?}"))
    }

    fn duplicate_shadow(&mut self, dst: FrameKey, src: FrameKey) -> Result<(), String> {
        self.arena
            .duplicate_shadow(dst, src, &mut UnownedShadowTextures)
            .map(|_| ())
            .map_err(|error| format!("{error:?}"))
    }

    fn update_frame(&mut self, frame: FrameKey) -> Result<(), String> {
        self.arena
            .update_frame(frame)
            .map_err(|error| format!("{error:?}"))
    }

    fn set_frame_on(&mut self, frame: FrameKey, on: bool) -> Result<(), String> {
        self.arena
            .set_frame_on(frame, u32::from(on))
            .map_err(|error| format!("{error:?}"))
    }
}

fn car_bounds_sphere_radius(min: [f32; 3], max: [f32; 3]) -> f32 {
    let mut max_radius = 0.0_f32;
    for bits in 0..8u8 {
        let x = if bits & 1 == 0 { min[0] } else { max[0] };
        let y = if bits & 2 == 0 { min[1] } else { max[1] };
        let z = if bits & 4 == 0 { min[2] } else { max[2] };
        let sq = add(add(mul(x, x), mul(y, y)), mul(z, z));
        let radius = if sq > 0.0 && sq.is_finite() {
            sqrt(sq)
        } else {
            0.0
        };
        if radius > max_radius {
            max_radius = radius;
        }
    }
    add(max_radius, f32::from_bits(0x3dcc_cccd)) // + 0.1f
}

fn read_vehicle_word(car: &CarActorState, offset: u32) -> Option<u32> {
    let bytes = car.known_vehicle_range(offset as usize, 4)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

fn read_vehicle_vec3(car: &CarActorState, offset: u32) -> Option<[f32; 3]> {
    let bytes = car.known_vehicle_range(offset as usize, 12)?;
    Some([
        f32::from_le_bytes(bytes[0..4].try_into().ok()?),
        f32::from_le_bytes(bytes[4..8].try_into().ok()?),
        f32::from_le_bytes(bytes[8..12].try_into().ok()?),
    ])
}

fn write_vehicle_words(car: &mut CarActorState, offset: u32, words: &[u32]) {
    let Some(vehicle) = car.vehicle_state_mut() else {
        return;
    };
    let mut scratch = VehicleComponentTailScratch {
        address: CAR_GAME_INIT_SCRATCH,
        bytes: [0; VEHICLE_INIT_STACK_BYTES],
    };
    let Some(mut memory) = vehicle.car_live_memory(&mut scratch) else {
        return;
    };
    let base = memory.vehicle_address().wrapping_add(offset);
    for (index, &word) in words.iter().enumerate() {
        let _ = memory.write_word(base.wrapping_add((index as u32).wrapping_mul(4)), word);
    }
}

fn write_vehicle_byte(car: &mut CarActorState, offset: u32, value: u8) {
    let Some(vehicle) = car.vehicle_state_mut() else {
        return;
    };
    let mut scratch = VehicleComponentTailScratch {
        address: CAR_GAME_INIT_SCRATCH,
        bytes: [0; VEHICLE_INIT_STACK_BYTES],
    };
    let Some(mut memory) = vehicle.car_live_memory(&mut scratch) else {
        return;
    };
    let address = memory.vehicle_address().wrapping_add(offset);
    let _ = memory.write_byte(address, value);
}

fn write_vehicle_vec3(car: &mut CarActorState, offset: u32, value: [f32; 3]) {
    let words = value.map(f32::to_bits);
    write_vehicle_words(car, offset, &words);
}

fn write_vehicle_matrix(car: &mut CarActorState, offset: u32, matrix: &SMatrix) {
    let words = matrix.elements.map(f32::to_bits);
    write_vehicle_words(car, offset, &words);
}

fn car_local_bbox(car: &CarActorState) -> ([f32; 3], [f32; 3]) {
    if let (Some(size), Some(pivot)) = (car.vehicle_size(false), car.pivot_pos(false)) {
        let nonzero = size.iter().any(|&v| v != 0.0 && v.is_finite());
        if nonzero && pivot.iter().all(|v| v.is_finite()) {
            let min = [sub(0.0, pivot[0]), sub(0.0, pivot[1]), sub(0.0, pivot[2])];
            let max = [
                sub(size[0], pivot[0]),
                sub(size[1], pivot[1]),
                sub(size[2], pivot[2]),
            ];
            return (min, max);
        }
    }
    if let (Some(min), Some(max)) = (
        read_vehicle_vec3(car, VEH_OFF_BOX_MIN),
        read_vehicle_vec3(car, VEH_OFF_BOX_MAX),
    ) {
        if min.iter().all(|v| v.is_finite()) && max.iter().all(|v| v.is_finite()) {
            return (min, max);
        }
    }
    ([0.0; 3], [0.0; 3])
}

fn build_car_dyn_coll_pair(
    actor: ActorReferenceId,
    frame_ref: Option<FrameReferenceId>,
    world_pos: [f32; 3],
    min: [f32; 3],
    max: [f32; 3],
) -> [DynamicCollisionObject; 2] {
    let inset = f32::from_bits(0x3dcc_cccd); // 0.1f
    let lower_min = [add(min[0], inset), add(min[1], inset), add(min[2], inset)];
    let lower_max = [sub(max[0], inset), sub(max[1], inset), sub(max[2], inset)];
    let lower_radius = car_bounds_sphere_radius(min, max);

    let mut lower = DynamicCollisionObject::zeroed(DynamicCollisionKey::Actor { actor, slot: 0 });
    lower.kind = DYNCOLL_OBB;
    lower.frame = frame_ref;
    lower.owner = Some(actor);
    lower.flags = DYNCOLLF_VEHICLE | DYNCOLLF_LOWER;
    lower.sphere_pos = world_pos;
    lower.sphere_radius = lower_radius;
    lower.bbox = [lower_min, lower_max];
    lower.matrix = Some(DynamicCollisionMatrix::CarModelMatrix(actor));
    lower.inv_matrix = Some(DynamicCollisionMatrix::CarInvModelMatrix(actor));

    let upper_min = [min[0], sub(min[1], 0.5), min[2]];
    let upper_radius = car_bounds_sphere_radius(upper_min, max);

    let mut upper = DynamicCollisionObject::zeroed(DynamicCollisionKey::Actor { actor, slot: 1 });
    upper.kind = DYNCOLL_OBB;
    upper.frame = frame_ref;
    upper.owner = Some(actor);
    upper.flags = DYNCOLLF_VEHICLE | DYNCOLLF_UPPER;
    upper.sphere_pos = world_pos;
    upper.sphere_radius = upper_radius;
    upper.bbox = [upper_min, max];
    upper.matrix = Some(DynamicCollisionMatrix::CarModelMatrix(actor));
    upper.inv_matrix = Some(DynamicCollisionMatrix::CarInvModelMatrix(actor));

    [lower, upper]
}

fn select_car_shadow_template_index(template_count: usize) -> Option<i32> {
    if template_count == 0 {
        None
    } else if template_count > CAR_SHADOW_DEFAULT_TEMPLATE as usize {
        Some(CAR_SHADOW_DEFAULT_TEMPLATE)
    } else if template_count > 1 {
        Some(1)
    } else {
        Some(0)
    }
}

fn car_seat_using_object_ids(
    car: &CarActorState,
    actor: ActorReferenceId,
) -> (Vec<UsingObjectId>, u32) {
    let count = car.num_seats();
    let mut ids = Vec::new();
    let mut seat_mask = 0u32;
    for seat in 0..count {
        let enterable = car.v_seat_occupied(seat).unwrap_or(true);
        if !enterable {
            continue;
        }
        if seat < 32 {
            seat_mask |= 1u32 << seat;
        }
        ids.push(UsingObjectId::CarSeat {
            actor,
            seat: seat as u32,
            as_driver: false,
        });
        if seat == 1 && car.seat_owner(0).is_none() && car.seat_owner(1).is_none() {
            ids.push(UsingObjectId::CarSeat {
                actor,
                seat: 1,
                as_driver: true,
            });
        }
    }
    (ids, seat_mask)
}

impl MissionLoadSession {
    fn validate_car_actor(
        &self,
        actor: ActorReferenceId,
        caller: &str,
    ) -> Result<Option<FrameReferenceId>, String> {
        let world = &self
            .loader
            .as_ref()
            .ok_or_else(|| format!("{caller}: no loaded mission actors"))?
            .content
            .actors
            .world;
        let state = world
            .state(actor)
            .map_err(|error| format!("{caller} actor state: {error:?}"))?;
        if !matches!(state.vtable, ActorVtable::Car | ActorVtable::CarEx) {
            return Err(format!("{caller}: actor {actor:?} is not C_car / C_car_ex"));
        }
        world
            .car(actor)
            .map_err(|error| format!("{caller} car state: {error:?}"))?;
        Ok(state.frame)
    }

    fn erase_car_dyn_colls(&mut self, actor: ActorReferenceId, caller: &str) -> Result<(), String> {
        let mut objects: Vec<DynamicCollisionObject> = {
            let car = self
                .loader
                .as_mut()
                .ok_or_else(|| format!("{caller}: no loaded mission actors"))?
                .content
                .actors
                .world
                .car_mut(actor)
                .map_err(|error| format!("{caller}: {error:?}"))?;
            std::mem::take(&mut car.session_handles_mut().dyn_coll_objects)
        };
        while let Some(mut obj) = objects.pop() {
            let key = obj.key();
            if obj.in_cell() {
                if let Err(error) = self.collision.dyn_erase(&mut obj) {
                    objects.push(obj);
                    if let Some(loader) = self.loader.as_mut() {
                        if let Ok(car) = loader.content.actors.world.car_mut(actor) {
                            car.session_handles_mut().dyn_coll_objects = objects;
                        }
                    }
                    return Err(format!("{caller} DynErase({key:?}): {error:?}"));
                }
            }
            if let Some(loader) = self.loader.as_mut() {
                if let Ok(car) = loader.content.actors.world.car_mut(actor) {
                    if let Some(pos) = car
                        .session_handles()
                        .dyn_colls
                        .iter()
                        .rposition(|&listed| listed == key)
                    {
                        car.session_handles_mut().dyn_colls.swap_remove(pos);
                    }
                }
            }
        }
        if let Some(loader) = self.loader.as_mut() {
            if let Ok(car) = loader.content.actors.world.car_mut(actor) {
                car.session_handles_mut().dyn_colls.clear();
                car.set_dynamic_colls_on(false, false);
            }
        }
        Ok(())
    }

    fn remove_car_using_objects(
        &mut self,
        actor: ActorReferenceId,
        caller: &str,
    ) -> Result<(), String> {
        loop {
            let next = {
                let car = self
                    .loader
                    .as_ref()
                    .ok_or_else(|| format!("{caller}: no loaded mission actors"))?
                    .content
                    .actors
                    .world
                    .car(actor)
                    .map_err(|error| format!("{caller}: {error:?}"))?;
                car.session_handles().using_objects.last().copied()
            };
            let Some(id) = next else {
                break;
            };
            self.using_object
                .del_object(id)
                .map_err(|error| format!("{caller} DelObject({id:?}): {error}"))?;
            let car = self
                .loader
                .as_mut()
                .ok_or("C_car: no loaded mission actors")?
                .content
                .actors
                .world
                .car_mut(actor)
                .map_err(|error| format!("{caller}: {error:?}"))?;
            car.session_handles_mut().using_objects.pop();
        }
        if let Some(loader) = self.loader.as_mut() {
            if let Ok(car) = loader.content.actors.world.car_mut(actor) {
                write_vehicle_words(car, VEH_OFF_CAR_SEAT_OBJECTS, &[0]);
            }
        }
        Ok(())
    }

    fn remove_car_shadow(&mut self, actor: ActorReferenceId, caller: &str) -> Result<(), String> {
        let (registered_frame, shadow_model) = {
            let car = self
                .loader
                .as_ref()
                .ok_or_else(|| format!("{caller}: no loaded mission actors"))?
                .content
                .actors
                .world
                .car(actor)
                .map_err(|error| format!("{caller}: {error:?}"))?;
            let handles = car.session_handles();
            (handles.shadow_registered_frame, handles.shadow_model)
        };
        let scene = self.scene().ok().flatten();
        if let Some(reg_frame) = registered_frame {
            let mut shadow_owners = SessionCarShadowOwners {
                arena: &mut self.arena,
                driver: &mut self.driver,
                resources: &self.resources,
                scene,
            };
            del_frame_for_shadow_live(
                &mut self.game_lists,
                reg_frame,
                CAR_SHADOW_LIST_TYPE,
                &mut shadow_owners,
            )
            .map_err(|error| format!("{caller} DelFrameForShadow: {error}"))?;
            let car = self
                .loader
                .as_mut()
                .ok_or("C_car: no loaded mission actors")?
                .content
                .actors
                .world
                .car_mut(actor)
                .map_err(|error| format!("{caller}: {error:?}"))?;
            car.session_handles_mut().shadow_registered_frame = None;
            car.session_handles_mut().shadow_model = None;
        } else if let Some(model) = shadow_model {
            let mut shadow_owners = SessionCarShadowOwners {
                arena: &mut self.arena,
                driver: &mut self.driver,
                resources: &self.resources,
                scene,
            };
            shadow_owners
                .unlink_shadow(model)
                .map_err(|error| format!("{caller} shadow LinkTo(NULL): {error}"))?;
            shadow_owners
                .close_shadow(model)
                .map_err(|error| format!("{caller} shadow Close: {error}"))?;
            shadow_owners
                .release_shadow(model)
                .map_err(|error| format!("{caller} shadow Release: {error}"))?;
            let car = self
                .loader
                .as_mut()
                .ok_or("C_car: no loaded mission actors")?
                .content
                .actors
                .world
                .car_mut(actor)
                .map_err(|error| format!("{caller}: {error:?}"))?;
            car.session_handles_mut().shadow_model = None;
        }
        Ok(())
    }

    /// The constructor uses -1 until a level table has been applied.
    pub fn car_driving_level(&self, actor: ActorReferenceId) -> Option<u32> {
        let car = self.loader.as_ref()?.content.actors.world.car(actor).ok()?;
        read_vehicle_word(car, VEH_OFF_CAR_ACTUAL_LEVEL).filter(|level| *level != u32::MAX)
    }

    /// Select a loaded driving setup. Out-of-range levels leave the car alone.
    /// The actor owns the converted table and the source of all drive reads.
    pub fn select_car_driving_level(
        &mut self,
        actor: ActorReferenceId,
        index: u32,
    ) -> Result<bool, String> {
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("missing car owner")?
            .content
            .actors
            .world;
        Self::select_driving_level_in_world(
            world,
            &mut self.arena,
            &self.installation,
            actor,
            index,
        )
    }

    pub(super) fn select_driving_level_in_world(
        world: &mut crate::actor_world::ActorWorld,
        arena: &mut ModelArena,
        installation: &lhr_assets::Installation,
        actor: ActorReferenceId,
        index: u32,
    ) -> Result<bool, String> {
        let (car, services) = world
            .car_and_services_mut(actor)
            .map_err(|e| format!("select tuning for {actor:?}: {e:?}"))?;
        let mut scratch = VehicleComponentTailScratch {
            address: CAR_GAME_INIT_SCRATCH,
            bytes: [0; VEHICLE_INIT_STACK_BYTES],
        };
        let memory = car
            .vehicle_state_mut()
            .and_then(|v| v.car_live_memory(&mut scratch))
            .ok_or("tuning requires an initialized vehicle")?;
        services.with_precision(|services| {
            let mut backend = services.init_backend(arena, Some(installation));
            crate::vehicle_init::apply_session_driving_level(
                &mut backend,
                memory,
                CAR_LEVEL_TABLE_STACK,
                index,
            )
        })
    }

    /// GAME `0x41ed00` `C_car::GameInit` / `0x4c17c0` `C_Vehicle::GameInit` over
    /// this session's live actor world, arena, `gifCollision`, `C_using_object`,
    /// `shadow_temp` / `live_car_shadow_items`, `live_lightness`, `CarDatabase`,
    /// `tables\vehicles.bin` level tables, and `C_driver`.
    ///
    /// Handles both `ActorVtable::Car` and `ActorVtable::CarEx`.
    pub fn car_game_init_in_session(
        &mut self,
        scene: SceneKey,
        actor: ActorReferenceId,
    ) -> Result<CarGameInitSessionReport, String> {
        let frame_ref = self.validate_car_actor(actor, "C_car::GameInit")?;
        {
            let world = &self
                .loader
                .as_ref()
                .ok_or("C_car: no loaded mission actors")?
                .content
                .actors
                .world;
            world.base_game_init_admission(&self.arena, actor)?;
            if world
                .car(actor)
                .map_err(|error| format!("C_car::GameInit: {error:?}"))?
                .game_init_entered()
            {
                return Err(format!(
                    "C_car::GameInit: car actor {actor:?} already holds GameInit state (re-Init refused)"
                ));
            }
        }
        let actor_frame = match frame_ref {
            Some(reference) => {
                let key = FrameKey(reference.identity());
                if self.arena.lookup_reference(key) != reference || self.arena.frame(key).is_err() {
                    return Err(format!("C_car::GameInit: frame {reference:?} is not live"));
                }
                Some(key)
            }
            None => None,
        };

        // 1. Base C_actor::GameInit (`0x405fa0`).
        self.loader
            .as_mut()
            .ok_or("C_car: no loaded mission actors")?
            .content
            .actors
            .world
            .base_game_init(&mut self.arena, scene, actor)?;

        // Mark entry immediately so terminal disposal cleans any reached prefix.
        let model_name = {
            let car = self
                .loader
                .as_mut()
                .ok_or("C_car: no loaded mission actors")?
                .content
                .actors
                .world
                .car_mut(actor)
                .map_err(|error| format!("C_car::GameInit: {error:?}"))?;
            car.set_game_init_entered(true);
            car.reset_script_controls()?;
            car.session_handles_mut().deactivated = false;
            car.session_handles_mut().pool_entry_protection = false;
            car.session_handles_mut().calm_report = None;
            write_vehicle_words(car, VEH_OFF_CAR_ACTUAL_LEVEL, &[u32::MAX]);
            write_vehicle_words(car, VEH_OFF_CAR_ENTER_PROTECT, &[u32::MAX]);
            car.set_enter_protect_flag(false)?;
            car.model_name().unwrap_or_default().to_vec()
        };

        // 2. Load `tables\vehicles.bin` tuning levels via `InstallationLevelTableHost`
        // (`C_car::LoadLevelTables` `0x41e270`).
        let mut level_tables_loaded = false;
        let mut level_count = 0;
        {
            let world = &mut self
                .loader
                .as_mut()
                .ok_or("C_car: no loaded mission actors")?
                .content
                .actors
                .world;
            if let Ok((car, services)) = world.car_and_services_mut(actor) {
                let mut scratch = VehicleComponentTailScratch {
                    address: CAR_GAME_INIT_SCRATCH,
                    bytes: [0; VEHICLE_INIT_STACK_BYTES],
                };
                if let Some(vehicle) = car.vehicle_state_mut() {
                    if let Some(memory) = vehicle.car_live_memory(&mut scratch) {
                        let car_addr = memory.vehicle_address().wrapping_sub(0x70);
                        let installation = &self.installation;
                        let summary = services.with_precision(|services| {
                            let mut host = InstallationLevelTableHost::new(
                                services.memory_mut(),
                                installation,
                            );
                            host.load_level_tables(memory, car_addr, CAR_LEVEL_TABLE_STACK)
                        })?;
                        level_tables_loaded = summary.loaded;
                        level_count = summary.records;
                    }
                }
                // A failed LoadLevelTables must leave the driver status untouched.
                car.reset_driver_killed()?;
            }
        }

        // Both traffic and player cars select the first installed level.
        // Without selection the generic constructor can cap even a racer at 35 km/h.
        if level_count > 0 && !self.select_car_driving_level(actor, 0)? {
            return Err(format!("car {actor:?} rejected its installed base level"));
        }

        // Refresh frame world matrix & vehicle matrix/pose state (`C_Vehicle::GameInit`).
        let (world_pos, model_matrix, inv_model_matrix) = if let Some(frame) = actor_frame {
            self.arena
                .update_frame(frame)
                .map_err(|error| format!("C_car::GameInit frame->Update: {error:?}"))?;
            let matrix = self
                .arena
                .world_matrix(frame)
                .map_err(|error| format!("C_car::GameInit frame->GetMatrix: {error:?}"))?;
            let inv = matrix
                .inverse()
                .map_or_else(|_| SMatrix::identity(), |(m, _)| m);
            let pos = self
                .arena
                .frame_world_position(frame)
                .map_err(|error| format!("C_car::GameInit frame->GetWorldPos: {error:?}"))?;
            (pos, matrix, inv)
        } else {
            let pos = self
                .loader
                .as_ref()
                .ok_or("C_car: no loaded mission actors")?
                .content
                .actors
                .world
                .state(actor)
                .map_err(|error| format!("C_car::GameInit state: {error:?}"))?
                .pos();
            (pos, SMatrix::identity(), SMatrix::identity())
        };

        let (bbox_min, bbox_max, vehicle_size, pivot_pos) = {
            let car = self
                .loader
                .as_mut()
                .ok_or("C_car: no loaded mission actors")?
                .content
                .actors
                .world
                .car_mut(actor)
                .map_err(|error| format!("C_car::GameInit: {error:?}"))?;
            let mut rot = model_matrix;
            rot.elements[12] = 0.0;
            rot.elements[13] = 0.0;
            rot.elements[14] = 0.0;
            let mut inv_rot = inv_model_matrix;
            inv_rot.elements[12] = 0.0;
            inv_rot.elements[13] = 0.0;
            inv_rot.elements[14] = 0.0;

            write_vehicle_matrix(car, VEH_OFF_MODEL_MATRIX, &model_matrix);
            write_vehicle_matrix(car, VEH_OFF_INV_MODEL_MATRIX, &inv_model_matrix);
            write_vehicle_matrix(car, VEH_OFF_MODEL_ROT_MATRIX, &rot);
            write_vehicle_matrix(car, VEH_OFF_INV_MODEL_ROT_MATRIX, &inv_rot);
            write_vehicle_vec3(
                car,
                VEH_OFF_MODEL_RIGHT,
                [
                    model_matrix.elements[0],
                    model_matrix.elements[1],
                    model_matrix.elements[2],
                ],
            );
            write_vehicle_vec3(
                car,
                VEH_OFF_MODEL_UP,
                [
                    model_matrix.elements[4],
                    model_matrix.elements[5],
                    model_matrix.elements[6],
                ],
            );
            write_vehicle_vec3(
                car,
                VEH_OFF_MODEL_DIR,
                [
                    model_matrix.elements[8],
                    model_matrix.elements[9],
                    model_matrix.elements[10],
                ],
            );
            write_vehicle_vec3(car, VEH_OFF_MODEL_POS, world_pos);
            let com = read_vehicle_vec3(car, VEH_OFF_CENTER_OF_MASS).unwrap_or([0.0; 3]);
            let world_com = if com.iter().all(|v| v.is_finite()) && model_matrix.is_verified_input()
            {
                model_matrix.transform_point(com)
            } else {
                world_pos
            };
            write_vehicle_vec3(car, VEH_OFF_WORLD_POS, world_com);
            write_vehicle_words(car, VEH_OFF_VEHICLE_FLAGS, &[VEHF_AWAKE]);
            write_vehicle_byte(car, VEH_OFF_WAKE_REQUEST, 0);
            write_vehicle_vec3(car, VEH_OFF_VELOCITY, [0.0; 3]);
            write_vehicle_vec3(car, VEH_OFF_VELOCITY_DIR, [0.0; 3]);
            write_vehicle_vec3(car, VEH_OFF_ANGULAR_VELOCITY, [0.0; 3]);
            write_vehicle_words(car, VEH_OFF_SPEED, &[0.0_f32.to_bits()]);
            car.set_script_speed_mps(0.0);
            let _ = car.set_gear(1);
            car.reset_light_controls(self.game_inline.night_mission())?;

            let (min, max) = car_local_bbox(car);
            let size = car.vehicle_size(false).unwrap_or([0.0; 3]);
            let pivot = car.pivot_pos(false).unwrap_or([0.0; 3]);
            (min, max, size, pivot)
        };

        // 3. Dynamic collisions (`DYNCOLLF_VEHICLE`, `DYNCOLL_OBB`) into `self.collision`.
        // Insert and record each collider atomically so any error on the second collider
        // leaves the first tracked in `handles.dyn_coll_objects` for clean disposal.
        let coll_pair = build_car_dyn_coll_pair(actor, frame_ref, world_pos, bbox_min, bbox_max);
        let mut dyn_colls_inserted = 0usize;
        for mut coll in coll_pair {
            self.collision
                .dyn_insert(&mut coll)
                .map_err(|error| format!("C_car::GameInit DynInsert: {error:?}"))?;
            if coll.in_cell() {
                let key = coll.key();
                let handles = self
                    .loader
                    .as_mut()
                    .ok_or("C_car: no loaded mission actors")?
                    .content
                    .actors
                    .world
                    .car_mut(actor)
                    .map_err(|error| format!("C_car::GameInit: {error:?}"))?
                    .session_handles_mut();
                handles.dyn_colls.push(key);
                handles.dyn_coll_objects.push(coll);
                dyn_colls_inserted += 1;
            }
        }
        {
            let world = &mut self
                .loader
                .as_mut()
                .ok_or("C_car: no loaded mission actors")?
                .content
                .actors
                .world;
            let (car, services) = world
                .car_and_services_mut(actor)
                .map_err(|error| format!("C_car::GameInit energy: {error:?}"))?;
            car.set_dynamic_colls_on(true, true);
            car.init_wheel_motion(services, &mut self.arena)?;
            car.init_seat_masses(services)?;
            car.init_vehicle_energy(services)?;
            car.init_wheel_damage(services)?;
            car.fill_tank_at_game_init(services)?;
            // Establish host wheel support before GameInitEnd can query a car.
            car.sample_host_wheels(services, &mut self.arena, |bottom| {
                super::game_tick::host_wheel_touches_road(&self.collision, bottom)
            })?;
            // mafia-re 2a0d9f5 game/vehicles/C_car.cpp:1099-1112.
            world
                .set_actor_dead(actor, false)
                .map_err(|error| format!("C_car::GameInit dead: {error:?}"))?;
        }

        // 4. Register seat `UsingObjectId::CarSeat` entries in `self.using_object`.
        let (seat_ids, seat_mask) = {
            let car = self
                .loader
                .as_ref()
                .ok_or("C_car: no loaded mission actors")?
                .content
                .actors
                .world
                .car(actor)
                .map_err(|error| format!("C_car::GameInit: {error:?}"))?;
            car_seat_using_object_ids(car, actor)
        };
        let seat_using_objects_added = seat_ids.len();
        for id in &seat_ids {
            self.using_object.add_object(UsingObjectEntry {
                object: *id,
                flags: 0,
                frame: None,
            });
        }
        {
            let car = self
                .loader
                .as_mut()
                .ok_or("C_car: no loaded mission actors")?
                .content
                .actors
                .world
                .car_mut(actor)
                .map_err(|error| format!("C_car::GameInit: {error:?}"))?;
            car.session_handles_mut().using_objects = seat_ids;
            write_vehicle_words(car, VEH_OFF_CAR_SEAT_OBJECTS, &[seat_mask]);
        }

        // 5. Register car frame for shadow (`add_frame_for_shadow_live`) and lightness
        // (`lightness_add_live`), plus `DebustizeFrame` and sector placement.
        let mut shadow_added = false;
        let mut lightness_added = false;
        if let Some(frame) = actor_frame {
            let shadow_name = self
                .car_database
                .get_shadow_by_model(&model_name)
                .filter(|name| !name.is_empty())
                .map(ToOwned::to_owned);
            if let Some(type2) = select_car_shadow_template_index(self.game_lists.shadow_temp.len())
            {
                let mut shadow_owners = SessionCarShadowOwners {
                    arena: &mut self.arena,
                    driver: &mut self.driver,
                    resources: &self.resources,
                    scene: Some(scene),
                };
                if let Some(shadow_model) = add_frame_for_shadow_live(
                    &mut self.game_lists,
                    Some(frame),
                    CAR_SHADOW_LIST_TYPE,
                    type2,
                    None,
                    shadow_name.as_deref(),
                    &mut shadow_owners,
                )
                .map_err(|error| format!("C_car::GameInit AddFrameForShadow: {error}"))?
                {
                    let car = self
                        .loader
                        .as_mut()
                        .ok_or("C_car: no loaded mission actors")?
                        .content
                        .actors
                        .world
                        .car_mut(actor)
                        .map_err(|error| format!("C_car::GameInit: {error:?}"))?;
                    car.session_handles_mut().shadow_model = Some(shadow_model);
                    car.session_handles_mut().shadow_registered_frame = Some(frame);
                    shadow_added = true;
                }
            }

            if lightness_add_live(
                &mut self.game_lists,
                Some(actor),
                Some(frame),
                LIGHTNESSF_SUBTREE,
                [0.0; 3],
                &self.arena,
            ) {
                let car = self
                    .loader
                    .as_mut()
                    .ok_or("C_car: no loaded mission actors")?
                    .content
                    .actors
                    .world
                    .car_mut(actor)
                    .map_err(|error| format!("C_car::GameInit: {error:?}"))?;
                car.session_handles_mut().lightness_registered_frame = Some(frame);
                lightness_added = true;
            }

            debustize_frame(&mut self.arena, Some(frame))?;
            self.arena
                .update_frame(frame)
                .map_err(|error| format!("C_car::GameInit frame->Update: {error:?}"))?;
            let raised = [world_pos[0], add(world_pos[1], 1.0), world_pos[2]];
            self.arena
                .set_frame_sector_pos(scene, frame, raised)
                .map_err(|error| format!("C_car::GameInit SetFrameSectorPos: {error:?}"))?;
            let parent = self
                .arena
                .links(frame)
                .map_err(|error| format!("C_car::GameInit model parent: {error:?}"))?
                .parent;
            let world = &mut self
                .loader
                .as_mut()
                .ok_or("C_car: no loaded mission actors")?
                .content
                .actors
                .world;
            let (car, services) = world
                .car_and_services_mut(actor)
                .map_err(|error| format!("C_car::GameInit lights: {error:?}"))?;
            car.set_placement_sector(services, &mut self.arena, parent)?;
        }
        self.loader
            .as_mut()
            .ok_or("C_car: no loaded mission actors")?
            .content
            .actors
            .world
            .car_mut(actor)
            .map_err(|error| format!("C_car::GameInit: {error:?}"))?
            .init_car_energy()?;

        // 6. Initialize `C_driver` (`0x43c180` Reset + `0x43c350` SetCar).
        let rand_off = self.game_inline.random_source().next_raw().unwrap_or(0);
        let rand_on = self.game_inline.random_source().next_raw().unwrap_or(0);
        {
            let car = self
                .loader
                .as_mut()
                .ok_or("C_car: no loaded mission actors")?
                .content
                .actors
                .world
                .car_mut(actor)
                .map_err(|error| format!("C_car::GameInit: {error:?}"))?;
            let driver = &mut car.session_handles_mut().driver;
            let _ = driver.reset(rand_off, rand_on);
            let initial_gear = driver.set_car(Some(actor), vehicle_size, pivot_pos);
            let _ = car.set_gear(initial_gear);
        }

        // 7. Set `ACTSTATE_ACTIVE` (`C_actor::SetActState`).
        {
            let world = &mut self
                .loader
                .as_mut()
                .ok_or("C_car: no loaded mission actors")?
                .content
                .actors
                .world;
            world
                .set_actor_act_state(
                    actor,
                    ACTSTATE_ACTIVE,
                    Some(self.game_inline.act_state_changed_mut()),
                )
                .map_err(|error| format!("C_car::GameInit SetActState: {error:?}"))?;
        }

        Ok(CarGameInitSessionReport {
            actor,
            model_name,
            dyn_colls_inserted,
            seat_using_objects_added,
            shadow_added,
            lightness_added,
            level_tables_loaded,
            calm: None,
        })
    }

    /// GAME `0x41f5e0` `C_car::GameDone` / `0x4c55a0` `C_Vehicle::GameDone` over
    /// this session's live owners, cleanly releasing every dynamic collision,
    /// seat using-object, shadow model/item, lightness entry, created frame,
    /// and created sound frame with zero leaks.
    pub fn car_game_done_in_session(&mut self, actor: ActorReferenceId) -> Result<(), String> {
        let _ = self.validate_car_actor(actor, "C_car::GameDone")?;
        let has_state = {
            let car = self
                .loader
                .as_ref()
                .ok_or("C_car: no loaded mission actors")?
                .content
                .actors
                .world
                .car(actor)
                .map_err(|error| format!("C_car::GameDone: {error:?}"))?;
            let h = car.session_handles();
            car.game_init_entered()
                || !h.dyn_colls.is_empty()
                || !h.using_objects.is_empty()
                || h.shadow_model.is_some()
                || h.shadow_registered_frame.is_some()
                || h.lightness_registered_frame.is_some()
                || !h.created_frames.is_empty()
                || !h.created_sounds.is_empty()
        };
        if !has_state {
            return Ok(());
        }

        // 1. Remove seat using objects (`C_using_object::DelObject`).
        self.remove_car_using_objects(actor, "C_car::GameDone")?;

        // 2. Erase dynamic collisions (`g_collision::DynErase`).
        self.erase_car_dyn_colls(actor, "C_car::GameDone")?;

        // 3. Remove car shadow (`C_game::DelFrameForShadow` + frame release).
        self.remove_car_shadow(actor, "C_car::GameDone")?;

        // 4. Remove lightness entry (`C_game::LightnessDel`).
        let lightness_frame = self
            .loader
            .as_mut()
            .ok_or("C_car: no loaded mission actors")?
            .content
            .actors
            .world
            .car_mut(actor)
            .map_err(|error| format!("C_car::GameDone: {error:?}"))?
            .session_handles_mut()
            .lightness_registered_frame
            .take();
        if let Some(frame) = lightness_frame {
            let _ = lightness_del_live(&mut self.game_lists, frame);
        }

        let world = &mut self
            .loader
            .as_mut()
            .ok_or("C_car: no loaded mission actors")?
            .content
            .actors
            .world;
        let (car, services) = world
            .car_and_services_mut(actor)
            .map_err(|error| format!("C_car::GameDone lights: {error:?}"))?;
        car.finish_light_frames(services, &mut self.arena)?;

        // 5. Release any skid/light/auxiliary frames created during `GameInit`.
        loop {
            let next_frame = self
                .loader
                .as_ref()
                .ok_or("C_car: no loaded mission actors")?
                .content
                .actors
                .world
                .car(actor)
                .map_err(|error| format!("C_car::GameDone: {error:?}"))?
                .session_handles()
                .created_frames
                .last()
                .copied();
            let Some(frame) = next_frame else {
                break;
            };
            self.arena
                .link_frame(frame, None, 0)
                .map_err(|error| format!("C_car::GameDone frame LinkTo(NULL): {error:?}"))?;
            self.arena
                .release(frame)
                .map_err(|error| format!("C_car::GameDone frame Release: {error:?}"))?;
            self.loader
                .as_mut()
                .ok_or("C_car: no loaded mission actors")?
                .content
                .actors
                .world
                .car_mut(actor)
                .map_err(|error| format!("C_car::GameDone: {error:?}"))?
                .session_handles_mut()
                .created_frames
                .pop();
        }

        // 6. Release any sound frames created during `GameInit`.
        loop {
            let next_sound = self
                .loader
                .as_ref()
                .ok_or("C_car: no loaded mission actors")?
                .content
                .actors
                .world
                .car(actor)
                .map_err(|error| format!("C_car::GameDone: {error:?}"))?
                .session_handles()
                .created_sounds
                .last()
                .copied();
            let Some(sound) = next_sound else {
                break;
            };
            let sound_frame = sound.frame();
            self.arena
                .link_frame(sound_frame, None, 0)
                .map_err(|error| format!("C_car::GameDone sound LinkTo(NULL): {error:?}"))?;
            self.arena
                .release(sound_frame)
                .map_err(|error| format!("C_car::GameDone sound Release: {error:?}"))?;
            self.loader
                .as_mut()
                .ok_or("C_car: no loaded mission actors")?
                .content
                .actors
                .world
                .car_mut(actor)
                .map_err(|error| format!("C_car::GameDone: {error:?}"))?
                .session_handles_mut()
                .created_sounds
                .pop();
        }

        // 7. Clear `v_levels` end pointer (`v_levels.clear()`, keeping buffer for `~C_car`),
        // destroy `C_driver`, and clear runtime handles.
        {
            let car = self
                .loader
                .as_mut()
                .ok_or("C_car: no loaded mission actors")?
                .content
                .actors
                .world
                .car_mut(actor)
                .map_err(|error| format!("C_car::GameDone: {error:?}"))?;
            if let Some(begin) = read_vehicle_word(car, VEH_OFF_CAR_V_LEVELS_BEGIN) {
                write_vehicle_words(car, VEH_OFF_CAR_V_LEVELS_END, &[begin]);
            }
            let handles = car.session_handles_mut();
            handles.driver.destroy();
            handles.driver.car = None;
            handles.calm_report = None;
            handles.deactivated = false;
            handles.pool_entry_protection = false;
        }

        // 8. Base `C_actor::GameDone` (`0x4063e0`: restore saved placement & clear frame-actor slot).
        self.loader
            .as_mut()
            .ok_or("C_car: no loaded mission actors")?
            .content
            .actors
            .world
            .base_game_done(&mut self.arena, actor)?;

        self.loader
            .as_mut()
            .ok_or("C_car: no loaded mission actors")?
            .content
            .actors
            .world
            .car_mut(actor)
            .map_err(|error| format!("C_car::GameDone: {error:?}"))?
            .set_game_init_entered(false);

        Ok(())
    }

    /// GAME `0x422ad0` `C_car::DeactivateCar(uint flags)` / `0x4c31e0`
    /// `C_Vehicle::Deactivate(uint flags)`: silences sounds, removes seat using
    /// objects, turns car shadow off, erases dynamic collisions, applies
    /// `VEHDEACT_SLAIFS_OFF` / `VEHDEACT_UNLINK` to created frames, and records
    /// `deactivated = true`.
    pub fn car_deactivate_in_session(
        &mut self,
        actor: ActorReferenceId,
        mode: i32,
    ) -> Result<(), String> {
        let _ = self.validate_car_actor(actor, "C_car::DeactivateCar")?;

        // 1. Remove seat using objects (`C_car::DeactivateCar` `0x422ad0`).
        self.remove_car_using_objects(actor, "C_car::DeactivateCar")?;

        // 2. Turn car shadow off (`ShadowCarOn(false)`).
        self.remove_car_shadow(actor, "C_car::DeactivateCar")?;

        // 3. Erase dynamic collisions (`SetDynamicCollsOn(false, false)`).
        self.erase_car_dyn_colls(actor, "C_car::DeactivateCar")?;

        // 4. Apply `VEHDEACT_*` flags to created auxiliary frames and silence sounds.
        let (created_frames, created_sounds) = {
            let car = self
                .loader
                .as_ref()
                .ok_or("C_car: no loaded mission actors")?
                .content
                .actors
                .world
                .car(actor)
                .map_err(|error| format!("C_car::DeactivateCar: {error:?}"))?;
            (
                car.session_handles().created_frames.clone(),
                car.session_handles().created_sounds.clone(),
            )
        };
        if mode & VEHDEACT_UNLINK != 0 {
            for frame in &created_frames {
                self.arena
                    .link_frame(*frame, None, 0)
                    .map_err(|error| format!("C_car::DeactivateCar LinkTo(NULL): {error:?}"))?;
            }
        } else if mode & VEHDEACT_SLAIFS_OFF != 0 {
            for frame in &created_frames {
                self.arena
                    .set_frame_on(*frame, 0)
                    .map_err(|error| format!("C_car::DeactivateCar SetOn(0): {error:?}"))?;
            }
        }
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("C_car: no loaded mission actors")?
            .content
            .actors
            .world;
        let (car, services) = world
            .car_and_services_mut(actor)
            .map_err(|error| format!("C_car::DeactivateCar lights: {error:?}"))?;
        car.detach_light_frames(services, &mut self.arena)?;
        for sound in &created_sounds {
            self.arena
                .set_frame_on(sound.frame(), 0)
                .map_err(|error| format!("C_car::DeactivateCar sound SetOn(0): {error:?}"))?;
        }

        // 5. Mark car deactivated and clear velocity latches.
        let car = self
            .loader
            .as_mut()
            .ok_or("C_car: no loaded mission actors")?
            .content
            .actors
            .world
            .car_mut(actor)
            .map_err(|error| format!("C_car::DeactivateCar: {error:?}"))?;
        car.session_handles_mut().deactivated = true;
        let pool_protected =
            car.traffic_car() == Some(true) && car.enter_protect_flag() == Some(true);
        car.session_handles_mut().pool_entry_protection = pool_protected;
        write_vehicle_vec3(car, VEH_OFF_VELOCITY, [0.0; 3]);
        write_vehicle_vec3(car, VEH_OFF_ANGULAR_VELOCITY, [0.0; 3]);
        write_vehicle_words(car, VEH_OFF_SPEED, &[0.0_f32.to_bits()]);
        car.set_script_speed_mps(0.0);
        Ok(())
    }

    /// GAME `0x429580` `C_car::SetEnterProtect(bool protect)`: removes or
    /// restores the car's seat `UsingObjectId::CarSeat` entries in
    /// `self.using_object` and updates `enter_protected` (`car + 0x20f4`).
    pub fn car_set_enter_protect_in_session(
        &mut self,
        actor: ActorReferenceId,
        protect: bool,
    ) -> Result<(), String> {
        self.validate_car_actor(actor, "C_car::SetEnterProtect")?;
        let car = self
            .loader
            .as_mut()
            .ok_or("C_car: no loaded mission actors")?
            .content
            .actors
            .world
            .car_mut(actor)
            .map_err(|error| format!("C_car::SetEnterProtect: {error:?}"))?;
        Self::set_car_entry_in_world(car, actor, &mut self.using_object, protect)
    }

    /// The VM and GameInit share the same seat list and global UsingObjects.
    /// Update each handle after its own successful callback, including on an
    /// interrupted removal. The per-seat mask survives global protection.
    /// mafia-re 2a0d9f5 game/vehicles/C_car.cpp:4050-4091.
    pub(super) fn set_car_entry_in_world(
        car: &mut CarActorState,
        actor: ActorReferenceId,
        objects: &mut crate::using_object::UsingObjects,
        protect: bool,
    ) -> Result<(), String> {
        Self::sync_car_seat_objects(car, actor, objects, protect)?;
        car.set_enter_protect_flag(protect)?;
        car.session_handles_mut().pool_entry_protection = false;
        Ok(())
    }

    pub(super) fn sync_car_seat_objects(
        car: &mut CarActorState,
        actor: ActorReferenceId,
        objects: &mut crate::using_object::UsingObjects,
        protect: bool,
    ) -> Result<(), String> {
        if !car.game_init_entered() {
            return Ok(());
        }
        let offer = !protect && !car.session_handles().deactivated;
        // SetEnterProtect walks backwards, processing the normal entry first
        // and then seat one's extra driver entry. DelObject uses swap-remove,
        // so the order is visible even to unrelated entries in the global list.
        for index in (0..car.num_seats()).rev() {
            let seat = index as u32;
            let listed =
                offer && car.seat_enabled(seat) && car.v_seat_occupied(index) != Some(false);
            for as_driver in [false, true] {
                if as_driver && seat != 1 {
                    continue;
                }
                let wanted = listed
                    && (!as_driver || (car.seat_owner(0).is_none() && car.seat_owner(1).is_none()));
                let id = UsingObjectId::CarSeat {
                    actor,
                    seat,
                    as_driver,
                };
                let handles = &mut car.session_handles_mut().using_objects;
                if wanted {
                    objects.add_object(UsingObjectEntry {
                        object: id,
                        flags: 0,
                        frame: None,
                    });
                    if !handles.contains(&id) {
                        handles.push(id);
                    }
                } else if let Some(at) = handles.iter().position(|&entry| entry == id) {
                    objects.del_object(id)?;
                    handles.remove(at);
                }
            }
            car.set_seat_listed(seat, listed)?;
        }
        Ok(())
    }

    /// Terminal host cleanup for all live `C_car` / `C_car_ex` actors whose
    /// `game_init_entered()` latch is set, calling [`Self::car_game_done_in_session`]
    /// so zero dynamic collisions, using-objects, shadow models/items, lightness
    /// entries, created frames, or sound frames leak across mission disposal.
    pub(crate) fn release_cars_host(&mut self) -> Result<(), String> {
        let cars: Vec<ActorReferenceId> = {
            let Some(loader) = self.loader.as_ref() else {
                return Ok(());
            };
            let world = &loader.content.actors.world;
            world
                .owned_actor_references()
                .filter(|&actor| {
                    world
                        .inspect_car(actor)
                        .is_some_and(CarActorState::game_init_entered)
                })
                .collect()
        };
        for actor in cars {
            self.car_game_done_in_session(actor)?;
        }
        Ok(())
    }
}
