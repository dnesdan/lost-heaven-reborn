//! Mission car ownership reuses the established Vehicle compatibility backend.
//! The real base actor remains solely in ActorWorld. This module owns no model,
//! scene or second actor registry; all frame effects borrow the caller's arena.
#![forbid(unsafe_code)]

use crate::{
    car_effects::CarTrackResources,
    car_runtime::CarInitAnimationCatalog,
    frame_transform::FrameKey,
    game_definition_tables::GameDefinitionTables,
    model_loading::{ModelArena, ModelError},
    script_scheduler::{ActorReferenceId, FrameReferenceId},
    vehicle_bodycol::{VehicleBodycolScratch, VehicleBodycolStorage},
    vehicle_frame_backend::{
        VehicleFrameBackend, VehicleFrameMemory, VehicleInitLeases, VehicleMemoryError,
    },
    vehicle_init::*,
};

#[path = "vehicle_calm.rs"]
pub mod calm;
#[path = "car_level_table_host.rs"]
pub mod level_table_host;
#[path = "car_actor/lights.rs"]
mod lights;
#[path = "car_actor/script_control.rs"]
mod script_control;
#[path = "car_actor/script_drive.rs"]
mod script_drive;
#[path = "car_actor_source.rs"]
mod source;
#[path = "car_actor/usability.rs"]
mod usability;

pub(crate) use script_control::CarriedEnergy;

const INIT_STACK: u32 = 0x0080_0000;
const CONSTRUCTOR_STACK: u32 = 0x0082_0000;

/// Explicit allocator/caller bytes supplied by the host allocation boundary.
/// The fill is not a claim that original uninitialized storage was zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CarSeed {
    pub allocator_fill: u8,
    pub constructor_allocator_tag: u8,
    pub vehicle_allocator_tag: u8,
}

/// Marker-only vehicle door open request (GAME 0x4cda20 `C_Vehicle::OpenDoor`;
/// mafia-re 113b5b6 `game/vehicles/C_Vehicle.cpp:213-217`). `door` is the
/// script door index (`C_program.cpp:4925-4926` bounds it by `GetNumSeats()`;
/// `C_human.cpp:865-879,1611,4929,6724` passes seat indices with 0.0/1.0
/// amounts). `open01` is the 0..=1 open amount (the script pre-clamps
/// `value * .01` at `C_program.cpp:4928-4932`). Frame articulation and sound
/// effects run in deferred frame/sound owners.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VehicleDoorOpenRequest {
    pub door: u32,
    pub open01: f32,
    pub unknown: bool,
}

/// Live session handles created during `C_car::GameInit` (`0x41ed00`) /
/// `C_Vehicle::GameInit` (`0x4c17c0`) so `C_car::GameDone` / `CarRelease` can
/// release every frame, sound, dynamic collision, using-object, shadow item,
/// and lightness item with zero leaks.
#[derive(Clone, Debug, Default)]
pub struct CarGameInitSessionHandles {
    pub dyn_colls: Vec<crate::game_collision::DynamicCollisionKey>,
    pub dyn_coll_objects: Vec<crate::game_collision::DynamicCollisionObject>,
    pub using_objects: Vec<crate::using_object::UsingObjectId>,
    pub shadow_model: Option<FrameKey>,
    pub shadow_registered_frame: Option<FrameKey>,
    pub lightness_registered_frame: Option<FrameKey>,
    pub created_frames: Vec<FrameKey>,
    pub created_sounds: Vec<crate::frame_sound::SoundKey>,
    pub calm_report: Option<crate::car_actor::calm::CalmVehicleReport>,
    pub driver: crate::traffic_car_actor::driver::AiDriver,
    pub deactivated: bool,
    /// Only the initial traffic-pool protection may be released by the host
    /// on deployment. An explicit script request supersedes it.
    pub(crate) pool_entry_protection: bool,
}

#[derive(Debug)]
pub struct CarActorState {
    construction: Option<CarConstructionState>,
    vehicle: Option<VehicleInitState>,
    source: Option<crate::car_state_source::CarSourceLoad>,
    identity: u32,
    fill: u8,
    vehicle_allocator_tag: u8,
    vehicle_returned_initialized: bool,
    init_collections: VehicleInitLeases,
    /// Script-visible dynamics latch for CAR_GETSPEED (mafia-re 113b5b6
    /// game/vehicles/C_Vehicle.h:266 GetSpeed GAME 0x47b0f0 reads `speed`
    /// at 0x59c, m/s; C_program.cpp:4994 stores `* 3.6f` to km/h). The live
    /// dynamics producer (SetVelocity) stays open; this starts at 0.0.
    /// No overlay entry; rides Process 0x6d3b0.
    script_speed_mps: f32,
    /// Script-visible motor latch for CAR_BREAKMOTOR (mafia-re 113b5b6
    /// game/vehicles/C_car.h:276 break_motor at 0x210d, SetBreakMotor GAME
    /// 0x47b3e0; C_program.cpp:5002 stores `p[1]`). Starts clear.
    break_motor: bool,
    /// Script-visible stop latch for CAR_FORCESTOP (mafia-re 113b5b6
    /// game/mission/C_program.cpp:5803: `Deactivate(0)` + `Reset(0.0f,
    /// true)`). The physics/AI effects of those calls stay DEFERRED; this
    /// records that the command ran. Starts clear.
    force_stopped: bool,
    /// Marker-only door open request log for `C_Vehicle::OpenDoor` (GAME
    /// 0x4cda20; mafia-re 113b5b6 `game/vehicles/C_Vehicle.cpp:213-217`).
    /// Frame articulation and sound effects stay DEFERRED.
    door_open_requests: Vec<VehicleDoorOpenRequest>,
    /// Seat-indexed window-open store for `C_Vehicle::OpenWindow` /
    /// `IsWindowOpen` (GAME 0x4d7a80/0x4d7c80; mafia-re 113b5b6
    /// `game/vehicles/C_Vehicle.cpp:284-295`). Index `i` is addressed once
    /// `OpenWindow(i, _)` has run; frame effects stay DEFERRED.
    windows_open: Vec<bool>,
    /// `SetSpecialDynamicColls` store at 0x1faa (mafia-re 113b5b6
    /// `game/vehicles/C_Vehicle.h:551`; GAME 0x4cdb10 at
    /// `game/vehicles/C_Vehicle.cpp:219-224`). The wake-up edge through
    /// `wake_up`/`callback_context` (as in `SetVelocity`/`SetAngularVelocity`
    /// at `C_Vehicle.h:271-284`) stays DEFERRED.
    special_dynamic_colls: bool,
    /// `SetDynamicCollsOn` first-flag store at 0x1fab (mafia-re 113b5b6
    /// `game/vehicles/C_Vehicle.h:552`; GAME 0x4cdcc0 at
    /// `game/vehicles/C_Vehicle.cpp:226-230`). Collider attach/detach and the
    /// wake-up edge stay DEFERRED to the collision owner.
    dynamic_colls_on: bool,
    /// `SetDynamicCollsOn` second-flag store at 0x1fac (mafia-re 113b5b6
    /// `game/vehicles/C_Vehicle.h:553`), read back by `GetUnknown1fac`
    /// (`C_Vehicle.h:249-256`).
    dynamic_colls_unknown: bool,
    /// Host guard tracking whether `C_car::GameInit` has been entered for this
    /// car actor in the current session. Starts clear.
    game_init_entered: bool,
    /// Snapshot of `C_Vehicle::seats[i].pos` (`vehicle + 0xca4`, stride `0x24`,
    /// offset `+0x0..+0xc`) captured when `finish_init` succeeds.
    seat_positions: Vec<[f32; 3]>,
    /// Snapshot of `C_car::v_seats[i]` (`pos` at `+0x0..+0xc`, `occupied` at
    /// `+0xc`; `car + 0x21cc`, stride `0xa0`) captured when `finish_init`
    /// succeeds.
    v_seats: Vec<([f32; 3], bool)>,
    /// Full actor references for occupied seats. A v_seat's "occupied"
    /// geometry bit describes a usable seat, not the identity of its rider.
    seat_owners: Vec<Option<ActorReferenceId>>,
    /// Script-visible projector scale stored by `CMD_CAR_SETPROJECTOR`
    /// (`C_car::SetProjectorSize(VLIGHT_PROJECTOR_MAIN, size)`). Defaults to
    /// `[15.0, 15.0, 15.0]` matching `C_car::GameInit`.
    projector_size: [f32; 3],
    /// Live session handles created during `C_car::GameInit`.
    session_handles: CarGameInitSessionHandles,
}

/// Read-only provenance for a reached Init automatic vector. These are
/// compatibility allocation identities, never semantic actor/frame pointers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CarInitTemporaryKind {
    Seats,
    Ballast,
    Doors,
    Exhaust,
    SetupFrames,
    LightFrames,
    ProjectorChildren,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CarInitTemporaryDiagnostic {
    pub kind: CarInitTemporaryKind,
    pub allocation_identity: u32,
    pub allocation_bytes: u32,
}

