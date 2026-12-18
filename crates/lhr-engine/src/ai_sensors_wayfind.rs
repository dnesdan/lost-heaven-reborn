//! Ported `ai_sensors` and `ai_wayfind` subsystems (`Game.exe`) from `mafia-re`.
//!
//! Reference: `mafia-re` `game/ai/jp_ai_entity.cpp`, `game/ai/jp_ai_checkpoints.cpp`,
//! and `game/ai/jp_ai_main.h` (`Game.exe` base `0x400000`):
//!
//! `ai_sensors` (23 functions, `game/ai/jp_ai_entity.cpp`):
//! - `0x105430` (VA `0x00505430`) `ai_sensors::hasVisualCon` -> [`AiSensors::has_visual_con`]
//! - `0x105460` (VA `0x00505460`) `ai_sensors::hasSoundCon` -> [`AiSensors::has_sound_con`]
//! - `0x1054c0` (VA `0x005054c0`) `ai_sensors::hasSmellCon` -> [`AiSensors::has_smell_con`]
//! - `0x1054f0` (VA `0x005054f0`) `ai_sensors::NewVisualCon` -> [`AiSensors::new_visual_con`]
//! - `0x105580` (VA `0x00505580`) `ai_sensors::UpdateVisualCon` -> [`AiSensors::update_visual_con`]
//! - `0x1055d0` (VA `0x005055d0`) `ai_sensors::CancelVisualCon` -> [`AiSensors::cancel_visual_con`]
//! - `0x105690` (VA `0x00505690`) `ai_sensors::UpdateVIS` -> [`AiSensors::update_vis`]
//! - `0x1057c0` (VA `0x005057c0`) `ai_sensors::NewSoundCon` -> [`AiSensors::new_sound_con`]
//! - `0x105850` (VA `0x00505850`) `ai_sensors::UpdateSoundCon` -> [`AiSensors::update_sound_con`]
//! - `0x1058c0` (VA `0x005058c0`) `ai_sensors::CancelSoundCon` -> [`AiSensors::cancel_sound_con`]
//! - `0x105900` (VA `0x00505900`) `ai_sensors::UpdateSND` -> [`AiSensors::update_snd`]
//! - `0x105a40` (VA `0x00505a40`) `ai_sensors::NewSmellCon` -> [`AiSensors::new_smell_con`]
//! - `0x105b00` (VA `0x00505b00`) `ai_sensors::UpdateSmellCon` -> [`AiSensors::update_smell_con`]
//! - `0x105b80` (VA `0x00505b80`) `ai_sensors::CancelSmellCon` -> [`AiSensors::cancel_smell_con`]
//! - `0x105be0` (VA `0x00505be0`) `ai_sensors::UpdateSMELL` -> [`AiSensors::update_smell`]
//! - `0x105d20` (VA `0x00505d20`) `ai_sensors::Init` -> [`AiSensors::init`]
//! - `0x105dc0` (VA `0x00505dc0`) `ai_sensors::Destroy` -> [`AiSensors::destroy`]
//! - `0x105e80` (VA `0x00505e80`) `ai_sensors::isVisible` -> [`AiSensors::is_visible`]
//! - `0x105ed0` (VA `0x00505ed0`) `ai_sensors::isHearable` -> [`AiSensors::is_hearable`]
//! - `0x105f60` (VA `0x00505f60`) `ai_sensors::isSmellable` -> [`AiSensors::is_smellable`]
//! - `0x105fd0` (VA `0x00505fd0`) `ai_sensors::Sniff` -> [`AiSensors::sniff`]
//! - `0x106270` (VA `0x00506270`) `ai_sensors::Hear` -> [`AiSensors::hear`]
//! - `0x106300` (VA `0x00506300`) `ai_sensors::AnalyzeBlob` -> [`AiSensors::analyze_blob`]
//!
//! `ai_wayfind` (21 functions, `game/ai/jp_ai_checkpoints.cpp` and `game/ai/jp_ai_main.h`):
//! - `0xf9300` (VA `0x004f9300`) `ai_wayfind::GetPathNode(C_web_node*, C_web_node*, C_web_node*, ai_path_node*)` -> [`AiWayfind::get_path_node_nodes`]
//! - `0xf9950` (VA `0x004f9950`) `ai_wayfind::GetPathNode(C_web_node*, const S_vector&, const S_vector&, ai_path_node*)` -> [`AiWayfind::get_path_node_dir`]
//! - `0xf9be0` (VA `0x004f9be0`) `ai_wayfind::GetOptimalPath` -> [`AiWayfind::get_optimal_path`]
//! - `0xfb220` (VA `0x004fb220`) `ai_wayfind::FindStartCheckpoint` -> [`AiWayfind::find_start_checkpoint`]
//! - `0xfb6e0` (VA `0x004fb6e0`) `ai_wayfind::FindEndCheckpoint` -> [`AiWayfind::find_end_checkpoint`]
//! - `0xfbae0` (VA `0x004fbae0`) `ai_wayfind::GetPosition` -> [`AiWayfind::get_position`]
//! - `0xfbb20` (VA `0x004fbb20`) `ai_wayfind::FindWaySHORTEST` -> [`AiWayfind::find_way_shortest`]
//! - `0xfbd50` (VA `0x004fbd50`) `ai_wayfind::FindWayCORNERNEAR` -> [`AiWayfind::find_way_corner_near`]
//! - `0xfc260` (VA `0x004fc260`) `ai_wayfind::FindWayRUNAWAY_V1` -> [`AiWayfind::find_way_runaway_v1`]
//! - `0xfc640` (VA `0x004fc640`) `ai_wayfind::FindWayFORWARD_V2` -> [`AiWayfind::find_way_forward_v2`]
//! - `0xfcaf0` (VA `0x004fcaf0`) `ai_wayfind::FindWayFORWARD_V3` -> [`AiWayfind::find_way_forward_v3`]
//! - `0xfcfd0` (VA `0x004fcfd0`) `ai_wayfind::FindWaySEARCH` -> [`AiWayfind::find_way_search`]
//! - `0xfd330` (VA `0x004fd330`) `ai_wayfind::hasCornerVisHide` -> [`AiWayfind::has_corner_vis_hide`]
//! - `0x103230` (VA `0x00503230`) `ai_wayfind::FindCORNERNEAR` -> [`AiWayfind::find_corner_near`]
//! - `0x103450` (VA `0x00503450`) `ai_wayfind::WeightCheckpoints` -> [`AiWayfind::weight_checkpoints`]
//! - `0x103960` (VA `0x00503960`) `ai_wayfind::Compute2DIntersection` -> [`AiWayfind::compute_2d_intersection`]
//! - `0x1039e0` (VA `0x005039e0`) `ai_wayfind::GetLR` -> [`AiWayfind::get_lr`]
//! - `0x1045a0` (VA `0x005045a0`) `ai_wayfind::ComputeNearestPoint` -> [`AiWayfind::compute_nearest_point`]
//! - `0x11af00` (VA `0x0051af00`) `ai_wayfind::SetBlockedCons` -> [`AiWayfind::set_blocked_cons`]
//! - `0x11af10` (VA `0x0051af10`) `ai_wayfind::ClearBlockedCons` -> [`AiWayfind::clear_blocked_cons`]
//! - `0x138880` (VA `0x00538880`) `ai_wayfind::~ai_wayfind` -> [`AiWayfind::destructor`]
#![forbid(unsafe_code)]

use std::ops::{Add, Mul, Sub};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Number of contact slots per sense (`SENSE_NUM_CONTACTS`, `jp_ai_entity.h:986`).
pub const SENSE_NUM_CONTACTS: usize = 8;

/// No active visual/smell contact (`0`).
pub const SENSE_CON_NONE: i32 = 0;
/// Newly created contact (`SENSE_CON_NEW`, `jp_ai_entity.h:948`).
pub const SENSE_CON_NEW: i32 = 1;
/// Updated existing contact (`SENSE_CON_UPDATED`, `jp_ai_entity.h:949`).
pub const SENSE_CON_UPDATED: i32 = 2;

/// Contact slot update kind: new contact inserted (`SENSE_UPDATE_NEW`, `jp_ai_entity.h:952`).
pub const SENSE_UPDATE_NEW: u32 = 0;
/// Contact slot update kind: contact cancelled (`SENSE_UPDATE_CANCEL`, `jp_ai_entity.h:953`).
pub const SENSE_UPDATE_CANCEL: u32 = 1;
/// Contact slot update kind: existing contact updated (`SENSE_UPDATE_CHANGED`, `jp_ai_entity.h:954`).
pub const SENSE_UPDATE_CHANGED: u32 = 2;

/// No sound contact (`0`).
pub const ARENA_SOUND_NONE: u32 = 0;
/// Footstep sound kind (`ARENA_SOUND_STEP`, `jp_ai_entity.h:957`).
pub const ARENA_SOUND_STEP: u32 = 1;
/// Gunshot sound kind (`ARENA_SOUND_SHOT`, `jp_ai_entity.h:958`).
pub const ARENA_SOUND_SHOT: u32 = 2;

/// Entity event: actor seen (`ENTITY_EVENT_SEE`, `jp_ai_entity.h:1524`).
pub const ENTITY_EVENT_SEE: u32 = 0x3;
/// Entity event: sight of actor lost (`ENTITY_EVENT_LOST_SIGHT`, `jp_ai_entity.h:1525`).
pub const ENTITY_EVENT_LOST_SIGHT: u32 = 0x4;
/// Entity event: gunshot heard (`ENTITY_EVENT_HEAR_SHOT`, `jp_ai_entity.h:1526`).
pub const ENTITY_EVENT_HEAR_SHOT: u32 = 0x5;
/// Entity event: footstep heard (`ENTITY_EVENT_HEAR_STEP`, `jp_ai_entity.h:1527`).
pub const ENTITY_EVENT_HEAR_STEP: u32 = 0x6;

/// Actor type: player (`ACTOR_PLAYER`, `C_actor.h`).
pub const ACTOR_PLAYER: u32 = 2;
/// Actor type: AI human entity (`ACTOR_ENTITY`, `C_actor.h`).
pub const ACTOR_ENTITY: u32 = 0x1b;

/// Entity script flag: `ENTITY_PODVADIM_JAK` (`ESCRIPTF_PODVADIM_JAK`, `jp_ai_entity.h:129`).
pub const ESCRIPTF_PODVADIM_JAK: u32 = 0x4000;

/// Duration (ms) a sound contact remains hearable (`jp_ai_entity.cpp:469`).
pub const SOUND_EXPIRE_MS: u32 = 4000;
/// Duration (ms) a smell contact remains smellable (`jp_ai_entity.cpp:484`).
pub const SMELL_EXPIRE_MS: u32 = 1000;

/// Sentinel connection index indicating an entire blocked node (`BLOCKED_CON_NODE`, `jp_ai_main.h:60`).
pub const BLOCKED_CON_NODE: u32 = 666;
/// Sentinel indicating no web node (`(uint)-1`).
pub const WAYFIND_NODE_NONE: u32 = u32::MAX;
/// Sentinel indicating no web node in `C_web_path` (`WEB_NONE`, `pathweb.h:22`).
pub const WEB_NONE: u16 = 0xffff;

/// `ai_wayfind::place_flags`: start position is off-web (`WAYFIND_START_OFF_WEB`, `jp_ai_main.h:335`).
pub const WAYFIND_START_OFF_WEB: u32 = 1;
/// `ai_wayfind::place_flags`: end position is off-web (`WAYFIND_END_OFF_WEB`, `jp_ai_main.h:336`).
pub const WAYFIND_END_OFF_WEB: u32 = 2;

/// `ai_path_node::type`: straight waypoint (`AIPATHNODE_STRAIGHT`, `jp_ai_main.h:106`).
pub const AIPATHNODE_STRAIGHT: i32 = 0;
/// `ai_path_node::type`: sharp left turn (`AIPATHNODE_CORNER_LEFT`, `jp_ai_main.h:107`).
pub const AIPATHNODE_CORNER_LEFT: i32 = 1;
/// `ai_path_node::type`: sharp right turn (`AIPATHNODE_CORNER_RIGHT`, `jp_ai_main.h:108`).
pub const AIPATHNODE_CORNER_RIGHT: i32 = 2;

/// Web node/connection flags (`pathweb.h:26-65`).
pub const WEBF_PEDESTRIAN: u16 = 0x0001;
pub const WEBF_WALK_AREA: u16 = 0x0002;
pub const WEBF_RAIL: u16 = 0x0004;
pub const WEBF_STOP: u16 = 0x0008;
pub const WEBF_PASSAGE: u16 = 0x0010;
pub const WEBF_ONEWAY: u16 = 0x0080;
pub const WEBF_BLOCKED: u16 = 0x4000;

/// `ai_loc::flags`: human is inside a connection (`AILOC_CONN`, `C_human.h:240`).
pub const AILOC_CONN: u32 = 0x10;

/// Collision flag: test all static geometry (`COLF_ALL`).
pub const COLF_ALL: u32 = 0xffff_ffff;
/// Collision mask used by `hasCornerVisHide` (`CORNER_COLL_FLAGS`, `jp_ai_checkpoints.cpp:44`).
pub const CORNER_COLL_FLAGS: u32 = 0x0034_8d02;

/// Maximum checkpoint line-of-sight retries (`CHECKPOINT_TRIES`, `jp_ai_checkpoints.cpp:47`).
pub const CHECKPOINT_TRIES: u32 = 16;

/// Engine zero tolerance (`MRG_ZERO`, `ls3df.h:48`).
pub const MRG_ZERO: f32 = 1e-8;

/// Maximum path nodes to bound allocations against hostile/cyclic input.
pub const MAX_PATH_NODES: usize = 65_536;
/// Maximum blocked-connection entries stored in `AiWayfind`.
pub const MAX_BLOCKED_CONS: usize = 4_096;
/// Maximum visited nodes in recursive `WeightCheckpoints`.
pub const MAX_WEIGHT_VISITS: usize = 16_384;
/// Maximum recursion depth for `WeightCheckpoints` and `FindPathCompFuncJIPO`.
pub const MAX_RECURSION_DEPTH: usize = 256;
/// Maximum BFS/relaxation rounds in `C_web_path::FindPath*` (`pathweb.cpp:466`).
pub const MAX_WEB_SEARCH_ROUNDS: u32 = 100;

/// World up vector (`UP(0, 1, 0)`, `jp_ai_checkpoints.cpp:53`).
pub const WORLD_UP: Vec3 = Vec3 {
    x: 0.0,
    y: 1.0,
    z: 0.0,
};

// ---------------------------------------------------------------------------
// Math & Basic Types
// ---------------------------------------------------------------------------

/// Opaque handle identifying a mission actor (`C_actor *`).
pub type ActorId = u32;

/// Replaces non-finite floats (`NaN`, `+/-Inf`) with `0.0`.
#[inline]
fn sanitize_finite(v: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

/// 2D ground-plane vector (`S_vector2`, where `x` is world X and `y` is world Z).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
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

    pub fn dot(self, rhs: Self) -> f32 {
        self.x * rhs.x + self.y * rhs.y
    }

    pub fn square(self) -> f32 {
        self.x * self.x + self.y * self.y
    }

    pub fn magnitude(self) -> f32 {
        let sq = self.square();
        if !sq.is_finite() || sq <= 0.0 {
            return 0.0;
        }
        sq.sqrt()
    }

    /// Mirrors `S_vector2::Normalize` (`I3d_math.h`).
    pub fn normalized(self) -> Self {
        if !self.is_finite() {
            return Self::default();
        }
        let len = self.magnitude();
        if len > MRG_ZERO && len.is_finite() {
            Self {
                x: self.x / len,
                y: self.y / len,
            }
        } else {
            self
        }
    }
}

impl Add for Vec2 {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self {
            x: self.x + rhs.x,
            y: self.y + rhs.y,
        }
    }
}

impl Sub for Vec2 {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        Self {
            x: self.x - rhs.x,
            y: self.y - rhs.y,
        }
    }
}

impl Mul<f32> for Vec2 {
    type Output = Self;

    fn mul(self, rhs: f32) -> Self {
        Self {
            x: self.x * rhs,
            y: self.y * rhs,
        }
    }
}

/// 3D world-space vector (`S_vector`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    pub fn dot(self, rhs: Self) -> f32 {
        self.x * rhs.x + self.y * rhs.y + self.z * rhs.z
    }

    pub fn cross(self, rhs: Self) -> Self {
        Self {
            x: self.y * rhs.z - self.z * rhs.y,
            y: self.z * rhs.x - self.x * rhs.z,
            z: self.x * rhs.y - self.y * rhs.x,
        }
    }

    pub fn square(self) -> f32 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }

    pub fn magnitude(self) -> f32 {
        let sq = self.square();
        if !sq.is_finite() || sq <= 0.0 {
            return 0.0;
        }
        if (sq - 1.0).abs() < MRG_ZERO {
            return 1.0;
        }
        sq.sqrt()
    }

    /// Mirrors `S_vector::Normalize` (`I3d_math.h`).
    pub fn normalized(self) -> Self {
        if !self.is_finite() {
            return WORLD_UP;
        }
        let sq = self.square();
        if !sq.is_finite() {
            return WORLD_UP;
        }
        if (sq - 1.0).abs() < MRG_ZERO {
            return self;
        }
        if sq < MRG_ZERO {
            let mut out = self;
            if out.x != 0.0 {
                out.x = if out.x < 0.0 { -1.0 } else { 1.0 };
            } else if out.z != 0.0 {
                out.z = if out.z < 0.0 { -1.0 } else { 1.0 };
            } else {
                out.y = if out.y < 0.0 { -1.0 } else { 1.0 };
            }
            return out;
        }
        let len = sq.sqrt();
        if len <= MRG_ZERO || !len.is_finite() {
            return WORLD_UP;
        }
        let inv = 1.0 / len;
        Self {
            x: self.x * inv,
            y: self.y * inv,
            z: self.z * inv,
        }
    }
}

impl Add for Vec3 {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self {
            x: self.x + rhs.x,
            y: self.y + rhs.y,
            z: self.z + rhs.z,
        }
    }
}

impl Sub for Vec3 {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        Self {
            x: self.x - rhs.x,
            y: self.y - rhs.y,
            z: self.z - rhs.z,
        }
    }
}

impl Mul<f32> for Vec3 {
    type Output = Self;

    fn mul(self, rhs: f32) -> Self {
        Self {
            x: self.x * rhs,
            y: self.y * rhs,
            z: self.z * rhs,
        }
    }
}

