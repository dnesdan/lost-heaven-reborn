//! Load and close through the live adapter shared by in-world script effects
//! and direct session callers. Hold the recorder outside the callback borrow.
#![forbid(unsafe_code)]

use super::{
    read_rep_from_installation, AnimationSetKey, CutsceneHost, LiveCutsceneHostAdapter,
    SessionCutsceneHost,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Recording {
    Partial,
    Full,
}

impl LiveCutsceneHostAdapter<'_> {
    pub(crate) fn load_recording(&mut self, name: &str, kind: Recording) -> Result<(), String> {
        let name = name.trim();
        let extending = kind == Recording::Partial && self.host.is_playing();
        if kind == Recording::Full
            && (self.host.active_rep_name.is_some()
                || self.host.holds_entities()
                || !self.host.opened_anim_sets().is_empty()
                || !self.host.saved_frames().is_empty())
        {
            self.close_recording();
            self.host.check_entity_block()?;
        }
        let bytes = read_rep_from_installation(self.installation, name)?;
        let mut recorder = std::mem::take(&mut self.host.recorder);
        let loaded = match kind {
            Recording::Full => {
                self.prepare_rep_aliases(&bytes);
                recorder.rec_load_full_bytes(&bytes, self)
            }
            Recording::Partial => recorder.rec_load_bytes(&bytes, self),
        };
        let host = &mut *self.host;
        host.recorder = recorder;
        if let Some(error) = &host.recorder.entity_block_error {
            return Err(format!("recording {name:?}: {error}"));
        }
        if !loaded || !host.is_playing() {
            // VC6 C_program.cpp:3682: in retail permissive mode, CMD_RECLOAD
            // invokes cutscene.RecLoad(name) and advances to NextCommand(NULL)
            // even when no RECADDACTOR entry matched in the active scene.
            if kind == Recording::Partial && self.arena.permissive_original_data() {
                return Ok(());
            }
            return Err(format!("invalid or unplayable recording {name:?}"));
        }
        host.check_entity_block()?;
        if extending {
            // The camera, voice channels and any suspended track suffix
            // still belong to the same full recording.
            return Ok(());
        }
        if kind == Recording::Partial {
            host.stop_recording_voices();
        }
        host.pending_sound_events.clear();
        host.active_rep_name = Some(name.to_owned());
        host.recording_source = None;
        host.pending_global_program = None;
        host.suspended_tracks_ms = None;
        host.recording_error = None;
        Ok(())
    }

    pub(crate) fn close_recording(&mut self) {
        self.host.stop_recording_voices();
        self.host.pending_sound_events.clear();
        let mut recorder = std::mem::take(&mut self.host.recorder);
        self.finish_playback(&mut recorder);
        self.release_playback_visuals();
        recorder.release_anims(self);
        recorder.destroy();

        let host = &mut *self.host;
        let mut released_keys: Vec<AnimationSetKey> = Vec::new();
        for key in host.opened_anim_sets.drain(..) {
            if !released_keys.contains(&key) {
                released_keys.push(key);
                let _ = self.arena.animation_sets_mut().release(key);
            }
        }
        host.anim_id_to_key.clear();

        let visual_error = host.visuals.error.take();
        *host = SessionCutsceneHost::new();
        host.visuals.error = visual_error;
        host.recorder.entity_block_error = recorder.entity_block_error;
    }
}
