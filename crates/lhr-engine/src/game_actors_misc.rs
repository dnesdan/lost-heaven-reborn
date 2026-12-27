#![forbid(unsafe_code)]
//! Remaining Game.exe Actors & Inventory Helpers (Game.exe) - ported from mafia-re.
//!
//! Covers 43 Game.exe behavioral functions across:
//! - Actor lifecycle & teardown (`C_human`, `C_public_physics`, `C_scatter`, `C_don_ocas`, `check_seg`, `S_params_copy`)
//! - Scatter line-hit physics (`C_scatter::LineHit`)
//! - Skeleton shot intersection (`C_ShotSkeleton::TestCollision`)
//! - Car chase / escape / follow controller (`C_sledovacka`)
//! - AI actor contact history (`ai_character_log`)
//! - AI spatial probing & orientation (`ai_manager`, `ai_check_desc`, `ai_space_coverage`)
//! - AI vision & corpse scanning (`ai_vis_logs`)
//! - AI character attributes (`ai_character`)
//! - AI speech slot scheduler (`ai_talkman`)

// ---------------------------------------------------------------------------
// Constants matching Game.exe / LS3DF.dll
// ---------------------------------------------------------------------------

use std::f32::consts::{FRAC_1_SQRT_2, PI as F32_PI};
use std::ops::{Add, Sub};

pub const PI: f32 = F32_PI;
pub const MRG_ZERO: f32 = 1e-8;

pub const ACTOR_PLAYER: u32 = 2;
pub const ACTOR_CAR: u32 = 4;
pub const ACTOR_DOOR: u32 = 6;
pub const ACTOR_RAILWAY: u32 = 8;
pub const ACTOR_DON_OCAS: u32 = 0x13;
pub const ACTOR_ENTITY: u32 = 0x1b;
pub const ACTOR_SCATTER: u32 = 0x1d;
pub const ACTOR_PUBLIC_PHYSICS: u32 = 0x20;

pub const ACTSTATE_ACTIVE: i32 = 0;
pub const ACTSTATE_INACTIVE: i32 = 1;
pub const ACTSTATE_NONE: i32 = 2;

pub const FRAME_MODEL: u32 = 2;

pub const SCATTER_MODELS: usize = 7;

pub const SHOT_JOINT_R_HAND: usize = 0;
pub const SHOT_JOINT_R_ELBOW: usize = 1;
pub const SHOT_JOINT_R_ARM: usize = 2;
pub const SHOT_JOINT_R_FOOT: usize = 3;
pub const SHOT_JOINT_R_SHIN: usize = 4;
pub const SHOT_JOINT_R_THIGH: usize = 5;
pub const SHOT_JOINT_L_HAND: usize = 6;
pub const SHOT_JOINT_L_ELBOW: usize = 7;
pub const SHOT_JOINT_L_ARM: usize = 8;
pub const SHOT_JOINT_L_FOOT: usize = 9;
pub const SHOT_JOINT_L_SHIN: usize = 10;
pub const SHOT_JOINT_L_THIGH: usize = 11;
pub const SHOT_JOINT_BASE: usize = 12;
pub const SHOT_JOINT_BACK1: usize = 13;
pub const SHOT_JOINT_BACK3: usize = 14;
pub const SHOT_JOINT_NECK: usize = 15;
pub const SHOT_JOINT_COUNT: usize = 16;
pub const SHOT_BONE_COUNT: usize = 10;

pub const HIT_PART_NONE: i32 = 0;
pub const HIT_PART_HAND_R: i32 = 1;
pub const HIT_PART_HAND_L: i32 = 2;
pub const HIT_PART_LEG_R: i32 = 3;
pub const HIT_PART_LEG_L: i32 = 4;
pub const HIT_PART_BODY: i32 = 5;
pub const HIT_PART_HEAD: i32 = 6;

pub const HUMAN_PROPERTY_AGGRESIVITY: usize = 8;
pub const HUMAN_PROPERTY_INTELLIGENCE: usize = 9;
pub const HUMAN_PROPERTY_SIGHT: usize = 11;
pub const HUMAN_PROPERTY_HEARING: usize = 12;
pub const HUMAN_PROPERTY_MORALE: usize = 15;
pub const HUMAN_PROPERTY_COUNT: usize = 16;

pub const SLEDF_ROADS: u32 = 0x1;
pub const SLEDF_STRAIGHT: u32 = 0x2;
pub const SLEDF_BESIDE: u32 = 0x4;
pub const SLEDF_ESCAPE: u32 = 0x10;
pub const SLEDF_MOVE_BACKWARDS: u32 = 0x20;
pub const SLEDF_MOVE_ROADS: u32 = 0x40;
pub const SLEDF_SLEDOVANI: u32 = 0x100;
pub const SLEDF_ROBERTEK: u32 = 0x200;
pub const SLEDF_BOKOVKA: u32 = 0x400;
pub const SLEDF_ZPET_NI_KROK: u32 = 0x800;
pub const SLEDF_UNKNOWN_1000: u32 = 0x1000;
pub const SLEDF_PUSH_THROUGH: u32 = 0x10_0000;
pub const SLEDF_NATVRDO: u32 = 0x20_0000;
pub const SLEDF_LEFT_SIDE: u32 = 0x0100_0000;
pub const SLEDF_ROBERTEK_ONCE: u32 = 0x0200_0000;
pub const SLEDF_UNKNOWN_4000000: u32 = 0x0400_0000;
pub const SLEDF_UNKNOWN_8000000: u32 = 0x0800_0000;
pub const SLEDF_IN_FRONT: u32 = 0x2000_0000;
pub const SLEDF_AT_SIDE: u32 = 0x4000_0000;
pub const SLEDF_TO_SIDE: u32 = 0x8000_0000;

pub const VOLE_TARGET: i32 = 1;
pub const VOLE_PLACE: i32 = 2;
pub const VOLE_ESCAPE: i32 = 3;
pub const VOLE_MOVE_TO: i32 = 4;

pub const SLED_STATUS_RUNNING: i32 = 0;
pub const SLED_STATUS_DONE: i32 = 1;
pub const SLED_STATUS_FAILED: i32 = 2;
pub const SLED_STATUS_DRIVER_DEAD: i32 = 3;
pub const SLED_STATUS_NO_ENERGY: i32 = 4;

pub const DRIVER_MODE_TRAFFIC: i32 = 0;
pub const DRIVER_MODE_CHASE: i32 = 1;
pub const DRIVER_FLAGS_INSERTED_NODE: u32 = 0x1000_0000;

pub const VEHDETAIL_BODY_COLLS_EACH_STEP: u32 = 0x400;
pub const VEHDETAIL_WHEEL_RAYS: u32 = 0x800;
pub const WHEELF_DROPPED_OUT: u32 = 0x4000_0000;

pub const NEARNODE_INDEX: u16 = 0x7fff;
pub const NEARNODE_FLAG: u16 = 0x8000;
pub const NEARNODE_NONE: u16 = 0xffff;

pub const SEMAPHORE_RED: i32 = 1;
pub const SEMAPHORE_ORANGE: i32 = 2;
pub const SEMAPHORE_GREEN: i32 = 4;

pub const PHASE_COLORS: [i32; 10] = [
    SEMAPHORE_RED,
    SEMAPHORE_RED,
    SEMAPHORE_RED,
    SEMAPHORE_RED,
    SEMAPHORE_RED,
    SEMAPHORE_GREEN,
    SEMAPHORE_GREEN,
    SEMAPHORE_GREEN,
    SEMAPHORE_GREEN,
    SEMAPHORE_ORANGE,
];

pub const CHASE_COLL_FLAGS: u32 = 0x0000_0172;
pub const WATCH_COLL_FLAGS: u32 = 0x0034_8d02;
pub const COLF_ALL: u32 = 0xffff_ffff;
pub const COLF2_SEE_THROUGH: u32 = 0x0010_0000;

pub const VISLOG_NONE: u32 = 666;
pub const VISLOG_ENTRIES: usize = 8;
pub const VISLOG_BONES: usize = 6;

pub const LOGREL_FRIEND: u32 = 0;
pub const LOGREL_ENEMY: u32 = 1;
pub const LOGREL_SUSPECT: u32 = 2;
pub const LOGREL_NEUTRAL: u32 = 3;

pub const ENTITY_STATE_FIGHT: u32 = 3;
pub const ENTITY_STATE_PANIC: u32 = 4;
pub const ENTITY_EVENT_SEE_CORPSE: u32 = 0x16;

pub const TALKF_ACTIVE: u32 = 0x1;
pub const TALKF_ONCE: u32 = 0x2;
pub const TALKF_SAID: u32 = 0x8;
pub const TALKF_AUTO_ONCE: u32 = 0x20;

pub const SAYF_ONCE: u32 = 0x2;
pub const SAYF_RANDOM_DELAY: u32 = 0x4;
pub const SAYF_FORCE: u32 = 0x10;
pub const SAYF_FREE: u32 = 0x40;

pub const AITALK_SLOTS: usize = 4;
const MAX_TRIM_ITERATIONS: usize = 4096;

/// Horizontal 8-direction unit table (`Dir8TableN` at `0x646b40`).
pub const DIR8_TABLE_N: [Vec3; 8] = [
    Vec3::new(0.0, 0.0, 1.0),
    Vec3::new(FRAC_1_SQRT_2, 0.0, FRAC_1_SQRT_2),
    Vec3::new(1.0, 0.0, 0.0),
    Vec3::new(FRAC_1_SQRT_2, 0.0, -FRAC_1_SQRT_2),
    Vec3::new(0.0, 0.0, -1.0),
    Vec3::new(-FRAC_1_SQRT_2, 0.0, -FRAC_1_SQRT_2),
    Vec3::new(-1.0, 0.0, 0.0),
    Vec3::new(-FRAC_1_SQRT_2, 0.0, FRAC_1_SQRT_2),
];

/// Vision bone names (`VisBoneNames` at `0x634df0`).
pub const VIS_BONE_NAMES: [&str; VISLOG_BONES] =
    ["Back2", "L_shin", "R_shin", "Neck", "L_elbow", "R_elbow"];

/// Vision bone visibility weights (`body_w` at `0x624f80`).
pub const VIS_BODY_WEIGHTS: [f32; VISLOG_BONES] = [0.5, 0.15, 0.15, 0.1, 0.05, 0.05];

/// Default model bones (`vzoroveKosti` at `0x637fd8`).
pub const VZOROVE_KOSTI: [ShotBone; SHOT_BONE_COUNT] = [
    ShotBone {
        joint0: SHOT_JOINT_R_HAND,
        joint1: SHOT_JOINT_R_ELBOW,
        start: -0.5,
        end: 1.2,
        radius: 0.06,
        part: HIT_PART_HAND_R,
    },
    ShotBone {
        joint0: SHOT_JOINT_L_HAND,
        joint1: SHOT_JOINT_L_ELBOW,
        start: -0.5,
        end: 1.2,
        radius: 0.06,
        part: HIT_PART_HAND_L,
    },
    ShotBone {
        joint0: SHOT_JOINT_R_ELBOW,
        joint1: SHOT_JOINT_R_ARM,
        start: 0.0,
        end: 1.3,
        radius: 0.08,
        part: HIT_PART_HAND_R,
    },
    ShotBone {
        joint0: SHOT_JOINT_L_ELBOW,
        joint1: SHOT_JOINT_L_ARM,
        start: 0.0,
        end: 1.3,
        radius: 0.08,
        part: HIT_PART_HAND_L,
    },
    ShotBone {
        joint0: SHOT_JOINT_R_FOOT,
        joint1: SHOT_JOINT_R_SHIN,
        start: -0.3,
        end: 1.1,
        radius: 0.1,
        part: HIT_PART_LEG_R,
    },
    ShotBone {
        joint0: SHOT_JOINT_L_FOOT,
        joint1: SHOT_JOINT_L_SHIN,
        start: -0.3,
        end: 1.1,
        radius: 0.1,
        part: HIT_PART_LEG_L,
    },
    ShotBone {
        joint0: SHOT_JOINT_R_SHIN,
        joint1: SHOT_JOINT_R_THIGH,
        start: 0.1,
        end: 1.2,
        radius: 0.12,
        part: HIT_PART_LEG_R,
    },
    ShotBone {
        joint0: SHOT_JOINT_L_SHIN,
        joint1: SHOT_JOINT_L_THIGH,
        start: 0.1,
        end: 1.2,
        radius: 0.12,
        part: HIT_PART_LEG_L,
    },
    ShotBone {
        joint0: SHOT_JOINT_BACK1,
        joint1: SHOT_JOINT_BACK3,
        start: -0.5,
        end: 1.2,
        radius: 0.17,
        part: HIT_PART_BODY,
    },
    ShotBone {
        joint0: SHOT_JOINT_BACK3,
        joint1: SHOT_JOINT_NECK,
        start: 0.5,
        end: 3.0,
        radius: 0.12,
        part: HIT_PART_HEAD,
    },
];

/// Speech sound lookup table (`talk_sounds` at `0x634e08`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AiTalkSoundRange {
    pub talk_type: u32,
    pub first: u32,
    pub count: u32,
}

pub const TALK_SOUNDS: [AiTalkSoundRange; 20] = [
    AiTalkSoundRange {
        talk_type: 0,
        first: 21,
        count: 3,
    },
    AiTalkSoundRange {
        talk_type: 1,
        first: 37,
        count: 5,
    },
    AiTalkSoundRange {
        talk_type: 2,
        first: 45,
        count: 6,
    },
    AiTalkSoundRange {
        talk_type: 3,
        first: 15,
        count: 2,
    },
    AiTalkSoundRange {
        talk_type: 4,
        first: 33,
        count: 4,
    },
    AiTalkSoundRange {
        talk_type: 5,
        first: 6,
        count: 3,
    },
    AiTalkSoundRange {
        talk_type: 6,
        first: 9,
        count: 3,
    },
    AiTalkSoundRange {
        talk_type: 7,
        first: 2,
        count: 4,
    },
    AiTalkSoundRange {
        talk_type: 8,
        first: 70,
        count: 5,
    },
    AiTalkSoundRange {
        talk_type: 9,
        first: 75,
        count: 4,
    },
    AiTalkSoundRange {
        talk_type: 10,
        first: 66,
        count: 4,
    },
    AiTalkSoundRange {
        talk_type: 11,
        first: 61,
        count: 5,
    },
    AiTalkSoundRange {
        talk_type: 12,
        first: 79,
        count: 5,
    },
    AiTalkSoundRange {
        talk_type: 13,
        first: 94,
        count: 3,
    },
    AiTalkSoundRange {
        talk_type: 14,
        first: 150,
        count: 2,
    },
    AiTalkSoundRange {
        talk_type: 15,
        first: 139,
        count: 6,
    },
    AiTalkSoundRange {
        talk_type: 16,
        first: 145,
        count: 2,
    },
    AiTalkSoundRange {
        talk_type: 17,
        first: 147,
        count: 3,
    },
    AiTalkSoundRange {
        talk_type: 18,
        first: 152,
        count: 3,
    },
    AiTalkSoundRange {
        talk_type: 19,
        first: 155,
        count: 3,
    },
];

// ---------------------------------------------------------------------------
// Math Primitives (matching LS3DF `S_vector`, `S_vector2`, `S_matrix`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }

    pub fn square(self) -> f32 {
        self.x * self.x + self.y * self.y
    }

    pub fn magnitude(self) -> f32 {
        let sq = self.square();
        if !sq.is_finite() || sq < MRG_ZERO {
            return 0.0;
        }
        if (sq - 1.0).abs() < MRG_ZERO {
            return 1.0;
        }
        sq.sqrt()
    }
}

/// Difference of two 2D directions' atan2 angles wrapped into `[-PI, PI]` (`AngleTo2`).
pub fn angle_to_2(a: Vec2, b: Vec2) -> f32 {
    if !a.is_finite() || !b.is_finite() {
        return 0.0;
    }
    let aa = a.y.atan2(a.x);
    let ab = b.y.atan2(b.x);
    let mut angle = ab - aa;
    if angle < -PI {
        angle += PI * 2.0;
    }
    if angle > PI {
        angle -= PI * 2.0;
    }
    angle
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Add for Vec3 {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y, self.z + other.z)
    }
}

impl Sub for Vec3 {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y, self.z - other.z)
    }
}

