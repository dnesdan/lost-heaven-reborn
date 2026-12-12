//! The emitter-building loop of `C_car::LoadParticles` (Game.exe SHA-256
//! 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27, GAME
//! 0x41ca80; mafia-re c894500 game/vehicles/C_car.cpp:417-515, cross-checked
//! against the REA Ghidra listing ev_6b13868b6eeeae702f7813943af0a7a17f0e952c950ca71d5f6bbfd53a66d615
//! because the reference scores 95.79%). Each `particles.def` record gets
//! an emitter and a model from the driver, the model cache opens the
//! record's model, and the emitter duplicates the model's first child when
//! that is a visual, joins the mission scene's primary sector and takes the
//! record's parameters. Any other outcome releases both frames and keeps the
//! entry without an emitter. The caller hands the resulting local vector to
//! `C_Vehicle::SetParticles` (`CarActorServices::set_particles`).
//!
//! Every frame effect goes through the session's actual owners: the driver
//! (`CreateFrame` and `next_emitor_id`), the model arena, the model cache
//! (through the caller's `open_model`) and the Scene selected by
//! `C_Vehicle::SetScene` in `C_mission::Open`. A host error stops the loop
//! and hands back every frame it still holds; nothing is retried.
#![forbid(unsafe_code)]

use crate::{
    driver_scene::DriverSceneOwner,
    frame_emitor::ParticleParam,
    frame_transform::FrameKey,
    game_definition_tables::{DefinitionKind, GameDefinitionTables, ParticleDefinition},
    model_loading::{ModelArena, ModelError, ModelKey},
    native_transform::{fld_fstp_single_bits, ftol_low_word},
    scene_ownership::SceneKey,
    scene_resources::SceneResources,
};

/// One `S_VEH_PARTICLE` of the local vector (mafia-re c894500
/// game/vehicles/C_Vehicle.h:63-70), with its emitter as a typed frame.
/// `velocity`/`velocity_end` hold the stored float bits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct CarParticleEntry {
    pub emitter: Option<FrameKey>,
    pub velocity: [u32; 3],
    pub velocity_end: [u32; 3],
}

/// The model cache's `Open(model, name, 0, NULL, NULL, NULL)`, inlined in the
/// original. `Ok` carries the native result word (I3D_OK is 0); `Err` is a
/// host stop of the cache owner.
pub(crate) type CarParticleModelOpen<'o> =
    dyn FnMut(&mut ModelArena, ModelKey, &[u8]) -> Result<i32, String> + 'o;

/// The actual owners one `LoadParticles` call borrows.
pub(crate) struct CarParticleOwners<'a, 'o> {
    pub arena: &'a mut ModelArena,
    pub driver: &'a mut DriverSceneOwner,
    pub resources: &'a SceneResources,
    /// `C_Vehicle::scene`: the mission Scene `C_mission::Open` installs
    /// through `C_Vehicle::SetScene` before Init runs.
    pub scene: SceneKey,
    pub open_model: &'a mut CarParticleModelOpen<'o>,
}

/// A host stop inside the loop. `entries` is the local vector built so far
/// and `in_flight` the frames of the stopped record; all stay live.
#[derive(Debug)]
pub(crate) struct CarParticleLoadFailure {
    pub entries: Vec<CarParticleEntry>,
    pub in_flight: Vec<FrameKey>,
    pub detail: String,
}
impl CarParticleLoadFailure {
    /// Every live frame the interrupted call still holds, in creation order.
    pub(crate) fn retained_frames(&self) -> Vec<FrameKey> {
        self.entries
            .iter()
            .filter_map(|entry| entry.emitter)
            .chain(self.in_flight.iter().copied())
            .collect()
    }
}

/// Opaque colour words for PP_COLOR/PP_COLOR_END. The original passes
/// pointers to the record's `color`/`color_end` floats; these words are the
/// fields' record offsets and are only ever resolved against that record.
const COLOR_WORD: u32 = 0x8c;
const COLOR_END_WORD: u32 = 0x98;

