//! The interactive window and the capture host consume the same audio
//! blocks. An absent device discards a block after advancing its cursors.
//! Stereo sample positions are counted in integers with a remainder in
//! thousandths of a frame, including at the 16 ms simulation cadence.
#![forbid(unsafe_code)]
use super::*;
use lhr_engine::{
    collision_query::{CollisionLineOutputs, CollisionLineRequest, CollisionTraversalState},
    dabing::{DABING_STATE_SCENE_SOUND, DABING_STATE_SPEAKING, NUM_DABING_CHANELS},
    frame_transform::{FrameKey, FrameKind},
    game_collision::{NoDynamicCollisionResolver, SessionLineHitTarget},
    script_scheduler::ActorReferenceId,
};

const DEFAULT_HOST_MUSIC_GAIN: f32 = 0.35;
const GROUND_MATERIAL_RAY_UP_M: f32 = 1.2;
const GROUND_MATERIAL_RAY_DEPTH_M: f32 = 3.0;
const MAX_FRAME_ANCESTOR_WALK: usize = 32;

pub(super) struct Playback {
    pub(super) bridge: GameplayAudioBridge,
    music_loader: mafia_music::AsyncMusicTrackLoader,
    async_music_enabled: bool,
    pending_music_gain: f32,
    pending_music_is_radio: bool,
    active_music_track: Option<String>,
    last_mise01_phase: Option<Mise01Phase>,
    last_vehicle_model: Option<String>,
    last_footstep_surface: Option<FootstepSurface>,
    scripted: bool,
    pub(super) chapter_voice_tracks: Vec<String>,
    next_chapter_voice_index: usize,
    chapter_voice_elapsed_ms: u32,
    scratch: Vec<f32>,
    remainder: u64,
}

impl Default for Playback {
    fn default() -> Self {
        Self {
            bridge: GameplayAudioBridge::default(),
            music_loader: mafia_music::AsyncMusicTrackLoader::new(),
            async_music_enabled: false,
            pending_music_gain: DEFAULT_HOST_MUSIC_GAIN,
            pending_music_is_radio: false,
            active_music_track: None,
            last_mise01_phase: None,
            last_vehicle_model: None,
            last_footstep_surface: None,
            scripted: false,
            chapter_voice_tracks: Vec::new(),
            next_chapter_voice_index: 0,
            chapter_voice_elapsed_ms: 0,
            scratch: Vec::new(),
            remainder: 0,
        }
    }
}

/// Map a native Mafia 1 KLZ `g_material.h` surface material ID (`(properties >> 24) as u8`)
/// to a descriptive material name consumed by [`FootstepSurface::from_material_name`].
pub(super) fn klz_material_id_to_name(material_id: u8) -> Option<&'static str> {
    match material_id {
        1 => Some("asphalt"),     // MAT_ASPHALT
        2 => Some("paving"),      // MAT_PAVING
        3 => Some("concrete"),    // MAT_SIDEWALK
        5 => Some("grass"),       // MAT_GRASS
        6 => Some("sand"),        // MAT_SAND
        7 => Some("soil"),        // MAT_SOIL
        8 => Some("gravel"),      // MAT_GRAVEL
        10 => Some("metal"),      // MAT_RAILS
        13..=15 => Some("wood"),  // MAT_WOOD_0 / MAT_WOOD_30 / MAT_WOOD_70
        19 | 20 => Some("metal"), // MAT_METAL_STRUCTURE / MAT_SHEET_METAL
        30 | 31 => Some("water"), // MAT_WATER / MAT_WATER_DEATH
        37 => Some("dirt"),       // MAT_DIRTY_ALLEY
        _ => None,
    }
}

fn frame_world_or_local_pos(arena: &ModelArena, frame: FrameKey) -> Option<[f32; 3]> {
    let state = arena.state(frame).ok()?;
    let world_pos = [
        state.world.elements[12],
        state.world.elements[13],
        state.world.elements[14],
    ];
    if vec3_is_finite(world_pos) && vec3_is_nonzero(world_pos) {
        return Some(world_pos);
    }
    let local_pos = [
        state.local.elements[12],
        state.local.elements[13],
        state.local.elements[14],
    ];
    if vec3_is_finite(local_pos) && vec3_is_nonzero(local_pos) {
        return Some(local_pos);
    }
    vec3_is_finite(world_pos).then_some(world_pos)
}

