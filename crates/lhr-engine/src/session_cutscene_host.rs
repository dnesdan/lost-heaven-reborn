//! Live [`CutsceneHost`] adapter and zero-leak session cutscene controller over
//! [`ModelArena`], [`ActorWorld`], [`Installation`], and [`CutsceneRecorder`].
//!
//! Bridges Mafia 1's `.rep` cutscene playback (`C_recorder`, `GAME 0x599610` /
//! `0x59a3c0` / `0x59c640`) and in-mission dialog camera framing
//! (`DIALOG_BEGIN` / `DIALOG_CAMSWITCH` / `DIALOG_END`) onto live
//! [`MissionLoadSession`] owners while guaranteeing 100% zero-leak teardown on
//! [`release_session_cutscene_host`].

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use lhr_assets::Installation;

use crate::actor_world::{ActorSource, ActorVtable, ActorWorld};
use crate::animation_set_store::{open_animation_set_from_installation, AnimationSetKey};
use crate::cutscene_camera::is_cutscene_scene;
use crate::cutscene_recorder::{
    ActorId, AnimSetId, CutsceneDabingItem, CutsceneHost, CutsceneMorphItem, CutsceneRecorder,
    CutsceneRecords, CutsceneSubtitleItem, FrameId, Quat, RecordHandle, Vec3, ACTOR_ACTOR,
    ACTOR_CAR, ACTOR_DOOR, ACTOR_DYN_OBJECT, ACTOR_ENTITY, ACTOR_HUMAN, ACTOR_PLAYER,
    CUTSCENE_FILE_MAGIC, CUTSCENE_PLAY, FILE_ACTOR_SIZE, FILE_HEADER_SIZE,
};
use crate::frame_camera::CameraKey;
use crate::frame_lookup::MAX_LOOKUP_VISITS;
use crate::frame_transform::{frm_wmat_valid, FrameKey, FrameKind};
use crate::game_camera_runtime::ENUMF_ALL;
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
/// Native `S_actor_record::anim` bit disabling inter-key blending (`C_actor.h:127`).
const ACTOR_REC_NO_BLEND: u32 = 0x8000;

/// Native `S_car_record::type` indicating a part fell off during recording (`C_car.h:395`).
const CAR_REC_TYPE_PART: i32 = 2;
/// Minimum byte length of an `S_car_record` carrying `part` at `0x2c..0x30` (`C_car.h:386`).
const CAR_REC_PART_MIN_BYTES: usize = 0x30;
/// `S_car_record::part` bit layout (`C_car.h:406-407`).
const CAR_PART_KIND_MASK: u32 = 0x7;
const CAR_PART_INDEX_SHIFT: u32 = 8;
/// `C_DropOut.h:19-25` car part dropout categories.
const DROPOUT_WHEEL: u32 = 1;
const DROPOUT_BUMPER: u32 = 2;
const DROPOUT_LIGHT: u32 = 3;
const DROPOUT_SPZ: u32 = 4;
const DROPOUT_MIRROR: u32 = 5;
const DROPOUT_WING: u32 = 6;
const DROPOUT_DOOR: u32 = 7;
/// `g_dabing.h:76` number of morph levels cleared per region during cutscene morph ticks.
const DABING_MORPH_LEVELS: usize = 8;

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

/// Queued `S_cutscene_sound` frame toggle emitted during `.rep` cutscene playback
/// for downstream audio bridges.
#[derive(Clone, Debug, PartialEq)]
pub struct CutsceneSoundTrigger {
    pub frame_name: String,
    pub enabled: bool,
    pub world_pos: Option<[f32; 3]>,
}

/// Active dubbing eye/head gaze target link (`DABING_CUTSCENE_TARGETS`,
/// `DABING_CUTSCENE_TARGET_N`, `DABING_CUTSCENE_TARGET_E`) for a channel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CutsceneGazeTarget {
    pub channel: usize,
    pub target_n_name: Option<String>,
    pub target_e_name: Option<String>,
    pub target_n_frame: Option<FrameKey>,
    pub target_e_frame: Option<FrameKey>,
}

