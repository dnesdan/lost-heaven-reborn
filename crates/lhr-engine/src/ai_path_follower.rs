//! Ported `ai_path` navigation path follower (`Game.exe`) from `mafia-re`.
//!
//! Reference: `mafia-re` commit `c894500`, `game/ai/jp_ai_main.h` and
//! `game/ai/jp_ai_checkpoints.cpp` (`Game.exe` SHA-256
//! `08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`, base `0x400000`):
//! - `0x39240` (VA `0x439240`) `ai_path::~ai_path` -> [`AiPath::destructor`]
//! - `0xfd630` (VA `0x4fd630`) `ai_path::Destroy` -> [`AiPath::destroy`]
//! - `0x1010a0` (VA `0x5010a0`) `ai_path::UpdateSpec` -> [`AiPath::update_spec`]
//! - `0x1019d0` (VA `0x5019d0`) `ai_path::GetNextNormalWaypoint` -> [`AiPath::get_next_normal_waypoint`]
//! - `0x101c60` (VA `0x501c60`) `ai_path::GetNormalWaypoint` -> [`AiPath::get_normal_waypoint`]
//! - `0x101ef0` (VA `0x501ef0`) `ai_path::GetNextSpecWaypoint` -> [`AiPath::get_next_spec_waypoint`]
//! - `0x101f90` (VA `0x501f90`) `ai_path::isLastNormalWaypoint` -> [`AiPath::is_last_normal_waypoint`]
//! - `0x101ff0` (VA `0x501ff0`) `ai_path::isInConnection(S_vector, S_vector, S_vector, float, float)` -> [`AiPath::is_in_connection_3d`]
//! - `0x102310` (VA `0x502310`) `ai_path::isInConnection(S_vector, S_vector, S_vector2, float, float)` -> [`AiPath::is_in_connection_2d`]
//! - `0x102680` (VA `0x502680`) `ai_path::isInCheckpoint` -> [`AiPath::is_in_checkpoint`]
//! - `0x1026c0` (VA `0x5026c0`) `ai_path::Tick` -> [`AiPath::tick`]
//! - `0x1029f0` (VA `0x5029f0`) `ai_path::Update` -> [`AiPath::update`]
//! - `0x103010` (VA `0x503010`) `ai_path::GetDestination` -> [`AiPath::get_destination`]
//! - `0x103060` (VA `0x503060`) `ai_path::DelayTest` -> [`AiPath::delay_test`]
//! - `0x103080` (VA `0x503080`) `ai_path::mustEvade` -> [`AiPath::must_evade`]
//! - `0x103090` (VA `0x503090`) `ai_path::GetSegments` -> [`AiPath::get_segments`]
//! - `0x103880` (VA `0x503880`) `ai_path::areOverlaped` -> [`AiPath::are_overlaped`]
//! - `0x104770` (VA `0x504770`) `ai_path::ForceRight` -> [`AiPath::force_right`]
//! - `0x1047a0` (VA `0x5047a0`) `ai_path::isInNextConn` -> [`AiPath::is_in_next_conn`]
//! - `0x104900` (VA `0x504900`) `ai_path::TestDetailLines` -> [`AiPath::test_detail_lines`]
//! - `0x104ba0` (VA `0x504ba0`) `ai_path::isTurningNormalNode` -> [`AiPath::is_turning_normal_node`]
//! - `0x11aec0` (VA `0x51aec0`) `ai_path::IsBlocked` -> [`AiPath::is_blocked`]
//! - `0x11aed0` (VA `0x51aed0`) `ai_path::IsFailed` -> [`AiPath::is_failed`]
//! - `0x11aee0` (VA `0x51aee0`) `ai_path::HasBlockedCon` -> [`AiPath::has_blocked_con`]
//! - `0x11aef0` (VA `0x51aef0`) `ai_path::GetState` -> [`AiPath::get_state`]
//! - `0x11afa0` (VA `0x51afa0`) `ai_path::\`scalar deleting destructor'\`` -> [`AiPath::scalar_deleting_destructor`]
#![forbid(unsafe_code)]

use std::ops::{Add, Mul, Sub};

/// Sentinel connection index indicating a whole blocked web node (`BLOCKED_CON_NODE`, `jp_ai_main.h:60`).
pub const BLOCKED_CON_NODE: u32 = 666;

/// Straight waypoint type (`AIPATHNODE_STRAIGHT`, `jp_ai_main.h:106`).
pub const AIPATHNODE_STRAIGHT: i32 = 0;
/// Sharp left-turn waypoint type (`AIPATHNODE_CORNER_LEFT`, `jp_ai_main.h:107`).
pub const AIPATHNODE_CORNER_LEFT: i32 = 1;
/// Sharp right-turn waypoint type (`AIPATHNODE_CORNER_RIGHT`, `jp_ai_main.h:108`).
pub const AIPATHNODE_CORNER_RIGHT: i32 = 2;

/// Pass obstacle on the left side (`AIEVADE_LEFT`, `jp_ai_main.h:111`).
pub const AIEVADE_LEFT: i32 = 1;
/// Pass obstacle on the right side (`AIEVADE_RIGHT`, `jp_ai_main.h:112`).
pub const AIEVADE_RIGHT: i32 = 2;

/// Path finished (`AIPATH_END`, `jp_ai_main.h:117`).
pub const AIPATH_END: i32 = 0;
/// Following normal waypoints (`AIPATH_NORMAL`, `jp_ai_main.h:118`).
pub const AIPATH_NORMAL: i32 = 1;
/// Following special obstacle-avoidance waypoints (`AIPATH_SPECIAL`, `jp_ai_main.h:119`).
pub const AIPATH_SPECIAL: i32 = 2;
/// Path blocked by an impassable obstacle or locked door (`AIPATH_BLOCKED`, `jp_ai_main.h:120`).
pub const AIPATH_BLOCKED: i32 = 3;
/// Path failed due to drift or persistent obstruction (`AIPATH_FAILED`, `jp_ai_main.h:121`).
pub const AIPATH_FAILED: i32 = 4;

/// `UpdateSpec` return: cooldown active, wait (`UPDATESPEC_WAIT`, `jp_ai_main.h:125`).
pub const UPDATESPEC_WAIT: i32 = 0;
/// `UpdateSpec` return: no obstacle, continue normal waypoint (`UPDATESPEC_NORMAL`, `jp_ai_main.h:126`).
pub const UPDATESPEC_NORMAL: i32 = 1;
/// `UpdateSpec` return: special avoidance nodes generated (`UPDATESPEC_SPECIAL`, `jp_ai_main.h:127`).
pub const UPDATESPEC_SPECIAL: i32 = 2;
/// `UpdateSpec` return: path blocked (`UPDATESPEC_END`, `jp_ai_main.h:128`).
pub const UPDATESPEC_END: i32 = 3;

/// Native actor type constants (`C_actor.h:19-46`).
pub const ACTOR_PLAYER: u32 = 2;
pub const ACTOR_CAR: u32 = 4;
pub const ACTOR_DOOR: u32 = 6;
pub const ACTOR_DOG: u32 = 0x15;
pub const ACTOR_ENTITY: u32 = 0x1b;

/// Native `C_door::E_state` values (`C_door.h:48-54`).
pub const DOOR_STATE_OPEN: u32 = 0;
pub const DOOR_STATE_CLOSED: u32 = 1;
pub const DOOR_STATE_OPENING: u32 = 2;
pub const DOOR_STATE_CLOSING: u32 = 3;

/// Dynamic collision upper-body flag (`DYNCOLLF_UPPER`, `g_colls.h:80`).
pub const DYNCOLLF_UPPER: u32 = 0x2;
/// Dynamic collision header bit (`COLLHF_DYNAMIC`, `g_colls.h:140`).
pub const COLLHF_DYNAMIC: u32 = 0x40;

/// Entity event: avoid actor (`ENTITY_EVENT_AVOID`, `jp_ai_entity.h:1530`).
pub const ENTITY_EVENT_AVOID: u32 = 0x7;
/// Entity event: step away (`ENTITY_EVENT_STEP_AWAY`, `jp_ai_entity.h:1533`).
pub const ENTITY_EVENT_STEP_AWAY: u32 = 0x8;
/// Human use mode for opening doors (`HUMAN_USE_OUT`, `C_human.h:336`).
pub const HUMAN_USE_OUT: u32 = 2;

/// Check-segment special type: actor target (`CHECK_SPECIAL_ACTOR`, `jp_ai_segments.h:21`).
pub const CHECK_SPECIAL_ACTOR: u32 = 1;

/// Engine zero tolerance (`MRG_ZERO`, `ls3df.h:48`).
pub const MRG_ZERO: f32 = 1e-8;
/// Squared null-vector threshold (`S_vector::IsNull`, `I3d_math.h:670`).
pub const VEC_NULL_SQ: f32 = 1e-16;

/// Maximum recursive depth for obstacle evasion search (`depth > 8` stops).
pub const MAX_SPEC_DEPTH: u32 = 8;
/// Anti-OOM upper bound for normal path nodes.
pub const MAX_PATH_NODES: usize = 65_536;
/// Anti-OOM upper bound for special avoidance nodes.
pub const MAX_SPEC_NODES: usize = 256;
/// Anti-OOM upper bound for tracked evaded actors.
pub const MAX_EVADING_ACTORS: usize = 256;
/// Anti-OOM / cycle cap for segment scanning in `get_segments`.
pub const MAX_SEGMENT_SCAN: usize = 65_536;
/// Anti-OOM / cycle cap for specials per segment.
pub const MAX_SPECIALS_PER_SEGMENT: usize = 64;
/// Iteration safety cap per height sweep in `test_detail_lines`.
pub const MAX_DETAIL_SWEEP_ITERS: usize = 16;

/// World up vector (`UP(0, 1, 0)`, `jp_ai_checkpoints.cpp:53`).
pub const WORLD_UP: Vec3 = Vec3 {
    x: 0.0,
    y: 1.0,
    z: 0.0,
};

/// Opaque handle to a mission actor (`C_actor *`).
pub type ActorId = u32;
/// Opaque handle to a dynamic collision object (`tDynamicCollObject *`).
pub type CollId = u32;
/// Opaque handle to a scene frame (`I3D_frame *`).
pub type FrameId = u32;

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

    /// Mirrors `S_vector2::Normalize` (`I3d_math.h:648-657`).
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

    /// Mirrors `S_vector::IsNull` (`I3d_math.h:668-671`).
    pub fn is_null(self) -> bool {
        self.is_finite() && self.square() < VEC_NULL_SQ
    }

    /// Mirrors `S_vector::Normalize` (`I3d_math.h:239-256`).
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
        let inv = 1.0 / sq.sqrt();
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

/// Plane in normal-distance form (`S_plane`: `normal.dot(p) + d == 0`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Plane {
    pub normal: Vec3,
    pub d: f32,
}

impl Plane {
    pub const fn new(normal: Vec3, d: f32) -> Self {
        Self { normal, d }
    }

    /// Solves `y` on the plane for `(x, z)`, falling back to `fallback_y` if `normal.y` is near zero.
    pub fn solve_y(self, x: f32, z: f32, fallback_y: f32) -> f32 {
        if !self.normal.is_finite() || !self.d.is_finite() || self.normal.y.abs() <= MRG_ZERO {
            return fallback_y;
        }
        let y = -((x * self.normal.x + z * self.normal.z + self.d) / self.normal.y);
        if y.is_finite() {
            y
        } else {
            fallback_y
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
    if angle < -core::f32::consts::PI {
        angle += core::f32::consts::TAU;
    }
    if angle > core::f32::consts::PI {
        angle -= core::f32::consts::TAU;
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
            core::f32::consts::FRAC_PI_2
        } else if num < 0.0 {
            -core::f32::consts::FRAC_PI_2
        } else {
            0.0
        }
    } else {
        (num / den).atan()
    }
}

/// Iterative binary search mirroring `check_seg::existIndex` (`jp_ai_segments.cpp:16-36`).
fn exist_index_sorted(indexes: &[u32], value: u32) -> bool {
    if indexes.is_empty() {
        return false;
    }
    let mut lo = 0usize;
    let mut hi = indexes.len() - 1;
    let mut steps = 0usize;
    while lo <= hi && steps < 64 {
        steps += 1;
        if indexes[lo] == value || indexes[hi] == value {
            return true;
        }
        if lo == hi {
            return false;
        }
        let mid = lo + (hi - lo) / 2;
        if value < indexes[mid] {
            if mid == 0 {
                return false;
            }
            hi = mid - 1;
        } else if indexes[mid] < value {
            if mid == hi {
                return false;
            }
            lo = mid + 1;
        } else {
            return true;
        }
    }
    false
}

/// A blocked web connection (`blocked_con`, `jp_ai_main.h:64-70`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BlockedCon {
    pub node: u32,
    pub blocked_node: u32,
    pub conn: u32,
    pub time: u32,
}

/// One normal waypoint on a path (`ai_path_node`, `jp_ai_main.h:75-86`).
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

/// One special obstacle-avoidance waypoint (`ai_path_specnode`, `jp_ai_main.h:88-94`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AiPathSpecNode {
    pub pos: Vec3,
    pub unknown_c: i32,
    pub actor: Option<ActorId>,
    pub coll: Option<CollId>,
}

/// Tracked obstacle currently being evaded (`ai_actor_evading`, `jp_ai_main.h:96-102`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AiActorEvading {
    pub time: u32,
    pub depth: u32,
    pub side: i32,
    pub actor: Option<ActorId>,
}

/// Actor special record inside a check segment (`check_seg_special_1`, `jp_ai_segments.h:47-54`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CheckSegSpecialActor {
    pub pos: Vec3,
    pub name: String,
    pub actor: Option<ActorId>,
    pub radius: f32,
    pub unknown_34: i32,
}

/// Reference to a matched segment special (`ai_path::special`, `jp_ai_main.h:235`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CheckSegSpecialRef {
    pub segment_index: usize,
    pub special_index: usize,
}

/// Minimal web-node info read by `ai_path` (`C_web_node`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WebNodeInfo {
    pub pos: Vec3,
    /// Packed width dword; low 16 bits store width in centimetres (`GetWidth`).
    pub width: u32,
    /// Connected target web node indices in connection order.
    pub conn_nodes: Vec<u32>,
}

impl WebNodeInfo {
    pub fn width_cm(&self) -> u32 {
        self.width & 0xffff
    }

    pub fn width_meters(&self) -> f32 {
        (self.width_cm() as f32) * 0.01
    }
}

/// Result of a dynamic line collision test (`TestLineHDynamic`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DynamicLineHit {
    pub coll_id: CollId,
    pub owner: Option<ActorId>,
    pub frame_id: FrameId,
    pub hit_pos: Vec3,
}

