use super::*;
use crate::actor_frames::ModelActorFrames;
use crate::human_actor::ActorDataReader;
use crate::model_loading::ModelArena;
use crate::pumper_actor::PumperSeed;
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
fn pumper_world(capacity: usize) -> ActorWorld {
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
    fn allocate_pumper(
        &mut self,
        bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, PumperSeed)>, String> {
        assert_eq!(bytes, 0x2ac);
        if self.null {
            return Ok(None);
        }
        self.identity += 1;
        Ok(Some((
            self.identity,
            seed(),
            PumperSeed {
                bytes_00_2ab: [0xa5; 0x2ac],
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
    world.create_actor(25, heap).unwrap().unwrap()
}
fn slot_ids() -> [i32; 6] {
    let bytes: Vec<u8> = (0x10u8..0x28u8).collect();
    std::array::from_fn(|i| i32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap()))
}
fn full_payload() -> Vec<u8> {
    let mut payload = vec![0x7fu8];
    payload.extend(0x11111111u32.to_le_bytes());
    payload.extend(0x22222222u32.to_le_bytes());
    payload.extend(0x33333333u32.to_le_bytes());
    payload.extend(0x44444444u32.to_le_bytes());
    payload.extend((0x10u8..0x28u8).collect::<Vec<_>>());
    payload
}
#[test]
fn pumper_factory_constructs_exact_derived_bytes_and_kind() {
    let mut world = pumper_world(8);
    let mut heap = Heap {
        identity: 0x81000000,
        ..Heap::default()
    };
    let actor = actor(&mut world, &mut heap);
    assert_eq!(world.state(actor).unwrap().word_10, 25);
    assert_eq!(world.state(actor).unwrap().vtable, ActorVtable::Pumper);
    let pumper = world.pumper(actor).unwrap();
    assert_eq!((pumper.home_node_id, pumper.pump_node_id), (0x29a, 0x29b));
    assert_eq!((pumper.id, pumper.dabing_id), (0, 0x497cc));
    assert_eq!(pumper.sound_ids[0], 0x1e);
    // Without InitAnimIndex (_anim_index_ == NULL), GetAnimIndex(1) returns -1.
    assert_eq!((pumper.anim, pumper.next_anim), (u32::MAX, u32::MAX));
    assert!(world.inspect_pumper(actor).is_some());
    let mut with_index = pumper_world(8);
    let anim_index = crate::animation_catalog::OriginalAnimationIndex::init_original();
    with_index.set_anim_index(anim_index.table().clone());
    let mut heap2 = Heap {
        identity: 0x81000400,
        ..Heap::default()
    };
    let actor2 = self::actor(&mut with_index, &mut heap2);
    let pumper2 = with_index.pumper(actor2).unwrap();
    assert_eq!((pumper2.anim, pumper2.next_anim), (0, 0));
    let mut empty = pumper_world(8);
    let mut null = Heap {
        null: true,
        ..Heap::default()
    };
    assert_eq!(empty.create_actor(25, &mut null).unwrap(), None);
    assert_eq!(empty.actor_count, 9);
}
#[test]
fn pumper_load_data_reads_guarded_fields_and_slot_block() {
    let mut world = pumper_world(8);
    let mut heap = Heap {
        identity: 0x81000000,
        ..Heap::default()
    };
    let actor = actor(&mut world, &mut heap);
    let payload = full_payload();
    assert_eq!(payload.len(), 41);
    let mut reader = ActorDataReader::new(&payload);
    assert_eq!(world.load_pumper_data(actor, &mut reader), Ok(41));
    assert_eq!(reader.position(), 41);
    let pumper = world.pumper(actor).unwrap();
    assert_eq!(pumper.home_node_id, 0x11111111);
    assert_eq!(pumper.pump_node_id, 0x22222222);
    assert_eq!(pumper.dabing_id, 0x33333333);
    assert_eq!(pumper.id, 0x44444444);
    assert_eq!(pumper.sound_ids, slot_ids());
    assert_eq!(world.phase(actor), Ok(ActorPhase::Ready));
    // An empty payload consumes nothing and still succeeds.
    let mut reader = ActorDataReader::new(&[]);
    assert_eq!(world.load_pumper_data(actor, &mut reader), Ok(0));
    // A flag-only payload keeps every constructor value.
    let mut reader = ActorDataReader::new(&[0x7fu8]);
    assert_eq!(world.load_pumper_data(actor, &mut reader), Ok(1));
    let pumper = world.pumper(actor).unwrap();
    assert_eq!(pumper.home_node_id, 0x11111111);
    // A short slot block keeps the loaded slots.
    let mut reader = ActorDataReader::new(&payload[..20]);
    assert_eq!(world.load_pumper_data(actor, &mut reader), Ok(17));
    let pumper = world.pumper(actor).unwrap();
    assert_eq!(pumper.id, 0x44444444);
    assert_eq!(pumper.sound_ids, slot_ids());
    let i = world.index(actor).unwrap();
    world.actors[i].pumper = None;
    let mut reader = ActorDataReader::new(&payload);
    assert_eq!(
        world.load_pumper_data(actor, &mut reader),
        Err(ActorWorldError::NotPumper)
    );
}
#[test]
fn pumper_release_decrements_and_deletes_at_zero() {
    let mut world = pumper_world(8);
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
            .release_pumper(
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
            .release_pumper(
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
