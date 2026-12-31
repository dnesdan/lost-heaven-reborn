#![forbid(unsafe_code)]
//! Day 4 VC6 Parity Port — Cutscene Recorder & Seagull Flock (`game/mission/C_recorder.cpp`, `Game.exe`).
//!
//! Faithful pure-std behavioral ports of all 33 missing VC6-matched functions in `game/mission/C_recorder.cpp`:
//! - `C_recorder::CreateRecords` (`0x005987f0`, RVA `0x1987f0`)
//! - `C_recorder::ResetRecords` (`0x00598970`, RVA `0x198970`)
//! - `C_recorder::SetTime` (`0x00598b80`, RVA `0x198b80`)
//! - `C_recorder::RemoveActors` (`0x005990e0`, RVA `0x1990e0`)
//! - `C_recorder::HasActor` (`0x005991e0`, RVA `0x1991e0`)
//! - `C_recorder::HasActor2Only` (`0x00599370`, RVA `0x199370`)
//! - `C_recorder::RecSaveFull` (`0x0059ac30`, RVA `0x19ac30`)
//! - `C_recorder::GetSaveSize` (`0x0059b210`, RVA `0x19b210`)
//! - `C_recorder::SaveBuffer` (`0x0059b2a0`, RVA `0x19b2a0`)
//! - `C_recorder::LoadBuffer` (`0x0059b430`, RVA `0x19b430`)
//! - `C_recorder::SaveFile` (`0x0059b570`, RVA `0x19b570`)
//! - `C_recorder::LoadFile` (`0x0059b5b0`, RVA `0x19b5b0`)
//! - `C_cutscene_anim_names::LoadBuffer` (`0x0059b8c0`, RVA `0x19b8c0`)
//! - `C_cutscene_anim_names::SaveBuffer` (`0x0059b940`, RVA `0x19b940`)
//! - `C_cutscene_anim_names::LoadFile` (`0x0059b9a0`, RVA `0x19b9a0`)
//! - `C_cutscene_anim_names::SaveFile` (`0x0059ba40`, RVA `0x19ba40`)
//! - `C_cutscene_anim_names::GetSaveSize` (`0x0059bb70`, RVA `0x19bb70`)
//! - `C_recorder::AddAnim` (`0x0059bb90`, RVA `0x19bb90`)
//! - `C_recorder::CreateAnim` (`0x0059bc20`, RVA `0x19bc20`)
//! - `C_recorder::GetAnim` (`0x0059bdb0`, RVA `0x19bdb0`)
//! - `C_recorder::CreateAnims` (`0x0059c2f0`, RVA `0x19c2f0`)
//! - `C_recorder::RecUpdateActors` (`0x0059c690`, RVA `0x19c690`)
//! - `C_cutscene_recording::ReleaseData` (`0x0059d350`, RVA `0x19d350`)
//! - `C_cutscene_recording::UpdateActors` (`0x0059d3c0`, RVA `0x19d3c0`)
//! - `C_recorder::GetAnimEndTime` (`0x0059e020`, RVA `0x19e020`)
//! - `C_recorder::SetOverlay` (`0x0059e110`, RVA `0x19e110`)
//! - `C_recorder::TickDabing` (`0x0059e170`, RVA `0x19e170`)
//! - `C_recorder::OpenShow` (`0x0059e180`, RVA `0x19e180`)
//! - `C_recorder::TickShow` (`0x0059e1f0`, RVA `0x19e1f0`)
//! - `C_seagull::GameInit` (`0x0059e890`, RVA `0x19e890`)
//! - `C_seagull::GameDone` (`0x0059f6a0`, RVA `0x19f6a0`)
//! - `C_seagull::Collision` (`0x0059f710`, RVA `0x19f710`)
//! - `C_seagull::AI` (`0x0059f920`, RVA `0x19f920`)

use std::io::{Read, Write};
use std::ops::{Add, AddAssign, Mul, Sub};

// ============================================================================
// Constants (exact Game.exe / LS3DF / mafia-re VC6 values)
// ============================================================================

/// Zero-epsilon matching LS3DF `MRG_ZERO` (`ls3df.h`).
pub const MRG_ZERO: f32 = 1.0e-8;

/// VC6 MSVCRT `RAND_MAX` (`0x7fff` = 32767).
pub const VC6_RAND_MAX: u32 = 0x7fff;

/// `C_recorder::state` values (`C_recorder.h:9-13`).
pub const CUTSCENE_IDLE: u32 = 0;
pub const CUTSCENE_PLAY: u32 = 1;
pub const CUTSCENE_RECORD: u32 = 2;
pub const CUTSCENE_STATE_3: u32 = 3;
pub const CUTSCENE_STOPPED: u32 = 4;

/// Cutscene recording file magic (`C_recorder.h:429`).
pub const CUTSCENE_FILE_MAGIC: i32 = 0x1631;

/// Base animation ID offset for `C_recorder::GetAnimEndTime` (`C_recorder.h:739`).
pub const CUTSCENE_ANIM_ID_BASE: u32 = 0x400;

/// Animation track `.tck` file version (`C_animations.h:14`).
pub const TCK_VERSION: i32 = 4;

/// Animation set options (`I3D_ANIMOPTIONS`, `I3d_interpolator.h:7-11`).
pub const I3DANIMOP_NONE: u32 = 0;
pub const I3DANIMOP_ONCE: u32 = 1;
pub const I3DANIMOP_LOOP: u32 = 2;

/// `C_cutscene_records` constants (`C_recorder.h:174-180`).
pub const RECORDS_NO_KEY: i32 = -666;
pub const RECORDS_BLOCK_SIZE: usize = 0x1800;
pub const RECORDS_BLOCK_LIMIT: usize = 0x0ff0;
pub const RECORDS_BLOCK_HEADER: usize = 8;
pub const RECORDS_BLOCK_END: u32 = 0xeeee_eeee;
pub const CUTSCENE_RECORD_HEADER_SIZE: i32 = 8;

/// Actor type IDs (`C_actor.h:18-56`).
pub const ACTOR_ACTOR: i32 = 1;
pub const ACTOR_PLAYER: i32 = 2;
pub const ACTOR_HUMAN: i32 = 3;
pub const ACTOR_CAR: i32 = 4;
pub const ACTOR_DOOR: i32 = 6;
pub const ACTOR_DYN_OBJECT: i32 = 9;
pub const ACTOR_DROP_OUT: i32 = 0x11;
pub const ACTOR_SEAGULL: i32 = 0x17;
pub const ACTOR_ENTITY: i32 = 0x1b;

/// Actor cutscene flag bits (`C_actor.h:90-97`).
pub const ACTF_CUTSCENE_PLAYED: u32 = 0x01;
pub const ACTF_CUTSCENE_RECORDED: u32 = 0x02;
pub const ACTF_CUTSCENE_PLAY: u32 = 0x04;
pub const ACTF_CUTSCENE_RECORD: u32 = 0x08;
pub const ACTF_CUTSCENE: u32 = 0x10;

/// Initial `last_id` for `C_cutscene_anim_names` (`C_recorder.cpp:1427`).
pub const ANIM_NAMES_INITIAL_LAST_ID: i32 = 0x100;

/// Fixed string field byte sizes matching x86 struct layouts (`C_recorder.h`).
pub const ANIM_NAME_LEN: usize = 0x30;
pub const RECORD_NAME_LEN: usize = 0x24;
pub const OVERLAY_TEXTURE_LEN: usize = 0x10;
pub const SOUND_FRAME_NAME_LEN: usize = 0x20;
pub const DABING_FRAME_NAME_LEN: usize = 0x18;
pub const MORPH_FRAME_NAME_LEN: usize = 0x20;

/// Exact x86 serialized struct byte sizes (`C_recorder.h`).
pub const CUTSCENE_FILE_HEADER_SIZE: usize = 0x60;
pub const CUTSCENE_FILE_ACTOR_SIZE: usize = 0x6c;
pub const CUTSCENE_CAMERA_KEY_SIZE: usize = 0x40;
pub const CUTSCENE_TARGET_KEY_SIZE: usize = 0x38;
pub const CUTSCENE_SPEED_KEY_SIZE: usize = 0x0c;
pub const CUTSCENE_OVERLAY_KEY_SIZE: usize = 0x20;
pub const CUTSCENE_PROGRAM_SIZE: usize = 0x28;
pub const CUTSCENE_SOUND_SIZE: usize = 0x28;
pub const CUTSCENE_DABING_SIZE: usize = 0x24;
pub const CUTSCENE_SUBTITLE_SIZE: usize = 0x0c;
pub const CUTSCENE_MORPH_SIZE: usize = 0x2c;
pub const CUTSCENE_TRACKS_HEAD_SIZE: usize = 0x0c;
pub const ANIM_NAME_DISK_ENTRY_SIZE: usize = 4 + ANIM_NAME_LEN;
pub const SAVE_BUFFER_ACTOR_HEADER_SIZE: usize = 4 + RECORD_NAME_LEN + 7 * 4;

/// Seagull states & constants (`C_recorder.h:762-770`, `g_colls.h`, `game.h`).
pub const SEAGULL_STATE_0: i32 = 0;
pub const SEAGULL_RESPAWN: i32 = 1;
pub const SEAGULL_FLYING: i32 = 2;
pub const SEAGULL_FALLING: i32 = 4;
pub const SEAGULL_MAX_PLANES: usize = 18;
pub const SEAGULL_FLOCK_COUNT: usize = 5;
pub const SEAGULL_MODEL_NAME: &str = "racek.i3d";

/// Pathweb stop flag (`WEBF_STOP`, `pathweb.h`).
pub const WEBF_STOP: u16 = 0x0008;

/// Dynamic collision & explosion constants (`g_colls.h`, `game.h`).
pub const COLF_ALL: u32 = 0xffff_ffff;
pub const DYNCOLL_OBB: u32 = 0x40;
pub const DYNCOLLF_UPPER: u32 = 0x0000_0002;
pub const DYNCOLLF_UNKNOWN_4: u32 = 0x0000_0004;
pub const DYNCOLLF_SEAGULL: u32 = 0x0004_0000;
pub const SOUND_EXPLOSION: i32 = 0x12;

/// Defensive cap for binary deserialization item counts.
const MAX_DESERIALIZE_ITEMS: usize = 65_536;

/// Defensive cap for seagull respawn rejection-sampling attempts.
const MAX_RESPAWN_ATTEMPTS: usize = 65_536;

// ============================================================================
// Math Primitives & Deterministic VC6 RNG
// ============================================================================

/// 3D vector (`S_vector`, 12 bytes).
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

    pub fn dot(self, rhs: Self) -> f32 {
        self.x * rhs.x + self.y * rhs.y + self.z * rhs.z
    }

    pub fn magnitude_sq(self) -> f32 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }

    /// Exact LS3DF `S_vector::Magnitude` (`I3d_math.h:254-262`).
    pub fn magnitude(self) -> f32 {
        let sq = self.magnitude_sq();
        if sq < MRG_ZERO {
            return 0.0;
        }
        if (sq - 1.0).abs() < MRG_ZERO {
            return 1.0;
        }
        sq.sqrt()
    }

    /// Exact LS3DF `S_vector::Normalize` (`I3d_math.h:340-360`).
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

    /// Exact LS3DF `S_vector::GetNormal(u1, v1, w1)` (`I3d_math.h:1022-1028`): `(w1 - v1) x (u1 - v1)`.
    pub fn get_normal(u1: Self, v1: Self, w1: Self) -> Self {
        let u = w1 - v1;
        let v = u1 - v1;
        Self {
            x: u.y * v.z - u.z * v.y,
            y: u.z * v.x - u.x * v.z,
            z: u.x * v.y - u.y * v.x,
        }
    }

    pub fn write_le(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.x.to_le_bytes());
        out.extend_from_slice(&self.y.to_le_bytes());
        out.extend_from_slice(&self.z.to_le_bytes());
    }

    pub fn read_le(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < 12 {
            return None;
        }
        let x = read_f32_le(bytes, 0)?;
        let y = read_f32_le(bytes, 4)?;
        let z = read_f32_le(bytes, 8)?;
        Some(Self { x, y, z })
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

/// Plane (`S_plane`, 16 bytes): `normal.dot(p) + d == 0`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Plane {
    pub normal: Vec3,
    pub d: f32,
}

impl Plane {
    pub const fn new(normal: Vec3, d: f32) -> Self {
        Self { normal, d }
    }

    /// Exact `S_plane::ComputePlane` with `GAME_PLANE_NORMAL_XZY` (`I3d_math.h:1505-1548`).
    pub fn compute_plane_xzy(v0: Vec3, v1: Vec3, v2: Vec3) -> Self {
        let mut normal = Vec3::get_normal(v0, v1, v2);
        let sq = (normal.x * normal.x + normal.z * normal.z) + normal.y * normal.y;
        if (sq - 1.0).abs() >= MRG_ZERO {
            if sq < MRG_ZERO {
                if normal.x != 0.0 {
                    normal.x = if normal.x < 0.0 { -1.0 } else { 1.0 };
                } else if normal.z != 0.0 {
                    normal.z = if normal.z < 0.0 { -1.0 } else { 1.0 };
                } else {
                    normal.y = if normal.y < 0.0 { -1.0 } else { 1.0 };
                }
            } else {
                let inv = 1.0 / sq.sqrt();
                normal.x *= inv;
                normal.y *= inv;
                normal.z *= inv;
            }
        }
        let d = -normal.dot(v0);
        Self { normal, d }
    }
}

/// Axis-aligned bounding box (`I3D_bbox`, 24 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BBox {
    pub min: Vec3,
    pub max: Vec3,
}

/// Bounding sphere (`I3D_bsphere`, 16 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BSphere {
    pub pos: Vec3,
    pub radius: f32,
}

/// 4x4 row-major matrix (`S_matrix`, 64 bytes).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mat4 {
    pub m: [[f32; 4]; 4],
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
}

impl Default for Mat4 {
    fn default() -> Self {
        Self::IDENTITY
    }
}

/// Exact VC6 MSVCRT `rand()` linear congruential generator (`holdrand = holdrand * 214013 + 2531011`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Vc6Rng {
    state: u32,
}

impl Vc6Rng {
    pub const fn new(seed: u32) -> Self {
        Self { state: seed }
    }

    pub fn next_rand(&mut self) -> i32 {
        self.state = self.state.wrapping_mul(214_013).wrapping_add(2_531_011);
        ((self.state >> 16) & VC6_RAND_MAX) as i32
    }
}

impl Default for Vc6Rng {
    fn default() -> Self {
        Self::new(1)
    }
}

// ============================================================================
// Fixed-Buffer String & Little-Endian Helpers
// ============================================================================

fn copy_c_str<const N: usize>(src: &str) -> [u8; N] {
    let mut out = [0u8; N];
    if N == 0 {
        return out;
    }
    let bytes = src.as_bytes();
    let len = bytes.len().min(N - 1);
    out[..len].copy_from_slice(&bytes[..len]);
    out
}

fn c_str_slice(buf: &[u8]) -> &str {
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    std::str::from_utf8(&buf[..end]).unwrap_or("")
}

