//! `C_PhThing::Init`, `C_PhThing::GameInit` and `C_box_new::GameInit` over
//! the live actor world, the model arena and the session's collision owner,
//! with the host release of what `GameInit` made.
//!
//! Game.exe 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27:
//! - `C_PhThing::Init` GAME 0x459fd0 (mafia-re c894500
//!   game/actors/C_PhThings.cpp:44-63, 100%);
//! - `C_PhThing::GameInit` GAME 0x45a120 (mafia-re c894500
//!   game/actors/C_PhThings.cpp:65-129, 96.70%;
//!   read on the binary, REA
//!   ev_d6d140303c298e502d2d07b1a4d31ff8676f88649ca5a27587c7c171d3044c5b and
//!   llvm-objdump);
//! - `C_box_new::GameInit` GAME 0x567650 (mafia-re c894500
//!   game/actors/C_box_new.cpp:42-74, 100%).
//!
//! The arithmetic is in [`crate::ph_thing_state`]; this file sequences it
//! with the frame, collision, sound and act-state effects.
use super::game_init::live_frame_key;
use super::*;
use crate::frame_sound::SoundKey;
use crate::frame_transform::FrameKey;
use crate::game_collision::{DynamicCollisionMatrix, GameCollision, DYNCOLLF_PHTHING, DYNCOLL_OBB};
use crate::model_loading::ModelArena;
use crate::ph_thing_state::{
    bound_sphere_radius, velocity_square, BoxInertiaArm, PhThingSound, SphereRadiusArm,
};
use crate::scene_ownership::SceneKey;

#[path = "ph_thing_game_init/public_physics.rs"]
mod public_physics;
pub(super) use public_physics::PublicPhysics;
pub(crate) use public_physics::TemporaryBoxKind;

/// `CreateFrame(FRAME_SOUND)` as the caller's driver owner runs it. A host
/// failure that leaves a frame behind releases it before returning.
pub type PhThingSoundCreator<'a> = dyn FnMut(&mut ModelArena) -> Result<SoundKey, String> + 'a;

/// What one `C_box_new::GameInit` chose, for diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoxNewGameInitReport {
    /// `None` for a wheel.
    pub inertia: Option<BoxInertiaArm>,
    pub sphere: SphereRadiusArm,
}

fn arena_error(stage: &str, error: impl std::fmt::Debug) -> String {
    format!("{stage}: {error:?}")
}

impl ActorWorld {
    fn box_frame_key(
        &self,
        arena: &ModelArena,
        actor: ActorReferenceId,
    ) -> Result<FrameKey, String> {
        let i = self
            .index(actor)
            .map_err(|error| arena_error("C_PhThing actor", error))?;
        if self.actors[i].box_new.is_none() || self.actors[i].state.vtable != ActorVtable::BoxNew {
            return Err("C_box_new: the actor is not a box".into());
        }
        let frame = self.actors[i]
            .state
            .frame
            .ok_or("C_PhThing: no frame (natively dereferenced)")?;
        live_frame_key(arena, frame)
    }

    /// GAME 0x459fd0 `C_PhThing::Init` after the base `C_actor::Init` (which
    /// the caller ran): `pos = GetWorldPos()`, the matrices from the world
    /// matrix (see [`crate::ph_thing_state::PhThingState::take_world_matrix`]),
    /// `dir` its third row, then `DebustizeFrame(frm)`. A refusal before the
    /// first store has no effect; one after keeps the stores made.
    pub fn ph_thing_init(
        &mut self,
        arena: &mut ModelArena,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        let key = if self.state(actor).is_ok_and(|base| {
            matches!(
                base.vtable,
                ActorVtable::PublicPhysics | ActorVtable::DropInWeapon
            )
        }) {
            self.public_physics_frame(arena, actor)?
        } else {
            self.box_frame_key(arena, actor)?
        };
        let pos = arena
            .frame_world_position(key)
            .map_err(|error| arena_error("GetWorldPos", error))?;
        let world = arena
            .world_matrix(key)
            .map_err(|error| arena_error("GetMatrix", error))?;
        let i = self.index(actor).unwrap();
        self.actors[i].state.set_pos(pos);
        let thing = self.actors[i]
            .physical_thing_mut()
            .ok_or("C_PhThing state unavailable")?;
        let dir = thing.take_world_matrix(world)?;
        self.actors[i].state.set_dir(dir);
        debustize_frame(arena, Some(key))
    }

