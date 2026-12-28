//! Resolve queued speech against live actor and frame incarnations at playback.
#![forbid(unsafe_code)]

use super::{
    actor_frame_name, decode_dabing_dat_words, is_lip_sync_jaw_frame_name,
    synthesize_lip_sync_dat_words, trim_nul_and_local_name, ActorVtable, FrameKey, FrameKind,
    FrameReferenceId, GameplayAudioBridge, MissionLoadSession, MAX_LOOKUP_VISITS,
};
use crate::dabing::{
    DabingFaceId, DabingFaceSink, DabingSpeakerId, SpeechClock, DABING_STATE_FREE,
    DABING_STATE_SPEAKING,
};
use crate::model_loading::ModelArena;
use crate::runtime_audio::VoiceStop;
use crate::session_vehicle_audio_bridge::speech::{Speaker, SpeechOwner, SpeechPlayback};

/// Maximum number of concurrent active speaker lip-sync channels tracked by
/// [`ActiveSpeechPool`].
pub const MAX_SPEECH_CHANNELS: usize = 4;

#[derive(Clone, Debug, PartialEq)]
pub(in crate::mission_load_session) struct ActiveSpeech {
    pub(in crate::mission_load_session) playback: SpeechPlayback,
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

    #[allow(dead_code)]
    pub(super) fn speaker(&self) -> Option<Speaker> {
        self.playback.owner.speaker()
    }

    #[allow(dead_code)]
    pub(super) fn is_stopped(&self) -> bool {
        self.playback.stop.stopped()
    }
}

/// Bounded multi-channel concurrent lip-sync tracker (`MAX_SPEECH_CHANNELS = 4`)
/// allowing multiple dialogue or cutscene speakers to animate simultaneously
/// without a second speaker cancelling or resetting the first speaker's face.
///
/// Backwards-compatible single-speaker helpers (`primary`, `as_ref`, `is_some`,
/// `is_none`, `primary_clock`) operate on the newest/primary active speaker.
#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::mission_load_session) struct ActiveSpeechPool {
    channels: Vec<ActiveSpeech>,
}

impl ActiveSpeechPool {
    pub(in crate::mission_load_session) fn new() -> Self {
        Self {
            channels: Vec::with_capacity(MAX_SPEECH_CHANNELS),
        }
    }

    #[allow(dead_code)]
    pub(in crate::mission_load_session) fn len(&self) -> usize {
        self.channels.len()
    }

    #[allow(dead_code)]
    pub(in crate::mission_load_session) fn is_empty(&self) -> bool {
        self.channels.is_empty()
    }

    pub(in crate::mission_load_session) fn is_full(&self) -> bool {
        self.channels.len() >= MAX_SPEECH_CHANNELS
    }

    pub(in crate::mission_load_session) fn as_slice(&self) -> &[ActiveSpeech] {
        &self.channels
    }

