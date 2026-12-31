//! Mission-owned program execution borrowing the same actors and scene arena.
//! This host binding adds no command, scheduler, GameInit or original-function credit.
#![forbid(unsafe_code)]
use super::global_program_lifecycle::{
    MissionGlobalProgramError, NamedGlobalProgramError, NamedGlobalProgramOutcome,
};
use super::MissionContentOwner;
use crate::actor_world::{ActorPhase, ActorProgramKind, ActorSource, ActorWorld};
use crate::frame_lookup::{
    FrameLookupBackend, FrameLookupError, FrameView, ModelFrameLookup, SceneRoots,
};
use crate::frame_transform::FrameKey;
use crate::game_definition_tables::GameDefinitionTables;
use crate::game_loadsave_lifecycle::{FreerideProfile, FreerideState};
use crate::inventory_system::ItemDef;
use crate::mission_load_session::garage::GarageOwners;
use crate::mission_load_session::script_menu::ScriptMenuSession;
use crate::model_loading::ModelArena;
use crate::original_program::{
    CProgram, LookupRuntimeBackend, RuntimeBackend, RuntimeError, RuntimeLookupWorld, RuntimeStage,
    RuntimeView,
};
use crate::scene_ownership::{SceneFrameOwner, SceneKey};
use crate::script_lookup::{DetectorCollisionFlags, LookupError, LookupWorldBackend};
use crate::script_scheduler::{ActorReferenceId, DispatchBudget, FrameReferenceId};
use crate::traffic_generator::TrafficGeneratorRatios;
use crate::vehicle_owner::VehicleSectorStatics;

/// The two source libraries have independent CRT locale admissions.
#[derive(Clone, Copy, Debug)]
pub struct ProgramWorldLocales {
    pub game_default_c_locale: bool,
    pub ls3df_default_c_locale: bool,
}
/// A required diagnostic can mutate these actual owners before lookup rereads them.
/// It cannot replace or retire the executing program during its exclusive borrow.
/// The borrowed ActorWorld itself must remain the same owner. Embedded dispatch
/// leases reject current-actor lifetime/source mutations, while ordinary state
/// mutations and operations on other actors remain available. Replacing the
/// entire world destroys that restoration guarantee; it is detected without
/// attaching the borrowed program to the replacement or masking a panic.
pub trait MissionProgramDiagnostic {
    fn message_beep(
        &mut self,
        world: &mut ActorWorld,
        arena: &mut ModelArena,
        fields: RuntimeView<'_>,
        owner: &mut Option<ActorReferenceId>,
        scene: &mut FrameReferenceId,
        argument: i32,
    ) -> Result<(), LookupError>;
}
/// Borrowed invocation context, never a scene/program/actor owner. The scene
/// selection is borrowed from the caller and retains its arena identity; a
/// callback can redirect that same slot before the next reached Scene read.
/// Validation is lazy: an instruction that does not read Scene needs no Scene.
pub struct MissionProgramWorldContext<'a, B, D> {
    arena: &'a mut ModelArena,
    actor_factory: Option<&'a mut super::ContentMemory>,
    scene: &'a mut FrameReferenceId,
    effects: &'a mut B,
    diagnostic: &'a mut D,
    locales: ProgramWorldLocales,
    vehicle_sectors: Option<&'a mut VehicleSectorStatics>,
    freeride_traffic: Option<FreerideTraffic<'a>>,
    inventory_definitions: Option<InventoryDefinitions<'a>>,
    car_database: Option<&'a crate::car_database::CarDatabase>,
    m62_bridge: Option<
        crate::mission_load_session::mission_script_tick::m62_setpieces::SharedM62LookupBridge,
    >,
}