/// One Game resource/allocator context shared by all real car actors. The only
/// addressable storage is the existing contained vehicle compatibility backend.
/// Actor count, registration, attachment and lifetime never live in this store.
pub(crate) struct CarActorServices {
    memory: VehicleFrameMemory,
    tracks: CarTrackResources,
    precision: crate::native_precision::Pc24PrecisionState,
    tables: crate::car_actor_tables::VehicleTableResources,
}
impl std::fmt::Debug for CarActorServices {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CarActorServices")
            .field("allocations", &self.memory.allocations().count())
            .finish_non_exhaustive()
    }
}
impl CarActorServices {
    pub(crate) fn new(random_seed: u32) -> Result<Self, String> {
        let mut memory = VehicleFrameMemory::default();
        // Shared native temporary/collision and car-pair lists begin empty in
        // this source-only context. No original gameplay registration is run.
        for (address, bytes) in [
            (0x63a200, random_seed.to_le_bytes().to_vec()),
            (0x63d890, vec![0; 16]),
            // Explicit initial C-locale/single-byte policy, matching the
            // ModelActorFrames default-C admission. Not a generic zero map.
            (0x6d87c4, 0u32.to_le_bytes().to_vec()),
            (0x63a4cc, 1u32.to_le_bytes().to_vec()),
            (0x6bf980 + 0x449c, vec![0; 8]),
            (0x600000, vec![0; 0x200]),
            (INIT_STACK - 0x10000, vec![0; 0xfe30]),
            (INIT_STACK - 8, vec![0; 8]),
        ] {
            memory
                .map_bytes(address, &bytes)
                .map_err(|e| format!("car service storage: {e:?}"))?;
        }
        Ok(Self {
            memory,
            precision: Default::default(),
            tables: Default::default(),
            tracks: CarInitAnimationCatalog::resources()
                .map_err(|e| format!("car resource catalog: {e:?}"))?,
        })
    }
    /// Mission cars share the caller's active Game arithmetic context. A
    /// standalone host invocation owns a fallback only when no Game is active.
    /// Reentering the same Game must not reload an older sticky precision flag.
    pub(crate) fn with_precision<R>(&mut self, operation: impl FnOnce(&mut Self) -> R) -> R {
        if crate::native_precision::current_precision().is_some() {
            operation(self)
        } else {
            crate::native_precision::Pc24PrecisionState::run_owner(
                self,
                |services| &mut services.precision,
                operation,
            )
        }
    }
    pub(crate) fn memory_mut(&mut self) -> &mut VehicleFrameMemory {
        &mut self.memory
    }
    pub(crate) fn init_backend<'a>(
        &'a mut self,
        arena: &'a mut ModelArena,
        installation: Option<&'a lhr_assets::Installation>,
    ) -> VehicleFrameBackend<'a, VehicleFrameMemory> {
        let backend = match installation {
            Some(source) => VehicleFrameBackend::with_installation(arena, &mut self.memory, source),
            None => VehicleFrameBackend::new(arena, &mut self.memory),
        };
        backend
            .with_car_track_resources(&mut self.tracks)
            .with_vehicle_tables(&mut self.tables)
    }
    pub(crate) fn load_tyres_for_init(
        &mut self,
        installation: &lhr_assets::Installation,
    ) -> Result<bool, String> {
        self.with_precision(|services| {
            services
                .tables
                .load_installed_tyres(&mut services.memory, installation)
                .map_err(|error| format!("Init LoadTyres: {error:?}"))
        })
    }
    pub(crate) fn load_materials_for_init(
        &mut self,
        definitions: &GameDefinitionTables,
    ) -> Result<(), String> {
        self.with_precision(|services| {
            services
                .tables
                .load_materials_from_startup(&mut services.memory, definitions)
                .map_err(|error| format!("Init LoadMaterials: {error:?}"))
        })
    }
    /// C_car::LoadParticles (Game.exe GAME 0x41ca80; mafia-re c894500
    /// game/vehicles/C_car.cpp:417-515) over the shared car tables: build
    /// the local vector with real emitters (`car_particles`), then
    /// `SetParticles`. Always true when it returns, like the original.
    /// Natively the first call runs at process start (mafia-re c894500
    /// game/Main.cpp:1159), before `mafiaLoadSave.Init` (Main.cpp:1205) reads
    /// particles.def, so it sees zero records: it builds the one null entry,
    /// creates no emitter, takes no id and draws no RandFloat. The session
    /// composes only the Init call; Init closes that null entry as a no-op.
    pub(crate) fn load_particles_for_init(
        &mut self,
        definitions: &GameDefinitionTables,
        owners: &mut crate::car_particles::CarParticleOwners<'_, '_>,
    ) -> Result<bool, String> {
        self.with_precision(|services| services.load_particles_inner(definitions, owners))
    }
    fn load_particles_inner(
        &mut self,
        definitions: &GameDefinitionTables,
        owners: &mut crate::car_particles::CarParticleOwners<'_, '_>,
    ) -> Result<bool, String> {
        self.tables
            .begin_particle_load::<()>()
            .map_err(|error| format!("Init LoadParticles: {error:?}"))?;
        if definitions.interrupted() || definitions.pending_file().is_some() {
            return Err("Init LoadParticles: ParticleDefinitionIntakeInterrupted".into());
        }
        let entries = crate::car_particles::build_particle_entries(definitions, owners).map_err(
            |failure| {
                let frames = failure.retained_frames();
                self.tables.retain_interrupted_particle_frames(
                    frames
                        .iter()
                        .map(|&frame| owners.arena.lookup_reference(frame)),
                );
                format!(
                    "Init LoadParticles: {}; {} live frame(s) retained",
                    failure.detail,
                    frames.len()
                )
            },
        )?;
        self.set_particles(owners.arena, &entries)
            .map_err(|error| format!("Init LoadParticles: {error}"))?;
        self.tables.finish_particle_load();
        Ok(true)
    }
    /// C_Vehicle::SetParticles (GAME 0x4c5cc0; mafia-re c894500
    /// game/vehicles/C_Vehicle.cpp:2155-2162): CloseParticles, then copy each
    /// entry into `v_particle`. An emitter's record word is its frame's
    /// existing arena-to-compatibility address. Entries whose emitter this
    /// owner could not take stay retained as interrupted frames.
    pub(crate) fn set_particles(
        &mut self,
        arena: &mut ModelArena,
        entries: &[crate::car_particles::CarParticleEntry],
    ) -> Result<bool, String> {
        let owners: Vec<_> = entries
            .iter()
            .map(|entry| entry.emitter.map(|frame| arena.lookup_reference(frame)))
            .collect();
        let retain = |tables: &mut crate::car_actor_tables::VehicleTableResources, from: usize| {
            tables.retain_interrupted_particle_frames(owners[from..].iter().flatten().copied());
        };
        if let Err(error) = self.close_particles(arena) {
            retain(&mut self.tables, 0);
            return Err(error);
        }
        let mut records = Vec::with_capacity(entries.len());
        for entry in entries {
            let emitter = match entry.emitter {
                Some(frame) => {
                    match VehicleFrameBackend::new(arena, &mut self.memory).frame_address(frame) {
                        Ok(address) => address,
                        Err(error) => {
                            retain(&mut self.tables, 0);
                            return Err(format!("SetParticles emitter {frame:?}: {error:?}"));
                        }
                    }
                }
                None => 0,
            };
            records.push(crate::vehicle_engine_state::VehicleParticleEntry {
                emitter,
                velocity: entry.velocity,
                velocity_end: entry.velocity_end,
            });
        }
        self.tables
            .publish_particles(&mut self.memory, &records, &owners)
            .map_err(|(index, error)| {
                retain(&mut self.tables, index);
                format!("SetParticles record {index}: {error:?}")
            })?;
        Ok(true)
    }
    /// C_Vehicle::CloseParticles (GAME 0x4c5f80; mafia-re c894500
    /// game/vehicles/C_Vehicle.cpp:2164-2176): from the last record down,
    /// a nonnull emitter is unlinked (`LinkTo(NULL, 0)`) and released, then
    /// the vector is cleared. The arena Release refuses an emitter whose
    /// destructor-owned mesh is still held, so the destructor's derived part
    /// (`destroy_emitor_derived`) runs before it (natively inside the Release
    /// that drops the last reference). An emitter with emitted elements, or
    /// with a reference count other than 1, stops before any effect: the
    /// element backlink owner is not composed, and the destructor must not
    /// run while another holder remains. A record word that is not its typed owner's address stops
    /// before any release. A stop keeps every entry not yet released.
    pub(crate) fn close_particles(&mut self, arena: &mut ModelArena) -> Result<(), String> {
        let Some((begin, count)) = self.tables.particle_records() else {
            return Ok(());
        };
        if self.tables.particle_emitters().len() != count {
            return Err(format!(
                "CloseParticles: {count} records but {} emitter owners",
                self.tables.particle_emitters().len()
            ));
        }
        for index in (0..count).rev() {
            let record = begin + index as u32 * crate::car_actor_tables::PARTICLE_STRIDE;
            let word = VehicleInitBackend::read_word(&mut self.memory, record)
                .map_err(|error| format!("CloseParticles record {index}: {error:?}"))?;
            let Some(reference) = self.tables.particle_emitters()[index] else {
                if word != 0 {
                    return Err(format!(
                        "CloseParticles record {index}: emitter word {word:#x} names no owned emitter"
                    ));
                }
                continue;
            };
            let frame = FrameKey(reference.identity());
            if arena.lookup_reference(frame) != reference {
                return Err(format!(
                    "CloseParticles record {index}: emitter {frame:?} is not in this arena"
                ));
            }
            let address = VehicleFrameBackend::new(arena, &mut self.memory)
                .frame_address(frame)
                .map_err(|error| format!("CloseParticles record {index}: {error:?}"))?;
            if address != word {
                return Err(format!(
                    "CloseParticles record {index}: emitter word {word:#x} is not {frame:?} ({address:#x})"
                ));
            }
            let close = |arena: &mut ModelArena| -> Result<(), ModelError> {
                // The host runs the emitter destructor before Release, which
                // natively runs it only when Release drops the last
                // reference: refuse, before any effect, an emitter with
                // emitted elements or another holder.
                if !arena.emitor_state(frame)?.elements.is_empty()
                    || arena.frame(frame)?.references != 1
                {
                    return Err(ModelError::EmitorCleanupUnavailable(frame));
                }
                arena.link_frame(frame, None, 0)?;
                arena.destroy_emitor_derived(frame, &mut |_| {})?;
                arena.release(frame)
            };
            close(arena).map_err(|error| {
                format!("CloseParticles record {index} emitter {frame:?}: {error:?}")
            })?;
            self.tables.clear_particle_emitter(index);
        }
        self.tables.clear_particles();
        Ok(())
    }
    pub(crate) fn particle_counts(&self) -> Option<(usize, usize)> {
        let (_, records) = self.tables.particle_records()?;
        let emitters = self.tables.particle_emitters().iter().flatten().count();
        Some((records, emitters))
    }
    pub(crate) fn interrupted_particle_frames(&self) -> usize {
        self.tables.interrupted_particle_frames().len()
    }
    pub(crate) fn table_allocations(&self) -> usize {
        self.tables.live_allocation_count()
    }
    pub(crate) fn discard_tables_host(&mut self) -> Result<usize, String> {
        self.tables
            .discard_host(&mut self.memory)
            .map_err(|error| format!("vehicle table host disposal: {error:?}"))
    }
    pub(crate) fn cached_tracks(&self) -> usize {
        self.tracks.cached_tracks().count()
    }
    pub(crate) fn allocations(&self) -> usize {
        self.memory.allocations().count()
    }
}

