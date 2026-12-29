use super::*;
use crate::actor_frames::ModelActorFrames;
use crate::model_loading::ModelArena;
use crate::racecam::RacecamSeed;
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
fn racecam_world(capacity: usize) -> ActorWorld {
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
    fn allocate_racecam(
        &mut self,
        bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, RacecamSeed)>, String> {
        assert_eq!(bytes, 0x88);
        if self.null {
            return Ok(None);
        }
        self.identity += 1;
        Ok(Some((
            self.identity,
            seed(),
            RacecamSeed {
                bytes_00_87: [0xa5; 0x88],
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
    world.create_actor(28, heap).unwrap().unwrap()
}
#[test]
fn racecam_factory_constructs_kind_marker_without_derived_writes() {
    let mut world = racecam_world(8);
    let mut heap = Heap {
        // Car-compat domain needs small identities (see CarState::allocation):
        // default Heap starts at 1, unlike the 0x81000000 pattern elsewhere.
        ..Heap::default()
    };
    let actor = actor(&mut world, &mut heap);
    assert_eq!(world.state(actor).unwrap().word_10, 28);
    assert_eq!(world.state(actor).unwrap().vtable, ActorVtable::Racecam);
    assert_eq!(world.racecam(actor).unwrap().bytes(), &[0xa5; 0x88]);
    assert!(world.inspect_racecam(actor).is_some());
    let mut empty = racecam_world(8);
    let mut null = Heap {
        null: true,
        ..Heap::default()
    };
    assert_eq!(empty.create_actor(28, &mut null).unwrap(), None);
    assert_eq!(empty.actor_count, 9);
}
#[test]
fn racecam_load_data_parses_24_byte_record_and_rebinds_actor_frame() {
    // GAME 0x5962e0 (RVA 0x1962e0), mafia-re game/camera/c_racecam.cpp:50-55.
    let mut world = racecam_world(8);
    let mut heap = Heap::default();
    let actor = actor(&mut world, &mut heap);
    let attached_frame = FrameReferenceId::from_existing(0x4242);
    let i = world.index(actor).unwrap();
    world.actors[i].state.frame = Some(attached_frame);

    // Zero-payload compatibility entry rebinds frame and consumes 0 bytes.
    assert_eq!(world.load_racecam_data(actor), Ok(0));
    assert_eq!(world.phase(actor), Ok(ActorPhase::Ready));
    assert_eq!(
        world.racecam_camera(actor),
        Ok(&RacecamCameraData {
            frame: Some(attached_frame),
            unknown_4: 70.0,
            unknown_8: 70.0,
            unknown_c: 1.0,
            gate_from: 0,
            gate_to: 0,
        })
    );

    // Full 24-byte G_RaceCamera record (+ trailing byte untouched); raw
    // frame pointer word (0xdeadbeef) is discarded in favor of actor.frame.
    let mut payload = Vec::new();
    payload.extend_from_slice(&0xdead_beefu32.to_le_bytes());
    payload.extend_from_slice(&55.5f32.to_le_bytes());
    payload.extend_from_slice(&82.25f32.to_le_bytes());
    payload.extend_from_slice(&2.5f32.to_le_bytes());
    payload.extend_from_slice(&3i32.to_le_bytes());
    payload.extend_from_slice(&11i32.to_le_bytes());
    payload.push(0x99);
    let mut reader = ActorDataReader::new(&payload);
    assert_eq!(world.load_racecam_chunk_data(actor, &mut reader), Ok(24));
    assert_eq!(reader.position(), 24);
    assert_eq!(
        world.racecam_camera(actor),
        Ok(&RacecamCameraData {
            frame: Some(attached_frame),
            unknown_4: 55.5,
            unknown_8: 82.25,
            unknown_c: 2.5,
            gate_from: 3,
            gate_to: 11,
        })
    );

    // Truncated 23-byte payload consumes 0 bytes, preserves prior values,
    // and still rebinds race_camera.frame to current actor.frame.
    let rebound_frame = FrameReferenceId::from_existing(0x7777);
    world.actors[i].state.frame = Some(rebound_frame);
    let mut trunc = ActorDataReader::new(&payload[..23]);
    assert_eq!(world.load_racecam_chunk_data(actor, &mut trunc), Ok(0));
    assert_eq!(trunc.position(), 0);
    assert_eq!(
        world.racecam_camera(actor),
        Ok(&RacecamCameraData {
            frame: Some(rebound_frame),
            unknown_4: 55.5,
            unknown_8: 82.25,
            unknown_c: 2.5,
            gate_from: 3,
            gate_to: 11,
        })
    );

    world.actors[i].racecam = None;
    assert_eq!(
        world.load_racecam_data(actor),
        Err(ActorWorldError::NotRacecam)
    );
    let mut r = ActorDataReader::new(&payload);
    assert_eq!(
        world.load_racecam_chunk_data(actor, &mut r),
        Err(ActorWorldError::NotRacecam)
    );
}
#[test]
fn racecam_dtor_runs_vtable_store_then_base_tail_to_dead() {
    // GAME 0x596240 C_racecam dtor (Ghidra: MOV [ECX],0x625950 then JMP
    // base-dtor tail). The base tail completes to terminal disposal, so
    // the observable end state is phase Dead with vtable Base; delete
    // with arg&1 frees, with arg&1 == 0 does not.
    let mut world = racecam_world(8);
    let mut heap = Heap::default();
    let mut arena = ModelArena::default();
    let doomed = actor(&mut world, &mut heap);
    world
        .destroy_racecam(doomed, &mut ModelActorFrames::borrow(&mut arena, true))
        .unwrap();
    let (phase, state) = world.inspect(doomed).unwrap();
    assert_eq!(phase, ActorPhase::Dead);
    assert_eq!(state.vtable, ActorVtable::Base);
    let mut world = racecam_world(8);
    let mut heap = Heap::default();
    let mut arena = ModelArena::default();
    let victim_keep = actor(&mut world, &mut heap);
    world
        .delete_racecam(
            victim_keep,
            0,
            &mut ModelActorFrames::borrow(&mut arena, true),
            &mut heap,
        )
        .unwrap();
    assert!(!heap.actor_freed);
    let victim_free = actor(&mut world, &mut heap);
    world
        .delete_racecam(
            victim_free,
            1,
            &mut ModelActorFrames::borrow(&mut arena, true),
            &mut heap,
        )
        .unwrap();
    assert!(heap.actor_freed);
}
#[test]
fn racecam_release_decrements_and_deletes_at_zero() {
    let mut world = racecam_world(8);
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
            .release_racecam(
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
            .release_racecam(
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
