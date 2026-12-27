//! Live [`CutsceneHost`] adapter and zero-leak session cutscene controller over
//! [`ModelArena`], [`ActorWorld`], [`Installation`], and [`CutsceneRecorder`].
//!
//! Bridges Mafia 1's `.rep` cutscene playback (`C_recorder`, `GAME 0x599610` /
//! `0x59a3c0` / `0x59c640`) and in-mission dialog camera framing
//! (`DIALOG_BEGIN` / `DIALOG_CAMSWITCH` / `DIALOG_END`) onto live
//! [`MissionLoadSession`] owners while guaranteeing 100% zero-leak teardown on
//! [`release_session_cutscene_host`].

#![forbid(unsafe_code)]

use std::collections::{HashMap, HashSet, VecDeque};

use lhr_assets::Installation;

use crate::actor_world::{ActorSource, ActorVtable, ActorWorld};
use crate::animation_set_store::{open_animation_set_from_installation, AnimationSetKey};
use crate::cutscene_camera::is_cutscene_scene;
use crate::cutscene_recorder::{
    ActorId, AnimSetId, CutsceneDabingItem, CutsceneHost, CutsceneMorphItem, CutsceneRecorder,
    CutsceneSubtitleItem, FrameId, Quat, RecordHandle, Vec3, ACTOR_ACTOR, ACTOR_CAR, ACTOR_DOOR,
    ACTOR_DYN_OBJECT, ACTOR_ENTITY, ACTOR_HUMAN, ACTOR_PLAYER, CUTSCENE_FILE_MAGIC, CUTSCENE_PLAY,
    FILE_ACTOR_SIZE, FILE_HEADER_SIZE,
};
use crate::frame_camera::CameraKey;
use crate::frame_transform::{frm_wmat_valid, FrameKey};
use crate::host_message_pump::HostMessagePump;
use crate::mission_load_session::{EntityBlockWorld, MissionLoadSession};
use crate::model_loading::{ModelArena, ModelKey};
use crate::native_transform::SQuat;
use crate::scene_ownership::SceneKey;
use crate::script_scheduler::ActorReferenceId;

#[path = "session_cutscene_host/film.rs"]
mod film;
#[path = "session_cutscene_host/recording.rs"]
mod recording;
pub(crate) use recording::Recording;
#[path = "session_cutscene_host/humans.rs"]
mod humans;
#[path = "session_cutscene_host/visuals.rs"]
mod visuals;
#[path = "session_cutscene_host/voices.rs"]
mod voices;

/// Maximum queued cutscene voice track paths retained on [`SessionCutsceneHost`].
pub const MAX_PENDING_VOICE_PATHS: usize = 16;

/// High-bit tag separating non-actor named [`FrameKey`] bindings from live
/// [`ActorWorld`] actor identities inside [`ActorId`].
const SYNTHETIC_FRAME_ACTOR_TAG: u32 = 0x8000_0000;

/// Native `C_actor::act_flags` bits (`C_actor.h:90-96`).
const ACTF_CUTSCENE_PLAYED: u32 = 0x1;
const ACTF_CUTSCENE_RECORDED: u32 = 0x2;
const ACTF_CUTSCENE_PLAY: u32 = 0x4;
const ACTF_CUTSCENE_RECORD: u32 = 0x8;

/// Native `S_actor_record::anim` bit selecting camera attachment (`C_actor.h:126`).
const ACTOR_REC_CAMERA: u32 = 0x4000;

/// Minimum byte length of an `S_actor_record` / `S_human_record` prefix carrying
/// `time` (`0x00`), `type` (`0x04`), `pos` (`0x08..0x14`), and `rot` (`0x14..0x24`).
const ACTOR_RECORD_TRANSFORM_BYTES: usize = 0x24;

/// Full byte length of `S_actor_record` including `anim` at `0x58..0x5c`.
const ACTOR_RECORD_FULL_BYTES: usize = 0x5c;

/// Default subtitle display duration (ms) when a `.rep` subtitle item specifies `0`.
const DEFAULT_SUBTITLE_DURATION_MS: u32 = 4_000;

/// Live cutscene or dialog camera pose in PC left-handed world coordinates
/// (`+X` right, `+Y` up, `+Z` forward).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CutsceneCameraPose {
    pub eye: [f32; 3],
    pub forward: [f32; 3],
    pub roll_rad: f32,
    pub fov_rad: f32,
}

/// Persistent session-owned cutscene playback and dialog-camera state stored on
/// `GameplaySessionState`.
#[derive(Clone, Debug)]
pub struct SessionCutsceneHost {
    pub recorder: CutsceneRecorder,
    pub active_rep_name: Option<String>,
    /// VM location retained for failures in a later playback tick.
    pub(crate) recording_source: Option<String>,
    /// The recorder cursor has already consumed this call. Resume the
    /// remaining tracks only after dispatch on the complete session.
    pub(crate) pending_global_program: Option<String>,
    /// A failed recording action must never turn into a completed wait.
    pub(crate) recording_error: Option<String>,
    pub(crate) credits: Option<crate::session_hud_overlay::CreditsOverlay>,
    /// Tick delta while dispatching a program, including blocking credits.
    pub(crate) suspended_tracks_ms: Option<u32>,
    pub active_camera_pose: Option<CutsceneCameraPose>,
    pub overlay_fade_alpha: f32,
    pub overlay_fade_color: u32,
    pub dialog_active: bool,
    pub dialog_camera_pose: Option<CutsceneCameraPose>,
    pub active_subtitle_id: Option<u32>,
    pub active_subtitle_remaining_ms: u32,
    pub pending_voice_paths: VecDeque<String>,
    voices: voices::RecordingVoices,
    opened_anim_sets: Vec<AnimationSetKey>,
    saved_frames: Vec<(FrameKey, [f32; 3], SQuat, u32)>,
    visuals: visuals::RecordedVisuals,
    actor_records_handles: HashMap<ActorId, RecordHandle>,
    actor_cutscene_flags: HashMap<ActorId, u32>,
    // One layer per acquisition. Keep owner-scoped identities even when a
    // load reaches only a prefix or the game moves an actor between lists.
    entity_blocks: Vec<VecDeque<ActorReferenceId>>,
    anim_id_to_key: HashMap<AnimSetId, AnimationSetKey>,
    next_anim_id: AnimSetId,
    dialog_participants: (Option<ActorReferenceId>, Option<ActorReferenceId>),
    active_overlay_texture: Option<String>,
    overlay_opaque: bool,
}

impl Default for SessionCutsceneHost {
    fn default() -> Self {
        Self::new()
    }
}

impl PartialEq for SessionCutsceneHost {
    fn eq(&self, other: &Self) -> bool {
        self.recorder.state == other.recorder.state
            && self.recorder.cur_time == other.recorder.cur_time
            && self.recorder.scaled_time == other.recorder.scaled_time
            && self.recorder.closed == other.recorder.closed
            && self.active_rep_name == other.active_rep_name
            && self.recording_source == other.recording_source
            && self.pending_global_program == other.pending_global_program
            && self.recording_error == other.recording_error
            && self.credits == other.credits
            && self.suspended_tracks_ms == other.suspended_tracks_ms
            && self.active_camera_pose == other.active_camera_pose
            && self.overlay_fade_alpha == other.overlay_fade_alpha
            && self.overlay_fade_color == other.overlay_fade_color
            && self.dialog_active == other.dialog_active
            && self.dialog_camera_pose == other.dialog_camera_pose
            && self.active_subtitle_id == other.active_subtitle_id
            && self.active_subtitle_remaining_ms == other.active_subtitle_remaining_ms
            && self.pending_voice_paths == other.pending_voice_paths
            && self.voices == other.voices
            && self.opened_anim_sets == other.opened_anim_sets
            && self.saved_frames == other.saved_frames
            && self.visuals == other.visuals
            && self.actor_records_handles == other.actor_records_handles
            && self.actor_cutscene_flags == other.actor_cutscene_flags
            && self.entity_blocks == other.entity_blocks
            && self.recorder.entity_block_error == other.recorder.entity_block_error
            && self.anim_id_to_key == other.anim_id_to_key
            && self.next_anim_id == other.next_anim_id
            && self.dialog_participants == other.dialog_participants
            && self.active_overlay_texture == other.active_overlay_texture
            && self.overlay_opaque == other.overlay_opaque
    }
}

impl SessionCutsceneHost {
    /// Construct an idle cutscene host with no active recording or leaked handles.
    pub fn new() -> Self {
        Self {
            recorder: CutsceneRecorder::new(),
            active_rep_name: None,
            recording_source: None,
            pending_global_program: None,
            recording_error: None,
            credits: None,
            suspended_tracks_ms: None,
            active_camera_pose: None,
            overlay_fade_alpha: 0.0,
            overlay_fade_color: 0,
            dialog_active: false,
            dialog_camera_pose: None,
            active_subtitle_id: None,
            active_subtitle_remaining_ms: 0,
            pending_voice_paths: VecDeque::new(),
            voices: voices::RecordingVoices::default(),
            opened_anim_sets: Vec::new(),
            saved_frames: Vec::new(),
            visuals: visuals::RecordedVisuals::default(),
            actor_records_handles: HashMap::new(),
            actor_cutscene_flags: HashMap::new(),
            entity_blocks: Vec::new(),
            anim_id_to_key: HashMap::new(),
            next_anim_id: 1,
            dialog_participants: (None, None),
            active_overlay_texture: None,
            overlay_opaque: false,
        }
    }

    /// Returns `true` while a `.rep` cutscene is actively playing.
    pub fn is_playing(&self) -> bool {
        self.recorder.state == CUTSCENE_PLAY && !self.recorder.closed
    }

    pub(crate) fn actor_plays_recording(&self, actor: ActorReferenceId) -> bool {
        self.actor_cutscene_flags
            .get(&actor.identity())
            .is_some_and(|bits| bits & (ACTF_CUTSCENE_PLAY | ACTF_CUTSCENE_PLAYED) != 0)
    }

    pub(crate) fn holds_entities(&self) -> bool {
        !self.entity_blocks.is_empty()
    }

