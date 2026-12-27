//! Cutscene calls return their scene/actor leases before re-entering the VM.
//! This is session composition, not a separate recorder or script scheduler.
#![forbid(unsafe_code)]

use super::{mission_script_tick, MissionLoadSession};
use crate::cutscene_recorder::{CutsceneRecorder, CUTSCENE_PLAY};
use crate::mission_content_loading::{NamedGlobalProgramError, NamedGlobalProgramOutcome};
use crate::mission_load_session::{SessionGameDiffPrograms, GAME_INIT_PROGRAM_LOCALES};
use crate::script_scheduler::DispatchBudget;
use crate::session_cutscene_host::LiveCutsceneHostAdapter;
pub(super) use crate::session_cutscene_host::Recording;

impl MissionLoadSession {
    /// Decide at boot, before the first detector dispatch. A silent interval
    /// is part of the authored program, including the delay before RECLOAD.
    pub fn script_owns_presentation(&self, mission: &str) -> bool {
        if self.gameplay_tick.championship.active {
            return false;
        }
        if crate::campaign_missions::script_owns_chapter(mission) {
            return true;
        }
        if !crate::cutscene_camera::is_cutscene_scene(mission) {
            return false;
        }
        self.loader.as_ref().is_some_and(|loader| {
            let world = &loader.content.actors.world;
            !loader.content.programs().is_empty()
                || world.owned_actor_references().any(|actor| {
                    world
                        .detector(actor)
                        .ok()
                        .and_then(|d| d.program())
                        .is_some()
                        || world.entity(actor).ok().and_then(|e| e.program()).is_some()
                })
        })
    }

    /// Retain the host's recording search for standalone scenes without a
    /// program. Both boot routes arrive here before attaching the audio device.
    pub fn start_unowned_recording(&mut self, mission: &str) -> Result<(), String> {
        if !crate::cutscene_camera::is_cutscene_scene(mission)
            || self.script_owns_presentation(mission)
            || self.gameplay_tick.championship.active
            || self.gameplay_tick.cutscene_host.is_playing()
        {
            return Ok(());
        }
        if let Some(path) =
            crate::session_cutscene_host::auto_discover_rep_for_mission(mission, &self.installation)
        {
            if !self.try_start_rep_cutscene(&path) {
                self.gameplay_tick.cutscene_host.check_recording()?;
                return Err(format!("could not start recording {path:?}"));
            }
        }
        Ok(())
    }

    /// Stage the VM's current IShows in the same music layer as other host
    /// audio. Device-less capture and muted output consume the same frames.
    pub fn stage_script_streams(
        &mut self,
        bridge: &mut crate::session_vehicle_audio_bridge::GameplayAudioBridge,
        frames: usize,
    ) -> Result<(), String> {
        bridge.stage_script_streams(
            &self.installation,
            &mut self.game_inline.stream_shows,
            frames,
        )
    }

