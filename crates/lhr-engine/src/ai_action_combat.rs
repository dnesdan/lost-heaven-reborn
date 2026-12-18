//! Ported `ai_action_manager` combat, interaction, and queue management (`Game.exe`) from `mafia-re`.
//!
//! Reference: `mafia-re` commit `c894500`, `game/ai/jp_ai_entity.h` and `game/ai/jp_ai_entity.cpp`
//! (`ai_action_manager` lines 12845-13414, `ai_space_coverage` lines 16508-16568,
//! `ai_manager::GetOrientation` in `game/ai/jp_ai_checkbuild.cpp:76-95`,
//! `S_quat::RotationMatrix` in `ls3df/I3D/I3d_math.cpp:960-997`).
//!
//! Pinned `Game.exe` base `0x400000`:
//! - `0x125d70` (VA `0x525d70`): `ai_action_manager::NewFollowInRail` -> [`AiActionCombatManager::new_follow_in_rail`]
//! - `0x125e30` (VA `0x525e30`): `ai_action_manager::NewPoliceAction` -> [`AiActionCombatManager::new_police_action`]
//! - `0x125f30` (VA `0x525f30`): `ai_action_manager::NewSearch` -> [`AiActionCombatManager::new_search`]
//! - `0x126000` (VA `0x526000`): `ai_action_manager::NewKickDriver` -> [`AiActionCombatManager::new_kick_driver`]
//! - `0x1260f0` (VA `0x5260f0`): `ai_action_manager::NewHostileCoverage` -> [`AiActionCombatManager::new_hostile_coverage`]
//! - `0x1263e0` (VA `0x5263e0`): `ai_action_manager::NewCarJump` -> [`AiActionCombatManager::new_car_jump`]
//! - `0x126450` (VA `0x526450`): `ai_action_manager::NewCarStop` -> [`AiActionCombatManager::new_car_stop`]
//! - `0x1264e0` (VA `0x5264e0`): `ai_action_manager::NewCarAim` -> [`AiActionCombatManager::new_car_aim`]
//! - `0x126570` (VA `0x526570`): `ai_action_manager::NewPoliceCall` -> [`AiActionCombatManager::new_police_call`]
//! - `0x1269f0` (VA `0x5269f0`): `ai_action_manager::NewStrafeHim` -> [`AiActionCombatManager::new_strafe_him`]
//! - `0x126a70` (VA `0x526a70`): `ai_action_manager::NewStrafeBeware` -> [`AiActionCombatManager::new_strafe_beware`]
//! - `0x126af0` (VA `0x526af0`): `ai_action_manager::AddJobA` -> [`AiActionCombatManager::add_job`]
//! - `0x126ca0` (VA `0x526ca0`): `ai_action_manager::NewJob` -> [`AiActionCombatManager::new_job`]
//! - `0x126e50` (VA `0x526e50`): `ai_action_manager::AddModifier` -> [`AiActionCombatManager::add_modifier`]
//! - `0x127000` (VA `0x527000`): `ai_action_manager::NewModifier` -> [`AiActionCombatManager::new_modifier`]
//! - `0x1271b0` (VA `0x5271b0`): `ai_action_manager::AddIdle` -> [`AiActionCombatManager::add_idle`]
//! - `0x127360` (VA `0x527360`): `ai_action_manager::NewIdle` -> [`AiActionCombatManager::new_idle`]
//! - `0x127510` (VA `0x527510`): `ai_action_manager::AdoptModifiers` -> [`AiActionCombatManager::adopt_modifiers`]
//! - `0x127550` (VA `0x527550`): `ai_action_manager::AdoptIdles` -> [`AiActionCombatManager::adopt_idles`]
//! - `0x127590` (VA `0x527590`): `ai_action_manager::DeriveJob` -> [`AiActionCombatManager::derive_job`]
//! - `0x1275e0` (VA `0x5275e0`): `ai_action_manager::GetJobA(void)` -> [`AiActionCombatManager::get_job`]
//! - `0x127640` (VA `0x527640`): `ai_action_manager::NextJob` -> [`AiActionCombatManager::next_job`]
//! - `0x127900` (VA `0x527900`): `ai_action_manager::NextModifier` -> [`AiActionCombatManager::next_modifier`]
//! - `0x127980` (VA `0x527980`): `ai_action_manager::NextIdle` -> [`AiActionCombatManager::next_idle`]
//! - `0x127a00` (VA `0x527a00`): `ai_action_manager::hasIdle` -> [`AiActionCombatManager::has_idle`]
//! - `0x127a50` (VA `0x527a50`): `ai_action_manager::hasAction` -> [`AiActionCombatManager::has_action`]
//! - `0x127b30` (VA `0x527b30`): `ai_action_manager::GetJobA(unsigned int)` -> [`AiActionCombatManager::get_job_by_type`]
//! - `0x127b70` (VA `0x527b70`): `ai_action_manager::SignalToChilds` -> [`AiActionCombatManager::signal_to_childs`]
#![forbid(unsafe_code)]

use std::f32::consts::PI;
use std::ops::Sub;

/// Native zero-margin epsilon (`MRG_ZERO` in `ls3df/I3D/I3d_math.h`).
pub const MRG_ZERO: f32 = 1e-8;

/// Native `ACTOR_CAR` actor type id (`C_actor.h:21`).
pub const ACTOR_CAR: u32 = 4;

// `ai_action::type` values (`jp_ai_entity.h:161-203`).
pub const AIACTION_MOVE: u32 = 0x00;
pub const AIACTION_FOLLOW: u32 = 0x01;
pub const AIACTION_TURNTO: u32 = 0x05;
pub const AIACTION_FIRE: u32 = 0x06;
pub const AIACTION_FOLLOWLINK: u32 = 0x08;
pub const AIACTION_BLOCKEDWAY: u32 = 0x09;
pub const AIACTION_RUNAWAYDIST: u32 = 0x0a;
pub const AIACTION_SIDELOOK: u32 = 0x0b;
pub const AIACTION_BACKLOOK: u32 = 0x0c;
pub const AIACTION_UNLINK: u32 = 0x0d;
pub const AIACTION_RUNCLOSERTO: u32 = 0x10;
pub const AIACTION_LOOKAROUND: u32 = 0x11;
pub const AIACTION_FREEZE: u32 = 0x12;
pub const AIACTION_MOVETOCAR: u32 = 0x14;
pub const AIACTION_STEPAWAY: u32 = 0x15;
pub const AIACTION_STRAFE: u32 = 0x16;
pub const AIACTION_JUMP: u32 = 0x17;
pub const AIACTION_CORNERTAKEPOS: u32 = 0x18;
pub const AIACTION_CORNERLOOK: u32 = 0x19;
pub const AIACTION_CORNERCOVERFIRE: u32 = 0x1a;
pub const AIACTION_CORNERFIRE: u32 = 0x1b;
pub const AIACTION_CORNERFIGHT: u32 = 0x1c;
pub const AIACTION_CROUCHFIGHT: u32 = 0x1d;
pub const AIACTION_NORMALFIGHT: u32 = 0x1e;
pub const AIACTION_BARRICADEFIGHT: u32 = 0x1f;
pub const AIACTION_FOLLOWINRAIL: u32 = 0x20;
pub const AIACTION_POLICEACTION: u32 = 0x21;
pub const AIACTION_SEARCH: u32 = 0x22;
pub const AIACTION_KICKDRIVER: u32 = 0x23;
pub const AIACTION_HOSTILECOVERAGE: u32 = 0x24;
pub const AIACTION_CARJUMP: u32 = 0x25;
pub const AIACTION_CARSTOP: u32 = 0x26;
pub const AIACTION_CARAIM: u32 = 0x27;
pub const AIACTION_POLICECALL: u32 = 0x28;
pub const AIACTION_STRAFEHIM: u32 = 0x29;
pub const AIACTION_STRAFEBEWARE: u32 = 0x2a;

// Native 32-bit `sizeof(ai_*_params)` written to `ai_action::params_size`.
pub const PARAMS_SIZE_FOLLOWINRAIL: u32 = 0x14;
pub const PARAMS_SIZE_POLICEACTION: u32 = 0x60;
pub const PARAMS_SIZE_SEARCH: u32 = 0x34;
pub const PARAMS_SIZE_KICKDRIVER: u32 = 0x28;
pub const PARAMS_SIZE_HOSTILECOVERAGE: u32 = 0x84;
pub const PARAMS_SIZE_CARJUMP: u32 = 0x10;
pub const PARAMS_SIZE_CAR: u32 = 0x20;
pub const PARAMS_SIZE_POLICECALL: u32 = 0x30;
pub const PARAMS_SIZE_STRAFEHIM: u32 = 0x0c;
pub const PARAMS_SIZE_STRAFEBEWARE: u32 = 0x30;

// `ai_followinrail_params::state` (`jp_ai_entity.h:581-586`).
pub const FOLLOWINRAIL_STATE_WALK: i32 = 0x01;
pub const FOLLOWINRAIL_STATE_WALKED: i32 = 0x02;
pub const FOLLOWINRAIL_STATE_WATCH: i32 = 0x04;
pub const FOLLOWINRAIL_STATE_LOOK: i32 = 0x08;
pub const FOLLOWINRAIL_STATE_WAIT_STOP: i32 = 0x10;
pub const FOLLOWINRAIL_STATE_GET_OUT: i32 = 0x20;

// `ai_policeaction_params::state` and `mode` (`jp_ai_entity.h:596-611`).
pub const POLICEACTION_STATE_FINDWAY: i32 = 0;
pub const POLICEACTION_STATE_CHASE: i32 = 1;
pub const POLICEACTION_STATE_GOTO_LAST: i32 = 2;
pub const POLICEACTION_STATE_FINDWAY_LAST: i32 = 3;
pub const POLICEACTION_STATE_HEARD: i32 = 4;
pub const POLICEACTION_STATE_FINDWAY_HEARD: i32 = 5;
pub const POLICEACTION_STATE_TURN: i32 = 6;
pub const POLICEACTION_STATE_LOOK: i32 = 7;
pub const POLICEACTION_STATE_WAIT: i32 = 8;
pub const POLICEACTION_STATE_SEARCH: i32 = 9;
pub const POLICEACTION_STATE_ARREST_PLACE: i32 = 10;
pub const POLICEACTION_STATE_ARREST: i32 = 11;
pub const POLICEACTION_STATE_END: i32 = 12;
pub const POLICEACTION_MODE_ARREST: i32 = 0;
pub const POLICEACTION_MODE_FINE: i32 = 1;

// `ai_search_params::state` (`jp_ai_entity.h:646-650`).
pub const SEARCH_STATE_FINDWAY: i32 = 0;
pub const SEARCH_STATE_WALK: i32 = 1;
pub const SEARCH_STATE_WALK2: i32 = 2;
pub const SEARCH_STATE_FINDWAY2: i32 = 3;
pub const SEARCH_STATE_LOOK: i32 = 4;

// `ai_kickdriver_params::state` (`jp_ai_entity.h:668-670`).
pub const KICKDRIVER_STATE_GOTO: i32 = 0;
pub const KICKDRIVER_STATE_KICKED: i32 = 1;
pub const KICKDRIVER_STATE_WAIT: i32 = 2;

// `ai_hostilecoverage_params::state` (`jp_ai_entity.h:1397-1401`).
pub const HOSTILECOVERAGE_STATE_NEW: i32 = 0;
pub const HOSTILECOVERAGE_STATE_POSE: i32 = 1;
pub const HOSTILECOVERAGE_STATE_POSE_TURNED: i32 = 2;
pub const HOSTILECOVERAGE_STATE_LOOK: i32 = 3;
pub const HOSTILECOVERAGE_STATE_WATCH: i32 = 4;

// `ai_carjump_params::flags` (`jp_ai_entity.h:685`).
pub const CARJUMPF_ASKED: u32 = 0x1;

// `ai_car_params::state` (`jp_ai_entity.h:697-704`).
pub const CARSTOP_STATE_FINDWAY: i32 = 0;
pub const CARSTOP_STATE_WALK: i32 = 1;
pub const CARSTOP_STATE_KNOCK: i32 = 2;
pub const CARSTOP_STATE_DODGE: i32 = 3;
pub const CARAIM_STATE_FINDWAY: i32 = 0;
pub const CARAIM_STATE_WALK: i32 = 1;
pub const CARAIM_STATE_AIM: i32 = 2;

