//! Volume commands borrow a scene sound. Only SOUNDFADE can switch it on.
//! Neither command allocates a source or a numbered C_game effect.
#![forbid(unsafe_code)]

use super::{
    audio_error, audio_owner, frame_key, FrameKind, FrameReferenceId, ModelArena, SoundBinding,
    SpatialSounds,
};
use crate::native_precision;
use crate::original_program::{RuntimeView, ScriptSoundFade};

impl SoundBinding {
    fn for_volume(arena: &ModelArena, reference: FrameReferenceId) -> Result<Option<Self>, String> {
        let frame = frame_key(arena, reference)?;
        let state = arena
            .state(frame)
            .map_err(|error| format!("script sound GetType: {error:?}"))?;
        if state.kind != FrameKind::Sound {
            return Ok(None);
        }
        let key = arena
            .sound_key(frame)
            .map_err(|error| format!("script sound owner: {error:?}"))?;
        Self::new(arena, key).map(Some)
    }
}

// mafia-re 2a0d9f5 game/mission/C_program.cpp:7656-7664 (`CMD_SOUND_GETVOLUME` 325):
// reads the live volume from `I3D_sound` when `reference` is `FrameKind::Sound`,
// or returns `None` for non-sound / unavailable frames so the script register stays untouched.
pub(crate) fn get_volume(arena: &ModelArena, reference: FrameReferenceId) -> Option<f32> {
    let binding = SoundBinding::for_volume(arena, reference).ok()??;
    audio_owner(arena).ok()?.sound_volume(&binding.id).ok()
}

// mafia-re 2a0d9f5 game/mission/C_program.cpp:7665-7685 (GAME RVA 0x776bc).
// The type check precedes even an in-range float register read. SetVolume
// alone leaves both the frame switch and the playback cursor untouched.
pub(in super::super) fn set_volume(
    arena: &ModelArena,
    reference: FrameReferenceId,
    fields: RuntimeView<'_>,
) -> Result<(), String> {
    let Some(binding) = SoundBinding::for_volume(arena, reference)? else {
        return Ok(());
    };
    let volume = fields.sound_volume()?;
    audio_owner(arena)?
        .set_sound_volume(&binding.id, volume)
        .map_err(audio_error)
}

impl SpatialSounds {
    // mafia-re 2a0d9f5 game/mission/C_program.cpp:3735-3755,
    // ls3df/I3D/frames/I3d_sound.h:83-88 and I3d_frame.cpp:934-953.
    // Update is the frame operation. SetOn(true) defers the voice start
    // until the ordinary mixer update, without restarting an active sound.
    pub(in super::super) fn fade_volume(
        &mut self,
        arena: &mut ModelArena,
        fade: ScriptSoundFade,
        elapsed: u32,
    ) -> Result<(), String> {
        let Some(reference) = fade.frame else {
            return Ok(());
        };
        let Some(binding) = SoundBinding::for_volume(arena, reference)? else {
            return Ok(());
        };
        let volume = interpolated_volume(fade, elapsed);
        let frame = binding.key.frame();
        let audio = audio_owner(arena)?;
        if !arena
            .graph
            .frame_is_on(frame)
            .map_err(|error| format!("SOUNDFADE IsOn: {error:?}"))?
        {
            binding.set_on(arena, &audio, true, false)?;
            // Only a playback this script started belongs to its teardown.
            self.track_borrowed(&binding);
        }
        audio
            .set_sound_volume(&binding.id, volume)
            .map_err(audio_error)?;
        arena
            .update_frame(frame)
            .map_err(|error| format!("SOUNDFADE Update: {error:?}"))?;
        binding.sync(arena, &audio)
    }
}

// GAME RVA 0x6e7dc..0x6e80b. The unsigned clock is loaded exactly, then
// divided by a signed dword. Cap only the upper end of the ratio. PC24/RN
// rounds after each operation with a wide exponent until the final store.
fn interpolated_volume(fade: ScriptSoundFade, elapsed: u32) -> f32 {
    let ratio = native_precision::pc24_integer_ratio(i64::from(elapsed), fade.duration_ms);
    let t = if ratio > 1.0 { 1.0 } else { f64::from(ratio) };
    let start = f64::from(f32::from_bits(fade.from_vol_bits));
    let end = f64::from(f32::from_bits(fade.to_vol_bits));
    let difference = pc24(end - start);
    let scaled = pc24(difference * t);
    let volume = pc24(scaled + start);
    let stored = volume as f32;
    if difference.is_finite() {
        native_precision::record_wide_pc24_sub(end, start, difference);
    }
    if scaled.is_finite() {
        native_precision::record_wide_pc24_mul(difference, t, scaled);
        native_precision::record_wide_pc24_add(scaled, start, volume);
        native_precision::record_binary32_store(volume, stored);
    }
    stored
}

// Two PC24 operands have an exact binary64 product. For sums, all bits
// relevant at a PC24 midpoint fit in binary64, even after cancellation.
// The exponent range here is bounded by the f32 endpoints and u32 clock.
fn pc24(value: f64) -> f64 {
    if !value.is_finite() {
        return value;
    }
    let bits = value.to_bits();
    let halfway = 1u64 << 28;
    let odd = (bits >> 29) & 1;
    f64::from_bits((bits + (halfway - 1) + odd) & !((1u64 << 29) - 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(elapsed: u32, duration_ms: i32, from: f32, to: f32) -> f32 {
        interpolated_volume(
            ScriptSoundFade {
                frame: None,
                duration_ms,
                from_vol_bits: from.to_bits(),
                to_vol_bits: to.to_bits(),
            },
            elapsed,
        )
    }

    #[test]
    fn sound_fade_uses_the_integer_ratio_then_separate_pc24_operations() {
        let mut precision = native_precision::Pc24PrecisionState::new(false);
        precision.run(|| {
            assert_eq!(sample(1, 2, f32::MAX, -f32::MAX), 0.0);
            assert_eq!(sample(2, -4, 0.0, 1.0), -0.5);
            assert_eq!(sample(1, 0, 0.5, 1.5), 1.5);
        });
        assert!(!precision.precision_raised());
        let ratio = precision.run(|| sample(16_777_216, 16_777_217, 0.0, 1.0));
        assert_eq!(ratio.to_bits(), 0x3f7f_ffff);
        assert!(precision.precision_raised());
        assert!(sample(0, 0, 0.0, 1.0).is_nan());
        // Even after the deadline the final sample is arithmetic, not a
        // direct copy of the endpoint. The subtraction loses the small term.
        assert_eq!(sample(2, 1, 33_554_432.0, 1.0), 0.0);
    }
}