fn resolve_actor_frame_key(
    session: &MissionLoadSession,
    actor: ActorReferenceId,
) -> Option<FrameKey> {
    let loader = session.loader()?;
    let state = loader.content.actors.world.state(actor).ok()?;
    let frame_ref = state.frame_id()?;
    let frame_key = FrameKey(frame_ref.identity());
    session
        .arena()
        .frame(frame_key)
        .is_ok()
        .then_some(frame_key)
}

fn resolve_actor_world_pos_by_id(session: &MissionLoadSession, actor_id: u32) -> Option<[f32; 3]> {
    let loader = session.loader()?;
    let world = &loader.content.actors.world;
    let actor = world
        .owned_actor_references()
        .find(|candidate| candidate.identity() == actor_id)?;
    if let Some(frame_key) = resolve_actor_frame_key(session, actor) {
        if let Some(pos) = frame_world_or_local_pos(session.arena(), frame_key) {
            return Some(pos);
        }
    }
    let pos = world.state(actor).ok()?.pos();
    vec3_is_finite(pos).then_some(pos)
}

fn is_frame_under_root(arena: &ModelArena, root: FrameKey, mut candidate: FrameKey) -> bool {
    for _ in 0..MAX_FRAME_ANCESTOR_WALK {
        if candidate == root {
            return true;
        }
        let Some(parent) = arena.links(candidate).ok().and_then(|links| links.parent) else {
            break;
        };
        candidate = parent;
    }
    false
}

/// Pure spatialization policy for active speech:
/// - Returns `None` when the speaker is the player (Tommy self-monologue) or
///   off-screen narration (`speaker_actor_id == None` and no non-player face).
/// - Returns `Some(pos)` for named/scripted NPCs or non-player cutscene models.
pub(super) fn resolve_voice_pos_for_speaker(
    speaker_actor_id: Option<u32>,
    player_actor_id: Option<u32>,
    actor_pos: Option<[f32; 3]>,
    face_pos: Option<[f32; 3]>,
    face_belongs_to_player: bool,
) -> Option<[f32; 3]> {
    if let Some(speaker_id) = speaker_actor_id {
        if player_actor_id == Some(speaker_id) {
            return None;
        }
        if let Some(pos) = actor_pos.filter(|p| vec3_is_finite(*p)) {
            return Some(pos);
        }
    }
    if face_belongs_to_player {
        return None;
    }
    face_pos.filter(|p| vec3_is_finite(*p))
}

/// Resolve the 3D world position of the currently speaking non-player actor
/// from `session`'s active dubbing/lip-sync state, keeping `None` for off-screen
/// narration and player self-monologues.
pub(super) fn resolve_active_speaker_voice_pos(
    session: &MissionLoadSession,
    has_active_voice: bool,
) -> Option<[f32; 3]> {
    if !has_active_voice {
        return None;
    }
    let tick_state = session.gameplay_tick_state();
    let player_actor = session.game_state().get_player();
    let player_actor_id = player_actor.map(|a| a.identity());
    let player_root_frame = player_actor.and_then(|actor| resolve_actor_frame_key(session, actor));

    let mut speaker_actor_id: Option<u32> = None;
    let mut channel_face_frame: Option<FrameKey> = None;
    for ch_idx in 0..NUM_DABING_CHANELS {
        let Ok(channel) = tick_state.dabing_owner.channel(ch_idx) else {
            continue;
        };
        if matches!(
            channel.state,
            DABING_STATE_SPEAKING | DABING_STATE_SCENE_SOUND
        ) {
            speaker_actor_id = channel.speaker.map(|s| s.0);
            channel_face_frame = channel.face.map(|f| FrameKey(f.0));
            break;
        }
    }

    if speaker_actor_id.is_none() && channel_face_frame.is_none() {
        return None;
    }

    let actor_pos = speaker_actor_id.and_then(|id| resolve_actor_world_pos_by_id(session, id));
    let candidate_face = channel_face_frame
        .or(tick_state.lip_sync_face_frame)
        .or_else(|| tick_state.lip_sync_fallback_jaw.map(|(f, _, _)| f));
    let face_belongs_to_player = match (player_root_frame, candidate_face) {
        (Some(root), Some(face)) => is_frame_under_root(session.arena(), root, face),
        _ => false,
    };
    let face_pos = candidate_face.and_then(|face| frame_world_or_local_pos(session.arena(), face));

    resolve_voice_pos_for_speaker(
        speaker_actor_id,
        player_actor_id,
        actor_pos,
        face_pos,
        face_belongs_to_player,
    )
}