/// Signed angle from 2D direction `a` to `b` in `[-PI, PI]` (`AngleTo2`, `C_actor.cpp:1758-1768`).
pub fn angle_to_2(a: Vec2, b: Vec2) -> f32 {
    if !a.is_finite() || !b.is_finite() {
        return 0.0;
    }
    let aa = a.y.atan2(a.x);
    let ab = b.y.atan2(b.x);
    let mut angle = ab - aa;
    if angle < -std::f32::consts::PI {
        angle += std::f32::consts::TAU;
    }
    if angle > std::f32::consts::PI {
        angle -= std::f32::consts::TAU;
    }
    angle
}

/// Safe `atan(num / den)` guarding zero denominators and non-finite inputs.
fn safe_atan_ratio(num: f32, den: f32) -> f32 {
    if !num.is_finite() || !den.is_finite() {
        return 0.0;
    }
    if den.abs() <= MRG_ZERO {
        if num > 0.0 {
            std::f32::consts::FRAC_PI_2
        } else if num < 0.0 {
            -std::f32::consts::FRAC_PI_2
        } else {
            0.0
        }
    } else {
        (num / den).atan()
    }
}

/// Tests whether 3D point `pos` lies inside the trapezoid corridor connecting `a` and `b`
/// (`ai_path::isInConnection`, `jp_ai_checkpoints.cpp:2283-2311`).
fn is_in_connection_3d(a: Vec3, b: Vec3, pos: Vec3, width_a: f32, width_b: f32) -> bool {
    if !a.is_finite()
        || !b.is_finite()
        || !pos.is_finite()
        || !width_a.is_finite()
        || !width_b.is_finite()
    {
        return false;
    }
    let n = (b - a).cross(WORLD_UP).normalized();
    let oa = n * width_a;
    let a1 = a + oa;
    let a2 = a - oa;
    let ob = n * width_b;
    let b1 = b + ob;
    let b2 = b - ob;

    let c0 = (pos.x - a2.x) * (a1.z - a2.z) - (a1.x - a2.x) * (pos.z - a2.z);
    let c1 = (pos.x - a1.x) * (b1.z - a1.z) - (b1.x - a1.x) * (pos.z - a1.z);
    let c2 = (pos.x - b1.x) * (b2.z - b1.z) - (b2.x - b1.x) * (pos.z - b1.z);
    let c3 = (pos.x - b2.x) * (a2.z - b2.z) - (a2.x - b2.x) * (pos.z - b2.z);
    if c0 >= 0.0 {
        c1 >= 0.0 && c2 >= 0.0 && c3 >= 0.0
    } else {
        c1 <= 0.0 && c2 <= 0.0 && c3 <= 0.0
    }
}

/// Tests whether the corner from `a` through `b` to `c` has overlapping corridor widths
/// (`ai_path::areOverlaped`, `jp_ai_checkpoints.cpp:2801-2825`).
fn are_overlaped(
    a: Vec3,
    b: Vec3,
    c: Vec3,
    width1: f32,
    width2: f32,
    dist1: f32,
    dist2: f32,
) -> bool {
    if !a.is_finite() || !b.is_finite() || !c.is_finite() {
        return false;
    }
    let mut x1 = b.x - a.x;
    let mut z1 = b.z - a.z;
    let l1 = (x1 * x1 + z1 * z1).sqrt();
    if l1 > MRG_ZERO && l1.is_finite() {
        let r = 1.0 / l1;
        x1 *= r;
        z1 *= r;
    }
    let mut x2 = c.x - b.x;
    let mut z2 = c.z - b.z;
    let l2 = (x2 * x2 + z2 * z2).sqrt();
    if l2 > MRG_ZERO && l2.is_finite() {
        let r = 1.0 / l2;
        x2 *= r;
        z2 *= r;
    }
    let dot = x1 * x2 + z1 * z2;
    if !dot.is_finite() {
        return false;
    }
    if dot < 0.0 {
        let sum = safe_atan_ratio(width1, dist1) + safe_atan_ratio(width2, dist2);
        let acos_dot = dot.clamp(-1.0, 1.0).acos();
        if sum - (std::f32::consts::PI - acos_dot) >= -0.088 {
            return true;
        }
    }
    false
}

// ===========================================================================
// PART 1: ai_sensors (23 functions, game/ai/jp_ai_entity.cpp)
// ===========================================================================

/// Logged position/direction blob left behind by a human (`ai_blob`, `C_human.h:282-289`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AiBlob {
    pub pos: Vec3,
    pub dir: Vec3,
    pub time: u32,
    pub flags: u32,
    pub actor: Option<ActorId>,
}

/// Visual contact slot (`ai_visual_contact`, `jp_ai_entity.h:937-945`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AiVisualContact {
    pub first_time: u32,
    pub time: u32,
    pub state: i32,
    pub act: Option<ActorId>,
    pub level: f32,
    pub level_change: f32,
}

/// Sound contact slot (`ai_sound_contact`, `jp_ai_entity.h:962-970`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AiSoundContact {
    pub pos: Vec3,
    pub time: u32,
    pub id: u32,
    pub act: Option<ActorId>,
    pub level: f32,
    pub level_change: f32,
}

/// Smell contact slot (`ai_smell_contact`, `jp_ai_entity.h:974-983`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AiSmellContact {
    pub first_time: u32,
    pub time: u32,
    pub state: i32,
    pub blob: Option<AiBlob>,
    pub act: Option<ActorId>,
    pub level: f32,
    pub level_change: f32,
}

/// Output of [`AiSensors::sniff`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SniffSample {
    pub pos: Vec3,
    pub dir: Vec3,
    pub time: u32,
    pub flags: u32,
}

/// Output of [`AiSensors::hear`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HearSample {
    pub pos: Vec3,
    pub time: u32,
}

/// External entity/mission queries required by [`AiSensors`].
pub trait SensorEnv {
    fn game_time(&self) -> u32;
    fn owner_sight(&self, owner: Option<ActorId>) -> f32;
    fn owner_hearing(&self, owner: Option<ActorId>) -> f32;
    fn owner_script_flags(&self, owner: Option<ActorId>) -> u32;
    fn actor_type(&self, act: ActorId) -> u32;
    fn actor_world_pos(&self, act: ActorId) -> Vec3;
    fn actor_world_dir(&self, act: ActorId) -> Vec3;
    fn actor_latest_blob(&self, act: ActorId) -> Option<AiBlob>;
    fn emit_owner_event(&mut self, owner: Option<ActorId>, act: Option<ActorId>, event_id: u32);
}

/// Entity sensory memory (`ai_sensors`, `jp_ai_entity.h:996-1059`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AiSensors {
    pub visual: [AiVisualContact; SENSE_NUM_CONTACTS],
    pub sound: [AiSoundContact; SENSE_NUM_CONTACTS],
    pub smell: [AiSmellContact; SENSE_NUM_CONTACTS],
    pub owner: Option<ActorId>,
    pub visual_min: f32,
    pub sound_min: f32,
    pub smell_min: f32,
    pub visual_max: f32,
    pub sound_max: f32,
    pub smell_max: f32,
    pub visual_min_i: u32,
    pub sound_min_i: u32,
    pub smell_min_i: u32,
    pub visual_max_i: u32,
    pub sound_max_i: u32,
    pub smell_max_i: u32,
}

impl AiSensors {
    /// Constructs a zero-initialized `AiSensors` instance.
    pub fn new() -> Self {
        Self::default()
    }

    /// `ai_sensors::hasVisualCon` (RVA `0x105430`, VA `0x00505430`, `jp_ai_entity.cpp:70-76`).
    ///
    /// Returns the slot index of the active visual contact for `act`, or `-1` if none.
    pub fn has_visual_con(&self, act: Option<ActorId>) -> i32 {
        for (i, slot) in self.visual.iter().enumerate() {
            if slot.act == act && slot.state != SENSE_CON_NONE {
                return i as i32;
            }
        }
        -1
    }

    /// `ai_sensors::hasSoundCon` (RVA `0x105460`, VA `0x00505460`, `jp_ai_entity.cpp:80-96`).
    ///
    /// When `any_id` is `true`, matches any active (`id != 0`) sound of `act`; otherwise matches
    /// the specific `id`. Returns `-1` if none.
    pub fn has_sound_con(&self, act: Option<ActorId>, id: u32, any_id: bool) -> i32 {
        if any_id {
            for (i, slot) in self.sound.iter().enumerate() {
                if slot.act == act && slot.id != ARENA_SOUND_NONE {
                    return i as i32;
                }
            }
        } else {
            for (i, slot) in self.sound.iter().enumerate() {
                if slot.act == act && slot.id == id {
                    return i as i32;
                }
            }
        }
        -1
    }

    /// `ai_sensors::hasSmellCon` (RVA `0x1054c0`, VA `0x005054c0`, `jp_ai_entity.cpp:99-105`).
    ///
    /// Returns the slot index of the active smell contact for `act`, or `-1` if none.
    pub fn has_smell_con(&self, act: Option<ActorId>) -> i32 {
        for (i, slot) in self.smell.iter().enumerate() {
            if slot.act == act && slot.state != SENSE_CON_NONE {
                return i as i32;
            }
        }
        -1
    }

    /// `ai_sensors::NewVisualCon` (RVA `0x1054f0`, VA `0x005054f0`, `jp_ai_entity.cpp:109-124`).
    ///
    /// Registers a new sighting in the lowest-level slot if its level exceeds `visual_min`,
    /// or updates the existing contact for `con.act`.
    pub fn new_visual_con(&mut self, con: &mut AiVisualContact, env: &mut dyn SensorEnv) {
        con.level = sanitize_finite(con.level);
        let act = con.act;
        let i = self.has_visual_con(act);
        if i == -1 {
            env.emit_owner_event(self.owner, act, ENTITY_EVENT_SEE);
            if self.visual_min < con.level {
                con.state = SENSE_CON_NEW;
                con.first_time = con.time;
                con.level_change = 0.0;
                let slot = (self.visual_min_i as usize).min(SENSE_NUM_CONTACTS - 1);
                self.visual[slot] = *con;
                self.update_vis(SENSE_UPDATE_NEW, slot as u32);
            }
        } else {
            self.update_visual_con(i, con);
        }
    }

    /// `ai_sensors::UpdateVisualCon` (RVA `0x105580`, VA `0x00505580`, `jp_ai_entity.cpp:127-135`).
    pub fn update_visual_con(&mut self, i: i32, con: &AiVisualContact) {
        let Ok(idx) = usize::try_from(i) else {
            return;
        };
        if idx >= SENSE_NUM_CONTACTS {
            return;
        }
        let level = sanitize_finite(con.level);
        let change = level - self.visual[idx].level;
        self.visual[idx].level = level;
        self.visual[idx].level_change = (self.visual[idx].level_change * 3.0 + change) * 0.25;
        self.visual[idx].time = con.time;
        self.visual[idx].state = SENSE_CON_UPDATED;
        self.update_vis(SENSE_UPDATE_CHANGED, idx as u32);
    }

    /// `ai_sensors::CancelVisualCon` (RVA `0x1055d0`, VA `0x005055d0`, `jp_ai_entity.cpp:139-163`).
    ///
    /// Cancels an active visual contact, emits `ENTITY_EVENT_LOST_SIGHT`, and for human targets
    /// converts their latest position blob into a smell contact.
    pub fn cancel_visual_con(&mut self, act: Option<ActorId>, env: &mut dyn SensorEnv) {
        let i = self.has_visual_con(act);
        if i == -1 {
            return;
        }
        env.emit_owner_event(self.owner, act, ENTITY_EVENT_LOST_SIGHT);
        let idx = i as usize;
        let vis_act = self.visual[idx].act;
        self.visual[idx].state = SENSE_CON_NONE;
        self.update_vis(SENSE_UPDATE_CANCEL, idx as u32);

        if let Some(a) = vis_act {
            let ty = env.actor_type(a);
            if ty == ACTOR_ENTITY || ty == ACTOR_PLAYER {
                if let Some(target_id) = act {
                    if let Some(blob) = env.actor_latest_blob(target_id) {
                        let mut con = self.analyze_blob(blob, env);
                        if con.level > 0.0 {
                            self.new_smell_con(&mut con);
                        }
                    }
                }
            }
        }
    }

    /// `ai_sensors::UpdateVIS` (RVA `0x105690`, VA `0x00505690`, `jp_ai_entity.cpp:167-210`).
    ///
    /// Maintains the minimum and maximum level trackers across visual contact slots.
    pub fn update_vis(&mut self, what: u32, i: u32) {
        let idx = (i as usize).min(SENSE_NUM_CONTACTS - 1);
        match what {
            SENSE_UPDATE_NEW => {
                self.visual_min = 1.0;
                for (j, slot) in self.visual.iter().enumerate() {
                    if slot.level <= self.visual_min {
                        self.visual_min = slot.level;
                        self.visual_min_i = j as u32;
                    }
                }
                if self.visual[idx].level >= self.visual_max {
                    self.visual_max = self.visual[idx].level;
                    self.visual_max_i = idx as u32;
                }
            }
            SENSE_UPDATE_CANCEL => {
                self.visual_min = 0.0;
                self.visual_min_i = idx as u32;
                if i == self.visual_max_i {
                    self.visual_max = 0.0;
                    for (j, slot) in self.visual.iter().enumerate() {
                        if slot.level >= self.visual_max {
                            self.visual_max = slot.level;
                            self.visual_max_i = j as u32;
                        }
                    }
                }
            }
            SENSE_UPDATE_CHANGED => {
                self.visual_min = 0.0;
                self.visual_max = 0.0;
                for (j, slot) in self.visual.iter().enumerate() {
                    if slot.level <= self.visual_min {
                        self.visual_min = slot.level;
                        self.visual_min_i = j as u32;
                    }
                    if slot.level >= self.visual_max {
                        self.visual_max = slot.level;
                        self.visual_max_i = j as u32;
                    }
                }
            }
            _ => {}
        }
    }

    /// `ai_sensors::NewSoundCon` (RVA `0x1057c0`, VA `0x005057c0`, `jp_ai_entity.cpp:214-235`).
    pub fn new_sound_con(&mut self, con: &mut AiSoundContact, env: &mut dyn SensorEnv) {
        con.level = sanitize_finite(con.level);
        let id = con.id;
        let act = con.act;
        let i = self.has_sound_con(act, id, false);
        if i == -1 {
            match id {
                ARENA_SOUND_STEP => env.emit_owner_event(self.owner, act, ENTITY_EVENT_HEAR_STEP),
                ARENA_SOUND_SHOT => env.emit_owner_event(self.owner, act, ENTITY_EVENT_HEAR_SHOT),
                _ => {}
            }
            if self.sound_min < con.level {
                con.level_change = 0.0;
                let slot = (self.sound_min_i as usize).min(SENSE_NUM_CONTACTS - 1);
                self.sound[slot] = *con;
                self.update_snd(SENSE_UPDATE_NEW, slot as u32);
            }
        } else {
            self.update_sound_con(i, con);
        }
    }

    /// `ai_sensors::UpdateSoundCon` (RVA `0x105850`, VA `0x00505850`, `jp_ai_entity.cpp:238-246`).
    pub fn update_sound_con(&mut self, i: i32, con: &AiSoundContact) {
        let Ok(idx) = usize::try_from(i) else {
            return;
        };
        if idx >= SENSE_NUM_CONTACTS {
            return;
        }
        let level = sanitize_finite(con.level);
        let change = level - self.sound[idx].level;
        self.sound[idx].level = level;
        self.sound[idx].level_change = (self.sound[idx].level_change * 3.0 + change) * 0.25;
        self.sound[idx].time = con.time;
        self.sound[idx].pos = con.pos;
        self.update_snd(SENSE_UPDATE_CHANGED, idx as u32);
    }

    /// `ai_sensors::CancelSoundCon` (RVA `0x1058c0`, VA `0x005058c0`, `jp_ai_entity.cpp:249-256`).
    pub fn cancel_sound_con(&mut self, act: Option<ActorId>, id: u32) {
        let i = self.has_sound_con(act, id, false);
        if i != -1 {
            let idx = i as usize;
            self.sound[idx].id = ARENA_SOUND_NONE;
            self.update_snd(SENSE_UPDATE_CANCEL, idx as u32);
        }
    }

    /// `ai_sensors::UpdateSND` (RVA `0x105900`, VA `0x00505900`, `jp_ai_entity.cpp:260-303`).
    pub fn update_snd(&mut self, what: u32, i: u32) {
        let idx = (i as usize).min(SENSE_NUM_CONTACTS - 1);
        match what {
            SENSE_UPDATE_NEW => {
                self.sound_min = 1.0;
                for (j, slot) in self.sound.iter().enumerate() {
                    if slot.level <= self.sound_min {
                        self.sound_min = slot.level;
                        self.sound_min_i = j as u32;
                    }
                }
                if self.sound[idx].level >= self.sound_max {
                    self.sound_max = self.sound[idx].level;
                    self.sound_max_i = idx as u32;
                }
            }
            SENSE_UPDATE_CANCEL => {
                self.sound_min = 0.0;
                self.sound_min_i = idx as u32;
                if i == self.sound_max_i {
                    self.sound_max = 0.0;
                    for (j, slot) in self.sound.iter().enumerate() {
                        if slot.level >= self.sound_max {
                            self.sound_max = slot.level;
                            self.sound_max_i = j as u32;
                        }
                    }
                }
            }
            SENSE_UPDATE_CHANGED => {
                self.sound_min = 0.0;
                self.sound_max = 0.0;
                for (j, slot) in self.sound.iter().enumerate() {
                    if slot.level <= self.sound_min {
                        self.sound_min = slot.level;
                        self.sound_min_i = j as u32;
                    }
                    if slot.level >= self.sound_max {
                        self.sound_max = slot.level;
                        self.sound_max_i = j as u32;
                    }
                }
            }
            _ => {}
        }
    }

    /// `ai_sensors::NewSmellCon` (RVA `0x105a40`, VA `0x00505a40`, `jp_ai_entity.cpp:307-324`).
    ///
    /// Moves `con.blob` into the target smell slot (replacing any old blob) or updates the
    /// existing slot for `con.act`.
    pub fn new_smell_con(&mut self, con: &mut AiSmellContact) {
        con.level = sanitize_finite(con.level);
        let i = self.has_smell_con(con.act);
        if i == -1 {
            con.first_time = con.time;
            con.level_change = 0.0;
            let slot = (self.smell_min_i as usize).min(SENSE_NUM_CONTACTS - 1);
            let moved_blob = con.blob.take();
            self.smell[slot] = AiSmellContact {
                first_time: con.first_time,
                time: con.time,
                state: con.state,
                blob: moved_blob,
                act: con.act,
                level: con.level,
                level_change: con.level_change,
            };
            self.update_smell(SENSE_UPDATE_NEW, slot as u32);
        } else {
            self.update_smell_con(i, con);
            con.blob = None;
        }
    }

