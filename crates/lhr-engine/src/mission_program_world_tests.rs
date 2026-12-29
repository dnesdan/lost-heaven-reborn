//! Actual scene/AE20/AE50 owners, not a second program or mock lookup world.
use super::*;
#[path = "actor_program_dispatch_tests.rs"]
mod embedded_dispatch;
use crate::driver_scene::{
    DriverSceneContext, DriverSceneOwner, DriverSceneScreen, NativeSceneSoundDriver,
};
#[allow(unused_imports)]
use crate::entity_actor::EntityProcessState;
use crate::game_loadsave_lifecycle::{FreerideProfile, FreerideState};
use crate::itexture::{CpuTextureStorage, TextureImageError, TextureImageSource, TextureResources};
use crate::mission_scene_loading::MissionSceneLoader;
use crate::original_data_chunk::chunk;
use crate::original_program::{
    ProgramSliceReader, RuntimeEffect, RuntimeReferenceSlot, RuntimeStage,
};
use crate::program_parameters::ScalarParameter;
use crate::scene_resources::{SceneResources, SceneScreen};
use crate::traffic_generator::TrafficGeneratorRatios;

struct Screen;
impl SceneScreen for Screen {
    type Error = ();
    fn screen_sx(&mut self) -> Result<i32, ()> {
        Ok(64)
    }
    fn screen_sy(&mut self) -> Result<i32, ()> {
        Ok(64)
    }
}
impl DriverSceneScreen for Screen {
    fn viewport_rectangle(&mut self) -> Result<[i32; 4], ()> {
        Ok([0, 0, 64, 64])
    }
}
struct Images;
impl TextureImageSource for Images {
    fn read_image(&mut self, _: &[u8]) -> Result<Vec<u8>, TextureImageError> {
        Err(TextureImageError::Missing)
    }
}
#[derive(Default)]
struct Effects {
    events: Vec<RuntimeEffect>,
    fail: Option<RuntimeEffect>,
    /// The fixture game's `act_state_changed`, lent to SetActState.
    act_state_changed: bool,
}
impl RuntimeBackend for Effects {
    fn game_act_state_changed(&mut self) -> Option<&mut bool> {
        Some(&mut self.act_state_changed)
    }
    fn effect(
        &mut self,
        _: RuntimeView<'_>,
        effect: RuntimeEffect,
        _: Option<&ScalarParameter>,
    ) -> Result<(), String> {
        self.events.push(effect);
        if self.fail == Some(effect) {
            return Err("required fixture effect unavailable".into());
        }
        Ok(())
    }
}
fn locales() -> ProgramWorldLocales {
    ProgramWorldLocales {
        game_default_c_locale: true,
        ls3df_default_c_locale: true,
    }
}
#[derive(Default)]
struct Diagnostic {
    calls: usize,
    redirect: Option<(ActorReferenceId, FrameKey, ActorReferenceId)>,
    panic: bool,
    missing_backing: bool,
    redirect_scene: Option<FrameReferenceId>,
}
impl MissionProgramDiagnostic for Diagnostic {
    fn message_beep(
        &mut self,
        world: &mut ActorWorld,
        arena: &mut ModelArena,
        mut fields: RuntimeView<'_>,
        owner: &mut Option<ActorReferenceId>,
        scene: &mut FrameReferenceId,
        argument: i32,
    ) -> Result<(), LookupError> {
        assert_eq!(argument, -1);
        self.calls += 1;
        if let Some(reference) = self.redirect_scene {
            *scene = reference;
        }
        if let Some((replacement, frame, removed)) = self.redirect {
            fields.set_program_counter(3);
            *fields.actor_count = 2;
            *fields.actors = (!self.missing_backing)
                .then(|| vec![RuntimeReferenceSlot::Empty; 2].into_boxed_slice());
            *owner = Some(replacement);
            assert!(world.unload_actor(Some(removed)));
            arena.set_frame_name(frame, Some(b"changed")).unwrap();
        }
        if self.panic {
            panic!("actual mission diagnostic mutation then unwind");
        }
        Ok(())
    }
}
fn program_record(name: &[u8], source: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0];
    bytes.extend((name.len() as u32).to_le_bytes());
    bytes.extend(name);
    bytes.extend((source.len() as u32).to_le_bytes());
    bytes.extend(source);
    bytes
}
struct Fixture {
    arena: ModelArena,
    scene: SceneKey,
    scene_reference: FrameReferenceId,
    loader: MissionSceneLoader,
    driver: DriverSceneOwner,
    resources: SceneResources,
    textures: TextureResources,
    storage: CpuTextureStorage,
    roots: [FrameKey; 3],
    actors: [ActorReferenceId; 3],
    effects: Effects,
}
impl Fixture {
    fn new(programs: &[(&[u8], &[u8])]) -> Self {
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
                &mut Screen,
                &mut Images,
                NativeSceneSoundDriver::Absent,
            )
            .unwrap();
        let scene_reference = arena.lookup_reference(scene.root());
        let primary = arena.scene(scene).unwrap().sectors[0];
        let names = [b"alpha".as_slice(), b"beta", b"chcipnuti chlapka"];
        let roots = std::array::from_fn(|index| {
            let model = arena.create_model().unwrap();
            arena
                .set_frame_name(model.root(), Some(names[index]))
                .unwrap();
            arena.scene_add_frame(scene, model.root()).unwrap();
            arena
                .link_frame(model.root(), Some(primary.frame()), 0)
                .unwrap();
            arena.release(model.root()).unwrap();
            model.root()
        });
        let actor_records: Vec<_> = names
            .iter()
            .map(|name| {
                let mut name = name.to_vec();
                name.push(0);
                chunk(
                    0xae21,
                    &[chunk(0xae23, &name), chunk(0xae22, &1u32.to_le_bytes())].concat(),
                )
            })
            .collect();
        let programs: Vec<_> = programs
            .iter()
            .map(|(name, source)| chunk(0xae51, &program_record(name, source)))
            .collect();
        let source = chunk(
            0x4c53,
            &[
                chunk(1, &[5, 0, 1, 0]),
                chunk(0xae20, &actor_records.concat()),
                chunk(0xae50, &programs.concat()),
            ]
            .concat(),
        );
        let mut loader = MissionSceneLoader::new(&arena, scene)
            .map_err(|error| error.detail)
            .unwrap();
        loader
            .load_prefix(
                &mut driver,
                &mut arena,
                &resources,
                &mut Screen,
                crate::game_camera_projection::GameCameraProjection {
                    global_mode: 0,
                    screen_flag_46f4: false,
                },
                &source,
            )
            .unwrap();
        let actors: Vec<_> = loader
            .content
            .actors
            .world
            .source(ActorSource::Primary)
            .iter()
            .copied()
            .map(Option::unwrap)
            .collect();
        let actors = actors.try_into().unwrap();
        Self {
            arena,
            scene,
            scene_reference,
            loader,
            driver,
            resources,
            textures,
            storage,
            roots,
            actors,
            effects: Default::default(),
        }
    }
    fn init(&mut self) {
        self.loader
            .content
            .global_program_game_init(&mut self.effects)
            .unwrap();
    }
    fn add_named_sector(&mut self, parent: FrameKey, name: &[u8]) -> FrameKey {
        let frame = self.arena.create_sector_frame().unwrap().frame();
        self.arena.set_frame_name(frame, Some(name)).unwrap();
        self.arena.scene_add_frame(self.scene, frame).unwrap();
        self.arena.link_frame(frame, Some(parent), 0).unwrap();
        self.arena.release(frame).unwrap();
        frame
    }
    fn process_with_vehicle_sectors(&mut self, sectors: &mut VehicleSectorStatics) {
        self.loader
            .content
            .process_program_in_world(
                0,
                7,
                &mut DispatchBudget::new(32).unwrap(),
                &mut MissionProgramWorldContext::new(
                    &mut self.arena,
                    &mut self.scene_reference,
                    &mut self.effects,
                    &mut Diagnostic::default(),
                    locales(),
                )
                .with_vehicle_sectors(sectors),
            )
            .unwrap();
    }
    fn run_named(
        &mut self,
        name: &[u8],
        game: &mut GamePrograms,
        budget: &mut DispatchBudget,
    ) -> Result<NamedGlobalProgramOutcome, NamedGlobalProgramError> {
        self.loader.content.global_program_run_in_world(
            name,
            game,
            budget,
            &mut MissionProgramWorldContext::new(
                &mut self.arena,
                &mut self.scene_reference,
                &mut self.effects,
                &mut Diagnostic::default(),
                locales(),
            ),
        )
    }
    fn process(
        &mut self,
        index: usize,
        diagnostic: &mut Diagnostic,
    ) -> Result<(), MissionGlobalProgramError> {
        self.loader.content.process_program_in_world(
            index,
            7,
            &mut DispatchBudget::new(32).unwrap(),
            &mut MissionProgramWorldContext::new(
                &mut self.arena,
                &mut self.scene_reference,
                &mut self.effects,
                diagnostic,
                locales(),
            ),
        )
    }
    fn finish(mut self) {
        if self.loader.content.programs().iter().all(|program| {
            program.runtime().is_some_and(|runtime| {
                matches!(
                    runtime.stage,
                    RuntimeStage::Ready | RuntimeStage::ProcessInterrupted
                )
            })
        }) {
            self.loader
                .content
                .global_program_game_done(&mut self.effects)
                .unwrap();
        }
        self.loader
            .content
            .discard_global_program_runtimes_host()
            .unwrap();
        self.loader
            .content
            .discard_terminal(&mut self.arena)
            .unwrap();
        assert_eq!(self.loader.content.live_allocation_count(), 0);
        self.resources
            .close_constructed_scene(
                &mut self.arena,
                self.scene,
                &mut self.textures,
                &mut self.storage,
            )
            .unwrap();
        self.driver
            .release_scene(
                &mut DriverSceneContext {
                    arena: &mut self.arena,
                    resources: &mut self.resources,
                    textures: &mut self.textures,
                    storage: &mut self.storage,
                },
                self.scene,
            )
            .unwrap();
        self.driver.release_empty_registry_storage().unwrap();
        assert_eq!(self.arena.live_frame_count(), 0);
    }
}

