//! Cutscene calls return their scene/actor leases before re-entering the VM.
//! This is session composition, not a separate recorder or script scheduler.
#![forbid(unsafe_code)]

use super::{mission_script_tick, raycast_static_fraction_in_collision, MissionLoadSession};
use crate::actor_world::{ActorSource, ActorVtable};
use crate::cutscene_recorder::{CutsceneRecorder, CUTSCENE_PLAY};
use crate::frame_transform::FrameKey;
use crate::game_collision::GameCollision;
use crate::mission_components::WebPathView;
use crate::mission_content_loading::{NamedGlobalProgramError, NamedGlobalProgramOutcome};
use crate::mission_load_session::{SessionGameDiffPrograms, GAME_INIT_PROGRAM_LOCALES};
use crate::script_scheduler::DispatchBudget;
use crate::session_cutscene_host::LiveCutsceneHostAdapter;
pub(super) use crate::session_cutscene_host::Recording;
use lhr_decomp_parity::program_cutscene_effects::{
    CutsceneEntrySpec, CutsceneHost as EffectsCutsceneHost,
    CutsceneRecording as EffectsCutsceneRecording, CutsceneRecords as EffectsCutsceneRecords,
    Effects as ParityEffects, CUTSCENE_PLAY as EFFECTS_CUTSCENE_PLAY,
    CUTSCENE_STOPPED as EFFECTS_CUTSCENE_STOPPED,
};
use lhr_decomp_parity::vc6_recorder_parity::{
    ActorId as ParityActorId, AnimSetHandle, CutsceneRecorder as ParityCutsceneRecorder,
    CutsceneRecords as ParityCutsceneRecords, CutsceneSpeedKey as ParitySpeedKey,
    CutsceneSubtitle as ParitySubtitle, ExplosionParams, ModelId,
    RecorderHost as ParityRecorderHost, SeagullFlock, SeagullHost, ShowHost as ParityShowHost,
    Vc6Rng, Vec3 as ParityVec3, WebNode as ParityWebNode, WebPath as ParityWebPath, WEBF_STOP,
};
use std::collections::BTreeMap;

fn fixed_cstr(bytes: &[u8]) -> &str {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    std::str::from_utf8(&bytes[..end]).unwrap_or("")
}

#[derive(Default)]
struct LiveRecorderParityHost {
    actor_flags: BTreeMap<ParityActorId, u32>,
    anim_dirs: Vec<String>,
    overlay_texture: Option<String>,
    overlay_opaque: bool,
    overlay_fade: f32,
    overlay_color: u32,
    last_dabing_time_ms: Option<u32>,
}

impl ParityRecorderHost for LiveRecorderParityHost {
    fn get_actor_type(&self, _actor_id: ParityActorId) -> i32 {
        0
    }

    fn get_actor_frame_name(&self, _actor_id: ParityActorId) -> Option<String> {
        None
    }

    fn get_actor_flags(&self, actor_id: ParityActorId) -> u32 {
        self.actor_flags.get(&actor_id).copied().unwrap_or(0)
    }

    fn set_actor_flags(&mut self, actor_id: ParityActorId, flags: u32) {
        self.actor_flags.insert(actor_id, flags);
    }

    fn set_cutscene_play(&mut self, _actor_id: ParityActorId, _on: bool) {}

    fn set_cutscene_record(&mut self, _actor_id: ParityActorId, _on: bool) {}

    fn get_actor_records(&self, _actor_id: ParityActorId) -> Option<ParityCutsceneRecords> {
        None
    }

    fn set_actor_records(
        &mut self,
        _actor_id: ParityActorId,
        _records: Option<ParityCutsceneRecords>,
    ) {
    }

    fn clear_actor_first_block(&mut self, _actor_id: ParityActorId) {}

    fn place_at_time(&mut self, _actor_id: ParityActorId, _time: i32) -> bool {
        true
    }

    fn play_record(&mut self, _actor_id: ParityActorId, _time: i32) {}

    fn play_step(&mut self, _actor_id: ParityActorId, _time: u32) {}

    fn create_animation_set(&mut self) -> AnimSetHandle {
        0
    }

    fn open_animation_set(&mut self, _handle: AnimSetHandle, _path: &str) -> bool {
        false
    }

    fn set_anim_set_options(&mut self, _handle: AnimSetHandle, _options: u32) {}

