use super::{
    load, parsed, FrameKey, ModelAnimationTickError, ModelArena, ModelKey, ModelNote, ModelNoteSink,
};
use crate::animation_set_keys::{AnimationSetData, FrameAnim};
use crate::frame_callback::{FrameCallbackToken, LS3D_CALLBACK_NOTE, LS3D_CALLBACK_NOTE_STRING};

struct Observer {
    model: ModelKey,
    change_first: bool,
    seen: Vec<(u32, u32, u32)>,
}

impl ModelNoteSink for Observer {
    fn on_note(&mut self, arena: &mut ModelArena, note: ModelNote) -> Result<(), String> {
        self.seen.push((note.token.0, note.value, note.time_ms));
        if self.change_first && self.seen.len() == 1 {
            arena
                .set_frame_callback(note.frame, Some(FrameCallbackToken(45)), LS3D_CALLBACK_NOTE)
                .unwrap();
            arena.stop_original_model_animation(self.model, 1).unwrap();
        }
        Ok(())
    }
}

fn fixture(words: Vec<u16>, count: u32) -> (ModelArena, FrameKey, Observer) {
    let mut arena = ModelArena::default();
    let (model, frames) = load(&mut arena, parsed(&[b"joint"]));
    let key = arena.animation_sets_mut().create();
    arena.animation_sets_mut().get_mut(key).unwrap().data = Some(AnimationSetData {
        num_anims: 1,
        end_time: 10,
        anims: vec![FrameAnim {
            frame_name: b"joint".to_vec(),
            keys_words: words,
            guard_lo: 0,
            guard_hi: 0,
        }],
    });
    for slot in 0..count {
        assert_eq!(
            arena
                .set_model_animation_set_host(model, Some(key), slot, 0., 2)
                .unwrap(),
            0
        );
    }
    arena.animation_sets_mut().release(key).unwrap();
    arena
        .set_frame_callback(frames[0], Some(FrameCallbackToken(44)), LS3D_CALLBACK_NOTE)
        .unwrap();
    (
        arena,
        frames[0],
        Observer {
            model,
            change_first: false,
            seen: Vec::new(),
        },
    )
}

fn finish(mut arena: ModelArena, model: ModelKey) {
    arena.close(model).unwrap();
    arena.release(model.root()).unwrap();
    assert_eq!(arena.animation_sets().live_count(), 0);
    assert_eq!(arena.live_frame_count(), 0);
}

#[test]
fn zero_weight_slots_deliver_each_crossed_key_in_file_order_and_wrap_at_the_next_tick() {
    let (mut arena, _, mut observer) =
        fixture(vec![0x10, 0, 5, 0, 1, 3, 3, 9, 4, u16::MAX, 9, 7, 2], 1);
    let model = observer.model;
    for delta in [0, 39, 81, 280, 1] {
        assert!(arena
            .tick_blended_model_with_notes(model, delta, &mut observer)
            .unwrap());
    }
    assert_eq!(
        observer.seen,
        vec![
            (44, 4, 0),
            (44, 65535, 40),
            (44, 9, 120),
            (44, 7, 120),
            (44, 2, 360),
            (44, 4, 0)
        ]
    );
    assert_eq!(arena.original_model_animation_time(model, 0).unwrap(), 1);
    finish(arena, model);
}

#[test]
fn callback_mutations_reach_the_next_key_and_the_next_slot_in_the_same_tick() {
    let (mut arena, _, mut observer) = fixture(vec![0x10, 0, 2, 1, 2, 3, 5], 2);
    observer.change_first = true;
    let model = observer.model;
    arena
        .tick_blended_model_with_notes(model, 100, &mut observer)
        .unwrap();
    assert_eq!(observer.seen, vec![(44, 3, 40), (45, 5, 80)]);
    assert!(!arena.original_model_animation_is_on(model, 1).unwrap());
    assert_eq!(
        arena
            .original_model_controller(model)
            .unwrap()
            .unwrap()
            .state()
            .slots[1]
            .previous,
        -40
    );
    finish(arena, model);
}

#[test]
fn ownerless_notes_interrupt_only_at_the_crossed_key_and_keep_the_clock_prefix() {
    let (mut arena, _, observer) = fixture(vec![0x10, 0, 1, 2, 11], 1);
    let model = observer.model;
    assert!(arena.tick_blended_model_animation(model, 79).unwrap());
    assert!(matches!(
        arena.tick_blended_model_animation(model, 1),
        Err(ModelAnimationTickError::Unsupported {
            slot: Some(0),
            feature: "note callback/resource owner",
            ..
        })
    ));
    let slot = arena
        .original_model_controller(model)
        .unwrap()
        .unwrap()
        .state()
        .slots[0];
    assert_eq!((slot.current, slot.previous), (80, 79));
    assert!(matches!(
        arena.tick_blended_model_animation(model, 1),
        Err(ModelAnimationTickError::Interrupted)
    ));
    finish(arena, model);
}

#[test]
fn string_keys_win_over_numeric_and_require_the_matching_callback_mask() {
    let (mut arena, frame, mut observer) = fixture(vec![0x30, 0, 1, 2, 99, 0], 1);
    let model = observer.model;
    arena
        .tick_blended_model_with_notes(model, 80, &mut observer)
        .unwrap();
    assert!(observer.seen.is_empty());
    arena
        .set_original_model_animation_time(model, 0, 0)
        .unwrap();
    arena
        .set_frame_callback(
            frame,
            Some(FrameCallbackToken(41)),
            LS3D_CALLBACK_NOTE_STRING,
        )
        .unwrap();
    arena
        .tick_blended_model_with_notes(model, 79, &mut observer)
        .unwrap();
    assert!(matches!(
        arena.tick_blended_model_with_notes(model, 1, &mut observer),
        Err(ModelAnimationTickError::Unsupported {
            slot: Some(0),
            feature: "string note callback owner",
            ..
        })
    ));
    assert!(observer.seen.is_empty());
    finish(arena, model);
}

#[test]
fn truncated_note_values_do_not_escape_the_driver_resource() {
    let (mut arena, _, mut observer) = fixture(vec![0x10, 0, 2, 0, 2, 99], 1);
    let model = observer.model;
    assert!(matches!(
        arena.tick_blended_model_with_notes(model, 80, &mut observer),
        Err(ModelAnimationTickError::Unsupported {
            slot: Some(0),
            feature: "missing or truncated note track",
            ..
        })
    ));
    assert!(observer.seen.is_empty());
    finish(arena, model);
}

#[test]
fn numeric_note_words_follow_counted_rotation_position_and_scale_without_extra_padding() {
    let mut words = vec![0x1e, 0, 2, 0, 1, 0];
    words.extend([0; 16]);
    words.extend([1, 0]);
    words.extend([0; 6]);
    words.extend([2, 0, 1, 0]);
    words.extend([0; 12]);
    words.extend([2, 0, 1, 77, 78]);
    let (mut arena, _, mut observer) = fixture(words, 1);
    let model = observer.model;
    arena
        .tick_blended_model_with_notes(model, 40, &mut observer)
        .unwrap();
    assert_eq!(observer.seen, vec![(44, 77, 0), (44, 78, 40)]);
    finish(arena, model);
}