#[test]
fn traffic_sector_sound_selects_the_primary_root_then_the_first_depth_first_hit() {
    let source = b"commandblock 1\n\
        settraffsectorsnd \"Primary sector\"\n\
        settraffsectorsnd \"Town Hub\"\n\
        settraffsectorsnd \"PRIMARY SECTOR\"\n\
        settraffsectorsnd \"town hub\"\n\
        commandblock 0";
    let mut fixture = Fixture::new(&[(b"main", source)]);
    let primary = fixture
        .arena
        .scene_primary_sector(fixture.scene)
        .unwrap()
        .frame();
    let later_model = fixture.roots[0];
    let first_model = fixture.roots[2];
    fixture
        .arena
        .set_frame_name(first_model, Some(b"Town Hub"))
        .unwrap();
    fixture.add_named_sector(later_model, b"Town Hub");
    let shadowed_root = fixture.add_named_sector(first_model, b"Primary sector");
    let first_hit = fixture.add_named_sector(shadowed_root, b"Town Hub");
    fixture.init();
    let mut sectors = VehicleSectorStatics::default();
    fixture.process_with_vehicle_sectors(&mut sectors);
    assert_eq!(sectors.sound_sectors(), &[primary, first_hit]);
    assert!(sectors.light_sectors().is_empty());
    assert_eq!(
        fixture.loader.content.programs()[0]
            .runtime()
            .unwrap()
            .fields
            .program_counter(),
        6
    );
    fixture.finish();
}

#[test]
fn traffic_sector_sound_requires_the_full_name_and_ignores_other_types_and_backdrop() {
    let source = b"settraffsectorsnd \"Primary sector\"\n\
        settraffsectorsnd \"Tunnel\"\n\
        settraffsectorsnd \"alpha\"\n\
        settraffsectorsnd \"Backdrop sector\"\n\
        settraffsectorsnd \"Absent\"\n\
        settraffsectorsnd \"CITY.TUNNEL\"";
    let mut fixture = Fixture::new(&[(b"main", source)]);
    let primary = fixture
        .arena
        .scene_primary_sector(fixture.scene)
        .unwrap()
        .frame();
    let backdrop = fixture
        .arena
        .scene_backdrop_sector(fixture.scene)
        .unwrap()
        .frame();
    fixture.add_named_sector(backdrop, b"alpha");
    let tunnel = fixture.add_named_sector(primary, b"Tunnel");
    fixture.arena.set_frame_model_name(tunnel, b"City").unwrap();
    fixture.init();
    let mut sectors = VehicleSectorStatics::default();
    for name in [
        "Primary sector",
        "Tunnel",
        "alpha",
        "Backdrop sector",
        "Absent",
    ] {
        fixture.process_with_vehicle_sectors(&mut sectors);
        assert_eq!(sectors.sound_sectors(), &[primary], "after {name}");
    }
    fixture.process_with_vehicle_sectors(&mut sectors);
    assert_eq!(sectors.sound_sectors(), &[primary, tunnel]);
    assert!(sectors.light_sectors().is_empty());
    fixture.finish();
}

#[test]
fn traffic_sector_sound_needs_the_vehicle_owner_only_on_a_hit() {
    let source = b"settraffsectorsnd \"Absent\"\nsettraffsectorsnd \"Primary sector\"";
    let mut fixture = Fixture::new(&[(b"main", source)]);
    fixture.init();
    let mut diagnostic = Diagnostic::default();
    fixture.process(0, &mut diagnostic).unwrap();
    let error = fixture.process(0, &mut diagnostic).unwrap_err();
    assert!(
        matches!(error, MissionGlobalProgramError::Runtime(RuntimeError::Scheduler(detail)) if detail.contains("vehicle sound sector owner unavailable"))
    );
    let runtime = fixture.loader.content.programs()[0].runtime().unwrap();
    assert_eq!(runtime.fields.program_counter(), 1);
    assert_eq!(runtime.stage, RuntimeStage::ProcessInterrupted);
    fixture.finish();
}

#[test]
fn act_setstate_through_the_lookup_backend_raises_the_game_flag() {
    let mut f = Fixture::new(&[(
        b"main",
        b"commandblock 1\ndim_act 1\nfindactor 0,\"alpha\"\nact_setstate 0,inactive\ncommandblock 0",
    )]);
    f.init();
    let world = &f.loader.content.actors.world;
    assert_eq!(world.state(f.actors[0]).unwrap().act_state(), 0);
    assert!(!f.effects.act_state_changed);
    // CMD_ACT_SETSTATE through LookupRuntimeBackend reaches SetActState
    // (GAME 0x406da0) with the game's act_state_changed lent.
    f.process(0, &mut Diagnostic::default()).unwrap();
    let world = &f.loader.content.actors.world;
    assert_eq!(world.state(f.actors[0]).unwrap().act_state(), 1);
    assert!(f.effects.act_state_changed);
    f.finish();
}

#[test]
fn scene_source_globals_lookup_their_actual_loaded_actors_and_frames() {
    let mut f = Fixture::new(&[(b"main", b"commandblock 1\ndim_act 1\ndim_frm 2\nfindactor 0,\"alpha\"\nfindframe 0,\"beta\"\nfindframe 1,\"missing\"\ncommandblock 0")]);
    let source = f.loader.content.programs()[0]
        .source()
        .unwrap()
        .bytes
        .clone();
    f.init();
    f.process(0, &mut Diagnostic::default()).unwrap();
    let fields = &f.loader.content.programs()[0].runtime().unwrap().fields;
    assert_eq!(
        fields.actors.as_ref().unwrap()[0].reference(),
        Ok(Some(&f.actors[0]))
    );
    assert_eq!(
        fields.frames.as_ref().unwrap()[0].reference(),
        Ok(Some(&f.arena.lookup_reference(f.roots[1])))
    );
    assert_eq!(fields.frames.as_ref().unwrap()[1].reference(), Ok(None));
    assert_eq!(fields.program_counter(), 7);
    assert_eq!(
        f.loader.content.programs()[0].source().unwrap().bytes,
        source
    );
    let crate::actor_frames::FrameUserData::ActorRecord(record) =
        f.arena.user_data(f.roots[0]).unwrap()
    else {
        panic!("actual source actor record")
    };
    assert_eq!(
        f.arena.actor_data_record(record).unwrap(),
        Some(f.actors[0])
    );
    f.finish();
}

#[test]
fn diagnostic_mutates_actual_scene_world_and_instruction_before_lookup_rereads() {
    let mut f = Fixture::new(&[(b"main", b"dim_frm 1\ndim_act 1\nfindactor 0,\"unread\"\nfindactor 1,\"changed\"\nfindframe 0,\"changed\"")]);
    f.loader.content.programs[0]
        .set_owner(Some(f.actors[2]))
        .unwrap();
    f.init();
    let mut diagnostic = Diagnostic {
        redirect: Some((f.actors[1], f.roots[1], f.actors[0])),
        ..Default::default()
    };
    f.process(0, &mut diagnostic).unwrap();
    f.process(0, &mut diagnostic).unwrap();
    f.process(0, &mut diagnostic).unwrap();
    let runtime = f.loader.content.programs()[0].runtime().unwrap();
    assert_eq!(runtime.fields.program_counter(), 4);
    assert_eq!(runtime.fields.actor_count, 2);
    assert_eq!(
        runtime.fields.actors.as_ref().unwrap()[1].reference(),
        Ok(Some(&f.actors[1]))
    );
    assert_eq!(f.loader.content.programs()[0].owner(), Some(f.actors[1]));
    assert_eq!(f.arena.frame(f.roots[1]).unwrap().name_bytes, b"changed");
    assert!(!f
        .loader
        .content
        .actors
        .world
        .source(ActorSource::Primary)
        .contains(&Some(f.actors[0])));
    f.process(0, &mut diagnostic).unwrap();
    assert_eq!(
        f.loader.content.programs()[0]
            .runtime()
            .unwrap()
            .fields
            .frames
            .as_ref()
            .unwrap()[0]
            .reference(),
        Ok(Some(&f.arena.lookup_reference(f.roots[1])))
    );
    assert_eq!(diagnostic.calls, 1);
    f.finish();
}

#[test]
fn diagnostic_unwind_retains_scene_world_and_runtime_mutations_without_replay() {
    let mut f = Fixture::new(&[(
        b"main",
        b"dim_frm 1\ndim_act 1\nfindactor 0,\"unread\"\nfindactor 1,\"changed\"",
    )]);
    f.loader.content.programs[0]
        .set_owner(Some(f.actors[2]))
        .unwrap();
    f.init();
    let mut diagnostic = Diagnostic {
        redirect: Some((f.actors[1], f.roots[1], f.actors[0])),
        panic: true,
        redirect_scene: Some(
            f.arena
                .lookup_reference(f.arena.scene(f.scene).unwrap().sectors[0].frame()),
        ),
        ..Default::default()
    };
    f.process(0, &mut diagnostic).unwrap();
    f.process(0, &mut diagnostic).unwrap();
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(
        || f.process(0, &mut diagnostic)
    ))
    .is_err());
    let runtime = f.loader.content.programs()[0].runtime().unwrap();
    assert_eq!(runtime.stage, RuntimeStage::ProcessInterrupted);
    assert_eq!(
        (
            runtime.fields.program_counter(),
            runtime.fields.actor_count,
            runtime.fields.elapsed
        ),
        (3, 2, 7)
    );
    assert_eq!(f.loader.content.programs()[0].owner(), Some(f.actors[1]));
    assert_eq!(f.arena.frame(f.roots[1]).unwrap().name_bytes, b"changed");
    assert!(!f
        .loader
        .content
        .actors
        .world
        .source(ActorSource::Primary)
        .contains(&Some(f.actors[0])));
    assert!(f.process(0, &mut diagnostic).is_err());
    assert_eq!(diagnostic.calls, 1);
    assert_eq!(f.scene_reference, diagnostic.redirect_scene.unwrap());
    f.finish();
}

#[test]
fn freeride_traffic_setup_preserves_densities_below_extreme() {
    check_freeride_traffic_setup(Some(2));
}

#[test]
fn freeride_traffic_setup_applies_densities_at_extreme() {
    check_freeride_traffic_setup(Some(3));
}

#[test]
fn freeride_traffic_setup_treats_unlock_level_as_unsigned() {
    check_freeride_traffic_setup(Some(0x8000_0000));
}

#[test]
fn freeride_traffic_setup_without_profile_stops_before_mutating_traffic() {
    check_freeride_traffic_setup(None);
}

