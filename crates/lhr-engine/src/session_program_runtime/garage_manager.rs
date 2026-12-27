//! Modal CarManager host boundary. Candidate order and filters follow
//! mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:3444-3549 (GAME RVA 0x20d490).
#![forbid(unsafe_code)]

use super::{
    actor_error, live_car, ActorReferenceId, ActorWorld, FrameReferenceId, GarageManagerTicket,
    GarageOwners, MenuState, ModelArena, RuntimeError, ScriptGarageResult, ACTOR_CAR,
};
use crate::car_database::CarActorModel;
use crate::frame_lookup::MAX_LOOKUP_VISITS;
use crate::frame_transform::FrameKey;
use crate::model_loading::ModelKey;
use crate::scene_ownership::SceneKey;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GarageManagerCar {
    pub slot: Option<usize>,
    /// Display descriptor. Mission-only cars obtain theirs from the model
    /// at menu creation, without becoming permanent garage entries.
    pub car: u32,
    pub actor: Option<ActorReferenceId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GarageManagerRequest {
    pub(in crate::mission_load_session) ticket: GarageManagerTicket,
    pub owner: Option<ActorReferenceId>,
    pub pc: u32,
    pub cars: Vec<GarageManagerCar>,
    pub protected_car: Option<ActorReferenceId>,
    pub(super) destroy: Vec<usize>,
}

pub(super) fn frame_error(error: impl std::fmt::Debug) -> RuntimeError {
    RuntimeError::Effect(format!("garage frame: {error:?}"))
}

pub(super) fn frame_key(
    arena: &ModelArena,
    reference: FrameReferenceId,
) -> Result<FrameKey, RuntimeError> {
    let key = FrameKey(reference.identity());
    if arena.lookup_reference(key) != reference {
        return Err(RuntimeError::Domain("stale garage frame"));
    }
    Ok(key)
}

#[derive(Default)]
pub(super) struct GarageArea {
    min: [f32; 3],
    max: [f32; 3],
}

fn garage_marker(
    arena: &ModelArena,
    scene: SceneKey,
    name: &[u8],
    prefixed: &[u8],
) -> Result<Option<FrameKey>, RuntimeError> {
    for query in [name, prefixed] {
        if let Some(frame) = arena
            .scene_find_frame(scene, Some(query), 0xffff, MAX_LOOKUP_VISITS)
            .map_err(frame_error)?
        {
            return Ok(Some(frame));
        }
    }
    Ok(None)
}

pub(super) fn garage_marker_a(
    arena: &ModelArena,
    scene: SceneKey,
) -> Result<Option<FrameKey>, RuntimeError> {
    garage_marker(
        arena,
        scene,
        b"oblast_garaze_a",
        b"watercity.oblast_garaze_a",
    )
}

impl GarageArea {
    pub(super) fn lookup(
        arena: &mut ModelArena,
        scene: FrameReferenceId,
    ) -> Result<Option<Self>, RuntimeError> {
        let scene = SceneKey(frame_key(arena, scene)?);
        let a = garage_marker_a(arena, scene)?;
        let b = garage_marker(
            arena,
            scene,
            b"oblast_garaze_b",
            b"watercity.oblast_garaze_b",
        )?;
        // The first marker turns on the filter. With no second marker,
        // both corners retain the original zero-vector initialization.
        let Some(a) = a else { return Ok(None) };
        let Some(b) = b else {
            return Ok(Some(Self::default()));
        };
        let a = arena.frame_world_position(a).map_err(frame_error)?;
        let b = arena.frame_world_position(b).map_err(frame_error)?;
        Ok(Some(Self {
            min: std::array::from_fn(|i| a[i].min(b[i])),
            max: std::array::from_fn(|i| a[i].max(b[i])),
        }))
    }

    pub(super) fn excludes(&self, pos: [f32; 3]) -> bool {
        [0, 2]
            .into_iter()
            .any(|i| pos[i] < self.min[i] || pos[i] > self.max[i])
    }
}

impl GarageOwners<'_> {
    // mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:2320-2364. GetIDByActor
    // resolves the model file's variant, independent of GARAGE_ADDCAR's color.
    pub(super) fn actor_descriptor(
        &self,
        world: &ActorWorld,
        arena: &ModelArena,
        actor: ActorReferenceId,
    ) -> Result<u32, RuntimeError> {
        let reference = world
            .state(actor)
            .map_err(actor_error)?
            .frame
            .ok_or(RuntimeError::Domain("garage car has no model"))?;
        let frame = frame_key(arena, reference)?;
        let file_name = arena
            .model_file_name_or_empty(ModelKey(frame))
            .map_err(frame_error)?;
        let car = world.car(actor).map_err(actor_error)?;
        self.require_database()?;
        Ok(self.database.get_id_by_actor(Some(&CarActorModel {
            file_name: Some(file_name),
            actual_level: live_car::actual_level(car)?,
        })))
    }

    pub(super) fn manager(
        &mut self,
        world: &ActorWorld,
        arena: &mut ModelArena,
        scene: FrameReferenceId,
        ticket: GarageManagerTicket,
        owner: Option<ActorReferenceId>,
        pc: u32,
    ) -> Result<ScriptGarageResult, RuntimeError> {
        if self.menus.take_return(&ticket)? {
            return Ok(ScriptGarageResult::Complete);
        }
        // The UI can have a single active caller. A second program must
        // wait its turn and cannot take the first one's close response.
        if !matches!(self.menus.state, MenuState::Idle) {
            return Ok(ScriptGarageResult::WaitingForManager);
        }
        let area = GarageArea::lookup(arena, scene)?;
        let mut cars = Vec::new();
        for (index, slot) in self.progress.garage.slots.iter().enumerate() {
            let actor = if let Some(handle) = slot.actor {
                let actor = self.session.actor(handle)?;
                let state = world.state(actor).map_err(actor_error)?;
                if let Some(reference) = state.frame {
                    let frame = frame_key(arena, reference)?;
                    if !arena.graph.frame_is_on(frame).map_err(frame_error)? {
                        continue;
                    }
                }
                Some(actor)
            } else if slot.car != 0 {
                None
            } else {
                continue;
            };
            cars.push(GarageManagerCar {
                slot: Some(index),
                car: slot.car,
                actor,
            });
        }
        for &actor in self
            .lists
            .active_actors()
            .iter()
            .chain(self.lists.inactive_actors())
        {
            let state = world.state(actor).map_err(actor_error)?;
            if state.actor_type() != ACTOR_CAR || state.get_dead() {
                continue;
            }
            let frame = state
                .frame
                .map(|reference| frame_key(arena, reference))
                .transpose()?;
            if let Some(frame) = frame {
                if !arena.graph.frame_is_on(frame).map_err(frame_error)? {
                    continue;
                }
            }
            // CarManager compares C_actor::GetPos, which can differ from
            // the linked frame's world position during a script move.
            let pos = state.pos();
            if area.as_ref().is_some_and(|area| area.excludes(pos)) {
                continue;
            }
            let frame = frame.ok_or(RuntimeError::Domain("garage mission car has no frame"))?;
            let name = arena.frame_name_or_empty(frame).map_err(frame_error)?;
            if name.windows(b"nesahat".len()).any(|s| s == b"nesahat")
                || cars.iter().any(|item| item.actor == Some(actor))
            {
                continue;
            }
            cars.push(GarageManagerCar {
                slot: None,
                car: 0,
                actor: Some(actor),
            });
        }
        // GM_GarageManager::OnCreate, mafia-re 2a0d9f5
        // game/ui/g_m_func.cpp:2393-2404. Resolve only zero descriptors.
        for item in &mut cars {
            if item.car == 0 {
                let actor = item
                    .actor
                    .ok_or(RuntimeError::Domain("garage manager actor unavailable"))?;
                item.car = self.actor_descriptor(world, arena, actor)?;
            }
        }
        self.menus.state = MenuState::Garage(GarageManagerRequest {
            ticket,
            owner,
            pc,
            cars,
            protected_car: self.session.protected,
            destroy: Vec::new(),
        });
        Ok(ScriptGarageResult::WaitingForManager)
    }
}