    pub(crate) fn check_recording(&self) -> Result<(), String> {
        match &self.recording_error {
            Some(error) => Err(error.clone()),
            None => Ok(()),
        }
    }

    pub(crate) fn interrupt_recording(&mut self, error: String) -> String {
        self.recording_error.get_or_insert(error).clone()
    }

    pub(crate) fn check_entity_block(&mut self) -> Result<(), String> {
        match (
            self.recorder.entity_block_error.take(),
            self.visuals.error.take(),
        ) {
            (Some(block), Some(visual)) => Err(format!("{block}, {visual}")),
            (Some(error), None) | (None, Some(error)) => Err(error),
            (None, None) => Ok(()),
        }
    }

    /// Returns `true` when either a `.rep` cutscene or an in-mission dialog camera is active.
    pub fn is_cinematic_active(&self) -> bool {
        self.is_playing() || self.dialog_active || self.credits.is_some()
    }

    /// Advance the active cutscene subtitle timer by `dt_ms` and clear it on expiry.
    pub fn tick_subtitle_timer(&mut self, dt_ms: u32) {
        if self.active_subtitle_id.is_some() {
            self.active_subtitle_remaining_ms =
                self.active_subtitle_remaining_ms.saturating_sub(dt_ms);
            if self.active_subtitle_remaining_ms == 0 {
                self.active_subtitle_id = None;
            }
        }
    }

    /// Return the slice of frame transforms saved prior to cutscene mutation.
    pub fn saved_frames(&self) -> &[(FrameKey, [f32; 3], SQuat, u32)] {
        &self.saved_frames
    }

    /// Return the slice of animation sets currently tracked as opened by this host.
    pub fn opened_anim_sets(&self) -> &[AnimationSetKey] {
        &self.opened_anim_sets
    }

    /// Begin an in-mission scripted dialog (`DIALOG_BEGIN`) between `left_actor`
    /// and `right_actor`, immediately framing an over-the-shoulder dialog camera
    /// when actor positions are available.
    pub fn begin_dialog(
        &mut self,
        left_actor: Option<ActorReferenceId>,
        right_actor: Option<ActorReferenceId>,
        world: Option<&ActorWorld>,
        arena: &mut ModelArena,
    ) {
        self.dialog_active = true;
        self.dialog_participants = (left_actor, right_actor);
        let initial_speaker = left_actor.or(right_actor);
        if initial_speaker.is_some() {
            self.switch_dialog_camera(initial_speaker, 0, world, arena);
        }
    }

    /// End the active in-mission scripted dialog (`DIALOG_END`) and release the
    /// dialog camera pose so gameplay camera control resumes cleanly.
    pub fn end_dialog(&mut self) {
        self.dialog_active = false;
        self.dialog_camera_pose = None;
        self.dialog_participants = (None, None);
    }

    /// Switch the dialog camera (`DIALOG_CAMSWITCH`) to frame `speaker` with an
    /// over-the-shoulder shot in PC left-handed world coordinates.
    pub fn switch_dialog_camera(
        &mut self,
        speaker: Option<ActorReferenceId>,
        mode: i32,
        world: Option<&ActorWorld>,
        arena: &mut ModelArena,
    ) {
        self.dialog_active = true;
        let target_actor = speaker
            .or(self.dialog_participants.0)
            .or(self.dialog_participants.1);
        let Some(speaker_ref) = target_actor else {
            return;
        };
        let Some((speaker_pos, speaker_fwd)) =
            resolve_actor_world_pos_and_fwd(speaker_ref, world, arena)
        else {
            return;
        };

        let other_actor = if self.dialog_participants.0 == Some(speaker_ref) {
            self.dialog_participants.1
        } else if self.dialog_participants.1 == Some(speaker_ref) {
            self.dialog_participants.0
        } else {
            None
        };
        let other_pos = other_actor
            .and_then(|other| resolve_actor_world_pos_and_fwd(other, world, arena))
            .map(|(pos, _)| pos);

        let pose = compute_over_the_shoulder_dialog_pose(speaker_pos, speaker_fwd, other_pos, mode);
        self.dialog_camera_pose = Some(pose);
    }

    fn save_frame_once(&mut self, arena: &ModelArena, frame: FrameKey) {
        if self.saved_frames.iter().any(|(k, _, _, _)| *k == frame) {
            return;
        }
        let Ok(state) = arena.state(frame) else {
            return;
        };
        let orig_pos = [
            state.local.elements[12],
            state.local.elements[13],
            state.local.elements[14],
        ];
        let orig_rot = state.rotation;
        let orig_on = u32::from(arena.graph.frame_is_on(frame).unwrap_or(true));
        self.saved_frames.push((frame, orig_pos, orig_rot, orig_on));
    }

    /// Return the camera properties this recording still owns.
    pub fn restore_camera_optics(&mut self, arena: &mut ModelArena) {
        if let Err(error) = self.visuals.release_cameras(arena) {
            self.visuals.error.get_or_insert(error);
        }
    }
}

/// Compute a finite, left-handed PC over-the-shoulder dialog camera pose framing
/// `speaker_pos` (optionally over `listener_pos`'s shoulder).
pub fn compute_over_the_shoulder_dialog_pose(
    speaker_pos: [f32; 3],
    speaker_fwd: [f32; 3],
    listener_pos: Option<[f32; 3]>,
    mode: i32,
) -> CutsceneCameraPose {
    let sp = sanitize_vec3(speaker_pos, [0.0, 0.0, 0.0]);
    let head_target = [sp[0], sp[1] + 1.55, sp[2]];

    let side = if mode.rem_euclid(2) == 0 {
        1.0_f32
    } else {
        -1.0_f32
    };
    let dist = match mode.unsigned_abs() % 3 {
        0 => 1.85_f32,
        1 => 2.35_f32,
        _ => 1.40_f32,
    };

    let look_axis_xz = listener_pos
        .filter(|lp| vec3_is_finite(*lp))
        .and_then(|lp| normalize_xz([sp[0] - lp[0], 0.0, sp[2] - lp[2]]))
        .or_else(|| normalize_xz(speaker_fwd).map(|f| [-f[0], 0.0, -f[2]]))
        .unwrap_or([0.0, 0.0, 1.0]);

    // PC left-handed basis (+Y up, +Z forward): right = Y x forward = (fz, 0, -fx).
    let right_xz = [look_axis_xz[2], 0.0, -look_axis_xz[0]];
    let shoulder_offset = 0.45_f32 * side;

    let eye = [
        sp[0] - look_axis_xz[0] * dist + right_xz[0] * shoulder_offset,
        sp[1] + 1.60,
        sp[2] - look_axis_xz[2] * dist + right_xz[2] * shoulder_offset,
    ];
    let forward = normalize_vec3_or(
        [
            head_target[0] - eye[0],
            head_target[1] - eye[1],
            head_target[2] - eye[2],
        ],
        look_axis_xz,
    );

    CutsceneCameraPose {
        eye,
        forward,
        roll_rad: 0.0,
        fov_rad: 45.0_f32.to_radians(),
    }
}

#[derive(Clone, Debug)]
struct BoundCutsceneActor {
    actor_id: ActorId,
    world_actor: Option<ActorReferenceId>,
    actor_type: i32,
    frame_key: Option<FrameKey>,
    frame_name: Option<String>,
}

/// Scene and recorder leases held only for the current call. A recording
/// can stop from the script VM or the frame loop. Both must update the
/// mission counter that the next presentation will consume.
pub(crate) struct CutsceneOwners<'a> {
    pub(crate) scene_key: Option<SceneKey>,
    pub(crate) effects: &'a mut crate::session_effects::SessionEffects,
    pub(crate) entities: Option<EntityBlockWorld<'a>>,
    pub(crate) arena: &'a mut ModelArena,
    pub(crate) installation: &'a Installation,
    pub(crate) loading_anim: &'a mut bool,
    pub(crate) pump: &'a mut HostMessagePump,
    pub(crate) host: &'a mut SessionCutsceneHost,
    pub(crate) mission: &'a mut crate::mission_actor_lists::MissionCounterState,
}

/// Live [`CutsceneHost`] implementation bridging [`CutsceneRecorder`] with
/// `ModelArena`, `ActorWorld`, `Installation`, and [`SessionCutsceneHost`].
pub struct LiveCutsceneHostAdapter<'a> {
    mission: &'a mut crate::mission_actor_lists::MissionCounterState,
    effects: &'a mut crate::session_effects::SessionEffects,
    scene_key: Option<SceneKey>,
    entities: Option<EntityBlockWorld<'a>>,
    arena: &'a mut ModelArena,
    installation: &'a Installation,
    loading_anim: &'a mut bool,
    pump: &'a mut HostMessagePump,
    host: &'a mut SessionCutsceneHost,
    bindings: Vec<BoundCutsceneActor>,
    by_actor_id: HashMap<ActorId, usize>,
    canonical_name_overrides: HashMap<ActorId, String>,
}

