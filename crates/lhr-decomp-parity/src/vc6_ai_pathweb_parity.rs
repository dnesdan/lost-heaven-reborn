#![forbid(unsafe_code)]
//! Day 3 VC6 Parity Port — AI Entity, Pathweb, Checkpoints & RoadWeb (`Game.exe`).
//!
//! Faithful pure-std behavioral ports of all 28 missing VC6-matched functions across:
//! - `game/ai/jp_ai_entity.cpp` (10 functions):
//!   - `DotProduct` (`0x00523370`, RVA `0x123370`)
//!   - `C_entity::Init` (`0x00507470`, RVA `0x107470`)
//!   - `C_entity::GameInit` (`0x005074d0`, RVA `0x1074d0`)
//!   - `C_entity::LoadData` (`0x00507e20`, RVA `0x107e20`)
//!   - `C_entity::Collision` (`0x00507ec0`, RVA `0x107ec0`)
//!   - `C_entity::Hit` (`0x00507ed0`, RVA `0x107ed0`)
//!   - `C_entity::AI` (`0x00508150`, RVA `0x108150`)
//!   - `C_entity::Update` (`0x0051b2f0`, RVA `0x11b2f0`)
//!   - `C_entity::Death` (`0x0051b3f0`, RVA `0x11b3f0`)
//!   - `C_entity::Process` (`0x0051fda0`, RVA `0x11fda0`)
//! - `game/ai/jp_ai_entity.h` (1 function):
//!   - `C_entity::GetProgram` (`0x0051b020`, RVA `0x11b020`)
//! - `game/ai/pathweb.cpp` (9 functions):
//!   - `C_web_node::~C_web_node` (`0x00549f90`, RVA `0x149f90`)
//!   - `C_web_path::DeleteNode` (`0x0054a410`, RVA `0x14a410`)
//!   - `C_web_path::MergeNodes` (`0x0054ab40`, RVA `0x14ab40`)
//!   - `C_web_path::RecompileDistance` (`0x0054ade0`, RVA `0x14ade0`)
//!   - `C_web_path::ReleaseSelect` (`0x0054af10`, RVA `0x14af10`)
//!   - `C_web_path::FindSelectedLine` (`0x0054c5a0`, RVA `0x14c5a0`)
//!   - `C_web_path::IncludeNode` (`0x0054c620`, RVA `0x14c620`)
//!   - `C_web_path::FlipOneWay` (`0x0054c8d0`, RVA `0x14c8d0`)
//!   - `C_web_path::SortNodesByX` (`0x0054cba0`, RVA `0x14cba0`)
//! - `game/ai/pathweb.h` (2 functions):
//!   - `C_web_connection::C_web_connection` (`0x0054d2b0`, RVA `0x14d2b0`)
//!   - `C_web_node::C_web_node` (`0x0054d2c0`, RVA `0x14d2c0`)
//! - `game/ai/jp_ai_checkpoints.cpp` (5 functions):
//!   - `fxForwardShortest` (`0x004f8a00`, RVA `0xf8a00`)
//!   - `fxRunawayEndFuncV1` (`0x004f8af0`, RVA `0xf8af0`)
//!   - `fxRunawayFuncV1` (`0x004f8ba0`, RVA `0xf8ba0`)
//!   - `fxForward2EndFuncV1` (`0x004f8da0`, RVA `0xf8da0`)
//!   - `fxForward2FuncV1` (`0x004f8dc0`, RVA `0xf8dc0`)
//! - `game/ai/road_web.cpp` (1 function):
//!   - `C_roads::MergeData` (`0x0055a210`, RVA `0x15a210`)

use std::ops::{Add, AddAssign, DivAssign, Mul, MulAssign, Sub, SubAssign};

// ============================================================================
// Constants (exact Game.exe / LS3DF / mafia-re VC6 values)
// ============================================================================

/// Zero-epsilon matching LS3DF `MRG_ZERO` (`ls3df.h`).
pub const MRG_ZERO: f32 = 1.0e-8;

// Pathweb constants (`pathweb.h`)
pub const WEB_NODES_MAGIC: u32 = 0x01ab_cedf;
pub const WEB_NONE: u16 = 0xffff;
pub const WEB_NODE_DISK_SIZE: usize = 0x1e;
pub const WEB_CONN_DISK_SIZE: usize = 8;
pub const WEBF_PEDESTRIAN: u16 = 0x0001;
pub const WEBF_WALK_AREA: u16 = 0x0002;
pub const WEBF_RAIL: u16 = 0x0004;
pub const WEBF_STOP: u16 = 0x0008;
pub const WEBF_PASSAGE: u16 = 0x0010;
pub const WEBF_SELECTED: u16 = 0x0040;
pub const WEBF_ONEWAY: u16 = 0x0080;
pub const WEBF_CROSSING: u16 = 0x0200;
pub const WEBF_SEMAPHORE: u16 = 0x0800;
pub const WEBF_SEMA_SEARCHED: u16 = 0x1000;
pub const WEBF_BLOCKED: u16 = 0x4000;
pub const WEB_NODES_ANY: u16 = 0xffff;

// RoadWeb constants (`road_web.h`)
pub const ROAD_VERSION: i32 = 2;
pub const ROAD_CROSSING_CONNS: usize = 4;
pub const ROAD_LANES: usize = 4;
pub const ROAD_NODE_CONNS: usize = 2;
pub const ROAD_CROSSING_DISK_SIZE: usize = 0xec;
pub const ROAD_NODE_DISK_SIZE: usize = 0x18;
pub const NEARNODE_INDEX: u16 = 0x7fff;
pub const NEARNODE_FLAG: u16 = 0x8000;
pub const NEARNODE_NONE: u16 = 0xffff;

// Actor type IDs (`C_actor.h`)
pub const ACTOR_ACTOR: i32 = 1;
pub const ACTOR_PLAYER: i32 = 2;
pub const ACTOR_HUMAN: i32 = 3;
pub const ACTOR_CAR: i32 = 4;
pub const ACTOR_DETECTOR: i32 = 5;
pub const ACTOR_DOOR: i32 = 6;
pub const ACTOR_RAILWAY: i32 = 8;
pub const ACTOR_DOG: i32 = 0x15;
pub const ACTOR_ENTITY: i32 = 0x1b;

// Human types & flags (`C_human.h`, `g_material.h`, `C_program.h`)
pub const HUMAN_TYPE_PLAYER: u32 = 1;
pub const HUMAN_TYPE_FRIEND: u32 = 2;
pub const HUMAN_TYPE_POLICE: u32 = 4;
pub const HUMAN_TYPE_UNKNOWN_8: u32 = 8;
pub const HUMAN_TYPE_MAFIA: u32 = 0x10;
pub const HUMAN_TYPE_UNKNOWN_20: u32 = 0x20;
pub const HUMAN_TYPE_CIVILIAN_ARMED: u32 = 0x40;
pub const HUMAN_TYPE_CIVILIAN: u32 = 0x80;

pub const HUMANF_EVENT_HIT_FROM_PLAYER: u32 = 0x2;
pub const HUMAN_USE_IN: i32 = 1;
pub const HUMAN_USE_OUT: i32 = 2;

pub const GAMEITEM_SPECIAL_ACTION: u16 = 1;
pub const EVENT_USE_AB: i32 = 60000;
pub const EVENT_DEATH: i32 = 60001;
pub const EVENT_HIT_FROM_PLAYER: i32 = 60004;

// Door states (`C_door.h`)
pub const DOOR_STATE_OPEN: i32 = 0;
pub const DOOR_STATE_CLOSED: i32 = 1;

// Chase statuses (`C_sledovacka.h`)
pub const SLEDOVACKA_STATUS_RUNNING: i32 = 0;
pub const SLEDOVACKA_STATUS_DONE: i32 = 1;
pub const SLEDOVACKA_STATUS_FAILED: i32 = 2;
pub const SLEDOVACKA_STATUS_DRIVER_DEAD: i32 = 3;

// Indicator flags (`g_indicators.h`)
pub const INDF_SYMBOL: u32 = 0x0400_0000;

// Entity factions (`jp_ai_entity.h`)
pub const ENTITY_FACTION_FRIEND: u32 = 0;
pub const ENTITY_FACTION_DEFAULT: u32 = 1;
pub const ENTITY_FACTION_POLICE: u32 = 2;
pub const ENTITY_FACTION_3: u32 = 3;
pub const ENTITY_FACTION_MAFIOSO: u32 = 4;
pub const ENTITY_FACTION_5: u32 = 5;
pub const ENTITY_FACTION_ARMED_DRIVER: u32 = 6;

// Entity AI states & substates (`jp_ai_entity.h`)
pub const ENTITY_STATE_SCRIPT: u32 = 0;
pub const ENTITY_STATE_HOSTILE: u32 = 2;
pub const ENTITY_STATE_FIGHT: u32 = 3;
pub const ENTITY_STATE_PANIC: u32 = 4;
pub const ENTITY_STATE_POLICE: u32 = 6;
pub const ENTITY_STATE_BLOCKED: u32 = 666;
pub const ENTITY_STATE_NONE: u32 = 666;
pub const ENTITY_STATE_STOPPED: u32 = 10000;

pub const ENTITY_SUB_SCRIPT: i32 = 0;
pub const ENTITY_SUB_SLEEP: i32 = 2;
pub const ENTITY_SUB_HOSTILE_SEARCH: i32 = 0;
pub const ENTITY_SUB_HOSTILE_HOSTILE: i32 = 2;
pub const ENTITY_SUB_PANIC_RUNAWAY: i32 = 0;
pub const ENTITY_SUB_PANIC_FREEZE: i32 = 1;
pub const ENTITY_SUB_FIGHT_DOGFIGHT: i32 = 0;
pub const ENTITY_SUB_FIGHT_GUARD_NOHOSTILE: i32 = 5;
pub const ENTITY_SUB_FIGHT_GUARD: i32 = 6;
pub const ENTITY_SUB_FIGHT_GUARD_STAND: i32 = 7;
pub const ENTITY_SUB_FIGHT_PARTY: i32 = 8;

pub const ENTITY_SUB_POLICE_IDLE: i32 = 0;
pub const ENTITY_SUB_POLICE_BARRICADE: i32 = 1;
pub const ENTITY_SUB_POLICE_FIGHT: i32 = 2;
pub const ENTITY_SUB_POLICE_FIRE: i32 = 3;
pub const ENTITY_SUB_POLICE_TO_CAR: i32 = 4;
pub const ENTITY_SUB_POLICE_GET_OUT: i32 = 5;
pub const ENTITY_SUB_POLICE_IN_CAR: i32 = 6;
pub const ENTITY_SUB_POLICE_ACTION: i32 = 7;
pub const ENTITY_SUB_POLICE_RIDE: i32 = 8;
pub const ENTITY_SUB_POLICE_CALL: i32 = 9;

// Entity flags (`jp_ai_entity.h`)
pub const ENTITYF_NORETURNFROMPANIC: u32 = 0x1;
pub const ENTITYF_NOSTATESWITCH: u32 = 0x2;
pub const AISTATEF_DISMISSED: u32 = 0x8;
pub const ENTITY_SCRIPT_WEBF: u32 = 0x13;
pub const ENTITY_AI_WEBF: u32 = 0x3;
pub const ENTITY_LOCK_LONG: f32 = 1_100_000.0;
pub const WATCH_COLL_FLAGS: u32 = 0x0034_8d02;
pub const WATCH_PARTS: usize = 6;

// Entity script flags (`jp_ai_entity.h`)
pub const ESCRIPTF_ANIM: u32 = 0x2;
pub const ESCRIPTF_RUN: u32 = 0x4;
pub const ESCRIPTF_JOB: u32 = 0x8;
pub const ESCRIPTF_STOPPED: u32 = 0x10;
pub const ESCRIPTF_TALKING: u32 = 0x20;
pub const ESCRIPTF_ENTER_DOOR: u32 = 0x80;
pub const ESCRIPTF_RAILWAY: u32 = 0x100;
pub const ESCRIPTF_JOB_DONE: u32 = 0x200;
pub const ESCRIPTF_JOB_DONE2: u32 = 0x400;
pub const ESCRIPTF_JOB_RUNNING: u32 = 0x800;
pub const ESCRIPTF_NONEXT: u32 = 0x1000;
pub const ESCRIPTF_NEXT: u32 = 0x2000;
pub const ESCRIPTF_PODVADIM_JAK: u32 = 0x4000;
pub const ESCRIPTF_NAPRDELIVAUTE: u32 = 0x8000;
pub const ESCRIPTF_FOLLOWPLAYER: u32 = 0x10000;
pub const ESCRIPTF_AZ_PO_PANICE: u32 = 0x40000;
pub const ESCRIPTF_NEVYHAZUJ: u32 = 0x80000;
pub const ESCRIPTF_IGNORE_CORPSE: u32 = 0x100000;
pub const ESCRIPTF_BLASTFIRE: u32 = 0x200000;

// Entity events (`jp_ai_entity.h`)
pub const ENTITY_EVENT_ATTACKED: u32 = 0x0;
pub const ENTITY_EVENT_UNDER_ATTACK: u32 = 0x1;
pub const ENTITY_EVENT_INIT: u32 = 0xa;
pub const ENTITY_EVENT_SNIFF: u32 = 0xb;
pub const ENTITY_EVENT_POLICE_LEAVE: u32 = 0xc;
pub const ENTITY_EVENT_POLICE_KILL: u32 = 0xd;
pub const ENTITY_EVENT_POLICE_ARREST: u32 = 0xe;
pub const ENTITY_EVENT_POLICE_NOCAR: u32 = 0x11;

// Entity action types & flags (`jp_ai_entity.h`)
pub const AIACTION_MOVE: i32 = 0x0;
pub const AIACTION_FOLLOW: i32 = 0x1;
pub const AIACTION_TURNTO: i32 = 0x5;
pub const AIACTION_FIRE: i32 = 0x6;
pub const AIACTION_RUNAWAYDIST: i32 = 0xa;
pub const AIACTION_SIDELOOK: i32 = 0xb;
pub const AIACTION_UNLINK: i32 = 0xd;
pub const AIACTION_RUNCLOSERTO: i32 = 0x10;
pub const AIACTION_FREEZE: i32 = 0x12;
pub const AIACTION_MOVETOCAR: i32 = 0x14;
pub const AIACTION_STEPAWAY: i32 = 0x15;
pub const AIACTION_STRAFE: i32 = 0x16;
pub const AIACTION_JUMP: i32 = 0x17;
pub const AIACTION_CROUCHFIGHT: i32 = 0x1d;
pub const AIACTION_NORMALFIGHT: i32 = 0x1e;
pub const AIACTION_SEARCH: i32 = 0x22;
pub const AIACTION_KICKDRIVER: i32 = 0x23;
pub const AIACTION_HOSTILECOVERAGE: i32 = 0x24;
pub const AIACTION_CARJUMP: i32 = 0x25;
pub const AIACTION_CARSTOP: i32 = 0x26;
pub const AIACTION_CARAIM: i32 = 0x27;
pub const AIACTION_POLICECALL: i32 = 0x28;

pub const MOVE_MODE_SHORTEST: u32 = 0;
pub const MOVEF_STOP_NEAR: u32 = 0x2;
pub const FOLLOWF_RUN: u32 = 0x8;
pub const FOLLOWF_TARGET: u32 = 0x4000_0000;
pub const FOLLOWF_NONEXT: u32 = 0x8000_0000;
pub const FIREF_NO_SEAT_SWITCH: u32 = 0x2;
pub const FIREF_UNKNOWN_4: u32 = 0x4;
pub const MOVETOCARF_RUN: u32 = 0x1;
pub const MOVETOCARF_TIMED: u32 = 0x2;
pub const MOVETOCARF_GIVE_UP: u32 = 0x4;
pub const CROUCHFIGHTF_GUARD: u32 = 0x4;
pub const CROUCHFIGHTF_STAND: u32 = 0x8;
pub const CROUCHFIGHTF_NOHOSTILE: u32 = 0x10;
pub const CARJUMPF_ASKED: u32 = 0x1;

// Lockstate modes (`jp_ai_entity.h`)
pub const ENTITY_LOCK_NONE: i32 = 0;
pub const ENTITY_LOCK_NOW: i32 = 1;
pub const ENTITY_LOCK_UNLOCK: i32 = 2;

// Fight modes & parties (`jp_ai_entity.h`, `jp_ai_groups.h`)
pub const FIGHTMODE_CORNER: usize = 2;
pub const FIGHTMODES: usize = 6;
pub const FIGHTPARTY_ON_FOOT: i32 = 0;
pub const FIGHTPARTY_IN_CAR: i32 = 1;

// Police action states, modes & flags (`jp_ai_prislusnici.h`, `jp_ai_entity.h`)
pub const POLICEACT_KILL_CAR: i32 = 0;
pub const POLICEACT_KILL_FOOT: i32 = 1;
pub const POLICEACT_FINE_CAR: i32 = 2;
pub const POLICEACT_FINE_FOOT: i32 = 3;
pub const POLICEACT_ARREST_CAR: i32 = 4;
pub const POLICEACT_ARREST_FOOT: i32 = 5;
pub const POLICEACT_ENDED: i32 = 7;

pub const POLICEACTION_MODE_ARREST: u32 = 0;
pub const POLICEACTION_MODE_FINE: u32 = 1;

pub const POLICEACT_F_RESTART: i32 = 0x2;
pub const POLICEACT_F_ODD_SEAT_DOWN: i32 = 0x8;
pub const POLICEACT_F_EVEN_SEAT_UP: i32 = 0x10;
pub const POLICEACT_F_CHECK_ODD_SEAT: i32 = 0x20;
pub const POLICEACT_F_CHECK_EVEN_SEAT: i32 = 0x40;

// Log relations (`jp_ai_entity.h`)
pub const LOGREL_FRIEND: u32 = 0;
pub const LOGREL_ENEMY: u32 = 1;
pub const LOGREL_SUSPECT: u32 = 2;
pub const LOGREL_NEUTRAL: u32 = 3;

// Entity script commands (`jp_ai_entity.h`, 0x1000..=0x103f)
pub const CMD_ENTITY_MOVE: i32 = 0x1000;
pub const CMD_ENTITY_PLAYANIM: i32 = 0x1001;
pub const CMD_ENTITY_STOPANIM: i32 = 0x1002;
pub const CMD_ENTITY_LOOKTO: i32 = 0x1003;
pub const CMD_ENTITY_WAIT: i32 = 0x1004;
pub const CMD_ENTITY_LOOK: i32 = 0x1005;
pub const CMD_ENTITY_TALK: i32 = 0x1006;
pub const CMD_ENTITY_STOP: i32 = 0x1007;
pub const CMD_ENTITY_USECAR: i32 = 0x1008;
pub const CMD_COMPAREOWNERWITH: i32 = 0x1009;
pub const CMD_ENTITY_FINDCORNER: i32 = 0x100a;
pub const CMD_ENTITY_MOVE_TO_CAR: i32 = 0x100b;
pub const CMD_ENTITY_CAR_HUNT: i32 = 0x100c;
pub const CMD_ENTITY_CAR_ESCAPE: i32 = 0x100d;
pub const CMD_ENTITY_CAR_MOVETO: i32 = 0x100e;
pub const CMD_ENTITY_BLUESCREEN: i32 = 0x100f;
pub const CMD_ENTITY_TEXT: i32 = 0x1010;
pub const CMD_ENTITY_ACTION_MOVE: i32 = 0x1011;
pub const CMD_ENTITY_ACTION_FOLLOW: i32 = 0x1012;
pub const CMD_ENTITY_ENTER_DOOR: i32 = 0x1013;
pub const CMD_ENTITY_ACTION_FIRE: i32 = 0x1014;
pub const CMD_ENTITY_USE_RAILWAY: i32 = 0x1015;
pub const CMD_ENTITY_ACTION_RUNAWAY: i32 = 0x1016;
pub const CMD_ENTITY_ACTION_SIDELOOK: i32 = 0x1017;
pub const CMD_ENTITY_ACTION_BACKLOOK: i32 = 0x1018;
pub const CMD_ENTITY_ACTION_RUNCLOSERTO: i32 = 0x1019;
pub const CMD_ENTITY_VIDIM: i32 = 0x101a;
pub const CMD_ENTITY_EXIT_RAILWAY: i32 = 0x101b;
pub const CMD_ENTITY_MOVE_TO_FRAME: i32 = 0x101c;
pub const CMD_ENTITY_GETSTATE: i32 = 0x101d;
pub const CMD_ENTITY_BOX_GOTO: i32 = 0x101e;
pub const CMD_ENTITY_BOX_TAKE: i32 = 0x101f;
pub const CMD_ENTITY_BOX_PUT: i32 = 0x1020;
pub const CMD_ENTITY_ACTION_STEPAWAY: i32 = 0x1021;
pub const CMD_ENTITY_ACTION_STRAFE: i32 = 0x1022;
pub const CMD_ENTITY_ACTION_JUMP: i32 = 0x1023;
pub const CMD_ENTITY_USE_DETECTOR: i32 = 0x1024;
pub const CMD_ENTITY_SETSTATE: i32 = 0x1025;
pub const CMD_ENTITY_LOCKSTATE: i32 = 0x1026;
pub const CMD_ENTITY_TURNBACK: i32 = 0x1027;
pub const CMD_ENTITY_BRAINWASH: i32 = 0x1028;
pub const CMD_ENTITY_KICKDRIVER: i32 = 0x1029;
pub const CMD_ENTITY_GROUP_NEW: i32 = 0x102a;
pub const CMD_ENTITY_GROUP_ADD: i32 = 0x102b;
pub const CMD_ENTITY_GROUP_DEL: i32 = 0x102c;
pub const CMD_ENTITY_ARREST_PLAYER: i32 = 0x102d;
pub const CMD_ENTITY_NASERSE: i32 = 0x102e;
pub const CMD_ENTITY_ACTIONSCLEAR: i32 = 0x102f;
pub const CMD_ENTITY_BLOCK_CHECKPOINT: i32 = 0x1030;
pub const CMD_ENTITY_SHUT_UP: i32 = 0x1031;
pub const CMD_ENTITY_DEBUG_GRAPHS: i32 = 0x1032;
pub const CMD_ENTITY_ACTION_CARJUMP: i32 = 0x1033;
pub const CMD_ENTITY_PODVADIM_JAK: i32 = 0x1034;
pub const CMD_ENTITY_WATCH: i32 = 0x1035;
pub const CMD_ENTITY_GROUP_ADDCAR: i32 = 0x1036;
pub const CMD_ENTITY_GROUP_CHCIPNI_HAJZLE: i32 = 0x1037;
pub const CMD_ENTITY_NAROHYSEVYSER: i32 = 0x1038;
pub const CMD_ENTITY_ACTION_PHONECALL: i32 = 0x1039;
pub const CMD_ENTITY_NAPRDELIVAUTE: i32 = 0x103a;
pub const CMD_ENTITY_FOLLOWPLAYER: i32 = 0x103b;
pub const CMD_ENTITY_AZ_PO_PANICE_HOVNO: i32 = 0x103c;
pub const CMD_ENEMY_NEVYHAZUJ: i32 = 0x103d;
pub const CMD_ENTITY_IGNORE_CORPSE: i32 = 0x103e;
pub const CMD_ENTITY_BLASTFIRE: i32 = 0x103f;

/// `VisBoneNames` (`jp_ai_entity.cpp`, `0x634df0`).
pub const VIS_BONE_NAMES: [&str; WATCH_PARTS] = [
    "Back2", "L_shin", "R_shin", "Neck", "L_elbow", "R_elbow",
];

/// `body_w` (`jp_ai_entity.cpp`, `0x624f80`).
pub const BODY_WEIGHTS: [f32; WATCH_PARTS] = [0.5, 0.15, 0.15, 0.1, 0.05, 0.05];

// ============================================================================
// Core Math & Binary Chunk Primitives
// ============================================================================

/// 3D vector matching LS3DF `S_vector`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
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

    #[must_use]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    #[must_use]
    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    #[must_use]
    pub fn magnitude2(self) -> f32 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }

    /// LS3DF `S_vector::Magnitude()`.
    #[must_use]
    pub fn magnitude(self) -> f32 {
        let sq = self.x * self.x + self.y * self.y + self.z * self.z;
        if sq < MRG_ZERO {
            return 0.0;
        }
        if (sq - 1.0).abs() < MRG_ZERO {
            return 1.0;
        }
        sq.sqrt()
    }

    /// LS3DF `S_vector::MagnitudeGroupedYZX()` (`I3d_math.h`), adding `y^2 + z^2` before `x^2`.
    #[must_use]
    pub fn magnitude_grouped_yzx(self) -> f32 {
        let sq = (self.y * self.y + self.z * self.z) + self.x * self.x;
        if sq < MRG_ZERO {
            return 0.0;
        }
        if (sq - 1.0).abs() < MRG_ZERO {
            return 1.0;
        }
        sq.sqrt()
    }

    /// LS3DF `S_vector::Normalize()`.
    pub fn normalize(&mut self) {
        let sq = self.x * self.x + self.y * self.y + self.z * self.z;
        if (sq - 1.0).abs() < MRG_ZERO {
            return;
        }
        if sq < MRG_ZERO {
            if self.x != 0.0 {
                self.x = if self.x < 0.0 { -1.0 } else { 1.0 };
            } else if self.z != 0.0 {
                self.z = if self.z < 0.0 { -1.0 } else { 1.0 };
            } else {
                self.y = if self.y < 0.0 { -1.0 } else { 1.0 };
            }
            return;
        }
        let inv = 1.0 / sq.sqrt();
        self.x *= inv;
        self.y *= inv;
        self.z *= inv;
    }
}

impl Add for Vec3 {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }
}

impl AddAssign for Vec3 {
    fn add_assign(&mut self, rhs: Self) {
        self.x += rhs.x;
        self.y += rhs.y;
        self.z += rhs.z;
    }
}

impl Sub for Vec3 {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }
}

impl SubAssign for Vec3 {
    fn sub_assign(&mut self, rhs: Self) {
        self.x -= rhs.x;
        self.y -= rhs.y;
        self.z -= rhs.z;
    }
}

impl Mul<f32> for Vec3 {
    type Output = Self;
    fn mul(self, rhs: f32) -> Self {
        Self::new(self.x * rhs, self.y * rhs, self.z * rhs)
    }
}

impl MulAssign<f32> for Vec3 {
    fn mul_assign(&mut self, rhs: f32) {
        self.x *= rhs;
        self.y *= rhs;
        self.z *= rhs;
    }
}

impl DivAssign<f32> for Vec3 {
    fn div_assign(&mut self, rhs: f32) {
        let inv = 1.0 / rhs;
        self.x *= inv;
        self.y *= inv;
        self.z *= inv;
    }
}

/// Faithful port of `DotProduct(const S_vector &a, const S_vector &b)`
/// (`Game.exe` `0x00523370`, RVA `0x123370`, `game/ai/jp_ai_entity.cpp:67`).
#[must_use]
pub fn dot_product(a: Vec3, b: Vec3) -> f32 {
    a.x * b.x + a.y * b.y + a.z * b.z
}