    /// What `C_box_new::GameInit` dereferences or this port cannot repeat,
    /// checked with no effect: the base admission, a box with a live frame
    /// (InitBox and `C_PhThing::GameInit` read it), and a collision object in
    /// no cell (`GameInit` clears it with `memset`, which over an object
    /// still listed would leave its cell naming it; a second `GameInit` is
    /// not ported).
    pub fn box_new_game_init_admission(
        &self,
        arena: &ModelArena,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        self.base_game_init_admission(arena, actor)?;
        self.box_frame_key(arena, actor)?;
        let bx = self.actors[self.index(actor).unwrap()]
            .box_new
            .as_ref()
            .unwrap();
        if bx.thing.coll.in_cell() {
            return Err(
                "C_PhThing::GameInit over a thing still in the dynamic grid (a second GameInit is not ported)"
                    .into(),
            );
        }
        if matches!(bx.thing.sound, PhThingSound::Frame(_)) {
            return Err(
                "C_PhThing::GameInit over a thing holding a sound frame (a second GameInit is not ported)"
                    .into(),
            );
        }
        Ok(())
    }

    /// GAME 0x567650 `C_box_new::GameInit`, in binary order:
    /// - `gravity_force = (0, -1, 0)`;
    /// - with `is_box` `InitBox` (weight, zero velocity, friction), else
    ///   `InitWheel` (radius, width, weight, zero velocity, friction,
    ///   rolling friction); each calls `SetActState(ACTSTATE_INACTIVE)` for
    ///   the zero velocity, raising `act_state_changed` when it stores;
    /// - `C_PhThing::GameInit` (see [`Self::ph_thing_game_init`]);
    /// - `hit = false`.
    ///
    /// Stops after the admission keep the effects already made; the box
    /// state is the actor's own throughout.
    pub fn box_new_game_init(
        &mut self,
        arena: &mut ModelArena,
        scene: SceneKey,
        actor: ActorReferenceId,
        collision: &mut GameCollision,
        create_sound: &mut PhThingSoundCreator<'_>,
        act_state_changed: &mut bool,
    ) -> Result<BoxNewGameInitReport, String> {
        self.box_new_game_init_admission(arena, actor)?;
        let key = self.box_frame_key(arena, actor)?;
        let i = self.index(actor).unwrap();
        let mut bx = self.actors[i].box_new.take().unwrap();
        let result = self.box_new_game_init_body(
            arena,
            scene,
            actor,
            key,
            &mut bx,
            collision,
            create_sound,
            act_state_changed,
        );
        self.actors[i].box_new = Some(bx);
        result
    }

    #[allow(clippy::too_many_arguments)]
    fn box_new_game_init_body(
        &mut self,
        arena: &mut ModelArena,
        scene: SceneKey,
        actor: ActorReferenceId,
        key: FrameKey,
        bx: &mut BoxNewState,
        collision: &mut GameCollision,
        create_sound: &mut PhThingSoundCreator<'_>,
        act_state_changed: &mut bool,
    ) -> Result<BoxNewGameInitReport, String> {
        bx.thing.gravity_force = [0.0, -1.0, 0.0];
        let world = &mut *self;
        let changed = &mut *act_state_changed;
        let mut set_inactive = || {
            world
                .set_actor_act_state(actor, ACTSTATE_INACTIVE, Some(&mut *changed))
                .map(|_| ())
                .map_err(|error| arena_error("SetActState", error))
        };
        let inertia = if bx.is_box != 0 {
            let thing = bx.thing_box();
            let mut bbox = || {
                arena
                    .hr_bound_volume(key)
                    .map(|volume| volume.bbox)
                    .map_err(|error| arena_error("GetHRBoundVolume", error))
            };
            Some(bx.thing.init_box(thing, &mut set_inactive, &mut bbox)?)
        } else {
            let wheel = bx.thing_wheel();
            bx.thing.init_wheel(wheel, &mut set_inactive)?;
            None
        };
        let sphere = self.ph_thing_game_init(
            arena,
            scene,
            actor,
            key,
            &mut bx.thing,
            collision,
            create_sound,
            act_state_changed,
        )?;
        bx.hit = 0;
        Ok(BoxNewGameInitReport { inertia, sphere })
    }