impl<'a> LiveCutsceneHostAdapter<'a> {
    /// Build a live cutscene adapter over the session's current actors and scene frames.
    pub(crate) fn new(owners: CutsceneOwners<'a>) -> Self {
        let CutsceneOwners {
            scene_key,
            effects,
            entities,
            arena,
            installation,
            loading_anim,
            pump,
            host,
            mission,
        } = owners;
        let mut bindings = Vec::new();
        let mut by_actor_id = HashMap::new();
        let mut bound_frames: HashSet<u32> = HashSet::new();

        // 1. Collect all unique live mission actors from ActorWorld (Primary | Active | Static).
        if let Some(world) = entities.as_ref().map(|owners| &*owners.actors) {
            let mut seen_actors = HashSet::new();
            for source in [
                ActorSource::Primary,
                ActorSource::Active,
                ActorSource::Static,
            ] {
                for slot in world.source(source) {
                    let Some(actor_ref) = *slot else {
                        continue;
                    };
                    let actor_id = actor_ref.identity();
                    if !seen_actors.insert(actor_id) {
                        continue;
                    }
                    let Ok(base) = world.state(actor_ref) else {
                        continue;
                    };
                    let actor_type = native_actor_type_for_vtable(base.vtable);
                    let frame_key = base
                        .frame_id()
                        .map(|fref| FrameKey(fref.identity()))
                        .filter(|&fk| arena.frame(fk).is_ok());
                    let frame_name = frame_key
                        .and_then(|fk| decode_arena_frame_name(arena, fk))
                        .filter(|n| !n.is_empty());
                    if let Some(fk) = frame_key {
                        bound_frames.insert(fk.0);
                    }
                    let idx = bindings.len();
                    bindings.push(BoundCutsceneActor {
                        actor_id,
                        world_actor: Some(actor_ref),
                        actor_type,
                        frame_key,
                        frame_name,
                    });
                    by_actor_id.insert(actor_id, idx);
                }
            }
        }

        // 2. Collect non-actor named frames from ModelArena's active scene graph.
        if let Some(skey) = scene_key {
            let mut stack = vec![skey.root()];
            if let Ok(scene) = arena.scene(skey) {
                for &sector in &scene.sectors {
                    stack.push(sector.frame());
                }
            }
            let mut visited: HashSet<u32> = HashSet::new();
            while let Some(fk) = stack.pop() {
                if !visited.insert(fk.0) {
                    continue;
                }
                if let Ok(links) = arena.links(fk) {
                    if let Some(child) = links.child {
                        stack.push(child);
                    }
                    if let Some(next) = links.next {
                        stack.push(next);
                    }
                }
                if bound_frames.contains(&fk.0) {
                    continue;
                }
                let Some(name) = decode_arena_frame_name(arena, fk).filter(|n| !n.is_empty())
                else {
                    continue;
                };
                let synthetic_id = SYNTHETIC_FRAME_ACTOR_TAG | (fk.0 & !SYNTHETIC_FRAME_ACTOR_TAG);
                if by_actor_id.contains_key(&synthetic_id) {
                    continue;
                }
                let idx = bindings.len();
                bindings.push(BoundCutsceneActor {
                    actor_id: synthetic_id,
                    world_actor: None,
                    actor_type: ACTOR_ACTOR,
                    frame_key: Some(fk),
                    frame_name: Some(name),
                });
                by_actor_id.insert(synthetic_id, idx);
            }
        }

        Self {
            scene_key,
            effects,
            entities,
            arena,
            installation,
            loading_anim,
            pump,
            host,
            mission,
            bindings,
            by_actor_id,
            canonical_name_overrides: HashMap::new(),
        }
    }

    /// A recorder taken out of its host may be lost on an interrupted
    /// callback. In that case the host still owns the acquired prefix.
    pub(crate) fn finish_playback(&mut self, recorder: &mut CutsceneRecorder) {
        // RECUNLOAD destroys its GUID list before Close (mafia-re 2a0d9f5
        // game/mission/C_program.cpp:3716-3719). Host skips, full replacement
        // and disposal all converge here, including an interrupted recording.
        self.effects.destroy_cutscene_particles();
        if recorder.state == CUTSCENE_PLAY {
            recorder.stop(self);
        }
        recorder.release_entity_block(self);
        for _ in 0..self.host.entity_blocks.len() {
            if let Err(error) = self.entity_block(false, true) {
                recorder.entity_block_error.get_or_insert(error);
            }
        }
    }

    /// Find an actor or non-actor named frame by name, checking exact match first
    /// and falling back to ASCII case-insensitive matching.
    pub fn find_actor_by_frame_name(&self, name: &str) -> Option<ActorId> {
        if name.is_empty() {
            return None;
        }
        if let Some(found) = self
            .bindings
            .iter()
            .find(|b| b.frame_name.as_deref() == Some(name))
        {
            return Some(found.actor_id);
        }
        self.bindings
            .iter()
            .find(|b| {
                b.frame_name
                    .as_deref()
                    .is_some_and(|n| n.eq_ignore_ascii_case(name))
            })
            .map(|b| b.actor_id)
    }

    /// Pre-scan a `.rep` file's actor descriptor table and register case-insensitive
    /// name aliases so [`CutsceneRecorder::rec_load_full`] binds scene frames even
    /// when casing differs between `.rep` descriptors and `scene2.bin` frames.
    pub fn prepare_case_insensitive_aliases_for_rep(&mut self, rep_name: &str) {
        let bytes = self.read_dta_file(rep_name).unwrap_or_default();
        self.prepare_rep_aliases(&bytes);
    }

    pub(crate) fn prepare_rep_aliases(&mut self, bytes: &[u8]) {
        self.canonical_name_overrides.clear();
        for expected in extract_rep_actor_frame_names(bytes) {
            if expected.is_empty() || expected.eq_ignore_ascii_case("<none>") {
                continue;
            }
            let has_exact = self
                .bindings
                .iter()
                .any(|b| b.frame_name.as_deref() == Some(expected.as_str()));
            if has_exact {
                continue;
            }
            for binding in &self.bindings {
                if binding
                    .frame_name
                    .as_deref()
                    .is_some_and(|n| n.eq_ignore_ascii_case(&expected))
                {
                    self.canonical_name_overrides
                        .insert(binding.actor_id, expected.clone());
                }
            }
        }
    }

    fn binding(&self, actor: ActorId) -> Option<&BoundCutsceneActor> {
        self.by_actor_id
            .get(&actor)
            .and_then(|&idx| self.bindings.get(idx))
    }

    fn resolve_existing_voice_path(&self, speech: u32) -> Option<String> {
        if speech == 0 {
            return None;
        }
        let padded = format!("sounds/{speech:08}.wav");
        if self
            .installation
            .read_optional(&padded)
            .ok()
            .flatten()
            .is_some()
        {
            return Some(padded);
        }
        let unpadded = format!("sounds/{speech}.wav");
        if self
            .installation
            .read_optional(&unpadded)
            .ok()
            .flatten()
            .is_some()
        {
            return Some(unpadded);
        }
        None
    }

    fn save_recorded_frame(&mut self, actor: ActorId, frame: FrameKey) {
        let Some(binding) = self.binding(actor) else {
            return;
        };
        match (binding.actor_type, binding.world_actor) {
            (ACTOR_DOOR, Some(owner)) => {
                if !self.host.visuals.doors.contains(&(owner, frame)) {
                    self.host.visuals.doors.push((owner, frame));
                }
            }
            (_, Some(_)) => return,
            (_, None) => {}
        }
        self.host.save_frame_once(self.arena, frame);
    }
}

