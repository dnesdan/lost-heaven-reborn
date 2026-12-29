use super::*;
#[test]
fn original_active_controller_is_not_replaced_by_host_playback_or_cleared() {
    let mut arena = ModelArena::default();
    let model = arena.create_model().unwrap();
    arena.stop_original_model_animation(model, 0).unwrap();
    for index in [0, 7, 8, u32::MAX] {
        assert_eq!(arena.original_model_animation_set(model, index), Ok(None));
    }
    let i = arena.model_index(model).unwrap();
    let epoch = arena.models[i].lifecycle_epoch;
    arena.models[i].original_ipol_set = Some(
        crate::model_animation_runtime::OriginalModelController::External(
            crate::scene_tick::InterpolatorId(7),
        ),
    );
    arena.stop_original_model_animation(model, 8).unwrap();
    assert_eq!(
        arena.original_model_animation_set(model, 0),
        Err(ModelError::UnsupportedActiveModelController(model))
    );
    for index in [8, u32::MAX] {
        assert_eq!(arena.original_model_animation_set(model, index), Ok(None));
    }
    assert_eq!(
        arena.stop_original_model_animation(model, 0),
        Err(ModelError::UnsupportedActiveModelController(model))
    );
    assert_eq!(
        arena.close(model),
        Err(ModelError::UnsupportedActiveModelController(model))
    );
    assert!(matches!(
        SharedAnimationModel::borrow(&mut arena, model),
        Err(ModelError::UnsupportedActiveModelController(key)) if key == model
    ));
    assert!(matches!(
        arena.models[i].original_ipol_set,
        Some(
            crate::model_animation_runtime::OriginalModelController::External(
                crate::scene_tick::InterpolatorId(7)
            )
        )
    ));
    assert_eq!(arena.models[i].lifecycle_epoch, epoch);
    assert!(!arena.models[i].closing);
}