    /// GAME 0x45a120 `C_PhThing::GameInit`, in binary order:
    /// - `C_actor::GameInit` ([`Self::base_game_init`]);
    /// - the matrices from the world matrix, `dir` its third row and `pos`
    ///   its fourth;
    /// - the sphere around the frame's hierarchy box (see
    ///   [`crate::ph_thing_state::bound_sphere_radius`]), then `coll` cleared
    ///   and set: an oriented box at `pos` with that sphere, the box, the
    ///   frame, the live matrices, this owner, `DYNCOLLF_PHTHING`;
    /// - `DynInsert(&coll)`, then `DynUpdate(&coll)`;
    /// - `center` (the offset through `matrix`, else `pos`), the spring force,
    ///   the turning velocity, the rest time, the contact position, `rest_limit`
    ///   .6, `still_time`, `rest_pos = pos`;
    /// - `sound = CreateFrame(FRAME_SOUND)`, linked to the scene's primary
    ///   sector (`LinkTo(sector, 0)`) and put at the origin unless its
    ///   position is locked (flag 0x80);
    /// - the contact materials, the hit index, impulse and time cleared,
    ///   `time_scale` 1, `wake_resets_rest` set;
    /// - `SetActState(ACTSTATE_INACTIVE)` when the velocity's square is below
    ///   .01.
    #[allow(clippy::too_many_arguments)]
    fn ph_thing_game_init(
        &mut self,
        arena: &mut ModelArena,
        scene: SceneKey,
        actor: ActorReferenceId,
        key: FrameKey,
        thing: &mut crate::ph_thing_state::PhThingState,
        collision: &mut GameCollision,
        create_sound: &mut PhThingSoundCreator<'_>,
        act_state_changed: &mut bool,
    ) -> Result<SphereRadiusArm, String> {
        self.base_game_init(arena, scene, actor)?;
        let world = arena
            .world_matrix(key)
            .map_err(|error| arena_error("GetMatrix", error))?;
        let dir = thing.take_world_matrix(world)?;
        let pos = [world.elements[12], world.elements[13], world.elements[14]];
        let i = self.index(actor).unwrap();
        self.actors[i].state.set_dir(dir);
        self.actors[i].state.set_pos(pos);
        let bbox = arena
            .hr_bound_volume(key)
            .map_err(|error| arena_error("GetHRBoundVolume", error))?
            .bbox;
        let (radius, sphere) = bound_sphere_radius(bbox);
        let coll = &mut thing.coll;
        coll.clear();
        coll.kind = DYNCOLL_OBB;
        coll.sphere_pos = pos;
        coll.sphere_radius = radius;
        coll.inv_matrix = Some(DynamicCollisionMatrix::PhThingInvMatrix(actor));
        coll.owner = Some(actor);
        coll.flags = DYNCOLLF_PHTHING;
        coll.bbox = bbox;
        coll.frame = Some(arena.lookup_reference(key));
        coll.matrix = Some(DynamicCollisionMatrix::PhThingMatrix(actor));
        collision
            .dyn_insert(coll)
            .map_err(|error| arena_error("DynInsert", error))?;
        collision
            .dyn_update(coll)
            .map_err(|error| arena_error("DynUpdate", error))?;
        thing.place_center(pos);
        thing.spring_force = 0.0;
        thing.rot_velocity = [0.0; 3];
        thing.rest_time = 0.0;
        thing.contact_pos = [0.0; 3];
        thing.rest_pos = pos;
        thing.rest_limit = f32::from_bits(0x3f19_999a);
        thing.still_time = 0;
        // Deliberate host stop. Natively the NULL arm (mafia-re c894500
        // game/actors/C_PhThings.cpp:115-120) stores a NULL `CreateFrame`
        // result in `sound`, skips the `if (sound)` LinkTo and SetPos and
        // goes on to the clears and the tail SetActState. The port does not
        // run that arm: a host creation failure stops here before `sound`
        // or anything after it is written, and the effects made so far (the
        // grid entry among them) stay for the host release.
        let sound =
            create_sound(arena).map_err(|error| arena_error("CreateFrame(FRAME_SOUND)", error))?;
        thing.sound = PhThingSound::Frame(arena.lookup_reference(sound.frame()));
        let primary = arena
            .scene_primary_sector(scene)
            .map_err(|error| arena_error("GetPrimarySector", error))?
            .frame();
        arena
            .link_frame(sound.frame(), Some(primary), 0)
            .map_err(|error| arena_error("sound LinkTo(primary sector)", error))?;
        arena
            .graph
            .set_frame_position_xyz(sound.frame(), 0.0, 0.0, 0.0)
            .map_err(|error| arena_error("sound SetPos", error))?;
        thing.contact_materials = [0; crate::ph_thing_state::PHTHING_BOX_POINTS];
        thing.hit_index = 0;
        thing.hit_impulse = 0.0;
        thing.hit_sound_time = 0;
        thing.time_scale = 1.0;
        thing.wake_resets_rest = 1;
        if velocity_square(thing.velocity) < f32::from_bits(0x3c23_d70a) {
            self.set_actor_act_state(actor, ACTSTATE_INACTIVE, Some(act_state_changed))
                .map_err(|error| arena_error("SetActState", error))?;
        }
        Ok(sphere)
    }