// `ai_policecall_params::state` (`jp_ai_entity.h:719-725`).
pub const POLICECALL_STATE_WALK: i32 = 0;
pub const POLICECALL_STATE_FACE: i32 = 1;
pub const POLICECALL_STATE_COME: i32 = 2;
pub const POLICECALL_STATE_DIAL: i32 = 3;
pub const POLICECALL_STATE_TALK: i32 = 4;
pub const POLICECALL_STATE_REPORT: i32 = 5;
pub const POLICECALL_STATE_HANGUP: i32 = 6;

// `ai_strafehim_params::flags` / `ai_strafebeware_params::flags` (`jp_ai_entity.h:741-750`).
pub const STRAFEDIR_MASK: u32 = 0x0f;
pub const STRAFEDIR_CHOSEN: u32 = 0x10;
pub const STRAFEDIR_FRONT: u32 = 0;
pub const STRAFEDIR_FRONT_RIGHT: u32 = 1;
pub const STRAFEDIR_RIGHT: u32 = 2;
pub const STRAFEDIR_BACK_RIGHT: u32 = 3;
pub const STRAFEDIR_BACK: u32 = 4;
pub const STRAFEDIR_BACK_LEFT: u32 = 5;
pub const STRAFEDIR_LEFT: u32 = 6;
pub const STRAFEDIR_FRONT_LEFT: u32 = 7;

// `ai_action::flags` and `ai_action::result` (`jp_ai_entity.h:769-781`).
pub const AIACTIONF_STOP: u32 = 0x01;
pub const AIACTIONF_ABORT: u32 = 0x80;
pub const ACTIONRES_DONE: i32 = 1;
pub const ACTIONRES_IDLE: i32 = 2;
pub const ACTIONRES_BUSY: i32 = 3;

/// Native sentinel direction index (`666`) used in `ai_space_coverage::Compute` and
/// `ai_action_manager::NewHostileCoverage`.
pub const COVERAGE_NO_LOOK: u32 = 666;

/// Native initial `pos.y` sentinel (`666.0f`) in `ai_action_manager::NewKickDriver`.
pub const KICKDRIVER_INIT_Y: f32 = 666.0;

/// Native `NewFollowInRail` lead time (`+2000` ms).
pub const FOLLOWINRAIL_LEAD_TIME_MS: u32 = 2_000;

/// Native `NewPoliceAction` random look-delay upper bound (`rnd(4000)` ms).
pub const POLICEACTION_LOOK_DELAY_MAX_MS: u32 = 4_000;

/// Native `NewHostileCoverage` initial `next_time` offset (`+500` ms).
pub const HOSTILECOVERAGE_INIT_DELAY_MS: u32 = 500;

/// Native `NewStrafeHim` / `NewStrafeBeware` duration (`+800` ms / `0x320`).
pub const STRAFE_REACTION_DURATION_MS: u32 = 800;

/// Anti-OOM upper bound on actions stored in any single queue (`jobs`, `idles`, `modifiers`).
pub const MAX_ACTIONS_PER_LIST: usize = 4_096;

/// Anti-OOM upper bound on hostile actor entries copied into `ai_hostilecoverage_params::actors`.
pub const MAX_HOSTILE_ACTORS: usize = 1_024;

/// Anti-OOM upper bound on retained destroyed-action audit entries.
pub const MAX_DESTROYED_LOG: usize = 4_096;

/// Type alias for the 8 horizontal coverage buckets (`Dir8TableN`).
pub type Dir8Weights = [f32; 8];

/// Type alias for row-major 4x4 matrix storage.
pub type Mat4Elements = [f32; 16];

/// Borrowed actor handle (`C_actor *` / `C_human *` / `C_car *`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub struct ActorId(pub u32);

/// Owned `ai_path *` handle tracked for deterministic cleanup on action destruction.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub struct PathId(pub u32);

/// 3D vector mirroring `S_vector`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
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

    /// Replaces any non-finite component with `0.0`.
    pub fn sanitized(self) -> Self {
        Self {
            x: sanitize_f32(self.x),
            y: sanitize_f32(self.y),
            z: sanitize_f32(self.z),
        }
    }

    pub fn scale(self, factor: f32) -> Self {
        let f = sanitize_f32(factor);
        Self::new(
            sanitize_f32(self.x * f),
            sanitize_f32(self.y * f),
            sanitize_f32(self.z * f),
        )
    }

    /// Mirrors `S_vector::Normalize` (`ls3df/I3D/I3d_math.h:239-256`) with finite guards.
    pub fn normalized(self) -> Self {
        let mut v = self.sanitized();
        let sq = v.x * v.x + v.y * v.y + v.z * v.z;
        if !sq.is_finite() {
            return Self::new(0.0, 1.0, 0.0);
        }
        if (sq - 1.0).abs() < MRG_ZERO {
            return v;
        }
        if sq < MRG_ZERO {
            if v.x != 0.0 {
                v.x = if v.x < 0.0 { -1.0 } else { 1.0 };
            } else if v.z != 0.0 {
                v.z = if v.z < 0.0 { -1.0 } else { 1.0 };
            } else {
                v.y = if v.y < 0.0 { -1.0 } else { 1.0 };
            }
            return v;
        }
        let len = sq.sqrt();
        if !len.is_finite() || len <= 0.0 {
            return Self::new(0.0, 1.0, 0.0);
        }
        let inv = 1.0 / len;
        Self::new(
            sanitize_f32(v.x * inv),
            sanitize_f32(v.y * inv),
            sanitize_f32(v.z * inv),
        )
    }

    /// Row-vector multiplication matching `S_vector::operator*=(const S_matrix &)`
    /// (`ls3df/I3D/I3d_math.cpp:813-823`).
    pub fn transform_by_matrix(self, m: &Mat4) -> Self {
        let v = self.sanitized();
        let e = &m.elements;
        let fx = v.x * e[0] + v.y * e[4] + v.z * e[8] + e[12];
        let fy = v.x * e[1] + v.y * e[5] + v.z * e[9] + e[13];
        let fz = v.x * e[2] + v.y * e[6] + v.z * e[10] + e[14];
        Self::new(sanitize_f32(fx), sanitize_f32(fy), sanitize_f32(fz))
    }
}

impl Sub for Vec3 {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self::Output {
        Self::new(
            sanitize_f32(self.x - rhs.x),
            sanitize_f32(self.y - rhs.y),
            sanitize_f32(self.z - rhs.z),
        )
    }
}

/// Row-major 4x4 matrix mirroring `S_matrix`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat4 {
    pub elements: Mat4Elements,
}

impl Mat4 {
    pub const fn identity() -> Self {
        Self {
            elements: [
                1.0, 0.0, 0.0, 0.0, //
                0.0, 1.0, 0.0, 0.0, //
                0.0, 0.0, 1.0, 0.0, //
                0.0, 0.0, 0.0, 1.0,
            ],
        }
    }
}

/// Quaternion mirroring `S_quat` (`s` = scalar `w`, `(x, y, z)` = vector `v`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quat {
    pub s: f32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Default for Quat {
    fn default() -> Self {
        Self {
            s: 1.0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }
    }
}

impl Quat {
    pub const fn new(s: f32, x: f32, y: f32, z: f32) -> Self {
        Self { s, x, y, z }
    }

    /// Mirrors `S_quat::RotationMatrix` (`ls3df/I3D/I3d_math.cpp:960-997`) with non-finite guards.
    pub fn rotation_matrix(self) -> Mat4 {
        if !self.s.is_finite()
            || !self.x.is_finite()
            || !self.y.is_finite()
            || !self.z.is_finite()
            || self.s.abs() >= 1.0
        {
            return Mat4::identity();
        }
        let x2 = self.x + self.x;
        let y2 = self.y + self.y;
        let z2 = self.z + self.z;
        let xx = self.x * x2;
        let xy = self.x * y2;
        let xz = self.x * z2;
        let yy = self.y * y2;
        let yz = self.y * z2;
        let zz = self.z * z2;
        let wx = self.s * x2;
        let wy = self.s * y2;
        let wz = self.s * z2;
        let mut m = Mat4::identity();
        m.elements[0] = sanitize_f32(1.0 - (yy + zz));
        m.elements[1] = sanitize_f32(xy - wz);
        m.elements[2] = sanitize_f32(xz + wy);
        m.elements[4] = sanitize_f32(xy + wz);
        m.elements[5] = sanitize_f32(1.0 - (xx + zz));
        m.elements[6] = sanitize_f32(yz - wx);
        m.elements[8] = sanitize_f32(xz - wy);
        m.elements[9] = sanitize_f32(yz + wx);
        m.elements[10] = sanitize_f32(1.0 - (xx + yy));
        m
    }
}

/// Native `Dir8TableN` unit horizontal directions (`game/ai/jp_ai_checkbuild.cpp:102-111`).
pub const DIR8_TABLE_N: [Vec3; 8] = [
    Vec3::new(0.0, 0.0, 1.0),
    Vec3::new(0.707_106_77, 0.0, 0.707_106_77),
    Vec3::new(1.0, 0.0, 0.0),
    Vec3::new(0.707_106_77, 0.0, -0.707_106_77),
    Vec3::new(0.0, 0.0, -1.0),
    Vec3::new(-0.707_106_77, 0.0, -0.707_106_77),
    Vec3::new(-1.0, 0.0, 0.0),
    Vec3::new(-0.707_106_77, 0.0, 0.707_106_77),
];

/// Sanitizes an `f32` against NaN and infinity.
#[inline]
fn sanitize_f32(value: f32) -> f32 {
    if value.is_finite() {
        value
    } else {
        0.0
    }
}

/// Safe squared distance/range computation guarded against NaN and overflow to infinity.
#[inline]
fn safe_square_f32(value: f32) -> f32 {
    let v = sanitize_f32(value);
    let sq = v * v;
    if sq.is_finite() {
        sq
    } else {
        f32::MAX
    }
}

/// Mirrors `AngleTo2` (`game/actors/C_actor.cpp:1758-1768`).
fn angle_to_2d(ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let aa = ay.atan2(ax);
    let ab = by.atan2(bx);
    let mut angle = ab - aa;
    if !angle.is_finite() {
        return 0.0;
    }
    if angle < -PI {
        angle += PI * 2.0;
    }
    if angle > PI {
        angle -= PI * 2.0;
    }
    angle
}

/// Mirrors `ai_manager::GetOrientation` (`game/ai/jp_ai_checkbuild.cpp:76-95`), wrapped safely into `0..8`.
pub fn get_orientation_dir8(dir: Vec3) -> usize {
    let mut fx = sanitize_f32(dir.x);
    let mut fz = sanitize_f32(dir.z);
    let len_sq = fx * fx + fz * fz;
    if len_sq.is_finite() {
        let len = len_sq.sqrt();
        if len.is_finite() && len > MRG_ZERO {
            let inv = 1.0 / len;
            fx *= inv;
            fz *= inv;
        }
    }
    let mut angle = angle_to_2d(fx, fz, DIR8_TABLE_N[0].x, DIR8_TABLE_N[0].z);
    if angle < 0.0 {
        angle += 2.0 * PI;
    }
    let scaled = (angle + PI / 8.0) * (4.0 / PI);
    if !scaled.is_finite() || scaled < 0.0 {
        return 0;
    }
    (scaled as usize) & 7
}

/// Directional watch weights around a position (`ai_space_coverage`, `jp_ai_entity.h:1375-1393`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AiSpaceCoverage {
    pub pos: Vec3,
    pub coverage: Dir8Weights,
    pub preffer: Dir8Weights,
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
            dir: COVERAGE_NO_LOOK,
        }
    }
}

impl AiSpaceCoverage {
    /// Mirrors `ai_space_coverage::Compute` (`jp_ai_entity.cpp:16508-16518`).
    pub fn compute(&mut self, pos: Vec3, space_mask: u32, threshold: f32, game_time: u32) {
        self.space = space_mask;
        self.threshold = sanitize_f32(threshold);
        self.pos = pos.sanitized();
        self.next_time = game_time;
        self.dir = COVERAGE_NO_LOOK;
        self.coverage = [0.0; 8];
        self.preffer = [0.0; 8];
    }