    /// `ai_sensors::UpdateSmellCon` (RVA `0x105b00`, VA `0x00505b00`, `jp_ai_entity.cpp:327-338`).
    pub fn update_smell_con(&mut self, i: i32, con: &mut AiSmellContact) {
        let Ok(idx) = usize::try_from(i) else {
            return;
        };
        if idx >= SENSE_NUM_CONTACTS {
            return;
        }
        let level = sanitize_finite(con.level);
        let change = level - self.smell[idx].level;
        // Faithful to original: `smell[i].level` itself is not overwritten here.
        self.smell[idx].level_change = (self.smell[idx].level_change * 3.0 + change) * 0.25;
        self.smell[idx].time = con.time;
        self.smell[idx].blob = con.blob.take();
        self.update_smell(SENSE_UPDATE_CHANGED, idx as u32);
    }

    /// `ai_sensors::CancelSmellCon` (RVA `0x105b80`, VA `0x00505b80`, `jp_ai_entity.cpp:341-352`).
    pub fn cancel_smell_con(&mut self, act: Option<ActorId>) {
        let i = self.has_smell_con(act);
        if i != -1 {
            let idx = i as usize;
            self.smell[idx].state = SENSE_CON_NONE;
            self.smell[idx].blob = None;
            self.update_smell(SENSE_UPDATE_CANCEL, idx as u32);
        }
    }

    /// `ai_sensors::UpdateSMELL` (RVA `0x105be0`, VA `0x00505be0`, `jp_ai_entity.cpp:356-399`).
    pub fn update_smell(&mut self, what: u32, i: u32) {
        let idx = (i as usize).min(SENSE_NUM_CONTACTS - 1);
        match what {
            SENSE_UPDATE_NEW => {
                self.smell_min = 1.0;
                for (j, slot) in self.smell.iter().enumerate() {
                    if slot.level <= self.smell_min {
                        self.smell_min = slot.level;
                        self.smell_min_i = j as u32;
                    }
                }
                if self.smell[idx].level >= self.smell_max {
                    self.smell_max = self.smell[idx].level;
                    self.smell_max_i = idx as u32;
                }
            }
            SENSE_UPDATE_CANCEL => {
                self.smell_min = 0.0;
                self.smell_min_i = idx as u32;
                if i == self.smell_max_i {
                    self.smell_max = 0.0;
                    for (j, slot) in self.smell.iter().enumerate() {
                        if slot.level >= self.smell_max {
                            self.smell_max = slot.level;
                            self.smell_max_i = j as u32;
                        }
                    }
                }
            }
            SENSE_UPDATE_CHANGED => {
                self.smell_min = 0.0;
                self.smell_max = 0.0;
                for (j, slot) in self.smell.iter().enumerate() {
                    if slot.level <= self.smell_min {
                        self.smell_min = slot.level;
                        self.smell_min_i = j as u32;
                    }
                    if slot.level >= self.smell_max {
                        self.smell_max = slot.level;
                        self.smell_max_i = j as u32;
                    }
                }
            }
            _ => {}
        }
    }

    /// `ai_sensors::Init` (RVA `0x105d20`, VA `0x00505d20`, `jp_ai_entity.cpp:403-424`).
    pub fn init(&mut self, owner: Option<ActorId>) {
        self.owner = owner;
        for i in 0..SENSE_NUM_CONTACTS {
            self.visual[i].act = None;
            self.visual[i].state = SENSE_CON_NONE;
            self.visual[i].first_time = 0;
            self.visual[i].time = 0;

            self.sound[i].act = None;
            self.sound[i].id = ARENA_SOUND_NONE;
            self.sound[i].time = 0;

            self.smell[i].act = None;
            self.smell[i].state = SENSE_CON_NONE;
            self.smell[i].first_time = 0;
            self.smell[i].time = 0;
            self.smell[i].blob = None;
        }
        self.visual_min = 0.0;
        self.sound_min = 0.0;
        self.smell_min = 0.0;
        self.visual_max = 0.0;
        self.sound_max = 0.0;
        self.smell_max = 0.0;
        self.visual_min_i = 0;
        self.sound_min_i = 0;
        self.smell_min_i = 0;
        self.visual_max_i = 0;
        self.sound_max_i = 0;
        self.smell_max_i = 0;
    }

    /// `ai_sensors::Destroy` (RVA `0x105dc0`, VA `0x00505dc0`, `jp_ai_entity.cpp:428-452`).
    pub fn destroy(&mut self) {
        for i in 0..SENSE_NUM_CONTACTS {
            self.visual[i].act = None;
            self.visual[i].state = SENSE_CON_NONE;
            self.visual[i].first_time = 0;
            self.visual[i].time = 0;

            self.sound[i].act = None;
            self.sound[i].id = ARENA_SOUND_NONE;
            self.sound[i].time = 0;

            self.smell[i].act = None;
            self.smell[i].state = SENSE_CON_NONE;
            self.smell[i].first_time = 0;
            self.smell[i].time = 0;
            self.smell[i].blob = None;
        }
        self.visual_min = 0.0;
        self.sound_min = 0.0;
        self.smell_min = 0.0;
        self.visual_max = 0.0;
        self.sound_max = 0.0;
        self.smell_max = 0.0;
        self.visual_min_i = 0;
        self.sound_min_i = 0;
        self.smell_min_i = 0;
        self.visual_max_i = 0;
        self.sound_max_i = 0;
        self.smell_max_i = 0;
    }

    /// `ai_sensors::isVisible` (RVA `0x105e80`, VA `0x00505e80`, `jp_ai_entity.cpp:455-461`).
    pub fn is_visible(&self, act: Option<ActorId>, env: &dyn SensorEnv) -> bool {
        let i = self.has_visual_con(act);
        if i >= 0 {
            let sight = sanitize_finite(env.owner_sight(self.owner));
            return self.visual[i as usize].level > 1.05 - sight;
        }
        false
    }

    /// `ai_sensors::isHearable` (RVA `0x105ed0`, VA `0x00505ed0`, `jp_ai_entity.cpp:465-477`).
    ///
    /// A sound contact expires after `4000` ms (`SOUND_EXPIRE_MS`), automatically cancelling
    /// the slot. Otherwise returns true when `1.05 - hearing < level`.
    pub fn is_hearable(
        &mut self,
        act: Option<ActorId>,
        id: u32,
        any_id: bool,
        env: &dyn SensorEnv,
    ) -> bool {
        let i = self.has_sound_con(act, id, any_id);
        if i >= 0 {
            let idx = i as usize;
            let now = env.game_time();
            if self.sound[idx].time.saturating_add(SOUND_EXPIRE_MS) < now {
                let sound_id = self.sound[idx].id;
                self.cancel_sound_con(act, sound_id);
                return false;
            }
            let hearing = sanitize_finite(env.owner_hearing(self.owner));
            if 1.05 - hearing < self.sound[idx].level {
                return true;
            }
        }
        false
    }

    /// `ai_sensors::isSmellable` (RVA `0x105f60`, VA `0x00505f60`, `jp_ai_entity.cpp:481-487`).
    ///
    /// Returns true if an active smell contact exists for `act`, `1.0 - sight < level`,
    /// and elapsed time `time - smell[i].time < 1000` ms.
    pub fn is_smellable(&self, act: Option<ActorId>, time: u32, env: &dyn SensorEnv) -> bool {
        let i = self.has_smell_con(act);
        if i >= 0 {
            let idx = i as usize;
            let sight = sanitize_finite(env.owner_sight(self.owner));
            if 1.0 - sight < self.smell[idx].level
                && time.wrapping_sub(self.smell[idx].time) < SMELL_EXPIRE_MS
            {
                return true;
            }
        }
        false
    }

    /// `ai_sensors::Sniff` (RVA `0x105fd0`, VA `0x00505fd0`, `jp_ai_entity.cpp:490-516`).
    ///
    /// If the owner has `ESCRIPTF_PODVADIM_JAK` set, returns the actor's live world position,
    /// world direction, current game time, and flags `0`. Otherwise returns the stored smell
    /// blob's data if `1.0 - sight < level`.
    pub fn sniff(&self, act: Option<ActorId>, env: &dyn SensorEnv) -> Option<SniffSample> {
        if (env.owner_script_flags(self.owner) & ESCRIPTF_PODVADIM_JAK) != 0 {
            let actor_id = act?;
            return Some(SniffSample {
                pos: env.actor_world_pos(actor_id),
                dir: env.actor_world_dir(actor_id),
                time: env.game_time(),
                flags: 0,
            });
        }
        let i = self.has_smell_con(act);
        if i >= 0 {
            let idx = i as usize;
            let sight = sanitize_finite(env.owner_sight(self.owner));
            if 1.0 - sight < self.smell[idx].level {
                if let Some(blob) = self.smell[idx].blob {
                    return Some(SniffSample {
                        pos: blob.pos,
                        dir: blob.dir,
                        time: blob.time,
                        flags: blob.flags,
                    });
                }
            }
        }
        None
    }

    /// `ai_sensors::Hear` (RVA `0x106270`, VA `0x00506270`, `jp_ai_entity.cpp:519-530`).
    pub fn hear(&self, act: Option<ActorId>, id: u32, env: &dyn SensorEnv) -> Option<HearSample> {
        let i = self.has_sound_con(act, id, false);
        if i >= 0 {
            let idx = i as usize;
            let hearing = sanitize_finite(env.owner_hearing(self.owner));
            if 1.0 - hearing < self.sound[idx].level {
                return Some(HearSample {
                    pos: self.sound[idx].pos,
                    time: self.sound[idx].time,
                });
            }
        }
        None
    }

    /// `ai_sensors::AnalyzeBlob` (RVA `0x106300`, VA `0x00506300`, `jp_ai_entity.cpp:534-543`).
    pub fn analyze_blob(&self, blob: AiBlob, env: &dyn SensorEnv) -> AiSmellContact {
        AiSmellContact {
            first_time: 0,
            time: env.game_time(),
            state: SENSE_CON_NEW,
            act: blob.actor,
            blob: Some(blob),
            level: 1.0,
            level_change: 0.0,
        }
    }
}

// ===========================================================================
// PART 2: ai_wayfind (21 functions, jp_ai_checkpoints.cpp + jp_ai_main.h)
// ===========================================================================

/// A blocked web connection or node (`blocked_con`, `jp_ai_main.h:64-70`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BlockedCon {
    pub node: u32,
    pub blocked_node: u32,
    pub conn: u32,
    pub time: u32,
}

/// Unpacked checkpoint descriptor (`ai_check_desc`, `jp_ai_main.h:43-57`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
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
    /// Mirrors `ai_check_desc::UNPACKDATA` (VA `0x004f9250`, `jp_ai_checkpoints.cpp:198-205`).
    pub fn unpack_data(&mut self, data: u32) {
        self.unknown_0 = data >> 24;
        self.unknown_4 = (data >> 20) & 0xf;
        self.unknown_8 = (data >> 16) & 0xf;
        self.unknown_c = (data >> 8) & 0xff;
        self.unknown_10 = data & 0xff;
    }

    /// Mirrors `ai_check_desc::UNPACKRANGES` (VA `0x004f9290`, `jp_ai_checkpoints.cpp:208-213`).
    pub fn unpack_ranges(&mut self, data: u32) {
        self.width = (data & 0xffff) as f32 * 0.01;
        self.unknown_18 = ((data >> 16) & 0xff) as f32 * 0.25;
        self.range_scale = (data >> 24) as f32 * 0.25;
    }
}

/// Search state for `FindWaySEARCH` / `WeightCheckpoints` (`ai_check_search`, `jp_ai_main.h:28-39`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AiCheckSearch {
    pub pos: Vec3,
    pub center: Vec3,
    pub dir: Vec3,
    pub max_dist_sq: f32,
    pub max_center_dist_sq: f32,
    pub best_weight: f32,
    pub best_node: i32,
}

impl Default for AiCheckSearch {
    fn default() -> Self {
        Self {
            pos: Vec3::default(),
            center: Vec3::default(),
            dir: Vec3::default(),
            max_dist_sq: 0.0,
            max_center_dist_sq: 0.0,
            best_weight: -66_666.0,
            best_node: -1,
        }
    }
}

/// Corner segment special (`ai_seg_corner`, `jp_ai_segments.h:58-73`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AiSegCorner {
    pub id: u32,
    pub pos: Vec3,
    pub edges: [Vec2; 2],
    pub across: Vec2,
    pub radius: f32,
    pub angle: f32,
    pub flags: i32,
    pub use_time: u32,
    pub user: Option<ActorId>,
}

/// Special entry attached to a `CheckSegment` (`jp_ai_segments.h:19-87`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CheckSegSpecial {
    Actor { pos: Vec3, radius: f32 },
    Corner(AiSegCorner),
    Other,
}

/// Check segment (`check_seg`, `jp_ai_segments.h:91-168`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CheckSegment {
    pub pos: Vec3,
    pub indexes: Vec<u32>,
    pub flags: u32,
    pub radius: f32,
    pub specials: Vec<CheckSegSpecial>,
}

/// Collection of check segments (`check_seg_clusters`, `jp_ai_segments.h:177-193`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CheckSegClusters {
    pub segments: Vec<CheckSegment>,
}

/// Corner cover result (`ai_corner_hide_info`, `jp_ai_entity.h:481-489`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AiCornerHideInfo {
    pub pos: Vec3,
    pub dir: Vec3,
    pub corner_id: Option<u32>,
    pub side: u32,
    pub distance: f32,
}

/// Result of `AiWayfind::has_corner_vis_hide`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CornerHideSample {
    pub pos: Vec3,
    pub dir: Vec3,
    pub side: u32,
}

/// Waypoint node of an `AiPath` (`ai_path_node`, `jp_ai_main.h:75-86`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AiPathNode {
    pub right: Vec3,
    pub left: Vec3,
    pub dir: Vec3,
    pub pos: Vec3,
    pub width: f32,
    pub web_node: i32,
    pub node_type: i32,
}

/// Constructed path returned by [`AiWayfind::get_optimal_path`] (`ai_path`, `jp_ai_main.h:134-236`).
#[derive(Clone, Debug, PartialEq)]
pub struct AiPath {
    pub last_pos: Vec3,
    pub obstacle_pos: Vec3,
    pub nodes: Vec<AiPathNode>,
    pub blocked: BlockedCon,
    pub node_index: i32,
    pub spec_index: i32,
    pub search_time: u32,
    pub stuck_count: u32,
    pub obstacle: Option<ActorId>,
    pub obstacle_corner: i32,
    pub spec_found: bool,
    pub walk_only: bool,
    pub target: Vec3,
    pub node_pos: Vec3,
    pub state: i32,
    pub reach_sq: f32,
    pub special_id: Option<u32>,
}

impl Default for AiPath {
    fn default() -> Self {
        Self {
            last_pos: Vec3::default(),
            obstacle_pos: Vec3::default(),
            nodes: Vec::new(),
            blocked: BlockedCon::default(),
            node_index: -1,
            spec_index: -1,
            search_time: 0,
            stuck_count: 0,
            obstacle: None,
            obstacle_corner: 0,
            spec_found: false,
            walk_only: false,
            target: Vec3::default(),
            node_pos: Vec3::default(),
            state: 0,
            reach_sq: 0.0,
            special_id: None,
        }
    }
}

/// Directed connection in `C_web_node` (`C_web_connection`, `pathweb.h:69-111`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WebConnection {
    pub node: u16,
    pub flags: u16,
    pub distance: f32,
}

/// Walking web node (`C_web_node`, `pathweb.h:113-223`).
#[derive(Clone, Debug, PartialEq)]
pub struct WebNode {
    pub pos: Vec3,
    pub flags: u16,
    pub id: u16,
    pub width: u32,
    pub packed_desc: u32,
    pub conns: Vec<WebConnection>,
}

impl Default for WebNode {
    fn default() -> Self {
        Self {
            pos: Vec3::default(),
            flags: 0,
            id: 0,
            width: 50,
            packed_desc: 0,
            conns: Vec::new(),
        }
    }
}

impl WebNode {
    /// Width in centimetres (`C_web_node::GetWidth`, low 16 bits of `width`).
    pub fn width_cm(&self) -> u32 {
        self.width & 0xffff
    }

    /// Width in metres (`GetWidth() * 0.01f`).
    pub fn width_meters(&self) -> f32 {
        self.width_cm() as f32 * 0.01
    }
}

/// Walking web graph (`C_web_path`, `pathweb.h:231-337`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WebPath {
    pub nodes: Vec<WebNode>,
}

impl WebPath {
    pub fn new() -> Self {
        Self { nodes: Vec::new() }
    }

    /// Adds a node and returns its index.
    pub fn add_node(&mut self, node: WebNode) -> u32 {
        let idx = self.nodes.len() as u32;
        self.nodes.push(node);
        idx
    }

    /// Connects two nodes symmetrically with computed Euclidean distance.
    pub fn connect_both(&mut self, a: u16, b: u16, flags: u16) {
        let (ia, ib) = (a as usize, b as usize);
        if ia >= self.nodes.len() || ib >= self.nodes.len() || ia == ib {
            return;
        }
        let dist = (self.nodes[ib].pos - self.nodes[ia].pos).magnitude();
        self.nodes[ia].conns.push(WebConnection {
            node: b,
            flags,
            distance: dist,
        });
        self.nodes[ib].conns.push(WebConnection {
            node: a,
            flags,
            distance: dist,
        });
    }

    /// Checks whether nodes are sorted ascending by `pos.x` (`C_web_path::IsSorted`).
    pub fn is_sorted(&self) -> bool {
        self.nodes
            .windows(2)
            .all(|w| w[0].pos.x.is_finite() && w[1].pos.x.is_finite() && w[0].pos.x <= w[1].pos.x)
    }