/// Sequential little-endian byte reader modelling `C_chunk::Read`.
#[derive(Debug, Clone)]
pub struct ChunkReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> ChunkReader<'a> {
    #[must_use]
    pub const fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    #[must_use]
    pub const fn position(&self) -> usize {
        self.pos
    }

    #[must_use]
    pub fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    pub fn read_bytes(&mut self, len: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(len)?;
        let slice = self.data.get(self.pos..end)?;
        self.pos = end;
        Some(slice)
    }

    pub fn read_u8(&mut self) -> Option<u8> {
        let b = self.read_bytes(1)?;
        Some(b[0])
    }

    pub fn read_u16(&mut self) -> Option<u16> {
        let b = self.read_bytes(2)?;
        Some(u16::from_le_bytes([b[0], b[1]]))
    }

    pub fn read_u32(&mut self) -> Option<u32> {
        let b = self.read_bytes(4)?;
        Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn read_i32(&mut self) -> Option<i32> {
        let b = self.read_bytes(4)?;
        Some(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn read_f32(&mut self) -> Option<f32> {
        let b = self.read_bytes(4)?;
        Some(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn read_vec3(&mut self) -> Option<Vec3> {
        let x = self.read_f32()?;
        let y = self.read_f32()?;
        let z = self.read_f32()?;
        Some(Vec3::new(x, y, z))
    }

    pub fn skip(&mut self, len: usize) -> Option<()> {
        let _ = self.read_bytes(len)?;
        Some(())
    }
}

// ============================================================================
// Part 1: Walking Path Web (`pathweb.h`, `pathweb.cpp`) — 11 functions
// ============================================================================

/// A node's outgoing connection (`C_web_connection`, `pathweb.h`, 8 bytes on disk).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WebConnection {
    pub node: u16,
    pub flags: u16,
    pub distance: f32,
}

impl WebConnection {
    /// Faithful port of `C_web_connection::C_web_connection()`
    /// (`Game.exe` `0x0054d2b0`, RVA `0x14d2b0`, `game/ai/pathweb.h:78`).
    #[must_use]
    pub const fn new() -> Self {
        Self {
            node: 0,
            flags: 0,
            distance: 0.0,
        }
    }

    pub fn read_from_chunk(chunk: &mut ChunkReader<'_>) -> Option<Self> {
        let node = chunk.read_u16()?;
        let flags = chunk.read_u16()?;
        let distance = chunk.read_f32()?;
        Some(Self {
            node,
            flags,
            distance,
        })
    }

    pub fn write_to_vec(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.node.to_le_bytes());
        out.extend_from_slice(&self.flags.to_le_bytes());
        out.extend_from_slice(&self.distance.to_le_bytes());
    }
}

impl Default for WebConnection {
    fn default() -> Self {
        Self::new()
    }
}

/// A node of the walking path web (`C_web_node`, `pathweb.h`, 0x1e bytes on disk).
#[derive(Debug, Clone, PartialEq)]
pub struct WebNode {
    pub pos: Vec3,
    pub flags: u16,
    pub id: u16,
    pub width: u32,
    pub packed_desc: u32,
    pub conns: Vec<WebConnection>,
    pub max_conns: u8,
    pub num_conns: u8,
}

impl WebNode {
    /// Faithful port of `C_web_node::C_web_node()`
    /// (`Game.exe` `0x0054d2c0`, RVA `0x14d2c0`, `game/ai/pathweb.h:132`).
    #[must_use]
    pub const fn new() -> Self {
        Self {
            pos: Vec3::ZERO,
            flags: 0,
            id: 0,
            width: 50,
            packed_desc: 0,
            conns: Vec::new(),
            max_conns: 0,
            num_conns: 0,
        }
    }

    /// Faithful port of `C_web_node::~C_web_node()`
    /// (`Game.exe` `0x00549f90`, RVA `0x149f90`, `game/ai/pathweb.cpp:13`).
    pub fn destroy(&mut self) {
        self.conns.clear();
        self.conns.shrink_to_fit();
        self.max_conns = 0;
        self.num_conns = 0;
    }

    /// Matches `C_web_node::Resize(ushort num)` (`pathweb.cpp:22`).
    pub fn resize(&mut self, num: u16) {
        if u16::from(self.max_conns) < num {
            self.max_conns = num as u8;
            let cap = usize::from(self.max_conns);
            if self.conns.capacity() < cap {
                self.conns.reserve(cap - self.conns.len());
            }
        }
    }

    /// Matches `C_web_node::AddConn` (`pathweb.cpp:41`).
    pub fn add_conn(&mut self, node: u16, from: Vec3, to: Vec3, flags: u16) {
        self.resize(u16::from(self.num_conns) + 1);
        let distance = (to - from).magnitude();
        self.conns.push(WebConnection {
            node,
            flags,
            distance,
        });
        self.num_conns = self.conns.len() as u8;
    }

    /// Matches `C_web_node::DeleteConn` (`pathweb.cpp:54`): swap-removes last connection.
    pub fn delete_conn(&mut self, idx: u16) {
        let i = usize::from(idx);
        if i < self.conns.len() {
            self.conns.swap_remove(i);
            self.num_conns = self.conns.len() as u8;
        }
    }

    /// Matches `C_web_node::FindConnIdx` (`pathweb.cpp:63`).
    #[must_use]
    pub fn find_conn_idx(&self, node: u16) -> u16 {
        for (i, c) in self.conns.iter().enumerate() {
            if c.node == node {
                return i as u16;
            }
        }
        WEB_NONE
    }

    /// Matches `C_web_node::GetConn` (`pathweb.h:158`).
    #[must_use]
    pub fn get_conn(&self, i: u16) -> Option<&WebConnection> {
        self.conns.get(usize::from(i))
    }

    /// Matches `C_web_node::GetConn` (mutable).
    #[must_use]
    pub fn get_conn_mut(&mut self, i: u16) -> Option<&mut WebConnection> {
        self.conns.get_mut(usize::from(i))
    }

    /// Matches `C_web_node::GetWidth` (`pathweb.h:165`).
    #[must_use]
    pub const fn get_width(&self) -> u32 {
        self.width & 0xffff
    }

    /// Serializes the 0x1e-byte packed node header as stored in `check.bin`.
    pub fn write_header_to_vec(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.pos.x.to_le_bytes());
        out.extend_from_slice(&self.pos.y.to_le_bytes());
        out.extend_from_slice(&self.pos.z.to_le_bytes());
        out.extend_from_slice(&self.flags.to_le_bytes());
        out.extend_from_slice(&self.id.to_le_bytes());
        out.extend_from_slice(&self.width.to_le_bytes());
        out.extend_from_slice(&self.packed_desc.to_le_bytes());
        out.extend_from_slice(&0_u32.to_le_bytes()); // raw pointer placeholder
        out.push(self.max_conns);
        out.push(self.num_conns);
    }

    fn read_header_from_chunk(chunk: &mut ChunkReader<'_>) -> Option<(Self, u8)> {
        let pos = chunk.read_vec3()?;
        let flags = chunk.read_u16()?;
        let id = chunk.read_u16()?;
        let width = chunk.read_u32()?;
        let packed_desc = chunk.read_u32()?;
        let _conns_ptr = chunk.read_u32()?;
        let max_conns = chunk.read_u8()?;
        let num_conns = chunk.read_u8()?;
        let node = Self {
            pos,
            flags,
            id,
            width,
            packed_desc,
            conns: Vec::new(),
            max_conns,
            num_conns,
        };
        Some((node, num_conns))
    }
}

impl Default for WebNode {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for WebNode {
    fn drop(&mut self) {
        self.destroy();
    }
}

/// Walking path web (`C_web_path`, `pathweb.h`, `pathweb.cpp`).
#[derive(Debug, Clone)]
pub struct WebPath {
    pub nodes: Vec<WebNode>,
    pub max_nodes: u32,
    pub grow_size: u32,
    pub finding_by_roads: bool,
}

impl WebPath {
    #[must_use]
    pub const fn new(grow_size: u32) -> Self {
        Self {
            nodes: Vec::new(),
            max_nodes: 0,
            grow_size,
            finding_by_roads: false,
        }
    }

    #[must_use]
    pub fn num_nodes(&self) -> u32 {
        self.nodes.len() as u32
    }

    /// Matches `C_web_path::Resize(uint num)` (`pathweb.cpp:80`).
    pub fn resize(&mut self, num: u32) {
        if num > self.max_nodes {
            let step = if self.grow_size == 0 {
                1
            } else {
                self.grow_size
            };
            while self.max_nodes < num {
                self.max_nodes = self.max_nodes.saturating_add(step);
            }
            let target = self.max_nodes as usize;
            if self.nodes.capacity() < target {
                self.nodes.reserve(target - self.nodes.len());
            }
        }
    }

    /// Matches `C_web_path::AddNode` (`pathweb.cpp:104`).
    pub fn add_node(&mut self, x: f32, y: f32, z: f32, flags: u16) -> u32 {
        let next = self.num_nodes() + 1;
        self.resize(next);
        let mut node = WebNode::new();
        node.pos = Vec3::new(x, y, z);
        node.flags = flags;
        node.id = 0;
        node.num_conns = 0;
        self.nodes.push(node);
        self.num_nodes() - 1
    }

    /// Matches `C_web_path::LegalConnect` (`pathweb.cpp:181`).
    #[must_use]
    pub fn legal_connect(&self, node1: u32, node2: u32) -> Option<u16> {
        let f1 = self.nodes.get(node1 as usize)?.flags;
        let f2 = self.nodes.get(node2 as usize)?.flags;
        let both = f1 | f2;
        let a = (both & WEBF_RAIL) != 0 || (both & WEBF_STOP) != 0;
        let b = (both & (WEBF_PEDESTRIAN | WEBF_WALK_AREA | WEBF_PASSAGE)) != 0;
        if (a && b) || (!a && !b) {
            return None;
        }
        if (f1 & (WEBF_RAIL | WEBF_STOP)) != 0 || (f2 & (WEBF_RAIL | WEBF_STOP)) != 0 {
            return Some(WEBF_RAIL);
        }
        if (f1 & WEBF_PASSAGE) != 0 || (f2 & WEBF_PASSAGE) != 0 {
            return Some(WEBF_PASSAGE);
        }
        if (f1 & WEBF_WALK_AREA) != 0 || (f2 & WEBF_WALK_AREA) != 0 {
            return Some(WEBF_WALK_AREA);
        }
        Some(WEBF_PEDESTRIAN)
    }

    /// Matches `C_web_path::CreateConnect` (`pathweb.cpp:150`).
    pub fn create_connect(&mut self, node1: u32, node2: u32) {
        let n1 = node1 as usize;
        let n2 = node2 as usize;
        if n1 == n2 || n1 >= self.nodes.len() || n2 >= self.nodes.len() {
            return;
        }
        let existing = self.nodes[n1].find_conn_idx(node2 as u16);
        if existing == WEB_NONE {
            if let Some(conn_flags) = self.legal_connect(node1, node2) {
                let p1 = self.nodes[n1].pos;
                let p2 = self.nodes[n2].pos;
                self.nodes[n1].add_conn(node2 as u16, p1, p2, conn_flags);
                self.nodes[n2].add_conn(node1 as u16, p1, p2, conn_flags);
            }
        } else {
            self.nodes[n1].delete_conn(existing);
            let back = self.nodes[n2].find_conn_idx(node1 as u16);
            if back != WEB_NONE {
                self.nodes[n2].delete_conn(back);
            }
        }
    }

    /// Matches `C_web_path::FindNodeID` (`pathweb.cpp:324`).
    #[must_use]
    pub fn find_node_id(&self, id: u16) -> i32 {
        for (i, n) in self.nodes.iter().enumerate() {
            if n.id == id {
                return i as i32;
            }
        }
        -1
    }

    /// Matches `C_web_path::IsSorted` (`pathweb.cpp:848`).
    #[must_use]
    pub fn is_sorted(&self) -> bool {
        for i in 1..self.nodes.len() {
            if self.nodes[i].pos.x < self.nodes[i - 1].pos.x {
                return false;
            }
        }
        true
    }

    /// Faithful port of `C_web_path::DeleteNode(uint node)`
    /// (`Game.exe` `0x0054a410`, RVA `0x14a410`, `game/ai/pathweb.cpp:120`).
    ///
    /// Removes all connections to `node`, redirects connections to the last node
    /// into `node`, destroys `node`'s connections, and moves the last node into its slot.
    pub fn delete_node(&mut self, node: u32) {
        let count = self.nodes.len();
        let idx = node as usize;
        if idx >= count {
            return;
        }
        let target = idx as u16;
        let last = (count - 1) as u16;

        for i in 0..count {
            if i != idx {
                let c = self.nodes[i].find_conn_idx(target);
                if c != WEB_NONE {
                    self.nodes[i].delete_conn(c);
                }
            }
        }
        for i in 0..count {
            if i != idx {
                let c = self.nodes[i].find_conn_idx(last);
                if let Some(conn) = self.nodes[i].get_conn_mut(c) {
                    conn.node = target;
                }
            }
        }
        self.nodes[idx].destroy();
        self.nodes.swap_remove(idx);
    }

    /// Faithful port of `C_web_path::MergeNodes(C_chunk *chunk)`
    /// (`Game.exe` `0x0054ab40`, RVA `0x14ab40`, `game/ai/pathweb.cpp:272`).
    ///
    /// Reads a `WEB_NODES_MAGIC` block from `chunk`, appends the nodes, reads their
    /// connections, and shifts each appended connection's destination node index by
    /// the prior node count.
    pub fn merge_nodes(&mut self, chunk: &mut ChunkReader<'_>) {
        let Some(magic) = chunk.read_u32() else {
            return;
        };
        if magic != WEB_NODES_MAGIC {
            return;
        }
        let Some(count) = chunk.read_u32() else {
            return;
        };
        let first = self.nodes.len();
        self.resize((first as u32).saturating_add(count));

        let mut pending_counts = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let Some((node, conn_count)) = WebNode::read_header_from_chunk(chunk) else {
                return;
            };
            self.nodes.push(node);
            pending_counts.push(conn_count);
        }

        let end = self.nodes.len();
        for (node, &conn_count) in self.nodes[first..end].iter_mut().zip(&pending_counts) {
            node.max_conns = 0;
            node.num_conns = 0;
            node.conns.clear();
            node.resize(u16::from(conn_count));
            for _ in 0..conn_count {
                let Some(mut conn) = WebConnection::read_from_chunk(chunk) else {
                    node.num_conns = node.conns.len() as u8;
                    return;
                };
                conn.node = conn.node.wrapping_add(first as u16);
                node.conns.push(conn);
            }
            node.num_conns = conn_count;
        }
    }

    /// Faithful port of `C_web_path::RecompileDistance(uint node)`
    /// (`Game.exe` `0x0054ade0`, RVA `0x14ade0`, `game/ai/pathweb.cpp:300`).
    ///
    /// Recomputes the Euclidean distance on every connection leaving `node` and on the
    /// matching reverse connection from each neighbor.
    pub fn recompile_distance(&mut self, node: u32) {
        let idx = node as usize;
        if idx >= self.nodes.len() {
            return;
        }
        let num_conns = self.nodes[idx].conns.len();
        for i in 0..num_conns {
            let other = usize::from(self.nodes[idx].conns[i].node);
            if other >= self.nodes.len() {
                continue;
            }
            let from = self.nodes[idx].pos;
            let to = self.nodes[other].pos;
            let distance = (to - from).magnitude();
            self.nodes[idx].conns[i].distance = distance;
            let back = self.nodes[other].find_conn_idx(node as u16);
            if let Some(back_conn) = self.nodes[other].get_conn_mut(back) {
                back_conn.distance = distance;
            }
        }
    }

    /// Faithful port of `C_web_path::ReleaseSelect()`
    /// (`Game.exe` `0x0054af10`, RVA `0x14af10`, `game/ai/pathweb.cpp:316`).
    ///
    /// Clears `WEBF_SELECTED` on every connection of every node.
    pub fn release_select(&mut self) {
        for node in &mut self.nodes {
            for conn in &mut node.conns {
                conn.flags &= !WEBF_SELECTED;
            }
        }
    }

    /// Faithful port of `C_web_path::FindSelectedLine(uint &node1, uint &node2)`
    /// (`Game.exe` `0x0054c5a0`, RVA `0x14c5a0`, `game/ai/pathweb.cpp:682`).
    ///
    /// Returns the first `(node1, node2)` pair whose connection has `WEBF_SELECTED`,
    /// or `(u32::MAX, u32::MAX)` if none is selected.
    #[must_use]
    pub fn find_selected_line(&self) -> (u32, u32) {
        for (i, node) in self.nodes.iter().enumerate() {
            for conn in &node.conns {
                if (conn.flags & WEBF_SELECTED) != 0 {
                    return (i as u32, u32::from(conn.node));
                }
            }
        }
        (u32::MAX, u32::MAX)
    }

    /// Faithful port of `C_web_path::IncludeNode(uint input_node1, uint node2)`
    /// (`Game.exe` `0x0054c620`, RVA `0x14c620`, `game/ai/pathweb.cpp:697`).
    ///
    /// Inserts a midpoint node between `node1` and `node2` if `LegalConnect` allows it,
    /// splitting the bidirectional edge and preserving each direction's original flags.
    pub fn include_node(&mut self, node1: u32, node2: u32) {
        let n1 = node1 as usize;
        let n2 = node2 as usize;
        if n1 >= self.nodes.len() || n2 >= self.nodes.len() {
            return;
        }
        let start = self.nodes[n1].pos;
        let finish = self.nodes[n2].pos;
        let half = (start - finish) * 0.5;
        let mid = half + finish;
        let Some(conn_flags) = self.legal_connect(node1, node2) else {
            return;
        };
        let new_idx = self.add_node(mid.x, mid.y, mid.z, conn_flags) as usize;
        let idx1 = self.nodes[n1].find_conn_idx(node2 as u16);
        let idx2 = self.nodes[n2].find_conn_idx(node1 as u16);
        if idx1 == WEB_NONE || idx2 == WEB_NONE {
            return;
        }
        let flags1 = self.nodes[n1].conns[usize::from(idx1)].flags;
        let flags2 = self.nodes[n2].conns[usize::from(idx2)].flags;
        self.nodes[n1].delete_conn(idx1);
        self.nodes[n2].delete_conn(idx2);
        let pos1 = self.nodes[n1].pos;
        let pos2 = self.nodes[n2].pos;
        let pos3 = self.nodes[new_idx].pos;
        let new_u16 = new_idx as u16;
        self.nodes[n1].add_conn(new_u16, pos1, pos3, flags1);
        self.nodes[new_idx].add_conn(node1 as u16, pos1, pos3, flags2);
        self.nodes[n2].add_conn(new_u16, pos2, pos3, flags2);
        self.nodes[new_idx].add_conn(node2 as u16, pos2, pos3, flags1);
    }

    /// Faithful port of `C_web_path::FlipOneWay(uint node1, uint node2, bool both)`
    /// (`Game.exe` `0x0054c8d0`, RVA `0x14c8d0`, `game/ai/pathweb.cpp:726`).
    ///
    /// With `both == true`, clears `WEBF_ONEWAY` on both directions; otherwise flips
    /// which direction carries `WEBF_ONEWAY`.
    pub fn flip_one_way(&mut self, node1: u32, node2: u32, both: bool) {
        let n1 = node1 as usize;
        let n2 = node2 as usize;
        if n1 >= self.nodes.len() || n2 >= self.nodes.len() {
            return;
        }
        let c1 = self.nodes[n1].find_conn_idx(node2 as u16);
        let c2 = self.nodes[n2].find_conn_idx(node1 as u16);
        if c1 == WEB_NONE || c2 == WEB_NONE {
            return;
        }
        let i1 = usize::from(c1);
        let i2 = usize::from(c2);
        if both {
            self.nodes[n1].conns[i1].flags &= !WEBF_ONEWAY;
            self.nodes[n2].conns[i2].flags &= !WEBF_ONEWAY;
        } else if (self.nodes[n1].conns[i1].flags & WEBF_ONEWAY) != 0 {
            self.nodes[n1].conns[i1].flags &= !WEBF_ONEWAY;
            self.nodes[n2].conns[i2].flags |= WEBF_ONEWAY;
        } else {
            self.nodes[n1].conns[i1].flags |= WEBF_ONEWAY;
            self.nodes[n2].conns[i2].flags &= !WEBF_ONEWAY;
        }
    }

    /// Faithful port of `C_web_path::SortNodesByX()`
    /// (`Game.exe` `0x0054cba0`, RVA `0x14cba0`, `game/ai/pathweb.cpp:819`).
    ///
    /// Selection-sorts nodes by ascending `pos.x` and remaps all connection indices
    /// across the web whenever two nodes are swapped.
    pub fn sort_nodes_by_x(&mut self) {
        if self.is_sorted() {
            return;
        }
        let count = self.nodes.len();
        for i in 0..count {
            let mut min = i;
            for j in (i + 1)..count {
                if self.nodes[j].pos.x < self.nodes[min].pos.x {
                    min = j;
                }
            }
            if min == i {
                continue;
            }
            let i_u16 = i as u16;
            let min_u16 = min as u16;
            for node in &mut self.nodes {
                for conn in &mut node.conns {
                    if conn.node == min_u16 {
                        conn.node = i_u16;
                    } else if conn.node == i_u16 {
                        conn.node = min_u16;
                    }
                }
            }
            self.nodes.swap(i, min);
        }
    }
}

impl Default for WebPath {
    fn default() -> Self {
        Self::new(50)
    }
}

// ============================================================================
// Part 2: Road Network (`road_web.h`, `road_web.cpp`) — 1 function
// ============================================================================

/// Single lane descriptor (`S_road_lanes::S_lane`, 8 bytes on disk).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RoadLane {
    pub count: [u8; 2],
    pub lane_type: u8,
    pub width: f32,
}

impl RoadLane {
    pub fn read_from_chunk(chunk: &mut ChunkReader<'_>) -> Option<Self> {
        let c0 = chunk.read_u8()?;
        let c1 = chunk.read_u8()?;
        let lane_type = chunk.read_u8()?;
        chunk.skip(1)?; // 1-byte struct padding before f32
        let width = chunk.read_f32()?;
        Some(Self {
            count: [c0, c1],
            lane_type,
            width,
        })
    }

    pub fn write_to_vec(&self, out: &mut Vec<u8>) {
        out.push(self.count[0]);
        out.push(self.count[1]);
        out.push(self.lane_type);
        out.push(0);
        out.extend_from_slice(&self.width.to_le_bytes());
    }
}

/// Road outgoing from a crossing (`S_road_lanes`, 0x34 bytes on disk).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RoadLanes {
    pub cross: u16,
    pub distance: f32,
    pub angle: f32,
    pub priority: bool,
    pub capacity: u16,
    pub count: u16,
    pub lane: [RoadLane; ROAD_LANES],
}

impl RoadLanes {
    pub fn read_from_chunk(chunk: &mut ChunkReader<'_>) -> Option<Self> {
        let cross = chunk.read_u16()?;
        chunk.skip(2)?; // pad before f32
        let distance = chunk.read_f32()?;
        let angle = chunk.read_f32()?;
        let priority = chunk.read_u8()? != 0;
        chunk.skip(1)?; // pad before u16
        let capacity = chunk.read_u16()?;
        let count = chunk.read_u16()?;
        chunk.skip(2)?; // pad before lane array
        let lane = [
            RoadLane::read_from_chunk(chunk)?,
            RoadLane::read_from_chunk(chunk)?,
            RoadLane::read_from_chunk(chunk)?,
            RoadLane::read_from_chunk(chunk)?,
        ];
        Some(Self {
            cross,
            distance,
            angle,
            priority,
            capacity,
            count,
            lane,
        })
    }

    pub fn write_to_vec(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.cross.to_le_bytes());
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(&self.distance.to_le_bytes());
        out.extend_from_slice(&self.angle.to_le_bytes());
        out.push(u8::from(self.priority));
        out.push(0);
        out.extend_from_slice(&self.capacity.to_le_bytes());
        out.extend_from_slice(&self.count.to_le_bytes());
        out.extend_from_slice(&[0, 0]);
        for l in &self.lane {
            l.write_to_vec(out);
        }
    }
}

/// Road crossing (`S_road_crossing`, 0xec bytes on disk).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RoadCrossing {
    pub pos: Vec3,
    pub semaphore: bool,
    pub speed: f32,
    pub conns: [u16; ROAD_CROSSING_CONNS],
    pub lanes: [RoadLanes; ROAD_CROSSING_CONNS],
}

impl RoadCrossing {
    pub fn read_from_chunk(chunk: &mut ChunkReader<'_>) -> Option<Self> {
        let pos = chunk.read_vec3()?;
        let semaphore = chunk.read_u8()? != 0;
        chunk.skip(3)?; // pad before f32
        let speed = chunk.read_f32()?;
        let conns = [
            chunk.read_u16()?,
            chunk.read_u16()?,
            chunk.read_u16()?,
            chunk.read_u16()?,
        ];
        let lanes = [
            RoadLanes::read_from_chunk(chunk)?,
            RoadLanes::read_from_chunk(chunk)?,
            RoadLanes::read_from_chunk(chunk)?,
            RoadLanes::read_from_chunk(chunk)?,
        ];
        Some(Self {
            pos,
            semaphore,
            speed,
            conns,
            lanes,
        })
    }

    pub fn write_to_vec(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.pos.x.to_le_bytes());
        out.extend_from_slice(&self.pos.y.to_le_bytes());
        out.extend_from_slice(&self.pos.z.to_le_bytes());
        out.push(u8::from(self.semaphore));
        out.extend_from_slice(&[0, 0, 0]);
        out.extend_from_slice(&self.speed.to_le_bytes());
        for c in &self.conns {
            out.extend_from_slice(&c.to_le_bytes());
        }
        for l in &self.lanes {
            l.write_to_vec(out);
        }
    }
}

/// Road node (`S_road_node`, 0x18 bytes on disk).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RoadNode {
    pub pos: Vec3,
    pub speed: f32,
    pub conns: [u16; ROAD_NODE_CONNS],
    pub cross0: u16,
    pub cross1: u16,
}

impl RoadNode {
    pub fn read_from_chunk(chunk: &mut ChunkReader<'_>) -> Option<Self> {
        let pos = chunk.read_vec3()?;
        let speed = chunk.read_f32()?;
        let conns = [chunk.read_u16()?, chunk.read_u16()?];
        let cross0 = chunk.read_u16()?;
        let cross1 = chunk.read_u16()?;
        Some(Self {
            pos,
            speed,
            conns,
            cross0,
            cross1,
        })
    }

    pub fn write_to_vec(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.pos.x.to_le_bytes());
        out.extend_from_slice(&self.pos.y.to_le_bytes());
        out.extend_from_slice(&self.pos.z.to_le_bytes());
        out.extend_from_slice(&self.speed.to_le_bytes());
        for c in &self.conns {
            out.extend_from_slice(&c.to_le_bytes());
        }
        out.extend_from_slice(&self.cross0.to_le_bytes());
        out.extend_from_slice(&self.cross1.to_le_bytes());
    }
}

/// Vehicle road network (`C_roads`, `road_web.h`, `road_web.cpp`).
#[derive(Debug, Clone, Default)]
pub struct RoadNetwork {
    pub crossings: Vec<RoadCrossing>,
    pub nodes: Vec<RoadNode>,
}

impl RoadNetwork {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            crossings: Vec::new(),
            nodes: Vec::new(),
        }
    }

    /// Faithful port of `C_roads::MergeData(C_chunk *chunk)`
    /// (`Game.exe` `0x0055a210`, RVA `0x15a210`, `game/ai/road_web.cpp:83`).
    ///
    /// Appends another `road.bin` stream (version `ROAD_VERSION == 2`) onto the existing
    /// network, shifting the appended crossings' and nodes' connection indices past the
    /// previously present crossing and node counts.
    pub fn merge_data(&mut self, chunk: &mut ChunkReader<'_>) -> bool {
        let Some(version) = chunk.read_i32() else {
            return false;
        };
        if version != ROAD_VERSION {
            return false;
        }
        let old_crossings = self.crossings.len();
        let old_nodes = self.nodes.len();

        let Some(crossing_count) = chunk.read_i32() else {
            return false;
        };
        if crossing_count > 0 {
            let count = crossing_count as usize;
            self.crossings.reserve(count);
            for _ in 0..count {
                let Some(c) = RoadCrossing::read_from_chunk(chunk) else {
                    return false;
                };
                self.crossings.push(c);
            }
        }

        let Some(node_count) = chunk.read_i32() else {
            return false;
        };
        if node_count > 0 {
            let count = node_count as usize;
            self.nodes.reserve(count);
            for _ in 0..count {
                let Some(n) = RoadNode::read_from_chunk(chunk) else {
                    return false;
                };
                self.nodes.push(n);
            }
        }

        if old_crossings != 0 {
            let add_nodes = old_nodes as u16;
            let add_crossings = old_crossings as u16;
            for crossing in self.crossings.iter_mut().skip(old_crossings) {
                for conn in &mut crossing.conns {
                    if (*conn & NEARNODE_FLAG) != 0 {
                        *conn = conn.wrapping_add(add_nodes);
                    } else {
                        *conn = conn.wrapping_add(add_crossings);
                    }
                }
            }
        }
        if old_nodes != 0 {
            let add_nodes = old_nodes as u16;
            let add_crossings = old_crossings as u16;
            for node in self.nodes.iter_mut().skip(old_nodes) {
                for conn in &mut node.conns {
                    if (*conn & NEARNODE_FLAG) != 0 {
                        *conn = conn.wrapping_add(add_nodes);
                    } else {
                        *conn = conn.wrapping_add(add_crossings);
                    }
                }
            }
        }
        true
    }
}

// ============================================================================
// Part 3: AI Checkpoint Search Callbacks (`jp_ai_checkpoints.cpp`) — 5 functions
// ============================================================================

/// Search state held in `AIManager.wayfind` (`ai_wayfind`, `jp_ai_main.h`).
#[derive(Debug, Clone, Default)]
pub struct AiWayfindState {
    pub from: Vec3,
    pub to: Vec3,
    pub dir: Vec3,
    pub found_pos: Vec3,
    pub min_dist: f32,
    pub run_dist_sq: f32,
    pub forward_state: i32,
    pub target_node: i32,
    pub target_node2: i32,
}

/// Faithful port of `fxForwardShortest(ushort from, ushort to, uchar conn)`
/// (`Game.exe` `0x004f8a00`, RVA `0xf8a00`, `game/ai/jp_ai_checkpoints.cpp:87`).
#[must_use]
pub fn fx_forward_shortest(
    web: &WebPath,
    wayfind: &mut AiWayfindState,
    from: u16,
    to: u16,
    conn: u8,
) -> f32 {
    let Some(a) = web.nodes.get(usize::from(from)) else {
        return 0.0;
    };
    let Some(b) = web.nodes.get(usize::from(to)) else {
        return 0.0;
    };
    let d = b.pos - wayfind.to;
    let mut mult = 1.0_f32;
    let dist = d.magnitude2();
    if dist > wayfind.run_dist_sq {
        mult += (dist - wayfind.run_dist_sq) * 0.5;
    }
    wayfind.run_dist_sq = dist;
    let cost = a.get_conn(u16::from(conn)).map_or(0.0, |c| c.distance);
    mult * cost
}

/// Faithful port of `fxRunawayEndFuncV1(ushort node)`
/// (`Game.exe` `0x004f8af0`, RVA `0xf8af0`, `game/ai/jp_ai_checkpoints.cpp:103`).
#[must_use]
pub fn fx_runaway_end_func_v1(web: &WebPath, wayfind: &mut AiWayfindState, node: u16) -> i32 {
    let Some(n) = web.nodes.get(usize::from(node)) else {
        return 0;
    };
    let d = n.pos - wayfind.from;
    if d.magnitude2() > wayfind.run_dist_sq {
        wayfind.found_pos = n.pos;
        return 1;
    }
    0
}

/// Faithful port of `fxRunawayFuncV1(ushort from, ushort to, uchar conn)`
/// (`Game.exe` `0x004f8ba0`, RVA `0xf8ba0`, `game/ai/jp_ai_checkpoints.cpp:116`).
#[must_use]
pub fn fx_runaway_func_v1(
    web: &WebPath,
    wayfind: &AiWayfindState,
    from: u16,
    to: u16,
    conn: u8,
) -> f32 {
    let Some(a) = web.nodes.get(usize::from(from)) else {
        return 0.0;
    };
    let Some(b) = web.nodes.get(usize::from(to)) else {
        return 0.0;
    };
    let cost = a.get_conn(u16::from(conn)).map_or(0.0, |c| c.distance);
    let mut dir = b.pos - a.pos;
    dir /= cost;
    dir.normalize();
    let t = 2.0 - dir.dot(wayfind.dir);
    cost * t * t
}

/// Faithful port of `fxForward2EndFuncV1(ushort node)`
/// (`Game.exe` `0x004f8da0`, RVA `0xf8da0`, `game/ai/jp_ai_checkpoints.cpp:131`).
#[must_use]
pub fn fx_forward2_end_func_v1(wayfind: &AiWayfindState, _node: u16) -> i32 {
    match wayfind.forward_state {
        0 => 0,
        1 => 3,
        2 => 1,
        _ => 0,
    }
}

/// Faithful port of `fxForward2FuncV1(ushort from, ushort to, uchar conn)`
/// (`Game.exe` `0x004f8dc0`, RVA `0xf8dc0`, `game/ai/jp_ai_checkpoints.cpp:148`).
#[must_use]
pub fn fx_forward2_func_v1(
    web: &WebPath,
    wayfind: &mut AiWayfindState,
    from: u16,
    to: u16,
    conn: u8,
) -> f32 {
    let Some(a) = web.nodes.get(usize::from(from)) else {
        return 0.0;
    };
    let Some(b) = web.nodes.get(usize::from(to)) else {
        return 0.0;
    };
    let first = wayfind.target_node;
    let last = wayfind.target_node2;
    let to_i32 = i32::from(to);
    let from_i32 = i32::from(from);
    let conn_dist = a.get_conn(u16::from(conn)).map_or(0.0, |c| c.distance);

    let d = b.pos - wayfind.to;
    let sq = d.magnitude2();
    let result = if to_i32 == last && first != last && from_i32 != first {
        wayfind.forward_state = 2;
        let diff = b.pos - wayfind.to;
        diff.magnitude_grouped_yzx() + conn_dist - sq.sqrt()
    } else if to_i32 == first || to_i32 == last {
        wayfind.forward_state = 2;
        let diff = a.pos - wayfind.to;
        diff.magnitude() - sq.sqrt()
    } else {
        let diff_a = a.pos - wayfind.to;
        wayfind.forward_state = 0;
        // Exact X, Z, Y sum order from VC6 0x4f8faa.
        if diff_a.x * diff_a.x + diff_a.z * diff_a.z + diff_a.y * diff_a.y < sq {
            wayfind.found_pos = a.pos;
            wayfind.forward_state = 1;
            return 666_666.0;
        }
        if sq < wayfind.min_dist {
            wayfind.forward_state = 2;
            return conn_dist;
        }
        let mut step = b.pos - a.pos;
        step /= conn_dist;
        let t = 2.0 - step.dot(wayfind.dir);
        return conn_dist * (t * t);
    };
    result.max(0.0)
}

// ============================================================================
// Part 4: AI Entity Core, AI Loop & Script VM (`jp_ai_entity.h`, `jp_ai_entity.cpp`) — 11 functions
// ============================================================================

/// Opaque actor handle used in pure-std entity behavioral simulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ActorId(pub u32);

/// Opaque frame handle used in pure-std entity behavioral simulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct FrameId(pub u32);

/// Scalar modifier that linearly changes at `rate` per ms for `time` ms (`ai_modifier`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AiModifier {
    pub value: f32,
    pub rate: f32,
    pub time: u32,
}

impl AiModifier {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            value: 1.0,
            rate: 0.0,
            time: 0,
        }
    }

    pub fn init(&mut self) {
        self.value = 1.0;
        self.rate = 0.0;
        self.time = 0;
    }

    /// Matches `ai_modifier::Tick(uint dt)` (`0x51afc0`).
    pub fn tick(&mut self, dt: u32) {
        if self.time != 0 {
            if self.time <= dt {
                self.value += self.time as f32 * self.rate;
                self.time = 0;
            } else {
                self.value += dt as f32 * self.rate;
                self.time -= dt;
            }
        }
    }
}

impl Default for AiModifier {
    fn default() -> Self {
        Self::new()
    }
}

/// Character log entry (`ai_character_log`, `jp_ai_entity.h`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CharacterLog {
    pub character: ActorId,
    pub relation: u32,
    pub provocation: f32,
    pub seen_time: u32,
    pub heard_time: u32,
    pub ohrozeni: f32,
    pub anger: f32,
    pub fear: f32,
}

/// Entity character memory (`ai_logs`).
#[derive(Debug, Clone, Default)]
pub struct EntityLogs {
    pub entries: Vec<CharacterLog>,
    pub initialized: bool,
}

impl EntityLogs {
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn init(&mut self) {
        self.initialized = true;
    }

    #[must_use]
    pub fn get_log(&self, actor: ActorId) -> Option<&CharacterLog> {
        self.entries.iter().find(|e| e.character == actor)
    }

    #[must_use]
    pub fn get_log_mut(&mut self, actor: ActorId) -> Option<&mut CharacterLog> {
        self.entries.iter_mut().find(|e| e.character == actor)
    }
}

/// Entity character traits (`ai_character`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct EntityCharacter {
    pub intelligence: f32,
    pub morale: f32,
    pub aggressivity: f32,
    pub sight: f32,
    pub hearing: f32,
    pub initialized: bool,
}

impl EntityCharacter {
    pub fn init(&mut self) {
        self.initialized = true;
    }
}

/// Entity speech manager state (`ai_talkman`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct EntityTalkman {
    pub enabled: bool,
    pub frame_count: u32,
}

impl EntityTalkman {
    pub fn init(&mut self) {
        self.enabled = true;
    }

    pub fn new_frame(&mut self) {
        self.frame_count = self.frame_count.wrapping_add(1);
    }
}

/// Entity ghost-collision tracker (`ai_ghost`).
#[derive(Debug, Clone, Default)]
pub struct EntityGhost {
    pub actors: Vec<ActorId>,
    pub changed: bool,
}

impl EntityGhost {
    pub fn init(&mut self) {
        self.actors.clear();
        self.changed = false;
    }

    pub fn reset(&mut self) {
        self.actors.clear();
        self.changed = true;
    }
}

/// Entity action-button using object (`C_using_object::S_using_object`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EntityUsingObject {
    pub pos: Vec3,
    pub radius_sq: f32,
    pub flags: u32,
    pub frame: Option<FrameId>,
    pub actor: Option<ActorId>,
    pub item_id: u16,
    pub ammo_loaded: i32,
}

