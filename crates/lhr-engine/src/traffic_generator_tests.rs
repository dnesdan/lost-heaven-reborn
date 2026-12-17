//! Authored synthetic streams compared to the private eight-case original x86
//! probe. No instruction bytes, original input or decompiler output is included.
use super::*;
use crate::traffic_generator::{TrafficChunkReader, TrafficHeap};
use std::panic::{catch_unwind, AssertUnwindSafe};

fn seed() -> TrafficGeneratorSeed {
    TrafficGeneratorSeed {
        bytes_71_73: [0xa5; 3],
        word_78: 0xa5a5a5a5,
        words_80_84: [0xa5a5a5a5; 2],
        word_a4: 0xa5a5a5a5,
        words_ac_b4: [0xa5a5a5a5; 3],
    }
}
fn base() -> BaseActorSeed {
    BaseActorSeed {
        word_0e: 0xa5a5,
        actor_id: 0xa5a5a5a5,
        state_1c: 0xa5a5a5a5,
        bytes_21_5f: [0xa5; 63],
        bytes_64_65: [0xa5; 2],
        byte_67: 0xa5,
        release_frame: 0,
        bytes_6d_6f: [0xa5; 3],
    }
}
#[derive(Debug, PartialEq, Eq)]
enum Event {
    Allocate(TrafficBackingKind, u32),
    Free(TrafficBackingKind, Option<TrafficAllocationId>),
    FreeActor,
}
#[derive(Default)]
struct Heap {
    resources: TrafficHeap,
    events: Vec<Event>,
    fail_at: Option<usize>,
    panic: bool,
    null_kind: Option<TrafficBackingKind>,
    null_actor: bool,
    frame_data: Option<FrameActorData>,
    fail_find: bool,
    fail_release_frame: bool,
}
impl Heap {
    fn after_effect(&self) -> Result<(), String> {
        if self.fail_at == Some(self.events.len()) {
            assert!(!self.panic, "post-effect interruption");
            return Err("post-effect interruption".into());
        }
        Ok(())
    }
}
impl ActorCollectionBackend for Heap {
    fn allocate_collection(
        &mut self,
        _: &ActorWorld,
        _: ActorSource,
        _: u32,
    ) -> Result<ActorStorageId, String> {
        Ok(ActorStorageId(99))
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
impl ActorAllocationBackend for Heap {
    fn allocate_actor(&mut self, _: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
        unreachable!()
    }
    fn allocate_traffic_generator(
        &mut self,
        bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, TrafficGeneratorSeed)>, String> {
        assert_eq!(bytes, 0xb8);
        if self.null_actor {
            return Ok(None);
        }
        Ok(Some((0x10000, base(), seed())))
    }
    fn allocate_traffic_backing(
        &mut self,
        _: &ActorWorld,
        actor: ActorReferenceId,
        kind: TrafficBackingKind,
        bytes: u32,
    ) -> Result<Option<TrafficAllocationId>, String> {
        self.events.push(Event::Allocate(kind, bytes));
        let allocation = if self.null_kind == Some(kind) {
            None
        } else {
            Some(self.resources.allocate(actor, kind, bytes)?)
        };
        self.after_effect()?;
        Ok(allocation)
    }
}
impl ActorDeallocationBackend for Heap {
    fn free_actor(&mut self, _: &ActorWorld, _: u32) -> Result<(), String> {
        self.events.push(Event::FreeActor);
        self.after_effect()
    }
    fn free_traffic_backing(
        &mut self,
        _: &ActorWorld,
        actor: ActorReferenceId,
        kind: TrafficBackingKind,
        allocation: Option<TrafficAllocationId>,
    ) -> Result<(), String> {
        self.events.push(Event::Free(kind, allocation));
        self.resources.free(actor, kind, allocation)?;
        self.after_effect()
    }
    fn discard_traffic_backings_host(
        &mut self,
        _: &ActorWorld,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        self.resources.discard_actor_host(actor);
        Ok(())
    }
}
impl ActorFrameBackend for Heap {
    fn actor_data(
        &mut self,
        _: &mut ActorWorld,
        _: FrameReferenceId,
    ) -> Result<FrameActorData, String> {
        Ok(self.frame_data.unwrap_or(FrameActorData::Null))
    }
    fn clear_actor_data(&mut self, _: &mut ActorWorld, _: FrameReferenceId) -> Result<(), String> {
        self.frame_data = Some(FrameActorData::Null);
        Ok(())
    }
    fn find_child(
        &mut self,
        _: &mut ActorWorld,
        _: FrameReferenceId,
        _: &[u8],
        _: u32,
    ) -> Result<Option<FrameReferenceId>, String> {
        assert!(!self.fail_find, "find unwind");
        Ok(None)
    }
    fn set_child_enabled(
        &mut self,
        _: &mut ActorWorld,
        _: FrameReferenceId,
        _: u32,
    ) -> Result<(), String> {
        unreachable!()
    }
    fn release_frame(&mut self, _: &mut ActorWorld, _: FrameReferenceId) -> Result<(), String> {
        assert!(!self.fail_release_frame, "release frame unwind");
        Ok(())
    }
}
fn fixture() -> (ActorWorld, ActorReferenceId, Heap) {
    let backing = SourceBacking {
        storage: Some(ActorStorageId(1)),
        capacity: 8,
    };
    let mut world = ActorWorld::new(0, 0, backing, backing, backing).unwrap();
    let mut heap = Heap::default();
    let actor = world.create_actor(18, &mut heap).unwrap().unwrap();
    (world, actor, heap)
}
fn payload(version: u32, count: u32) -> Vec<u8> {
    let mut bytes = version.to_le_bytes().to_vec();
    bytes.push(0x7e);
    for word in [
        0x3f800000u32,
        0x40000000,
        0x40400000,
        0x40800000,
        0x40a00000,
    ] {
        bytes.extend(word.to_le_bytes());
    }
    if version == 1 {
        bytes.extend(0x87654321u32.to_le_bytes());
    }
    bytes.extend(count.to_le_bytes());
    for i in 0..count {
        for j in 0..17 {
            bytes.push((i * 17 + j) as u8);
        }
    }
    for i in 0..count {
        bytes.extend(if i == 0 { 0xfffffff0u32 } else { 0x30 }.to_le_bytes());
    }
    bytes
}
fn finish(world: &mut ActorWorld, actor: ActorReferenceId, heap: &mut Heap) {
    world
        .delete_traffic_generator(actor, 1, &mut Heap::default(), heap)
        .unwrap();
    assert_eq!(world.inspect(actor).unwrap().0, ActorPhase::Dead);
    assert_eq!(world.actor_count, 0);
    assert!(world.source(ActorSource::Static).is_empty());
    assert_eq!(heap.resources.live_allocations(), 0);
}
#[test]
fn native_constructor_and_unknown_version_retain_exact_scalar_and_owner_state() {
    let (mut world, actor, mut heap) = fixture();
    let traffic = world.traffic_generator(actor).unwrap();
    assert_eq!(traffic.untouched_seed(), &seed());
    assert_eq!(traffic.enabled_byte(), Some(1));
    assert_eq!(
        traffic.scalar_bits().each_ref().map(TrafficWord::bits),
        [
            Some(0x42c80000),
            Some(0x42c80000),
            Some(0x42480000),
            Some(0x42b40000),
            Some(0x42480000)
        ]
    );
    assert_eq!(traffic.constructor_zero(), 0);
    assert_eq!(traffic.count_bits(), Some(0));
    assert_eq!(traffic.total_bits(), Some(10));
    assert_eq!(
        world.state(actor).unwrap().vtable,
        ActorVtable::TrafficGenerator
    );
    assert_eq!(world.state(actor).unwrap().word_10, 18);
    let unknown = 9u32.to_le_bytes();
    let mut reader = TrafficChunkReader::new(&unknown);
    assert!(world
        .load_traffic_generator_data(actor, &mut reader, &mut heap)
        .unwrap());
    assert_eq!(reader.position(), 4);
    assert!(heap.events.is_empty());
    assert_eq!(
        world.traffic_generator(actor).unwrap().total_bits(),
        Some(10)
    );
    finish(&mut world, actor, &mut heap);
}
#[test]
fn native_version_zero_and_one_replace_reverse_free_and_destruct_without_resetting_count() {
    for version in [0, 1] {
        let (mut world, actor, mut heap) = fixture();
        let old = payload(1, 2);
        world
            .load_traffic_generator_data(actor, &mut TrafficChunkReader::new(&old), &mut heap)
            .unwrap();
        let pointers = world.traffic_generator(actor).unwrap().records().unwrap();
        let pointer_id = pointers.allocation;
        let records: Vec<_> = pointers
            .records()
            .iter()
            .map(|r| match r {
                TrafficRecordSlot::Owned(r) => r.allocation,
                _ => unreachable!(),
            })
            .collect();
        let weight_id = world
            .traffic_generator(actor)
            .unwrap()
            .weights()
            .unwrap()
            .allocation;
        heap.events.clear();
        let bytes = payload(version, 2);
        let mut reader = TrafficChunkReader::new(&bytes);
        assert!(world
            .load_traffic_generator_data(actor, &mut reader, &mut heap)
            .unwrap());
        assert_eq!(reader.position(), if version == 0 { 71 } else { 75 });
        assert_eq!(
            &heap.events[..3],
            &[
                Event::Free(TrafficBackingKind::Record, Some(records[1])),
                Event::Free(TrafficBackingKind::Record, Some(records[0])),
                Event::Free(TrafficBackingKind::RecordPointers, Some(pointer_id))
            ]
        );
        assert_eq!(
            heap.events[6],
            Event::Free(TrafficBackingKind::Weights, Some(weight_id))
        );
        let traffic = world.traffic_generator(actor).unwrap();
        assert_eq!(
            traffic.total_bits(),
            Some(if version == 0 { 0x20 } else { 0x87654321 })
        );
        assert_eq!(traffic.count_bits(), Some(2));
        assert_eq!(traffic.enabled_byte(), Some(0x7e));
        assert_eq!(traffic.untouched_seed().word_78, 0xa5a5a5a5);
        for (i, slot) in traffic.records().unwrap().records().iter().enumerate() {
            let TrafficRecordSlot::Owned(record) = slot else {
                panic!()
            };
            assert_eq!(
                *record.bytes(),
                std::array::from_fn(|j| Some((i * 17 + j) as u8))
            );
        }
        assert_eq!(traffic.weights().unwrap().word(0), Some(0xfffffff0));
        assert_eq!(traffic.weights().unwrap().word(1), Some(0x30));
        let unknown = 5u32.to_le_bytes();
        let count = heap.events.len();
        world
            .load_traffic_generator_data(actor, &mut TrafficChunkReader::new(&unknown), &mut heap)
            .unwrap();
        assert_eq!(heap.events.len(), count);
        heap.events.clear();
        finish(&mut world, actor, &mut heap);
        assert!(matches!(
            heap.events.as_slice(),
            [
                Event::Free(TrafficBackingKind::Record, Some(_)),
                Event::Free(TrafficBackingKind::Record, Some(_)),
                Event::Free(TrafficBackingKind::RecordPointers, Some(_)),
                Event::Free(TrafficBackingKind::Weights, Some(_)),
                Event::FreeActor
            ]
        ));
        assert_eq!(
            world.inspect_traffic_generator(actor).unwrap().count_bits(),
            Some(2)
        );
    }
}
#[test]
fn native_bounded_records_skip_then_weights_read_at_same_cursor() {
    let (mut world, actor, mut heap) = fixture();
    let full = payload(0, 2);
    let mut bytes = full[..29].to_vec();
    bytes.extend(0xfffffff0u32.to_le_bytes());
    bytes.extend(0x30u32.to_le_bytes());
    let mut reader = TrafficChunkReader::new(&bytes);
    world
        .load_traffic_generator_data(actor, &mut reader, &mut heap)
        .unwrap();
    assert_eq!(reader.position(), 37);
    let traffic = world.traffic_generator(actor).unwrap();
    assert_eq!(traffic.total_bits(), Some(0x20));
    for slot in traffic.records().unwrap().records() {
        let TrafficRecordSlot::Owned(record) = slot else {
            panic!()
        };
        assert_eq!(record.bytes(), &[None; 17]);
    }
    finish(&mut world, actor, &mut heap);
}
#[test]
fn native_physical_short_record_retains_unknown_suffix_and_version_one_total() {
    let (mut world, actor, mut heap) = fixture();
    let full = payload(1, 1);
    let mut reader = TrafficChunkReader::with_declared_end(&full[..41], 128);
    world
        .load_traffic_generator_data(actor, &mut reader, &mut heap)
        .unwrap();
    assert_eq!(reader.position(), 41);
    let traffic = world.traffic_generator(actor).unwrap();
    let TrafficRecordSlot::Owned(record) = &traffic.records().unwrap().records()[0] else {
        panic!()
    };
    assert_eq!(&record.bytes()[..8], &(0..8).map(Some).collect::<Vec<_>>());
    assert_eq!(&record.bytes()[8..], &[None; 9]);
    assert_eq!(traffic.weights().unwrap().bytes(), &[None; 4]);
    assert_eq!(traffic.total_bits(), Some(0x87654321));
    finish(&mut world, actor, &mut heap);
}
#[test]
fn unknown_reached_version_or_weight_stops_after_its_actual_prefix() {
    for bytes in [vec![0, 0], payload(0, 1)[..37].to_vec()] {
        let (mut world, actor, mut heap) = fixture();
        let mut reader = TrafficChunkReader::with_declared_end(&bytes, 128);
        assert!(world
            .load_traffic_generator_data(actor, &mut reader, &mut heap)
            .is_err());
        assert_eq!(world.phase(actor), Ok(ActorPhase::LoadingInterrupted));
        let reached = heap.events.len();
        assert!(world
            .load_traffic_generator_data(actor, &mut reader, &mut heap)
            .is_err());
        assert_eq!(heap.events.len(), reached);
        world
            .discard_traffic_generator_host(actor, &mut Heap::default(), &mut heap)
            .unwrap();
        assert_eq!(heap.resources.live_allocations(), 0);
        assert_eq!(world.actor_count, 0);
    }
}
#[test]
fn each_post_effect_heap_error_and_unwind_latches_without_replay_and_host_discards_actual_leases() {
    // The replacement has eight real allocator/free effects; post-effect
    // failures include old frees and allocations not yet returned/published.
    for panic in [false, true] {
        for fail_at in 1..=8 {
            let (mut world, actor, mut heap) = fixture();
            let bytes = payload(1, 2);
            world
                .load_traffic_generator_data(actor, &mut TrafficChunkReader::new(&bytes), &mut heap)
                .unwrap();
            heap.events.clear();
            heap.fail_at = Some(fail_at);
            heap.panic = panic;
            let result = catch_unwind(AssertUnwindSafe(|| {
                world.load_traffic_generator_data(
                    actor,
                    &mut TrafficChunkReader::new(&bytes),
                    &mut heap,
                )
            }));
            if panic {
                assert!(result.is_err());
            } else {
                assert!(result.unwrap().is_err());
            }
            assert_eq!(world.phase(actor), Ok(ActorPhase::LoadingInterrupted));
            let reached = heap.events.len();
            assert!(world
                .load_traffic_generator_data(actor, &mut TrafficChunkReader::new(&bytes), &mut heap)
                .is_err());
            assert_eq!(heap.events.len(), reached);
            heap.fail_at = None;
            world
                .discard_traffic_generator_host(actor, &mut Heap::default(), &mut heap)
                .unwrap();
            assert_eq!(heap.resources.live_allocations(), 0);
            assert_eq!(world.actor_count, 0);
        }
    }
}
#[test]
fn each_derived_destructor_free_error_and_unwind_prevents_replay() {
    for panic in [false, true] {
        for fail_at in 1..=4 {
            let (mut world, actor, mut heap) = fixture();
            let bytes = payload(1, 2);
            world
                .load_traffic_generator_data(actor, &mut TrafficChunkReader::new(&bytes), &mut heap)
                .unwrap();
            heap.events.clear();
            heap.fail_at = Some(fail_at);
            heap.panic = panic;
            let result = catch_unwind(AssertUnwindSafe(|| {
                world.destroy_traffic_generator(actor, &mut Heap::default(), &mut heap)
            }));
            if panic {
                assert!(result.is_err());
            } else {
                assert!(result.unwrap().is_err());
            }
            assert_eq!(world.phase(actor), Ok(ActorPhase::DestructionInterrupted));
            let reached = heap.events.len();
            assert!(world
                .destroy_traffic_generator(actor, &mut Heap::default(), &mut heap)
                .is_err());
            assert_eq!(heap.events.len(), reached);
            heap.fail_at = None;
            world
                .discard_traffic_generator_host(actor, &mut Heap::default(), &mut heap)
                .unwrap();
            assert_eq!(heap.resources.live_allocations(), 0);
            assert_eq!(world.actor_count, 0);
        }
    }
}
#[test]
fn traffic_init_is_actual_base_and_caught_unwind_keeps_attachment_prefix() {
    use crate::frame_lookup::FrameLifetime;
    let frame = FrameLifetime::for_existing(77);
    let (mut world, actor, mut heap) = fixture();
    assert_eq!(world.init(actor, None, &mut heap), Ok(false));
    heap.fail_find = true;
    assert!(catch_unwind(AssertUnwindSafe(|| world.init(
        actor,
        Some(frame.reference()),
        &mut heap
    )))
    .is_err());
    assert_eq!(
        world.phase(actor),
        Ok(ActorPhase::InitializationInterrupted)
    );
    assert_eq!(world.state(actor).unwrap().frame, Some(frame.reference()));
    assert_eq!(world.attachment_counter, 1);
    assert!(world
        .init(actor, Some(frame.reference()), &mut heap)
        .is_err());
    heap.fail_find = false;
    world
        .discard_traffic_generator_host(actor, &mut Heap::default(), &mut heap)
        .unwrap();
    assert_eq!(world.actor_count, 0);
}

#[test]
fn reader_post_write_error_and_unwind_retain_live_scalar_record_and_weight_bytes() {
    struct Reader<'a> {
        inner: TrafficChunkReader<'a>,
        calls: usize,
        stop: usize,
        panic: bool,
    }
    impl TrafficDataReader for Reader<'_> {
        fn read_bounded(&mut self, destination: &mut [Option<u8>]) -> Result<bool, String> {
            self.calls += 1;
            let result = self.inner.read_bounded(destination)?;
            if self.calls == self.stop {
                destination[0] = Some(0x99);
                assert!(!self.panic, "read post-write unwind");
                return Err("read post-write error".into());
            }
            Ok(result)
        }
    }
    for panic in [false, true] {
        for stop in [3, 10, 11] {
            let (mut world, actor, mut heap) = fixture();
            let bytes = payload(1, 1);
            let mut reader = Reader {
                inner: TrafficChunkReader::new(&bytes),
                calls: 0,
                stop,
                panic,
            };
            let result = catch_unwind(AssertUnwindSafe(|| {
                world.load_traffic_generator_data(actor, &mut reader, &mut heap)
            }));
            if panic {
                assert!(result.is_err());
            } else {
                assert!(result.unwrap().is_err());
            }
            assert_eq!(world.phase(actor), Ok(ActorPhase::LoadingInterrupted));
            let traffic = world.traffic_generator(actor).unwrap();
            match stop {
                3 => assert_eq!(traffic.scalar_bits()[0].bits(), Some(0x3f800099)),
                10 => {
                    let TrafficRecordSlot::Owned(record) = &traffic.records().unwrap().records()[0]
                    else {
                        panic!()
                    };
                    assert_eq!(record.bytes()[0], Some(0x99));
                }
                11 => assert_eq!(traffic.weights().unwrap().word(0), Some(0xffffff99)),
                _ => unreachable!(),
            }
            world
                .discard_traffic_generator_host(actor, &mut Heap::default(), &mut heap)
                .unwrap();
            assert_eq!(heap.resources.live_allocations(), 0);
            assert_eq!(world.actor_count, 0);
        }
    }
}
#[test]
fn null_allocations_preserve_reached_publication_and_null_read_bound_skips() {
    for kind in [
        TrafficBackingKind::RecordPointers,
        TrafficBackingKind::Record,
        TrafficBackingKind::Weights,
    ] {
        let (mut world, actor, mut heap) = fixture();
        heap.null_kind = Some(kind);
        let bytes = payload(1, 1);
        assert!(world
            .load_traffic_generator_data(actor, &mut TrafficChunkReader::new(&bytes), &mut heap)
            .is_err());
        let traffic = world.traffic_generator(actor).unwrap();
        match kind {
            TrafficBackingKind::RecordPointers => {
                assert!(traffic.records().is_none());
                assert!(traffic.pending_record.is_some());
            }
            TrafficBackingKind::Record => assert!(matches!(
                traffic.records().unwrap().records()[0],
                TrafficRecordSlot::Null
            )),
            TrafficBackingKind::Weights => assert!(traffic.weights().is_none()),
        }
        world
            .discard_traffic_generator_host(actor, &mut Heap::default(), &mut heap)
            .unwrap();
        assert_eq!(heap.resources.live_allocations(), 0);
    }
    let (mut world, actor, mut heap) = fixture();
    heap.null_kind = Some(TrafficBackingKind::Record);
    let full = payload(0, 1);
    let mut bytes = full[..29].to_vec();
    bytes.extend(3u32.to_le_bytes());
    let mut reader = TrafficChunkReader::new(&bytes);
    // The null record is never dereferenced: its 17-byte bound check fails.
    assert!(world
        .load_traffic_generator_data(actor, &mut reader, &mut heap)
        .unwrap());
    assert_eq!(reader.position(), 33);
    assert_eq!(
        world.traffic_generator(actor).unwrap().total_bits(),
        Some(3)
    );
    finish(&mut world, actor, &mut heap);
}
#[test]
fn count_bounds_and_count_backing_mismatch_stop_only_at_reached_allocation_or_slot() {
    for count in [u32::MAX, 0x40000000] {
        let (mut world, actor, mut heap) = fixture();
        let mut bytes = payload(1, 0);
        bytes[29..33].copy_from_slice(&count.to_le_bytes());
        assert!(world
            .load_traffic_generator_data(actor, &mut TrafficChunkReader::new(&bytes), &mut heap)
            .is_err());
        assert_eq!(
            heap.events.last(),
            Some(&Event::Allocate(
                TrafficBackingKind::RecordPointers,
                count.wrapping_mul(4)
            ))
        );
        assert_eq!(
            world.traffic_generator(actor).unwrap().count_bits(),
            Some(count)
        );
        assert!(world.traffic_generator(actor).unwrap().records().is_some());
        world
            .discard_traffic_generator_host(actor, &mut Heap::default(), &mut heap)
            .unwrap();
        assert_eq!(heap.resources.live_allocations(), 0);
    }
    let (mut world, actor, mut heap) = fixture();
    let bytes = payload(1, 1);
    world
        .load_traffic_generator_data(actor, &mut TrafficChunkReader::new(&bytes), &mut heap)
        .unwrap();
    world.traffic_mut(actor).unwrap().count = TrafficWord::known(2);
    heap.events.clear();
    let bytes = payload(0, 0);
    assert!(world
        .load_traffic_generator_data(actor, &mut TrafficChunkReader::new(&bytes), &mut heap)
        .is_err());
    assert!(heap.events.is_empty()); // reverse first slot is already outside backing
    assert_eq!(
        world.traffic_generator(actor).unwrap().total_bits(),
        Some(0)
    );
    assert_eq!(
        world.traffic_generator(actor).unwrap().scalar_bits()[0].bits(),
        Some(0x3f800000)
    );
    world
        .discard_traffic_generator_host(actor, &mut Heap::default(), &mut heap)
        .unwrap();
    assert_eq!(heap.resources.live_allocations(), 0);
}
#[test]
fn actual_heap_rejects_foreign_kind_owner_domain_and_stale_generation() {
    let (mut world, actor, mut heap) = fixture();
    let other_lifetime = crate::script_lookup::ActorLifetime::for_existing(actor.identity());
    let other = other_lifetime.reference();
    let id = heap
        .resources
        .allocate(actor, TrafficBackingKind::Record, 17)
        .unwrap();
    assert!(TrafficHeap::default()
        .free(actor, TrafficBackingKind::Record, Some(id))
        .is_err());
    assert!(heap
        .resources
        .free(other, TrafficBackingKind::Record, Some(id))
        .is_err());
    assert!(heap
        .resources
        .free(actor, TrafficBackingKind::Weights, Some(id))
        .is_err());
    assert_eq!(heap.resources.live_allocations(), 1);
    heap.resources
        .free(actor, TrafficBackingKind::Record, Some(id))
        .unwrap();
    assert!(heap
        .resources
        .free(actor, TrafficBackingKind::Record, Some(id))
        .is_err());
    finish(&mut world, actor, &mut heap);
    assert!(world
        .load_traffic_generator_data(
            actor,
            &mut TrafficChunkReader::new(&9u32.to_le_bytes()),
            &mut heap
        )
        .is_err());
}
#[test]
fn inherited_destructor_unwind_retains_count_and_static_prefix_without_derived_free_replay() {
    let (mut world, actor, mut heap) = fixture();
    let bytes = payload(1, 1);
    world
        .load_traffic_generator_data(actor, &mut TrafficChunkReader::new(&bytes), &mut heap)
        .unwrap();
    let frame = crate::frame_lookup::FrameLifetime::for_existing(88);
    world.state_mut_inner(actor).unwrap().frame = Some(frame.reference());
    world.state_mut_inner(actor).unwrap().release_frame = 1;
    let mut frames = Heap {
        fail_release_frame: true,
        ..Heap::default()
    };
    assert!(
        catch_unwind(AssertUnwindSafe(|| world.destroy_traffic_generator(
            actor,
            &mut frames,
            &mut heap
        )))
        .is_err()
    );
    assert_eq!(world.phase(actor), Ok(ActorPhase::DestructionInterrupted));
    assert_eq!(world.actor_count, 0);
    assert_eq!(world.source(ActorSource::Static), &[Some(actor)]);
    assert_eq!(heap.resources.live_allocations(), 0);
    let reached = heap.events.len();
    assert!(world
        .destroy_traffic_generator(actor, &mut Heap::default(), &mut heap)
        .is_err());
    assert!(world
        .discard_traffic_generator_host(actor, &mut Heap::default(), &mut heap)
        .is_err());
    assert_eq!(heap.events.len(), reached);
    assert_eq!(
        world.inspect_traffic_generator(actor).unwrap().count_bits(),
        Some(1)
    );
}