    /// Mirrors `C_web_path::GetNearNode` (`pathweb.cpp:733-800`).
    ///
    /// Uses binary search by X when nodes are sorted, or full scan otherwise so unsorted test
    /// webs also return the exact nearest unblocked node matching `flags`.
    pub fn get_near_node(&self, pos: Vec3, radius: f32, flags: u16) -> i32 {
        if !pos.is_finite() || self.nodes.is_empty() {
            return -1;
        }
        let min_sq = if radius.is_finite() && radius > 0.0 {
            radius * radius + 0.001
        } else {
            -1.0
        };
        let n_len = self.nodes.len();
        let mut best = 3.4e38_f32;
        let mut found = -1_i32;

        if self.is_sorted() {
            let mut lo = 0usize;
            let mut hi = n_len - 1;
            let start = if pos.x < self.nodes[0].pos.x {
                0
            } else if pos.x > self.nodes[hi].pos.x {
                hi
            } else {
                let mut mid = 0usize;
                while hi - lo > 1 {
                    mid = lo + (hi - lo) / 2;
                    if pos.x < self.nodes[mid].pos.x {
                        hi = mid;
                    } else {
                        lo = mid;
                    }
                }
                mid
            };

            let mut idx = start as i64;
            while idx >= 0 {
                let n = &self.nodes[idx as usize];
                if (n.flags & flags) != 0 && (n.flags & WEBF_BLOCKED) == 0 {
                    let dx = pos.x - n.pos.x;
                    let dx_sq = dx * dx;
                    if dx_sq > best {
                        break;
                    }
                    let dy = pos.y - n.pos.y;
                    let dz = pos.z - n.pos.z;
                    let d = dx_sq + dy * dy + dz * dz;
                    if d.is_finite() && d >= min_sq && d < best {
                        best = d;
                        found = idx as i32;
                    }
                }
                idx -= 1;
            }
            for (j, n) in self.nodes.iter().enumerate().skip(start + 1) {
                if (n.flags & flags) == 0 || (n.flags & WEBF_BLOCKED) != 0 {
                    continue;
                }
                let dx = n.pos.x - pos.x;
                let dx_sq = dx * dx;
                if dx_sq > best {
                    break;
                }
                let dy = pos.y - n.pos.y;
                let dz = n.pos.z - pos.z;
                let d = dx_sq + dy * dy + dz * dz;
                if d.is_finite() && d >= min_sq && d < best {
                    best = d;
                    found = j as i32;
                }
            }
        } else {
            for (j, n) in self.nodes.iter().enumerate() {
                if (n.flags & flags) == 0 || (n.flags & WEBF_BLOCKED) != 0 {
                    continue;
                }
                let d = (pos - n.pos).square();
                if d.is_finite() && d >= min_sq && d < best {
                    best = d;
                    found = j as i32;
                }
            }
        }
        found
    }

    /// Mirrors `C_web_path::FindPath` (`pathweb.cpp:399-488`).
    pub fn find_path(&self, from: u32, to: u32, path: &mut Vec<u32>, flags: u16) -> bool {
        let num_nodes = self.nodes.len();
        if num_nodes == 0 || from as usize >= num_nodes || to as usize >= num_nodes {
            return false;
        }
        if from == to {
            path.clear();
            path.push(from);
            return true;
        }
        let mut pf_from = vec![WEB_NONE; num_nodes];
        let mut pf_dist = vec![1e10_f32; num_nodes];
        let mut cur = vec![from];
        let mut next: Vec<u32> = Vec::new();
        let mut best = 1e10_f32;
        let mut rounds = 0u32;
        pf_dist[from as usize] = 0.0;

        while !cur.is_empty() {
            for &u in &cur {
                let node = &self.nodes[u as usize];
                for conn in &node.conns {
                    if (conn.flags & flags) == 0 {
                        continue;
                    }
                    if (conn.flags & (WEBF_ONEWAY | WEBF_BLOCKED)) != 0 {
                        continue;
                    }
                    let v = conn.node as usize;
                    if v >= num_nodes {
                        continue;
                    }
                    let distance = pf_dist[u as usize] + sanitize_finite(conn.distance);
                    if distance < best && distance < pf_dist[v] {
                        if !next.contains(&(v as u32)) {
                            next.push(v as u32);
                        }
                        pf_dist[v] = distance;
                        pf_from[v] = u as u16;
                        if v as u32 == to {
                            best = distance;
                            break;
                        }
                    }
                }
            }
            rounds = rounds.saturating_add(1);
            if rounds > MAX_WEB_SEARCH_ROUNDS {
                return false;
            }
            std::mem::swap(&mut cur, &mut next);
            next.clear();
        }

        if pf_from[to as usize] == WEB_NONE {
            return false;
        }
        Self::reconstruct_path(from, to, &pf_from, true, path)
    }

    /// Mirrors `C_web_path::FindPathCompFunc(from, to, ...)` (`pathweb.cpp:492-573`).
    pub fn find_path_comp_func_to<F>(
        &self,
        from: u32,
        to: u32,
        path: &mut Vec<u32>,
        flags: u16,
        mut cost_fn: F,
    ) -> bool
    where
        F: FnMut(u16, u16, u8) -> f32,
    {
        let num_nodes = self.nodes.len();
        if num_nodes == 0 || from as usize >= num_nodes || to as usize >= num_nodes {
            return false;
        }
        if from == to {
            path.clear();
            path.push(from);
            return true;
        }
        let mut pf_from = vec![WEB_NONE; num_nodes];
        let mut pf_dist = vec![1e10_f32; num_nodes];
        let mut cur = vec![from];
        let mut next: Vec<u32> = Vec::new();
        let mut best = 1e10_f32;
        let mut rounds = 0u32;
        pf_dist[from as usize] = 0.0;

        while !cur.is_empty() {
            for &u in &cur {
                let node = &self.nodes[u as usize];
                for (j, conn) in node.conns.iter().enumerate() {
                    if (conn.flags & flags) == 0 {
                        continue;
                    }
                    if (conn.flags & (WEBF_ONEWAY | WEBF_BLOCKED)) != 0 {
                        continue;
                    }
                    let v = conn.node as usize;
                    if v >= num_nodes {
                        continue;
                    }
                    let step_cost = sanitize_finite(cost_fn(u as u16, conn.node, j as u8));
                    let distance = step_cost + pf_dist[u as usize];
                    if distance < best && distance < pf_dist[v] {
                        if !next.contains(&(v as u32)) {
                            next.push(v as u32);
                        }
                        pf_dist[v] = distance;
                        pf_from[v] = u as u16;
                        if v as u32 == to {
                            best = distance;
                        }
                    }
                }
            }
            rounds = rounds.saturating_add(1);
            if rounds > MAX_WEB_SEARCH_ROUNDS {
                return false;
            }
            std::mem::swap(&mut cur, &mut next);
            next.clear();
        }

        if pf_from[to as usize] == WEB_NONE {
            return false;
        }
        Self::reconstruct_path(from, to, &pf_from, true, path)
    }

    /// Mirrors `C_web_path::FindPathCompFunc(from, end, ...)` (`pathweb.cpp:578-668`).
    pub fn find_path_comp_func_end<E, F>(
        &self,
        from: u32,
        path: &mut Vec<u32>,
        flags: u16,
        mut end_fn: E,
        mut cost_fn: F,
    ) -> bool
    where
        E: FnMut(u16) -> i32,
        F: FnMut(u16, u16, u8) -> f32,
    {
        let num_nodes = self.nodes.len();
        if num_nodes == 0 || from as usize >= num_nodes {
            return false;
        }
        let mut pf_from = vec![WEB_NONE; num_nodes];
        let mut pf_dist = vec![1e10_f32; num_nodes];
        let mut cur = vec![from];
        let mut next: Vec<u32> = Vec::new();
        let mut best_node = WEB_NONE;
        let mut best = 1e10_f32;
        let mut add_end = true;
        let mut rounds = 0u32;
        pf_dist[from as usize] = 0.0;

        while !cur.is_empty() {
            for &u in &cur {
                let node = &self.nodes[u as usize];
                for (j, conn) in node.conns.iter().enumerate() {
                    if (conn.flags & flags) == 0 {
                        continue;
                    }
                    if (conn.flags & (WEBF_ONEWAY | WEBF_BLOCKED)) != 0 {
                        continue;
                    }
                    let v = conn.node as usize;
                    if v >= num_nodes {
                        continue;
                    }
                    let step_cost = sanitize_finite(cost_fn(u as u16, conn.node, j as u8));
                    let distance = step_cost + pf_dist[u as usize];
                    if distance < best && distance < pf_dist[v] {
                        let is_new = !next.contains(&(v as u32));
                        pf_dist[v] = distance;
                        pf_from[v] = u as u16;
                        match end_fn(conn.node) {
                            2 => {
                                add_end = false;
                                best_node = conn.node;
                                best = distance;
                            }
                            1 => {
                                best_node = conn.node;
                                best = distance;
                            }
                            3 => continue,
                            _ => {}
                        }
                        if is_new {
                            next.push(v as u32);
                        }
                    }
                }
            }
            rounds = rounds.saturating_add(1);
            if rounds > MAX_WEB_SEARCH_ROUNDS {
                return false;
            }
            std::mem::swap(&mut cur, &mut next);
            next.clear();
        }

        if best_node == WEB_NONE {
            return false;
        }
        Self::reconstruct_path(from, best_node as u32, &pf_from, add_end, path)
    }

    /// Mirrors `C_web_path::FindPathCompFuncJIPO` (`pathweb.cpp:871-950`).
    pub fn find_path_comp_func_jipo<E, F>(
        &self,
        from: u32,
        path: &mut Vec<u32>,
        mut end_fn: E,
        mut cost_fn: F,
    ) -> bool
    where
        E: FnMut(u16) -> i32,
        F: FnMut(u16, u16, u8) -> f32,
    {
        if from as usize >= self.nodes.len() {
            return false;
        }
        let mut best_distance = 666_666.0_f32;
        let mut visited = vec![false; self.nodes.len()];
        visited[from as usize] = true;
        if let Some(found) = self.jipo_nodeproc(
            from,
            WAYFIND_NODE_NONE,
            &mut end_fn,
            &mut cost_fn,
            &mut best_distance,
            0.0,
            0,
            &mut visited,
        ) {
            for node in found {
                if path.len() < MAX_PATH_NODES {
                    path.push(node);
                }
            }
            return true;
        }
        false
    }

    #[allow(clippy::too_many_arguments)]
    fn jipo_nodeproc<E, F>(
        &self,
        from: u32,
        prev_node: u32,
        end_fn: &mut E,
        cost_fn: &mut F,
        best_distance: &mut f32,
        add: f32,
        depth: usize,
        visited: &mut [bool],
    ) -> Option<Vec<u32>>
    where
        E: FnMut(u16) -> i32,
        F: FnMut(u16, u16, u8) -> f32,
    {
        if depth >= MAX_RECURSION_DEPTH || from as usize >= self.nodes.len() {
            return None;
        }
        let mut result: Option<Vec<u32>> = None;
        let node = &self.nodes[from as usize];
        for (i, conn) in node.conns.iter().enumerate() {
            if (conn.flags & (WEBF_ONEWAY | WEBF_BLOCKED)) != 0 {
                continue;
            }
            let to = conn.node as u32;
            if to == prev_node || to as usize >= self.nodes.len() {
                continue;
            }
            if (self.nodes[to as usize].flags & WEBF_BLOCKED) != 0 {
                continue;
            }
            let mut len = sanitize_finite(cost_fn(from as u16, conn.node, i as u8));
            match end_fn(conn.node) {
                0 => {
                    len += add;
                    if len <= *best_distance && !visited[to as usize] {
                        visited[to as usize] = true;
                        let sub = self.jipo_nodeproc(
                            to,
                            from,
                            end_fn,
                            cost_fn,
                            best_distance,
                            len,
                            depth + 1,
                            visited,
                        );
                        visited[to as usize] = false;
                        if let Some(mut sub_vec) = sub {
                            sub_vec.insert(0, from);
                            result = Some(sub_vec);
                        }
                    }
                }
                1 => {
                    len += add;
                    if len < *best_distance {
                        *best_distance = len;
                        result = Some(vec![from, to]);
                    }
                }
                2 => {
                    len += add;
                    if len < *best_distance {
                        *best_distance = len;
                        result = Some(vec![from]);
                    }
                }
                _ => {}
            }
        }
        result
    }

    fn reconstruct_path(
        from: u32,
        end: u32,
        pf_from: &[u16],
        include_end: bool,
        out: &mut Vec<u32>,
    ) -> bool {
        let mut rev = Vec::new();
        if include_end {
            rev.push(end);
        }
        let mut cur = end;
        let mut steps = 0usize;
        let max_steps = pf_from.len().min(MAX_PATH_NODES);
        while cur != from {
            steps += 1;
            if steps > max_steps || cur as usize >= pf_from.len() {
                return false;
            }
            let prev = pf_from[cur as usize];
            if prev == WEB_NONE {
                return false;
            }
            rev.push(prev as u32);
            cur = prev as u32;
        }
        out.clear();
        for &n in rev.iter().rev() {
            out.push(n);
        }
        true
    }
}

/// Human's cached walking-web location (`ai_loc`, `C_human.h:244-276`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AiHumanLoc {
    pub node: u32,
    pub other_node: u32,
    pub flags: u32,
}

impl AiHumanLoc {
    /// Mirrors `ai_loc::GetConnNode` (`C_human.h:266-269`).
    pub fn get_conn_node(&self) -> u32 {
        if (self.flags & AILOC_CONN) != 0 {
            self.other_node
        } else {
            self.node
        }
    }
}

/// Search options bundling web mode mask and blocked-connection avoidance flag.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WayfindOptions {
    pub mode: u32,
    pub use_blocked: bool,
}

/// Width triplet `(width1, width2, width3)` passed to [`AiWayfind::get_lr`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SegmentWidths {
    pub w1: f32,
    pub w2: f32,
    pub w3: f32,
}

/// Parameters for [`AiWayfind::weight_checkpoints`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WeightStep {
    pub node: u32,
    pub prev: u32,
    pub mode: u32,
    pub flags: u32,
}

/// Parameters for [`AiWayfind::find_way_forward_v3`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ForwardV3Query {
    pub pos: Vec3,
    pub to: Vec3,
    pub target_loc: AiHumanLoc,
    pub min_dist: f32,
    pub mode: u32,
    pub blocked: bool,
}

/// External world queries required by [`AiWayfind`].
pub trait WayfindWorld {
    fn game_time(&self) -> u32;
    /// Vertical/visibility collision ray test (`gifCollision.TestLineV`). Returns true on hit.
    fn test_line_v(&self, from: Vec3, dir: Vec3, flags: u32, flags2: u32) -> bool;
    /// Horizontal/general collision ray test (`gifCollision.TestLineH`). Returns true on hit.
    fn test_line_h(&self, from: Vec3, dir: Vec3, flags: u32, flags2: u32) -> bool;
    /// Random scalar in `[0.0, 1.0)` (`rnd()`).
    fn next_rnd(&mut self) -> f32;
}

/// AI pathfinding engine (`ai_wayfind`, `jp_ai_main.h:344-446`).
#[derive(Clone, Debug, PartialEq)]
pub struct AiWayfind {
    pub from: Vec3,
    pub to: Vec3,
    pub dir: Vec3,
    pub found_pos: Vec3,
    pub min_dist: f32,
    pub unknown_34: i32,
    pub run_dist_sq: f32,
    pub forward_state: i32,
    pub target_node: i32,
    pub target_node2: i32,
    pub unknown_48: bool,
    pub path_nodes: Vec<u32>,
    pub blocked_cons: Option<Vec<BlockedCon>>,
    pub start_pos: Vec3,
    pub end_pos: Vec3,
    pub place_flags: u32,
    pub start_node: u32,
    pub end_node: i32,
}

impl Default for AiWayfind {
    fn default() -> Self {
        Self {
            from: Vec3::default(),
            to: Vec3::default(),
            dir: Vec3::default(),
            found_pos: Vec3::default(),
            min_dist: 0.0,
            unknown_34: 0,
            run_dist_sq: 0.0,
            forward_state: 0,
            target_node: -1,
            target_node2: -1,
            unknown_48: false,
            path_nodes: Vec::new(),
            blocked_cons: None,
            start_pos: Vec3::default(),
            end_pos: Vec3::default(),
            place_flags: 0,
            start_node: WAYFIND_NODE_NONE,
            end_node: -1,
        }
    }
}

impl AiWayfind {
    /// Creates a new `AiWayfind` with default state.
    pub fn new() -> Self {
        Self::default()
    }

    /// `ai_wayfind::GetPathNode(C_web_node*, C_web_node*, C_web_node*, ai_path_node*)`
    /// (RVA `0xf9300`, VA `0x004f9300`, `jp_ai_checkpoints.cpp:219-251`).
    pub fn get_path_node_nodes(
        &self,
        prev: Option<&WebNode>,
        node: &WebNode,
        next: Option<&WebNode>,
        pnode: &mut AiPathNode,
    ) {
        let is_first = prev.is_none();
        let is_last = next.is_none();
        let node_w = node.width_meters();
        if is_first {
            let next_pos = next.map_or(node.pos, |n| n.pos);
            pnode.dir = (next_pos - node.pos).normalized();
            let side = pnode.dir.cross(WORLD_UP) * node_w;
            pnode.pos = node.pos;
            pnode.left = pnode.pos + side;
            pnode.right = pnode.pos - side;
            pnode.width = node_w;
            pnode.node_type = AIPATHNODE_STRAIGHT;
            return;
        }
        if is_last {
            let prev_pos = prev.map_or(node.pos, |n| n.pos);
            pnode.dir = (node.pos - prev_pos).normalized();
            let side = pnode.dir.cross(WORLD_UP) * node_w;
            pnode.pos = node.pos;
            pnode.left = pnode.pos + side;
            pnode.right = pnode.pos - side;
            pnode.width = node_w;
            pnode.node_type = AIPATHNODE_STRAIGHT;
            return;
        }
        if let (Some(p), Some(n)) = (prev, next) {
            pnode.width = node_w;
            self.get_lr(
                p.pos,
                node.pos,
                n.pos,
                pnode,
                SegmentWidths {
                    w1: p.width_meters(),
                    w2: node_w,
                    w3: n.width_meters(),
                },
            );
        }
    }

    /// `ai_wayfind::GetPathNode(C_web_node*, const S_vector&, const S_vector&, ai_path_node*)`
    /// (RVA `0xf9950`, VA `0x004f9950`, `jp_ai_checkpoints.cpp:255-266`).
    pub fn get_path_node_dir(&self, node: &WebNode, a: Vec3, b: Vec3, pnode: &mut AiPathNode) {
        let node_w = node.width_meters();
        pnode.pos = a;
        pnode.dir = b.normalized();
        let side = pnode.dir.cross(WORLD_UP) * node_w;
        pnode.left = node.pos + side;
        pnode.right = node.pos - side;
        pnode.width = node_w;
        pnode.node_type = AIPATHNODE_STRAIGHT;
    }