struct ConstructorBackend<'a>(&'a mut VehicleFrameMemory);
impl CarConstructionBackend for ConstructorBackend<'_> {
    type Error = VehicleMemoryError;
    fn read_word(&mut self, address: u32) -> Result<u32, Self::Error> {
        VehicleInitBackend::read_word(self.0, address)
    }
    fn write_word(&mut self, address: u32, value: u32) -> Result<(), Self::Error> {
        VehicleInitBackend::write_word(self.0, address, value)
    }
    fn allocate_car_construction(
        &mut self,
        _: CarConstructionMemory<'_>,
        bytes: u32,
    ) -> Result<u32, Self::Error> {
        self.0.allocate(bytes)
    }
    fn free_car_construction(
        &mut self,
        _: CarConstructionMemory<'_>,
        allocation: u32,
    ) -> Result<(), Self::Error> {
        self.0.free(allocation)
    }
}
impl CarActorState {
    /// Live original temporary-buffer leases retained by an interrupted host
    /// source operation. Parameter-record scratch is diagnostic caller storage.
    pub fn retained_source_allocation_count(&self) -> usize {
        self.source.as_ref().map_or(0, |source| {
            usize::from(source.compressed().is_some())
                + usize::from(source.decoder().output().is_some())
        })
    }
    /// Terminal host cleanup only, after the ActorWorld car is dead. Dropping
    /// Rust buffers never repeats an uncertain native free or claims GameDone.
    pub(crate) fn discard_source_host(&mut self) {
        self.source = None;
    }
    pub(crate) fn init_temporaries(
        &self,
        services: &CarActorServices,
    ) -> Result<Vec<CarInitTemporaryDiagnostic>, String> {
        let Some(vehicle) = self.vehicle.as_ref() else {
            return Ok(Vec::new());
        };
        // Setup and light collectors use shared caller storage below the
        // actor's saved scratch. Only their observed heap leases survive.
        let mut result = Vec::new();
        for lease in self.init_collections.allocations.iter().rev() {
            if !services.memory.allocations().any(|(identity, bytes)| {
                identity == lease.allocation_identity && bytes == lease.allocation_bytes as usize
            }) {
                return Err("Init collector lost its original allocation or extent".into());
            }
            result.push(*lease);
        }
        // The actual successful Vehicle::Init return proves every automatic
        // vector was freed. Subsequent Car calls reuse this dead stack scope,
        // including overwriting its SEH state with -1. Do not reinterpret it.
        if self.vehicle_returned_initialized {
            if !result.is_empty() {
                return Err("Vehicle Init returned with live automatic frame vectors".into());
            }
            return Ok(Vec::new());
        }
        // scratch()/component_scratch() are genuine reached-construction
        // capabilities. Caller fill alone never establishes a vector owner.
        if vehicle.scratch().is_none() {
            return Ok(result);
        }
        let scratch = vehicle
            .component_tail_scratch()
            .ok_or("missing constructed Init caller storage")?;
        let stage = u32::from_le_bytes(scratch.bytes[0x1c4..0x1c8].try_into().unwrap());
        if stage > 3 {
            return Err("Init temporary construction state outside supported domain".into());
        }
        for (kind, offset, reached) in [
            (CarInitTemporaryKind::Seats, 0x48, stage >= 3),
            (CarInitTemporaryKind::Ballast, 0x38, stage >= 2),
            (
                CarInitTemporaryKind::Doors,
                0x58,
                stage >= 1 && vehicle.component_scratch().is_some(),
            ),
            (CarInitTemporaryKind::Exhaust, 0x68, true),
        ] {
            if !reached {
                continue;
            }
            let word = |offset: usize| {
                u32::from_le_bytes(scratch.bytes[offset..offset + 4].try_into().unwrap())
            };
            let begin = word(offset + 4);
            if begin == 0 {
                continue;
            }
            // This allocator never reuses identities. Normal final cleanup
            // deliberately leaves Exhaust's old header; it owns no live block.
            let Some((_, bytes)) = services
                .memory
                .allocations()
                .find(|(identity, _)| *identity == begin)
            else {
                continue;
            };
            let bytes = u32::try_from(bytes).map_err(|_| "Init allocation extent")?;
            let end = word(offset + 8);
            let capacity = word(offset + 12);
            if capacity.checked_sub(begin) != Some(bytes)
                || !bytes.is_multiple_of(4)
                || end
                    .checked_sub(begin)
                    .is_none_or(|active| active > bytes || !active.is_multiple_of(4))
            {
                return Err(
                    "Init temporary header does not identify its actual live allocation extent"
                        .into(),
                );
            }
            result.push(CarInitTemporaryDiagnostic {
                kind,
                allocation_identity: begin,
                allocation_bytes: bytes,
            });
        }
        Ok(result)
    }
    pub(crate) fn discard_init_temporaries_host(
        &mut self,
        services: &mut CarActorServices,
    ) -> Result<(), String> {
        // Caller verifies ActorDead first. This is Rust owner disposal, not
        // native Init unwind/free replay; failed prefix bytes remain diagnostic.
        for lease in self.init_temporaries(services)? {
            services
                .memory
                .discard_host_allocation(lease.allocation_identity, lease.allocation_bytes)
                .map_err(|error| format!("Init temporary host disposal: {error:?}"))?;
        }
        self.init_collections.allocations.clear();
        Ok(())
    }
    /// Diagnostic borrow of the existing contained Vehicle compatibility owner.
    /// No base actor image is present and no mutation/copyback API is exposed.
    pub fn legacy_vehicle_storage(&self) -> Option<&[u8]> {
        self.vehicle
            .as_ref()
            .and_then(VehicleInitState::known_bytes)
    }
    pub fn known_vehicle_range(&self, offset: usize, width: usize) -> Option<&[u8]> {
        self.vehicle.as_ref()?.known_range(offset, width)
    }
    pub fn vehicle_byte_validity(&self) -> Option<&[bool]> {
        self.vehicle.as_ref().map(VehicleInitState::byte_validity)
    }
    /// Script-visible speed latch for CAR_GETSPEED reads.
    pub fn script_speed_mps(&self) -> f32 {
        self.script_speed_mps
    }
    /// Test/host setter for the dynamics speed latch (SetVelocity stays open).
    pub fn set_script_speed_mps(&mut self, speed: f32) {
        self.script_speed_mps = speed;
    }
    /// Script-visible motor latch for CAR_BREAKMOTOR.
    pub fn break_motor(&self) -> bool {
        self.break_motor
    }
    /// Original SetBreakMotor(bool) store.
    pub fn set_break_motor(&mut self, on: bool) {
        self.break_motor = on;
    }
    /// Script-visible main headlight projector scale (`CMD_CAR_SETPROJECTOR`).
    pub fn projector_size(&self) -> [f32; 3] {
        self.projector_size
    }
    /// Store main headlight projector scale (`C_car::SetProjectorSize`).
    pub fn set_projector_size(&mut self, size: [f32; 3]) {
        if size.iter().all(|v| v.is_finite()) {
            self.projector_size = size;
        }
    }
    /// Script-visible stop latch for CAR_FORCESTOP.
    pub fn force_stopped(&self) -> bool {
        self.force_stopped
    }
    /// Original Deactivate(0)+Reset(0.0f,true) applied as a latch; the
    /// physics/AI effects stay DEFERRED.
    pub fn apply_force_stop(&mut self) {
        self.force_stopped = true;
    }
    /// Original `OpenDoor` marker store (GAME 0x4cda20; mafia-re 113b5b6
    /// `game/vehicles/C_Vehicle.cpp:213-217`). Rejects negative door indices;
    /// the frame/seat-count upper bound lives in the deferred frame owner,
    /// matching the script-side `door < GetNumSeats()` guard at
    /// `C_program.cpp:4926`. Repeats the script-side 0..=1 clamp from
    /// `C_program.cpp:4928-4932` so direct `C_human.cpp` 0.0/1.0 callers and
    /// script callers observe one contract. Frame/sound effects DEFERRED.
    pub fn open_door(&mut self, door: i32, open: f32, unknown: bool) -> Result<(), String> {
        if door < 0 {
            return Err("vehicle door index outside supported domain".into());
        }
        self.door_open_requests.push(VehicleDoorOpenRequest {
            door: door as u32,
            open01: open.clamp(0.0, 1.0),
            unknown,
        });
        Ok(())
    }
    /// Borrow of the recorded `OpenDoor` requests in arrival order.
    pub fn door_open_requests(&self) -> &[VehicleDoorOpenRequest] {
        &self.door_open_requests
    }
    /// Latest recorded open amount for one door, if ever requested.
    pub fn door_open_amount(&self, door: u32) -> Option<f32> {
        self.door_open_requests
            .iter()
            .rev()
            .find(|request| request.door == door)
            .map(|request| request.open01)
    }
    /// Original `OpenWindow` marker store (GAME 0x4d7a80; mafia-re 113b5b6
    /// `game/vehicles/C_Vehicle.cpp:284-288`). Grows the seat-indexed store
    /// with shut (`false`) fill; frame effects DEFERRED.
    pub fn open_window(&mut self, seat: i32, open: bool) -> Result<(), String> {
        if seat < 0 {
            return Err("vehicle window seat outside supported domain".into());
        }
        let seat = seat as usize;
        if self.windows_open.len() <= seat {
            self.windows_open.resize(seat + 1, false);
        }
        self.windows_open[seat] = open;
        Ok(())
    }
    /// Original `IsWindowOpen` query (GAME 0x4d7c80; mafia-re 113b5b6
    /// `game/vehicles/C_Vehicle.cpp:290-294`). Errors for seats never
    /// addressed by `OpenWindow`, exactly the bounds the callers
    /// (`C_human.cpp:4941-4942,4964-4965`) never probe.
    pub fn is_window_open(&self, seat: i32) -> Result<bool, String> {
        if seat < 0 {
            return Err("vehicle window seat outside supported domain".into());
        }
        self.windows_open
            .get(seat as usize)
            .copied()
            .ok_or_else(|| "vehicle window seat never addressed".into())
    }
    /// Original `SetSpecialDynamicColls` store (GAME 0x4cdb10; mafia-re 113b5b6
    /// `game/vehicles/C_Vehicle.cpp:219-224`, member at
    /// `game/vehicles/C_Vehicle.h:551`, accessor `GetSpecialDynamicColls`
    /// GAME 0x47b0e0 at `C_Vehicle.h:260-264`). Returns the stored value;
    /// the stub's constant `false` return carries no state. The wake-up edge
    /// stays DEFERRED.
    pub fn set_special_dynamic_colls(&mut self, on: bool) -> bool {
        self.special_dynamic_colls = on;
        self.special_dynamic_colls
    }
    /// Read back of the `SetSpecialDynamicColls` flag.
    pub fn special_dynamic_colls(&self) -> bool {
        self.special_dynamic_colls
    }
    /// Original `SetDynamicCollsOn` store (GAME 0x4cdcc0; mafia-re 113b5b6
    /// `game/vehicles/C_Vehicle.cpp:226-230`, members at
    /// `game/vehicles/C_Vehicle.h:552-553`). Collider attach/detach and the
    /// wake-up edge stay DEFERRED to the collision owner.
    pub fn set_dynamic_colls_on(&mut self, on: bool, unknown: bool) {
        self.dynamic_colls_on = on;
        self.dynamic_colls_unknown = unknown;
    }
    /// Read back of the `SetDynamicCollsOn` first flag.
    pub fn dynamic_colls_on(&self) -> bool {
        self.dynamic_colls_on
    }
    /// Read back of the `SetDynamicCollsOn` second flag (the member
    /// `GetUnknown1fac` returns at `C_Vehicle.h:249-256`).
    pub fn dynamic_colls_unknown(&self) -> bool {
        self.dynamic_colls_unknown
    }
    fn known_vehicle_word(&self, vehicle_offset: usize) -> Option<u32> {
        let bytes = self.known_vehicle_range(vehicle_offset, 4)?;
        Some(u32::from_le_bytes(bytes.try_into().unwrap()))
    }
    fn known_vehicle_vec3(&self, vehicle_offset: usize) -> Option<[f32; 3]> {
        let bytes = self.known_vehicle_range(vehicle_offset, 12)?;
        Some([
            f32::from_le_bytes(bytes[0..4].try_into().unwrap()),
            f32::from_le_bytes(bytes[4..8].try_into().unwrap()),
            f32::from_le_bytes(bytes[8..12].try_into().unwrap()),
        ])
    }
    pub(crate) fn write_vehicle_word(
        &mut self,
        vehicle_offset: u32,
        value: u32,
    ) -> Result<(), String> {
        self.write_vehicle_words(vehicle_offset, &[value])
    }
    pub(crate) fn write_vehicle_words(
        &mut self,
        vehicle_offset: u32,
        words: &[u32],
    ) -> Result<(), String> {
        let mut scratch = self.storage().scratch;
        let vehicle = self.vehicle.as_mut().ok_or("car constructor incomplete")?;
        let mut memory = vehicle
            .car_live_memory(&mut scratch)
            .ok_or("car storage unavailable")?;
        let base = self
            .identity
            .wrapping_add(0x70)
            .wrapping_add(vehicle_offset);
        for (index, &word) in words.iter().enumerate() {
            let delta = (index as u32).wrapping_mul(4);
            let address = base.wrapping_add(delta);
            memory.write_word(address, word).ok_or_else(|| {
                format!(
                    "car vehicle word {:#x} outside projected storage",
                    vehicle_offset.wrapping_add(delta)
                )
            })?;
        }
        Ok(())
    }
    pub(crate) fn write_vehicle_byte(
        &mut self,
        vehicle_offset: u32,
        value: u8,
    ) -> Result<(), String> {
        let mut scratch = self.storage().scratch;
        let vehicle = self.vehicle.as_mut().ok_or("car constructor incomplete")?;
        let mut memory = vehicle
            .car_live_memory(&mut scratch)
            .ok_or("car storage unavailable")?;
        let address = self
            .identity
            .wrapping_add(0x70)
            .wrapping_add(vehicle_offset);
        memory.write_byte(address, value).ok_or_else(|| {
            format!("car vehicle byte {vehicle_offset:#x} outside projected storage")
        })
    }
    /// Zero-cost typed read-only view over this car's embedded `C_Vehicle` storage.
    pub fn vehicle_view(&self) -> crate::vehicle_layout::VehicleView<'_> {
        crate::vehicle_layout::VehicleView::from_car(self)
    }
    /// Zero-cost typed mutable view over this car's embedded `C_Vehicle` storage.
    pub fn vehicle_mut(&mut self) -> crate::vehicle_layout::VehicleMut<'_> {
        crate::vehicle_layout::VehicleMut::from_car(self)
    }
    /// Live `VehicleInitState` backing this car actor, if initialized.
    pub fn vehicle_state(&self) -> Option<&VehicleInitState> {
        self.vehicle.as_ref()
    }
    /// Mutable `VehicleInitState` backing this car actor, if initialized.
    pub fn vehicle_state_mut(&mut self) -> Option<&mut VehicleInitState> {
        self.vehicle.as_mut()
    }
    /// Read-only `CarSourceLoad` metadata captured when `C_car::Init` loaded
    /// the mission car record.
    pub fn car_source(&self) -> Option<&crate::car_state_source::CarSourceLoad> {
        self.source.as_ref()
    }
    /// Live session handles created during `C_car::GameInit`.
    pub fn session_handles(&self) -> &CarGameInitSessionHandles {
        &self.session_handles
    }
    /// Mutable live session handles created during `C_car::GameInit`.
    pub fn session_handles_mut(&mut self) -> &mut CarGameInitSessionHandles {
        &mut self.session_handles
    }
    /// Whether `C_car::GameInit` has been entered for this car in the current
    /// session.
    pub fn game_init_entered(&self) -> bool {
        self.game_init_entered
    }
    /// Sets the session `C_car::GameInit` entry latch.
    pub fn set_game_init_entered(&mut self, entered: bool) {
        self.game_init_entered = entered;
    }
    /// `C_Vehicle::init_flags` (`vehicle + 0xc70`, `car + 0xce0`).
    pub fn init_flags(&self) -> Option<u32> {
        self.known_vehicle_word(0xc70)
    }
    /// `C_Vehicle::SetInitFlags` (`vehicle + 0xc70`, `car + 0xce0`;
    /// mafia-re c894500 `game/vehicles/C_Vehicle.h:2125-2128`).
    pub fn set_init_flags(&mut self, flags: u32) -> Result<(), String> {
        self.write_vehicle_word(0xc70, flags)
    }
    /// `C_car::GetModelName` (GAME `0x47b3f0`, `car + 0x218c` /
    /// `vehicle + 0x211c`, 32-byte NUL-terminated buffer).
    pub fn model_name(&self) -> Option<&[u8]> {
        let bytes = self.known_vehicle_range(0x211c, 32)?;
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        Some(&bytes[..end])
    }
    /// `C_Vehicle::GetNumSeats` (GAME `0x47b1f0`, `vehicle + 0xca4..0xcac`,
    /// stride `0x24`).
    pub fn num_seats(&self) -> usize {
        let Some(bytes) = self.known_vehicle_range(0xca4, 8) else {
            return 0;
        };
        let begin = u32::from_le_bytes(bytes[0..4].try_into().unwrap());
        let end = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
        if begin == 0 {
            return 0;
        }
        let count = (end.wrapping_sub(begin) as i32) / 0x24;
        count.max(0) as usize
    }
    /// Local position of `C_Vehicle::seats[index]` (`pos` at `+0x0..+0xc`),
    /// captured from `services.memory` when `finish_init` succeeds.
    pub fn seat_pos(&self, index: usize) -> Option<[f32; 3]> {
        self.seat_positions.get(index).copied()
    }
    /// Local position of `C_car::v_seats[index]` (`S_INPOINT::pos` at
    /// `+0x0..+0xc`), captured from `services.memory` when `finish_init`
    /// succeeds.
    pub fn v_seat_pos(&self, index: usize) -> Option<[f32; 3]> {
        self.v_seats.get(index).map(|(pos, _)| *pos)
    }
    /// `C_car::v_seats[index].occupied` (`+0xc`), captured when `finish_init`
    /// succeeds.
    pub fn v_seat_occupied(&self, index: usize) -> Option<bool> {
        self.v_seats.get(index).map(|(_, occupied)| *occupied)
    }
    /// `C_Vehicle::GetVehicleSize(bool)` (GAME `0x4cd5c0`; `vehicle + 0x158`
    /// for `false`, `vehicle + 0x164` for `true`).
    pub fn vehicle_size(&self, second: bool) -> Option<[f32; 3]> {
        self.known_vehicle_vec3(if second { 0x164 } else { 0x158 })
    }
    /// `C_Vehicle::GetVehiclePivotPos(bool)` (GAME `0x4cd5e0`;
    /// `vehicle + 0x170` for `false`, `vehicle + 0x17c` for `true`).
    pub fn pivot_pos(&self, second: bool) -> Option<[f32; 3]> {
        self.known_vehicle_vec3(if second { 0x17c } else { 0x170 })
    }
    /// `C_Vehicle::gear` (`vehicle + 0x55c`, `car + 0x5cc`).
    pub fn gear(&self) -> Option<i32> {
        self.known_vehicle_word(0x55c).map(|word| word as i32)
    }
    /// `C_Vehicle::wanted_gear` (`vehicle + 0x560`, `car + 0x5d0`).
    pub fn wanted_gear(&self) -> Option<i32> {
        self.known_vehicle_word(0x560).map(|word| word as i32)
    }
    /// Sets both `C_Vehicle::gear` (`vehicle + 0x55c`) and
    /// `C_Vehicle::wanted_gear` (`vehicle + 0x560`), matching `C_Vehicle::GameInit`
    /// (`mafia-re c894500 game/vehicles/C_Vehicle.cpp:1885-1886`).
    pub fn set_gear(&mut self, gear: i32) -> Result<(), String> {
        self.write_vehicle_word(0x55c, gear as u32)?;
        self.write_vehicle_word(0x560, gear as u32)
    }
    /// `C_Vehicle::cut_time` (`vehicle + 0xc24`, `car + 0xc94`, in seconds).
    pub fn cut_time(&self) -> Option<f32> {
        self.known_vehicle_word(0xc24).map(f32::from_bits)
    }
    /// `C_Vehicle::SetCutTime(int)` (GAME `0x4cb7b0`, `vehicle + 0xc24`;
    /// mafia-re c894500 `game/vehicles/C_Vehicle.cpp:4243-4249`).
    /// Accepts `5..=50` ms, storing `time_ms as f32 * 0.001_f32` and returning
    /// `Ok(true)`; out-of-range values leave storage untouched and return
    /// `Ok(false)`.
    pub fn set_cut_time(&mut self, time_ms: i32) -> Result<bool, String> {
        if !(5..=50).contains(&time_ms) {
            return Ok(false);
        }
        let seconds = (time_ms as f32) * 0.001_f32;
        self.write_vehicle_word(0xc24, seconds.to_bits())?;
        Ok(true)
    }
    /// `C_car::traffic_car` (`car + 0x217d`, `vehicle + 0x210d`).
    pub fn traffic_car(&self) -> Option<bool> {
        Some(self.known_vehicle_range(0x210d, 1)?[0] != 0)
    }
    /// `C_car::SetTrafficCar(bool)` (GAME `0x41e9b0`, `car + 0x217d` /
    /// `vehicle + 0x210d`; mafia-re c894500 `game/vehicles/C_car.cpp:908-911`).
    pub fn set_traffic_car(&mut self, on: bool) -> Result<(), String> {
        self.write_vehicle_byte(0x210d, u8::from(on))
    }
    /// `C_car::enter_protected` (`car + 0x20f4`, `vehicle + 0x2084`).
    pub fn enter_protect_flag(&self) -> Option<bool> {
        Some(self.known_vehicle_range(0x2084, 1)?[0] != 0)
    }
    /// Stores `C_car::enter_protected` (`car + 0x20f4` / `vehicle + 0x2084`,
    /// written at the end of `C_car::SetEnterProtect` GAME `0x429580`).
    /// Using-object add/remove stays with the session's `UsingObject` owner.
    pub fn set_enter_protect_flag(&mut self, protect: bool) -> Result<(), String> {
        self.write_vehicle_byte(0x2084, u8::from(protect))
    }
    /// Persistent detail override on the car, separate from the current
    /// vehicle detail mask. mafia-re 2a0d9f5 game/vehicles/C_car.h:719-723,783
    /// and game/vehicles/C_car.cpp:1376. GameInit clears this word.
    pub fn axis(&self) -> Option<i32> {
        self.known_vehicle_word(0x2088).map(|value| value as i32)
    }

    pub fn set_axis(&mut self, value: i32) -> Result<(), String> {
        self.write_vehicle_word(0x2088, value as u32)
    }

    /// `C_Vehicle::detail_flags` (`vehicle + 0xc68`, `car + 0xcd8`).
    pub fn detail_flags(&self) -> Option<u32> {
        self.known_vehicle_word(0xc68)
    }
    /// `C_Vehicle::SetDetailFlags` (`vehicle + 0xc68`, `car + 0xcd8`;
    /// mafia-re c894500 `game/vehicles/C_Vehicle.h:1335-1340`). The wake-up
    /// callback edge stays deferred to the dynamics owner.
    pub fn set_detail_flags(&mut self, flags: u32) -> Result<(), String> {
        self.write_vehicle_word(0xc68, flags)
    }
    // `C_Vehicle::CalmVehicle` (GAME 0x4ce960..0x4ceb25) is implemented in
    // `crate::car_actor::calm` over the `VehicleCalmBackend` trait so the
    // caller's dynamics/collision/clock owners drive Tick/Update/flags directly.
    pub(crate) fn allocation(actor: ActorReferenceId, seed: CarSeed) -> Result<Self, String> {
        // A checked, scoped compatibility translation, never another actor ID
        // or an original process pointer. Distinct actors cannot overlap.
        let identity = actor
            .identity()
            .checked_mul(0x10000)
            .and_then(|v| v.checked_add(0x1000_0000))
            .filter(|v| *v < 0x2000_0000 - 0x10000)
            .ok_or("car compatibility identity domain")?;
        let mut scratch = CarConstructionScratch {
            address: CONSTRUCTOR_STACK,
            bytes: [seed.allocator_fill; CAR_CONSTRUCTION_STACK_BYTES],
        };
        scratch.bytes[0xf] = seed.constructor_allocator_tag;
        let construction = CarConstructionState::from_actor_allocator_tail(
            identity,
            vec![seed.allocator_fill; 0x221c - 0x70],
            scratch,
            CarConstructionRegisters {
                saved_base: 0,
                saved_frame: 0,
                saved_source: 0,
                saved_dest: 0,
                seh: 0,
            },
            CarInitScratch {
                address: INIT_STACK,
                bytes: [seed.allocator_fill; CAR_INIT_STACK_BYTES],
            },
            CarInitRegisters {
                saved_base: 0,
                saved_frame: 0,
                saved_source: 0,
                saved_dest: 0,
            },
        )
        .map_err(|e| format!("car allocation: {e:?}"))?;
        Ok(Self {
            construction: Some(construction),
            vehicle: None,
            source: None,
            identity,
            fill: seed.allocator_fill,
            vehicle_allocator_tag: seed.vehicle_allocator_tag,
            vehicle_returned_initialized: false,
            init_collections: VehicleInitLeases::default(),
            script_speed_mps: 0.0,
            break_motor: false,
            force_stopped: false,
            door_open_requests: Vec::new(),
            windows_open: Vec::new(),
            special_dynamic_colls: false,
            dynamic_colls_on: false,
            dynamic_colls_unknown: false,
            game_init_entered: false,
            projector_size: [15.0; 3],
            seat_positions: Vec::new(),
            v_seats: Vec::new(),
            seat_owners: Vec::new(),
            session_handles: CarGameInitSessionHandles::default(),
        })
    }
    pub(crate) fn construct(
        &mut self,
        services: &mut CarActorServices,
        publish: impl FnMut() -> Result<(), VehicleMemoryError>,
    ) -> Result<(), String> {
        self.construction
            .as_mut()
            .ok_or("car construction already transferred")?
            .construct_for_actor(
                &mut ConstructorBackend(&mut services.memory),
                self.vehicle_allocator_tag,
                publish,
            )
            .map_err(|e| format!("car construction: {e:?}"))?;
        self.vehicle = Some(
            self.construction
                .take()
                .unwrap()
                .into_car()
                .map_err(|state| {
                    self.construction = Some(state);
                    "car construction incomplete"
                })?,
        );
        Ok(())
    }
    fn storage(&self) -> VehicleComponentTailStorage {
        VehicleComponentTailStorage {
            bodycol: VehicleBodycolStorage {
                vehicle_address: self.identity + 0x70,
                callback_scratch: VehicleBodycolScratch {
                    record: 0x600000,
                    leading_byte: self.fill,
                    nested_byte: self.fill,
                },
                descendant_scratch: 0x600100,
            },
            scratch: VehicleComponentTailScratch {
                address: INIT_STACK - 0x1d0,
                bytes: [self.fill; VEHICLE_INIT_STACK_BYTES],
            },
        }
    }
    pub(crate) fn prepare_init(
        &mut self,
        services: &mut CarActorServices,
        arena: &mut ModelArena,
        frame: Option<FrameReferenceId>,
    ) -> Result<u32, String> {
        let model = match frame {
            Some(frame) => {
                let key = FrameKey(frame.identity());
                if arena.lookup_reference(key) != frame {
                    return Err("stale car model reference".into());
                }
                VehicleFrameBackend::new(arena, &mut services.memory)
                    .frame_address(key)
                    .map_err(|e| format!("car model: {e:?}"))?
            }
            None => 0,
        };
        let storage = self.storage();
        let vehicle = self.vehicle.as_mut().ok_or("car constructor incomplete")?;
        vehicle
            .set_actor_car_init_model(model)
            .map_err(|e| format!("car caller frame: {e:?}"))?;
        vehicle
            .prepare_car_init_before_base(&mut services.memory, self.identity, model, &storage)
            .map_err(|e| format!("car Init prelude: {e:?}"))?;
        Ok(model)
    }
    pub(crate) fn finish_init(
        &mut self,
        services: &mut CarActorServices,
        arena: &mut ModelArena,
        installation: Option<&lhr_assets::Installation>,
        model: u32,
    ) -> Result<bool, String> {
        services
            .with_precision(|services| self.finish_init_inner(services, arena, installation, model))
    }
    fn finish_init_inner(
        &mut self,
        services: &mut CarActorServices,
        arena: &mut ModelArena,
        installation: Option<&lhr_assets::Installation>,
        model: u32,
    ) -> Result<bool, String> {
        let storage = self.storage();
        let vehicle = self.vehicle.as_mut().ok_or("car constructor incomplete")?;
        vehicle
            .finish_car_init_after_base(&mut services.memory, self.identity, model)
            .map_err(|e| format!("car Init caller: {e:?}"))?;
        let outcome = {
            let mut backend = services
                .init_backend(arena, installation)
                .with_init_collections(&mut self.init_collections);
            vehicle.init_car_after_actor(&mut backend, model, storage, || {
                self.vehicle_returned_initialized = true
            })
        };
        if self.vehicle_returned_initialized {
            self.init_collections.vehicle_initialized();
        }
        let initialized =
            outcome.map_err(|e| format!("car Init: {e:?}"))? == CarInitOutcome::Initialized;
        if initialized {
            self.snapshot_seats(&mut services.memory);
        }
        Ok(initialized)
    }
    fn snapshot_seats(&mut self, memory: &mut VehicleFrameMemory) {
        self.seat_positions.clear();
        if let Some(bytes) = self.known_vehicle_range(0xca4, 8) {
            let begin = u32::from_le_bytes(bytes[0..4].try_into().unwrap());
            let end = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
            let count = if begin == 0 {
                0
            } else {
                ((end.wrapping_sub(begin) as i32) / 0x24).max(0) as u32
            };
            for index in 0..count {
                let base = begin.wrapping_add(index.wrapping_mul(0x24));
                let Ok(x) = VehicleInitBackend::read_word(memory, base) else {
                    break;
                };
                let Ok(y) = VehicleInitBackend::read_word(memory, base.wrapping_add(4)) else {
                    break;
                };
                let Ok(z) = VehicleInitBackend::read_word(memory, base.wrapping_add(8)) else {
                    break;
                };
                self.seat_positions
                    .push([f32::from_bits(x), f32::from_bits(y), f32::from_bits(z)]);
            }
        }
        self.v_seats.clear();
        if let Some(bytes) = self.known_vehicle_range(0x215c, 8) {
            let begin = u32::from_le_bytes(bytes[0..4].try_into().unwrap());
            let end = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
            let count = if begin == 0 {
                0
            } else {
                ((end.wrapping_sub(begin) as i32) / 0xa0).max(0) as u32
            };
            for index in 0..count {
                let base = begin.wrapping_add(index.wrapping_mul(0xa0));
                let Ok(x) = VehicleInitBackend::read_word(memory, base) else {
                    break;
                };
                let Ok(y) = VehicleInitBackend::read_word(memory, base.wrapping_add(4)) else {
                    break;
                };
                let Ok(z) = VehicleInitBackend::read_word(memory, base.wrapping_add(8)) else {
                    break;
                };
                let Ok(occupied) = VehicleInitBackend::read_byte(memory, base.wrapping_add(0xc))
                else {
                    break;
                };
                self.v_seats.push((
                    [f32::from_bits(x), f32::from_bits(y), f32::from_bits(z)],
                    occupied != 0,
                ));
            }
        }
    }
    pub(crate) fn destroy_derived(
        &mut self,
        services: &mut CarActorServices,
        arena: &mut ModelArena,
    ) -> Result<(), String> {
        let storage = self.storage();
        let vehicle = self.vehicle.as_mut().ok_or("car constructor incomplete")?;
        vehicle
            .prepare_actor_car_destruction(storage)
            .map_err(|e| format!("car destruction context: {e:?}"))?;
        vehicle
            .destruct_car_derived(
                &mut VehicleFrameBackend::new(arena, &mut services.memory)
                    .with_init_collections(&mut self.init_collections),
            )
            .map_err(|e| format!("car destructor: {e:?}"))?;
        self.init_collections.discard_unpublished_lights(arena)
    }
}