/// Result of a movement collision header query (`C_entity::GetMoveColl` / `TestSphereB`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MoveCollInfo {
    pub coll_id: CollId,
    pub flags: u32,
    pub owner: Option<ActorId>,
}

/// Door state snapshot (`C_door`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DoorInfo {
    pub state: u32,
    pub locked: bool,
    pub world_pos: Vec3,
}

/// Mission/world bridge required by `ai_path` methods (`act_mission`, `gifCollision`, `AIManager`).
pub trait AiPathWorld {
    /// Current mission game time in milliseconds (`act_mission->GetGame()->GetGameTime()`).
    fn game_time(&self) -> u32 {
        0
    }

    /// Look up a navigation web node by index (`act_mission->GetWebPath()->GetNode(i)`).
    fn web_node(&self, _index: usize) -> Option<WebNodeInfo> {
        None
    }

    /// Actor type constant (`C_actor::GetType`, `ACTOR_*`).
    fn actor_type(&self, _actor: ActorId) -> u32 {
        0
    }

    /// Actor frame world position (`act->GetFrame()->GetWorldPos()`).
    fn actor_world_pos(&self, _actor: ActorId) -> Vec3 {
        Vec3::default()
    }

    /// Actor frame world forward direction (`act->GetFrame()->GetWorldDir()`).
    fn actor_world_dir(&self, _actor: ActorId) -> Vec3 {
        Vec3::new(0.0, 0.0, 1.0)
    }

    /// Whether the actor currently owns a valid frame (`act->frame != NULL`).
    fn actor_has_frame(&self, _actor: ActorId) -> bool {
        true
    }

    /// Frame world position (`frame->GetWorldPos()`).
    fn frame_world_pos(&self, _frame_id: FrameId) -> Vec3 {
        Vec3::default()
    }

    /// Bounding sphere radius for a car actor (`((C_car *)act)->GetDynColl().bsphere.radius`).
    fn car_bsphere_radius(&self, _actor: ActorId) -> f32 {
        0.0
    }

    /// Door info if the actor is a door.
    fn door_info(&self, _actor: ActorId) -> Option<DoorInfo> {
        None
    }

    /// Change door state (`C_door::SetState`).
    fn set_door_state(
        &mut self,
        _door: ActorId,
        _state: u32,
        _actor: ActorId,
        _unknown1: bool,
        _to_master: bool,
    ) {
    }

    /// Configure dynamic collision owner exclusion for an actor (`DynSetNextCollOwnerMult`).
    fn dyn_set_next_coll_owner_actor(&mut self, _actor: Option<ActorId>) {}

    /// Clear dynamic collision owner exclusion (`DynSetNextCollOwner(NULL, NULL)`).
    fn dyn_set_next_coll_owner_none(&mut self) {}

    /// Dynamic line collision test (`gifCollision.TestLineHDynamic`).
    fn test_line_h_dynamic(
        &mut self,
        _from: Vec3,
        _dir: Vec3,
        _flags: u32,
    ) -> Option<DynamicLineHit> {
        None
    }

    /// Static level line collision test (`gifCollision.TestLineHStatic`).
    fn test_line_h_static(&mut self, _from: Vec3, _dir: Vec3, _flags: u32) -> bool {
        false
    }

    /// Swept sphere collision test (`gifCollision.TestSphereB`).
    fn test_sphere_b(
        &mut self,
        _from: Vec3,
        _dir: Vec3,
        _radius: f32,
        _dyn_flags: u32,
        _static_flags: u32,
    ) -> Option<MoveCollInfo> {
        None
    }

    /// Append 2D bounding polygon points of an actor/frame into `out` (`GetBoundPoints2D`).
    fn append_bound_points_2d(
        &self,
        _actor: Option<ActorId>,
        _frame_id: FrameId,
        _out: &mut Vec<Vec2>,
    ) -> bool {
        false
    }

    /// Advance human movement towards `target` (`HumanMoveTo`).
    /// Returns `true` while still moving, `false` once arrived.
    #[allow(clippy::too_many_arguments)]
    fn human_move_to(
        &mut self,
        _human: ActorId,
        _target: Vec3,
        _time: u32,
        _run: bool,
        _stuck_count: u32,
        _last: bool,
        _turning: bool,
    ) -> bool {
        false
    }

    /// Add a temporary collision ghost for an actor (`entity->GetGhost().Add`).
    fn ghost_add(
        &mut self,
        _human: ActorId,
        _target: ActorId,
        _coll: Option<CollId>,
        _until_time: u32,
        _radius_sq: f32,
    ) {
    }

    /// Add a temporary human collision ghost (`entity->GetGhost().AddHuman`).
    fn ghost_add_human(
        &mut self,
        _human: ActorId,
        _target: ActorId,
        _until_time: u32,
        _radius_sq: f32,
    ) {
    }

    /// Entity movement progress ratio (`C_entity::GetMoveRatio`).
    fn entity_move_ratio(&self, _entity: ActorId) -> f32 {
        1.0
    }

    /// Entity current movement collision (`C_entity::GetMoveColl`).
    fn entity_move_coll(&self, _entity: ActorId) -> Option<MoveCollInfo> {
        None
    }

    /// Update entity movement collision (`C_entity::SetMoveColl`).
    fn set_entity_move_coll(&mut self, _entity: ActorId, _coll: Option<MoveCollInfo>) {}

    /// Deliver an AI entity event (`C_entity::Event`).
    fn send_entity_event(&mut self, _target: ActorId, _sender: ActorId, _event: u32) {}

    /// Invoke actor use interaction (`C_entity::Use_Actor`).
    fn entity_use_actor(
        &mut self,
        _entity: ActorId,
        _target: ActorId,
        _use_mode: u32,
        _param1: u32,
        _param2: u32,
    ) {
    }

    /// Attempt to climb an obstacle (`C_entity::Do_Climb`).
    fn entity_do_climb(&mut self, _entity: ActorId) -> bool {
        false
    }

    /// Queue a `NewStrafeHim` job (`entity->GetActionManager().AddJob(NewStrafeHim(...))`).
    fn entity_add_strafe_him_job(&mut self, _entity: ActorId, _param1: u32, _param2: u32) {}

    /// Number of loaded AI check segments (`AIManager.GetSegments().NumSegments()`).
    fn num_segments(&self) -> usize {
        0
    }

    /// Sorted web-node index slice of a check segment (`seg->indexes`).
    fn segment_indexes(&self, _segment_index: usize) -> Option<&[u32]> {
        None
    }

    /// Number of specials on a check segment (`seg->NumSpecials()`).
    fn segment_num_specials(&self, _segment_index: usize) -> usize {
        0
    }

    /// Read a segment special's type and actor payload if type == `CHECK_SPECIAL_ACTOR`.
    fn segment_special(
        &self,
        _segment_index: usize,
        _special_index: usize,
    ) -> Option<(u32, Option<CheckSegSpecialActor>)> {
        None
    }

    /// Cache the resolved actor handle on a `CHECK_SPECIAL_ACTOR` entry.
    fn set_segment_special_actor(
        &mut self,
        _segment_index: usize,
        _special_index: usize,
        _actor: ActorId,
    ) {
    }

    /// Find a mission actor by name (`act_mission->FindActorByName`).
    fn find_actor_by_name(&self, _name: &str) -> Option<ActorId> {
        None
    }
}

/// AI navigation path follower (`ai_path`, `jp_ai_main.h:134-299`, native size `0x9c`).
#[derive(Clone, Debug, PartialEq)]
pub struct AiPath {
    /// +0x00: Last observed walker position for drift failure detection.
    pub last_pos: Vec3,
    /// +0x0c: World position of the obstacle currently being avoided.
    pub obstacle_pos: Vec3,
    /// +0x18: Normal waypoints along the navigation web.
    pub nodes: Vec<AiPathNode>,
    /// +0x28: Dynamic obstacle-avoidance special waypoints.
    pub specnodes: Vec<AiPathSpecNode>,
    /// +0x38: Actors currently being evaded and chosen pass side.
    pub evading: Vec<AiActorEvading>,
    /// +0x48: Most recently blocked web node or connection.
    pub blocked: BlockedCon,
    /// +0x58: Active index in `nodes` (`-1` for none).
    pub node_index: i32,
    /// +0x5c: Active index in `specnodes` (`-1` for none).
    pub spec_index: i32,
    /// +0x60: Earliest game time for next `update_spec` probe.
    pub search_time: u32,
    /// +0x64: Stuck counter incremented when movement ratio drops.
    pub stuck_count: u32,
    /// +0x68: Current obstacle actor (opened by `update_spec` if a door).
    pub obstacle: Option<ActorId>,
    /// +0x6c: Bounding-polygon corner index chosen around `obstacle`.
    pub obstacle_corner: i32,
    /// +0x70: Set when `get_spec_node_*` emits a special node.
    pub spec_found: bool,
    /// +0x71: Forces walking instead of running in `tick`.
    pub walk_only: bool,
    /// +0x74: Immediate steering target passed to `human_move_to`.
    pub target: Vec3,
    /// +0x80: Center of the active normal waypoint for reach radius checks.
    pub node_pos: Vec3,
    /// +0x8c: Path state (`AIPATH_*`).
    pub state: i32,
    /// +0x90: Squared radius at which the active normal waypoint counts as reached.
    pub reach_sq: f32,
    /// +0x98: Matched check-segment actor special for the active waypoint.
    pub special: Option<CheckSegSpecialRef>,
}

impl Default for AiPath {
    fn default() -> Self {
        Self {
            last_pos: Vec3::default(),
            obstacle_pos: Vec3::default(),
            nodes: Vec::new(),
            specnodes: Vec::new(),
            evading: Vec::new(),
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
            state: AIPATH_END,
            reach_sq: 0.0,
            special: None,
        }
    }
}

impl Drop for AiPath {
    fn drop(&mut self) {
        self.destructor();
    }
}

impl AiPath {
    /// Create an empty path follower.
    pub fn new() -> Self {
        Self::default()
    }

    /// Bounded push into `nodes` guarding anti-OOM caps.
    pub fn push_node(&mut self, node: AiPathNode) -> bool {
        if self.nodes.len() >= MAX_PATH_NODES {
            return false;
        }
        if self.nodes.try_reserve(1).is_err() {
            return false;
        }
        self.nodes.push(node);
        true
    }

    fn push_specnode_bounded(&mut self, node: AiPathSpecNode) -> bool {
        if self.specnodes.len() >= MAX_SPEC_NODES {
            return false;
        }
        if self.specnodes.try_reserve(1).is_err() {
            return false;
        }
        self.specnodes.push(node);
        true
    }

    fn push_evading_bounded(&mut self, entry: AiActorEvading) -> bool {
        if self.evading.len() >= MAX_EVADING_ACTORS {
            return false;
        }
        if self.evading.try_reserve(1).is_err() {
            return false;
        }
        self.evading.push(entry);
        true
    }

    /// Port of `ai_path::~ai_path` (`Game.exe` VA `0x439240`, RVA `0x39240`).
    ///
    /// Releases heap buffers of `evading`, `specnodes`, and `nodes` in reverse
    /// member declaration order, matching the compiler-synthesized destructor.
    pub fn destructor(&mut self) {
        self.evading = Vec::new();
        self.specnodes = Vec::new();
        self.nodes = Vec::new();
    }

    /// Port of `ai_path::\`scalar deleting destructor'\`` (`Game.exe` VA `0x51afa0`, RVA `0x11afa0`).
    ///
    /// Invokes [`Self::destructor`] and drops the heap allocation when `flags & 1 != 0`.
    /// Returns `None` when freed, or `Some(path)` when only destroyed in place.
    pub fn scalar_deleting_destructor(mut path: Box<Self>, flags: u32) -> Option<Box<Self>> {
        path.destructor();
        if (flags & 1) != 0 {
            drop(path);
            None
        } else {
            Some(path)
        }
    }

    /// Port of `ai_path::Destroy` (`Game.exe` VA `0x4fd630`, RVA `0xfd630`).
    pub fn destroy(&mut self) {
        self.nodes.clear();
        self.specnodes.clear();
        self.evading.clear();
        self.spec_index = -1;
        self.node_index = -1;
    }

    /// Port of `ai_path::IsBlocked` (`Game.exe` VA `0x51aec0`, RVA `0x11aec0`).
    pub fn is_blocked(&self) -> bool {
        self.state == AIPATH_BLOCKED
    }

    /// Port of `ai_path::IsFailed` (`Game.exe` VA `0x51aed0`, RVA `0x11aed0`).
    pub fn is_failed(&self) -> bool {
        self.state == AIPATH_FAILED
    }

    /// Port of `ai_path::HasBlockedCon` (`Game.exe` VA `0x51aee0`, RVA `0x11aee0`).
    pub fn has_blocked_con(&self) -> bool {
        self.blocked.time > 0
    }

    /// Port of `ai_path::GetState` (`Game.exe` VA `0x51aef0`, RVA `0x11aef0`).
    pub fn get_state(&self) -> i32 {
        self.state
    }

    /// Port of `ai_path::GetDestination` (`Game.exe` VA `0x503010`, RVA `0x103010`).
    pub fn get_destination(&self, pos: &mut Vec3) -> bool {
        if let Some(last) = self.nodes.last() {
            *pos = last.pos;
            true
        } else {
            false
        }
    }

    /// Port of `ai_path::DelayTest` (`Game.exe` VA `0x503060`, RVA `0x103060`).
    pub fn delay_test(&mut self, game_time: u32) {
        self.search_time = game_time.saturating_add(1000);
    }

    /// Port of `ai_path::mustEvade` (`Game.exe` VA `0x503080`, RVA `0x103080`).
    pub fn must_evade(&self, _actor: Option<ActorId>, _a: Vec2, _b: Vec2) -> bool {
        true
    }

    /// Port of `ai_path::ForceRight` (`Game.exe` VA `0x504770`, RVA `0x104770`).
    pub fn force_right(&mut self) {
        for entry in &mut self.evading {
            entry.side = AIEVADE_RIGHT;
        }
    }

    /// Port of `ai_path::isLastNormalWaypoint` (`Game.exe` VA `0x501f90`, RVA `0x101f90`).
    pub fn is_last_normal_waypoint(&self) -> bool {
        if self.nodes.is_empty() || self.node_index < 0 {
            return false;
        }
        (self.node_index as usize).saturating_add(1) == self.nodes.len()
    }

    /// Port of `ai_path::isInCheckpoint` (`Game.exe` VA `0x502680`, RVA `0x102680`).
    pub fn is_in_checkpoint(&self, pos: Vec3, point_2d: Vec2, radius: f32) -> bool {
        if !pos.is_finite() || !point_2d.is_finite() || !radius.is_finite() {
            return false;
        }
        let dx = point_2d.x - pos.x;
        let dz = point_2d.y - pos.z;
        dx * dx + dz * dz < radius * radius
    }