fn read_i32_le(bytes: &[u8], offset: usize) -> Option<i32> {
    let slice = bytes.get(offset..offset + 4)?;
    Some(i32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_u32_le(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice = bytes.get(offset..offset + 4)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_f32_le(bytes: &[u8], offset: usize) -> Option<f32> {
    let slice = bytes.get(offset..offset + 4)?;
    Some(f32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_exact_i32<R: Read>(reader: &mut R) -> Option<i32> {
    let mut b = [0u8; 4];
    reader.read_exact(&mut b).ok()?;
    Some(i32::from_le_bytes(b))
}

// ============================================================================
// Section 1: C_cutscene_anim_names (`game/mission/C_recorder.cpp`, 5 missing fns)
// ============================================================================

/// An entry in `C_cutscene_anim_names` (`S_cutscene_anim_name`, 0x38 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CutsceneAnimName {
    pub id: i32,
    pub name: [u8; ANIM_NAME_LEN],
    pub value: i32,
}

impl CutsceneAnimName {
    pub fn new(id: i32, name: &str) -> Self {
        Self {
            id,
            name: copy_c_str(name),
            value: 0,
        }
    }

    pub fn name_str(&self) -> &str {
        c_str_slice(&self.name)
    }
}

/// Cutscene animation name table (`C_cutscene_anim_names`, 0x10 bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CutsceneAnimNames {
    pub items: Vec<CutsceneAnimName>,
    pub last_id: i32,
}

impl CutsceneAnimNames {
    /// `C_cutscene_anim_names::C_cutscene_anim_names` (`0x0059b5f0`).
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            last_id: ANIM_NAMES_INITIAL_LAST_ID,
        }
    }

    /// `C_cutscene_anim_names::NewId` (`0x0059b610`).
    pub fn new_id(&mut self) -> i32 {
        self.last_id = self.last_id.wrapping_add(1);
        self.last_id
    }

    /// `C_cutscene_anim_names::AddItem` (`0x0059b620`).
    pub fn add_item(&mut self, id: i32, name: &str) -> bool {
        self.items.push(CutsceneAnimName::new(id, name));
        true
    }

    /// `C_cutscene_anim_names::FindId` (`0x0059b740`).
    pub fn find_id(&self, name: &str) -> i32 {
        for item in &self.items {
            if item.name_str() == name {
                return item.id;
            }
        }
        -1
    }

    /// `C_cutscene_anim_names::GetName` (`0x0059b7c0`).
    pub fn get_name(&self, id: i32) -> Option<&str> {
        for item in &self.items {
            if item.id == id {
                return Some(item.name_str());
            }
        }
        None
    }

    /// `C_cutscene_anim_names::GetValue` (`0x0059b800`).
    pub fn get_value(&self, id: i32) -> i32 {
        for item in &self.items {
            if item.id == id {
                return item.value;
            }
        }
        0
    }

    /// `C_cutscene_anim_names::SetValue` (`0x0059b840`).
    pub fn set_value(&mut self, id: i32, value: i32) {
        for item in &mut self.items {
            if item.id == id {
                item.value = value;
            }
        }
    }

    /// `C_cutscene_anim_names::GetNumItems` (`0x0059b880`).
    pub fn get_num_items(&self) -> i32 {
        self.items.len() as i32
    }

    /// `C_cutscene_anim_names::Reset` (`0x0059b890`) / `Clear` (`0x0059bb50`).
    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// `C_cutscene_anim_names::LoadBuffer` (`Game.exe` `0x0059b8c0`, RVA `0x19b8c0`).
    ///
    /// Reads `num_items` (`i32`), `last_id` (`i32`), then `num_items` entries of
    /// `(id: i32, name: [u8; 0x30])`, zeroing each entry's `value`.
    pub fn load_buffer(&mut self, buf: &[u8]) -> bool {
        let Some(num_items_raw) = read_i32_le(buf, 0) else {
            return false;
        };
        let Some(last_id) = read_i32_le(buf, 4) else {
            return false;
        };
        if num_items_raw < 0 || (num_items_raw as usize) > MAX_DESERIALIZE_ITEMS {
            return false;
        }
        let num_items = num_items_raw as usize;
        let needed = 8usize.saturating_add(num_items.saturating_mul(ANIM_NAME_DISK_ENTRY_SIZE));
        if buf.len() < needed {
            return false;
        }
        let mut loaded = Vec::with_capacity(num_items);
        let mut offset = 8usize;
        for _ in 0..num_items {
            let Some(id) = read_i32_le(buf, offset) else {
                return false;
            };
            offset += 4;
            let mut name = [0u8; ANIM_NAME_LEN];
            name.copy_from_slice(&buf[offset..offset + ANIM_NAME_LEN]);
            offset += ANIM_NAME_LEN;
            loaded.push(CutsceneAnimName { id, name, value: 0 });
        }
        self.items = loaded;
        self.last_id = last_id;
        true
    }

    /// `C_cutscene_anim_names::SaveBuffer` (`Game.exe` `0x0059b940`, RVA `0x19b940`).
    ///
    /// Writes `num_items` (`i32`), `last_id` (`i32`), then each entry's `(id: i32, name: [u8; 0x30])`.
    /// `value` is intentionally omitted, matching `C_recorder.cpp:1551-1563`.
    pub fn save_buffer(&self, out: &mut Vec<u8>) -> bool {
        out.reserve(self.get_save_size().max(0) as usize);
        out.extend_from_slice(&(self.items.len() as i32).to_le_bytes());
        out.extend_from_slice(&self.last_id.to_le_bytes());
        for item in &self.items {
            out.extend_from_slice(&item.id.to_le_bytes());
            out.extend_from_slice(&item.name);
        }
        true
    }

    /// `C_cutscene_anim_names::LoadFile` (`Game.exe` `0x0059b9a0`, RVA `0x19b9a0`).
    ///
    /// Reads the exact binary stream produced by `SaveFile`, clearing each loaded entry's `value`.
    pub fn load_file<R: Read>(&mut self, reader: &mut R) -> bool {
        let Some(num_items_raw) = read_exact_i32(reader) else {
            return false;
        };
        let Some(last_id) = read_exact_i32(reader) else {
            return false;
        };
        if num_items_raw < 0 || (num_items_raw as usize) > MAX_DESERIALIZE_ITEMS {
            return false;
        }
        let num_items = num_items_raw as usize;
        let mut loaded = Vec::with_capacity(num_items);
        for _ in 0..num_items {
            let Some(id) = read_exact_i32(reader) else {
                return false;
            };
            let mut name = [0u8; ANIM_NAME_LEN];
            if reader.read_exact(&mut name).is_err() {
                return false;
            }
            loaded.push(CutsceneAnimName { id, name, value: 0 });
        }
        self.items = loaded;
        self.last_id = last_id;
        true
    }

    /// `C_cutscene_anim_names::SaveFile` (`Game.exe` `0x0059ba40`, RVA `0x19ba40`).
    ///
    /// Writes `num_items`, `last_id`, and each item's `id` and 48-byte `name` to `writer`.
    pub fn save_file<W: Write>(&self, writer: &mut W) -> bool {
        if writer
            .write_all(&(self.items.len() as i32).to_le_bytes())
            .is_err()
        {
            return false;
        }
        if writer.write_all(&self.last_id.to_le_bytes()).is_err() {
            return false;
        }
        for item in &self.items {
            if writer.write_all(&item.id.to_le_bytes()).is_err() {
                return false;
            }
            if writer.write_all(&item.name).is_err() {
                return false;
            }
        }
        true
    }

    /// `C_cutscene_anim_names::GetSaveSize` (`Game.exe` `0x0059bb70`, RVA `0x19bb70`).
    ///
    /// Exact formula: `num_items * (sizeof(int) + 0x30) + sizeof(int) + sizeof(int)`.
    pub fn get_save_size(&self) -> i32 {
        let mut size: i32 = 0;
        for _ in 0..self.items.len() {
            size += ANIM_NAME_DISK_ENTRY_SIZE as i32;
        }
        size + 4 + 4
    }
}

impl Default for CutsceneAnimNames {
    fn default() -> Self {
        Self::new()
    }
}

// ============================================================================
// Section 2: C_cutscene_records & C_cutscene_recording (`C_recorder.cpp`, 2 missing fns)
// ============================================================================

/// Unique actor handle used in pure-std parity code.
pub type ActorId = u32;

/// Unique animation set handle.
pub type AnimSetHandle = u32;

/// Unique model frame handle for seagull flock instances.
pub type ModelId = u32;

/// Per-actor cutscene record stream (`C_cutscene_records`, 0x5c bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CutsceneRecords {
    /// Byte offset into `first_block` for the current record (`cur`).
    pub cur: Option<usize>,
    /// Byte offset into `first_block` for the next record (`next`).
    pub next: Option<usize>,
    /// Byte offset mirror (`unknown_8`).
    pub unknown_8: Option<usize>,
    /// Byte offset mirror (`unknown_c`).
    pub unknown_c: Option<usize>,
    /// Byte offset mirror (`unknown_10`).
    pub unknown_10: Option<usize>,
    /// Timestamp of the last recorded key (`RECORDS_NO_KEY` = -666 when empty).
    pub last_key_time: i32,
    /// Backing block bytes (`first_block`), starting with an 8-byte `RECORDS_BLOCK_HEADER`.
    pub first_block: Option<Vec<u8>>,
    /// Marker for whether `last_block` is valid (offset 0 in single-block layout).
    pub last_block: Option<usize>,
    /// Records identifier (`"act0"`, `"hum0"`, `"car0"`, `"box0"`, `"drp0"`, `"unk0"`, ...).
    pub name: [u8; RECORD_NAME_LEN],
    /// Record payload sizes by type index `0..=3` (`record_sizes[0]` is `sizeof(S_cutscene_record)` = 8).
    pub record_sizes: [i32; 4],
    /// Set to `1` once playback reaches `last_key_time`, cleared to `0` by `RewindActor`.
    pub ended: i32,
    /// Associated actor handle, if bound.
    pub actor_id: Option<ActorId>,
}

impl CutsceneRecords {
    pub fn new(size1: i32, size2: i32, size3: i32, name: &str) -> Self {
        Self {
            cur: None,
            next: None,
            unknown_8: None,
            unknown_c: None,
            unknown_10: None,
            last_key_time: RECORDS_NO_KEY,
            first_block: None,
            last_block: None,
            name: copy_c_str(name),
            record_sizes: [CUTSCENE_RECORD_HEADER_SIZE, size1, size2, size3],
            ended: 0,
            actor_id: None,
        }
    }

    pub fn name_str(&self) -> &str {
        c_str_slice(&self.name)
    }

    /// Drops the backing record block (`C_cutscene_records::Reset`).
    pub fn reset_blocks(&mut self) {
        self.first_block = None;
        self.last_block = None;
    }

    /// Walks records in `first_block` past `RECORDS_BLOCK_HEADER` up to `last_key_time`
    /// (`C_cutscene_records::GetRecordsSize`).
    pub fn get_records_size(&self) -> i32 {
        let Some(block) = self.first_block.as_deref() else {
            return 0;
        };
        if self.last_key_time == RECORDS_NO_KEY || block.len() <= RECORDS_BLOCK_HEADER {
            return 0;
        }
        let mut offset = RECORDS_BLOCK_HEADER;
        let mut total: i32 = 0;
        while offset + 8 <= block.len() {
            let Some(rec_time) = read_i32_le(block, offset) else {
                break;
            };
            let Some(rec_type) = read_i32_le(block, offset + 4) else {
                break;
            };
            if rec_time as u32 == RECORDS_BLOCK_END {
                break;
            }
            if !(0..4).contains(&rec_type) {
                break;
            }
            let rec_size = self.record_sizes[rec_type as usize];
            if rec_size <= 0 {
                break;
            }
            total = total.saturating_add(rec_size);
            offset = offset.saturating_add(rec_size as usize);
            if rec_time >= self.last_key_time {
                break;
            }
        }
        total
    }

    /// Extracts the serialized block bytes of length `get_records_size() + RECORDS_BLOCK_HEADER`.
    pub fn block_slice_for_save(&self) -> Vec<u8> {
        let save_len = (self.get_records_size().max(0) as usize) + RECORDS_BLOCK_HEADER;
        let mut out = vec![0u8; save_len];
        if let Some(block) = self.first_block.as_deref() {
            let copy_len = block.len().min(save_len);
            out[..copy_len].copy_from_slice(&block[..copy_len]);
        }
        out
    }
}

/// Entry in `C_cutscene_recording::actors` (`S_cutscene_actor`, 0x58 bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CutsceneActorEntry {
    /// Non-zero (`1`) when `records` points into shared `C_cutscene_recording::data`.
    pub in_data: i32,
    /// Actor type (`ACTOR_*`).
    pub actor_type: i32,
    /// Actor frame name, or `"<NONE>"` once detached / unbound.
    pub frame_name: [u8; RECORD_NAME_LEN],
    /// Records name (e.g. `"hum0"`).
    pub name: [u8; RECORD_NAME_LEN],
    /// Bound actor handle (`None` for `"<NONE>"`).
    pub actor_id: Option<ActorId>,
    /// Owned/attached records payload.
    pub records: Option<CutsceneRecords>,
}

impl CutsceneActorEntry {
    pub fn frame_name_str(&self) -> &str {
        c_str_slice(&self.frame_name)
    }

    pub fn name_str(&self) -> &str {
        c_str_slice(&self.name)
    }
}

/// Parameter bundle for `CutsceneRecording::add_entry` (avoids wide parameter lists).
#[derive(Debug, Clone)]
pub struct AddEntryParams {
    pub add: bool,
    pub shared: bool,
    pub name: String,
    pub actor_id: Option<ActorId>,
    pub records: CutsceneRecords,
    pub actor_type: i32,
}

/// Cutscene recording actor/buffer owner (`C_cutscene_recording`, 0x24 bytes).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CutsceneRecording {
    /// Shared loaded records buffer (`C_cutscene_recording::data`).
    pub data: Option<Vec<u8>>,
    /// Active actor recording entries (`C_cutscene_recording::actors`).
    pub actors: Vec<CutsceneActorEntry>,
    /// Pending actor bindings from `RecAddActor` (`C_cutscene_recording::rec_actors`).
    pub rec_actors: Vec<([u8; RECORD_NAME_LEN], ActorId)>,
}

impl CutsceneRecording {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn has_data(&self) -> bool {
        self.data.is_some()
    }

    pub fn set_data(&mut self, data: Vec<u8>) -> bool {
        if data.is_empty() || self.has_data() {
            return false;
        }
        self.data = Some(data);
        true
    }

    pub fn find_actor_index(&self, name: &str) -> Option<usize> {
        self.actors.iter().position(|e| e.name_str() == name)
    }

    pub fn find_actor_with_frame_index(&self, name: &str, frame_name: Option<&str>) -> Option<usize> {
        for (idx, entry) in self.actors.iter().enumerate() {
            if entry.name_str() == name {
                match frame_name {
                    None => return Some(idx),
                    Some(expected) => {
                        if entry.frame_name_str() == expected {
                            return Some(idx);
                        }
                        return None;
                    }
                }
            }
        }
        None
    }

    /// `C_cutscene_recording::RemoveActor` (`0x0059d1f0`).
    pub fn remove_actor<H: RecorderHost + ?Sized>(
        &mut self,
        actor_id: ActorId,
        drop_records: bool,
        host: &mut H,
    ) {
        if let Some(pos) = self.actors.iter().position(|e| e.actor_id == Some(actor_id)) {
            if drop_records {
                if self.actors[pos].in_data == 0 {
                    if let Some(rec) = self.actors[pos].records.as_mut() {
                        rec.reset_blocks();
                    }
                }
                self.actors[pos].records = None;
                host.set_actor_records(actor_id, None);
            }
            self.actors[pos].actor_id = None;
            self.actors.remove(pos);
        }
    }

    /// `C_cutscene_recording::Clear` (`0x0059d2c0`).
    pub fn clear<H: RecorderHost + ?Sized>(&mut self, host: &mut H) {
        for entry in &mut self.actors {
            if entry.in_data == 0 {
                if let Some(rec) = entry.records.as_mut() {
                    rec.reset_blocks();
                }
            }
            if let Some(aid) = entry.actor_id {
                host.clear_actor_first_block(aid);
            }
        }
        self.actors.clear();
        self.release_data();
    }

    /// `C_cutscene_recording::ReleaseData` (`Game.exe` `0x0059d350`, RVA `0x19d350`).
    ///
    /// Frees `self.data` unless at least one entry in `self.actors` still has `in_data == 1`.
    pub fn release_data(&mut self) {
        if self.data.is_some() {
            let count = self.actors.iter().filter(|e| e.in_data == 1).count();
            if count == 0 {
                self.data = None;
            }
        }
    }

    /// `C_cutscene_recording::AddEntry` (`0x0059d740`).
    pub fn add_entry<H: RecorderHost + ?Sized>(
        &mut self,
        params: AddEntryParams,
        played_actors: &mut Vec<ActorId>,
        recorded_actors: &[ActorId],
        host: &mut H,
    ) {
        if !params.add {
            return;
        }
        if let Some(idx) = self.find_actor_with_frame_index(&params.name, None) {
            let entry = &mut self.actors[idx];
            if entry.in_data == 0 && entry.records.as_ref() != Some(&params.records) {
                if let Some(old_rec) = entry.records.as_mut() {
                    old_rec.reset_blocks();
                }
            }
            entry.in_data = if params.shared { 1 } else { 0 };
            entry.actor_type = params.actor_type;
            if let Some(existing_actor) = entry.actor_id {
                host.set_actor_records(existing_actor, Some(params.records.clone()));
            }
            entry.records = Some(params.records);
        } else {
            let mut frame_name = copy_c_str::<RECORD_NAME_LEN>("<NONE>");
            if let Some(aid) = params.actor_id {
                let already_present =
                    played_actors.contains(&aid) || recorded_actors.contains(&aid);
                if !already_present {
                    played_actors.push(aid);
                    host.set_actor_records(aid, None);
                    let flags = host.get_actor_flags(aid);
                    host.set_actor_flags(aid, flags | ACTF_CUTSCENE);
                    host.set_cutscene_play(aid, true);
                    host.set_cutscene_record(aid, false);
                }
                if let Some(fname) = host.get_actor_frame_name(aid) {
                    frame_name = copy_c_str(&fname);
                }
                host.set_actor_records(aid, Some(params.records.clone()));
            }
            self.actors.push(CutsceneActorEntry {
                in_data: if params.shared { 1 } else { 0 },
                actor_type: params.actor_type,
                frame_name,
                name: copy_c_str(&params.name),
                actor_id: params.actor_id,
                records: Some(params.records),
            });
            if let Some(aid) = params.actor_id {
                rewind_actor_in_host(aid, host);
            }
        }
    }

    /// `C_cutscene_recording::AddActor` (`0x0059da60`).
    pub fn add_actor<H: RecorderHost + ?Sized>(&mut self, actor_id: ActorId, host: &H) {
        let Some(rec) = host.get_actor_records(actor_id) else {
            return;
        };
        let frame_name = host
            .get_actor_frame_name(actor_id)
            .unwrap_or_else(|| "<NONE>".to_string());
        self.actors.push(CutsceneActorEntry {
            in_data: 0,
            actor_type: host.get_actor_type(actor_id),
            frame_name: copy_c_str(&frame_name),
            name: rec.name,
            actor_id: Some(actor_id),
            records: Some(rec),
        });
    }

    /// `C_cutscene_recording::UpdateActors` (`Game.exe` `0x0059d3c0`, RVA `0x19d3c0`).
    ///
    /// Drops all entries that have a bound actor, then re-adds every played actor and every
    /// recorded actor whose records have a non-empty `first_block`.
    pub fn update_actors<H: RecorderHost + ?Sized>(
        &mut self,
        played_actors: &mut Vec<ActorId>,
        recorded_actors: &[ActorId],
        host: &mut H,
    ) {
        self.actors.retain(|entry| entry.actor_id.is_none());

        let played_snapshot: Vec<ActorId> = played_actors.clone();
        for aid in played_snapshot {
            if let Some(rec) = host.get_actor_records(aid) {
                if rec.first_block.is_some() {
                    let rec_name = rec.name_str().to_string();
                    let actor_type = host.get_actor_type(aid);
                    self.add_entry(
                        AddEntryParams {
                            add: true,
                            shared: false,
                            name: rec_name,
                            actor_id: Some(aid),
                            records: rec,
                            actor_type,
                        },
                        played_actors,
                        recorded_actors,
                        host,
                    );
                }
            }
        }

        for &aid in recorded_actors {
            if let Some(rec) = host.get_actor_records(aid) {
                if rec.first_block.is_some() {
                    let rec_name = rec.name_str().to_string();
                    let actor_type = host.get_actor_type(aid);
                    self.add_entry(
                        AddEntryParams {
                            add: true,
                            shared: false,
                            name: rec_name,
                            actor_id: Some(aid),
                            records: rec,
                            actor_type,
                        },
                        played_actors,
                        recorded_actors,
                        host,
                    );
                }
            }
        }
    }
}

/// Shared rewind implementation matching `C_recorder::RewindActor` (`0x0059a240`).
fn rewind_actor_in_host<H: RecorderHost + ?Sized>(actor_id: ActorId, host: &mut H) {
    if let Some(mut rec) = host.get_actor_records(actor_id) {
        if rec.first_block.is_some() {
            rec.cur = Some(RECORDS_BLOCK_HEADER);
            rec.unknown_8 = Some(RECORDS_BLOCK_HEADER);
            rec.unknown_10 = Some(RECORDS_BLOCK_HEADER);
        } else {
            rec.cur = None;
            rec.unknown_8 = None;
            rec.unknown_10 = None;
        }
        rec.next = rec.cur;
        rec.ended = 0;
        host.set_actor_records(actor_id, Some(rec));
    }
}

// ============================================================================
// Section 3: Cutscene Tracks, Animation & Recording File Binary Layouts
// ============================================================================

/// Camera spline key (`S_cutscene_camera_key`, 0x40 = 64 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CutsceneCameraKey {
    pub time: u32,
    pub key_time: u32,
    pub flags: u32,
    pub pos: Vec3,
    pub tangent_out: Vec3,
    pub tangent_in: Vec3,
    pub roll: f32,
    pub fov: f32,
    pub ease_out: f32,
    pub ease_in: f32,
}