/// Entity fight-mode table (`ai_fight_modes`).
#[derive(Debug, Clone, PartialEq)]
pub struct EntityFightModes {
    pub weights: [[f32; 5]; FIGHTMODES],
    pub initialized: bool,
}

impl EntityFightModes {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            weights: [[0.0; 5]; FIGHTMODES],
            initialized: false,
        }
    }

    pub fn init(&mut self) {
        self.initialized = true;
    }
}

impl Default for EntityFightModes {
    fn default() -> Self {
        Self::new()
    }
}

/// Locked substate entry (`ai_substate_lock`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SubstateLock {
    pub state: u32,
    pub substate: i32,
    pub time: f32,
}

/// Parameters stored inside an `EntityAction` (`ai_action::params`).
#[derive(Debug, Clone, PartialEq)]
pub enum ActionPayload {
    Move {
        pos: Vec3,
        mode: u32,
        way_mode: u32,
        flags: u32,
        dist: f32,
    },
    Follow {
        target: ActorId,
        dist: f32,
        way_mode: u32,
        flags: u32,
    },
    TurnTo {
        target: ActorId,
    },
    Fire {
        target: ActorId,
        dist: f32,
        flags: u32,
    },
    RunawayDist {
        actor: ActorId,
        dist: f32,
        last_shock: u32,
        look_wait: u32,
        way_mode: u32,
    },
    SideLook {
        dir: Vec3,
        scale: f32,
        duration: u32,
    },
    UnLink {
        param: u32,
    },
    RunCloserTo {
        actor: ActorId,
        dist: f32,
        end_dist: f32,
        flags: u32,
        way_mode: u32,
    },
    Freeze {
        time: u32,
        stage: u32,
    },
    MoveToCar {
        car: ActorId,
        dist: f32,
        end_dist: f32,
        seat: i32,
        flags: u32,
        way_mode: u32,
    },
    StepAway {
        actor: ActorId,
    },
    Strafe {
        duration: u32,
        flags: u32,
        radius: f32,
    },
    Jump {
        flags: u32,
    },
    CrouchFight {
        target: ActorId,
        range: f32,
        flags: u32,
    },
    NormalFight {
        target: ActorId,
        path_range: f32,
        way_mode: u32,
    },
    Search {
        range: f32,
        way_mode: u32,
    },
    KickDriver {
        human: ActorId,
        dist: f32,
        door_dist: f32,
        way_mode: u32,
    },
    HostileCoverage {
        interval: u32,
    },
    CarJump {
        flags: u32,
    },
    CarStop {
        car: ActorId,
        way_mode: u32,
        pos: Vec3,
    },
    CarAim {
        car: ActorId,
        way_mode: u32,
        pos: Vec3,
    },
    PoliceCall {
        phone: u32,
        time: u32,
        way_mode: u32,
    },
}

/// A queued entity job, idle, or modifier (`ai_action`).
#[derive(Debug, Clone, PartialEq)]
pub struct EntityAction {
    pub action_type: i32,
    pub uid: u32,
    pub job_uid: u32,
    pub parent_id: u32,
    pub payload: ActionPayload,
}

/// Entity action manager (`ai_action_manager`, `jp_ai_entity.h`).
#[derive(Debug, Clone, Default)]
pub struct EntityActionManager {
    pub jobs: Vec<EntityAction>,
    pub idles: Vec<EntityAction>,
    pub modifiers: Vec<EntityAction>,
    pub uid: u32,
}

impl EntityActionManager {
    pub fn clear(&mut self, reset_uid: bool) {
        self.jobs.clear();
        self.idles.clear();
        self.modifiers.clear();
        if reset_uid {
            self.uid = 0;
        }
    }

    pub fn gen_uid(&mut self) -> u32 {
        self.uid = self.uid.wrapping_add(1);
        self.uid
    }

    #[must_use]
    pub fn make_action(
        &mut self,
        action_type: i32,
        job_uid: u32,
        payload: ActionPayload,
    ) -> EntityAction {
        let uid = self.gen_uid();
        EntityAction {
            action_type,
            uid,
            job_uid,
            parent_id: job_uid,
            payload,
        }
    }

    pub fn add_job(&mut self, action: EntityAction) {
        self.jobs.push(action);
    }

    pub fn new_job(&mut self, action: EntityAction) {
        self.clear(false);
        self.jobs.push(action);
    }

    pub fn add_idle(&mut self, action: EntityAction) {
        self.idles.push(action);
    }

    pub fn new_idle(&mut self, action: EntityAction) {
        self.idles.clear();
        self.idles.push(action);
    }

    pub fn add_modifier(&mut self, action: EntityAction) {
        self.modifiers.push(action);
    }

    pub fn new_modifier(&mut self, action: EntityAction) {
        self.modifiers.clear();
        self.modifiers.push(action);
    }

    #[must_use]
    pub fn get_job(&self) -> Option<&EntityAction> {
        self.jobs.last()
    }

    /// Returns the last job whose `parent_id == 0` (`ai_action_manager::GetBaseJob`).
    #[must_use]
    pub fn get_base_job(&self) -> Option<&EntityAction> {
        self.jobs.iter().rev().find(|j| j.parent_id == 0)
    }

    #[must_use]
    pub fn has_action(&self, action_type: i32, only_jobs: bool) -> bool {
        if self.jobs.iter().any(|a| a.action_type == action_type) {
            return true;
        }
        if !only_jobs
            && (self.idles.iter().any(|a| a.action_type == action_type)
                || self.modifiers.iter().any(|a| a.action_type == action_type))
        {
            return true;
        }
        false
    }
}

/// Operand for `CMD_ENTITY_MOVE` (`S_operand`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScriptOperand {
    pub reg: i32,
    pub value: f32,
}

/// Decoded entity script instruction (`C_program::S_instruction`).
#[derive(Debug, Clone, PartialEq)]
pub struct EntityInstruction {
    pub command: i32,
    pub params: EntityCommandParams,
}

/// Typed payload for all 64 entity commands (`0x1000..=0x103f`) plus base `C_program` fallback.
#[derive(Debug, Clone, PartialEq)]
pub enum EntityCommandParams {
    None,
    EntityMove {
        node: ScriptOperand,
        run: bool,
    },
    PlayAnim {
        anim: String,
        result_reg: i32,
        simple: bool,
    },
    LookTo {
        pos: Vec3,
    },
    ActorReg(i32),
    Talk {
        reg: i32,
        speech: u32,
        kind: u32,
    },
    UseCar {
        reg: i32,
        seat: i32,
    },
    CompareOwner {
        reg: i32,
        value_same: i32,
        value_other: i32,
    },
    MoveToCar {
        reg: i32,
        seat: u32,
        run: i32,
    },
    CarHunt {
        car_reg: i32,
        target_reg: i32,
        how: u32,
        time: u32,
        factor: u32,
        result_reg: i32,
    },
    CarEscape {
        car_reg: i32,
        target_reg: i32,
        frame_reg: i32,
        stop: i32,
        speed: f32,
        dist: f32,
        factor: f32,
    },
    CarMoveTo {
        car_reg: i32,
        frame_reg: i32,
        back: i32,
        stop: i32,
        flags: u32,
    },
    ActionMove {
        node: u16,
        mode: u32,
    },
    ActionFollow {
        reg: i32,
        flags: u32,
        frame_reg: i32,
        dist: f32,
    },
    EnterDoor {
        door_reg: i32,
        close_after: i32,
    },
    IntFloat {
        value1: i32,
        value2: f32,
    },
    UseRailway {
        range_sq: f32,
    },
    Runaway {
        actor_reg: i32,
        flags: u32,
        distance: f32,
    },
    SideLook {
        actor_reg: i32,
        duration: u32,
    },
    RunCloserTo {
        reg: u32,
        value1: f32,
        value2: f32,
    },
    IntValue(i32),
    UintValue(u32),
    U16Value(u16),
    MoveToFrame {
        reg: u32,
        flags: u32,
        value: f32,
    },
    Strafe {
        flags: u32,
        time: f32,
    },
    StateParams {
        state: i32,
        substate: i32,
        lock: i32,
        time: f32,
    },
    GroupAdd {
        group_reg: u32,
        actor_reg: u32,
        role: u32,
    },
    GroupActor {
        group_reg: u32,
        actor_reg: u32,
    },
    GroupAddCar {
        group_reg: u32,
        actor_reg: u32,
        factor: u32,
    },
    Watch {
        watcher_reg: u32,
        target_reg: u32,
        result_reg: u32,
        threshold: f32,
        range: f32,
    },
}

/// Collision query payload for `C_entity::Collision`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EntityCollisionInfo {
    pub other: Option<ActorId>,
    pub v1: Vec3,
    pub v2: Vec3,
    pub v3: Vec3,
    pub force: f32,
    pub frame: Option<FrameId>,
}

/// Hit payload for `C_entity::Hit`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EntityHitInfo {
    pub hit_type: i32,
    pub v1: Vec3,
    pub v2: Vec3,
    pub v3: Vec3,
    pub damage: f32,
    pub attacker: Option<ActorSummary>,
    pub part: u32,
    pub frame: Option<FrameId>,
}

/// Lightweight actor metadata queried from the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActorSummary {
    pub id: ActorId,
    pub actor_type: i32,
    pub faction: Option<u32>,
    pub frame: Option<FrameId>,
    pub car: Option<ActorId>,
}

/// Snapshot of a police action (`ai_police_action`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoliceActionSnapshot {
    pub id: u32,
    pub state: i32,
    pub flags: i32,
    pub last_seen: u32,
    pub car: Option<ActorId>,
    pub suspect: Option<ActorId>,
    pub suspect_car: Option<ActorId>,
    pub on_foot: bool,
    pub member_index: i32,
}

/// Snapshot of a fighting party (`ai_fight_followship`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FightPartySnapshot {
    pub party_type: i32,
    pub car: Option<ActorId>,
    pub car_place: Vec3,
    pub member_index: u32,
}

/// Request parameters for `C_talkman::Say`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TalkSayRequest {
    pub speech_type: u32,
    pub delay: u32,
    pub delay_range: u32,
    pub first_delay: u32,
    pub first_delay_range: u32,
    pub probability: u32,
    pub flags: u32,
}

/// Request parameters for `C_entity::SpawnPolice`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpawnPoliceRequest {
    pub suspect: Option<ActorId>,
    pub substate: i32,
    pub action_mode: u32,
    pub radius: f32,
    pub action_id: u32,
}

/// Request parameters for `C_sledovacka::AddCarHunt`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CarHuntRequest {
    pub hunter: ActorId,
    pub target: ActorId,
    pub how: u32,
    pub time: u32,
    pub factor: f32,
}

/// Request parameters for `C_sledovacka::AddCarEscape`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CarEscapeRequest {
    pub escaper: ActorId,
    pub target: ActorId,
    pub place: Vec3,
    pub stop: bool,
    pub speed: f32,
    pub dist: f32,
    pub factor: f32,
}

/// Request parameters for `C_sledovacka::AddCarMoveTo`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CarMoveToRequest {
    pub mover: ActorId,
    pub place: Vec3,
    pub back: bool,
    pub stop: bool,
    pub flags: u32,
}

/// Parameters for `CMD_ENTITY_WATCH` visibility evaluation.
#[derive(Debug, Clone, Copy, PartialEq)]
struct WatchRequest {
    watcher_reg: u32,
    target_reg: u32,
    result_reg: u32,
    threshold: f32,
    range: f32,
}

/// Axis-aligned bounding box for `CMD_ENTITY_WATCH`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BoundBox {
    pub min: Vec3,
    pub max: Vec3,
}

/// Dynamic collision hit returned by `FindDynamicCollsInLine`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DynamicCollOwner {
    pub actor: ActorId,
    pub actor_type: i32,
    pub frame: Option<FrameId>,
}

/// Host environment abstraction for `C_entity` methods (`Init`, `GameInit`, `LoadData`,
/// `Collision`, `Hit`, `AI`, `Update`, `Death`, `Process`).
pub trait EntityHost {
    fn game_time(&self) -> u32;
    fn rnd(&mut self, max: u32) -> u32;