#[test]
fn false_base_init_and_null_derived_factory_do_not_publish_a_successful_actor() {
    let (mut world, actor, mut heap) = fixture();
    let other_lifetime = crate::script_lookup::ActorLifetime::for_existing(123);
    heap.frame_data = Some(FrameActorData::Present(Some(other_lifetime.reference())));
    let frame = crate::frame_lookup::FrameLifetime::for_existing(99);
    assert_eq!(
        world.init(actor, Some(frame.reference()), &mut heap),
        Ok(false)
    );
    assert_eq!(world.phase(actor), Ok(ActorPhase::Ready));
    assert_eq!(world.state(actor).unwrap().frame, None);
    assert_eq!(world.attachment_counter, 0);
    assert_eq!(
        world.release_traffic_generator(actor, &mut Heap::default(), &mut heap),
        Ok(0)
    );
    assert_eq!(world.actor_count, 0);
    assert!(world.source(ActorSource::Static).is_empty());
    heap.null_actor = true;
    assert_eq!(world.create_actor(18, &mut heap), Ok(None));
    assert_eq!(world.actor_count, 0);
    assert_eq!(heap.resources.live_allocations(), 0);
}

#[test]
fn chunk_remaining_length_uses_pc32_wrapped_subtraction_and_signed_guard() {
    let bytes = 1u32.to_le_bytes();
    for end in [0x80000000usize, 0xffffffff] {
        let mut reader = TrafficChunkReader::with_declared_end(&bytes, end);
        let mut destination = [None; 4];
        assert_eq!(reader.read_bounded(&mut destination), Ok(false));
        assert_eq!(reader.read_null_bounded(4), Ok(false));
        assert_eq!(reader.position(), 0);
        assert_eq!(destination, [None; 4]);
    }
    let mut reader = TrafficChunkReader::with_declared_end(&bytes, 0x7fffffff);
    let mut destination = [None; 4];
    assert_eq!(reader.read_bounded(&mut destination), Ok(true));
    assert_eq!(destination, bytes.map(Some));
    assert_eq!(reader.position(), 4);
    // High-bit EBX is a signed negative native request; this safe adapter does
    // not reinterpret it as a normal unsigned bound skip or huge host slice.
    assert!(reader.read_null_bounded(0x80000000).is_err());
    assert_eq!(reader.position(), 4);
    reader.set_readable(false);
    assert_eq!(reader.read_null_bounded(0x80000000), Ok(false));
    // Same 32-bit arithmetic when both absolute file positions have a high bit.
    // Public readers start at0; this explicit binary-boundary fixture supplies
    // a later Tell without allocating a multi-gigabyte physical input.
    let mut reader = TrafficChunkReader::with_declared_end(&[], 0x80000020);
    reader.set_position_for_test(0x80000010);
    assert_eq!(reader.read_bounded(&mut [None; 17]), Ok(false));
    assert!(reader.read_null_bounded(4).is_err());
}