fn check_freeride_traffic_setup(freeride_enabled: Option<u32>) {
    let mut fixture = Fixture::new(&[(
        b"main",
        b"commandblock 1\nfreeride_traffsetup\nuse_lightcache\ncommandblock 0",
    )]);
    fixture.init();
    fixture.effects.events.clear();

    let selection = FreerideState {
        traffic_density: -0.0,
        pedestrian_density: f32::from_bits(1),
        police_density: f32::from_bits(0x7f80_1234),
        ..FreerideState::default()
    };
    let profile = freeride_enabled.map(|freeride_enabled| FreerideProfile {
        freeride_enabled,
        race_cars: 0x35,
        freeride_cars: 0x400,
    });
    let mut steal_cars = 0x5a;
    let seeded_ratios = TrafficGeneratorRatios {
        all_bits: 0.8125_f32.to_bits(),
        police_bits: 0.875_f32.to_bits(),
    };
    let mut ratios = seeded_ratios;
    let tuning = fixture.loader.content.actors.world.traffic_tuning_mut();
    tuning.set_elems_coeff_bits(0.125_f32.to_bits());
    tuning.set_mafian_coeff_bits(0.375_f32.to_bits());
    tuning.set_police_coeff_bits(0.625_f32.to_bits());
    let seeded_tuning = tuning.clone();
    let mut budget = DispatchBudget::new(4).unwrap();

    let result = fixture.loader.content.process_program_in_world(
        0,
        7,
        &mut budget,
        &mut MissionProgramWorldContext::new(
            &mut fixture.arena,
            &mut fixture.scene_reference,
            &mut fixture.effects,
            &mut Diagnostic::default(),
            locales(),
        )
        .with_freeride_traffic(profile.as_ref(), &selection, &mut steal_cars, &mut ratios),
    );

    let runtime = fixture.loader.content.programs()[0].runtime().unwrap();
    let tuning = fixture.loader.content.actors.world.traffic_tuning();
    let mut expected_tuning = seeded_tuning;
    let mut expected_ratios = seeded_ratios;
    if matches!(freeride_enabled, Some(3 | 0x8000_0000)) {
        expected_tuning.set_elems_coeff_bits(selection.traffic_density.to_bits());
        expected_tuning.set_police_coeff_bits(selection.police_density.to_bits());
        expected_ratios.all_bits = selection.pedestrian_density.to_bits();
        expected_ratios.police_bits = selection.police_density.to_bits();
    }
    assert_eq!(tuning, &expected_tuning);
    assert_eq!(ratios, expected_ratios);

    if let Some(profile) = profile {
        result.unwrap();
        assert_eq!(steal_cars, profile.race_cars);
        assert_eq!(runtime.stage, RuntimeStage::Ready);
        assert_eq!(runtime.fields.program_counter(), 4);
        assert_eq!(budget.remaining(), 0);
        assert_eq!(fixture.effects.events, [RuntimeEffect::UseLightCache]);
    } else {
        let error = RuntimeError::Domain("freeride traffic profile unavailable");
        assert!(matches!(
            result,
            Err(MissionGlobalProgramError::Runtime(RuntimeError::Scheduler(detail)))
                if detail == format!("Backend({error:?})")
        ));
        assert_eq!(steal_cars, 0x5a);
        assert_eq!(runtime.stage, RuntimeStage::ProcessInterrupted);
        assert_eq!(runtime.fields.program_counter(), 1);
        assert_eq!(budget.remaining(), 2);
        assert!(fixture.effects.events.is_empty());
    }
    fixture.finish();
}

#[test]
fn foreign_scene_identity_is_rejected_only_when_named_frame_lookup_reaches_scene() {
    let mut f = Fixture::new(&[(b"main", b"dim_frm 1\nfindframe 0,\"alpha\"")]);
    let mut other = Fixture::new(&[]);
    f.init();
    let mut diagnostic = Diagnostic::default();
    let foreign = f.scene_reference;
    {
        let mut context = MissionProgramWorldContext::new(
            &mut other.arena,
            &mut f.scene_reference,
            &mut f.effects,
            &mut diagnostic,
            locales(),
        );
        // DIM has no Scene dependency, even though the supplied Scene is foreign.
        f.loader
            .content
            .process_program_in_world(0, 7, &mut DispatchBudget::new(8).unwrap(), &mut context)
            .unwrap();
        assert!(
            matches!(f.loader.content.process_program_in_world(0, 7, &mut DispatchBudget::new(8).unwrap(), &mut context),
        Err(MissionGlobalProgramError::Runtime(RuntimeError::Lookup(LookupError::Frame(FrameLookupError::StaleFrame(reference))))) if reference == foreign)
        );
    }
    other.finish();
    f.finish();
}

#[test]
fn required_effect_failure_is_forwarded_before_a_missing_scene_is_read() {
    let mut f = Fixture::new(&[(b"main", b"dim_frm 1")]);
    f.init();
    f.effects.fail = Some(RuntimeEffect::AllocateFrames(1));
    // A same-arena sector is not a Scene. DIM must not inspect it at all.
    f.scene_reference = f
        .arena
        .lookup_reference(f.arena.scene(f.scene).unwrap().sectors[0].frame());
    let error = f.process(0, &mut Diagnostic::default()).unwrap_err();
    assert!(format!("{error:?}").contains("required fixture effect unavailable"));
    let fields = &f.loader.content.programs()[0].runtime().unwrap().fields;
    assert_eq!(
        (fields.program_counter(), fields.frame_count, fields.elapsed),
        (0, 1, 7)
    );
    assert!(fields.frames.is_none());
    assert_eq!(
        f.effects.events.last(),
        Some(&RuntimeEffect::AllocateFrames(1))
    );
    f.effects.fail = None;
    f.finish();
}

#[test]
fn a_sector_reference_cannot_masquerade_as_the_actual_scene_owner() {
    let mut f = Fixture::new(&[(b"main", b"dim_frm 1\nfindframe 0,\"alpha\"")]);
    f.init();
    f.scene_reference = f
        .arena
        .lookup_reference(f.arena.scene(f.scene).unwrap().sectors[0].frame());
    f.process(0, &mut Diagnostic::default()).unwrap();
    let error = f.process(0, &mut Diagnostic::default()).unwrap_err();
    assert!(
        matches!(error, MissionGlobalProgramError::Runtime(RuntimeError::Lookup(LookupError::Backend(ref detail))) if detail.starts_with("program Scene:"))
    );
    assert_eq!(
        f.loader.content.programs()[0]
            .runtime()
            .unwrap()
            .fields
            .program_counter(),
        1
    );
    f.finish();
}

struct GamePrograms {
    programs: Vec<CProgram>,
    memory: super::super::ContentMemory,
    on_miss: fn(&mut MissionContentOwner, &[u8], usize),
    unavailable: bool,
    redirect_scene: Option<FrameReferenceId>,
}
impl GamePrograms {
    fn new(sources: &[(&[u8], &[u8])], effects: &mut Effects) -> Self {
        let mut memory = super::super::ContentMemory::default();
        let mut programs = Vec::new();
        for (name, source) in sources {
            let mut program = CProgram::construct(super::super::program_seed());
            program
                .load_source_code(
                    &mut ProgramSliceReader::new(&program_record(name, source)),
                    &[],
                    &mut EmptyContext,
                    &mut memory,
                )
                .unwrap();
            program.init_fresh_runtime(effects).unwrap();
            programs.push(program);
        }
        Self {
            programs,
            memory,
            on_miss: |_, _, _| {},
            unavailable: false,
            redirect_scene: None,
        }
    }
    fn finish(mut self, effects: &mut Effects) {
        for program in self.programs.iter_mut().rev() {
            program.done_fresh_runtime(effects).unwrap();
            program.discard_runtime_host().unwrap();
            program.destruct(&mut self.memory).unwrap();
        }
        assert!(self.memory.programs.is_empty());
    }
}
struct EmptyContext;
impl crate::original_program::ProgramContext for EmptyContext {
    fn default_c_locale(&self) -> bool {
        true
    }
    fn mission_path(&mut self) -> Result<Option<&[u8]>, String> {
        panic!("no replacement records")
    }
    fn owner_frame_name(
        &mut self,
        _: Option<ActorReferenceId>,
    ) -> Result<crate::original_program::OwnerFrameName<'_>, String> {
        panic!("no replacement records")
    }
}
impl<D: MissionProgramDiagnostic> GameGlobalProgramWorldRunner<Effects, D> for GamePrograms {
    fn run_game_global(
        &mut self,
        mission: &mut MissionContentOwner,
        name: &[u8],
        budget: &mut DispatchBudget,
        context: &mut MissionProgramWorldContext<'_, Effects, D>,
    ) -> Result<bool, String> {
        if self.unavailable {
            return Err("actual game owner unavailable".into());
        }
        // This is an explicitly supplied source-owning fixture, not C_game.
        for index in (0..self.programs.len()).rev() {
            if self.programs[index]
                .name()
                .unwrap()
                .c_bytes()
                .unwrap()
                .eq_ignore_ascii_case(name)
            {
                context
                    .call_subroutine(&mut self.programs[index], &mut mission.actors.world, budget)
                    .map_err(|error| format!("{error:?}"))?;
                return Ok(true);
            }
        }
        (self.on_miss)(mission, name, budget.remaining());
        if let Some(reference) = self.redirect_scene {
            *context.scene_mut() = reference;
        }
        Ok(false)
    }
}
#[test]
fn game_global_first_then_current_mission_reverse_priority_use_the_same_world() {
    let first = b"commandblock 1\ndim_frm 1\nfindframe 0,\"alpha\"\ncommandblock 0".as_slice();
    let last = b"commandblock 1\ndim_frm 1\nfindframe 0,\"beta\"\ncommandblock 0".as_slice();
    let mut f = Fixture::new(&[(b"target", first), (b"TARGET", last)]);
    f.init();
    let mut game = GamePrograms::new(&[(b"TaRgEt", first)], &mut f.effects);
    let mut diagnostic = Diagnostic::default();
    let run = |f: &mut Fixture, game: &mut GamePrograms, diagnostic: &mut Diagnostic| {
        f.loader.content.global_program_run_in_world(
            b"target",
            game,
            &mut DispatchBudget::new(32).unwrap(),
            &mut MissionProgramWorldContext::new(
                &mut f.arena,
                &mut f.scene_reference,
                &mut f.effects,
                diagnostic,
                locales(),
            ),
        )
    };
    assert_eq!(
        run(&mut f, &mut game, &mut diagnostic),
        Ok(NamedGlobalProgramOutcome::GameHandled)
    );
    assert!(f.loader.content.programs().iter().all(|p| p
        .runtime()
        .unwrap()
        .fields
        .frames
        .is_none()));
    assert_eq!(
        game.programs[0]
            .runtime()
            .unwrap()
            .fields
            .frames
            .as_ref()
            .unwrap()[0]
            .reference(),
        Ok(Some(&f.arena.lookup_reference(f.roots[0])))
    );
    game.finish(&mut f.effects);
    let mut game = GamePrograms::new(&[], &mut f.effects);
    game.on_miss = |mission, _, _| mission.programs.swap(0, 1);
    assert_eq!(
        run(&mut f, &mut game, &mut diagnostic),
        Ok(NamedGlobalProgramOutcome::MissionHandled { index: 1 })
    );
    assert_eq!(
        f.loader.content.programs()[1]
            .runtime()
            .unwrap()
            .fields
            .frames
            .as_ref()
            .unwrap()[0]
            .reference(),
        Ok(Some(&f.arena.lookup_reference(f.roots[0])))
    );
    assert!(f.loader.content.programs()[0]
        .runtime()
        .unwrap()
        .fields
        .frames
        .is_none());
    game.finish(&mut f.effects);
    f.finish();
}
#[test]
fn nested_globals_share_eight_dispatches_and_resume_both_callers_in_order() {
    let mut fixture = Fixture::new(&[
        (b"main", b"dim_act 1\ncallsubroutine \"middle\"\ndim_frm 2"),
        (
            b"middle",
            b"dim_flt 1\ncallsubroutine \"leaf\"\nuse_lightcache",
        ),
        (b"leaf", b"dim_frm 1\nfindframe 0,\"beta\""),
    ]);
    fixture.init();
    let mut game = GamePrograms::new(&[], &mut fixture.effects);
    game.on_miss = |mission, name, remaining| {
        let (caller, expected_remaining) = match name {
            b"main" => return,
            b"middle" => (0, 6),
            b"leaf" => (1, 4),
            _ => panic!("unexpected lookup: {name:?}"),
        };
        assert_eq!(remaining, expected_remaining);
        let runtime = mission.programs()[caller].runtime().unwrap();
        assert_eq!(runtime.stage, RuntimeStage::ProcessInterrupted);
        let fields = &runtime.fields;
        assert_eq!((fields.program_counter(), fields.last_pc), (1, 0));
        assert_eq!((fields.elapsed, fields.command_time), (1, 1));
    };
    fixture.effects.events.clear();
    let mut budget = DispatchBudget::new(8).unwrap();
    assert_eq!(
        fixture.run_named(b"main", &mut game, &mut budget),
        Ok(NamedGlobalProgramOutcome::MissionHandled { index: 0 })
    );
    assert_eq!(budget.remaining(), 0);
    assert_eq!(
        fixture.effects.events,
        [
            RuntimeEffect::AllocateActors(1),
            RuntimeEffect::AllocateFloats(1),
            RuntimeEffect::AllocateFrames(1),
            RuntimeEffect::UseLightCache,
            RuntimeEffect::AllocateFrames(2),
        ]
    );
    let programs = fixture.loader.content.programs();
    for (program, expected_pc) in programs.iter().zip([3, 3, 2]) {
        let runtime = program.runtime().unwrap();
        assert_eq!(runtime.stage, RuntimeStage::Ready);
        assert_eq!(runtime.fields.program_counter(), expected_pc);
        assert_eq!(runtime.fields.last_pc, expected_pc - 1);
        assert_eq!(
            (runtime.fields.elapsed, runtime.fields.command_time),
            (0, 0)
        );
    }
    let leaf = &programs[2].runtime().unwrap().fields;
    assert_eq!(
        leaf.frames.as_ref().unwrap()[0].reference(),
        Ok(Some(&fixture.arena.lookup_reference(fixture.roots[1])))
    );
    game.finish(&mut fixture.effects);
    fixture.finish();
}