impl CutsceneCameraKey {
    pub fn write_le(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.time.to_le_bytes());
        out.extend_from_slice(&self.key_time.to_le_bytes());
        out.extend_from_slice(&self.flags.to_le_bytes());
        self.pos.write_le(out);
        self.tangent_out.write_le(out);
        self.tangent_in.write_le(out);
        out.extend_from_slice(&self.roll.to_le_bytes());
        out.extend_from_slice(&self.fov.to_le_bytes());
        out.extend_from_slice(&self.ease_out.to_le_bytes());
        out.extend_from_slice(&self.ease_in.to_le_bytes());
    }
}

/// Camera target spline key (`S_cutscene_target_key`, 0x38 = 56 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CutsceneTargetKey {
    pub time: u32,
    pub key_time: u32,
    pub flags: u32,
    pub pos: Vec3,
    pub tangent_out: Vec3,
    pub tangent_in: Vec3,
    pub ease_out: f32,
    pub ease_in: f32,
}

impl CutsceneTargetKey {
    pub fn write_le(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.time.to_le_bytes());
        out.extend_from_slice(&self.key_time.to_le_bytes());
        out.extend_from_slice(&self.flags.to_le_bytes());
        self.pos.write_le(out);
        self.tangent_out.write_le(out);
        self.tangent_in.write_le(out);
        out.extend_from_slice(&self.ease_out.to_le_bytes());
        out.extend_from_slice(&self.ease_in.to_le_bytes());
    }
}

/// Camera track (`S_cutscene_camera_track`, 0x18 bytes).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CutsceneCameraTrack {
    pub keys: Vec<CutsceneCameraKey>,
    pub targets: Vec<CutsceneTargetKey>,
    pub cur_key: usize,
    pub cur_target: usize,
}

/// Speed key (`S_cutscene_speed_key`, 0x0c = 12 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CutsceneSpeedKey {
    pub time: u32,
    pub scaled_time: i32,
    pub speed: f32,
}

impl CutsceneSpeedKey {
    pub fn write_le(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.time.to_le_bytes());
        out.extend_from_slice(&self.scaled_time.to_le_bytes());
        out.extend_from_slice(&self.speed.to_le_bytes());
    }
}

/// Speed key table (`S_cutscene_speed_keys`, 0x0c bytes).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CutsceneSpeedKeys {
    pub keys: Vec<CutsceneSpeedKey>,
    pub cur_key: usize,
}

/// Overlay fade/texture key (`S_cutscene_overlay_key`, 0x20 = 32 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CutsceneOverlayKey {
    pub flags: u32,
    pub fade_out: f32,
    pub fade_in: f32,
    pub color: u32,
    pub texture: [u8; OVERLAY_TEXTURE_LEN],
}

impl CutsceneOverlayKey {
    pub fn write_le(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.flags.to_le_bytes());
        out.extend_from_slice(&self.fade_out.to_le_bytes());
        out.extend_from_slice(&self.fade_in.to_le_bytes());
        out.extend_from_slice(&self.color.to_le_bytes());
        out.extend_from_slice(&self.texture);
    }
}

/// Overlay track (`S_cutscene_overlay_track`, 0x0c bytes).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CutsceneOverlayTrack {
    pub keys: Vec<CutsceneOverlayKey>,
    pub cur_key: usize,
}

/// Timed global program trigger (`S_cutscene_program`, 0x28 = 40 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CutsceneProgram {
    pub time: u32,
    pub name: [u8; RECORD_NAME_LEN],
}

impl CutsceneProgram {
    pub fn new(time: u32, name: &str) -> Self {
        Self {
            time,
            name: copy_c_str(name),
        }
    }

    pub fn write_le(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.time.to_le_bytes());
        out.extend_from_slice(&self.name);
    }
}

/// Timed sound switch event (`S_cutscene_sound`, 0x28 = 40 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CutsceneSound {
    pub time: u32,
    pub mode: i32,
    pub frame_name: [u8; SOUND_FRAME_NAME_LEN],
}

impl CutsceneSound {
    pub fn new(time: u32, mode: i32, frame_name: &str) -> Self {
        Self {
            time,
            mode,
            frame_name: copy_c_str(frame_name),
        }
    }

    pub fn write_le(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.time.to_le_bytes());
        out.extend_from_slice(&self.mode.to_le_bytes());
        out.extend_from_slice(&self.frame_name);
    }
}

/// Timed dubbing event (`S_cutscene_dabing`, 0x24 = 36 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CutsceneDabing {
    pub time: u32,
    pub chanel: i32,
    pub speech: u32,
    pub frame_name: [u8; DABING_FRAME_NAME_LEN],
}

impl CutsceneDabing {
    pub fn new(time: u32, chanel: i32, speech: u32, frame_name: &str) -> Self {
        Self {
            time,
            chanel,
            speech,
            frame_name: copy_c_str(frame_name),
        }
    }

    pub fn write_le(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.time.to_le_bytes());
        out.extend_from_slice(&self.chanel.to_le_bytes());
        out.extend_from_slice(&self.speech.to_le_bytes());
        out.extend_from_slice(&self.frame_name);
    }
}

/// Timed subtitle event (`S_cutscene_subtitle`, 0x0c = 12 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CutsceneSubtitle {
    pub time: u32,
    pub duration: u32,
    pub text_id: u32,
}

impl CutsceneSubtitle {
    pub fn write_le(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.time.to_le_bytes());
        out.extend_from_slice(&self.duration.to_le_bytes());
        out.extend_from_slice(&self.text_id.to_le_bytes());
    }
}

/// Timed facial morph event (`S_cutscene_morph`, 0x2c = 44 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CutsceneMorph {
    pub time: u32,
    pub duration: i32,
    pub frame_name: [u8; MORPH_FRAME_NAME_LEN],
    pub level: [[u8; 2]; 2],
}

impl CutsceneMorph {
    pub fn new(time: u32, duration: i32, frame_name: &str, level: [[u8; 2]; 2]) -> Self {
        Self {
            time,
            duration,
            frame_name: copy_c_str(frame_name),
            level,
        }
    }

    pub fn write_le(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.time.to_le_bytes());
        out.extend_from_slice(&self.duration.to_le_bytes());
        out.extend_from_slice(&self.frame_name);
        out.push(self.level[0][0]);
        out.push(self.level[0][1]);
        out.push(self.level[1][0]);
        out.push(self.level[1][1]);
    }
}

/// Generic timed track (`S_cutscene_track`, 0x0c bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CutsceneTrack<T> {
    pub items: Vec<T>,
    pub next: usize,
}

impl<T> Default for CutsceneTrack<T> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            next: 0,
        }
    }
}

/// Generic event list (`S_cutscene_events`, 0x0c bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CutsceneEvents<T> {
    pub items: Vec<T>,
    pub last: i32,
}

impl<T> Default for CutsceneEvents<T> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            last: -1,
        }
    }
}

/// Animation `.tck` movement track (`S_cutscene_tck`, 0x44 bytes).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CutsceneTck {
    pub length: u32,
    pub key_time: i32,
    pub start_pos: Vec3,
    pub end_pos: Vec3,
    pub positions: Vec<Vec3>,
    pub directions: Vec<Vec3>,
    pub has_directions: bool,
}

/// Loaded cutscene animation (`S_cutscene_anim`, 0x48 bytes).
#[derive(Debug, Clone, PartialEq)]
pub struct CutsceneAnim {
    pub anim_set: AnimSetHandle,
    pub tck: CutsceneTck,
}

/// Recording file header (`S_cutscene_file_header`, 0x60 = 96 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CutsceneFileHeader {
    pub magic: i32,
    pub names_size: i32,
    pub data_size: u32,
    pub num_actors: u32,
    pub unknown_10: i32,
    pub num_keys: u32,
    pub num_targets: u32,
    pub lists_size: u32,
    pub tracks_size: u32,
    pub reserved: [i32; 15],
}

impl CutsceneFileHeader {
    pub fn write_le(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.magic.to_le_bytes());
        out.extend_from_slice(&self.names_size.to_le_bytes());
        out.extend_from_slice(&self.data_size.to_le_bytes());
        out.extend_from_slice(&self.num_actors.to_le_bytes());
        out.extend_from_slice(&self.unknown_10.to_le_bytes());
        out.extend_from_slice(&self.num_keys.to_le_bytes());
        out.extend_from_slice(&self.num_targets.to_le_bytes());
        out.extend_from_slice(&self.lists_size.to_le_bytes());
        out.extend_from_slice(&self.tracks_size.to_le_bytes());
        for word in &self.reserved {
            out.extend_from_slice(&word.to_le_bytes());
        }
    }

    pub fn read_le(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < CUTSCENE_FILE_HEADER_SIZE {
            return None;
        }
        let mut reserved = [0i32; 15];
        for (i, slot) in reserved.iter_mut().enumerate() {
            *slot = read_i32_le(bytes, 0x24 + i * 4)?;
        }
        Some(Self {
            magic: read_i32_le(bytes, 0x00)?,
            names_size: read_i32_le(bytes, 0x04)?,
            data_size: read_u32_le(bytes, 0x08)?,
            num_actors: read_u32_le(bytes, 0x0c)?,
            unknown_10: read_i32_le(bytes, 0x10)?,
            num_keys: read_u32_le(bytes, 0x14)?,
            num_targets: read_u32_le(bytes, 0x18)?,
            lists_size: read_u32_le(bytes, 0x1c)?,
            tracks_size: read_u32_le(bytes, 0x20)?,
            reserved,
        })
    }
}

/// Recording file actor entry (`S_cutscene_file_actor`, 0x6c = 108 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CutsceneFileActor {
    pub frame_name: [u8; RECORD_NAME_LEN],
    pub name: [u8; RECORD_NAME_LEN],
    pub record_sizes: [i32; 4],
    pub ended: i32,
    pub last_key_time: i32,
    pub actor_type: i32,
    pub size: u32,
    pub offset: u32,
}

impl CutsceneFileActor {
    pub fn write_le(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.frame_name);
        out.extend_from_slice(&self.name);
        for sz in &self.record_sizes {
            out.extend_from_slice(&sz.to_le_bytes());
        }
        out.extend_from_slice(&self.ended.to_le_bytes());
        out.extend_from_slice(&self.last_key_time.to_le_bytes());
        out.extend_from_slice(&self.actor_type.to_le_bytes());
        out.extend_from_slice(&self.size.to_le_bytes());
        out.extend_from_slice(&self.offset.to_le_bytes());
    }

    pub fn read_le(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < CUTSCENE_FILE_ACTOR_SIZE {
            return None;
        }
        let mut frame_name = [0u8; RECORD_NAME_LEN];
        frame_name.copy_from_slice(&bytes[0x00..0x24]);
        let mut name = [0u8; RECORD_NAME_LEN];
        name.copy_from_slice(&bytes[0x24..0x48]);
        let record_sizes = [
            read_i32_le(bytes, 0x48)?,
            read_i32_le(bytes, 0x4c)?,
            read_i32_le(bytes, 0x50)?,
            read_i32_le(bytes, 0x54)?,
        ];
        Some(Self {
            frame_name,
            name,
            record_sizes,
            ended: read_i32_le(bytes, 0x58)?,
            last_key_time: read_i32_le(bytes, 0x5c)?,
            actor_type: read_i32_le(bytes, 0x60)?,
            size: read_u32_le(bytes, 0x64)?,
            offset: read_u32_le(bytes, 0x68)?,
        })
    }
}

/// Monotonic per-actor-type record naming counters (`records_act`..`records_unk`, `0x647a5c..0x647a70`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RecordNameCounters {
    pub act: i32,
    pub r#box: i32,
    pub car: i32,
    pub hum: i32,
    pub drp: i32,
    pub unk: i32,
}

/// Tracks whether `C_recorder::records_data` still holds `RECORDS_DATA_NONE` (`(uchar*)1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordsDataState {
    /// Initial sentinel `RECORDS_DATA_NONE` (`(uchar*)1`).
    NoneSentinel,
    /// Backing records buffer loaded from a recording file.
    Loaded,
}

// ============================================================================
// Section 4: Host Interfaces (`RecorderHost`, `ShowHost`, `RecorderFileIo`)
// ============================================================================

/// Engine & mission callbacks invoked by `C_recorder` methods.
pub trait RecorderHost {
    fn get_actor_type(&self, actor_id: ActorId) -> i32;
    fn get_actor_frame_name(&self, actor_id: ActorId) -> Option<String>;
    fn get_actor_flags(&self, actor_id: ActorId) -> u32;
    fn set_actor_flags(&mut self, actor_id: ActorId, flags: u32);
    fn set_cutscene_play(&mut self, actor_id: ActorId, on: bool);
    fn set_cutscene_record(&mut self, actor_id: ActorId, on: bool);
    fn get_actor_records(&self, actor_id: ActorId) -> Option<CutsceneRecords>;
    fn set_actor_records(&mut self, actor_id: ActorId, records: Option<CutsceneRecords>);
    fn clear_actor_first_block(&mut self, actor_id: ActorId);
    fn place_at_time(&mut self, actor_id: ActorId, time: i32) -> bool;
    fn play_record(&mut self, actor_id: ActorId, time: i32);
    fn play_step(&mut self, actor_id: ActorId, time: u32);
    fn create_animation_set(&mut self) -> AnimSetHandle;
    fn open_animation_set(&mut self, handle: AnimSetHandle, path: &str) -> bool;
    fn set_anim_set_options(&mut self, handle: AnimSetHandle, options: u32);
    fn get_anim_set_end_time(&self, handle: AnimSetHandle) -> i32;
    fn release_animation_set(&mut self, handle: AnimSetHandle);
    fn anim_cache_dirs(&self) -> &[String];
    fn read_tck_bytes(&self, path: &str) -> Option<Vec<u8>>;
    fn set_overlay_texture(&mut self, name: Option<&str>, opaque: bool, reload: bool);
    fn set_overlay_fade(&mut self, fade: f32, color: u32);
    fn dabing_tick(&mut self, time: u32);
    fn write_file(&mut self, path: &str, data: &[u8]) -> bool;
    fn read_file(&self, path: &str) -> Option<Vec<u8>>;
}

/// Video/audio `IShow` host interface for `OpenShow` and `TickShow`.
pub trait ShowHost {
    fn open(&mut self, name: &str, open_flags: u32) -> bool;
    fn play(&mut self);
    fn pause(&mut self);
    fn stop(&mut self);
    fn get_current_pos(&self) -> u32;
    fn set_current_pos(&mut self, pos: u32);
    fn get_event(&mut self) -> u32;
    fn release(&mut self);
}

// ============================================================================
// Section 5: C_recorder (`game/mission/C_recorder.cpp`, 22 missing fns)
// ============================================================================

/// Cutscene recorder & playback controller (`C_recorder`, `0x12c` bytes).
#[derive(Debug, Clone, PartialEq)]
pub struct CutsceneRecorder {
    pub actors: Vec<ActorId>,
    pub recorded_actors: Vec<ActorId>,
    pub anims: Vec<Option<CutsceneAnim>>,
    pub camera: CutsceneCameraTrack,
    pub overlay: CutsceneOverlayTrack,
    pub speed_keys: CutsceneSpeedKeys,
    pub dabing: CutsceneTrack<CutsceneDabing>,
    pub anim_names: CutsceneAnimNames,
    pub recording: CutsceneRecording,
    pub subtitles: CutsceneTrack<CutsceneSubtitle>,
    pub programs: CutsceneEvents<CutsceneProgram>,
    pub sounds: CutsceneEvents<CutsceneSound>,
    pub morphs: CutsceneTrack<CutsceneMorph>,
    pub state: u32,
    pub prev_state: i32,
    pub records_data: RecordsDataState,
    pub cur_time: i32,
    pub scaled_time: u32,
    pub time_speed: f32,
    pub closed: bool,
    pub speed_keys_on: bool,
    pub name_counters: RecordNameCounters,
    pub show_open: bool,
    pub cutscene_show_start: i32,
}

impl CutsceneRecorder {
    /// `C_recorder::C_recorder` (`0x0059cc40`).
    pub fn new() -> Self {
        Self {
            actors: Vec::new(),
            recorded_actors: Vec::new(),
            anims: Vec::new(),
            camera: CutsceneCameraTrack::default(),
            overlay: CutsceneOverlayTrack::default(),
            speed_keys: CutsceneSpeedKeys::default(),
            dabing: CutsceneTrack::default(),
            anim_names: CutsceneAnimNames::new(),
            recording: CutsceneRecording::new(),
            subtitles: CutsceneTrack::default(),
            programs: CutsceneEvents::default(),
            sounds: CutsceneEvents::default(),
            morphs: CutsceneTrack::default(),
            state: CUTSCENE_STOPPED,
            prev_state: CUTSCENE_IDLE as i32,
            records_data: RecordsDataState::NoneSentinel,
            cur_time: 0,
            scaled_time: 0,
            time_speed: 1.0,
            closed: true,
            speed_keys_on: true,
            name_counters: RecordNameCounters::default(),
            show_open: false,
            cutscene_show_start: 0,
        }
    }

    /// `C_recorder::CreateRecords` (`Game.exe` `0x005987f0`, RVA `0x1987f0`).
    ///
    /// Allocates a fresh `CutsceneRecords` with `record_sizes = [8, size1, size2, size3]`,
    /// `last_key_time = RECORDS_NO_KEY`, and assigns the monotonic actor-type prefix name
    /// (`act%d`, `box%d`, `car%d`, `hum%d`, `drp%d`, `unk%d`).
    pub fn create_records(
        &mut self,
        size1: i32,
        size2: i32,
        size3: i32,
        actor_type: i32,
    ) -> CutsceneRecords {
        let name = match actor_type {
            ACTOR_ACTOR => {
                let n = self.name_counters.act;
                self.name_counters.act += 1;
                format!("act{n}")
            }
            ACTOR_DYN_OBJECT => {
                let n = self.name_counters.r#box;
                self.name_counters.r#box += 1;
                format!("box{n}")
            }
            ACTOR_CAR => {
                let n = self.name_counters.car;
                self.name_counters.car += 1;
                format!("car{n}")
            }
            ACTOR_PLAYER | ACTOR_HUMAN | ACTOR_ENTITY => {
                let n = self.name_counters.hum;
                self.name_counters.hum += 1;
                format!("hum{n}")
            }
            ACTOR_DROP_OUT => {
                let n = self.name_counters.drp;
                self.name_counters.drp += 1;
                format!("drp{n}")
            }
            _ => {
                let n = self.name_counters.unk;
                self.name_counters.unk += 1;
                format!("unk{n}")
            }
        };
        CutsceneRecords::new(size1, size2, size3, &name)
    }

