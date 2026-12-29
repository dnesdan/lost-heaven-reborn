#![forbid(unsafe_code)]
//! `C_player` (13 methods) + `C_pumper` (14 methods) + `C_using_object` (11 methods)
//! from `Game.exe`, ported from `mafia-re`:
//! - `game/actors/C_player.cpp`, `game/actors/C_player.h`
//! - `game/actors/C_pumper.cpp`, `game/actors/C_pumper.h`
//! - `game/tools.cpp`, `game/tools.h`, `game/vehicles/VE_Debris.h`

use std::collections::{BTreeMap, HashSet};
use std::f32::consts::{FRAC_PI_4, PI, TAU};
use std::ops::{Add, Sub};

// ============================================================================
// Constants (exact Game.exe / mafia-re values)
// ============================================================================

pub const MRG_ZERO: f32 = 1e-6;

// Actor types (`C_actor.h`)
pub const ACTOR_ACTOR: i32 = 1;
pub const ACTOR_PLAYER: i32 = 2;
pub const ACTOR_HUMAN: i32 = 3;
pub const ACTOR_CAR: i32 = 4;
pub const ACTOR_DETECTOR: i32 = 5;
pub const ACTOR_RAILWAY: i32 = 8;
pub const ACTOR_PUMPER: i32 = 0x19;
pub const ACTOR_ENTITY: i32 = 0x1b;
pub const ACTOR_DROP_IN_WEAPON: i32 = 0x25;

// Actor subtypes (`C_actor.h`)
pub const ACTORSUB_HUMAN: i32 = 2;
pub const ACTORSUB_CAR_EX: i32 = 3;

// Frame & visual types (`I3d_common.h`)
pub const FRAME_VISUAL: u32 = 1;
pub const FRAME_SOUND: u32 = 4;
pub const FRAME_MODEL: u32 = 9;
pub const I3D_VISUAL_OBJECT: u32 = 0x5f4a_424f;
pub const I3D_VISUAL_SINGLEMESH: u32 = 0x4d47_4e53;
pub const I3D_VISUAL_SINGLEMORPH: u32 = 0x524d_4d53;

// Sound types
pub const I3DSOUND_AMBIENT: u32 = 0;
pub const I3DSOUND_POINT: u32 = 1;

// Human properties & types (`C_human.h`)
pub const HUMAN_PROPERTY_COUNT: usize = 16;
pub const HUMAN_PROPERTY_ENERGY: usize = 1;
pub const HUMAN_PROPERTY_ENERGY_HAND_L: usize = 2;
pub const HUMAN_PROPERTY_ENERGY_HAND_R: usize = 3;
pub const HUMAN_PROPERTY_ENERGY_LEG_L: usize = 4;
pub const HUMAN_PROPERTY_ENERGY_LEG_R: usize = 5;
pub const HUMAN_PROPERTY_SHOOTING: usize = 10;

pub const HUMAN_TYPE_PLAYER: u32 = 1;
pub const HUMAN_TYPE_FRIEND: u32 = 2;
pub const HUMAN_VOICE_PLAYER: i32 = 3;

// Human actions & use constants (`C_human.h`)
pub const HUMAN_ACTION_STAND: i32 = 1;
pub const HUMAN_ACTION_WALK: i32 = 2;
pub const HUMAN_ACTION_CAR: i32 = 9;
pub const HUMAN_ACTION_STEAL: i32 = 10;

pub const HUMAN_USE_IN: i32 = 1;
pub const HUMAN_USE_OUT: i32 = 2;
pub const HUMAN_WEAPON_ON_OFF: i32 = 0;

// Sounds & voices (`C_human.h`, `C_player.cpp`)
pub const SOUND_CAR_UNLOCK: u32 = 0x86;
pub const SOUND_PICK_UP_WEAPON: u32 = 0xee;
pub const SOUND_PICK_UP_ITEM: u32 = 0xef;
pub const VOICE_CANT_STEAL: i32 = 0x84;
pub const VOICE_NO_FUEL: i32 = 0x89;

// Player primary car controls bitmask (`C_player.h`)
pub const PRIMARY_STEER: u16 = 0x1;
pub const PRIMARY_ACCELERATE: u16 = 0x2;
pub const PRIMARY_BRAKE: u16 = 0x4;
pub const PRIMARY_CLUTCH: u16 = 0x8;

// Control indices (`g_loadsave.h`)
pub const NUM_CONTROLS: usize = 60;
pub const CTRL_FORWARD: usize = 0x00;
pub const CTRL_BACKWARD: usize = 0x02;
pub const CTRL_LEFT: usize = 0x04;
pub const CTRL_RIGHT: usize = 0x06;
pub const CTRL_WALK: usize = 0x08;
pub const CTRL_ACTION: usize = 0x0a;
pub const CTRL_FIRE: usize = 0x0c;
pub const CTRL_CROUCH: usize = 0x0e;
pub const CTRL_JUMP: usize = 0x10;
pub const CTRL_AIM: usize = 0x12;
pub const CTRL_CYCLE_UP: usize = 0x14;
pub const CTRL_CYCLE_DOWN: usize = 0x16;
pub const CTRL_INVENTORY: usize = 0x18;
pub const CTRL_HIDE_WEAPON: usize = 0x19;
pub const CTRL_DROP_WEAPON: usize = 0x1a;
pub const CTRL_TOGGLE_RUN: usize = 0x1b;
pub const CTRL_RELOAD: usize = 0x1c;
pub const CTRL_SNIPER: usize = 0x1d;
pub const CTRL_MAP: usize = 0x1f;
pub const CTRL_ACCELERATE: usize = 0x21;
pub const CTRL_BRAKE: usize = 0x23;
pub const CTRL_STEER_LEFT: usize = 0x25;
pub const CTRL_STEER_RIGHT: usize = 0x27;
pub const CTRL_HANDBRAKE: usize = 0x29;
pub const CTRL_SPEED_LIMITER: usize = 0x2b;
pub const CTRL_GEAR_UP: usize = 0x2d;
pub const CTRL_GEAR_DOWN: usize = 0x2f;
pub const CTRL_HORN: usize = 0x31;
pub const CTRL_LOOK_LEFT: usize = 0x33;
pub const CTRL_LOOK_RIGHT: usize = 0x35;
pub const CTRL_CLUTCH: usize = 0x37;
pub const CTRL_GEARING: usize = 0x39;
pub const CTRL_SECONDARY: usize = 1;

// Camera modes & look directions (`g_camera.h`)
pub const CAMERA_CP_SNIPER: u32 = 5;
pub const LOOK_LEFT: i32 = -1;
pub const LOOK_AHEAD: i32 = 0;
pub const LOOK_RIGHT: i32 = 1;
pub const LOOK_BEHIND: i32 = 2;

// HUD indicator flags (`g_indicators.h`)
pub const INDF_CROSSHAIR: u32 = 0x20;
pub const INDF_SPEED_LIMITER: u32 = 0x100;
pub const INDF_ACTION: u32 = 0x200;
pub const INDF_THIEF: u32 = 0x1000;
pub const INDF_MAP: u32 = 0x2000;

// Game cheats (`game.h`)
pub const GAMEF_STEAL_ALL: u32 = 0x20;

// Item & weapon constants (`g_material.h`)
pub const GAMEITEM_NONE: u16 = 0;
pub const GAMEITEM_SPECIAL_ACTION: u16 = 1;
pub const GAMEITEM_COLT_DETECTIVE: u16 = 6;
pub const GAMEITEM_MOSIN_NAGANT: u16 = 14;
pub const ITEMF_SCOPE: u32 = 0x4000;

pub const WEAPON_KIND_FISTS: i32 = 0;
pub const WEAPON_KIND_PISTOL: i32 = 1;
pub const WEAPON_KIND_RIFLE: i32 = 2;
pub const WEAPON_KIND_SMG: i32 = 3;
pub const WEAPON_KIND_THROWN: i32 = 4;
pub const WEAPON_KIND_KNUCKLEDUSTER: i32 = 5;
pub const WEAPON_KIND_KNIFE: i32 = 6;
pub const WEAPON_KIND_BAT: i32 = 7;

pub const FIRE_ACTION_END: i32 = 3;

// Animations (`C_actor.h`, `C_pumper.h`)
pub const ANIM_BREATH01A: u32 = 0x1;
pub const ANIM_WALK1: u32 = 0x6;
pub const ANIM_LEFT1: u32 = 0x8;
pub const ANIM_RIGHT1: u32 = 0x9;
pub const ANIM_STRAFL1: u32 = 0xb;
pub const ANIM_STRAFR1: u32 = 0xc;
pub const ANIM_KRADENI_AUTA01: u32 = 0xf5;
pub const ANIM_PUMPAR: u32 = 0x153;

pub const PUMPER_ANIM_NUDA01: u32 = 0x1_0000;
pub const PUMPER_ANIM_NUDA02: u32 = 0x1_0001;
pub const PUMPER_ANIM_NUDA03: u32 = 0x1_0002;
pub const PUMPER_ANIM_NUDA_STATIV: u32 = 0x1_0003;
pub const PUMPER_ANIM_KURAK_ZAPALENI: u32 = 0x1_0004;
pub const PUMPER_ANIM_KURAK_ZAHOZENI: u32 = 0x1_0005;
pub const PUMPER_ANIM_KURAK_POTAHNUTI: u32 = 0x1_0006;
pub const PUMPER_ANIM_KURAK_LOOP: u32 = 0x1_0007;
pub const PUMPER_ANIM_TURN1: u32 = 0x1_0008;

// Pickup menu constants (`g_m_func.h`, `C_player.cpp`)
pub const PICKUP_EXIT: u32 = 0xa7;
pub const PICKUP_TAKE: u32 = 0xa8;
pub const PICKUP_ITEM_FIRST: u32 = 0xa9;
pub const PICKUP_ITEM_LAST: u32 = 0x10d;
pub const PICKUP_TEXT: u16 = 1;
pub const TEXT_PUMP_LEAVE_CAR: i32 = 0x7d5;
pub const TEXT_PUMP_REFUEL: i32 = 0x7d6;
pub const EVENT_USE_AB: u32 = 1;

// Using object constants (`tools.h`)
pub const USINGF_DELETE: u32 = 0x1;
pub const USINGF_FRAME: u32 = 0x2;
pub const USING_ACTION_OPEN_DOOR: i32 = 2000;
pub const USING_ACTION_CLOSE_DOOR: i32 = 2001;
pub const USING_ACTION_USE_SWITCH: i32 = 2002;
pub const USING_ACTION_GET_IN_FRONT: i32 = 2003;
pub const USING_ACTION_GET_IN_BACK: i32 = 2004;
pub const USING_ACTION_BOARD_TRAIN: i32 = 2007;
pub const USING_ACTION_EXIT_TRAIN: i32 = 2008;
pub const USING_ACTION_HIJACK_CAR: i32 = 2009;
pub const USING_ACTION_PICK_UP_BOX: i32 = 2010;
pub const USING_ACTION_DROP_BOX: i32 = 2011;
pub const USING_ACTION_SEARCH_DEAD_BODY: i32 = 2012;
pub const USING_ACTION_MOVE_DEAD_BODY: i32 = 2013;
pub const USING_ACTION_TALK: i32 = 2014;
pub const USING_ACTION_GET_IN_AS_DRIVER: i32 = 2015;
pub const USING_ACTION_BOARD_TROLLEY: i32 = 2016;
pub const USING_ACTION_EXIT_TROLLEY: i32 = 2017;

pub const USING_OBJECT_SAVEGAME_SIZE: usize = 0x30; // 48 bytes
pub const MAX_SAVEGAME_USING_OBJECTS: usize = 16_384;

// Pumper constants (`C_pumper.h`, `C_pumper.cpp`)
pub const PUMPER_CAN_PUMP: i32 = 1;
pub const PUMPER_BUSY: i32 = 2;
pub const PUMPER_STATE_WALK: i32 = 0;
pub const PUMPER_STATE_IDLE: i32 = 1;
pub const PUMPER_STATE_TURN: i32 = 2;
pub const PUMPER_STATE_UNKNOWN_3: i32 = 3;
pub const PUMPER_STATE_TALK_PREPARE: i32 = 4;
pub const PUMPER_STATE_PUMP: i32 = 5;
pub const PUMPER_STATE_TALK: i32 = 6;
pub const PUMPER_STATE_START: i32 = 7;
pub const PUMPER_STATE_PLAYER_TALK: i32 = 8;
pub const PUMPER_STATE_PLAYER_REPLY: i32 = 9;
pub const PUMPER_STATE_AT_PUMP: i32 = 0xa;
pub const PUMPER_STATE_NUDA_PLAY: i32 = 0xb;
pub const PUMPER_STATE_NUDA_WAIT: i32 = 0xc;
pub const PUMPER_STATE_SMOKE_LOOP: i32 = 0xd;
pub const PUMPER_STATE_SMOKE_PUFF: i32 = 0xe;
pub const PUMPER_STATE_SMOKE_LIGHT: i32 = 0xf;
pub const PUMPER_STATE_SMOKE_TOSS: i32 = 0x10;
pub const PUMPER_STATE_PANIC: i32 = 0x11;

pub const PUMPER_SPEECH_SERVE: i32 = 28_940_023;
pub const PUMPER_SPEECH_PLAYER_START: i32 = 14_940_003;
pub const PUMPER_SPEECH_PLAYER_END: i32 = 9_990_501;

pub const PUMPER_SOUND_FIRST: i32 = 0x78;
pub const PUMPER_SOUND_FIRST_ID: i32 = 30;
pub const PUMPER_SOUND_FUEL: usize = 3;
pub const PUMPER_NUM_SOUNDS: usize = 6;
pub const PUMPER_FUEL_PRICE: i32 = 500;

pub const WEBF_WALK_AREA: u16 = 0x2;

// Defensive limits
pub const MAX_AIM_RAY_STEPS_WALK: usize = 10;
pub const MAX_AIM_RAY_STEPS_VEHICLE: usize = 32;
pub const MAX_FRAME_TREE_DEPTH: usize = 64;

// ============================================================================
// Math & Utility Primitives
// ============================================================================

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

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    pub fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }

    pub fn square(self) -> f32 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }

    pub fn magnitude(self) -> f32 {
        if !self.is_finite() {
            return 0.0;
        }
        let sq = self.square();
        if !sq.is_finite() || sq < MRG_ZERO {
            return 0.0;
        }
        if (sq - 1.0).abs() < MRG_ZERO {
            return 1.0;
        }
        sq.sqrt()
    }

    /// Mirrors `S_vector::Normalize` from `I3d_math.h` with NaN/Inf guards.
    pub fn normalize(&mut self) {
        if !self.is_finite() {
            *self = Self::new(0.0, 1.0, 0.0);
            return;
        }
        let sq = self.square();
        if !sq.is_finite() {
            *self = Self::new(0.0, 1.0, 0.0);
            return;
        }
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
        if inv.is_finite() {
            self.x *= inv;
            self.y *= inv;
            self.z *= inv;
        }
    }

    pub fn normalized(mut self) -> Self {
        self.normalize();
        self
    }

    pub fn rotate_by_matrix(self, m: &Mat4) -> Self {
        Self::new(
            self.x * m.m[0][0] + self.y * m.m[1][0] + self.z * m.m[2][0],
            self.x * m.m[0][1] + self.y * m.m[1][1] + self.z * m.m[2][1],
            self.x * m.m[0][2] + self.y * m.m[1][2] + self.z * m.m[2][2],
        )
    }

    pub fn transform_by_matrix(self, m: &Mat4) -> Self {
        Self::new(
            self.x * m.m[0][0] + self.y * m.m[1][0] + self.z * m.m[2][0] + m.m[3][0],
            self.x * m.m[0][1] + self.y * m.m[1][1] + self.z * m.m[2][1] + m.m[3][1],
            self.x * m.m[0][2] + self.y * m.m[1][2] + self.z * m.m[2][2] + m.m[3][2],
        )
    }
}

impl Add for Vec3 {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }
}