#[derive(Clone, Debug, PartialEq)]
struct ActiveCutsceneMorph {
    frame: FrameKey,
    start_time: u32,
    duration: u32,
    elapsed: u32,
    levels: [[u8; 2]; 2],
    born_this_tick: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct SavedMorphWeights {
    region_count: usize,
    level_count: usize,
    weights: Vec<f32>,
}

/// Persistent session-owned cutscene playback and dialog-camera state stored on
/// `GameplaySessionState`.
pub type SavedCutsceneFrame = (FrameKey, [f32; 3], SQuat, u32, Option<FrameKey>);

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
    pub pending_sound_events: Vec<CutsceneSoundTrigger>,
    voices: voices::RecordingVoices,
    opened_anim_sets: Vec<AnimationSetKey>,
    saved_frames: Vec<SavedCutsceneFrame>,
    visuals: visuals::RecordedVisuals,
    actor_records_handles: BTreeMap<ActorId, RecordHandle>,
    actor_cutscene_flags: BTreeMap<ActorId, u32>,
    // One layer per acquisition. Keep owner-scoped identities even when a
    // load reaches only a prefix or the game moves an actor between lists.
    entity_blocks: Vec<VecDeque<ActorReferenceId>>,
    anim_id_to_key: BTreeMap<AnimSetId, AnimationSetKey>,
    next_anim_id: AnimSetId,
    dialog_participants: (Option<ActorReferenceId>, Option<ActorReferenceId>),
    active_overlay_texture: Option<String>,
    overlay_opaque: bool,
    active_morphs: Vec<ActiveCutsceneMorph>,
    saved_morph_weights: BTreeMap<u32, SavedMorphWeights>,
    active_gaze_targets: BTreeMap<usize, CutsceneGazeTarget>,
    dropped_car_parts: BTreeSet<(ActorId, u32)>,
    last_tick_dt_ms: u32,
    last_scaled_time: Option<u32>,
    last_time_speed: f32,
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
            && self.pending_sound_events == other.pending_sound_events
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
            && self.active_morphs == other.active_morphs
            && self.saved_morph_weights == other.saved_morph_weights
            && self.active_gaze_targets == other.active_gaze_targets
            && self.dropped_car_parts == other.dropped_car_parts
            && self.last_tick_dt_ms == other.last_tick_dt_ms
            && self.last_scaled_time == other.last_scaled_time
            && self.last_time_speed == other.last_time_speed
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
            pending_sound_events: Vec::new(),
            voices: voices::RecordingVoices::default(),
            opened_anim_sets: Vec::new(),
            saved_frames: Vec::new(),
            visuals: visuals::RecordedVisuals::default(),
            actor_records_handles: BTreeMap::new(),
            actor_cutscene_flags: BTreeMap::new(),
            entity_blocks: Vec::new(),
            anim_id_to_key: BTreeMap::new(),
            next_anim_id: 1,
            dialog_participants: (None, None),
            active_overlay_texture: None,
            overlay_opaque: false,
            active_morphs: Vec::new(),
            saved_morph_weights: BTreeMap::new(),
            active_gaze_targets: BTreeMap::new(),
            dropped_car_parts: BTreeSet::new(),
            last_tick_dt_ms: 0,
            last_scaled_time: None,
            last_time_speed: 1.0,
        }
    }

    /// Drain all queued `S_cutscene_sound` triggers emitted since the previous call.
    pub fn take_pending_sound_events(&mut self) -> Vec<CutsceneSoundTrigger> {
        std::mem::take(&mut self.pending_sound_events)
    }

    /// Name of the active `.rep` cutscene overlay texture (`S_cutscene_overlay_key::texture`),
    /// if an overlay texture is currently active.
    pub fn active_overlay_texture_name(&self) -> Option<&str> {
        self.active_overlay_texture.as_deref()
    }

    /// Returns `true` when the active `.rep` cutscene overlay texture is opaque
    /// (`OVERLAYF_OPAQUE`), rendering at full opacity beneath any fade tint.
    pub fn overlay_is_opaque(&self) -> bool {
        self.overlay_opaque
    }

    /// Inspect the active dubbing gaze target link on `channel`, if any.
    pub fn active_gaze_target(&self, channel: usize) -> Option<&CutsceneGazeTarget> {
        self.active_gaze_targets.get(&channel)
    }

    /// Deterministic map of all active dubbing gaze target links keyed by channel index.
    pub fn active_gaze_targets(&self) -> &BTreeMap<usize, CutsceneGazeTarget> {
        &self.active_gaze_targets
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
        self.last_tick_dt_ms = dt_ms;
        if self.active_subtitle_id.is_some() {
            self.active_subtitle_remaining_ms =
                self.active_subtitle_remaining_ms.saturating_sub(dt_ms);
            if self.active_subtitle_remaining_ms == 0 {
                self.active_subtitle_id = None;
            }
        }
    }

    /// Return the slice of frame transforms and original parents saved prior to cutscene mutation.
    pub fn saved_frames(&self) -> &[SavedCutsceneFrame] {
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
        if self.saved_frames.iter().any(|(k, ..)| *k == frame) {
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
        let orig_parent = arena.links(frame).ok().and_then(|l| l.parent);
        self.saved_frames
            .push((frame, orig_pos, orig_rot, orig_on, orig_parent));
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
    by_actor_id: BTreeMap<ActorId, usize>,
    canonical_name_overrides: BTreeMap<ActorId, String>,
    tick_scaled_time: Option<u32>,
    tick_dt_ms: Option<u32>,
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
        let mut by_actor_id = BTreeMap::new();
        let mut bound_frames: BTreeSet<u32> = BTreeSet::new();

        // 1. Collect all unique live mission actors from ActorWorld (Primary | Active | Static).
        if let Some(world) = entities.as_ref().map(|owners| &*owners.actors) {
            let mut seen_actors = BTreeSet::new();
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
            let mut visited: BTreeSet<u32> = BTreeSet::new();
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
            canonical_name_overrides: BTreeMap::new(),
            tick_scaled_time: None,
            tick_dt_ms: None,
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

    fn update_frame_sector(&mut self, frame_key: FrameKey) {
        let Some(scene_key) = self.scene_key else {
            return;
        };
        let parent = self.arena.links(frame_key).ok().and_then(|l| l.parent);
        let can_resector = match parent {
            None => true,
            Some(p) if p == scene_key.root() => true,
            Some(p) => self
                .arena
                .state(p)
                .is_ok_and(|st| st.kind == FrameKind::Sector),
        };
        if !can_resector {
            return;
        }
        let Ok(world_pos) = self.arena.frame_world_position(frame_key) else {
            return;
        };
        if !vec3_is_finite(world_pos) {
            return;
        }
        let prev_sector = self.arena.get_sector(frame_key).ok().flatten();
        if self
            .arena
            .set_frame_sector_pos(scene_key, frame_key, world_pos)
            .is_ok()
            && self.arena.get_sector(frame_key).ok().flatten() != prev_sector
        {
            let _ = self.arena.update_frame(frame_key);
        }
    }

    pub(super) fn apply_car_part_dropout(&mut self, actor: ActorId, bytes: &[u8]) {
        if bytes.len() < CAR_REC_PART_MIN_BYTES {
            return;
        }
        let Some(car_root) = self.binding(actor).and_then(|b| b.frame_key) else {
            return;
        };
        if self.arena.frame(car_root).is_err() {
            return;
        }
        let Some(part_word) = read_u32_le(bytes, 0x2c) else {
            return;
        };
        let kind = part_word & CAR_PART_KIND_MASK;
        let index = part_word >> CAR_PART_INDEX_SHIFT;
        let Some(part_frame) = find_car_dropout_part_frame(self.arena, car_root, kind, index)
        else {
            return;
        };
        if self.host.dropped_car_parts.insert((actor, part_frame.0)) {
            self.host.save_frame_once(self.arena, part_frame);
            let _ = self.arena.set_frame_on(part_frame, 0);
            let _ = self.arena.update_frame(part_frame);
        }
    }

    pub(super) fn play_non_human_step(
        &mut self,
        actor: ActorId,
        _dt: u32,
        recording: &CutsceneRecorder,
        records: &CutsceneRecords,
        is_car: bool,
    ) {
        if recording.time_speed.is_finite() {
            self.host.last_time_speed = recording.time_speed.clamp(0.05, 8.0);
        }
        let Some(frame_key) = self.binding(actor).and_then(|b| b.frame_key) else {
            return;
        };
        if self.arena.frame(frame_key).is_err() {
            return;
        }
        let Some(cur_off) = records.cur else {
            let _ = self.arena.update_frame(frame_key);
            return;
        };
        let Some((cur_time, cur_kind, cur_bytes)) = read_record_slice(records, cur_off) else {
            let _ = self.arena.update_frame(frame_key);
            return;
        };

        if cur_kind == 0 {
            self.save_recorded_frame(actor, frame_key);
            let _ = self.arena.set_frame_on(frame_key, 0);
            let _ = self.arena.update_frame(frame_key);
            return;
        }

        let Some((cur_pos, cur_rot)) = decode_record_transform(cur_bytes) else {
            let _ = self.arena.update_frame(frame_key);
            return;
        };

        let anim_word = if !is_car && cur_bytes.len() >= ACTOR_RECORD_FULL_BYTES {
            read_u32_le(cur_bytes, 0x58).unwrap_or(0)
        } else {
            0
        };
        let no_blend = !is_car && (anim_word & ACTOR_REC_NO_BLEND) != 0;

        let next_decoded = records
            .next
            .filter(|&next_off| next_off != cur_off)
            .and_then(|next_off| read_record_slice(records, next_off))
            .filter(|&(_, next_kind, _)| next_kind != 0)
            .and_then(|(next_time, _, next_bytes)| {
                let (next_pos, next_rot) = decode_record_transform(next_bytes)?;
                Some((next_time, next_pos, next_rot))
            });

        // mafia-re game/vehicles/C_car.cpp:4843-4871 (C_car::PlayStep) &
        // game/actors/C_actor.cpp:717-763 (C_actor::PlayStep):
        // smoothly interpolate position linearly and rotation via shortest-arc SLERP.
        let scaled = recording.scaled_time as i32;
        let (pos, rot) = if scaled <= cur_time || no_blend {
            (cur_pos, cur_rot)
        } else if let Some((next_time, next_pos, next_rot)) = next_decoded {
            if scaled <= next_time && next_time > cur_time {
                let f =
                    ((scaled - cur_time) as f32 / (next_time - cur_time) as f32).clamp(0.0, 1.0);
                (
                    lerp_vec3(cur_pos, next_pos, f),
                    slerp_squat(cur_rot, next_rot, f),
                )
            } else {
                (next_pos, next_rot)
            }
        } else {
            (cur_pos, cur_rot)
        };

        self.save_recorded_frame(actor, frame_key);
        let _ = self.arena.set_frame_position(frame_key, pos);
        let _ = self.arena.graph.assign_rotation(frame_key, rot);
        let _ = self.arena.set_frame_on(frame_key, 1);
        let _ = self.arena.update_frame(frame_key);
        self.update_frame_sector(frame_key);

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

    fn find_morph_target_frame(&self, raw_name: &str) -> Option<FrameKey> {
        let name = raw_name.trim();
        if name.is_empty() || name.eq_ignore_ascii_case("<none>") {
            return None;
        }
        let candidate = self
            .find_actor_by_frame_name(name)
            .and_then(|id| self.binding(id).and_then(|b| b.frame_key))
            .or_else(|| {
                let scene_key = self.scene_key?;
                self.arena
                    .scene_find_frame(
                        scene_key,
                        Some(name.as_bytes()),
                        ENUMF_ALL,
                        MAX_LOOKUP_VISITS,
                    )
                    .ok()
                    .flatten()
            })?;
        if self.arena.morph_level_count(candidate).is_ok() {
            return Some(candidate);
        }
        // If `name` named an actor/model root, locate its morphable face child (preferring "base").
        let descendants = collect_descendant_frames(self.arena, candidate);
        if let Some(&base_fk) = descendants.iter().find(|&&fk| {
            self.arena.morph_level_count(fk).is_ok()
                && decode_arena_frame_name(self.arena, fk).is_some_and(|n| {
                    n.rsplit('.')
                        .next()
                        .unwrap_or(&n)
                        .eq_ignore_ascii_case("base")
                })
        }) {
            return Some(base_fk);
        }
        descendants
            .into_iter()
            .find(|&fk| self.arena.morph_level_count(fk).is_ok())
    }

    fn save_morph_weights_once(&mut self, frame: FrameKey) {
        if self.host.saved_morph_weights.contains_key(&frame.0) {
            return;
        }
        let (Ok(region_count), Ok(level_count)) = (
            self.arena.morph_region_count(frame),
            self.arena.morph_level_count(frame),
        ) else {
            return;
        };
        let mut weights = Vec::with_capacity(region_count.saturating_mul(level_count));
        for region in 0..region_count {
            for level in 0..level_count {
                let w = self
                    .arena
                    .morph_weight(frame, region as i32, level as i32)
                    .unwrap_or(0.0);
                weights.push(w);
            }
        }
        self.host.saved_morph_weights.insert(
            frame.0,
            SavedMorphWeights {
                region_count,
                level_count,
                weights,
            },
        );
    }

    fn apply_morph_weights(
        &mut self,
        frame: FrameKey,
        levels: [[u8; 2]; 2],
        elapsed: u32,
        duration: u32,
    ) {
        let (Ok(region_count), Ok(level_count)) = (
            self.arena.morph_region_count(frame),
            self.arena.morph_level_count(frame),
        ) else {
            return;
        };
        let active_regions = region_count.min(2);
        let clear_levels = level_count.min(DABING_MORPH_LEVELS);
        for region in 0..active_regions {
            for level in 0..clear_levels {
                let _ = self
                    .arena
                    .set_morph_weight(frame, region as i32, level as i32, 0.0);
            }
        }
        let finished = duration == 0 || elapsed >= duration;
        let factor = if finished {
            1.0_f32
        } else {
            (elapsed as f32 / duration as f32).clamp(0.0, 1.0)
        };
        for (region, pair) in levels.iter().enumerate().take(active_regions) {
            let from_level = usize::from(pair[0]);
            let to_level = usize::from(pair[1]);
            if finished || from_level == to_level {
                if to_level < level_count {
                    let _ = self
                        .arena
                        .set_morph_weight(frame, region as i32, to_level as i32, 1.0);
                }
            } else {
                if from_level < level_count {
                    let _ = self.arena.set_morph_weight(
                        frame,
                        region as i32,
                        from_level as i32,
                        1.0 - factor,
                    );
                }
                if to_level < level_count {
                    let _ =
                        self.arena
                            .set_morph_weight(frame, region as i32, to_level as i32, factor);
                }
            }
        }
    }

    fn restore_saved_morph_weights(&mut self) {
        let saved = std::mem::take(&mut self.host.saved_morph_weights);
        self.host.active_morphs.clear();
        for (raw_frame, snapshot) in saved {
            let frame = FrameKey(raw_frame);
            if self.arena.frame(frame).is_err() || self.arena.morph_level_count(frame).is_err() {
                continue;
            }
            for region in 0..snapshot.region_count {
                for level in 0..snapshot.level_count {
                    let idx = region * snapshot.level_count + level;
                    if let Some(&w) = snapshot.weights.get(idx) {
                        let _ = self
                            .arena
                            .set_morph_weight(frame, region as i32, level as i32, w);
                    }
                }
            }
        }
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
        scaled_time: u32,
        _rec_time: i32,
        rec_type: i32,
        _rec_offset: usize,
        bytes: &[u8],
    ) {
        self.tick_scaled_time = Some(scaled_time);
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

        if rec_type == CAR_REC_TYPE_PART
            && self
                .binding(actor)
                .is_some_and(|b| b.actor_type == ACTOR_CAR)
        {
            self.apply_car_part_dropout(actor, bytes);
        }

        let Some((pos, quat)) = decode_record_transform(bytes) else {
            return;
        };

        self.save_recorded_frame(actor, frame_key);

        let _ = self.arena.set_frame_position(frame_key, pos);
        let _ = self.arena.graph.assign_rotation(frame_key, quat);
        let _ = self.arena.set_frame_on(frame_key, 1);
        let _ = self.arena.update_frame(frame_key);
        self.update_frame_sector(frame_key);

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
                self.save_recorded_frame(actor, frame_key);
                let _ = self.arena.update_frame(frame_key);
                self.update_frame_sector(frame_key);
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
        self.restore_saved_morph_weights();
        self.host.active_gaze_targets.clear();
        self.host.dropped_car_parts.clear();
        self.host.active_overlay_texture = None;
        self.host.overlay_opaque = false;
        self.host.last_scaled_time = None;
        self.host.last_time_speed = 1.0;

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
                        arena.camera_update(cam_key)?;
                        // mafia-re game/mission/C_recorder.cpp:632 (`SetFrameSector(cam)`):
                        // re-parent camera frame into the sector containing the cut position so
                        // portal/sector culling renders the new room/exterior immediately.
                        let world_pos = arena.frame_world_position(cam_key.frame()).unwrap_or(pos);
                        let prev_sector = arena.get_sector(cam_key.frame()).ok().flatten();
                        let _ = arena.set_frame_sector_pos(scene_key, cam_key.frame(), world_pos);
                        if arena.get_sector(cam_key.frame()).ok().flatten() != prev_sector {
                            arena.camera_update(cam_key)?;
                        }
                        Ok(())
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
        self.host.overlay_opaque = self.host.active_overlay_texture.is_some() && opaque;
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
        let trimmed = frame_name.trim();
        if trimmed.is_empty() {
            return;
        }
        let frame_key = self
            .find_actor_by_frame_name(trimmed)
            .and_then(|actor_id| self.binding(actor_id).and_then(|b| b.frame_key))
            .or_else(|| {
                let scene_key = self.scene_key?;
                self.arena
                    .scene_find_frame(
                        scene_key,
                        Some(trimmed.as_bytes()),
                        ENUMF_ALL,
                        MAX_LOOKUP_VISITS,
                    )
                    .ok()
                    .flatten()
            });
        let world_pos = if let Some(fk) = frame_key.filter(|&fk| self.arena.frame(fk).is_ok()) {
            self.host.save_frame_once(self.arena, fk);
            let _ = self.arena.set_frame_on(fk, u32::from(on));
            self.arena
                .frame_world_position(fk)
                .ok()
                .filter(|p| vec3_is_finite(*p))
                .or_else(|| {
                    self.arena
                        .state(fk)
                        .ok()
                        .map(|st| {
                            [
                                st.local.elements[12],
                                st.local.elements[13],
                                st.local.elements[14],
                            ]
                        })
                        .filter(|p| vec3_is_finite(*p))
                })
        } else {
            None
        };
        self.host.pending_sound_events.push(CutsceneSoundTrigger {
            frame_name: trimmed.to_string(),
            enabled: on,
            world_pos,
        });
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

    fn dabing_cutscene_morph(&mut self, item: &CutsceneMorphItem, scaled_time: u32) {
        self.tick_scaled_time = Some(scaled_time);
        let Some(frame) = self.find_morph_target_frame(&item.frame_name_str()) else {
            return;
        };
        self.save_morph_weights_once(frame);
        let duration = u32::try_from(item.duration).unwrap_or(0);
        let elapsed = scaled_time.saturating_sub(item.time);
        self.apply_morph_weights(frame, item.level, elapsed, duration);

        self.host.active_morphs.retain(|m| m.frame != frame);
        if duration > 0 && elapsed < duration {
            self.host.active_morphs.push(ActiveCutsceneMorph {
                frame,
                start_time: item.time,
                duration,
                elapsed,
                levels: item.level,
                born_this_tick: true,
            });
        }
    }

    fn dabing_update_frames(&mut self) {
        let raw_dt_ms = self.tick_dt_ms.unwrap_or(self.host.last_tick_dt_ms);
        let observed_scaled = self.tick_scaled_time;
        let speed = if self.host.last_time_speed.is_finite() {
            self.host.last_time_speed.clamp(0.05, 8.0)
        } else {
            1.0
        };
        let fallback_scaled_dt = ((raw_dt_ms as f32) * speed).round().max(0.0) as u32;
        let scaled_dt_ms = match observed_scaled {
            Some(st) => {
                let prev = self.host.last_scaled_time.replace(st);
                match prev {
                    Some(prev_st) => st.saturating_sub(prev_st),
                    None => {
                        if st <= raw_dt_ms.saturating_mul(8) {
                            st
                        } else {
                            fallback_scaled_dt
                        }
                    }
                }
            }
            None => {
                if let Some(prev_st) = self.host.last_scaled_time {
                    self.host.last_scaled_time = Some(prev_st.saturating_add(fallback_scaled_dt));
                }
                fallback_scaled_dt
            }
        };

        if !self.host.active_morphs.is_empty() {
            let mut active = std::mem::take(&mut self.host.active_morphs);
            active.retain_mut(|morph| {
                if morph.born_this_tick {
                    morph.born_this_tick = false;
                    return morph.elapsed < morph.duration;
                }
                morph.elapsed = if let Some(st) = observed_scaled {
                    st.saturating_sub(morph.start_time)
                } else {
                    morph.elapsed.saturating_add(scaled_dt_ms)
                };
                self.apply_morph_weights(morph.frame, morph.levels, morph.elapsed, morph.duration);
                morph.elapsed < morph.duration
            });
            self.host.active_morphs = active;
        }

        self.update_gaze_targets(scaled_dt_ms);
    }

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
    use crate::derived_scene_actors::{
        ACTOR_AIRPLANE as DERIVED_ACTOR_AIRPLANE, ACTOR_BOTTLE as DERIVED_ACTOR_BOTTLE,
        ACTOR_DOG as DERIVED_ACTOR_DOG, ACTOR_DYN_OBJECT as DERIVED_ACTOR_DYN_OBJECT,
        ACTOR_IRENKA as DERIVED_ACTOR_IRENKA, ACTOR_PUBLIC_PHYSICS as DERIVED_ACTOR_PUBLIC_PHYSICS,
        ACTOR_SCATTER as DERIVED_ACTOR_SCATTER, ACTOR_SEAGULL as DERIVED_ACTOR_SEAGULL,
        ACTOR_TURNOUT as DERIVED_ACTOR_TURNOUT, ACTOR_WAGON as DERIVED_ACTOR_WAGON,
    };
    match vtable {
        ActorVtable::Player => ACTOR_PLAYER,
        ActorVtable::Human => ACTOR_HUMAN,
        ActorVtable::Car | ActorVtable::CarEx | ActorVtable::TrafficCar => ACTOR_CAR,
        ActorVtable::Door => ACTOR_DOOR,
        ActorVtable::BoxNew => ACTOR_DYN_OBJECT,
        ActorVtable::DynObject => DERIVED_ACTOR_DYN_OBJECT as i32,
        ActorVtable::Bottle => DERIVED_ACTOR_BOTTLE as i32,
        ActorVtable::Dog => DERIVED_ACTOR_DOG as i32,
        ActorVtable::Airplane => DERIVED_ACTOR_AIRPLANE as i32,
        ActorVtable::Seagull => DERIVED_ACTOR_SEAGULL as i32,
        ActorVtable::Turnout => DERIVED_ACTOR_TURNOUT as i32,
        ActorVtable::Scatter => DERIVED_ACTOR_SCATTER as i32,
        ActorVtable::Wagon => DERIVED_ACTOR_WAGON as i32,
        ActorVtable::Irenka => DERIVED_ACTOR_IRENKA as i32,
        ActorVtable::PublicPhysics => DERIVED_ACTOR_PUBLIC_PHYSICS as i32,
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

fn lerp_vec3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let inv = 1.0 - t;
    [
        a[0] * inv + b[0] * t,
        a[1] * inv + b[1] * t,
        a[2] * inv + b[2] * t,
    ]
}

/// Shortest-arc spherical linear interpolation between two WXYZ quaternions.
fn slerp_squat(a: SQuat, b: SQuat, t: f32) -> SQuat {
    let t = if t.is_finite() {
        f64::from(t.clamp(0.0, 1.0))
    } else {
        0.0
    };
    let qa = normalize_squat(a.wxyz).unwrap_or(SQuat {
        wxyz: [1.0, 0.0, 0.0, 0.0],
    });
    let qb = normalize_squat(b.wxyz).unwrap_or(qa);
    let a = qa.wxyz.map(f64::from);
    let mut b = qb.wxyz.map(f64::from);
    let mut dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    if dot < 0.0 {
        dot = -dot;
        for c in &mut b {
            *c = -*c;
        }
    }
    let dot = dot.clamp(-1.0, 1.0);
    let (s0, s1) = if 1.0 - dot > 1.0e-6 {
        let omega = dot.acos();
        let sinom = omega.sin();
        if sinom.abs() > 1.0e-8 && sinom.is_finite() {
            (((1.0 - t) * omega).sin() / sinom, (t * omega).sin() / sinom)
        } else {
            (1.0 - t, t)
        }
    } else {
        (1.0 - t, t)
    };
    let raw = [
        (s0 * a[0] + s1 * b[0]) as f32,
        (s0 * a[1] + s1 * b[1]) as f32,
        (s0 * a[2] + s1 * b[2]) as f32,
        (s0 * a[3] + s1 * b[3]) as f32,
    ];
    normalize_squat(raw).unwrap_or(qa)
}

fn read_record_slice(records: &CutsceneRecords, offset: usize) -> Option<(i32, i32, &[u8])> {
    let tail = records.block_data.get(offset..)?;
    let time = read_i32_le(tail, 0)?;
    let kind = read_i32_le(tail, 4)?;
    let size = usize::try_from(*records.record_sizes.get(kind as usize)?).ok()?;
    let bytes = tail.get(..size)?;
    Some((time, kind, bytes))
}

fn decode_record_transform(bytes: &[u8]) -> Option<([f32; 3], SQuat)> {
    if bytes.len() < ACTOR_RECORD_TRANSFORM_BYTES {
        return None;
    }
    let pos = read_vec3_le(bytes, 0x08)?;
    if !vec3_is_finite(pos) || pos.iter().any(|c| c.abs() > 1.0e7) {
        return None;
    }
    let rot_wxyz = read_quat_wxyz_le(bytes, 0x14)?;
    let quat = normalize_squat(rot_wxyz)?;
    Some((pos, quat))
}

fn collect_descendant_frames(arena: &ModelArena, root: FrameKey) -> Vec<FrameKey> {
    let mut visited = BTreeSet::new();
    let mut out = Vec::new();
    let mut stack = Vec::new();
    if let Ok(links) = arena.links(root) {
        if let Some(child) = links.child {
            stack.push(child);
        }
    }
    while let Some(fk) = stack.pop() {
        if !visited.insert(fk.0) {
            continue;
        }
        out.push(fk);
        if let Ok(links) = arena.links(fk) {
            if let Some(next) = links.next {
                stack.push(next);
            }
            if let Some(child) = links.child {
                stack.push(child);
            }
        }
    }
    out
}

fn frame_pos_relative_to_root(arena: &ModelArena, frame: FrameKey, root: FrameKey) -> [f32; 3] {
    let Ok(st) = arena.state(frame) else {
        return [0.0; 3];
    };
    let mut pos = [
        st.local.elements[12],
        st.local.elements[13],
        st.local.elements[14],
    ];
    let mut cursor = arena.links(frame).ok().and_then(|l| l.parent);
    let mut guard = 0usize;
    while let Some(parent) = cursor {
        if parent == root || guard >= 64 {
            break;
        }
        guard += 1;
        if let Ok(pst) = arena.state(parent) {
            pos = pst.local.transform_point(pos);
        }
        cursor = arena.links(parent).ok().and_then(|l| l.parent);
    }
    sanitize_vec3(pos, [0.0; 3])
}

fn decode_car_zone_pos_24(code: u32, bbox_min: [f32; 3], bbox_size: [f32; 3]) -> [f32; 3] {
    // mafia-re game/vehicles/C_Vehicle.cpp:4479-4494 (`DecodePos(24, code)`).
    let z = ((code & 0xff) as f32 / 255.0) * bbox_size[2] + bbox_min[2];
    let y = (((code >> 8) & 0xff) as f32 / 255.0) * bbox_size[1] + bbox_min[1];
    let x = (((code >> 16) & 0xff) as f32 / 255.0) * bbox_size[0] + bbox_min[0];
    [x, y, z]
}

fn find_car_dropout_part_frame(
    arena: &ModelArena,
    car_root: FrameKey,
    kind: u32,
    index: u32,
) -> Option<FrameKey> {
    let descendants = collect_descendant_frames(arena, car_root);
    if descendants.is_empty() {
        return None;
    }

    if kind == DROPOUT_WHEEL {
        let axle = index / 2;
        let side = if index.is_multiple_of(2) { 'l' } else { 'r' };
        let wh_name = format!("wh{side}{axle}");
        let wheel_name_a = format!("wheel{index}");
        let wheel_name_b = format!("wheel_{index}");
        for &fk in &descendants {
            let Some(name) = decode_arena_frame_name(arena, fk) else {
                continue;
            };
            let suffix = name.rsplit('.').next().unwrap_or(&name);
            if suffix.eq_ignore_ascii_case(&wh_name)
                || suffix.eq_ignore_ascii_case(&wheel_name_a)
                || suffix.eq_ignore_ascii_case(&wheel_name_b)
            {
                return Some(fk);
            }
        }
        // Fallback: sort WHL/WHR wheels in Mafia's canonical (axle, side) order.
        let mut wheels: Vec<((u32, u8, u32), FrameKey)> = Vec::new();
        for &fk in &descendants {
            let Some(name) = decode_arena_frame_name(arena, fk) else {
                continue;
            };
            let suffix = name
                .rsplit('.')
                .next()
                .unwrap_or(&name)
                .to_ascii_lowercase();
            if let Some(rest) = suffix.strip_prefix("whl") {
                if let Ok(a) = rest.parse::<u32>() {
                    wheels.push(((a, 0, fk.0), fk));
                }
            } else if let Some(rest) = suffix.strip_prefix("whr") {
                if let Ok(a) = rest.parse::<u32>() {
                    wheels.push(((a, 1, fk.0), fk));
                }
            }
        }
        wheels.sort_by_key(|&(k, _)| k);
        return wheels.get(index as usize).map(|&(_, fk)| fk);
    }

    let (deform_prop, name_tokens): (&str, &[&str]) = match kind {
        DROPOUT_BUMPER => ("DEFORM BUMPER", &["bumper", "naraznik"]),
        DROPOUT_LIGHT => ("DEFORM LIGHT", &["light", "lamp", "svetlo"]),
        DROPOUT_SPZ => ("DEFORM SPZ", &["spz", "plate"]),
        DROPOUT_MIRROR => ("DEFORM MIRROR", &["mirror", "zrcatko"]),
        DROPOUT_WING => ("DEFORM WING", &["wing", "fender", "blatnik"]),
        DROPOUT_DOOR => ("DEFORM DOOR", &["door", "dvere"]),
        _ => return None,
    };

    let visible_descendants: Vec<FrameKey> = descendants
        .iter()
        .copied()
        .filter(|&fk| arena.graph.frame_is_on(fk).unwrap_or(true))
        .collect();

    let mut candidates: Vec<FrameKey> = visible_descendants
        .iter()
        .copied()
        .filter(|&fk| {
            arena
                .frame_property_or_empty(fk)
                .ok()
                .map(|bytes| String::from_utf8_lossy(bytes).to_ascii_uppercase())
                .is_some_and(|prop| prop.contains(deform_prop))
        })
        .collect();

    if candidates.is_empty() {
        candidates = visible_descendants
            .iter()
            .copied()
            .filter(|&fk| {
                decode_arena_frame_name(arena, fk).is_some_and(|name| {
                    let suffix = name
                        .rsplit('.')
                        .next()
                        .unwrap_or(&name)
                        .to_ascii_lowercase();
                    name_tokens.iter().any(|tok| suffix.contains(tok))
                })
            })
            .collect();
    }

    if candidates.is_empty() {
        return None;
    }
    if candidates.len() == 1 {
        return Some(candidates[0]);
    }

    // 24-bit CodeZonePos carries non-zero X/Y bytes in bits 8..24; small indices select directly.
    if (index >> 8) == 0 {
        return candidates
            .get(index as usize)
            .copied()
            .or_else(|| candidates.first().copied());
    }

    let mut bbox_min = [f32::INFINITY; 3];
    let mut bbox_max = [f32::NEG_INFINITY; 3];
    for &fk in &descendants {
        let p = frame_pos_relative_to_root(arena, fk, car_root);
        for axis in 0..3 {
            bbox_min[axis] = bbox_min[axis].min(p[axis]);
            bbox_max[axis] = bbox_max[axis].max(p[axis]);
        }
    }
    let bbox_size = [
        (bbox_max[0] - bbox_min[0]).max(1.0e-3),
        (bbox_max[1] - bbox_min[1]).max(1.0e-3),
        (bbox_max[2] - bbox_min[2]).max(1.0e-3),
    ];
    let target = decode_car_zone_pos_24(index, bbox_min, bbox_size);

    candidates.into_iter().min_by(|&a, &b| {
        let pa = frame_pos_relative_to_root(arena, a, car_root);
        let pb = frame_pos_relative_to_root(arena, b, car_root);
        let da =
            (pa[0] - target[0]).powi(2) + (pa[1] - target[1]).powi(2) + (pa[2] - target[2]).powi(2);
        let db =
            (pb[0] - target[0]).powi(2) + (pb[1] - target[1]).powi(2) + (pb[2] - target[2]).powi(2);
        da.total_cmp(&db).then_with(|| a.0.cmp(&b.0))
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

    type DummySpec<'a> = (&'a [u8], u16, [f32; 3], &'a [u8]);

    fn four_ds_dummies(entries: &[DummySpec<'_>]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"4DS\0");
        out.extend_from_slice(&29u16.to_le_bytes());
        out.extend_from_slice(&0u64.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // materials
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes()); // frames
        for &(name, parent, pos, prop) in entries {
            out.push(6); // FrameType::Dummy
            out.extend_from_slice(&parent.to_le_bytes());
            for &c in &pos {
                out.extend_from_slice(&c.to_le_bytes());
            }
            for &c in &[1.0_f32, 1.0, 1.0] {
                out.extend_from_slice(&c.to_le_bytes());
            }
            for &c in &[1.0_f32, 0.0, 0.0, 0.0] {
                out.extend_from_slice(&c.to_le_bytes());
            }
            out.push(1); // culling / logic flags (FRMFLAGS_ON = 1)
            out.push(name.len() as u8);
            out.extend_from_slice(name);
            out.push(prop.len() as u8);
            out.extend_from_slice(prop);
            for &c in &[-1.0_f32, -1.0, -1.0, 1.0, 1.0, 1.0] {
                out.extend_from_slice(&c.to_le_bytes());
            }
        }
        out.push(0); // use_5ds
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn build_custom_rep(
        actor_frame_name: &str,
        actor_type: i32,
        record_sizes: [i32; 4],
        last_key_time: i32,
        actor_block_payload: &[u8],
        overlay_keys: &[Vec<u8>],
        sound_events: &[Vec<u8>],
        dabing_items: &[Vec<u8>],
        morph_items: &[Vec<u8>],
    ) -> Vec<u8> {
        let mut anim_names = Vec::new();
        anim_names.extend_from_slice(&0i32.to_le_bytes());
        anim_names.extend_from_slice(&0x100i32.to_le_bytes());

        let mut actor_block = vec![0u8; RECORDS_BLOCK_HEADER];
        actor_block.extend_from_slice(actor_block_payload);

        let mut actor_desc = vec![0u8; FILE_ACTOR_SIZE];
        write_fixed(&mut actor_desc[0x00..0x24], actor_frame_name);
        write_fixed(&mut actor_desc[0x24..0x48], "act0");
        for (i, &sz) in record_sizes.iter().enumerate() {
            let off = 0x48 + i * 4;
            actor_desc[off..off + 4].copy_from_slice(&sz.to_le_bytes());
        }
        actor_desc[0x58..0x5c].copy_from_slice(&0i32.to_le_bytes());
        actor_desc[0x5c..0x60].copy_from_slice(&last_key_time.to_le_bytes());
        actor_desc[0x60..0x64].copy_from_slice(&actor_type.to_le_bytes());
        actor_desc[0x64..0x68].copy_from_slice(&(actor_block.len() as u32).to_le_bytes());
        actor_desc[0x68..0x6c].copy_from_slice(&0u32.to_le_bytes());

        let mut cam_keys = vec![0u8; 3 * CAMERA_KEY_SIZE];
        for (idx, (t, fov)) in [
            (0u32, 60.0_f32),
            (500u32, 60.0_f32),
            (1000u32, CUTSCENE_END_FOV),
        ]
        .into_iter()
        .enumerate()
        {
            let k = &mut cam_keys[idx * CAMERA_KEY_SIZE..(idx + 1) * CAMERA_KEY_SIZE];
            k[0x00..0x04].copy_from_slice(&t.to_le_bytes());
            k[0x04..0x08].copy_from_slice(&t.to_le_bytes());
            k[0x08..0x0c].copy_from_slice(&CUTKEYF_UNKNOWN_1.to_le_bytes());
            k[0x0c..0x10].copy_from_slice(&0.0_f32.to_le_bytes());
            k[0x10..0x14].copy_from_slice(&2.0_f32.to_le_bytes());
            k[0x14..0x18].copy_from_slice(&0.0_f32.to_le_bytes());
            k[0x34..0x38].copy_from_slice(&fov.to_le_bytes());
        }

        let mut target_keys = vec![0u8; TARGET_KEY_SIZE];
        target_keys[0x08..0x0c].copy_from_slice(&CUTKEYF_UNKNOWN_1.to_le_bytes());
        target_keys[0x10..0x14].copy_from_slice(&2.0_f32.to_le_bytes());
        target_keys[0x14..0x18].copy_from_slice(&10.0_f32.to_le_bytes());

        let overlay_bytes: usize = overlay_keys.iter().map(Vec::len).sum();
        let sound_bytes: usize = sound_events.iter().map(Vec::len).sum();
        let mut lists = Vec::new();
        lists.extend_from_slice(&0u32.to_le_bytes()); // speed
        lists.extend_from_slice(&(overlay_bytes as u32).to_le_bytes());
        lists.extend_from_slice(&0u32.to_le_bytes()); // programs
        lists.extend_from_slice(&(sound_bytes as u32).to_le_bytes());
        for k in overlay_keys {
            lists.extend_from_slice(k);
        }
        for s in sound_events {
            lists.extend_from_slice(s);
        }

        let mut tracks = vec![0u8; TRACKS_HEAD_SIZE];
        tracks[0..4].copy_from_slice(&(dabing_items.len() as u32).to_le_bytes());
        tracks[4..8].copy_from_slice(&0u32.to_le_bytes());
        tracks[8..12].copy_from_slice(&(morph_items.len() as u32).to_le_bytes());
        for d in dabing_items {
            tracks.extend_from_slice(d);
        }
        for m in morph_items {
            tracks.extend_from_slice(m);
        }

        let mut header = vec![0u8; FILE_HEADER_SIZE];
        header[0x00..0x04].copy_from_slice(&CUTSCENE_FILE_MAGIC.to_le_bytes());
        header[0x04..0x08].copy_from_slice(&(anim_names.len() as i32).to_le_bytes());
        header[0x08..0x0c].copy_from_slice(&(actor_block.len() as u32).to_le_bytes());
        header[0x0c..0x10].copy_from_slice(&1u32.to_le_bytes());
        header[0x14..0x18].copy_from_slice(&3u32.to_le_bytes());
        header[0x18..0x1c].copy_from_slice(&1u32.to_le_bytes());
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

    #[test]
    fn car_rep_interpolates_position_slerps_rotation_and_handles_part_dropout() {
        let fixture = TestFixture::new("car-interp-dropout");
        // Parent indices in 4DS are 1-based (0 = root, 1 = frame 0 = CAR_HERO).
        let scene_4ds = four_ds_dummies(&[
            (b"CAR_HERO", 0, [0.0, 0.0, 0.0], b""),
            (b"CAR_HERO.WHL0", 1, [-0.8, 0.3, 1.4], b""),
            (b"CAR_HERO.WHR0", 1, [0.8, 0.3, 1.4], b""),
            (b"CAR_HERO.BUMPER_F", 1, [0.0, 0.4, 2.1], b"DEFORM BUMPER"),
        ]);
        fixture.write("missions/intro/scene.4ds", &scene_4ds);
        fixture.write("missions/intro/scene2.bin", &empty_scene2());

        let make_car_key = |time: i32, kind: i32, pos: [f32; 3], rot: [f32; 4], part: u32| {
            let size = if kind == CAR_REC_TYPE_PART {
                0x38
            } else {
                0x2c
            };
            let mut rec = vec![0u8; size];
            rec[0x00..0x04].copy_from_slice(&time.to_le_bytes());
            rec[0x04..0x08].copy_from_slice(&kind.to_le_bytes());
            for (i, &c) in pos.iter().enumerate() {
                rec[0x08 + i * 4..0x0c + i * 4].copy_from_slice(&c.to_le_bytes());
            }
            for (i, &c) in rot.iter().enumerate() {
                rec[0x14 + i * 4..0x18 + i * 4].copy_from_slice(&c.to_le_bytes());
            }
            if kind == CAR_REC_TYPE_PART {
                rec[0x2c..0x30].copy_from_slice(&part.to_le_bytes());
            }
            rec
        };

        // Antipodal quaternion for 90 deg yaw around +Y to test shortest-arc SLERP.
        let half_90 = std::f32::consts::FRAC_PI_4;
        let q90_antipodal = [-half_90.cos(), 0.0, -half_90.sin(), 0.0];
        let mut payload = Vec::new();
        payload.extend_from_slice(&make_car_key(
            0,
            1,
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0, 0.0],
            0,
        ));
        payload.extend_from_slice(&make_car_key(
            100,
            CAR_REC_TYPE_PART,
            [20.0, 4.0, -10.0],
            q90_antipodal,
            DROPOUT_WHEEL | (0 << CAR_PART_INDEX_SHIFT),
        ));
        payload.extend_from_slice(&make_car_key(
            200,
            CAR_REC_TYPE_PART,
            [40.0, 4.0, -10.0],
            q90_antipodal,
            DROPOUT_BUMPER | (0 << CAR_PART_INDEX_SHIFT),
        ));

        let rep = build_custom_rep(
            "CAR_HERO",
            ACTOR_CAR,
            [8, 0x2c, 0x38, 0x38],
            200,
            &payload,
            &[],
            &[],
            &[],
            &[],
        );
        fixture.write("records/car_chase.rep", &rep);

        let mut session = open_intro_session(&fixture);
        let scene_key = session.scene().unwrap().expect("scene must exist");
        let find_fk = |session: &MissionLoadSession, name: &[u8]| {
            session
                .arena()
                .scene_find_frame(scene_key, Some(name), ENUMF_ALL, MAX_LOOKUP_VISITS)
                .unwrap()
                .unwrap_or_else(|| panic!("missing frame {}", String::from_utf8_lossy(name)))
        };
        let car_fk = find_fk(&session, b"CAR_HERO");
        let whl0_fk = find_fk(&session, b"CAR_HERO.WHL0");
        let whr0_fk = find_fk(&session, b"CAR_HERO.WHR0");
        let bumper_fk = find_fk(&session, b"CAR_HERO.BUMPER_F");

        assert!(session.try_start_rep_cutscene("records/car_chase.rep"));

        // Tick to exact midpoint t = 50 ms: verify smooth linear pos lerp + shortest-arc SLERP.
        session.drain_and_tick_cutscene_host(50).unwrap();
        let st_mid = session.arena().state(car_fk).unwrap();
        let pos_mid = [
            st_mid.local.elements[12],
            st_mid.local.elements[13],
            st_mid.local.elements[14],
        ];
        assert!(
            (pos_mid[0] - 10.0).abs() < 1e-3
                && (pos_mid[1] - 2.0).abs() < 1e-3
                && (pos_mid[2] + 5.0).abs() < 1e-3,
            "expected midpoint pos [10, 2, -5], got {:?}",
            pos_mid
        );
        let half_45 = std::f32::consts::FRAC_PI_8;
        let expected_mid_q = [half_45.cos(), 0.0, half_45.sin(), 0.0];
        let dot = (st_mid.rotation.wxyz[0] * expected_mid_q[0]
            + st_mid.rotation.wxyz[1] * expected_mid_q[1]
            + st_mid.rotation.wxyz[2] * expected_mid_q[2]
            + st_mid.rotation.wxyz[3] * expected_mid_q[3])
            .abs();
        assert!(
            dot > 0.9999,
            "expected shortest-arc 45 deg yaw SLERP midpoint {:?}, got {:?}",
            expected_mid_q,
            st_mid.rotation.wxyz
        );
        assert!(
            session.arena().graph.frame_is_on(whl0_fk).unwrap(),
            "WHL0 must remain visible before t=100 dropout key"
        );

        // Tick to t = 100 ms: WHL0 drops out and hides, WHR0 stays visible.
        session.drain_and_tick_cutscene_host(50).unwrap();
        assert!(
            !session.arena().graph.frame_is_on(whl0_fk).unwrap(),
            "CAR_REC_TYPE_PART must hide WHL0 at t=100"
        );
        assert!(
            session.arena().graph.frame_is_on(whr0_fk).unwrap(),
            "unrelated WHR0 wheel must stay visible"
        );
        assert!(
            session.arena().graph.frame_is_on(bumper_fk).unwrap(),
            "BUMPER_F must remain visible before t=200"
        );

        // Tick to t = 200 ms: BUMPER_F drops out and hides.
        session.drain_and_tick_cutscene_host(100).unwrap();
        assert!(
            !session.arena().graph.frame_is_on(bumper_fk).unwrap(),
            "CAR_REC_TYPE_PART must hide BUMPER_F at t=200"
        );

        // Zero-leak teardown restores both dropped parts cleanly.
        release_session_cutscene_host(&mut session);
        assert!(
            session.arena().graph.frame_is_on(whl0_fk).unwrap(),
            "WHL0 visibility must restore on teardown"
        );
        assert!(
            session.arena().graph.frame_is_on(bumper_fk).unwrap(),
            "BUMPER_F visibility must restore on teardown"
        );
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn cutscene_sound_events_queue_drain_clear_and_overlay_texture_accessors_work() {
        use crate::cutscene_recorder::{
            CUTSCENE_SOUND_OFF, CUTSCENE_SOUND_ON, OVERLAYF_OPAQUE, OVERLAYF_TEXTURE,
            SOUND_EVENT_SIZE,
        };

        let fixture = TestFixture::new("sound-and-overlay");
        let scene_4ds = four_ds_dummies(&[
            (b"PROP_MAIN", 0, [0.0, 0.0, 0.0], b""),
            (b"SFX_DOOR", 0, [3.0, 1.5, -4.0], b""),
        ]);
        fixture.write("missions/intro/scene.4ds", &scene_4ds);
        fixture.write("missions/intro/scene2.bin", &empty_scene2());

        let mut actor_rec = vec![0u8; ACTOR_RECORD_FULL_BYTES];
        actor_rec[0x04..0x08].copy_from_slice(&1i32.to_le_bytes());
        actor_rec[0x14..0x18].copy_from_slice(&1.0_f32.to_le_bytes());

        let mut okey = vec![0u8; OVERLAY_KEY_SIZE];
        let oflags = OVERLAYF_FULL | OVERLAYF_TEXTURE | OVERLAYF_OPAQUE | 10u32;
        okey[0x00..0x04].copy_from_slice(&oflags.to_le_bytes());
        okey[0x0c..0x10].copy_from_slice(&0x00ff_ffffu32.to_le_bytes());
        write_fixed(&mut okey[0x10..0x20], "newspaper.tga");

        let make_sound = |time: u32, mode: i32, name: &str| {
            let mut row = vec![0u8; SOUND_EVENT_SIZE];
            row[0x00..0x04].copy_from_slice(&time.to_le_bytes());
            row[0x04..0x08].copy_from_slice(&mode.to_le_bytes());
            write_fixed(&mut row[0x08..0x28], name);
            row
        };
        let sounds = vec![
            make_sound(0, CUTSCENE_SOUND_ON, "SFX_DOOR"),
            make_sound(10, CUTSCENE_SOUND_ON, "ambient_distant"),
            make_sound(40, CUTSCENE_SOUND_OFF, "SFX_DOOR"),
        ];

        let rep = build_custom_rep(
            "PROP_MAIN",
            ACTOR_ACTOR,
            [8, ACTOR_RECORD_FULL_BYTES as i32, 0, 0],
            200,
            &actor_rec,
            &[okey],
            &sounds,
            &[],
            &[],
        );
        fixture.write("records/sfx_test.rep", &rep);

        let mut session = open_intro_session(&fixture);
        assert!(session.try_start_rep_cutscene("records/sfx_test.rep"));

        // Tick 25 ms -> first two sound triggers fire + textured opaque overlay activates.
        session.drain_and_tick_cutscene_host(25).unwrap();
        let ch = &mut session.gameplay_tick_state_mut().cutscene_host;
        assert_eq!(ch.active_overlay_texture_name(), Some("newspaper.tga"));
        assert!(ch.overlay_is_opaque());

        let events = ch.take_pending_sound_events();
        assert_eq!(events.len(), 2);
        assert_eq!(
            events[0],
            CutsceneSoundTrigger {
                frame_name: "SFX_DOOR".to_string(),
                enabled: true,
                world_pos: Some([3.0, 1.5, -4.0]),
            }
        );
        assert_eq!(
            events[1],
            CutsceneSoundTrigger {
                frame_name: "ambient_distant".to_string(),
                enabled: true,
                world_pos: None,
            }
        );
        assert!(
            ch.take_pending_sound_events().is_empty(),
            "take_pending_sound_events must drain queue"
        );

        // Tick 30 ms -> t=55 ms fires SFX_DOOR OFF trigger; unload must clear undrained events.
        session.drain_and_tick_cutscene_host(30).unwrap();
        assert_eq!(
            session
                .gameplay_tick_state()
                .cutscene_host
                .pending_sound_events
                .len(),
            1
        );
        release_session_cutscene_host(&mut session);
        assert!(session
            .gameplay_tick_state()
            .cutscene_host
            .pending_sound_events
            .is_empty());
        assert_eq!(
            session
                .gameplay_tick_state()
                .cutscene_host
                .active_overlay_texture_name(),
            None
        );
        assert!(!session
            .gameplay_tick_state()
            .cutscene_host
            .overlay_is_opaque());

        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn cutscene_morph_weights_and_gaze_targets_apply_and_restore_cleanly() {
        use crate::cutscene_recorder::MORPH_ITEM_SIZE;
        use lhr_assets::{
            FaceGroup, Frame as AssetFrame, Lod, Material, Model as AssetModel, MorphChannelRecord,
            MorphDefinition, MorphLodRecord, MorphRecord, MorphSampleRecord, Vertex,
        };
        use std::sync::Arc;

        let fixture = TestFixture::new("morph-and-gaze");
        let scene_4ds = four_ds_dummies(&[
            (b"STAGE_PROP", 0, [0.0, 0.0, 0.0], b""),
            (b"PAULIE_TARGET", 0, [6.0, 1.5, 6.0], b""),
        ]);
        fixture.write("missions/intro/scene.4ds", &scene_4ds);
        fixture.write("missions/intro/scene2.bin", &empty_scene2());

        let mut actor_rec = vec![0u8; ACTOR_RECORD_FULL_BYTES];
        actor_rec[0x04..0x08].copy_from_slice(&1i32.to_le_bytes());
        actor_rec[0x14..0x18].copy_from_slice(&1.0_f32.to_le_bytes());

        // Dabing track: bind speaker TOMMY_HEAD on channel 0 at t=0, link both gaze targets
        // to PAULIE_TARGET at t=10, then unlink eye target (TARGET_E) at t=80 while keeping N.
        let make_dab = |time: u32, chanel: i32, speech: u32, name: &str| {
            let mut row = vec![0u8; DABING_ITEM_SIZE];
            row[0x00..0x04].copy_from_slice(&time.to_le_bytes());
            row[0x04..0x08].copy_from_slice(&chanel.to_le_bytes());
            row[0x08..0x0c].copy_from_slice(&speech.to_le_bytes());
            write_fixed(&mut row[0x0c..0x24], name);
            row
        };
        let dabing_items = vec![
            make_dab(0, 0, 1, "TOMMY_HEAD"),
            make_dab(10, 0, voices::DABING_CUTSCENE_TARGETS, "PAULIE_TARGET"),
            make_dab(80, 0, voices::DABING_CUTSCENE_TARGET_E, ""),
        ];

        // Morph track: blend TOMMY_HEAD.base region 0 (level 0 -> 1) & region 1 (level 0 -> 2)
        // over 100 ms starting at t=0.
        let mut morph_row = vec![0u8; MORPH_ITEM_SIZE];
        morph_row[0x00..0x04].copy_from_slice(&0u32.to_le_bytes());
        morph_row[0x04..0x08].copy_from_slice(&100i32.to_le_bytes());
        write_fixed(&mut morph_row[0x08..0x28], "TOMMY_HEAD");
        morph_row[0x28] = 0; // region 0 from
        morph_row[0x29] = 1; // region 0 to
        morph_row[0x2a] = 0; // region 1 from
        morph_row[0x2b] = 2; // region 1 to

        let rep = build_custom_rep(
            "STAGE_PROP",
            ACTOR_ACTOR,
            [8, ACTOR_RECORD_FULL_BYTES as i32, 0, 0],
            200,
            &actor_rec,
            &[],
            &[],
            &dabing_items,
            &[morph_row],
        );
        fixture.write("records/dialog_face.rep", &rep);

        let mut session = open_intro_session(&fixture);
        let scene_key = session.scene().unwrap().expect("scene must exist");
        let primary_sector = session
            .arena()
            .scene(scene_key)
            .unwrap()
            .sectors
            .first()
            .map(|s| s.frame())
            .unwrap_or_else(|| scene_key.root());

        // Build a real Model with a 2-region x 3-level morph face child ("base") and "neck" bone.
        let triangle = [[0.0_f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let make_channel = || MorphChannelRecord {
            vertex_count: 3,
            index_mode: Some(1),
            vertex_indices: vec![0, 1, 2],
            samples: triangle
                .iter()
                .flat_map(|&p| {
                    [
                        MorphSampleRecord {
                            position: p,
                            normal: [0.0, 0.0, -1.0],
                        },
                        MorphSampleRecord {
                            position: [p[0] + 0.2, p[1], p[2]],
                            normal: [0.0, 0.0, -1.0],
                        },
                        MorphSampleRecord {
                            position: [p[0], p[1] + 0.2, p[2]],
                            normal: [0.0, 0.0, -1.0],
                        },
                    ]
                })
                .collect(),
        };
        let base_frame = AssetFrame {
            kind: 1,
            visual: Some(5), // plain I3D_VISUAL_MORPH
            render_flags: 0,
            logic_flags: 0,
            culling: 0,
            name: "base".into(),
            name_bytes: b"base".to_vec(),
            properties: Vec::new(),
            dummy_bounds: None,
            light: None,
            joint: None,
            target: None,
            occluder: None,
            sector: None,
            skin: None,
            morph: Some(MorphRecord {
                target_count: 3,
                definition: Some(MorphDefinition {
                    channel_count: 2,
                    lods: vec![MorphLodRecord {
                        channels: vec![make_channel(), make_channel()],
                    }],
                    trailer_words: [-1.0_f32, -1.0, -0.2, 1.0, 1.0, 0.2, 0.0, 0.0, 0.0, 1.5]
                        .map(f32::to_bits),
                }),
            }),
            lensflare: None,
            mirror: None,
            parent: None,
            position: [0.0, 1.5, 0.0],
            scale: [1.0, 1.0, 1.0],
            rotation_wxyz: [1.0, 0.0, 0.0, 0.0],
            instance: None,
            lods: vec![Lod {
                distance: 0.0,
                uv_only: None,
                vertices: triangle
                    .map(|position| Vertex {
                        position,
                        normal: [0.0, 0.0, -1.0],
                        uv: [0.0, 0.0],
                    })
                    .to_vec(),
                groups: vec![FaceGroup {
                    material: 0,
                    indices: vec![0, 1, 2],
                }],
            }],
        };
        let mut neck_frame = base_frame.clone();
        neck_frame.kind = 6; // Dummy bone
        neck_frame.visual = None;
        neck_frame.name = "neck".into();
        neck_frame.name_bytes = b"neck".to_vec();
        neck_frame.lods.clear();
        neck_frame.morph = None;
        neck_frame.dummy_bounds = Some([[-0.1, -0.1, -0.1], [0.1, 0.1, 0.1]]);

        let model_source = Arc::new(AssetModel {
            frames: vec![base_frame, neck_frame],
            materials: vec![Material {
                flags: 0x1000_8000,
                ambient: [0.0; 3],
                diffuse: [1.0, 1.0, 1.0],
                texture: String::new(),
                emission: [0.0; 3],
                opacity: 1.0,
                reflection: None,
                environment_texture: None,
                alpha_texture: None,
                animation: None,
            }],
        });

        let (speaker_model, face_fk, neck_fk) = {
            let owners = session.cutscene_host_parts_mut();
            let arena = owners.arena;
            let model = arena.create_model().unwrap();
            arena
                .set_frame_name(model.root(), Some(b"TOMMY_HEAD"))
                .unwrap();
            let loaded = arena.load_parsed_into_model(model, model_source).unwrap();
            arena
                .load_plain_visual_resources(model, owners.installation)
                .unwrap();
            let face_fk = loaded.frames()[0];
            let neck_fk = loaded.frames()[1];
            arena
                .link_frame(model.root(), Some(primary_sector), 0)
                .unwrap();
            arena.update_frame(model.root()).unwrap();
            (model, face_fk, neck_fk)
        };

        assert_eq!(session.arena().morph_weight(face_fk, 0, 0).unwrap(), 1.0);
        assert_eq!(session.arena().morph_weight(face_fk, 0, 1).unwrap(), 0.0);
        assert_eq!(session.arena().morph_weight(face_fk, 1, 2).unwrap(), 0.0);
        let orig_neck_rot = session.arena().state(neck_fk).unwrap().rotation;

        assert!(session.try_start_rep_cutscene("records/dialog_face.rep"));

        // Tick 1: t = 50 ms -> binds speaker, morph at midpoint (0.5 / 0.5).
        session.drain_and_tick_cutscene_host(50).unwrap();
        assert!((session.arena().morph_weight(face_fk, 0, 0).unwrap() - 0.5).abs() < 1e-4);
        assert!((session.arena().morph_weight(face_fk, 0, 1).unwrap() - 0.5).abs() < 1e-4);
        assert!((session.arena().morph_weight(face_fk, 1, 0).unwrap() - 0.5).abs() < 1e-4);
        assert!((session.arena().morph_weight(face_fk, 1, 2).unwrap() - 0.5).abs() < 1e-4);

        // Tick 2: t = 100 ms -> morph completes to target levels, gaze target links to PAULIE_TARGET.
        session.drain_and_tick_cutscene_host(50).unwrap();
        assert!((session.arena().morph_weight(face_fk, 0, 0).unwrap() - 0.0).abs() < 1e-4);
        assert!((session.arena().morph_weight(face_fk, 0, 1).unwrap() - 1.0).abs() < 1e-4);
        assert!((session.arena().morph_weight(face_fk, 1, 0).unwrap() - 0.0).abs() < 1e-4);
        assert!((session.arena().morph_weight(face_fk, 1, 2).unwrap() - 1.0).abs() < 1e-4);

        let gaze_mid = session
            .gameplay_tick_state()
            .cutscene_host
            .active_gaze_target(0)
            .expect("gaze target should be active on channel 0");
        assert_eq!(gaze_mid.target_n_name.as_deref(), Some("PAULIE_TARGET"));
        assert_eq!(gaze_mid.target_e_name.as_deref(), Some("PAULIE_TARGET"));

        // Neck bone should have smoothly rotated away from identity toward PAULIE_TARGET (+X/+Z).
        let gazed_rot = session.arena().state(neck_fk).unwrap().rotation;
        assert!(
            gazed_rot.wxyz[2].abs() > 0.05,
            "expected neck bone to smoothly yaw toward PAULIE_TARGET, got {:?}",
            gazed_rot.wxyz
        );

        // Tick 3: t = 120 ms -> consumes t=80 TARGET_E unlink while keeping TARGET_N active.
        session.drain_and_tick_cutscene_host(20).unwrap();
        let gaze_after_e_clear = session
            .gameplay_tick_state()
            .cutscene_host
            .active_gaze_target(0)
            .expect("target_n must stay active after clearing target_e");
        assert_eq!(
            gaze_after_e_clear.target_n_name.as_deref(),
            Some("PAULIE_TARGET")
        );
        assert_eq!(gaze_after_e_clear.target_e_name, None);

        // Zero-leak teardown restores morph weights, neck rotation, and clears gaze targets.
        release_session_cutscene_host(&mut session);
        assert!((session.arena().morph_weight(face_fk, 0, 0).unwrap() - 1.0).abs() < 1e-4);
        assert!((session.arena().morph_weight(face_fk, 0, 1).unwrap() - 0.0).abs() < 1e-4);
        assert!((session.arena().morph_weight(face_fk, 1, 0).unwrap() - 1.0).abs() < 1e-4);
        assert!((session.arena().morph_weight(face_fk, 1, 2).unwrap() - 0.0).abs() < 1e-4);
        assert_eq!(
            session.arena().state(neck_fk).unwrap().rotation,
            orig_neck_rot
        );
        assert!(session
            .gameplay_tick_state()
            .cutscene_host
            .active_gaze_targets()
            .is_empty());

        // Release our synthetic test model before verifying zero-leak terminal teardown.
        {
            let arena = session.cutscene_host_parts_mut().arena;
            arena.link_frame(speaker_model.root(), None, 0).unwrap();
            arena.release(speaker_model.root()).unwrap();
        }
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn cutscene_restores_orig_parent_for_camera_and_frames_on_teardown() {
        let fixture = TestFixture::new("orig-parent-restore");
        let scene_4ds = four_ds_dummies(&[(b"PROP_MOVER", 0, [1.0, 2.0, 3.0], b"")]);
        fixture.write("missions/intro/scene.4ds", &scene_4ds);
        fixture.write("missions/intro/scene2.bin", &empty_scene2());

        let mut actor_rec = vec![0u8; ACTOR_RECORD_FULL_BYTES];
        actor_rec[0x04..0x08].copy_from_slice(&1i32.to_le_bytes());
        actor_rec[0x08..0x0c].copy_from_slice(&15.0_f32.to_le_bytes());
        actor_rec[0x0c..0x10].copy_from_slice(&4.0_f32.to_le_bytes());
        actor_rec[0x10..0x14].copy_from_slice(&(-9.0_f32).to_le_bytes());
        actor_rec[0x14..0x18].copy_from_slice(&1.0_f32.to_le_bytes());

        let rep = build_custom_rep(
            "PROP_MOVER",
            ACTOR_ACTOR,
            [8, ACTOR_RECORD_FULL_BYTES as i32, 0, 0],
            200,
            &actor_rec,
            &[],
            &[],
            &[],
            &[],
        );
        fixture.write("records/parent_restore.rep", &rep);

        let mut session = open_intro_session(&fixture);
        let scene_key = session.scene().unwrap().expect("scene must exist");
        let prop_fk = session
            .arena()
            .scene_find_frame(scene_key, Some(b"PROP_MOVER"), ENUMF_ALL, MAX_LOOKUP_VISITS)
            .unwrap()
            .expect("PROP_MOVER must exist");
        let active_cam = session
            .arena()
            .scene_active_camera(scene_key)
            .unwrap()
            .expect("active camera must exist");

        // Attach both the active camera and PROP_MOVER under dedicated non-sector rig frames
        // at non-origin offsets so reparenting without orig_parent restore would corrupt world pose.
        let (cam_rig, prop_rig) = {
            let arena = session.cutscene_host_parts_mut().arena;
            let cam_rig = arena.create_dummy_frame().unwrap();
            arena
                .set_frame_position(cam_rig, [100.0, 10.0, 200.0])
                .unwrap();
            arena
                .link_frame(cam_rig, Some(scene_key.root()), 0)
                .unwrap();
            arena.update_frame(cam_rig).unwrap();
            arena
                .link_frame(active_cam.frame(), Some(cam_rig), 0)
                .unwrap();
            arena
                .set_frame_position(active_cam.frame(), [3.0, 4.0, 5.0])
                .unwrap();
            arena.camera_update(active_cam).unwrap();

            let prop_rig = arena.create_dummy_frame().unwrap();
            arena
                .set_frame_position(prop_rig, [50.0, 0.0, 60.0])
                .unwrap();
            arena
                .link_frame(prop_rig, Some(scene_key.root()), 0)
                .unwrap();
            arena.update_frame(prop_rig).unwrap();
            arena.link_frame(prop_fk, Some(prop_rig), 0).unwrap();
            arena.set_frame_position(prop_fk, [1.0, 2.0, 3.0]).unwrap();
            arena.update_frame(prop_fk).unwrap();
            (cam_rig, prop_rig)
        };

        let orig_cam_parent = session.arena().links(active_cam.frame()).unwrap().parent;
        let orig_prop_parent = session.arena().links(prop_fk).unwrap().parent;
        assert_eq!(orig_cam_parent, Some(cam_rig));
        assert_eq!(orig_prop_parent, Some(prop_rig));

        assert!(session.try_start_rep_cutscene("records/parent_restore.rep"));
        session.drain_and_tick_cutscene_host(20).unwrap();

        // Simulate sector re-parenting of PROP_MOVER mid-cutscene as well.
        {
            let arena = session.cutscene_host_parts_mut().arena;
            let primary_sector = arena.scene(scene_key).unwrap().sectors[0].frame();
            arena.link_frame(prop_fk, Some(primary_sector), 0).unwrap();
            arena.update_frame(prop_fk).unwrap();
        }

        // Teardown must restore exact original parents BEFORE local position/rotation!
        release_session_cutscene_host(&mut session);
        assert_eq!(
            session.arena().links(active_cam.frame()).unwrap().parent,
            Some(cam_rig),
            "camera must restore orig_parent on teardown"
        );
        assert_eq!(
            session
                .arena()
                .frame_local_position(active_cam.frame())
                .unwrap(),
            [3.0, 4.0, 5.0]
        );
        assert_eq!(
            session.arena().links(prop_fk).unwrap().parent,
            Some(prop_rig),
            "saved frame must restore orig_parent on teardown"
        );
        assert_eq!(
            session.arena().frame_local_position(prop_fk).unwrap(),
            [1.0, 2.0, 3.0]
        );

        // Detach and release synthetic test rigs cleanly before zero-leak check.
        {
            let arena = session.cutscene_host_parts_mut().arena;
            arena
                .link_frame(active_cam.frame(), Some(scene_key.root()), 0)
                .unwrap();
            arena
                .link_frame(prop_fk, Some(scene_key.root()), 0)
                .unwrap();
            arena.link_frame(cam_rig, None, 0).unwrap();
            arena.link_frame(prop_rig, None, 0).unwrap();
            arena.release(cam_rig).unwrap();
            arena.release(prop_rig).unwrap();
        }
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn cutscene_gaze_clear_restores_neutral_bone_and_dabing_uses_scaled_dt() {
        use lhr_assets::{Frame as AssetFrame, Model as AssetModel};
        use std::sync::Arc;

        let fixture = TestFixture::new("gaze-clear-scaled");
        let scene_4ds = four_ds_dummies(&[
            (b"STAGE_PROP", 0, [0.0, 0.0, 0.0], b""),
            (b"LOOK_TARGET", 0, [8.0, 1.5, 4.0], b""),
        ]);
        fixture.write("missions/intro/scene.4ds", &scene_4ds);
        fixture.write("missions/intro/scene2.bin", &empty_scene2());

        let mut actor_rec = vec![0u8; ACTOR_RECORD_FULL_BYTES];
        actor_rec[0x04..0x08].copy_from_slice(&1i32.to_le_bytes());
        actor_rec[0x14..0x18].copy_from_slice(&1.0_f32.to_le_bytes());

        let make_dab = |time: u32, chanel: i32, speech: u32, name: &str| {
            let mut row = vec![0u8; DABING_ITEM_SIZE];
            row[0x00..0x04].copy_from_slice(&time.to_le_bytes());
            row[0x04..0x08].copy_from_slice(&chanel.to_le_bytes());
            row[0x08..0x0c].copy_from_slice(&speech.to_le_bytes());
            write_fixed(&mut row[0x0c..0x24], name);
            row
        };
        let dabing_items = vec![
            make_dab(0, 0, 1, "SPEAKER_A"),
            make_dab(10, 0, voices::DABING_CUTSCENE_TARGETS, "LOOK_TARGET"),
            make_dab(60, 0, voices::DABING_CUTSCENE_TARGETS, "<none>"),
        ];
        let rep = build_custom_rep(
            "STAGE_PROP",
            ACTOR_ACTOR,
            [8, ACTOR_RECORD_FULL_BYTES as i32, 0, 0],
            200,
            &actor_rec,
            &[],
            &[],
            &dabing_items,
            &[],
        );
        fixture.write("records/gaze_clear.rep", &rep);

        let mut session = open_intro_session(&fixture);
        let scene_key = session.scene().unwrap().expect("scene must exist");
        let primary_sector = session.arena().scene(scene_key).unwrap().sectors[0].frame();

        let neck_frame = AssetFrame {
            kind: 6,
            visual: None,
            render_flags: 0,
            logic_flags: 0,
            culling: 0,
            name: "neck".into(),
            name_bytes: b"neck".to_vec(),
            properties: Vec::new(),
            dummy_bounds: Some([[-0.1, -0.1, -0.1], [0.1, 0.1, 0.1]]),
            light: None,
            joint: None,
            target: None,
            occluder: None,
            sector: None,
            skin: None,
            morph: None,
            lensflare: None,
            mirror: None,
            parent: None,
            position: [0.0, 1.5, 0.0],
            scale: [1.0, 1.0, 1.0],
            rotation_wxyz: [1.0, 0.0, 0.0, 0.0],
            instance: None,
            lods: Vec::new(),
        };
        let model_source = Arc::new(AssetModel {
            frames: vec![neck_frame],
            materials: Vec::new(),
        });
        let (speaker_model, neck_fk) = {
            let owners = session.cutscene_host_parts_mut();
            let arena = owners.arena;
            let model = arena.create_model().unwrap();
            arena
                .set_frame_name(model.root(), Some(b"SPEAKER_A"))
                .unwrap();
            let loaded = arena.load_parsed_into_model(model, model_source).unwrap();
            let neck_fk = loaded.frames()[0];
            arena
                .link_frame(model.root(), Some(primary_sector), 0)
                .unwrap();
            arena.update_frame(model.root()).unwrap();
            (model, neck_fk)
        };
        let orig_neck_rot = session.arena().state(neck_fk).unwrap().rotation;

        assert!(session.try_start_rep_cutscene("records/gaze_clear.rep"));
        // Run at slow-motion time_speed = 0.5x so scaled_time advances half as fast as wall dt.
        session
            .gameplay_tick_state_mut()
            .cutscene_host
            .recorder
            .time_speed = 0.5;
        // Tick 1: wall dt = 40ms -> scaled_time = 20ms (binds speaker at t=0).
        session.drain_and_tick_cutscene_host(40).unwrap();
        assert_eq!(
            session.gameplay_tick_state().cutscene_host.last_scaled_time,
            Some(20)
        );
        // Tick 2: wall dt = 40ms -> scaled_time = 40ms (links gaze target at t=10, scaled_dt = 20ms).
        session.drain_and_tick_cutscene_host(40).unwrap();
        assert_eq!(
            session.gameplay_tick_state().cutscene_host.last_scaled_time,
            Some(40)
        );
        let slow_gaze_rot = session.arena().state(neck_fk).unwrap().rotation;
        assert!(
            slow_gaze_rot.wxyz[2].abs() > 0.05,
            "neck bone must rotate toward LOOK_TARGET, got {:?}",
            slow_gaze_rot.wxyz
        );

        // Tick 3: wall dt = 60ms -> scaled_time = 70ms (clears gaze on "<none>" at t=60).
        session.drain_and_tick_cutscene_host(60).unwrap();
        assert!(session
            .gameplay_tick_state()
            .cutscene_host
            .active_gaze_target(0)
            .is_none());
        assert_eq!(
            session.arena().state(neck_fk).unwrap().rotation,
            orig_neck_rot,
            "clearing gaze target on <none> must immediately restore saved neutral bone rotation"
        );

        release_session_cutscene_host(&mut session);
        {
            let arena = session.cutscene_host_parts_mut().arena;
            arena.link_frame(speaker_model.root(), None, 0).unwrap();
            arena.release(speaker_model.root()).unwrap();
        }
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }
}