    /// Mirrors `ai_space_coverage::Preffer` (`jp_ai_entity.cpp:16561-16568`).
    pub fn preffer(&mut self, dir: Vec3, amount: f32, add: bool) {
        let look = get_orientation_dir8(dir);
        let safe_amount = sanitize_f32(amount);
        if add {
            self.preffer[look] = sanitize_f32(self.preffer[look] + safe_amount);
        } else {
            self.preffer[look] = safe_amount;
        }
    }
}

/// Shooter fire cone (`ai_fire_area`, `jp_ai_entity.h:30-39`, 0x28 bytes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AiFireArea {
    pub pos: Vec3,
    pub dir: Vec3,
    pub range: f32,
    pub cos_near: f32,
    pub cos_far: f32,
    pub cos_dot: f32,
}

impl AiFireArea {
    pub fn sanitized(self) -> Self {
        Self {
            pos: self.pos.sanitized(),
            dir: self.dir.sanitized(),
            range: sanitize_f32(self.range),
            cos_near: sanitize_f32(self.cos_near).clamp(-1.0, 1.0),
            cos_far: sanitize_f32(self.cos_far).clamp(-1.0, 1.0),
            cos_dot: sanitize_f32(self.cos_dot).clamp(-1.0, 1.0),
        }
    }
}

/// `ai_followinrail_params` (`jp_ai_entity.h:588-593`, 0x14 bytes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FollowInRailParams {
    pub pos: Vec3,
    pub state: i32,
    pub human: ActorId,
}

/// `ai_policeaction_params` (`jp_ai_entity.h:615-643`, 0x60 bytes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PoliceActionParams {
    pub target_pos: Vec3,
    pub last_pos: Vec3,
    pub last_dir: Vec3,
    pub path_range: f32,
    pub path_time: u32,
    pub last_pos_time: u32,
    pub state_time: u32,
    pub state: i32,
    pub way_mode: u32,
    pub look_timer: u32,
    pub look_delay: u32,
    pub mode: i32,
    pub call_time: u32,
    pub chase_timer: u32,
    pub warn_time: u32,
    pub warn_count: u32,
    pub target: ActorId,
    pub path: Option<PathId>,
}

/// `ai_search_params` (`jp_ai_entity.h:651-664`, 0x34 bytes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SearchParams {
    pub pos: Vec3,
    pub pos2: Vec3,
    pub max_center_dist_sq: f32,
    pub look_until: u32,
    pub state: i32,
    pub way_mode: u32,
    pub look_timer: u32,
    pub back_look_timer: u32,
    pub path: Option<PathId>,
}

/// `ai_kickdriver_params` (`jp_ai_entity.h:671-681`, 0x28 bytes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KickDriverParams {
    pub pos: Vec3,
    pub max_dist_sq: f32,
    pub door_dist_sq: f32,
    pub way_mode: u32,
    pub state: i32,
    pub car: Option<ActorId>,
    pub human: ActorId,
    pub path: Option<PathId>,
}

/// `ai_hostilecoverage_params` (`jp_ai_entity.h:1402-1413`, 0x84 bytes).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HostileCoverageParams {
    pub coverage: AiSpaceCoverage,
    pub look_dir: Vec3,
    pub next_time: u32,
    pub interval: u32,
    pub look: u32,
    pub state: i32,
    pub look_dot: f32,
    pub entity: ActorId,
    pub actors: Option<Vec<ActorId>>,
}

/// `ai_carjump_params` (`jp_ai_entity.h:686-693`, 0x10 bytes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarJumpParams {
    pub flags: u32,
    pub check_time: u32,
    pub unknown_8: i32,
    pub unknown_c: i32,
}

/// `ai_car_params` (`jp_ai_entity.h:707-715`, 0x20 bytes; shared by `AIACTION_CARSTOP` and `AIACTION_CARAIM`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarActionParams {
    pub pos: Vec3,
    pub state: i32,
    pub time: u32,
    pub way_mode: u32,
    pub path: Option<PathId>,
    pub car: ActorId,
}

/// `ai_policecall_params` (`jp_ai_entity.h:727-737`, 0x30 bytes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PoliceCallParams {
    pub pos: Vec3,
    pub phone_pos: Vec3,
    pub deadline: u32,
    pub next_check: u32,
    pub phone: u32,
    pub state: i32,
    pub way_mode: u32,
    pub path: Option<PathId>,
}

/// `ai_strafehim_params` (`jp_ai_entity.h:752-757`, 0x0c bytes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StrafeHimParams {
    pub flags: u32,
    pub time: u32,
    pub human: ActorId,
}

/// `ai_strafebeware_params` (`jp_ai_entity.h:759-764`, 0x30 bytes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StrafeBewareParams {
    pub area: AiFireArea,
    pub flags: u32,
    pub time: u32,
}

/// Typed payload stored in [`AiAction::params`].
#[derive(Clone, Debug, PartialEq)]
pub enum AiActionParams {
    FollowInRail(FollowInRailParams),
    PoliceAction(PoliceActionParams),
    Search(SearchParams),
    KickDriver(KickDriverParams),
    HostileCoverage(Box<HostileCoverageParams>),
    CarJump(CarJumpParams),
    CarStop(CarActionParams),
    CarAim(CarActionParams),
    PoliceCall(PoliceCallParams),
    StrafeHim(StrafeHimParams),
    StrafeBeware(StrafeBewareParams),
    /// Generic action payload (for actions constructed elsewhere and managed via queue ops).
    External {
        path: Option<PathId>,
    },
}

impl AiActionParams {
    /// Extracts the owned path handle (if any) released by `DestroyAction`.
    pub fn owned_path(&self) -> Option<PathId> {
        match self {
            Self::PoliceAction(p) => p.path,
            Self::Search(p) => p.path,
            Self::KickDriver(p) => p.path,
            Self::CarStop(p) | Self::CarAim(p) => p.path,
            Self::PoliceCall(p) => p.path,
            Self::External { path } => *path,
            Self::FollowInRail(_)
            | Self::HostileCoverage(_)
            | Self::CarJump(_)
            | Self::StrafeHim(_)
            | Self::StrafeBeware(_) => None,
        }
    }
}

/// One queued AI job, modifier, or idle (`ai_action`, `jp_ai_entity.h:784-798`, 0x24 bytes).
#[derive(Clone, Debug, PartialEq)]
pub struct AiAction {
    pub action_type: u32,
    pub uid: u32,
    pub job_uid: u32,
    pub parent_id: u32,
    pub time: u32,
    pub params_size: u32,
    pub flags: u32,
    pub result: i32,
    pub params: AiActionParams,
}

/// Actor identity paired with its world position (`act->GetFrame()->GetWorldPos()`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ActorPlacement {
    pub actor: ActorId,
    pub world_pos: Vec3,
}

/// Reference to a vehicle occupied by a human (`human->GetCar()` + `GetType()`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ActorCarRef {
    pub car: ActorId,
    pub actor_type: u32,
}

/// Target and distance specification for [`AiActionCombatManager::new_kick_driver`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KickDriverTarget {
    pub human: ActorId,
    pub car: Option<ActorCarRef>,
    pub max_dist: f32,
    pub door_dist: f32,
}

/// Entity context for [`AiActionCombatManager::new_hostile_coverage`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HostileCoverageEntity {
    pub actor: ActorId,
    pub head_world_pos: Vec3,
    pub space_mask: u32,
    pub space_threshold: f32,
}

/// Sensor + character-log sample for one hostile actor evaluated by `NewHostileCoverage`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HostileActorSensorSample {
    pub actor: ActorId,
    /// `Some(pos)` when `GetSensors()->Sniff(actor, &pos, ...)` succeeds, else `None`.
    pub sniffed_pos: Option<Vec3>,
    /// `Some(ohrozeni)` when `GetLogs()->GetLog(actor)` exists; `None` falls back to `1.0f`.
    pub threat_level: Option<f32>,
}

/// Source geometry of a `C_game::S_Telephone` entry (`game/mission/game.h:217-222`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TelephoneGeometry {
    /// Active scene `I3D_frame *` (`GetWorldPos`, `GetWorldDir`).
    SceneFrame { world_pos: Vec3, world_dir: Vec3 },
    /// Base-block `S_cache_model_inbb *` (`pos`, `rot`).
    CacheModel { pos: Vec3, rot: Quat },
}

/// One telephone entry from `C_game::telephones` (`game/mission/game.h:217-222`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TelephoneRecord {
    pub geometry: TelephoneGeometry,
    /// `false` = police alarm box (`case 0`), `true` = phone booth (`case 1`).
    pub phone_box: bool,
}

/// Call parameters for [`AiActionCombatManager::new_police_call`].
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PoliceCallSpec {
    pub phone: u32,
    pub duration_ms: u32,
    pub way_mode: u32,
    pub path: Option<PathId>,
}

/// Record of an action destroyed by queue teardown (`NewJob`, `NewModifier`, `NewIdle`,
/// `NextJob`, `NextModifier`, `NextIdle`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DestroyedActionRecord {
    pub uid: u32,
    pub action_type: u32,
    pub released_path: Option<PathId>,
    pub cleared_actor_list: bool,
}

/// Safe Rust port of `ai_action_manager` combat constructors and action-stack operations
/// (`Game.exe` `0x125d70..=0x127b70`).
#[derive(Clone, Debug)]
pub struct AiActionCombatManager {
    jobs: Vec<AiAction>,
    idles: Vec<AiAction>,
    modifiers: Vec<AiAction>,
    uid: u32,
    rng_state: u32,
    destroyed_log: Vec<DestroyedActionRecord>,
}

impl Default for AiActionCombatManager {
    fn default() -> Self {
        Self::new()
    }
}

impl AiActionCombatManager {
    /// Creates an empty manager with `uid = 0` and default VC6 CRT seed `1`.
    pub fn new() -> Self {
        Self {
            jobs: Vec::new(),
            idles: Vec::new(),
            modifiers: Vec::new(),
            uid: 0,
            rng_state: 1,
            destroyed_log: Vec::new(),
        }
    }

    /// Sets the deterministic VC6 CRT `rand()` LCG seed (used by `NewPoliceAction`'s `rnd(4000)`).
    pub fn set_rng_seed(&mut self, seed: u32) {
        self.rng_state = seed;
    }

    /// Returns the last generated UID (`ai_action_manager::uid`).
    pub fn last_uid(&self) -> u32 {
        self.uid
    }

    pub fn jobs(&self) -> &[AiAction] {
        &self.jobs
    }

    pub fn idles(&self) -> &[AiAction] {
        &self.idles
    }

    pub fn modifiers(&self) -> &[AiAction] {
        &self.modifiers
    }

    /// Drains the bounded destruction audit log (useful for verifying LIFO teardown & path release).
    pub fn take_destroyed_log(&mut self) -> Vec<DestroyedActionRecord> {
        std::mem::take(&mut self.destroyed_log)
    }

    /// Internal `ai_action_manager::GenUID` (`++uid` with wrapping arithmetic).
    fn gen_uid(&mut self) -> u32 {
        self.uid = self.uid.wrapping_add(1);
        self.uid
    }

    /// Mirrors `rnd(int n)` (`game/actors/C_actor.cpp:1743-1748`) using the VC6 CRT LCG.
    fn next_rnd(&mut self, bound: u32) -> u32 {
        if bound == 0 {
            return 0;
        }
        self.rng_state = self.rng_state.wrapping_mul(214_013).wrapping_add(2_531_011);
        let raw = (self.rng_state >> 16) & 0x7fff;
        raw % bound
    }

    /// Mirrors `ai_action_manager::DestroyAction` (`jp_ai_entity.cpp:11942-12160`).
    fn destroy_action(&mut self, mut action: AiAction) {
        let released_path = action.params.owned_path();
        let mut cleared_actor_list = false;
        if let AiActionParams::HostileCoverage(ref mut params) = action.params {
            if let Some(ref mut list) = params.actors {
                list.clear();
                cleared_actor_list = true;
            }
            params.actors = None;
        }
        if self.destroyed_log.len() < MAX_DESTROYED_LOG && self.destroyed_log.try_reserve(1).is_ok()
        {
            self.destroyed_log.push(DestroyedActionRecord {
                uid: action.uid,
                action_type: action.action_type,
                released_path,
                cleared_actor_list,
            });
        }
    }