#[test]
fn nested_miss_returns_and_game_match_shadows_mission_target() {
    let mut fixture = Fixture::new(&[
        (
            b"main",
            b"callsubroutine \"missing\"\ncallsubroutine \"Target\"\nuse_lightcache",
        ),
        (b"target", b"dim_frm 1"),
    ]);
    fixture.init();
    let mut game = GamePrograms::new(&[(b"TARGET", b"game_nightmission 1")], &mut fixture.effects);
    fixture.effects.events.clear();
    let mut budget = DispatchBudget::new(4).unwrap();
    assert_eq!(
        fixture.run_named(b"main", &mut game, &mut budget),
        Ok(NamedGlobalProgramOutcome::MissionHandled { index: 0 })
    );
    assert_eq!(budget.remaining(), 0);
    assert_eq!(
        fixture.effects.events,
        [
            RuntimeEffect::SetNightMission(true),
            RuntimeEffect::UseLightCache
        ]
    );
    assert_eq!(
        game.programs[0].runtime().unwrap().fields.program_counter(),
        1
    );
    let programs = fixture.loader.content.programs();
    assert_eq!(programs[0].runtime().unwrap().fields.program_counter(), 3);
    assert_eq!(programs[1].runtime().unwrap().fields.program_counter(), 0);
    game.finish(&mut fixture.effects);
    fixture.finish();
}

#[test]
fn nested_lookup_uses_reordered_reverse_priority_then_resumes_moved_caller() {
    let mut fixture = Fixture::new(&[
        (b"main", b"callsubroutine \"target\"\ndim_act 1"),
        (b"TARGET", b"game_nightmission 1"),
        (b"target", b"game_nightmission 0"),
    ]);
    fixture.init();
    let mut game = GamePrograms::new(&[], &mut fixture.effects);
    game.on_miss = |mission, name, _| {
        if name == b"target" {
            mission.programs.swap(0, 2);
        }
    };
    fixture.effects.events.clear();
    let mut budget = DispatchBudget::new(3).unwrap();
    assert_eq!(
        fixture.run_named(b"main", &mut game, &mut budget),
        Ok(NamedGlobalProgramOutcome::MissionHandled { index: 2 })
    );
    assert_eq!(budget.remaining(), 0);
    assert_eq!(
        fixture.effects.events,
        [
            RuntimeEffect::SetNightMission(true),
            RuntimeEffect::AllocateActors(1)
        ]
    );
    let programs = fixture.loader.content.programs();
    assert_eq!(programs[0].runtime().unwrap().fields.program_counter(), 0);
    assert_eq!(programs[1].runtime().unwrap().fields.program_counter(), 1);
    let caller = programs[2].runtime().unwrap();
    assert_eq!(caller.stage, RuntimeStage::Ready);
    assert_eq!(caller.fields.program_counter(), 2);
    game.finish(&mut fixture.effects);
    fixture.finish();
}

#[test]
fn nested_budget_and_destructive_errors_keep_both_prefixes_without_replay() {
    for fail_release in [false, true] {
        let mut fixture = Fixture::new(&[
            (
                b"main",
                b"use_lightcache\ncallsubroutine \"inner\"\ndim_frm 2",
            ),
            (b"inner", b"dim_act 1\ndim_act 2"),
        ]);
        fixture.init();
        let mut game = GamePrograms::new(&[], &mut fixture.effects);
        fixture.effects.events.clear();
        fixture.effects.fail = fail_release.then_some(RuntimeEffect::ReleaseActors);
        let mut budget = DispatchBudget::new(if fail_release { 6 } else { 3 }).unwrap();
        let error = fixture
            .run_named(b"main", &mut game, &mut budget)
            .unwrap_err();
        let mut prefix = vec![
            RuntimeEffect::UseLightCache,
            RuntimeEffect::AllocateActors(1),
        ];
        let (expected_error, inner_stage, inner_elapsed) = if fail_release {
            prefix.push(RuntimeEffect::ReleaseActors);
            assert_eq!(budget.remaining(), 2);
            (
                RuntimeError::DestructiveEffect {
                    effect: RuntimeEffect::ReleaseActors,
                    detail: "required fixture effect unavailable".into(),
                },
                RuntimeStage::DisposalInterrupted,
                1,
            )
        } else {
            assert_eq!(budget.remaining(), 0);
            (
                RuntimeError::Scheduler("BudgetExhausted".into()),
                RuntimeStage::ProcessInterrupted,
                0,
            )
        };
        assert_eq!(
            error,
            NamedGlobalProgramError::Runtime {
                index: 1,
                error: expected_error
            }
        );
        assert_eq!(fixture.effects.events, prefix);
        let programs = fixture.loader.content.programs();
        let caller = programs[0].runtime().unwrap();
        assert_eq!(caller.stage, RuntimeStage::ProcessInterrupted);
        assert_eq!(
            (caller.fields.program_counter(), caller.fields.elapsed),
            (1, 1)
        );
        assert!(caller.fields.frames.is_none());
        let inner = programs[1].runtime().unwrap();
        assert_eq!(inner.stage, inner_stage);
        assert_eq!(
            (inner.fields.program_counter(), inner.fields.elapsed),
            (1, inner_elapsed)
        );
        assert_eq!(inner.fields.actor_count, 1);
        assert_eq!(inner.fields.actors.as_ref().unwrap().len(), 1);

        fixture.effects.fail = None;
        let mut retry = DispatchBudget::new(8).unwrap();
        for (index, name) in [b"main".as_slice(), b"inner"].into_iter().enumerate() {
            assert_eq!(
                fixture.run_named(name, &mut game, &mut retry),
                Err(NamedGlobalProgramError::Runtime {
                    index,
                    error: RuntimeError::Domain("runtime not ready")
                })
            );
        }
        assert_eq!(retry.remaining(), 8);
        assert_eq!(fixture.effects.events, prefix);
        game.finish(&mut fixture.effects);
        fixture.finish();
    }
}

#[test]
fn nested_reentry_refuses_the_waiting_caller_before_reset_or_dispatch() {
    let mut fixture = Fixture::new(&[
        (
            b"main",
            b"use_lightcache\ncallsubroutine \"inner\"\ndim_frm 1",
        ),
        (b"inner", b"callsubroutine \"MAIN\"\ndim_act 1"),
    ]);
    fixture.init();
    let mut game = GamePrograms::new(&[], &mut fixture.effects);
    fixture.effects.events.clear();
    let mut budget = DispatchBudget::new(8).unwrap();
    assert_eq!(
        fixture.run_named(b"main", &mut game, &mut budget),
        Err(NamedGlobalProgramError::Runtime {
            index: 0,
            error: RuntimeError::Domain("runtime not ready")
        })
    );
    assert_eq!(budget.remaining(), 5);
    assert_eq!(fixture.effects.events, [RuntimeEffect::UseLightCache]);
    for (program, pc) in fixture.loader.content.programs().iter().zip([1, 0]) {
        let runtime = program.runtime().unwrap();
        assert_eq!(runtime.stage, RuntimeStage::ProcessInterrupted);
        assert_eq!(
            (runtime.fields.program_counter(), runtime.fields.elapsed),
            (pc, 1)
        );
    }
    game.finish(&mut fixture.effects);
    fixture.finish();
}