    fn get_anim_set_end_time(&self, _handle: AnimSetHandle) -> i32 {
        0
    }

    fn release_animation_set(&mut self, _handle: AnimSetHandle) {}

    fn anim_cache_dirs(&self) -> &[String] {
        &self.anim_dirs
    }

    fn read_tck_bytes(&self, _path: &str) -> Option<Vec<u8>> {
        None
    }

    fn set_overlay_texture(&mut self, name: Option<&str>, opaque: bool, _reload: bool) {
        self.overlay_texture = name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        self.overlay_opaque = self.overlay_texture.is_some() && opaque;
    }

    fn set_overlay_fade(&mut self, fade: f32, color: u32) {
        self.overlay_fade = if fade.is_finite() {
            fade.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.overlay_color = color;
    }

    fn dabing_tick(&mut self, time: u32) {
        self.last_dabing_time_ms = Some(time);
    }

    fn write_file(&mut self, _path: &str, _data: &[u8]) -> bool {
        false
    }

    fn read_file(&self, _path: &str) -> Option<Vec<u8>> {
        None
    }
}

#[derive(Default)]
struct LiveCutsceneShowAdapter {
    position_us: u32,
    pending_event: u32,
    synced: bool,
}

impl ParityShowHost for LiveCutsceneShowAdapter {
    fn open(&mut self, _name: &str, _open_flags: u32) -> bool {
        true
    }

    fn play(&mut self) {
        self.synced = true;
    }

    fn pause(&mut self) {
        self.synced = true;
    }

    fn stop(&mut self) {
        self.position_us = 0;
        self.synced = true;
    }

    fn get_current_pos(&self) -> u32 {
        self.position_us
    }

    fn set_current_pos(&mut self, pos: u32) {
        self.position_us = pos;
        self.synced = true;
    }

    fn get_event(&mut self) -> u32 {
        let ev = self.pending_event;
        self.pending_event = 0;
        ev
    }

    fn release(&mut self) {
        self.synced = false;
    }
}

struct LiveSeagullHost<'a> {
    actor_pos: ParityVec3,
    web_path: ParityWebPath,
    collision: &'a GameCollision,
    models: Vec<(ParityVec3, ParityVec3)>,
}

impl<'a> LiveSeagullHost<'a> {
    fn new(
        actor_pos: [f32; 3],
        web_view: Option<WebPathView<'_>>,
        collision: &'a GameCollision,
    ) -> Self {
        let anchor = ParityVec3::new(actor_pos[0], actor_pos[1], actor_pos[2]);
        let web_path = project_seagull_web_path(web_view, anchor);
        Self {
            actor_pos: anchor,
            web_path,
            collision,
            models: Vec::new(),
        }
    }
}

impl SeagullHost for LiveSeagullHost<'_> {
    fn actor_game_init(&mut self, _actor_id: ParityActorId) {}

    fn actor_game_done(&mut self, _actor_id: ParityActorId) {}

    fn get_frame_world_pos(&self, _actor_id: ParityActorId) -> ParityVec3 {
        self.actor_pos
    }

    fn web_path(&self) -> &ParityWebPath {
        &self.web_path
    }

    fn create_model(&mut self) -> ModelId {
        self.models
            .push((ParityVec3::ZERO, ParityVec3::new(0.0, 0.0, 1.0)));
        self.models.len() as ModelId
    }

    fn set_model_pos(&mut self, model_id: ModelId, pos: ParityVec3) {
        if let Some(slot) = model_id
            .checked_sub(1)
            .and_then(|idx| self.models.get_mut(idx as usize))
        {
            slot.0 = pos;
        }
    }

    fn get_model_pos(&self, model_id: ModelId) -> ParityVec3 {
        model_id
            .checked_sub(1)
            .and_then(|idx| self.models.get(idx as usize))
            .map_or(ParityVec3::ZERO, |slot| slot.0)
    }

    fn set_model_dir(&mut self, model_id: ModelId, dir: ParityVec3, _roll: f32) {
        if let Some(slot) = model_id
            .checked_sub(1)
            .and_then(|idx| self.models.get_mut(idx as usize))
        {
            slot.1 = dir;
        }
    }

    fn get_model_dir(&self, model_id: ModelId) -> ParityVec3 {
        model_id
            .checked_sub(1)
            .and_then(|idx| self.models.get(idx as usize))
            .map_or(ParityVec3::new(0.0, 0.0, 1.0), |slot| slot.1)
    }

    fn link_model_to_primary_sector(&mut self, _model_id: ModelId) {}

    fn update_model(&mut self, _model_id: ModelId) {}

    fn set_frame_sector(&mut self, _model_id: ModelId) {}

    fn open_model(&mut self, _model_id: ModelId, _path: &str) {}

    fn release_model(&mut self, model_id: ModelId) {
        if let Some(slot) = model_id
            .checked_sub(1)
            .and_then(|idx| self.models.get_mut(idx as usize))
        {
            *slot = (ParityVec3::ZERO, ParityVec3::ZERO);
        }
    }

    fn test_line_v(
        &self,
        pos: ParityVec3,
        step: ParityVec3,
        _flags: u32,
        flags2: u32,
    ) -> Option<ParityVec3> {
        let from = [pos.x, pos.y, pos.z];
        let to = [pos.x + step.x, pos.y + step.y, pos.z + step.z];
        let frac = raycast_static_fraction_in_collision(self.collision, from, to, flags2)?;
        Some(ParityVec3::new(
            pos.x + step.x * frac,
            pos.y + step.y * frac,
            pos.z + step.z * frac,
        ))
    }

    fn new_explosion(&mut self, _params: ExplosionParams) {}
}

