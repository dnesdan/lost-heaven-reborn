//! Ported `C_dog` actor (`Game.exe`) from `mafia-re`.
//!
//! Reference: `mafia-re` `game/actors/C_dog.h` and `game/actors/C_dog.cpp`
//! (`Game.exe` vtable `0x623a70`, actor kind `ACTOR_DOG = 0x15`, 0x310 bytes).
//!
//! Ported `Game.exe` functions (all 25 entries, VA = `0x400000 + RVA`):
//! - `0x34030` (`0x434030`) `C_dog::C_dog` -> [`DogActor::new`]
//! - `0x34230` (`0x434230`) `C_dog::scalar deleting destructor` -> [`DogActor::scalar_deleting_destructor`]
//! - `0x34250` (`0x434250`) `C_dog::~C_dog` -> [`DogActor::destroy`]
//! - `0x34b50` (`0x434b50`) `C_dog::LoadTCK` -> [`DogActor::load_tck`]
//! - `0x34cd0` (`0x434cd0`) `C_dog::LoseHead` -> [`DogActor::lose_head`]
//! - `0x35660` (`0x435660`) `C_dog::Death` -> [`DogActor::death`]
//! - `0x35e60` (`0x435e60`) `C_dog::SolvePath` -> [`DogActor::solve_path`]
//! - `0x365b0` (`0x4365b0`) `C_dog::AI_walk_run` -> [`DogActor::ai_walk_run`]
//! - `0x36920` (`0x436920`) `C_dog::AI_turn` -> [`DogActor::ai_turn`]
//! - `0x36cc0` (`0x436cc0`) `C_dog::ChooseAction` -> [`DogActor::choose_action`]
//! - `0x375b0` (`0x4375b0`) `C_dog::SetAnim` -> [`DogActor::set_anim`]
//! - `0x376b0` (`0x4376b0`) `C_dog::TestCollision` -> [`DogActor::test_collision`]
//! - `0x37950` (`0x437950`) `C_dog::ChooseNextCheckPoint` -> [`DogActor::choose_next_checkpoint`]
//! - `0x37c10` (`0x437c10`) `C_dog::IsBlocked` -> [`DogActor::is_blocked`]
//! - `0x37cc0` (`0x437cc0`) `C_dog::ground` -> [`DogActor::ground`]
//! - `0x37fc0` (`0x437fc0`) `C_dog::BloodStep` -> [`DogActor::blood_step`]
//! - `0x38270` (`0x438270`) `C_dog::InitSounds` -> [`DogActor::init_sounds`]
//! - `0x382e0` (`0x4382e0`) `C_dog::InitSound` -> [`DogActor::init_sound`]
//! - `0x38380` (`0x438380`) `C_dog::ReleaseSounds` -> [`DogActor::release_sounds`]
//! - `0x383b0` (`0x4383b0`) `C_dog::GetSound` -> [`DogActor::get_sound`]
//! - `0x383f0` (`0x4383f0`) `C_dog::StopSound` -> [`DogActor::stop_sound`]
//! - `0x38410` (`0x438410`) `C_dog::ReturnFromAttackAI` -> [`DogActor::return_from_attack_ai`]
//! - `0x38480` (`0x438480`) `C_dog::TestEnemy` -> [`DogActor::test_enemy`]
//! - `0x38760` (`0x438760`) `C_dog::UnblockPath` -> [`DogActor::unblock_path`]
//! - `0x38870` (`0x438870`) `C_dog::UpdatePath` -> [`DogActor::update_path`]
#![forbid(unsafe_code)]

use std::f32::consts::PI;

use crate::animation_blending::{
    del_extended_anim, init_model_machine, reset_machine, AnimationMachine, AnimationTracks,
    TrackFileOpen, TCK_VERSION,
};
use crate::animation_set_store::AnimationSetKey;
use crate::frame_sound::SoundKey;
use crate::frame_transform::FrameKey;
use crate::game_collision::DynamicCollisionKey;
use crate::mission_options::OPTION_MEDIUM;
use crate::native_transform::SMatrix;
use crate::script_scheduler::ActorReferenceId;

/// `ACTOR_DOG` (`C_actor.h:40`).
pub const ACTOR_DOG: u32 = 0x15;

/// Number of dog sound slots (`C_dog.h:35`).
pub const DOG_NUM_SOUNDS: usize = 5;

/// Default sound-table IDs assigned by `C_dog::C_dog` (`C_dog.cpp:57-61`).
pub const DOG_DEFAULT_SOUND_IDS: [i32; DOG_NUM_SOUNDS] = [0x7f, 0x7f, 0x7e, 0x81, 0x80];

/// `DOG_DATA_VERSION` (`C_dog.h:29`).
pub const DOG_DATA_VERSION: u8 = 1;
/// `DOG_SAVEGAME_VERSION` (`C_dog.h:32`).
pub const DOG_SAVEGAME_VERSION: u8 = 6;

/// Animation IDs (`C_dog.h:14-26`).
pub const DOGANIM_BREATH: u32 = 0;
pub const DOGANIM_WALK: u32 = 1;
pub const DOGANIM_RUN: u32 = 2;
pub const DOGANIM_SIT: u32 = 3;
pub const DOGANIM_STAND: u32 = 4;
pub const DOGANIM_HIT: u32 = 5;
pub const DOGANIM_DEATH: u32 = 6;
pub const DOGANIM_SITTING: u32 = 7;
pub const DOGANIM_BARK1: u32 = 8;
pub const DOGANIM_TURN_L: u32 = 9;
pub const DOGANIM_TURN_R: u32 = 10;
pub const DOGANIM_ATTACK: u32 = 11;
pub const DOGANIM_DRB: u32 = 12;

/// Animation notification codes (`C_dog.cpp:27-31`).
pub const DOG_NOTE_STEP_1: u32 = 1;
pub const DOG_NOTE_STEP_2: u32 = 2;
pub const DOG_NOTE_STEP_4: u32 = 4;
pub const DOG_NOTE_STEP_5: u32 = 5;
pub const DOG_NOTE_BARK: u32 = 90;

/// Shared `.tck` tracks loaded by `C_dog::LoadTCK` (`C_dog.cpp:218-223`).
pub const DOG_TCK_TRACKS: [&str; 3] = ["DturnL.tck", "DturnR.tck", "Ddeath.tck"];

/// Severed head model opened by `C_dog::LoseHead` (`C_dog.cpp:259`).
pub const DOG_HEAD_MODEL: &str = "hlavapsa.I3D";
/// Extended sit-bark animation opened by `C_dog::ChooseAction` (`C_dog.cpp:834`).
pub const DOG_EXT_BARK_ANIM: &str = "Dbark3.I3D";

/// `GAMEITEM_DOG_HEAD` (`g_material.h:166`).
pub const GAMEITEM_DOG_HEAD: u32 = 32;
/// `TRACK_TEXTURE_PAW` (`game.h:131`).
pub const TRACK_TEXTURE_PAW: i32 = 8;

/// Collision flags (`g_colls.h:39,79-80,106`).
pub const DOG_COLF_ALL: u32 = 0xffff_ffff;
pub const DOG_DYNCOLLF_LOWER: u32 = 0x1;
pub const DOG_DYNCOLLF_UPPER: u32 = 0x2;
pub const DOG_DYNCOLLF_TRACK: u32 = 0x0020_0000;
/// `COLF_ALL & ~(DYNCOLLF_TRACK | DYNCOLLF_LOWER)` passed by `C_dog::ground` (`C_dog.cpp:1093`).
pub const DOG_GROUND_COLL_FLAGS: u32 = DOG_COLF_ALL & !(DOG_DYNCOLLF_TRACK | DOG_DYNCOLLF_LOWER);

/// Path-web flags (`pathweb.h:22,29,49-52,65`).
pub const DOG_WEB_NONE: u16 = 0xffff;
pub const DOG_WEBF_PEDESTRIAN: u16 = 0x1;
pub const DOG_WEBF_WALK_AREA: u16 = 0x2;
pub const DOG_WEBF_ONEWAY: u16 = 0x80;
pub const DOG_WEB_NODES_ANY: u16 = 0xffff;

/// `C_door::STATE_OPEN` (`C_door.h:50`).
pub const DOG_DOOR_STATE_OPEN: u32 = 0;

/// `ai_path::state` values (`jp_ai_main.h:117-121`).
pub const AIPATH_END: i32 = 0;
pub const AIPATH_NORMAL: i32 = 1;
pub const AIPATH_SPECIAL: i32 = 2;
pub const AIPATH_BLOCKED: i32 = 3;
pub const AIPATH_FAILED: i32 = 4;

/// Track indices returned by [`DogActor::load_tck`] for `"DturnL.tck"`,
/// `"DturnR.tck"`, and `"Ddeath.tck"` (`-1` for missing or wrong-version files).
pub type DogTckIndices = [i32; 3];

/// Anti-OOM bounds enforced by [`DogActor::load_tck`].
pub const MAX_DOG_TCK_FILE_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_DOG_TCK_KEYS: u32 = 65_536;
pub const MAX_DOG_TCK_TRACKS: usize = 4096;

/// `C_dog::E_state` (`C_dog.h:73-93`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum DogState {
    Run = 0,
    Walk = 1,
    Bark = 2,
    Sit = 3,
    Random = 4,
    NearestNode = 5,
    Chase = 6,
    Bite = 7,
    FaceEnemy = 8,
    Wait = 9,
    Search = 10,
    State11 = 11,
    Idle = 12,
    Stand = 13,
    Hit = 14,
    Death = 15,
    SitBark = 16,
    Drb = 17,
}

impl DogState {
    /// Convert a raw native `E_state` integer to a typed [`DogState`].
    pub const fn from_i32(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::Run),
            1 => Some(Self::Walk),
            2 => Some(Self::Bark),
            3 => Some(Self::Sit),
            4 => Some(Self::Random),
            5 => Some(Self::NearestNode),
            6 => Some(Self::Chase),
            7 => Some(Self::Bite),
            8 => Some(Self::FaceEnemy),
            9 => Some(Self::Wait),
            10 => Some(Self::Search),
            11 => Some(Self::State11),
            12 => Some(Self::Idle),
            13 => Some(Self::Stand),
            14 => Some(Self::Hit),
            15 => Some(Self::Death),
            16 => Some(Self::SitBark),
            17 => Some(Self::Drb),
            _ => None,
        }
    }
}

/// Native `S_timer` (`tools.h:17-41`): default period `200` ms, accumulates time
/// and fires once `time > period`, subtracting `period`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DogTimer {
    pub time: u32,
    pub period: u32,
}

impl DogTimer {
    /// `S_timer::S_timer()` (`tools.h:22`): `time = 0, period = 200`.
    pub const fn new() -> Self {
        Self {
            time: 0,
            period: 200,
        }
    }

    /// `S_timer::Reset(p)` (`tools.h:26-30`).
    pub fn reset(&mut self, period: u32) {
        self.time = 0;
        self.period = period;
    }

    /// `S_timer::Tick(t)` (`tools.h:33-40`) with overflow-safe addition.
    pub fn tick(&mut self, dt: u32) -> bool {
        self.time = self.time.saturating_add(dt);
        if self.time <= self.period {
            return false;
        }
        self.time -= self.period;
        true
    }
}

impl Default for DogTimer {
    fn default() -> Self {
        Self::new()
    }
}

/// Native `blocked_con` (`jp_ai_main.h:64-70`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DogBlockedCon {
    pub node: u32,
    pub blocked_node: u32,
    pub conn: u32,
    pub time: u32,
}

/// Native `S_THING_BOX` subset populated by `C_dog::LoseHead` (`C_dog.cpp:275-279`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DogThingBox {
    pub weight: f32,
    pub friction: f32,
    pub velocity: [f32; 3],
}

/// Native `S_GameItem` subset populated by `C_dog::LoseHead` (`C_dog.cpp:280-283`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DogDropItem {
    pub id: u32,
    pub ammo_loaded: i32,
    pub ammo_spare: i32,
    pub using_object: Option<u32>,
}

/// Parameters passed to `C_animations_machine_de_luxe::SetAnim` by `C_dog::SetAnim`
/// (`C_dog.cpp:966`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DogSetAnimRequest {
    pub name: &'static str,
    pub stop_blended: bool,
    pub equal_time: bool,
    pub once: bool,
    pub speed: f32,
    pub start: f32,
    pub use_track: bool,
    pub load_track: bool,
    pub scale: Option<[f32; 3]>,
    pub keep_track: bool,
    pub id: u32,
}

/// Footprint decal passed to `C_game::CreateTrackEffect` by `C_dog::BloodStep`
/// (`C_dog.cpp:1186-1194`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DogTrackEffect {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub dir: [f32; 3],
    pub size: [f32; 3],
    pub roll: f32,
    pub texture: i32,
    pub flag_a: bool,
    pub alpha: f32,
    pub flag_b: bool,
    pub flag_c: bool,
    pub frame: Option<FrameKey>,
}

/// Connection entry read from `C_web_node::GetConn` (`pathweb.h:69-111`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DogWebConn {
    pub node: u16,
    pub flags: u16,
    pub distance: f32,
}

/// Waypoint entry in [`DogPath`] (`ai_path_node` subset read by `C_dog`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DogPathNode {
    pub pos: [f32; 3],
    pub web_node: i32,
}

/// Special checkpoint actor reference (`check_seg_special_1` subset read by `C_dog::SolvePath`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DogPathSpecial {
    pub name: String,
    pub actor: Option<ActorReferenceId>,
}

/// Runtime path state (`ai_path` subset read/mutated by `C_dog`).
#[derive(Clone, Debug, PartialEq)]
pub struct DogPath {
    pub nodes: Vec<DogPathNode>,
    pub node_index: i32,
    pub target: [f32; 3],
    pub state: i32,
    pub reach_sq: f32,
    pub blocked: DogBlockedCon,
    pub special: Option<DogPathSpecial>,
}

impl DogPath {
    /// Mirrors `ai_path::isLastNormalWaypoint` (`jp_ai_checkpoints.cpp:2274-2280`).
    pub fn is_last_normal_waypoint(&self) -> bool {
        if self.nodes.is_empty() || self.node_index < 0 {
            return false;
        }
        (self.node_index as usize) + 1 == self.nodes.len()
    }
}

/// Snapshot of the player queried by `C_dog::TestEnemy` (`C_dog.cpp:1292-1297`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DogPlayerSnapshot {
    pub actor_id: ActorReferenceId,
    pub pos: [f32; 3],
    pub in_car: bool,
    pub dead: bool,
}

/// Sound-frame host boundary for `C_dog::InitSounds`, `InitSound`, `ReleaseSounds`,
/// `GetSound`, `StopSound`, `ChooseAction`, `~C_dog`, and scalar deleting destructor.
pub trait DogSoundBackend {
    fn create_sound_frame(&mut self) -> Option<SoundKey>;
    fn construct_sound(&mut self, sound: SoundKey, sound_id: i32) -> bool;
    fn release_sound(&mut self, sound: SoundKey);
    fn sound_set_on(&mut self, sound: SoundKey, on: bool);
    fn sound_set_loop(&mut self, sound: SoundKey, looping: bool);
    fn sound_link_to(&mut self, sound: SoundKey, parent: Option<FrameKey>, flags: u32);
}