    /// Port of static `ai_path::isInConnection(S_vector, S_vector, S_vector, float, float)`
    /// (`Game.exe` VA `0x501ff0`, RVA `0x101ff0`).
    pub fn is_in_connection_3d(a: Vec3, b: Vec3, pos: Vec3, width_a: f32, width_b: f32) -> bool {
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

        let e0 = (pos.x - a2.x) * (a1.z - a2.z) - (a1.x - a2.x) * (pos.z - a2.z);
        let e1 = (pos.x - a1.x) * (b1.z - a1.z) - (b1.x - a1.x) * (pos.z - a1.z);
        let e2 = (pos.x - b1.x) * (b2.z - b1.z) - (b2.x - b1.x) * (pos.z - b1.z);
        let e3 = (pos.x - b2.x) * (a2.z - b2.z) - (a2.x - b2.x) * (pos.z - b2.z);

        if e0 >= 0.0 {
            !(e1 < 0.0 || e2 < 0.0 || e3 < 0.0)
        } else {
            !(e1 > 0.0 || e2 > 0.0 || e3 > 0.0)
        }
    }

    /// Port of `ai_path::isInConnection(S_vector, S_vector, S_vector2, float, float)`
    /// (`Game.exe` VA `0x502310`, RVA `0x102310`).
    pub fn is_in_connection_2d(
        &self,
        a: Vec3,
        b: Vec3,
        pos: Vec2,
        width_a: f32,
        width_b: f32,
    ) -> bool {
        if !a.is_finite()
            || !b.is_finite()
            || !pos.is_finite()
            || !width_a.is_finite()
            || !width_b.is_finite()
        {
            return false;
        }
        if self.is_in_checkpoint(a, pos, width_a) {
            return true;
        }
        if self.is_in_checkpoint(b, pos, width_b) {
            return true;
        }
        let n = (b - a).cross(WORLD_UP).normalized();
        let oa = n * width_a;
        let a1 = a + oa;
        let a2 = a - oa;
        let ob = n * width_b;
        let b1 = b + ob;
        let b2 = b - ob;

        let e0 = (pos.x - a2.x) * (a1.z - a2.z) - (a1.x - a2.x) * (pos.y - a2.z);
        let e1 = (pos.x - a1.x) * (b1.z - a1.z) - (b1.x - a1.x) * (pos.y - a1.z);
        let e2 = (pos.x - b1.x) * (b2.z - b1.z) - (b2.x - b1.x) * (pos.y - b1.z);
        let e3 = (pos.x - b2.x) * (a2.z - b2.z) - (a2.x - b2.x) * (pos.y - b2.z);

        if e0 >= 0.0 {
            !(e1 < 0.0 || e2 < 0.0 || e3 < 0.0)
        } else {
            !(e1 > 0.0 || e2 > 0.0 || e3 > 0.0)
        }
    }