impl CutsceneHost for LiveCutsceneHostAdapter<'_> {
    fn mission_actors(&self) -> Vec<ActorId> {
        self.bindings.iter().map(|b| b.actor_id).collect()
    }

    fn actor_type(&self, actor: ActorId) -> Option<i32> {
        self.binding(actor).map(|b| b.actor_type)
    }

    fn actor_frame(&self, actor: ActorId) -> Option<FrameId> {
        self.binding(actor).and_then(|b| b.frame_key).map(|fk| fk.0)
    }

    fn actor_frame_name(&self, actor: ActorId) -> Option<String> {
        if let Some(override_name) = self.canonical_name_overrides.get(&actor) {
            return Some(override_name.clone());
        }
        self.binding(actor).and_then(|b| b.frame_name.clone())
    }

    fn actor_frame_transform(&self, actor: ActorId) -> (Vec3, Quat) {
        let Some(fk) = self.binding(actor).and_then(|b| b.frame_key) else {
            return ([0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0]);
        };
        let Ok(st) = self.arena.state(fk) else {
            return ([0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0]);
        };
        let pos = sanitize_vec3(
            [
                st.local.elements[12],
                st.local.elements[13],
                st.local.elements[14],
            ],
            [0.0, 0.0, 0.0],
        );
        let [w, x, y, z] = st.rotation.wxyz;
        let rot = if [w, x, y, z].iter().all(|c| c.is_finite()) {
            [x, y, z, w]
        } else {
            [0.0, 0.0, 0.0, 1.0]
        };
        (pos, rot)
    }

    fn actor_flags(&self, actor: ActorId) -> u32 {
        self.host
            .actor_cutscene_flags
            .get(&actor)
            .copied()
            .unwrap_or(0)
    }

    fn set_actor_flags(&mut self, actor: ActorId, flags: u32) {
        self.host.actor_cutscene_flags.insert(actor, flags);
    }

    fn set_actor_cutscene_play(&mut self, actor: ActorId, on: bool) {
        let entry = self.host.actor_cutscene_flags.entry(actor).or_insert(0);
        if on {
            *entry |= ACTF_CUTSCENE_PLAY;
        } else {
            *entry &= !(ACTF_CUTSCENE_PLAY | ACTF_CUTSCENE_PLAYED);
        }
    }

    fn set_actor_cutscene_record(&mut self, actor: ActorId, on: bool) {
        let entry = self.host.actor_cutscene_flags.entry(actor).or_insert(0);
        if on {
            *entry |= ACTF_CUTSCENE_RECORD;
        } else {
            *entry &= !(ACTF_CUTSCENE_RECORD | ACTF_CUTSCENE_RECORDED);
        }
    }

    fn update_actor_cutscene_flags(&mut self, actor: ActorId) {
        let entry = self.host.actor_cutscene_flags.entry(actor).or_insert(0);
        if (*entry & ACTF_CUTSCENE_PLAY) != 0 {
            *entry |= ACTF_CUTSCENE_PLAYED;
        } else {
            *entry &= !ACTF_CUTSCENE_PLAYED;
        }
        if (*entry & ACTF_CUTSCENE_RECORD) != 0 {
            *entry |= ACTF_CUTSCENE_RECORDED;
        } else {
            *entry &= !ACTF_CUTSCENE_RECORDED;
        }
    }

    fn actor_records_handle(&self, actor: ActorId) -> Option<RecordHandle> {
        self.host.actor_records_handles.get(&actor).copied()
    }

    fn set_actor_records_handle(&mut self, actor: ActorId, handle: Option<RecordHandle>) {
        match handle {
            Some(h) => {
                self.host.actor_records_handles.insert(actor, h);
            }
            None => {
                self.host.actor_records_handles.remove(&actor);
            }
        }
    }

    fn actor_play_record(
        &mut self,
        _actor: ActorId,
        _scaled_time: u32,
        _record_time: i32,
        _record_type: i32,
        _record_offset: usize,
    ) {
        // Raw byte playback is handled by `actor_play_record_bytes`.
    }

    fn play_record_key(
        &mut self,
        actor: ActorId,
        recording: &CutsceneRecorder,
        key: crate::cutscene_recorder::CutsceneRecordKey<'_>,
    ) {
        self.play_live_key(actor, recording, key);
    }

    fn play_record_step(
        &mut self,
        actor: ActorId,
        time: u32,
        recording: &CutsceneRecorder,
        records: &crate::cutscene_recorder::CutsceneRecords,
    ) {
        self.play_live_step(actor, time, recording, records);
    }

    fn actor_play_record_bytes(
        &mut self,
        actor: ActorId,
        _scaled_time: u32,
        _rec_time: i32,
        rec_type: i32,
        _rec_offset: usize,
        bytes: &[u8],
    ) {
        let Some(frame_key) = self.binding(actor).and_then(|b| b.frame_key) else {
            return;
        };
        if self.arena.frame(frame_key).is_err() {
            return;
        }

        // Type 0 is a minimal 8-byte header record (`S_cutscene_record`) indicating
        // no active transform/visibility payload (hidden/inactive key).
        if rec_type == 0 {
            self.save_recorded_frame(actor, frame_key);
            let _ = self.arena.set_frame_on(frame_key, 0);
            let _ = self.arena.update_frame(frame_key);
            return;
        }

        if bytes.len() < ACTOR_RECORD_TRANSFORM_BYTES {
            return;
        }

        let Some(pos) = read_vec3_le(bytes, 0x08) else {
            return;
        };
        let Some(rot_wxyz) = read_quat_wxyz_le(bytes, 0x14) else {
            return;
        };

        if !vec3_is_finite(pos) || pos.iter().any(|c| c.abs() > 1.0e7) {
            return;
        }
        let Some(quat) = normalize_squat(rot_wxyz) else {
            return;
        };

        self.save_recorded_frame(actor, frame_key);

        let _ = self.arena.set_frame_position(frame_key, pos);
        let _ = self.arena.graph.assign_rotation(frame_key, quat);
        let _ = self.arena.set_frame_on(frame_key, 1);
        let _ = self.arena.update_frame(frame_key);

        // If a full S_actor_record attaches the camera to this actor frame, mirror it.
        if bytes.len() >= ACTOR_RECORD_FULL_BYTES {
            if let Some(anim_word) = read_u32_le(bytes, 0x58) {
                if (anim_word & ACTOR_REC_CAMERA) != 0 {
                    if let (Ok(world_pos), Ok(world_dir)) = (
                        self.arena.frame_world_position(frame_key),
                        self.arena.frame_world_direction(frame_key),
                    ) {
                        let cur_fov = self
                            .host
                            .active_camera_pose
                            .map_or(50.0_f32.to_radians(), |p| p.fov_rad);
                        self.apply_active_camera(world_pos, world_dir, 0.0, cur_fov);
                    }
                }
            }
        }
    }

    fn actor_play_step(&mut self, actor: ActorId, _time: u32) {
        if let Some(frame_key) = self.binding(actor).and_then(|b| b.frame_key) {
            if self.arena.frame(frame_key).is_ok() {
                let _ = self.arena.update_frame(frame_key);
            }
        }
    }

    fn actor_record_key(&mut self, _actor: ActorId, _scaled_time: u32) -> i32 {
        -1
    }

    fn set_model_pose_blend(&mut self, actor: ActorId, weight: f32) {
        let Some((owner, frame)) = self
            .binding(actor)
            .and_then(|b| Some((b.world_actor?, b.frame_key?)))
        else {
            return;
        };
        let model = ModelKey(frame);
        if self.arena.model(model).is_err() {
            return;
        }
        match visuals::set_pose_blend(self.arena, model, weight) {
            Ok(true) if weight == 0.0 => self.host.visuals.poses.push((owner, model)),
            Ok(_) => {}
            Err(error) => {
                self.host.visuals.error.get_or_insert(error);
            }
        }
    }

    fn release_playback_visuals(&mut self) {
        let actors = self.entities.as_mut().map(|world| &mut *world.actors);
        if let Err(error) = self.host.release_visuals(self.arena, actors) {
            self.host.visuals.error.get_or_insert(error);
        }
    }

    fn apply_active_camera(&mut self, pos: Vec3, dir: Vec3, roll: f32, fov: f32) {
        if !vec3_is_finite(pos) || !vec3_is_finite(dir) {
            return;
        }
        let Some(norm_dir) = normalize_vec3(dir) else {
            return;
        };
        let roll_rad = if roll.is_finite() { roll } else { 0.0 };
        let fov_rad = if fov.is_finite() && fov > 0.0 {
            let raw = if fov > 3.2 { fov.to_radians() } else { fov };
            raw.clamp(0.2, 2.3)
        } else {
            60.0_f32.to_radians()
        };

        self.host.active_camera_pose = Some(CutsceneCameraPose {
            eye: pos,
            forward: norm_dir,
            roll_rad,
            fov_rad,
        });

        if let Some(scene_key) = self.scene_key {
            if let Ok(Some(cam_key)) = self.arena.scene_active_camera(scene_key) {
                self.host
                    .visuals
                    .write_camera(self.arena, cam_key, |arena| {
                        arena.camera_set_position(cam_key, pos)?;
                        arena.camera_set_direction(cam_key, norm_dir, roll_rad)?;
                        arena.camera_set_fov(cam_key, fov_rad)?;
                        arena.camera_update(cam_key)
                    });
            }
        }
    }

    fn set_active_camera_range(&mut self, near: f32, far: f32) {
        if !near.is_finite() || !far.is_finite() || near <= 0.001 || far <= near + 0.01 {
            return;
        }
        if let Some(scene_key) = self.scene_key {
            if let Ok(Some(cam_key)) = self.arena.scene_active_camera(scene_key) {
                self.host
                    .visuals
                    .write_camera(self.arena, cam_key, |arena| {
                        arena.camera_set_range(cam_key, near, far)
                    });
            }
        }
    }

    fn set_overlay_texture(&mut self, texture: Option<&str>, opaque: bool, _reload: bool) {
        self.host.active_overlay_texture = texture
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        self.host.overlay_opaque = opaque;
    }

    fn set_overlay_fade(&mut self, fade: f32, color: u32) {
        let clamped = if fade.is_finite() {
            fade.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.host.overlay_fade_alpha = clamped;
        self.host.overlay_fade_color = color;
    }

    fn global_program_run(&mut self, name: &str) {
        self.host.pending_global_program = Some(name.to_owned());
    }

    fn global_program_pending(&self) -> bool {
        self.host.pending_global_program.is_some()
    }

    fn set_sound_frame_on(&mut self, frame_name: &str, on: bool) {
        let Some(actor_id) = self.find_actor_by_frame_name(frame_name) else {
            return;
        };
        let Some(frame_key) = self.binding(actor_id).and_then(|b| b.frame_key) else {
            return;
        };
        if self.arena.frame(frame_key).is_ok() {
            self.host.save_frame_once(self.arena, frame_key);
            let _ = self.arena.set_frame_on(frame_key, u32::from(on));
        }
    }

    fn dabing_cutscene(&mut self, item: &CutsceneDabingItem) {
        self.recording_item(item);
    }

    fn subtitles_add_cutscene(&mut self, item: &CutsceneSubtitleItem) {
        if item.text_id != 0 {
            self.host.active_subtitle_id = Some(item.text_id);
            self.host.active_subtitle_remaining_ms = if item.duration > 0 {
                item.duration
            } else {
                DEFAULT_SUBTITLE_DURATION_MS
            };
        }
    }

    fn dabing_cutscene_morph(&mut self, _item: &CutsceneMorphItem, _scaled_time: u32) {}

    fn dabing_update_frames(&mut self) {}

    fn dabing_stop(&mut self, chanel: i32) {
        self.stop_speech(chanel);
    }

    fn dabing_set_model(&mut self, chanel: i32, frame: Option<FrameId>) {
        self.set_speech_model(chanel, frame);
    }

    fn dabing_speak(&mut self, chanel: i32, speech: u32, _with_subtitle: bool, _kind: u32) {
        self.enqueue_speech(chanel, speech);
    }

    fn open_animation_set(&mut self, path: &str, options: u32) -> Option<AnimSetId> {
        let normalized = normalize_asset_rel_path(path);
        if normalized.is_empty() {
            return None;
        }
        let key = self.arena.animation_sets_mut().create();
        let open_result = match self.arena.animation_sets_mut().get_mut(key) {
            Ok(set) => open_animation_set_from_installation(
                set,
                &normalized,
                0,
                self.installation,
                self.loading_anim,
                self.pump,
            ),
            Err(_) => {
                let _ = self.arena.animation_sets_mut().release(key);
                return None;
            }
        };
        match open_result {
            Ok(0) => {
                // Open flags and playback options are separate in CreateAnim.
                // mafia-re 2a0d9f5 game/mission/C_recorder.cpp:1638-1668.
                if let Ok(set) = self.arena.animation_sets_mut().get_mut(key) {
                    set.set_options(options);
                }
                let id = self.host.next_anim_id;
                self.host.next_anim_id = self.host.next_anim_id.wrapping_add(1).max(1);
                self.host.opened_anim_sets.push(key);
                self.host.anim_id_to_key.insert(id, key);
                Some(id)
            }
            _ => {
                let _ = self.arena.animation_sets_mut().release(key);
                None
            }
        }
    }

    fn release_animation_set(&mut self, anim_set: AnimSetId) {
        let Some(key) = self.host.anim_id_to_key.remove(&anim_set) else {
            return;
        };
        for channels in &mut self.host.visuals.humans {
            if let Err(error) = channels.unbind(self.arena, Some(key)) {
                self.host.visuals.error.get_or_insert(error);
            }
        }
        if let Some(pos) = self.host.opened_anim_sets.iter().position(|&k| k == key) {
            self.host.opened_anim_sets.remove(pos);
        }
        let _ = self.arena.animation_sets_mut().release(key);
    }

    fn read_dta_file(&self, name: &str) -> Option<Vec<u8>> {
        read_rep_from_installation(self.installation, name).ok()
    }

    fn read_tck_file(&self, name: &str) -> Option<Vec<u8>> {
        let norm = normalize_asset_rel_path(name);
        if norm.is_empty() {
            return None;
        }
        let mut candidates = Vec::with_capacity(2);
        candidates.push(norm.clone());
        if !norm.to_ascii_lowercase().starts_with("anims/") {
            candidates.push(format!("anims/{norm}"));
        }
        for cand in candidates {
            if let Ok(Some(bytes)) = self.installation.read_optional_original_path(&cand) {
                return Some(bytes);
            }
            if let Ok(Some(bytes)) = self.installation.read_optional(&cand) {
                return Some(bytes);
            }
        }
        None
    }

    fn get_skip_frames(&self) -> i32 {
        self.mission.get_skip_frames()
    }

    fn set_skip_frames(&mut self, frames: i32) {
        self.mission.set_skip_frames(frames);
    }

    fn entity_block(&mut self, block: bool, hide: bool) -> Result<(), String> {
        if !block && !self.host.holds_entities() {
            return Ok(());
        }
        let owners = self
            .entities
            .as_mut()
            .ok_or("EntityBlock: mission actors unavailable")?;
        let levels = &mut self.host.entity_blocks;
        if block {
            let flags = &self.host.actor_cutscene_flags;
            levels.push(VecDeque::new());
            owners.block_recording(
                self.arena,
                hide,
                |actor| {
                    flags
                        .get(&actor.identity())
                        .is_some_and(|bits| bits & (ACTF_CUTSCENE_PLAY | ACTF_CUTSCENE_PLAYED) != 0)
                },
                levels.last_mut().expect("just pushed a recorder block"),
            )
        } else {
            let held = levels.last_mut().expect("nonempty recorder blocks");
            let result = owners.release_recording(self.arena, held);
            levels.pop();
            result
        }
    }

    fn subtitles_clear(&mut self) {
        self.host.active_subtitle_id = None;
        self.host.active_subtitle_remaining_ms = 0;
    }

    fn indicators_add_flags(&mut self, _flags: u32) {}

    fn set_w_buffer(&mut self, _enabled: bool) {}

    fn parhelia_set_center(&mut self, _centered: bool) {}
}

