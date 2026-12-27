#![forbid(unsafe_code)]
//! `G_LoadSaveClass` and save/profile/garage/replay/credits UI logic ported from
//! `mafia-re/game/ui/g_loadsave.cpp` and `g_loadsave.h`.
//!
//! Self-contained, safe Rust port covering all 42 assigned `G_LoadSaveClass` functions
//! together with their supporting stream encryption, binary serialization, controls,
//! settings, garage, freeride, replay, and credits subsystems.

use std::cmp::Ordering;

// ============================================================================
// Type aliases (avoid raw `[T; N]` in function return types)
// ============================================================================

pub type Vec2 = [f32; 2];
pub type Vec3 = [f32; 3];
pub type ActorId = u64;
pub type ProfileHeadBytes = [u8; PROFILE_HEAD_BYTES];
pub type SaveGameHeadBytes = [u8; SAVEGAME_HEAD_BYTES];
pub type SaveGameInfoBytes = [u8; SAVEGAME_INFO_BYTES];
pub type SaveGameGameHeadBytes = [u8; SAVEGAME_GAME_HEAD_BYTES];
pub type SaveGameActorHeadBytes = [u8; SAVEGAME_ACTOR_HEAD_BYTES];
pub type ControlBindingBytes = [u8; CONTROL_BINDING_BYTES];
pub type ProfileSettingsBytes = [u8; PROFILE_SETTINGS_BYTES];
pub type StreamHeadWords = [u32; 6];
pub type GammaChannel = [u16; 256];

// ============================================================================
// Constants matching mafia-re/game/ui/g_loadsave.h & controls.h
// ============================================================================

pub const NUM_CONTROLS: usize = 60;
pub const NUM_PLAYER_CONTROLS: usize = CTRL_ACCELERATE;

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
pub const CTRL_OBJECTIVES: usize = 0x1e;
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
pub const CTRL_CAMERA: usize = 0x3a;
pub const CTRL_REPLACE_CAR: usize = 0x3b;
pub const CTRL_SECONDARY: usize = 1;

// Control device & axis constants (controls.h)
pub const CONTROL_NONE: u16 = 0;
pub const CONTROL_KEY: u16 = 1;
pub const CONTROL_MOUSE: u16 = 2;
pub const CONTROL_JOY: u16 = 3;

pub const CONTROL_AXIS_FULL: i32 = 0;
pub const CONTROL_AXIS_POSITIVE: i32 = 1;
pub const CONTROL_AXIS_NEGATIVE: i32 = 2;
pub const CONTROL_AXIS_PEDAL: i32 = 3;

pub const MBUT_LEFT: u16 = 1;
pub const MBUT_RIGHT: u16 = 2;
pub const MBUT_MIDDLE: u16 = 4;

pub const CONTROL_MOUSE_X: u16 = 0x100;
pub const CONTROL_MOUSE_Y: u16 = 0x200;
pub const CONTROL_MOUSE_Z: u16 = 0x300;

pub const JOY_X: u16 = 0;
pub const JOY_Y: u16 = 1;
pub const CONTROL_JOY_BUTTON: u16 = 0x100;
pub const CONTROL_JOY_POV: u16 = 0x200;
pub const CONTROL_POV_UP: u16 = 1;
pub const CONTROL_POV_RIGHT: u16 = 2;
pub const CONTROL_POV_DOWN: u16 = 4;
pub const CONTROL_POV_LEFT: u16 = 8;

// DirectInput key scancodes used in DefaultControls / ProfileLoad
pub const DIK_BACK: u16 = 0x0e;
pub const DIK_TAB: u16 = 0x0f;
pub const DIK_Q: u16 = 0x10;
pub const DIK_W: u16 = 0x11;
pub const DIK_E: u16 = 0x12;
pub const DIK_R: u16 = 0x13;
pub const DIK_U: u16 = 0x16;
pub const DIK_I: u16 = 0x17;
pub const DIK_A: u16 = 0x1e;
pub const DIK_S: u16 = 0x1f;
pub const DIK_D: u16 = 0x20;
pub const DIK_F: u16 = 0x21;
pub const DIK_H: u16 = 0x23;
pub const DIK_K: u16 = 0x25;
pub const DIK_L: u16 = 0x26;
pub const DIK_LSHIFT: u16 = 0x2a;
pub const DIK_Z: u16 = 0x2c;
pub const DIK_X: u16 = 0x2d;
pub const DIK_C: u16 = 0x2e;
pub const DIK_M: u16 = 0x32;
pub const DIK_COMMA: u16 = 0x33;
pub const DIK_PERIOD: u16 = 0x34;
pub const DIK_RSHIFT: u16 = 0x36;
pub const DIK_SPACE: u16 = 0x39;
pub const DIK_CAPITAL: u16 = 0x3a;
pub const DIK_F1: u16 = 0x3b;
pub const DIK_F5: u16 = 0x3f;
pub const DIK_NUMPAD0: u16 = 0x52;
pub const DIK_RCONTROL: u16 = 0x9d;
pub const DIK_UP: u16 = 0xc8;
pub const DIK_PRIOR: u16 = 0xc9;
pub const DIK_LEFT: u16 = 0xcb;
pub const DIK_RIGHT: u16 = 0xcd;
pub const DIK_DOWN: u16 = 0xd0;
pub const DIK_NEXT: u16 = 0xd1;

// Refresh flags
pub const REFRESH_SOUND: u32 = 0x1;
pub const REFRESH_MUSIC: u32 = 0x2;
pub const REFRESH_GAMMA: u32 = 0x4;
pub const REFRESH_FORCE_FEEDBACK: u32 = 0x8;
pub const REFRESH_FF_PLAYER: u32 = 0x10;
pub const REFRESH_CARS: u32 = 0x20;
pub const REFRESH_SPEECH: u32 = 0x40;
pub const REFRESH_ALL: u32 = 0xffff_ffff;

// Defaults flags
pub const DEFAULTS_PLAYER: u32 = 0x1;
pub const DEFAULTS_CAR: u32 = 0x2;
pub const DEFAULTS_OTHER: u32 = 0x4;
pub const DEFAULTS_AUDIO_VIDEO: u32 = 0x8;
pub const DEFAULTS_CLEAR: u32 = 0x80;
pub const DEFAULTS_ALL: u32 = 0xffff;

// Profile / save / garage sizing constants
pub const MAX_PROFILES: usize = 32;
pub const PROFILE_NAME_LENGTH: usize = 0x1f;
pub const PROFILE_SAVE_FILES: usize = 600;
pub const MAX_GARAGE_CARS: usize = 25;
pub const GARAGE_ROOM: usize = 16;

// Cursor options
pub const CURSOR_CROSSHAIR: u32 = 0;
pub const CURSOR_CENTER_POINT: u32 = 1;
pub const CURSOR_BOTH: u32 = 2;

// File magics & versions (VC6 multicharacter constants)
pub const PROFILE_MAGIC: u32 = u32::from_be_bytes(*b"Prof");
pub const PROFILE_VERSION: u32 = 1;
pub const SAVEGAME_MAGIC: u32 = u32::from_be_bytes(*b"SavG");
pub const SAVEGAME_HEAD_MAGIC: u32 = u32::from_be_bytes(*b"GvaS");
pub const SAVEGAME_VERSION: u32 = 0x10;
pub const SAVEGAME_NEW: u32 = 100_000;

// Text database IDs
pub const TEXT_MAFIA: u32 = 0x64;
pub const TEXT_SAVEGAME_NAMES: u32 = 5000;
pub const TEXT_GAME_SAVED: u32 = 0x89b;
pub const TEXT_PLEASE_WAIT: u32 = 0x581;

// Language two-char codes
pub const LANG_CZ: u32 = ((b'c' as u32) << 8) | (b'z' as u32);
pub const LANG_EN: u32 = ((b'e' as u32) << 8) | (b'n' as u32);

// Menu return codes
pub const PROFILESELECT_QUIT: i32 = 0xf;
pub const PROFILESELECT_CHOSEN: i32 = 0x10;
pub const GARAGEMANAGER_AGAIN: i32 = 0x4f9;
pub const GARAGEMANAGER_DONE: i32 = 0x4fa;

// Freeride constants
pub const FREERIDE_ROOF_OFF: u32 = 0x100;
pub const FREERIDE_SMALL_CITY: u32 = 0;
pub const FREERIDE_CITY: u32 = 1;
pub const FREERIDE_COUNTRYSIDE: u32 = 2;
pub const FREERIDE_EXTREME: u32 = 3;

// Stream cipher seed keys
pub const STREAM_KEY1: u32 = 0x2310_1976;
pub const STREAM_KEY2: u32 = 0x1007_2002;

// Replay constants
pub const REPLAY_RECORD_START: i32 = -2;
pub const REPLAY_RECORD: i32 = -1;
pub const REPLAY_OFF: i32 = 0;
pub const REPLAY_PLAY: i32 = 1;
pub const REPLAY_LENGTH: usize = 0x4000;
pub const REPLAY_KEYS: u32 = 0x7f;

// Actor types & states (C_actor.h)
pub const ACTOR_PLAYER: i32 = 2;
pub const ACTOR_CAR: i32 = 4;
pub const ACTOR_RAILWAY: i32 = 8;
pub const ACTOR_ENTITY: i32 = 0x1b;
pub const ACTSTATE_NONE: i32 = 2;

// Car descriptor masks & excluded garage models
pub const CAR_INDEX_MASK: u32 = 0xffff;
pub const CAR_LEVEL_SHIFT: u32 = 16;
pub const CAR_LEVEL_MASK: u32 = 0xff << CAR_LEVEL_SHIFT;
pub const CAR_VARIANT_SHIFT: u32 = 24;
pub const CAR_RACING_BUGATTI: u32 = 0x2b;
pub const CAR_TRUCK_FLATBED: u32 = 0x39;
pub const CAR_TRUCK_COVERED: u32 = 0x3a;
pub const CAR_TRUCK: u32 = 0x3d;

// Credits layout constants
pub const CREDIT_HEADING: u32 = b'A' as u32;
pub const CREDIT_ROLE: u32 = b'B' as u32;
pub const CREDIT_TITLE_NAME: u32 = b'C' as u32;
pub const CREDIT_TITLE_BESIDE: u32 = b'D' as u32;
pub const CREDIT_TWO_NAMES: u32 = b'E' as u32;
pub const CREDIT_TITLE: u32 = b'F' as u32;
pub const CREDIT_NAME: u32 = b'G' as u32;
pub const CREDIT_HEADING_LINE: u32 = b'H' as u32;

pub const OUTTEXT_CENTER: u32 = 1;
pub const OUTTEXT_RIGHT: u32 = 2;

// Binary record sizes
pub const PROFILE_HEAD_BYTES: usize = 0x54;
pub const SAVEGAME_HEAD_BYTES: usize = 0x18;
pub const SAVEGAME_INFO_BYTES: usize = 0x20;
pub const SAVEGAME_GAME_HEAD_BYTES: usize = 0x108;
pub const SAVEGAME_ACTOR_HEAD_BYTES: usize = 0x8c;
pub const CONTROL_BINDING_BYTES: usize = 0x0c;
pub const PROFILE_SETTINGS_BYTES: usize = 0x5c;
pub const UNKNOWN_520_BYTES: usize = 0x9c;
pub const CREDIT_ENTRY_BYTES: usize = 0x8c;
pub const STREAM_HEAD_BYTES: usize = 24;

// Safety caps for deserialization and menu/frame loops
pub const MAX_STREAM_RECORD_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_CREDITS_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_REPLAY_EXTRA_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_SAVE_ACTORS: usize = 8192;
pub const MAX_MENU_ITERATIONS: usize = 1024;
pub const MAX_CREDIT_FRAMES: usize = 1_000_000;

/// Exact text database IDs for the 60 controls (`GLOBAL: GAME 0x6394f0`).
pub const CONTROL_TEXT_IDS: [u32; NUM_CONTROLS] = [
    0x12d, 0x12d, 0x12e, 0x12e, 0x12f, 0x12f, 0x130, 0x130, 0x131, 0x131, 0x133, 0x133, 0x134,
    0x134, 0x135, 0x135, 0x137, 0x137, 0x138, 0x138, 0x13d, 0x13d, 0x13d, 0x13d, 0x13f, 0x140,
    0x141, 0x142, 0x143, 0x144, 0x145, 0x157, 0, 0x14a, 0x14a, 0x14b, 0x14b, 0x14c, 0x14c, 0x14d,
    0x14d, 0x14e, 0x14e, 0x14f, 0x14f, 0x151, 0x151, 0x152, 0x152, 0x153, 0x153, 0x154, 0x154,
    0x155, 0x155, 0x156, 0x156, 0x150, 0x136, 0x158,
];

// ============================================================================
// Binary & numeric helpers
// ============================================================================

fn read_u16_le(bytes: &[u8], offset: usize) -> Option<u16> {
    let slice = bytes.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice = bytes.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_i32_le(bytes: &[u8], offset: usize) -> Option<i32> {
    read_u32_le(bytes, offset).map(|v| v as i32)
}

fn read_f32_le(bytes: &[u8], offset: usize) -> Option<f32> {
    read_u32_le(bytes, offset).map(f32::from_bits)
}

fn write_u16_le(out: &mut [u8], offset: usize, val: u16) {
    if let Some(dst) = out.get_mut(offset..offset + 2) {
        dst.copy_from_slice(&val.to_le_bytes());
    }
}

fn write_u32_le(out: &mut [u8], offset: usize, val: u32) {
    if let Some(dst) = out.get_mut(offset..offset + 4) {
        dst.copy_from_slice(&val.to_le_bytes());
    }
}

fn write_i32_le(out: &mut [u8], offset: usize, val: i32) {
    write_u32_le(out, offset, val as u32);
}

fn write_f32_le(out: &mut [u8], offset: usize, val: f32) {
    write_u32_le(out, offset, val.to_bits());
}

fn c_str_bytes(buf: &[u8]) -> &[u8] {
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    &buf[..end]
}

fn c_str_lossy(buf: &[u8]) -> String {
    String::from_utf8_lossy(c_str_bytes(buf)).into_owned()
}

fn copy_c_str<const N: usize>(dst: &mut [u8; N], src: &[u8]) {
    dst.fill(0);
    if N == 0 {
        return;
    }
    let src_trimmed = c_str_bytes(src);
    let len = src_trimmed.len().min(N - 1);
    dst[..len].copy_from_slice(&src_trimmed[..len]);
    dst[len] = 0;
}

fn sanitize_finite(val: f32, fallback: f32) -> f32 {
    if val.is_finite() {
        val
    } else {
        fallback
    }
}

fn min_f32(a: f32, b: f32) -> f32 {
    let a = sanitize_finite(a, 0.0);
    let b = sanitize_finite(b, 0.0);
    if a.total_cmp(&b) == Ordering::Less {
        a
    } else {
        b
    }
}

fn max_f32(a: f32, b: f32) -> f32 {
    let a = sanitize_finite(a, 0.0);
    let b = sanitize_finite(b, 0.0);
    if a.total_cmp(&b) == Ordering::Greater {
        a
    } else {
        b
    }
}

fn min_vec3(a: Vec3, b: Vec3) -> Vec3 {
    [
        min_f32(a[0], b[0]),
        min_f32(a[1], b[1]),
        min_f32(a[2], b[2]),
    ]
}

fn max_vec3(a: Vec3, b: Vec3) -> Vec3 {
    [
        max_f32(a[0], b[0]),
        max_f32(a[1], b[1]),
        max_f32(a[2], b[2]),
    ]
}

fn format_utf8_language_path(language: u32) -> String {
    let mut chars: Vec<char> = "tables\\textdb_xx.def".chars().collect();
    let hi = ((language >> 8) & 0xff) as u8;
    let lo = (language & 0xff) as u8;
    if chars.len() >= 16 {
        chars[14] = if hi.is_ascii_graphic() {
            hi as char
        } else {
            'x'
        };
        chars[15] = if lo.is_ascii_graphic() {
            lo as char
        } else {
            'x'
        };
    }
    chars.into_iter().collect()
}

// ============================================================================
// Data Structures matching g_loadsave.h
// ============================================================================

/// `G_Profile_FileHead` (`0x54` bytes).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProfileFileHead {
    pub magic: u32,
    pub version: u32,
    pub number: u32,
    pub unknown_c: u32,
    pub name: [u8; 0x34],
    pub freeride_enabled: u32,
    pub freeride_cars: u32,
    pub unknown_4c: u32,
    pub race_cars: u32,
}

impl Default for ProfileFileHead {
    fn default() -> Self {
        Self {
            magic: 0,
            version: 0,
            number: 0,
            unknown_c: 0,
            name: [0u8; 0x34],
            freeride_enabled: 0,
            freeride_cars: 0,
            unknown_4c: 0,
            race_cars: 0,
        }
    }
}

impl ProfileFileHead {
    pub fn name_str(&self) -> String {
        c_str_lossy(&self.name)
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < PROFILE_HEAD_BYTES {
            return None;
        }
        let mut name = [0u8; 0x34];
        name.copy_from_slice(&bytes[0x10..0x44]);
        Some(Self {
            magic: read_u32_le(bytes, 0x00)?,
            version: read_u32_le(bytes, 0x04)?,
            number: read_u32_le(bytes, 0x08)?,
            unknown_c: read_u32_le(bytes, 0x0c)?,
            name,
            freeride_enabled: read_u32_le(bytes, 0x44)?,
            freeride_cars: read_u32_le(bytes, 0x48)?,
            unknown_4c: read_u32_le(bytes, 0x4c)?,
            race_cars: read_u32_le(bytes, 0x50)?,
        })
    }

    pub fn to_bytes(&self) -> ProfileHeadBytes {
        let mut out = [0u8; PROFILE_HEAD_BYTES];
        write_u32_le(&mut out, 0x00, self.magic);
        write_u32_le(&mut out, 0x04, self.version);
        write_u32_le(&mut out, 0x08, self.number);
        write_u32_le(&mut out, 0x0c, self.unknown_c);
        out[0x10..0x44].copy_from_slice(&self.name);
        write_u32_le(&mut out, 0x44, self.freeride_enabled);
        write_u32_le(&mut out, 0x48, self.freeride_cars);
        write_u32_le(&mut out, 0x4c, self.unknown_4c);
        write_u32_le(&mut out, 0x50, self.race_cars);
        out
    }
}

/// `G_SaveGame_FileHead` (`0x18` bytes).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SaveGameFileHead {
    pub magic: u32,
    pub version: u32,
    pub number: u32,
    pub unknown_c: [u8; 8],
    pub mission_name_id: u32,
}

impl SaveGameFileHead {
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < SAVEGAME_HEAD_BYTES {
            return None;
        }
        let mut unknown_c = [0u8; 8];
        unknown_c.copy_from_slice(&bytes[0x0c..0x14]);
        Some(Self {
            magic: read_u32_le(bytes, 0x00)?,
            version: read_u32_le(bytes, 0x04)?,
            number: read_u32_le(bytes, 0x08)?,
            unknown_c,
            mission_name_id: read_u32_le(bytes, 0x14)?,
        })
    }

    pub fn to_bytes(&self) -> SaveGameHeadBytes {
        let mut out = [0u8; SAVEGAME_HEAD_BYTES];
        write_u32_le(&mut out, 0x00, self.magic);
        write_u32_le(&mut out, 0x04, self.version);
        write_u32_le(&mut out, 0x08, self.number);
        out[0x0c..0x14].copy_from_slice(&self.unknown_c);
        write_u32_le(&mut out, 0x14, self.mission_name_id);
        out
    }
}

/// `G_SaveGame_Info` (`0x20` bytes).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SaveGameInfo {
    pub number: u32,
    pub unknown_4: u32,
    pub time: u32,
    pub date: u32,
    pub health: u32,
    pub play_time: u32,
    pub unknown_18: u32,
    pub steal_cars: u32,
}

impl SaveGameInfo {
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < SAVEGAME_INFO_BYTES {
            return None;
        }
        Some(Self {
            number: read_u32_le(bytes, 0x00)?,
            unknown_4: read_u32_le(bytes, 0x04)?,
            time: read_u32_le(bytes, 0x08)?,
            date: read_u32_le(bytes, 0x0c)?,
            health: read_u32_le(bytes, 0x10)?,
            play_time: read_u32_le(bytes, 0x14)?,
            unknown_18: read_u32_le(bytes, 0x18)?,
            steal_cars: read_u32_le(bytes, 0x1c)?,
        })
    }

    pub fn to_bytes(&self) -> SaveGameInfoBytes {
        let mut out = [0u8; SAVEGAME_INFO_BYTES];
        write_u32_le(&mut out, 0x00, self.number);
        write_u32_le(&mut out, 0x04, self.unknown_4);
        write_u32_le(&mut out, 0x08, self.time);
        write_u32_le(&mut out, 0x0c, self.date);
        write_u32_le(&mut out, 0x10, self.health);
        write_u32_le(&mut out, 0x14, self.play_time);
        write_u32_le(&mut out, 0x18, self.unknown_18);
        write_u32_le(&mut out, 0x1c, self.steal_cars);
        out
    }
}

/// `G_SaveGame_GameHead` (`0x108` bytes).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SaveGameGameHead {
    pub mission: [u8; 0x20],
    pub size: u32,
    pub unknown_24: u32,
    pub garage_cars: [u32; MAX_GARAGE_CARS],
    pub shown_cars: [u32; MAX_GARAGE_CARS],
    pub groups_size: u32,
    pub follow_size: u32,
    pub freeride_active: u32,
    pub freeride_police_density: f32,
    pub freeride_traffic_density: f32,
    pub freeride_pedestrian_density: f32,
}

impl Default for SaveGameGameHead {
    fn default() -> Self {
        Self {
            mission: [0u8; 0x20],
            size: 0,
            unknown_24: 0,
            garage_cars: [0u32; MAX_GARAGE_CARS],
            shown_cars: [0u32; MAX_GARAGE_CARS],
            groups_size: 0,
            follow_size: 0,
            freeride_active: 0,
            freeride_police_density: 0.0,
            freeride_traffic_density: 0.0,
            freeride_pedestrian_density: 0.0,
        }
    }
}