    /// Mirrors `ai_action_manager::Clear` (`jp_ai_entity.cpp:11916-11930`) for `NewJob`.
    fn clear_all(&mut self, reset_uid: bool) {
        while let Some(job) = self.jobs.pop() {
            self.destroy_action(job);
        }
        while let Some(idle) = self.idles.pop() {
            self.destroy_action(idle);
        }
        while let Some(modifier) = self.modifiers.pop() {
            self.destroy_action(modifier);
        }
        if reset_uid {
            self.uid = 0;
        }
    }

    /// Bounded, anti-OOM push into one of the three internal action stacks.
    fn push_bounded(list: &mut Vec<AiAction>, action: AiAction) -> bool {
        if list.len() >= MAX_ACTIONS_PER_LIST {
            return false;
        }
        if list.try_reserve(1).is_err() {
            return false;
        }
        list.push(action);
        true
    }

    /// FUNCTION: GAME VA `0x525d70`, RVA `0x125d70` (`ai_action_manager::NewFollowInRail`,
    /// `jp_ai_entity.cpp:12845-12865`).
    ///
    /// Allocates an `AIACTION_FOLLOWINRAIL` action. When `entity_inner_entry` is `Some(pos)`
    /// (representing `entity->GetCar() != NULL` and `C_railway::GetInnerEntry` output),
    /// `params.pos` is populated with `pos`. `action.time` is set to `game_time + 2000` (saturated).
    pub fn new_follow_in_rail(
        &mut self,
        human: ActorId,
        entity_inner_entry: Option<Vec3>,
        job_uid: u32,
        game_time: u32,
    ) -> AiAction {
        let uid = self.gen_uid();
        let pos = entity_inner_entry.map_or(Vec3::ZERO, Vec3::sanitized);
        let params = FollowInRailParams {
            pos,
            state: FOLLOWINRAIL_STATE_WALK,
            human,
        };
        AiAction {
            action_type: AIACTION_FOLLOWINRAIL,
            uid,
            job_uid,
            parent_id: job_uid,
            time: game_time.saturating_add(FOLLOWINRAIL_LEAD_TIME_MS),
            params_size: PARAMS_SIZE_FOLLOWINRAIL,
            flags: 0,
            result: 0,
            params: AiActionParams::FollowInRail(params),
        }
    }

    /// FUNCTION: GAME VA `0x525e30`, RVA `0x125e30` (`ai_action_manager::NewPoliceAction`,
    /// `jp_ai_entity.cpp:12869-12899`).
    ///
    /// Allocates an `AIACTION_POLICEACTION` action starting in `POLICEACTION_STATE_CHASE`,
    /// timestamped at `game_time` with `look_delay = rnd(4000)`.
    pub fn new_police_action(
        &mut self,
        target: ActorPlacement,
        mode: i32,
        path_range: f32,
        way_mode: u32,
        job_uid: u32,
        game_time: u32,
    ) -> AiAction {
        let uid = self.gen_uid();
        let look_delay = self.next_rnd(POLICEACTION_LOOK_DELAY_MAX_MS);
        let params = PoliceActionParams {
            target_pos: target.world_pos.sanitized(),
            last_pos: Vec3::ZERO,
            last_dir: Vec3::ZERO,
            path_range: sanitize_f32(path_range),
            path_time: game_time,
            last_pos_time: game_time,
            state_time: game_time,
            state: POLICEACTION_STATE_CHASE,
            way_mode,
            look_timer: 0,
            look_delay,
            mode,
            call_time: 0,
            chase_timer: 0,
            warn_time: game_time,
            warn_count: 0,
            target: target.actor,
            path: None,
        };
        AiAction {
            action_type: AIACTION_POLICEACTION,
            uid,
            job_uid,
            parent_id: job_uid,
            time: game_time,
            params_size: PARAMS_SIZE_POLICEACTION,
            flags: 0,
            result: 0,
            params: AiActionParams::PoliceAction(params),
        }
    }

    /// FUNCTION: GAME VA `0x525f30`, RVA `0x125f30` (`ai_action_manager::NewSearch`,
    /// `jp_ai_entity.cpp:12903-12927`).
    ///
    /// Allocates an `AIACTION_SEARCH` action anchored at `actor_pos` (stored in both `pos` and
    /// `pos2`), with `max_center_dist_sq = range * range` and initial `state = SEARCH_STATE_WALK`.
    pub fn new_search(
        &mut self,
        actor_pos: Vec3,
        range: f32,
        way_mode: u32,
        job_uid: u32,
        game_time: u32,
    ) -> AiAction {
        let uid = self.gen_uid();
        let act_pos = actor_pos.sanitized();
        let params = SearchParams {
            pos: act_pos,
            pos2: act_pos,
            max_center_dist_sq: safe_square_f32(range),
            look_until: 0,
            state: SEARCH_STATE_WALK,
            way_mode,
            look_timer: 0,
            back_look_timer: 0,
            path: None,
        };
        AiAction {
            action_type: AIACTION_SEARCH,
            uid,
            job_uid,
            parent_id: job_uid,
            time: game_time,
            params_size: PARAMS_SIZE_SEARCH,
            flags: 0,
            result: 0,
            params: AiActionParams::Search(params),
        }
    }

    /// FUNCTION: GAME VA `0x526000`, RVA `0x126000` (`ai_action_manager::NewKickDriver`,
    /// `jp_ai_entity.cpp:12931-12956`).
    ///
    /// Allocates an `AIACTION_KICKDRIVER` action. `params.car` is set only when the human's
    /// vehicle has `actor_type == ACTOR_CAR`. `params.pos` is initialized to `(0.0, 666.0, 0.0)`,
    /// and `action.time` is `game_time` iff `path.is_some()`, else `0`.
    pub fn new_kick_driver(
        &mut self,
        target: KickDriverTarget,
        way_mode: u32,
        path: Option<PathId>,
        job_uid: u32,
        game_time: u32,
    ) -> AiAction {
        let uid = self.gen_uid();
        let car = match target.car {
            Some(c) if c.actor_type == ACTOR_CAR => Some(c.car),
            _ => None,
        };
        let params = KickDriverParams {
            pos: Vec3::new(0.0, KICKDRIVER_INIT_Y, 0.0),
            max_dist_sq: safe_square_f32(target.max_dist),
            door_dist_sq: safe_square_f32(target.door_dist),
            way_mode,
            state: KICKDRIVER_STATE_GOTO,
            car,
            human: target.human,
            path,
        };
        AiAction {
            action_type: AIACTION_KICKDRIVER,
            uid,
            job_uid,
            parent_id: job_uid,
            time: if path.is_some() { game_time } else { 0 },
            params_size: PARAMS_SIZE_KICKDRIVER,
            flags: 0,
            result: 0,
            params: AiActionParams::KickDriver(params),
        }
    }

    /// FUNCTION: GAME VA `0x5260f0`, RVA `0x1260f0` (`ai_action_manager::NewHostileCoverage`,
    /// `jp_ai_entity.cpp:12960-12998`).
    ///
    /// Allocates an `AIACTION_HOSTILECOVERAGE` action in `HOSTILECOVERAGE_STATE_WATCH` (`4`),
    /// initializes its 8-way `ai_space_coverage` at `entity.head_world_pos`, and accumulates
    /// directional preferences for every sniffed hostile actor (weighted by `log.ohrozeni` or
    /// `1.0` when no character log exists).
    pub fn new_hostile_coverage(
        &mut self,
        entity: HostileCoverageEntity,
        interval: u32,
        actors: Option<&[HostileActorSensorSample]>,
        job_uid: u32,
        game_time: u32,
    ) -> AiAction {
        let uid = self.gen_uid();
        let head = entity.head_world_pos.sanitized();
        let mut coverage = AiSpaceCoverage::default();
        coverage.compute(head, entity.space_mask, entity.space_threshold, game_time);

        let owned_actors = match actors {
            Some(samples) => {
                let capped_len = samples.len().min(MAX_HOSTILE_ACTORS);
                let mut ids = Vec::new();
                if ids.try_reserve(capped_len).is_ok() {
                    for sample in &samples[..capped_len] {
                        ids.push(sample.actor);
                        if let Some(sniff_pos) = sample.sniffed_pos {
                            let dir = (sniff_pos.sanitized() - head).normalized();
                            let weight = sample.threat_level.unwrap_or(1.0);
                            coverage.preffer(dir, weight, true);
                        }
                    }
                }
                Some(ids)
            }
            None => None,
        };

        let params = HostileCoverageParams {
            coverage,
            look_dir: Vec3::ZERO,
            next_time: game_time.saturating_add(HOSTILECOVERAGE_INIT_DELAY_MS),
            interval,
            look: COVERAGE_NO_LOOK,
            state: HOSTILECOVERAGE_STATE_WATCH,
            look_dot: 0.0,
            entity: entity.actor,
            actors: owned_actors,
        };
        AiAction {
            action_type: AIACTION_HOSTILECOVERAGE,
            uid,
            job_uid,
            parent_id: job_uid,
            time: game_time,
            params_size: PARAMS_SIZE_HOSTILECOVERAGE,
            flags: 0,
            result: 0,
            params: AiActionParams::HostileCoverage(Box::new(params)),
        }
    }

    /// FUNCTION: GAME VA `0x5263e0`, RVA `0x1263e0` (`ai_action_manager::NewCarJump`,
    /// `jp_ai_entity.cpp:13002-13018`).
    pub fn new_car_jump(&mut self, flags: u32, job_uid: u32, game_time: u32) -> AiAction {
        let uid = self.gen_uid();
        let params = CarJumpParams {
            flags,
            check_time: 0,
            unknown_8: 0,
            unknown_c: 0,
        };
        AiAction {
            action_type: AIACTION_CARJUMP,
            uid,
            job_uid,
            parent_id: job_uid,
            time: game_time,
            params_size: PARAMS_SIZE_CARJUMP,
            flags: 0,
            result: 0,
            params: AiActionParams::CarJump(params),
        }
    }

    /// FUNCTION: GAME VA `0x526450`, RVA `0x126450` (`ai_action_manager::NewCarStop`,
    /// `jp_ai_entity.cpp:13022-13042`).
    pub fn new_car_stop(
        &mut self,
        _act: ActorId,
        car: ActorId,
        way_mode: u32,
        pos: Vec3,
        job_uid: u32,
        game_time: u32,
    ) -> AiAction {
        let uid = self.gen_uid();
        let params = CarActionParams {
            pos: pos.sanitized(),
            state: CARSTOP_STATE_FINDWAY,
            time: 0,
            way_mode,
            path: None,
            car,
        };
        AiAction {
            action_type: AIACTION_CARSTOP,
            uid,
            job_uid,
            parent_id: job_uid,
            time: game_time,
            params_size: PARAMS_SIZE_CAR,
            flags: 0,
            result: 0,
            params: AiActionParams::CarStop(params),
        }
    }

    /// FUNCTION: GAME VA `0x5264e0`, RVA `0x1264e0` (`ai_action_manager::NewCarAim`,
    /// `jp_ai_entity.cpp:13046-13066`).
    pub fn new_car_aim(
        &mut self,
        _act: ActorId,
        car: ActorId,
        way_mode: u32,
        pos: Vec3,
        job_uid: u32,
        game_time: u32,
    ) -> AiAction {
        let uid = self.gen_uid();
        let params = CarActionParams {
            pos: pos.sanitized(),
            state: CARAIM_STATE_FINDWAY,
            time: 0,
            way_mode,
            path: None,
            car,
        };
        AiAction {
            action_type: AIACTION_CARAIM,
            uid,
            job_uid,
            parent_id: job_uid,
            time: game_time,
            params_size: PARAMS_SIZE_CAR,
            flags: 0,
            result: 0,
            params: AiActionParams::CarAim(params),
        }
    }