/// Build the local `particles` vector of `LoadParticles` in native order: one
/// zeroed entry when `numOfGameParticles < 1`, otherwise one entry per
/// record. The caller passes the vector to SetParticles.
pub(crate) fn build_particle_entries(
    definitions: &GameDefinitionTables,
    owners: &mut CarParticleOwners<'_, '_>,
) -> Result<Vec<CarParticleEntry>, CarParticleLoadFailure> {
    let count = definitions.count(DefinitionKind::Particles);
    let mut entries = Vec::new();
    if count < 1 {
        entries.push(CarParticleEntry::default());
        return Ok(entries);
    }
    for index in 0..count {
        let Some(definition) = definitions.particle_definition(index) else {
            return Err(CarParticleLoadFailure {
                entries,
                in_flight: Vec::new(),
                detail: format!("particle definition {index} is outside the live table"),
            });
        };
        let mut entry = CarParticleEntry::default();
        match create_entry_emitter(definition, &mut entry, owners) {
            Ok(emitter) => entry.emitter = emitter,
            Err((in_flight, detail)) => {
                return Err(CarParticleLoadFailure {
                    entries,
                    in_flight,
                    detail: format!("particle definition {index}: {detail}"),
                })
            }
        }
        entries.push(entry);
    }
    Ok(entries)
}

type EntryStop = (Vec<FrameKey>, String);

/// One loop iteration. Ok(None) is the native null-emitter entry, reached
/// only after both frames were released.
fn create_entry_emitter(
    definition: ParticleDefinition<'_>,
    entry: &mut CarParticleEntry,
    owners: &mut CarParticleOwners<'_, '_>,
) -> Result<Option<FrameKey>, EntryStop> {
    // driver->CreateFrame(FRAME_EMITOR), then CreateFrame(FRAME_MODEL). The
    // host factories return an error instead of the native NULL, so the
    // original's `model && emitor` else-branch is not reachable here.
    let emitter = owners
        .driver
        .create_emitor_frame(owners.arena, owners.resources, owners.scene)
        .map_err(|error| (Vec::new(), format!("CreateFrame(FRAME_EMITOR): {error:?}")))?;
    let model = owners
        .driver
        .create_model_frame(owners.arena, owners.resources, owners.scene)
        .map_err(|error| {
            (
                vec![emitter],
                format!("CreateFrame(FRAME_MODEL): {error:?}"),
            )
        })?;
    let held = || vec![emitter, model.root()];
    let name = definition.name().ok_or_else(|| {
        (
            held(),
            "model name has no terminating NUL inside the particle table".into(),
        )
    })?;
    let opened = (owners.open_model)(owners.arena, model, name)
        .map_err(|error| (held(), format!("model_cache.Open: {error}")))?;
    let arena = &mut *owners.arena;
    let model_error = |step: &str| {
        let step = step.to_owned();
        move |error: ModelError| (held(), format!("{step}: {error:?}"))
    };
    // Only an exact I3D_OK reaches NumChildren and GetChild(0).
    let child = if opened == 0 {
        first_visual_child(arena, model.root()).map_err(|(step, error)| model_error(step)(error))?
    } else {
        None
    };
    let Some(child) = child else {
        // Every failure arm: model->Release(), then emitor->Release().
        arena
            .release(model.root())
            .map_err(model_error("model Release"))?;
        arena
            .release(emitter)
            .map_err(|error| (vec![emitter], format!("emitter Release: {error:?}")))?;
        return Ok(None);
    };
    configure_emitter(arena, emitter, child, owners.scene, definition, entry)
        .map_err(|(step, error)| (held(), format!("{step}: {error:?}")))?;
    arena
        .release(model.root())
        .map_err(model_error("model Release"))?;
    Ok(Some(emitter))
}