    /// `C_recorder::ResetRecords` (`Game.exe` `0x00598970`, RVA `0x198970`).
    ///
    /// Clears record cursors and blocks and resets `last_key_time` to `RECORDS_NO_KEY`.
    /// No-op when `records` is `None`.
    pub fn reset_records(&self, records: Option<&mut CutsceneRecords>) {
        if let Some(rec) = records {
            rec.cur = None;
            rec.next = None;
            rec.unknown_8 = None;
            rec.unknown_c = None;
            rec.unknown_10 = None;
            rec.last_key_time = RECORDS_NO_KEY;
            rec.first_block = None;
            rec.last_block = None;
        }
    }

    /// `C_recorder::SetTime` (`Game.exe` `0x00598b80`, RVA `0x198b80`).
    ///
    /// Updates `cur_time`, computes `scaled_time` and `time_speed` from speed keys (advancing
    /// `subtitles.next` when speed keys are enabled), and in `CUTSCENE_IDLE` / `CUTSCENE_STATE_3`
    /// places every actor via `place_at_time`, falling back to `replay_actor(actor, 0)` on `false`.
    pub fn set_time<H: RecorderHost + ?Sized>(&mut self, time: i32, host: &mut H) {
        self.cur_time = time;
        if !self.speed_keys_on {
            self.scaled_time = self.cur_time as u32;
            self.time_speed = 1.0;
        } else {
            if !self.speed_keys.keys.is_empty() {
                self.speed_keys.cur_key = 0;
                let last = self.speed_keys.keys.len() - 1;
                while self.speed_keys.cur_key < last
                    && (self.speed_keys.keys[self.speed_keys.cur_key + 1].time as i64)
                        < (self.cur_time as i64)
                {
                    self.speed_keys.cur_key += 1;
                }
                let k = self.speed_keys.keys[self.speed_keys.cur_key];
                let delta = (self.cur_time as i64 - k.time as i64) as f32;
                self.scaled_time = ((delta * k.speed) as i32 + k.scaled_time) as u32;
                self.time_speed = k.speed;
            } else {
                self.scaled_time = self.cur_time as u32;
                self.time_speed = 1.0;
            }
            while self.subtitles.next < self.subtitles.items.len()
                && self.scaled_time >= self.subtitles.items[self.subtitles.next].time
            {
                self.subtitles.next += 1;
            }
        }

        if self.state == CUTSCENE_IDLE || self.state == CUTSCENE_STATE_3 {
            let played = self.actors.clone();
            for aid in played {
                if !host.place_at_time(aid, self.scaled_time as i32) {
                    self.replay_actor(aid, 0, host);
                }
            }
            let recorded = self.recorded_actors.clone();
            for aid in recorded {
                if !host.place_at_time(aid, self.scaled_time as i32) {
                    self.replay_actor(aid, 0, host);
                }
            }
        }
    }

    /// `C_recorder::RemoveActor` (`0x00599010`).
    pub fn remove_actor<H: RecorderHost + ?Sized>(
        &mut self,
        actor_id: ActorId,
        drop_records: bool,
        host: &mut H,
    ) -> bool {
        self.recording.remove_actor(actor_id, drop_records, host);
        if let Some(idx) = self.actors.iter().position(|&a| a == actor_id) {
            let flags = host.get_actor_flags(actor_id);
            host.set_actor_flags(actor_id, flags & !ACTF_CUTSCENE);
            self.actors.remove(idx);
            return true;
        }
        if let Some(idx) = self.recorded_actors.iter().position(|&a| a == actor_id) {
            self.recorded_actors.remove(idx);
            return true;
        }
        false
    }

    /// `C_recorder::RemoveActors` (`Game.exe` `0x005990e0`, RVA `0x1990e0`).
    ///
    /// Matches VC6 behavior verbatim:
    /// - When `records_data == RECORDS_DATA_NONE`, iterates `i = 0..actors.len()` calling
    ///   `RemoveActor(actors[i], true)` (which shrinks the vector while incrementing `i`,
    ///   skipping every other element), and does the same for `recorded_actors`.
    /// - Otherwise, frees each actor's records, clears `ACTF_CUTSCENE`, sets actor records to
    ///   `None` without emptying the vectors, and calls `recording.clear()`.
    pub fn remove_actors<H: RecorderHost + ?Sized>(&mut self, host: &mut H) {
        if self.records_data == RecordsDataState::NoneSentinel {
            let mut i = 0;
            while i < self.actors.len() {
                let aid = self.actors[i];
                self.remove_actor(aid, true, host);
                i += 1;
            }
            let mut j = 0;
            while j < self.recorded_actors.len() {
                let aid = self.recorded_actors[j];
                self.remove_actor(aid, true, host);
                j += 1;
            }
        } else {
            for &aid in &self.actors {
                let flags = host.get_actor_flags(aid);
                host.set_actor_flags(aid, flags & !ACTF_CUTSCENE);
                host.set_actor_records(aid, None);
            }
            for &aid in &self.recorded_actors {
                let flags = host.get_actor_flags(aid);
                host.set_actor_flags(aid, flags & !ACTF_CUTSCENE);
                host.set_actor_records(aid, None);
            }
            self.recording.clear(host);
        }
    }

    /// `C_recorder::HasActor` (`Game.exe` `0x005991e0`, RVA `0x1991e0`).
    pub fn has_actor(&self, actor_id: ActorId) -> bool {
        self.actors.contains(&actor_id) || self.recorded_actors.contains(&actor_id)
    }

    /// `C_recorder::HasActor2Only` (`Game.exe` `0x00599370`, RVA `0x199370`).
    ///
    /// Returns `true` iff `actor_id` is in `recorded_actors` and NOT in `actors`.
    pub fn has_actor2_only(&self, actor_id: ActorId) -> bool {
        if self.actors.contains(&actor_id) {
            return false;
        }
        self.recorded_actors.contains(&actor_id)
    }

    /// `C_recorder::RewindActor` (`0x0059a240`).
    pub fn rewind_actor<H: RecorderHost + ?Sized>(&self, actor_id: ActorId, host: &mut H) {
        rewind_actor_in_host(actor_id, host);
    }

    /// `C_recorder::PlayActor` (`0x0059a2a0`).
    pub fn play_actor<H: RecorderHost + ?Sized>(
        &self,
        actor_id: ActorId,
        time: u32,
        host: &mut H,
    ) {
        let Some(mut rec) = host.get_actor_records(actor_id) else {
            return;
        };
        if rec.first_block.is_none() || rec.cur.is_none() || rec.next.is_none() {
            return;
        }
        if rec.ended == 0 {
            loop {
                let Some(next_off) = rec.next else {
                    break;
                };
                let (next_time, next_type) = {
                    let Some(block) = rec.first_block.as_deref() else {
                        break;
                    };
                    let Some(rt) = read_i32_le(block, next_off) else {
                        break;
                    };
                    let Some(ty) = read_i32_le(block, next_off + 4) else {
                        break;
                    };
                    (rt, ty)
                };
                if (self.scaled_time as i32) < next_time {
                    break;
                }
                rec.cur = Some(next_off);
                if next_time < rec.last_key_time && (0..4).contains(&next_type) {
                    let sz = rec.record_sizes[next_type as usize].max(0) as usize;
                    rec.next = Some(next_off.saturating_add(sz));
                }
                if (next_type & 2) != 0 {
                    rec.unknown_8 = Some(next_off);
                    if (next_type & 3) != 0 {
                        rec.unknown_10 = Some(next_off);
                    }
                }
                host.set_actor_records(actor_id, Some(rec.clone()));
                host.play_record(actor_id, self.scaled_time as i32);
                if next_time >= rec.last_key_time {
                    break;
                }
            }
        }
        host.set_actor_records(actor_id, Some(rec.clone()));
        host.play_step(actor_id, time);
        if (self.scaled_time as i32) >= rec.last_key_time {
            rec.ended = 1;
            host.set_actor_records(actor_id, Some(rec));
        }
    }

    /// `C_recorder::ReplayActor` (`0x0059a360`).
    pub fn replay_actor<H: RecorderHost + ?Sized>(
        &self,
        actor_id: ActorId,
        time: u32,
        host: &mut H,
    ) {
        self.rewind_actor(actor_id, host);
        self.play_actor(actor_id, time, host);
    }

    /// `C_recorder::GetTracksSize` (`0x0059cbf0`).
    pub fn get_tracks_size(&self) -> usize {
        CUTSCENE_TRACKS_HEAD_SIZE
            + self.dabing.items.len() * CUTSCENE_DABING_SIZE
            + self.subtitles.items.len() * CUTSCENE_SUBTITLE_SIZE
            + self.morphs.items.len() * CUTSCENE_MORPH_SIZE
    }