    /// `ai_wayfind::GetOptimalPath` (RVA `0xf9be0`, VA `0x004f9be0`, `jp_ai_checkpoints.cpp:272-534`).
    ///
    /// Converts `self.path_nodes` into an [`AiPath`], handling off-web start/end adjustments.
    /// Returns `None` if `self.path_nodes` is empty or contains invalid node indices.
    pub fn get_optimal_path(&mut self, web: &WebPath) -> Option<AiPath> {
        let mut begin_ok = false;
        let mut end_miss = false;
        let mut end_ok = false;
        let mut has_nearest = false;
        let mut nearest = Vec3::default();
        let mut path = AiPath::default();

        let mut count = self.path_nodes.len();
        if count > 1 {
            if (self.place_flags & WAYFIND_START_OFF_WEB) != 0 {
                let n0_idx = self.path_nodes[0] as usize;
                let n1_idx = self.path_nodes[1] as usize;
                if n0_idx >= web.nodes.len() || n1_idx >= web.nodes.len() {
                    return None;
                }
                let n0 = &web.nodes[n0_idx];
                let n1 = &web.nodes[n1_idx];
                if is_in_connection_3d(
                    n0.pos,
                    n1.pos,
                    self.start_pos,
                    n0.width_meters(),
                    n1.width_meters(),
                ) {
                    begin_ok = true;
                } else {
                    let mut matched_conn_node: Option<u32> = None;
                    let mut last_neighbor_idx = n1_idx;
                    for conn in &n0.conns {
                        let c_idx = conn.node as usize;
                        if c_idx >= web.nodes.len() {
                            continue;
                        }
                        last_neighbor_idx = c_idx;
                        let cn = &web.nodes[c_idx];
                        if is_in_connection_3d(
                            cn.pos,
                            n0.pos,
                            self.start_pos,
                            cn.width_meters(),
                            n0.width_meters(),
                        ) {
                            matched_conn_node = Some(conn.node as u32);
                            break;
                        }
                    }
                    if let Some(t) = matched_conn_node {
                        let n2 = &web.nodes[self.path_nodes[1] as usize];
                        let nm = &web.nodes[t as usize];
                        let p1 = n2.pos;
                        let p0 = n0.pos;
                        let pm = nm.pos;
                        let l1 = (p0 - p1).magnitude();
                        let l2 = (pm - p0).magnitude();
                        if are_overlaped(p1, p0, pm, n2.width_meters(), nm.width_meters(), l1, l2) {
                            begin_ok = true;
                        } else if self.path_nodes.len() < MAX_PATH_NODES {
                            self.path_nodes.insert(0, t);
                            count += 1;
                            begin_ok = true;
                        }
                    } else {
                        let nb = &web.nodes[last_neighbor_idx];
                        let d1 = (nb.pos - n0.pos).normalized();
                        let d2 = (self.start_pos - n0.pos).normalized();
                        if d1.dot(d2) > 0.0 {
                            nearest = self.compute_nearest_point(
                                n0.pos,
                                nb.pos,
                                self.start_pos,
                                n0.width_meters(),
                                nb.width_meters(),
                            );
                            has_nearest = true;
                        }
                    }
                }
            } else {
                begin_ok = true;
            }

            if (self.place_flags & WAYFIND_END_OFF_WEB) != 0 {
                let n1_idx = self.path_nodes[count - 2] as usize;
                let n0_idx = self.path_nodes[count - 1] as usize;
                if n0_idx >= web.nodes.len() || n1_idx >= web.nodes.len() {
                    return None;
                }
                let n1 = &web.nodes[n1_idx];
                let n0 = &web.nodes[n0_idx];
                if is_in_connection_3d(
                    n1.pos,
                    n0.pos,
                    self.end_pos,
                    n1.width_meters(),
                    n0.width_meters(),
                ) {
                    end_ok = true;
                } else {
                    let mut found_node: Option<u32> = None;
                    for conn in &n0.conns {
                        let c_idx = conn.node as usize;
                        if c_idx >= web.nodes.len() {
                            continue;
                        }
                        let cn = &web.nodes[c_idx];
                        if is_in_connection_3d(
                            n0.pos,
                            cn.pos,
                            self.end_pos,
                            n0.width_meters(),
                            cn.width_meters(),
                        ) {
                            found_node = Some(conn.node as u32);
                            break;
                        }
                    }
                    if let Some(next_id) = found_node {
                        if self.path_nodes.len() < MAX_PATH_NODES {
                            self.path_nodes.push(next_id);
                        }
                        end_ok = true;
                    } else {
                        end_miss = true;
                    }
                }
            } else {
                end_ok = true;
            }

            let total = self.path_nodes.len();
            for i in 0..total {
                let cur_id = self.path_nodes[i];
                let cur = web.nodes.get(cur_id as usize)?;
                let prev = if i == 0 {
                    None
                } else {
                    web.nodes.get(self.path_nodes[i - 1] as usize)
                };
                let next = if i + 1 == total {
                    None
                } else {
                    web.nodes.get(self.path_nodes[i + 1] as usize)
                };
                let mut pn = AiPathNode::default();
                self.get_path_node_nodes(prev, cur, next, &mut pn);
                // Store the web node index in `web_node` while keeping `node_type` set by
                // `get_path_node_nodes`/`get_lr` (required by `ai_path::GetNextNormalWaypoint`).
                pn.web_node = cur_id as i32;
                path.nodes.push(pn);
            }

            if end_miss {
                let last_pos = path.nodes.last().map_or(Vec3::default(), |n| n.pos);
                let d = (self.end_pos - last_pos).normalized();
                path.nodes.push(AiPathNode {
                    right: self.end_pos,
                    left: self.end_pos,
                    dir: d,
                    pos: self.end_pos,
                    width: 0.5,
                    web_node: -1,
                    node_type: AIPATHNODE_STRAIGHT,
                });
            }

            path.node_index = if begin_ok { 0 } else { -1 };
            if end_ok {
                if let Some(last) = path.nodes.last_mut() {
                    last.pos = self.end_pos;
                }
            }
            if has_nearest {
                if let Some(first) = path.nodes.first_mut() {
                    first.pos = nearest;
                }
            }
            return Some(path);
        }

        if count == 1 {
            if (self.place_flags & WAYFIND_START_OFF_WEB) != 0 {
                let n_idx = self.path_nodes[0] as usize;
                let n = web.nodes.get(n_idx)?;
                for conn in &n.conns {
                    let m_idx = conn.node as usize;
                    if let Some(m) = web.nodes.get(m_idx) {
                        if is_in_connection_3d(
                            m.pos,
                            n.pos,
                            self.start_pos,
                            m.width_meters(),
                            n.width_meters(),
                        ) {
                            self.path_nodes.insert(0, conn.node as u32);
                            begin_ok = true;
                            break;
                        }
                    }
                }
            }
            if (self.place_flags & WAYFIND_END_OFF_WEB) != 0 {
                let idx = if self.path_nodes.len() > 1 { 1 } else { 0 };
                let n = web.nodes.get(self.path_nodes[idx] as usize)?;
                let mut found_node: Option<u32> = None;
                for conn in &n.conns {
                    if let Some(m) = web.nodes.get(conn.node as usize) {
                        if is_in_connection_3d(
                            n.pos,
                            m.pos,
                            self.end_pos,
                            n.width_meters(),
                            m.width_meters(),
                        ) {
                            found_node = Some(conn.node as u32);
                            break;
                        }
                    }
                }
                if let Some(node_id) = found_node {
                    if self.path_nodes[0] != node_id {
                        self.path_nodes.push(node_id);
                    }
                    end_ok = true;
                } else {
                    end_miss = true;
                }
            } else {
                end_ok = true;
            }

            if self.path_nodes.len() > 1 {
                let total = self.path_nodes.len();
                for i in 0..total {
                    let cur_id = self.path_nodes[i];
                    let cur = web.nodes.get(cur_id as usize)?;
                    let prev = if i == 0 {
                        None
                    } else {
                        web.nodes.get(self.path_nodes[i - 1] as usize)
                    };
                    let next = if i + 1 == total {
                        None
                    } else {
                        web.nodes.get(self.path_nodes[i + 1] as usize)
                    };
                    let mut pn = AiPathNode::default();
                    self.get_path_node_nodes(prev, cur, next, &mut pn);
                    pn.web_node = cur_id as i32;
                    path.nodes.push(pn);
                }
            }

            if end_ok {
                let n0_id = self.path_nodes[0];
                let n0 = web.nodes.get(n0_id as usize)?;
                let mut pn = AiPathNode::default();
                self.get_path_node_dir(n0, n0.pos, Vec3::new(1.0, 0.0, 0.0), &mut pn);
                pn.web_node = n0_id as i32;
                path.nodes.push(pn);
            }

            if end_miss {
                let d = if let Some(last) = path.nodes.last() {
                    (self.end_pos - last.pos).normalized()
                } else {
                    Vec3::new(1.0, 0.0, 0.0)
                };
                path.nodes.push(AiPathNode {
                    right: self.end_pos,
                    left: self.end_pos,
                    dir: d,
                    pos: self.end_pos,
                    width: 0.5,
                    web_node: -1,
                    node_type: AIPATHNODE_STRAIGHT,
                });
            }

            path.node_index = if begin_ok { 0 } else { -1 };
            if end_ok {
                if let Some(last) = path.nodes.last_mut() {
                    last.pos = self.end_pos;
                }
            }
            return Some(path);
        }

        None
    }

    /// `ai_wayfind::FindStartCheckpoint` (RVA `0xfb220`, VA `0x004fb220`, `jp_ai_checkpoints.cpp:543-615`).
    pub fn find_start_checkpoint(
        &mut self,
        pos: Vec3,
        mode: u32,
        use_blocked: bool,
        web: &mut WebPath,
        world: &dyn WayfindWorld,
    ) {
        let mut marked: Vec<u32> = Vec::new();
        let mut tries = 0u32;
        let mut blocked = true;
        self.start_pos = pos;
        self.start_node = WAYFIND_NODE_NONE;

        if use_blocked {
            let now = world.game_time();
            if let Some(cons) = self.blocked_cons.as_mut() {
                let mut i = cons.len();
                while i > 0 {
                    i -= 1;
                    if cons[i].time < now {
                        cons.remove(i);
                    } else {
                        let bn = cons[i].blocked_node;
                        if let Some(node) = web.nodes.get_mut(bn as usize) {
                            node.flags |= WEBF_BLOCKED;
                            marked.push(bn);
                        }
                    }
                }
            }
        }

        let p = Vec3::new(pos.x, pos.y + 0.5, pos.z);
        while blocked && tries < CHECKPOINT_TRIES {
            let near = web.get_near_node(pos, -1.0, mode as u16);
            if near < 0 {
                self.start_node = WAYFIND_NODE_NONE;
                for m in marked {
                    if let Some(node) = web.nodes.get_mut(m as usize) {
                        node.flags &= !WEBF_BLOCKED;
                    }
                }
                return;
            }
            self.start_node = near as u32;
            let a = web.nodes[near as usize].pos;
            let mut to = a - p;
            to.y += 0.2;
            if !world.test_line_v(p, to, COLF_ALL, 0) {
                blocked = false;
            } else {
                web.nodes[near as usize].flags |= WEBF_BLOCKED;
                marked.push(self.start_node);
                tries += 1;
            }
        }

        if blocked {
            for m in marked {
                if let Some(node) = web.nodes.get_mut(m as usize) {
                    node.flags &= !WEBF_BLOCKED;
                }
            }
            self.start_node = WAYFIND_NODE_NONE;
            return;
        }

        let node_idx = self.start_node as usize;
        if let Some(node) = web.nodes.get(node_idx) {
            let e = pos - node.pos;
            let w = node.width_cm() as f32;
            if e.square() > w * w * 0.0001 {
                let mut matched = false;
                for conn in &node.conns {
                    let cn = conn.node as u32;
                    if let Some(other) = web.nodes.get(cn as usize) {
                        if (mode & other.flags as u32) != 0 {
                            let f = pos - other.pos;
                            let ow = other.width_cm() as f32;
                            if f.square() < ow * ow * 0.0001 {
                                self.start_node = cn;
                                matched = true;
                                break;
                            }
                        }
                    }
                }
                if !matched {
                    self.place_flags |= WAYFIND_START_OFF_WEB;
                }
            }
        }

        for m in marked {
            if let Some(node) = web.nodes.get_mut(m as usize) {
                node.flags &= !WEBF_BLOCKED;
            }
        }
    }

    /// `ai_wayfind::FindEndCheckpoint` (RVA `0xfb6e0`, VA `0x004fb6e0`, `jp_ai_checkpoints.cpp:621-672`).
    pub fn find_end_checkpoint(
        &mut self,
        pos: Vec3,
        mode: u32,
        _use_blocked: bool,
        web: &mut WebPath,
        world: &dyn WayfindWorld,
    ) {
        let mut marked: Vec<u32> = Vec::new();
        let mut tries = 0u32;
        let mut blocked = true;
        self.end_pos = pos;
        self.end_node = -1;

        let p = Vec3::new(pos.x, pos.y + 0.5, pos.z);
        while blocked && tries < CHECKPOINT_TRIES {
            let near = web.get_near_node(pos, -1.0, mode as u16);
            if near < 0 {
                self.end_node = -1;
                for m in marked {
                    if let Some(node) = web.nodes.get_mut(m as usize) {
                        node.flags &= !WEBF_BLOCKED;
                    }
                }
                return;
            }
            self.end_node = near;
            let a = web.nodes[near as usize].pos;
            let mut to = a - pos;
            to.y += 0.2;
            if !world.test_line_v(p, to, COLF_ALL, 0) {
                blocked = false;
            } else {
                web.nodes[near as usize].flags |= WEBF_BLOCKED;
                marked.push(near as u32);
                tries += 1;
            }
        }

        for m in marked {
            if let Some(node) = web.nodes.get_mut(m as usize) {
                node.flags &= !WEBF_BLOCKED;
            }
        }

        if blocked {
            self.end_node = -1;
            return;
        }

        let node_idx = self.end_node as usize;
        if let Some(node) = web.nodes.get(node_idx) {
            let e = pos - node.pos;
            let w = node.width_cm() as f32;
            if e.square() > w * w * 0.0001 {
                let mut matched = false;
                for conn in &node.conns {
                    let cn = conn.node as u32;
                    if let Some(other) = web.nodes.get(cn as usize) {
                        if (mode & other.flags as u32) != 0 {
                            let f = pos - other.pos;
                            let ow = other.width_cm() as f32;
                            if f.square() < ow * ow * 0.0001 {
                                self.end_node = cn as i32;
                                matched = true;
                                break;
                            }
                        }
                    }
                }
                if !matched {
                    self.place_flags |= WAYFIND_END_OFF_WEB;
                }
            }
        }
    }

    /// `ai_wayfind::GetPosition` (RVA `0xfbae0`, VA `0x004fbae0`, `jp_ai_checkpoints.cpp:675-681`).
    ///
    /// Finds the nearest accessible web node at `pos`, returning `(node, place_flags)`.
    pub fn get_position(
        &mut self,
        pos: Vec3,
        mode: u32,
        web: &mut WebPath,
        world: &dyn WayfindWorld,
    ) -> (u32, u32) {
        self.place_flags = 0;
        self.find_start_checkpoint(pos, mode, false, web, world);
        (self.start_node, self.place_flags)
    }

    /// Marks active blocked connections on `web` and prunes expired entries.
    fn apply_blocked_conns(&mut self, web: &mut WebPath, now: u32) {
        if let Some(cons) = self.blocked_cons.as_mut() {
            let mut i = cons.len();
            while i > 0 {
                i -= 1;
                if cons[i].time < now {
                    cons.remove(i);
                } else if cons[i].conn != BLOCKED_CON_NODE {
                    let n_idx = cons[i].node as usize;
                    let c_idx = cons[i].conn as usize;
                    if let Some(node) = web.nodes.get_mut(n_idx) {
                        if let Some(conn) = node.conns.get_mut(c_idx) {
                            conn.flags |= WEBF_BLOCKED;
                        }
                    }
                }
            }
        }
    }

    /// Clears `WEBF_BLOCKED` on connections marked by `apply_blocked_conns`.
    fn restore_blocked_conns(&self, web: &mut WebPath) {
        if let Some(cons) = self.blocked_cons.as_ref() {
            for bc in cons.iter().rev() {
                if bc.conn != BLOCKED_CON_NODE {
                    let n_idx = bc.node as usize;
                    let c_idx = bc.conn as usize;
                    if let Some(node) = web.nodes.get_mut(n_idx) {
                        if let Some(conn) = node.conns.get_mut(c_idx) {
                            conn.flags &= !WEBF_BLOCKED;
                        }
                    }
                }
            }
        }
    }

    /// `ai_wayfind::FindWaySHORTEST` (RVA `0xfbb20`, VA `0x004fbb20`, `jp_ai_checkpoints.cpp:688-718`).
    pub fn find_way_shortest(
        &mut self,
        from: Vec3,
        to: Vec3,
        opts: WayfindOptions,
        web: &mut WebPath,
        world: &dyn WayfindWorld,
    ) -> bool {
        self.path_nodes.clear();
        self.place_flags = 0;
        self.find_start_checkpoint(from, opts.mode, opts.use_blocked, web, world);
        self.find_end_checkpoint(to, opts.mode, opts.use_blocked, web, world);
        if self.start_node == WAYFIND_NODE_NONE || self.end_node < 0 {
            return false;
        }
        if opts.use_blocked {
            self.apply_blocked_conns(web, world.game_time());
        }
        let found = web.find_path(
            self.start_node,
            self.end_node as u32,
            &mut self.path_nodes,
            opts.mode as u16,
        );
        if !found {
            self.path_nodes.clear();
        }
        if opts.use_blocked {
            self.restore_blocked_conns(web);
        }
        found
    }

