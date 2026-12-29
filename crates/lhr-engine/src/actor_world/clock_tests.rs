use super::*;
use crate::actor_frames::ModelActorFrames;
use crate::clock_actor::ClockSeed;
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
fn clock_world(capacity: usize) -> ActorWorld {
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
    fn allocate_clock(
        &mut self,
        bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, ClockSeed)>, String> {
        assert_eq!(bytes, 0x88);
        if self.null {
            return Ok(None);
        }
        self.identity += 1;
        Ok(Some((
            self.identity,
            seed(),
            ClockSeed {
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
    world.create_actor(34, heap).unwrap().unwrap()
}
#[test]
fn clock_factory_constructs_kind_marker_without_derived_writes() {
    let mut world = clock_world(8);
    let mut heap = Heap {
        identity: 0x81000000,
        ..Heap::default()
    };
    let actor = actor(&mut world, &mut heap);
    assert_eq!(world.state(actor).unwrap().word_10, 34);
    assert_eq!(world.state(actor).unwrap().vtable, ActorVtable::Clock);
    assert_eq!(world.clock(actor).unwrap().bytes(), &[0xa5; 0x88]);
    assert!(world.inspect_clock(actor).is_some());
    let mut empty = clock_world(8);
    let mut null = Heap {
        null: true,
        ..Heap::default()
    };
    assert_eq!(empty.create_actor(34, &mut null).unwrap(), None);
    assert_eq!(empty.actor_count, 9);
}
#[test]
fn clock_linked_init_records_hand_frames() {
    let mut world = clock_world(8);
    let mut heap = Heap {
        identity: 0x81000000,
        ..Heap::default()
    };
    let actor = actor(&mut world, &mut heap);
    assert!(!world.init_clock_linked(actor, None, None, None).unwrap());
    let hour = FrameReferenceId::from_existing(0x10203040);
    let minute = FrameReferenceId::from_existing(0x50607080);
    assert!(!world
        .init_clock_linked(actor, Some(hour), None, None)
        .unwrap());
    assert!(world
        .init_clock_linked(actor, Some(hour), Some(minute), None)
        .unwrap());
    let clock = world.clock(actor).unwrap();
    assert_eq!(clock.hand_hour(), 0x10203040);
    assert_eq!(clock.hand_minute(), 0x50607080);
    assert_eq!(clock.hand_second(), 0);
    let second = FrameReferenceId::from_existing(0x90a0b0c0);
    assert!(world
        .init_clock_linked(actor, Some(hour), Some(minute), Some(second))
        .unwrap());
    assert_eq!(world.clock(actor).unwrap().hand_second(), 0x90a0b0c0);
    let i = world.index(actor).unwrap();
    world.actors[i].clock = None;
    assert_eq!(
        world.init_clock_linked(actor, Some(hour), Some(minute), None),
        Err(ActorWorldError::NotClock)
    );
}
#[test]
fn clock_game_init_and_ai_follow_native_math() {
    let mut world = clock_world(8);
    let mut heap = Heap {
        identity: 0x81000000,
        ..Heap::default()
    };
    let actor = actor(&mut world, &mut heap);
    world.game_init_clock(actor, 3, 30).unwrap();
    let clock = world.clock(actor).unwrap();
    assert_eq!(clock.elapsed(), 0);
    let epsilon = 1e-6;
    assert!((clock.angle_hour() - std::f32::consts::FRAC_PI_2).abs() < epsilon);
    assert!((clock.angle_minute() - std::f32::consts::PI).abs() < epsilon);
    world.tick_clock(actor, 60001).unwrap();
    let clock = world.clock(actor).unwrap();
    assert_eq!(clock.elapsed(), 1);
    assert!(
        (clock.angle_minute() - (std::f32::consts::PI + 2.0 * std::f32::consts::PI / 60.0)).abs()
            < 1e-5
    );
    let i = world.index(actor).unwrap();
    world.actors[i].clock = None;
    assert_eq!(
        world.game_init_clock(actor, 0, 0),
        Err(ActorWorldError::NotClock)
    );
    assert_eq!(world.tick_clock(actor, 1), Err(ActorWorldError::NotClock));
    assert_eq!(world.load_clock_data(actor), Err(ActorWorldError::NotClock));
}
#[test]
fn clock_load_data_consumes_zero_and_reports_success() {
    let mut world = clock_world(8);
    let mut heap = Heap {
        identity: 0x81000000,
        ..Heap::default()
    };
    let actor = actor(&mut world, &mut heap);
    assert_eq!(world.load_clock_data(actor), Ok(0));
    assert_eq!(world.phase(actor), Ok(ActorPhase::Ready));
}
#[test]
fn clock_release_decrements_and_deletes_at_zero() {
    let mut world = clock_world(8);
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
            .release_clock(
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
            .release_clock(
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
