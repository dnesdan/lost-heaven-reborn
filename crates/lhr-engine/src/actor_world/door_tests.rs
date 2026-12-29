use super::*;
use crate::actor_frames::ModelActorFrames;
use crate::door_actor::DoorSeed;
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
fn door_world(capacity: usize) -> ActorWorld {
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
    fn allocate_door(
        &mut self,
        bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, DoorSeed)>, String> {
        assert_eq!(bytes, 0x1b8);
        if self.null {
            return Ok(None);
        }
        self.identity += 1;
        Ok(Some((
            self.identity,
            seed(),
            DoorSeed {
                bytes_00_1b7: [0xa5; 0x1b8],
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
    world.create_actor(6, heap).unwrap().unwrap()
}
fn v8_payload() -> Vec<u8> {
    let mut payload = vec![8u8, 0, 0, 0];
    payload.push(0x11); // 0x11c lock flag
    payload.push(0x22); // 0x11d
    payload.push(0x33); // 0x11e
    payload.extend(0x12345678u32.to_le_bytes()); // 0x120
    payload.push(0x44); // 0x124
    payload.push(0x55); // 0x125
    payload.extend(0x9abcdef0u32.to_le_bytes()); // 0x128
    payload.extend(0x0fedcba9u32.to_le_bytes()); // 0x12c
    let mut open = [0u8; 16];
    open[..9].copy_from_slice(b"open.wav\0");
    payload.extend(open);
    let mut close = [0u8; 16];
    close[..10].copy_from_slice(b"close.wav\0");
    payload.extend(close);
    let mut locked = [0u8; 16];
    locked[..11].copy_from_slice(b"locked.wav\0");
    payload.extend(locked);
    payload.push(0x66); // 0x164
    payload
}
#[test]
fn door_factory_constructs_exact_derived_bytes_and_kind() {
    let mut world = door_world(8);
    let mut heap = Heap {
        identity: 0x81000000,
        ..Heap::default()
    };
    let actor = actor(&mut world, &mut heap);
    assert_eq!(world.state(actor).unwrap().word_10, 6);
    assert_eq!(world.state(actor).unwrap().vtable, ActorVtable::Door);
    let door = world.door(actor).unwrap();
    assert_eq!(door.open_speed.to_bits(), 0x3b83126f);
    assert_eq!(door.open_away, 1);
    assert_eq!(door.max_angle.to_bits(), 0x3fc90fdb);
    assert!(world.inspect_door(actor).is_some());
    // The constructor's default names are the door's own members.
    let door = world.door(actor).unwrap();
    assert_eq!(door.open_sound(), b"d_woodop.wav");
    assert_eq!(door.close_sound(), b"d_woodcl.wav");
    assert_eq!(door.locked_sound(), b"d_woodlo.wav");
    let mut empty = door_world(8);
    let mut null = Heap {
        null: true,
        ..Heap::default()
    };
    assert_eq!(empty.create_actor(6, &mut null).unwrap(), None);
    assert_eq!(empty.actor_count, 9);
}
#[test]
fn door_load_data_dispatches_versions_and_counts_bytes() {
    let mut world = door_world(8);
    let mut heap = Heap {
        identity: 0x81000000,
        ..Heap::default()
    };
    let actor = actor(&mut world, &mut heap);
    let payload = v8_payload();
    assert_eq!(payload.len(), 70);
    let mut reader = ActorDataReader::new(&payload);
    assert_eq!(world.load_door_data(actor, &mut reader), Ok(70));
    assert_eq!(reader.position(), 70);
    let door = world.door(actor).unwrap();
    assert_eq!(door.passive, 0x11);
    assert_eq!(door.open_away, 0x22);
    assert_eq!(door.reverse, 0x33);
    assert_eq!(door.open_speed.to_bits(), 0x9abcdef0);
    assert_eq!(door.open_sound(), b"open.wav");
    assert_eq!(door.close_sound(), b"close.wav");
    assert_eq!(door.locked_sound(), b"locked.wav");
    assert_eq!(door.in_omni_sector, 0x66);
    assert_eq!(world.phase(actor), Ok(ActorPhase::Ready));
    // Unknown versions consume only the version word.
    let mut reader = ActorDataReader::new(&[9u8, 0, 0, 0, 1, 2, 3]);
    assert_eq!(world.load_door_data(actor, &mut reader), Ok(4));
    assert_eq!(reader.position(), 4);
    // A missing version word consumes nothing and still succeeds.
    let mut reader = ActorDataReader::new(&[8u8, 0]);
    assert_eq!(world.load_door_data(actor, &mut reader), Ok(0));
    // Truncated version-8 tails keep prior values field by field: each
    // guarded read stands alone, so later narrow reads still land after
    // a skipped wide one, exactly like the native guard chain.
    let mut reader = ActorDataReader::new(&payload[..10]);
    assert_eq!(world.load_door_data(actor, &mut reader), Ok(10));
    let door = world.door(actor).unwrap();
    assert_eq!(door.passive, 0x11);
    assert_eq!(door.max_angle.to_bits(), 0x12345678);
    assert_eq!(door.open, 0x78);
    assert_eq!(door.locked, 0x56);
    assert_eq!(door.open_speed.to_bits(), 0x9abcdef0);
    assert_eq!(door.in_omni_sector, 0x34);
    let i = world.index(actor).unwrap();
    world.actors[i].door = None;
    let mut reader = ActorDataReader::new(&payload);
    assert_eq!(
        world.load_door_data(actor, &mut reader),
        Err(ActorWorldError::NotDoor)
    );
}
#[test]
fn door_older_versions_consume_their_prefixes() {
    let mut world = door_world(8);
    let mut heap = Heap {
        identity: 0x81000000,
        ..Heap::default()
    };
    let actor = actor(&mut world, &mut heap);
    // Version 5: 4 + 1+4+1+1+4+4+16 + 16+16 tail names.
    let mut payload = vec![5u8, 0, 0, 0, 0x31];
    payload.extend(0x11111111u32.to_le_bytes());
    payload.extend([0x32, 0x33]);
    payload.extend(0x22222222u32.to_le_bytes());
    payload.extend(0x33333333u32.to_le_bytes());
    payload.extend([0x77u8; 16]);
    payload.extend([0x88u8; 16]);
    payload.extend([0x99u8; 16]);
    assert_eq!(payload.len(), 67);
    let mut reader = ActorDataReader::new(&payload);
    assert_eq!(world.load_door_data(actor, &mut reader), Ok(67));
    let door = world.door(actor).unwrap();
    assert_eq!(door.open_away, 1);
    assert_eq!(door.reverse, 0x31);
    assert_eq!(door.close_sound(), &[0x88u8; 16][..]);
    // Version 6 adds the 0x11d leading byte.
    let mut payload = vec![6u8, 0, 0, 0, 0x41];
    payload.extend([0u8; 63]);
    let mut reader = ActorDataReader::new(&payload);
    assert_eq!(world.load_door_data(actor, &mut reader), Ok(68));
    assert_eq!(world.door(actor).unwrap().open_away, 0x41);
    // Version 7 adds the 0x11c leading byte.
    let mut payload = vec![7u8, 0, 0, 0, 0x51, 0x52];
    payload.extend([0u8; 63]);
    let mut reader = ActorDataReader::new(&payload);
    assert_eq!(world.load_door_data(actor, &mut reader), Ok(69));
    let door = world.door(actor).unwrap();
    assert_eq!(door.passive, 0x51);
    assert_eq!(door.open_away, 0x52);
}
#[test]
fn door_release_decrements_and_deletes_at_zero() {
    let mut world = door_world(8);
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
            .release_door(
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
            .release_door(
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