/// `NumChildren() != 0`, then `GetChild(0)` (the head of the child list,
/// the latest prepended) when its `GetType()` is FRAME_VISUAL.
fn first_visual_child(
    arena: &ModelArena,
    root: FrameKey,
) -> Result<Option<FrameKey>, (&'static str, ModelError)> {
    if arena
        .graph
        .frame_num_children_of(root)
        .map_err(|error| ("NumChildren", error.into()))?
        == 0
    {
        return Ok(None);
    }
    let Some(child) = arena
        .graph
        .child_at(root, 0)
        .map_err(|error| ("GetChild", error.into()))?
    else {
        return Ok(None);
    };
    Ok(arena
        .frame_is_native_visual(child)
        .map_err(|error| ("GetType", error))?
        .then_some(child))
}

/// `I3D_frame::Update` dispatches the emitter's UpdateV (LS3DF 0x3eb10)
/// inside its walk, which the arena walk does not. That UpdateV only drops
/// the cached sector, which only Tick sets, so its absence is checked here
/// instead of being assumed.
fn update_emitter(arena: &mut ModelArena, emitter: FrameKey) -> Result<(), ModelError> {
    if arena.emitor_sector_of(emitter)?.is_some() {
        return Err(ModelError::EmitorCleanupUnavailable(emitter));
    }
    arena.update_frame(emitter)
}

