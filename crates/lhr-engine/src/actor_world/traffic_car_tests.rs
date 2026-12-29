use super::*;
use crate::actor_frames::ModelActorFrames;
use crate::human_actor::ActorDataReader;
use crate::model_loading::ModelArena;
use crate::traffic_car_actor::TrafficCarSeed;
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
fn traffic_world(capacity: usize) -> ActorWorld {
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
    fn allocate_traffic_car(
        &mut self,
        bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, TrafficCarSeed)>, String> {
        assert_eq!(bytes, 0x26c);
        if self.null {
            return Ok(None);
        }
        self.identity += 1;
        Ok(Some((
            self.identity,
            seed(),
            TrafficCarSeed {
                bytes_00_26b: [0xa5; 0x26c],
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
    world.create_actor(12, heap).unwrap().unwrap()
}
fn element(name: &[u8]) -> Vec<u8> {
    let mut record = vec![0u8; 0x20];
    let length = name.len().min(0x1d);
    record[..length].copy_from_slice(&name[..length]);
    record[0x14..0x18].copy_from_slice(&0x11111111u32.to_le_bytes());
    record[0x18..0x1c].copy_from_slice(&0x22222222u32.to_le_bytes());
    record[0x1c] = 0x33;
    record[0x1d] = 0x44;
    record
}
#[test]
fn traffic_factory_constructs_exact_derived_bytes_and_kind() {
    let mut world = traffic_world(8);
    let mut heap = Heap {
        identity: 0x81000000,
        ..Heap::default()
    };
    let actor = actor(&mut world, &mut heap);
    assert_eq!(world.state(actor).unwrap().word_10, 12);
    assert_eq!(world.state(actor).unwrap().vtable, ActorVtable::TrafficCar);
    let car = world.traffic_car(actor).unwrap();
    assert_eq!(car.speed_word(), 0x43340000);
    assert_eq!(car.count_word(), 0);
    assert_eq!(car.element_count(), 0);
    assert!(world.inspect_traffic_car(actor).is_some());
    assert_eq!(world.traffic_tuning().unit_floats, [0x3f800000; 3]);
    world.refresh_traffic_tuning();
    assert_eq!(world.traffic_tuning().copy_target, 0);
    let mut empty = traffic_world(8);
    let mut null = Heap {
        null: true,
        ..Heap::default()
    };
    assert_eq!(empty.create_actor(12, &mut null).unwrap(), None);
    assert_eq!(empty.actor_count, 9);
}
#[test]
fn traffic_load_data_reads_versioned_header_and_elements() {
    let mut world = traffic_world(8);
    let mut heap = Heap {
        identity: 0x81000000,
        ..Heap::default()
    };
    let actor = actor(&mut world, &mut heap);
    let mut payload = vec![5u8, 0, 0, 0];
    payload.extend(184.0f32.to_le_bytes());
    payload.extend(150.0f32.to_le_bytes());
    payload.extend(170.0f32.to_le_bytes());
    payload.extend(6u32.to_le_bytes());
    payload.extend(2u32.to_le_bytes());
    payload.extend(element(b"fordttud"));
    payload.extend(element(b"fordtru"));
    assert_eq!(payload.len(), 4 + 16 + 4 + 64);
    let mut reader = ActorDataReader::new(&payload);
    assert_eq!(world.load_traffic_car_data(actor, &mut reader), Ok(88));
    assert_eq!(reader.position(), 88);
    let car = world.traffic_car(actor).unwrap();
    assert_eq!(
        f32::from_le_bytes(car.bytes()[0x224..0x228].try_into().unwrap()),
        184.0
    );
    assert_eq!(car.count_word(), 2);
    assert_eq!(car.element_count(), 2);
    assert_eq!(&car.elements()[..9], b"fordttud\0");
    assert_eq!(&car.elements()[0x20..0x28], b"fordtru\0");
    assert_eq!(world.phase(actor), Ok(ActorPhase::Ready));
    // Unknown versions consume only the version word.
    let mut reader = ActorDataReader::new(&[6u8, 0, 0, 0, 1, 2]);
    assert_eq!(world.load_traffic_car_data(actor, &mut reader), Ok(4));
    // A missing version word consumes nothing and still succeeds.
    let mut reader = ActorDataReader::new(&[5u8, 0]);
    assert_eq!(world.load_traffic_car_data(actor, &mut reader), Ok(0));
    // Truncated element tails stay fully zeroed: the native guard skips
    // short whole elements without consuming them.
    let mut reader = ActorDataReader::new(&payload[..40]);
    assert_eq!(world.load_traffic_car_data(actor, &mut reader), Ok(24));
    let car = world.traffic_car(actor).unwrap();
    assert_eq!(car.count_word(), 2);
    assert_eq!(car.element_count(), 2);
    assert_eq!(car.elements(), &[0u8; 64]);
    let i = world.index(actor).unwrap();
    world.actors[i].traffic_car = None;
    let mut reader = ActorDataReader::new(&payload);
    assert_eq!(
        world.load_traffic_car_data(actor, &mut reader),
        Err(ActorWorldError::NotTrafficCar)
    );
}
#[test]
fn traffic_release_decrements_and_deletes_at_zero() {
    let mut world = traffic_world(8);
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
            .release_traffic_car(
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
            .release_traffic_car(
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