#[test]
fn nested_return_refuses_identical_replacement_in_removed_callers_slot() {
    let caller = b"use_lightcache\ncallsubroutine \"inner\"\ndim_act 1".as_slice();
    let mut fixture = Fixture::new(&[
        (b"inner", b"dim_frm 1"),
        (b"main", caller),
        (b"main", caller),
        (b"spare", b"dim_flt 1"),
    ]);
    fixture.init();
    let mut game = GamePrograms::new(&[], &mut fixture.effects);
    game.on_miss = |mission, name, _| {
        if name == b"inner" {
            let mut removed = mission.programs.swap_remove(2);
            mission.programs.swap(1, 2);
            let runtime = removed.runtime().unwrap();
            assert_eq!(runtime.stage, RuntimeStage::ProcessInterrupted);
            assert_eq!(runtime.fields.program_counter(), 1);
            removed.discard_runtime_host().unwrap();
            removed.destruct(&mut mission.memory).unwrap();
        }
    };
    fixture.effects.events.clear();
    let mut budget = DispatchBudget::new(5).unwrap();
    assert_eq!(
        fixture.run_named(b"main", &mut game, &mut budget),
        Err(NamedGlobalProgramError::SuspendedCallerUnavailable)
    );
    assert_eq!(budget.remaining(), 2);
    assert_eq!(
        fixture.effects.events,
        [
            RuntimeEffect::UseLightCache,
            RuntimeEffect::AllocateFrames(1)
        ]
    );
    let programs = fixture.loader.content.programs();
    assert_eq!(programs[0].runtime().unwrap().fields.program_counter(), 1);
    let replacement = programs[2].runtime().unwrap();
    assert_eq!(replacement.stage, RuntimeStage::Ready);
    assert_eq!(replacement.fields.program_counter(), 0);
    assert!(replacement.fields.actors.is_none());
    game.finish(&mut fixture.effects);
    fixture.finish();
}

#[test]
fn unavailable_game_owner_never_enters_mission_fallback() {
    let mut f = Fixture::new(&[(b"target", b"dim_frm 1")]);
    f.init();
    let mut game = GamePrograms::new(&[], &mut f.effects);
    game.unavailable = true;
    assert!(matches!(
        f.loader.content.global_program_run_in_world(
            b"target",
            &mut game,
            &mut DispatchBudget::new(8).unwrap(),
            &mut MissionProgramWorldContext::new(
                &mut f.arena,
                &mut f.scene_reference,
                &mut f.effects,
                &mut Diagnostic::default(),
                locales()
            )
        ),
        Err(NamedGlobalProgramError::GameOwner(_))
    ));
    assert!(f.loader.content.programs()[0]
        .runtime()
        .unwrap()
        .fields
        .frames
        .is_none());
    game.finish(&mut f.effects);
    f.finish();
}

#[test]
fn game_callback_redirects_the_same_scene_slot_before_mission_lookup() {
    let mut f = Fixture::new(&[(
        b"target",
        b"commandblock 1\ndim_frm 1\nfindframe 0,\"alpha\"\ncommandblock 0",
    )]);
    f.init();
    let sector = f
        .arena
        .lookup_reference(f.arena.scene(f.scene).unwrap().sectors[0].frame());
    let mut game = GamePrograms::new(&[], &mut f.effects);
    game.redirect_scene = Some(sector);
    let error = f
        .loader
        .content
        .global_program_run_in_world(
            b"target",
            &mut game,
            &mut DispatchBudget::new(16).unwrap(),
            &mut MissionProgramWorldContext::new(
                &mut f.arena,
                &mut f.scene_reference,
                &mut f.effects,
                &mut Diagnostic::default(),
                locales(),
            ),
        )
        .unwrap_err();
    assert!(
        matches!(error, NamedGlobalProgramError::Runtime { error: RuntimeError::Lookup(LookupError::Backend(ref detail)), .. } if detail.starts_with("program Scene:"))
    );
    assert_eq!(f.scene_reference, sector);
    assert_eq!(
        f.loader.content.programs()[0]
            .runtime()
            .unwrap()
            .fields
            .program_counter(),
        2
    );
    game.finish(&mut f.effects);
    f.finish();
}

#[test]
fn tick_entity_programs_steps_owned_live_state_through_context() {
    use super::{MissionProgramWorldContext, ProgramWorldLocales};
    use crate::actor_world::{
        ActorAllocationBackend, ActorCollectionBackend, ActorSource, ActorStorageId, ActorWorld,
        BaseActorSeed, SourceBacking,
    };
    #[allow(unused_imports)]
    use crate::entity_actor::EntityProcessState;
    use crate::entity_actor::EntitySeed;
    use crate::human_actor::{
        HumanAnimationMachineSeed, HumanAuxiliarySeed, HumanProperties, HumanSeed,
    };
    use crate::model_loading::ModelArena;
    use crate::original_program::{ProgramAllocation, ProgramBackend, ProgramBuffer, ProgramSeed};
    use crate::script_scheduler::{ActorReferenceId, DispatchBudget, FrameReferenceId};

    struct Heap {
        next: u32,
        program_next: u64,
    }
    impl ActorAllocationBackend for Heap {
        fn allocate_actor(&mut self, _: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
            Err("base allocation outside fixture".into())
        }
        fn allocate_entity(
            &mut self,
            bytes: u32,
        ) -> Result<Option<(u32, BaseActorSeed, EntitySeed)>, String> {
            assert_eq!(bytes, 0x128c);
            self.next += 1;
            Ok(Some((
                self.next,
                BaseActorSeed {
                    word_0e: 0,
                    actor_id: 0,
                    state_1c: 0,
                    bytes_21_5f: [0; 63],
                    bytes_64_65: [0; 2],
                    byte_67: 0,
                    release_frame: 0,
                    bytes_6d_6f: [0; 3],
                },
                EntitySeed {
                    human: HumanSeed {
                        allocator_tag: 0,
                        animation_machine: HumanAnimationMachineSeed { untouched_word: 0 },
                        previous_animation_code: 0,
                        requested_animation_code: 0,
                        human_type_mask: 0,
                        current_properties: HumanProperties::from_record([0; 64]),
                        target_e: None,
                        target_n: None,
                        base_frame: None,
                        auxiliary: [
                            HumanAuxiliarySeed {
                                untouched_word: 0,
                                padding: [0; 3],
                                untouched_tail: [0; 16],
                            },
                            HumanAuxiliarySeed {
                                untouched_word: 0,
                                padding: [0; 3],
                                untouched_tail: [0; 16],
                            },
                        ],
                    },
                    program: ProgramSeed {
                        address_high_byte: 0,
                        padding_0d: [0; 3],
                        words_1c_2c: [0; 5],
                        padding_31: [0; 3],
                        word_40: 0,
                        bytes_64: [0; 4],
                    },
                    allocator_tag_a: 0,
                    allocator_tag_b: 0,
                    untouched_word: 0,
                    untouched_padding: [0; 3],
                },
            )))
        }
    }
    impl ActorCollectionBackend for Heap {
        fn allocate_collection(
            &mut self,
            _: &ActorWorld,
            _: ActorSource,
            _: u32,
        ) -> Result<crate::actor_world::ActorStorageId, String> {
            Ok(ActorStorageId(2))
        }
        fn free_collection(
            &mut self,
            _: &ActorWorld,
            _: ActorSource,
            _: Option<ActorStorageId>,
        ) -> Result<(), String> {
            Ok(())
        }
    }
    impl ProgramBackend for Heap {
        fn allocate(
            &mut self,
            _: &crate::original_program::CProgram,
            _: ProgramBuffer,
            _: u32,
        ) -> Result<ProgramAllocation, String> {
            self.program_next += 1;
            Ok(ProgramAllocation(self.program_next))
        }
        fn free(
            &mut self,
            _: &crate::original_program::CProgram,
            _: ProgramBuffer,
            _: Option<ProgramAllocation>,
        ) -> Result<(), String> {
            Ok(())
        }
    }

    struct NoopDiagnostic;
    impl super::MissionProgramDiagnostic for NoopDiagnostic {
        fn message_beep(
            &mut self,
            _: &mut ActorWorld,
            _: &mut ModelArena,
            _: crate::original_program::RuntimeView<'_>,
            _: &mut Option<ActorReferenceId>,
            _: &mut FrameReferenceId,
            _: i32,
        ) -> Result<(), crate::script_lookup::LookupError> {
            Ok(())
        }
    }

    let backing = SourceBacking {
        storage: Some(ActorStorageId(1)),
        capacity: 16,
    };
    let mut world = ActorWorld::new(0, 0, backing, backing, backing).unwrap();
    let mut heap = Heap {
        next: 0,
        program_next: 0,
    };
    let actor = world.create_actor(27, &mut heap).unwrap().unwrap();
    let mut program = world.take_entity_program(actor).unwrap().unwrap();
    program
        .set_source_code(Some(b"enemy_vidim 1\nenemy_wait"), &mut heap)
        .unwrap();
    program.set_owner(Some(actor)).unwrap();
    let mut effects = Effects::default();
    world.return_entity_program(actor, Some(program)).unwrap();
    world
        .store_entity_process_state(
            actor,
            &EntityProcessState {
                process_flags: 0,
                visibility_bits: 3,
                shut_up: 0,
            },
        )
        .unwrap();
    // Exercise the Ready gate through the public phase query.
    assert_eq!(
        world.phase(actor),
        Ok(crate::actor_world::ActorPhase::Ready)
    );
    let mut arena = ModelArena::default();
    let mut scene = FrameReferenceId::from_existing(1);
    let mut diagnostic = NoopDiagnostic;
    let mut context = MissionProgramWorldContext::new(
        &mut arena,
        &mut scene,
        &mut effects,
        &mut diagnostic,
        ProgramWorldLocales {
            game_default_c_locale: true,
            ls3df_default_c_locale: true,
        },
    );
    // The init pass compiles the sourceless-runtime program and leaves
    // initialized programs untouched.
    assert_eq!(context.init_entity_programs(&mut world), Ok(1));
    assert!(world
        .entity(actor)
        .unwrap()
        .program()
        .is_some_and(|program| program.runtime().is_some()));
    assert_eq!(context.init_entity_programs(&mut world), Ok(0));
    let mut budget = DispatchBudget::new(8).unwrap();
    assert_eq!(
        context.tick_entity_programs(&mut world, 1, &mut budget),
        Ok(1)
    );
    // VIDIM "1" cleared the blind bit and advanced past the first line; the
    // program is back inside its authoritative owner.
    assert_eq!(
        world.entity_process_state(actor).unwrap(),
        EntityProcessState {
            process_flags: 0,
            visibility_bits: 1,
            shut_up: 0,
        }
    );
    assert!(world.entity(actor).unwrap().program().is_some());
    // The second tick parks on the fresh WAIT without advancing.
    assert_eq!(
        context.tick_entity_programs(&mut world, 1, &mut budget),
        Ok(1)
    );
}

