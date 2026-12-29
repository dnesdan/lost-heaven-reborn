use super::*;
use crate::actor_frames::ModelActorFrames;
use crate::car_actor::CarSeed;
use crate::car_ex_actor::CarExSeed;
use crate::human_actor::ActorDataReader;
use crate::model_loading::ModelArena;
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
fn car_ex_world(capacity: usize) -> ActorWorld {
    let b = SourceBacking {
        storage: (capacity != 0).then_some(ActorStorageId(1)),
        capacity,
    };
    let mut world = ActorWorld::new(9, 100, b, b, b).unwrap();
    world.configure_car_resources(1).unwrap();
    world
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
    fn allocate_car_ex(
        &mut self,
        bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, CarExSeed)>, String> {
        assert_eq!(bytes, 0x227c);
        if self.null {
            return Ok(None);
        }
        self.identity += 1;
        Ok(Some((
            self.identity,
            seed(),
            CarExSeed {
                car: CarSeed {
                    allocator_fill: 0xa5,
                    constructor_allocator_tag: 0x79,
                    vehicle_allocator_tag: 0xb3,
                },
                bytes_221c_227b: [0x3c; 0x60],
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
    world.create_actor(36, heap).unwrap().unwrap()
}
fn car_payload() -> Vec<u8> {
    let packed = vec![0; 4385];
    let mut compressed = b"COMP".to_vec();
    compressed.extend(4385u32.to_le_bytes());
    compressed.extend((4385u32 + 13).to_le_bytes());
    compressed.push(0xff);
    compressed.extend(packed);
    let mut payload = 1u32.to_le_bytes().to_vec();
    payload.extend((compressed.len() as u32).to_le_bytes());
    payload.extend(compressed);
    payload
}
#[test]
fn car_ex_factory_constructs_extended_bytes_and_kind() {
    let mut world = car_ex_world(8);
    let mut heap = Heap {
        // Car-compat domain needs small identities (see CarState::allocation):
        // default Heap starts at 1, unlike the 0x81000000 pattern elsewhere.
        ..Heap::default()
    };
    let actor = actor(&mut world, &mut heap);
    assert_eq!(world.state(actor).unwrap().word_10, 36);
    assert_eq!(world.state(actor).unwrap().vtable, ActorVtable::CarEx);
    assert_eq!(world.car_ex(actor).unwrap().tail_bytes(), &[0x3c; 0x60]);
    assert!(world.inspect_car_ex(actor).is_some());
    assert!(world.car(actor).is_ok());
    assert!(world.can_use_truck(actor).unwrap());
    let mut empty = car_ex_world(8);
    let mut null = Heap {
        null: true,
        ..Heap::default()
    };
    assert_eq!(empty.create_actor(36, &mut null).unwrap(), None);
    assert_eq!(empty.actor_count, 9);
}
#[test]
fn car_ex_load_data_rva_2f110_delegates_to_car_load_data_with_bounds() {
    // GAME 0x42f110 (RVA 0x2f110), mafia-re game/vehicles/C_car_ex.cpp:226-229:
    // C_car_ex::LoadData delegates directly to C_car::LoadData(chunk).
    let mut world = car_ex_world(8);
    let mut heap = Heap::default();
    let truck1 = actor(&mut world, &mut heap);

    // Version != 1 returns Ok(false) and consumes only the 4-byte version word.
    let bad_ver = 2u32.to_le_bytes();
    let mut reader = ActorDataReader::new(&bad_ver);
    assert_eq!(
        world.load_car_data(truck1, &mut reader, &mut ModelArena::default()),
        Ok(false)
    );
    assert_eq!(reader.position(), 4);
    assert_eq!(world.phase(truck1), Ok(ActorPhase::Ready));

    // Non-COMP payload returns Ok(false) cleanly without interrupting.
    let mut bad_magic = 1u32.to_le_bytes().to_vec();
    bad_magic.extend_from_slice(&16u32.to_le_bytes());
    bad_magic.extend_from_slice(&[0u8; 16]);
    let mut reader = ActorDataReader::new(&bad_magic);
    assert_eq!(
        world.load_car_data(truck1, &mut reader, &mut ModelArena::default()),
        Ok(false)
    );
    assert_eq!(reader.position(), bad_magic.len());
    assert_eq!(world.phase(truck1), Ok(ActorPhase::Ready));

    // Valid COMP payload executes full decode -> ReadSaveStruct -> InitCar;
    // without prior finish_init, InitCar reports NoContinuation after
    // consuming the entire payload and converting ReadSaveStruct, matching
    // base C_car::LoadData identically.
    let payload = car_payload();
    let mut reader = ActorDataReader::new(&payload);
    let result = world.load_car_data(truck1, &mut reader, &mut ModelArena::default());
    assert_eq!(reader.position(), payload.len());
    assert_eq!(
        result,
        Err(ActorWorldError::Effect {
            stage: "car_load_data",
            detail: "car LoadData: Effect(\"car source parameters: NoContinuation\")".into(),
        })
    );
    assert_eq!(world.phase(truck1), Ok(ActorPhase::LoadingInterrupted));

    // Anti-OOM: huge declared compressed size (> 16 MiB) is rejected cleanly.
    let mut world_oom = car_ex_world(8);
    let mut heap_oom = Heap::default();
    let truck_oom = actor(&mut world_oom, &mut heap_oom);
    let mut huge = 1u32.to_le_bytes().to_vec();
    huge.extend_from_slice(&u32::MAX.to_le_bytes());
    let mut reader = ActorDataReader::new(&huge);
    assert!(matches!(
        world_oom.load_car_data(truck_oom, &mut reader, &mut ModelArena::default()),
        Err(ActorWorldError::Effect {
            stage: "car_load_data",
            ..
        })
    ));
    assert_eq!(
        world_oom.phase(truck_oom),
        Ok(ActorPhase::LoadingInterrupted)
    );

    // Truncated payload (< 4 bytes) fails cleanly on a fresh CarEx.
    let mut world2 = car_ex_world(8);
    let mut heap2 = Heap::default();
    let actor2 = actor(&mut world2, &mut heap2);
    let mut short_reader = ActorDataReader::new(&[1u8, 0]);
    assert!(matches!(
        world2.load_car_data(actor2, &mut short_reader, &mut ModelArena::default()),
        Err(ActorWorldError::Effect {
            stage: "car_load_data",
            ..
        })
    ));
    assert_eq!(world2.phase(actor2), Ok(ActorPhase::LoadingInterrupted));

    // CarEx missing its car half reports NotCarEx.
    let mut world3 = car_ex_world(8);
    let mut heap3 = Heap::default();
    let actor3 = actor(&mut world3, &mut heap3);
    let i3 = world3.index(actor3).unwrap();
    world3.actors[i3].car = None;
    let mut reader3 = ActorDataReader::new(&payload);
    assert_eq!(
        world3.load_car_data(actor3, &mut reader3, &mut ModelArena::default()),
        Err(ActorWorldError::NotCarEx)
    );
}
#[test]
fn car_ex_passengers_add_once_and_remove() {
    let mut world = car_ex_world(8);
    let mut heap = Heap {
        // Car-compat domain needs small identities (see CarState::allocation):
        // default Heap starts at 1, unlike the 0x81000000 pattern elsewhere.
        ..Heap::default()
    };
    let truck = actor(&mut world, &mut heap);
    let rider = actor(&mut world, &mut heap);
    assert!(world.dc_add_person(truck, rider).unwrap());
    assert!(!world.dc_add_person(truck, rider).unwrap());
    assert_eq!(world.car_ex_passengers(truck).unwrap(), &[rider]);
    assert!(!world.dc_del_person(truck, truck).unwrap());
    assert!(world.dc_del_person(truck, rider).unwrap());
    assert!(world.car_ex_passengers(truck).unwrap().is_empty());
    let stale = ActorLifetime::for_existing(0xdeadbeef).reference();
    assert_eq!(
        world.dc_add_person(truck, stale),
        Err(ActorWorldError::StaleActor(stale))
    );
    let i = world.index(truck).unwrap();
    world.actors[i].car_ex = None;
    assert_eq!(
        world.dc_add_person(truck, rider),
        Err(ActorWorldError::NotCarEx)
    );
}
#[test]
fn car_ex_release_uses_shared_car_deleting_wrapper() {
    let mut world = car_ex_world(8);
    let mut heap = Heap {
        // Car-compat domain needs small identities (see CarState::allocation):
        // default Heap starts at 1, unlike the 0x81000000 pattern elsewhere.
        ..Heap::default()
    };
    let actor = actor(&mut world, &mut heap);
    let i = world.index(actor).unwrap();
    world.actors[i].state.references = 2;
    let mut arena = ModelArena::default();
    assert_eq!(
        world
            .release_car(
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
            .release_car(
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