    pub(super) fn with_recorder<T>(
        &mut self,
        run: impl FnOnce(&mut CutsceneRecorder, &mut LiveCutsceneHostAdapter<'_>) -> T,
    ) -> T {
        let mut recorder = std::mem::take(&mut self.gameplay_tick.cutscene_host.recorder);
        let result = run(
            &mut recorder,
            &mut LiveCutsceneHostAdapter::new(self.cutscene_host_parts_mut()),
        );
        self.gameplay_tick.cutscene_host.recorder = recorder;
        result
    }

    pub(super) fn load_recording(&mut self, name: &str, kind: Recording) -> Result<(), String> {
        if self.gameplay_tick.championship.active {
            return Err("story recording disabled in Championship".into());
        }
        let result =
            LiveCutsceneHostAdapter::new(self.cutscene_host_parts_mut()).load_recording(name, kind);
        if result.is_ok() && kind == Recording::Full {
            self.game_inline.subtitles.clear();
        }
        self.reconcile_speech();
        result
    }

    pub(super) fn advance_recording(&mut self, dt_ms: u32) -> Result<(), String> {
        let host = &mut self.gameplay_tick.cutscene_host;
        host.check_entity_block()?;
        if host.tick_credits(dt_ms) {
            return Ok(());
        }
        let resume = host.suspended_tracks_ms.take();
        if resume.is_none() {
            host.tick_subtitle_timer(dt_ms);
        }
        if host.recorder.state != CUTSCENE_PLAY {
            return Ok(());
        }
        let dt_ms = resume.unwrap_or(dt_ms);
        self.with_recorder(|recorder, adapter| {
            if resume.is_some() {
                recorder.tick_remaining_tracks(dt_ms, adapter);
            } else {
                recorder.advance_time_ms(dt_ms);
                recorder.tick(dt_ms, adapter);
            }
        });
        let mut budget = DispatchBudget::new(mission_script_tick::PER_TICK_SCRIPT_DISPATCH_BUDGET)
            .map_err(|error| format!("recording script budget: {error:?}"))?;
        while let Some(name) = self
            .gameplay_tick
            .cutscene_host
            .pending_global_program
            .take()
        {
            // Game difference programs precede mission programs. A native
            // lookup miss returns to the recorder without calling anything
            // (mafia-re 2a0d9f5 game/mission/Mission.cpp:500-513).
            // A reentrant RECUNLOAD or RECLOAD replaces the transport. Only
            // the recorder that issued this call has a suffix to resume.
            self.gameplay_tick.cutscene_host.suspended_tracks_ms = Some(dt_ms);
            let mut diagnostic = mission_script_tick::LiveMissionScriptDiagnostic::default();
            let result = self.run_owned_global_program_in_world(
                name.as_bytes(),
                &mut SessionGameDiffPrograms,
                &mut budget,
                &mut diagnostic,
                GAME_INIT_PROGRAM_LOCALES,
            );
            let scripts = &mut self.gameplay_tick.mission_scripts;
            scripts.diagnostic_beeps = scripts.diagnostic_beeps.saturating_add(diagnostic.beeps);
            match result {
                Ok(
                    NamedGlobalProgramOutcome::GameHandled
                    | NamedGlobalProgramOutcome::MissionHandled { .. },
                ) => {}
                Ok(NamedGlobalProgramOutcome::NoMatch) => {
                    eprintln!(
                        "{}: GlobalProgramRun {name:?} found no matching program",
                        self.recording_location()
                    );
                }
                Err(error) => {
                    let location = match &error {
                        NamedGlobalProgramError::Runtime { index, .. } => self
                            .loader
                            .as_ref()
                            .and_then(|loader| loader.content.programs().get(*index))
                            .map(|program| program.command_location()),
                        _ => None,
                    }
                    .unwrap_or_else(|| format!("GlobalProgramRun {name:?}"));
                    return Err(format!("{location}: {error:?}"));
                }
            }
            let host = &mut self.gameplay_tick.cutscene_host;
            host.check_entity_block()?;
            if host.suspended_tracks_ms.is_none() {
                return Ok(());
            }
            if host.credits.is_some() {
                // ExecuteCredits blocks inside GlobalProgramRun. The program
                // cursor already advanced, the sound/actor cursors did not.
                return Ok(());
            }
            host.suspended_tracks_ms = None;
            if !host.is_playing() {
                break;
            }
            self.with_recorder(|recorder, adapter| recorder.tick_remaining_tracks(dt_ms, adapter));
        }
        let host = &mut self.gameplay_tick.cutscene_host;
        host.check_entity_block()?;
        if host.recorder.state != CUTSCENE_PLAY {
            // Host playback can finish without a following RECUNLOAD.
            self.effects.destroy_cutscene_particles();
            host.active_camera_pose = None;
            host.overlay_fade_alpha = 0.0;
        }
        Ok(())
    }

    pub(super) fn recording_location(&self) -> String {
        let host = &self.gameplay_tick.cutscene_host;
        let source = host.recording_source.as_deref().unwrap_or("cutscene");
        let name = host
            .active_rep_name
            .as_deref()
            .unwrap_or("<no active recording>");
        format!("{source}, {name:?} at {} ms", host.recorder.cur_time)
    }

    pub(super) fn check_cutscene_scripts(&self) -> Result<(), String> {
        let scripts = &self.gameplay_tick.mission_scripts;
        if let Some(error) = &scripts.global_init_frontier {
            return Err(format!("cutscene global initialization: {error}"));
        }
        if let Some(frontier) = scripts.frontiers.first() {
            let location = self
                .loader
                .as_ref()
                .and_then(|loader| {
                    let world = &loader.content.actors.world;
                    let program = mission_script_tick::actor_embedded_program(
                        world,
                        frontier.actor,
                        frontier.kind,
                    )?;
                    let name =
                        mission_script_tick::program_frame_name(world, &self.arena, frontier.actor);
                    Some(program.command_location_for(name))
                })
                .unwrap_or_else(|| {
                    format!(
                        "actor {:?} pc={} opcode={:?}",
                        frontier.actor, frontier.program_counter, frontier.opcode
                    )
                });
            return Err(format!("cutscene {location}: {}", frontier.reason));
        }
        Ok(())
    }
}