/// Scan `installation.asset_paths("records")` for a matching `.rep` recording
/// for cutscene-only missions (`intro`, `intermezzo*`, `fmv*`).
pub fn auto_discover_rep_for_mission(mission: &str, installation: &Installation) -> Option<String> {
    if !is_cutscene_scene(mission) {
        return None;
    }
    let paths = installation.asset_paths("records").ok()?;
    let lower = mission.trim().to_ascii_lowercase();
    let compact: String = lower
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    let stripped_fmv = lower
        .strip_prefix("fmv")
        .map(str::trim)
        .unwrap_or(lower.as_str());
    let stripped_fmv_compact: String = stripped_fmv
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();

    // Build ordered search tokens (e.g. "intermezzo02" -> ["intermezzo02", "intermezzo2", "inter02", "inter2"]).
    let mut tokens: Vec<String> = Vec::new();
    let push_token = |tokens: &mut Vec<String>, t: String| {
        if !t.is_empty() && !tokens.iter().any(|existing| existing == &t) {
            tokens.push(t);
        }
    };
    push_token(&mut tokens, lower.clone());
    push_token(&mut tokens, compact.clone());
    push_token(&mut tokens, stripped_fmv.to_string());
    push_token(&mut tokens, stripped_fmv_compact.clone());

    if let Some(num) = stripped_fmv_compact.strip_prefix("intermezzo") {
        let trimmed_zero = num.trim_start_matches('0');
        let digit = if trimmed_zero.is_empty() {
            num
        } else {
            trimmed_zero
        };
        if !digit.is_empty() {
            push_token(&mut tokens, format!("intermezzo{digit}"));
            push_token(&mut tokens, format!("intermezzo0{digit}"));
            push_token(&mut tokens, format!("inter{digit}"));
            push_token(&mut tokens, format!("inter0{digit}"));
        }
    } else if lower == "intro" {
        push_token(&mut tokens, "00intro".to_string());
        push_token(&mut tokens, "uvod".to_string());
    } else if stripped_fmv_compact == "konec" {
        push_token(&mut tokens, "konec".to_string());
        push_token(&mut tokens, "outro".to_string());
        push_token(&mut tokens, "ending".to_string());
    }

    let mut best: Option<(u8, String)> = None;
    for path in paths {
        let norm = path.replace('\\', "/");
        let path_lower = norm.to_ascii_lowercase();
        if !path_lower.ends_with(".rep") {
            continue;
        }
        let file_name = path_lower.rsplit('/').next().unwrap_or(path_lower.as_str());
        let stem = file_name.strip_suffix(".rep").unwrap_or(file_name);
        let stem_compact: String = stem.chars().filter(|c| c.is_ascii_alphanumeric()).collect();

        let score = if stem == lower || stem_compact == compact {
            Some(0u8)
        } else if !stripped_fmv.is_empty()
            && (stem == stripped_fmv || stem_compact == stripped_fmv_compact)
        {
            Some(1u8)
        } else if tokens
            .iter()
            .any(|tok| stem == tok.as_str() || stem_compact == tok.as_str())
        {
            Some(2u8)
        } else if tokens.iter().any(|tok| {
            tok.len() >= 4
                && (stem.starts_with(tok.as_str())
                    || stem_compact.starts_with(tok.as_str())
                    || stem.contains(tok.as_str())
                    || stem_compact.contains(tok.as_str()))
        }) {
            Some(3u8)
        } else {
            None
        };

        if let Some(prio) = score {
            if best
                .as_ref()
                .is_none_or(|(best_prio, best_path)| (prio, &norm) < (*best_prio, best_path))
            {
                best = Some((prio, norm));
            }
        }
    }

    best.map(|(_, path)| path)
}

/// Stop the recording and release any resources left after a partial load.
/// The VM may already have handed individual slots and the camera to a script.
pub fn release_session_cutscene_host(session: &mut MissionLoadSession) {
    session.stop_recording_speech();
    LiveCutsceneHostAdapter::new(session.cutscene_host_parts_mut()).close_recording();
}

/// Normalize a Mafia asset path (`\` -> `/`, trimming whitespace and leading slashes).
pub(crate) fn normalize_asset_rel_path(name: &str) -> String {
    name.trim()
        .replace('\\', "/")
        .trim_start_matches("./")
        .trim_start_matches('/')
        .to_string()
}

/// Script operands traditionally omit the records directory and extension.
/// Preserve explicit paths for direct host callers. Never replace a failed
/// read of an existing asset with a second asset of the same name.
pub(crate) fn read_rep_from_installation(
    installation: &Installation,
    name: &str,
) -> Result<Vec<u8>, String> {
    let norm = normalize_asset_rel_path(name);
    if norm.is_empty() {
        return Err("empty recording name".into());
    }
    // mafia-re 2a0d9f5 game/mission/C_program.cpp:3672-3701. A bare
    // operand always identifies a file under records. Do not retry a
    // missing .rep as a different extensionless file or a root-level asset.
    let mut path = if norm.contains('/') {
        norm
    } else {
        format!("records/{norm}")
    };
    if !path.contains('.') {
        path.push_str(".rep");
    }
    installation
        .read_optional_original_path(&path)
        .map_err(|error| format!("open {path:?}: {error}"))?
        .ok_or_else(|| format!("recording {path:?} not found"))
}

fn extract_rep_actor_frame_names(bytes: &[u8]) -> Vec<String> {
    if bytes.len() < FILE_HEADER_SIZE {
        return Vec::new();
    }
    let Some(magic) = read_i32_le(bytes, 0x00) else {
        return Vec::new();
    };
    if magic != CUTSCENE_FILE_MAGIC {
        return Vec::new();
    }
    let Some(num_actors) = read_u32_le(bytes, 0x0c).map(|n| n as usize) else {
        return Vec::new();
    };
    if num_actors == 0 || num_actors > 4_096 {
        return Vec::new();
    }
    // Skip C_cutscene_anim_names at FILE_HEADER_SIZE: i32 num_items + i32 last_id + num_items * 0x34.
    let Some(num_anim_names) = read_i32_le(bytes, FILE_HEADER_SIZE) else {
        return Vec::new();
    };
    if num_anim_names < 0 {
        return Vec::new();
    }
    let Some(names_bytes) = (num_anim_names as usize)
        .checked_mul(0x34)
        .and_then(|v| v.checked_add(8))
    else {
        return Vec::new();
    };
    let Some(actors_start) = FILE_HEADER_SIZE.checked_add(names_bytes) else {
        return Vec::new();
    };
    let Some(actors_end) = num_actors
        .checked_mul(FILE_ACTOR_SIZE)
        .and_then(|v| actors_start.checked_add(v))
    else {
        return Vec::new();
    };
    if actors_end > bytes.len() {
        return Vec::new();
    }

    let mut out = Vec::with_capacity(num_actors);
    for idx in 0..num_actors {
        let off = actors_start + idx * FILE_ACTOR_SIZE;
        let raw = &bytes[off..off + 36];
        let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
        let name = String::from_utf8_lossy(&raw[..end]).into_owned();
        out.push(name);
    }
    out
}

fn native_actor_type_for_vtable(vtable: ActorVtable) -> i32 {
    match vtable {
        ActorVtable::Player => ACTOR_PLAYER,
        ActorVtable::Human => ACTOR_HUMAN,
        ActorVtable::Car | ActorVtable::CarEx | ActorVtable::TrafficCar => ACTOR_CAR,
        ActorVtable::Door => ACTOR_DOOR,
        ActorVtable::BoxNew => ACTOR_DYN_OBJECT,
        ActorVtable::Entity => ACTOR_ENTITY,
        _ => ACTOR_ACTOR,
    }
}

fn decode_arena_frame_name(arena: &ModelArena, frame: FrameKey) -> Option<String> {
    let raw = arena.frame_name_or_empty(frame).ok()?;
    let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
    Some(String::from_utf8_lossy(&raw[..end]).trim().to_string())
}

