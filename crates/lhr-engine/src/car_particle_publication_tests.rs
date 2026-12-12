use super::{ActorWorld, SourceBacking};
use crate::{
    car_particles::tests::{definitions as particle_definitions, fixture_open, SceneFixture},
    frame_transform::FrameKey,
    game_definition_tables::{
        DefinitionKind, DefinitionTableBackend, GameDefinitionTables, TableFile,
    },
    model_loading::{ModelArena, ModelKey},
    vehicle_frame_backend::{VehicleFrameBackend, VehicleFrameMemory},
    vehicle_init::VehicleInitBackend,
};
use lhr_assets::Installation;

const PARTICLE_BEGIN: u32 = 0x63d8a4;
const PARTICLE_END: u32 = 0x63d8a8;
const RECORD_BYTES: u32 = 0x1c;

struct DefinitionFiles {
    particle_bytes: usize,
    fail_particle_close: bool,
}

impl DefinitionTableBackend for DefinitionFiles {
    type Error = &'static str;

    fn open(&mut self, kind: DefinitionKind) -> Result<Option<TableFile>, Self::Error> {
        Ok(Some(TableFile(u64::from(
            kind == DefinitionKind::Particles,
        ))))
    }
    fn seek_end(&mut self, file: TableFile) -> Result<usize, Self::Error> {
        Ok(if file == TableFile(1) {
            self.particle_bytes
        } else {
            0
        })
    }
    fn seek_begin(&mut self, _: TableFile) -> Result<(), Self::Error> {
        Ok(())
    }
    fn allocate(&mut self, bytes: usize) -> Result<Vec<u8>, Self::Error> {
        Ok(vec![0; bytes])
    }
    fn read_into(&mut self, _: TableFile, bytes: &mut [u8]) -> Result<(), Self::Error> {
        bytes.fill(0xa5);
        Ok(())
    }
    fn close(&mut self, file: TableFile) -> Result<(), Self::Error> {
        if file == TableFile(1) && self.fail_particle_close {
            return Err("synthetic particle close failure");
        }
        Ok(())
    }
}

fn definitions(particle_bytes: usize) -> GameDefinitionTables {
    let mut tables = GameDefinitionTables::default();
    assert_eq!(
        tables.load(&mut DefinitionFiles {
            particle_bytes,
            fail_particle_close: false,
        }),
        Ok(true)
    );
    tables
}

/// Init LoadParticles over the fixture Scene and its arena-backed cache.
fn load(
    world: &mut ActorWorld,
    scene: &mut SceneFixture,
    source: &GameDefinitionTables,
) -> Result<bool, String> {
    let mut open =
        |arena: &mut ModelArena, model: ModelKey, name: &[u8]| fixture_open(arena, model, name);
    world.load_car_particles_for_init(source, &mut scene.owners(&mut open))
}

fn record_words(world: &mut ActorWorld, arena: &mut ModelArena) -> Vec<u32> {
    with_car_backend(world, arena, None, |car| {
        let begin = car.read_word(PARTICLE_BEGIN).unwrap();
        let end = car.read_word(PARTICLE_END).unwrap();
        (begin..end)
            .step_by(RECORD_BYTES as usize)
            .map(|record| car.read_word(record).unwrap())
            .collect()
    })
}

fn configured_world() -> ActorWorld {
    let empty = SourceBacking {
        storage: None,
        capacity: 0,
    };
    let mut world = ActorWorld::new(0, 0, empty, empty, empty).unwrap();
    world.configure_car_resources(1).unwrap();
    world
}

fn with_car_backend<R>(
    world: &mut ActorWorld,
    arena: &mut ModelArena,
    installation: Option<&Installation>,
    operation: impl FnOnce(&mut VehicleFrameBackend<'_, VehicleFrameMemory>) -> R,
) -> R {
    world
        .car_services
        .as_mut()
        .unwrap()
        .with_precision(|services| operation(&mut services.init_backend(arena, installation)))
}

fn assert_zero_record(car: &mut VehicleFrameBackend<'_, VehicleFrameMemory>) -> u32 {
    let begin = car.read_word(PARTICLE_BEGIN).unwrap();
    assert_ne!(begin, 0);
    assert_eq!(car.read_word(PARTICLE_END).unwrap(), begin + RECORD_BYTES);
    for offset in 0..RECORD_BYTES {
        assert_eq!(car.read_byte(begin + offset).unwrap(), 0);
    }
    assert!(car.read_byte(begin + RECORD_BYTES).is_err());
    begin
}

struct ParticleInstallation(std::path::PathBuf);

impl ParticleInstallation {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "lhr-car-particle-publication-{}-{}",
            std::process::id(),
            crate::frame_lookup::incarnation()
        ));
        std::fs::create_dir(&root).unwrap();
        let fixture = Self(root);
        std::fs::create_dir(fixture.0.join("tables")).unwrap();
        std::fs::write(
            fixture.0.join(DefinitionKind::Particles.path()),
            vec![0xa5; DefinitionKind::Particles.stride()],
        )
        .unwrap();
        std::fs::write(fixture.0.join("tables/tyres.bin"), [1, 0, 0, 0, 0, 0, 0, 0]).unwrap();
        fixture
    }
}

