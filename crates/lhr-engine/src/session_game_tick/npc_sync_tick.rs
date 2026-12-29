//! Cutscene host synchronization, facial/jaw lip-sync, and staged speech playback.
#![forbid(unsafe_code)]

use super::*;

impl MissionLoadSession {
    /// Borrow disjoint session owners for [`crate::session_cutscene_host`] without
    /// exposing private `MissionLoadSession` fields outside `mission_load_session`.
    pub(crate) fn cutscene_host_parts_mut(
        &mut self,
    ) -> crate::session_cutscene_host::CutsceneOwners<'_> {
        let scene_key = self.scene().ok().flatten();
        let world = self
            .loader
            .as_mut()
            .map(|loader| super::super::EntityBlockWorld {
                actors: &mut loader.content.actors.world,
                recording: Some(super::super::recorded_animation::RecordedMotionOwners {
                    game: &mut self.game_inline,
                    index: &self.anim_index,
                    caches: &mut self.caches,
                    cache_memory: &mut self.cache_memory,
                    tracks: &mut self.animation_tracks,
                    options: &self.mission_options,
                    definitions: &self.definition_tables,
                    sound_arena: &mut self.sound_arena,
                    sound_table: &mut self.sound_table,
                    presentation: &mut self.script_presentation,
                }),
                lists: &self.actor_lists,
                game_lists: &mut self.game_lists,
                scene: self.scene,
                driver: &mut self.driver,
                resources: &self.resources,
                initialized: self.game_initialized,
                collision: &mut self.collision,
            });
        crate::session_cutscene_host::CutsceneOwners {
            scene_key,
            effects: &mut self.effects,
            arena: &mut self.arena,
            entities: world,
            installation: &self.installation,
            loading_anim: &mut self.ls3df_loading_anim,
            pump: &mut self.host_message_pump,
            host: &mut self.gameplay_tick.cutscene_host,
            mission: &mut self.mission_counters,
        }
    }

    /// Drain queued [`mission_script_tick::CutsceneScriptCommand`] entries from
    /// mission scripts and advance active `.rep` cutscene playback by `dt_ms`.
    pub fn drain_and_tick_cutscene_host(&mut self, dt_ms: u32) -> Result<(), String> {
        if self.gameplay_tick.championship.active {
            self.gameplay_tick
                .mission_scripts
                .pending_cutscene_commands
                .clear();
            if self.gameplay_tick.cutscene_host.is_playing()
                || self.gameplay_tick.cutscene_host.holds_entities()
                || self.gameplay_tick.cutscene_host.active_rep_name.is_some()
                || self
                    .gameplay_tick
                    .cutscene_host
                    .dialog_camera_pose
                    .is_some()
            {
                crate::session_cutscene_host::release_session_cutscene_host(self);
            }
            self.gameplay_tick.mission_scripts.cutscene_playing_flag = false;
            return self.gameplay_tick.cutscene_host.check_entity_block();
        }
        self.gameplay_tick.cutscene_host.check_recording()?;
        // ExecuteCredits runs outside the game loop. The audio device keeps
        // consuming the current song, but C_game::Tick's fade clock is paused.
        let host = &self.gameplay_tick.cutscene_host;
        if host.credits.is_none() && host.suspended_tracks_ms.is_none() {
            self.game_inline.stream_shows.tick_script_fades(dt_ms);
        }
        let commands =
            std::mem::take(&mut self.gameplay_tick.mission_scripts.pending_cutscene_commands);
        if let Err(error) = self
            .apply_cutscene_commands(commands)
            .and_then(|()| self.advance_recording(dt_ms))
        {
            let error = format!("{}: {error}", self.recording_location());
            return Err(self.gameplay_tick.cutscene_host.interrupt_recording(error));
        }
        self.gameplay_tick.mission_scripts.cutscene_playing_flag =
            self.gameplay_tick.cutscene_host.is_playing();
        Ok(())
    }

    pub(in crate::mission_load_session) fn apply_cutscene_commands(
        &mut self,
        commands: impl IntoIterator<Item = mission_script_tick::CutsceneScriptCommand>,
    ) -> Result<(), String> {
        for cmd in commands {
            match cmd {
                mission_script_tick::CutsceneScriptCommand::Clear => {
                    self.gameplay_tick
                        .cutscene_host
                        .recorder
                        .recording
                        .rec_clear();
                }
                mission_script_tick::CutsceneScriptCommand::AddActor { actor, name } => {
                    if !self
                        .gameplay_tick
                        .cutscene_host
                        .recorder
                        .rec_add_actor(&name, Some(actor.identity()))
                    {
                        return Err(format!("RECADDACTOR {name:?}: actor binding unavailable"));
                    }
                }
                mission_script_tick::CutsceneScriptCommand::Load { name } => {
                    self.load_recording(&name, cutscene::Recording::Partial)
                        .map_err(|error| format!("RECLOAD {name:?}: {error}"))?;
                }
                mission_script_tick::CutsceneScriptCommand::LoadFull { name } => {
                    self.load_recording(&name, cutscene::Recording::Full)
                        .map_err(|error| format!("RECLOADFULL {name:?}: {error}"))?;
                }
                mission_script_tick::CutsceneScriptCommand::Unload => {
                    crate::session_cutscene_host::release_session_cutscene_host(self);
                    self.gameplay_tick.cutscene_host.check_entity_block()?;
                    self.script_presentation
                        .restore_recording_hud(self.indicators.as_mut());
                    self.sound_arena.init();
                    mission_script_tick::presentation::destroy_film_streams(
                        &mut self.game_inline,
                        &mut self.game_lists,
                    );
                }
                mission_script_tick::CutsceneScriptCommand::DialogBegin {
                    left_actor,
                    right_actor,
                    raw: _,
                } => {
                    let owners = self.cutscene_host_parts_mut();
                    owners.host.begin_dialog(
                        left_actor,
                        right_actor,
                        owners.entities.as_ref().map(|w| &*w.actors),
                        owners.arena,
                    );
                }
                mission_script_tick::CutsceneScriptCommand::DialogEnd => {
                    self.gameplay_tick.cutscene_host.end_dialog();
                }
                mission_script_tick::CutsceneScriptCommand::DialogCamSwitch { actor, mode } => {
                    let owners = self.cutscene_host_parts_mut();
                    owners.host.switch_dialog_camera(
                        actor,
                        mode,
                        owners.entities.as_ref().map(|w| &*w.actors),
                        owners.arena,
                    );
                }
            }
        }

        Ok(())
    }

    /// Retain the bool API for explicit host starts. Automatic scene discovery
    /// reports a failed start at the next frame, even if its caller ignores it.
    pub fn try_start_rep_cutscene(&mut self, rep_path: &str) -> bool {
        if self.gameplay_tick.championship.active {
            return false;
        }
        match self.load_recording(rep_path, cutscene::Recording::Full) {
            Ok(()) => {
                self.gameplay_tick.mission_scripts.cutscene_playing_flag = true;
                true
            }
            Err(error) => {
                self.gameplay_tick.cutscene_host.recording_error =
                    Some(format!("RECLOADFULL {rep_path:?}: {error}"));
                false
            }
        }
    }

    /// Skip the currently playing `.rep` cutscene, stopping playback and
    /// clearing active cutscene camera/fade overrides.
    pub fn skip_active_cutscene(&mut self) {
        if self.gameplay_tick.cutscene_host.credits.take().is_some() {
            // The input ends ExecuteCredits, then playback resumes.
            return;
        }
        self.stop_recording_speech();
        let host = &self.gameplay_tick.cutscene_host;
        if host.recorder.state == crate::cutscene_recorder::CUTSCENE_PLAY || host.holds_entities() {
            self.with_recorder(|recorder, adapter| adapter.finish_playback(recorder));
        }
        let host = &mut self.gameplay_tick.cutscene_host;
        host.active_camera_pose = None;
        host.overlay_fade_alpha = 0.0;
        host.active_subtitle_id = None;
        host.active_subtitle_remaining_ms = 0;
        self.gameplay_tick.mission_scripts.cutscene_playing_flag = false;
    }

    /// Pop the next queued cutscene dubbing voice WAV path (e.g. `"sounds/00001234.wav"`).
    pub fn pop_cutscene_voice_path(&mut self) -> Option<String> {
        self.gameplay_tick.cutscene_host.pop_voice_path()
    }

    /// Tick a cutscene-only scene (`intro`, `intermezzo*`, `fmv*`): runs live
    /// mission scripts, drains/ticks the `.rep` cutscene host, and animates
    /// standing scene humans so characters never freeze in T-pose.
    pub fn tick_cutscene_scene_frame(&mut self, dt_ms: u32) -> Result<usize, String> {
        self.begin_mission_tick()?;
        self.gameplay_tick.cutscene_host.check_recording()?;
        let clamped_ms = dt_ms.clamp(GAME_TICK_MIN_MS, GAME_TICK_MAX_MS);
        let host = &self.gameplay_tick.cutscene_host;
        if host.credits.is_some() || host.suspended_tracks_ms.is_some() {
            self.drain_and_tick_cutscene_host(clamped_ms)?;
            return Ok(0);
        }

        let mut script_state = std::mem::take(&mut self.gameplay_tick.mission_scripts);
        let script_res = mission_script_tick::tick_mission_scripts_in_gameplay(
            self,
            &mut script_state,
            clamped_ms,
        );
        self.gameplay_tick.mission_scripts = script_state;
        let _ = script_res?;

        self.check_cutscene_scripts()?;
        self.drain_and_tick_cutscene_host(clamped_ms)?;
        self.tick_vehicle_lights(clamped_ms)?;
        self.tick_lip_sync(clamped_ms);
        self.tick_cutscene_animations(clamped_ms)
    }

    /// Start facial/jaw lip-sync speech morphing for `speech_stem` using
    /// `tables/dat/{speech_stem}.dat` via [`DabingOwner`] ->
    /// [`ModelArena::set_morph_weight`] (falling back to a deterministic
    /// 2.5-second phoneme envelope and/or jaw/head bone articulation when the
    /// `.dat` file or morph-capable face frame is absent).
    pub fn start_lip_sync_speech(&mut self, speech_stem: &str) {
        let speaker = self.resolve_gameplay_player_actor().map(Speaker::Human);
        self.start_speaker_lip_sync(speech_stem, speaker, None);
    }

    pub(super) fn start_speaker_lip_sync(
        &mut self,
        speech_stem: &str,
        speaker: Option<Speaker>,
        playback: Option<SpeechPlayback>,
    ) {
        // Explicit soundless API replaces any prior single-speaker fallback.
        // Live audio lines join `active_speech` (`ActiveSpeechPool`, up to 4
        // concurrent speakers) without resetting or cancelling other speakers.
        if playback.is_none()
            && (self.gameplay_tick.active_speech.is_some()
                || self.gameplay_tick.lip_sync_face_frame.is_some()
                || self.gameplay_tick.lip_sync_fallback_jaw.is_some()
                || self.gameplay_tick.lip_sync_fallback_ms != 0)
        {
            self.reset_lip_sync_state();
        }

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

        let total_frames = data_words.first().copied().unwrap_or(2).saturating_sub(1);
        let speech_duration_ms = playback.as_ref().map_or_else(
            || {
                total_frames
                    .saturating_mul(DABING_FRAME_TIME_MS)
                    .clamp(400, 10_000)
            },
            SpeechPlayback::duration_ms,
        );
        let root = speaker.and_then(|s| self.speaker_root(s));
        let (face, jaw) = speaker
            .zip(root)
            .map(|(speaker, root)| self.speech_targets(speaker, root))
            .unwrap_or_default();
        let target = face.or(jaw);
        let target_ref = target.map(|frame| self.arena.lookup_reference(frame));

        if playback.is_some() {
            // If this same speaker is already active in the pool, release ONLY
            // their prior channel/jaw so concurrent speakers stay undisturbed.
            if let Some(tref) = target_ref {
                let replaced = self
                    .gameplay_tick
                    .active_speech
                    .retain_and_collect_removed(|entry| entry.target != Some(tref));
                for old in replaced {
                    if let Some((jaw_frame, orig_pos, orig_rot)) =
                        self.gameplay_tick.lip_sync_fallback_jaw
                    {
                        if old.target.and_then(|r| self.speech_frame(r)) == Some(jaw_frame) {
                            self.gameplay_tick.lip_sync_fallback_jaw = None;
                            self.gameplay_tick.lip_sync_fallback_ms = 0;
                            if self.arena.frame(jaw_frame).is_ok() {
                                let _ = self.arena.set_frame_position(jaw_frame, orig_pos);
                                let _ = self.arena.graph.assign_rotation(jaw_frame, orig_rot);
                                let _ = self.arena.update_frame(jaw_frame);
                            }
                        }
                    }
                    self.release_active_speech_entry(old);
                }
            }
        }

        if let Some(face_frame) = face {
            self.gameplay_tick.lip_sync_face_frame = Some(face_frame);
            if playback.is_none() {
                self.gameplay_tick.lip_sync_fallback_jaw = None;
                self.gameplay_tick.lip_sync_fallback_ms = 0;
            }
        } else if let Some(jaw_frame) = jaw {
            if let Some((prev_jaw, prev_pos, prev_rot)) =
                self.gameplay_tick.lip_sync_fallback_jaw.take()
            {
                if prev_jaw != jaw_frame && self.arena.frame(prev_jaw).is_ok() {
                    let _ = self.arena.set_frame_position(prev_jaw, prev_pos);
                    let _ = self.arena.graph.assign_rotation(prev_jaw, prev_rot);
                    let _ = self.arena.update_frame(prev_jaw);
                }
            }
            let orig_pos = self
                .arena
                .frame_local_position(jaw_frame)
                .unwrap_or([0.0, 0.0, 0.0]);
            let orig_rot = self.arena.graph.frame_rotation(jaw_frame).unwrap_or(SQuat {
                wxyz: [1.0, 0.0, 0.0, 0.0],
            });
            self.gameplay_tick.lip_sync_face_frame = None;
            self.gameplay_tick.lip_sync_fallback_jaw = Some((jaw_frame, orig_pos, orig_rot));
            self.gameplay_tick.lip_sync_fallback_ms = speech_duration_ms;
        } else {
            self.gameplay_tick.lip_sync_face_frame = None;
            if playback.is_none() {
                self.gameplay_tick.lip_sync_fallback_jaw = None;
                self.gameplay_tick.lip_sync_fallback_ms = speech_duration_ms;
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
        let owner = &mut self.gameplay_tick.dabing_owner;
        let (preferred, kind) = match playback.as_ref().map(|line| line.owner) {
            Some(SpeechOwner::Recording { channel, .. }) => {
                (channel, crate::cutscene_recorder::DABING_KIND_CUTSCENE)
            }
            _ => (None, 1),
        };
        // The bridge checks availability before popping a line. Only the
        // explicit soundless API retains the native full-channel fallback.
        let channel = owner
            .bridge_channel(preferred)
            .unwrap_or_else(|| owner.dabing_get_free_chanel());
        if let Some(Speaker::Human(actor)) = speaker {
            let _ =
                owner.set_human_marker(channel, crate::dabing::DabingSpeakerId(actor.identity()));
        }
        let _ = owner.speak_marker(channel, speech_id, playback.is_some(), kind);
        let _ = owner.attach_data(channel, data_words);
        if let Some(frame) = target {
            let _ = owner.attach_face(channel, DabingFaceId(frame.0));
        }
        if let Some(playback) = playback {
            let entry = speech::ActiveSpeech {
                playback,
                channel,
                root: root.map(|frame| self.arena.lookup_reference(frame)),
                target: target_ref,
            };
            if let Some(evicted) = self.gameplay_tick.active_speech.push(entry) {
                if let Some((jaw_frame, orig_pos, orig_rot)) =
                    self.gameplay_tick.lip_sync_fallback_jaw
                {
                    if evicted.target.and_then(|r| self.speech_frame(r)) == Some(jaw_frame) {
                        self.gameplay_tick.lip_sync_fallback_jaw = None;
                        self.gameplay_tick.lip_sync_fallback_ms = 0;
                        if self.arena.frame(jaw_frame).is_ok() {
                            let _ = self.arena.set_frame_position(jaw_frame, orig_pos);
                            let _ = self.arena.graph.assign_rotation(jaw_frame, orig_rot);
                            let _ = self.arena.update_frame(jaw_frame);
                        }
                    }
                }
                self.release_active_speech_entry(evicted);
            }
        }
    }

    /// Tick human breathing/idle animations during cutscenes so standing actors
    /// never freeze in T-pose while interactive gameplay is paused.
    pub fn tick_cutscene_animations(&mut self, dt_ms: u32) -> Result<usize, String> {
        self.open_terminal_guard()?;
        let mut city_state = std::mem::take(&mut self.gameplay_tick.city_tick);
        let result = city_tick::tick_cutscene_human_animations(self, &mut city_state, dt_ms);
        self.gameplay_tick.city_tick = city_state;
        result
    }

    /// Drain and return the next non-zero native `HUMAN_TALK` speech ID staged
    /// by mission scripts (`staged_speech_ids`), skipping any `0` entries.
    pub fn pop_staged_speech_id(&mut self) -> Option<u32> {
        self.pop_staged_speech().map(|(_, speech_id)| speech_id)
    }

    pub(super) fn pop_staged_speech(&mut self) -> Option<(Option<ActorReferenceId>, u32)> {
        let queue = &mut self.gameplay_tick.mission_scripts.staged_speech_ids;
        while !queue.is_empty() {
            let (actor, speech_id) = queue.remove(0);
            if speech_id != 0 {
                return Some((actor, speech_id));
            }
        }
        None
    }

    pub(super) fn tick_lip_sync(&mut self, dt_ms: u32) {
        self.reconcile_speech();
        let jaw_frame = self.gameplay_tick.lip_sync_fallback_jaw.map(|jaw| jaw.0);
        let mut allowed_faces: Vec<FrameKey> = self
            .gameplay_tick
            .active_speech
            .iter()
            .filter_map(|entry| entry.target.and_then(|r| self.speech_frame(r)))
            .filter(|&frame| {
                Some(frame) != jaw_frame
                    && self.arena.morph_level_count(frame).unwrap_or(0) > 0
                    && self.arena.morph_region_count(frame).unwrap_or(0) > 0
            })
            .collect();
        if let Some(primary_face) = self.gameplay_tick.lip_sync_face_frame {
            if !allowed_faces.contains(&primary_face) {
                allowed_faces.push(primary_face);
            }
        }

        let primary_channel = self
            .gameplay_tick
            .active_speech
            .primary()
            .map(|entry| entry.channel);
        let ended_secondary: Vec<crate::dabing::SpeechClock> = self
            .gameplay_tick
            .active_speech
            .iter()
            .filter(|entry| Some(entry.channel) != primary_channel)
            .filter(|entry| {
                entry.playback.position_ms().is_none()
                    && self
                        .gameplay_tick
                        .dabing_owner
                        .channel(entry.channel)
                        .is_ok_and(|ch| ch.state == crate::dabing::DABING_STATE_SPEAKING)
            })
            .map(speech::ActiveSpeech::clock)
            .collect();
        for sec_clock in ended_secondary {
            let mut sec_sink = ArenaDabingFaceSink {
                arena: &mut self.arena,
                allowed_faces: allowed_faces.clone(),
                jaw_frame,
                jaw_open: 0.0,
                wrote_weight: false,
            };
            self.gameplay_tick.dabing_owner.tick_with_speech(
                &self.audio,
                &mut sec_sink,
                0,
                Some(sec_clock),
            );
        }

        let clock = self.gameplay_tick.active_speech.primary_clock();
        let mut sink = ArenaDabingFaceSink {
            arena: &mut self.arena,
            allowed_faces,
            jaw_frame,
            jaw_open: 0.0,
            wrote_weight: false,
        };
        self.gameplay_tick
            .dabing_owner
            .tick_with_speech(&self.audio, &mut sink, dt_ms, clock);
        let jaw_open = sink.jaw_open;
        let wrote_weight = sink.wrote_weight;

        if let Some((jaw_frame, orig_pos, orig_rot)) = self.gameplay_tick.lip_sync_fallback_jaw {
            if self.gameplay_tick.lip_sync_fallback_ms > 0 {
                let jaw_owner = self.gameplay_tick.active_speech.iter().find(|entry| {
                    entry.target.and_then(|r| self.speech_frame(r)) == Some(jaw_frame)
                });
                self.gameplay_tick.lip_sync_fallback_ms = if let Some(active) = jaw_owner {
                    active.playback.position_ms().map_or(0, |position| {
                        active.playback.duration_ms().saturating_sub(position)
                    })
                } else if self.gameplay_tick.active_speech.is_empty() {
                    self.gameplay_tick
                        .lip_sync_fallback_ms
                        .saturating_sub(dt_ms)
                } else {
                    0
                };
                if self.gameplay_tick.lip_sync_fallback_ms == 0 {
                    if self.arena.frame(jaw_frame).is_ok() {
                        let _ = self.arena.set_frame_position(jaw_frame, orig_pos);
                        let _ = self.arena.graph.assign_rotation(jaw_frame, orig_rot);
                        let _ = self.arena.update_frame(jaw_frame);
                    }
                } else if self.arena.frame(jaw_frame).is_ok() {
                    let open = if wrote_weight {
                        jaw_open
                    } else {
                        let phase = (self.gameplay_tick.lip_sync_fallback_ms as f32) * 0.025;
                        phase.sin().mul_add(0.5, 0.5)
                    }
                    .clamp(0.0, 1.0);
                    let pos = [
                        orig_pos[0],
                        flush_pc24(orig_pos[1] - open * 0.015),
                        orig_pos[2],
                    ];
                    let rot = SQuat::try_make_axis_angle_reduced([1.0, 0.0, 0.0], open * 0.14)
                        .map(|q| orig_rot.compose(q))
                        .unwrap_or(orig_rot);
                    let _ = self.arena.set_frame_position(jaw_frame, pos);
                    let _ = self.arena.graph.assign_rotation(jaw_frame, rot);
                    let _ = self.arena.update_frame(jaw_frame);
                }
            }
        } else if self.gameplay_tick.lip_sync_fallback_ms > 0 {
            self.gameplay_tick.lip_sync_fallback_ms = self
                .gameplay_tick
                .lip_sync_fallback_ms
                .saturating_sub(dt_ms);
        }

        self.reconcile_speech();
    }

    pub(super) fn reset_lip_sync_state(&mut self) {
        let active_entries = self.gameplay_tick.active_speech.drain_all();
        let face_frame = self.gameplay_tick.lip_sync_face_frame.take();
        let jaw = self.gameplay_tick.lip_sync_fallback_jaw.take();
        if !active_entries.is_empty() {
            for line in active_entries {
                self.release_active_speech_entry(line);
            }
        } else {
            let allowed_faces = face_frame.into_iter().collect();
            let mut sink = ArenaDabingFaceSink {
                arena: &mut self.arena,
                allowed_faces,
                jaw_frame: jaw.map(|jaw| jaw.0),
                jaw_open: 0.0,
                wrote_weight: false,
            };
            self.gameplay_tick
                .dabing_owner
                .recorder_close_reset(&mut sink, &self.audio);
            if let Some(frame) = face_frame {
                let regions = self.arena.morph_region_count(frame).unwrap_or(0);
                let levels = self.arena.morph_level_count(frame).unwrap_or(0);
                for r in 0..regions {
                    for l in 0..levels {
                        let _ = self.arena.set_morph_weight(frame, r as i32, l as i32, 0.0);
                    }
                }
            }
        }
        if let Some((jaw_frame, orig_pos, orig_rot)) = jaw {
            if self.arena.frame(jaw_frame).is_ok() {
                let _ = self.arena.set_frame_position(jaw_frame, orig_pos);
                let _ = self.arena.graph.assign_rotation(jaw_frame, orig_rot);
                let _ = self.arena.update_frame(jaw_frame);
            }
        }
        self.gameplay_tick.lip_sync_fallback_ms = 0;
    }
}
