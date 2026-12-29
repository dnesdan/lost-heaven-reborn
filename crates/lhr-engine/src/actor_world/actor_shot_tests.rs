use super::*;
use crate::actor_frames::ModelActorFrames;
use crate::actor_shot::ActorShotSeed;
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
fn shot_world(capacity: usize) -> ActorWorld {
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
    fn allocate_actor_shot(
        &mut self,
        bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, ActorShotSeed)>, String> {
        assert_eq!(bytes, 0x8c);
        if self.null {
            return Ok(None);
        }
        self.identity += 1;
        Ok(Some((
            self.identity,
            seed(),
            ActorShotSeed {
                bytes_00_8b: [0xa5; 0x8c],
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
    world.create_actor(33, heap).unwrap().unwrap()
}
#[test]
fn shot_factory_constructs_kind_marker_without_derived_writes() {
    let mut world = shot_world(8);
    let mut heap = Heap {
        identity: 0x81000000,
        ..Heap::default()
    };
    let actor = actor(&mut world, &mut heap);
    assert_eq!(world.state(actor).unwrap().word_10, 33);
    assert_eq!(world.state(actor).unwrap().vtable, ActorVtable::ActorShot);
    assert_eq!(world.actor_shot(actor).unwrap().bytes(), &[0xa5; 0x8c]);
    assert!(world.inspect_actor_shot(actor).is_some());
    let mut empty = shot_world(8);
    let mut null = Heap {
        null: true,
        ..Heap::default()
    };
    assert_eq!(empty.create_actor(33, &mut null).unwrap(), None);
    assert_eq!(empty.actor_count, 9);
}
#[test]
fn shot_load_data_consumes_zero_and_reports_success() {
    let mut world = shot_world(8);
    let mut heap = Heap {
        identity: 0x81000000,
        ..Heap::default()
    };
    let actor = actor(&mut world, &mut heap);
    assert_eq!(world.load_actor_shot_data(actor), Ok(0));
    assert_eq!(world.phase(actor), Ok(ActorPhase::Ready));
    let i = world.index(actor).unwrap();
    world.actors[i].actor_shot = None;
    assert_eq!(
        world.load_actor_shot_data(actor),
        Err(ActorWorldError::NotActorShot)
    );
}
#[test]
fn shot_release_decrements_and_deletes_at_zero() {
    let mut world = shot_world(8);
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
            .release_actor_shot(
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
            .release_actor_shot(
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