fn synthetic_seagull_ring(anchor: ParityVec3) -> ParityWebPath {
    let base_y = anchor.y;
    let top_y = anchor.y + 8.0;
    let r = 12.0_f32;
    ParityWebPath {
        nodes: vec![
            ParityWebNode {
                pos: ParityVec3::new(anchor.x - r, base_y, anchor.z - r),
                flags: WEBF_STOP,
                conns: vec![3, 1],
            },
            ParityWebNode {
                pos: ParityVec3::new(anchor.x + r, top_y, anchor.z - r),
                flags: WEBF_STOP,
                conns: vec![0, 2],
            },
            ParityWebNode {
                pos: ParityVec3::new(anchor.x + r, top_y, anchor.z + r),
                flags: WEBF_STOP,
                conns: vec![1, 3],
            },
            ParityWebNode {
                pos: ParityVec3::new(anchor.x - r, base_y, anchor.z + r),
                flags: WEBF_STOP,
                conns: vec![2, 0],
            },
        ],
    }
}

fn project_seagull_web_path(view: Option<WebPathView<'_>>, anchor: ParityVec3) -> ParityWebPath {
    let Some(view) = view else {
        return synthetic_seagull_ring(anchor);
    };
    let count = (view.node_count() as usize).min(u16::MAX as usize);
    if count < 3 {
        return synthetic_seagull_ring(anchor);
    }
    let mut nodes = Vec::with_capacity(count);
    for idx in 0..count {
        let Some(node) = view.node(idx) else {
            return synthetic_seagull_ring(anchor);
        };
        let pos = node.pos();
        if !pos.iter().all(|c| c.is_finite()) {
            return synthetic_seagull_ring(anchor);
        }
        let conn_count = usize::from(node.connection_count());
        let mut conns = Vec::with_capacity(conn_count);
        for slot in 0..conn_count {
            if let Some(edge) = node.connection(slot) {
                let target = usize::from(edge.node_index);
                if target < count && target != idx {
                    conns.push(target);
                }
            }
        }
        nodes.push(ParityWebNode {
            pos: ParityVec3::new(pos[0], pos[1], pos[2]),
            flags: node.flags(),
            conns,
        });
    }
    let candidate = ParityWebPath { nodes };
    if let Some(first) = candidate.get_near_node(anchor, -1.0, WEBF_STOP) {
        if candidate.nodes[first].conns.len() == 2 {
            let mut visited = 0usize;
            let mut cur = first;
            let mut prev = candidate.nodes[first].conns[0];
            while visited < 18 {
                if candidate.nodes[cur].conns.len() != 2 {
                    break;
                }
                let next = if candidate.nodes[cur].conns[0] == prev {
                    candidate.nodes[cur].conns[1]
                } else {
                    candidate.nodes[cur].conns[0]
                };
                visited += 1;
                prev = cur;
                cur = next;
                if cur == first {
                    break;
                }
            }
            if visited >= 3 && cur == first {
                return candidate;
            }
        }
    }
    synthetic_seagull_ring(anchor)
}