    pub(in crate::mission_load_session) fn iter(&self) -> std::slice::Iter<'_, ActiveSpeech> {
        self.channels.iter()
    }

    /// Backwards-compatible single-speaker getter returning the newest/primary active speaker.
    pub(in crate::mission_load_session) fn primary(&self) -> Option<&ActiveSpeech> {
        self.channels.last()
    }

    /// Mutable access to the newest/primary active speaker.
    #[allow(dead_code)]
    pub(in crate::mission_load_session) fn primary_mut(&mut self) -> Option<&mut ActiveSpeech> {
        self.channels.last_mut()
    }

    /// Backwards-compatible `Option::as_ref`-style getter for the newest/primary speaker.
    pub(in crate::mission_load_session) fn as_ref(&self) -> Option<&ActiveSpeech> {
        self.primary()
    }

    /// Backwards-compatible `Option::is_some`-style predicate.
    pub(in crate::mission_load_session) fn is_some(&self) -> bool {
        !self.channels.is_empty()
    }

    /// Backwards-compatible `Option::is_none`-style predicate.
    #[allow(dead_code)]
    pub(in crate::mission_load_session) fn is_none(&self) -> bool {
        self.channels.is_empty()
    }

    /// Speech clock for the newest/primary active speaker.
    pub(in crate::mission_load_session) fn primary_clock(&self) -> Option<SpeechClock> {
        self.primary().map(ActiveSpeech::clock)
    }

    /// Speech clocks for every currently active concurrent speaker.
    #[allow(dead_code)]
    pub(in crate::mission_load_session) fn clocks(&self) -> Vec<SpeechClock> {
        self.channels.iter().map(ActiveSpeech::clock).collect()
    }

    /// Pop and return the newest/primary active speaker.
    #[allow(dead_code)]
    pub(in crate::mission_load_session) fn take_primary(&mut self) -> Option<ActiveSpeech> {
        self.channels.pop()
    }

    /// Insert a new active speaker into the bounded pool (`MAX_SPEECH_CHANNELS = 4`).
    ///
    /// - If the same dabing `channel` or the same live speaker `target` is already
    ///   in the pool, replaces only that entry (returning it for targeted cleanup)
    ///   so other concurrent speakers remain untouched.
    /// - Otherwise, if the pool already holds `MAX_SPEECH_CHANNELS` speakers,
    ///   evicts and returns the oldest entry so the pool remains strictly bounded.
    pub(in crate::mission_load_session) fn push(
        &mut self,
        speech: ActiveSpeech,
    ) -> Option<ActiveSpeech> {
        let evicted = if let Some(idx) = self.channels.iter().position(|existing| {
            existing.channel == speech.channel
                || (speech.target.is_some() && existing.target == speech.target)
        }) {
            Some(self.channels.remove(idx))
        } else if self.channels.len() >= MAX_SPEECH_CHANNELS {
            Some(self.channels.remove(0))
        } else {
            None
        };
        self.channels.push(speech);
        evicted
    }

    /// Remove and return the active speaker bound to dabing `channel`, if present.
    #[allow(dead_code)]
    pub(in crate::mission_load_session) fn remove_channel(
        &mut self,
        channel: usize,
    ) -> Option<ActiveSpeech> {
        let idx = self
            .channels
            .iter()
            .position(|entry| entry.channel == channel)?;
        Some(self.channels.remove(idx))
    }

    /// Retain active speakers satisfying `keep`, returning all removed speakers
    /// in order so the caller can release only their channels/faces.
    pub(in crate::mission_load_session) fn retain_and_collect_removed<
        F: FnMut(&ActiveSpeech) -> bool,
    >(
        &mut self,
        mut keep: F,
    ) -> Vec<ActiveSpeech> {
        let mut removed = Vec::new();
        let mut kept = Vec::with_capacity(self.channels.len());
        for entry in self.channels.drain(..) {
            if keep(&entry) {
                kept.push(entry);
            } else {
                removed.push(entry);
            }
        }
        self.channels = kept;
        removed
    }

    /// Drain all active speakers from the pool.
    pub(in crate::mission_load_session) fn drain_all(&mut self) -> Vec<ActiveSpeech> {
        std::mem::take(&mut self.channels)
    }
}

struct MultiSpeakerDabingFaceSink<'a> {
    arena: &'a mut ModelArena,
    allowed_faces: Vec<FrameKey>,
}