impl Vec3 {
    pub const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    pub fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }

    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    pub fn cross(self, other: Self) -> Self {
        Self::new(
            self.y * other.z - self.z * other.y,
            self.z * other.x - self.x * other.z,
            self.x * other.y - self.y * other.x,
        )
    }

    pub fn square(self) -> f32 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }

    pub fn magnitude(self) -> f32 {
        let sq = self.square();
        if !sq.is_finite() || sq < MRG_ZERO {
            return 0.0;
        }
        if (sq - 1.0).abs() < MRG_ZERO {
            return 1.0;
        }
        sq.sqrt()
    }

    /// Normalizes in place, matching `S_vector::Normalize` in `I3d_math.h`.
    pub fn normalize(&mut self) {
        if !self.is_finite() {
            *self = Self::new(0.0, 1.0, 0.0);
            return;
        }
        let dx = f64::from(self.x);
        let dy = f64::from(self.y);
        let dz = f64::from(self.z);
        let sq = dx * dx + dy * dy + dz * dz;
        if (sq - 1.0).abs() < f64::from(MRG_ZERO) {
            return;
        }
        if sq < f64::from(MRG_ZERO) {
            if self.x != 0.0 {
                self.x = if self.x < 0.0 { -1.0 } else { 1.0 };
            } else if self.z != 0.0 {
                self.z = if self.z < 0.0 { -1.0 } else { 1.0 };
            } else {
                self.y = if self.y < 0.0 { -1.0 } else { 1.0 };
            }
            return;
        }
        let inv_len = 1.0 / sq.sqrt();
        self.x = (dx * inv_len) as f32;
        self.y = (dy * inv_len) as f32;
        self.z = (dz * inv_len) as f32;
    }

    /// Unsigned angle between two 3D vectors (`S_vector::AngleTo`).
    pub fn angle_to(self, other: Self) -> f32 {
        if !self.is_finite() || !other.is_finite() {
            return 0.0;
        }
        let f = self.magnitude() * other.magnitude();
        if f < MRG_ZERO || !f.is_finite() {
            return 0.0;
        }
        let cos_val = (self.dot(other) / f).clamp(-1.0, 1.0);
        cos_val.acos()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mat4 {
    pub m: [[f32; 4]; 4],
}

impl Default for Mat4 {
    fn default() -> Self {
        Self::identity()
    }
}

impl Mat4 {
    pub const fn identity() -> Self {
        Self {
            m: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }

    /// Row-vector multiplication matching `S_vector::operator*(const S_matrix &)`.
    pub fn transform_point(&self, v: Vec3) -> Vec3 {
        Vec3::new(
            v.x * self.m[0][0] + v.y * self.m[1][0] + v.z * self.m[2][0] + self.m[3][0],
            v.x * self.m[0][1] + v.y * self.m[1][1] + v.z * self.m[2][1] + self.m[3][1],
            v.x * self.m[0][2] + v.y * self.m[1][2] + v.z * self.m[2][2] + self.m[3][2],
        )
    }

    /// Row-vector 3x3 rotation matching `S_vector::RotateByMatrix`.
    pub fn rotate_vec(&self, v: Vec3) -> Vec3 {
        Vec3::new(
            v.x * self.m[0][0] + v.y * self.m[1][0] + v.z * self.m[2][0],
            v.x * self.m[0][1] + v.y * self.m[1][1] + v.z * self.m[2][1],
            v.x * self.m[0][2] + v.y * self.m[1][2] + v.z * self.m[2][2],
        )
    }
}

// ---------------------------------------------------------------------------
// Group 1: Actor lifecycle, C_human, C_public_physics, C_scatter, C_don_ocas, check_seg
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FrameHandle {
    pub kind: u32,
    pub ref_count: u32,
    pub anim_stopped_channels: Vec<u32>,
}

impl FrameHandle {
    pub fn stop_animation(&mut self, channel: u32) {
        self.anim_stopped_channels.push(channel);
    }

    pub fn release(&mut self) {
        self.ref_count = self.ref_count.saturating_sub(1);
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActorRegistry {
    pub global_refs: u32,
    pub cutscene_removed: Vec<u32>,
    pub global_removed: Vec<u32>,
    pub dyn_coll_erased: Vec<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActorBase {
    pub id: u32,
    pub actor_type: u32,
    pub own_frame: bool,
    pub not_saved: bool,
    pub frame: Option<FrameHandle>,
    pub active_in_game: bool,
}

impl ActorBase {
    pub fn game_done(&mut self) {
        self.active_in_game = false;
    }

    pub fn destroy(&mut self, reg: &mut ActorRegistry) {
        reg.global_refs = reg.global_refs.saturating_sub(1);
        reg.cutscene_removed.push(self.id);
        if self.own_frame {
            if let Some(frm) = self.frame.as_mut() {
                frm.release();
            }
        }
        reg.global_removed.push(self.id);
    }
}

/// Human actor lifecycle wrapper (`C_human`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HumanActor {
    pub base: ActorBase,
    pub deallocated: bool,
}

impl HumanActor {
    /// Port of `C_human::'scalar deleting destructor'` (`0x16f1f0`).
    ///
    /// Runs `C_human::~C_human` (stops animation channel 0 if `frame` is a model),
    /// chains `C_actor::~C_actor`, and marks deallocated when `(flags & 1) != 0`.
    pub fn scalar_deleting_destroy(&mut self, delete_flags: u32, reg: &mut ActorRegistry) -> bool {
        if let Some(frm) = self.base.frame.as_mut() {
            if frm.kind == FRAME_MODEL {
                frm.stop_animation(0);
            }
        }
        self.base.destroy(reg);
        if (delete_flags & 1) != 0 {
            self.deallocated = true;
            return true;
        }
        false
    }
}

/// Public physics actor (`C_public_physics`, `ACTOR_PUBLIC_PHYSICS`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicPhysics {
    pub base: ActorBase,
    pub sound_ref_count: Option<u32>,
    pub coll_id: u32,
    pub surr_acts: Vec<u32>,
}

impl Default for PublicPhysics {
    fn default() -> Self {
        Self::new(0)
    }
}

impl PublicPhysics {
    /// Port of `C_public_physics::C_public_physics` (`0x7c3a0`).
    pub fn new(id: u32) -> Self {
        Self {
            base: ActorBase {
                id,
                actor_type: ACTOR_PUBLIC_PHYSICS,
                own_frame: false,
                not_saved: false,
                frame: None,
                active_in_game: false,
            },
            sound_ref_count: None,
            coll_id: 0,
            surr_acts: Vec::new(),
        }
    }

    /// Port of `C_public_physics::~C_public_physics` (`0x7c3e0`).
    pub fn destroy(&mut self, reg: &mut ActorRegistry) {
        self.surr_acts.clear();
        self.base.destroy(reg);
    }

    /// Port of `C_public_physics::GameDone` (`0x7c4d0`).
    ///
    /// Runs `C_PhThing::GameDone` (actor teardown, sound release, dynamic collision erase,
    /// surrounding actors clear) and then releases the frame reference taken by `GameInit`.
    pub fn game_done(&mut self, reg: &mut ActorRegistry) {
        self.base.game_done();
        if let Some(sr) = self.sound_ref_count.as_mut() {
            *sr = sr.saturating_sub(1);
        }
        reg.dyn_coll_erased.push(self.coll_id);
        self.surr_acts.clear();
        if let Some(frm) = self.base.frame.as_mut() {
            frm.release();
        }
    }
}

/// One scattered object instance (`S_scatter_object`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ScatterObject {
    pub dir: Vec3,
    pub last_dir: Vec3,
    pub force: Vec3,
    pub stiffness: f32,
    pub frame_id: u32,
}

/// Scatter actor (`C_scatter`, `ACTOR_SCATTER`).
#[derive(Debug, Clone, PartialEq)]
pub struct ScatterActor {
    pub base: ActorBase,
    pub objects: Vec<ScatterObject>,
    pub radius: f32,
    pub counts: [u32; SCATTER_MODELS],
    pub deallocated: bool,
}

impl ScatterActor {
    /// Port of `C_scatter::C_scatter` (`0x18e350`).
    pub fn new(id: u32) -> Self {
        Self {
            base: ActorBase {
                id,
                actor_type: ACTOR_SCATTER,
                own_frame: false,
                not_saved: false,
                frame: None,
                active_in_game: false,
            },
            objects: Vec::new(),
            radius: 1.0,
            counts: [0; SCATTER_MODELS],
            deallocated: false,
        }
    }

    /// Port of `C_scatter::~C_scatter` (`0x18e3c0`).
    pub fn destroy(&mut self, reg: &mut ActorRegistry) {
        self.objects.clear();
        self.base.destroy(reg);
    }

    /// Port of `C_scatter::'scalar deleting destructor'` (`0x18e3a0`).
    pub fn scalar_deleting_destroy(&mut self, delete_flags: u32, reg: &mut ActorRegistry) -> bool {
        self.destroy(reg);
        if (delete_flags & 1) != 0 {
            self.deallocated = true;
            return true;
        }
        false
    }

    /// Port of `C_scatter::LineHit` (`0x18ea30`).
    ///
    /// Pushes the object horizontally along `line_dir * 100.0`, scaling `(x, z)` down
    /// proportionally so neither `|force.x|` nor `|force.z|` exceeds `5.0`.
    pub fn line_hit(&mut self, object_index: usize, line_dir: Vec3) -> bool {
        if !line_dir.x.is_finite() || !line_dir.z.is_finite() {
            return false;
        }
        let Some(obj) = self.objects.get_mut(object_index) else {
            return false;
        };
        if !obj.force.is_finite() {
            obj.force = Vec3::ZERO;
        }
        let mut fx = f64::from(obj.force.x) + f64::from(line_dir.x) * 100.0;
        let mut fz = f64::from(obj.force.z) + f64::from(line_dir.z) * 100.0;
        let mx = fx.abs();
        if mx > 5.0 {
            let f = 5.0 / mx;
            fx *= f;
            fz *= f;
        }
        let mz = fz.abs();
        if mz > 5.0 {
            let f = 5.0 / mz;
            fx *= f;
            fz *= f;
        }
        if !fx.is_finite() || !fz.is_finite() {
            return false;
        }
        let fx32 = fx as f32;
        let fz32 = fz as f32;
        if !fx32.is_finite() || !fz32.is_finite() {
            return false;
        }
        obj.force.x = fx32;
        obj.force.z = fz32;
        true
    }
}

/// Pedestrian collision proxy actor (`C_don_ocas`, `ACTOR_DON_OCAS`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DonOcas {
    pub base: ActorBase,
}

impl Default for DonOcas {
    fn default() -> Self {
        Self::new(0)
    }
}

impl DonOcas {
    pub fn new(id: u32) -> Self {
        Self {
            base: ActorBase {
                id,
                actor_type: ACTOR_DON_OCAS,
                own_frame: false,
                not_saved: false,
                frame: None,
                active_in_game: false,
            },
        }
    }

    /// Port of `C_don_ocas::~C_don_ocas` (`0x4c680`).
    pub fn destroy(&mut self, reg: &mut ActorRegistry) {
        self.base.destroy(reg);
    }
}

/// Navigation checkpoint segment (`check_seg`, folded destructor at `0x13ea20` with `G_Inventory`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CheckSeg {
    pub pos: Vec3,
    pub indexes: Vec<u32>,
    pub flags: u32,
    pub radius: f32,
}

impl CheckSeg {
    /// Port of `check_seg::~check_seg` (`0x13ea20`, folded with `G_Inventory::~G_Inventory`).
    pub fn destroy(&mut self) {
        self.indexes.clear();
        self.indexes.shrink_to_fit();
        self.flags = 0;
        self.radius = 0.0;
    }
}

/// RAII parameter text guard used by `C_entity::DecodeParams` (`S_params_copy`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParamsCopyGuard {
    pub unknown: Option<Vec<u8>>,
    pub text: Option<String>,
}

impl ParamsCopyGuard {
    /// Port of `S_params_copy::~S_params_copy` (`0x11cd90`).
    pub fn destroy(&mut self) {
        if self.unknown.is_some() {
            self.unknown = None;
        }
        if self.text.is_some() {
            self.text = None;
        }
    }
}

impl Drop for ParamsCopyGuard {
    fn drop(&mut self) {
        self.destroy();
    }
}

// ---------------------------------------------------------------------------
// Group 2: Shot Skeleton (`C_ShotSkeleton`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShotBone {
    pub joint0: usize,
    pub joint1: usize,
    pub start: f32,
    pub end: f32,
    pub radius: f32,
    pub part: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShotSkeleton {
    pub joint_positions: [Vec3; SHOT_JOINT_COUNT],
    pub bones: [ShotBone; SHOT_BONE_COUNT],
}

impl Default for ShotSkeleton {
    fn default() -> Self {
        Self {
            joint_positions: [Vec3::ZERO; SHOT_JOINT_COUNT],
            bones: VZOROVE_KOSTI,
        }
    }
}

impl ShotSkeleton {
    /// Port of `C_ShotSkeleton::TestCollision` (`0x1d6fe0`).
    ///
    /// Intersects the shot ray `(from, dir)` against each bone's ray-facing rectangle,
    /// returning the hit body part (`HIT_PART_*`) of the closest bone whose biased
    /// squared distance along `dir` is strictly below `dist2`, or `0` (`HIT_PART_NONE`).
    pub fn test_collision(&self, from: Vec3, dir: Vec3, dist2: f32) -> i32 {
        self.intersection(from, dir, dist2, false)
            .map_or(HIT_PART_NONE, |(part, _)| part)
    }

    /// The live host also needs the point on the *forward* half of the ray
    /// to clip it against cars, walls and detectors. Keep the bone-index
    /// bias local to selection, never move the actual impact by that bias.
    pub(crate) fn forward_hit(&self, from: Vec3, dir: Vec3, dist2: f32) -> Option<(i32, f32)> {
        self.intersection(from, dir, dist2, true)
    }

    fn intersection(
        &self,
        from: Vec3,
        dir: Vec3,
        dist2: f32,
        forward_only: bool,
    ) -> Option<(i32, f32)> {
        if !from.is_finite() || !dir.is_finite() || !dist2.is_finite() {
            return None;
        }
        let mut hit = None;
        let mut best = dist2;
        for (i, b) in self.bones.iter().enumerate() {
            if b.joint0 >= SHOT_JOINT_COUNT || b.joint1 >= SHOT_JOINT_COUNT {
                continue;
            }
            if !b.start.is_finite() || !b.end.is_finite() || !b.radius.is_finite() {
                continue;
            }
            let pos = self.joint_positions[b.joint0];
            let j1 = self.joint_positions[b.joint1];
            if !pos.is_finite() || !j1.is_finite() {
                continue;
            }
            let axis = j1.sub(pos);
            let mut side = axis.cross(dir);
            side.normalize();
            side = side.scale(b.radius);
            let p0_base = pos.add(axis.scale(b.start));
            let p1_base = pos.add(axis.scale(b.end));
            let p0_side = p0_base.add(side);
            let _p1_side = p1_base.add(side);
            let p0 = p0_base.sub(side);
            let p1 = p1_base.sub(side);
            let side_prod = side.dot(from.sub(p0)) * side.dot(p0_side.sub(from));
            if !side_prod.is_finite() || side_prod < 0.0 {
                continue;
            }
            let across = dir.cross(side);
            let across_prod = across.dot(from.sub(p0)) * across.dot(p1.sub(from));
            if !across_prod.is_finite() || across_prod < 0.0 {
                continue;
            }
            let normal = side.cross(axis);
            let d = -normal.dot(p0);
            let den = normal.dot(dir);
            if den.abs() < MRG_ZERO || !den.is_finite() {
                continue;
            }
            let distance = (normal.dot(from) + d) * (-1.0 / den);
            if forward_only && distance < 0.0 {
                continue;
            }
            let mut t = distance + (i as f32) * 0.01;
            t *= t;
            if !t.is_finite() || t >= best {
                continue;
            }
            best = t;
            hit = Some((b.part, distance));
        }
        hit
    }
}