#[test]
fn traffic_generator_rva_4e870_player_promluvil_reverse_lookup_and_miss() {
    use crate::traffic_generator::{
        player_promluvil_na_teho_chuja, TrafficPedestrian, TrafficTalkBackend,
    };

    #[derive(Default)]
    struct TalkRecorder(Vec<usize>);
    impl TrafficTalkBackend for TalkRecorder {
        fn player_na_mne_mluvi(&mut self, element_index: usize) {
            self.0.push(element_index);
        }
    }

    let mut rec = TalkRecorder::default();
    assert_eq!(player_promluvil_na_teho_chuja(55, &[], &mut rec), None);
    assert!(rec.0.is_empty());

    let peds = [
        TrafficPedestrian {
            frame: Some(100),
            active: true,
            ..TrafficPedestrian::default()
        },
        TrafficPedestrian {
            frame: Some(200),
            active: false,
            dead: true,
            ..TrafficPedestrian::default()
        },
        TrafficPedestrian {
            frame: Some(100),
            active: true,
            ..TrafficPedestrian::default()
        },
    ];
    // Reverse scan matches the last element owning frame 100.
    assert_eq!(
        player_promluvil_na_teho_chuja(100, &peds, &mut rec),
        Some(2)
    );
    // Inactive/dead pedestrian still matches by frame (GetElemFromFrame only checks frame).
    assert_eq!(
        player_promluvil_na_teho_chuja(200, &peds, &mut rec),
        Some(1)
    );
    // Unknown frame does not invoke backend.
    assert_eq!(player_promluvil_na_teho_chuja(999, &peds, &mut rec), None);
    assert_eq!(rec.0, vec![2, 1]);
}