/// One lazy projection per program pass. Only the immutable item table is
/// shared. Each instruction borrows the target actor's current slots afresh.
struct InventoryDefinitions<'a> {
    tables: &'a GameDefinitionTables,
    items: std::cell::OnceCell<Option<Vec<ItemDef>>>,
}
impl GameDefinitionTables {
    pub(crate) fn script_inventory_items(&self) -> Option<Vec<ItemDef>> {
        let count = self.item_count();
        if count == 0 || self.interrupted() {
            return None;
        }
        (0..count)
            .map(|index| self.item_def(index).as_ref().map(ItemDef::from))
            .collect()
    }
}
impl crate::script_lookup::ScriptItemDefinitions for InventoryDefinitions<'_> {
    fn items(&self) -> Option<&[ItemDef]> {
        self.items
            .get_or_init(|| self.tables.script_inventory_items())
            .as_deref()
    }
}
struct FreerideTraffic<'a> {
    progress: ScriptProgress<'a>,
    selection: &'a FreerideState,
    ratios: &'a mut TrafficGeneratorRatios,
}
// A standalone traffic caller may supply its own read-only profile. In a
// session both opcodes borrow the same mutable progress and profile.
enum ScriptProgress<'a> {
    Traffic {
        profile: Option<&'a FreerideProfile>,
        steal_cars: &'a mut u32,
    },
    Session(GarageOwners<'a>),
}
impl FreerideTraffic<'_> {
    fn reborrow(&mut self) -> FreerideTraffic<'_> {
        FreerideTraffic {
            progress: match &mut self.progress {
                ScriptProgress::Traffic {
                    profile,
                    steal_cars,
                } => ScriptProgress::Traffic {
                    profile: *profile,
                    steal_cars,
                },
                ScriptProgress::Session(garage) => ScriptProgress::Session(garage.reborrow()),
            },
            selection: self.selection,
            ratios: self.ratios,
        }
    }
}
impl<'a, B: RuntimeBackend, D: MissionProgramDiagnostic> MissionProgramWorldContext<'a, B, D> {
    pub fn new(
        arena: &'a mut ModelArena,
        scene: &'a mut FrameReferenceId,
        effects: &'a mut B,
        diagnostic: &'a mut D,
        locales: ProgramWorldLocales,
    ) -> Self {
        Self {
            arena,
            actor_factory: None,
            scene,
            effects,
            diagnostic,
            locales,
            vehicle_sectors: None,
            freeride_traffic: None,
            inventory_definitions: None,
            car_database: None,
            m62_bridge: None,
        }
    }
    pub(crate) fn with_car_database(
        mut self,
        car_database: &'a crate::car_database::CarDatabase,
    ) -> Self {
        self.car_database = Some(car_database);
        self
    }
    pub(crate) fn with_m62_bridge(
        mut self,
        bridge: crate::mission_load_session::mission_script_tick::m62_setpieces::SharedM62LookupBridge,
    ) -> Self {
        self.m62_bridge = Some(bridge);
        self
    }
    pub(crate) fn with_actor_factory(
        mut self,
        factory: Option<&'a mut super::ContentMemory>,
    ) -> Self {
        self.actor_factory = factory;
        self
    }
    pub fn with_inventory_definitions(mut self, tables: &'a GameDefinitionTables) -> Self {
        self.inventory_definitions = Some(InventoryDefinitions {
            tables,
            items: std::cell::OnceCell::new(),
        });
        self
    }
    pub fn with_vehicle_sectors(mut self, sectors: &'a mut VehicleSectorStatics) -> Self {
        self.vehicle_sectors = Some(sectors);
        self
    }
    pub fn arena_mut(&mut self) -> &mut ModelArena {
        self.arena
    }
    pub fn with_freeride_traffic(
        mut self,
        profile: Option<&'a FreerideProfile>,
        selection: &'a FreerideState,
        steal_cars: &'a mut u32,
        ratios: &'a mut TrafficGeneratorRatios,
    ) -> Self {
        self.freeride_traffic = Some(FreerideTraffic {
            progress: ScriptProgress::Traffic {
                profile,
                steal_cars,
            },
            selection,
            ratios,
        });
        self
    }
    pub(crate) fn with_session_progress(
        mut self,
        garage: GarageOwners<'a>,
        selection: &'a FreerideState,
        ratios: &'a mut TrafficGeneratorRatios,
    ) -> Self {
        self.freeride_traffic = Some(FreerideTraffic {
            progress: ScriptProgress::Session(garage),
            selection,
            ratios,
        });
        self
    }
    pub fn scene_mut(&mut self) -> &mut FrameReferenceId {
        self.scene
    }
    pub(crate) fn script_menu_blocks_actor(&self, actor: ActorReferenceId) -> bool {
        matches!(self.freeride_traffic.as_ref().map(|t| &t.progress),
            Some(ScriptProgress::Session(owners)) if owners.menus.blocks_actor(actor))
    }
    /// Read the live C_game list again after each actor or nested callback.
    pub(crate) fn active_script_actor(&self, index: usize) -> Option<ActorReferenceId> {
        match &self.freeride_traffic.as_ref()?.progress {
            ScriptProgress::Session(owners) => owners.lists.active_actors().get(index).copied(),
            ScriptProgress::Traffic { .. } => None,
        }
    }
    fn script_menu(&mut self) -> Option<&mut ScriptMenuSession> {
        match &mut self.freeride_traffic.as_mut()?.progress {
            ScriptProgress::Session(owners) => Some(owners.menus),
            ScriptProgress::Traffic { .. } => None,
        }
    }
    pub fn effects_mut(&mut self) -> &mut B {
        self.effects
    }
    /// A real game-global owner can execute its own program against the same
    /// mission world. Its collection/source ownership stays with that caller.
    pub fn call_subroutine(
        &mut self,
        program: &mut CProgram,
        world: &mut ActorWorld,
        budget: &mut DispatchBudget,
    ) -> Result<(), RuntimeError> {
        let (effects, mut live, factory) = self.split_world(world);
        program.call_owned_subroutine(
            budget,
            &mut LookupRuntimeBackend::new(effects, &mut live).with_actor_factory(factory),
        )
    }
    pub fn call_process(
        &mut self,
        program: &mut CProgram,
        world: &mut ActorWorld,
        delta: i32,
        budget: &mut DispatchBudget,
    ) -> Result<(), RuntimeError> {
        let (effects, mut live, factory) = self.split_world(world);
        program.call_owned_process(
            delta,
            budget,
            &mut LookupRuntimeBackend::new(effects, &mut live).with_actor_factory(factory),
        )
    }
    /// Compile every Ready entity actor's embedded program that has source
    /// but no runtime yet, in host ownership order. A host dispatch lease
    /// restores the actual program on errors and unwind while the borrowed
    /// world is preserved; runtime stages and one-shot admission stay intact.
    /// Like global program init, the caller must run under a Pc24PrecisionState
    /// scope so transcendental boundary admissions can record responsibility.
    /// Ready runtimes are left untouched and uncounted. Interrupted runtimes
    /// and detached manual borrows refuse, rather than becoming successful skips.
    pub fn init_entity_programs(
        &mut self,
        world: &mut ActorWorld,
    ) -> Result<usize, EntityTickError> {
        let actors: Vec<ActorReferenceId> = world.owned_actor_references().collect();
        let mut initialized = 0usize;
        for actor in actors {
            if world.phase(actor) != Ok(ActorPhase::Ready) {
                continue;
            }
            if world.entity(actor).is_err() {
                continue;
            }
            let fresh = world
                .with_program_dispatch_lease(actor, ActorProgramKind::Entity, |_, program| {
                    init_program_once(program, self.effects)
                })
                .map_err(|_| EntityTickError::Actor(actor))?
                .map_err(EntityTickError::Runtime)?;
            initialized += usize::from(fresh);
        }
        Ok(initialized)
    }
    /// Compile every Ready detector actor's embedded program that has source
    /// but no runtime yet, in host ownership order. This uses the same host
    /// dispatch lease and interrupted-runtime admission as the entity pass.
    /// It connects the existing init pass for C_detector::GameInit (mafia-re 113b5b6
    /// game/actors/C_detector.cpp:44-58, GAME 0x432a00) C_program::Init prefix
    /// (GAME 0x461580): detector sources decode with the base table because
    /// C_detector::DecodeInstruction/DecodeParams forward to C_program
    /// (C_detector.cpp:433ce0-433d00). Like the entity pass, the caller must
    /// run under a Pc24PrecisionState scope so transcendental boundary
    /// admissions can record responsibility. Ready runtimes are left untouched
    /// and uncounted. The tick runs through [`Self::tick_detector_programs`].
    pub fn init_detector_programs(
        &mut self,
        world: &mut ActorWorld,
    ) -> Result<usize, DetectorTickError> {
        let actors: Vec<ActorReferenceId> = world.owned_actor_references().collect();
        let mut initialized = 0usize;
        for actor in actors {
            if world.phase(actor) != Ok(ActorPhase::Ready) {
                continue;
            }
            if world.detector(actor).is_err() {
                continue;
            }
            let fresh = world
                .with_program_dispatch_lease(actor, ActorProgramKind::Detector, |_, program| {
                    init_program_once(program, self.effects)
                })
                .map_err(|_| DetectorTickError::Actor(actor))?
                .map_err(DetectorTickError::Runtime)?;
            initialized += usize::from(fresh);
        }
        Ok(initialized)
    }
    /// Step every Ready entity actor's embedded program once against the live
    /// world, in host ownership order, sharing one budget. Its host dispatch
    /// lease restores the actual program on errors and unwind while the world
    /// is preserved. A missing embedded program is a detached borrow and
    /// refuses; non-Ready and non-entity actors do not tick.
    /// Program owners are assigned at actor Init; ownerless programs refuse
    /// inside dispatch like any worldless execution. This is the AI tick
    /// transport, not a Game tick: no game clock, camera, input or objectives
    /// run here.
    pub fn tick_entity_programs(
        &mut self,
        world: &mut ActorWorld,
        delta: i32,
        budget: &mut DispatchBudget,
    ) -> Result<usize, EntityTickError> {
        let actors: Vec<ActorReferenceId> = world.owned_actor_references().collect();
        let mut stepped = 0usize;
        for actor in actors {
            if self.script_menu_blocks_actor(actor) {
                continue;
            }
            if world.phase(actor) != Ok(ActorPhase::Ready) {
                continue;
            }
            let Ok(entity) = world.entity(actor) else {
                continue;
            };
            if entity.is_ai_blocked() {
                continue;
            }
            world
                .with_program_dispatch_lease(actor, ActorProgramKind::Entity, |world, program| {
                    self.call_process(program, world, delta, budget)
                })
                .map_err(|_| EntityTickError::Actor(actor))?
                .map_err(EntityTickError::Runtime)?;
            stepped += 1;
        }
        Ok(stepped)
    }
    /// Step every Ready detector actor's embedded program once against the live
    /// world, in host ownership order, sharing one budget. The host dispatch
    /// lease has the same restoration and detached-borrow contract as the
    /// entity pass; non-Ready and non-detector actors do not tick.
    /// Detector-vtable programs run the C_detector::Process dispatch (GAME
    /// RVA 0x33d10) inside CallProcess: PROGRAM_STORAGE parks, INRANGE scans
    /// the live active actors, and the session lends its collision and use
    /// owners to the wait commands. Program owners are assigned at actor Init;
    /// ownerless programs refuse inside dispatch like any worldless execution.
    /// This is the AI tick transport, not a Game tick: no game clock, camera,
    /// input or objectives run here.
    pub fn tick_detector_programs(
        &mut self,
        world: &mut ActorWorld,
        delta: i32,
        budget: &mut DispatchBudget,
    ) -> Result<usize, DetectorTickError> {
        let actors: Vec<ActorReferenceId> = world.owned_actor_references().collect();
        let mut stepped = 0usize;
        for actor in actors {
            if self.script_menu_blocks_actor(actor) {
                continue;
            }
            if world.phase(actor) != Ok(ActorPhase::Ready) {
                continue;
            }
            // A parked WAITFORHIT owns its registration until Hit. Keep
            // dispatching PROGRAM_STORAGE and reporting detached programs.
            if world.detector(actor).is_err() || world.detector_hit_parked(actor) {
                continue;
            }
            world
                .with_program_dispatch_lease(actor, ActorProgramKind::Detector, |world, program| {
                    self.tick_detector_actor(actor, program, world, delta, budget)
                })
                .map_err(|_| DetectorTickError::Actor(actor))?
                .map_err(DetectorTickError::Runtime)?;
            stepped += 1;
        }
        Ok(stepped)
    }
    // C_actor::Tick calls Update on the same actor after AI, even if AI
    // just armed dynamic collisions (mafia-re 2a0d9f5 game/actors/C_actor.cpp:1093-1108).
    pub(crate) fn tick_detector_actor(
        &mut self,
        actor: ActorReferenceId,
        program: &mut CProgram,
        world: &mut ActorWorld,
        delta: i32,
        budget: &mut DispatchBudget,
    ) -> Result<(), RuntimeError> {
        // AI checks the PC on entry only. Falling off the last command
        // leaves the detector receptive to events until its next AI call.
        // Fresh programs have no saved code, so ClearAfterEnd parks the owner.
        // mafia-re 2a0d9f5 game/actors/C_detector.cpp:163-168,
        // game/mission/C_program.cpp:2768-2795.
        if program.runtime().is_some_and(|runtime| {
            runtime.stage == RuntimeStage::Ready
                && runtime.fields.program_counter() as usize >= runtime.instructions.active().len()
        }) {
            if let Some(owner) = program.owner() {
                program.with_detector_update(|| {
                    world
                        .set_actor_act_state(
                            owner,
                            crate::actor_world::ACTSTATE_NONE,
                            self.effects.game_act_state_changed(),
                        )
                        .map(|_| ())
                        .map_err(|error| RuntimeError::Effect(format!("detector end: {error:?}")))
                })?;
            }
        } else {
            self.call_process(program, world, delta, budget)?;
        }
        self.finish_detector_update(actor, program, world)
    }

    pub(crate) fn finish_detector_update(
        &mut self,
        actor: ActorReferenceId,
        program: &mut CProgram,
        world: &mut ActorWorld,
    ) -> Result<(), RuntimeError> {
        if program.script_menu_ticket().is_some() {
            return Ok(());
        }
        if world
            .detector(actor)
            .is_ok_and(|d| d.dyn_colls && d.collision_count() != 0)
        {
            program.with_detector_update(|| {
                let game = self
                    .effects
                    .game_collision()
                    .ok_or(RuntimeError::Lookup(LookupError::UnsupportedWorldBackend))?;
                world
                    .detector_update(self.arena, game, actor)
                    .map_err(RuntimeError::Effect)
            })?;
        }
        Ok(())
    }
    fn split_world<'b>(
        &'b mut self,
        world: &'b mut ActorWorld,
    ) -> (
        &'b mut B,
        MissionLookupWorld<'b, D>,
        Option<&'b mut super::ContentMemory>,
    ) {
        (
            &mut *self.effects,
            MissionLookupWorld {
                world,
                arena: &mut *self.arena,
                scene: &mut *self.scene,
                diagnostic: &mut *self.diagnostic,
                locales: self.locales,
                inventory_definitions: self.inventory_definitions.as_ref(),
                car_database: self.car_database,
                vehicle_sectors: self.vehicle_sectors.as_deref_mut(),
                freeride_traffic: self
                    .freeride_traffic
                    .as_mut()
                    .map(FreerideTraffic::reborrow),
                m62_bridge: self.m62_bridge.clone(),
            },
            self.actor_factory.as_deref_mut(),
        )
    }
}

fn init_program_once<B: RuntimeBackend>(
    program: &mut CProgram,
    effects: &mut B,
) -> Result<bool, RuntimeError> {
    match program.runtime() {
        Some(runtime) if runtime.stage == RuntimeStage::Ready => Ok(false),
        Some(_) => Err(RuntimeError::Domain("runtime not ready")),
        None => program.init_fresh_runtime(effects).map(|_| true),
    }
}

/// Required game-global call, before any mission member or borrowed lookup view
/// is selected. A missing game owner must return an error, never a default miss.
pub trait GameGlobalProgramWorldRunner<B: RuntimeBackend, D: MissionProgramDiagnostic> {
    fn run_game_global(
        &mut self,
        mission: &mut MissionContentOwner,
        name: &[u8],
        budget: &mut DispatchBudget,
        context: &mut MissionProgramWorldContext<'_, B, D>,
    ) -> Result<bool, String>;
}

