//! Recorder channel bindings and the lifetime of lines handed to the audio host.
#![forbid(unsafe_code)]

use super::{
    CutsceneDabingItem, FrameId, FrameKey, LiveCutsceneHostAdapter, SessionCutsceneHost,
    ACTOR_ACTOR, ACTOR_ENTITY, ACTOR_HUMAN, ACTOR_PLAYER, MAX_PENDING_VOICE_PATHS,
};
use crate::dabing::NUM_DABING_CHANELS;
use crate::frame_transform::FrameKind;
use crate::runtime_audio::VoiceStop;
use crate::session_vehicle_audio_bridge::speech::{Speaker, SpeechOwner};
use std::collections::VecDeque;

#[derive(Clone, Debug, Default, PartialEq)]
struct Channel {
    speaker: Option<Speaker>,
    playback: Option<VoiceStop>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct PendingLine {
    channel: usize,
    speaker: Option<Speaker>,
    speech: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct RecordingVoices {
    channels: Box<[Channel; NUM_DABING_CHANELS]>,
    // Keep the public path FIFO compatible with path-only callers. Only lines
    // from a recorder hook carry a binding, captured when the line was queued.
    bindings: VecDeque<Option<PendingLine>>,
    unbound: Option<VoiceStop>,
}

fn channel(index: i32) -> Option<usize> {
    usize::try_from(index)
        .ok()
        .filter(|&i| i < NUM_DABING_CHANELS)
}

impl SessionCutsceneHost {
    fn sync_path_bindings(&mut self) {
        if self.voices.bindings.len() != self.pending_voice_paths.len() {
            // A legacy caller changed the public path list directly. Never
            // carry an old speaker over to an unidentified replacement.
            self.voices.bindings.clear();
            self.voices
                .bindings
                .resize(self.pending_voice_paths.len(), None);
        }
    }

    fn enqueue_voice(&mut self, path: String, line: Option<PendingLine>) {
        if path.trim().is_empty() {
            return;
        }
        self.sync_path_bindings();
        while self.pending_voice_paths.len() >= MAX_PENDING_VOICE_PATHS {
            self.pending_voice_paths.pop_front();
            self.voices.bindings.pop_front();
        }
        self.pending_voice_paths.push_back(path);
        self.voices.bindings.push_back(line);
    }

    /// Enqueue an unbound recording voice. A path alone never implies the player.
    pub fn push_voice_path(&mut self, path: String) {
        self.enqueue_voice(path, None);
    }

    /// Pop a path for consumers that do not play through the gameplay bridge.
    pub fn pop_voice_path(&mut self) -> Option<String> {
        self.sync_path_bindings();
        self.voices.bindings.pop_front();
        self.pending_voice_paths.pop_front()
    }

    pub(crate) fn pop_recording_voice(&mut self) -> Option<(String, SpeechOwner, VoiceStop)> {
        self.sync_path_bindings();
        let path = self.pending_voice_paths.pop_front()?;
        let line = self.voices.bindings.pop_front().flatten().filter(|line| {
            path.strip_prefix("sounds/")
                .and_then(|name| name.strip_suffix(".wav"))
                .and_then(|stem| stem.parse::<u32>().ok())
                == Some(line.speech)
        });
        let stop = match line {
            Some(line) => &mut self.voices.channels[line.channel].playback,
            None => &mut self.voices.unbound,
        };
        let owner = SpeechOwner::Recording {
            channel: line.map(|line| line.channel),
            speaker: line.and_then(|line| line.speaker),
        };
        if stop.as_ref().is_some_and(VoiceStop::stopped) {
            *stop = None;
        }
        Some((path, owner, stop.get_or_insert_default().clone()))
    }

    fn stop_channel(&mut self, index: usize) {
        // mafia-re 2a0d9f5 game/ui/g_dabing.cpp:434-445. Only this channel's
        // own voice is stopped. Scene sounds are outside the recording FIFO.
        if let Some(stop) = self.voices.channels[index].playback.take() {
            stop.stop();
        }
        self.sync_path_bindings();
        for i in (0..self.voices.bindings.len()).rev() {
            if self.voices.bindings[i].is_some_and(|line| line.channel == index) {
                self.voices.bindings.remove(i);
                self.pending_voice_paths.remove(i);
            }
        }
    }

    pub(crate) fn stop_recording_voices(&mut self) {
        // Close also releases the voice channels (mafia-re 2a0d9f5
        // game/mission/C_recorder.cpp:1973 and game/ui/g_dabing.cpp:122-151).
        for channel in self.voices.channels.iter_mut() {
            if let Some(stop) = channel.playback.take() {
                stop.stop();
            }
            channel.speaker = None;
        }
        if let Some(stop) = self.voices.unbound.take() {
            stop.stop();
        }
        self.pending_voice_paths.clear();
        self.voices.bindings.clear();
    }
}

impl LiveCutsceneHostAdapter<'_> {
    fn recording_speaker(&self, name: &str) -> Option<Speaker> {
        let binding = self.binding(self.find_actor_by_frame_name(name)?)?;
        let frame = binding.frame_key?;
        if self.arena.state(frame).ok()?.kind != FrameKind::Model {
            return None;
        }
        match binding.actor_type {
            ACTOR_PLAYER | ACTOR_HUMAN | ACTOR_ENTITY => binding.world_actor.map(Speaker::Human),
            ACTOR_ACTOR => Some(Speaker::Model(self.arena.lookup_reference(frame))),
            _ => None,
        }
    }

    pub(super) fn recording_item(&mut self, item: &CutsceneDabingItem) {
        // mafia-re 2a0d9f5 game/ui/g_dabing.cpp:692-732, g_dabing.h:98-102.
        // Speaker and gaze records are controls, never WAV identifiers.
        let Some(index) = channel(item.chanel) else {
            return;
        };
        match item.speech {
            0 | 0xffff_fffd..=u32::MAX => {}
            1 => {
                if let Some(speaker) = self.recording_speaker(&item.frame_name_str()) {
                    self.host.voices.channels[index].speaker = Some(speaker);
                }
            }
            speech => self.enqueue_speech(item.chanel, speech),
        }
    }

    pub(super) fn stop_speech(&mut self, chanel: i32) {
        if let Some(index) = channel(chanel) {
            self.host.stop_channel(index);
        }
    }

    pub(super) fn set_speech_model(&mut self, chanel: i32, frame: Option<FrameId>) {
        // mafia-re 2a0d9f5 game/mission/C_recorder.cpp:2450-2455.
        let Some(index) = channel(chanel) else { return };
        if let Some(model) = frame.map(FrameKey).filter(|&key| {
            self.arena
                .state(key)
                .is_ok_and(|s| s.kind == FrameKind::Model)
        }) {
            self.host.voices.channels[index].speaker =
                Some(Speaker::Model(self.arena.lookup_reference(model)));
        }
    }

    pub(super) fn enqueue_speech(&mut self, chanel: i32, speech: u32) {
        let Some(index) = channel(chanel) else { return };
        self.host.stop_channel(index);
        if let Some(path) = self.resolve_existing_voice_path(speech) {
            let line = PendingLine {
                channel: index,
                speaker: self.host.voices.channels[index].speaker,
                speech,
            };
            self.host.enqueue_voice(path, Some(line));
        }
    }
}