    /// Host release of what `C_PhThing::GameInit` made, for terminal
    /// disposal: the sound frame's creator reference released, then the
    /// collision object out of the grid (`DynErase`). Natively
    /// `C_PhThing::GameDone` (GAME 0x45a630) does these two after
    /// `C_actor::GameDone`, from `C_game::Done`, which returns at once after
    /// an interrupted `Init`; this release is not that body and runs only to
    /// let the session's owners be disposed. Returns whether anything was
    /// held.
    pub fn release_ph_thing_game_init(
        &mut self,
        arena: &mut ModelArena,
        collision: &mut GameCollision,
        actor: ActorReferenceId,
    ) -> Result<bool, String> {
        let i = self
            .index(actor)
            .map_err(|error| arena_error("C_PhThing actor", error))?;
        let Some(thing) = self.actors[i].physical_thing_mut() else {
            return Ok(false);
        };
        let mut held = false;
        if let PhThingSound::Frame(sound) = thing.sound {
            let key = live_frame_key(arena, sound)?;
            arena
                .release(key)
                .map_err(|error| arena_error("sound Release", error))?;
            thing.sound = PhThingSound::Null;
            held = true;
        }
        if thing.coll.in_cell() {
            collision
                .dyn_erase(&mut thing.coll)
                .map_err(|error| arena_error("DynErase", error))?;
            held = true;
        }
        // mafia-re 2a0d9f5 game/actors/C_PhThings.cpp:158-165.
        thing.surrounding.clear();
        Ok(held)
    }

    /// The boxes still holding `GameInit` state (a sound frame or a grid
    /// cell), which deleting them would leak.
    pub fn ph_things_holding_game_init_state(&self) -> Vec<ActorReferenceId> {
        self.actors
            .iter()
            .filter(|entry| {
                entry.physical_thing().is_some_and(|thing| {
                    thing.coll.in_cell() || matches!(thing.sound, PhThingSound::Frame(_))
                })
            })
            .map(|entry| entry.lifetime.reference())
            .collect()
    }
}