impl SaveGameGameHead {
    pub fn mission_str(&self) -> String {
        c_str_lossy(&self.mission)
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < SAVEGAME_GAME_HEAD_BYTES {
            return None;
        }
        let mut mission = [0u8; 0x20];
        mission.copy_from_slice(&bytes[0x00..0x20]);
        let mut garage_cars = [0u32; MAX_GARAGE_CARS];
        let mut shown_cars = [0u32; MAX_GARAGE_CARS];
        for i in 0..MAX_GARAGE_CARS {
            garage_cars[i] = read_u32_le(bytes, 0x28 + i * 4)?;
            shown_cars[i] = read_u32_le(bytes, 0x8c + i * 4)?;
        }
        Some(Self {
            mission,
            size: read_u32_le(bytes, 0x20)?,
            unknown_24: read_u32_le(bytes, 0x24)?,
            garage_cars,
            shown_cars,
            groups_size: read_u32_le(bytes, 0xf0)?,
            follow_size: read_u32_le(bytes, 0xf4)?,
            freeride_active: read_u32_le(bytes, 0xf8)?,
            freeride_police_density: read_f32_le(bytes, 0xfc)?,
            freeride_traffic_density: read_f32_le(bytes, 0x100)?,
            freeride_pedestrian_density: read_f32_le(bytes, 0x104)?,
        })
    }

    pub fn to_bytes(&self) -> SaveGameGameHeadBytes {
        let mut out = [0u8; SAVEGAME_GAME_HEAD_BYTES];
        out[0x00..0x20].copy_from_slice(&self.mission);
        write_u32_le(&mut out, 0x20, self.size);
        write_u32_le(&mut out, 0x24, self.unknown_24);
        for i in 0..MAX_GARAGE_CARS {
            write_u32_le(&mut out, 0x28 + i * 4, self.garage_cars[i]);
            write_u32_le(&mut out, 0x8c + i * 4, self.shown_cars[i]);
        }
        write_u32_le(&mut out, 0xf0, self.groups_size);
        write_u32_le(&mut out, 0xf4, self.follow_size);
        write_u32_le(&mut out, 0xf8, self.freeride_active);
        write_f32_le(&mut out, 0xfc, self.freeride_police_density);
        write_f32_le(&mut out, 0x100, self.freeride_traffic_density);
        write_f32_le(&mut out, 0x104, self.freeride_pedestrian_density);
        out
    }
}

/// `G_SaveGame_ActorHead` (`0x8c` bytes).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SaveGameActorHead {
    pub name: [u8; 0x40],
    pub model: [u8; 0x40],
    pub actor_type: i32,
    pub size: u32,
    pub garage_slot: u32,
}

impl Default for SaveGameActorHead {
    fn default() -> Self {
        Self {
            name: [0u8; 0x40],
            model: [0u8; 0x40],
            actor_type: 0,
            size: 0,
            garage_slot: u32::MAX,
        }
    }
}

impl SaveGameActorHead {
    pub fn name_str(&self) -> String {
        c_str_lossy(&self.name)
    }

    pub fn model_str(&self) -> String {
        c_str_lossy(&self.model)
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < SAVEGAME_ACTOR_HEAD_BYTES {
            return None;
        }
        let mut name = [0u8; 0x40];
        let mut model = [0u8; 0x40];
        name.copy_from_slice(&bytes[0x00..0x40]);
        model.copy_from_slice(&bytes[0x40..0x80]);
        Some(Self {
            name,
            model,
            actor_type: read_i32_le(bytes, 0x80)?,
            size: read_u32_le(bytes, 0x84)?,
            garage_slot: read_u32_le(bytes, 0x88)?,
        })
    }

    pub fn to_bytes(&self) -> SaveGameActorHeadBytes {
        let mut out = [0u8; SAVEGAME_ACTOR_HEAD_BYTES];
        out[0x00..0x40].copy_from_slice(&self.name);
        out[0x40..0x80].copy_from_slice(&self.model);
        write_i32_le(&mut out, 0x80, self.actor_type);
        write_u32_le(&mut out, 0x84, self.size);
        write_u32_le(&mut out, 0x88, self.garage_slot);
        out
    }
}

/// `S_control` (`0x0c` bytes).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ControlBinding {
    pub half: i32,
    pub device: u16,
    pub code: u16,
    pub joy: i32,
}

impl ControlBinding {
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < CONTROL_BINDING_BYTES {
            return None;
        }
        Some(Self {
            half: read_i32_le(bytes, 0x00)?,
            device: read_u16_le(bytes, 0x04)?,
            code: read_u16_le(bytes, 0x06)?,
            joy: read_i32_le(bytes, 0x08)?,
        })
    }

    pub fn to_bytes(&self) -> ControlBindingBytes {
        let mut out = [0u8; CONTROL_BINDING_BYTES];
        write_i32_le(&mut out, 0x00, self.half);
        write_u16_le(&mut out, 0x04, self.device);
        write_u16_le(&mut out, 0x06, self.code);
        write_i32_le(&mut out, 0x08, self.joy);
        out
    }
}

/// `S_profile_settings` (`0x5c` bytes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ProfileSettings {
    pub steering_linearity: f32,
    pub blood_level: f32,
    pub mouse_filter_rate: f32,
    pub mouse_filter_base: f32,
    pub unknown_10: [u8; 4],
    pub aiming_sensitivity_x: f32,
    pub aiming_sensitivity_y: f32,
    pub aiming_speed_x: f32,
    pub sound_volume: f32,
    pub music_volume: f32,
    pub car_volume: f32,
    pub speech_volume: f32,
    pub camera: u32,
    pub car_camera: u32,
    pub gamma: f32,
    pub ff_volume: f32,
    pub ff_suspension: f32,
    pub ff_collisions: f32,
    pub ff_revs: f32,
    pub ff_tire_grip: f32,
    pub ff_player_movement: f32,
    pub cursor: u32,
    pub speedometer_mph: bool,
    pub side_roll: bool,
    pub mouse_inverted: bool,
    pub subtitles: bool,
}

impl ProfileSettings {
    /// Speech volume relative to sound volume (`S_profile_settings::GetSpeechVolume`).
    pub fn get_speech_volume(&self) -> f32 {
        let speech = sanitize_finite(self.speech_volume, 1.0);
        let sound = sanitize_finite(self.sound_volume, 1.0);
        let denom = sound + 0.01;
        let ratio = if denom.is_finite() && denom.abs() > 1e-6 {
            speech / denom
        } else {
            speech / 0.01
        };
        ratio * 0.95 + 0.05
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < PROFILE_SETTINGS_BYTES {
            return None;
        }
        let mut unknown_10 = [0u8; 4];
        unknown_10.copy_from_slice(&bytes[0x10..0x14]);
        Some(Self {
            steering_linearity: read_f32_le(bytes, 0x00)?,
            blood_level: read_f32_le(bytes, 0x04)?,
            mouse_filter_rate: read_f32_le(bytes, 0x08)?,
            mouse_filter_base: read_f32_le(bytes, 0x0c)?,
            unknown_10,
            aiming_sensitivity_x: read_f32_le(bytes, 0x14)?,
            aiming_sensitivity_y: read_f32_le(bytes, 0x18)?,
            aiming_speed_x: read_f32_le(bytes, 0x1c)?,
            sound_volume: read_f32_le(bytes, 0x20)?,
            music_volume: read_f32_le(bytes, 0x24)?,
            car_volume: read_f32_le(bytes, 0x28)?,
            speech_volume: read_f32_le(bytes, 0x2c)?,
            camera: read_u32_le(bytes, 0x30)?,
            car_camera: read_u32_le(bytes, 0x34)?,
            gamma: read_f32_le(bytes, 0x38)?,
            ff_volume: read_f32_le(bytes, 0x3c)?,
            ff_suspension: read_f32_le(bytes, 0x40)?,
            ff_collisions: read_f32_le(bytes, 0x44)?,
            ff_revs: read_f32_le(bytes, 0x48)?,
            ff_tire_grip: read_f32_le(bytes, 0x4c)?,
            ff_player_movement: read_f32_le(bytes, 0x50)?,
            cursor: read_u32_le(bytes, 0x54)?,
            speedometer_mph: bytes[0x58] != 0,
            side_roll: bytes[0x59] != 0,
            mouse_inverted: bytes[0x5a] != 0,
            subtitles: bytes[0x5b] != 0,
        })
    }

    pub fn to_bytes(&self) -> ProfileSettingsBytes {
        let mut out = [0u8; PROFILE_SETTINGS_BYTES];
        write_f32_le(&mut out, 0x00, self.steering_linearity);
        write_f32_le(&mut out, 0x04, self.blood_level);
        write_f32_le(&mut out, 0x08, self.mouse_filter_rate);
        write_f32_le(&mut out, 0x0c, self.mouse_filter_base);
        out[0x10..0x14].copy_from_slice(&self.unknown_10);
        write_f32_le(&mut out, 0x14, self.aiming_sensitivity_x);
        write_f32_le(&mut out, 0x18, self.aiming_sensitivity_y);
        write_f32_le(&mut out, 0x1c, self.aiming_speed_x);
        write_f32_le(&mut out, 0x20, self.sound_volume);
        write_f32_le(&mut out, 0x24, self.music_volume);
        write_f32_le(&mut out, 0x28, self.car_volume);
        write_f32_le(&mut out, 0x2c, self.speech_volume);
        write_u32_le(&mut out, 0x30, self.camera);
        write_u32_le(&mut out, 0x34, self.car_camera);
        write_f32_le(&mut out, 0x38, self.gamma);
        write_f32_le(&mut out, 0x3c, self.ff_volume);
        write_f32_le(&mut out, 0x40, self.ff_suspension);
        write_f32_le(&mut out, 0x44, self.ff_collisions);
        write_f32_le(&mut out, 0x48, self.ff_revs);
        write_f32_le(&mut out, 0x4c, self.ff_tire_grip);
        write_f32_le(&mut out, 0x50, self.ff_player_movement);
        write_u32_le(&mut out, 0x54, self.cursor);
        out[0x58] = u8::from(self.speedometer_mph);
        out[0x59] = u8::from(self.side_roll);
        out[0x5a] = u8::from(self.mouse_inverted);
        out[0x5b] = u8::from(self.subtitles);
        out
    }
}

/// `S_garage_car`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct GarageCar {
    pub car: u32,
    pub actor: Option<ActorId>,
}

/// `S_garage_item`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct GarageItem {
    pub car: u32,
    pub actor: Option<ActorId>,
    pub slot: i32,
}

/// `S_freeride`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FreerideConfig {
    pub car: u32,
    pub flags: u32,
    pub location: u32,
    pub traffic_density: f32,
    pub pedestrian_density: f32,
    pub police_density: f32,
    pub active: bool,
}

/// `GM_LoadProgress` state snapshot held by `LoadSaveClass::progress`.
#[derive(Clone, Debug, PartialEq)]
pub struct LoadProgressState {
    pub title: u32,
    pub mission_part: f32,
    pub mission_name: String,
}

impl LoadProgressState {
    pub fn new(title: u32, mission_part: f32, mission_name: String) -> Self {
        Self {
            title,
            mission_part,
            mission_name,
        }
    }
}

/// `LS3DGAMMARAMP`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GammaRamp {
    pub red: GammaChannel,
    pub green: GammaChannel,
    pub blue: GammaChannel,
}

impl Default for GammaRamp {
    fn default() -> Self {
        Self {
            red: [0u16; 256],
            green: [0u16; 256],
            blue: [0u16; 256],
        }
    }
}

/// Force feedback parameters passed from `Refresh`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ForceFeedbackParams {
    pub volume: f32,
    pub tire_grip: f32,
    pub collisions: f32,
    pub suspension: f32,
    pub revs: f32,
}

/// Parameters for `OutText` / `OutTextScaled`.
#[derive(Clone, Debug, PartialEq)]
pub struct TextDrawParams {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub color: u32,
    pub flags: u32,
    pub font: u32,
}

/// Local system date/time for `SaveGameSave`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct LocalDateTime {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
}

/// Frame transform metadata returned by scene lookup.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SceneFrameInfo {
    pub world_pos: Vec3,
    pub world_dir: Vec3,
}

/// Actor snapshot used by `SaveGameLoad`, `_SaveProc`, `GarageGameDone`, `CarManager`, `DestroyCar`.
#[derive(Clone, Debug, PartialEq)]
pub struct ActorInfo {
    pub id: ActorId,
    pub frame_name: Option<String>,
    pub frame_is_model: bool,
    pub model_file_name: String,
    pub frame_is_on: bool,
    pub actor_type: i32,
    pub is_not_saved: bool,
    pub is_dead: bool,
    pub pos: Vec3,
    pub is_police_model: bool,
    pub is_car_usable: bool,
    pub seat_owners: Vec<Option<(ActorId, i32)>>,
}

/// Result of running the profile selection menu (`GM_ProfileSelect`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProfileMenuResult {
    pub choice: i32,
    pub selected_index: Option<u32>,
}

/// A parsed line from `tables\credits.def` (`G_CreditsStruct`).
#[derive(Clone, Debug, PartialEq)]
pub struct CreditEntry {
    pub credit_type: u32,
    pub y: f32,
    pub title_id: u32,
    pub title: Option<String>,
    pub text: String,
    pub text2: String,
}

impl CreditEntry {
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < CREDIT_ENTRY_BYTES {
            return None;
        }
        Some(Self {
            credit_type: read_u32_le(bytes, 0x00)?,
            y: read_f32_le(bytes, 0x04)?,
            title_id: read_u32_le(bytes, 0x08)?,
            title: None,
            // The PC credit strings are Windows-1250, including names with
            // Czech diacritics. Decode only the occupied part of each field.
            text: lhr_assets::decode_windows1250(c_str_bytes(&bytes[0x0c..0x4c])).ok()?,
            text2: lhr_assets::decode_windows1250(c_str_bytes(&bytes[0x4c..0x8c])).ok()?,
        })
    }
}

// ============================================================================
// G_Stream: encrypted binary stream matching g_loadsave.cpp (0x60b050..0x60b380)
// ============================================================================

#[derive(Clone, Debug)]
pub struct GStream {
    crypt: bool,
    unknown_1: bool,
    key1: u32,
    key2: u32,
    magic: u32,
    head: StreamHeadWords,
    read_data: Option<Vec<u8>>,
    read_cursor: usize,
    write_data: Option<Vec<u8>>,
    pending_buf: Option<Vec<u8>>,
    unknown_2c: bool,
    unknown_2d: bool,
}

impl Default for GStream {
    fn default() -> Self {
        Self::new()
    }
}

impl GStream {
    pub fn new() -> Self {
        Self {
            crypt: false,
            unknown_1: false,
            key1: STREAM_KEY1,
            key2: STREAM_KEY2,
            magic: 0,
            head: [0u32; 6],
            read_data: None,
            read_cursor: 0,
            write_data: None,
            pending_buf: None,
            unknown_2c: false,
            unknown_2d: false,
        }
    }

    pub fn set_params(&mut self, magic: u32, crypt: bool, unknown: bool) {
        self.magic = magic;
        self.crypt = crypt;
        self.unknown_1 = unknown;
    }

    pub fn open_read<H: LoadSaveHost + ?Sized>(&mut self, host: &H, path: &str) -> bool {
        self.key1 = STREAM_KEY1;
        self.key2 = STREAM_KEY2;
        self.write_data = None;
        self.pending_buf = None;
        let Some(data) = host.read_file(path) else {
            self.read_data = None;
            self.read_cursor = 0;
            return false;
        };
        if data.len() < STREAM_HEAD_BYTES {
            self.read_data = None;
            self.read_cursor = 0;
            return false;
        }
        let mut head = [0u32; 6];
        for (i, word) in head.iter_mut().enumerate() {
            *word = read_u32_le(&data[..STREAM_HEAD_BYTES], i * 4).unwrap_or(0);
        }
        if head[0] != self.magic {
            self.read_data = None;
            self.read_cursor = 0;
            return false;
        }
        self.head = head;
        self.read_data = Some(data);
        self.read_cursor = STREAM_HEAD_BYTES;
        true
    }

    pub fn open_write(&mut self) -> bool {
        self.key1 = STREAM_KEY1;
        self.key2 = STREAM_KEY2;
        self.read_data = None;
        self.read_cursor = 0;
        self.pending_buf = None;
        self.head = [self.magic, 0, 1, 0, 0, 0];
        let mut out = Vec::with_capacity(STREAM_HEAD_BYTES + 256);
        for word in self.head {
            out.extend_from_slice(&word.to_le_bytes());
        }
        self.write_data = Some(out);
        true
    }

    pub fn close(&mut self) -> bool {
        self.read_data = None;
        self.read_cursor = 0;
        self.write_data = None;
        self.pending_buf = None;
        self.unknown_2d || self.unknown_2c
    }

    pub fn close_write<H: LoadSaveHost + ?Sized>(&mut self, host: &mut H, path: &str) -> bool {
        let wrote = if let Some(data) = self.write_data.take() {
            host.write_file(path, &data)
        } else {
            false
        };
        let _ = self.close();
        wrote
    }

    pub fn crypt_in_place(&mut self, data: &mut [u8]) {
        for chunk in data.as_chunks_mut::<4>().0 {
            let mut word = u32::from_le_bytes(*chunk);
            self.key2 = self.key2.wrapping_add(word);
            word ^= self.key1;
            self.key1 = self.key1.wrapping_add(self.key2);
            *chunk = word.to_le_bytes();
        }
    }

    pub fn decrypt_in_place(&mut self, data: &mut [u8]) {
        for chunk in data.as_chunks_mut::<4>().0 {
            let mut word = u32::from_le_bytes(*chunk);
            word ^= self.key1;
            self.key2 = self.key2.wrapping_add(word);
            self.key1 = self.key1.wrapping_add(self.key2);
            *chunk = word.to_le_bytes();
        }
    }

    pub fn want_write(&mut self, size: u32) -> Option<&mut [u8]> {
        let len = size as usize;
        if len == 0 || len > MAX_STREAM_RECORD_BYTES {
            self.pending_buf = None;
            return None;
        }
        self.pending_buf = Some(vec![0u8; len]);
        self.pending_buf.as_deref_mut()
    }

    pub fn write(&mut self) {
        let Some(mut buf) = self.pending_buf.take() else {
            return;
        };
        if self.crypt {
            self.crypt_in_place(&mut buf);
        }
        if let Some(out) = self.write_data.as_mut() {
            out.extend_from_slice(&buf);
        }
    }

    pub fn read(&mut self, size: u32) -> Option<Vec<u8>> {
        let len = size as usize;
        if len == 0 || len > MAX_STREAM_RECORD_BYTES {
            return None;
        }
        let remaining = self
            .read_data
            .as_ref()?
            .len()
            .saturating_sub(self.read_cursor);
        if len > remaining {
            return None;
        }
        let mut buf = vec![0u8; len];
        if self.read_adr(&mut buf) != len {
            return None;
        }
        Some(buf)
    }

    pub fn write_adr(&mut self, src: &[u8]) -> usize {
        if src.is_empty() {
            return 0;
        }
        if !self.crypt {
            if let Some(out) = self.write_data.as_mut() {
                out.extend_from_slice(src);
                return src.len();
            }
            return 0;
        }
        let mut data = src.to_vec();
        self.crypt_in_place(&mut data);
        if let Some(out) = self.write_data.as_mut() {
            out.extend_from_slice(&data);
            data.len()
        } else {
            0
        }
    }

    pub fn read_adr(&mut self, dst: &mut [u8]) -> usize {
        if dst.is_empty() {
            return 0;
        }
        let Some(src) = self.read_data.as_ref() else {
            return 0;
        };
        let available = src.len().saturating_sub(self.read_cursor);
        let to_read = dst.len().min(available);
        if to_read == 0 {
            return 0;
        }
        if !self.crypt {
            dst[..to_read].copy_from_slice(&src[self.read_cursor..self.read_cursor + to_read]);
            self.read_cursor = self.read_cursor.saturating_add(to_read);
            return to_read;
        }
        let mut data = src[self.read_cursor..self.read_cursor + to_read].to_vec();
        self.read_cursor = self.read_cursor.saturating_add(to_read);
        self.decrypt_in_place(&mut data);
        dst[..to_read].copy_from_slice(&data);
        to_read
    }
}

// ============================================================================
// Host trait bridging external game subsystems safely
// ============================================================================

pub trait LoadSaveHost {
    // Filesystem & DTA archive access
    fn ensure_dir(&mut self, dir: &str);
    fn read_file(&self, path: &str) -> Option<Vec<u8>>;
    fn write_file(&mut self, path: &str, data: &[u8]) -> bool;
    fn remove_file(&mut self, path: &str) -> bool;
    fn dta_read_file(&self, path: &str) -> Option<Vec<u8>>;

    // Text database
    fn text_db_get_or_none(&self, id: u32) -> Option<String>;
    fn text_db_load(&mut self, path: &str);
    fn text_db_unload(&mut self);

    // Indicators / HUD
    fn indicators_destroy(&mut self);
    fn indicators_language_select(&mut self, language: u32);
    fn indicators_play_time(&self) -> u32;
    fn indicators_radar_add_car(&mut self, actor_id: ActorId, color: u32);
    fn indicators_radar_remove_car(&mut self, actor_id: ActorId);
    fn indicators_fade_in_out(&mut self, fade_in: bool, duration_ms: u32, color: u32);
    fn indicators_load_font(&mut self, credits: bool, mode: u32);
    fn indicators_out_text(&mut self, params: &TextDrawParams);
    fn indicators_out_text_scaled(&mut self, params: &TextDrawParams);
    fn indicators_screen_scale(&self) -> Vec2;
    fn indicators_left_margin(&self) -> Vec2;

    // Materials, audio, controls, graphics
    fn unload_materials(&mut self);
    fn controls_clear(&mut self);
    fn controls_set(&mut self, index: usize, binding: &ControlBinding);
    fn controls_set_mouse_scale(&mut self, x: i32, y: i32, z: i32);
    fn sound_available(&self) -> bool;
    fn sound_set_volume(&mut self, volume: f32);
    fn music_set_volume(&mut self);
    fn vehicle_set_sound_volume(&mut self, volume: f32);
    fn car_set_force_feedback(&mut self, params: &ForceFeedbackParams);
    fn igraph_set_gamma_ramp(&mut self, ramp: &GammaRamp, flags: u32);
    fn igraph_process_win_messages(&mut self);
    fn igraph_update_mouse_data(&mut self);
    fn igraph_update_keyboard_data(&mut self);
    fn igraph_read_key(&mut self) -> u32;
    fn igraph_get_timer(&mut self, min_ms: i32, max_ms: i32) -> i32;
    fn igraph_begin_frame_clear_blend(&mut self);
    fn igraph_end_and_present(&mut self);

