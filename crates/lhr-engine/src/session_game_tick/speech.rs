//! Resolve queued speech against live actor and frame incarnations at playback.
#![forbid(unsafe_code)]

use super::{
    actor_frame_name, is_lip_sync_jaw_frame_name, trim_nul_and_local_name, ActorVtable, FrameKey,
    FrameKind, FrameReferenceId, GameplayAudioBridge, MissionLoadSession, MAX_LOOKUP_VISITS,
};
use crate::dabing::SpeechClock;
use crate::runtime_audio::VoiceStop;
use crate::session_vehicle_audio_bridge::speech::{Speaker, SpeechOwner, SpeechPlayback};

#[derive(Clone, Debug, PartialEq)]
pub(super) struct ActiveSpeech {
    pub(super) playback: SpeechPlayback,
    pub(super) channel: usize,
    pub(super) root: Option<FrameReferenceId>,
    pub(super) target: Option<FrameReferenceId>,
}

impl ActiveSpeech {
    pub(super) fn clock(&self) -> SpeechClock {
        SpeechClock {
            channel: self.channel,
            position_ms: self.playback.position_ms(),
        }
    }
}

impl MissionLoadSession {
    fn live_speaker(&self, speaker: Speaker) -> bool {
        let Speaker::Human(actor) = speaker else {
            return self.speaker_root(speaker).is_some();
        };
        self.loader.as_ref().is_some_and(|loader| {
            loader.content.actors.world.state(actor).is_ok_and(|state| {
                !state.get_dead()
                    && matches!(
                        state.vtable,
                        ActorVtable::Player | ActorVtable::Human | ActorVtable::Entity
                    )
            })
        })
    }

    fn speech_frame(&self, reference: FrameReferenceId) -> Option<FrameKey> {
        let frame = FrameKey(reference.identity());
        (self.arena.frame(frame).is_ok() && self.arena.lookup_reference(frame) == reference)
            .then_some(frame)
    }

    pub(super) fn speaker_root(&self, speaker: Speaker) -> Option<FrameKey> {
        match speaker {
            Speaker::Human(actor) => self.resolve_live_actor_frame(actor),
            Speaker::Model(frame) => self.speech_frame(frame),
        }
    }

    fn under_speaker(&self, root: FrameKey, mut target: FrameKey) -> bool {
        for _ in 0..MAX_LOOKUP_VISITS {
            if target == root {
                return true;
            }
            if self
                .arena
                .state(target)
                .is_ok_and(|s| s.kind == FrameKind::Model)
            {
                return false;
            }
            let Some(parent) = self.arena.links(target).ok().and_then(|links| links.parent) else {
                break;
            };
            target = parent;
        }
        false
    }

    /// Prefer the human's own base or the model's named base. The legacy
    /// alternate morph/jaw fallback stays inside this speaker's model.
    pub(super) fn speech_targets(
        &self,
        speaker: Speaker,
        root: FrameKey,
    ) -> (Option<FrameKey>, Option<FrameKey>) {
        // mafia-re 2a0d9f5 game/ui/g_dabing.cpp:65-79,155-167.
        let morph = |frame| {
            self.arena.morph_level_count(frame).unwrap_or(0) > 0
                && self.arena.morph_region_count(frame).unwrap_or(0) > 0
        };
        if let Speaker::Human(actor) = speaker {
            let base = self
                .loader
                .as_ref()
                .and_then(|loader| loader.content.actors.world.human(actor).ok())
                .and_then(|human| human.base_frame())
                .and_then(|frame| self.speech_frame(frame));
            if let Some(frame) =
                base.filter(|&frame| self.under_speaker(root, frame) && morph(frame))
            {
                return (Some(frame), None);
            }
        }
        let mut face = None;
        let mut jaw = None;
        let mut stack = vec![root];
        let mut visited = std::collections::HashSet::new();
        while let Some(frame) = stack.pop() {
            if !visited.insert(frame.0) || visited.len() > MAX_LOOKUP_VISITS {
                break;
            }
            if frame != root
                && self
                    .arena
                    .state(frame)
                    .is_ok_and(|s| s.kind == FrameKind::Model)
            {
                // Linked actors, props and equipment have their own model roots.
                continue;
            }
            let name = actor_frame_name(&self.arena, frame);
            if morph(frame) {
                if trim_nul_and_local_name(name).eq_ignore_ascii_case(b"base") {
                    return (Some(frame), None);
                }
                face.get_or_insert(frame);
            } else if is_lip_sync_jaw_frame_name(name) {
                jaw.get_or_insert(frame);
            }
            if let Ok(links) = self.arena.links(frame) {
                let mut child = links.child;
                while let Some(next) = child {
                    if stack.len() >= MAX_LOOKUP_VISITS {
                        break;
                    }
                    stack.push(next);
                    child = self.arena.links(next).ok().and_then(|l| l.next);
                }
            }
        }
        (face, jaw)
    }