    /// Port of static `ai_path::areOverlaped` (`Game.exe` VA `0x503880`, RVA `0x103880`).
    pub fn are_overlaped(
        a: Vec3,
        b: Vec3,
        c: Vec3,
        width1: f32,
        width2: f32,
        dist1: f32,
        dist2: f32,
    ) -> bool {
        if !a.is_finite()
            || !b.is_finite()
            || !c.is_finite()
            || !width1.is_finite()
            || !width2.is_finite()
            || !dist1.is_finite()
            || !dist2.is_finite()
        {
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
        if dot < 0.0 {
            let sum = safe_atan_ratio(width1, dist1) + safe_atan_ratio(width2, dist2);
            let turn = core::f32::consts::PI - dot.clamp(-1.0, 1.0).acos();
            if sum - turn >= -0.088 {
                return true;
            }
        }
        false
    }

    /// Port of `ai_path::isInNextConn` (`Game.exe` VA `0x5047a0`, RVA `0x1047a0`).
    pub fn is_in_next_conn(&self, pos: Vec3, world: &impl AiPathWorld) -> bool {
        if self.node_index < 0 || !pos.is_finite() {
            return false;
        }
        let idx = self.node_index as usize;
        if self.nodes.len().saturating_sub(idx) < 2 {
            return false;
        }
        let cur = &self.nodes[idx];
        let next = &self.nodes[idx + 1];
        if cur.web_node == -1 || next.web_node == -1 {
            return Self::is_in_connection_3d(cur.pos, next.pos, pos, cur.width, next.width);
        }
        if cur.web_node < 0 || next.web_node < 0 {
            return false;
        }
        let na = match world.web_node(cur.web_node as usize) {
            Some(node) => node,
            None => return false,
        };
        let nb = match world.web_node(next.web_node as usize) {
            Some(node) => node,
            None => return false,
        };
        Self::is_in_connection_3d(na.pos, nb.pos, pos, na.width_meters(), nb.width_meters())
    }

    /// Port of `ai_path::isTurningNormalNode` (`Game.exe` VA `0x504ba0`, RVA `0x104ba0`).
    pub fn is_turning_normal_node(&self, pos: Vec3) -> bool {
        if !pos.is_finite() || self.node_index < 0 || self.nodes.len() < 3 {
            return false;
        }
        let idx = self.node_index as usize;
        if idx >= self.nodes.len() - 2 {
            return false;
        }
        let a = self.nodes[idx].pos;
        let b = self.nodes[idx + 1].pos;
        let c = self.nodes[idx + 2].pos;
        if !a.is_finite() || !b.is_finite() || !c.is_finite() {
            return false;
        }
        let v1 = Vec2::new(c.x - b.x, c.z - b.z).normalized();
        let v2 = Vec2::new(b.x - a.x, b.z - a.z).normalized();
        let v3 = Vec2::new(a.x - pos.x, a.z - pos.z).normalized();
        let first = angle_to_2(v3, v2);
        let second = angle_to_2(v2, v1);
        second * first < 0.0
    }

    /// Port of `ai_path::TestDetailLines` (`Game.exe` VA `0x504900`, RVA `0x104900`).
    pub fn test_detail_lines(
        &self,
        pos: Vec3,
        width: Vec3,
        dir: Vec3,
        world: &mut impl AiPathWorld,
    ) -> Option<DynamicLineHit> {
        if !pos.is_finite() || !width.is_finite() || !dir.is_finite() {
            return None;
        }
        let d = dir * 0.4;
        let mut p = Vec3::new(pos.x, 0.0, pos.z);

        let mut h = 0.5_f32;
        let mut iter = 0usize;
        while h < 1.5 && iter < MAX_DETAIL_SWEEP_ITERS {
            iter += 1;
            p.y = h + pos.y;
            if let Some(hit) = world.test_line_h_dynamic(p - width, d, DYNCOLLF_UPPER) {
                return Some(hit);
            }
            if let Some(hit) = world.test_line_h_dynamic(p + width, d, DYNCOLLF_UPPER) {
                return Some(hit);
            }
            h += 0.3;
        }

        h = 0.4;
        iter = 0;
        while iter < MAX_DETAIL_SWEEP_ITERS {
            iter += 1;
            p.y = h + pos.y;
            if let Some(hit) = world.test_line_h_dynamic(p - width, d, DYNCOLLF_UPPER) {
                return Some(hit);
            }
            if let Some(hit) = world.test_line_h_dynamic(p + width, d, DYNCOLLF_UPPER) {
                return Some(hit);
            }
            h -= 0.3;
            if h <= 0.2 {
                break;
            }
        }

        h = 1.5;
        iter = 0;
        while iter < MAX_DETAIL_SWEEP_ITERS {
            iter += 1;
            p.y = h + pos.y;
            if let Some(hit) = world.test_line_h_dynamic(p - width, d, DYNCOLLF_UPPER) {
                return Some(hit);
            }
            if let Some(hit) = world.test_line_h_dynamic(p + width, d, DYNCOLLF_UPPER) {
                return Some(hit);
            }
            h += 0.3;
            if h >= 1.8 {
                break;
            }
        }

        None
    }

    /// Port of `ai_path::GetSegments` (`Game.exe` VA `0x503090`, RVA `0x103090`).
    pub fn get_segments(&mut self, index: u32, find: bool, world: &mut impl AiPathWorld) {
        self.special = None;
        let seg_count = world.num_segments().min(MAX_SEGMENT_SCAN);
        for seg_idx in 0..seg_count {
            let contains = match world.segment_indexes(seg_idx) {
                Some(indexes) => exist_index_sorted(indexes, index),
                None => false,
            };
            if !contains {
                continue;
            }
            let num_specials = world
                .segment_num_specials(seg_idx)
                .min(MAX_SPECIALS_PER_SEGMENT);
            for spec_idx in 0..num_specials {
                let (spec_type, actor_special) = match world.segment_special(seg_idx, spec_idx) {
                    Some(entry) => entry,
                    None => continue,
                };
                if spec_type != CHECK_SPECIAL_ACTOR {
                    continue;
                }
                let special_data = match actor_special {
                    Some(data) => data,
                    None => continue,
                };
                self.special = Some(CheckSegSpecialRef {
                    segment_index: seg_idx,
                    special_index: spec_idx,
                });
                if find {
                    let act = match special_data.actor {
                        Some(existing) => existing,
                        None => match world.find_actor_by_name(&special_data.name) {
                            Some(resolved) => {
                                world.set_segment_special_actor(seg_idx, spec_idx, resolved);
                                resolved
                            }
                            None => {
                                self.special = None;
                                continue;
                            }
                        },
                    };
                    if let Some(wn) = world.web_node(index as usize) {
                        let d = wn.pos - world.actor_world_pos(act);
                        if d.is_finite()
                            && special_data.radius.is_finite()
                            && d.square() < special_data.radius * special_data.radius
                        {
                            return;
                        }
                    }
                    self.special = None;
                }
            }
        }
    }

    fn apply_normal_waypoint_target(&mut self, idx: usize, world: &impl AiPathWorld) {
        let node = match self.nodes.get(idx) {
            Some(n) => *n,
            None => return,
        };
        match node.node_type {
            AIPATHNODE_STRAIGHT => {
                let half = (node.right - node.left) * 0.5;
                self.node_pos = node.left + half;
                self.target = node.pos;
                self.reach_sq = half.square();
                self.state = AIPATH_NORMAL;
            }
            AIPATHNODE_CORNER_LEFT | AIPATHNODE_CORNER_RIGHT => {
                if node.web_node >= 0 {
                    if let Some(wn) = world.web_node(node.web_node as usize) {
                        self.node_pos = wn.pos;
                        self.target = node.pos;
                        let r = wn.width_meters();
                        self.reach_sq = r * r;
                        self.state = AIPATH_NORMAL;
                        return;
                    }
                }
                self.node_pos = node.pos;
                self.target = node.pos;
                self.reach_sq = node.width * node.width;
                self.state = AIPATH_NORMAL;
            }
            _ => {}
        }
    }

    /// Port of `ai_path::GetNextNormalWaypoint` (`Game.exe` VA `0x5019d0`, RVA `0x1019d0`).
    pub fn get_next_normal_waypoint(
        &mut self,
        pos: Vec3,
        find: bool,
        world: &mut impl AiPathWorld,
    ) {
        let n = self.nodes.len();
        if n > 0 {
            let last_idx = (n - 1).min(i32::MAX as usize) as i32;
            if self.node_index < last_idx {
                self.node_index = if self.node_index < -1 {
                    0
                } else {
                    self.node_index.saturating_add(1)
                };
                if self.is_in_next_conn(pos, world) {
                    self.node_index = self.node_index.saturating_add(1);
                }
                let idx = self.node_index as usize;
                if let Some(node) = self.nodes.get(idx) {
                    let web_node_u32 = node.web_node as u32;
                    self.get_segments(web_node_u32, find, world);
                    self.apply_normal_waypoint_target(idx, world);
                    return;
                }
            }
            self.nodes.clear();
            self.node_index = -1;
            self.special = None;
        }
        self.state = AIPATH_END;
    }

    /// Port of `ai_path::GetNormalWaypoint` (`Game.exe` VA `0x501c60`, RVA `0x101c60`).
    pub fn get_normal_waypoint(&mut self, pos: Vec3, world: &impl AiPathWorld) {
        let n = self.nodes.len();
        if n > 0 {
            let max_len = n.min(i32::MAX as usize) as i32;
            if self.node_index >= 0 && self.node_index < max_len {
                if self.is_in_next_conn(pos, world) {
                    self.node_index = self.node_index.saturating_add(1);
                }
                let idx = self.node_index as usize;
                if idx < n {
                    self.apply_normal_waypoint_target(idx, world);
                    return;
                }
            }
            self.nodes.clear();
            self.node_index = -1;
        }
        self.state = AIPATH_END;
    }

    /// Port of `ai_path::GetNextSpecWaypoint` (`Game.exe` VA `0x501ef0`, RVA `0x101ef0`).
    pub fn get_next_spec_waypoint(&mut self, _pos: Vec3) {
        let n = self.specnodes.len();
        if n > 0 {
            let last_idx = (n - 1).min(i32::MAX as usize) as i32;
            if self.spec_index < last_idx {
                self.spec_index = if self.spec_index < -1 {
                    0
                } else {
                    self.spec_index.saturating_add(1)
                };
                if let Some(spec) = self.specnodes.get(self.spec_index as usize) {
                    self.target = spec.pos;
                    self.state = AIPATH_SPECIAL;
                    return;
                }
            }
            self.specnodes.clear();
            self.spec_index = -1;
        }
        self.state = AIPATH_END;
    }

    /// Port of `ai_path::UpdateSpec` (`Game.exe` VA `0x5010a0`, RVA `0x1010a0`).
    pub fn update_spec(
        &mut self,
        pos: Vec3,
        force: bool,
        act: ActorId,
        world: &mut impl AiPathWorld,
    ) -> i32 {
        if self.nodes.is_empty()
            || self.node_index < 0
            || (self.node_index as usize) >= self.nodes.len()
        {
            self.node_index = -1;
            self.spec_index = -1;
            self.specnodes.clear();
            return UPDATESPEC_NORMAL;
        }
        if !force && self.search_time > world.game_time() {
            return UPDATESPEC_WAIT;
        }
        self.specnodes.clear();
        self.spec_index = -1;

        if self.nodes.len() == 1 {
            self.spec_found = false;
            let dir = self.nodes[0].pos - pos;
            self.get_spec_node_c(pos, dir, act, 0, None, world);
            self.search_time = world.game_time().saturating_add(1000);
            self.try_open_obstacle_door(act, world);
            if self.state == AIPATH_BLOCKED {
                return UPDATESPEC_END;
            }
            if !self.specnodes.is_empty() {
                return UPDATESPEC_SPECIAL;
            }
            return UPDATESPEC_NORMAL;
        }

        let idx = self.node_index as usize;
        if self.node_index != 0 && self.nodes[idx].web_node != -1 {
            world.dyn_set_next_coll_owner_none();
            self.spec_found = false;
            let dir = self.nodes[idx].pos - pos;
            let side = dir.cross(WORLD_UP);
            let normal = dir.cross(side).normalized();
            let plane = Plane::new(normal, -normal.dot(pos));
            self.get_spec_node_a(pos, dir, plane, act, 0, None, world);
            self.search_time = world.game_time().saturating_add(1000);
            self.try_open_obstacle_door(act, world);
            if self.state == AIPATH_BLOCKED {
                return UPDATESPEC_END;
            }
            world.dyn_set_next_coll_owner_none();
            self.search_time = world.game_time().saturating_add(1000);
            if !self.specnodes.is_empty() {
                return UPDATESPEC_SPECIAL;
            }
            self.obstacle = None;
            return UPDATESPEC_NORMAL;
        }

        self.spec_found = false;
        let dir = self.nodes[idx].pos - pos;
        let side = dir.cross(WORLD_UP);
        let normal = dir.cross(side).normalized();
        let plane = Plane::new(normal, -normal.dot(pos));
        self.get_spec_node_b(pos, dir, plane, act, 0, None, world);
        self.search_time = world.game_time().saturating_add(1000);
        self.try_open_obstacle_door(act, world);
        if self.state == AIPATH_BLOCKED {
            return UPDATESPEC_END;
        }
        if !self.specnodes.is_empty() {
            return UPDATESPEC_SPECIAL;
        }
        UPDATESPEC_NORMAL
    }

    fn try_open_obstacle_door(&mut self, act: ActorId, world: &mut impl AiPathWorld) {
        if let Some(obs) = self.obstacle {
            if world.actor_type(obs) == ACTOR_DOOR && world.actor_type(act) == ACTOR_ENTITY {
                self.search_time = world.game_time().saturating_add(200);
                if let Some(door) = world.door_info(obs) {
                    if door.state == DOOR_STATE_CLOSED {
                        world.set_door_state(obs, DOOR_STATE_OPENING, act, true, true);
                    }
                }
                self.obstacle = None;
            }
        }
    }

    /// Port of `ai_path::Tick` (`Game.exe` VA `0x5026c0`, RVA `0x1026c0`).
    pub fn tick(
        &mut self,
        time: u32,
        human: ActorId,
        mut run: bool,
        mut turning: bool,
        world: &mut impl AiPathWorld,
    ) {
        let pos = world.actor_world_pos(human);
        let _dir = world.actor_world_dir(human);
        if self.walk_only {
            run = false;
        }
        match self.state {
            AIPATH_NORMAL => {
                let mut reached = false;
                let last = self.is_last_normal_waypoint();
                if !last {
                    let d = pos - self.node_pos;
                    if d.is_finite() && self.reach_sq > d.x * d.x + d.y * d.y + d.z * d.z {
                        reached = true;
                    }
                }
                if !turning && !last && self.is_turning_normal_node(pos) {
                    turning = true;
                }
                if !reached
                    && world.human_move_to(
                        human,
                        self.target,
                        time,
                        run,
                        self.stuck_count,
                        last,
                        turning,
                    )
                {
                    return;
                }
            }
            AIPATH_SPECIAL => {
                let mut reached = false;
                if !self.is_last_normal_waypoint() {
                    let d = pos - self.node_pos;
                    if d.is_finite() && self.reach_sq > d.x * d.x + d.y * d.y + d.z * d.z {
                        reached = true;
                    }
                }
                if !reached {
                    if self.spec_index >= 0 {
                        if let Some(node) = self.specnodes.get(self.spec_index as usize).copied() {
                            let now = world.game_time();
                            if let Some(act) = node.actor {
                                match world.actor_type(act) {
                                    ACTOR_CAR => {
                                        world.ghost_add(
                                            human,
                                            act,
                                            node.coll,
                                            now.saturating_add(500),
                                            0.09,
                                        );
                                    }
                                    ACTOR_DOOR => {
                                        world.ghost_add(
                                            human,
                                            act,
                                            node.coll,
                                            now.saturating_add(800),
                                            0.25,
                                        );
                                    }
                                    ACTOR_ENTITY => {
                                        world.ghost_add_human(
                                            human,
                                            act,
                                            now.saturating_add(2000),
                                            1.0,
                                        );
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                    if world.human_move_to(
                        human,
                        self.target,
                        time,
                        run,
                        self.stuck_count,
                        false,
                        true,
                    ) {
                        return;
                    }
                    if !self.is_in_next_conn(pos, world) {
                        self.get_next_spec_waypoint(pos);
                        if self.state == AIPATH_END {
                            match self.update_spec(pos, true, human, world) {
                                UPDATESPEC_NORMAL => self.get_normal_waypoint(pos, world),
                                UPDATESPEC_SPECIAL => self.get_next_spec_waypoint(pos),
                                _ => {}
                            }
                        }
                        return;
                    }
                }
            }
            _ => return,
        }

        self.get_next_normal_waypoint(pos, false, world);
        if self.state == AIPATH_NORMAL
            && self.update_spec(pos, true, human, world) == UPDATESPEC_SPECIAL
        {
            self.get_next_spec_waypoint(pos);
        }
    }

    /// Port of `ai_path::Update` (`Game.exe` VA `0x5029f0`, RVA `0x1029f0`).
    pub fn update(&mut self, act: ActorId, world: &mut impl AiPathWorld) {
        if self.state == AIPATH_BLOCKED || self.state == AIPATH_FAILED {
            return;
        }
        let pos = world.actor_world_pos(act);
        if self.walk_only && self.stuck_count == 0 {
            self.walk_only = false;
        }
        if world.actor_type(act) == ACTOR_ENTITY {
            let ratio = world.entity_move_ratio(act);
            if ratio > 0.5 {
                if ratio > 0.9 {
                    self.stuck_count = 0;
                }
                if self.stuck_count > 0 {
                    self.stuck_count -= 1;
                }
            } else if ratio < 0.1 {
                self.stuck_count = self.stuck_count.saturating_add(3);
            } else {
                self.stuck_count = self.stuck_count.saturating_add(1);
            }

            if self.stuck_count >= 5 && world.entity_move_coll(act).is_some() {
                let dir = world.actor_world_dir(act);
                let from = pos - dir * 0.2;
                world.dyn_set_next_coll_owner_actor(Some(act));
                let hit = world.test_sphere_b(from, dir, 0.2, DYNCOLLF_UPPER, 0);
                world.set_entity_move_coll(act, hit);
                world.dyn_set_next_coll_owner_none();
            }

            if let Some(coll) = world.entity_move_coll(act) {
                if (coll.flags & COLLHF_DYNAMIC) != 0 {
                    self.walk_only = true;
                    if let Some(owner) = coll.owner {
                        if self.stuck_count > 10 {
                            self.force_right();
                        }
                        match world.actor_type(owner) {
                            ACTOR_ENTITY => {
                                if self.stuck_count > 25 {
                                    world.send_entity_event(owner, act, ENTITY_EVENT_STEP_AWAY);
                                    self.stuck_count = 0;
                                }
                                if self.stuck_count > 100 {
                                    world.send_entity_event(act, owner, ENTITY_EVENT_AVOID);
                                    self.stuck_count = 0;
                                    let until = world.game_time().saturating_add(1000);
                                    world.ghost_add_human(act, owner, until, 1.0);
                                    return;
                                }
                            }
                            ACTOR_PLAYER | ACTOR_DOG => {
                                if self.stuck_count > 100 {
                                    world.send_entity_event(act, owner, ENTITY_EVENT_AVOID);
                                    self.stuck_count = 0;
                                    return;
                                }
                            }
                            ACTOR_DOOR => {
                                if self.stuck_count > 0 {
                                    if let Some(door) = world.door_info(owner) {
                                        if door.state == DOOR_STATE_CLOSED {
                                            world.entity_use_actor(act, owner, HUMAN_USE_OUT, 0, 0);
                                        }
                                    }
                                    self.stuck_count = 0;
                                    return;
                                }
                            }
                            ACTOR_CAR => {
                                if self.stuck_count > 50 {
                                    self.stuck_count = 0;
                                    let until = world.game_time().saturating_add(1000);
                                    world.ghost_add(act, owner, Some(coll.coll_id), until, 0.09);
                                }
                            }
                            _ => {
                                if self.stuck_count > 5 && world.entity_do_climb(act) {
                                    self.stuck_count = 0;
                                } else if self.stuck_count > 50 {
                                    self.state = AIPATH_FAILED;
                                }
                            }
                        }
                    }
                } else if self.stuck_count > 15 {
                    self.walk_only = true;
                    if world.entity_move_coll(act).is_some() {
                        if world.entity_do_climb(act) {
                            return;
                        }
                        world.entity_add_strafe_him_job(act, 0, 0);
                        return;
                    }
                    self.stuck_count = 0;
                }
            }

            let d = pos - self.last_pos;
            if d.is_finite() && d.square() > 4.0 && !self.last_pos.is_null() {
                self.state = AIPATH_FAILED;
                return;
            }
            self.last_pos = world.actor_world_pos(act);
        }

        let _dir = world.actor_world_dir(act);
        match self.update_spec(pos, false, act, world) {
            UPDATESPEC_NORMAL => self.get_normal_waypoint(pos, world),
            UPDATESPEC_SPECIAL => self.get_next_spec_waypoint(pos),
            _ => {}
        }
    }

    // --- Internal obstacle-avoidance helpers backing `UpdateSpec` (`GetSpecNodeA/B/C`) ---

    fn probe_dynamic_pair(
        &self,
        from: Vec3,
        side: Vec3,
        to: Vec3,
        act: ActorId,
        act2: Option<ActorId>,
        world: &mut impl AiPathWorld,
    ) -> (Option<DynamicLineHit>, Option<DynamicLineHit>) {
        match world.actor_type(act) {
            ACTOR_ENTITY | ACTOR_DOG => world.dyn_set_next_coll_owner_actor(Some(act)),
            _ => {}
        }
        let (mut obj, mut obj2) = if self.stuck_count > 20 {
            let hit = self.test_detail_lines(from, side, to, world);
            (hit, hit)
        } else {
            let filter = |hit: Option<DynamicLineHit>| -> Option<DynamicLineHit> {
                match hit {
                    Some(h) if h.owner.is_some() && h.owner == act2 => None,
                    other => other,
                }
            };
            let lift_hi = Vec3::new(0.0, 0.75, 0.0);
            let mut h1 =
                filter(world.test_line_h_dynamic(from + side + lift_hi, to, DYNCOLLF_UPPER));
            let mut h2 =
                filter(world.test_line_h_dynamic(from - side + lift_hi, to, DYNCOLLF_UPPER));
            if h1.is_none() && h2.is_none() {
                let lift_lo = Vec3::new(0.0, 0.25, 0.0);
                h1 = filter(world.test_line_h_dynamic(from + side + lift_lo, to, DYNCOLLF_UPPER));
                h2 = filter(world.test_line_h_dynamic(from - side + lift_lo, to, DYNCOLLF_UPPER));
            }
            (h1, h2)
        };
        world.dyn_set_next_coll_owner_none();
        if obj.is_none() && obj2.is_none() {
            obj = None;
            obj2 = None;
        }
        (obj, obj2)
    }

    /// Handle a door hit on one of the shoulder probe lines.
    /// Returns `true` if the enclosing `get_spec_node_*` should return immediately.
    fn check_door_hit(
        &mut self,
        hit_slot: &mut Option<DynamicLineHit>,
        from: Vec3,
        act: ActorId,
        max_dist_sq: f32,
        world: &impl AiPathWorld,
    ) -> bool {
        let hit = match *hit_slot {
            Some(h) => h,
            None => return false,
        };
        let door_id = match hit.owner {
            Some(owner) if world.actor_type(owner) == ACTOR_DOOR => owner,
            _ => return false,
        };
        let door = match world.door_info(door_id) {
            Some(info) => info,
            None => return false,
        };
        if door.state != DOOR_STATE_OPEN {
            *hit_slot = None;
        }
        if door.state == DOOR_STATE_CLOSED {
            if world.actor_type(act) == ACTOR_DOG {
                self.block_current_node(world.game_time().saturating_add(30_000));
                return true;
            }
            let dx = from.x - door.world_pos.x;
            let dz = from.z - door.world_pos.z;
            if dx * dx + dz * dz < max_dist_sq {
                self.obstacle = Some(door_id);
                if !door.locked {
                    return true;
                }
                self.block_current_node(world.game_time().saturating_add(30_000));
                return true;
            }
        }
        false
    }

    fn block_current_node(&mut self, unblock_time: u32) {
        let web_node = if self.node_index >= 0 {
            self.nodes
                .get(self.node_index as usize)
                .map_or(0, |n| n.web_node as u32)
        } else {
            0
        };
        self.state = AIPATH_BLOCKED;
        self.blocked.node = web_node;
        self.blocked.blocked_node = web_node;
        self.blocked.conn = BLOCKED_CON_NODE;
        self.blocked.time = unblock_time;
    }

    fn collect_obstacle_bounds(
        &self,
        from: Vec3,
        obj: DynamicLineHit,
        obj2: Option<DynamicLineHit>,
        world: &impl AiPathWorld,
    ) -> Option<(DynamicLineHit, Vec<Vec2>, f32)> {
        let mut pts = Vec::new();
        let chosen = if let Some(h2) = obj2 {
            if obj.coll_id != h2.coll_id {
                if let Some(obs) = self.obstacle {
                    for ev in &self.evading {
                        if ev.actor == Some(obs) {
                            let pick = if ev.side == AIEVADE_LEFT { obj } else { h2 };
                            let _ =
                                world.append_bound_points_2d(pick.owner, pick.frame_id, &mut pts);
                        }
                    }
                }
                let d1 = (obj.hit_pos - from).square();
                let d2 = (h2.hit_pos - from).square();
                if d1 < d2 {
                    obj
                } else {
                    h2
                }
            } else {
                obj
            }
        } else {
            obj
        };
        let ok = world.append_bound_points_2d(chosen.owner, chosen.frame_id, &mut pts);
        if !ok || pts.is_empty() {
            return None;
        }
        let oy = world.frame_world_pos(chosen.frame_id).y;
        Some((chosen, pts, oy))
    }

    fn find_extreme_corners(from2: Vec2, ndir: Vec2, pts: &[Vec2]) -> Option<(usize, usize)> {
        let mut min_ang = 666.0_f32;
        let mut max_ang = -666.0_f32;
        let mut min_i = 0usize;
        let mut max_i = 0usize;
        let mut found = false;
        for (i, &pt) in pts.iter().enumerate() {
            let d = pt - from2;
            let len = d.magnitude();
            if len <= 0.3 || !len.is_finite() {
                continue;
            }
            let dn = Vec2::new(d.x / len, d.y / len);
            let ang = angle_to_2(ndir, dn);
            if ang <= min_ang {
                min_ang = ang;
                min_i = i;
                found = true;
            }
            if ang >= max_ang {
                max_ang = ang;
                max_i = i;
                found = true;
            }
        }
        if found {
            Some((min_i, max_i))
        } else {
            None
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn select_unblocked_corner(
        &mut self,
        owner: Option<ActorId>,
        from2: Vec2,
        to2: Vec2,
        pts: &[Vec2],
        min_i: usize,
        max_i: usize,
        depth: u32,
        prefer_max_on_tie: bool,
        world: &impl AiPathWorld,
    ) -> (usize, bool) {
        let game_time = world.game_time();
        if let Some(oa) = owner {
            if let Some(ev) = self.evading.iter_mut().find(|e| e.actor == Some(oa)) {
                if ev.time == game_time && ev.depth < depth {
                    ev.side = if ev.side == AIEVADE_LEFT {
                        AIEVADE_RIGHT
                    } else {
                        AIEVADE_LEFT
                    };
                }
                let sel = if ev.side == AIEVADE_LEFT {
                    max_i
                } else {
                    min_i
                };
                return (sel, true);
            }
        }

        if let Some(oa) = owner {
            if world.actor_type(oa) == ACTOR_CAR {
                let pa = world.actor_world_pos(oa);
                let ra = world.car_bsphere_radius(oa);
                let matched_side = self.evading.iter().find_map(|ev| {
                    let other = ev.actor?;
                    if world.actor_type(other) != ACTOR_CAR {
                        return None;
                    }
                    let pb = world.actor_world_pos(other);
                    let rb = world.car_bsphere_radius(other);
                    let dist = (pb - pa).magnitude() - ra - rb;
                    if dist < 0.0 {
                        Some(ev.side)
                    } else {
                        None
                    }
                });
                if let Some(side) = matched_side {
                    let (sel, chosen_side) = if side == AIEVADE_LEFT {
                        (max_i, AIEVADE_LEFT)
                    } else {
                        (min_i, AIEVADE_RIGHT)
                    };
                    self.push_evading_bounded(AiActorEvading {
                        time: game_time,
                        depth,
                        side: chosen_side,
                        actor: Some(oa),
                    });
                    return (sel, true);
                }
            }
        }

        let mut sel = min_i;
        if depth == 0 {
            let end = from2 + to2;
            let dmax = (end - pts[max_i]).magnitude();
            let dmin = (end - pts[min_i]).magnitude();
            let pick_max = if prefer_max_on_tie {
                dmax - dmin <= 0.0
            } else {
                dmax - dmin < 0.0
            };
            if pick_max {
                sel = max_i;
            }
        }
        (sel, false)
    }

    fn record_evading(
        &mut self,
        owner: Option<ActorId>,
        sel: usize,
        max_i: usize,
        depth: u32,
        game_time: u32,
    ) {
        if let Some(oa) = owner {
            if !self.evading.iter().any(|e| e.actor == Some(oa)) {
                let side = if sel != max_i {
                    AIEVADE_RIGHT
                } else {
                    AIEVADE_LEFT
                };
                self.push_evading_bounded(AiActorEvading {
                    time: game_time,
                    depth,
                    side,
                    actor: Some(oa),
                });
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn get_spec_node_a(
        &mut self,
        from: Vec3,
        to: Vec3,
        plane: Plane,
        act: ActorId,
        depth: u32,
        act2: Option<ActorId>,
        world: &mut impl AiPathWorld,
    ) {
        if depth > MAX_SPEC_DEPTH || !from.is_finite() || !to.is_finite() {
            return;
        }
        let side = to.cross(WORLD_UP);
        let len = side.magnitude();
        if len <= 0.001 || !len.is_finite() {
            return;
        }
        let side = side * (0.24 / len);

        let (mut obj, mut obj2) = self.probe_dynamic_pair(from, side, to, act, act2, world);
        if self.check_door_hit(&mut obj, from, act, 9.0, world) {
            return;
        }
        if self.check_door_hit(&mut obj2, from, act, 9.0, world) {
            return;
        }
        let first = match obj {
            Some(h) => h,
            None => match obj2 {
                Some(h) => {
                    obj2 = None;
                    h
                }
                None => return,
            },
        };
        let (chosen, pts, _oy) = match self.collect_obstacle_bounds(from, first, obj2, world) {
            Some(res) => res,
            None => return,
        };
        let from2 = Vec2::new(from.x, from.z);
        let to2 = Vec2::new(to.x, to.z);
        let ndir = to2.normalized();
        if !self.must_evade(chosen.owner, from2, to2) {
            return;
        }
        let (min_i, max_i) = match Self::find_extreme_corners(from2, ndir, &pts) {
            Some(pair) => pair,
            None => return,
        };

        let idx = self.node_index as usize;
        let prev_wn_idx = idx
            .checked_sub(1)
            .and_then(|pi| self.nodes.get(pi))
            .map(|n| n.web_node)
            .unwrap_or(-1);
        let cur_wn_idx = self.nodes.get(idx).map(|n| n.web_node).unwrap_or(-1);
        let prev_wn = if prev_wn_idx >= 0 {
            world.web_node(prev_wn_idx as usize)
        } else {
            None
        };
        let cur_wn = if cur_wn_idx >= 0 {
            world.web_node(cur_wn_idx as usize)
        } else {
            None
        };

        let mut blk_max = false;
        let mut blk_min = false;
        if let (Some(prev), Some(cur)) = (&prev_wn, &cur_wn) {
            if !self.is_in_connection_2d(
                prev.pos,
                cur.pos,
                pts[max_i],
                prev.width_meters(),
                cur.width_meters(),
            ) {
                let dv = Vec3::new(pts[max_i].x, from.y + 0.5, pts[max_i].y) - from;
                if world.test_line_h_static(from, dv, 0) {
                    blk_max = true;
                }
            }
            if !self.is_in_connection_2d(
                prev.pos,
                cur.pos,
                pts[min_i],
                prev.width_meters(),
                cur.width_meters(),
            ) {
                let dv = Vec3::new(pts[min_i].x, from.y + 0.5, pts[min_i].y) - from;
                if world.test_line_h_static(from, dv, 0) {
                    blk_min = true;
                }
            }
        }

        let (sel, already_recorded) = if blk_max {
            if blk_min {
                let mut delay = 10_000_u32;
                if let Some(oa) = chosen.owner {
                    if world.actor_type(oa) == ACTOR_ENTITY {
                        world.send_entity_event(oa, act, ENTITY_EVENT_STEP_AWAY);
                        delay = 1000;
                    }
                }
                self.state = AIPATH_BLOCKED;
                self.blocked.time = 0;
                self.blocked.node = prev_wn_idx as u32;
                self.blocked.blocked_node = cur_wn_idx as u32;
                if let Some(prev) = prev_wn {
                    if let Some(conn_idx) = prev
                        .conn_nodes
                        .iter()
                        .position(|&c| c == self.blocked.blocked_node)
                    {
                        self.blocked.conn = conn_idx as u32;
                        self.blocked.time = world.game_time().saturating_add(delay);
                    }
                }
                return;
            }
            (min_i, false)
        } else if blk_min {
            (max_i, false)
        } else {
            self.select_unblocked_corner(
                chosen.owner,
                from2,
                to2,
                &pts,
                min_i,
                max_i,
                depth,
                false,
                world,
            )
        };

        if !already_recorded {
            self.record_evading(chosen.owner, sel, max_i, depth, world.game_time());
        }

        let w = Vec3::new(
            pts[sel].x,
            plane.solve_y(pts[sel].x, pts[sel].y, from.y),
            pts[sel].y,
        );
        let dv = w - from;
        self.obstacle = chosen.owner;
        self.obstacle_corner = sel as i32;
        if let Some(oa) = chosen.owner {
            if world.actor_has_frame(oa) {
                self.obstacle_pos = world.actor_world_pos(oa);
            }
        }
        self.get_spec_node_a(from, dv, plane, act, depth + 1, chosen.owner, world);
        if self.spec_found {
            return;
        }
        self.push_specnode_bounded(AiPathSpecNode {
            pos: w,
            unknown_c: 1,
            actor: chosen.owner,
            coll: Some(chosen.coll_id),
        });
        self.spec_found = true;
    }

    #[allow(clippy::too_many_arguments)]
    fn get_spec_node_b(
        &mut self,
        from: Vec3,
        to: Vec3,
        plane: Plane,
        act: ActorId,
        depth: u32,
        act2: Option<ActorId>,
        world: &mut impl AiPathWorld,
    ) {
        if depth > MAX_SPEC_DEPTH || !from.is_finite() || !to.is_finite() {
            return;
        }
        let side = to.cross(WORLD_UP);
        let len = side.magnitude();
        if len < 0.001 || !len.is_finite() {
            return;
        }
        let side = side * (0.24 / len);

        let (mut obj, mut obj2) = self.probe_dynamic_pair(from, side, to, act, act2, world);
        if self.check_door_hit(&mut obj, from, act, 9.0, world) {
            return;
        }
        if self.check_door_hit(&mut obj2, from, act, 2.25, world) {
            return;
        }
        let first = match obj {
            Some(h) => h,
            None => match obj2 {
                Some(h) => {
                    obj2 = None;
                    h
                }
                None => return,
            },
        };
        let (chosen, pts, hit_y) = match self.collect_obstacle_bounds(from, first, obj2, world) {
            Some(res) => res,
            None => return,
        };
        let from2 = Vec2::new(from.x, from.z);
        let to2 = Vec2::new(to.x, to.z);
        let dir2 = to2.normalized();
        if !self.must_evade(chosen.owner, from2, to2) {
            return;
        }
        let (imin, imax) = match Self::find_extreme_corners(from2, dir2, &pts) {
            Some(pair) => pair,
            None => return,
        };

        let ey = hit_y + 0.5;
        let blocked_a =
            world.test_line_h_static(from, Vec3::new(pts[imax].x, ey, pts[imax].y) - from, 0);
        let blocked_b =
            world.test_line_h_static(from, Vec3::new(pts[imin].x, ey, pts[imin].y) - from, 0);

        let (idx, already_recorded) = if blocked_a {
            if blocked_b {
                let mut delay = 10_000_u32;
                if let Some(oa) = chosen.owner {
                    if world.actor_type(oa) == ACTOR_ENTITY {
                        world.send_entity_event(oa, act, ENTITY_EVENT_STEP_AWAY);
                        delay = 1000;
                    }
                }
                self.state = AIPATH_BLOCKED;
                self.blocked.time = 0;
                if self.node_index == 0 {
                    if let Some(n0) = self.nodes.first() {
                        self.blocked.node = n0.web_node as u32;
                        self.blocked.blocked_node = n0.web_node as u32;
                        self.blocked.conn = BLOCKED_CON_NODE;
                        self.blocked.time = world.game_time().saturating_add(delay);
                    }
                }
            }
            (imin, false)
        } else if blocked_b {
            (imax, false)
        } else {
            self.select_unblocked_corner(
                chosen.owner,
                from2,
                to2,
                &pts,
                imin,
                imax,
                depth,
                false,
                world,
            )
        };

        if !already_recorded {
            self.record_evading(chosen.owner, idx, imax, depth, world.game_time());
        }

        let corner = Vec3::new(
            pts[idx].x,
            plane.solve_y(pts[idx].x, pts[idx].y, from.y),
            pts[idx].y,
        );
        self.obstacle = chosen.owner;
        self.obstacle_corner = idx as i32;
        let dir = corner - from;
        if let Some(oa) = chosen.owner {
            if world.actor_has_frame(oa) {
                self.obstacle_pos = world.actor_world_pos(oa);
            }
        }
        self.get_spec_node_b(from, dir, plane, act, depth + 1, chosen.owner, world);
        if self.spec_found {
            return;
        }
        self.push_specnode_bounded(AiPathSpecNode {
            pos: corner,
            unknown_c: 1,
            actor: chosen.owner,
            coll: Some(chosen.coll_id),
        });
        self.spec_found = true;
    }

    fn get_spec_node_c(
        &mut self,
        from: Vec3,
        to: Vec3,
        act: ActorId,
        depth: u32,
        act2: Option<ActorId>,
        world: &mut impl AiPathWorld,
    ) {
        if depth > MAX_SPEC_DEPTH || !from.is_finite() || !to.is_finite() {
            return;
        }
        let side = to.cross(WORLD_UP);
        let len = side.magnitude();
        if len < 0.001 || !len.is_finite() {
            return;
        }
        let side = side * (0.24 / len);

        let (mut obj, mut obj2) = self.probe_dynamic_pair(from, side, to, act, act2, world);
        if self.check_door_hit(&mut obj, from, act, 2.25, world) {
            return;
        }
        if self.check_door_hit(&mut obj2, from, act, 2.25, world) {
            return;
        }
        let first = match obj {
            Some(h) => h,
            None => match obj2 {
                Some(h) => {
                    obj2 = None;
                    h
                }
                None => return,
            },
        };
        let (chosen, pts, obj_y) = match self.collect_obstacle_bounds(from, first, obj2, world) {
            Some(res) => res,
            None => return,
        };
        let from2 = Vec2::new(from.x, from.z);
        let to2 = Vec2::new(to.x, to.z);
        let dir2 = to2.normalized();
        if !self.must_evade(chosen.owner, from2, to2) {
            return;
        }
        let (min_idx, max_idx) = match Self::find_extreme_corners(from2, dir2, &pts) {
            Some(pair) => pair,
            None => return,
        };

        let mut max_blocked = false;
        let mut min_blocked = false;
        let n0_web = self.nodes.first().map(|n| n.web_node).unwrap_or(-1);
        if n0_web >= 0 {
            if let Some(wnode) = world.web_node(n0_web as usize) {
                let rad = wnode.width_meters();
                if !self.is_in_checkpoint(wnode.pos, pts[max_idx], rad) {
                    let pt = Vec3::new(pts[max_idx].x, obj_y + 0.5, pts[max_idx].y);
                    if world.test_line_h_static(from, pt - from, 0) {
                        max_blocked = true;
                    }
                }
                if !self.is_in_checkpoint(wnode.pos, pts[min_idx], rad) {
                    let pt = Vec3::new(pts[min_idx].x, obj_y + 0.5, pts[min_idx].y);
                    if world.test_line_h_static(from, pt - from, 0) {
                        min_blocked = true;
                    }
                }
            }
        }

        let (idx, already_recorded) = if max_blocked {
            if !min_blocked {
                (min_idx, false)
            } else {
                let mut delay = 15_000_u32;
                if let Some(oa) = chosen.owner {
                    if world.actor_type(oa) == ACTOR_ENTITY {
                        world.send_entity_event(oa, act, ENTITY_EVENT_STEP_AWAY);
                        delay = 1000;
                    }
                }
                self.state = AIPATH_BLOCKED;
                self.blocked.node = n0_web as u32;
                self.blocked.blocked_node = n0_web as u32;
                self.blocked.conn = BLOCKED_CON_NODE;
                self.blocked.time = world.game_time().saturating_add(delay);
                return;
            }
        } else if min_blocked {
            (max_idx, false)
        } else {
            self.select_unblocked_corner(
                chosen.owner,
                from2,
                to2,
                &pts,
                min_idx,
                max_idx,
                depth,
                true,
                world,
            )
        };

        if !already_recorded {
            self.record_evading(chosen.owner, idx, max_idx, depth, world.game_time());
        }

        let np = Vec3::new(pts[idx].x, from.y, pts[idx].y);
        let dir = np - from;
        self.obstacle = chosen.owner;
        self.obstacle_corner = idx as i32;
        let spos = Vec3::new(np.x, np.y - 0.3, np.z);
        if let Some(oa) = chosen.owner {
            if world.actor_has_frame(oa) {
                self.obstacle_pos = world.actor_world_pos(oa);
            }
        }
        self.get_spec_node_c(from, dir, act, depth + 1, chosen.owner, world);
        if self.spec_found {
            return;
        }
        self.push_specnode_bounded(AiPathSpecNode {
            pos: spos,
            unknown_c: 1,
            actor: chosen.owner,
            coll: Some(chosen.coll_id),
        });
        self.spec_found = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Clone, Debug)]
    struct MockSegment {
        indexes: Vec<u32>,
        specials: Vec<(u32, Option<CheckSegSpecialActor>)>,
    }

    #[derive(Default)]
    struct MockWorld {
        time: u32,
        web_nodes: HashMap<usize, WebNodeInfo>,
        actor_types: HashMap<ActorId, u32>,
        actor_pos: HashMap<ActorId, Vec3>,
        actor_dir: HashMap<ActorId, Vec3>,
        frame_pos: HashMap<FrameId, Vec3>,
        car_radii: HashMap<ActorId, f32>,
        doors: HashMap<ActorId, DoorInfo>,
        bound_pts: HashMap<FrameId, Vec<Vec2>>,
        dyn_hits: Vec<Option<DynamicLineHit>>,
        dyn_calls: Vec<(Vec3, Vec3, u32)>,
        static_hits: Vec<bool>,
        sphere_result: Option<MoveCollInfo>,
        move_ratio: f32,
        move_coll: Option<MoveCollInfo>,
        human_move_returns: Vec<bool>,
        human_move_calls: Vec<(ActorId, Vec3, u32, bool, u32, bool, bool)>,
        climb_result: bool,
        climb_calls: u32,
        strafe_calls: u32,
        events: Vec<(ActorId, ActorId, u32)>,
        door_state_calls: Vec<(ActorId, u32, ActorId, bool, bool)>,
        use_actor_calls: Vec<(ActorId, ActorId, u32, u32, u32)>,
        ghost_calls: Vec<(ActorId, ActorId, Option<CollId>, u32, f32)>,
        ghost_human_calls: Vec<(ActorId, ActorId, u32, f32)>,
        segments: Vec<MockSegment>,
        named_actors: HashMap<String, ActorId>,
    }

    impl MockWorld {
        fn new() -> Self {
            Self {
                move_ratio: 1.0,
                ..Self::default()
            }
        }
    }

    impl AiPathWorld for MockWorld {
        fn game_time(&self) -> u32 {
            self.time
        }

        fn web_node(&self, index: usize) -> Option<WebNodeInfo> {
            self.web_nodes.get(&index).cloned()
        }

        fn actor_type(&self, actor: ActorId) -> u32 {
            self.actor_types.get(&actor).copied().unwrap_or(0)
        }

        fn actor_world_pos(&self, actor: ActorId) -> Vec3 {
            self.actor_pos.get(&actor).copied().unwrap_or_default()
        }

        fn actor_world_dir(&self, actor: ActorId) -> Vec3 {
            self.actor_dir
                .get(&actor)
                .copied()
                .unwrap_or_else(|| Vec3::new(0.0, 0.0, 1.0))
        }

        fn frame_world_pos(&self, frame_id: FrameId) -> Vec3 {
            self.frame_pos.get(&frame_id).copied().unwrap_or_default()
        }

        fn car_bsphere_radius(&self, actor: ActorId) -> f32 {
            self.car_radii.get(&actor).copied().unwrap_or(0.0)
        }

        fn door_info(&self, actor: ActorId) -> Option<DoorInfo> {
            self.doors.get(&actor).copied()
        }

        fn set_door_state(
            &mut self,
            door: ActorId,
            state: u32,
            actor: ActorId,
            unknown1: bool,
            to_master: bool,
        ) {
            self.door_state_calls
                .push((door, state, actor, unknown1, to_master));
            if let Some(info) = self.doors.get_mut(&door) {
                info.state = state;
            }
        }

        fn test_line_h_dynamic(
            &mut self,
            from: Vec3,
            dir: Vec3,
            flags: u32,
        ) -> Option<DynamicLineHit> {
            self.dyn_calls.push((from, dir, flags));
            if self.dyn_hits.is_empty() {
                None
            } else {
                self.dyn_hits.remove(0)
            }
        }

        fn test_line_h_static(&mut self, _from: Vec3, _dir: Vec3, _flags: u32) -> bool {
            if self.static_hits.is_empty() {
                false
            } else {
                self.static_hits.remove(0)
            }
        }

        fn test_sphere_b(
            &mut self,
            _from: Vec3,
            _dir: Vec3,
            _radius: f32,
            _dyn_flags: u32,
            _static_flags: u32,
        ) -> Option<MoveCollInfo> {
            self.sphere_result
        }

        fn append_bound_points_2d(
            &self,
            _actor: Option<ActorId>,
            frame_id: FrameId,
            out: &mut Vec<Vec2>,
        ) -> bool {
            if let Some(pts) = self.bound_pts.get(&frame_id) {
                out.extend_from_slice(pts);
                true
            } else {
                false
            }
        }

        fn human_move_to(
            &mut self,
            human: ActorId,
            target: Vec3,
            time: u32,
            run: bool,
            stuck_count: u32,
            last: bool,
            turning: bool,
        ) -> bool {
            self.human_move_calls
                .push((human, target, time, run, stuck_count, last, turning));
            if self.human_move_returns.is_empty() {
                false
            } else {
                self.human_move_returns.remove(0)
            }
        }

        fn ghost_add(
            &mut self,
            human: ActorId,
            target: ActorId,
            coll: Option<CollId>,
            until_time: u32,
            radius_sq: f32,
        ) {
            self.ghost_calls
                .push((human, target, coll, until_time, radius_sq));
        }

        fn ghost_add_human(
            &mut self,
            human: ActorId,
            target: ActorId,
            until_time: u32,
            radius_sq: f32,
        ) {
            self.ghost_human_calls
                .push((human, target, until_time, radius_sq));
        }

        fn entity_move_ratio(&self, _entity: ActorId) -> f32 {
            self.move_ratio
        }

        fn entity_move_coll(&self, _entity: ActorId) -> Option<MoveCollInfo> {
            self.move_coll
        }

        fn set_entity_move_coll(&mut self, _entity: ActorId, coll: Option<MoveCollInfo>) {
            self.move_coll = coll;
        }

        fn send_entity_event(&mut self, target: ActorId, sender: ActorId, event: u32) {
            self.events.push((target, sender, event));
        }

        fn entity_use_actor(
            &mut self,
            entity: ActorId,
            target: ActorId,
            use_mode: u32,
            param1: u32,
            param2: u32,
        ) {
            self.use_actor_calls
                .push((entity, target, use_mode, param1, param2));
        }

        fn entity_do_climb(&mut self, _entity: ActorId) -> bool {
            self.climb_calls += 1;
            self.climb_result
        }

        fn entity_add_strafe_him_job(&mut self, _entity: ActorId, _param1: u32, _param2: u32) {
            self.strafe_calls += 1;
        }

        fn num_segments(&self) -> usize {
            self.segments.len()
        }

        fn segment_indexes(&self, segment_index: usize) -> Option<&[u32]> {
            self.segments
                .get(segment_index)
                .map(|s| s.indexes.as_slice())
        }

        fn segment_num_specials(&self, segment_index: usize) -> usize {
            self.segments
                .get(segment_index)
                .map_or(0, |s| s.specials.len())
        }

        fn segment_special(
            &self,
            segment_index: usize,
            special_index: usize,
        ) -> Option<(u32, Option<CheckSegSpecialActor>)> {
            self.segments
                .get(segment_index)
                .and_then(|s| s.specials.get(special_index))
                .cloned()
        }

        fn set_segment_special_actor(
            &mut self,
            segment_index: usize,
            special_index: usize,
            actor: ActorId,
        ) {
            if let Some(seg) = self.segments.get_mut(segment_index) {
                if let Some((_, Some(ref mut data))) = seg.specials.get_mut(special_index) {
                    data.actor = Some(actor);
                }
            }
        }

        fn find_actor_by_name(&self, name: &str) -> Option<ActorId> {
            self.named_actors.get(name).copied()
        }
    }

    fn make_straight_node(pos: Vec3, half_width: f32, web_node: i32) -> AiPathNode {
        AiPathNode {
            left: Vec3::new(pos.x - half_width, pos.y, pos.z),
            right: Vec3::new(pos.x + half_width, pos.y, pos.z),
            dir: Vec3::new(0.0, 0.0, 1.0),
            pos,
            width: half_width,
            web_node,
            node_type: AIPATHNODE_STRAIGHT,
        }
    }

    #[test]
    fn destroy_destructor_and_scalar_deleting_destructor() {
        let mut p = AiPath::new();
        p.push_node(make_straight_node(Vec3::new(1.0, 0.0, 2.0), 1.0, 0));
        p.specnodes.push(AiPathSpecNode::default());
        p.evading.push(AiActorEvading {
            time: 10,
            depth: 0,
            side: AIEVADE_LEFT,
            actor: Some(5),
        });
        p.node_index = 0;
        p.spec_index = 0;

        p.destroy();
        assert!(p.nodes.is_empty());
        assert!(p.specnodes.is_empty());
        assert!(p.evading.is_empty());
        assert_eq!(p.node_index, -1);
        assert_eq!(p.spec_index, -1);

        // Destructor frees capacities
        p.push_node(make_straight_node(Vec3::new(3.0, 0.0, 4.0), 1.0, 1));
        p.destructor();
        assert_eq!(p.nodes.capacity(), 0);
        assert_eq!(p.specnodes.capacity(), 0);
        assert_eq!(p.evading.capacity(), 0);

        // Scalar deleting destructor: flags=0 keeps box, flags=1 frees box
        let mut boxed = Box::new(AiPath::new());
        boxed.push_node(make_straight_node(Vec3::new(1.0, 0.0, 0.0), 1.0, 0));
        let kept = AiPath::scalar_deleting_destructor(boxed, 0);
        assert!(kept.is_some());
        assert!(kept.as_ref().unwrap().nodes.is_empty());

        let freed = AiPath::scalar_deleting_destructor(kept.unwrap(), 1);
        assert!(freed.is_none());
    }

    #[test]
    fn state_and_destination_accessors() {
        let mut p = AiPath::new();
        assert_eq!(p.get_state(), AIPATH_END);
        assert!(!p.is_blocked());
        assert!(!p.is_failed());
        assert!(!p.has_blocked_con());

        let mut dest = Vec3::new(9.0, 9.0, 9.0);
        assert!(!p.get_destination(&mut dest));
        assert_eq!(dest, Vec3::new(9.0, 9.0, 9.0));

        p.push_node(make_straight_node(Vec3::new(1.0, 0.0, 2.0), 0.5, 0));
        p.push_node(make_straight_node(Vec3::new(4.0, 5.0, 6.0), 0.5, 1));
        assert!(p.get_destination(&mut dest));
        assert_eq!(dest, Vec3::new(4.0, 5.0, 6.0));

        p.state = AIPATH_BLOCKED;
        assert!(p.is_blocked());
        assert!(!p.is_failed());
        assert_eq!(p.get_state(), AIPATH_BLOCKED);

        p.state = AIPATH_FAILED;
        assert!(p.is_failed());
        assert!(!p.is_blocked());

        p.blocked.time = 5000;
        assert!(p.has_blocked_con());
    }

    #[test]
    fn delay_test_must_evade_and_force_right() {
        let mut p = AiPath::new();
        p.delay_test(2500);
        assert_eq!(p.search_time, 3500);
        // Saturates instead of overflowing u32::MAX
        p.delay_test(u32::MAX - 10);
        assert_eq!(p.search_time, u32::MAX);

        assert!(p.must_evade(Some(42), Vec2::new(0.0, 0.0), Vec2::new(1.0, 0.0)));
        assert!(p.must_evade(None, Vec2::default(), Vec2::default()));

        p.evading.push(AiActorEvading {
            time: 100,
            depth: 0,
            side: AIEVADE_LEFT,
            actor: Some(1),
        });
        p.evading.push(AiActorEvading {
            time: 200,
            depth: 1,
            side: AIEVADE_LEFT,
            actor: Some(2),
        });
        p.force_right();
        assert!(p.evading.iter().all(|e| e.side == AIEVADE_RIGHT));
    }

    #[test]
    fn is_in_checkpoint_and_connections() {
        let p = AiPath::new();
        let a = Vec3::new(0.0, 0.0, 0.0);
        let b = Vec3::new(0.0, 0.0, 10.0);

        assert!(p.is_in_checkpoint(a, Vec2::new(0.5, 0.5), 1.0));
        assert!(!p.is_in_checkpoint(a, Vec2::new(1.0, 0.0), 1.0));
        assert!(!p.is_in_checkpoint(a, Vec2::new(f32::NAN, 0.0), 1.0));

        // 3D corridor check (strict trapezoid without circular endcaps)
        assert!(AiPath::is_in_connection_3d(
            a,
            b,
            Vec3::new(0.5, 0.0, 5.0),
            1.0,
            2.0
        ));
        assert!(!AiPath::is_in_connection_3d(
            a,
            b,
            Vec3::new(3.0, 0.0, 5.0),
            1.0,
            2.0
        ));
        assert!(!AiPath::is_in_connection_3d(
            a,
            b,
            Vec3::new(0.0, 0.0, -0.5),
            1.0,
            2.0
        ));
        assert!(!AiPath::is_in_connection_3d(
            a,
            b,
            Vec3::new(f32::INFINITY, 0.0, 5.0),
            1.0,
            2.0
        ));

        // 2D corridor check includes circular checkpoint caps around endpoints
        assert!(p.is_in_connection_2d(a, b, Vec2::new(0.0, -0.5), 1.0, 2.0));
        assert!(p.is_in_connection_2d(a, b, Vec2::new(0.0, 11.5), 1.0, 2.0));
        assert!(p.is_in_connection_2d(a, b, Vec2::new(1.2, 5.0), 1.0, 2.0));
        assert!(!p.is_in_connection_2d(a, b, Vec2::new(2.5, 5.0), 1.0, 2.0));
    }

    #[test]
    fn are_overlaped_normal_and_edge_cases() {
        // Straight path -> dot = +1 >= 0 -> false
        assert!(!AiPath::are_overlaped(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 10.0),
            Vec3::new(0.0, 0.0, 20.0),
            1.0,
            1.0,
            10.0,
            10.0
        ));

        // Hairpin reversal -> dot = -1, PI - acos(-1) = 0, sum >= 0 >= -0.088 -> true
        assert!(AiPath::are_overlaped(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 10.0),
            Vec3::new(0.0, 0.0, 0.0),
            1.0,
            1.0,
            10.0,
            10.0
        ));

        // 135-degree sharp bend with tiny widths -> false (turn = PI/4 > sum + 0.088)
        assert!(!AiPath::are_overlaped(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 10.0),
            Vec3::new(10.0, 0.0, 0.0),
            0.1,
            0.1,
            10.0,
            10.0
        ));

        // Zero distances & NaN guarded safely
        assert!(AiPath::are_overlaped(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 10.0),
            Vec3::new(0.0, 0.0, 0.0),
            1.0,
            1.0,
            0.0,
            0.0
        ));
        assert!(!AiPath::are_overlaped(
            Vec3::new(f32::NAN, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 10.0),
            Vec3::new(0.0, 0.0, 0.0),
            1.0,
            1.0,
            10.0,
            10.0
        ));
    }

    #[test]
    fn is_turning_normal_node_s_curve_vs_same_direction() {
        let mut p = AiPath::new();
        // S-curve: pos(0,0)->a(0,5)->b(5,5) turns right (-), b(5,5)->c(5,10) turns left (+)
        p.push_node(make_straight_node(Vec3::new(0.0, 0.0, 5.0), 1.0, 0));
        p.push_node(make_straight_node(Vec3::new(5.0, 0.0, 5.0), 1.0, 1));
        p.push_node(make_straight_node(Vec3::new(5.0, 0.0, 10.0), 1.0, 2));
        p.node_index = 0;
        assert!(p.is_turning_normal_node(Vec3::new(0.0, 0.0, 0.0)));

        // Same-direction U-turn: pos(0,0)->a(0,5)->b(5,5)->c(5,0) both turn right -> false
        p.nodes[2].pos = Vec3::new(5.0, 0.0, 0.0);
        assert!(!p.is_turning_normal_node(Vec3::new(0.0, 0.0, 0.0)));

        // Bounds guards: node_index near end or negative
        p.node_index = 1;
        assert!(!p.is_turning_normal_node(Vec3::new(0.0, 0.0, 0.0)));
        p.node_index = -1;
        assert!(!p.is_turning_normal_node(Vec3::new(0.0, 0.0, 0.0)));
    }

    #[test]
    fn normal_and_spec_waypoint_progression_and_is_in_next_conn() {
        let mut world = MockWorld::new();
        world.web_nodes.insert(
            0,
            WebNodeInfo {
                pos: Vec3::new(0.0, 0.0, 0.0),
                width: 100, // 1.0 m
                conn_nodes: vec![1],
            },
        );
        world.web_nodes.insert(
            1,
            WebNodeInfo {
                pos: Vec3::new(0.0, 0.0, 10.0),
                width: 200, // 2.0 m
                conn_nodes: vec![2],
            },
        );

        let mut p = AiPath::new();
        p.push_node(make_straight_node(Vec3::new(0.0, 0.0, 0.0), 1.0, 0));
        let mut corner = make_straight_node(Vec3::new(0.0, 0.0, 10.0), 2.0, 1);
        corner.node_type = AIPATHNODE_CORNER_LEFT;
        p.push_node(corner);
        p.push_node(make_straight_node(Vec3::new(10.0, 0.0, 10.0), 0.5, -1));

        // Advance to node 0 (straight)
        p.get_next_normal_waypoint(Vec3::new(0.0, 0.0, -5.0), false, &mut world);
        assert_eq!(p.node_index, 0);
        assert_eq!(p.state, AIPATH_NORMAL);
        assert!(!p.is_last_normal_waypoint());
        assert!((p.reach_sq - 1.0).abs() < 1e-5);

        // Inside connection 0->1 -> is_in_next_conn returns true, get_normal_waypoint skips to node 1
        assert!(p.is_in_next_conn(Vec3::new(0.0, 0.0, 5.0), &world));
        p.get_normal_waypoint(Vec3::new(0.0, 0.0, 5.0), &world);
        assert_eq!(p.node_index, 1);
        assert!((p.reach_sq - 4.0).abs() < 1e-5); // width=200cm => 2.0^2 = 4.0

        // Off-web node at index 2 uses node.pos/width directly
        assert!(p.is_in_next_conn(Vec3::new(5.0, 0.0, 10.0), &world));

        // Advance to last node (index 2)
        p.get_next_normal_waypoint(Vec3::new(0.0, 0.0, 10.0), false, &mut world);
        assert_eq!(p.node_index, 2);
        assert!(p.is_last_normal_waypoint());

        // Past last node -> clears and ends
        p.get_next_normal_waypoint(Vec3::new(10.0, 0.0, 10.0), false, &mut world);
        assert_eq!(p.state, AIPATH_END);
        assert_eq!(p.node_index, -1);
        assert!(p.nodes.is_empty());

        // Special waypoints progression
        p.specnodes.push(AiPathSpecNode {
            pos: Vec3::new(1.0, 0.0, 1.0),
            unknown_c: 1,
            actor: Some(7),
            coll: Some(99),
        });
        p.get_next_spec_waypoint(Vec3::default());
        assert_eq!(p.spec_index, 0);
        assert_eq!(p.state, AIPATH_SPECIAL);
        assert_eq!(p.target, Vec3::new(1.0, 0.0, 1.0));

        p.get_next_spec_waypoint(Vec3::default());
        assert_eq!(p.spec_index, -1);
        assert_eq!(p.state, AIPATH_END);
        assert!(p.specnodes.is_empty());
    }

    #[test]
    fn get_segments_binary_search_and_actor_resolution() {
        let mut world = MockWorld::new();
        world.web_nodes.insert(
            12,
            WebNodeInfo {
                pos: Vec3::new(10.0, 0.0, 10.0),
                width: 100,
                conn_nodes: Vec::new(),
            },
        );
        world.named_actors.insert("guard_door".to_string(), 77);
        world.actor_pos.insert(77, Vec3::new(11.0, 0.0, 10.0));
        world.segments.push(MockSegment {
            indexes: vec![2, 5, 12, 20, 30],
            specials: vec![(
                CHECK_SPECIAL_ACTOR,
                Some(CheckSegSpecialActor {
                    pos: Vec3::new(10.0, 0.0, 10.0),
                    name: "guard_door".to_string(),
                    actor: None,
                    radius: 3.0,
                    unknown_34: 0,
                }),
            )],
        });

        let mut p = AiPath::new();
        // find=false binds special without resolving actor
        p.get_segments(12, false, &mut world);
        assert_eq!(
            p.special,
            Some(CheckSegSpecialRef {
                segment_index: 0,
                special_index: 0
            })
        );

        // find=true resolves actor by name, caches it, and accepts within radius 3.0 (dist=1.0)
        p.get_segments(12, true, &mut world);
        assert_eq!(
            p.special,
            Some(CheckSegSpecialRef {
                segment_index: 0,
                special_index: 0
            })
        );
        let cached = world.segment_special(0, 0).unwrap().1.unwrap();
        assert_eq!(cached.actor, Some(77));

        // Move actor outside radius -> special cleared
        world.actor_pos.insert(77, Vec3::new(50.0, 0.0, 10.0));
        p.get_segments(12, true, &mut world);
        assert!(p.special.is_none());

        // Missing index -> special None
        p.get_segments(13, false, &mut world);
        assert!(p.special.is_none());
    }

    #[test]
    fn test_detail_lines_sweeps_heights_and_short_circuits() {
        let mut world = MockWorld::new();
        let p = AiPath::new();
        let pos = Vec3::new(0.0, 1.0, 0.0);
        let width = Vec3::new(0.24, 0.0, 0.0);
        let dir = Vec3::new(0.0, 0.0, 10.0);

        // No hits -> runs all 3 sweep ranges: (0.5, 0.8, 1.1, 1.4) + (0.4) + (1.5) = 6 heights * 2 = 12 rays
        let hit = p.test_detail_lines(pos, width, dir, &mut world);
        assert!(hit.is_none());
        assert_eq!(world.dyn_calls.len(), 12);
        assert!((world.dyn_calls[0].0.y - 1.5).abs() < 1e-5);
        assert!((world.dyn_calls[0].1.z - 4.0).abs() < 1e-5); // dir * 0.4
        assert_eq!(world.dyn_calls[0].2, DYNCOLLF_UPPER);

        // Hit on 2nd ray short-circuits immediately
        world.dyn_calls.clear();
        let expected = DynamicLineHit {
            coll_id: 55,
            owner: Some(10),
            frame_id: 3,
            hit_pos: Vec3::new(0.24, 1.5, 2.0),
        };
        world.dyn_hits = vec![None, Some(expected)];
        let found = p.test_detail_lines(pos, width, dir, &mut world);
        assert_eq!(found, Some(expected));
        assert_eq!(world.dyn_calls.len(), 2);
    }

    #[test]
    fn update_spec_cooldown_door_opening_and_evasion_nodes() {
        let mut world = MockWorld::new();
        world.time = 5000;
        world.actor_types.insert(1, ACTOR_ENTITY);
        world.actor_types.insert(20, ACTOR_DOOR);
        world.doors.insert(
            20,
            DoorInfo {
                state: DOOR_STATE_CLOSED,
                locked: false,
                world_pos: Vec3::new(0.0, 0.0, 1.0),
            },
        );

        let mut p = AiPath::new();
        // Empty path -> UPDATESPEC_NORMAL
        assert_eq!(
            p.update_spec(Vec3::default(), false, 1, &mut world),
            UPDATESPEC_NORMAL
        );

        // Single node with cooldown active -> UPDATESPEC_WAIT
        p.push_node(make_straight_node(Vec3::new(0.0, 0.0, 5.0), 1.0, 0));
        p.node_index = 0;
        p.search_time = 6000;
        assert_eq!(
            p.update_spec(Vec3::default(), false, 1, &mut world),
            UPDATESPEC_WAIT
        );

        // Force probe hits closed unlocked door -> opens door & shortens search_time to +200
        world.dyn_hits = vec![
            Some(DynamicLineHit {
                coll_id: 7,
                owner: Some(20),
                frame_id: 20,
                hit_pos: Vec3::new(0.0, 0.75, 1.0),
            }),
            None,
        ];
        assert_eq!(
            p.update_spec(Vec3::default(), true, 1, &mut world),
            UPDATESPEC_NORMAL
        );
        assert_eq!(p.search_time, 5200);
        assert_eq!(
            world.door_state_calls,
            vec![(20, DOOR_STATE_OPENING, 1, true, true)]
        );

        // Locked door -> AIPATH_BLOCKED and UPDATESPEC_END
        world.doors.insert(
            20,
            DoorInfo {
                state: DOOR_STATE_CLOSED,
                locked: true,
                world_pos: Vec3::new(0.0, 0.0, 1.0),
            },
        );
        world.dyn_hits = vec![
            Some(DynamicLineHit {
                coll_id: 7,
                owner: Some(20),
                frame_id: 20,
                hit_pos: Vec3::new(0.0, 0.75, 1.0),
            }),
            None,
        ];
        assert_eq!(
            p.update_spec(Vec3::default(), true, 1, &mut world),
            UPDATESPEC_END
        );
        assert!(p.is_blocked());
        assert_eq!(p.blocked.conn, BLOCKED_CON_NODE);

        // Car obstacle on single-node path -> generates special avoidance waypoint
        p.state = AIPATH_NORMAL;
        p.blocked = BlockedCon::default();
        world.actor_types.insert(30, ACTOR_CAR);
        world.actor_pos.insert(30, Vec3::new(0.0, 0.0, 2.5));
        world.frame_pos.insert(30, Vec3::new(0.0, 0.0, 2.5));
        world.bound_pts.insert(
            30,
            vec![
                Vec2::new(-1.0, 2.0),
                Vec2::new(1.0, 2.0),
                Vec2::new(1.0, 3.0),
                Vec2::new(-1.0, 3.0),
            ],
        );
        world.dyn_hits = vec![
            Some(DynamicLineHit {
                coll_id: 300,
                owner: Some(30),
                frame_id: 30,
                hit_pos: Vec3::new(0.24, 0.75, 2.0),
            }),
            None,
        ];
        assert_eq!(
            p.update_spec(Vec3::default(), true, 1, &mut world),
            UPDATESPEC_SPECIAL
        );
        assert_eq!(p.specnodes.len(), 1);
        assert_eq!(p.specnodes[0].actor, Some(30));
    }

    #[test]
    fn tick_handles_normal_special_ghosts_and_advances_waypoints() {
        let mut world = MockWorld::new();
        world.time = 1000;
        world.actor_types.insert(1, ACTOR_ENTITY);
        world.actor_types.insert(40, ACTOR_CAR);
        world.actor_pos.insert(1, Vec3::new(0.0, 0.0, 0.0));

        let mut p = AiPath::new();
        p.push_node(make_straight_node(Vec3::new(0.0, 0.0, 5.0), 1.0, 0));
        p.push_node(make_straight_node(Vec3::new(0.0, 0.0, 10.0), 1.0, 1));
        p.node_index = 0;
        p.node_pos = Vec3::new(0.0, 0.0, 5.0);
        p.target = Vec3::new(0.0, 0.0, 5.0);
        p.reach_sq = 1.0;
        p.state = AIPATH_NORMAL;
        p.walk_only = true;

        // Still moving -> walk_only forces run=false
        world.human_move_returns = vec![true];
        p.tick(16, 1, true, false, &mut world);
        assert_eq!(world.human_move_calls.len(), 1);
        assert!(!world.human_move_calls[0].3); // run == false
        assert_eq!(p.node_index, 0);

        // Special state adds car ghost and transitions back to normal once finished
        p.state = AIPATH_SPECIAL;
        p.specnodes.push(AiPathSpecNode {
            pos: Vec3::new(2.0, 0.0, 2.0),
            unknown_c: 1,
            actor: Some(40),
            coll: Some(400),
        });
        p.spec_index = 0;
        p.target = Vec3::new(2.0, 0.0, 2.0);
        world.human_move_returns = vec![false];
        p.tick(16, 1, true, false, &mut world);
        assert_eq!(world.ghost_calls, vec![(1, 40, Some(400), 1500, 0.09)]);
        assert_eq!(p.state, AIPATH_NORMAL);
        assert_eq!(p.node_index, 0);

        // Inside reach radius of node 0 -> advances directly to node 1
        world.actor_pos.insert(1, Vec3::new(0.0, 0.0, 5.0));
        p.tick(16, 1, true, false, &mut world);
        assert_eq!(p.node_index, 1);
        assert_eq!(p.state, AIPATH_NORMAL);
    }

    #[test]
    fn update_handles_stuck_escalation_doors_cars_static_and_drift() {
        let mut world = MockWorld::new();
        world.time = 2000;
        world.actor_types.insert(1, ACTOR_ENTITY);
        world.actor_types.insert(50, ACTOR_DOOR);
        world.actor_pos.insert(1, Vec3::new(0.0, 0.0, 0.0));
        world.doors.insert(
            50,
            DoorInfo {
                state: DOOR_STATE_CLOSED,
                locked: false,
                world_pos: Vec3::new(0.0, 0.0, 1.0),
            },
        );
        world.move_ratio = 0.05; // stuck_count += 3
        world.move_coll = Some(MoveCollInfo {
            coll_id: 500,
            flags: COLLHF_DYNAMIC,
            owner: Some(50),
        });

        let mut p = AiPath::new();
        p.push_node(make_straight_node(Vec3::new(0.0, 0.0, 10.0), 1.0, 0));
        p.node_index = 0;
        p.state = AIPATH_NORMAL;

        // Closed door dynamic collision triggers Use_Actor and resets stuck_count
        p.update(1, &mut world);
        assert!(p.walk_only);
        assert_eq!(p.stuck_count, 0);
        assert_eq!(world.use_actor_calls, vec![(1, 50, HUMAN_USE_OUT, 0, 0)]);

        // Static collision with stuck_count > 15 tries climb, then queues strafe job
        world.move_coll = Some(MoveCollInfo {
            coll_id: 600,
            flags: 0,
            owner: None,
        });
        world.sphere_result = world.move_coll;
        world.climb_result = false;
        p.stuck_count = 15;
        p.update(1, &mut world);
        assert_eq!(world.climb_calls, 1);
        assert_eq!(world.strafe_calls, 1);

        // Drift > 2 m from non-null last_pos fails the path
        world.move_coll = None;
        world.move_ratio = 1.0;
        p.last_pos = Vec3::new(1.0, 0.0, 1.0);
        world.actor_pos.insert(1, Vec3::new(10.0, 0.0, 1.0));
        p.update(1, &mut world);
        assert!(p.is_failed());
    }

    #[test]
    fn update_entity_player_car_default_and_non_entity_branches() {
        let mut world = MockWorld::new();
        world.time = 3000;
        world.actor_types.insert(1, ACTOR_ENTITY);
        world.actor_types.insert(2, ACTOR_ENTITY);
        world.actor_types.insert(3, ACTOR_PLAYER);
        world.actor_types.insert(4, ACTOR_CAR);
        world.actor_types.insert(5, 99); // unknown/default actor type
        world.actor_types.insert(6, ACTOR_DOG);
        world.actor_pos.insert(1, Vec3::new(0.0, 0.0, 0.0));

        let mut p = AiPath::new();
        p.push_node(make_straight_node(Vec3::new(0.0, 0.0, 10.0), 1.0, 0));
        p.node_index = 0;
        p.state = AIPATH_NORMAL;
        p.evading.push(AiActorEvading {
            time: 100,
            depth: 0,
            side: AIEVADE_LEFT,
            actor: Some(2),
        });

        // Dynamic entity collision with stuck_count > 25 triggers ForceRight + STEP_AWAY
        world.move_ratio = 0.05; // +3
        world.move_coll = Some(MoveCollInfo {
            coll_id: 10,
            flags: COLLHF_DYNAMIC,
            owner: Some(2),
        });
        world.sphere_result = world.move_coll;
        p.stuck_count = 24; // -> 27
        p.update(1, &mut world);
        assert_eq!(p.evading[0].side, AIEVADE_RIGHT);
        assert_eq!(world.events, vec![(2, 1, ENTITY_EVENT_STEP_AWAY)]);
        assert_eq!(p.stuck_count, 0);

        // Dynamic player collision with stuck_count > 100 sends AVOID to self
        world.events.clear();
        world.move_coll = Some(MoveCollInfo {
            coll_id: 11,
            flags: COLLHF_DYNAMIC,
            owner: Some(3),
        });
        world.sphere_result = world.move_coll;
        p.stuck_count = 99; // -> 102
        p.update(1, &mut world);
        assert_eq!(world.events, vec![(1, 3, ENTITY_EVENT_AVOID)]);
        assert_eq!(p.stuck_count, 0);

        // Dynamic car collision with stuck_count > 50 adds car ghost
        world.move_coll = Some(MoveCollInfo {
            coll_id: 12,
            flags: COLLHF_DYNAMIC,
            owner: Some(4),
        });
        world.sphere_result = world.move_coll;
        p.stuck_count = 50; // -> 53
        p.update(1, &mut world);
        assert_eq!(world.ghost_calls, vec![(1, 4, Some(12), 4000, 0.09)]);
        assert_eq!(p.stuck_count, 0);

        // Default dynamic obstacle: climb succeeds (> 5) resets stuck_count, else > 50 fails
        world.move_coll = Some(MoveCollInfo {
            coll_id: 13,
            flags: COLLHF_DYNAMIC,
            owner: Some(5),
        });
        world.sphere_result = world.move_coll;
        world.climb_result = true;
        p.stuck_count = 5; // -> 8
        p.update(1, &mut world);
        assert_eq!(world.climb_calls, 1);
        assert_eq!(p.stuck_count, 0);
        assert!(!p.is_failed());

        world.climb_result = false;
        p.stuck_count = 50; // -> 53
        p.update(1, &mut world);
        assert!(p.is_failed());

        // Blocked / failed paths return immediately without modifying state
        p.state = AIPATH_BLOCKED;
        p.walk_only = true;
        p.stuck_count = 0;
        p.update(1, &mut world);
        assert!(p.walk_only);

        // Non-entity actor (dog) clears walk_only when stuck_count==0 and runs update_spec
        p.state = AIPATH_NORMAL;
        p.walk_only = true;
        p.stuck_count = 0;
        world.actor_pos.insert(6, Vec3::new(0.0, 0.0, 0.0));
        p.update(6, &mut world);
        assert!(!p.walk_only);
    }

    #[test]
    fn update_spec_branches_a_b_dog_door_and_static_block() {
        let mut world = MockWorld::new();
        world.time = 4000;
        world.actor_types.insert(1, ACTOR_ENTITY);
        world.actor_types.insert(2, ACTOR_DOG);
        world.actor_types.insert(20, ACTOR_DOOR);
        world.actor_types.insert(30, ACTOR_ENTITY);
        world.web_nodes.insert(
            0,
            WebNodeInfo {
                pos: Vec3::new(0.0, 0.0, 0.0),
                width: 50,
                conn_nodes: vec![99, 1],
            },
        );
        world.web_nodes.insert(
            1,
            WebNodeInfo {
                pos: Vec3::new(0.0, 0.0, 10.0),
                width: 50,
                conn_nodes: vec![0],
            },
        );
        world.frame_pos.insert(30, Vec3::new(0.0, 0.0, 5.0));
        world.actor_pos.insert(30, Vec3::new(0.0, 0.0, 5.0));
        world
            .bound_pts
            .insert(30, vec![Vec2::new(-3.0, 5.0), Vec2::new(3.0, 5.0)]);

        // Branch A: nodes.len() > 1, node_index == 1, web_node != -1, both sides statically blocked
        let mut p = AiPath::new();
        p.push_node(make_straight_node(Vec3::new(0.0, 0.0, 0.0), 0.5, 0));
        p.push_node(make_straight_node(Vec3::new(0.0, 0.0, 10.0), 0.5, 1));
        p.node_index = 1;
        p.state = AIPATH_NORMAL;
        world.dyn_hits = vec![
            Some(DynamicLineHit {
                coll_id: 300,
                owner: Some(30),
                frame_id: 30,
                hit_pos: Vec3::new(0.24, 0.75, 5.0),
            }),
            None,
        ];
        world.static_hits = vec![true, true];
        assert_eq!(
            p.update_spec(Vec3::new(0.0, 0.0, 0.0), true, 1, &mut world),
            UPDATESPEC_END
        );
        assert!(p.is_blocked());
        assert_eq!(p.blocked.node, 0);
        assert_eq!(p.blocked.blocked_node, 1);
        assert_eq!(p.blocked.conn, 1); // index 1 in conn_nodes [99, 1]
        assert_eq!(p.blocked.time, 5000); // entity obstacle => +1000 ms
        assert_eq!(world.events, vec![(30, 1, ENTITY_EVENT_STEP_AWAY)]);

        // Branch B: nodes.len() > 1, node_index == 0, dog meets closed unlocked door -> blocked
        p.state = AIPATH_NORMAL;
        p.node_index = 0;
        p.blocked = BlockedCon::default();
        world.doors.insert(
            20,
            DoorInfo {
                state: DOOR_STATE_CLOSED,
                locked: false,
                world_pos: Vec3::new(0.0, 0.0, 1.0),
            },
        );
        world.dyn_hits = vec![
            Some(DynamicLineHit {
                coll_id: 200,
                owner: Some(20),
                frame_id: 20,
                hit_pos: Vec3::new(0.24, 0.75, 1.0),
            }),
            None,
        ];
        assert_eq!(
            p.update_spec(Vec3::new(0.0, 0.0, -3.0), true, 2, &mut world),
            UPDATESPEC_END
        );
        assert!(p.is_blocked());
        assert_eq!(p.blocked.conn, BLOCKED_CON_NODE);
        assert_eq!(p.blocked.time, 34_000);

        // Branch B with stuck_count > 20 invokes test_detail_lines
        p.state = AIPATH_NORMAL;
        p.stuck_count = 25;
        world.dyn_calls.clear();
        world.dyn_hits.clear();
        assert_eq!(
            p.update_spec(Vec3::new(0.0, 0.0, -3.0), true, 1, &mut world),
            UPDATESPEC_NORMAL
        );
        assert_eq!(world.dyn_calls.len(), 12);
    }

    #[test]
    fn tick_door_and_entity_ghosts_s_curve_turning_and_special_next_conn() {
        let mut world = MockWorld::new();
        world.time = 1000;
        world.actor_types.insert(1, ACTOR_ENTITY);
        world.actor_types.insert(20, ACTOR_DOOR);
        world.actor_types.insert(30, ACTOR_ENTITY);
        world.actor_pos.insert(1, Vec3::new(0.0, 0.0, 0.0));

        // S-curve triggers turning=true in Tick automatically
        let mut p = AiPath::new();
        p.push_node(make_straight_node(Vec3::new(0.0, 0.0, 5.0), 1.0, -1));
        p.push_node(make_straight_node(Vec3::new(5.0, 0.0, 5.0), 1.0, -1));
        p.push_node(make_straight_node(Vec3::new(5.0, 0.0, 10.0), 1.0, -1));
        p.node_index = 0;
        p.node_pos = Vec3::new(0.0, 0.0, 5.0);
        p.target = Vec3::new(0.0, 0.0, 5.0);
        p.reach_sq = 0.25;
        p.state = AIPATH_NORMAL;
        world.human_move_returns = vec![true];
        p.tick(16, 1, true, false, &mut world);
        assert!(world.human_move_calls[0].6); // turning == true

        // Special state with door obstacle adds door ghost (800 ms, 0.25)
        p.state = AIPATH_SPECIAL;
        p.specnodes = vec![
            AiPathSpecNode {
                pos: Vec3::new(1.0, 0.0, 1.0),
                unknown_c: 1,
                actor: Some(20),
                coll: Some(200),
            },
            AiPathSpecNode {
                pos: Vec3::new(2.0, 0.0, 2.0),
                unknown_c: 1,
                actor: Some(30),
                coll: Some(300),
            },
        ];
        p.spec_index = 0;
        p.target = Vec3::new(1.0, 0.0, 1.0);
        world.human_move_returns = vec![false, true];
        p.tick(16, 1, true, false, &mut world);
        assert_eq!(world.ghost_calls, vec![(1, 20, Some(200), 1800, 0.25)]);
        assert_eq!(p.spec_index, 1);
        assert_eq!(p.state, AIPATH_SPECIAL);

        // Next tick with entity specnode adds human ghost (2000 ms, 1.0)
        p.tick(16, 1, true, false, &mut world);
        assert_eq!(world.ghost_human_calls, vec![(1, 30, 3000, 1.0)]);

        // When inside next connection during AIPATH_SPECIAL, advances to next normal waypoint
        world.actor_pos.insert(1, Vec3::new(2.5, 0.0, 5.0)); // inside conn node0->node1
        world.human_move_returns = vec![false];
        p.tick(16, 1, true, false, &mut world);
        assert_eq!(p.node_index, 1);
        assert_eq!(p.state, AIPATH_NORMAL);

        // AIPATH_END / AIPATH_BLOCKED do nothing in tick
        world.human_move_calls.clear();
        p.state = AIPATH_END;
        p.tick(16, 1, true, false, &mut world);
        assert!(world.human_move_calls.is_empty());
    }

    #[test]
    fn plane_solve_y_and_nan_guards() {
        let vertical = Plane::new(Vec3::new(1.0, 0.0, 0.0), -2.0);
        assert_eq!(vertical.solve_y(2.0, 3.0, 7.5), 7.5);

        let sloped = Plane::new(Vec3::new(0.0, 1.0, 0.0), -4.0);
        assert!((sloped.solve_y(1.0, 2.0, 0.0) - 4.0).abs() < 1e-6);

        let p = AiPath::new();
        let mut world = MockWorld::new();
        assert!(p
            .test_detail_lines(
                Vec3::new(f32::NAN, 0.0, 0.0),
                Vec3::new(0.24, 0.0, 0.0),
                Vec3::new(0.0, 0.0, 1.0),
                &mut world
            )
            .is_none());
        assert!(!p.is_in_next_conn(Vec3::new(f32::INFINITY, 0.0, 0.0), &world));
        assert!(!p.is_turning_normal_node(Vec3::new(f32::NAN, 0.0, 0.0)));
    }
}