    // Car database
    fn car_db_init(&mut self);
    fn car_db_close(&mut self);
    fn car_db_load_details(&mut self);
    fn car_db_unload_details(&mut self);
    fn car_db_repair_index(&self, car: &mut u32);
    fn car_db_get_car_params(&self, car: u32) -> (bool, u32, u32, u32);
    fn car_db_get_car_model(&self, car: u32, second: bool) -> Option<String>;
    fn car_db_get_idx_by_model(&self, model: &str) -> u32;
    fn car_db_get_id_by_actor(&self, actor_id: ActorId) -> u32;
    fn car_db_get_race_cars(&self, car: u32) -> u32;
    fn car_db_get_steal_mask(&self, car: u32) -> u32;

    // Racing replay
    fn racing_load_replay(&mut self, data: &[u8]);

    // Clock
    fn local_system_time(&self) -> LocalDateTime;

    // Menus
    fn execute_profile_select_menu(&mut self, profiles: &[ProfileFileHead]) -> ProfileMenuResult;
    fn execute_garage_end_of_mission_menu(
        &mut self,
        items: &[GarageItem],
        discard: &mut Vec<usize>,
        mission_cars: Option<&[ActorId]>,
    );
    fn execute_garage_manager_menu(
        &mut self,
        items: &[GarageItem],
        destroy: &mut Vec<usize>,
        active: &mut u32,
        cant_get_out: Option<ActorId>,
    ) -> i32;
    fn execute_garage_summary_menu(&mut self, added: &[u32], removed: &[u32]);

    // Mission / Scene / Game / Actors / AI
    fn mission_name(&self) -> String;
    fn mission_is_game_initialized(&self) -> bool;
    fn mission_is_passed(&self) -> bool;
    fn mission_game_done(&mut self);
    fn mission_game_init(&mut self);
    fn mission_game_change_act_state(&mut self);
    fn mission_close(&mut self);
    fn mission_open(&mut self, name: &str, flag1: bool, param: u32, flag2: bool);
    fn mission_load_collision(&mut self, klz_path: &str, flag: bool);
    fn mission_global_program_run(&mut self, name: &str);
    fn mission_game_save_get_size(&self, full: bool) -> u32;
    fn mission_game_save(&self, full: bool) -> Vec<u8>;
    fn mission_game_load_before(&mut self, data: &[u8]);
    fn mission_game_load(&mut self, data: &[u8]);
    fn mission_player_energy(&self) -> Option<(f32, f32, bool)>;
    fn mission_has_player(&self) -> bool;
    fn mission_set_player(&mut self, actor_id: ActorId);

    fn ai_groups_size(&self) -> u32;
    fn ai_groups_save(&self) -> Vec<u8>;
    fn ai_groups_load(&mut self, data: &[u8]);
    fn ai_follow_size(&self) -> u32;
    fn ai_follow_save(&self) -> Vec<u8>;
    fn ai_follow_load(&mut self, data: &[u8]);

    fn scene_find_frame(&self, name: &str) -> Option<SceneFrameInfo>;
    fn scene_find_child_frame(&self, name: &str) -> Option<SceneFrameInfo>;

    fn mission_actors(&self) -> Vec<ActorInfo>;
    fn mission_global_actors(&self) -> Vec<ActorId>;
    fn mission_carried_actors(&self) -> Vec<ActorId>;
    fn mission_active_actors(&self) -> Vec<ActorId>;
    fn mission_inactive_actors(&self) -> Vec<ActorId>;
    fn mission_remove_active_actor(&mut self, actor_id: ActorId);
    fn mission_remove_inactive_actor(&mut self, actor_id: ActorId);
    fn mission_push_inactive_actor(&mut self, actor_id: ActorId);
    fn mission_invalidate_actor(&mut self, actor_id: ActorId, flag: bool);
    fn mission_is_own_actor(&self, actor_id: ActorId) -> bool;
    fn mission_unload_actor(&mut self, actor_id: ActorId);
    fn mission_frm_act_buff_get_actor(
        &mut self,
        model_name: &str,
        actor_type: i32,
    ) -> Option<ActorId>;
    fn mission_frm_act_buff_store_actor(&mut self, actor_id: ActorId, flag: bool);
    fn mission_create_and_init_actor(
        &mut self,
        actor_type: i32,
        frame_name: &str,
        model_name: &str,
        add_to_garage: bool,
    ) -> Option<ActorId>;
    fn mission_spawn_garage_car(
        &mut self,
        slot: usize,
        model_name: &str,
        level: u32,
        park_frame: &SceneFrameInfo,
    ) -> Option<ActorId>;
    fn mission_reuse_garage_car(
        &mut self,
        actor_id: ActorId,
        slot: usize,
        park_frame: &SceneFrameInfo,
    );
    fn mission_spawn_freeride_actors(
        &mut self,
        car_model: &str,
        start_frame: Option<SceneFrameInfo>,
        roof_off: bool,
    );

    fn actor_info(&self, actor_id: ActorId) -> Option<ActorInfo>;
    fn actor_save_get_size(&self, actor_id: ActorId) -> u32;
    fn actor_save(&self, actor_id: ActorId) -> Vec<u8>;
    fn actor_load_guid(&mut self, actor_id: ActorId, data: &[u8]);
    fn actor_load(&mut self, actor_id: ActorId, data: &[u8]);
    fn actor_set_temporary(&mut self, actor_id: ActorId, temp: bool);
    fn actor_human_from_car(&mut self, human_id: ActorId, car_id: ActorId);
    fn actor_deactivate_and_hide_car(&mut self, car_id: ActorId);
    fn actor_game_done_and_release(&mut self, car_id: ActorId);
}

// ============================================================================
// Credits helpers (ParseCredits & RenderOneCredit)
// ============================================================================

pub fn parse_credits<H: LoadSaveHost + ?Sized>(credits: &mut [CreditEntry], host: &H) {
    parse_credits_with_lookup(credits, |id| host.text_db_get_or_none(id));
}

pub(crate) fn parse_credits_with_lookup(
    credits: &mut [CreditEntry],
    lookup: impl Fn(u32) -> Option<String>,
) {
    let mut y = 600.0_f32;
    for entry in credits.iter_mut() {
        entry.title = lookup(entry.title_id);
        entry.y = y;
        let step = match entry.credit_type {
            CREDIT_HEADING => 60.0,
            CREDIT_ROLE => 25.0,
            CREDIT_TITLE_NAME => 80.0,
            CREDIT_TITLE_BESIDE => 25.0,
            CREDIT_TWO_NAMES => 20.0,
            CREDIT_TITLE => 20.0,
            CREDIT_NAME => 25.0,
            CREDIT_HEADING_LINE => 30.0,
            _ => 30.0,
        };
        y += step;
    }
}

pub fn render_one_credit<H: LoadSaveHost + ?Sized>(credit: &CreditEntry, time: f32, host: &mut H) {
    let y = sanitize_finite(credit.y, 0.0) - sanitize_finite(time, 0.0);
    if !y.is_finite() || !(-100.0..=600.0).contains(&y) {
        return;
    }
    let title = credit.title.as_deref().unwrap_or("");
    let emit =
        |host: &mut H, text: &str, x: f32, y_pos: f32, w: f32, h: f32, flags: u32, font: u32| {
            host.indicators_out_text_scaled(&TextDrawParams {
                text: text.to_owned(),
                x,
                y: y_pos,
                width: w,
                height: h,
                color: 0xffff_ffff,
                flags,
                font,
            });
        };
    match credit.credit_type {
        CREDIT_HEADING => {
            emit(host, title, 390.0, y + 30.0, 20.0, 30.0, OUTTEXT_CENTER, 1);
        }
        CREDIT_TITLE_NAME => {
            emit(host, title, 390.0, y + 30.0, 20.0, 25.0, OUTTEXT_CENTER, 1);
            emit(
                host,
                &credit.text,
                390.0,
                y + 60.0,
                20.0,
                25.0,
                OUTTEXT_CENTER,
                0,
            );
        }
        CREDIT_TITLE_BESIDE => {
            emit(host, title, 370.0, y, 20.0, 25.0, OUTTEXT_RIGHT, 1);
            emit(host, &credit.text, 410.0, y + 2.0, 20.0, 20.0, 0, 0);
        }
        CREDIT_TWO_NAMES => {
            emit(host, &credit.text, 0.0, y, 400.0, 20.0, OUTTEXT_CENTER, 0);
            emit(
                host,
                &credit.text2,
                400.0,
                y,
                400.0,
                20.0,
                OUTTEXT_CENTER,
                0,
            );
        }
        CREDIT_TITLE => {
            emit(host, title, 390.0, y + 30.0, 20.0, 20.0, OUTTEXT_CENTER, 1);
        }
        CREDIT_NAME => {
            emit(host, &credit.text, 390.0, y, 20.0, 20.0, OUTTEXT_CENTER, 0);
        }
        CREDIT_HEADING_LINE => {
            emit(host, title, 390.0, y, 20.0, 30.0, OUTTEXT_CENTER, 1);
        }
        _ => {
            // CREDIT_ROLE and any unknown credit type
            emit(host, &credit.text, 370.0, y, 20.0, 25.0, OUTTEXT_RIGHT, 0);
            emit(host, &credit.text2, 410.0, y, 20.0, 25.0, 0, 0);
        }
    }
}

// ============================================================================
// G_LoadSaveClass
// ============================================================================

/// Safe Rust port of `G_LoadSaveClass` (together with its paired globals
/// `profileIgnoreSave`, `freeride`, and the replay buffer).
#[derive(Clone, Debug)]
pub struct LoadSaveClass {
    pub profiles: Vec<ProfileFileHead>,
    pub savegames: Vec<SaveGameFileHead>,
    pub profile: ProfileFileHead,
    pub savegame: SaveGameFileHead,
    pub replay_mode: i32,
    pub unknown_90: bool,
    pub load_failed: bool,
    pub race_cars: u32,
    pub steal_cars: u32,
    pub freeride_cars: u32,
    pub garage: [GarageCar; MAX_GARAGE_CARS],
    pub shown_cars: [u32; MAX_GARAGE_CARS],
    pub show_results: bool,
    pub add_last_stolen: bool,
    pub mission_name_id: u32,
    pub skip_save: bool,
    pub objectives: Vec<u32>,
    pub last_stolen: Option<ActorId>,
    pub cant_get_out: Option<ActorId>,
    pub freeride_enabled: u32,
    pub bindings: [ControlBinding; NUM_CONTROLS],
    pub settings: ProfileSettings,
    pub unknown_520: [u8; UNKNOWN_520_BYTES],
    pub unknown_5bc: [u8; 0x18],
    pub progress: Option<LoadProgressState>,
    // Associated file-scope globals from g_loadsave.cpp
    pub profile_ignore_save: bool,
    pub freeride: FreerideConfig,
    pub replay_buffer: Vec<u32>,
    pub replay_pos: usize,
    pub replay_len: usize,
    pub replay_dword: u32,
}

impl Default for LoadSaveClass {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for LoadSaveClass {
    fn drop(&mut self) {
        self.destroy();
    }
}

impl LoadSaveClass {
    /// `G_LoadSaveClass::G_LoadSaveClass` (`GAME 0x00605140`).
    pub fn new() -> Self {
        Self {
            profiles: Vec::new(),
            savegames: Vec::new(),
            profile: ProfileFileHead::default(),
            savegame: SaveGameFileHead::default(),
            replay_mode: REPLAY_OFF,
            unknown_90: false,
            load_failed: true,
            race_cars: 0,
            steal_cars: 0,
            freeride_cars: 0,
            garage: [GarageCar::default(); MAX_GARAGE_CARS],
            shown_cars: [0u32; MAX_GARAGE_CARS],
            show_results: false,
            add_last_stolen: false,
            mission_name_id: 0,
            skip_save: false,
            objectives: Vec::new(),
            last_stolen: None,
            cant_get_out: None,
            freeride_enabled: FREERIDE_SMALL_CITY,
            bindings: [ControlBinding::default(); NUM_CONTROLS],
            settings: ProfileSettings::default(),
            unknown_520: [0u8; UNKNOWN_520_BYTES],
            unknown_5bc: [0u8; 0x18],
            progress: None,
            profile_ignore_save: true,
            freeride: FreerideConfig::default(),
            replay_buffer: vec![0u32; REPLAY_LENGTH],
            replay_pos: 0,
            replay_len: 0,
            replay_dword: 0,
        }
    }

    /// `G_LoadSaveClass::~G_LoadSaveClass` (`GAME 0x0060ef50`).
    /// Releases owned vectors (`profiles`, `savegames`, `objectives`) and progress UI state.
    pub fn destroy(&mut self) {
        self.profiles.clear();
        self.savegames.clear();
        self.objectives.clear();
        self.progress = None;
    }

    /// `G_LoadSaveClass::SetMissionNameID` (`GAME 0x0047b0d0`).
    pub fn set_mission_name_id(&mut self, id: u32) {
        self.mission_name_id = id;
    }

    /// `G_LoadSaveClass::SaveGameGetSelectedNumber` (`GAME 0x00605e80`).
    pub fn save_game_get_selected_number(&self) -> u32 {
        self.savegame.number
    }

    /// `G_LoadSaveClass::Close` (`GAME 0x00605030`).
    pub fn close<H: LoadSaveHost + ?Sized>(&mut self, host: &mut H) {
        if !self.profile_ignore_save {
            self.profile_save(host);
        }
        host.indicators_destroy();
        host.unload_materials();
        host.text_db_unload();
        host.car_db_close();
    }

    /// `G_LoadSaveClass::ProfileChange` (`GAME 0x00605070`).
    pub fn profile_change<H: LoadSaveHost + ?Sized>(&mut self, host: &mut H) -> bool {
        if !self.profile_ignore_save {
            self.profile_save(host);
        }
        self.profile_enum_files(host);
        let menu_result = host.execute_profile_select_menu(&self.profiles);
        if let Some(idx) = menu_result.selected_index {
            self.profile_select(idx);
        }
        self.profile_enum_release();
        if menu_result.choice == PROFILESELECT_QUIT {
            self.profile_ignore_save = true;
            return false;
        }
        self.profile_load(host);
        self.apply_controls(host);
        self.profile_ignore_save = false;
        true
    }

    /// `G_LoadSaveClass::AllDefault` (`GAME 0x006051e0`).
    pub fn all_default<H: LoadSaveHost + ?Sized>(&mut self, host: &mut H) {
        host.car_db_init();
        self.default_controls(DEFAULTS_ALL);
        self.default_settings(DEFAULTS_ALL);
        self.unknown_520.fill(0);
        self.race_cars_disable(u32::MAX);
        self.race_cars_enable(1);
        self.settings.camera = 1;
        self.settings.car_camera = 7;
        self.freeride_enabled = FREERIDE_SMALL_CITY;
        self.freeride_cars = 0;
        self.save_game_new_game();
    }

    /// `G_LoadSaveClass::ProfileEnumFiles` (`GAME 0x00605260`).
    pub fn profile_enum_files<H: LoadSaveHost + ?Sized>(&mut self, host: &H) -> &[ProfileFileHead] {
        self.profiles.clear();
        let mut stream = GStream::new();
        stream.set_params(PROFILE_MAGIC, true, false);
        for i in 0..MAX_PROFILES {
            let path = format!("savegame\\mafia{:03}.sav", i);
            if stream.open_read(host, &path) {
                let mut buf = [0u8; PROFILE_HEAD_BYTES];
                if stream.read_adr(&mut buf) == PROFILE_HEAD_BYTES {
                    if let Some(mut head) = ProfileFileHead::from_bytes(&buf) {
                        head.number = i as u32;
                        self.profiles.push(head);
                    }
                }
                stream.close();
            }
        }
        &self.profiles
    }

    /// `G_LoadSaveClass::ProfileEnumRelease` (`GAME 0x00605530`).
    pub fn profile_enum_release(&mut self) {
        self.profiles.clear();
    }

    /// `G_LoadSaveClass::ProfileSelect` (`GAME 0x00605570`).
    pub fn profile_select(&mut self, index: u32) {
        if let Some(&chosen) = self.profiles.get(index as usize) {
            self.profile = chosen;
        }
    }

    /// `G_LoadSaveClass::ProfileCreate` (`GAME 0x006055c0`).
    pub fn profile_create<H: LoadSaveHost + ?Sized>(&mut self, name: &str, host: &mut H) -> bool {
        let mut head = ProfileFileHead::default();
        let raw_name = c_str_bytes(name.as_bytes());
        let copy_len = raw_name.len().min(PROFILE_NAME_LENGTH);
        head.name[..copy_len].copy_from_slice(&raw_name[..copy_len]);
        head.name[PROFILE_NAME_LENGTH] = 0;

        for p in &self.profiles {
            if raw_name.eq_ignore_ascii_case(c_str_bytes(&p.name)) {
                return false;
            }
        }

        let mut number: u32 = 0;
        loop {
            let last = number;
            for p in &self.profiles {
                if number == p.number {
                    number = number.saturating_add(1);
                }
            }
            if number == last || number == u32::MAX {
                break;
            }
        }
        head.number = number;
        host.ensure_dir("savegame");
        let mut stream = GStream::new();
        stream.set_params(PROFILE_MAGIC, true, false);
        let path = format!("savegame\\mafia{:03}.sav", number);
        if stream.open_write() {
            stream.write_adr(&head.to_bytes());
            stream.close_write(host, &path);
        }
        self.profiles.push(head);
        let last_idx = self.profiles.len().saturating_sub(1) as u32;
        self.profile_select(last_idx);
        true
    }

    /// `G_LoadSaveClass::ProfileDelete` (`GAME 0x00605740`).
    pub fn profile_delete<H: LoadSaveHost + ?Sized>(&mut self, index: u32, host: &mut H) {
        let idx = index as usize;
        if idx >= self.profiles.len() {
            return;
        }
        let number = self.profiles[idx].number;
        let path = format!("savegame\\mafia{:03}.sav", number);
        host.remove_file(&path);
        for i in 0..PROFILE_SAVE_FILES {
            let save_path = format!("savegame\\mafia{:03}.{:03}", number, i);
            host.remove_file(&save_path);
        }
        self.profiles.remove(idx);
    }

