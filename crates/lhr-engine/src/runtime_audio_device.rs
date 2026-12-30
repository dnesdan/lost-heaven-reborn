//! Native output of already mixed PCM through CPAL (ALSA/CoreAudio).
//! The device consumes queued samples; it never advances gameplay's mixer.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SizedSample};

use super::{AudioError, Result};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceAudioStatus {
    pub pushed_frames: u64,
    pub played_frames: u64,
    pub underflow_frames: u64,
    pub discarded_frames: u64,
    pub queued_frames: usize,
    pub stream_error: Option<String>,
}

/// One script line or recorder channel lifetime, including any queued PCM.
#[derive(Clone, Debug, Default)]
pub(crate) struct VoiceStop(Arc<AtomicBool>);

impl PartialEq for VoiceStop {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl VoiceStop {
    pub(crate) fn stop(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub(crate) fn stopped(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

/// The prefix that contained speech, mixed without that voice or its ducking.
/// Subtracting a voice after clipping cannot recover these samples.
pub(crate) struct VoiceMix {
    pub(crate) stop: VoiceStop,
    pub(crate) without_voice: Vec<[f32; 2]>,
}

#[derive(Default)]
struct Queue {
    samples: VecDeque<[f32; 2]>,
    voices: VecDeque<(u64, VoiceMix)>,
    status: DeviceAudioStatus,
}

impl Queue {
    fn append(&mut self, samples: &[f32], voice: Option<VoiceMix>) {
        // Retire completed blocks on the producer, outside the audio callback.
        let first = self.status.pushed_frames - self.samples.len() as u64;
        self.voices.retain(|(start, mix)| {
            !mix.without_voice.is_empty()
                && start.saturating_add(mix.without_voice.len() as u64) > first
        });
        if let Some(mix) = voice.filter(|mix| !mix.without_voice.is_empty()) {
            self.voices.push_back((self.status.pushed_frames, mix));
        }
        self.samples
            .extend(samples.as_chunks::<2>().0.iter().copied());
        self.status.pushed_frames = self
            .status
            .pushed_frames
            .saturating_add((samples.len() / 2) as u64);
    }

    fn remove_stopped_voices(&mut self) {
        let first = self.status.pushed_frames - self.samples.len() as u64;
        for (start, mix) in &mut self.voices {
            if !mix.stop.stopped() || mix.without_voice.is_empty() {
                continue;
            }
            let consumed = first.saturating_sub(*start) as usize;
            let offset = start.saturating_sub(first) as usize;
            for (i, sample) in mix.without_voice.iter().skip(consumed).enumerate() {
                self.samples[offset + i] = *sample;
            }
            mix.without_voice.clear();
        }
    }
}

pub struct DeviceAudioOutput {
    stream: cpal::Stream,
    queue: Arc<Mutex<Queue>>,
    sample_rate: u32,
    started: bool,
    device_name: String,
}

impl DeviceAudioOutput {
    /// Uses the requested rate so capture and device consume identical PCM.
    /// Missing devices and unsupported formats are explicit errors.
    pub fn open_default(sample_rate: u32) -> Result<Self> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| AudioError("no native audio output device".into()))?;
        let device_name = device
            .name()
            .map_err(|e| AudioError(format!("audio device name: {e}")))?;
        let supported = device
            .supported_output_configs()
            .map_err(|e| AudioError(format!("audio device formats: {e}")))?;
        let mut candidates: Vec<_> = supported
            .filter(|c| {
                c.channels() >= 1
                    && c.channels() <= 8
                    && c.min_sample_rate().0 <= sample_rate
                    && c.max_sample_rate().0 >= sample_rate
                    && matches!(
                        c.sample_format(),
                        cpal::SampleFormat::F32 | cpal::SampleFormat::I16 | cpal::SampleFormat::U16
                    )
            })
            .collect();
        candidates.sort_by_key(|c| {
            (
                c.channels() != 2,
                c.sample_format() != cpal::SampleFormat::F32,
                c.channels(),
            )
        });
        let supported = candidates
            .into_iter()
            .next()
            .ok_or_else(|| {
                AudioError(format!(
                    "native audio device does not support {sample_rate} Hz PCM"
                ))
            })?
            .with_sample_rate(cpal::SampleRate(sample_rate));
        let format = supported.sample_format();
        let config: cpal::StreamConfig = supported.into();
        let queue = Arc::new(Mutex::new(Queue {
            samples: VecDeque::with_capacity(sample_rate as usize * 2),
            ..Queue::default()
        }));
        let stream = match format {
            cpal::SampleFormat::F32 => build::<f32>(&device, &config, queue.clone()),
            cpal::SampleFormat::I16 => build::<i16>(&device, &config, queue.clone()),
            cpal::SampleFormat::U16 => build::<u16>(&device, &config, queue.clone()),
            _ => unreachable!(),
        }?;
        Ok(Self {
            stream,
            queue,
            sample_rate,
            started: false,
            device_name,
        })
    }

    pub fn device_name(&self) -> &str {
        &self.device_name
    }

    /// Queues up to two seconds; overflow is reported rather than dropping PCM
    /// and allowing a capture to conceal a broken live output path.
    pub fn push(&mut self, samples: &[f32]) -> Result<()> {
        self.push_with_voice(samples, None)
    }

    pub(crate) fn push_with_voice(
        &mut self,
        samples: &[f32],
        voice: Option<VoiceMix>,
    ) -> Result<()> {
        if !samples.len().is_multiple_of(2)
            || !samples.iter().all(|s| s.is_finite())
            || voice.as_ref().is_some_and(|mix| {
                mix.without_voice.len() > samples.len() / 2
                    || !mix.without_voice.iter().flatten().all(|s| s.is_finite())
            })
        {
            return Err(AudioError("invalid PCM for native audio output".into()));
        }
        let mut queue = self
            .queue
            .lock()
            .map_err(|_| AudioError("audio output queue poisoned".into()))?;
        if let Some(error) = &queue.status.stream_error {
            return Err(AudioError(format!("native audio stream: {error}")));
        }
        if queue.samples.len().saturating_add(samples.len() / 2) > self.sample_rate as usize * 2 {
            return Err(AudioError("native audio queue exceeded two seconds".into()));
        }
        queue.append(samples, voice);
        drop(queue);
        if !self.started {
            self.stream
                .play()
                .map_err(|e| AudioError(format!("start native audio stream: {e}")))?;
            self.started = true;
        }
        Ok(())
    }

    pub fn status(&self) -> Result<DeviceAudioStatus> {
        let queue = self
            .queue
            .lock()
            .map_err(|_| AudioError("audio output queue poisoned".into()))?;
        let mut status = queue.status.clone();
        status.queued_frames = queue.samples.len();
        Ok(status)
    }

    /// A reload discards queued frames from the released car explicitly.
    pub fn clear_queue(&mut self) -> Result<usize> {
        let mut queue = self
            .queue
            .lock()
            .map_err(|_| AudioError("audio output queue poisoned".into()))?;
        let discarded = queue.samples.len();
        queue.samples.clear();
        queue.voices.clear();
        queue.status.discarded_frames = queue
            .status
            .discarded_frames
            .saturating_add(discarded as u64);
        Ok(discarded)
    }
}

impl Drop for DeviceAudioOutput {
    fn drop(&mut self) {
        if self.started {
            let _ = self.stream.pause();
            self.started = false;
        }
    }
}

fn build<T: Sample + SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    queue: Arc<Mutex<Queue>>,
) -> Result<cpal::Stream> {
    let channels = usize::from(config.channels);
    let errors = queue.clone();
    device
        .build_output_stream(
            config,
            move |output: &mut [T], _| {
                let Ok(mut queue) = queue.lock() else {
                    output.fill(T::from_sample(0.0));
                    return;
                };
                queue.remove_stopped_voices();
                for frame in output.chunks_mut(channels) {
                    let pcm = match queue.samples.pop_front() {
                        Some(pcm) => {
                            queue.status.played_frames =
                                queue.status.played_frames.saturating_add(1);
                            pcm
                        }
                        None => {
                            queue.status.underflow_frames =
                                queue.status.underflow_frames.saturating_add(1);
                            [0.0, 0.0]
                        }
                    };
                    if channels == 1 {
                        frame[0] = T::from_sample((pcm[0] + pcm[1]) * 0.5);
                    } else {
                        frame[0] = T::from_sample(pcm[0]);
                        frame[1] = T::from_sample(pcm[1]);
                        for channel in &mut frame[2..] {
                            *channel = T::from_sample(0.0);
                        }
                    }
                }
            },
            move |error| {
                if let Ok(mut queue) = errors.lock() {
                    queue.status.stream_error = Some(error.to_string());
                }
            },
            None,
        )
        .map_err(|e| AudioError(format!("create native audio stream: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stopping_submitted_speech_restores_only_its_unplayed_frames() {
        let mut queue = Queue::default();
        let recording = VoiceStop::default();
        let script = VoiceStop::default();
        queue.append(&[0.1; 2], None);
        queue.append(
            &[0.9; 6],
            Some(VoiceMix {
                stop: recording.clone(),
                without_voice: vec![[0.2; 2], [0.3; 2], [0.4; 2]],
            }),
        );
        queue.append(&[0.5; 2], None);
        queue.append(
            &[0.8; 4],
            Some(VoiceMix {
                stop: script.clone(),
                without_voice: vec![[0.6; 2]],
            }),
        );
        assert_eq!(queue.samples.pop_front(), Some([0.1; 2]));
        assert_eq!(queue.samples.pop_front(), Some([0.9; 2]));
        recording.stop();
        queue.remove_stopped_voices();
        queue.remove_stopped_voices();
        assert_eq!(
            queue.samples.iter().copied().collect::<Vec<_>>(),
            [[0.3; 2], [0.4; 2], [0.5; 2], [0.8; 2], [0.8; 2]]
        );
        assert_eq!(queue.status.pushed_frames, 7);
        assert_eq!(queue.status.discarded_frames, 0);
        queue.append(&[0.7; 2], None);
        assert_eq!(queue.voices.len(), 1);
        script.stop();
        queue.remove_stopped_voices();
        assert_eq!(queue.samples[3], [0.6; 2]);
        assert_eq!(queue.samples[4], [0.8; 2]);
        assert_eq!(queue.samples[5], [0.7; 2]);
    }
}