impl DabingFaceSink for MultiSpeakerDabingFaceSink<'_> {
    fn set_face_weight(&mut self, face: DabingFaceId, region: u32, level: u32, weight: f32) {
        let key = FrameKey(face.0);
        if !self.allowed_faces.contains(&key) {
            return;
        }
        let w = if weight.is_finite() {
            weight.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let _ = self
            .arena
            .set_morph_weight(key, region as i32, level as i32, w);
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

    pub(super) fn speech_frame(&self, reference: FrameReferenceId) -> Option<FrameKey> {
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

    pub(in crate::mission_load_session) fn reconcile_speech(&mut self) {
        if self.gameplay_tick.active_speech.is_empty() {
            return;
        }
        // mafia-re 2a0d9f5 game/ui/g_dabing.cpp:192-224. A recycled frame
        // must never receive the old speaker's animation or its reset writes.
        let mut invalidated = Vec::new();
        for entry in self.gameplay_tick.active_speech.as_slice() {
            if self.active_speech_invalid(entry) {
                entry.playback.stop.stop();
            }
            let channel_free = self
                .gameplay_tick
                .dabing_owner
                .channel(entry.channel)
                .is_ok_and(|ch| ch.state == DABING_STATE_FREE);
            if entry.is_stopped() || channel_free {
                invalidated.push(entry.channel);
            }
        }
        if !invalidated.is_empty() {
            let removed = self
                .gameplay_tick
                .active_speech
                .retain_and_collect_removed(|entry| !invalidated.contains(&entry.channel));
            for entry in removed {
                let removed_target = entry.target.and_then(|r| self.speech_frame(r));
                if let Some((jaw_frame, orig_pos, orig_rot)) =
                    self.gameplay_tick.lip_sync_fallback_jaw
                {
                    if removed_target == Some(jaw_frame) {
                        self.gameplay_tick.lip_sync_fallback_jaw = None;
                        self.gameplay_tick.lip_sync_fallback_ms = 0;
                        if self.arena.frame(jaw_frame).is_ok() {
                            let _ = self.arena.set_frame_position(jaw_frame, orig_pos);
                            let _ = self.arena.graph.assign_rotation(jaw_frame, orig_rot);
                            let _ = self.arena.update_frame(jaw_frame);
                        }
                    }
                }
                self.release_active_speech_entry(entry);
            }
        }
        self.gameplay_tick.lip_sync_face_frame = self
            .gameplay_tick
            .active_speech
            .primary()
            .and_then(|line| line.target)
            .and_then(|frame_ref| self.speech_frame(frame_ref))
            .filter(|&frame| {
                self.arena.morph_level_count(frame).unwrap_or(0) > 0
                    && self.arena.morph_region_count(frame).unwrap_or(0) > 0
            });
    }

    pub(crate) fn stop_recording_speech(&mut self) {
        self.gameplay_tick.cutscene_host.stop_recording_voices();
        self.reconcile_speech();
    }

    /// Start one decoded line in the host's multi-speaker voice pool (`MAX_SPEECH_CHANNELS = 4`).
    /// Both the interactive and capture paths drain this same recording/script queue without
    /// cancelling previously started concurrent speakers while capacity remains.
    pub fn play_pending_speech(&mut self, bridge: &mut GameplayAudioBridge) -> bool {
        self.reconcile_speech();
        bridge.discard_stopped_speech();
        if self.gameplay_tick.active_speech.is_full()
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
            // Promote any currently active primary speech channel into the 3D
            // spatial voice pool so the previous speaker keeps talking alongside
            // the new speaker without truncating its `SpeechPlayback` clock.
            if bridge.has_voice() {
                let prev_pos = self
                    .gameplay_tick
                    .active_speech
                    .primary()
                    .and_then(|entry| entry.root)
                    .and_then(|r| self.speech_frame(r))
                    .and_then(|key| self.arena.state(key).ok())
                    .map(|state| {
                        let m = &state.world.elements;
                        [m[12], m[13], m[14]]
                    });
                bridge.promote_primary_voice_to_spatial(prev_pos);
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

    fn active_speech_invalid(&self, active: &ActiveSpeech) -> bool {
        let speaker = active.playback.owner.speaker();
        let missing = speaker.is_some_and(|speaker| !self.live_speaker(speaker))
            || active.root.is_some_and(|root| {
                speaker
                    .and_then(|s| self.speaker_root(s))
                    .map(|key| self.arena.lookup_reference(key))
                    != Some(root)
            });
        missing || !self.speech_target_live(active)
    }

    pub(super) fn release_active_speech_entry(&mut self, line: ActiveSpeech) {
        let target_live = self.speech_target_live(&line);
        let allowed_faces = if target_live {
            line.target
                .and_then(|frame_ref| self.speech_frame(frame_ref))
                .into_iter()
                .collect()
        } else {
            Vec::new()
        };
        if line.playback.position_ms().is_some() {
            line.playback.stop.stop();
        }
        let mut sink = MultiSpeakerDabingFaceSink {
            arena: &mut self.arena,
            allowed_faces,
        };
        self.gameplay_tick
            .dabing_owner
            .release_bridge_channel(line.channel, &mut sink);
    }

    #[allow(dead_code)]
    fn sync_primary_mirror(&mut self, pool: &ActiveSpeechPool) {
        self.gameplay_tick.lip_sync_face_frame = pool
            .primary()
            .and_then(|line| line.target)
            .and_then(|frame_ref| self.speech_frame(frame_ref))
            .filter(|&frame| {
                self.arena.morph_level_count(frame).unwrap_or(0) > 0
                    && self.arena.morph_region_count(frame).unwrap_or(0) > 0
            });
    }

    /// Start facial lip-sync for `speaker` inside `pool` WITHOUT resetting or
    /// cancelling any other speaker currently animating in `pool`.
    #[allow(dead_code)]
    pub(super) fn start_concurrent_speaker_lip_sync(
        &mut self,
        pool: &mut ActiveSpeechPool,
        speech_stem: &str,
        speaker: Option<Speaker>,
        playback: Option<SpeechPlayback>,
    ) -> Option<usize> {
        let trimmed = speech_stem.trim();
        let cleaned = trimmed
            .trim_start_matches("tables/dat/")
            .trim_start_matches("tables\\dat\\")
            .trim_start_matches("sounds/")
            .trim_start_matches("sounds\\")
            .trim_end_matches(".dat")
            .trim_end_matches(".DAT")
            .trim_end_matches(".wav")
            .trim_end_matches(".WAV");
        let stem = if cleaned.is_empty() {
            "speech"
        } else {
            cleaned
        };

        let dat_path = format!("tables/dat/{stem}.dat");
        let raw_bytes = self
            .installation
            .read_optional_original_path(&dat_path)
            .ok()
            .flatten()
            .or_else(|| self.installation.read_optional(&dat_path).ok().flatten());
        let data_words = raw_bytes
            .as_deref()
            .and_then(decode_dabing_dat_words)
            .unwrap_or_else(|| synthesize_lip_sync_dat_words(stem));

        let root = speaker.and_then(|s| self.speaker_root(s));
        let (face, jaw) = speaker
            .zip(root)
            .map(|(speaker, root)| self.speech_targets(speaker, root))
            .unwrap_or_default();
        let target = face.or(jaw);
        let target_ref = target.map(|frame| self.arena.lookup_reference(frame));

        // If this same speaker is already in `pool`, retire only that speaker's
        // previous channel first so their channel frees cleanly without touching others.
        if let Some(tref) = target_ref {
            let replaced = pool.retain_and_collect_removed(|entry| entry.target != Some(tref));
            for old in replaced {
                self.release_active_speech_entry(old);
            }
        }

        let speech_id = stem.parse::<u32>().unwrap_or_else(|_| {
            let mut h = 2166136261u32;
            for b in stem.bytes() {
                h ^= u32::from(b);
                h = h.wrapping_mul(16777619);
            }
            h.max(1)
        });
        let (preferred, kind) = match playback.as_ref().map(|line| line.owner) {
            Some(SpeechOwner::Recording { channel, .. }) => {
                (channel, crate::cutscene_recorder::DABING_KIND_CUTSCENE)
            }
            _ => (None, 1),
        };

        let owner = &mut self.gameplay_tick.dabing_owner;
        let channel = owner
            .bridge_channel(preferred)
            .unwrap_or_else(|| owner.dabing_get_free_chanel());
        if let Some(Speaker::Human(actor)) = speaker {
            let _ = owner.set_human_marker(channel, DabingSpeakerId(actor.identity()));
        }
        let _ = owner.speak_marker(channel, speech_id, playback.is_some(), kind);
        let _ = owner.attach_data(channel, data_words);
        if let Some(frame) = target {
            let _ = owner.attach_face(channel, DabingFaceId(frame.0));
        }

        if let Some(playback) = playback {
            let entry = ActiveSpeech {
                playback,
                channel,
                root: root.map(|frame| self.arena.lookup_reference(frame)),
                target: target_ref,
            };
            if let Some(evicted) = pool.push(entry) {
                self.release_active_speech_entry(evicted);
            }
        }
        self.sync_primary_mirror(pool);
        Some(channel)
    }

    /// Reconcile every speaker in `pool` independently: stops and resets ONLY
    /// dead, invalidated, stopped, or completed channels while leaving all other
    /// concurrent speakers animating undisturbed.
    #[allow(dead_code)]
    pub(super) fn reconcile_speech_pool(&mut self, pool: &mut ActiveSpeechPool) {
        let mut invalidated = Vec::new();
        for entry in pool.as_slice() {
            if self.active_speech_invalid(entry) {
                entry.playback.stop.stop();
            }
            let channel_free = self
                .gameplay_tick
                .dabing_owner
                .channel(entry.channel)
                .is_ok_and(|ch| ch.state == DABING_STATE_FREE);
            if entry.is_stopped() || channel_free {
                invalidated.push(entry.channel);
            }
        }
        if !invalidated.is_empty() {
            let removed =
                pool.retain_and_collect_removed(|entry| !invalidated.contains(&entry.channel));
            for entry in removed {
                self.release_active_speech_entry(entry);
            }
        }
        self.sync_primary_mirror(pool);
    }

    /// Advance all concurrent speakers in `pool` across `self.gameplay_tick.dabing_owner`
    /// and write morph weights to every live speaker's face frame in `self.arena`.
    #[allow(dead_code)]
    pub(super) fn tick_speech_pool(&mut self, pool: &mut ActiveSpeechPool, dt_ms: u32) {
        self.reconcile_speech_pool(pool);
        let allowed_faces: Vec<FrameKey> = pool
            .iter()
            .filter_map(|entry| entry.target.and_then(|r| self.speech_frame(r)))
            .collect();
        let primary_channel = pool.primary().map(|p| p.channel);

        // Transition any non-primary channel whose audio playback finished into fading.
        let ended_secondary: Vec<SpeechClock> = pool
            .iter()
            .filter(|entry| Some(entry.channel) != primary_channel)
            .filter(|entry| {
                entry.playback.position_ms().is_none()
                    && self
                        .gameplay_tick
                        .dabing_owner
                        .channel(entry.channel)
                        .is_ok_and(|ch| ch.state == DABING_STATE_SPEAKING)
            })
            .map(ActiveSpeech::clock)
            .collect();
        for clock in ended_secondary {
            let mut sink = MultiSpeakerDabingFaceSink {
                arena: &mut self.arena,
                allowed_faces: allowed_faces.clone(),
            };
            self.gameplay_tick.dabing_owner.tick_with_speech(
                &self.audio,
                &mut sink,
                0,
                Some(clock),
            );
        }

        // Advance all active dabing channels simultaneously (applying morph weights
        // to every live speaker's face via `MultiSpeakerDabingFaceSink`).
        let primary_clock = pool.primary_clock();
        {
            let mut sink = MultiSpeakerDabingFaceSink {
                arena: &mut self.arena,
                allowed_faces,
            };
            self.gameplay_tick.dabing_owner.tick_with_speech(
                &self.audio,
                &mut sink,
                dt_ms,
                primary_clock,
            );
        }
        self.reconcile_speech_pool(pool);
    }

    /// Tear down all concurrent speakers in `pool`, resetting every live face cleanly.
    #[allow(dead_code)]
    pub(super) fn reset_speech_pool(&mut self, pool: &mut ActiveSpeechPool) {
        for entry in pool.drain_all() {
            self.release_active_speech_entry(entry);
        }
        self.sync_primary_mirror(pool);
    }

    /// Drain one pending cutscene/script line into `pool` and `bridge` without
    /// cancelling previously started speakers while pool capacity remains (`< 4`).
    #[allow(dead_code)]
    pub(super) fn play_concurrent_pending_speech(
        &mut self,
        bridge: &mut GameplayAudioBridge,
        pool: &mut ActiveSpeechPool,
    ) -> bool {
        self.reconcile_speech_pool(pool);
        bridge.discard_stopped_speech();
        if pool.is_full()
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
                    let Some(actor) = actor else {
                        continue;
                    };
                    (
                        format!("sounds/{speech:08}.wav"),
                        SpeechOwner::Script(actor),
                        VoiceStop::default(),
                    )
                };
            if owner
                .speaker()
                .is_some_and(|speaker| !self.live_speaker(speaker))
            {
                continue;
            }
            // Promote any currently active primary speech channel into the 3D
            // spatial voice pool so the previous speaker keeps talking alongside
            // the new speaker without truncating its `SpeechPlayback` clock.
            if bridge.has_voice() {
                let prev_pos = pool
                    .primary()
                    .and_then(|entry| entry.root)
                    .and_then(|r| self.speech_frame(r))
                    .and_then(|key| self.arena.state(key).ok())
                    .map(|state| {
                        let m = &state.world.elements;
                        [m[12], m[13], m[14]]
                    });
                bridge.promote_primary_voice_to_spatial(prev_pos);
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
            let _ =
                self.start_concurrent_speaker_lip_sync(pool, stem, owner.speaker(), Some(playback));
            return true;
        }
    }
}

#[cfg(test)]
mod multi_speaker_tests {
    use super::super::tests::{
        find_test_child, four_ds_with_material, mesh_frame_bytes, open_gameplay_test_session,
        spawn_model_actor, TestFixture,
    };
    use super::*;
    use crate::dabing::DABING_STATE_SPEAKING;
    use crate::human_actor::{ACTOR_ENTITY, ACTOR_PLAYER};
    use crate::mission_load_session::MissionOwnedCounts;
    use crate::session_vehicle_audio_bridge::tests::make_pcm16_wav;

    fn multi_speaker_fixture(tag: &str) -> TestFixture {
        let fixture = TestFixture::new(tag);
        let face_frame = mesh_frame_bytes(
            0,
            [0.0; 3],
            b"base",
            &[[0.0, 1.6, 0.0], [0.1, 1.6, 0.0], [0.0, 1.7, 0.0]],
            &[[0, 1, 2]],
            Some((3, 5)),
        );
        fixture.write("Models/Face.4ds", &four_ds_with_material(&[face_frame]));
        for speech in [1111u32, 2222, 3333, 4444, 5555] {
            let stem = format!("{speech:08}");
            fixture.write(
                &format!("sounds/{stem}.wav"),
                &make_pcm16_wav(44_100, &vec![6_000; 22_050]),
            );
            // 10 frames of strong open-mouth morph weights so lip-sync stays active.
            let mut data = 11u32.to_le_bytes().to_vec();
            data.extend([0; 4]);
            for _ in 0..10 {
                data.extend([220, 200, 40, 60, 180, 140, 0, 0]);
            }
            fixture.write(&format!("tables/dat/{stem}.dat"), &data);
        }
        fixture
    }

    fn spawn_speaker(
        session: &mut MissionLoadSession,
        scene: crate::scene_ownership::SceneKey,
        kind: u32,
        name: &[u8],
    ) -> (crate::script_scheduler::ActorReferenceId, FrameKey) {
        let (actor, model, _) = spawn_model_actor(
            session,
            scene,
            kind,
            "Models/Face.4ds",
            [0.0; 3],
            [0.0, 0.0, 1.0],
        );
        let face = find_test_child(&session.arena, model, b"base");
        session.arena.set_frame_name(model, Some(name)).unwrap();
        if kind == ACTOR_PLAYER {
            session.game_inline.set_player(Some(actor));
        }
        (actor, face)
    }

    #[test]
    fn concurrent_multi_speaker_lip_sync_animates_both_faces_without_cancelling_first() {
        let fixture = multi_speaker_fixture("multi-speaker-concurrent");
        let (mut session, scene, _) = open_gameplay_test_session(&fixture);
        let (speaker_a, face_a) = spawn_speaker(&mut session, scene, ACTOR_PLAYER, b"tommy");
        let (speaker_b, face_b) = spawn_speaker(&mut session, scene, ACTOR_ENTITY, b"paulie");

        let mut bridge = GameplayAudioBridge::default();
        let mut pool = ActiveSpeechPool::new();
        assert!(pool.is_none());

        // Start Speaker A, tick once, verify face A animates.
        let play_a = bridge
            .play_speech(
                &session.installation,
                "sounds/00001111.wav",
                SpeechOwner::Script(speaker_a),
                VoiceStop::default(),
            )
            .unwrap()
            .unwrap();
        let ch_a = session
            .start_concurrent_speaker_lip_sync(
                &mut pool,
                "00001111",
                Some(Speaker::Human(speaker_a)),
                Some(play_a),
            )
            .unwrap();
        session.tick_speech_pool(&mut pool, 40);
        let weight_a_before = session.arena.morph_weight(face_a, 0, 1).unwrap();
        assert!(weight_a_before > 0.0, "Speaker A face should animate");
        assert_eq!(session.arena.morph_weight(face_b, 0, 1).unwrap(), 0.0);

        // Start Speaker B while Speaker A is still speaking -> promote Speaker A
        // to the 4-channel spatial voice pool so BOTH audio streams & faces run concurrently!
        assert!(bridge.promote_primary_voice_to_spatial(Some([-3.0, 0.0, 0.0])));
        let play_b = bridge
            .play_speech(
                &session.installation,
                "sounds/00002222.wav",
                SpeechOwner::Script(speaker_b),
                VoiceStop::default(),
            )
            .unwrap()
            .unwrap();
        assert_eq!(bridge.active_voice_count(), 2);
        let ch_b = session
            .start_concurrent_speaker_lip_sync(
                &mut pool,
                "00002222",
                Some(Speaker::Human(speaker_b)),
                Some(play_b),
            )
            .unwrap();
        assert_ne!(ch_a, ch_b);
        assert_eq!(pool.len(), 2);
        // Backwards-compatible single-speaker getter points to newest/primary (Speaker B).
        assert_eq!(pool.primary().unwrap().channel, ch_b);
        assert_eq!(pool.as_ref().unwrap().channel, ch_b);
        assert!(pool.is_some());

        // Mix a block of concurrent stereo audio so both speakers' SpeechPlayback cursors advance.
        let mut mixed = vec![0.0_f32; 1764 * 2];
        assert_eq!(bridge.mix_music_into(&mut mixed), 1764);
        assert!(mixed.iter().map(|s| s * s).sum::<f32>() > 1.0);

        // Tick both concurrently -> BOTH faces animate simultaneously!
        session.tick_speech_pool(&mut pool, 40);
        assert_eq!(
            session
                .gameplay_tick
                .dabing_owner
                .channel(ch_a)
                .unwrap()
                .state,
            DABING_STATE_SPEAKING
        );
        assert_eq!(
            session
                .gameplay_tick
                .dabing_owner
                .channel(ch_b)
                .unwrap()
                .state,
            DABING_STATE_SPEAKING
        );
        assert!(
            session.arena.morph_weight(face_a, 0, 1).unwrap() > 0.0,
            "Speaker A must remain animated after Speaker B starts"
        );
        assert!(
            session.arena.morph_weight(face_b, 0, 1).unwrap() > 0.0,
            "Speaker B must animate concurrently with Speaker A"
        );

        // Killing Speaker A resets ONLY Speaker A while Speaker B keeps speaking uninterrupted!
        session
            .loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .set_actor_dead(speaker_a, true)
            .unwrap();
        session.tick_speech_pool(&mut pool, 40);
        assert_eq!(pool.len(), 1);
        assert_eq!(pool.primary().unwrap().channel, ch_b);
        assert_eq!(session.arena.morph_weight(face_a, 0, 1).unwrap(), 0.0);
        assert!(
            session.arena.morph_weight(face_b, 0, 1).unwrap() > 0.0,
            "Speaker B must continue animating when Speaker A dies"
        );

        session.reset_speech_pool(&mut pool);
        assert!(pool.is_empty());
        assert_eq!(session.arena.morph_weight(face_b, 0, 1).unwrap(), 0.0);
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn speech_pool_bounds_concurrent_channels_at_max_four_and_evicts_oldest() {
        let fixture = multi_speaker_fixture("multi-speaker-cap");
        let (mut session, scene, _) = open_gameplay_test_session(&fixture);
        let speakers: Vec<_> = [b"s1".as_slice(), b"s2", b"s3", b"s4", b"s5"]
            .into_iter()
            .map(|name| spawn_speaker(&mut session, scene, ACTOR_ENTITY, name))
            .collect();

        let mut bridge = GameplayAudioBridge::default();
        let mut pool = ActiveSpeechPool::new();
        let mut channels = Vec::new();
        for (idx, &(actor, _)) in speakers.iter().enumerate() {
            let speech_num = 1111 * (idx as u32 + 1);
            let stem = format!("{speech_num:08}");
            if idx > 0 {
                let _ = bridge.promote_primary_voice_to_spatial(None);
            }
            let playback = bridge
                .play_speech(
                    &session.installation,
                    &format!("sounds/{stem}.wav"),
                    SpeechOwner::Script(actor),
                    VoiceStop::default(),
                )
                .unwrap()
                .unwrap();
            let ch = session
                .start_concurrent_speaker_lip_sync(
                    &mut pool,
                    &stem,
                    Some(Speaker::Human(actor)),
                    Some(playback),
                )
                .unwrap();
            channels.push(ch);
        }

        // Pool caps strictly at MAX_SPEECH_CHANNELS (4), evicting oldest (s1), keeping s2..s5.
        assert_eq!(pool.len(), MAX_SPEECH_CHANNELS);
        assert!(pool.is_full());
        let active_channels: Vec<usize> = pool.iter().map(|e| e.channel).collect();
        assert_eq!(active_channels, channels[1..5]);
        assert_eq!(pool.primary().unwrap().channel, channels[4]);
        // Evicted speaker 1's dabing channel was cleanly freed!
        assert_eq!(
            session
                .gameplay_tick
                .dabing_owner
                .channel(channels[0])
                .unwrap()
                .state,
            DABING_STATE_FREE
        );

        session.reset_speech_pool(&mut pool);
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }
}
