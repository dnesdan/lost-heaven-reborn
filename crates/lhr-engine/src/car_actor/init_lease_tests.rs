use super::*;
use crate::frame_transform::I3dFrameState;
use crate::vehicle_frame_backend::VehicleFrameError;

#[test]
fn interrupted_light_init_keeps_its_own_vector_after_caller_stack_reuse() {
    let mut services = CarActorServices::new(1).unwrap();
    let mut state = tests::car(8, 0);
    state.construct(&mut services, || Ok(())).unwrap();
    let mut arena = ModelArena::default();
    let model = arena.create_model().unwrap();
    for name in [b"LIGHTRE0", b"LIGHTRE1"] {
        let frame = arena
            .insert(
                I3dFrameState::dummy(),
                Some(0),
                name.to_vec(),
                b"[lamp.tga]".to_vec(),
                Some([[-1.; 3], [1.; 3]]),
            )
            .unwrap();
        arena.add_frame(model, frame).unwrap();
        arena.release(frame).unwrap();
        arena.link_frame(frame, Some(model.root()), 0).unwrap();
    }
    let initial_frames = arena.live_frame_count();
    let vehicle = INIT_STACK - 0x9000;
    let stack = INIT_STACK - 0x2000;
    let allocation = {
        let mut backend = services
            .init_backend(&mut arena, None)
            .with_init_collections(&mut state.init_collections);
        let root = backend.frame_address(model.root()).unwrap();
        backend.write_word(vehicle + 0x34c, root).unwrap();
        // The second frame grows the temporary to eight bytes. The first
        // projector is created before the missing installation interrupts Init.
        assert_eq!(
            vehicle_light_init(&mut backend, vehicle, stack),
            Err(VehicleLightInitUnavailable::Effect(
                VehicleFrameError::UnavailableFrameMethod("texture installation")
            ))
        );
        backend.read_word(stack + 0x14).unwrap()
    };
    assert_eq!(arena.live_frame_count(), initial_frames + 1);
    let unrelated = services.memory.allocate(8).unwrap();
    assert_ne!(unrelated, allocation);
    services.memory.write_word(stack + 0x14, unrelated).unwrap();
    assert_eq!(
        state.init_temporaries(&services).unwrap(),
        [CarInitTemporaryDiagnostic {
            kind: CarInitTemporaryKind::LightFrames,
            allocation_identity: allocation,
            allocation_bytes: 8,
        }]
    );
    state.destroy_derived(&mut services, &mut arena).unwrap();
    assert_eq!(arena.live_frame_count(), initial_frames);
    state.init_collections.allocations[0].allocation_bytes = 4;
    assert!(state.discard_init_temporaries_host(&mut services).is_err());
    assert_eq!(services.allocations(), 2);
    state.init_collections.allocations[0].allocation_bytes = 8;
    state.discard_init_temporaries_host(&mut services).unwrap();
    state.discard_init_temporaries_host(&mut services).unwrap();
    assert_eq!(
        services.memory.allocations().collect::<Vec<_>>(),
        [(unrelated, 8)]
    );
    services.memory.free(unrelated).unwrap();
    assert_eq!(services.allocations(), 0);
    arena.close(model).unwrap();
    arena.release(model.root()).unwrap();
    assert_eq!(arena.live_frame_count(), 0);
}