impl Sub for Vec3 {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self::Output {
        Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quat {
    pub s: f32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Default for Quat {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Quat {
    pub const IDENTITY: Self = Self {
        s: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };

    pub const fn new(s: f32, x: f32, y: f32, z: f32) -> Self {
        Self { s, x, y, z }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mat4 {
    pub m: [[f32; 4]; 4],
}

impl Default for Mat4 {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Mat4 {
    pub const IDENTITY: Self = Self {
        m: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    };

    pub fn rotation_y(angle: f32) -> Self {
        if !angle.is_finite() {
            return Self::IDENTITY;
        }
        let (s, c) = angle.sin_cos();
        let mut out = Self::IDENTITY;
        out.m[0][0] = c;
        out.m[2][2] = c;
        out.m[0][2] = s;
        out.m[2][0] = -s;
        out
    }

    pub fn right_axis(&self) -> Vec3 {
        Vec3::new(self.m[0][0], self.m[0][1], self.m[0][2])
    }
}

/// Mirrors `AngleTo2` (`game/actors/C_actor.cpp:1758`):
/// signed angle from `a` to `b` in `[-PI, PI]`.
pub fn angle_to_2(ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    if !ax.is_finite() || !ay.is_finite() || !bx.is_finite() || !by.is_finite() {
        return 0.0;
    }
    let aa = ay.atan2(ax);
    let ab = by.atan2(bx);
    let mut angle = ab - aa;
    if angle < -PI {
        angle += TAU;
    }
    if angle > PI {
        angle -= TAU;
    }
    angle
}

/// Mirrors `RotateDir` (`game/actors/C_actor.cpp:1773`).
pub fn rotate_dir(v: &mut Vec3, angle: f32) {
    let m = Mat4::rotation_y(angle);
    *v = v.rotate_by_matrix(&m);
    v.y = 0.0;
    v.normalize();
}

/// Mirrors `S_timer` (`game/tools.h:17`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timer {
    pub time: u32,
    pub period: u32,
}

impl Default for Timer {
    fn default() -> Self {
        Self {
            time: 0,
            period: 200,
        }
    }
}

impl Timer {
    pub fn reset(&mut self, period: u32) {
        self.time = 0;
        self.period = period;
    }

    pub fn tick(&mut self, dt: u32) -> bool {
        self.time = self.time.saturating_add(dt);
        if self.time <= self.period {
            return false;
        }
        self.time = self.time.saturating_sub(self.period);
        true
    }
}

/// Deterministic PRNG for `rnd(n)` in ported AI/gameplay methods.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeterministicRng {
    pub state: u32,
}

impl Default for DeterministicRng {
    fn default() -> Self {
        Self { state: 1 }
    }
}

impl DeterministicRng {
    pub const fn new(seed: u32) -> Self {
        Self { state: seed }
    }

    /// MSVC CRT `rand()` LCG + `rnd(n)` modulo semantics (`n < 1 => 0`).
    pub fn rnd(&mut self, n: i32) -> i32 {
        if n < 1 {
            return 0;
        }
        self.state = self.state.wrapping_mul(214_013).wrapping_add(2_531_011);
        let raw = ((self.state >> 16) & 0x7fff) as i32;
        raw.rem_euclid(n)
    }
}

fn control_val(slice: &[f32], index: usize) -> f32 {
    slice
        .get(index)
        .copied()
        .filter(|v| v.is_finite())
        .unwrap_or(0.0)
}

fn safe_ratio(num: f32, den: f32) -> f32 {
    if !num.is_finite() || !den.is_finite() || den.abs() < MRG_ZERO {
        return 0.0;
    }
    let r = num / den;
    if r.is_finite() {
        r
    } else {
        0.0
    }
}

// ============================================================================
// Part 1: C_using_object (`game/tools.h`, `game/tools.cpp`) -- 11 functions
// ============================================================================

/// Mirrors `S_GameItem` (`game/actors/g_inventory.h:12`, 16 bytes on disk).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GameItem {
    pub id: u16,
    pub clip_out: u16,
    pub ammo_loaded: i32,
    pub ammo_spare: i32,
    pub using_object_id: u32,
}

/// Mirrors `C_using_object::S_using_object` (`game/tools.h:77`).
#[derive(Debug, Clone, PartialEq)]
pub struct UsingObject {
    pub object_id: u32,
    pub pos: Vec3,
    pub radius_sq: f32,
    pub matrix: Option<Mat4>,
    pub flags: u32,
    pub frame_id: Option<u32>,
    pub actor_id: Option<u32>,
    pub sector_id: Option<u32>,
    pub scripted: bool,
    pub item: GameItem,
}

impl Default for UsingObject {
    fn default() -> Self {
        Self::new()
    }
}

impl UsingObject {
    /// Port of `C_using_object::S_using_object::S_using_object` (`Game.exe` `0x0047aef0`).
    pub fn new() -> Self {
        Self {
            object_id: 0,
            pos: Vec3::ZERO,
            radius_sq: 0.0,
            matrix: None,
            flags: 0,
            frame_id: None,
            actor_id: None,
            sector_id: None,
            scripted: false,
            item: GameItem::default(),
        }
    }
}

/// Mirrors `C_using_object::S_using_object_savegame` (`game/tools.h:99`, 48 bytes).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UsingObjectSaveRecord {
    pub item: GameItem,
    pub pos: Vec3,
    pub rot: Quat,
    pub radius_sq: f32,
}

/// Metadata for a dropped weapon actor (`C_drop_in_weapon`) consulted during save.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DroppedWeaponInfo {
    pub actor_type: i32,
    pub frame_id: Option<u32>,
    pub item: GameItem,
    pub world_pos: Vec3,
    pub world_rot: Quat,
}

/// World-space placement of a using object's frame when saving.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FramePlacement {
    pub world_pos: Vec3,
    pub world_rot: Quat,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UsingObjectEvent {
    InvalidateFrame(u32),
    UnlinkFrame(u32),
    ReleaseFrame(u32),
    DeleteObject(u32),
    CreatedLoadWeaponModel {
        frame_id: u32,
        item_id: u16,
        name: String,
    },
    FailedLoadWeaponModel {
        item_id: u16,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveGameError {
    TruncatedHeader,
    NegativeCount(i32),
    CountExceedsCap(usize),
    TruncatedPayload { expected: usize, available: usize },
    NonFiniteFloat,
}

/// Host hooks for `C_using_object::SaveGameSave` and `SaveGameLoad`.
pub trait UsingObjectSaveHost {
    fn frame_placement(&self, frame_id: u32) -> FramePlacement;
    fn test_line_ground(&self, from: Vec3, dir: Vec3) -> Option<Vec3>;
    fn num_game_items(&self) -> u16;
    fn open_loaded_weapon_model(
        &mut self,
        item_id: u16,
        pos: Vec3,
        rot: Quat,
        name: &str,
    ) -> Option<u32>;
}

/// Mirrors `C_using_object` (`game/tools.h:70`).
#[derive(Debug, Clone)]
pub struct UsingObjectManager {
    pub objects: Vec<UsingObject>,
    pub invalid_items: Vec<u32>,
    pub events: Vec<UsingObjectEvent>,
    next_object_id: u32,
}

impl Default for UsingObjectManager {
    fn default() -> Self {
        Self::new()
    }
}

impl UsingObjectManager {
    pub fn new() -> Self {
        Self {
            objects: Vec::new(),
            invalid_items: Vec::new(),
            events: Vec::new(),
            next_object_id: 1,
        }
    }

    /// Port of `C_using_object::~C_using_object` (`Game.exe` `0x005479e0`).
    /// Releases owned `invalid_items` and `objects` vectors cleanly.
    pub fn destroy(&mut self) {
        self.invalid_items.clear();
        self.invalid_items.shrink_to_fit();
        self.objects.clear();
        self.objects.shrink_to_fit();
    }

    /// Registers a using object once (by `object_id`).
    pub fn add_object(&mut self, mut obj: UsingObject) -> u32 {
        if self.next_object_id == 0 {
            self.next_object_id = 1;
        }
        if obj.object_id == 0 {
            let start = self.next_object_id;
            let mut candidate = start;
            while self.objects.iter().any(|o| o.object_id == candidate) {
                candidate = if candidate == u32::MAX {
                    1
                } else {
                    candidate + 1
                };
                if candidate == start {
                    return 0;
                }
            }
            obj.object_id = candidate;
            self.next_object_id = if candidate == u32::MAX {
                1
            } else {
                candidate + 1
            };
        } else {
            if self
                .objects
                .iter()
                .rev()
                .any(|o| o.object_id == obj.object_id)
            {
                return obj.object_id;
            }
            if obj.object_id >= self.next_object_id {
                self.next_object_id = if obj.object_id == u32::MAX {
                    1
                } else {
                    obj.object_id + 1
                };
            }
        }
        let id = obj.object_id;
        self.objects.push(obj);
        id
    }

    pub fn get_object(&self, object_id: u32) -> Option<&UsingObject> {
        self.objects.iter().find(|o| o.object_id == object_id)
    }

    /// Port of `C_using_object::DelObject` (`Game.exe` `0x0055df10`).
    pub fn del_object(&mut self, object_id: u32) -> bool {
        if object_id == 0 {
            return false;
        }
        for i in (0..self.objects.len()).rev() {
            if self.objects[i].object_id == object_id {
                let obj = &self.objects[i];
                if let Some(frame_id) = obj.frame_id {
                    if (obj.flags & USINGF_FRAME) != 0 {
                        self.events
                            .push(UsingObjectEvent::InvalidateFrame(frame_id));
                        self.events.push(UsingObjectEvent::UnlinkFrame(frame_id));
                        self.events.push(UsingObjectEvent::ReleaseFrame(frame_id));
                    }
                }
                if (obj.flags & USINGF_DELETE) != 0 {
                    self.events.push(UsingObjectEvent::DeleteObject(object_id));
                }
                self.objects.swap_remove(i);
                return true;
            }
        }
        false
    }

    /// Port of `C_using_object::IsAnyObjectNear` (`Game.exe` `0x0055e080`).
    pub fn is_any_object_near(&self, pos: Vec3, _dir: Vec3, sector: Option<u32>) -> bool {
        if !pos.is_finite() {
            return false;
        }
        for obj in self.objects.iter().rev() {
            if self.is_invalid_item(obj.item.ammo_loaded as u32) {
                continue;
            }
            if obj.sector_id.is_some() && obj.sector_id != sector {
                continue;
            }
            if !obj.pos.is_finite() || !obj.radius_sq.is_finite() {
                continue;
            }
            let world_pos = match &obj.matrix {
                Some(m) => obj.pos.transform_by_matrix(m),
                None => obj.pos,
            };
            let d = world_pos.sub(pos);
            if !d.is_finite() {
                continue;
            }
            if d.y * d.y < 2.25 && d.x * d.x + d.z * d.z <= obj.radius_sq {
                return true;
            }
        }
        false
    }

    /// Port of `C_using_object::FindNearObjects` (`Game.exe` `0x0055e180`).
    pub fn find_near_objects(
        &self,
        pos: Vec3,
        _dir: Vec3,
        items: &mut Vec<GameItem>,
        sector: Option<u32>,
    ) {
        items.clear();
        if !pos.is_finite() {
            return;
        }
        let mut dists: Vec<f32> = Vec::new();
        for obj in self.objects.iter().rev() {
            if self.is_invalid_item(obj.item.ammo_loaded as u32) {
                continue;
            }
            if obj.sector_id.is_some() && obj.sector_id != sector {
                continue;
            }
            if !obj.pos.is_finite() || !obj.radius_sq.is_finite() {
                continue;
            }
            let world_pos = match &obj.matrix {
                Some(m) => obj.pos.transform_by_matrix(m),
                None => obj.pos,
            };
            let d = world_pos.sub(pos);
            if !d.is_finite() {
                continue;
            }
            if d.y * d.y < 2.25 {
                let dist = d.x * d.x + d.z * d.z;
                if dist.is_finite() && dist <= obj.radius_sq {
                    items.push(obj.item);
                    dists.push(dist);
                }
            }
        }
        let num = items.len();
        if num > 1 {
            for j in 0..(num - 1) {
                let mut best = j;
                for k in (j + 1)..num {
                    if dists[k] < dists[best] {
                        best = k;
                    }
                }
                dists.swap(j, best);
                items.swap(j, best);
            }
        }
    }

    /// Port of `C_using_object::AddInvalidItem` (`Game.exe` `0x0055e410`).
    pub fn add_invalid_item(&mut self, id: u32) {
        if self.invalid_items.iter().rev().any(|&v| v == id) {
            return;
        }
        self.invalid_items.push(id);
    }

    /// Port of `C_using_object::DelInvalidItem` (`Game.exe` `0x0055e5c0`).
    pub fn del_invalid_item(&mut self, id: u32) {
        let mut i = self.invalid_items.len();
        while i > 0 {
            i -= 1;
            if self.invalid_items[i] == id {
                self.invalid_items.swap_remove(i);
            }
        }
    }

    /// Port of `C_using_object::IsInvalidItem` (`Game.exe` `0x0055e620`).
    pub fn is_invalid_item(&self, id: u32) -> bool {
        self.invalid_items.iter().rev().any(|&v| v == id)
    }

    /// Port of `C_using_object::SaveGameGetSize` (`Game.exe` `0x0055e660`).
    pub fn save_game_get_size(&self, dropped_weapons: &[DroppedWeaponInfo]) -> usize {
        let mut size: usize = 4;
        for obj in self.objects.iter().rev() {
            if !obj.scripted
                && obj.item.id > GAMEITEM_SPECIAL_ACTION
                && obj.flags == (USINGF_DELETE | USINGF_FRAME)
            {
                size = size.saturating_add(USING_OBJECT_SAVEGAME_SIZE);
            }
        }
        for weapon in dropped_weapons.iter().rev() {
            if weapon.actor_type == ACTOR_DROP_IN_WEAPON
                && weapon.frame_id.is_some()
                && weapon.item.id > GAMEITEM_SPECIAL_ACTION
            {
                size = size.saturating_add(USING_OBJECT_SAVEGAME_SIZE);
            }
        }
        size
    }

    /// Port of `C_using_object::SaveGameSave` (`Game.exe` `0x0055e6e0`).
    pub fn save_game_save(
        &self,
        dropped_weapons: &[DroppedWeaponInfo],
        host: &dyn UsingObjectSaveHost,
        out: &mut Vec<u8>,
    ) -> bool {
        let count_offset = out.len();
        out.extend_from_slice(&0i32.to_le_bytes());
        let mut num: i32 = 0;

        for obj in self.objects.iter().rev() {
            if !obj.scripted
                && obj.item.id > GAMEITEM_SPECIAL_ACTION
                && obj.flags == (USINGF_DELETE | USINGF_FRAME)
            {
                let placement =
                    obj.frame_id
                        .map(|fid| host.frame_placement(fid))
                        .unwrap_or(FramePlacement {
                            world_pos: obj.pos,
                            world_rot: Quat::IDENTITY,
                        });
                let rec = UsingObjectSaveRecord {
                    item: obj.item,
                    pos: placement.world_pos,
                    rot: placement.world_rot,
                    radius_sq: obj.radius_sq,
                };
                write_using_save_record(&rec, out);
                num = num.saturating_add(1);
            }
        }

        for weapon in dropped_weapons.iter().rev() {
            if weapon.actor_type != ACTOR_DROP_IN_WEAPON {
                continue;
            }
            if weapon.frame_id.is_none() || weapon.item.id <= GAMEITEM_SPECIAL_ACTION {
                continue;
            }
            let mut pos = weapon.world_pos;
            if let Some(hit) = host.test_line_ground(
                pos.add(Vec3::new(0.0, 1.0, 0.0)),
                Vec3::new(0.0, -50.0, 0.0),
            ) {
                if hit.y.is_finite() {
                    pos.y = hit.y + 0.2;
                }
            }
            let rec = UsingObjectSaveRecord {
                item: weapon.item,
                pos,
                rot: weapon.world_rot,
                radius_sq: 0.5,
            };
            write_using_save_record(&rec, out);
            num = num.saturating_add(1);
        }

        out[count_offset..count_offset + 4].copy_from_slice(&num.to_le_bytes());
        true
    }

    /// Port of `C_using_object::SaveGameLoad` (`Game.exe` `0x0055e980`).
    /// Validates header, upper cap, and remaining bytes before staging records atomically.
    pub fn save_game_load(
        &mut self,
        data: &[u8],
        host: &mut dyn UsingObjectSaveHost,
    ) -> Result<usize, SaveGameError> {
        if data.len() < 4 {
            return Err(SaveGameError::TruncatedHeader);
        }
        let raw_num = i32::from_le_bytes([data[0], data[1], data[2], data[3]]);
        if raw_num < 0 {
            return Err(SaveGameError::NegativeCount(raw_num));
        }
        let count = raw_num as usize;
        if count > MAX_SAVEGAME_USING_OBJECTS {
            return Err(SaveGameError::CountExceedsCap(count));
        }
        let payload_bytes = count
            .checked_mul(USING_OBJECT_SAVEGAME_SIZE)
            .ok_or(SaveGameError::CountExceedsCap(count))?;
        let available = data.len() - 4;
        if available < payload_bytes {
            return Err(SaveGameError::TruncatedPayload {
                expected: payload_bytes,
                available,
            });
        }

        // Atomic stage: parse all records before mutating manager or host.
        let mut staged = Vec::with_capacity(count);
        let mut cursor = 4usize;
        for _ in 0..count {
            let rec = read_using_save_record(&data[cursor..cursor + USING_OBJECT_SAVEGAME_SIZE])?;
            staged.push(rec);
            cursor += USING_OBJECT_SAVEGAME_SIZE;
        }

        let num_items = host.num_game_items();
        for rec in staged {
            if num_items <= rec.item.id {
                continue;
            }
            if let Some(model_frame_id) =
                host.open_loaded_weapon_model(rec.item.id, rec.pos, rec.rot, "load_wpn")
            {
                let mut obj = UsingObject::new();
                obj.pos = rec.pos;
                obj.radius_sq = rec.radius_sq;
                obj.matrix = None;
                obj.flags = USINGF_DELETE | USINGF_FRAME;
                obj.actor_id = None;
                obj.frame_id = Some(model_frame_id);
                obj.item = rec.item;
                let assigned_id = self.add_object(obj);
                if let Some(inserted) = self.objects.last_mut() {
                    if inserted.object_id == assigned_id {
                        inserted.item.using_object_id = assigned_id;
                    }
                }
                self.events.push(UsingObjectEvent::CreatedLoadWeaponModel {
                    frame_id: model_frame_id,
                    item_id: rec.item.id,
                    name: "load_wpn".to_string(),
                });
            } else {
                self.events.push(UsingObjectEvent::FailedLoadWeaponModel {
                    item_id: rec.item.id,
                });
            }
        }

        Ok(cursor)
    }
}

fn write_using_save_record(rec: &UsingObjectSaveRecord, out: &mut Vec<u8>) {
    out.extend_from_slice(&rec.item.id.to_le_bytes());
    out.extend_from_slice(&rec.item.clip_out.to_le_bytes());
    out.extend_from_slice(&rec.item.ammo_loaded.to_le_bytes());
    out.extend_from_slice(&rec.item.ammo_spare.to_le_bytes());
    out.extend_from_slice(&rec.item.using_object_id.to_le_bytes());
    out.extend_from_slice(&rec.pos.x.to_le_bytes());
    out.extend_from_slice(&rec.pos.y.to_le_bytes());
    out.extend_from_slice(&rec.pos.z.to_le_bytes());
    out.extend_from_slice(&rec.rot.s.to_le_bytes());
    out.extend_from_slice(&rec.rot.x.to_le_bytes());
    out.extend_from_slice(&rec.rot.y.to_le_bytes());
    out.extend_from_slice(&rec.rot.z.to_le_bytes());
    out.extend_from_slice(&rec.radius_sq.to_le_bytes());
}

fn read_f32_le(bytes: &[u8]) -> Result<f32, SaveGameError> {
    let val = f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    if !val.is_finite() {
        return Err(SaveGameError::NonFiniteFloat);
    }
    Ok(val)
}

fn read_using_save_record(bytes: &[u8]) -> Result<UsingObjectSaveRecord, SaveGameError> {
    let item = GameItem {
        id: u16::from_le_bytes([bytes[0], bytes[1]]),
        clip_out: u16::from_le_bytes([bytes[2], bytes[3]]),
        ammo_loaded: i32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]),
        ammo_spare: i32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]),
        using_object_id: u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]),
    };
    let pos = Vec3::new(
        read_f32_le(&bytes[16..20])?,
        read_f32_le(&bytes[20..24])?,
        read_f32_le(&bytes[24..28])?,
    );
    let rot = Quat::new(
        read_f32_le(&bytes[28..32])?,
        read_f32_le(&bytes[32..36])?,
        read_f32_le(&bytes[36..40])?,
        read_f32_le(&bytes[40..44])?,
    );
    let radius_sq = read_f32_le(&bytes[44..48])?;
    Ok(UsingObjectSaveRecord {
        item,
        pos,
        rot,
        radius_sq,
    })
}

// ============================================================================
// Part 2: C_pumper (`game/actors/C_pumper.h`, `C_pumper.cpp`) -- 14 functions
// ============================================================================