    /// FUNCTION: GAME VA `0x526570`, RVA `0x126570` (`ai_action_manager::NewPoliceCall`,
    /// `jp_ai_entity.cpp:13070-13112`).
    ///
    /// Resolves the stand position (`params.pos`) and handset position (`params.phone_pos`)
    /// from `telephones[spec.phone]`, using either the live frame world direction or the
    /// cache model's `+Z * rot.RotationMatrix()`, and offsetting by alarm-box (`phone_box == false`)
    /// or phone-booth (`phone_box == true`, `side = (dir.z, dir.y - 0.5, -dir.x)`) geometry.
    /// Faithfully sets `params.path = None` (matching the native `params->path = 0`).
    pub fn new_police_call(
        &mut self,
        telephones: &[TelephoneRecord],
        spec: PoliceCallSpec,
        job_uid: u32,
        game_time: u32,
    ) -> AiAction {
        let uid = self.gen_uid();
        let (stand_pos, phone_pos) = match telephones.get(spec.phone as usize) {
            Some(phone_rec) => {
                let (pos, dir) = match phone_rec.geometry {
                    TelephoneGeometry::SceneFrame {
                        world_pos,
                        world_dir,
                    } => (world_pos.sanitized(), world_dir.sanitized()),
                    TelephoneGeometry::CacheModel { pos, rot } => {
                        let rot_mat = rot.rotation_matrix();
                        let dir = Vec3::new(0.0, 0.0, 1.0).transform_by_matrix(&rot_mat);
                        (pos.sanitized(), dir)
                    }
                };
                if phone_rec.phone_box {
                    let side = Vec3::new(dir.z, sanitize_f32(dir.y - 0.5), sanitize_f32(-dir.x));
                    (pos - side.scale(1.3), pos - side.scale(0.3))
                } else {
                    (pos - dir.scale(1.3), pos - dir.scale(0.7))
                }
            }
            None => (Vec3::ZERO, Vec3::ZERO),
        };
        let params = PoliceCallParams {
            pos: stand_pos,
            phone_pos,
            deadline: game_time.saturating_add(spec.duration_ms),
            next_check: 0,
            phone: spec.phone,
            state: POLICECALL_STATE_WALK,
            way_mode: spec.way_mode,
            path: None,
        };
        AiAction {
            action_type: AIACTION_POLICECALL,
            uid,
            job_uid,
            parent_id: job_uid,
            time: game_time,
            params_size: PARAMS_SIZE_POLICECALL,
            flags: 0,
            result: 0,
            params: AiActionParams::PoliceCall(params),
        }
    }

    /// FUNCTION: GAME VA `0x5269f0`, RVA `0x1269f0` (`ai_action_manager::NewStrafeHim`,
    /// `jp_ai_entity.cpp:13116-13133`).
    pub fn new_strafe_him(
        &mut self,
        human: ActorId,
        flags: u32,
        job_uid: u32,
        game_time: u32,
    ) -> AiAction {
        let uid = self.gen_uid();
        let params = StrafeHimParams {
            flags,
            time: game_time.saturating_add(STRAFE_REACTION_DURATION_MS),
            human,
        };
        AiAction {
            action_type: AIACTION_STRAFEHIM,
            uid,
            job_uid,
            parent_id: job_uid,
            time: game_time,
            params_size: PARAMS_SIZE_STRAFEHIM,
            flags: 0,
            result: 0,
            params: AiActionParams::StrafeHim(params),
        }
    }

    /// FUNCTION: GAME VA `0x526a70`, RVA `0x126a70` (`ai_action_manager::NewStrafeBeware`,
    /// `jp_ai_entity.cpp:13137-13154`).
    pub fn new_strafe_beware(
        &mut self,
        area: AiFireArea,
        flags: u32,
        job_uid: u32,
        game_time: u32,
    ) -> AiAction {
        let uid = self.gen_uid();
        let params = StrafeBewareParams {
            area: area.sanitized(),
            flags,
            time: game_time.saturating_add(STRAFE_REACTION_DURATION_MS),
        };
        AiAction {
            action_type: AIACTION_STRAFEBEWARE,
            uid,
            job_uid,
            parent_id: job_uid,
            time: game_time,
            params_size: PARAMS_SIZE_STRAFEBEWARE,
            flags: 0,
            result: 0,
            params: AiActionParams::StrafeBeware(params),
        }
    }

    /// FUNCTION: GAME VA `0x526af0`, RVA `0x126af0` (`ai_action_manager::AddJobA`,
    /// `jp_ai_entity.cpp:13158-13161`).
    pub fn add_job(&mut self, action: AiAction) -> bool {
        Self::push_bounded(&mut self.jobs, action)
    }

    /// FUNCTION: GAME VA `0x526ca0`, RVA `0x126ca0` (`ai_action_manager::NewJob`,
    /// `jp_ai_entity.cpp:13164-13168`).
    ///
    /// Clears all jobs, idles, and modifiers without resetting `uid`, then pushes `action`.
    pub fn new_job(&mut self, action: AiAction) -> bool {
        self.clear_all(false);
        Self::push_bounded(&mut self.jobs, action)
    }

    /// FUNCTION: GAME VA `0x526e50`, RVA `0x126e50` (`ai_action_manager::AddModifier`,
    /// `jp_ai_entity.cpp:13171-13174`).
    pub fn add_modifier(&mut self, action: AiAction) -> bool {
        Self::push_bounded(&mut self.modifiers, action)
    }

    /// FUNCTION: GAME VA `0x527000`, RVA `0x127000` (`ai_action_manager::NewModifier`,
    /// `jp_ai_entity.cpp:13177-13183`).
    ///
    /// Destroys all existing modifiers in reverse order, clears the stack, and pushes `action`.
    pub fn new_modifier(&mut self, action: AiAction) -> bool {
        while let Some(existing) = self.modifiers.pop() {
            self.destroy_action(existing);
        }
        Self::push_bounded(&mut self.modifiers, action)
    }

    /// FUNCTION: GAME VA `0x5271b0`, RVA `0x1271b0` (`ai_action_manager::AddIdle`,
    /// `jp_ai_entity.cpp:13186-13189`).
    pub fn add_idle(&mut self, action: AiAction) -> bool {
        Self::push_bounded(&mut self.idles, action)
    }

    /// FUNCTION: GAME VA `0x527360`, RVA `0x127360` (`ai_action_manager::NewIdle`,
    /// `jp_ai_entity.cpp:13192-13198`).
    ///
    /// Destroys all existing idles in reverse order, clears the stack, and pushes `action`.
    pub fn new_idle(&mut self, action: AiAction) -> bool {
        while let Some(existing) = self.idles.pop() {
            self.destroy_action(existing);
        }
        Self::push_bounded(&mut self.idles, action)
    }

    /// FUNCTION: GAME VA `0x527510`, RVA `0x127510` (`ai_action_manager::AdoptModifiers`,
    /// `jp_ai_entity.cpp:13201-13210`).
    ///
    /// Walks `modifiers` backwards, stopping at the first modifier whose `job_uid != uid`, and
    /// reparents each matching trailing modifier to `parent`.
    pub fn adopt_modifiers(&mut self, uid: u32, parent: u32) {
        for modifier in self.modifiers.iter_mut().rev() {
            if modifier.job_uid != uid {
                break;
            }
            modifier.parent_id = parent;
        }
    }

    /// FUNCTION: GAME VA `0x527550`, RVA `0x127550` (`ai_action_manager::AdoptIdles`,
    /// `jp_ai_entity.cpp:13213-13222`).
    ///
    /// Walks `idles` backwards, stopping at the first idle whose `job_uid != uid`, and reparents
    /// each matching trailing idle to `parent`.
    pub fn adopt_idles(&mut self, uid: u32, parent: u32) {
        for idle in self.idles.iter_mut().rev() {
            if idle.job_uid != uid {
                break;
            }
            idle.parent_id = parent;
        }
    }

    /// FUNCTION: GAME VA `0x527590`, RVA `0x127590` (`ai_action_manager::DeriveJob`,
    /// `jp_ai_entity.cpp:13225-13235`).
    ///
    /// Adopts the current top job's trailing modifiers and idles under `action.uid`, records the
    /// current top job's `uid` as `action.parent_id` (safely `0` if the job stack is empty,
    /// guarding the native null dereference), and pushes `action` onto `jobs`.
    pub fn derive_job(&mut self, mut action: AiAction) -> bool {
        let parent_uid = match self.get_job() {
            Some(job) => {
                let job_uid = job.uid;
                let child_uid = action.uid;
                self.adopt_modifiers(job_uid, child_uid);
                self.adopt_idles(job_uid, child_uid);
                job_uid
            }
            None => 0,
        };
        action.parent_id = parent_uid;
        self.add_job(action)
    }

    /// FUNCTION: GAME VA `0x5275e0`, RVA `0x1275e0` (`ai_action_manager::GetJobA(void)`,
    /// `jp_ai_entity.cpp:13238-13243`).
    pub fn get_job(&self) -> Option<&AiAction> {
        self.jobs.last()
    }

    /// FUNCTION: GAME VA `0x527640`, RVA `0x127640` (`ai_action_manager::NextJob`,
    /// `jp_ai_entity.cpp:13262-13306`).
    ///
    /// Pops and destroys any trailing idles and modifiers belonging to the top job (`job_uid ==
    /// top.uid`), pops and destroys the top job itself, and — when another job remains underneath
    /// (`n > 1`) — resets `time = 0` on all remaining jobs.
    pub fn next_job(&mut self) {
        let n = self.jobs.len();
        if n == 0 {
            return;
        }
        let top_uid = self.jobs[n - 1].uid;
        while let Some(idle) = self.idles.last() {
            if idle.job_uid != top_uid {
                break;
            }
            if let Some(popped) = self.idles.pop() {
                self.destroy_action(popped);
            }
        }
        while let Some(modifier) = self.modifiers.last() {
            if modifier.job_uid != top_uid {
                break;
            }
            if let Some(popped) = self.modifiers.pop() {
                self.destroy_action(popped);
            }
        }
        if let Some(top_job) = self.jobs.pop() {
            self.destroy_action(top_job);
        }
        if n > 1 {
            for job in &mut self.jobs {
                job.time = 0;
            }
        }
    }

    /// FUNCTION: GAME VA `0x527900`, RVA `0x127900` (`ai_action_manager::NextModifier`,
    /// `jp_ai_entity.cpp:13309-13322`).
    pub fn next_modifier(&mut self) {
        if let Some(top) = self.modifiers.pop() {
            self.destroy_action(top);
        }
    }

    /// FUNCTION: GAME VA `0x527980`, RVA `0x127980` (`ai_action_manager::NextIdle`,
    /// `jp_ai_entity.cpp:13325-13338`).
    pub fn next_idle(&mut self) {
        if let Some(top) = self.idles.pop() {
            self.destroy_action(top);
        }
    }

    /// FUNCTION: GAME VA `0x527a00`, RVA `0x127a00` (`ai_action_manager::hasIdle`,
    /// `jp_ai_entity.cpp:13341-13349`).
    ///
    /// Returns `true` if any idle in `idles` belongs to `action.uid` via either `job_uid` or
    /// `parent_id`.
    pub fn has_idle(&self, action: &AiAction) -> bool {
        self.idles
            .iter()
            .rev()
            .any(|idle| action.uid == idle.job_uid || action.uid == idle.parent_id)
    }

    /// FUNCTION: GAME VA `0x527a50`, RVA `0x127a50` (`ai_action_manager::hasAction`,
    /// `jp_ai_entity.cpp:13352-13385`).
    ///
    /// Searches `jobs` backwards for `action_type`; unless `only_jobs` is set, continues backwards
    /// through `modifiers` and then `idles`, returning the first matching action.
    pub fn has_action(&self, action_type: u32, only_jobs: bool) -> Option<&AiAction> {
        if let Some(found) = self
            .jobs
            .iter()
            .rev()
            .find(|job| job.action_type == action_type)
        {
            return Some(found);
        }
        if only_jobs {
            return None;
        }
        if let Some(found) = self
            .modifiers
            .iter()
            .rev()
            .find(|modifier| modifier.action_type == action_type)
        {
            return Some(found);
        }
        self.idles
            .iter()
            .rev()
            .find(|idle| idle.action_type == action_type)
    }