#[test]
fn lookup_world_maps_type_mismatch_silently_and_propagates_stale() {
    use super::MissionLookupWorld;
    use crate::actor_world::{
        ActorAllocationBackend, ActorCollectionBackend, ActorSource, ActorStorageId, ActorWorld,
        BaseActorSeed, DetectorSeed, SourceBacking,
    };
    use crate::entity_actor::EntityProcessState;
    use crate::model_loading::ModelArena;
    use crate::original_program::ProgramSeed;

    struct Heap {
        next: u32,
    }
    impl ActorAllocationBackend for Heap {
        fn allocate_actor(&mut self, _: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
            Err("base allocation outside fixture".into())
        }
        fn allocate_detector(
            &mut self,
            bytes: u32,
        ) -> Result<Option<(u32, BaseActorSeed, DetectorSeed)>, String> {
            assert_eq!(bytes, 0x128);
            self.next += 1;
            Ok(Some((
                self.next,
                BaseActorSeed {
                    word_0e: 0,
                    actor_id: 0,
                    state_1c: 0,
                    bytes_21_5f: [0; 63],
                    bytes_64_65: [0; 2],
                    byte_67: 0,
                    release_frame: 0,
                    bytes_6d_6f: [0; 3],
                },
                DetectorSeed {
                    program: ProgramSeed {
                        address_high_byte: 0,
                        padding_0d: [0; 3],
                        words_1c_2c: [0; 5],
                        padding_31: [0; 3],
                        word_40: 0,
                        bytes_64: [0; 4],
                    },
                    bytes_d8_ef: [0; 24],
                    word_f4: 0,
                    bytes_105_107: [0; 3],
                    bytes_118_127: [0; 16],
                },
            )))
        }
    }
    impl ActorCollectionBackend for Heap {
        fn allocate_collection(
            &mut self,
            _: &ActorWorld,
            _: ActorSource,
            _: u32,
        ) -> Result<ActorStorageId, String> {
            Ok(ActorStorageId(2))
        }
        fn free_collection(
            &mut self,
            _: &ActorWorld,
            _: ActorSource,
            _: Option<ActorStorageId>,
        ) -> Result<(), String> {
            Ok(())
        }
    }

    struct NoopDiagnostic;
    impl super::MissionProgramDiagnostic for NoopDiagnostic {
        fn message_beep(
            &mut self,
            _: &mut ActorWorld,
            _: &mut ModelArena,
            _: crate::original_program::RuntimeView<'_>,
            _: &mut Option<crate::script_scheduler::ActorReferenceId>,
            _: &mut crate::script_scheduler::FrameReferenceId,
            _: i32,
        ) -> Result<(), crate::script_lookup::LookupError> {
            Ok(())
        }
    }

    let backing = SourceBacking {
        storage: Some(ActorStorageId(1)),
        capacity: 16,
    };
    let mut world = ActorWorld::new(0, 0, backing, backing, backing).unwrap();
    let mut heap = Heap { next: 0 };
    let detector = world.create_actor(5, &mut heap).unwrap().unwrap();
    let mut arena = ModelArena::default();
    let mut scene = crate::script_scheduler::FrameReferenceId::from_existing(1);
    let mut diagnostic = NoopDiagnostic;
    let mut lookup = MissionLookupWorld {
        inventory_definitions: None,
        car_database: None,
        world: &mut world,
        arena: &mut arena,
        scene: &mut scene,
        diagnostic: &mut diagnostic,
        locales: super::ProgramWorldLocales {
            game_default_c_locale: true,
            ls3df_default_c_locale: true,
        },
        vehicle_sectors: None,
        freeride_traffic: None,
        m62_bridge: None,
    };
    // A detector is not human: the native type-break maps to a silent
    // no-op success, while act-state writes land.
    assert!(lookup.human_inventory(detector).unwrap().is_none());
    assert_eq!(lookup.car_energy(detector), Ok(None));
    let mut changed = false;
    lookup
        .set_actor_act_state(detector, 1, Some(&mut changed))
        .unwrap();
    assert_eq!(lookup.world.state(detector).unwrap().state_1c, 1);
    assert!(changed);
    // Entity state round-trips through the same live owner.
    let stale = crate::script_scheduler::ActorReferenceId::from_existing(999);
    assert_eq!(
        lookup.car_energy(stale),
        Err(crate::script_lookup::LookupError::StaleActor(stale))
    );
    assert!(lookup.load_entity_process_state(Some(detector)).is_err());
    assert!(lookup
        .store_entity_process_state(
            Some(detector),
            &EntityProcessState {
                process_flags: 1,
                visibility_bits: 2,
                shut_up: 3,
            },
        )
        .is_err());
    assert!(matches!(
        lookup.set_actor_act_state(stale, 0, Some(&mut changed)),
        Err(crate::script_lookup::LookupError::Backend(_))
    ));
    assert!(matches!(
        lookup.human_inventory(stale),
        Err(crate::script_lookup::LookupError::StaleActor(id)) if id == stale
    ));
}

#[test]
fn program_set_event_via_world_sets_jump_and_act_state() {
    use crate::actor_world::{ActorStorageId, BaseActorSeed, SourceBacking};
    #[allow(unused_imports)]
    use crate::entity_actor::EntityProcessState;
    use crate::entity_actor::EntitySeed;
    use crate::human_actor::{
        HumanAnimationMachineSeed, HumanAuxiliarySeed, HumanProperties, HumanSeed,
    };
    use crate::original_program::{
        CProgram, ProgramAllocation, ProgramBackend, ProgramBuffer, ProgramSeed,
    };

    struct ProgMem {
        next: u64,
    }
    impl ProgramBackend for ProgMem {
        fn allocate(
            &mut self,
            _: &CProgram,
            _: ProgramBuffer,
            _: u32,
        ) -> Result<ProgramAllocation, String> {
            self.next += 1;
            Ok(ProgramAllocation(self.next))
        }
        fn free(
            &mut self,
            _: &CProgram,
            _: ProgramBuffer,
            _: Option<ProgramAllocation>,
        ) -> Result<(), String> {
            Ok(())
        }
    }
    struct WorldHeap {
        next: u32,
    }
    impl crate::actor_world::ActorAllocationBackend for WorldHeap {
        fn allocate_actor(&mut self, _: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
            Ok(Some((
                self.next,
                BaseActorSeed {
                    word_0e: 0,
                    actor_id: 0,
                    state_1c: 5,
                    bytes_21_5f: [0; 63],
                    bytes_64_65: [0; 2],
                    byte_67: 0,
                    release_frame: 0,
                    bytes_6d_6f: [0; 3],
                },
            )))
        }
        fn allocate_entity(
            &mut self,
            _: u32,
        ) -> Result<Option<(u32, BaseActorSeed, EntitySeed)>, String> {
            let base = BaseActorSeed {
                word_0e: 0,
                actor_id: 0,
                state_1c: 5,
                bytes_21_5f: [0; 63],
                bytes_64_65: [0; 2],
                byte_67: 0,
                release_frame: 0,
                bytes_6d_6f: [0; 3],
            };
            let human = HumanSeed {
                allocator_tag: 0x3c,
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
            };
            let prog_seed = ProgramSeed {
                address_high_byte: 0xff,
                padding_0d: [0; 3],
                words_1c_2c: [0; 5],
                padding_31: [0; 3],
                word_40: 0,
                bytes_64: [0; 4],
            };
            let entity = EntitySeed {
                human,
                program: prog_seed,
                allocator_tag_a: 0,
                allocator_tag_b: 0,
                untouched_word: 0,
                untouched_padding: [0; 3],
            };
            self.next += 1;
            Ok(Some((self.next, base, entity)))
        }
    }
    impl crate::actor_world::ActorCollectionBackend for WorldHeap {
        fn allocate_collection(
            &mut self,
            _: &crate::actor_world::ActorWorld,
            _: crate::actor_world::ActorSource,
            _: u32,
        ) -> Result<ActorStorageId, String> {
            Ok(ActorStorageId(2))
        }
        fn free_collection(
            &mut self,
            _: &crate::actor_world::ActorWorld,
            _: crate::actor_world::ActorSource,
            _: Option<ActorStorageId>,
        ) -> Result<(), String> {
            Ok(())
        }
    }
    let backing = SourceBacking {
        storage: Some(ActorStorageId(1)),
        capacity: 16,
    };
    let mut world = crate::actor_world::ActorWorld::new(0, 0, backing, backing, backing).unwrap();
    let mut heap = WorldHeap { next: 0x81000000 };
    let base = BaseActorSeed {
        word_0e: 0,
        actor_id: 0,
        state_1c: 5,
        bytes_21_5f: [0; 63],
        bytes_64_65: [0; 2],
        byte_67: 0,
        release_frame: 0,
        bytes_6d_6f: [0; 3],
    };
    let human = HumanSeed {
        allocator_tag: 0x3c,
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
    };
    let prog_seed = ProgramSeed {
        address_high_byte: 0xff,
        padding_0d: [0; 3],
        words_1c_2c: [0; 5],
        padding_31: [0; 3],
        word_40: 0,
        bytes_64: [0; 4],
    };
    let entity_seed = EntitySeed {
        human,
        program: prog_seed,
        allocator_tag_a: 0,
        allocator_tag_b: 0,
        untouched_word: 0,
        untouched_padding: [0; 3],
    };
    let actor = world
        .construct_entity(0x81000000, base, entity_seed, &mut heap)
        .unwrap();
    // Install a program with an EVENT and take it through the world
    let mut prog = world.take_entity_program(actor).unwrap().unwrap();
    let mut prog_mem = ProgMem { next: 0 };
    prog.set_source_code(Some(b"event 60001\nlabel after"), &mut prog_mem)
        .unwrap();
    // Minimal runtime backend for init
    struct RuntimeMem(crate::game_housekeeping::GameClock);
    impl crate::original_program::RuntimeBackend for RuntimeMem {
        fn game_clock(&self) -> Option<crate::game_housekeeping::GameClockSource> {
            Some(self.0.reader())
        }
        fn effect(
            &mut self,
            _: crate::original_program::RuntimeView<'_>,
            _: crate::original_program::RuntimeEffect,
            _: Option<&crate::program_parameters::ScalarParameter>,
        ) -> Result<(), String> {
            Ok(())
        }
    }
    let mut rt_mem = RuntimeMem(crate::game_housekeeping::GameClock::default());
    prog.init_fresh_runtime(&mut rt_mem).unwrap();
    world.return_entity_program(actor, Some(prog)).unwrap();
    assert_eq!(world.state(actor).unwrap().state_1c, 5);
    // First SetEvent should succeed, jump to EVENT (index 0) and set act_state to 0
    let mut changed = false;
    // Without the game's flag the reached SetActState refuses before the
    // program moves.
    assert!(world.program_set_event(actor, 60001, None).is_err());
    assert_eq!(world.state(actor).unwrap().state_1c, 5);
    let ok = world
        .program_set_event(actor, 60001, Some(&mut changed))
        .unwrap();
    assert!(ok);
    assert!(changed);
    let prog_ref = world.entity(actor).unwrap().program.as_ref().unwrap();
    let rt = prog_ref.runtime().unwrap();
    assert_eq!(rt.fields.program_counter(), 0);
    assert_eq!(rt.fields.gosub_stack, vec![0x8000 | 0x4000]);
    assert_eq!(world.state(actor).unwrap().state_1c, 0);
    // Already inside event -> second call should return false (busy)
    let busy = world
        .program_set_event(actor, 60001, Some(&mut changed))
        .unwrap();
    assert!(!busy);
    // Missing event -> true (no jump, no state change)
    let missing = world
        .program_set_event(actor, 99999, Some(&mut changed))
        .unwrap();
    assert!(missing);
    // Stale actor propagates
    let stale = crate::script_scheduler::ActorReferenceId::from_existing(9999);
    assert!(world
        .program_set_event(stale, 60001, Some(&mut changed))
        .is_err());
    // Non-entity actor returns true without effect (native type gate)
    let backing2 = SourceBacking {
        storage: Some(ActorStorageId(1)),
        capacity: 16,
    };
    let mut world2 =
        crate::actor_world::ActorWorld::new(0, 0, backing2, backing2, backing2).unwrap();
    let mut heap2 = WorldHeap { next: 0x82000000 };
    let base2 = BaseActorSeed {
        word_0e: 0,
        actor_id: 0,
        state_1c: 7,
        bytes_21_5f: [0; 63],
        bytes_64_65: [0; 2],
        byte_67: 0,
        release_frame: 0,
        bytes_6d_6f: [0; 3],
    };
    let base_actor = world2
        .construct_base(0x83000000, base2, &mut heap2)
        .unwrap();
    assert!(world2.program_set_event(base_actor, 60001, None).unwrap());
    assert_eq!(world2.state(base_actor).unwrap().state_1c, 7);
}