#[test]
fn traffic_generator_rva_4e890_player_ho_ma_vytaseneho_filters_and_radius_boundary() {
    use crate::traffic_generator::{
        player_ho_ma_vytaseneho, TrafficPedestrian, TrafficPlayerWeaponView,
    };

    let mut peds = [
        TrafficPedestrian {
            active: true,
            frame: Some(1),
            pos: [15.0, 0.0, 19.0], // 225 + 361 = 586 < 625
            ..TrafficPedestrian::default()
        },
        TrafficPedestrian {
            active: true,
            frame: Some(2),
            pos: [25.0, 0.0, 0.0], // exact 625.0 excluded
            ..TrafficPedestrian::default()
        },
        TrafficPedestrian {
            active: false,
            frame: Some(3),
            pos: [1.0, 0.0, 0.0],
            ..TrafficPedestrian::default()
        },
        TrafficPedestrian {
            active: true,
            frame: None,
            pos: [1.0, 0.0, 0.0],
            ..TrafficPedestrian::default()
        },
        TrafficPedestrian {
            active: true,
            frame: Some(5),
            look_at: Some(777), // already looking at another neck: preserved
            pos: [1.0, 0.0, 0.0],
            ..TrafficPedestrian::default()
        },
        TrafficPedestrian {
            active: true,
            frame: Some(6),
            pos: [0.0, 24.0, 0.0], // 576 < 625
            ..TrafficPedestrian::default()
        },
    ];

    // No player => immediate no-op.
    assert!(player_ho_ma_vytaseneho(None, &mut peds).is_empty());
    assert_eq!(peds[0].look_at, None);

    let player = TrafficPlayerWeaponView {
        world_pos: [0.0, 0.0, 0.0],
        neck_frame: Some(888),
    };
    let matched = player_ho_ma_vytaseneho(Some(player), &mut peds);
    assert_eq!(matched, vec![5, 0]);
    assert_eq!(peds[5].look_at, Some(888));
    assert_eq!(peds[0].look_at, Some(888));
    assert_eq!(peds[1].look_at, None);
    assert_eq!(peds[2].look_at, None);
    assert_eq!(peds[3].look_at, None);
    assert_eq!(peds[4].look_at, Some(777));
}

