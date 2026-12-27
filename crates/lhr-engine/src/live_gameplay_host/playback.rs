//! The interactive window and the capture host consume the same audio
//! blocks. An absent device discards a block after advancing its cursors.
//! Stereo sample positions are counted in integers with a remainder in
//! thousandths of a frame, including at the 16 ms simulation cadence.
#![forbid(unsafe_code)]
use super::*;

#[derive(Default)]
pub(super) struct Playback {
    pub(super) bridge: GameplayAudioBridge,
    last_mise01_phase: Option<Mise01Phase>,
    scripted: bool,
    pub(super) chapter_voice_tracks: Vec<String>,
    next_chapter_voice_index: usize,
    chapter_voice_elapsed_ms: u32,
    scratch: Vec<f32>,
    remainder: u64,
}

impl Playback {
    pub(super) fn attach(
        &mut self,
        session: &MissionLoadSession,
        installation: &lhr_assets::Installation,
        mission: &str,
    ) -> usize {
        let mut count =
            attach_installation_gameplay_sounds(session, installation, &mut self.bridge);
        count += self
            .bridge
            .attach_default_sfx_from_installation(session.audio(), installation);
        self.attach_presentation(session, installation, mission);
        count
    }

    pub(super) fn attach_presentation(
        &mut self,
        session: &MissionLoadSession,
        installation: &lhr_assets::Installation,
        mission: &str,
    ) {
        self.bridge.clear_music();
        self.bridge.clear_voice();
        self.chapter_voice_tracks.clear();
        self.chapter_voice_elapsed_ms = 0;
        self.next_chapter_voice_index = 0;
        self.remainder = 0;
        let state = &session.gameplay_tick_state().mise01;
        self.last_mise01_phase = state.active.then_some(state.phase);
        self.scripted = session.script_owns_presentation(mission);
        self.select_script_audio(session);
        if self.scripted {
            return;
        }
        // Host-authored audio for chapters without a live script owner.
        if let Err(error) = self.bridge.load_and_play_mission_music(
            installation,
            mission,
            self.last_mise01_phase,
            0.35,
            mafia_music::MAX_MUSIC_SECONDS,
        ) {
            eprintln!("Mission music skipped for '{mission}' ({error})");
        }
        self.chapter_voice_tracks =
            mafia_music::chapter_voice_tracks_for_mission(mission, installation);
        if let Some(first) = self.chapter_voice_tracks.first() {
            self.bridge.play_voice_track(installation, first);
            self.next_chapter_voice_index = 1;
        }
    }

    /// A program in an otherwise host-driven chapter can also claim audio.
    /// Once it has, neither STOP nor a gap between recordings restarts a cue.
    fn select_script_audio(&mut self, session: &MissionLoadSession) {
        if self.scripted {
            return;
        }
        let registry = session.game_state().stream_shows();
        if registry.city_music_off_calls != 0
            || !registry.shows.is_empty()
            || session.gameplay_tick_state().cutscene_host.is_playing()
        {
            self.scripted = true;
            self.bridge.clear_music();
            if !self.chapter_voice_tracks.is_empty() {
                self.bridge.clear_voice();
                self.chapter_voice_tracks.clear();
            }
        }
    }