impl Drop for ParticleInstallation {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn particle_globals_require_init_and_use_the_startup_count() {
    let fixture = ParticleInstallation::new();
    let installation = Installation::open(&fixture.0).unwrap();
    let mut scene = SceneFixture::new();
    let mut world = configured_world();
    with_car_backend(&mut world, &mut scene.arena, Some(&installation), |car| {
        for address in PARTICLE_BEGIN..PARTICLE_END + 4 {
            assert!(car.read_byte(address).is_err());
        }
        assert!(car.read_word(PARTICLE_BEGIN).is_err());
        assert!(car.read_word(PARTICLE_END).is_err());
    });
    assert_eq!(world.live_car_table_allocation_count(), 0);
    assert_eq!(world.car_particle_counts(), None);

    // An installation file with a full definition is available. The admitted
    // source contains a tail only, so its actual definition count is zero.
    let source = definitions(DefinitionKind::Particles.stride() - 1);
    let live = scene.arena.live_frame_count();
    assert_eq!(load(&mut world, &mut scene, &source), Ok(true));
    assert_eq!(scene.arena.live_frame_count(), live);
    with_car_backend(&mut world, &mut scene.arena, Some(&installation), |car| {
        assert_zero_record(car);
    });
    assert_eq!(world.car_particle_counts(), Some((1, 0)));
    assert_eq!(world.live_car_table_allocation_count(), 1);
    world.discard_car_services_host().unwrap();
    assert_eq!(world.live_car_table_allocation_count(), 0);
}

#[test]
fn particle_replacement_reuses_capacity_and_preserves_tyres_and_materials() {
    const OTHER_TABLES: [u32; 3] = [0x63d9b4, 0x63d9c8, 0x63d9cc];
    let fixture = ParticleInstallation::new();
    let installation = Installation::open(&fixture.0).unwrap();
    let mut scene = SceneFixture::new();
    let mut world = configured_world();
    let source = GameDefinitionTables::default();
    assert_eq!(world.load_car_tyres_for_init(&installation), Ok(true));
    world.load_car_materials_for_init(&source).unwrap();
    let before = world.live_car_table_allocation_count();
    assert_eq!(load(&mut world, &mut scene, &source), Ok(true));

    let (begin, other_tables) = with_car_backend(&mut world, &mut scene.arena, None, |car| {
        let begin = assert_zero_record(car);
        for offset in (4..RECORD_BYTES).step_by(4) {
            car.write_word(begin + offset, 0xa5a5_0000 | offset)
                .unwrap();
        }
        // The bounded vector header is controlled by the table owner.
        assert!(car.write_word(PARTICLE_END, u32::MAX).is_err());
        (
            begin,
            OTHER_TABLES.map(|address| car.read_word(address).unwrap()),
        )
    });
    assert_eq!(load(&mut world, &mut scene, &source), Ok(true));
    with_car_backend(&mut world, &mut scene.arena, None, |car| {
        assert_eq!(assert_zero_record(car), begin);
        assert_eq!(
            OTHER_TABLES.map(|address| car.read_word(address).unwrap()),
            other_tables
        );
        assert_eq!(
            car.read_word(other_tables[0] + 4).unwrap(),
            100f32.to_bits()
        );
        assert_eq!(car.read_word(other_tables[1]).unwrap(), 0);
    });
    assert_eq!(world.live_car_table_allocation_count(), before + 1);
    world.discard_car_services_host().unwrap();
    assert_eq!(world.live_car_table_allocation_count(), 0);
}

#[test]
fn emitters_publish_their_frame_words_and_reentry_closes_them_first() {
    let mut scene = SceneFixture::new();
    let mut world = configured_world();
    let live = scene.arena.live_frame_count();
    let source = particle_definitions(&[b"quad.i3d", b"missing.i3d", b"quad.i3d"]);
    assert_eq!(load(&mut world, &mut scene, &source), Ok(true));
    assert_eq!(world.car_particle_counts(), Some((3, 2)));
    assert_eq!(scene.arena.live_frame_count(), live + 2);
    let words = record_words(&mut world, &mut scene.arena);
    assert_eq!(words[1], 0);
    let first: Vec<FrameKey> = [words[0], words[2]]
        .map(|word| {
            let mut memory = VehicleFrameMemory::default();
            let backend = VehicleFrameBackend::new(&mut scene.arena, &mut memory);
            let key = backend.frame_key(word).unwrap();
            assert_eq!(backend.frame_address(key), Ok(word));
            key
        })
        .to_vec();
    for &emitter in &first {
        assert_eq!(
            scene.arena.frame(emitter).unwrap().name_bytes,
            b"Car_particle"
        );
    }
    let velocity = with_car_backend(&mut world, &mut scene.arena, None, |car| {
        let begin = car.read_word(PARTICLE_BEGIN).unwrap();
        [4, 8, 12].map(|offset| car.read_word(begin + offset).unwrap())
    });
    assert_eq!(velocity, [1f32.to_bits(), (-2f32).to_bits(), 0x7fc0_0001]);

    // SetParticles runs CloseParticles before copying the new vector.
    assert_eq!(load(&mut world, &mut scene, &source), Ok(true));
    for emitter in first.iter().copied() {
        assert!(scene.arena.frame(emitter).is_err());
    }
    assert_eq!(world.car_particle_counts(), Some((3, 2)));
    assert_eq!(scene.arena.live_frame_count(), live + 2);
    assert_eq!(scene.driver.next_emitor_id(), 6);

    // Disposal is refused while emitters live; terminal close releases them.
    world.close_car_particles_host(&mut scene.arena).unwrap();
    assert_eq!(world.car_particle_counts(), Some((0, 0)));
    assert_eq!(scene.arena.live_frame_count(), live);
    world.discard_car_services_host().unwrap();
    assert_eq!(world.live_car_table_allocation_count(), 0);
}

#[test]
fn close_runs_from_the_last_record_and_keeps_what_it_did_not_release() {
    let mut scene = SceneFixture::new();
    let mut world = configured_world();
    let live = scene.arena.live_frame_count();
    let source = particle_definitions(&[b"quad.i3d", b"quad.i3d"]);
    assert_eq!(load(&mut world, &mut scene, &source), Ok(true));
    let words = record_words(&mut world, &mut scene.arena);
    // Record 0 no longer names its owner: the reverse walk releases record
    // 1 first, then stops at record 0 before touching its emitter.
    with_car_backend(&mut world, &mut scene.arena, None, |car| {
        let begin = car.read_word(PARTICLE_BEGIN).unwrap();
        car.write_word(begin, words[1]).unwrap();
    });
    let error = world
        .close_car_particles_host(&mut scene.arena)
        .unwrap_err();
    assert!(error.contains("CloseParticles record 0"), "{error}");
    assert_eq!(world.car_particle_counts(), Some((2, 1)));
    assert_eq!(scene.arena.live_frame_count(), live + 1);
    // The released record keeps its stale word without an owner, so the
    // next CloseParticles stops there; the stopped load refuses re-entry
    // and disposal.
    let error = load(&mut world, &mut scene, &source).unwrap_err();
    assert!(error.contains("CloseParticles record 1"), "{error}");
    assert!(error.contains("names no owned emitter"), "{error}");
    assert!(load(&mut world, &mut scene, &source)
        .unwrap_err()
        .contains("Interrupted"));
    assert!(world.discard_car_services_host().is_err());
    assert_eq!(world.live_car_table_allocation_count(), 1);
}

#[test]
fn close_refuses_an_emitter_with_another_holder_before_any_effect() {
    let mut scene = SceneFixture::new();
    let mut world = configured_world();
    let live = scene.arena.live_frame_count();
    let source = particle_definitions(&[b"quad.i3d"]);
    assert_eq!(load(&mut world, &mut scene, &source), Ok(true));
    let words = record_words(&mut world, &mut scene.arena);
    let emitter = {
        let mut memory = VehicleFrameMemory::default();
        VehicleFrameBackend::new(&mut scene.arena, &mut memory)
            .frame_key(words[0])
            .unwrap()
    };
    let parent = scene.arena.graph.frame_parent_key(emitter).unwrap();
    assert!(parent.is_some());
    scene.arena.retain(emitter).unwrap();
    let error = world
        .close_car_particles_host(&mut scene.arena)
        .unwrap_err();
    assert!(error.contains("EmitorCleanupUnavailable"), "{error}");
    // Nothing was unlinked, destroyed or released.
    assert_eq!(scene.arena.graph.frame_parent_key(emitter).unwrap(), parent);
    assert!(scene.arena.emitor_state(emitter).unwrap().mesh.is_some());
    assert_eq!(world.car_particle_counts(), Some((1, 1)));
    // Once the other holder lets go, the same close completes.
    scene.arena.release(emitter).unwrap();
    world.close_car_particles_host(&mut scene.arena).unwrap();
    assert_eq!(world.car_particle_counts(), Some((0, 0)));
    assert_eq!(scene.arena.live_frame_count(), live);
}

#[test]
fn unowned_emitter_word_stops_close_and_host_disposal() {
    const EMITTER: u32 = 0x1234_abcd;
    let mut scene = SceneFixture::new();
    let mut world = configured_world();
    let source = GameDefinitionTables::default();
    assert_eq!(load(&mut world, &mut scene, &source), Ok(true));
    let begin = with_car_backend(&mut world, &mut scene.arena, None, |car| {
        let begin = assert_zero_record(car);
        car.write_word(begin, EMITTER).unwrap();
        car.write_word(begin + 4, 0x7654_3210).unwrap();
        begin
    });
    let error = load(&mut world, &mut scene, &source).unwrap_err();
    assert!(error.contains("CloseParticles"), "{error}");
    assert!(error.contains("0x1234abcd"), "{error}");
    assert!(load(&mut world, &mut scene, &source)
        .unwrap_err()
        .contains("Interrupted"));
    with_car_backend(&mut world, &mut scene.arena, None, |car| {
        assert_eq!(car.read_word(PARTICLE_BEGIN).unwrap(), begin);
        assert_eq!(car.read_word(PARTICLE_END).unwrap(), begin + RECORD_BYTES);
        assert_eq!(car.read_word(begin).unwrap(), EMITTER);
        assert_eq!(car.read_word(begin + 4).unwrap(), 0x7654_3210);
    });

    assert!(world.discard_car_services_host().is_err());
    assert_eq!(world.live_car_table_allocation_count(), 1);
    with_car_backend(&mut world, &mut scene.arena, None, |car| {
        assert_eq!(car.read_word(begin).unwrap(), EMITTER);
        car.write_word(begin, 0).unwrap();
    });
    assert!(world.discard_car_services_host().is_err());
    assert_eq!(world.live_car_table_allocation_count(), 1);
}

#[test]
fn interrupted_load_retains_its_frames_and_refuses_disposal() {
    let mut scene = SceneFixture::new();
    let mut world = configured_world();
    let live = scene.arena.live_frame_count();
    let source = particle_definitions(&[b"quad.i3d"]);
    let mut open = |_: &mut ModelArena, _: ModelKey, _: &[u8]| Err("cache stop".to_owned());
    let error = world
        .load_car_particles_for_init(&source, &mut scene.owners(&mut open))
        .unwrap_err();
    assert!(error.contains("cache stop"), "{error}");
    assert!(error.contains("2 live frame(s) retained"), "{error}");
    assert_eq!(world.retained_car_particle_frames(), 2);
    assert_eq!(scene.arena.live_frame_count(), live + 2);
    assert_eq!(world.car_particle_counts(), None);
    assert!(load(&mut world, &mut scene, &source)
        .unwrap_err()
        .contains("Interrupted"));
    assert!(world.discard_car_services_host().is_err());
}

#[test]
fn interrupted_definition_intake_cannot_publish_from_an_old_zero_count() {
    let mut scene = SceneFixture::new();
    let mut world = configured_world();
    let mut source = GameDefinitionTables::default();
    assert!(source
        .load(&mut DefinitionFiles {
            particle_bytes: DefinitionKind::Particles.stride(),
            fail_particle_close: true,
        })
        .is_err());
    assert_eq!(source.count(DefinitionKind::Particles), 0);
    assert!(load(&mut world, &mut scene, &source)
        .unwrap_err()
        .contains("ParticleDefinitionIntakeInterrupted"));
    assert_eq!(world.live_car_table_allocation_count(), 0);
    with_car_backend(&mut world, &mut scene.arena, None, |car| {
        assert!(car.read_word(PARTICLE_BEGIN).is_err());
    });
}