/// Head-detachment host boundary for `C_dog::LoseHead`.
pub trait DogHeadBackend {
    fn create_model_frame(&mut self) -> Option<FrameKey>;
    fn open_model(&mut self, model: FrameKey, filename: &str) -> bool;
    fn find_child_frame(&self, parent: Option<FrameKey>, name: &str) -> Option<FrameKey>;
    fn set_frame_scale(&mut self, frame: FrameKey, scale: [f32; 3]);
    fn update_frame(&mut self, frame: FrameKey);
    fn frame_world_pos(&self, frame: FrameKey) -> Option<[f32; 3]>;
    fn frame_dir(&self, frame: FrameKey) -> Option<[f32; 3]>;
    fn set_frame_pos(&mut self, frame: FrameKey, pos: [f32; 3]);
    fn set_frame_dir(&mut self, frame: FrameKey, dir: [f32; 3], roll: f32);
    fn link_frame(&mut self, frame: FrameKey, parent: Option<FrameKey>, flags: u32);
    fn set_frame_sector(&mut self, frame: FrameKey);
    fn release_frame(&mut self, frame: FrameKey);
    fn spawn_drop_in_weapon(
        &mut self,
        head: FrameKey,
        thing_box: DogThingBox,
        item: DogDropItem,
    ) -> bool;
}

/// Death cleanup host boundary for `C_dog::Death`.
pub trait DogDeathBackend {
    fn dyn_erase(&mut self, coll: DynamicCollisionKey);
    fn find_child_frame(&self, parent: Option<FrameKey>, name: &str) -> Option<FrameKey>;
    fn lightness_del(&mut self, frame: Option<FrameKey>);
}

/// Paw-print decal host boundary for `C_dog::BloodStep`.
pub trait DogBloodStepBackend {
    fn find_child_frame(&self, parent: Option<FrameKey>, name: &str) -> Option<FrameKey>;
    fn frame_world_pos(&self, frame: FrameKey) -> Option<[f32; 3]>;
    fn frame_world_dir(&self, frame: Option<FrameKey>) -> Option<[f32; 3]>;
    fn create_track_effect(&mut self, effect: DogTrackEffect);
}

/// Animation-machine host boundary for `C_dog::SetAnim`.
pub trait DogAnimBackend {
    fn set_anim(&mut self, request: DogSetAnimRequest);
}

/// Collision host boundary for `C_dog::TestCollision`, `ground`, `TestEnemy`,
/// `AI_walk_run`, and `SolvePath`.
pub trait DogCollisionBackend {
    fn set_step_actor(&mut self, active: bool);
    fn dyn_set_next_coll_owner_mult(&mut self, colls: [Option<DynamicCollisionKey>; 2]);
    fn dyn_clear_next_coll_owner(&mut self);
    fn test_sphere_b(
        &mut self,
        from: [f32; 3],
        dir: [f32; 3],
        radius: f32,
        flags: u32,
        extra: u32,
    ) -> Option<([f32; 3], [f32; 3])>;
    fn test_line_v(
        &mut self,
        from: [f32; 3],
        dir: [f32; 3],
        flags: u32,
        extra: u32,
    ) -> Option<([f32; 3], [f32; 3])>;
    fn test_line_h(
        &mut self,
        from: [f32; 3],
        dir: [f32; 3],
        flags: u32,
        extra: u32,
    ) -> Option<[f32; 3]>;
}

/// Full AI / mission / path-web / wayfind host boundary for `C_dog` AI and pathing methods.
pub trait DogAiBackend: DogSoundBackend + DogCollisionBackend {
    fn game_time(&self) -> u32;
    fn game_effects(&self) -> i32;
    fn rnd_u32(&mut self, bound: u32) -> u32;
    fn web_get_near_node(&self, pos: [f32; 3], max_dist: f32, flags: u16) -> Option<usize>;
    fn web_node_pos(&self, index: usize) -> Option<[f32; 3]>;
    fn web_node_flags(&self, index: usize) -> Option<u16>;
    fn web_node_conns(&self, index: usize) -> Vec<DogWebConn>;
    fn find_actor_by_name(&self, name: &str) -> Option<ActorReferenceId>;
    fn door_state(&self, actor: ActorReferenceId) -> Option<u32>;
    fn actor_pos(&self, actor: ActorReferenceId) -> Option<[f32; 3]>;
    fn player_info(&self) -> Option<DogPlayerSnapshot>;
    fn frame_world_pos(&self, frame: Option<FrameKey>) -> Option<[f32; 3]>;
    fn add_blood(&mut self, pos: [f32; 3], dir: [f32; 3], scale: f32, kind: i32, permanent: bool);
    fn create_anim_set(&mut self, name: &str) -> Option<AnimationSetKey>;
    fn release_anim_set(&mut self, key: AnimationSetKey);
    fn anim_set_end_time(&self, key: AnimationSetKey) -> Option<u32>;
    fn wayfind_set_blocked_cons(&mut self, blocked: &[DogBlockedCon]);
    fn wayfind_find_shortest(
        &mut self,
        from: [f32; 3],
        to: [f32; 3],
        flags: u16,
        allow_partial: bool,
    );
    fn wayfind_get_optimal_path(&mut self) -> Option<DogPath>;
    fn path_destroy(&mut self, path: DogPath);
    fn path_update_spec(&mut self, path: &mut DogPath, pos: [f32; 3], force: bool) -> i32;
    fn path_get_next_normal_waypoint(&mut self, path: &mut DogPath, pos: [f32; 3], find: bool);
    fn path_get_normal_waypoint(&mut self, path: &mut DogPath, pos: [f32; 3]);
    fn path_get_next_spec_waypoint(&mut self, path: &mut DogPath, pos: [f32; 3]);
}

/// Complete typed state for `C_dog` (`mafia-re` `game/actors/C_dog.h:68-224`).
#[derive(Clone, Debug, PartialEq)]
pub struct DogActor {
    /// Base `C_actor::type` (`+0x10`): `ACTOR_DOG` (`0x15`).
    pub actor_type: u32,
    /// Base `C_actor::frame`.
    pub frame: Option<FrameKey>,
    /// Base `C_actor::pos`.
    pub pos: [f32; 3],
    /// Base `C_actor::dir`.
    pub dir: [f32; 3],

    /// `+0x70`: walk speed limit (`1.0`).
    pub walk_speed: f32,
    /// `+0x74`: run speed limit (`5.5`).
    pub run_speed: f32,
    /// `+0x78`: acceleration (`4.0`).
    pub acceleration: f32,
    /// `+0x7c`: max energy (`100.0`).
    pub max_energy: f32,
    /// `+0x80`: bite damage (`40.0`).
    pub damage: f32,
    /// `+0x84`: enemy detection range (`20.0`).
    pub attack_range: f32,
    /// `+0x88`: mission aggressive flag (`true`).
    pub aggressive: bool,
    /// `+0x89`: bloody paws active (`false`).
    pub bloody_paws: bool,
    /// `+0x8c`: sound-table IDs (`[0x7f, 0x7f, 0x7e, 0x81, 0x80]`).
    pub sound_ids: [i32; DOG_NUM_SOUNDS],
    /// `+0xa0`: live sound frames.
    pub sounds: [Option<SoundKey>; DOG_NUM_SOUNDS],
    /// `+0xb4`: current AI state (`DogState::Idle`).
    pub state: DogState,
    /// `+0xb8`: horizontal facing direction turned by `AI_turn`.
    pub move_dir: [f32; 3],
    /// `+0xd0`: current energy.
    pub energy: f32,
    /// `+0xd4`: current movement speed (`0.0`).
    pub speed: f32,
    /// `+0xd8`: unused native int (`0`).
    pub unknown_d8: i32,
    /// `+0xdc`: currently playing `DOGANIM_*`.
    pub anim: u32,
    /// `+0xe0`: next `DOGANIM_*` requested by `ChooseAction` / `AI_walk_run`.
    pub next_anim: u32,
    /// `+0xe4`: `SetAnim` `once` flag.
    pub anim_once: bool,
    /// `+0xe5`: `SetAnim` `use_track` flag.
    pub anim_use_track: bool,
    /// `+0xe6`: whether `AI` ticks the animation machine.
    pub ticks_anim: bool,
    /// `+0xe7`: whether `ext_anim` has been started in `DOG_STATE_SIT_BARK`.
    pub ext_anim_started: bool,
    /// `+0xe8`: embedded `C_animations_machine_de_luxe`.
    pub anim_machine: AnimationMachine,
    /// `+0x210`: extended animation set (`"Dbark3.I3D"`).
    pub ext_anim: Option<AnimationSetKey>,
    /// `+0x214`: extended animation timer (`Reset(0)`).
    pub anim_timer: DogTimer,
    /// `+0x21c`: unused native timer (`period = 200`).
    pub timer_21c: DogTimer,
    /// `+0x224`: wounded bleeding timer (`Reset(2000)`).
    pub blood_timer: DogTimer,
    /// `+0x22c`: `DOG_STATE_WAIT` timer (`period = 200`).
    pub wait_timer: DogTimer,
    /// `+0x234`: upper sphere & lower OBB dynamic collisions.
    pub colls: [Option<DynamicCollisionKey>; 2],
    /// `+0x23c`: current pathfinding goal.
    pub goal: [f32; 3],
    /// `+0x248`: ground normal updated by `ground`.
    pub ground_normal: [f32; 3],
    /// `+0x254`: inverse world matrix.
    pub inv_matrix: SMatrix,
    /// `+0x294`: cached world matrix.
    pub matrix: SMatrix,
    /// `+0x2d4`: current web node index.
    pub node: Option<usize>,
    /// `+0x2d8`: previous web node index.
    pub last_node: Option<usize>,
    /// `+0x2dc`: `ground` timer (`period = 200`).
    pub ground_timer: DogTimer,
    /// `+0x2e4`: `TestEnemy` timer (`Reset(1000)`).
    pub enemy_timer: DogTimer,
    /// `+0x2ec`: `DOG_STATE_IDLE` timer (`Reset(0)`).
    pub idle_timer: DogTimer,
    /// `+0x2f4`: current target actor (player).
    pub enemy: Option<ActorReferenceId>,
    /// `+0x2f8`: owned optimal path (`ai_path`).
    pub path: Option<DogPath>,
    /// `+0x2fc`: temporarily blocked web connections.
    pub blocked_cons: Vec<DogBlockedCon>,
    /// `+0x30c`: blood drop counter (`10` from constructor, `0` from `GameInit`).
    pub blood_drops: u8,
    /// `+0x30d`: initial paw-print count (`10`).
    pub track_steps_max: u8,
    /// `+0x30e`: remaining bloody paw prints (`10`).
    pub track_steps: u8,
    /// `+0x30f`: active enemy-search toggle.
    pub looks_for_enemy: bool,
    /// Lifecycle marker set by [`Self::destroy`].
    pub destroyed: bool,
}

impl Default for DogActor {
    fn default() -> Self {
        Self::new()
    }
}

impl DogActor {
    /// Original `C_dog::C_dog` (`Game.exe` RVA `0x34030` / VA `0x434030`;
    /// `mafia-re` `game/actors/C_dog.cpp:34-77`).
    pub fn new() -> Self {
        let mut anim_timer = DogTimer::new();
        anim_timer.reset(0);
        let mut enemy_timer = DogTimer::new();
        enemy_timer.reset(1000);
        let mut blood_timer = DogTimer::new();
        blood_timer.reset(2000);
        let mut idle_timer = DogTimer::new();
        idle_timer.reset(0);

        Self {
            actor_type: ACTOR_DOG,
            frame: None,
            pos: [0.0, 0.0, 0.0],
            dir: [0.0, 0.0, 1.0],
            walk_speed: 1.0,
            run_speed: 5.5,
            acceleration: 4.0,
            max_energy: 100.0,
            damage: 40.0,
            attack_range: 20.0,
            aggressive: true,
            bloody_paws: false,
            sound_ids: DOG_DEFAULT_SOUND_IDS,
            sounds: [None; DOG_NUM_SOUNDS],
            state: DogState::Idle,
            move_dir: [0.0, 0.0, 0.0],
            energy: 0.0,
            speed: 0.0,
            unknown_d8: 0,
            anim: DOGANIM_BREATH,
            next_anim: DOGANIM_BREATH,
            anim_once: false,
            anim_use_track: false,
            ticks_anim: false,
            ext_anim_started: false,
            anim_machine: init_model_machine(None),
            ext_anim: None,
            anim_timer,
            timer_21c: DogTimer::new(),
            blood_timer,
            wait_timer: DogTimer::new(),
            colls: [None, None],
            goal: [0.0, 0.0, 0.0],
            ground_normal: [0.0, 1.0, 0.0],
            inv_matrix: SMatrix::identity(),
            matrix: SMatrix::identity(),
            node: None,
            last_node: None,
            ground_timer: DogTimer::new(),
            enemy_timer,
            idle_timer,
            enemy: None,
            path: None,
            blocked_cons: Vec::new(),
            blood_drops: 10,
            track_steps_max: 10,
            track_steps: 10,
            looks_for_enemy: false,
            destroyed: false,
        }
    }

    /// Original `C_dog::scalar deleting destructor` (`Game.exe` RVA `0x34230` /
    /// VA `0x434230`; `mafia-re` `game/actors/C_dog.h:226-227`).
    ///
    /// Runs [`Self::destroy`] (`C_dog::~C_dog`) and returns `true` when bit 0
    /// (`flags & 1 != 0`) requests heap deallocation (`operator delete`).
    pub fn scalar_deleting_destructor(
        &mut self,
        flags: u32,
        sound_backend: &mut impl DogSoundBackend,
    ) -> bool {
        self.destroy(sound_backend);
        (flags & 1) != 0
    }

    /// Original `C_dog::~C_dog` (`Game.exe` RVA `0x34250` / VA `0x434250`;
    /// `mafia-re` `game/actors/C_dog.cpp:80-82`).
    ///
    /// Runs member teardown (`blocked_cons`, `anim_machine`, base fields) and
    /// releases any remaining live sound slots so repeated teardown never leaks.
    pub fn destroy(&mut self, sound_backend: &mut impl DogSoundBackend) {
        self.release_sounds(sound_backend);
        self.blocked_cons.clear();
        self.path = None;
        self.ext_anim = None;
        self.enemy = None;
        self.node = None;
        self.last_node = None;
        self.colls = [None, None];
        reset_machine(&mut self.anim_machine);
        self.anim_machine.actor = None;
        self.anim_machine.model = None;
        self.destroyed = true;
    }

    /// Original `C_dog::LoadTCK` (`Game.exe` RVA `0x34b50` / VA `0x434b50`;
    /// `mafia-re` `game/actors/C_dog.cpp:216-224`).
    ///
    /// Loads `"DturnL.tck"`, `"DturnR.tck"`, and `"Ddeath.tck"` into `tracks`
    /// with anti-OOM file-size, header, key-count, finite-float, and table-limit
    /// validation before decoding.
    pub fn load_tck(
        tracks: &mut AnimationTracks,
        open: &mut TrackFileOpen<'_>,
    ) -> Result<DogTckIndices, String> {
        let mut indices = [-1_i32; 3];
        for (slot, &name) in DOG_TCK_TRACKS.iter().enumerate() {
            if tracks.get_track(name.as_bytes()) < 0 && tracks.tracks().len() >= MAX_DOG_TCK_TRACKS
            {
                return Err(format!(
                    "C_dog::LoadTCK({name}): track table limit ({MAX_DOG_TCK_TRACKS}) reached"
                ));
            }
            let mut guarded_open = |path: &str| -> Result<Option<Vec<u8>>, String> {
                let Some(bytes) = open(path)? else {
                    return Ok(None);
                };
                validate_tck_payload(path, &bytes)?;
                Ok(Some(bytes))
            };
            indices[slot] = tracks.load_track(name.as_bytes(), &mut guarded_open)?;
        }
        Ok(indices)
    }

