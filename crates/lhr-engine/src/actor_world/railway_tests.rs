use super::*;
use crate::actor_frames::ModelActorFrames;
use crate::frame_lookup::ModelFrameLookup;
use crate::model_loading::{tests::frame, MaterializedModel, ModelArena};
use std::{collections::BTreeSet, sync::Arc};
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
fn world(capacity: usize) -> ActorWorld {
    let b = SourceBacking {
        storage: (capacity != 0).then_some(ActorStorageId(1)),
        capacity,
    };
    ActorWorld::new(9, 100, b, b, b).unwrap()
}
#[derive(Default)]
struct Heap {
    identity: u32,
    fail_registration: bool,
    fail_free: Option<usize>,
    frees: Vec<RailwayVectorSlot>,
    live: BTreeSet<u32>,
    actor_freed: bool,
    saw_raw_tail: bool,
}
impl ActorAllocationBackend for Heap {
    fn allocate_actor(&mut self, _: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
        Err("base allocation outside fixture".into())
    }
    fn allocate_railway(
        &mut self,
        bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, RailwaySeed)>, String> {
        assert_eq!(bytes, 0x370);
        Ok(Some((
            self.identity,
            seed(),
            RailwaySeed {
                bytes_70_36f: [0xa5; 0x300],
            },
        )))
    }
}
impl ActorCollectionBackend for Heap {
    fn allocate_collection(
        &mut self,
        world: &ActorWorld,
        _: ActorSource,
        _: u32,
    ) -> Result<ActorStorageId, String> {
        let actor = world.actors.last().unwrap().lifetime.reference();
        self.saw_raw_tail = world.inspect_railway(actor).unwrap().bytes() == &[0xa5; 0x300];
        if self.fail_registration {
            Err("injected registration failure".into())
        } else {
            Ok(ActorStorageId(2))
        }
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
    fn free_actor(&mut self, world: &ActorWorld, identity: u32) -> Result<(), String> {
        assert_eq!(identity, self.identity);
        assert_eq!(world.actor_count, 9);
        self.actor_freed = true;
        Ok(())
    }
    fn free_railway_allocation(
        &mut self,
        world: &ActorWorld,
        actor: ActorReferenceId,
        slot: RailwayVectorSlot,
        allocation: Option<RailwayAllocation>,
    ) -> Result<(), String> {
        assert_eq!(world.state(actor).unwrap().vtable, ActorVtable::Railway);
        assert_eq!(world.railway(actor).unwrap().word(0x15c), 0);
        assert_eq!(world.actor_count, 10);
        self.frees.push(slot);
        if self.fail_free == Some(self.frees.len()) {
            return Err("injected backing free failure".into());
        }
        if let Some(allocation) = allocation {
            assert!(self.live.remove(&allocation.0));
        }
        Ok(())
    }
}
fn actor(world: &mut ActorWorld, heap: &mut Heap) -> ActorReferenceId {
    world.create_actor(8, heap).unwrap().unwrap()
}
#[test]
fn constructor_retains_seed_and_actual_address_high_byte() {
    for identity in [0x6d002000, 0x7d002000] {
        let mut world = world(8);
        let mut heap = Heap {
            identity,
            ..Heap::default()
        };
        let actor = actor(&mut world, &mut heap);
        assert_eq!(world.state(actor).unwrap().word_10, 8);
        assert_eq!(world.state(actor).unwrap().word_14, 1);
        assert_eq!(world.state(actor).unwrap().vtable, ActorVtable::Railway);
        assert_eq!(world.actor_count, 10);
        assert_eq!(world.railway_global_byte(), Some(0));
        let railway = world.railway(actor).unwrap();
        for slot in [
            RailwayVectorSlot::At7c,
            RailwayVectorSlot::AtA8,
            RailwayVectorSlot::AtEc,
            RailwayVectorSlot::At100,
            RailwayVectorSlot::At250,
            RailwayVectorSlot::At260,
            RailwayVectorSlot::At278,
        ] {
            assert_eq!(railway.vector(slot).control, (identity >> 24) as u8);
            assert_eq!(railway.vector(slot).begin, None);
        }
        assert_eq!(&railway.bytes()[0..12], &[0xa5; 12]);
        assert_eq!(railway.word(0x2f4), 18);
        assert_eq!(railway.word(0x340), 0);
        assert_eq!(railway.word(0x1bc), 0x461c4000);
        assert_eq!(
            world.state_mut(actor),
            Err(ActorWorldError::UnsupportedVtable)
        );
    }
}
#[test]
fn failed_base_registration_retains_unconstructed_tail() {
    let mut world = world(0);
    let mut heap = Heap {
        identity: 0x6d002000,
        fail_registration: true,
        ..Heap::default()
    };
    let error = world.create_actor(8, &mut heap).unwrap_err();
    let actor = error.actor.unwrap();
    assert!(heap.saw_raw_tail);
    assert_eq!(world.inspect(actor).unwrap().0, ActorPhase::Constructing);
    assert_eq!(
        world.inspect_railway(actor).unwrap().bytes(),
        &[0xa5; 0x300]
    );
    assert_eq!(world.railway_global_byte(), None);
    assert_eq!(world.inspect(actor).unwrap().1.vtable, ActorVtable::Base);
}
#[test]
fn init_admits_real_model_and_rejects_dummy_without_base_attachment() {
    let mut world = world(8);
    let mut heap = Heap {
        identity: 0x6d002000,
        ..Heap::default()
    };
    let actor = actor(&mut world, &mut heap);
    let mut model = MaterializedModel::from_parsed(Arc::new(lhr_assets::Model {
        materials: vec![],
        frames: vec![frame(1, None, [0.; 3])],
    }))
    .unwrap();
    let dummy = ModelFrameLookup::borrow(model.arena(), true)
        .reference(model.source_frame_keys()[0])
        .unwrap();
    assert!(!world
        .init(
            actor,
            Some(dummy),
            &mut ModelActorFrames::borrow(model.arena_mut(), true)
        )
        .unwrap());
    assert_eq!(world.state(actor).unwrap().frame, None);
    assert_eq!(world.attachment_counter, 100);
    assert!(!world
        .init(
            actor,
            None,
            &mut ModelActorFrames::borrow(model.arena_mut(), true)
        )
        .unwrap());
    let root = ModelFrameLookup::borrow(model.arena(), true)
        .reference(model.root())
        .unwrap();
    assert!(world
        .init(
            actor,
            Some(root),
            &mut ModelActorFrames::borrow(model.arena_mut(), true)
        )
        .unwrap());
    assert_eq!(world.state(actor).unwrap().frame, Some(root));
    assert_eq!(world.attachment_counter, 101);
}
#[test]
fn load_data_preserves_native_bits_and_guard_skipped_fields() {
    let mut world = world(8);
    let mut heap = Heap {
        identity: 0x6d002000,
        ..Heap::default()
    };
    let actor = actor(&mut world, &mut heap);
    let mut bytes = vec![255];
    for word in [
        0u32, 0x7fc12345, 0xff800000, 0x80000000, 0x3f800000, 0x461c4000,
    ] {
        bytes.extend(word.to_le_bytes());
    }
    assert_eq!(world.load_railway_data(actor, &bytes[..4]).unwrap(), 1);
    assert_eq!(world.railway(actor).unwrap().word(0x1a8), 1);
    assert_eq!(world.load_railway_data(actor, &bytes).unwrap(), 25);
    assert_eq!(world.railway(actor).unwrap().word(0x1b0), 0x7fc12345);
    assert_eq!(world.railway(actor).unwrap().word(0x1ac), 0xff800000);
    assert_eq!(world.railway(actor).unwrap().word(0x1b4), 0x80000000);
    assert_eq!(world.load_railway_data(actor, &[]).unwrap(), 0);
    assert_eq!(world.railway(actor).unwrap().word(0x1bc), 0x461c4000);
}
#[test]
fn deleting_flags_last_reference_and_real_model_stop_null_guard() {
    for flags in [0, 1, 2, 3] {
        let mut world = world(8);
        let mut heap = Heap {
            identity: 0x6d002000,
            ..Heap::default()
        };
        let actor = actor(&mut world, &mut heap);
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        let frame = ModelFrameLookup::borrow(&arena, true)
            .reference(model.root())
            .unwrap();
        world
            .init(
                actor,
                Some(frame),
                &mut ModelActorFrames::borrow(&mut arena, true),
            )
            .unwrap();
        world
            .delete_railway(
                actor,
                flags,
                &mut ModelActorFrames::borrow(&mut arena, true),
                &mut heap,
            )
            .unwrap();
        assert_eq!(heap.actor_freed, flags & 1 != 0);
        assert_eq!(world.inspect(actor).unwrap().0, ActorPhase::Dead);
        assert_eq!(
            heap.frees,
            [
                RailwayVectorSlot::At278,
                RailwayVectorSlot::At260,
                RailwayVectorSlot::At250,
                RailwayVectorSlot::At100,
                RailwayVectorSlot::AtEc,
                RailwayVectorSlot::AtA8,
                RailwayVectorSlot::At7c
            ]
        );
        assert_eq!(world.actor_count, 9);
        assert_eq!(world.inspect(actor).unwrap().1.vtable, ActorVtable::Base);
    }
}
#[test]
fn release_uses_wrapping_sixteen_bit_count_and_only_destroys_last_reference() {
    for initial in [0u16, 2] {
        let mut world = world(8);
        let mut heap = Heap {
            identity: 0x6d002000,
            ..Heap::default()
        };
        let actor = actor(&mut world, &mut heap);
        let i = world.index(actor).unwrap();
        world.actors[i].state.references = initial;
        let mut arena = ModelArena::default();
        assert_eq!(
            world
                .release_railway(
                    actor,
                    &mut ModelActorFrames::borrow(&mut arena, true),
                    &mut heap
                )
                .unwrap(),
            initial.wrapping_sub(1)
        );
        assert!(heap.frees.is_empty());
        assert!(!heap.actor_freed);
        assert_eq!(world.actor_count, 10);
        if initial == 2 {
            assert_eq!(
                world
                    .release_railway(
                        actor,
                        &mut ModelActorFrames::borrow(&mut arena, true),
                        &mut heap
                    )
                    .unwrap(),
                0
            );
            assert_eq!(heap.frees.len(), 7);
            assert!(heap.actor_freed);
            assert_eq!(world.inspect(actor).unwrap().0, ActorPhase::Dead);
        }
    }
}
#[test]
fn interrupted_nonempty_backing_free_retains_failed_owner_and_blocks_retry() {
    let mut world = world(8);
    let mut heap = Heap {
        identity: 0x6d002000,
        fail_free: Some(2),
        ..Heap::default()
    };
    let actor = actor(&mut world, &mut heap);
    let i = world.index(actor).unwrap();
    for (slot, allocation) in [
        (RailwayVectorSlot::At278, 11),
        (RailwayVectorSlot::At260, 12),
    ] {
        world.actors[i]
            .railway
            .as_mut()
            .unwrap()
            .put_word(slot.control_offset() + 4, allocation);
        heap.live.insert(allocation);
    }
    let mut arena = ModelArena::default();
    assert!(world
        .release_railway(
            actor,
            &mut ModelActorFrames::borrow(&mut arena, true),
            &mut heap
        )
        .is_err());
    assert_eq!(world.phase(actor), Ok(ActorPhase::DestructionInterrupted));
    assert_eq!(world.state(actor).unwrap().references, 0);
    assert_eq!(world.actor_count, 10);
    assert_eq!(
        world
            .railway(actor)
            .unwrap()
            .vector(RailwayVectorSlot::At278)
            .begin,
        None
    );
    assert_eq!(
        world
            .railway(actor)
            .unwrap()
            .vector(RailwayVectorSlot::At260)
            .begin,
        Some(RailwayAllocation(12))
    );
    assert!(heap.live.contains(&12));
    assert!(!heap.actor_freed);
    assert!(world
        .release_railway(
            actor,
            &mut ModelActorFrames::borrow(&mut arena, true),
            &mut heap
        )
        .is_err());
    assert_eq!(heap.frees.len(), 2);
}