    /// `ai_wayfind::FindWayCORNERNEAR` (RVA `0xfbd50`, VA `0x004fbd50`, `jp_ai_checkpoints.cpp:723-801`).
    ///
    /// Finds the first corner along the approach from `pos` toward `target` that hides from
    /// `target`, computes a path to it using `fxForwardShortest`, and returns its hide info.
    pub fn find_way_corner_near(
        &mut self,
        pos: Vec3,
        target: Vec3,
        opts: WayfindOptions,
        web: &mut WebPath,
        clusters: &CheckSegClusters,
        world: &dyn WayfindWorld,
    ) -> Option<AiCornerHideInfo> {
        let to_pos = pos - target;
        let dist = to_pos.magnitude();
        if dist <= MRG_ZERO || !dist.is_finite() {
            return None;
        }
        let dir = to_pos * (1.0 / dist);

        for seg in &clusters.segments {
            for special in &seg.specials {
                let CheckSegSpecial::Corner(corner) = special else {
                    continue;
                };
                if (corner.pos.y - target.y).abs() >= 1.5 {
                    continue;
                }
                let to_corner = corner.pos - target;
                let corner_dist = to_corner.magnitude();
                if corner_dist <= MRG_ZERO || corner_dist > dist {
                    continue;
                }
                let corner_dir = to_corner * (1.0 / corner_dist);
                if dir.dot(corner_dir) <= 0.0 {
                    continue;
                }
                let Some(hide) = self.has_corner_vis_hide(corner, target, false, dist, world)
                else {
                    continue;
                };

                self.place_flags = 0;
                self.find_start_checkpoint(pos, opts.mode, opts.use_blocked, web, world);
                self.find_end_checkpoint(hide.pos, opts.mode, opts.use_blocked, web, world);
                if self.start_node != WAYFIND_NODE_NONE && self.end_node >= 0 {
                    self.run_dist_sq = 0.0;
                    self.to = target;
                    if opts.use_blocked {
                        self.apply_blocked_conns(web, world.game_time());
                    }
                    let mut run_dist_sq = self.run_dist_sq;
                    let goal_target = self.to;
                    let nodes_ref = &web.nodes;
                    let mut out_path = Vec::new();
                    let found = web.find_path_comp_func_to(
                        self.start_node,
                        self.end_node as u32,
                        &mut out_path,
                        opts.mode as u16,
                        |from_i, to_i, conn_i| {
                            // Mirrors `fxForwardShortest` (`jp_ai_checkpoints.cpp:84-97`).
                            let a = &nodes_ref[from_i as usize];
                            let b = &nodes_ref[to_i as usize];
                            let d_sq = (b.pos - goal_target).square();
                            let mut mult = 1.0_f32;
                            if d_sq > run_dist_sq {
                                mult += (d_sq - run_dist_sq) * 0.5;
                            }
                            run_dist_sq = d_sq;
                            let cost = a.conns[conn_i as usize].distance;
                            mult * cost
                        },
                    );
                    self.run_dist_sq = run_dist_sq;
                    self.path_nodes = if found { out_path } else { Vec::new() };
                    if opts.use_blocked {
                        self.restore_blocked_conns(web);
                    }
                    if found {
                        return Some(AiCornerHideInfo {
                            pos: hide.pos,
                            dir: hide.dir,
                            corner_id: Some(corner.id),
                            side: hide.side,
                            distance: corner_dist,
                        });
                    }
                    return None;
                }
            }
        }
        None
    }

    /// `ai_wayfind::FindWayRUNAWAY_V1` (RVA `0xfc260`, VA `0x004fc260`, `jp_ai_checkpoints.cpp:806-842`).
    pub fn find_way_runaway_v1(
        &mut self,
        danger: Vec3,
        pos: Vec3,
        dist: f32,
        opts: WayfindOptions,
        web: &mut WebPath,
        world: &dyn WayfindWorld,
    ) -> bool {
        self.path_nodes.clear();
        self.place_flags = 0;
        self.find_start_checkpoint(pos, opts.mode, opts.use_blocked, web, world);
        if self.start_node == WAYFIND_NODE_NONE {
            return false;
        }
        self.end_node = 0;
        if opts.use_blocked {
            self.apply_blocked_conns(web, world.game_time());
        }
        self.from = danger;
        self.dir = (pos - danger).normalized();
        let clean_dist = sanitize_finite(dist);
        self.run_dist_sq = (clean_dist * clean_dist).min(400.0);

        let from_danger = self.from;
        let run_dir = self.dir;
        let run_dist_sq = self.run_dist_sq;
        let mut found_pos = self.found_pos;
        let nodes_ref = &web.nodes;
        let mut out_path = Vec::new();
        let found = web.find_path_comp_func_end(
            self.start_node,
            &mut out_path,
            opts.mode as u16,
            |node_i| {
                // Mirrors `fxRunawayEndFuncV1` (`jp_ai_checkpoints.cpp:100-110`).
                let n = &nodes_ref[node_i as usize];
                if (n.pos - from_danger).square() > run_dist_sq {
                    found_pos = n.pos;
                    1
                } else {
                    0
                }
            },
            |from_i, to_i, conn_i| {
                // Mirrors `fxRunawayFuncV1` (`jp_ai_checkpoints.cpp:113-125`).
                let a = &nodes_ref[from_i as usize];
                let b = &nodes_ref[to_i as usize];
                let cost = sanitize_finite(a.conns[conn_i as usize].distance);
                let mut step_dir = b.pos - a.pos;
                if cost > MRG_ZERO {
                    step_dir = step_dir * (1.0 / cost);
                }
                step_dir = step_dir.normalized();
                let t = 2.0 - step_dir.dot(run_dir);
                cost * t * t
            },
        );
        self.found_pos = found_pos;
        self.path_nodes = if found { out_path } else { Vec::new() };
        if opts.use_blocked {
            self.restore_blocked_conns(web);
        }
        self.end_pos = self.found_pos;
        found
    }

    /// Evaluates `fxForward2FuncV1` (`jp_ai_checkpoints.cpp:146-195`).
    #[allow(clippy::too_many_arguments)]
    fn eval_forward2_cost(
        nodes: &[WebNode],
        from_i: u16,
        to_i: u16,
        conn_i: u8,
        goal_to: Vec3,
        goal_dir: Vec3,
        min_dist: f32,
        target_node: i32,
        target_node2: i32,
        forward_state: &mut i32,
        found_pos: &mut Vec3,
    ) -> f32 {
        let a = &nodes[from_i as usize];
        let b = &nodes[to_i as usize];
        let d = b.pos - goal_to;
        let sq = d.square();
        let to_id = to_i as i32;
        let from_id = from_i as i32;
        let conn_dist = sanitize_finite(a.conns[conn_i as usize].distance);

        let result =
            if to_id == target_node2 && target_node != target_node2 && from_id != target_node {
                *forward_state = 2;
                (b.pos - goal_to).magnitude() + conn_dist - sq.max(0.0).sqrt()
            } else if to_id == target_node || to_id == target_node2 {
                *forward_state = 2;
                (a.pos - goal_to).magnitude() - sq.max(0.0).sqrt()
            } else {
                let pa = a.pos;
                let diff = pa - goal_to;
                *forward_state = 0;
                if diff.square() < sq {
                    *found_pos = a.pos;
                    *forward_state = 1;
                    return 666_666.0;
                }
                if sq < min_dist {
                    *forward_state = 2;
                    return conn_dist;
                }
                let pb = b.pos;
                let mut step = pb - pa;
                if conn_dist > MRG_ZERO {
                    step = step * (1.0 / conn_dist);
                }
                let t = 2.0 - step.dot(goal_dir);
                return conn_dist * (t * t);
            };
        result.max(0.0)
    }

    /// Evaluates `fxForward2EndFuncV1` (`jp_ai_checkpoints.cpp:128-140`).
    #[inline]
    fn eval_forward2_end(forward_state: i32) -> i32 {
        match forward_state {
            0 => 0,
            1 => 3,
            2 => 1,
            _ => 0,
        }
    }

    /// `ai_wayfind::FindWayFORWARD_V2` (RVA `0xfc640`, VA `0x004fc640`, `jp_ai_checkpoints.cpp:848-897`).
    pub fn find_way_forward_v2(
        &mut self,
        pos: Vec3,
        to: Vec3,
        min_dist: f32,
        opts: WayfindOptions,
        web: &mut WebPath,
        world: &dyn WayfindWorld,
    ) -> bool {
        self.path_nodes.clear();
        self.place_flags = 0;
        self.find_start_checkpoint(pos, opts.mode, opts.use_blocked, web, world);
        if self.start_node == WAYFIND_NODE_NONE {
            return false;
        }
        self.end_node = 0;
        if opts.use_blocked {
            self.apply_blocked_conns(web, world.game_time());
        }
        self.from = pos;
        self.to = to;
        self.dir = (to - pos).normalized();
        self.target_node = -1;
        self.target_node2 = -1;
        self.min_dist = sanitize_finite(min_dist);
        self.unknown_48 = false;

        let goal_to = self.to;
        let goal_dir = self.dir;
        let min_d = self.min_dist;
        let tn1 = self.target_node;
        let tn2 = self.target_node2;
        let forward_state = std::cell::Cell::new(self.forward_state);
        let mut found_pos = self.found_pos;
        let nodes_ref = &web.nodes;
        let mut out_path = Vec::new();
        let found = web.find_path_comp_func_end(
            self.start_node,
            &mut out_path,
            opts.mode as u16,
            |_node_i| Self::eval_forward2_end(forward_state.get()),
            |from_i, to_i, conn_i| {
                let mut fs = forward_state.get();
                let cost = Self::eval_forward2_cost(
                    nodes_ref,
                    from_i,
                    to_i,
                    conn_i,
                    goal_to,
                    goal_dir,
                    min_d,
                    tn1,
                    tn2,
                    &mut fs,
                    &mut found_pos,
                );
                forward_state.set(fs);
                cost
            },
        );
        self.forward_state = forward_state.get();
        self.found_pos = found_pos;
        self.path_nodes = if found { out_path } else { Vec::new() };
        if opts.use_blocked {
            self.restore_blocked_conns(web);
        }
        if let Some(&last_id) = self.path_nodes.last() {
            if let Some(node) = web.nodes.get(last_id as usize) {
                let d = node.pos - to;
                let w = node.width_cm() as f32;
                if d.square() < w * w * 0.0001 {
                    self.end_pos = to;
                    return found;
                }
                self.end_pos = node.pos;
            }
        }
        found
    }

    /// `ai_wayfind::FindWayFORWARD_V3` (RVA `0xfcaf0`, VA `0x004fcaf0`, `jp_ai_checkpoints.cpp:903-957`).
    pub fn find_way_forward_v3(
        &mut self,
        query: ForwardV3Query,
        web: &mut WebPath,
        world: &dyn WayfindWorld,
    ) -> bool {
        self.path_nodes.clear();
        self.place_flags = 0;
        self.find_start_checkpoint(query.pos, query.mode, query.blocked, web, world);
        if self.start_node == WAYFIND_NODE_NONE {
            return false;
        }
        self.end_node = 0;
        if query.blocked {
            self.apply_blocked_conns(web, world.game_time());
        }

        let target_node_pos = web
            .nodes
            .get(query.target_loc.node as usize)
            .map_or(query.to, |n| n.pos);
        let mut d2 = (target_node_pos - query.to).square();
        let clean_min = sanitize_finite(query.min_dist);
        if !d2.is_finite() || d2 < clean_min {
            d2 = clean_min;
        }

        self.from = query.pos;
        self.to = query.to;
        self.dir = (query.to - query.pos).normalized();
        self.min_dist = d2;
        self.unknown_48 = false;
        self.target_node = query.target_loc.node as i32;
        self.target_node2 = query.target_loc.get_conn_node() as i32;

        let found = if self.start_node as i32 != self.target_node
            && self.start_node as i32 != self.target_node2
        {
            let goal_to = self.to;
            let goal_dir = self.dir;
            let min_d = self.min_dist;
            let tn1 = self.target_node;
            let tn2 = self.target_node2;
            let forward_state = std::cell::Cell::new(self.forward_state);
            let mut found_pos = self.found_pos;
            let nodes_ref = &web.nodes;
            let mut out_path = Vec::new();
            let ok = web.find_path_comp_func_jipo(
                self.start_node,
                &mut out_path,
                |_node_i| Self::eval_forward2_end(forward_state.get()),
                |from_i, to_i, conn_i| {
                    let mut fs = forward_state.get();
                    let cost = Self::eval_forward2_cost(
                        nodes_ref,
                        from_i,
                        to_i,
                        conn_i,
                        goal_to,
                        goal_dir,
                        min_d,
                        tn1,
                        tn2,
                        &mut fs,
                        &mut found_pos,
                    );
                    forward_state.set(fs);
                    cost
                },
            );
            self.forward_state = forward_state.get();
            self.found_pos = found_pos;
            self.path_nodes = if ok { out_path } else { Vec::new() };
            ok
        } else {
            self.path_nodes.push(self.start_node);
            true
        };

        if query.blocked {
            self.restore_blocked_conns(web);
        }

        if let Some(&last_id) = self.path_nodes.last() {
            if let Some(node) = web.nodes.get(last_id as usize) {
                let d = node.pos - query.to;
                let w = node.width_cm() as f32;
                if d.square() < w * w * 0.0001 {
                    self.place_flags |= WAYFIND_END_OFF_WEB;
                }
            }
        }
        self.end_pos = query.to;
        found
    }

    /// `ai_wayfind::FindWaySEARCH` (RVA `0xfcfd0`, VA `0x004fcfd0`, `jp_ai_checkpoints.cpp:962-1003`).
    pub fn find_way_search(
        &mut self,
        search: &mut AiCheckSearch,
        opts: WayfindOptions,
        flags: u32,
        web: &mut WebPath,
        world: &mut dyn WayfindWorld,
    ) -> bool {
        let mut segs: Vec<u32> = Vec::new();
        self.path_nodes.clear();
        self.place_flags = 0;
        self.find_start_checkpoint(search.pos, opts.mode, opts.use_blocked, web, world);
        if self.start_node == WAYFIND_NODE_NONE {
            return false;
        }
        let start_width = match web.nodes.get(self.start_node as usize) {
            Some(n) => n.width,
            None => return false,
        };
        let mut desc = AiCheckDesc::default();
        desc.unpack_ranges(start_width);
        search.max_dist_sq = sanitize_finite(search.max_dist_sq) * desc.range_scale;
        search.max_dist_sq *= search.max_dist_sq;

        self.weight_checkpoints(
            search,
            &mut segs,
            WeightStep {
                node: self.start_node,
                prev: self.start_node,
                mode: opts.mode,
                flags,
            },
            web,
            world,
        );
        segs.clear();

        self.end_node = search.best_node;
        if self.end_node < 0 || self.end_node as usize >= web.nodes.len() {
            return false;
        }
        self.end_pos = web.nodes[self.end_node as usize].pos;
        if opts.use_blocked {
            self.apply_blocked_conns(web, world.game_time());
        }
        let found = web.find_path(
            self.start_node,
            self.end_node as u32,
            &mut self.path_nodes,
            opts.mode as u16,
        );
        if !found {
            self.path_nodes.clear();
        }
        if opts.use_blocked {
            self.restore_blocked_conns(web);
        }
        found
    }

    /// `ai_wayfind::hasCornerVisHide` (RVA `0xfd330`, VA `0x004fd330`, `jp_ai_checkpoints.cpp:1009-1082`).
    pub fn has_corner_vis_hide(
        &self,
        corner: &AiSegCorner,
        target: Vec3,
        crouched: bool,
        range: f32,
        world: &dyn WayfindWorld,
    ) -> Option<CornerHideSample> {
        if !corner.pos.is_finite() || !target.is_finite() || !range.is_finite() {
            return None;
        }
        let d = target - corner.pos;
        let dist2 = d.square();
        if !dist2.is_finite() || dist2 > range * range || dist2 < 9.0 {
            return None;
        }
        let to_target = Vec2::new(d.x, d.z).normalized();
        let angle_limit = sanitize_finite(corner.angle) * 1.25;

        let (a, b, side) = if angle_to_2(corner.edges[0], to_target).abs() < angle_limit {
            if angle_to_2(corner.across, to_target).abs() < angle_limit {
                (corner.edges[1], corner.edges[0], 0u32)
            } else {
                return None;
            }
        } else if angle_to_2(corner.edges[1], to_target).abs() < angle_limit {
            let neg_across = Vec2::new(-corner.across.x, -corner.across.y);
            if angle_to_2(neg_across, to_target).abs() < angle_limit {
                (corner.edges[0], corner.edges[1], 1u32)
            } else {
                return None;
            }
        } else {
            return None;
        };

        if world.test_line_h(corner.pos, d, CORNER_COLL_FLAGS, 0) {
            return None;
        }

        let mut k = 1.0 - (b.y * to_target.y + b.x * to_target.x);
        let c = if crouched { 0.4 } else { 0.6 };
        let mut pos = Vec3::new(
            corner.pos.x + a.x * (k + c),
            corner.pos.y,
            corner.pos.z + a.y * (k + c),
        );
        if k < 0.1 {
            k = 0.1;
        }
        pos.x -= to_target.x * k;
        pos.z -= to_target.y * k;
        let dir = Vec3::new(-to_target.x, 0.0, -to_target.y);
        pos = pos + dir * 0.1;
        Some(CornerHideSample { pos, dir, side })
    }

    /// `ai_wayfind::FindCORNERNEAR` (RVA `0x103230`, VA `0x00503230`, `jp_ai_checkpoints.cpp:2665-2705`).
    pub fn find_corner_near(
        &self,
        pos: Vec3,
        target: Vec3,
        info: &mut AiCornerHideInfo,
        clusters: &CheckSegClusters,
        world: &dyn WayfindWorld,
    ) -> bool {
        info.corner_id = None;
        let mut best = 10.0_f32;
        for seg in &clusters.segments {
            for special in &seg.specials {
                let CheckSegSpecial::Corner(corner) = special else {
                    continue;
                };
                if (corner.pos.y - target.y).abs() >= 1.5 {
                    continue;
                }
                let dist = (corner.pos - pos).magnitude();
                if dist < best {
                    if let Some(hide) =
                        self.has_corner_vis_hide(corner, target, false, 1000.0, world)
                    {
                        best = dist;
                        info.corner_id = Some(corner.id);
                        info.pos = hide.pos;
                        info.dir = hide.dir;
                        info.side = hide.side;
                        info.distance = dist;
                    }
                }
            }
        }
        info.corner_id.is_some()
    }

    /// `ai_wayfind::WeightCheckpoints` (RVA `0x103450`, VA `0x00503450`, `jp_ai_checkpoints.cpp:2710-2796`).
    pub fn weight_checkpoints(
        &self,
        search: &mut AiCheckSearch,
        segs: &mut Vec<u32>,
        step: WeightStep,
        web: &WebPath,
        world: &mut dyn WayfindWorld,
    ) {
        self.weight_checkpoints_inner(search, segs, step, web, world, 0);
    }

