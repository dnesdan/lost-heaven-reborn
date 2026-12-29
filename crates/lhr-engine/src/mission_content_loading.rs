//! Host composition of the source-backed scene2 actor and program arms.
//!
//! Actors attach to the caller's live arena and load map. Programs retain actual
//! CProgram source owners; no compiler, GameInit or scheduler is supplied here.
//! Allocation seeds use an explicit host zero-value policy, not observed
//! original heap bytes. Actor backing is a typed lifetime lease, not a byte
//! object. This composition receives no original-function credit.
use crate::actor_frames::ModelActorFrames;
use crate::actor_world::*;
use crate::entity_actor::{EntityResourceSlot, EntitySeed};
use crate::frame_lookup::ModelFrameLookup;
use crate::human_actor::{
    HumanAnimationMachineSeed, HumanAuxiliarySeed, HumanProperties, HumanResourceSlot, HumanSeed,
};
use crate::mission_actor_stream::{MissionActorLoader, OriginalLoadMap};
use crate::model_loading::ModelArena;
use crate::original_program::*;
use crate::player_actor::PlayerSeed;
use crate::railway_actor::{RailwayAllocation, RailwaySeed, RailwayVectorSlot};
use crate::script_scheduler::{ActorReferenceId, FrameReferenceId};
use crate::traffic_generator::{
    TrafficAllocationId, TrafficBackingKind, TrafficGeneratorSeed, TrafficHeap,
};
use lhr_assets::scene_actor_stream::Chunk;
use std::collections::BTreeMap;

#[path = "mission_content_differences.rs"]
mod differences;
#[path = "mission_program_lifecycle.rs"]
mod global_program_lifecycle;
#[path = "mission_program_world.rs"]
mod program_world;
pub use global_program_lifecycle::{
    finish_global_programs, initialize_global_programs, GameGlobalProgramRunner,
    GlobalProgramDiscard, GlobalProgramError, GlobalProgramOperation, GlobalProgramOwner,
    MissionGlobalProgramError, NamedGlobalProgramError, NamedGlobalProgramOutcome,
};
pub use program_world::{
    DetectorTickError, EntityTickError, GameGlobalProgramWorldRunner, MissionProgramDiagnostic,
    MissionProgramWorldContext, ProgramWorldLocales,
};

/// One actual source owner shared by every reached actor/program root.
/// Terminal disposal is host cleanup of these source lifetimes, not GameDone.
pub struct MissionContentOwner {
    pub actors: MissionActorLoader,
    programs: Vec<CProgram>,
    diff_programs: Vec<CProgram>,
    pending_program: Option<CProgram>,
    memory: ContentMemory,
    mission_path: Option<Vec<u8>>,
    pub cursor: usize,
    stopped: bool,
    terminal_entered: bool,
    terminal_complete: bool,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum SetupActorKind {
    Player,
    Car,
}
impl Default for MissionContentOwner {
    fn default() -> Self {
        let empty = SourceBacking {
            storage: None,
            capacity: 0,
        };
        let mut world =
            ActorWorld::new(0, 0, empty, empty, empty).expect("empty actor collections");
        // Explicit source-host resource/random seed, not an original heap image
        // or the game's post-startup random state.
        world
            .configure_car_resources(1)
            .expect("bounded source car resources");
        Self {
            actors: MissionActorLoader::borrowing_scene_map(world),
            programs: Vec::new(),
            diff_programs: Vec::new(),
            pending_program: None,
            memory: ContentMemory::default(),
            mission_path: None,
            cursor: 0,
            stopped: false,
            terminal_entered: false,
            terminal_complete: false,
        }
    }
}
impl MissionContentOwner {
    pub(crate) fn create_setup_actor(
        &mut self,
        kind: SetupActorKind,
    ) -> Result<Option<ActorReferenceId>, ActorCreationError> {
        if self.stopped || self.terminal_entered {
            return Err(ActorCreationError {
                actor: None,
                source: ActorWorldError::Effect {
                    stage: "create_setup_actor",
                    detail: "mission content is stopped or terminal".into(),
                },
            });
        }
        let native_kind = match kind {
            SetupActorKind::Player => 2,
            SetupActorKind::Car => 4,
        };
        self.actors
            .world
            .create_actor(native_kind, &mut self.memory)
    }

    /// Whether game code may still create actors in this content (it is
    /// neither stopped nor in terminal disposal).
    pub(crate) fn admits_game_actors(&self) -> bool {
        !(self.stopped || self.terminal_entered)
    }

    /// Actor programs and temporary actor creation share the same heap and world.
    pub(crate) fn script_actor_owners(&mut self) -> (&mut ActorWorld, Option<&mut ContentMemory>) {
        let available = self.admits_game_actors();
        (
            &mut self.actors.world,
            available.then_some(&mut self.memory),
        )
    }

    // Destruction must still be possible after the creation gate has closed.
    pub(crate) fn delete_temporary_box(
        &mut self,
        arena: &mut ModelArena,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        self.actors
            .world
            .delete_public_physics(
                actor,
                &mut ModelActorFrames::borrow(arena, true),
                &mut self.memory,
            )
            .map_err(|e| format!("temporary physics Release: {e:?}"))
    }

    /// `C_game::Init`'s `new C_don_ocas` over this content's actor world
    /// and heap (see [`ActorWorld::create_don_ocas`]).
    pub(crate) fn create_don_ocas(
        &mut self,
    ) -> Result<Option<ActorReferenceId>, ActorCreationError> {
        if self.stopped || self.terminal_entered {
            return Err(ActorCreationError {
                actor: None,
                source: ActorWorldError::Effect {
                    stage: "create_don_ocas",
                    detail: "mission content is stopped or terminal".into(),
                },
            });
        }
        self.actors.world.create_don_ocas(&mut self.memory)
    }

    /// Release the mission reference removed by BoxPlacementAdd, after
    /// the program dispatch lease and GameDone have both finished.
    pub(crate) fn release_box_actor(
        &mut self,
        arena: &mut ModelArena,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        let world = &mut self.actors.world;
        let mut frames = ModelActorFrames::borrow(arena, true);
        match world.state(actor).map_err(|e| format!("{e:?}"))?.vtable {
            ActorVtable::Detector => world.release_detector(actor, &mut frames, &mut self.memory),
            ActorVtable::Base => world.release(
                actor,
                &mut ContentFrames {
                    frames,
                    memory: &mut self.memory,
                },
            ),
            _ => return Err("unsupported box frame actor Release".into()),
        }
        .map(|_| ())
        .map_err(|e| format!("box frame actor Release: {e:?}"))
    }

    /// Test creation of a factory actor of `kind` added to the mission's
    /// actors, as the scene2 load would.
    #[cfg(test)]
    pub(crate) fn set_stopped_for_test(&mut self, stopped: bool) {
        self.stopped = stopped;
    }

    #[cfg(test)]
    pub(crate) fn create_mission_actor_for_test(&mut self, kind: u32) -> ActorReferenceId {
        let actor = self
            .actors
            .world
            .create_actor(kind, &mut self.memory)
            .unwrap()
            .unwrap();
        self.actors
            .world
            .add_actor(Some(actor), false, &mut self.memory)
            .unwrap();
        actor
    }

    /// Test `C_traffic_generator::LoadData` of `payload` through the
    /// content's heap, as the scene2 load would.
    #[cfg(test)]
    pub(crate) fn load_traffic_generator_for_test(
        &mut self,
        actor: ActorReferenceId,
        payload: &[u8],
    ) {
        let mut reader = crate::traffic_generator::TrafficChunkReader::new(payload);
        assert!(self
            .actors
            .world
            .load_traffic_generator_data(actor, &mut reader, &mut self.memory)
            .unwrap());
    }