    /// Original `C_dog::LoseHead` (`Game.exe` RVA `0x34cd0` / VA `0x434cd0`;
    /// `mafia-re` `game/actors/C_dog.cpp:255-291`).
    ///
    /// Opens `"hlavapsa.I3D"`, scales child frame `"f"` down to `0.01`, spawns a
    /// dropped-weapon physics box (`weight = 5.0`, `friction = 0.45`,
    /// `velocity = hit_dir * 5.0`, item `GAMEITEM_DOG_HEAD`), and releases the
    /// head model on any failure path without leaking.
    pub fn lose_head(&self, hit_dir: [f32; 3], backend: &mut impl DogHeadBackend) -> bool {
        let Some(head) = backend.create_model_frame() else {
            return false;
        };
        if !backend.open_model(head, DOG_HEAD_MODEL) {
            backend.release_frame(head);
            return false;
        }
        let Some(f_frame) = backend.find_child_frame(self.frame, "f") else {
            backend.release_frame(head);
            return false;
        };
        backend.set_frame_scale(f_frame, [0.01, 0.01, 0.01]);
        backend.update_frame(f_frame);

        let head_pos = sanitize_vec3(backend.frame_world_pos(f_frame).unwrap_or(self.pos));
        let head_dir = sanitize_vec3(backend.frame_dir(f_frame).unwrap_or(self.dir));
        backend.set_frame_pos(head, head_pos);
        backend.set_frame_dir(head, head_dir, 0.0);
        backend.link_frame(head, None, 0);
        backend.update_frame(head);
        backend.set_frame_sector(head);

        let safe_hit_dir = sanitize_vec3(hit_dir);
        let thing_box = DogThingBox {
            weight: 5.0,
            friction: 0.45,
            velocity: vec3_scale(safe_hit_dir, 5.0),
        };
        let item = DogDropItem {
            id: GAMEITEM_DOG_HEAD,
            ammo_loaded: 0,
            ammo_spare: 0,
            using_object: None,
        };
        if backend.spawn_drop_in_weapon(head, thing_box, item) {
            true
        } else {
            backend.release_frame(head);
            false
        }
    }

    /// Original `C_dog::Death` (`Game.exe` RVA `0x35660` / VA `0x435660`;
    /// `mafia-re` `game/actors/C_dog.cpp:349-361`).
    ///
    /// Erases and clears both dynamic collision objects (`colls[0..2]`) and
    /// unregisters child frame `"body"` from the lightness manager.
    pub fn death(&mut self, backend: &mut impl DogDeathBackend) {
        for slot in &mut self.colls {
            if let Some(coll) = slot.take() {
                backend.dyn_erase(coll);
            }
        }
        let body = backend.find_child_frame(self.frame, "body");
        backend.lightness_del(body);
    }

    /// Original `C_dog::SolvePath` (`Game.exe` RVA `0x35e60` / VA `0x435e60`;
    /// `mafia-re` `game/actors/C_dog.cpp:572-656`).
    ///
    /// Advances the dog along `self.path`: returns `1` when the path reaches its
    /// end or is successfully unblocked, `2` when no path exists or unblocking
    /// fails, and `0` while still walking.
    pub fn solve_path(&mut self, time: u32, backend: &mut impl DogAiBackend) -> i32 {
        let Some(state) = self.path.as_ref().map(|p| p.state) else {
            return 2;
        };
        match state {
            AIPATH_NORMAL => {
                // Check special checkpoint door state (`C_dog.cpp:579-605`).
                let mut door_block_edge: Option<(i32, i32)> = None;
                if let Some(ref mut path) = self.path {
                    if let Some(ref mut special) = path.special {
                        if special.actor.is_none() {
                            special.actor = backend.find_actor_by_name(&special.name);
                        }
                        if let Some(actor_id) = special.actor {
                            if backend.door_state(actor_id) != Some(DOG_DOOR_STATE_OPEN)
                                && path.node_index > 0
                            {
                                let idx = path.node_index as usize;
                                if idx < path.nodes.len() {
                                    let from = path.nodes[idx - 1].web_node;
                                    let to = path.nodes[idx].web_node;
                                    if from >= 0 {
                                        door_block_edge = Some((from, to));
                                    }
                                }
                            }
                        }
                    }
                }
                if let Some((from, to)) = door_block_edge {
                    let now = backend.game_time();
                    self.blocked_cons.retain(|bc| bc.time > now);
                    let conns = backend.web_node_conns(from as usize);
                    let expire = now.saturating_add(3000);
                    for (i, conn) in conns.iter().enumerate() {
                        if i32::from(conn.node) == to && self.blocked_cons.len() < 256 {
                            self.blocked_cons.push(DogBlockedCon {
                                node: from as u32,
                                blocked_node: to as u32,
                                conn: i as u32,
                                time: expire,
                            });
                        }
                    }
                    return if self.unblock_path(backend) { 1 } else { 2 };
                }

                // Walk/run toward normal target unless already within `reach_sq` of a non-final waypoint.
                let (is_last, target, reach_sq) = match self.path.as_ref() {
                    Some(p) => (p.is_last_normal_waypoint(), p.target, p.reach_sq),
                    None => return 2,
                };
                let dist_sq = vec3_len_sq(vec3_sub(self.pos, target));
                let within_reach =
                    dist_sq.is_finite() && reach_sq.is_finite() && dist_sq < reach_sq;
                if (is_last || !within_reach) && !self.ai_walk_run(time, target, backend) {
                    return 0;
                }

                let pos = self.pos;
                if let Some(ref mut path) = self.path {
                    backend.path_get_next_normal_waypoint(path, pos, true);
                }
                let next_state = match self.path.as_ref() {
                    Some(p) => p.state,
                    None => return 2,
                };
                match next_state {
                    AIPATH_END => 1,
                    AIPATH_NORMAL => {
                        let result = if let Some(ref mut path) = self.path {
                            let res = backend.path_update_spec(path, pos, true);
                            if res == AIPATH_SPECIAL {
                                backend.path_get_next_spec_waypoint(path, pos);
                            }
                            res
                        } else {
                            return 2;
                        };
                        if result == AIPATH_BLOCKED {
                            2
                        } else {
                            0
                        }
                    }
                    AIPATH_BLOCKED => {
                        let now = backend.game_time();
                        self.blocked_cons.retain(|bc| bc.time > now);
                        if let Some(p) = self.path.as_ref() {
                            if self.blocked_cons.len() < 256 {
                                self.blocked_cons.push(p.blocked);
                            }
                        }
                        if self.unblock_path(backend) {
                            1
                        } else {
                            2
                        }
                    }
                    _ => 0,
                }
            }
            AIPATH_SPECIAL => {
                let target = match self.path.as_ref() {
                    Some(p) => p.target,
                    None => return 2,
                };
                if !self.ai_walk_run(time, target, backend) {
                    return 0;
                }
                let pos = self.pos;
                let probe = vec3_add(vec3_scale(self.move_dir, 0.5), pos);
                let finished_spec = if let Some(ref mut path) = self.path {
                    backend.path_get_next_spec_waypoint(path, pos);
                    path.state == AIPATH_END
                } else {
                    return 2;
                };
                if !finished_spec {
                    return 0;
                }
                let spec_res = if let Some(ref mut path) = self.path {
                    backend.path_update_spec(path, probe, true)
                } else {
                    return 2;
                };
                match spec_res {
                    AIPATH_NORMAL => {
                        if let Some(ref mut path) = self.path {
                            backend.path_get_normal_waypoint(path, pos);
                        }
                        0
                    }
                    AIPATH_SPECIAL => {
                        if let Some(ref mut path) = self.path {
                            backend.path_get_next_spec_waypoint(path, pos);
                        }
                        2
                    }
                    AIPATH_BLOCKED => {
                        let now = backend.game_time();
                        self.blocked_cons.retain(|bc| bc.time > now);
                        if let Some(p) = self.path.as_ref() {
                            if self.blocked_cons.len() < 256 {
                                self.blocked_cons.push(p.blocked);
                            }
                        }
                        if self.unblock_path(backend) {
                            1
                        } else {
                            2
                        }
                    }
                    _ => 0,
                }
            }
            AIPATH_BLOCKED => {
                let now = backend.game_time();
                self.blocked_cons.retain(|bc| bc.time > now);
                if let Some(p) = self.path.as_ref() {
                    if self.blocked_cons.len() < 256 {
                        self.blocked_cons.push(p.blocked);
                    }
                }
                if self.unblock_path(backend) {
                    1
                } else {
                    2
                }
            }
            AIPATH_END => 1,
            _ => 0,
        }
    }

    /// Original `C_dog::AI_walk_run` (`Game.exe` RVA `0x365b0` / VA `0x4365b0`;
    /// `mafia-re` `game/actors/C_dog.cpp:662-708`).
    ///
    /// Turns toward `target`, steps horizontally at `speed` with sphere collision
    /// testing, and accelerates up to `walk_speed` or `run_speed`. Returns `true`
    /// once the waypoint is reached or a non-normal special-path transition fires.
    pub fn ai_walk_run(
        &mut self,
        time: u32,
        target: [f32; 3],
        backend: &mut impl DogAiBackend,
    ) -> bool {
        if !is_finite_vec3(target) || !is_finite_vec3(self.pos) || !self.speed.is_finite() {
            return false;
        }
        if !self.ai_turn(time, target) {
            return false;
        }
        if self.state == DogState::Walk {
            self.next_anim = DOGANIM_WALK;
        } else {
            self.next_anim = DOGANIM_RUN;
        }
        self.anim_once = false;
        self.anim_use_track = false;

        let mut to_target = vec3_sub(target, self.pos);
        let flat = [to_target[0], 0.0, to_target[2]];
        let dt_sec = (time as f32) * 0.001;
        let step = dt_sec * self.speed;
        if !step.is_finite() {
            return false;
        }
        let flat_mag = vec3_len(flat);
        if step + 0.3 >= flat_mag {
            self.pos = vec3_add(self.pos, flat);
            return true;
        }

        to_target[1] = 0.0;
        to_target = vec3_scale(vec3_normalize_safe(to_target), step);
        if self.test_collision(&mut to_target, backend) {
            let pos = self.pos;
            if let Some(ref mut path) = self.path {
                let result = backend.path_update_spec(path, pos, true);
                if result == AIPATH_SPECIAL {
                    backend.path_get_next_spec_waypoint(path, pos);
                } else if result != AIPATH_NORMAL {
                    return true;
                }
            }
        }
        self.pos = vec3_add(self.pos, to_target);

        let accel = if self.acceleration.is_finite() {
            self.acceleration
        } else {
            0.0
        };
        if self.state == DogState::Walk {
            let limit = if self.walk_speed.is_finite() {
                self.walk_speed
            } else {
                0.0
            };
            if self.speed < limit {
                self.speed += dt_sec * accel;
            }
            if self.speed > limit {
                self.speed = limit;
            }
        } else {
            let limit = if self.run_speed.is_finite() {
                self.run_speed
            } else {
                0.0
            };
            if self.speed < limit {
                self.speed += dt_sec * accel;
            }
            if self.speed > limit {
                self.speed = limit;
            }
        }
        false
    }

    /// Original `C_dog::AI_turn` (`Game.exe` RVA `0x36920` / VA `0x436920`;
    /// `mafia-re` `game/actors/C_dog.cpp:713-734`).
    ///
    /// Rotates `move_dir` horizontally toward `target` at 4 rad/s. Returns `true`
    /// if the remaining yaw error is within 20 degrees or the turn completes.
    pub fn ai_turn(&mut self, time: u32, target: [f32; 3]) -> bool {
        if !is_finite_vec3(target) || !is_finite_vec3(self.pos) || !is_finite_vec3(self.move_dir) {
            return false;
        }
        let mut to_target = vec3_sub(target, self.pos);
        to_target[1] = 0.0;
        if vec3_len_sq(to_target) < 1e-12 {
            return true;
        }

        let mut cur = self.move_dir;
        cur[1] = 0.0;
        if vec3_len_sq(cur) < 1e-12 {
            self.move_dir = vec3_normalize_safe(to_target);
            return true;
        }

        let mut facing = true;
        let angle = angle_to_2d([to_target[0], to_target[2]], [cur[0], cur[2]]);
        if !angle.is_finite() {
            return false;
        }
        let twenty_deg = 20.0 * PI / 180.0;
        if angle > twenty_deg || angle < -twenty_deg {
            facing = false;
        }

        let step = (if angle > 0.0 { -4.0 } else { 4.0 }) * ((time as f32) * 0.001);
        if !step.is_finite() {
            return false;
        }
        if step.abs() > angle.abs() {
            self.move_dir = vec3_normalize_safe(to_target);
            return true;
        }

        cur = rotate_dir_y(cur, step);
        self.move_dir = vec3_normalize_safe(cur);
        facing
    }