#[cfg(test)]
#[path = "car_actor/init_lease_tests.rs"]
mod init_lease_tests;
#[cfg(test)]
mod tests {
    use super::*;
    use crate::script_lookup::ActorLifetime;

    pub(super) fn car(identity: u32, fill: u8) -> CarActorState {
        CarActorState::allocation(
            ActorLifetime::for_existing(identity).reference(),
            CarSeed {
                allocator_fill: fill,
                constructor_allocator_tag: 0x79,
                vehicle_allocator_tag: 0xb3,
            },
        )
        .unwrap()
    }
    #[test]
    fn actual_actor_tail_has_no_base_image_and_shared_random_advances_between_cars() {
        let mut services = CarActorServices::new(1).unwrap();
        let mut first = car(1, 0xa5);
        let mut second = car(2, 0x3c);
        let mut publications = 0;
        first
            .construct(&mut services, || {
                publications += 1;
                Ok(())
            })
            .unwrap();
        second
            .construct(&mut services, || {
                publications += 1;
                Ok(())
            })
            .unwrap();
        assert_eq!(publications, 2);
        assert_ne!(first.identity, second.identity);
        for (state, expected) in [(&first, 6u32), (&second, 7u32)] {
            let vehicle = state.vehicle.as_ref().unwrap();
            assert!(vehicle.car_bytes().is_none()); // No cloned base image.
            let offset = 0x2158 - 0x70;
            assert_eq!(
                u32::from_le_bytes(vehicle.as_bytes()[offset..offset + 4].try_into().unwrap()),
                expected
            );
            assert_eq!(vehicle.as_bytes()[0x21b0 - 0x70], 0x79);
            for offset in [
                0xd8, 0xe8, 0xfc, 0x10c, 0x204, 0x214, 0x32c, 0x33c, 0x450, 0x4ac, 0xca0, 0xcb0,
                0xcc0, 0x1fb0, 0x1fc0, 0x1fd0, 0x1fe0, 0x1ff8,
            ] {
                assert_eq!(vehicle.as_bytes()[offset], 0xb3);
            }
        }
        assert_eq!(services.allocations(), 0);
    }
    #[test]
    fn constructor_complete_cleanup_needs_no_init_and_cannot_replay() {
        let mut services = CarActorServices::new(7).unwrap();
        let mut state = car(3, 0xa5);
        state.construct(&mut services, || Ok(())).unwrap();
        let mut arena = ModelArena::default();
        state.destroy_derived(&mut services, &mut arena).unwrap();
        assert_eq!(services.allocations(), 0);
        assert!(state
            .destroy_derived(&mut services, &mut arena)
            .unwrap_err()
            .contains("AlreadyStarted"));
    }
    #[test]
    fn null_init_keeps_reached_prelude_then_explicit_cleanup() {
        let mut services = CarActorServices::new(7).unwrap();
        let mut state = car(4, 0xd7);
        state.construct(&mut services, || Ok(())).unwrap();
        let mut arena = ModelArena::default();
        assert_eq!(
            state.prepare_init(&mut services, &mut arena, None).unwrap(),
            0
        );
        let bytes = state.vehicle.as_ref().unwrap().as_bytes();
        assert_eq!(&bytes[0x21d8 - 0x70..0x21dc - 0x70], &[0; 4]);
        assert_eq!(&bytes[0x20bc - 0x70..0x20c0 - 0x70], &[0xd7; 4]);
        assert!(state.prepare_init(&mut services, &mut arena, None).is_err());
        state.destroy_derived(&mut services, &mut arena).unwrap();
        assert_eq!(services.allocations(), 0);
    }
    #[test]
    fn real_source_bridge_converts_owned_record_and_ignores_native_apply_rejection() {
        let mut services = CarActorServices::new(1).unwrap();
        let mut state = car(5, 0);
        state.construct(&mut services, || Ok(())).unwrap();
        let mut arena = ModelArena::default();
        state.prepare_init(&mut services, &mut arena, None).unwrap();
        // A complete synthetic packed record. Zero parameters reach the actual
        // Vehicle loader's first positive-value rejection; outer LoadData must
        // still return true after genuine conversion and parameter prefix writes.
        let packed = vec![0; 4385];
        let mut compressed = b"COMP".to_vec();
        compressed.extend(4385u32.to_le_bytes());
        compressed.extend((4385u32 + 13).to_le_bytes());
        compressed.push(0xff);
        compressed.extend(packed);
        let mut payload = 1u32.to_le_bytes().to_vec();
        payload.extend((compressed.len() as u32).to_le_bytes());
        payload.extend(compressed);
        let mut reader = crate::human_actor::ActorDataReader::new(&payload);
        assert_eq!(
            state.load_source(&mut services, &mut arena, &mut reader),
            Ok(true)
        );
        assert_eq!(reader.position(), payload.len());
        let source = state.source.as_ref().unwrap();
        assert_eq!(
            source.stage(),
            crate::car_state_source::CarSourceStage::Complete
        );
        assert!(source.compressed().is_none());
        assert!(source.decoder().output().is_none());
        assert_eq!(source.parameters().read(0, 4), Some([0; 4].as_slice()));
        let bytes = state.legacy_vehicle_storage().unwrap();
        assert_eq!(&bytes[0x20bc - 0x70..0x20c0 - 0x70], &[0; 4]);
        let mut repeated = crate::human_actor::ActorDataReader::new(&payload);
        assert_eq!(
            state.load_source(&mut services, &mut arena, &mut repeated),
            Ok(true)
        );
        state.destroy_derived(&mut services, &mut arena).unwrap();
        assert_eq!(services.allocations(), 0);
    }
    #[test]
    fn interrupted_decoder_retains_buffers_through_native_destructor_until_host_discard() {
        let mut services = CarActorServices::new(1).unwrap();
        let mut state = car(6, 0);
        state.construct(&mut services, || Ok(())).unwrap();
        let mut arena = ModelArena::default();
        state.prepare_init(&mut services, &mut arena, None).unwrap();
        // Original decoder publishes an allocation, then the declared input
        // end reaches outside this actual serialized buffer.
        let mut compressed = b"COMP".to_vec();
        compressed.extend(4u32.to_le_bytes());
        compressed.extend(14u32.to_le_bytes());
        compressed.push(0xff);
        let mut payload = 1u32.to_le_bytes().to_vec();
        payload.extend((compressed.len() as u32).to_le_bytes());
        payload.extend(compressed);
        let mut reader = crate::human_actor::ActorDataReader::new(&payload);
        assert!(state
            .load_source(&mut services, &mut arena, &mut reader)
            .is_err());
        assert_eq!(state.retained_source_allocation_count(), 2);
        state.destroy_derived(&mut services, &mut arena).unwrap();
        assert_eq!(state.retained_source_allocation_count(), 2);
        state.discard_source_host();
        assert_eq!(state.retained_source_allocation_count(), 0);
        assert!(state.legacy_vehicle_storage().is_some());
        assert_eq!(services.allocations(), 0);
    }
    #[test]
    fn mission_car_precision_inherits_active_flag_and_propagates_sticky_error_prefix() {
        use crate::native_precision::{current_precision, div, Pc24PrecisionState};
        let mut services = CarActorServices::new(1).unwrap();
        let mut outer = Pc24PrecisionState::new(true);
        outer.run(|| services.with_precision(|_| assert_eq!(current_precision(), Some(true))));
        assert!(outer.precision_raised());
        assert!(!services.precision.precision_raised());
        let mut outer = Pc24PrecisionState::new(false);
        let result: Result<(), &str> = outer.run(|| {
            let result = services.with_precision(|_| {
                assert_eq!(current_precision(), Some(false));
                assert_eq!(div(1., 3.).to_bits(), 0x3eaaaaab);
                Err("reached caller interruption")
            });
            assert_eq!(current_precision(), Some(true));
            result
        });
        assert_eq!(result, Err("reached caller interruption"));
        assert!(outer.precision_raised());
        assert!(!services.precision.precision_raised());
        assert_eq!(current_precision(), None);
    }
    #[test]
    fn standalone_car_precision_owns_fallback_and_restores_absent_tls() {
        use crate::native_precision::{current_precision, div};
        let mut services = CarActorServices::new(1).unwrap();
        assert_eq!(current_precision(), None);
        services.with_precision(|_| {
            assert_eq!(current_precision(), Some(false));
            div(1., 3.);
        });
        assert!(services.precision.precision_raised());
        assert_eq!(current_precision(), None);
        services.with_precision(|_| assert_eq!(current_precision(), Some(true)));
        assert_eq!(current_precision(), None);
    }