    // C_human / C_program lifecycle hooks
    fn human_init(&mut self, actor: ActorId, frame: Option<FrameId>) -> bool;
    fn human_game_init(&mut self, actor: ActorId);
    fn program_init(&mut self, actor: ActorId);
    fn human_load_data(&mut self, chunk: &mut ChunkReader<'_>) -> bool;
    fn program_load_source_code(&mut self, chunk: &mut ChunkReader<'_>) -> bool;
    fn human_collision(&mut self, actor: ActorId, info: &EntityCollisionInfo) -> bool;
    fn human_hit(&mut self, actor: ActorId, info: &EntityHitInfo) -> bool;
    fn human_ai(&mut self, actor: ActorId, time: u32);
    fn human_update(&mut self, actor: ActorId, time: u32);
    fn human_death(&mut self, actor: ActorId);
    fn program_process(&mut self, actor: ActorId, time: u32);
    fn call_process(&mut self, actor: ActorId, time: u32);

    // Frame & actor queries
    fn frame_dir(&self, frame: Option<FrameId>) -> Vec3;
    fn frame_pos(&self, frame: Option<FrameId>) -> Vec3;
    fn frame_world_pos(&self, frame: Option<FrameId>) -> Vec3;
    fn frame_world_dir(&self, frame: Option<FrameId>) -> Vec3;
    fn frame_world_dir_xyz(&self, frame: Option<FrameId>) -> Vec3;
    fn frame_is_on(&self, frame: FrameId) -> bool;
    fn find_child_frame(&self, frame: Option<FrameId>, name: &str) -> Option<FrameId>;
    fn frame_hr_bound_box(&self, frame: FrameId) -> BoundBox;
    fn actor_summary(&self, actor: ActorId) -> Option<ActorSummary>;
    fn active_actors(&self) -> Vec<ActorSummary>;
    fn player_actor(&self) -> Option<ActorId>;

    // Entity/Human actions & state queries
    fn is_ready(&self, actor: ActorId) -> bool;
    fn do_breath(&mut self, actor: ActorId);
    fn do_crouched(&mut self, actor: ActorId, crouch: bool);
    fn do_aimed(&mut self, actor: ActorId, aim: bool);
    fn go_front(&mut self, actor: ActorId, run: bool);
    fn turn_turn(&mut self, actor: ActorId);
    fn pose_null_rotate(&mut self, actor: ActorId);
    fn set_can_have_big_weapon(&mut self, actor: ActorId, can: bool);
    fn do_climb_in_car_lr(&mut self, actor: ActorId);
    fn use_actor(&mut self, actor: ActorId, target: ActorId, how: i32, seat: i32);
    fn human_look_to(&mut self, actor: ActorId, target: Vec3, time: u32) -> bool;
    fn set_anim(&mut self, actor: ActorId, anim: &str, simple: bool) -> u32;
    fn do_fucking_box(&mut self, actor: ActorId, frame: Option<FrameId>) -> bool;

    // Events, script & using objects
    fn is_event_id(&self, actor: ActorId, event_id: i32) -> Option<i32>;
    fn set_event(&mut self, actor: ActorId, event_id: i32);
    fn next_command(&mut self, actor: ActorId, label: Option<&str>) -> Option<usize>;
    fn add_using_object(&mut self, actor: ActorId, obj: &EntityUsingObject);
    fn entity_event(&mut self, actor: ActorId, sender: ActorId, event_id: u32, data: Option<f32>);
    fn entity_sniff_blob(&mut self, actor: ActorId, target: ActorId);
    fn entity_invalidate_actor(&mut self, other_entity: ActorId, target: ActorId);

    // AI subsystems
    fn logs_tick(&mut self, actor: ActorId);
    fn vis_logs_tick(&mut self, actor: ActorId);
    fn sound_arena_get_sounds(&mut self, actor: ActorId);
    fn script_tick(&mut self, actor: ActorId, time: u32);
    fn script_switch(&mut self, actor: ActorId);
    fn actions_tick(&mut self, actor: ActorId, time: u32);
    fn talkman_tick(&mut self, actor: ActorId);
    fn talkman_say(&mut self, actor: ActorId, req: &TalkSayRequest);
    fn tick_ghost(&mut self, actor: ActorId, now: u32);
    fn beware_cross_fire(&mut self, actor: ActorId, now: u32);
    fn weapon_choose(&mut self, actor: ActorId);
    fn weapon_get_best_range(&self, actor: ActorId) -> f32;
    fn force_ai(&mut self, actor: ActorId, state: u32, substate: i32, param: f32);
    fn state_switcher(&mut self, actor: ActorId);
    fn spawn_police(&mut self, actor: ActorId, req: &SpawnPoliceRequest);
    fn fight_modes_tick(&mut self, actor: ActorId, enemy: ActorId, inputs: [f32; 4]);
    fn fight_modes_force_mode(&mut self, actor: ActorId, mode: u32, target: Option<ActorId>);
    fn lock_substate(&mut self, actor: ActorId, lock: SubstateLock, lock_state: bool);
    fn unlock_substate(&mut self, actor: ActorId, state: u32);
    fn has_locked_substate(&self, actor: ActorId, state: u32) -> bool;

    // Fight, follow, group, police managers
    fn fight_join_party(&mut self, actor: ActorId, target: ActorId);
    fn fight_leave_party(&mut self, actor: ActorId, target: Option<ActorId>);
    fn fight_get_party(&self, actor: ActorId, target: ActorId) -> Option<FightPartySnapshot>;
    fn fight_invalidate(&mut self, actor: ActorId);
    fn follow_add(&mut self, follower: ActorId, leader: ActorId, pos: Option<Vec3>);
    fn follow_event(&mut self, event: u32, actor: ActorId);
    fn follow_invalidate(&mut self, actor: ActorId);
    fn groups_new_group(&mut self) -> u32;
    fn groups_add_member(&mut self, group_id: u32, entity: ActorId, role: u32);
    fn groups_del_member(&mut self, group_id: u32, entity: ActorId) -> bool;
    fn groups_add_car(&mut self, group_id: u32, car: ActorId, factor: f32);
    fn groups_under_attack(&mut self, group_id: u32, entity: ActorId, attacker: ActorId, dmg: f32);
    fn groups_invalidate_actor(&mut self, actor: ActorId);

    fn police_get_action_by_id(&self, action_id: u32) -> Option<PoliceActionSnapshot>;
    fn police_get_action_by_officer(&self, officer: ActorId) -> Option<PoliceActionSnapshot>;
    fn police_set_action_flags(&mut self, action_id: u32, flags: i32);
    fn police_abandon_car(&mut self, action_id: u32, quiet: bool);
    fn police_restart_action(&mut self, action_id: u32);
    fn police_suspect_moved(&mut self, suspect: ActorId, car: Option<ActorId>, force: bool);
    fn police_escalate_kill(&mut self, suspect: ActorId);
    fn police_escalate_arrest(&mut self, suspect: ActorId);
    fn police_start_arrest(&mut self, suspect: ActorId, officer: ActorId);
    fn police_invalidate_actor(&mut self, actor: ActorId);
    fn shvestky_suspect_wanted(&self, suspect: ActorId) -> bool;

    // Vehicles, doors, railways, detectors, dubbing, boxes, indicators, collisions
    fn car_get_owner(&self, car: ActorId, seat: i32) -> Option<ActorSummary>;
    fn car_get_speed(&self, car: ActorId) -> f32;
    fn car_seat_count(&self, car: ActorId) -> usize;
    fn can_enter_car(&self, actor: ActorId, car: ActorId, seat: i32) -> bool;
    fn car_seat_placement(&self, car: ActorId, seat: i32) -> Option<(Vec3, Vec3)>;
    fn car_set_driver(&mut self, car: ActorId, on: bool);

    fn sledovacka_add_hunt(&mut self, req: &CarHuntRequest);
    fn sledovacka_add_escape(&mut self, req: &CarEscapeRequest);
    fn sledovacka_add_moveto(&mut self, req: &CarMoveToRequest);
    fn sledovacka_status(&self, car: ActorId) -> i32;
    fn sledovacka_remove_car(&mut self, car: ActorId);

    fn door_state(&self, door: ActorId) -> i32;
    fn detector_use(&mut self, detector: ActorId);

    fn railway_is_in_station(&self, rail: ActorId) -> bool;
    fn railway_is_metro(&self, rail: ActorId) -> bool;
    fn railway_lock(&mut self, rail: ActorId);
    fn railway_unlock(&mut self, rail: ActorId);
    fn railway_outer_entry(&self, rail: ActorId, pos: Vec3) -> (Vec3, Vec3);
    fn railway_inner_entry(&self, rail: ActorId, pos: Vec3) -> (Vec3, Vec3);

    fn dabing_get_free_channel(&mut self) -> i32;
    fn dabing_speak(&mut self, channel: i32, actor: ActorId, speech: u32, kind: u32);
    fn dabing_is_speaking(&self, channel: i32) -> bool;
    fn game_add_human_talk(&mut self, actor: ActorId, channel: i32);
    fn game_del_human_talk(&mut self, channel: i32);

    fn box_get_enemy_dest(&self, actor: ActorId, index: i32) -> Option<FrameId>;
    fn box_take_commit(&mut self, dest: FrameId);
    fn box_put_commit(&mut self, carried: FrameId, dest: FrameId);

    fn telephones_count(&self) -> usize;
    fn indicators_add_flags(&mut self, flags: u32);
    fn indicators_set_symbol(&mut self, symbol: i32, alpha: f32);

    // Pathweb / wayfind / collision queries for Process
    fn web_find_node_id(&self, id: u16) -> i32;
    fn web_node_pos(&self, index: usize) -> Option<Vec3>;
    fn web_block_node(&mut self, index: usize);
    fn wayfind_corner_near(&mut self, pos_a: Vec3, pos_b: Vec3, mode: u32) -> bool;
    fn wayfind_shortest(&mut self, from: Vec3, to: Vec3, mode: i32) -> bool;
    fn wayfind_has_optimal_path(&mut self, actor: ActorId, start: Vec3, delay_test: bool) -> bool;
    fn clear_entity_path(&mut self, actor: ActorId);

    fn test_line_static(&self, origin: Vec3, delta: Vec3) -> bool;
    fn find_dynamic_colls_in_line(
        &self,
        origin: Vec3,
        delta: Vec3,
        flags: u32,
    ) -> Vec<DynamicCollOwner>;
    fn test_col_hierarchy(&self, origin: Vec3, delta: Vec3, frame: FrameId) -> bool;
}

/// Core behavioral model of `C_entity` (`jp_ai_entity.h`, `jp_ai_entity.cpp`).
#[derive(Debug, Clone)]
pub struct EntityCore {
    pub actor_id: ActorId,
    pub program_actor_id: Option<ActorId>,
    pub frame_id: Option<FrameId>,
    pub neck_frame: Option<FrameId>,
    pub alive: bool,
    pub human_type: u32,
    pub human_flags: u32,
    pub car: Option<ActorId>,
    pub using_car: Option<ActorId>,
    pub car_action_time: i32,
    pub idle_time: i32,
    pub breath_time: i32,
    pub anim_id: i32,
    pub carried_box: Option<FrameId>,
    pub box_index: i32,

    // C_program state
    pub instructions: Vec<EntityInstruction>,
    pub cur_command: usize,
    pub command_time: u32,
    pub ai_priority: f32,
    pub float_regs: Vec<f32>,
    pub actor_regs: Vec<Option<ActorId>>,
    pub frame_regs: Vec<Option<FrameId>>,
    pub last_loaded_version: u8,

    // C_entity AI & script state
    pub logs: EntityLogs,
    pub character: EntityCharacter,
    pub vis_logs_initialized: bool,
    pub sensors_initialized: bool,
    pub look_pos: Vec3,
    pub walk_target: Vec3,
    pub walk_dir: Vec3,
    pub script_flags: u32,
    pub command_state: i32,
    pub script_walking: i32,
    pub walk_retry_time: u32,
    pub used_railway: Option<ActorId>,
    pub anger_scale: AiModifier,
    pub fear_scale: AiModifier,
    pub ohrozeni_scale: AiModifier,
    pub ai_state: u32,
    pub ai_substate: i32,
    pub ai_state_flags: u32,
    pub faction: u32,
    pub ai_flags: u32,
    pub police_action_id: u32,
    pub ai_state_priority: f32,
    pub ai_state_param: f32,
    pub beware_time: i32,
    pub fight_modes: EntityFightModes,
    pub substate_locks: Vec<SubstateLock>,
    pub locked_state: u32,
    pub locked_substate: i32,
    pub talkman: EntityTalkman,
    pub action_manager: EntityActionManager,
    pub action_flags: u32,
    pub group_id: u32,
    pub has_path: bool,
    pub head_dir: Vec3,
    pub head_pos: Vec3,
    pub weapon_ready: f32,
    pub weapon_check: u32,
    pub weapon_state: i32,
    pub weapon_armed: bool,
    pub burst_duration: i32,
    pub pause_duration_range: i32,
    pub pause_duration: i32,
    pub burst_duration_range: i32,
    pub burst_end_time: u32,
    pub pause_end_time: u32,
    pub using_object: EntityUsingObject,
    pub ghost: EntityGhost,
    pub ghost_colls: Vec<u32>,
    pub flee_from: Option<ActorId>,
    pub fight_target: Option<ActorId>,
    pub party_target: Option<ActorId>,
    pub party_time: u32,
}

impl EntityCore {
    #[must_use]
    pub fn new(actor_id: ActorId) -> Self {
        Self {
            actor_id,
            program_actor_id: None,
            frame_id: None,
            neck_frame: None,
            alive: true,
            human_type: HUMAN_TYPE_CIVILIAN,
            human_flags: 0,
            car: None,
            using_car: None,
            car_action_time: -1,
            idle_time: 0,
            breath_time: 0,
            anim_id: 0,
            carried_box: None,
            box_index: 0,
            instructions: Vec::new(),
            cur_command: 0,
            command_time: 0,
            ai_priority: 0.0,
            float_regs: Vec::new(),
            actor_regs: Vec::new(),
            frame_regs: Vec::new(),
            last_loaded_version: 0,
            logs: EntityLogs::default(),
            character: EntityCharacter::default(),
            vis_logs_initialized: false,
            sensors_initialized: false,
            look_pos: Vec3::ZERO,
            walk_target: Vec3::ZERO,
            walk_dir: Vec3::ZERO,
            script_flags: 0,
            command_state: 0,
            script_walking: 0,
            walk_retry_time: 0,
            used_railway: None,
            anger_scale: AiModifier::new(),
            fear_scale: AiModifier::new(),
            ohrozeni_scale: AiModifier::new(),
            ai_state: ENTITY_STATE_SCRIPT,
            ai_substate: ENTITY_SUB_SCRIPT,
            ai_state_flags: 0,
            faction: ENTITY_FACTION_DEFAULT,
            ai_flags: 0,
            police_action_id: 0,
            ai_state_priority: 0.0,
            ai_state_param: 0.0,
            beware_time: 0,
            fight_modes: EntityFightModes::new(),
            substate_locks: Vec::new(),
            locked_state: ENTITY_STATE_NONE,
            locked_substate: 0,
            talkman: EntityTalkman::default(),
            action_manager: EntityActionManager::default(),
            action_flags: 0,
            group_id: 0,
            has_path: false,
            head_dir: Vec3::new(0.0, 0.0, 1.0),
            head_pos: Vec3::ZERO,
            weapon_ready: 0.0,
            weapon_check: 0,
            weapon_state: 0,
            weapon_armed: false,
            burst_duration: 0,
            pause_duration_range: 0,
            pause_duration: 0,
            burst_duration_range: 0,
            burst_end_time: 0,
            pause_end_time: 0,
            using_object: EntityUsingObject::default(),
            ghost: EntityGhost::default(),
            ghost_colls: Vec::new(),
            flee_from: None,
            fight_target: None,
            party_target: None,
            party_time: 0,
        }
    }

    /// Faithful port of `C_entity::GetProgram()`
    /// (`Game.exe` `0x0051b020`, RVA `0x11b020`, `game/ai/jp_ai_entity.h:1986`).
    #[must_use]
    pub fn get_program(&self) -> &[EntityInstruction] {
        &self.instructions
    }

    /// Mutable accessor companion for `C_entity::GetProgram()`.
    #[must_use]
    pub fn get_program_mut(&mut self) -> &mut Vec<EntityInstruction> {
        &mut self.instructions
    }

    /// Faithful port of `C_entity::Init(I3D_frame *frm)`
    /// (`Game.exe` `0x00507470`, RVA `0x107470`, `game/ai/jp_ai_entity.cpp:852`).
    pub fn init(&mut self, frame: Option<FrameId>, host: &mut impl EntityHost) -> bool {
        self.program_actor_id = Some(self.actor_id);
        self.frame_id = frame;
        host.human_init(self.actor_id, frame)
    }

    /// Faithful port of `C_entity::GameInit()`
    /// (`Game.exe` `0x005074d0`, RVA `0x1074d0`, `game/ai/jp_ai_entity.cpp:868`).
    pub fn game_init(&mut self, host: &mut impl EntityHost) {
        host.human_game_init(self.actor_id);
        self.program_actor_id = Some(self.actor_id);
        host.program_init(self.actor_id);
        self.faction = match self.human_type {
            HUMAN_TYPE_FRIEND => ENTITY_FACTION_FRIEND,
            HUMAN_TYPE_POLICE => ENTITY_FACTION_POLICE,
            HUMAN_TYPE_UNKNOWN_8 => ENTITY_FACTION_3,
            HUMAN_TYPE_MAFIA => ENTITY_FACTION_MAFIOSO,
            HUMAN_TYPE_UNKNOWN_20 => ENTITY_FACTION_5,
            HUMAN_TYPE_CIVILIAN_ARMED => ENTITY_FACTION_ARMED_DRIVER,
            HUMAN_TYPE_CIVILIAN => ENTITY_FACTION_DEFAULT,
            _ => ENTITY_FACTION_DEFAULT,
        };
        self.logs.clear();
        self.vis_logs_initialized = true;
        self.sensors_initialized = true;
        self.character.init();
        self.logs.init();

        self.walk_dir = Vec3::ZERO;
        self.script_flags = ESCRIPTF_STOPPED;
        self.command_state = 0;
        self.script_walking = 0;
        self.walk_retry_time = 0;
        self.walk_target = Vec3::ZERO;
        self.used_railway = None;
        self.ai_state = ENTITY_STATE_SCRIPT;
        self.ai_substate = ENTITY_SUB_SCRIPT;
        self.ai_state_flags = 0;
        self.ai_flags = ENTITYF_NORETURNFROMPANIC;
        self.police_action_id = 0;
        self.ai_state_priority = 0.0;
        self.ai_state_param = 0.0;
        self.has_path = false;
        self.look_pos = host.frame_dir(self.frame_id);
        self.action_manager.clear(true);

        if let Some(param) = host.is_event_id(self.actor_id, EVENT_USE_AB) {
            self.using_object = EntityUsingObject {
                pos: Vec3::new(0.0, 1.0, 0.0),
                radius_sq: 0.7,
                flags: 0,
                frame: self.frame_id,
                actor: Some(self.actor_id),
                item_id: GAMEITEM_SPECIAL_ACTION,
                ammo_loaded: param,
            };
            host.add_using_object(self.actor_id, &self.using_object);
        }
        if host
            .is_event_id(self.actor_id, EVENT_HIT_FROM_PLAYER)
            .is_some()
        {
            self.human_flags |= HUMANF_EVENT_HIT_FROM_PLAYER;
        }
        self.neck_frame = host
            .find_child_frame(self.frame_id, "Neck")
            .or_else(|| host.find_child_frame(self.frame_id, "neck"));
        host.entity_event(self.actor_id, self.actor_id, ENTITY_EVENT_INIT, None);

        self.action_flags = 0;
        self.fight_modes.init();
        self.weapon_ready = 0.0;
        self.weapon_armed = false;
        self.weapon_state = 0;
        self.weapon_check = 0;
        self.burst_duration = 2000;
        self.pause_duration_range = 1000;
        self.pause_duration = 1000;
        self.burst_duration_range = 2000;
        let now = host.game_time();
        self.burst_end_time = host
            .rnd(self.burst_duration_range as u32)
            .wrapping_add(now)
            .wrapping_add(self.burst_duration as u32);
        self.pause_end_time = host
            .rnd(self.pause_duration_range as u32)
            .wrapping_add(self.burst_end_time)
            .wrapping_add(self.pause_duration as u32);
        self.locked_state = ENTITY_STATE_NONE;
        self.locked_substate = 0;
        self.substate_locks.clear();
        self.anger_scale.init();
        self.fear_scale.init();
        self.ohrozeni_scale.init();
        self.talkman.init();
        host.pose_null_rotate(self.actor_id);
        host.set_can_have_big_weapon(self.actor_id, true);
        self.group_id = 0;
        self.party_target = None;
        self.party_time = host.game_time();
        self.ghost.init();
        self.ghost_colls.clear();
        self.beware_time = 0;
        self.flee_from = None;
        self.fight_target = None;
    }

    /// Faithful port of `C_entity::LoadData(C_chunk *chunk)`
    /// (`Game.exe` `0x00507e20`, RVA `0x107e20`, `game/ai/jp_ai_entity.cpp:1050`).
    pub fn load_data(&mut self, chunk: &mut ChunkReader<'_>, host: &mut impl EntityHost) -> bool {
        if !host.human_load_data(chunk) {
            return false;
        }
        let Some(version) = chunk.read_u8() else {
            return false;
        };
        self.last_loaded_version = version;
        host.program_load_source_code(chunk)
    }

    /// Faithful port of `C_entity::Collision(...)`
    /// (`Game.exe` `0x00507ec0`, RVA `0x107ec0`, `game/ai/jp_ai_entity.cpp:1060`).
    pub fn collision(&self, info: &EntityCollisionInfo, host: &mut impl EntityHost) -> bool {
        host.human_collision(self.actor_id, info)
    }

    /// Faithful port of `C_entity::Hit(...)`
    /// (`Game.exe` `0x00507ed0`, RVA `0x107ed0`, `game/ai/jp_ai_entity.cpp:1068`).
    pub fn hit(&mut self, info: &EntityHitInfo, host: &mut impl EntityHost) -> bool {
        self.ghost.reset();
        let _ = host.human_hit(self.actor_id, info);
        let damage = info.damage;
        let Some(act) = info.attacker else {
            return true;
        };
        match act.actor_type {
            ACTOR_PLAYER | ACTOR_ENTITY => {
                if self
                    .logs
                    .get_log(act.id)
                    .is_some_and(|log| log.relation == LOGREL_FRIEND)
                {
                    return true;
                }
                host.entity_event(self.actor_id, act.id, ENTITY_EVENT_ATTACKED, Some(damage));
                if self.faction == ENTITY_FACTION_POLICE {
                    if let Some(action) = host.police_get_action_by_id(self.police_action_id) {
                        if action.suspect == Some(act.id) {
                            host.police_suspect_moved(act.id, None, true);
                            host.police_escalate_kill(act.id);
                            return true;
                        }
                    }
                }
            }
            ACTOR_CAR => {
                if self.car == Some(act.id) {
                    return true;
                }
                let Some(owner) = host.car_get_owner(act.id, 0) else {
                    return true;
                };
                if owner.id == self.actor_id {
                    return true;
                }
                match owner.actor_type {
                    ACTOR_PLAYER => {
                        if self.faction == ENTITY_FACTION_FRIEND {
                            return true;
                        }
                    }
                    ACTOR_ENTITY => {
                        if self.faction == ENTITY_FACTION_FRIEND
                            && owner.faction == Some(ENTITY_FACTION_FRIEND)
                        {
                            return true;
                        }
                        if self.car == Some(act.id) {
                            return true;
                        }
                    }
                    _ => {}
                }
                host.entity_event(self.actor_id, owner.id, ENTITY_EVENT_ATTACKED, Some(damage));
                if self.faction == ENTITY_FACTION_POLICE {
                    if let Some(action) = host.police_get_action_by_id(self.police_action_id) {
                        if action.suspect == Some(owner.id) {
                            host.police_suspect_moved(owner.id, None, true);
                            if info.damage > 27.3 {
                                host.police_escalate_arrest(owner.id);
                                return true;
                            }
                        }
                    }
                }
            }
            // ACTOR_HUMAN, ACTOR_DOG, and all other actor types share the same attacked event.
            _ => {
                host.entity_event(self.actor_id, act.id, ENTITY_EVENT_ATTACKED, Some(damage));
            }
        }
        true
    }

    fn senses_tick(&self, host: &mut impl EntityHost) {
        host.logs_tick(self.actor_id);
        host.vis_logs_tick(self.actor_id);
        host.sound_arena_get_sounds(self.actor_id);
    }

    fn tick_scales(&mut self, time: u32) {
        self.anger_scale.tick(time);
        self.fear_scale.tick(time);
        self.ohrozeni_scale.tick(time);
    }

    fn script_or_actions_tick(&self, time: u32, host: &mut impl EntityHost) {
        if (self.script_flags & ESCRIPTF_JOB_DONE) != 0 {
            host.call_process(self.actor_id, time);
            host.script_tick(self.actor_id, time);
            if (self.script_flags & ESCRIPTF_JOB_RUNNING) != 0 {
                host.actions_tick(self.actor_id, time);
                host.talkman_tick(self.actor_id);
            }
        } else {
            host.actions_tick(self.actor_id, time);
            host.talkman_tick(self.actor_id);
        }
    }

    fn dismiss_police_action(&mut self) {
        self.action_manager.clear(false);
        self.ai_substate = ENTITY_SUB_POLICE_IDLE;
        self.ai_state_flags |= AISTATEF_DISMISSED;
    }

    fn fire_flags(&self) -> u32 {
        if (self.script_flags & ESCRIPTF_NAPRDELIVAUTE) != 0 {
            FIREF_NO_SEAT_SWITCH
        } else {
            0
        }
    }

    fn tick_guard(
        &mut self,
        time: u32,
        fallback: f32,
        flags: u32,
        host: &mut impl EntityHost,
    ) {
        self.senses_tick(host);
        host.weapon_choose(self.actor_id);
        self.script_or_actions_tick(time, host);
        if self.fight_target != self.party_target {
            if let Some(pt) = self.party_target {
                host.fight_leave_party(self.actor_id, Some(pt));
            }
            if let Some(ft) = self.fight_target {
                host.fight_join_party(self.actor_id, ft);
            }
            self.party_target = self.fight_target;
        }
        self.party_time = host.game_time();
        let Some(target) = self.fight_target else {
            return;
        };
        if self.car.is_some() {
            let has_fire = matches!(
                self.action_manager.get_base_job(),
                Some(EntityAction {
                    action_type: AIACTION_FIRE,
                    payload: ActionPayload::Fire { target: t, .. },
                    ..
                }) if *t == target
            );
            if !has_fire {
                let job = self.action_manager.make_action(
                    AIACTION_FIRE,
                    0,
                    ActionPayload::Fire {
                        target,
                        dist: -1.0,
                        flags: self.fire_flags(),
                    },
                );
                self.action_manager.new_job(job);
            }
            return;
        }
        host.fight_modes_force_mode(self.actor_id, 1, Some(target));
        let has_crouch = matches!(
            self.action_manager.get_base_job(),
            Some(EntityAction {
                action_type: AIACTION_CROUCHFIGHT,
                payload: ActionPayload::CrouchFight { target: t, .. },
                ..
            }) if *t == target
        );
        if has_crouch {
            return;
        }
        let range = if self.ai_state_param > 0.0 {
            self.ai_state_param
        } else {
            fallback
        };
        let job = self.action_manager.make_action(
            AIACTION_CROUCHFIGHT,
            0,
            ActionPayload::CrouchFight {
                target,
                range,
                flags,
            },
        );
        self.action_manager.new_job(job);
    }

    fn resolve_police_seat(
        &self,
        act: &mut PoliceActionSnapshot,
        car: ActorId,
        host: &mut impl EntityHost,
    ) -> i32 {
        let mut seat = act.member_index;
        let odd = (seat & 1) != 0;
        let check_seat = (odd && (act.flags & POLICEACT_F_CHECK_ODD_SEAT) != 0)
            || (!odd && (act.flags & POLICEACT_F_CHECK_EVEN_SEAT) != 0);
        if check_seat {
            if odd {
                act.flags &= !POLICEACT_F_CHECK_ODD_SEAT;
            } else {
                act.flags &= !POLICEACT_F_CHECK_EVEN_SEAT;
            }
            let first = seat;
            if !host.can_enter_car(self.actor_id, car, seat) {
                if (seat & 1) != 0 {
                    seat -= 1;
                    act.flags |= POLICEACT_F_ODD_SEAT_DOWN;
                } else {
                    seat += 1;
                    act.flags |= POLICEACT_F_EVEN_SEAT_UP;
                }
                let valid = seat >= 0
                    && (seat as usize) <= host.car_seat_count(car)
                    && host.can_enter_car(self.actor_id, car, seat);
                if !valid {
                    act.flags &= !(POLICEACT_F_ODD_SEAT_DOWN | POLICEACT_F_EVEN_SEAT_UP);
                    seat = first;
                }
            }
            host.police_set_action_flags(act.id, act.flags);
        } else if odd && (act.flags & POLICEACT_F_ODD_SEAT_DOWN) != 0 {
            seat -= 1;
        } else if !odd && (act.flags & POLICEACT_F_EVEN_SEAT_UP) != 0 {
            seat += 1;
        }
        seat
    }

    fn ai_fight_state(&mut self, time: u32, host: &mut impl EntityHost) {
        if host.is_ready(self.actor_id) {
            let now = host.game_time();
            host.beware_cross_fire(self.actor_id, now);
        }
        let Some(target) = self.fight_target else {
            self.senses_tick(host);
            self.script_or_actions_tick(time, host);
            let has_cov = matches!(
                self.action_manager.get_base_job(),
                Some(EntityAction {
                    action_type: AIACTION_HOSTILECOVERAGE,
                    ..
                })
            );
            if !has_cov {
                let job = self.action_manager.make_action(
                    AIACTION_HOSTILECOVERAGE,
                    0,
                    ActionPayload::HostileCoverage { interval: 4000 },
                );
                self.action_manager.new_job(job);
            }
            return;
        };

        match self.ai_substate {
            ENTITY_SUB_FIGHT_DOGFIGHT => {
                self.senses_tick(host);
                host.weapon_choose(self.actor_id);
                self.script_or_actions_tick(time, host);
                if self.fight_target != self.party_target {
                    if let Some(pt) = self.party_target {
                        host.fight_leave_party(self.actor_id, Some(pt));
                    }
                    host.fight_join_party(self.actor_id, target);
                    self.party_target = Some(target);
                }
                self.party_time = host.game_time();
                if self.car.is_some() {
                    let has_fire = matches!(
                        self.action_manager.get_base_job(),
                        Some(EntityAction {
                            action_type: AIACTION_FIRE,
                            payload: ActionPayload::Fire { target: t, .. },
                            ..
                        }) if *t == target
                    );
                    if !has_fire {
                        let job = self.action_manager.make_action(
                            AIACTION_FIRE,
                            0,
                            ActionPayload::Fire {
                                target,
                                dist: -1.0,
                                flags: self.fire_flags(),
                            },
                        );
                        self.action_manager.new_job(job);
                    }
                    return;
                }
                if let Some(log) = self.logs.get_log(target) {
                    let inputs = [
                        log.anger,
                        log.fear,
                        log.ohrozeni,
                        self.character.intelligence,
                    ];
                    host.fight_modes_tick(self.actor_id, log.character, inputs);
                }
            }
            ENTITY_SUB_FIGHT_GUARD => self.tick_guard(time, 6.0, CROUCHFIGHTF_GUARD, host),
            ENTITY_SUB_FIGHT_GUARD_STAND => {
                self.tick_guard(time, 5.0, CROUCHFIGHTF_GUARD | CROUCHFIGHTF_STAND, host);
            }
            ENTITY_SUB_FIGHT_GUARD_NOHOSTILE => {
                self.tick_guard(time, 5.0, CROUCHFIGHTF_GUARD | CROUCHFIGHTF_NOHOSTILE, host);
            }
            ENTITY_SUB_FIGHT_PARTY => self.ai_fight_party_substate(time, target, host),
            _ => {}
        }
    }

    fn ai_fight_party_substate(
        &mut self,
        time: u32,
        target: ActorId,
        host: &mut impl EntityHost,
    ) {
        self.senses_tick(host);
        host.weapon_choose(self.actor_id);
        self.script_or_actions_tick(time, host);
        if self.fight_target != self.party_target {
            match self.party_target {
                None => {
                    host.fight_join_party(self.actor_id, target);
                    self.party_target = Some(target);
                }
                Some(pt) => {
                    if let Some(party) = host.fight_get_party(self.actor_id, pt) {
                        if party.party_type != FIGHTPARTY_IN_CAR {
                            host.fight_leave_party(self.actor_id, Some(pt));
                            host.fight_join_party(self.actor_id, target);
                            self.party_target = Some(target);
                        }
                    }
                }
            }
        }
        self.party_time = host.game_time();
        let Some(party) = host.fight_get_party(self.actor_id, target) else {
            return;
        };
        let Some(party_car) = party.car else {
            return;
        };
        let seat = party.member_index as i32;
        match self.ai_state_param as i32 {
            1 | 4 => {
                let matching = matches!(
                    self.action_manager.get_base_job(),
                    Some(EntityAction {
                        action_type: AIACTION_MOVETOCAR,
                        payload: ActionPayload::MoveToCar { car, seat: s, .. },
                        ..
                    }) if *car == party_car && *s == seat
                );
                if !matching {
                    let job = self.action_manager.make_action(
                        AIACTION_MOVETOCAR,
                        0,
                        ActionPayload::MoveToCar {
                            car: party_car,
                            dist: 100.0,
                            end_dist: 0.3,
                            seat,
                            flags: 1,
                            way_mode: ENTITY_AI_WEBF,
                        },
                    );
                    self.action_manager.new_job(job);
                }
            }
            2 => {
                if let Some(log) = self.logs.get_log(target) {
                    let inputs = [
                        log.anger,
                        log.fear,
                        log.ohrozeni,
                        self.character.intelligence,
                    ];
                    host.fight_modes_tick(self.actor_id, log.character, inputs);
                }
            }
            3 => {
                let matching = matches!(
                    self.action_manager.get_base_job(),
                    Some(EntityAction {
                        action_type: AIACTION_CROUCHFIGHT,
                        payload: ActionPayload::CrouchFight { target: t, .. },
                        ..
                    }) if *t == target
                );
                if !matching {
                    let job = self.action_manager.make_action(
                        AIACTION_CROUCHFIGHT,
                        0,
                        ActionPayload::CrouchFight {
                            target,
                            range: 5.0,
                            flags: CROUCHFIGHTF_GUARD | CROUCHFIGHTF_NOHOSTILE,
                        },
                    );
                    self.action_manager.new_job(job);
                }
            }
            5 => {
                if host.is_ready(self.actor_id)
                    && self.using_car != Some(party_car)
                    && self.car != Some(party_car)
                {
                    host.use_actor(self.actor_id, party_car, HUMAN_USE_IN, seat);
                }
            }
            6 => {
                if !host.is_ready(self.actor_id) {
                    return;
                }
                let Some(my_car) = self.car else {
                    return;
                };
                let is_car = host
                    .actor_summary(my_car)
                    .is_some_and(|s| s.actor_type == ACTOR_CAR);
                if is_car && host.car_get_speed(my_car) < 0.5 {
                    if let Some(pt) = self.party_target {
                        if let Some(log) = self.logs.get_log_mut(pt) {
                            log.provocation += 20.0;
                        }
                    }
                    host.use_actor(self.actor_id, my_car, HUMAN_USE_OUT, 0);
                }
            }
            7 => host.do_breath(self.actor_id),
            8 => {
                let matching = matches!(
                    self.action_manager.get_base_job(),
                    Some(EntityAction {
                        action_type: AIACTION_FIRE,
                        payload: ActionPayload::Fire { target: t, .. },
                        ..
                    }) if *t == target
                );
                if !matching {
                    let job = self.action_manager.make_action(
                        AIACTION_FIRE,
                        0,
                        ActionPayload::Fire {
                            target,
                            dist: -1.0,
                            flags: self.fire_flags(),
                        },
                    );
                    self.action_manager.new_job(job);
                }
            }
            9 => {
                let matching = matches!(
                    self.action_manager.get_base_job(),
                    Some(EntityAction {
                        action_type: AIACTION_CARSTOP,
                        payload: ActionPayload::CarStop { car, pos, .. },
                        ..
                    }) if *car == party_car && (*pos - party.car_place).magnitude2() < 0.1
                );
                if !matching {
                    let job = self.action_manager.make_action(
                        AIACTION_CARSTOP,
                        0,
                        ActionPayload::CarStop {
                            car: party_car,
                            way_mode: ENTITY_AI_WEBF,
                            pos: party.car_place,
                        },
                    );
                    self.action_manager.new_job(job);
                }
            }
            10 => {
                let matching = matches!(
                    self.action_manager.get_base_job(),
                    Some(EntityAction {
                        action_type: AIACTION_CARAIM,
                        payload: ActionPayload::CarAim { car, pos, .. },
                        ..
                    }) if *car == party_car && (*pos - party.car_place).magnitude2() < 0.1
                );
                if !matching {
                    let job = self.action_manager.make_action(
                        AIACTION_CARAIM,
                        0,
                        ActionPayload::CarAim {
                            car: party_car,
                            way_mode: ENTITY_AI_WEBF,
                            pos: party.car_place,
                        },
                    );
                    self.action_manager.new_job(job);
                }
            }
            _ => {}
        }
    }

    /// Returns `true` if the police substate returned early (skipping `StateSwitcher`).
    fn ai_police_state(&mut self, time: u32, host: &mut impl EntityHost) -> bool {
        match self.ai_substate {
            ENTITY_SUB_POLICE_BARRICADE => {
                host.actions_tick(self.actor_id, time);
                host.talkman_tick(self.actor_id);
                true
            }
            ENTITY_SUB_POLICE_IDLE => {
                if self.car.is_none() {
                    host.do_breath(self.actor_id);
                }
                true
            }
            ENTITY_SUB_POLICE_FIGHT => {
                self.senses_tick(host);
                host.weapon_choose(self.actor_id);
                host.actions_tick(self.actor_id, time);
                host.talkman_tick(self.actor_id);
                let Some(act) = host.police_get_action_by_id(self.police_action_id) else {
                    self.dismiss_police_action();
                    return true;
                };
                if let Some(suspect) = act.suspect {
                    if let Some(log) = self.logs.get_log(suspect) {
                        let other_car = host.actor_summary(suspect).and_then(|s| s.car);
                        if (other_car.is_none() && act.on_foot) || other_car == act.suspect_car {
                            let inputs = [
                                log.anger,
                                log.fear,
                                log.ohrozeni,
                                self.character.intelligence,
                            ];
                            host.fight_modes_tick(self.actor_id, log.character, inputs);
                            return true;
                        }
                        let has_normal = matches!(
                            self.action_manager.get_base_job(),
                            Some(EntityAction {
                                action_type: AIACTION_NORMALFIGHT,
                                ..
                            })
                        );
                        if has_normal {
                            return true;
                        }
                        let path_range = if self.weapon_armed { 4.0 } else { 1.5 };
                        let new_job = self.action_manager.make_action(
                            AIACTION_NORMALFIGHT,
                            0,
                            ActionPayload::NormalFight {
                                target: log.character,
                                path_range,
                                way_mode: ENTITY_AI_WEBF,
                            },
                        );
                        let uid = new_job.uid;
                        self.action_manager.new_job(new_job);
                        let cj = self.action_manager.make_action(
                            AIACTION_CARJUMP,
                            uid,
                            ActionPayload::CarJump {
                                flags: CARJUMPF_ASKED,
                            },
                        );
                        self.action_manager.add_modifier(cj);
                        return true;
                    }
                }
                if self.car.is_none() {
                    host.do_breath(self.actor_id);
                }
                true
            }
            ENTITY_SUB_POLICE_FIRE => {
                self.senses_tick(host);
                host.weapon_choose(self.actor_id);
                host.actions_tick(self.actor_id, time);
                host.talkman_tick(self.actor_id);
                if matches!(
                    self.action_manager.get_base_job(),
                    Some(EntityAction {
                        action_type: AIACTION_FIRE,
                        ..
                    })
                ) {
                    return true;
                }
                let Some(act) = host.police_get_action_by_officer(self.actor_id) else {
                    self.dismiss_police_action();
                    return true;
                };
                if let Some(suspect) = act.suspect {
                    let job = self.action_manager.make_action(
                        AIACTION_FIRE,
                        0,
                        ActionPayload::Fire {
                            target: suspect,
                            dist: -1.0,
                            flags: self.fire_flags(),
                        },
                    );
                    self.action_manager.new_job(job);
                }
                true
            }
            ENTITY_SUB_POLICE_GET_OUT => {
                self.senses_tick(host);
                if !host.is_ready(self.actor_id) {
                    return true;
                }
                if self.car.is_none() {
                    let Some(act) = host.police_get_action_by_officer(self.actor_id) else {
                        self.dismiss_police_action();
                        return true;
                    };
                    match act.state {
                        POLICEACT_KILL_CAR | POLICEACT_KILL_FOOT => {
                            self.ai_substate = ENTITY_SUB_POLICE_FIGHT;
                            self.police_action_id = act.id;
                        }
                        POLICEACT_FINE_CAR | POLICEACT_FINE_FOOT => {
                            host.spawn_police(
                                self.actor_id,
                                &SpawnPoliceRequest {
                                    suspect: act.suspect,
                                    substate: ENTITY_SUB_POLICE_ACTION,
                                    action_mode: POLICEACTION_MODE_FINE,
                                    radius: 0.0,
                                    action_id: act.id,
                                },
                            );
                        }
                        POLICEACT_ARREST_CAR | POLICEACT_ARREST_FOOT => {
                            host.spawn_police(
                                self.actor_id,
                                &SpawnPoliceRequest {
                                    suspect: act.suspect,
                                    substate: ENTITY_SUB_POLICE_ACTION,
                                    action_mode: POLICEACTION_MODE_ARREST,
                                    radius: 0.0,
                                    action_id: act.id,
                                },
                            );
                        }
                        POLICEACT_ENDED => {
                            self.ai_substate = ENTITY_SUB_POLICE_RIDE;
                        }
                        _ => {}
                    }
                    return true;
                }
                host.actions_tick(self.actor_id, time);
                host.talkman_tick(self.actor_id);
                if !matches!(
                    self.action_manager.get_base_job(),
                    Some(EntityAction {
                        action_type: AIACTION_UNLINK,
                        ..
                    })
                ) {
                    let job = self.action_manager.make_action(
                        AIACTION_UNLINK,
                        0,
                        ActionPayload::UnLink { param: 0 },
                    );
                    self.action_manager.new_job(job);
                }
                true
            }
            ENTITY_SUB_POLICE_TO_CAR => {
                self.ai_police_to_car(time, host);
                true
            }
            ENTITY_SUB_POLICE_IN_CAR => {
                self.senses_tick(host);
                true
            }
            ENTITY_SUB_POLICE_ACTION => {
                self.senses_tick(host);
                host.actions_tick(self.actor_id, time);
                host.talkman_tick(self.actor_id);
                if self.action_manager.get_base_job().is_none() {
                    host.entity_event(self.actor_id, self.actor_id, ENTITY_EVENT_POLICE_NOCAR, None);
                }
                true
            }
            ENTITY_SUB_POLICE_RIDE => {
                self.ai_police_ride(time, host);
                true
            }
            ENTITY_SUB_POLICE_CALL => {
                self.senses_tick(host);
                if !host.is_ready(self.actor_id) {
                    return true;
                }
                host.do_crouched(self.actor_id, false);
                if let Some(act) = host.police_get_action_by_id(self.police_action_id) {
                    let now = host.game_time();
                    if let Some(suspect) = act.suspect {
                        if let Some(log) = self.logs.get_log(suspect) {
                            if now.wrapping_sub(log.seen_time) < 3000
                                && now.wrapping_sub(act.last_seen) < 3000
                            {
                                match act.state {
                                    POLICEACT_KILL_CAR | POLICEACT_KILL_FOOT => {
                                        host.entity_event(
                                            self.actor_id,
                                            self.actor_id,
                                            ENTITY_EVENT_POLICE_KILL,
                                            None,
                                        );
                                    }
                                    POLICEACT_ARREST_CAR | POLICEACT_ARREST_FOOT => {
                                        host.entity_event(
                                            self.actor_id,
                                            self.actor_id,
                                            ENTITY_EVENT_POLICE_ARREST,
                                            None,
                                        );
                                    }
                                    _ => {}
                                }
                                return true;
                            }
                        }
                    }
                }
                if self.action_manager.get_base_job().is_none() {
                    self.action_manager.clear(false);
                    host.entity_event(self.actor_id, self.actor_id, ENTITY_EVENT_POLICE_LEAVE, None);
                    return true;
                }
                host.actions_tick(self.actor_id, time);
                host.talkman_tick(self.actor_id);
                true
            }
            _ => {
                self.senses_tick(host);
                if (self.script_flags & ESCRIPTF_JOB_DONE) != 0 {
                    host.call_process(self.actor_id, time);
                    if (self.script_flags & ESCRIPTF_JOB_RUNNING) != 0 {
                        host.actions_tick(self.actor_id, time);
                        host.talkman_tick(self.actor_id);
                    }
                } else {
                    host.actions_tick(self.actor_id, time);
                    host.talkman_tick(self.actor_id);
                }
                if self.action_manager.get_job().is_none() {
                    host.entity_event(self.actor_id, self.actor_id, ENTITY_EVENT_POLICE_NOCAR, None);
                }
                false
            }
        }
    }

    fn ai_police_to_car(&mut self, time: u32, host: &mut impl EntityHost) {
        self.senses_tick(host);
        host.do_crouched(self.actor_id, false);
        if !host.is_ready(self.actor_id) {
            return;
        }
        let Some(mut act) = host.police_get_action_by_id(self.police_action_id) else {
            self.dismiss_police_action();
            return;
        };
        if matches!(
            act.state,
            POLICEACT_KILL_FOOT | POLICEACT_ARREST_FOOT | POLICEACT_FINE_FOOT | POLICEACT_ENDED
        ) {
            host.police_abandon_car(act.id, false);
            return;
        }
        if act.car.is_none() {
            host.police_restart_action(act.id);
        }
        if let Some(my_car) = self.car {
            if let Some(act_car) = act.car {
                let owner = host.car_get_owner(act_car, act.member_index);
                if owner.map(|o| o.id) != Some(self.actor_id) && my_car == act_car {
                    host.do_climb_in_car_lr(self.actor_id);
                    return;
                }
            }
            self.ai_substate = if act.state != POLICEACT_KILL_CAR {
                ENTITY_SUB_POLICE_IN_CAR
            } else {
                ENTITY_SUB_POLICE_FIRE
            };
            self.action_manager.clear(false);
            return;
        }
        host.actions_tick(self.actor_id, time);
        host.talkman_tick(self.actor_id);
        if let Some(EntityAction {
            action_type: AIACTION_MOVETOCAR,
            payload: ActionPayload::MoveToCar { flags, .. },
            ..
        }) = self.action_manager.get_base_job()
        {
            if (*flags & MOVETOCARF_GIVE_UP) != 0 {
                host.police_abandon_car(act.id, false);
            }
            return;
        }
        let Some(act_car) = act.car else {
            return;
        };
        let seat = self.resolve_police_seat(&mut act, act_car, host);
        if let Some((at_pos, _at_dir)) = host.car_seat_placement(act_car, seat) {
            let pos = host.frame_world_pos(self.frame_id);
            let dx = pos.x - at_pos.x;
            let dz = pos.z - at_pos.z;
            if dx * dx + dz * dz < 0.5 {
                if host.car_get_speed(act_car) < 0.5 {
                    if let Some(owner) = host.car_get_owner(act_car, seat) {
                        if !matches!(
                            self.action_manager.get_base_job(),
                            Some(EntityAction {
                                action_type: AIACTION_KICKDRIVER,
                                ..
                            })
                        ) {
                            let job = self.action_manager.make_action(
                                AIACTION_KICKDRIVER,
                                0,
                                ActionPayload::KickDriver {
                                    human: owner.id,
                                    dist: 2.0,
                                    door_dist: 0.5,
                                    way_mode: ENTITY_AI_WEBF,
                                },
                            );
                            self.action_manager.new_job(job);
                        }
                    } else {
                        host.use_actor(self.actor_id, act_car, HUMAN_USE_IN, seat);
                    }
                }
                return;
            }
        }
        let new_job = self.action_manager.make_action(
            AIACTION_MOVETOCAR,
            0,
            ActionPayload::MoveToCar {
                car: act_car,
                dist: 100.0,
                end_dist: 0.3,
                seat,
                flags: MOVETOCARF_RUN | MOVETOCARF_TIMED,
                way_mode: ENTITY_AI_WEBF,
            },
        );
        let uid = new_job.uid;
        self.action_manager.new_job(new_job);
        let cj = self.action_manager.make_action(
            AIACTION_CARJUMP,
            uid,
            ActionPayload::CarJump {
                flags: CARJUMPF_ASKED,
            },
        );
        self.action_manager.add_modifier(cj);
    }

    fn ai_police_ride(&mut self, time: u32, host: &mut impl EntityHost) {
        self.senses_tick(host);
        if !host.is_ready(self.actor_id) {
            return;
        }
        host.do_crouched(self.actor_id, false);
        let Some(mut act) = host.police_get_action_by_id(self.police_action_id) else {
            self.action_manager.clear(false);
            host.entity_event(self.actor_id, self.actor_id, ENTITY_EVENT_POLICE_LEAVE, None);
            return;
        };
        let Some(act_car) = act.car else {
            self.action_manager.clear(false);
            host.entity_event(self.actor_id, self.actor_id, ENTITY_EVENT_POLICE_LEAVE, None);
            return;
        };
        if let Some(suspect) = act.suspect {
            if host.shvestky_suspect_wanted(suspect) {
                let now = host.game_time();
                if now.wrapping_sub(act.last_seen) < 400 {
                    if let Some(log) = self.logs.get_log(suspect) {
                        let mut changed = false;
                        if now.wrapping_sub(log.seen_time) < 5000 {
                            act.flags |= POLICEACT_F_RESTART;
                            changed = true;
                        }
                        if now.wrapping_sub(log.heard_time) < 5000 {
                            act.flags |= POLICEACT_F_RESTART;
                            changed = true;
                        }
                        if changed {
                            host.police_set_action_flags(act.id, act.flags);
                        }
                    }
                }
            }
        }
        if let Some(my_car) = self.car {
            let owner = host.car_get_owner(act_car, act.member_index);
            if owner.map(|o| o.id) != Some(self.actor_id) && my_car == act_car {
                host.do_climb_in_car_lr(self.actor_id);
                return;
            }
            if act.state == POLICEACT_ENDED {
                if owner.map(|o| o.id) != Some(self.actor_id) {
                    if host.car_get_speed(act_car) < 0.5 {
                        host.use_actor(self.actor_id, act_car, HUMAN_USE_OUT, 0);
                    }
                    return;
                }
                self.ai_state_flags |= AISTATEF_DISMISSED;
                return;
            }
            if act.state == POLICEACT_KILL_CAR
                && !matches!(
                    self.action_manager.get_base_job(),
                    Some(EntityAction {
                        action_type: AIACTION_FIRE,
                        ..
                    })
                )
            {
                if let Some(suspect) = act.suspect {
                    let job = self.action_manager.make_action(
                        AIACTION_FIRE,
                        0,
                        ActionPayload::Fire {
                            target: suspect,
                            dist: 10.0,
                            flags: self.fire_flags(),
                        },
                    );
                    self.action_manager.new_job(job);
                }
            }
            host.actions_tick(self.actor_id, time);
            host.talkman_tick(self.actor_id);
            return;
        }

        let mut kicking = false;
        let seat = self.resolve_police_seat(&mut act, act_car, host);
        let Some((at_pos, _at_dir)) = host.car_seat_placement(act_car, seat) else {
            host.entity_event(self.actor_id, self.actor_id, ENTITY_EVENT_POLICE_LEAVE, None);
            return;
        };
        if host.car_get_speed(act_car) < 0.5 {
            let mut d = host.frame_world_pos(self.frame_id) - at_pos;
            if d.y > -0.5 && d.y < 0.5 {
                d.y = 0.0;
            }
            if (d.x * d.x + d.y * d.y) + d.z * d.z < 0.5 {
                if let Some(owner) = host.car_get_owner(act_car, seat) {
                    kicking = true;
                    let already_kicking = matches!(
                        self.action_manager.get_base_job(),
                        Some(EntityAction {
                            action_type: AIACTION_KICKDRIVER,
                            payload: ActionPayload::KickDriver { human, .. },
                            ..
                        }) if *human == owner.id
                    );
                    if !already_kicking {
                        let job = self.action_manager.make_action(
                            AIACTION_KICKDRIVER,
                            0,
                            ActionPayload::KickDriver {
                                human: owner.id,
                                dist: 2.0,
                                door_dist: 0.5,
                                way_mode: ENTITY_AI_WEBF,
                            },
                        );
                        self.action_manager.new_job(job);
                    }
                } else {
                    host.use_actor(self.actor_id, act_car, HUMAN_USE_IN, seat);
                    return;
                }
            }
        }
        let base_move = match self.action_manager.get_base_job() {
            Some(EntityAction {
                action_type: AIACTION_MOVETOCAR,
                payload:
                    ActionPayload::MoveToCar {
                        car,
                        seat: job_seat,
                        flags,
                        ..
                    },
                ..
            }) => Some((*car, *job_seat, *flags)),
            _ => None,
        };
        let is_kick_base = matches!(
            self.action_manager.get_base_job(),
            Some(EntityAction {
                action_type: AIACTION_KICKDRIVER,
                ..
            })
        );
        if let Some((job_car, job_seat, job_flags)) = base_move {
            if job_seat == seat && job_car == act_car {
                if (job_flags & MOVETOCARF_GIVE_UP) != 0 {
                    host.police_abandon_car(act.id, false);
                    return;
                }
            } else {
                let job = self.action_manager.make_action(
                    AIACTION_MOVETOCAR,
                    0,
                    ActionPayload::MoveToCar {
                        car: act_car,
                        dist: 250.0,
                        end_dist: 0.3,
                        seat,
                        flags: MOVETOCARF_TIMED,
                        way_mode: ENTITY_AI_WEBF,
                    },
                );
                self.action_manager.new_job(job);
            }
        } else if !(is_kick_base && kicking) {
            let job = self.action_manager.make_action(
                AIACTION_MOVETOCAR,
                0,
                ActionPayload::MoveToCar {
                    car: act_car,
                    dist: 250.0,
                    end_dist: 0.3,
                    seat,
                    flags: MOVETOCARF_TIMED,
                    way_mode: ENTITY_AI_WEBF,
                },
            );
            self.action_manager.new_job(job);
        }
        host.actions_tick(self.actor_id, time);
        host.talkman_tick(self.actor_id);
    }

    /// Faithful port of `C_entity::AI(uint time)`
    /// (`Game.exe` `0x00508150`, RVA `0x108150`, `game/ai/jp_ai_entity.cpp:1217`).
    pub fn ai(&mut self, time: u32, host: &mut impl EntityHost) {
        if !self.alive {
            return;
        }
        self.head_dir = self
            .neck_frame
            .map_or(Vec3::new(0.0, 0.0, 1.0), |n| host.frame_world_dir_xyz(Some(n)));
        self.head_pos = self.neck_frame.map_or_else(
            || host.frame_world_pos(self.frame_id),
            |n| host.frame_world_pos(Some(n)),
        );
        if self.ai_state >= ENTITY_STATE_STOPPED {
            host.do_breath(self.actor_id);
        }
        if self.ai_state >= ENTITY_STATE_BLOCKED {
            return;
        }
        host.human_ai(self.actor_id, time);
        self.talkman.new_frame();
        let now = host.game_time();
        host.tick_ghost(self.actor_id, now);
        self.tick_scales(time);

        let ai_state = self.ai_state;
        match ai_state {
            ENTITY_STATE_SCRIPT => match self.ai_substate {
                0 => {
                    self.senses_tick(host);
                    host.call_process(self.actor_id, time);
                    host.script_tick(self.actor_id, time);
                    host.script_switch(self.actor_id);
                }
                1 => {
                    self.senses_tick(host);
                    self.script_or_actions_tick(time, host);
                    host.script_switch(self.actor_id);
                }
                ENTITY_SUB_SLEEP => {
                    host.call_process(self.actor_id, time);
                    return;
                }
                _ => {}
            },
            ENTITY_STATE_FIGHT => self.ai_fight_state(time, host),
            ENTITY_STATE_PANIC => {
                self.senses_tick(host);
                if (self.script_flags & ESCRIPTF_JOB_DONE) != 0 {
                    host.call_process(self.actor_id, time);
                    host.script_tick(self.actor_id, time);
                    if (self.script_flags & ESCRIPTF_JOB_RUNNING) != 0 {
                        host.actions_tick(self.actor_id, time);
                        host.talkman_tick(self.actor_id);
                    }
                } else {
                    host.actions_tick(self.actor_id, time);
                }
                match self.ai_substate {
                    ENTITY_SUB_PANIC_RUNAWAY => {
                        host.talkman_say(
                            self.actor_id,
                            &TalkSayRequest {
                                speech_type: 10,
                                delay: 10000,
                                delay_range: 5000,
                                first_delay: 4000,
                                first_delay_range: 0,
                                probability: 75,
                                flags: 0,
                            },
                        );
                        if let Some(flee) = self.flee_from {
                            let matching = matches!(
                                self.action_manager.get_base_job(),
                                Some(EntityAction {
                                    action_type: AIACTION_RUNAWAYDIST,
                                    payload: ActionPayload::RunawayDist { actor, .. },
                                    ..
                                }) if *actor == flee
                            );
                            if !matching {
                                let job = self.action_manager.make_action(
                                    AIACTION_RUNAWAYDIST,
                                    0,
                                    ActionPayload::RunawayDist {
                                        actor: flee,
                                        dist: self.ai_state_param,
                                        last_shock: 0,
                                        look_wait: 3000,
                                        way_mode: ENTITY_AI_WEBF,
                                    },
                                );
                                self.action_manager.new_job(job);
                            }
                        }
                    }
                    ENTITY_SUB_PANIC_FREEZE => {
                        host.talkman_say(
                            self.actor_id,
                            &TalkSayRequest {
                                speech_type: 11,
                                delay: 5000,
                                delay_range: 5000,
                                first_delay: 1000,
                                first_delay_range: 0,
                                probability: 60,
                                flags: 0,
                            },
                        );
                        if self.flee_from.is_some()
                            && !matches!(
                                self.action_manager.get_base_job(),
                                Some(EntityAction {
                                    action_type: AIACTION_FREEZE,
                                    ..
                                })
                            )
                        {
                            let freeze_time = host.rnd(15000) + 20000;
                            let stage = host.rnd(3);
                            let job = self.action_manager.make_action(
                                AIACTION_FREEZE,
                                0,
                                ActionPayload::Freeze {
                                    time: freeze_time,
                                    stage,
                                },
                            );
                            self.action_manager.new_job(job);
                        }
                    }
                    _ => {}
                }
                host.talkman_tick(self.actor_id);
            }
            ENTITY_STATE_HOSTILE => {
                self.senses_tick(host);
                self.script_or_actions_tick(time, host);
                match self.ai_substate {
                    ENTITY_SUB_HOSTILE_SEARCH => {
                        if !matches!(
                            self.action_manager.get_base_job(),
                            Some(EntityAction {
                                action_type: AIACTION_SEARCH,
                                ..
                            })
                        ) {
                            let range = if self.ai_state_param > 0.0 {
                                self.ai_state_param
                            } else {
                                100.0
                            };
                            let job = self.action_manager.make_action(
                                AIACTION_SEARCH,
                                0,
                                ActionPayload::Search {
                                    range,
                                    way_mode: ENTITY_AI_WEBF,
                                },
                            );
                            self.action_manager.new_job(job);
                        }
                    }
                    ENTITY_SUB_HOSTILE_HOSTILE
                        if !matches!(
                            self.action_manager.get_base_job(),
                            Some(EntityAction {
                                action_type: AIACTION_HOSTILECOVERAGE,
                                ..
                            })
                        ) =>
                    {
                        let job = self.action_manager.make_action(
                            AIACTION_HOSTILECOVERAGE,
                            0,
                            ActionPayload::HostileCoverage { interval: 4000 },
                        );
                        self.action_manager.new_job(job);
                    }
                    _ => {}
                }
            }
            ENTITY_STATE_POLICE if self.ai_police_state(time, host) => {
                return;
            }
            _ => {}
        }
        host.state_switcher(self.actor_id);
    }

    /// Faithful port of `C_entity::Update(uint time)`
    /// (`Game.exe` `0x0051b2f0`, RVA `0x11b2f0`, `game/ai/jp_ai_entity.cpp:7972`).
    pub fn update(&mut self, time: u32, host: &mut impl EntityHost) {
        if self.party_time < host.game_time() {
            if let Some(pt) = self.party_target {
                let leave = match host.fight_get_party(self.actor_id, pt) {
                    None => true,
                    Some(party) => party.party_type != FIGHTPARTY_IN_CAR,
                };
                if leave {
                    host.fight_leave_party(self.actor_id, None);
                }
                if self.ai_state != ENTITY_STATE_FIGHT {
                    self.party_target = None;
                }
            }
        }
        host.human_update(self.actor_id, time);
        if let Some(frame) = self.frame_id {
            if self.ai_state >= ENTITY_STATE_BLOCKED || host.frame_is_on(frame) {
                return;
            }
        }
        for other in host.active_actors() {
            if other.actor_type == ACTOR_ENTITY {
                host.entity_invalidate_actor(other.id, self.actor_id);
            }
        }
        if self.frame_id.is_none() {
            host.police_invalidate_actor(self.actor_id);
            host.groups_invalidate_actor(self.actor_id);
            host.follow_invalidate(self.actor_id);
            host.fight_invalidate(self.actor_id);
        }
    }

    /// Faithful port of `C_entity::Death()`
    /// (`Game.exe` `0x0051b3f0`, RVA `0x11b3f0`, `game/ai/jp_ai_entity.cpp:8004`).
    pub fn death(&mut self, host: &mut impl EntityHost) {
        if host.is_event_id(self.actor_id, EVENT_DEATH).is_some() {
            host.set_event(self.actor_id, EVENT_DEATH);
            self.process(1, host);
            host.call_process(self.actor_id, 1);
        }
        self.action_manager.clear(false);
        host.human_death(self.actor_id);
        self.ai_state_flags |= AISTATEF_DISMISSED;
        host.follow_event(2, self.actor_id);
        host.fight_leave_party(self.actor_id, None);
    }

    fn advance_command(&mut self, label: Option<&str>, host: &mut impl EntityHost) {
        if let Some(next) = host.next_command(self.actor_id, label) {
            self.cur_command = next;
        } else {
            self.cur_command = self.cur_command.saturating_add(1);
        }
    }

    fn finish_or_wait_job(&mut self, host: &mut impl EntityHost) {
        if (self.script_flags & ESCRIPTF_JOB_DONE) != 0 {
            if (self.script_flags & ESCRIPTF_JOB_DONE2) == 0 {
                return;
            }
            self.script_flags &= !(ESCRIPTF_JOB_DONE2 | ESCRIPTF_JOB_RUNNING);
            self.command_state = 0;
            self.advance_command(None, host);
            return;
        }
        self.command_state = 0;
        self.advance_command(None, host);
    }

    fn get_actor_reg(&self, reg: i32) -> Option<ActorId> {
        if reg < 0 {
            return None;
        }
        self.actor_regs.get(reg as usize).copied().flatten()
    }

    fn get_actor_reg_u32(&self, reg: u32) -> Option<ActorId> {
        self.actor_regs.get(reg as usize).copied().flatten()
    }

    fn get_frame_reg(&self, reg: i32) -> Option<FrameId> {
        if reg < 0 {
            return None;
        }
        self.frame_regs.get(reg as usize).copied().flatten()
    }

    fn get_frame_reg_u32(&self, reg: u32) -> Option<FrameId> {
        self.frame_regs.get(reg as usize).copied().flatten()
    }

    fn set_float_reg(&mut self, reg: usize, value: f32) {
        if let Some(slot) = self.float_regs.get_mut(reg) {
            *slot = value;
        }
    }

    fn process_enter_door(&mut self, door_reg: i32, close_after: i32, host: &mut impl EntityHost) {
        if (self.script_flags & ESCRIPTF_ENTER_DOOR) != 0 {
            let Some(door_id) = self.get_actor_reg(door_reg) else {
                return;
            };
            let door_frame = host.actor_summary(door_id).and_then(|s| s.frame);
            match self.command_state {
                0 => {
                    let pos_a = host.frame_world_pos(self.frame_id);
                    let pos_b = host.frame_world_pos(door_frame);
                    let mut d = pos_b - pos_a;
                    d.y = 0.0;
                    if d.magnitude() < 1.0 {
                        if self.has_path {
                            host.clear_entity_path(self.actor_id);
                            self.has_path = false;
                        }
                        if host.door_state(door_id) == DOOR_STATE_CLOSED {
                            host.use_actor(self.actor_id, door_id, 0, 0);
                            return;
                        }
                        self.script_walking = 0;
                        self.script_flags &= !ESCRIPTF_STOPPED;
                        self.script_flags |= ESCRIPTF_JOB;
                        self.look_pos = pos_b;
                        self.command_state = 1;
                    }
                }
                1 => {
                    if (self.script_flags & ESCRIPTF_STOPPED) == 0 {
                        return;
                    }
                    if host.door_state(door_id) != DOOR_STATE_OPEN {
                        return;
                    }
                    let pos_a = host.frame_world_pos(self.frame_id);
                    let mut pos_b = host.frame_world_pos(door_frame);
                    let mut d = pos_b - pos_a;
                    d.y = 0.0;
                    d.normalize();
                    pos_b += d;
                    if self.has_path {
                        host.clear_entity_path(self.actor_id);
                        self.has_path = false;
                    }
                    host.wayfind_shortest(pos_a, pos_b, ENTITY_SCRIPT_WEBF as i32);
                    if host.wayfind_has_optimal_path(self.actor_id, pos_a, false) {
                        self.has_path = true;
                        self.command_state = if close_after == 0 { 4 } else { 2 };
                        self.script_flags &= !ESCRIPTF_STOPPED;
                        self.script_walking = 1;
                        return;
                    }
                    self.script_flags |= ESCRIPTF_STOPPED;
                    self.advance_command(None, host);
                }
                2 => {
                    if (self.script_flags & ESCRIPTF_STOPPED) == 0 {
                        return;
                    }
                    self.script_flags &= !ESCRIPTF_STOPPED;
                    self.script_flags |= ESCRIPTF_JOB;
                    self.look_pos = host.frame_world_pos(door_frame);
                    self.command_state = 3;
                }
                3 => {
                    if (self.script_flags & ESCRIPTF_STOPPED) == 0 {
                        return;
                    }
                    host.use_actor(self.actor_id, door_id, 0, 0);
                    self.command_state = 4;
                }
                4 => {
                    if (self.script_flags & ESCRIPTF_STOPPED) == 0 {
                        return;
                    }
                    self.script_flags &= !ESCRIPTF_ENTER_DOOR;
                    self.advance_command(None, host);
                }
                _ => {}
            }
            return;
        }
        if let Some(door_id) = self.get_actor_reg(door_reg) {
            if let Some(summary) = host.actor_summary(door_id) {
                if summary.actor_type == ACTOR_DOOR {
                    let pos_a = host.frame_world_pos(self.frame_id);
                    let pos_b = host.frame_world_pos(summary.frame);
                    host.wayfind_shortest(pos_a, pos_b, ENTITY_SCRIPT_WEBF as i32);
                    if self.has_path {
                        host.clear_entity_path(self.actor_id);
                        self.has_path = false;
                    }
                    if host.wayfind_has_optimal_path(self.actor_id, pos_a, false) {
                        self.has_path = true;
                        self.command_state = 0;
                        self.script_flags |= ESCRIPTF_ENTER_DOOR;
                        self.script_flags &= !ESCRIPTF_STOPPED;
                        self.script_walking = 1;
                        return;
                    }
                }
            }
        }
        self.advance_command(None, host);
    }

    /// Returns `true` if `CMD_ENTITY_USE_RAILWAY` took its early return (skipping `command_time += time`).
    fn process_use_railway(&mut self, range_sq: f32, host: &mut impl EntityHost) -> bool {
        if (self.script_flags & ESCRIPTF_RAILWAY) != 0 {
            match self.command_state {
                0 => {
                    let d = host.frame_world_pos(self.frame_id) - self.walk_target;
                    if (self.script_flags & ESCRIPTF_STOPPED) != 0 || d.magnitude2() < 0.25 {
                        if self.has_path {
                            host.clear_entity_path(self.actor_id);
                            self.has_path = false;
                            self.script_flags |= ESCRIPTF_STOPPED;
                            self.script_flags &= !ESCRIPTF_JOB;
                            self.script_walking = 0;
                        }
                        if let Some(rail) = self.used_railway {
                            host.use_actor(self.actor_id, rail, HUMAN_USE_IN, 0);
                        }
                        self.command_state = 1;
                    }
                }
                1 => {
                    if host.is_ready(self.actor_id) {
                        if let Some(rail) = self.used_railway {
                            host.railway_unlock(rail);
                        }
                        self.walk_target = host.frame_pos(self.frame_id);
                        self.command_state = 2;
                    }
                }
                2 => {
                    if let Some(rail) = self.used_railway {
                        let _is_metro = host.railway_is_metro(rail);
                    }
                    let d = self.walk_target - host.frame_pos(self.frame_id);
                    let mut sq = d.magnitude2();
                    host.go_front(self.actor_id, false);
                    // Both metro and tram branches subtract 1.0f in the original VC6 code.
                    sq -= 1.0;
                    if sq > 0.0 {
                        host.do_breath(self.actor_id);
                        self.command_state = 3;
                    }
                }
                3 => {
                    host.turn_turn(self.actor_id);
                    self.command_state = 4;
                }
                4 => {
                    if host.is_ready(self.actor_id) {
                        self.command_state = 5;
                    }
                }
                5 => {
                    self.used_railway = None;
                    host.do_breath(self.actor_id);
                    self.command_state = 0;
                    self.script_flags &= !ESCRIPTF_RAILWAY;
                    self.advance_command(None, host);
                }
                _ => {}
            }
            return false;
        }
        let my_pos = host.frame_world_pos(self.frame_id);
        for actor in host.active_actors() {
            if actor.actor_type != ACTOR_RAILWAY || !host.railway_is_in_station(actor.id) {
                continue;
            }
            let d = host.frame_world_pos(actor.frame) - my_pos;
            if d.x * d.x + d.y * d.y + d.z * d.z < range_sq {
                let (entry, _dir) = host.railway_outer_entry(actor.id, my_pos);
                host.railway_lock(actor.id);
                self.script_walking = 1;
                self.used_railway = Some(actor.id);
                self.command_state = 0;
                self.walk_target = entry;
                if self.has_path {
                    host.clear_entity_path(self.actor_id);
                    self.has_path = false;
                }
                host.wayfind_shortest(my_pos, entry, -13);
                self.has_path = host.wayfind_has_optimal_path(self.actor_id, my_pos, true);
                self.script_flags &= !ESCRIPTF_STOPPED;
                self.script_flags |= ESCRIPTF_RAILWAY;
                return true;
            }
        }
        false
    }

    fn process_watch(
        &mut self,
        req: WatchRequest,
        host: &mut impl EntityHost,
    ) {
        let mut seen = 0.0_f32;
        let mut target_human = false;
        let mut mask = 0_u32;
        let mut f = 0.0_f32;

        if (req.result_reg as usize) < self.float_regs.len() {
            if let (Some(w_id), Some(t_id)) = (
                self.get_actor_reg_u32(req.watcher_reg),
                self.get_actor_reg_u32(req.target_reg),
            ) {
                if let (Some(w_sum), Some(t_sum)) =
                    (host.actor_summary(w_id), host.actor_summary(t_id))
                {
                    if t_sum.actor_type == ACTOR_PLAYER || t_sum.actor_type == ACTOR_ENTITY {
                        target_human = true;
                    }
                    let neck = host.find_child_frame(w_sum.frame, "Neck");
                    let eye = host.frame_world_pos(neck);
                    let dir = host.frame_world_dir(neck);
                    // Initial neck direction preserved for human hierarchy test (VC6 0x522a55).
                    let init_dir = dir;

                    if !target_human {
                        if let Some(t_frame) = t_sum.frame {
                            let bvol = host.frame_hr_bound_box(t_frame);
                            let center = (bvol.max + bvol.min) * 0.5;
                            let mut to = center - eye;
                            f = to.magnitude();
                            if f > req.range {
                                seen = 0.0;
                            } else {
                                to /= f + 0.0001;
                                seen = dot_product(dir, to);
                                let ray = center - eye;
                                if host.test_line_static(eye, ray) {
                                    seen = 0.0;
                                } else {
                                    let colls = host.find_dynamic_colls_in_line(
                                        eye,
                                        dir,
                                        WATCH_COLL_FLAGS,
                                    );
                                    if !colls.is_empty() {
                                        // Seeded to 1 matching VC6 slot reuse at 0x522bf9.
                                        let mut object_hit = true;
                                        for c in colls {
                                            if w_sum.car != Some(c.actor) {
                                                if matches!(
                                                    c.actor_type,
                                                    ACTOR_DOOR | ACTOR_RAILWAY | ACTOR_CAR
                                                ) {
                                                    object_hit = c.frame.is_some_and(|fr| {
                                                        host.test_col_hierarchy(eye, ray, fr)
                                                    });
                                                }
                                                if object_hit {
                                                    seen = 0.0;
                                                    break;
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    } else {
                        seen = 1.0;
                        let mut part_hit = false;
                        mask = 0;
                        let mut to =
                            host.frame_world_pos(t_sum.frame) - host.frame_world_pos(w_sum.frame);
                        f = to.magnitude();
                        if f > req.range {
                            seen = 0.0;
                        } else {
                            to /= f + 0.0001;
                            f = dot_product(dir, to);
                            for (i, bone_name) in VIS_BONE_NAMES.iter().enumerate() {
                                let Some(part) = host.find_child_frame(t_sum.frame, bone_name)
                                else {
                                    continue;
                                };
                                let part_ray = host.frame_world_pos(Some(part)) - eye;
                                if host.test_line_static(eye, part_ray) {
                                    continue;
                                }
                                let mut blocked = false;
                                let colls = host.find_dynamic_colls_in_line(
                                    eye,
                                    part_ray,
                                    WATCH_COLL_FLAGS,
                                );
                                for c in colls {
                                    if w_sum.car != Some(c.actor) && t_sum.car != Some(c.actor) {
                                        if matches!(
                                            c.actor_type,
                                            ACTOR_DOOR | ACTOR_RAILWAY | ACTOR_CAR
                                        ) {
                                            part_hit = c.frame.is_some_and(|fr| {
                                                host.test_col_hierarchy(eye, init_dir - eye, fr)
                                            });
                                        }
                                        if part_hit {
                                            blocked = true;
                                            break;
                                        }
                                    }
                                }
                                if !blocked {
                                    mask |= 1 << i;
                                }
                            }
                        }
                    }
                }
            }
        }

        if target_human {
            for (k, &weight) in BODY_WEIGHTS.iter().enumerate() {
                if (mask & (1 << k)) != 0 {
                    seen += weight;
                }
            }
            seen *= f;
        }
        self.set_float_reg(
            req.result_reg as usize,
            if seen >= req.threshold { 1.0 } else { 0.0 },
        );
        self.advance_command(None, host);
    }

    fn process_basic_script_cmd(
        &mut self,
        instr: &EntityInstruction,
        time: u32,
        host: &mut impl EntityHost,
    ) -> bool {
        match (instr.command, &instr.params) {
            (CMD_ENTITY_MOVE, EntityCommandParams::EntityMove { node, run }) => {
                if self.command_state != 1 {
                    if (self.float_regs.len() as i32) <= node.reg {
                        self.advance_command(None, host);
                        return true;
                    }
                    let id = if node.reg < 0 {
                        node.value as i32
                    } else {
                        self.float_regs[node.reg as usize] as i32
                    };
                    if id == -1 {
                        self.advance_command(None, host);
                        return true;
                    }
                    let idx = host.web_find_node_id(id as u16);
                    if idx == -1 {
                        self.advance_command(None, host);
                        return true;
                    }
                    let Some(pos) = host.web_node_pos(idx as usize) else {
                        self.advance_command(None, host);
                        return true;
                    };
                    let _my_pos = host.frame_world_pos(self.frame_id);
                    let run_flag = u32::from(*run);
                    host.do_crouched(self.actor_id, false);
                    host.do_aimed(self.actor_id, false);
                    let job = self.action_manager.make_action(
                        AIACTION_MOVE,
                        0,
                        ActionPayload::Move {
                            pos,
                            mode: 0,
                            way_mode: ENTITY_SCRIPT_WEBF,
                            flags: run_flag,
                            dist: 0.0,
                        },
                    );
                    self.action_manager.add_job(job);
                    host.force_ai(self.actor_id, ENTITY_STATE_SCRIPT, 1, 0.0);
                    self.command_state = 1;
                    self.script_flags |= ESCRIPTF_JOB_RUNNING;
                }
                self.finish_or_wait_job(host);
            }
            (
                CMD_ENTITY_PLAYANIM,
                EntityCommandParams::PlayAnim {
                    anim,
                    result_reg,
                    simple,
                },
            ) => {
                let (result_reg, simple) = (*result_reg, *simple);
                self.idle_time = -1;
                self.breath_time = -1;
                let anim_len = host.set_anim(self.actor_id, anim, simple);
                if result_reg >= 0 && (result_reg as usize) < self.float_regs.len() {
                    self.float_regs[result_reg as usize] = anim_len as f32;
                }
                self.script_flags |= ESCRIPTF_ANIM;
                self.advance_command(None, host);
            }
            (CMD_ENTITY_STOPANIM, _) => {
                self.anim_id = 0;
                host.do_breath(self.actor_id);
                self.script_flags &= !ESCRIPTF_ANIM;
                self.advance_command(None, host);
            }
            (CMD_ENTITY_LOOKTO, EntityCommandParams::LookTo { pos }) => {
                self.look_pos = *pos;
                self.script_flags &= !ESCRIPTF_STOPPED;
                self.script_flags |= ESCRIPTF_JOB;
                self.advance_command(None, host);
            }
            (CMD_ENTITY_LOOK, EntityCommandParams::ActorReg(reg)) => {
                if let Some(act_id) = self.get_actor_reg(*reg) {
                    if let Some(summary) = host.actor_summary(act_id) {
                        if summary.frame.is_some() {
                            let mut pos = host.frame_world_pos(summary.frame);
                            let t = summary.actor_type;
                            if t >= ACTOR_PLAYER && (t <= ACTOR_HUMAN || t == ACTOR_ENTITY) {
                                pos += Vec3::new(0.0, 1.5, 0.0);
                            }
                            self.look_pos = pos;
                            self.script_flags &= !ESCRIPTF_STOPPED;
                            self.script_flags |= ESCRIPTF_JOB;
                        }
                    }
                }
                self.advance_command(None, host);
            }
            (CMD_ENTITY_WAIT, _) => {
                if (self.script_flags & ESCRIPTF_TALKING) != 0 {
                    if !host.dabing_is_speaking(self.command_state) {
                        self.script_flags &= !ESCRIPTF_TALKING;
                        host.game_del_human_talk(self.command_state);
                        if (self.script_flags & ESCRIPTF_STOPPED) != 0 {
                            self.command_state = 0;
                            self.advance_command(None, host);
                        }
                    }
                } else if (self.script_flags & ESCRIPTF_STOPPED) != 0 {
                    self.advance_command(None, host);
                }
            }
            (CMD_ENTITY_TALK, EntityCommandParams::Talk { reg, speech, kind }) => {
                let (reg, speech, kind) = (*reg, *speech, *kind);
                if reg == -1 {
                    let ch = host.dabing_get_free_channel();
                    self.command_state = ch;
                    host.dabing_speak(ch, self.actor_id, speech, kind);
                    self.script_flags |= ESCRIPTF_TALKING;
                    host.game_add_human_talk(self.actor_id, ch);
                }
                if let Some(act_id) = self.get_actor_reg(reg) {
                    if let Some(summary) = host.actor_summary(act_id) {
                        let t = summary.actor_type;
                        if t >= ACTOR_PLAYER && (t <= ACTOR_HUMAN || t == ACTOR_ENTITY) {
                            let ch = host.dabing_get_free_channel();
                            self.command_state = ch;
                            host.dabing_speak(ch, act_id, speech, kind);
                            self.script_flags |= ESCRIPTF_TALKING;
                            host.game_add_human_talk(act_id, ch);
                        }
                    }
                }
                self.advance_command(None, host);
            }
            (CMD_ENTITY_STOP, _) => {
                self.script_walking = 0;
                self.script_flags &= !(ESCRIPTF_ANIM | ESCRIPTF_RUN | ESCRIPTF_JOB);
                self.script_flags |= ESCRIPTF_STOPPED;
                self.advance_command(None, host);
            }
            (CMD_ENTITY_FINDCORNER, EntityCommandParams::ActorReg(reg)) => {
                let pos_a = host.frame_world_pos(self.frame_id);
                let mut pos_b = pos_a;
                if let Some(act_id) = self.get_actor_reg(*reg) {
                    if let Some(sum) = host.actor_summary(act_id) {
                        pos_b = host.frame_world_pos(sum.frame);
                    }
                }
                if host.wayfind_corner_near(pos_a, pos_b, ENTITY_SCRIPT_WEBF) {
                    self.script_walking = 1;
                    if self.has_path {
                        host.clear_entity_path(self.actor_id);
                        self.has_path = false;
                    }
                    let start = host.frame_pos(self.frame_id);
                    self.has_path = host.wayfind_has_optimal_path(self.actor_id, start, false);
                    self.script_flags &= !ESCRIPTF_STOPPED;
                }
                self.advance_command(None, host);
            }
            (CMD_ENTITY_TURNBACK, EntityCommandParams::UintValue(reg)) => {
                if let Some(act) = self.get_actor_reg_u32(*reg) {
                    if let Some(sum) = host.actor_summary(act) {
                        let my_pos = host.frame_world_pos(self.frame_id);
                        let delta = host.frame_world_pos(sum.frame) - my_pos;
                        let behind = my_pos - delta;
                        if host.human_look_to(self.actor_id, behind, time) {
                            return true;
                        }
                    }
                }
                host.do_breath(self.actor_id);
                self.advance_command(None, host);
            }
            _ => return false,
        }
        true
    }

    fn process_vehicle_cmd(
        &mut self,
        instr: &EntityInstruction,
        host: &mut impl EntityHost,
    ) -> bool {
        match (instr.command, &instr.params) {
            (CMD_ENTITY_USECAR, EntityCommandParams::UseCar { reg, seat }) => {
                let (reg, seat) = (*reg, *seat);
                if reg >= 0 && (reg as usize) < self.actor_regs.len() {
                    if self.car.is_none() && self.using_car.is_none() {
                        if let Some(car_id) = self.get_actor_reg(reg) {
                            if let Some(car_sum) = host.actor_summary(car_id) {
                                if car_sum.actor_type == ACTOR_CAR {
                                    if host.car_get_owner(car_id, seat).is_none() {
                                        if host.car_get_speed(car_id) <= 0.1 {
                                            let delta = host.frame_world_pos(self.frame_id)
                                                - host.frame_world_pos(car_sum.frame);
                                            // Exact X, Z, Y sum order matching 0x520331.
                                            let mut sq = delta.x * delta.x;
                                            sq += delta.z * delta.z;
                                            sq += delta.y * delta.y;
                                            if sq < 9.0 {
                                                host.use_actor(
                                                    self.actor_id,
                                                    car_id,
                                                    HUMAN_USE_IN,
                                                    seat,
                                                );
                                            } else {
                                                self.advance_command(None, host);
                                            }
                                        }
                                    } else {
                                        self.advance_command(None, host);
                                    }
                                }
                            }
                        }
                    } else if host.is_ready(self.actor_id) {
                        self.advance_command(None, host);
                    }
                } else if host.is_ready(self.actor_id) {
                    let in_car = self.car.and_then(|c| {
                        host.actor_summary(c)
                            .filter(|s| s.actor_type == ACTOR_CAR)
                            .map(|_| c)
                    });
                    if let (Some(my_car), None) = (in_car, self.using_car) {
                        if host.car_get_speed(my_car) < 0.5 {
                            host.use_actor(self.actor_id, my_car, HUMAN_USE_OUT, 0);
                        }
                    } else {
                        self.advance_command(None, host);
                    }
                }
            }
            (
                CMD_COMPAREOWNERWITH,
                EntityCommandParams::CompareOwner {
                    reg,
                    value_same,
                    value_other,
                },
            ) => {
                let (reg, value_same, value_other) = (*reg, *value_same, *value_other);
                if reg < 0 || (reg as usize) >= self.actor_regs.len() {
                    self.advance_command(None, host);
                } else {
                    let mut owner_car = self.car;
                    if let Some(c) = owner_car {
                        let is_car = host
                            .actor_summary(c)
                            .is_some_and(|s| s.actor_type == ACTOR_CAR);
                        if is_car && self.car_action_time >= 0 {
                            owner_car = None;
                        }
                    }
                    let target = self.actor_regs[reg as usize];
                    let label = if owner_car == target {
                        format!("{value_same}")
                    } else {
                        format!("{value_other}")
                    };
                    self.advance_command(Some(&label), host);
                }
            }
            (CMD_ENTITY_MOVE_TO_CAR, EntityCommandParams::MoveToCar { reg, seat, run }) => {
                let (reg, seat, run) = (*reg, *seat, *run);
                if self.command_state != 1 {
                    if let Some(car_id) = self.get_actor_reg(reg) {
                        if host
                            .actor_summary(car_id)
                            .is_some_and(|s| s.actor_type == ACTOR_CAR)
                        {
                            let run_flags = if run != 0 { MOVETOCARF_RUN } else { 0 };
                            let job = self.action_manager.make_action(
                                AIACTION_MOVETOCAR,
                                0,
                                ActionPayload::MoveToCar {
                                    car: car_id,
                                    dist: 200.0,
                                    end_dist: 0.3,
                                    seat: seat as i32,
                                    flags: run_flags,
                                    way_mode: ENTITY_SCRIPT_WEBF,
                                },
                            );
                            self.action_manager.add_job(job);
                            host.force_ai(self.actor_id, ENTITY_STATE_SCRIPT, 1, 0.0);
                            self.command_state = 1;
                            self.script_flags |= ESCRIPTF_JOB_RUNNING;
                        }
                    }
                }
                self.finish_or_wait_job(host);
            }
            (CMD_ENTITY_KICKDRIVER, EntityCommandParams::UintValue(reg)) => {
                if self.command_state != 1 {
                    if let Some(human) = self.get_actor_reg_u32(*reg) {
                        let job = self.action_manager.make_action(
                            AIACTION_KICKDRIVER,
                            0,
                            ActionPayload::KickDriver {
                                human,
                                dist: 50.0,
                                door_dist: 0.3,
                                way_mode: ENTITY_AI_WEBF,
                            },
                        );
                        self.action_manager.new_job(job);
                        host.force_ai(self.actor_id, ENTITY_STATE_SCRIPT, 1, 0.0);
                        self.command_state = 1;
                        self.script_flags |= ESCRIPTF_JOB_RUNNING;
                    } else {
                        self.advance_command(None, host);
                    }
                }
                self.finish_or_wait_job(host);
            }
            (CMD_ENTITY_ACTION_CARJUMP, EntityCommandParams::UintValue(flags)) => {
                let job = self.action_manager.make_action(
                    AIACTION_CARJUMP,
                    0,
                    ActionPayload::CarJump { flags: *flags },
                );
                self.action_manager.new_job(job);
                host.force_ai(self.actor_id, ENTITY_STATE_SCRIPT, 1, 0.0);
                self.advance_command(None, host);
            }
            _ => return false,
        }
        true
    }

    fn poll_sledovacka_status(
        &mut self,
        car: ActorId,
        result_reg: Option<usize>,
        host: &mut impl EntityHost,
    ) {
        match host.sledovacka_status(car) {
            SLEDOVACKA_STATUS_DONE => {
                host.sledovacka_remove_car(car);
                self.command_state = 0;
                if let Some(reg) = result_reg {
                    self.set_float_reg(reg, 0.0);
                }
                self.advance_command(None, host);
            }
            SLEDOVACKA_STATUS_FAILED => {
                host.sledovacka_remove_car(car);
                host.car_set_driver(car, true);
                if let Some(reg) = result_reg {
                    self.set_float_reg(reg, 1.0);
                }
            }
            SLEDOVACKA_STATUS_DRIVER_DEAD => {
                host.sledovacka_remove_car(car);
                self.death(host);
                self.command_state = 0;
                if let Some(reg) = result_reg {
                    self.set_float_reg(reg, 2.0);
                }
                self.advance_command(None, host);
            }
            _ => {}
        }
    }

    fn process_car_sledovacka_cmd(
        &mut self,
        instr: &EntityInstruction,
        host: &mut impl EntityHost,
    ) -> bool {
        match (instr.command, &instr.params) {
            (
                CMD_ENTITY_CAR_HUNT,
                EntityCommandParams::CarHunt {
                    car_reg,
                    target_reg,
                    how,
                    time: hunt_time,
                    factor,
                    result_reg,
                },
            ) => {
                if let (Some(hunter), Some(target)) = (
                    self.get_actor_reg(*car_reg),
                    self.get_actor_reg(*target_reg),
                ) {
                    if self.command_state != 1 {
                        host.sledovacka_add_hunt(&CarHuntRequest {
                            hunter,
                            target,
                            how: *how,
                            time: *hunt_time,
                            factor: *factor as f32 * 0.01,
                        });
                        self.command_state = 1;
                    }
                    self.poll_sledovacka_status(hunter, usize::try_from(*result_reg).ok(), host);
                }
            }
            (
                CMD_ENTITY_CAR_ESCAPE,
                EntityCommandParams::CarEscape {
                    car_reg,
                    target_reg,
                    frame_reg,
                    stop,
                    speed,
                    dist,
                    factor,
                },
            ) => {
                if let (Some(escaper), Some(target), Some(place_frame)) = (
                    self.get_actor_reg(*car_reg),
                    self.get_actor_reg(*target_reg),
                    self.get_frame_reg(*frame_reg),
                ) {
                    let place = host.frame_world_pos(Some(place_frame));
                    if self.command_state != 1 {
                        host.sledovacka_add_escape(&CarEscapeRequest {
                            escaper,
                            target,
                            place,
                            stop: *stop != 0,
                            speed: *speed,
                            dist: *dist,
                            factor: *factor,
                        });
                        self.command_state = 1;
                    }
                    self.poll_sledovacka_status(escaper, None, host);
                }
            }
            (
                CMD_ENTITY_CAR_MOVETO,
                EntityCommandParams::CarMoveTo {
                    car_reg,
                    frame_reg,
                    back,
                    stop,
                    flags,
                },
            ) => {
                let (car_reg, frame_reg, back, stop, flags) =
                    (*car_reg, *frame_reg, *back, *stop, *flags);
                if car_reg >= 0
                    && (car_reg as usize) < self.actor_regs.len()
                    && frame_reg >= 0
                    && (frame_reg as usize) < self.frame_regs.len()
                {
                    let mover = self.actor_regs[car_reg as usize];
                    if self.car.is_none() || self.car != mover {
                        self.advance_command(None, host);
                    } else if let (Some(mover_id), Some(place_frame)) =
                        (mover, self.frame_regs[frame_reg as usize])
                    {
                        let place = host.frame_world_pos(Some(place_frame));
                        if self.command_state != 1 {
                            host.sledovacka_add_moveto(&CarMoveToRequest {
                                mover: mover_id,
                                place,
                                back: back == 1,
                                stop: stop != 0,
                                flags,
                            });
                            self.command_state = 1;
                        }
                        self.poll_sledovacka_status(mover_id, None, host);
                    }
                }
            }
            _ => return false,
        }
        true
    }

    fn process_movement_action_cmd(
        &mut self,
        instr: &EntityInstruction,
        host: &mut impl EntityHost,
    ) -> bool {
        match (instr.command, &instr.params) {
            (CMD_ENTITY_ACTION_MOVE, EntityCommandParams::ActionMove { node, mode }) => {
                let (node, mode) = (*node, *mode);
                if self.command_state != 1 {
                    let idx = host.web_find_node_id(node);
                    if idx == -1 {
                        self.command_state = 0;
                        self.advance_command(None, host);
                        return true;
                    }
                    if let Some(pos) = host.web_node_pos(idx as usize) {
                        let job = self.action_manager.make_action(
                            AIACTION_MOVE,
                            0,
                            ActionPayload::Move {
                                pos,
                                mode,
                                way_mode: ENTITY_SCRIPT_WEBF,
                                flags: 0,
                                dist: 0.4,
                            },
                        );
                        host.do_crouched(self.actor_id, false);
                        host.do_aimed(self.actor_id, false);
                        self.action_manager.add_job(job);
                        host.force_ai(self.actor_id, ENTITY_STATE_SCRIPT, 1, 0.0);
                        self.command_state = 1;
                        self.script_flags |= ESCRIPTF_JOB_RUNNING;
                    }
                }
                self.finish_or_wait_job(host);
            }
            (
                CMD_ENTITY_ACTION_FOLLOW,
                EntityCommandParams::ActionFollow {
                    reg,
                    flags,
                    frame_reg,
                    dist,
                },
            ) => {
                let (reg, flags, frame_reg, dist) = (*reg, *flags, *frame_reg, *dist);
                if self.command_state != 1 {
                    if let Some(target) = self.get_actor_reg(reg) {
                        let clean_flags = flags & !FOLLOWF_NONEXT;
                        host.do_aimed(self.actor_id, false);
                        let follow = self.action_manager.make_action(
                            AIACTION_FOLLOW,
                            0,
                            ActionPayload::Follow {
                                target,
                                dist,
                                way_mode: ENTITY_SCRIPT_WEBF,
                                flags: clean_flags,
                            },
                        );
                        let follow_uid = follow.uid;
                        let turn = self.action_manager.make_action(
                            AIACTION_TURNTO,
                            follow_uid,
                            ActionPayload::TurnTo { target },
                        );
                        self.action_manager.add_job(follow);
                        self.action_manager.add_idle(turn);
                        let target_pos = if (flags & FOLLOWF_TARGET) != 0 {
                            self.get_frame_reg(frame_reg)
                                .map(|fr| host.frame_world_pos(Some(fr)))
                        } else {
                            None
                        };
                        host.follow_add(self.actor_id, target, target_pos);
                        host.force_ai(self.actor_id, ENTITY_STATE_SCRIPT, 1, 0.0);
                        self.command_state = 1;
                        self.script_flags |= ESCRIPTF_JOB_RUNNING;
                        if (flags & FOLLOWF_NONEXT) != 0 {
                            self.script_flags |= ESCRIPTF_NONEXT;
                        }
                    }
                }
                if (self.script_flags & ESCRIPTF_JOB_DONE) != 0 {
                    if (self.script_flags & ESCRIPTF_JOB_DONE2) != 0 {
                        self.script_flags &= !(ESCRIPTF_JOB_DONE2 | ESCRIPTF_JOB_RUNNING);
                        self.command_state = 0;
                        self.advance_command(None, host);
                    }
                } else if (flags & FOLLOWF_NONEXT) != 0 {
                    self.command_state = 0;
                } else {
                    self.command_state = 0;
                    self.advance_command(None, host);
                }
            }
            (
                CMD_ENTITY_ACTION_RUNAWAY,
                EntityCommandParams::Runaway {
                    actor_reg,
                    flags,
                    distance,
                },
            ) => {
                let (actor_reg, flags, distance) = (*actor_reg, *flags, *distance);
                if self.command_state != 1 {
                    if let Some(actor) = self.get_actor_reg(actor_reg) {
                        let job = self.action_manager.make_action(
                            AIACTION_RUNAWAYDIST,
                            0,
                            ActionPayload::RunawayDist {
                                actor,
                                dist: distance,
                                last_shock: flags,
                                look_wait: 5000,
                                way_mode: ENTITY_SCRIPT_WEBF,
                            },
                        );
                        self.action_manager.new_job(job);
                        host.force_ai(self.actor_id, ENTITY_STATE_SCRIPT, 1, 0.0);
                        self.command_state = 1;
                        self.script_flags |= ESCRIPTF_JOB_RUNNING;
                    }
                }
                self.finish_or_wait_job(host);
            }
            (
                CMD_ENTITY_ACTION_RUNCLOSERTO,
                EntityCommandParams::RunCloserTo {
                    reg,
                    value1,
                    value2,
                },
            ) => {
                let (reg, value1, value2) = (*reg, *value1, *value2);
                if self.command_state != 1 {
                    if let Some(act) = self.get_actor_reg_u32(reg) {
                        let job = self.action_manager.make_action(
                            AIACTION_RUNCLOSERTO,
                            0,
                            ActionPayload::RunCloserTo {
                                actor: act,
                                dist: value1,
                                end_dist: value2,
                                flags: 1,
                                way_mode: ENTITY_SCRIPT_WEBF,
                            },
                        );
                        self.action_manager.new_job(job);
                        host.force_ai(self.actor_id, ENTITY_STATE_SCRIPT, 1, 0.0);
                        self.command_state = 1;
                        self.script_flags |= ESCRIPTF_JOB_RUNNING;
                    } else {
                        self.advance_command(None, host);
                    }
                }
                self.finish_or_wait_job(host);
            }
            (
                CMD_ENTITY_MOVE_TO_FRAME,
                EntityCommandParams::MoveToFrame { reg, flags, value },
            ) => {
                let (reg, flags, value) = (*reg, *flags, *value);
                let Some(frm) = self.get_frame_reg_u32(reg) else {
                    self.advance_command(None, host);
                    return true;
                };
                if self.command_state != 1 {
                    let pos = host.frame_world_pos(Some(frm));
                    let job = self.action_manager.make_action(
                        AIACTION_MOVE,
                        0,
                        ActionPayload::Move {
                            pos,
                            mode: MOVE_MODE_SHORTEST,
                            way_mode: ENTITY_SCRIPT_WEBF,
                            flags: flags | MOVEF_STOP_NEAR,
                            dist: value,
                        },
                    );
                    self.action_manager.add_job(job);
                    host.force_ai(self.actor_id, ENTITY_STATE_SCRIPT, 1, 0.0);
                    self.command_state = 1;
                    self.script_flags |= ESCRIPTF_JOB_RUNNING;
                }
                self.finish_or_wait_job(host);
            }
            (CMD_ENTITY_ACTION_STEPAWAY, EntityCommandParams::UintValue(reg)) => {
                if self.command_state != 1 {
                    if let Some(act) = self.get_actor_reg_u32(*reg) {
                        let job = self.action_manager.make_action(
                            AIACTION_STEPAWAY,
                            0,
                            ActionPayload::StepAway { actor: act },
                        );
                        self.action_manager.add_job(job);
                        host.force_ai(self.actor_id, ENTITY_STATE_SCRIPT, 1, 0.0);
                        self.command_state = 1;
                        self.script_flags |= ESCRIPTF_JOB_RUNNING;
                    } else {
                        self.advance_command(None, host);
                    }
                }
                self.finish_or_wait_job(host);
            }
            _ => return false,
        }
        true
    }

    fn process_combat_action_cmd(
        &mut self,
        instr: &EntityInstruction,
        host: &mut impl EntityHost,
    ) -> bool {
        match (instr.command, &instr.params) {
            (CMD_ENTITY_ACTION_FIRE, EntityCommandParams::IntFloat { value1, value2 }) => {
                let (value1, value2) = (*value1, *value2);
                if self.command_state != 1 {
                    if let Some(target) = self.get_actor_reg(value1) {
                        host.weapon_choose(self.actor_id);
                        let range = if value2 < 0.0 {
                            host.weapon_get_best_range(self.actor_id)
                        } else {
                            value2
                        };
                        let fire_flags = self.fire_flags() | FIREF_UNKNOWN_4;
                        if self.car.is_some() {
                            let fire = self.action_manager.make_action(
                                AIACTION_FIRE,
                                0,
                                ActionPayload::Fire {
                                    target,
                                    dist: -1.0,
                                    flags: fire_flags,
                                },
                            );
                            self.action_manager.new_job(fire);
                        } else {
                            let follow = self.action_manager.make_action(
                                AIACTION_FOLLOW,
                                0,
                                ActionPayload::Follow {
                                    target,
                                    dist: range,
                                    way_mode: ENTITY_SCRIPT_WEBF,
                                    flags: FOLLOWF_RUN,
                                },
                            );
                            let uid = follow.uid;
                            let turn = self.action_manager.make_action(
                                AIACTION_TURNTO,
                                uid,
                                ActionPayload::TurnTo { target },
                            );
                            let fire = self.action_manager.make_action(
                                AIACTION_FIRE,
                                uid,
                                ActionPayload::Fire {
                                    target,
                                    dist: -1.0,
                                    flags: fire_flags,
                                },
                            );
                            let cj = self.action_manager.make_action(
                                AIACTION_CARJUMP,
                                uid,
                                ActionPayload::CarJump {
                                    flags: CARJUMPF_ASKED,
                                },
                            );
                            self.action_manager.new_job(follow);
                            self.action_manager.new_idle(turn);
                            self.action_manager.new_modifier(fire);
                            self.action_manager.add_modifier(cj);
                        }
                        host.force_ai(self.actor_id, ENTITY_STATE_SCRIPT, 1, 0.0);
                        self.command_state = 1;
                        self.script_flags |= ESCRIPTF_JOB_RUNNING;
                    }
                }
                self.finish_or_wait_job(host);
            }
            (
                CMD_ENTITY_ACTION_SIDELOOK,
                EntityCommandParams::SideLook {
                    actor_reg,
                    duration,
                },
            ) => {
                let (actor_reg, duration) = (*actor_reg, *duration);
                if self.command_state != 1 {
                    if let Some(target) = self.get_actor_reg(actor_reg) {
                        let mut dir = Vec3::new(0.0, 0.0, 1.0);
                        if let Some(sum) = host.actor_summary(target) {
                            if sum.frame.is_some() {
                                dir = host.frame_world_pos(sum.frame)
                                    - host.frame_world_pos(self.frame_id);
                            }
                        }
                        let job = self.action_manager.make_action(
                            AIACTION_SIDELOOK,
                            0,
                            ActionPayload::SideLook {
                                dir,
                                scale: 1.0,
                                duration,
                            },
                        );
                        self.action_manager.new_job(job);
                        host.force_ai(self.actor_id, ENTITY_STATE_SCRIPT, 1, 0.0);
                        self.command_state = 1;
                        self.script_flags |= ESCRIPTF_JOB_RUNNING;
                    }
                }
                self.finish_or_wait_job(host);
            }
            (CMD_ENTITY_ACTION_BACKLOOK, _) => {
                if self.command_state != 1 {
                    let _dir = host.frame_world_dir(self.frame_id);
                    let _ = host.rnd(2);
                    if !self
                        .action_manager
                        .has_action(AIACTION_HOSTILECOVERAGE, false)
                    {
                        let job = self.action_manager.make_action(
                            AIACTION_HOSTILECOVERAGE,
                            0,
                            ActionPayload::HostileCoverage { interval: 2000 },
                        );
                        self.action_manager.new_job(job);
                    }
                    host.force_ai(self.actor_id, ENTITY_STATE_SCRIPT, 1, 0.0);
                    self.command_state = 1;
                    self.script_flags |= ESCRIPTF_JOB_RUNNING;
                }
                self.finish_or_wait_job(host);
            }
            (CMD_ENTITY_ACTION_STRAFE, EntityCommandParams::Strafe { flags, time: dur }) => {
                let (flags, dur) = (*flags, *dur);
                if self.command_state != 1 {
                    let job = self.action_manager.make_action(
                        AIACTION_STRAFE,
                        0,
                        ActionPayload::Strafe {
                            duration: dur as u32,
                            flags,
                            radius: dur,
                        },
                    );
                    self.action_manager.add_job(job);
                    host.force_ai(self.actor_id, ENTITY_STATE_SCRIPT, 1, 0.0);
                    self.command_state = 1;
                    self.script_flags |= ESCRIPTF_JOB_RUNNING;
                }
                self.finish_or_wait_job(host);
            }
            (CMD_ENTITY_ACTION_JUMP, EntityCommandParams::UintValue(flags)) => {
                if self.command_state != 1 {
                    let job = self.action_manager.make_action(
                        AIACTION_JUMP,
                        0,
                        ActionPayload::Jump { flags: *flags },
                    );
                    self.action_manager.add_job(job);
                    host.force_ai(self.actor_id, ENTITY_STATE_SCRIPT, 1, 0.0);
                    self.command_state = 1;
                    self.script_flags |= ESCRIPTF_JOB_RUNNING;
                }
                self.finish_or_wait_job(host);
            }
            (CMD_ENTITY_ACTION_PHONECALL, EntityCommandParams::UintValue(phone)) => {
                let phone = *phone;
                if self.command_state != 1 && (phone as usize) < host.telephones_count() {
                    let job = self.action_manager.make_action(
                        AIACTION_POLICECALL,
                        0,
                        ActionPayload::PoliceCall {
                            phone,
                            time: 40000,
                            way_mode: ENTITY_AI_WEBF,
                        },
                    );
                    self.action_manager.new_job(job);
                    host.force_ai(self.actor_id, ENTITY_STATE_SCRIPT, 1, 0.0);
                    self.command_state = 1;
                    self.script_flags |= ESCRIPTF_JOB_RUNNING;
                }
                self.finish_or_wait_job(host);
            }
            _ => return false,
        }
        true
    }

    fn process_world_interaction_cmd(
        &mut self,
        instr: &EntityInstruction,
        time: u32,
        host: &mut impl EntityHost,
    ) -> bool {
        match (instr.command, &instr.params) {
            (
                CMD_ENTITY_ENTER_DOOR,
                EntityCommandParams::EnterDoor {
                    door_reg,
                    close_after,
                },
            ) => {
                self.process_enter_door(*door_reg, *close_after, host);
            }
            (CMD_ENTITY_EXIT_RAILWAY, _) => {
                match self.command_state {
                    3 => {
                        if host.is_ready(self.actor_id) {
                            if let Some(rail) = self.used_railway.take() {
                                host.railway_unlock(rail);
                            }
                            self.command_state = 0;
                            self.advance_command(None, host);
                        }
                    }
                    2 => {
                        if !host.human_look_to(self.actor_id, self.walk_target, time) {
                            host.go_front(self.actor_id, false);
                            let d = self.walk_target - host.frame_pos(self.frame_id);
                            if d.x * d.x + d.y * d.y + d.z * d.z < 0.04 {
                                self.command_state = 3;
                                if let Some(rail) = self.used_railway {
                                    host.use_actor(self.actor_id, rail, HUMAN_USE_OUT, 0);
                                }
                            }
                        }
                    }
                    1 if !host.human_look_to(self.actor_id, self.walk_target, time) => {
                        self.command_state = 2;
                        host.do_breath(self.actor_id);
                    }
                    _ => {}
                }
                if self.command_state == 0 {
                    let rail_opt = self.car.filter(|&c| {
                        host.actor_summary(c)
                            .is_some_and(|s| s.actor_type == ACTOR_RAILWAY)
                    });
                    if let Some(rail) = rail_opt {
                        if host.railway_is_in_station(rail) {
                            host.railway_lock(rail);
                            let (target, dir) =
                                host.railway_inner_entry(rail, host.frame_pos(self.frame_id));
                            self.walk_target = target;
                            self.walk_dir = dir;
                            self.command_state = 1;
                            self.used_railway = Some(rail);
                        }
                    } else {
                        self.advance_command(None, host);
                    }
                }
            }
            (CMD_ENTITY_BOX_GOTO, EntityCommandParams::IntFloat { value1, value2 }) => {
                let (value1, value2) = (*value1, *value2);
                let Some(box_dest) = host.box_get_enemy_dest(self.actor_id, value1) else {
                    self.advance_command(None, host);
                    return true;
                };
                let pos = host.frame_world_pos(Some(box_dest));
                if self.command_state != 1 {
                    let job = self.action_manager.make_action(
                        AIACTION_MOVE,
                        0,
                        ActionPayload::Move {
                            pos,
                            mode: MOVE_MODE_SHORTEST,
                            way_mode: ENTITY_SCRIPT_WEBF,
                            flags: MOVEF_STOP_NEAR,
                            dist: value2,
                        },
                    );
                    self.action_manager.add_job(job);
                    host.force_ai(self.actor_id, ENTITY_STATE_SCRIPT, 1, 0.0);
                    self.command_state = 1;
                    self.script_flags |= ESCRIPTF_JOB_RUNNING;
                }
                self.finish_or_wait_job(host);
            }
            (CMD_ENTITY_BOX_TAKE, EntityCommandParams::IntValue(idx)) => {
                if self.carried_box.is_none() {
                    self.box_index = *idx;
                    if let Some(box_dest) = host.box_get_enemy_dest(self.actor_id, self.box_index) {
                        if host.do_fucking_box(self.actor_id, Some(box_dest)) {
                            self.carried_box = Some(box_dest);
                            host.box_take_commit(box_dest);
                        }
                    }
                }
                self.advance_command(None, host);
            }
            (CMD_ENTITY_BOX_PUT, _) => {
                if let Some(carried) = self.carried_box {
                    if let Some(box_dest) = host.box_get_enemy_dest(self.actor_id, self.box_index) {
                        host.box_put_commit(carried, box_dest);
                        let _ = host.do_fucking_box(self.actor_id, None);
                        self.carried_box = None;
                    }
                }
                self.advance_command(None, host);
            }
            (CMD_ENTITY_USE_DETECTOR, EntityCommandParams::UintValue(reg)) => {
                if let Some(act) = self.get_actor_reg_u32(*reg) {
                    host.detector_use(act);
                }
                self.advance_command(None, host);
            }
            (CMD_ENTITY_BLOCK_CHECKPOINT, EntityCommandParams::U16Value(node_id)) => {
                let idx = host.web_find_node_id(*node_id);
                if idx >= 0 {
                    host.web_block_node(idx as usize);
                }
                self.advance_command(None, host);
            }
            (
                CMD_ENTITY_WATCH,
                EntityCommandParams::Watch {
                    watcher_reg,
                    target_reg,
                    result_reg,
                    threshold,
                    range,
                },
            ) => {
                self.process_watch(
                    WatchRequest {
                        watcher_reg: *watcher_reg,
                        target_reg: *target_reg,
                        result_reg: *result_reg,
                        threshold: *threshold,
                        range: *range,
                    },
                    host,
                );
            }
            _ => return false,
        }
        true
    }

    fn process_state_and_lock_cmd(
        &mut self,
        instr: &EntityInstruction,
        host: &mut impl EntityHost,
    ) -> bool {
        match (instr.command, &instr.params) {
            (CMD_ENTITY_VIDIM, EntityCommandParams::IntValue(val)) => {
                match *val {
                    0 => self.ai_flags &= !ENTITYF_NOSTATESWITCH,
                    1 => self.ai_flags |= ENTITYF_NOSTATESWITCH,
                    _ => {}
                }
                self.advance_command(None, host);
            }
            (CMD_ENTITY_GETSTATE, EntityCommandParams::UintValue(reg)) => {
                let reg = *reg;
                if (reg as usize) < self.float_regs.len() {
                    let state = self.ai_state;
                    if state > 6 {
                        return true;
                    }
                    let normalized = if state >= ENTITY_STATE_STOPPED {
                        state - ENTITY_STATE_STOPPED
                    } else if state >= ENTITY_STATE_BLOCKED {
                        state - ENTITY_STATE_BLOCKED
                    } else {
                        state
                    };
                    self.float_regs[reg as usize] = normalized as f32;
                }
                self.advance_command(None, host);
            }
            (
                CMD_ENTITY_SETSTATE,
                EntityCommandParams::StateParams {
                    state,
                    substate,
                    time: param_time,
                    ..
                },
            ) => {
                host.force_ai(self.actor_id, *state as u32, *substate, *param_time);
                self.ai_flags = ENTITYF_NOSTATESWITCH;
                self.advance_command(None, host);
            }
            (
                CMD_ENTITY_LOCKSTATE,
                EntityCommandParams::StateParams {
                    state,
                    substate,
                    lock,
                    time: param_time,
                },
            ) => {
                let (state, substate, lock, param_time) = (*state, *substate, *lock, *param_time);
                let state_u32 = state as u32;
                let is_guard = state_u32 == ENTITY_STATE_FIGHT
                    && matches!(
                        substate,
                        ENTITY_SUB_FIGHT_GUARD
                            | ENTITY_SUB_FIGHT_GUARD_STAND
                            | ENTITY_SUB_FIGHT_GUARD_NOHOSTILE
                    );
                match lock {
                    ENTITY_LOCK_UNLOCK => {
                        host.unlock_substate(self.actor_id, state_u32);
                    }
                    ENTITY_LOCK_NOW => {
                        self.action_manager.clear(false);
                        host.lock_substate(
                            self.actor_id,
                            SubstateLock {
                                state: state_u32,
                                substate,
                                time: param_time,
                            },
                            true,
                        );
                        if is_guard {
                            self.script_flags |= ESCRIPTF_IGNORE_CORPSE;
                            if !host.has_locked_substate(self.actor_id, ENTITY_STATE_HOSTILE) {
                                host.lock_substate(
                                    self.actor_id,
                                    SubstateLock {
                                        state: ENTITY_STATE_HOSTILE,
                                        substate: ENTITY_SUB_HOSTILE_HOSTILE,
                                        time: ENTITY_LOCK_LONG,
                                    },
                                    false,
                                );
                            }
                        }
                    }
                    ENTITY_LOCK_NONE => {
                        host.lock_substate(
                            self.actor_id,
                            SubstateLock {
                                state: state_u32,
                                substate,
                                time: param_time,
                            },
                            false,
                        );
                        if is_guard {
                            self.script_flags |= ESCRIPTF_IGNORE_CORPSE;
                            if !host.has_locked_substate(self.actor_id, ENTITY_STATE_HOSTILE) {
                                host.lock_substate(
                                    self.actor_id,
                                    SubstateLock {
                                        state: ENTITY_STATE_HOSTILE,
                                        substate: ENTITY_SUB_HOSTILE_HOSTILE,
                                        time: ENTITY_LOCK_LONG,
                                    },
                                    false,
                                );
                            }
                        }
                    }
                    _ => {}
                }
                self.advance_command(None, host);
            }
            (CMD_ENTITY_BRAINWASH, _) => {
                self.logs.clear();
                self.sensors_initialized = true;
                self.locked_state = ENTITY_STATE_NONE;
                self.locked_substate = 0;
                self.substate_locks.clear();
                self.advance_command(None, host);
            }
            _ => return false,
        }
        true
    }

    fn process_group_and_flag_cmd(
        &mut self,
        instr: &EntityInstruction,
        host: &mut impl EntityHost,
    ) -> bool {
        match (instr.command, &instr.params) {
            (CMD_ENTITY_BLUESCREEN | CMD_ENTITY_TEXT | CMD_ENTITY_DEBUG_GRAPHS, _) => {
                self.advance_command(None, host);
            }
            (CMD_ENTITY_GROUP_NEW, EntityCommandParams::UintValue(reg)) => {
                let reg = *reg;
                if (reg as usize) < self.float_regs.len() {
                    self.float_regs[reg as usize] = host.groups_new_group() as f32;
                }
                self.advance_command(None, host);
            }
            (
                CMD_ENTITY_GROUP_ADD,
                EntityCommandParams::GroupAdd {
                    group_reg,
                    actor_reg,
                    role,
                },
            ) => {
                let (group_reg, actor_reg, role) = (*group_reg, *actor_reg, *role);
                if let (Some(&grp_f), Some(ent)) = (
                    self.float_regs.get(group_reg as usize),
                    self.get_actor_reg_u32(actor_reg),
                ) {
                    if host
                        .actor_summary(ent)
                        .is_some_and(|s| s.actor_type == ACTOR_ENTITY)
                    {
                        host.groups_add_member(grp_f as u32, ent, role);
                    }
                }
                self.advance_command(None, host);
            }
            (
                CMD_ENTITY_GROUP_DEL,
                EntityCommandParams::GroupActor {
                    group_reg,
                    actor_reg,
                },
            ) => {
                let (group_reg, actor_reg) = (*group_reg, *actor_reg);
                if let (Some(&grp_f), Some(ent)) = (
                    self.float_regs.get(group_reg as usize),
                    self.get_actor_reg_u32(actor_reg),
                ) {
                    if host
                        .actor_summary(ent)
                        .is_some_and(|s| s.actor_type == ACTOR_ENTITY)
                    {
                        let gid = grp_f as u32;
                        if host.groups_del_member(gid, ent)
                            && ent == self.actor_id
                            && self.group_id == gid
                        {
                            self.group_id = 0;
                        }
                    }
                }
                self.advance_command(None, host);
            }
            (
                CMD_ENTITY_GROUP_ADDCAR,
                EntityCommandParams::GroupAddCar {
                    group_reg,
                    actor_reg,
                    factor,
                },
            ) => {
                let (group_reg, actor_reg, factor) = (*group_reg, *actor_reg, *factor);
                if let (Some(&grp_f), Some(car_id)) = (
                    self.float_regs.get(group_reg as usize),
                    self.get_actor_reg_u32(actor_reg),
                ) {
                    if host
                        .actor_summary(car_id)
                        .is_some_and(|s| s.actor_type == ACTOR_CAR)
                    {
                        host.groups_add_car(grp_f as u32, car_id, factor as f32 * 0.01);
                    }
                }
                self.advance_command(None, host);
            }
            (
                CMD_ENTITY_GROUP_CHCIPNI_HAJZLE,
                EntityCommandParams::GroupActor {
                    group_reg,
                    actor_reg,
                },
            ) => {
                let (group_reg, actor_reg) = (*group_reg, *actor_reg);
                if let (Some(&grp_f), Some(act)) = (
                    self.float_regs.get(group_reg as usize),
                    self.get_actor_reg_u32(actor_reg),
                ) {
                    host.entity_event(
                        self.actor_id,
                        act,
                        ENTITY_EVENT_UNDER_ATTACK,
                        Some(1000.0),
                    );
                    host.groups_under_attack(grp_f as u32, self.actor_id, act, 100.0);
                }
                self.advance_command(None, host);
            }
            (CMD_ENTITY_ARREST_PLAYER, _) => {
                if let Some(player) = host.player_actor() {
                    host.police_start_arrest(player, self.actor_id);
                }
                self.ai_flags |= ENTITYF_NOSTATESWITCH;
                host.indicators_add_flags(INDF_SYMBOL);
                host.indicators_set_symbol(2, 1.0);
                self.advance_command(None, host);
            }
            (CMD_ENTITY_NASERSE, EntityCommandParams::IntFloat { value1, value2 }) => {
                let (value1, value2) = (*value1, *value2);
                if let Some(act) = self.get_actor_reg(value1) {
                    host.entity_event(
                        self.actor_id,
                        act,
                        ENTITY_EVENT_UNDER_ATTACK,
                        Some(value2),
                    );
                    if let Some(sum) = host.actor_summary(act) {
                        if sum.actor_type == ACTOR_PLAYER || sum.actor_type == ACTOR_ENTITY {
                            host.entity_sniff_blob(self.actor_id, act);
                        }
                    }
                }
                self.advance_command(None, host);
            }
            (CMD_ENTITY_ACTIONSCLEAR, _) => {
                self.action_manager.clear(false);
                self.advance_command(None, host);
            }
            (CMD_ENTITY_SHUT_UP, EntityCommandParams::IntValue(val)) => {
                self.talkman.enabled = *val == 0;
                self.advance_command(None, host);
            }
            (CMD_ENTITY_PODVADIM_JAK, EntityCommandParams::UintValue(val)) => {
                if *val > 0 {
                    self.script_flags |= ESCRIPTF_PODVADIM_JAK;
                } else {
                    self.script_flags &= !ESCRIPTF_PODVADIM_JAK;
                }
                self.advance_command(None, host);
            }
            (CMD_ENTITY_NAROHYSEVYSER, _) => {
                self.fight_modes.weights[FIGHTMODE_CORNER] = [0.0; 5];
                self.advance_command(None, host);
            }
            (CMD_ENTITY_NAPRDELIVAUTE, EntityCommandParams::IntValue(val)) => {
                if *val == 1 {
                    self.script_flags |= ESCRIPTF_NAPRDELIVAUTE;
                } else {
                    self.script_flags &= !ESCRIPTF_NAPRDELIVAUTE;
                }
                self.advance_command(None, host);
            }
            (CMD_ENTITY_FOLLOWPLAYER, EntityCommandParams::IntValue(val)) => {
                if *val == 1 {
                    self.script_flags |= ESCRIPTF_FOLLOWPLAYER;
                } else {
                    self.script_flags &= !ESCRIPTF_FOLLOWPLAYER;
                }
                self.advance_command(None, host);
            }
            (CMD_ENTITY_AZ_PO_PANICE_HOVNO, _) => {
                self.script_flags |= ESCRIPTF_AZ_PO_PANICE;
                self.advance_command(None, host);
            }
            (CMD_ENEMY_NEVYHAZUJ, _) => {
                self.script_flags |= ESCRIPTF_NEVYHAZUJ;
                self.advance_command(None, host);
            }
            (CMD_ENTITY_IGNORE_CORPSE, _) => {
                self.script_flags |= ESCRIPTF_IGNORE_CORPSE;
                self.advance_command(None, host);
            }
            (CMD_ENTITY_BLASTFIRE, _) => {
                self.script_flags |= ESCRIPTF_BLASTFIRE;
                self.advance_command(None, host);
            }
            _ => return false,
        }
        true
    }

    /// Faithful port of `C_entity::Process(uint time)`
    /// (`Game.exe` `0x0051fda0`, RVA `0x11fda0`, `game/ai/jp_ai_entity.cpp:9877`).
    pub fn process(&mut self, time: u32, host: &mut impl EntityHost) {
        if self.cur_command >= self.instructions.len() {
            self.ai_priority = 0.0;
            return;
        }
        if (self.script_flags & ESCRIPTF_NEXT) != 0 && (self.script_flags & ESCRIPTF_JOB_DONE) == 0
        {
            self.advance_command(None, host);
            self.script_flags &= !ESCRIPTF_NEXT;
            if self.cur_command >= self.instructions.len() {
                return;
            }
        }
        let instr = self.instructions[self.cur_command].clone();
        if let (CMD_ENTITY_USE_RAILWAY, EntityCommandParams::UseRailway { range_sq }) =
            (instr.command, &instr.params)
        {
            if self.process_use_railway(*range_sq, host) {
                return;
            }
            self.command_time = self.command_time.wrapping_add(time);
            return;
        }
        let handled = self.process_basic_script_cmd(&instr, time, host)
            || self.process_vehicle_cmd(&instr, host)
            || self.process_car_sledovacka_cmd(&instr, host)
            || self.process_movement_action_cmd(&instr, host)
            || self.process_combat_action_cmd(&instr, host)
            || self.process_world_interaction_cmd(&instr, time, host)
            || self.process_state_and_lock_cmd(&instr, host)
            || self.process_group_and_flag_cmd(&instr, host);
        if handled {
            self.command_time = self.command_time.wrapping_add(time);
        } else {
            host.program_process(self.actor_id, time);
        }
    }
}

// ============================================================================
// Unit Tests (covering all 28 VC6-matched functions)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn approx_eq(a: f32, b: f32, eps: f32) -> bool {
        (a - b).abs() <= eps
    }

    // ------------------------------------------------------------------------
    // Pathweb tests (`pathweb.h` x2, `pathweb.cpp` x9)
    // ------------------------------------------------------------------------

    #[test]
    fn test_web_connection_and_node_constructors_and_destructor() {
        // C_web_connection::C_web_connection (0x0054d2b0)
        let conn = WebConnection::new();
        assert_eq!(conn.node, 0);
        assert_eq!(conn.flags, 0);
        assert!(approx_eq(conn.distance, 0.0, 1e-6));

        // C_web_node::C_web_node (0x0054d2c0)
        let mut node = WebNode::new();
        assert_eq!(node.pos, Vec3::ZERO);
        assert_eq!(node.flags, 0);
        assert_eq!(node.id, 0);
        assert_eq!(node.width, 50);
        assert_eq!(node.get_width(), 50);
        assert_eq!(node.packed_desc, 0);
        assert!(node.conns.is_empty());
        assert_eq!(node.max_conns, 0);
        assert_eq!(node.num_conns, 0);

        // C_web_node::~C_web_node (0x00549f90)
        node.add_conn(3, Vec3::ZERO, Vec3::new(3.0, 4.0, 0.0), WEBF_PEDESTRIAN);
        assert_eq!(node.num_conns, 1);
        assert_eq!(node.conns.len(), 1);
        assert!(approx_eq(node.conns[0].distance, 5.0, 1e-5));
        node.destroy();
        assert!(node.conns.is_empty());
        assert_eq!(node.max_conns, 0);
        assert_eq!(node.num_conns, 0);
    }

    #[test]
    fn test_web_path_delete_node_redirects_last_node_connections() {
        let mut web = WebPath::new(10);
        let n0 = web.add_node(0.0, 0.0, 0.0, WEBF_PEDESTRIAN);
        let n1 = web.add_node(10.0, 0.0, 0.0, WEBF_PEDESTRIAN);
        let n2 = web.add_node(20.0, 0.0, 0.0, WEBF_PEDESTRIAN);
        web.nodes[n0 as usize].id = 100;
        web.nodes[n1 as usize].id = 200;
        web.nodes[n2 as usize].id = 300;
        web.create_connect(n0, n1);
        web.create_connect(n0, n2);
        web.create_connect(n1, n2);

        // Deleting node 1 removes edges to 1 and moves node 2 (id=300) into slot 1,
        // updating node 0's connection from 2 -> 1.
        web.delete_node(n1);
        assert_eq!(web.num_nodes(), 2);
        assert_eq!(web.nodes[0].id, 100);
        assert_eq!(web.nodes[1].id, 300);
        assert_eq!(web.nodes[0].conns.len(), 1);
        assert_eq!(web.nodes[0].conns[0].node, 1);
        assert_eq!(web.nodes[1].conns.len(), 1);
        assert_eq!(web.nodes[1].conns[0].node, 0);

        // Deleting out-of-range node is a safe no-op.
        web.delete_node(99);
        assert_eq!(web.num_nodes(), 2);
    }

    #[test]
    fn test_web_path_merge_nodes_shifts_connection_indices() {
        let mut web = WebPath::new(8);
        web.add_node(1.0, 0.0, 0.0, WEBF_PEDESTRIAN);
        web.add_node(2.0, 0.0, 0.0, WEBF_PEDESTRIAN);
        assert_eq!(web.num_nodes(), 2);

        // Build a valid check.bin-style chunk containing 2 nodes connected 0 <-> 1.
        let mut buf = Vec::new();
        buf.extend_from_slice(&WEB_NODES_MAGIC.to_le_bytes());
        buf.extend_from_slice(&2_u32.to_le_bytes());

        let mut dn0 = WebNode::new();
        dn0.pos = Vec3::new(10.0, 0.0, 0.0);
        dn0.flags = WEBF_WALK_AREA;
        dn0.id = 41;
        dn0.width = 120;
        dn0.num_conns = 1;
        dn0.write_header_to_vec(&mut buf);

        let mut dn1 = WebNode::new();
        dn1.pos = Vec3::new(15.0, 0.0, 0.0);
        dn1.flags = WEBF_WALK_AREA;
        dn1.id = 42;
        dn1.width = 140;
        dn1.num_conns = 1;
        dn1.write_header_to_vec(&mut buf);

        // Node 0's connections, then Node 1's connections.
        WebConnection {
            node: 1,
            flags: WEBF_WALK_AREA,
            distance: 5.0,
        }
        .write_to_vec(&mut buf);
        WebConnection {
            node: 0,
            flags: WEBF_WALK_AREA,
            distance: 5.0,
        }
        .write_to_vec(&mut buf);

        assert_eq!(buf.len(), 8 + 2 * WEB_NODE_DISK_SIZE + 2 * WEB_CONN_DISK_SIZE);
        let mut reader = ChunkReader::new(&buf);
        web.merge_nodes(&mut reader);

        assert_eq!(web.num_nodes(), 4);
        assert_eq!(web.nodes[2].id, 41);
        assert_eq!(web.nodes[3].id, 42);
        // Indices shifted by prior node count (2): 1 -> 3 and 0 -> 2.
        assert_eq!(web.nodes[2].conns.len(), 1);
        assert_eq!(web.nodes[2].conns[0].node, 3);
        assert_eq!(web.nodes[3].conns.len(), 1);
        assert_eq!(web.nodes[3].conns[0].node, 2);

        // Wrong magic leaves web unchanged.
        let bad = 0x1234_5678_u32.to_le_bytes();
        let mut bad_reader = ChunkReader::new(&bad);
        web.merge_nodes(&mut bad_reader);
        assert_eq!(web.num_nodes(), 4);
    }

    #[test]
    fn test_web_path_recompile_distance_release_select_find_selected() {
        let mut web = WebPath::new(4);
        let a = web.add_node(0.0, 0.0, 0.0, WEBF_PEDESTRIAN);
        let b = web.add_node(3.0, 4.0, 0.0, WEBF_PEDESTRIAN);
        web.create_connect(a, b);
        assert!(approx_eq(web.nodes[0].conns[0].distance, 5.0, 1e-5));

        // Move node B and recompile distance from node A.
        web.nodes[1].pos = Vec3::new(0.0, 0.0, 12.0);
        web.recompile_distance(a);
        assert!(approx_eq(web.nodes[0].conns[0].distance, 12.0, 1e-5));
        assert!(approx_eq(web.nodes[1].conns[0].distance, 12.0, 1e-5));

        // Selection query and release.
        assert_eq!(web.find_selected_line(), (u32::MAX, u32::MAX));
        web.nodes[1].conns[0].flags |= WEBF_SELECTED;
        assert_eq!(web.find_selected_line(), (1, 0));
        web.release_select();
        assert_eq!(web.find_selected_line(), (u32::MAX, u32::MAX));
    }

    #[test]
    fn test_web_path_include_node_and_flip_one_way() {
        let mut web = WebPath::new(4);
        let a = web.add_node(0.0, 0.0, 0.0, WEBF_PEDESTRIAN);
        let b = web.add_node(10.0, 2.0, 4.0, WEBF_WALK_AREA);
        web.create_connect(a, b);

        // Flip one-way: none -> a->b gets ONEWAY; flip again -> b->a gets ONEWAY; both=true -> clears both.
        web.flip_one_way(a, b, false);
        assert_ne!(web.nodes[0].conns[0].flags & WEBF_ONEWAY, 0);
        assert_eq!(web.nodes[1].conns[0].flags & WEBF_ONEWAY, 0);

        web.flip_one_way(a, b, false);
        assert_eq!(web.nodes[0].conns[0].flags & WEBF_ONEWAY, 0);
        assert_ne!(web.nodes[1].conns[0].flags & WEBF_ONEWAY, 0);

        // Include midpoint node preserves directional flags (flags1 on a->mid & mid->b, flags2 on b->mid & mid->a).
        web.include_node(a, b);
        assert_eq!(web.num_nodes(), 3);
        let mid = &web.nodes[2];
        assert!(approx_eq(mid.pos.x, 5.0, 1e-5));
        assert!(approx_eq(mid.pos.y, 1.0, 1e-5));
        assert!(approx_eq(mid.pos.z, 2.0, 1e-5));
        assert_eq!(mid.flags, WEBF_WALK_AREA);
        assert_eq!(web.nodes[0].find_conn_idx(2), 0);
        assert_eq!(web.nodes[1].find_conn_idx(2), 0);
        assert_eq!(web.nodes[0].conns[0].flags & WEBF_ONEWAY, 0);
        assert_ne!(web.nodes[1].conns[0].flags & WEBF_ONEWAY, 0);

        // Clear one-way on both sides of (b, mid).
        web.flip_one_way(b, 2, true);
        let cb = web.nodes[1].find_conn_idx(2) as usize;
        let cm = web.nodes[2].find_conn_idx(1) as usize;
        assert_eq!(web.nodes[1].conns[cb].flags & WEBF_ONEWAY, 0);
        assert_eq!(web.nodes[2].conns[cm].flags & WEBF_ONEWAY, 0);
    }

    #[test]
    fn test_web_path_sort_nodes_by_x_remaps_all_edges() {
        let mut web = WebPath::new(4);
        let n0 = web.add_node(30.0, 0.0, 0.0, WEBF_PEDESTRIAN);
        let n1 = web.add_node(10.0, 0.0, 0.0, WEBF_PEDESTRIAN);
        let n2 = web.add_node(20.0, 0.0, 0.0, WEBF_PEDESTRIAN);
        web.nodes[0].id = 30;
        web.nodes[1].id = 10;
        web.nodes[2].id = 20;
        web.create_connect(n0, n1);
        web.create_connect(n1, n2);

        assert!(!web.is_sorted());
        web.sort_nodes_by_x();
        assert!(web.is_sorted());
        assert_eq!(web.nodes[0].id, 10);
        assert_eq!(web.nodes[1].id, 20);
        assert_eq!(web.nodes[2].id, 30);

        // Original edge (id 10 <-> id 30) is now (0 <-> 2), and (id 10 <-> id 20) is (0 <-> 1).
        assert_ne!(web.nodes[0].find_conn_idx(1), WEB_NONE);
        assert_ne!(web.nodes[0].find_conn_idx(2), WEB_NONE);
        assert_ne!(web.nodes[1].find_conn_idx(0), WEB_NONE);
        assert_ne!(web.nodes[2].find_conn_idx(0), WEB_NONE);
        assert_eq!(web.nodes[1].find_conn_idx(2), WEB_NONE);
    }

    // ------------------------------------------------------------------------
    // RoadWeb test (`road_web.cpp` x1)
    // ------------------------------------------------------------------------

    #[test]
    fn test_roads_merge_data_appends_and_shifts_indices() {
        let mut roads = RoadNetwork::new();
        // Existing network: 2 crossings, 3 nodes.
        roads.crossings.push(RoadCrossing::default());
        roads.crossings.push(RoadCrossing::default());
        roads.nodes.push(RoadNode::default());
        roads.nodes.push(RoadNode::default());
        roads.nodes.push(RoadNode::default());

        // Encode an incoming road.bin chunk with 1 crossing and 2 nodes.
        let mut chunk_bytes = Vec::new();
        chunk_bytes.extend_from_slice(&ROAD_VERSION.to_le_bytes());
        chunk_bytes.extend_from_slice(&1_i32.to_le_bytes());
        let incoming_crossing = RoadCrossing {
            pos: Vec3::new(100.0, 0.0, 200.0),
            semaphore: true,
            speed: 13.3,
            conns: [NEARNODE_FLAG, 0, NEARNODE_FLAG | 1, NEARNODE_NONE],
            lanes: [RoadLanes::default(); ROAD_CROSSING_CONNS],
        };
        let before = chunk_bytes.len();
        incoming_crossing.write_to_vec(&mut chunk_bytes);
        assert_eq!(chunk_bytes.len() - before, ROAD_CROSSING_DISK_SIZE);

        chunk_bytes.extend_from_slice(&2_i32.to_le_bytes());
        let n0 = RoadNode {
            pos: Vec3::new(105.0, 0.0, 200.0),
            speed: 13.3,
            conns: [0, NEARNODE_FLAG | 1],
            cross0: 0,
            cross1: 0,
        };
        let n1 = RoadNode {
            pos: Vec3::new(110.0, 0.0, 200.0),
            speed: 13.3,
            conns: [NEARNODE_FLAG, 0],
            cross0: 0,
            cross1: 0,
        };
        let n_before = chunk_bytes.len();
        n0.write_to_vec(&mut chunk_bytes);
        assert_eq!(chunk_bytes.len() - n_before, ROAD_NODE_DISK_SIZE);
        n1.write_to_vec(&mut chunk_bytes);

        let mut reader = ChunkReader::new(&chunk_bytes);
        assert!(roads.merge_data(&mut reader));
        assert_eq!(roads.crossings.len(), 3);
        assert_eq!(roads.nodes.len(), 5);

        // Appended crossing conns shifted:
        // NEARNODE_FLAG | 0 -> +3 = NEARNODE_FLAG | 3
        // 0 -> +2 = 2
        // NEARNODE_FLAG | 1 -> +3 = NEARNODE_FLAG | 4
        // NEARNODE_NONE (0xffff, has NEARNODE_FLAG) -> wrapping_add(3) = 2
        let merged_c = roads.crossings[2];
        assert!(merged_c.semaphore);
        assert_eq!(merged_c.conns[0], NEARNODE_FLAG | 3);
        assert_eq!(merged_c.conns[1], 2);
        assert_eq!(merged_c.conns[2], NEARNODE_FLAG | 4);
        assert_eq!(merged_c.conns[3], NEARNODE_NONE.wrapping_add(3));

        // Appended node conns shifted:
        assert_eq!(roads.nodes[3].conns, [2, NEARNODE_FLAG | 4]);
        assert_eq!(roads.nodes[4].conns, [NEARNODE_FLAG | 3, 2]);

        // Bad version rejected.
        let bad_ver = 1_i32.to_le_bytes();
        let mut bad_reader = ChunkReader::new(&bad_ver);
        assert!(!roads.merge_data(&mut bad_reader));
    }

    // ------------------------------------------------------------------------
    // Checkpoint callback tests (`jp_ai_checkpoints.cpp` x5)
    // ------------------------------------------------------------------------

    #[test]
    fn test_checkpoint_search_callbacks_all_five() {
        let mut web = WebPath::new(8);
        let n0 = web.add_node(0.0, 0.0, 0.0, WEBF_PEDESTRIAN);
        let n1 = web.add_node(10.0, 0.0, 0.0, WEBF_PEDESTRIAN);
        let n2 = web.add_node(20.0, 0.0, 0.0, WEBF_PEDESTRIAN);
        web.create_connect(n0, n1);
        web.create_connect(n1, n2);

        // 1. fxForwardShortest (0x004f8a00)
        let mut wf = AiWayfindState {
            to: Vec3::new(0.0, 0.0, 0.0),
            run_dist_sq: 50.0,
            ..AiWayfindState::default()
        };
        // dist to (10,0,0) = 100 > 50 => mult = 1 + (100 - 50)*0.5 = 26, cost = 10 => 260.
        let c_fwd = fx_forward_shortest(&web, &mut wf, 0, 1, 0);
        assert!(approx_eq(c_fwd, 260.0, 1e-4));
        assert!(approx_eq(wf.run_dist_sq, 100.0, 1e-4));

        // 2. fxRunawayEndFuncV1 (0x004f8af0)
        wf.from = Vec3::ZERO;
        wf.run_dist_sq = 150.0;
        assert_eq!(fx_runaway_end_func_v1(&web, &mut wf, 1), 0); // 100 <= 150
        assert_eq!(fx_runaway_end_func_v1(&web, &mut wf, 2), 1); // 400 > 150
        assert_eq!(wf.found_pos, Vec3::new(20.0, 0.0, 0.0));

        // 3. fxRunawayFuncV1 (0x004f8ba0)
        wf.dir = Vec3::new(1.0, 0.0, 0.0); // moving along +X: dot=1, t=1, cost*1 = 10
        assert!(approx_eq(fx_runaway_func_v1(&web, &wf, 0, 1, 0), 10.0, 1e-4));
        wf.dir = Vec3::new(-1.0, 0.0, 0.0); // opposite: dot=-1, t=3, cost*9 = 90
        assert!(approx_eq(fx_runaway_func_v1(&web, &wf, 0, 1, 0), 90.0, 1e-4));

        // 4. fxForward2EndFuncV1 (0x004f8da0)
        wf.forward_state = 0;
        assert_eq!(fx_forward2_end_func_v1(&wf, 0), 0);
        wf.forward_state = 1;
        assert_eq!(fx_forward2_end_func_v1(&wf, 0), 3);
        wf.forward_state = 2;
        assert_eq!(fx_forward2_end_func_v1(&wf, 0), 1);
        wf.forward_state = 99;
        assert_eq!(fx_forward2_end_func_v1(&wf, 0), 0);

        // 5. fxForward2FuncV1 (0x004f8dc0)
        // Branch A: to == last && first != last && from != first
        wf.to = Vec3::new(20.0, 0.0, 0.0);
        wf.target_node = 0;
        wf.target_node2 = 2;
        let res_a = fx_forward2_func_v1(&web, &mut wf, 1, 2, 1);
        assert_eq!(wf.forward_state, 2);
        assert!(approx_eq(res_a, 10.0, 1e-4));

        // Branch B: to == first
        wf.to = Vec3::new(0.0, 0.0, 0.0);
        let res_b = fx_forward2_func_v1(&web, &mut wf, 1, 0, 0);
        assert_eq!(wf.forward_state, 2);
        assert!(approx_eq(res_b, 10.0, 1e-4));

        // Branch C1: moving farther from target => 666666 and forward_state = 1
        wf.target_node = -1;
        wf.target_node2 = -1;
        wf.to = Vec3::ZERO;
        wf.min_dist = 4.0;
        let res_far = fx_forward2_func_v1(&web, &mut wf, 0, 1, 0);
        assert_eq!(wf.forward_state, 1);
        assert!(approx_eq(res_far, 666_666.0, 1e-2));
        assert_eq!(wf.found_pos, Vec3::ZERO);

        // Branch C2: within min_dist => conn distance and forward_state = 2
        wf.to = Vec3::new(11.0, 0.0, 0.0);
        wf.min_dist = 2.0;
        let res_near = fx_forward2_func_v1(&web, &mut wf, 0, 1, 0);
        assert_eq!(wf.forward_state, 2);
        assert!(approx_eq(res_near, 10.0, 1e-4));

        // Branch C3: normal steering penalty
        wf.to = Vec3::new(100.0, 0.0, 0.0);
        wf.min_dist = 1.0;
        wf.dir = Vec3::new(1.0, 0.0, 0.0);
        let res_step = fx_forward2_func_v1(&web, &mut wf, 0, 1, 0);
        assert_eq!(wf.forward_state, 0);
        assert!(approx_eq(res_step, 10.0, 1e-4));
    }

    // ------------------------------------------------------------------------
    // Mock Host for C_entity tests (`jp_ai_entity.cpp` x10, `jp_ai_entity.h` x1)
    // ------------------------------------------------------------------------

    #[derive(Default)]
    struct MockHost {
        time: u32,
        rnd_val: u32,
        ready: bool,
        human_init_ok: bool,
        human_load_ok: bool,
        program_load_ok: bool,
        human_coll_ret: bool,
        frames_on: BTreeMap<u32, bool>,
        frame_world_pos: BTreeMap<u32, Vec3>,
        frame_world_dir: BTreeMap<u32, Vec3>,
        frame_pos: BTreeMap<u32, Vec3>,
        frame_dir: BTreeMap<u32, Vec3>,
        child_frames: BTreeMap<(u32, String), FrameId>,
        frame_bboxes: BTreeMap<u32, BoundBox>,
        actors: BTreeMap<u32, ActorSummary>,
        active: Vec<ActorSummary>,
        player: Option<ActorId>,
        events_present: BTreeMap<i32, i32>,
        police_by_id: BTreeMap<u32, PoliceActionSnapshot>,
        police_by_officer: BTreeMap<u32, PoliceActionSnapshot>,
        fight_party: Option<FightPartySnapshot>,
        car_owners: BTreeMap<(u32, i32), ActorSummary>,
        car_speeds: BTreeMap<u32, f32>,
        car_seats: BTreeMap<u32, usize>,
        can_enter: BTreeMap<(u32, i32), bool>,
        car_placements: BTreeMap<(u32, i32), (Vec3, Vec3)>,
        sledovacka_statuses: BTreeMap<u32, i32>,
        door_states: BTreeMap<u32, i32>,
        rail_in_station: BTreeMap<u32, bool>,
        dabing_speaking: BTreeMap<i32, bool>,
        next_channel: i32,
        box_dests: BTreeMap<i32, FrameId>,
        telephones: usize,
        web: WebPath,
        wayfind_corner_ok: bool,
        wayfind_path_ok: bool,
        static_line_hit: bool,
        dyn_colls: Vec<DynamicCollOwner>,
        col_hierarchy_hit: bool,
        suspect_wanted: bool,
        locked_substates: Vec<u32>,
        next_group_id: u32,
        log: Vec<String>,
    }

    impl MockHost {
        fn new() -> Self {
            Self {
                ready: true,
                human_init_ok: true,
                human_load_ok: true,
                program_load_ok: true,
                human_coll_ret: true,
                next_channel: 3,
                next_group_id: 1,
                ..Self::default()
            }
        }
    }

    impl EntityHost for MockHost {
        fn game_time(&self) -> u32 {
            self.time
        }
        fn rnd(&mut self, max: u32) -> u32 {
            if max == 0 {
                0
            } else {
                self.rnd_val % max
            }
        }
        fn human_init(&mut self, actor: ActorId, frame: Option<FrameId>) -> bool {
            self.log.push(format!("human_init:{}:{:?}", actor.0, frame));
            self.human_init_ok
        }
        fn human_game_init(&mut self, actor: ActorId) {
            self.log.push(format!("human_game_init:{}", actor.0));
        }
        fn program_init(&mut self, actor: ActorId) {
            self.log.push(format!("program_init:{}", actor.0));
        }
        fn human_load_data(&mut self, chunk: &mut ChunkReader<'_>) -> bool {
            let _ = chunk.read_u32();
            self.human_load_ok
        }
        fn program_load_source_code(&mut self, chunk: &mut ChunkReader<'_>) -> bool {
            let _ = chunk.read_u32();
            self.program_load_ok
        }
        fn human_collision(&mut self, actor: ActorId, info: &EntityCollisionInfo) -> bool {
            self.log
                .push(format!("human_collision:{}:{:.1}", actor.0, info.force));
            self.human_coll_ret
        }
        fn human_hit(&mut self, actor: ActorId, info: &EntityHitInfo) -> bool {
            self.log
                .push(format!("human_hit:{}:{:.1}", actor.0, info.damage));
            true
        }
        fn human_ai(&mut self, actor: ActorId, time: u32) {
            self.log.push(format!("human_ai:{}:{time}", actor.0));
        }
        fn human_update(&mut self, actor: ActorId, time: u32) {
            self.log.push(format!("human_update:{}:{time}", actor.0));
        }
        fn human_death(&mut self, actor: ActorId) {
            self.log.push(format!("human_death:{}", actor.0));
        }
        fn program_process(&mut self, actor: ActorId, time: u32) {
            self.log.push(format!("program_process:{}:{time}", actor.0));
        }
        fn call_process(&mut self, actor: ActorId, time: u32) {
            self.log.push(format!("call_process:{}:{time}", actor.0));
        }
        fn frame_dir(&self, frame: Option<FrameId>) -> Vec3 {
            frame
                .and_then(|f| self.frame_dir.get(&f.0).copied())
                .unwrap_or(Vec3::new(0.0, 0.0, 1.0))
        }
        fn frame_pos(&self, frame: Option<FrameId>) -> Vec3 {
            frame
                .and_then(|f| self.frame_pos.get(&f.0).copied())
                .unwrap_or(Vec3::ZERO)
        }
        fn frame_world_pos(&self, frame: Option<FrameId>) -> Vec3 {
            frame
                .and_then(|f| self.frame_world_pos.get(&f.0).copied())
                .unwrap_or(Vec3::ZERO)
        }
        fn frame_world_dir(&self, frame: Option<FrameId>) -> Vec3 {
            frame
                .and_then(|f| self.frame_world_dir.get(&f.0).copied())
                .unwrap_or(Vec3::new(0.0, 0.0, 1.0))
        }
        fn frame_world_dir_xyz(&self, frame: Option<FrameId>) -> Vec3 {
            self.frame_world_dir(frame)
        }
        fn frame_is_on(&self, frame: FrameId) -> bool {
            self.frames_on.get(&frame.0).copied().unwrap_or(true)
        }
        fn find_child_frame(&self, frame: Option<FrameId>, name: &str) -> Option<FrameId> {
            let fid = frame?;
            self.child_frames.get(&(fid.0, name.to_string())).copied()
        }
        fn frame_hr_bound_box(&self, frame: FrameId) -> BoundBox {
            self.frame_bboxes
                .get(&frame.0)
                .copied()
                .unwrap_or_default()
        }
        fn actor_summary(&self, actor: ActorId) -> Option<ActorSummary> {
            self.actors.get(&actor.0).copied()
        }
        fn active_actors(&self) -> Vec<ActorSummary> {
            self.active.clone()
        }
        fn player_actor(&self) -> Option<ActorId> {
            self.player
        }
        fn is_ready(&self, _actor: ActorId) -> bool {
            self.ready
        }
        fn do_breath(&mut self, actor: ActorId) {
            self.log.push(format!("do_breath:{}", actor.0));
        }
        fn do_crouched(&mut self, actor: ActorId, crouch: bool) {
            self.log.push(format!("do_crouched:{}:{crouch}", actor.0));
        }
        fn do_aimed(&mut self, actor: ActorId, aim: bool) {
            self.log.push(format!("do_aimed:{}:{aim}", actor.0));
        }
        fn go_front(&mut self, actor: ActorId, run: bool) {
            self.log.push(format!("go_front:{}:{run}", actor.0));
        }
        fn turn_turn(&mut self, actor: ActorId) {
            self.log.push(format!("turn_turn:{}", actor.0));
        }
        fn pose_null_rotate(&mut self, actor: ActorId) {
            self.log.push(format!("pose_null_rotate:{}", actor.0));
        }
        fn set_can_have_big_weapon(&mut self, actor: ActorId, can: bool) {
            self.log.push(format!("big_weapon:{}:{can}", actor.0));
        }
        fn do_climb_in_car_lr(&mut self, actor: ActorId) {
            self.log.push(format!("climb_lr:{}", actor.0));
        }
        fn use_actor(&mut self, actor: ActorId, target: ActorId, how: i32, seat: i32) {
            self.log
                .push(format!("use_actor:{}:{}:{how}:{seat}", actor.0, target.0));
        }
        fn human_look_to(&mut self, _actor: ActorId, _target: Vec3, _time: u32) -> bool {
            false
        }
        fn set_anim(&mut self, actor: ActorId, anim: &str, simple: bool) -> u32 {
            self.log.push(format!("set_anim:{}:{anim}:{simple}", actor.0));
            1250
        }
        fn do_fucking_box(&mut self, actor: ActorId, frame: Option<FrameId>) -> bool {
            self.log.push(format!("box:{}:{:?}", actor.0, frame));
            true
        }
        fn is_event_id(&self, _actor: ActorId, event_id: i32) -> Option<i32> {
            self.events_present.get(&event_id).copied()
        }
        fn set_event(&mut self, actor: ActorId, event_id: i32) {
            self.log.push(format!("set_event:{}:{event_id}", actor.0));
        }
        fn next_command(&mut self, actor: ActorId, label: Option<&str>) -> Option<usize> {
            if let Some(l) = label {
                self.log.push(format!("jump:{}:{l}", actor.0));
            }
            None
        }
        fn add_using_object(&mut self, actor: ActorId, obj: &EntityUsingObject) {
            self.log
                .push(format!("add_uo:{}:{}", actor.0, obj.ammo_loaded));
        }
        fn entity_event(
            &mut self,
            actor: ActorId,
            sender: ActorId,
            event_id: u32,
            data: Option<f32>,
        ) {
            self.log.push(format!(
                "event:{}:{}:{event_id}:{:?}",
                actor.0, sender.0, data
            ));
        }
        fn entity_sniff_blob(&mut self, actor: ActorId, target: ActorId) {
            self.log.push(format!("sniff:{}:{}", actor.0, target.0));
        }
        fn entity_invalidate_actor(&mut self, other_entity: ActorId, target: ActorId) {
            self.log
                .push(format!("ent_inv:{}:{}", other_entity.0, target.0));
        }
        fn logs_tick(&mut self, _actor: ActorId) {}
        fn vis_logs_tick(&mut self, _actor: ActorId) {}
        fn sound_arena_get_sounds(&mut self, _actor: ActorId) {}
        fn script_tick(&mut self, actor: ActorId, time: u32) {
            self.log.push(format!("script_tick:{}:{time}", actor.0));
        }
        fn script_switch(&mut self, actor: ActorId) {
            self.log.push(format!("script_switch:{}", actor.0));
        }
        fn actions_tick(&mut self, actor: ActorId, time: u32) {
            self.log.push(format!("actions_tick:{}:{time}", actor.0));
        }
        fn talkman_tick(&mut self, _actor: ActorId) {}
        fn talkman_say(&mut self, actor: ActorId, req: &TalkSayRequest) {
            self.log
                .push(format!("talkman_say:{}:{}", actor.0, req.speech_type));
        }
        fn tick_ghost(&mut self, _actor: ActorId, _now: u32) {}
        fn beware_cross_fire(&mut self, actor: ActorId, _now: u32) {
            self.log.push(format!("beware_cross_fire:{}", actor.0));
        }
        fn weapon_choose(&mut self, _actor: ActorId) {}
        fn weapon_get_best_range(&self, _actor: ActorId) -> f32 {
            15.0
        }
        fn force_ai(&mut self, actor: ActorId, state: u32, substate: i32, param: f32) {
            self.log
                .push(format!("force_ai:{}:{state}:{substate}:{param:.1}", actor.0));
        }
        fn state_switcher(&mut self, actor: ActorId) {
            self.log.push(format!("state_switcher:{}", actor.0));
        }
        fn spawn_police(&mut self, actor: ActorId, req: &SpawnPoliceRequest) {
            self.log.push(format!(
                "spawn_police:{}:{}:{}",
                actor.0, req.substate, req.action_mode
            ));
        }
        fn fight_modes_tick(&mut self, actor: ActorId, enemy: ActorId, _inputs: [f32; 4]) {
            self.log
                .push(format!("fight_modes_tick:{}:{}", actor.0, enemy.0));
        }
        fn fight_modes_force_mode(&mut self, actor: ActorId, mode: u32, target: Option<ActorId>) {
            self.log
                .push(format!("fight_modes_force:{}:{mode}:{:?}", actor.0, target));
        }
        fn lock_substate(&mut self, actor: ActorId, lock: SubstateLock, lock_state: bool) {
            self.locked_substates.push(lock.state);
            self.log.push(format!(
                "lock_sub:{}:{}:{}:{lock_state}",
                actor.0, lock.state, lock.substate
            ));
        }
        fn unlock_substate(&mut self, actor: ActorId, state: u32) {
            self.log.push(format!("unlock_sub:{}:{state}", actor.0));
        }
        fn has_locked_substate(&self, _actor: ActorId, state: u32) -> bool {
            self.locked_substates.contains(&state)
        }
        fn fight_join_party(&mut self, actor: ActorId, target: ActorId) {
            self.log.push(format!("join_party:{}:{}", actor.0, target.0));
        }
        fn fight_leave_party(&mut self, actor: ActorId, target: Option<ActorId>) {
            self.log
                .push(format!("leave_party:{}:{:?}", actor.0, target));
        }
        fn fight_get_party(&self, _actor: ActorId, _target: ActorId) -> Option<FightPartySnapshot> {
            self.fight_party
        }
        fn fight_invalidate(&mut self, actor: ActorId) {
            self.log.push(format!("fight_inv:{}", actor.0));
        }
        fn follow_add(&mut self, follower: ActorId, leader: ActorId, pos: Option<Vec3>) {
            self.log
                .push(format!("follow_add:{}:{}:{:?}", follower.0, leader.0, pos));
        }
        fn follow_event(&mut self, event: u32, actor: ActorId) {
            self.log.push(format!("follow_event:{event}:{}", actor.0));
        }
        fn follow_invalidate(&mut self, actor: ActorId) {
            self.log.push(format!("follow_inv:{}", actor.0));
        }
        fn groups_new_group(&mut self) -> u32 {
            let id = self.next_group_id;
            self.next_group_id += 1;
            id
        }
        fn groups_add_member(&mut self, group_id: u32, entity: ActorId, role: u32) {
            self.log
                .push(format!("grp_add:{group_id}:{}:{role}", entity.0));
        }
        fn groups_del_member(&mut self, group_id: u32, entity: ActorId) -> bool {
            self.log.push(format!("grp_del:{group_id}:{}", entity.0));
            true
        }
        fn groups_add_car(&mut self, group_id: u32, car: ActorId, factor: f32) {
            self.log
                .push(format!("grp_add_car:{group_id}:{}:{factor:.2}", car.0));
        }
        fn groups_under_attack(
            &mut self,
            group_id: u32,
            entity: ActorId,
            attacker: ActorId,
            dmg: f32,
        ) {
            self.log.push(format!(
                "grp_ua:{group_id}:{}:{}:{dmg:.1}",
                entity.0, attacker.0
            ));
        }
        fn groups_invalidate_actor(&mut self, actor: ActorId) {
            self.log.push(format!("grp_inv:{}", actor.0));
        }
        fn police_get_action_by_id(&self, action_id: u32) -> Option<PoliceActionSnapshot> {
            self.police_by_id.get(&action_id).copied()
        }
        fn police_get_action_by_officer(&self, officer: ActorId) -> Option<PoliceActionSnapshot> {
            self.police_by_officer.get(&officer.0).copied()
        }
        fn police_set_action_flags(&mut self, action_id: u32, flags: i32) {
            if let Some(a) = self.police_by_id.get_mut(&action_id) {
                a.flags = flags;
            }
        }
        fn police_abandon_car(&mut self, action_id: u32, quiet: bool) {
            self.log.push(format!("police_abandon:{action_id}:{quiet}"));
        }
        fn police_restart_action(&mut self, action_id: u32) {
            self.log.push(format!("police_restart:{action_id}"));
        }
        fn police_suspect_moved(&mut self, suspect: ActorId, _car: Option<ActorId>, force: bool) {
            self.log
                .push(format!("police_moved:{}:{force}", suspect.0));
        }
        fn police_escalate_kill(&mut self, suspect: ActorId) {
            self.log.push(format!("police_kill:{}", suspect.0));
        }
        fn police_escalate_arrest(&mut self, suspect: ActorId) {
            self.log.push(format!("police_arrest:{}", suspect.0));
        }
        fn police_start_arrest(&mut self, suspect: ActorId, officer: ActorId) {
            self.log
                .push(format!("police_start_arrest:{}:{}", suspect.0, officer.0));
        }
        fn police_invalidate_actor(&mut self, actor: ActorId) {
            self.log.push(format!("police_inv:{}", actor.0));
        }
        fn shvestky_suspect_wanted(&self, _suspect: ActorId) -> bool {
            self.suspect_wanted
        }
        fn car_get_owner(&self, car: ActorId, seat: i32) -> Option<ActorSummary> {
            self.car_owners.get(&(car.0, seat)).copied()
        }
        fn car_get_speed(&self, car: ActorId) -> f32 {
            self.car_speeds.get(&car.0).copied().unwrap_or(0.0)
        }
        fn car_seat_count(&self, car: ActorId) -> usize {
            self.car_seats.get(&car.0).copied().unwrap_or(4)
        }
        fn can_enter_car(&self, _actor: ActorId, car: ActorId, seat: i32) -> bool {
            self.can_enter.get(&(car.0, seat)).copied().unwrap_or(true)
        }
        fn car_seat_placement(&self, car: ActorId, seat: i32) -> Option<(Vec3, Vec3)> {
            self.car_placements.get(&(car.0, seat)).copied()
        }
        fn car_set_driver(&mut self, car: ActorId, on: bool) {
            self.log.push(format!("car_set_driver:{}:{on}", car.0));
        }
        fn sledovacka_add_hunt(&mut self, req: &CarHuntRequest) {
            self.log.push(format!(
                "sled_hunt:{}:{}:{:.2}",
                req.hunter.0, req.target.0, req.factor
            ));
        }
        fn sledovacka_add_escape(&mut self, req: &CarEscapeRequest) {
            self.log
                .push(format!("sled_escape:{}:{}", req.escaper.0, req.target.0));
        }
        fn sledovacka_add_moveto(&mut self, req: &CarMoveToRequest) {
            self.log
                .push(format!("sled_moveto:{}:{}", req.mover.0, req.back));
        }
        fn sledovacka_status(&self, car: ActorId) -> i32 {
            self.sledovacka_statuses.get(&car.0).copied().unwrap_or(0)
        }
        fn sledovacka_remove_car(&mut self, car: ActorId) {
            self.log.push(format!("sled_remove:{}", car.0));
        }
        fn door_state(&self, door: ActorId) -> i32 {
            self.door_states.get(&door.0).copied().unwrap_or(DOOR_STATE_OPEN)
        }
        fn detector_use(&mut self, detector: ActorId) {
            self.log.push(format!("detector_use:{}", detector.0));
        }
        fn railway_is_in_station(&self, rail: ActorId) -> bool {
            self.rail_in_station.get(&rail.0).copied().unwrap_or(false)
        }
        fn railway_is_metro(&self, _rail: ActorId) -> bool {
            false
        }
        fn railway_lock(&mut self, rail: ActorId) {
            self.log.push(format!("rail_lock:{}", rail.0));
        }
        fn railway_unlock(&mut self, rail: ActorId) {
            self.log.push(format!("rail_unlock:{}", rail.0));
        }
        fn railway_outer_entry(&self, _rail: ActorId, _pos: Vec3) -> (Vec3, Vec3) {
            (Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0))
        }
        fn railway_inner_entry(&self, _rail: ActorId, _pos: Vec3) -> (Vec3, Vec3) {
            (Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0))
        }
        fn dabing_get_free_channel(&mut self) -> i32 {
            let c = self.next_channel;
            self.next_channel += 1;
            c
        }
        fn dabing_speak(&mut self, channel: i32, actor: ActorId, speech: u32, kind: u32) {
            self.log
                .push(format!("speak:{channel}:{}:{speech}:{kind}", actor.0));
        }
        fn dabing_is_speaking(&self, channel: i32) -> bool {
            self.dabing_speaking.get(&channel).copied().unwrap_or(false)
        }
        fn game_add_human_talk(&mut self, actor: ActorId, channel: i32) {
            self.log.push(format!("add_talk:{}:{channel}", actor.0));
        }
        fn game_del_human_talk(&mut self, channel: i32) {
            self.log.push(format!("del_talk:{channel}"));
        }
        fn box_get_enemy_dest(&self, _actor: ActorId, index: i32) -> Option<FrameId> {
            self.box_dests.get(&index).copied()
        }
        fn box_take_commit(&mut self, dest: FrameId) {
            self.log.push(format!("box_take_commit:{}", dest.0));
        }
        fn box_put_commit(&mut self, carried: FrameId, dest: FrameId) {
            self.log
                .push(format!("box_put_commit:{}:{}", carried.0, dest.0));
        }
        fn telephones_count(&self) -> usize {
            self.telephones
        }
        fn indicators_add_flags(&mut self, flags: u32) {
            self.log.push(format!("ind_flags:{flags:#x}"));
        }
        fn indicators_set_symbol(&mut self, symbol: i32, alpha: f32) {
            self.log.push(format!("ind_sym:{symbol}:{alpha:.1}"));
        }
        fn web_find_node_id(&self, id: u16) -> i32 {
            self.web.find_node_id(id)
        }
        fn web_node_pos(&self, index: usize) -> Option<Vec3> {
            self.web.nodes.get(index).map(|n| n.pos)
        }
        fn web_block_node(&mut self, index: usize) {
            let idx_u16 = index as u16;
            for node in &mut self.web.nodes {
                for conn in &mut node.conns {
                    if conn.node == idx_u16 {
                        conn.flags |= WEBF_BLOCKED;
                    }
                }
            }
            if let Some(n) = self.web.nodes.get_mut(index) {
                n.flags |= WEBF_BLOCKED;
            }
        }
        fn wayfind_corner_near(&mut self, _pos_a: Vec3, _pos_b: Vec3, _mode: u32) -> bool {
            self.wayfind_corner_ok
        }
        fn wayfind_shortest(&mut self, _from: Vec3, _to: Vec3, _mode: i32) -> bool {
            true
        }
        fn wayfind_has_optimal_path(
            &mut self,
            _actor: ActorId,
            _start: Vec3,
            _delay_test: bool,
        ) -> bool {
            self.wayfind_path_ok
        }
        fn clear_entity_path(&mut self, actor: ActorId) {
            self.log.push(format!("clear_path:{}", actor.0));
        }
        fn test_line_static(&self, _origin: Vec3, _delta: Vec3) -> bool {
            self.static_line_hit
        }
        fn find_dynamic_colls_in_line(
            &self,
            _origin: Vec3,
            _delta: Vec3,
            _flags: u32,
        ) -> Vec<DynamicCollOwner> {
            self.dyn_colls.clone()
        }
        fn test_col_hierarchy(&self, _origin: Vec3, _delta: Vec3, _frame: FrameId) -> bool {
            self.col_hierarchy_hit
        }
    }

    #[test]
    fn test_dot_product_and_entity_get_program() {
        // DotProduct (0x00523370)
        assert!(approx_eq(
            dot_product(Vec3::new(1.0, 2.0, 3.0), Vec3::new(4.0, -5.0, 6.0)),
            12.0,
            1e-6
        ));

        // C_entity::GetProgram (0x0051b020)
        let mut ent = EntityCore::new(ActorId(7));
        assert!(ent.get_program().is_empty());
        ent.get_program_mut().push(EntityInstruction {
            command: CMD_ENTITY_STOP,
            params: EntityCommandParams::None,
        });
        assert_eq!(ent.get_program().len(), 1);
        assert_eq!(ent.get_program()[0].command, CMD_ENTITY_STOP);
    }

    #[test]
    fn test_entity_init_game_init_load_data_collision() {
        let mut host = MockHost::new();
        host.time = 5000;
        host.rnd_val = 250;
        host.events_present.insert(EVENT_USE_AB, 42);
        host.events_present.insert(EVENT_HIT_FROM_PLAYER, 0);
        host.child_frames
            .insert((10, "neck".to_string()), FrameId(11));
        host.frame_dir.insert(10, Vec3::new(1.0, 0.0, 0.0));

        let mut ent = EntityCore::new(ActorId(1));
        ent.human_type = HUMAN_TYPE_POLICE;

        // C_entity::Init (0x00507470)
        assert!(ent.init(Some(FrameId(10)), &mut host));
        assert_eq!(ent.program_actor_id, Some(ActorId(1)));
        assert_eq!(ent.frame_id, Some(FrameId(10)));

        // C_entity::GameInit (0x005074d0)
        ent.game_init(&mut host);
        assert_eq!(ent.faction, ENTITY_FACTION_POLICE);
        assert_eq!(ent.script_flags, ESCRIPTF_STOPPED);
        assert_eq!(ent.ai_flags, ENTITYF_NORETURNFROMPANIC);
        assert_eq!(ent.human_flags & HUMANF_EVENT_HIT_FROM_PLAYER, HUMANF_EVENT_HIT_FROM_PLAYER);
        assert_eq!(ent.neck_frame, Some(FrameId(11)));
        assert_eq!(ent.using_object.item_id, GAMEITEM_SPECIAL_ACTION);
        assert_eq!(ent.using_object.ammo_loaded, 42);
        assert!(approx_eq(ent.using_object.radius_sq, 0.7, 1e-6));
        assert_eq!(ent.burst_end_time, 5000 + 250 + 2000);
        assert_eq!(ent.pause_end_time, ent.burst_end_time + 250 + 1000);
        assert_eq!(ent.locked_state, ENTITY_STATE_NONE);
        assert_eq!(ent.look_pos, Vec3::new(1.0, 0.0, 0.0));

        // C_entity::LoadData (0x00507e20)
        let mut data = Vec::new();
        data.extend_from_slice(&0_u32.to_le_bytes()); // human payload
        data.push(1_u8); // entity version byte
        data.extend_from_slice(&0_u32.to_le_bytes()); // program payload
        let mut reader = ChunkReader::new(&data);
        assert!(ent.load_data(&mut reader, &mut host));
        assert_eq!(ent.last_loaded_version, 1);

        // C_entity::Collision (0x00507ec0)
        let coll = EntityCollisionInfo {
            other: Some(ActorId(2)),
            v1: Vec3::ZERO,
            v2: Vec3::new(0.0, 1.0, 0.0),
            v3: Vec3::ZERO,
            force: 12.5,
            frame: None,
        };
        assert!(ent.collision(&coll, &mut host));
        assert!(host.log.iter().any(|l| l == "human_collision:1:12.5"));
    }

    #[test]
    fn test_entity_hit_friendly_police_and_car_escalation() {
        let mut host = MockHost::new();
        let mut ent = EntityCore::new(ActorId(10));
        ent.faction = ENTITY_FACTION_POLICE;
        ent.police_action_id = 77;
        ent.ghost.actors.push(ActorId(99));

        // Friend hit is ignored (returns true without ENTITY_EVENT_ATTACKED).
        ent.logs.entries.push(CharacterLog {
            character: ActorId(20),
            relation: LOGREL_FRIEND,
            ..CharacterLog::default()
        });
        let hit_friend = EntityHitInfo {
            hit_type: 0,
            v1: Vec3::ZERO,
            v2: Vec3::ZERO,
            v3: Vec3::ZERO,
            damage: 15.0,
            attacker: Some(ActorSummary {
                id: ActorId(20),
                actor_type: ACTOR_ENTITY,
                faction: Some(ENTITY_FACTION_POLICE),
                frame: None,
                car: None,
            }),
            part: 5,
            frame: None,
        };
        assert!(ent.hit(&hit_friend, &mut host));
        assert!(ent.ghost.actors.is_empty());
        assert!(!host.log.iter().any(|l| l.starts_with("event:10:20:")));

        // Police suspect hit escalates to kill!
        host.police_by_id.insert(
            77,
            PoliceActionSnapshot {
                id: 77,
                state: POLICEACT_FINE_FOOT,
                flags: 0,
                last_seen: 0,
                car: None,
                suspect: Some(ActorId(2)),
                suspect_car: None,
                on_foot: true,
                member_index: 0,
            },
        );
        let hit_player = EntityHitInfo {
            attacker: Some(ActorSummary {
                id: ActorId(2),
                actor_type: ACTOR_PLAYER,
                faction: Some(ENTITY_FACTION_FRIEND),
                frame: None,
                car: None,
            }),
            ..hit_friend
        };
        assert!(ent.hit(&hit_player, &mut host));
        assert!(host.log.iter().any(|l| l == "police_kill:2"));

        // Car hit by suspect with damage > 27.3 escalates to arrest!
        host.car_owners.insert(
            (50, 0),
            ActorSummary {
                id: ActorId(2),
                actor_type: ACTOR_PLAYER,
                faction: Some(ENTITY_FACTION_FRIEND),
                frame: None,
                car: Some(ActorId(50)),
            },
        );
        let hit_car = EntityHitInfo {
            damage: 30.0,
            attacker: Some(ActorSummary {
                id: ActorId(50),
                actor_type: ACTOR_CAR,
                faction: None,
                frame: None,
                car: None,
            }),
            ..hit_friend
        };
        assert!(ent.hit(&hit_car, &mut host));
        assert!(host.log.iter().any(|l| l == "police_arrest:2"));
    }

    #[test]
    fn test_entity_ai_states_script_fight_panic_hostile_police() {
        let mut host = MockHost::new();
        host.time = 1000;
        let mut ent = EntityCore::new(ActorId(5));
        ent.frame_id = Some(FrameId(50));
        ent.neck_frame = Some(FrameId(51));
        host.frame_world_dir.insert(51, Vec3::new(0.0, 0.0, -1.0));
        host.frame_world_pos.insert(51, Vec3::new(1.0, 2.0, 3.0));

        // 1. Stopped/Blocked early return
        ent.ai_state = ENTITY_STATE_STOPPED;
        ent.ai(16, &mut host);
        assert_eq!(ent.head_pos, Vec3::new(1.0, 2.0, 3.0));
        assert!(host.log.iter().any(|l| l == "do_breath:5"));
        assert!(!host.log.iter().any(|l| l.starts_with("state_switcher:")));

        // 2. Script sleep skips StateSwitcher
        host.log.clear();
        ent.ai_state = ENTITY_STATE_SCRIPT;
        ent.ai_substate = ENTITY_SUB_SLEEP;
        ent.ai(16, &mut host);
        assert!(host.log.iter().any(|l| l == "call_process:5:16"));
        assert!(!host.log.iter().any(|l| l.starts_with("state_switcher:")));

        // 3. Fight Guard creates CrouchFight with fallback 6.0 and forces mode 1
        host.log.clear();
        ent.ai_state = ENTITY_STATE_FIGHT;
        ent.ai_substate = ENTITY_SUB_FIGHT_GUARD;
        ent.fight_target = Some(ActorId(99));
        ent.ai_state_param = 0.0;
        ent.ai(16, &mut host);
        assert_eq!(ent.party_target, Some(ActorId(99)));
        assert!(matches!(
            ent.action_manager.get_base_job(),
            Some(EntityAction {
                action_type: AIACTION_CROUCHFIGHT,
                payload: ActionPayload::CrouchFight { range, flags, .. },
                ..
            }) if approx_eq(*range, 6.0, 1e-5) && *flags == CROUCHFIGHTF_GUARD
        ));
        assert!(host.log.iter().any(|l| l == "state_switcher:5"));

        // 4. Panic Runaway schedules RunawayDist and speaks type 10
        host.log.clear();
        ent.ai_state = ENTITY_STATE_PANIC;
        ent.ai_substate = ENTITY_SUB_PANIC_RUNAWAY;
        ent.flee_from = Some(ActorId(88));
        ent.ai_state_param = 25.0;
        ent.ai(16, &mut host);
        assert!(host.log.iter().any(|l| l == "talkman_say:5:10"));
        assert!(matches!(
            ent.action_manager.get_base_job(),
            Some(EntityAction {
                action_type: AIACTION_RUNAWAYDIST,
                ..
            })
        ));

        // 5. Hostile Search uses default range 100.0 when ai_state_param <= 0
        ent.ai_state = ENTITY_STATE_HOSTILE;
        ent.ai_substate = ENTITY_SUB_HOSTILE_SEARCH;
        ent.ai_state_param = 0.0;
        ent.ai(16, &mut host);
        assert!(matches!(
            ent.action_manager.get_base_job(),
            Some(EntityAction {
                action_type: AIACTION_SEARCH,
                payload: ActionPayload::Search { range, .. },
                ..
            }) if approx_eq(*range, 100.0, 1e-5)
        ));

        // 6. Police Fight with missing action dismisses officer
        ent.ai_state = ENTITY_STATE_POLICE;
        ent.ai_substate = ENTITY_SUB_POLICE_FIGHT;
        ent.police_action_id = 555;
        ent.ai(16, &mut host);
        assert_eq!(ent.ai_substate, ENTITY_SUB_POLICE_IDLE);
        assert_ne!(ent.ai_state_flags & AISTATEF_DISMISSED, 0);
    }

    #[test]
    fn test_entity_update_and_death() {
        let mut host = MockHost::new();
        host.time = 2000;
        host.active.push(ActorSummary {
            id: ActorId(2),
            actor_type: ACTOR_ENTITY,
            faction: None,
            frame: Some(FrameId(2)),
            car: None,
        });

        let mut ent = EntityCore::new(ActorId(1));
        ent.party_target = Some(ActorId(9));
        ent.party_time = 1000;
        ent.ai_state = ENTITY_STATE_SCRIPT;
        ent.frame_id = None; // triggers full subsystem invalidation in Update

        // C_entity::Update (0x0051b2f0)
        ent.update(20, &mut host);
        assert_eq!(ent.party_target, None);
        assert!(host.log.iter().any(|l| l == "leave_party:1:None"));
        assert!(host.log.iter().any(|l| l == "ent_inv:2:1"));
        assert!(host.log.iter().any(|l| l == "police_inv:1"));
        assert!(host.log.iter().any(|l| l == "grp_inv:1"));
        assert!(host.log.iter().any(|l| l == "follow_inv:1"));
        assert!(host.log.iter().any(|l| l == "fight_inv:1"));

        // C_entity::Death (0x0051b3f0)
        host.log.clear();
        host.events_present.insert(EVENT_DEATH, 0);
        ent.instructions.push(EntityInstruction {
            command: CMD_ENTITY_STOP,
            params: EntityCommandParams::None,
        });
        ent.death(&mut host);
        assert_ne!(ent.ai_state_flags & AISTATEF_DISMISSED, 0);
        assert!(host.log.iter().any(|l| l == "set_event:1:60001"));
        assert!(host.log.iter().any(|l| l == "call_process:1:1"));
        assert!(host.log.iter().any(|l| l == "human_death:1"));
        assert!(host.log.iter().any(|l| l == "follow_event:2:1"));
        assert!(host.log.iter().any(|l| l == "leave_party:1:None"));
    }

    #[test]
    fn test_entity_process_script_commands_and_watch() {
        let mut host = MockHost::new();
        host.player = Some(ActorId(2));
        host.telephones = 2;
        let node0 = host.web.add_node(5.0, 0.0, 5.0, WEBF_PEDESTRIAN);
        host.web.nodes[node0 as usize].id = 77;
        host.actors.insert(
            2,
            ActorSummary {
                id: ActorId(2),
                actor_type: ACTOR_PLAYER,
                faction: Some(ENTITY_FACTION_FRIEND),
                frame: Some(FrameId(20)),
                car: None,
            },
        );
        host.actors.insert(
            3,
            ActorSummary {
                id: ActorId(3),
                actor_type: ACTOR_ENTITY,
                faction: Some(ENTITY_FACTION_MAFIOSO),
                frame: Some(FrameId(30)),
                car: None,
            },
        );
        host.child_frames
            .insert((20, "Neck".to_string()), FrameId(21));
        host.child_frames
            .insert((30, "Back2".to_string()), FrameId(31));
        host.frame_world_pos.insert(20, Vec3::ZERO);
        host.frame_world_pos.insert(21, Vec3::new(0.0, 1.6, 0.0));
        host.frame_world_dir.insert(21, Vec3::new(0.0, 0.0, 1.0));
        host.frame_world_pos.insert(30, Vec3::new(0.0, 0.0, 10.0));
        host.frame_world_pos.insert(31, Vec3::new(0.0, 1.2, 10.0));

        let mut ent = EntityCore::new(ActorId(1));
        ent.float_regs = vec![0.0; 4];
        ent.actor_regs = vec![Some(ActorId(2)), Some(ActorId(3))];
        ent.fight_modes.weights[FIGHTMODE_CORNER] = [1.0, 2.0, 3.0, 4.0, 5.0];

        ent.instructions = vec![
            EntityInstruction {
                command: CMD_ENTITY_NAROHYSEVYSER,
                params: EntityCommandParams::None,
            },
            EntityInstruction {
                command: CMD_ENTITY_BLOCK_CHECKPOINT,
                params: EntityCommandParams::U16Value(77),
            },
            EntityInstruction {
                command: CMD_ENTITY_PODVADIM_JAK,
                params: EntityCommandParams::UintValue(1),
            },
            EntityInstruction {
                command: CMD_ENTITY_BLASTFIRE,
                params: EntityCommandParams::None,
            },
            EntityInstruction {
                command: CMD_ENTITY_GETSTATE,
                params: EntityCommandParams::UintValue(0),
            },
            EntityInstruction {
                command: CMD_ENTITY_WATCH,
                params: EntityCommandParams::Watch {
                    watcher_reg: 0,
                    target_reg: 1,
                    result_reg: 1,
                    threshold: 1.0,
                    range: 50.0,
                },
            },
            EntityInstruction {
                command: CMD_ENTITY_ARREST_PLAYER,
                params: EntityCommandParams::None,
            },
            EntityInstruction {
                command: CMD_ENTITY_PLAYANIM,
                params: EntityCommandParams::PlayAnim {
                    anim: "test.i3d".to_string(),
                    result_reg: 2,
                    simple: true,
                },
            },
        ];

        ent.ai_state = ENTITY_STATE_FIGHT;
        for _ in 0..ent.instructions.len() {
            ent.process(10, &mut host);
        }

        assert_eq!(ent.fight_modes.weights[FIGHTMODE_CORNER], [0.0; 5]);
        assert_ne!(host.web.nodes[0].flags & WEBF_BLOCKED, 0);
        assert_ne!(ent.script_flags & ESCRIPTF_PODVADIM_JAK, 0);
        assert_ne!(ent.script_flags & ESCRIPTF_BLASTFIRE, 0);
        assert_ne!(ent.script_flags & ESCRIPTF_ANIM, 0);
        assert!(approx_eq(ent.float_regs[0], 3.0, 1e-5)); // ENTITY_STATE_FIGHT
        // Watch: human target directly ahead (dot=1.0), base seen=1.0 + Back2 weight 0.5 => 1.5 >= 1.0 => 1.0
        assert!(approx_eq(ent.float_regs[1], 1.0, 1e-5));
        assert!(approx_eq(ent.float_regs[2], 1250.0, 1e-5));
        assert_eq!(ent.command_time, 80);
        assert!(host.log.iter().any(|l| l == "police_start_arrest:2:1"));
        assert!(host.log.iter().any(|l| l == "ind_sym:2:1.0"));
    }

    #[test]
    fn test_entity_process_jobs_doors_groups_and_base_fallback() {
        let mut host = MockHost::new();
        let n0 = host.web.add_node(4.0, 0.0, 8.0, WEBF_PEDESTRIAN);
        host.web.nodes[n0 as usize].id = 12;
        host.actors.insert(
            1,
            ActorSummary {
                id: ActorId(1),
                actor_type: ACTOR_ENTITY,
                faction: Some(ENTITY_FACTION_MAFIOSO),
                frame: Some(FrameId(10)),
                car: None,
            },
        );
        host.actors.insert(
            5,
            ActorSummary {
                id: ActorId(5),
                actor_type: ACTOR_CAR,
                faction: None,
                frame: Some(FrameId(50)),
                car: None,
            },
        );
        host.frame_world_pos.insert(10, Vec3::ZERO);
        host.frame_world_pos.insert(50, Vec3::new(1.0, 0.0, 1.0));
        host.car_speeds.insert(5, 0.0);

        let mut ent = EntityCore::new(ActorId(1));
        ent.frame_id = Some(FrameId(10));
        ent.float_regs = vec![0.0; 2];
        ent.actor_regs = vec![Some(ActorId(1)), Some(ActorId(5))];
        ent.group_id = 1;
        ent.instructions = vec![
            EntityInstruction {
                command: CMD_ENTITY_GROUP_NEW,
                params: EntityCommandParams::UintValue(0),
            },
            EntityInstruction {
                command: CMD_ENTITY_GROUP_ADD,
                params: EntityCommandParams::GroupAdd {
                    group_reg: 0,
                    actor_reg: 0,
                    role: 1,
                },
            },
            EntityInstruction {
                command: CMD_ENTITY_GROUP_ADDCAR,
                params: EntityCommandParams::GroupAddCar {
                    group_reg: 0,
                    actor_reg: 1,
                    factor: 75,
                },
            },
            EntityInstruction {
                command: CMD_ENTITY_GROUP_DEL,
                params: EntityCommandParams::GroupActor {
                    group_reg: 0,
                    actor_reg: 0,
                },
            },
            EntityInstruction {
                command: CMD_ENTITY_LOCKSTATE,
                params: EntityCommandParams::StateParams {
                    state: ENTITY_STATE_FIGHT as i32,
                    substate: ENTITY_SUB_FIGHT_GUARD,
                    lock: ENTITY_LOCK_NOW,
                    time: 5000.0,
                },
            },
            EntityInstruction {
                command: CMD_ENTITY_BRAINWASH,
                params: EntityCommandParams::None,
            },
            EntityInstruction {
                command: CMD_ENTITY_MOVE,
                params: EntityCommandParams::EntityMove {
                    node: ScriptOperand {
                        reg: -1,
                        value: 12.0,
                    },
                    run: true,
                },
            },
            EntityInstruction {
                command: 4, // base C_program CMD_WAIT fallback
                params: EntityCommandParams::None,
            },
        ];

        for _ in 0..8 {
            ent.process(5, &mut host);
        }

        assert!(approx_eq(ent.float_regs[0], 1.0, 1e-5));
        assert_eq!(ent.group_id, 0);
        assert_ne!(ent.script_flags & ESCRIPTF_IGNORE_CORPSE, 0);
        assert_eq!(ent.locked_state, ENTITY_STATE_NONE);
        assert!(host.log.iter().any(|l| l == "grp_add:1:1:1"));
        assert!(host.log.iter().any(|l| l == "grp_add_car:1:5:0.75"));
        assert!(host.log.iter().any(|l| l == "grp_del:1:1"));
        assert!(host.log.iter().any(|l| l == "lock_sub:1:2:2:false"));
        assert!(host.log.iter().any(|l| l == "program_process:1:5"));
        // 7 entity commands added 5 each = 35; base C_program fallback did not add time.
        assert_eq!(ent.command_time, 35);
    }
}