    /// Test source text for a detector's embedded program, allocated from
    /// the content's program storage as the scene2 load would.
    #[cfg(test)]
    pub(crate) fn set_detector_source_for_test(&mut self, actor: ActorReferenceId, source: &[u8]) {
        let mut program = self
            .actors
            .world
            .take_detector_program(actor)
            .unwrap()
            .unwrap();
        program
            .set_source_code(Some(source), &mut self.memory)
            .unwrap();
        self.actors
            .world
            .return_detector_program(actor, Some(program))
            .unwrap();
    }

    pub(crate) fn init_setup_actor(
        &mut self,
        actor: ActorReferenceId,
        frame: FrameReferenceId,
        arena: &mut ModelArena,
        installation: &lhr_assets::Installation,
    ) -> Result<bool, ActorWorldError> {
        if self.stopped || self.terminal_entered {
            return Err(ActorWorldError::Effect {
                stage: "init_setup_actor",
                detail: "mission content is stopped or terminal".into(),
            });
        }
        let mut frames =
            ModelActorFrames::borrow(arena, true).with_car_resources(Some(installation));
        self.actors.world.init(actor, Some(frame), &mut frames)
    }

    pub(crate) fn add_setup_actor(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<(), ActorWorldError> {
        if self.stopped || self.terminal_entered {
            return Err(ActorWorldError::Effect {
                stage: "add_setup_actor",
                detail: "mission content is stopped or terminal".into(),
            });
        }
        self.actors
            .world
            .add_actor(Some(actor), false, &mut self.memory)
    }

    /// Caller supplies the live mission path before root dispatch. The actual
    /// startup replacement owner is borrowed separately at each invocation.
    pub fn set_program_context(&mut self, path: Option<Vec<u8>>) -> Result<(), String> {
        if self.cursor != 0 || self.stopped || self.terminal_entered {
            return Err("mission content invocation already entered".into());
        }
        self.mission_path = path;
        Ok(())
    }
    pub fn mission_path(&self) -> Option<&[u8]> {
        self.mission_path.as_deref()
    }
    pub fn programs(&self) -> &[CProgram] {
        &self.programs
    }
    /// Test staging of one live program (owner, runtime) while the writers
    /// that would reach that state natively stay unported.
    #[cfg(test)]
    pub(crate) fn program_mut_for_tests(&mut self, index: usize) -> Option<&mut CProgram> {
        self.programs.get_mut(index)
    }
    pub fn pending_program(&self) -> Option<&CProgram> {
        self.pending_program.as_ref()
    }
    pub fn live_allocation_count(&self) -> usize {
        self.memory.actors.len()
            + self.memory.collections.len()
            + self.memory.programs.len()
            + self.actors.world.live_car_allocation_count()
            + self.memory.traffic_heap.live_allocations()
    }
    pub fn live_car_allocation_count(&self) -> usize {
        self.actors.world.live_car_allocation_count()
    }
    pub fn live_car_table_allocation_count(&self) -> usize {
        self.actors.world.live_car_table_allocation_count()
    }
    pub fn live_car_track_count(&self) -> usize {
        self.actors.world.live_car_track_count()
    }
    /// Includes embedded actor runtimes and detached embedded programs whose
    /// storage cannot be proven released. Source disposal must refuse before
    /// it enters a destructor or destroys any unrelated source.
    pub fn has_retained_program_runtime(&self) -> bool {
        self.programs
            .iter()
            .chain(self.pending_program.iter())
            .any(|program| program.runtime().is_some())
            || self.actors.world.program_disposal_pending()
    }
    pub fn live_program_count(&self) -> usize {
        self.programs
            .iter()
            .chain(self.diff_programs.iter())
            .chain(self.pending_program.iter())
            .filter(|program| program.phase() != ProgramPhase::Dead)
            .count()
    }
    pub fn terminal_complete(&self) -> bool {
        self.terminal_complete
    }
    pub fn load_actors(
        &mut self,
        root: Chunk<'_>,
        arena: &mut ModelArena,
        map: &mut OriginalLoadMap,
        patches: &crate::program_patch::ProgramPatchTable,
    ) -> Result<(), String> {
        self.load_actors_with_car_resources(root, arena, map, patches, None)
    }
    pub fn load_actors_with_car_resources(
        &mut self,
        root: Chunk<'_>,
        arena: &mut ModelArena,
        map: &mut OriginalLoadMap,
        patches: &crate::program_patch::ProgramPatchTable,
        installation: Option<&lhr_assets::Installation>,
    ) -> Result<(), String> {
        self.available()?;
        let result = self.actors.load_collection_with_car_resources(
            root,
            arena,
            map,
            self.mission_path.as_deref(),
            patches.replacements(),
            &mut self.memory,
            installation,
        );
        self.cursor = self.actors.cursor;
        if let Err(error) = result {
            self.stopped = true;
            return Err(error.detail);
        }
        Ok(())
    }
    fn available(&self) -> Result<(), String> {
        if self.stopped || self.terminal_entered {
            Err("mission content loading is unavailable".into())
        } else {
            Ok(())
        }
    }
    pub fn load_programs(
        &mut self,
        root: Chunk<'_>,
        arena: &ModelArena,
        patches: &crate::program_patch::ProgramPatchTable,
    ) -> Result<(), String> {
        self.available()?;
        let result = self.load_programs_inner(root, arena, patches);
        if result.is_err() {
            self.stopped = true;
        }
        result
    }
    fn load_programs_inner(
        &mut self,
        root: Chunk<'_>,
        arena: &ModelArena,
        patches: &crate::program_patch::ProgramPatchTable,
    ) -> Result<(), String> {
        self.cursor = root.offset + 6;
        if root.kind != 0xae50 {
            return Err("expected script collection ae50".into());
        }
        for record in root.children() {
            let record = record.map_err(|error| error.to_string())?;
            self.cursor = record.offset + 6;
            if record.kind == 0xae51 {
                // Admission precedes construction so push cannot lose a loaded owner.
                if self.programs.len() >= crate::script_lookup::MAX_ACTOR_SOURCES {
                    return Err("host program source limit".into());
                }
                self.programs
                    .try_reserve(1)
                    .map_err(|_| "host program collection allocation")?;
                self.pending_program = Some(CProgram::construct(program_seed()));
                let mut reader = ProgramSliceReader::new(record.payload);
                let frames = ModelFrameLookup::borrow(arena, true);
                let mut context = ActorProgramContext {
                    world: &self.actors.world,
                    frames: &frames,
                    mission_path: self.mission_path.as_deref(),
                };
                let result = self.pending_program.as_mut().unwrap().load_source_code(
                    &mut reader,
                    patches.replacements(),
                    &mut context,
                    &mut self.memory,
                );
                self.cursor = record.offset + 6 + reader.position();
                result.map_err(|error| format!("{error:?}"))?;
                // Native push follows LoadSourceCode; an interrupted source
                // remains pending, never enters the mission program collection.
                self.programs.push(self.pending_program.take().unwrap());
            }
            self.cursor = record.offset + record.raw.len();
        }
        self.cursor = root.offset + root.raw.len();
        Ok(())
    }
    /// One terminal host disposal attempt, before the borrowed scene dies.
    /// Failures retain the reached owner/prefix and cannot replay destructors.
    pub fn discard_terminal(&mut self, arena: &mut ModelArena) -> Result<(), String> {
        if self.terminal_complete {
            return Ok(());
        }
        if self.terminal_entered {
            return Err("mission content disposal already entered".into());
        }
        if !self.diff_programs.is_empty() {
            return Err("ClearDiffData must retire the game's programs first".into());
        }
        // Source destruction cannot dispose a retained executable runtime. This
        // host preflight leaves terminal entry available after explicit discard;
        // it neither calls original Done nor replays uncertain runtime effects.
        if self.has_retained_program_runtime() {
            return Err(
                "explicit program runtime host discard/reattachment required before source disposal"
                    .into(),
            );
        }
        self.terminal_entered = true;
        if let Some(program) = self.pending_program.as_mut() {
            program
                .destruct(&mut self.memory)
                .map_err(|error| format!("pending program disposal: {error:?}"))?;
        }
        for program in self.programs.iter_mut().rev() {
            program
                .destruct(&mut self.memory)
                .map_err(|error| format!("program disposal: {error:?}"))?;
        }
        // Identity worklist only. Each destructor rereads its live actor and
        // frame state; no decoded world or frame state is copied here.
        let actors: Vec<_> = self.actors.world.owned_actor_references().collect();
        for actor in actors.into_iter().rev() {
            let world = &mut self.actors.world;
            let vtable = world.state(actor).map_err(|e| format!("{e:?}"))?.vtable;
            let mut frames = ModelActorFrames::borrow(arena, true);
            match vtable {
                ActorVtable::Detector => {
                    world.delete_detector(actor, 1, &mut frames, &mut self.memory)
                }
                ActorVtable::Railway => {
                    world.delete_railway(actor, 1, &mut frames, &mut self.memory)
                }
                ActorVtable::Bridge => world.delete_bridge(actor, 1, &mut frames, &mut self.memory),
                ActorVtable::Door => world.delete_door(actor, 1, &mut frames, &mut self.memory),
                ActorVtable::TrafficCar => {
                    world.delete_traffic_car(actor, 1, &mut frames, &mut self.memory)
                }
                ActorVtable::Pumper => world.delete_pumper(actor, 1, &mut frames, &mut self.memory),
                ActorVtable::BoxNew => {
                    world.delete_box_new(actor, 1, &mut frames, &mut self.memory)
                }
                ActorVtable::PublicPhysics | ActorVtable::DropInWeapon => {
                    world.delete_public_physics(actor, &mut frames, &mut self.memory)
                }
                ActorVtable::TrafficGenerator => {
                    if world.phase(actor).map_err(|e| format!("{e:?}"))? == ActorPhase::Ready {
                        world.delete_traffic_generator(actor, 1, &mut frames, &mut self.memory)
                    } else {
                        world.discard_traffic_generator_host(actor, &mut frames, &mut self.memory)
                    }
                }
                ActorVtable::Car => world.delete_car(actor, 1, &mut frames, &mut self.memory),
                ActorVtable::CarEx => {
                    // The car_ex tail carries no native free; the shared car
                    // deleting wrapper retires both owners.
                    world.delete_car(actor, 1, &mut frames, &mut self.memory)
                }
                ActorVtable::Clock => world.delete_clock(actor, 1, &mut frames, &mut self.memory),
                ActorVtable::ActorShot => {
                    world.delete_actor_shot(actor, 1, &mut frames, &mut self.memory)
                }
                ActorVtable::RailGenerator => {
                    world.delete_rail_generator(actor, 1, &mut frames, &mut self.memory)
                }
                ActorVtable::Racecam => {
                    world.delete_racecam(actor, 1, &mut frames, &mut self.memory)
                }
                ActorVtable::DynObject => {
                    world.delete_dyn_object(actor, 1, &mut frames, &mut self.memory)
                }
                ActorVtable::Bottle => world.delete_bottle(actor, 1, &mut frames, &mut self.memory),
                ActorVtable::Dog => world.delete_dog(actor, 1, &mut frames, &mut self.memory),
                ActorVtable::Airplane => {
                    world.delete_airplane(actor, 1, &mut frames, &mut self.memory)
                }
                ActorVtable::Seagull => {
                    world.delete_seagull(actor, 1, &mut frames, &mut self.memory)
                }
                ActorVtable::Turnout => {
                    world.delete_turnout(actor, 1, &mut frames, &mut self.memory)
                }
                ActorVtable::Scatter => {
                    world.delete_scatter(actor, 1, &mut frames, &mut self.memory)
                }
                ActorVtable::Wagon => world.delete_wagon(actor, 1, &mut frames, &mut self.memory),
                ActorVtable::Irenka => world.delete_irenka(actor, 1, &mut frames, &mut self.memory),
                ActorVtable::Human => world.delete_human(actor, 1, &mut frames, &mut self.memory),
                ActorVtable::Player => world.delete_player(actor, 1, &mut frames, &mut self.memory),
                ActorVtable::Entity => world.delete_entity(actor, 1, &mut frames, &mut self.memory),
                // Host cleanup, like the shadow models': natively only
                // `C_game::Done` releases the game's `C_don_ocas` (mafia-re
                // c894500 game/mission/game.cpp:1279-1283), and `Done` returns
                // at once while `initialized` is false (:1102-1103), which
                // only the end of `Init` sets (:988). After an interrupted
                // `Init`, natively nothing releases it; terminal disposal
                // deletes it here. Its destructor is empty (GAME 0x44c680), so
                // the base destructor and the scalar free follow.
                ActorVtable::DonOcas | ActorVtable::Base => world.delete_base(
                    actor,
                    1,
                    &mut ContentFrames {
                        frames,
                        memory: &mut self.memory,
                    },
                ),
                ActorVtable::Opaque(_) => return Err("unavailable derived actor disposal".into()),
            }
            .map_err(|error| format!("actor disposal: {error:?}"))?;
        }
        self.actors
            .world
            .discard_empty_source_backings(&mut self.memory)
            .map_err(|e| format!("{e:?}"))?;
        // Host divergence: the original closes the vehicle particle emitters
        // only at process exit (CloseSystem) or in the next LoadParticles;
        // this session's Scene and arena end here, so close them first.
        self.actors
            .world
            .close_car_particles_host(arena)
            .map_err(|e| format!("car particle host close: {e}"))?;
        self.actors
            .world
            .discard_car_services_host()
            .map_err(|e| format!("car service host disposal: {e:?}"))?;
        if self.live_allocation_count() != 0 {
            return Err("mission content backing remains owned".into());
        }
        self.terminal_complete = true;
        Ok(())
    }
}
fn program_seed() -> ProgramSeed {
    ProgramSeed {
        address_high_byte: 0,
        padding_0d: [0; 3],
        words_1c_2c: [0; 5],
        padding_31: [0; 3],
        word_40: 0,
        bytes_64: [0; 4],
    }
}
fn human_seed() -> HumanSeed {
    // Explicit host seed policy, not an assertion about original allocator
    // bytes. Constructor-unwritten current properties stay separate from the
    // constructor/loaded maxima; no GameInit copy or animation request occurs.
    HumanSeed {
        allocator_tag: 0,
        animation_machine: HumanAnimationMachineSeed { untouched_word: 0 },
        previous_animation_code: 0,
        requested_animation_code: 0,
        human_type_mask: 0,
        current_properties: HumanProperties::from_record([0; 64]),
        target_e: None,
        target_n: None,
        base_frame: None,
        auxiliary: std::array::from_fn(|_| HumanAuxiliarySeed {
            untouched_word: 0,
            padding: [0; 3],
            untouched_tail: [0; 16],
        }),
    }
}
fn base_seed() -> BaseActorSeed {
    BaseActorSeed {
        word_0e: 0,
        actor_id: 0,
        state_1c: 0,
        bytes_21_5f: [0; 63],
        bytes_64_65: [0; 2],
        byte_67: 0,
        release_frame: 0,
        bytes_6d_6f: [0; 3],
    }
}
/// Real CPU backing tracked independently from the logical typed owners.
#[derive(Default)]
struct ActorStorageLease {
    _native_extent: u32,
}
#[derive(Default)]
pub(crate) struct ContentMemory {
    next: u32,
    actors: BTreeMap<u32, ActorStorageLease>,
    collections: BTreeMap<u32, (ActorSource, Vec<u8>)>,
    programs: BTreeMap<u64, (ProgramBuffer, Vec<u8>)>,
    traffic_heap: TrafficHeap,
}
impl ContentMemory {
    /// Script allocation uses the same identity stream and storage leases as
    /// scene loading. No extra primary mission actor is added by this command.
    pub(crate) fn new_temporary_box(
        &mut self,
        world: &mut ActorWorld,
        kind: TemporaryBoxKind,
    ) -> Result<ActorReferenceId, String> {
        // mafia-re 2a0d9f5 game/actors/C_drop_in_weapon.h:7-12, game/actors/C_human.cpp:6232.
        // The PC allocation size was checked at GAME 0x57faa0 (REA ev_2fba687cad88).
        let id = match kind {
            TemporaryBoxKind::Public => self.actor(0x38c, 0x38c)?,
            TemporaryBoxKind::DroppedWeapon => self.actor(0x3d4, 0x3d4)?,
        };
        world
            .construct_temporary_box(id, base_seed(), kind, self)
            .map_err(|error| {
                if error.actor.is_none() {
                    self.actors.remove(&id);
                }
                format!("new temporary physics actor: {error:?}")
            })
    }