    #[test]
    fn arbitrary_constructor_and_null_init_fill_never_establishes_temporary_ownership() {
        for fill in [0, 0x3c, 0xa5, 0xd7] {
            let mut services = CarActorServices::new(1).unwrap();
            let mut state = car(7, fill);
            state.construct(&mut services, || Ok(())).unwrap();
            assert!(state.init_temporaries(&services).unwrap().is_empty());
            state
                .prepare_init(&mut services, &mut ModelArena::default(), None)
                .unwrap();
            assert!(state.init_temporaries(&services).unwrap().is_empty());
        }
    }
    #[test]
    fn script_speed_break_and_stop_latches_start_clear_and_store() {
        // Hand-derived: GetSpeed latch starts 0.0 m/s, break/force start clear.
        let mut state = car(9, 0xa5);
        assert_eq!(state.script_speed_mps(), 0.0);
        assert!(!state.break_motor());
        assert!(!state.force_stopped());
        state.set_script_speed_mps(10.0);
        assert_eq!(state.script_speed_mps(), 10.0);
        // 10.0 m/s * 3.6 = 36.0 km/h for CAR_GETSPEED.
        assert_eq!(state.script_speed_mps() * 3.6, 36.0);
        state.set_break_motor(true);
        assert!(state.break_motor());
        state.set_break_motor(false);
        assert!(!state.break_motor());
        state.apply_force_stop();
        assert!(state.force_stopped());
    }
    #[test]
    fn retired_vehicle_scope_never_reinterprets_stale_exhaust_or_frees_unrelated_heap() {
        let mut services = CarActorServices::new(1).unwrap();
        let mut state = car(8, 0);
        state.construct(&mut services, || Ok(())).unwrap();
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        for name in [b"BODY".as_slice(), b"EXHAUST1".as_slice()] {
            let key = arena
                .insert(
                    crate::frame_transform::I3dFrameState::dummy(),
                    Some(0),
                    name.to_vec(),
                    Vec::new(),
                    Some([[-1.; 3], [1.; 3]]),
                )
                .unwrap();
            arena.add_frame(model, key).unwrap();
            arena.release(key).unwrap();
            arena.link_frame(key, Some(model.root()), 0).unwrap();
        }
        let frame = arena.lookup_reference(model.root());
        let pointer = state
            .prepare_init(&mut services, &mut arena, Some(frame))
            .unwrap();
        let outcome = state
            .vehicle
            .as_mut()
            .unwrap()
            .init_prefix(
                &mut VehicleFrameBackend::new(&mut arena, &mut services.memory),
                pointer,
            )
            .unwrap();
        assert!(matches!(
            outcome,
            VehicleInitOutcome::UnavailableFrontier(_)
        ));
        let leases = state.init_temporaries(&services).unwrap();
        assert_eq!(leases.len(), 1);
        assert_eq!(leases[0].kind, CarInitTemporaryKind::Exhaust);
        // Arrange the native return boundary: its final free leaves Exhaust's
        // header intact. The later caller reuses the dead SEH state word.
        services.memory.free(leases[0].allocation_identity).unwrap();
        let unrelated = services
            .memory
            .allocate(leases[0].allocation_bytes)
            .unwrap();
        assert_ne!(unrelated, leases[0].allocation_identity);
        state
            .vehicle
            .as_mut()
            .unwrap()
            .live_tail_memory()
            .write_word_with_backend(&mut services.memory, INIT_STACK - 0x1d0 + 0x1c4, u32::MAX)
            .unwrap();
        assert!(state.init_temporaries(&services).is_err()); // No proof of return yet.
        state.vehicle_returned_initialized = true;
        assert!(state.init_temporaries(&services).unwrap().is_empty());
        state.discard_init_temporaries_host(&mut services).unwrap();
        assert!(services.memory.allocations().any(|(id, _)| id == unrelated));
        state.destroy_derived(&mut services, &mut arena).unwrap();
        services
            .memory
            .discard_host_allocation(unrelated, leases[0].allocation_bytes)
            .unwrap();
        assert_eq!(services.allocations(), 0);
        arena.close(model).unwrap();
    }
    #[test]
    fn door_open_request_stores_clamped_amount_and_rejects_negative() {
        // Hand-derived: OpenDoor (GAME 0x4cda20) keeps door/open01/unknown;
        // the script pre-clamps value * .01 at C_program.cpp:4928-4932.
        let mut state = car(10, 0xa5);
        assert!(state.door_open_requests().is_empty());
        assert_eq!(state.door_open_amount(1), None);
        state.open_door(1, 1.0, false).unwrap();
        state.open_door(1, 0.0, false).unwrap();
        assert_eq!(
            state.door_open_requests(),
            &[
                VehicleDoorOpenRequest {
                    door: 1,
                    open01: 1.0,
                    unknown: false
                },
                VehicleDoorOpenRequest {
                    door: 1,
                    open01: 0.0,
                    unknown: false
                },
            ]
        );
        assert_eq!(state.door_open_amount(1), Some(0.0));
        state.open_door(2, 2.5, true).unwrap();
        assert_eq!(state.door_open_amount(2), Some(1.0));
        state.open_door(3, -1.0, true).unwrap();
        assert_eq!(state.door_open_amount(3), Some(0.0));
        assert!(state.open_door(-1, 1.0, false).is_err());
    }
    #[test]
    fn window_store_round_trips_per_seat_with_bounds_errors() {
        // Hand-derived: OpenWindow/IsWindowOpen (GAME 0x4d7a80/0x4d7c80) keep
        // a per-seat flag; unaddressed seats error (C_human.cpp:4941-4965).
        let mut state = car(11, 0xa5);
        assert!(state.is_window_open(0).is_err());
        assert!(state.open_window(-1, true).is_err());
        assert!(state.is_window_open(-1).is_err());
        state.open_window(0, true).unwrap();
        assert_eq!(state.is_window_open(0), Ok(true));
        state.open_window(0, false).unwrap();
        assert_eq!(state.is_window_open(0), Ok(false));
        state.open_window(2, true).unwrap();
        assert_eq!(state.is_window_open(1), Ok(false));
        assert_eq!(state.is_window_open(2), Ok(true));
        assert!(state.is_window_open(3).is_err());
    }
    #[test]
    fn dynamic_coll_flags_start_clear_and_store_both_edges() {
        // Hand-derived: SetSpecialDynamicColls (GAME 0x4cdb10) and
        // SetDynamicCollsOn (GAME 0x4cdcc0) keep their flag stores at
        // C_Vehicle.h:551-553; wake-up/collider edges stay DEFERRED.
        let mut state = car(12, 0xa5);
        assert!(!state.special_dynamic_colls());
        assert!(!state.dynamic_colls_on());
        assert!(!state.dynamic_colls_unknown());
        assert!(state.set_special_dynamic_colls(true));
        assert!(state.special_dynamic_colls());
        assert!(!state.set_special_dynamic_colls(false));
        assert!(!state.special_dynamic_colls());
        state.set_dynamic_colls_on(true, true);
        assert!(state.dynamic_colls_on());
        assert!(state.dynamic_colls_unknown());
        state.set_dynamic_colls_on(false, false);
        assert!(!state.dynamic_colls_on());
        assert!(!state.dynamic_colls_unknown());
    }
    #[test]
    fn game_init_accessors_read_and_mutate_canonical_vehicle_and_car_offsets() {
        let mut services = CarActorServices::new(1).unwrap();
        let mut state = car(13, 0xa5);

        // Before construct(), vehicle storage is absent.
        assert!(!state.game_init_entered());
        assert_eq!(state.init_flags(), None);
        assert_eq!(state.model_name(), None);
        assert_eq!(state.num_seats(), 0);
        assert_eq!(state.seat_pos(0), None);
        assert_eq!(state.vehicle_size(false), None);
        assert_eq!(state.pivot_pos(false), None);
        assert!(state.set_init_flags(1).is_err());
        assert!(state.set_gear(1).is_err());
        assert!(state.set_cut_time(42).is_err());
        assert!(state.set_traffic_car(true).is_err());
        assert!(state.set_enter_protect_flag(true).is_err());
        assert!(state.set_detail_flags(0).is_err());

        state.set_game_init_entered(true);
        assert!(state.game_init_entered());
        state.set_game_init_entered(false);
        assert!(!state.game_init_entered());

        // Construct establishes canonical C_Vehicle / C_car storage.
        state.construct(&mut services, || Ok(())).unwrap();
        assert_eq!(state.init_flags(), Some(0));
        assert_eq!(state.model_name(), Some(b"".as_slice()));
        assert_eq!(state.num_seats(), 0);
        assert_eq!(state.detail_flags(), Some(0xdfff));
        assert_eq!(state.traffic_car(), Some(false));
        assert_eq!(state.cut_time(), Some(f32::from_bits(0x3ce5_6042)));

        // SetInitFlags writes vehicle + 0xc70 (car + 0xce0).
        state.set_init_flags(1).unwrap();
        assert_eq!(state.init_flags(), Some(1));
        let bytes = state.legacy_vehicle_storage().unwrap();
        assert_eq!(
            u32::from_le_bytes(bytes[0xc70..0xc74].try_into().unwrap()),
            1
        );

        // SetGear writes both gear (vehicle + 0x55c) and wanted_gear (vehicle + 0x560).
        state.set_gear(1).unwrap();
        assert_eq!(state.gear(), Some(1));
        assert_eq!(state.wanted_gear(), Some(1));

        // SetCutTime validates 5..=50 ms and stores ms * 0.001 at vehicle + 0xc24.
        assert_eq!(state.set_cut_time(4), Ok(false));
        assert_eq!(state.set_cut_time(51), Ok(false));
        assert_eq!(state.cut_time(), Some(f32::from_bits(0x3ce5_6042)));
        assert_eq!(state.set_cut_time(42), Ok(true));
        assert_eq!(state.cut_time(), Some(42.0_f32 * 0.001_f32));
        assert_eq!(state.set_cut_time(5), Ok(true));
        assert_eq!(state.cut_time(), Some(5.0_f32 * 0.001_f32));
        assert_eq!(state.set_cut_time(50), Ok(true));
        assert_eq!(state.cut_time(), Some(50.0_f32 * 0.001_f32));

        // SetTrafficCar writes car + 0x217d (vehicle + 0x210d).
        state.set_traffic_car(true).unwrap();
        assert_eq!(state.traffic_car(), Some(true));
        assert_eq!(state.legacy_vehicle_storage().unwrap()[0x210d], 1);
        state.set_traffic_car(false).unwrap();
        assert_eq!(state.traffic_car(), Some(false));

        // SetEnterProtect flag writes car + 0x20f4 (vehicle + 0x2084).
        state.set_enter_protect_flag(true).unwrap();
        assert_eq!(state.enter_protect_flag(), Some(true));
        assert_eq!(state.legacy_vehicle_storage().unwrap()[0x2084], 1);
        state.set_enter_protect_flag(false).unwrap();
        assert_eq!(state.enter_protect_flag(), Some(false));

        // SetDetailFlags writes vehicle + 0xc68 (car + 0xcd8).
        state.set_detail_flags(0).unwrap();
        assert_eq!(state.detail_flags(), Some(0));
        state.set_detail_flags(0x801).unwrap();
        assert_eq!(state.detail_flags(), Some(0x801));

        // Write synthetic model_name, vehicle_size, pivot_pos, and seats to verify readers.
        for (i, &b) in b"FORDTTUD\0".iter().enumerate() {
            state.write_vehicle_byte(0x211c + i as u32, b).unwrap();
        }
        assert_eq!(state.model_name(), Some(b"FORDTTUD".as_slice()));

        for (offset, vec3) in [
            (0x158u32, [1.8_f32, 1.5, 4.2]),
            (0x164, [2.0, 1.6, 4.4]),
            (0x170, [0.9, 0.2, 2.1]),
            (0x17c, [1.0, 0.3, 2.2]),
        ] {
            for (axis, value) in vec3.iter().enumerate() {
                state
                    .write_vehicle_word(offset + axis as u32 * 4, value.to_bits())
                    .unwrap();
            }
        }
        assert_eq!(state.vehicle_size(false), Some([1.8, 1.5, 4.2]));
        assert_eq!(state.vehicle_size(true), Some([2.0, 1.6, 4.4]));
        assert_eq!(state.pivot_pos(false), Some([0.9, 0.2, 2.1]));
        assert_eq!(state.pivot_pos(true), Some([1.0, 0.3, 2.2]));

        // Allocate synthetic seats (stride 0x24) and v_seats (stride 0xa0) and snapshot them.
        let seat_buf = services.memory.allocate(2 * 0x24).unwrap();
        for (i, pos) in [[0.5_f32, 0.8, 0.1], [-0.5, 0.8, 0.1]].iter().enumerate() {
            let base = seat_buf + i as u32 * 0x24;
            for (axis, value) in pos.iter().enumerate() {
                VehicleInitBackend::write_word(
                    &mut services.memory,
                    base + axis as u32 * 4,
                    value.to_bits(),
                )
                .unwrap();
            }
        }
        state.write_vehicle_word(0xca4, seat_buf).unwrap();
        state
            .write_vehicle_word(0xca8, seat_buf + 2 * 0x24)
            .unwrap();
        assert_eq!(state.num_seats(), 2);

        let v_seat_buf = services.memory.allocate(2 * 0xa0).unwrap();
        for (i, (pos, occ)) in [([0.4_f32, 0.7, 0.2], 1u8), ([-0.4, 0.7, 0.2], 0u8)]
            .iter()
            .enumerate()
        {
            let base = v_seat_buf + i as u32 * 0xa0;
            for (axis, value) in pos.iter().enumerate() {
                VehicleInitBackend::write_word(
                    &mut services.memory,
                    base + axis as u32 * 4,
                    value.to_bits(),
                )
                .unwrap();
            }
            VehicleInitBackend::write_byte(&mut services.memory, base + 0xc, *occ).unwrap();
        }
        state.write_vehicle_word(0x215c, v_seat_buf).unwrap();
        state
            .write_vehicle_word(0x2160, v_seat_buf + 2 * 0xa0)
            .unwrap();

        state.snapshot_seats(&mut services.memory);
        assert_eq!(state.seat_pos(0), Some([0.5, 0.8, 0.1]));
        assert_eq!(state.seat_pos(1), Some([-0.5, 0.8, 0.1]));
        assert_eq!(state.seat_pos(2), None);
        assert_eq!(state.v_seat_pos(0), Some([0.4, 0.7, 0.2]));
        assert_eq!(state.v_seat_occupied(0), Some(true));
        assert_eq!(state.v_seat_pos(1), Some([-0.4, 0.7, 0.2]));
        assert_eq!(state.v_seat_occupied(1), Some(false));
        assert_eq!(state.v_seat_pos(2), None);

        // Clean up synthetic heap allocations (also clean up vector pointers so destroy_derived works).
        services.memory.free(seat_buf).unwrap();
        services.memory.free(v_seat_buf).unwrap();
        state.write_vehicle_word(0xca4, 0).unwrap();
        state.write_vehicle_word(0xca8, 0).unwrap();
        state.write_vehicle_word(0x215c, 0).unwrap();
        state.write_vehicle_word(0x2160, 0).unwrap();
        let mut arena = ModelArena::default();
        state.destroy_derived(&mut services, &mut arena).unwrap();
        assert_eq!(services.allocations(), 0);
    }
}