/// Detect the ground surface material name beneath Tommy by probing:
/// 1. Static KLZ ground collision raycast (`hit_material` -> `g_material.h` ID, or
///    hit volume's scene frame name),
/// 2. Live player actor's `HumanState::runtime.ground_material`,
/// 3. Player's ancestor `FrameKind::Sector` frame name.
///
/// Defaults to `"asphalt"`.
pub(super) fn detect_player_ground_material_name(
    session: &MissionLoadSession,
    player_pos: [f32; 3],
) -> String {
    if vec3_is_finite(player_pos) {
        let request = CollisionLineRequest {
            origin: [
                player_pos[0],
                player_pos[1] + GROUND_MATERIAL_RAY_UP_M,
                player_pos[2],
            ],
            delta: [0.0, -GROUND_MATERIAL_RAY_DEPTH_M, 0.0],
            selector: -1,
            reject_mask: 0,
        };
        let mut outputs = CollisionLineOutputs {
            point: Some([0.0; 3]),
            normal: None,
        };
        let mut traversal = CollisionTraversalState::default();
        let mut resolver = NoDynamicCollisionResolver;
        let collision = session.collision();
        if let Ok(Some(hit)) =
            collision.test_line_v(&request, &mut outputs, &mut traversal, &mut resolver)
        {
            let mat_id = collision.hit_material(hit);
            if let Some(name) = klz_material_id_to_name(mat_id) {
                return name.to_string();
            }
            if let SessionLineHitTarget::Static(primitive) = hit.target {
                if let Some(frame_key) = collision
                    .level()
                    .and_then(|level| level.volume(primitive))
                    .and_then(|vol| vol.frame)
                {
                    if let Ok(raw) = session.arena().frame_name_or_empty(frame_key) {
                        let name = String::from_utf8_lossy(raw).trim().to_string();
                        if !name.is_empty() {
                            return name;
                        }
                    }
                }
            }
        }
    }

    if let Some(player_actor) = session.game_state().get_player() {
        if let Some(loader) = session.loader() {
            if let Ok(human) = loader.content.actors.world.human(player_actor) {
                if let Some(name) = klz_material_id_to_name(human.runtime.ground_material) {
                    return name.to_string();
                }
            }
        }
        if let Some(mut cursor) = resolve_actor_frame_key(session, player_actor) {
            let arena = session.arena();
            for _ in 0..MAX_FRAME_ANCESTOR_WALK {
                let Some(parent) = arena.links(cursor).ok().and_then(|links| links.parent) else {
                    break;
                };
                if arena
                    .state(parent)
                    .is_ok_and(|state| state.kind == FrameKind::Sector)
                {
                    if let Ok(raw) = arena.frame_name_or_empty(parent) {
                        let name = String::from_utf8_lossy(raw).trim().to_string();
                        if !name.is_empty() && !name.eq_ignore_ascii_case("primary sector") {
                            return name;
                        }
                    }
                    break;
                }
                cursor = parent;
            }
        }
    }

    "asphalt".to_string()
}

