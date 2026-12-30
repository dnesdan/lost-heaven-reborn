#![forbid(unsafe_code)]
//! `C_game` Part A (Core / Mission Lifecycle) ported from `mafia-re` (`Game.exe`).
//!
//! Covers all 28 functions in slice 68 from `game/mission/game.h` and
//! `game/mission/game.cpp`:
//! - Accessors: `GetActiveActors`, `GetTelephones`
//! - Lifecycle & main loop: `Done`, `Tick`, `DoubleKiss`, `InternTempActDel`,
//!   `ClearDiffData`, `InvalidateActor`
//! - Cheats & driver animation: `CheatKey`, `AddDriverMan`
//! - Combat, projectiles & effects: `TickShoot`, `NewSmokeTrail`, `NewSmallFires`,
//!   `NewFire`, `NewCartidge`, `NewGrenade`, `Play3DSound(I3D_sound *)`
//! - Surface tracks: `CreateTrackEffect` (angle & direction overloads),
//!   `CreateTrackEffect_Grenade`
//! - Box placement system: `BoxPlacementAdd`, `BoxPlacementDel`,
//!   `BoxPlacementRecompile`, `BoxPlacementDestAdd`, `BoxPlacementDestSetOU`,
//!   `BoxPlacementReposeDestPlayer`, `BoxPlacement_SaveInfo`,
//!   `BoxPlacement_DelInfo`

#[cfg(test)]
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::ops::{Add, Neg, Sub};

// ============================================================================
// Constants matching Game.exe / mafia-re
// ============================================================================

/// Marginal zero threshold matching `LS3DF` `MRG_ZERO` (`1e-8f`).
pub const MRG_ZERO: f32 = 1e-8;
/// Full circle in radians (`2 * PI`).
pub const TAU_F32: f32 = std::f32::consts::TAU;

// Pool capacities
pub const MAX_SMOKE_TRAILS: usize = 32;
pub const MAX_CARTRIDGES: usize = 100;
pub const MAX_SHOTGUN_SHELLS: usize = 30;
pub const MAX_HOLES: usize = 100;
pub const MAX_TRACK_PROJECTORS: usize = 100;
pub const NUM_TRACK_TEXTURES: usize = 10;
pub const NUM_SHOOT_SOUNDS: usize = 10;
pub const NUM_SHOOT_LIGHTS: usize = 10;
pub const NUM_DELAYED_SOUNDS: usize = 3;
pub const MAX_SCRATCHES: usize = 100;
pub const CARTRIDGE_SOUNDS: usize = 3;
pub const CHEAT_BUFFER_MAX: usize = 0x20;
pub const MAX_PASS_THROUGH_PER_SHOT: usize = 64;
pub const MAX_SMALL_FIRES_PER_CALL: usize = 4096;
pub const MAX_PARENT_WALK_DEPTH: usize = 64;
pub const MAX_SUBTREE_WALK_NODES: usize = 4096;

// Mission end states (`MISSION_END_*`)
pub const MISSION_END_NONE: i32 = 0;
pub const MISSION_END_EXIT: i32 = 1;
pub const MISSION_END_4FC: i32 = 2;
pub const MISSION_END_RETRY: i32 = 3;

// Failure menu results (`GAMEFAILED_RESULT_*`, `MAINMENU_LOAD_GAME`)
pub const MAINMENU_LOAD_GAME: i32 = 0x13;
pub const GAMEFAILED_RESULT_EXIT: i32 = 0x4fb;
pub const GAMEFAILED_RESULT_4FC: i32 = 0x4fc;
pub const GAMEFAILED_RESULT_RETRY: i32 = 0x4fd;
pub const GAMEFAILED_REASON_MISSION: u32 = 0x5b3f63;
pub const GAMEFAILED_REASON_PLAYER_DEAD: u32 = 0xd55162;

// Racing mission 6 states (`RACE6_STATE_*`)
pub const RACE6_STATE_NONE: i32 = 0;
pub const RACE6_STATE_RUNNING: i32 = 1;
pub const RACE6_STATE_STARTED: i32 = 2;
pub const RACE6_STATE_END: i32 = 10;

// Cheat bitflags (`GAMEF_*`)
pub const GAMEF_INVULNERABLE: u32 = 0x1;
pub const GAMEF_NO_AUTO_PICKUP: u32 = 0x2;
pub const GAMEF_GRENADE_GUN: u32 = 0x4;
pub const GAMEF_DOUBLEKISS: u32 = 0x8;
pub const GAMEF_BOXER: u32 = 0x10;
pub const GAMEF_STEAL_ALL: u32 = 0x20;
pub const GAMEF_TITANIC: u32 = 0x80;
pub const GAMEF_INFINITE_AMMO: u32 = 0x100;
pub const GAMEF_FAR_BLOCKS: u32 = 0x200;

// Cheat word IDs (`CHEAT_*`)
pub const CHEAT_BOXER: i32 = 4;
pub const CHEAT_CORNUFSE: i32 = 7;
pub const CHEAT_POLIFUCK: i32 = 8;
pub const CHEAT_PARNIK: i32 = 0xb;
pub const CHEAT_JIZDA: i32 = 0xc;
pub const CHEAT_KREFJEZIVOT: i32 = 0xd;
pub const CHEAT_MUNICAK: i32 = 0xe;
pub const CHEAT_ROZMAZ: i32 = 0xf;
pub const CHEAT_CUMDAL: i32 = 0x10;

// Actor types (`ACTOR_*`)
pub const ACTOR_ACTOR: u32 = 1;
pub const ACTOR_PLAYER: u32 = 2;
pub const ACTOR_HUMAN: u32 = 3;
pub const ACTOR_CAR: u32 = 4;
pub const ACTOR_DETECTOR: u32 = 5;
pub const ACTOR_DOOR: u32 = 6;
pub const ACTOR_RAILWAY: u32 = 8;
pub const ACTOR_TRAFFIC_CAR: u32 = 0xc;
pub const ACTOR_GRENADE: u32 = 0xe;
pub const ACTOR_SMOKE_TRAIL: u32 = 0xf;
pub const ACTOR_CARTRIDGE: u32 = 0x10;
pub const ACTOR_DROP_OUT: u32 = 0x11;
pub const ACTOR_TRAFFIC_GENERATOR: u32 = 0x12;
pub const ACTOR_DON_OCAS: u32 = 0x13;
pub const ACTOR_BRIDGE: u32 = 0x14;
pub const ACTOR_DOG: u32 = 0x15;
pub const ACTOR_SEAGULL: u32 = 0x17;
pub const ACTOR_CRASH_OBJ: u32 = 0x1a;
pub const ACTOR_ENTITY: u32 = 0x1b;
pub const ACTOR_PUBLIC_PHYSICS: u32 = 0x20;
pub const ACTOR_BOX_NEW: u32 = 0x23;
pub const ACTOR_DROP_IN_WEAPON: u32 = 0x25;

// Actor states (`ACTSTATE_*`)
pub const ACTSTATE_ACTIVE: u32 = 0;
pub const ACTSTATE_INACTIVE: u32 = 1;
pub const ACTSTATE_NONE: u32 = 2;

// Hit types (`HIT_*`)
pub const HIT_SHOT: u32 = 0;
pub const HIT_EXPLOSION: u32 = 2;

// Human property indices (`HUMAN_PROPERTY_*`)
pub const HUMAN_PROPERTY_ENERGY: usize = 1;
pub const HUMAN_PROPERTY_ENERGY_HAND_L: usize = 2;
pub const HUMAN_PROPERTY_ENERGY_HAND_R: usize = 3;
pub const HUMAN_PROPERTY_ENERGY_LEG_L: usize = 4;
pub const HUMAN_PROPERTY_ENERGY_LEG_R: usize = 5;

// Frame types (`I3D_FRAME_TYPE`)
pub const FRAME_NULL: u32 = 0;
pub const FRAME_VISUAL: u32 = 1;
pub const FRAME_LIGHT: u32 = 2;
pub const FRAME_CAMERA: u32 = 3;
pub const FRAME_SOUND: u32 = 4;
pub const FRAME_SECTOR: u32 = 5;
pub const FRAME_DUMMY: u32 = 6;
pub const FRAME_MODEL: u32 = 9;
pub const FRAME_AREA: u32 = 14;
pub const FRAME_SHADOW: u32 = 15;

// Option quality levels (`OPTION_*`)
pub const OPTION_LOW: u32 = 0;
pub const OPTION_MEDIUM: u32 = 1;
pub const OPTION_HIGH: u32 = 2;

// Effects, particles & sounds
pub const SHOTSOUND_BODY: i32 = 0x19;
pub const SHOTSOUND_CAR: i32 = 0x1a;
pub const SHOTPARTICLE_BODY: i32 = 0;
pub const PARTICLE_SMALL_FIRE: i32 = 0x16;
pub const SOUND_FIRE: i32 = 0x15;
pub const SHOOTLIGHTF_FLICKER: u16 = 0x1;

// Grenade spawn types (`NEWGRENADE_*`)
pub const NEWGRENADE_GRENADE: i32 = 0;
pub const NEWGRENADE_SHOT: i32 = 1;
pub const NEWGRENADE_INCENDIARY: i32 = 2;
pub const NEWGRENADE_MOLOTOV: i32 = 3;

// Collision constants (`COLF_*`, `COLLHF_*`, `DYNCOLL_*`, `DYNCOLLF_*`)
pub const COLF_ALL: u32 = 0xffff_ffff;
pub const COLLHF_DISABLED: u32 = 0x20;
pub const COLLHF_DYNAMIC: u32 = 0x40;
pub const COLLHF_NONFACE: u32 = 0x80;
pub const COLLHF_CONTROL_SIGNAL: u32 = 0x20000;
pub const DYNCOLL_OBB: u32 = 0x40;
pub const DYNCOLL_TRACK: u32 = 0x48;
pub const DYNCOLLF_LOWER: u32 = 0x1;
pub const DYNCOLLF_UPPER: u32 = 0x2;
pub const DYNCOLLF_BOX: u32 = 0x1000;
pub const DYNCOLLF_TRACK: u32 = 0x200000;
pub const MAT_GLASS: u8 = 24;
pub const MAT_CRASH: u8 = 41;

// Projector & lock constants
pub const PROJECTOR_MODE_BLEND: u32 = 1;
pub const I3DLOCK_NONE: u32 = 0;
pub const I3DLOCK_RECEIVERS: u32 = 3;

// Weather params (`WS_PARAM_*`)
pub const WS_PARAM_ON: u32 = 0;
pub const WS_PARAM_COUNT: u32 = 10;

// Camera & cutscene constants
pub const CAMERA_CP_SNIPER: u32 = 5;
pub const CUTSCENE_IDLE: u32 = 0;

// IShow flags & events
pub const ISHOWF_LOOP: u32 = 0x1;
pub const ISHOWF_CITY_MUSIC: u32 = 0x2;
pub const ISHOW_EVENT_STOPPED: i32 = 1;

// Box placement & using object constants
pub const BOXID_NONE: i32 = 121_212;
pub const GAMEITEM_SPECIAL_ACTION: u32 = 1;
pub const USING_ACTION_PICK_UP_BOX: u32 = 2010;
pub const USING_ACTION_DROP_BOX: u32 = 2011;

// Model & animation names
pub const GRENADE_MODEL_NAME: &str = "2grenade.i3d";
pub const MOLOTOV_MODEL_NAME: &str = "2mol.i3d";
pub const FORMULA_WHEEL_ANIM: &str = "FormuleVolant.I3D";
pub const CAR_WHEEL_ANIM: &str = "AutoRidicVolant.I3D";
pub const HOLE_FRAME_NAME: &str = "dUra_fiRe";
pub const GLASS_BREAK_SOUND: &str = "lustr1.wav";

// ============================================================================
// Strong Handle Types
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ActorId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct FrameId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct SoundId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct LightId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct TextureId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ProgramId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct CollId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct AnimSetId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct UsingObjectId(pub u32);

// ============================================================================
// Math Types (Safe, Sanitized)
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Default)]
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
    pub const ONE: Self = Self {
        x: 1.0,
        y: 1.0,
        z: 1.0,
    };

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn sanitized(self) -> Self {
        Self {
            x: if self.x.is_finite() { self.x } else { 0.0 },
            y: if self.y.is_finite() { self.y } else { 0.0 },
            z: if self.z.is_finite() { self.z } else { 0.0 },
        }
    }

    pub fn add_vec(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }

    pub fn sub_vec(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }

    pub fn scale(self, s: f32) -> Self {
        let s = if s.is_finite() { s } else { 0.0 };
        Self::new(self.x * s, self.y * s, self.z * s)
    }

    pub fn negated(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }

    pub fn dot(self, rhs: Self) -> f32 {
        let d = self.x * rhs.x + self.y * rhs.y + self.z * rhs.z;
        if d.is_finite() {
            d
        } else {
            0.0
        }
    }

    pub fn cross(self, rhs: Self) -> Self {
        Self::new(
            self.y * rhs.z - self.z * rhs.y,
            self.z * rhs.x - self.x * rhs.z,
            self.x * rhs.y - self.y * rhs.x,
        )
        .sanitized()
    }

    pub fn square(self) -> f32 {
        let s = self.x * self.x + self.y * self.y + self.z * self.z;
        if s.is_finite() {
            s
        } else {
            0.0
        }
    }

    pub fn magnitude(self) -> f32 {
        self.square().sqrt()
    }

    pub fn safe_normalize(self) -> Self {
        let mag = self.magnitude();
        if mag > MRG_ZERO && mag.is_finite() {
            Self::new(self.x / mag, self.y / mag, self.z / mag).sanitized()
        } else {
            Self::ZERO
        }
    }

    /// Distance from plane through `p` with normal `n` (`S_vector::DistanceToPlane`).
    pub fn distance_to_plane(self, p: Self, n: Self) -> f32 {
        let d = self.dot(n) - p.dot(n);
        if d.is_finite() {
            d
        } else {
            0.0
        }
    }
}

impl std::ops::Add for Vec3 {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        self.add_vec(rhs)
    }
}

impl std::ops::Sub for Vec3 {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        self.sub_vec(rhs)
    }
}