#[test]
fn traffic_generator_rva_4f0e0_try_go_to_ass_hole_filters_nav_sides_and_ground_snap() {
    use crate::native_transform::SMatrix;
    use crate::traffic_generator::{
        try_go_to_ass_hole, TrafficAssHoleAssignment, TrafficCarId, TrafficCarNavPoints,
        TrafficCarPlacement, TrafficParkedCarView, TrafficParkingBackend, TrafficPedestrian,
    };

    struct ParkingFixture {
        reject_placement_for: Option<TrafficCarId>,
        miss_ground_for_y: Option<f32>,
        seen_ped_basenames: Vec<String>,
        set_nodes: Vec<usize>,
        nav_points: TrafficCarNavPoints,
    }

    impl TrafficParkingBackend for ParkingFixture {
        fn civil_mask_by_model(&mut self, car_model: &str) -> u32 {
            match car_model {
                "forbidden" => 0x0,
                _ => 0x2,
            }
        }
        fn player_civil_mask_by_model(&mut self, ped_model_basename: &str) -> u32 {
            self.seen_ped_basenames.push(ped_model_basename.to_owned());
            0x2
        }
        fn get_placement_from_tck1(
            &mut self,
            car: TrafficCarId,
            seat: i32,
            flag: bool,
        ) -> Option<TrafficCarPlacement> {
            assert_eq!(seat, 0);
            assert!(flag);
            if self.reject_placement_for == Some(car) {
                return None;
            }
            Some(TrafficCarPlacement {
                position: [10.0, 2.0, 0.0],
                direction: [0.0, 0.0, -1.0],
            })
        }
        fn get_navigation_points(&mut self, _: TrafficCarId, margin: f32) -> TrafficCarNavPoints {
            assert_eq!(margin, 0.5);
            self.nav_points
        }
        fn test_line_v(&mut self, start: [f32; 3], delta: [f32; 3]) -> Option<[f32; 3]> {
            assert_eq!(delta, [0.0, -3.0, 0.0]);
            if self.miss_ground_for_y == Some(start[1]) {
                return None;
            }
            Some([start[0], 1.25, start[2]])
        }
        fn set_new_node(&mut self, element_index: usize) {
            self.set_nodes.push(element_index);
        }
    }

    let mut translated_matrix = SMatrix::identity();
    translated_matrix.elements[12] = 10.0; // tx = +10
    translated_matrix.elements[13] = 2.0; // ty = +2

    let nav = TrafficCarNavPoints {
        p1: [5.0, 0.0, 0.0],  // world (15, 2, 0) - farther from origin
        p2: [6.0, 0.0, 0.0],  // world (16, 2, 0)
        p3: [-2.0, 0.0, 0.0], // world (8, 2, 0) - nearer to origin
        p4: [-3.0, 0.0, 0.0], // world (7, 2, 0)
    };

    let cars = [
        TrafficParkedCarView {
            car: 1,
            model_name: "forbidden".into(),
            frame_world_pos: [3.0, 0.0, 0.0],
            frame_matrix: SMatrix::identity(),
            time_parking_ms: 20_000,
            is_being_stolen: false,
        },
        TrafficParkedCarView {
            car: 2,
            model_name: "too_fresh".into(),
            frame_world_pos: [4.0, 0.0, 0.0],
            frame_matrix: SMatrix::identity(),
            time_parking_ms: 15_000, // exact 15000 excluded (> 15000)
            is_being_stolen: false,
        },
        TrafficParkedCarView {
            car: 3,
            model_name: "stolen".into(),
            frame_world_pos: [4.5, 0.0, 0.0],
            frame_matrix: SMatrix::identity(),
            time_parking_ms: 30_000,
            is_being_stolen: true,
        },
        TrafficParkedCarView {
            car: 4,
            model_name: "already_claimed".into(),
            frame_world_pos: [5.0, 0.0, 0.0],
            frame_matrix: SMatrix::identity(),
            time_parking_ms: 30_000,
            is_being_stolen: false,
        },
        TrafficParkedCarView {
            car: 5,
            model_name: "behind".into(),
            frame_world_pos: [-5.0, 0.0, 0.0],
            frame_matrix: SMatrix::identity(),
            time_parking_ms: 30_000,
            is_being_stolen: false,
        },
        TrafficParkedCarView {
            car: 6,
            model_name: "too_far".into(),
            frame_world_pos: [20.0, 0.0, 0.0], // dist^2 = 400.0 excluded (< 400.0)
            frame_matrix: SMatrix::identity(),
            time_parking_ms: 30_000,
            is_being_stolen: false,
        },
        TrafficParkedCarView {
            car: 7,
            model_name: "winner_near".into(),
            frame_world_pos: [10.0, 0.0, 2.0],
            frame_matrix: translated_matrix,
            time_parking_ms: 25_000,
            is_being_stolen: false,
        },
        TrafficParkedCarView {
            car: 8,
            model_name: "farther_valid".into(),
            frame_world_pos: [15.0, 0.0, 1.0],
            frame_matrix: SMatrix::identity(),
            time_parking_ms: 25_000,
            is_being_stolen: false,
        },
    ];

    let mut peds = [
        // Index 0: eligible pedestrian that should receive car 7.
        TrafficPedestrian {
            active: true,
            frame: Some(10),
            frame_file_name: "plain_ped.i3d".into(),
            pos: [0.0, 0.0, 0.0],
            frame_world_pos: [0.0, 0.0, 0.0],
            dir: [1.0, 0.0, 0.0],
            target: [20.0, 0.0, 0.0],
            detour: true,
            ..TrafficPedestrian::default()
        },
        // Index 1: active pedestrian already claiming car 4 (blocks car 4 via IsCarHasOcas).
        TrafficPedestrian {
            active: true,
            car: Some(4),
            ..TrafficPedestrian::default()
        },
        // Index 2: off-line pedestrian (DistToLine >= 5.0 -> skipped, outer loop continues!).
        TrafficPedestrian {
            active: true,
            frame: Some(12),
            frame_file_name: r"dir\sub\off_line.i3d".into(),
            pos: [0.0, 0.0, 0.0],
            frame_world_pos: [0.0, 0.0, 0.0],
            dir: [1.0, 0.0, 0.0],
            target: [10.0, 0.0, 10.0], // line at 45 deg: dist to (10,0,2) is 5.656 >= 5.0
            ..TrafficPedestrian::default()
        },
        // Index 3: free pedestrian (has_generator = false -> skipped).
        TrafficPedestrian {
            active: true,
            has_generator: false,
            ..TrafficPedestrian::default()
        },
    ];

    let mut backend = ParkingFixture {
        reject_placement_for: None,
        miss_ground_for_y: None,
        seen_ped_basenames: Vec::new(),
        set_nodes: Vec::new(),
        nav_points: nav,
    };

    // Hidden state returns None immediately without calling backend.
    assert_eq!(
        try_go_to_ass_hole(false, &mut peds, &cars, &mut backend),
        None
    );
    assert!(backend.seen_ped_basenames.is_empty());

    // When placement fails for car 7, no assignment occurs.
    backend.reject_placement_for = Some(7);
    assert_eq!(
        try_go_to_ass_hole(true, &mut peds, &cars, &mut backend),
        None
    );
    assert!(backend
        .seen_ped_basenames
        .iter()
        .any(|n| n == "off_line.i3d"));
    assert!(backend
        .seen_ped_basenames
        .iter()
        .any(|n| n == "plain_ped.i3d"));

    // Allow placement; miss ground on y == 3.0? No, let all 3 points snap to 1.26.
    backend.reject_placement_for = None;
    let assigned = try_go_to_ass_hole(true, &mut peds, &cars, &mut backend);
    assert_eq!(
        assigned,
        Some(TrafficAssHoleAssignment {
            element_index: 0,
            car: 7
        })
    );
    assert_eq!(peds[0].car, Some(7));
    assert_eq!(peds[0].num_way, 3);
    assert!(!peds[0].detour);
    assert_eq!(peds[0].way_dir, [0.0, 0.0, -1.0]);
    // p3=(8,2,0) is nearer than p1=(15,2,0), so way[1]=p3, way[2]=p4=(7,2,0), snapped to y=1.26.
    assert_eq!(peds[0].way[0], [10.0, 1.26, 0.0]);
    assert_eq!(peds[0].way[1], [8.0, 1.26, 0.0]);
    assert_eq!(peds[0].way[2], [7.0, 1.26, 0.0]);
    assert_eq!(backend.set_nodes, vec![0]);
}