#[derive(Debug, Clone, PartialEq)]
pub struct WebNode {
    pub id: i32,
    pub pos: Vec3,
    pub flags: u16,
    pub conns: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct PumperSoundSlot {
    pub on: bool,
    pub looped: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PumperCarState {
    pub car_id: u32,
    pub pos: Vec3,
    pub matrix: Mat4,
    pub tank_size: f32,
    pub tank_fuel: f32,
    pub engine_on: bool,
    pub locked: bool,
    pub driver_actor_type: i32,
    pub driver_controls_locked: bool,
}

impl Default for PumperCarState {
    fn default() -> Self {
        Self {
            car_id: 0,
            pos: Vec3::ZERO,
            matrix: Mat4::IDENTITY,
            tank_size: 40.0,
            tank_fuel: 10.0,
            engine_on: false,
            locked: true,
            driver_actor_type: ACTOR_PLAYER,
            driver_controls_locked: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PumperCollisionInput {
    pub actor_id: Option<u32>,
    pub v1: Vec3,
    pub v2: Vec3,
    pub v3: Vec3,
    pub force: f32,
    pub frame_id: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PumperHitInput {
    pub hit_type: i32,
    pub v1: Vec3,
    pub v2: Vec3,
    pub v3: Vec3,
    pub damage: f32,
    pub actor_id: Option<u32>,
    pub part: u32,
    pub frame_id: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PumperEvent {
    DonOcasCollision {
        actor_id: Option<u32>,
        panic_model_id: u32,
        force: f32,
    },
    DonOcasHit {
        hit_type: i32,
        actor_id: Option<u32>,
        panic_model_id: u32,
        damage: f32,
    },
    CameraPopMode(bool),
    CameraSetCar(u32),
    CarReset(u32),
    HadiceResetAnim,
    DabingSpeak {
        channel: i32,
        model_frame_id: u32,
        speech_id: i32,
    },
    DestroyParticle(i32),
    SpawnPanicPedestrian {
        model_id: u32,
        pos: Vec3,
        rot: Quat,
    },
    DynCollErase(u32),
    ReleaseSounds,
    Ground,
}

/// Environment state mutated by `Pumper` methods.
#[derive(Debug, Clone, Default)]
pub struct PumperWorld {
    pub web_nodes: Vec<WebNode>,
    pub car: Option<PumperCarState>,
    pub score: i32,
    pub player_frame_id: u32,
    pub next_dabing_channel: i32,
    pub next_model_id: u32,
    pub rng: DeterministicRng,
    pub events: Vec<PumperEvent>,
}

impl PumperWorld {
    pub fn new() -> Self {
        Self {
            web_nodes: Vec::new(),
            car: None,
            score: 1000,
            player_frame_id: 1,
            next_dabing_channel: 1,
            next_model_id: 100,
            rng: DeterministicRng::new(1),
            events: Vec::new(),
        }
    }

    fn alloc_dabing_channel(&mut self) -> i32 {
        let ch = self.next_dabing_channel;
        self.next_dabing_channel = self.next_dabing_channel.saturating_add(1);
        ch
    }

    fn alloc_model_id(&mut self) -> u32 {
        let id = self.next_model_id.max(1);
        self.next_model_id = id.saturating_add(1);
        id
    }
}

/// Mirrors `C_pumper` (`game/actors/C_pumper.h:140`).
#[derive(Debug, Clone)]
pub struct Pumper {
    pub actor_type: i32,
    pub frame_id: u32,
    pub frame_on: bool,
    pub pos: Vec3,
    pub dir: Vec3,
    pub rot: Quat,
    pub walk_speed: f32,
    pub unknown_74: f32,
    pub home_node_id: i32,
    pub pump_node_id: i32,
    pub id: i32,
    pub dabing_id: i32,
    pub sound_ids: [i32; PUMPER_NUM_SOUNDS],
    pub cigaro_particle: i32,
    pub breath_particle: i32,
    pub xcigaro_particle: i32,
    pub sounds: [Option<PumperSoundSlot>; PUMPER_NUM_SOUNDS],
    pub state: i32,
    pub anim: u32,
    pub next_anim: u32,
    pub anim_once: bool,
    pub anim_use_track: bool,
    pub node: Option<usize>,
    pub last_node: Option<usize>,
    pub colls: [Option<u32>; 2],
    pub dabing_channel: i32,
    pub has_hadice: bool,
    pub cigaro_on: Option<bool>,
    pub cigaro_box_on: Option<bool>,
    pub xcigaro_on: Option<bool>,
    pub xcigaro_box_on: Option<bool>,
    pub car_id: Option<u32>,
    pub pump_time: u32,
    pub fuel_rate: f32,
    pub pumping: bool,
    pub wait_timer: Timer,
    pub repeats: u8,
}

impl Default for Pumper {
    fn default() -> Self {
        Self::new()
    }
}

impl Pumper {
    pub fn new() -> Self {
        let mut sound_ids = [0; PUMPER_NUM_SOUNDS];
        for (i, slot) in sound_ids.iter_mut().enumerate() {
            *slot = PUMPER_SOUND_FIRST + i as i32;
        }
        sound_ids[0] = PUMPER_SOUND_FIRST_ID;
        let mut wait_timer = Timer::default();
        wait_timer.reset(0);
        Self {
            actor_type: ACTOR_PUMPER,
            frame_id: 10,
            frame_on: true,
            pos: Vec3::ZERO,
            dir: Vec3::new(0.0, 0.0, 1.0),
            rot: Quat::IDENTITY,
            walk_speed: 2.0,
            unknown_74: 0.5,
            home_node_id: 666,
            pump_node_id: 667,
            id: 0,
            dabing_id: 301_004,
            sound_ids,
            cigaro_particle: -1,
            breath_particle: -1,
            xcigaro_particle: -1,
            sounds: [None, None, None, None, None, None],
            state: PUMPER_STATE_IDLE,
            anim: ANIM_BREATH01A,
            next_anim: ANIM_BREATH01A,
            anim_once: true,
            anim_use_track: false,
            node: None,
            last_node: None,
            colls: [None, None],
            dabing_channel: 0,
            has_hadice: false,
            cigaro_on: None,
            cigaro_box_on: None,
            xcigaro_on: None,
            xcigaro_box_on: None,
            car_id: None,
            pump_time: 1000,
            fuel_rate: 0.0,
            pumping: false,
            wait_timer,
            repeats: 0,
        }
    }

    /// Port of `C_pumper::~C_pumper` (`Game.exe` `0x0047c700`).
    pub fn destroy(&mut self) {
        self.sounds = [None, None, None, None, None, None];
        self.colls = [None, None];
        self.car_id = None;
        self.node = None;
        self.last_node = None;
        self.pumping = false;
    }

    /// Port of `C_pumper::Collision` (`Game.exe` `0x0047e940`).
    pub fn collision(&mut self, input: &PumperCollisionInput, world: &mut PumperWorld) -> bool {
        if self.state == PUMPER_STATE_PANIC
            || self.is_pumping()
            || (input.actor_id.is_some() && input.actor_id == self.car_id)
        {
            return false;
        }
        self.state = PUMPER_STATE_PANIC;
        if let Some(panic_model_id) = self.pumper_panic(world) {
            world.events.push(PumperEvent::DonOcasCollision {
                actor_id: input.actor_id,
                panic_model_id,
                force: input.force,
            });
        }
        true
    }

    /// Port of `C_pumper::Hit` (`Game.exe` `0x0047e9c0`).
    pub fn hit(&mut self, input: &PumperHitInput, world: &mut PumperWorld) -> bool {
        if self.state == PUMPER_STATE_PANIC || self.is_pumping() {
            return false;
        }
        self.state = PUMPER_STATE_PANIC;
        if let Some(panic_model_id) = self.pumper_panic(world) {
            world.events.push(PumperEvent::DonOcasHit {
                hit_type: input.hit_type,
                actor_id: input.actor_id,
                panic_model_id,
                damage: input.damage,
            });
        }
        true
    }

    /// Port of `C_pumper::AI_walk` (`Game.exe` `0x0047f170`).
    pub fn ai_walk(&mut self, time: u32, world: &mut PumperWorld) {
        let node_idx = match self.node {
            Some(idx) if idx < world.web_nodes.len() => idx,
            _ => return,
        };
        let mut target = world.web_nodes[node_idx].pos;
        target.y = 0.0;
        let mut from = self.pos;
        from.y = 0.0;

        if self.ai_turn(time, target) {
            self.next_anim = ANIM_WALK1;
            self.anim_once = false;
            self.anim_use_track = false;
            let mut to_node = target.sub(from);
            let dt = (time as f32) * 0.001;
            let speed = if self.walk_speed.is_finite() {
                self.walk_speed.max(0.0)
            } else {
                0.0
            };
            let step = dt * speed;
            if step >= to_node.magnitude() {
                self.pos.x = target.x;
                self.pos.z = target.z;
                self.choose_next_action(world);
                return;
            }
            to_node.normalize();
            let delta = to_node.scale(step);
            self.pos = self.pos.add(delta);
        }
    }

    /// Port of `C_pumper::AI_turn` (`Game.exe` `0x0047f3e0`).
    pub fn ai_turn(&mut self, time: u32, target: Vec3) -> bool {
        let mut to_target = target.sub(self.pos);
        to_target.y = 0.0;
        let mut facing = true;
        let mut cur = self.dir;
        cur.y = 0.0;

        let angle = angle_to_2(to_target.x, to_target.z, cur.x, cur.z);
        if angle > FRAC_PI_4 {
            self.next_anim = ANIM_LEFT1;
            self.anim_once = false;
            self.anim_use_track = false;
            facing = false;
        }
        if angle < -FRAC_PI_4 {
            self.next_anim = ANIM_RIGHT1;
            self.anim_once = false;
            self.anim_use_track = false;
            facing = false;
        }
        let step = (if angle > 0.0 { -1.0 } else { 1.0 }) * ((time as f32) * 0.001);
        if step.abs() > angle.abs() {
            self.dir = to_target;
        } else {
            rotate_dir(&mut cur, step);
            self.dir = cur;
        }
        facing
    }

    /// Port of `C_pumper::ChooseNextAction` (`Game.exe` `0x0047f950`).
    pub fn choose_next_action(&mut self, world: &mut PumperWorld) {
        match self.state {
            PUMPER_STATE_IDLE => {
                if world.rng.rnd(2) != 0 {
                    self.state = PUMPER_STATE_NUDA_WAIT;
                    self.anim_once = false;
                    self.anim_use_track = false;
                    self.repeats = (world.rng.rnd(3) + 1) as u8;
                    self.wait_timer.reset((world.rng.rnd(3000) + 1000) as u32);
                    self.next_anim = PUMPER_ANIM_NUDA_STATIV;
                } else {
                    self.state = PUMPER_STATE_SMOKE_LIGHT;
                    self.anim_once = false;
                    self.anim_use_track = false;
                    self.repeats = (world.rng.rnd(3) + 3) as u8;
                    self.wait_timer.reset(world.rng.rnd(400) as u32);
                    self.next_anim = PUMPER_ANIM_KURAK_ZAPALENI;
                }
            }
            PUMPER_STATE_NUDA_WAIT => {
                if self.repeats > 0 {
                    self.repeats -= 1;
                    self.state = PUMPER_STATE_NUDA_PLAY;
                    self.anim_once = true;
                    match world.rng.rnd(3) {
                        0 => {
                            self.anim_use_track = true;
                            self.next_anim = PUMPER_ANIM_NUDA01;
                        }
                        1 => {
                            self.anim_use_track = true;
                            self.next_anim = PUMPER_ANIM_NUDA02;
                        }
                        _ => {
                            self.anim_use_track = false;
                            self.next_anim = PUMPER_ANIM_NUDA03;
                        }
                    }
                } else {
                    self.transition_to_stand(world);
                }
            }
            PUMPER_STATE_SMOKE_LOOP => {
                self.anim_use_track = false;
                if self.repeats == 0 {
                    self.state = PUMPER_STATE_SMOKE_TOSS;
                    self.anim_once = false;
                    self.next_anim = PUMPER_ANIM_KURAK_ZAHOZENI;
                } else {
                    self.repeats -= 1;
                    self.state = PUMPER_STATE_SMOKE_PUFF;
                    self.anim_once = true;
                    self.next_anim = PUMPER_ANIM_KURAK_POTAHNUTI;
                }
            }
            PUMPER_STATE_NUDA_PLAY => {
                self.state = PUMPER_STATE_NUDA_WAIT;
                self.anim_once = false;
                self.anim_use_track = false;
                self.wait_timer.reset((world.rng.rnd(3000) + 1000) as u32);
                self.next_anim = PUMPER_ANIM_NUDA_STATIV;
            }
            PUMPER_STATE_SMOKE_PUFF | PUMPER_STATE_SMOKE_LIGHT => {
                self.state = PUMPER_STATE_SMOKE_LOOP;
                self.anim_once = false;
                self.anim_use_track = false;
                self.wait_timer.reset(7500);
                self.next_anim = PUMPER_ANIM_KURAK_LOOP;
            }
            PUMPER_STATE_SMOKE_TOSS => {
                self.transition_to_stand(world);
            }
            PUMPER_STATE_WALK => {
                let current_node_id = self
                    .node
                    .and_then(|idx| world.web_nodes.get(idx))
                    .map(|n| n.id);
                if current_node_id == Some(self.pump_node_id) {
                    self.state = PUMPER_STATE_AT_PUMP;
                    self.anim_once = false;
                    self.anim_use_track = false;
                    self.next_anim = ANIM_BREATH01A;
                } else if current_node_id == Some(self.home_node_id) {
                    self.state = PUMPER_STATE_IDLE;
                    self.anim_once = false;
                    self.anim_use_track = false;
                    self.next_anim = ANIM_BREATH01A;
                    world.events.push(PumperEvent::CameraPopMode(false));
                    std::mem::swap(&mut self.last_node, &mut self.node);
                    if let (Some(n_idx), Some(l_idx)) = (self.node, self.last_node) {
                        if let (Some(n), Some(l)) =
                            (world.web_nodes.get(n_idx), world.web_nodes.get(l_idx))
                        {
                            self.dir = n.pos.sub(l.pos);
                        }
                    }
                    if let Some(cid) = self.car_id {
                        if let Some(car) = world.car.as_mut().filter(|c| c.car_id == cid) {
                            let right = car.matrix.right_axis().normalized();
                            car.pos = car.pos.add(right);
                            world.events.push(PumperEvent::CarReset(cid));
                            world.events.push(PumperEvent::CameraSetCar(cid));
                            car.engine_on = true;
                            car.locked = false;
                            if car.driver_actor_type == ACTOR_PLAYER {
                                car.driver_controls_locked = false;
                            }
                        }
                    }
                    self.car_id = None;
                    world.events.push(PumperEvent::Ground);
                } else {
                    self.next_node(&world.web_nodes);
                }
            }
            PUMPER_STATE_AT_PUMP => {
                self.state = PUMPER_STATE_PUMP;
                self.next_anim = ANIM_PUMPAR;
                self.anim_once = true;
                self.anim_use_track = false;
                if let Some(car) = world.car.as_ref().filter(|c| Some(c.car_id) == self.car_id) {
                    let denom = self.pump_time.max(1) as f32;
                    let delta_fuel = car.tank_size - car.tank_fuel;
                    self.fuel_rate = safe_ratio(delta_fuel, denom);
                }
                if self.has_hadice {
                    world.events.push(PumperEvent::HadiceResetAnim);
                }
            }
            PUMPER_STATE_PUMP => {
                self.state = PUMPER_STATE_TURN;
                self.anim_once = false;
                self.anim_use_track = true;
                self.next_anim = PUMPER_ANIM_TURN1;
            }
            PUMPER_STATE_TALK_PREPARE => {
                self.state = PUMPER_STATE_TALK;
                self.next_anim = ANIM_BREATH01A;
                self.anim_once = false;
                self.anim_use_track = false;
                self.dabing_channel = world.alloc_dabing_channel();
                world.events.push(PumperEvent::DabingSpeak {
                    channel: self.dabing_channel,
                    model_frame_id: self.frame_id,
                    speech_id: self.dabing_id,
                });
            }
            PUMPER_STATE_START => {
                self.state = PUMPER_STATE_PLAYER_TALK;
                self.dabing_channel = world.alloc_dabing_channel();
                world.events.push(PumperEvent::DabingSpeak {
                    channel: self.dabing_channel,
                    model_frame_id: world.player_frame_id,
                    speech_id: PUMPER_SPEECH_PLAYER_START,
                });
            }
            PUMPER_STATE_PLAYER_TALK => {
                self.state = PUMPER_STATE_WALK;
            }
            PUMPER_STATE_TALK => {
                self.state = PUMPER_STATE_PLAYER_REPLY;
                self.dabing_channel = world.alloc_dabing_channel();
                world.events.push(PumperEvent::DabingSpeak {
                    channel: self.dabing_channel,
                    model_frame_id: world.player_frame_id,
                    speech_id: PUMPER_SPEECH_PLAYER_END,
                });
            }
            PUMPER_STATE_PLAYER_REPLY => {
                std::mem::swap(&mut self.last_node, &mut self.node);
                self.state = PUMPER_STATE_WALK;
                self.anim_once = false;
                self.anim_use_track = false;
            }
            PUMPER_STATE_TURN => {
                self.state = PUMPER_STATE_TALK_PREPARE;
                self.next_anim = ANIM_BREATH01A;
                self.anim_once = false;
                self.anim_use_track = false;
            }
            _ => {}
        }
    }

    fn transition_to_stand(&mut self, world: &mut PumperWorld) {
        self.state = PUMPER_STATE_IDLE;
        self.anim_once = false;
        self.anim_use_track = false;
        self.wait_timer.reset((world.rng.rnd(3000) + 1000) as u32);
        self.next_anim = ANIM_BREATH01A;
    }

    /// Port of `C_pumper::NextNode` (`Game.exe` `0x00480110`).
    pub fn next_node(&mut self, web_nodes: &[WebNode]) {
        let Some(cur_idx) = self.node else {
            return;
        };
        let Some(cur_node) = web_nodes.get(cur_idx) else {
            self.last_node = self.node;
            self.node = None;
            return;
        };
        let mut next: Option<usize> = None;
        for &conn_idx in cur_node.conns.iter().rev() {
            if let Some(candidate) = web_nodes.get(conn_idx) {
                if Some(conn_idx) != self.last_node && (candidate.flags & WEBF_WALK_AREA) != 0 {
                    next = Some(conn_idx);
                    break;
                }
            }
        }
        self.last_node = self.node;
        self.node = next;
    }

    /// Port of `C_pumper::StartPumpFuel` (`Game.exe` `0x00480da0`).
    pub fn start_pump_fuel(&mut self) {
        self.pumping = true;
        if let Some(slot) = self.sounds[PUMPER_SOUND_FUEL].as_mut() {
            slot.looped = true;
            slot.on = true;
        }
    }

    /// Port of `C_pumper::EndPumpFuel` (`Game.exe` `0x00480dd0`).
    pub fn end_pump_fuel(&mut self, world: &mut PumperWorld) {
        self.pumping = false;
        if let Some(cid) = self.car_id {
            if let Some(car) = world.car.as_mut().filter(|c| c.car_id == cid) {
                car.tank_fuel = car.tank_size;
            }
            world.score = world.score.saturating_sub(PUMPER_FUEL_PRICE);
        }
        self.play_sound(PUMPER_SOUND_FUEL, false);
    }

    /// Port of `C_pumper::PumperPanic` (`Game.exe` `0x00480fd0`).
    pub fn pumper_panic(&mut self, world: &mut PumperWorld) -> Option<u32> {
        if self.is_pumping() {
            return None;
        }
        self.state = PUMPER_STATE_PANIC;
        if let Some(on) = self.cigaro_on.as_mut() {
            *on = false;
        }
        if let Some(on) = self.cigaro_box_on.as_mut() {
            *on = false;
        }
        if let Some(on) = self.xcigaro_on.as_mut() {
            *on = false;
        }
        if let Some(on) = self.xcigaro_box_on.as_mut() {
            *on = false;
        }
        if self.cigaro_particle != -1 {
            world
                .events
                .push(PumperEvent::DestroyParticle(self.cigaro_particle));
            self.cigaro_particle = -1;
        }
        if self.breath_particle != -1 {
            world
                .events
                .push(PumperEvent::DestroyParticle(self.breath_particle));
            self.breath_particle = -1;
        }
        if self.xcigaro_particle != -1 {
            world
                .events
                .push(PumperEvent::DestroyParticle(self.xcigaro_particle));
            self.xcigaro_particle = -1;
        }

        let panic_model_id = world.alloc_model_id();
        world.events.push(PumperEvent::SpawnPanicPedestrian {
            model_id: panic_model_id,
            pos: self.pos,
            rot: self.rot,
        });
        self.frame_on = false;
        self.release_colls(world);
        self.sounds = [None, None, None, None, None, None];
        world.events.push(PumperEvent::ReleaseSounds);
        Some(panic_model_id)
    }

    /// Port of `C_pumper::PlaySoundA` (`Game.exe` `0x00481770`).
    pub fn play_sound(&mut self, index: usize, on: bool) {
        if index < PUMPER_NUM_SOUNDS {
            if let Some(slot) = self.sounds[index].as_mut() {
                slot.on = on;
            }
        }
    }

    /// Port of `C_pumper::ReleaseColls` (`Game.exe` `0x004817a0`).
    pub fn release_colls(&mut self, world: &mut PumperWorld) {
        for coll in &mut self.colls {
            if let Some(cid) = coll.take() {
                world.events.push(PumperEvent::DynCollErase(cid));
            }
        }
    }

    /// Port of `C_pumper::IsPumping` (`Game.exe` `0x00481810`).
    pub fn is_pumping(&self) -> bool {
        matches!(
            self.state,
            PUMPER_STATE_WALK
                | PUMPER_STATE_TURN
                | PUMPER_STATE_UNKNOWN_3
                | PUMPER_STATE_TALK_PREPARE
                | PUMPER_STATE_PUMP
                | PUMPER_STATE_TALK
                | PUMPER_STATE_START
                | PUMPER_STATE_PLAYER_TALK
                | PUMPER_STATE_PLAYER_REPLY
                | PUMPER_STATE_AT_PUMP
        )
    }

    /// Port of `C_pumper::IsInPanic` (`Game.exe` `0x00481830`).
    pub fn is_in_panic(&self) -> bool {
        self.state == PUMPER_STATE_PANIC
    }
}

// ============================================================================
// Part 3: C_player (`game/actors/C_player.h`, `C_player.cpp`) -- 13 functions
// ============================================================================

#[derive(Debug, Clone, PartialEq)]
pub struct FrameNode {
    pub id: u32,
    pub name: String,
    pub frame_type: u32,
    pub visual_type: u32,
    pub transparency: f32,
    pub on: bool,
    pub children: Vec<FrameNode>,
}

impl FrameNode {
    pub fn new(id: u32, name: &str, frame_type: u32, visual_type: u32) -> Self {
        Self {
            id,
            name: name.to_string(),
            frame_type,
            visual_type,
            transparency: 1.0,
            on: true,
            children: Vec::new(),
        }
    }

    pub fn find_child_by_name(&self, name: &str, depth: usize) -> Option<&FrameNode> {
        if depth >= MAX_FRAME_TREE_DEPTH {
            return None;
        }
        for child in &self.children {
            if child.name == name {
                return Some(child);
            }
            if let Some(found) = child.find_child_by_name(name, depth + 1) {
                return Some(found);
            }
        }
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerSettings {
    pub aiming_sensitivity_x: f32,
    pub aiming_sensitivity_y: f32,
    pub aiming_speed_x: f32,
    pub mouse_inverted: bool,
    pub side_roll: bool,
}

impl Default for PlayerSettings {
    fn default() -> Self {
        Self {
            aiming_sensitivity_x: 1.0,
            aiming_sensitivity_y: 1.0,
            aiming_speed_x: 1.0,
            mouse_inverted: false,
            side_roll: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct HornSoundState {
    pub sound_id: u32,
    pub pos: Vec3,
    pub volume: f32,
    pub out_vol: f32,
    pub looped: bool,
    pub sound_type: u32,
    pub cone_in: f32,
    pub cone_out: f32,
    pub range_near: f32,
    pub range_far: f32,
    pub on: bool,
}

/// Secondary car-control baselines kept when primary bindings override them (`C_player.cpp:56-64`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SecondaryDriveState {
    pub accelerate: f32,
    pub brake: f32,
    pub clutch: f32,
    pub steer_left: f32,
    pub steer_right: f32,
}

/// Car descriptor exposed to `C_player` driving and entry/hijack/steal logic.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerCarState {
    pub car_id: u32,
    pub actor_type: i32,
    pub subtype: i32,
    pub model_name: String,
    pub engine_on: bool,
    pub tank_fuel: f32,
    pub tank_size: f32,
    pub speed: f32,
    pub rotations: f32,
    pub max_rotations: f32,
    pub odometer: f32,
    pub gear: i32,
    pub auto_gearing: bool,
    pub speed_limit: f32,
    pub car_energy: f32,
    pub horn: bool,
    pub handbrake: bool,
    pub power: f32,
    pub brake: f32,
    pub steer: f32,
    pub clutch: f32,
    pub analog_steer: bool,
    pub analog_accelerate: bool,
    pub analog_brake: bool,
    pub analog_clutch: bool,
    pub is_police_car: bool,
    pub is_mafia_driven: bool,
    pub is_traffic_car: bool,
    pub must_steal: bool,
    pub has_driver_door: bool,
    pub seat_owner_actor_type: i32,
    pub seat_owner_human_type: u32,
    pub seat_owner_dead: bool,
    pub has_seat_owner: bool,
    pub steal_time_ms: i32,
    pub placement_pos: Vec3,
    pub placement_dir: Vec3,
    pub has_seat_property: bool,
    pub has_tck_placement: bool,
    pub body_col_dist: Option<f32>,
}

impl Default for PlayerCarState {
    fn default() -> Self {
        Self {
            car_id: 1,
            actor_type: ACTOR_CAR,
            subtype: 1,
            model_name: "bolt_v8".to_string(),
            engine_on: false,
            tank_fuel: 20.0,
            tank_size: 40.0,
            speed: 0.0,
            rotations: 800.0,
            max_rotations: 5000.0,
            odometer: 0.0,
            gear: 0,
            auto_gearing: true,
            speed_limit: 1000.0,
            car_energy: 1.0,
            horn: false,
            handbrake: false,
            power: 0.0,
            brake: 0.0,
            steer: 0.0,
            clutch: 1.0,
            analog_steer: false,
            analog_accelerate: false,
            analog_brake: false,
            analog_clutch: false,
            is_police_car: false,
            is_mafia_driven: false,
            is_traffic_car: false,
            must_steal: false,
            has_driver_door: true,
            seat_owner_actor_type: ACTOR_ENTITY,
            seat_owner_human_type: 0,
            seat_owner_dead: false,
            has_seat_owner: false,
            steal_time_ms: 5000,
            placement_pos: Vec3::ZERO,
            placement_dir: Vec3::new(0.0, 0.0, 1.0),
            has_seat_property: true,
            has_tck_placement: true,
            body_col_dist: None,
        }
    }
}

/// Ray hit result returned by the world collision query during player aiming.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AimRayHit {
    pub hit_pos: Vec3,
    pub is_dynamic_with_owner: bool,
    pub hierarchy_hit_dist: Option<f32>,
}

/// Outcome of `GM_ItemPickUp` executed by `Do_AB_OwnerNULL` or `Do_AB_OwnerCar`.
#[derive(Debug, Clone, Default)]
pub struct PickupMenuOutcome {
    pub result: u32,
    pub picked: Vec<GameItem>,
    pub dropped: Vec<GameItem>,
}

/// Outcome of `GM_Inventory` / `CycleUp` / `CycleDown`.
#[derive(Debug, Clone, Default)]
pub struct InventoryActionOutcome {
    pub new_right_hand_id: u16,
    pub dropped: Vec<GameItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WalkMoveCommand {
    FrontLeft(bool),
    FrontRight(bool),
    Front(bool),
    BackLeft,
    BackRight,
    Back,
    Left(bool),
    Right(bool),
}

#[derive(Debug, Clone, PartialEq)]
pub enum PlayerActionEvent {
    Breath,
    Move(WalkMoveCommand),
    Jump,
    ChangeWeapon {
        how: i32,
        dropped_any: bool,
    },
    ShowWeaponName,
    DropOutItems(usize),
    DropBox,
    DropDeadBody,
    Holster,
    WeaponDrop,
    DelExtendedAnim(f32),
    Shoot {
        active: bool,
        target: Option<Vec3>,
    },
    EmptyWeaponClick,
    IndicatorSetAimed,
    SetAmmo {
        ammo: u32,
        spare: i32,
    },
    SetSniperMode(bool),
    Reload,
    SetCrouched(bool),
    SetAimed(bool),
    Scream(i32),
    LookAround(i32),
    PlayerHornEvent,
    Tachometer {
        gear: i32,
        auto_gearing: bool,
        speed: f32,
        rpm_ratio: f32,
        fuel_ratio: f32,
        odometer: f32,
    },
    SetCarDamage(f32),
    EnableFreeLook {
        on: bool,
        smooth: bool,
    },
    ChangeWeaponModel,
    PickObject(Vec3),
    RemoveTemporaryActor(u32),
    PlayPickupSound {
        sound_id: u32,
        pos: Vec3,
    },
    UseDetector(u32),
    EntityEvent {
        actor_id: u32,
        event: u32,
    },
    MoveDeadBody(u32),
    UseActor {
        actor_id: u32,
        how: i32,
        seat: i32,
        as_driver: i32,
    },
    ThrowFromCar {
        car_id: u32,
        seat: i32,
    },
    PickUpBox(u32),
    BoxPlacementDel(u32),
    BoxPlacementRecompile,
    DropBoxAtDest {
        box_id: u32,
        dest_frame_id: u32,
    },
    TalkToPedestrian(u32),
    FollowEvent(i32),
    ClearAngryPolice,
    PumperStart {
        pumper_id: u32,
        car_id: u32,
    },
    PoliceCarStealNotify {
        car_id: u32,
    },
    PoliceCarStealState {
        stealing: bool,
        done: bool,
    },
    TrafficMoveAway(u32),
    StartStealAnim,
    PoseNullRotate,
    StartStealUnlockSound(u32),
    SetAlpha {
        frame_id: u32,
        alpha: f32,
    },
}

/// World/context struct used by `Player` methods without exceeding argument limits.
#[derive(Debug, Clone)]
pub struct PlayerWorld {
    pub game_time: u32,
    pub settings: PlayerSettings,
    pub camera_mode: u32,
    pub camera_pos: Vec3,
    pub camera_dir: Vec3,
    pub indicator_flags: u32,
    pub thief_indicator: f32,
    pub racing: bool,
    pub can_car_damage: bool,
    pub cheats: u32,
    pub police_active: bool,
    pub traffic_horn_timer: i32,
    pub num_game_items: u16,
    pub right_hand_id: u16,
    pub right_hand_flags: u32,
    pub ammo_loaded: u32,
    pub ammo_spare: i32,
    pub open_horn_sound_ok: bool,
    pub pickup_box_ok: bool,
    pub can_steal_models: HashSet<String>,
    pub actor_types: BTreeMap<u32, i32>,
    pub actor_frames: BTreeMap<u32, u32>,
    pub car_by_actor: BTreeMap<u32, PlayerCarState>,
    pub car_seat_by_using_obj: BTreeMap<u32, i32>,
    pub pumpers_can_pump: Vec<(u32, i32)>,
    pub ray_hits: Vec<Option<AimRayHit>>,
    pub ray_cursor: usize,
    pub ground_delta_y: f32,
    pub inventory_outcome: InventoryActionOutcome,
    pub cycle_up_outcome: InventoryActionOutcome,
    pub cycle_down_outcome: InventoryActionOutcome,
    pub pickup_outcome: PickupMenuOutcome,
    pub body_search_dropped: Vec<GameItem>,
    pub using_objects: UsingObjectManager,
    pub secondary_drive: SecondaryDriveState,
    pub rng: DeterministicRng,
    pub events: Vec<PlayerActionEvent>,
}

impl Default for PlayerWorld {
    fn default() -> Self {
        Self::new()
    }
}

impl PlayerWorld {
    pub fn new() -> Self {
        Self {
            game_time: 0,
            settings: PlayerSettings::default(),
            camera_mode: 1,
            camera_pos: Vec3::ZERO,
            camera_dir: Vec3::new(0.0, 0.0, 1.0),
            indicator_flags: 0,
            thief_indicator: 0.0,
            racing: false,
            can_car_damage: false,
            cheats: 0,
            police_active: true,
            traffic_horn_timer: 0,
            num_game_items: 40,
            right_hand_id: GAMEITEM_NONE,
            right_hand_flags: 0,
            ammo_loaded: 0,
            ammo_spare: 0,
            open_horn_sound_ok: true,
            pickup_box_ok: true,
            can_steal_models: HashSet::new(),
            actor_types: BTreeMap::new(),
            actor_frames: BTreeMap::new(),
            car_by_actor: BTreeMap::new(),
            car_seat_by_using_obj: BTreeMap::new(),
            pumpers_can_pump: Vec::new(),
            ray_hits: Vec::new(),
            ray_cursor: 0,
            ground_delta_y: 0.0,
            inventory_outcome: InventoryActionOutcome::default(),
            cycle_up_outcome: InventoryActionOutcome::default(),
            cycle_down_outcome: InventoryActionOutcome::default(),
            pickup_outcome: PickupMenuOutcome::default(),
            body_search_dropped: Vec::new(),
            using_objects: UsingObjectManager::new(),
            secondary_drive: SecondaryDriveState::default(),
            rng: DeterministicRng::new(1),
            events: Vec::new(),
        }
    }

    fn next_ray_hit(&mut self) -> Option<AimRayHit> {
        let hit = self.ray_hits.get(self.ray_cursor).copied().flatten();
        if self.ray_cursor < self.ray_hits.len() {
            self.ray_cursor += 1;
        }
        hit
    }

    fn add_ind_flags(&mut self, flags: u32) {
        self.indicator_flags |= flags;
    }

    fn remove_ind_flags(&mut self, flags: u32) {
        self.indicator_flags &= !flags;
    }
}

/// Mirrors `C_player` (`game/actors/C_player.h:38`).
#[derive(Debug, Clone)]
pub struct Player {
    // Base C_actor / C_human fields used by ported C_player methods
    pub actor_type: i32,
    pub voice_type: i32,
    pub max_properties: [f32; HUMAN_PROPERTY_COUNT],
    pub alive: bool,
    pub action_state: i32,
    pub action_time: i32,
    pub anim_id: u32,
    pub next_anim_id: u32,
    pub pos: Vec3,
    pub dir: Vec3,
    pub velocity: Vec3,
    pub velocity_ramp: f32,
    pub frame_on: bool,
    pub frame_parent_sector: Option<u32>,
    pub move_ratio: f32,
    pub tilt: f32,
    pub aimed: bool,
    pub crouching: bool,
    pub throw_swung: bool,
    pub throw_time: u32,
    pub throw_dir: Vec3,
    pub strike_anim_time: i32,
    pub strike_time: u32,
    pub loading_shells: bool,
    pub fire_action_end: bool,
    pub shot_frame_pos: Option<Vec3>,
    pub weapon_kind: i32,
    pub box_frame_id: Option<u32>,
    pub dead_body_frame_id: Option<u32>,
    pub weapon_model_on: Option<bool>,
    pub weapon_model2_on: Option<bool>,
    pub car_id: Option<u32>,
    pub car_actor_type: i32,
    pub seat: i32,
    pub no_fuel_car: Option<u32>,
    pub stealing_car: Option<u32>,
    pub steal_time: i32,
    pub steal_sound: i32,
    pub speed_limiter: bool,
    pub inventory_messages: bool,
    pub idle_anims: bool,
    pub ready: bool,

    // C_player-owned fields (`C_player.h:98-161`)
    pub primary_controls: u16,
    pub turn_last: f32,
    pub turn_idle: f32,
    pub turn_pending: f32,
    pub use_timer: Timer,
    pub alpha_base: Option<u32>,
    pub fade_alpha: f32,
    pub fade_target: f32,
    pub alpha_objects: Vec<u32>,
    pub recoil: f32,
    pub aim_time: i32,
    pub horn: bool,
    pub always_run: bool,
    pub controls_locked: bool,
    pub manual_gearing: bool,
    pub car_damage_time: i32,
    pub damage_car: Option<u32>,
    pub side_step_state: i32,
    pub side_step_time: u32,
    pub side_step_left: bool,
    pub shown_weapon: i32,
    pub menu_choice: bool,
    pub car_free_look: bool,
    pub horn_sound: Option<HornSoundState>,
    pub horn_time: u32,
}

impl Default for Player {
    fn default() -> Self {
        Self::new()
    }
}

impl Player {
    /// Port of `C_player::C_player` (`Game.exe` `0x0058f170`).
    pub fn new() -> Self {
        let mut max_properties = [0.0f32; HUMAN_PROPERTY_COUNT];
        max_properties[HUMAN_PROPERTY_ENERGY_HAND_L] = 40.0;
        max_properties[HUMAN_PROPERTY_ENERGY_HAND_R] = 40.0;
        max_properties[HUMAN_PROPERTY_ENERGY_LEG_L] = 40.0;
        max_properties[HUMAN_PROPERTY_ENERGY_LEG_R] = 40.0;
        max_properties[HUMAN_PROPERTY_ENERGY] = 200.0;
        max_properties[HUMAN_PROPERTY_SHOOTING] = 1.0;

        Self {
            actor_type: ACTOR_PLAYER,
            voice_type: HUMAN_VOICE_PLAYER,
            max_properties,
            alive: true,
            action_state: HUMAN_ACTION_STAND,
            action_time: -1,
            anim_id: 0,
            next_anim_id: ANIM_BREATH01A,
            pos: Vec3::ZERO,
            dir: Vec3::new(0.0, 0.0, 1.0),
            velocity: Vec3::ZERO,
            velocity_ramp: 0.0,
            frame_on: true,
            frame_parent_sector: None,
            move_ratio: 1.0,
            tilt: 0.5,
            aimed: false,
            crouching: false,
            throw_swung: false,
            throw_time: 0,
            throw_dir: Vec3::ZERO,
            strike_anim_time: -1,
            strike_time: 0,
            loading_shells: false,
            fire_action_end: true,
            shot_frame_pos: None,
            weapon_kind: WEAPON_KIND_FISTS,
            box_frame_id: None,
            dead_body_frame_id: None,
            weapon_model_on: None,
            weapon_model2_on: None,
            car_id: None,
            car_actor_type: 0,
            seat: 0,
            no_fuel_car: None,
            stealing_car: None,
            steal_time: 0,
            steal_sound: -1,
            speed_limiter: false,
            inventory_messages: false,
            idle_anims: false,
            ready: true,
            primary_controls: 0,
            turn_last: 0.0,
            turn_idle: 0.0,
            turn_pending: 0.0,
            use_timer: Timer::default(),
            alpha_base: None,
            fade_alpha: 1.0,
            fade_target: 1.0,
            alpha_objects: Vec::new(),
            recoil: 0.0,
            aim_time: 0,
            horn: false,
            always_run: false,
            controls_locked: false,
            manual_gearing: false,
            car_damage_time: -1,
            damage_car: None,
            side_step_state: 0,
            side_step_time: 0,
            side_step_left: false,
            shown_weapon: -1,
            menu_choice: false,
            car_free_look: false,
            horn_sound: None,
            horn_time: 0,
        }
    }

    /// Port of `C_player::`scalar deleting destructor'` (`Game.exe` `0x0058f200`).
    /// Calls destructor logic and returns `true` when `flags & 1 != 0` requests deallocation.
    pub fn scalar_deleting_destroy(&mut self, flags: u32) -> bool {
        self.destroy();
        (flags & 1) != 0
    }

    /// Port of `C_player::~C_player` (`Game.exe` `0x0058f220`).
    pub fn destroy(&mut self) {
        self.alpha_objects.clear();
        self.alpha_objects.shrink_to_fit();
        self.alpha_base = None;
        self.horn_sound = None;
        self.damage_car = None;
        self.car_id = None;
        self.stealing_car = None;
    }

    /// Port of `C_player::GameInit` (`Game.exe` `0x00594060`).
    pub fn game_init(&mut self, root_frame: &FrameNode) {
        self.primary_controls = 0xffff;
        self.turn_last = 0.0;
        self.turn_pending = 0.0;
        self.turn_idle = 0.0;
        self.always_run = true;
        self.horn = false;
        self.recoil = 0.0;
        self.aim_time = 0;
        self.controls_locked = false;
        self.steal_sound = -1;
        self.car_damage_time = -1;
        self.damage_car = None;
        self.side_step_state = 0;
        self.side_step_time = 0;
        self.shown_weapon = -1;
        self.car_free_look = false;
        self.manual_gearing = false;
        self.use_timer.reset(536);
        self.fade_alpha = 1.0;
        self.alpha_base = Self::find_alpha_base(root_frame);
        self.alpha_objects.clear();
        self.inventory_messages = true;
        self.horn_sound = None;
        self.horn_time = 0;
        self.idle_anims = true;
    }

    /// Port of `C_player::_intern_ChangeModel` (`Game.exe` `0x00595570`).
    pub fn intern_change_model(&mut self, root_frame: &FrameNode) {
        self.fade_alpha = 1.0;
        self.alpha_base = Self::find_alpha_base(root_frame);
        self.alpha_objects.clear();
    }

    fn find_alpha_base(root_frame: &FrameNode) -> Option<u32> {
        let base = root_frame.find_child_by_name("base", 0)?;
        if base.frame_type == FRAME_VISUAL
            && (base.visual_type == I3D_VISUAL_SINGLEMESH
                || base.visual_type == I3D_VISUAL_SINGLEMORPH)
        {
            Some(base.id)
        } else {
            None
        }
    }

    /// Port of `C_player::AddAlphaObject` (`Game.exe` `0x00595cb0`).
    pub fn add_alpha_object(&mut self, frame: &FrameNode, world: &mut PlayerWorld) {
        let mut visited = HashSet::new();
        Self::cb_alpha(frame, &mut self.alpha_objects, &mut visited, 0);
        if self.fade_alpha < 1.0 {
            self.emit_set_alpha(self.fade_alpha, world);
        }
    }

    fn cb_alpha(
        frame: &FrameNode,
        objects: &mut Vec<u32>,
        visited: &mut HashSet<u32>,
        depth: usize,
    ) {
        if depth >= MAX_FRAME_TREE_DEPTH || !visited.insert(frame.id) {
            return;
        }
        if frame.frame_type == FRAME_VISUAL
            && frame.visual_type == I3D_VISUAL_OBJECT
            && !objects.iter().rev().any(|&id| id == frame.id)
        {
            objects.push(frame.id);
        }
        for child in frame.children.iter().rev() {
            Self::cb_alpha(child, objects, visited, depth + 1);
        }
    }

    /// Port of `C_player::DelAlphaObject` (`Game.exe` `0x00595d70`).
    pub fn del_alpha_object(&mut self, frame: &FrameNode) {
        let mut visited = HashSet::new();
        Self::cb_del_alpha(frame, &mut self.alpha_objects, &mut visited, 0);
    }

    fn cb_del_alpha(
        frame: &FrameNode,
        objects: &mut Vec<u32>,
        visited: &mut HashSet<u32>,
        depth: usize,
    ) {
        if depth >= MAX_FRAME_TREE_DEPTH || !visited.insert(frame.id) {
            return;
        }
        for j in (0..objects.len()).rev() {
            if objects[j] == frame.id {
                objects.swap_remove(j);
                break;
            }
        }
        for child in frame.children.iter().rev() {
            Self::cb_del_alpha(child, objects, visited, depth + 1);
        }
    }

    fn emit_set_alpha(&self, alpha: f32, world: &mut PlayerWorld) {
        if let Some(base_id) = self.alpha_base {
            world.events.push(PlayerActionEvent::SetAlpha {
                frame_id: base_id,
                alpha,
            });
        }
        for &obj_id in self.alpha_objects.iter().rev() {
            world.events.push(PlayerActionEvent::SetAlpha {
                frame_id: obj_id,
                alpha,
            });
        }
    }

    /// Port of `C_player::AI_walk` (`Game.exe` `0x0058f4b0`).
    pub fn ai_walk(
        &mut self,
        time: u32,
        values: &[f32],
        pressed: &mut [f32],
        world: &mut PlayerWorld,
    ) {
        if self.use_timer.tick(time) {
            let mut d = self.dir.normalized().scale(0.8);
            d.y += 0.9;
            if world.using_objects.is_any_object_near(
                self.pos.add(d),
                self.dir,
                self.frame_parent_sector,
            ) {
                world.add_ind_flags(INDF_ACTION);
            } else {
                world.remove_ind_flags(INDF_ACTION);
            }
        }

        if self.throw_swung {
            let t = world.game_time.wrapping_sub(self.throw_time) as i32;
            if t > 400 {
                let held = (t - 400).min(1600);
                world.add_ind_flags(INDF_THIEF);
                world.thief_indicator = held as f32 / 1600.0;
            }
        }

        if !self.alive {
            return;
        }
        if self.action_state != HUMAN_ACTION_STAND
            && self.action_state != HUMAN_ACTION_WALK
            && self.action_state != HUMAN_ACTION_CAR
        {
            return;
        }

        let mut walk = !self.always_run;
        if control_val(values, CTRL_WALK) > 0.25
            || control_val(values, CTRL_WALK + CTRL_SECONDARY) > 0.25
        {
            walk = !walk;
        }
        let mut forward = control_val(values, CTRL_FORWARD) > 0.25
            || control_val(values, CTRL_FORWARD + CTRL_SECONDARY) > 0.25;
        let mut backward = control_val(values, CTRL_BACKWARD) > 0.25
            || control_val(values, CTRL_BACKWARD + CTRL_SECONDARY) > 0.25;
        let mut left = control_val(values, CTRL_LEFT) > 0.25
            || control_val(values, CTRL_LEFT + CTRL_SECONDARY) > 0.25;
        let mut right = control_val(values, CTRL_RIGHT) > 0.25
            || control_val(values, CTRL_RIGHT + CTRL_SECONDARY) > 0.25;
        if !walk && self.move_ratio < 0.5 {
            walk = true;
        }

        // Side-roll double-tap state machine (within 200 ms windows)
        let idle = !forward && !backward && !left && !right;
        let mut side = !forward && !backward && ((left && !right) || (!left && right));
        if side {
            if self.side_step_state > 0 {
                if (self.side_step_left && right) || (!self.side_step_left && left) {
                    side = false;
                    self.side_step_state = 0;
                }
            } else {
                self.side_step_left = left;
            }
        }
        if world.settings.side_roll {
            match self.side_step_state {
                0 => {
                    if side {
                        self.side_step_state = 1;
                        self.side_step_time = world.game_time;
                    }
                }
                1 => {
                    if idle {
                        let t = world.game_time;
                        self.side_step_state = if t.wrapping_sub(self.side_step_time) > 200 {
                            0
                        } else {
                            2
                        };
                        self.side_step_time = t;
                    } else if !side {
                        self.side_step_state = 0;
                        self.side_step_time = world.game_time;
                    }
                }
                2 => {
                    if side {
                        let t = world.game_time;
                        self.side_step_state = if t.wrapping_sub(self.side_step_time) > 200 {
                            0
                        } else {
                            3
                        };
                        self.side_step_time = t;
                        if self.side_step_state == 3
                            && control_val(pressed, CTRL_JUMP) < 0.25
                            && control_val(pressed, CTRL_JUMP + CTRL_SECONDARY) < 0.25
                        {
                            self.anim_id = if left { ANIM_STRAFL1 } else { ANIM_STRAFR1 };
                            if let Some(slot) = pressed.get_mut(CTRL_JUMP) {
                                *slot = 1.0;
                            }
                        }
                    } else if !idle {
                        self.side_step_state = 0;
                        self.side_step_time = world.game_time;
                    }
                }
                3 => {
                    if !side {
                        self.side_step_state = 0;
                    }
                }
                _ => self.side_step_state = 0,
            }
        } else {
            self.side_step_state = 0;
        }

        if right && left {
            left = false;
            right = false;
        }
        if forward && backward {
            backward = false;
            forward = false;
        }
        world.events.push(PlayerActionEvent::Breath);

        // Mouse tilt & horizontal turn
        let sens_y = if world.settings.aiming_sensitivity_y.is_finite() {
            world.settings.aiming_sensitivity_y
        } else {
            1.0
        };
        let mut y = sens_y * control_val(values, CTRL_AIM + CTRL_SECONDARY);
        if world.settings.mouse_inverted {
            y *= -1.0;
        }
        if world.camera_mode == CAMERA_CP_SNIPER {
            y *= 0.05;
        }
        self.tilt = (self.tilt + y).clamp(0.1, 0.85);

        let dt = (time as f32) * 0.001;
        let sens_x = if world.settings.aiming_sensitivity_x.is_finite() {
            world.settings.aiming_sensitivity_x
        } else {
            1.0
        };
        let mut x = sens_x * control_val(values, CTRL_AIM) * 5.0;
        if world.camera_mode == CAMERA_CP_SNIPER {
            x *= 0.05;
        }
        let mut turning = self.anim_id == ANIM_LEFT1 || self.anim_id == ANIM_RIGHT1;
        let ax = x.abs();
        if 5.0 * y.abs() > ax {
            turning = turning || ax > 0.04;
        } else {
            turning = turning || ax > 0.02;
        }
        if (x > 0.0 && self.turn_last < 0.0) || (x < 0.0 && self.turn_last > 0.0) {
            self.turn_pending = x;
        } else {
            self.turn_pending += x;
        }
        if x == 0.0 {
            self.turn_idle += dt;
        } else {
            self.turn_idle = 0.0;
            self.turn_last = x;
        }
        let mut turn = self.turn_pending;
        let speed_x = if world.settings.aiming_speed_x.is_finite() {
            world.settings.aiming_speed_x.max(0.0)
        } else {
            1.0
        };
        let max_turn = speed_x * dt * 40.0;
        if turn.abs() > max_turn {
            turn = if turn > 0.0 { max_turn } else { -max_turn };
        }
        self.turn_pending -= turn;
        let angle = -turn;
        if self.turn_idle < 0.12 {
            if turning {
                self.next_anim_id = if self.turn_last < 0.0 {
                    ANIM_LEFT1
                } else {
                    ANIM_RIGHT1
                };
            }
        } else {
            self.turn_pending = 0.0;
        }
        if angle != 0.0 && angle.is_finite() {
            let m = Mat4::rotation_y(angle);
            self.dir = self.dir.rotate_by_matrix(&m);
        }

        // Locomotion commands
        if forward {
            let cmd = if left {
                WalkMoveCommand::FrontLeft(!walk)
            } else if right {
                WalkMoveCommand::FrontRight(!walk)
            } else {
                WalkMoveCommand::Front(!walk)
            };
            world.events.push(PlayerActionEvent::Move(cmd));
        } else if backward {
            let cmd = if left {
                WalkMoveCommand::BackLeft
            } else if right {
                WalkMoveCommand::BackRight
            } else {
                WalkMoveCommand::Back
            };
            world.events.push(PlayerActionEvent::Move(cmd));
        } else if left {
            world
                .events
                .push(PlayerActionEvent::Move(WalkMoveCommand::Left(!walk)));
        } else if right {
            world
                .events
                .push(PlayerActionEvent::Move(WalkMoveCommand::Right(!walk)));
        }

        if control_val(pressed, CTRL_JUMP) > 0.25
            || control_val(pressed, CTRL_JUMP + CTRL_SECONDARY) > 0.25
        {
            world.events.push(PlayerActionEvent::Jump);
        }
        if control_val(values, CTRL_MAP) != 0.0 {
            world.add_ind_flags(INDF_MAP);
        } else {
            world.remove_ind_flags(INDF_MAP);
        }

        // Inventory, hide, drop, weapon cycle
        if control_val(pressed, CTRL_INVENTORY) > 0.25
            && self.box_frame_id.is_none()
            && self.dead_body_frame_id.is_none()
        {
            let prev_id = world.right_hand_id;
            let outcome = world.inventory_outcome.clone();
            world.right_hand_id = outcome.new_right_hand_id;
            if prev_id != world.right_hand_id {
                world.events.push(PlayerActionEvent::ChangeWeapon {
                    how: HUMAN_WEAPON_ON_OFF,
                    dropped_any: !outcome.dropped.is_empty(),
                });
            }
            world.events.push(PlayerActionEvent::ShowWeaponName);
            if !outcome.dropped.is_empty() {
                world
                    .events
                    .push(PlayerActionEvent::DropOutItems(outcome.dropped.len()));
            }
        }
        if control_val(pressed, CTRL_HIDE_WEAPON) > 0.25 {
            if self.box_frame_id.is_some() {
                world.events.push(PlayerActionEvent::DropBox);
            } else if self.dead_body_frame_id.is_some() {
                world.events.push(PlayerActionEvent::DropDeadBody);
            } else {
                world.events.push(PlayerActionEvent::Holster);
                world.events.push(PlayerActionEvent::ShowWeaponName);
            }
        }
        if control_val(pressed, CTRL_DROP_WEAPON) > 0.25 {
            if self.box_frame_id.is_some() {
                world.events.push(PlayerActionEvent::DropBox);
            } else if self.dead_body_frame_id.is_some() {
                world.events.push(PlayerActionEvent::DropDeadBody);
            } else {
                world.events.push(PlayerActionEvent::WeaponDrop);
                world.events.push(PlayerActionEvent::ShowWeaponName);
            }
        }
        if (control_val(pressed, CTRL_CYCLE_UP) > 0.25
            || control_val(pressed, CTRL_CYCLE_UP + CTRL_SECONDARY) > 0.25)
            && self.box_frame_id.is_none()
            && self.dead_body_frame_id.is_none()
        {
            let prev_id = world.right_hand_id;
            let outcome = world.cycle_up_outcome.clone();
            world.right_hand_id = outcome.new_right_hand_id;
            if prev_id != world.right_hand_id {
                world.events.push(PlayerActionEvent::ChangeWeapon {
                    how: HUMAN_WEAPON_ON_OFF,
                    dropped_any: !outcome.dropped.is_empty(),
                });
            }
            world.events.push(PlayerActionEvent::ShowWeaponName);
            if !outcome.dropped.is_empty() {
                world
                    .events
                    .push(PlayerActionEvent::DropOutItems(outcome.dropped.len()));
            }
        }
        if (control_val(pressed, CTRL_CYCLE_DOWN) > 0.25
            || control_val(pressed, CTRL_CYCLE_DOWN + CTRL_SECONDARY) > 0.25)
            && self.box_frame_id.is_none()
            && self.dead_body_frame_id.is_none()
        {
            let prev_id = world.right_hand_id;
            let outcome = world.cycle_down_outcome.clone();
            world.right_hand_id = outcome.new_right_hand_id;
            if prev_id != world.right_hand_id {
                world.events.push(PlayerActionEvent::ChangeWeapon {
                    how: HUMAN_WEAPON_ON_OFF,
                    dropped_any: !outcome.dropped.is_empty(),
                });
            }
            world.events.push(PlayerActionEvent::ShowWeaponName);
            if !outcome.dropped.is_empty() {
                world
                    .events
                    .push(PlayerActionEvent::DropOutItems(outcome.dropped.len()));
            }
        }

        // On-foot horn ("7b_zip.wav"), at most every 2000 ms
        if (control_val(pressed, CTRL_HORN) != 0.0
            || control_val(pressed, CTRL_HORN + CTRL_SECONDARY) != 0.0)
            && world.game_time.wrapping_sub(self.horn_time) > 2000
        {
            self.horn_time = world.game_time;
            if self.horn_sound.is_none() && world.open_horn_sound_ok {
                self.horn_sound = Some(HornSoundState {
                    sound_id: 1,
                    pos: Vec3::new(0.0, 1.5, 0.0),
                    volume: 1.0,
                    out_vol: 0.0,
                    looped: false,
                    sound_type: I3DSOUND_POINT,
                    cone_in: TAU,
                    cone_out: TAU,
                    range_near: 5.0,
                    range_far: 15.0,
                    on: false,
                });
            }
            if let Some(snd) = self.horn_sound.as_mut() {
                snd.on = true;
            }
        }

        // Fire
        if (control_val(values, CTRL_FIRE) > 0.25
            || control_val(values, CTRL_FIRE + CTRL_SECONDARY) > 0.25)
            && self.dead_body_frame_id.is_none()
            && self.box_frame_id.is_none()
            && self.alive
            && (self.action_state == HUMAN_ACTION_STAND
                || self.action_state == HUMAN_ACTION_WALK
                || self.action_state == HUMAN_ACTION_CAR)
        {
            match self.weapon_kind {
                WEAPON_KIND_PISTOL | WEAPON_KIND_RIFLE | WEAPON_KIND_SMG => {
                    if let Some(shot_pos) = self.shot_frame_pos {
                        if world.ammo_loaded > 0 {
                            if (world.indicator_flags & INDF_CROSSHAIR) == 0 {
                                world.events.push(PlayerActionEvent::IndicatorSetAimed);
                            }
                            self.loading_shells = false;
                            if self.fire_action_end {
                                world.events.push(PlayerActionEvent::DelExtendedAnim(4.0));
                                let hit_pos =
                                    Self::trace_camera_aim_walk(world, MAX_AIM_RAY_STEPS_WALK);
                                let target = if world.camera_mode == CAMERA_CP_SNIPER
                                    || (self.car_id.is_some()
                                        && self.car_actor_type == ACTOR_RAILWAY)
                                {
                                    shot_pos.add(world.camera_dir.scale(100.0))
                                } else {
                                    hit_pos
                                };
                                world.events.push(PlayerActionEvent::Shoot {
                                    active: true,
                                    target: Some(target),
                                });
                                world.events.push(PlayerActionEvent::SetAmmo {
                                    ammo: world.ammo_loaded,
                                    spare: world.ammo_spare,
                                });
                            }
                        } else {
                            world.events.push(PlayerActionEvent::EmptyWeaponClick);
                        }
                    } else if world.ammo_loaded == 0 {
                        world.events.push(PlayerActionEvent::EmptyWeaponClick);
                    }
                }
                WEAPON_KIND_THROWN => {
                    world.events.push(PlayerActionEvent::Shoot {
                        active: true,
                        target: Some(world.camera_dir),
                    });
                }
                WEAPON_KIND_FISTS
                | WEAPON_KIND_KNUCKLEDUSTER
                | WEAPON_KIND_KNIFE
                | WEAPON_KIND_BAT
                    if self.strike_anim_time < 0 =>
                {
                    world.events.push(PlayerActionEvent::Shoot {
                        active: true,
                        target: None,
                    });
                    let t = world.game_time.wrapping_sub(self.strike_time) as i32;
                    if t > 200 {
                        let held = (t - 200).min(300);
                        world.add_ind_flags(INDF_THIEF);
                        world.thief_indicator = held as f32 / 300.0;
                    }
                }
                _ => {}
            }
        } else {
            world.events.push(PlayerActionEvent::Shoot {
                active: false,
                target: None,
            });
            world.remove_ind_flags(INDF_THIEF);
        }

        if control_val(pressed, CTRL_SNIPER) > 0.25
            && self.box_frame_id.is_none()
            && self.dead_body_frame_id.is_none()
            && (world.right_hand_flags & ITEMF_SCOPE) != 0
        {
            world.events.push(PlayerActionEvent::SetSniperMode(
                world.camera_mode != CAMERA_CP_SNIPER,
            ));
        }
        if control_val(pressed, CTRL_RELOAD) > 0.25
            && self.box_frame_id.is_none()
            && self.dead_body_frame_id.is_none()
        {
            world.events.push(PlayerActionEvent::Reload);
        }
        if control_val(pressed, CTRL_TOGGLE_RUN) > 0.25 {
            self.always_run = !self.always_run;
        }
        let mut crouch = control_val(values, CTRL_CROUCH) > 0.25
            || control_val(values, CTRL_CROUCH + CTRL_SECONDARY) > 0.25;
        if self.car_id.is_some() && self.car_actor_type == ACTOR_CAR && self.seat == -1 {
            crouch = true;
        }
        self.crouching = crouch;
        world.events.push(PlayerActionEvent::SetCrouched(crouch));
        if crouch && !self.aimed {
            self.aimed = true;
            world.events.push(PlayerActionEvent::SetAimed(true));
        }
    }

    fn trace_camera_aim_walk(world: &mut PlayerWorld, max_steps: usize) -> Vec3 {
        let mut from = world.camera_pos;
        let mut dir = world.camera_dir.normalized().scale(100.0);
        let mut hit_pos = from.add(dir);
        for _ in 0..max_steps {
            let Some(hit) = world.next_ray_hit() else {
                hit_pos = from.add(dir);
                break;
            };
            hit_pos = hit.hit_pos;
            if !hit.is_dynamic_with_owner {
                break;
            }
            if let Some(dist) = hit.hierarchy_hit_dist {
                if dist.is_finite() {
                    hit_pos = from.add(dir.normalized().scale(dist));
                }
                break;
            }
            let rest = dir.magnitude() - hit_pos.sub(from).magnitude() - 0.5;
            if !rest.is_finite() || rest <= 0.0 {
                break;
            }
            dir.normalize();
            from = hit_pos.add(dir.scale(0.5));
            dir = dir.scale(rest);
        }
        hit_pos
    }

    fn trace_camera_aim_vehicle(world: &mut PlayerWorld, max_steps: usize) -> Vec3 {
        let mut pos = world.camera_pos;
        let mut dir = world.camera_dir.normalized().scale(100.0);
        let mut hit_pos = pos.add(dir);
        for _ in 0..max_steps {
            let Some(hit) = world.next_ray_hit() else {
                hit_pos = pos.add(dir);
                break;
            };
            hit_pos = hit.hit_pos;
            if !hit.is_dynamic_with_owner {
                break;
            }
            if hit.hierarchy_hit_dist.is_some() {
                break;
            }
            let len = dir.magnitude() - hit_pos.sub(pos).magnitude() - 0.5;
            if !len.is_finite() || len <= 0.0 {
                break;
            }
            dir.normalize();
            pos = hit_pos.add(dir.scale(0.5));
            dir = dir.scale(len);
        }
        hit_pos
    }

    /// Port of `C_player::AI_drive` (`Game.exe` `0x005917f0`).
    pub fn ai_drive(
        &mut self,
        _time: u32,
        values: &[f32],
        pressed: &[f32],
        world: &mut PlayerWorld,
    ) {
        if !self.ready {
            return;
        }
        let Some(cid) = self.car_id else {
            return;
        };
        let Some(mut car) = world.car_by_actor.get(&cid).cloned() else {
            return;
        };

        let mut accelerate = control_val(values, CTRL_ACCELERATE);
        let mut brake = control_val(values, CTRL_BRAKE);
        let mut steer_left = control_val(values, CTRL_STEER_LEFT);
        let mut steer_right = control_val(values, CTRL_STEER_RIGHT);
        let mut clutch = control_val(values, CTRL_CLUTCH);
        let accelerate2 = control_val(values, CTRL_ACCELERATE + CTRL_SECONDARY);
        let brake2 = control_val(values, CTRL_BRAKE + CTRL_SECONDARY);
        let steer_left2 = control_val(values, CTRL_STEER_LEFT + CTRL_SECONDARY);
        let steer_right2 = control_val(values, CTRL_STEER_RIGHT + CTRL_SECONDARY);
        let clutch2 = control_val(values, CTRL_CLUTCH + CTRL_SECONDARY);

        if !car.engine_on
            && (accelerate > 0.25 || accelerate2 > 0.25 || brake > 0.25 || brake2 > 0.25)
        {
            car.engine_on = true;
            if car.tank_fuel == 0.0 && self.no_fuel_car != Some(cid) {
                let voice = VOICE_NO_FUEL + world.rng.rnd(2);
                world.events.push(PlayerActionEvent::Scream(voice));
                self.no_fuel_car = Some(cid);
            }
        }

        // Primary vs secondary hysteresis for accelerate, brake, clutch, steering
        if accelerate != 0.0 {
            self.primary_controls |= PRIMARY_ACCELERATE;
            world.secondary_drive.accelerate = accelerate2;
        } else if (self.primary_controls & PRIMARY_ACCELERATE) != 0 {
            if (accelerate2 - world.secondary_drive.accelerate).abs() > 0.5 {
                self.primary_controls &= !PRIMARY_ACCELERATE;
            }
        } else {
            accelerate = accelerate2;
        }

        if brake != 0.0 {
            self.primary_controls |= PRIMARY_BRAKE;
            world.secondary_drive.brake = brake2;
        } else if (self.primary_controls & PRIMARY_BRAKE) != 0 {
            if (brake2 - world.secondary_drive.brake).abs() > 0.5 {
                self.primary_controls &= !PRIMARY_BRAKE;
            }
        } else {
            brake = brake2;
        }

        if clutch != 0.0 {
            self.primary_controls |= PRIMARY_CLUTCH;
            world.secondary_drive.clutch = clutch2;
        } else if (self.primary_controls & PRIMARY_CLUTCH) != 0 {
            if (clutch2 - world.secondary_drive.clutch).abs() > 0.5 {
                self.primary_controls &= !PRIMARY_CLUTCH;
            }
        } else {
            clutch = clutch2;
        }

        if steer_left == 0.0 && steer_right == 0.0 {
            if (self.primary_controls & PRIMARY_STEER) != 0 {
                if (steer_left2 - world.secondary_drive.steer_left).abs() > 0.5
                    || (steer_right2 - world.secondary_drive.steer_right).abs() > 0.5
                {
                    self.primary_controls &= !PRIMARY_STEER;
                }
            } else {
                steer_left = steer_left2;
                steer_right = steer_right2;
            }
        } else {
            self.primary_controls |= PRIMARY_STEER;
            world.secondary_drive.steer_left = steer_left2;
            world.secondary_drive.steer_right = steer_right2;
        }

        car.analog_steer = (self.primary_controls & PRIMARY_STEER) == 0;
        car.analog_accelerate = (self.primary_controls & PRIMARY_ACCELERATE) == 0;
        car.analog_brake = (self.primary_controls & PRIMARY_BRAKE) == 0;
        car.analog_clutch = (self.primary_controls & PRIMARY_CLUTCH) == 0;
        car.power = accelerate;
        car.brake = brake;
        car.steer = steer_right - steer_left;
        car.clutch = 1.0 - clutch;

        let look_left = control_val(values, CTRL_LOOK_LEFT) > 0.25
            || control_val(values, CTRL_LOOK_LEFT + CTRL_SECONDARY) > 0.25;
        let look_right = control_val(values, CTRL_LOOK_RIGHT) > 0.25
            || control_val(values, CTRL_LOOK_RIGHT + CTRL_SECONDARY) > 0.25;
        let look_dir = if look_right {
            if look_left {
                LOOK_BEHIND
            } else {
                LOOK_RIGHT
            }
        } else if look_left {
            LOOK_LEFT
        } else {
            LOOK_AHEAD
        };
        world.events.push(PlayerActionEvent::LookAround(look_dir));

        car.handbrake = control_val(values, CTRL_HANDBRAKE) != 0.0
            || control_val(values, CTRL_HANDBRAKE + CTRL_SECONDARY) != 0.0;
        if control_val(pressed, CTRL_GEAR_UP) != 0.0
            || control_val(pressed, CTRL_GEAR_UP + CTRL_SECONDARY) != 0.0
        {
            car.gear = car.gear.saturating_add(1);
        }
        if control_val(pressed, CTRL_GEAR_DOWN) != 0.0
            || control_val(pressed, CTRL_GEAR_DOWN + CTRL_SECONDARY) != 0.0
        {
            car.gear = car.gear.saturating_sub(1);
        }

        if self.horn {
            if control_val(values, CTRL_HORN) == 0.0
                && control_val(values, CTRL_HORN + CTRL_SECONDARY) == 0.0
            {
                self.horn = false;
                car.horn = false;
            }
        } else if control_val(values, CTRL_HORN) != 0.0
            || control_val(values, CTRL_HORN + CTRL_SECONDARY) != 0.0
        {
            self.horn = true;
            car.horn = true;
            world.traffic_horn_timer = world.traffic_horn_timer.saturating_add(1000).min(1000);
            world.events.push(PlayerActionEvent::PlayerHornEvent);
        }

        world.events.push(PlayerActionEvent::Tachometer {
            gear: car.gear,
            auto_gearing: car.auto_gearing,
            speed: car.speed,
            rpm_ratio: safe_ratio(car.rotations, car.max_rotations),
            fuel_ratio: safe_ratio(car.tank_fuel, car.tank_size),
            odometer: car.odometer,
        });
        if world.can_car_damage {
            world
                .events
                .push(PlayerActionEvent::SetCarDamage(1.0 - car.car_energy));
        }

        if control_val(pressed, CTRL_GEARING) > 0.25 {
            self.manual_gearing = !self.manual_gearing;
            car.auto_gearing = !self.manual_gearing;
        }
        if !world.racing
            && (control_val(pressed, CTRL_SPEED_LIMITER) > 0.25
                || control_val(pressed, CTRL_SPEED_LIMITER + CTRL_SECONDARY) > 0.25)
        {
            if car.speed_limit > 800.0 {
                car.speed_limit = 16.0;
                self.speed_limiter = true;
                world.add_ind_flags(INDF_SPEED_LIMITER);
            } else {
                car.speed_limit = 1000.0;
                self.speed_limiter = false;
                world.remove_ind_flags(INDF_SPEED_LIMITER);
            }
        }

        // Write updated car state back before weapon/aim actions
        world.car_by_actor.insert(cid, car);

        if control_val(values, CTRL_MAP) != 0.0 {
            world.add_ind_flags(INDF_MAP);
        } else {
            world.remove_ind_flags(INDF_MAP);
        }
        if control_val(pressed, CTRL_INVENTORY) > 0.25 && !world.racing {
            world.right_hand_id = world.inventory_outcome.new_right_hand_id;
            world.events.push(PlayerActionEvent::ChangeWeaponModel);
            world.events.push(PlayerActionEvent::ShowWeaponName);
            if self.aimed {
                self.aimed = false;
                world.events.push(PlayerActionEvent::SetAimed(false));
            }
        }
        if control_val(pressed, CTRL_CYCLE_UP) > 0.25
            || control_val(pressed, CTRL_CYCLE_UP + CTRL_SECONDARY) > 0.25
        {
            world.right_hand_id = world.cycle_up_outcome.new_right_hand_id;
            world.events.push(PlayerActionEvent::ChangeWeaponModel);
            world.events.push(PlayerActionEvent::ShowWeaponName);
            if self.aimed {
                self.aimed = false;
                world.events.push(PlayerActionEvent::SetAimed(false));
            }
        }
        if control_val(pressed, CTRL_CYCLE_DOWN) > 0.25
            || control_val(pressed, CTRL_CYCLE_DOWN + CTRL_SECONDARY) > 0.25
        {
            world.right_hand_id = world.cycle_down_outcome.new_right_hand_id;
            world.events.push(PlayerActionEvent::ChangeWeaponModel);
            world.events.push(PlayerActionEvent::ShowWeaponName);
            if self.aimed {
                self.aimed = false;
                world.events.push(PlayerActionEvent::SetAimed(false));
            }
        }
        if control_val(pressed, CTRL_HIDE_WEAPON) > 0.25 {
            world.events.push(PlayerActionEvent::Holster);
            world.events.push(PlayerActionEvent::ChangeWeaponModel);
            world.events.push(PlayerActionEvent::ShowWeaponName);
            if self.aimed {
                self.aimed = false;
                world.events.push(PlayerActionEvent::SetAimed(false));
            }
        }
        if control_val(pressed, CTRL_RELOAD) > 0.25 {
            world.events.push(PlayerActionEvent::Reload);
        }

        if control_val(values, CTRL_FIRE) <= 0.25
            && control_val(values, CTRL_FIRE + CTRL_SECONDARY) <= 0.25
        {
            world.events.push(PlayerActionEvent::Shoot {
                active: false,
                target: None,
            });
        } else {
            match self.weapon_kind {
                WEAPON_KIND_PISTOL => {
                    if self.shot_frame_pos.is_some() && self.fire_action_end {
                        let hit = Self::trace_camera_aim_vehicle(world, MAX_AIM_RAY_STEPS_VEHICLE);
                        world.events.push(PlayerActionEvent::Shoot {
                            active: true,
                            target: Some(hit),
                        });
                        self.aim_time = 300_000;
                        world.events.push(PlayerActionEvent::SetAmmo {
                            ammo: world.ammo_loaded,
                            spare: world.ammo_spare,
                        });
                    }
                }
                WEAPON_KIND_FISTS
                | WEAPON_KIND_RIFLE
                | WEAPON_KIND_SMG
                | WEAPON_KIND_THROWN
                | WEAPON_KIND_KNUCKLEDUSTER
                | WEAPON_KIND_KNIFE
                | WEAPON_KIND_BAT
                    if !world.racing && !self.aimed =>
                {
                    self.aim_time = 300_000;
                    self.aimed = true;
                    world.events.push(PlayerActionEvent::SetAimed(true));
                    world.events.push(PlayerActionEvent::EnableFreeLook {
                        on: true,
                        smooth: true,
                    });
                    self.car_free_look = true;
                }
                _ => {}
            }
        }

        if self.aimed {
            let dir = world.camera_dir.scale(100.0);
            let pos = world.camera_pos;
            self.throw_dir = match world.next_ray_hit() {
                Some(hit) => hit.hit_pos,
                None => pos.add(dir),
            };
        }
    }

    /// Port of `C_player::AI_car_fire` (`Game.exe` `0x00592b70`).
    pub fn ai_car_fire(
        &mut self,
        _time: u32,
        values: &[f32],
        pressed: &[f32],
        world: &mut PlayerWorld,
    ) {
        if !self.ready {
            return;
        }
        if control_val(values, CTRL_MAP) != 0.0 {
            world.add_ind_flags(INDF_MAP);
        } else {
            world.remove_ind_flags(INDF_MAP);
        }
        if control_val(pressed, CTRL_INVENTORY) > 0.25 && !world.racing {
            world.right_hand_id = world.inventory_outcome.new_right_hand_id;
            world.events.push(PlayerActionEvent::ChangeWeaponModel);
            world.events.push(PlayerActionEvent::ShowWeaponName);
            if self.aimed {
                self.aimed = false;
                world.events.push(PlayerActionEvent::SetAimed(false));
            }
        }
        if control_val(pressed, CTRL_CYCLE_UP) > 0.25
            || control_val(pressed, CTRL_CYCLE_UP + CTRL_SECONDARY) > 0.25
        {
            world.right_hand_id = world.cycle_up_outcome.new_right_hand_id;
            world.events.push(PlayerActionEvent::ChangeWeaponModel);
            world.events.push(PlayerActionEvent::ShowWeaponName);
            if self.aimed {
                self.aimed = false;
                world.events.push(PlayerActionEvent::SetAimed(false));
            }
        }
        if control_val(pressed, CTRL_CYCLE_DOWN) > 0.25
            || control_val(pressed, CTRL_CYCLE_DOWN + CTRL_SECONDARY) > 0.25
        {
            world.right_hand_id = world.cycle_down_outcome.new_right_hand_id;
            world.events.push(PlayerActionEvent::ChangeWeaponModel);
            world.events.push(PlayerActionEvent::ShowWeaponName);
            if self.aimed {
                self.aimed = false;
                world.events.push(PlayerActionEvent::SetAimed(false));
            }
        }
        if control_val(pressed, CTRL_HIDE_WEAPON) > 0.25 {
            world.events.push(PlayerActionEvent::Holster);
            world.events.push(PlayerActionEvent::ChangeWeaponModel);
            world.events.push(PlayerActionEvent::ShowWeaponName);
            if self.aimed {
                self.aimed = false;
                world.events.push(PlayerActionEvent::SetAimed(false));
            }
        }
        if control_val(pressed, CTRL_RELOAD) > 0.25 {
            world.events.push(PlayerActionEvent::Reload);
        }

        if control_val(values, CTRL_FIRE) > 0.25
            || control_val(values, CTRL_FIRE + CTRL_SECONDARY) > 0.25
        {
            match self.weapon_kind {
                WEAPON_KIND_PISTOL | WEAPON_KIND_SMG => {
                    if self.shot_frame_pos.is_some() && self.fire_action_end {
                        let hit = Self::trace_camera_aim_vehicle(world, MAX_AIM_RAY_STEPS_VEHICLE);
                        world.events.push(PlayerActionEvent::Shoot {
                            active: true,
                            target: Some(hit),
                        });
                        self.aim_time = 300_000;
                        world.events.push(PlayerActionEvent::SetAmmo {
                            ammo: world.ammo_loaded,
                            spare: world.ammo_spare,
                        });
                    }
                }
                WEAPON_KIND_FISTS
                | WEAPON_KIND_RIFLE
                | WEAPON_KIND_THROWN
                | WEAPON_KIND_KNUCKLEDUSTER
                | WEAPON_KIND_KNIFE
                | WEAPON_KIND_BAT
                    if !self.aimed =>
                {
                    self.aim_time = 300_000;
                    self.aimed = true;
                    world.events.push(PlayerActionEvent::SetAimed(true));
                    world.events.push(PlayerActionEvent::EnableFreeLook {
                        on: true,
                        smooth: true,
                    });
                    self.car_free_look = true;
                }
                _ => {}
            }
        } else {
            world.events.push(PlayerActionEvent::Shoot {
                active: false,
                target: None,
            });
        }

        if self.aimed {
            let dir = world.camera_dir.scale(100.0);
            let from = world.camera_pos;
            self.throw_dir = match world.next_ray_hit() {
                Some(hit) => hit.hit_pos,
                None => from.add(dir),
            };
        }
    }

    /// Port of `C_player::Do_AB_OwnerNULL` (`Game.exe` `0x00594300`).
    pub fn do_ab_owner_null(&mut self, world: &mut PlayerWorld) {
        if self.dead_body_frame_id.is_some() {
            world.events.push(PlayerActionEvent::DropDeadBody);
            self.dead_body_frame_id = None;
            return;
        }

        let mut off = self.dir.normalized().scale(0.8);
        off.y += 0.9;
        let mut items = Vec::new();
        world.using_objects.find_near_objects(
            self.pos.add(off),
            self.dir,
            &mut items,
            self.frame_parent_sector,
        );
        if items.is_empty() {
            return;
        }

        let outcome = world.pickup_outcome.clone();
        if outcome.result == PICKUP_TAKE {
            if !outcome.picked.is_empty() {
                let mut sound: Option<u32> = None;
                for picked_item in outcome.picked.iter().rev() {
                    if let Some(obj) = world
                        .using_objects
                        .get_object(picked_item.using_object_id)
                        .cloned()
                    {
                        if obj.item.id < world.num_game_items {
                            sound = Some(
                                if (GAMEITEM_COLT_DETECTIVE..=GAMEITEM_MOSIN_NAGANT)
                                    .contains(&obj.item.id)
                                {
                                    SOUND_PICK_UP_WEAPON
                                } else {
                                    SOUND_PICK_UP_ITEM
                                },
                            );
                        }
                        world.events.push(PlayerActionEvent::PickObject(obj.pos));
                        if let Some(aid) = obj.actor_id {
                            world
                                .events
                                .push(PlayerActionEvent::RemoveTemporaryActor(aid));
                        } else {
                            world.using_objects.del_object(obj.object_id);
                        }
                    }
                }
                if let Some(sound_id) = sound {
                    world.events.push(PlayerActionEvent::PlayPickupSound {
                        sound_id,
                        pos: self.pos.add(Vec3::new(0.0, 1.0, 0.0)),
                    });
                }
            }
            if !outcome.dropped.is_empty() {
                world
                    .events
                    .push(PlayerActionEvent::DropOutItems(outcome.dropped.len()));
            }
            world.events.push(PlayerActionEvent::ChangeWeaponModel);
        } else if (PICKUP_ITEM_FIRST..=PICKUP_ITEM_LAST).contains(&outcome.result) {
            let idx = (outcome.result - PICKUP_ITEM_FIRST) as usize;
            let Some(&chosen) = items.get(idx) else {
                return;
            };
            if chosen.id != PICKUP_TEXT {
                return;
            }
            let Some(obj) = world
                .using_objects
                .get_object(chosen.using_object_id)
                .cloned()
            else {
                return;
            };

            let actor_type = obj
                .actor_id
                .and_then(|aid| world.actor_types.get(&aid).copied());
            if let (Some(aid), Some(ACTOR_DETECTOR)) = (obj.actor_id, actor_type) {
                world.events.push(PlayerActionEvent::UseDetector(aid));
                return;
            }
            if let (Some(aid), Some(ACTOR_ENTITY)) = (obj.actor_id, actor_type) {
                match chosen.ammo_loaded {
                    USING_ACTION_SEARCH_DEAD_BODY => {
                        if !world.body_search_dropped.is_empty() {
                            world.events.push(PlayerActionEvent::DropOutItems(
                                world.body_search_dropped.len(),
                            ));
                        }
                        world.events.push(PlayerActionEvent::ChangeWeaponModel);
                    }
                    USING_ACTION_MOVE_DEAD_BODY => {
                        let body_frame = world.actor_frames.get(&aid).copied().unwrap_or(aid);
                        world
                            .events
                            .push(PlayerActionEvent::MoveDeadBody(body_frame));
                    }
                    _ => {
                        world.events.push(PlayerActionEvent::EntityEvent {
                            actor_id: aid,
                            event: EVENT_USE_AB,
                        });
                    }
                }
                return;
            }

            match chosen.ammo_loaded {
                USING_ACTION_OPEN_DOOR | USING_ACTION_CLOSE_DOOR | USING_ACTION_USE_SWITCH => {
                    if let Some(aid) = obj.actor_id {
                        world.events.push(PlayerActionEvent::UseActor {
                            actor_id: aid,
                            how: 0,
                            seat: 0,
                            as_driver: 0,
                        });
                    }
                }
                USING_ACTION_GET_IN_FRONT | USING_ACTION_GET_IN_BACK => {
                    if self.car_id.is_some() {
                        return;
                    }
                    self.menu_choice = items.len() > 1;
                    if let Some(cid) = obj.actor_id {
                        let seat = world
                            .car_seat_by_using_obj
                            .get(&obj.object_id)
                            .copied()
                            .unwrap_or(-1);
                        if seat > -1 {
                            let must_steal = world
                                .car_by_actor
                                .get(&cid)
                                .map(|c| c.must_steal)
                                .unwrap_or(false);
                            if must_steal {
                                if chosen.ammo_loaded == USING_ACTION_GET_IN_FRONT {
                                    self.can_use_car(Some(cid), seat, world);
                                }
                            } else {
                                world.events.push(PlayerActionEvent::UseActor {
                                    actor_id: cid,
                                    how: HUMAN_USE_IN,
                                    seat,
                                    as_driver: 0,
                                });
                            }
                        }
                    }
                }
                USING_ACTION_GET_IN_AS_DRIVER => {
                    if self.car_id.is_some() {
                        return;
                    }
                    self.menu_choice = items.len() > 1;
                    if let Some(cid) = obj.actor_id {
                        let seat = world
                            .car_seat_by_using_obj
                            .get(&obj.object_id)
                            .copied()
                            .unwrap_or(-1);
                        if seat > -1 {
                            let must_steal = world
                                .car_by_actor
                                .get(&cid)
                                .map(|c| c.must_steal)
                                .unwrap_or(false);
                            if must_steal {
                                self.can_use_car(Some(cid), seat, world);
                            } else {
                                world.events.push(PlayerActionEvent::UseActor {
                                    actor_id: cid,
                                    how: HUMAN_USE_IN,
                                    seat,
                                    as_driver: 1,
                                });
                            }
                        }
                    }
                }
                USING_ACTION_BOARD_TRAIN | USING_ACTION_BOARD_TROLLEY => {
                    if self.car_id.is_some() {
                        return;
                    }
                    if let Some(aid) = obj.actor_id {
                        world.events.push(PlayerActionEvent::UseActor {
                            actor_id: aid,
                            how: HUMAN_USE_IN,
                            seat: 0,
                            as_driver: 0,
                        });
                        self.frame_on = false;
                    }
                }
                USING_ACTION_EXIT_TRAIN | USING_ACTION_EXIT_TROLLEY => {
                    if self.car_id.is_some() && self.car_actor_type == ACTOR_RAILWAY {
                        if let Some(aid) = obj.actor_id {
                            world.events.push(PlayerActionEvent::UseActor {
                                actor_id: aid,
                                how: HUMAN_USE_OUT,
                                seat: 0,
                                as_driver: 0,
                            });
                        }
                    }
                }
                USING_ACTION_HIJACK_CAR => {
                    if self.car_id.is_some() {
                        return;
                    }
                    let Some(cid) = obj.actor_id else {
                        return;
                    };
                    if actor_type != Some(ACTOR_CAR) {
                        return;
                    }
                    let Some(car) = world.car_by_actor.get(&cid).cloned() else {
                        return;
                    };
                    let traffic = car.is_traffic_car;
                    let mut can = !(car.is_mafia_driven || car.is_police_car) || !traffic;
                    if can
                        && (world.cheats & GAMEF_STEAL_ALL) == 0
                        && !world.can_steal_models.contains(&car.model_name)
                    {
                        can = !traffic && !car.must_steal;
                    }
                    if can {
                        let seat = world
                            .car_seat_by_using_obj
                            .get(&obj.object_id)
                            .copied()
                            .unwrap_or(-1);
                        if seat > -1 {
                            if car.has_seat_owner
                                && (car.seat_owner_actor_type == ACTOR_PLAYER
                                    || car.seat_owner_actor_type == ACTOR_ENTITY)
                            {
                                if car.seat_owner_dead
                                    || car.seat_owner_human_type != HUMAN_TYPE_FRIEND
                                {
                                    world.events.push(PlayerActionEvent::ThrowFromCar {
                                        car_id: cid,
                                        seat,
                                    });
                                }
                            } else {
                                world
                                    .events
                                    .push(PlayerActionEvent::ThrowFromCar { car_id: cid, seat });
                            }
                        }
                    } else {
                        let voice = VOICE_CANT_STEAL + world.rng.rnd(3);
                        world.events.push(PlayerActionEvent::Scream(voice));
                    }
                }
                USING_ACTION_PICK_UP_BOX => {
                    if let Some(fid) = obj.frame_id {
                        world.events.push(PlayerActionEvent::PickUpBox(fid));
                        if world.pickup_box_ok {
                            self.box_frame_id = Some(fid);
                            world.events.push(PlayerActionEvent::BoxPlacementDel(fid));
                            world.events.push(PlayerActionEvent::BoxPlacementRecompile);
                        }
                    }
                }
                USING_ACTION_DROP_BOX => {
                    if let (Some(box_id), Some(dest_id)) = (self.box_frame_id, obj.frame_id) {
                        world.events.push(PlayerActionEvent::DropBoxAtDest {
                            box_id,
                            dest_frame_id: dest_id,
                        });
                        self.box_frame_id = None;
                    }
                }
                USING_ACTION_TALK => {
                    if let Some(fid) = obj.frame_id {
                        world.events.push(PlayerActionEvent::TalkToPedestrian(fid));
                    }
                }
                _ => {}
            }
        }
    }

    /// Port of `C_player::Do_AB_OwnerCar` (`Game.exe` `0x00594fa0`).
    pub fn do_ab_owner_car(&mut self, world: &mut PlayerWorld) {
        if world.racing {
            return;
        }
        if self.aimed {
            self.aimed = false;
            self.car_free_look = false;
            world.events.push(PlayerActionEvent::SetAimed(false));
            world.events.push(PlayerActionEvent::EnableFreeLook {
                on: false,
                smooth: false,
            });
            return;
        }
        if self.seat != 0 {
            world.events.push(PlayerActionEvent::FollowEvent(4));
        }
        let Some(cid) = self.car_id else {
            return;
        };
        let Some(car_snapshot) = world.car_by_actor.get(&cid).cloned() else {
            return;
        };
        if car_snapshot.speed > 0.5 {
            return;
        }
        if car_snapshot.engine_on {
            if let Some(c) = world.car_by_actor.get_mut(&cid) {
                c.engine_on = false;
            }
            return;
        }

        let mut selected_pumper: Option<u32> = None;
        for &(pumper_id, can) in world.pumpers_can_pump.iter().rev() {
            if can == PUMPER_CAN_PUMP {
                selected_pumper = Some(pumper_id);
                break;
            }
            if can == PUMPER_BUSY {
                return;
            }
        }

        if let Some(pumper_id) = selected_pumper {
            let menu_choices = [TEXT_PUMP_LEAVE_CAR, TEXT_PUMP_REFUEL];
            let result = world.pickup_outcome.result;
            if (PICKUP_ITEM_FIRST..=PICKUP_ITEM_LAST).contains(&result) {
                let idx = (result - PICKUP_ITEM_FIRST) as usize;
                if let Some(&choice) = menu_choices.get(idx) {
                    match choice {
                        TEXT_PUMP_LEAVE_CAR => {
                            if self.horn {
                                self.horn = false;
                                if let Some(c) = world.car_by_actor.get_mut(&cid) {
                                    if c.actor_type == ACTOR_CAR {
                                        c.horn = false;
                                    }
                                }
                            }
                            world.events.push(PlayerActionEvent::UseActor {
                                actor_id: cid,
                                how: HUMAN_USE_OUT,
                                seat: 0,
                                as_driver: 0,
                            });
                        }
                        TEXT_PUMP_REFUEL => {
                            world.events.push(PlayerActionEvent::ClearAngryPolice);
                            world.events.push(PlayerActionEvent::PumperStart {
                                pumper_id,
                                car_id: cid,
                            });
                        }
                        _ => {}
                    }
                }
            }
        } else {
            world.events.push(PlayerActionEvent::UseActor {
                actor_id: cid,
                how: HUMAN_USE_OUT,
                seat: 0,
                as_driver: 0,
            });
        }
    }

    /// Port of `C_player::Can_UseCar` (`Game.exe` `0x005955f0`).
    pub fn can_use_car(&mut self, car_id: Option<u32>, _seat: i32, world: &mut PlayerWorld) {
        let Some(cid) = car_id else {
            return;
        };
        let Some(car) = world.car_by_actor.get(&cid).cloned() else {
            return;
        };

        if car.is_police_car && world.police_active {
            world
                .events
                .push(PlayerActionEvent::PoliceCarStealNotify { car_id: cid });
        }
        if !world.can_steal_models.contains(&car.model_name)
            && (world.cheats & GAMEF_STEAL_ALL) == 0
        {
            let voice = VOICE_CANT_STEAL + world.rng.rnd(3);
            world.events.push(PlayerActionEvent::Scream(voice));
            return;
        }
        if !car.has_seat_property {
            return;
        }

        if car.has_tck_placement {
            let d_norm = car.placement_dir.normalized();
            self.dir = d_norm;
            self.pos = car.placement_pos;
            if world.ground_delta_y.is_finite() {
                self.pos.y += world.ground_delta_y;
            }
            if let Some(col_dist) = car.body_col_dist {
                if col_dist.is_finite() && col_dist > 0.5 {
                    let f = col_dist - 0.5;
                    self.pos = self.pos.add(d_norm.scale(f));
                    if world.ground_delta_y.is_finite() {
                        self.pos.y += world.ground_delta_y;
                    }
                }
            }
        }

        world.events.push(PlayerActionEvent::TrafficMoveAway(cid));
        self.action_state = HUMAN_ACTION_STEAL;
        self.action_time = car.steal_time_ms.clamp(2000, 30_000);
        self.stealing_car = Some(cid);
        self.steal_time = self.action_time;
        world.add_ind_flags(INDF_THIEF);
        world.thief_indicator = 0.0;
        self.next_anim_id = ANIM_KRADENI_AUTA01;
        world.events.push(PlayerActionEvent::StartStealAnim);
        if let Some(on) = self.weapon_model_on.as_mut() {
            *on = false;
        }
        if let Some(on) = self.weapon_model2_on.as_mut() {
            *on = false;
        }
        world.events.push(PlayerActionEvent::PoseNullRotate);
        self.aimed = false;
        self.crouching = false;
        world.events.push(PlayerActionEvent::SetCrouched(false));
        world.events.push(PlayerActionEvent::EnableFreeLook {
            on: true,
            smooth: true,
        });
        self.velocity = Vec3::ZERO;
        self.velocity_ramp = 0.0;
        self.steal_sound = SOUND_CAR_UNLOCK as i32;
        world
            .events
            .push(PlayerActionEvent::StartStealUnlockSound(SOUND_CAR_UNLOCK));
        world.events.push(PlayerActionEvent::PoliceCarStealState {
            stealing: true,
            done: false,
        });
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_approx(actual: f32, expected: f32, eps: f32) {
        assert!(
            (actual - expected).abs() <= eps,
            "expected {expected}, got {actual} (eps={eps})"
        );
    }

    struct MockSaveHost {
        placements: BTreeMap<u32, FramePlacement>,
        ground_y: Option<f32>,
        num_items: u16,
        fail_item_id: Option<u16>,
        next_frame: u32,
        opened: Vec<(u16, String)>,
    }

    impl Default for MockSaveHost {
        fn default() -> Self {
            Self {
                placements: BTreeMap::new(),
                ground_y: None,
                num_items: 40,
                fail_item_id: None,
                next_frame: 500,
                opened: Vec::new(),
            }
        }
    }

    impl UsingObjectSaveHost for MockSaveHost {
        fn frame_placement(&self, frame_id: u32) -> FramePlacement {
            self.placements.get(&frame_id).copied().unwrap_or_default()
        }

        fn test_line_ground(&self, from: Vec3, _dir: Vec3) -> Option<Vec3> {
            self.ground_y.map(|y| Vec3::new(from.x, y, from.z))
        }

        fn num_game_items(&self) -> u16 {
            self.num_items
        }

        fn open_loaded_weapon_model(
            &mut self,
            item_id: u16,
            _pos: Vec3,
            _rot: Quat,
            name: &str,
        ) -> Option<u32> {
            if self.fail_item_id == Some(item_id) {
                return None;
            }
            let fid = self.next_frame;
            self.next_frame += 1;
            self.opened.push((item_id, name.to_string()));
            Some(fid)
        }
    }

    // ---- C_player tests (13 functions) ----

    #[test]
    fn player_ctor_dtor_and_scalar_deleting_dtor() {
        let mut p = Player::new();
        assert_eq!(p.actor_type, ACTOR_PLAYER);
        assert_eq!(p.voice_type, HUMAN_VOICE_PLAYER);
        assert_approx(p.max_properties[HUMAN_PROPERTY_ENERGY], 200.0, 1e-6);
        assert_approx(p.max_properties[HUMAN_PROPERTY_ENERGY_HAND_L], 40.0, 1e-6);
        assert_approx(p.max_properties[HUMAN_PROPERTY_ENERGY_HAND_R], 40.0, 1e-6);
        assert_approx(p.max_properties[HUMAN_PROPERTY_ENERGY_LEG_L], 40.0, 1e-6);
        assert_approx(p.max_properties[HUMAN_PROPERTY_ENERGY_LEG_R], 40.0, 1e-6);
        assert_approx(p.max_properties[HUMAN_PROPERTY_SHOOTING], 1.0, 1e-6);

        p.alpha_objects.push(77);
        assert!(!p.scalar_deleting_destroy(0));
        assert!(p.alpha_objects.is_empty());

        p.alpha_objects.push(88);
        assert!(p.scalar_deleting_destroy(1));
        assert!(p.alpha_objects.is_empty());
    }

    #[test]
    fn player_game_init_and_intern_change_model() {
        let mut root = FrameNode::new(1, "tommy", FRAME_MODEL, 0);
        root.children.push(FrameNode::new(
            42,
            "base",
            FRAME_VISUAL,
            I3D_VISUAL_SINGLEMESH,
        ));

        let mut p = Player::new();
        p.alpha_objects.push(99);
        p.fade_alpha = 0.25;
        p.game_init(&root);

        assert_eq!(p.primary_controls, 0xffff);
        assert!(p.always_run);
        assert!(!p.horn);
        assert_eq!(p.use_timer.period, 536);
        assert_eq!(p.alpha_base, Some(42));
        assert!(p.alpha_objects.is_empty());
        assert!(p.inventory_messages);
        assert!(p.idle_anims);
        assert_approx(p.fade_alpha, 1.0, 1e-6);

        let mut morph_root = FrameNode::new(2, "tommy2", FRAME_MODEL, 0);
        morph_root.children.push(FrameNode::new(
            77,
            "base",
            FRAME_VISUAL,
            I3D_VISUAL_SINGLEMORPH,
        ));
        p.fade_alpha = 0.4;
        p.alpha_objects.push(101);
        p.intern_change_model(&morph_root);
        assert_approx(p.fade_alpha, 1.0, 1e-6);
        assert_eq!(p.alpha_base, Some(77));
        assert!(p.alpha_objects.is_empty());
    }

    #[test]
    fn player_add_and_del_alpha_objects() {
        let mut weapon = FrameNode::new(10, "gun", FRAME_MODEL, 0);
        weapon.children.push(FrameNode::new(
            11,
            "barrel",
            FRAME_VISUAL,
            I3D_VISUAL_OBJECT,
        ));
        weapon
            .children
            .push(FrameNode::new(12, "grip", FRAME_VISUAL, I3D_VISUAL_OBJECT));
        weapon.children.push(FrameNode::new(
            13,
            "dummy",
            FRAME_VISUAL,
            I3D_VISUAL_SINGLEMESH,
        ));

        let mut p = Player::new();
        let mut world = PlayerWorld::new();
        p.alpha_base = Some(5);
        p.fade_alpha = 0.5;
        p.add_alpha_object(&weapon, &mut world);

        assert_eq!(p.alpha_objects.len(), 2);
        assert!(p.alpha_objects.contains(&11));
        assert!(p.alpha_objects.contains(&12));
        assert!(!p.alpha_objects.contains(&13));
        assert!(world
            .events
            .iter()
            .any(|e| matches!(e, PlayerActionEvent::SetAlpha { frame_id: 5, .. })));

        // Adding again does not duplicate
        p.add_alpha_object(&weapon, &mut world);
        assert_eq!(p.alpha_objects.len(), 2);

        p.del_alpha_object(&weapon);
        assert!(p.alpha_objects.is_empty());
    }

    #[test]
    fn player_ai_walk_side_roll_turn_fire_and_horn() {
        let mut p = Player::new();
        let root = FrameNode::new(1, "tommy", FRAME_MODEL, 0);
        p.game_init(&root);
        p.weapon_kind = WEAPON_KIND_PISTOL;
        p.shot_frame_pos = Some(Vec3::new(0.0, 1.4, 0.2));

        let mut world = PlayerWorld::new();
        world.ammo_loaded = 7;
        world.ammo_spare = 21;
        world.right_hand_flags = ITEMF_SCOPE;
        world.camera_pos = Vec3::new(0.0, 1.5, 0.0);
        world.camera_dir = Vec3::new(0.0, 0.0, 1.0);
        world.ray_hits = vec![
            Some(AimRayHit {
                hit_pos: Vec3::new(0.0, 1.5, 5.0),
                is_dynamic_with_owner: true,
                hierarchy_hit_dist: None,
            }),
            Some(AimRayHit {
                hit_pos: Vec3::new(0.0, 1.5, 12.0),
                is_dynamic_with_owner: false,
                hierarchy_hit_dist: None,
            }),
        ];

        // Side-roll tap 1 (left)
        let mut values = [0.0f32; NUM_CONTROLS];
        let mut pressed = [0.0f32; NUM_CONTROLS];
        values[CTRL_LEFT] = 1.0;
        world.game_time = 1000;
        p.ai_walk(16, &values, &mut pressed, &mut world);
        assert_eq!(p.side_step_state, 1);

        // Release within 200 ms -> state 2
        values[CTRL_LEFT] = 0.0;
        world.game_time = 1100;
        p.ai_walk(16, &values, &mut pressed, &mut world);
        assert_eq!(p.side_step_state, 2);

        // Press left again within 200 ms -> state 3 + ANIM_STRAFL1 + jump trigger
        values[CTRL_LEFT] = 1.0;
        values[CTRL_FIRE] = 1.0;
        values[CTRL_AIM] = 0.05;
        values[CTRL_AIM + CTRL_SECONDARY] = 0.02;
        pressed[CTRL_HORN] = 1.0;
        pressed[CTRL_SNIPER] = 1.0;
        world.game_time = 2500;
        p.side_step_time = 2400;
        p.ai_walk(50, &values, &mut pressed, &mut world);

        assert_eq!(p.side_step_state, 3);
        assert_eq!(p.anim_id, ANIM_STRAFL1);
        assert_approx(pressed[CTRL_JUMP], 1.0, 1e-6);
        assert!(p.horn_sound.is_some());
        assert!(world
            .events
            .iter()
            .any(|e| matches!(e, PlayerActionEvent::Shoot { active: true, target: Some(t) } if (t.z - 12.0).abs() < 1e-4)));
        assert!(world
            .events
            .iter()
            .any(|e| matches!(e, PlayerActionEvent::SetSniperMode(true))));
    }

    #[test]
    fn player_ai_drive_controls_hysteresis_horn_and_limiter() {
        let mut p = Player::new();
        let root = FrameNode::new(1, "tommy", FRAME_MODEL, 0);
        p.game_init(&root);
        p.car_id = Some(10);
        p.car_actor_type = ACTOR_CAR;
        p.weapon_kind = WEAPON_KIND_RIFLE;

        let mut world = PlayerWorld::new();
        world.can_car_damage = true;
        let car = PlayerCarState {
            car_id: 10,
            tank_fuel: 0.0,
            tank_size: 40.0,
            car_energy: 0.75,
            ..PlayerCarState::default()
        };
        world.car_by_actor.insert(10, car);

        let mut values = [0.0f32; NUM_CONTROLS];
        let mut pressed = [0.0f32; NUM_CONTROLS];
        values[CTRL_ACCELERATE] = 0.8;
        values[CTRL_ACCELERATE + CTRL_SECONDARY] = 0.1;
        values[CTRL_HORN] = 1.0;
        values[CTRL_LOOK_LEFT] = 1.0;
        values[CTRL_LOOK_RIGHT] = 1.0;
        values[CTRL_FIRE] = 1.0;
        pressed[CTRL_SPEED_LIMITER] = 1.0;
        pressed[CTRL_GEARING] = 1.0;

        p.ai_drive(16, &values, &pressed, &mut world);

        let updated = &world.car_by_actor[&10];
        assert!(updated.engine_on);
        assert!(updated.horn);
        assert!(!updated.auto_gearing);
        assert_approx(updated.speed_limit, 16.0, 1e-6);
        assert_approx(updated.power, 0.8, 1e-6);
        assert!(!updated.analog_accelerate);
        assert!(p.horn);
        assert!(p.aimed);
        assert!(p.car_free_look);
        assert_eq!(world.traffic_horn_timer, 1000);
        assert_ne!(world.indicator_flags & INDF_SPEED_LIMITER, 0);
        assert!(world
            .events
            .iter()
            .any(|e| matches!(e, PlayerActionEvent::LookAround(LOOK_BEHIND))));
        assert!(world
            .events
            .iter()
            .any(|e| matches!(e, PlayerActionEvent::Scream(v) if (VOICE_NO_FUEL..=VOICE_NO_FUEL + 1).contains(v))));

        // Release primary accelerate and move secondary by > 0.5 -> unlocks secondary
        values[CTRL_ACCELERATE] = 0.0;
        values[CTRL_ACCELERATE + CTRL_SECONDARY] = 0.9;
        values[CTRL_HORN] = 0.0;
        pressed[CTRL_SPEED_LIMITER] = 0.0;
        pressed[CTRL_GEARING] = 0.0;
        p.ai_drive(16, &values, &pressed, &mut world);
        assert_eq!(p.primary_controls & PRIMARY_ACCELERATE, 0);
        assert!(!p.horn);
    }

    #[test]
    fn player_ai_car_fire_smg_and_rifle_free_look() {
        let mut p = Player::new();
        p.weapon_kind = WEAPON_KIND_SMG;
        p.shot_frame_pos = Some(Vec3::new(0.0, 1.2, 0.0));
        let mut world = PlayerWorld::new();
        world.camera_pos = Vec3::new(1.0, 1.0, 1.0);
        world.camera_dir = Vec3::new(0.0, 0.0, 1.0);
        world.ammo_loaded = 50;
        world.ammo_spare = 100;

        let mut values = [0.0f32; NUM_CONTROLS];
        let pressed = [0.0f32; NUM_CONTROLS];
        values[CTRL_FIRE] = 1.0;

        p.ai_car_fire(16, &values, &pressed, &mut world);
        assert_eq!(p.aim_time, 300_000);
        assert!(world.events.iter().any(|e| matches!(
            e,
            PlayerActionEvent::Shoot {
                active: true,
                target: Some(_)
            }
        )));

        p.weapon_kind = WEAPON_KIND_RIFLE;
        p.aimed = false;
        p.ai_car_fire(16, &values, &pressed, &mut world);
        assert!(p.aimed);
        assert!(p.car_free_look);
        assert!(world.events.iter().any(|e| matches!(
            e,
            PlayerActionEvent::EnableFreeLook {
                on: true,
                smooth: true
            }
        )));
    }

    #[test]
    fn player_do_ab_owner_null_pickup_and_hijack() {
        let mut p = Player::new();
        let mut world = PlayerWorld::new();

        // Place weapon right in front of player (pos + 0.8*z + 0.9*y)
        let mut weapon_obj = UsingObject::new();
        weapon_obj.pos = Vec3::new(0.0, 0.9, 0.8);
        weapon_obj.radius_sq = 1.0;
        weapon_obj.flags = USINGF_DELETE | USINGF_FRAME;
        weapon_obj.frame_id = Some(200);
        weapon_obj.item = GameItem {
            id: GAMEITEM_COLT_DETECTIVE,
            clip_out: 0,
            ammo_loaded: 6,
            ammo_spare: 12,
            using_object_id: 1,
        };
        let oid = world.using_objects.add_object(weapon_obj);

        world.pickup_outcome = PickupMenuOutcome {
            result: PICKUP_TAKE,
            picked: vec![GameItem {
                id: GAMEITEM_COLT_DETECTIVE,
                clip_out: 0,
                ammo_loaded: 6,
                ammo_spare: 12,
                using_object_id: oid,
            }],
            dropped: Vec::new(),
        };

        p.do_ab_owner_null(&mut world);
        assert!(world.using_objects.objects.is_empty());
        assert!(world.events.iter().any(|e| matches!(
            e,
            PlayerActionEvent::PlayPickupSound {
                sound_id: SOUND_PICK_UP_WEAPON,
                ..
            }
        )));

        // Test hijack blocked on traffic police car
        let mut car_obj = UsingObject::new();
        car_obj.pos = Vec3::new(0.0, 0.9, 0.8);
        car_obj.radius_sq = 1.0;
        car_obj.actor_id = Some(55);
        car_obj.item = GameItem {
            id: PICKUP_TEXT,
            clip_out: 0,
            ammo_loaded: USING_ACTION_HIJACK_CAR,
            ammo_spare: 0,
            using_object_id: 2,
        };
        let cid_obj = world.using_objects.add_object(car_obj);
        if let Some(o) = world.using_objects.objects.last_mut() {
            o.item.using_object_id = cid_obj;
        }
        world.actor_types.insert(55, ACTOR_CAR);
        world.car_seat_by_using_obj.insert(cid_obj, 0);
        world.car_by_actor.insert(
            55,
            PlayerCarState {
                car_id: 55,
                is_police_car: true,
                is_traffic_car: true,
                ..PlayerCarState::default()
            },
        );
        world.pickup_outcome = PickupMenuOutcome {
            result: PICKUP_ITEM_FIRST,
            picked: Vec::new(),
            dropped: Vec::new(),
        };
        world.events.clear();
        p.do_ab_owner_null(&mut world);
        assert!(world
            .events
            .iter()
            .any(|e| matches!(e, PlayerActionEvent::Scream(v) if (VOICE_CANT_STEAL..=VOICE_CANT_STEAL + 2).contains(v))));
    }

    #[test]
    fn player_do_ab_owner_car_and_can_use_car() {
        let mut p = Player::new();
        let mut world = PlayerWorld::new();
        p.car_id = Some(20);
        p.car_actor_type = ACTOR_CAR;
        p.horn = true;

        world.car_by_actor.insert(
            20,
            PlayerCarState {
                car_id: 20,
                engine_on: false,
                speed: 0.0,
                horn: true,
                ..PlayerCarState::default()
            },
        );
        world.pumpers_can_pump.push((99, PUMPER_CAN_PUMP));
        world.pickup_outcome.result = PICKUP_ITEM_FIRST + 1; // Refuel
        p.do_ab_owner_car(&mut world);

        assert!(world
            .events
            .iter()
            .any(|e| matches!(e, PlayerActionEvent::ClearAngryPolice)));
        assert!(world.events.iter().any(|e| matches!(
            e,
            PlayerActionEvent::PumperStart {
                pumper_id: 99,
                car_id: 20
            }
        )));

        // Test Can_UseCar with cheat enabled and collision pullback
        let mut p2 = Player::new();
        p2.weapon_model_on = Some(true);
        let mut world2 = PlayerWorld::new();
        world2.cheats = GAMEF_STEAL_ALL;
        world2.car_by_actor.insert(
            30,
            PlayerCarState {
                car_id: 30,
                is_police_car: true,
                steal_time_ms: 99_999,
                placement_pos: Vec3::new(1.0, 0.0, 1.0),
                placement_dir: Vec3::new(0.0, 0.0, 1.0),
                body_col_dist: Some(1.5),
                ..PlayerCarState::default()
            },
        );

        p2.can_use_car(Some(30), 0, &mut world2);
        assert_eq!(p2.action_state, HUMAN_ACTION_STEAL);
        assert_eq!(p2.action_time, 30_000);
        assert_eq!(p2.stealing_car, Some(30));
        assert_eq!(p2.weapon_model_on, Some(false));
        assert_approx(p2.pos.z, 2.0, 1e-5);
        assert!(world2
            .events
            .iter()
            .any(|e| matches!(e, PlayerActionEvent::PoliceCarStealNotify { car_id: 30 })));
        assert!(world2.events.iter().any(|e| matches!(
            e,
            PlayerActionEvent::StartStealUnlockSound(SOUND_CAR_UNLOCK)
        )));
    }

    // ---- C_pumper tests (14 functions) ----

    #[test]
    fn pumper_walk_turn_next_node_and_choose_next_action() {
        let mut world = PumperWorld::new();
        world.web_nodes = vec![
            WebNode {
                id: 666,
                pos: Vec3::new(0.0, 0.0, 0.0),
                flags: WEBF_WALK_AREA,
                conns: vec![1],
            },
            WebNode {
                id: 700,
                pos: Vec3::new(0.0, 0.0, 2.0),
                flags: WEBF_WALK_AREA,
                conns: vec![0, 2],
            },
            WebNode {
                id: 667,
                pos: Vec3::new(0.0, 0.0, 4.0),
                flags: WEBF_WALK_AREA,
                conns: vec![1],
            },
        ];
        world.car = Some(PumperCarState {
            car_id: 42,
            tank_size: 50.0,
            tank_fuel: 10.0,
            ..PumperCarState::default()
        });

        let mut pumper = Pumper::new();
        pumper.car_id = Some(42);
        pumper.pump_time = 2000;
        pumper.has_hadice = true;
        pumper.state = PUMPER_STATE_WALK;
        pumper.last_node = Some(0);
        pumper.node = Some(1);
        pumper.pos = Vec3::new(0.0, 0.0, 0.0);
        pumper.dir = Vec3::new(0.0, 0.0, 1.0);

        // Walk to intermediate node 1 (2m at 2 m/s = 1000ms) -> advances via NextNode to node 2
        pumper.ai_walk(1000, &mut world);
        assert_approx(pumper.pos.z, 2.0, 1e-4);
        assert_eq!(pumper.last_node, Some(1));
        assert_eq!(pumper.node, Some(2));

        // Walk to pump node 2 -> transitions to AT_PUMP
        pumper.ai_walk(1000, &mut world);
        assert_eq!(pumper.state, PUMPER_STATE_AT_PUMP);

        // AT_PUMP -> PUMP computes fuel_rate = (50 - 10) / 2000 = 0.02
        pumper.choose_next_action(&mut world);
        assert_eq!(pumper.state, PUMPER_STATE_PUMP);
        assert_approx(pumper.fuel_rate, 0.02, 1e-6);
        assert!(pumper.is_pumping());
        assert!(!pumper.is_in_panic());

        // PUMP -> TURN -> TALK_PREPARE -> TALK -> PLAYER_REPLY -> WALK back
        pumper.choose_next_action(&mut world);
        assert_eq!(pumper.state, PUMPER_STATE_TURN);
        pumper.choose_next_action(&mut world);
        assert_eq!(pumper.state, PUMPER_STATE_TALK_PREPARE);
        pumper.choose_next_action(&mut world);
        assert_eq!(pumper.state, PUMPER_STATE_TALK);
        pumper.choose_next_action(&mut world);
        assert_eq!(pumper.state, PUMPER_STATE_PLAYER_REPLY);
        pumper.choose_next_action(&mut world);
        assert_eq!(pumper.state, PUMPER_STATE_WALK);
        assert_eq!(pumper.node, Some(1));

        // Arrive at home node -> restores car and unlocks player
        pumper.node = Some(0);
        pumper.last_node = Some(1);
        pumper.choose_next_action(&mut world);
        assert_eq!(pumper.state, PUMPER_STATE_IDLE);
        assert!(pumper.car_id.is_none());
        let car = world.car.unwrap();
        assert!(car.engine_on);
        assert!(!car.locked);
        assert!(!car.driver_controls_locked);
        assert_approx(car.pos.x, 1.0, 1e-5);
    }

    #[test]
    fn pumper_fuel_sounds_panic_collision_hit_and_destroy() {
        let mut world = PumperWorld::new();
        world.score = 1200;
        world.car = Some(PumperCarState {
            car_id: 7,
            tank_size: 40.0,
            tank_fuel: 5.0,
            ..PumperCarState::default()
        });

        let mut pumper = Pumper::new();
        pumper.car_id = Some(7);
        pumper.sounds[PUMPER_SOUND_FUEL] = Some(PumperSoundSlot::default());
        pumper.colls = [Some(101), Some(102)];
        pumper.cigaro_on = Some(true);
        pumper.cigaro_particle = 9;

        pumper.start_pump_fuel();
        assert!(pumper.pumping);
        assert!(pumper.sounds[PUMPER_SOUND_FUEL].as_ref().unwrap().looped);
        assert!(pumper.sounds[PUMPER_SOUND_FUEL].as_ref().unwrap().on);

        pumper.end_pump_fuel(&mut world);
        assert!(!pumper.pumping);
        assert!(!pumper.sounds[PUMPER_SOUND_FUEL].as_ref().unwrap().on);
        assert_approx(world.car.unwrap().tank_fuel, 40.0, 1e-6);
        assert_eq!(world.score, 700);

        // Collision with refuelled car is ignored
        let coll_same_car = PumperCollisionInput {
            actor_id: Some(7),
            v1: Vec3::ZERO,
            v2: Vec3::ZERO,
            v3: Vec3::ZERO,
            force: 5.0,
            frame_id: None,
        };
        assert!(!pumper.collision(&coll_same_car, &mut world));

        // Collision with another actor panics the pumper
        let coll_other = PumperCollisionInput {
            actor_id: Some(99),
            v1: Vec3::ZERO,
            v2: Vec3::ZERO,
            v3: Vec3::ZERO,
            force: 10.0,
            frame_id: None,
        };
        assert!(pumper.collision(&coll_other, &mut world));
        assert!(pumper.is_in_panic());
        assert!(!pumper.frame_on);
        assert_eq!(pumper.colls, [None, None]);
        assert_eq!(pumper.cigaro_on, Some(false));
        assert!(world.events.iter().any(|e| matches!(
            e,
            PumperEvent::DonOcasCollision {
                actor_id: Some(99),
                ..
            }
        )));

        // Already panicked -> Hit returns false
        let hit = PumperHitInput {
            hit_type: 0,
            v1: Vec3::ZERO,
            v2: Vec3::ZERO,
            v3: Vec3::ZERO,
            damage: 25.0,
            actor_id: Some(1),
            part: 0,
            frame_id: None,
        };
        assert!(!pumper.hit(&hit, &mut world));

        // Fresh idle pumper reacts to Hit
        let mut p2 = Pumper::new();
        assert!(p2.hit(&hit, &mut world));
        assert!(p2.is_in_panic());
        p2.destroy();
        assert!(p2.car_id.is_none());
    }

    // ---- C_using_object tests (11 functions) ----

    #[test]
    fn using_object_near_find_invalid_del_and_destroy() {
        let mut mgr = UsingObjectManager::new();

        let mut far = UsingObject::new();
        far.pos = Vec3::new(0.0, 0.0, 2.0);
        far.radius_sq = 9.0;
        far.item = GameItem {
            id: GAMEITEM_COLT_DETECTIVE,
            ammo_loaded: 100,
            ..GameItem::default()
        };
        let far_id = mgr.add_object(far);

        let mut near = UsingObject::new();
        near.pos = Vec3::new(0.0, 0.5, 0.5);
        near.radius_sq = 4.0;
        near.flags = USINGF_DELETE | USINGF_FRAME;
        near.frame_id = Some(300);
        near.item = GameItem {
            id: GAMEITEM_MOSIN_NAGANT,
            ammo_loaded: 200,
            ..GameItem::default()
        };
        let near_id = mgr.add_object(near);

        assert!(mgr.is_any_object_near(Vec3::ZERO, Vec3::ZERO, None));

        let mut found = Vec::new();
        mgr.find_near_objects(Vec3::ZERO, Vec3::ZERO, &mut found, None);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].id, GAMEITEM_MOSIN_NAGANT);
        assert_eq!(found[1].id, GAMEITEM_COLT_DETECTIVE);

        // Invalidate near item -> only far remains
        mgr.add_invalid_item(200);
        mgr.add_invalid_item(200); // idempotent
        assert!(mgr.is_invalid_item(200));
        mgr.find_near_objects(Vec3::ZERO, Vec3::ZERO, &mut found, None);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, GAMEITEM_COLT_DETECTIVE);

        mgr.del_invalid_item(200);
        assert!(!mgr.is_invalid_item(200));

        // DelObject emits frame teardown + delete events
        assert!(mgr.del_object(near_id));
        assert!(!mgr.del_object(near_id));
        assert!(mgr.events.contains(&UsingObjectEvent::InvalidateFrame(300)));
        assert!(mgr
            .events
            .contains(&UsingObjectEvent::DeleteObject(near_id)));
        assert!(mgr.get_object(far_id).is_some());

        mgr.destroy();
        assert!(mgr.objects.is_empty());
        assert!(mgr.invalid_items.is_empty());
    }

    #[test]
    fn using_object_save_load_roundtrip_and_hardening() {
        let mut mgr = UsingObjectManager::new();
        let mut obj = UsingObject::new();
        obj.pos = Vec3::new(3.0, 1.0, 4.0);
        obj.radius_sq = 0.5;
        obj.flags = USINGF_DELETE | USINGF_FRAME;
        obj.frame_id = Some(10);
        obj.item = GameItem {
            id: GAMEITEM_COLT_DETECTIVE,
            clip_out: 0,
            ammo_loaded: 6,
            ammo_spare: 18,
            using_object_id: 0,
        };
        mgr.add_object(obj);

        let dropped = [DroppedWeaponInfo {
            actor_type: ACTOR_DROP_IN_WEAPON,
            frame_id: Some(11),
            item: GameItem {
                id: GAMEITEM_MOSIN_NAGANT,
                clip_out: 0,
                ammo_loaded: 5,
                ammo_spare: 10,
                using_object_id: 0,
            },
            world_pos: Vec3::new(10.0, 5.0, 20.0),
            world_rot: Quat::new(1.0, 0.0, 0.0, 0.0),
        }];

        let expected_size = mgr.save_game_get_size(&dropped);
        assert_eq!(expected_size, 4 + 2 * USING_OBJECT_SAVEGAME_SIZE);

        let mut host = MockSaveHost {
            ground_y: Some(2.0),
            ..MockSaveHost::default()
        };
        host.placements.insert(
            10,
            FramePlacement {
                world_pos: Vec3::new(3.0, 1.0, 4.0),
                world_rot: Quat::new(1.0, 0.0, 0.0, 0.0),
            },
        );

        let mut buf = Vec::new();
        assert!(mgr.save_game_save(&dropped, &host, &mut buf));
        assert_eq!(buf.len(), expected_size);

        let mut loaded = UsingObjectManager::new();
        let consumed = loaded.save_game_load(&buf, &mut host).unwrap();
        assert_eq!(consumed, expected_size);
        assert_eq!(loaded.objects.len(), 2);
        assert_eq!(loaded.objects[0].item.id, GAMEITEM_COLT_DETECTIVE);
        assert_eq!(loaded.objects[1].item.id, GAMEITEM_MOSIN_NAGANT);
        // Dropped weapon snapped to ground_y + 0.2 = 2.2
        assert_approx(loaded.objects[1].pos.y, 2.2, 1e-5);

        // Hardening checks: truncated, negative, cap overflow
        assert_eq!(
            loaded.save_game_load(&[1, 2], &mut host),
            Err(SaveGameError::TruncatedHeader)
        );
        assert_eq!(
            loaded.save_game_load(&(-1i32).to_le_bytes(), &mut host),
            Err(SaveGameError::NegativeCount(-1))
        );
        assert_eq!(
            loaded.save_game_load(
                &((MAX_SAVEGAME_USING_OBJECTS as i32) + 1).to_le_bytes(),
                &mut host
            ),
            Err(SaveGameError::CountExceedsCap(
                MAX_SAVEGAME_USING_OBJECTS + 1
            ))
        );
        assert_eq!(
            loaded.save_game_load(&1i32.to_le_bytes(), &mut host),
            Err(SaveGameError::TruncatedPayload {
                expected: USING_OBJECT_SAVEGAME_SIZE,
                available: 0
            })
        );
    }

    #[test]
    fn using_object_manager_default_and_u32_max_wrap_no_silent_drop() {
        // Default initializes next_object_id to 1 so first auto-ID is non-zero and deletable
        let mut mgr = UsingObjectManager::default();
        let id1 = mgr.add_object(UsingObject::new());
        assert_eq!(id1, 1);
        assert!(mgr.del_object(id1));
        assert!(mgr.objects.is_empty());

        // Adding an explicit u32::MAX object must not saturate next_object_id and silently drop
        // subsequent auto-assigned objects
        let mut obj_max = UsingObject::new();
        obj_max.object_id = u32::MAX;
        assert_eq!(mgr.add_object(obj_max), u32::MAX);

        let mut obj_one = UsingObject::new();
        obj_one.object_id = 1;
        assert_eq!(mgr.add_object(obj_one), 1);

        // Next auto-ID wraps past u32::MAX, skips occupied 1, and allocates 2
        let auto_a = mgr.add_object(UsingObject::new());
        assert_eq!(auto_a, 2);
        // Simulate next_object_id pointing directly at occupied u32::MAX
        mgr.next_object_id = u32::MAX;
        let auto_b = mgr.add_object(UsingObject::new());
        assert_eq!(auto_b, 3);
        assert_eq!(mgr.objects.len(), 4);
    }
}