fn resolve_actor_world_pos_and_fwd(
    actor: ActorReferenceId,
    world: Option<&ActorWorld>,
    arena: &mut ModelArena,
) -> Option<([f32; 3], [f32; 3])> {
    let world = world?;
    let base = world.state(actor).ok()?;
    if let Some(fref) = base.frame_id() {
        let fk = FrameKey(fref.identity());
        if arena.frame(fk).is_ok() {
            let pos = arena.frame_world_position(fk).ok().or_else(|| {
                arena.state(fk).ok().map(|st| {
                    if frm_wmat_valid(st.flags) {
                        [
                            st.world.elements[12],
                            st.world.elements[13],
                            st.world.elements[14],
                        ]
                    } else {
                        [
                            st.local.elements[12],
                            st.local.elements[13],
                            st.local.elements[14],
                        ]
                    }
                })
            });
            let fwd = arena.frame_world_direction(fk).ok().unwrap_or(base.dir());
            if let Some(p) = pos.filter(|v| vec3_is_finite(*v)) {
                return Some((p, sanitize_vec3(fwd, [0.0, 0.0, 1.0])));
            }
        }
    }
    let pos = base.pos();
    if vec3_is_finite(pos) {
        Some((pos, sanitize_vec3(base.dir(), [0.0, 0.0, 1.0])))
    } else {
        None
    }
}

fn read_u32_le(data: &[u8], offset: usize) -> Option<u32> {
    let end = offset.checked_add(4)?;
    let arr: [u8; 4] = data.get(offset..end)?.try_into().ok()?;
    Some(u32::from_le_bytes(arr))
}

fn read_i32_le(data: &[u8], offset: usize) -> Option<i32> {
    read_u32_le(data, offset).map(|v| v as i32)
}

fn read_f32_le(data: &[u8], offset: usize) -> Option<f32> {
    Some(f32::from_bits(read_u32_le(data, offset)?))
}

fn read_vec3_le(data: &[u8], offset: usize) -> Option<[f32; 3]> {
    Some([
        read_f32_le(data, offset)?,
        read_f32_le(data, offset.checked_add(4)?)?,
        read_f32_le(data, offset.checked_add(8)?)?,
    ])
}

fn read_quat_wxyz_le(data: &[u8], offset: usize) -> Option<[f32; 4]> {
    Some([
        read_f32_le(data, offset)?,
        read_f32_le(data, offset.checked_add(4)?)?,
        read_f32_le(data, offset.checked_add(8)?)?,
        read_f32_le(data, offset.checked_add(12)?)?,
    ])
}

fn vec3_is_finite(v: [f32; 3]) -> bool {
    v[0].is_finite() && v[1].is_finite() && v[2].is_finite()
}

fn sanitize_vec3(v: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    if vec3_is_finite(v) {
        v
    } else {
        fallback
    }
}

fn normalize_vec3(v: [f32; 3]) -> Option<[f32; 3]> {
    if !vec3_is_finite(v) {
        return None;
    }
    let len_sq = f64::from(v[0]).powi(2) + f64::from(v[1]).powi(2) + f64::from(v[2]).powi(2);
    if !len_sq.is_finite() || len_sq <= 1.0e-12 {
        return None;
    }
    let inv = len_sq.sqrt().recip();
    Some([
        (f64::from(v[0]) * inv) as f32,
        (f64::from(v[1]) * inv) as f32,
        (f64::from(v[2]) * inv) as f32,
    ])
}

fn normalize_vec3_or(v: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    normalize_vec3(v).unwrap_or(fallback)
}

fn normalize_xz(v: [f32; 3]) -> Option<[f32; 3]> {
    if !v[0].is_finite() || !v[2].is_finite() {
        return None;
    }
    let len_sq = f64::from(v[0]).powi(2) + f64::from(v[2]).powi(2);
    if !len_sq.is_finite() || len_sq <= 1.0e-6 {
        return None;
    }
    let inv = len_sq.sqrt().recip();
    Some([
        (f64::from(v[0]) * inv) as f32,
        0.0,
        (f64::from(v[2]) * inv) as f32,
    ])
}

