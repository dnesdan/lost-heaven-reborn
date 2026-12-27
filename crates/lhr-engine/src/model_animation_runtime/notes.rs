//! Dispatch from the live controller, in evaluator then slot then key order.
//! The arena borrow ends for each callback so the owner can change a later
//! slot, the destination frame or another model before evaluation continues.
#![forbid(unsafe_code)]

use super::{
    EvaluatorId, FrameKey, InterpolatorBackend, ModelAnimationTickError as Error, ModelArena,
    ModelError, ModelKey, OriginalModelController, OwnedInterpolatorTick, OwnedModelTick,
    TickError,
};
use crate::animation_set_keys::{ANIMF_NOTE, ANIMF_NOTE_STRING, ANIM_TIME_UNIT};
use crate::frame_callback::{FrameCallbackToken, LS3D_CALLBACK_NOTE, LS3D_CALLBACK_NOTE_STRING};
use crate::interpolator::Slot;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ModelNote {
    pub frame: FrameKey,
    pub token: FrameCallbackToken,
    pub value: u32,
    pub time_ms: u32,
}

pub(crate) trait ModelNoteSink {
    fn on_note(&mut self, arena: &mut ModelArena, note: ModelNote) -> Result<(), String>;
}

// mafia-re 2a0d9f5 ls3df/I3D/anim/I3d_interpolator.cpp:49-52,292-335.
// Signed time divides before truncating to ushort. SetAnimation seeds the
// previous time with -40, so the first forward interval includes key zero.
struct NoteInterval {
    last: u16,
    now: u16,
    wrap: bool,
}

impl NoteInterval {
    fn reached(slot: &Slot) -> Option<Self> {
        let last = (slot.previous / ANIM_TIME_UNIT) as u16;
        let now = (slot.current / ANIM_TIME_UNIT) as u16;
        let wrap = if slot.last_delta < 0 {
            now >= last
        } else {
            now < last
        };
        (now != last).then_some(Self { last, now, wrap })
    }

    fn contains(&self, key: u16) -> bool {
        if self.wrap {
            key > self.last || key <= self.now
        } else {
            key > self.last && key <= self.now
        }
    }
}

impl OwnedModelTick<'_> {
    // mafia-re 2a0d9f5 ls3df/I3D/anim/I3d_interpolator.cpp:379-428,437-478.
    // Keep the controller and clocks in place. Reborrow its actual storage
    // after a callback, using the entry allocation and count for iteration.
    pub(super) fn tick_slots(&mut self, times: [i32; 8]) -> Result<(), Error> {
        let mut cursor = None;
        loop {
            let mi = self.arena.model_index(self.model)?;
            let Some(OriginalModelController::Owned(allocation)) =
                &mut self.arena.models[mi].original_ipol_set
            else {
                return Err(ModelError::UnsupportedActiveModelController(self.model).into());
            };
            if allocation.tick_interrupted {
                return Err(Error::Interrupted);
            }
            let (state, view) = allocation
                .controller
                .borrow_tick_parts()
                .map_err(Error::Controller)?;
            let (cached, mut index) = match cursor {
                Some(progress) => progress,
                None => {
                    let Some(cached) = state.begin_evaluation(times) else {
                        return Ok(());
                    };
                    (cached, 0)
                }
            };
            let mut backend = OwnedInterpolatorTick {
                view,
                graph: &mut self.arena.graph,
                animation_sets: &self.arena.animation_sets,
                failure: None,
                pose_written: false,
                note_frame: None,
                allow_multi_slot_blend: self.allow_multi_slot_blend,
            };
            let result = (|| {
                while index < cached.count {
                    let id = backend.evaluator_at(cached.allocation, index)?;
                    index += 1;
                    backend.evaluate(state, id)?;
                    if let Some(frame) = backend.note_frame {
                        return Ok(Some((id, frame)));
                    }
                }
                state.run_boundaries(&mut backend)?;
                Ok(None)
            })();
            self.pose_written |= backend.pose_written;
            if let Some(error) = backend.failure {
                return Err(error);
            }
            let Some((id, frame)) = result.map_err(Error::Interpolator)? else {
                return Ok(());
            };
            self.dispatch_notes(id, frame)?;
            cursor = Some((cached, index));
        }
    }

    // mafia-re 2a0d9f5 ls3df/I3D/anim/I3d_interpolator.cpp:292-335,524-552.
    // An enabled slot of weight zero still plays notes. The interval is
    // selected once per slot, the callback is read again for each key.
    fn dispatch_notes(&mut self, id: EvaluatorId, frame: FrameKey) -> Result<(), Error> {
        for slot in 0..8 {
            let controller = self
                .arena
                .original_model_controller(self.model)?
                .ok_or(ModelError::UnsupportedActiveModelController(self.model))?;
            let binding = controller
                .evaluator(id)
                .ok_or(Error::Interpolator(TickError::MissingEvaluator(id)))?
                .bindings[slot];
            let clock = &controller.state().slots[slot];
            let flags = u32::from(binding.flags);
            if !clock.enabled || flags & (ANIMF_NOTE | ANIMF_NOTE_STRING) == 0 {
                continue;
            }
            let unsupported = |feature| OwnedInterpolatorTick::unsupported(id, slot, feature);
            // Legacy resources can carry flags without a retained key owner.
            let key = controller
                .driver_animation(slot)
                .ok_or_else(|| unsupported("note callback/resource owner"))?;
            let Some(interval) = NoteInterval::reached(clock) else {
                continue;
            };
            let mask = if flags & ANIMF_NOTE_STRING != 0 {
                LS3D_CALLBACK_NOTE_STRING
            } else {
                LS3D_CALLBACK_NOTE
            };
            if self
                .arena
                .graph
                .state(frame)
                .map_err(ModelError::from)?
                .flags
                & mask
                == 0
            {
                continue;
            }
            let mut next = 0;
            loop {
                let track = self
                    .arena
                    .animation_sets
                    .get(key)
                    .map_err(|_| Error::Interpolator(TickError::MissingAnimationSet { slot }))?
                    .anims()
                    .and_then(|anims| anims.get(binding.track_index))
                    .and_then(|anim| anim.note_keys())
                    .ok_or_else(|| unsupported("missing or truncated note track"))?;
                let Some((index, &time)) = track
                    .times
                    .iter()
                    .enumerate()
                    .skip(next)
                    .find(|&(_, &time)| interval.contains(time))
                else {
                    break;
                };
                let numbers = track
                    .numbers
                    .ok_or_else(|| unsupported("string note callback owner"))?;
                let note = ModelNote {
                    frame,
                    token: self
                        .arena
                        .callbacks
                        .get(frame)
                        .ok_or_else(|| unsupported("note callback/resource owner"))?,
                    value: u32::from(numbers[index]),
                    time_ms: u32::from(time) * ANIM_TIME_UNIT as u32,
                };
                let sink = self
                    .notes
                    .as_deref_mut()
                    .ok_or_else(|| unsupported("note callback/resource owner"))?;
                sink.on_note(self.arena, note)
                    .map_err(|message| Error::Note {
                        evaluator: id,
                        slot,
                        value: note.value,
                        time_ms: note.time_ms,
                        message,
                    })?;
                next = index + 1;
            }
        }
        Ok(())
    }
}

impl ModelArena {
    pub(crate) fn tick_blended_model_with_notes(
        &mut self,
        model: ModelKey,
        delta: i32,
        notes: &mut dyn ModelNoteSink,
    ) -> Result<bool, Error> {
        self.tick_model_animation_inner(model, delta, true, Some(notes))
    }
}