    fn allocation(&mut self, bytes: u32) -> Result<(u32, Vec<u8>), String> {
        let next = self
            .next
            .checked_add(1)
            .ok_or("mission allocation identity exhausted")?;
        let mut backing = Vec::new();
        backing
            .try_reserve_exact(bytes as usize)
            .map_err(|_| "mission host allocation")?;
        backing.resize(bytes as usize, 0);
        self.next = next;
        Ok((next, backing))
    }
    fn actor(&mut self, bytes: u32, expected: u32) -> Result<u32, String> {
        if bytes != expected {
            return Err("invalid actor allocation size".into());
        }
        // The actual ordinary object lives in ActorWorld's typed owner. This
        // heap-boundary lease records the requested native extent; no byte
        // array shadows a Human/Player/Entity or any other actor.
        let identity = self
            .next
            .checked_add(1)
            .ok_or("mission allocation identity exhausted")?;
        self.next = identity;
        self.actors.insert(
            identity,
            ActorStorageLease {
                _native_extent: bytes,
            },
        );
        Ok(identity)
    }
}
impl ActorAllocationBackend for ContentMemory {
    fn allocate_traffic_generator(
        &mut self,
        bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, TrafficGeneratorSeed)>, String> {
        Ok(Some((
            self.actor(bytes, 0xb8)?,
            base_seed(),
            TrafficGeneratorSeed {
                // Explicit existing source-host zero seed policy; not original heap
                // values. Source-unwritten record/weight allocations stay unknown.
                bytes_71_73: [0; 3],
                word_78: 0,
                words_80_84: [0; 2],
                word_a4: 0,
                words_ac_b4: [0; 3],
            },
        )))
    }
    fn allocate_traffic_backing(
        &mut self,
        _: &ActorWorld,
        actor: ActorReferenceId,
        kind: TrafficBackingKind,
        bytes: u32,
    ) -> Result<Option<TrafficAllocationId>, String> {
        self.traffic_heap.allocate(actor, kind, bytes).map(Some)
    }
    fn allocate_car(
        &mut self,
        bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, crate::car_actor::CarSeed)>, String> {
        Ok(Some((
            self.actor(bytes, 0x221c)?,
            base_seed(),
            crate::car_actor::CarSeed {
                allocator_fill: 0,
                constructor_allocator_tag: 0,
                vehicle_allocator_tag: 0,
            },
        )))
    }
    fn allocate_player(
        &mut self,
        bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, PlayerSeed)>, String> {
        Ok(Some((
            self.actor(bytes, 0xb00)?,
            base_seed(),
            PlayerSeed {
                human: human_seed(),
                allocator_tag: 0,
            },
        )))
    }
    fn allocate_entity(
        &mut self,
        bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, EntitySeed)>, String> {
        Ok(Some((
            self.actor(bytes, 0x128c)?,
            base_seed(),
            EntitySeed {
                human: human_seed(),
                program: program_seed(),
                allocator_tag_a: 0,
                allocator_tag_b: 0,
                untouched_word: 0,
                untouched_padding: [0; 3],
            },
        )))
    }
    fn allocate_actor(&mut self, bytes: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
        Ok(Some((self.actor(bytes, 0x70)?, base_seed())))
    }
    fn allocate_detector(
        &mut self,
        bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, DetectorSeed)>, String> {
        Ok(Some((
            self.actor(bytes, 0x128)?,
            base_seed(),
            DetectorSeed {
                program: program_seed(),
                bytes_d8_ef: [0; 24],
                word_f4: 0,
                bytes_105_107: [0; 3],
                bytes_118_127: [0; 16],
            },
        )))
    }
    fn allocate_railway(
        &mut self,
        bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, RailwaySeed)>, String> {
        Ok(Some((
            self.actor(bytes, 0x370)?,
            base_seed(),
            RailwaySeed {
                bytes_70_36f: [0; 0x300],
            },
        )))
    }
    fn allocate_bridge(
        &mut self,
        bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, crate::bridge_actor::BridgeSeed)>, String> {
        Ok(Some((
            self.actor(bytes, 0x194)?,
            base_seed(),
            crate::bridge_actor::BridgeSeed {
                bytes_00_193: [0; 0x194],
            },
        )))
    }
    fn allocate_door(
        &mut self,
        bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, crate::door_actor::DoorSeed)>, String> {
        Ok(Some((
            self.actor(bytes, 0x1b8)?,
            base_seed(),
            crate::door_actor::DoorSeed {
                bytes_00_1b7: [0; 0x1b8],
            },
        )))
    }
    fn allocate_traffic_car(
        &mut self,
        bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, crate::traffic_car_actor::TrafficCarSeed)>, String>
    {
        Ok(Some((
            self.actor(bytes, 0x26c)?,
            base_seed(),
            crate::traffic_car_actor::TrafficCarSeed {
                bytes_00_26b: [0; 0x26c],
            },
        )))
    }
    fn allocate_pumper(
        &mut self,
        bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, crate::pumper_actor::PumperSeed)>, String> {
        Ok(Some((
            self.actor(bytes, 0x2ac)?,
            base_seed(),
            crate::pumper_actor::PumperSeed {
                bytes_00_2ab: [0; 0x2ac],
            },
        )))
    }
    fn allocate_box_new(
        &mut self,
        bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, crate::box_new_actor::BoxNewSeed)>, String> {
        Ok(Some((
            self.actor(bytes, 0x3a8)?,
            base_seed(),
            crate::box_new_actor::BoxNewSeed {
                bytes_00_3a7: [0; 0x3a8],
            },
        )))
    }
    fn allocate_clock(
        &mut self,
        bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, crate::clock_actor::ClockSeed)>, String> {
        Ok(Some((
            self.actor(bytes, 0x88)?,
            base_seed(),
            crate::clock_actor::ClockSeed {
                bytes_00_87: [0; 0x88],
            },
        )))
    }
    fn allocate_actor_shot(
        &mut self,
        bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, crate::actor_shot::ActorShotSeed)>, String> {
        Ok(Some((
            self.actor(bytes, 0x8c)?,
            base_seed(),
            crate::actor_shot::ActorShotSeed {
                bytes_00_8b: [0; 0x8c],
            },
        )))
    }
    fn allocate_rail_generator(
        &mut self,
        bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, crate::rail_generator::RailGeneratorSeed)>, String>
    {
        Ok(Some((
            self.actor(bytes, 0x84)?,
            base_seed(),
            crate::rail_generator::RailGeneratorSeed {
                bytes_00_83: [0; 0x84],
            },
        )))
    }
    fn allocate_car_ex(
        &mut self,
        bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, crate::car_ex_actor::CarExSeed)>, String> {
        Ok(Some((
            self.actor(bytes, 0x227c)?,
            base_seed(),
            crate::car_ex_actor::CarExSeed {
                car: crate::car_actor::CarSeed {
                    allocator_fill: 0,
                    constructor_allocator_tag: 0,
                    vehicle_allocator_tag: 0,
                },
                bytes_221c_227b: [0; 0x60],
            },
        )))
    }
    fn allocate_racecam(
        &mut self,
        bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, crate::racecam::RacecamSeed)>, String> {
        Ok(Some((
            self.actor(bytes, 0x88)?,
            base_seed(),
            crate::racecam::RacecamSeed {
                bytes_00_87: [0; 0x88],
            },
        )))
    }
    fn allocate_dyn_object(&mut self, bytes: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
        Ok(Some((
            self.actor(bytes, crate::derived_scene_actors::DYN_OBJECT_NATIVE_SIZE)?,
            base_seed(),
        )))
    }
    fn allocate_bottle(&mut self, bytes: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
        Ok(Some((
            self.actor(bytes, crate::derived_scene_actors::BOTTLE_NATIVE_SIZE)?,
            base_seed(),
        )))
    }
    fn allocate_dog(&mut self, bytes: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
        Ok(Some((
            self.actor(bytes, crate::derived_scene_actors::DOG_NATIVE_SIZE)?,
            base_seed(),
        )))
    }
    fn allocate_airplane(&mut self, bytes: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
        Ok(Some((
            self.actor(bytes, crate::derived_scene_actors::AIRPLANE_NATIVE_SIZE)?,
            base_seed(),
        )))
    }
    fn allocate_seagull(&mut self, bytes: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
        Ok(Some((
            self.actor(bytes, crate::derived_scene_actors::SEAGULL_NATIVE_SIZE)?,
            base_seed(),
        )))
    }
    fn allocate_turnout(&mut self, bytes: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
        Ok(Some((
            self.actor(bytes, crate::derived_scene_actors::TURNOUT_NATIVE_SIZE)?,
            base_seed(),
        )))
    }
    fn allocate_scatter(&mut self, bytes: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
        Ok(Some((
            self.actor(bytes, crate::derived_scene_actors::SCATTER_NATIVE_SIZE)?,
            base_seed(),
        )))
    }
    fn allocate_wagon(&mut self, bytes: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
        Ok(Some((
            self.actor(bytes, crate::derived_scene_actors::WAGON_NATIVE_SIZE)?,
            base_seed(),
        )))
    }
    fn allocate_irenka(&mut self, bytes: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
        Ok(Some((
            self.actor(bytes, crate::derived_scene_actors::IRENKA_NATIVE_SIZE)?,
            base_seed(),
        )))
    }
    fn allocate_public_physics(
        &mut self,
        bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed)>, String> {
        Ok(Some((
            self.actor(
                bytes,
                crate::derived_scene_actors::PUBLIC_PHYSICS_NATIVE_SIZE,
            )?,
            base_seed(),
        )))
    }
}
impl ActorCollectionBackend for ContentMemory {
    fn allocate_collection(
        &mut self,
        _: &ActorWorld,
        source: ActorSource,
        bytes: u32,
    ) -> Result<ActorStorageId, String> {
        let (identity, backing) = self.allocation(bytes)?;
        self.collections.insert(identity, (source, backing));
        Ok(ActorStorageId(identity))
    }
    fn free_collection(
        &mut self,
        _: &ActorWorld,
        source: ActorSource,
        old: Option<ActorStorageId>,
    ) -> Result<(), String> {
        if let Some(old) = old {
            if !self
                .collections
                .get(&old.0)
                .is_some_and(|(owner, _)| *owner == source)
            {
                return Err("foreign mission actor collection allocation".into());
            }
            self.collections.remove(&old.0);
        }
        Ok(())
    }
}
impl ActorDeallocationBackend for ContentMemory {
    fn free_traffic_backing(
        &mut self,
        _: &ActorWorld,
        actor: ActorReferenceId,
        kind: TrafficBackingKind,
        allocation: Option<TrafficAllocationId>,
    ) -> Result<(), String> {
        self.traffic_heap.free(actor, kind, allocation)
    }
    fn discard_traffic_backings_host(
        &mut self,
        _: &ActorWorld,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        self.traffic_heap.discard_actor_host(actor);
        Ok(())
    }
    fn free_human_collection(
        &mut self,
        world: &ActorWorld,
        actor: ActorReferenceId,
        slot: HumanResourceSlot,
    ) -> Result<(), String> {
        // Validate the live owner first so stale/foreign actors still fail
        // loudly; the branch only selects which typed collection the
        // immediately-following world.clear_resource drains.
        if slot == HumanResourceSlot::Player {
            world.player(actor).map_err(|e| format!("{e:?}"))?;
        } else {
            world.human(actor).map_err(|e| format!("{e:?}"))?;
        }
        // Populated inventories drain via the world.clear_resource step that
        // runs right after this gate in destroy_human_inner/destroy_player
        // (the Rust Vec drop mirrors the native member-destructor frees; the
        // C_human dtor itself only stops animation, GAME 0x56f210, and the
        // members do the rest). This backend retains no per-slot allocation,
        // so approval here claims no original function and invents no bytes.
        Ok(())
    }
    fn free_entity_collection(
        &mut self,
        world: &ActorWorld,
        actor: ActorReferenceId,
        slot: EntityResourceSlot,
    ) -> Result<(), String> {
        // Validate the live owner first so stale/foreign actors still fail
        // loudly; the slot only selects which typed collection the
        // immediately-following world.clear_resource drains. Symmetric with
        // free_human_collection: populated stores drain via that world step
        // (the Rust drops mirror the native member-destructor frees; entity
        // slots are EmptyHumanCollection/Vec<Infallible> today, so the
        // populated arm is currently unreachable, but the backend must not
        // become a trap if a populate API ever lands). This backend retains
        // no per-slot allocation, so approval here claims no original
        // function and invents no bytes.
        world.entity(actor).map_err(|e| format!("{e:?}"))?;
        let _ = slot;
        Ok(())
    }
    fn free_actor(&mut self, _: &ActorWorld, identity: u32) -> Result<(), String> {
        self.actors
            .remove(&identity)
            .map(|_| ())
            .ok_or_else(|| "foreign mission actor allocation".into())
    }
    fn free_railway_allocation(
        &mut self,
        _: &ActorWorld,
        _: ActorReferenceId,
        _: RailwayVectorSlot,
        allocation: Option<RailwayAllocation>,
    ) -> Result<(), String> {
        if allocation.is_some() {
            Err("unavailable railway vector backing owner".into())
        } else {
            Ok(())
        }
    }
}
impl ProgramBackend for ContentMemory {
    fn allocate(
        &mut self,
        _: &CProgram,
        buffer: ProgramBuffer,
        bytes: u32,
    ) -> Result<ProgramAllocation, String> {
        let (identity, backing) = self.allocation(bytes)?;
        self.programs.insert(identity as u64, (buffer, backing));
        Ok(ProgramAllocation(identity as u64))
    }
    fn free(
        &mut self,
        _: &CProgram,
        buffer: ProgramBuffer,
        allocation: Option<ProgramAllocation>,
    ) -> Result<(), String> {
        if let Some(allocation) = allocation {
            if !self
                .programs
                .get(&allocation.0)
                .is_some_and(|(owner, _)| *owner == buffer)
            {
                return Err("foreign mission program allocation".into());
            }
            self.programs.remove(&allocation.0);
        }
        Ok(())
    }
}
// Join actual frame effects with scalar free for the inherited deleting wrapper.
struct ContentFrames<'a, 'b> {
    frames: ModelActorFrames<'a>,
    memory: &'b mut ContentMemory,
}
impl ActorDeallocationBackend for ContentFrames<'_, '_> {
    fn free_actor(&mut self, world: &ActorWorld, identity: u32) -> Result<(), String> {
        self.memory.free_actor(world, identity)
    }
}
impl ActorFrameBackend for ContentFrames<'_, '_> {
    fn actor_data(
        &mut self,
        w: &mut ActorWorld,
        f: crate::script_scheduler::FrameReferenceId,
    ) -> Result<FrameActorData, String> {
        ActorFrameBackend::actor_data(&mut self.frames, w, f)
    }
    fn clear_actor_data(
        &mut self,
        w: &mut ActorWorld,
        f: crate::script_scheduler::FrameReferenceId,
    ) -> Result<(), String> {
        ActorFrameBackend::clear_actor_data(&mut self.frames, w, f)
    }
    fn find_child(
        &mut self,
        w: &mut ActorWorld,
        f: crate::script_scheduler::FrameReferenceId,
        n: &[u8],
        flags: u32,
    ) -> Result<Option<crate::script_scheduler::FrameReferenceId>, String> {
        ActorFrameBackend::find_child(&mut self.frames, w, f, n, flags)
    }
    fn set_child_enabled(
        &mut self,
        w: &mut ActorWorld,
        f: crate::script_scheduler::FrameReferenceId,
        e: u32,
    ) -> Result<(), String> {
        ActorFrameBackend::set_child_enabled(&mut self.frames, w, f, e)
    }
    fn release_frame(
        &mut self,
        w: &mut ActorWorld,
        f: crate::script_scheduler::FrameReferenceId,
    ) -> Result<(), String> {
        ActorFrameBackend::release_frame(&mut self.frames, w, f)
    }
}

#[cfg(test)]
mod human_source_tests {
    use super::*;
    use crate::actor_frames::FrameUserData;
    use crate::actor_world::{ActorPhase, ActorSource, ActorVtable};
    use crate::model_loading::tests::frame;
    use lhr_assets::scene_actor_stream::scene2_root;
    use std::sync::Arc;
    #[test]
    fn traffic_scene_actor_record_uses_real_factory_attachment_payload_and_terminal_heap() {
        for version in [0u32, 1] {
            let (mut arena, model, mut map, _) = setup(true);
            let mut owner = MissionContentOwner::default();
            let mut payload = version.to_le_bytes().to_vec();
            payload.push(0x7e);
            for word in [1u32, 2, 3, 4, 5] {
                payload.extend(word.to_le_bytes());
            }
            if version == 1 {
                payload.extend(77u32.to_le_bytes());
            }
            payload.extend(1u32.to_le_bytes());
            payload.extend(0u8..17);
            payload.extend(0xfffffff0u32.to_le_bytes());
            let bytes = input(18, &payload);
            owner
                .load_actors(
                    collection(&bytes),
                    &mut arena,
                    &mut map,
                    &crate::program_patch::ProgramPatchTable::default(),
                )
                .unwrap();
            let actor = owner.actors.current_actor.unwrap();
            let world = &owner.actors.world;
            assert_eq!(
                world.state(actor).unwrap().vtable,
                ActorVtable::TrafficGenerator
            );
            assert_eq!(
                world.state(actor).unwrap().frame,
                Some(arena.lookup_reference(model.root()))
            );
            assert_eq!(world.state(actor).unwrap().byte_66, 1);
            assert_eq!(world.source(ActorSource::Primary), &[Some(actor)]);
            assert!(world.source(ActorSource::Active).is_empty());
            assert_eq!(
                world.traffic_generator(actor).unwrap().total_bits(),
                Some(if version == 0 { 0xfffffff0 } else { 77 })
            );
            let FrameUserData::ActorRecord(record) = arena.user_data(model.root()).unwrap() else {
                panic!("published actual actor record")
            };
            assert_eq!(arena.actor_data_record(record).unwrap(), Some(actor));
            assert_eq!(owner.memory.traffic_heap.live_allocations(), 3);
            assert!(owner.actors.pending_load_data.is_none());
            owner.discard_terminal(&mut arena).unwrap();
            assert_eq!(owner.live_allocation_count(), 0);
            assert!(owner.terminal_complete());
            assert_eq!(
                owner.actors.world.inspect(actor).unwrap().0,
                ActorPhase::Dead
            );
            arena.close(model).unwrap();
            arena.release(model.root()).unwrap();
            assert_eq!(arena.live_frame_count(), 0);
        }
    }
    #[test]
    fn traffic_empty_or_short_version_keeps_published_source_and_requires_explicit_host_terminal_disposal(
    ) {
        for payload in [&[][..], &[1, 0][..]] {
            let (mut arena, model, mut map, _) = setup(true);
            let mut owner = MissionContentOwner::default();
            let bytes = input(18, payload);
            let collection = collection(&bytes);
            let field = collection
                .children()
                .next()
                .unwrap()
                .unwrap()
                .children()
                .nth(2)
                .unwrap()
                .unwrap();
            assert!(owner
                .load_actors(
                    collection,
                    &mut arena,
                    &mut map,
                    &crate::program_patch::ProgramPatchTable::default()
                )
                .is_err());
            let actor = owner.actors.current_actor.unwrap();
            assert_eq!(
                owner.actors.world.phase(actor),
                Ok(ActorPhase::LoadingInterrupted)
            );
            assert_eq!(owner.cursor, field.offset + 6);
            assert_eq!(owner.actors.pending_load_data.as_deref(), Some(payload));
            assert_eq!(
                owner.actors.world.source(ActorSource::Primary),
                &[Some(actor)]
            );
            owner.discard_terminal(&mut arena).unwrap();
            assert_eq!(owner.live_allocation_count(), 0);
            assert!(owner.terminal_complete());
            arena.close(model).unwrap();
            arena.release(model.root()).unwrap();
            assert_eq!(arena.live_frame_count(), 0);
        }
    }
    fn bind_actual_two_slot_model_controller(
        arena: &mut ModelArena,
        model: crate::model_loading::ModelKey,
    ) {
        use crate::model_animation_runtime::{
            ModelAnimationDestination, ModelControllerAllocation, ModelControllerAllocationFailure,
            ModelControllerFactory,
        };
        struct Factory;
        impl ModelControllerFactory for Factory {
            type Error = std::convert::Infallible;
            fn allocate(
                &mut self,
                owner: ModelAnimationDestination,
            ) -> Result<Option<ModelControllerAllocation>, Self::Error> {
                Ok(Some(ModelControllerAllocation::new(owner, false)))
            }
            fn allocation_failed(
                &mut self,
                _: ModelControllerAllocationFailure,
            ) -> Result<(), Self::Error> {
                unreachable!("fixture allocation")
            }
        }
        let mut payload = vec![1, 0, 10, 0];
        payload.extend(12u32.to_le_bytes());
        payload.extend(17u32.to_le_bytes());
        payload.extend(b"base\0");
        payload.extend(2u16.to_le_bytes());
        payload.extend(0u16.to_le_bytes());
        payload.extend(1u16.to_le_bytes());
        payload.extend(0u16.to_le_bytes());
        payload.extend([0; 12]);
        let mut bytes = b"5DS\0".to_vec();
        bytes.extend(20u16.to_le_bytes());
        bytes.extend([0; 8]);
        bytes.extend((payload.len() as u32).to_le_bytes());
        bytes.extend(payload);
        let parsed = Arc::new(lhr_assets::animation::parse_5ds(&bytes).unwrap());
        let resource = crate::animation_controller::LiveAnimationResource::new(parsed, 2).unwrap();
        for slot in [0, 1] {
            assert_eq!(
                arena
                    .set_original_model_animation(model, Some(&resource), slot, 1., 0, &mut Factory)
                    .unwrap(),
                0
            );
        }
    }
    fn chunk(kind: u16, payload: &[u8]) -> Vec<u8> {
        [
            kind.to_le_bytes().as_slice(),
            &((payload.len() + 6) as u32).to_le_bytes(),
            payload,
        ]
        .concat()
    }
    fn input(kind: u32, payload: &[u8]) -> Vec<u8> {
        chunk(
            0x4c53,
            &chunk(
                0xae20,
                &chunk(
                    0xae21,
                    &[
                        chunk(0xae23, b"human-root\0"),
                        chunk(0xae22, &kind.to_le_bytes()),
                        chunk(0xae24, payload),
                    ]
                    .concat(),
                ),
            ),
        )
    }
    fn collection(bytes: &[u8]) -> Chunk<'_> {
        scene2_root(bytes)
            .unwrap()
            .children()
            .next()
            .unwrap()
            .unwrap()
    }
    fn actor_data(entity: bool) -> Vec<u8> {
        let mut bytes = vec![6];
        bytes.extend(0x12000001u32.to_le_bytes());
        bytes.extend(17u32.to_le_bytes());
        bytes.extend([0xff; 64]);
        if entity {
            bytes.extend([0xfe, 1]);
            bytes.extend(0u32.to_le_bytes());
            bytes.extend(4u32.to_le_bytes());
            bytes.extend(b"End;");
        }
        bytes
    }
    fn setup(
        root: bool,
    ) -> (
        ModelArena,
        crate::model_loading::ModelKey,
        OriginalLoadMap,
        Vec<crate::frame_transform::FrameKey>,
    ) {
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        let mut frames = Vec::new();
        for (kind, name) in [
            (7, b"targetE".as_slice()),
            (7, b"targetN".as_slice()),
            (6, b"base".as_slice()),
        ] {
            let mut f = frame(kind, None, [0.; 3]);
            f.name_bytes = name.to_vec();
            if kind == 7 {
                f.target = Some(lhr_assets::TargetRecord {
                    flags: 0,
                    frame_indices: vec![],
                });
            }
            frames.push(f);
        }
        let content = arena
            .load_parsed_into_model(
                model,
                Arc::new(lhr_assets::Model {
                    materials: vec![],
                    frames,
                }),
            )
            .unwrap();
        let keys = content.frames().to_vec();
        let key = if root { model.root() } else { keys[2] };
        let reference = arena.lookup_reference(key);
        let mut map = OriginalLoadMap::for_preceding_loader();
        map.publish_loaded_frame(&arena, b"human-root", reference)
            .unwrap();
        (arena, model, map, keys)
    }
    #[test]
    fn actual_model_player_and_entity_admission_publishes_userdata_after_real_init_and_owns_source()
    {
        for kind in [2, 27] {
            let (mut arena, model, mut map, keys) = setup(true);
            bind_actual_two_slot_model_controller(&mut arena, model);
            let mut owner = MissionContentOwner::default();
            let bytes = input(kind, &actor_data(kind == 27));
            owner
                .load_actors(
                    collection(&bytes),
                    &mut arena,
                    &mut map,
                    &crate::program_patch::ProgramPatchTable::default(),
                )
                .unwrap();
            let a = owner.actors.current_actor.unwrap();
            let world = &owner.actors.world;
            assert_eq!(
                world.state(a).unwrap().vtable,
                if kind == 2 {
                    ActorVtable::Player
                } else {
                    ActorVtable::Entity
                }
            );
            assert_eq!(
                world.state(a).unwrap().frame,
                Some(arena.lookup_reference(model.root()))
            );
            assert_eq!(world.state(a).unwrap().byte_66, 1);
            assert_eq!(world.source(ActorSource::Primary), &[Some(a)]);
            assert!(world.source(ActorSource::Active).is_empty());
            assert_eq!(world.human(a).unwrap().human_type_mask(), 0x12000001);
            assert_eq!(world.human(a).unwrap().voice_index(), 17);
            assert_eq!(world.human(a).unwrap().properties().record(), &[0xff; 64]);
            assert_eq!(
                world.human(a).unwrap().current_properties().record(),
                &[0; 64]
            );
            assert_eq!(world.human(a).unwrap().animation_machine().model(), None);
            assert_eq!(
                world.human(a).unwrap().base_frame(),
                Some(arena.lookup_reference(keys[2]))
            );
            for key in &keys[..2] {
                assert_eq!(arena.state(*key).unwrap().flags & 1, 0);
            }
            let FrameUserData::ActorRecord(record) = arena.user_data(model.root()).unwrap() else {
                panic!("actual record required")
            };
            assert_eq!(arena.actor_data_record(record).unwrap(), Some(a));
            if kind == 27 {
                let p = world.entity(a).unwrap().program().unwrap();
                assert_eq!(p.owner(), Some(a));
                assert_eq!(p.source().unwrap().c_bytes(), Some(b"End;".as_slice()));
                assert_eq!(owner.memory.programs.len(), 1);
            }
            assert_eq!(owner.memory.actors.len(), 1);
            owner.discard_terminal(&mut arena).unwrap();
            assert!(owner.terminal_complete());
            assert_eq!(owner.live_allocation_count(), 0);
            assert_eq!(owner.actors.world.inspect(a).unwrap().0, ActorPhase::Dead);
            let controller = arena.original_model_controller(model).unwrap().unwrap();
            assert!(!controller.state().slots[0].enabled);
            assert!(controller.state().slots[1].enabled);
            arena.close(model).unwrap();
        }
    }
    #[test]
    fn populated_human_inventory_disposes_for_terminal_cleanup() {
        use crate::actor_world::ActorDeallocationBackend;
        use crate::entity_actor::EntityResourceSlot;
        use crate::human_actor::HumanResourceSlot;
        // Ticking scripts attach weapons to the human inventory. Terminal
        // cleanup must drain them like the native member destructors do
        // instead of stopping at the populated gate. Entity slots are
        // EmptyHumanCollection/Vec<Infallible> today (unpopulatable), so the
        // symmetric approval is pinned as an invariant for every slot.
        for kind in [2, 27] {
            let (mut arena, model, mut map, _) = setup(true);
            bind_actual_two_slot_model_controller(&mut arena, model);
            let mut owner = MissionContentOwner::default();
            let bytes = input(kind, &actor_data(kind == 27));
            owner
                .load_actors(
                    collection(&bytes),
                    &mut arena,
                    &mut map,
                    &crate::program_patch::ProgramPatchTable::default(),
                )
                .unwrap();
            let a = owner.actors.current_actor.unwrap();
            let human = owner
                .actors
                .world
                .script_inventory_owner(a)
                .unwrap()
                .unwrap();
            let item = crate::human_actor::HumanInventoryItem::new(9, 7, 100);
            human.inventory_mut().set_right_hand(item);
            assert_eq!(human.inventory().right_hand(), &item);
            assert!(!human.collection_is_empty(HumanResourceSlot::Inventory));
            // The backend gate approves the populated inventory; the world
            // drain that follows is the actual free.
            assert_eq!(
                owner.memory.free_human_collection(
                    &owner.actors.world,
                    a,
                    HumanResourceSlot::Inventory
                ),
                Ok(())
            );
            if kind == 27 {
                for slot in [
                    EntityResourceSlot::Last,
                    EntityResourceSlot::Auxiliary,
                    EntityResourceSlot::ThirdUnsigned,
                    EntityResourceSlot::SecondUnsigned,
                    EntityResourceSlot::FirstUnsigned,
                    EntityResourceSlot::SubstateLocks,
                    EntityResourceSlot::CharacterLogs,
                ] {
                    assert_eq!(
                        owner
                            .memory
                            .free_entity_collection(&owner.actors.world, a, slot),
                        Ok(())
                    );
                }
            }
            owner.discard_terminal(&mut arena).unwrap();
            assert!(owner.terminal_complete());
            assert_eq!(owner.live_allocation_count(), 0);
            assert_eq!(owner.actors.world.inspect(a).unwrap().0, ActorPhase::Dead);
            arena.close(model).unwrap();
        }
    }
    #[test]
    fn non_model_human_init_false_releases_actual_derived_owner_without_userdata_publication() {
        for kind in [2, 27] {
            let (mut arena, model, mut map, keys) = setup(false);
            let mut owner = MissionContentOwner::default();
            let bytes = input(kind, &actor_data(kind == 27));
            owner
                .load_actors(
                    collection(&bytes),
                    &mut arena,
                    &mut map,
                    &crate::program_patch::ProgramPatchTable::default(),
                )
                .unwrap();
            assert_eq!(owner.actors.current_actor, None);
            assert!(owner.actors.world.owned_actor_references().next().is_none());
            assert!(owner.actors.world.source(ActorSource::Static).is_empty());
            assert!(owner.actors.world.source(ActorSource::Primary).is_empty());
            assert_eq!(arena.user_data(keys[2]).unwrap(), FrameUserData::Null);
            assert!(owner.memory.actors.is_empty());
            owner.discard_terminal(&mut arena).unwrap();
            assert_eq!(owner.live_allocation_count(), 0);
            arena.close(model).unwrap();
        }
    }
    #[test]
    fn unsupported_older_human_data_retains_registered_actor_userdata_and_exact_read_prefix() {
        let (mut arena, model, mut map, _) = setup(true);
        let mut owner = MissionContentOwner::default();
        let bytes = input(2, &[4, 0x99, 0x88]);
        let root = collection(&bytes);
        let field = root
            .children()
            .next()
            .unwrap()
            .unwrap()
            .children()
            .nth(2)
            .unwrap()
            .unwrap();
        assert!(owner
            .load_actors(
                root,
                &mut arena,
                &mut map,
                &crate::program_patch::ProgramPatchTable::default()
            )
            .is_err());
        let a = owner.actors.current_actor.unwrap();
        assert_eq!(owner.cursor, field.offset + 7);
        assert_eq!(
            owner.actors.pending_load_data.as_deref(),
            Some([4, 0x99, 0x88].as_slice())
        );
        assert_eq!(
            owner.actors.world.phase(a).unwrap(),
            ActorPhase::LoadingInterrupted
        );
        assert_eq!(owner.actors.world.source(ActorSource::Primary), &[Some(a)]);
        let FrameUserData::ActorRecord(record) = arena.user_data(model.root()).unwrap() else {
            panic!("registered prefix")
        };
        assert_eq!(arena.actor_data_record(record).unwrap(), Some(a));
        owner.discard_terminal(&mut arena).unwrap();
        assert_eq!(owner.live_allocation_count(), 0);
        arena.close(model).unwrap();
    }
    #[test]
    fn car_source_factory_and_rejected_vehicle_init_use_one_real_actor_and_model_owner() {
        let (mut arena, model, mut map, _) = setup(true);
        let references = arena.frame(model.root()).unwrap().references;
        let mut owner = MissionContentOwner::default();
        let bytes = input(4, &[]);
        owner
            .load_actors(
                collection(&bytes),
                &mut arena,
                &mut map,
                &crate::program_patch::ProgramPatchTable::default(),
            )
            .unwrap();
        // The real base attachment happened once before Vehicle rejected the
        // model with no BODY. The source caller dispatches actual car Release.
        assert_eq!(owner.actors.world.attachment_counter, 1);
        assert_eq!(owner.actors.world.actor_count, 0);
        assert!(owner.actors.current_actor.is_none());
        assert!(owner.actors.world.source(ActorSource::Static).is_empty());
        assert!(owner.actors.world.source(ActorSource::Primary).is_empty());
        assert!(owner.actors.world.owned_actor_references().next().is_none());
        assert_eq!(arena.frame(model.root()).unwrap().references, references);
        assert_eq!(arena.user_data(model.root()).unwrap(), FrameUserData::Null);
        // Base registration allocated the one static-vector backing. Erasing
        // its actor does not free its retained capacity; terminal host disposal
        // releases that exact backing after the derived/model cleanup.
        assert_eq!(
            owner.actors.world.backing(ActorSource::Static),
            SourceBacking {
                storage: Some(ActorStorageId(2)),
                capacity: 1
            }
        );
        assert_eq!(
            owner.memory.collections.keys().copied().collect::<Vec<_>>(),
            [2]
        );
        assert_eq!(owner.memory.collections[&2].0, ActorSource::Static);
        assert_eq!(owner.memory.collections[&2].1.len(), 4);
        assert!(owner.memory.actors.is_empty());
        assert_eq!(owner.live_car_allocation_count(), 0);
        assert_eq!(owner.live_car_track_count(), 0);
        assert_eq!(owner.live_allocation_count(), 1);
        owner.discard_terminal(&mut arena).unwrap();
        assert_eq!(owner.live_allocation_count(), 0);
        assert_eq!(
            owner.actors.world.backing(ActorSource::Static),
            SourceBacking {
                storage: None,
                capacity: 0
            }
        );
        arena.close(model).unwrap();
    }
    #[test]
    fn clock_racecam_actor_shot_rail_generator_and_car_ex_allocations_free_with_zero_leaks() {
        use crate::actor_world::{ActorAllocationBackend, ActorDeallocationBackend};
        let mut owner = MissionContentOwner::default();

        assert!(owner.memory.allocate_clock(0x84).is_err());
        assert!(owner.memory.allocate_racecam(0x84).is_err());
        assert!(owner.memory.allocate_actor_shot(0x88).is_err());
        assert!(owner.memory.allocate_rail_generator(0x88).is_err());
        assert!(owner.memory.allocate_car_ex(0x221c).is_err());
        assert_eq!(owner.live_allocation_count(), 0);

        let (clock_id, _, clock_seed) = owner.memory.allocate_clock(0x88).unwrap().unwrap();
        assert_eq!(clock_seed.bytes_00_87, [0; 0x88]);
        let (racecam_id, _, racecam_seed) = owner.memory.allocate_racecam(0x88).unwrap().unwrap();
        assert_eq!(racecam_seed.bytes_00_87, [0; 0x88]);
        let (shot_id, _, shot_seed) = owner.memory.allocate_actor_shot(0x8c).unwrap().unwrap();
        assert_eq!(shot_seed.bytes_00_8b, [0; 0x8c]);
        let (rail_gen_id, _, rail_gen_seed) =
            owner.memory.allocate_rail_generator(0x84).unwrap().unwrap();
        assert_eq!(rail_gen_seed.bytes_00_83, [0; 0x84]);
        let (car_ex_id, _, car_ex_seed) = owner.memory.allocate_car_ex(0x227c).unwrap().unwrap();
        assert_eq!(car_ex_seed.bytes_221c_227b, [0; 0x60]);
        assert_eq!(car_ex_seed.car.allocator_fill, 0);
        assert_eq!(car_ex_seed.car.constructor_allocator_tag, 0);
        assert_eq!(car_ex_seed.car.vehicle_allocator_tag, 0);
        assert_eq!(owner.memory.actors.len(), 5);
        assert_eq!(owner.live_allocation_count(), 5);

        for id in [clock_id, racecam_id, shot_id, rail_gen_id, car_ex_id] {
            owner.memory.free_actor(&owner.actors.world, id).unwrap();
        }
        assert!(owner.memory.actors.is_empty());
        assert_eq!(owner.live_allocation_count(), 0);
    }
}