    /// FUNCTION: GAME VA `0x527b30`, RVA `0x127b30` (`ai_action_manager::GetJobA(unsigned int)`,
    /// `jp_ai_entity.cpp:13388-13396`).
    ///
    /// Searches `jobs` backwards for the most recent job of type `action_type`.
    pub fn get_job_by_type(&self, action_type: u32) -> Option<&AiAction> {
        self.jobs
            .iter()
            .rev()
            .find(|job| job.action_type == action_type)
    }

    /// FUNCTION: GAME VA `0x527b70`, RVA `0x127b70` (`ai_action_manager::SignalToChilds`,
    /// `jp_ai_entity.cpp:13399-13414`).
    ///
    /// ORs `signal` into `flags` of every trailing modifier and trailing idle whose `job_uid ==
    /// uid`, stopping each walk at the first non-matching `job_uid`.
    pub fn signal_to_childs(&mut self, signal: u32, uid: u32) {
        for modifier in self.modifiers.iter_mut().rev() {
            if modifier.job_uid != uid {
                break;
            }
            modifier.flags |= signal;
        }
        for idle in self.idles.iter_mut().rev() {
            if idle.job_uid != uid {
                break;
            }
            idle.flags |= signal;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx_eq(a: f32, b: f32, eps: f32) -> bool {
        (a - b).abs() <= eps
    }

    #[test]
    fn new_follow_in_rail_with_and_without_vehicle() {
        let mut mgr = AiActionCombatManager::new();
        let entry = Vec3::new(12.5, 1.2, -4.0);
        let a1 = mgr.new_follow_in_rail(ActorId(7), Some(entry), 99, 5_000);
        assert_eq!(a1.uid, 1);
        assert_eq!(a1.job_uid, 99);
        assert_eq!(a1.parent_id, 99);
        assert_eq!(a1.action_type, AIACTION_FOLLOWINRAIL);
        assert_eq!(a1.params_size, PARAMS_SIZE_FOLLOWINRAIL);
        assert_eq!(a1.time, 7_000);
        assert_eq!(a1.flags, 0);
        assert_eq!(a1.result, 0);
        match a1.params {
            AiActionParams::FollowInRail(p) => {
                assert_eq!(p.pos, entry);
                assert_eq!(p.state, FOLLOWINRAIL_STATE_WALK);
                assert_eq!(p.human, ActorId(7));
            }
            other => panic!("unexpected params: {:?}", other),
        }

        // Without vehicle: pos stays zero, time saturates safely near u32::MAX.
        let a2 = mgr.new_follow_in_rail(ActorId(8), None, 0, u32::MAX - 10);
        assert_eq!(a2.uid, 2);
        assert_eq!(a2.time, u32::MAX);
        match a2.params {
            AiActionParams::FollowInRail(p) => {
                assert_eq!(p.pos, Vec3::ZERO);
                assert_eq!(p.state, FOLLOWINRAIL_STATE_WALK);
                assert_eq!(p.human, ActorId(8));
            }
            other => panic!("unexpected params: {:?}", other),
        }
    }

    #[test]
    fn new_police_action_initializes_all_fields_and_deterministic_delay() {
        let mut mgr = AiActionCombatManager::new();
        mgr.set_rng_seed(42);
        let target = ActorPlacement {
            actor: ActorId(11),
            world_pos: Vec3::new(10.0, 2.0, -30.0),
        };
        let act = mgr.new_police_action(target, POLICEACTION_MODE_FINE, 5.0, 0x3, 4, 12_345);
        assert_eq!(act.uid, 1);
        assert_eq!(act.job_uid, 4);
        assert_eq!(act.parent_id, 4);
        assert_eq!(act.action_type, AIACTION_POLICEACTION);
        assert_eq!(act.params_size, PARAMS_SIZE_POLICEACTION);
        assert_eq!(act.time, 12_345);
        match act.params {
            AiActionParams::PoliceAction(p) => {
                assert_eq!(p.target, ActorId(11));
                assert_eq!(p.mode, POLICEACTION_MODE_FINE);
                assert_eq!(p.path_range, 5.0);
                assert_eq!(p.target_pos, Vec3::new(10.0, 2.0, -30.0));
                assert_eq!(p.path_time, 12_345);
                assert_eq!(p.last_pos_time, 12_345);
                assert_eq!(p.state_time, 12_345);
                assert_eq!(p.warn_time, 12_345);
                assert_eq!(p.way_mode, 0x3);
                assert_eq!(p.state, POLICEACTION_STATE_CHASE);
                assert_eq!(p.path, None);
                assert_eq!(p.look_timer, 0);
                assert!(p.look_delay < POLICEACTION_LOOK_DELAY_MAX_MS);
                assert_eq!(p.call_time, 0);
                assert_eq!(p.chase_timer, 0);
                assert_eq!(p.warn_count, 0);
            }
            other => panic!("unexpected params: {:?}", other),
        }

        // Verify NaN range is sanitized cleanly.
        let act_nan = mgr.new_police_action(
            ActorPlacement {
                actor: ActorId(12),
                world_pos: Vec3::new(f32::NAN, f32::INFINITY, -1.0),
            },
            POLICEACTION_MODE_ARREST,
            f32::NAN,
            0x13,
            0,
            100,
        );
        match act_nan.params {
            AiActionParams::PoliceAction(p) => {
                assert_eq!(p.path_range, 0.0);
                assert_eq!(p.target_pos, Vec3::new(0.0, 0.0, -1.0));
            }
            other => panic!("unexpected params: {:?}", other),
        }
    }

    #[test]
    fn new_search_anchors_positions_and_squares_range() {
        let mut mgr = AiActionCombatManager::new();
        let pos = Vec3::new(3.0, 4.0, 5.0);
        let act = mgr.new_search(pos, 12.5, 0x13, 2, 9_000);
        assert_eq!(act.action_type, AIACTION_SEARCH);
        assert_eq!(act.params_size, PARAMS_SIZE_SEARCH);
        assert_eq!(act.time, 9_000);
        match act.params {
            AiActionParams::Search(p) => {
                assert_eq!(p.pos, pos);
                assert_eq!(p.pos2, pos);
                assert_eq!(p.max_center_dist_sq, 156.25);
                assert_eq!(p.look_until, 0);
                assert_eq!(p.way_mode, 0x13);
                assert_eq!(p.state, SEARCH_STATE_WALK);
                assert_eq!(p.path, None);
                assert_eq!(p.look_timer, 0);
                assert_eq!(p.back_look_timer, 0);
            }
            other => panic!("unexpected params: {:?}", other),
        }

        // Overflowing range saturates cleanly to f32::MAX rather than Inf.
        let huge = mgr.new_search(pos, 1e30, 0x3, 0, 1);
        match huge.params {
            AiActionParams::Search(p) => assert!(p.max_center_dist_sq.is_finite()),
            other => panic!("unexpected params: {:?}", other),
        }
    }

    #[test]
    fn new_kick_driver_filters_actor_car_and_path_timestamp() {
        let mut mgr = AiActionCombatManager::new();
        let with_car = mgr.new_kick_driver(
            KickDriverTarget {
                human: ActorId(20),
                car: Some(ActorCarRef {
                    car: ActorId(100),
                    actor_type: ACTOR_CAR,
                }),
                max_dist: 8.0,
                door_dist: 1.5,
            },
            0x3,
            Some(PathId(55)),
            7,
            4_200,
        );
        assert_eq!(with_car.action_type, AIACTION_KICKDRIVER);
        assert_eq!(with_car.params_size, PARAMS_SIZE_KICKDRIVER);
        assert_eq!(with_car.time, 4_200);
        match with_car.params {
            AiActionParams::KickDriver(p) => {
                assert_eq!(p.human, ActorId(20));
                assert_eq!(p.car, Some(ActorId(100)));
                assert_eq!(p.state, KICKDRIVER_STATE_GOTO);
                assert_eq!(p.max_dist_sq, 64.0);
                assert_eq!(p.door_dist_sq, 2.25);
                assert_eq!(p.way_mode, 0x3);
                assert_eq!(p.path, Some(PathId(55)));
                assert_eq!(p.pos, Vec3::new(0.0, 666.0, 0.0));
            }
            other => panic!("unexpected params: {:?}", other),
        }

        // Non-car vehicle (e.g., railway) leaves `car = None`; `path = None` sets `time = 0`.
        let non_car = mgr.new_kick_driver(
            KickDriverTarget {
                human: ActorId(21),
                car: Some(ActorCarRef {
                    car: ActorId(101),
                    actor_type: 99,
                }),
                max_dist: 3.0,
                door_dist: 1.0,
            },
            0x3,
            None,
            0,
            4_200,
        );
        assert_eq!(non_car.time, 0);
        match non_car.params {
            AiActionParams::KickDriver(p) => {
                assert_eq!(p.car, None);
                assert_eq!(p.path, None);
            }
            other => panic!("unexpected params: {:?}", other),
        }
    }

    #[test]
    fn new_hostile_coverage_computes_8way_preferences_and_defaults() {
        // Verify all 8 Dir8TableN directions map to their exact slot.
        for (idx, dir) in DIR8_TABLE_N.iter().enumerate() {
            assert_eq!(get_orientation_dir8(*dir), idx);
        }

        let mut mgr = AiActionCombatManager::new();
        let entity = HostileCoverageEntity {
            actor: ActorId(1),
            head_world_pos: Vec3::new(10.0, 1.7, 10.0),
            space_mask: 0b1010_0101,
            space_threshold: 4.5,
        };
        let samples = [
            // North (+Z -> dir 0) with explicit threat 2.5
            HostileActorSensorSample {
                actor: ActorId(2),
                sniffed_pos: Some(Vec3::new(10.0, 1.7, 25.0)),
                threat_level: Some(2.5),
            },
            // Also North (+Z -> dir 0) without character log -> defaults to +1.0
            HostileActorSensorSample {
                actor: ActorId(3),
                sniffed_pos: Some(Vec3::new(10.0, 1.7, 30.0)),
                threat_level: None,
            },
            // East (+X -> dir 2) with threat 3.0
            HostileActorSensorSample {
                actor: ActorId(4),
                sniffed_pos: Some(Vec3::new(20.0, 1.7, 10.0)),
                threat_level: Some(3.0),
            },
            // Unsniffed actor -> ignored for preffer, still kept in actors list
            HostileActorSensorSample {
                actor: ActorId(5),
                sniffed_pos: None,
                threat_level: Some(9.0),
            },
        ];

        let act = mgr.new_hostile_coverage(entity, 1_500, Some(&samples), 3, 20_000);
        assert_eq!(act.action_type, AIACTION_HOSTILECOVERAGE);
        assert_eq!(act.params_size, PARAMS_SIZE_HOSTILECOVERAGE);
        assert_eq!(act.time, 20_000);
        match act.params {
            AiActionParams::HostileCoverage(p) => {
                assert_eq!(p.interval, 1_500);
                assert_eq!(p.look_dir, Vec3::ZERO);
                assert_eq!(p.look, COVERAGE_NO_LOOK);
                assert_eq!(p.state, HOSTILECOVERAGE_STATE_WATCH);
                assert_eq!(p.next_time, 20_500);
                assert_eq!(p.entity, ActorId(1));
                assert_eq!(
                    p.actors,
                    Some(vec![ActorId(2), ActorId(3), ActorId(4), ActorId(5)])
                );
                assert_eq!(p.coverage.space, 0b1010_0101);
                assert_eq!(p.coverage.threshold, 4.5);
                assert_eq!(p.coverage.dir, COVERAGE_NO_LOOK);
                assert_eq!(p.coverage.next_time, 20_000);
                assert!(approx_eq(p.coverage.preffer[0], 3.5, 1e-5));
                assert!(approx_eq(p.coverage.preffer[2], 3.0, 1e-5));
                assert_eq!(p.coverage.preffer[4], 0.0);
            }
            other => panic!("unexpected params: {:?}", other),
        }

        // NULL actors list leaves `actors = None`.
        let act_none = mgr.new_hostile_coverage(entity, 500, None, 0, 1_000);
        match act_none.params {
            AiActionParams::HostileCoverage(p) => assert_eq!(p.actors, None),
            other => panic!("unexpected params: {:?}", other),
        }
    }

    #[test]
    fn new_car_jump_stop_aim_construct_expected_params() {
        let mut mgr = AiActionCombatManager::new();
        let jump = mgr.new_car_jump(CARJUMPF_ASKED, 10, 1_000);
        assert_eq!(jump.action_type, AIACTION_CARJUMP);
        assert_eq!(jump.params_size, PARAMS_SIZE_CARJUMP);
        assert_eq!(jump.time, 1_000);
        match jump.params {
            AiActionParams::CarJump(p) => {
                assert_eq!(p.flags, CARJUMPF_ASKED);
                assert_eq!(p.check_time, 0);
            }
            other => panic!("unexpected params: {:?}", other),
        }

        let stop_pos = Vec3::new(1.0, 0.0, 2.0);
        let stop = mgr.new_car_stop(ActorId(3), ActorId(44), 0x3, stop_pos, 10, 1_100);
        assert_eq!(stop.action_type, AIACTION_CARSTOP);
        assert_eq!(stop.params_size, PARAMS_SIZE_CAR);
        assert_eq!(stop.time, 1_100);
        match stop.params {
            AiActionParams::CarStop(p) => {
                assert_eq!(p.state, CARSTOP_STATE_FINDWAY);
                assert_eq!(p.pos, stop_pos);
                assert_eq!(p.path, None);
                assert_eq!(p.car, ActorId(44));
                assert_eq!(p.way_mode, 0x3);
                assert_eq!(p.time, 0);
            }
            other => panic!("unexpected params: {:?}", other),
        }

        let aim_pos = Vec3::new(-5.0, 0.5, 9.0);
        let aim = mgr.new_car_aim(ActorId(3), ActorId(45), 0x13, aim_pos, 11, 1_200);
        assert_eq!(aim.action_type, AIACTION_CARAIM);
        assert_eq!(aim.params_size, PARAMS_SIZE_CAR);
        assert_eq!(aim.time, 1_200);
        match aim.params {
            AiActionParams::CarAim(p) => {
                assert_eq!(p.state, CARAIM_STATE_FINDWAY);
                assert_eq!(p.pos, aim_pos);
                assert_eq!(p.path, None);
                assert_eq!(p.car, ActorId(45));
                assert_eq!(p.way_mode, 0x13);
                assert_eq!(p.time, 0);
            }
            other => panic!("unexpected params: {:?}", other),
        }
    }

    #[test]
    fn new_police_call_handles_alarm_box_phone_box_cache_model_and_oob() {
        let mut mgr = AiActionCombatManager::new();
        let half_sqrt2 = std::f32::consts::FRAC_1_SQRT_2;
        let phones = [
            // Index 0: scene frame, alarm box (phone_box = false)
            TelephoneRecord {
                geometry: TelephoneGeometry::SceneFrame {
                    world_pos: Vec3::new(10.0, 0.0, 20.0),
                    world_dir: Vec3::new(0.0, 0.0, 1.0),
                },
                phone_box: false,
            },
            // Index 1: cache model rotated 90 deg around Y (rotates +Z to -X), phone box (true)
            TelephoneRecord {
                geometry: TelephoneGeometry::CacheModel {
                    pos: Vec3::new(10.0, 1.0, 20.0),
                    rot: Quat::new(half_sqrt2, 0.0, half_sqrt2, 0.0),
                },
                phone_box: true,
            },
        ];

        // Case 0: alarm box on scene frame.
        let call0 = mgr.new_police_call(
            &phones,
            PoliceCallSpec {
                phone: 0,
                duration_ms: 15_000,
                way_mode: 0x3,
                path: Some(PathId(999)), // native sets params->path = 0 regardless
            },
            5,
            2_000,
        );
        assert_eq!(call0.action_type, AIACTION_POLICECALL);
        assert_eq!(call0.params_size, PARAMS_SIZE_POLICECALL);
        assert_eq!(call0.time, 2_000);
        match call0.params {
            AiActionParams::PoliceCall(p) => {
                assert_eq!(p.state, POLICECALL_STATE_WALK);
                assert_eq!(p.path, None);
                assert_eq!(p.phone, 0);
                assert_eq!(p.way_mode, 0x3);
                assert_eq!(p.deadline, 17_000);
                assert_eq!(p.next_check, 0);
                assert!(approx_eq(p.pos.x, 10.0, 1e-5));
                assert!(approx_eq(p.pos.y, 0.0, 1e-5));
                assert!(approx_eq(p.pos.z, 18.7, 1e-5));
                assert!(approx_eq(p.phone_pos.z, 19.3, 1e-5));
            }
            other => panic!("unexpected params: {:?}", other),
        }

        // Case 1: phone box on cache model.
        // dir = (-1, 0, 0) => side = (dir.z, dir.y - 0.5, -dir.x) = (0, -0.5, 1)
        // pos = (10, 1, 20) - side * 1.3 = (10, 1.65, 18.7)
        // phone_pos = (10, 1, 20) - side * 0.3 = (10, 1.15, 19.7)
        let call1 = mgr.new_police_call(
            &phones,
            PoliceCallSpec {
                phone: 1,
                duration_ms: 8_000,
                way_mode: 0x13,
                path: None,
            },
            6,
            3_000,
        );
        match call1.params {
            AiActionParams::PoliceCall(p) => {
                assert!(approx_eq(p.pos.x, 10.0, 1e-4));
                assert!(approx_eq(p.pos.y, 1.65, 1e-4));
                assert!(approx_eq(p.pos.z, 18.7, 1e-4));
                assert!(approx_eq(p.phone_pos.x, 10.0, 1e-4));
                assert!(approx_eq(p.phone_pos.y, 1.15, 1e-4));
                assert!(approx_eq(p.phone_pos.z, 19.7, 1e-4));
                assert_eq!(p.deadline, 11_000);
            }
            other => panic!("unexpected params: {:?}", other),
        }

        // Out-of-bounds phone index does not panic.
        let call_oob = mgr.new_police_call(
            &phones,
            PoliceCallSpec {
                phone: 42,
                duration_ms: 500,
                way_mode: 0x3,
                path: None,
            },
            0,
            100,
        );
        match call_oob.params {
            AiActionParams::PoliceCall(p) => {
                assert_eq!(p.pos, Vec3::ZERO);
                assert_eq!(p.phone_pos, Vec3::ZERO);
                assert_eq!(p.phone, 42);
            }
            other => panic!("unexpected params: {:?}", other),
        }
    }

    #[test]
    fn new_strafe_him_and_beware_set_800ms_window() {
        let mut mgr = AiActionCombatManager::new();
        let him = mgr.new_strafe_him(ActorId(9), STRAFEDIR_LEFT | STRAFEDIR_CHOSEN, 2, 10_000);
        assert_eq!(him.action_type, AIACTION_STRAFEHIM);
        assert_eq!(him.params_size, PARAMS_SIZE_STRAFEHIM);
        assert_eq!(him.time, 10_000);
        match him.params {
            AiActionParams::StrafeHim(p) => {
                assert_eq!(p.human, ActorId(9));
                assert_eq!(p.flags, STRAFEDIR_LEFT | STRAFEDIR_CHOSEN);
                assert_eq!(p.time, 10_800);
            }
            other => panic!("unexpected params: {:?}", other),
        }

        let area = AiFireArea {
            pos: Vec3::new(1.0, 2.0, 3.0),
            dir: Vec3::new(0.0, 0.0, 1.0),
            range: 40.0,
            cos_near: 0.98,
            cos_far: 0.90,
            cos_dot: 1.5, // clamped to 1.0
        };
        let beware = mgr.new_strafe_beware(area, STRAFEDIR_RIGHT, 2, 10_200);
        assert_eq!(beware.action_type, AIACTION_STRAFEBEWARE);
        assert_eq!(beware.params_size, PARAMS_SIZE_STRAFEBEWARE);
        assert_eq!(beware.time, 10_200);
        match beware.params {
            AiActionParams::StrafeBeware(p) => {
                assert_eq!(p.area.range, 40.0);
                assert_eq!(p.area.cos_dot, 1.0);
                assert_eq!(p.flags, STRAFEDIR_RIGHT);
                assert_eq!(p.time, 11_000);
            }
            other => panic!("unexpected params: {:?}", other),
        }
    }

    #[test]
    fn stack_operations_add_new_next_preserve_uid_and_lifo_teardown() {
        let mut mgr = AiActionCombatManager::new();

        // AddJob + AddModifier + AddIdle
        let j1 = mgr.new_search(Vec3::ZERO, 10.0, 0x3, 0, 1_000);
        let j1_uid = j1.uid;
        assert!(mgr.add_job(j1));

        let m1 = mgr.new_car_jump(0, j1_uid, 1_010);
        let m2 = mgr.new_strafe_him(ActorId(1), 0, j1_uid, 1_020);
        assert!(mgr.add_modifier(m1));
        assert!(mgr.add_modifier(m2));

        let i1 = mgr.new_car_jump(1, j1_uid, 1_030);
        let i2 = mgr.new_car_jump(2, j1_uid, 1_040);
        assert!(mgr.add_idle(i1));
        assert!(mgr.add_idle(i2));

        // NewModifier destroys m2 then m1, keeps only m3.
        let m3 = mgr.new_car_jump(3, j1_uid, 1_050);
        let m3_uid = m3.uid;
        assert!(mgr.new_modifier(m3));
        assert_eq!(mgr.modifiers().len(), 1);
        assert_eq!(mgr.modifiers()[0].uid, m3_uid);
        let destroyed = mgr.take_destroyed_log();
        assert_eq!(destroyed.len(), 2);
        assert_eq!(destroyed[0].uid, 3); // m2 destroyed first
        assert_eq!(destroyed[1].uid, 2); // m1 destroyed second

        // NewIdle destroys i2 then i1, keeps only i3.
        let i3 = mgr.new_car_jump(4, j1_uid, 1_060);
        let i3_uid = i3.uid;
        assert!(mgr.new_idle(i3));
        assert_eq!(mgr.idles().len(), 1);
        assert_eq!(mgr.idles()[0].uid, i3_uid);
        let destroyed = mgr.take_destroyed_log();
        assert_eq!(destroyed.len(), 2);
        assert_eq!(destroyed[0].uid, 5); // i2 first
        assert_eq!(destroyed[1].uid, 4); // i1 second

        // NextModifier / NextIdle pop top elements.
        mgr.next_modifier();
        assert!(mgr.modifiers().is_empty());
        mgr.next_modifier(); // empty no-op
        mgr.next_idle();
        assert!(mgr.idles().is_empty());
        mgr.next_idle(); // empty no-op
        let _ = mgr.take_destroyed_log();

        // NewJob clears jobs, idles, modifiers without resetting uid!
        let m_extra = mgr.new_car_jump(0, j1_uid, 1_070);
        let i_extra = mgr.new_car_jump(0, j1_uid, 1_080);
        assert!(mgr.add_modifier(m_extra));
        assert!(mgr.add_idle(i_extra));
        let uid_before = mgr.last_uid();
        let j2 = mgr.new_search(Vec3::new(1.0, 0.0, 0.0), 5.0, 0x3, 0, 2_000);
        assert_eq!(j2.uid, uid_before + 1);
        assert!(mgr.new_job(j2));
        assert_eq!(mgr.jobs().len(), 1);
        assert!(mgr.idles().is_empty());
        assert!(mgr.modifiers().is_empty());
        assert_eq!(mgr.last_uid(), uid_before + 1);
        let destroyed = mgr.take_destroyed_log();
        assert_eq!(destroyed.len(), 3); // j1, i_extra, m_extra
    }

    #[test]
    fn derive_job_adopt_and_next_job_reset_times_and_cleanup_children() {
        let mut mgr = AiActionCombatManager::new();

        // DeriveJob on an empty stack safely sets parent_id = 0.
        let orphan = mgr.new_search(Vec3::ZERO, 4.0, 0x3, 99, 500);
        let orphan_uid = orphan.uid;
        assert!(mgr.derive_job(orphan));
        assert_eq!(mgr.get_job().unwrap().uid, orphan_uid);
        assert_eq!(mgr.get_job().unwrap().parent_id, 0);

        // Push a base job with an older modifier/idle from orphan, plus modifiers/idles for j1.
        let j1 = mgr.new_kick_driver(
            KickDriverTarget {
                human: ActorId(2),
                car: None,
                max_dist: 5.0,
                door_dist: 1.0,
            },
            0x3,
            Some(PathId(10)),
            0,
            1_000,
        );
        let j1_uid = j1.uid;
        assert!(mgr.add_job(j1));

        let m_old = mgr.new_car_jump(0, orphan_uid, 1_010);
        let m_j1_a = mgr.new_car_jump(0, j1_uid, 1_020);
        let m_j1_b = mgr.new_car_jump(0, j1_uid, 1_030);
        assert!(mgr.add_modifier(m_old));
        assert!(mgr.add_modifier(m_j1_a));
        assert!(mgr.add_modifier(m_j1_b));

        let i_old = mgr.new_car_jump(0, orphan_uid, 1_040);
        let i_j1 = mgr.new_car_jump(0, j1_uid, 1_050);
        assert!(mgr.add_idle(i_old));
        assert!(mgr.add_idle(i_j1));

        // Derive j2 from j1: only trailing modifiers/idles with job_uid == j1_uid are adopted!
        let j2 = mgr.new_kick_driver(
            KickDriverTarget {
                human: ActorId(3),
                car: None,
                max_dist: 4.0,
                door_dist: 1.0,
            },
            0x3,
            Some(PathId(20)),
            0,
            2_000,
        );
        let j2_uid = j2.uid;
        assert!(mgr.derive_job(j2));
        assert_eq!(mgr.get_job().unwrap().uid, j2_uid);
        assert_eq!(mgr.get_job().unwrap().parent_id, j1_uid);

        // Trailing j1 modifiers/idles got parent_id = j2_uid; older ones were untouched.
        assert_eq!(mgr.modifiers()[0].parent_id, orphan_uid);
        assert_eq!(mgr.modifiers()[1].parent_id, j2_uid);
        assert_eq!(mgr.modifiers()[2].parent_id, j2_uid);
        assert_eq!(mgr.idles()[0].parent_id, orphan_uid);
        assert_eq!(mgr.idles()[1].parent_id, j2_uid);

        // has_idle checks BOTH job_uid and parent_id!
        assert!(mgr.has_idle(mgr.get_job().unwrap())); // matched via parent_id == j2_uid
        assert!(mgr.has_idle(&mgr.jobs()[1])); // matched via job_uid == j1_uid

        // Add a child modifier & idle directly owned by j2.
        let m_j2 = mgr.new_car_jump(0, j2_uid, 2_010);
        let i_j2 = mgr.new_car_jump(0, j2_uid, 2_020);
        assert!(mgr.add_modifier(m_j2));
        assert!(mgr.add_idle(i_j2));

        // NextJob pops j2 + j2's trailing idle & modifier, releases PathId(20),
        // and resets time = 0 on ALL remaining jobs (orphan and j1)!
        mgr.next_job();
        assert_eq!(mgr.jobs().len(), 2);
        assert_eq!(mgr.jobs()[0].time, 0);
        assert_eq!(mgr.jobs()[1].time, 0);
        assert_eq!(mgr.modifiers().len(), 3);
        assert_eq!(mgr.idles().len(), 2);
        let destroyed = mgr.take_destroyed_log();
        assert_eq!(destroyed.len(), 3);
        assert_eq!(destroyed[2].released_path, Some(PathId(20)));

        // Pop j1 (leaves orphan with time = 0), then pop orphan (empties stack).
        mgr.next_job();
        assert_eq!(mgr.jobs().len(), 1);
        assert_eq!(mgr.modifiers().len(), 1);
        assert_eq!(mgr.idles().len(), 1);
        mgr.next_job();
        assert!(mgr.jobs().is_empty());
        assert!(mgr.modifiers().is_empty());
        assert!(mgr.idles().is_empty());
        // Calling NextJob on empty stack is a safe no-op.
        mgr.next_job();
    }

    #[test]
    fn has_action_get_job_by_type_and_signal_to_childs() {
        let mut mgr = AiActionCombatManager::new();
        let j1 = mgr.new_search(Vec3::ZERO, 5.0, 0x3, 0, 100);
        let j1_uid = j1.uid;
        let j2 = mgr.new_car_stop(ActorId(1), ActorId(2), 0x3, Vec3::ZERO, 0, 200);
        let j2_uid = j2.uid;
        let j3 = mgr.new_search(Vec3::new(1.0, 0.0, 0.0), 8.0, 0x3, 0, 300);
        let j3_uid = j3.uid;
        assert!(mgr.add_job(j1));
        assert!(mgr.add_job(j2));
        assert!(mgr.add_job(j3));

        // get_job_by_type searches backwards -> finds j3 (most recent AIACTION_SEARCH).
        assert_eq!(mgr.get_job_by_type(AIACTION_SEARCH).unwrap().uid, j3_uid);
        assert_eq!(mgr.get_job_by_type(AIACTION_CARSTOP).unwrap().uid, j2_uid);
        assert!(mgr.get_job_by_type(AIACTION_CARAIM).is_none());

        // Add modifier (CARAIM) and idle (STRAFEHIM) for j3, preceded by entries for j1.
        let m_j1 = mgr.new_car_jump(0, j1_uid, 310);
        let m_j3 = mgr.new_car_aim(ActorId(1), ActorId(2), 0x3, Vec3::ZERO, j3_uid, 320);
        let m_j3_uid = m_j3.uid;
        assert!(mgr.add_modifier(m_j1));
        assert!(mgr.add_modifier(m_j3));

        let i_j1 = mgr.new_car_jump(0, j1_uid, 330);
        let i_j3 = mgr.new_strafe_him(ActorId(5), 0, j3_uid, 340);
        let i_j3_uid = i_j3.uid;
        assert!(mgr.add_idle(i_j1));
        assert!(mgr.add_idle(i_j3));

        // has_action priority: jobs -> modifiers -> idles; respects only_jobs.
        assert_eq!(mgr.has_action(AIACTION_SEARCH, true).unwrap().uid, j3_uid);
        assert!(mgr.has_action(AIACTION_CARAIM, true).is_none());
        assert_eq!(
            mgr.has_action(AIACTION_CARAIM, false).unwrap().uid,
            m_j3_uid
        );
        assert!(mgr.has_action(AIACTION_STRAFEHIM, true).is_none());
        assert_eq!(
            mgr.has_action(AIACTION_STRAFEHIM, false).unwrap().uid,
            i_j3_uid
        );
        assert!(mgr.has_action(AIACTION_POLICECALL, false).is_none());

        // signal_to_childs signals trailing children of j3 and stops before j1's children!
        mgr.signal_to_childs(AIACTIONF_ABORT, j3_uid);
        assert_eq!(mgr.modifiers()[0].flags, 0);
        assert_eq!(mgr.modifiers()[1].flags, AIACTIONF_ABORT);
        assert_eq!(mgr.idles()[0].flags, 0);
        assert_eq!(mgr.idles()[1].flags, AIACTIONF_ABORT);

        // Additional signal bit is ORed in without clearing prior flags.
        mgr.signal_to_childs(AIACTIONF_STOP, j3_uid);
        assert_eq!(mgr.modifiers()[1].flags, AIACTIONF_ABORT | AIACTIONF_STOP);
        assert_eq!(mgr.idles()[1].flags, AIACTIONF_ABORT | AIACTIONF_STOP);
    }

    #[test]
    fn anti_oom_cap_enforced_on_action_stacks_and_hostile_list() {
        let mut mgr = AiActionCombatManager::new();
        for i in 0..MAX_ACTIONS_PER_LIST {
            let act = mgr.new_car_jump(i as u32, 0, i as u32);
            assert!(mgr.add_job(act));
        }
        let overflow = mgr.new_car_jump(0, 0, 99_999);
        assert!(!mgr.add_job(overflow));
        assert_eq!(mgr.jobs().len(), MAX_ACTIONS_PER_LIST);

        // Hostile actor list is capped at MAX_HOSTILE_ACTORS.
        let oversized: Vec<HostileActorSensorSample> = (0..(MAX_HOSTILE_ACTORS + 50))
            .map(|i| HostileActorSensorSample {
                actor: ActorId(i as u32),
                sniffed_pos: None,
                threat_level: None,
            })
            .collect();
        let cov = mgr.new_hostile_coverage(
            HostileCoverageEntity::default(),
            100,
            Some(&oversized),
            0,
            500,
        );
        match cov.params {
            AiActionParams::HostileCoverage(p) => {
                assert_eq!(p.actors.as_ref().unwrap().len(), MAX_HOSTILE_ACTORS);
            }
            other => panic!("unexpected params: {:?}", other),
        }
    }

    #[test]
    fn hostile_coverage_destruction_clears_actors_and_edge_math_is_finite() {
        let mut mgr = AiActionCombatManager::new();
        let samples = [HostileActorSensorSample {
            actor: ActorId(77),
            sniffed_pos: Some(Vec3::new(f32::NAN, f32::INFINITY, 0.0)),
            threat_level: Some(f32::NAN),
        }];
        let cov = mgr.new_hostile_coverage(
            HostileCoverageEntity {
                actor: ActorId(1),
                head_world_pos: Vec3::ZERO,
                space_mask: 0xff,
                space_threshold: f32::INFINITY,
            },
            250,
            Some(&samples),
            0,
            1_000,
        );
        match &cov.params {
            AiActionParams::HostileCoverage(p) => {
                assert_eq!(p.coverage.threshold, 0.0);
                assert!(p.coverage.preffer.iter().all(|w| w.is_finite()));
            }
            other => panic!("unexpected params: {:?}", other),
        }
        assert!(mgr.add_job(cov));
        mgr.next_job();
        let destroyed = mgr.take_destroyed_log();
        assert_eq!(destroyed.len(), 1);
        assert!(destroyed[0].cleared_actor_list);
        assert_eq!(destroyed[0].released_path, None);

        // Edge math: Quat with |s| >= 1.0 or NaN returns identity; Vec3::normalized axis fallbacks.
        assert_eq!(
            Quat::new(1.5, 0.1, 0.2, 0.3).rotation_matrix(),
            Mat4::identity()
        );
        assert_eq!(
            Quat::new(f32::NAN, 0.0, 1.0, 0.0).rotation_matrix(),
            Mat4::identity()
        );
        assert_eq!(
            Vec3::new(1e-12, 0.0, 0.0).normalized(),
            Vec3::new(1.0, 0.0, 0.0)
        );
        assert_eq!(
            Vec3::new(0.0, 0.0, -1e-12).normalized(),
            Vec3::new(0.0, 0.0, -1.0)
        );
        assert_eq!(Vec3::ZERO.normalized(), Vec3::new(0.0, 1.0, 0.0));
        assert_eq!(
            get_orientation_dir8(Vec3::new(f32::NAN, 0.0, f32::INFINITY)),
            2
        );
    }

    #[test]
    fn adopt_modifiers_and_idles_stop_at_non_matching_uid_boundary() {
        let mut mgr = AiActionCombatManager::new();
        // Stack: [uid=10, uid=20, uid=10] — reverse walk for uid=10 updates ONLY the last one!
        let m1 = mgr.new_car_jump(0, 10, 1);
        let m2 = mgr.new_car_jump(0, 20, 2);
        let m3 = mgr.new_car_jump(0, 10, 3);
        assert!(mgr.add_modifier(m1));
        assert!(mgr.add_modifier(m2));
        assert!(mgr.add_modifier(m3));
        mgr.adopt_modifiers(10, 999);
        assert_eq!(mgr.modifiers()[0].parent_id, 10);
        assert_eq!(mgr.modifiers()[1].parent_id, 20);
        assert_eq!(mgr.modifiers()[2].parent_id, 999);

        let i1 = mgr.new_car_jump(0, 10, 4);
        let i2 = mgr.new_car_jump(0, 20, 5);
        let i3 = mgr.new_car_jump(0, 10, 6);
        assert!(mgr.add_idle(i1));
        assert!(mgr.add_idle(i2));
        assert!(mgr.add_idle(i3));
        mgr.adopt_idles(10, 888);
        assert_eq!(mgr.idles()[0].parent_id, 10);
        assert_eq!(mgr.idles()[1].parent_id, 20);
        assert_eq!(mgr.idles()[2].parent_id, 888);
    }
}