/// Resolve the active occupied vehicle's model/frame name for engine bank selection.
pub(super) fn resolve_player_vehicle_model_name(session: &MissionLoadSession) -> Option<String> {
    if let Some(name) = session.active_car_model_name() {
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    let tick_state = session.gameplay_tick_state();
    if tick_state.in_car.is_some() {
        if let Some(name) = tick_state.garage_spawned_car_name.as_deref() {
            let trimmed = name.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

impl Playback {
    /// Enable non-blocking background OGG track decoding via
    /// [`mafia_music::AsyncMusicTrackLoader`] for interactive live gameplay.
    pub(super) fn enable_async_music(&mut self) {
        self.async_music_enabled = true;
    }

    #[allow(dead_code)]
    pub(super) fn is_music_loading(&self) -> bool {
        self.music_loader.is_loading()
    }

    /// Queue a city radio track (`N`/`B`) on the background worker thread so
    /// switching stations never stalls the main render loop.
    pub(super) fn request_radio_track_async(
        &mut self,
        installation: Arc<lhr_assets::Installation>,
        track_name: String,
        gain: f32,
    ) {
        let normalized = track_name.replace('\\', "/");
        if self
            .active_music_track
            .as_deref()
            .is_some_and(|current| current.eq_ignore_ascii_case(&normalized))
            && !self.music_loader.is_loading()
            && self.bridge.has_music()
        {
            self.bridge.set_music_gain(gain);
            return;
        }
        self.pending_music_gain = gain;
        self.pending_music_is_radio = true;
        self.music_loader.request_track(installation, normalized);
    }

    /// Queue the mission/phase soundtrack asynchronously on the worker thread.
    pub(super) fn request_mission_track_async(
        &mut self,
        installation: Arc<lhr_assets::Installation>,
        mission: &str,
        phase: Option<Mise01Phase>,
        gain: f32,
    ) {
        let track_name = mafia_music::music_track_for_mission(mission, phase);
        if self
            .active_music_track
            .as_deref()
            .is_some_and(|current| current.eq_ignore_ascii_case(track_name))
            && !self.music_loader.is_loading()
            && self.bridge.has_music()
        {
            self.bridge.set_music_gain(gain);
            return;
        }
        self.pending_music_gain = gain;
        self.pending_music_is_radio = false;
        self.music_loader
            .request_track(installation, track_name.to_string());
    }

    /// Poll [`mafia_music::AsyncMusicTrackLoader::poll_ready`] and seamlessly
    /// install any completed track into the live audio bridge without blocking.
    pub(super) fn poll_async_music(&mut self) -> bool {
        if let Some((track_name, pcm)) = self.music_loader.poll_ready() {
            if !self.scripted || self.pending_music_is_radio {
                self.bridge.set_music_pcm(pcm, self.pending_music_gain);
                self.active_music_track = Some(track_name);
                return true;
            }
        }
        false
    }

    /// Queue a 3D spatialized voice clip directly into the audio bridge's
    /// spatial voice pool (`None` for centered narration, `Some(pos)` for NPCs).
    #[allow(dead_code)]
    pub(super) fn play_spatial_voice(&mut self, pcm: Vec<f32>, world_pos: Option<[f32; 3]>) {
        self.bridge.play_spatial_voice(pcm, world_pos);
    }

    fn sync_player_vehicle_model(&mut self, session: &MissionLoadSession, in_car: bool) {
        if !in_car {
            self.last_vehicle_model = None;
            return;
        }
        let Some(model_name) = resolve_player_vehicle_model_name(session) else {
            return;
        };
        if self
            .last_vehicle_model
            .as_deref()
            .is_some_and(|prev| prev.eq_ignore_ascii_case(&model_name))
        {
            return;
        }
        self.bridge.set_player_vehicle_model(&model_name);
        self.last_vehicle_model = Some(model_name);
    }

    fn sync_player_footstep_surface(
        &mut self,
        session: &MissionLoadSession,
        player_pos: [f32; 3],
        in_car: bool,
    ) {
        if in_car {
            return;
        }
        let material_name = detect_player_ground_material_name(session, player_pos);
        let surface = FootstepSurface::from_material_name(&material_name);
        if self.last_footstep_surface != Some(surface) {
            self.bridge.set_footstep_surface(surface);
            self.last_footstep_surface = Some(surface);
        }
    }

    pub(super) fn attach(
        &mut self,
        session: &MissionLoadSession,
        installation: &lhr_assets::Installation,
        mission: &str,
    ) -> usize {
        if let Some(model_name) = resolve_player_vehicle_model_name(session) {
            self.bridge.set_player_vehicle_model(&model_name);
            self.last_vehicle_model = Some(model_name);
        }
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
        self.active_music_track = None;
        self.pending_music_is_radio = false;
        self.last_footstep_surface = None;
        self.chapter_voice_tracks.clear();
        self.chapter_voice_elapsed_ms = 0;
        self.next_chapter_voice_index = 0;
        self.remainder = 0;
        let state = &session.gameplay_tick_state().mise01;
        self.last_mise01_phase = state.active.then_some(state.phase);
        self.sync_player_vehicle_model(session, session.gameplay_tick_state().in_car.is_some());
        self.scripted = session.script_owns_presentation(mission);
        self.select_script_audio(session);
        if self.scripted {
            return;
        }
        // Host-authored audio for chapters without a live script owner.
        if self.async_music_enabled {
            self.request_mission_track_async(
                session.installation_arc(),
                mission,
                self.last_mise01_phase,
                DEFAULT_HOST_MUSIC_GAIN,
            );
        } else if let Err(error) = self.bridge.load_and_play_mission_music(
            installation,
            mission,
            self.last_mise01_phase,
            DEFAULT_HOST_MUSIC_GAIN,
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
            self.active_music_track = None;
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
        installation: &lhr_assets::Installation,
        mission: &str,
    ) -> Result<(), String> {
        self.poll_async_music();
        if report.in_car != previous.in_car {
            self.bridge.trigger_car_door();
        }
        self.sync_player_vehicle_model(session, report.in_car);
        self.sync_player_footstep_surface(session, report.player_pos, report.in_car);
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
            if self.async_music_enabled {
                self.request_mission_track_async(
                    session.installation_arc(),
                    mission,
                    current_mise01_phase,
                    DEFAULT_HOST_MUSIC_GAIN,
                );
            } else if let Err(error) = self.bridge.load_and_play_mission_music(
                installation,
                mission,
                current_mise01_phase,
                DEFAULT_HOST_MUSIC_GAIN,
                mafia_music::MAX_MUSIC_SECONDS,
            ) {
                eprintln!("Note: mission music phase switch skipped: {error}");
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
                    let voice_path =
                        self.chapter_voice_tracks[self.next_chapter_voice_index].clone();
                    self.bridge.play_voice_track(installation, &voice_path);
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
        let voice_pos = resolve_active_speaker_voice_pos(session, self.bridge.has_voice());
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
            voice_pos,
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
        self.poll_async_music();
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

    #[test]
    fn klz_material_ids_and_vehicle_models_wire_into_audio_bridge() {
        let cases = [
            (1u8, FootstepSurface::AsphaltConcrete),
            (2u8, FootstepSurface::AsphaltConcrete),
            (3u8, FootstepSurface::AsphaltConcrete),
            (5u8, FootstepSurface::GrassDirt),
            (6u8, FootstepSurface::GrassDirt),
            (7u8, FootstepSurface::GrassDirt),
            (8u8, FootstepSurface::GrassDirt),
            (10u8, FootstepSurface::Metal),
            (13u8, FootstepSurface::Wood),
            (14u8, FootstepSurface::Wood),
            (15u8, FootstepSurface::Wood),
            (19u8, FootstepSurface::Metal),
            (20u8, FootstepSurface::Metal),
            (30u8, FootstepSurface::Water),
            (31u8, FootstepSurface::Water),
            (37u8, FootstepSurface::GrassDirt),
        ];

        let mut audio = Playback::default();
        for (mat_id, expected_surface) in cases {
            let mat_name = klz_material_id_to_name(mat_id).expect("known KLZ material id");
            let surface = FootstepSurface::from_material_name(mat_name);
            assert_eq!(
                surface, expected_surface,
                "material_id={mat_id} ({mat_name}) mapped unexpectedly"
            );
            audio.bridge.set_footstep_surface(surface);
            assert_eq!(audio.bridge.footstep_surface(), expected_surface);
        }
        assert_eq!(klz_material_id_to_name(0), None);
        assert_eq!(klz_material_id_to_name(255), None);

        // Boarding / switching player vehicles updates bridge model name cleanly.
        audio.bridge.set_player_vehicle_model("fordttud");
        assert_eq!(audio.bridge.player_vehicle_model(), "fordttud");
        audio.bridge.set_player_vehicle_model("truckA");
        assert_eq!(audio.bridge.player_vehicle_model(), "truckA");
    }

    #[test]
    fn spatial_voice_pos_helper_spatializes_npc_and_centers_player_and_narration() {
        let npc_pos = [6.0, 1.5, 2.0];
        let face_pos = [4.0, 1.7, -3.0];

        // Named/scripted NPC returns Some(npc_pos).
        assert_eq!(
            resolve_voice_pos_for_speaker(Some(42), Some(1), Some(npc_pos), Some(face_pos), false),
            Some(npc_pos)
        );
        // Player self-monologue stays centered (None).
        assert_eq!(
            resolve_voice_pos_for_speaker(Some(1), Some(1), Some(npc_pos), Some(face_pos), true),
            None
        );
        // Off-screen narration (no actor, no face) stays centered (None).
        assert_eq!(
            resolve_voice_pos_for_speaker(None, Some(1), None, None, false),
            None
        );
        // Non-player model-bound cutscene speaker resolves to its face frame world position.
        assert_eq!(
            resolve_voice_pos_for_speaker(None, Some(1), None, Some(face_pos), false),
            Some(face_pos)
        );
        // Player-owned face frame without human id stays centered (None).
        assert_eq!(
            resolve_voice_pos_for_speaker(None, Some(1), None, Some(face_pos), true),
            None
        );
        // Non-finite coordinates are rejected safely.
        assert_eq!(
            resolve_voice_pos_for_speaker(
                Some(42),
                Some(1),
                Some([f32::NAN, 0.0, 0.0]),
                None,
                false
            ),
            None
        );

        // Verify Playback::play_spatial_voice pans right-side NPC louder on R channel than L.
        let mut audio = Playback::default();
        audio.bridge.set_volume_levels(1.0, 1.0);
        audio.bridge.set_spatial_sources(SpatialAudioSources {
            listener_pos: [0.0, 0.0, 0.0],
            listener_right: [1.0, 0.0, 0.0],
            ..SpatialAudioSources::default()
        });
        audio.play_spatial_voice(vec![0.4, 0.4, 0.4, 0.4], Some([4.0, 0.0, 0.0]));
        audio.scratch = vec![0.0; 4];
        audio.submit(&mut None);
        assert!(
            audio.scratch[1] > audio.scratch[0],
            "right-side NPC voice should pan to right channel: {:?}",
            audio.scratch
        );
    }

    #[test]
    fn async_music_loader_wiring_requests_non_blocking_and_clears_loading_on_missing() {
        let root = std::env::temp_dir().join(format!(
            "lhr-m58-async-music-wiring-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let installation = Arc::new(lhr_assets::Installation::open(&root).unwrap());

        let mut audio = Playback::default();
        audio.enable_async_music();
        assert!(!audio.is_music_loading());

        audio.request_radio_track_async(
            Arc::clone(&installation),
            "sounds/music/city_music_01.ogg".to_string(),
            0.35,
        );
        assert!(audio.is_music_loading());

        let start = Instant::now();
        while audio.is_music_loading() && start.elapsed() < Duration::from_secs(2) {
            let _ = audio.poll_async_music();
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(!audio.is_music_loading());
        assert!(!audio.bridge.has_music());

        let _ = std::fs::remove_dir_all(&root);
    }
}
