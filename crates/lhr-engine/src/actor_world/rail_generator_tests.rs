use super::*;
use crate::actor_frames::ModelActorFrames;
use crate::model_loading::ModelArena;
use crate::rail_generator::RailGeneratorSeed;
fn seed() -> BaseActorSeed {
    BaseActorSeed {
        word_0e: 0xaabb,
        actor_id: 0x1234,
        state_1c: 0x87654321,
        bytes_21_5f: [0x21; 63],
        bytes_64_65: [0x65; 2],
        byte_67: 0x67,
        release_frame: 1,
        bytes_6d_6f: [0x6f; 3],
    }
}
fn rail_world(capacity: usize) -> ActorWorld {
    let b = SourceBacking {
        storage: (capacity != 0).then_some(ActorStorageId(1)),
        capacity,
    };
    ActorWorld::new(9, 100, b, b, b).unwrap()
}
#[derive(Default)]
struct Heap {
    identity: u32,
    null: bool,
    actor_freed: bool,
}
impl ActorAllocationBackend for Heap {
    fn allocate_actor(&mut self, _: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
        Err("base allocation outside fixture".into())
    }
    fn allocate_rail_generator(
        &mut self,
        bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, RailGeneratorSeed)>, String> {
        assert_eq!(bytes, 0x84);
        if self.null {
            return Ok(None);
        }
        self.identity += 1;
        Ok(Some((
            self.identity,
            seed(),
            RailGeneratorSeed {
                bytes_00_83: [0xa5; 0x84],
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
impl ActorDeallocationBackend for Heap {
    fn free_actor(&mut self, _: &ActorWorld, identity: u32) -> Result<(), String> {
        assert_eq!(identity, self.identity);
        self.actor_freed = true;
        Ok(())
    }
}
fn actor(world: &mut ActorWorld, heap: &mut Heap) -> ActorReferenceId {
    world.create_actor(38, heap).unwrap().unwrap()
}
struct Frames;
impl ActorFrameBackend for Frames {
    fn actor_data(
        &mut self,
        _: &mut ActorWorld,
        _: FrameReferenceId,
    ) -> Result<FrameActorData, String> {
        Err("rail test has no frame data".into())
    }
    fn clear_actor_data(&mut self, _: &mut ActorWorld, _: FrameReferenceId) -> Result<(), String> {
        Ok(())
    }
    fn find_child(
        &mut self,
        _: &mut ActorWorld,
        _: FrameReferenceId,
        _: &[u8],
        _: u32,
    ) -> Result<Option<FrameReferenceId>, String> {
        Ok(None)
    }
    fn set_child_enabled(
        &mut self,
        _: &mut ActorWorld,
        _: FrameReferenceId,
        _: u32,
    ) -> Result<(), String> {
        Ok(())
    }
    fn release_frame(&mut self, _: &mut ActorWorld, _: FrameReferenceId) -> Result<(), String> {
        Ok(())
    }
}
#[test]
fn rail_init_returns_true_without_base_call() {
    // Native Init stores the frame and returns true (C_rail_generator
    // .cpp:26-30); the frame store is unobservable on the host.
    let mut world = rail_world(8);
    let mut heap = Heap::default();
    let actor = actor(&mut world, &mut heap);
    let mut frames = Frames;
    assert_eq!(world.init(actor, None, &mut frames), Ok(true));
    assert_eq!(
        world.init(actor, Some(FrameReferenceId::from_existing(7)), &mut frames),
        Ok(true)
    );
}
#[test]
fn rail_factory_constructs_kind_marker_without_derived_writes() {
    let mut world = rail_world(8);
    let mut heap = Heap {
        identity: 0x81000000,
        ..Heap::default()
    };
    let actor = actor(&mut world, &mut heap);
    assert_eq!(world.state(actor).unwrap().word_10, 38);
    assert_eq!(
        world.state(actor).unwrap().vtable,
        ActorVtable::RailGenerator
    );
    assert_eq!(world.rail_generator(actor).unwrap().bytes(), &[0xa5; 0x84]);
    assert!(world.inspect_rail_generator(actor).is_some());
    let mut empty = rail_world(8);
    let mut null = Heap {
        null: true,
        ..Heap::default()
    };
    assert_eq!(empty.create_actor(38, &mut null).unwrap(), None);
    assert_eq!(empty.actor_count, 9);
}
#[test]
fn rail_load_data_parses_version_vehicles_and_period_with_truncation_guards() {
    let mut world = rail_world(8);
    let mut heap = Heap {
        identity: 0x81000000,
        ..Heap::default()
    };
    let actor = actor(&mut world, &mut heap);
    // Constructor defaults per C_rail_generator.cpp:44-45.
    assert_eq!(
        world.rail_generator_data(actor),
        Ok(&RailGeneratorData {
            version: None,
            num_vehicles: 1,
            ai_period: 5000,
        })
    );
    // Zero-payload compatibility entry keeps defaults.
    assert_eq!(world.load_rail_generator_data(actor), Ok(0));
    assert_eq!(world.phase(actor), Ok(ActorPhase::Ready));

    // Full 9-byte payload (+ trailing byte untouched).
    let mut payload = vec![0u8];
    payload.extend_from_slice(&4u32.to_le_bytes());
    payload.extend_from_slice(&12_500u32.to_le_bytes());
    payload.push(0xfe);
    let mut reader = ActorDataReader::new(&payload);
    assert_eq!(
        world.load_rail_generator_chunk_data(actor, &mut reader),
        Ok(9)
    );
    assert_eq!(reader.position(), 9);
    assert_eq!(
        world.rail_generator_data(actor),
        Ok(&RailGeneratorData {
            version: Some(0),
            num_vehicles: 4,
            ai_period: 12_500,
        })
    );

    // Truncated 1-byte payload updates version only; 4-byte leaves num_vehicles;
    // 5-byte updates version + num_vehicles and leaves ai_period; 8-byte leaves ai_period.
    let mut r1 = ActorDataReader::new(&[7u8]);
    assert_eq!(world.load_rail_generator_chunk_data(actor, &mut r1), Ok(1));
    assert_eq!(world.rail_generator_data(actor).unwrap().version, Some(7));
    assert_eq!(world.rail_generator_data(actor).unwrap().num_vehicles, 4);
    assert_eq!(world.rail_generator_data(actor).unwrap().ai_period, 12_500);

    let mut r4 = ActorDataReader::new(&[2u8, 9, 9, 9]);
    assert_eq!(world.load_rail_generator_chunk_data(actor, &mut r4), Ok(1));
    assert_eq!(r4.position(), 1);
    assert_eq!(world.rail_generator_data(actor).unwrap().num_vehicles, 4);

    let mut p8 = vec![3u8];
    p8.extend_from_slice(&9u32.to_le_bytes());
    p8.extend_from_slice(&[0xaa, 0xbb, 0xcc]);
    let mut r8 = ActorDataReader::new(&p8);
    assert_eq!(world.load_rail_generator_chunk_data(actor, &mut r8), Ok(5));
    assert_eq!(r8.position(), 5);
    assert_eq!(
        world.rail_generator_data(actor),
        Ok(&RailGeneratorData {
            version: Some(3),
            num_vehicles: 9,
            ai_period: 12_500,
        })
    );

    let i = world.index(actor).unwrap();
    world.actors[i].rail_generator = None;
    assert_eq!(
        world.load_rail_generator_data(actor),
        Err(ActorWorldError::NotRailGenerator)
    );
    let mut empty = ActorDataReader::new(&[]);
    assert_eq!(
        world.load_rail_generator_chunk_data(actor, &mut empty),
        Err(ActorWorldError::NotRailGenerator)
    );
}
#[test]
fn rail_release_decrements_and_deletes_at_zero() {
    let mut world = rail_world(8);
    let mut heap = Heap {
        identity: 0x81000000,
        ..Heap::default()
    };
    let actor = actor(&mut world, &mut heap);
    let i = world.index(actor).unwrap();
    world.actors[i].state.references = 2;
    let mut arena = ModelArena::default();
    assert_eq!(
        world
            .release_rail_generator(
                actor,
                &mut ModelActorFrames::borrow(&mut arena, true),
                &mut heap
            )
            .unwrap(),
        1
    );
    assert!(!heap.actor_freed);
    assert_eq!(
        world
            .release_rail_generator(
                actor,
                &mut ModelActorFrames::borrow(&mut arena, true),
                &mut heap
            )
            .unwrap(),
        0
    );
    assert!(heap.actor_freed);
    assert_eq!(world.inspect(actor).unwrap().0, ActorPhase::Dead);
    assert_eq!(world.actor_count, 9);
    assert_eq!(world.inspect(actor).unwrap().1.vtable, ActorVtable::Base);
}