fn normalize_squat(wxyz: [f32; 4]) -> Option<SQuat> {
    if !wxyz.iter().all(|c| c.is_finite()) {
        return None;
    }
    let len_sq = f64::from(wxyz[0]).powi(2)
        + f64::from(wxyz[1]).powi(2)
        + f64::from(wxyz[2]).powi(2)
        + f64::from(wxyz[3]).powi(2);
    if !len_sq.is_finite() || len_sq <= 1.0e-10 {
        return None;
    }
    let inv = len_sq.sqrt().recip();
    Some(SQuat {
        wxyz: [
            (f64::from(wxyz[0]) * inv) as f32,
            (f64::from(wxyz[1]) * inv) as f32,
            (f64::from(wxyz[2]) * inv) as f32,
            (f64::from(wxyz[3]) * inv) as f32,
        ],
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::cutscene_recorder::{
        CAMERA_KEY_SIZE, CUTKEYF_UNKNOWN_1, CUTSCENE_END_FOV, CUTSCENE_IDLE, CUTSCENE_STOPPED,
        DABING_ITEM_SIZE, OVERLAYF_FULL, OVERLAY_KEY_SIZE, RECORDS_BLOCK_HEADER,
        SUBTITLE_ITEM_SIZE, TARGET_KEY_SIZE, TRACKS_HEAD_SIZE,
    };
    use crate::game_camera_projection::GameCameraProjection;
    use crate::host_message_pump::HostMessagePumpMode;
    use crate::host_scene_adapters::InspectionScreen;
    use crate::indicators::{IndicatorsState, TimerClock};
    use crate::load_scene_callback::{LoadingScreenDevice, LoadingScreenFrame};
    use crate::mission_load_session::MissionOwnedCounts;
    use crate::mission_open_order::{OpenAttempt, OpenResult};
    use crate::model_loading::ModelError;
    use crate::native_precision::Pc24PrecisionState;
    use crate::scene_projection::SceneRenderBackend;

    struct TestFixture(std::path::PathBuf);

    impl TestFixture {
        fn new(tag: &str) -> Self {
            static COUNTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "lhr-cutscene-host-{tag}-{}-{n}",
                std::process::id(),
            ));
            std::fs::create_dir_all(path.join("missions/intro")).unwrap();
            std::fs::create_dir_all(path.join("Models")).unwrap();
            std::fs::create_dir_all(path.join("Anims")).unwrap();
            std::fs::create_dir_all(path.join("records")).unwrap();
            std::fs::create_dir_all(path.join("sounds")).unwrap();
            Self(path)
        }

        fn write(&self, rel: &str, bytes: &[u8]) {
            let full = self.0.join(rel);
            if let Some(parent) = full.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(full, bytes).unwrap();
        }
    }

    impl Drop for TestFixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    struct StubDevice;
    impl LoadingScreenDevice for StubDevice {
        fn set_alpha_blend_state(&mut self) -> Result<(), String> {
            Ok(())
        }
        fn present_loading_screen(&mut self, _: LoadingScreenFrame<'_>) -> Result<(), String> {
            Ok(())
        }
    }
    impl SceneRenderBackend for StubDevice {
        fn render_scene(&mut self, _: &ModelArena, _: SceneKey) -> Result<u32, ModelError> {
            Ok(0x8000_0005)
        }
    }

    fn four_ds_dummy(name: &[u8], pos: [f32; 3]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"4DS\0");
        out.extend_from_slice(&29u16.to_le_bytes());
        out.extend_from_slice(&0u64.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // materials
        out.extend_from_slice(&1u16.to_le_bytes()); // frames
        out.push(6); // FrameType::Dummy
        out.extend_from_slice(&0u16.to_le_bytes()); // parent
        for &c in &pos {
            out.extend_from_slice(&c.to_le_bytes());
        }
        for &c in &[1.0_f32, 1.0, 1.0] {
            out.extend_from_slice(&c.to_le_bytes());
        }
        for &c in &[1.0_f32, 0.0, 0.0, 0.0] {
            out.extend_from_slice(&c.to_le_bytes());
        }
        out.push(0); // culling flags
        out.push(name.len() as u8);
        out.extend_from_slice(name);
        out.push(0); // params len
        for &c in &[-1.0_f32, -1.0, -1.0, 1.0, 1.0, 1.0] {
            out.extend_from_slice(&c.to_le_bytes());
        }
        out.push(0); // use_5ds
        out
    }

    fn empty_scene2() -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&0x4c53u16.to_le_bytes());
        out.extend_from_slice(&6u32.to_le_bytes());
        out
    }

    fn five_ds_bytes() -> Vec<u8> {
        let mut payload = Vec::new();
        payload.extend_from_slice(&1u16.to_le_bytes()); // num_anims
        payload.extend_from_slice(&10u16.to_le_bytes()); // end_time (400 ms)
        let name_off = 4u32 + 8;
        let keys_off = name_off + 8;
        payload.extend_from_slice(&name_off.to_le_bytes());
        payload.extend_from_slice(&keys_off.to_le_bytes());
        payload.extend_from_slice(b"actor_a\0");
        // Minimal key block: flags=0 (no tracks)
        payload.extend_from_slice(&0u16.to_le_bytes());
        payload.extend_from_slice(&0u16.to_le_bytes());

        let mut out = b"5DS\0".to_vec();
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&[0u8; 8]);
        out.extend_from_slice(&(payload.len() as i32).to_le_bytes());
        out.extend_from_slice(&payload);
        out
    }

    fn write_fixed(dst: &mut [u8], s: &str) {
        dst.fill(0);
        let bytes = s.as_bytes();
        let n = bytes.len().min(dst.len().saturating_sub(1));
        dst[..n].copy_from_slice(&bytes[..n]);
    }

    pub(crate) fn build_synthetic_rep(
        frame_name: &str,
        anim_name: Option<&str>,
        actor_pos: [f32; 3],
        cam_pos: [f32; 3],
        cam_target: [f32; 3],
        overlay_color: u32,
        speech_id: u32,
        subtitle_id: u32,
    ) -> Vec<u8> {
        // 1. Anim names section
        let mut anim_names = Vec::new();
        if let Some(aname) = anim_name {
            anim_names.extend_from_slice(&1i32.to_le_bytes()); // num_items
            anim_names.extend_from_slice(&0x101i32.to_le_bytes()); // last_id
            anim_names.extend_from_slice(&0i32.to_le_bytes()); // index 0
            let mut nbuf = [0u8; 48];
            write_fixed(&mut nbuf, aname);
            anim_names.extend_from_slice(&nbuf);
        } else {
            anim_names.extend_from_slice(&0i32.to_le_bytes());
            anim_names.extend_from_slice(&0x100i32.to_le_bytes());
        }

        // 2. One actor record block: 8-byte header + one 0x5c S_actor_record at t=0
        let mut actor_block = vec![0u8; RECORDS_BLOCK_HEADER + ACTOR_RECORD_FULL_BYTES];
        let rec = &mut actor_block[RECORDS_BLOCK_HEADER..];
        rec[0x00..0x04].copy_from_slice(&0i32.to_le_bytes()); // time
        rec[0x04..0x08].copy_from_slice(&1i32.to_le_bytes()); // type = 1
        rec[0x08..0x0c].copy_from_slice(&actor_pos[0].to_le_bytes());
        rec[0x0c..0x10].copy_from_slice(&actor_pos[1].to_le_bytes());
        rec[0x10..0x14].copy_from_slice(&actor_pos[2].to_le_bytes());
        // S_quat WXYZ = (1, 0, 0, 0)
        rec[0x14..0x18].copy_from_slice(&1.0_f32.to_le_bytes());
        rec[0x18..0x1c].copy_from_slice(&0.0_f32.to_le_bytes());
        rec[0x1c..0x20].copy_from_slice(&0.0_f32.to_le_bytes());
        rec[0x20..0x24].copy_from_slice(&0.0_f32.to_le_bytes());

        // 3. Actor descriptor (0x6c bytes)
        let mut actor_desc = vec![0u8; FILE_ACTOR_SIZE];
        write_fixed(&mut actor_desc[0x00..0x24], frame_name);
        write_fixed(&mut actor_desc[0x24..0x48], "act0");
        actor_desc[0x48..0x4c].copy_from_slice(&8i32.to_le_bytes());
        actor_desc[0x4c..0x50].copy_from_slice(&(ACTOR_RECORD_FULL_BYTES as i32).to_le_bytes());
        actor_desc[0x50..0x54].copy_from_slice(&0i32.to_le_bytes());
        actor_desc[0x54..0x58].copy_from_slice(&0i32.to_le_bytes());
        actor_desc[0x58..0x5c].copy_from_slice(&0i32.to_le_bytes()); // ended
        actor_desc[0x5c..0x60].copy_from_slice(&500i32.to_le_bytes()); // last_key_time
        actor_desc[0x60..0x64].copy_from_slice(&ACTOR_ACTOR.to_le_bytes());
        actor_desc[0x64..0x68].copy_from_slice(&(actor_block.len() as u32).to_le_bytes());
        actor_desc[0x68..0x6c].copy_from_slice(&0u32.to_le_bytes()); // offset

        // 4. Camera keys (3 keys: t=0 fov=60, t=500 fov=60, t=1000 CUTSCENE_END_FOV) + 1 target key
        let mut cam_keys = vec![0u8; 3 * CAMERA_KEY_SIZE];
        let k0 = &mut cam_keys[0..CAMERA_KEY_SIZE];
        k0[0x00..0x04].copy_from_slice(&0u32.to_le_bytes());
        k0[0x04..0x08].copy_from_slice(&0u32.to_le_bytes());
        k0[0x08..0x0c].copy_from_slice(&CUTKEYF_UNKNOWN_1.to_le_bytes());
        k0[0x0c..0x10].copy_from_slice(&cam_pos[0].to_le_bytes());
        k0[0x10..0x14].copy_from_slice(&cam_pos[1].to_le_bytes());
        k0[0x14..0x18].copy_from_slice(&cam_pos[2].to_le_bytes());
        k0[0x30..0x34].copy_from_slice(&0.1_f32.to_le_bytes()); // roll
        k0[0x34..0x38].copy_from_slice(&60.0_f32.to_le_bytes()); // degrees -> normalized to radians

        let k1 = &mut cam_keys[CAMERA_KEY_SIZE..2 * CAMERA_KEY_SIZE];
        k1[0x00..0x04].copy_from_slice(&500u32.to_le_bytes());
        k1[0x04..0x08].copy_from_slice(&500u32.to_le_bytes());
        k1[0x08..0x0c].copy_from_slice(&CUTKEYF_UNKNOWN_1.to_le_bytes());
        k1[0x0c..0x10].copy_from_slice(&cam_pos[0].to_le_bytes());
        k1[0x10..0x14].copy_from_slice(&cam_pos[1].to_le_bytes());
        k1[0x14..0x18].copy_from_slice(&cam_pos[2].to_le_bytes());
        k1[0x30..0x34].copy_from_slice(&0.1_f32.to_le_bytes());
        k1[0x34..0x38].copy_from_slice(&60.0_f32.to_le_bytes());

        let k2 = &mut cam_keys[2 * CAMERA_KEY_SIZE..3 * CAMERA_KEY_SIZE];
        k2[0x00..0x04].copy_from_slice(&1000u32.to_le_bytes());
        k2[0x04..0x08].copy_from_slice(&1000u32.to_le_bytes());
        k2[0x08..0x0c].copy_from_slice(&CUTKEYF_UNKNOWN_1.to_le_bytes());
        k2[0x0c..0x10].copy_from_slice(&cam_pos[0].to_le_bytes());
        k2[0x10..0x14].copy_from_slice(&cam_pos[1].to_le_bytes());
        k2[0x14..0x18].copy_from_slice(&cam_pos[2].to_le_bytes());
        k2[0x34..0x38].copy_from_slice(&CUTSCENE_END_FOV.to_le_bytes());

        let mut target_keys = vec![0u8; TARGET_KEY_SIZE];
        target_keys[0x00..0x04].copy_from_slice(&0u32.to_le_bytes());
        target_keys[0x04..0x08].copy_from_slice(&0u32.to_le_bytes());
        target_keys[0x08..0x0c].copy_from_slice(&CUTKEYF_UNKNOWN_1.to_le_bytes());
        target_keys[0x0c..0x10].copy_from_slice(&cam_target[0].to_le_bytes());
        target_keys[0x10..0x14].copy_from_slice(&cam_target[1].to_le_bytes());
        target_keys[0x14..0x18].copy_from_slice(&cam_target[2].to_le_bytes());

        // 5. Lists section: 16-byte header + 1 overlay key (full opaque black at t=0)
        let mut lists = Vec::new();
        lists.extend_from_slice(&0u32.to_le_bytes()); // speed_bytes
        lists.extend_from_slice(&(OVERLAY_KEY_SIZE as u32).to_le_bytes()); // overlay_bytes
        lists.extend_from_slice(&0u32.to_le_bytes()); // program_bytes
        lists.extend_from_slice(&0u32.to_le_bytes()); // sound_bytes
        let mut okey = vec![0u8; OVERLAY_KEY_SIZE];
        let oflags = OVERLAYF_FULL | 10u32; // time = 10 ms, full fade
        okey[0x00..0x04].copy_from_slice(&oflags.to_le_bytes());
        okey[0x0c..0x10].copy_from_slice(&overlay_color.to_le_bytes());
        lists.extend_from_slice(&okey);

        // 6. Tracks section: 1 dabing item + 1 subtitle item + 0 morphs
        let mut tracks = vec![0u8; TRACKS_HEAD_SIZE + DABING_ITEM_SIZE + SUBTITLE_ITEM_SIZE];
        tracks[0..4].copy_from_slice(&1u32.to_le_bytes());
        tracks[4..8].copy_from_slice(&1u32.to_le_bytes());
        tracks[8..12].copy_from_slice(&0u32.to_le_bytes());
        let dab = &mut tracks[TRACKS_HEAD_SIZE..TRACKS_HEAD_SIZE + DABING_ITEM_SIZE];
        dab[0..4].copy_from_slice(&0u32.to_le_bytes()); // time
        dab[4..8].copy_from_slice(&0i32.to_le_bytes()); // chanel
        dab[8..12].copy_from_slice(&speech_id.to_le_bytes());
        let sub = &mut tracks[TRACKS_HEAD_SIZE + DABING_ITEM_SIZE..];
        sub[0..4].copy_from_slice(&0u32.to_le_bytes()); // time
        sub[4..8].copy_from_slice(&2_500u32.to_le_bytes()); // duration
        sub[8..12].copy_from_slice(&subtitle_id.to_le_bytes());

        // 7. File header (0x60 bytes)
        let mut header = vec![0u8; FILE_HEADER_SIZE];
        header[0x00..0x04].copy_from_slice(&CUTSCENE_FILE_MAGIC.to_le_bytes());
        header[0x04..0x08].copy_from_slice(&(anim_names.len() as i32).to_le_bytes());
        header[0x08..0x0c].copy_from_slice(&(actor_block.len() as u32).to_le_bytes());
        header[0x0c..0x10].copy_from_slice(&1u32.to_le_bytes()); // num_actors
        header[0x14..0x18].copy_from_slice(&3u32.to_le_bytes()); // num_keys
        header[0x18..0x1c].copy_from_slice(&1u32.to_le_bytes()); // num_targets
        header[0x1c..0x20].copy_from_slice(&(lists.len() as u32).to_le_bytes());
        header[0x20..0x24].copy_from_slice(&(tracks.len() as u32).to_le_bytes());

        let mut out = Vec::new();
        out.extend_from_slice(&header);
        out.extend_from_slice(&anim_names);
        out.extend_from_slice(&actor_desc);
        out.extend_from_slice(&actor_block);
        out.extend_from_slice(&cam_keys);
        out.extend_from_slice(&target_keys);
        out.extend_from_slice(&lists);
        out.extend_from_slice(&tracks);
        out
    }

    fn open_intro_session(fixture: &TestFixture) -> MissionLoadSession {
        fixture.write("tables/version.txt", b"en");
        let mut language = vec![0; 56 + 256 * 2];
        language[..4].copy_from_slice(b"Lang");
        language[4..6].copy_from_slice(b"en");
        fixture.write("tables/lang_en.def", &language);
        let installation = Installation::open(&fixture.0).unwrap();
        let mut session =
            MissionLoadSession::new(installation, Pc24PrecisionState::new(false)).unwrap();
        session.set_permissive_original_data(true);
        session
            .select_host_message_pump(HostMessagePumpMode::NoWindow)
            .unwrap();
        session
            .install_indicators(IndicatorsState::constructed(TimerClock {
                hour: 12,
                minute: 0,
                second: 0,
            }))
            .unwrap();
        session.select_loading_menu_startup_language().unwrap();
        session.create_loading_indicator_assets().unwrap();

        let mut screen = InspectionScreen {
            size: [800, 600],
            viewport: [0, 0, 800, 600],
        };
        let mut device = StubDevice;
        let mut attempt = OpenAttempt::default();
        let result = session
            .open_source_in_order(
                &mut attempt,
                "intro",
                false,
                &[b"Models"],
                GameCameraProjection {
                    global_mode: 0,
                    screen_flag_46f4: false,
                },
                &mut screen,
                &mut device,
            )
            .unwrap();
        assert_eq!(result, OpenResult::Opened);
        session
    }

    #[test]
    fn rep_load_play_skip_and_zero_leak_teardown() {
        let fixture = TestFixture::new("rep-lifecycle");
        fixture.write(
            "missions/intro/scene.4ds",
            &four_ds_dummy(b"ACTOR_A", [1.0, 2.0, 3.0]),
        );
        fixture.write("missions/intro/scene2.bin", &empty_scene2());
        fixture.write("Anims/cut_walk.5ds", &five_ds_bytes());
        fixture.write("sounds/00001234.wav", b"RIFF....WAVE");
        let rep = build_synthetic_rep(
            "actor_a", // lowercase on purpose to verify case-insensitive fallback!
            Some("cut_walk.i3d"),
            [12.0, 4.0, -7.0],
            [0.0, 2.0, 0.0],
            [0.0, 2.0, 10.0],
            0x0010_2030,
            1234,
            7200,
        );
        fixture.write("records/intro.rep", &rep);

        let installation = Installation::open(&fixture.0).unwrap();
        let discovered = auto_discover_rep_for_mission("intro", &installation);
        assert_eq!(discovered.as_deref(), Some("records/intro.rep"));
        assert!(auto_discover_rep_for_mission("MISE01", &installation).is_none());
        assert!(auto_discover_rep_for_mission("00menu", &installation).is_none());

        let mut session = open_intro_session(&fixture);
        let active_cam = session
            .scene()
            .unwrap()
            .and_then(|s| session.arena().scene_active_camera(s).unwrap())
            .expect("intro session should have an active camera");
        let orig_clip_range = session.arena().camera_clip_range(active_cam).unwrap();
        let orig_fov = session.arena().camera_fov(active_cam).unwrap();
        assert!(session.try_start_rep_cutscene("records/intro.rep"));
        assert_eq!(
            session.arena().camera_clip_range(active_cam).unwrap(),
            Some([0.1, 300.0])
        );
        assert!(session.gameplay_tick_state().cutscene_host.is_playing());
        assert_eq!(
            session
                .gameplay_tick_state()
                .cutscene_host
                .opened_anim_sets()
                .len(),
            1
        );

        // Tick 20ms -> evaluates camera, actor transform, overlay fade, dubbing, and subtitle!
        session.drain_and_tick_cutscene_host(20).unwrap();
        let ch = &session.gameplay_tick_state().cutscene_host;
        assert!(ch.is_playing());
        let cam = ch.active_camera_pose.expect("camera pose should be active");
        assert_eq!(cam.eye, [0.0, 2.0, 0.0]);
        assert!((cam.forward[2] - 1.0).abs() < 1e-4);
        assert!((cam.fov_rad - 60.0_f32.to_radians()).abs() < 1e-4);
        assert!((ch.overlay_fade_alpha - 1.0).abs() < 1e-4);
        assert_eq!(ch.overlay_fade_color, 0x0010_2030);
        assert_eq!(ch.active_subtitle_id, Some(7200));
        assert!(
            !ch.saved_frames().is_empty(),
            "at least ACTOR_A frame must be saved before mutation"
        );
        let actor_fk = ch
            .saved_frames()
            .iter()
            .map(|(fk, ..)| *fk)
            .find(|&fk| {
                decode_arena_frame_name(session.arena(), fk)
                    .is_some_and(|n| n.eq_ignore_ascii_case("ACTOR_A"))
            })
            .expect("ACTOR_A frame should be tracked in saved_frames");
        let moved_state = session.arena().state(actor_fk).unwrap();
        assert_eq!(
            [
                moved_state.local.elements[12],
                moved_state.local.elements[13],
                moved_state.local.elements[14],
            ],
            [12.0, 4.0, -7.0]
        );
        assert_eq!(
            session.pop_cutscene_voice_path().as_deref(),
            Some("sounds/00001234.wav")
        );

        // Skip active cutscene -> stops playback and clears camera/fade.
        session.skip_active_cutscene();
        assert!(!session.gameplay_tick_state().cutscene_host.is_playing());
        assert_eq!(
            session.gameplay_tick_state().cutscene_host.recorder.state,
            CUTSCENE_IDLE
        );
        assert!(session
            .gameplay_tick_state()
            .cutscene_host
            .active_camera_pose
            .is_none());
        assert_eq!(
            session
                .gameplay_tick_state()
                .cutscene_host
                .overlay_fade_alpha,
            0.0
        );

        // Zero-leak teardown restores saved frame transform and frees all animation sets.
        release_session_cutscene_host(&mut session);
        assert_eq!(
            session.gameplay_tick_state().cutscene_host.recorder.state,
            CUTSCENE_STOPPED
        );
        let restored_state = session.arena().state(actor_fk).unwrap();
        assert_eq!(
            [
                restored_state.local.elements[12],
                restored_state.local.elements[13],
                restored_state.local.elements[14],
            ],
            [1.0, 2.0, 3.0]
        );
        assert_eq!(
            session.arena().camera_clip_range(active_cam).unwrap(),
            orig_clip_range,
            "active camera clip range (near, far) must be restored on cutscene teardown"
        );
        assert_eq!(
            session.arena().camera_fov(active_cam).unwrap(),
            orig_fov,
            "active camera FOV must be restored on cutscene teardown"
        );
        assert_eq!(session.arena().animation_sets().live_count(), 0);

        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn dialog_camera_framing_is_finite_and_tracks_over_the_shoulder() {
        let pose_even = compute_over_the_shoulder_dialog_pose(
            [10.0, 0.0, 10.0],
            [0.0, 0.0, -1.0],
            Some([10.0, 0.0, 6.0]),
            0,
        );
        let pose_odd = compute_over_the_shoulder_dialog_pose(
            [10.0, 0.0, 10.0],
            [0.0, 0.0, -1.0],
            Some([10.0, 0.0, 6.0]),
            1,
        );
        assert!(pose_even.eye.iter().all(|c| c.is_finite()));
        assert!(pose_even.forward.iter().all(|c| c.is_finite()));
        assert!(
            pose_even.forward[2] > 0.7,
            "expected camera looking +Z toward speaker"
        );
        assert!(pose_even.eye[0] > 10.0);
        assert!(pose_odd.eye[0] < 10.0);
        assert!((pose_even.fov_rad - 45.0_f32.to_radians()).abs() < 1e-5);
    }

    #[test]
    fn overlay_fade_clamps_out_of_range_and_non_finite_values() {
        let fixture = TestFixture::new("fade-clamp");
        fixture.write(
            "missions/intro/scene.4ds",
            &four_ds_dummy(b"ROOT_A", [0.0; 3]),
        );
        fixture.write("missions/intro/scene2.bin", &empty_scene2());
        let mut session = open_intro_session(&fixture);

        {
            let mut adapter = LiveCutsceneHostAdapter::new(session.cutscene_host_parts_mut());
            adapter.set_overlay_fade(2.75, 0x00FF_0000);
            assert_eq!(adapter.host.overlay_fade_alpha, 1.0);
            assert_eq!(adapter.host.overlay_fade_color, 0x00FF_0000);

            adapter.set_overlay_fade(-0.5, 0x0000_FF00);
            assert_eq!(adapter.host.overlay_fade_alpha, 0.0);

            adapter.set_overlay_fade(f32::NAN, 0x0000_00FF);
            assert_eq!(adapter.host.overlay_fade_alpha, 0.0);

            adapter.set_overlay_fade(f32::INFINITY, 0x0012_3456);
            assert_eq!(adapter.host.overlay_fade_alpha, 0.0);

            adapter.set_overlay_fade(0.65, 0x00AA_BBCC);
            assert!((adapter.host.overlay_fade_alpha - 0.65).abs() < 1e-6);
            assert_eq!(adapter.host.overlay_fade_color, 0x00AA_BBCC);
        }

        release_session_cutscene_host(&mut session);
        assert_eq!(
            session
                .gameplay_tick_state()
                .cutscene_host
                .overlay_fade_alpha,
            0.0
        );
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn release_session_cutscene_host_drains_orphaned_anim_sets_with_zero_leaks() {
        let fixture = TestFixture::new("zero-leak-anims");
        fixture.write(
            "missions/intro/scene.4ds",
            &four_ds_dummy(b"PROP_X", [5.0, 1.0, 2.0]),
        );
        fixture.write("missions/intro/scene2.bin", &empty_scene2());
        fixture.write("Anims/orphan.5ds", &five_ds_bytes());
        let mut session = open_intro_session(&fixture);

        {
            let mut adapter = LiveCutsceneHostAdapter::new(session.cutscene_host_parts_mut());
            // Open an animation set directly (and attempt a missing one that must not leak).
            let id = adapter.open_animation_set("anims\\orphan.i3d", 1);
            assert!(id.is_some());
            assert!(adapter
                .open_animation_set("anims\\missing.i3d", 1)
                .is_none());
            assert_eq!(adapter.arena.animation_sets().live_count(), 1);
        }

        release_session_cutscene_host(&mut session);
        assert_eq!(session.arena().animation_sets().live_count(), 0);
        assert!(session
            .gameplay_tick_state()
            .cutscene_host
            .opened_anim_sets()
            .is_empty());

        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }
}
