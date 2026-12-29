use super::*;
use crate::actor_frames::ModelActorFrames;
use crate::box_new_actor::BoxNewSeed;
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
fn box_world(capacity: usize) -> ActorWorld {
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
    fn allocate_box_new(
        &mut self,
        bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, BoxNewSeed)>, String> {
        assert_eq!(bytes, 0x3a8);
        if self.null {
            return Ok(None);
        }
        self.identity += 1;
        Ok(Some((
            self.identity,
            seed(),
            BoxNewSeed {
                bytes_00_3a7: [0xa5; 0x3a8],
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
    world.create_actor(35, heap).unwrap().unwrap()
}
fn flag2_payload() -> Vec<u8> {
    let mut payload = vec![2u8, 0x11];
    payload.extend(0x11111111u32.to_le_bytes());
    payload.extend(0x22222222u32.to_le_bytes());
    payload.extend(40.0f32.to_le_bytes());
    payload.extend(0.5f32.to_le_bytes());
    payload.extend(0x55555555u32.to_le_bytes());
    payload.extend(0x66666666u32.to_le_bytes());
    payload.push(0x77);
    payload.extend(0x07777777u32.to_le_bytes());
    payload
}
#[test]
fn box_factory_constructs_kind_marker_and_phthing_defaults() {
    let mut world = box_world(8);
    let mut heap = Heap {
        identity: 0x81000000,
        ..Heap::default()
    };
    let actor = actor(&mut world, &mut heap);
    assert_eq!(world.state(actor).unwrap().word_10, 35);
    assert_eq!(world.state(actor).unwrap().vtable, ActorVtable::BoxNew);
    let bx = world.box_new(actor).unwrap();
    // The C_PhThing constructor's stores; the box members keep the
    // allocation bytes.
    assert_eq!(bx.thing.gravity, 10.0);
    assert_eq!(bx.thing.hit_sound, -1);
    assert_eq!(bx.is_box, 0xa5);
    assert_eq!(bx.weight.to_bits(), 0xa5a5_a5a5);
    assert_eq!(
        bx.thing.coll.key(),
        crate::game_collision::DynamicCollisionKey::Actor { actor, slot: 0 }
    );
    assert!(world.inspect_box_new(actor).is_some());
    let mut empty = box_world(8);
    let mut null = Heap {
        null: true,
        ..Heap::default()
    };
    assert_eq!(empty.create_actor(35, &mut null).unwrap(), None);
    assert_eq!(empty.actor_count, 9);
}
#[test]
fn box_init_volume_selects_density() {
    let mut world = box_world(8);
    let mut heap = Heap {
        identity: 0x81000000,
        ..Heap::default()
    };
    let actor = actor(&mut world, &mut heap);
    assert!(world.init_box_volume(actor, 40.0).unwrap());
    assert_eq!(world.box_new(actor).unwrap().weight, 2000.0);
    let i = world.index(actor).unwrap();
    world.actors[i].box_new = None;
    assert_eq!(
        world.init_box_volume(actor, 40.0),
        Err(ActorWorldError::NotBoxNew)
    );
}
#[test]
fn box_load_data_dispatches_flags_and_clamps() {
    let mut world = box_world(8);
    let mut heap = Heap {
        identity: 0x81000000,
        ..Heap::default()
    };
    let actor = actor(&mut world, &mut heap);
    assert!(world.init_box_volume(actor, 40.0).unwrap());
    let payload = flag2_payload();
    assert_eq!(payload.len(), 31);
    let mut reader = ActorDataReader::new(&payload);
    assert_eq!(world.load_box_new_data(actor, &mut reader), Ok(31));
    assert_eq!(reader.position(), 31);
    let bx = world.box_new(actor).unwrap();
    assert_eq!(bx.is_box, 0x11);
    assert_eq!(bx.loaded, Some(BoxLoadFlag::V2));
    assert_eq!(bx.radius.to_bits(), 0x11111111);
    assert_eq!(bx.width.to_bits(), 0x22222222);
    assert_eq!(bx.friction, 0.5);
    assert_eq!(bx.rolling_friction.to_bits(), 0x55555555);
    assert_eq!(bx.thing.hit_sound, 0x66666666);
    assert_eq!(bx.thing.hit_sound_restart, 0x77);
    assert_eq!(bx.thing.material, 0x07777777);
    assert_eq!(bx.weight, 40.0);
    // Variant 0 reads only the six fields.
    let mut payload = vec![0u8, 0x21];
    payload.extend(1.0f32.to_le_bytes());
    payload.extend(2.0f32.to_le_bytes());
    payload.extend(3.0f32.to_le_bytes());
    payload.extend(4.0f32.to_le_bytes());
    payload.extend(5.0f32.to_le_bytes());
    let mut reader = ActorDataReader::new(&payload);
    assert_eq!(world.load_box_new_data(actor, &mut reader), Ok(22));
    let bx = world.box_new(actor).unwrap();
    assert_eq!(bx.is_box, 0x21);
    assert_eq!(bx.weight, 3.0);
    assert_eq!(bx.rolling_friction, 5.0);
    assert_eq!(bx.thing.hit_sound, 0x66666666);
    // Variant 1 reads the six fields, then the hit sound.
    let mut payload = vec![1u8];
    payload.extend([0x31u8; 21]);
    payload.extend(0x09090909u32.to_le_bytes());
    let mut reader = ActorDataReader::new(&payload);
    assert_eq!(world.load_box_new_data(actor, &mut reader), Ok(26));
    assert_eq!(world.box_new(actor).unwrap().thing.hit_sound, 0x09090909);
    // Other flags consume only the flag byte before the clamp.
    let mut reader = ActorDataReader::new(&[9u8, 1, 2, 3]);
    assert_eq!(world.load_box_new_data(actor, &mut reader), Ok(1));
    // Without a flag byte nothing is read, but the clamp runs.
    let i = world.index(actor).unwrap();
    world.actors[i].box_new.as_mut().unwrap().weight = 0.001;
    let mut reader = ActorDataReader::new(&[]);
    assert_eq!(world.load_box_new_data(actor, &mut reader), Ok(0));
    assert_eq!(world.box_new(actor).unwrap().weight, 0.01);
    // The clamp pins densities set by LoadData on both sides.
    let mut payload = vec![0u8, 0x21];
    payload.extend(1.0f32.to_le_bytes());
    payload.extend(2.0f32.to_le_bytes());
    payload.extend(200000.0f32.to_le_bytes());
    payload.extend(4.0f32.to_le_bytes());
    payload.extend(5.0f32.to_le_bytes());
    let mut reader = ActorDataReader::new(&payload);
    assert_eq!(world.load_box_new_data(actor, &mut reader), Ok(22));
    let bx = world.box_new(actor).unwrap();
    assert_eq!(bx.weight, 100000.0);
    let mut payload = vec![0u8, 0x21];
    payload.extend(1.0f32.to_le_bytes());
    payload.extend(2.0f32.to_le_bytes());
    payload.extend(0.001f32.to_le_bytes());
    payload.extend(4.0f32.to_le_bytes());
    payload.extend(5.0f32.to_le_bytes());
    let mut reader = ActorDataReader::new(&payload);
    assert_eq!(world.load_box_new_data(actor, &mut reader), Ok(22));
    assert_eq!(world.box_new(actor).unwrap().weight, 0.01);
    assert_eq!(world.phase(actor), Ok(ActorPhase::Ready));
    let i = world.index(actor).unwrap();
    world.actors[i].box_new = None;
    let mut reader = ActorDataReader::new(&payload);
    assert_eq!(
        world.load_box_new_data(actor, &mut reader),
        Err(ActorWorldError::NotBoxNew)
    );
}
#[test]
fn ph_thing_init_takes_the_world_matrix_and_debustizes_the_frame() {
    use crate::frame_transform::I3dFrameState;
    let mut world = box_world(8);
    let mut heap = Heap {
        identity: 0x81000000,
        ..Heap::default()
    };
    let actor = actor(&mut world, &mut heap);
    let mut arena = ModelArena::default();
    let parent = arena.create_dummy_frame().unwrap();
    arena.set_frame_position(parent, [10.0, 0.0, 0.0]).unwrap();
    let frame = arena.create_dummy_frame().unwrap();
    arena.set_frame_position(frame, [1.0, 2.0, 3.0]).unwrap();
    arena
        .set_frame_direction(frame, [1.0, 0.0, 0.0], 0.0)
        .unwrap();
    arena.graph.link_to(frame, Some(parent)).unwrap();
    let mesh = arena
        .insert(I3dFrameState::mesh(), None, Vec::new(), Vec::new(), None)
        .unwrap();
    arena.graph.link_to(mesh, Some(frame)).unwrap();
    arena.graph.set_visual_projector_mode(mesh, 2).unwrap();
    // Without a frame Init refuses with no effect.
    let before = world.box_new(actor).unwrap().clone();
    assert!(world.ph_thing_init(&mut arena, actor).is_err());
    assert_eq!(world.box_new(actor).unwrap(), &before);
    let i = world.index(actor).unwrap();
    world.actors[i].state.frame = Some(arena.lookup_reference(frame));
    world.ph_thing_init(&mut arena, actor).unwrap();
    let matrix = arena.world_matrix(frame).unwrap();
    let row = |r: usize| -> [f32; 3] { matrix.elements[4 * r..4 * r + 3].try_into().unwrap() };
    let state = world.state(actor).unwrap();
    // The world position, not the local (1, 2, 3).
    assert_eq!(state.pos(), [11.0, 2.0, 3.0]);
    assert_eq!(state.pos(), row(3));
    assert_eq!(state.dir().map(f32::to_bits), row(2).map(f32::to_bits));
    let thing = &world.box_new(actor).unwrap().thing;
    assert_eq!(
        thing.matrix.elements.map(f32::to_bits),
        matrix.elements.map(f32::to_bits)
    );
    assert_eq!(thing.dir_x.map(f32::to_bits), row(0).map(f32::to_bits));
    assert_eq!(thing.dir_y.map(f32::to_bits), row(1).map(f32::to_bits));
    assert_eq!(thing.rot_matrix.elements[12..15], [0.0; 3]);
    assert_eq!(thing.inv_rot_matrix.elements[12..15], [0.0; 3]);
    assert_eq!(
        thing.inv_matrix.elements.map(f32::to_bits),
        matrix.inverse().unwrap().0.elements.map(f32::to_bits)
    );
    // DebustizeFrame: the mesh under the frame leaves projector mode.
    assert_eq!(arena.state(mesh).unwrap().visual_flags & 0x6000, 0);
}
#[test]
fn box_with_game_init_state_refuses_destruction_until_released() {
    let mut world = box_world(8);
    let mut heap = Heap {
        identity: 0x81000000,
        ..Heap::default()
    };
    let actor = actor(&mut world, &mut heap);
    let mut arena = ModelArena::default();
    let mut collision = crate::game_collision::GameCollision::default();
    collision.install_dynamic_grid_for_test(crate::game_collision::DynamicCollisionGrid {
        min_x: 0.0,
        min_z: 0.0,
        cell_size_x: 1.0,
        cell_size_z: 1.0,
        width: 2,
        height: 2,
    });
    let i = world.index(actor).unwrap();
    let coll = &mut world.actors[i].box_new.as_mut().unwrap().thing.coll;
    collision.dyn_insert(coll).unwrap();
    assert_eq!(world.ph_things_holding_game_init_state(), vec![actor]);
    assert!(matches!(
        world.destroy_box_new(actor, &mut ModelActorFrames::borrow(&mut arena, true)),
        Err(ActorWorldError::Effect {
            stage: "destroy_box_new",
            ..
        })
    ));
    assert_eq!(world.phase(actor), Ok(ActorPhase::Ready));
    assert_eq!(
        world.release_ph_thing_game_init(&mut arena, &mut collision, actor),
        Ok(true)
    );
    assert_eq!(collision.dynamic_entry_count(), 0);
    assert!(world.ph_things_holding_game_init_state().is_empty());
    collision.game_done().unwrap();
    world
        .destroy_box_new(actor, &mut ModelActorFrames::borrow(&mut arena, true))
        .unwrap();
}
#[test]
fn box_release_decrements_and_deletes_at_zero() {
    let mut world = box_world(8);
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
            .release_box_new(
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
            .release_box_new(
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