    pub(super) fn speech_target_live(&self, active: &ActiveSpeech) -> bool {
        let Some(target) = active.target else {
            return true;
        };
        let Some(root) = active.root.and_then(|frame| self.speech_frame(frame)) else {
            return false;
        };
        self.speech_frame(target)
            .is_some_and(|frame| self.under_speaker(root, frame))
    }

    pub(super) fn reconcile_speech(&mut self) {
        let Some(active) = self.gameplay_tick.active_speech.as_ref() else {
            return;
        };
        // mafia-re 2a0d9f5 game/ui/g_dabing.cpp:192-224. A recycled frame
        // must never receive the old speaker's animation or its reset writes.
        let speaker = active.playback.owner.speaker();
        let missing = speaker.is_some_and(|speaker| !self.live_speaker(speaker))
            || active.root.is_some_and(|root| {
                speaker
                    .and_then(|s| self.speaker_root(s))
                    .map(|key| self.arena.lookup_reference(key))
                    != Some(root)
            });
        if missing || !self.speech_target_live(active) {
            active.playback.stop.stop();
        }
        if active.playback.stop.stopped() {
            self.reset_lip_sync_state();
        }
    }

    pub(crate) fn stop_recording_speech(&mut self) {
        self.gameplay_tick.cutscene_host.stop_recording_voices();
        self.reconcile_speech();
    }

    /// Start one decoded line in the host's existing voice slot. Both the
    /// interactive and capture paths drain this same recording/script queue.
    pub fn play_pending_speech(&mut self, bridge: &mut GameplayAudioBridge) -> bool {
        self.reconcile_speech();
        bridge.discard_stopped_speech();
        if bridge.has_voice()
            || self
                .gameplay_tick
                .dabing_owner
                .bridge_channel(None)
                .is_none()
        {
            return false;
        }
        loop {
            let (path, owner, stop) =
                if let Some(recorded) = self.gameplay_tick.cutscene_host.pop_recording_voice() {
                    recorded
                } else {
                    let Some((actor, speech)) = self.pop_staged_speech() else {
                        return false;
                    };
                    // mafia-re 2a0d9f5 game/mission/C_program.cpp:5230-5245.
                    // An unresolved or dead actor cannot donate a line to the player.
                    let Some(actor) = actor else {
                        continue;
                    };
                    (
                        format!("sounds/{speech:08}.wav"),
                        SpeechOwner::Script(actor),
                        VoiceStop::default(),
                    )
                };
            // A bound recorder line may also wait behind another channel.
            // Unbound narration can play without a face.
            if owner
                .speaker()
                .is_some_and(|speaker| !self.live_speaker(speaker))
            {
                continue;
            }
            let playback = match bridge.play_speech(&self.installation, &path, owner, stop) {
                Ok(Some(playback)) => playback,
                Ok(None) => continue,
                Err(error) => {
                    eprintln!("Cannot decode speech {path}: {error}");
                    continue;
                }
            };
            let stem = path.rsplit(['/', '\\']).next().unwrap_or(&path);
            self.start_speaker_lip_sync(stem, owner.speaker(), Some(playback));
            return true;
        }
    }
}