    fn weight_checkpoints_inner(
        &self,
        search: &mut AiCheckSearch,
        segs: &mut Vec<u32>,
        step: WeightStep,
        web: &WebPath,
        world: &mut dyn WayfindWorld,
        depth: usize,
    ) {
        if depth >= MAX_RECURSION_DEPTH || segs.len() >= MAX_WEIGHT_VISITS {
            return;
        }
        if segs.contains(&step.node) {
            return;
        }
        segs.push(step.node);
        let Some(n) = web.nodes.get(step.node as usize) else {
            return;
        };
        if (step.mode & n.flags as u32) == 0 {
            return;
        }
        let dist_2 = (n.pos - search.pos).square();
        if (step.flags & 1) != 0 && dist_2 > search.max_dist_sq {
            return;
        }
        if (step.flags & 2) != 0 && (n.pos - search.center).square() > search.max_center_dist_sq {
            return;
        }
        let dir = (n.pos - search.pos).normalized();
        if (step.flags & 4) != 0 && search.best_node != -1 && dir.dot(search.dir) < 0.0 {
            return;
        }
        if step.node != step.prev {
            let mut desc = AiCheckDesc::default();
            desc.unpack_data(n.packed_desc);
            let a = match desc.unknown_4 {
                2 | 3 | 6 | 8 => 4.0_f32,
                1 => 3.0_f32,
                0 | 4 | 5 => 1.5_f32,
                7 => 1.0_f32,
                9 => 0.25_f32,
                _ => 0.0_f32,
            };
            let b = match desc.unknown_8 {
                1 | 2 | 3 | 8 => 4.0_f32,
                6 => 3.0_f32,
                0 | 9 => 1.0_f32,
                4 | 5 | 7 => 0.25_f32,
                _ => 0.0_f32,
            };
            let mut weight = a * b;
            if dist_2 < 100.0 {
                weight *= 0.25;
            }
            if weight > search.best_weight {
                let r = sanitize_finite(world.next_rnd()).clamp(0.0, 1.0);
                search.best_weight = weight * (1.0 + (r - 0.6));
                search.best_node = step.node as i32;
            }
        }
        for conn in &n.conns {
            let next_node = conn.node as u32;
            if next_node != step.prev {
                self.weight_checkpoints_inner(
                    search,
                    segs,
                    WeightStep {
                        node: next_node,
                        prev: step.node,
                        mode: step.mode,
                        flags: step.flags,
                    },
                    web,
                    world,
                    depth + 1,
                );
            }
        }
    }

    /// `ai_wayfind::Compute2DIntersection` (RVA `0x103960`, VA `0x00503960`, `jp_ai_checkpoints.cpp:2829-2838`).
    ///
    /// Computes the intersection of line `(p1, d1)` and line `(p2, d2)` in 2D. Returns `None`
    /// if the lines are parallel (`|cross| <= MRG_ZERO`) or inputs are non-finite.
    pub fn compute_2d_intersection(&self, p1: Vec2, p2: Vec2, d1: Vec2, d2: Vec2) -> Option<Vec2> {
        if !p1.is_finite() || !p2.is_finite() || !d1.is_finite() || !d2.is_finite() {
            return None;
        }
        let cross = d1.x * d2.y - d1.y * d2.x;
        if !cross.is_finite() || cross.abs() <= MRG_ZERO {
            return None;
        }
        let t = ((p1.y - p2.y) * d2.x - (p1.x - p2.x) * d2.y) / cross;
        if !t.is_finite() {
            return None;
        }
        let out = Vec2::new(p1.x + d1.x * t, p1.y + d1.y * t);
        if out.is_finite() {
            Some(out)
        } else {
            None
        }
    }

    /// `ai_wayfind::GetLR` (RVA `0x1039e0`, VA `0x005039e0`, `jp_ai_checkpoints.cpp:2843-2943`).
    ///
    /// Computes the left and right corridor edges, direction, type, and target position of the
    /// path waypoint at `b` between `a` and `c`.
    pub fn get_lr(&self, a: Vec3, b: Vec3, c: Vec3, pnode: &mut AiPathNode, widths: SegmentWidths) {
        let mut d1 = Vec2::new(b.x - a.x, b.z - a.z);
        let mut d2 = Vec2::new(c.x - b.x, c.z - b.z);
        let len1 = d1.magnitude();
        if len1 > MRG_ZERO {
            let r = 1.0 / len1;
            d1.x *= r;
            d1.y *= r;
        }
        let len2 = d2.magnitude();
        if len2 > MRG_ZERO {
            let r = 1.0 / len2;
            d2.x *= r;
            d2.y *= r;
        }
        let dot = d2.dot(d1);
        if dot <= 0.707 {
            if angle_to_2(d1, d2) < 0.0 {
                let p1 = Vec2::new(d1.y * widths.w1 + a.x, a.z - d1.x * widths.w1);
                let dir1 =
                    (Vec2::new(d1.y * widths.w2 + b.x, b.z - d1.x * widths.w2) - p1).normalized();
                let p2 = Vec2::new(d2.y * widths.w2 + b.x, b.z - d2.x * widths.w2);
                let dir2 =
                    (Vec2::new(d2.y * widths.w3 + c.x, c.z - d2.x * widths.w3) - p2).normalized();
                if let Some(cross) = self.compute_2d_intersection(p1, p2, dir1, dir2) {
                    pnode.node_type = AIPATHNODE_CORNER_LEFT;
                    pnode.dir = Vec3::new(d2.x + d1.x, 0.0, d2.y + d1.y).normalized();
                    pnode.right = Vec3::new(b.x - d1.y * widths.w2, b.y, b.z + d1.x * widths.w2);
                    pnode.left = Vec3::new(cross.x, b.y, cross.y);
                    let v = (pnode.left - pnode.right).normalized();
                    pnode.pos = pnode.left - v * 0.5;
                    return;
                }
            } else {
                let p1 = Vec2::new(a.x - d1.y * widths.w1, d1.x * widths.w1 + a.z);
                let dir1 =
                    (Vec2::new(b.x - d1.y * widths.w2, d1.x * widths.w2 + b.z) - p1).normalized();
                let p2 = Vec2::new(b.x - d2.y * widths.w2, d2.x * widths.w2 + b.z);
                let dir2 =
                    (Vec2::new(c.x - d2.y * widths.w3, d2.x * widths.w3 + c.z) - p2).normalized();
                if let Some(cross) = self.compute_2d_intersection(p1, p2, dir1, dir2) {
                    pnode.node_type = AIPATHNODE_CORNER_RIGHT;
                    pnode.dir = Vec3::new(d2.x + d1.x, 0.0, d2.y + d1.y).normalized();
                    pnode.left = Vec3::new(d1.y * widths.w2 + b.x, b.y, b.z - d1.x * widths.w2);
                    pnode.right = Vec3::new(cross.x, b.y, cross.y);
                    let v = (pnode.right - pnode.left).normalized();
                    pnode.pos = pnode.right - v * 0.5;
                    return;
                }
            }
        }

        pnode.node_type = AIPATHNODE_STRAIGHT;
        pnode.dir = Vec3::new(d2.x + d1.x, 0.0, d2.y + d1.y).normalized();
        let side = pnode.dir.cross(WORLD_UP) * widths.w2;
        pnode.left = b + side;
        pnode.right = b - side;
        pnode.pos = b + side * (1.2 - dot);
    }

    /// `ai_wayfind::ComputeNearestPoint` (RVA `0x1045a0`, VA `0x005045a0`, `jp_ai_checkpoints.cpp:2948-2987`).
    ///
    /// Returns the point along the corridor edge of segment `(from, to)` nearest to `pos` on
    /// `pos`'s side of the segment.
    pub fn compute_nearest_point(
        &self,
        from: Vec3,
        to: Vec3,
        pos: Vec3,
        width1: f32,
        width2: f32,
    ) -> Vec3 {
        let px = from.x;
        let pz = from.z;
        let mut d = Vec2::new(to.x - px, to.z - pz);
        let b = Vec2::new(pos.x, pos.z);
        let len = d.magnitude();
        if len <= MRG_ZERO || !len.is_finite() {
            return Vec3::new(px, 0.0, pz);
        }
        let r = 1.0 / len;
        d = d * r;
        let t = (b.x - px) * d.x + (b.y - pz) * d.y;
        let width =
            sanitize_finite(width1) + (sanitize_finite(width2) - sanitize_finite(width1)) * (t * r);
        let n = Vec2::new(px + t * d.x, pz + t * d.y);
        let ex = b.x - n.x;
        if ex != 0.0 && d.x != 0.0 {
            if (ex > 0.0 && d.y > 0.0) || (ex < 0.0 && d.y < 0.0) {
                Vec3::new(n.x + width * d.y, 0.0, n.y - width * d.x)
            } else {
                Vec3::new(n.x - width * d.y, 0.0, n.y + width * d.x)
            }
        } else {
            let ez = b.y - n.y;
            if (ez > 0.0 && d.x > 0.0) || (ez < 0.0 && d.x < 0.0) {
                Vec3::new(n.x - width * d.y, 0.0, n.y + width * d.x)
            } else {
                Vec3::new(n.x + width * d.y, 0.0, n.y - width * d.x)
            }
        }
    }

    /// `ai_wayfind::SetBlockedCons` (RVA `0x11af00`, VA `0x0051af00`, `jp_ai_main.h:407-410`).
    pub fn set_blocked_cons(&mut self, mut cons: Vec<BlockedCon>) {
        if cons.len() > MAX_BLOCKED_CONS {
            cons.truncate(MAX_BLOCKED_CONS);
        }
        self.blocked_cons = Some(cons);
    }

    /// `ai_wayfind::ClearBlockedCons` (RVA `0x11af10`, VA `0x0051af10`, `jp_ai_main.h:412-415`).
    pub fn clear_blocked_cons(&mut self) {
        self.blocked_cons = None;
    }

    /// `ai_wayfind::~ai_wayfind` (RVA `0x138880`, VA `0x00538880`, `jp_ai_main.h:510`).
    ///
    /// Releases `path_nodes` storage and detaches any active blocked-connection list.
    pub fn destructor(&mut self) {
        self.path_nodes.clear();
        self.path_nodes.shrink_to_fit();
        self.blocked_cons = None;
    }
}