    /// `C_recorder::SaveTracks` (`0x0059c9c0`).
    pub fn save_tracks(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&(self.dabing.items.len() as u32).to_le_bytes());
        out.extend_from_slice(&(self.subtitles.items.len() as u32).to_le_bytes());
        out.extend_from_slice(&(self.morphs.items.len() as u32).to_le_bytes());
        for item in &self.dabing.items {
            item.write_le(out);
        }
        for item in &self.subtitles.items {
            item.write_le(out);
        }
        for item in &self.morphs.items {
            item.write_le(out);
        }
    }

    /// `C_recorder::RecSaveFull` (`Game.exe` `0x0059ac30`, RVA `0x19ac30`).
    ///
    /// Serializes the full `.rep` cutscene recording file (`CUTSCENE_FILE_MAGIC = 0x1631`):
    /// header (`0x60`), animation names, actor directory (`0x6c` each), concatenated actor
    /// record blocks, camera/target keys, lists section (4 sizes + speed keys, overlay keys,
    /// programs, sounds), and tracks section (dubbing, subtitles, morphs).
    pub fn rec_save_full<H: RecorderHost + ?Sized>(&self, path: &str, host: &mut H) -> bool {
        let mut header = CutsceneFileHeader {
            magic: CUTSCENE_FILE_MAGIC,
            names_size: self.anim_names.get_save_size(),
            data_size: 0,
            num_actors: 0,
            unknown_10: 0,
            num_keys: self.camera.keys.len() as u32,
            num_targets: self.camera.targets.len() as u32,
            lists_size: 0,
            tracks_size: self.get_tracks_size() as u32,
            reserved: [0; 15],
        };

        let mut file_actors = Vec::with_capacity(self.recording.actors.len());
        let mut data_buf = Vec::new();
        let mut running_offset: u32 = 0;

        for entry in &self.recording.actors {
            header.num_actors += 1;
            let rec_size = entry
                .records
                .as_ref()
                .map_or(0, CutsceneRecords::get_records_size);
            let block_size = (rec_size.max(0) as u32) + (RECORDS_BLOCK_HEADER as u32);
            header.data_size = header.data_size.saturating_add(block_size);

            let frame_name = match entry.actor_id {
                Some(aid) => host
                    .get_actor_frame_name(aid)
                    .unwrap_or_else(|| "<none>".to_string()),
                None => "<none>".to_string(),
            };
            let (rec_name, record_sizes, ended, last_key_time, block_bytes) = match &entry.records {
                Some(rec) => (
                    rec.name,
                    rec.record_sizes,
                    rec.ended,
                    rec.last_key_time,
                    rec.block_slice_for_save(),
                ),
                None => (
                    entry.name,
                    [CUTSCENE_RECORD_HEADER_SIZE, 0, 0, 0],
                    0,
                    RECORDS_NO_KEY,
                    vec![0u8; RECORDS_BLOCK_HEADER],
                ),
            };
            file_actors.push(CutsceneFileActor {
                frame_name: copy_c_str(&frame_name),
                name: rec_name,
                record_sizes,
                ended,
                last_key_time,
                actor_type: entry.actor_type,
                size: block_size,
                offset: running_offset,
            });
            data_buf.extend_from_slice(&block_bytes);
            running_offset = running_offset.saturating_add(block_size);
        }

        let mut keys_buf = Vec::with_capacity(
            self.camera.keys.len() * CUTSCENE_CAMERA_KEY_SIZE
                + self.camera.targets.len() * CUTSCENE_TARGET_KEY_SIZE,
        );
        for key in &self.camera.keys {
            key.write_le(&mut keys_buf);
        }
        for target in &self.camera.targets {
            target.write_le(&mut keys_buf);
        }

        let speed_keys_size = (self.speed_keys.keys.len() * CUTSCENE_SPEED_KEY_SIZE) as u32;
        let overlay_size = (self.overlay.keys.len() * CUTSCENE_OVERLAY_KEY_SIZE) as u32;
        let programs_size = (self.programs.items.len() * CUTSCENE_PROGRAM_SIZE) as u32;
        let sounds_size = (self.sounds.items.len() * CUTSCENE_SOUND_SIZE) as u32;
        let lists_size = speed_keys_size + overlay_size + programs_size + sounds_size + 16;
        header.lists_size = lists_size;

        let mut lists_buf = Vec::with_capacity(lists_size as usize);
        lists_buf.extend_from_slice(&speed_keys_size.to_le_bytes());
        lists_buf.extend_from_slice(&overlay_size.to_le_bytes());
        lists_buf.extend_from_slice(&programs_size.to_le_bytes());
        lists_buf.extend_from_slice(&sounds_size.to_le_bytes());
        for key in &self.speed_keys.keys {
            key.write_le(&mut lists_buf);
        }
        for key in &self.overlay.keys {
            key.write_le(&mut lists_buf);
        }
        for prog in &self.programs.items {
            prog.write_le(&mut lists_buf);
        }
        for snd in &self.sounds.items {
            snd.write_le(&mut lists_buf);
        }

        let mut tracks_buf = Vec::with_capacity(self.get_tracks_size());
        self.save_tracks(&mut tracks_buf);

        let mut out = Vec::new();
        header.write_le(&mut out);
        self.anim_names.save_buffer(&mut out);
        for actor in &file_actors {
            actor.write_le(&mut out);
        }
        out.extend_from_slice(&data_buf);
        out.extend_from_slice(&keys_buf);
        out.extend_from_slice(&lists_buf);
        out.extend_from_slice(&tracks_buf);

        host.write_file(path, &out)
    }

    /// `C_recorder::GetSaveSize` (`Game.exe` `0x0059b210`, RVA `0x19b210`).
    ///
    /// Computes the exact byte size of `SaveBuffer`: 4 bytes for the actor count, plus for
    /// each recording entry whose `frame_name` is `"<NONE>"`,
    /// `records.get_records_size() + RECORDS_BLOCK_HEADER + 4 + 0x24 + 7 * 4`.
    pub fn get_save_size(&self) -> i32 {
        let mut size: i32 = 4;
        for entry in &self.recording.actors {
            if entry.frame_name_str() == "<NONE>" {
                let rec_size = entry
                    .records
                    .as_ref()
                    .map_or(0, CutsceneRecords::get_records_size);
                size += rec_size
                    + (RECORDS_BLOCK_HEADER as i32)
                    + (SAVE_BUFFER_ACTOR_HEADER_SIZE as i32);
            }
        }
        size
    }

    /// `C_recorder::SaveBuffer` (`Game.exe` `0x0059b2a0`, RVA `0x19b2a0`).
    ///
    /// Serializes every recording entry with `frame_name == "<NONE>"` into `out` in exact
    /// x86 dword-stepped layout matching `C_recorder.cpp:1309-1350`.
    pub fn save_buffer(&self, out: &mut Vec<u8>) {
        let _ = self.get_save_size();
        let count = self
            .recording
            .actors
            .iter()
            .filter(|e| e.frame_name_str() == "<NONE>")
            .count() as i32;
        out.extend_from_slice(&count.to_le_bytes());

        for entry in &self.recording.actors {
            if entry.frame_name_str() == "<NONE>" {
                let (record_sizes, ended, last_key_time, block_bytes) = match &entry.records {
                    Some(rec) => (
                        rec.record_sizes,
                        rec.ended,
                        rec.last_key_time,
                        rec.block_slice_for_save(),
                    ),
                    None => (
                        [CUTSCENE_RECORD_HEADER_SIZE, 0, 0, 0],
                        0,
                        RECORDS_NO_KEY,
                        vec![0u8; RECORDS_BLOCK_HEADER],
                    ),
                };
                let size = block_bytes.len() as u32;
                out.extend_from_slice(&size.to_le_bytes());
                out.extend_from_slice(&entry.name);
                for rs in &record_sizes {
                    out.extend_from_slice(&rs.to_le_bytes());
                }
                out.extend_from_slice(&ended.to_le_bytes());
                out.extend_from_slice(&last_key_time.to_le_bytes());
                out.extend_from_slice(&entry.actor_type.to_le_bytes());
                out.extend_from_slice(&block_bytes);
            }
        }
    }

    /// `C_recorder::LoadBuffer` (`Game.exe` `0x0059b430`, RVA `0x19b430`).
    ///
    /// Deserializes unbound (`"<NONE>"`) actor records written by `SaveBuffer` and registers
    /// each into `self.recording` with `shared = false` and `actor_id = None`.
    pub fn load_buffer<H: RecorderHost + ?Sized>(&mut self, buf: &[u8], host: &mut H) -> bool {
        let Some(count_u32) = read_u32_le(buf, 0) else {
            return false;
        };
        let count = count_u32 as usize;
        if count > MAX_DESERIALIZE_ITEMS {
            return false;
        }
        let mut offset = 4usize;
        for _ in 0..count {
            if offset + SAVE_BUFFER_ACTOR_HEADER_SIZE > buf.len() {
                return false;
            }
            let Some(size_u32) = read_u32_le(buf, offset) else {
                return false;
            };
            offset += 4;
            let mut name_buf = [0u8; RECORD_NAME_LEN];
            name_buf.copy_from_slice(&buf[offset..offset + RECORD_NAME_LEN]);
            offset += RECORD_NAME_LEN;
            let Some(rs0) = read_i32_le(buf, offset) else {
                return false;
            };
            let Some(rs1) = read_i32_le(buf, offset + 4) else {
                return false;
            };
            let Some(rs2) = read_i32_le(buf, offset + 8) else {
                return false;
            };
            let Some(rs3) = read_i32_le(buf, offset + 12) else {
                return false;
            };
            let Some(ended) = read_i32_le(buf, offset + 16) else {
                return false;
            };
            let Some(last_key_time) = read_i32_le(buf, offset + 20) else {
                return false;
            };
            let Some(actor_type) = read_i32_le(buf, offset + 24) else {
                return false;
            };
            offset += 28;
            let size = size_u32 as usize;
            if offset.saturating_add(size) > buf.len() {
                return false;
            }
            let data = buf[offset..offset + size].to_vec();
            offset += size;

            let name_str = c_str_slice(&name_buf).to_string();
            let mut rec = CutsceneRecords::new(rs1, rs2, rs3, &name_str);
            rec.record_sizes[0] = rs0;
            rec.ended = ended;
            rec.last_key_time = last_key_time;
            rec.first_block = Some(data);
            rec.last_block = Some(0);
            rec.cur = None;
            rec.next = None;
            rec.unknown_8 = None;
            rec.unknown_c = None;
            rec.unknown_10 = None;

            self.recording.add_entry(
                AddEntryParams {
                    add: true,
                    shared: false,
                    name: name_str,
                    actor_id: None,
                    records: rec,
                    actor_type,
                },
                &mut self.actors,
                &self.recorded_actors,
                host,
            );
        }
        true
    }

    /// `C_recorder::SaveFile` (`Game.exe` `0x0059b570`, RVA `0x19b570`).
    ///
    /// Saves `anim_names` followed by `SaveBuffer` payload to `path`.
    /// Note: The original VC6 binary passed `FILE*` directly to `SaveBuffer(void*)` and
    /// omitted `fclose`; this safe Rust port serializes both payloads sequentially to `path`.
    pub fn save_file<H: RecorderHost + ?Sized>(&self, path: &str, host: &mut H) -> bool {
        let mut buf = Vec::new();
        if !self.anim_names.save_file(&mut buf) {
            return false;
        }
        self.save_buffer(&mut buf);
        host.write_file(path, &buf)
    }

    /// `C_recorder::LoadFile` (`Game.exe` `0x0059b5b0`, RVA `0x19b5b0`).
    ///
    /// Loads `anim_names` followed by `LoadBuffer` payload from `path`.
    /// Note: The original VC6 binary opened the path with `"wb"` and passed `FILE*` to
    /// `LoadBuffer(void*)`; this safe Rust port reads and deserializes both payloads cleanly.
    pub fn load_file<H: RecorderHost + ?Sized>(&mut self, path: &str, host: &mut H) -> bool {
        let Some(bytes) = host.read_file(path) else {
            return false;
        };
        let mut cursor = std::io::Cursor::new(bytes.as_slice());
        if !self.anim_names.load_file(&mut cursor) {
            return false;
        }
        let pos = cursor.position() as usize;
        if pos > bytes.len() {
            return false;
        }
        self.load_buffer(&bytes[pos..], host)
    }

    /// `C_recorder::LoadTCK` (`0x0059bdf0`).
    pub fn load_tck<H: RecorderHost + ?Sized>(
        &self,
        path: &str,
        tck: &mut CutsceneTck,
        host: &H,
    ) -> bool {
        let Some(bytes) = host.read_tck_bytes(path) else {
            return false;
        };
        let Some(version) = read_i32_le(&bytes, 0) else {
            return true;
        };
        if version == TCK_VERSION {
            let mut offset = 4usize;
            let Some(start_pos) = Vec3::read_le(&bytes[offset..]) else {
                return true;
            };
            offset += 12;
            let Some(end_pos) = Vec3::read_le(&bytes[offset..]) else {
                return true;
            };
            offset += 12;
            let Some(length) = read_u32_le(&bytes, offset) else {
                return true;
            };
            offset += 4;
            let Some(key_time) = read_i32_le(&bytes, offset) else {
                return true;
            };
            offset += 4;
            let Some(num_pos) = read_i32_le(&bytes, offset) else {
                return true;
            };
            offset += 4;
            tck.start_pos = start_pos;
            tck.end_pos = end_pos;
            tck.length = length;
            tck.key_time = key_time;
            if num_pos > 0 && (num_pos as usize) <= MAX_DESERIALIZE_ITEMS {
                for _ in 0..num_pos {
                    let Some(v) = Vec3::read_le(&bytes[offset..]) else {
                        break;
                    };
                    offset += 12;
                    tck.positions.push(v);
                }
            }
            if let Some(num_dir) = read_i32_le(&bytes, offset) {
                offset += 4;
                if num_dir > 0 && (num_dir as usize) <= MAX_DESERIALIZE_ITEMS {
                    tck.has_directions = true;
                    for _ in 0..num_dir {
                        let Some(v) = Vec3::read_le(&bytes[offset..]) else {
                            break;
                        };
                        offset += 12;
                        tck.directions.push(v);
                    }
                } else {
                    tck.has_directions = false;
                }
            }
        }
        true
    }

    /// `C_recorder::CreateAnim` (`Game.exe` `0x0059bc20`, RVA `0x19bc20`).
    ///
    /// Opens `anims\<name>` as a looped animation set and optionally loads the companion `.tck`
    /// track (replacing from the first `.` onward with `.tck`).
    pub fn create_anim<H: RecorderHost + ?Sized>(
        &self,
        name: &str,
        tck: bool,
        host: &mut H,
    ) -> Option<CutsceneAnim> {
        let handle = host.create_animation_set();
        let path = format!("anims\\{name}");
        if !host.open_animation_set(handle, &path) {
            host.release_animation_set(handle);
            return None;
        }
        host.set_anim_set_options(handle, I3DANIMOP_LOOP);
        let mut anim = CutsceneAnim {
            anim_set: handle,
            tck: CutsceneTck::default(),
        };
        if tck {
            let tck_path = if let Some(dot) = path.find('.') {
                format!("{}.tck", &path[..dot])
            } else {
                path
            };
            if !self.load_tck(&tck_path, &mut anim.tck, host) {
                anim.tck.length = 0;
            }
        }
        Some(anim)
    }

    /// `C_recorder::AddAnim` (`Game.exe` `0x0059bb90`, RVA `0x19bb90`).
    ///
    /// Returns the existing ID if `name` is already in `anim_names`; otherwise creates and
    /// appends the animation to `anims`, records its index in `anim_names`, and returns it
    /// (or `-1` if creation fails).
    pub fn add_anim<H: RecorderHost + ?Sized>(
        &mut self,
        name: &str,
        tck: bool,
        host: &mut H,
    ) -> i32 {
        let existing = self.anim_names.find_id(name);
        if existing != -1 {
            return existing;
        }
        let Some(anim) = self.create_anim(name, tck, host) else {
            return -1;
        };
        self.anims.push(Some(anim));
        let id = (self.anims.len() - 1) as i32;
        self.anim_names.add_item(id, name);
        id
    }

    /// `C_recorder::GetAnim` (`Game.exe` `0x0059bdb0`, RVA `0x19bdb0`).
    pub fn get_anim(&self, name: &str) -> Option<&CutsceneAnim> {
        let index = self.anim_names.find_id(name);
        if index >= 0 && (index as usize) < self.anims.len() {
            self.anims[index as usize].as_ref()
        } else {
            None
        }
    }

    /// `C_recorder::CreateAnims` (`Game.exe` `0x0059c2f0`, RVA `0x19c2f0`).
    ///
    /// Clears `anims` and recreates an entry for each ID `0..anim_names.get_num_items()`,
    /// pushing `None` when no item has that ID or when `create_anim` fails.
    pub fn create_anims<H: RecorderHost + ?Sized>(&mut self, host: &mut H) -> bool {
        self.anims.clear();
        let count = self.anim_names.get_num_items();
        for i in 0..count {
            let name_opt = self.anim_names.get_name(i).map(str::to_string);
            match name_opt {
                Some(name) => {
                    let anim = self.create_anim(&name, true, host);
                    self.anims.push(anim);
                }
                None => {
                    self.anims.push(None);
                }
            }
        }
        true
    }

    /// `C_recorder::RecUpdateActors` (`Game.exe` `0x0059c690`, RVA `0x19c690`).
    pub fn rec_update_actors<H: RecorderHost + ?Sized>(&mut self, host: &mut H) {
        self.recording
            .update_actors(&mut self.actors, &self.recorded_actors, host);
    }

    /// `C_recorder::GetAnimFileName` / `GetAnimName` (`0x0059c5c0`).
    pub fn get_anim_file_name(&self, id: i32) -> Option<&str> {
        self.anim_names.get_name(id)
    }

    /// `C_recorder::GetAnimEndTime` (`Game.exe` `0x0059e020`, RVA `0x19e020`).
    ///
    /// For IDs `>= CUTSCENE_ANIM_ID_BASE` (`0x400`), resolves `anim_names.get_name(id - 0x400)`
    /// and probes each `anim_cache` directory in order, returning the opened set's end time
    /// (or `0` if not found).
    pub fn get_anim_end_time<H: RecorderHost + ?Sized>(&self, id: u32, host: &mut H) -> i32 {
        if id < CUTSCENE_ANIM_ID_BASE {
            return 0;
        }
        let Some(name) = self
            .get_anim_file_name((id - CUTSCENE_ANIM_ID_BASE) as i32)
            .map(str::to_string)
        else {
            return 0;
        };
        let dirs: Vec<String> = host.anim_cache_dirs().to_vec();
        let set = host.create_animation_set();
        let mut found = false;
        for dir in &dirs {
            let full = format!("{dir}{name}");
            if host.open_animation_set(set, &full) {
                found = true;
                break;
            }
        }
        let time = if found {
            host.get_anim_set_end_time(set)
        } else {
            0
        };
        host.release_animation_set(set);
        time
    }

    /// `C_recorder::SetOverlay` (`Game.exe` `0x0059e110`, RVA `0x19e110`).
    pub fn set_overlay<H: RecorderHost + ?Sized>(
        &self,
        fade: f32,
        color: u32,
        name: Option<&str>,
        opaque: bool,
        host: &mut H,
    ) {
        host.set_overlay_texture(name, opaque, true);
        host.set_overlay_fade(fade, color);
    }

    /// `C_recorder::TickDabing` (`Game.exe` `0x0059e170`, RVA `0x19e170`).
    pub fn tick_dabing<H: RecorderHost + ?Sized>(&self, time: u32, host: &mut H) {
        host.dabing_tick(time);
    }

    /// `C_recorder::OpenShow` (`Game.exe` `0x0059e180`, RVA `0x19e180`).
    ///
    /// Releases any active show, optionally opens `name` with flags `0`, calls `play()` then
    /// immediately `pause()`, and resets `cutscene_show_start = 0`.
    pub fn open_show<S: ShowHost + ?Sized>(&mut self, name: Option<&str>, show: &mut S) {
        if self.show_open {
            show.release();
        }
        self.show_open = false;
        if let Some(media_name) = name {
            show.open(media_name, 0);
            show.play();
            show.pause();
            self.show_open = true;
        }
        self.cutscene_show_start = 0;
    }

    /// `C_recorder::SetShowStart` (`0x0059e1e0`).
    pub fn set_show_start(&mut self, start: i32) {
        self.cutscene_show_start = start;
    }

    /// `C_recorder::TickShow` (`Game.exe` `0x0059e1f0`, RVA `0x19e1f0`).
    ///
    /// Synchronizes an open `IShow` with `time - cutscene_show_start`:
    /// - Stops if `time <= cutscene_show_start`.
    /// - In states `1..=3` (`CUTSCENE_PLAY`, `CUTSCENE_RECORD`, `CUTSCENE_STATE_3`),
    ///   seeks to `t * 1000` when drift `|(pos / 1000) - t| > 300`, and resumes playback
    ///   whenever `get_event() != 0`.
    /// - Pauses in all other states (`CUTSCENE_IDLE`, `CUTSCENE_STOPPED`, etc.).
    pub fn tick_show<S: ShowHost + ?Sized>(&self, time: i32, show: &mut S) {
        if !self.show_open {
            return;
        }
        let t = if time > self.cutscene_show_start {
            time - self.cutscene_show_start
        } else {
            -1
        };
        if t == -1 {
            show.stop();
        } else if (CUTSCENE_PLAY..=CUTSCENE_STATE_3).contains(&self.state) {
            let pos = show.get_current_pos();
            if ((pos / 1000) as i32 - t).abs() > 300 {
                show.set_current_pos((t as u32).wrapping_mul(1000));
            }
            if show.get_event() != 0 {
                show.play();
            }
        } else {
            show.pause();
        }
    }
}

impl Default for CutsceneRecorder {
    fn default() -> Self {
        Self::new()
    }
}

// ============================================================================
// Section 6: C_seagull (`game/mission/C_recorder.cpp`, 4 missing fns)
// ============================================================================

/// Minimal pathweb node required by `C_seagull::GameInit`.
#[derive(Debug, Clone, PartialEq)]
pub struct WebNode {
    pub pos: Vec3,
    pub flags: u16,
    pub conns: Vec<usize>,
}

/// Minimal pathweb graph for `C_seagull::GameInit`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WebPath {
    pub nodes: Vec<WebNode>,
}

impl WebPath {
    /// Finds the nearest node matching `flag_mask` (`C_web_path::GetNearNode`).
    pub fn get_near_node(&self, pos: Vec3, max_dist: f32, flag_mask: u16) -> Option<usize> {
        let mut best_idx = None;
        let mut best_dist_sq = if max_dist < 0.0 {
            f32::MAX
        } else {
            max_dist * max_dist
        };
        for (idx, node) in self.nodes.iter().enumerate() {
            if flag_mask != 0 && (node.flags & flag_mask) == 0 {
                continue;
            }
            let d2 = (node.pos - pos).magnitude_sq();
            if d2 < best_dist_sq {
                best_dist_sq = d2;
                best_idx = Some(idx);
            }
        }
        best_idx
    }
}

/// Dynamic collision box owned by `C_seagull` (`tDynamicCollObject`, 0x48 bytes).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SeagullDynamicColl {
    pub coll_type: u32,
    pub flags: u32,
    pub bsphere: BSphere,
    pub bbox: BBox,
    pub owner_id: ActorId,
}

/// One seagull in the flock (`S_seagull`, 0x5c bytes).
#[derive(Debug, Clone, PartialEq)]
pub struct Seagull {
    pub model_id: ModelId,
    pub state: i32,
    pub dir: Vec3,
    pub target: Vec3,
    pub turn_time: f32,
    pub next_dir: Vec3,
    pub unknown_30: Vec3,
    pub unknown_48: Vec3,
    pub unknown_58: i32,
}

/// Parameters for `C_seagull::Collision` (`C_recorder.cpp:2735`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SeagullCollisionInfo {
    pub other_actor: Option<ActorId>,
    pub v1: Vec3,
    pub v2: Vec3,
    pub v3: Vec3,
    pub force: f32,
}

/// Parameters for `C_game::NewExplosion` triggered when a falling seagull hits the ground.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExplosionParams {
    pub owner_id: ActorId,
    pub pos: Vec3,
    pub radius: f32,
    pub power: f32,
    pub big: bool,
    pub damage_owner: bool,
    pub shake: bool,
    pub sound: i32,
}

/// Engine/scene/collision host interface for `C_seagull`.
pub trait SeagullHost {
    fn actor_game_init(&mut self, actor_id: ActorId);
    fn actor_game_done(&mut self, actor_id: ActorId);
    fn get_frame_world_pos(&self, actor_id: ActorId) -> Vec3;
    fn web_path(&self) -> &WebPath;
    fn create_model(&mut self) -> ModelId;
    fn set_model_pos(&mut self, model_id: ModelId, pos: Vec3);
    fn get_model_pos(&self, model_id: ModelId) -> Vec3;
    fn set_model_dir(&mut self, model_id: ModelId, dir: Vec3, roll: f32);
    fn get_model_dir(&self, model_id: ModelId) -> Vec3;
    fn link_model_to_primary_sector(&mut self, model_id: ModelId);
    fn update_model(&mut self, model_id: ModelId);
    fn set_frame_sector(&mut self, model_id: ModelId);
    fn open_model(&mut self, model_id: ModelId, path: &str);
    fn release_model(&mut self, model_id: ModelId);
    fn test_line_v(&self, pos: Vec3, step: Vec3, flags: u32, flags2: u32) -> Option<Vec3>;
    fn new_explosion(&mut self, params: ExplosionParams);
}

/// Seagull flock actor (`C_seagull`, `0x244` bytes).
#[derive(Debug, Clone, PartialEq)]
pub struct SeagullFlock {
    pub actor_id: ActorId,
    pub actor_type: i32,
    pub not_saved: bool,
    pub coll: SeagullDynamicColl,
    pub matrix: Mat4,
    pub bbox: BBox,
    pub gulls: Vec<Seagull>,
    pub planes: [Plane; SEAGULL_MAX_PLANES],
    pub num_planes: usize,
}

impl SeagullFlock {
    /// `C_seagull::C_seagull` (`0x0059e7e0`).
    pub fn new(actor_id: ActorId) -> Self {
        Self {
            actor_id,
            actor_type: ACTOR_SEAGULL,
            not_saved: false,
            coll: SeagullDynamicColl::default(),
            matrix: Mat4::IDENTITY,
            bbox: BBox::default(),
            gulls: Vec::new(),
            planes: [Plane::default(); SEAGULL_MAX_PLANES],
            num_planes: 0,
        }
    }