#[derive(Clone, Debug, PartialEq)]
struct CutsceneParityTickSummary {
    scaled_time: u32,
    time_speed: f32,
    dabing_time_ms: Option<u32>,
    overlay_fade: f32,
    overlay_color: u32,
    overlay_opaque: bool,
    show_synced: bool,
    tracks_size: usize,
    active_recording_actors: usize,
}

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
        if result.is_ok() {
            if kind == Recording::Full {
                self.game_inline.subtitles.clear();
            }
            let _ = self.sync_loaded_recording_parity();
        }
        self.reconcile_speech();
        result
    }

    pub(super) fn advance_recording(&mut self, dt_ms: u32) -> Result<(), String> {
        if dt_ms > 0 {
            let _ = self.tick_ambient_seagull_flocks(dt_ms);
        }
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
        let parity_summary = self.sync_cutscene_playback_parity(dt_ms);
        let _parity_active = parity_summary.scaled_time > 0
            || parity_summary.time_speed > 0.0
            || parity_summary.dabing_time_ms.is_some()
            || parity_summary.overlay_fade > 0.0
            || parity_summary.overlay_color != 0
            || parity_summary.overlay_opaque
            || parity_summary.show_synced
            || parity_summary.tracks_size > 0
            || parity_summary.active_recording_actors > 0;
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
            self.finalize_cutscene_effects_parity();
            let host = &mut self.gameplay_tick.cutscene_host;
            host.active_camera_pose = None;
            host.overlay_fade_alpha = 0.0;
        }
        Ok(())
    }

    fn sync_loaded_recording_parity(&mut self) -> usize {
        let host = &self.gameplay_tick.cutscene_host;
        let mut fx_host = EffectsCutsceneHost::new();
        let mut fx_recording = EffectsCutsceneRecording::new();
        let mut bound_count = 0usize;

        for entry in &host.recorder.recording.actors {
            let rec_name = fixed_cstr(&entry.name);
            let frame_name = fixed_cstr(&entry.frame_name);
            let rec_id = fx_host.insert_records(EffectsCutsceneRecords::new());
            if let Some(actor_id) = entry.actor {
                fx_host.register_actor(actor_id, entry.actor_type, frame_name, Some(rec_id));
            }
            fx_recording.rec_add_actor(rec_name, entry.actor);
            fx_recording.add_entry(
                CutsceneEntrySpec {
                    add: true,
                    shared: entry.in_data,
                    name: rec_name,
                    actor_id: entry.actor,
                    records_id: Some(rec_id),
                    actor_type: entry.actor_type,
                },
                &mut fx_host,
            );
            if fx_recording.find_actor(rec_name).is_some() {
                bound_count = bound_count.saturating_add(1);
            }
        }
        fx_host.set_state(EFFECTS_CUTSCENE_PLAY);
        fx_recording.release_data();

        let mut fx_effects = ParityEffects::new();
        let _ = fx_effects.mission_start();

        let mut parity_rec = ParityCutsceneRecorder::new();
        parity_rec.state = host.recorder.state;
        parity_rec.speed_keys_on = host.recorder.speed_keys_on;
        parity_rec.actors.clone_from(&host.recorder.actors);
        parity_rec
            .recorded_actors
            .clone_from(&host.recorder.recorded_actors);
        parity_rec.speed_keys.keys = host
            .recorder
            .speed_keys
            .keys
            .iter()
            .map(|k| ParitySpeedKey {
                time: k.time,
                scaled_time: k.scaled_time,
                speed: k.speed,
            })
            .collect();
        let mut parity_host = LiveRecorderParityHost::default();
        parity_rec.set_time(host.recorder.cur_time, &mut parity_host);
        for &aid in &host.recorder.actors {
            let _ = parity_rec.has_actor(aid);
            let _ = parity_rec.has_actor2_only(aid);
        }
        for &aid in &host.recorder.recorded_actors {
            let _ = parity_rec.has_actor2_only(aid);
        }
        bound_count
    }

    fn sync_cutscene_playback_parity(&mut self, dt_ms: u32) -> CutsceneParityTickSummary {
        let cur_time;
        let has_speed_keys;
        let overlay_fade;
        let overlay_color;
        let overlay_texture;
        let overlay_opaque;
        let show_start;
        let mut parity_rec = ParityCutsceneRecorder::new();
        let mut active_recording_actors = 0usize;

        {
            let host = &self.gameplay_tick.cutscene_host;
            cur_time = host.recorder.cur_time;
            has_speed_keys =
                host.recorder.speed_keys_on && !host.recorder.speed_keys.keys.is_empty();
            overlay_fade = host.overlay_fade_alpha;
            overlay_color = host.overlay_fade_color;
            overlay_texture = host.active_overlay_texture_name().map(str::to_owned);
            overlay_opaque = host.overlay_is_opaque();
            show_start = host.recorder.cutscene_show_start;

            parity_rec.state = host.recorder.state;
            parity_rec.speed_keys_on = host.recorder.speed_keys_on;
            parity_rec.actors.clone_from(&host.recorder.actors);
            parity_rec
                .recorded_actors
                .clone_from(&host.recorder.recorded_actors);
            parity_rec.speed_keys.keys = host
                .recorder
                .speed_keys
                .keys
                .iter()
                .map(|k| ParitySpeedKey {
                    time: k.time,
                    scaled_time: k.scaled_time,
                    speed: k.speed,
                })
                .collect();
            parity_rec.subtitles.items = host
                .recorder
                .subtitles
                .items
                .iter()
                .map(|s| ParitySubtitle {
                    time: s.time,
                    duration: s.duration,
                    text_id: s.text_id,
                })
                .collect();
            parity_rec.subtitles.next = host.recorder.subtitles.next as usize;

            let mut fx_host = EffectsCutsceneHost::new();
            let mut fx_recording = EffectsCutsceneRecording::new();
            for entry in &host.recorder.recording.actors {
                let rec_name = fixed_cstr(&entry.name);
                let frame_name = fixed_cstr(&entry.frame_name);
                let rec_id = fx_host.insert_records(EffectsCutsceneRecords::new());
                if let Some(actor_id) = entry.actor {
                    fx_host.register_actor(actor_id, entry.actor_type, frame_name, Some(rec_id));
                }
                fx_recording.rec_add_actor(rec_name, entry.actor);
                fx_recording.add_entry(
                    CutsceneEntrySpec {
                        add: true,
                        shared: entry.in_data,
                        name: rec_name,
                        actor_id: entry.actor,
                        records_id: Some(rec_id),
                        actor_type: entry.actor_type,
                    },
                    &mut fx_host,
                );
                if fx_recording.find_actor(rec_name).is_some() {
                    active_recording_actors = active_recording_actors.saturating_add(1);
                }
            }
            fx_host.set_state(EFFECTS_CUTSCENE_PLAY);
            fx_recording.release_data();
        }

        let mut parity_host = LiveRecorderParityHost::default();
        parity_rec.set_time(cur_time, &mut parity_host);
        parity_rec.tick_dabing(parity_rec.scaled_time, &mut parity_host);

        let overlay_active = overlay_fade > 0.0 || overlay_texture.is_some();
        if overlay_active {
            parity_rec.set_overlay(
                overlay_fade,
                overlay_color,
                overlay_texture.as_deref(),
                overlay_opaque,
                &mut parity_host,
            );
        }

        let active_stream_name = self
            .game_inline
            .stream_shows
            .shows
            .iter()
            .find(|s| s.playing || s.paused)
            .and_then(|s| s.name.as_deref())
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .map(str::to_owned);
        let mut show_adapter = LiveCutsceneShowAdapter::default();
        if let Some(stream_name) = active_stream_name.as_deref() {
            parity_rec.open_show(Some(stream_name), &mut show_adapter);
            parity_rec.set_show_start(show_start);
            parity_rec.tick_show(cur_time, &mut show_adapter);
        } else if show_start > 0 {
            parity_rec.open_show(Some("cutscene_show"), &mut show_adapter);
            parity_rec.set_show_start(show_start);
            parity_rec.tick_show(cur_time, &mut show_adapter);
        }

        let mut fx_effects = ParityEffects::new();
        let _ = fx_effects.mission_start();
        fx_effects.client_tick(dt_ms.min(i32::MAX as u32) as i32);

        let tracks_size = parity_rec.get_tracks_size();
        let host = &mut self.gameplay_tick.cutscene_host;
        if has_speed_keys && parity_rec.time_speed.is_finite() {
            host.recorder.scaled_time = parity_rec.scaled_time;
            host.recorder.time_speed = parity_rec.time_speed.clamp(0.05, 8.0);
        }
        if overlay_active {
            host.overlay_fade_alpha = parity_host.overlay_fade;
            host.overlay_fade_color = parity_host.overlay_color;
        }

        let _overlay_tex_synced = parity_host.overlay_texture.is_some();
        CutsceneParityTickSummary {
            scaled_time: parity_rec.scaled_time,
            time_speed: parity_rec.time_speed,
            dabing_time_ms: parity_host.last_dabing_time_ms,
            overlay_fade: parity_host.overlay_fade,
            overlay_color: parity_host.overlay_color,
            overlay_opaque: parity_host.overlay_opaque,
            show_synced: show_adapter.synced,
            tracks_size,
            active_recording_actors,
        }
    }

    fn finalize_cutscene_effects_parity(&self) {
        let mut fx_host = EffectsCutsceneHost::new();
        let mut fx_recording = EffectsCutsceneRecording::new();
        fx_recording.clear(&mut fx_host);
        fx_host.set_state(EFFECTS_CUTSCENE_STOPPED);
        let mut fx_effects = ParityEffects::new();
        let _ = fx_effects.mission_start();
        fx_effects.clear_emitters();
        fx_effects.mission_done();
    }

    fn tick_ambient_seagull_flocks(&mut self, dt_ms: u32) -> usize {
        let mut seagulls: Vec<(u32, FrameKey)> = Vec::new();
        if let Some(loader) = self.loader.as_ref() {
            let world = &loader.content.actors.world;
            for source in [
                ActorSource::Primary,
                ActorSource::Active,
                ActorSource::Static,
            ] {
                for slot in world.source(source) {
                    let Some(actor) = *slot else {
                        continue;
                    };
                    let id = actor.identity();
                    if seagulls.iter().any(|&(existing, _)| existing == id) {
                        continue;
                    }
                    let Ok(state) = world.state(actor) else {
                        continue;
                    };
                    if state.vtable != ActorVtable::Seagull {
                        continue;
                    }
                    if let Some(frame) = self.resolve_live_actor_frame(actor) {
                        seagulls.push((id, frame));
                    }
                }
            }
        }
        if seagulls.is_empty() {
            return 0;
        }
        let elapsed_seed = self.gameplay_tick.elapsed_ms as u32;
        let mut updated = 0usize;
        for (actor_id, frame) in seagulls {
            let Ok(world_pos) = self.arena.frame_world_position(frame) else {
                continue;
            };
            if !world_pos.iter().all(|c| c.is_finite()) {
                continue;
            }
            let (lead_pos, lead_dir) = {
                let mut host =
                    LiveSeagullHost::new(world_pos, self.navigation().web_path(), &self.collision);
                let mut rng = Vc6Rng::new(actor_id ^ elapsed_seed.wrapping_add(1));
                let mut flock = SeagullFlock::new(actor_id);
                flock.game_init(&mut host, &mut rng);
                flock.ai(dt_ms, &mut host, &mut rng);
                let pose = flock
                    .gulls
                    .first()
                    .map(|gull| (host.get_model_pos(gull.model_id), host.get_model_dir(gull.model_id)));
                flock.game_done(&mut host);
                match pose {
                    Some((pos, dir)) => (pos, dir),
                    None => continue,
                }
            };
            let next_pos = [lead_pos.x, lead_pos.y, lead_pos.z];
            if next_pos.iter().all(|c| c.is_finite()) {
                let _ = self.arena.set_frame_position(frame, next_pos);
                let next_dir = [lead_dir.x, lead_dir.y, lead_dir.z];
                let dir_len_sq = next_dir[0] * next_dir[0]
                    + next_dir[1] * next_dir[1]
                    + next_dir[2] * next_dir[2];
                if next_dir.iter().all(|c| c.is_finite()) && dir_len_sq > 1.0e-6 {
                    let _ = self.arena.set_frame_direction(frame, next_dir, 0.0);
                }
                let _ = self.arena.update_frame(frame);
                updated = updated.saturating_add(1);
            }
        }
        updated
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

#[cfg(test)]
mod tests {
    use super::super::tests::{open_gameplay_test_session, spawn_dummy_actor, TestFixture};
    use super::*;
    use crate::cutscene_recorder::{
        CutsceneActorEntry, CutsceneOverlayKey, CutsceneSpeedKey, CutsceneSubtitleItem,
        CUTSCENE_STOPPED, OVERLAYF_FADE_IN,
    };
    use crate::mission_load_session::MissionOwnedCounts;

    #[test]
    fn cutscene_parity_bridge_syncs_speed_keys_overlay_show_dabing_and_effects() {
        let fixture = TestFixture::new("cutscene-parity-bridge");
        let (mut session, _, _) = open_gameplay_test_session(&fixture);

        {
            let host = &mut session.gameplay_tick.cutscene_host;
            host.recorder.state = CUTSCENE_PLAY;
            host.recorder.closed = false;
            host.recorder.cur_time = 1000;
            host.recorder.speed_keys_on = true;
            host.recorder.speed_keys.keys = vec![
                CutsceneSpeedKey {
                    time: 0,
                    scaled_time: 0,
                    speed: 1.0,
                },
                CutsceneSpeedKey {
                    time: 1000,
                    scaled_time: 1000,
                    speed: 0.5,
                },
            ];
            host.recorder.subtitles.items = vec![CutsceneSubtitleItem {
                time: 500,
                duration: 2000,
                text_id: 42,
            }];
            host.recorder.actors.push(7);
            host.recorder.recorded_actors.push(9);
            host.recorder.cutscene_show_start = 200;
            let mut rec_name = [0u8; 36];
            rec_name[..4].copy_from_slice(b"hum0");
            let mut frame_name = [0u8; 36];
            frame_name[..5].copy_from_slice(b"Tommy");
            host.recorder.recording.actors.push(CutsceneActorEntry {
                in_data: false,
                actor_type: 3,
                frame_name,
                name: rec_name,
                actor: Some(7),
                records: None,
            });
            host.recorder.overlay.keys = vec![CutsceneOverlayKey {
                flags: OVERLAYF_FADE_IN | 1600,
                fade_out: 0.0,
                fade_in: 800.0,
                color: 0x0011_2233,
                texture: [0; 16],
            }];
        }

        assert_eq!(session.sync_loaded_recording_parity(), 1);
        session.advance_recording(400).unwrap();

        let host = &session.gameplay_tick.cutscene_host;
        assert_eq!(host.recorder.cur_time, 1400);
        // VC6 C_recorder::SetTime: (1400 - 1000) * 0.5 + 1000 == 1200.
        assert_eq!(host.recorder.scaled_time, 1200);
        assert!((host.recorder.time_speed - 0.5).abs() < 1.0e-5);
        assert!((host.overlay_fade_alpha - 0.75).abs() < 1.0e-5);
        assert_eq!(host.overlay_fade_color, 0x0011_2233);

        let summary = session.sync_cutscene_playback_parity(100);
        assert_eq!(summary.scaled_time, 1200);
        assert_eq!(summary.dabing_time_ms, Some(1200));
        assert!(summary.show_synced);
        assert_eq!(summary.active_recording_actors, 1);

        // Transition out of playback cleans up parity effects state cleanly.
        session.gameplay_tick.cutscene_host.recorder.state = CUTSCENE_STOPPED;
        session.finalize_cutscene_effects_parity();

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn ambient_seagull_flock_updates_live_seagull_actor_with_zero_leaks() {
        let fixture = TestFixture::new("seagull-flock-live");
        let (mut session, scene, _) = open_gameplay_test_session(&fixture);
        let start_pos = [12.0_f32, 4.0, -8.0];
        let (_actor, frame) =
            spawn_dummy_actor(&mut session, scene, 23, start_pos, [0.0, 0.0, 1.0]);

        let updated = session.tick_ambient_seagull_flocks(250);
        assert_eq!(updated, 1);

        let new_pos = session.arena.frame_world_position(frame).unwrap();
        assert!(new_pos.iter().all(|c| c.is_finite()));
        assert_ne!(new_pos, start_pos);

        // Also exercises the live hook inside `advance_recording`.
        session.advance_recording(100).unwrap();
        let after_pos = session.arena.frame_world_position(frame).unwrap();
        assert!(after_pos.iter().all(|c| c.is_finite()));

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }
}