    pub(super) fn on_gameplay_tick(
        &mut self,
        session: &mut MissionLoadSession,
        previous: &TickSummary,
        report: &GameTickReport,
        root: &Path,
        mission: &str,
    ) -> Result<(), String> {
        if report.in_car != previous.in_car {
            self.bridge.trigger_car_door();
        }
        if report.shots_fired > previous.shots_fired {
            let item_id = session.gameplay_tick_state().weapons.active_item_id();
            self.bridge.trigger_gunshot_for_item(item_id);
        }
        let (reload_started, crash_intensity) = {
            let tick_state = session.gameplay_tick_state();
            (
                tick_state.reload_started_this_tick,
                tick_state.crash_audio_intensity,
            )
        };
        if reload_started {
            self.bridge.trigger_reload();
        }
        if crash_intensity > 0.0 {
            self.bridge.trigger_car_crash(crash_intensity);
        }
        if session.take_glass_shatter_audio_trigger() {
            self.bridge.trigger_glass_shatter();
        }
        let (siren_needed, current_mise01_phase) = {
            let tick_state = session.gameplay_tick_state();
            (
                tick_state.police_siren_active(),
                tick_state.mise01.active.then_some(tick_state.mise01.phase),
            )
        };
        self.bridge.set_siren(siren_needed);
        self.select_script_audio(session);
        if !self.scripted && current_mise01_phase != self.last_mise01_phase {
            self.last_mise01_phase = current_mise01_phase;
            if let Ok(installation) = lhr_assets::Installation::open(root) {
                if let Err(error) = self.bridge.load_and_play_mission_music(
                    &installation,
                    mission,
                    current_mise01_phase,
                    0.35,
                    mafia_music::MAX_MUSIC_SECONDS,
                ) {
                    eprintln!("Note: mission music phase switch skipped: {error}");
                }
            }
        }
        {
            let played_native_speech = session.play_pending_speech(&mut self.bridge);
            if !played_native_speech
                && self.last_mise01_phase.is_none()
                && self.next_chapter_voice_index < self.chapter_voice_tracks.len()
            {
                self.chapter_voice_elapsed_ms =
                    self.chapter_voice_elapsed_ms.saturating_add(report.dt_ms);
                let trigger_ms = (self.next_chapter_voice_index as u32).saturating_mul(14_000);
                if self.chapter_voice_elapsed_ms >= trigger_ms && !self.bridge.has_voice() {
                    if let Ok(installation) = lhr_assets::Installation::open(root) {
                        let voice_path =
                            self.chapter_voice_tracks[self.next_chapter_voice_index].clone();
                        self.bridge.play_voice_track(&installation, &voice_path);
                    }
                    self.next_chapter_voice_index += 1;
                }
            }
        }
        let (nearest_traffic_pos, nearest_tram_pos, pursuer_pos, recent_explosion_pos, siren_pos) = {
            let tick_state = session.gameplay_tick_state();
            (
                tick_state.nearest_traffic_pos,
                tick_state.nearest_tram_pos,
                tick_state.pursuer_pos,
                tick_state.recent_explosion_pos,
                siren_needed.then_some(tick_state.pursuer_pos).flatten(),
            )
        };
        let fx = report.camera_target[0] - report.camera_pos[0];
        let fz = report.camera_target[2] - report.camera_pos[2];
        let flen = fx.hypot(fz);
        let cam_right = if flen.is_finite() && flen > 1e-4 {
            [fz / flen, 0.0, -fx / flen]
        } else {
            let (sy, cy) = report.player_yaw.sin_cos();
            [cy, 0.0, -sy]
        };
        self.bridge.set_spatial_sources(SpatialAudioSources {
            listener_pos: report.camera_pos,
            listener_right: cam_right,
            nearest_traffic_pos,
            nearest_tram_pos,
            pursuer_pos,
            siren_pos,
            gunshot_pos: None,
            explosion_pos: recent_explosion_pos,
            voice_pos: None,
        });
        if let Some(boom_pos) = recent_explosion_pos {
            self.bridge.trigger_explosion_boom(Some(boom_pos));
        }
        sync_gameplay_audio(session, &mut self.bridge, &report.audio_input)?;
        Ok(())
    }

    pub(super) fn mix_tick(
        &mut self,
        session: &mut MissionLoadSession,
        elapsed_ms: u32,
        output: &mut Option<DeviceAudioOutput>,
    ) -> Result<&[f32], String> {
        let frames = stereo_frames_for_ms(
            INTERACTIVE_AUDIO_SAMPLE_RATE,
            elapsed_ms,
            &mut self.remainder,
        );
        self.scratch.resize(frames * 2, 0.0);
        if frames == 0 {
            return Ok(&[]);
        }
        session
            .audio()
            .mix_stereo(INTERACTIVE_AUDIO_SAMPLE_RATE, &mut self.scratch)
            .map_err(|error| format!("Failed to mix the gameplay audio block ({error})"))?;
        self.select_script_audio(session);
        if self.scripted {
            session.stage_script_streams(&mut self.bridge, frames)?;
        }
        self.submit(output);
        Ok(&self.scratch)
    }

    fn submit(&mut self, output: &mut Option<DeviceAudioOutput>) {
        let writable = output.as_mut().filter(|device| {
            device.status().map(|s| s.queued_frames).unwrap_or(0) <= MAX_QUEUED_AUDIO_FRAMES
        });
        if let Some(device) = writable {
            if let Err(error) = self.bridge.mix_to_device(&mut self.scratch, device) {
                eprintln!("Live audio output disabled ({error})");
                let _ = device.clear_queue();
                *output = None;
            }
        } else {
            self.bridge.mix_music_into(&mut self.scratch);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_keeps_only_consumed_samples_and_exact_silent_gaps() {
        let mut audio = Playback::default();
        audio.bridge.set_volume_levels(1.0, 1.0);
        let mut samples = Vec::new();
        for (frame, count) in [(0, 2), (2, 2), (4, 1), (5, 3), (8, 2)] {
            match frame {
                2 => audio.bridge.play_voice_pcm([0.75, -0.75].repeat(500), 1.0),
                5 => audio.bridge.clear_voice(),
                8 => audio.bridge.play_voice_pcm(vec![0.25, -0.25], 1.0),
                _ => {}
            }
            audio.scratch = vec![0.0; count * 2];
            audio.submit(&mut None);
            samples.extend_from_slice(&audio.scratch);
        }
        assert_eq!(&samples[..4], &[0.0; 4]);
        assert_eq!(&samples[4..10], &[0.75, -0.75].repeat(3));
        assert_eq!(&samples[10..16], &[0.0; 6]);
        assert_eq!(&samples[16..18], &[0.25, -0.25]);
        assert_eq!(&samples[18..], &[0.0; 2]);
    }

    #[test]
    fn capture_preserves_effects_in_silent_frames_between_lines() {
        let mut audio = Playback::default();
        audio.bridge.set_volume_levels(1.0, 1.0);
        audio.scratch = vec![0.18, -0.07, 0.9, 0.13];
        let before = audio.scratch.clone();
        audio.submit(&mut None);
        assert_eq!(audio.scratch, before);
    }
}