    /// Original `C_dog::ChooseAction` (`Game.exe` RVA `0x36cc0` / VA `0x436cc0`;
    /// `mafia-re` `game/actors/C_dog.cpp:737-851`).
    ///
    /// Transitions the dog to `new_state` (or `rnd(random)` when `random != 0`),
    /// updates animation flags/timers, stops sounds on hit/death, and kicks off
    /// checkpoint/path updates as required by each state.
    pub fn choose_action(
        &mut self,
        mut new_state: DogState,
        random: u8,
        backend: &mut impl DogAiBackend,
    ) {
        if random != 0 {
            let pick = backend.rnd_u32(u32::from(random)) % u32::from(random);
            if let Some(chosen) = DogState::from_i32(pick as i32) {
                new_state = chosen;
            }
        }
        self.state = new_state;
        match new_state {
            DogState::NearestNode => {
                self.last_node = None;
                if let Some(near_node) =
                    backend.web_get_near_node(self.pos, -1.0, DOG_WEB_NODES_ANY)
                {
                    self.node = Some(near_node);
                }
                self.choose_action(DogState::Random, 2, backend);
            }
            DogState::Idle => {
                self.next_anim = DOGANIM_BREATH;
                self.anim_once = false;
                self.anim_use_track = false;
                self.idle_timer.reset(300);
            }
            DogState::Run => {
                self.choose_next_checkpoint(false, backend);
                self.next_anim = DOGANIM_RUN;
                self.anim_once = false;
                self.anim_use_track = false;
            }
            DogState::Walk => {
                self.choose_next_checkpoint(false, backend);
                self.next_anim = DOGANIM_WALK;
                self.anim_once = false;
                self.anim_use_track = false;
            }
            DogState::Sit => {
                self.next_anim = DOGANIM_SIT;
                self.anim_once = true;
                self.anim_use_track = false;
            }
            DogState::Bark => {
                self.next_anim = DOGANIM_BARK1;
                self.anim_once = true;
                self.anim_use_track = false;
            }
            DogState::Wait => {
                self.next_anim = DOGANIM_BREATH;
                self.anim_once = false;
                self.anim_use_track = true;
                let delay = (backend.rnd_u32(1000) % 1000) + 1000;
                self.wait_timer.reset(delay);
            }
            DogState::Hit => {
                self.stop_sound(1, backend);
                self.stop_sound(2, backend);
                self.stop_sound(4, backend);
                self.stop_sound(0, backend);
                self.next_anim = DOGANIM_HIT;
                self.anim_once = false;
                self.anim_use_track = false;
            }
            DogState::Death => {
                self.next_anim = DOGANIM_DEATH;
                self.anim_once = true;
                self.anim_use_track = true;
                self.stop_sound(1, backend);
                self.stop_sound(2, backend);
                self.stop_sound(4, backend);
                self.stop_sound(0, backend);
                if backend.game_effects() > OPTION_MEDIUM {
                    let world_pos =
                        sanitize_vec3(backend.frame_world_pos(self.frame).unwrap_or(self.pos));
                    let blood_pos = vec3_add(world_pos, [0.0, 0.5, 0.0]);
                    let blood_dir = [0.0, -1.0, 0.01];
                    backend.add_blood(blood_pos, blood_dir, 0.45, 7, true);
                }
            }
            DogState::Chase => {
                self.anim_once = false;
                self.next_anim = DOGANIM_BREATH;
                self.anim_use_track = false;
            }
            DogState::Search => {
                if let Some(enemy_id) = self.enemy {
                    if let Some(enemy_pos) = backend.actor_pos(enemy_id) {
                        self.goal = sanitize_vec3(enemy_pos);
                    }
                }
                self.enemy = None;
                self.anim_once = false;
                self.anim_use_track = false;
                self.next_anim = DOGANIM_BREATH;
                let goal = self.goal;
                self.update_path(goal, backend);
            }
            DogState::Stand => {
                self.state = DogState::Stand;
                self.next_anim = DOGANIM_STAND;
                self.anim_once = true;
                self.anim_use_track = false;
            }
            DogState::SitBark => {
                if !backend.rnd_u32(2).is_multiple_of(2) {
                    if let Some(prev_ext) = self.ext_anim.take() {
                        backend.release_anim_set(prev_ext);
                    }
                    self.ext_anim = backend.create_anim_set(DOG_EXT_BARK_ANIM);
                    if let Some(ext) = self.ext_anim {
                        if let Some(end_time) = backend.anim_set_end_time(ext) {
                            self.anim_timer.reset(end_time);
                        }
                    }
                    self.state = DogState::SitBark;
                    self.next_anim = DOGANIM_SITTING;
                    self.anim_once = false;
                    self.anim_use_track = false;
                } else {
                    self.state = DogState::Drb;
                    self.next_anim = DOGANIM_DRB;
                    self.anim_once = true;
                    self.anim_use_track = false;
                }
            }
            DogState::Random
            | DogState::Bite
            | DogState::FaceEnemy
            | DogState::State11
            | DogState::Drb => {}
        }
    }

    /// Original `C_dog::SetAnim` (`Game.exe` RVA `0x375b0` / VA `0x4375b0`;
    /// `mafia-re` `game/actors/C_dog.cpp:905-968`).
    ///
    /// Starts `next_anim` on the animation machine whenever it differs from
    /// `anim`, using the exact original `.i3d`/`.I3D` filenames, and records
    /// `anim = next_anim`. Returns `true` if a transition occurred.
    pub fn set_anim(&mut self, start: f32, backend: &mut impl DogAnimBackend) -> bool {
        if self.anim == self.next_anim {
            return false;
        }
        let name = match self.next_anim {
            DOGANIM_BREATH => Some("Dbreath.i3d"),
            DOGANIM_RUN => Some("Drun.i3d"),
            DOGANIM_WALK => Some("Dwalk.i3d"),
            DOGANIM_SIT => Some("Dsit.i3d"),
            DOGANIM_SITTING => Some("Dsitting.i3d"),
            DOGANIM_BARK1 => Some("Dbark1.i3d"),
            DOGANIM_STAND => Some("Dstand.i3d"),
            DOGANIM_HIT => Some("Dhit.I3D"),
            DOGANIM_DEATH => Some("Ddeath.I3D"),
            DOGANIM_TURN_L => Some("DturnL.I3D"),
            DOGANIM_TURN_R => Some("DturnR.I3D"),
            DOGANIM_ATTACK => Some("Datack.I3D"),
            DOGANIM_DRB => Some("Ddrb.I3D"),
            _ => None,
        };
        let safe_start = if start.is_finite() { start } else { 0.0 };
        if let Some(anim_name) = name {
            backend.set_anim(DogSetAnimRequest {
                name: anim_name,
                stop_blended: false,
                equal_time: false,
                once: self.anim_once,
                speed: 4.0,
                start: safe_start,
                use_track: self.anim_use_track,
                load_track: false,
                scale: None,
                keep_track: false,
                id: u32::MAX,
            });
        }
        self.anim = self.next_anim;
        true
    }

    /// Original `C_dog::TestCollision` (`Game.exe` RVA `0x376b0` / VA `0x4376b0`;
    /// `mafia-re` `game/actors/C_dog.cpp:974-993`).
    ///
    /// Sweeps a sphere of radius `0.27` from `pos + dir*0.3 + (0, 0.55, 0)` along
    /// `move_vec + dir*0.3` with the dog's own collisions excluded. On hit,
    /// clamps `move_vec` to `hit - from` (or `normal * 0.02` when squared length
    /// `< 0.0001`) and returns `true`.
    pub fn test_collision(
        &self,
        move_vec: &mut [f32; 3],
        backend: &mut impl DogCollisionBackend,
    ) -> bool {
        if !is_finite_vec3(*move_vec) || !is_finite_vec3(self.pos) {
            return false;
        }
        let dir = vec3_normalize_safe([move_vec[0], 0.0, move_vec[2]]);
        let from = vec3_add(vec3_add(self.pos, vec3_scale(dir, 0.3)), [0.0, 0.55, 0.0]);
        let to = vec3_add(*move_vec, vec3_scale(dir, 0.3));
        backend.dyn_set_next_coll_owner_mult(self.colls);
        let coll = backend.test_sphere_b(from, to, 0.27, DOG_DYNCOLLF_UPPER, 0);
        backend.dyn_clear_next_coll_owner();
        if let Some((hit, normal)) = coll {
            if is_finite_vec3(hit) && is_finite_vec3(normal) {
                let delta = vec3_sub(hit, from);
                if vec3_len_sq(delta) < 0.0001 {
                    *move_vec = vec3_scale(normal, 0.02);
                } else {
                    *move_vec = delta;
                }
                return true;
            }
        }
        false
    }

    /// Original `C_dog::ChooseNextCheckPoint` (`Game.exe` RVA `0x37950` /
    /// VA `0x437950`; `mafia-re` `game/actors/C_dog.cpp:996-1060`).
    ///
    /// Selects between the two most-aligned unblocked non-oneway `WEBF_WALK_AREA`
    /// connections from `self.node` (excluding `self.last_node`), or turns back
    /// to `self.last_node` if none exist, then updates the path (retrying once
    /// when already within `0.01` m horizontally).
    pub fn choose_next_checkpoint(&mut self, second: bool, backend: &mut impl DogAiBackend) {
        let Some(cur_node) = self.node else {
            return;
        };
        let conns = backend.web_node_conns(cur_node);
        let mut best: Option<(usize, f32)> = None;
        let mut next: Option<(usize, f32)> = None;

        for conn in conns {
            let to_idx = usize::from(conn.node);
            let Some(to_flags) = backend.web_node_flags(to_idx) else {
                continue;
            };
            let Some(to_pos) = backend.web_node_pos(to_idx) else {
                continue;
            };
            if (conn.flags & DOG_WEBF_ONEWAY) == 0
                && Some(to_idx) != self.last_node
                && (to_flags & DOG_WEBF_WALK_AREA) != 0
                && !self.is_blocked(u32::from(conn.node), backend)
            {
                let angle = vec3_angle_to_safe(self.dir, vec3_sub(to_pos, self.pos));
                match best {
                    None => {
                        best = Some((to_idx, angle));
                    }
                    Some((best_idx, best_angle)) => {
                        if angle < best_angle {
                            next = Some((best_idx, best_angle));
                            best = Some((to_idx, angle));
                        } else {
                            let replace_next = match next {
                                None => true,
                                Some((_, next_angle)) => angle < next_angle,
                            };
                            if replace_next {
                                next = Some((to_idx, angle));
                            }
                        }
                    }
                }
            }
        }

        match best {
            None => {
                if let Some(prev) = self.last_node {
                    let tmp = self.node;
                    self.node = Some(prev);
                    self.last_node = tmp;
                }
            }
            Some((best_idx, _)) => {
                self.last_node = self.node;
                let chosen = match next {
                    None => best_idx,
                    Some((next_idx, _)) => {
                        if !backend.rnd_u32(2).is_multiple_of(2) {
                            best_idx
                        } else {
                            next_idx
                        }
                    }
                };
                self.node = Some(chosen);
            }
        }

        if let Some(chosen_idx) = self.node {
            if let Some(node_pos) = backend.web_node_pos(chosen_idx) {
                let d = [self.pos[0] - node_pos[0], 0.0, self.pos[2] - node_pos[2]];
                if vec3_len(d) < 0.01 {
                    if !second {
                        self.choose_next_checkpoint(true, backend);
                    }
                } else {
                    self.update_path(node_pos, backend);
                }
            }
        }
    }

    /// Original `C_dog::IsBlocked` (`Game.exe` RVA `0x37c10` / VA `0x437c10`;
    /// `mafia-re` `game/actors/C_dog.cpp:1063-1078`).
    ///
    /// Returns `true` if an unexpired entry in `blocked_cons` blocks the
    /// undirected connection between `self.node` and `to`.
    pub fn is_blocked(&self, to: u32, backend: &impl DogAiBackend) -> bool {
        let Some(from_idx) = self.node else {
            return false;
        };
        let from = from_idx as u32;
        let now = backend.game_time();
        for bc in &self.blocked_cons {
            if bc.time > now
                && ((bc.node == to && bc.blocked_node == from)
                    || (bc.node == from && bc.blocked_node == to))
            {
                return true;
            }
        }
        false
    }

    /// Original `C_dog::ground` (`Game.exe` RVA `0x37cc0` / VA `0x437cc0`;
    /// `mafia-re` `game/actors/C_dog.cpp:1083-1099`).
    ///
    /// Every 200 ms (while alive), traces a vertical line from `pos + (0, 1, 0)`
    /// downward by `(0, -2.5, 0)` excluding `DYNCOLLF_TRACK | DYNCOLLF_LOWER` and
    /// the dog's own collisions, updating `pos` and `ground_normal` on hit.
    pub fn ground(&mut self, time: u32, backend: &mut impl DogCollisionBackend) -> bool {
        if self.state == DogState::Death {
            return false;
        }
        if !self.ground_timer.tick(time) {
            return false;
        }
        if !is_finite_vec3(self.pos) {
            self.ground_timer.reset(200);
            return false;
        }
        backend.set_step_actor(true);
        backend.dyn_set_next_coll_owner_mult(self.colls);
        let hit = backend.test_line_v(
            vec3_add(self.pos, [0.0, 1.0, 0.0]),
            [0.0, -2.5, 0.0],
            DOG_GROUND_COLL_FLAGS,
            0,
        );
        backend.dyn_clear_next_coll_owner();
        backend.set_step_actor(false);
        let landed = if let Some((hit_pos, normal)) = hit {
            if is_finite_vec3(hit_pos) {
                self.pos = hit_pos;
            }
            if is_finite_vec3(normal) {
                self.ground_normal = normal;
            }
            true
        } else {
            false
        };
        self.ground_timer.reset(200);
        landed
    }

    /// Original `C_dog::BloodStep` (`Game.exe` RVA `0x37fc0` / VA `0x437fc0`;
    /// `mafia-re` `game/actors/C_dog.cpp:1157-1195`).
    ///
    /// Maps animation step notes `1/2/4/5` to paw child frames `"v"/"p"/"n"/"j"`,
    /// decrements `track_steps` (clearing `bloody_paws` at zero), computes a
    /// division-guarded clamped alpha `(track_steps + 2) / track_steps_max`, and
    /// emits a `TRACK_TEXTURE_PAW` decal.
    pub fn blood_step(&mut self, note: u32, backend: &mut impl DogBloodStepBackend) -> bool {
        let foot_name = match note {
            DOG_NOTE_STEP_1 => "v",
            DOG_NOTE_STEP_2 => "p",
            DOG_NOTE_STEP_4 => "n",
            DOG_NOTE_STEP_5 => "j",
            _ => return false,
        };
        self.track_steps = self.track_steps.saturating_sub(1);
        if self.track_steps == 0 {
            self.bloody_paws = false;
        }
        let Some(foot) = backend.find_child_frame(self.frame, foot_name) else {
            return false;
        };
        let Some(foot_pos) = backend.frame_world_pos(foot) else {
            return false;
        };
        if !is_finite_vec3(foot_pos) {
            return false;
        }
        let world_dir = sanitize_vec3(backend.frame_world_dir(self.frame).unwrap_or(self.dir));
        let alpha = if self.track_steps_max == 0 {
            1.0
        } else {
            let raw = (f32::from(self.track_steps) + 2.0) / f32::from(self.track_steps_max);
            if raw.is_finite() {
                raw.clamp(0.0, 1.0)
            } else {
                1.0
            }
        };
        backend.create_track_effect(DogTrackEffect {
            pos: [foot_pos[0], foot_pos[1] + 0.3, foot_pos[2]],
            normal: [0.0, -1.0, 0.0],
            dir: world_dir,
            size: [0.05, 0.05, 0.5],
            roll: 0.0,
            texture: TRACK_TEXTURE_PAW,
            flag_a: false,
            alpha,
            flag_b: false,
            flag_c: false,
            frame: None,
        });
        true
    }

    /// Original `C_dog::InitSounds` (`Game.exe` RVA `0x38270` / VA `0x438270`;
    /// `mafia-re` `game/actors/C_dog.cpp:1198-1218`).
    ///
    /// Creates and initializes all 5 dog sound slots (releasing any pre-existing
    /// handle in a slot first so re-initialization never leaks).
    pub fn init_sounds(&mut self, backend: &mut impl DogSoundBackend) {
        for i in 0..DOG_NUM_SOUNDS {
            if let Some(existing) = self.sounds[i].take() {
                backend.release_sound(existing);
            }
            let created = backend.create_sound_frame();
            self.sounds[i] = created;
            if let Some(snd) = created {
                if !backend.construct_sound(snd, self.sound_ids[i]) {
                    backend.release_sound(snd);
                    self.sounds[i] = None;
                } else {
                    backend.sound_set_on(snd, false);
                    backend.sound_set_loop(snd, false);
                    backend.sound_link_to(snd, self.frame, 0);
                }
            }
        }
    }