/// A census of a mission's boxes (host diagnostics; no native counterpart):
/// which `C_box_new::GameInit` branches their current data would take.
/// Before any box `GameInit` this is a prediction from the data as loaded
/// (`Init` and `LoadData`). Its only effect is the refresh of a stale cached
/// hierarchy box, which `GetHRBoundVolume` makes on every read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BoxNewCensus {
    /// `is_box` nonzero (InitBox) and zero (InitWheel); `is_box_not_one` the
    /// nonzero values other than 1 (still a box natively).
    pub boxes: usize,
    pub wheels: usize,
    pub is_box_not_one: usize,
    /// The LoadData variants (`None` without a flag byte).
    pub loaded: Vec<(Option<BoxLoadFlag>, usize)>,
    /// A hit sound (`hit_sound != -1`) and a material (`!= -1`).
    pub hit_sound: usize,
    pub material: usize,
    /// The InitBox inertia arms the boxes' weights and hierarchy boxes
    /// select, and the GameInit sphere-radius arms.
    pub inertia: Vec<(BoxInertiaArm, usize)>,
    pub sphere: Vec<(SphereRadiusArm, usize)>,
    /// Hierarchy boxes with min above max on an axis (an empty hierarchy
    /// keeps the constructor's inverted box).
    pub inverted_bbox: usize,
    /// No frame; a frame no longer live in the arena; a hierarchy box that
    /// `GetHRBoundVolume` refused.
    pub frameless: usize,
    pub dead_frame: usize,
    pub bounds_error: usize,
    /// Hierarchy boxes whose validity flag (0x40) was clear when read: the
    /// read refreshed them first, as `GetHRBoundVolume` does in `GameInit`.
    pub stale_bounds: usize,
    /// With the session's dynamic grid: the distinct cells the matrices'
    /// positions fall in, and the positions whose column or row the
    /// unsigned clamp moved to the last one.
    pub grid_cells: usize,
    pub clamped_to_last_cell: usize,
    /// Boxes holding a sound frame or a grid cell now.
    pub holding_game_init_state: usize,
}

impl ActorWorld {
    /// The census of every box in this world (see [`BoxNewCensus`]). The
    /// hierarchy boxes are read through `GetHRBoundVolume`, which refreshes
    /// a stale one in the arena as the port's `InitBox` and `GameInit` do.
    pub fn box_new_census(
        &self,
        arena: &mut ModelArena,
        grid: Option<&crate::game_collision::DynamicCollisionGrid>,
    ) -> BoxNewCensus {
        use std::collections::{BTreeMap, BTreeSet};
        let mut census = BoxNewCensus::default();
        let mut loaded = BTreeMap::new();
        let mut inertia = BTreeMap::new();
        let mut sphere = BTreeMap::new();
        let mut cells = BTreeSet::new();
        for entry in &self.actors {
            let Some(bx) = entry.box_new.as_ref() else {
                continue;
            };
            if bx.is_box != 0 {
                census.boxes += 1;
                census.is_box_not_one += usize::from(bx.is_box != 1);
            } else {
                census.wheels += 1;
            }
            *loaded.entry(bx.loaded).or_insert(0) += 1;
            census.hit_sound += usize::from(bx.thing.hit_sound != -1);
            census.material += usize::from(bx.thing.material != -1);
            census.holding_game_init_state += usize::from(
                bx.thing.coll.in_cell() || matches!(bx.thing.sound, PhThingSound::Frame(_)),
            );
            if let Some(grid) = grid {
                let pos = [
                    bx.thing.matrix.elements[12],
                    bx.thing.matrix.elements[13],
                    bx.thing.matrix.elements[14],
                ];
                let (cell, clamped) =
                    crate::game_collision::dynamic_cell_coordinates_clamped(grid, pos);
                cells.insert(cell);
                census.clamped_to_last_cell += usize::from(clamped);
            }
            let Some(frame) = entry.state.frame else {
                census.frameless += 1;
                continue;
            };
            let Ok(key) = live_frame_key(arena, frame) else {
                census.dead_frame += 1;
                continue;
            };
            census.stale_bounds +=
                usize::from(arena.state(key).is_ok_and(|state| state.flags & 0x40 == 0));
            let Ok(bounds) = arena.hr_bound_volume(key) else {
                census.bounds_error += 1;
                continue;
            };
            let [min, max] = bounds.bbox;
            census.inverted_bbox += usize::from((0..3).any(|axis| min[axis] > max[axis]));
            *sphere
                .entry(bound_sphere_radius(bounds.bbox).1)
                .or_insert(0) += 1;
            if bx.is_box != 0 {
                let [a, b, c] = crate::ph_thing_state::box_padded_edges(bounds.bbox);
                let (_, arm) = crate::ph_thing_state::box_inverse_inertia(a, b, c, bx.weight);
                *inertia.entry(arm).or_insert(0) += 1;
            }
        }
        census.loaded = loaded.into_iter().collect();
        census.inertia = inertia.into_iter().collect();
        census.sphere = sphere.into_iter().collect();
        census.grid_cells = cells.len();
        census
    }
}