impl std::ops::Neg for Vec3 {
    type Output = Self;
    fn neg(self) -> Self {
        self.negated()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quat {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

impl Default for Quat {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Quat {
    pub const IDENTITY: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
        w: 1.0,
    };
}

/// Row-major 4x4 affine matrix (`S_matrix`), matching `LS3DF` row-vector
/// convention `v * M`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat4 {
    pub rows: [[f32; 4]; 4],
}

impl Default for Mat4 {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Mat4 {
    pub const IDENTITY: Self = Self {
        rows: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    };

    pub fn from_translation(t: Vec3) -> Self {
        let t = t.sanitized();
        Self {
            rows: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [t.x, t.y, t.z, 1.0],
            ],
        }
    }

    /// Row-vector point transformation (`v * M` in `LS3DF`).
    pub fn transform_point(&self, v: Vec3) -> Vec3 {
        let v = v.sanitized();
        let r = &self.rows;
        Vec3::new(
            v.x * r[0][0] + v.y * r[1][0] + v.z * r[2][0] + r[3][0],
            v.x * r[0][1] + v.y * r[1][1] + v.z * r[2][1] + r[3][1],
            v.x * r[0][2] + v.y * r[1][2] + v.z * r[2][2] + r[3][2],
        )
        .sanitized()
    }

    /// Computes the inverse of an affine 4x4 matrix; returns `None` if singular.
    pub fn inverse(&self) -> Option<Self> {
        let m = self.rows;
        let a00 = m[0][0] as f64;
        let a01 = m[0][1] as f64;
        let a02 = m[0][2] as f64;
        let a10 = m[1][0] as f64;
        let a11 = m[1][1] as f64;
        let a12 = m[1][2] as f64;
        let a20 = m[2][0] as f64;
        let a21 = m[2][1] as f64;
        let a22 = m[2][2] as f64;

        let c00 = a11 * a22 - a12 * a21;
        let c01 = -(a10 * a22 - a12 * a20);
        let c02 = a10 * a21 - a11 * a20;
        let c10 = -(a01 * a22 - a02 * a21);
        let c11 = a00 * a22 - a02 * a20;
        let c12 = -(a00 * a21 - a01 * a20);
        let c20 = a01 * a12 - a02 * a11;
        let c21 = -(a00 * a12 - a02 * a10);
        let c22 = a00 * a11 - a01 * a10;

        let det = a00 * c00 + a01 * c01 + a02 * c02;
        if !det.is_finite() || det.abs() <= 1e-12 {
            return None;
        }
        let inv_det = 1.0 / det;
        let r00 = (c00 * inv_det) as f32;
        let r01 = (c10 * inv_det) as f32;
        let r02 = (c20 * inv_det) as f32;
        let r10 = (c01 * inv_det) as f32;
        let r11 = (c11 * inv_det) as f32;
        let r12 = (c21 * inv_det) as f32;
        let r20 = (c02 * inv_det) as f32;
        let r21 = (c12 * inv_det) as f32;
        let r22 = (c22 * inv_det) as f32;

        let tx = m[3][0];
        let ty = m[3][1];
        let tz = m[3][2];
        let itx = -(tx * r00 + ty * r10 + tz * r20);
        let ity = -(tx * r01 + ty * r11 + tz * r21);
        let itz = -(tx * r02 + ty * r12 + tz * r22);

        let out = Self {
            rows: [
                [r00, r01, r02, 0.0],
                [r10, r11, r12, 0.0],
                [r20, r21, r22, 0.0],
                [itx, ity, itz, 1.0],
            ],
        };
        if out.rows.iter().flatten().all(|v| v.is_finite()) {
            Some(out)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct BBox {
    pub min: Vec3,
    pub max: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct BSphere {
    pub pos: Vec3,
    pub radius: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct BVolume {
    pub bbox: BBox,
    pub bsphere: BSphere,
}

/// Deterministic PRNG matching `rnd()` in `[0.0, 1.0]` (`rand() / 32767.0`).
#[derive(Clone, Debug)]
pub struct MissionRng {
    state: u32,
}

impl Default for MissionRng {
    fn default() -> Self {
        Self::new(0x1930_0001)
    }
}

impl MissionRng {
    pub const fn new(seed: u32) -> Self {
        Self { state: seed }
    }

    pub fn next_u15(&mut self) -> u32 {
        self.state = self.state.wrapping_mul(214_013).wrapping_add(2_531_011);
        (self.state >> 16) & 0x7fff
    }

    pub fn next_f32(&mut self) -> f32 {
        (self.next_u15() as f32) / 32767.0
    }
}

// ============================================================================
// Core Structs Matching `C_game` (`game.h`)
// ============================================================================

/// Periodic timer (`S_timer`, `tools.h`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PeriodicTimer {
    pub time: u64,
    pub period: u64,
}

impl Default for PeriodicTimer {
    fn default() -> Self {
        Self {
            time: 0,
            period: 200,
        }
    }
}

impl PeriodicTimer {
    pub fn reset(&mut self, period: u64) {
        self.time = 0;
        self.period = period;
    }

    pub fn tick(&mut self, dt: u32) -> bool {
        self.time = self.time.saturating_add(u64::from(dt));
        if self.time <= self.period {
            return false;
        }
        self.time = self.time.saturating_sub(self.period);
        true
    }
}

/// Semaphore light table (`semaphore_lights[10]`, `game.cpp` `0x625c4c`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SemaphoreLights {
    pub red: bool,
    pub orange: bool,
    pub green: bool,
}

pub const SEMAPHORE_LIGHTS: [SemaphoreLights; 10] = [
    SemaphoreLights {
        red: true,
        orange: false,
        green: false,
    },
    SemaphoreLights {
        red: true,
        orange: false,
        green: false,
    },
    SemaphoreLights {
        red: true,
        orange: false,
        green: false,
    },
    SemaphoreLights {
        red: true,
        orange: false,
        green: false,
    },
    SemaphoreLights {
        red: true,
        orange: false,
        green: false,
    },
    SemaphoreLights {
        red: false,
        orange: false,
        green: true,
    },
    SemaphoreLights {
        red: false,
        orange: false,
        green: true,
    },
    SemaphoreLights {
        red: false,
        orange: false,
        green: true,
    },
    SemaphoreLights {
        red: false,
        orange: false,
        green: true,
    },
    SemaphoreLights {
        red: false,
        orange: true,
        green: false,
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SemaphoreAxis {
    X,
    Z,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Semaphore {
    pub model: Option<FrameId>,
    pub red: Option<FrameId>,
    pub orange: Option<FrameId>,
    pub green: Option<FrameId>,
    pub axis: SemaphoreAxis,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Telephone {
    pub frame: Option<FrameId>,
    pub cache_model_index: Option<u32>,
    pub phone_box: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoadBlock {
    pub node: u16,
    pub active: bool,
    pub actors: Vec<ActorId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvisibleActor {
    pub actor: ActorId,
    pub frame: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxPlacementTemp {
    pub frame: FrameId,
    pub parent: Option<FrameId>,
    pub pos: Vec3,
    pub dir: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FramePlacement {
    pub frame: FrameId,
    pub pos: Vec3,
    pub rot: Quat,
    pub scale: Vec3,
    pub parent: Option<FrameId>,
    pub on: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DynamicCollObject {
    pub id: CollId,
    pub coll_type: u32,
    pub flags: u32,
    pub bbox: BBox,
    pub bsphere: BSphere,
    pub frame: Option<FrameId>,
    pub owner: Option<ActorId>,
    pub matrix: Mat4,
    pub inv_matrix: Mat4,
}

impl Default for DynamicCollObject {
    fn default() -> Self {
        Self {
            id: CollId(0),
            coll_type: 0,
            flags: 0,
            bbox: BBox::default(),
            bsphere: BSphere::default(),
            frame: None,
            owner: None,
            matrix: Mat4::IDENTITY,
            inv_matrix: Mat4::IDENTITY,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct UsingItem {
    pub id: u32,
    pub ammo_loaded: u32,
    pub using_object_id: UsingObjectId,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UsingObject {
    pub id: UsingObjectId,
    pub pos: Vec3,
    pub radius_sq: f32,
    pub flags: u32,
    pub frame: Option<FrameId>,
    pub actor: Option<ActorId>,
    pub sector: Option<FrameId>,
    pub item: UsingItem,
}

impl Default for UsingObject {
    fn default() -> Self {
        Self {
            id: UsingObjectId(0),
            pos: Vec3::ZERO,
            radius_sq: 0.0,
            flags: 0,
            frame: None,
            actor: None,
            sector: None,
            item: UsingItem::default(),
        }
    }
}

/// Interactive using-object registry (`C_using_object`).
#[derive(Clone, Debug, Default)]
pub struct UsingObjectRegistry {
    next_id: u32,
    pub objects: Vec<UsingObject>,
    pub invalid_items: Vec<u32>,
}

impl UsingObjectRegistry {
    pub fn allocate_id(&mut self) -> UsingObjectId {
        self.next_id = self.next_id.wrapping_add(1).max(1);
        UsingObjectId(self.next_id)
    }

    pub fn add_object(&mut self, obj: UsingObject) {
        if let Some(existing) = self.objects.iter_mut().find(|o| o.id == obj.id) {
            *existing = obj;
        } else {
            self.objects.push(obj);
        }
    }

    pub fn del_object(&mut self, id: UsingObjectId) -> bool {
        if let Some(pos) = self.objects.iter().rposition(|o| o.id == id) {
            self.objects.swap_remove(pos);
            return true;
        }
        false
    }

    pub fn get(&self, id: UsingObjectId) -> Option<&UsingObject> {
        self.objects.iter().find(|o| o.id == id)
    }

    pub fn clear_objects(&mut self) {
        self.objects.clear();
    }

    pub fn clear_invalid_items(&mut self) {
        self.invalid_items.clear();
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BoxPlacement {
    pub frame: FrameId,
    pub using_object_id: UsingObjectId,
    pub using_object: UsingObject,
    pub coll: DynamicCollObject,
    pub inv_matrix: Mat4,
    pub id: i32,
    pub on: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoxDest {
    pub frame: FrameId,
    pub id: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shoot {
    pub pos: Vec3,
    pub dir: Vec3,
    pub range: f32,
    pub curr_pos: Vec3,
    pub power: f32,
    pub actor: Option<ActorId>,
    pub frame: Option<FrameId>,
    pub coll_id: Option<CollId>,
    pub coll_flags: u32,
    pub coll_frame: Option<FrameId>,
    pub hit_pos: Vec3,
    pub hit_normal: Vec3,
    pub hit: bool,
    pub sound: i32,
    pub material: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrackProjector {
    pub frame: Option<FrameId>,
    pub coll: DynamicCollObject,
    pub in_collision: bool,
    pub growing: bool,
    pub scale: f32,
    pub hit_frame: Option<FrameId>,
}

impl Default for TrackProjector {
    fn default() -> Self {
        Self {
            frame: None,
            coll: DynamicCollObject::default(),
            in_collision: false,
            growing: false,
            scale: 1.0,
            hit_frame: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct ShootLight {
    pub light: Option<LightId>,
    pub time: i64,
    pub flags: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct DelayedSound {
    pub sound: Option<SoundId>,
    pub time: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Scratch {
    pub frame: Option<FrameId>,
    pub car: Option<ActorId>,
    pub car_frame: Option<FrameId>,
    pub hits: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SoundPlay {
    pub sound: SoundId,
    pub number: i32,
    pub volume: f32,
    pub fade: f32,
    pub fading: bool,
    pub time: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StopSound {
    pub sound: SoundId,
    pub volume: f32,
    pub volume_out: f32,
    pub looping: bool,
    pub time: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShadowTemp {
    pub model: FrameId,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShadowItem {
    pub frame: FrameId,
    pub model: Option<FrameId>,
    pub replaced_frame: Option<FrameId>,
    pub on: bool,
    pub name: Option<String>,
    pub model_index: usize,
    pub dist: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hydrant {
    pub particle: i32,
    pub blocked: bool,
    pub pos: Vec3,
    pub frame: Option<FrameId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DriverMan {
    pub model: FrameId,
    pub car: ActorId,
    pub anim: u32,
    pub formula: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct IShowEntry {
    pub id: i32,
    pub flags: u32,
    pub name: Option<String>,
    pub volume: f32,
    pub open: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IShowFade {
    pub id: i32,
    pub from: f32,
    pub to: f32,
    pub time: i64,
    pub length: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NpcKillEvent {
    pub program: ProgramId,
    pub event: i32,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FindActor {
    pub program: ProgramId,
    pub reg: i32,
    pub id: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScreamArea {
    pub area: FrameId,
    pub id: u16,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ItemBlur {
    pub actor: ActorId,
    pub frame: FrameId,
    pub copies: Vec<FrameId>,
    pub last_pos: Vec3,
    pub speed: f32,
    pub on: bool,
    pub spread: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightnessEntry {
    pub actor: Option<ActorId>,
    pub frame: FrameId,
    pub flags: u16,
    pub pos: Vec3,
    pub lightness: f32,
    pub target: f32,
    pub time: i64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SmokeTrailSlot {
    pub actor: ActorId,
    pub frame: FrameId,
    pub ref_count: u32,
    pub frame_ref_count: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CartridgeSlot {
    pub actor: ActorId,
    pub frame: FrameId,
    pub ref_count: u32,
    pub shotgun_shell: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FireInstance {
    pub pos: Vec3,
    pub frame: Option<FrameId>,
    pub time_left: i64,
    pub range: f32,
    pub damage: f32,
    pub hurts: bool,
}

impl FireInstance {
    pub fn tick(&mut self, dt: u32) -> bool {
        self.time_left = self.time_left.saturating_sub(i64::from(dt));
        self.time_left > 0
    }
}

/// Configuration produced for a spawned grenade (`C_game::NewGrenade`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GrenadeSpawn {
    pub actor: ActorId,
    pub frame: FrameId,
    pub grenade_type: i32,
    pub thrown: bool,
    pub timer: bool,
    pub impact: bool,
    pub explode: bool,
    pub fuse_time: i32,
    pub explosion_radius: f32,
    pub explosion_power: f32,
    pub fire_enabled: bool,
    pub fire_time: i32,
    pub fire_range: f32,
    pub fire_damage: f32,
}

/// Parameters for `create_track_effect_angle` / `create_track_effect_dir`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrackEffectParams {
    pub size: Vec3,
    pub size_rnd: f32,
    pub texture: i32,
    pub fit: bool,
    pub alpha: f32,
    pub collision: bool,
    pub grow: bool,
    pub hit_frame: Option<FrameId>,
}

/// Material table entry (`materialList[i]`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MaterialInfo {
    pub shot_sound: i32,
    pub hole: i32,
    pub particle: i32,
}

impl Default for MaterialInfo {
    fn default() -> Self {
        Self {
            shot_sound: -1,
            hole: -1,
            particle: -1,
        }
    }
}

/// Dynamic ray hit result from `TestLineHDynamic`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DynamicLineHit {
    pub coll_id: CollId,
    pub owner: Option<ActorId>,
    pub frame: Option<FrameId>,
    pub hit_pos: Vec3,
    pub hit_normal: Vec3,
}

/// Static ray hit result from `TestLineV` / `TestLineHStatic`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StaticLineHit {
    pub coll_id: CollId,
    pub owner: Option<ActorId>,
    pub frame: Option<FrameId>,
    pub flags: u32,
    pub material: u8,
    pub hit_pos: Vec3,
    pub hit_normal: Vec3,
}

/// Hierarchy ray hit result from `TestColHierarchy`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HierarchyLineHit {
    pub frame: FrameId,
    pub dist: f32,
    pub normal: Vec3,
}

/// Options exposed to `C_game`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MissionOptions {
    pub game_effects: u32,
    pub game_sounds: u32,
    pub particles: u32,
    pub shadows: usize,
    pub bit_depth: u32,
    pub draw_distance: f32,
    pub music_volume: f32,
}

impl Default for MissionOptions {
    fn default() -> Self {
        Self {
            game_effects: OPTION_HIGH,
            game_sounds: OPTION_HIGH,
            particles: OPTION_HIGH,
            shadows: 8,
            bit_depth: 32,
            draw_distance: 250.0,
            music_volume: 1.0,
        }
    }
}

// ============================================================================
// Cheat Word Table (Exact PC `0x637000`, stored bitwise-complemented)
// ============================================================================

struct CheatWordSpec {
    word: &'static [u8],
    cheat_id: i32,
}

const CHEAT_WORDS: [CheatWordSpec; 9] = [
    CheatWordSpec {
        word: b"BOXER",
        cheat_id: CHEAT_BOXER,
    },
    CheatWordSpec {
        word: b"PARNIK",
        cheat_id: CHEAT_PARNIK,
    },
    CheatWordSpec {
        word: b"JIZDA",
        cheat_id: CHEAT_JIZDA,
    },
    CheatWordSpec {
        word: b"KREFJEZIVOT",
        cheat_id: CHEAT_KREFJEZIVOT,
    },
    CheatWordSpec {
        word: b"MUNICAK",
        cheat_id: CHEAT_MUNICAK,
    },
    CheatWordSpec {
        word: b"POLIFUCK",
        cheat_id: CHEAT_POLIFUCK,
    },
    CheatWordSpec {
        word: b"CORNUFSE",
        cheat_id: CHEAT_CORNUFSE,
    },
    CheatWordSpec {
        word: b"ROZMAZ",
        cheat_id: CHEAT_ROZMAZ,
    },
    CheatWordSpec {
        word: b"CUMDAL",
        cheat_id: CHEAT_CUMDAL,
    },
];

// ============================================================================
// MissionWorld Trait (External Engine / Scene / Collision / Actor Host)
// ============================================================================

#[allow(clippy::too_many_arguments)]
pub trait MissionWorld {
    // Options & global state
    fn options(&self) -> MissionOptions;
    fn set_draw_distance(&mut self, dist: f32);
    fn scene_render_number(&self) -> u32;
    fn mission_set_render_number(&mut self, num: u32);
    fn primary_sector(&self) -> Option<FrameId>;
    fn active_camera(&self) -> Option<FrameId>;
    fn camera_fcp(&self) -> f32;
    fn camera_get_range(&self) -> (f32, f32);
    fn camera_set_range(&mut self, near: f32, far: f32);
    fn camera_mode(&self) -> u32;
    fn camera_set_sniper_mode(&mut self, on: bool);
    fn camera_link(&mut self, target: Option<FrameId>);
    fn camera_game_done(&mut self);
    fn camera_set_camera(&mut self, cam: Option<FrameId>);
    fn camera_reset(&mut self);
    fn camera_unlock(&mut self, instant: bool);
    fn camera_set_tilt(&mut self, tilt: f32);
    fn camera_tick(&mut self, dt: u32);
    fn base_cache_is_open(&self) -> bool;
    fn base_cache_visible_all_frames(&mut self);
    fn base_cache_set_cam_pos(&mut self, pos: Vec3);
    fn base_cache_set_timer(&mut self, timer: i32);
    fn base_cache_tick(&mut self, dt: u32);

    // Weather
    fn weather_reset(&mut self);
    fn weather_set_param(&mut self, param: u32, value: u32);

    // UI / HUD / Cutscene / Consoles / Menus
    fn render_please_wait(&mut self);
    fn cutscene_is_playing(&self) -> bool;
    fn cutscene_close(&mut self);
    fn cutscene_set_state(&mut self, state: u32);
    fn indicators_fade_in_out_get_state(&self) -> bool;
    fn indicators_fade_in_out_is_dark(&self) -> bool;
    fn indicators_fade_in_out(&mut self, out: bool, time: i32, color: u32);
    fn indicators_player_set_lives(&mut self, lives: i32);
    fn indicators_set_flags(&mut self, flags: u32);
    fn indicators_done_cleanup(&mut self);
    fn execute_game_failed_menu(&mut self, reason: u32) -> i32;
    fn objectives_clear(&mut self);
    fn console_unreg_and_clear(&mut self);
    fn console_1_tick(&mut self, dt: u32);

    // Scene frames
    fn frame_type(&self, frame: FrameId) -> u32;
    fn frame_name(&self, frame: FrameId) -> &str;
    fn frame_world_pos(&self, frame: FrameId) -> Vec3;
    fn frame_world_dir(&self, frame: FrameId) -> Vec3;
    fn frame_world_scale(&self, frame: FrameId) -> Vec3;
    fn frame_pos(&self, frame: FrameId) -> Vec3;
    fn frame_dir(&self, frame: FrameId) -> Vec3;
    fn frame_rot(&self, frame: FrameId) -> Quat;
    fn frame_scale(&self, frame: FrameId) -> Vec3;
    fn frame_is_on(&self, frame: FrameId) -> bool;
    fn frame_matrix(&self, frame: FrameId) -> Mat4;
    fn frame_parent(&self, frame: FrameId) -> Option<FrameId>;
    fn frame_children(&self, frame: FrameId) -> Vec<FrameId>;
    fn frame_render_number(&self, frame: FrameId) -> u32;
    fn frame_hr_bound_volume(&self, frame: FrameId) -> BVolume;
    fn frame_actor(&self, frame: FrameId) -> Option<ActorId>;
    fn set_frame_actor(&mut self, frame: FrameId, actor: Option<ActorId>);
    fn set_frame_on(&mut self, frame: FrameId, on: bool);
    fn set_frame_pos(&mut self, frame: FrameId, pos: Vec3);
    fn set_frame_dir(&mut self, frame: FrameId, dir: Vec3, roll: f32);
    fn set_frame_dir1(&mut self, frame: FrameId, normal: Vec3, up: Vec3);
    fn set_frame_world_dir(&mut self, frame: FrameId, dir: Vec3, roll: f32);
    fn set_frame_rot(&mut self, frame: FrameId, rot: Quat);
    fn set_frame_scale(&mut self, frame: FrameId, scale: Vec3);
    fn link_frame(&mut self, frame: FrameId, parent: Option<FrameId>, flags: u32);
    fn update_frame(&mut self, frame: FrameId);
    fn set_frame_sector(&mut self, frame: FrameId);
    fn duplicate_frame(&mut self, dst: FrameId, src: FrameId);
    fn release_frame(&mut self, frame: FrameId);
    fn close_frame(&mut self, frame: FrameId);
    fn scene_delete_frame(&mut self, frame: FrameId);
    fn create_model_frame(&mut self, model_name: &str) -> Option<FrameId>;
    fn debustize_frame(&mut self, frame: FrameId);
    fn no_shadow_frame(&mut self, frame: FrameId);
    fn scene_get_lightness(&self, pos: Vec3) -> f32;
    fn area_check_point(&self, area: FrameId, pos: Vec3) -> bool;

    // Projectors
    fn projector_set_lock(&mut self, frame: FrameId, lock: u32);
    fn projector_set_mode(&mut self, frame: FrameId, mode: u32);
    fn projector_set_orthogonal(&mut self, frame: FrameId, ortho: bool);
    fn projector_set_texture(&mut self, frame: FrameId, tex: TextureId);
    fn projector_set_alpha(&mut self, frame: FrameId, alpha: f32);
    fn projector_set_color(&mut self, frame: FrameId, color: Vec3);

    // Lights
    fn light_set_range(&mut self, light: LightId, near: f32, far: f32);
    fn light_set_pos(&mut self, light: LightId, pos: Vec3);
    fn light_update(&mut self, light: LightId);
    fn light_link_to_sector_at_pos(&mut self, light: LightId);
    fn light_unlink_and_disable(&mut self, light: LightId);
    fn light_set_on(&mut self, light: LightId, on: bool);
    fn light_set_diffuse_power(&mut self, light: LightId, power: f32);
    fn light_far_range(&self, frame: FrameId) -> f32;
    fn delete_light_from_sectors(&mut self, frame: FrameId);

    // Sounds
    fn create_sound_frame(&mut self) -> Option<SoundId>;
    fn sound_construct(&mut self, sound: SoundId, sound_table_id: i32) -> bool;
    fn sound_set_pos(&mut self, sound: SoundId, pos: Vec3);
    fn sound_set_sector(&mut self, sound: SoundId);
    fn sound_update(&mut self, sound: SoundId);
    fn sound_set_on(&mut self, sound: SoundId, on: bool, immediate: bool);
    fn sound_is_playing(&self, sound: SoundId) -> bool;
    fn sound_get_loop(&self, sound: SoundId) -> bool;
    fn sound_get_curr_time(&self, sound: SoundId) -> u32;
    fn sound_get_volume(&self, sound: SoundId) -> f32;
    fn sound_set_volume(&mut self, sound: SoundId, volume: f32);
    fn sound_unlink(&mut self, sound: SoundId);
    fn sound_release(&mut self, sound: SoundId);
    fn sound_arena_emit(
        &mut self,
        pos: Vec3,
        range: f32,
        volume: f32,
        kind: i32,
        actor: Option<ActorId>,
    );
    fn sound_arena_invalidate_actor(&mut self, actor: ActorId);
    fn stop_all_scene_sounds(&mut self);

    // IShow (videos & music streams)
    fn i_show_get_event(&self, id: i32) -> i32;
    fn i_show_set_current_pos(&mut self, id: i32, pos: u32);
    fn i_show_play(&mut self, id: i32);
    fn i_show_stop(&mut self, id: i32);
    fn i_show_set_volume(&mut self, id: i32, volume: f32);
    fn i_show_open(&mut self, id: i32, file: &str) -> bool;
    fn i_show_close_and_release(&mut self, id: i32);

    // Actors
    fn global_actors(&self) -> Vec<ActorId>;
    fn mission_actors(&self) -> Vec<ActorId>;
    fn new_mission_actors(&self) -> (Option<ActorId>, Option<ActorId>);
    fn actor_type(&self, actor: ActorId) -> u32;
    fn actor_state(&self, actor: ActorId) -> u32;
    fn actor_set_state(&mut self, actor: ActorId, state: u32);
    fn actor_change_state(&mut self, actor: ActorId);
    fn actor_frame(&self, actor: ActorId) -> Option<FrameId>;
    fn actor_is_dead(&self, actor: ActorId) -> bool;
    fn actor_is_rendered(&self, actor: ActorId) -> bool;
    fn actor_from_mission(&self, actor: ActorId) -> bool;
    fn actor_is_temporary_car(&self, actor: ActorId) -> bool;
    fn actor_set_own_frame(&mut self, actor: ActorId, own: bool);
    fn actor_game_init(&mut self, actor: ActorId);
    fn actor_game_done(&mut self, actor: ActorId);
    fn actor_tick(&mut self, actor: ActorId, dt: u32);
    fn actor_release(&mut self, actor: ActorId);
    fn actor_set_pos(&mut self, actor: ActorId, pos: Vec3);
    fn actor_set_dir(&mut self, actor: ActorId, dir: Vec3);
    fn actor_absolute_impulse(&mut self, actor: ActorId, impulse: Vec3);
    fn actor_get_property(&self, actor: ActorId, prop: usize) -> f32;
    fn actor_get_max_property(&self, actor: ActorId, prop: usize) -> f32;
    fn actor_set_property(&mut self, actor: ActorId, prop: usize, value: f32);
    fn actor_get_car(&self, actor: ActorId) -> Option<ActorId>;
    fn actor_set_car(&mut self, actor: ActorId, car: Option<ActorId>);
    fn actor_get_using_car(&self, actor: ActorId) -> Option<ActorId>;
    fn actor_set_using_car(&mut self, actor: ActorId, car: Option<ActorId>);
    fn actor_get_killer(&self, actor: ActorId) -> Option<ActorId>;
    fn actor_set_killer(&mut self, actor: ActorId, killer: Option<ActorId>);
    fn actor_get_seat(&self, actor: ActorId) -> i32;
    fn actor_get_box(&self, actor: ActorId) -> Option<FrameId>;
    fn actor_get_box_index(&self, actor: ActorId) -> i32;
    fn actor_player_tilt(&self, actor: ActorId) -> f32;
    fn actor_player_recoil(&self, actor: ActorId) -> f32;
    fn actor_set_player_boxer(&mut self, actor: ActorId, on: bool);
    fn actor_set_player_sniper_mode(&mut self, actor: ActorId, on: bool);
    fn actor_player_invalidate_car_damage(&mut self, player: ActorId, car: ActorId);
    fn actor_bridge_set_titanic(&mut self, bridge: ActorId, on: bool);
    fn actor_car_remove_roof(&mut self, car_frame: FrameId, remove: bool);
    fn actor_car_set_owner(&mut self, car: ActorId, owner: Option<ActorId>, seat: i32, param: f32);
    fn actor_car_steer(&self, car: ActorId) -> f32;
    fn actor_car_steer_max(&self, car: ActorId) -> f32;
    fn actor_car_size_y(&self, car: ActorId, flag: bool) -> f32;
    fn actor_car_pivot_y(&self, car: ActorId, flag: bool) -> f32;
    fn actor_car_external_impulse(
        &mut self,
        car: ActorId,
        impulse: Vec3,
        pos: Vec3,
        mode: i32,
        scale: Vec3,
    );
    fn actor_human_colls(&self, actor: ActorId) -> Vec<CollId>;
    fn actor_can_hit_filter_human(&self, shooter: ActorId, target: ActorId) -> bool;
    fn actor_test_shot_collision(
        &mut self,
        actor: ActorId,
        old_pos: Vec3,
        delta: Vec3,
        dist_sq: f32,
    ) -> i32;
    fn actor_hit(
        &mut self,
        actor: ActorId,
        hit_type: u32,
        dir: Vec3,
        pos: Vec3,
        normal: Vec3,
        power: f32,
        attacker: Option<ActorId>,
        bone: i32,
        frame: Option<FrameId>,
    ) -> bool;
    fn actor_get_material_id(&self, actor: ActorId, frame: FrameId) -> i32;
    fn actor_get_phthing_material(&self, actor: ActorId) -> i32;
    fn actor_invalidate_actor_reg(&mut self, holder: ActorId, target: ActorId);
    fn actor_invalidate_actor(&mut self, holder: ActorId, target: ActorId);
    fn actor_set_move_coll(&mut self, actor: ActorId, coll: Option<CollId>);
    fn actor_as_program(&self, actor: ActorId) -> Option<ProgramId>;
    fn actor_force_death(&mut self, actor: ActorId);
    fn create_grenade_actor(&mut self, frame: FrameId) -> Option<ActorId>;
    fn configure_grenade_actor(&mut self, spawn: &GrenadeSpawn);
    fn unload_actor(&mut self, actor: ActorId) -> bool;
    fn del_actor(&mut self, actor: ActorId) -> bool;
    fn frm_act_buff_store_active_actor(&mut self, actor: ActorId) -> bool;
    fn frm_act_buff_remove_active_actor(&mut self, actor: ActorId);
    fn del_not_me_actors(&mut self);
    fn is_car_in_garage(&self, car: ActorId) -> bool;
    fn garage_game_done(&mut self, cars: &[ActorId]);

    // Collisions & materials
    fn material_info(&self, mat: u8) -> MaterialInfo;
    fn num_materials(&self) -> usize;
    fn collision_dyn_insert(&mut self, coll: &DynamicCollObject);
    fn collision_dyn_erase(&mut self, coll_id: CollId);
    fn collision_dyn_set_excluded(&mut self, excluded: &[CollId]);
    fn collision_dyn_clear_excluded(&mut self);
    fn collision_test_line_h_dynamic(
        &mut self,
        old_pos: Vec3,
        delta: Vec3,
        flags: u32,
    ) -> Option<DynamicLineHit>;
    fn collision_test_line_h_static(
        &mut self,
        pos: Vec3,
        dir: Vec3,
        flags: u32,
    ) -> Option<StaticLineHit>;
    fn collision_test_line_v(
        &mut self,
        from: Vec3,
        dir: Vec3,
        flags1: u32,
        flags2: u32,
    ) -> Option<StaticLineHit>;
    fn collision_test_col_hierarchy(
        &mut self,
        old_pos: Vec3,
        delta: Vec3,
        root: Option<FrameId>,
    ) -> Option<HierarchyLineHit>;
    fn collision_disable_static(&mut self, coll_id: CollId);
    fn collision_dyn_optimize_tick(&mut self);
    fn collision_game_done(&mut self);
    fn del_frame_for_possible_coll(&mut self, frame: FrameId);

    // Animations & driver models
    fn anim_cache_create(&mut self, name: &str) -> Option<AnimSetId>;
    fn anim_set_release(&mut self, set: AnimSetId);
    fn model_set_animation(
        &mut self,
        model: FrameId,
        set: AnimSetId,
        slot: u32,
        blend: f32,
        flags: u32,
    );
    fn model_stop_animation(&mut self, model: FrameId, slot: u32);
    fn model_set_anim_time(&mut self, model: FrameId, slot: u32, time: i32);
    fn model_tick(&mut self, model: FrameId, dt: u32);
    fn human_hide_legs(&mut self, model: FrameId, hide: bool);
    fn clear_no_base_tracks(&mut self);
    fn clear_game_anim_models(&mut self);

    // Effects, particles, glass, crash models, subsystems
    fn create_particle(
        &mut self,
        particle_id: i32,
        pos: Vec3,
        normal: Vec3,
        flags: u32,
        frame: Option<FrameId>,
    );
    fn is_particle_alive(&self, particle_id: i32) -> bool;
    fn destroy_particle(&mut self, particle_id: i32);
    fn pause_particle(&mut self, particle_id: i32, emitting: bool);
    fn break_glass(&mut self, frame: FrameId, dir: Vec3, sound: &str, flag: bool);
    fn create_crash_model(&mut self, frame: FrameId, pos: Vec3, dir: Vec3, power: f32);
    fn destroy_control_signal(
        &mut self,
        coll_id: CollId,
        hit_pos: Vec3,
        from: Vec3,
        dir: Vec3,
        shooter: Option<ActorId>,
    );
    fn crash_obj_count(&self) -> usize;
    fn destroy_outermost_crash_object(&mut self);

    // Mission subsystems (traffic, AI, racing, dabing, programs, etc.)
    fn traffic_car_cleanup(&mut self, car: ActorId);
    fn traffic_free_dyn_coll_elements(&mut self);
    fn traffic_clear_elements(&mut self);
    fn traffic_tick_elements(&mut self, dt: u32);
    fn traffic_new_panic(&mut self, pos: Vec3);
    fn traffic_set_active_generator(&mut self, cam_pos: Vec3);
    fn inter_city_game_done(&mut self);
    fn global_program_run(&mut self, name: &str);
    fn global_program_game_done(&mut self);
    fn program_done(&mut self, prog: ProgramId);
    fn program_bind_actor(&mut self, prog: ProgramId, reg: i32, actor: ActorId);
    fn mission_restore_settings(&mut self);
    fn clear_sectors_for_sounds(&mut self);
    fn racing_exists(&self) -> bool;
    fn racing_is_mission_race(&self) -> bool;
    fn racing_game_done(&mut self);
    fn racing_destroy(&mut self);
    fn racing_tick(&mut self, dt: u32);
    fn racing_mission6_execute_loop(&mut self) -> u32;
    fn effects_mission_done(&mut self);
    fn effects_client_tick(&mut self, dt: u32);
    fn ff_game_done(&mut self);
    fn ff_tick(&mut self, dt: u32);
    fn blood_game_done(&mut self);
    fn blood_tick(&mut self, dt: u32);
    fn glass_done(&mut self);
    fn glass_tick(&mut self, dt: u32);
    fn debris_done(&mut self);
    fn debris_tick(&mut self, dt: u32);
    fn rmorf_done(&mut self);
    fn rmorf_tick(&mut self, dt: u32);
    fn sledovacka_done(&mut self);
    fn sledovacka_tick(&mut self, dt: u32);
    fn sledovacka_remove_car(&mut self, car: ActorId);
    fn shvestky_done(&mut self);
    fn shvestky_tick(&mut self, dt: u32);
    fn compass_deactivate(&mut self);
    fn dabing_done(&mut self);
    fn dabing_tick(&mut self, dt: u32);
    fn dabing_invalidate(&mut self, actor: ActorId);
    fn ai_game_done(&mut self);
    fn ai_tick(&mut self, dt: u32);
    fn ai_invalidate_actor(&mut self, actor: ActorId);
    fn tick_car_sound_manager(&mut self);
}

// ============================================================================
// GameMissionCore (`C_game` Part A State + All 28 Ported Methods)
// ============================================================================

#[derive(Clone, Debug)]
pub struct GameMissionCore {
    pub initialized: bool,
    pub game_done: bool,
    pub mission_end: i32,
    pub mission_passed: bool,
    pub game_failed: bool,
    pub clear_diff_data: bool,
    pub night_mission: bool,
    pub anim_preload: bool,
    pub heal_cheat: bool,
    pub score_on: bool,
    pub score: i32,

    pub game_time: i64,
    pub game_frames: u64,
    pub init_frames: u64,
    pub death_fade_time: i64,

    pub player: Option<ActorId>,
    pub camera_human: Option<ActorId>,
    pub taxi_passenger: Option<ActorId>,
    pub don_ocas: Option<ActorId>,
    pub player_speed: f32,
    pub player_pos: Vec3,
    pub camera_rot_repair: bool,
    pub camera_rot: Quat,

    pub active_actors: Vec<ActorId>,
    pub inactive_actors: Vec<ActorId>,
    pub act_state_changed: bool,
    pub dead_humans: Vec<ActorId>,
    pub temporary_actors: Vec<ActorId>,
    pub removed_actors: Vec<ActorId>,
    pub carried_actors: Vec<ActorId>,
    pub death_actors: Vec<ActorId>,
    pub invisible_actors: Vec<InvisibleActor>,
    pub find_actors: Vec<FindActor>,

    pub frame_placements: Vec<FramePlacement>,
    pub hidden_frames: Vec<FrameId>,
    pub created_frames: Vec<FrameId>,
    pub box_placement_temp: Vec<BoxPlacementTemp>,
    pub boxes: Vec<BoxPlacement>,
    pub box_dests: Vec<BoxDest>,
    pub dest_object_id: UsingObjectId,
    pub dest_object: UsingObject,
    pub using_object: UsingObjectRegistry,

    pub diff_frames: Vec<FrameId>,
    pub diff_actors: Vec<ActorId>,
    pub diff_programs: Vec<ProgramId>,

    pub traffic_timer: PeriodicTimer,
    pub semaphore_timer: PeriodicTimer,
    pub semaphore_phase_x: usize,
    pub semaphore_phase_z: usize,
    pub semaphores: Vec<Semaphore>,
    pub road_blocks: Vec<RoadBlock>,
    pub telephones: Vec<Telephone>,
    pub signal_mark_idx: Vec<u16>,
    pub taxi_points: Vec<FrameId>,

    pub shadow_temp: Vec<ShadowTemp>,
    pub shadow_items: Vec<ShadowItem>,
    pub car_shadow_items: Vec<ShadowItem>,
    pub shadow_timer: PeriodicTimer,
    pub human_shadows_next: bool,
    pub free_shadow_names: Vec<String>,

    pub lightness: Vec<LightnessEntry>,
    pub lightness_next: usize,
    pub actor_lightness: bool,
    pub light_cache: Vec<FrameId>,
    pub light_cache_time: i64,

    pub hydrants: Vec<Hydrant>,
    pub stop_sounds: Vec<StopSound>,
    pub paused_i_shows: Vec<i32>,
    pub sound_play: Vec<SoundPlay>,
    pub sound_play_timer: PeriodicTimer,
    pub next_sound_number: i32,
    pub sounds_fading: i32,

    pub shoots: Vec<Shoot>,
    pub fires: Vec<FireInstance>,
    pub smoke_trails: Vec<Option<SmokeTrailSlot>>,
    pub num_smoke_trails: usize,
    pub cartridges: Vec<Option<CartridgeSlot>>,
    pub num_cartridges: usize,
    pub shotgun_shells: Vec<Option<CartridgeSlot>>,
    pub num_shotgun_shells: usize,
    pub holes: Vec<Option<FrameId>>,
    pub num_holes: usize,
    pub hole_models: Vec<FrameId>,

    pub track_projectors: Vec<TrackProjector>,
    pub track_textures: Vec<Option<TextureId>>,
    pub track_projector_next: usize,
    pub growing_projectors: usize,

    pub cartridge_sounds: Vec<Option<SoundId>>,
    pub shoot_sounds: Vec<Option<SoundId>>,
    pub shoot_lights: Vec<ShootLight>,
    pub delayed_sounds: Vec<DelayedSound>,
    pub scratches: Vec<Scratch>,

    pub timeout_program: Option<ProgramId>,
    pub timeout_event: i32,
    pub player_fire_program: Option<ProgramId>,
    pub player_fire_event: i32,
    pub player_horn_program: Option<ProgramId>,
    pub player_horn_event: i32,
    pub player_wfall_program: Option<ProgramId>,
    pub player_wfall_event: i32,
    pub npc_kill_events: Vec<NpcKillEvent>,

    pub driver_men: Vec<DriverMan>,
    pub wheel_anim_time: f32,
    pub wheel_anim_time_formula: f32,

    pub race6_state: i32,
    pub race6_result: Option<f32>,

    pub cheat_keys: Vec<u8>,
    pub cheats: u32,

    pub i_shows: Vec<IShowEntry>,
    pub i_show_fades: Vec<IShowFade>,
    pub next_i_show_id: i32,
    pub city_music_areas: Vec<FrameId>,
    pub city_music_time: i64,
    pub city_music_area: Option<FrameId>,
    pub city_music: i32,
    pub city_music_old: i32,
    pub city_music_paused: bool,
    pub film_music_streams: Vec<i32>,

    pub kiss_frame: Option<FrameId>,
    pub kiss_gun_models: [Option<FrameId>; 2],
    pub kiss_guns: [Option<FrameId>; 2],
    pub kiss_cartridges: [Option<FrameId>; 2],
    pub kiss_car: Option<ActorId>,
    pub kiss_target: Option<ActorId>,
    pub kiss_shoot_time: i64,
    pub kiss_find_time: i64,

    pub scream_areas: Vec<ScreamArea>,
    pub camera_scream_areas: u16,
    pub scream_areas_time: i64,

    pub weather_on: bool,
    pub weather_count: u32,
    pub weather_buffer: i32,

    pub sheet: Option<FrameId>,
    pub unknown_365c: Option<FrameId>,
    pub money: Option<FrameId>,

    pub car_sounds: i32,
    pub car_sounds_time: i64,
    pub car_sounds_short: bool,

    pub item_blur: bool,
    pub item_blurs: Vec<ItemBlur>,

    pub rng: MissionRng,
    next_coll_id: u32,
}

impl Default for GameMissionCore {
    fn default() -> Self {
        Self::new()
    }
}

impl GameMissionCore {
    pub fn new() -> Self {
        let mut using_object = UsingObjectRegistry::default();
        let dest_object_id = using_object.allocate_id();
        let dest_object = UsingObject {
            id: dest_object_id,
            ..UsingObject::default()
        };
        let mut track_projectors = Vec::with_capacity(MAX_TRACK_PROJECTORS);
        for idx in 0..MAX_TRACK_PROJECTORS {
            track_projectors.push(TrackProjector {
                coll: DynamicCollObject {
                    id: CollId(10_000 + idx as u32),
                    ..DynamicCollObject::default()
                },
                ..TrackProjector::default()
            });
        }
        Self {
            initialized: false,
            game_done: false,
            mission_end: MISSION_END_NONE,
            mission_passed: false,
            game_failed: false,
            clear_diff_data: false,
            night_mission: false,
            anim_preload: true,
            heal_cheat: true,
            score_on: false,
            score: 0,
            game_time: 0,
            game_frames: 0,
            init_frames: 0,
            death_fade_time: 7000,
            player: None,
            camera_human: None,
            taxi_passenger: None,
            don_ocas: None,
            player_speed: 0.0,
            player_pos: Vec3::ZERO,
            camera_rot_repair: false,
            camera_rot: Quat::IDENTITY,
            active_actors: Vec::new(),
            inactive_actors: Vec::new(),
            act_state_changed: false,
            dead_humans: Vec::new(),
            temporary_actors: Vec::new(),
            removed_actors: Vec::new(),
            carried_actors: Vec::new(),
            death_actors: Vec::new(),
            invisible_actors: Vec::new(),
            find_actors: Vec::new(),
            frame_placements: Vec::new(),
            hidden_frames: Vec::new(),
            created_frames: Vec::new(),
            box_placement_temp: Vec::new(),
            boxes: Vec::new(),
            box_dests: Vec::new(),
            dest_object_id,
            dest_object,
            using_object,
            diff_frames: Vec::new(),
            diff_actors: Vec::new(),
            diff_programs: Vec::new(),
            traffic_timer: PeriodicTimer {
                time: 0,
                period: 6000,
            },
            semaphore_timer: PeriodicTimer {
                time: 0,
                period: 3000,
            },
            semaphore_phase_x: 0,
            semaphore_phase_z: 5,
            semaphores: Vec::new(),
            road_blocks: Vec::new(),
            telephones: Vec::new(),
            signal_mark_idx: Vec::new(),
            taxi_points: Vec::new(),
            shadow_temp: Vec::new(),
            shadow_items: Vec::new(),
            car_shadow_items: Vec::new(),
            shadow_timer: PeriodicTimer {
                time: 0,
                period: 823,
            },
            human_shadows_next: true,
            free_shadow_names: Vec::new(),
            lightness: Vec::new(),
            lightness_next: 0,
            actor_lightness: false,
            light_cache: Vec::new(),
            light_cache_time: -1,
            hydrants: Vec::new(),
            stop_sounds: Vec::new(),
            paused_i_shows: Vec::new(),
            sound_play: Vec::new(),
            sound_play_timer: PeriodicTimer {
                time: 0,
                period: 813,
            },
            next_sound_number: 0,
            sounds_fading: 0,
            shoots: Vec::new(),
            fires: Vec::new(),
            smoke_trails: vec![None; MAX_SMOKE_TRAILS],
            num_smoke_trails: 0,
            cartridges: vec![None; MAX_CARTRIDGES],
            num_cartridges: 0,
            shotgun_shells: vec![None; MAX_SHOTGUN_SHELLS],
            num_shotgun_shells: 0,
            holes: vec![None; MAX_HOLES],
            num_holes: 0,
            hole_models: Vec::new(),
            track_projectors,
            track_textures: vec![None; NUM_TRACK_TEXTURES],
            track_projector_next: 0,
            growing_projectors: 0,
            cartridge_sounds: vec![None; CARTRIDGE_SOUNDS],
            shoot_sounds: vec![None; NUM_SHOOT_SOUNDS],
            shoot_lights: vec![
                ShootLight {
                    light: None,
                    time: -1,
                    flags: 0,
                };
                NUM_SHOOT_LIGHTS
            ],
            delayed_sounds: vec![
                DelayedSound {
                    sound: None,
                    time: -1,
                };
                NUM_DELAYED_SOUNDS
            ],
            scratches: vec![Scratch::default(); MAX_SCRATCHES],
            timeout_program: None,
            timeout_event: 0,
            player_fire_program: None,
            player_fire_event: 0,
            player_horn_program: None,
            player_horn_event: 0,
            player_wfall_program: None,
            player_wfall_event: 0,
            npc_kill_events: Vec::new(),
            driver_men: Vec::new(),
            wheel_anim_time: 1000.0,
            wheel_anim_time_formula: 1000.0,
            race6_state: RACE6_STATE_NONE,
            race6_result: None,
            cheat_keys: Vec::new(),
            cheats: 0,
            i_shows: Vec::new(),
            i_show_fades: Vec::new(),
            next_i_show_id: 0,
            city_music_areas: Vec::new(),
            city_music_time: -1,
            city_music_area: None,
            city_music: -1,
            city_music_old: -1,
            city_music_paused: false,
            film_music_streams: Vec::new(),
            kiss_frame: None,
            kiss_gun_models: [None, None],
            kiss_guns: [None, None],
            kiss_cartridges: [None, None],
            kiss_car: None,
            kiss_target: None,
            kiss_shoot_time: 0,
            kiss_find_time: 0,
            scream_areas: Vec::new(),
            camera_scream_areas: 1,
            scream_areas_time: -1,
            weather_on: false,
            weather_count: 0,
            weather_buffer: -1,
            sheet: None,
            unknown_365c: None,
            money: None,
            car_sounds: 0,
            car_sounds_time: 0,
            car_sounds_short: false,
            item_blur: false,
            item_blurs: Vec::new(),
            rng: MissionRng::default(),
            next_coll_id: 20_000,
        }
    }

    fn alloc_coll_id(&mut self) -> CollId {
        self.next_coll_id = self.next_coll_id.wrapping_add(1).max(20_000);
        CollId(self.next_coll_id)
    }

    // ------------------------------------------------------------------------
    // 1. C_game::GetActiveActors (0x51ad90 / RVA 0x11ad90, game.h)
    // ------------------------------------------------------------------------

    /// Returns the slice of active actors ticked each frame (`C_game::GetActiveActors`).
    pub fn get_active_actors(&self) -> &[ActorId] {
        &self.active_actors
    }

    // ------------------------------------------------------------------------
    // 2. C_game::GetTelephones (0x51ada0 / RVA 0x11ada0, game.h)
    // ------------------------------------------------------------------------

    /// Returns the slice of mission telephones (`C_game::GetTelephones`).
    pub fn get_telephones(&self) -> &[Telephone] {
        &self.telephones
    }

    // ------------------------------------------------------------------------
    // 3. C_game::Done (0x5a3c60 / RVA 0x1a3c60, game.cpp)
    // ------------------------------------------------------------------------

    /// Tears down the active mission game state (`C_game::Done`).
    /// Returns `false` if the game was not initialized.
    pub fn done<W: MissionWorld>(&mut self, world: &mut W) -> bool {
        if !self.initialized {
            return false;
        }
        world.stop_all_scene_sounds();
        self.item_blur_done_internal(world);

        world.render_please_wait();
        if world.cutscene_is_playing() {
            world.cutscene_close();
            world.camera_unlock(false);
        }

        world.indicators_done_cleanup();
        world.objectives_clear();
        self.stop_sounds.clear();
        self.paused_i_shows.clear();
        self.del_all_hydrants_internal(world);
        self.game_done = true;
        self.lightness.clear();

        for light in self.light_cache.iter().rev().copied() {
            world.set_frame_on(light, true);
        }
        self.light_cache.clear();

        world.global_program_run("GameDoneStart");
        if world.camera_mode() == CAMERA_CP_SNIPER {
            world.camera_set_sniper_mode(false);
        }
        world.camera_link(None);
        world.camera_game_done();
        world.camera_set_camera(None);
        if let Some(cam) = world.active_camera() {
            let primary = world.primary_sector();
            world.link_frame(cam, primary, 1);
            world.update_frame(cam);
        }
        world.camera_reset();

        // Clean up traffic cars
        let global_actors = world.global_actors();
        let mut traffic_cars = Vec::new();
        for actor in global_actors.into_iter().rev() {
            if world.actor_type(actor) == ACTOR_TRAFFIC_CAR {
                traffic_cars.push(actor);
            }
        }
        for car in traffic_cars.into_iter().rev() {
            world.traffic_car_cleanup(car);
        }

        world.shvestky_done();
        self.death_actors.clear();

        // Garage cars leave carried_actors
        let mut i = 0;
        while i < self.carried_actors.len() {
            let act = self.carried_actors[i];
            if world.actor_type(act) == ACTOR_CAR && world.is_car_in_garage(act) {
                self.carried_actors.swap_remove(i);
            } else {
                i += 1;
            }
        }

        let (nm0, _nm1) = world.new_mission_actors();
        let mut garage_cars = Vec::new();
        if let Some(act) = nm0 {
            if world.actor_type(act) == ACTOR_CAR {
                garage_cars.push(act);
            }
        }
        world.garage_game_done(&garage_cars);

        world.blood_game_done();
        if let Some(p) = self.player {
            world.actor_set_player_sniper_mode(p, false);
        }

        if world.racing_exists() && self.anim_preload {
            world.racing_game_done();
            if world.racing_is_mission_race() {
                world.racing_destroy();
            }
        }

        world.effects_mission_done();
        self.clear_diff_data(world);
        world.ff_game_done();
        world.cutscene_set_state(CUTSCENE_IDLE);
        world.clear_no_base_tracks();

        for dm in self.driver_men.iter().rev() {
            world.model_stop_animation(dm.model, dm.anim);
            world.human_hide_legs(dm.model, false);
        }
        self.driver_men.clear();

        self.free_semaphores_internal(world);
        self.city_music_areas.clear();
        world.console_unreg_and_clear();

        for item in self.shadow_items.iter().rev() {
            if let Some(model) = item.model {
                world.link_frame(model, None, 0);
                world.close_frame(model);
                world.release_frame(model);
                world.update_frame(item.frame);
            }
        }
        self.shadow_items.clear();

        for item in self.car_shadow_items.iter().rev() {
            if let Some(model) = item.model {
                world.link_frame(model, None, 0);
                world.close_frame(model);
                world.release_frame(model);
                world.update_frame(item.frame);
            }
        }
        self.car_shadow_items.clear();

        self.fires.clear();
        self.using_object.clear_objects();
        self.using_object.clear_invalid_items();
        self.clear_temporary_actors_internal(world);
        self.removed_actors.clear();

        {
            let actors = world.mission_actors();
            world.traffic_free_dyn_coll_elements();
            world.inter_city_game_done();
            for act in actors.into_iter().rev() {
                if world.actor_from_mission(act) && world.actor_type(act) == ACTOR_CAR {
                    if world.actor_state(act) == ACTSTATE_NONE
                        || !world.frm_act_buff_store_active_actor(act)
                    {
                        world.actor_game_done(act);
                    }
                } else {
                    world.actor_game_done(act);
                }
            }
        }

        world.traffic_clear_elements();
        if let Some(don) = self.don_ocas.take() {
            world.actor_release(don);
        }

        self.active_actors.clear();
        self.inactive_actors.clear();
        self.dead_humans.clear();
        world.del_not_me_actors();
        world.ai_game_done();
        world.clear_game_anim_models();
        self.player = None;
        world.glass_done();
        world.debris_done();
        world.sledovacka_done();
        self.npc_kill_events.clear();
        self.clear_effects_internal(world);
        world.compass_deactivate();
        world.dabing_done();
        self.shoots.clear();

        for p in self.track_projectors.iter_mut().rev() {
            if p.in_collision {
                world.collision_dyn_erase(p.coll.id);
                p.in_collision = false;
            }
            if let Some(frm) = p.frame {
                world.link_frame(frm, None, 0);
            }
        }
        for s in self.scratches.iter().rev() {
            if let Some(frm) = s.frame {
                world.link_frame(frm, None, 0);
            }
        }
        for slot in self.cartridges.iter().flatten() {
            world.link_frame(slot.frame, None, 0);
        }
        for slot in self.shotgun_shells.iter().flatten() {
            world.link_frame(slot.frame, None, 0);
        }
        for h in self.holes.iter().flatten() {
            world.link_frame(*h, None, 0);
        }
        for snd in self.cartridge_sounds.iter().flatten() {
            world.sound_set_on(*snd, false, false);
        }
        for snd in self.shoot_sounds.iter().flatten() {
            world.sound_set_on(*snd, false, false);
        }
        for sl in &self.shoot_lights {
            if let Some(lt) = sl.light {
                world.light_unlink_and_disable(lt);
            }
        }
        for ds in &self.delayed_sounds {
            if let Some(snd) = ds.sound {
                world.sound_set_on(snd, false, false);
            }
        }

        world.rmorf_done();
        world.indicators_set_flags(0);

        while let Some(last) = self.boxes.last() {
            let frm = last.frame;
            self.box_placement_del(world, frm);
        }
        self.boxes.clear();
        self.box_dests.clear();
        self.box_placement_temp.clear();

        for frm in self.created_frames.iter().rev().copied() {
            world.link_frame(frm, None, 0);
            world.release_frame(frm);
        }
        self.created_frames.clear();

        for frm in self.hidden_frames.iter().rev().copied() {
            world.set_frame_on(frm, true);
        }
        self.hidden_frames.clear();

        for fp in self.frame_placements.iter().rev() {
            world.set_frame_on(fp.frame, fp.on);
            world.set_frame_pos(fp.frame, fp.pos);
            world.set_frame_rot(fp.frame, fp.rot);
            world.set_frame_scale(fp.frame, fp.scale);
            world.link_frame(fp.frame, fp.parent, 0);
            world.update_frame(fp.frame);
        }
        self.frame_placements.clear();

        world.collision_game_done();
        self.road_blocks.clear();
        self.telephones.clear();
        self.taxi_points.clear();
        self.signal_mark_idx.clear();

        if world.base_cache_is_open() {
            world.base_cache_visible_all_frames();
        }
        world.global_program_run("GameDoneEnd");
        world.global_program_game_done();
        self.destroy_i_show_all_internal(world);

        if let Some(kf) = self.kiss_frame.take() {
            world.release_frame(kf);
        }
        for slot in &mut self.kiss_gun_models {
            if let Some(m) = slot.take() {
                world.release_frame(m);
            }
        }

        world.mission_restore_settings();
        world.clear_sectors_for_sounds();

        for act in self.carried_actors.iter().rev().copied() {
            world.frm_act_buff_remove_active_actor(act);
            if world.actor_type(act) == ACTOR_CAR {
                world.actor_set_own_frame(act, false);
            }
            world.del_actor(act);
        }
        self.carried_actors.clear();

        // Remove temporary cars from mission actors (restart-on-delete loop)
        let mut temp_car_guard = 0usize;
        while temp_car_guard < 4096 {
            temp_car_guard += 1;
            let actors = world.mission_actors();
            let found = actors
                .into_iter()
                .find(|&a| world.actor_type(a) == ACTOR_CAR && world.actor_is_temporary_car(a));
            if let Some(car) = found {
                world.frm_act_buff_remove_active_actor(car);
                if !world.del_actor(car) {
                    break;
                }
            } else {
                break;
            }
        }

        if let Some(s) = self.sheet {
            world.link_frame(s, None, 0);
        }
        if let Some(u) = self.unknown_365c {
            world.link_frame(u, None, 0);
        }
        if let Some(m) = self.money {
            world.link_frame(m, None, 0);
        }

        world.weather_set_param(WS_PARAM_ON, u32::from(self.weather_on));
        world.weather_set_param(WS_PARAM_COUNT, self.weather_count);
        self.free_shadow_names.clear();
        self.initialized = false;
        true
    }

    // ------------------------------------------------------------------------
    // 4. C_game::Tick (0x5a51c0 / RVA 0x1a51c0, game.cpp)
    // ------------------------------------------------------------------------

    /// Advances one simulation frame of the mission (`C_game::Tick`).
    pub fn tick<W: MissionWorld>(&mut self, world: &mut W, time: u32) {
        if !self.initialized {
            return;
        }

        // Weather buffer preparation
        if self.weather_buffer > 0 {
            world.weather_reset();
            world.weather_set_param(WS_PARAM_ON, 1);
            world.weather_set_param(WS_PARAM_COUNT, self.weather_buffer as u32);
            self.weather_buffer = 0;
        } else if self.weather_buffer == 0 {
            world.weather_set_param(WS_PARAM_ON, 0);
            self.weather_buffer = -1;
        }

        // Mission failed or player dead failure menus
        if !world.racing_exists() {
            if self.game_failed && world.indicators_fade_in_out_get_state() {
                if world.indicators_fade_in_out_is_dark() {
                    world.stop_all_scene_sounds();
                    let res = world.execute_game_failed_menu(GAMEFAILED_REASON_MISSION);
                    self.apply_game_failed_result(res);
                    world.indicators_fade_in_out(false, 0, 0);
                } else {
                    world.indicators_fade_in_out(true, 1000, 0);
                }
            }
            if let Some(p) = self.player {
                if world.actor_is_dead(p) {
                    if self.death_fade_time < 0 {
                        if world.indicators_fade_in_out_get_state() {
                            if world.indicators_fade_in_out_is_dark() {
                                world.stop_all_scene_sounds();
                                let res =
                                    world.execute_game_failed_menu(GAMEFAILED_REASON_PLAYER_DEAD);
                                self.apply_game_failed_result(res);
                                world.indicators_fade_in_out(false, 0, 0);
                            } else {
                                world.indicators_fade_in_out(true, 1000, 0);
                            }
                        }
                    } else {
                        self.death_fade_time = self.death_fade_time.saturating_sub(i64::from(time));
                    }
                }
            }
        }

        if !self.find_actors.is_empty() {
            self.find_actors_vect_internal(world);
        }

        self.game_time = self.game_time.saturating_add(i64::from(time));
        self.game_frames = self.game_frames.saturating_add(1);
        self.init_frames = self.init_frames.saturating_add(1);
        let render_num = world.scene_render_number();
        world.mission_set_render_number(render_num);

        // Player (or camera) speed calculation
        let speed_frame = self
            .player
            .and_then(|p| world.actor_frame(p))
            .or_else(|| world.active_camera());
        if let Some(frm) = speed_frame {
            let pos = world.frame_world_pos(frm).sanitized();
            let d = pos.sub(self.player_pos);
            let mag = d.magnitude();
            let speed = if time > 0 {
                (1000.0 / (time as f32)) * mag
            } else {
                mag * 1000.0
            };
            self.player_speed = if speed.is_finite() { speed } else { 0.0 };
            self.player_pos = pos;
        }

        if world.crash_obj_count() > 20 {
            world.destroy_outermost_crash_object();
        }

        // Tick active actors
        let mut idx = 0;
        while idx < self.active_actors.len() {
            let act = self.active_actors[idx];
            world.actor_tick(act, time);
            idx += 1;
        }

        if !self.dead_humans.is_empty() {
            self.tick_dead_humans_internal(world, time);
        }
        world.traffic_tick_elements(time);
        if !self.death_actors.is_empty() {
            self.death_actor_process_internal(world);
        }
        if self.clear_diff_data {
            self.clear_diff_data = false;
            self.clear_diff_data(world);
        }

        // Invisible actors sleep/wake at most every 6th frame
        let scene_rn = world.scene_render_number();
        for entry in self.invisible_actors.iter_mut().rev() {
            if self.game_frames.saturating_sub(entry.frame) <= 5 {
                continue;
            }
            let act = entry.actor;
            match world.actor_state(act) {
                ACTSTATE_ACTIVE => {
                    if !world.actor_is_rendered(act) {
                        world.actor_set_state(act, ACTSTATE_INACTIVE);
                        self.act_state_changed = true;
                        entry.frame = self.game_frames;
                    }
                }
                ACTSTATE_INACTIVE => {
                    if let Some(f) = world.actor_frame(act) {
                        let ftype = world.frame_type(f);
                        let seen = if ftype == FRAME_MODEL || ftype == FRAME_VISUAL {
                            world.frame_render_number(f) == scene_rn
                        } else {
                            true
                        };
                        if seen {
                            world.actor_set_state(act, ACTSTATE_ACTIVE);
                            self.act_state_changed = true;
                            entry.frame = self.game_frames;
                        }
                    }
                }
                _ => {}
            }
        }
        if self.act_state_changed {
            self.change_act_state_internal(world);
        }

        // Camera tilt, tick, and first-6-frames texture warm-up sweep
        let tilt = if let Some(p) = self.player {
            let raw = world.actor_player_tilt(p) - world.actor_player_recoil(p) * 0.1;
            if raw.is_finite() {
                raw
            } else {
                0.5
            }
        } else {
            0.5
        };
        world.camera_set_tilt(tilt);
        world.camera_tick(time);
        if self.init_frames < 7 {
            if let Some(cam) = world.active_camera() {
                match self.init_frames {
                    0..=2 => world.set_frame_dir(cam, Vec3::new(1.0, 0.0, 0.0), 0.0),
                    3 => world.set_frame_dir(cam, Vec3::new(-1.0, 0.0, 0.0), 0.0),
                    4 => world.set_frame_dir(cam, Vec3::new(0.0, 0.0, 1.0), 0.0),
                    5 => world.set_frame_dir(cam, Vec3::new(0.0, 0.0, -1.0), 0.0),
                    6 if self.camera_rot_repair => {
                        self.camera_rot_repair = false;
                        world.set_frame_rot(cam, self.camera_rot);
                    }
                    _ => {}
                }
                world.update_frame(cam);
            }
        }

        self.flush_removed_actors_internal(world);

        world.dabing_tick(time);
        self.set_active_traffic_p_internal(world, time);
        self.tick_shoot(world, time);
        world.glass_tick(time);
        world.debris_tick(time);
        self.tick_effects_internal(world, time);
        self.tick_shadows_internal(world, time);
        world.rmorf_tick(time);
        world.sledovacka_tick(time);
        world.effects_client_tick(time);
        world.blood_tick(time);
        world.ff_tick(time);
        world.shvestky_tick(time);
        self.shoot_light_tick_internal(world, time);
        self.light_cache_tick_internal(world, time);
        world.ai_tick(time);
        self.tick_hydrant_internal(world);

        if !self.scream_areas.is_empty() {
            if self.scream_areas_time < 0 {
                self.scream_areas_time = 513;
                self.tick_scream_areas_internal(world);
            } else {
                self.scream_areas_time = self.scream_areas_time.saturating_sub(i64::from(time));
            }
        }

        if self.act_state_changed {
            self.change_act_state_internal(world);
        }
        self.flush_removed_actors_internal(world);

        // Car sound manager (alternating 200 ms / 800 ms)
        if self.car_sounds > 0 {
            self.car_sounds_time = self.car_sounds_time.saturating_sub(i64::from(time));
            if self.car_sounds_time < 0 {
                self.car_sounds_short = !self.car_sounds_short;
                self.car_sounds_time = if self.car_sounds_short { 200 } else { 800 };
                world.tick_car_sound_manager();
            }
        }

        // Video/music fades
        let music_vol = world.options().music_volume;
        let mut m = 0;
        while m < self.i_show_fades.len() {
            self.i_show_fades[m].time = self.i_show_fades[m].time.saturating_add(i64::from(time));
            let fade = self.i_show_fades[m];
            if fade.time >= fade.length {
                if self.has_i_show(fade.id) {
                    if fade.to < 0.005 && fade.to < fade.from {
                        world.i_show_stop(fade.id);
                        if fade.id == self.city_music_old {
                            self.destroy_i_show_internal(world, self.city_music_old);
                            self.city_music_old = -1;
                        }
                    } else {
                        self.i_show_store_volume_internal(fade.id, fade.to);
                        world.i_show_set_volume(fade.id, music_vol * fade.to);
                    }
                }
                self.i_show_fades.swap_remove(m);
            } else {
                if self.has_i_show(fade.id) && fade.length > 0 {
                    let frac = (fade.time as f32) / (fade.length as f32);
                    let vol = frac * (fade.to - fade.from) + fade.from;
                    let vol = if vol.is_finite() { vol } else { fade.from };
                    world.i_show_set_volume(fade.id, music_vol * vol);
                    self.i_show_store_volume_internal(fade.id, vol);
                }
                m += 1;
            }
        }

        // Looping videos restarted at end
        for i in (0..self.i_shows.len()).rev() {
            let id = self.i_shows[i].id;
            if (self.i_shows[i].flags & ISHOWF_LOOP) != 0
                && self.i_shows[i].open
                && world.i_show_get_event(id) == ISHOW_EVENT_STOPPED
            {
                world.i_show_set_current_pos(id, 0);
                world.i_show_play(id);
            }
        }

        // Semaphores phase progression
        if self.semaphore_timer.tick(time) {
            self.semaphore_phase_x = (self.semaphore_phase_x + 1) % SEMAPHORE_LIGHTS.len();
            self.semaphore_phase_z = (self.semaphore_phase_z + 1) % SEMAPHORE_LIGHTS.len();
            self.tick_semaphores_internal(world);
        }

        if !self.city_music_paused {
            self.tick_city_music_internal(world, time);
        }

        // Fires tick & expire
        let mut f = 0;
        while f < self.fires.len() {
            if self.fires[f].tick(time) {
                f += 1;
            } else {
                self.fires.swap_remove(f);
            }
        }

        // Racing tick
        if world.racing_exists() && self.anim_preload {
            let run = if world.racing_is_mission_race() {
                self.race6_state != RACE6_STATE_NONE
            } else {
                true
            };
            if run {
                world.racing_tick(time);
            }
        }

        // Driver steering-wheel animations
        self.tick_driver_man_internal(world);

        // Growing track projectors
        if self.growing_projectors > 0 {
            let next_idx = self.track_projector_next;
            for p in (0..self.track_projectors.len()).rev() {
                if self.track_projectors[p].in_collision && self.track_projectors[p].growing {
                    if let Some(frm) = self.track_projectors[p].frame {
                        let mut scale = world.frame_scale(frm).sanitized();
                        let old_s = self.track_projectors[p].scale;
                        if old_s.is_finite() && old_s.abs() > MRG_ZERO {
                            scale.x /= old_s;
                            scale.y /= old_s;
                        }
                        let mut new_s = old_s + (time as f32) * 0.0003;
                        let mut grown = false;
                        if !new_s.is_finite() || new_s >= 1.0 {
                            new_s = 1.0;
                            self.track_projectors[p].growing = false;
                            grown = true;
                            self.growing_projectors = self.growing_projectors.saturating_sub(1);
                        }
                        self.track_projectors[p].scale = new_s;
                        scale.x *= new_s;
                        scale.y *= new_s;
                        world.set_frame_scale(frm, scale);
                        world.update_frame(frm);
                        if grown {
                            if let Some(next_frm) =
                                self.track_projectors.get(next_idx).and_then(|tp| tp.frame)
                            {
                                world.projector_set_lock(next_frm, I3DLOCK_RECEIVERS);
                            }
                        }
                    }
                }
            }
        }

        // Mission 6 race execution
        if self.race6_state == RACE6_STATE_STARTED {
            self.race6_state = RACE6_STATE_RUNNING;
            self.car_sounds = 3;
            self.car_sounds_short = true;
            self.car_sounds_time = 0;
            let result = world.racing_mission6_execute_loop();
            self.race6_result = Some(result as f32);
            self.race6_state = RACE6_STATE_END;
        }

        // Delayed whizzing sounds
        for ds in self.delayed_sounds.iter_mut().rev() {
            if ds.time >= 0 {
                ds.time = ds.time.saturating_sub(i64::from(time));
                if ds.time < 0 {
                    if let Some(snd) = ds.sound {
                        world.sound_set_on(snd, true, false);
                    }
                }
            }
        }

        self.double_kiss(world, time);
        world.collision_dyn_optimize_tick();
        world.console_1_tick(time);
    }

    // ------------------------------------------------------------------------
    // 5. C_game::DoubleKiss (0x5a6d60 / RVA 0x1a6d60, game.cpp)
    // ------------------------------------------------------------------------

    /// Updates the car-mounted DoubleKiss auto-turret cheat (`C_game::DoubleKiss`).
    pub fn double_kiss<W: MissionWorld>(&mut self, world: &mut W, time: u32) {
        if (self.cheats & GAMEF_DOUBLEKISS) != 0 {
            if let (Some(kf), Some(player)) = (self.kiss_frame, self.player) {
                if let Some(car) = world
                    .actor_get_car(player)
                    .filter(|&c| world.actor_type(c) == ACTOR_CAR)
                {
                    if let Some(kc) = self.kiss_car {
                        self.kiss_find_time = self.kiss_find_time.saturating_sub(i64::from(time));
                        self.kiss_shoot_time = self.kiss_shoot_time.saturating_sub(i64::from(time));
                        if self.kiss_find_time < 0 {
                            self.kiss_find_time = 20;
                            if let Some(target) = self.kiss_target {
                                let pos = world.frame_world_pos(kf);
                                let Some(tfrm) = world.actor_frame(target) else {
                                    self.kiss_target = None;
                                    return;
                                };
                                let mut dir = world.frame_world_pos(tfrm);
                                match world.actor_type(target) {
                                    ACTOR_PLAYER | ACTOR_ENTITY => {
                                        dir.y += 1.3;
                                    }
                                    ACTOR_CAR => {
                                        let v = Vec3::new(
                                            self.rng.next_f32() - 0.5,
                                            self.rng.next_f32(),
                                            self.rng.next_f32(),
                                        );
                                        let mat = world.frame_matrix(tfrm);
                                        dir = mat.transform_point(v);
                                    }
                                    _ => {}
                                }
                                dir = dir.sub(pos);
                                let dist2 = dir.square();
                                let mut lost = world.actor_is_dead(target);
                                if !lost
                                    && world.actor_type(target) == ACTOR_ENTITY
                                    && world.actor_get_property(target, HUMAN_PROPERTY_ENERGY)
                                        < 0.01
                                {
                                    lost = true;
                                }
                                if dist2 > 50.0 * 50.0 || !dist2.is_finite() || lost {
                                    self.kiss_target = None;
                                    return;
                                }
                                dir = dir.safe_normalize();
                                world.set_frame_world_dir(kf, dir, 0.0);
                                world.update_frame(kf);

                                if self.kiss_shoot_time < 0 && dist2 < 50.0 * 50.0 {
                                    self.kiss_shoot_time = 250;
                                    for i in (0..2).rev() {
                                        let shot_dir = dir.safe_normalize();
                                        if let Some(cf) = self.kiss_cartridges[i] {
                                            self.new_cartidge(world, cf, shot_dir, false, false);
                                        }
                                        if let Some(gf) = self.kiss_guns[i] {
                                            let gun_pos = world.frame_world_pos(gf);
                                            self.new_shoot_internal(
                                                world,
                                                None,
                                                gun_pos,
                                                shot_dir.scale(100.0),
                                                100.0,
                                                12,
                                                Some(gf),
                                                1,
                                            );
                                        }
                                    }
                                }

                                let imp_pos = world.frame_world_pos(kf);
                                let imp_dir = world.frame_world_dir(kf).scale(-50.0);
                                world.actor_car_external_impulse(
                                    kc,
                                    imp_dir,
                                    imp_pos,
                                    1,
                                    Vec3::ONE,
                                );
                            } else {
                                let pos = world.frame_world_pos(kf);
                                let mut best = 40.0 * 40.0;
                                let actors = world.global_actors();
                                for act in actors.into_iter().rev() {
                                    let Some(afrm) = world.actor_frame(act) else {
                                        continue;
                                    };
                                    match world.actor_type(act) {
                                        ACTOR_CAR => {
                                            if act != car && world.actor_state(act) != ACTSTATE_NONE
                                            {
                                                let d = world.frame_world_pos(afrm).sub(pos);
                                                let dist2 =
                                                    ((d.z * d.z + d.y * d.y) + d.x * d.x) * 1.2;
                                                if dist2 > 25.0 && dist2 < best {
                                                    best = dist2;
                                                    self.kiss_target = Some(act);
                                                }
                                            }
                                        }
                                        ACTOR_ENTITY
                                            if world.actor_state(act) == ACTSTATE_ACTIVE =>
                                        {
                                            let d = world.frame_world_pos(afrm).sub_vec(pos);
                                            let dist2 = d.square();
                                            if dist2 > 25.0 && dist2 < best {
                                                best = dist2;
                                                self.kiss_target = Some(act);
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                                if self.kiss_target.is_none() {
                                    self.kiss_find_time = 100;
                                }
                            }
                        }
                    } else {
                        self.kiss_car = Some(car);
                        let car_frm = world.actor_frame(car);
                        world.link_frame(kf, car_frm, 0);
                        let y = world.actor_car_size_y(car, false)
                            - world.actor_car_pivot_y(car, false);
                        world.set_frame_pos(kf, Vec3::new(0.0, y, 0.0));
                        world.set_frame_dir(kf, Vec3::new(0.0, 0.0, 1.0), 0.0);
                        world.update_frame(kf);
                        self.kiss_shoot_time = 0;
                        self.kiss_find_time = 0;
                        self.kiss_target = None;
                    }
                } else if self.kiss_car.is_some() {
                    self.kiss_car = None;
                    self.kiss_target = None;
                    world.link_frame(kf, None, 0);
                }
            }
        } else if self.kiss_car.is_some() {
            self.kiss_car = None;
            self.kiss_target = None;
            if let Some(kf) = self.kiss_frame {
                world.link_frame(kf, None, 0);
            }
        }
    }

    // ------------------------------------------------------------------------
    // 6. C_game::InternTempActDel (0x5a7d40 / RVA 0x1a7d40, game.cpp)
    // ------------------------------------------------------------------------

    /// Removes a temporary actor from `temporary_actors`, `active_actors`, and
    /// `inactive_actors`, unless it is already queued in `removed_actors`
    /// (`C_game::InternTempActDel`).
    pub fn intern_temp_act_del(&mut self, act: ActorId) {
        if self.removed_actors.iter().rev().any(|&a| a == act) {
            return;
        }
        if let Some(pos) = self.temporary_actors.iter().rposition(|&a| a == act) {
            self.temporary_actors.swap_remove(pos);
        }
        if let Some(pos) = self.active_actors.iter().rposition(|&a| a == act) {
            self.active_actors.swap_remove(pos);
        }
        if let Some(pos) = self.inactive_actors.iter().rposition(|&a| a == act) {
            self.inactive_actors.swap_remove(pos);
        }
    }

    // ------------------------------------------------------------------------
    // 7. C_game::CheatKey (0x5a8030 / RVA 0x1a8030, game.cpp)
    // ------------------------------------------------------------------------

    /// Processes a typed character against the cheat table (`C_game::CheatKey`).
    /// Returns `true` when the key continues (>= 2 chars) or completes a cheat word.
    pub fn cheat_key<W: MissionWorld>(&mut self, world: &mut W, key: u8) -> bool {
        if self.cheat_keys.len() >= CHEAT_BUFFER_MAX - 1 {
            self.cheat_keys.clear();
        }
        let upper = key.to_ascii_uppercase();
        self.cheat_keys.push(!upper);
        let len = self.cheat_keys.len();

        let mut matched_cheat: i32 = -1;
        for spec in CHEAT_WORDS.iter().rev() {
            let word_len = spec.word.len();
            let cmp_len = len.min(word_len);
            let prefix_matches = self.cheat_keys[..cmp_len]
                .iter()
                .zip(spec.word[..cmp_len].iter())
                .all(|(&typed, &w)| typed == !w);
            if prefix_matches {
                matched_cheat = if word_len == len { spec.cheat_id } else { -2 };
                break;
            }
        }

        if matched_cheat == -1 {
            self.cheat_keys.clear();
            return false;
        }
        if matched_cheat < 0 {
            return self.cheat_keys.len() > 1;
        }

        world.indicators_fade_in_out(false, 500, 0);
        self.cheat_keys.clear();

        match matched_cheat {
            CHEAT_BOXER => {
                self.cheats ^= GAMEF_BOXER;
                if let Some(p) = self.player {
                    world.actor_set_player_boxer(p, (self.cheats & GAMEF_BOXER) != 0);
                }
            }
            CHEAT_CORNUFSE => {
                self.cheats ^= GAMEF_STEAL_ALL;
            }
            CHEAT_PARNIK => {
                self.cheats ^= GAMEF_TITANIC;
                let titanic = (self.cheats & GAMEF_TITANIC) != 0;
                for &act in self.active_actors.iter().rev() {
                    if world.actor_type(act) == ACTOR_BRIDGE {
                        world.actor_bridge_set_titanic(act, titanic);
                    }
                }
            }
            CHEAT_JIZDA => {
                if let Some(p) = self.player {
                    if let Some(car) = world.actor_get_car(p) {
                        if world.actor_type(car) == ACTOR_CAR {
                            if let Some(car_frm) = world.actor_frame(car) {
                                world.actor_car_remove_roof(car_frm, true);
                            }
                        }
                    }
                }
            }
            CHEAT_KREFJEZIVOT => {
                if self.heal_cheat {
                    if let Some(p) = self.player {
                        for prop in [
                            HUMAN_PROPERTY_ENERGY,
                            HUMAN_PROPERTY_ENERGY_HAND_L,
                            HUMAN_PROPERTY_ENERGY_HAND_R,
                            HUMAN_PROPERTY_ENERGY_LEG_L,
                            HUMAN_PROPERTY_ENERGY_LEG_R,
                        ] {
                            let max_val = world.actor_get_max_property(p, prop);
                            world.actor_set_property(p, prop, max_val);
                        }
                        world.indicators_player_set_lives(100);
                        self.heal_cheat = false;
                    }
                }
            }
            CHEAT_MUNICAK => {
                self.cheats ^= GAMEF_INFINITE_AMMO;
            }
            CHEAT_CUMDAL => {
                let opts = world.options();
                if opts.bit_depth == 32 && world.base_cache_is_open() {
                    self.cheats ^= GAMEF_FAR_BLOCKS;
                    if (self.cheats & GAMEF_FAR_BLOCKS) != 0 {
                        if let Some(cam) = world.active_camera() {
                            let (near, _far) = world.camera_get_range();
                            world.camera_set_range(near, 600.0);
                            world.update_frame(cam);
                        }
                    } else {
                        world.set_draw_distance(opts.draw_distance);
                    }
                    world.base_cache_set_cam_pos(Vec3::new(0.0, -1000.0, 0.0));
                    world.base_cache_set_timer(10000);
                    world.base_cache_tick(1);
                }
            }
            _ => {}
        }

        true
    }

    // ------------------------------------------------------------------------
    // 8. C_game::TickShoot (0x5a8e70 / RVA 0x1a8e70, game.cpp)
    // ------------------------------------------------------------------------

    /// Advances all shots in flight, resolves dynamic & static collisions,
    /// deals distance-attenuated damage, creates tracks/holes/glass/crash
    /// effects, and triggers impact sounds (`C_game::TickShoot`).
    pub fn tick_shoot<W: MissionWorld>(&mut self, world: &mut W, time: u32) {
        let mut i = 0usize;
        let mut excluded_colls: Vec<CollId> = Vec::new();
        let mut should_move = true;
        let mut pass_through_count = 0usize;

        let mut len2 = 0.0f32;
        let mut old_pos = Vec3::ZERO;
        let mut new_pos = Vec3::ZERO;
        let mut delta = Vec3::ZERO;

        while i < self.shoots.len() {
            if should_move {
                let shot = &mut self.shoots[i];
                len2 = shot.dir.square();
                let dir = shot.dir.safe_normalize();
                let step = (time as f32) * 0.3;
                old_pos = shot.curr_pos;
                new_pos = old_pos.add(dir.scale(step));
                delta = new_pos.sub(old_pos);
                shot.curr_pos = new_pos;
                if len2 < shot.curr_pos.sub(shot.pos).square() {
                    new_pos = shot.pos.add(shot.dir);
                    shot.curr_pos = new_pos;
                    delta = new_pos.sub(old_pos);
                }
            }

            if excluded_colls.is_empty() {
                if let Some(shooter) = self.shoots[i].actor {
                    let stype = world.actor_type(shooter);
                    if stype == ACTOR_PLAYER || stype == ACTOR_ENTITY {
                        for cid in world.actor_human_colls(shooter).into_iter().rev() {
                            excluded_colls.push(cid);
                        }
                    }
                }
            }
            if !excluded_colls.is_empty() {
                world.collision_dyn_set_excluded(&excluded_colls);
            }
            let hit = world.collision_test_line_h_dynamic(old_pos, delta, DYNCOLLF_LOWER);
            world.collision_dyn_clear_excluded();

            let diff = new_pos.sub(self.shoots[i].pos);
            let end = diff.square() + 1.0 > len2;

            if hit.is_none() && !end {
                i += 1;
                excluded_colls.clear();
                should_move = true;
                pass_through_count = 0;
                continue;
            }

            let mut ok = true;
            let mut make_hole = false;
            let mut hit_frm: Option<FrameId> = None;
            let mut hit_actor: Option<ActorId> = None;
            let mut col_dist = 0.0f32;
            let mut col_normal = Vec3::ZERO;

            if let Some(h) = hit {
                if let Some(actor) = h.owner {
                    let shot_range = self.shoots[i].range;
                    let mut power = self.shoots[i].power;
                    let dist = diff.magnitude();
                    if dist > shot_range || !dist.is_finite() {
                        power = 0.0;
                    } else if 3.0 * dist > shot_range && shot_range > MRG_ZERO {
                        let denom = shot_range * 0.66;
                        if denom > MRG_ZERO {
                            power *= 1.0 - (dist - shot_range * 0.33) / denom;
                        }
                    }
                    hit_actor = Some(actor);
                    if self.shoots[i].actor != Some(actor) {
                        let atype = world.actor_type(actor);
                        let shooter = self.shoots[i].actor;
                        let shot_dir_norm = self.shoots[i].dir.safe_normalize();
                        let opts = world.options();
                        if atype == ACTOR_PLAYER || atype == ACTOR_ENTITY {
                            let mut can = !end || new_pos.sub(h.hit_pos).square() > 1.0;
                            if can {
                                if let Some(sh) = shooter {
                                    let sht = world.actor_type(sh);
                                    if sht == ACTOR_PLAYER || sht == ACTOR_ENTITY {
                                        can = world.actor_can_hit_filter_human(sh, actor);
                                    }
                                }
                            }
                            if can {
                                let bone = world.actor_test_shot_collision(
                                    actor,
                                    old_pos,
                                    delta,
                                    new_pos.sub(old_pos).square(),
                                );
                                if bone != 0 {
                                    ok |= world.actor_hit(
                                        actor,
                                        HIT_SHOT,
                                        shot_dir_norm,
                                        h.hit_pos,
                                        h.hit_normal,
                                        power,
                                        shooter,
                                        bone,
                                        None,
                                    );
                                    if opts.particles >= OPTION_MEDIUM {
                                        world.create_particle(
                                            SHOTPARTICLE_BODY,
                                            h.hit_pos,
                                            h.hit_normal,
                                            0,
                                            None,
                                        );
                                    }
                                } else {
                                    ok = false;
                                }
                            }
                        } else if atype == ACTOR_DON_OCAS {
                            ok = world.actor_hit(
                                actor, HIT_SHOT, delta, old_pos, h.hit_pos, power, shooter, 0,
                                h.frame,
                            );
                            if ok && opts.particles >= OPTION_MEDIUM {
                                world.create_particle(
                                    SHOTPARTICLE_BODY,
                                    h.hit_pos,
                                    h.hit_normal,
                                    0,
                                    None,
                                );
                            }
                        } else if atype == ACTOR_SEAGULL {
                            ok = world.actor_hit(
                                actor, HIT_SHOT, delta, old_pos, h.hit_pos, power, shooter, 0,
                                h.frame,
                            );
                        } else if atype == ACTOR_RAILWAY
                            || (atype == ACTOR_DETECTOR
                                && h.frame.is_some_and(|f| world.frame_type(f) == FRAME_DUMMY))
                        {
                            ok = world.actor_hit(
                                actor,
                                HIT_SHOT,
                                shot_dir_norm,
                                h.hit_pos,
                                h.hit_normal,
                                power,
                                shooter,
                                0,
                                h.frame,
                            );
                        } else if let Some(ch) =
                            world.collision_test_col_hierarchy(old_pos, delta, h.frame)
                        {
                            hit_frm = Some(ch.frame);
                            col_dist = ch.dist;
                            col_normal = ch.normal;
                            let n = delta.safe_normalize();
                            let hp = old_pos.add(n.scale(ch.dist));
                            let target_frame = if world.frame_name(ch.frame) == HOLE_FRAME_NAME {
                                world.frame_parent(ch.frame)
                            } else {
                                Some(ch.frame)
                            };
                            ok = world.actor_hit(
                                actor,
                                HIT_SHOT,
                                shot_dir_norm,
                                hp,
                                ch.normal,
                                power,
                                shooter,
                                0,
                                target_frame,
                            );
                            make_hole = ok && atype != ACTOR_DOG;
                        } else {
                            ok = false;
                        }
                    }
                }
            }

            if !ok && pass_through_count < MAX_PASS_THROUGH_PER_SHOT {
                if let Some(h) = hit {
                    excluded_colls.push(h.coll_id);
                }
                should_move = false;
                pass_through_count += 1;
                continue;
            }

            // Marks: level surface track or bullet hole on actor
            let opts = world.options();
            let hole_slot_available = self.holes.get(self.num_holes).and_then(|h| *h).is_some();
            if self.shoots[i].frame.is_none() && hole_slot_available {
                if hit.is_none() && self.shoots[i].hit {
                    let mat_info = world.material_info(self.shoots[i].material);
                    if opts.game_effects >= OPTION_MEDIUM
                        && mat_info.hole >= 0
                        && (mat_info.hole as usize) < NUM_TRACK_TEXTURES
                    {
                        let mut tpos = self.shoots[i]
                            .hit_pos
                            .add(self.shoots[i].hit_normal.scale(0.005));
                        let mut tnorm = self.shoots[i].hit_normal.neg();
                        let track_frm =
                            if (self.shoots[i].coll_flags & (COLLHF_DYNAMIC | COLLHF_NONFACE)) != 0
                            {
                                self.shoots[i].coll_frame
                            } else {
                                None
                            };
                        let angle = self.rng.next_f32() * TAU_F32;
                        self.create_track_effect_angle(
                            world,
                            &mut tpos,
                            &mut tnorm,
                            angle,
                            TrackEffectParams {
                                size: Vec3::new(0.04, 0.04, 0.01),
                                size_rnd: 0.002,
                                texture: mat_info.hole,
                                fit: false,
                                alpha: 1.0,
                                collision: false,
                                grow: false,
                                hit_frame: track_frm,
                            },
                        );
                    }
                    if mat_info.particle >= 0 && opts.particles >= OPTION_MEDIUM {
                        world.create_particle(
                            mat_info.particle,
                            self.shoots[i].hit_pos,
                            self.shoots[i].hit_normal,
                            0,
                            None,
                        );
                    }
                } else if make_hole {
                    if let (Some(frm), Some(actor)) = (hit_frm, hit_actor) {
                        if world.frame_name(frm) != HOLE_FRAME_NAME
                            && opts.game_effects >= OPTION_MEDIUM
                            && !self.hole_models.is_empty()
                        {
                            let mat = world.actor_get_material_id(actor, frm);
                            if mat >= 0 {
                                let mat_info = world.material_info(mat as u8);
                                let mut model_idx = if mat_info.hole >= 0 {
                                    mat_info.hole as usize
                                } else {
                                    0
                                };
                                if model_idx >= self.hole_models.len() {
                                    model_idx = 0;
                                }
                                let hole_slot = self.num_holes % self.holes.len().max(1);
                                if let Some(hole_frm) = self.holes.get(hole_slot).copied().flatten()
                                {
                                    let model_frm = self.hole_models[model_idx];
                                    world.link_frame(hole_frm, None, 0);
                                    world.duplicate_frame(hole_frm, model_frm);
                                    let d = delta.safe_normalize();
                                    let hp =
                                        old_pos.add(d.scale(col_dist)).add(col_normal.scale(0.02));
                                    let primary = world.primary_sector();
                                    world.link_frame(hole_frm, primary, 0);
                                    world.set_frame_pos(hole_frm, hp);
                                    world.set_frame_dir(hole_frm, col_normal, 0.0);
                                    world.update_frame(hole_frm);
                                    world.link_frame(hole_frm, Some(frm), 1);
                                    self.num_holes = (self.num_holes + 1) % MAX_HOLES;
                                }
                            }
                        }
                    }
                }
            }

            // Static level collision specials: control signal, glass, crash model
            if hit.is_none() {
                if let Some(cid) = self.shoots[i].coll_id {
                    let cflags = self.shoots[i].coll_flags;
                    if (cflags & COLLHF_CONTROL_SIGNAL) != 0 && (cflags & COLLHF_DISABLED) == 0 {
                        let mut d = self.shoots[i].dir.safe_normalize();
                        d.y = d.y.abs();
                        d = d.scale(10.0);
                        world.destroy_control_signal(
                            cid,
                            self.shoots[i].hit_pos,
                            self.shoots[i].pos,
                            d,
                            self.shoots[i].actor,
                        );
                    }
                    if let Some(sfrm) = self.shoots[i].frame {
                        if (cflags & COLLHF_DISABLED) == 0 {
                            if self.shoots[i].material == MAT_GLASS {
                                self.shoots[i].coll_flags |= COLLHF_DISABLED;
                                world.collision_disable_static(cid);
                                let d = self.shoots[i].dir.safe_normalize();
                                world.break_glass(sfrm, d, GLASS_BREAK_SOUND, true);
                            }
                            if self.shoots[i].material == MAT_CRASH {
                                let d = delta.safe_normalize().scale(5.0);
                                let shot_range = self.shoots[i].range;
                                let mut power = self.shoots[i].power;
                                let dist = diff.magnitude();
                                if dist > shot_range || !dist.is_finite() {
                                    power = 0.0;
                                } else if 3.0 * dist > shot_range && shot_range > MRG_ZERO {
                                    let denom = shot_range * 0.66;
                                    if denom > MRG_ZERO {
                                        power *= 1.0 - (dist - shot_range * 0.33) / denom;
                                    }
                                }
                                world.create_crash_model(sfrm, old_pos, d, power);
                            }
                        }
                    }
                }
            }

            // Impact sound selection
            if hit.is_some() {
                if let Some(actor) = hit_actor {
                    self.shoots[i].sound = match world.actor_type(actor) {
                        ACTOR_CAR => SHOTSOUND_CAR,
                        ACTOR_PLAYER | ACTOR_ENTITY => SHOTSOUND_BODY,
                        ACTOR_DROP_OUT | ACTOR_CRASH_OBJ | ACTOR_PUBLIC_PHYSICS | ACTOR_BOX_NEW => {
                            let mat = world.actor_get_phthing_material(actor);
                            if mat >= 0 && (mat as usize) < world.num_materials() {
                                world.material_info(mat as u8).shot_sound
                            } else {
                                -1
                            }
                        }
                        _ => -1,
                    };
                }
            }

            let sound_id = self.shoots[i].sound;
            if sound_id > -1 {
                for slot in &self.shoot_sounds {
                    if let Some(snd) = *slot {
                        if !world.sound_is_playing(snd) {
                            if world.sound_construct(snd, sound_id) {
                                world.sound_set_pos(snd, new_pos);
                                world.sound_set_sector(snd);
                                world.sound_update(snd);
                                world.sound_set_on(snd, true, true);
                            }
                            break;
                        }
                    }
                }
            }

            self.shoots.swap_remove(i);
            if !end {
                i += 1;
            }
            excluded_colls.clear();
            should_move = true;
            pass_through_count = 0;
        }
    }

    // ------------------------------------------------------------------------
    // 9. C_game::NewSmokeTrail (0x5ab8f0 / RVA 0x1ab8f0, game.cpp)
    // ------------------------------------------------------------------------

    /// Launches the next free smoke-trail actor upwards from `pos` at a speed
    /// in `[min_speed, max_speed]` (`C_game::NewSmokeTrail`).
    pub fn new_smoke_trail<W: MissionWorld>(
        &mut self,
        world: &mut W,
        pos: Vec3,
        min_speed: f32,
        max_speed: f32,
    ) -> Option<ActorId> {
        let idx = self.num_smoke_trails % MAX_SMOKE_TRAILS;
        let slot = self.smoke_trails.get(idx).and_then(|s| *s)?;
        if self.temporary_actors.iter().rev().any(|&a| a == slot.actor) {
            return None;
        }

        let mut dir = Vec3::new(
            self.rng.next_f32() * 2.0 - 1.0,
            self.rng.next_f32() + 0.3,
            self.rng.next_f32() * 2.0 - 1.0,
        );
        if dir.y < 0.4 {
            dir.y += 0.4;
        }
        dir = dir.safe_normalize();
        let min_s = if min_speed.is_finite() {
            min_speed
        } else {
            0.0
        };
        let max_s = if max_speed.is_finite() {
            max_speed
        } else {
            min_s
        };
        let speed = self.rng.next_f32() * (max_s - min_s) + min_s;
        let impulse = dir.scale(speed);

        self.add_temporary_actor_internal(world, slot.actor);
        if let Some(Some(s)) = self.smoke_trails.get_mut(idx) {
            s.ref_count = s.ref_count.saturating_add(1);
            s.frame_ref_count = s.frame_ref_count.saturating_add(1);
        }
        world.set_frame_on(slot.frame, true);
        world.actor_set_pos(slot.actor, pos.sanitized());
        world.actor_absolute_impulse(slot.actor, impulse);
        self.num_smoke_trails = (idx + 1) % MAX_SMOKE_TRAILS;
        Some(slot.actor)
    }

    // ------------------------------------------------------------------------
    // 10. C_game::NewSmallFires (0x5abb90 / RVA 0x1abb90, game.cpp)
    // ------------------------------------------------------------------------

    /// Spawns up to `count` small fire particles around `pos` on hit surfaces
    /// when particle quality is High (`C_game::NewSmallFires`).
    pub fn new_small_fires<W: MissionWorld>(
        &mut self,
        world: &mut W,
        pos: Vec3,
        count: i32,
    ) -> usize {
        if world.options().particles < OPTION_HIGH || count <= 0 {
            return 0;
        }
        let pos = pos.sanitized();
        let total = (count as usize).min(MAX_SMALL_FIRES_PER_CALL);
        let mut spawned = 0usize;

        for _ in 0..total {
            let mut dir = Vec3::new(
                self.rng.next_f32() * 2.0 - 1.0,
                0.5,
                self.rng.next_f32() * 2.0 - 1.0,
            )
            .safe_normalize();
            dir = dir.scale(self.rng.next_f32() * 2.0 + 0.1);
            let mut from = pos.add(dir.scale(0.5));
            let hit = match world.collision_test_line_v(from, dir, COLF_ALL, 0) {
                Some(h) => Some(h),
                None => {
                    from = from.add(dir);
                    dir.y = -dir.y;
                    dir = dir.scale(5.0);
                    world.collision_test_line_v(from, dir, COLF_ALL, 0)
                }
            };
            if let Some(h) = hit {
                world.create_particle(PARTICLE_SMALL_FIRE, h.hit_pos, h.hit_normal, 0, None);
                spawned += 1;
            }
        }
        spawned
    }

    // ------------------------------------------------------------------------
    // 11. C_game::NewFire (0x5abe10 / RVA 0x1abe10, game.cpp)
    // ------------------------------------------------------------------------

    /// Spawns a persistent fire, flickering light, ground scorch track, fire
    /// sound, and pedestrian panic (`C_game::NewFire`).
    #[allow(clippy::too_many_arguments)]
    pub fn new_fire<W: MissionWorld>(
        &mut self,
        world: &mut W,
        pos: Vec3,
        frm: Option<FrameId>,
        time: i32,
        range: f32,
        damage: f32,
        hurts: bool,
    ) {
        let pos = pos.sanitized();
        let world_pos = if let Some(f) = frm {
            world.frame_matrix(f).transform_point(pos)
        } else {
            pos
        };
        let fire = FireInstance {
            pos,
            frame: frm,
            time_left: i64::from(time),
            range: if range.is_finite() { range } else { 0.0 },
            damage: if damage.is_finite() { damage } else { 0.0 },
            hurts,
        };
        self.add_shoot_light_internal(world, world_pos, 10.0, time, SHOOTLIGHTF_FLICKER);
        self.fires.push(fire);
        self.create_track_effect_grenade(world, world_pos);
        if world.options().game_sounds >= OPTION_MEDIUM {
            if let Some(snd) = world.create_sound_frame() {
                world.sound_set_pos(snd, world_pos);
                world.sound_update(snd);
                if world.sound_construct(snd, SOUND_FIRE) {
                    self.play_3d_sound(world, snd);
                } else {
                    world.sound_release(snd);
                }
            }
        }
        world.traffic_new_panic(world_pos);
    }

    // ------------------------------------------------------------------------
    // 12. C_game::NewCartidge (0x5abfb0 / RVA 0x1abfb0, game.cpp)
    // ------------------------------------------------------------------------

    /// Ejects a bullet casing or shotgun shell from `frm` (`C_game::NewCartidge`).
    pub fn new_cartidge<W: MissionWorld>(
        &mut self,
        world: &mut W,
        frm: FrameId,
        dir: Vec3,
        shell: bool,
        drop: bool,
    ) -> Option<ActorId> {
        if world.options().game_effects < OPTION_MEDIUM {
            return None;
        }
        let dir = dir.sanitized();
        let (slot, next_idx) = if shell {
            let idx = self.num_shotgun_shells % MAX_SHOTGUN_SHELLS;
            let slot = self.shotgun_shells.get(idx).and_then(|s| *s)?;
            (slot, (idx + 1) % MAX_SHOTGUN_SHELLS)
        } else {
            let idx = self.num_cartridges % MAX_CARTRIDGES;
            let slot = self.cartridges.get(idx).and_then(|s| *s)?;
            (slot, (idx + 1) % MAX_CARTRIDGES)
        };

        self.add_temporary_actor_internal(world, slot.actor);
        if shell {
            let idx = self.num_shotgun_shells % MAX_SHOTGUN_SHELLS;
            if let Some(Some(s)) = self.shotgun_shells.get_mut(idx) {
                s.shotgun_shell = true;
                s.ref_count = s.ref_count.saturating_add(1);
            }
        } else {
            let idx = self.num_cartridges % MAX_CARTRIDGES;
            if let Some(Some(s)) = self.cartridges.get_mut(idx) {
                s.shotgun_shell = false;
                s.ref_count = s.ref_count.saturating_add(1);
            }
        }

        world.actor_set_pos(slot.actor, world.frame_world_pos(frm));
        world.actor_set_dir(slot.actor, dir);
        let mut v = if drop {
            dir
        } else {
            world.frame_world_dir(frm).sanitized()
        };
        let r = Vec3::new(
            self.rng.next_f32(),
            self.rng.next_f32(),
            self.rng.next_f32(),
        );
        v = v.add(r.scale(0.3)).scale(3.0);
        world.actor_absolute_impulse(slot.actor, v);

        if shell {
            self.num_shotgun_shells = next_idx;
        } else {
            self.num_cartridges = next_idx;
        }
        Some(slot.actor)
    }

    // ------------------------------------------------------------------------
    // 13. C_game::NewGrenade (0x5ac580 / RVA 0x1ac580, game.cpp)
    // ------------------------------------------------------------------------

    /// Spawns and optionally throws a grenade or Molotov cocktail
    /// (`C_game::NewGrenade`).
    pub fn new_grenade<W: MissionWorld>(
        &mut self,
        world: &mut W,
        grenade_type: i32,
        pos: Vec3,
        dir: Vec3,
        thrown: bool,
        frm: Option<FrameId>,
    ) -> Option<GrenadeSpawn> {
        let frame = match frm {
            Some(f) => f,
            None => {
                let model_name = match grenade_type {
                    NEWGRENADE_GRENADE | NEWGRENADE_SHOT => GRENADE_MODEL_NAME,
                    NEWGRENADE_INCENDIARY | NEWGRENADE_MOLOTOV => MOLOTOV_MODEL_NAME,
                    _ => return None,
                };
                world.create_model_frame(model_name)?
            }
        };

        world.debustize_frame(frame);
        world.no_shadow_frame(frame);
        world.set_frame_pos(frame, pos.sanitized());
        world.set_frame_dir(frame, Vec3::new(0.0, 0.0, 1.0), 0.0);
        world.set_frame_scale(frame, Vec3::ONE);
        world.update_frame(frame);
        world.set_frame_sector(frame);

        let actor = world.create_grenade_actor(frame)?;
        self.add_temporary_actor_internal(world, actor);

        let mut spawn = GrenadeSpawn {
            actor,
            frame,
            grenade_type,
            thrown,
            timer: false,
            impact: false,
            explode: false,
            fuse_time: 0,
            explosion_radius: 0.0,
            explosion_power: 0.0,
            fire_enabled: false,
            fire_time: 0,
            fire_range: 0.0,
            fire_damage: 0.0,
        };

        if thrown {
            world.actor_absolute_impulse(actor, dir.sanitized());
            match grenade_type {
                NEWGRENADE_GRENADE => {
                    spawn.timer = true;
                    spawn.fuse_time = 5000;
                    spawn.explode = true;
                    spawn.explosion_radius = 15.0;
                    spawn.explosion_power = 400.0;
                }
                NEWGRENADE_SHOT => {
                    spawn.impact = true;
                    spawn.explode = true;
                    spawn.explosion_radius = 15.0;
                    spawn.explosion_power = 400.0;
                }
                NEWGRENADE_INCENDIARY => {
                    spawn.timer = true;
                    spawn.fuse_time = 5000;
                    spawn.fire_enabled = true;
                    spawn.fire_time = 5000;
                    spawn.fire_range = 2.5;
                    spawn.fire_damage = 50.0;
                }
                NEWGRENADE_MOLOTOV => {
                    spawn.impact = true;
                    spawn.fire_enabled = true;
                    spawn.fire_time = 5000;
                    spawn.fire_range = 2.5;
                    spawn.fire_damage = 50.0;
                }
                _ => {}
            }
            world.configure_grenade_actor(&spawn);
        }

        Some(spawn)
    }

    // ------------------------------------------------------------------------
    // 14. C_game::Play3DSound(I3D_sound *) (0x5accb0 / RVA 0x1accb0, game.cpp)
    // ------------------------------------------------------------------------

    /// Starts playback of an already-configured sound and registers it for
    /// automatic cleanup when finished (`C_game::Play3DSound(I3D_sound *)`).
    pub fn play_3d_sound<W: MissionWorld>(&mut self, world: &mut W, sound: SoundId) -> i32 {
        world.sound_set_on(sound, true, false);
        let number = self.next_sound_number;
        self.next_sound_number = self.next_sound_number.wrapping_add(1);
        self.sound_play.push(SoundPlay {
            sound,
            number,
            volume: 0.0,
            fade: 0.0,
            fading: false,
            time: 0,
        });
        number
    }

    // ------------------------------------------------------------------------
    // 15. C_game::ClearDiffData (0x5af860 / RVA 0x1af860, game.cpp)
    // ------------------------------------------------------------------------

    /// Removes all actors, frames, lights, and scripts added by `LoadDiffData`
    /// (`C_game::ClearDiffData`).
    pub fn clear_diff_data<W: MissionWorld>(&mut self, world: &mut W) {
        let diff_actors = std::mem::take(&mut self.diff_actors);
        for act in diff_actors.into_iter().rev() {
            if let Some(pos) = self.active_actors.iter().rposition(|&a| a == act) {
                self.active_actors.swap_remove(pos);
            }
            if let Some(pos) = self.inactive_actors.iter().rposition(|&a| a == act) {
                self.inactive_actors.swap_remove(pos);
            }
            if let Some(pos) = self.temporary_actors.iter().rposition(|&a| a == act) {
                self.temporary_actors.swap_remove(pos);
            }
            self.invalidate_actor(world, act, false);
            world.actor_game_done(act);
            world.del_actor(act);
        }

        let diff_frames = std::mem::take(&mut self.diff_frames);
        for frm in diff_frames.into_iter().rev() {
            if let Some(act) = world.frame_actor(frm) {
                if let Some(pos) = self.active_actors.iter().rposition(|&a| a == act) {
                    self.active_actors.swap_remove(pos);
                }
                if let Some(pos) = self.inactive_actors.iter().rposition(|&a| a == act) {
                    self.inactive_actors.swap_remove(pos);
                }
                let mut temporary = None;
                if let Some(pos) = self.temporary_actors.iter().rposition(|&a| a == act) {
                    temporary = Some(self.temporary_actors.swap_remove(pos));
                }
                self.invalidate_actor(world, act, false);
                world.actor_game_done(act);
                if !world.del_actor(act) {
                    if let Some(temp_act) = temporary {
                        world.actor_release(temp_act);
                    }
                }
            }
            self.free_frame_placement_subtree_internal(world, frm);
            if world.frame_type(frm) == FRAME_LIGHT {
                world.delete_light_from_sectors(frm);
            }
            world.scene_delete_frame(frm);
        }

        let diff_programs = std::mem::take(&mut self.diff_programs);
        for prog in diff_programs.into_iter().rev() {
            world.program_done(prog);
        }
    }

    // ------------------------------------------------------------------------
    // 16. C_game::InvalidateActor (0x5afe40 / RVA 0x1afe40, game.cpp)
    // ------------------------------------------------------------------------

    /// Clears every reference to `act` across actors, shots, sounds, car
    /// scratches, fires, AI, chases, dubbing, event handlers, taxi passenger,
    /// and item blurs (`C_game::InvalidateActor`).
    pub fn invalidate_actor<W: MissionWorld>(
        &mut self,
        world: &mut W,
        act: ActorId,
        keep_regs: bool,
    ) {
        let global_actors = world.global_actors();
        for other in global_actors.into_iter().rev() {
            match world.actor_type(other) {
                ACTOR_DETECTOR => {
                    if !keep_regs {
                        world.actor_invalidate_actor_reg(other, act);
                    }
                }
                ACTOR_ENTITY => {
                    if !keep_regs {
                        world.actor_invalidate_actor_reg(other, act);
                    }
                    world.actor_invalidate_actor(other, act);
                    world.actor_set_move_coll(other, None);
                    if world.actor_get_killer(other) == Some(act) {
                        world.actor_set_killer(other, None);
                    }
                    // Fallthrough into ACTOR_PLAYER checks
                    if world.actor_get_car(other) == Some(act) {
                        world.actor_set_car(other, None);
                    }
                    if world.actor_get_using_car(other) == Some(act) {
                        world.actor_set_using_car(other, None);
                    }
                }
                ACTOR_PLAYER => {
                    if world.actor_get_killer(other) == Some(act) {
                        world.actor_set_killer(other, None);
                    }
                    if world.actor_get_car(other) == Some(act) {
                        world.actor_set_car(other, None);
                    }
                    if world.actor_get_using_car(other) == Some(act) {
                        world.actor_set_using_car(other, None);
                    }
                }
                ACTOR_DROP_OUT | ACTOR_BOX_NEW | ACTOR_CRASH_OBJ | ACTOR_PUBLIC_PHYSICS
                | ACTOR_DROP_IN_WEAPON => {
                    world.actor_invalidate_actor(other, act);
                }
                _ => {}
            }
        }

        for shoot in self.shoots.iter_mut().rev() {
            if shoot.actor == Some(act) {
                shoot.actor = None;
            }
        }
        world.sound_arena_invalidate_actor(act);

        let atype = world.actor_type(act);
        if atype == ACTOR_CAR {
            if let Some(p) = self.player {
                world.actor_player_invalidate_car_damage(p, act);
            }
            self.scratch_delete_from_car_internal(world, act);
        }

        let act_frame = world.actor_frame(act);
        if act_frame.is_some() {
            let mut j = 0;
            while j < self.fires.len() {
                if self.fires[j].frame == act_frame {
                    self.fires.swap_remove(j);
                } else {
                    j += 1;
                }
            }
        }

        world.ai_invalidate_actor(act);
        if atype == ACTOR_CAR {
            world.sledovacka_remove_car(act);
        }
        if atype == ACTOR_PLAYER || atype == ACTOR_ENTITY {
            if let Some(car) = world.actor_get_car(act) {
                if world.actor_type(car) == ACTOR_CAR {
                    let seat = world.actor_get_seat(act);
                    world.actor_car_set_owner(car, None, seat, 0.0);
                }
            }
            world.dabing_invalidate(act);
            self.del_dead_human_for_tick_internal(act);
        }

        if let Some(f) = act_frame {
            world.del_frame_for_possible_coll(f);
        }
        if self.player == Some(act) {
            self.player = None;
        }
        if atype == ACTOR_DETECTOR || atype == ACTOR_ENTITY {
            if let Some(prog) = world.actor_as_program(act) {
                if self.timeout_program == Some(prog) {
                    self.timeout_program = None;
                }
                if self.player_fire_program == Some(prog) {
                    self.player_fire_program = None;
                }
                if self.player_horn_program == Some(prog) {
                    self.player_horn_program = None;
                }
                if self.player_wfall_program == Some(prog) {
                    self.player_wfall_program = None;
                }
            }
        }
        if self.taxi_passenger == Some(act) {
            self.taxi_passenger = None;
        }

        if let Some(idx) = self.item_blurs.iter().rposition(|b| b.actor == act) {
            self.item_blur_del_item_internal(world, idx, true);
        }
    }

    // ------------------------------------------------------------------------
    // 17. C_game::AddDriverMan (0x5b07e0 / RVA 0x1b07e0, game.cpp)
    // ------------------------------------------------------------------------

    /// Registers a car driver's model for steering-wheel animation and hides
    /// their legs (`C_game::AddDriverMan`).
    pub fn add_driver_man<W: MissionWorld>(
        &mut self,
        world: &mut W,
        model: FrameId,
        car: ActorId,
        anim: u32,
        formula: bool,
    ) -> bool {
        if self.driver_men.iter().rev().any(|dm| dm.model == model) {
            return false;
        }
        let anim_name = if formula {
            FORMULA_WHEEL_ANIM
        } else {
            CAR_WHEEL_ANIM
        };
        let Some(set) = world.anim_cache_create(anim_name) else {
            return false;
        };
        world.model_set_animation(model, set, anim, 1.0, 0);
        world.anim_set_release(set);
        world.human_hide_legs(model, true);
        self.driver_men.push(DriverMan {
            model,
            car,
            anim,
            formula,
        });
        true
    }

    // ------------------------------------------------------------------------
    // 18. C_game::CreateTrackEffect(angle) (0x5b0b60 / RVA 0x1b0b60, game.cpp)
    // ------------------------------------------------------------------------

    /// Projects a track decal onto a surface rotated by `angle`
    /// (`C_game::CreateTrackEffect(S_vector&, S_vector&, float, ...)`).
    pub fn create_track_effect_angle<W: MissionWorld>(
        &mut self,
        world: &mut W,
        pos: &mut Vec3,
        normal: &mut Vec3,
        angle: f32,
        params: TrackEffectParams,
    ) -> Option<FrameId> {
        self.create_track_effect_core(world, pos, normal, TrackOrientation::Angle(angle), params)
    }

    // ------------------------------------------------------------------------
    // 19. C_game::CreateTrackEffect(dir) (0x5b1370 / RVA 0x1b1370, game.cpp)
    // ------------------------------------------------------------------------

    /// Projects a track decal onto a surface oriented along `dir`
    /// (`C_game::CreateTrackEffect(S_vector&, S_vector&, S_vector&, ...)`).
    pub fn create_track_effect_dir<W: MissionWorld>(
        &mut self,
        world: &mut W,
        pos: &mut Vec3,
        normal: &mut Vec3,
        dir: Vec3,
        params: TrackEffectParams,
    ) -> Option<FrameId> {
        self.create_track_effect_core(world, pos, normal, TrackOrientation::Dir(dir), params)
    }

    // ------------------------------------------------------------------------
    // 20. C_game::CreateTrackEffect_Grenade (0x5b1ca0 / RVA 0x1b1ca0, game.cpp)
    // ------------------------------------------------------------------------

    /// Projects a scorch stain 1 m above `pos` downward and fitted to the ground
    /// (`C_game::CreateTrackEffect_Grenade`).
    pub fn create_track_effect_grenade<W: MissionWorld>(
        &mut self,
        world: &mut W,
        pos: Vec3,
    ) -> Option<FrameId> {
        let mut p = pos.sanitized();
        p.y += 1.0;
        let mut normal = Vec3::new(0.0, -1.0, 0.0);
        // Original consumes two RNG calls for unused `dir` before rolling angle.
        let _ = self.rng.next_f32();
        let _ = self.rng.next_f32();
        let angle = self.rng.next_f32() * TAU_F32;
        self.create_track_effect_angle(
            world,
            &mut p,
            &mut normal,
            angle,
            TrackEffectParams {
                size: Vec3::new(0.8, 0.8, 1.45),
                size_rnd: 0.2,
                texture: 1,
                fit: true,
                alpha: 1.0,
                collision: false,
                grow: false,
                hit_frame: None,
            },
        )
    }

    // ------------------------------------------------------------------------
    // 21. C_game::BoxPlacementAdd (0x5b2a00 / RVA 0x1b2a00, game.cpp)
    // ------------------------------------------------------------------------

    /// Registers a scripted carryable box with OBB collision and destination ID
    /// (`C_game::BoxPlacementAdd`).
    pub fn box_placement_add<W: MissionWorld>(&mut self, world: &mut W, frm: FrameId, id: i32) {
        for bx in self.boxes.iter_mut().rev() {
            if bx.frame == frm {
                if bx.id == BOXID_NONE {
                    bx.id = id;
                }
                return;
            }
        }

        if let Some(act) = world.frame_actor(frm) {
            if world.unload_actor(act) {
                world.set_frame_actor(frm, None);
                self.intern_temp_act_add_internal(world, act);
                self.remove_temporary_actor_internal(world, act);
            }
        }

        world.debustize_frame(frm);
        let mut on_actor = false;
        let mut cursor = world.frame_parent(frm);
        let mut depth = 0usize;
        while let Some(parent) = cursor {
            if depth >= MAX_PARENT_WALK_DEPTH {
                break;
            }
            depth += 1;
            if world.frame_actor(parent).is_some() {
                on_actor = true;
                break;
            }
            cursor = world.frame_parent(parent);
        }

        let vol = world.frame_hr_bound_volume(frm);
        let scale = world.frame_world_scale(frm).sanitized();
        let max_scale = scale.x.max(scale.y.max(scale.z));
        let mat = world.frame_matrix(frm);
        let inv_matrix = mat.inverse().unwrap_or(Mat4::IDENTITY);
        let coll_id = self.alloc_coll_id();
        let coll = DynamicCollObject {
            id: coll_id,
            coll_type: DYNCOLL_OBB,
            flags: DYNCOLLF_BOX,
            bbox: vol.bbox,
            bsphere: BSphere {
                pos: mat.transform_point(vol.bsphere.pos),
                radius: max_scale * vol.bsphere.radius,
            },
            frame: Some(frm),
            owner: None,
            matrix: mat,
            inv_matrix,
        };
        if !on_actor {
            world.collision_dyn_insert(&coll);
        }

        let uo_id = self.using_object.allocate_id();
        let uo = UsingObject {
            id: uo_id,
            ..UsingObject::default()
        };
        self.boxes.push(BoxPlacement {
            frame: frm,
            using_object_id: uo_id,
            using_object: uo,
            coll,
            inv_matrix,
            id,
            on: true,
        });
    }

    // ------------------------------------------------------------------------
    // 22. C_game::BoxPlacementDel (0x5b2ee0 / RVA 0x1b2ee0, game.cpp)
    // ------------------------------------------------------------------------

    /// Removes a box from placements, erasing its collision and using object
    /// (`C_game::BoxPlacementDel`).
    pub fn box_placement_del<W: MissionWorld>(&mut self, world: &mut W, frm: FrameId) -> bool {
        if let Some(pos) = self.boxes.iter().rposition(|b| b.frame == frm) {
            let coll_id = self.boxes[pos].coll.id;
            let uo_id = self.boxes[pos].using_object_id;
            world.collision_dyn_erase(coll_id);
            self.using_object.del_object(uo_id);
            self.boxes.swap_remove(pos);
            return true;
        }
        false
    }

    // ------------------------------------------------------------------------
    // 23. C_game::BoxPlacementRecompile (0x5b2fc0 / RVA 0x1b2fc0, game.cpp)
    // ------------------------------------------------------------------------

    /// Recomputes which boxes are uncovered and interactable with "Pick up box"
    /// (`C_game::BoxPlacementRecompile`).
    pub fn box_placement_recompile<W: MissionWorld>(&mut self, world: &W) {
        let len = self.boxes.len();
        for i in (0..len).rev() {
            if self.boxes[i].id == BOXID_NONE {
                continue;
            }
            let pos_i = world.frame_world_pos(self.boxes[i].frame);
            let on_i = self.boxes[i].on;
            let mut covered = false;
            for j in (0..len).rev() {
                if i == j || !on_i || !self.boxes[j].on {
                    continue;
                }
                let d = world.frame_world_pos(self.boxes[j].frame).sub(pos_i);
                if d.y > 0.2 && d.y < 1.0 && d.x * d.x + d.z * d.z < 0.4 {
                    covered = true;
                    break;
                }
            }
            if !covered && on_i {
                let uo_id = self.boxes[i].using_object_id;
                let uo = UsingObject {
                    id: uo_id,
                    pos: pos_i,
                    radius_sq: 0.5,
                    flags: 0,
                    frame: Some(self.boxes[i].frame),
                    actor: None,
                    sector: None,
                    item: UsingItem {
                        id: GAMEITEM_SPECIAL_ACTION,
                        ammo_loaded: USING_ACTION_PICK_UP_BOX,
                        using_object_id: uo_id,
                    },
                };
                self.boxes[i].using_object = uo;
                self.using_object.add_object(uo);
            } else {
                self.using_object.del_object(self.boxes[i].using_object_id);
            }
        }
    }

    // ------------------------------------------------------------------------
    // 24. C_game::BoxPlacementDestAdd (0x5b3220 / RVA 0x1b3220, game.cpp)
    // ------------------------------------------------------------------------

    /// Adds a box drop destination for `id` if not already present
    /// (`C_game::BoxPlacementDestAdd`).
    pub fn box_placement_dest_add(&mut self, frm: FrameId, id: i32) {
        if self.box_dests.iter().rev().any(|d| d.frame == frm) {
            return;
        }
        self.box_dests.push(BoxDest { frame: frm, id });
    }

    // ------------------------------------------------------------------------
    // 25. C_game::BoxPlacementDestSetOU (0x5b33f0 / RVA 0x1b33f0, game.cpp)
    // ------------------------------------------------------------------------

    /// Activates or clears the "Drop box" using object at the last matching
    /// destination for `frm` (`C_game::BoxPlacementDestSetOU`).
    pub fn box_placement_dest_set_ou<W: MissionWorld>(
        &mut self,
        world: &W,
        on: bool,
        frm: FrameId,
    ) -> i32 {
        self.using_object.del_object(self.dest_object_id);
        if self.box_dests.is_empty() || !on {
            return -1;
        }
        let Some(bx) = self.boxes.iter().rev().find(|b| b.frame == frm) else {
            return -1;
        };
        let box_id = bx.id;
        let Some(dest_idx) = self.find_box_dest_internal(box_id) else {
            return -1;
        };
        let dest_frame = self.box_dests[dest_idx].frame;
        self.dest_object = UsingObject {
            id: self.dest_object_id,
            pos: world.frame_world_pos(dest_frame),
            radius_sq: 1.0,
            flags: 0,
            frame: Some(dest_frame),
            actor: None,
            sector: None,
            item: UsingItem {
                id: GAMEITEM_SPECIAL_ACTION,
                ammo_loaded: USING_ACTION_DROP_BOX,
                using_object_id: self.dest_object_id,
            },
        };
        self.using_object.add_object(self.dest_object);
        self.box_placement_save_info(world, frm);
        box_id
    }

    // ------------------------------------------------------------------------
    // 26. C_game::BoxPlacementReposeDestPlayer (0x5b3590 / RVA 0x1b3590)
    // ------------------------------------------------------------------------

    /// Repositions the "Drop box" using object to the last destination matching
    /// the box currently carried by the player (`C_game::BoxPlacementReposeDestPlayer`).
    pub fn box_placement_repose_dest_player<W: MissionWorld>(&mut self, world: &W) {
        let Some(player) = self.player else {
            return;
        };
        if world.actor_get_box(player).is_none() {
            return;
        }
        self.using_object.del_object(self.dest_object_id);
        let box_index = world.actor_get_box_index(player);
        let Some(dest_idx) = self.find_box_dest_internal(box_index) else {
            return;
        };
        let dest_frame = self.box_dests[dest_idx].frame;
        self.dest_object = UsingObject {
            id: self.dest_object_id,
            pos: world.frame_world_pos(dest_frame),
            radius_sq: 1.0,
            flags: 0,
            frame: Some(dest_frame),
            actor: None,
            sector: None,
            item: UsingItem {
                id: GAMEITEM_SPECIAL_ACTION,
                ammo_loaded: USING_ACTION_DROP_BOX,
                using_object_id: self.dest_object_id,
            },
        };
        self.using_object.add_object(self.dest_object);
    }

    // ------------------------------------------------------------------------
    // 27. C_game::BoxPlacement_SaveInfo (0x5b36b0 / RVA 0x1b36b0, game.cpp)
    // ------------------------------------------------------------------------

    /// Saves a box's local transform and parent into `box_placement_temp` (and
    /// records its frame placement for `Done`) (`C_game::BoxPlacement_SaveInfo`).
    pub fn box_placement_save_info<W: MissionWorld>(&mut self, world: &W, frm: FrameId) {
        self.add_frame_placement_internal(world, frm);
        for i in (0..self.box_placement_temp.len()).rev() {
            if self.box_placement_temp[i].frame == frm {
                self.box_placement_temp.swap_remove(i);
            }
        }
        self.box_placement_temp.push(BoxPlacementTemp {
            frame: frm,
            parent: world.frame_parent(frm),
            pos: world.frame_pos(frm),
            dir: world.frame_dir(frm),
        });
    }

    // ------------------------------------------------------------------------
    // 28. C_game::BoxPlacement_DelInfo (0x5b3a90 / RVA 0x1b3a90, game.cpp)
    // ------------------------------------------------------------------------

    /// Removes the saved placement record for `frm` from `box_placement_temp`
    /// (`C_game::BoxPlacement_DelInfo`).
    pub fn box_placement_del_info(&mut self, frm: FrameId) -> bool {
        if let Some(pos) = self.box_placement_temp.iter().rposition(|t| t.frame == frm) {
            self.box_placement_temp.swap_remove(pos);
            return true;
        }
        false
    }

    // ========================================================================
    // Internal Helpers (faithful to inlined/sibling `C_game` methods)
    // ========================================================================

    fn apply_game_failed_result(&mut self, res: i32) {
        match res {
            GAMEFAILED_RESULT_EXIT => self.mission_end = MISSION_END_EXIT,
            GAMEFAILED_RESULT_4FC => self.mission_end = MISSION_END_4FC,
            MAINMENU_LOAD_GAME | GAMEFAILED_RESULT_RETRY => {
                self.mission_end = MISSION_END_RETRY;
            }
            _ => {}
        }
    }

    fn find_box_dest_internal(&self, id: i32) -> Option<usize> {
        self.box_dests.iter().rposition(|d| d.id == id)
    }

    fn add_frame_placement_internal<W: MissionWorld>(&mut self, world: &W, frm: FrameId) {
        if world.frame_actor(frm).is_some() {
            return;
        }
        if self.frame_placements.iter().rev().any(|fp| fp.frame == frm) {
            return;
        }
        self.frame_placements.push(FramePlacement {
            frame: frm,
            parent: world.frame_parent(frm),
            pos: world.frame_pos(frm),
            rot: world.frame_rot(frm),
            scale: world.frame_scale(frm),
            on: world.frame_is_on(frm),
        });
    }

    fn free_frame_placement_subtree_internal<W: MissionWorld>(&mut self, world: &W, root: FrameId) {
        let mut stack = vec![root];
        let mut visited = BTreeSet::new();
        while let Some(frm) = stack.pop() {
            if visited.len() >= MAX_SUBTREE_WALK_NODES || !visited.insert(frm) {
                continue;
            }
            if let Some(pos) = self.frame_placements.iter().rposition(|fp| fp.frame == frm) {
                self.frame_placements.swap_remove(pos);
            }
            for child in world.frame_children(frm) {
                stack.push(child);
            }
        }
    }

    fn add_temporary_actor_internal<W: MissionWorld>(&mut self, world: &mut W, act: ActorId) {
        if self.temporary_actors.iter().rev().any(|&a| a == act) {
            return;
        }
        world.actor_game_init(act);
        match world.actor_state(act) {
            ACTSTATE_ACTIVE => self.active_actors.push(act),
            ACTSTATE_INACTIVE => self.inactive_actors.push(act),
            _ => {}
        }
        self.temporary_actors.push(act);
    }

    fn intern_temp_act_add_internal<W: MissionWorld>(&mut self, world: &W, act: ActorId) {
        if self.temporary_actors.iter().rev().any(|&a| a == act) {
            return;
        }
        match world.actor_state(act) {
            ACTSTATE_ACTIVE => self.active_actors.push(act),
            ACTSTATE_INACTIVE => self.inactive_actors.push(act),
            _ => {}
        }
        self.temporary_actors.push(act);
    }

    fn remove_temporary_actor_internal<W: MissionWorld>(&mut self, world: &mut W, act: ActorId) {
        if self.removed_actors.iter().rev().any(|&a| a == act) {
            return;
        }
        world.actor_set_state(act, ACTSTATE_NONE);
        self.act_state_changed = true;
        self.removed_actors.push(act);
    }

    fn flush_removed_actors_internal<W: MissionWorld>(&mut self, world: &mut W) {
        if self.removed_actors.is_empty() {
            return;
        }
        let to_remove = std::mem::take(&mut self.removed_actors);
        for act in to_remove.into_iter().rev() {
            if let Some(pos) = self.temporary_actors.iter().rposition(|&a| a == act) {
                self.temporary_actors.swap_remove(pos);
                self.invalidate_actor(world, act, false);
                world.actor_game_done(act);
                world.actor_release(act);
            }
        }
    }

    fn clear_temporary_actors_internal<W: MissionWorld>(&mut self, world: &mut W) {
        let (nm0, nm1) = world.new_mission_actors();
        let temps = std::mem::take(&mut self.temporary_actors);
        for act in temps.into_iter().rev() {
            if Some(act) == nm0 || Some(act) == nm1 {
                continue;
            }
            self.invalidate_actor(world, act, false);
            world.actor_game_done(act);
            world.actor_release(act);
        }
    }

    fn change_act_state_internal<W: MissionWorld>(&mut self, world: &mut W) {
        self.act_state_changed = false;
        let mut i = 0;
        while i < self.active_actors.len() {
            let act = self.active_actors[i];
            if world.actor_state(act) != ACTSTATE_ACTIVE {
                world.actor_change_state(act);
                if world.actor_state(act) != ACTSTATE_NONE {
                    self.inactive_actors.push(act);
                }
                self.active_actors.swap_remove(i);
            } else {
                i += 1;
            }
        }
        let mut i = 0;
        while i < self.inactive_actors.len() {
            let act = self.inactive_actors[i];
            if world.actor_state(act) != ACTSTATE_INACTIVE {
                world.actor_change_state(act);
                if world.actor_state(act) != ACTSTATE_NONE {
                    self.active_actors.push(act);
                }
                self.inactive_actors.swap_remove(i);
            } else {
                i += 1;
            }
        }
    }

    fn find_actors_vect_internal<W: MissionWorld>(&mut self, world: &mut W) {
        let global = world.global_actors();
        let mut idx = 0;
        while idx < self.find_actors.len() {
            let fa = self.find_actors[idx];
            if let Some(&found) = global.iter().rev().find(|a| a.0 == fa.id) {
                world.program_bind_actor(fa.program, fa.reg, found);
                self.find_actors.swap_remove(idx);
            } else {
                idx += 1;
            }
        }
    }

    fn tick_dead_humans_internal<W: MissionWorld>(&mut self, world: &mut W, time: u32) {
        for &h in self.dead_humans.clone().iter().rev() {
            world.actor_tick(h, time);
        }
    }

    fn del_dead_human_for_tick_internal(&mut self, human: ActorId) {
        if let Some(pos) = self.dead_humans.iter().rposition(|&h| h == human) {
            self.dead_humans.swap_remove(pos);
        }
    }

    fn death_actor_process_internal<W: MissionWorld>(&mut self, world: &mut W) {
        let victims = std::mem::take(&mut self.death_actors);
        for act in victims.into_iter().rev() {
            let t = world.actor_type(act);
            if t == ACTOR_PLAYER || t == ACTOR_ENTITY {
                world.actor_force_death(act);
            }
        }
    }

    fn set_active_traffic_p_internal<W: MissionWorld>(&mut self, world: &mut W, time: u32) {
        if !self.traffic_timer.tick(time) {
            return;
        }
        if let Some(cam) = world.active_camera() {
            let pos = world.frame_world_pos(cam);
            world.traffic_set_active_generator(pos);
        }
    }

    fn tick_effects_internal<W: MissionWorld>(&mut self, world: &mut W, time: u32) {
        if self.sounds_fading == 0 && !self.sound_play_timer.tick(time) {
            return;
        }
        let mut i = 0;
        while i < self.sound_play.len() {
            let snd = self.sound_play[i].sound;
            let mut stopped = !world.sound_is_playing(snd);
            if !stopped && !world.sound_get_loop(snd) {
                let curr = world.sound_get_curr_time(snd);
                if self.sound_play[i].time > curr {
                    stopped = true;
                } else {
                    self.sound_play[i].time = curr;
                }
            }
            if !stopped {
                if self.sound_play[i].fading {
                    let fade = self.sound_play[i].fade;
                    let target = self.sound_play[i].volume;
                    let vol = (time as f32) * fade + world.sound_get_volume(snd);
                    if fade > 0.0 {
                        if !vol.is_finite() || vol >= target {
                            world.sound_set_volume(snd, target);
                            self.sound_play[i].fading = false;
                            self.sounds_fading = self.sounds_fading.saturating_sub(1);
                        } else {
                            world.sound_set_volume(snd, vol);
                        }
                    } else if !vol.is_finite() || vol <= 0.0 {
                        world.sound_set_on(snd, false, true);
                        self.sounds_fading = self.sounds_fading.saturating_sub(1);
                    } else {
                        world.sound_set_volume(snd, vol);
                    }
                }
                i += 1;
            } else {
                world.sound_set_on(snd, false, true);
                world.sound_unlink(snd);
                world.sound_release(snd);
                self.sound_play.swap_remove(i);
            }
        }
    }

    fn clear_effects_internal<W: MissionWorld>(&mut self, world: &mut W) {
        for sp in self.sound_play.iter().rev() {
            world.sound_set_on(sp.sound, false, true);
            world.sound_unlink(sp.sound);
            world.sound_release(sp.sound);
        }
        self.sound_play.clear();
    }

    fn tick_shadows_internal<W: MissionWorld>(&mut self, world: &mut W, time: u32) {
        if !self.shadow_timer.tick(time) || self.shadow_temp.is_empty() {
            return;
        }
        let humans = self.human_shadows_next;
        self.human_shadows_next = !humans;
        let own = if humans {
            self.player.and_then(|p| world.actor_frame(p))
        } else {
            self.player
                .and_then(|p| world.actor_get_car(p))
                .and_then(|c| world.actor_frame(c))
        };
        let list = if humans {
            &mut self.shadow_items
        } else {
            &mut self.car_shadow_items
        };
        if list.is_empty() {
            return;
        }
        let Some(cam) = world.active_camera() else {
            return;
        };
        let pos = world
            .frame_world_pos(cam)
            .add(world.frame_world_dir(cam).scale(3.0));
        for item in list.iter_mut().rev() {
            if Some(item.frame) == own {
                item.dist = 0.0;
            } else {
                let d = world.frame_world_pos(item.frame).sub(pos).square();
                item.dist = if d.is_finite() { d } else { f32::MAX };
            }
        }
        list.sort_by(|a, b| a.dist.total_cmp(&b.dist));
        let max_shadows = world.options().shadows;
        for (i, item) in list.iter_mut().enumerate().rev() {
            if i < max_shadows {
                if !item.on {
                    if let Some(model) = item.model {
                        world.link_frame(model, Some(item.frame), 0);
                        world.update_frame(item.frame);
                    }
                    item.on = true;
                    if let Some(rep) = item.replaced_frame {
                        world.set_frame_on(rep, false);
                    }
                }
            } else if item.on {
                if let Some(model) = item.model {
                    world.link_frame(model, None, 0);
                    world.close_frame(model);
                    world.update_frame(item.frame);
                }
                item.on = false;
                if let Some(rep) = item.replaced_frame {
                    world.set_frame_on(rep, true);
                }
            }
        }
    }

    fn add_shoot_light_internal<W: MissionWorld>(
        &mut self,
        world: &mut W,
        pos: Vec3,
        range: f32,
        time: i32,
        flags: u16,
    ) {
        let range = if range.is_finite() { range } else { 0.0 };
        for sl in self.shoot_lights.iter_mut().rev() {
            if sl.time < 1 {
                if let Some(lt) = sl.light {
                    world.light_set_range(lt, range * 0.5, range);
                    world.light_set_pos(lt, pos);
                    world.light_update(lt);
                    world.light_link_to_sector_at_pos(lt);
                    world.light_set_on(lt, true);
                    world.light_set_diffuse_power(lt, self.rng.next_f32() * 0.4 + 0.8);
                    sl.time = i64::from(time);
                    sl.flags = flags;
                    return;
                }
            }
        }
    }

    fn shoot_light_tick_internal<W: MissionWorld>(&mut self, world: &mut W, time: u32) {
        for sl in self.shoot_lights.iter_mut().rev() {
            if sl.time > 0 {
                sl.time = sl.time.saturating_sub(i64::from(time));
                if let Some(lt) = sl.light {
                    if sl.time <= 0 {
                        world.light_unlink_and_disable(lt);
                    } else if (sl.flags & SHOOTLIGHTF_FLICKER) != 0 {
                        if sl.time > 500 {
                            world.light_set_diffuse_power(lt, self.rng.next_f32() * 0.4 + 0.8);
                        } else {
                            world.light_set_diffuse_power(lt, (sl.time as f32) * 0.002);
                        }
                    }
                }
            }
        }
    }

    fn light_cache_tick_internal<W: MissionWorld>(&mut self, world: &mut W, time: u32) {
        if self.light_cache.is_empty() {
            return;
        }
        if self.light_cache_time > 0 {
            self.light_cache_time = self.light_cache_time.saturating_sub(i64::from(time));
            return;
        }
        self.light_cache_time = 2023;
        let Some(cam) = world.active_camera() else {
            return;
        };
        let range = world.camera_fcp();
        let pos = world.frame_world_pos(cam);
        for &lt in self.light_cache.iter().rev() {
            let dir = world.frame_world_pos(lt).sub(pos);
            let sum = world.light_far_range(lt) + range + 15.0;
            let r2 = sum * sum;
            world.set_frame_on(lt, r2 > dir.square());
        }
    }

    fn tick_hydrant_internal<W: MissionWorld>(&mut self, world: &mut W) {
        let Some(cam) = world.active_camera() else {
            return;
        };
        let cam_pos = world.frame_world_pos(cam);
        let mut i = 0;
        while i < self.hydrants.len() {
            let h = self.hydrants[i];
            if !world.is_particle_alive(h.particle) {
                if let Some(f) = h.frame {
                    world.set_frame_on(f, false);
                    world.release_frame(f);
                }
                self.hydrants.swap_remove(i);
            } else if h.pos.sub(cam_pos).square() > 150.0 * 150.0 {
                if let Some(f) = h.frame {
                    world.set_frame_on(f, false);
                    world.release_frame(f);
                }
                world.destroy_particle(h.particle);
                self.hydrants.swap_remove(i);
            } else {
                let mut hit = world.collision_test_line_v(
                    h.pos,
                    Vec3::new(0.0, 1.0, 0.0),
                    DYNCOLLF_UPPER,
                    COLF_ALL,
                );
                if let Some(c) = hit {
                    if let Some(owner) = c.owner {
                        if world.actor_type(owner) != ACTOR_CAR {
                            hit = None;
                        }
                    }
                }
                if hit.is_some() {
                    if !self.hydrants[i].blocked {
                        self.hydrants[i].blocked = true;
                        world.pause_particle(h.particle, false);
                    }
                } else if self.hydrants[i].blocked {
                    self.hydrants[i].blocked = false;
                    world.pause_particle(h.particle, true);
                }
                i += 1;
            }
        }
    }

    fn del_all_hydrants_internal<W: MissionWorld>(&mut self, world: &mut W) {
        for h in self.hydrants.drain(..).rev() {
            world.destroy_particle(h.particle);
            if let Some(f) = h.frame {
                world.set_frame_on(f, false);
                world.release_frame(f);
            }
        }
    }

    fn tick_scream_areas_internal<W: MissionWorld>(&mut self, world: &W) {
        let Some(cam) = world.active_camera() else {
            self.camera_scream_areas = 1;
            return;
        };
        let pos = world.frame_world_pos(cam);
        let mut mask = 0u16;
        for sa in self.scream_areas.iter().rev() {
            if world.area_check_point(sa.area, pos) {
                mask |= sa.id;
            }
        }
        self.camera_scream_areas = if mask == 0 { 1 } else { mask };
    }

    fn tick_semaphores_internal<W: MissionWorld>(&mut self, world: &mut W) {
        let lx = SEMAPHORE_LIGHTS[self.semaphore_phase_x % SEMAPHORE_LIGHTS.len()];
        let lz = SEMAPHORE_LIGHTS[self.semaphore_phase_z % SEMAPHORE_LIGHTS.len()];
        for sem in self.semaphores.iter().rev() {
            let lights = match sem.axis {
                SemaphoreAxis::X => lx,
                SemaphoreAxis::Z => lz,
            };
            if let Some(r) = sem.red {
                world.set_frame_on(r, lights.red);
            }
            if let Some(o) = sem.orange {
                world.set_frame_on(o, lights.orange);
            }
            if let Some(g) = sem.green {
                world.set_frame_on(g, lights.green);
            }
        }
    }

    fn free_semaphores_internal<W: MissionWorld>(&mut self, world: &mut W) {
        for sem in self.semaphores.iter().rev() {
            if let Some(r) = sem.red {
                world.set_frame_on(r, true);
            }
            if let Some(o) = sem.orange {
                world.set_frame_on(o, true);
            }
            if let Some(g) = sem.green {
                world.set_frame_on(g, true);
            }
        }
        self.semaphores.clear();
    }

    fn tick_city_music_internal<W: MissionWorld>(&mut self, world: &mut W, time: u32) {
        if self.city_music_time >= 0 {
            self.city_music_time = self.city_music_time.saturating_sub(i64::from(time));
            return;
        }
        self.city_music_time = 10_000;
        if self.city_music_areas.is_empty() {
            return;
        }
        for s in self.i_shows.iter().rev() {
            if s.id != self.city_music && s.id != self.city_music_old && s.open {
                let _ = world.i_show_get_event(s.id);
                if world.i_show_get_event(s.id) == 0 {
                    return;
                }
            }
        }
        let Some(cam) = world.active_camera() else {
            return;
        };
        let pos = world.frame_world_pos(cam);
        for &area in self.city_music_areas.iter().rev() {
            if world.area_check_point(area, pos) {
                if self.city_music_area == Some(area) {
                    return;
                }
                self.city_music_area = Some(area);
                let name = world.frame_name(area);
                let suffix: String = name.chars().skip(11).take(2).collect();
                if suffix.len() < 2 {
                    return;
                }
                let file = format!("sounds\\music\\city_music_{suffix}.ogg");
                if let Some(curr) = self.i_shows.iter().rev().find(|s| s.id == self.city_music) {
                    if curr.name.as_deref() == Some(file.as_str()) {
                        return;
                    }
                }
                if self.city_music_old > -1 {
                    self.destroy_i_show_internal(world, self.city_music_old);
                }
                self.city_music_old = self.city_music;
                if self.has_i_show(self.city_music_old) {
                    self.i_show_loop_internal(self.city_music_old, false);
                    self.i_show_fade_internal(world, self.city_music_old, 0.5, 0.0, 5000);
                }
                let new_id = self.next_i_show_id;
                self.next_i_show_id = self.next_i_show_id.wrapping_add(1);
                self.city_music = new_id;
                let opened = world.i_show_open(new_id, &file);
                self.i_shows.push(IShowEntry {
                    id: new_id,
                    flags: ISHOWF_CITY_MUSIC,
                    name: Some(file),
                    volume: 1.0,
                    open: opened,
                });
                if opened {
                    world.i_show_play(new_id);
                    self.i_show_loop_internal(new_id, true);
                    self.i_show_fade_internal(world, new_id, 0.0, 0.5, 5000);
                }
                return;
            }
        }
    }

    fn has_i_show(&self, id: i32) -> bool {
        self.i_shows.iter().rev().any(|s| s.id == id && s.open)
    }

    fn i_show_store_volume_internal(&mut self, id: i32, vol: f32) {
        if let Some(s) = self.i_shows.iter_mut().rev().find(|s| s.id == id) {
            s.volume = vol;
        }
    }

    fn i_show_loop_internal(&mut self, id: i32, looping: bool) {
        if let Some(s) = self.i_shows.iter_mut().rev().find(|s| s.id == id) {
            if looping {
                s.flags |= ISHOWF_LOOP;
            } else {
                s.flags &= !ISHOWF_LOOP;
            }
        }
    }

    fn i_show_fade_internal<W: MissionWorld>(
        &mut self,
        world: &mut W,
        id: i32,
        from: f32,
        to: f32,
        length: i64,
    ) {
        if length < 1 {
            return;
        }
        if let Some(pos) = self.i_show_fades.iter().rposition(|f| f.id == id) {
            self.i_show_fades.swap_remove(pos);
        }
        if !self.has_i_show(id) {
            return;
        }
        let mv = world.options().music_volume;
        world.i_show_set_volume(id, mv * from);
        self.i_show_fades.push(IShowFade {
            id,
            from,
            to,
            time: 0,
            length,
        });
    }

    fn destroy_i_show_internal<W: MissionWorld>(&mut self, world: &mut W, id: i32) {
        if let Some(pos) = self.i_shows.iter().rposition(|s| s.id == id) {
            if self.i_shows[pos].open {
                world.i_show_stop(id);
                world.i_show_close_and_release(id);
            }
            self.i_shows.swap_remove(pos);
        }
    }

    fn destroy_i_show_all_internal<W: MissionWorld>(&mut self, world: &mut W) {
        for s in self.i_shows.iter().rev() {
            if s.open {
                world.i_show_close_and_release(s.id);
            }
        }
        self.i_shows.clear();
        self.i_show_fades.clear();
        self.film_music_streams.clear();
    }

    fn tick_driver_man_internal<W: MissionWorld>(&mut self, world: &mut W) {
        if world.options().game_effects < OPTION_MEDIUM {
            return;
        }
        for dm in self.driver_men.iter().rev() {
            let steer_max = world.actor_car_steer_max(dm.car);
            let ratio = if steer_max.is_finite() && steer_max.abs() > MRG_ZERO {
                world.actor_car_steer(dm.car) / steer_max
            } else {
                0.0
            };
            let anim_len = if dm.formula {
                self.wheel_anim_time_formula
            } else {
                self.wheel_anim_time
            };
            let t = ((ratio + 1.0) * 0.5 * anim_len).clamp(0.0, i32::MAX as f32) as i32;
            world.model_set_anim_time(dm.model, dm.anim, t);
            world.model_tick(dm.model, 0);
        }
    }

    fn scratch_delete_from_car_internal<W: MissionWorld>(&mut self, world: &mut W, car: ActorId) {
        for s in self.scratches.iter_mut() {
            if s.car == Some(car) {
                if let Some(frm) = s.frame {
                    world.set_frame_on(frm, false);
                    world.link_frame(frm, None, 0);
                }
                s.car = None;
                s.car_frame = None;
                s.hits = 0;
            }
        }
    }

    fn item_blur_del_item_internal<W: MissionWorld>(
        &mut self,
        world: &mut W,
        index: usize,
        remove: bool,
    ) {
        if index >= self.item_blurs.len() {
            return;
        }
        for copy in self.item_blurs[index].copies.drain(..) {
            world.link_frame(copy, None, 0);
            world.release_frame(copy);
        }
        if remove {
            self.item_blurs.swap_remove(index);
        }
    }

    fn item_blur_done_internal<W: MissionWorld>(&mut self, world: &mut W) {
        for idx in (0..self.item_blurs.len()).rev() {
            self.item_blur_del_item_internal(world, idx, false);
        }
        self.item_blurs.clear();
        self.item_blur = false;
    }

    fn get_tangents(normal: Vec3) -> (Vec3, Vec3) {
        if normal.x.abs() < MRG_ZERO && normal.z.abs() < MRG_ZERO {
            return (Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0));
        }
        let u0 = normal.cross(Vec3::new(0.0, 1.0, 0.0));
        let v = u0.cross(normal);
        let u = normal.cross(v);
        (u, v)
    }

    fn fit_track_internal<W: MissionWorld>(
        &self,
        world: &mut W,
        pos: &mut Vec3,
        normal: &mut Vec3,
    ) {
        let (u, v) = Self::get_tangents(*normal);
        let dirs = [u, v, u.neg(), v.neg()];
        for dir in dirs.into_iter().rev() {
            if let Some(hit) = world.collision_test_line_v(*pos, dir, COLF_ALL, 0) {
                *normal = normal.add(dir);
                let dist = pos.distance_to_plane(hit.hit_pos, hit.hit_normal);
                if dist < 0.707 {
                    let d = 0.707 - dist;
                    *pos = pos.add(hit.hit_normal.scale(d));
                }
            }
        }
        *normal = normal.safe_normalize();
    }

    fn next_track_projector_internal(&mut self) {
        if !self.track_projectors.is_empty() {
            self.track_projector_next =
                (self.track_projector_next + 1) % self.track_projectors.len();
        }
    }

    fn create_track_effect_core<W: MissionWorld>(
        &mut self,
        world: &mut W,
        pos: &mut Vec3,
        normal: &mut Vec3,
        orient: TrackOrientation,
        params: TrackEffectParams,
    ) -> Option<FrameId> {
        if params.texture < 0 || (params.texture as usize) >= NUM_TRACK_TEXTURES {
            return None;
        }
        let tex = self.track_textures[params.texture as usize]?;
        if self.track_projectors.is_empty() {
            return None;
        }
        let idx = self.track_projector_next % self.track_projectors.len();
        if self.track_projectors[idx].in_collision {
            let cid = self.track_projectors[idx].coll.id;
            world.collision_dyn_erase(cid);
            self.track_projectors[idx].in_collision = false;
        }

        *pos = pos.sanitized();
        *normal = normal.sanitized();
        let mut ret = None;

        if let Some(pf) = self.track_projectors[idx].frame {
            if params.collision {
                let cid = self.track_projectors[idx].coll.id;
                let coll = DynamicCollObject {
                    id: cid,
                    coll_type: DYNCOLL_TRACK,
                    flags: DYNCOLLF_TRACK | DYNCOLLF_LOWER,
                    bbox: BBox::default(),
                    bsphere: BSphere {
                        pos: Vec3::new(pos.x, pos.y - 0.5, pos.z),
                        radius: 0.3,
                    },
                    frame: None,
                    owner: None,
                    matrix: Mat4::IDENTITY,
                    inv_matrix: Mat4::IDENTITY,
                };
                self.track_projectors[idx].in_collision = true;
                self.track_projectors[idx].coll = coll;
                world.collision_dyn_insert(&coll);
            }
            if params.fit {
                self.fit_track_internal(world, pos, normal);
            }

            world.projector_set_lock(pf, I3DLOCK_NONE);
            world.set_frame_on(pf, true);
            world.set_frame_pos(pf, *pos);
            match orient {
                TrackOrientation::Angle(a) => {
                    let a = if a.is_finite() { a } else { 0.0 };
                    world.set_frame_dir(pf, *normal, a);
                }
                TrackOrientation::Dir(d) => {
                    world.set_frame_dir1(pf, *normal, d.sanitized());
                }
            }

            let size = params.size.sanitized();
            let sr = if params.size_rnd.is_finite() {
                params.size_rnd
            } else {
                0.0
            };
            let r = (self.rng.next_f32() * 2.0 - 1.0) * sr;
            world.set_frame_scale(pf, Vec3::new(size.x + r, size.y + r, size.z));
            world.update_frame(pf);
            world.set_frame_sector(pf);
            world.projector_set_mode(pf, PROJECTOR_MODE_BLEND);
            world.projector_set_orthogonal(pf, true);
            world.projector_set_texture(pf, tex);
            let alpha = if params.alpha.is_finite() {
                params.alpha
            } else {
                1.0
            };
            world.projector_set_alpha(pf, alpha);
            let light = world.scene_get_lightness(*pos);
            let light = if light.is_finite() { light } else { 1.0 };
            world.projector_set_color(pf, Vec3::new(light, light, light));

            if params.grow {
                self.track_projectors[idx].growing = true;
                self.track_projectors[idx].scale = 0.1;
                self.growing_projectors = self.growing_projectors.saturating_add(1);
                let mut cur_scale = world.frame_scale(pf).sanitized();
                cur_scale.x *= 0.1;
                cur_scale.y *= 0.1;
                world.set_frame_scale(pf, cur_scale);
                world.update_frame(pf);
            } else {
                self.track_projectors[idx].growing = false;
                world.projector_set_lock(pf, I3DLOCK_RECEIVERS);
            }

            self.track_projectors[idx].hit_frame = params.hit_frame;
            ret = Some(pf);
        }

        self.next_track_projector_internal();
        ret
    }

    #[allow(clippy::too_many_arguments)]
    fn new_shoot_internal<W: MissionWorld>(
        &mut self,
        world: &mut W,
        actor: Option<ActorId>,
        pos: Vec3,
        dir: Vec3,
        power: f32,
        particle: i32,
        frm: Option<FrameId>,
        count: i32,
    ) {
        let pos = pos.sanitized();
        let dir = dir.sanitized();
        let range = dir.magnitude();
        let n = dir.safe_normalize();
        let hit = world.collision_test_line_h_static(pos, dir, 0x60_0000);
        let (shot_dir, hit_pos, hit_normal, did_hit, sound, mat, hit_frame, cid, cflags, cframe) =
            if let Some(h) = hit {
                let info = world.material_info(h.material);
                let hf = if (h.material == MAT_GLASS || h.material == MAT_CRASH)
                    && (h.flags & (COLLHF_DYNAMIC | COLLHF_NONFACE)) != 0
                {
                    h.frame
                } else {
                    None
                };
                (
                    h.hit_pos.sub(pos),
                    h.hit_pos,
                    h.hit_normal,
                    true,
                    info.shot_sound,
                    h.material,
                    hf,
                    Some(h.coll_id),
                    h.flags,
                    h.frame,
                )
            } else {
                (
                    dir,
                    Vec3::ZERO,
                    Vec3::ZERO,
                    false,
                    -1,
                    0,
                    None,
                    None,
                    0,
                    None,
                )
            };
        let shots_n = count.max(1) as usize;
        let per_power = if shots_n > 1 {
            power / (shots_n as f32)
        } else {
            power
        };
        for _ in 0..shots_n {
            self.shoots.push(Shoot {
                pos,
                dir: shot_dir,
                range,
                curr_pos: pos,
                power: per_power,
                actor,
                frame: hit_frame,
                coll_id: cid,
                coll_flags: cflags,
                coll_frame: cframe,
                hit_pos,
                hit_normal,
                hit: did_hit,
                sound,
                material: mat,
            });
        }
        if particle > 0 && world.options().particles >= OPTION_MEDIUM {
            world.create_particle(particle, Vec3::ZERO, Vec3::new(0.0, 0.0, 1.0), 0, frm);
        }
        let _ = n;
        world.sound_arena_emit(pos, 50.0, 1.0, 2, actor);
        world.traffic_new_panic(pos);
    }
}

enum TrackOrientation {
    Angle(f32),
    Dir(Vec3),
}

// ============================================================================
// In-Memory Reference World (`DefaultMissionWorld`) for Runtime & Unit Tests
// ============================================================================

#[cfg(test)]
#[derive(Clone, Debug)]
pub struct FrameRecord {
    pub frame_type: u32,
    pub name: String,
    pub pos: Vec3,
    pub world_pos: Vec3,
    pub dir: Vec3,
    pub world_dir: Vec3,
    pub rot: Quat,
    pub scale: Vec3,
    pub world_scale: Vec3,
    pub on: bool,
    pub matrix: Mat4,
    pub parent: Option<FrameId>,
    pub children: Vec<FrameId>,
    pub render_number: u32,
    pub bound_volume: BVolume,
    pub actor: Option<ActorId>,
    pub far_range: f32,
    pub projector_lock: u32,
    pub projector_mode: u32,
    pub projector_ortho: bool,
    pub projector_texture: Option<TextureId>,
    pub projector_alpha: f32,
    pub projector_color: Vec3,
    pub released: bool,
    pub closed: bool,
    pub deleted: bool,
    pub debustized: bool,
    pub no_shadow: bool,
    pub updated_count: u32,
    pub anim_slot: Option<(AnimSetId, u32)>,
    pub anim_time: i32,
    pub legs_hidden: bool,
    pub area_contains: bool,
}

#[cfg(test)]
impl Default for FrameRecord {
    fn default() -> Self {
        Self {
            frame_type: FRAME_VISUAL,
            name: String::new(),
            pos: Vec3::ZERO,
            world_pos: Vec3::ZERO,
            dir: Vec3::new(0.0, 0.0, 1.0),
            world_dir: Vec3::new(0.0, 0.0, 1.0),
            rot: Quat::IDENTITY,
            scale: Vec3::ONE,
            world_scale: Vec3::ONE,
            on: true,
            matrix: Mat4::IDENTITY,
            parent: None,
            children: Vec::new(),
            render_number: 0,
            bound_volume: BVolume {
                bbox: BBox {
                    min: Vec3::new(-0.5, -0.5, -0.5),
                    max: Vec3::new(0.5, 0.5, 0.5),
                },
                bsphere: BSphere {
                    pos: Vec3::ZERO,
                    radius: 0.866,
                },
            },
            actor: None,
            far_range: 20.0,
            projector_lock: I3DLOCK_NONE,
            projector_mode: 0,
            projector_ortho: false,
            projector_texture: None,
            projector_alpha: 1.0,
            projector_color: Vec3::ONE,
            released: false,
            closed: false,
            deleted: false,
            debustized: false,
            no_shadow: false,
            updated_count: 0,
            anim_slot: None,
            anim_time: 0,
            legs_hidden: false,
            area_contains: false,
        }
    }
}

#[cfg(test)]
#[derive(Clone, Debug)]
pub struct ActorRecord {
    pub actor_type: u32,
    pub state: u32,
    pub frame: Option<FrameId>,
    pub dead: bool,
    pub rendered: bool,
    pub from_mission: bool,
    pub temporary_car: bool,
    pub own_frame: bool,
    pub properties: [f32; 16],
    pub max_properties: [f32; 16],
    pub car: Option<ActorId>,
    pub using_car: Option<ActorId>,
    pub killer: Option<ActorId>,
    pub seat: i32,
    pub carried_box: Option<FrameId>,
    pub carried_box_index: i32,
    pub tilt: f32,
    pub recoil: f32,
    pub boxer: bool,
    pub sniper: bool,
    pub titanic: bool,
    pub steer: f32,
    pub steer_max: f32,
    pub size_y: f32,
    pub pivot_y: f32,
    pub move_coll: Option<CollId>,
    pub human_colls: Vec<CollId>,
    pub program: Option<ProgramId>,
    pub material_id: i32,
    pub phthing_material: i32,
    pub shot_bone: i32,
    pub hit_accept: bool,
    pub last_pos: Vec3,
    pub last_dir: Vec3,
    pub last_impulse: Vec3,
    pub tick_count: u32,
    pub game_init_count: u32,
    pub game_done_count: u32,
    pub release_count: u32,
    pub hit_count: u32,
    pub last_hit_power: f32,
    pub invalidated_regs: Vec<ActorId>,
    pub invalidated_actors: Vec<ActorId>,
    pub car_damage_invalidated: Vec<ActorId>,
    pub roof_removed: bool,
    pub external_impulses: Vec<(Vec3, Vec3)>,
}

#[cfg(test)]
impl Default for ActorRecord {
    fn default() -> Self {
        Self {
            actor_type: ACTOR_ACTOR,
            state: ACTSTATE_ACTIVE,
            frame: None,
            dead: false,
            rendered: true,
            from_mission: true,
            temporary_car: false,
            own_frame: false,
            properties: [100.0; 16],
            max_properties: [100.0; 16],
            car: None,
            using_car: None,
            killer: None,
            seat: 0,
            carried_box: None,
            carried_box_index: -1,
            tilt: 0.0,
            recoil: 0.0,
            boxer: false,
            sniper: false,
            titanic: false,
            steer: 0.0,
            steer_max: 1.0,
            size_y: 1.8,
            pivot_y: 0.5,
            move_coll: None,
            human_colls: Vec::new(),
            program: None,
            material_id: 0,
            phthing_material: 0,
            shot_bone: 1,
            hit_accept: true,
            last_pos: Vec3::ZERO,
            last_dir: Vec3::ZERO,
            last_impulse: Vec3::ZERO,
            tick_count: 0,
            game_init_count: 0,
            game_done_count: 0,
            release_count: 0,
            hit_count: 0,
            last_hit_power: 0.0,
            invalidated_regs: Vec::new(),
            invalidated_actors: Vec::new(),
            car_damage_invalidated: Vec::new(),
            roof_removed: false,
            external_impulses: Vec::new(),
        }
    }
}

#[cfg(test)]
#[derive(Clone, Debug, Default)]
pub struct SoundRecord {
    pub on: bool,
    pub playing: bool,
    pub looping: bool,
    pub curr_time: u32,
    pub volume: f32,
    pub pos: Vec3,
    pub table_id: Option<i32>,
    pub released: bool,
}

#[cfg(test)]
#[derive(Clone, Debug, Default)]
pub struct LightRecord {
    pub on: bool,
    pub pos: Vec3,
    pub near_range: f32,
    pub far_range: f32,
    pub diffuse_power: f32,
}

#[cfg(test)]
#[derive(Clone, Debug, Default)]
pub struct DefaultMissionWorld {
    pub options: MissionOptions,
    pub scene_render_num: u32,
    pub mission_render_num: u32,
    pub primary_sector: Option<FrameId>,
    pub active_camera: Option<FrameId>,
    pub camera_fcp: f32,
    pub camera_near: f32,
    pub camera_far: f32,
    pub camera_mode: u32,
    pub camera_sniper: bool,
    pub camera_tilt: f32,
    pub base_cache_open: bool,
    pub base_cache_cam_pos: Vec3,
    pub base_cache_timer: i32,
    pub weather_params: BTreeMap<u32, u32>,
    pub weather_reset_count: u32,
    pub cutscene_playing: bool,
    pub fade_ready: bool,
    pub fade_dark: bool,
    pub last_fade: Option<(bool, i32, u32)>,
    pub last_lives: i32,
    pub game_failed_menu_result: i32,
    pub game_failed_menu_calls: Vec<u32>,
    pub frames: BTreeMap<FrameId, FrameRecord>,
    pub actors: BTreeMap<ActorId, ActorRecord>,
    pub global_actor_order: Vec<ActorId>,
    pub mission_actor_order: Vec<ActorId>,
    pub new_mission_actors: (Option<ActorId>, Option<ActorId>),
    pub garage_cars: BTreeSet<ActorId>,
    pub sounds: BTreeMap<SoundId, SoundRecord>,
    pub lights: BTreeMap<LightId, LightRecord>,
    pub materials: Vec<MaterialInfo>,
    pub dyn_colls: BTreeMap<CollId, DynamicCollObject>,
    pub excluded_colls: Vec<CollId>,
    pub dynamic_hits: Vec<DynamicLineHit>,
    pub static_v_hits: Vec<Option<StaticLineHit>>,
    pub hierarchy_hits: Vec<Option<HierarchyLineHit>>,
    pub disabled_static_colls: BTreeSet<CollId>,
    pub particles_created: Vec<(i32, Vec3, Vec3)>,
    pub alive_particles: BTreeSet<i32>,
    pub paused_particles: BTreeMap<i32, bool>,
    pub broken_glass: Vec<(FrameId, String)>,
    pub crash_models: Vec<(FrameId, f32)>,
    pub destroyed_signals: Vec<CollId>,
    pub panic_positions: Vec<Vec3>,
    pub global_programs_run: Vec<String>,
    pub done_programs: Vec<ProgramId>,
    pub bound_actors: Vec<(ProgramId, i32, ActorId)>,
    pub anim_cache: BTreeMap<String, AnimSetId>,
    pub created_grenades: Vec<GrenadeSpawn>,
    pub i_show_events: BTreeMap<i32, i32>,
    pub i_show_volumes: BTreeMap<i32, f32>,
    pub i_show_stopped: BTreeSet<i32>,
    pub racing_present: bool,
    pub racing_mission_race: bool,
    pub racing_tick_count: u32,
    pub racing_m6_result: u32,
    pub crash_objects: usize,
    pub outermost_crash_destroyed: u32,
    pub car_sound_ticks: u32,
    pub sledovacka_removed_cars: Vec<ActorId>,
    pub ai_invalidated: Vec<ActorId>,
    pub dabing_invalidated: Vec<ActorId>,
    pub sound_arena_invalidated: Vec<ActorId>,
    pub possible_coll_removed: Vec<FrameId>,
    pub sectors_light_deleted: Vec<FrameId>,
    pub please_wait_rendered: u32,
    pub next_frame_id: u32,
    pub next_actor_id: u32,
    pub next_sound_id: u32,
    pub sound_construct_ok: bool,
    pub lightness_sample: f32,
    pub unload_actor_ok: bool,
    pub del_actor_ok: bool,
    pub store_active_actor_ok: bool,
    pub can_hit_human: bool,
}

#[cfg(test)]
impl DefaultMissionWorld {
    pub fn new() -> Self {
        Self {
            options: MissionOptions::default(),
            camera_fcp: 200.0,
            camera_near: 0.25,
            camera_far: 250.0,
            materials: vec![MaterialInfo::default(); 64],
            next_frame_id: 1000,
            next_actor_id: 2000,
            next_sound_id: 3000,
            sound_construct_ok: true,
            lightness_sample: 0.75,
            unload_actor_ok: true,
            del_actor_ok: true,
            can_hit_human: true,
            ..Self::default()
        }
    }

    pub fn add_frame(&mut self, id: FrameId, rec: FrameRecord) {
        self.frames.insert(id, rec);
    }

    pub fn add_actor(&mut self, id: ActorId, rec: ActorRecord) {
        self.actors.insert(id, rec);
        if !self.global_actor_order.contains(&id) {
            self.global_actor_order.push(id);
        }
        if !self.mission_actor_order.contains(&id) {
            self.mission_actor_order.push(id);
        }
    }
}

#[cfg(test)]
impl MissionWorld for DefaultMissionWorld {
    fn options(&self) -> MissionOptions {
        self.options
    }
    fn set_draw_distance(&mut self, dist: f32) {
        self.options.draw_distance = dist;
        self.camera_far = dist;
    }
    fn scene_render_number(&self) -> u32 {
        self.scene_render_num
    }
    fn mission_set_render_number(&mut self, num: u32) {
        self.mission_render_num = num;
    }
    fn primary_sector(&self) -> Option<FrameId> {
        self.primary_sector
    }
    fn active_camera(&self) -> Option<FrameId> {
        self.active_camera
    }
    fn camera_fcp(&self) -> f32 {
        self.camera_fcp
    }
    fn camera_get_range(&self) -> (f32, f32) {
        (self.camera_near, self.camera_far)
    }
    fn camera_set_range(&mut self, near: f32, far: f32) {
        self.camera_near = near;
        self.camera_far = far;
    }
    fn camera_mode(&self) -> u32 {
        self.camera_mode
    }
    fn camera_set_sniper_mode(&mut self, on: bool) {
        self.camera_sniper = on;
    }
    fn camera_link(&mut self, _target: Option<FrameId>) {}
    fn camera_game_done(&mut self) {}
    fn camera_set_camera(&mut self, _cam: Option<FrameId>) {}
    fn camera_reset(&mut self) {}
    fn camera_unlock(&mut self, _instant: bool) {}
    fn camera_set_tilt(&mut self, tilt: f32) {
        self.camera_tilt = tilt;
    }
    fn camera_tick(&mut self, _dt: u32) {}
    fn base_cache_is_open(&self) -> bool {
        self.base_cache_open
    }
    fn base_cache_visible_all_frames(&mut self) {}
    fn base_cache_set_cam_pos(&mut self, pos: Vec3) {
        self.base_cache_cam_pos = pos;
    }
    fn base_cache_set_timer(&mut self, timer: i32) {
        self.base_cache_timer = timer;
    }
    fn base_cache_tick(&mut self, _dt: u32) {}

    fn weather_reset(&mut self) {
        self.weather_reset_count += 1;
    }
    fn weather_set_param(&mut self, param: u32, value: u32) {
        self.weather_params.insert(param, value);
    }

    fn render_please_wait(&mut self) {
        self.please_wait_rendered += 1;
    }
    fn cutscene_is_playing(&self) -> bool {
        self.cutscene_playing
    }
    fn cutscene_close(&mut self) {
        self.cutscene_playing = false;
    }
    fn cutscene_set_state(&mut self, _state: u32) {}
    fn indicators_fade_in_out_get_state(&self) -> bool {
        self.fade_ready
    }
    fn indicators_fade_in_out_is_dark(&self) -> bool {
        self.fade_dark
    }
    fn indicators_fade_in_out(&mut self, out: bool, time: i32, color: u32) {
        self.last_fade = Some((out, time, color));
    }
    fn indicators_player_set_lives(&mut self, lives: i32) {
        self.last_lives = lives;
    }
    fn indicators_set_flags(&mut self, _flags: u32) {}
    fn indicators_done_cleanup(&mut self) {}
    fn execute_game_failed_menu(&mut self, reason: u32) -> i32 {
        self.game_failed_menu_calls.push(reason);
        self.game_failed_menu_result
    }
    fn objectives_clear(&mut self) {}
    fn console_unreg_and_clear(&mut self) {}
    fn console_1_tick(&mut self, _dt: u32) {}

    fn frame_type(&self, frame: FrameId) -> u32 {
        self.frames.get(&frame).map_or(FRAME_NULL, |f| f.frame_type)
    }
    fn frame_name(&self, frame: FrameId) -> &str {
        self.frames.get(&frame).map_or("", |f| f.name.as_str())
    }
    fn frame_world_pos(&self, frame: FrameId) -> Vec3 {
        self.frames.get(&frame).map_or(Vec3::ZERO, |f| f.world_pos)
    }
    fn frame_world_dir(&self, frame: FrameId) -> Vec3 {
        self.frames
            .get(&frame)
            .map_or(Vec3::new(0.0, 0.0, 1.0), |f| f.world_dir)
    }
    fn frame_world_scale(&self, frame: FrameId) -> Vec3 {
        self.frames.get(&frame).map_or(Vec3::ONE, |f| f.world_scale)
    }
    fn frame_pos(&self, frame: FrameId) -> Vec3 {
        self.frames.get(&frame).map_or(Vec3::ZERO, |f| f.pos)
    }
    fn frame_dir(&self, frame: FrameId) -> Vec3 {
        self.frames
            .get(&frame)
            .map_or(Vec3::new(0.0, 0.0, 1.0), |f| f.dir)
    }
    fn frame_rot(&self, frame: FrameId) -> Quat {
        self.frames.get(&frame).map_or(Quat::IDENTITY, |f| f.rot)
    }
    fn frame_scale(&self, frame: FrameId) -> Vec3 {
        self.frames.get(&frame).map_or(Vec3::ONE, |f| f.scale)
    }
    fn frame_is_on(&self, frame: FrameId) -> bool {
        self.frames.get(&frame).is_some_and(|f| f.on)
    }
    fn frame_matrix(&self, frame: FrameId) -> Mat4 {
        self.frames.get(&frame).map_or(Mat4::IDENTITY, |f| f.matrix)
    }
    fn frame_parent(&self, frame: FrameId) -> Option<FrameId> {
        self.frames.get(&frame).and_then(|f| f.parent)
    }
    fn frame_children(&self, frame: FrameId) -> Vec<FrameId> {
        self.frames
            .get(&frame)
            .map_or_else(Vec::new, |f| f.children.clone())
    }
    fn frame_render_number(&self, frame: FrameId) -> u32 {
        self.frames.get(&frame).map_or(0, |f| f.render_number)
    }
    fn frame_hr_bound_volume(&self, frame: FrameId) -> BVolume {
        self.frames
            .get(&frame)
            .map_or_else(BVolume::default, |f| f.bound_volume)
    }
    fn frame_actor(&self, frame: FrameId) -> Option<ActorId> {
        self.frames.get(&frame).and_then(|f| f.actor)
    }
    fn set_frame_actor(&mut self, frame: FrameId, actor: Option<ActorId>) {
        if let Some(f) = self.frames.get_mut(&frame) {
            f.actor = actor;
        }
    }
    fn set_frame_on(&mut self, frame: FrameId, on: bool) {
        if let Some(f) = self.frames.get_mut(&frame) {
            f.on = on;
        }
    }
    fn set_frame_pos(&mut self, frame: FrameId, pos: Vec3) {
        if let Some(f) = self.frames.get_mut(&frame) {
            f.pos = pos;
            f.world_pos = pos;
        }
    }
    fn set_frame_dir(&mut self, frame: FrameId, dir: Vec3, _roll: f32) {
        if let Some(f) = self.frames.get_mut(&frame) {
            f.dir = dir;
            f.world_dir = dir;
        }
    }
    fn set_frame_dir1(&mut self, frame: FrameId, normal: Vec3, _up: Vec3) {
        if let Some(f) = self.frames.get_mut(&frame) {
            f.dir = normal;
            f.world_dir = normal;
        }
    }
    fn set_frame_world_dir(&mut self, frame: FrameId, dir: Vec3, _roll: f32) {
        if let Some(f) = self.frames.get_mut(&frame) {
            f.world_dir = dir;
            f.dir = dir;
        }
    }
    fn set_frame_rot(&mut self, frame: FrameId, rot: Quat) {
        if let Some(f) = self.frames.get_mut(&frame) {
            f.rot = rot;
        }
    }
    fn set_frame_scale(&mut self, frame: FrameId, scale: Vec3) {
        if let Some(f) = self.frames.get_mut(&frame) {
            f.scale = scale;
            f.world_scale = scale;
        }
    }
    fn link_frame(&mut self, frame: FrameId, parent: Option<FrameId>, _flags: u32) {
        if let Some(f) = self.frames.get_mut(&frame) {
            f.parent = parent;
        }
    }
    fn update_frame(&mut self, frame: FrameId) {
        if let Some(f) = self.frames.get_mut(&frame) {
            f.updated_count += 1;
        }
    }
    fn set_frame_sector(&mut self, frame: FrameId) {
        let sector = self.primary_sector;
        if let Some(f) = self.frames.get_mut(&frame) {
            if f.parent.is_none() {
                f.parent = sector;
            }
        }
    }
    fn duplicate_frame(&mut self, dst: FrameId, src: FrameId) {
        if let Some(s) = self.frames.get(&src).cloned() {
            if let Some(d) = self.frames.get_mut(&dst) {
                d.name = s.name;
            }
        }
    }
    fn release_frame(&mut self, frame: FrameId) {
        if let Some(f) = self.frames.get_mut(&frame) {
            f.released = true;
        }
    }
    fn close_frame(&mut self, frame: FrameId) {
        if let Some(f) = self.frames.get_mut(&frame) {
            f.closed = true;
        }
    }
    fn scene_delete_frame(&mut self, frame: FrameId) {
        if let Some(f) = self.frames.get_mut(&frame) {
            f.deleted = true;
        }
    }
    fn create_model_frame(&mut self, model_name: &str) -> Option<FrameId> {
        let id = FrameId(self.next_frame_id);
        self.next_frame_id += 1;
        self.frames.insert(
            id,
            FrameRecord {
                frame_type: FRAME_MODEL,
                name: model_name.to_string(),
                ..FrameRecord::default()
            },
        );
        Some(id)
    }
    fn debustize_frame(&mut self, frame: FrameId) {
        if let Some(f) = self.frames.get_mut(&frame) {
            f.debustized = true;
        }
    }
    fn no_shadow_frame(&mut self, frame: FrameId) {
        if let Some(f) = self.frames.get_mut(&frame) {
            f.no_shadow = true;
        }
    }
    fn scene_get_lightness(&self, _pos: Vec3) -> f32 {
        self.lightness_sample
    }
    fn area_check_point(&self, area: FrameId, _pos: Vec3) -> bool {
        self.frames.get(&area).is_some_and(|f| f.area_contains)
    }

    fn projector_set_lock(&mut self, frame: FrameId, lock: u32) {
        if let Some(f) = self.frames.get_mut(&frame) {
            f.projector_lock = lock;
        }
    }
    fn projector_set_mode(&mut self, frame: FrameId, mode: u32) {
        if let Some(f) = self.frames.get_mut(&frame) {
            f.projector_mode = mode;
        }
    }
    fn projector_set_orthogonal(&mut self, frame: FrameId, ortho: bool) {
        if let Some(f) = self.frames.get_mut(&frame) {
            f.projector_ortho = ortho;
        }
    }
    fn projector_set_texture(&mut self, frame: FrameId, tex: TextureId) {
        if let Some(f) = self.frames.get_mut(&frame) {
            f.projector_texture = Some(tex);
        }
    }
    fn projector_set_alpha(&mut self, frame: FrameId, alpha: f32) {
        if let Some(f) = self.frames.get_mut(&frame) {
            f.projector_alpha = alpha;
        }
    }
    fn projector_set_color(&mut self, frame: FrameId, color: Vec3) {
        if let Some(f) = self.frames.get_mut(&frame) {
            f.projector_color = color;
        }
    }

    fn light_set_range(&mut self, light: LightId, near: f32, far: f32) {
        let entry = self.lights.entry(light).or_default();
        entry.near_range = near;
        entry.far_range = far;
    }
    fn light_set_pos(&mut self, light: LightId, pos: Vec3) {
        self.lights.entry(light).or_default().pos = pos;
    }
    fn light_update(&mut self, _light: LightId) {}
    fn light_link_to_sector_at_pos(&mut self, _light: LightId) {}
    fn light_unlink_and_disable(&mut self, light: LightId) {
        self.lights.entry(light).or_default().on = false;
    }
    fn light_set_on(&mut self, light: LightId, on: bool) {
        self.lights.entry(light).or_default().on = on;
    }
    fn light_set_diffuse_power(&mut self, light: LightId, power: f32) {
        self.lights.entry(light).or_default().diffuse_power = power;
    }
    fn light_far_range(&self, frame: FrameId) -> f32 {
        self.frames.get(&frame).map_or(0.0, |f| f.far_range)
    }
    fn delete_light_from_sectors(&mut self, frame: FrameId) {
        self.sectors_light_deleted.push(frame);
    }

    fn create_sound_frame(&mut self) -> Option<SoundId> {
        let id = SoundId(self.next_sound_id);
        self.next_sound_id += 1;
        self.sounds.insert(id, SoundRecord::default());
        Some(id)
    }
    fn sound_construct(&mut self, sound: SoundId, sound_table_id: i32) -> bool {
        if !self.sound_construct_ok {
            return false;
        }
        self.sounds.entry(sound).or_default().table_id = Some(sound_table_id);
        true
    }
    fn sound_set_pos(&mut self, sound: SoundId, pos: Vec3) {
        self.sounds.entry(sound).or_default().pos = pos;
    }
    fn sound_set_sector(&mut self, _sound: SoundId) {}
    fn sound_update(&mut self, _sound: SoundId) {}
    fn sound_set_on(&mut self, sound: SoundId, on: bool, _immediate: bool) {
        let s = self.sounds.entry(sound).or_default();
        s.on = on;
        s.playing = on;
    }
    fn sound_is_playing(&self, sound: SoundId) -> bool {
        self.sounds.get(&sound).is_some_and(|s| s.playing)
    }
    fn sound_get_loop(&self, sound: SoundId) -> bool {
        self.sounds.get(&sound).is_some_and(|s| s.looping)
    }
    fn sound_get_curr_time(&self, sound: SoundId) -> u32 {
        self.sounds.get(&sound).map_or(0, |s| s.curr_time)
    }
    fn sound_get_volume(&self, sound: SoundId) -> f32 {
        self.sounds.get(&sound).map_or(0.0, |s| s.volume)
    }
    fn sound_set_volume(&mut self, sound: SoundId, volume: f32) {
        self.sounds.entry(sound).or_default().volume = volume;
    }
    fn sound_unlink(&mut self, _sound: SoundId) {}
    fn sound_release(&mut self, sound: SoundId) {
        self.sounds.entry(sound).or_default().released = true;
    }
    fn sound_arena_emit(
        &mut self,
        _pos: Vec3,
        _range: f32,
        _volume: f32,
        _kind: i32,
        _actor: Option<ActorId>,
    ) {
    }
    fn sound_arena_invalidate_actor(&mut self, actor: ActorId) {
        self.sound_arena_invalidated.push(actor);
    }
    fn stop_all_scene_sounds(&mut self) {
        for s in self.sounds.values_mut() {
            s.on = false;
            s.playing = false;
        }
    }

    fn i_show_get_event(&self, id: i32) -> i32 {
        self.i_show_events.get(&id).copied().unwrap_or(0)
    }
    fn i_show_set_current_pos(&mut self, _id: i32, _pos: u32) {}
    fn i_show_play(&mut self, id: i32) {
        self.i_show_events.insert(id, 0);
    }
    fn i_show_stop(&mut self, id: i32) {
        self.i_show_stopped.insert(id);
        self.i_show_events.insert(id, ISHOW_EVENT_STOPPED);
    }
    fn i_show_set_volume(&mut self, id: i32, volume: f32) {
        self.i_show_volumes.insert(id, volume);
    }
    fn i_show_open(&mut self, id: i32, _file: &str) -> bool {
        self.i_show_events.insert(id, 0);
        true
    }
    fn i_show_close_and_release(&mut self, id: i32) {
        self.i_show_events.remove(&id);
    }

    fn global_actors(&self) -> Vec<ActorId> {
        self.global_actor_order.clone()
    }
    fn mission_actors(&self) -> Vec<ActorId> {
        self.mission_actor_order.clone()
    }
    fn new_mission_actors(&self) -> (Option<ActorId>, Option<ActorId>) {
        self.new_mission_actors
    }
    fn actor_type(&self, actor: ActorId) -> u32 {
        self.actors
            .get(&actor)
            .map_or(ACTOR_ACTOR, |a| a.actor_type)
    }
    fn actor_state(&self, actor: ActorId) -> u32 {
        self.actors.get(&actor).map_or(ACTSTATE_NONE, |a| a.state)
    }
    fn actor_set_state(&mut self, actor: ActorId, state: u32) {
        if let Some(a) = self.actors.get_mut(&actor) {
            a.state = state;
        }
    }
    fn actor_change_state(&mut self, _actor: ActorId) {}
    fn actor_frame(&self, actor: ActorId) -> Option<FrameId> {
        self.actors.get(&actor).and_then(|a| a.frame)
    }
    fn actor_is_dead(&self, actor: ActorId) -> bool {
        self.actors.get(&actor).is_some_and(|a| a.dead)
    }
    fn actor_is_rendered(&self, actor: ActorId) -> bool {
        self.actors.get(&actor).is_some_and(|a| a.rendered)
    }
    fn actor_from_mission(&self, actor: ActorId) -> bool {
        self.actors.get(&actor).is_some_and(|a| a.from_mission)
    }
    fn actor_is_temporary_car(&self, actor: ActorId) -> bool {
        self.actors.get(&actor).is_some_and(|a| a.temporary_car)
    }
    fn actor_set_own_frame(&mut self, actor: ActorId, own: bool) {
        if let Some(a) = self.actors.get_mut(&actor) {
            a.own_frame = own;
        }
    }
    fn actor_game_init(&mut self, actor: ActorId) {
        if let Some(a) = self.actors.get_mut(&actor) {
            a.game_init_count += 1;
        }
    }
    fn actor_game_done(&mut self, actor: ActorId) {
        if let Some(a) = self.actors.get_mut(&actor) {
            a.game_done_count += 1;
        }
    }
    fn actor_tick(&mut self, actor: ActorId, _dt: u32) {
        if let Some(a) = self.actors.get_mut(&actor) {
            a.tick_count += 1;
        }
    }
    fn actor_release(&mut self, actor: ActorId) {
        if let Some(a) = self.actors.get_mut(&actor) {
            a.release_count += 1;
        }
    }
    fn actor_set_pos(&mut self, actor: ActorId, pos: Vec3) {
        if let Some(a) = self.actors.get_mut(&actor) {
            a.last_pos = pos;
        }
    }
    fn actor_set_dir(&mut self, actor: ActorId, dir: Vec3) {
        if let Some(a) = self.actors.get_mut(&actor) {
            a.last_dir = dir;
        }
    }
    fn actor_absolute_impulse(&mut self, actor: ActorId, impulse: Vec3) {
        if let Some(a) = self.actors.get_mut(&actor) {
            a.last_impulse = impulse;
        }
    }
    fn actor_get_property(&self, actor: ActorId, prop: usize) -> f32 {
        self.actors
            .get(&actor)
            .and_then(|a| a.properties.get(prop).copied())
            .unwrap_or(0.0)
    }
    fn actor_get_max_property(&self, actor: ActorId, prop: usize) -> f32 {
        self.actors
            .get(&actor)
            .and_then(|a| a.max_properties.get(prop).copied())
            .unwrap_or(0.0)
    }
    fn actor_set_property(&mut self, actor: ActorId, prop: usize, value: f32) {
        if let Some(a) = self.actors.get_mut(&actor) {
            if let Some(slot) = a.properties.get_mut(prop) {
                *slot = value;
            }
        }
    }
    fn actor_get_car(&self, actor: ActorId) -> Option<ActorId> {
        self.actors.get(&actor).and_then(|a| a.car)
    }
    fn actor_set_car(&mut self, actor: ActorId, car: Option<ActorId>) {
        if let Some(a) = self.actors.get_mut(&actor) {
            a.car = car;
        }
    }
    fn actor_get_using_car(&self, actor: ActorId) -> Option<ActorId> {
        self.actors.get(&actor).and_then(|a| a.using_car)
    }
    fn actor_set_using_car(&mut self, actor: ActorId, car: Option<ActorId>) {
        if let Some(a) = self.actors.get_mut(&actor) {
            a.using_car = car;
        }
    }
    fn actor_get_killer(&self, actor: ActorId) -> Option<ActorId> {
        self.actors.get(&actor).and_then(|a| a.killer)
    }
    fn actor_set_killer(&mut self, actor: ActorId, killer: Option<ActorId>) {
        if let Some(a) = self.actors.get_mut(&actor) {
            a.killer = killer;
        }
    }
    fn actor_get_seat(&self, actor: ActorId) -> i32 {
        self.actors.get(&actor).map_or(-1, |a| a.seat)
    }
    fn actor_get_box(&self, actor: ActorId) -> Option<FrameId> {
        self.actors.get(&actor).and_then(|a| a.carried_box)
    }
    fn actor_get_box_index(&self, actor: ActorId) -> i32 {
        self.actors.get(&actor).map_or(-1, |a| a.carried_box_index)
    }
    fn actor_player_tilt(&self, actor: ActorId) -> f32 {
        self.actors.get(&actor).map_or(0.0, |a| a.tilt)
    }
    fn actor_player_recoil(&self, actor: ActorId) -> f32 {
        self.actors.get(&actor).map_or(0.0, |a| a.recoil)
    }
    fn actor_set_player_boxer(&mut self, actor: ActorId, on: bool) {
        if let Some(a) = self.actors.get_mut(&actor) {
            a.boxer = on;
        }
    }
    fn actor_set_player_sniper_mode(&mut self, actor: ActorId, on: bool) {
        if let Some(a) = self.actors.get_mut(&actor) {
            a.sniper = on;
        }
    }
    fn actor_player_invalidate_car_damage(&mut self, player: ActorId, car: ActorId) {
        if let Some(a) = self.actors.get_mut(&player) {
            a.car_damage_invalidated.push(car);
        }
    }
    fn actor_bridge_set_titanic(&mut self, bridge: ActorId, on: bool) {
        if let Some(a) = self.actors.get_mut(&bridge) {
            a.titanic = on;
        }
    }
    fn actor_car_remove_roof(&mut self, car_frame: FrameId, remove: bool) {
        if let Some(act) = self.frame_actor(car_frame) {
            if let Some(a) = self.actors.get_mut(&act) {
                a.roof_removed = remove;
            }
        }
    }
    fn actor_car_set_owner(
        &mut self,
        _car: ActorId,
        _owner: Option<ActorId>,
        _seat: i32,
        _param: f32,
    ) {
    }
    fn actor_car_steer(&self, car: ActorId) -> f32 {
        self.actors.get(&car).map_or(0.0, |a| a.steer)
    }
    fn actor_car_steer_max(&self, car: ActorId) -> f32 {
        self.actors.get(&car).map_or(1.0, |a| a.steer_max)
    }
    fn actor_car_size_y(&self, car: ActorId, _flag: bool) -> f32 {
        self.actors.get(&car).map_or(0.0, |a| a.size_y)
    }
    fn actor_car_pivot_y(&self, car: ActorId, _flag: bool) -> f32 {
        self.actors.get(&car).map_or(0.0, |a| a.pivot_y)
    }
    fn actor_car_external_impulse(
        &mut self,
        car: ActorId,
        impulse: Vec3,
        pos: Vec3,
        _mode: i32,
        _scale: Vec3,
    ) {
        if let Some(a) = self.actors.get_mut(&car) {
            a.external_impulses.push((impulse, pos));
        }
    }
    fn actor_human_colls(&self, actor: ActorId) -> Vec<CollId> {
        self.actors
            .get(&actor)
            .map_or_else(Vec::new, |a| a.human_colls.clone())
    }
    fn actor_can_hit_filter_human(&self, _shooter: ActorId, _target: ActorId) -> bool {
        self.can_hit_human
    }
    fn actor_test_shot_collision(
        &mut self,
        actor: ActorId,
        _old_pos: Vec3,
        _delta: Vec3,
        _dist_sq: f32,
    ) -> i32 {
        self.actors.get(&actor).map_or(0, |a| a.shot_bone)
    }
    fn actor_hit(
        &mut self,
        actor: ActorId,
        _hit_type: u32,
        _dir: Vec3,
        _pos: Vec3,
        _normal: Vec3,
        power: f32,
        _attacker: Option<ActorId>,
        _bone: i32,
        _frame: Option<FrameId>,
    ) -> bool {
        if let Some(a) = self.actors.get_mut(&actor) {
            a.hit_count += 1;
            a.last_hit_power = power;
            a.hit_accept
        } else {
            false
        }
    }
    fn actor_get_material_id(&self, actor: ActorId, _frame: FrameId) -> i32 {
        self.actors.get(&actor).map_or(-1, |a| a.material_id)
    }
    fn actor_get_phthing_material(&self, actor: ActorId) -> i32 {
        self.actors.get(&actor).map_or(-1, |a| a.phthing_material)
    }
    fn actor_invalidate_actor_reg(&mut self, holder: ActorId, target: ActorId) {
        if let Some(a) = self.actors.get_mut(&holder) {
            a.invalidated_regs.push(target);
        }
    }
    fn actor_invalidate_actor(&mut self, holder: ActorId, target: ActorId) {
        if let Some(a) = self.actors.get_mut(&holder) {
            a.invalidated_actors.push(target);
        }
    }
    fn actor_set_move_coll(&mut self, actor: ActorId, coll: Option<CollId>) {
        if let Some(a) = self.actors.get_mut(&actor) {
            a.move_coll = coll;
        }
    }
    fn actor_as_program(&self, actor: ActorId) -> Option<ProgramId> {
        self.actors.get(&actor).and_then(|a| a.program)
    }
    fn actor_force_death(&mut self, actor: ActorId) {
        if let Some(a) = self.actors.get_mut(&actor) {
            a.dead = true;
        }
    }
    fn create_grenade_actor(&mut self, frame: FrameId) -> Option<ActorId> {
        let id = ActorId(self.next_actor_id);
        self.next_actor_id += 1;
        self.add_actor(
            id,
            ActorRecord {
                actor_type: ACTOR_GRENADE,
                state: ACTSTATE_ACTIVE,
                frame: Some(frame),
                ..ActorRecord::default()
            },
        );
        Some(id)
    }
    fn configure_grenade_actor(&mut self, spawn: &GrenadeSpawn) {
        self.created_grenades.push(*spawn);
    }
    fn unload_actor(&mut self, _actor: ActorId) -> bool {
        self.unload_actor_ok
    }
    fn del_actor(&mut self, actor: ActorId) -> bool {
        if !self.del_actor_ok {
            return false;
        }
        self.mission_actor_order.retain(|&a| a != actor);
        self.global_actor_order.retain(|&a| a != actor);
        true
    }
    fn frm_act_buff_store_active_actor(&mut self, _actor: ActorId) -> bool {
        self.store_active_actor_ok
    }
    fn frm_act_buff_remove_active_actor(&mut self, _actor: ActorId) {}
    fn del_not_me_actors(&mut self) {}
    fn is_car_in_garage(&self, car: ActorId) -> bool {
        self.garage_cars.contains(&car)
    }
    fn garage_game_done(&mut self, _cars: &[ActorId]) {}

    fn material_info(&self, mat: u8) -> MaterialInfo {
        self.materials
            .get(mat as usize)
            .copied()
            .unwrap_or_default()
    }
    fn num_materials(&self) -> usize {
        self.materials.len()
    }
    fn collision_dyn_insert(&mut self, coll: &DynamicCollObject) {
        self.dyn_colls.insert(coll.id, *coll);
    }
    fn collision_dyn_erase(&mut self, coll_id: CollId) {
        self.dyn_colls.remove(&coll_id);
    }
    fn collision_dyn_set_excluded(&mut self, excluded: &[CollId]) {
        self.excluded_colls = excluded.to_vec();
    }
    fn collision_dyn_clear_excluded(&mut self) {
        self.excluded_colls.clear();
    }
    fn collision_test_line_h_dynamic(
        &mut self,
        _old_pos: Vec3,
        _delta: Vec3,
        _flags: u32,
    ) -> Option<DynamicLineHit> {
        self.dynamic_hits
            .iter()
            .find(|h| !self.excluded_colls.contains(&h.coll_id))
            .copied()
    }
    fn collision_test_line_h_static(
        &mut self,
        _pos: Vec3,
        _dir: Vec3,
        _flags: u32,
    ) -> Option<StaticLineHit> {
        None
    }
    fn collision_test_line_v(
        &mut self,
        _from: Vec3,
        _dir: Vec3,
        _flags1: u32,
        _flags2: u32,
    ) -> Option<StaticLineHit> {
        if self.static_v_hits.is_empty() {
            None
        } else {
            self.static_v_hits.remove(0)
        }
    }
    fn collision_test_col_hierarchy(
        &mut self,
        _old_pos: Vec3,
        _delta: Vec3,
        _root: Option<FrameId>,
    ) -> Option<HierarchyLineHit> {
        if self.hierarchy_hits.is_empty() {
            None
        } else {
            self.hierarchy_hits.remove(0)
        }
    }
    fn collision_disable_static(&mut self, coll_id: CollId) {
        self.disabled_static_colls.insert(coll_id);
    }
    fn collision_dyn_optimize_tick(&mut self) {}
    fn collision_game_done(&mut self) {
        self.dyn_colls.clear();
    }
    fn del_frame_for_possible_coll(&mut self, frame: FrameId) {
        self.possible_coll_removed.push(frame);
    }

    fn anim_cache_create(&mut self, name: &str) -> Option<AnimSetId> {
        self.anim_cache.get(name).copied()
    }
    fn anim_set_release(&mut self, _set: AnimSetId) {}
    fn model_set_animation(
        &mut self,
        model: FrameId,
        set: AnimSetId,
        slot: u32,
        _blend: f32,
        _flags: u32,
    ) {
        if let Some(f) = self.frames.get_mut(&model) {
            f.anim_slot = Some((set, slot));
        }
    }
    fn model_stop_animation(&mut self, model: FrameId, _slot: u32) {
        if let Some(f) = self.frames.get_mut(&model) {
            f.anim_slot = None;
        }
    }
    fn model_set_anim_time(&mut self, model: FrameId, _slot: u32, time: i32) {
        if let Some(f) = self.frames.get_mut(&model) {
            f.anim_time = time;
        }
    }
    fn model_tick(&mut self, _model: FrameId, _dt: u32) {}
    fn human_hide_legs(&mut self, model: FrameId, hide: bool) {
        if let Some(f) = self.frames.get_mut(&model) {
            f.legs_hidden = hide;
        }
    }
    fn clear_no_base_tracks(&mut self) {}
    fn clear_game_anim_models(&mut self) {}

    fn create_particle(
        &mut self,
        particle_id: i32,
        pos: Vec3,
        normal: Vec3,
        _flags: u32,
        _frame: Option<FrameId>,
    ) {
        self.particles_created.push((particle_id, pos, normal));
    }
    fn is_particle_alive(&self, particle_id: i32) -> bool {
        self.alive_particles.contains(&particle_id)
    }
    fn destroy_particle(&mut self, particle_id: i32) {
        self.alive_particles.remove(&particle_id);
    }
    fn pause_particle(&mut self, particle_id: i32, emitting: bool) {
        self.paused_particles.insert(particle_id, emitting);
    }
    fn break_glass(&mut self, frame: FrameId, _dir: Vec3, sound: &str, _flag: bool) {
        self.broken_glass.push((frame, sound.to_string()));
    }
    fn create_crash_model(&mut self, frame: FrameId, _pos: Vec3, _dir: Vec3, power: f32) {
        self.crash_models.push((frame, power));
    }
    fn destroy_control_signal(
        &mut self,
        coll_id: CollId,
        _hit_pos: Vec3,
        _from: Vec3,
        _dir: Vec3,
        _shooter: Option<ActorId>,
    ) {
        self.destroyed_signals.push(coll_id);
    }
    fn crash_obj_count(&self) -> usize {
        self.crash_objects
    }
    fn destroy_outermost_crash_object(&mut self) {
        self.outermost_crash_destroyed += 1;
        self.crash_objects = self.crash_objects.saturating_sub(1);
    }

    fn traffic_car_cleanup(&mut self, _car: ActorId) {}
    fn traffic_free_dyn_coll_elements(&mut self) {}
    fn traffic_clear_elements(&mut self) {}
    fn traffic_tick_elements(&mut self, _dt: u32) {}
    fn traffic_new_panic(&mut self, pos: Vec3) {
        self.panic_positions.push(pos);
    }
    fn traffic_set_active_generator(&mut self, _cam_pos: Vec3) {}
    fn inter_city_game_done(&mut self) {}
    fn global_program_run(&mut self, name: &str) {
        self.global_programs_run.push(name.to_string());
    }
    fn global_program_game_done(&mut self) {}
    fn program_done(&mut self, prog: ProgramId) {
        self.done_programs.push(prog);
    }
    fn program_bind_actor(&mut self, prog: ProgramId, reg: i32, actor: ActorId) {
        self.bound_actors.push((prog, reg, actor));
    }
    fn mission_restore_settings(&mut self) {}
    fn clear_sectors_for_sounds(&mut self) {}
    fn racing_exists(&self) -> bool {
        self.racing_present
    }
    fn racing_is_mission_race(&self) -> bool {
        self.racing_mission_race
    }
    fn racing_game_done(&mut self) {}
    fn racing_destroy(&mut self) {
        self.racing_present = false;
    }
    fn racing_tick(&mut self, _dt: u32) {
        self.racing_tick_count += 1;
    }
    fn racing_mission6_execute_loop(&mut self) -> u32 {
        self.racing_m6_result
    }
    fn effects_mission_done(&mut self) {}
    fn effects_client_tick(&mut self, _dt: u32) {}
    fn ff_game_done(&mut self) {}
    fn ff_tick(&mut self, _dt: u32) {}
    fn blood_game_done(&mut self) {}
    fn blood_tick(&mut self, _dt: u32) {}
    fn glass_done(&mut self) {}
    fn glass_tick(&mut self, _dt: u32) {}
    fn debris_done(&mut self) {}
    fn debris_tick(&mut self, _dt: u32) {}
    fn rmorf_done(&mut self) {}
    fn rmorf_tick(&mut self, _dt: u32) {}
    fn sledovacka_done(&mut self) {}
    fn sledovacka_tick(&mut self, _dt: u32) {}
    fn sledovacka_remove_car(&mut self, car: ActorId) {
        self.sledovacka_removed_cars.push(car);
    }
    fn shvestky_done(&mut self) {}
    fn shvestky_tick(&mut self, _dt: u32) {}
    fn compass_deactivate(&mut self) {}
    fn dabing_done(&mut self) {}
    fn dabing_tick(&mut self, _dt: u32) {}
    fn dabing_invalidate(&mut self, actor: ActorId) {
        self.dabing_invalidated.push(actor);
    }
    fn ai_game_done(&mut self) {}
    fn ai_tick(&mut self, _dt: u32) {}
    fn ai_invalidate_actor(&mut self, actor: ActorId) {
        self.ai_invalidated.push(actor);
    }
    fn tick_car_sound_manager(&mut self) {
        self.car_sound_ticks += 1;
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn type_word(game: &mut GameMissionCore, world: &mut DefaultMissionWorld, word: &str) -> bool {
        let mut last = false;
        for b in word.bytes() {
            last = game.cheat_key(world, b);
        }
        last
    }

    #[test]
    fn test_accessors_active_actors_and_telephones() {
        let mut game = GameMissionCore::new();
        game.active_actors.push(ActorId(10));
        game.active_actors.push(ActorId(20));
        game.telephones.push(Telephone {
            frame: Some(FrameId(5)),
            cache_model_index: None,
            phone_box: true,
        });
        assert_eq!(game.get_active_actors(), &[ActorId(10), ActorId(20)]);
        assert_eq!(game.get_telephones().len(), 1);
        assert!(game.get_telephones()[0].phone_box);
    }

    #[test]
    fn test_cheat_keys_all_words_and_edge_cases() {
        let mut game = GameMissionCore::new();
        let mut world = DefaultMissionWorld::new();
        world.base_cache_open = true;
        let cam = FrameId(1);
        world.active_camera = Some(cam);
        world.add_frame(cam, FrameRecord::default());

        let player = ActorId(1);
        let car = ActorId(2);
        let car_frm = FrameId(2);
        let bridge = ActorId(3);
        world.add_frame(
            car_frm,
            FrameRecord {
                actor: Some(car),
                ..FrameRecord::default()
            },
        );
        world.add_actor(
            player,
            ActorRecord {
                actor_type: ACTOR_PLAYER,
                car: Some(car),
                properties: [20.0; 16],
                max_properties: [100.0; 16],
                ..ActorRecord::default()
            },
        );
        world.add_actor(
            car,
            ActorRecord {
                actor_type: ACTOR_CAR,
                frame: Some(car_frm),
                ..ActorRecord::default()
            },
        );
        world.add_actor(
            bridge,
            ActorRecord {
                actor_type: ACTOR_BRIDGE,
                ..ActorRecord::default()
            },
        );
        game.player = Some(player);
        game.active_actors.push(bridge);

        // First letter of BOXER returns false, second letter returns true
        assert!(!game.cheat_key(&mut world, b'b'));
        assert!(game.cheat_key(&mut world, b'o'));
        // Mismatch clears buffer
        assert!(!game.cheat_key(&mut world, b'z'));
        assert!(game.cheat_keys.is_empty());

        // BOXER toggles GAMEF_BOXER and player boxer state
        assert!(type_word(&mut game, &mut world, "boxer"));
        assert_ne!(game.cheats & GAMEF_BOXER, 0);
        assert!(world.actors[&player].boxer);
        assert!(type_word(&mut game, &mut world, "BOXER"));
        assert_eq!(game.cheats & GAMEF_BOXER, 0);
        assert!(!world.actors[&player].boxer);

        // PARNIK toggles titanic on active bridges
        assert!(type_word(&mut game, &mut world, "parnik"));
        assert!(world.actors[&bridge].titanic);

        // JIZDA removes roof on player's car
        assert!(type_word(&mut game, &mut world, "jizda"));
        assert!(world.actors[&car].roof_removed);

        // KREFJEZIVOT heals player once then disables heal_cheat
        assert!(type_word(&mut game, &mut world, "krefjezivot"));
        assert_eq!(
            world.actors[&player].properties[HUMAN_PROPERTY_ENERGY],
            100.0
        );
        assert_eq!(world.last_lives, 100);
        assert!(!game.heal_cheat);
        world.actors.get_mut(&player).unwrap().properties[HUMAN_PROPERTY_ENERGY] = 15.0;
        assert!(type_word(&mut game, &mut world, "krefjezivot"));
        assert_eq!(
            world.actors[&player].properties[HUMAN_PROPERTY_ENERGY],
            15.0
        );

        // MUNICAK & CORNUFSE toggle flags
        assert!(type_word(&mut game, &mut world, "municak"));
        assert_ne!(game.cheats & GAMEF_INFINITE_AMMO, 0);
        assert!(type_word(&mut game, &mut world, "cornufse"));
        assert_ne!(game.cheats & GAMEF_STEAL_ALL, 0);

        // CUMDAL adjusts camera far range to 600 and back
        assert!(type_word(&mut game, &mut world, "cumdal"));
        assert_ne!(game.cheats & GAMEF_FAR_BLOCKS, 0);
        assert_eq!(world.camera_far, 600.0);
        assert!(type_word(&mut game, &mut world, "cumdal"));
        assert_eq!(game.cheats & GAMEF_FAR_BLOCKS, 0);
        assert_eq!(world.camera_far, 250.0);

        // POLIFUCK / ROZMAZ are recognized no-op cases returning true
        assert!(type_word(&mut game, &mut world, "polifuck"));
        assert!(type_word(&mut game, &mut world, "rozmaz"));
    }

    #[test]
    fn test_intern_temp_act_del_and_removed_guard() {
        let mut game = GameMissionCore::new();
        let a1 = ActorId(1);
        let a2 = ActorId(2);
        game.temporary_actors = vec![a1, a2];
        game.active_actors = vec![a1, a2];
        game.inactive_actors = vec![a1];
        game.removed_actors = vec![a2];

        // a2 is in removed_actors -> must not be removed
        game.intern_temp_act_del(a2);
        assert_eq!(game.temporary_actors.len(), 2);
        assert_eq!(game.active_actors.len(), 2);

        // a1 is not in removed_actors -> removed from all three lists
        game.intern_temp_act_del(a1);
        assert_eq!(game.temporary_actors, vec![a2]);
        assert_eq!(game.active_actors, vec![a2]);
        assert!(game.inactive_actors.is_empty());
    }

    #[test]
    fn test_done_restores_state_and_cleans_up() {
        let mut game = GameMissionCore::new();
        let mut world = DefaultMissionWorld::new();
        assert!(!game.done(&mut world));

        let cam = FrameId(10);
        let primary = FrameId(11);
        let hidden = FrameId(12);
        let created = FrameId(13);
        let restored = FrameId(14);
        let light = FrameId(15);
        let box_frm = FrameId(16);
        let sem_red = FrameId(17);

        world.primary_sector = Some(primary);
        world.active_camera = Some(cam);
        world.cutscene_playing = true;
        world.camera_mode = CAMERA_CP_SNIPER;
        world.camera_sniper = true;

        for fid in [cam, primary, created, restored, light, box_frm] {
            world.add_frame(fid, FrameRecord::default());
        }
        world.add_frame(
            hidden,
            FrameRecord {
                on: false,
                ..FrameRecord::default()
            },
        );
        world.add_frame(
            sem_red,
            FrameRecord {
                on: false,
                ..FrameRecord::default()
            },
        );

        let garage_car = ActorId(50);
        let carried_car = ActorId(51);
        let temp_car = ActorId(52);
        world.garage_cars.insert(garage_car);
        world.add_actor(
            garage_car,
            ActorRecord {
                actor_type: ACTOR_CAR,
                ..ActorRecord::default()
            },
        );
        world.add_actor(
            carried_car,
            ActorRecord {
                actor_type: ACTOR_CAR,
                own_frame: true,
                ..ActorRecord::default()
            },
        );
        world.add_actor(
            temp_car,
            ActorRecord {
                actor_type: ACTOR_CAR,
                temporary_car: true,
                ..ActorRecord::default()
            },
        );

        game.initialized = true;
        game.weather_on = true;
        game.weather_count = 42;
        game.hidden_frames.push(hidden);
        game.created_frames.push(created);
        game.light_cache.push(light);
        game.carried_actors = vec![garage_car, carried_car];
        game.semaphores.push(Semaphore {
            model: None,
            red: Some(sem_red),
            orange: None,
            green: None,
            axis: SemaphoreAxis::X,
        });
        game.frame_placements.push(FramePlacement {
            frame: restored,
            pos: Vec3::new(1.0, 2.0, 3.0),
            rot: Quat::IDENTITY,
            scale: Vec3::new(2.0, 2.0, 2.0),
            parent: Some(primary),
            on: false,
        });
        game.box_placement_add(&mut world, box_frm, 7);

        assert!(game.done(&mut world));
        assert!(!game.initialized);
        assert!(game.game_done);
        assert!(!world.cutscene_playing);
        assert!(!world.camera_sniper);
        assert!(world.frames[&hidden].on);
        assert!(world.frames[&created].released);
        assert!(world.frames[&sem_red].on);
        assert_eq!(world.frames[&restored].pos, Vec3::new(1.0, 2.0, 3.0));
        assert!(!world.frames[&restored].on);
        assert_eq!(world.weather_params.get(&WS_PARAM_ON), Some(&1));
        assert_eq!(world.weather_params.get(&WS_PARAM_COUNT), Some(&42));
        assert!(game.boxes.is_empty());
        assert!(!world.actors[&carried_car].own_frame);
        assert!(!world.mission_actor_order.contains(&temp_car));
        assert_eq!(
            world.global_programs_run,
            vec!["GameDoneStart".to_string(), "GameDoneEnd".to_string()]
        );
    }

    #[test]
    fn test_tick_lifecycle_timers_weather_fades_and_race6() {
        let mut game = GameMissionCore::new();
        let mut world = DefaultMissionWorld::new();
        let cam = FrameId(1);
        let player = ActorId(2);
        let player_frm = FrameId(3);
        let proj_frm = FrameId(4);
        let sem_red = FrameId(5);
        let sem_green = FrameId(6);

        world.active_camera = Some(cam);
        world.add_frame(cam, FrameRecord::default());
        world.add_frame(
            player_frm,
            FrameRecord {
                world_pos: Vec3::new(10.0, 0.0, 0.0),
                ..FrameRecord::default()
            },
        );
        world.add_frame(
            proj_frm,
            FrameRecord {
                scale: Vec3::new(0.1, 0.1, 1.0),
                ..FrameRecord::default()
            },
        );
        world.add_frame(sem_red, FrameRecord::default());
        world.add_frame(sem_green, FrameRecord::default());
        world.add_actor(
            player,
            ActorRecord {
                actor_type: ACTOR_PLAYER,
                frame: Some(player_frm),
                tilt: 0.8,
                recoil: 2.0,
                ..ActorRecord::default()
            },
        );
        world.crash_objects = 25;
        world.racing_m6_result = 7;

        game.initialized = true;
        game.player = Some(player);
        game.active_actors.push(player);
        game.weather_buffer = 500;
        game.car_sounds = 1;
        game.car_sounds_time = 10;
        game.race6_state = RACE6_STATE_STARTED;
        game.semaphores.push(Semaphore {
            model: None,
            red: Some(sem_red),
            orange: None,
            green: Some(sem_green),
            axis: SemaphoreAxis::X,
        });
        game.semaphore_timer.period = 100;
        game.track_projectors[0].frame = Some(proj_frm);
        game.track_projectors[0].in_collision = true;
        game.track_projectors[0].growing = true;
        game.track_projectors[0].scale = 0.1;
        game.growing_projectors = 1;

        // Add an IShow fade and delayed sound
        game.i_shows.push(IShowEntry {
            id: 42,
            flags: 0,
            name: Some("test.ogg".to_string()),
            volume: 1.0,
            open: true,
        });
        game.i_show_fades.push(IShowFade {
            id: 42,
            from: 1.0,
            to: 0.0,
            time: 0,
            length: 50,
        });
        let ds_snd = SoundId(77);
        game.delayed_sounds[0] = DelayedSound {
            sound: Some(ds_snd),
            time: 50,
        };

        // Tick 100 ms
        game.tick(&mut world, 100);
        assert_eq!(game.game_time, 100);
        assert_eq!(game.game_frames, 1);
        assert!((game.player_speed - 100.0).abs() < 1e-3);
        assert_eq!(world.weather_reset_count, 1);
        assert_eq!(world.weather_params.get(&WS_PARAM_COUNT), Some(&500));
        assert_eq!(game.weather_buffer, 0);
        assert_eq!(world.outermost_crash_destroyed, 1);
        assert_eq!(world.actors[&player].tick_count, 1);
        assert!((world.camera_tilt - 0.6).abs() < 1e-5);
        assert_eq!(world.car_sound_ticks, 1);
        assert!(world.i_show_stopped.contains(&42));
        assert!(game.i_show_fades.is_empty());
        assert!(world.sounds[&ds_snd].on);
        assert_eq!(game.race6_state, RACE6_STATE_END);
        assert_eq!(game.race6_result, Some(7.0));

        // Second tick disables weather buffer (0 -> -1) and advances semaphore
        game.tick(&mut world, 50);
        assert_eq!(world.weather_params.get(&WS_PARAM_ON), Some(&0));
        assert_eq!(game.weather_buffer, -1);
        assert_eq!(game.semaphore_phase_x, 1);

        // Failure menu flow when game_failed & dark
        game.game_failed = true;
        world.fade_ready = true;
        world.fade_dark = true;
        world.game_failed_menu_result = GAMEFAILED_RESULT_RETRY;
        game.tick(&mut world, 16);
        assert_eq!(game.mission_end, MISSION_END_RETRY);
        assert_eq!(
            world.game_failed_menu_calls,
            vec![GAMEFAILED_REASON_MISSION]
        );
    }

    #[test]
    fn test_double_kiss_mount_acquire_fire_and_detach() {
        let mut game = GameMissionCore::new();
        let mut world = DefaultMissionWorld::new();
        let kf = FrameId(10);
        let gun0 = FrameId(11);
        let gun1 = FrameId(12);
        let car_frm = FrameId(13);
        let enemy_frm = FrameId(14);
        let player = ActorId(1);
        let car = ActorId(2);
        let enemy = ActorId(3);

        world.add_frame(kf, FrameRecord::default());
        world.add_frame(gun0, FrameRecord::default());
        world.add_frame(gun1, FrameRecord::default());
        world.add_frame(car_frm, FrameRecord::default());
        world.add_frame(
            enemy_frm,
            FrameRecord {
                world_pos: Vec3::new(0.0, 0.0, 20.0),
                ..FrameRecord::default()
            },
        );
        world.add_actor(
            player,
            ActorRecord {
                actor_type: ACTOR_PLAYER,
                car: Some(car),
                ..ActorRecord::default()
            },
        );
        world.add_actor(
            car,
            ActorRecord {
                actor_type: ACTOR_CAR,
                frame: Some(car_frm),
                size_y: 2.0,
                pivot_y: 0.4,
                ..ActorRecord::default()
            },
        );
        world.add_actor(
            enemy,
            ActorRecord {
                actor_type: ACTOR_ENTITY,
                state: ACTSTATE_ACTIVE,
                frame: Some(enemy_frm),
                ..ActorRecord::default()
            },
        );

        game.cheats = GAMEF_DOUBLEKISS;
        game.player = Some(player);
        game.kiss_frame = Some(kf);
        game.kiss_guns = [Some(gun0), Some(gun1)];

        // 1st call mounts turret onto car roof
        game.double_kiss(&mut world, 16);
        assert_eq!(game.kiss_car, Some(car));
        assert!((world.frames[&kf].pos.y - 1.6).abs() < 1e-5);

        // 2nd call acquires enemy
        game.double_kiss(&mut world, 25);
        assert_eq!(game.kiss_target, Some(enemy));

        // 3rd call aims, fires 2 shots, applies recoil impulse
        game.double_kiss(&mut world, 25);
        assert_eq!(game.shoots.len(), 2);
        assert!(!world.actors[&car].external_impulses.is_empty());

        // Disabling cheat detaches turret
        game.cheats = 0;
        game.double_kiss(&mut world, 16);
        assert!(game.kiss_car.is_none());
        assert!(world.frames[&kf].parent.is_none());
    }

    #[test]
    fn test_tick_shoot_damage_falloff_passthrough_and_glass() {
        let mut game = GameMissionCore::new();
        let mut world = DefaultMissionWorld::new();
        let shooter = ActorId(1);
        let target = ActorId(2);
        let glass_frm = FrameId(99);

        world.add_actor(
            shooter,
            ActorRecord {
                actor_type: ACTOR_PLAYER,
                ..ActorRecord::default()
            },
        );
        world.add_actor(
            target,
            ActorRecord {
                actor_type: ACTOR_ENTITY,
                shot_bone: 2,
                hit_accept: true,
                ..ActorRecord::default()
            },
        );
        world.dynamic_hits.push(DynamicLineHit {
            coll_id: CollId(500),
            owner: Some(target),
            frame: None,
            hit_pos: Vec3::new(0.0, 0.0, 5.0),
            hit_normal: Vec3::new(0.0, 0.0, -1.0),
        });
        let s0 = SoundId(1);
        game.shoot_sounds[0] = Some(s0);

        game.shoots.push(Shoot {
            pos: Vec3::ZERO,
            dir: Vec3::new(0.0, 0.0, 30.0),
            range: 30.0,
            curr_pos: Vec3::ZERO,
            power: 100.0,
            actor: Some(shooter),
            frame: None,
            coll_id: None,
            coll_flags: 0,
            coll_frame: None,
            hit_pos: Vec3::ZERO,
            hit_normal: Vec3::ZERO,
            hit: false,
            sound: -1,
            material: 0,
        });

        game.tick_shoot(&mut world, 50); // step = 15.0 (half range -> falloff applies)
        assert!(game.shoots.is_empty());
        assert_eq!(world.actors[&target].hit_count, 1);
        assert!(
            world.actors[&target].last_hit_power > 0.0
                && world.actors[&target].last_hit_power < 100.0
        );
        assert_eq!(world.sounds[&s0].table_id, Some(SHOTSOUND_BODY));

        // Static glass break at end of range
        world.dynamic_hits.clear();
        game.shoots.push(Shoot {
            pos: Vec3::ZERO,
            dir: Vec3::new(0.0, 0.0, 5.0),
            range: 5.0,
            curr_pos: Vec3::ZERO,
            power: 50.0,
            actor: Some(shooter),
            frame: Some(glass_frm),
            coll_id: Some(CollId(777)),
            coll_flags: COLLHF_DYNAMIC,
            coll_frame: Some(glass_frm),
            hit_pos: Vec3::new(0.0, 0.0, 5.0),
            hit_normal: Vec3::new(0.0, 0.0, -1.0),
            hit: true,
            sound: -1,
            material: MAT_GLASS,
        });
        game.tick_shoot(&mut world, 100);
        assert!(game.shoots.is_empty());
        assert!(world.disabled_static_colls.contains(&CollId(777)));
        assert_eq!(
            world.broken_glass,
            vec![(glass_frm, GLASS_BREAK_SOUND.to_string())]
        );
    }

    #[test]
    fn test_smoke_trail_small_fires_fire_cartridge_grenade_and_play_3d_sound() {
        let mut game = GameMissionCore::new();
        let mut world = DefaultMissionWorld::new();

        // Setup track projector & texture for fire's grenade scorch track
        let proj_frm = FrameId(10);
        world.add_frame(proj_frm, FrameRecord::default());
        game.track_projectors[0].frame = Some(proj_frm);
        game.track_textures[1] = Some(TextureId(1));

        // Smoke trail
        let st_act = ActorId(100);
        let st_frm = FrameId(100);
        world.add_frame(
            st_frm,
            FrameRecord {
                on: false,
                ..FrameRecord::default()
            },
        );
        world.add_actor(
            st_act,
            ActorRecord {
                actor_type: ACTOR_SMOKE_TRAIL,
                ..ActorRecord::default()
            },
        );
        game.smoke_trails[0] = Some(SmokeTrailSlot {
            actor: st_act,
            frame: st_frm,
            ref_count: 1,
            frame_ref_count: 1,
        });
        assert_eq!(
            game.new_smoke_trail(&mut world, Vec3::new(1.0, 2.0, 3.0), 10.0, 15.0),
            Some(st_act)
        );
        assert!(world.frames[&st_frm].on);
        assert_eq!(game.num_smoke_trails, 1);

        // Small fires (first miss, second downward hit)
        world.static_v_hits.push(None);
        world.static_v_hits.push(Some(StaticLineHit {
            coll_id: CollId(1),
            owner: None,
            frame: None,
            flags: 0,
            material: 0,
            hit_pos: Vec3::new(1.0, 0.0, 1.0),
            hit_normal: Vec3::new(0.0, 1.0, 0.0),
        }));
        assert_eq!(
            game.new_small_fires(&mut world, Vec3::new(0.0, 2.0, 0.0), 1),
            1
        );
        assert_eq!(world.particles_created.len(), 1);
        assert_eq!(world.particles_created[0].0, PARTICLE_SMALL_FIRE);

        // NewFire + Play3DSound
        game.shoot_lights[0].light = Some(LightId(1));
        game.new_fire(
            &mut world,
            Vec3::new(5.0, 0.0, 5.0),
            None,
            3000,
            3.0,
            25.0,
            true,
        );
        assert_eq!(game.fires.len(), 1);
        assert_eq!(game.sound_play.len(), 1);
        assert_eq!(world.panic_positions.len(), 1);

        let manual_snd = SoundId(555);
        let snd_num = game.play_3d_sound(&mut world, manual_snd);
        assert_eq!(snd_num, 1);
        assert!(world.sounds[&manual_snd].on);

        // NewCartidge (regular + shotgun shell)
        let gun_frm = FrameId(200);
        world.add_frame(
            gun_frm,
            FrameRecord {
                world_pos: Vec3::new(2.0, 1.5, 3.0),
                world_dir: Vec3::new(1.0, 0.0, 0.0),
                ..FrameRecord::default()
            },
        );
        let c_act = ActorId(201);
        let s_act = ActorId(202);
        world.add_actor(
            c_act,
            ActorRecord {
                actor_type: ACTOR_CARTRIDGE,
                ..ActorRecord::default()
            },
        );
        world.add_actor(
            s_act,
            ActorRecord {
                actor_type: ACTOR_CARTRIDGE,
                ..ActorRecord::default()
            },
        );
        game.cartridges[0] = Some(CartridgeSlot {
            actor: c_act,
            frame: FrameId(201),
            ref_count: 1,
            shotgun_shell: false,
        });
        game.shotgun_shells[0] = Some(CartridgeSlot {
            actor: s_act,
            frame: FrameId(202),
            ref_count: 1,
            shotgun_shell: true,
        });
        assert_eq!(
            game.new_cartidge(&mut world, gun_frm, Vec3::new(0.0, 1.0, 0.0), false, false),
            Some(c_act)
        );
        assert_eq!(
            game.new_cartidge(&mut world, gun_frm, Vec3::new(0.0, -1.0, 0.0), true, true),
            Some(s_act)
        );
        assert_eq!(game.num_cartridges, 1);
        assert_eq!(game.num_shotgun_shells, 1);

        // NewGrenade (grenade, molotov, invalid type)
        let g = game
            .new_grenade(
                &mut world,
                NEWGRENADE_GRENADE,
                Vec3::new(0.0, 1.0, 0.0),
                Vec3::new(0.0, 5.0, 10.0),
                true,
                None,
            )
            .expect("grenade spawned");
        assert!(g.timer && g.explode && g.fuse_time == 5000);
        let m = game
            .new_grenade(
                &mut world,
                NEWGRENADE_MOLOTOV,
                Vec3::new(0.0, 1.0, 0.0),
                Vec3::new(0.0, 5.0, 10.0),
                true,
                None,
            )
            .expect("molotov spawned");
        assert!(m.impact && m.fire_enabled && (m.fire_range - 2.5).abs() < 1e-5);
        assert!(game
            .new_grenade(&mut world, 99, Vec3::ZERO, Vec3::ZERO, false, None)
            .is_none());
    }

    #[test]
    fn test_clear_diff_data_invalidate_actor_and_add_driver_man() {
        let mut game = GameMissionCore::new();
        let mut world = DefaultMissionWorld::new();

        let prog = ProgramId(1);
        let diff_act = ActorId(10);
        let diff_frm = FrameId(10);
        let child_frm = FrameId(11);
        let light_frm = FrameId(12);
        let other_entity = ActorId(20);
        let player = ActorId(21);

        world.add_frame(
            diff_frm,
            FrameRecord {
                children: vec![child_frm],
                actor: Some(diff_act),
                ..FrameRecord::default()
            },
        );
        world.add_frame(child_frm, FrameRecord::default());
        world.add_frame(
            light_frm,
            FrameRecord {
                frame_type: FRAME_LIGHT,
                ..FrameRecord::default()
            },
        );
        world.add_actor(
            diff_act,
            ActorRecord {
                actor_type: ACTOR_ENTITY,
                frame: Some(diff_frm),
                program: Some(prog),
                ..ActorRecord::default()
            },
        );
        world.add_actor(
            other_entity,
            ActorRecord {
                actor_type: ACTOR_ENTITY,
                killer: Some(diff_act),
                car: Some(diff_act),
                ..ActorRecord::default()
            },
        );
        world.add_actor(
            player,
            ActorRecord {
                actor_type: ACTOR_PLAYER,
                ..ActorRecord::default()
            },
        );

        game.player = Some(player);
        game.timeout_program = Some(prog);
        game.taxi_passenger = Some(diff_act);
        game.active_actors.push(diff_act);
        game.diff_actors.push(diff_act);
        game.diff_frames.push(diff_frm);
        game.diff_frames.push(light_frm);
        game.diff_programs.push(prog);
        game.frame_placements.push(FramePlacement {
            frame: child_frm,
            pos: Vec3::ZERO,
            rot: Quat::IDENTITY,
            scale: Vec3::ONE,
            parent: Some(diff_frm),
            on: true,
        });

        game.clear_diff_data(&mut world);
        assert!(game.diff_actors.is_empty());
        assert!(game.diff_frames.is_empty());
        assert!(game.diff_programs.is_empty());
        assert!(game.timeout_program.is_none());
        assert!(game.taxi_passenger.is_none());
        assert!(game.frame_placements.is_empty());
        assert!(world.actors[&other_entity].killer.is_none());
        assert!(world.actors[&other_entity].car.is_none());
        assert_eq!(world.sectors_light_deleted, vec![light_frm]);
        assert_eq!(world.done_programs, vec![prog]);

        // AddDriverMan
        let drv_model = FrameId(300);
        let car = ActorId(301);
        world.add_frame(drv_model, FrameRecord::default());
        world
            .anim_cache
            .insert(CAR_WHEEL_ANIM.to_string(), AnimSetId(1));
        world
            .anim_cache
            .insert(FORMULA_WHEEL_ANIM.to_string(), AnimSetId(2));
        assert!(game.add_driver_man(&mut world, drv_model, car, 3, false));
        // Duplicate model rejected
        assert!(!game.add_driver_man(&mut world, drv_model, car, 3, true));
        assert!(world.frames[&drv_model].legs_hidden);
        assert_eq!(world.frames[&drv_model].anim_slot, Some((AnimSetId(1), 3)));
    }

    #[test]
    fn test_track_effects_angle_dir_and_grenade() {
        let mut game = GameMissionCore::new();
        let mut world = DefaultMissionWorld::new();
        let p0 = FrameId(10);
        let p1 = FrameId(11);
        let p2 = FrameId(12);
        for fid in [p0, p1, p2] {
            world.add_frame(fid, FrameRecord::default());
        }
        game.track_projectors[0].frame = Some(p0);
        game.track_projectors[1].frame = Some(p1);
        game.track_projectors[2].frame = Some(p2);
        game.track_textures[0] = Some(TextureId(100));
        game.track_textures[1] = Some(TextureId(101));

        let mut pos = Vec3::new(1.0, 2.0, 3.0);
        let mut norm = Vec3::new(0.0, -1.0, 0.0);
        let r0 = game.create_track_effect_angle(
            &mut world,
            &mut pos,
            &mut norm,
            0.5,
            TrackEffectParams {
                size: Vec3::new(1.0, 1.0, 0.5),
                size_rnd: 0.0,
                texture: 0,
                fit: false,
                alpha: 0.9,
                collision: true,
                grow: true,
                hit_frame: None,
            },
        );
        assert_eq!(r0, Some(p0));
        assert_eq!(game.growing_projectors, 1);
        assert!(game.track_projectors[0].in_collision);
        assert!((world.frames[&p0].scale.x - 0.1).abs() < 1e-5);

        let r1 = game.create_track_effect_dir(
            &mut world,
            &mut pos,
            &mut norm,
            Vec3::new(1.0, 0.0, 0.0),
            TrackEffectParams {
                size: Vec3::new(0.5, 0.5, 0.2),
                size_rnd: 0.0,
                texture: 0,
                fit: false,
                alpha: 1.0,
                collision: false,
                grow: false,
                hit_frame: Some(FrameId(999)),
            },
        );
        assert_eq!(r1, Some(p1));
        assert_eq!(world.frames[&p1].projector_lock, I3DLOCK_RECEIVERS);

        let r2 = game.create_track_effect_grenade(&mut world, Vec3::new(5.0, 0.0, 5.0));
        assert_eq!(r2, Some(p2));
        assert_eq!(world.frames[&p2].pos, Vec3::new(5.0, 1.0, 5.0));
        assert_eq!(world.frames[&p2].projector_texture, Some(TextureId(101)));

        // Out-of-range texture returns None
        assert!(game
            .create_track_effect_angle(
                &mut world,
                &mut pos,
                &mut norm,
                0.0,
                TrackEffectParams {
                    size: Vec3::ONE,
                    size_rnd: 0.0,
                    texture: 99,
                    fit: false,
                    alpha: 1.0,
                    collision: false,
                    grow: false,
                    hit_frame: None,
                },
            )
            .is_none());
    }

    #[test]
    fn test_box_placement_full_workflow() {
        let mut game = GameMissionCore::new();
        let mut world = DefaultMissionWorld::new();

        let b_low = FrameId(1);
        let b_high = FrameId(2);
        let dest1 = FrameId(3);
        let dest2 = FrameId(4);
        let player = ActorId(10);

        world.add_frame(
            b_low,
            FrameRecord {
                pos: Vec3::new(0.0, 0.0, 0.0),
                world_pos: Vec3::new(0.0, 0.0, 0.0),
                matrix: Mat4::from_translation(Vec3::new(0.0, 0.0, 0.0)),
                ..FrameRecord::default()
            },
        );
        world.add_frame(
            b_high,
            FrameRecord {
                pos: Vec3::new(0.1, 0.5, 0.1),
                world_pos: Vec3::new(0.1, 0.5, 0.1),
                matrix: Mat4::from_translation(Vec3::new(0.1, 0.5, 0.1)),
                ..FrameRecord::default()
            },
        );
        world.add_frame(
            dest1,
            FrameRecord {
                world_pos: Vec3::new(10.0, 0.0, 0.0),
                ..FrameRecord::default()
            },
        );
        world.add_frame(
            dest2,
            FrameRecord {
                world_pos: Vec3::new(20.0, 0.0, 0.0),
                ..FrameRecord::default()
            },
        );
        world.add_actor(
            player,
            ActorRecord {
                actor_type: ACTOR_PLAYER,
                carried_box: Some(b_high),
                carried_box_index: 5,
                ..ActorRecord::default()
            },
        );
        game.player = Some(player);

        // Add both boxes: b_high sits on top of b_low
        game.box_placement_add(&mut world, b_low, BOXID_NONE);
        // Re-adding BOXID_NONE box updates its id
        game.box_placement_add(&mut world, b_low, 5);
        game.box_placement_add(&mut world, b_high, 5);
        assert_eq!(game.boxes.len(), 2);
        assert_eq!(world.dyn_colls.len(), 2);

        // Recompile: b_low is covered (dy=0.5 in (0.2, 1.0), dx^2+dz^2=0.02 < 0.4), b_high is pickupable
        game.box_placement_recompile(&world);
        assert!(game
            .using_object
            .get(game.boxes[0].using_object_id)
            .is_none());
        assert_eq!(
            game.using_object
                .get(game.boxes[1].using_object_id)
                .map(|u| u.item.ammo_loaded),
            Some(USING_ACTION_PICK_UP_BOX)
        );

        // Destinations & DestSetOU (uses last matching destination: dest2)
        game.box_placement_dest_add(dest1, 5);
        game.box_placement_dest_add(dest2, 5);
        // Duplicate ignored
        game.box_placement_dest_add(dest2, 5);
        assert_eq!(game.box_dests.len(), 2);

        let ret_id = game.box_placement_dest_set_ou(&world, true, b_high);
        assert_eq!(ret_id, 5);
        let drop_uo = game.using_object.get(game.dest_object_id).expect("drop UO");
        assert_eq!(drop_uo.frame, Some(dest2));
        assert_eq!(drop_uo.item.ammo_loaded, USING_ACTION_DROP_BOX);
        assert_eq!(game.box_placement_temp.len(), 1);
        assert_eq!(game.frame_placements.len(), 1);

        // ReposeDestPlayer updates drop UO
        game.box_placement_repose_dest_player(&world);
        assert_eq!(
            game.using_object
                .get(game.dest_object_id)
                .and_then(|u| u.frame),
            Some(dest2)
        );

        // Turning off clears drop UO
        assert_eq!(game.box_placement_dest_set_ou(&world, false, b_high), -1);
        assert!(game.using_object.get(game.dest_object_id).is_none());

        // DelInfo removes saved temp entry
        assert!(game.box_placement_del_info(b_high));
        assert!(game.box_placement_temp.is_empty());

        // BoxPlacementDel removes b_high -> recompile uncovers b_low
        assert!(game.box_placement_del(&mut world, b_high));
        assert_eq!(game.boxes.len(), 1);
        game.box_placement_recompile(&world);
        assert!(game
            .using_object
            .get(game.boxes[0].using_object_id)
            .is_some());
    }

    #[test]
    fn test_edge_cases_nan_inf_singular_matrix_and_passthrough() {
        // NaN/Inf sanitization and zero-length normalization
        let bad = Vec3::new(f32::NAN, f32::INFINITY, f32::NEG_INFINITY);
        assert_eq!(bad.sanitized(), Vec3::ZERO);
        assert_eq!(Vec3::ZERO.safe_normalize(), Vec3::ZERO);
        assert_eq!(Vec3::new(1.0, 2.0, 3.0).scale(f32::NAN), Vec3::ZERO);

        // Singular matrix returns None from inverse
        let singular = Mat4 {
            rows: [[0.0; 4]; 4],
        };
        assert!(singular.inverse().is_none());

        // Non-singular translation matrix inverts cleanly
        let m = Mat4::from_translation(Vec3::new(3.0, -4.0, 5.0));
        let inv = m.inverse().expect("invertible");
        let rt = inv.transform_point(m.transform_point(Vec3::new(1.0, 2.0, 3.0)));
        assert!((rt.x - 1.0).abs() < 1e-5);
        assert!((rt.y - 2.0).abs() < 1e-5);
        assert!((rt.z - 3.0).abs() < 1e-5);

        // Pass-through shot hits target A (rejected bone=0), excludes A, then hits target B
        let mut game = GameMissionCore::new();
        let mut world = DefaultMissionWorld::new();
        let t_miss = ActorId(1);
        let t_hit = ActorId(2);
        world.add_actor(
            t_miss,
            ActorRecord {
                actor_type: ACTOR_ENTITY,
                shot_bone: 0, // bone=0 -> pass-through!
                ..ActorRecord::default()
            },
        );
        world.add_actor(
            t_hit,
            ActorRecord {
                actor_type: ACTOR_ENTITY,
                shot_bone: 3,
                hit_accept: true,
                ..ActorRecord::default()
            },
        );
        world.dynamic_hits.push(DynamicLineHit {
            coll_id: CollId(10),
            owner: Some(t_miss),
            frame: None,
            hit_pos: Vec3::new(0.0, 0.0, 2.0),
            hit_normal: Vec3::new(0.0, 0.0, -1.0),
        });
        world.dynamic_hits.push(DynamicLineHit {
            coll_id: CollId(11),
            owner: Some(t_hit),
            frame: None,
            hit_pos: Vec3::new(0.0, 0.0, 4.0),
            hit_normal: Vec3::new(0.0, 0.0, -1.0),
        });
        game.shoots.push(Shoot {
            pos: Vec3::ZERO,
            dir: Vec3::new(0.0, 0.0, 20.0),
            range: 20.0,
            curr_pos: Vec3::ZERO,
            power: 80.0,
            actor: None,
            frame: None,
            coll_id: None,
            coll_flags: 0,
            coll_frame: None,
            hit_pos: Vec3::ZERO,
            hit_normal: Vec3::ZERO,
            hit: false,
            sound: -1,
            material: 0,
        });
        game.tick_shoot(&mut world, 20);
        assert!(game.shoots.is_empty());
        assert_eq!(world.actors[&t_miss].hit_count, 0);
        assert_eq!(world.actors[&t_hit].hit_count, 1);
    }

    #[test]
    fn test_tick_zero_dt_invisible_actors_and_fit_track() {
        let mut game = GameMissionCore::new();
        let mut world = DefaultMissionWorld::new();
        let cam = FrameId(1);
        let a_frm = FrameId(2);
        let a_id = ActorId(2);
        world.active_camera = Some(cam);
        world.scene_render_num = 10;
        world.add_frame(cam, FrameRecord::default());
        world.add_frame(
            a_frm,
            FrameRecord {
                frame_type: FRAME_MODEL,
                render_number: 10,
                ..FrameRecord::default()
            },
        );
        world.add_actor(
            a_id,
            ActorRecord {
                actor_type: ACTOR_ENTITY,
                state: ACTSTATE_ACTIVE,
                frame: Some(a_frm),
                rendered: false,
                ..ActorRecord::default()
            },
        );
        game.initialized = true;
        game.active_actors.push(a_id);
        game.invisible_actors.push(InvisibleActor {
            actor: a_id,
            frame: 0,
        });
        game.game_frames = 10;

        // dt == 0 must not divide by zero, and invisible active actor goes inactive
        game.tick(&mut world, 0);
        assert!(game.player_speed.is_finite());
        assert_eq!(world.actors[&a_id].state, ACTSTATE_INACTIVE);
        assert!(game.inactive_actors.contains(&a_id));

        // 6+ frames later, matching render_number wakes it back up
        game.game_frames = 20;
        game.tick(&mut world, 16);
        assert_eq!(world.actors[&a_id].state, ACTSTATE_ACTIVE);
        assert!(game.active_actors.contains(&a_id));

        // FitTrack adjusts pos & normal when tangent ray hits nearby wall
        let proj = FrameId(50);
        world.add_frame(proj, FrameRecord::default());
        game.track_projectors[0].frame = Some(proj);
        game.track_textures[0] = Some(TextureId(1));
        world.static_v_hits.push(Some(StaticLineHit {
            coll_id: CollId(1),
            owner: None,
            frame: None,
            flags: 0,
            material: 0,
            hit_pos: Vec3::new(0.0, 0.0, 0.2),
            hit_normal: Vec3::new(0.0, 0.0, -1.0),
        }));
        let mut pos = Vec3::new(0.0, 0.0, 0.0);
        let mut norm = Vec3::new(0.0, -1.0, 0.0);
        let res = game.create_track_effect_angle(
            &mut world,
            &mut pos,
            &mut norm,
            0.0,
            TrackEffectParams {
                size: Vec3::ONE,
                size_rnd: 0.0,
                texture: 0,
                fit: true,
                alpha: 1.0,
                collision: false,
                grow: false,
                hit_frame: None,
            },
        );
        assert_eq!(res, Some(proj));
        assert!(pos.z.abs() > 0.1);
        assert!((norm.magnitude() - 1.0).abs() < 1e-5);
    }
}