    /// Original `C_dog::InitSound` (`Game.exe` RVA `0x382e0` / VA `0x4382e0`;
    /// `mafia-re` `game/actors/C_dog.cpp:1221-1241`).
    ///
    /// Initializes a single sound slot `index` (`0..5`), allocating a sound frame
    /// if missing, constructing from `sound_ids[index]`, or releasing on failure.
    pub fn init_sound(&mut self, index: usize, backend: &mut impl DogSoundBackend) {
        if index >= DOG_NUM_SOUNDS {
            return;
        }
        if self.sounds[index].is_none() {
            self.sounds[index] = backend.create_sound_frame();
        }
        if let Some(snd) = self.sounds[index] {
            if !backend.construct_sound(snd, self.sound_ids[index]) {
                backend.release_sound(snd);
                self.sounds[index] = None;
            } else {
                backend.sound_set_on(snd, false);
                backend.sound_set_loop(snd, false);
                backend.sound_link_to(snd, self.frame, 0);
            }
        }
    }

    /// Original `C_dog::ReleaseSounds` (`Game.exe` RVA `0x38380` / VA `0x438380`;
    /// `mafia-re` `game/actors/C_dog.cpp:1244-1254`).
    ///
    /// Releases every allocated sound frame and clears all 5 slots to `None`.
    pub fn release_sounds(&mut self, backend: &mut impl DogSoundBackend) {
        for slot in &mut self.sounds {
            if let Some(snd) = slot.take() {
                backend.release_sound(snd);
            }
        }
    }

    /// Original `C_dog::GetSound` (`Game.exe` RVA `0x383b0` / VA `0x4383b0`;
    /// `mafia-re` `game/actors/C_dog.cpp:1257-1266`).
    ///
    /// Lazily initializes sound slot `index` if empty and returns its handle, or
    /// `None` if `index >= 5` or construction failed.
    pub fn get_sound(
        &mut self,
        index: usize,
        backend: &mut impl DogSoundBackend,
    ) -> Option<SoundKey> {
        if index < DOG_NUM_SOUNDS {
            if self.sounds[index].is_none() {
                self.init_sound(index, backend);
            }
            return self.sounds[index];
        }
        None
    }

    /// Original `C_dog::StopSound` (`Game.exe` RVA `0x383f0` / VA `0x4383f0`;
    /// `mafia-re` `game/actors/C_dog.cpp:1269-1273`).
    ///
    /// Turns off sound slot `index` when in range and allocated.
    pub fn stop_sound(&self, index: usize, backend: &mut impl DogSoundBackend) {
        if index < DOG_NUM_SOUNDS {
            if let Some(snd) = self.sounds[index] {
                backend.sound_set_on(snd, false);
            }
        }
    }

    /// Original `C_dog::ReturnFromAttackAI` (`Game.exe` RVA `0x38410` /
    /// VA `0x438410`; `mafia-re` `game/actors/C_dog.cpp:1276-1285`).
    ///
    /// Fades out any extended animation, clears `enemy`, snaps `node` to the
    /// nearest web node, and chooses a random patrol action (`0..4`).
    pub fn return_from_attack_ai(&mut self, backend: &mut impl DogAiBackend) {
        if self.anim_machine.ext_on {
            del_extended_anim(&mut self.anim_machine, 4.0);
        }
        self.enemy = None;
        if let Some(near_node) = backend.web_get_near_node(self.pos, -1.0, DOG_WEB_NODES_ANY) {
            self.node = Some(near_node);
        }
        self.choose_action(DogState::Random, 4, backend);
    }

    /// Original `C_dog::TestEnemy` (`Game.exe` RVA `0x38480` / VA `0x438480`;
    /// `mafia-re` `game/actors/C_dog.cpp:1289-1336`).
    ///
    /// Resets `enemy_timer` to 2000 ms and checks if the live on-foot player is
    /// within close range (`< 5.0` m, chasing directly) or within `attack_range`
    /// with line-of-sight (`TestLineH`). Transitions to `Chase`, `Search` (when
    /// occluded with a prior target), or calls `ReturnFromAttackAI`.
    pub fn test_enemy(&mut self, backend: &mut impl DogAiBackend) -> bool {
        self.enemy_timer.reset(2000);
        if !is_finite_vec3(self.pos) || !is_finite_vec3(self.dir) || !self.attack_range.is_finite()
        {
            self.return_from_attack_ai(backend);
            return false;
        }
        if let Some(player) = backend.player_info() {
            if !player.in_car && !player.dead && is_finite_vec3(player.pos) {
                let from = vec3_add(
                    vec3_add(self.pos, vec3_scale(self.dir, 0.5)),
                    [0.0, 0.55, 0.0],
                );
                let d = vec3_add(vec3_sub(from, player.pos), [0.0, 1.5, 0.0]);
                let dist = vec3_len(d);
                if dist.is_finite() && dist < 5.0 {
                    self.enemy = Some(player.actor_id);
                    if self.update_path(player.pos, backend) {
                        if self.anim_machine.ext_on {
                            del_extended_anim(&mut self.anim_machine, 4.0);
                        }
                        self.choose_action(DogState::Chase, 0, backend);
                        return true;
                    }
                }
                if dist.is_finite() && dist < self.attack_range {
                    backend.dyn_set_next_coll_owner_mult(self.colls);
                    let blocked = backend
                        .test_line_h(from, d, DOG_DYNCOLLF_UPPER, 0)
                        .is_some();
                    backend.dyn_clear_next_coll_owner();
                    if blocked {
                        if self.enemy.is_some() {
                            self.choose_action(DogState::Search, 0, backend);
                            return true;
                        }
                    } else {
                        self.enemy = Some(player.actor_id);
                        if self.update_path(player.pos, backend) {
                            self.choose_action(DogState::Chase, 0, backend);
                            return true;
                        }
                    }
                }
            }
        }
        self.return_from_attack_ai(backend);
        false
    }

    /// Original `C_dog::UnblockPath` (`Game.exe` RVA `0x38760` / VA `0x438760`;
    /// `mafia-re` `game/actors/C_dog.cpp:1341-1366`).
    ///
    /// Destroys the current path, re-runs shortest-path wayfinding avoiding
    /// `blocked_cons`, initializes the first waypoint/special state, and advances
    /// `last_node`/`node` to the path's starting web node when valid.
    pub fn unblock_path(&mut self, backend: &mut impl DogAiBackend) -> bool {
        if let Some(old_path) = self.path.take() {
            backend.path_destroy(old_path);
        }
        if !is_finite_vec3(self.pos) || !is_finite_vec3(self.goal) {
            return false;
        }
        backend.wayfind_set_blocked_cons(&self.blocked_cons);
        backend.wayfind_find_shortest(
            self.pos,
            self.goal,
            DOG_WEBF_PEDESTRIAN | DOG_WEBF_WALK_AREA,
            true,
        );
        let Some(mut new_path) = backend.wayfind_get_optimal_path() else {
            return false;
        };
        backend.path_get_next_normal_waypoint(&mut new_path, self.pos, true);
        let result = backend.path_update_spec(&mut new_path, self.pos, true);
        if result == AIPATH_SPECIAL {
            backend.path_get_next_spec_waypoint(&mut new_path, self.pos);
        } else if result == AIPATH_BLOCKED {
            self.path = Some(new_path);
            return false;
        }
        if new_path.node_index >= 0 {
            let idx = new_path.node_index as usize;
            if idx < new_path.nodes.len() {
                let web_node = new_path.nodes[idx].web_node;
                if web_node >= 0 && backend.web_node_pos(web_node as usize).is_some() {
                    self.last_node = self.node;
                    self.node = Some(web_node as usize);
                }
            }
        }
        self.path = Some(new_path);
        true
    }

    /// Original `C_dog::UpdatePath` (`Game.exe` RVA `0x38870` / VA `0x438870`;
    /// `mafia-re` `game/actors/C_dog.cpp:1370-1395`).
    ///
    /// Sets `self.goal = new_goal`, computes a shortest path with `blocked_cons`,
    /// destroys the previous path, and primes the initial normal/special waypoint.
    pub fn update_path(&mut self, new_goal: [f32; 3], backend: &mut impl DogAiBackend) -> bool {
        if !is_finite_vec3(new_goal) || !is_finite_vec3(self.pos) {
            return false;
        }
        self.goal = new_goal;
        backend.wayfind_set_blocked_cons(&self.blocked_cons);
        backend.wayfind_find_shortest(
            self.pos,
            self.goal,
            DOG_WEBF_PEDESTRIAN | DOG_WEBF_WALK_AREA,
            true,
        );
        if let Some(old_path) = self.path.take() {
            backend.path_destroy(old_path);
        }
        let Some(mut new_path) = backend.wayfind_get_optimal_path() else {
            return false;
        };
        backend.path_get_next_normal_waypoint(&mut new_path, self.pos, true);
        let result = backend.path_update_spec(&mut new_path, self.pos, true);
        if result == AIPATH_SPECIAL {
            backend.path_get_next_spec_waypoint(&mut new_path, self.pos);
            self.path = Some(new_path);
            return true;
        }
        self.path = Some(new_path);
        result != AIPATH_BLOCKED
    }
}

fn is_finite_vec3(v: [f32; 3]) -> bool {
    v[0].is_finite() && v[1].is_finite() && v[2].is_finite()
}

fn sanitize_vec3(v: [f32; 3]) -> [f32; 3] {
    if is_finite_vec3(v) {
        v
    } else {
        [0.0, 0.0, 0.0]
    }
}

fn vec3_add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn vec3_sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn vec3_scale(v: [f32; 3], s: f32) -> [f32; 3] {
    if !is_finite_vec3(v) || !s.is_finite() {
        return [0.0, 0.0, 0.0];
    }
    [v[0] * s, v[1] * s, v[2] * s]
}

fn vec3_dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn vec3_len_sq(v: [f32; 3]) -> f32 {
    vec3_dot(v, v)
}

fn vec3_len(v: [f32; 3]) -> f32 {
    let sq = vec3_len_sq(v);
    if !sq.is_finite() || sq <= 0.0 {
        0.0
    } else {
        sq.sqrt()
    }
}

fn vec3_normalize_safe(v: [f32; 3]) -> [f32; 3] {
    if !is_finite_vec3(v) {
        return [0.0, 0.0, 0.0];
    }
    let len_sq = vec3_len_sq(v);
    if !len_sq.is_finite() || len_sq <= 1e-12 {
        return [0.0, 0.0, 0.0];
    }
    let inv = 1.0 / len_sq.sqrt();
    if !inv.is_finite() {
        return [0.0, 0.0, 0.0];
    }
    [v[0] * inv, v[1] * inv, v[2] * inv]
}

/// Safe counterpart of `S_vector::AngleTo` (`I3d_math.cpp:802-809`) with
/// division guard and `[-1.0, 1.0]` clamping before `acos`.
fn vec3_angle_to_safe(a: [f32; 3], b: [f32; 3]) -> f32 {
    if !is_finite_vec3(a) || !is_finite_vec3(b) {
        return 0.0;
    }
    let denom = vec3_len(a) * vec3_len(b);
    if !denom.is_finite() || denom < 1e-8 {
        return 0.0;
    }
    let cos_val = (vec3_dot(a, b) / denom).clamp(-1.0, 1.0);
    cos_val.acos()
}

/// Mirrors `AngleTo2` (`C_actor.cpp:1758-1768`): signed angular difference
/// `atan2(b.y, b.x) - atan2(a.y, a.x)` wrapped into `[-PI, PI]`.
fn angle_to_2d(a: [f32; 2], b: [f32; 2]) -> f32 {
    if !a[0].is_finite() || !a[1].is_finite() || !b[0].is_finite() || !b[1].is_finite() {
        return 0.0;
    }
    let aa = a[1].atan2(a[0]);
    let ab = b[1].atan2(b[0]);
    let mut angle = ab - aa;
    if angle < -PI {
        angle += 2.0 * PI;
    }
    if angle > PI {
        angle -= 2.0 * PI;
    }
    angle
}

/// Mirrors `RotateDir` (`C_actor.cpp:1773-1785`): rotates `(v.x, 0, v.z)` around
/// the Y axis by `angle` and normalizes safely.
fn rotate_dir_y(v: [f32; 3], angle: f32) -> [f32; 3] {
    if !is_finite_vec3(v) || !angle.is_finite() {
        return [0.0, 0.0, 0.0];
    }
    let (s, c) = angle.sin_cos();
    vec3_normalize_safe([v[0] * c - v[2] * s, 0.0, v[0] * s + v[2] * c])
}