struct MissionLookupWorld<'a, D> {
    world: &'a mut ActorWorld,
    inventory_definitions: Option<&'a InventoryDefinitions<'a>>,
    car_database: Option<&'a crate::car_database::CarDatabase>,
    arena: &'a mut ModelArena,
    scene: &'a mut FrameReferenceId,
    diagnostic: &'a mut D,
    locales: ProgramWorldLocales,
    vehicle_sectors: Option<&'a mut VehicleSectorStatics>,
    freeride_traffic: Option<FreerideTraffic<'a>>,
    m62_bridge: Option<
        crate::mission_load_session::mission_script_tick::m62_setpieces::SharedM62LookupBridge,
    >,
}
impl<D> MissionLookupWorld<'_, D> {
    // Both the manager and the detector borrow the same C_game lists.
    // ActorSource::Active is C_mission's separate, kept-active membership.
    fn game_active_actors(&self) -> Result<&[ActorReferenceId], LookupError> {
        match self.freeride_traffic.as_ref().map(|t| &t.progress) {
            Some(ScriptProgress::Session(owners)) => Ok(owners.lists.active_actors()),
            _ => Err(LookupError::UnsupportedWorldBackend),
        }
    }

    fn active_scene(&self) -> Result<&SceneFrameOwner, LookupError> {
        let reference = *self.scene;
        let key = FrameKey(reference.identity());
        if self.arena.lookup_reference(key) != reference {
            return Err(FrameLookupError::StaleFrame(reference).into());
        }
        self.arena
            .scene(SceneKey(key))
            .map_err(|error| LookupError::Backend(format!("program Scene: {error:?}")))
    }
}
impl<D> FrameLookupBackend for MissionLookupWorld<'_, D> {
    fn default_c_locale(&self) -> bool {
        self.locales.ls3df_default_c_locale
    }
    fn supports_empty_query(&self) -> bool {
        false
    }
    fn frame(&self, reference: FrameReferenceId) -> Result<FrameView<'_>, FrameLookupError> {
        ModelFrameLookup::arena_frame(self.arena, reference)
    }
}
impl<D> LookupWorldBackend for MissionLookupWorld<'_, D> {
    fn diagnostic_default_c_locale(&self) -> bool {
        self.locales.game_default_c_locale
    }
    fn permissive_original_data(&self) -> bool {
        self.world.permissive_original_data()
    }
    fn owner(&self) -> Result<Option<ActorReferenceId>, LookupError> {
        Err(LookupError::Backend(
            "lookup requires the actual program owner".into(),
        ))
    }
    fn actor_frame(
        &self,
        actor: ActorReferenceId,
    ) -> Result<Option<FrameReferenceId>, LookupError> {
        self.world.lookup_actor_frame(actor)
    }
    fn primary(&self) -> Result<&[Option<ActorReferenceId>], LookupError> {
        Ok(self.world.source(ActorSource::Primary))
    }
    fn players(&self) -> Result<[Option<ActorReferenceId>; 2], LookupError> {
        Ok(self.world.players)
    }
    fn secondary(&self) -> Result<&[Option<ActorReferenceId>], LookupError> {
        Ok(self.world.source(ActorSource::Static))
    }
    fn frames(&self) -> Result<&dyn FrameLookupBackend, LookupError> {
        Ok(self)
    }
    fn scene(&self) -> Result<SceneRoots, LookupError> {
        let scene = self.active_scene()?;
        Ok(SceneRoots {
            primary: Some(self.arena.lookup_reference(scene.sectors[0].frame())),
            backdrop: Some(self.arena.lookup_reference(scene.sectors[1].frame())),
        })
    }
    fn message_beep(&mut self, _: i32) -> Result<(), LookupError> {
        Err(LookupError::Backend(
            "diagnostic requires live program state".into(),
        ))
    }
    fn load_entity_process_state(
        &mut self,
        owner: Option<ActorReferenceId>,
    ) -> Result<crate::entity_actor::EntityProcessState, LookupError> {
        let actor =
            owner.ok_or_else(|| LookupError::Backend("entity command without owner".into()))?;
        self.world
            .entity_process_state(actor)
            .map_err(|error| LookupError::Backend(format!("{error:?}")))
    }
    fn store_entity_process_state(
        &mut self,
        owner: Option<ActorReferenceId>,
        state: &crate::entity_actor::EntityProcessState,
    ) -> Result<(), LookupError> {
        let actor =
            owner.ok_or_else(|| LookupError::Backend("entity command without owner".into()))?;
        self.world
            .store_entity_process_state(actor, state)
            .map_err(|error| LookupError::Backend(format!("{error:?}")))
    }
    fn set_actor_act_state(
        &mut self,
        actor: ActorReferenceId,
        state: u32,
        game_act_state_changed: Option<&mut bool>,
    ) -> Result<(), LookupError> {
        self.world
            .set_actor_act_state(actor, state, game_act_state_changed)
            .map(|_| ())
            .map_err(|error| LookupError::Backend(format!("{error:?}")))
    }
    fn is_human(&self, actor: ActorReferenceId) -> Result<bool, LookupError> {
        use crate::human_actor::{ACTOR_ENTITY, ACTOR_PLAYER};
        self.world
            .actor_type_word(actor)
            .map(|kind| matches!(kind, ACTOR_PLAYER | ACTOR_ENTITY))
            .map_err(|error| match error {
                crate::actor_world::ActorWorldError::StaleActor(id) => LookupError::StaleActor(id),
                other => LookupError::Backend(format!("{other:?}")),
            })
    }
    fn human_inventory(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<Option<crate::script_lookup::ScriptHumanInventory<'_>>, LookupError> {
        let human = self
            .world
            .script_inventory_owner(actor)
            .map_err(|error| match error {
                crate::actor_world::ActorWorldError::StaleActor(id) => LookupError::StaleActor(id),
                other => LookupError::Backend(format!("{other:?}")),
            })?;
        Ok(
            human.map(|human| crate::script_lookup::ScriptHumanInventory {
                holster_requires_carry_drop: human.holster_requires_carry_drop(),
                inventory: human.inventory_mut(),
                definitions: self
                    .inventory_definitions
                    .map(|table| table as &dyn crate::script_lookup::ScriptItemDefinitions),
            }),
        )
    }
    fn detector_signal(&self, actor: ActorReferenceId) -> Result<Option<bool>, LookupError> {
        match self.world.detector_signal(actor) {
            Ok(signal) => Ok(Some(signal)),
            // The native ISSIGNAL type gate falls through to the next
            // command; only real host defects propagate.
            Err(crate::actor_world::ActorWorldError::NotDetector) => Ok(None),
            Err(error) => Err(LookupError::Backend(format!("{error:?}"))),
        }
    }
    fn set_detector_signal(
        &mut self,
        actor: ActorReferenceId,
        on: bool,
    ) -> Result<(), LookupError> {
        match self.world.set_detector_signal(actor, on) {
            Ok(()) => Ok(()),
            // The native SETSIGNAL type gate stores nothing; only real host
            // defects (stale actors and below) propagate.
            Err(crate::actor_world::ActorWorldError::NotDetector) => Ok(()),
            result => result.map_err(|error| LookupError::Backend(format!("{error:?}"))),
        }
    }
    fn detector_human_types(&self, actor: ActorReferenceId) -> Result<u32, LookupError> {
        // The INRANGE owner is implicit, so unlike ISSIGNAL there is no
        // silent type gate: a non-detector reports like any host defect.
        self.world
            .detector_human_types(actor)
            .map_err(|error| LookupError::Backend(format!("{error:?}")))
    }
    fn active_actor_count(&self) -> Result<usize, LookupError> {
        Ok(self.game_active_actors()?.len())
    }
    fn active_actor_at(&self, index: usize) -> Result<Option<ActorReferenceId>, LookupError> {
        Ok(self.game_active_actors()?.get(index).copied())
    }
    fn detector_inrange_candidate(
        &self,
        actor: ActorReferenceId,
    ) -> Result<Option<(Option<FrameReferenceId>, u32)>, LookupError> {
        self.world
            .detector_inrange_candidate(actor)
            .map_err(|error| LookupError::Backend(format!("{error:?}")))
    }
    fn detector_collision_flags(
        &self,
        actor: ActorReferenceId,
    ) -> Result<DetectorCollisionFlags, LookupError> {
        self.world
            .detector_collision_flags(actor)
            .map_err(|error| LookupError::Backend(format!("{error:?}")))
    }
    fn set_detector_collision_flags(
        &mut self,
        actor: ActorReferenceId,
        flags: DetectorCollisionFlags,
    ) -> Result<(), LookupError> {
        self.world
            .set_detector_collision_flags(actor, flags)
            .map_err(|error| LookupError::Backend(format!("{error:?}")))
    }
    fn detector_erase_colls(
        &mut self,
        actor: ActorReferenceId,
        game: Option<&mut crate::game_collision::GameCollision>,
    ) -> Result<(), LookupError> {
        self.world
            .detector_erase_colls(actor, game)
            .map_err(LookupError::Backend)
    }
    fn detector_create_colls(
        &mut self,
        actor: ActorReferenceId,
        dynamic: bool,
        game: Option<&mut crate::game_collision::GameCollision>,
    ) -> Result<(), LookupError> {
        self.world
            .detector_create_colls(
                self.arena,
                game.ok_or(LookupError::UnsupportedWorldBackend)?,
                actor,
                dynamic,
            )
            .map_err(LookupError::Backend)
    }
    fn has_event_program_type(&self, actor: ActorReferenceId) -> Result<bool, LookupError> {
        use crate::actor_world::ActorVtable;
        let actor = self
            .world
            .state(actor)
            .map_err(|e| LookupError::Backend(format!("{e:?}")))?;
        Ok(matches!(
            actor.vtable,
            ActorVtable::Detector | ActorVtable::Entity
        ))
    }
    fn force_human_fall(&mut self, actor: ActorReferenceId) -> Result<(), LookupError> {
        use crate::actor_world::ActorVtable;
        let kind = self
            .world
            .state(actor)
            .map_err(|e| LookupError::Backend(format!("{e:?}")))?
            .vtable;
        if matches!(kind, ActorVtable::Player | ActorVtable::Entity) {
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:6031-6037.
            self.world
                .human_mut(actor)
                .map_err(|e| LookupError::Backend(format!("{e:?}")))?
                .runtime
                .fall += 0.1_f32;
        }
        Ok(())
    }
    fn set_program_event(
        &mut self,
        actor: ActorReferenceId,
        event_id: i32,
        game_act_state_changed: Option<&mut bool>,
    ) -> Result<bool, LookupError> {
        self.world
            .program_set_event(actor, event_id, game_act_state_changed)
            .map_err(|error| LookupError::Backend(format!("{error:?}")))
    }
    fn actor_dead(&self, actor: ActorReferenceId) -> Result<bool, LookupError> {
        self.world
            .actor_dead(actor)
            .map_err(|error| LookupError::Backend(format!("{error:?}")))
    }
    fn frame_world_direction(&mut self, frame: FrameReferenceId) -> Result<[f32; 3], LookupError> {
        let key = FrameKey(frame.identity());
        if self.arena.lookup_reference(key) != frame {
            return Err(crate::frame_lookup::FrameLookupError::StaleFrame(frame).into());
        }
        self.arena.frame_world_direction(key).map_err(|error| {
            LookupError::Backend(format!("program frame world direction: {error:?}"))
        })
    }
    fn frame_world_position(&mut self, frame: FrameReferenceId) -> Result<[f32; 3], LookupError> {
        let key = FrameKey(frame.identity());
        if self.arena.lookup_reference(key) != frame {
            return Err(crate::frame_lookup::FrameLookupError::StaleFrame(frame).into());
        }
        let matrix = self
            .arena
            .world_matrix(key)
            .map_err(|error| LookupError::Backend(format!("program frame world pos: {error:?}")))?;
        matrix
            .try_transform_point([0.0; 3])
            .map_err(|error| LookupError::Backend(format!("program frame world pos: {error:?}")))
    }
    // mafia-re 2a0d9f5 game/mission/C_program.cpp:3334-3387. Sound takes
    // the two-argument device switch and exits before game-side effects.
    fn set_frame_on(
        &mut self,
        frame: FrameReferenceId,
        on: bool,
    ) -> Result<crate::script_lookup::FrameSetOnOutcome, LookupError> {
        let key = FrameKey(frame.identity());
        if self.arena.lookup_reference(key) != frame {
            return Err(crate::frame_lookup::FrameLookupError::StaleFrame(frame).into());
        }
        let kind = self
            .arena
            .state(key)
            .map(|state| state.kind)
            .map_err(|error| LookupError::Backend(format!("program frame switch: {error:?}")))?;
        if kind == crate::frame_transform::FrameKind::Sound {
            self.arena
                .set_script_sound_playback(key, on)
                .map_err(|why| LookupError::Backend(format!("FRM_SETON: {why}")))?;
            return Ok(crate::script_lookup::FrameSetOnOutcome {
                core_applied: true,
                device_effects_deferred: false,
            });
        }
        if kind == crate::frame_transform::FrameKind::Light {
            self.arena.set_light_on(key, on)
        } else {
            self.arena.set_frame_on(key, u32::from(on))
        }
        .map_err(|error| LookupError::Backend(format!("program frame switch: {error:?}")))?;
        Ok(crate::script_lookup::FrameSetOnOutcome {
            core_applied: true,
            device_effects_deferred: true,
        })
    }
    fn human_car(
        &self,
        actor: ActorReferenceId,
    ) -> Result<Option<Option<ActorReferenceId>>, LookupError> {
        self.world
            .human_car(actor)
            .map_err(|error| LookupError::Backend(format!("{error:?}")))
    }
    fn stealing_car(
        &self,
        player: ActorReferenceId,
    ) -> Result<Option<ActorReferenceId>, LookupError> {
        self.world
            .human(player)
            .map(|human| human.runtime.stealing_car)
            .map_err(|error| match error {
                crate::actor_world::ActorWorldError::StaleActor(id) => LookupError::StaleActor(id),
                other => LookupError::Backend(format!("IFPLAYERSTEALCAR: {other:?}")),
            })
    }
    fn entity_comparison_owner(
        &self,
        actor: ActorReferenceId,
    ) -> Result<Option<ActorReferenceId>, LookupError> {
        // Game.exe RVA 0x120456. The car is suppressed while the signed
        // car_action_time is nonnegative. Offsets relative to the human:
        // mafia-re 2a0d9f5 game/actors/C_human.h:744,764.
        let error = |e| LookupError::Backend(format!("COMPAREOWNERWITH: {e:?}"));
        let human = self.world.human(actor).map_err(error)?;
        let Some(car) = human.car() else {
            return Ok(None);
        };
        let car_type = self.world.actor_type_word(car).map_err(error)?;
        let entering =
            car_type == crate::human_actor::ACTOR_CAR && human.runtime.car_action_time >= 0;
        Ok((!entering).then_some(car))
    }
    fn human_property(
        &self,
        actor: ActorReferenceId,
        property: usize,
    ) -> Result<Option<crate::script_lookup::HumanPropertyRead>, LookupError> {
        self.world
            .human_property(actor, property)
            .map_err(|error| LookupError::Backend(format!("{error:?}")))
    }
    fn set_human_wingman(
        &mut self,
        actor: ActorReferenceId,
        slot: i32,
        name: u32,
    ) -> Result<(), LookupError> {
        self.world
            .set_human_wingman(actor, slot, name)
            .map_err(|error| LookupError::Backend(format!("{error:?}")))
    }
    fn set_human_property(
        &mut self,
        actor: ActorReferenceId,
        property: usize,
        value: f32,
    ) -> Result<(), LookupError> {
        self.world
            .set_human_property(actor, property, value)
            .map_err(|error| LookupError::Backend(format!("{error:?}")))
    }
    fn car_speed(&self, actor: ActorReferenceId) -> Result<Option<f32>, LookupError> {
        self.world
            .car_speed(actor)
            .map_err(|error| LookupError::Backend(format!("{error:?}")))
    }
    fn car_energy(&mut self, actor: ActorReferenceId) -> Result<Option<f32>, LookupError> {
        let error = |e| match e {
            crate::actor_world::ActorWorldError::StaleActor(id) => LookupError::StaleActor(id),
            other => LookupError::Backend(format!("GETCARDAMAGE: {other:?}")),
        };
        if self.world.actor_type_word(actor).map_err(error)? != crate::human_actor::ACTOR_CAR {
            return Ok(None);
        }
        let dead = self.world.actor_dead(actor).map_err(error)?;
        let (car, services) = self.world.car_and_services_mut(actor).map_err(error)?;
        car.show_car_energy(services, dead)
            .map(Some)
            .map_err(LookupError::Backend)
    }
    fn is_car(&self, actor: ActorReferenceId) -> Result<bool, LookupError> {
        self.world
            .actor_type_word(actor)
            .map(|kind| kind == crate::human_actor::ACTOR_CAR)
            .map_err(|error| match error {
                crate::actor_world::ActorWorldError::StaleActor(id) => LookupError::StaleActor(id),
                other => LookupError::Backend(format!("{other:?}")),
            })
    }
    fn is_car_usable(&self, actor: ActorReferenceId) -> Result<Option<bool>, LookupError> {
        self.world
            .is_car_usable(actor)
            .map_err(|error| LookupError::Backend(format!("{error:?}")))
    }
    fn set_car_break_motor(
        &mut self,
        actor: ActorReferenceId,
        on: bool,
    ) -> Result<bool, LookupError> {
        self.world
            .set_car_break_motor(actor, on)
            .map_err(|error| LookupError::Backend(format!("{error:?}")))
    }
    fn force_stop_car(&mut self, actor: ActorReferenceId) -> Result<bool, LookupError> {
        self.world
            .force_stop_car(actor)
            .map_err(|error| LookupError::Backend(format!("{error:?}")))
    }
    fn set_door_locked(
        &mut self,
        actor: ActorReferenceId,
        locked: bool,
    ) -> Result<(), LookupError> {
        match self.world.set_door_locked(actor, locked) {
            Ok(()) | Err(crate::actor_world::ActorWorldError::NotDoor) => Ok(()),
            Err(error) => Err(LookupError::Backend(format!("{error:?}"))),
        }
    }
    fn set_actor_placement(
        &mut self,
        actor: ActorReferenceId,
        target_frame: FrameReferenceId,
    ) -> Result<(), LookupError> {
        let Some(actor_frame) = self.world.lookup_actor_frame(actor)? else {
            return Ok(());
        };
        let target_key = FrameKey(target_frame.identity());
        let actor_key = FrameKey(actor_frame.identity());
        if self.arena.lookup_reference(target_key) != target_frame
            || self.arena.lookup_reference(actor_key) != actor_frame
        {
            return Ok(());
        }
        if let Ok(pos) = self.arena.frame_world_position(target_key) {
            if pos.iter().all(|v| v.is_finite()) {
                let _ = self.arena.set_frame_position(actor_key, pos);
            }
        }
        if let Ok(dir) = self.arena.frame_world_direction(target_key) {
            let len_sq = dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2];
            if dir.iter().all(|v| v.is_finite()) && len_sq > 1e-10 {
                let _ = self.arena.set_frame_direction(actor_key, dir, 0.0);
                if let Ok(human) = self.world.human_mut(actor) {
                    human.set_dir(dir);
                }
            }
        }
        let _ = self.arena.update_frame(actor_key);
        Ok(())
    }
    fn entity_ai_state(&self, actor: ActorReferenceId) -> Result<Option<u32>, LookupError> {
        self.world
            .entity_ai_state(actor)
            .map_err(|error| LookupError::Backend(format!("{error:?}")))
    }
    fn link_frame_to(
        &mut self,
        child: FrameReferenceId,
        parent: Option<FrameReferenceId>,
    ) -> Result<(), LookupError> {
        // mafia-re 2a0d9f5 game/mission/C_program.cpp:3438-3451.
        // LinkTo keeps the world matrix. Only the no-parent form then
        // assigns a sector by world position. The graph rejects cycles.
        let frame_error = |why| LookupError::Backend(format!("FRM_LINKTO: {why}"));
        let link_error = |error| LookupError::Backend(format!("FRM_LINKTO: {error:?}"));
        let child_key =
            crate::actor_world::live_frame_key(self.arena, child).map_err(frame_error)?;
        let parent_key = match parent {
            Some(p) => crate::actor_world::live_frame_key(self.arena, p).map_err(frame_error)?,
            None => self
                .arena
                .scene_primary_sector(self.active_scene()?.key)
                .map_err(link_error)?
                .frame(),
        };
        self.arena
            .link_frame(
                child_key,
                Some(parent_key),
                crate::frame_transform::I3DLINK_UPDMATRIX,
            )
            .map_err(link_error)?;
        if parent.is_none() {
            let scene = self.active_scene()?.key;
            self.arena
                .scene_set_frame_sector(scene, child_key)
                .map_err(link_error)?;
        }
        Ok(())
    }
    fn stop_model_anim(&mut self, frame: FrameReferenceId) -> Result<(), LookupError> {
        let key = crate::actor_world::live_frame_key(self.arena, frame)
            .map_err(|why| LookupError::Backend(format!("MODEL_STOPANIM: {why}")))?;
        if self
            .arena
            .state(key)
            .map_err(|error| LookupError::Backend(format!("MODEL_STOPANIM: {error:?}")))?
            .kind
            == crate::frame_transform::FrameKind::Model
        {
            self.arena
                .stop_original_model_animation(crate::model_loading::ModelKey(key), 0)
                .map_err(|error| LookupError::Backend(format!("MODEL_STOPANIM: {error:?}")))?;
        }
        Ok(())
    }
}
impl<D: MissionProgramDiagnostic> RuntimeLookupWorld for MissionLookupWorld<'_, D> {
    fn show_mission_failure(&mut self, text_id: i32) -> Result<(), String> {
        let Some(ScriptProgress::Session(owners)) =
            self.freeride_traffic.as_mut().map(|t| &mut t.progress)
        else {
            return Err("mission failure menu owner unavailable".into());
        };
        owners.menus.game_failed(text_id)
    }

    fn script_gun_shop(
        &mut self,
        call: &crate::original_program::ScriptGunShopCall,
    ) -> Result<crate::original_program::GunShopStatus, RuntimeError> {
        let Some(ScriptProgress::Session(owners)) =
            self.freeride_traffic.as_mut().map(|t| &mut t.progress)
        else {
            return Err(RuntimeError::Domain("mission gun shop owner unavailable"));
        };
        owners.menus.gun_shop(
            self.world,
            self.inventory_definitions
                .map(|defs| defs as &dyn crate::script_lookup::ScriptItemDefinitions),
            call,
        )
    }

    fn script_garage(
        &mut self,
        command: crate::original_program::ScriptGarageCommand,
    ) -> Result<crate::original_program::ScriptGarageResult, RuntimeError> {
        let Some(ScriptProgress::Session(garage)) =
            self.freeride_traffic.as_mut().map(|t| &mut t.progress)
        else {
            return Err(RuntimeError::Domain("mission garage owner unavailable"));
        };
        garage.execute(self.world, self.arena, *self.scene, command)
    }

    fn scene_object_owners(
        &mut self,
    ) -> Result<crate::original_program::ScriptObjectWorld<'_>, String> {
        let lists = match self
            .freeride_traffic
            .as_mut()
            .map(|traffic| &mut traffic.progress)
        {
            Some(ScriptProgress::Session(garage)) => Some(&mut *garage.lists),
            _ => None,
        };
        Ok(crate::original_program::ScriptObjectWorld {
            view: crate::original_program::ScriptPresentationWorld {
                actors: self.world,
                arena: self.arena,
                scene: *self.scene,
            },
            lists,
            factory: None,
        })
    }

    fn presentation_owners(
        &mut self,
    ) -> Result<crate::original_program::ScriptPresentationWorld<'_>, String> {
        Ok(crate::original_program::ScriptPresentationWorld {
            actors: self.world,
            arena: self.arena,
            scene: *self.scene,
        })
    }

    fn mission_actor_owners(&mut self) -> Result<(&mut ActorWorld, &mut ModelArena), String> {
        Ok((self.world, self.arena))
    }
    fn freeride_traffic_setup(&mut self) -> Result<(), RuntimeError> {
        let traffic = self.freeride_traffic.as_mut().ok_or(RuntimeError::Domain(
            "freeride traffic setup owner unavailable",
        ))?;
        let (profile, steal_cars) = match &mut traffic.progress {
            ScriptProgress::Traffic {
                profile,
                steal_cars,
            } => (*profile, &mut **steal_cars),
            ScriptProgress::Session(garage) => {
                (garage.profile.as_deref(), &mut garage.progress.steal_cars)
            }
        };
        let profile =
            profile.ok_or(RuntimeError::Domain("freeride traffic profile unavailable"))?;
        profile.freeride_setup_from_script(
            traffic.selection,
            self.world.traffic_tuning_mut(),
            traffic.ratios,
            steal_cars,
        );
        Ok(())
    }
    fn set_traffic_sector_sound(&mut self, name: &[u8]) -> Result<(), RuntimeError> {
        let primary = self.active_scene().map_err(RuntimeError::Lookup)?.sectors[0].frame();
        let sector = crate::frame_lookup::find_primary_sector_by_name(
            self.arena,
            primary,
            name,
            self.locales.ls3df_default_c_locale,
        )
        .map_err(|error| RuntimeError::Lookup(error.into()))?;
        if let Some(sector) = sector {
            self.vehicle_sectors
                .as_deref_mut()
                .ok_or(RuntimeError::Domain(
                    "vehicle sound sector owner unavailable",
                ))?
                .add_sector_for_sounds(sector);
        }
        Ok(())
    }
    fn find_near_actor(
        &mut self,
        source: ActorReferenceId,
        actor_type: i32,
        exclude: Option<ActorReferenceId>,
    ) -> Result<Option<ActorReferenceId>, RuntimeError> {
        const CUTSCENE_RECORDED: u32 = crate::car_actor_methods::ACTF_CUTSCENE_RECORDED as u32;
        let Some(src_pos) = resolve_lookup_actor_pos(self.world, self.arena, source) else {
            return Ok(None);
        };
        let mut best: Option<(ActorReferenceId, f32)> = None;
        for candidate in self.world.owned_actor_references() {
            if candidate == source || exclude == Some(candidate) {
                continue;
            }
            if self.world.phase(candidate) != Ok(ActorPhase::Ready) {
                continue;
            }
            let Ok(base) = self.world.state(candidate) else {
                continue;
            };
            if base.get_dead()
                || base.actor_type() as i32 != actor_type
                || (base.act_flags() & CUTSCENE_RECORDED) != 0
            {
                continue;
            }
            let Some(pos) = resolve_lookup_actor_pos(self.world, self.arena, candidate) else {
                continue;
            };
            let dx = pos[0] - src_pos[0];
            let dy = pos[1] - src_pos[1];
            let dz = pos[2] - src_pos[2];
            let dist_sq = dx * dx + dy * dy + dz * dz;
            if dist_sq.is_finite() && best.is_none_or(|(_, best_sq)| dist_sq < best_sq) {
                best = Some((candidate, dist_sq));
            }
        }
        Ok(best.map(|(actor, _)| actor))
    }
    fn enemy_can_see(
        &mut self,
        observer: ActorReferenceId,
        target: ActorReferenceId,
        max_dist: f32,
        fov_cos: f32,
        collision: Option<&crate::game_collision::GameCollision>,
    ) -> Result<bool, RuntimeError> {
        use crate::human_actor::{ACTOR_ENTITY, ACTOR_PLAYER};
        // Retail `jp_ai_entity.cpp:614-631,11484-11570` body sample bones and weights
        // summing to +1.0 so `seen = (1.0 + visible_weight_sum) * dot` spans `[0.0, 2.0]`.
        const WATCH_BONES: [(&[u8], f32, [f32; 3]); 6] = [
            (b"Back2", 0.50, [0.0, 1.15, 0.0]),
            (b"L_shin", 0.15, [-0.15, 0.45, 0.0]),
            (b"R_shin", 0.15, [0.15, 0.45, 0.0]),
            (b"Neck", 0.10, [0.0, 1.55, 0.0]),
            (b"L_elbow", 0.05, [-0.30, 1.15, 0.0]),
            (b"R_elbow", 0.05, [0.30, 1.15, 0.0]),
        ];

        if observer == target || !max_dist.is_finite() || max_dist <= 0.0 || !fov_cos.is_finite() {
            return Ok(false);
        }
        let Ok(obs_state) = self.world.state(observer) else {
            return Ok(false);
        };
        let Ok(tgt_state) = self.world.state(target) else {
            return Ok(false);
        };
        if obs_state.get_dead() || tgt_state.get_dead() {
            return Ok(false);
        }
        let tgt_type = tgt_state.actor_type();
        let obs_frame = obs_state
            .frame_id()
            .and_then(|f| crate::actor_world::live_frame_key(self.arena, f).ok());
        let tgt_frame = tgt_state
            .frame_id()
            .and_then(|f| crate::actor_world::live_frame_key(self.arena, f).ok());
        let Some(obs_pos) = resolve_lookup_actor_pos(self.world, self.arena, observer) else {
            return Ok(false);
        };
        let Some(tgt_pos) = resolve_lookup_actor_pos(self.world, self.arena, target) else {
            return Ok(false);
        };
        let Some(obs_fwd) = resolve_lookup_actor_dir(self.world, self.arena, observer) else {
            return Ok(false);
        };
        let eye = obs_frame
            .and_then(|root| find_lookup_child_frame_named(self.arena, root, b"Neck"))
            .and_then(|neck| self.arena.frame_world_position(neck).ok())
            .filter(|p| p.iter().all(|v| v.is_finite()))
            .unwrap_or([obs_pos[0], obs_pos[1] + 1.55, obs_pos[2]]);
        let watcher_car = self.world.human(observer).ok().and_then(|h| h.car());
        let target_car = self.world.human(target).ok().and_then(|h| h.car());

        if matches!(tgt_type, ACTOR_PLAYER | ACTOR_ENTITY) {
            let to_body = [
                tgt_pos[0] - obs_pos[0],
                tgt_pos[1] - obs_pos[1],
                tgt_pos[2] - obs_pos[2],
            ];
            let dist_sq =
                to_body[0] * to_body[0] + to_body[1] * to_body[1] + to_body[2] * to_body[2];
            if !dist_sq.is_finite() || dist_sq > max_dist * max_dist {
                return Ok(false);
            }
            if dist_sq < 1e-8 {
                return Ok(2.0 >= fov_cos);
            }
            let dist = dist_sq.sqrt();
            let inv = (dist + 1e-4).recip();
            let dot = obs_fwd[0] * to_body[0] * inv
                + obs_fwd[1] * to_body[1] * inv
                + obs_fwd[2] * to_body[2] * inv;
            if !dot.is_finite() {
                return Ok(false);
            }
            let max_possible_seen = if dot >= 0.0 { 2.0 * dot } else { dot };
            if max_possible_seen < fov_cos {
                return Ok(false);
            }
            let mut visible_weight_sum = 0.0f32;
            for &(bone_name, weight, fallback_offset) in &WATCH_BONES {
                let sample_pt = tgt_frame
                    .and_then(|root| find_lookup_child_frame_named(self.arena, root, bone_name))
                    .and_then(|bone| self.arena.frame_world_position(bone).ok())
                    .filter(|p| p.iter().all(|v| v.is_finite()))
                    .unwrap_or([
                        tgt_pos[0] + fallback_offset[0],
                        tgt_pos[1] + fallback_offset[1],
                        tgt_pos[2] + fallback_offset[2],
                    ]);
                let ray_delta = [
                    sample_pt[0] - eye[0],
                    sample_pt[1] - eye[1],
                    sample_pt[2] - eye[2],
                ];
                let occluded = match collision {
                    Some(coll) => watch_ray_occluded(
                        self.world,
                        self.arena,
                        coll,
                        eye,
                        ray_delta,
                        observer,
                        target,
                        watcher_car,
                        target_car,
                    ),
                    None => false,
                };
                if !occluded {
                    visible_weight_sum += weight;
                }
            }
            if visible_weight_sum <= 0.0 {
                return Ok(false);
            }
            let seen = (1.0 + visible_weight_sum) * dot;
            return Ok(seen.is_finite() && seen >= fov_cos);
        }

        let tgt_y_off = if tgt_type == crate::human_actor::ACTOR_HUMAN {
            1.55
        } else {
            0.85
        };
        let tgt_point = [tgt_pos[0], tgt_pos[1] + tgt_y_off, tgt_pos[2]];
        let delta = [
            tgt_point[0] - eye[0],
            tgt_point[1] - eye[1],
            tgt_point[2] - eye[2],
        ];
        let dist_sq = delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2];
        if !dist_sq.is_finite() || dist_sq > max_dist * max_dist {
            return Ok(false);
        }
        if dist_sq < 1e-8 {
            return Ok(1.0 >= fov_cos);
        }
        let inv_dist = dist_sq.sqrt().recip();
        let to_target = [
            delta[0] * inv_dist,
            delta[1] * inv_dist,
            delta[2] * inv_dist,
        ];
        let dot = obs_fwd[0] * to_target[0] + obs_fwd[1] * to_target[1] + obs_fwd[2] * to_target[2];
        if !dot.is_finite() || dot < fov_cos {
            return Ok(false);
        }
        if let Some(collision) = collision {
            if watch_ray_occluded(
                self.world,
                self.arena,
                collision,
                eye,
                delta,
                observer,
                target,
                watcher_car,
                target_car,
            ) {
                return Ok(false);
            }
        }
        Ok(true)
    }
    fn airplane_is_destroyed(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<Option<bool>, RuntimeError> {
        const ACTOR_AIRPLANE: u32 = crate::airplane_actor::AIRPLANE_ACTOR_TYPE as u32;
        let error = |e| match e {
            crate::actor_world::ActorWorldError::StaleActor(id) => {
                RuntimeError::Lookup(LookupError::StaleActor(id))
            }
            other => RuntimeError::Effect(format!("AIRPLANE_ISDESTROYED: {other:?}")),
        };
        if self.world.actor_type_word(actor).map_err(error)? != ACTOR_AIRPLANE {
            return Ok(None);
        }
        let bridge_destroyed = self
            .m62_bridge
            .as_ref()
            .and_then(|b| {
                b.borrow()
                    .airplanes_destroyed
                    .get(&actor.identity())
                    .copied()
            })
            .unwrap_or(false);
        let derived_destroyed = self
            .world
            .airplane(actor)
            .is_ok_and(|plane| plane.is_destroyed());
        let dead = self.world.actor_dead(actor).unwrap_or(false);
        Ok(Some(bridge_destroyed || derived_destroyed || dead))
    }

    fn wagon_last_node(&mut self, actor: ActorReferenceId) -> Result<Option<i32>, RuntimeError> {
        const ACTOR_WAGON: u32 = 30;
        let error = |e| match e {
            crate::actor_world::ActorWorldError::StaleActor(id) => {
                RuntimeError::Lookup(LookupError::StaleActor(id))
            }
            other => RuntimeError::Effect(format!("WAGON_GETLASTNODE: {other:?}")),
        };
        if self.world.actor_type_word(actor).map_err(error)? != ACTOR_WAGON {
            return Ok(None);
        }
        let last_node = self
            .m62_bridge
            .as_ref()
            .and_then(|b| b.borrow().wagons_last_node.get(&actor.identity()).copied())
            .or_else(|| {
                self.world
                    .wagon(actor)
                    .ok()
                    .and_then(|w| w.back_nodes.last().copied().map(|n| n as i32))
            })
            .unwrap_or(-1);
        Ok(Some(last_node))
    }

    fn car_in_water(&mut self, actor: ActorReferenceId) -> Result<Option<bool>, RuntimeError> {
        let error = |e| match e {
            crate::actor_world::ActorWorldError::StaleActor(id) => {
                RuntimeError::Lookup(LookupError::StaleActor(id))
            }
            other => RuntimeError::Effect(format!("CAR_INWATER: {other:?}")),
        };
        if self.world.actor_type_word(actor).map_err(error)? != crate::human_actor::ACTOR_CAR {
            return Ok(None);
        }
        if let Some(bridge) = self.m62_bridge.as_ref() {
            let guard = bridge.borrow();
            if guard.cars_over_water_material.contains(&actor.identity()) {
                return Ok(Some(true));
            }
            if let Some(water_y) = guard.detected_water_plane_y {
                if let Some(pos) = resolve_lookup_actor_pos(self.world, self.arena, actor) {
                    if pos[1].is_finite() && water_y.is_finite() && pos[1] < water_y - 0.1 {
                        return Ok(Some(true));
                    }
                }
            }
        }
        Ok(Some(false))
    }

    fn actor_duplicate(
        &mut self,
        source: ActorReferenceId,
        plain_actor: bool,
    ) -> Result<Option<ActorReferenceId>, RuntimeError> {
        if self.world.phase(source) != Ok(ActorPhase::Ready) {
            return Ok(None);
        }
        let source_name = self
            .world
            .lookup_actor_frame(source)
            .ok()
            .flatten()
            .and_then(|f| crate::actor_world::live_frame_key(self.arena, f).ok())
            .and_then(|k| self.arena.frame_name_or_empty(k).ok())
            .map(|raw| {
                let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
                String::from_utf8_lossy(&raw[..end]).into_owned()
            })
            .unwrap_or_default();

        let mut resolved = None;
        if !source_name.is_empty() {
            let dup_name = format!("{source_name}D");
            for candidate in self.world.owned_actor_references() {
                if candidate == source || self.world.phase(candidate) != Ok(ActorPhase::Ready) {
                    continue;
                }
                if self
                    .m62_bridge
                    .as_ref()
                    .is_some_and(|b| b.borrow().deleted_actors.contains(&candidate.identity()))
                {
                    continue;
                }
                if self.world.actor_dead(candidate).unwrap_or(false) {
                    continue;
                }
                let Some(f) = self.world.lookup_actor_frame(candidate).ok().flatten() else {
                    continue;
                };
                let Ok(k) = crate::actor_world::live_frame_key(self.arena, f) else {
                    continue;
                };
                let Ok(raw) = self.arena.frame_name_or_empty(k) else {
                    continue;
                };
                let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
                if raw[..end].eq_ignore_ascii_case(dup_name.as_bytes()) {
                    resolved = Some(candidate);
                    break;
                }
            }
        }
        let Some(dup_handle) = resolved else {
            return Ok(None);
        };
        if let Some(bridge) = self.m62_bridge.as_ref() {
            bridge
                .borrow_mut()
                .duplicated_actors
                .push((source, dup_handle, plain_actor));
        }
        Ok(Some(dup_handle))
    }

    fn human_have_box(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<Option<Option<i32>>, RuntimeError> {
        use crate::human_actor::{ACTOR_ENTITY, ACTOR_PLAYER};
        let error = |e| match e {
            crate::actor_world::ActorWorldError::StaleActor(id) => {
                RuntimeError::Lookup(LookupError::StaleActor(id))
            }
            other => RuntimeError::Effect(format!("HUMAN_HAVEBOX: {other:?}")),
        };
        if !matches!(
            self.world.actor_type_word(actor).map_err(error)?,
            ACTOR_PLAYER | ACTOR_ENTITY
        ) {
            return Ok(None);
        }
        if let Some(bridge) = self.m62_bridge.as_ref() {
            if let Some(&override_box) = bridge.borrow().entity_carried_boxes.get(&actor.identity())
            {
                return Ok(Some(override_box));
            }
        }
        let human = self.world.human(actor).map_err(error)?;
        if human.carried_box().is_present() {
            Ok(Some(Some(human.runtime.box_index)))
        } else {
            Ok(Some(None))
        }
    }

    fn set_remote_register(
        &mut self,
        target: ActorReferenceId,
        remote_reg: i32,
        value: crate::original_program::RemoteRegisterValue,
    ) -> Result<bool, String> {
        let Ok(base) = self.world.state(target) else {
            return Ok(true);
        };
        let kind = match base.vtable {
            crate::actor_world::ActorVtable::Entity => ActorProgramKind::Entity,
            crate::actor_world::ActorVtable::Detector => ActorProgramKind::Detector,
            _ => return Ok(true),
        };
        match self
            .world
            .with_program_dispatch_lease(target, kind, |_, program| {
                crate::mission_load_session::mission_script_tick::m62_setpieces::apply_remote_register_to_program(
                    program,
                    remote_reg,
                    value,
                )
            }) {
            Ok(applied) => Ok(applied),
            Err(_) => Ok(false),
        }
    }

    fn ctrl_read(&mut self, control_id: i32, pressed: bool) -> Result<f32, RuntimeError> {
        let Some(bridge) = self.m62_bridge.as_ref() else {
            return Ok(0.0);
        };
        let guard = bridge.borrow();
        let now =
            crate::mission_load_session::mission_script_tick::m62_setpieces::read_control_value(
                &guard.current_input,
                control_id,
            );
        if !pressed {
            return Ok(now);
        }
        let prev =
            crate::mission_load_session::mission_script_tick::m62_setpieces::read_control_value(
                &guard.prev_input,
                control_id,
            );
        Ok(if now > 0.5 && prev <= 0.5 { now } else { 0.0 })
    }

    fn frame_is_telephone(&mut self, frame: FrameReferenceId) -> Result<bool, RuntimeError> {
        if let Some(bridge) = self.m62_bridge.as_ref() {
            if bridge.borrow().telephone_frames.contains(&frame.identity()) {
                return Ok(true);
            }
        }
        let Ok(mut cursor) = crate::actor_world::live_frame_key(self.arena, frame) else {
            return Ok(false);
        };
        for _ in 0..4 {
            if let Ok(name) = self.arena.frame_name_or_empty(cursor) {
                if crate::mission_load_session::mission_script_tick::m62_setpieces::frame_name_is_telephone(
                    name,
                ) {
                    return Ok(true);
                }
            }
            let Some(parent) = self.arena.links(cursor).ok().and_then(|l| l.parent) else {
                break;
            };
            cursor = parent;
        }
        Ok(false)
    }

    fn pumper_can_work(&mut self, pumper_id: u32) -> Result<i32, RuntimeError> {
        for actor in self.world.owned_actor_references() {
            if self.world.phase(actor) != Ok(ActorPhase::Ready) {
                continue;
            }
            let Ok(pumper) = self.world.pumper(actor) else {
                continue;
            };
            if pumper.id < 0 || pumper.id as u32 != pumper_id {
                continue;
            }
            let dead = self.world.actor_dead(actor).unwrap_or(false);
            let deleted = self
                .m62_bridge
                .as_ref()
                .is_some_and(|b| b.borrow().deleted_actors.contains(&actor.identity()));
            if dead
                || deleted
                || pumper.state == crate::pumper_actor::PUMPER_STATE_PANIC
                || pumper.pumping
                || pumper.car.is_some()
            {
                return Ok(0);
            }
            return Ok(1);
        }
        Ok(-1)
    }

    fn car_box_count(
        &mut self,
        car: ActorReferenceId,
        group_id: i32,
    ) -> Result<Option<i32>, RuntimeError> {
        let error = |e| match e {
            crate::actor_world::ActorWorldError::StaleActor(id) => {
                RuntimeError::Lookup(LookupError::StaleActor(id))
            }
            other => RuntimeError::Effect(format!("POCZKURVENYCHBEDENCAR: {other:?}")),
        };
        if self.world.actor_type_word(car).map_err(error)? != crate::human_actor::ACTOR_CAR {
            return Ok(None);
        }
        let mut count = 0i32;
        if let Some(car_frame_ref) = self.world.lookup_actor_frame(car).ok().flatten() {
            if let Ok(car_key) = crate::actor_world::live_frame_key(self.arena, car_frame_ref) {
                for (&box_key, placed) in &self.world.placed_boxes {
                    if !placed.on || (group_id >= 0 && placed.id != group_id) {
                        continue;
                    }
                    let Ok(mut cur) =
                        crate::actor_world::live_frame_key(self.arena, box_key.frame())
                    else {
                        continue;
                    };
                    for _ in 0..16 {
                        if cur == car_key {
                            count = count.saturating_add(1);
                            break;
                        }
                        let Some(p) = self.arena.links(cur).ok().and_then(|l| l.parent) else {
                            break;
                        };
                        cur = p;
                    }
                }
            }
        }
        if let Some(bridge) = self.m62_bridge.as_ref() {
            let guard = bridge.borrow();
            if group_id < 0 {
                for (&(cid, _), &n) in &guard.car_box_counts {
                    if cid == car.identity() {
                        count = count.saturating_add(n);
                    }
                }
            } else if let Some(&n) = guard.car_box_counts.get(&(car.identity(), group_id)) {
                count = count.saturating_add(n);
            }
        }
        Ok(Some(count))
    }

    fn is_valid_taxi_passenger(&mut self) -> Result<bool, RuntimeError> {
        let Some(bridge) = self.m62_bridge.as_ref() else {
            return Ok(false);
        };
        let guard = bridge.borrow();
        if !guard.taxi_driver_enabled {
            return Ok(false);
        }
        if guard.has_taxi_passenger_candidate {
            return Ok(true);
        }
        for actor in self.world.owned_actor_references() {
            if self.world.phase(actor) != Ok(ActorPhase::Ready) {
                continue;
            }
            if guard.deleted_actors.contains(&actor.identity()) {
                continue;
            }
            let Ok(base) = self.world.state(actor) else {
                continue;
            };
            if !base.get_dead()
                && matches!(
                    base.actor_type(),
                    crate::human_actor::ACTOR_ENTITY | crate::human_actor::ACTOR_HUMAN
                )
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn sound_volume(&self, frame: FrameReferenceId) -> Option<f32> {
        crate::mission_load_session::mission_script_tick::presentation::sound_get_volume(
            self.arena, frame,
        )
    }

    fn car_table_line(&self, car: ActorReferenceId) -> Option<u32> {
        use crate::actor_world::ActorVtable;
        let base = self.world.state(car).ok()?;
        if !matches!(base.vtable, ActorVtable::Car | ActorVtable::CarEx) {
            return None;
        }
        let car_state = self.world.car(car).ok()?;
        let model_name = car_state.model_name().unwrap_or(b"");
        let idx = match self.car_database {
            Some(db) => db.get_idx_by_model(model_name),
            None => crate::car_database::CarDatabase::default().get_idx_by_model(model_name),
        };
        Some(idx)
    }

    fn enemy_hostile_state(&self, actor: ActorReferenceId) -> Option<bool> {
        let base = self.world.state(actor).ok()?;
        if base.vtable != crate::actor_world::ActorVtable::Entity {
            return None;
        }
        let entity = self.world.entity(actor).ok()?;
        Some(
            entity
                .game_init_state()
                .action_manager
                .is_normal_fight_watching(),
        )
    }

    fn runtime_message_beep(
        &mut self,
        fields: RuntimeView<'_>,
        owner: &mut Option<ActorReferenceId>,
        argument: i32,
    ) -> Result<(), LookupError> {
        self.diagnostic
            .message_beep(self.world, self.arena, fields, owner, self.scene, argument)
    }
}

struct WatchDynamicResolver<'a> {
    world: &'a ActorWorld,
    arena: &'a mut ModelArena,
}

impl crate::game_collision::DynamicCollisionResolver for WatchDynamicResolver<'_> {
    type Error = String;

    fn dynamic_object(
        &self,
        key: crate::game_collision::DynamicCollisionKey,
    ) -> Result<Option<&crate::game_collision::DynamicCollisionObject>, String> {
        Ok(self.world.resolve_dynamic_collision_object(key))
    }

    fn resolve_matrix(
        &mut self,
        matrix: crate::game_collision::DynamicCollisionMatrix,
    ) -> Result<[f32; 16], String> {
        self.world
            .resolve_dynamic_collision_matrix(self.arena, matrix)
    }
}

fn find_lookup_child_frame_named(
    arena: &ModelArena,
    root: FrameKey,
    target_name: &[u8],
) -> Option<FrameKey> {
    let mut stack = Vec::new();
    if let Ok(links) = arena.links(root) {
        let mut child = links.child;
        while let Some(c) = child {
            stack.push(c);
            child = arena.links(c).ok().and_then(|l| l.next);
        }
    }
    let mut visited = 0usize;
    while let Some(key) = stack.pop() {
        if visited >= crate::frame_lookup::MAX_LOOKUP_VISITS {
            break;
        }
        visited += 1;
        if let Ok(raw) = arena.frame_name_or_empty(key) {
            let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
            let name = &raw[..end];
            let leaf = match name.iter().rposition(|&b| b == b'.') {
                Some(dot) => &name[dot + 1..],
                None => name,
            };
            if name.eq_ignore_ascii_case(target_name) || leaf.eq_ignore_ascii_case(target_name) {
                return Some(key);
            }
        }
        if let Ok(links) = arena.links(key) {
            let mut child = links.child;
            while let Some(c) = child {
                stack.push(c);
                child = arena.links(c).ok().and_then(|l| l.next);
            }
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn watch_ray_occluded(
    world: &ActorWorld,
    arena: &mut ModelArena,
    collision: &crate::game_collision::GameCollision,
    origin: [f32; 3],
    delta: [f32; 3],
    observer: ActorReferenceId,
    target: ActorReferenceId,
    watcher_car: Option<ActorReferenceId>,
    target_car: Option<ActorReferenceId>,
) -> bool {
    const ACTOR_DOOR: u32 = crate::door_actor::ACTOR_DOOR;
    const ACTOR_CAR: u32 = crate::human_actor::ACTOR_CAR;
    const ACTOR_RAILWAY: u32 = crate::ai_entity_core::ACTOR_RAILWAY;

    let request = crate::collision_query::CollisionLineRequest {
        origin,
        delta,
        selector: -1,
        reject_mask: crate::collision_queries::COLF2_SEE_THROUGH,
    };
    let mut outputs = crate::collision_query::CollisionLineOutputs::default();
    let mut traversal = crate::collision_query::CollisionTraversalState::default();
    let mut no_dyn = crate::game_collision::NoDynamicCollisionResolver;
    if let Ok(Some(hit)) =
        collision.test_line_v(&request, &mut outputs, &mut traversal, &mut no_dyn)
    {
        if hit.fraction < 0.999 {
            return true;
        }
    }

    if collision.dynamic_grid().is_some() {
        let dyn_req = crate::collision_query::CollisionLineRequest {
            origin,
            delta,
            selector: crate::collision_queries::COLLHF_DISABLED as i32,
            reject_mask: crate::collision_queries::COLF2_SEE_THROUGH,
        };
        if let Ok((mut dyn_query, _)) = crate::collision_query::prepare_line_query(&dyn_req) {
            let mut resolver = WatchDynamicResolver { world, arena };
            if let Ok(Some(_)) = collision.line_in_dynamics_filtered(
                crate::collision_queries::COLLHF_DISABLED,
                &mut dyn_query,
                &mut resolver,
                |key| {
                    let crate::game_collision::DynamicCollisionKey::Actor { actor, .. } = key
                    else {
                        return false;
                    };
                    if actor == observer
                        || actor == target
                        || watcher_car == Some(actor)
                        || target_car == Some(actor)
                    {
                        return false;
                    }
                    let Ok(st) = world.state(actor) else {
                        return false;
                    };
                    if st.get_dead() {
                        return false;
                    }
                    if !matches!(st.actor_type(), ACTOR_DOOR | ACTOR_CAR | ACTOR_RAILWAY) {
                        return false;
                    }
                    world.resolve_dynamic_collision_object(key).is_some()
                },
            ) {
                if dyn_query.best_fraction < 0.999 {
                    return true;
                }
            }
        }
    }

    false
}

fn resolve_lookup_actor_pos(
    world: &ActorWorld,
    arena: &mut ModelArena,
    actor: ActorReferenceId,
) -> Option<[f32; 3]> {
    let base = world.state(actor).ok()?;
    if let Some(frame) = base.frame_id() {
        if let Ok(key) = crate::actor_world::live_frame_key(arena, frame) {
            if let Ok(pos) = arena.frame_world_position(key) {
                if pos.iter().all(|v| v.is_finite()) {
                    return Some(pos);
                }
            }
        }
    }
    let pos = base.pos();
    pos.iter().all(|v| v.is_finite()).then_some(pos)
}

fn resolve_lookup_actor_dir(
    world: &ActorWorld,
    arena: &mut ModelArena,
    actor: ActorReferenceId,
) -> Option<[f32; 3]> {
    let normalize = |d: [f32; 3]| -> Option<[f32; 3]> {
        if !d.iter().all(|v| v.is_finite()) {
            return None;
        }
        let len_sq = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
        if !len_sq.is_finite() || len_sq <= 1e-8 {
            return None;
        }
        let inv = len_sq.sqrt().recip();
        Some([d[0] * inv, d[1] * inv, d[2] * inv])
    };
    let base = world.state(actor).ok()?;
    if let Some(frame) = base.frame_id() {
        if let Ok(key) = crate::actor_world::live_frame_key(arena, frame) {
            if let Ok(dir) = arena.frame_world_direction(key) {
                if let Some(unit) = normalize(dir) {
                    return Some(unit);
                }
            }
        }
    }
    if let Some(unit) = normalize(base.dir()) {
        return Some(unit);
    }
    world
        .human(actor)
        .ok()
        .and_then(|human| normalize(human.dir()))
}

/// One entity init/tick pass failed at actor admission or runtime dispatch.
/// The host lease restores the program before reporting while its borrowed
/// ActorWorld is preserved; it never resets interrupted runtime admission.
#[derive(Debug, PartialEq, Eq)]
pub enum EntityTickError {
    Actor(ActorReferenceId),
    Runtime(RuntimeError),
}

/// One detector init/tick pass failed at actor admission or runtime dispatch.
/// The host lease preserves the same owner and interruption contract. This
/// mirrors [`EntityTickError`] for the detector transport, covering both the
/// GameInit-prefix compile pass and the C_detector::Process tick.
#[derive(Debug, PartialEq, Eq)]
pub enum DetectorTickError {
    Actor(ActorReferenceId),
    Runtime(RuntimeError),
}

impl MissionContentOwner {
    /// Run one already-initialized source-owned program by index against the
    /// live world through the caller's context. Program owners ride the
    /// existing Init-time assignment; scheduling state stays with the caller.
    pub(crate) fn program_mut(&mut self, index: usize) -> Option<&mut CProgram> {
        self.programs.get_mut(index)
    }

    pub fn process_program_in_world<B: RuntimeBackend, D: MissionProgramDiagnostic>(
        &mut self,
        index: usize,
        delta: i32,
        budget: &mut DispatchBudget,
        context: &mut MissionProgramWorldContext<'_, B, D>,
    ) -> Result<(), MissionGlobalProgramError> {
        self.available()
            .map_err(MissionGlobalProgramError::SourceUnavailable)?;
        if self.pending_program.is_some() {
            return Err(MissionGlobalProgramError::PendingSource);
        }
        let program = self
            .programs
            .get_mut(index)
            .ok_or(MissionGlobalProgramError::MissingCurrentProgram(index))?;
        let (effects, mut live, _) = context.split_world(&mut self.actors.world);
        program
            .call_owned_process(
                delta,
                budget,
                &mut LookupRuntimeBackend::new(effects, &mut live)
                    .with_actor_factory(Some(&mut self.memory)),
            )
            .map_err(MissionGlobalProgramError::Runtime)
    }
    pub fn global_program_run_in_world<B, D, G>(
        &mut self,
        name: &[u8],
        game: &mut G,
        budget: &mut DispatchBudget,
        context: &mut MissionProgramWorldContext<'_, B, D>,
    ) -> Result<NamedGlobalProgramOutcome, NamedGlobalProgramError>
    where
        B: RuntimeBackend,
        D: MissionProgramDiagnostic,
        G: GameGlobalProgramWorldRunner<B, D>,
    {
        let resume = context
            .script_menu()
            .map(|menus| menus.resume_global(name))
            .transpose()?
            .flatten();
        let (mut index, mut callers) = if let Some(resume) = resume {
            self.available()
                .map_err(NamedGlobalProgramError::SourceUnavailable)?;
            // Like a global return, match by invocation identity if the
            // collection changed order while the menu owned control.
            let waiting = |p: &CProgram| p.script_menu_ticket() == Some(&resume.ticket);
            let index = if self.programs.get(resume.index).is_some_and(waiting) {
                resume.index
            } else {
                self.programs
                    .iter()
                    .position(waiting)
                    .ok_or(NamedGlobalProgramError::SuspendedCallerUnavailable)?
            };
            (index, resume.callers)
        } else {
            let outcome = self.select_global_program(name, game, budget, context)?;
            let NamedGlobalProgramOutcome::MissionHandled { index } = outcome else {
                return Ok(outcome);
            };
            (index, Vec::new())
        };
        let mut returning = None;
        loop {
            let program = self
                .programs
                .get_mut(index)
                .ok_or(NamedGlobalProgramError::MissingCurrentProgram(index))?;
            let call = {
                let (effects, mut live, _) = context.split_world(&mut self.actors.world);
                program
                    .run_mission_subroutine(
                        returning.take(),
                        budget,
                        &mut LookupRuntimeBackend::new(effects, &mut live)
                            .with_actor_factory(Some(&mut self.memory)),
                    )
                    .map_err(|error| NamedGlobalProgramError::Runtime { index, error })?
            };
            if let Some(ticket) = program.script_menu_ticket() {
                let root = callers.first().map_or(index, |(caller, _)| *caller);
                context
                    .script_menu()
                    .ok_or(NamedGlobalProgramError::SuspendedCallerUnavailable)?
                    .suspend_global(name, index, callers, ticket, budget.remaining())?;
                return Ok(NamedGlobalProgramOutcome::MissionHandled { index: root });
            }
            if let Some(call) = call {
                callers.push((index, call.caller));
                if let NamedGlobalProgramOutcome::MissionHandled { index: callee } =
                    self.select_global_program(&call.target, game, budget, context)?
                {
                    index = callee;
                    continue;
                }
            }
            let Some((hint, ticket)) = callers.pop() else {
                return Ok(NamedGlobalProgramOutcome::MissionHandled { index });
            };
            self.available()
                .map_err(NamedGlobalProgramError::SourceUnavailable)?;
            index = if self
                .programs
                .get(hint)
                .is_some_and(|program| program.awaits_global_return(&ticket))
            {
                hint
            } else {
                self.programs
                    .iter()
                    .position(|program| program.awaits_global_return(&ticket))
                    .ok_or(NamedGlobalProgramError::SuspendedCallerUnavailable)?
            };
            returning = Some(ticket);
        }
    }

    fn select_global_program<B, D, G>(
        &mut self,
        name: &[u8],
        game: &mut G,
        budget: &mut DispatchBudget,
        context: &mut MissionProgramWorldContext<'_, B, D>,
    ) -> Result<NamedGlobalProgramOutcome, NamedGlobalProgramError>
    where
        B: RuntimeBackend,
        D: MissionProgramDiagnostic,
        G: GameGlobalProgramWorldRunner<B, D>,
    {
        self.named_program_run_admission(name)?;
        if game
            .run_game_global(self, name, budget, context)
            .map_err(NamedGlobalProgramError::GameOwner)?
        {
            return Ok(NamedGlobalProgramOutcome::GameHandled);
        }
        let Some(index) = self.named_mission_program_index(name)? else {
            return Ok(NamedGlobalProgramOutcome::NoMatch);
        };
        Ok(NamedGlobalProgramOutcome::MissionHandled { index })
    }
}

#[cfg(test)]
#[path = "mission_program_world_tests.rs"]
mod tests;