#[test]
fn traffic_generator_rva_4f7d0_generate_passenger_for_taxi_all_guards_and_anims() {
    use crate::traffic_generator::{
        generate_passenger_for_taxi, TrafficPedestrian, TrafficTaxiBackend, TrafficTaxiContext,
        TrafficTaxiPassengerSpawn, TRAFFIC_ACTOR_CAR, TRAFFIC_ANIM_WALK1, TRAFFIC_KIND_MAFIOSO,
        TRAFFIC_KIND_POLICE_B, TRAFFIC_KIND_POLICE_D, TRAFFIC_WAVE_ANIM_ID,
    };
    use std::collections::VecDeque;

    struct TaxiRecorder {
        rolls: VecDeque<u32>,
        apply_result: bool,
        applied: Vec<(usize, &'static str, f32, f32, bool, u32)>,
    }
    impl TrafficTaxiBackend for TaxiRecorder {
        fn rnd(&mut self, _limit: u32) -> u32 {
            self.rolls.pop_front().unwrap_or(0)
        }
        fn apply_wave_animation(
            &mut self,
            element_index: usize,
            anim_name: &'static str,
            blend: f32,
            start_time: f32,
            looped: bool,
            ext_id: u32,
        ) -> bool {
            self.applied
                .push((element_index, anim_name, blend, start_time, looped, ext_id));
            self.apply_result
        }
    }

    let base_ctx = TrafficTaxiContext {
        has_player: true,
        player_car_type: Some(TRAFFIC_ACTOR_CAR),
        timer_indicator_shown: false,
        player_seat: 0,
        car_speed: 20.0, // exact 20.0 allowed (> 20.0 rejected)
        taxi_point_count: 1,
        police_active: false,
        police_angry_at_player: 3, // ignored while police inactive
        car_seat_occupied: vec![true, false, false],
        car_world_pos: [0.0, 0.0, 0.0],
        car_world_dir: [0.0, 0.0, 1.0],
    };

    let valid_ped = TrafficPedestrian {
        active: true,
        on_sidewalk: true,
        anim: TRAFFIC_ANIM_WALK1,
        alpha: 1.0,
        frame_world_pos: [0.0, 0.0, 50.0], // dist^2 = 2500 in (400, 8100), angle = 0 < PI/5
        ..TrafficPedestrian::default()
    };

    // Every early-return precondition still resets taxi_timer = rnd(4) * 524 + 500.
    let failing_contexts = [
        TrafficTaxiContext {
            has_player: false,
            ..base_ctx.clone()
        },
        TrafficTaxiContext {
            player_car_type: Some(99),
            ..base_ctx.clone()
        },
        TrafficTaxiContext {
            timer_indicator_shown: true,
            ..base_ctx.clone()
        },
        TrafficTaxiContext {
            player_seat: 1,
            ..base_ctx.clone()
        },
        TrafficTaxiContext {
            car_speed: 20.1,
            ..base_ctx.clone()
        },
        TrafficTaxiContext {
            taxi_point_count: 0,
            ..base_ctx.clone()
        },
        TrafficTaxiContext {
            police_active: true,
            police_angry_at_player: 1,
            ..base_ctx.clone()
        },
        TrafficTaxiContext {
            car_seat_occupied: vec![true, false, true],
            ..base_ctx.clone()
        },
    ];
    for ctx in failing_contexts {
        let mut timer = -5;
        let mut peds = [valid_ped.clone()];
        let mut rec = TaxiRecorder {
            rolls: [3].into_iter().collect(),
            apply_result: true,
            applied: Vec::new(),
        };
        assert_eq!(
            generate_passenger_for_taxi(&mut timer, &ctx, &mut peds, &mut rec),
            None
        );
        assert_eq!(timer, 3 * 524 + 500);
        assert!(!peds[0].waving);
    }

    // Two existing wavers add +4000 to taxi_timer and return None.
    {
        let mut timer = 0;
        let mut peds = [
            TrafficPedestrian {
                waving: true,
                ..valid_ped.clone()
            },
            TrafficPedestrian {
                waving: true,
                ..valid_ped.clone()
            },
            valid_ped.clone(),
        ];
        let mut rec = TaxiRecorder {
            rolls: [1].into_iter().collect(),
            apply_result: true,
            applied: Vec::new(),
        };
        assert_eq!(
            generate_passenger_for_taxi(&mut timer, &base_ctx, &mut peds, &mut rec),
            None
        );
        assert_eq!(timer, 524 + 500 + 4000);
        assert!(!peds[2].waving);
    }

    // Candidate filters reject police, mafioso, too close, too far, off-angle, low alpha, off-sidewalk.
    let mut mixed = [
        valid_ped.clone(), // index 0: eligible
        TrafficPedestrian {
            model_type: [0, 0, TRAFFIC_KIND_POLICE_B],
            ..valid_ped.clone()
        },
        TrafficPedestrian {
            model_type: [0, 0, TRAFFIC_KIND_POLICE_D],
            ..valid_ped.clone()
        },
        TrafficPedestrian {
            model_type: [0, 0, TRAFFIC_KIND_MAFIOSO],
            ..valid_ped.clone()
        },
        TrafficPedestrian {
            frame_world_pos: [0.0, 0.0, 20.0], // dist^2 = 400 excluded
            ..valid_ped.clone()
        },
        TrafficPedestrian {
            frame_world_pos: [0.0, 0.0, 90.0], // dist^2 = 8100 excluded
            ..valid_ped.clone()
        },
        TrafficPedestrian {
            frame_world_pos: [40.0, 0.0, 30.0], // angle > PI/5 excluded
            ..valid_ped.clone()
        },
        TrafficPedestrian {
            alpha: 0.99,
            ..valid_ped.clone()
        },
        TrafficPedestrian {
            on_sidewalk: false,
            ..valid_ped.clone()
        },
        TrafficPedestrian {
            anim: 5,
            ..valid_ped.clone()
        },
    ];
    for (roll, expected_name, apply_ok) in [
        (0, "Mavani01 HPT.i3d", true),
        (1, "Mavani02 HPT.i3d", false),
        (2, "Mavani03 HPT.i3d", true),
    ] {
        mixed[0].waving = false;
        let mut timer = 0;
        let mut rec = TaxiRecorder {
            rolls: [0, roll].into_iter().collect(),
            apply_result: apply_ok,
            applied: Vec::new(),
        };
        let spawned = generate_passenger_for_taxi(&mut timer, &base_ctx, &mut mixed, &mut rec);
        assert_eq!(
            spawned,
            Some(TrafficTaxiPassengerSpawn {
                element_index: 0,
                anim_name: expected_name,
                anim_applied: apply_ok,
            })
        );
        assert!(mixed[0].waving);
        assert_eq!(timer, 4500);
        assert_eq!(
            rec.applied,
            vec![(0, expected_name, 0.9, 0.0, false, TRAFFIC_WAVE_ANIM_ID)]
        );
    }
}

#[test]
fn traffic_generator_rva_50450_explosion_los_children_falloff_and_zero_dir() {
    use crate::traffic_generator::{
        traffic_explosion, TrafficActorId, TrafficExplosionBackend, TrafficPedestrian,
        TRAFFIC_HIT_EXPLOSION, TRAFFIC_HIT_PART_BODY,
    };

    type RecordedHit = (usize, i32, [f32; 3], u32, Option<TrafficActorId>, f32);

    struct ExplosionRecorder {
        blocked_deltas: Vec<[f32; 3]>,
        rays_tested: Vec<[f32; 3]>,
        hits: Vec<RecordedHit>,
    }
    impl TrafficExplosionBackend for ExplosionRecorder {
        fn test_line_h_static(&mut self, _origin: [f32; 3], delta: [f32; 3]) -> bool {
            self.rays_tested.push(delta);
            self.blocked_deltas.contains(&delta)
        }
        fn hit_element(
            &mut self,
            element_index: usize,
            hit_type: i32,
            hit_dir: [f32; 3],
            part: u32,
            attacker: Option<TrafficActorId>,
            damage: f32,
        ) {
            self.hits
                .push((element_index, hit_type, hit_dir, part, attacker, damage));
        }
    }

    let peds = [
        // Index 0: at exact explosion origin -> Normalize([0,0,0]) == [0,1,0], k = 1.0.
        TrafficPedestrian {
            active: true,
            pos: [0.0, 0.0, 0.0],
            ..TrafficPedestrian::default()
        },
        // Index 1: root blocked, child 0 blocked, child 1 clear -> visible hit!
        TrafficPedestrian {
            active: true,
            pos: [6.0, 0.0, 0.0],
            child_world_positions: vec![[6.0, 1.0, 0.0], [6.0, 2.0, 0.0], [6.0, 3.0, 0.0]],
            ..TrafficPedestrian::default()
        },
        // Index 2: root and all children blocked -> skipped.
        TrafficPedestrian {
            active: true,
            pos: [4.0, 0.0, 0.0],
            child_world_positions: vec![[4.0, 1.0, 0.0]],
            ..TrafficPedestrian::default()
        },
        // Index 3: inactive -> skipped.
        TrafficPedestrian {
            active: false,
            pos: [1.0, 0.0, 0.0],
            ..TrafficPedestrian::default()
        },
        // Index 4: out of range (11 > 10) -> skipped.
        TrafficPedestrian {
            active: true,
            pos: [11.0, 0.0, 0.0],
            ..TrafficPedestrian::default()
        },
        // Index 5: exact range edge (10 == 10) -> k = 0.0 hit.
        TrafficPedestrian {
            active: true,
            pos: [0.0, 0.0, 10.0],
            ..TrafficPedestrian::default()
        },
    ];

    let mut rec = ExplosionRecorder {
        blocked_deltas: vec![
            [6.0, 0.0, 0.0],
            [6.0, 1.0, 0.0],
            [4.0, 0.0, 0.0],
            [4.0, 1.0, 0.0],
        ],
        rays_tested: Vec::new(),
        hits: Vec::new(),
    };

    // Hidden => no rays and no hits.
    assert!(traffic_explosion(false, [0.0; 3], 10.0, 80.0, &peds, &mut rec).is_empty());
    assert!(rec.rays_tested.is_empty());

    let hits = traffic_explosion(true, [0.0; 3], 10.0, 80.0, &peds, &mut rec);
    // Reverse order: 5, 1, 0.
    assert_eq!(
        hits.iter().map(|h| h.element_index).collect::<Vec<_>>(),
        vec![5, 1, 0]
    );
    assert_eq!(hits[0].direction, [0.0, 0.0, 1.0]);
    assert_eq!(hits[0].damage, 0.0);
    assert_eq!(hits[1].direction, [1.0, 0.0, 0.0]);
    assert!((hits[1].damage - 32.0).abs() < 1e-4);
    assert_eq!(hits[2].direction, [0.0, 1.0, 0.0]);
    assert!((hits[2].damage - 80.0).abs() < 1e-4);
    // Child 2 ([6, 3, 0]) must not be tested once child 1 ([6, 2, 0]) cleared LOS.
    assert!(!rec.rays_tested.contains(&[6.0, 3.0, 0.0]));
    assert!(rec.hits.iter().all(|h| {
        h.1 == TRAFFIC_HIT_EXPLOSION && h.3 == TRAFFIC_HIT_PART_BODY && h.4.is_none()
    }));
}

#[test]
fn traffic_generator_rva_509d0_new_panic_reverse_order_and_unconditional_waver_clear() {
    use crate::traffic_generator::{traffic_new_panic, TrafficPanicBackend, TrafficPedestrian};

    #[derive(Default)]
    struct PanicLog {
        events: Vec<(&'static str, usize)>,
    }
    impl TrafficPanicBackend for PanicLog {
        fn end_mavani_na_taxi(&mut self, element_index: usize) {
            self.events.push(("end_waving", element_index));
        }
        fn set_panic(&mut self, element_index: usize) {
            self.events.push(("set_panic", element_index));
        }
    }

    let mut last_panic = [0.0; 3];
    let mut peds = [
        TrafficPedestrian {
            active: true,
            dead: false,
            waving: true,
            ..TrafficPedestrian::default()
        },
        TrafficPedestrian {
            active: false,
            dead: false,
            waving: true,
            ..TrafficPedestrian::default()
        },
        TrafficPedestrian {
            active: true,
            dead: true,
            waving: true,
            ..TrafficPedestrian::default()
        },
        TrafficPedestrian {
            active: true,
            dead: false,
            waving: false,
            ..TrafficPedestrian::default()
        },
    ];
    let mut log = PanicLog::default();
    let out = traffic_new_panic(&mut last_panic, [12.5, 1.0, -3.5], &mut peds, &mut log);
    assert_eq!(last_panic, [12.5, 1.0, -3.5]);
    assert_eq!(out.last_panic, [12.5, 1.0, -3.5]);
    assert_eq!(out.ended_waving_count, 4);
    assert_eq!(out.panicked_indices, vec![3, 0]);
    assert!(peds.iter().all(|p| !p.waving));
    assert_eq!(
        log.events,
        vec![
            ("end_waving", 3),
            ("set_panic", 3),
            ("end_waving", 2),
            ("end_waving", 1),
            ("end_waving", 0),
            ("set_panic", 0),
        ]
    );
}

#[test]
fn traffic_generator_rva_50f00_add_free_person_model_bind_and_activate_branches() {
    use crate::traffic_generator::{
        add_free_person, TrafficFreePersonBackend, TrafficFreePersonOutcome, TrafficModelId,
    };

    #[derive(Default)]
    struct PoolStub {
        next: usize,
        bind_ok: bool,
        activate_ok: bool,
        log: Vec<String>,
    }
    impl TrafficFreePersonBackend for PoolStub {
        fn allocate_element(&mut self) -> usize {
            let id = self.next;
            self.next += 1;
            self.log.push(format!("alloc:{id}"));
            id
        }
        fn set_model(&mut self, element: usize, model: TrafficModelId) -> bool {
            self.log.push(format!("set_model:{element}:{model}"));
            self.bind_ok
        }
        fn activate_free(&mut self, element: usize, both_nets: bool, look_ahead: bool) -> bool {
            self.log
                .push(format!("activate:{element}:{both_nets}:{look_ahead}"));
            self.activate_ok
        }
    }

    // SetModel succeeds, ActivateFree succeeds with look_ahead = false.
    let mut pool = PoolStub {
        bind_ok: true,
        activate_ok: true,
        ..Default::default()
    };
    assert_eq!(
        add_free_person(44, None, false, &mut pool),
        TrafficFreePersonOutcome {
            element: 0,
            model_bound: true,
            activated: true,
        }
    );
    assert_eq!(
        pool.log,
        vec!["alloc:0", "set_model:0:44", "activate:0:true:false"]
    );

    // SetModel fails => ActivateFree must NOT be called.
    pool.log.clear();
    pool.bind_ok = false;
    assert_eq!(
        add_free_person(55, Some(99), true, &mut pool),
        TrafficFreePersonOutcome {
            element: 1,
            model_bound: false,
            activated: false,
        }
    );
    assert_eq!(pool.log, vec!["alloc:1", "set_model:1:55"]);

    // SetModel succeeds, ActivateFree returns false with look_ahead = true.
    pool.log.clear();
    pool.bind_ok = true;
    pool.activate_ok = false;
    assert_eq!(
        add_free_person(66, Some(10), true, &mut pool),
        TrafficFreePersonOutcome {
            element: 2,
            model_bound: true,
            activated: false,
        }
    );
    assert_eq!(
        pool.log,
        vec!["alloc:2", "set_model:2:66", "activate:2:true:true"]
    );
}

#[test]
fn traffic_generator_rva_512a0_vyfun_od_te_masiny_all_way_cases_and_filters() {
    use crate::traffic_generator::{
        vyfun_od_te_masiny, TrafficCarDismissBackend, TrafficPedestrian,
    };

    #[derive(Default)]
    struct DismissLog(Vec<usize>);
    impl TrafficCarDismissBackend for DismissLog {
        fn set_new_node(&mut self, element_index: usize) {
            self.0.push(element_index);
        }
    }

    let mut peds = [
        // case 0: way[0] = way[2], num_way = 2
        TrafficPedestrian {
            active: true,
            car: Some(7),
            num_way: 0,
            way: [[1.0, 0.0, 0.0], [2.0, 0.0, 0.0], [9.0, 8.0, 7.0]],
            ..TrafficPedestrian::default()
        },
        // case 1: way[0] = way[2], num_way = 1
        TrafficPedestrian {
            active: true,
            car: Some(7),
            num_way: 1,
            way: [[1.0, 0.0, 0.0], [2.0, 0.0, 0.0], [6.0, 5.0, 4.0]],
            ..TrafficPedestrian::default()
        },
        // default (3): way[0] untouched, num_way = 0
        TrafficPedestrian {
            active: true,
            car: Some(7),
            num_way: 3,
            way: [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0], [7.0, 8.0, 9.0]],
            ..TrafficPedestrian::default()
        },
        // dead: skipped
        TrafficPedestrian {
            active: true,
            dead: true,
            car: Some(7),
            num_way: 0,
            ..TrafficPedestrian::default()
        },
        // inactive: skipped
        TrafficPedestrian {
            active: false,
            car: Some(7),
            num_way: 0,
            ..TrafficPedestrian::default()
        },
        // different car: skipped
        TrafficPedestrian {
            active: true,
            car: Some(8),
            num_way: 0,
            ..TrafficPedestrian::default()
        },
    ];

    let mut log = DismissLog::default();
    // None car => immediate no-op.
    assert!(vyfun_od_te_masiny(None, &mut peds, &mut log).is_empty());
    assert!(log.0.is_empty());

    let dismissed = vyfun_od_te_masiny(Some(7), &mut peds, &mut log);
    assert_eq!(dismissed, vec![2, 1, 0]);
    assert_eq!(log.0, vec![2, 1, 0]);
    assert_eq!(peds[0].way[0], [9.0, 8.0, 7.0]);
    assert_eq!(peds[0].num_way, 2);
    assert_eq!(peds[0].car, None);
    assert_eq!(peds[1].way[0], [6.0, 5.0, 4.0]);
    assert_eq!(peds[1].num_way, 1);
    assert_eq!(peds[1].car, None);
    assert_eq!(peds[2].way[0], [1.0, 2.0, 3.0]);
    assert_eq!(peds[2].num_way, 0);
    assert_eq!(peds[2].car, None);
    assert_eq!(peds[3].car, Some(7));
    assert_eq!(peds[4].car, Some(7));
    assert_eq!(peds[5].car, Some(8));
}

#[test]
fn traffic_generator_rva_4ccf0_don_ocas_hit_stealth_backstab_particles_police_and_shot() {
    use crate::traffic_generator::{
        don_ocas_hit, DonOcasAttackerView, DonOcasHitBackend, DonOcasHitParams, TrafficActorId,
        TrafficFrameId, TrafficPedestrian, TRAFFIC_ACTOR_ENTITY, TRAFFIC_ACTOR_PLAYER,
        TRAFFIC_GAMEITEM_BASEBALL_BAT, TRAFFIC_GAMEITEM_KNIFE, TRAFFIC_HIT_PART_BODY,
        TRAFFIC_HIT_STROKE, TRAFFIC_KIND_POLICE_D, TRAFFIC_OPTION_MEDIUM,
        TRAFFIC_SHOTPARTICLE_BODY,
    };

    type LoggedHit = (usize, i32, [f32; 3], u32, Option<TrafficActorId>, f32);

    #[derive(Default)]
    struct HitLog {
        skeleton_part: u32,
        ended_waving: Vec<usize>,
        hits: Vec<LoggedHit>,
        particles: Vec<(u32, [f32; 3], [f32; 3], u32)>,
        police_reports: Vec<Option<TrafficActorId>>,
        skeleton_calls: Vec<(TrafficFrameId, [f32; 3], [f32; 3], f32)>,
    }
    impl DonOcasHitBackend for HitLog {
        fn end_mavani_na_taxi(&mut self, element_index: usize) {
            self.ended_waving.push(element_index);
        }
        fn hit_element(
            &mut self,
            element_index: usize,
            hit_type: i32,
            hit_dir: [f32; 3],
            part: u32,
            attacker: Option<TrafficActorId>,
            damage: f32,
        ) {
            self.hits
                .push((element_index, hit_type, hit_dir, part, attacker, damage));
        }
        fn create_particle(
            &mut self,
            particle_id: u32,
            pos: [f32; 3],
            normal: [f32; 3],
            flags: u32,
        ) {
            self.particles.push((particle_id, pos, normal, flags));
        }
        fn police_assault_reported(&mut self, attacker: Option<TrafficActorId>) {
            self.police_reports.push(attacker);
        }
        fn test_shot_skeleton(
            &mut self,
            frame: TrafficFrameId,
            origin: [f32; 3],
            dir: [f32; 3],
            max_dist: f32,
        ) -> u32 {
            self.skeleton_calls.push((frame, origin, dir, max_dist));
            self.skeleton_part
        }
    }

    let mut peds = [TrafficPedestrian {
        frame: Some(50),
        waving: true,
        energy: 72.0,
        frame_world_pos: [0.0, 0.0, 10.0],
        frame_world_dir: [0.0, 0.0, 1.0],
        model_type: [0, 0, TRAFFIC_KIND_POLICE_D],
        ..TrafficPedestrian::default()
    }];

    // Unknown frame => false, no side effects.
    let mut log = HitLog::default();
    let miss_frame = DonOcasHitParams {
        hit_type: TRAFFIC_HIT_STROKE,
        v1: [0.0, 0.0, 1.0],
        v2: [0.0, 1.0, 10.0],
        v3: [0.0, 0.0, -1.0],
        damage: 10.0,
        attacker: None,
        flags: 0,
        frame: 999,
        particles_option: TRAFFIC_OPTION_MEDIUM,
    };
    assert!(!don_ocas_hit(&miss_frame, &mut peds, &mut log));
    assert!(log.ended_waving.is_empty());

    // Stealth backstab with bat from behind (angle=0, angle_to=0) kills instantly (energy + 1.0).
    let backstab = DonOcasHitParams {
        frame: 50,
        attacker: Some(DonOcasAttackerView {
            actor_id: 7,
            actor_type: TRAFFIC_ACTOR_PLAYER,
            strike_index: -1,
            right_hand_item_id: TRAFFIC_GAMEITEM_BASEBALL_BAT,
            world_pos: [0.0, 0.0, 8.0],
            world_dir: [0.0, 0.0, 1.0],
        }),
        ..miss_frame
    };
    assert!(don_ocas_hit(&backstab, &mut peds, &mut log));
    assert!(!peds[0].waving);
    assert_eq!(log.ended_waving, vec![0]);
    assert_eq!(
        log.hits,
        vec![(
            0,
            TRAFFIC_HIT_STROKE,
            [0.0, 0.0, 1.0],
            TRAFFIC_HIT_PART_BODY,
            Some(7),
            73.0
        )]
    );
    assert_eq!(
        log.particles,
        vec![(
            TRAFFIC_SHOTPARTICLE_BODY,
            [0.0, 1.0, 10.0],
            [0.0, 0.0, -1.0],
            0
        )]
    );
    assert_eq!(log.police_reports, vec![Some(7)]);

    // Frontal knife attack with particles=LOW keeps original damage & skips particle.
    let mut log = HitLog::default();
    let frontal = DonOcasHitParams {
        particles_option: 0,
        attacker: Some(DonOcasAttackerView {
            actor_id: 8,
            actor_type: TRAFFIC_ACTOR_ENTITY,
            strike_index: -1,
            right_hand_item_id: TRAFFIC_GAMEITEM_KNIFE,
            world_pos: [0.0, 0.0, 12.0],
            world_dir: [0.0, 0.0, -1.0],
        }),
        ..backstab
    };
    assert!(don_ocas_hit(&frontal, &mut peds, &mut log));
    assert_eq!(log.hits[0].5, 10.0);
    assert!(log.particles.is_empty());

    // Gunshot hit: skeleton miss returns false (waving still cancelled), hit forwards part.
    peds[0].waving = true;
    let mut log = HitLog {
        skeleton_part: 0,
        ..Default::default()
    };
    let shot = DonOcasHitParams {
        hit_type: 0,
        v1: [0.0, 0.0, -1.0], // ray dir
        v2: [0.0, 1.5, 15.0], // ray origin
        v3: [0.0, 0.0, 1.0],
        damage: 25.0,
        attacker: Some(DonOcasAttackerView {
            actor_id: 7,
            actor_type: TRAFFIC_ACTOR_PLAYER,
            strike_index: 0,
            right_hand_item_id: 10,
            world_pos: [0.0, 0.0, 15.0],
            world_dir: [0.0, 0.0, -1.0],
        }),
        flags: 0,
        frame: 50,
        particles_option: TRAFFIC_OPTION_MEDIUM,
    };
    assert!(!don_ocas_hit(&shot, &mut peds, &mut log));
    assert!(!peds[0].waving);
    assert!(log.hits.is_empty());
    assert_eq!(
        log.skeleton_calls,
        vec![(50, [0.0, 1.5, 15.0], [0.0, 0.0, -1.0], f32::MAX)]
    );

    log.skeleton_part = 6; // HIT_PART_HEAD
    assert!(don_ocas_hit(&shot, &mut peds, &mut log));
    assert_eq!(log.hits, vec![(0, 0, [0.0, 0.0, -1.0], 6, Some(7), 25.0)]);
    assert!(log.particles.is_empty());
    assert!(log.police_reports.is_empty());
}

#[test]
fn traffic_generator_rva_4d1c0_don_ocas_get_bound_points_2d_appends_four_diamond_vertices() {
    use crate::traffic_generator::don_ocas_get_bound_points_2d;

    let mut points = vec![[100.0, 200.0]];
    assert!(don_ocas_get_bound_points_2d(
        &mut points,
        [-1.5, 42.0, 2.25]
    ));
    assert_eq!(points.len(), 5);
    assert_eq!(points[0], [100.0, 200.0]);
    assert!((points[1][0] - (-0.8)).abs() < 1e-6 && points[1][1] == 2.25);
    assert!((points[2][0] - (-2.2)).abs() < 1e-6 && points[2][1] == 2.25);
    assert!(points[3][0] == -1.5 && (points[3][1] - 2.95).abs() < 1e-6);
    assert!(points[4][0] == -1.5 && (points[4][1] - 1.55).abs() < 1e-6);
}