// ===========================================================================
// Unit Tests
// ===========================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    // -- Mock SensorEnv -----------------------------------------------------

    #[derive(Default)]
    struct MockSensorEnv {
        time: u32,
        sight: f32,
        hearing: f32,
        script_flags: u32,
        actor_types: HashMap<ActorId, u32>,
        actor_positions: HashMap<ActorId, Vec3>,
        actor_dirs: HashMap<ActorId, Vec3>,
        actor_blobs: HashMap<ActorId, AiBlob>,
        events: Vec<(Option<ActorId>, Option<ActorId>, u32)>,
    }

    impl SensorEnv for MockSensorEnv {
        fn game_time(&self) -> u32 {
            self.time
        }
        fn owner_sight(&self, _owner: Option<ActorId>) -> f32 {
            self.sight
        }
        fn owner_hearing(&self, _owner: Option<ActorId>) -> f32 {
            self.hearing
        }
        fn owner_script_flags(&self, _owner: Option<ActorId>) -> u32 {
            self.script_flags
        }
        fn actor_type(&self, act: ActorId) -> u32 {
            *self.actor_types.get(&act).unwrap_or(&0)
        }
        fn actor_world_pos(&self, act: ActorId) -> Vec3 {
            *self.actor_positions.get(&act).unwrap_or(&Vec3::default())
        }
        fn actor_world_dir(&self, act: ActorId) -> Vec3 {
            *self
                .actor_dirs
                .get(&act)
                .unwrap_or(&Vec3::new(0.0, 0.0, 1.0))
        }
        fn actor_latest_blob(&self, act: ActorId) -> Option<AiBlob> {
            self.actor_blobs.get(&act).copied()
        }
        fn emit_owner_event(
            &mut self,
            owner: Option<ActorId>,
            act: Option<ActorId>,
            event_id: u32,
        ) {
            self.events.push((owner, act, event_id));
        }
    }

    // -- Mock WayfindWorld --------------------------------------------------

    struct MockWayfindWorld {
        time: u32,
        block_v: bool,
        block_h: bool,
        block_v_origins: Vec<Vec3>,
        rnd_val: f32,
    }

    impl Default for MockWayfindWorld {
        fn default() -> Self {
            Self {
                time: 1000,
                block_v: false,
                block_h: false,
                block_v_origins: Vec::new(),
                rnd_val: 0.6,
            }
        }
    }

    impl WayfindWorld for MockWayfindWorld {
        fn game_time(&self) -> u32 {
            self.time
        }
        fn test_line_v(&self, from: Vec3, dir: Vec3, _flags: u32, _flags2: u32) -> bool {
            if self.block_v {
                return true;
            }
            let target = from + dir;
            for blocked in &self.block_v_origins {
                let d = Vec3::new(target.x - blocked.x, 0.0, target.z - blocked.z);
                if d.square() < 0.25 {
                    return true;
                }
            }
            false
        }
        fn test_line_h(&self, _from: Vec3, _dir: Vec3, _flags: u32, _flags2: u32) -> bool {
            self.block_h
        }
        fn next_rnd(&mut self) -> f32 {
            self.rnd_val
        }
    }

    fn make_linear_web(n: usize, step: f32) -> WebPath {
        let mut web = WebPath::new();
        for i in 0..n {
            web.add_node(WebNode {
                pos: Vec3::new(i as f32 * step, 0.0, 0.0),
                flags: WEBF_PEDESTRIAN,
                id: i as u16,
                width: 150, // 1.5 m
                packed_desc: 0,
                conns: Vec::new(),
            });
        }
        for i in 0..n.saturating_sub(1) {
            web.connect_both(i as u16, (i + 1) as u16, WEBF_PEDESTRIAN);
        }
        web
    }

    fn make_corner(id: u32, pos: Vec3) -> AiSegCorner {
        let e0 = Vec2::new(1.0, 0.0);
        let e1 = Vec2::new(0.0, 1.0);
        let across = (e0 - e1).normalized();
        AiSegCorner {
            id,
            pos,
            edges: [e0, e1],
            across,
            radius: 2.0,
            angle: 1.0,
            flags: 0,
            use_time: 0,
            user: None,
        }
    }

    // -- ai_sensors tests ---------------------------------------------------

    #[test]
    fn sensors_init_destroy_and_visual_lifecycle() {
        let mut sensors = AiSensors::new();
        let mut env = MockSensorEnv {
            time: 5000,
            sight: 0.6,
            ..Default::default()
        };
        env.actor_types.insert(10, ACTOR_PLAYER);
        env.actor_blobs.insert(
            10,
            AiBlob {
                pos: Vec3::new(1.0, 2.0, 3.0),
                dir: Vec3::new(0.0, 0.0, 1.0),
                time: 4900,
                flags: 0x3,
                actor: Some(10),
            },
        );

        sensors.init(Some(1));
        assert_eq!(sensors.owner, Some(1));
        assert_eq!(sensors.has_visual_con(Some(10)), -1);

        let mut con = AiVisualContact {
            time: 5000,
            act: Some(10),
            level: 0.7,
            ..Default::default()
        };
        sensors.new_visual_con(&mut con, &mut env);
        let slot = sensors.has_visual_con(Some(10));
        assert!(slot >= 0);
        assert_eq!(sensors.visual[slot as usize].state, SENSE_CON_NEW);
        assert_eq!(sensors.visual[slot as usize].first_time, 5000);
        assert!(sensors.is_visible(Some(10), &env));
        assert_eq!(env.events, vec![(Some(1), Some(10), ENTITY_EVENT_SEE)]);

        // Update existing visual contact -> smooths level_change = (0*3 + 0.2)*0.25 = 0.05
        let mut con2 = AiVisualContact {
            time: 5200,
            act: Some(10),
            level: 0.9,
            ..Default::default()
        };
        sensors.new_visual_con(&mut con2, &mut env);
        assert_eq!(sensors.visual[slot as usize].state, SENSE_CON_UPDATED);
        assert!((sensors.visual[slot as usize].level_change - 0.05).abs() < 1e-6);

        // Cancel visual contact -> emits LOST_SIGHT and creates smell contact from blob
        sensors.cancel_visual_con(Some(10), &mut env);
        assert_eq!(sensors.has_visual_con(Some(10)), -1);
        assert_eq!(env.events.len(), 2);
        assert_eq!(env.events[1], (Some(1), Some(10), ENTITY_EVENT_LOST_SIGHT));
        assert!(sensors.has_smell_con(Some(10)) >= 0);
        assert!(sensors.is_smellable(Some(10), 5500, &env));
        assert!(!sensors.is_smellable(Some(10), 6500, &env));

        let sniffed = sensors.sniff(Some(10), &env).expect("smell blob available");
        assert_eq!(sniffed.pos, Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(sniffed.flags, 0x3);

        sensors.destroy();
        assert_eq!(sensors.has_smell_con(Some(10)), -1);
        assert!(sensors.smell.iter().all(|s| s.blob.is_none()));
    }

    #[test]
    fn sensors_sound_expiry_hear_and_any_id() {
        let mut sensors = AiSensors::new();
        sensors.init(Some(2));
        let mut env = MockSensorEnv {
            time: 1000,
            hearing: 0.7,
            ..Default::default()
        };

        let mut step_con = AiSoundContact {
            pos: Vec3::new(4.0, 0.0, 5.0),
            time: 1000,
            id: ARENA_SOUND_STEP,
            act: Some(20),
            level: 0.6,
            level_change: 0.0,
        };
        sensors.new_sound_con(&mut step_con, &mut env);
        assert_eq!(
            env.events,
            vec![(Some(2), Some(20), ENTITY_EVENT_HEAR_STEP)]
        );
        assert!(sensors.has_sound_con(Some(20), ARENA_SOUND_STEP, false) >= 0);
        assert!(sensors.has_sound_con(Some(20), 99, true) >= 0);
        assert_eq!(sensors.has_sound_con(Some(20), ARENA_SOUND_SHOT, false), -1);

        let heard = sensors
            .hear(Some(20), ARENA_SOUND_STEP, &env)
            .expect("sound hearable");
        assert_eq!(heard.pos, Vec3::new(4.0, 0.0, 5.0));
        assert_eq!(heard.time, 1000);
        assert!(sensors.is_hearable(Some(20), ARENA_SOUND_STEP, false, &env));

        // Shot sound emits HEAR_SHOT
        let mut shot_con = AiSoundContact {
            pos: Vec3::new(9.0, 1.0, 2.0),
            time: 1200,
            id: ARENA_SOUND_SHOT,
            act: Some(21),
            level: 0.9,
            level_change: 0.0,
        };
        sensors.new_sound_con(&mut shot_con, &mut env);
        assert_eq!(env.events[1], (Some(2), Some(21), ENTITY_EVENT_HEAR_SHOT));

        // After 4000 ms, sound expires and cancels slot
        env.time = 5001;
        assert!(!sensors.is_hearable(Some(20), ARENA_SOUND_STEP, false, &env));
        assert_eq!(sensors.has_sound_con(Some(20), ARENA_SOUND_STEP, false), -1);
    }

    #[test]
    fn sensors_sniff_cheat_flag_and_smell_update_cancel() {
        let mut sensors = AiSensors::new();
        sensors.init(Some(3));
        let mut env = MockSensorEnv {
            time: 2000,
            sight: 0.5,
            script_flags: ESCRIPTF_PODVADIM_JAK,
            ..Default::default()
        };
        env.actor_positions.insert(30, Vec3::new(11.0, 0.0, 22.0));
        env.actor_dirs.insert(30, Vec3::new(1.0, 0.0, 0.0));

        let cheat = sensors.sniff(Some(30), &env).expect("PODVADIM_JAK sniff");
        assert_eq!(cheat.pos, Vec3::new(11.0, 0.0, 22.0));
        assert_eq!(cheat.dir, Vec3::new(1.0, 0.0, 0.0));
        assert_eq!(cheat.time, 2000);
        assert_eq!(cheat.flags, 0);

        env.script_flags = 0;
        let blob1 = AiBlob {
            pos: Vec3::new(1.0, 0.0, 0.0),
            dir: Vec3::new(0.0, 0.0, 1.0),
            time: 2000,
            flags: 1,
            actor: Some(30),
        };
        let mut sm1 = sensors.analyze_blob(blob1, &env);
        sensors.new_smell_con(&mut sm1);
        assert!(sm1.blob.is_none());

        let blob2 = AiBlob {
            pos: Vec3::new(5.0, 0.0, 0.0),
            dir: Vec3::new(1.0, 0.0, 0.0),
            time: 2100,
            flags: 2,
            actor: Some(30),
        };
        env.time = 2100;
        let mut sm2 = sensors.analyze_blob(blob2, &env);
        sensors.new_smell_con(&mut sm2);
        let sample = sensors.sniff(Some(30), &env).expect("updated smell");
        assert_eq!(sample.pos, Vec3::new(5.0, 0.0, 0.0));
        assert_eq!(sample.flags, 2);

        sensors.cancel_smell_con(Some(30));
        assert_eq!(sensors.has_smell_con(Some(30)), -1);
    }

    #[test]
    fn sensors_nan_and_overflow_safety() {
        let mut sensors = AiSensors::new();
        sensors.init(Some(4));
        let mut env = MockSensorEnv {
            time: u32::MAX,
            sight: f32::NAN,
            hearing: f32::INFINITY,
            ..Default::default()
        };
        let mut con = AiVisualContact {
            time: u32::MAX,
            act: Some(40),
            level: f32::NAN,
            ..Default::default()
        };
        sensors.new_visual_con(&mut con, &mut env);
        assert_eq!(sensors.has_visual_con(Some(40)), -1);
        // Should not panic on out-of-range indices
        sensors.update_visual_con(-5, &con);
        sensors.update_visual_con(99, &con);
        sensors.update_sound_con(-1, &AiSoundContact::default());
        sensors.update_smell_con(100, &mut AiSmellContact::default());

        // Saturating time add prevents u32 wrap in is_hearable
        let mut scon = AiSoundContact {
            pos: Vec3::default(),
            time: u32::MAX - 10,
            id: ARENA_SOUND_SHOT,
            act: Some(41),
            level: 0.9,
            level_change: 0.0,
        };
        env.hearing = 0.8;
        sensors.new_sound_con(&mut scon, &mut env);
        assert!(sensors.is_hearable(Some(41), ARENA_SOUND_SHOT, false, &env));
    }

    // -- ai_wayfind tests ---------------------------------------------------

    #[test]
    fn wayfind_geometry_intersection_get_lr_and_nearest_point() {
        let wf = AiWayfind::new();

        // Compute2DIntersection: orthogonal lines intersect at (2, 3)
        let hit = wf
            .compute_2d_intersection(
                Vec2::new(2.0, 0.0),
                Vec2::new(0.0, 3.0),
                Vec2::new(0.0, 1.0),
                Vec2::new(1.0, 0.0),
            )
            .expect("lines intersect");
        assert!((hit.x - 2.0).abs() < 1e-5);
        assert!((hit.y - 3.0).abs() < 1e-5);

        // Parallel lines -> None
        assert!(wf
            .compute_2d_intersection(
                Vec2::new(0.0, 0.0),
                Vec2::new(0.0, 1.0),
                Vec2::new(1.0, 0.0),
                Vec2::new(1.0, 0.0),
            )
            .is_none());

        // GetLR straight vs sharp left vs sharp right
        let mut pn = AiPathNode::default();
        wf.get_lr(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(5.0, 0.0, 0.0),
            Vec3::new(10.0, 0.0, 0.0),
            &mut pn,
            SegmentWidths {
                w1: 1.0,
                w2: 1.0,
                w3: 1.0,
            },
        );
        assert_eq!(pn.node_type, AIPATHNODE_STRAIGHT);

        let mut pn_left = AiPathNode::default();
        wf.get_lr(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(5.0, 0.0, 0.0),
            Vec3::new(5.0, 0.0, -5.0),
            &mut pn_left,
            SegmentWidths {
                w1: 1.0,
                w2: 1.0,
                w3: 1.0,
            },
        );
        assert_eq!(pn_left.node_type, AIPATHNODE_CORNER_LEFT);

        let mut pn_right = AiPathNode::default();
        wf.get_lr(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(5.0, 0.0, 0.0),
            Vec3::new(5.0, 0.0, 5.0),
            &mut pn_right,
            SegmentWidths {
                w1: 1.0,
                w2: 1.0,
                w3: 1.0,
            },
        );
        assert_eq!(pn_right.node_type, AIPATHNODE_CORNER_RIGHT);

        // ComputeNearestPoint on segment (0,0,0) -> (10,0,0), width 2.0, point at (5,0,4)
        let np = wf.compute_nearest_point(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(10.0, 0.0, 0.0),
            Vec3::new(5.0, 0.0, 4.0),
            2.0,
            2.0,
        );
        assert!((np.x - 5.0).abs() < 1e-5);
        assert!((np.z - 2.0).abs() < 1e-5);

        // Degenerate zero-length segment returns `from` XZ without NaN
        let deg = wf.compute_nearest_point(
            Vec3::new(3.0, 1.0, 7.0),
            Vec3::new(3.0, 1.0, 7.0),
            Vec3::new(5.0, 0.0, 5.0),
            1.0,
            1.0,
        );
        assert!(deg.is_finite());
        assert!((deg.x - 3.0).abs() < 1e-5 && (deg.z - 7.0).abs() < 1e-5);
    }

    #[test]
    fn wayfind_shortest_optimal_path_and_blocked_cons() {
        let mut web = make_linear_web(4, 4.0);
        let world = MockWayfindWorld::default();
        let mut wf = AiWayfind::new();

        let (pos_node, pos_flags) = wf.get_position(
            Vec3::new(0.1, 0.0, 0.0),
            WEBF_PEDESTRIAN as u32,
            &mut web,
            &world,
        );
        assert_eq!(pos_node, 0);
        assert_eq!(pos_flags, 0);

        let found = wf.find_way_shortest(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(12.0, 0.0, 0.0),
            WayfindOptions {
                mode: WEBF_PEDESTRIAN as u32,
                use_blocked: false,
            },
            &mut web,
            &world,
        );
        assert!(found);
        assert_eq!(wf.path_nodes, vec![0, 1, 2, 3]);

        let path = wf.get_optimal_path(&web).expect("optimal path built");
        assert_eq!(path.nodes.len(), 4);
        assert_eq!(path.node_index, 0);
        assert_eq!(path.nodes[0].web_node, 0);
        assert_eq!(path.nodes[3].web_node, 3);
        assert_eq!(path.nodes[0].node_type, AIPATHNODE_STRAIGHT);

        // Blocking connection 1 -> 2 makes shortest path fail, and restores WEBF_BLOCKED after
        wf.set_blocked_cons(vec![BlockedCon {
            node: 1,
            blocked_node: 99,
            conn: 1, // connection from node 1 to node 2
            time: 5000,
        }]);
        let found_blocked = wf.find_way_shortest(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(12.0, 0.0, 0.0),
            WayfindOptions {
                mode: WEBF_PEDESTRIAN as u32,
                use_blocked: true,
            },
            &mut web,
            &world,
        );
        assert!(!found_blocked);
        assert_eq!(web.nodes[1].conns[1].flags & WEBF_BLOCKED, 0);

        wf.clear_blocked_cons();
        assert!(wf.blocked_cons.is_none());
        wf.destructor();
        assert!(wf.path_nodes.is_empty());
    }

    #[test]
    fn wayfind_runaway_and_forward_v2_v3() {
        let mut web = make_linear_web(6, 5.0);
        let world = MockWayfindWorld::default();
        let mut wf = AiWayfind::new();

        // Run away from danger at (-5, 0, 0) while standing at (5, 0, 0), target distance 15 m
        let ran = wf.find_way_runaway_v1(
            Vec3::new(-5.0, 0.0, 0.0),
            Vec3::new(5.0, 0.0, 0.0),
            15.0,
            WayfindOptions {
                mode: WEBF_PEDESTRIAN as u32,
                use_blocked: false,
            },
            &mut web,
            &world,
        );
        assert!(ran);
        assert!(!wf.path_nodes.is_empty());
        assert!((wf.end_pos - Vec3::new(-5.0, 0.0, 0.0)).square() > 225.0);

        // Forward V2 from (0, 0, 0) toward (25, 0, 0) within min_dist=30.0 (sq)
        let fwd2 = wf.find_way_forward_v2(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(25.0, 0.0, 0.0),
            30.0,
            WayfindOptions {
                mode: WEBF_PEDESTRIAN as u32,
                use_blocked: false,
            },
            &mut web,
            &world,
        );
        assert!(fwd2);
        assert!(!wf.path_nodes.is_empty());

        // Forward V3 from (0, 0, 0) to human at node 4 (pos 20, 0, 0)
        let fwd3 = wf.find_way_forward_v3(
            ForwardV3Query {
                pos: Vec3::new(0.0, 0.0, 0.0),
                to: Vec3::new(20.0, 0.0, 0.0),
                target_loc: AiHumanLoc {
                    node: 4,
                    other_node: 4,
                    flags: 0,
                },
                min_dist: 4.0,
                mode: WEBF_PEDESTRIAN as u32,
                blocked: false,
            },
            &mut web,
            &world,
        );
        assert!(fwd3);
        assert_eq!(*wf.path_nodes.last().unwrap(), 4);
        assert_ne!(wf.place_flags & WAYFIND_END_OFF_WEB, 0);
    }

    #[test]
    fn wayfind_search_and_weight_checkpoints() {
        let mut web = make_linear_web(4, 6.0);
        // Set range_scale = 20.0 (80 * 0.25) in top 8 bits of start node width
        web.nodes[0].width = (80u32 << 24) | 150;
        // Node 2: unknown_4 = 2 (a=4.0), unknown_8 = 2 (b=4.0) => weight 16.0
        web.nodes[2].packed_desc = (2u32 << 20) | (2u32 << 16);
        // Node 1: unknown_4 = 9 (a=0.25), unknown_8 = 4 (b=0.25) => weight 0.0625
        web.nodes[1].packed_desc = (9u32 << 20) | (4u32 << 16);

        let mut world = MockWayfindWorld {
            rnd_val: 0.6,
            ..Default::default()
        };
        let mut wf = AiWayfind::new();
        let mut search = AiCheckSearch {
            pos: Vec3::new(0.0, 0.0, 0.0),
            center: Vec3::new(10.0, 0.0, 0.0),
            dir: Vec3::new(1.0, 0.0, 0.0),
            max_dist_sq: 2.0,
            max_center_dist_sq: 400.0,
            best_weight: -66_666.0,
            best_node: -1,
        };

        let found = wf.find_way_search(
            &mut search,
            WayfindOptions {
                mode: WEBF_PEDESTRIAN as u32,
                use_blocked: false,
            },
            0x7,
            &mut web,
            &mut world,
        );
        assert!(found);
        assert_eq!(search.best_node, 2);
        assert_eq!(wf.path_nodes, vec![0, 1, 2]);
    }

    #[test]
    fn wayfind_corner_vis_hide_and_corner_near() {
        let mut web = make_linear_web(4, 4.0);
        let world = MockWayfindWorld::default();
        let mut wf = AiWayfind::new();

        // Corner at (4, 0, 0) with edges (1, 0) and (0, 1); target at (10, 0, -1) is within edge[0] & across
        let corner = make_corner(77, Vec3::new(4.0, 0.0, 0.0));
        let clusters = CheckSegClusters {
            segments: vec![CheckSegment {
                pos: Vec3::new(4.0, 0.0, 0.0),
                indexes: vec![1],
                flags: 0,
                radius: 5.0,
                specials: vec![CheckSegSpecial::Corner(corner)],
            }],
        };

        let target = Vec3::new(10.0, 0.0, -1.0);
        let hide = wf
            .has_corner_vis_hide(&corner, target, false, 20.0, &world)
            .expect("corner hides from target");
        assert_eq!(hide.side, 0);

        let mut info = AiCornerHideInfo::default();
        let found_near = wf.find_corner_near(
            Vec3::new(2.0, 0.0, 0.0),
            target,
            &mut info,
            &clusters,
            &world,
        );
        assert!(found_near);
        assert_eq!(info.corner_id, Some(77));

        // FindWayCORNERNEAR from pos=(0,0,0) hiding from target=(10,0,-1)
        let way_info = wf
            .find_way_corner_near(
                Vec3::new(0.0, 0.0, 0.0),
                target,
                WayfindOptions {
                    mode: WEBF_PEDESTRIAN as u32,
                    use_blocked: false,
                },
                &mut web,
                &clusters,
                &world,
            )
            .expect("way to corner found");
        assert_eq!(way_info.corner_id, Some(77));
        assert!(!wf.path_nodes.is_empty());

        // Blocked LOS fails has_corner_vis_hide
        let blocked_world = MockWayfindWorld {
            block_h: true,
            ..Default::default()
        };
        assert!(wf
            .has_corner_vis_hide(&corner, target, false, 20.0, &blocked_world)
            .is_none());
    }

    #[test]
    fn wayfind_checkpoint_retries_and_single_node_optimal_path() {
        let mut web = make_linear_web(3, 4.0);
        // Block LOS to node 0; pos=(1.8,0,0) is closer to node 0 (1.8m) than node 1 (2.2m),
        // and outside both nodes' 1.5m widths, so FindStartCheckpoint retries to node 1 and
        // sets WAYFIND_START_OFF_WEB without snapping back to node 0.
        let world = MockWayfindWorld {
            block_v_origins: vec![Vec3::new(0.0, 0.0, 0.0)],
            ..Default::default()
        };
        let mut wf = AiWayfind::new();
        wf.place_flags = 0;
        wf.find_start_checkpoint(
            Vec3::new(1.8, 0.0, 0.0),
            WEBF_PEDESTRIAN as u32,
            false,
            &mut web,
            &world,
        );
        assert_eq!(wf.start_node, 1);
        assert_ne!(wf.place_flags & WAYFIND_START_OFF_WEB, 0);
        // Node 0 must be unmarked after FindStartCheckpoint finishes
        assert_eq!(web.nodes[0].flags & WEBF_BLOCKED, 0);

        // FindEndCheckpoint also retries past blocked node 0 to node 1 and unmarks node 0
        wf.place_flags = 0;
        wf.find_end_checkpoint(
            Vec3::new(1.8, 0.0, 0.0),
            WEBF_PEDESTRIAN as u32,
            false,
            &mut web,
            &world,
        );
        assert_eq!(wf.end_node, 1);
        assert_ne!(wf.place_flags & WAYFIND_END_OFF_WEB, 0);
        assert_eq!(web.nodes[0].flags & WEBF_BLOCKED, 0);

        // Single-node path produces a valid AiPath with GetPathNode(node, pos, dir)
        wf.path_nodes = vec![1];
        wf.place_flags = 0;
        wf.end_pos = Vec3::new(4.2, 0.0, 0.0);
        let p = wf.get_optimal_path(&web).expect("single-node path");
        assert_eq!(p.nodes.len(), 1);
        assert_eq!(p.nodes[0].pos, Vec3::new(4.2, 0.0, 0.0));
        assert_eq!(p.nodes[0].web_node, 1);

        // Multi-node off-web start & end_miss appends synthetic waypoint (web_node == -1)
        wf.path_nodes = vec![0, 1];
        wf.place_flags = WAYFIND_START_OFF_WEB | WAYFIND_END_OFF_WEB;
        wf.start_pos = Vec3::new(1.5, 0.0, 3.0);
        wf.end_pos = Vec3::new(4.0, 0.0, 5.0);
        let off_path = wf.get_optimal_path(&web).expect("off-web path");
        assert_eq!(off_path.nodes.len(), 3);
        assert_eq!(off_path.nodes[2].web_node, -1);
        assert_eq!(off_path.nodes[2].pos, Vec3::new(4.0, 0.0, 5.0));
    }

    #[test]
    fn sensors_update_vis_snd_smell_cancel_max_and_side1_corner() {
        let mut sensors = AiSensors::new();
        sensors.init(Some(9));
        let mut env = MockSensorEnv {
            time: 100,
            sight: 0.9,
            hearing: 0.9,
            ..Default::default()
        };

        // Insert two visual contacts and cancel the highest-level one to exercise max rescan
        let mut v1 = AiVisualContact {
            time: 100,
            act: Some(100),
            level: 0.4,
            ..Default::default()
        };
        let mut v2 = AiVisualContact {
            time: 100,
            act: Some(101),
            level: 0.85,
            ..Default::default()
        };
        sensors.new_visual_con(&mut v1, &mut env);
        sensors.new_visual_con(&mut v2, &mut env);
        assert!((sensors.visual_max - 0.85).abs() < 1e-6);
        let max_slot = sensors.visual_max_i as usize;
        sensors.visual[max_slot].level = 0.0;
        sensors.cancel_visual_con(Some(101), &mut env);
        assert!((sensors.visual_max - 0.4).abs() < 1e-6);

        // Corner side-1 & crouched check
        let corner = make_corner(88, Vec3::new(0.0, 0.0, 0.0));
        let world = MockWayfindWorld::default();
        let wf = AiWayfind::new();
        // Target along edge[1] = (0, 1) and -across = (-0.707, 0.707) -> (-1, 0, 5)
        let hide_stand = wf
            .has_corner_vis_hide(&corner, Vec3::new(-1.0, 0.0, 5.0), false, 20.0, &world)
            .expect("side 1 standing");
        let hide_crouch = wf
            .has_corner_vis_hide(&corner, Vec3::new(-1.0, 0.0, 5.0), true, 20.0, &world)
            .expect("side 1 crouched");
        assert_eq!(hide_stand.side, 1);
        assert_eq!(hide_crouch.side, 1);
        assert!((hide_stand.pos.x - hide_crouch.pos.x - 0.2).abs() < 1e-5);
    }
}