    /// `C_seagull::GameInit` (`Game.exe` `0x0059e890`, RVA `0x19e890`).
    ///
    /// Builds the bounding box and vertical wall planes from the 2-connected ring of pathweb
    /// nodes starting at the `WEBF_STOP` node nearest the actor's frame, replaces `planes[0]`
    /// and `planes[1]` with the floor and ceiling planes, fills `coll`, and spawns 5 flying
    /// seagulls (`racek.i3d`).
    pub fn game_init<H: SeagullHost + ?Sized>(&mut self, host: &mut H, rng: &mut Vc6Rng) {
        host.actor_game_init(self.actor_id);
        self.bbox.min = Vec3::new(f32::MAX, f32::MAX, f32::MAX);
        self.bbox.max = Vec3::new(-f32::MAX, -f32::MAX, -f32::MAX);
        self.not_saved = true;
        self.num_planes = 0;

        let world_pos = host.get_frame_world_pos(self.actor_id);
        if let Some(first) = host.web_path().get_near_node(world_pos, -1.0, WEBF_STOP) {
            let nodes = &host.web_path().nodes;
            let mut cur = first;
            let mut next_opt: Option<usize> = None;
            let mut prev = if !nodes[first].conns.is_empty() {
                nodes[first].conns[0]
            } else {
                first
            };
            while self.num_planes < SEAGULL_MAX_PLANES {
                if next_opt == Some(first) {
                    break;
                }
                if cur >= nodes.len() || nodes[cur].conns.len() != 2 {
                    break;
                }
                let next = if nodes[cur].conns[0] == prev {
                    nodes[cur].conns[1]
                } else {
                    nodes[cur].conns[0]
                };
                if next >= nodes.len() {
                    break;
                }
                let p1 = nodes[cur].pos;
                let p2 = nodes[next].pos;
                let pl = Plane::compute_plane_xzy(p1, p2, Vec3::new(p2.x, p2.y + 1.0, p2.z));
                self.planes[self.num_planes] = pl;
                self.num_planes += 1;

                self.bbox.min.x = self.bbox.min.x.min(p1.x).min(p2.x);
                self.bbox.max.x = self.bbox.max.x.max(p1.x).max(p2.x);
                self.bbox.min.y = self.bbox.min.y.min(p1.y).min(p2.y);
                self.bbox.max.y = self.bbox.max.y.max(p1.y).max(p2.y);
                self.bbox.min.z = self.bbox.min.z.min(p1.z).min(p2.z);
                self.bbox.max.z = self.bbox.max.z.max(p1.z).max(p2.z);

                prev = cur;
                cur = next;
                next_opt = Some(next);
            }
        }

        let up = Vec3::new(0.0, 1.0, 0.0);
        let down = Vec3::new(0.0, -1.0, 0.0);
        self.planes[0] = Plane::new(up, -up.dot(self.bbox.min));
        self.planes[1] = Plane::new(down, -down.dot(self.bbox.max));

        self.matrix = Mat4::IDENTITY;
        self.coll = SeagullDynamicColl {
            coll_type: DYNCOLL_OBB,
            flags: DYNCOLLF_UPPER | DYNCOLLF_UNKNOWN_4 | DYNCOLLF_SEAGULL,
            bsphere: BSphere {
                pos: (self.bbox.min + self.bbox.max) * 0.5,
                radius: (self.bbox.max - self.bbox.min).magnitude() * 0.5,
            },
            bbox: self.bbox,
            owner_id: self.actor_id,
        };

        let inv_rand_max = 1.0f32 / (VC6_RAND_MAX as f32);
        for i in 0..SEAGULL_FLOCK_COUNT {
            let model_id = host.create_model();
            host.set_model_pos(model_id, Vec3::new(0.0, 0.0, i as f32));
            host.set_model_dir(model_id, Vec3::new((5 - i) as f32, 0.0, 0.0), 0.0);
            host.link_model_to_primary_sector(model_id);
            host.update_model(model_id);
            host.set_frame_sector(model_id);
            host.open_model(model_id, SEAGULL_MODEL_NAME);

            let pos = Vec3::new(
                (rng.next_rand() as f32 * inv_rand_max) * (self.bbox.max.x - self.bbox.min.x)
                    + self.bbox.min.x,
                (rng.next_rand() as f32 * inv_rand_max) * (self.bbox.max.y - self.bbox.min.y)
                    + self.bbox.min.y,
                (rng.next_rand() as f32 * inv_rand_max) * (self.bbox.max.z - self.bbox.min.z)
                    + self.bbox.min.z,
            );
            // VC6 x86 evaluates S_vector(x, 0.0f, z) arguments right-to-left (Z before X).
            let dir_z = ((rng.next_rand() % 100) - 100) as f32 * 0.01;
            let dir_x = ((rng.next_rand() % 100) - 100) as f32 * 0.01;
            let mut dir = Vec3::new(dir_x, 0.0, dir_z);
            dir.normalize();

            let next_z = ((rng.next_rand() % 100) - 100) as f32 * 0.01;
            let next_x = ((rng.next_rand() % 100) - 100) as f32 * 0.01;
            let mut next_dir = Vec3::new(next_x, 0.0, next_z);
            next_dir.normalize();

            host.set_model_pos(model_id, Vec3::new(pos.x, pos.y + 1.0, pos.z));
            host.update_model(model_id);

            self.gulls.push(Seagull {
                model_id,
                state: SEAGULL_FLYING,
                dir,
                target: pos,
                turn_time: 1.0,
                next_dir,
                unknown_30: Vec3::new(1.0, 0.0, 0.0),
                unknown_48: Vec3::new(0.0, 0.0, 1.0),
                unknown_58: 50 + (i as i32) * 100,
            });
        }
    }

    /// `C_seagull::GameDone` (`Game.exe` `0x0059f6a0`, RVA `0x19f6a0`).
    ///
    /// Releases every gull's model, empties `gulls`, and notifies `C_actor::GameDone`.
    pub fn game_done<H: SeagullHost + ?Sized>(&mut self, host: &mut H) {
        host.actor_game_done(self.actor_id);
        for gull in &self.gulls {
            host.release_model(gull.model_id);
        }
        self.gulls.clear();
    }

    /// `C_seagull::Collision` (`Game.exe` `0x0059f710`, RVA `0x19f710`).
    ///
    /// Releases all seagull models, empties `gulls`, and returns `false`.
    pub fn collision<H: SeagullHost + ?Sized>(
        &mut self,
        _info: &SeagullCollisionInfo,
        host: &mut H,
    ) -> bool {
        for gull in &self.gulls {
            host.release_model(gull.model_id);
        }
        self.gulls.clear();
        false
    }

    /// `C_seagull::AI` (`Game.exe` `0x0059f920`, RVA `0x19f920`).
    ///
    /// Steps each seagull in the flock by `time` ms:
    /// - `SEAGULL_RESPAWN`: rejection-samples a point inside `bbox` and all `num_planes` planes,
    ///   resets direction and `turn_time = 1.0`, places the model 1 unit above `pos`, and sets
    ///   `SEAGULL_FLYING`.
    /// - `SEAGULL_FLYING`: advances the model along its current direction, turns toward `target`,
    ///   advances `target` (clamping `target.y = 15.0` before a turn), and on turn expiry swaps
    ///   to `next_dir` and picks the nearest forward wall in `planes[2..6]`, clamping
    ///   `turn_time` to `[0.0, 100.0]`.
    /// - `SEAGULL_FALLING`: applies `-10.0 * t` gravity to `dir.y`, ray-tests the step against
    ///   level collision (`COLF_ALL`), and on impact snaps the model to `hit_pos`, spawns a
    ///   radius-5 explosion (`SOUND_EXPLOSION`), and transitions to `SEAGULL_RESPAWN`.
    pub fn ai<H: SeagullHost + ?Sized>(&mut self, time: u32, host: &mut H, rng: &mut Vc6Rng) {
        let t = (time as f32) * 0.001;
        let rand_max_f = VC6_RAND_MAX as f32;
        let plane_count = self.num_planes.min(SEAGULL_MAX_PLANES);

        for gull in &mut self.gulls {
            match gull.state {
                SEAGULL_RESPAWN => {
                    gull.unknown_30 = Vec3::new(1.0, 0.0, 0.0);
                    gull.unknown_48 = Vec3::new(0.0, 0.0, 1.0);
                    let mut pos = (self.bbox.min + self.bbox.max) * 0.5;
                    for _ in 0..MAX_RESPAWN_ATTEMPTS {
                        let candidate = Vec3::new(
                            (rng.next_rand() as f32 / rand_max_f)
                                * (self.bbox.max.x - self.bbox.min.x)
                                + self.bbox.min.x,
                            (rng.next_rand() as f32 / rand_max_f)
                                * (self.bbox.max.y - self.bbox.min.y)
                                + self.bbox.min.y,
                            (rng.next_rand() as f32 / rand_max_f)
                                * (self.bbox.max.z - self.bbox.min.z)
                                + self.bbox.min.z,
                        );
                        let mut ok = true;
                        for plane in &self.planes[..plane_count] {
                            if candidate.dot(plane.normal) + plane.d < 0.0 {
                                ok = false;
                                break;
                            }
                        }
                        if ok {
                            pos = candidate;
                            break;
                        }
                    }
                    gull.target = pos;
                    let dir_z = ((rng.next_rand() % 100) - 100) as f32 * 0.01;
                    let dir_x = ((rng.next_rand() % 100) - 100) as f32 * 0.01;
                    gull.dir = Vec3::new(dir_x, 0.0, dir_z);
                    gull.dir.normalize();
                    gull.turn_time = 1.0;
                    let next_z = ((rng.next_rand() % 100) - 100) as f32 * 0.01;
                    let next_x = ((rng.next_rand() % 100) - 100) as f32 * 0.01;
                    gull.next_dir = Vec3::new(next_x, 0.0, next_z);
                    gull.next_dir.normalize();
                    host.set_model_pos(gull.model_id, Vec3::new(pos.x, pos.y + 1.0, pos.z));
                    host.update_model(gull.model_id);
                    gull.state = SEAGULL_FLYING;
                }
                SEAGULL_FLYING => {
                    let cur_pos = host.get_model_pos(gull.model_id);
                    let to = gull.target - cur_pos;
                    let cur_dir = host.get_model_dir(gull.model_id);
                    host.set_model_pos(gull.model_id, cur_pos + cur_dir * t);
                    host.set_model_dir(gull.model_id, to, 0.0);
                    host.update_model(gull.model_id);

                    if t < gull.turn_time {
                        gull.target += gull.dir * t;
                        gull.target.y = 15.0;
                        gull.turn_time -= t;
                    } else {
                        gull.target += gull.dir * gull.turn_time;
                        let mut best = 1000.0f32;
                        gull.dir = gull.next_dir;
                        gull.target += gull.dir * (t - gull.turn_time);

                        for plane in &self.planes[2..6] {
                            let dot = plane.normal.dot(gull.dir);
                            if dot > MRG_ZERO {
                                let dist = (gull.target.dot(plane.normal) + plane.d) / dot;
                                if dist < best {
                                    best = dist;
                                    gull.next_dir = plane.normal * -2.0;
                                    let drift_z = ((rng.next_rand() % 100) - 100) as f32 * 0.001;
                                    let drift_y = ((rng.next_rand() % 100) - 100) as f32 * 0.001;
                                    let drift_x = ((rng.next_rand() % 100) - 100) as f32 * 0.001;
                                    gull.next_dir += Vec3::new(drift_x, drift_y, drift_z);
                                    gull.next_dir.normalize();
                                }
                            }
                        }
                        gull.turn_time = best.clamp(0.0, 100.0);
                    }
                }
                SEAGULL_FALLING => {
                    gull.dir.y -= t * 10.0;
                    let pos = host.get_model_pos(gull.model_id);
                    let step = gull.dir * t;
                    if let Some(hit_pos) = host.test_line_v(pos, step, COLF_ALL, 0) {
                        host.set_model_pos(gull.model_id, hit_pos);
                        host.update_model(gull.model_id);
                        host.new_explosion(ExplosionParams {
                            owner_id: self.actor_id,
                            pos: hit_pos,
                            radius: 5.0,
                            power: 5.0,
                            big: false,
                            damage_owner: true,
                            shake: true,
                            sound: SOUND_EXPLOSION,
                        });
                        gull.state = SEAGULL_RESPAWN;
                    } else {
                        host.set_model_pos(gull.model_id, pos + step);
                        host.update_model(gull.model_id);
                    }
                }
                _ => {}
            }
        }
    }
}

