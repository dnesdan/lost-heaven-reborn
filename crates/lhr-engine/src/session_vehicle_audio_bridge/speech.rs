//! Speech ownership shared by the recorder, the script queue and the PCM bridge.
#![forbid(unsafe_code)]

use super::{mafia_music, GameplayAudioBridge};
use crate::runtime_audio::{AudioError, DeviceAudioOutput, VoiceMix, VoiceStop};
use crate::script_scheduler::{ActorReferenceId, FrameReferenceId};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Speaker {
    Human(ActorReferenceId),
    Model(FrameReferenceId),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum SpeechOwner {
    Script(ActorReferenceId),
    Recording {
        channel: Option<usize>,
        speaker: Option<Speaker>,
    },
}

impl SpeechOwner {
    pub(crate) fn speaker(self) -> Option<Speaker> {
        match self {
            Self::Script(actor) => Some(Speaker::Human(actor)),
            Self::Recording { speaker, .. } => speaker,
        }
    }
}

/// The bridge publishes its actual cursor once per mixed block. Finishing a
/// clip leaves its submitted samples audible. Only an explicit stop retracts them.
#[derive(Clone, Debug)]
pub(crate) struct SpeechPlayback {
    pub(crate) owner: SpeechOwner,
    pub(crate) stop: VoiceStop,
    mixed_frames: Arc<AtomicUsize>,
    frames: usize,
}

impl PartialEq for SpeechPlayback {
    fn eq(&self, other: &Self) -> bool {
        self.owner == other.owner && Arc::ptr_eq(&self.mixed_frames, &other.mixed_frames)
    }
}

impl SpeechPlayback {
    pub(crate) fn position_ms(&self) -> Option<u32> {
        let frame = self.mixed_frames.load(Ordering::Acquire);
        (frame < self.frames)
            .then(|| (frame as u64 * 1000 / u64::from(mafia_music::MUSIC_SAMPLE_RATE)) as u32)
    }

    pub(crate) fn duration_ms(&self) -> u32 {
        (self.frames as u64 * 1000).div_ceil(u64::from(mafia_music::MUSIC_SAMPLE_RATE)) as u32
    }

    pub(super) fn advance_to(&self, frame: usize) {
        self.mixed_frames.store(frame, Ordering::Release);
    }

    pub(super) fn finish(&self) {
        self.advance_to(self.frames);
    }
}

impl GameplayAudioBridge {
    pub(crate) fn play_speech(
        &mut self,
        installation: &lhr_assets::Installation,
        path: &str,
        owner: SpeechOwner,
        stop: VoiceStop,
    ) -> Result<Option<SpeechPlayback>, String> {
        if stop.stopped() || !self.play_voice_from_installation(installation, path, 1.0)? {
            return Ok(None);
        }
        let speech = SpeechPlayback {
            owner,
            stop,
            mixed_frames: Arc::default(),
            frames: self.voice_pcm.len() / 2,
        };
        self.speech = Some(speech.clone());
        Ok(Some(speech))
    }

    /// Also used on Escape, before the next simulation or mixer tick.
    pub fn discard_stopped_speech(&mut self) {
        if self
            .speech
            .as_ref()
            .is_some_and(|speech| speech.stop.stopped())
        {
            self.clear_voice();
        }
    }

    fn mix_device_block(&mut self, samples: &mut [f32]) -> Option<VoiceMix> {
        self.discard_stopped_speech();
        let mut voice = self.speech.as_ref().map(|speech| VoiceMix {
            stop: speech.stop.clone(),
            without_voice: Vec::with_capacity(samples.len() / 2),
        });
        self.mix_audio_block(samples, voice.as_mut());
        voice
    }

    /// Preserve a removable speech layer up to the device callback, even when
    /// the voice cursor has already reached the end of the clip.
    pub fn mix_to_device(
        &mut self,
        samples: &mut [f32],
        output: &mut DeviceAudioOutput,
    ) -> Result<(), AudioError> {
        let voice = self.mix_device_block(samples);
        output.push_with_voice(samples, voice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelling_clipped_speech_preserves_unducked_music_sfx_and_spatial_clocks() {
        let mut bridge = GameplayAudioBridge::default();
        bridge.set_volume_levels(1.0, 1.0);
        bridge.set_music_pcm(vec![0.4, -0.5, 0.3, -0.25, 0.5, 0.2], 0.8);
        bridge.set_spatial_distances(Some(2.0), Some(5.0), Some(3.0));
        let mut baseline = bridge.clone();
        let mut samples = [0.25, -0.25, 0.1, 0.2, 0.35, -0.1, 0.1, -0.3];
        let mut expected = samples;
        baseline.mix_music_into(&mut expected);

        let stop = VoiceStop::default();
        bridge.play_voice_pcm([1.0, -1.0].repeat(2), 1.5);
        bridge.speech = Some(SpeechPlayback {
            owner: SpeechOwner::Recording {
                channel: Some(3),
                speaker: None,
            },
            stop: stop.clone(),
            mixed_frames: Arc::default(),
            frames: 2,
        });
        let block = bridge.mix_device_block(&mut samples).unwrap();
        assert_eq!(samples[0], 1.0);
        assert_eq!(samples[1], -1.0);
        assert!(!bridge.has_voice());
        assert!(!block.stop.stopped());
        stop.stop();
        assert!(block.stop.stopped());
        assert_eq!(
            block.without_voice.as_slice(),
            expected[..4].as_chunks::<2>().0
        );
        assert_eq!(samples[4..], expected[4..]);
        assert_eq!(bridge.music_cursor, baseline.music_cursor);
        assert_eq!(bridge.spatial_sample_index, baseline.spatial_sample_index);
    }
}