type StepError = (&'static str, ModelError);

fn configure_emitter(
    arena: &mut ModelArena,
    emitter: FrameKey,
    child: FrameKey,
    scene: SceneKey,
    definition: ParticleDefinition<'_>,
    entry: &mut CarParticleEntry,
) -> Result<(), StepError> {
    fn step<T>(name: &'static str, result: Result<T, ModelError>) -> Result<T, StepError> {
        result.map_err(|error| (name, error))
    }
    // The native result words of Duplicate, LinkTo and SetParam are ignored.
    step("Duplicate", arena.emitor_duplicate(emitter, Some(child)))?;
    step(
        "SetName",
        arena.set_frame_name(emitter, Some(b"Car_particle")),
    )?;
    // C_Vehicle::scene->GetPrimarySector(), read at this LinkTo.
    let sector = step("GetPrimarySector", arena.scene_primary_sector(scene))?;
    step("LinkTo", arena.link_frame(emitter, Some(sector.frame()), 0))?;
    // The inlined SetScale: store, rotation from the matrix unless the
    // quaternion is valid, then the flag update.
    step(
        "SetScale",
        arena
            .graph
            .assign_scale(emitter, [1.0; 3])
            .map_err(ModelError::from),
    )?;
    step(
        "SetDir",
        arena.set_frame_direction(emitter, [0.0, 0.0, 1.0], 0.0),
    )?;
    step("Update", update_emitter(arena, emitter))?;
    step("Reset", arena.emitor_reset(emitter))?;
    // I3DFloatAsInt goes through FLD/FSTP in the original listing; the bool
    // parameters push a dword whose low byte is 1.
    let float = |value: f32| fld_fstp_single_bits(value.to_bits());
    let vector = |value: [f32; 3]| value.map(float);
    let velocity = vector(definition.velocity());
    let velocity_end = vector(definition.velocity_end());
    let color = |word: u32| match word {
        COLOR_WORD => Some(definition.color()),
        COLOR_END_WORD => Some(definition.color_end()),
        _ => None,
    };
    let mut set = |param: ParticleParam, value: u32| {
        step(
            "SetParam",
            arena.emitor_set_param_with_crt_random(emitter, param, value, &color),
        )
        .map(|_| ())
    };
    set(
        ParticleParam::MaxParticles,
        definition.max_particles() as u32,
    )?;
    set(ParticleParam::Flags, definition.flags())?;
    set(ParticleParam::EmitTime, definition.emit_time())?;
    set(ParticleParam::EmitTimeRnd, definition.emit_time_rnd())?;
    set(ParticleParam::LifeTime, definition.life_time())?;
    set(ParticleParam::LifeTimeRnd, definition.life_time_rnd())?;
    set(ParticleParam::Grow1, float(definition.grow_1()))?;
    set(ParticleParam::Grow2, float(definition.grow_2()))?;
    set(ParticleParam::Scale, float(definition.scale()))?;
    set(ParticleParam::FadeIn, float(definition.fade_in()))?;
    set(ParticleParam::FadeOut, float(definition.fade_out()))?;
    set(ParticleParam::PosRnd, float(definition.pos_rnd()))?;
    // `(uint)dir_rnd` through __ftol, where the emitter reads float bits.
    set(
        ParticleParam::DirRnd,
        ftol_low_word(definition.dir_rnd()) as u32,
    )?;
    set(ParticleParam::VelocityX, velocity[0])?;
    set(ParticleParam::VelocityY, velocity[1])?;
    set(ParticleParam::VelocityZ, velocity[2])?;
    set(ParticleParam::VelocityWorld, 1)?;
    entry.velocity = velocity;
    set(ParticleParam::VelocityEndX, velocity_end[0])?;
    set(ParticleParam::VelocityEndY, velocity_end[1])?;
    set(ParticleParam::VelocityEndZ, velocity_end[2])?;
    set(ParticleParam::VelocityEndWorld, 1)?;
    entry.velocity_end = velocity_end;
    set(ParticleParam::RotSpeed1, float(definition.rot_speed_1()))?;
    set(ParticleParam::RotSpeed2, float(definition.rot_speed_2()))?;
    set(ParticleParam::DirTime, definition.dir_time())?;
    set(ParticleParam::DirTimeRnd, definition.dir_time_rnd())?;
    set(
        ParticleParam::DirTimeStray,
        float(definition.dir_time_stray()),
    )?;
    set(ParticleParam::Color, COLOR_WORD)?;
    set(ParticleParam::ColorEnd, COLOR_END_WORD)?;
    step("Update", update_emitter(arena, emitter))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        driver_scene::{
            tests::{screen, MissingImages},
            DriverSceneContext, NativeSceneSoundDriver,
        },
        frame_emitor::tests::quad_visual_source,
        itexture::{CpuTextureStorage, TextureResources},
        native_precision::Pc24PrecisionState,
    };

    /// A real driver-created mission Scene with its arena, the owners one
    /// LoadParticles call borrows.
    pub(crate) struct SceneFixture {
        pub arena: ModelArena,
        pub resources: SceneResources,
        pub driver: DriverSceneOwner,
        pub scene: SceneKey,
        _textures: TextureResources,
        _storage: CpuTextureStorage,
    }
    impl SceneFixture {
        pub(crate) fn new() -> Self {
            Pc24PrecisionState::default().run(|| {
                let mut arena = ModelArena::default();
                let mut resources = SceneResources::default();
                let mut textures = TextureResources::new().unwrap();
                let mut storage = CpuTextureStorage::default();
                let mut driver = DriverSceneOwner::default();
                let scene = driver
                    .create_scene(
                        &mut DriverSceneContext {
                            arena: &mut arena,
                            resources: &mut resources,
                            textures: &mut textures,
                            storage: &mut storage,
                        },
                        &mut screen(),
                        &mut MissingImages,
                        NativeSceneSoundDriver::Absent,
                    )
                    .unwrap();
                Self {
                    arena,
                    resources,
                    driver,
                    scene,
                    _textures: textures,
                    _storage: storage,
                }
            })
        }
        pub(crate) fn owners<'a, 'o>(
            &'a mut self,
            open_model: &'a mut CarParticleModelOpen<'o>,
        ) -> CarParticleOwners<'a, 'o> {
            CarParticleOwners {
                arena: &mut self.arena,
                driver: &mut self.driver,
                resources: &self.resources,
                scene: self.scene,
                open_model,
            }
        }
    }

    /// I3D_FILE_NOT_FOUND-style native failure word of the model cache.
    pub(crate) const OPEN_FAILED: i32 = -2147483641;

    /// Model cache stand-in over real arena loaders: `quad.i3d` holds one
    /// mesh visual, `dummy.i3d` one dummy, `empty.i3d` opens without
    /// children; every other name fails natively.
    pub(crate) fn fixture_open(
        arena: &mut ModelArena,
        model: ModelKey,
        name: &[u8],
    ) -> Result<i32, String> {
        let source = match name {
            b"quad.i3d" => quad_visual_source(0),
            b"dummy.i3d" => std::sync::Arc::new(lhr_assets::Model {
                materials: Vec::new(),
                frames: vec![crate::model_loading::tests::frame(6, None, [0.; 3])],
            }),
            b"empty.i3d" => return Ok(0),
            _ => return Ok(OPEN_FAILED),
        };
        arena
            .load_parsed_into_model(model, source)
            .map_err(|failure| format!("{:?}", failure.error))?;
        let root = std::env::temp_dir().join(format!(
            "lhr-car-particles-{}-{}",
            std::process::id(),
            crate::frame_lookup::incarnation()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let installation = lhr_assets::Installation::open(&root).unwrap();
        let loaded = arena.load_plain_visual_resources(model, &installation);
        std::fs::remove_dir_all(&root).unwrap();
        loaded.map_err(|error| format!("{error:?}"))?;
        Ok(0)
    }

    pub(crate) fn put(record: &mut [u8], offset: usize, word: u32) {
        record[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
    }

    /// One `particles.def` record naming `name`, with distinct field values.
    pub(crate) fn record(name: &[u8]) -> Vec<u8> {
        let mut record = vec![0u8; crate::game_definition_tables::PARTICLE_DEFINITION_STRIDE];
        record[..name.len()].copy_from_slice(name);
        for (offset, word) in [
            (0x20, 100),
            (0x24, 60),
            (0x28, 1000),
            (0x2c, 200),
            (0x30, 0.5f32.to_bits()),
            (0x34, 1.5f32.to_bits()),
            (0x38, 0.25f32.to_bits()),
            (0x3c, 2.9f32.to_bits()),
            (0x40, 7),
            (0x44, 8),
            (0x48, 0.125f32.to_bits()),
            (0x4c, 0.1f32.to_bits()),
            (0x50, 0.9f32.to_bits()),
            (0x54, 1f32.to_bits()),
            (0x58, (-2f32).to_bits()),
            (0x5c, 0x7f80_0001),
            (0x60, 4f32.to_bits()),
            (0x64, 5f32.to_bits()),
            (0x68, 6f32.to_bits()),
            (0x6c, 0x102),
            (0x70, 16),
            (0x7c, 3f32.to_bits()),
            (0x80, (-3f32).to_bits()),
            (0x84, 0.75f32.to_bits()),
            (0x8c, 0.2f32.to_bits()),
            (0x90, 0.3f32.to_bits()),
            (0x94, 0.4f32.to_bits()),
            (0x98, 0.6f32.to_bits()),
            (0x9c, 0.7f32.to_bits()),
            (0xa0, 0.8f32.to_bits()),
        ] {
            put(&mut record, offset, word);
        }
        record
    }

    pub(crate) fn definitions(names: &[&[u8]]) -> GameDefinitionTables {
        GameDefinitionTables::with_particle_table_for_test(
            names.iter().flat_map(|name| record(name)).collect(),
            names.len(),
        )
    }

    fn build(
        fixture: &mut SceneFixture,
        definitions: &GameDefinitionTables,
        opened: &mut Vec<Vec<u8>>,
    ) -> Result<Vec<CarParticleEntry>, CarParticleLoadFailure> {
        let mut open = |arena: &mut ModelArena, model: ModelKey, name: &[u8]| {
            opened.push(name.to_vec());
            fixture_open(arena, model, name)
        };
        Pc24PrecisionState::default()
            .run(|| build_particle_entries(definitions, &mut fixture.owners(&mut open)))
    }

    #[test]
    fn no_definitions_give_one_zero_entry_without_frames() {
        let mut fixture = SceneFixture::new();
        let live = fixture.arena.live_frame_count();
        let mut opened = Vec::new();
        let entries = build(&mut fixture, &GameDefinitionTables::default(), &mut opened).unwrap();
        assert_eq!(entries, [CarParticleEntry::default()]);
        assert!(opened.is_empty());
        assert_eq!(fixture.arena.live_frame_count(), live);
        assert_eq!(fixture.driver.next_emitor_id(), 0);
    }

    #[test]
    fn failed_open_missing_children_and_non_visual_child_release_both_frames() {
        let mut fixture = SceneFixture::new();
        let live = fixture.arena.live_frame_count();
        let random = fixture.arena.light_random.state();
        let mut opened = Vec::new();
        let names: [&[u8]; 3] = [b"missing.i3d", b"empty.i3d", b"dummy.i3d"];
        let entries = build(&mut fixture, &definitions(&names), &mut opened).unwrap();
        assert_eq!(opened, names.map(<[u8]>::to_vec));
        // Null-emitter entries keep their zeroed velocities.
        assert_eq!(entries, [CarParticleEntry::default(); 3]);
        assert_eq!(fixture.arena.live_frame_count(), live);
        // Each emitter consumed its driver id before it was released.
        assert_eq!(fixture.driver.next_emitor_id(), 3);
        assert_eq!(fixture.arena.light_random.state(), random);
    }

    #[test]
    fn visual_child_configures_the_emitter_in_native_order() {
        let mut fixture = SceneFixture::new();
        let live = fixture.arena.live_frame_count();
        assert_eq!(fixture.arena.light_random.state(), 1);
        let mut opened = Vec::new();
        let entries = build(&mut fixture, &definitions(&[b"quad.i3d"]), &mut opened).unwrap();
        let [entry] = entries[..] else {
            panic!("{entries:?}")
        };
        let emitter = entry.emitter.unwrap();
        // Only the emitter outlives the call; the model and its child go.
        assert_eq!(fixture.arena.live_frame_count(), live + 1);
        let arena = &fixture.arena;
        assert_eq!(arena.frame(emitter).unwrap().name_bytes, b"Car_particle");
        let sector = arena.scene_primary_sector(fixture.scene).unwrap();
        assert_eq!(
            arena.graph.frame_parent_key(emitter).unwrap(),
            Some(sector.frame())
        );
        assert_eq!(arena.graph.frame_scale(emitter).unwrap(), [1.0; 3]);
        let state = arena.emitor_state(emitter).unwrap();
        assert!(state.mesh.is_some());
        assert_eq!(state.id, 0);
        assert_eq!(state.sector, None);
        let param = |param: ParticleParam| arena.emitor_get_param(emitter, param as u32).unwrap();
        assert_eq!(param(ParticleParam::MaxParticles), 16);
        assert_eq!(param(ParticleParam::Flags), 0x102);
        assert_eq!(
            [
                param(ParticleParam::EmitTime),
                param(ParticleParam::EmitTimeRnd),
                param(ParticleParam::LifeTime),
                param(ParticleParam::LifeTimeRnd),
                param(ParticleParam::DirTime),
                param(ParticleParam::DirTimeRnd),
            ],
            [100, 60, 1000, 200, 7, 8]
        );
        assert_eq!(
            [
                ParticleParam::Grow1,
                ParticleParam::Grow2,
                ParticleParam::Scale,
                ParticleParam::FadeIn,
                ParticleParam::FadeOut,
                ParticleParam::PosRnd,
                ParticleParam::RotSpeed1,
                ParticleParam::RotSpeed2,
                ParticleParam::DirTimeStray,
            ]
            .map(|selector| f32::from_bits(param(selector))),
            [0.5, 1.5, 0.75, 0.1, 0.9, 0.25, 3.0, -3.0, 0.125]
        );
        // `(uint)2.9` through __ftol is the word 2, read back as float bits.
        assert_eq!(param(ParticleParam::DirRnd), 2);
        // FLD/FSTP quiets the signalling NaN in both the emitter and entry.
        let velocity = [1f32.to_bits(), (-2f32).to_bits(), 0x7fc0_0001];
        assert_eq!(entry.velocity, velocity);
        assert_eq!(
            [
                param(ParticleParam::VelocityX),
                param(ParticleParam::VelocityY),
                param(ParticleParam::VelocityZ),
            ],
            velocity
        );
        assert_eq!(entry.velocity_end, [4f32, 5., 6.].map(f32::to_bits));
        assert_eq!(param(ParticleParam::VelocityWorld), 1);
        assert_eq!(param(ParticleParam::VelocityEndWorld), 1);
        assert_eq!(state.color, [0.2, 0.3, 0.4]);
        assert_eq!(state.color_end, [0.6, 0.7, 0.8]);
        // EMITOR_TIME_RND drew one sample from the LS3DF CRT stream.
        assert_eq!(fixture.arena.light_random.state(), 214_013 + 2_531_011);
        // MAX_PARTICLES (and its SetOn reset) ran before EMIT_TIME_RND: the
        // countdown keeps trunc(RandFloat(41) * 60 + 100) = 100 instead of
        // the 0 a later SetOn would leave, the emitter is on and has emitted
        // nothing.
        let sample = crate::native_transform::rand_float_sample(41).unwrap();
        assert_eq!(state.emit_countdown, (sample * 60.0 + 100.0) as u32);
        assert_eq!(state.emit_countdown, 100);
        assert_eq!(state.num_emitted, 0);
        assert_ne!(
            arena.state(emitter).unwrap().flags & crate::frame_emitor::FRMFLAGS_ON,
            0
        );
        assert_eq!(fixture.driver.next_emitor_id(), 1);
    }

    #[test]
    fn host_stops_hand_back_every_live_frame() {
        let mut fixture = SceneFixture::new();
        let live = fixture.arena.live_frame_count();
        // A name without NUL inside the table stops after both CreateFrames.
        let mut unterminated = record(b"");
        unterminated[..0x20].fill(b'x');
        unterminated.truncate(crate::game_definition_tables::PARTICLE_DEFINITION_STRIDE);
        unterminated.iter_mut().for_each(|byte| *byte |= 1);
        let mut table = record(b"quad.i3d");
        table.extend(unterminated);
        let stopping = GameDefinitionTables::with_particle_table_for_test(table, 2);
        let mut opened = Vec::new();
        let failure = build(&mut fixture, &stopping, &mut opened).unwrap_err();
        assert!(
            failure.detail.contains("definition 1"),
            "{}",
            failure.detail
        );
        assert_eq!(failure.entries.len(), 1);
        assert_eq!(failure.in_flight.len(), 2);
        let frames = failure.retained_frames();
        assert_eq!(frames.len(), 3);
        assert_eq!(fixture.arena.live_frame_count(), live + 3);
        for frame in frames {
            assert!(fixture.arena.frame(frame).is_ok());
        }

        // A cache host stop keeps the opened model and its emitter alive.
        let mut fixture = SceneFixture::new();
        let mut open = |_: &mut ModelArena, _: ModelKey, _: &[u8]| Err("cache stop".to_owned());
        let failure = Pc24PrecisionState::default().run(|| {
            build_particle_entries(&definitions(&[b"quad.i3d"]), &mut fixture.owners(&mut open))
                .unwrap_err()
        });
        assert!(failure.detail.contains("cache stop"), "{}", failure.detail);
        assert!(failure.entries.is_empty());
        assert_eq!(failure.retained_frames().len(), 2);
    }
}