    /// `G_LoadSaveClass::ProfileLoad` (`GAME 0x006057f0`).
    pub fn profile_load<H: LoadSaveHost + ?Sized>(&mut self, host: &mut H) {
        let mut stream = GStream::new();
        let number = self.profile.number;
        stream.set_params(PROFILE_MAGIC, true, false);
        let path = format!("savegame\\mafia{:03}.sav", number);
        self.load_failed = true;
        if stream.open_read(host, &path) {
            let mut head_buf = [0u8; PROFILE_HEAD_BYTES];
            if stream.read_adr(&mut head_buf) == PROFILE_HEAD_BYTES {
                if let Some(mut head) = ProfileFileHead::from_bytes(&head_buf) {
                    head.number = number;
                    if head.magic == PROFILE_MAGIC && head.version == PROFILE_VERSION {
                        let mut bind_buf = vec![0u8; NUM_CONTROLS * CONTROL_BINDING_BYTES];
                        let _ = stream.read_adr(&mut bind_buf);
                        let mut settings_buf = [0u8; PROFILE_SETTINGS_BYTES];
                        let _ = stream.read_adr(&mut settings_buf);
                        let mut unk_buf = [0u8; UNKNOWN_520_BYTES];
                        if stream.read_adr(&mut unk_buf) == UNKNOWN_520_BYTES {
                            let mut end_buf = [0u8; 4];
                            if stream.read_adr(&mut end_buf) == 0 {
                                // Atomic staging before commit
                                let mut staged_bindings = [ControlBinding::default(); NUM_CONTROLS];
                                let mut ok = true;
                                for (i, slot) in staged_bindings.iter_mut().enumerate() {
                                    if let Some(b) = ControlBinding::from_bytes(
                                        &bind_buf[i * CONTROL_BINDING_BYTES..],
                                    ) {
                                        *slot = b;
                                    } else {
                                        ok = false;
                                        break;
                                    }
                                }
                                if let (true, Some(staged_settings)) =
                                    (ok, ProfileSettings::from_bytes(&settings_buf))
                                {
                                    self.profile = head;
                                    self.bindings = staged_bindings;
                                    self.settings = staged_settings;
                                    self.unknown_520 = unk_buf;
                                    self.race_cars = self.profile.race_cars;
                                    self.freeride_enabled = self.profile.freeride_enabled;
                                    self.freeride_cars = self.profile.freeride_cars;
                                    self.load_failed = false;

                                    // Exact PC sniper-mode binding quirk (g_loadsave.cpp:334-346)
                                    let sniper_binding = self.bindings[CTRL_SNIPER];
                                    if self.find_binding(
                                        CTRL_SNIPER as i32,
                                        &sniper_binding,
                                        false,
                                        NUM_CONTROLS as i32,
                                    ) >= 0
                                    {
                                        let key = ControlBinding {
                                            device: CONTROL_KEY,
                                            code: DIK_R,
                                            joy: 0,
                                            half: CONTROL_AXIS_FULL,
                                        };
                                        if self.find_binding(CTRL_SNIPER as i32, &key, false, -1)
                                            >= 0
                                        {
                                            self.set_binding(
                                                CTRL_SNIPER as i32,
                                                CONTROL_NONE,
                                                0,
                                                0,
                                                CONTROL_AXIS_FULL,
                                            );
                                        } else {
                                            self.set_binding(
                                                CTRL_SNIPER as i32,
                                                CONTROL_KEY,
                                                DIK_R,
                                                0,
                                                CONTROL_AXIS_FULL,
                                            );
                                        }
                                        self.apply_controls(host);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            stream.close();
        }
        if self.load_failed {
            self.all_default(host);
        }
        self.refresh(REFRESH_ALL, host);
        self.freeride_store_a(1, 0, 1.0, 1.0, 1.0);
        self.freeride_store_b(0);
        self.skip_save = false;
    }

    /// `G_LoadSaveClass::ProfileSave` (`GAME 0x006059f0`).
    pub fn profile_save<H: LoadSaveHost + ?Sized>(&mut self, host: &mut H) {
        let mut stream = GStream::new();
        stream.set_params(PROFILE_MAGIC, true, false);
        let path = format!("savegame\\mafia{:03}.sav", self.profile.number);
        if stream.open_write() {
            self.profile.magic = PROFILE_MAGIC;
            self.profile.version = PROFILE_VERSION;
            self.profile.unknown_c = 0;
            self.profile.race_cars = self.race_cars;
            self.profile.unknown_4c = 0;
            self.profile.freeride_enabled = self.freeride_enabled;
            self.profile.freeride_cars = self.freeride_cars;
            stream.write_adr(&self.profile.to_bytes());
            let mut bind_buf = Vec::with_capacity(NUM_CONTROLS * CONTROL_BINDING_BYTES);
            for b in &self.bindings {
                bind_buf.extend_from_slice(&b.to_bytes());
            }
            stream.write_adr(&bind_buf);
            stream.write_adr(&self.settings.to_bytes());
            stream.write_adr(&self.unknown_520);
            stream.close_write(host, &path);
        }
    }

    /// `G_LoadSaveClass::SaveGameEnumFiles` (`GAME 0x00605b20`).
    pub fn save_game_enum_files<H: LoadSaveHost + ?Sized>(
        &mut self,
        host: &H,
    ) -> &[SaveGameFileHead] {
        let mut stream = GStream::new();
        stream.set_params(SAVEGAME_MAGIC, true, false);
        self.savegames.clear();
        for i in 0..PROFILE_SAVE_FILES {
            if host
                .text_db_get_or_none(TEXT_SAVEGAME_NAMES.wrapping_add(i as u32))
                .is_none()
            {
                continue;
            }
            let path = format!("savegame\\mafia{:03}.{:03}", self.profile.number, i);
            if stream.open_read(host, &path) {
                let mut buf = [0u8; SAVEGAME_HEAD_BYTES];
                if stream.read_adr(&mut buf) == SAVEGAME_HEAD_BYTES {
                    if let Some(mut head) = SaveGameFileHead::from_bytes(&buf) {
                        if head.magic == SAVEGAME_HEAD_MAGIC && head.version == SAVEGAME_VERSION {
                            head.number = i as u32;
                            self.savegames.push(head);
                        }
                    }
                }
                stream.close();
            }
        }
        &self.savegames
    }

    /// `G_LoadSaveClass::SaveGameEnumRelease` helper.
    pub fn save_game_enum_release(&mut self) {
        self.savegames.clear();
    }

    /// `G_LoadSaveClass::SaveGameSelect` helper.
    pub fn save_game_select(&mut self, index: u32) {
        if let Some(&chosen) = self.savegames.get(index as usize) {
            self.savegame = chosen;
        }
    }

    /// `G_LoadSaveClass::SaveGameCreate` helper.
    pub fn save_game_create(&mut self, number: u32) {
        let mut head = SaveGameFileHead::default();
        if number < SAVEGAME_NEW {
            head.number = number;
            if let Some(idx) = self.savegames.iter().position(|s| s.number == number) {
                self.save_game_select(idx as u32);
            } else {
                self.savegames.push(head);
                self.save_game_select((self.savegames.len() - 1) as u32);
            }
        } else {
            let mut n: u32 = 1;
            while self.savegames.iter().any(|s| s.number == n) && n < u32::MAX {
                n = n.saturating_add(1);
            }
            head.number = n;
            self.savegames.push(head);
            self.save_game_select((self.savegames.len() - 1) as u32);
        }
    }

    /// `G_LoadSaveClass::SaveGameNewGame` helper.
    pub fn save_game_new_game(&mut self) {
        self.last_stolen = None;
        self.steal_cars = 0;
        self.garage_clear();
        self.freeride.active = false;
    }

    /// `G_LoadSaveClass::SaveGameLoadHeader` (`GAME 0x00606020`).
    pub fn save_game_load_header<H: LoadSaveHost + ?Sized>(
        &self,
        index: u32,
        head: &mut SaveGameFileHead,
        info: &mut SaveGameInfo,
        host: &H,
    ) {
        let mut stream = GStream::new();
        stream.set_params(SAVEGAME_MAGIC, true, false);
        let Some(entry) = self.savegames.get(index as usize) else {
            return;
        };
        *head = SaveGameFileHead::default();
        *info = SaveGameInfo::default();
        let path = format!(
            "savegame\\mafia{:03}.{:03}",
            self.profile.number, entry.number
        );
        if stream.open_read(host, &path) {
            let mut head_buf = [0u8; SAVEGAME_HEAD_BYTES];
            if stream.read_adr(&mut head_buf) == SAVEGAME_HEAD_BYTES {
                if let Some(parsed_head) = SaveGameFileHead::from_bytes(&head_buf) {
                    if parsed_head.magic == SAVEGAME_HEAD_MAGIC {
                        *head = parsed_head;
                        if head.version == SAVEGAME_VERSION {
                            let mut info_buf = [0u8; SAVEGAME_INFO_BYTES];
                            if stream.read_adr(&mut info_buf) == SAVEGAME_INFO_BYTES {
                                if let Some(parsed_info) = SaveGameInfo::from_bytes(&info_buf) {
                                    *info = parsed_info;
                                }
                            }
                        }
                    }
                }
            }
        }
        stream.close();
    }

    /// `G_LoadSaveClass::SaveGameLoad` (`GAME 0x00606150`).
    pub fn save_game_load<H: LoadSaveHost + ?Sized>(&mut self, host: &mut H) {
        let mut stream = GStream::new();
        self.freeride_store_b(0);
        stream.set_params(SAVEGAME_MAGIC, true, false);
        let path = format!(
            "savegame\\mafia{:03}.{:03}",
            self.profile.number, self.savegame.number
        );

        if stream.open_read(host, &path) {
            let mut header_valid = false;
            // Pass 1: mission open, garage repair, freeride restore, pre-init game data, actor spawn
            'pass1: {
                let mut sg_buf = [0u8; SAVEGAME_HEAD_BYTES];
                if stream.read_adr(&mut sg_buf) != SAVEGAME_HEAD_BYTES {
                    break 'pass1;
                }
                let Some(sg_head) = SaveGameFileHead::from_bytes(&sg_buf) else {
                    break 'pass1;
                };
                if sg_head.magic != SAVEGAME_HEAD_MAGIC || sg_head.version != SAVEGAME_VERSION {
                    break 'pass1;
                }
                self.savegame = sg_head;
                header_valid = true;
                host.mission_game_done();
                let Some(info_bytes) = stream.read(SAVEGAME_INFO_BYTES as u32) else {
                    break 'pass1;
                };
                if let Some(info) = SaveGameInfo::from_bytes(&info_bytes) {
                    self.steal_cars = info.steal_cars;
                }
                let mut gh_buf = [0u8; SAVEGAME_GAME_HEAD_BYTES];
                if stream.read_adr(&mut gh_buf) != SAVEGAME_GAME_HEAD_BYTES {
                    break 'pass1;
                }
                let Some(head) = SaveGameGameHead::from_bytes(&gh_buf) else {
                    break 'pass1;
                };
                let mission_name = head.mission_str();
                if mission_name != host.mission_name() {
                    self.progress = Some(LoadProgressState::new(0, 0.7, mission_name.clone()));
                    host.mission_close();
                    host.mission_open(&mission_name, false, u32::MAX, true);
                } else {
                    self.progress = Some(LoadProgressState::new(0, 0.0, mission_name.clone()));
                }
                let klz_name = format!("missions\\{}\\tree.klz", mission_name);
                host.mission_load_collision(&klz_name, true);
                host.car_db_load_details();
                for i in 0..MAX_GARAGE_CARS {
                    self.shown_cars[i] = head.shown_cars[i] & !CAR_LEVEL_MASK;
                    self.garage[i].actor = None;
                    self.garage[i].car = head.garage_cars[i] & !CAR_LEVEL_MASK;
                    host.car_db_repair_index(&mut self.shown_cars[i]);
                    host.car_db_repair_index(&mut self.garage[i].car);
                }
                host.car_db_unload_details();
                self.freeride.active = head.freeride_active != 0;
                self.freeride.police_density = sanitize_finite(head.freeride_police_density, 1.0);
                self.freeride.traffic_density = sanitize_finite(head.freeride_traffic_density, 1.0);
                self.freeride.pedestrian_density =
                    sanitize_finite(head.freeride_pedestrian_density, 1.0);
                if head.size > 0 {
                    let Some(data) = stream.read(head.size) else {
                        break 'pass1;
                    };
                    host.mission_game_load_before(&data);
                }
                if head.groups_size > 0 && stream.read(head.groups_size).is_none() {
                    break 'pass1;
                }
                if head.follow_size > 0 && stream.read(head.follow_size).is_none() {
                    break 'pass1;
                }

                for _ in 0..MAX_SAVE_ACTORS {
                    let mut ah_buf = [0u8; SAVEGAME_ACTOR_HEAD_BYTES];
                    if stream.read_adr(&mut ah_buf) != SAVEGAME_ACTOR_HEAD_BYTES {
                        break;
                    }
                    let Some(actor_head) = SaveGameActorHead::from_bytes(&ah_buf) else {
                        break;
                    };
                    if actor_head.size > 0 && stream.read(actor_head.size).is_none() {
                        break;
                    }
                    let target_name = actor_head.name_str();
                    let actors = host.mission_actors();
                    let found = actors
                        .iter()
                        .find(|a| a.frame_name.as_deref() == Some(target_name.as_str()));
                    let garage_slot = actor_head.garage_slot as usize;
                    if let Some(existing) = found {
                        if garage_slot < MAX_GARAGE_CARS {
                            self.garage[garage_slot].actor = Some(existing.id);
                        }
                    } else {
                        let in_garage = garage_slot < MAX_GARAGE_CARS;
                        if let Some(created_id) = host.mission_create_and_init_actor(
                            actor_head.actor_type,
                            &target_name,
                            &actor_head.model_str(),
                            in_garage,
                        ) {
                            if in_garage {
                                self.garage[garage_slot].actor = Some(created_id);
                            }
                        }
                    }
                }
            }
            stream.close();

            if !header_valid {
                return;
            }

            host.mission_game_init();
            self.progress = None;

            // Pass 2: restore actor GUIDs
            if stream.open_read(host, &path) {
                'pass2: {
                    let mut sg_buf = [0u8; SAVEGAME_HEAD_BYTES];
                    if stream.read_adr(&mut sg_buf) != SAVEGAME_HEAD_BYTES {
                        break 'pass2;
                    }
                    let Some(sg_head) = SaveGameFileHead::from_bytes(&sg_buf) else {
                        break 'pass2;
                    };
                    if sg_head.magic != SAVEGAME_HEAD_MAGIC || sg_head.version != SAVEGAME_VERSION {
                        break 'pass2;
                    }
                    self.savegame = sg_head;
                    if stream.read(SAVEGAME_INFO_BYTES as u32).is_none() {
                        break 'pass2;
                    }
                    let mut gh_buf = [0u8; SAVEGAME_GAME_HEAD_BYTES];
                    if stream.read_adr(&mut gh_buf) != SAVEGAME_GAME_HEAD_BYTES {
                        break 'pass2;
                    }
                    let Some(head) = SaveGameGameHead::from_bytes(&gh_buf) else {
                        break 'pass2;
                    };
                    if head.size > 0 && stream.read(head.size).is_none() {
                        break 'pass2;
                    }
                    if head.groups_size > 0 && stream.read(head.groups_size).is_none() {
                        break 'pass2;
                    }
                    if head.follow_size > 0 && stream.read(head.follow_size).is_none() {
                        break 'pass2;
                    }
                    for _ in 0..MAX_SAVE_ACTORS {
                        let mut ah_buf = [0u8; SAVEGAME_ACTOR_HEAD_BYTES];
                        if stream.read_adr(&mut ah_buf) != SAVEGAME_ACTOR_HEAD_BYTES {
                            break;
                        }
                        let Some(actor_head) = SaveGameActorHead::from_bytes(&ah_buf) else {
                            break;
                        };
                        let data = if actor_head.size == 0 {
                            Vec::new()
                        } else {
                            let Some(bytes) = stream.read(actor_head.size) else {
                                break;
                            };
                            bytes
                        };
                        let target_name = actor_head.name_str();
                        let actors = host.mission_actors();
                        if let Some(found) = actors
                            .iter()
                            .find(|a| a.frame_name.as_deref() == Some(target_name.as_str()))
                        {
                            host.actor_load_guid(found.id, &data);
                        }
                    }
                }
                stream.close();
            }

            // Pass 3: restore game state, actors, AI groups and follow manager
            if stream.open_read(host, &path) {
                'pass3: {
                    let mut sg_buf = [0u8; SAVEGAME_HEAD_BYTES];
                    if stream.read_adr(&mut sg_buf) != SAVEGAME_HEAD_BYTES {
                        break 'pass3;
                    }
                    let Some(sg_head) = SaveGameFileHead::from_bytes(&sg_buf) else {
                        break 'pass3;
                    };
                    if sg_head.magic != SAVEGAME_HEAD_MAGIC || sg_head.version != SAVEGAME_VERSION {
                        break 'pass3;
                    }
                    self.savegame = sg_head;
                    if stream.read(SAVEGAME_INFO_BYTES as u32).is_none() {
                        break 'pass3;
                    }
                    let mut gh_buf = [0u8; SAVEGAME_GAME_HEAD_BYTES];
                    if stream.read_adr(&mut gh_buf) != SAVEGAME_GAME_HEAD_BYTES {
                        break 'pass3;
                    }
                    let Some(head) = SaveGameGameHead::from_bytes(&gh_buf) else {
                        break 'pass3;
                    };
                    if head.size > 0 {
                        let Some(data) = stream.read(head.size) else {
                            break 'pass3;
                        };
                        host.mission_game_load(&data);
                    }
                    let groups = if head.groups_size > 0 {
                        let Some(data) = stream.read(head.groups_size) else {
                            break 'pass3;
                        };
                        Some(data)
                    } else {
                        None
                    };
                    let follow = if head.follow_size > 0 {
                        let Some(data) = stream.read(head.follow_size) else {
                            break 'pass3;
                        };
                        Some(data)
                    } else {
                        None
                    };
                    for _ in 0..MAX_SAVE_ACTORS {
                        let mut ah_buf = [0u8; SAVEGAME_ACTOR_HEAD_BYTES];
                        if stream.read_adr(&mut ah_buf) != SAVEGAME_ACTOR_HEAD_BYTES {
                            break;
                        }
                        let Some(actor_head) = SaveGameActorHead::from_bytes(&ah_buf) else {
                            break;
                        };
                        let data = if actor_head.size == 0 {
                            Vec::new()
                        } else {
                            let Some(bytes) = stream.read(actor_head.size) else {
                                break;
                            };
                            bytes
                        };
                        let target_name = actor_head.name_str();
                        let actors = host.mission_actors();
                        if let Some(found) = actors
                            .iter()
                            .find(|a| a.frame_name.as_deref() == Some(target_name.as_str()))
                        {
                            if found.actor_type == ACTOR_PLAYER && !host.mission_has_player() {
                                host.mission_set_player(found.id);
                            }
                            host.actor_load(found.id, &data);
                        }
                    }
                    if let Some(groups_data) = groups {
                        host.ai_groups_load(&groups_data);
                    }
                    if let Some(follow_data) = follow {
                        host.ai_follow_load(&follow_data);
                    }
                }
                stream.close();
            }
        }

        self.skip_save = true;
        host.mission_game_change_act_state();
        host.mission_global_program_run("GameAfterLoad");
    }

    /// `G_LoadSaveClass::_SaveProc` (`GAME 0x00606d80`).
    pub fn save_proc<H: LoadSaveHost + ?Sized>(
        &self,
        stream: &mut GStream,
        actor_id: ActorId,
        head: &mut SaveGameActorHead,
        size: u32,
        host: &H,
    ) {
        if (size as usize) > MAX_STREAM_RECORD_BYTES {
            return;
        }
        let Some(info) = host.actor_info(actor_id) else {
            return;
        };
        let Some(frame_name) = info.frame_name.as_deref() else {
            return;
        };
        copy_c_str(&mut head.name, frame_name.as_bytes());
        head.size = size;
        head.actor_type = info.actor_type;
        if info.frame_is_model {
            let file_name = info.model_file_name.as_str();
            let base = file_name
                .rsplit_once('\\')
                .or_else(|| file_name.rsplit_once('/'))
                .map_or(file_name, |(_, tail)| tail);
            copy_c_str(&mut head.model, base.as_bytes());
        } else {
            head.model[0] = 0;
        }
        head.garage_slot = u32::MAX;
        if head.actor_type == ACTOR_CAR {
            for (i, slot) in self.garage.iter().enumerate() {
                if slot.actor == Some(actor_id) {
                    head.garage_slot = i as u32;
                    break;
                }
            }
        }
        stream.write_adr(&head.to_bytes());
        let saved_bytes = host.actor_save(actor_id);
        if let Some(buf) = stream.want_write(size) {
            let copy_len = saved_bytes.len().min(buf.len());
            buf[..copy_len].copy_from_slice(&saved_bytes[..copy_len]);
        }
        stream.write();
    }

    /// `G_LoadSaveClass::SaveGameSave` (`GAME 0x00606ea0`).
    pub fn save_game_save<H: LoadSaveHost + ?Sized>(&mut self, full: bool, host: &mut H) {
        let mut stream = GStream::new();
        stream.set_params(SAVEGAME_MAGIC, true, false);
        let path = format!(
            "savegame\\mafia{:03}.{:03}",
            self.profile.number, self.savegame.number
        );
        if !stream.open_write() {
            return;
        }
        self.savegame.magic = SAVEGAME_HEAD_MAGIC;
        self.savegame.version = SAVEGAME_VERSION;
        self.savegame.mission_name_id = self.mission_name_id;
        stream.write_adr(&self.savegame.to_bytes());

        let mut info = SaveGameInfo {
            number: self.savegame.number,
            ..SaveGameInfo::default()
        };
        if host.mission_is_game_initialized() {
            if let Some((energy, max_energy, dead)) = host.mission_player_energy() {
                let health = if max_energy.is_finite() && max_energy > 0.0 && energy.is_finite() {
                    let pct = (energy / max_energy) * 100.0;
                    if pct.is_finite() && pct > 0.0 {
                        pct.min(u32::MAX as f32) as u32
                    } else {
                        0
                    }
                } else {
                    0
                };
                info.health = if !dead && health < 1 { 1 } else { health };
            } else {
                info.health = 100;
            }
        } else {
            info.health = 100;
        }
        info.play_time = host.indicators_play_time();
        let st = host.local_system_time();
        info.time = ((st.hour as u32) << 16) | ((st.minute as u32) << 8) | (st.second as u32);
        info.date = ((st.year as u32) << 16) | ((st.month as u32) << 8) | (st.day as u32);
        info.steal_cars = self.steal_cars;
        stream.write_adr(&info.to_bytes());

        let size = host.mission_game_save_get_size(full);
        let groups_size = host.ai_groups_size();
        let follow_size = host.ai_follow_size();
        if (size as usize) > MAX_STREAM_RECORD_BYTES
            || (groups_size as usize) > MAX_STREAM_RECORD_BYTES
            || (follow_size as usize) > MAX_STREAM_RECORD_BYTES
        {
            stream.close();
            return;
        }
        let mut game_head = SaveGameGameHead::default();
        copy_c_str(&mut game_head.mission, host.mission_name().as_bytes());
        for i in 0..MAX_GARAGE_CARS {
            game_head.garage_cars[i] = self.garage[i].car & !CAR_LEVEL_MASK;
            game_head.shown_cars[i] = self.shown_cars[i] & !CAR_LEVEL_MASK;
        }
        game_head.size = size;
        game_head.groups_size = groups_size;
        game_head.follow_size = follow_size;
        game_head.freeride_active = u32::from(self.freeride.active);
        game_head.freeride_police_density = self.freeride.police_density;
        game_head.freeride_traffic_density = self.freeride.traffic_density;
        game_head.freeride_pedestrian_density = self.freeride.pedestrian_density;
        stream.write_adr(&game_head.to_bytes());

        let game_bytes = host.mission_game_save(full);
        if let Some(buf) = stream.want_write(size) {
            let copy_len = game_bytes.len().min(buf.len());
            buf[..copy_len].copy_from_slice(&game_bytes[..copy_len]);
        }
        stream.write();

        if game_head.groups_size > 0 {
            let group_bytes = host.ai_groups_save();
            if let Some(buf) = stream.want_write(game_head.groups_size) {
                let copy_len = group_bytes.len().min(buf.len());
                buf[..copy_len].copy_from_slice(&group_bytes[..copy_len]);
            }
            stream.write();
        }
        if game_head.follow_size > 0 {
            let follow_bytes = host.ai_follow_save();
            if let Some(buf) = stream.want_write(game_head.follow_size) {
                let copy_len = follow_bytes.len().min(buf.len());
                buf[..copy_len].copy_from_slice(&follow_bytes[..copy_len]);
            }
            stream.write();
        }

        let carried = host.mission_carried_actors();
        if full || !carried.is_empty() {
            let actors = if full {
                host.mission_global_actors()
            } else {
                carried
            };
            let mut head = SaveGameActorHead::default();
            for &actor_id in &actors {
                if let Some(actor_info) = host.actor_info(actor_id) {
                    if (actor_info.actor_type == ACTOR_CAR
                        || actor_info.actor_type == ACTOR_RAILWAY)
                        && !actor_info.is_not_saved
                    {
                        let actor_size = host.actor_save_get_size(actor_id);
                        if actor_size > 0 {
                            self.save_proc(&mut stream, actor_id, &mut head, actor_size, host);
                        }
                    }
                }
            }
            for &actor_id in &actors {
                if let Some(actor_info) = host.actor_info(actor_id) {
                    if actor_info.actor_type != ACTOR_CAR
                        && actor_info.actor_type != ACTOR_RAILWAY
                        && !actor_info.is_not_saved
                    {
                        let actor_size = host.actor_save_get_size(actor_id);
                        if actor_size > 0 {
                            self.save_proc(&mut stream, actor_id, &mut head, actor_size, host);
                        }
                    }
                }
            }
        }
        stream.close_write(host, &path);
    }

    /// `G_LoadSaveClass::LanguageSelect` (`GAME 0x00607360`).
    pub fn language_select<H: LoadSaveHost + ?Sized>(&self, mut language: u32, host: &mut H) {
        if language == u32::MAX {
            if host.mission_is_game_initialized() {
                return;
            }
            language = LANG_CZ;
        }
        let path = format_utf8_language_path(language);
        host.text_db_load(&path);
        host.indicators_language_select(language);
    }

    /// `G_LoadSaveClass::SetBinding` helper.
    pub fn set_binding(&mut self, index: i32, device: u16, code: u16, joy: i32, half: i32) {
        if (0..NUM_CONTROLS as i32).contains(&index) {
            let b = &mut self.bindings[index as usize];
            b.device = device;
            b.code = code;
            b.joy = joy;
            b.half = half;
        }
    }

    /// `G_LoadSaveClass::SetOppositeBinding` (`GAME 0x00607400`).
    pub fn set_opposite_binding(&mut self, index: i32, control: &ControlBinding) {
        if !(0..NUM_CONTROLS as i32).contains(&index) {
            return;
        }
        if control.device == CONTROL_JOY {
            let b = &mut self.bindings[index as usize];
            b.device = CONTROL_JOY;
            b.code = control.code;
            b.joy = control.joy;
            b.half = CONTROL_AXIS_FULL;
            if control.half == CONTROL_AXIS_POSITIVE {
                b.half = CONTROL_AXIS_NEGATIVE;
            }
            if control.half == CONTROL_AXIS_NEGATIVE {
                b.half = CONTROL_AXIS_POSITIVE;
            }
        }
    }

    /// `G_LoadSaveClass::FindBinding` (`GAME 0x00607460`).
    pub fn find_binding(
        &self,
        index: i32,
        control: &ControlBinding,
        any_half: bool,
        other: i32,
    ) -> i32 {
        if control.device == CONTROL_NONE && control.code == 0 {
            return -1;
        }
        if index < NUM_PLAYER_CONTROLS as i32 {
            for i in 0..NUM_PLAYER_CONTROLS {
                let ii = i as i32;
                let b = &self.bindings[i];
                if ii != index
                    && ii != other
                    && b.device == control.device
                    && b.code == control.code
                    && b.joy == control.joy
                    && (any_half || b.half == control.half)
                {
                    return ii;
                }
            }
        }
        if index >= NUM_PLAYER_CONTROLS as i32 || other >= NUM_PLAYER_CONTROLS as i32 {
            for i in NUM_PLAYER_CONTROLS..NUM_CONTROLS {
                let ii = i as i32;
                let b = &self.bindings[i];
                if ii != index
                    && ii != other
                    && b.device == control.device
                    && b.code == control.code
                    && b.joy == control.joy
                    && (any_half || b.half == control.half)
                {
                    return ii;
                }
            }
        }
        -1
    }

    /// `G_LoadSaveClass::RemoveBinding` (`GAME 0x00607520`).
    pub fn remove_binding(&mut self, index: i32, control: &ControlBinding, any_half: bool) {
        if index < NUM_PLAYER_CONTROLS as i32 {
            for i in 0..NUM_PLAYER_CONTROLS {
                let b = self.bindings[i];
                if b.device == control.device && b.code == control.code && b.joy == control.joy {
                    if any_half {
                        self.set_binding(i as i32, CONTROL_NONE, 0, 0, CONTROL_AXIS_FULL);
                        continue;
                    }
                    match control.half {
                        CONTROL_AXIS_POSITIVE if b.half == CONTROL_AXIS_NEGATIVE => continue,
                        CONTROL_AXIS_NEGATIVE if b.half == CONTROL_AXIS_POSITIVE => continue,
                        _ => {}
                    }
                    self.set_binding(i as i32, CONTROL_NONE, 0, 0, CONTROL_AXIS_FULL);
                }
            }
        } else {
            for i in NUM_PLAYER_CONTROLS..NUM_CONTROLS {
                let b = self.bindings[i];
                if b.device == control.device && b.code == control.code && b.joy == control.joy {
                    if any_half {
                        self.set_binding(i as i32, CONTROL_NONE, 0, 0, CONTROL_AXIS_FULL);
                        continue;
                    }
                    // Preserves the original switch fallthrough where CONTROL_AXIS_POSITIVE
                    // skips both CONTROL_AXIS_NEGATIVE and CONTROL_AXIS_POSITIVE.
                    match control.half {
                        CONTROL_AXIS_POSITIVE
                            if b.half == CONTROL_AXIS_NEGATIVE
                                || b.half == CONTROL_AXIS_POSITIVE =>
                        {
                            continue;
                        }
                        CONTROL_AXIS_NEGATIVE if b.half == CONTROL_AXIS_POSITIVE => continue,
                        _ => {}
                    }
                    self.set_binding(i as i32, CONTROL_NONE, 0, 0, CONTROL_AXIS_FULL);
                }
            }
        }
    }

    /// `G_LoadSaveClass::DefaultControls` helper (`GAME 0x00607600`).
    pub fn default_controls(&mut self, flags: u32) {
        if (flags & DEFAULTS_CLEAR) != 0 {
            self.bindings = [ControlBinding::default(); NUM_CONTROLS];
        }
        if (flags & DEFAULTS_PLAYER) != 0 {
            self.set_binding(
                CTRL_FORWARD as i32,
                CONTROL_KEY,
                DIK_UP,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                (CTRL_FORWARD + CTRL_SECONDARY) as i32,
                CONTROL_KEY,
                DIK_W,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                CTRL_BACKWARD as i32,
                CONTROL_KEY,
                DIK_DOWN,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                (CTRL_BACKWARD + CTRL_SECONDARY) as i32,
                CONTROL_KEY,
                DIK_S,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                CTRL_LEFT as i32,
                CONTROL_KEY,
                DIK_LEFT,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                (CTRL_LEFT + CTRL_SECONDARY) as i32,
                CONTROL_KEY,
                DIK_A,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                CTRL_RIGHT as i32,
                CONTROL_KEY,
                DIK_RIGHT,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                (CTRL_RIGHT + CTRL_SECONDARY) as i32,
                CONTROL_KEY,
                DIK_D,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                CTRL_WALK as i32,
                CONTROL_KEY,
                DIK_RSHIFT,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                (CTRL_WALK + CTRL_SECONDARY) as i32,
                CONTROL_KEY,
                DIK_LSHIFT,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                CTRL_ACTION as i32,
                CONTROL_MOUSE,
                MBUT_RIGHT,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                (CTRL_ACTION + CTRL_SECONDARY) as i32,
                CONTROL_KEY,
                DIK_U,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                CTRL_CROUCH as i32,
                CONTROL_KEY,
                DIK_RCONTROL,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                (CTRL_CROUCH + CTRL_SECONDARY) as i32,
                CONTROL_KEY,
                DIK_Q,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                CTRL_FIRE as i32,
                CONTROL_MOUSE,
                MBUT_LEFT,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                (CTRL_FIRE + CTRL_SECONDARY) as i32,
                CONTROL_KEY,
                DIK_F,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                CTRL_JUMP as i32,
                CONTROL_KEY,
                DIK_NUMPAD0,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                (CTRL_JUMP + CTRL_SECONDARY) as i32,
                CONTROL_KEY,
                DIK_E,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                CTRL_AIM as i32,
                CONTROL_MOUSE,
                CONTROL_MOUSE_X,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                (CTRL_AIM + CTRL_SECONDARY) as i32,
                CONTROL_MOUSE,
                CONTROL_MOUSE_Y,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                CTRL_CYCLE_UP as i32,
                CONTROL_MOUSE,
                CONTROL_MOUSE_Z,
                0,
                CONTROL_AXIS_POSITIVE,
            );
            self.set_binding(
                (CTRL_CYCLE_UP + CTRL_SECONDARY) as i32,
                CONTROL_KEY,
                DIK_PRIOR,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                CTRL_CYCLE_DOWN as i32,
                CONTROL_MOUSE,
                CONTROL_MOUSE_Z,
                0,
                CONTROL_AXIS_NEGATIVE,
            );
            self.set_binding(
                (CTRL_CYCLE_DOWN + CTRL_SECONDARY) as i32,
                CONTROL_KEY,
                DIK_NEXT,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                CTRL_INVENTORY as i32,
                CONTROL_KEY,
                DIK_I,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                CTRL_HIDE_WEAPON as i32,
                CONTROL_KEY,
                DIK_H,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                CTRL_DROP_WEAPON as i32,
                CONTROL_KEY,
                DIK_BACK,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(CTRL_MAP as i32, CONTROL_KEY, DIK_TAB, 0, CONTROL_AXIS_FULL);
            self.set_binding(
                CTRL_TOGGLE_RUN as i32,
                CONTROL_KEY,
                DIK_CAPITAL,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(CTRL_RELOAD as i32, CONTROL_KEY, DIK_L, 0, CONTROL_AXIS_FULL);
            self.set_binding(CTRL_SNIPER as i32, CONTROL_KEY, DIK_R, 0, CONTROL_AXIS_FULL);
            self.set_binding(
                CTRL_OBJECTIVES as i32,
                CONTROL_KEY,
                DIK_F1,
                0,
                CONTROL_AXIS_FULL,
            );
        }
        if (flags & DEFAULTS_CAR) != 0 {
            self.set_binding(
                CTRL_ACCELERATE as i32,
                CONTROL_KEY,
                DIK_UP,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                (CTRL_ACCELERATE + CTRL_SECONDARY) as i32,
                CONTROL_JOY,
                JOY_Y,
                0,
                CONTROL_AXIS_NEGATIVE,
            );
            self.set_binding(
                CTRL_BRAKE as i32,
                CONTROL_KEY,
                DIK_DOWN,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                (CTRL_BRAKE + CTRL_SECONDARY) as i32,
                CONTROL_JOY,
                JOY_Y,
                0,
                CONTROL_AXIS_POSITIVE,
            );
            self.set_binding(
                CTRL_STEER_LEFT as i32,
                CONTROL_KEY,
                DIK_LEFT,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                (CTRL_STEER_LEFT + CTRL_SECONDARY) as i32,
                CONTROL_JOY,
                JOY_X,
                0,
                CONTROL_AXIS_NEGATIVE,
            );
            self.set_binding(
                CTRL_STEER_RIGHT as i32,
                CONTROL_KEY,
                DIK_RIGHT,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                (CTRL_STEER_RIGHT + CTRL_SECONDARY) as i32,
                CONTROL_JOY,
                JOY_X,
                0,
                CONTROL_AXIS_POSITIVE,
            );
            self.set_binding(
                CTRL_HANDBRAKE as i32,
                CONTROL_KEY,
                DIK_SPACE,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                (CTRL_HANDBRAKE + CTRL_SECONDARY) as i32,
                CONTROL_NONE,
                0,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                CTRL_SPEED_LIMITER as i32,
                CONTROL_KEY,
                DIK_F5,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                (CTRL_SPEED_LIMITER + CTRL_SECONDARY) as i32,
                CONTROL_NONE,
                0,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                CTRL_GEAR_UP as i32,
                CONTROL_KEY,
                DIK_A,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                (CTRL_GEAR_UP + CTRL_SECONDARY) as i32,
                CONTROL_NONE,
                0,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                CTRL_GEAR_DOWN as i32,
                CONTROL_KEY,
                DIK_Z,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                (CTRL_GEAR_DOWN + CTRL_SECONDARY) as i32,
                CONTROL_NONE,
                0,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(CTRL_HORN as i32, CONTROL_KEY, DIK_K, 0, CONTROL_AXIS_FULL);
            self.set_binding(
                (CTRL_HORN + CTRL_SECONDARY) as i32,
                CONTROL_NONE,
                0,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                CTRL_LOOK_LEFT as i32,
                CONTROL_KEY,
                DIK_COMMA,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                (CTRL_LOOK_LEFT + CTRL_SECONDARY) as i32,
                CONTROL_JOY,
                CONTROL_JOY_POV + 0x10 + CONTROL_POV_LEFT,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                CTRL_LOOK_RIGHT as i32,
                CONTROL_KEY,
                DIK_PERIOD,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                (CTRL_LOOK_RIGHT + CTRL_SECONDARY) as i32,
                CONTROL_JOY,
                CONTROL_JOY_POV + 0x10 + CONTROL_POV_RIGHT,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(CTRL_CLUTCH as i32, CONTROL_KEY, DIK_X, 0, CONTROL_AXIS_FULL);
            self.set_binding(
                (CTRL_CLUTCH + CTRL_SECONDARY) as i32,
                CONTROL_NONE,
                0,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(
                CTRL_GEARING as i32,
                CONTROL_KEY,
                DIK_M,
                0,
                CONTROL_AXIS_FULL,
            );
            self.set_binding(CTRL_CAMERA as i32, CONTROL_KEY, DIK_C, 0, CONTROL_AXIS_FULL);
            self.set_binding(
                CTRL_REPLACE_CAR as i32,
                CONTROL_KEY,
                DIK_NUMPAD0,
                0,
                CONTROL_AXIS_FULL,
            );
        }
    }

    /// `G_LoadSaveClass::ApplyControls` (`GAME 0x00607a60`).
    pub fn apply_controls<H: LoadSaveHost + ?Sized>(&self, host: &mut H) {
        host.controls_clear();
        for (i, binding) in self.bindings.iter().enumerate() {
            host.controls_set(i, binding);
        }
        host.controls_set_mouse_scale(400, 400, 400);
    }

    /// `G_LoadSaveClass::DefaultSettings` (`GAME 0x00607ab0`).
    pub fn default_settings(&mut self, flags: u32) {
        if (flags & DEFAULTS_CLEAR) != 0 {
            self.settings = ProfileSettings::default();
        }
        if (flags & DEFAULTS_OTHER) != 0 {
            self.settings.aiming_sensitivity_x = 0.5;
            self.settings.aiming_sensitivity_y = 0.5;
            self.settings.aiming_speed_x = 0.5;
            self.settings.cursor = CURSOR_CROSSHAIR;
            self.settings.speedometer_mph = true;
            self.settings.side_roll = true;
            self.settings.mouse_inverted = false;
            self.settings.subtitles = false;
            self.settings.steering_linearity = 0.2;
            self.settings.ff_volume = 1.0;
            self.settings.ff_suspension = 0.703;
            self.settings.ff_collisions = 1.0;
            self.settings.ff_revs = 0.117;
            self.settings.ff_tire_grip = 1.0;
            self.settings.ff_player_movement = 1.0;
        }
        if (flags & DEFAULTS_AUDIO_VIDEO) != 0 {
            self.settings.gamma = 0.0;
            self.settings.sound_volume = 1.0;
            self.settings.music_volume = 1.0;
            self.settings.car_volume = 1.0;
            self.settings.speech_volume = 1.0;
        }
    }

    /// `G_LoadSaveClass::ReplaySet` helper.
    pub fn replay_set(&mut self, record: bool, play: bool) {
        self.replay_pos = 0;
        self.replay_dword = 0;
        if record {
            self.replay_len = 0;
            self.replay_mode = REPLAY_RECORD_START;
        } else if play {
            self.replay_mode = REPLAY_PLAY;
        } else {
            self.replay_mode = REPLAY_OFF;
        }
        self.unknown_90 = true;
    }

    /// `G_LoadSaveClass::_replayGetNext` helper.
    pub fn replay_get_next(&mut self) -> u32 {
        let value = self
            .replay_buffer
            .get(self.replay_pos)
            .copied()
            .unwrap_or(0);
        self.replay_pos = self.replay_pos.saturating_add(1);
        if self.replay_pos >= self.replay_len {
            self.replay_pos = self.replay_len.saturating_sub(1);
        }
        if self.replay_pos >= REPLAY_LENGTH {
            self.replay_pos = REPLAY_LENGTH - 1;
        }
        value
    }

    /// `G_LoadSaveClass::_replayPutNext` helper.
    pub fn replay_put_next(&mut self, value: u32) {
        if self.replay_buffer.len() < REPLAY_LENGTH {
            self.replay_buffer.resize(REPLAY_LENGTH, 0);
        }
        if self.replay_pos < REPLAY_LENGTH {
            self.replay_buffer[self.replay_pos] = value;
        }
        self.replay_pos = self.replay_pos.saturating_add(1);
        if self.replay_pos >= REPLAY_LENGTH {
            self.replay_pos = REPLAY_LENGTH - 1;
        }
        self.replay_len = self.replay_pos;
    }

    /// `G_LoadSaveClass::ReplayTick` (`GAME 0x0060b400`).
    pub fn replay_tick(&mut self, keys: &mut i32) {
        if self.replay_mode == REPLAY_OFF {
            return;
        }
        if self.replay_mode < REPLAY_OFF {
            if self.replay_mode < REPLAY_RECORD {
                self.replay_mode = REPLAY_RECORD;
            } else {
                self.replay_put_next(self.replay_dword);
            }
            self.replay_dword = 0;
            if *keys > REPLAY_KEYS as i32 {
                *keys = REPLAY_KEYS as i32;
            }
            self.replay_dword |= (*keys) as u32;
        } else {
            self.replay_dword = self.replay_get_next();
            *keys = (self.replay_dword & REPLAY_KEYS) as i32;
        }
    }

    /// `G_LoadSaveClass::ReplayLoad` (`GAME 0x0060b4d0`).
    pub fn replay_load<H: LoadSaveHost + ?Sized>(&mut self, number: u32, host: &mut H) -> bool {
        let path = format!("savegame\\reply{:03}.r{:02}", self.profile.number, number);
        let Some(bytes) = host.read_file(&path) else {
            return false;
        };
        let Some(size) = read_u32_le(&bytes, 0) else {
            return false;
        };
        let extra_len = size as usize;
        if extra_len > MAX_REPLAY_EXTRA_BYTES {
            return false;
        }
        let Some(data_end) = 4usize.checked_add(extra_len) else {
            return false;
        };
        if data_end > bytes.len() {
            return false;
        }
        if extra_len > 0 {
            host.racing_load_replay(&bytes[4..data_end]);
        }
        let mut staged = vec![0u32; REPLAY_LENGTH];
        let remaining = &bytes[data_end..];
        let count = (remaining.len() / 4).min(REPLAY_LENGTH);
        for (i, slot) in staged.iter_mut().take(count).enumerate() {
            *slot = read_u32_le(remaining, i * 4).unwrap_or(0);
        }
        self.replay_buffer = staged;
        self.replay_len = REPLAY_LENGTH;
        true
    }

    /// `G_LoadSaveClass::RaceCarsEnable` helper.
    pub fn race_cars_enable(&mut self, cars: u32) {
        self.race_cars |= cars;
    }

    /// `G_LoadSaveClass::RaceCarsDisable` helper.
    pub fn race_cars_disable(&mut self, cars: u32) {
        self.race_cars &= !cars;
    }

    /// `G_LoadSaveClass::GarageClear` helper.
    pub fn garage_clear(&mut self) {
        for i in 0..MAX_GARAGE_CARS {
            self.garage[i] = GarageCar::default();
            self.shown_cars[i] = 0;
        }
    }

    /// `G_LoadSaveClass::GarageShowResultsProc` helper (`GAME 0x0060dca0`).
    pub fn garage_show_results_proc<H: LoadSaveHost + ?Sized>(&mut self, host: &mut H) {
        let mut removed: Vec<u32> = Vec::new();
        let mut added: Vec<u32> = Vec::new();
        for i in 0..MAX_GARAGE_CARS {
            if self.garage[i].car != self.shown_cars[i] {
                if self.garage[i].car != 0 {
                    added.push(self.garage[i].car);
                }
                if self.shown_cars[i] != 0 {
                    removed.push(self.shown_cars[i]);
                }
            }
        }
        let mut i = 0usize;
        while i < added.len() {
            if let Some(pos) = removed.iter().position(|&r| r == added[i]) {
                added.remove(i);
                removed.remove(pos);
            } else {
                i += 1;
            }
        }
        if !added.is_empty() || !removed.is_empty() {
            host.execute_garage_summary_menu(&added, &removed);
        }
        for i in 0..MAX_GARAGE_CARS {
            self.shown_cars[i] = self.garage[i].car;
        }
    }

    /// Helper matching `PleaseWait()` in `g_loadsave.cpp`.
    fn please_wait<H: LoadSaveHost + ?Sized>(host: &mut H) {
        host.igraph_begin_frame_clear_blend();
        let scale = host.indicators_screen_scale();
        let margin = host.indicators_left_margin();
        let text = host
            .text_db_get_or_none(TEXT_PLEASE_WAIT)
            .unwrap_or_default();
        host.indicators_out_text(&TextDrawParams {
            text,
            x: sanitize_finite(scale[0], 1.0) * 780.0 + sanitize_finite(margin[0], 0.0),
            y: sanitize_finite(scale[1], 1.0) * 545.0,
            width: 0.0,
            height: sanitize_finite(scale[1], 1.0) * 40.0,
            color: u32::MAX,
            flags: OUTTEXT_RIGHT,
            font: 1,
        });
        host.igraph_end_and_present();
    }

    /// `G_LoadSaveClass::GarageGameInit` (`GAME 0x0060baf0`).
    pub fn garage_game_init<H: LoadSaveHost + ?Sized>(&mut self, host: &mut H) {
        self.show_results = false;
        self.add_last_stolen = false;
        if host.scene_find_frame("oblast_garaze_a").is_none()
            && host.scene_find_frame("watercity.oblast_garaze_a").is_none()
        {
            return;
        }
        let mut park = 0usize;
        for i in 0..MAX_GARAGE_CARS {
            if self.garage[i].car == 0 {
                continue;
            }
            let mut park_frame = None;
            while park < MAX_GARAGE_CARS {
                let park_name = format!("park{:02}", park);
                park_frame = host.scene_find_frame(&park_name);
                park += 1;
                if park_frame.is_some() {
                    break;
                }
            }
            let Some(frame_info) = park_frame else {
                return;
            };
            if self.garage[i].actor.is_some() {
                continue;
            }
            let (_, _, level, _) = host.car_db_get_car_params(self.garage[i].car);
            let model_name = host
                .car_db_get_car_model(self.garage[i].car, false)
                .unwrap_or_default();
            if let Some(car_id) = host.mission_frm_act_buff_get_actor(&model_name, ACTOR_CAR) {
                host.mission_reuse_garage_car(car_id, i, &frame_info);
                host.mission_push_inactive_actor(car_id);
                self.garage[i].actor = Some(car_id);
                host.indicators_radar_add_car(car_id, 0xffc0_c0c0);
            } else if let Some(car_id) =
                host.mission_spawn_garage_car(i, &model_name, level, &frame_info)
            {
                host.mission_push_inactive_actor(car_id);
                self.garage[i].actor = Some(car_id);
                host.indicators_radar_add_car(car_id, 0xffc0_c0c0);
            }
        }
    }

    /// `G_LoadSaveClass::GarageGameDone` (`GAME 0x0060c640`).
    pub fn garage_game_done<H: LoadSaveHost + ?Sized>(
        &mut self,
        cars: Option<&[ActorId]>,
        host: &mut H,
    ) {
        let area_a = host
            .scene_find_frame("oblast_garaze_a")
            .or_else(|| host.scene_find_frame("watercity.oblast_garaze_a"));
        let area_b = host
            .scene_find_frame("oblast_garaze_b")
            .or_else(|| host.scene_find_frame("watercity.oblast_garaze_b"));
        let (box_min, box_max) = match (area_a, area_b) {
            (Some(a), Some(b)) => (
                min_vec3(a.world_pos, b.world_pos),
                max_vec3(a.world_pos, b.world_pos),
            ),
            _ => ([0.0; 3], [0.0; 3]),
        };

        let is_mission_car =
            |actor_id: ActorId| -> bool { cars.is_some_and(|list| list.contains(&actor_id)) };

        let mut items: Vec<GarageItem> = Vec::new();

        // 1. Existing garage cars
        for i in 0..MAX_GARAGE_CARS {
            let slot_car = self.garage[i];
            let Some(actor_id) = slot_car.actor else {
                if slot_car.car != 0 {
                    items.push(GarageItem {
                        car: slot_car.car & !CAR_LEVEL_MASK,
                        actor: None,
                        slot: i as i32,
                    });
                }
                continue;
            };
            let mission_car = is_mission_car(actor_id);
            let usable = host
                .actor_info(actor_id)
                .is_some_and(|info| info.is_car_usable);
            if !mission_car && !usable {
                continue;
            }
            let cleaned = slot_car.car & !CAR_LEVEL_MASK;
            items.push(GarageItem {
                car: cleaned,
                actor: Some(actor_id),
                slot: i as i32,
            });
            let race_bits = host.car_db_get_race_cars(cleaned & CAR_INDEX_MASK);
            self.race_cars_enable(race_bits);
        }

        // 2. Mission cars standing in the garage box (active + inactive)
        let mut collect_box_cars = |actor_ids: Vec<ActorId>, items: &mut Vec<GarageItem>| {
            for actor_id in actor_ids {
                let Some(info) = host.actor_info(actor_id) else {
                    continue;
                };
                if info.actor_type != ACTOR_CAR {
                    continue;
                }
                let px = sanitize_finite(info.pos[0], f32::INFINITY);
                let pz = sanitize_finite(info.pos[2], f32::INFINITY);
                if px < box_min[0] || pz < box_min[2] || px > box_max[0] || pz > box_max[2] {
                    continue;
                }
                if !info.frame_is_on || info.is_police_model || !info.is_car_usable {
                    continue;
                }
                if info
                    .frame_name
                    .as_deref()
                    .is_some_and(|n| n.contains("nesahat"))
                {
                    continue;
                }
                if items.iter().any(|it| it.actor == Some(actor_id)) {
                    continue;
                }
                let raw_id = host.car_db_get_id_by_actor(actor_id);
                let idx = raw_id & CAR_INDEX_MASK;
                if matches!(idx, CAR_TRUCK_FLATBED | CAR_TRUCK_COVERED | CAR_TRUCK) {
                    continue;
                }
                let cleaned = raw_id & !CAR_LEVEL_MASK;
                items.push(GarageItem {
                    car: cleaned,
                    actor: Some(actor_id),
                    slot: -1,
                });
                let race_bits = host.car_db_get_race_cars(idx);
                self.race_cars_enable(race_bits);
            }
        };
        collect_box_cars(host.mission_active_actors(), &mut items);
        collect_box_cars(host.mission_inactive_actors(), &mut items);

        // 3. Last stolen car when show_results or add_last_stolen is set
        if self.show_results || self.add_last_stolen {
            if let Some(stolen_id) = self.last_stolen {
                if let Some(info) = host.actor_info(stolen_id) {
                    if !info.is_police_model && info.is_car_usable {
                        let raw_id = host.car_db_get_id_by_actor(stolen_id);
                        let idx = raw_id & CAR_INDEX_MASK;
                        if !matches!(
                            idx,
                            CAR_TRUCK_FLATBED | CAR_TRUCK_COVERED | CAR_TRUCK | CAR_RACING_BUGATTI
                        ) && !items.iter().any(|it| it.actor == Some(stolen_id))
                        {
                            let cleaned = raw_id & !CAR_LEVEL_MASK;
                            items.push(GarageItem {
                                car: cleaned,
                                actor: Some(stolen_id),
                                slot: -1,
                            });
                            let race_bits = host.car_db_get_race_cars(idx);
                            self.race_cars_enable(race_bits);
                        }
                    }
                }
            }
        }

        // 4. Player chooses excess cars to discard when mission passed
        let mut discard: Vec<usize> = Vec::new();
        if host.mission_is_passed() {
            let extra: i64 = i64::from(self.show_results);
            for _ in 0..MAX_MENU_ITERATIONS {
                let limit = (discard.len() as i64) - extra + (GARAGE_ROOM as i64);
                if (items.len() as i64) <= limit {
                    break;
                }
                let prev_len = discard.len();
                host.execute_garage_end_of_mission_menu(&items, &mut discard, cars);
                if discard.len() <= prev_len {
                    break;
                }
            }
        }

        if let Some(mcars) = cars {
            for (j, it) in items.iter().enumerate() {
                if let Some(actor_id) = it.actor {
                    for &mc in mcars {
                        if mc == actor_id {
                            discard.push(j);
                        }
                    }
                }
            }
        }

        for (k, it) in items.iter_mut().enumerate() {
            if discard.contains(&k) {
                if it.actor.is_some_and(is_mission_car) {
                    continue;
                }
                if it.slot != -1 && (it.slot as usize) < MAX_GARAGE_CARS {
                    self.garage[it.slot as usize].car = 0;
                }
                it.car = 0;
                it.actor = None;
                it.slot = 0;
            }
        }
        items.retain(|p| !(p.car == 0 && p.actor.is_none() && p.slot == 0));

        // 5. Remove non-mission garage actors from the mission
        for n in 0..MAX_GARAGE_CARS {
            let Some(car_id) = self.garage[n].actor else {
                continue;
            };
            if is_mission_car(car_id) {
                continue;
            }
            if let Some(info) = host.actor_info(car_id) {
                for seat in info.seat_owners.into_iter().flatten() {
                    let (owner_id, owner_type) = seat;
                    if owner_type == ACTOR_ENTITY || owner_type == ACTOR_PLAYER {
                        host.actor_human_from_car(owner_id, car_id);
                    }
                }
            }
            host.mission_remove_active_actor(car_id);
            host.mission_remove_inactive_actor(car_id);
            host.indicators_radar_remove_car(car_id);
            host.mission_invalidate_actor(car_id, false);
            if !host.mission_is_own_actor(car_id) {
                host.actor_set_temporary(car_id, true);
                host.mission_unload_actor(car_id);
                host.mission_frm_act_buff_store_actor(car_id, false);
            }
            self.garage[n].actor = None;
        }

        // 6. Place newly kept cars into free garage slots
        let mut free_slots: Vec<usize> = (0..MAX_GARAGE_CARS).collect();
        for p in &items {
            if p.slot != -1 {
                let target = p.slot as usize;
                free_slots.retain(|&s| s != target);
            }
        }
        for p in &items {
            if p.slot != -1 {
                continue;
            }
            if free_slots.is_empty() {
                break;
            }
            let slot = free_slots.remove(0);
            self.garage[slot].car = p.car;
            if p.actor.is_some_and(is_mission_car) {
                self.garage[slot].actor = p.actor;
            } else {
                self.garage[slot].actor = None;
            }
        }

        if host.mission_is_passed() && self.show_results {
            self.garage_show_results_proc(host);
        }
        Self::please_wait(host);
        self.show_results = false;
        self.add_last_stolen = false;
        self.last_stolen = None;
    }

    /// `G_LoadSaveClass::CarManager` (`GAME 0x0060d490`).
    pub fn car_manager<H: LoadSaveHost + ?Sized>(&mut self, host: &mut H) {
        let mut destroy: Vec<usize> = Vec::new();
        let mut items: Vec<GarageItem> = Vec::new();

        let area_a = host
            .scene_find_frame("oblast_garaze_a")
            .or_else(|| host.scene_find_frame("watercity.oblast_garaze_a"));
        let area_b = host
            .scene_find_frame("oblast_garaze_b")
            .or_else(|| host.scene_find_frame("watercity.oblast_garaze_b"));
        let (box_min, box_max) = match (area_a, area_b) {
            (Some(a), Some(b)) => (
                min_vec3(a.world_pos, b.world_pos),
                max_vec3(a.world_pos, b.world_pos),
            ),
            _ => ([0.0; 3], [0.0; 3]),
        };

        // 1. Garage cars (without an actor, or whose actor's frame is on)
        for i in 0..MAX_GARAGE_CARS {
            let slot_car = self.garage[i];
            match slot_car.actor {
                None => {
                    if slot_car.car == 0 {
                        continue;
                    }
                }
                Some(actor_id) => {
                    if let Some(info) = host.actor_info(actor_id) {
                        if info.frame_name.is_some() && !info.frame_is_on {
                            continue;
                        }
                    }
                }
            }
            items.push(GarageItem {
                car: slot_car.car,
                actor: slot_car.actor,
                slot: i as i32,
            });
        }

        // 2. Mission cars in garage box (or all cars if area_a is absent)
        let collect_manager_cars = |actor_ids: Vec<ActorId>, items: &mut Vec<GarageItem>| {
            for actor_id in actor_ids {
                let Some(info) = host.actor_info(actor_id) else {
                    continue;
                };
                if info.actor_type != ACTOR_CAR || info.is_dead {
                    continue;
                }
                if info.frame_name.is_some() && !info.frame_is_on {
                    continue;
                }
                if area_a.is_some() {
                    let px = sanitize_finite(info.pos[0], f32::INFINITY);
                    let pz = sanitize_finite(info.pos[2], f32::INFINITY);
                    if px < box_min[0] || pz < box_min[2] || px > box_max[0] || pz > box_max[2] {
                        continue;
                    }
                }
                if info
                    .frame_name
                    .as_deref()
                    .is_some_and(|n| n.contains("nesahat"))
                {
                    continue;
                }
                if items.iter().any(|it| it.actor == Some(actor_id)) {
                    continue;
                }
                items.push(GarageItem {
                    car: 0,
                    actor: Some(actor_id),
                    slot: -1,
                });
            }
        };
        collect_manager_cars(host.mission_active_actors(), &mut items);
        collect_manager_cars(host.mission_inactive_actors(), &mut items);

        let mut active: u32 = 0;
        for _ in 0..MAX_MENU_ITERATIONS {
            let res = host.execute_garage_manager_menu(
                &items,
                &mut destroy,
                &mut active,
                self.cant_get_out,
            );
            if res != GARAGEMANAGER_AGAIN {
                break;
            }
        }
        if !destroy.is_empty() {
            host.indicators_fade_in_out(false, 300, 0xffff_ffff);
            for &idx in &destroy {
                if let Some(item) = items.get_mut(idx) {
                    self.destroy_car(item, host);
                }
            }
        }
    }

    /// `G_LoadSaveClass::DestroyCar` (`GAME 0x0060da80`).
    pub fn destroy_car<H: LoadSaveHost + ?Sized>(&mut self, item: &mut GarageItem, host: &mut H) {
        if let Some(actor_id) = item.actor {
            if let Some(info) = host.actor_info(actor_id) {
                if info.seat_owners.iter().any(|owner| owner.is_some()) {
                    return;
                }
            }
        }
        if item.slot != -1 {
            if let Some(actor_id) = item.actor {
                host.actor_deactivate_and_hide_car(actor_id);
                host.mission_invalidate_actor(actor_id, false);
                host.mission_remove_active_actor(actor_id);
                host.mission_remove_inactive_actor(actor_id);
                host.indicators_radar_remove_car(actor_id);
                host.mission_invalidate_actor(actor_id, false);
                host.actor_game_done_and_release(actor_id);
            }
            item.actor = None;
            let slot_idx = item.slot as usize;
            if slot_idx < MAX_GARAGE_CARS {
                self.garage[slot_idx].actor = None;
                self.garage[slot_idx].car = 0;
            }
        } else if let Some(actor_id) = item.actor {
            host.actor_deactivate_and_hide_car(actor_id);
            host.mission_invalidate_actor(actor_id, false);
        }
    }

    /// `G_LoadSaveClass::CarIsStolen` (`GAME 0x0060dec0`).
    pub fn car_is_stolen(&mut self, car: Option<ActorId>) {
        self.last_stolen = car;
    }

    /// `G_LoadSaveClass::CarCantGetOut` (`GAME 0x0060ded0`).
    pub fn car_cant_get_out(&mut self, car: Option<ActorId>) {
        self.cant_get_out = car;
    }

    /// `G_LoadSaveClass::EnableSteal` helper.
    pub fn enable_steal(&mut self, c: u8) {
        self.steal_cars |= crate::game_loadsave_lifecycle::car_permission_bit(c);
    }

    /// `G_LoadSaveClass::CanSteal` (`GAME 0x0060df20`).
    pub fn can_steal<H: LoadSaveHost + ?Sized>(&self, model: &str, host: &H) -> bool {
        let idx = host.car_db_get_idx_by_model(model);
        let mask = host.car_db_get_steal_mask(idx);
        (self.steal_cars & mask) != 0
    }

    /// `G_LoadSaveClass::FreerideEnableCar` (`GAME 0x0060df90`).
    pub fn freeride_enable_car(&mut self, c: u8) {
        self.freeride_cars |= crate::game_loadsave_lifecycle::car_permission_bit(c);
    }

    /// `G_LoadSaveClass::FreerideGetEnabledCars` (`GAME 0x0060dfd0`).
    pub fn freeride_get_enabled_cars(&self) -> u32 {
        self.freeride_cars
    }

    /// `G_LoadSaveClass::Refresh` (`GAME 0x0060dfe0`).
    pub fn refresh<H: LoadSaveHost + ?Sized>(&mut self, flags: u32, host: &mut H) {
        let sound_vol = sanitize_finite(self.settings.sound_volume, 1.0);
        let car_vol = sanitize_finite(self.settings.car_volume, 1.0);

        if (flags & REFRESH_SOUND) != 0 && host.sound_available() {
            host.sound_set_volume(sound_vol);
        }
        if (flags & REFRESH_MUSIC) != 0 {
            host.music_set_volume();
        }
        if (flags & (REFRESH_SOUND | REFRESH_CARS)) != 0 {
            let denom = sound_vol + 0.01;
            let ratio = if denom.is_finite() && denom.abs() > 1e-6 {
                car_vol / denom
            } else {
                car_vol / 0.01
            };
            host.vehicle_set_sound_volume(ratio);
        }
        if (flags & REFRESH_GAMMA) != 0 {
            let gamma = sanitize_finite(self.settings.gamma, 0.0);
            let denom = (gamma as f64) * 2.0 + 1.0;
            let exponent = if denom.is_finite() && denom > 1e-6 {
                1.0 / denom
            } else {
                1.0
            };
            let mut ramp = GammaRamp::default();
            for i in 0..256usize {
                let raw = ((i as f64) / 255.0).powf(exponent) * 255.0 + 0.5;
                let value = if raw.is_finite() && raw > 0.0 {
                    (raw as u32).min(0xff)
                } else {
                    0
                };
                let shifted = (value << 8) as u16;
                ramp.red[i] = shifted;
                ramp.green[i] = shifted;
                ramp.blue[i] = shifted;
            }
            host.igraph_set_gamma_ramp(&ramp, 0);
        }
        if (flags & REFRESH_FORCE_FEEDBACK) != 0 {
            let params = ForceFeedbackParams {
                volume: sanitize_finite(self.settings.ff_volume, 1.0),
                tire_grip: sanitize_finite(self.settings.ff_tire_grip, 1.0),
                collisions: sanitize_finite(self.settings.ff_collisions, 1.0),
                suspension: sanitize_finite(self.settings.ff_suspension, 0.703),
                revs: sanitize_finite(self.settings.ff_revs, 0.117),
            };
            host.car_set_force_feedback(&params);
        }
        if self.settings.camera < 1 || self.settings.camera >= 4 {
            self.settings.camera = 1;
        }
        if self.settings.car_camera < 7 || self.settings.car_camera >= 16 {
            self.settings.car_camera = 7;
        }
    }

    /// `G_LoadSaveClass::GetControlTextID` (`GAME 0x0060e140`).
    pub fn get_control_text_id(&self, index: i32) -> u32 {
        if (0..NUM_CONTROLS as i32).contains(&index) {
            CONTROL_TEXT_IDS[index as usize]
        } else {
            TEXT_MAFIA
        }
    }

    /// `G_LoadSaveClass::ExecuteCredits` (`GAME 0x0060e710`).
    pub fn execute_credits<H: LoadSaveHost + ?Sized>(&self, host: &mut H) {
        let Some(raw) = host.dta_read_file("tables\\credits.def") else {
            return;
        };
        if raw.is_empty() || raw.len() > MAX_CREDITS_BYTES {
            return;
        }
        host.indicators_load_font(true, 0);
        let count = raw.len() / CREDIT_ENTRY_BYTES;
        let mut credits = Vec::with_capacity(count);
        for i in 0..count {
            let offset = i * CREDIT_ENTRY_BYTES;
            if let Some(entry) = CreditEntry::from_bytes(&raw[offset..offset + CREDIT_ENTRY_BYTES])
            {
                credits.push(entry);
            }
        }
        parse_credits(&mut credits, host);
        let mut time = 0.0_f32;
        if let Some(last) = credits.last() {
            let end_y = sanitize_finite(last.y, 600.0) + 100.0;
            for _ in 0..MAX_CREDIT_FRAMES {
                host.igraph_process_win_messages();
                host.igraph_update_mouse_data();
                host.igraph_update_keyboard_data();
                if host.igraph_read_key() != 0 {
                    break;
                }
                let delta = host.igraph_get_timer(1, 200).clamp(0, 200);
                host.igraph_begin_frame_clear_blend();
                for credit in &credits {
                    render_one_credit(credit, time, host);
                }
                host.igraph_end_and_present();
                time += (delta as f32) * 0.03;
                if !time.is_finite() || time > end_y {
                    break;
                }
            }
        }
        host.indicators_load_font(false, 0);
    }

    /// `G_LoadSaveClass::FreerideEnable` (`GAME 0x0060e910`).
    pub fn freeride_enable(&mut self, level: u32) {
        self.freeride_enabled = level;
    }

    /// `G_LoadSaveClass::FreerideStoreA` helper.
    pub fn freeride_store_a(
        &mut self,
        car: u32,
        flags: u32,
        traffic: f32,
        pedestrians: f32,
        police: f32,
    ) {
        self.freeride.car = car;
        self.freeride.flags = flags;
        self.freeride.traffic_density = sanitize_finite(traffic, 1.0);
        self.freeride.pedestrian_density = sanitize_finite(pedestrians, 1.0);
        self.freeride.police_density = sanitize_finite(police, 1.0);
    }

    /// `G_LoadSaveClass::FreerideStoreB` helper.
    pub fn freeride_store_b(&mut self, location: u32) {
        self.freeride.location = location;
    }

    /// `G_LoadSaveClass::FreerideGetState` (`GAME 0x0060e970`).
    pub fn freeride_get_state(&self) -> u32 {
        self.freeride.location
    }

    /// `G_LoadSaveClass::FreerideSetup` (`GAME 0x0060e9d0`).
    pub fn freeride_setup<H: LoadSaveHost + ?Sized>(&mut self, host: &mut H) {
        self.freeride.active = true;
        let car_model = host
            .car_db_get_car_model(self.freeride.car, false)
            .unwrap_or_default();
        let start_name = format!("emeth_{}", self.freeride.location);
        let start_frame = host
            .scene_find_child_frame(&start_name)
            .or_else(|| host.scene_find_child_frame("emeth_1"));
        let roof_off = (self.freeride.flags & FREERIDE_ROOF_OFF) != 0;
        host.mission_spawn_freeride_actors(&car_model, start_frame, roof_off);
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, VecDeque};

    #[derive(Default)]
    struct MockHost {
        files: BTreeMap<String, Vec<u8>>,
        dta_files: BTreeMap<String, Vec<u8>>,
        dirs: Vec<String>,
        text_db: BTreeMap<u32, String>,
        text_db_loaded: Vec<String>,
        text_db_unloaded: bool,
        indicators_destroyed: bool,
        indicators_language: Option<u32>,
        materials_unloaded: bool,
        car_db_inited: bool,
        car_db_closed: bool,
        car_db_details_loads: u32,
        car_db_details_unloads: u32,
        car_models: BTreeMap<u32, String>,
        car_idx_by_model: BTreeMap<String, u32>,
        car_race_bits: BTreeMap<u32, u32>,
        car_steal_masks: BTreeMap<u32, u32>,
        actor_car_ids: BTreeMap<ActorId, u32>,
        controls_cleared: u32,
        controls_applied: BTreeMap<usize, ControlBinding>,
        mouse_scale: Option<(i32, i32, i32)>,
        sound_available: bool,
        sound_volume: Option<f32>,
        music_volume_calls: u32,
        vehicle_volume: Option<f32>,
        force_feedback: Option<ForceFeedbackParams>,
        gamma_ramp: Option<GammaRamp>,
        play_time: u32,
        system_time: LocalDateTime,
        profile_menu_result: Option<ProfileMenuResult>,
        mission_name: String,
        mission_game_initialized: bool,
        mission_passed: bool,
        mission_opened: Vec<String>,
        mission_closed: u32,
        collision_loaded: Vec<String>,
        global_programs: Vec<String>,
        game_done_calls: u32,
        game_init_calls: u32,
        game_change_act_state_calls: u32,
        game_save_payload: Vec<u8>,
        game_load_before_payloads: Vec<Vec<u8>>,
        game_load_payloads: Vec<Vec<u8>>,
        player_energy: Option<(f32, f32, bool)>,
        has_player: bool,
        assigned_player: Option<ActorId>,
        ai_groups_payload: Vec<u8>,
        ai_groups_loaded: Vec<Vec<u8>>,
        ai_follow_payload: Vec<u8>,
        ai_follow_loaded: Vec<Vec<u8>>,
        frames: BTreeMap<String, SceneFrameInfo>,
        child_frames: BTreeMap<String, SceneFrameInfo>,
        actors: BTreeMap<ActorId, ActorInfo>,
        actor_save_payloads: BTreeMap<ActorId, Vec<u8>>,
        actor_guid_loaded: Vec<(ActorId, Vec<u8>)>,
        actor_state_loaded: Vec<(ActorId, Vec<u8>)>,
        global_actors: Vec<ActorId>,
        carried_actors: Vec<ActorId>,
        active_actors: Vec<ActorId>,
        inactive_actors: Vec<ActorId>,
        own_actors: Vec<ActorId>,
        buffered_actors: BTreeMap<String, ActorId>,
        stored_buffer_actors: Vec<ActorId>,
        unloaded_actors: Vec<ActorId>,
        invalidated_actors: Vec<ActorId>,
        temporary_actors: Vec<ActorId>,
        deactivated_cars: Vec<ActorId>,
        released_cars: Vec<ActorId>,
        ejected_humans: Vec<(ActorId, ActorId)>,
        radar_added: Vec<(ActorId, u32)>,
        radar_removed: Vec<ActorId>,
        next_spawn_id: ActorId,
        spawned_garage: Vec<(usize, String, u32)>,
        reused_garage: Vec<(ActorId, usize)>,
        freeride_spawned: Option<(String, Option<SceneFrameInfo>, bool)>,
        racing_replay_loaded: Vec<Vec<u8>>,
        credits_keys: VecDeque<u32>,
        credits_deltas: VecDeque<i32>,
        credits_font_calls: Vec<bool>,
        drawn_texts: Vec<TextDrawParams>,
        drawn_scaled_texts: Vec<TextDrawParams>,
        fade_calls: Vec<(bool, u32, u32)>,
        garage_discard_queue: VecDeque<usize>,
        garage_manager_script: VecDeque<(Vec<usize>, i32)>,
        garage_summary_calls: Vec<(Vec<u32>, Vec<u32>)>,
    }

    impl MockHost {
        fn new() -> Self {
            Self {
                sound_available: true,
                next_spawn_id: 1000,
                ..Self::default()
            }
        }
    }

    impl LoadSaveHost for MockHost {
        fn ensure_dir(&mut self, dir: &str) {
            self.dirs.push(dir.to_owned());
        }
        fn read_file(&self, path: &str) -> Option<Vec<u8>> {
            self.files.get(path).cloned()
        }
        fn write_file(&mut self, path: &str, data: &[u8]) -> bool {
            self.files.insert(path.to_owned(), data.to_vec());
            true
        }
        fn remove_file(&mut self, path: &str) -> bool {
            self.files.remove(path).is_some()
        }
        fn dta_read_file(&self, path: &str) -> Option<Vec<u8>> {
            self.dta_files.get(path).cloned()
        }
        fn text_db_get_or_none(&self, id: u32) -> Option<String> {
            self.text_db.get(&id).cloned()
        }
        fn text_db_load(&mut self, path: &str) {
            self.text_db_loaded.push(path.to_owned());
        }
        fn text_db_unload(&mut self) {
            self.text_db_unloaded = true;
        }
        fn indicators_destroy(&mut self) {
            self.indicators_destroyed = true;
        }
        fn indicators_language_select(&mut self, language: u32) {
            self.indicators_language = Some(language);
        }
        fn indicators_play_time(&self) -> u32 {
            self.play_time
        }
        fn indicators_radar_add_car(&mut self, actor_id: ActorId, color: u32) {
            self.radar_added.push((actor_id, color));
        }
        fn indicators_radar_remove_car(&mut self, actor_id: ActorId) {
            self.radar_removed.push(actor_id);
        }
        fn indicators_fade_in_out(&mut self, fade_in: bool, duration_ms: u32, color: u32) {
            self.fade_calls.push((fade_in, duration_ms, color));
        }
        fn indicators_load_font(&mut self, credits: bool, _mode: u32) {
            self.credits_font_calls.push(credits);
        }
        fn indicators_out_text(&mut self, params: &TextDrawParams) {
            self.drawn_texts.push(params.clone());
        }
        fn indicators_out_text_scaled(&mut self, params: &TextDrawParams) {
            self.drawn_scaled_texts.push(params.clone());
        }
        fn indicators_screen_scale(&self) -> Vec2 {
            [1.0, 1.0]
        }
        fn indicators_left_margin(&self) -> Vec2 {
            [0.0, 0.0]
        }
        fn unload_materials(&mut self) {
            self.materials_unloaded = true;
        }
        fn controls_clear(&mut self) {
            self.controls_cleared += 1;
            self.controls_applied.clear();
        }
        fn controls_set(&mut self, index: usize, binding: &ControlBinding) {
            self.controls_applied.insert(index, *binding);
        }
        fn controls_set_mouse_scale(&mut self, x: i32, y: i32, z: i32) {
            self.mouse_scale = Some((x, y, z));
        }
        fn sound_available(&self) -> bool {
            self.sound_available
        }
        fn sound_set_volume(&mut self, volume: f32) {
            self.sound_volume = Some(volume);
        }
        fn music_set_volume(&mut self) {
            self.music_volume_calls += 1;
        }
        fn vehicle_set_sound_volume(&mut self, volume: f32) {
            self.vehicle_volume = Some(volume);
        }
        fn car_set_force_feedback(&mut self, params: &ForceFeedbackParams) {
            self.force_feedback = Some(*params);
        }
        fn igraph_set_gamma_ramp(&mut self, ramp: &GammaRamp, _flags: u32) {
            self.gamma_ramp = Some(ramp.clone());
        }
        fn igraph_process_win_messages(&mut self) {}
        fn igraph_update_mouse_data(&mut self) {}
        fn igraph_update_keyboard_data(&mut self) {}
        fn igraph_read_key(&mut self) -> u32 {
            self.credits_keys.pop_front().unwrap_or(0)
        }
        fn igraph_get_timer(&mut self, _min_ms: i32, _max_ms: i32) -> i32 {
            self.credits_deltas.pop_front().unwrap_or(200)
        }
        fn igraph_begin_frame_clear_blend(&mut self) {}
        fn igraph_end_and_present(&mut self) {}
        fn car_db_init(&mut self) {
            self.car_db_inited = true;
        }
        fn car_db_close(&mut self) {
            self.car_db_closed = true;
        }
        fn car_db_load_details(&mut self) {
            self.car_db_details_loads += 1;
        }
        fn car_db_unload_details(&mut self) {
            self.car_db_details_unloads += 1;
        }
        fn car_db_repair_index(&self, car: &mut u32) {
            if (*car & CAR_INDEX_MASK) >= 100 {
                *car = 0;
            }
        }
        fn car_db_get_car_params(&self, car: u32) -> (bool, u32, u32, u32) {
            (
                true,
                car & CAR_INDEX_MASK,
                0,
                (car >> CAR_VARIANT_SHIFT).min(4),
            )
        }
        fn car_db_get_car_model(&self, car: u32, _second: bool) -> Option<String> {
            self.car_models
                .get(&(car & CAR_INDEX_MASK))
                .cloned()
                .or_else(|| Some(format!("car{:02}00.i3d", car & CAR_INDEX_MASK)))
        }
        fn car_db_get_idx_by_model(&self, model: &str) -> u32 {
            self.car_idx_by_model
                .get(&model.to_ascii_lowercase())
                .copied()
                .unwrap_or(0)
        }
        fn car_db_get_id_by_actor(&self, actor_id: ActorId) -> u32 {
            self.actor_car_ids.get(&actor_id).copied().unwrap_or(1)
        }
        fn car_db_get_race_cars(&self, car: u32) -> u32 {
            self.car_race_bits
                .get(&(car & CAR_INDEX_MASK))
                .copied()
                .unwrap_or(0)
        }
        fn car_db_get_steal_mask(&self, car: u32) -> u32 {
            self.car_steal_masks
                .get(&(car & CAR_INDEX_MASK))
                .copied()
                .unwrap_or(0)
        }
        fn racing_load_replay(&mut self, data: &[u8]) {
            self.racing_replay_loaded.push(data.to_vec());
        }
        fn local_system_time(&self) -> LocalDateTime {
            self.system_time
        }
        fn execute_profile_select_menu(
            &mut self,
            _profiles: &[ProfileFileHead],
        ) -> ProfileMenuResult {
            self.profile_menu_result.unwrap_or(ProfileMenuResult {
                choice: PROFILESELECT_QUIT,
                selected_index: None,
            })
        }
        fn execute_garage_end_of_mission_menu(
            &mut self,
            _items: &[GarageItem],
            discard: &mut Vec<usize>,
            _mission_cars: Option<&[ActorId]>,
        ) {
            if let Some(idx) = self.garage_discard_queue.pop_front() {
                discard.push(idx);
            }
        }
        fn execute_garage_manager_menu(
            &mut self,
            _items: &[GarageItem],
            destroy: &mut Vec<usize>,
            active: &mut u32,
            _cant_get_out: Option<ActorId>,
        ) -> i32 {
            if let Some((to_destroy, code)) = self.garage_manager_script.pop_front() {
                for idx in to_destroy {
                    destroy.push(idx);
                    *active = idx as u32;
                }
                code
            } else {
                GARAGEMANAGER_DONE
            }
        }
        fn execute_garage_summary_menu(&mut self, added: &[u32], removed: &[u32]) {
            self.garage_summary_calls
                .push((added.to_vec(), removed.to_vec()));
        }
        fn mission_name(&self) -> String {
            self.mission_name.clone()
        }
        fn mission_is_game_initialized(&self) -> bool {
            self.mission_game_initialized
        }
        fn mission_is_passed(&self) -> bool {
            self.mission_passed
        }
        fn mission_game_done(&mut self) {
            self.game_done_calls += 1;
        }
        fn mission_game_init(&mut self) {
            self.game_init_calls += 1;
        }
        fn mission_game_change_act_state(&mut self) {
            self.game_change_act_state_calls += 1;
        }
        fn mission_close(&mut self) {
            self.mission_closed += 1;
        }
        fn mission_open(&mut self, name: &str, _f1: bool, _p: u32, _f2: bool) {
            self.mission_name = name.to_owned();
            self.mission_opened.push(name.to_owned());
        }
        fn mission_load_collision(&mut self, klz_path: &str, _flag: bool) {
            self.collision_loaded.push(klz_path.to_owned());
        }
        fn mission_global_program_run(&mut self, name: &str) {
            self.global_programs.push(name.to_owned());
        }
        fn mission_game_save_get_size(&self, _full: bool) -> u32 {
            self.game_save_payload.len() as u32
        }
        fn mission_game_save(&self, _full: bool) -> Vec<u8> {
            self.game_save_payload.clone()
        }
        fn mission_game_load_before(&mut self, data: &[u8]) {
            self.game_load_before_payloads.push(data.to_vec());
        }
        fn mission_game_load(&mut self, data: &[u8]) {
            self.game_load_payloads.push(data.to_vec());
        }
        fn mission_player_energy(&self) -> Option<(f32, f32, bool)> {
            self.player_energy
        }
        fn mission_has_player(&self) -> bool {
            self.has_player
        }
        fn mission_set_player(&mut self, actor_id: ActorId) {
            self.has_player = true;
            self.assigned_player = Some(actor_id);
        }
        fn ai_groups_size(&self) -> u32 {
            self.ai_groups_payload.len() as u32
        }
        fn ai_groups_save(&self) -> Vec<u8> {
            self.ai_groups_payload.clone()
        }
        fn ai_groups_load(&mut self, data: &[u8]) {
            self.ai_groups_loaded.push(data.to_vec());
        }
        fn ai_follow_size(&self) -> u32 {
            self.ai_follow_payload.len() as u32
        }
        fn ai_follow_save(&self) -> Vec<u8> {
            self.ai_follow_payload.clone()
        }
        fn ai_follow_load(&mut self, data: &[u8]) {
            self.ai_follow_loaded.push(data.to_vec());
        }
        fn scene_find_frame(&self, name: &str) -> Option<SceneFrameInfo> {
            self.frames.get(name).copied()
        }
        fn scene_find_child_frame(&self, name: &str) -> Option<SceneFrameInfo> {
            self.child_frames.get(name).copied()
        }
        fn mission_actors(&self) -> Vec<ActorInfo> {
            self.actors.values().cloned().collect()
        }
        fn mission_global_actors(&self) -> Vec<ActorId> {
            self.global_actors.clone()
        }
        fn mission_carried_actors(&self) -> Vec<ActorId> {
            self.carried_actors.clone()
        }
        fn mission_active_actors(&self) -> Vec<ActorId> {
            self.active_actors.clone()
        }
        fn mission_inactive_actors(&self) -> Vec<ActorId> {
            self.inactive_actors.clone()
        }
        fn mission_remove_active_actor(&mut self, actor_id: ActorId) {
            self.active_actors.retain(|&id| id != actor_id);
        }
        fn mission_remove_inactive_actor(&mut self, actor_id: ActorId) {
            self.inactive_actors.retain(|&id| id != actor_id);
        }
        fn mission_push_inactive_actor(&mut self, actor_id: ActorId) {
            self.inactive_actors.push(actor_id);
        }
        fn mission_invalidate_actor(&mut self, actor_id: ActorId, _flag: bool) {
            self.invalidated_actors.push(actor_id);
        }
        fn mission_is_own_actor(&self, actor_id: ActorId) -> bool {
            self.own_actors.contains(&actor_id)
        }
        fn mission_unload_actor(&mut self, actor_id: ActorId) {
            self.unloaded_actors.push(actor_id);
        }
        fn mission_frm_act_buff_get_actor(
            &mut self,
            model_name: &str,
            _actor_type: i32,
        ) -> Option<ActorId> {
            self.buffered_actors.remove(model_name)
        }
        fn mission_frm_act_buff_store_actor(&mut self, actor_id: ActorId, _flag: bool) {
            self.stored_buffer_actors.push(actor_id);
        }
        fn mission_create_and_init_actor(
            &mut self,
            actor_type: i32,
            frame_name: &str,
            model_name: &str,
            _add_to_garage: bool,
        ) -> Option<ActorId> {
            let id = self.next_spawn_id;
            self.next_spawn_id += 1;
            self.actors.insert(
                id,
                ActorInfo {
                    id,
                    frame_name: Some(frame_name.to_owned()),
                    frame_is_model: !model_name.is_empty(),
                    model_file_name: model_name.to_owned(),
                    frame_is_on: true,
                    actor_type,
                    is_not_saved: false,
                    is_dead: false,
                    pos: [0.0; 3],
                    is_police_model: false,
                    is_car_usable: true,
                    seat_owners: Vec::new(),
                },
            );
            Some(id)
        }
        fn mission_spawn_garage_car(
            &mut self,
            slot: usize,
            model_name: &str,
            level: u32,
            _park_frame: &SceneFrameInfo,
        ) -> Option<ActorId> {
            let id = self.next_spawn_id;
            self.next_spawn_id += 1;
            self.spawned_garage
                .push((slot, model_name.to_owned(), level));
            Some(id)
        }
        fn mission_reuse_garage_car(
            &mut self,
            actor_id: ActorId,
            slot: usize,
            _park_frame: &SceneFrameInfo,
        ) {
            self.reused_garage.push((actor_id, slot));
        }
        fn mission_spawn_freeride_actors(
            &mut self,
            car_model: &str,
            start_frame: Option<SceneFrameInfo>,
            roof_off: bool,
        ) {
            self.freeride_spawned = Some((car_model.to_owned(), start_frame, roof_off));
        }
        fn actor_info(&self, actor_id: ActorId) -> Option<ActorInfo> {
            self.actors.get(&actor_id).cloned()
        }
        fn actor_save_get_size(&self, actor_id: ActorId) -> u32 {
            self.actor_save_payloads
                .get(&actor_id)
                .map_or(0, |v| v.len() as u32)
        }
        fn actor_save(&self, actor_id: ActorId) -> Vec<u8> {
            self.actor_save_payloads
                .get(&actor_id)
                .cloned()
                .unwrap_or_default()
        }
        fn actor_load_guid(&mut self, actor_id: ActorId, data: &[u8]) {
            self.actor_guid_loaded.push((actor_id, data.to_vec()));
        }
        fn actor_load(&mut self, actor_id: ActorId, data: &[u8]) {
            self.actor_state_loaded.push((actor_id, data.to_vec()));
        }
        fn actor_set_temporary(&mut self, actor_id: ActorId, _temp: bool) {
            self.temporary_actors.push(actor_id);
        }
        fn actor_human_from_car(&mut self, human_id: ActorId, car_id: ActorId) {
            self.ejected_humans.push((human_id, car_id));
        }
        fn actor_deactivate_and_hide_car(&mut self, car_id: ActorId) {
            self.deactivated_cars.push(car_id);
        }
        fn actor_game_done_and_release(&mut self, car_id: ActorId) {
            self.released_cars.push(car_id);
            self.unloaded_actors.push(car_id);
        }
    }

    #[test]
    fn constructor_destructor_and_defaults() {
        let mut host = MockHost::new();
        let mut ls = LoadSaveClass::new();
        assert_eq!(ls.replay_mode, REPLAY_OFF);
        assert!(ls.load_failed);
        assert!(ls.progress.is_none());

        ls.all_default(&mut host);
        assert!(host.car_db_inited);
        assert_eq!(ls.race_cars, 1);
        assert_eq!(ls.settings.camera, 1);
        assert_eq!(ls.settings.car_camera, 7);
        assert_eq!(ls.freeride_enabled, FREERIDE_SMALL_CITY);
        assert_eq!(ls.freeride_cars, 0);
        assert_eq!(ls.bindings[CTRL_FORWARD].code, DIK_UP);
        assert_eq!(ls.bindings[CTRL_FORWARD + CTRL_SECONDARY].code, DIK_W);
        assert_eq!(
            ls.bindings[CTRL_ACCELERATE + CTRL_SECONDARY].device,
            CONTROL_JOY
        );
        assert_eq!(ls.settings.steering_linearity, 0.2);
        assert_eq!(ls.settings.sound_volume, 1.0);
        assert!(ls.settings.speedometer_mph);

        ls.set_mission_name_id(5012);
        assert_eq!(ls.mission_name_id, 5012);

        ls.objectives.push(42);
        ls.destroy();
        assert!(ls.objectives.is_empty());
        assert!(ls.profiles.is_empty());
    }

    #[test]
    fn stream_crypt_decrypt_roundtrip_and_alignment() {
        let mut enc = GStream::new();
        enc.set_params(PROFILE_MAGIC, true, false);
        let original = b"MafiaLostHeaven1930s!".to_vec();
        let mut buf = original.clone();
        enc.crypt_in_place(&mut buf);
        // First 20 bytes encrypted, trailing 1 byte unchanged
        assert_ne!(&buf[..20], &original[..20]);
        assert_eq!(buf[20], original[20]);

        let mut dec = GStream::new();
        dec.set_params(PROFILE_MAGIC, true, false);
        dec.decrypt_in_place(&mut buf);
        assert_eq!(buf, original);
    }

    #[test]
    fn profile_lifecycle_create_enum_save_load_change_delete_close() {
        let mut host = MockHost::new();
        let mut ls = LoadSaveClass::new();

        assert!(ls.profile_create("Tommy", &mut host));
        // Case-insensitive duplicate rejected
        assert!(!ls.profile_create("tommy", &mut host));
        assert!(ls.profile_create("Paulie", &mut host));
        assert_eq!(ls.profiles.len(), 2);
        assert_eq!(ls.profile.number, 1);
        assert_eq!(ls.profile.name_str(), "Paulie");

        // Customize and save profile 1
        ls.all_default(&mut host);
        ls.race_cars = 0x15;
        ls.freeride_enabled = FREERIDE_EXTREME;
        ls.freeride_cars = 0b101;
        ls.settings.gamma = 0.25;
        ls.settings.camera = 2;
        ls.profile_save(&mut host);

        // Enumerate from disk and verify both found
        ls.profile_enum_release();
        assert!(ls.profiles.is_empty());
        let listed = ls.profile_enum_files(&host);
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].number, 0);
        assert_eq!(listed[1].number, 1);

        // Select profile 1 and load it back
        ls.profile_select(1);
        ls.race_cars = 0;
        ls.freeride_enabled = 0;
        ls.profile_load(&mut host);
        assert!(!ls.load_failed);
        assert_eq!(ls.race_cars, 0x15);
        assert_eq!(ls.freeride_enabled, FREERIDE_EXTREME);
        assert_eq!(ls.freeride_cars, 0b101);
        assert_eq!(ls.settings.camera, 2);

        // ProfileChange choosing profile 0 (only head written -> falls back to AllDefault)
        ls.profile_ignore_save = false;
        host.profile_menu_result = Some(ProfileMenuResult {
            choice: PROFILESELECT_CHOSEN,
            selected_index: Some(0),
        });
        assert!(ls.profile_change(&mut host));
        assert!(!ls.profile_ignore_save);
        assert!(ls.load_failed); // profile 0 had head only
        assert_eq!(ls.profile.number, 0);

        // ProfileChange quitting
        host.profile_menu_result = Some(ProfileMenuResult {
            choice: PROFILESELECT_QUIT,
            selected_index: None,
        });
        assert!(!ls.profile_change(&mut host));
        assert!(ls.profile_ignore_save);

        // Delete profile 1 (and verify savegame cleanup)
        host.write_file("savegame\\mafia001.005", b"dummy");
        ls.profile_enum_files(&host);
        ls.profile_delete(1, &mut host);
        assert!(!host.files.contains_key("savegame\\mafia001.sav"));
        assert!(!host.files.contains_key("savegame\\mafia001.005"));

        // Close saves profile when !profile_ignore_save and tears down subsystems
        ls.profile_ignore_save = false;
        ls.close(&mut host);
        assert!(host.indicators_destroyed);
        assert!(host.materials_unloaded);
        assert!(host.text_db_unloaded);
        assert!(host.car_db_closed);
    }

    #[test]
    fn save_game_save_enum_header_and_three_pass_load() {
        let mut host = MockHost::new();
        host.mission_name = "01mesto".to_owned();
        host.mission_game_initialized = true;
        host.player_energy = Some((0.2, 100.0, false)); // <1% alive -> clamped to 1
        host.play_time = 98765;
        host.system_time = LocalDateTime {
            year: 2002,
            month: 8,
            day: 29,
            hour: 14,
            minute: 35,
            second: 12,
        };
        host.text_db
            .insert(TEXT_SAVEGAME_NAMES + 3, "Fairplay".to_owned());
        host.game_save_payload = vec![1, 2, 3, 4, 5, 6, 7, 8];
        host.ai_groups_payload = vec![0xaa, 0xbb, 0xcc, 0xdd];
        host.ai_follow_payload = vec![0x11, 0x22, 0x33, 0x44];

        // Two actors: a garage car and the player (save_game_save writes cars first!)
        host.actors.insert(
            10,
            ActorInfo {
                id: 10,
                frame_name: Some("Tommy".to_owned()),
                frame_is_model: true,
                model_file_name: "models\\Tommy.i3d".to_owned(),
                frame_is_on: true,
                actor_type: ACTOR_PLAYER,
                is_not_saved: false,
                is_dead: false,
                pos: [0.0; 3],
                is_police_model: false,
                is_car_usable: false,
                seat_owners: Vec::new(),
            },
        );
        host.actors.insert(
            20,
            ActorInfo {
                id: 20,
                frame_name: Some("g_car_2".to_owned()),
                frame_is_model: true,
                model_file_name: "models/bolt00.i3d".to_owned(),
                frame_is_on: true,
                actor_type: ACTOR_CAR,
                is_not_saved: false,
                is_dead: false,
                pos: [0.0; 3],
                is_police_model: false,
                is_car_usable: true,
                seat_owners: Vec::new(),
            },
        );
        host.global_actors = vec![10, 20];
        host.actor_save_payloads
            .insert(10, vec![0xde, 0xad, 0xbe, 0xef]);
        host.actor_save_payloads
            .insert(20, vec![0xca, 0xfe, 0xba, 0xbe]);

        let mut ls = LoadSaveClass::new();
        ls.profile.number = 0;
        ls.save_game_create(3);
        assert_eq!(ls.save_game_get_selected_number(), 3);
        ls.set_mission_name_id(TEXT_SAVEGAME_NAMES + 3);
        ls.steal_cars = 0x7;
        ls.garage[2] = GarageCar {
            car: 5 | (2 << CAR_LEVEL_SHIFT),
            actor: Some(20),
        };
        ls.freeride.active = true;
        ls.freeride.traffic_density = 1.5;

        ls.save_game_save(true, &mut host);

        // Enumerate and load header
        let saves = ls.save_game_enum_files(&host);
        assert_eq!(saves.len(), 1);
        assert_eq!(saves[0].number, 3);
        assert_eq!(saves[0].mission_name_id, TEXT_SAVEGAME_NAMES + 3);

        let mut head = SaveGameFileHead::default();
        let mut info = SaveGameInfo::default();
        ls.save_game_load_header(0, &mut head, &mut info, &host);
        assert_eq!(head.magic, SAVEGAME_HEAD_MAGIC);
        assert_eq!(head.version, SAVEGAME_VERSION);
        assert_eq!(info.health, 1);
        assert_eq!(info.play_time, 98765);
        assert_eq!(info.steal_cars, 0x7);
        assert_eq!(info.time, (14 << 16) | (35 << 8) | 12);
        assert_eq!(info.date, (2002 << 16) | (8 << 8) | 29);

        // Load from a different mission, removing actors so pass 1 spawns them fresh
        host.mission_name = "00menu".to_owned();
        host.actors.clear();
        host.has_player = false;
        ls.steal_cars = 0;
        ls.garage_clear();
        ls.save_game_load(&mut host);

        assert_eq!(ls.steal_cars, 0x7);
        assert_eq!(ls.garage[2].car, 5); // level bits cleared
        assert!(ls.garage[2].actor.is_some());
        assert!(ls.skip_save);
        assert_eq!(host.mission_opened, vec!["01mesto"]);
        assert_eq!(host.collision_loaded, vec!["missions\\01mesto\\tree.klz"]);
        assert_eq!(host.game_load_before_payloads.len(), 1);
        assert_eq!(host.game_load_payloads.len(), 1);
        assert_eq!(host.ai_groups_loaded, vec![vec![0xaa, 0xbb, 0xcc, 0xdd]]);
        assert_eq!(host.ai_follow_loaded, vec![vec![0x11, 0x22, 0x33, 0x44]]);
        assert_eq!(host.actor_guid_loaded.len(), 2);
        assert_eq!(host.actor_state_loaded.len(), 2);
        assert!(host.assigned_player.is_some());
        assert_eq!(host.global_programs, vec!["GameAfterLoad"]);
    }

    #[test]
    fn controls_find_opposite_remove_apply_and_text_id() {
        let mut host = MockHost::new();
        let mut ls = LoadSaveClass::new();
        ls.default_controls(DEFAULTS_ALL);

        // SetOppositeBinding swaps positive/negative on joystick
        let joy_pos = ControlBinding {
            device: CONTROL_JOY,
            code: JOY_X,
            joy: 1,
            half: CONTROL_AXIS_POSITIVE,
        };
        ls.set_opposite_binding(CTRL_STEER_LEFT as i32, &joy_pos);
        assert_eq!(ls.bindings[CTRL_STEER_LEFT].half, CONTROL_AXIS_NEGATIVE);
        assert_eq!(ls.bindings[CTRL_STEER_LEFT].joy, 1);

        // Non-joystick binding does not modify target
        let key_w = ControlBinding {
            device: CONTROL_KEY,
            code: DIK_W,
            joy: 0,
            half: CONTROL_AXIS_FULL,
        };
        ls.set_opposite_binding(CTRL_STEER_LEFT as i32, &key_w);
        assert_eq!(ls.bindings[CTRL_STEER_LEFT].device, CONTROL_JOY);

        // FindBinding finds W at CTRL_FORWARD + 1
        assert_eq!(
            ls.find_binding(CTRL_BACKWARD as i32, &key_w, false, -1),
            (CTRL_FORWARD + CTRL_SECONDARY) as i32
        );
        // Unbound query returns -1
        let none = ControlBinding::default();
        assert_eq!(ls.find_binding(0, &none, false, -1), -1);

        // RemoveBinding in player group preserves opposite axis half when !any_half
        let wheel_up = ControlBinding {
            device: CONTROL_MOUSE,
            code: CONTROL_MOUSE_Z,
            joy: 0,
            half: CONTROL_AXIS_POSITIVE,
        };
        ls.remove_binding(CTRL_CYCLE_UP as i32, &wheel_up, false);
        assert_eq!(ls.bindings[CTRL_CYCLE_UP].device, CONTROL_NONE);
        assert_eq!(ls.bindings[CTRL_CYCLE_DOWN].device, CONTROL_MOUSE);

        // RemoveBinding in car group reproduces the switch fallthrough quirk for positive half
        let joy_y_pos = ControlBinding {
            device: CONTROL_JOY,
            code: JOY_Y,
            joy: 0,
            half: CONTROL_AXIS_POSITIVE,
        };
        ls.remove_binding(CTRL_BRAKE as i32, &joy_y_pos, false);
        assert_eq!(ls.bindings[CTRL_BRAKE + CTRL_SECONDARY].device, CONTROL_JOY);
        // With any_half = true, both halves are removed
        ls.remove_binding(CTRL_BRAKE as i32, &joy_y_pos, true);
        assert_eq!(
            ls.bindings[CTRL_ACCELERATE + CTRL_SECONDARY].device,
            CONTROL_NONE
        );
        assert_eq!(
            ls.bindings[CTRL_BRAKE + CTRL_SECONDARY].device,
            CONTROL_NONE
        );

        // ApplyControls & GetControlTextID
        ls.apply_controls(&mut host);
        assert_eq!(host.controls_cleared, 1);
        assert_eq!(host.controls_applied.len(), NUM_CONTROLS);
        assert_eq!(host.mouse_scale, Some((400, 400, 400)));
        assert_eq!(ls.get_control_text_id(0), 0x12d);
        assert_eq!(ls.get_control_text_id(-1), TEXT_MAFIA);
        assert_eq!(ls.get_control_text_id(NUM_CONTROLS as i32), TEXT_MAFIA);
    }

    #[test]
    fn language_select_and_refresh_sanitization() {
        let mut host = MockHost::new();
        let mut ls = LoadSaveClass::new();
        ls.default_settings(DEFAULTS_ALL);

        // -1 when game initialized does nothing
        host.mission_game_initialized = true;
        ls.language_select(u32::MAX, &mut host);
        assert!(host.text_db_loaded.is_empty());

        // -1 when uninitialized selects Czech
        host.mission_game_initialized = false;
        ls.language_select(u32::MAX, &mut host);
        assert_eq!(host.text_db_loaded, vec!["tables\\textdb_cz.def"]);
        assert_eq!(host.indicators_language, Some(LANG_CZ));

        // Explicit English
        ls.language_select(LANG_EN, &mut host);
        assert_eq!(
            host.text_db_loaded.last().map(String::as_str),
            Some("tables\\textdb_en.def")
        );

        // Refresh with extreme/NaN values must never panic or produce NaN
        ls.settings.sound_volume = -0.01; // exact zero denominator guard
        ls.settings.car_volume = 0.8;
        ls.settings.gamma = -0.5; // exact zero denominator guard (gamma * 2 + 1 == 0)
        ls.settings.camera = 99;
        ls.settings.car_camera = 2;
        ls.refresh(REFRESH_ALL, &mut host);
        assert!(host.vehicle_volume.unwrap().is_finite());
        assert_eq!(ls.settings.camera, 1);
        assert_eq!(ls.settings.car_camera, 7);
        let ramp = host.gamma_ramp.as_ref().unwrap();
        assert_eq!(ramp.red[0], 0);
        assert_eq!(ramp.red[255], 0xff00);
    }

    #[test]
    fn replay_record_playback_and_load() {
        let mut host = MockHost::new();
        let mut ls = LoadSaveClass::new();

        // Record 3 ticks
        ls.replay_set(true, false);
        let mut k = 0x05;
        ls.replay_tick(&mut k); // transitions RECORD_START -> RECORD, sets replay_dword=5
        k = 0xff; // clamped to REPLAY_KEYS (0x7f)
        ls.replay_tick(&mut k); // puts 5 at pos 0, sets replay_dword=0x7f
        assert_eq!(k, REPLAY_KEYS as i32);
        k = 0x12;
        ls.replay_tick(&mut k); // puts 0x7f at pos 1

        // Play back
        ls.replay_set(false, true);
        ls.replay_len = 2;
        let mut out = 0;
        ls.replay_tick(&mut out);
        assert_eq!(out, 0x05);
        ls.replay_tick(&mut out);
        assert_eq!(out, REPLAY_KEYS as i32);

        // ReplayLoad with racing header + replay words
        let mut blob = Vec::new();
        blob.extend_from_slice(&4u32.to_le_bytes());
        blob.extend_from_slice(&[10, 20, 30, 40]);
        blob.extend_from_slice(&0x55u32.to_le_bytes());
        blob.extend_from_slice(&0x2au32.to_le_bytes());
        host.write_file("savegame\\reply000.r02", &blob);

        assert!(ls.replay_load(2, &mut host));
        assert_eq!(host.racing_replay_loaded, vec![vec![10, 20, 30, 40]]);
        assert_eq!(ls.replay_buffer[0], 0x55);
        assert_eq!(ls.replay_buffer[1], 0x2a);
        assert_eq!(ls.replay_len, REPLAY_LENGTH);
    }

    #[test]
    fn garage_init_done_manager_destroy_and_steal_freeride() {
        let mut host = MockHost::new();
        host.frames.insert(
            "oblast_garaze_a".to_owned(),
            SceneFrameInfo {
                world_pos: [-10.0, 0.0, -10.0],
                world_dir: [0.0, 0.0, 1.0],
            },
        );
        host.frames.insert(
            "oblast_garaze_b".to_owned(),
            SceneFrameInfo {
                world_pos: [10.0, 0.0, 10.0],
                world_dir: [0.0, 0.0, 1.0],
            },
        );
        host.frames.insert(
            "park00".to_owned(),
            SceneFrameInfo {
                world_pos: [1.0, 0.0, 2.0],
                world_dir: [0.0, 0.0, 1.0],
            },
        );
        host.frames.insert(
            "park01".to_owned(),
            SceneFrameInfo {
                world_pos: [4.0, 0.0, 2.0],
                world_dir: [0.0, 0.0, 1.0],
            },
        );
        host.buffered_actors.insert("car0200.i3d".to_owned(), 500);
        host.car_idx_by_model.insert("fordttud".to_owned(), 7);
        host.car_steal_masks.insert(7, 1 << 2); // 'C'
        host.car_race_bits.insert(3, 0x80);

        let mut ls = LoadSaveClass::new();
        ls.garage[0].car = 1;
        ls.garage[1].car = 2;
        ls.garage_game_init(&mut host);
        assert_eq!(host.spawned_garage.len(), 1);
        assert_eq!(host.reused_garage, vec![(500, 1)]);
        assert_eq!(ls.garage[1].actor, Some(500));
        assert_eq!(host.radar_added.len(), 2);

        // Steal & Freeride helpers
        ls.enable_steal(b'c');
        assert!(ls.can_steal("fordttud", &host));
        ls.freeride_enable_car(b'A');
        ls.freeride_enable_car(b'd');
        assert_eq!(ls.freeride_get_enabled_cars(), (1 << 0) | (1 << 3));
        ls.freeride_enable(FREERIDE_COUNTRYSIDE);
        assert_eq!(ls.freeride_enabled, FREERIDE_COUNTRYSIDE);
        ls.freeride_store_a(4, FREERIDE_ROOF_OFF, 1.2, 0.8, 0.5);
        ls.freeride_store_b(3);
        assert_eq!(ls.freeride_get_state(), 3);
        host.child_frames.insert(
            "emeth_3".to_owned(),
            SceneFrameInfo {
                world_pos: [50.0, 1.0, 60.0],
                world_dir: [1.0, 0.0, 0.0],
            },
        );
        ls.freeride_setup(&mut host);
        assert!(ls.freeride.active);
        let spawned = host.freeride_spawned.as_ref().unwrap();
        assert_eq!(spawned.0, "car0400.i3d");
        assert!(spawned.2); // roof_off

        // CarIsStolen, CarCantGetOut, GarageGameDone with a car in the garage box
        let car_in_box = 700;
        host.actors.insert(
            car_in_box,
            ActorInfo {
                id: car_in_box,
                frame_name: Some("stolen_bolt".to_owned()),
                frame_is_model: true,
                model_file_name: "bolt00.i3d".to_owned(),
                frame_is_on: true,
                actor_type: ACTOR_CAR,
                is_not_saved: false,
                is_dead: false,
                pos: [0.0, 0.0, 0.0],
                is_police_model: false,
                is_car_usable: true,
                seat_owners: Vec::new(),
            },
        );
        host.actor_car_ids.insert(car_in_box, 3);
        host.active_actors.push(car_in_box);
        ls.car_is_stolen(Some(car_in_box));
        ls.car_cant_get_out(Some(500));
        ls.show_results = true;
        host.mission_passed = true;
        ls.garage[0].actor = None;
        ls.garage[1].actor = None;
        ls.garage_game_done(None, &mut host);
        assert_eq!(ls.garage[2].car, 3);
        assert_eq!(ls.race_cars & 0x80, 0x80);
        assert_eq!(host.garage_summary_calls.len(), 1);

        // CarManager + DestroyCar (occupied car is skipped, empty garage slot is destroyed)
        let occupied_car = 800;
        host.actors.insert(
            occupied_car,
            ActorInfo {
                id: occupied_car,
                frame_name: Some("occupied".to_owned()),
                frame_is_model: true,
                model_file_name: "bolt00.i3d".to_owned(),
                frame_is_on: true,
                actor_type: ACTOR_CAR,
                is_not_saved: false,
                is_dead: false,
                pos: [0.0, 0.0, 0.0],
                is_police_model: false,
                is_car_usable: true,
                seat_owners: vec![Some((1, ACTOR_PLAYER))],
            },
        );
        let mut occupied_item = GarageItem {
            car: 1,
            actor: Some(occupied_car),
            slot: 0,
        };
        ls.destroy_car(&mut occupied_item, &mut host);
        assert_eq!(ls.garage[0].car, 1); // not destroyed because occupied

        host.garage_manager_script
            .push_back((vec![0], GARAGEMANAGER_DONE));
        ls.car_manager(&mut host);
        assert_eq!(ls.garage[0].car, 0);
        assert_eq!(host.fade_calls.len(), 1);
    }

    #[test]
    fn execute_credits_parses_renders_and_stops_on_key() {
        let mut host = MockHost::new();
        host.text_db.insert(100, "DIRECTOR".to_owned());

        let mut raw = vec![0u8; CREDIT_ENTRY_BYTES * 2];
        // Entry 0: heading
        write_u32_le(&mut raw, 0x00, CREDIT_HEADING);
        write_u32_le(&mut raw, 0x08, 100);
        // Entry 1: role
        let base = CREDIT_ENTRY_BYTES;
        write_u32_le(&mut raw, base, CREDIT_ROLE);
        raw[base + 0x0c..base + 0x11].copy_from_slice(b"Lead\0");
        raw[base + 0x4c..base + 0x52].copy_from_slice(b"Tommy\0");
        host.dta_files.insert("tables\\credits.def".to_owned(), raw);

        // Render two frames then press a key
        host.credits_keys.push_back(0);
        host.credits_keys.push_back(0);
        host.credits_keys.push_back(1);
        host.credits_deltas.push_back(200);
        host.credits_deltas.push_back(200);

        let ls = LoadSaveClass::new();
        ls.execute_credits(&mut host);
        assert_eq!(host.credits_font_calls, vec![true, false]);
        assert!(!host.drawn_scaled_texts.is_empty());
        assert_eq!(host.drawn_scaled_texts[0].text, "DIRECTOR");
    }

    #[test]
    fn profile_load_preserves_sniper_binding_without_false_conflict() {
        let mut host = MockHost::new();
        let mut ls = LoadSaveClass::new();
        assert!(ls.profile_create("SniperTester", &mut host));
        ls.all_default(&mut host);
        let default_sniper = ls.bindings[CTRL_SNIPER];
        assert_eq!(default_sniper.device, CONTROL_KEY);
        assert_eq!(default_sniper.code, DIK_R);
        ls.profile_save(&mut host);

        ls.bindings[CTRL_SNIPER] = ControlBinding::default();
        ls.profile_load(&mut host);
        assert!(!ls.load_failed);
        assert_eq!(ls.bindings[CTRL_SNIPER], default_sniper);
    }

    #[test]
    fn gstream_rejects_truncated_and_wrong_magic_and_reports_write_result() {
        let mut host = MockHost::new();
        // Truncated header (< STREAM_HEAD_BYTES) rejected
        host.write_file("savegame\\trunc.sav", &[1u8; STREAM_HEAD_BYTES - 1]);
        let mut s = GStream::new();
        s.set_params(PROFILE_MAGIC, true, false);
        assert!(!s.open_read(&host, "savegame\\trunc.sav"));

        // Wrong stream magic rejected
        let mut bad_magic = vec![0u8; STREAM_HEAD_BYTES + 8];
        write_u32_le(&mut bad_magic, 0, 0xDEAD_BEEF);
        host.write_file("savegame\\badmagic.sav", &bad_magic);
        assert!(!s.open_read(&host, "savegame\\badmagic.sav"));

        // close_write returns true on successful write and false when unopened
        let mut w = GStream::new();
        w.set_params(PROFILE_MAGIC, true, false);
        assert!(!w.close_write(&mut host, "savegame\\empty.sav"));
        assert!(w.open_write());
        w.write_adr(&[1, 2, 3, 4]);
        assert!(w.close_write(&mut host, "savegame\\good.sav"));
        assert!(s.open_read(&host, "savegame\\good.sav"));
        let mut out = [0u8; 4];
        assert_eq!(s.read_adr(&mut out), 4);
        assert_eq!(out, [1, 2, 3, 4]);
        // EOF read_adr does not overwrite buffer or corrupt state
        let mut eof = [0xAAu8; 4];
        assert_eq!(s.read_adr(&mut eof), 0);
        assert_eq!(eof, [0xAAu8; 4]);
    }

    #[test]
    fn save_game_load_rejects_bad_magic_or_version_without_overwriting_state() {
        let mut host = MockHost::new();
        let mut ls = LoadSaveClass::new();
        ls.profile.number = 0;
        ls.savegame.number = 2;
        ls.savegame.mission_name_id = 7777;

        let bad_head = SaveGameFileHead {
            magic: 0x1234_5678,
            version: SAVEGAME_VERSION,
            mission_name_id: 9999,
            ..SaveGameFileHead::default()
        };

        let mut stream = GStream::new();
        stream.set_params(SAVEGAME_MAGIC, true, false);
        assert!(stream.open_write());
        stream.write_adr(&bad_head.to_bytes());
        assert!(stream.close_write(&mut host, "savegame\\mafia000.002"));

        ls.save_game_load(&mut host);
        assert_eq!(ls.savegame.mission_name_id, 7777);

        let mut loaded_head = SaveGameFileHead::default();
        let mut loaded_info = SaveGameInfo::default();
        ls.savegames.push(SaveGameFileHead {
            number: 2,
            ..SaveGameFileHead::default()
        });
        ls.save_game_load_header(0, &mut loaded_head, &mut loaded_info, &host);
        assert_eq!(loaded_head.magic, 0);
    }
}