// ============================================================================
// Unit Tests — Covering All 33 Ported VC6 Functions
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::io::Cursor;

    #[derive(Debug, Clone)]
    struct MockActor {
        actor_type: i32,
        frame_name: String,
        flags: u32,
        cutscene_play: bool,
        cutscene_record: bool,
        records: Option<CutsceneRecords>,
        can_place_at_time: bool,
        placed_times: Vec<i32>,
        played_records: Vec<i32>,
        played_steps: Vec<u32>,
    }

    impl MockActor {
        fn new(actor_type: i32, frame_name: &str) -> Self {
            Self {
                actor_type,
                frame_name: frame_name.to_string(),
                flags: 0,
                cutscene_play: false,
                cutscene_record: false,
                records: None,
                can_place_at_time: true,
                placed_times: Vec::new(),
                played_records: Vec::new(),
                played_steps: Vec::new(),
            }
        }
    }

    #[derive(Debug, Default)]
    struct MockAnimSet {
        opened_path: Option<String>,
        options: u32,
        end_time: i32,
        released: bool,
    }

    #[derive(Debug, Default)]
    struct MockRecorderHost {
        actors: HashMap<ActorId, MockActor>,
        next_anim_handle: AnimSetHandle,
        anim_sets: HashMap<AnimSetHandle, MockAnimSet>,
        valid_anims: HashMap<String, i32>,
        anim_cache_dirs: Vec<String>,
        tck_files: HashMap<String, Vec<u8>>,
        overlay_texture_calls: Vec<(Option<String>, bool, bool)>,
        overlay_fade_calls: Vec<(f32, u32)>,
        dabing_ticks: Vec<u32>,
        files: HashMap<String, Vec<u8>>,
        fail_writes: bool,
    }

    impl MockRecorderHost {
        fn insert_actor(&mut self, id: ActorId, actor: MockActor) {
            self.actors.insert(id, actor);
        }
    }

    impl RecorderHost for MockRecorderHost {
        fn get_actor_type(&self, actor_id: ActorId) -> i32 {
            self.actors.get(&actor_id).map_or(0, |a| a.actor_type)
        }

        fn get_actor_frame_name(&self, actor_id: ActorId) -> Option<String> {
            self.actors.get(&actor_id).map(|a| a.frame_name.clone())
        }

        fn get_actor_flags(&self, actor_id: ActorId) -> u32 {
            self.actors.get(&actor_id).map_or(0, |a| a.flags)
        }

        fn set_actor_flags(&mut self, actor_id: ActorId, flags: u32) {
            if let Some(a) = self.actors.get_mut(&actor_id) {
                a.flags = flags;
            }
        }

        fn set_cutscene_play(&mut self, actor_id: ActorId, on: bool) {
            if let Some(a) = self.actors.get_mut(&actor_id) {
                a.cutscene_play = on;
            }
        }

        fn set_cutscene_record(&mut self, actor_id: ActorId, on: bool) {
            if let Some(a) = self.actors.get_mut(&actor_id) {
                a.cutscene_record = on;
            }
        }

        fn get_actor_records(&self, actor_id: ActorId) -> Option<CutsceneRecords> {
            self.actors
                .get(&actor_id)
                .and_then(|a| a.records.clone())
        }

        fn set_actor_records(&mut self, actor_id: ActorId, records: Option<CutsceneRecords>) {
            if let Some(a) = self.actors.get_mut(&actor_id) {
                a.records = records;
            }
        }

        fn clear_actor_first_block(&mut self, actor_id: ActorId) {
            if let Some(a) = self.actors.get_mut(&actor_id) {
                if let Some(rec) = a.records.as_mut() {
                    rec.first_block = None;
                }
            }
        }

        fn place_at_time(&mut self, actor_id: ActorId, time: i32) -> bool {
            if let Some(a) = self.actors.get_mut(&actor_id) {
                a.placed_times.push(time);
                a.can_place_at_time
            } else {
                true
            }
        }

        fn play_record(&mut self, actor_id: ActorId, time: i32) {
            if let Some(a) = self.actors.get_mut(&actor_id) {
                a.played_records.push(time);
            }
        }

        fn play_step(&mut self, actor_id: ActorId, time: u32) {
            if let Some(a) = self.actors.get_mut(&actor_id) {
                a.played_steps.push(time);
            }
        }

        fn create_animation_set(&mut self) -> AnimSetHandle {
            self.next_anim_handle += 1;
            let h = self.next_anim_handle;
            self.anim_sets.insert(h, MockAnimSet::default());
            h
        }

        fn open_animation_set(&mut self, handle: AnimSetHandle, path: &str) -> bool {
            if let Some(&end_time) = self.valid_anims.get(path) {
                if let Some(set) = self.anim_sets.get_mut(&handle) {
                    set.opened_path = Some(path.to_string());
                    set.end_time = end_time;
                }
                true
            } else {
                false
            }
        }

        fn set_anim_set_options(&mut self, handle: AnimSetHandle, options: u32) {
            if let Some(set) = self.anim_sets.get_mut(&handle) {
                set.options = options;
            }
        }

        fn get_anim_set_end_time(&self, handle: AnimSetHandle) -> i32 {
            self.anim_sets.get(&handle).map_or(0, |s| s.end_time)
        }

        fn release_animation_set(&mut self, handle: AnimSetHandle) {
            if let Some(set) = self.anim_sets.get_mut(&handle) {
                set.released = true;
            }
        }

        fn anim_cache_dirs(&self) -> &[String] {
            &self.anim_cache_dirs
        }

        fn read_tck_bytes(&self, path: &str) -> Option<Vec<u8>> {
            self.tck_files.get(path).cloned()
        }

        fn set_overlay_texture(&mut self, name: Option<&str>, opaque: bool, reload: bool) {
            self.overlay_texture_calls
                .push((name.map(str::to_string), opaque, reload));
        }

        fn set_overlay_fade(&mut self, fade: f32, color: u32) {
            self.overlay_fade_calls.push((fade, color));
        }

        fn dabing_tick(&mut self, time: u32) {
            self.dabing_ticks.push(time);
        }

        fn write_file(&mut self, path: &str, data: &[u8]) -> bool {
            if self.fail_writes {
                return false;
            }
            self.files.insert(path.to_string(), data.to_vec());
            true
        }

        fn read_file(&self, path: &str) -> Option<Vec<u8>> {
            self.files.get(path).cloned()
        }
    }

    #[derive(Debug, Default)]
    struct MockShow {
        events: Vec<String>,
        current_pos: u32,
        pending_event: u32,
    }

    impl ShowHost for MockShow {
        fn open(&mut self, name: &str, open_flags: u32) -> bool {
            self.events.push(format!("open:{name}:{open_flags}"));
            true
        }

        fn play(&mut self) {
            self.events.push("play".to_string());
        }

        fn pause(&mut self) {
            self.events.push("pause".to_string());
        }

        fn stop(&mut self) {
            self.events.push("stop".to_string());
        }

        fn get_current_pos(&self) -> u32 {
            self.current_pos
        }

        fn set_current_pos(&mut self, pos: u32) {
            self.current_pos = pos;
            self.events.push(format!("seek:{pos}"));
        }

        fn get_event(&mut self) -> u32 {
            let ev = self.pending_event;
            self.pending_event = 0;
            ev
        }

        fn release(&mut self) {
            self.events.push("release".to_string());
        }
    }

    #[derive(Debug, Default)]
    struct MockModel {
        pos: Vec3,
        dir: Vec3,
        linked_primary: bool,
        sector_updates: usize,
        updates: usize,
        opened_model: Option<String>,
        released: bool,
    }

    #[derive(Debug, Default)]
    struct MockSeagullHost {
        frame_pos: Vec3,
        web_path: WebPath,
        next_model_id: ModelId,
        models: HashMap<ModelId, MockModel>,
        game_init_calls: Vec<ActorId>,
        game_done_calls: Vec<ActorId>,
        ground_y: Option<f32>,
        explosions: Vec<ExplosionParams>,
    }

    impl SeagullHost for MockSeagullHost {
        fn actor_game_init(&mut self, actor_id: ActorId) {
            self.game_init_calls.push(actor_id);
        }

        fn actor_game_done(&mut self, actor_id: ActorId) {
            self.game_done_calls.push(actor_id);
        }

        fn get_frame_world_pos(&self, _actor_id: ActorId) -> Vec3 {
            self.frame_pos
        }

        fn web_path(&self) -> &WebPath {
            &self.web_path
        }

        fn create_model(&mut self) -> ModelId {
            self.next_model_id += 1;
            let id = self.next_model_id;
            self.models.insert(id, MockModel::default());
            id
        }

        fn set_model_pos(&mut self, model_id: ModelId, pos: Vec3) {
            if let Some(m) = self.models.get_mut(&model_id) {
                m.pos = pos;
            }
        }

        fn get_model_pos(&self, model_id: ModelId) -> Vec3 {
            self.models.get(&model_id).map_or(Vec3::ZERO, |m| m.pos)
        }

        fn set_model_dir(&mut self, model_id: ModelId, dir: Vec3, _roll: f32) {
            if let Some(m) = self.models.get_mut(&model_id) {
                m.dir = dir;
            }
        }

        fn get_model_dir(&self, model_id: ModelId) -> Vec3 {
            self.models.get(&model_id).map_or(Vec3::ZERO, |m| m.dir)
        }

        fn link_model_to_primary_sector(&mut self, model_id: ModelId) {
            if let Some(m) = self.models.get_mut(&model_id) {
                m.linked_primary = true;
            }
        }

        fn update_model(&mut self, model_id: ModelId) {
            if let Some(m) = self.models.get_mut(&model_id) {
                m.updates += 1;
            }
        }

        fn set_frame_sector(&mut self, model_id: ModelId) {
            if let Some(m) = self.models.get_mut(&model_id) {
                m.sector_updates += 1;
            }
        }

        fn open_model(&mut self, model_id: ModelId, path: &str) {
            if let Some(m) = self.models.get_mut(&model_id) {
                m.opened_model = Some(path.to_string());
            }
        }

        fn release_model(&mut self, model_id: ModelId) {
            if let Some(m) = self.models.get_mut(&model_id) {
                m.released = true;
            }
        }

        fn test_line_v(&self, pos: Vec3, step: Vec3, flags: u32, flags2: u32) -> Option<Vec3> {
            assert_eq!(flags, COLF_ALL);
            assert_eq!(flags2, 0);
            let gy = self.ground_y?;
            let end = pos + step;
            if pos.y >= gy && end.y <= gy && (pos.y - end.y).abs() > MRG_ZERO {
                let frac = (pos.y - gy) / (pos.y - end.y);
                Some(Vec3::new(pos.x + step.x * frac, gy, pos.z + step.z * frac))
            } else {
                None
            }
        }

        fn new_explosion(&mut self, params: ExplosionParams) {
            self.explosions.push(params);
        }
    }

    fn build_record_block(records: &[(i32, i32, &[u8])]) -> Vec<u8> {
        let mut buf = vec![0u8; RECORDS_BLOCK_HEADER];
        for &(time, rec_type, payload) in records {
            buf.extend_from_slice(&time.to_le_bytes());
            buf.extend_from_slice(&rec_type.to_le_bytes());
            buf.extend_from_slice(payload);
        }
        buf
    }

    fn build_tck_bytes(version: i32, tck: &CutsceneTck) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&version.to_le_bytes());
        tck.start_pos.write_le(&mut out);
        tck.end_pos.write_le(&mut out);
        out.extend_from_slice(&tck.length.to_le_bytes());
        out.extend_from_slice(&tck.key_time.to_le_bytes());
        out.extend_from_slice(&(tck.positions.len() as i32).to_le_bytes());
        for p in &tck.positions {
            p.write_le(&mut out);
        }
        out.extend_from_slice(&(tck.directions.len() as i32).to_le_bytes());
        for d in &tck.directions {
            d.write_le(&mut out);
        }
        out
    }

    fn make_hex_ring_webpath() -> WebPath {
        // 6-node convex ring in XZ at y=0..20 so planes[2..6] hold 4 walls after floor/ceiling overwrite.
        let coords = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(20.0, 0.0, 0.0),
            Vec3::new(30.0, 10.0, 15.0),
            Vec3::new(20.0, 20.0, 30.0),
            Vec3::new(0.0, 20.0, 30.0),
            Vec3::new(-10.0, 10.0, 15.0),
        ];
        let mut nodes = Vec::new();
        for (i, &pos) in coords.iter().enumerate() {
            let prev = (i + coords.len() - 1) % coords.len();
            let next = (i + 1) % coords.len();
            nodes.push(WebNode {
                pos,
                flags: if i == 0 { WEBF_STOP } else { 0 },
                conns: vec![prev, next],
            });
        }
        WebPath { nodes }
    }

    // 1 & 2. C_recorder::CreateRecords & C_recorder::ResetRecords
    #[test]
    fn test_create_records_and_reset_records() {
        let mut rec = CutsceneRecorder::new();

        let r_act = rec.create_records(0x5c, 0x20, 0x10, ACTOR_ACTOR);
        assert_eq!(r_act.name_str(), "act0");
        assert_eq!(r_act.record_sizes, [8, 0x5c, 0x20, 0x10]);
        assert_eq!(r_act.last_key_time, RECORDS_NO_KEY);
        assert!(r_act.first_block.is_none());

        let r_box = rec.create_records(12, 16, 20, ACTOR_DYN_OBJECT);
        assert_eq!(r_box.name_str(), "box0");

        let r_car = rec.create_records(12, 16, 20, ACTOR_CAR);
        assert_eq!(r_car.name_str(), "car0");

        let r_hum0 = rec.create_records(12, 16, 20, ACTOR_PLAYER);
        let r_hum1 = rec.create_records(12, 16, 20, ACTOR_HUMAN);
        let r_hum2 = rec.create_records(12, 16, 20, ACTOR_ENTITY);
        assert_eq!(r_hum0.name_str(), "hum0");
        assert_eq!(r_hum1.name_str(), "hum1");
        assert_eq!(r_hum2.name_str(), "hum2");

        let r_drp = rec.create_records(12, 16, 20, ACTOR_DROP_OUT);
        assert_eq!(r_drp.name_str(), "drp0");

        let mut r_unk = rec.create_records(12, 16, 20, ACTOR_DOOR);
        assert_eq!(r_unk.name_str(), "unk0");

        // Populate fields and verify ResetRecords clears cursors/blocks/last_key_time but keeps name & sizes.
        r_unk.cur = Some(8);
        r_unk.next = Some(20);
        r_unk.unknown_8 = Some(8);
        r_unk.unknown_c = Some(12);
        r_unk.unknown_10 = Some(16);
        r_unk.last_key_time = 1500;
        r_unk.first_block = Some(vec![0u8; 32]);
        r_unk.last_block = Some(0);
        rec.reset_records(None);
        rec.reset_records(Some(&mut r_unk));

        assert_eq!(r_unk.cur, None);
        assert_eq!(r_unk.next, None);
        assert_eq!(r_unk.unknown_8, None);
        assert_eq!(r_unk.unknown_c, None);
        assert_eq!(r_unk.unknown_10, None);
        assert_eq!(r_unk.last_key_time, RECORDS_NO_KEY);
        assert_eq!(r_unk.first_block, None);
        assert_eq!(r_unk.last_block, None);
        assert_eq!(r_unk.name_str(), "unk0");
        assert_eq!(r_unk.record_sizes, [8, 12, 16, 20]);
    }

    // 3. C_recorder::SetTime
    #[test]
    fn test_set_time_speed_keys_subtitles_and_replay_fallback() {
        let mut rec = CutsceneRecorder::new();
        let mut host = MockRecorderHost::default();

        rec.speed_keys.keys = vec![
            CutsceneSpeedKey {
                time: 0,
                scaled_time: 0,
                speed: 1.0,
            },
            CutsceneSpeedKey {
                time: 1000,
                scaled_time: 1000,
                speed: 0.5,
            },
            CutsceneSpeedKey {
                time: 3000,
                scaled_time: 2000,
                speed: 2.0,
            },
        ];
        rec.subtitles.items = vec![
            CutsceneSubtitle {
                time: 500,
                duration: 400,
                text_id: 10,
            },
            CutsceneSubtitle {
                time: 1500,
                duration: 400,
                text_id: 11,
            },
            CutsceneSubtitle {
                time: 2500,
                duration: 400,
                text_id: 12,
            },
        ];

        // Actor 1 places directly; Actor 2 returns false from PlaceAtTime and triggers ReplayActor.
        let a1 = MockActor::new(ACTOR_ACTOR, "tommy");
        let mut a2 = MockActor::new(ACTOR_HUMAN, "paulie");
        a2.can_place_at_time = false;
        let mut a2_rec = rec.create_records(12, 12, 12, ACTOR_HUMAN);
        a2_rec.first_block = Some(build_record_block(&[
            (0, 1, &[1, 2, 3, 4]),
            (1200, 2, &[5, 6, 7, 8]),
        ]));
        a2_rec.last_key_time = 1200;
        a2.records = Some(a2_rec);
        host.insert_actor(1, a1);
        host.insert_actor(2, a2);
        rec.actors.push(1);
        rec.recorded_actors.push(2);
        rec.state = CUTSCENE_IDLE;

        // With speed_keys_on = true, t = 2000 falls in key 1: (2000 - 1000) * 0.5 + 1000 = 1500.
        rec.set_time(2000, &mut host);
        assert_eq!(rec.cur_time, 2000);
        assert_eq!(rec.speed_keys.cur_key, 1);
        assert_eq!(rec.scaled_time, 1500);
        assert!((rec.time_speed - 0.5).abs() < 1e-6);
        assert_eq!(rec.subtitles.next, 2); // skipped 500 and 1500, stopped at 2500

        let a1_after = &host.actors[&1];
        assert_eq!(a1_after.placed_times, vec![1500]);
        assert!(a1_after.played_records.is_empty());

        let a2_after = &host.actors[&2];
        assert_eq!(a2_after.placed_times, vec![1500]);
        assert_eq!(a2_after.played_records, vec![1500, 1500]);
        assert_eq!(a2_after.played_steps, vec![0]);
        assert_eq!(
            a2_after.records.as_ref().map(|r| r.ended),
            Some(1)
        );

        // With speed_keys_on = false, scaled_time == cur_time and time_speed == 1.0.
        rec.speed_keys_on = false;
        rec.state = CUTSCENE_PLAY; // Does not place actors in PLAY state.
        rec.set_time(4200, &mut host);
        assert_eq!(rec.scaled_time, 4200);
        assert!((rec.time_speed - 1.0).abs() < 1e-6);
        assert_eq!(host.actors[&1].placed_times.len(), 1);
    }

    // 4, 5 & 6. C_recorder::RemoveActors, HasActor, HasActor2Only
    #[test]
    fn test_has_actor_has_actor2_only_and_remove_actors() {
        let mut rec = CutsceneRecorder::new();
        let mut host = MockRecorderHost::default();
        for id in 1..=7 {
            let mut a = MockActor::new(ACTOR_HUMAN, &format!("actor{id}"));
            a.flags = ACTF_CUTSCENE;
            a.records = Some(rec.create_records(12, 12, 12, ACTOR_HUMAN));
            host.insert_actor(id, a);
        }

        rec.actors = vec![1, 2, 3, 4];
        rec.recorded_actors = vec![4, 5, 6];

        assert!(rec.has_actor(1));
        assert!(rec.has_actor(5));
        assert!(!rec.has_actor(99));

        // 4 is in BOTH lists -> HasActor2Only must return false!
        assert!(!rec.has_actor2_only(1));
        assert!(!rec.has_actor2_only(4));
        assert!(rec.has_actor2_only(5));
        assert!(!rec.has_actor2_only(99));

        // Path A: records_data == NoneSentinel reproduces exact VC6 skip-every-other-element loop.
        rec.recorded_actors = vec![5, 6, 7];
        rec.records_data = RecordsDataState::NoneSentinel;
        rec.remove_actors(&mut host);
        assert_eq!(rec.actors, vec![2, 4]);
        assert_eq!(rec.recorded_actors, vec![6]);
        assert_eq!(host.actors[&1].flags & ACTF_CUTSCENE, 0);
        assert_eq!(host.actors[&2].flags & ACTF_CUTSCENE, ACTF_CUTSCENE);

        // Path B: records_data == Loaded clears ACTF_CUTSCENE & records on all actors, preserves vectors, clears recording.
        rec.records_data = RecordsDataState::Loaded;
        rec.recording.data = Some(vec![1, 2, 3, 4]);
        rec.recording.add_actor(2, &host);
        rec.remove_actors(&mut host);
        assert_eq!(rec.actors, vec![2, 4]);
        assert_eq!(rec.recorded_actors, vec![6]);
        assert_eq!(host.actors[&2].flags & ACTF_CUTSCENE, 0);
        assert!(host.actors[&2].records.is_none());
        assert_eq!(host.actors[&6].flags & ACTF_CUTSCENE, 0);
        assert!(host.actors[&6].records.is_none());
        assert!(rec.recording.actors.is_empty());
        assert!(!rec.recording.has_data());
    }

    // 7. C_recorder::RecSaveFull
    #[test]
    fn test_rec_save_full_binary_layout() {
        let mut rec = CutsceneRecorder::new();
        let mut host = MockRecorderHost::default();

        rec.anim_names.add_item(0, "walk1.i3d");
        rec.anim_names.add_item(1, "run1.i3d");

        let mut actor = MockActor::new(ACTOR_HUMAN, "tommy_frm");
        let mut rec_bound = rec.create_records(16, 16, 16, ACTOR_HUMAN);
        rec_bound.first_block = Some(build_record_block(&[(100, 1, &[0xaa; 8])]));
        rec_bound.last_key_time = 100;
        actor.records = Some(rec_bound);
        host.insert_actor(10, actor);
        rec.recording.add_actor(10, &host);

        // Also add an unbound actor entry (actor_id = None -> saved with frame_name "<none>").
        let mut rec_unbound = rec.create_records(12, 12, 12, ACTOR_CAR);
        rec_unbound.first_block = Some(build_record_block(&[(200, 1, &[0xbb; 4])]));
        rec_unbound.last_key_time = 200;
        rec_unbound.ended = 1;
        rec.recording.actors.push(CutsceneActorEntry {
            in_data: 0,
            actor_type: ACTOR_CAR,
            frame_name: copy_c_str("<NONE>"),
            name: rec_unbound.name,
            actor_id: None,
            records: Some(rec_unbound),
        });

        rec.camera.keys.push(CutsceneCameraKey {
            time: 0,
            key_time: 0,
            flags: 1,
            pos: Vec3::new(1.0, 2.0, 3.0),
            fov: 65.0,
            ..CutsceneCameraKey::default()
        });
        rec.camera.targets.push(CutsceneTargetKey {
            time: 0,
            key_time: 0,
            flags: 1,
            pos: Vec3::new(4.0, 5.0, 6.0),
            ..CutsceneTargetKey::default()
        });
        rec.speed_keys.keys.push(CutsceneSpeedKey {
            time: 0,
            scaled_time: 0,
            speed: 1.0,
        });
        rec.overlay.keys.push(CutsceneOverlayKey {
            flags: 100,
            fade_out: 10.0,
            fade_in: 5.0,
            color: 0x00ff_0000,
            texture: copy_c_str("black.bmp"),
        });
        rec.programs.items.push(CutsceneProgram::new(50, "prog_a"));
        rec.sounds.items.push(CutsceneSound::new(60, 0, "snd_a"));
        rec.dabing
            .items
            .push(CutsceneDabing::new(70, 1, 9001, "tommy_frm"));
        rec.subtitles.items.push(CutsceneSubtitle {
            time: 80,
            duration: 500,
            text_id: 42,
        });
        rec.morphs
            .items
            .push(CutsceneMorph::new(90, 250, "head", [[1, 2], [3, 4]]));

        assert!(rec.rec_save_full("records\\cut01.rep", &mut host));
        let Some(bytes) = host.files.get("records\\cut01.rep") else {
            panic!("expected written rep file");
        };

        let Some(header) = CutsceneFileHeader::read_le(bytes) else {
            panic!("header parse failed");
        };
        assert_eq!(header.magic, CUTSCENE_FILE_MAGIC);
        assert_eq!(header.names_size, rec.anim_names.get_save_size());
        assert_eq!(header.num_actors, 2);
        assert_eq!(header.data_size, (16 + 8) + (12 + 8));
        assert_eq!(header.num_keys, 1);
        assert_eq!(header.num_targets, 1);
        assert_eq!(
            header.lists_size,
            16 + CUTSCENE_SPEED_KEY_SIZE as u32
                + CUTSCENE_OVERLAY_KEY_SIZE as u32
                + CUTSCENE_PROGRAM_SIZE as u32
                + CUTSCENE_SOUND_SIZE as u32
        );
        assert_eq!(header.tracks_size, rec.get_tracks_size() as u32);
        assert_eq!(header.reserved, [0; 15]);

        // Verify actor directory entries immediately after header + anim_names.
        let actors_off = CUTSCENE_FILE_HEADER_SIZE + header.names_size as usize;
        let Some(fa0) = CutsceneFileActor::read_le(&bytes[actors_off..]) else {
            panic!("actor 0 parse failed");
        };
        let Some(fa1) =
            CutsceneFileActor::read_le(&bytes[actors_off + CUTSCENE_FILE_ACTOR_SIZE..])
        else {
            panic!("actor 1 parse failed");
        };
        assert_eq!(c_str_slice(&fa0.frame_name), "tommy_frm");
        assert_eq!(c_str_slice(&fa0.name), "hum0");
        assert_eq!(fa0.offset, 0);
        assert_eq!(fa0.size, 24);
        assert_eq!(c_str_slice(&fa1.frame_name), "<none>");
        assert_eq!(c_str_slice(&fa1.name), "car0");
        assert_eq!(fa1.offset, 24);
        assert_eq!(fa1.size, 20);
        assert_eq!(fa1.ended, 1);

        // Verify failure propagation when write fails.
        host.fail_writes = true;
        assert!(!rec.rec_save_full("records\\fail.rep", &mut host));
    }

    // 8, 9, 10, 11 & 12. C_recorder::GetSaveSize, SaveBuffer, LoadBuffer, SaveFile, LoadFile
    #[test]
    fn test_recorder_save_load_buffer_and_file_roundtrip() {
        let mut src = CutsceneRecorder::new();
        let mut host = MockRecorderHost::default();
        src.anim_names.add_item(0x101, "talk.i3d");
        src.anim_names.last_id = 0x101;

        // One bound actor (skipped by SaveBuffer/GetSaveSize) and one "<NONE>" actor (saved).
        let mut rec_bound = src.create_records(12, 12, 12, ACTOR_HUMAN);
        rec_bound.first_block = Some(build_record_block(&[(10, 1, &[1, 2, 3, 4])]));
        rec_bound.last_key_time = 10;
        src.recording.actors.push(CutsceneActorEntry {
            in_data: 0,
            actor_type: ACTOR_HUMAN,
            frame_name: copy_c_str("salieri"),
            name: rec_bound.name,
            actor_id: Some(7),
            records: Some(rec_bound),
        });

        let mut rec_none = src.create_records(16, 20, 24, ACTOR_CAR);
        rec_none.first_block = Some(build_record_block(&[(500, 1, &[0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88])]));
        rec_none.last_key_time = 500;
        rec_none.ended = 1;
        src.recording.actors.push(CutsceneActorEntry {
            in_data: 0,
            actor_type: ACTOR_CAR,
            frame_name: copy_c_str("<NONE>"),
            name: rec_none.name,
            actor_id: None,
            records: Some(rec_none.clone()),
        });

        let expected_size = 4 + (16 + RECORDS_BLOCK_HEADER as i32) + SAVE_BUFFER_ACTOR_HEADER_SIZE as i32;
        assert_eq!(src.get_save_size(), expected_size);

        let mut buf = Vec::new();
        src.save_buffer(&mut buf);
        assert_eq!(buf.len(), expected_size as usize);

        let mut dst = CutsceneRecorder::new();
        assert!(dst.load_buffer(&buf, &mut host));
        assert_eq!(dst.recording.actors.len(), 1);
        let loaded = &dst.recording.actors[0];
        assert_eq!(loaded.frame_name_str(), "<NONE>");
        assert_eq!(loaded.name_str(), "car0");
        assert_eq!(loaded.actor_type, ACTOR_CAR);
        assert_eq!(loaded.in_data, 0);
        let Some(loaded_rec) = &loaded.records else {
            panic!("expected loaded records");
        };
        assert_eq!(loaded_rec.record_sizes, [8, 16, 20, 24]);
        assert_eq!(loaded_rec.last_key_time, 500);
        assert_eq!(loaded_rec.ended, 1);
        assert_eq!(loaded_rec.first_block, rec_none.first_block);

        // SaveFile & LoadFile round-trip (anim_names + buffer).
        assert!(src.save_file("cutscene_state.bin", &mut host));
        let mut dst_file = CutsceneRecorder::new();
        assert!(dst_file.load_file("cutscene_state.bin", &mut host));
        assert_eq!(dst_file.anim_names.get_num_items(), 1);
        assert_eq!(dst_file.anim_names.get_name(0x101), Some("talk.i3d"));
        assert_eq!(dst_file.anim_names.last_id, 0x101);
        assert_eq!(dst_file.recording.actors.len(), 1);
        assert_eq!(dst_file.recording.actors[0].name_str(), "car0");
    }

    // 13, 14, 15, 16 & 17. C_cutscene_anim_names LoadBuffer, SaveBuffer, LoadFile, SaveFile, GetSaveSize
    #[test]
    fn test_anim_names_buffer_file_and_save_size() {
        let mut names = CutsceneAnimNames::new();
        assert_eq!(names.get_save_size(), 8);

        let id1 = names.new_id();
        let id2 = names.new_id();
        assert_eq!(id1, 0x101);
        assert_eq!(id2, 0x102);
        assert!(names.add_item(id1, "sit.i3d"));
        assert!(names.add_item(id2, "stand.i3d"));
        names.set_value(id1, 777);
        assert_eq!(names.get_value(id1), 777);
        assert_eq!(names.get_save_size(), 8 + 2 * 52);

        // Buffer round-trip (value must be cleared to 0 on load).
        let mut buf = Vec::new();
        assert!(names.save_buffer(&mut buf));
        assert_eq!(buf.len(), names.get_save_size() as usize);

        let mut from_buf = CutsceneAnimNames::new();
        assert!(from_buf.load_buffer(&buf));
        assert_eq!(from_buf.get_num_items(), 2);
        assert_eq!(from_buf.last_id, 0x102);
        assert_eq!(from_buf.get_name(0x101), Some("sit.i3d"));
        assert_eq!(from_buf.get_name(0x102), Some("stand.i3d"));
        assert_eq!(from_buf.get_value(0x101), 0);

        // File stream round-trip.
        let mut stream = Vec::new();
        assert!(names.save_file(&mut stream));
        assert_eq!(stream.len(), buf.len());
        assert_eq!(stream, buf);

        let mut from_file = CutsceneAnimNames::new();
        let mut cursor = Cursor::new(stream.as_slice());
        assert!(from_file.load_file(&mut cursor));
        assert_eq!(from_file, from_buf);

        // Truncated buffer/file fails cleanly.
        assert!(!from_buf.load_buffer(&buf[..6]));
        let mut short_cursor = Cursor::new(&buf[..10]);
        assert!(!from_file.load_file(&mut short_cursor));
    }

    // 18, 19, 20, 21 & 25. AddAnim, CreateAnim, GetAnim, CreateAnims, GetAnimEndTime
    #[test]
    fn test_anim_creation_lookup_rebuild_and_end_time() {
        let mut rec = CutsceneRecorder::new();
        let mut host = MockRecorderHost::default();
        host.valid_anims.insert("anims\\walk.i3d".to_string(), 1200);
        host.valid_anims.insert("anims\\wave.i3d".to_string(), 800);
        host.valid_anims
            .insert("extra\\wave.i3d".to_string(), 960);
        host.anim_cache_dirs = vec!["missing\\".to_string(), "extra\\".to_string()];

        let tck_bytes = build_tck_bytes(
            TCK_VERSION,
            &CutsceneTck {
                length: 1200,
                key_time: 40,
                start_pos: Vec3::new(0.0, 0.0, 0.0),
                end_pos: Vec3::new(1.0, 0.0, 2.0),
                positions: vec![Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 2.0)],
                directions: vec![Vec3::new(0.0, 0.0, 1.0)],
                has_directions: true,
            },
        );
        host.tck_files
            .insert("anims\\walk.tck".to_string(), tck_bytes);

        // CreateAnim failure releases handle and returns None.
        assert!(rec.create_anim("nonexistent.i3d", true, &mut host).is_none());
        assert!(host.anim_sets[&1].released);

        // AddAnim loads animation set with LOOP option + .tck track, and caches by name.
        let id_walk = rec.add_anim("walk.i3d", true, &mut host);
        assert_eq!(id_walk, 0);
        assert_eq!(rec.add_anim("walk.i3d", true, &mut host), 0); // deduplicated
        assert_eq!(rec.add_anim("bad.i3d", false, &mut host), -1);

        let Some(walk_anim) = rec.get_anim("walk.i3d") else {
            panic!("expected walk.i3d anim");
        };
        assert_eq!(
            host.anim_sets[&walk_anim.anim_set].opened_path.as_deref(),
            Some("anims\\walk.i3d")
        );
        assert_eq!(host.anim_sets[&walk_anim.anim_set].options, I3DANIMOP_LOOP);
        assert_eq!(walk_anim.tck.length, 1200);
        assert_eq!(walk_anim.tck.key_time, 40);
        assert_eq!(walk_anim.tck.positions.len(), 2);
        assert!(walk_anim.tck.has_directions);
        assert!(rec.get_anim("missing.i3d").is_none());

        // CreateAnims rebuilds anims vector for IDs 0..num_items (gap ID 1 yields None).
        rec.anim_names.clear();
        rec.anim_names.add_item(0, "walk.i3d");
        rec.anim_names.add_item(5, "wave.i3d");
        assert!(rec.create_anims(&mut host));
        assert_eq!(rec.anims.len(), 2);
        assert!(rec.anims[0].is_some());
        assert!(rec.anims[1].is_none());

        // GetAnimEndTime probes anim_cache_dirs for id >= 0x400.
        rec.anim_names.add_item(1, "wave.i3d");
        assert_eq!(rec.get_anim_end_time(0, &mut host), 0);
        assert_eq!(
            rec.get_anim_end_time(CUTSCENE_ANIM_ID_BASE + 1, &mut host),
            960
        );
        assert_eq!(
            rec.get_anim_end_time(CUTSCENE_ANIM_ID_BASE + 99, &mut host),
            0
        );
    }

    // 22, 23 & 24. C_recorder::RecUpdateActors, C_cutscene_recording::ReleaseData & UpdateActors
    #[test]
    fn test_recording_release_data_and_update_actors() {
        let mut rec = CutsceneRecorder::new();
        let mut host = MockRecorderHost::default();

        // ReleaseData preserves data while any entry has in_data == 1, frees once none do.
        assert!(rec.recording.set_data(vec![9u8; 64]));
        rec.recording.actors.push(CutsceneActorEntry {
            in_data: 1,
            actor_type: ACTOR_HUMAN,
            frame_name: copy_c_str("<NONE>"),
            name: copy_c_str("shared_hum"),
            actor_id: None,
            records: None,
        });
        rec.recording.release_data();
        assert!(rec.recording.has_data());

        rec.recording.actors[0].in_data = 0;
        rec.recording.release_data();
        assert!(!rec.recording.has_data());

        // UpdateActors / RecUpdateActors: drops bound entries, keeps unbound entries,
        // re-adds played & recorded actors that have a first_block.
        rec.recording.actors.push(CutsceneActorEntry {
            in_data: 0,
            actor_type: ACTOR_ACTOR,
            frame_name: copy_c_str("stale_bound"),
            name: copy_c_str("stale"),
            actor_id: Some(99),
            records: None,
        });

        let mut a1 = MockActor::new(ACTOR_HUMAN, "vincenzo");
        let mut r1 = rec.create_records(12, 12, 12, ACTOR_HUMAN);
        r1.first_block = Some(build_record_block(&[(10, 1, &[1, 2, 3, 4])]));
        r1.last_key_time = 10;
        a1.records = Some(r1);
        host.insert_actor(1, a1);

        // Actor 2 has records WITHOUT first_block -> must NOT be added.
        let mut a2 = MockActor::new(ACTOR_CAR, "empty_car");
        a2.records = Some(rec.create_records(12, 12, 12, ACTOR_CAR));
        host.insert_actor(2, a2);

        let mut a3 = MockActor::new(ACTOR_CAR, "lassiter");
        let mut r3 = rec.create_records(12, 12, 12, ACTOR_CAR);
        r3.first_block = Some(build_record_block(&[(20, 1, &[5, 6, 7, 8])]));
        r3.last_key_time = 20;
        a3.records = Some(r3);
        host.insert_actor(3, a3);

        rec.actors = vec![1, 2];
        rec.recorded_actors = vec![3];
        rec.rec_update_actors(&mut host);

        // Expected: unbound "shared_hum" retained, "stale" dropped, "hum0" & "car1" added.
        let names: Vec<&str> = rec
            .recording
            .actors
            .iter()
            .map(CutsceneActorEntry::name_str)
            .collect();
        assert_eq!(names, vec!["shared_hum", "hum0", "car1"]);

        // Also exercise add_entry on an actor not yet in played/recorded lists.
        let a4 = MockActor::new(ACTOR_ACTOR, "new_extra");
        host.insert_actor(4, a4);
        let r4 = rec.create_records(12, 12, 12, ACTOR_ACTOR);
        rec.recording.add_entry(
            AddEntryParams {
                add: true,
                shared: false,
                name: "act0".to_string(),
                actor_id: Some(4),
                records: r4,
                actor_type: ACTOR_ACTOR,
            },
            &mut rec.actors,
            &rec.recorded_actors,
            &mut host,
        );
        assert!(host.actors[&4].cutscene_play);
        assert!(!host.actors[&4].cutscene_record);
    }

    // 26, 27, 28 & 29. SetOverlay, TickDabing, OpenShow, TickShow
    #[test]
    fn test_overlay_dabing_and_show_lifecycle() {
        let mut rec = CutsceneRecorder::new();
        let mut host = MockRecorderHost::default();
        let mut show = MockShow::default();

        rec.set_overlay(0.75, 0x0011_2233, Some("fade.tga"), true, &mut host);
        assert_eq!(
            host.overlay_texture_calls,
            vec![(Some("fade.tga".to_string()), true, true)]
        );
        assert_eq!(host.overlay_fade_calls, vec![(0.75, 0x0011_2233)]);

        rec.tick_dabing(33, &mut host);
        rec.tick_dabing(16, &mut host);
        assert_eq!(host.dabing_ticks, vec![33, 16]);

        // OpenShow opens, plays, immediately pauses, and clears cutscene_show_start.
        rec.set_show_start(500);
        rec.open_show(Some("intro.avi"), &mut show);
        assert!(rec.show_open);
        assert_eq!(rec.cutscene_show_start, 0);
        assert_eq!(show.events, vec!["open:intro.avi:0", "play", "pause"]);

        // TickShow before start -> stop.
        show.events.clear();
        rec.set_show_start(1000);
        rec.state = CUTSCENE_PLAY;
        rec.tick_show(1000, &mut show);
        assert_eq!(show.events, vec!["stop"]);

        // TickShow in PLAY with drift <= 300ms and no event -> no seek, no play.
        show.events.clear();
        show.current_pos = 400_000; // 400ms vs t=500ms -> diff 100 <= 300
        rec.tick_show(1500, &mut show);
        assert!(show.events.is_empty());

        // TickShow in PLAY with drift > 300ms and pending event -> seek + play.
        show.current_pos = 100_000; // 100ms vs t=500ms -> diff 400 > 300
        show.pending_event = 1;
        rec.tick_show(1500, &mut show);
        assert_eq!(show.events, vec!["seek:500000", "play"]);

        // TickShow in IDLE or STOPPED -> pause.
        show.events.clear();
        rec.state = CUTSCENE_IDLE;
        rec.tick_show(1500, &mut show);
        assert_eq!(show.events, vec!["pause"]);

        // OpenShow(None) releases active show.
        show.events.clear();
        rec.open_show(None, &mut show);
        assert!(!rec.show_open);
        assert_eq!(show.events, vec!["release"]);
    }

    // 30, 31, 32 & 33. C_seagull::GameInit, GameDone, Collision, AI
    #[test]
    fn test_seagull_game_init_ai_collision_and_game_done() {
        let mut flock = SeagullFlock::new(42);
        let mut host = MockSeagullHost {
            frame_pos: Vec3::new(0.0, 0.0, 0.0),
            web_path: make_hex_ring_webpath(),
            ground_y: Some(0.0),
            ..MockSeagullHost::default()
        };
        let mut rng = Vc6Rng::new(12345);

        // GameInit builds bbox, 6 planes (0/1 replaced by floor/ceiling), OBB coll, and 5 gulls.
        flock.game_init(&mut host, &mut rng);
        assert_eq!(host.game_init_calls, vec![42]);
        assert!(flock.not_saved);
        assert_eq!(flock.num_planes, 6);
        assert_eq!(flock.planes[0], Plane::new(Vec3::new(0.0, 1.0, 0.0), 0.0));
        assert_eq!(
            flock.planes[1],
            Plane::new(Vec3::new(0.0, -1.0, 0.0), 20.0)
        );
        assert_eq!(flock.bbox.min, Vec3::new(-10.0, 0.0, 0.0));
        assert_eq!(flock.bbox.max, Vec3::new(30.0, 20.0, 30.0));
        assert_eq!(flock.coll.coll_type, DYNCOLL_OBB);
        assert_eq!(
            flock.coll.flags,
            DYNCOLLF_UPPER | DYNCOLLF_UNKNOWN_4 | DYNCOLLF_SEAGULL
        );
        assert_eq!(flock.coll.owner_id, 42);
        assert_eq!(flock.gulls.len(), SEAGULL_FLOCK_COUNT);
        for (i, gull) in flock.gulls.iter().enumerate() {
            assert_eq!(gull.state, SEAGULL_FLYING);
            assert_eq!(gull.unknown_58, 50 + (i as i32) * 100);
            assert_eq!(
                host.models[&gull.model_id].opened_model.as_deref(),
                Some(SEAGULL_MODEL_NAME)
            );
            assert!(host.models[&gull.model_id].linked_primary);
            assert_eq!(host.models[&gull.model_id].sector_updates, 1);
            assert!(host.models[&gull.model_id].updates >= 2);
        }

        // AI: test SEAGULL_FLYING (before turn_time -> target.y = 15.0; after turn_time -> turn).
        flock.gulls[0].turn_time = 0.5;
        flock.ai(200, &mut host, &mut rng);
        assert!((flock.gulls[0].target.y - 15.0).abs() < 1e-5);
        assert!((flock.gulls[0].turn_time - 0.3).abs() < 1e-5);

        // Trigger turn expiry on gull 0 and falling impact on gull 1.
        flock.gulls[1].state = SEAGULL_FALLING;
        flock.gulls[1].dir = Vec3::new(1.0, -5.0, 0.0);
        let m1 = flock.gulls[1].model_id;
        host.set_model_pos(m1, Vec3::new(5.0, 1.0, 5.0));

        // Gull 2 in SEAGULL_RESPAWN should respawn inside planes and switch to SEAGULL_FLYING.
        flock.gulls[2].state = SEAGULL_RESPAWN;

        flock.ai(500, &mut host, &mut rng);
        assert!((0.0..=100.0).contains(&flock.gulls[0].turn_time));
        assert_eq!(flock.gulls[1].state, SEAGULL_RESPAWN);
        assert_eq!(host.explosions.len(), 1);
        assert_eq!(host.explosions[0].sound, SOUND_EXPLOSION);
        assert!((host.explosions[0].radius - 5.0).abs() < 1e-5);
        assert!((host.explosions[0].pos.y - 0.0).abs() < 1e-5);
        assert_eq!(flock.gulls[2].state, SEAGULL_FLYING);
        assert!((flock.gulls[2].turn_time - 1.0).abs() < 1e-5);

        // Collision releases all gull models, clears flock, and returns false.
        let model_ids: Vec<ModelId> = flock.gulls.iter().map(|g| g.model_id).collect();
        let collided = flock.collision(&SeagullCollisionInfo::default(), &mut host);
        assert!(!collided);
        assert!(flock.gulls.is_empty());
        for mid in model_ids {
            assert!(host.models[&mid].released);
        }

        // Re-init and verify GameDone releases all models and invokes actor_game_done.
        flock.game_init(&mut host, &mut rng);
        let model_ids2: Vec<ModelId> = flock.gulls.iter().map(|g| g.model_id).collect();
        flock.game_done(&mut host);
        assert_eq!(host.game_done_calls, vec![42]);
        assert!(flock.gulls.is_empty());
        for mid in model_ids2 {
            assert!(host.models[&mid].released);
        }
    }
}