// ---------------------------------------------------------------------------
// Group 3: Car Chase / Escape Manager (`C_sledovacka`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SledCarNode {
    pub road_node: u16,
    pub pos0: Vec3,
    pub distance0: f32,
    pub cur_lane: u32,
    pub num_lanes: u32,
    pub num_type2: u32,
    pub speed: f32,
    pub reach_radius: f32,
    pub priority: bool,
    pub semaphore_phase: Option<usize>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SledDriver {
    pub car_id: u32,
    pub path: Vec<SledCarNode>,
    pub next_node: usize,
    pub power_factor: f32,
    pub end_speed: f32,
    pub mode: i32,
    pub flags: u32,
    pub moving_time: u32,
    pub road_speeds: bool,
    pub blocking_car: Option<u32>,
    pub ignored_target: Option<u32>,
    pub ignored_chased: Option<u32>,
    pub chased: Option<u32>,
    pub tick_calls: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SledElement {
    pub car_id: u32,
    pub driver: SledDriver,
    pub chased: Option<u32>,
    pub target: Option<u32>,
    pub target_pos: Vec3,
    pub flags: u32,
    pub status: i32,
    pub vole_mode: i32,
    pub timer: u32,
    pub timer2: u32,
    pub blocking_car: Option<u32>,
    pub limit: f32,
    pub limit2: f32,
    pub horn_time: i32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RoadNode {
    pub pos: Vec3,
    pub conns: [u16; 2],
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RoadCrossing {
    pub pos: Vec3,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SledCarState {
    pub id: u32,
    pub act_state: i32,
    pub pos: Vec3,
    pub world_pos: Vec3,
    pub velocity: Vec3,
    pub model_up: Vec3,
    pub model_dir: Vec3,
    pub model_right: Vec3,
    pub frame_matrix: Mat4,
    pub vehicle_size: Vec3,
    pub ai_pos_front: Vec3,
    pub ai_pos_rear: Vec3,
    pub last_wheel_pos: Vec3,
    pub speed: f32,
    pub energy: f32,
    pub wheel_flags: Vec<u32>,
    pub axis: u32,
    pub engine_on: bool,
    pub handbrake_lock: bool,
    pub rendered: bool,
    pub invisible: bool,
    pub dynamic_colls_off: bool,
    pub hit_front_static: bool,
    pub hit_rear_static: bool,
    pub power_applied: bool,
    pub siren: bool,
    pub horn: bool,
    pub auto_gearing: bool,
    pub brake: f32,
    pub power: f32,
    pub collision_actor: Option<u32>,
    pub levels_count: u32,
    pub actual_level: u32,
    pub driver_dead: bool,
}

impl Default for SledCarState {
    fn default() -> Self {
        Self {
            id: 0,
            act_state: ACTSTATE_ACTIVE,
            pos: Vec3::ZERO,
            world_pos: Vec3::ZERO,
            velocity: Vec3::ZERO,
            model_up: Vec3::new(0.0, 1.0, 0.0),
            model_dir: Vec3::new(0.0, 0.0, 1.0),
            model_right: Vec3::new(1.0, 0.0, 0.0),
            frame_matrix: Mat4::identity(),
            vehicle_size: Vec3::new(1.8, 1.5, 4.2),
            ai_pos_front: Vec3::ZERO,
            ai_pos_rear: Vec3::ZERO,
            last_wheel_pos: Vec3::ZERO,
            speed: 0.0,
            energy: 1.0,
            wheel_flags: vec![0, 0, 0, 0],
            axis: 0,
            engine_on: true,
            handbrake_lock: false,
            rendered: true,
            invisible: false,
            dynamic_colls_off: false,
            hit_front_static: false,
            hit_rear_static: false,
            power_applied: true,
            siren: false,
            horn: false,
            auto_gearing: true,
            brake: 0.0,
            power: 0.0,
            collision_actor: None,
            levels_count: 1,
            actual_level: 0,
            driver_dead: false,
        }
    }
}

impl SledCarState {
    pub fn ai_pos(&self, front: bool) -> Vec3 {
        if front {
            self.ai_pos_front
        } else {
            self.ai_pos_rear
        }
    }

    pub fn navigation_points(&self, half_w: f32) -> (Vec3, Vec3, Vec3, Vec3) {
        let half_z = self.vehicle_size.z * 0.5;
        let p1 = Vec3::new(-half_w, 0.0, half_z);
        let p2 = Vec3::new(half_w, 0.0, half_z);
        let p3 = Vec3::new(-half_w, 0.0, -half_z);
        let p4 = Vec3::new(half_w, 0.0, -half_z);
        (p1, p2, p3, p4)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SledActorSnapshot {
    pub id: u32,
    pub actor_type: u32,
    pub pos: Vec3,
    pub world_pos: Vec3,
    pub car_id: Option<u32>,
}

/// Environment hooks for `Sledovacka::add_car_escape` and `Sledovacka::tick`.
pub trait SledWorld {
    fn car_mut(&mut self, car_id: u32) -> Option<&mut SledCarState>;
    fn car(&self, car_id: u32) -> Option<&SledCarState>;
    fn actor(&self, actor_id: u32) -> Option<SledActorSnapshot>;
    fn get_near_node(&self, pos: Vec3) -> u16;
    fn find_road_path(&self, from: u16, to: u16) -> Option<Vec<u16>>;
    fn road_node(&self, index: usize) -> Option<RoadNode>;
    fn road_crossing(&self, index: usize) -> Option<RoadCrossing>;
    fn prepare_and_recompile_path(&mut self, driver: &mut SledDriver) -> bool;
    fn test_line_static(&self, from: Vec3, dir: Vec3) -> bool;
    fn test_line_chase(&self, from: Vec3, dir: Vec3) -> Option<Vec3>;
    fn traffic_car_positions(&self) -> Vec<Vec3>;
    fn next_rand(&mut self) -> u32;
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sledovacka {
    pub change_tables: bool,
    pub elements: Vec<SledElement>,
}

impl Default for Sledovacka {
    fn default() -> Self {
        Self {
            change_tables: true,
            elements: Vec::new(),
        }
    }
}

impl Sledovacka {
    /// Port of `C_sledovacka::EnableChangeTables` (`0xa0350`).
    pub fn enable_change_tables(&mut self, enable: bool) {
        self.change_tables = enable;
    }

    /// Port of `C_sledovacka::GetVoleMode` (`0xa8730`).
    pub fn get_vole_mode(&self, car_id: u32) -> i32 {
        for elem in self.elements.iter().rev() {
            if elem.car_id == car_id {
                return elem.vole_mode;
            }
        }
        0
    }

    /// Port of `C_sledovacka::DevaaateeeZasNeznaCas` (`0xa88c0`).
    pub fn devaaateee_zas_nezna_cas(&self, car_id: u32) -> u32 {
        for elem in self.elements.iter().rev() {
            if elem.car_id == car_id {
                if elem.vole_mode == VOLE_TARGET
                    && (elem.flags & SLEDF_BESIDE) == 0
                    && elem.chased.is_some()
                {
                    return elem.timer;
                }
                return 0;
            }
        }
        0
    }

    /// Port of `C_sledovacka::AddCarEscape` (`0xa0af0`).
    #[allow(clippy::too_many_arguments)]
    pub fn add_car_escape<W: SledWorld>(
        &mut self,
        world: &mut W,
        car_id: Option<u32>,
        target_id: Option<u32>,
        pos: Vec3,
        stop: bool,
        speed: f32,
        dist: f32,
        factor: f32,
    ) -> bool {
        let (Some(car_id), Some(target_id)) = (car_id, target_id) else {
            return false;
        };
        if !pos.is_finite() || !speed.is_finite() || !dist.is_finite() || !factor.is_finite() {
            return false;
        }
        for elem in self.elements.iter().rev() {
            if elem.car_id == car_id {
                return false;
            }
        }
        let Some(target) = world.actor(target_id) else {
            return false;
        };
        if target.actor_type != ACTOR_PLAYER && target.actor_type != ACTOR_ENTITY {
            return false;
        }
        let target_car_id = target.car_id;
        let Some(car_pos) = world.car(car_id).map(|c| c.pos) else {
            return false;
        };

        let from = world.get_near_node(car_pos) | NEARNODE_FLAG;
        let to = world.get_near_node(pos) | NEARNODE_FLAG;
        let initial_path = if from != NEARNODE_NONE && to != NEARNODE_NONE {
            let mut path = if from != to {
                match world.find_road_path(from, to) {
                    Some(p) => p,
                    None => return false,
                }
            } else {
                vec![from]
            };
            if let Some(p2) = world.find_road_path(from, to) {
                if !p2.is_empty() {
                    path = p2;
                }
            }
            Some(path)
        } else {
            None
        };

        if let Some(car) = world.car_mut(car_id) {
            car.axis = VEHDETAIL_BODY_COLLS_EACH_STEP | VEHDETAIL_WHEEL_RAYS;
            car.engine_on = true;
            car.handbrake_lock = true;
        }
        let mut elem = SledElement {
            car_id,
            driver: SledDriver {
                car_id,
                path: Vec::new(),
                next_node: 0,
                power_factor: factor,
                end_speed: if stop { 0.0 } else { 1000.0 },
                mode: DRIVER_MODE_CHASE,
                flags: 0,
                moving_time: 0,
                road_speeds: false,
                blocking_car: None,
                ignored_target: None,
                ignored_chased: None,
                chased: None,
                tick_calls: 0,
            },
            chased: target_car_id,
            target: Some(target_id),
            target_pos: Vec3::ZERO,
            flags: SLEDF_ESCAPE,
            status: SLED_STATUS_RUNNING,
            vole_mode: VOLE_ESCAPE,
            timer: 0,
            timer2: 0,
            blocking_car: None,
            limit: dist * dist,
            limit2: speed / 3.6,
            horn_time: 0,
        };

        if let Some(mut path) = initial_path {
            if let Some(from_node) = world.road_node((from & NEARNODE_INDEX) as usize) {
                let second = path.get(1).copied().unwrap_or(NEARNODE_NONE);
                let first = if from_node.conns[0] == second {
                    from_node.conns[1]
                } else {
                    from_node.conns[0]
                };
                path.insert(0, first);
            }
            if path.len() >= 2 {
                let last_entry = path[path.len() - 1];
                let prev_entry = path[path.len() - 2];
                let last_pos = world
                    .road_node((last_entry & NEARNODE_INDEX) as usize)
                    .map(|n| n.pos);
                let prev_pos = if (prev_entry & NEARNODE_FLAG) != 0 {
                    world
                        .road_node((prev_entry & NEARNODE_INDEX) as usize)
                        .map(|n| n.pos)
                } else {
                    world.road_crossing(prev_entry as usize).map(|c| c.pos)
                };
                if let (Some(lp), Some(pp)) = (last_pos, prev_pos) {
                    if pos.sub(lp).dot(pos.sub(pp)) < 0.0 {
                        path.pop();
                    }
                }
            }
            elem.driver.path.clear();
            for road_node in path {
                elem.driver.path.push(SledCarNode {
                    road_node,
                    ..SledCarNode::default()
                });
            }
            if !world.prepare_and_recompile_path(&mut elem.driver) {
                elem.driver.path.clear();
                elem.driver.next_node = 0;
            }
            for node in &mut elem.driver.path {
                node.speed = 1000.0;
            }
            let prev_end = elem.driver.path.last().map(|n| n.pos0).unwrap_or(car_pos);
            elem.driver.path.push(SledCarNode {
                road_node: 0,
                pos0: pos,
                distance0: pos.sub(prev_end).magnitude(),
                cur_lane: 0,
                num_lanes: 1,
                num_type2: 1,
                speed: 1000.0,
                reach_radius: 1.5,
                priority: true,
                semaphore_phase: None,
            });
        }
        elem.driver.next_node = 1;
        self.elements.push(elem);

        if let Some(car) = world.car_mut(car_id) {
            if car.levels_count > 1 {
                car.actual_level = car.levels_count - 1;
            }
        }
        true
    }

    /// Port of `C_sledovacka::Tick` (`0xa3e70`).
    pub fn tick<W: SledWorld>(&mut self, world: &mut W, time: u32) {
        let dt = time.min(83);
        let len = self.elements.len();
        for i in (0..len).rev() {
            let car_id = self.elements[i].car_id;
            let Some(car_snapshot) = world.car(car_id).cloned() else {
                self.elements[i].status = SLED_STATUS_FAILED;
                continue;
            };
            if car_snapshot.act_state == ACTSTATE_INACTIVE {
                continue;
            }
            if car_snapshot.act_state == ACTSTATE_NONE {
                self.elements[i].status = SLED_STATUS_FAILED;
            }
            if self.elements[i].status != SLED_STATUS_RUNNING {
                continue;
            }

            // Resolve chased actor: target's car if sitting in one, else target.
            if let Some(target_id) = self.elements[i].target {
                if let Some(t_snap) = world.actor(target_id) {
                    self.elements[i].chased = Some(t_snap.car_id.unwrap_or(target_id));
                }
            }

            let flags = self.elements[i].flags;
            if (flags & SLEDF_ROADS) != 0 {
                self.tick_roads_mode(world, i, dt);
            } else if (flags & SLEDF_STRAIGHT) != 0 {
                self.tick_straight_mode(world, i, dt);
            } else if (flags & SLEDF_BESIDE) != 0 {
                self.tick_beside_mode(world, i, dt);
            } else if (flags & (SLEDF_ESCAPE | SLEDF_PUSH_THROUGH)) != 0 {
                self.tick_escape_mode(world, i, dt);
            } else if (flags & SLEDF_MOVE_ROADS) != 0 && (flags & SLEDF_PUSH_THROUGH) == 0 {
                self.tick_move_roads_mode(world, i, dt);
            } else if (flags & SLEDF_MOVE_BACKWARDS) != 0 {
                self.elements[i].driver.tick_calls =
                    self.elements[i].driver.tick_calls.saturating_add(1);
                if self.elements[i].driver.next_node == 0 {
                    self.elements[i].status = SLED_STATUS_DONE;
                }
            }

            // Horn and proximity braking for chase/escape modes.
            let post_flags = self.elements[i].flags;
            if (post_flags & (SLEDF_MOVE_BACKWARDS | SLEDF_MOVE_ROADS)) == 0 {
                self.tick_horn_and_brakes(world, i, dt);
            }

            // Dead driver (seat 0) ends the chase with STATUS_DRIVER_DEAD and exits loop.
            if let Some(car) = world.car(car_id) {
                if car.driver_dead {
                    self.elements[i].status = SLED_STATUS_DRIVER_DEAD;
                    break;
                }
            }
        }

        // Second pass: stop cars whose chase ended (except STATUS_DRIVER_DEAD).
        for elem in self.elements.iter().rev() {
            if elem.status != SLED_STATUS_RUNNING && elem.status != SLED_STATUS_DRIVER_DEAD {
                if let Some(car) = world.car_mut(elem.car_id) {
                    car.auto_gearing = false;
                    car.brake = 1.0;
                    car.power = 0.0;
                }
            }
        }
    }

    fn chased_world_pos<W: SledWorld>(
        &self,
        world: &W,
        i: usize,
        use_car_world_pos: bool,
    ) -> (Vec3, bool) {
        let e = &self.elements[i];
        if let Some(chased_id) = e.chased {
            if let Some(c) = world.car(chased_id) {
                return (
                    if use_car_world_pos {
                        c.world_pos
                    } else {
                        c.pos
                    },
                    true,
                );
            }
            if let Some(a) = world.actor(chased_id) {
                return (
                    if use_car_world_pos {
                        a.world_pos
                    } else {
                        a.pos
                    },
                    a.actor_type == ACTOR_CAR,
                );
            }
        }
        (e.target_pos, false)
    }

    fn update_visibility_culling<W: SledWorld>(&self, world: &mut W, i: usize) {
        let (target_wpos, _) = self.chased_world_pos(world, i, true);
        let car_id = self.elements[i].car_id;
        if let Some(car) = world.car_mut(car_id) {
            if !car.rendered && target_wpos.sub(car.world_pos).square() > 10_000.0 {
                car.invisible = true;
                car.dynamic_colls_off = true;
            } else {
                car.invisible = false;
                car.dynamic_colls_off = false;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_damage_and_stuck_checks<W: SledWorld>(
        &mut self,
        world: &W,
        i: usize,
        dt: u32,
        near_status: i32,
        far_status: i32,
        check_target_near: bool,
        allow_no_chased_short_stuck: bool,
    ) {
        let car_id = self.elements[i].car_id;
        let Some(car) = world.car(car_id) else {
            return;
        };
        let near_target = if check_target_near {
            let (tpos, _) = self.chased_world_pos(world, i, true);
            tpos.sub(car.world_pos).square() < 2500.0
        } else {
            true
        };
        let fail_or_done = if near_target { near_status } else { far_status };
        if car.energy == 0.0 {
            self.elements[i].status = SLED_STATUS_NO_ENERGY;
        } else if car.energy < 0.15 {
            self.elements[i].status = fail_or_done;
        }
        for &wf in car.wheel_flags.iter().rev() {
            if (wf & WHEELF_DROPPED_OUT) != 0 {
                self.elements[i].status = fail_or_done;
                break;
            }
        }
        if car.model_up.angle_to(Vec3::new(0.0, 1.0, 0.0)) > 0.52 {
            if car.speed < 3.0 {
                self.elements[i].timer2 = self.elements[i].timer2.saturating_add(dt);
                if self.elements[i].timer2 > 10_000 {
                    self.elements[i].status = fail_or_done;
                }
            } else {
                self.elements[i].timer2 = 0;
            }
        }
        let stuck_limit_hit = self.elements[i].driver.moving_time > 20_000
            || (allow_no_chased_short_stuck
                && self.elements[i].chased.is_none()
                && self.elements[i].driver.moving_time > 10_000);
        if stuck_limit_hit && (car.hit_front_static || car.hit_rear_static) && car.rendered {
            self.elements[i].status = SLED_STATUS_DONE;
        }
    }

    fn tick_roads_mode<W: SledWorld>(&mut self, world: &mut W, i: usize, dt: u32) {
        let car_id = self.elements[i].car_id;
        let path_len = self.elements[i].driver.path.len();
        if path_len == 0 || self.elements[i].driver.next_node >= path_len.saturating_sub(1) {
            if let Some(car) = world.car(car_id).cloned() {
                let from = world.get_near_node(car.pos) | NEARNODE_FLAG;
                let (dest_pos, _) = self.chased_world_pos(world, i, false);
                let to = world.get_near_node(dest_pos) | NEARNODE_FLAG;
                if from != to && from != NEARNODE_NONE && to != NEARNODE_NONE {
                    let path = world.find_road_path(from, to).unwrap_or_default();
                    let elem = &mut self.elements[i];
                    let drv = &mut elem.driver;
                    drv.path.clear();
                    for rn in path {
                        drv.path.push(SledCarNode {
                            road_node: rn,
                            ..SledCarNode::default()
                        });
                    }
                    if !world.prepare_and_recompile_path(drv) {
                        drv.path.clear();
                        drv.next_node = 0;
                    }
                    for n in &mut drv.path {
                        n.speed = 1000.0;
                    }
                    let start_node = SledCarNode {
                        pos0: car.world_pos,
                        cur_lane: 0,
                        num_lanes: 1,
                        num_type2: 1,
                        speed: 1000.0,
                        reach_radius: 1.5,
                        priority: true,
                        ..SledCarNode::default()
                    };
                    drv.path.insert(0, start_node);
                    if elem.chased.is_none() {
                        drv.path.push(SledCarNode {
                            pos0: elem.target_pos,
                            cur_lane: 0,
                            num_lanes: 1,
                            num_type2: 1,
                            speed: 10.0,
                            reach_radius: 1.5,
                            priority: true,
                            ..SledCarNode::default()
                        });
                    }
                }
                self.elements[i].driver.next_node = 1;
                self.elements[i].limit2 = if self.elements[i].timer != 0 {
                    -1.0
                } else {
                    10_000.0
                };
                self.elements[i].timer = 1;
            }
        }

        self.elements[i].driver.tick_calls = self.elements[i].driver.tick_calls.saturating_add(1);
        self.elements[i].timer2 = self.elements[i].timer2.saturating_add(dt);
        if self.elements[i].timer2 > 200 {
            self.elements[i].timer2 = 0;
            if let Some(car) = world.car(car_id).cloned() {
                let (tpos, is_car) = self.chased_world_pos(world, i, true);
                let dir = if is_car {
                    tpos.sub(car.world_pos)
                } else {
                    tpos.add(Vec3::new(0.0, 1.0, 0.0)).sub(car.world_pos)
                };
                if dir.magnitude() < 120.0 {
                    if !world.test_line_static(car.world_pos, dir) {
                        if (self.elements[i].driver.flags & DRIVER_FLAGS_INSERTED_NODE) == 0 {
                            self.elements[i].flags =
                                (self.elements[i].flags & !SLEDF_ROADS) | SLEDF_STRAIGHT;
                            let n0 = SledCarNode {
                                pos0: car.world_pos,
                                cur_lane: 0,
                                num_lanes: 1,
                                num_type2: 1,
                                speed: 1000.0,
                                reach_radius: 3.0,
                                priority: true,
                                ..SledCarNode::default()
                            };
                            let end_pos = if self.elements[i].chased.is_some() && !is_car {
                                tpos.add(Vec3::new(0.0, 0.2, 0.0))
                            } else {
                                tpos
                            };
                            let n1 = SledCarNode {
                                pos0: end_pos,
                                distance0: end_pos.sub(car.world_pos).magnitude(),
                                cur_lane: 0,
                                num_lanes: 1,
                                num_type2: 1,
                                speed: 1000.0,
                                reach_radius: 3.0,
                                priority: true,
                                ..SledCarNode::default()
                            };
                            let drv = &mut self.elements[i].driver;
                            drv.path.clear();
                            drv.path.push(n0);
                            drv.path.push(n1);
                            drv.next_node = 1;
                            drv.tick_calls = drv.tick_calls.saturating_add(1);
                            self.elements[i].timer2 = 0;
                            self.elements[i].timer = 0;
                        }
                    } else if self.elements[i].driver.path.is_empty() {
                        self.elements[i].status = SLED_STATUS_FAILED;
                    }
                }
            }
        }

        self.update_visibility_culling(world, i);
        if self.elements[i].chased.is_some() {
            if (self.elements[i].driver.next_node as f32) > self.elements[i].limit2 {
                self.elements[i].timer = self.elements[i].timer.saturating_add(dt);
            }
            if (self.elements[i].timer as f32) > self.elements[i].limit {
                self.elements[i].status = SLED_STATUS_FAILED;
            }
        }
        self.apply_damage_and_stuck_checks(
            world,
            i,
            dt,
            SLED_STATUS_DONE,
            SLED_STATUS_FAILED,
            true,
            false,
        );
    }

    fn tick_straight_mode<W: SledWorld>(&mut self, world: &mut W, i: usize, dt: u32) {
        let car_id = self.elements[i].car_id;
        if (self.elements[i].driver.flags & DRIVER_FLAGS_INSERTED_NODE) == 0 {
            let mut trim_iters = 0usize;
            while self.elements[i].driver.next_node > 4
                && !self.elements[i].driver.path.is_empty()
                && trim_iters < MAX_TRIM_ITERATIONS
            {
                self.elements[i].driver.path.remove(0);
                self.elements[i].driver.next_node -= 1;
                self.elements[i].limit2 -= 1.0;
                trim_iters += 1;
            }
            let (tpos, is_car) = self.chased_world_pos(world, i, true);
            let chased_speed = self.elements[i]
                .chased
                .and_then(|cid| world.car(cid))
                .map(|c| c.speed)
                .unwrap_or(0.0);
            let max_dist = if is_car && chased_speed > 10.0 {
                chased_speed * 0.3 + 5.0
            } else {
                5.0
            };
            let mut last_node = self.elements[i]
                .driver
                .path
                .last()
                .copied()
                .unwrap_or_default();
            let dist = last_node.pos0.sub(tpos).magnitude();
            if dist > max_dist {
                last_node.pos0 = tpos;
                last_node.distance0 = dist;
                self.elements[i].driver.path.push(last_node);
            }

            self.elements[i].driver.tick_calls =
                self.elements[i].driver.tick_calls.saturating_add(1);

            if self.elements[i].chased.is_some() {
                self.elements[i].timer2 = self.elements[i].timer2.saturating_add(dt);
                if self.elements[i].timer2 > 500 {
                    self.elements[i].timer2 = 0;
                    if let Some(car) = world.car(car_id) {
                        let dir = if is_car {
                            tpos.sub(car.world_pos)
                        } else {
                            tpos.add(Vec3::new(0.0, 1.0, 0.0)).sub(car.world_pos)
                        };
                        if dir.magnitude() < 100.0 && !world.test_line_static(car.world_pos, dir) {
                            self.elements[i].timer = 0;
                            self.elements[i].limit2 = 100_000.0;
                        } else {
                            self.elements[i].limit2 = -1.0;
                        }
                    }
                }
            } else {
                self.elements[i].timer = 0;
                self.elements[i].limit2 = 100_000.0;
            }

            if self.elements[i].chased != self.elements[i].target {
                self.elements[i].driver.ignored_target = self.elements[i].target;
                self.elements[i].driver.ignored_chased = self.elements[i].chased;
                self.elements[i].driver.chased = None;
                if is_car && chased_speed < 2.0 {
                    self.elements[i].driver.ignored_target = None;
                    self.elements[i].driver.ignored_chased = None;
                    self.elements[i].driver.chased = self.elements[i].chased;
                }
            } else {
                self.elements[i].driver.ignored_target = None;
                self.elements[i].driver.ignored_chased = None;
                self.elements[i].driver.chased = self.elements[i].chased;
            }

            if let Some(car) = world.car(car_id) {
                let mut switch_dist = 8.0;
                if is_car && car.speed > 8.0 {
                    if let Some(chased_car) = self.elements[i].chased.and_then(|c| world.car(c)) {
                        let mut angle = car.velocity.angle_to(chased_car.velocity);
                        if chased_car.pos.sub(car.pos).dot(car.velocity) < 0.0 {
                            angle = 0.0;
                        }
                        switch_dist = angle * 40.0 / PI + 8.0;
                    }
                }
                if last_node.pos0.sub(car.world_pos).square() < switch_dist * switch_dist {
                    self.elements[i].timer = 0;
                    self.elements[i].timer2 = 0;
                    self.elements[i].flags =
                        (self.elements[i].flags & !SLEDF_STRAIGHT) | SLEDF_BESIDE;
                    if self.elements[i].chased == self.elements[i].target {
                        self.elements[i].status = SLED_STATUS_DONE;
                    }
                }
            }
        } else {
            self.elements[i].driver.tick_calls =
                self.elements[i].driver.tick_calls.saturating_add(1);
        }

        self.update_visibility_culling(world, i);
        if self.elements[i].chased.is_some() {
            if (self.elements[i].driver.next_node as f32) > self.elements[i].limit2 {
                self.elements[i].timer = self.elements[i].timer.saturating_add(dt);
            }
            if (self.elements[i].timer as f32) > self.elements[i].limit {
                self.elements[i].status = SLED_STATUS_FAILED;
            }
        }
        self.apply_damage_and_stuck_checks(
            world,
            i,
            dt,
            SLED_STATUS_DONE,
            SLED_STATUS_FAILED,
            true,
            false,
        );
    }

    fn try_pick_open_side<W: SledWorld>(
        world: &W,
        car: &SledCarState,
        chased_car: &SledCarState,
        flags: &mut u32,
    ) {
        let (p1, p2, p3, p4) = chased_car.navigation_points(car.vehicle_size.x + 0.15);
        let from = car.world_pos;
        let dir_left = car.model_right.scale(-5.0);
        let hit_left = world
            .test_line_chase(from, dir_left)
            .unwrap_or_else(|| from.add(dir_left));
        if from.sub(hit_left).square() > 16.0 {
            let wp1 = chased_car.frame_matrix.transform_point(p1);
            let wp3 = chased_car.frame_matrix.transform_point(p3);
            let mut dir = wp1.sub(wp3);
            dir.normalize();
            dir = dir.scale(car.speed * car.speed * 0.04);
            if world.test_line_chase(wp3, dir).is_none() {
                *flags |= SLEDF_LEFT_SIDE | SLEDF_TO_SIDE;
            }
        } else {
            let dir_right = car.model_right.scale(5.0);
            let hit_right = world
                .test_line_chase(from, dir_right)
                .unwrap_or_else(|| from.add(dir_right));
            if from.sub(hit_right).square() > 16.0 {
                let wp2 = chased_car.frame_matrix.transform_point(p2);
                let wp4 = chased_car.frame_matrix.transform_point(p4);
                let mut dir = wp2.sub(wp4);
                dir.normalize();
                dir = dir.scale(car.speed * car.speed * 0.04);
                if world.test_line_chase(wp4, dir).is_none() {
                    *flags = (*flags & !SLEDF_LEFT_SIDE) | SLEDF_TO_SIDE;
                }
            }
        }
    }

    fn tick_beside_mode<W: SledWorld>(&mut self, world: &mut W, i: usize, dt: u32) {
        let car_id = self.elements[i].car_id;
        if (self.elements[i].driver.flags & DRIVER_FLAGS_INSERTED_NODE) == 0 {
            if let Some(car) = world.car(car_id).cloned() {
                let n0 = SledCarNode {
                    pos0: car.world_pos,
                    cur_lane: 0,
                    num_lanes: 1,
                    num_type2: 1,
                    speed: 1000.0,
                    reach_radius: 2.0,
                    priority: true,
                    ..SledCarNode::default()
                };
                self.elements[i].driver.path.clear();
                self.elements[i].driver.path.push(n0);

                let chased_car = self.elements[i]
                    .chased
                    .and_then(|cid| world.car(cid))
                    .cloned();
                let mut max_dist = 10.0;
                if let Some(ref cc) = chased_car {
                    if car.speed > 8.0 {
                        let mut angle = car.velocity.angle_to(cc.velocity);
                        if cc.pos.sub(car.pos).dot(car.velocity) < 0.0 {
                            angle = 0.0;
                        }
                        max_dist = angle * 40.0 / PI + 10.0;
                    }
                }
                let (mut n1_pos, _) = self.chased_world_pos(world, i, true);
                let dist_sq = n1_pos.sub(car.world_pos).square();
                if dist_sq > max_dist * max_dist {
                    self.elements[i].timer = 0;
                    self.elements[i].timer2 = 0;
                    self.elements[i].limit2 = 100_000.0;
                    self.elements[i].flags =
                        (self.elements[i].flags & !SLEDF_BESIDE) | SLEDF_STRAIGHT;
                } else if let Some(ref cc) = chased_car {
                    n1_pos = n1_pos.add(cc.velocity.scale(0.5));
                }
                let n1 = SledCarNode {
                    pos0: n1_pos,
                    distance0: n1_pos.sub(n0.pos0).magnitude(),
                    cur_lane: 0,
                    num_lanes: 1,
                    num_type2: 1,
                    speed: 1000.0,
                    reach_radius: 2.0,
                    priority: true,
                    ..SledCarNode::default()
                };
                self.elements[i].driver.path.push(n1);
                self.elements[i].driver.next_node = 1;
                if (self.elements[i].flags & (SLEDF_IN_FRONT | SLEDF_TO_SIDE)) == 0 {
                    self.elements[i].driver.tick_calls =
                        self.elements[i].driver.tick_calls.saturating_add(1);
                }

                let cur_flags = self.elements[i].flags;
                if (cur_flags & SLEDF_SLEDOVANI) != 0 {
                    if n1_pos.sub(car.world_pos).square() < 64.0 {
                        if let Some(c) = world.car_mut(car_id) {
                            c.brake = 1.0;
                        }
                    }
                    self.elements[i].driver.ignored_target = None;
                    self.elements[i].driver.ignored_chased = None;
                    self.elements[i].driver.chased = self.elements[i].chased;
                } else if (cur_flags & (SLEDF_ROBERTEK | SLEDF_ROBERTEK_ONCE)) != 0
                    && (cur_flags & (SLEDF_UNKNOWN_4000000 | SLEDF_UNKNOWN_8000000)) == 0
                {
                    let stopped = car.collision_actor;
                    if let Some(c) = world.car_mut(car_id) {
                        c.collision_actor = None;
                    }
                    if stopped.is_some() && stopped == self.elements[i].chased && dist_sq < 64.0 {
                        if let Some(c) = world.car_mut(car_id) {
                            c.collision_actor = self.elements[i].chased;
                            c.brake = 1.0;
                        }
                        self.elements[i].flags &= !SLEDF_ROBERTEK_ONCE;
                    }
                    if (self.elements[i].flags & SLEDF_ROBERTEK) != 0 {
                        let mut found1 = false;
                        let mut found2 = false;
                        let mut found3 = false;
                        let my_chased = self.elements[i].chased;
                        for (j, other) in self.elements.iter().enumerate().rev() {
                            if j != i && other.chased == my_chased {
                                if (other.flags
                                    & (SLEDF_BOKOVKA
                                        | SLEDF_UNKNOWN_1000
                                        | SLEDF_UNKNOWN_4000000
                                        | SLEDF_UNKNOWN_8000000))
                                    != 0
                                    && (other.flags & (SLEDF_AT_SIDE | SLEDF_TO_SIDE)) != 0
                                {
                                    if (other.flags & SLEDF_LEFT_SIDE) != 0 {
                                        found2 = true;
                                    } else {
                                        found1 = true;
                                    }
                                }
                                if (other.flags & (SLEDF_ROBERTEK | SLEDF_ROBERTEK_ONCE)) != 0 {
                                    found3 = true;
                                }
                            }
                        }
                        if found3
                            && (!found2 || !found1)
                            && (self.elements[i].flags & SLEDF_NATVRDO) == 0
                        {
                            let r = world.next_rand() % 100;
                            let pick = if r > 50 {
                                SLEDF_UNKNOWN_4000000
                            } else {
                                SLEDF_UNKNOWN_8000000
                            };
                            self.elements[i].flags |= pick | SLEDF_LEFT_SIDE | SLEDF_TO_SIDE;
                            if !found1 {
                                self.elements[i].flags &= !SLEDF_LEFT_SIDE;
                            }
                        }
                    }
                    self.elements[i].driver.ignored_target = self.elements[i].target;
                    self.elements[i].driver.ignored_chased = self.elements[i].chased;
                    self.elements[i].driver.chased = None;
                } else if (cur_flags
                    & (SLEDF_BOKOVKA
                        | SLEDF_UNKNOWN_1000
                        | SLEDF_UNKNOWN_4000000
                        | SLEDF_UNKNOWN_8000000))
                    != 0
                {
                    if let Some(ref cc) = chased_car {
                        if (cur_flags & SLEDF_AT_SIDE) != 0 {
                            let mut done = false;
                            self.elements[i].driver.ignored_target = self.elements[i].target;
                            self.elements[i].driver.ignored_chased = self.elements[i].chased;
                            self.elements[i].driver.chased = None;
                            let d = car.ai_pos(true).sub(cc.ai_pos(false));
                            let d_sq = d.square();
                            if (cur_flags & SLEDF_BOKOVKA) != 0 {
                                if d.dot(car.velocity) < 0.0
                                    || d_sq < 0.36
                                    || (d_sq < 1.0 && d.angle_to(car.model_dir) < 1.3)
                                {
                                    self.elements[i].flags &= !SLEDF_AT_SIDE;
                                    done = true;
                                }
                            } else {
                                if cc.last_wheel_pos.sub(car.ai_pos(true)).dot(car.velocity) < 0.0 {
                                    if let Some(c) = world.car_mut(car_id) {
                                        c.brake = 0.01;
                                    }
                                }
                                if car.speed - cc.speed > 1.0 {
                                    if let Some(c) = world.car_mut(car_id) {
                                        c.brake = 1.0;
                                    }
                                }
                                if d.angle_to(car.velocity) > 2.1
                                    || d_sq < 0.36
                                    || (d_sq < 1.0 && d.angle_to(car.model_dir) < 1.3)
                                {
                                    self.elements[i].flags &= !SLEDF_AT_SIDE;
                                    done = true;
                                }
                            }
                            if done {
                                self.elements[i].flags &=
                                    !(SLEDF_UNKNOWN_4000000 | SLEDF_UNKNOWN_8000000);
                            }
                        } else if (cur_flags & SLEDF_TO_SIDE) != 0 {
                            let (p1, p2, _, _) = cc.navigation_points(car.vehicle_size.x + 0.15);
                            let side_pt = if (cur_flags & SLEDF_LEFT_SIDE) != 0 {
                                p1
                            } else {
                                p2
                            };
                            let target_pt = cc.frame_matrix.transform_point(side_pt);
                            let mut vdir = cc.velocity;
                            vdir.normalize();
                            vdir = vdir.scale(car.vehicle_size.z);
                            let ray = target_pt.add(vdir).sub(car.ai_pos(true));
                            if world.test_line_chase(car.ai_pos(true), ray).is_none() {
                                if self.elements[i].driver.path.len() >= 2 {
                                    let p0 = self.elements[i].driver.path[0].pos0;
                                    self.elements[i].driver.path[1].pos0 = target_pt;
                                    self.elements[i].driver.path[1].distance0 =
                                        target_pt.sub(p0).magnitude();
                                }
                                if (cur_flags & SLEDF_BOKOVKA) != 0 {
                                    if cc.ai_pos(true).sub(car.ai_pos(true)).angle_to(car.velocity)
                                        > 1.2
                                    {
                                        self.elements[i].flags &= !SLEDF_TO_SIDE;
                                        if cc.velocity.angle_to(car.velocity) < 0.5 {
                                            self.elements[i].flags |= SLEDF_AT_SIDE;
                                        }
                                    }
                                } else if car
                                    .ai_pos(true)
                                    .sub(cc.ai_pos(false))
                                    .angle_to(car.velocity)
                                    < 1.2
                                {
                                    self.elements[i].flags &= !SLEDF_TO_SIDE;
                                    if cc.velocity.angle_to(car.velocity) < 0.5 {
                                        self.elements[i].flags |= SLEDF_AT_SIDE;
                                    }
                                }
                                self.elements[i].driver.tick_calls =
                                    self.elements[i].driver.tick_calls.saturating_add(1);
                            } else {
                                self.elements[i].flags &= !SLEDF_TO_SIDE;
                                if let Some(c) = world.car_mut(car_id) {
                                    c.brake = 1.0;
                                }
                            }
                        } else {
                            if cc.velocity.angle_to(car.velocity) < 0.5
                                && cc.pos.sub(car.pos).dot(car.velocity) > 0.0
                            {
                                let mut found1 = false;
                                let mut found2 = false;
                                let my_chased = self.elements[i].chased;
                                for (j, other) in self.elements.iter().enumerate().rev() {
                                    if j != i
                                        && (other.flags
                                            & (SLEDF_BOKOVKA
                                                | SLEDF_UNKNOWN_1000
                                                | SLEDF_UNKNOWN_4000000
                                                | SLEDF_UNKNOWN_8000000))
                                            != 0
                                        && (other.flags & (SLEDF_AT_SIDE | SLEDF_TO_SIDE)) != 0
                                        && other.chased == my_chased
                                    {
                                        if (other.flags & SLEDF_LEFT_SIDE) != 0 {
                                            found1 = true;
                                        } else {
                                            found2 = true;
                                        }
                                    }
                                }
                                // Safe guard: the original C++ tested `elements[j]` after loop underflow;
                                // in safe Rust we check this element's own flags.
                                if (found1 || found2)
                                    && (self.elements[i].flags
                                        & (SLEDF_UNKNOWN_4000000 | SLEDF_UNKNOWN_8000000))
                                        == 0
                                {
                                    self.elements[i].flags =
                                        (self.elements[i].flags & !SLEDF_LEFT_SIDE) | SLEDF_TO_SIDE;
                                    if !found1 {
                                        self.elements[i].flags |= SLEDF_LEFT_SIDE;
                                    } else if found2 {
                                        self.elements[i].flags &= !SLEDF_TO_SIDE;
                                        if (self.elements[i].flags & SLEDF_NATVRDO) == 0 {
                                            self.elements[i].flags |= SLEDF_ROBERTEK_ONCE;
                                        }
                                    }
                                } else {
                                    Self::try_pick_open_side(
                                        world,
                                        &car,
                                        cc,
                                        &mut self.elements[i].flags,
                                    );
                                }
                                if (self.elements[i].flags & SLEDF_TO_SIDE) == 0
                                    && cc.world_pos.sub(car.ai_pos(true)).square() < 25.0
                                {
                                    if let Some(c) = world.car_mut(car_id) {
                                        c.brake = 1.0;
                                    }
                                }
                            }
                            self.elements[i].driver.ignored_target = None;
                            self.elements[i].driver.ignored_chased = None;
                            self.elements[i].driver.chased = self.elements[i].chased;
                        }
                    }
                } else if (cur_flags & SLEDF_ZPET_NI_KROK) != 0 {
                    if let Some(ref cc) = chased_car {
                        if (cur_flags & SLEDF_IN_FRONT) != 0 {
                            self.elements[i].driver.ignored_target = self.elements[i].target;
                            self.elements[i].driver.ignored_chased = self.elements[i].chased;
                            self.elements[i].driver.chased = None;
                            let mut vdir = cc.velocity;
                            vdir.normalize();
                            let target_pt =
                                vdir.scale(car.vehicle_size.z + 5.0).add(cc.ai_pos(true));
                            if self.elements[i].driver.path.len() >= 2 {
                                let p0 = self.elements[i].driver.path[0].pos0;
                                self.elements[i].driver.path[1].pos0 = target_pt;
                                self.elements[i].driver.path[1].distance0 =
                                    target_pt.sub(p0).magnitude();
                            }
                            self.elements[i].driver.tick_calls =
                                self.elements[i].driver.tick_calls.saturating_add(1);
                            if car.pos.sub(cc.ai_pos(true)).angle_to(cc.velocity) < 0.25 {
                                if let Some(c) = world.car_mut(car_id) {
                                    c.brake = 1.0;
                                }
                            }
                            if cc.pos.sub(car.ai_pos(false)).dot(car.velocity) > 0.0 {
                                self.elements[i].flags &= !SLEDF_IN_FRONT;
                            }
                        } else if (cur_flags & SLEDF_TO_SIDE) != 0 {
                            let (p1, p2, _, _) = cc.navigation_points(car.vehicle_size.x + 0.15);
                            let side_pt = if (cur_flags & SLEDF_LEFT_SIDE) != 0 {
                                p1
                            } else {
                                p2
                            };
                            let wp = cc.frame_matrix.transform_point(side_pt);
                            let mut vdir = cc.velocity;
                            vdir.normalize();
                            let target_pt = wp.add(vdir.scale(car.vehicle_size.z));
                            let ray = target_pt.sub(car.ai_pos(true));
                            if world.test_line_chase(car.ai_pos(true), ray).is_none() {
                                if self.elements[i].driver.path.len() >= 2 {
                                    let p0 = self.elements[i].driver.path[0].pos0;
                                    self.elements[i].driver.path[1].pos0 = target_pt;
                                    self.elements[i].driver.path[1].distance0 =
                                        target_pt.sub(p0).magnitude();
                                }
                                if cc.ai_pos(true).sub(car.ai_pos(false)).dot(cc.velocity) < 0.0 {
                                    self.elements[i].flags &= !SLEDF_TO_SIDE;
                                    if cc.velocity.angle_to(car.velocity) < 0.5 {
                                        self.elements[i].flags |= SLEDF_IN_FRONT;
                                    }
                                }
                                self.elements[i].driver.tick_calls =
                                    self.elements[i].driver.tick_calls.saturating_add(1);
                            } else {
                                self.elements[i].flags &= !SLEDF_TO_SIDE;
                                if let Some(c) = world.car_mut(car_id) {
                                    c.brake = 1.0;
                                }
                            }
                        } else {
                            if cc.velocity.angle_to(car.velocity) < 0.5
                                && cc.pos.sub(car.pos).dot(car.velocity) > 0.0
                            {
                                Self::try_pick_open_side(
                                    world,
                                    &car,
                                    cc,
                                    &mut self.elements[i].flags,
                                );
                                if (self.elements[i].flags & SLEDF_TO_SIDE) == 0
                                    && cc.world_pos.sub(car.ai_pos(true)).square() < 25.0
                                {
                                    if let Some(c) = world.car_mut(car_id) {
                                        c.brake = 1.0;
                                    }
                                }
                            }
                            self.elements[i].driver.ignored_target = None;
                            self.elements[i].driver.ignored_chased = None;
                            self.elements[i].driver.chased = self.elements[i].chased;
                        }
                    }
                }
            }
        } else {
            self.elements[i].driver.tick_calls =
                self.elements[i].driver.tick_calls.saturating_add(1);
        }

        self.apply_damage_and_stuck_checks(
            world,
            i,
            dt,
            SLED_STATUS_DONE,
            SLED_STATUS_DONE,
            false,
            true,
        );

        let chased_car = self.elements[i].chased.and_then(|cid| world.car(cid));
        if let Some(cc) = chased_car {
            if cc.power_applied {
                self.elements[i].timer = 0;
            } else {
                self.elements[i].timer = self.elements[i].timer.saturating_add(dt);
                if self.elements[i].timer > 500 && cc.speed < 1.5 {
                    self.elements[i].status = SLED_STATUS_DONE;
                }
            }
        } else {
            self.elements[i].status = SLED_STATUS_DONE;
        }
    }

    fn tick_escape_mode<W: SledWorld>(&mut self, world: &mut W, i: usize, dt: u32) {
        let car_id = self.elements[i].car_id;
        self.elements[i].driver.mode = DRIVER_MODE_CHASE;
        if (self.elements[i].driver.flags & DRIVER_FLAGS_INSERTED_NODE) == 0 {
            self.elements[i].driver.tick_calls =
                self.elements[i].driver.tick_calls.saturating_add(1);
            if (self.elements[i].flags & SLEDF_PUSH_THROUGH) == 0 {
                let (tpos, _) = self.chased_world_pos(world, i, true);
                let lim = self.elements[i].limit;
                let lim2 = self.elements[i].limit2;
                if let Some(car) = world.car_mut(car_id) {
                    let dir = tpos.sub(car.world_pos);
                    if dir.square() > lim && car.speed > lim2 && car.velocity.dot(dir) < 0.0 {
                        car.brake = 1.0;
                    }
                }
            } else {
                self.elements[i].timer = self.elements[i].timer.saturating_add(dt);
                if self.elements[i].timer > 15_000 {
                    self.elements[i].flags &= !SLEDF_PUSH_THROUGH;
                    self.elements[i].driver.road_speeds = false;
                    self.elements[i].timer = 0;
                }
            }
        } else {
            self.elements[i].driver.tick_calls =
                self.elements[i].driver.tick_calls.saturating_add(1);
        }
        if self.elements[i].driver.next_node == 0 {
            self.elements[i].status = SLED_STATUS_DONE;
        }
        self.apply_damage_and_stuck_checks(
            world,
            i,
            dt,
            SLED_STATUS_FAILED,
            SLED_STATUS_FAILED,
            false,
            false,
        );
    }

    fn tick_move_roads_mode<W: SledWorld>(&mut self, world: &W, i: usize, dt: u32) {
        let car_id = self.elements[i].car_id;
        self.elements[i].driver.mode = DRIVER_MODE_TRAFFIC;
        self.elements[i].driver.tick_calls = self.elements[i].driver.tick_calls.saturating_add(1);
        if self.elements[i].driver.next_node == 0 {
            self.elements[i].status = SLED_STATUS_DONE;
        }
        if (self.elements[i].flags & SLEDF_NATVRDO) == 0 {
            let stopped = world
                .car(car_id)
                .map(|c| c.engine_on && c.speed < 1.0)
                .unwrap_or(false);
            if stopped {
                self.elements[i].timer = self.elements[i].timer.saturating_add(dt);
            } else {
                self.elements[i].timer = 0;
            }
            if self.elements[i].timer > 2000 {
                if self.elements[i].driver.blocking_car.is_some() {
                    let red_sem = self.elements[i]
                        .driver
                        .path
                        .get(self.elements[i].driver.next_node)
                        .and_then(|n| n.semaphore_phase)
                        .and_then(|ph| PHASE_COLORS.get(ph).copied())
                        .map(|color| (color & SEMAPHORE_GREEN) == 0)
                        .unwrap_or(false);
                    if red_sem {
                        self.elements[i].timer = self.elements[i].timer.saturating_sub(dt);
                    } else if self.elements[i].timer > 15_000 {
                        self.elements[i].flags |= SLEDF_PUSH_THROUGH;
                        self.elements[i].driver.road_speeds = true;
                        self.elements[i].timer = 0;
                    }
                } else {
                    self.elements[i].flags |= SLEDF_PUSH_THROUGH;
                    self.elements[i].driver.road_speeds = true;
                    self.elements[i].timer = 0;
                }
            }
        }
    }

    fn tick_horn_and_brakes<W: SledWorld>(&mut self, world: &mut W, i: usize, dt: u32) {
        let car_id = self.elements[i].car_id;
        let Some(car) = world.car(car_id).cloned() else {
            return;
        };
        if !car.siren && (self.elements[i].flags & SLEDF_PUSH_THROUGH) == 0 {
            self.elements[i].horn_time = self.elements[i].horn_time.saturating_sub(dt as i32);
            let traffic = world.traffic_car_positions();
            let mut f = car.speed / 28.0;
            if f > 1.0 {
                f = 1.0;
            }
            let max_sq = f * 2500.0;
            let mut found_ahead = false;
            for tpos in traffic.iter().rev() {
                let dir = tpos.sub(car.pos);
                if dir.square() < max_sq && dir.angle_to(car.velocity) < 0.5 {
                    found_ahead = true;
                    break;
                }
            }
            if self.elements[i].horn_time > 0 {
                if let Some(c) = world.car_mut(car_id) {
                    c.horn = true;
                }
            } else {
                if let Some(c) = world.car_mut(car_id) {
                    c.horn = false;
                }
                if !found_ahead {
                    self.elements[i].horn_time = -1;
                }
            }
            let threshold = -200 - ((world.next_rand() % 800) as i32);
            if car.speed > 4.0 && self.elements[i].horn_time < threshold {
                self.elements[i].horn_time = (world.next_rand() % 600) as i32 + 200;
            }
        }

        if (self.elements[i].flags & SLEDF_ESCAPE) == 0 {
            if self.elements[i].chased != self.elements[i].target {
                if let Some(cc) = self.elements[i]
                    .chased
                    .and_then(|cid| world.car(cid))
                    .cloned()
                {
                    let dist_sq = car.pos.sub(cc.pos).square();
                    let mut brake = false;
                    if cc.speed < 2.0 && dist_sq < 900.0 {
                        if dist_sq > 225.0 {
                            if car.speed > 14.0 {
                                brake = true;
                            }
                        } else if car.speed > 5.0 {
                            brake = true;
                        }
                    } else if dist_sq < 400.0 {
                        if (self.elements[i].flags & (SLEDF_ROBERTEK | SLEDF_ROBERTEK_ONCE)) != 0 {
                            if car.speed - cc.speed > 15.0 && car.speed > 15.0 {
                                brake = true;
                            }
                        } else if dist_sq < 225.0 {
                            if car.speed - cc.speed > 4.0 {
                                brake = true;
                            }
                        } else if car.speed - cc.speed > 4.0 && car.speed > 17.0 {
                            brake = true;
                        }
                    }
                    if brake {
                        if let Some(c) = world.car_mut(car_id) {
                            c.brake = 1.0;
                        }
                    }
                }
            } else if let Some(chased_id) = self.elements[i].chased {
                if let Some(chased_actor) = world.actor(chased_id) {
                    let dist_sq = car.pos.sub(chased_actor.pos).square();
                    let mut brake = false;
                    if dist_sq < 1600.0 && car.speed > 14.0 {
                        brake = true;
                    }
                    if dist_sq < 225.0 {
                        if car.speed > 2.5 {
                            brake = true;
                        }
                    } else if dist_sq < 625.0 && car.speed > 5.0 {
                        brake = true;
                    }
                    if brake {
                        if let Some(c) = world.car_mut(car_id) {
                            c.brake = 1.0;
                        }
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Group 4: AI Character Contact Log (`ai_character_log`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AiEventHit {
    pub damage: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AiCharacterLog {
    pub character_id: u32,
    pub encounters: u32,
    pub relation: u32,
    pub damage_dealt: f32,
    pub damage_taken: f32,
    pub provocation: f32,
    pub contact_time: u32,
    pub contact_end: u32,
    pub event_time: u32,
    pub seen_time: u32,
    pub heard_time: u32,
    pub smelled_time: u32,
    pub armed_time: u32,
    pub shot_time: u32,
    pub tick_time: u32,
    pub damage_rate: f32,
    pub damage_rate_avg: f32,
    pub hostility: f32,
    pub ohrozeni: f32,
    pub anger: f32,
    pub fear: f32,
}

impl AiCharacterLog {
    /// Port of `ai_character_log::NewContact` (`0xf6a60`).
    pub fn new_contact(&mut self, character_id: u32, relation: u32, game_time: u32) {
        self.character_id = character_id;
        self.relation = relation;
        self.damage_taken = 0.0;
        self.damage_dealt = 0.0;
        self.provocation = 0.0;
        self.damage_rate = 0.0;
        self.damage_rate_avg = 0.0;
        self.contact_time = 0;
        self.contact_end = 0;
        self.encounters = 0;
        self.seen_time = 0;
        self.heard_time = 0;
        self.smelled_time = 0;
        self.armed_time = 0;
        self.shot_time = 0;
        self.hostility = 0.0;
        self.ohrozeni = 0.0;
        self.anger = 0.0;
        self.fear = 0.0;
        self.tick_time = game_time;
    }

    /// Port of `ai_character_log::EventHit` (`0xf7500`).
    pub fn event_hit(&mut self, hit: &AiEventHit, game_time: u32) {
        let dmg = if hit.damage.is_finite() {
            hit.damage
        } else {
            0.0
        };
        if self.contact_time == 0 {
            self.contact_time = game_time;
            self.contact_end = game_time.saturating_add(30_000);
            self.encounters = self.encounters.saturating_add(1);
            self.damage_taken = dmg;
            self.damage_dealt = 0.0;
        } else {
            self.contact_end = game_time.saturating_add(30_000);
            self.damage_taken += dmg;
        }
        match self.relation {
            LOGREL_FRIEND => {
                if self.hostility > 1.25 {
                    self.relation = LOGREL_ENEMY;
                } else if self.hostility > 1.125 {
                    self.relation = LOGREL_SUSPECT;
                }
            }
            LOGREL_SUSPECT | LOGREL_NEUTRAL => {
                self.relation = LOGREL_ENEMY;
            }
            _ => {}
        }
    }

    /// Port of `ai_character_log::EventEnemyHit` (`0xf75b0`).
    pub fn event_enemy_hit(&mut self, hit: &AiEventHit, game_time: u32) {
        let dmg = if hit.damage.is_finite() {
            hit.damage
        } else {
            0.0
        };
        if self.contact_time == 0 {
            self.contact_time = game_time;
            self.contact_end = game_time.saturating_add(30_000);
            self.encounters = self.encounters.saturating_add(1);
            self.damage_taken = 0.0;
            self.damage_dealt = dmg;
        } else {
            self.contact_end = game_time.saturating_add(30_000);
            self.damage_dealt += dmg;
        }
    }

    /// Port of `ai_character_log::EventFriendHit` (`0xf7620`).
    pub fn event_friend_hit(&mut self, damage: f32, game_time: u32) {
        let dmg = if damage.is_finite() { damage } else { 0.0 };
        if self.contact_time == 0 {
            self.contact_time = game_time;
            self.contact_end = game_time.saturating_add(30_000);
            self.encounters = self.encounters.saturating_add(1);
            self.damage_taken = 0.0;
            self.damage_dealt = 0.0;
            self.provocation = dmg;
        } else {
            self.contact_end = game_time.saturating_add(30_000);
            self.provocation += dmg;
        }
        if matches!(self.relation, LOGREL_SUSPECT | LOGREL_NEUTRAL) {
            self.relation = LOGREL_ENEMY;
        }
    }

    /// Port of `ai_character_log::EventVisualCon` (`0xf76b0`).
    pub fn event_visual_con(&mut self, see: bool, game_time: u32) {
        if see {
            if self.contact_time > 0 {
                return;
            }
            self.contact_time = game_time;
            self.contact_end = game_time.saturating_add(20_000);
            self.encounters = self.encounters.saturating_add(1);
            self.damage_taken = 0.0;
            self.damage_dealt = 0.0;
            self.damage_rate = self.damage_rate_avg;
        } else if self.contact_time != 0 {
            if self.contact_end == 0 {
                self.contact_end = game_time.saturating_add(20_000);
            } else if self.contact_end.saturating_sub(game_time) > 10_000 {
                self.contact_end = game_time.saturating_add(10_000);
            }
        }
    }

    /// Port of `ai_character_log::EventSoundCon` (`0xf7730`).
    pub fn event_sound_con(&mut self, game_time: u32) {
        let target_end = game_time.saturating_add(10_000);
        if self.contact_time > 0 {
            if target_end > self.contact_end {
                self.contact_end = target_end;
            }
        } else {
            self.contact_time = game_time;
            self.contact_end = target_end;
            self.encounters = self.encounters.saturating_add(1);
            self.damage_taken = 0.0;
            self.damage_dealt = 0.0;
            self.damage_rate = self.damage_rate_avg;
        }
    }
}

// ---------------------------------------------------------------------------
// Group 5: AI Checkbuilder & Checkpoint Descriptor (`ai_manager`, `ai_check_desc`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Default)]
pub struct AiManager;

impl AiManager {
    /// Port of `ai_manager::RotateVect` (`0xf8330`).
    ///
    /// Rotates `v` about the Y axis by `angle` using Mafia's row-vector rotation matrix:
    /// `m(0,0)=m(2,2)=cos`, `m(0,2)=sin`, `m(2,0)=-sin`.
    pub fn rotate_vect(v: &mut Vec3, angle: f32) {
        if !v.is_finite() || !angle.is_finite() {
            return;
        }
        let s = angle.sin();
        let c = angle.cos();
        let mut m = Mat4::identity();
        m.m[0][0] = c;
        m.m[2][2] = c;
        m.m[0][2] = s;
        m.m[2][0] = -s;
        *v = m.rotate_vec(*v);
    }

    /// Port of `ai_manager::GetOrientation` (`0xf8390`).
    ///
    /// Returns the index `0..8` of the `DIR8_TABLE_N` direction nearest to horizontal `dir`.
    pub fn get_orientation(dir: Vec3) -> u32 {
        if !dir.x.is_finite() || !dir.z.is_finite() {
            return 0;
        }
        let ref_v = Vec2::new(DIR8_TABLE_N[0].x, DIR8_TABLE_N[0].z);
        let mut flat = Vec2::new(dir.x, dir.z);
        let len = flat.magnitude();
        if len > MRG_ZERO {
            let r = 1.0 / len;
            flat.x *= r;
            flat.y *= r;
        }
        let mut angle = angle_to_2(flat, ref_v);
        if angle < 0.0 {
            angle += 2.0 * PI;
        }
        (((angle + PI / 8.0) * (4.0 / PI)) as u32) & 7
    }

    /// Port of `ai_manager::TestSpace8RExt` (`0xf8030`).
    ///
    /// Casts 3 rays per direction (center, `+0.25` rad, `-0.25` rad) up to `range`, averages
    /// their lengths with `* 0.3334`, computes `limit = avg(lens) - 0.25`, and sets bit `1 << k`
    /// for every direction `k` with `limit <= lens[k]`.
    pub fn test_space_8r_ext<F>(
        pos: Vec3,
        range: f32,
        threshold: Option<&mut f32>,
        mut test_line_v: F,
    ) -> u32
    where
        F: FnMut(Vec3, Vec3) -> Option<Vec3>,
    {
        if !pos.is_finite() || !range.is_finite() || range < 0.0 {
            if let Some(th) = threshold {
                *th = 0.0;
            }
            return 0;
        }
        let mut space = 0u32;
        let mut sum = 0.0f32;
        let mut lens = [0.0f32; 8];
        for (i, &unit_dir) in DIR8_TABLE_N.iter().enumerate() {
            let mut dir = unit_dir.scale(range);
            let len0 = match test_line_v(pos, dir) {
                Some(hit) if hit.is_finite() => hit.sub(pos).magnitude(),
                _ => range,
            };
            Self::rotate_vect(&mut dir, 0.25);
            let len1 = match test_line_v(pos, dir) {
                Some(hit) if hit.is_finite() => hit.sub(pos).magnitude(),
                _ => range,
            };
            Self::rotate_vect(&mut dir, -0.5);
            let len2 = match test_line_v(pos, dir) {
                Some(hit) if hit.is_finite() => hit.sub(pos).magnitude(),
                _ => range,
            };
            lens[i] = (len2 + len1 + len0) * 0.3334;
        }
        for &l in &lens {
            sum += l;
        }
        let limit = sum / 8.0 - 0.25;
        for (k, &l) in lens.iter().enumerate() {
            if limit <= l {
                space |= 1u32 << k;
            }
        }
        if let Some(th) = threshold {
            *th = limit;
        }
        space
    }
}

/// Checkpoint descriptor unpacked from packed dwords (`ai_check_desc`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AiCheckDesc {
    pub unknown_0: u32,
    pub unknown_4: u32,
    pub unknown_8: u32,
    pub unknown_c: u32,
    pub unknown_10: u32,
    pub range_scale: f32,
    pub unknown_18: f32,
    pub width: f32,
}

impl AiCheckDesc {
    /// Port of `ai_check_desc::UNPACKDATA` (`0xf9250`).
    pub fn unpack_data(&mut self, data: u32) {
        self.unknown_0 = data >> 24;
        self.unknown_4 = (data >> 20) & 0xf;
        self.unknown_8 = (data >> 16) & 0xf;
        self.unknown_c = (data >> 8) & 0xff;
        self.unknown_10 = data & 0xff;
    }

    /// Port of `ai_check_desc::UNPACKRANGES` (`0xf9290`).
    pub fn unpack_ranges(&mut self, data: u32) {
        self.width = (data & 0xffff) as f32 * 0.01;
        self.unknown_18 = ((data >> 16) & 0xff) as f32 * 0.25;
        self.range_scale = (data >> 24) as f32 * 0.25;
    }
}

// ---------------------------------------------------------------------------
// Group 6: AI Vision Logs (`ai_vis_logs`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AiVisEntry {
    pub next_time: u32,
    pub distance: f32,
    pub visible_bits: u32,
    pub bone: u32,
    pub actor_id: Option<u32>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AiVisualContact {
    pub actor_id: u32,
    pub level: f32,
    pub first_time: u32,
    pub time: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct VisActorSnapshot {
    pub id: u32,
    pub actor_type: u32,
    pub alive: bool,
    pub dead: bool,
    pub world_pos: Vec3,
    pub speed_vec: Vec3,
    pub car_id: Option<u32>,
    pub killer_id: Option<u32>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VisDynCollHit {
    pub owner_id: Option<u32>,
    pub owner_type: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct OhrozeniScale {
    pub time: u32,
    pub value: f32,
    pub rate: f32,
}

/// Environment hooks for `AiVisLogs::tick`.
pub trait VisWorld {
    fn game_time(&self) -> u32;
    fn owner_head_pos(&self) -> Vec3;
    fn owner_head_dir(&self) -> Vec3;
    fn owner_visible_range(&self) -> f32;
    fn owner_car_id(&self) -> Option<u32>;
    fn owner_zrak(&self) -> f32;
    fn owner_ai_state(&self) -> u32;
    fn active_actors(&self) -> Vec<VisActorSnapshot>;
    fn mission_actors(&self) -> Vec<VisActorSnapshot>;
    fn actor_by_id(&self, id: u32) -> Option<VisActorSnapshot>;
    fn bone_world_pos(&self, actor_id: u32, bone_name: &str) -> Option<Vec3>;
    fn test_line_h(&self, from: Vec3, dir: Vec3, flags1: u32, flags2: u32) -> bool;
    fn find_dynamic_colls_in_line(&self, from: Vec3, dir: Vec3, flags: u32) -> Vec<VisDynCollHit>;
    fn test_col_hierarchy(&self, from: Vec3, dir: Vec3, owner_id: u32) -> bool;
    fn log_of(&self, actor_id: u32) -> Option<AiCharacterLog>;
    fn has_log(&self, actor_id: u32) -> bool;
    fn add_provocation(&mut self, actor_id: u32, amount: f32);
    fn new_visual_con(&mut self, con: AiVisualContact);
    fn cancel_visual_con(&mut self, actor_id: u32);
    fn set_ohrozeni_scale(&mut self, scale: OhrozeniScale);
    fn dispatch_event(&mut self, actor_id: u32, event_id: u32);
    fn talkman_say_corpse(&mut self);
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiVisLogs {
    pub entries: [AiVisEntry; VISLOG_ENTRIES],
    pub tick_time: u32,
    pub corpse_time: u32,
    pub locked_entry: u32,
    pub owner_id: u32,
}

impl Default for AiVisLogs {
    fn default() -> Self {
        let mut logs = Self {
            entries: [AiVisEntry::default(); VISLOG_ENTRIES],
            tick_time: 0,
            corpse_time: 0,
            locked_entry: VISLOG_NONE,
            owner_id: 0,
        };
        logs.init(0);
        logs
    }
}

impl AiVisLogs {
    /// Port of `ai_vis_logs::Init` (`0x106340`).
    pub fn init(&mut self, owner_id: u32) {
        self.owner_id = owner_id;
        for entry in &mut self.entries {
            entry.next_time = 0;
            entry.distance = VISLOG_NONE as f32;
            entry.visible_bits = 0;
            entry.bone = (VISLOG_BONES - 1) as u32;
            entry.actor_id = None;
        }
        self.locked_entry = VISLOG_NONE;
        self.tick_time = 0;
        self.corpse_time = 0;
    }

    /// Port of `ai_vis_logs::AddEntity` (`0x106390`).
    pub fn add_entity(&mut self, entity_id: u32, distance: f32, lock: bool) -> bool {
        if !distance.is_finite() {
            return false;
        }
        let mut slot: Option<usize> = None;
        let mut best = -1.0f32;
        for (i, entry) in self.entries.iter_mut().enumerate() {
            if entry.actor_id == Some(entity_id) {
                entry.distance = distance;
                return true;
            }
            if (distance < entry.distance || lock)
                && entry.distance > best
                && (self.locked_entry != i as u32 || lock)
            {
                best = entry.distance;
                slot = Some(i);
            }
        }
        if let Some(idx) = slot {
            let e = &mut self.entries[idx];
            e.actor_id = Some(entity_id);
            e.next_time = 0;
            e.distance = distance;
            e.visible_bits = 0;
            if lock {
                self.locked_entry = idx as u32;
            }
            return true;
        }
        false
    }

    /// Port of `ai_vis_logs::DelEntity` (`0x106440`).
    pub fn del_entity(&mut self, entity_id: u32, unlock: bool) {
        for entry in &mut self.entries {
            if entry.actor_id == Some(entity_id) {
                entry.actor_id = None;
                entry.distance = VISLOG_NONE as f32;
                entry.visible_bits = 0;
                entry.bone = (VISLOG_BONES - 1) as u32;
                if unlock {
                    self.locked_entry = VISLOG_NONE;
                }
                return;
            }
        }
    }

    /// Port of `ai_vis_logs::Tick` (`0x1064a0`).
    pub fn tick<W: VisWorld>(&mut self, world: &mut W) {
        let time = world.game_time();
        let head = world.owner_head_pos();
        let head_dir = world.owner_head_dir();
        let vis_range = world.owner_visible_range();
        let owner_car = world.owner_car_id();

        if !head.is_finite() || !head_dir.is_finite() || !vis_range.is_finite() {
            return;
        }

        // Phase 1: refresh candidate characters every 1000 ms.
        if self.tick_time < time {
            self.tick_time = time.saturating_add(1000);
            let actors = world.active_actors();
            for act in actors {
                let is_player = act.actor_type == ACTOR_PLAYER;
                if act.actor_type != ACTOR_ENTITY && !is_player {
                    continue;
                }
                if act.id == self.owner_id {
                    continue;
                }
                if !act.alive {
                    world.cancel_visual_con(act.id);
                    self.del_entity(act.id, is_player);
                    continue;
                }
                let mut diff = act.world_pos.sub(head);
                let dist = diff.magnitude() + 0.001;
                if vis_range > dist && dist > MRG_ZERO {
                    diff = diff.scale(1.0 / dist);
                    if head_dir.dot(diff) > -0.26 {
                        if !self.add_entity(act.id, dist, is_player) {
                            world.cancel_visual_con(act.id);
                        }
                        continue;
                    }
                    world.cancel_visual_con(act.id);
                    self.del_entity(act.id, is_player);
                } else {
                    world.cancel_visual_con(act.id);
                    self.del_entity(act.id, is_player);
                }
            }
        }

        // Phase 2: per-entry bone raycast & visual contact level.
        for n in 0..VISLOG_ENTRIES {
            let Some(act_id) = self.entries[n].actor_id else {
                continue;
            };
            if self.entries[n].next_time >= time {
                continue;
            }
            let log = world.log_of(act_id);
            if let Some(ref l) = log {
                if l.relation == LOGREL_FRIEND {
                    continue;
                }
            }
            let Some(act) = world.actor_by_id(act_id) else {
                continue;
            };
            let diff_pos = act.world_pos.sub(head);
            self.entries[n].distance = diff_pos.magnitude();
            let mut next = time.saturating_add(167);
            if let Some(ref l) = log {
                if l.relation == LOGREL_NEUTRAL {
                    next = next.saturating_add(200);
                }
            }
            self.entries[n].next_time = next;
            if !self.entries[n].distance.is_finite() || self.entries[n].distance >= vis_range {
                world.cancel_visual_con(act_id);
                continue;
            }
            let next_bone = (self.entries[n].bone.wrapping_add(1)) % (VISLOG_BONES as u32);
            self.entries[n].bone = next_bone;
            let bone_pos = world
                .bone_world_pos(act_id, VIS_BONE_NAMES[next_bone as usize])
                .unwrap_or(act.world_pos);
            let bone_diff = bone_pos.sub(head);

            let mut visible = true;
            if world.test_line_h(head, bone_diff, COLF_ALL, COLF2_SEE_THROUGH) {
                visible = false;
            } else {
                let colls = world.find_dynamic_colls_in_line(head, bone_diff, WATCH_COLL_FLAGS);
                for hit in colls {
                    let Some(oid) = hit.owner_id else {
                        continue;
                    };
                    if oid == act_id || owner_car == Some(oid) {
                        continue;
                    }
                    if (act.actor_type == ACTOR_PLAYER || act.actor_type == ACTOR_ENTITY)
                        && act.car_id == Some(oid)
                    {
                        continue;
                    }
                    match hit.owner_type {
                        ACTOR_CAR | ACTOR_DOOR | ACTOR_RAILWAY => {
                            if !world.test_col_hierarchy(head, bone_diff, oid) {
                                continue;
                            }
                            visible = false;
                        }
                        _ => {
                            visible = false;
                        }
                    }
                    if !visible {
                        break;
                    }
                }
            }

            let bit = 1u32 << next_bone;
            if visible {
                if (self.entries[n].visible_bits & bit) != 0 {
                    self.entries[n].next_time = self.entries[n].next_time.saturating_add(334);
                }
                self.entries[n].visible_bits |= bit;
            } else {
                // Preserves original `!entries[n].visible_bits & (1 << bone)` semantics:
                // when `visible_bits == 0` and `bone == 0`, `!0 == 1` and `(1 & 1) != 0`.
                let was_zero = u32::from(self.entries[n].visible_bits == 0);
                if (was_zero & bit) != 0 {
                    self.entries[n].next_time = self.entries[n].next_time.saturating_add(334);
                }
                self.entries[n].visible_bits &= !bit;
            }

            let mut level = 0.0f32;
            for (k, &w) in VIS_BODY_WEIGHTS.iter().enumerate() {
                if (self.entries[n].visible_bits & (1u32 << k)) != 0 {
                    level += w;
                }
            }
            let mut norm_diff = diff_pos;
            norm_diff.normalize();
            let d = self.entries[n].distance;
            let dist_factor = if d < 4.0 {
                2.0 - d * 0.25
            } else {
                1.0 - (d - 4.0) / 100.0
            };
            level *= dist_factor;
            level *= head_dir.dot(norm_diff);
            let speed = act.speed_vec.magnitude();
            let speed_factor = if speed < 1.0 {
                speed + 1.0
            } else if speed < 2.0 {
                (speed - 1.0) * 0.1111 + 2.0
            } else {
                3.0
            };
            level *= speed_factor;
            level = level.clamp(0.0, 1.0);

            let con = AiVisualContact {
                actor_id: act_id,
                level,
                first_time: time,
                time,
            };
            if 1.05 - world.owner_zrak() < con.level {
                world.new_visual_con(con);
            } else {
                world.cancel_visual_con(act_id);
            }
        }

        // Phase 3: scan mission actors for visible corpses every 2000 ms.
        if self.corpse_time < time {
            self.corpse_time = time.saturating_add(2000);
            if vis_range > 0.0 {
                let actors = world.mission_actors();
                let vis_range_sq = vis_range * vis_range;
                for corpse in actors {
                    if corpse.actor_type != ACTOR_ENTITY || !corpse.dead {
                        continue;
                    }
                    if !corpse.world_pos.is_finite() {
                        continue;
                    }
                    let v = Vec3::new(
                        corpse.world_pos.x,
                        corpse.world_pos.y + 0.25,
                        corpse.world_pos.z,
                    );
                    let diff = v.sub(head);
                    let sq = diff.square();
                    if !sq.is_finite() || vis_range_sq < sq {
                        continue;
                    }
                    // Original computes normalized copy (unused) and dots unnormalized `diff`.
                    let mut _dir = diff;
                    _dir.normalize();
                    let dot = head_dir.dot(diff);
                    if !dot.is_finite() || dot < 0.18 {
                        continue;
                    }
                    if world.test_line_h(head, diff, COLF_ALL, COLF2_SEE_THROUGH) {
                        continue;
                    }
                    let mut visible = true;
                    let colls = world.find_dynamic_colls_in_line(head, diff, WATCH_COLL_FLAGS);
                    for hit in colls {
                        let Some(oid) = hit.owner_id else {
                            continue;
                        };
                        if corpse.car_id == Some(oid) || owner_car == Some(oid) {
                            continue;
                        }
                        match hit.owner_type {
                            ACTOR_CAR | ACTOR_DOOR | ACTOR_RAILWAY => {
                                if !world.test_col_hierarchy(head, diff, oid) {
                                    continue;
                                }
                                visible = false;
                            }
                            _ => {
                                visible = false;
                            }
                        }
                    }
                    if !visible {
                        continue;
                    }
                    if let Some(log) = world.log_of(corpse.id) {
                        if log.encounters == VISLOG_NONE {
                            continue;
                        }
                    }
                    let state = world.owner_ai_state();
                    if state != ENTITY_STATE_FIGHT && state != ENTITY_STATE_PANIC {
                        world.talkman_say_corpse();
                    }
                    if !world.has_log(corpse.id) {
                        world.set_ohrozeni_scale(OhrozeniScale {
                            time: 10_000,
                            value: 2.0,
                            rate: -0.0001,
                        });
                        world.dispatch_event(corpse.id, ENTITY_EVENT_SEE_CORPSE);
                    }
                    if let Some(killer_id) = corpse.killer_id {
                        if let Some(klog) = world.log_of(killer_id) {
                            if klog.relation != LOGREL_FRIEND
                                && (time.wrapping_sub(klog.seen_time) < 3000
                                    || time.wrapping_sub(klog.heard_time) < 2000)
                            {
                                world.add_provocation(killer_id, 50.0);
                            }
                        }
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Group 7: AI Character Attributes (`ai_character`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct HumanProperties {
    pub values: [f32; HUMAN_PROPERTY_COUNT],
}

impl HumanProperties {
    pub fn get(&self, index: usize) -> f32 {
        self.values.get(index).copied().unwrap_or(0.0)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AiCharacter {
    pub unknown_0: i32,
    pub intelligence_bonus: f32,
    pub morale_bonus: f32,
    pub unknown_c: i32,
    pub aggresivity_bonus: f32,
    pub sight_bonus: f32,
    pub hearing_bonus: f32,
    pub unknown_1c: i32,
    pub unknown_20: i32,
    pub owner_id: u32,
}

impl AiCharacter {
    /// Port of `ai_character::Init` (`0x127bf0`).
    pub fn init(&mut self, owner_id: u32) {
        self.unknown_0 = 0;
        self.intelligence_bonus = 0.0;
        self.morale_bonus = 0.0;
        self.unknown_c = 0;
        self.aggresivity_bonus = 0.0;
        self.sight_bonus = 0.0;
        self.hearing_bonus = 0.0;
        self.unknown_1c = 0;
        self.unknown_20 = 0;
        self.owner_id = owner_id;
    }

    /// Port of `ai_character::GetMoralka` (`0x127c20`).
    pub fn get_moralka(&self, owner: &HumanProperties) -> f32 {
        owner.get(HUMAN_PROPERTY_MORALE) + self.morale_bonus
    }

    /// Port of `ai_character::GetInteligence` (`0x127c30`).
    pub fn get_inteligence(&self, owner: &HumanProperties) -> f32 {
        owner.get(HUMAN_PROPERTY_INTELLIGENCE) + self.intelligence_bonus
    }

    /// Port of `ai_character::GetAgresivita` (`0x127c40`).
    pub fn get_agresivita(&self, owner: &HumanProperties) -> f32 {
        owner.get(HUMAN_PROPERTY_AGGRESIVITY) + self.aggresivity_bonus
    }

    /// Port of `ai_character::GetZrak` (`0x127c50`).
    pub fn get_zrak(&self, owner: &HumanProperties) -> f32 {
        owner.get(HUMAN_PROPERTY_SIGHT) + self.sight_bonus
    }

    /// Port of `ai_character::GetSluch` (`0x127c60`).
    pub fn get_sluch(&self, owner: &HumanProperties) -> f32 {
        owner.get(HUMAN_PROPERTY_HEARING) + self.hearing_bonus
    }
}

// ---------------------------------------------------------------------------
// Group 8: AI Speech Manager (`ai_talkman`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AiTalkSlot {
    pub flags: u32,
    pub talk_type: u32,
    pub last_sound: u32,
    pub delay: i32,
    pub delay_range: u32,
    pub last_time: u32,
    pub next_time: u32,
    pub probability: u32,
    pub priority: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiTalkman {
    pub enabled: bool,
    pub slots: [AiTalkSlot; AITALK_SLOTS],
    pub owner_id: u32,
}

impl Default for AiTalkman {
    fn default() -> Self {
        let mut tm = Self {
            enabled: true,
            slots: [AiTalkSlot::default(); AITALK_SLOTS],
            owner_id: 0,
        };
        tm.init(0);
        tm
    }
}

impl AiTalkman {
    /// Port of `ai_talkman::Init` (`0x12f600`).
    pub fn init(&mut self, owner_id: u32) {
        self.enabled = true;
        self.owner_id = owner_id;
        for slot in &mut self.slots {
            slot.flags = 0;
            slot.delay = 0;
            slot.delay_range = 0;
            slot.talk_type = 0;
            slot.priority = 0;
            slot.probability = 100;
            slot.next_time = 0;
            slot.last_time = 0;
        }
    }

    /// Port of `ai_talkman::NewFrame` (`0x12f640`).
    pub fn new_frame(&mut self) {
        for slot in &mut self.slots {
            slot.flags &= !TALKF_SAID;
        }
    }

    /// Port of `ai_talkman::Tick` (`0x12f3d0`).
    pub fn tick<R, E>(&mut self, now: u32, mut rnd_below: R, mut emit_scream: E)
    where
        R: FnMut(u32) -> u32,
        E: FnMut(u32, u32),
    {
        for s in &mut self.slots {
            if (s.flags & (TALKF_SAID | TALKF_ONCE)) == 0 {
                s.flags |= TALKF_AUTO_ONCE | TALKF_ONCE;
            }
            if now > s.next_time && (s.flags & TALKF_ACTIVE) != 0 {
                s.last_time = now;
                let Some(entry) = TALK_SOUNDS.get(s.talk_type as usize) else {
                    continue;
                };
                if entry.count == 0 {
                    continue;
                }
                let mut sound = rnd_below(entry.count).wrapping_add(entry.first);
                if sound == s.last_sound {
                    sound = entry.first.wrapping_add(
                        sound.wrapping_sub(entry.first).wrapping_add(1) % entry.count,
                    );
                }
                let say = s.probability > rnd_below(101);
                if self.enabled && say {
                    emit_scream(self.owner_id, sound);
                }
                s.last_sound = sound;
                if (s.flags & TALKF_ONCE) != 0 {
                    s.flags &= !TALKF_ACTIVE;
                } else {
                    let jitter = if s.delay_range > 0 {
                        rnd_below(s.delay_range)
                    } else {
                        0
                    };
                    let half = s.delay_range / 2;
                    s.next_time = now
                        .saturating_add(jitter)
                        .saturating_add(s.delay.max(0) as u32)
                        .saturating_sub(half);
                }
            }
        }
    }

    /// Port of `ai_talkman::Say` (`0x12f4c0`).
    #[allow(clippy::too_many_arguments)]
    pub fn say<R>(
        &mut self,
        talk_type: u32,
        delay: u32,
        delay_range: u32,
        first_delay: u32,
        first_delay_range: u32,
        probability: u32,
        flags: u32,
        game_time: u32,
        voice_priorities: &[i32],
        mut rnd_below: R,
    ) where
        R: FnMut(u32) -> u32,
    {
        let mut low_priority: i32 = 666;
        let mut chosen_slot: Option<usize> = None;
        let mut chosen_priority: Option<i32> = None;

        for (i, slot) in self.slots.iter_mut().enumerate() {
            if talk_type == slot.talk_type {
                slot.flags |= TALKF_SAID;
                if (slot.flags & TALKF_AUTO_ONCE) != 0 {
                    slot.flags &= !(TALKF_AUTO_ONCE | TALKF_ONCE);
                }
                if (flags & SAYF_FORCE) != 0
                    || ((flags & SAYF_FREE) != 0 && (slot.flags & TALKF_ACTIVE) == 0)
                {
                    chosen_slot = Some(i);
                    break;
                }
                return;
            }
        }

        if chosen_slot.is_none() {
            let mut free_slot = None;
            let mut lowest_slot = 0usize;
            for (i, slot) in self.slots.iter().enumerate() {
                if (slot.flags & TALKF_ACTIVE) == 0 {
                    free_slot = Some(i);
                    break;
                }
                if low_priority > slot.priority {
                    low_priority = slot.priority;
                    lowest_slot = i;
                }
            }
            if let Some(idx) = free_slot {
                chosen_slot = Some(idx);
            } else {
                let voice = talk_type.wrapping_sub(2) as usize;
                let priority = voice_priorities.get(voice).copied().unwrap_or(-1);
                if low_priority > priority {
                    return;
                }
                chosen_slot = Some(lowest_slot);
                chosen_priority = Some(priority);
            }
        }

        if let Some(slot_idx) = chosen_slot {
            let s = &mut self.slots[slot_idx];
            s.delay = delay as i32;
            s.delay_range = delay_range;
            let wait = if (flags & SAYF_RANDOM_DELAY) != 0 {
                let r = if first_delay_range > 0 {
                    rnd_below(first_delay_range)
                } else {
                    0
                };
                first_delay
                    .saturating_add(r)
                    .saturating_add(first_delay_range.saturating_mul(2))
            } else {
                first_delay
            };
            s.next_time = game_time.saturating_add(wait);
            s.flags = if (flags & SAYF_ONCE) != 0 {
                TALKF_SAID | TALKF_ONCE | TALKF_ACTIVE
            } else {
                TALKF_SAID | TALKF_ACTIVE
            };
            s.talk_type = talk_type;
            if let Some(p) = chosen_priority {
                s.priority = p;
            }
            s.probability = probability;
        }
    }
}

// ---------------------------------------------------------------------------
// Group 9: AI Space Coverage (`ai_space_coverage`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AiSpaceCoverage {
    pub pos: Vec3,
    pub coverage: [f32; 8],
    pub preffer: [f32; 8],
    pub next_time: u32,
    pub space: u32,
    pub threshold: f32,
    pub dir: u32,
}

impl Default for AiSpaceCoverage {
    fn default() -> Self {
        Self {
            pos: Vec3::ZERO,
            coverage: [0.0; 8],
            preffer: [0.0; 8],
            next_time: 0,
            space: 0,
            threshold: 0.0,
            dir: VISLOG_NONE,
        }
    }
}

impl AiSpaceCoverage {
    /// Port of `ai_space_coverage::Compute` (`0x12f660`).
    pub fn compute<F>(&mut self, pos: Vec3, game_time: u32, test_line_v: F)
    where
        F: FnMut(Vec3, Vec3) -> Option<Vec3>,
    {
        self.space =
            AiManager::test_space_8r_ext(pos, 10.0, Some(&mut self.threshold), test_line_v);
        self.pos = pos;
        self.next_time = game_time;
        self.dir = VISLOG_NONE;
        self.coverage = [0.0; 8];
        self.preffer = [0.0; 8];
    }
}

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn human_scalar_deleting_destructor_stops_model_anim_and_frees() {
        let mut reg = ActorRegistry {
            global_refs: 3,
            ..ActorRegistry::default()
        };
        let mut human = HumanActor {
            base: ActorBase {
                id: 7,
                actor_type: ACTOR_ENTITY,
                own_frame: true,
                not_saved: false,
                frame: Some(FrameHandle {
                    kind: FRAME_MODEL,
                    ref_count: 2,
                    anim_stopped_channels: Vec::new(),
                }),
                active_in_game: true,
            },
            deallocated: false,
        };
        assert!(human.scalar_deleting_destroy(1, &mut reg));
        assert!(human.deallocated);
        assert_eq!(reg.global_refs, 2);
        assert_eq!(reg.cutscene_removed, vec![7]);
        assert_eq!(reg.global_removed, vec![7]);
        let frm = human.base.frame.as_ref().unwrap();
        assert_eq!(frm.anim_stopped_channels, vec![0]);
        assert_eq!(frm.ref_count, 1);
    }

    #[test]
    fn public_physics_ctor_gamedone_and_dtor() {
        let mut reg = ActorRegistry {
            global_refs: 5,
            ..ActorRegistry::default()
        };
        let mut phys = PublicPhysics::new(42);
        assert_eq!(phys.base.actor_type, ACTOR_PUBLIC_PHYSICS);
        phys.base.active_in_game = true;
        phys.base.frame = Some(FrameHandle {
            kind: FRAME_MODEL,
            ref_count: 3,
            anim_stopped_channels: Vec::new(),
        });
        phys.sound_ref_count = Some(2);
        phys.coll_id = 99;
        phys.surr_acts = vec![1, 2, 3];

        phys.game_done(&mut reg);
        assert!(!phys.base.active_in_game);
        assert_eq!(phys.sound_ref_count, Some(1));
        assert_eq!(reg.dyn_coll_erased, vec![99]);
        assert!(phys.surr_acts.is_empty());
        assert_eq!(phys.base.frame.as_ref().unwrap().ref_count, 2);

        phys.destroy(&mut reg);
        assert_eq!(reg.global_refs, 4);
        assert_eq!(reg.global_removed, vec![42]);
    }

    #[test]
    fn scatter_ctor_line_hit_clamps_and_dtor() {
        let mut reg = ActorRegistry {
            global_refs: 2,
            ..ActorRegistry::default()
        };
        let mut sc = ScatterActor::new(11);
        assert_eq!(sc.base.actor_type, ACTOR_SCATTER);
        assert_eq!(sc.radius, 1.0);
        assert_eq!(sc.counts, [0; SCATTER_MODELS]);
        sc.objects.push(ScatterObject::default());

        assert!(sc.line_hit(0, Vec3::new(0.1, 5.0, 0.2)));
        // Force before clamp = (10, 0, 20): clamp x -> (5, 0, 10), then clamp z -> (2.5, 0, 5)
        assert!((sc.objects[0].force.x - 2.5).abs() < 1e-5);
        assert_eq!(sc.objects[0].force.y, 0.0);
        assert!((sc.objects[0].force.z - 5.0).abs() < 1e-5);
        assert!(!sc.line_hit(0, Vec3::new(f32::NAN, 0.0, 1.0)));
        assert!(!sc.line_hit(99, Vec3::new(1.0, 0.0, 0.0)));

        assert!(sc.scalar_deleting_destroy(1, &mut reg));
        assert!(sc.deallocated);
        assert!(sc.objects.is_empty());
        assert_eq!(reg.global_refs, 1);
    }

    #[test]
    fn don_ocas_check_seg_and_params_copy_destructors() {
        let mut reg = ActorRegistry {
            global_refs: 1,
            ..ActorRegistry::default()
        };
        let mut ocas = DonOcas::new(55);
        assert_eq!(ocas.base.actor_type, ACTOR_DON_OCAS);
        ocas.destroy(&mut reg);
        assert_eq!(reg.global_refs, 0);
        assert_eq!(reg.global_removed, vec![55]);

        let mut seg = CheckSeg {
            pos: Vec3::new(1.0, 2.0, 3.0),
            indexes: vec![10, 20, 30],
            flags: 0x1234,
            radius: 4.5,
        };
        seg.destroy();
        assert!(seg.indexes.is_empty());
        assert_eq!(seg.flags, 0);
        assert_eq!(seg.radius, 0.0);

        let mut guard = ParamsCopyGuard {
            unknown: Some(vec![1, 2]),
            text: Some("MOVE,1,2".to_string()),
        };
        guard.destroy();
        assert!(guard.unknown.is_none());
        assert!(guard.text.is_none());
    }

    #[test]
    fn shot_skeleton_hits_head_and_body_and_misses_far() {
        let mut skel = ShotSkeleton::default();
        // Place upright skeleton along Y at x=0, z=0
        skel.joint_positions[SHOT_JOINT_BACK1] = Vec3::new(0.0, 1.0, 0.0);
        skel.joint_positions[SHOT_JOINT_BACK3] = Vec3::new(0.0, 1.4, 0.0);
        skel.joint_positions[SHOT_JOINT_NECK] = Vec3::new(0.0, 1.55, 0.0);
        // Move limbs far out of the way so only torso/head are tested
        for j in 0..12 {
            skel.joint_positions[j] = Vec3::new(10.0, 1.0, 0.0);
        }

        // Aim straight at head (y=1.7) from z=-5 along +z
        let hit_head =
            skel.test_collision(Vec3::new(0.0, 1.7, -5.0), Vec3::new(0.0, 0.0, 1.0), 100.0);
        assert_eq!(hit_head, HIT_PART_HEAD);

        // Aim at torso (y=1.15)
        let hit_body =
            skel.test_collision(Vec3::new(0.0, 1.15, -5.0), Vec3::new(0.0, 0.0, 1.0), 100.0);
        assert_eq!(hit_body, HIT_PART_BODY);

        // Tight dist2 rejects hit
        let miss_dist =
            skel.test_collision(Vec3::new(0.0, 1.7, -5.0), Vec3::new(0.0, 0.0, 1.0), 10.0);
        assert_eq!(miss_dist, HIT_PART_NONE);

        // NaN inputs return none
        assert_eq!(
            skel.test_collision(
                Vec3::new(f32::NAN, 0.0, 0.0),
                Vec3::new(0.0, 0.0, 1.0),
                100.0
            ),
            HIT_PART_NONE
        );
    }

    #[test]
    fn ai_character_log_events_and_relation_escalation() {
        let mut log = AiCharacterLog::default();
        log.new_contact(101, LOGREL_FRIEND, 1000);
        assert_eq!(log.character_id, 101);
        assert_eq!(log.relation, LOGREL_FRIEND);
        assert_eq!(log.tick_time, 1000);

        // Low hostility friend hit stays friend
        log.hostility = 1.0;
        log.event_hit(&AiEventHit { damage: 10.0 }, 2000);
        assert_eq!(log.contact_time, 2000);
        assert_eq!(log.contact_end, 32_000);
        assert_eq!(log.encounters, 1);
        assert_eq!(log.damage_taken, 10.0);
        assert_eq!(log.relation, LOGREL_FRIEND);

        // Medium hostility escalates friend -> suspect
        log.hostility = 1.2;
        log.event_hit(&AiEventHit { damage: 5.0 }, 2500);
        assert_eq!(log.damage_taken, 15.0);
        assert_eq!(log.relation, LOGREL_SUSPECT);

        // Next hit escalates suspect -> enemy
        log.event_hit(&AiEventHit { damage: 4.0 }, 3000);
        assert_eq!(log.relation, LOGREL_ENEMY);

        // Enemy hit adds damage_dealt
        log.event_enemy_hit(&AiEventHit { damage: 12.0 }, 3500);
        assert_eq!(log.damage_dealt, 12.0);
        assert_eq!(log.contact_end, 33_500);

        // Friend hit adds provocation and turns neutral -> enemy
        let mut neutral = AiCharacterLog::default();
        neutral.new_contact(202, LOGREL_NEUTRAL, 500);
        neutral.event_friend_hit(25.0, 1500);
        assert_eq!(neutral.provocation, 25.0);
        assert_eq!(neutral.relation, LOGREL_ENEMY);

        // Visual & sound contact timers
        let mut vis = AiCharacterLog::default();
        vis.new_contact(303, LOGREL_SUSPECT, 0);
        vis.damage_rate_avg = 0.75;
        vis.event_visual_con(true, 5000);
        assert_eq!(vis.contact_time, 5000);
        assert_eq!(vis.contact_end, 25_000);
        assert_eq!(vis.damage_rate, 0.75);
        // Losing sight trims contact_end to time + 10_000
        vis.event_visual_con(false, 6000);
        assert_eq!(vis.contact_end, 16_000);
        // Sound contact extends contact_end if time + 10_000 > contact_end
        vis.event_sound_con(8000);
        assert_eq!(vis.contact_end, 18_000);
    }

    #[test]
    fn ai_manager_rotate_orientation_space_and_check_desc() {
        let mut v = Vec3::new(0.0, 0.0, 1.0);
        AiManager::rotate_vect(&mut v, PI * 0.5);
        assert!((v.x + 1.0).abs() < 1e-5);
        assert!((v.z).abs() < 1e-5);

        for (i, &d) in DIR8_TABLE_N.iter().enumerate() {
            assert_eq!(AiManager::get_orientation(d), i as u32);
        }

        // Wall at x = +2 blocks east directions (indices 1, 2, 3)
        let mut threshold = 0.0;
        let mask =
            AiManager::test_space_8r_ext(Vec3::ZERO, 10.0, Some(&mut threshold), |_pos, dir| {
                if dir.x > 0.2 {
                    let scale = 2.0 / dir.x;
                    if scale < 1.0 {
                        return Some(dir.scale(scale));
                    }
                }
                None
            });
        assert_ne!(mask & (1 << 0), 0);
        assert_eq!(mask & (1 << 2), 0);
        assert!(threshold > 0.0);

        let mut cov = AiSpaceCoverage::default();
        cov.compute(Vec3::new(1.0, 0.0, 2.0), 4321, |_p, _d| None);
        assert_eq!(cov.space, 0xff);
        assert_eq!(cov.next_time, 4321);
        assert_eq!(cov.dir, VISLOG_NONE);

        let mut desc = AiCheckDesc::default();
        desc.unpack_data(0x1234_5678);
        assert_eq!(desc.unknown_0, 0x12);
        assert_eq!(desc.unknown_4, 0x3);
        assert_eq!(desc.unknown_8, 0x4);
        assert_eq!(desc.unknown_c, 0x56);
        assert_eq!(desc.unknown_10, 0x78);

        desc.unpack_ranges(0x0408_01f4); // 4*0.25=1.0, 8*0.25=2.0, 500*0.01=5.0
        assert!((desc.range_scale - 1.0).abs() < 1e-6);
        assert!((desc.unknown_18 - 2.0).abs() < 1e-6);
        assert!((desc.width - 5.0).abs() < 1e-6);
    }

    #[test]
    fn ai_character_stats_and_talkman_scheduler() {
        let mut props = HumanProperties::default();
        props.values[HUMAN_PROPERTY_MORALE] = 0.5;
        props.values[HUMAN_PROPERTY_INTELLIGENCE] = 0.6;
        props.values[HUMAN_PROPERTY_AGGRESIVITY] = 0.7;
        props.values[HUMAN_PROPERTY_SIGHT] = 0.8;
        props.values[HUMAN_PROPERTY_HEARING] = 0.9;

        let mut ch = AiCharacter::default();
        ch.init(12);
        ch.morale_bonus = 0.1;
        ch.intelligence_bonus = 0.2;
        ch.aggresivity_bonus = -0.1;
        ch.sight_bonus = 0.05;
        ch.hearing_bonus = 0.15;

        assert!((ch.get_moralka(&props) - 0.6).abs() < 1e-6);
        assert!((ch.get_inteligence(&props) - 0.8).abs() < 1e-6);
        assert!((ch.get_agresivita(&props) - 0.6).abs() < 1e-6);
        assert!((ch.get_zrak(&props) - 0.85).abs() < 1e-6);
        assert!((ch.get_sluch(&props) - 1.05).abs() < 1e-6);

        let mut tm = AiTalkman::default();
        tm.init(77);
        let priorities = [1, 2, 3, 4, 5];
        tm.say(
            3,
            1000,
            200,
            100,
            50,
            100,
            SAYF_ONCE,
            500,
            &priorities,
            |_| 0,
        );
        assert_eq!(tm.slots[0].talk_type, 3);
        assert_eq!(tm.slots[0].next_time, 600);
        assert_ne!(tm.slots[0].flags & TALKF_ACTIVE, 0);

        let mut screams = Vec::new();
        tm.tick(650, |_| 0, |owner, snd| screams.push((owner, snd)));
        assert_eq!(screams, vec![(77, TALK_SOUNDS[3].first)]);
        assert_eq!(tm.slots[0].flags & TALKF_ACTIVE, 0);

        tm.new_frame();
        assert_eq!(tm.slots[0].flags & TALKF_SAID, 0);
    }

    struct MockVisWorld {
        time: u32,
        head: Vec3,
        head_dir: Vec3,
        range: f32,
        zrak: f32,
        ai_state: u32,
        active: Vec<VisActorSnapshot>,
        mission: Vec<VisActorSnapshot>,
        logs: HashMap<u32, AiCharacterLog>,
        visual_cons: Vec<AiVisualContact>,
        canceled: Vec<u32>,
        events: Vec<(u32, u32)>,
        corpse_said: u32,
        ohrozeni: OhrozeniScale,
    }

    impl VisWorld for MockVisWorld {
        fn game_time(&self) -> u32 {
            self.time
        }
        fn owner_head_pos(&self) -> Vec3 {
            self.head
        }
        fn owner_head_dir(&self) -> Vec3 {
            self.head_dir
        }
        fn owner_visible_range(&self) -> f32 {
            self.range
        }
        fn owner_car_id(&self) -> Option<u32> {
            None
        }
        fn owner_zrak(&self) -> f32 {
            self.zrak
        }
        fn owner_ai_state(&self) -> u32 {
            self.ai_state
        }
        fn active_actors(&self) -> Vec<VisActorSnapshot> {
            self.active.clone()
        }
        fn mission_actors(&self) -> Vec<VisActorSnapshot> {
            self.mission.clone()
        }
        fn actor_by_id(&self, id: u32) -> Option<VisActorSnapshot> {
            self.active
                .iter()
                .chain(self.mission.iter())
                .find(|a| a.id == id)
                .copied()
        }
        fn bone_world_pos(&self, actor_id: u32, _bone: &str) -> Option<Vec3> {
            self.actor_by_id(actor_id).map(|a| a.world_pos)
        }
        fn test_line_h(&self, _from: Vec3, _dir: Vec3, _f1: u32, _f2: u32) -> bool {
            false
        }
        fn find_dynamic_colls_in_line(
            &self,
            _from: Vec3,
            _dir: Vec3,
            _flags: u32,
        ) -> Vec<VisDynCollHit> {
            Vec::new()
        }
        fn test_col_hierarchy(&self, _from: Vec3, _dir: Vec3, _owner_id: u32) -> bool {
            false
        }
        fn log_of(&self, actor_id: u32) -> Option<AiCharacterLog> {
            self.logs.get(&actor_id).copied()
        }
        fn has_log(&self, actor_id: u32) -> bool {
            self.logs.contains_key(&actor_id)
        }
        fn add_provocation(&mut self, actor_id: u32, amount: f32) {
            if let Some(l) = self.logs.get_mut(&actor_id) {
                l.provocation += amount;
            }
        }
        fn new_visual_con(&mut self, con: AiVisualContact) {
            self.visual_cons.push(con);
        }
        fn cancel_visual_con(&mut self, actor_id: u32) {
            self.canceled.push(actor_id);
        }
        fn set_ohrozeni_scale(&mut self, scale: OhrozeniScale) {
            self.ohrozeni = scale;
        }
        fn dispatch_event(&mut self, actor_id: u32, event_id: u32) {
            self.events.push((actor_id, event_id));
        }
        fn talkman_say_corpse(&mut self) {
            self.corpse_said += 1;
        }
    }

    #[test]
    fn ai_vis_logs_detects_player_and_corpse() {
        let mut vlogs = AiVisLogs::default();
        vlogs.init(1);
        assert!(vlogs.add_entity(2, 5.0, true));
        assert_eq!(vlogs.locked_entry, 0);
        vlogs.del_entity(2, true);
        assert_eq!(vlogs.locked_entry, VISLOG_NONE);

        let player = VisActorSnapshot {
            id: 2,
            actor_type: ACTOR_PLAYER,
            alive: true,
            dead: false,
            world_pos: Vec3::new(0.0, 0.0, 3.0),
            speed_vec: Vec3::new(0.0, 0.0, 1.5),
            car_id: None,
            killer_id: None,
        };
        let corpse = VisActorSnapshot {
            id: 3,
            actor_type: ACTOR_ENTITY,
            alive: false,
            dead: true,
            world_pos: Vec3::new(0.0, 0.0, 4.0),
            speed_vec: Vec3::ZERO,
            car_id: None,
            killer_id: Some(2),
        };
        let mut killer_log = AiCharacterLog::default();
        killer_log.new_contact(2, LOGREL_ENEMY, 100);
        killer_log.seen_time = 1000;

        let mut world = MockVisWorld {
            time: 1500,
            head: Vec3::ZERO,
            head_dir: Vec3::new(0.0, 0.0, 1.0),
            range: 30.0,
            zrak: 0.9,
            ai_state: 0,
            active: vec![player],
            mission: vec![corpse],
            logs: HashMap::from([(2, killer_log)]),
            visual_cons: Vec::new(),
            canceled: Vec::new(),
            events: Vec::new(),
            corpse_said: 0,
            ohrozeni: OhrozeniScale::default(),
        };

        vlogs.tick(&mut world);
        assert_eq!(world.visual_cons.len(), 1);
        assert_eq!(world.visual_cons[0].actor_id, 2);
        assert!(world.visual_cons[0].level > 0.5);
        assert_eq!(world.corpse_said, 1);
        assert_eq!(world.events, vec![(3, ENTITY_EVENT_SEE_CORPSE)]);
        assert_eq!(world.ohrozeni.value, 2.0);
        assert!((world.logs[&2].provocation - 50.0).abs() < 1e-6);
    }

    struct MockSledWorld {
        cars: HashMap<u32, SledCarState>,
        actors: HashMap<u32, SledActorSnapshot>,
        nodes: Vec<RoadNode>,
        rng: u32,
    }

    impl SledWorld for MockSledWorld {
        fn car_mut(&mut self, car_id: u32) -> Option<&mut SledCarState> {
            self.cars.get_mut(&car_id)
        }
        fn car(&self, car_id: u32) -> Option<&SledCarState> {
            self.cars.get(&car_id)
        }
        fn actor(&self, actor_id: u32) -> Option<SledActorSnapshot> {
            self.actors.get(&actor_id).copied()
        }
        fn get_near_node(&self, pos: Vec3) -> u16 {
            if pos.z > 25.0 {
                1
            } else {
                0
            }
        }
        fn find_road_path(&self, from: u16, to: u16) -> Option<Vec<u16>> {
            Some(vec![from, to])
        }
        fn road_node(&self, index: usize) -> Option<RoadNode> {
            self.nodes.get(index).copied()
        }
        fn road_crossing(&self, _index: usize) -> Option<RoadCrossing> {
            None
        }
        fn prepare_and_recompile_path(&mut self, driver: &mut SledDriver) -> bool {
            for n in &mut driver.path {
                let idx = (n.road_node & NEARNODE_INDEX) as usize;
                if let Some(rn) = self.nodes.get(idx) {
                    n.pos0 = rn.pos;
                }
            }
            true
        }
        fn test_line_static(&self, _from: Vec3, _dir: Vec3) -> bool {
            false
        }
        fn test_line_chase(&self, _from: Vec3, _dir: Vec3) -> Option<Vec3> {
            None
        }
        fn traffic_car_positions(&self) -> Vec<Vec3> {
            Vec::new()
        }
        fn next_rand(&mut self) -> u32 {
            self.rng = self.rng.wrapping_mul(1103515245).wrapping_add(12345);
            self.rng >> 16
        }
    }

    #[test]
    fn sledovacka_escape_vole_mode_timer_and_tick() {
        let mut sled = Sledovacka::default();
        assert!(sled.change_tables);
        sled.enable_change_tables(false);
        assert!(!sled.change_tables);

        let mut car = SledCarState {
            id: 10,
            pos: Vec3::new(0.0, 0.0, 0.0),
            world_pos: Vec3::new(0.0, 0.0, 0.0),
            velocity: Vec3::new(0.0, 0.0, 20.0),
            speed: 20.0,
            levels_count: 3,
            ..SledCarState::default()
        };
        let target_car = SledCarState {
            id: 20,
            pos: Vec3::new(0.0, 0.0, -50.0),
            world_pos: Vec3::new(0.0, 0.0, -50.0),
            speed: 10.0,
            ..SledCarState::default()
        };
        let player = SledActorSnapshot {
            id: 1,
            actor_type: ACTOR_PLAYER,
            pos: target_car.pos,
            world_pos: target_car.world_pos,
            car_id: Some(20),
        };
        let mut world = MockSledWorld {
            cars: HashMap::from([(10, car.clone()), (20, target_car)]),
            actors: HashMap::from([(1, player)]),
            nodes: vec![
                RoadNode {
                    pos: Vec3::new(0.0, 0.0, 0.0),
                    conns: [NEARNODE_FLAG | 1, NEARNODE_FLAG],
                },
                RoadNode {
                    pos: Vec3::new(0.0, 0.0, 50.0),
                    conns: [NEARNODE_FLAG, NEARNODE_FLAG | 1],
                },
            ],
            rng: 7,
        };

        assert!(sled.add_car_escape(
            &mut world,
            Some(10),
            Some(1),
            Vec3::new(0.0, 0.0, 60.0),
            true,
            36.0,
            20.0,
            1.2
        ));
        assert_eq!(sled.get_vole_mode(10), VOLE_ESCAPE);
        assert_eq!(sled.get_vole_mode(999), 0);
        assert_eq!(sled.devaaateee_zas_nezna_cas(10), 0);
        assert_eq!(world.cars[&10].actual_level, 2);
        assert!(world.cars[&10].handbrake_lock);

        // Escape car is >20m ahead of target and faster than 10 m/s -> applies brake
        sled.tick(&mut world, 50);
        assert_eq!(world.cars[&10].brake, 1.0);

        // Check DevaaateeeZasNeznaCas in VOLE_TARGET mode
        sled.elements[0].vole_mode = VOLE_TARGET;
        sled.elements[0].flags = SLEDF_ROADS;
        sled.elements[0].timer = 4567;
        assert_eq!(sled.devaaateee_zas_nezna_cas(10), 4567);

        // Dead driver ends chase with STATUS_DRIVER_DEAD and skips stopping brake
        car.driver_dead = true;
        world.cars.insert(10, car);
        sled.tick(&mut world, 50);
        assert_eq!(sled.elements[0].status, SLED_STATUS_DRIVER_DEAD);
    }

    #[test]
    fn sledovacka_roads_to_straight_to_beside_and_move_roads() {
        let mut sled = Sledovacka::default();
        let chase_car = SledCarState {
            id: 1,
            pos: Vec3::new(0.0, 0.0, 0.0),
            world_pos: Vec3::new(0.0, 0.0, 0.0),
            velocity: Vec3::new(0.0, 0.0, 10.0),
            speed: 10.0,
            ..SledCarState::default()
        };
        let target_car = SledCarState {
            id: 2,
            pos: Vec3::new(0.0, 0.0, 5.0),
            world_pos: Vec3::new(0.0, 0.0, 5.0),
            velocity: Vec3::new(0.0, 0.0, 5.0),
            speed: 5.0,
            ..SledCarState::default()
        };
        let mut world = MockSledWorld {
            cars: HashMap::from([(1, chase_car), (2, target_car)]),
            actors: HashMap::from([(
                100,
                SledActorSnapshot {
                    id: 100,
                    actor_type: ACTOR_PLAYER,
                    pos: Vec3::new(0.0, 0.0, 5.0),
                    world_pos: Vec3::new(0.0, 0.0, 5.0),
                    car_id: Some(2),
                },
            )]),
            nodes: vec![
                RoadNode {
                    pos: Vec3::new(0.0, 0.0, 0.0),
                    conns: [NEARNODE_FLAG | 1, NEARNODE_FLAG],
                },
                RoadNode {
                    pos: Vec3::new(0.0, 0.0, 50.0),
                    conns: [NEARNODE_FLAG, NEARNODE_FLAG | 1],
                },
            ],
            rng: 3,
        };
        sled.elements.push(SledElement {
            car_id: 1,
            driver: SledDriver {
                car_id: 1,
                next_node: 1,
                ..SledDriver::default()
            },
            chased: Some(2),
            target: Some(100),
            target_pos: Vec3::ZERO,
            flags: SLEDF_ROADS | SLEDF_SLEDOVANI,
            status: SLED_STATUS_RUNNING,
            vole_mode: VOLE_TARGET,
            timer: 0,
            timer2: 180,
            blocking_car: None,
            limit: 20_000.0,
            limit2: 10_000.0,
            horn_time: 0,
        });

        // LOS check triggers after >200 ms -> switches SLEDF_ROADS -> SLEDF_STRAIGHT
        sled.tick(&mut world, 50);
        assert_ne!(sled.elements[0].flags & SLEDF_STRAIGHT, 0);
        assert_eq!(sled.elements[0].flags & SLEDF_ROADS, 0);

        // Within 8 m -> switches SLEDF_STRAIGHT -> SLEDF_BESIDE
        sled.tick(&mut world, 50);
        assert_ne!(sled.elements[0].flags & SLEDF_BESIDE, 0);
        assert_eq!(sled.elements[0].flags & SLEDF_STRAIGHT, 0);

        // SLEDF_MOVE_ROADS car stopped > 2s unblocked switches to SLEDF_PUSH_THROUGH
        let stopped_car = SledCarState {
            id: 3,
            engine_on: true,
            speed: 0.2,
            ..SledCarState::default()
        };
        world.cars.insert(3, stopped_car);
        sled.elements.push(SledElement {
            car_id: 3,
            driver: SledDriver {
                car_id: 3,
                next_node: 1,
                ..SledDriver::default()
            },
            chased: None,
            target: None,
            target_pos: Vec3::ZERO,
            flags: SLEDF_MOVE_ROADS,
            status: SLED_STATUS_RUNNING,
            vole_mode: VOLE_MOVE_TO,
            timer: 1980,
            timer2: 0,
            blocking_car: None,
            limit: 0.0,
            limit2: 0.0,
            horn_time: 0,
        });
        sled.tick(&mut world, 50);
        assert_ne!(sled.elements[1].flags & SLEDF_PUSH_THROUGH, 0);
        assert!(sled.elements[1].driver.road_speeds);
    }

    #[test]
    fn talkman_priority_eviction_and_auto_once() {
        let mut tm = AiTalkman::default();
        tm.init(9);
        let priorities = [10, 5, 1, 2, 20];
        // Fill all 4 slots with types 2..6
        for (i, t) in (2u32..6u32).enumerate() {
            tm.say(t, 1000, 100, 500, 0, 100, 0, 100, &priorities, |_| 0);
            tm.slots[i].priority = priorities[i];
        }
        // Lowest priority slot is index 2 (priority 1). New type 6 has priority 20 -> evicts slot 2.
        tm.say(
            6,
            500,
            50,
            200,
            10,
            100,
            SAYF_RANDOM_DELAY,
            100,
            &priorities,
            |_| 3,
        );
        assert_eq!(tm.slots[2].talk_type, 6);
        assert_eq!(tm.slots[2].priority, 20);
        // wait = 200 + 3 + 10*2 = 223 => next_time = 323
        assert_eq!(tm.slots[2].next_time, 323);

        // NewFrame clears TALKF_SAID; Tick marks un-requested repeating slots with TALKF_AUTO_ONCE | TALKF_ONCE
        tm.new_frame();
        tm.tick(150, |_| 0, |_, _| {});
        assert_ne!(tm.slots[0].flags & TALKF_AUTO_ONCE, 0);
        assert_ne!(tm.slots[0].flags & TALKF_ONCE, 0);

        // Re-requesting the type clears TALKF_AUTO_ONCE | TALKF_ONCE
        tm.say(2, 1000, 100, 500, 0, 100, 0, 150, &priorities, |_| 0);
        assert_eq!(tm.slots[0].flags & TALKF_AUTO_ONCE, 0);
        assert_eq!(tm.slots[0].flags & TALKF_ONCE, 0);
    }

    #[test]
    fn regression_misc_round1_fixes() {
        // #43c: Vec3::normalize in f64 handles huge finite vectors without zeroing out
        let mut huge = Vec3::new(3e30, 4e30, 0.0);
        huge.normalize();
        assert!((huge.x - 0.6).abs() < 1e-5);
        assert!((huge.y - 0.8).abs() < 1e-5);
        assert_eq!(huge.z, 0.0);

        // #43c: PublicPhysics & DonOcas Default preserve actor_type
        assert_eq!(
            PublicPhysics::default().base.actor_type,
            ACTOR_PUBLIC_PHYSICS
        );
        assert_eq!(DonOcas::default().base.actor_type, ACTOR_DON_OCAS);

        // #28: ScatterActor::line_hit with huge finite line_dir stays finite and clamped
        let mut sc = ScatterActor::new(1);
        sc.objects.push(ScatterObject::default());
        assert!(sc.line_hit(0, Vec3::new(f32::MAX, 0.0, 0.0)));
        assert!(sc.objects[0].force.is_finite());
        assert!((sc.objects[0].force.x - 5.0).abs() < 1e-5);
        assert_eq!(sc.objects[0].force.z, 0.0);

        // #43c: ShotSkeleton::test_collision rejects overflowing/NaN dot products
        let mut skel = ShotSkeleton::default();
        skel.joint_positions[SHOT_JOINT_BACK1] = Vec3::new(0.0, 1.0, 0.0);
        skel.joint_positions[SHOT_JOINT_BACK3] = Vec3::new(0.0, 1.4, 0.0);
        skel.joint_positions[SHOT_JOINT_NECK] = Vec3::new(0.0, 1.55, 0.0);
        assert_eq!(
            skel.test_collision(
                Vec3::new(1e38, 1.7, -1e38),
                Vec3::new(1e38, 0.0, 1e38),
                f32::MAX,
            ),
            HIT_PART_NONE
        );

        // #43c: AiCharacterLog::event_visual_con does not resurrect expired contacts
        let mut log = AiCharacterLog::default();
        log.new_contact(5, LOGREL_ENEMY, 0);
        log.event_visual_con(true, 1000);
        assert_eq!(log.contact_end, 21_000);
        log.event_visual_con(false, 50_000);
        assert_eq!(log.contact_end, 21_000);

        // #31: AiVisLogs::add_entity evicts the farthest entry (largest distance)
        let mut vlogs = AiVisLogs::default();
        vlogs.init(99);
        for i in 0..VISLOG_ENTRIES {
            assert!(vlogs.add_entity((i as u32) + 1, ((i + 1) * 10) as f32, false));
        }
        // Farthest entry is id=8 at distance 80.0 (slot 7). Adding id=100 at dist 5.0 evicts id=8.
        assert!(vlogs.add_entity(100, 5.0, false));
        assert_eq!(vlogs.entries[7].actor_id, Some(100));
        assert_eq!(vlogs.entries[0].actor_id, Some(1));

        // #31: AiVisLogs::tick Phase 3 ignores corpses when vis_range <= 0 or corpse pos is NaN
        let nan_corpse = VisActorSnapshot {
            id: 40,
            actor_type: ACTOR_ENTITY,
            alive: false,
            dead: true,
            world_pos: Vec3::new(f32::NAN, 0.0, 1.0),
            speed_vec: Vec3::ZERO,
            car_id: None,
            killer_id: None,
        };
        let good_corpse = VisActorSnapshot {
            id: 41,
            actor_type: ACTOR_ENTITY,
            alive: false,
            dead: true,
            world_pos: Vec3::new(0.0, 0.0, 2.0),
            speed_vec: Vec3::ZERO,
            car_id: None,
            killer_id: None,
        };
        let mut vworld = MockVisWorld {
            time: 5000,
            head: Vec3::ZERO,
            head_dir: Vec3::new(0.0, 0.0, 1.0),
            range: -10.0,
            zrak: 0.9,
            ai_state: 0,
            active: Vec::new(),
            mission: vec![good_corpse],
            logs: HashMap::new(),
            visual_cons: Vec::new(),
            canceled: Vec::new(),
            events: Vec::new(),
            corpse_said: 0,
            ohrozeni: OhrozeniScale::default(),
        };
        vlogs.tick(&mut vworld);
        assert!(vworld.events.is_empty());

        vworld.range = 30.0;
        vworld.mission = vec![nan_corpse];
        vworld.time = 10_000;
        vlogs.tick(&mut vworld);
        assert!(vworld.events.is_empty());

        // #32: AiTalkman::tick keeps repeated sound in [first, first + count) and avoids u32 wrap
        let mut tm = AiTalkman::default();
        tm.init(7);
        // Talk type 3 has first > 0 and count > 1
        let t3 = TALK_SOUNDS[3];
        assert!(t3.first > 0 && t3.count > 1);
        tm.slots[0].flags = TALKF_ACTIVE | TALKF_SAID;
        tm.slots[0].talk_type = 3;
        tm.slots[0].last_sound = t3.first;
        tm.slots[0].delay = -500;
        tm.slots[0].delay_range = 400;
        tm.slots[0].probability = 100;
        tm.slots[0].next_time = 0;
        let mut emitted = Vec::new();
        tm.tick(100, |_| 0, |_, snd| emitted.push(snd));
        assert_eq!(emitted, vec![t3.first + 1]);
        assert_eq!(tm.slots[0].next_time, 0);

        // #29, #30: Sledovacka add_car_escape atomic failure, NO_ENERGY preservation, dist_sq < 225 braking
        struct NoPathSledWorld {
            inner: MockSledWorld,
        }
        impl SledWorld for NoPathSledWorld {
            fn car_mut(&mut self, car_id: u32) -> Option<&mut SledCarState> {
                self.inner.car_mut(car_id)
            }
            fn car(&self, car_id: u32) -> Option<&SledCarState> {
                self.inner.car(car_id)
            }
            fn actor(&self, actor_id: u32) -> Option<SledActorSnapshot> {
                self.inner.actor(actor_id)
            }
            fn get_near_node(&self, pos: Vec3) -> u16 {
                self.inner.get_near_node(pos)
            }
            fn find_road_path(&self, _from: u16, _to: u16) -> Option<Vec<u16>> {
                None
            }
            fn road_node(&self, index: usize) -> Option<RoadNode> {
                self.inner.road_node(index)
            }
            fn road_crossing(&self, index: usize) -> Option<RoadCrossing> {
                self.inner.road_crossing(index)
            }
            fn prepare_and_recompile_path(&mut self, driver: &mut SledDriver) -> bool {
                self.inner.prepare_and_recompile_path(driver)
            }
            fn test_line_static(&self, from: Vec3, dir: Vec3) -> bool {
                self.inner.test_line_static(from, dir)
            }
            fn test_line_chase(&self, from: Vec3, dir: Vec3) -> Option<Vec3> {
                self.inner.test_line_chase(from, dir)
            }
            fn traffic_car_positions(&self) -> Vec<Vec3> {
                self.inner.traffic_car_positions()
            }
            fn next_rand(&mut self) -> u32 {
                self.inner.next_rand()
            }
        }

        let mut sled = Sledovacka::default();
        let mut np_world = NoPathSledWorld {
            inner: MockSledWorld {
                cars: HashMap::from([(
                    10,
                    SledCarState {
                        id: 10,
                        pos: Vec3::new(0.0, 0.0, 0.0),
                        world_pos: Vec3::new(0.0, 0.0, 0.0),
                        engine_on: false,
                        handbrake_lock: false,
                        axis: 0,
                        ..SledCarState::default()
                    },
                )]),
                actors: HashMap::from([(
                    1,
                    SledActorSnapshot {
                        id: 1,
                        actor_type: ACTOR_PLAYER,
                        pos: Vec3::new(0.0, 0.0, 5.0),
                        world_pos: Vec3::new(0.0, 0.0, 5.0),
                        car_id: None,
                    },
                )]),
                nodes: Vec::new(),
                rng: 1,
            },
        };
        assert!(!sled.add_car_escape(
            &mut np_world,
            Some(10),
            Some(1),
            Vec3::new(0.0, 0.0, 60.0),
            true,
            30.0,
            20.0,
            1.0
        ));
        assert!(sled.elements.is_empty());
        assert!(!np_world.inner.cars[&10].engine_on);
        assert!(!np_world.inner.cars[&10].handbrake_lock);
        assert_eq!(np_world.inner.cars[&10].axis, 0);

        // #30: energy == 0.0 sets SLED_STATUS_NO_ENERGY without being clobbered by energy < 0.15
        let mut world = MockSledWorld {
            cars: HashMap::from([(
                10,
                SledCarState {
                    id: 10,
                    pos: Vec3::new(0.0, 0.0, 0.0),
                    world_pos: Vec3::new(0.0, 0.0, 0.0),
                    energy: 0.0,
                    speed: 3.0,
                    ..SledCarState::default()
                },
            )]),
            actors: HashMap::from([(
                1,
                SledActorSnapshot {
                    id: 1,
                    actor_type: ACTOR_PLAYER,
                    pos: Vec3::new(0.0, 0.0, 10.0), // dist_sq = 100 < 225
                    world_pos: Vec3::new(0.0, 0.0, 10.0),
                    car_id: None,
                },
            )]),
            nodes: Vec::new(),
            rng: 1,
        };
        sled.elements.push(SledElement {
            car_id: 10,
            driver: SledDriver {
                car_id: 10,
                ..SledDriver::default()
            },
            chased: Some(1),
            target: Some(1),
            target_pos: Vec3::ZERO,
            flags: SLEDF_STRAIGHT,
            status: SLED_STATUS_RUNNING,
            vole_mode: VOLE_TARGET,
            timer: 0,
            timer2: 0,
            blocking_car: None,
            limit: 1000.0,
            limit2: 1000.0,
            horn_time: 0,
        });
        sled.apply_damage_and_stuck_checks(
            &world,
            0,
            16,
            SLED_STATUS_DONE,
            SLED_STATUS_FAILED,
            false,
            false,
        );
        assert_eq!(sled.elements[0].status, SLED_STATUS_NO_ENERGY);

        // #30: dist_sq < 225 with speed = 3.0 (> 2.5, <= 5.0) triggers braking on foot target
        sled.elements[0].status = SLED_STATUS_RUNNING;
        world.cars.get_mut(&10).unwrap().brake = 0.0;
        sled.tick_horn_and_brakes(&mut world, 0, 16);
        assert_eq!(world.cars[&10].brake, 1.0);
    }
}
