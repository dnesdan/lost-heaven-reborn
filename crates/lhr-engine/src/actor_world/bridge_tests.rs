use super::*;
use crate::actor_frames::ModelActorFrames;
use crate::bridge_actor::BridgeSeed;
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
fn bridge_world(capacity: usize) -> ActorWorld {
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
    fn allocate_bridge(
        &mut self,
        bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, BridgeSeed)>, String> {
        assert_eq!(bytes, 0x194);
        if self.null {
            return Ok(None);
        }
        self.identity += 1;
        Ok(Some((
            self.identity,
            seed(),
            BridgeSeed {
                bytes_00_193: [0xa5; 0x194],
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
    world.create_actor(20, heap).unwrap().unwrap()
}
#[test]
fn bridge_factory_constructs_exact_derived_bytes_and_kind() {
    let mut world = bridge_world(8);
    let mut heap = Heap {
        identity: 0x81000000,
        ..Heap::default()
    };
    let actor = actor(&mut world, &mut heap);
    assert_eq!(world.state(actor).unwrap().word_10, 20);
    assert_eq!(world.state(actor).unwrap().vtable, ActorVtable::Bridge);
    let bridge = world.bridge(actor).unwrap();
    assert_eq!(bridge.bytes()[0x1c], 0x81);
    assert_eq!(bridge.bytes()[0x20], 0x81);
    assert_eq!(
        u32::from_le_bytes(bridge.bytes()[0x178..0x17c].try_into().unwrap()),
        0x3f5f66f3
    );
    assert_eq!(
        u32::from_le_bytes(bridge.bytes()[0x160..0x164].try_into().unwrap()),
        120000
    );
    assert_eq!(bridge.bytes()[0x5d], 0);
    assert_eq!(bridge.bytes()[0x4f], 0);
    assert_eq!(
        u32::from_le_bytes(bridge.bytes()[0x138..0x13c].try_into().unwrap()),
        7
    );
    assert!(world.inspect_bridge(actor).is_some());
    let mut empty = bridge_world(8);
    let mut null = Heap {
        null: true,
        ..Heap::default()
    };
    assert_eq!(empty.create_actor(20, &mut null).unwrap(), None);
    assert_eq!(empty.actor_count, 9);
}
#[test]
fn bridge_load_data_requires_configured_table() {
    let mut world = bridge_world(8);
    let mut heap = Heap {
        identity: 0x81000000,
        ..Heap::default()
    };
    let actor = actor(&mut world, &mut heap);
    assert_eq!(
        world.load_bridge_data(actor),
        Err(ActorWorldError::BridgeTableUnavailable)
    );
    world.configure_bridge_table(Some(vec![0; 4]));
    assert_eq!(
        world.load_bridge_data(actor),
        Err(ActorWorldError::BridgeTableTruncated)
    );
    world.configure_bridge_table(Some(vec![0; 680]));
    assert_eq!(world.load_bridge_data(actor), Ok(0));
    assert_eq!(world.phase(actor), Ok(ActorPhase::Ready));
    let i = world.index(actor).unwrap();
    world.actors[i].bridge = None;
    assert_eq!(
        world.load_bridge_data(actor),
        Err(ActorWorldError::NotBridge)
    );
}
#[test]
fn bridge_linked_init_records_handle_flag_and_sectors() {
    let mut world = bridge_world(8);
    let mut heap = Heap {
        identity: 0x81000000,
        ..Heap::default()
    };
    let actor = actor(&mut world, &mut heap);
    assert!(!world.init_bridge_linked(actor, None, false).unwrap());
    let sibling = FrameReferenceId::from_existing(0x10203040);
    assert!(world
        .init_bridge_linked(actor, Some(sibling), true)
        .unwrap());
    let bridge = world.bridge(actor).unwrap();
    assert_eq!(bridge.frame_handle(), 0x10203040);
    assert_eq!(bridge.model_l_flag(), 0);
    assert_eq!(world.bridge_sectors(), &BridgeSectors::default());
    assert!(world
        .init_bridge_linked(actor, Some(sibling), false)
        .unwrap());
    let bridge = world.bridge(actor).unwrap();
    assert_eq!(bridge.model_l_flag(), 1);
    assert_eq!(world.bridge_sectors().rows, [[0xffff; 9]; 2]);
    assert_eq!(world.bridge_sectors().cleared, [0; 8]);
    let i = world.index(actor).unwrap();
    world.actors[i].bridge = None;
    assert_eq!(
        world.init_bridge_linked(actor, Some(sibling), true),
        Err(ActorWorldError::NotBridge)
    );
}
#[test]
fn bridge_release_decrements_and_deletes_at_zero() {
    let mut world = bridge_world(8);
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
            .release_bridge(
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
            .release_bridge(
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