#[test]
fn init_detector_programs_compiles_fresh_detector_sources_through_context() {
    use crate::actor_world::{
        ActorAllocationBackend, ActorCollectionBackend, ActorSource, ActorStorageId, ActorWorld,
        BaseActorSeed, DetectorSeed, SourceBacking,
    };
    use crate::model_loading::ModelArena;
    use crate::original_program::{ProgramAllocation, ProgramBackend, ProgramBuffer, ProgramSeed};

    struct Heap {
        next: u32,
        program_next: u64,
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
    impl ActorAllocationBackend for Heap {
        fn allocate_actor(&mut self, bytes: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
            assert_eq!(bytes, 0x70);
            self.next += 1;
            Ok(Some((self.next, base_seed())))
        }
        fn allocate_detector(
            &mut self,
            bytes: u32,
        ) -> Result<Option<(u32, BaseActorSeed, DetectorSeed)>, String> {
            assert_eq!(bytes, 0x128);
            self.next += 1;
            Ok(Some((
                self.next,
                base_seed(),
                DetectorSeed {
                    program: ProgramSeed {
                        address_high_byte: 0,
                        padding_0d: [0; 3],
                        words_1c_2c: [0; 5],
                        padding_31: [0; 3],
                        word_40: 0,
                        bytes_64: [0; 4],
                    },
                    bytes_d8_ef: [0; 24],
                    word_f4: 0,
                    bytes_105_107: [0; 3],
                    bytes_118_127: [0; 16],
                },
            )))
        }
    }
    impl ActorCollectionBackend for Heap {
        fn allocate_collection(
            &mut self,
            _: &ActorWorld,
            _: ActorSource,
            _: u32,
        ) -> Result<ActorStorageId, String> {
            Ok(ActorStorageId(2))
        }
        fn free_collection(
            &mut self,
            _: &ActorWorld,
            _: ActorSource,
            _: Option<ActorStorageId>,
        ) -> Result<(), String> {
            Ok(())
        }
    }
    impl ProgramBackend for Heap {
        fn allocate(
            &mut self,
            _: &crate::original_program::CProgram,
            _: ProgramBuffer,
            _: u32,
        ) -> Result<ProgramAllocation, String> {
            self.program_next += 1;
            Ok(ProgramAllocation(self.program_next))
        }
        fn free(
            &mut self,
            _: &crate::original_program::CProgram,
            _: ProgramBuffer,
            _: Option<ProgramAllocation>,
        ) -> Result<(), String> {
            Ok(())
        }
    }

    let backing = SourceBacking {
        storage: Some(ActorStorageId(1)),
        capacity: 16,
    };
    let mut world = ActorWorld::new(0, 0, backing, backing, backing).unwrap();
    let mut heap = Heap {
        next: 0,
        program_next: 0,
    };
    let detector = world.create_actor(5, &mut heap).unwrap().unwrap();
    // Non-detector actors are skipped by the init pass, mirroring entities.
    world.create_actor(1, &mut heap).unwrap().unwrap();
    // The live Init owns the program owner link; the fixture assigns it
    // explicitly like the entity pass test, then the pass compiles around it.
    let mut program = world.take_detector_program(detector).unwrap().unwrap();
    program
        .set_source_code(Some(b"dim_act 1\ndetector_setsignal -1, 1"), &mut heap)
        .unwrap();
    program.set_owner(Some(detector)).unwrap();
    world
        .return_detector_program(detector, Some(program))
        .unwrap();
    let mut arena = ModelArena::default();
    let mut scene = crate::script_scheduler::FrameReferenceId::from_existing(1);
    let mut effects = Effects::default();
    let mut diagnostic = Diagnostic::default();
    let mut context = MissionProgramWorldContext::new(
        &mut arena,
        &mut scene,
        &mut effects,
        &mut diagnostic,
        locales(),
    );
    // The init pass compiles the sourceless-runtime program and leaves
    // initialized programs untouched; the program stays with its owner.
    assert_eq!(context.init_detector_programs(&mut world), Ok(1));
    assert!(world
        .detector(detector)
        .unwrap()
        .program()
        .is_some_and(|program| program.runtime().is_some()));
    assert_eq!(
        world.detector(detector).unwrap().program().unwrap().owner(),
        Some(detector)
    );
    assert_eq!(context.init_detector_programs(&mut world), Ok(0));
    // The context borrows the effects backend; its last use above releases
    // it before arming the failure injection below.
    // A failing effects backend reports the runtime error yet restores the
    // taken program to its owner (return-on-every-path, mirroring entities):
    // a second fresh detector still needs its first Init when the backend
    // refuses the working-source allocation.
    let detector2 = world.create_actor(5, &mut heap).unwrap().unwrap();
    let mut program2 = world.take_detector_program(detector2).unwrap().unwrap();
    program2
        .set_source_code(Some(b"dim_act 1"), &mut heap)
        .unwrap();
    program2.set_owner(Some(detector2)).unwrap();
    world
        .return_detector_program(detector2, Some(program2))
        .unwrap();
    effects.fail = Some(RuntimeEffect::AllocateWorkingSource(
        // Working-source size is the C-string length plus its NUL.
        b"dim_act 1".len() + 1,
    ));
    let mut context = MissionProgramWorldContext::new(
        &mut arena,
        &mut scene,
        &mut effects,
        &mut diagnostic,
        locales(),
    );
    assert!(matches!(
        context.init_detector_programs(&mut world),
        Err(crate::mission_content_loading::program_world::DetectorTickError::Runtime(_))
    ));
    assert!(world.detector(detector2).unwrap().program().is_some());
}

#[test]
fn tick_detector_programs_steps_owned_live_state_through_context() {
    use crate::actor_world::{
        ActorAllocationBackend, ActorCollectionBackend, ActorSource, ActorStorageId, ActorWorld,
        BaseActorSeed, DetectorSeed, SourceBacking,
    };
    use crate::model_loading::ModelArena;
    use crate::original_program::{ProgramAllocation, ProgramBackend, ProgramBuffer, ProgramSeed};

    struct Heap {
        next: u32,
        program_next: u64,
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
    fn detector_seed() -> DetectorSeed {
        DetectorSeed {
            program: ProgramSeed {
                address_high_byte: 0,
                padding_0d: [0; 3],
                words_1c_2c: [0; 5],
                padding_31: [0; 3],
                word_40: 0,
                bytes_64: [0; 4],
            },
            bytes_d8_ef: [0; 24],
            word_f4: 0,
            bytes_105_107: [0; 3],
            bytes_118_127: [0; 16],
        }
    }
    impl ActorAllocationBackend for Heap {
        fn allocate_actor(&mut self, bytes: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
            assert_eq!(bytes, 0x70);
            self.next += 1;
            Ok(Some((self.next, base_seed())))
        }
        fn allocate_detector(
            &mut self,
            bytes: u32,
        ) -> Result<Option<(u32, BaseActorSeed, DetectorSeed)>, String> {
            assert_eq!(bytes, 0x128);
            self.next += 1;
            Ok(Some((self.next, base_seed(), detector_seed())))
        }
    }
    impl ActorCollectionBackend for Heap {
        fn allocate_collection(
            &mut self,
            _: &ActorWorld,
            _: ActorSource,
            _: u32,
        ) -> Result<ActorStorageId, String> {
            Ok(ActorStorageId(2))
        }
        fn free_collection(
            &mut self,
            _: &ActorWorld,
            _: ActorSource,
            _: Option<ActorStorageId>,
        ) -> Result<(), String> {
            Ok(())
        }
    }
    impl ProgramBackend for Heap {
        fn allocate(
            &mut self,
            _: &crate::original_program::CProgram,
            _: ProgramBuffer,
            _: u32,
        ) -> Result<ProgramAllocation, String> {
            self.program_next += 1;
            Ok(ProgramAllocation(self.program_next))
        }
        fn free(
            &mut self,
            _: &crate::original_program::CProgram,
            _: ProgramBuffer,
            _: Option<ProgramAllocation>,
        ) -> Result<(), String> {
            Ok(())
        }
    }

    let backing = SourceBacking {
        storage: Some(ActorStorageId(1)),
        capacity: 16,
    };
    let mut world = ActorWorld::new(0, 0, backing, backing, backing).unwrap();
    let mut heap = Heap {
        next: 0,
        program_next: 0,
    };
    let detector = world.create_actor(5, &mut heap).unwrap().unwrap();
    // A non-detector actor never ticks, mirroring the entity transport skip.
    world.create_actor(1, &mut heap).unwrap().unwrap();
    // PROGRAM_STORAGE parks on its command: the transport returns Ok(1) while
    // the program stays with its owner and accumulates command_time.
    let mut program = world.take_detector_program(detector).unwrap().unwrap();
    program
        .set_source_code(Some(b"program_storage"), &mut heap)
        .unwrap();
    program.set_owner(Some(detector)).unwrap();
    world
        .return_detector_program(detector, Some(program))
        .unwrap();
    // A WAITFORUSE arm reaches the unavailable using-object owner: the tick
    // reports the runtime error yet restores the program to its owner
    // (return-on-every-path, mirroring entities).
    let waiter = world.create_actor(5, &mut heap).unwrap().unwrap();
    let mut wait_program = world.take_detector_program(waiter).unwrap().unwrap();
    wait_program
        .set_source_code(Some(b"detector_waitforuse 4, 0"), &mut heap)
        .unwrap();
    wait_program.set_owner(Some(waiter)).unwrap();
    world
        .return_detector_program(waiter, Some(wait_program))
        .unwrap();
    let mut arena = ModelArena::default();
    let mut scene = crate::script_scheduler::FrameReferenceId::from_existing(1);
    let mut effects = Effects::default();
    let mut diagnostic = Diagnostic::default();
    let mut context = MissionProgramWorldContext::new(
        &mut arena,
        &mut scene,
        &mut effects,
        &mut diagnostic,
        locales(),
    );
    assert_eq!(context.init_detector_programs(&mut world), Ok(2));
    // The storage detector steps alone: the waiter fails after it, so the
    // shared transport reports the runtime error with one step taken.
    let mut budget = crate::script_scheduler::DispatchBudget::new(8).unwrap();
    assert!(matches!(
        context.tick_detector_programs(&mut world, 3, &mut budget),
        Err(crate::mission_content_loading::program_world::DetectorTickError::Runtime(_))
    ));
    // PROGRAM_STORAGE's SetActState(2) went through the lookup backend with
    // the game's flag (GAME 0x406da0 raises it before the store).
    assert!(effects.act_state_changed);
    assert_eq!(
        world.state(detector).unwrap().act_state(),
        crate::actor_world::ACTSTATE_NONE
    );
    let stored = world
        .detector(detector)
        .unwrap()
        .program()
        .unwrap()
        .runtime()
        .unwrap();
    assert_eq!(stored.fields.program_counter(), 0);
    assert_eq!(stored.fields.command_time, 3);
    assert!(world.detector(detector).unwrap().program().is_some());
    assert!(world.detector(waiter).unwrap().program().is_some());
    // Retire only the failed waiter through its actual owners. Replacing its
    // program with None would leave a detached Ready actor, which now refuses
    // dispatch rather than being a successful skip.
    let mut wait_program = world.take_detector_program(waiter).unwrap().unwrap();
    assert_eq!(
        wait_program.runtime().unwrap().stage,
        RuntimeStage::ProcessInterrupted
    );
    wait_program.discard_runtime_host().unwrap();
    world
        .return_detector_program(waiter, Some(wait_program))
        .unwrap();
    world
        .destroy_detector(
            waiter,
            &mut crate::actor_frames::ModelActorFrames::borrow(&mut arena, true),
            &mut heap,
        )
        .unwrap();
    assert_eq!(world.inspect(waiter).unwrap().0, ActorPhase::Dead);
    // With the waiter retired, the same storage detector ticks cleanly and
    // accumulates time across calls without resetting its runtime.
    let mut effects = Effects::default();
    let mut diagnostic = Diagnostic::default();
    let mut context = MissionProgramWorldContext::new(
        &mut arena,
        &mut scene,
        &mut effects,
        &mut diagnostic,
        locales(),
    );
    assert_eq!(
        context.tick_detector_programs(&mut world, 4, &mut budget),
        Ok(1)
    );
    let stored = world
        .detector(detector)
        .unwrap()
        .program()
        .unwrap()
        .runtime()
        .unwrap();
    assert_eq!(stored.fields.program_counter(), 0);
    assert_eq!(stored.fields.command_time, 7);
    assert!(world.detector(detector).unwrap().program().is_some());
}

#[test]
fn detector_collision_calls_without_session_can_only_erase_empty_storage() {
    use super::MissionLookupWorld;
    use crate::actor_world::{
        ActorAllocationBackend, ActorCollectionBackend, ActorSource, ActorStorageId, ActorWorld,
        BaseActorSeed, DetectorSeed, SourceBacking,
    };
    use crate::model_loading::ModelArena;
    use crate::original_program::ProgramSeed;
    use crate::script_lookup::{LookupError, LookupWorldBackend};

    struct Heap {
        next: u32,
    }
    impl ActorAllocationBackend for Heap {
        fn allocate_actor(&mut self, _: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
            Err("base allocation outside fixture".into())
        }
        fn allocate_detector(
            &mut self,
            bytes: u32,
        ) -> Result<Option<(u32, BaseActorSeed, DetectorSeed)>, String> {
            assert_eq!(bytes, 0x128);
            self.next += 1;
            Ok(Some((
                self.next,
                BaseActorSeed {
                    word_0e: 0,
                    actor_id: 0,
                    state_1c: 0,
                    bytes_21_5f: [0; 63],
                    bytes_64_65: [0; 2],
                    byte_67: 0,
                    release_frame: 0,
                    bytes_6d_6f: [0; 3],
                },
                DetectorSeed {
                    program: ProgramSeed {
                        address_high_byte: 0,
                        padding_0d: [0; 3],
                        words_1c_2c: [0; 5],
                        padding_31: [0; 3],
                        word_40: 0,
                        bytes_64: [0; 4],
                    },
                    bytes_d8_ef: [0; 24],
                    word_f4: 0,
                    bytes_105_107: [0; 3],
                    bytes_118_127: [0; 16],
                },
            )))
        }
    }
    impl ActorCollectionBackend for Heap {
        fn allocate_collection(
            &mut self,
            _: &ActorWorld,
            _: ActorSource,
            _: u32,
        ) -> Result<ActorStorageId, String> {
            Ok(ActorStorageId(2))
        }
        fn free_collection(
            &mut self,
            _: &ActorWorld,
            _: ActorSource,
            _: Option<ActorStorageId>,
        ) -> Result<(), String> {
            Ok(())
        }
    }

    struct NoopDiagnostic;
    impl super::MissionProgramDiagnostic for NoopDiagnostic {
        fn message_beep(
            &mut self,
            _: &mut ActorWorld,
            _: &mut ModelArena,
            _: crate::original_program::RuntimeView<'_>,
            _: &mut Option<crate::script_scheduler::ActorReferenceId>,
            _: &mut crate::script_scheduler::FrameReferenceId,
            _: i32,
        ) -> Result<(), crate::script_lookup::LookupError> {
            Ok(())
        }
    }

    let backing = SourceBacking {
        storage: Some(ActorStorageId(1)),
        capacity: 16,
    };
    let mut world = ActorWorld::new(0, 0, backing, backing, backing).unwrap();
    let mut heap = Heap { next: 0 };
    let detector = world.create_actor(5, &mut heap).unwrap().unwrap();
    let mut arena = ModelArena::default();
    let mut scene = crate::script_scheduler::FrameReferenceId::from_existing(1);
    let mut diagnostic = NoopDiagnostic;
    let mut lookup = MissionLookupWorld {
        inventory_definitions: None,
        car_database: None,
        world: &mut world,
        arena: &mut arena,
        scene: &mut scene,
        diagnostic: &mut diagnostic,
        locales: super::ProgramWorldLocales {
            game_default_c_locale: true,
            ls3df_default_c_locale: true,
        },
        vehicle_sectors: None,
        freeride_traffic: None,
        m62_bridge: None,
    };
    // Empty registry: native EraseColls over num_colls == 0 / NULL arrays is
    // a no-op success, so the live erase succeeds vacuously here.
    assert_eq!(lookup.detector_erase_colls(detector, None), Ok(()));
    // This standalone lookup has no game collision or interaction owner.
    assert_eq!(
        lookup.detector_create_colls(detector, false, None),
        Err(LookupError::UnsupportedWorldBackend)
    );
    assert_eq!(
        lookup.detector_create_colls(detector, true, None),
        Err(LookupError::UnsupportedWorldBackend)
    );
    assert_eq!(
        lookup.detector_create_use_object(detector, 4, true),
        Err(LookupError::UnsupportedWorldBackend)
    );
    // Stale owners never clear: the live-detector validation reports.
    let stale = crate::script_scheduler::ActorReferenceId::from_existing(999);
    assert!(lookup.detector_erase_colls(stale, None).is_err());
}

#[test]
fn frame_switch_applies_arena_store_and_rejects_unbound_sound_frames() {
    use super::MissionLookupWorld;
    use crate::actor_world::{ActorStorageId, ActorWorld, SourceBacking};
    use crate::model_loading::ModelArena;
    use crate::script_lookup::{FrameSetOnOutcome, LookupWorldBackend};

    struct NoopDiagnostic;
    impl super::MissionProgramDiagnostic for NoopDiagnostic {
        fn message_beep(
            &mut self,
            _: &mut ActorWorld,
            _: &mut ModelArena,
            _: crate::original_program::RuntimeView<'_>,
            _: &mut Option<crate::script_scheduler::ActorReferenceId>,
            _: &mut crate::script_scheduler::FrameReferenceId,
            _: i32,
        ) -> Result<(), crate::script_lookup::LookupError> {
            Ok(())
        }
    }

    let backing = SourceBacking {
        storage: Some(ActorStorageId(1)),
        capacity: 16,
    };
    let mut world = ActorWorld::new(0, 0, backing, backing, backing).unwrap();
    let mut arena = ModelArena::default();
    let model = arena.create_model().unwrap();
    let model_ref = arena.lookup_reference(model.root());
    let sound = arena.create_sound_frame().unwrap();
    let sound_ref = arena.lookup_reference(sound);
    let mut scene = crate::script_scheduler::FrameReferenceId::from_existing(1);
    let mut diagnostic = NoopDiagnostic;
    let mut lookup = MissionLookupWorld {
        inventory_definitions: None,
        car_database: None,
        world: &mut world,
        arena: &mut arena,
        scene: &mut scene,
        diagnostic: &mut diagnostic,
        locales: super::ProgramWorldLocales {
            game_default_c_locale: true,
            ls3df_default_c_locale: true,
        },
        vehicle_sectors: None,
        freeride_traffic: None,
        m62_bridge: None,
    };
    // Ordinary frames run the core arena on/off store; the device side
    // effects report as deferred, never applied.
    assert_eq!(
        lookup.set_frame_on(model_ref, false),
        Ok(FrameSetOnOutcome {
            core_applied: true,
            device_effects_deferred: true,
        })
    );
    assert_eq!(lookup.arena.state(model.root()).unwrap().flags & 1, 0);
    assert_eq!(
        lookup.set_frame_on(model_ref, true),
        Ok(FrameSetOnOutcome {
            core_applied: true,
            device_effects_deferred: true,
        })
    );
    assert_eq!(lookup.arena.state(model.root()).unwrap().flags & 1, 1);
    // A bare frame has no mixer voice. Reject it before the arena store.
    let before = lookup.arena.state(sound).unwrap().flags;
    assert!(matches!(
        lookup.set_frame_on(sound_ref, true),
        Err(crate::script_lookup::LookupError::Backend(why)) if why.contains("FRM_SETON")
    ));
    assert_eq!(lookup.arena.state(sound).unwrap().flags, before);
    // Stale references never reach the arena.
    let stale = crate::script_scheduler::FrameReferenceId::from_existing(999);
    assert!(lookup.set_frame_on(stale, true).is_err());
}