/// Anti-OOM, bounds, and finiteness check for `.tck` payloads before decoding.
fn validate_tck_payload(path: &str, bytes: &[u8]) -> Result<(), String> {
    if bytes.len() > MAX_DOG_TCK_FILE_BYTES {
        return Err(format!(
            "{path}: file length {} exceeds anti-OOM limit {MAX_DOG_TCK_FILE_BYTES}",
            bytes.len()
        ));
    }
    if bytes.len() < 4 {
        return Err(format!("{path}: truncated TCK version header"));
    }
    let version = i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    if version != TCK_VERSION {
        return Ok(());
    }
    // Header: version (4) + start_pos (12) + end_pos (12) + length (4) + key_time (4) + pos_count (4)
    if bytes.len() < 40 {
        return Err(format!(
            "{path}: truncated TCK v4 header ({} bytes)",
            bytes.len()
        ));
    }
    // Verify start_pos and end_pos floats (offsets 4..28) are finite.
    for offset in (4..28).step_by(4) {
        let val = f32::from_le_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ]);
        if !val.is_finite() {
            return Err(format!(
                "{path}: non-finite header float at offset {offset}"
            ));
        }
    }
    let pos_count = u32::from_le_bytes([bytes[36], bytes[37], bytes[38], bytes[39]]);
    if pos_count > MAX_DOG_TCK_KEYS {
        return Err(format!(
            "{path}: position key count {pos_count} exceeds anti-OOM limit {MAX_DOG_TCK_KEYS}"
        ));
    }
    let pos_bytes = (pos_count as usize)
        .checked_mul(12)
        .ok_or_else(|| format!("{path}: position section byte count overflow"))?;
    let dir_count_offset = 40usize
        .checked_add(pos_bytes)
        .ok_or_else(|| format!("{path}: direction header offset overflow"))?;
    let dir_data_offset = dir_count_offset
        .checked_add(4)
        .ok_or_else(|| format!("{path}: direction data offset overflow"))?;
    if dir_data_offset > bytes.len() {
        return Err(format!(
            "{path}: truncated position keys (need {dir_data_offset} bytes, have {})",
            bytes.len()
        ));
    }
    for offset in (40..dir_count_offset).step_by(4) {
        let val = f32::from_le_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ]);
        if !val.is_finite() {
            return Err(format!(
                "{path}: non-finite position float at offset {offset}"
            ));
        }
    }
    let dir_count = u32::from_le_bytes([
        bytes[dir_count_offset],
        bytes[dir_count_offset + 1],
        bytes[dir_count_offset + 2],
        bytes[dir_count_offset + 3],
    ]);
    if dir_count > MAX_DOG_TCK_KEYS {
        return Err(format!(
            "{path}: direction key count {dir_count} exceeds anti-OOM limit {MAX_DOG_TCK_KEYS}"
        ));
    }
    let dir_bytes = (dir_count as usize)
        .checked_mul(12)
        .ok_or_else(|| format!("{path}: direction section byte count overflow"))?;
    let total_end = dir_data_offset
        .checked_add(dir_bytes)
        .ok_or_else(|| format!("{path}: total payload size overflow"))?;
    if total_end > bytes.len() {
        return Err(format!(
            "{path}: truncated direction keys (need {total_end} bytes, have {})",
            bytes.len()
        ));
    }
    for offset in (dir_data_offset..total_end).step_by(4) {
        let val = f32::from_le_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ]);
        if !val.is_finite() {
            return Err(format!(
                "{path}: non-finite direction float at offset {offset}"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animation_set_store::AnimationSetArena;
    use crate::script_scheduler::FrameReferenceId;
    use std::collections::{BTreeMap, HashMap, VecDeque};

    fn make_tck_bytes(version: i32, positions: &[[f32; 3]], directions: &[[f32; 3]]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&version.to_le_bytes());
        for f in [0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0] {
            out.extend_from_slice(&f.to_le_bytes());
        }
        out.extend_from_slice(&500_i32.to_le_bytes()); // length
        out.extend_from_slice(&50_i32.to_le_bytes()); // key_time
        out.extend_from_slice(&(positions.len() as u32).to_le_bytes());
        for p in positions {
            for f in p {
                out.extend_from_slice(&f.to_le_bytes());
            }
        }
        out.extend_from_slice(&(directions.len() as u32).to_le_bytes());
        for d in directions {
            for f in d {
                out.extend_from_slice(&f.to_le_bytes());
            }
        }
        out
    }

    #[derive(Default)]
    struct MockSoundBackend {
        next_key: u32,
        fail_create: bool,
        fail_construct_ids: Vec<i32>,
        live: Vec<SoundKey>,
        released: Vec<SoundKey>,
        on_events: Vec<(SoundKey, bool)>,
        loop_events: Vec<(SoundKey, bool)>,
        linked: Vec<(SoundKey, Option<FrameKey>, u32)>,
    }

    impl DogSoundBackend for MockSoundBackend {
        fn create_sound_frame(&mut self) -> Option<SoundKey> {
            if self.fail_create {
                return None;
            }
            self.next_key += 1;
            let key = SoundKey::for_test(
                FrameKey(self.next_key),
                FrameReferenceId::from_existing(self.next_key),
            );
            self.live.push(key);
            Some(key)
        }

        fn construct_sound(&mut self, _sound: SoundKey, sound_id: i32) -> bool {
            !self.fail_construct_ids.contains(&sound_id)
        }

        fn release_sound(&mut self, sound: SoundKey) {
            self.live.retain(|&k| k != sound);
            self.released.push(sound);
        }

        fn sound_set_on(&mut self, sound: SoundKey, on: bool) {
            self.on_events.push((sound, on));
        }

        fn sound_set_loop(&mut self, sound: SoundKey, looping: bool) {
            self.loop_events.push((sound, looping));
        }

        fn sound_link_to(&mut self, sound: SoundKey, parent: Option<FrameKey>, flags: u32) {
            self.linked.push((sound, parent, flags));
        }
    }

    #[derive(Default)]
    struct MockHeadBackend {
        create_model: Option<FrameKey>,
        open_ok: bool,
        f_child: Option<FrameKey>,
        f_pos: [f32; 3],
        f_dir: [f32; 3],
        spawn_ok: bool,
        scaled: Vec<(FrameKey, [f32; 3])>,
        pos_set: Vec<(FrameKey, [f32; 3])>,
        dir_set: Vec<(FrameKey, [f32; 3], f32)>,
        unlinked: Vec<FrameKey>,
        sector_set: Vec<FrameKey>,
        released: Vec<FrameKey>,
        spawned: Vec<(FrameKey, DogThingBox, DogDropItem)>,
    }

    impl DogHeadBackend for MockHeadBackend {
        fn create_model_frame(&mut self) -> Option<FrameKey> {
            self.create_model
        }
        fn open_model(&mut self, _model: FrameKey, filename: &str) -> bool {
            assert_eq!(filename, DOG_HEAD_MODEL);
            self.open_ok
        }
        fn find_child_frame(&self, _parent: Option<FrameKey>, name: &str) -> Option<FrameKey> {
            if name == "f" {
                self.f_child
            } else {
                None
            }
        }
        fn set_frame_scale(&mut self, frame: FrameKey, scale: [f32; 3]) {
            self.scaled.push((frame, scale));
        }
        fn update_frame(&mut self, _frame: FrameKey) {}
        fn frame_world_pos(&self, _frame: FrameKey) -> Option<[f32; 3]> {
            Some(self.f_pos)
        }
        fn frame_dir(&self, _frame: FrameKey) -> Option<[f32; 3]> {
            Some(self.f_dir)
        }
        fn set_frame_pos(&mut self, frame: FrameKey, pos: [f32; 3]) {
            self.pos_set.push((frame, pos));
        }
        fn set_frame_dir(&mut self, frame: FrameKey, dir: [f32; 3], roll: f32) {
            self.dir_set.push((frame, dir, roll));
        }
        fn link_frame(&mut self, frame: FrameKey, parent: Option<FrameKey>, _flags: u32) {
            if parent.is_none() {
                self.unlinked.push(frame);
            }
        }
        fn set_frame_sector(&mut self, frame: FrameKey) {
            self.sector_set.push(frame);
        }
        fn release_frame(&mut self, frame: FrameKey) {
            self.released.push(frame);
        }
        fn spawn_drop_in_weapon(
            &mut self,
            head: FrameKey,
            thing_box: DogThingBox,
            item: DogDropItem,
        ) -> bool {
            self.spawned.push((head, thing_box, item));
            self.spawn_ok
        }
    }

    #[derive(Default)]
    struct MockDeathBackend {
        erased: Vec<DynamicCollisionKey>,
        body_frame: Option<FrameKey>,
        lightness_removed: Vec<Option<FrameKey>>,
    }

    impl DogDeathBackend for MockDeathBackend {
        fn dyn_erase(&mut self, coll: DynamicCollisionKey) {
            self.erased.push(coll);
        }
        fn find_child_frame(&self, _parent: Option<FrameKey>, name: &str) -> Option<FrameKey> {
            if name == "body" {
                self.body_frame
            } else {
                None
            }
        }
        fn lightness_del(&mut self, frame: Option<FrameKey>) {
            self.lightness_removed.push(frame);
        }
    }

    #[derive(Default)]
    struct MockBloodBackend {
        feet: BTreeMap<&'static str, (FrameKey, [f32; 3])>,
        world_dir: [f32; 3],
        effects: Vec<DogTrackEffect>,
    }

    impl DogBloodStepBackend for MockBloodBackend {
        fn find_child_frame(&self, _parent: Option<FrameKey>, name: &str) -> Option<FrameKey> {
            self.feet.get(name).map(|(k, _)| *k)
        }
        fn frame_world_pos(&self, frame: FrameKey) -> Option<[f32; 3]> {
            self.feet
                .values()
                .find(|(k, _)| *k == frame)
                .map(|(_, p)| *p)
        }
        fn frame_world_dir(&self, _frame: Option<FrameKey>) -> Option<[f32; 3]> {
            Some(self.world_dir)
        }
        fn create_track_effect(&mut self, effect: DogTrackEffect) {
            self.effects.push(effect);
        }
    }

    #[derive(Default)]
    struct MockAnimBackend {
        requests: Vec<DogSetAnimRequest>,
    }

    impl DogAnimBackend for MockAnimBackend {
        fn set_anim(&mut self, request: DogSetAnimRequest) {
            self.requests.push(request);
        }
    }

    type BloodCall = ([f32; 3], [f32; 3], f32, i32, bool);

    #[derive(Default)]
    struct MockAiBackend {
        sound: MockSoundBackend,
        time: u32,
        effects: i32,
        rng_values: VecDeque<u32>,
        near_node: Option<usize>,
        web_nodes: Vec<([f32; 3], u16, Vec<DogWebConn>)>,
        actors_by_name: BTreeMap<String, ActorReferenceId>,
        door_states: HashMap<ActorReferenceId, u32>,
        actor_positions: HashMap<ActorReferenceId, [f32; 3]>,
        player: Option<DogPlayerSnapshot>,
        frame_pos: Option<[f32; 3]>,
        blood_calls: Vec<BloodCall>,
        anim_sets: AnimationSetArena,
        ext_anim_end_time: u32,
        released_anim_sets: Vec<AnimationSetKey>,
        sphere_hit: Option<([f32; 3], [f32; 3])>,
        line_v_hit: Option<([f32; 3], [f32; 3])>,
        line_h_hit: Option<[f32; 3]>,
        step_actor_log: Vec<bool>,
        coll_owner_active: bool,
        wayfind_calls: Vec<([f32; 3], [f32; 3], u16, bool)>,
        wayfind_blocked_count: usize,
        optimal_paths: VecDeque<Option<DogPath>>,
        destroyed_paths: usize,
        update_spec_results: VecDeque<i32>,
        next_normal_states: VecDeque<i32>,
        next_spec_states: VecDeque<i32>,
        normal_wp_calls: usize,
        spec_wp_calls: usize,
    }

    impl DogSoundBackend for MockAiBackend {
        fn create_sound_frame(&mut self) -> Option<SoundKey> {
            self.sound.create_sound_frame()
        }
        fn construct_sound(&mut self, sound: SoundKey, sound_id: i32) -> bool {
            self.sound.construct_sound(sound, sound_id)
        }
        fn release_sound(&mut self, sound: SoundKey) {
            self.sound.release_sound(sound);
        }
        fn sound_set_on(&mut self, sound: SoundKey, on: bool) {
            self.sound.sound_set_on(sound, on);
        }
        fn sound_set_loop(&mut self, sound: SoundKey, looping: bool) {
            self.sound.sound_set_loop(sound, looping);
        }
        fn sound_link_to(&mut self, sound: SoundKey, parent: Option<FrameKey>, flags: u32) {
            self.sound.sound_link_to(sound, parent, flags);
        }
    }

    impl DogCollisionBackend for MockAiBackend {
        fn set_step_actor(&mut self, active: bool) {
            self.step_actor_log.push(active);
        }
        fn dyn_set_next_coll_owner_mult(&mut self, _colls: [Option<DynamicCollisionKey>; 2]) {
            self.coll_owner_active = true;
        }
        fn dyn_clear_next_coll_owner(&mut self) {
            self.coll_owner_active = false;
        }
        fn test_sphere_b(
            &mut self,
            _from: [f32; 3],
            _dir: [f32; 3],
            _radius: f32,
            _flags: u32,
            _extra: u32,
        ) -> Option<([f32; 3], [f32; 3])> {
            self.sphere_hit
        }
        fn test_line_v(
            &mut self,
            _from: [f32; 3],
            _dir: [f32; 3],
            _flags: u32,
            _extra: u32,
        ) -> Option<([f32; 3], [f32; 3])> {
            self.line_v_hit
        }
        fn test_line_h(
            &mut self,
            _from: [f32; 3],
            _dir: [f32; 3],
            _flags: u32,
            _extra: u32,
        ) -> Option<[f32; 3]> {
            self.line_h_hit
        }
    }

    impl DogAiBackend for MockAiBackend {
        fn game_time(&self) -> u32 {
            self.time
        }
        fn game_effects(&self) -> i32 {
            self.effects
        }
        fn rnd_u32(&mut self, _bound: u32) -> u32 {
            self.rng_values.pop_front().unwrap_or(0)
        }
        fn web_get_near_node(&self, _pos: [f32; 3], _max_dist: f32, _flags: u16) -> Option<usize> {
            self.near_node
        }
        fn web_node_pos(&self, index: usize) -> Option<[f32; 3]> {
            self.web_nodes.get(index).map(|(p, _, _)| *p)
        }
        fn web_node_flags(&self, index: usize) -> Option<u16> {
            self.web_nodes.get(index).map(|(_, f, _)| *f)
        }
        fn web_node_conns(&self, index: usize) -> Vec<DogWebConn> {
            self.web_nodes
                .get(index)
                .map(|(_, _, c)| c.clone())
                .unwrap_or_default()
        }
        fn find_actor_by_name(&self, name: &str) -> Option<ActorReferenceId> {
            self.actors_by_name.get(name).copied()
        }
        fn door_state(&self, actor: ActorReferenceId) -> Option<u32> {
            self.door_states.get(&actor).copied()
        }
        fn actor_pos(&self, actor: ActorReferenceId) -> Option<[f32; 3]> {
            self.actor_positions.get(&actor).copied()
        }
        fn player_info(&self) -> Option<DogPlayerSnapshot> {
            self.player
        }
        fn frame_world_pos(&self, _frame: Option<FrameKey>) -> Option<[f32; 3]> {
            self.frame_pos
        }
        fn add_blood(
            &mut self,
            pos: [f32; 3],
            dir: [f32; 3],
            scale: f32,
            kind: i32,
            permanent: bool,
        ) {
            self.blood_calls.push((pos, dir, scale, kind, permanent));
        }
        fn create_anim_set(&mut self, _name: &str) -> Option<AnimationSetKey> {
            Some(self.anim_sets.create())
        }
        fn release_anim_set(&mut self, key: AnimationSetKey) {
            self.released_anim_sets.push(key);
        }
        fn anim_set_end_time(&self, _key: AnimationSetKey) -> Option<u32> {
            Some(self.ext_anim_end_time)
        }
        fn wayfind_set_blocked_cons(&mut self, blocked: &[DogBlockedCon]) {
            self.wayfind_blocked_count = blocked.len();
        }
        fn wayfind_find_shortest(
            &mut self,
            from: [f32; 3],
            to: [f32; 3],
            flags: u16,
            allow_partial: bool,
        ) {
            self.wayfind_calls.push((from, to, flags, allow_partial));
        }
        fn wayfind_get_optimal_path(&mut self) -> Option<DogPath> {
            self.optimal_paths.pop_front().flatten()
        }
        fn path_destroy(&mut self, _path: DogPath) {
            self.destroyed_paths += 1;
        }
        fn path_update_spec(&mut self, _path: &mut DogPath, _pos: [f32; 3], _force: bool) -> i32 {
            self.update_spec_results
                .pop_front()
                .unwrap_or(AIPATH_NORMAL)
        }
        fn path_get_next_normal_waypoint(
            &mut self,
            path: &mut DogPath,
            _pos: [f32; 3],
            _find: bool,
        ) {
            if let Some(st) = self.next_normal_states.pop_front() {
                path.state = st;
            }
        }
        fn path_get_normal_waypoint(&mut self, path: &mut DogPath, _pos: [f32; 3]) {
            self.normal_wp_calls += 1;
            path.state = AIPATH_NORMAL;
        }
        fn path_get_next_spec_waypoint(&mut self, path: &mut DogPath, _pos: [f32; 3]) {
            self.spec_wp_calls += 1;
            if let Some(st) = self.next_spec_states.pop_front() {
                path.state = st;
            }
        }
    }

    #[test]
    fn constructor_sets_exact_native_defaults() {
        let dog = DogActor::new();
        assert_eq!(dog.actor_type, ACTOR_DOG);
        assert_eq!(dog.walk_speed, 1.0);
        assert_eq!(dog.run_speed, 5.5);
        assert_eq!(dog.acceleration, 4.0);
        assert_eq!(dog.speed, 0.0);
        assert_eq!(dog.node, None);
        assert_eq!(dog.attack_range, 20.0);
        assert!(dog.aggressive);
        assert_eq!(dog.anim, DOGANIM_BREATH);
        assert_eq!(dog.next_anim, DOGANIM_BREATH);
        assert!(!dog.anim_once);
        assert!(!dog.anim_use_track);
        assert_eq!(dog.ext_anim, None);
        assert_eq!(dog.anim_timer.period, 0);
        assert_eq!(dog.max_energy, 100.0);
        assert_eq!(dog.unknown_d8, 0);
        assert_eq!(dog.state, DogState::Idle);
        assert_eq!(dog.sound_ids, [0x7f, 0x7f, 0x7e, 0x81, 0x80]);
        assert_eq!(dog.sounds, [None; 5]);
        assert_eq!(dog.goal, [0.0, 0.0, 0.0]);
        assert_eq!(dog.damage, 40.0);
        assert_eq!(dog.enemy_timer.period, 1000);
        assert_eq!(dog.path, None);
        assert_eq!(dog.enemy, None);
        assert_eq!(dog.blood_timer.period, 2000);
        assert_eq!(dog.blood_drops, 10);
        assert_eq!(dog.colls, [None, None]);
        assert!(!dog.bloody_paws);
        assert_eq!(dog.track_steps_max, 10);
        assert_eq!(dog.track_steps, 10);
        assert_eq!(dog.idle_timer.period, 0);
        assert!(!dog.destroyed);
    }

    #[test]
    fn destructor_and_scalar_deleting_destructor_clean_resources() {
        let mut sound = MockSoundBackend::default();
        let mut dog = DogActor::new();
        dog.init_sounds(&mut sound);
        dog.blocked_cons.push(DogBlockedCon::default());
        assert_eq!(sound.live.len(), DOG_NUM_SOUNDS);

        assert!(!dog.scalar_deleting_destructor(0, &mut sound));
        assert!(dog.destroyed);
        assert!(dog.blocked_cons.is_empty());
        assert!(sound.live.is_empty());
        assert_eq!(sound.released.len(), DOG_NUM_SOUNDS);

        let mut dog2 = DogActor::new();
        dog2.init_sound(0, &mut sound);
        assert!(dog2.scalar_deleting_destructor(1, &mut sound));
        assert!(dog2.destroyed);
        assert!(sound.live.is_empty());
    }

    #[test]
    fn load_tck_loads_all_three_and_enforces_anti_oom_bounds() {
        let mut tracks = AnimationTracks::default();
        let valid = make_tck_bytes(TCK_VERSION, &[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]], &[]);
        let mut requested = Vec::new();
        let mut open = |path: &str| -> Result<Option<Vec<u8>>, String> {
            requested.push(path.to_string());
            Ok(Some(valid.clone()))
        };
        let ids = DogActor::load_tck(&mut tracks, &mut open).expect("valid tracks");
        assert_eq!(ids, [0, 1, 2]);
        assert_eq!(
            requested,
            vec![
                "anims\\DturnL.tck",
                "anims\\DturnR.tck",
                "anims\\Ddeath.tck"
            ]
        );

        // Anti-OOM huge key count rejected before allocation.
        let mut bad_tracks = AnimationTracks::default();
        let mut bogus = make_tck_bytes(TCK_VERSION, &[], &[]);
        bogus[36..40].copy_from_slice(&(MAX_DOG_TCK_KEYS + 1).to_le_bytes());
        let mut open_bogus =
            |_path: &str| -> Result<Option<Vec<u8>>, String> { Ok(Some(bogus.clone())) };
        let err = DogActor::load_tck(&mut bad_tracks, &mut open_bogus).unwrap_err();
        assert!(err.contains("anti-OOM"));

        // Non-finite float rejected.
        let mut nan_tracks = AnimationTracks::default();
        let nan_bytes = make_tck_bytes(TCK_VERSION, &[[f32::NAN, 0.0, 0.0]], &[]);
        let mut open_nan =
            |_path: &str| -> Result<Option<Vec<u8>>, String> { Ok(Some(nan_bytes.clone())) };
        assert!(DogActor::load_tck(&mut nan_tracks, &mut open_nan).is_err());

        // Version mismatch returns -1 cleanly.
        let mut ver_tracks = AnimationTracks::default();
        let old_ver = make_tck_bytes(3, &[], &[]);
        let mut open_ver =
            |_path: &str| -> Result<Option<Vec<u8>>, String> { Ok(Some(old_ver.clone())) };
        assert_eq!(
            DogActor::load_tck(&mut ver_tracks, &mut open_ver).unwrap(),
            [-1, -1, -1]
        );
    }

    #[test]
    fn lose_head_scales_child_spawns_weapon_and_releases_on_failure() {
        let mut dog = DogActor::new();
        dog.frame = Some(FrameKey(10));
        let mut backend = MockHeadBackend {
            create_model: Some(FrameKey(99)),
            open_ok: true,
            f_child: Some(FrameKey(11)),
            f_pos: [1.0, 2.0, 3.0],
            f_dir: [0.0, 0.0, 1.0],
            spawn_ok: true,
            ..Default::default()
        };
        assert!(dog.lose_head([2.0, 1.0, 0.0], &mut backend));
        assert_eq!(backend.scaled, vec![(FrameKey(11), [0.01, 0.01, 0.01])]);
        assert_eq!(backend.spawned.len(), 1);
        assert_eq!(backend.spawned[0].1.weight, 5.0);
        assert_eq!(backend.spawned[0].1.friction, 0.45);
        assert_eq!(backend.spawned[0].1.velocity, [10.0, 5.0, 0.0]);
        assert_eq!(backend.spawned[0].2.id, GAMEITEM_DOG_HEAD);
        assert!(backend.released.is_empty());

        // Spawn failure must release head model (no leak) and NaN hit_dir is sanitized.
        backend.spawn_ok = false;
        assert!(!dog.lose_head([f32::NAN, 1.0, 0.0], &mut backend));
        assert_eq!(backend.spawned[1].1.velocity, [0.0, 0.0, 0.0]);
        assert_eq!(backend.released, vec![FrameKey(99)]);

        // Missing "f" child releases head cleanly.
        backend.f_child = None;
        backend.released.clear();
        assert!(!dog.lose_head([1.0, 0.0, 0.0], &mut backend));
        assert_eq!(backend.released, vec![FrameKey(99)]);
    }

    #[test]
    fn death_erases_colls_and_removes_body_lightness() {
        let mut dog = DogActor::new();
        let actor = ActorReferenceId::from_existing(7);
        dog.colls = [
            Some(DynamicCollisionKey::Actor { actor, slot: 0 }),
            Some(DynamicCollisionKey::Actor { actor, slot: 1 }),
        ];
        let mut backend = MockDeathBackend {
            body_frame: Some(FrameKey(42)),
            ..Default::default()
        };
        dog.death(&mut backend);
        assert_eq!(dog.colls, [None, None]);
        assert_eq!(backend.erased.len(), 2);
        assert_eq!(backend.lightness_removed, vec![Some(FrameKey(42))]);
    }

    #[test]
    fn ai_turn_rotates_snaps_and_guards_degenerate_inputs() {
        let mut dog = DogActor::new();
        dog.pos = [0.0, 0.0, 0.0];
        dog.move_dir = [1.0, 0.0, 0.0];

        // 90 deg away, small dt (100 ms -> 0.4 rad): not yet facing (< 20 deg).
        assert!(!dog.ai_turn(100, [0.0, 0.0, 10.0]));
        assert!(dog.move_dir[2] > 0.35);
        assert!((vec3_len(dog.move_dir) - 1.0).abs() < 1e-4);

        // Large dt overshoots remaining angle and snaps cleanly.
        assert!(dog.ai_turn(1000, [0.0, 0.0, 10.0]));
        assert!((dog.move_dir[0]).abs() < 1e-5);
        assert!((dog.move_dir[2] - 1.0).abs() < 1e-5);

        // Coincident target & NaN guard.
        assert!(dog.ai_turn(100, [0.0, 5.0, 0.0]));
        assert!(!dog.ai_turn(100, [f32::NAN, 0.0, 1.0]));
    }

    #[test]
    fn ai_walk_run_moves_accelerates_clamps_and_handles_arrival() {
        let mut dog = DogActor::new();
        dog.state = DogState::Walk;
        dog.move_dir = [0.0, 0.0, 1.0];
        dog.speed = 0.5;
        let mut backend = MockAiBackend::default();

        // Far target: advances and accelerates toward walk_speed (1.0).
        assert!(!dog.ai_walk_run(200, [0.0, 0.0, 10.0], &mut backend));
        assert_eq!(dog.next_anim, DOGANIM_WALK);
        assert!((dog.pos[2] - 0.1).abs() < 1e-5);
        assert!((dog.speed - 1.0).abs() < 1e-5);

        // Close target (within step + 0.3): snaps horizontally and returns true.
        assert!(dog.ai_walk_run(100, [0.0, 5.0, 0.35], &mut backend));
        assert!((dog.pos[2] - 0.35).abs() < 1e-5);
        assert_eq!(dog.pos[1], 0.0);
    }

    #[test]
    fn test_collision_clamps_move_and_uses_normal_for_tiny_delta() {
        let mut dog = DogActor::new();
        dog.pos = [0.0, 0.0, 0.0];
        let mut backend = MockAiBackend {
            sphere_hit: Some(([0.0, 0.55, 0.8], [0.0, 0.0, -1.0])),
            ..Default::default()
        };
        let mut mv = [0.0, 0.0, 1.0];
        assert!(dog.test_collision(&mut mv, &mut backend));
        assert!(!backend.coll_owner_active);
        assert!((mv[2] - 0.5).abs() < 1e-5);

        // Tiny delta falls back to normal * 0.02.
        backend.sphere_hit = Some(([0.0, 0.55, 0.3001], [0.0, 0.0, -1.0]));
        let mut mv2 = [0.0, 0.0, 1.0];
        assert!(dog.test_collision(&mut mv2, &mut backend));
        assert!((mv2[2] + 0.02).abs() < 1e-5);
    }

    #[test]
    fn ground_respects_timer_death_state_and_updates_pos_and_normal() {
        let mut dog = DogActor::new();
        dog.pos = [1.0, 2.0, 3.0];
        let mut backend = MockAiBackend {
            line_v_hit: Some(([1.0, 0.5, 3.0], [0.0, 0.9, 0.1])),
            ..Default::default()
        };

        // 150 ms <= 200 ms period: does not trace yet.
        assert!(!dog.ground(150, &mut backend));
        assert_eq!(dog.pos, [1.0, 2.0, 3.0]);

        // +60 ms -> 210 > 200: traces and lands.
        assert!(dog.ground(60, &mut backend));
        assert_eq!(dog.pos, [1.0, 0.5, 3.0]);
        assert_eq!(dog.ground_normal, [0.0, 0.9, 0.1]);
        assert_eq!(backend.step_actor_log, vec![true, false]);
        assert!(!backend.coll_owner_active);

        // Dead dog never grounds.
        dog.state = DogState::Death;
        assert!(!dog.ground(500, &mut backend));
    }

    #[test]
    fn blood_step_maps_notes_guards_div_zero_and_clears_bloody_paws() {
        let mut dog = DogActor::new();
        dog.bloody_paws = true;
        dog.track_steps = 1;
        dog.track_steps_max = 0; // division-by-zero edge case
        let mut backend = MockBloodBackend {
            world_dir: [0.0, 0.0, 1.0],
            ..Default::default()
        };
        backend.feet.insert("v", (FrameKey(1), [1.0, 0.0, 2.0]));
        backend.feet.insert("p", (FrameKey(2), [2.0, 0.0, 2.0]));
        backend.feet.insert("n", (FrameKey(3), [3.0, 0.0, 2.0]));
        backend.feet.insert("j", (FrameKey(4), [4.0, 0.0, 2.0]));

        assert!(dog.blood_step(DOG_NOTE_STEP_1, &mut backend));
        assert!(!dog.bloody_paws);
        assert_eq!(dog.track_steps, 0);
        assert_eq!(backend.effects.len(), 1);
        assert_eq!(backend.effects[0].alpha, 1.0);
        assert_eq!(backend.effects[0].pos, [1.0, 0.3, 2.0]);
        assert_eq!(backend.effects[0].texture, TRACK_TEXTURE_PAW);

        // Unknown note safely ignored.
        assert!(!dog.blood_step(99, &mut backend));
        assert_eq!(backend.effects.len(), 1);

        // Normal fade alpha calculation.
        dog.track_steps = 5;
        dog.track_steps_max = 10;
        assert!(dog.blood_step(DOG_NOTE_STEP_5, &mut backend));
        assert!((backend.effects[1].alpha - 0.6).abs() < 1e-5);
    }

    #[test]
    fn sound_lifecycle_handles_failures_reinit_and_bounds() {
        let mut dog = DogActor::new();
        let mut backend = MockSoundBackend {
            fail_construct_ids: vec![0x7e], // slot 2 fails
            ..Default::default()
        };

        dog.init_sounds(&mut backend);
        assert!(dog.sounds[0].is_some());
        assert!(dog.sounds[1].is_some());
        assert!(dog.sounds[2].is_none());
        assert!(dog.sounds[3].is_some());
        assert!(dog.sounds[4].is_some());
        assert_eq!(backend.live.len(), 4);
        assert_eq!(backend.released.len(), 1);

        // Re-running init_sounds releases old handles before creating new ones (0 leaks).
        backend.fail_construct_ids.clear();
        dog.init_sounds(&mut backend);
        assert_eq!(backend.live.len(), 5);

        // Out-of-bounds index safely ignored.
        dog.init_sound(99, &mut backend);
        assert_eq!(dog.get_sound(99, &mut backend), None);
        dog.stop_sound(99, &mut backend);

        // StopSound turns off slot 0.
        let s0 = dog.get_sound(0, &mut backend).unwrap();
        backend.on_events.clear();
        dog.stop_sound(0, &mut backend);
        assert_eq!(backend.on_events, vec![(s0, false)]);

        // ReleaseSounds empties all slots, then GetSound lazily re-creates slot 3.
        dog.release_sounds(&mut backend);
        assert!(backend.live.is_empty());
        assert!(dog.get_sound(3, &mut backend).is_some());
        assert_eq!(backend.live.len(), 1);
    }

    #[test]
    fn set_anim_maps_all_13_animations_and_skips_redundant_calls() {
        let mut dog = DogActor::new();
        let mut backend = MockAnimBackend::default();

        // Same anim -> no-op.
        assert!(!dog.set_anim(0.0, &mut backend));
        assert!(backend.requests.is_empty());

        let expected = [
            (DOGANIM_WALK, "Dwalk.i3d"),
            (DOGANIM_RUN, "Drun.i3d"),
            (DOGANIM_SIT, "Dsit.i3d"),
            (DOGANIM_STAND, "Dstand.i3d"),
            (DOGANIM_HIT, "Dhit.I3D"),
            (DOGANIM_DEATH, "Ddeath.I3D"),
            (DOGANIM_SITTING, "Dsitting.i3d"),
            (DOGANIM_BARK1, "Dbark1.i3d"),
            (DOGANIM_TURN_L, "DturnL.I3D"),
            (DOGANIM_TURN_R, "DturnR.I3D"),
            (DOGANIM_ATTACK, "Datack.I3D"),
            (DOGANIM_DRB, "Ddrb.I3D"),
            (DOGANIM_BREATH, "Dbreath.i3d"),
        ];
        for (id, name) in expected {
            dog.next_anim = id;
            assert!(dog.set_anim(f32::NAN, &mut backend));
            let last = backend.requests.last().unwrap();
            assert_eq!(last.name, name);
            assert_eq!(last.start, 0.0);
            assert_eq!(last.speed, 4.0);
            assert_eq!(last.id, u32::MAX);
        }
    }

    #[test]
    fn is_blocked_and_choose_next_checkpoint_respect_flags_and_blocks() {
        let mut dog = DogActor::new();
        dog.pos = [0.0, 0.0, 0.0];
        dog.dir = [0.0, 0.0, 1.0];
        dog.node = Some(0);
        dog.blocked_cons.push(DogBlockedCon {
            node: 0,
            blocked_node: 1,
            conn: 0,
            time: 5000,
        });

        let mut backend = MockAiBackend {
            time: 4000,
            web_nodes: vec![
                (
                    [0.0, 0.0, 0.0],
                    DOG_WEBF_WALK_AREA,
                    vec![
                        DogWebConn {
                            node: 1,
                            flags: 0,
                            distance: 5.0,
                        },
                        DogWebConn {
                            node: 2,
                            flags: DOG_WEBF_ONEWAY,
                            distance: 5.0,
                        },
                        DogWebConn {
                            node: 3,
                            flags: 0,
                            distance: 5.0,
                        },
                    ],
                ),
                ([0.0, 0.0, 5.0], DOG_WEBF_WALK_AREA, vec![]),
                ([1.0, 0.0, 5.0], DOG_WEBF_WALK_AREA, vec![]),
                ([5.0, 0.0, 0.0], DOG_WEBF_WALK_AREA, vec![]),
            ],
            ..Default::default()
        };

        assert!(dog.is_blocked(1, &backend));
        assert!(!dog.is_blocked(3, &backend));

        // Node 1 is blocked, node 2 is one-way, so node 3 must be chosen.
        dog.choose_next_checkpoint(false, &mut backend);
        assert_eq!(dog.last_node, Some(0));
        assert_eq!(dog.node, Some(3));
        assert_eq!(dog.goal, [5.0, 0.0, 0.0]);

        // After expiration, node 1 is no longer blocked.
        backend.time = 5000;
        dog.node = Some(0);
        assert!(!dog.is_blocked(1, &backend));
    }

    #[test]
    fn choose_action_return_from_attack_and_test_enemy_transitions() {
        let mut dog = DogActor::new();
        dog.pos = [0.0, 0.0, 0.0];
        dog.dir = [0.0, 0.0, 1.0];
        dog.anim_machine.ext_on = true;
        let player_id = ActorReferenceId::from_existing(1);

        let mut backend = MockAiBackend {
            effects: OPTION_MEDIUM + 1,
            near_node: Some(2),
            ext_anim_end_time: 1200,
            player: Some(DogPlayerSnapshot {
                actor_id: player_id,
                pos: [0.0, 0.0, 3.0],
                in_car: false,
                dead: false,
            }),
            ..Default::default()
        };
        backend.optimal_paths.push_back(Some(DogPath {
            nodes: vec![DogPathNode {
                pos: [0.0, 0.0, 3.0],
                web_node: 0,
            }],
            node_index: 0,
            target: [0.0, 0.0, 3.0],
            state: AIPATH_NORMAL,
            reach_sq: 1.0,
            blocked: DogBlockedCon::default(),
            special: None,
        }));

        // Close range (< 5m) enters Chase and starts fading extended animation.
        assert!(dog.test_enemy(&mut backend));
        assert_eq!(dog.state, DogState::Chase);
        assert_eq!(dog.enemy, Some(player_id));
        assert_eq!(dog.enemy_timer.period, 2000);
        assert!(dog.anim_machine.ext_fading);

        // Mid range blocked with active enemy enters Search.
        backend.player = Some(DogPlayerSnapshot {
            actor_id: player_id,
            pos: [0.0, 0.0, 10.0],
            in_car: false,
            dead: false,
        });
        backend.actor_positions.insert(player_id, [0.0, 0.0, 10.0]);
        backend.line_h_hit = Some([0.0, 0.5, 5.0]);
        assert!(dog.test_enemy(&mut backend));
        assert_eq!(dog.state, DogState::Search);
        assert_eq!(dog.enemy, None);
        assert_eq!(dog.goal, [0.0, 0.0, 10.0]);

        // Player dead -> ReturnFromAttackAI picks nearest node and random action.
        backend.player = Some(DogPlayerSnapshot {
            actor_id: player_id,
            pos: [0.0, 0.0, 2.0],
            in_car: false,
            dead: true,
        });
        backend.rng_values.push_back(3); // DogState::Sit
        assert!(!dog.test_enemy(&mut backend));
        assert_eq!(dog.node, Some(2));
        assert_eq!(dog.state, DogState::Sit);

        // SitBark with rnd(2) == 1 creates ext_anim and sets anim_timer.
        backend.rng_values.push_back(1);
        dog.choose_action(DogState::SitBark, 0, &mut backend);
        assert_eq!(dog.state, DogState::SitBark);
        assert!(dog.ext_anim.is_some());
        assert_eq!(dog.anim_timer.period, 1200);

        // Death stops sounds and spawns permanent blood when effects > OPTION_MEDIUM.
        dog.choose_action(DogState::Death, 0, &mut backend);
        assert_eq!(dog.state, DogState::Death);
        assert_eq!(dog.next_anim, DOGANIM_DEATH);
        assert_eq!(backend.blood_calls.len(), 1);
        assert!(backend.blood_calls[0].4);
    }

    #[test]
    fn solve_path_unblock_path_and_update_path_handle_closed_doors_and_states() {
        let mut dog = DogActor::new();
        dog.pos = [0.0, 0.0, 0.0];
        dog.goal = [10.0, 0.0, 0.0];
        dog.node = Some(0);
        let door_id = ActorReferenceId::from_existing(55);

        let mut backend = MockAiBackend {
            time: 1000,
            web_nodes: vec![
                (
                    [0.0, 0.0, 0.0],
                    DOG_WEBF_WALK_AREA,
                    vec![DogWebConn {
                        node: 1,
                        flags: 0,
                        distance: 5.0,
                    }],
                ),
                ([5.0, 0.0, 0.0], DOG_WEBF_WALK_AREA, vec![]),
                ([10.0, 0.0, 0.0], DOG_WEBF_WALK_AREA, vec![]),
            ],
            ..Default::default()
        };
        backend.actors_by_name.insert("door01".to_string(), door_id);
        backend.door_states.insert(door_id, 1); // STATE_CLOSED

        // Initial path with a closed door special checkpoint between node 0 and node 1.
        dog.path = Some(DogPath {
            nodes: vec![
                DogPathNode {
                    pos: [0.0, 0.0, 0.0],
                    web_node: 0,
                },
                DogPathNode {
                    pos: [5.0, 0.0, 0.0],
                    web_node: 1,
                },
            ],
            node_index: 1,
            target: [5.0, 0.0, 0.0],
            state: AIPATH_NORMAL,
            reach_sq: 0.25,
            blocked: DogBlockedCon::default(),
            special: Some(DogPathSpecial {
                name: "door01".to_string(),
                actor: None,
            }),
        });

        // UnblockPath will receive a rerouted path starting at web_node 2.
        backend.optimal_paths.push_back(Some(DogPath {
            nodes: vec![DogPathNode {
                pos: [10.0, 0.0, 0.0],
                web_node: 2,
            }],
            node_index: 0,
            target: [10.0, 0.0, 0.0],
            state: AIPATH_NORMAL,
            reach_sq: 0.25,
            blocked: DogBlockedCon::default(),
            special: None,
        }));

        assert_eq!(dog.solve_path(16, &mut backend), 1);
        assert_eq!(dog.blocked_cons.len(), 1);
        assert_eq!(dog.blocked_cons[0].node, 0);
        assert_eq!(dog.blocked_cons[0].blocked_node, 1);
        assert_eq!(dog.blocked_cons[0].time, 4000);
        assert_eq!(dog.last_node, Some(0));
        assert_eq!(dog.node, Some(2));
        assert_eq!(backend.destroyed_paths, 1);

        // UpdatePath with AIPATH_SPECIAL advances spec waypoint and returns true.
        backend.optimal_paths.push_back(Some(DogPath {
            nodes: vec![],
            node_index: -1,
            target: [1.0, 0.0, 0.0],
            state: AIPATH_SPECIAL,
            reach_sq: 0.25,
            blocked: DogBlockedCon::default(),
            special: None,
        }));
        backend.update_spec_results.push_back(AIPATH_SPECIAL);
        assert!(dog.update_path([1.0, 0.0, 0.0], &mut backend));
        assert_eq!(backend.spec_wp_calls, 1);
        assert_eq!(backend.destroyed_paths, 2);

        // No path returns 2 from SolvePath.
        dog.path = None;
        assert_eq!(dog.solve_path(16, &mut backend), 2);
    }

    #[test]
    fn solve_path_handles_special_blocked_and_end_states() {
        let mut dog = DogActor::new();
        dog.pos = [0.0, 0.0, 0.0];
        dog.move_dir = [1.0, 0.0, 0.0];
        dog.speed = 5.0;
        let mut backend = MockAiBackend::default();

        // AIPATH_END returns 1 directly.
        dog.path = Some(DogPath {
            nodes: vec![],
            node_index: 0,
            target: [0.0, 0.0, 0.0],
            state: AIPATH_END,
            reach_sq: 0.25,
            blocked: DogBlockedCon::default(),
            special: None,
        });
        assert_eq!(dog.solve_path(16, &mut backend), 1);

        // AIPATH_SPECIAL arriving at spec target and completing into AIPATH_NORMAL restores normal wp.
        dog.path = Some(DogPath {
            nodes: vec![],
            node_index: 0,
            target: [0.1, 0.0, 0.0],
            state: AIPATH_SPECIAL,
            reach_sq: 0.25,
            blocked: DogBlockedCon::default(),
            special: None,
        });
        backend.next_spec_states.push_back(AIPATH_END);
        backend.update_spec_results.push_back(AIPATH_NORMAL);
        assert_eq!(dog.solve_path(100, &mut backend), 0);
        assert_eq!(backend.normal_wp_calls, 1);

        // AIPATH_BLOCKED records blocked_con and returns 2 when UnblockPath finds no path.
        dog.path = Some(DogPath {
            nodes: vec![],
            node_index: 0,
            target: [5.0, 0.0, 0.0],
            state: AIPATH_BLOCKED,
            reach_sq: 0.25,
            blocked: DogBlockedCon {
                node: 3,
                blocked_node: 4,
                conn: 1,
                time: 9000,
            },
            special: None,
        });
        assert_eq!(dog.solve_path(16, &mut backend), 2);
        assert_eq!(dog.blocked_cons.len(), 1);
        assert_eq!(dog.blocked_cons[0].node, 3);
    }

    #[test]
    fn choose_next_checkpoint_backtracks_at_dead_end_and_retries_coincident_node() {
        let mut dog = DogActor::new();
        dog.pos = [0.0, 0.0, 0.0];
        dog.dir = [0.0, 0.0, 1.0];
        dog.node = Some(1);
        dog.last_node = Some(0);
        let mut backend = MockAiBackend {
            web_nodes: vec![
                ([10.0, 0.0, 0.0], DOG_WEBF_WALK_AREA, vec![]),
                (
                    [0.0, 0.0, 0.0],
                    DOG_WEBF_WALK_AREA,
                    vec![DogWebConn {
                        node: 0,
                        flags: 0,
                        distance: 10.0,
                    }],
                ),
            ],
            ..Default::default()
        };

        // Only connection goes to last_node (0) -> swaps node and last_node.
        dog.choose_next_checkpoint(false, &mut backend);
        assert_eq!(dog.node, Some(0));
        assert_eq!(dog.last_node, Some(1));
        assert_eq!(dog.goal, [10.0, 0.0, 0.0]);
    }

    #[test]
    fn choose_action_covers_nearest_node_idle_wait_hit_stand_and_drb() {
        let mut dog = DogActor::new();
        let mut backend = MockAiBackend {
            near_node: Some(0),
            web_nodes: vec![([0.0, 0.0, 0.0], DOG_WEBF_WALK_AREA, vec![])],
            ..Default::default()
        };
        dog.init_sounds(&mut backend);

        backend.rng_values.push_back(1); // Walk from NearestNode recursive ChooseAction(Random, 2)
        dog.choose_action(DogState::NearestNode, 0, &mut backend);
        assert_eq!(dog.state, DogState::Walk);
        assert_eq!(dog.next_anim, DOGANIM_WALK);
        assert_eq!(dog.node, Some(0));

        dog.choose_action(DogState::Idle, 0, &mut backend);
        assert_eq!(dog.idle_timer.period, 300);
        assert_eq!(dog.next_anim, DOGANIM_BREATH);

        backend.rng_values.push_back(250);
        dog.choose_action(DogState::Wait, 0, &mut backend);
        assert_eq!(dog.wait_timer.period, 1250);
        assert!(dog.anim_use_track);

        backend.sound.on_events.clear();
        dog.choose_action(DogState::Hit, 0, &mut backend);
        assert_eq!(dog.next_anim, DOGANIM_HIT);
        assert_eq!(backend.sound.on_events.len(), 4);

        dog.choose_action(DogState::Stand, 0, &mut backend);
        assert_eq!(dog.next_anim, DOGANIM_STAND);
        assert!(dog.anim_once);

        // SitBark with rnd(2) == 0 enters Drb.
        backend.rng_values.push_back(0);
        dog.choose_action(DogState::SitBark, 0, &mut backend);
        assert_eq!(dog.state, DogState::Drb);
        assert_eq!(dog.next_anim, DOGANIM_DRB);
    }

    #[test]
    fn angle_and_math_helpers_clamp_and_guard_nan_and_zero() {
        // Exact opposite vectors give PI; identical give 0; zero/NaN give 0 without panic.
        assert!((vec3_angle_to_safe([1.0, 0.0, 0.0], [-1.0, 0.0, 0.0]) - PI).abs() < 1e-5);
        assert!(vec3_angle_to_safe([1.0, 0.0, 0.0], [1.0, 0.0, 0.0]).abs() < 1e-5);
        assert_eq!(vec3_angle_to_safe([0.0, 0.0, 0.0], [1.0, 0.0, 0.0]), 0.0);
        assert_eq!(
            vec3_angle_to_safe([f32::NAN, 0.0, 0.0], [1.0, 0.0, 0.0]),
            0.0
        );
        assert_eq!(vec3_normalize_safe([0.0, 0.0, 0.0]), [0.0, 0.0, 0.0]);
        assert_eq!(
            vec3_normalize_safe([f32::INFINITY, 0.0, 0.0]),
            [0.0, 0.0, 0.0]
        );
    }
}
