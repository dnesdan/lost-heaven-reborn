//! Ported `C_recorder` cutscene recorder and playback (`Game.exe`) from `mafia-re`.
//!
//! Reference: `mafia-re` (`c894500`) `game/mission/C_recorder.h` and `game/mission/C_recorder.cpp`.
//! Pinned `Game.exe` base `0x400000`, SHA-256
//! `08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`:
//! - `0x1984e0` (VA `0x5984e0`): `C_recorder::InterpolateCamera` -> [`CutsceneRecorder::interpolate_camera`]
//! - `0x198680` (VA `0x598680`): `C_recorder::InterpolateTarget` -> [`CutsceneRecorder::interpolate_target`]
//! - `0x198db0` (VA `0x598db0`): `C_recorder::AddActor` -> [`CutsceneRecorder::add_actor`]
//! - `0x198fb0` (VA `0x598fb0`): `C_recorder::AddPlayedActor` -> [`CutsceneRecorder::add_played_actor`]
//! - `0x199240` (VA `0x599240`): `C_recorder::SetActorRecord` -> [`CutsceneRecorder::set_actor_record`]
//! - `0x1993d0` (VA `0x5993d0`): `C_recorder::GetActors` -> [`CutsceneRecorder::get_actors`]
//! - `0x199610` (VA `0x599610`): `C_recorder::Tick` -> [`CutsceneRecorder::tick`]
//! - `0x19a240` (VA `0x59a240`): `C_recorder::RewindActor` -> [`CutsceneRecorder::rewind_actor`]
//! - `0x19a2a0` (VA `0x59a2a0`): `C_recorder::PlayActor` -> [`CutsceneRecorder::play_actor`]
//! - `0x19a360` (VA `0x59a360`): `C_recorder::ReplayActor` -> [`CutsceneRecorder::replay_actor`]
//! - `0x19a380` (VA `0x59a380`): `C_recorder::RecordActor` -> [`CutsceneRecorder::record_actor`]
//! - `0x19a3c0` (VA `0x59a3c0`): `C_recorder::RecLoadFull` -> [`CutsceneRecorder::rec_load_full`]
//! - `0x19bd80` (VA `0x59bd80`): `C_recorder::GetAnimByIndex` -> [`CutsceneRecorder::get_anim_by_index`]
//! - `0x19bdf0` (VA `0x59bdf0`): `C_recorder::LoadTCK` -> [`CutsceneRecorder::load_tck`]
//! - `0x19c170` (VA `0x59c170`): `C_recorder::HasTCK` -> [`CutsceneRecorder::has_tck`]
//! - `0x19c4e0` (VA `0x59c4e0`): `C_recorder::ReleaseAnims` -> [`CutsceneRecorder::release_anims`]
//! - `0x19c580` (VA `0x59c580`): `C_recorder::AddAnimName` -> [`CutsceneRecorder::add_anim_name`]
//! - `0x19c5c0` (VA `0x59c5c0`): `C_recorder::GetAnimName` -> [`CutsceneRecorder::get_anim_name`]
//! - `0x19c5d0` (VA `0x59c5d0`): `C_recorder::GetAnimValue` -> [`CutsceneRecorder::get_anim_value`]
//! - `0x19c5e0` (VA `0x59c5e0`): `C_recorder::SetAnimValue` -> [`CutsceneRecorder::set_anim_value`]
//! - `0x19c630` (VA `0x59c630`): `C_recorder::RecAddActor` -> [`CutsceneRecorder::rec_add_actor`]
//! - `0x19c640` (VA `0x59c640`): `C_recorder::RecLoad` -> [`CutsceneRecorder::rec_load`]
//! - `0x19c650` (VA `0x59c650`): `C_recorder::DetachActor` -> [`CutsceneRecorder::detach_actor`]
//! - `0x19c660` (VA `0x59c660`): `C_recorder::AttachActor` -> [`CutsceneRecorder::attach_actor`]
//! - `0x19c9c0` (VA `0x59c9c0`): `C_recorder::SaveTracks` -> [`CutsceneRecorder::save_tracks`]
//! - `0x19ca90` (VA `0x59ca90`): `C_recorder::LoadTracks` -> [`CutsceneRecorder::load_tracks`]
//! - `0x19cbf0` (VA `0x59cbf0`): `C_recorder::GetTracksSize` -> [`CutsceneRecorder::get_tracks_size`]
//! - `0x19cc40` (VA `0x59cc40`): `C_recorder::C_recorder` -> [`CutsceneRecorder::new`]
//! - `0x19ce80` (VA `0x59ce80`): `C_recorder::~C_recorder` -> [`CutsceneRecorder::destroy`]
//! - `0x19e140` (VA `0x59e140`): `C_recorder::Speak` -> [`CutsceneRecorder::speak`]
//! - `0x19e2a0` (VA `0x59e2a0`): `C_recorder::Stop` -> [`CutsceneRecorder::stop`]
#![forbid(unsafe_code)]

/// 3D vector type alias used across cutscene interpolation and TCK tracks.
pub type Vec3 = [f32; 3];
/// Quaternion type alias `(x, y, z, w)` for saved actor placements and camera rotation.
pub type Quat = [f32; 4];
/// Fixed 16-byte texture name buffer (`S_cutscene_overlay_key::texture`).
pub type FixedName16 = [u8; 16];
/// Fixed 24-byte frame name buffer (`S_cutscene_dabing::frame_name`).
pub type FixedName24 = [u8; 24];
/// Fixed 32-byte frame name buffer (`S_cutscene_sound::frame_name`, `S_cutscene_morph::frame_name`).
pub type FixedName32 = [u8; 32];
/// Fixed 36-byte actor/record/program name buffer (`0x24` bytes).
pub type FixedName36 = [u8; 36];
/// Fixed 48-byte animation name buffer (`S_cutscene_anim_name::name`).
pub type FixedName48 = [u8; 48];
/// Record sizes for record types `0..=3` (`C_cutscene_records::record_sizes`).
pub type RecordSizes = [i32; 4];
/// Morph level table (`S_cutscene_morph::level[2][2]`).
pub type MorphLevels = [[u8; 2]; 2];
/// Reserved header words (`S_cutscene_file_header::reserved[15]`).
pub type HeaderReserved = [i32; 15];

/// Opaque mission actor handle owned by the host.
pub type ActorId = u32;
/// Opaque scene frame handle owned by the host.
pub type FrameId = u32;
/// Opaque animation set handle owned by the host.
pub type AnimSetId = u32;
/// Handle to a `CutsceneRecords` object in `CutsceneRecorder`'s pool.
pub type RecordHandle = usize;

// `C_recorder::state` constants (`C_recorder.h:9-13`).
pub const CUTSCENE_IDLE: u32 = 0;
pub const CUTSCENE_PLAY: u32 = 1;
pub const CUTSCENE_RECORD: u32 = 2;
pub const CUTSCENE_STATE_3: u32 = 3;
pub const CUTSCENE_STOPPED: u32 = 4;

// Native actor type constants referenced by `C_recorder` (`C_actor.h:18-46`).
pub const ACTOR_ACTOR: i32 = 1;
pub const ACTOR_PLAYER: i32 = 2;
pub const ACTOR_HUMAN: i32 = 3;
pub const ACTOR_CAR: i32 = 4;
pub const ACTOR_DOOR: i32 = 6;
pub const ACTOR_DYN_OBJECT: i32 = 9;
pub const ACTOR_DROP_OUT: i32 = 0x11;
pub const ACTOR_ENTITY: i32 = 0x1b;

/// `C_actor::act_flags` bit marking cutscene control (`C_actor.h:96`).
pub const ACTF_CUTSCENE: u32 = 0x10;
/// `G_IndicatorsClass::show_flags` cutscene flag (`g_indicators.h:44`).
pub const INDF_CUTSCENE: u32 = 0x800;
/// `DabingSpeak` kind for cutscene speech (`g_dabing.h:42`).
pub const DABING_KIND_CUTSCENE: u32 = 3;
/// Animation option flag passed to `I3D_animation_set::SetOptions` (`I3DANIMOP_LOOP`).
pub const I3DANIMOP_LOOP: u32 = 1;

/// Sentinel `last_key_time` when no key has been recorded yet (`C_recorder.h:188`).
pub const RECORDS_NO_KEY: i32 = -666;
/// Byte size of one record block header (`next_block` + `limit`, `C_recorder.h:192`).
pub const RECORDS_BLOCK_HEADER: usize = 8;
/// Byte size of one `S_cutscene_record` header (`time` + `type`, `C_recorder.h:195-199`).
pub const CUTSCENE_RECORD_HEADER_SIZE: usize = 8;
/// Block-end sentinel marker (`C_recorder.h:193`).
pub const RECORDS_BLOCK_END: u32 = 0xeeee_eeee;

/// Camera key FOV sentinel that ends the cutscene (`C_recorder.h:341`).
pub const CUTSCENE_END_FOV: f32 = 666.0;
/// Camera/target key flags (`C_recorder.h:346-347`).
pub const CUTKEYF_UNKNOWN_1: u32 = 0x1;
pub const CUTKEYF_UNKNOWN_2: u32 = 0x2;

/// Overlay key flag bits (`C_recorder.h:385-390`).
pub const OVERLAYF_TIME: u32 = 0x00ff_ffff;
pub const OVERLAYF_OPAQUE: u32 = 0x0800_0000;
pub const OVERLAYF_FULL: u32 = 0x1000_0000;
pub const OVERLAYF_TEXTURE: u32 = 0x2000_0000;
pub const OVERLAYF_FADE_IN: u32 = 0x4000_0000;
pub const OVERLAYF_FADE_OUT: u32 = 0x8000_0000;

/// Sound event mode values (`C_recorder.h:450-451`).
pub const CUTSCENE_SOUND_ON: i32 = 0;
pub const CUTSCENE_SOUND_OFF: i32 = 1;

/// Recording file header magic (`C_recorder.h:472`).
pub const CUTSCENE_FILE_MAGIC: i32 = 0x1631;
/// `.tck` track file version (`C_animations.h:14`).
pub const TCK_VERSION: i32 = 4;
/// Base ID for `C_cutscene_anim_names::NewId` (`C_recorder.cpp:1411`).
pub const ANIM_NAME_INITIAL_LAST_ID: i32 = 0x100;

// Wire sizes (in bytes) of serialized structures from `C_recorder.h`.
pub const FILE_HEADER_SIZE: usize = 0x60;
pub const FILE_ACTOR_SIZE: usize = 0x6c;
pub const CAMERA_KEY_SIZE: usize = 0x40;
pub const TARGET_KEY_SIZE: usize = 0x38;
pub const SPEED_KEY_SIZE: usize = 0x0c;
pub const OVERLAY_KEY_SIZE: usize = 0x20;
pub const PROGRAM_EVENT_SIZE: usize = 0x28;
pub const SOUND_EVENT_SIZE: usize = 0x28;
pub const TRACKS_HEAD_SIZE: usize = 0x0c;
pub const DABING_ITEM_SIZE: usize = 0x24;
pub const SUBTITLE_ITEM_SIZE: usize = 0x0c;
pub const MORPH_ITEM_SIZE: usize = 0x2c;
pub const ANIM_NAME_WIRE_SIZE: usize = 0x34; // 4-byte id + 48-byte name

// Anti-OOM bounds caps for serialized and dynamic cutscene collections.
pub const MAX_CUTSCENE_ACTORS: usize = 4_096;
pub const MAX_ANIM_NAMES: usize = 65_536;
pub const MAX_ANIMS: usize = 65_536;
pub const MAX_TCK_KEYS: usize = 262_144;
pub const MAX_CAMERA_KEYS: usize = 131_072;
pub const MAX_TARGET_KEYS: usize = 131_072;
pub const MAX_SPEED_KEYS: usize = 65_536;
pub const MAX_OVERLAY_KEYS: usize = 65_536;
pub const MAX_PROGRAM_EVENTS: usize = 65_536;
pub const MAX_SOUND_EVENTS: usize = 65_536;
pub const MAX_TRACK_ITEMS: usize = 65_536;
pub const MAX_RECORD_POOL_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_LISTS_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_TRACKS_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_RECORD_SIZE: i32 = 16 * 1024;
pub const MAX_RECORD_PLAY_ITERATIONS: usize = 1_000_000;

/// Error type returned by track serialization/deserialization helpers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CutsceneTrackError {
    BufferTooSmall,
    CountExceedsLimit,
    SizeOverflow,
    AllocationFailed,
}

/// Decodes a NUL-terminated fixed-width byte buffer into a UTF-8 `String`.
fn decode_c_str(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

/// Encodes a string into a NUL-terminated fixed-width byte buffer.
fn encode_c_str(dst: &mut [u8], text: &str) {
    dst.fill(0);
    if dst.is_empty() {
        return;
    }
    let max_copy = dst.len() - 1;
    let src = text.as_bytes();
    let copy_len = src.len().min(max_copy);
    dst[..copy_len].copy_from_slice(&src[..copy_len]);
}

fn read_u32_le(data: &[u8], offset: usize) -> Option<u32> {
    let end = offset.checked_add(4)?;
    let slice = data.get(offset..end)?;
    let arr: [u8; 4] = slice.try_into().ok()?;
    Some(u32::from_le_bytes(arr))
}

fn read_i32_le(data: &[u8], offset: usize) -> Option<i32> {
    read_u32_le(data, offset).map(|v| v as i32)
}

fn read_f32_le(data: &[u8], offset: usize) -> Option<f32> {
    let bits = read_u32_le(data, offset)?;
    let v = f32::from_bits(bits);
    Some(if v.is_finite() { v } else { 0.0 })
}

fn read_vec3_le(data: &[u8], offset: usize) -> Option<Vec3> {
    let x = read_f32_le(data, offset)?;
    let y = read_f32_le(data, offset.checked_add(4)?)?;
    let z = read_f32_le(data, offset.checked_add(8)?)?;
    Some([x, y, z])
}

fn sanitize_f32(v: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

fn vec3_normalize(v: Vec3) -> Vec3 {
    if !v[0].is_finite() || !v[1].is_finite() || !v[2].is_finite() {
        return [0.0, 0.0, 0.0];
    }
    let x = f64::from(v[0]);
    let y = f64::from(v[1]);
    let z = f64::from(v[2]);
    let len_sq = x * x + y * y + z * z;
    if len_sq <= 1e-18 || !len_sq.is_finite() {
        return [0.0, 0.0, 0.0];
    }
    let inv = 1.0 / len_sq.sqrt();
    [(x * inv) as f32, (y * inv) as f32, (z * inv) as f32]
}

/// 3D Studio ease curve (`Ease`, `GAME 0x598410`, `C_recorder.cpp:51-69`).
///
/// Guards against NaN/Inf, negative ease parameters, and zero denominators.
pub fn ease(u: f32, a: f32, b: f32) -> f32 {
    if !u.is_finite() {
        return 0.0;
    }
    if !a.is_finite() || !b.is_finite() {
        return u;
    }
    let mut ea = a.max(0.0);
    let mut eb = b.max(0.0);
    let s = ea + eb;
    if s < 0.001 {
        return u;
    }
    if s > 1.0 {
        ea /= s;
        eb /= s;
    }
    let denom = 2.0 - ea - eb;
    if denom.abs() < 1e-6 || !denom.is_finite() {
        return u;
    }
    let k = 1.0 / denom;
    if u < ea {
        if ea <= 0.0 {
            return 0.0;
        }
        return sanitize_f32((k / ea) * u * u);
    }
    if u < 1.0 - eb {
        return sanitize_f32(k * (2.0 * u - ea));
    }
    if eb <= 0.0 {
        return 1.0;
    }
    let inv_u = 1.0 - u;
    sanitize_f32(1.0 - (k / eb) * inv_u * inv_u)
}

/// Animation name entry (`S_cutscene_anim_name`, `0x38` bytes, `C_recorder.h:26-33`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CutsceneAnimName {
    pub id: i32,
    pub name: FixedName48,
    pub value: i32,
}

impl CutsceneAnimName {
    pub fn name_str(&self) -> String {
        decode_c_str(&self.name)
    }
}

/// Cutscene animation name table (`C_cutscene_anim_names`, `C_recorder.h:38-69`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CutsceneAnimNames {
    pub items: Vec<CutsceneAnimName>,
    pub last_id: i32,
}

impl Default for CutsceneAnimNames {
    fn default() -> Self {
        Self::new()
    }
}

impl CutsceneAnimNames {
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            last_id: ANIM_NAME_INITIAL_LAST_ID,
        }
    }

    pub fn new_id(&mut self) -> i32 {
        self.last_id = self.last_id.saturating_add(1);
        self.last_id
    }

    pub fn add_item(&mut self, id: i32, name: &str) -> bool {
        if self.items.len() >= MAX_ANIM_NAMES {
            return false;
        }
        if self.items.try_reserve(1).is_err() {
            return false;
        }
        let mut buf: FixedName48 = [0u8; 48];
        encode_c_str(&mut buf, name);
        self.items.push(CutsceneAnimName {
            id,
            name: buf,
            value: 0,
        });
        true
    }

    pub fn find_id(&self, name: &str) -> i32 {
        for item in &self.items {
            if decode_c_str(&item.name) == name {
                return item.id;
            }
        }
        -1
    }

    pub fn get_name(&self, id: i32) -> Option<String> {
        for item in &self.items {
            if item.id == id {
                return Some(decode_c_str(&item.name));
            }
        }
        None
    }

    pub fn get_value(&self, id: i32) -> i32 {
        for item in &self.items {
            if item.id == id {
                return item.value;
            }
        }
        0
    }

    pub fn set_value(&mut self, id: i32, value: i32) {
        for item in &mut self.items {
            if item.id == id {
                item.value = value;
            }
        }
    }

    pub fn get_num_items(&self) -> usize {
        self.items.len()
    }

    pub fn reset(&mut self) {
        self.items.clear();
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// Loads `C_cutscene_anim_names` from a byte slice, returning bytes consumed.
    pub fn load_from_bytes(&mut self, data: &[u8]) -> Option<usize> {
        let num_items_i32 = read_i32_le(data, 0)?;
        let last_id = read_i32_le(data, 4)?;
        if num_items_i32 < 0 {
            return None;
        }
        let num_items = num_items_i32 as usize;
        if num_items > MAX_ANIM_NAMES {
            return None;
        }
        let payload_bytes = num_items.checked_mul(ANIM_NAME_WIRE_SIZE)?;
        let total_bytes = payload_bytes.checked_add(8)?;
        if total_bytes > data.len() {
            return None;
        }
        let mut parsed = Vec::new();
        parsed.try_reserve_exact(num_items).ok()?;
        let mut pos = 8usize;
        for _ in 0..num_items {
            let id = read_i32_le(data, pos)?;
            pos += 4;
            let mut name_buf: FixedName48 = [0u8; 48];
            name_buf.copy_from_slice(data.get(pos..pos + 48)?);
            pos += 48;
            parsed.push(CutsceneAnimName {
                id,
                name: name_buf,
                value: 0,
            });
        }
        self.items = parsed;
        self.last_id = last_id;
        Some(total_bytes)
    }

    pub fn save_size(&self) -> usize {
        8usize.saturating_add(self.items.len().saturating_mul(ANIM_NAME_WIRE_SIZE))
    }
}

/// Actor cutscene record stream (`C_cutscene_records`, `0x5c` bytes, `C_recorder.h:78-185`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CutsceneRecords {
    /// Byte offset of current record within `block_data` (`cur`).
    pub cur: Option<usize>,
    /// Byte offset of next record within `block_data` (`next`).
    pub next: Option<usize>,
    /// Last record offset whose type had bit 1 set (`unknown_8`).
    pub unknown_8: Option<usize>,
    /// Cleared on load (`unknown_c`).
    pub unknown_c: Option<usize>,
    /// Last record offset whose type had bit 1 (and bit 0/1) set (`unknown_10`).
    pub unknown_10: Option<usize>,
    /// Time of last recorded key (`RECORDS_NO_KEY` when empty).
    pub last_key_time: i32,
    /// Raw block bytes (starts with 8-byte `RECORDS_BLOCK_HEADER` followed by records).
    pub block_data: Vec<u8>,
    /// Record name (`act%d`, `hum%d`, `car%d`, ...).
    pub name: FixedName36,
    /// Byte sizes of record types `0..=3`.
    pub record_sizes: RecordSizes,
    /// Non-zero once playback has passed `last_key_time`.
    pub ended: i32,
    /// Actor owning these records, if attached.
    pub actor: Option<ActorId>,
}

impl CutsceneRecords {
    pub fn reset(&mut self) {
        self.cur = None;
        self.next = None;
        self.unknown_8 = None;
        self.unknown_c = None;
        self.unknown_10 = None;
        self.last_key_time = RECORDS_NO_KEY;
        self.block_data.clear();
    }

    pub fn has_first_block(&self) -> bool {
        !self.block_data.is_empty()
    }

    pub fn name_str(&self) -> String {
        decode_c_str(&self.name)
    }
}

/// Recording entry for an actor (`S_cutscene_actor`, `0x58` bytes, `C_recorder.h:202-212`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CutsceneActorEntry {
    pub in_data: bool,
    pub actor_type: i32,
    pub frame_name: FixedName36,
    pub name: FixedName36,
    pub actor: Option<ActorId>,
    pub records: Option<RecordHandle>,
}

/// Queued actor binding for `RecAddActor` / `RecLoad` (`S_cutscene_rec_actor`, `C_recorder.h:215-219`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CutsceneRecActor {
    pub name: FixedName36,
    pub actor: Option<ActorId>,
}

/// Cutscene recording table (`C_cutscene_recording`, `0x24` bytes, `C_recorder.h:222-269`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CutsceneRecording {
    pub data: Option<Vec<u8>>,
    pub actors: Vec<CutsceneActorEntry>,
    pub rec_actors: Vec<CutsceneRecActor>,
}

impl CutsceneRecording {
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
        self.actors
            .iter()
            .position(|entry| decode_c_str(&entry.name) == name)
    }

    pub fn release_data(&mut self) {
        if self.data.is_some() {
            let shared_count = self.actors.iter().filter(|a| a.in_data).count();
            if shared_count == 0 {
                self.data = None;
            }
        }
    }

    pub fn rec_clear(&mut self) {
        self.rec_actors.clear();
    }
}

/// Animation `.tck` trajectory data (`S_cutscene_tck`, `0x44` bytes, `C_recorder.h:296-305`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CutsceneTck {
    pub length: u32,
    pub key_time: i32,
    pub start_pos: Vec3,
    pub end_pos: Vec3,
    pub positions: Vec<Vec3>,
    pub directions: Vec<Vec3>,
    pub has_directions: bool,
}

/// Cutscene animation asset (`S_cutscene_anim`, `0x48` bytes, `C_recorder.h:314-318`).
#[derive(Clone, Debug, PartialEq)]
pub struct CutsceneAnim {
    pub anim_set: Option<AnimSetId>,
    pub tck: CutsceneTck,
}

/// One key borrowed from the actor's current record block. The animation
/// index in a human key addresses this recorder, not the driver's handles.
/// mafia-re 2a0d9f5 game/mission/C_recorder.cpp:905-930.
#[derive(Clone, Copy)]
pub struct CutsceneRecordKey<'a> {
    pub time: i32,
    pub kind: i32,
    pub offset: usize,
    pub bytes: &'a [u8],
}

/// Camera track key (`S_cutscene_camera_key`, `0x40` bytes, `C_recorder.h:326-338`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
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
    fn from_bytes(data: &[u8]) -> Option<Self> {
        if data.len() < CAMERA_KEY_SIZE {
            return None;
        }
        Some(Self {
            time: read_u32_le(data, 0x00)?,
            key_time: read_u32_le(data, 0x04)?,
            flags: read_u32_le(data, 0x08)?,
            pos: read_vec3_le(data, 0x0c)?,
            tangent_out: read_vec3_le(data, 0x18)?,
            tangent_in: read_vec3_le(data, 0x24)?,
            roll: read_f32_le(data, 0x30)?,
            fov: read_f32_le(data, 0x34)?,
            ease_out: read_f32_le(data, 0x38)?,
            ease_in: read_f32_le(data, 0x3c)?,
        })
    }
}

/// Camera target key (`S_cutscene_target_key`, `0x38` bytes, `C_recorder.h:350-360`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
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
    fn from_bytes(data: &[u8]) -> Option<Self> {
        if data.len() < TARGET_KEY_SIZE {
            return None;
        }
        Some(Self {
            time: read_u32_le(data, 0x00)?,
            key_time: read_u32_le(data, 0x04)?,
            flags: read_u32_le(data, 0x08)?,
            pos: read_vec3_le(data, 0x0c)?,
            tangent_out: read_vec3_le(data, 0x18)?,
            tangent_in: read_vec3_le(data, 0x24)?,
            ease_out: read_f32_le(data, 0x30)?,
            ease_in: read_f32_le(data, 0x34)?,
        })
    }
}

/// Camera and target tracks (`S_cutscene_camera_track`, `C_recorder.h:363-371`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CutsceneCameraTrack {
    pub keys: Vec<CutsceneCameraKey>,
    pub targets: Vec<CutsceneTargetKey>,
    pub cur_key: usize,
    pub cur_target: usize,
}

/// Overlay fade/texture key (`S_cutscene_overlay_key`, `0x20` bytes, `C_recorder.h:375-382`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CutsceneOverlayKey {
    pub flags: u32,
    pub fade_out: f32,
    pub fade_in: f32,
    pub color: u32,
    pub texture: FixedName16,
}

impl CutsceneOverlayKey {
    fn from_bytes(data: &[u8]) -> Option<Self> {
        if data.len() < OVERLAY_KEY_SIZE {
            return None;
        }
        let mut texture: FixedName16 = [0u8; 16];
        texture.copy_from_slice(data.get(0x10..0x20)?);
        Some(Self {
            flags: read_u32_le(data, 0x00)?,
            fade_out: read_f32_le(data, 0x04)?,
            fade_in: read_f32_le(data, 0x08)?,
            color: read_u32_le(data, 0x0c)?,
            texture,
        })
    }
}

/// Overlay key track (`S_cutscene_overlay_track`, `C_recorder.h:393-398`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CutsceneOverlayTrack {
    pub keys: Vec<CutsceneOverlayKey>,
    pub cur_key: usize,
}

/// Speed key (`S_cutscene_speed_key`, `0x0c` bytes, `C_recorder.h:401-406`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CutsceneSpeedKey {
    pub time: u32,
    pub scaled_time: i32,
    pub speed: f32,
}

impl CutsceneSpeedKey {
    fn from_bytes(data: &[u8]) -> Option<Self> {
        if data.len() < SPEED_KEY_SIZE {
            return None;
        }
        Some(Self {
            time: read_u32_le(data, 0x00)?,
            scaled_time: read_i32_le(data, 0x04)?,
            speed: read_f32_le(data, 0x08)?,
        })
    }
}

/// Speed key track (`S_cutscene_speed_keys`, `C_recorder.h:409-414`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CutsceneSpeedKeys {
    pub keys: Vec<CutsceneSpeedKey>,
    pub cur_key: usize,
}

/// Dubbing track item (`S_cutscene_dabing`, `0x24` bytes, `C_recorder.h:428-434`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CutsceneDabingItem {
    pub time: u32,
    pub chanel: i32,
    pub speech: u32,
    pub frame_name: FixedName24,
}

impl CutsceneDabingItem {
    pub fn frame_name_str(&self) -> String {
        decode_c_str(&self.frame_name)
    }

    fn from_bytes(data: &[u8]) -> Option<Self> {
        if data.len() < DABING_ITEM_SIZE {
            return None;
        }
        let mut frame_name: FixedName24 = [0u8; 24];
        frame_name.copy_from_slice(data.get(0x0c..0x24)?);
        Some(Self {
            time: read_u32_le(data, 0x00)?,
            chanel: read_i32_le(data, 0x04)?,
            speech: read_u32_le(data, 0x08)?,
            frame_name,
        })
    }

    fn write_bytes(&self, out: &mut [u8]) {
        out[0x00..0x04].copy_from_slice(&self.time.to_le_bytes());
        out[0x04..0x08].copy_from_slice(&self.chanel.to_le_bytes());
        out[0x08..0x0c].copy_from_slice(&self.speech.to_le_bytes());
        out[0x0c..0x24].copy_from_slice(&self.frame_name);
    }
}

/// Subtitle track item (`S_cutscene_subtitle`, `0x0c` bytes, `C_recorder.h:436-441`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CutsceneSubtitleItem {
    pub time: u32,
    pub duration: u32,
    pub text_id: u32,
}

impl CutsceneSubtitleItem {
    fn from_bytes(data: &[u8]) -> Option<Self> {
        if data.len() < SUBTITLE_ITEM_SIZE {
            return None;
        }
        Some(Self {
            time: read_u32_le(data, 0x00)?,
            duration: read_u32_le(data, 0x04)?,
            text_id: read_u32_le(data, 0x08)?,
        })
    }

    fn write_bytes(&self, out: &mut [u8]) {
        out[0x00..0x04].copy_from_slice(&self.time.to_le_bytes());
        out[0x04..0x08].copy_from_slice(&self.duration.to_le_bytes());
        out[0x08..0x0c].copy_from_slice(&self.text_id.to_le_bytes());
    }
}

/// Global program event (`S_cutscene_program`, `0x28` bytes, `C_recorder.h:443-447`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CutsceneProgramItem {
    pub time: u32,
    pub name: FixedName36,
}

impl Default for CutsceneProgramItem {
    fn default() -> Self {
        Self {
            time: 0,
            name: [0u8; 36],
        }
    }
}

impl CutsceneProgramItem {
    pub fn name_str(&self) -> String {
        decode_c_str(&self.name)
    }

    fn from_bytes(data: &[u8]) -> Option<Self> {
        if data.len() < PROGRAM_EVENT_SIZE {
            return None;
        }
        let mut name: FixedName36 = [0u8; 36];
        name.copy_from_slice(data.get(0x04..0x28)?);
        Some(Self {
            time: read_u32_le(data, 0x00)?,
            name,
        })
    }
}

/// Sound frame toggle event (`S_cutscene_sound`, `0x28` bytes, `C_recorder.h:453-458`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CutsceneSoundItem {
    pub time: u32,
    pub mode: i32,
    pub frame_name: FixedName32,
}

impl CutsceneSoundItem {
    pub fn frame_name_str(&self) -> String {
        decode_c_str(&self.frame_name)
    }

    fn from_bytes(data: &[u8]) -> Option<Self> {
        if data.len() < SOUND_EVENT_SIZE {
            return None;
        }
        let mut frame_name: FixedName32 = [0u8; 32];
        frame_name.copy_from_slice(data.get(0x08..0x28)?);
        Some(Self {
            time: read_u32_le(data, 0x00)?,
            mode: read_i32_le(data, 0x04)?,
            frame_name,
        })
    }
}

/// Face morph track item (`S_cutscene_morph`, `0x2c` bytes, `C_recorder.h:460-466`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CutsceneMorphItem {
    pub time: u32,
    pub duration: i32,
    pub frame_name: FixedName32,
    pub level: MorphLevels,
}

impl CutsceneMorphItem {
    pub fn frame_name_str(&self) -> String {
        decode_c_str(&self.frame_name)
    }

    fn from_bytes(data: &[u8]) -> Option<Self> {
        if data.len() < MORPH_ITEM_SIZE {
            return None;
        }
        let mut frame_name: FixedName32 = [0u8; 32];
        frame_name.copy_from_slice(data.get(0x08..0x28)?);
        let level: MorphLevels = [
            [*data.get(0x28)?, *data.get(0x29)?],
            [*data.get(0x2a)?, *data.get(0x2b)?],
        ];
        Some(Self {
            time: read_u32_le(data, 0x00)?,
            duration: read_i32_le(data, 0x04)?,
            frame_name,
            level,
        })
    }

    fn write_bytes(&self, out: &mut [u8]) {
        out[0x00..0x04].copy_from_slice(&self.time.to_le_bytes());
        out[0x04..0x08].copy_from_slice(&self.duration.to_le_bytes());
        out[0x08..0x28].copy_from_slice(&self.frame_name);
        out[0x28] = self.level[0][0];
        out[0x29] = self.level[0][1];
        out[0x2a] = self.level[1][0];
        out[0x2b] = self.level[1][1];
    }
}

/// Timed track taking one item per tick once `scaled_time` reaches it (`S_cutscene_track`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CutsceneTrack<T> {
    pub items: Vec<T>,
    pub next: u32,
}

/// Event track taking all items up to `cur_time` (`S_cutscene_events`).
#[derive(Clone, Debug, PartialEq, Eq)]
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

/// Saved actor placement made by `RecLoadFull` and restored by `Close` (`S_cutscene_placement`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CutscenePlacement {
    pub pos: Vec3,
    pub rot: Quat,
    pub actor: ActorId,
    pub frame: FrameId,
}

/// Parsed `.rep` file header (`S_cutscene_file_header`, `0x60` bytes, `C_recorder.h:474-486`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    pub reserved: HeaderReserved,
}

impl CutsceneFileHeader {
    fn from_bytes(data: &[u8]) -> Option<Self> {
        if data.len() < FILE_HEADER_SIZE {
            return None;
        }
        let mut reserved: HeaderReserved = [0i32; 15];
        for (idx, slot) in reserved.iter_mut().enumerate() {
            *slot = read_i32_le(data, 0x24 + idx * 4)?;
        }
        Some(Self {
            magic: read_i32_le(data, 0x00)?,
            names_size: read_i32_le(data, 0x04)?,
            data_size: read_u32_le(data, 0x08)?,
            num_actors: read_u32_le(data, 0x0c)?,
            unknown_10: read_i32_le(data, 0x10)?,
            num_keys: read_u32_le(data, 0x14)?,
            num_targets: read_u32_le(data, 0x18)?,
            lists_size: read_u32_le(data, 0x1c)?,
            tracks_size: read_u32_le(data, 0x20)?,
            reserved,
        })
    }
}

/// Parsed `.rep` actor descriptor (`S_cutscene_file_actor`, `0x6c` bytes, `C_recorder.h:490-500`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CutsceneFileActor {
    frame_name: FixedName36,
    name: FixedName36,
    record_sizes: RecordSizes,
    ended: i32,
    last_key_time: i32,
    actor_type: i32,
    size: u32,
    offset: u32,
}

impl CutsceneFileActor {
    // RewindActor starts immediately after the block header. An empty
    // binding must not put RECWAITFOREND into an unfinishable play state.
    // Later keys are read as the playback cursor reaches them.
    fn has_first_key(&self, block: &[u8]) -> bool {
        let Some(key) = block.get(RECORDS_BLOCK_HEADER..) else {
            return false;
        };
        let Some(kind) = read_u32_le(key, 4) else {
            return false;
        };
        self.record_sizes
            .get(kind as usize)
            .and_then(|&size| usize::try_from(size).ok())
            .is_some_and(|size| (CUTSCENE_RECORD_HEADER_SIZE..=key.len()).contains(&size))
    }

    fn from_bytes(data: &[u8]) -> Option<Self> {
        if data.len() < FILE_ACTOR_SIZE {
            return None;
        }
        let mut frame_name: FixedName36 = [0u8; 36];
        frame_name.copy_from_slice(data.get(0x00..0x24)?);
        let mut name: FixedName36 = [0u8; 36];
        name.copy_from_slice(data.get(0x24..0x48)?);
        let record_sizes: RecordSizes = [
            read_i32_le(data, 0x48)?,
            read_i32_le(data, 0x4c)?,
            read_i32_le(data, 0x50)?,
            read_i32_le(data, 0x54)?,
        ];
        Some(Self {
            frame_name,
            name,
            record_sizes,
            ended: read_i32_le(data, 0x58)?,
            last_key_time: read_i32_le(data, 0x5c)?,
            actor_type: read_i32_le(data, 0x60)?,
            size: read_u32_le(data, 0x64)?,
            offset: read_u32_le(data, 0x68)?,
        })
    }
}

/// Per-type naming counters used by `CreateRecords` (`C_recorder.cpp:122-132`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RecordNameCounters {
    pub act: i32,
    pub box_count: i32,
    pub car: i32,
    pub hum: i32,
    pub drp: i32,
    pub unk: i32,
}

/// Host environment abstraction bridging `C_recorder` with mission actors,
/// scene camera, HUD indicators, dubbing, movie playback, and asset files.
pub trait CutsceneHost {
    /// Returns all currently active mission actors (for `RecLoadFull` frame matching).
    fn mission_actors(&self) -> Vec<ActorId>;
    /// Returns the actor's native `ACTOR_*` type code, or `None` if invalid.
    fn actor_type(&self, actor: ActorId) -> Option<i32>;
    /// Returns the actor's primary scene frame handle, if any.
    fn actor_frame(&self, actor: ActorId) -> Option<FrameId>;
    /// Returns the actor's frame name, if any.
    fn actor_frame_name(&self, actor: ActorId) -> Option<String>;
    /// Returns the actor's frame world/local position and rotation.
    fn actor_frame_transform(&self, actor: ActorId) -> (Vec3, Quat);
    /// Gets `C_actor::act_flags`.
    fn actor_flags(&self, actor: ActorId) -> u32;
    /// Sets `C_actor::act_flags`.
    fn set_actor_flags(&mut self, actor: ActorId, flags: u32);
    /// Calls `C_actor::SetCutscenePlay(on)`.
    fn set_actor_cutscene_play(&mut self, actor: ActorId, on: bool);
    /// Calls `C_actor::SetCutsceneRecord(on)`.
    fn set_actor_cutscene_record(&mut self, actor: ActorId, on: bool);
    /// Calls `C_actor::UpdateCutsceneFlags()`.
    fn update_actor_cutscene_flags(&mut self, actor: ActorId);
    /// Gets the record handle attached to `actor` (`C_actor::GetRecords`).
    fn actor_records_handle(&self, actor: ActorId) -> Option<RecordHandle>;
    /// Sets the record handle attached to `actor` (`C_actor::SetRecords`).
    fn set_actor_records_handle(&mut self, actor: ActorId, handle: Option<RecordHandle>);
    /// Calls `C_actor::PlayRecord(scaled_time)`.
    fn actor_play_record(
        &mut self,
        actor: ActorId,
        scaled_time: u32,
        record_time: i32,
        record_type: i32,
        record_offset: usize,
    );
    /// Calls `C_actor::PlayRecord(scaled_time)` with the raw record slice.
    fn actor_play_record_bytes(
        &mut self,
        actor: ActorId,
        scaled_time: u32,
        rec_time: i32,
        rec_type: i32,
        rec_offset: usize,
        _bytes: &[u8],
    ) {
        self.actor_play_record(actor, scaled_time, rec_time, rec_type, rec_offset);
    }
    /// The live player needs the recorder's animation table while its
    /// owner is temporarily outside the host for the duration of a tick.
    fn play_record_key(
        &mut self,
        actor: ActorId,
        recording: &CutsceneRecorder,
        key: CutsceneRecordKey<'_>,
    ) {
        self.actor_play_record_bytes(
            actor,
            recording.scaled_time,
            key.time,
            key.kind,
            key.offset,
            key.bytes,
        );
    }
    fn play_record_step(
        &mut self,
        actor: ActorId,
        time: u32,
        _recording: &CutsceneRecorder,
        _records: &CutsceneRecords,
    ) {
        self.actor_play_step(actor, time);
    }
    /// End the live host's visual ownership on both natural and explicit stops.
    fn release_playback_visuals(&mut self) {}
    /// Calls `C_actor::PlayStep(time)`.
    fn actor_play_step(&mut self, actor: ActorId, time: u32);
    /// Calls `C_actor::RecordKey(scaled_time)`. Returns `-1` if no key was recorded.
    fn actor_record_key(&mut self, actor: ActorId, scaled_time: u32) -> i32;
    /// Calls `I3D_model::SetPoseBlend(weight)` on the actor's model frame.
    fn set_model_pose_blend(&mut self, actor: ActorId, weight: f32);

    /// Applies interpolated camera state (`SetPos`, `SetDir`, `SetCameraFOV`, `Update`, `SetFrameSector`).
    fn apply_active_camera(&mut self, pos: Vec3, dir: Vec3, roll: f32, fov: f32);
    /// Sets active camera near/far clip range (`SetRange`).
    fn set_active_camera_range(&mut self, near: f32, far: f32);
    /// Updates HUD overlay texture (`mafiaIndicators.SetOverlayTexture`).
    fn set_overlay_texture(&mut self, texture: Option<&str>, opaque: bool, reload: bool);
    /// Updates HUD overlay fade (`mafiaIndicators.SetOverlayFade`).
    fn set_overlay_fade(&mut self, fade: f32, color: u32);
    /// Executes a global mission script program (`act_mission->GlobalProgramRun`).
    fn global_program_run(&mut self, name: &str);
    /// A session adapter must return its borrowed world before the program
    /// can run. Synchronous hosts finish the call inside global_program_run.
    fn global_program_pending(&self) -> bool {
        false
    }
    /// Toggles a scene sound frame (`FindFrame(name, ENUMF_SOUND)->SetOn(on)`).
    fn set_sound_frame_on(&mut self, frame_name: &str, on: bool);

    /// Triggers a dubbing track item (`DabingCutscene`).
    fn dabing_cutscene(&mut self, item: &CutsceneDabingItem);
    /// Triggers a subtitle track item (`mafiaIndicators.SubtitlesAddCutscene`).
    fn subtitles_add_cutscene(&mut self, item: &CutsceneSubtitleItem);
    /// Triggers a morph track item (`DabingCutsceneMorph`).
    fn dabing_cutscene_morph(&mut self, item: &CutsceneMorphItem, scaled_time: u32);
    /// Advances dubbing frame updates (`DabingUpdateFrames`).
    fn dabing_update_frames(&mut self);
    /// Stops a dubbing channel (`DabingStop`).
    fn dabing_stop(&mut self, chanel: i32);
    /// Binds a dubbing channel's model frame (`DabingSetModel`).
    fn dabing_set_model(&mut self, chanel: i32, frame: Option<FrameId>);
    /// Starts speech playback (`DabingSpeak`).
    fn dabing_speak(&mut self, chanel: i32, speech: u32, with_subtitle: bool, kind: u32);

    /// Opens an animation set at relative path `path` with options (`I3DANIMOP_LOOP`).
    fn open_animation_set(&mut self, path: &str, options: u32) -> Option<AnimSetId>;
    /// Releases an animation set handle (`I3D_animation_set::Release`).
    fn release_animation_set(&mut self, anim_set: AnimSetId);
    /// Reads a DTA recording file (`dtaOpen` / `dtaRead`).
    fn read_dta_file(&self, name: &str) -> Option<Vec<u8>>;
    /// Reads a `.tck` animation track file (`C_chunk::OpenFile`).
    fn read_tck_file(&self, name: &str) -> Option<Vec<u8>>;

    /// `act_mission->GetSkipFrames()` / `SetSkipFrames`.
    fn get_skip_frames(&self) -> i32;
    fn set_skip_frames(&mut self, frames: i32);
    /// Mission/HUD lifecycle hooks called by `RecLoadFull`.
    fn entity_block(&mut self, block: bool, hide: bool) -> Result<(), String>;
    fn subtitles_clear(&mut self);
    fn indicators_add_flags(&mut self, flags: u32);
    fn set_w_buffer(&mut self, enabled: bool);
    fn parhelia_set_center(&mut self, centered: bool);

    /// Only OpenShow attaches an optional movie. A .rep and PlayLogo are
    /// separate sources (mafia-re 2a0d9f5 game/mission/C_recorder.cpp:2465-2509).
    fn movie(&mut self) -> Option<&mut dyn CutsceneMovie> {
        None
    }
}

/// Transport of an IShow that has actually been opened for this recorder.
pub trait CutsceneMovie {
    fn movie_stop(&mut self);
    fn movie_pause(&mut self);
    fn movie_play(&mut self);
    fn movie_get_current_pos(&self) -> u32;
    fn movie_set_current_pos(&mut self, pos_us: u32);
    fn movie_get_event(&mut self) -> bool;
}

/// Safe Rust port of `C_recorder` (`Game.exe`, `C_recorder.h:507-684`).
#[derive(Clone, Debug)]
pub struct CutsceneRecorder {
    pub actors: Vec<ActorId>,
    pub recorded_actors: Vec<ActorId>,
    pub unknown_24: Vec<u32>,
    pub anims: Vec<Option<CutsceneAnim>>,
    pub camera: CutsceneCameraTrack,
    pub overlay: CutsceneOverlayTrack,
    pub speed_keys: CutsceneSpeedKeys,
    pub dabing: CutsceneTrack<CutsceneDabingItem>,
    pub anim_names: CutsceneAnimNames,
    pub recording: CutsceneRecording,
    pub subtitles: CutsceneTrack<CutsceneSubtitleItem>,
    pub programs: CutsceneEvents<CutsceneProgramItem>,
    pub sounds: CutsceneEvents<CutsceneSoundItem>,
    pub morphs: CutsceneTrack<CutsceneMorphItem>,
    pub state: u32,
    pub prev_state: i32,
    /// `true` mirrors `records_data == RECORDS_DATA_NONE` (`(uchar *)1`) before a recording file loads.
    pub records_data_none: bool,
    pub camera_placed: bool,
    pub camera_pos: Vec3,
    pub camera_rot: Quat,
    pub cur_time: i32,
    pub scaled_time: u32,
    pub time_speed: f32,
    pub closed: bool,
    pub speed_keys_on: bool,
    pub cutscene_play_ticks: i32,
    pub cutscene_show_start: i32,
    pub saved_placements: Option<Vec<CutscenePlacement>>,
    // The host can terminate playback without a subsequent RECUNLOAD.
    // Only RecLoadFull acquires a block. Partial playback must never wake it.
    entity_block_held: bool,
    pub entity_block_error: Option<String>,
    pub record_name_counters: RecordNameCounters,
    records_pool: Vec<Option<CutsceneRecords>>,
}

impl Default for CutsceneRecorder {
    fn default() -> Self {
        Self::new()
    }
}

impl CutsceneRecorder {
    /// `C_recorder::C_recorder` (`0x19cc40` / VA `0x59cc40`, `C_recorder.cpp:2056-2093`).
    ///
    /// Initializes the recorder in `CUTSCENE_STOPPED` with empty lists/tracks,
    /// `time_speed = 1.0`, `closed = true`, `speed_keys_on = true`, `records_data_none = true`,
    /// `programs.last = -1`, `sounds.last = -1`, and `morphs.next = u32::MAX` (`-1`).
    pub fn new() -> Self {
        let mut anim_names = CutsceneAnimNames::new();
        anim_names.reset();
        Self {
            actors: Vec::new(),
            recorded_actors: Vec::new(),
            unknown_24: Vec::new(),
            anims: Vec::new(),
            camera: CutsceneCameraTrack::default(),
            overlay: CutsceneOverlayTrack::default(),
            speed_keys: CutsceneSpeedKeys::default(),
            dabing: CutsceneTrack {
                items: Vec::new(),
                next: 0,
            },
            anim_names,
            recording: CutsceneRecording::default(),
            subtitles: CutsceneTrack {
                items: Vec::new(),
                next: 0,
            },
            programs: CutsceneEvents {
                items: Vec::new(),
                last: -1,
            },
            sounds: CutsceneEvents {
                items: Vec::new(),
                last: -1,
            },
            morphs: CutsceneTrack {
                items: Vec::new(),
                next: u32::MAX,
            },
            state: CUTSCENE_STOPPED,
            prev_state: CUTSCENE_IDLE as i32,
            records_data_none: true,
            camera_placed: false,
            camera_pos: [0.0, 0.0, 0.0],
            camera_rot: [0.0, 0.0, 0.0, 1.0],
            cur_time: 0,
            scaled_time: 0,
            time_speed: 1.0,
            closed: true,
            speed_keys_on: true,
            cutscene_play_ticks: 0,
            cutscene_show_start: 0,
            saved_placements: None,
            entity_block_held: false,
            entity_block_error: None,
            record_name_counters: RecordNameCounters::default(),
            records_pool: Vec::new(),
        }
    }

    /// `C_recorder::~C_recorder` (`0x19ce80` / VA `0x59ce80`, `C_recorder.h:696`).
    ///
    /// Destroys owned vectors, recording entries, animation names, tracks, and record buffers.
    pub fn destroy(&mut self) {
        self.recording.rec_actors.clear();
        self.recording.actors.clear();
        self.recording.data = None;
        self.anim_names.clear();
        self.anims.clear();
        self.unknown_24.clear();
        self.recorded_actors.clear();
        self.actors.clear();
        self.camera.keys.clear();
        self.camera.targets.clear();
        self.camera.cur_key = 0;
        self.camera.cur_target = 0;
        self.overlay.keys.clear();
        self.overlay.cur_key = 0;
        self.speed_keys.keys.clear();
        self.speed_keys.cur_key = 0;
        self.dabing.items.clear();
        self.dabing.next = 0;
        self.subtitles.items.clear();
        self.subtitles.next = 0;
        self.programs.items.clear();
        self.programs.last = -1;
        self.sounds.items.clear();
        self.sounds.last = -1;
        self.morphs.items.clear();
        self.morphs.next = 0;
        self.saved_placements = None;
        self.records_pool.clear();
        self.state = CUTSCENE_STOPPED;
        self.closed = true;
    }

    /// Borrows a `CutsceneRecords` object from the internal pool.
    pub fn records(&self, handle: RecordHandle) -> Option<&CutsceneRecords> {
        self.records_pool.get(handle).and_then(|slot| slot.as_ref())
    }

    /// Mutably borrows a `CutsceneRecords` object from the internal pool.
    pub fn records_mut(&mut self, handle: RecordHandle) -> Option<&mut CutsceneRecords> {
        self.records_pool
            .get_mut(handle)
            .and_then(|slot| slot.as_mut())
    }

    /// Inserts a `CutsceneRecords` into the pool, returning its handle.
    fn alloc_records(&mut self, rec: CutsceneRecords) -> Option<RecordHandle> {
        if let Some(pos) = self.records_pool.iter().position(|slot| slot.is_none()) {
            self.records_pool[pos] = Some(rec);
            return Some(pos);
        }
        if self.records_pool.len() >= MAX_CUTSCENE_ACTORS * 4 {
            return None;
        }
        if self.records_pool.try_reserve(1).is_err() {
            return None;
        }
        let handle = self.records_pool.len();
        self.records_pool.push(Some(rec));
        Some(handle)
    }

    /// `C_recorder::HasActor` helper (`GAME 0x5991e0`, `C_recorder.cpp:438-452`).
    pub fn has_actor(&self, actor: ActorId) -> bool {
        self.actors.contains(&actor) || self.recorded_actors.contains(&actor)
    }

    /// `C_recorder::CreateRecords` helper (`GAME 0x5987f0`, `C_recorder.cpp:137-184`).
    fn create_records_internal(
        &mut self,
        size1: i32,
        size2: i32,
        size3: i32,
        actor_type: i32,
    ) -> Option<RecordHandle> {
        if size1 < 0
            || size2 < 0
            || size3 < 0
            || size1 > MAX_RECORD_SIZE
            || size2 > MAX_RECORD_SIZE
            || size3 > MAX_RECORD_SIZE
        {
            return None;
        }
        let generated_name = match actor_type {
            ACTOR_ACTOR => {
                let n = self.record_name_counters.act;
                self.record_name_counters.act = n.saturating_add(1);
                format!("act{}", n)
            }
            ACTOR_DYN_OBJECT => {
                let n = self.record_name_counters.box_count;
                self.record_name_counters.box_count = n.saturating_add(1);
                format!("box{}", n)
            }
            ACTOR_CAR => {
                let n = self.record_name_counters.car;
                self.record_name_counters.car = n.saturating_add(1);
                format!("car{}", n)
            }
            ACTOR_PLAYER | ACTOR_HUMAN | ACTOR_ENTITY => {
                let n = self.record_name_counters.hum;
                self.record_name_counters.hum = n.saturating_add(1);
                format!("hum{}", n)
            }
            ACTOR_DROP_OUT => {
                let n = self.record_name_counters.drp;
                self.record_name_counters.drp = n.saturating_add(1);
                format!("drp{}", n)
            }
            _ => {
                let n = self.record_name_counters.unk;
                self.record_name_counters.unk = n.saturating_add(1);
                format!("unk{}", n)
            }
        };
        let mut name_buf: FixedName36 = [0u8; 36];
        encode_c_str(&mut name_buf, &generated_name);
        let rec = CutsceneRecords {
            cur: None,
            next: None,
            unknown_8: None,
            unknown_c: None,
            unknown_10: None,
            last_key_time: RECORDS_NO_KEY,
            block_data: Vec::new(),
            name: name_buf,
            record_sizes: [CUTSCENE_RECORD_HEADER_SIZE as i32, size1, size2, size3],
            ended: 0,
            actor: None,
        };
        self.alloc_records(rec)
    }

    // mafia-re 2a0d9f5 game/mission/C_recorder.cpp:1974. The native
    // release belongs to Close. In this host we also close the block at
    // end-of-playback, including skip, when no later unload is guaranteed.
    pub(crate) fn release_entity_block(&mut self, host: &mut impl CutsceneHost) {
        if std::mem::take(&mut self.entity_block_held) {
            if let Err(error) = host.entity_block(false, true) {
                self.entity_block_error.get_or_insert(error);
            }
        }
    }

    /// `C_recorder::SetState` helper (`GAME 0x5989a0`, `C_recorder.cpp:205-255`).
    pub fn set_state(&mut self, new_state: u32, host: &mut impl CutsceneHost) {
        self.prev_state = self.state as i32;
        self.state = new_state;
        match self.state {
            _ if self.prev_state == self.state as i32 => {}
            CUTSCENE_IDLE => {
                for &actor in &self.recorded_actors {
                    let flags = host.actor_flags(actor) & !ACTF_CUTSCENE;
                    host.set_actor_flags(actor, flags);
                    host.set_actor_cutscene_record(actor, false);
                    host.set_actor_cutscene_play(actor, false);
                }
                for &actor in &self.actors {
                    let flags = host.actor_flags(actor) & !ACTF_CUTSCENE;
                    host.set_actor_flags(actor, flags);
                    host.set_actor_cutscene_play(actor, false);
                }
                self.closed = false;
            }
            CUTSCENE_PLAY => {
                for &actor in &self.recorded_actors {
                    let flags = host.actor_flags(actor) | ACTF_CUTSCENE;
                    host.set_actor_flags(actor, flags);
                    host.set_actor_cutscene_record(actor, false);
                    host.set_actor_cutscene_play(actor, true);
                }
                for &actor in &self.actors {
                    let flags = host.actor_flags(actor) | ACTF_CUTSCENE;
                    host.set_actor_flags(actor, flags);
                    host.set_actor_cutscene_play(actor, true);
                }
            }
            CUTSCENE_RECORD => {
                for &actor in &self.recorded_actors {
                    let flags = host.actor_flags(actor) & !ACTF_CUTSCENE;
                    host.set_actor_flags(actor, flags);
                    host.set_actor_cutscene_play(actor, false);
                    host.set_actor_cutscene_record(actor, true);
                }
                for &actor in &self.actors {
                    let flags = host.actor_flags(actor) | ACTF_CUTSCENE;
                    host.set_actor_flags(actor, flags);
                    host.set_actor_cutscene_play(actor, true);
                }
            }
            _ => {}
        }
        if matches!(new_state, CUTSCENE_IDLE | CUTSCENE_STOPPED) {
            if self.prev_state == CUTSCENE_PLAY as i32 {
                host.release_playback_visuals();
            }
            self.release_entity_block(host);
        }
    }

    /// `C_recorder::InterpolateCamera` (`0x1984e0` / VA `0x5984e0`, `C_recorder.cpp:75-96`).
    ///
    /// Computes the Hermite-interpolated camera position, roll, and FOV between `k1` and `k2`
    /// at timestamp `time`, easing the parameter with `ease(f, k1.ease_out, k2.ease_in)`.
    /// Leaves `out.time`, `out.key_time`, `out.flags`, tangents, and ease parameters untouched.
    pub fn interpolate_camera(
        &self,
        out: &mut CutsceneCameraKey,
        k1: &CutsceneCameraKey,
        k2: &CutsceneCameraKey,
        time: u32,
    ) {
        let dt = i64::from(k2.key_time) - i64::from(k1.key_time);
        let f = if dt != 0 {
            let num = i64::from(time) - i64::from(k1.key_time);
            sanitize_f32((num as f64 / dt as f64) as f32)
        } else {
            0.0
        };
        let s = ease(f, k1.ease_out, k2.ease_in);
        let s2 = s * s;
        let s3 = s2 * s;
        let h1 = 2.0 * s3 - 3.0 * s2 + 1.0;
        let h2 = 3.0 * s2 - 2.0 * s3;
        let h3 = s3 - 2.0 * s2 + s;
        let h4 = s3 - s2;
        for axis in 0..3 {
            let p1 = sanitize_f32(k1.pos[axis]);
            let p2 = sanitize_f32(k2.pos[axis]);
            let t1 = sanitize_f32(k1.tangent_out[axis]);
            let t2 = sanitize_f32(k2.tangent_in[axis]);
            out.pos[axis] = sanitize_f32(p1 * h1 + p2 * h2 + t1 * h3 + t2 * h4);
        }
        out.roll = sanitize_f32(sanitize_f32(k1.roll) * h1 + sanitize_f32(k2.roll) * h2);
        out.fov = sanitize_f32(sanitize_f32(k1.fov) * h1 + sanitize_f32(k2.fov) * h2);
    }

    /// `C_recorder::InterpolateTarget` (`0x198680` / VA `0x598680`, `C_recorder.cpp:100-117`).
    ///
    /// Computes the Hermite-interpolated camera target position between `k1` and `k2` at `time`.
    pub fn interpolate_target(
        &self,
        out: &mut CutsceneTargetKey,
        k1: &CutsceneTargetKey,
        k2: &CutsceneTargetKey,
        time: u32,
    ) {
        let dt = i64::from(k2.key_time) - i64::from(k1.key_time);
        let f = if dt != 0 {
            let num = i64::from(time) - i64::from(k1.key_time);
            sanitize_f32((num as f64 / dt as f64) as f32)
        } else {
            0.0
        };
        let s = ease(f, k1.ease_out, k2.ease_in);
        let s2 = s * s;
        let s3 = s2 * s;
        let h1 = 2.0 * s3 - 3.0 * s2 + 1.0;
        let h2 = 3.0 * s2 - 2.0 * s3;
        let h3 = s3 - 2.0 * s2 + s;
        let h4 = s3 - s2;
        for axis in 0..3 {
            let p1 = sanitize_f32(k1.pos[axis]);
            let p2 = sanitize_f32(k2.pos[axis]);
            let t1 = sanitize_f32(k1.tangent_out[axis]);
            let t2 = sanitize_f32(k2.tangent_in[axis]);
            out.pos[axis] = sanitize_f32(p1 * h1 + p2 * h2 + t1 * h3 + t2 * h4);
        }
    }

    /// `C_recorder::AddActor` (`0x198db0` / VA `0x598db0`, `C_recorder.cpp:351-364`).
    ///
    /// Adds `actor` to the cutscene's played actors with newly created `CutsceneRecords`
    /// and a matching recording entry, unless already present in either list.
    pub fn add_actor(
        &mut self,
        actor: ActorId,
        size1: i32,
        size2: i32,
        size3: i32,
        host: &mut impl CutsceneHost,
    ) -> Option<ActorId> {
        if !self.has_actor(actor) {
            if self.actors.len() >= MAX_CUTSCENE_ACTORS
                || self.recording.actors.len() >= MAX_CUTSCENE_ACTORS
            {
                return None;
            }
            let actor_type = host.actor_type(actor)?;
            let handle = self.create_records_internal(size1, size2, size3, actor_type)?;
            if let Some(rec) = self.records_mut(handle) {
                rec.actor = Some(actor);
            }
            host.set_actor_records_handle(actor, Some(handle));
            let flags = host.actor_flags(actor) | ACTF_CUTSCENE;
            host.set_actor_flags(actor, flags);
            if self.actors.try_reserve(1).is_err() {
                return None;
            }
            self.actors.push(actor);

            let rec_name = self.records(handle).map(|r| r.name).unwrap_or([0u8; 36]);
            let mut frame_name_buf: FixedName36 = [0u8; 36];
            if let Some(fname) = host.actor_frame_name(actor) {
                encode_c_str(&mut frame_name_buf, &fname);
            }
            if self.recording.actors.try_reserve(1).is_ok() {
                self.recording.actors.push(CutsceneActorEntry {
                    in_data: false,
                    actor_type,
                    frame_name: frame_name_buf,
                    name: rec_name,
                    actor: Some(actor),
                    records: Some(handle),
                });
            }
        }
        Some(actor)
    }

    /// `C_recorder::AddPlayedActor` (`0x198fb0` / VA `0x598fb0`, `C_recorder.cpp:369-380`).
    ///
    /// Adds `actor` to the played actors list without records and enables cutscene playback flags.
    pub fn add_played_actor(
        &mut self,
        actor: ActorId,
        host: &mut impl CutsceneHost,
    ) -> Option<ActorId> {
        if !self.has_actor(actor) {
            if self.actors.len() >= MAX_CUTSCENE_ACTORS {
                return None;
            }
            if self.actors.try_reserve(1).is_err() {
                return None;
            }
            self.actors.push(actor);
            host.set_actor_records_handle(actor, None);
            let flags = host.actor_flags(actor) | ACTF_CUTSCENE;
            host.set_actor_flags(actor, flags);
            host.set_actor_cutscene_play(actor, true);
            host.set_actor_cutscene_record(actor, false);
        }
        Some(actor)
    }

    /// `C_recorder::SetActorRecord` (`0x199240` / VA `0x599240`, `C_recorder.cpp:457-495`).
    ///
    /// Moves an actor between the played list and the recorded list and updates its cutscene flags.
    pub fn set_actor_record(&mut self, actor: ActorId, record: bool, host: &mut impl CutsceneHost) {
        if !self.has_actor(actor) {
            return;
        }
        if record {
            host.set_actor_cutscene_record(actor, true);
            let flags = host.actor_flags(actor) & !ACTF_CUTSCENE;
            host.set_actor_flags(actor, flags);
            if let Some(pos) = self.actors.iter().position(|&a| a == actor) {
                if self.recorded_actors.len() < MAX_CUTSCENE_ACTORS
                    && self.recorded_actors.try_reserve(1).is_ok()
                {
                    self.actors.remove(pos);
                    self.recorded_actors.push(actor);
                }
            }
        } else {
            host.set_actor_cutscene_record(actor, false);
            let flags = host.actor_flags(actor) | ACTF_CUTSCENE;
            host.set_actor_flags(actor, flags);
            if let Some(pos) = self.recorded_actors.iter().position(|&a| a == actor) {
                if self.actors.len() < MAX_CUTSCENE_ACTORS && self.actors.try_reserve(1).is_ok() {
                    self.recorded_actors.remove(pos);
                    self.actors.push(actor);
                }
            }
        }
    }

    /// `C_recorder::GetActors` (`0x1993d0` / VA `0x5993d0`, `C_recorder.cpp:517-527`).
    ///
    /// Returns both lists' actors (`actors` followed by `recorded_actors`) in one vector.
    pub fn get_actors(&self) -> Vec<ActorId> {
        let total = self.actors.len().saturating_add(self.recorded_actors.len());
        let mut out = Vec::new();
        if out.try_reserve_exact(total).is_err() {
            return out;
        }
        out.extend_from_slice(&self.actors);
        out.extend_from_slice(&self.recorded_actors);
        out
    }

    /// Internal `C_cutscene_recording::Clear` helper (`C_recorder.cpp:2188-2199`).
    fn clear_recording(&mut self, host: &mut impl CutsceneHost) {
        let entries: Vec<(bool, Option<RecordHandle>, Option<ActorId>)> = self
            .recording
            .actors
            .iter()
            .map(|e| (e.in_data, e.records, e.actor))
            .collect();
        for (in_data, rec_handle, actor) in entries {
            if let Some(h) = rec_handle {
                if !in_data {
                    if let Some(rec) = self.records_mut(h) {
                        rec.reset();
                    }
                }
                if let Some(slot) = self.records_pool.get_mut(h) {
                    *slot = None;
                }
            }
            if let Some(a) = actor {
                if let Some(ah) = host.actor_records_handle(a) {
                    if let Some(rec) = self.records_mut(ah) {
                        rec.block_data.clear();
                    }
                    if let Some(slot) = self.records_pool.get_mut(ah) {
                        *slot = None;
                    }
                }
                host.set_actor_records_handle(a, None);
            }
        }
        self.recording.actors.clear();
        self.recording.release_data();
    }

    /// Internal `C_recorder::RemoveActor` helper (`C_recorder.cpp:383-405`).
    fn remove_actor_internal(
        &mut self,
        actor: ActorId,
        drop_records: bool,
        host: &mut impl CutsceneHost,
    ) -> bool {
        if let Some(pos) = self
            .recording
            .actors
            .iter()
            .position(|e| e.actor == Some(actor))
        {
            let entry = self.recording.actors.remove(pos);
            if drop_records {
                if let Some(h) = entry.records {
                    if !entry.in_data {
                        if let Some(rec) = self.records_mut(h) {
                            rec.reset();
                        }
                    }
                    if let Some(slot) = self.records_pool.get_mut(h) {
                        *slot = None;
                    }
                }
                host.set_actor_records_handle(actor, None);
            }
        }
        if drop_records {
            if let Some(h) = host.actor_records_handle(actor) {
                if let Some(slot) = self.records_pool.get_mut(h) {
                    *slot = None;
                }
                host.set_actor_records_handle(actor, None);
            }
        }
        if let Some(pos) = self.actors.iter().position(|&a| a == actor) {
            let flags = host.actor_flags(actor) & !ACTF_CUTSCENE;
            host.set_actor_flags(actor, flags);
            self.actors.remove(pos);
            return true;
        }
        if let Some(pos) = self.recorded_actors.iter().position(|&a| a == actor) {
            self.recorded_actors.remove(pos);
            return true;
        }
        false
    }

    /// Internal `C_recorder::RemoveActors` helper (`C_recorder.cpp:408-434`).
    fn remove_actors_internal(&mut self, host: &mut impl CutsceneHost) {
        if self.records_data_none {
            let played = self.actors.clone();
            for actor in played {
                self.remove_actor_internal(actor, true, host);
            }
            let recorded = self.recorded_actors.clone();
            for actor in recorded {
                self.remove_actor_internal(actor, true, host);
            }
            self.clear_recording(host);
        } else {
            let played = self.actors.clone();
            for actor in played {
                if let Some(h) = host.actor_records_handle(actor) {
                    if let Some(slot) = self.records_pool.get_mut(h) {
                        *slot = None;
                    }
                }
                let flags = host.actor_flags(actor) & !ACTF_CUTSCENE;
                host.set_actor_flags(actor, flags);
                host.set_actor_records_handle(actor, None);
            }
            let recorded = self.recorded_actors.clone();
            for actor in recorded {
                if let Some(h) = host.actor_records_handle(actor) {
                    if let Some(slot) = self.records_pool.get_mut(h) {
                        *slot = None;
                    }
                }
                let flags = host.actor_flags(actor) & !ACTF_CUTSCENE;
                host.set_actor_flags(actor, flags);
                host.set_actor_records_handle(actor, None);
            }
            self.actors.clear();
            self.recorded_actors.clear();
            self.clear_recording(host);
        }
        self.records_pool.clear();
    }

    /// Internal `C_cutscene_recording::AddEntry` helper (`C_recorder.cpp:2271-2308`).
    #[allow(clippy::too_many_arguments)]
    fn add_recording_entry(
        &mut self,
        add: bool,
        shared: bool,
        name: &str,
        actor: Option<ActorId>,
        rec_handle: RecordHandle,
        actor_type: i32,
        host: &mut impl CutsceneHost,
    ) {
        if !add {
            return;
        }
        if let Some(idx) = self.recording.find_actor_index(name) {
            let prev_in_data = self.recording.actors[idx].in_data;
            let prev_records = self.recording.actors[idx].records;
            if !prev_in_data && prev_records != Some(rec_handle) {
                if let Some(old_h) = prev_records {
                    if let Some(old_rec) = self.records_mut(old_h) {
                        old_rec.reset();
                    }
                }
            }
            self.recording.actors[idx].records = Some(rec_handle);
            self.recording.actors[idx].in_data = shared;
            self.recording.actors[idx].actor_type = actor_type;
            if let Some(bound_actor) = self.recording.actors[idx].actor {
                host.set_actor_records_handle(bound_actor, Some(rec_handle));
            }
        } else {
            if self.recording.actors.len() >= MAX_CUTSCENE_ACTORS
                || self.recording.actors.try_reserve(1).is_err()
            {
                return;
            }
            if let Some(act) = actor {
                self.add_played_actor(act, host);
            }
            let mut name_buf: FixedName36 = [0u8; 36];
            encode_c_str(&mut name_buf, name);
            let mut frame_buf: FixedName36 = [0u8; 36];
            encode_c_str(&mut frame_buf, "<NONE>");
            if let Some(act) = actor {
                if let Some(fname) = host.actor_frame_name(act) {
                    encode_c_str(&mut frame_buf, &fname);
                }
                host.set_actor_records_handle(act, Some(rec_handle));
            }
            self.recording.actors.push(CutsceneActorEntry {
                in_data: shared,
                actor_type,
                frame_name: frame_buf,
                name: name_buf,
                actor,
                records: Some(rec_handle),
            });
            if let Some(act) = actor {
                self.rewind_actor(act, host);
            }
        }
    }

    /// Internal `C_recorder::TickShow` helper (`C_recorder.cpp:2490-2509`).
    fn tick_show_internal(&self, time: i32, host: &mut impl CutsceneHost) {
        let Some(movie) = host.movie() else {
            return;
        };
        let diff = i64::from(time) - i64::from(self.cutscene_show_start);
        if diff <= 0 {
            movie.movie_stop();
        } else if self.state > CUTSCENE_IDLE && self.state <= CUTSCENE_STATE_3 {
            let pos_us = movie.movie_get_current_pos();
            let pos_ms = i64::from(pos_us / 1000);
            if (pos_ms - diff).abs() > 300 {
                let target_us = diff.saturating_mul(1000).clamp(0, i64::from(u32::MAX)) as u32;
                movie.movie_set_current_pos(target_us);
            }
            if movie.movie_get_event() {
                movie.movie_play();
            }
        } else {
            movie.movie_pause();
        }
    }

    /// Advances `cur_time` and `scaled_time` while in `CUTSCENE_PLAY`,
    /// evaluating `speed_keys` when enabled and non-empty.
    pub fn advance_time_ms(&mut self, dt_ms: u32) {
        if self.state != CUTSCENE_PLAY {
            return;
        }
        if self.speed_keys_on && !self.speed_keys.keys.is_empty() {
            let cur_t = self.cur_time.max(0) as u32;
            let last = self.speed_keys.keys.len() - 1;
            if self.speed_keys.cur_key > last {
                self.speed_keys.cur_key = last;
            }
            if self.speed_keys.keys[self.speed_keys.cur_key].time > cur_t {
                self.speed_keys.cur_key = 0;
            }
            while self.speed_keys.cur_key < last
                && self.speed_keys.keys[self.speed_keys.cur_key + 1].time <= cur_t
            {
                self.speed_keys.cur_key += 1;
            }
            let key = self.speed_keys.keys[self.speed_keys.cur_key];
            if key.time <= cur_t && key.speed.is_finite() {
                self.time_speed = key.speed.clamp(0.05, 8.0);
            }
        }
        self.time_speed = if self.time_speed.is_finite() {
            self.time_speed.clamp(0.05, 8.0)
        } else {
            1.0
        };
        let dt_i32 = dt_ms.min(i32::MAX as u32) as i32;
        self.cur_time = self.cur_time.saturating_add(dt_i32);
        let scaled_delta = ((dt_ms as f32) * self.time_speed).round().max(0.0) as u32;
        self.scaled_time = self.scaled_time.saturating_add(scaled_delta);
    }

    /// `C_recorder::Tick` (`0x199610` / VA `0x599610`, `C_recorder.cpp:535-882`).
    ///
    /// Advances camera/target spline interpolation (stopping on `CUTSCENE_END_FOV`),
    /// overlay fade/texture track, program & sound event tracks, actor playback/recording
    /// by state, dubbing/subtitle/morph tracks, movie sync, and dubbing frame update.
    pub fn tick(&mut self, time: u32, host: &mut impl CutsceneHost) {
        if self.state == CUTSCENE_STOPPED {
            return;
        }
        if self.cutscene_play_ticks > 0 {
            self.cutscene_play_ticks -= 1;
        }

        let cur_t = i64::from(self.cur_time);
        let cur_t_u32 = self.cur_time.max(0) as u32;

        // 1. Camera & target track interpolation.
        if self.state != CUTSCENE_IDLE
            && self.state != CUTSCENE_RECORD
            && !self.camera.keys.is_empty()
            && !self.camera.targets.is_empty()
        {
            self.closed = false;
            let key_count = self.camera.keys.len();
            let key_last = key_count - 1;
            let cam_key = if i64::from(self.camera.keys[0].time) >= cur_t {
                self.camera.cur_key = 0;
                let k = self.camera.keys[0];
                if (k.fov - CUTSCENE_END_FOV).abs() == 0.0 {
                    self.set_state(CUTSCENE_IDLE, host);
                    return;
                }
                k
            } else if i64::from(self.camera.keys[key_last].time) <= cur_t {
                self.camera.cur_key = key_last;
                let k = self.camera.keys[key_last];
                if (k.fov - CUTSCENE_END_FOV).abs() == 0.0 {
                    self.set_state(CUTSCENE_IDLE, host);
                    return;
                }
                k
            } else {
                let start_idx = self.camera.cur_key.min(key_last);
                let mut next = start_idx;
                for i in start_idx..key_count {
                    let ki = self.camera.keys[i];
                    if (ki.fov - CUTSCENE_END_FOV).abs() == 0.0 && i64::from(ki.time) <= cur_t {
                        self.set_state(CUTSCENE_IDLE, host);
                        return;
                    }
                    if (ki.flags & (CUTKEYF_UNKNOWN_1 | CUTKEYF_UNKNOWN_2)) != 0
                        && i64::from(ki.time) <= cur_t
                    {
                        self.camera.cur_key = i;
                        next = i;
                    }
                }
                let scan_start = self.camera.cur_key.min(key_last);
                for i in scan_start..key_count {
                    let ki = self.camera.keys[i];
                    if (ki.flags & (CUTKEYF_UNKNOWN_1 | CUTKEYF_UNKNOWN_2)) != 0
                        && i64::from(ki.time) > cur_t
                    {
                        next = i;
                        break;
                    }
                }
                let cur_idx = self.camera.cur_key.min(key_last);
                let from = if (self.camera.keys[cur_idx].flags & CUTKEYF_UNKNOWN_2) != 0 {
                    cur_idx.saturating_add(2).min(key_last)
                } else {
                    cur_idx
                };
                let to = if (self.camera.keys[next].flags & CUTKEYF_UNKNOWN_2) != 0 {
                    next.saturating_add(1).min(key_last)
                } else {
                    next
                };
                let k_from = self.camera.keys[from];
                let k_to = self.camera.keys[to];
                let mut interpolated = CutsceneCameraKey::default();
                self.interpolate_camera(&mut interpolated, &k_from, &k_to, cur_t_u32);
                interpolated
            };

            let target_count = self.camera.targets.len();
            let target_last = target_count - 1;
            let target_key = if i64::from(self.camera.targets[0].time) >= cur_t {
                self.camera.cur_target = 0;
                self.camera.targets[0]
            } else if i64::from(self.camera.targets[target_last].time) <= cur_t {
                self.camera.cur_target = target_last;
                self.camera.targets[target_last]
            } else {
                let start_idx = self.camera.cur_target.min(target_last);
                let mut next = start_idx;
                for i in start_idx..target_count {
                    let ti = self.camera.targets[i];
                    if (ti.flags & (CUTKEYF_UNKNOWN_1 | CUTKEYF_UNKNOWN_2)) != 0
                        && i64::from(ti.time) <= cur_t
                    {
                        self.camera.cur_target = i;
                        next = i;
                    }
                }
                let scan_start = self.camera.cur_target.min(target_last);
                for i in scan_start..target_count {
                    let ti = self.camera.targets[i];
                    if (ti.flags & (CUTKEYF_UNKNOWN_1 | CUTKEYF_UNKNOWN_2)) != 0
                        && i64::from(ti.time) > cur_t
                    {
                        next = i;
                        break;
                    }
                }
                let cur_idx = self.camera.cur_target.min(target_last);
                let from = if (self.camera.targets[cur_idx].flags & CUTKEYF_UNKNOWN_2) != 0 {
                    cur_idx.saturating_add(2).min(target_last)
                } else {
                    cur_idx
                };
                let to = if (self.camera.targets[next].flags & CUTKEYF_UNKNOWN_2) != 0 {
                    next.saturating_add(1).min(target_last)
                } else {
                    next
                };
                let t_from = self.camera.targets[from];
                let t_to = self.camera.targets[to];
                let mut interpolated = CutsceneTargetKey::default();
                self.interpolate_target(&mut interpolated, &t_from, &t_to, cur_t_u32);
                interpolated
            };

            if !self.closed {
                let dir = vec3_normalize([
                    target_key.pos[0] - cam_key.pos[0],
                    target_key.pos[1] - cam_key.pos[1],
                    target_key.pos[2] - cam_key.pos[2],
                ]);
                host.apply_active_camera(
                    cam_key.pos,
                    dir,
                    sanitize_f32(cam_key.roll),
                    sanitize_f32(cam_key.fov),
                );
            }
        }

        // 2. Overlay track evaluation.
        if !self.overlay.keys.is_empty() {
            let mut fade = 0.0f32;
            let mut color = 0u32;
            let mut texture: Option<String> = None;
            let mut opaque = false;
            let first = self.overlay.keys[0].flags;
            let last = self.overlay.keys.len() - 1;
            let first_time = i64::from(first & OVERLAYF_TIME);
            if cur_t > first_time {
                if self.overlay.cur_key > last {
                    self.overlay.cur_key = last;
                }
                while self.overlay.cur_key < last
                    && i64::from(self.overlay.keys[self.overlay.cur_key + 1].flags & OVERLAYF_TIME)
                        <= cur_t
                {
                    self.overlay.cur_key += 1;
                }
                if self.overlay.cur_key < last {
                    let k = self.overlay.keys[self.overlay.cur_key];
                    let flags = k.flags;
                    if (flags & OVERLAYF_FULL) != 0 {
                        fade = 1.0;
                        color = k.color;
                        if (flags & OVERLAYF_TEXTURE) != 0 {
                            texture = Some(decode_c_str(&k.texture));
                        }
                        opaque = (flags & OVERLAYF_OPAQUE) != 0;
                    } else {
                        let mut fade_in = 0.0f32;
                        let mut fade_out = 0.0f32;
                        if (flags & OVERLAYF_FADE_OUT) != 0
                            && k.fade_out > 0.0
                            && k.fade_out.is_finite()
                        {
                            let dt = (cur_t - i64::from(flags & OVERLAYF_TIME)) as f32;
                            fade_out = 1.0 - dt / k.fade_out;
                        }
                        let k_next = self.overlay.keys[self.overlay.cur_key + 1];
                        let next_flags = k_next.flags;
                        if (next_flags & OVERLAYF_FADE_IN) != 0
                            && k_next.fade_in > 0.0
                            && k_next.fade_in.is_finite()
                        {
                            let dt = (i64::from(next_flags & OVERLAYF_TIME) - cur_t) as f32;
                            fade_in = 1.0 - dt / k_next.fade_in;
                        }
                        if fade_in > fade_out {
                            fade = fade_in;
                            color = k_next.color;
                            if (next_flags & OVERLAYF_TEXTURE) != 0 {
                                texture = Some(decode_c_str(&k_next.texture));
                            }
                        } else if fade_out > 0.0 {
                            fade = fade_out;
                            color = k.color;
                            if (flags & OVERLAYF_TEXTURE) != 0 {
                                texture = Some(decode_c_str(&k.texture));
                            }
                        }
                        if (flags & OVERLAYF_OPAQUE) != 0 {
                            opaque = true;
                            if (flags & OVERLAYF_TEXTURE) != 0 {
                                texture = Some(decode_c_str(&k.texture));
                            } else {
                                texture = None;
                            }
                        }
                    }
                } else {
                    let k = self.overlay.keys[self.overlay.cur_key];
                    let flags = k.flags;
                    let key_time = i64::from(flags & OVERLAYF_TIME);
                    if (flags & OVERLAYF_FULL) == 0 && cur_t < key_time {
                        if (flags & OVERLAYF_FADE_OUT) != 0
                            && k.fade_out > 0.0
                            && k.fade_out.is_finite()
                        {
                            color = k.color;
                            let dt = (cur_t - key_time) as f32;
                            fade = 1.0 - dt / k.fade_out;
                            if (flags & OVERLAYF_TEXTURE) != 0 {
                                texture = Some(decode_c_str(&k.texture));
                            }
                            opaque = (flags & OVERLAYF_OPAQUE) != 0;
                        }
                    } else {
                        fade = 1.0;
                        color = k.color;
                        if (flags & OVERLAYF_TEXTURE) != 0 {
                            texture = Some(decode_c_str(&k.texture));
                        }
                        opaque = (flags & OVERLAYF_OPAQUE) != 0;
                    }
                }
            } else if (first & OVERLAYF_FADE_IN) != 0
                && self.overlay.keys[0].fade_in > 0.0
                && self.overlay.keys[0].fade_in.is_finite()
            {
                let k0 = self.overlay.keys[0];
                color = k0.color;
                let dt = (first_time - cur_t) as f32;
                fade = 1.0 - dt / k0.fade_in;
                if (first & OVERLAYF_TEXTURE) != 0 {
                    texture = Some(decode_c_str(&k0.texture));
                }
                opaque = (first & OVERLAYF_OPAQUE) != 0;
            }
            if !fade.is_finite() || fade < 0.0 {
                fade = 0.0;
            }
            host.set_overlay_texture(texture.as_deref(), opaque, false);
            host.set_overlay_fade(fade, color);
        } else {
            host.set_overlay_texture(None, false, false);
            host.set_overlay_fade(0.0, 0);
        }

        self.tick_remaining_tracks(time, host);
    }

    /// Resume after returning the actor and scene leases for GlobalProgramRun.
    /// Keep the camera, clock and fade updates in the one-shot prefix.
    pub(crate) fn tick_remaining_tracks(&mut self, time: u32, host: &mut impl CutsceneHost) {
        let cur_t = i64::from(self.cur_time);
        // mafia-re 2a0d9f5 game/mission/C_recorder.cpp:750-762.
        // Game.exe RVA 0x199dc8-0x199dfd (REA ev_53e5c09384): advance
        // the cursor before each call, then reread it before the sound list.
        // 3. Global programs track.
        if !self.programs.items.is_empty() {
            let max_last = (self.programs.items.len() - 1) as i64;
            while i64::from(self.programs.last) < max_last {
                let next_idx = (i64::from(self.programs.last) + 1).max(0) as usize;
                if next_idx >= self.programs.items.len() {
                    break;
                }
                if i64::from(self.programs.items[next_idx].time) < cur_t {
                    self.programs.last = next_idx as i32;
                    let prog_name = self.programs.items[next_idx].name_str();
                    host.global_program_run(&prog_name);
                    if host.global_program_pending() {
                        return;
                    }
                } else {
                    break;
                }
            }
        }

        // 4. Sound frames track.
        if !self.sounds.items.is_empty() {
            let max_last = (self.sounds.items.len() - 1) as i64;
            while i64::from(self.sounds.last) < max_last {
                let next_idx = (i64::from(self.sounds.last) + 1).max(0) as usize;
                if next_idx >= self.sounds.items.len() {
                    break;
                }
                if i64::from(self.sounds.items[next_idx].time) < cur_t {
                    self.sounds.last = next_idx as i32;
                    let item = self.sounds.items[next_idx];
                    let frame_name = item.frame_name_str();
                    match item.mode {
                        CUTSCENE_SOUND_OFF => host.set_sound_frame_on(&frame_name, false),
                        CUTSCENE_SOUND_ON => host.set_sound_frame_on(&frame_name, true),
                        _ => {}
                    }
                } else {
                    break;
                }
            }
        }

        // 5. Actor playback / recording state machine.
        match self.state {
            CUTSCENE_PLAY => {
                if self.prev_state != CUTSCENE_PLAY as i32 {
                    for &actor in &self.recorded_actors {
                        host.set_actor_cutscene_play(actor, true);
                    }
                    for &actor in &self.actors {
                        host.set_actor_cutscene_play(actor, true);
                    }
                    let replay_time = self.scaled_time.saturating_add(time);
                    let mut i = 0;
                    while i < self.actors.len() {
                        let actor = self.actors[i];
                        self.replay_actor(actor, replay_time, host);
                        i += 1;
                    }
                    let mut j = 0;
                    while j < self.recorded_actors.len() {
                        let actor = self.recorded_actors[j];
                        self.replay_actor(actor, replay_time, host);
                        j += 1;
                    }
                } else {
                    let mut i = 0;
                    while i < self.actors.len() {
                        let actor = self.actors[i];
                        host.update_actor_cutscene_flags(actor);
                        self.play_actor(actor, time, host);
                        i += 1;
                    }
                    let mut j = 0;
                    while j < self.recorded_actors.len() {
                        let actor = self.recorded_actors[j];
                        host.update_actor_cutscene_flags(actor);
                        self.play_actor(actor, time, host);
                        j += 1;
                    }
                }
            }
            CUTSCENE_STATE_3 => {
                if self.prev_state != CUTSCENE_STATE_3 as i32 {
                    for &actor in &self.recorded_actors {
                        host.set_actor_cutscene_play(actor, true);
                    }
                    for &actor in &self.actors {
                        host.set_actor_cutscene_play(actor, true);
                    }
                }
                let mut i = 0;
                while i < self.actors.len() {
                    let actor = self.actors[i];
                    host.update_actor_cutscene_flags(actor);
                    self.play_actor(actor, time, host);
                    i += 1;
                }
                let mut j = 0;
                while j < self.recorded_actors.len() {
                    let actor = self.recorded_actors[j];
                    host.update_actor_cutscene_flags(actor);
                    self.play_actor(actor, time, host);
                    j += 1;
                }
            }
            CUTSCENE_RECORD => {
                if self.prev_state != CUTSCENE_RECORD as i32 {
                    for &actor in &self.recorded_actors {
                        host.set_actor_cutscene_play(actor, false);
                    }
                    for &actor in &self.actors {
                        host.set_actor_cutscene_play(actor, true);
                    }
                }
                let mut i = 0;
                while i < self.actors.len() {
                    let actor = self.actors[i];
                    host.update_actor_cutscene_flags(actor);
                    self.play_actor(actor, time, host);
                    i += 1;
                }
                let mut j = 0;
                while j < self.recorded_actors.len() {
                    let actor = self.recorded_actors[j];
                    host.update_actor_cutscene_flags(actor);
                    self.record_actor(actor, time, host);
                    j += 1;
                }
            }
            CUTSCENE_IDLE => {
                self.prev_state = self.state as i32;
                return;
            }
            _ => {}
        }

        self.prev_state = self.state as i32;

        // Partial `rec_load` cutscenes have no camera track (`CUTSCENE_END_FOV`);
        // transition cleanly to `CUTSCENE_IDLE` once all bound actors' active
        // records have reached their end so `RECWAITFOREND` terminates cleanly.
        if self.state == CUTSCENE_PLAY && self.camera.keys.is_empty() && !self.actors.is_empty() {
            let mut has_bound_records = false;
            let mut all_ended = true;
            for &actor in &self.actors {
                if let Some(handle) = host.actor_records_handle(actor) {
                    if let Some(rec) = self.records(handle) {
                        has_bound_records = true;
                        if rec.ended == 0 {
                            all_ended = false;
                            break;
                        }
                    }
                }
            }
            if has_bound_records && all_ended {
                self.set_state(CUTSCENE_IDLE, host);
            }
        }

        // 6. Dubbing, subtitles, and morphs tracks (one item per tick once scaled_time reaches it).
        let dabing_idx = self.dabing.next as usize;
        if dabing_idx < self.dabing.items.len() {
            let item = self.dabing.items[dabing_idx];
            if self.scaled_time >= item.time {
                host.dabing_cutscene(&item);
                self.dabing.next = self.dabing.next.saturating_add(1);
            }
        }

        let subtitle_idx = self.subtitles.next as usize;
        if subtitle_idx < self.subtitles.items.len() {
            let item = self.subtitles.items[subtitle_idx];
            if self.scaled_time >= item.time {
                host.subtitles_add_cutscene(&item);
                self.subtitles.next = self.subtitles.next.saturating_add(1);
            }
        }

        let morph_idx = self.morphs.next as usize;
        if morph_idx < self.morphs.items.len() {
            let item = self.morphs.items[morph_idx];
            if self.scaled_time >= item.time {
                host.dabing_cutscene_morph(&item, self.scaled_time);
                self.morphs.next = self.morphs.next.saturating_add(1);
            }
        }

        // 7. Movie sync and dubbing frame update.
        self.tick_show_internal(self.cur_time, host);
        host.dabing_update_frames();
    }

    /// `C_recorder::RewindActor` (`0x19a240` / VA `0x59a240`, `C_recorder.cpp:887-899`).
    ///
    /// Resets `cur`, `next`, `unknown_8`, and `unknown_10` to the first record after
    /// `RECORDS_BLOCK_HEADER` (or `None` without a block) and clears `ended`.
    pub fn rewind_actor(&mut self, actor: ActorId, host: &impl CutsceneHost) {
        let handle = match host.actor_records_handle(actor) {
            Some(h) => h,
            None => return,
        };
        if let Some(rec) = self.records_mut(handle) {
            let start = if rec.block_data.len() >= RECORDS_BLOCK_HEADER {
                Some(RECORDS_BLOCK_HEADER)
            } else {
                None
            };
            rec.cur = start;
            rec.unknown_8 = start;
            rec.unknown_10 = start;
            rec.next = start;
            rec.ended = 0;
        }
    }

    /// `C_recorder::PlayActor` (`0x19a2a0` / VA `0x59a2a0`, `C_recorder.cpp:905-931`).
    ///
    /// Advances `actor`'s record cursor up to `self.scaled_time`, invokes `PlayRecord` for
    /// each reached record and `PlayStep(time)` once, and marks `ended = 1` past `last_key_time`.
    pub fn play_actor(&mut self, actor: ActorId, time: u32, host: &mut impl CutsceneHost) {
        let handle = match host.actor_records_handle(actor) {
            Some(h) => h,
            None => return,
        };
        let ready = match self.records(handle) {
            Some(rec) => rec.has_first_block() && rec.cur.is_some() && rec.next.is_some(),
            None => false,
        };
        if !ready {
            return;
        }

        let scaled_t = i64::from(self.scaled_time);
        let mut iterations = 0usize;
        loop {
            if iterations >= MAX_RECORD_PLAY_ITERATIONS {
                break;
            }
            iterations += 1;

            let step_info = {
                let rec = match self.records_mut(handle) {
                    Some(r) => r,
                    None => return,
                };
                if rec.ended != 0 {
                    None
                } else if let Some(next_off) = rec.next {
                    let rec_time = read_i32_le(&rec.block_data, next_off);
                    let rec_type = read_i32_le(&rec.block_data, next_off.saturating_add(4));
                    match (rec_time, rec_type) {
                        (Some(rt), Some(rtype)) if scaled_t >= i64::from(rt) => {
                            rec.cur = Some(next_off);
                            let mut progressed = false;
                            let mut rec_size_usize = 0usize;
                            if (0..4).contains(&rtype) {
                                let rec_size = rec.record_sizes[rtype as usize];
                                if rec_size > 0 {
                                    rec_size_usize = rec_size as usize;
                                    if i64::from(rt) < i64::from(rec.last_key_time) {
                                        if let Some(advanced) = next_off.checked_add(rec_size_usize)
                                        {
                                            if advanced <= rec.block_data.len() {
                                                rec.next = Some(advanced);
                                                progressed = true;
                                            }
                                        }
                                    }
                                }
                            }
                            if (rtype & 2) != 0 {
                                rec.unknown_8 = rec.cur;
                                if (rtype & 3) != 0 {
                                    rec.unknown_10 = rec.cur;
                                }
                            }
                            let reached_last = i64::from(rt) >= i64::from(rec.last_key_time);
                            let end = next_off
                                .checked_add(rec_size_usize)
                                .unwrap_or(rec.block_data.len())
                                .min(rec.block_data.len());
                            Some((rt, rtype, next_off, end, reached_last, progressed))
                        }
                        _ => None,
                    }
                } else {
                    None
                }
            };

            match step_info {
                Some((rt, rtype, cur_off, end, reached_last, progressed)) => {
                    let bytes: &[u8] = self
                        .records(handle)
                        .and_then(|rec| {
                            if cur_off <= end && end <= rec.block_data.len() {
                                Some(&rec.block_data[cur_off..end])
                            } else {
                                None
                            }
                        })
                        .unwrap_or(&[]);
                    host.play_record_key(
                        actor,
                        self,
                        CutsceneRecordKey {
                            time: rt,
                            kind: rtype,
                            offset: cur_off,
                            bytes,
                        },
                    );
                    if reached_last || !progressed {
                        break;
                    }
                }
                None => break,
            }
        }

        if let Some(records) = self.records(handle) {
            host.play_record_step(actor, time, self, records);
        }

        if let Some(rec) = self.records_mut(handle) {
            if scaled_t >= i64::from(rec.last_key_time) {
                rec.ended = 1;
            }
        }
    }

    /// `C_recorder::ReplayActor` (`0x19a360` / VA `0x59a360`, `C_recorder.cpp:935-939`).
    ///
    /// Rewinds `actor`'s records to the start and plays them up to `self.scaled_time`.
    pub fn replay_actor(&mut self, actor: ActorId, time: u32, host: &mut impl CutsceneHost) {
        self.rewind_actor(actor, host);
        self.play_actor(actor, time, host);
    }

    /// `C_recorder::RecordActor` (`0x19a380` / VA `0x59a380`, `C_recorder.cpp:944-951`).
    ///
    /// Invokes `RecordKey(scaled_time)` on `actor`; if a key was recorded (`!= -1`),
    /// updates `last_key_time` and sets `cur = next`.
    pub fn record_actor(&mut self, actor: ActorId, _time: u32, host: &mut impl CutsceneHost) {
        if host.actor_record_key(actor, self.scaled_time) != -1 {
            let key_time = self.scaled_time.min(i32::MAX as u32) as i32;
            if let Some(handle) = host.actor_records_handle(actor) {
                if let Some(rec) = self.records_mut(handle) {
                    rec.last_key_time = key_time;
                    rec.cur = rec.next;
                }
            }
        }
    }

    /// Internal `C_recorder::CreateAnim` helper (`C_recorder.cpp:1638-1667`).
    fn create_anim_internal(
        &self,
        name: &str,
        load_tck: bool,
        host: &mut impl CutsceneHost,
    ) -> Option<CutsceneAnim> {
        let path = format!("anims\\{}", name);
        let anim_set = host.open_animation_set(&path, I3DANIMOP_LOOP)?;
        let mut tck = CutsceneTck::default();
        if load_tck {
            let tck_path = match path.find('.') {
                Some(dot) => format!("{}.tck", &path[..dot]),
                None => path,
            };
            if !self.load_tck(&tck_path, &mut tck, host) {
                tck.length = 0;
            }
        }
        Some(CutsceneAnim {
            anim_set: Some(anim_set),
            tck,
        })
    }

    /// Internal `C_recorder::CreateAnims` helper (`C_recorder.cpp:1777-1796`).
    fn create_anims_internal(&mut self, host: &mut impl CutsceneHost) -> bool {
        self.anims.clear();
        let count = self.anim_names.get_num_items().min(MAX_ANIMS);
        if self.anims.try_reserve_exact(count).is_err() {
            return false;
        }
        for i in 0..count {
            let anim = match self.anim_names.get_name(i as i32) {
                Some(name) => self.create_anim_internal(&name, true, host),
                None => None,
            };
            self.anims.push(anim);
        }
        true
    }

    /// `C_recorder::RecLoadFull` (`0x19a3c0` / VA `0x59a3c0`, `C_recorder.cpp:960-1128`).
    ///
    /// Loads a `.rep` cutscene recording file: header, animation names, actor record blocks,
    /// camera & target keys, speed/overlay/program/sound lists, and dubbing/subtitle/morph tracks;
    /// creates animations, saves door/human/entity placements, and switches into `CUTSCENE_PLAY`.
    pub fn rec_load_full(&mut self, name: &str, host: &mut impl CutsceneHost) -> bool {
        let bytes = match host.read_dta_file(name) {
            Some(b) => b,
            None => return false,
        };
        self.rec_load_full_bytes(&bytes, host)
    }

    // The session has already opened the recording to bind frame aliases.
    // Use those same bytes. An absent asset and a bad header both fail
    // (mafia-re 2a0d9f5 game/mission/C_recorder.cpp:960, Game.exe RVAs
    // 0x19a3f0, 0x19a409-0x19a41a, REA ev_3e6a713d49).
    pub(crate) fn rec_load_full_bytes(
        &mut self,
        bytes: &[u8],
        host: &mut impl CutsceneHost,
    ) -> bool {
        let header = match CutsceneFileHeader::from_bytes(bytes) {
            Some(h) if h.magic == CUTSCENE_FILE_MAGIC => h,
            _ => return false,
        };

        // Anti-OOM and integer-overflow validation before allocating buffers.
        let num_actors = header.num_actors as usize;
        let data_size = header.data_size as usize;
        let num_keys = header.num_keys as usize;
        let num_targets = header.num_targets as usize;
        let lists_size = header.lists_size as usize;
        let tracks_size = header.tracks_size as usize;

        if num_actors > MAX_CUTSCENE_ACTORS
            || data_size > MAX_RECORD_POOL_BYTES
            || num_keys > MAX_CAMERA_KEYS
            || num_targets > MAX_TARGET_KEYS
            || lists_size > MAX_LISTS_BYTES
            || tracks_size > MAX_TRACKS_BYTES
        {
            return false;
        }
        let entries_bytes = match num_actors.checked_mul(FILE_ACTOR_SIZE) {
            Some(v) => v,
            None => return false,
        };
        let cam_bytes = match num_keys.checked_mul(CAMERA_KEY_SIZE) {
            Some(v) => v,
            None => return false,
        };
        let target_bytes = match num_targets.checked_mul(TARGET_KEY_SIZE) {
            Some(v) => v,
            None => return false,
        };
        let keys_size = match cam_bytes.checked_add(target_bytes) {
            Some(v) => v,
            None => return false,
        };

        // A replacement may fail while parsing a later section. Retire the
        // old block before removing its bindings, including for direct users
        // of the recorder which do not go through the session wrapper.
        if self.entity_block_held {
            self.stop(host);
        }
        if self.entity_block_error.is_some() {
            return false;
        }
        self.release_anims(host);
        self.clear_recording(host);
        self.remove_actors_internal(host);

        let mut cursor = FILE_HEADER_SIZE;
        let names_consumed = match self
            .anim_names
            .load_from_bytes(bytes.get(cursor..).unwrap_or(&[]))
        {
            Some(n) => n,
            None => return false,
        };
        if usize::try_from(header.names_size).ok() != Some(names_consumed) {
            return false;
        }
        cursor = match cursor.checked_add(names_consumed) {
            Some(c) => c,
            None => return false,
        };

        // Verify remaining payload fits within file bytes.
        let remaining_needed = entries_bytes
            .checked_add(data_size)
            .and_then(|v| v.checked_add(keys_size))
            .and_then(|v| v.checked_add(lists_size))
            .and_then(|v| v.checked_add(tracks_size));
        let end_needed = match remaining_needed.and_then(|v| cursor.checked_add(v)) {
            Some(end) if end <= bytes.len() => end,
            _ => return false,
        };
        let _ = end_needed;

        // Parse actor descriptors.
        let mut entries = Vec::new();
        if entries.try_reserve_exact(num_actors).is_err() {
            return false;
        }
        for i in 0..num_actors {
            let off = cursor + i * FILE_ACTOR_SIZE;
            let entry = match CutsceneFileActor::from_bytes(&bytes[off..off + FILE_ACTOR_SIZE]) {
                Some(e) => e,
                None => return false,
            };
            entries.push(entry);
        }
        cursor += entries_bytes;

        // Copy records pool data.
        let mut records_data = Vec::new();
        if records_data.try_reserve_exact(data_size).is_err() {
            return false;
        }
        records_data.extend_from_slice(&bytes[cursor..cursor + data_size]);
        cursor += data_size;

        let keys_slice = &bytes[cursor..cursor + keys_size];
        cursor += keys_size;
        let lists_slice = &bytes[cursor..cursor + lists_size];
        cursor += lists_size;
        let tracks_slice = &bytes[cursor..cursor + tracks_size];

        self.records_data_none = false;
        let shared = self.recording.set_data(records_data.clone());
        let mission_actors = host.mission_actors();

        let mut data_offset = 0usize;
        for entry in &entries {
            let entry_size = entry.size as usize;
            let next_offset = match data_offset.checked_add(entry_size) {
                Some(end) if end <= records_data.len() => end,
                _ => return false,
            };
            let block_slice = &records_data[data_offset..next_offset];
            if !entry.has_first_key(block_slice) {
                return false;
            }
            let frame_str = decode_c_str(&entry.frame_name);
            let rec_name_str = decode_c_str(&entry.name);

            if frame_str == "<none>" {
                let mut block = Vec::new();
                if block.try_reserve_exact(block_slice.len()).is_err() {
                    return false;
                }
                block.extend_from_slice(block_slice);
                let rec = CutsceneRecords {
                    cur: None,
                    next: None,
                    unknown_8: None,
                    unknown_c: None,
                    unknown_10: None,
                    last_key_time: entry.last_key_time,
                    block_data: block,
                    name: entry.name,
                    record_sizes: entry.record_sizes,
                    ended: entry.ended,
                    actor: None,
                };
                if let Some(handle) = self.alloc_records(rec) {
                    self.add_recording_entry(
                        true,
                        shared,
                        &rec_name_str,
                        None,
                        handle,
                        entry.actor_type,
                        host,
                    );
                }
            } else {
                for &act in &mission_actors {
                    if host.actor_frame_name(act).as_deref() == Some(frame_str.as_str()) {
                        let mut block = Vec::new();
                        if block.try_reserve_exact(block_slice.len()).is_err() {
                            return false;
                        }
                        block.extend_from_slice(block_slice);
                        let rec = CutsceneRecords {
                            cur: None,
                            next: None,
                            unknown_8: None,
                            unknown_c: None,
                            unknown_10: None,
                            last_key_time: entry.last_key_time,
                            block_data: block,
                            name: entry.name,
                            record_sizes: entry.record_sizes,
                            ended: entry.ended,
                            actor: Some(act),
                        };
                        if let Some(handle) = self.alloc_records(rec) {
                            self.add_recording_entry(
                                true,
                                shared,
                                &rec_name_str,
                                Some(act),
                                handle,
                                entry.actor_type,
                                host,
                            );
                        }
                    }
                }
            }
            data_offset = next_offset;
        }

        // Parse camera & target keys.
        let mut parsed_cam_keys = Vec::new();
        if parsed_cam_keys.try_reserve_exact(num_keys).is_err() {
            return false;
        }
        for i in 0..num_keys {
            let off = i * CAMERA_KEY_SIZE;
            if let Some(k) = CutsceneCameraKey::from_bytes(&keys_slice[off..off + CAMERA_KEY_SIZE])
            {
                parsed_cam_keys.push(k);
            }
        }
        let mut parsed_targets = Vec::new();
        if parsed_targets.try_reserve_exact(num_targets).is_err() {
            return false;
        }
        for i in 0..num_targets {
            let off = cam_bytes + i * TARGET_KEY_SIZE;
            if let Some(t) = CutsceneTargetKey::from_bytes(&keys_slice[off..off + TARGET_KEY_SIZE])
            {
                parsed_targets.push(t);
            }
        }
        self.camera.keys = parsed_cam_keys;
        self.camera.targets = parsed_targets;
        self.camera.cur_key = 0;
        self.camera.cur_target = 0;

        // Parse lists (speed keys, overlay keys, programs, sounds).
        self.speed_keys.keys.clear();
        self.overlay.keys.clear();
        self.programs.items.clear();
        self.sounds.items.clear();
        if !lists_slice.is_empty() && self.load_event_lists(lists_slice).is_none() {
            return false;
        }
        self.programs.last = -1;
        self.sounds.last = -1;
        self.speed_keys.cur_key = 0;
        self.overlay.cur_key = 0;

        self.dabing.items.clear();
        self.dabing.next = 0;
        self.subtitles.items.clear();
        self.subtitles.next = 0;
        self.morphs.items.clear();
        self.morphs.next = 0;
        if tracks_size > 0 && self.load_tracks(tracks_slice).is_err() {
            return false;
        }
        if self.camera.keys.is_empty() {
            if self.actors.is_empty() {
                return false;
            }
        } else if self.camera.targets.is_empty() {
            return false;
        }

        self.create_anims_internal(host);
        self.cutscene_play_ticks = 5;
        self.scaled_time = 0;
        self.cur_time = 0;
        self.set_state(CUTSCENE_IDLE, host);
        self.set_state(CUTSCENE_PLAY, host);

        let mut placements = Vec::new();
        let _ = placements.try_reserve(self.actors.len());
        for &actor in &self.actors {
            if let Some(actor_type) = host.actor_type(actor) {
                let frame = host.actor_frame(actor).unwrap_or(0);
                match actor_type {
                    ACTOR_DOOR => {
                        let (pos, rot) = host.actor_frame_transform(actor);
                        placements.push(CutscenePlacement {
                            pos,
                            rot,
                            actor,
                            frame,
                        });
                    }
                    ACTOR_HUMAN | ACTOR_ENTITY => {
                        placements.push(CutscenePlacement {
                            pos: [0.0, 0.0, 0.0],
                            rot: [0.0, 0.0, 0.0, 1.0],
                            actor,
                            frame,
                        });
                        host.set_model_pose_blend(actor, 0.0);
                    }
                    _ => {}
                }
            }
        }
        self.saved_placements = Some(placements);

        // mafia-re 2a0d9f5 game/mission/C_recorder.cpp:1121. The two
        // true arguments precede the camera change (Game.exe RVA 0x19abc5,
        // REA ev_7ef1c392b9 / ev_778c4118d0). Keep the reached prefix
        // releasable if a frame, shadow or sound owner fails during a hide.
        self.entity_block_held = true;
        if let Err(error) = host.entity_block(true, true) {
            self.entity_block_error = Some(error);
            self.stop(host);
            return false;
        }
        host.set_active_camera_range(0.1, 300.0);
        host.subtitles_clear();
        host.indicators_add_flags(INDF_CUTSCENE);
        host.set_w_buffer(false);
        host.parhelia_set_center(true);
        true
    }

    /// A truncated list must fail the load. Dropping its events would let
    /// RECWAITFOREND succeed after skipping authored global programs.
    fn load_event_lists(&mut self, data: &[u8]) -> Option<()> {
        fn load<T>(
            input: &mut &[u8],
            bytes: usize,
            stride: usize,
            limit: usize,
            output: &mut Vec<T>,
            decode: fn(&[u8]) -> Option<T>,
        ) -> Option<()> {
            let (section, rest) = input.split_at_checked(bytes)?;
            if !bytes.is_multiple_of(stride) || bytes / stride > limit {
                return None;
            }
            output.try_reserve_exact(bytes / stride).ok()?;
            for row in section.chunks_exact(stride) {
                output.push(decode(row)?);
            }
            *input = rest;
            Some(())
        }

        let mut input = data.get(16..)?;
        load(
            &mut input,
            read_u32_le(data, 0)? as usize,
            SPEED_KEY_SIZE,
            MAX_SPEED_KEYS,
            &mut self.speed_keys.keys,
            CutsceneSpeedKey::from_bytes,
        )?;
        load(
            &mut input,
            read_u32_le(data, 4)? as usize,
            OVERLAY_KEY_SIZE,
            MAX_OVERLAY_KEYS,
            &mut self.overlay.keys,
            CutsceneOverlayKey::from_bytes,
        )?;
        load(
            &mut input,
            read_u32_le(data, 8)? as usize,
            PROGRAM_EVENT_SIZE,
            MAX_PROGRAM_EVENTS,
            &mut self.programs.items,
            CutsceneProgramItem::from_bytes,
        )?;
        load(
            &mut input,
            read_u32_le(data, 12)? as usize,
            SOUND_EVENT_SIZE,
            MAX_SOUND_EVENTS,
            &mut self.sounds.items,
            CutsceneSoundItem::from_bytes,
        )?;
        input.is_empty().then_some(())
    }

    /// `C_recorder::GetAnimByIndex` (`0x19bd80` / VA `0x59bd80`, `C_recorder.cpp:1670-1675`).
    ///
    /// Returns the cutscene animation at `index`, or `None` if out of range or unset.
    pub fn get_anim_by_index(&self, index: i32) -> Option<&CutsceneAnim> {
        if index < 0 {
            return None;
        }
        self.anims
            .get(index as usize)
            .and_then(|slot| slot.as_ref())
    }

    /// `C_recorder::LoadTCK` (`0x19bdf0` / VA `0x59bdf0`, `C_recorder.cpp:1694-1748`).
    ///
    /// Loads a `.tck` animation trajectory file (version `TCK_VERSION = 4`) into `tck`.
    /// Matches native behavior: returns `true` once the file opens (even on version mismatch),
    /// and `false` when the file cannot be opened or violates bounds/allocation limits.
    pub fn load_tck(&self, name: &str, tck: &mut CutsceneTck, host: &impl CutsceneHost) -> bool {
        let bytes = match host.read_tck_file(name) {
            Some(b) => b,
            None => return false,
        };
        let version = match read_i32_le(&bytes, 0) {
            Some(v) => v,
            None => return false,
        };
        if version != TCK_VERSION {
            return true;
        }
        let start_pos = match read_vec3_le(&bytes, 4) {
            Some(v) => v,
            None => return false,
        };
        let end_pos = match read_vec3_le(&bytes, 16) {
            Some(v) => v,
            None => return false,
        };
        let length = match read_u32_le(&bytes, 28) {
            Some(v) => v,
            None => return false,
        };
        let key_time = match read_i32_le(&bytes, 32) {
            Some(v) => v,
            None => return false,
        };
        let num_pos_i32 = match read_i32_le(&bytes, 36) {
            Some(v) if v >= 0 => v,
            _ => return false,
        };
        let num_pos = num_pos_i32 as usize;
        if num_pos > MAX_TCK_KEYS {
            return false;
        }
        let mut cursor = 40usize;
        let pos_bytes = match num_pos.checked_mul(12) {
            Some(b) => b,
            None => return false,
        };
        let dir_count_offset = match cursor.checked_add(pos_bytes) {
            Some(off) if off.checked_add(4).is_some_and(|e| e <= bytes.len()) => off,
            _ => return false,
        };
        let num_dir_i32 = match read_i32_le(&bytes, dir_count_offset) {
            Some(v) if v >= 0 => v,
            _ => return false,
        };
        let num_dir = num_dir_i32 as usize;
        if num_dir > MAX_TCK_KEYS {
            return false;
        }
        let dir_bytes = match num_dir.checked_mul(12) {
            Some(b) => b,
            None => return false,
        };
        let total_needed = match dir_count_offset
            .checked_add(4)
            .and_then(|o| o.checked_add(dir_bytes))
        {
            Some(end) if end <= bytes.len() => end,
            _ => return false,
        };
        let _ = total_needed;

        if tck.positions.try_reserve(num_pos).is_err() {
            return false;
        }
        if num_dir > 0 && tck.directions.try_reserve(num_dir).is_err() {
            return false;
        }

        tck.start_pos = start_pos;
        tck.end_pos = end_pos;
        tck.length = length;
        tck.key_time = key_time;

        for _ in 0..num_pos {
            if let Some(v) = read_vec3_le(&bytes, cursor) {
                tck.positions.push(v);
            }
            cursor += 12;
        }
        cursor += 4; // skip num_dir field already read
        if num_dir > 0 {
            tck.has_directions = true;
            for _ in 0..num_dir {
                if let Some(v) = read_vec3_le(&bytes, cursor) {
                    tck.directions.push(v);
                }
                cursor += 12;
            }
        } else {
            tck.has_directions = false;
        }
        true
    }

    /// `C_recorder::HasTCK` (`0x19c170` / VA `0x59c170`, `C_recorder.cpp:1753-1771`).
    ///
    /// Tests whether the animation name for `id` has a loadable `.tck` file
    /// (extension replaced with `.tck`, without prepending `anims\`).
    pub fn has_tck(&self, id: i32, host: &impl CutsceneHost) -> bool {
        let name = match self.get_anim_name(id) {
            Some(n) => n,
            None => return false,
        };
        if let Some(dot) = name.find('.') {
            let tck_path = format!("{}.tck", &name[..dot]);
            let mut temp = CutsceneTck::default();
            return self.load_tck(&tck_path, &mut temp, host);
        }
        false
    }

    /// `C_recorder::ReleaseAnims` (`0x19c4e0` / VA `0x59c4e0`, `C_recorder.cpp:1799-1811`).
    ///
    /// Releases every animation set in `self.anims` via `host` and clears the vector.
    pub fn release_anims(&mut self, host: &mut impl CutsceneHost) {
        for anim in self.anims.drain(..).flatten() {
            if let Some(anim_set) = anim.anim_set {
                host.release_animation_set(anim_set);
            }
        }
    }

    /// `C_recorder::AddAnimName` (`0x19c580` / VA `0x59c580`, `C_recorder.cpp:1814-1823`).
    ///
    /// Returns the existing ID for `name` if present, or allocates a new ID (`0x101+`)
    /// and inserts it into `anim_names`, returning `-1` on failure.
    pub fn add_anim_name(&mut self, name: &str) -> i32 {
        let id = self.anim_names.find_id(name);
        if id != -1 {
            return id;
        }
        let new_id = self.anim_names.new_id();
        if self.anim_names.add_item(new_id, name) {
            new_id
        } else {
            -1
        }
    }

    /// `C_recorder::GetAnimName` (`0x19c5c0` / VA `0x59c5c0`, `C_recorder.cpp:1833-1836`).
    ///
    /// Returns the animation name registered under `id`, if any.
    pub fn get_anim_name(&self, id: i32) -> Option<String> {
        self.anim_names.get_name(id)
    }

    /// `C_recorder::GetAnimValue` (`0x19c5d0` / VA `0x59c5d0`, `C_recorder.cpp:1839-1842`).
    ///
    /// Returns the associated integer value for animation `id` (or `0` if absent).
    pub fn get_anim_value(&self, id: i32) -> i32 {
        self.anim_names.get_value(id)
    }

    /// `C_recorder::SetAnimValue` (`0x19c5e0` / VA `0x59c5e0`, `C_recorder.cpp:1845-1848`).
    ///
    /// Updates the associated integer value for every animation entry matching `id`.
    pub fn set_anim_value(&mut self, id: i32, value: i32) {
        self.anim_names.set_value(id, value);
    }

    /// `C_recorder::RecAddActor` (`0x19c630` / VA `0x59c630`, `C_recorder.cpp:1875-1878, 2259-2265`).
    ///
    /// Queues a `(record_name, actor)` binding for the next `RecLoad` call.
    pub fn rec_add_actor(&mut self, name: &str, actor: Option<ActorId>) -> bool {
        if self.recording.rec_actors.len() >= MAX_CUTSCENE_ACTORS {
            return false;
        }
        if self.recording.rec_actors.try_reserve(1).is_err() {
            return false;
        }
        let mut name_buf: FixedName36 = [0u8; 36];
        encode_c_str(&mut name_buf, name);
        self.recording.rec_actors.push(CutsceneRecActor {
            name: name_buf,
            actor,
        });
        true
    }

    /// `C_recorder::RecLoad` (`0x19c640` / VA `0x59c640`, `C_recorder.cpp:1881-1884, 2331-2378`).
    ///
    /// Loads per-actor records for the bindings queued by `RecAddActor` from a `.rep` file
    /// (matching both record name and actor type), clears the queue, and enters `CUTSCENE_PLAY`.
    pub fn rec_load(&mut self, name: &str, host: &mut impl CutsceneHost) -> bool {
        let bytes = match host.read_dta_file(name) {
            Some(b) => b,
            None => return false,
        };
        self.rec_load_bytes(&bytes, host)
    }

    pub(crate) fn rec_load_bytes(&mut self, bytes: &[u8], host: &mut impl CutsceneHost) -> bool {
        let header = match CutsceneFileHeader::from_bytes(bytes) {
            Some(h) if h.magic == CUTSCENE_FILE_MAGIC => h,
            _ => return false,
        };
        if header.names_size < 0 {
            return false;
        }
        let num_actors = header.num_actors as usize;
        let data_size = header.data_size as usize;
        if num_actors > MAX_CUTSCENE_ACTORS || data_size > MAX_RECORD_POOL_BYTES {
            return false;
        }
        let entries_bytes = match num_actors.checked_mul(FILE_ACTOR_SIZE) {
            Some(v) => v,
            None => return false,
        };
        let entries_start = match FILE_HEADER_SIZE.checked_add(header.names_size as usize) {
            Some(v) => v,
            None => return false,
        };
        let data_start = match entries_start.checked_add(entries_bytes) {
            Some(v) => v,
            None => return false,
        };
        let data_end = match data_start.checked_add(data_size) {
            Some(end) if end <= bytes.len() => end,
            _ => return false,
        };

        let mut entries = Vec::new();
        if entries.try_reserve_exact(num_actors).is_err() {
            return false;
        }
        for i in 0..num_actors {
            let off = entries_start + i * FILE_ACTOR_SIZE;
            if let Some(entry) = CutsceneFileActor::from_bytes(&bytes[off..off + FILE_ACTOR_SIZE]) {
                entries.push(entry);
            } else {
                return false;
            }
        }
        let file_data = &bytes[data_start..data_end];

        // mafia-re 2a0d9f5 game/mission/C_recorder.cpp:2331-2377.
        // RECLOAD may add actor records to a running RECLOADFULL. It never
        // closes that camera, releases the hidden entities or seeks it.
        let extending = self.state == CUTSCENE_PLAY;
        if self.entity_block_error.is_some() {
            return false;
        }
        let queued = self.recording.rec_actors.clone();
        let mut bound = false;
        for ra in &queued {
            let ra_name = decode_c_str(&ra.name);
            let ra_actor = match ra.actor {
                Some(a) => a,
                None => continue,
            };
            let ra_type = match host.actor_type(ra_actor) {
                Some(t) => t,
                None => continue,
            };
            for fa in &entries {
                if decode_c_str(&fa.name) == ra_name && fa.actor_type == ra_type {
                    let fa_off = fa.offset as usize;
                    let fa_size = fa.size as usize;
                    let fa_end = match fa_off.checked_add(fa_size) {
                        Some(end) if end <= file_data.len() => end,
                        _ => return false,
                    };
                    if !fa.has_first_key(&file_data[fa_off..fa_end]) {
                        return false;
                    }
                    let mut block = Vec::new();
                    if block.try_reserve_exact(fa_size).is_err() {
                        return false;
                    }
                    block.extend_from_slice(&file_data[fa_off..fa_end]);
                    let rec = CutsceneRecords {
                        cur: None,
                        next: None,
                        unknown_8: None,
                        unknown_c: None,
                        unknown_10: None,
                        last_key_time: fa.last_key_time,
                        block_data: block,
                        name: fa.name,
                        record_sizes: fa.record_sizes,
                        ended: fa.ended,
                        actor: Some(ra_actor),
                    };
                    let Some(handle) = self.alloc_records(rec) else {
                        return false;
                    };
                    self.add_recording_entry(
                        true,
                        false,
                        &ra_name,
                        Some(ra_actor),
                        handle,
                        fa.actor_type,
                        host,
                    );
                    // AddEntry keeps an existing named entry's actor, even
                    // when the requested actor differs (same file:2271-2308).
                    let owner = self
                        .recording
                        .find_actor_index(&ra_name)
                        .and_then(|index| self.recording.actors[index].actor);
                    bound |= owner.is_some_and(|actor| {
                        self.has_actor(actor) && host.actor_records_handle(actor) == Some(handle)
                    });
                }
            }
        }

        self.recording.rec_clear();
        if !bound {
            return false;
        }
        if !extending {
            self.cur_time = 0;
            self.scaled_time = 0;
            self.time_speed = 1.0;
            self.closed = false;
            self.set_state(CUTSCENE_IDLE, host);
        }
        self.set_state(CUTSCENE_PLAY, host);
        true
    }

    /// `C_recorder::DetachActor` (`0x19c650` / VA `0x59c650`, `C_recorder.cpp:1887-1890, 2382-2392`).
    ///
    /// Detaches `actor` from every matching recording entry, marking its `frame_name` `"<NONE>"`.
    pub fn detach_actor(&mut self, actor: ActorId) {
        for entry in &mut self.recording.actors {
            if entry.actor == Some(actor) {
                encode_c_str(&mut entry.frame_name, "<NONE>");
                entry.actor = None;
            }
        }
    }

    /// `C_recorder::AttachActor` (`0x19c660` / VA `0x59c660`, `C_recorder.cpp:1893-1897, 2397-2407`).
    ///
    /// Attaches `actor` to the recording entry named `name` when its type matches, adds it
    /// to played actors, binds its records, and rewinds the actor's playback cursor.
    pub fn attach_actor(
        &mut self,
        actor: ActorId,
        name: &str,
        host: &mut impl CutsceneHost,
    ) -> bool {
        let mut attached = false;
        if let Some(actor_type) = host.actor_type(actor) {
            if let Some(idx) = self.recording.find_actor_index(name) {
                if self.recording.actors[idx].actor_type == actor_type {
                    if let Some(fname) = host.actor_frame_name(actor) {
                        encode_c_str(&mut self.recording.actors[idx].frame_name, &fname);
                    }
                    self.recording.actors[idx].actor = Some(actor);
                    let records_handle = self.recording.actors[idx].records;
                    self.add_played_actor(actor, host);
                    host.set_actor_records_handle(actor, records_handle);
                    if let Some(h) = records_handle {
                        if let Some(rec) = self.records_mut(h) {
                            rec.actor = Some(actor);
                        }
                    }
                    attached = true;
                }
            }
        }
        self.rewind_actor(actor, host);
        attached
    }

    /// `C_recorder::SaveTracks` (`0x19c9c0` / VA `0x59c9c0`, `C_recorder.cpp:1984-2006`).
    ///
    /// Serializes the dubbing, subtitles, and morphs tracks into `buf` in native wire layout,
    /// returning the number of bytes written.
    pub fn save_tracks(&self, buf: &mut [u8]) -> Result<usize, CutsceneTrackError> {
        let needed = self.get_tracks_size();
        if buf.len() < needed {
            return Err(CutsceneTrackError::BufferTooSmall);
        }
        let num_dabing =
            u32::try_from(self.dabing.items.len()).map_err(|_| CutsceneTrackError::SizeOverflow)?;
        let num_subtitles = u32::try_from(self.subtitles.items.len())
            .map_err(|_| CutsceneTrackError::SizeOverflow)?;
        let num_morphs =
            u32::try_from(self.morphs.items.len()).map_err(|_| CutsceneTrackError::SizeOverflow)?;

        buf[0..4].copy_from_slice(&num_dabing.to_le_bytes());
        buf[4..8].copy_from_slice(&num_subtitles.to_le_bytes());
        buf[8..12].copy_from_slice(&num_morphs.to_le_bytes());

        let mut pos = TRACKS_HEAD_SIZE;
        for item in &self.dabing.items {
            item.write_bytes(&mut buf[pos..pos + DABING_ITEM_SIZE]);
            pos += DABING_ITEM_SIZE;
        }
        for item in &self.subtitles.items {
            item.write_bytes(&mut buf[pos..pos + SUBTITLE_ITEM_SIZE]);
            pos += SUBTITLE_ITEM_SIZE;
        }
        for item in &self.morphs.items {
            item.write_bytes(&mut buf[pos..pos + MORPH_ITEM_SIZE]);
            pos += MORPH_ITEM_SIZE;
        }
        Ok(pos)
    }

    /// `C_recorder::LoadTracks` (`0x19ca90` / VA `0x59ca90`, `C_recorder.cpp:2009-2042`).
    ///
    /// Deserializes dubbing, subtitle, and morph tracks from `buf` and resets all track cursors to `0`.
    pub fn load_tracks(&mut self, buf: &[u8]) -> Result<(), CutsceneTrackError> {
        if buf.len() < TRACKS_HEAD_SIZE {
            return Err(CutsceneTrackError::BufferTooSmall);
        }
        let num_dabing = read_u32_le(buf, 0).ok_or(CutsceneTrackError::BufferTooSmall)? as usize;
        let num_subtitles = read_u32_le(buf, 4).ok_or(CutsceneTrackError::BufferTooSmall)? as usize;
        let num_morphs = read_u32_le(buf, 8).ok_or(CutsceneTrackError::BufferTooSmall)? as usize;

        if num_dabing > MAX_TRACK_ITEMS
            || num_subtitles > MAX_TRACK_ITEMS
            || num_morphs > MAX_TRACK_ITEMS
        {
            return Err(CutsceneTrackError::CountExceedsLimit);
        }

        let dabing_bytes = num_dabing
            .checked_mul(DABING_ITEM_SIZE)
            .ok_or(CutsceneTrackError::SizeOverflow)?;
        let subtitle_bytes = num_subtitles
            .checked_mul(SUBTITLE_ITEM_SIZE)
            .ok_or(CutsceneTrackError::SizeOverflow)?;
        let morph_bytes = num_morphs
            .checked_mul(MORPH_ITEM_SIZE)
            .ok_or(CutsceneTrackError::SizeOverflow)?;
        let total = TRACKS_HEAD_SIZE
            .checked_add(dabing_bytes)
            .and_then(|v| v.checked_add(subtitle_bytes))
            .and_then(|v| v.checked_add(morph_bytes))
            .ok_or(CutsceneTrackError::SizeOverflow)?;
        if buf.len() < total {
            return Err(CutsceneTrackError::BufferTooSmall);
        }

        let mut dabing_items = Vec::new();
        dabing_items
            .try_reserve_exact(num_dabing)
            .map_err(|_| CutsceneTrackError::AllocationFailed)?;
        let mut subtitle_items = Vec::new();
        subtitle_items
            .try_reserve_exact(num_subtitles)
            .map_err(|_| CutsceneTrackError::AllocationFailed)?;
        let mut morph_items = Vec::new();
        morph_items
            .try_reserve_exact(num_morphs)
            .map_err(|_| CutsceneTrackError::AllocationFailed)?;

        let mut pos = TRACKS_HEAD_SIZE;
        for _ in 0..num_dabing {
            let item = CutsceneDabingItem::from_bytes(&buf[pos..pos + DABING_ITEM_SIZE])
                .ok_or(CutsceneTrackError::BufferTooSmall)?;
            dabing_items.push(item);
            pos += DABING_ITEM_SIZE;
        }
        for _ in 0..num_subtitles {
            let item = CutsceneSubtitleItem::from_bytes(&buf[pos..pos + SUBTITLE_ITEM_SIZE])
                .ok_or(CutsceneTrackError::BufferTooSmall)?;
            subtitle_items.push(item);
            pos += SUBTITLE_ITEM_SIZE;
        }
        for _ in 0..num_morphs {
            let item = CutsceneMorphItem::from_bytes(&buf[pos..pos + MORPH_ITEM_SIZE])
                .ok_or(CutsceneTrackError::BufferTooSmall)?;
            morph_items.push(item);
            pos += MORPH_ITEM_SIZE;
        }

        self.dabing.items = dabing_items;
        self.subtitles.items = subtitle_items;
        self.morphs.items = morph_items;
        self.dabing.next = 0;
        self.subtitles.next = 0;
        self.morphs.next = 0;
        Ok(())
    }

    /// `C_recorder::GetTracksSize` (`0x19cbf0` / VA `0x59cbf0`, `C_recorder.cpp:2045-2049`).
    ///
    /// Returns the total serialized byte size of the dubbing, subtitles, and morphs tracks.
    pub fn get_tracks_size(&self) -> usize {
        let dabing_bytes = self.dabing.items.len().saturating_mul(DABING_ITEM_SIZE);
        let subtitle_bytes = self
            .subtitles
            .items
            .len()
            .saturating_mul(SUBTITLE_ITEM_SIZE);
        let morph_bytes = self.morphs.items.len().saturating_mul(MORPH_ITEM_SIZE);
        TRACKS_HEAD_SIZE
            .saturating_add(dabing_bytes)
            .saturating_add(subtitle_bytes)
            .saturating_add(morph_bytes)
    }

    /// `C_recorder::Speak` (`0x19e140` / VA `0x59e140`, `C_recorder.cpp:2450-2455`).
    ///
    /// Stops `chanel`, binds `actor`'s frame as the channel's model, and triggers
    /// cutscene speech (`DABING_KIND_CUTSCENE`, with subtitles enabled).
    pub fn speak(&self, chanel: i32, actor: ActorId, speech: u32, host: &mut impl CutsceneHost) {
        host.dabing_stop(chanel);
        let frame = host.actor_frame(actor);
        host.dabing_set_model(chanel, frame);
        host.dabing_speak(chanel, speech, true, DABING_KIND_CUTSCENE);
    }

    /// `C_recorder::Stop` (`0x19e2a0` / VA `0x59e2a0`, `C_recorder.cpp:2512-2518`).
    ///
    /// Clears `cutscene_play_ticks`, transitions to `CUTSCENE_IDLE`, and ensures the
    /// mission skips at least 4 frames before presenting.
    pub fn stop(&mut self, host: &mut impl CutsceneHost) {
        self.cutscene_play_ticks = 0;
        self.set_state(CUTSCENE_IDLE, host);
        if host.get_skip_frames() < 4 {
            host.set_skip_frames(4);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[derive(Clone, Debug)]
    struct MockActor {
        actor_type: i32,
        frame: FrameId,
        frame_name: String,
        pos: Vec3,
        rot: Quat,
        flags: u32,
        cutscene_play: bool,
        cutscene_record: bool,
        update_flags_calls: u32,
        records: Option<RecordHandle>,
        pose_blend: f32,
        record_key_result: i32,
    }

    impl MockActor {
        fn new(actor_type: i32, frame: FrameId, frame_name: &str) -> Self {
            Self {
                actor_type,
                frame,
                frame_name: frame_name.to_string(),
                pos: [0.0, 0.0, 0.0],
                rot: [0.0, 0.0, 0.0, 1.0],
                flags: 0,
                cutscene_play: false,
                cutscene_record: false,
                update_flags_calls: 0,
                records: None,
                pose_blend: 1.0,
                record_key_result: 0,
            }
        }
    }

    #[derive(Default)]
    struct MockHost {
        actors: BTreeMap<ActorId, MockActor>,
        dta_files: BTreeMap<String, Vec<u8>>,
        tck_files: BTreeMap<String, Vec<u8>>,
        valid_anims: BTreeMap<String, AnimSetId>,
        released_anims: Vec<AnimSetId>,
        camera_updates: Vec<(Vec3, Vec3, f32, f32)>,
        camera_range: Option<(f32, f32)>,
        overlay_textures: Vec<(Option<String>, bool, bool)>,
        overlay_fades: Vec<(f32, u32)>,
        programs_run: Vec<String>,
        sound_toggles: Vec<(String, bool)>,
        play_records: Vec<(ActorId, u32, i32, i32, usize)>,
        play_steps: Vec<(ActorId, u32)>,
        record_keys: Vec<(ActorId, u32)>,
        dabing_events: Vec<CutsceneDabingItem>,
        subtitle_events: Vec<CutsceneSubtitleItem>,
        morph_events: Vec<(CutsceneMorphItem, u32)>,
        dabing_updates: u32,
        speak_log: Vec<(String, i32, u32)>,
        skip_frames: i32,
        entity_blocked: Option<(bool, bool)>,
        subtitles_cleared: u32,
        indicator_flags: u32,
        w_buffer: Option<bool>,
        parhelia_center: Option<bool>,
        movie_active: bool,
        movie_pos_us: u32,
        movie_event: bool,
        movie_ops: Vec<String>,
    }

    impl CutsceneHost for MockHost {
        fn mission_actors(&self) -> Vec<ActorId> {
            self.actors.keys().copied().collect()
        }
        fn actor_type(&self, actor: ActorId) -> Option<i32> {
            self.actors.get(&actor).map(|a| a.actor_type)
        }
        fn actor_frame(&self, actor: ActorId) -> Option<FrameId> {
            self.actors.get(&actor).map(|a| a.frame)
        }
        fn actor_frame_name(&self, actor: ActorId) -> Option<String> {
            self.actors.get(&actor).map(|a| a.frame_name.clone())
        }
        fn actor_frame_transform(&self, actor: ActorId) -> (Vec3, Quat) {
            self.actors
                .get(&actor)
                .map(|a| (a.pos, a.rot))
                .unwrap_or(([0.0; 3], [0.0, 0.0, 0.0, 1.0]))
        }
        fn actor_flags(&self, actor: ActorId) -> u32 {
            self.actors.get(&actor).map(|a| a.flags).unwrap_or(0)
        }
        fn set_actor_flags(&mut self, actor: ActorId, flags: u32) {
            if let Some(a) = self.actors.get_mut(&actor) {
                a.flags = flags;
            }
        }
        fn set_actor_cutscene_play(&mut self, actor: ActorId, on: bool) {
            if let Some(a) = self.actors.get_mut(&actor) {
                a.cutscene_play = on;
            }
        }
        fn set_actor_cutscene_record(&mut self, actor: ActorId, on: bool) {
            if let Some(a) = self.actors.get_mut(&actor) {
                a.cutscene_record = on;
            }
        }
        fn update_actor_cutscene_flags(&mut self, actor: ActorId) {
            if let Some(a) = self.actors.get_mut(&actor) {
                a.update_flags_calls += 1;
            }
        }
        fn actor_records_handle(&self, actor: ActorId) -> Option<RecordHandle> {
            self.actors.get(&actor).and_then(|a| a.records)
        }
        fn set_actor_records_handle(&mut self, actor: ActorId, handle: Option<RecordHandle>) {
            if let Some(a) = self.actors.get_mut(&actor) {
                a.records = handle;
            }
        }
        fn actor_play_record(
            &mut self,
            actor: ActorId,
            scaled_time: u32,
            record_time: i32,
            record_type: i32,
            record_offset: usize,
        ) {
            self.play_records
                .push((actor, scaled_time, record_time, record_type, record_offset));
        }
        fn actor_play_step(&mut self, actor: ActorId, time: u32) {
            self.play_steps.push((actor, time));
        }
        fn actor_record_key(&mut self, actor: ActorId, scaled_time: u32) -> i32 {
            self.record_keys.push((actor, scaled_time));
            self.actors
                .get(&actor)
                .map(|a| a.record_key_result)
                .unwrap_or(-1)
        }
        fn set_model_pose_blend(&mut self, actor: ActorId, weight: f32) {
            if let Some(a) = self.actors.get_mut(&actor) {
                a.pose_blend = weight;
            }
        }
        fn apply_active_camera(&mut self, pos: Vec3, dir: Vec3, roll: f32, fov: f32) {
            self.camera_updates.push((pos, dir, roll, fov));
        }
        fn set_active_camera_range(&mut self, near: f32, far: f32) {
            self.camera_range = Some((near, far));
        }
        fn set_overlay_texture(&mut self, texture: Option<&str>, opaque: bool, reload: bool) {
            self.overlay_textures
                .push((texture.map(ToString::to_string), opaque, reload));
        }
        fn set_overlay_fade(&mut self, fade: f32, color: u32) {
            self.overlay_fades.push((fade, color));
        }
        fn global_program_run(&mut self, name: &str) {
            self.programs_run.push(name.to_string());
        }
        fn set_sound_frame_on(&mut self, frame_name: &str, on: bool) {
            self.sound_toggles.push((frame_name.to_string(), on));
        }
        fn dabing_cutscene(&mut self, item: &CutsceneDabingItem) {
            self.dabing_events.push(*item);
        }
        fn subtitles_add_cutscene(&mut self, item: &CutsceneSubtitleItem) {
            self.subtitle_events.push(*item);
        }
        fn dabing_cutscene_morph(&mut self, item: &CutsceneMorphItem, scaled_time: u32) {
            self.morph_events.push((*item, scaled_time));
        }
        fn dabing_update_frames(&mut self) {
            self.dabing_updates += 1;
        }
        fn dabing_stop(&mut self, chanel: i32) {
            self.speak_log.push(("stop".to_string(), chanel, 0));
        }
        fn dabing_set_model(&mut self, chanel: i32, frame: Option<FrameId>) {
            self.speak_log
                .push(("model".to_string(), chanel, frame.unwrap_or(u32::MAX)));
        }
        fn dabing_speak(&mut self, chanel: i32, speech: u32, with_subtitle: bool, kind: u32) {
            assert!(with_subtitle);
            assert_eq!(kind, DABING_KIND_CUTSCENE);
            self.speak_log.push(("speak".to_string(), chanel, speech));
        }
        fn open_animation_set(&mut self, path: &str, options: u32) -> Option<AnimSetId> {
            assert_eq!(options, I3DANIMOP_LOOP);
            self.valid_anims.get(path).copied()
        }
        fn release_animation_set(&mut self, anim_set: AnimSetId) {
            self.released_anims.push(anim_set);
        }
        fn read_dta_file(&self, name: &str) -> Option<Vec<u8>> {
            self.dta_files.get(name).cloned()
        }
        fn read_tck_file(&self, name: &str) -> Option<Vec<u8>> {
            self.tck_files.get(name).cloned()
        }
        fn get_skip_frames(&self) -> i32 {
            self.skip_frames
        }
        fn set_skip_frames(&mut self, frames: i32) {
            self.skip_frames = frames;
        }
        fn entity_block(&mut self, block: bool, hide: bool) -> Result<(), String> {
            self.entity_blocked = Some((block, hide));
            Ok(())
        }
        fn subtitles_clear(&mut self) {
            self.subtitles_cleared += 1;
        }
        fn indicators_add_flags(&mut self, flags: u32) {
            self.indicator_flags |= flags;
        }
        fn set_w_buffer(&mut self, enabled: bool) {
            self.w_buffer = Some(enabled);
        }
        fn parhelia_set_center(&mut self, centered: bool) {
            self.parhelia_center = Some(centered);
        }
        fn movie(&mut self) -> Option<&mut dyn CutsceneMovie> {
            self.movie_active.then_some(self)
        }
    }

    impl CutsceneMovie for MockHost {
        fn movie_stop(&mut self) {
            self.movie_ops.push("stop".to_string());
        }
        fn movie_pause(&mut self) {
            self.movie_ops.push("pause".to_string());
        }
        fn movie_play(&mut self) {
            self.movie_ops.push("play".to_string());
        }
        fn movie_get_current_pos(&self) -> u32 {
            self.movie_pos_us
        }
        fn movie_set_current_pos(&mut self, pos_us: u32) {
            self.movie_pos_us = pos_us;
            self.movie_ops.push(format!("seek:{}", pos_us));
        }
        fn movie_get_event(&mut self) -> bool {
            self.movie_event
        }
    }

    fn build_record_block(records: &[(i32, i32, &[u8])]) -> Vec<u8> {
        let mut block = Vec::new();
        block.extend_from_slice(&0u32.to_le_bytes()); // next_block
        block.extend_from_slice(&0x0ff0u32.to_le_bytes()); // limit
        for &(time, rtype, payload) in records {
            block.extend_from_slice(&time.to_le_bytes());
            block.extend_from_slice(&rtype.to_le_bytes());
            block.extend_from_slice(payload);
        }
        block
    }

    fn build_tck_bytes(
        version: i32,
        start_pos: Vec3,
        end_pos: Vec3,
        length: u32,
        key_time: i32,
        positions: &[Vec3],
        directions: &[Vec3],
    ) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&version.to_le_bytes());
        for c in start_pos {
            out.extend_from_slice(&c.to_le_bytes());
        }
        for c in end_pos {
            out.extend_from_slice(&c.to_le_bytes());
        }
        out.extend_from_slice(&length.to_le_bytes());
        out.extend_from_slice(&key_time.to_le_bytes());
        out.extend_from_slice(&(positions.len() as i32).to_le_bytes());
        for p in positions {
            for c in *p {
                out.extend_from_slice(&c.to_le_bytes());
            }
        }
        out.extend_from_slice(&(directions.len() as i32).to_le_bytes());
        for d in directions {
            for c in *d {
                out.extend_from_slice(&c.to_le_bytes());
            }
        }
        out
    }

    type TestRepActorSpec<'a> = (&'a str, &'a str, RecordSizes, i32, i32, i32, Vec<u8>);

    #[allow(clippy::too_many_arguments)]
    fn build_rep_file(
        anim_names: &[(i32, &str)],
        actors: &[TestRepActorSpec<'_>],
        cam_keys: &[CutsceneCameraKey],
        target_keys: &[CutsceneTargetKey],
        speed_keys: &[CutsceneSpeedKey],
        overlay_keys: &[CutsceneOverlayKey],
        programs: &[CutsceneProgramItem],
        sounds: &[CutsceneSoundItem],
        tracks_buf: &[u8],
    ) -> Vec<u8> {
        let mut names_bytes = Vec::new();
        names_bytes.extend_from_slice(&(anim_names.len() as i32).to_le_bytes());
        names_bytes.extend_from_slice(&0x105i32.to_le_bytes());
        for &(id, name) in anim_names {
            names_bytes.extend_from_slice(&id.to_le_bytes());
            let mut nbuf = [0u8; 48];
            encode_c_str(&mut nbuf, name);
            names_bytes.extend_from_slice(&nbuf);
        }

        let mut actor_entries = Vec::new();
        let mut data_buf = Vec::new();
        for (frame_name, rec_name, sizes, ended, last_key_time, actor_type, block) in actors {
            let offset = data_buf.len() as u32;
            let size = block.len() as u32;
            data_buf.extend_from_slice(block);

            let mut fbuf = [0u8; 36];
            encode_c_str(&mut fbuf, frame_name);
            let mut rbuf = [0u8; 36];
            encode_c_str(&mut rbuf, rec_name);
            actor_entries.extend_from_slice(&fbuf);
            actor_entries.extend_from_slice(&rbuf);
            for s in sizes {
                actor_entries.extend_from_slice(&s.to_le_bytes());
            }
            actor_entries.extend_from_slice(&ended.to_le_bytes());
            actor_entries.extend_from_slice(&last_key_time.to_le_bytes());
            actor_entries.extend_from_slice(&actor_type.to_le_bytes());
            actor_entries.extend_from_slice(&size.to_le_bytes());
            actor_entries.extend_from_slice(&offset.to_le_bytes());
        }

        let mut keys_buf = Vec::new();
        for k in cam_keys {
            keys_buf.extend_from_slice(&k.time.to_le_bytes());
            keys_buf.extend_from_slice(&k.key_time.to_le_bytes());
            keys_buf.extend_from_slice(&k.flags.to_le_bytes());
            for c in k.pos {
                keys_buf.extend_from_slice(&c.to_le_bytes());
            }
            for c in k.tangent_out {
                keys_buf.extend_from_slice(&c.to_le_bytes());
            }
            for c in k.tangent_in {
                keys_buf.extend_from_slice(&c.to_le_bytes());
            }
            keys_buf.extend_from_slice(&k.roll.to_le_bytes());
            keys_buf.extend_from_slice(&k.fov.to_le_bytes());
            keys_buf.extend_from_slice(&k.ease_out.to_le_bytes());
            keys_buf.extend_from_slice(&k.ease_in.to_le_bytes());
        }
        for t in target_keys {
            keys_buf.extend_from_slice(&t.time.to_le_bytes());
            keys_buf.extend_from_slice(&t.key_time.to_le_bytes());
            keys_buf.extend_from_slice(&t.flags.to_le_bytes());
            for c in t.pos {
                keys_buf.extend_from_slice(&c.to_le_bytes());
            }
            for c in t.tangent_out {
                keys_buf.extend_from_slice(&c.to_le_bytes());
            }
            for c in t.tangent_in {
                keys_buf.extend_from_slice(&c.to_le_bytes());
            }
            keys_buf.extend_from_slice(&t.ease_out.to_le_bytes());
            keys_buf.extend_from_slice(&t.ease_in.to_le_bytes());
        }

        let speed_bytes_len = (speed_keys.len() * SPEED_KEY_SIZE) as u32;
        let overlay_bytes_len = (overlay_keys.len() * OVERLAY_KEY_SIZE) as u32;
        let program_bytes_len = (programs.len() * PROGRAM_EVENT_SIZE) as u32;
        let sound_bytes_len = (sounds.len() * SOUND_EVENT_SIZE) as u32;

        let mut lists_buf = Vec::new();
        lists_buf.extend_from_slice(&speed_bytes_len.to_le_bytes());
        lists_buf.extend_from_slice(&overlay_bytes_len.to_le_bytes());
        lists_buf.extend_from_slice(&program_bytes_len.to_le_bytes());
        lists_buf.extend_from_slice(&sound_bytes_len.to_le_bytes());
        for sk in speed_keys {
            lists_buf.extend_from_slice(&sk.time.to_le_bytes());
            lists_buf.extend_from_slice(&sk.scaled_time.to_le_bytes());
            lists_buf.extend_from_slice(&sk.speed.to_le_bytes());
        }
        for ok in overlay_keys {
            lists_buf.extend_from_slice(&ok.flags.to_le_bytes());
            lists_buf.extend_from_slice(&ok.fade_out.to_le_bytes());
            lists_buf.extend_from_slice(&ok.fade_in.to_le_bytes());
            lists_buf.extend_from_slice(&ok.color.to_le_bytes());
            lists_buf.extend_from_slice(&ok.texture);
        }
        for p in programs {
            lists_buf.extend_from_slice(&p.time.to_le_bytes());
            lists_buf.extend_from_slice(&p.name);
        }
        for s in sounds {
            lists_buf.extend_from_slice(&s.time.to_le_bytes());
            lists_buf.extend_from_slice(&s.mode.to_le_bytes());
            lists_buf.extend_from_slice(&s.frame_name);
        }

        let mut file = Vec::new();
        file.extend_from_slice(&CUTSCENE_FILE_MAGIC.to_le_bytes());
        file.extend_from_slice(&(names_bytes.len() as i32).to_le_bytes());
        file.extend_from_slice(&(data_buf.len() as u32).to_le_bytes());
        file.extend_from_slice(&(actors.len() as u32).to_le_bytes());
        file.extend_from_slice(&0i32.to_le_bytes()); // unknown_10
        file.extend_from_slice(&(cam_keys.len() as u32).to_le_bytes());
        file.extend_from_slice(&(target_keys.len() as u32).to_le_bytes());
        file.extend_from_slice(&(lists_buf.len() as u32).to_le_bytes());
        file.extend_from_slice(&(tracks_buf.len() as u32).to_le_bytes());
        for _ in 0..15 {
            file.extend_from_slice(&0i32.to_le_bytes());
        }
        assert_eq!(file.len(), FILE_HEADER_SIZE);
        file.extend_from_slice(&names_bytes);
        file.extend_from_slice(&actor_entries);
        file.extend_from_slice(&data_buf);
        file.extend_from_slice(&keys_buf);
        file.extend_from_slice(&lists_buf);
        file.extend_from_slice(tracks_buf);
        file
    }

    #[test]
    fn constructor_and_destroy_match_native_defaults() {
        let mut rec = CutsceneRecorder::new();
        assert_eq!(rec.state, CUTSCENE_STOPPED);
        assert_eq!(rec.prev_state, CUTSCENE_IDLE as i32);
        assert!(rec.actors.is_empty());
        assert!(rec.recorded_actors.is_empty());
        assert!(rec.anims.is_empty());
        assert_eq!(rec.programs.last, -1);
        assert_eq!(rec.sounds.last, -1);
        assert_eq!(rec.morphs.next, u32::MAX);
        assert_eq!(rec.cur_time, 0);
        assert_eq!(rec.scaled_time, 0);
        assert_eq!(rec.time_speed, 1.0);
        assert!(rec.closed);
        assert!(rec.speed_keys_on);
        assert!(rec.records_data_none);
        assert!(!rec.camera_placed);
        assert_eq!(rec.anim_names.last_id, ANIM_NAME_INITIAL_LAST_ID);

        rec.add_anim_name("walk.i3d");
        rec.destroy();
        assert!(rec.anim_names.items.is_empty());
        assert!(rec.actors.is_empty());
        assert_eq!(rec.state, CUTSCENE_STOPPED);
        assert!(rec.closed);
    }

    #[test]
    fn ease_and_camera_target_interpolation() {
        let rec = CutsceneRecorder::new();
        assert!((ease(0.5, 0.0, 0.0) - 0.5).abs() < 1e-6);
        assert!((ease(0.0, 0.25, 0.25) - 0.0).abs() < 1e-6);
        assert!((ease(1.0, 0.25, 0.25) - 1.0).abs() < 1e-6);
        assert!((ease(0.5, 0.5, 0.5) - 0.5).abs() < 1e-6);
        assert_eq!(ease(f32::NAN, 0.2, 0.2), 0.0);
        assert!((ease(0.5, 2.0, 2.0) - 0.5).abs() < 1e-6);

        let k1 = CutsceneCameraKey {
            time: 0,
            key_time: 1000,
            flags: CUTKEYF_UNKNOWN_1,
            pos: [0.0, 0.0, 0.0],
            tangent_out: [0.0, 4.0, 0.0],
            tangent_in: [0.0, 0.0, 0.0],
            roll: 0.0,
            fov: 60.0,
            ease_out: 0.0,
            ease_in: 0.0,
        };
        let k2 = CutsceneCameraKey {
            time: 2000,
            key_time: 2000,
            flags: CUTKEYF_UNKNOWN_1,
            pos: [10.0, 0.0, 0.0],
            tangent_out: [0.0, 0.0, 0.0],
            tangent_in: [0.0, -4.0, 0.0],
            roll: 1.0,
            fov: 80.0,
            ease_out: 0.0,
            ease_in: 0.0,
        };
        let mut out = CutsceneCameraKey {
            time: 999,
            flags: 0xaa,
            ..Default::default()
        };
        rec.interpolate_camera(&mut out, &k1, &k2, 1500);
        // At s = 0.5: h1 = 0.5, h2 = 0.5, h3 = 0.125, h4 = -0.125
        // x = 5.0, y = 4*0.125 + (-4)*(-0.125) = 1.0, roll = 0.5, fov = 70.0
        assert!((out.pos[0] - 5.0).abs() < 1e-5);
        assert!((out.pos[1] - 1.0).abs() < 1e-5);
        assert!((out.roll - 0.5).abs() < 1e-5);
        assert!((out.fov - 70.0).abs() < 1e-5);
        // Untouched fields stay preserved.
        assert_eq!(out.time, 999);
        assert_eq!(out.flags, 0xaa);

        // Zero-duration key_time guard (no division by zero).
        let mut out_eq = CutsceneCameraKey::default();
        rec.interpolate_camera(&mut out_eq, &k1, &k1, 1000);
        assert_eq!(out_eq.pos, k1.pos);
        assert_eq!(out_eq.fov, k1.fov);

        // Target interpolation.
        let t1 = CutsceneTargetKey {
            key_time: 100,
            pos: [0.0, 2.0, 0.0],
            tangent_out: [0.0, 0.0, 8.0],
            ..Default::default()
        };
        let t2 = CutsceneTargetKey {
            key_time: 300,
            pos: [4.0, 6.0, 0.0],
            tangent_in: [0.0, 0.0, -8.0],
            ..Default::default()
        };
        let mut tout = CutsceneTargetKey::default();
        rec.interpolate_target(&mut tout, &t1, &t2, 200);
        assert!((tout.pos[0] - 2.0).abs() < 1e-5);
        assert!((tout.pos[1] - 4.0).abs() < 1e-5);
        assert!((tout.pos[2] - 2.0).abs() < 1e-5);
    }

    #[test]
    fn actor_lists_record_toggle_and_get_actors() {
        let mut rec = CutsceneRecorder::new();
        let mut host = MockHost::default();
        host.actors
            .insert(1, MockActor::new(ACTOR_HUMAN, 101, "tommy"));
        host.actors
            .insert(2, MockActor::new(ACTOR_CAR, 102, "bolt"));
        host.actors
            .insert(3, MockActor::new(ACTOR_DOOR, 103, "door0"));

        assert_eq!(rec.add_actor(1, 16, 24, 32, &mut host), Some(1));
        assert_eq!(rec.add_actor(2, 16, 24, 32, &mut host), Some(2));
        // Re-adding returns existing actor without duplicating.
        assert_eq!(rec.add_actor(1, 16, 24, 32, &mut host), Some(1));
        assert_eq!(rec.add_played_actor(3, &mut host), Some(3));

        assert_eq!(rec.get_actors(), vec![1, 2, 3]);
        assert_eq!(host.actors[&1].flags & ACTF_CUTSCENE, ACTF_CUTSCENE);
        assert!(host.actors[&3].cutscene_play);
        assert!(!host.actors[&3].cutscene_record);
        assert!(host.actors[&3].records.is_none());

        let h1 = host.actors[&1].records.unwrap();
        assert_eq!(rec.records(h1).unwrap().name_str(), "hum0");
        assert_eq!(rec.records(h1).unwrap().record_sizes, [8, 16, 24, 32]);
        let h2 = host.actors[&2].records.unwrap();
        assert_eq!(rec.records(h2).unwrap().name_str(), "car0");

        // Move actor 1 into recorded_actors, then back.
        rec.set_actor_record(1, true, &mut host);
        assert_eq!(rec.actors, vec![2, 3]);
        assert_eq!(rec.recorded_actors, vec![1]);
        assert_eq!(host.actors[&1].flags & ACTF_CUTSCENE, 0);
        assert!(host.actors[&1].cutscene_record);
        assert_eq!(rec.get_actors(), vec![2, 3, 1]);

        rec.set_actor_record(1, false, &mut host);
        assert_eq!(rec.actors, vec![2, 3, 1]);
        assert!(rec.recorded_actors.is_empty());
        assert_eq!(host.actors[&1].flags & ACTF_CUTSCENE, ACTF_CUTSCENE);
        assert!(!host.actors[&1].cutscene_record);
    }

    #[test]
    fn rewind_play_replay_and_record_actor() {
        let mut rec = CutsceneRecorder::new();
        let mut host = MockHost::default();
        host.actors
            .insert(10, MockActor::new(ACTOR_HUMAN, 200, "paulie"));
        rec.add_actor(10, 12, 16, 20, &mut host).unwrap();
        let h = host.actors[&10].records.unwrap();

        // Populate 3 records: type 0 (8B) at t=100, type 2 (16B) at t=200, type 1 (12B) at t=300.
        let payload_t2 = [0u8; 8];
        let payload_t1 = [0u8; 4];
        let block =
            build_record_block(&[(100, 0, &[]), (200, 2, &payload_t2), (300, 1, &payload_t1)]);
        {
            let r = rec.records_mut(h).unwrap();
            r.block_data = block;
            r.last_key_time = 300;
        }

        rec.rewind_actor(10, &host);
        {
            let r = rec.records(h).unwrap();
            assert_eq!(r.cur, Some(8));
            assert_eq!(r.next, Some(8));
            assert_eq!(r.unknown_8, Some(8));
            assert_eq!(r.unknown_10, Some(8));
            assert_eq!(r.ended, 0);
        }

        // Play up to t=220: plays record at 100 and record at 200 (type 2 sets unknown_8/10).
        rec.scaled_time = 220;
        rec.play_actor(10, 16, &mut host);
        assert_eq!(host.play_records.len(), 2);
        assert_eq!(host.play_records[0], (10, 220, 100, 0, 8));
        assert_eq!(host.play_records[1], (10, 220, 200, 2, 16));
        assert_eq!(host.play_steps, vec![(10, 16)]);
        {
            let r = rec.records(h).unwrap();
            assert_eq!(r.unknown_8, Some(16));
            assert_eq!(r.unknown_10, Some(16));
            assert_eq!(r.ended, 0);
        }

        // Replay at t=350: rewinds and plays all 3 records, then marks ended = 1.
        host.play_records.clear();
        rec.scaled_time = 350;
        rec.replay_actor(10, 33, &mut host);
        assert_eq!(host.play_records.len(), 3);
        assert_eq!(rec.records(h).unwrap().ended, 1);

        // RecordActor updates last_key_time and cur = next when RecordKey != -1.
        rec.scaled_time = 500;
        rec.record_actor(10, 16, &mut host);
        assert_eq!(rec.records(h).unwrap().last_key_time, 500);
        assert_eq!(rec.records(h).unwrap().cur, rec.records(h).unwrap().next);

        // When RecordKey returns -1, last_key_time is unchanged.
        host.actors.get_mut(&10).unwrap().record_key_result = -1;
        rec.scaled_time = 900;
        rec.record_actor(10, 16, &mut host);
        assert_eq!(rec.records(h).unwrap().last_key_time, 500);
    }

    #[test]
    fn anim_names_tck_has_tck_get_by_index_and_release() {
        let mut rec = CutsceneRecorder::new();
        let mut host = MockHost::default();

        let id1 = rec.add_anim_name("hero_walk.i3d");
        let id2 = rec.add_anim_name("hero_run.i3d");
        assert_eq!(id1, 0x101);
        assert_eq!(id2, 0x102);
        // Duplicate returns existing ID.
        assert_eq!(rec.add_anim_name("hero_walk.i3d"), 0x101);

        assert_eq!(rec.get_anim_name(id1).as_deref(), Some("hero_walk.i3d"));
        assert_eq!(rec.get_anim_name(999), None);
        assert_eq!(rec.get_anim_value(id1), 0);
        rec.set_anim_value(id1, 42);
        assert_eq!(rec.get_anim_value(id1), 42);
        assert_eq!(rec.get_anim_value(id2), 0);

        // Valid TCK file for hero_walk.tck
        let tck_bytes = build_tck_bytes(
            TCK_VERSION,
            [0.0, 0.0, 0.0],
            [1.0, 2.0, 3.0],
            1200,
            40,
            &[[0.0, 0.0, 0.0], [0.5, 1.0, 1.5]],
            &[[0.0, 0.0, 1.0]],
        );
        host.tck_files
            .insert("hero_walk.tck".to_string(), tck_bytes.clone());
        host.tck_files
            .insert("anims\\hero_walk.tck".to_string(), tck_bytes);
        host.valid_anims
            .insert("anims\\hero_walk.i3d".to_string(), 77);

        let mut loaded = CutsceneTck::default();
        assert!(rec.load_tck("hero_walk.tck", &mut loaded, &host));
        assert_eq!(loaded.length, 1200);
        assert_eq!(loaded.key_time, 40);
        assert_eq!(loaded.positions.len(), 2);
        assert!(loaded.has_directions);
        assert_eq!(loaded.directions, vec![[0.0, 0.0, 1.0]]);

        assert!(rec.has_tck(id1, &host));
        assert!(!rec.has_tck(id2, &host));
        assert!(!rec.has_tck(999, &host));

        // Wrong version still returns true (native behavior) without modifying tck.
        host.tck_files.insert(
            "bad_ver.tck".to_string(),
            build_tck_bytes(99, [0.0; 3], [0.0; 3], 1, 1, &[], &[]),
        );
        let mut unchanged = CutsceneTck::default();
        assert!(rec.load_tck("bad_ver.tck", &mut unchanged, &host));
        assert_eq!(unchanged.length, 0);

        // GetAnimByIndex and ReleaseAnims.
        rec.anims.push(Some(CutsceneAnim {
            anim_set: Some(77),
            tck: loaded,
        }));
        rec.anims.push(None);
        assert_eq!(rec.get_anim_by_index(-1), None);
        assert_eq!(rec.get_anim_by_index(0).unwrap().anim_set, Some(77));
        assert_eq!(rec.get_anim_by_index(1), None);
        assert_eq!(rec.get_anim_by_index(2), None);

        rec.release_anims(&mut host);
        assert!(rec.anims.is_empty());
        assert_eq!(host.released_anims, vec![77]);
    }

    #[test]
    fn tracks_save_load_size_roundtrip_and_guards() {
        let mut rec = CutsceneRecorder::new();
        let mut frame24 = [0u8; 24];
        encode_c_str(&mut frame24, "tommy");
        rec.dabing.items.push(CutsceneDabingItem {
            time: 500,
            chanel: 1,
            speech: 1001,
            frame_name: frame24,
        });
        rec.subtitles.items.push(CutsceneSubtitleItem {
            time: 520,
            duration: 2000,
            text_id: 7200,
        });
        let mut frame32 = [0u8; 32];
        encode_c_str(&mut frame32, "tommy_face");
        rec.morphs.items.push(CutsceneMorphItem {
            time: 600,
            duration: 400,
            frame_name: frame32,
            level: [[10, 20], [30, 40]],
        });

        let expected_size =
            TRACKS_HEAD_SIZE + DABING_ITEM_SIZE + SUBTITLE_ITEM_SIZE + MORPH_ITEM_SIZE;
        assert_eq!(rec.get_tracks_size(), expected_size);

        let mut small = vec![0u8; expected_size - 1];
        assert_eq!(
            rec.save_tracks(&mut small),
            Err(CutsceneTrackError::BufferTooSmall)
        );

        let mut buf = vec![0u8; expected_size];
        assert_eq!(rec.save_tracks(&mut buf), Ok(expected_size));

        let mut rec2 = CutsceneRecorder::new();
        rec2.dabing.next = 9;
        rec2.subtitles.next = 9;
        rec2.morphs.next = 9;
        assert_eq!(rec2.load_tracks(&buf), Ok(()));
        assert_eq!(rec2.dabing.items, rec.dabing.items);
        assert_eq!(rec2.subtitles.items, rec.subtitles.items);
        assert_eq!(rec2.morphs.items, rec.morphs.items);
        assert_eq!(rec2.dabing.next, 0);
        assert_eq!(rec2.subtitles.next, 0);
        assert_eq!(rec2.morphs.next, 0);

        // OOM guard rejects absurd track counts.
        let mut malicious = vec![0u8; 12];
        malicious[0..4].copy_from_slice(&0xffff_ffffu32.to_le_bytes());
        assert_eq!(
            rec2.load_tracks(&malicious),
            Err(CutsceneTrackError::CountExceedsLimit)
        );
    }

    #[test]
    fn rec_load_full_tick_detach_attach_speak_and_stop() {
        let mut rec = CutsceneRecorder::new();
        let mut host = MockHost::default();

        let mut tommy = MockActor::new(ACTOR_HUMAN, 10, "tommy");
        tommy.pos = [1.0, 2.0, 3.0];
        host.actors.insert(1, tommy);

        let mut door = MockActor::new(ACTOR_DOOR, 11, "front_door");
        door.pos = [4.0, 5.0, 6.0];
        door.rot = [0.0, 0.707, 0.0, 0.707];
        host.actors.insert(2, door);

        host.actors
            .insert(3, MockActor::new(ACTOR_HUMAN, 12, "sam"));
        host.valid_anims
            .insert("anims\\cut_talk.i3d".to_string(), 55);

        let mut tracks_src = CutsceneRecorder::new();
        let mut dab_frame = [0u8; 24];
        encode_c_str(&mut dab_frame, "tommy");
        tracks_src.dabing.items.push(CutsceneDabingItem {
            time: 100,
            chanel: 0,
            speech: 5001,
            frame_name: dab_frame,
        });
        tracks_src.subtitles.items.push(CutsceneSubtitleItem {
            time: 100,
            duration: 1500,
            text_id: 9001,
        });
        let mut morph_frame = [0u8; 32];
        encode_c_str(&mut morph_frame, "tommy_head");
        tracks_src.morphs.items.push(CutsceneMorphItem {
            time: 100,
            duration: 300,
            frame_name: morph_frame,
            level: [[1, 2], [3, 4]],
        });
        let mut tracks_buf = vec![0u8; tracks_src.get_tracks_size()];
        tracks_src.save_tracks(&mut tracks_buf).unwrap();

        let tommy_block = build_record_block(&[(50, 0, &[]), (150, 0, &[])]);
        let door_block = build_record_block(&[(50, 0, &[])]);

        let cam_keys = vec![
            CutsceneCameraKey {
                time: 0,
                key_time: 0,
                flags: CUTKEYF_UNKNOWN_1,
                pos: [0.0, 1.0, 0.0],
                fov: 60.0,
                ..Default::default()
            },
            CutsceneCameraKey {
                time: 1000,
                key_time: 1000,
                flags: CUTKEYF_UNKNOWN_1,
                pos: [10.0, 1.0, 0.0],
                fov: 70.0,
                ..Default::default()
            },
            CutsceneCameraKey {
                time: 2000,
                key_time: 2000,
                flags: CUTKEYF_UNKNOWN_1,
                pos: [10.0, 1.0, 0.0],
                fov: CUTSCENE_END_FOV,
                ..Default::default()
            },
        ];
        let target_keys = vec![
            CutsceneTargetKey {
                time: 0,
                key_time: 0,
                flags: CUTKEYF_UNKNOWN_1,
                pos: [0.0, 1.0, 10.0],
                ..Default::default()
            },
            CutsceneTargetKey {
                time: 2000,
                key_time: 2000,
                flags: CUTKEYF_UNKNOWN_1,
                pos: [10.0, 1.0, 10.0],
                ..Default::default()
            },
        ];
        let mut tex16 = [0u8; 16];
        encode_c_str(&mut tex16, "fade.bmp");
        let overlay_keys = vec![CutsceneOverlayKey {
            flags: 50 | OVERLAYF_FULL | OVERLAYF_TEXTURE | OVERLAYF_OPAQUE,
            fade_out: 0.0,
            fade_in: 0.0,
            color: 0x0011_2233,
            texture: tex16,
        }];
        let mut prog_name = [0u8; 36];
        encode_c_str(&mut prog_name, "on_cut_start");
        let programs = vec![CutsceneProgramItem {
            time: 80,
            name: prog_name,
        }];
        let mut snd_frame = [0u8; 32];
        encode_c_str(&mut snd_frame, "ambient_rain");
        let sounds = vec![CutsceneSoundItem {
            time: 90,
            mode: CUTSCENE_SOUND_ON,
            frame_name: snd_frame,
        }];

        let rep = build_rep_file(
            &[(0, "cut_talk.i3d")],
            &[
                (
                    "tommy",
                    "hum0",
                    [8, 8, 8, 8],
                    0,
                    150,
                    ACTOR_HUMAN,
                    tommy_block,
                ),
                (
                    "front_door",
                    "act0",
                    [8, 8, 8, 8],
                    0,
                    50,
                    ACTOR_DOOR,
                    door_block,
                ),
                (
                    "<none>",
                    "hum_orphan",
                    [8, 8, 8, 8],
                    0,
                    50,
                    ACTOR_HUMAN,
                    build_record_block(&[(50, 0, &[])]),
                ),
            ],
            &cam_keys,
            &target_keys,
            &[],
            &overlay_keys,
            &programs,
            &sounds,
            &tracks_buf,
        );
        host.dta_files.insert("records\\intro.rep".to_string(), rep);

        assert!(rec.rec_load_full("records\\intro.rep", &mut host));
        assert_eq!(rec.state, CUTSCENE_PLAY);
        assert_eq!(rec.cutscene_play_ticks, 5);
        assert_eq!(host.actors[&1].pose_blend, 0.0);
        assert_eq!(host.camera_range, Some((0.1, 300.0)));
        assert_eq!(host.indicator_flags & INDF_CUTSCENE, INDF_CUTSCENE);
        assert_eq!(host.w_buffer, Some(false));
        assert_eq!(host.parhelia_center, Some(true));
        assert_eq!(rec.saved_placements.as_ref().unwrap().len(), 2);
        assert_eq!(rec.get_anim_by_index(0).unwrap().anim_set, Some(55));

        // Tick at cur_time = 200, scaled_time = 120:
        rec.cur_time = 200;
        rec.scaled_time = 120;
        host.movie_active = true;
        host.movie_pos_us = 0;
        host.movie_event = true;
        rec.tick(16, &mut host);

        assert_eq!(rec.cutscene_play_ticks, 4);
        assert_eq!(host.camera_updates.len(), 1);
        assert_eq!(host.programs_run, vec!["on_cut_start"]);
        assert_eq!(host.sound_toggles, vec![("ambient_rain".to_string(), true)]);
        assert_eq!(host.overlay_fades.last(), Some(&(1.0, 0x0011_2233)));
        assert_eq!(host.dabing_events.len(), 1);
        assert_eq!(host.subtitle_events.len(), 1);
        assert_eq!(host.morph_events.len(), 1);
        assert_eq!(host.dabing_updates, 1);
        assert!(host.movie_ops.contains(&"play".to_string()));

        // Reaching CUTSCENE_END_FOV key stops the cutscene into CUTSCENE_IDLE.
        rec.cur_time = 2000;
        rec.tick(16, &mut host);
        assert_eq!(rec.state, CUTSCENE_IDLE);

        // Detach actor 1 and attach actor 3 ("sam") to "hum0".
        rec.detach_actor(1);
        let idx = rec.recording.find_actor_index("hum0").unwrap();
        assert_eq!(rec.recording.actors[idx].actor, None);
        assert_eq!(
            decode_c_str(&rec.recording.actors[idx].frame_name),
            "<NONE>"
        );

        assert!(rec.attach_actor(3, "hum0", &mut host));
        assert_eq!(rec.recording.actors[idx].actor, Some(3));
        assert_eq!(decode_c_str(&rec.recording.actors[idx].frame_name), "sam");
        assert!(host.actors[&3].records.is_some());

        // Speak + Stop.
        rec.speak(2, 3, 8888, &mut host);
        assert_eq!(
            host.speak_log,
            vec![
                ("stop".to_string(), 2, 0),
                ("model".to_string(), 2, 12),
                ("speak".to_string(), 2, 8888),
            ]
        );

        rec.state = CUTSCENE_PLAY;
        rec.cutscene_play_ticks = 3;
        host.skip_frames = 1;
        rec.stop(&mut host);
        assert_eq!(rec.cutscene_play_ticks, 0);
        assert_eq!(rec.state, CUTSCENE_IDLE);
        assert_eq!(host.skip_frames, 4);
    }

    #[test]
    fn rec_add_actor_and_rec_load_binds_matching_type_only() {
        let mut rec = CutsceneRecorder::new();
        let mut host = MockHost::default();
        host.actors
            .insert(20, MockActor::new(ACTOR_CAR, 50, "taxi"));
        host.actors
            .insert(21, MockActor::new(ACTOR_HUMAN, 51, "driver"));

        let rep = build_rep_file(
            &[],
            &[
                (
                    "taxi",
                    "car0",
                    [8, 12, 16, 20],
                    0,
                    400,
                    ACTOR_CAR,
                    build_record_block(&[(100, 0, &[])]),
                ),
                (
                    "driver",
                    "hum0",
                    [8, 12, 16, 20],
                    0,
                    400,
                    ACTOR_HUMAN,
                    build_record_block(&[(100, 0, &[])]),
                ),
            ],
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
        );
        host.dta_files.insert("records\\chase.rep".to_string(), rep);

        assert!(rec.rec_add_actor("car0", Some(20)));
        // Type mismatch: actor 21 (HUMAN) asked for "car0" (CAR) -> must not bind.
        assert!(rec.rec_add_actor("car0", Some(21)));
        assert!(rec.rec_load("records\\chase.rep", &mut host));

        assert_eq!(rec.state, CUTSCENE_PLAY);
        assert!(rec.recording.rec_actors.is_empty());
        assert!(host.actors[&20].records.is_some());
        assert!(host.actors[&21].records.is_none());
    }

    #[test]
    fn tick_states_camera_flags_and_overlay_fades() {
        let mut rec = CutsceneRecorder::new();
        let mut host = MockHost::default();
        host.actors.insert(1, MockActor::new(ACTOR_HUMAN, 10, "p1"));
        host.actors.insert(2, MockActor::new(ACTOR_HUMAN, 11, "r1"));
        rec.add_actor(1, 8, 8, 8, &mut host).unwrap();
        rec.add_actor(2, 8, 8, 8, &mut host).unwrap();
        rec.set_actor_record(2, true, &mut host);

        let h1 = host.actors[&1].records.unwrap();
        rec.records_mut(h1).unwrap().block_data = build_record_block(&[(10, 0, &[])]);
        rec.records_mut(h1).unwrap().last_key_time = 10;
        rec.rewind_actor(1, &host);

        // STOPPED state is a complete no-op.
        rec.state = CUTSCENE_STOPPED;
        rec.cutscene_play_ticks = 3;
        rec.tick(16, &mut host);
        assert_eq!(rec.cutscene_play_ticks, 3);
        assert_eq!(host.dabing_updates, 0);

        // RECORD state plays `actors` (1) and records `recorded_actors` (2).
        rec.state = CUTSCENE_RECORD;
        rec.prev_state = CUTSCENE_IDLE as i32;
        rec.scaled_time = 25;
        rec.tick(16, &mut host);
        assert!(host.actors[&1].cutscene_play);
        assert!(!host.actors[&2].cutscene_play);
        assert_eq!(host.play_steps, vec![(1, 16)]);
        assert_eq!(host.record_keys, vec![(2, 25)]);
        assert_eq!(
            rec.records(host.actors[&2].records.unwrap())
                .unwrap()
                .last_key_time,
            25
        );

        // STATE_3 plays both actors and recorded_actors.
        host.play_steps.clear();
        rec.state = CUTSCENE_STATE_3;
        rec.tick(10, &mut host);
        assert_eq!(host.play_steps, vec![(1, 10)]);

        // Overlay fade-in before first key, then fade-out vs next fade-in between keys.
        let mut tex_a = [0u8; 16];
        encode_c_str(&mut tex_a, "tex_a.bmp");
        let mut tex_b = [0u8; 16];
        encode_c_str(&mut tex_b, "tex_b.bmp");
        rec.overlay.keys = vec![
            CutsceneOverlayKey {
                flags: 100 | OVERLAYF_FADE_IN | OVERLAYF_FADE_OUT | OVERLAYF_TEXTURE,
                fade_out: 100.0,
                fade_in: 100.0,
                color: 0x00ff_0000,
                texture: tex_a,
            },
            CutsceneOverlayKey {
                flags: 200 | OVERLAYF_FADE_IN | OVERLAYF_TEXTURE,
                fade_out: 0.0,
                fade_in: 50.0,
                color: 0x0000_ff00,
                texture: tex_b,
            },
        ];
        rec.overlay.cur_key = 0;
        rec.state = CUTSCENE_IDLE;
        // At t=50 (before first key at 100): fade_in = 1 - (100 - 50)/100 = 0.5
        rec.cur_time = 50;
        rec.tick(16, &mut host);
        let (fade, color) = *host.overlay_fades.last().unwrap();
        assert!((fade - 0.5).abs() < 1e-5);
        assert_eq!(color, 0x00ff_0000);
        assert_eq!(
            host.overlay_textures.last().unwrap().0.as_deref(),
            Some("tex_a.bmp")
        );

        // At t=180: key0 fade_out = 1 - 80/100 = 0.2; key1 fade_in = 1 - 20/50 = 0.6 -> key1 wins.
        rec.cur_time = 180;
        rec.tick(16, &mut host);
        let (fade2, color2) = *host.overlay_fades.last().unwrap();
        assert!((fade2 - 0.6).abs() < 1e-5);
        assert_eq!(color2, 0x0000_ff00);
        assert_eq!(
            host.overlay_textures.last().unwrap().0.as_deref(),
            Some("tex_b.bmp")
        );

        // CUTKEYF_UNKNOWN_2 curve offset (+2 for from, +1 for to) and CUTSCENE_END_FOV at key 0.
        rec.state = CUTSCENE_PLAY;
        rec.prev_state = CUTSCENE_PLAY as i32;
        rec.camera.cur_key = 0;
        rec.camera.cur_target = 0;
        rec.camera.keys = vec![
            CutsceneCameraKey {
                time: 0,
                key_time: 0,
                flags: CUTKEYF_UNKNOWN_2,
                pos: [0.0, 0.0, 0.0],
                fov: 60.0,
                ..Default::default()
            },
            CutsceneCameraKey {
                time: 50,
                key_time: 50,
                flags: 0,
                pos: [1.0, 0.0, 0.0],
                fov: 60.0,
                ..Default::default()
            },
            CutsceneCameraKey {
                time: 100,
                key_time: 0,
                flags: 0,
                pos: [2.0, 0.0, 0.0],
                fov: 60.0,
                ..Default::default()
            },
            CutsceneCameraKey {
                time: 200,
                key_time: 200,
                flags: CUTKEYF_UNKNOWN_1,
                pos: [6.0, 0.0, 0.0],
                fov: 80.0,
                ..Default::default()
            },
        ];
        rec.camera.targets = vec![
            CutsceneTargetKey {
                time: 0,
                key_time: 0,
                flags: CUTKEYF_UNKNOWN_1,
                pos: [0.0, 0.0, 10.0],
                ..Default::default()
            },
            CutsceneTargetKey {
                time: 200,
                key_time: 200,
                flags: CUTKEYF_UNKNOWN_1,
                pos: [0.0, 0.0, 10.0],
                ..Default::default()
            },
        ];
        host.camera_updates.clear();
        rec.cur_time = 100;
        rec.tick(16, &mut host);
        assert_eq!(host.camera_updates.len(), 1);
        // from = keys[2] (pos 2.0, key_time 0), to = keys[3] (pos 6.0, key_time 200) -> midpoint 4.0
        assert!((host.camera_updates[0].0[0] - 4.0).abs() < 1e-5);
        assert!((host.camera_updates[0].3 - 70.0).abs() < 1e-5);
    }

    #[test]
    fn malformed_inputs_nan_oom_and_guards() {
        let mut rec = CutsceneRecorder::new();
        let mut host = MockHost::default();

        // Missing file and bad magic rejected cleanly.
        assert!(!rec.rec_load_full("missing.rep", &mut host));
        assert!(!rec.rec_load("missing.rep", &mut host));
        host.dta_files
            .insert("bad_magic.rep".to_string(), vec![0u8; FILE_HEADER_SIZE]);
        assert!(!rec.rec_load_full("bad_magic.rep", &mut host));
        assert!(!rec.rec_load("bad_magic.rep", &mut host));

        // OOM num_actors header rejected cleanly.
        let mut oom_rep = vec![0u8; FILE_HEADER_SIZE + 8];
        oom_rep[0..4].copy_from_slice(&CUTSCENE_FILE_MAGIC.to_le_bytes());
        oom_rep[0x0c..0x10].copy_from_slice(&0x00ff_ffffu32.to_le_bytes());
        host.dta_files.insert("oom.rep".to_string(), oom_rep);
        assert!(!rec.rec_load_full("oom.rep", &mut host));
        assert!(!rec.rec_load("oom.rep", &mut host));

        // TCK with zero directions sets has_directions = false; OOM TCK rejected.
        host.tck_files.insert(
            "nodir.tck".to_string(),
            build_tck_bytes(
                TCK_VERSION,
                [1.0, 2.0, 3.0],
                [4.0, 5.0, 6.0],
                500,
                20,
                &[[1.0, 2.0, 3.0]],
                &[],
            ),
        );
        let mut tck = CutsceneTck {
            has_directions: true,
            ..Default::default()
        };
        assert!(rec.load_tck("nodir.tck", &mut tck, &host));
        assert!(!tck.has_directions);
        assert_eq!(tck.positions.len(), 1);

        let mut bad_tck = vec![0u8; 44];
        bad_tck[0..4].copy_from_slice(&TCK_VERSION.to_le_bytes());
        bad_tck[36..40].copy_from_slice(&(i32::MAX).to_le_bytes());
        host.tck_files.insert("oom.tck".to_string(), bad_tck);
        assert!(!rec.load_tck("oom.tck", &mut tck, &host));

        // PlayActor with zero record_size terminates safely (no infinite loop).
        host.actors
            .insert(5, MockActor::new(ACTOR_HUMAN, 50, "stuck"));
        rec.add_actor(5, 0, 0, 0, &mut host).unwrap();
        let h5 = host.actors[&5].records.unwrap();
        rec.records_mut(h5).unwrap().block_data = build_record_block(&[(10, 1, &[])]);
        rec.records_mut(h5).unwrap().last_key_time = 100;
        rec.rewind_actor(5, &host);
        rec.scaled_time = 50;
        rec.play_actor(5, 16, &mut host);
        assert_eq!(host.play_records.len(), 1);

        // InterpolateCamera with NaN inputs and time < key_time produces finite output.
        let k_nan = CutsceneCameraKey {
            key_time: 500,
            pos: [f32::NAN, f32::INFINITY, 1.0],
            roll: f32::NAN,
            fov: f32::INFINITY,
            ease_out: f32::NAN,
            ease_in: -1.0,
            ..Default::default()
        };
        let k_ok = CutsceneCameraKey {
            key_time: 1000,
            pos: [2.0, 3.0, 4.0],
            roll: 0.5,
            fov: 65.0,
            ..Default::default()
        };
        let mut out = CutsceneCameraKey::default();
        rec.interpolate_camera(&mut out, &k_nan, &k_ok, 100);
        assert!(out.pos.iter().all(|v| v.is_finite()));
        assert!(out.roll.is_finite());
        assert!(out.fov.is_finite());

        // Stop does not reduce skip_frames when already >= 4.
        host.skip_frames = 7;
        rec.stop(&mut host);
        assert_eq!(host.skip_frames, 7);
    }

    #[test]
    fn m41_actor_play_record_bytes_and_advance_time_ms() {
        struct BytesCaptureHost {
            inner: MockHost,
            captured: Vec<(ActorId, u32, i32, i32, usize, Vec<u8>)>,
        }
        impl CutsceneHost for BytesCaptureHost {
            fn mission_actors(&self) -> Vec<ActorId> {
                self.inner.mission_actors()
            }
            fn actor_type(&self, actor: ActorId) -> Option<i32> {
                self.inner.actor_type(actor)
            }
            fn actor_frame(&self, actor: ActorId) -> Option<FrameId> {
                self.inner.actor_frame(actor)
            }
            fn actor_frame_name(&self, actor: ActorId) -> Option<String> {
                self.inner.actor_frame_name(actor)
            }
            fn actor_frame_transform(&self, actor: ActorId) -> (Vec3, Quat) {
                self.inner.actor_frame_transform(actor)
            }
            fn actor_flags(&self, actor: ActorId) -> u32 {
                self.inner.actor_flags(actor)
            }
            fn set_actor_flags(&mut self, actor: ActorId, flags: u32) {
                self.inner.set_actor_flags(actor, flags);
            }
            fn set_actor_cutscene_play(&mut self, actor: ActorId, on: bool) {
                self.inner.set_actor_cutscene_play(actor, on);
            }
            fn set_actor_cutscene_record(&mut self, actor: ActorId, on: bool) {
                self.inner.set_actor_cutscene_record(actor, on);
            }
            fn update_actor_cutscene_flags(&mut self, actor: ActorId) {
                self.inner.update_actor_cutscene_flags(actor);
            }
            fn actor_records_handle(&self, actor: ActorId) -> Option<RecordHandle> {
                self.inner.actor_records_handle(actor)
            }
            fn set_actor_records_handle(&mut self, actor: ActorId, handle: Option<RecordHandle>) {
                self.inner.set_actor_records_handle(actor, handle);
            }
            fn actor_play_record(
                &mut self,
                actor: ActorId,
                scaled_time: u32,
                record_time: i32,
                record_type: i32,
                record_offset: usize,
            ) {
                self.inner.actor_play_record(
                    actor,
                    scaled_time,
                    record_time,
                    record_type,
                    record_offset,
                );
            }
            fn actor_play_record_bytes(
                &mut self,
                actor: ActorId,
                scaled_time: u32,
                rec_time: i32,
                rec_type: i32,
                rec_offset: usize,
                bytes: &[u8],
            ) {
                self.captured.push((
                    actor,
                    scaled_time,
                    rec_time,
                    rec_type,
                    rec_offset,
                    bytes.to_vec(),
                ));
                self.actor_play_record(actor, scaled_time, rec_time, rec_type, rec_offset);
            }
            fn actor_play_step(&mut self, actor: ActorId, time: u32) {
                self.inner.actor_play_step(actor, time);
            }
            fn actor_record_key(&mut self, actor: ActorId, scaled_time: u32) -> i32 {
                self.inner.actor_record_key(actor, scaled_time)
            }
            fn set_model_pose_blend(&mut self, actor: ActorId, weight: f32) {
                self.inner.set_model_pose_blend(actor, weight);
            }
            fn apply_active_camera(&mut self, pos: Vec3, dir: Vec3, roll: f32, fov: f32) {
                self.inner.apply_active_camera(pos, dir, roll, fov);
            }
            fn set_active_camera_range(&mut self, near: f32, far: f32) {
                self.inner.set_active_camera_range(near, far);
            }
            fn set_overlay_texture(&mut self, texture: Option<&str>, opaque: bool, reload: bool) {
                self.inner.set_overlay_texture(texture, opaque, reload);
            }
            fn set_overlay_fade(&mut self, fade: f32, color: u32) {
                self.inner.set_overlay_fade(fade, color);
            }
            fn global_program_run(&mut self, name: &str) {
                self.inner.global_program_run(name);
            }
            fn set_sound_frame_on(&mut self, frame_name: &str, on: bool) {
                self.inner.set_sound_frame_on(frame_name, on);
            }
            fn dabing_cutscene(&mut self, item: &CutsceneDabingItem) {
                self.inner.dabing_cutscene(item);
            }
            fn subtitles_add_cutscene(&mut self, item: &CutsceneSubtitleItem) {
                self.inner.subtitles_add_cutscene(item);
            }
            fn dabing_cutscene_morph(&mut self, item: &CutsceneMorphItem, scaled_time: u32) {
                self.inner.dabing_cutscene_morph(item, scaled_time);
            }
            fn dabing_update_frames(&mut self) {
                self.inner.dabing_update_frames();
            }
            fn dabing_stop(&mut self, chanel: i32) {
                self.inner.dabing_stop(chanel);
            }
            fn dabing_set_model(&mut self, chanel: i32, frame: Option<FrameId>) {
                self.inner.dabing_set_model(chanel, frame);
            }
            fn dabing_speak(&mut self, chanel: i32, speech: u32, with_subtitle: bool, kind: u32) {
                self.inner.dabing_speak(chanel, speech, with_subtitle, kind);
            }
            fn open_animation_set(&mut self, path: &str, options: u32) -> Option<AnimSetId> {
                self.inner.open_animation_set(path, options)
            }
            fn release_animation_set(&mut self, anim_set: AnimSetId) {
                self.inner.release_animation_set(anim_set);
            }
            fn read_dta_file(&self, name: &str) -> Option<Vec<u8>> {
                self.inner.read_dta_file(name)
            }
            fn read_tck_file(&self, name: &str) -> Option<Vec<u8>> {
                self.inner.read_tck_file(name)
            }
            fn get_skip_frames(&self) -> i32 {
                self.inner.get_skip_frames()
            }
            fn set_skip_frames(&mut self, frames: i32) {
                self.inner.set_skip_frames(frames);
            }
            fn entity_block(&mut self, block: bool, hide: bool) -> Result<(), String> {
                self.inner.entity_block(block, hide)
            }
            fn subtitles_clear(&mut self) {
                self.inner.subtitles_clear();
            }
            fn indicators_add_flags(&mut self, flags: u32) {
                self.inner.indicators_add_flags(flags);
            }
            fn set_w_buffer(&mut self, enabled: bool) {
                self.inner.set_w_buffer(enabled);
            }
            fn parhelia_set_center(&mut self, centered: bool) {
                self.inner.parhelia_set_center(centered);
            }
            fn movie(&mut self) -> Option<&mut dyn CutsceneMovie> {
                self.inner.movie()
            }
        }

        let mut rec = CutsceneRecorder::new();
        let mut host = BytesCaptureHost {
            inner: MockHost::default(),
            captured: Vec::new(),
        };
        host.inner
            .actors
            .insert(7, MockActor::new(ACTOR_HUMAN, 70, "tommy"));
        rec.add_actor(7, 12, 16, 0, &mut host).unwrap();
        let h = host.inner.actors[&7].records.unwrap();
        rec.records_mut(h).unwrap().block_data = build_record_block(&[
            (10, 1, &[0xAA, 0xBB, 0xCC, 0xDD]),
            (25, 2, &[1, 2, 3, 4, 5, 6, 7, 8]),
        ]);
        rec.records_mut(h).unwrap().last_key_time = 25;
        rec.rewind_actor(7, &host);

        // advance_time_ms is a no-op outside CUTSCENE_PLAY.
        rec.advance_time_ms(50);
        assert_eq!((rec.cur_time, rec.scaled_time), (0, 0));

        // Enable CUTSCENE_PLAY with speed keys (0ms -> 0.5x, 20ms -> 2.0x, 40ms -> 100.0 clamped to 8.0).
        rec.state = CUTSCENE_PLAY;
        rec.speed_keys.keys = vec![
            CutsceneSpeedKey {
                time: 0,
                scaled_time: 0,
                speed: 0.5,
            },
            CutsceneSpeedKey {
                time: 20,
                scaled_time: 10,
                speed: 2.0,
            },
            CutsceneSpeedKey {
                time: 40,
                scaled_time: 50,
                speed: 100.0,
            },
        ];
        rec.advance_time_ms(20);
        assert_eq!(rec.time_speed, 0.5);
        assert_eq!((rec.cur_time, rec.scaled_time), (20, 10));

        rec.play_actor(7, 20, &mut host);
        assert_eq!(host.captured.len(), 1);
        assert_eq!(host.captured[0].2, 10);
        assert_eq!(host.captured[0].3, 1);
        assert_eq!(host.captured[0].5.len(), 12);
        assert_eq!(&host.captured[0].5[8..12], &[0xAA, 0xBB, 0xCC, 0xDD]);

        rec.advance_time_ms(20);
        assert_eq!(rec.time_speed, 2.0);
        assert_eq!((rec.cur_time, rec.scaled_time), (40, 50));

        rec.play_actor(7, 20, &mut host);
        assert_eq!(host.captured.len(), 2);
        assert_eq!(host.captured[1].2, 25);
        assert_eq!(host.captured[1].3, 2);
        assert_eq!(host.captured[1].5.len(), 16);
        assert_eq!(&host.captured[1].5[8..16], &[1, 2, 3, 4, 5, 6, 7, 8]);

        // Speed key >= 8.0 clamps safely to 8.0.
        rec.advance_time_ms(10);
        assert_eq!(rec.time_speed, 8.0);
        assert_eq!((rec.cur_time, rec.scaled_time), (50, 130));
    }

    #[test]
    fn partial_rec_load_resets_timing_and_finishes_to_idle() {
        let mut rec = CutsceneRecorder::new();
        let mut host = MockHost::default();
        host.actors
            .insert(20, MockActor::new(ACTOR_CAR, 50, "taxi"));

        let rep = build_rep_file(
            &[],
            &[(
                "taxi",
                "car0",
                [8, 12, 16, 20],
                0,
                300,
                ACTOR_CAR,
                build_record_block(&[(100, 0, &[]), (300, 0, &[])]),
            )],
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
        );
        host.dta_files
            .insert("records\\partial.rep".to_string(), rep);

        // Pre-dirty timing and closed state to prove `rec_load` resets them cleanly.
        rec.cur_time = 9999;
        rec.scaled_time = 8888;
        rec.time_speed = 2.5;
        rec.closed = true;

        assert!(rec.rec_add_actor("car0", Some(20)));
        assert!(rec.rec_load("records\\partial.rep", &mut host));
        assert_eq!(rec.state, CUTSCENE_PLAY);
        assert_eq!(rec.cur_time, 0);
        assert_eq!(rec.scaled_time, 0);
        assert_eq!(rec.time_speed, 1.0);
        assert!(!rec.closed);
        assert!(rec.camera.keys.is_empty());

        // Mid-way tick (t = 150 < 300): still playing.
        rec.advance_time_ms(150);
        rec.tick(150, &mut host);
        assert_eq!(rec.state, CUTSCENE_PLAY);

        // Final tick (t = 300 >= 300): actor record ends and recorder transitions to CUTSCENE_IDLE.
        rec.advance_time_ms(150);
        rec.tick(150, &mut host);
        assert_eq!(rec.state, CUTSCENE_IDLE);
        assert!(!host.actors[&20].cutscene_play);
    }

    #[test]
    fn rec_load_full_reuse_releases_anims_clears_tracks_and_none_pool_slots() {
        let mut rec = CutsceneRecorder::new();
        let mut host = MockHost::default();
        host.actors
            .insert(1, MockActor::new(ACTOR_HUMAN, 10, "tommy"));
        host.valid_anims.insert("anims\\walk.i3d".to_string(), 77);

        let mut tracks_buf =
            vec![0u8; TRACKS_HEAD_SIZE + DABING_ITEM_SIZE + SUBTITLE_ITEM_SIZE + MORPH_ITEM_SIZE];
        tracks_buf[0..4].copy_from_slice(&1u32.to_le_bytes());
        tracks_buf[4..8].copy_from_slice(&1u32.to_le_bytes());
        tracks_buf[8..12].copy_from_slice(&1u32.to_le_bytes());
        let rep_a = build_rep_file(
            &[(0, "walk.i3d")],
            &[
                (
                    "<none>",
                    "ghost0",
                    [8, 12, 16, 20],
                    0,
                    200,
                    ACTOR_ACTOR,
                    build_record_block(&[(0, 0, &[])]),
                ),
                (
                    "tommy",
                    "hum0",
                    [8, 12, 16, 20],
                    0,
                    200,
                    ACTOR_HUMAN,
                    build_record_block(&[(0, 0, &[])]),
                ),
            ],
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
            &tracks_buf,
        );
        let rep_b = build_rep_file(
            &[],
            &[(
                "tommy",
                "hum0",
                [8, 12, 16, 20],
                0,
                200,
                ACTOR_HUMAN,
                build_record_block(&[(0, 0, &[])]),
            )],
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
        );
        host.dta_files.insert("records\\a.rep".to_string(), rep_a);
        host.dta_files.insert("records\\b.rep".to_string(), rep_b);

        assert!(rec.rec_load_full("records\\a.rep", &mut host));
        assert_eq!(rec.dabing.items.len(), 1);
        assert_eq!(rec.subtitles.items.len(), 1);
        assert_eq!(rec.morphs.items.len(), 1);
        assert_eq!(rec.records_pool.iter().flatten().count(), 2); // <none> + tommy
        assert_eq!(rec.anims.len(), 1);

        // Reuse recorder directly with a trackless `.rep` without an intervening `rec_unload`.
        assert!(rec.rec_load_full("records\\b.rep", &mut host));
        assert_eq!(host.released_anims, vec![77]);
        assert!(rec.dabing.items.is_empty());
        assert_eq!(rec.dabing.next, 0);
        assert!(rec.subtitles.items.is_empty());
        assert_eq!(rec.subtitles.next, 0);
        assert!(rec.morphs.items.is_empty());
        assert_eq!(rec.morphs.next, 0);
        // Only tommy's new slot should be occupied; previous `<none>` slot must not leak.
        assert_eq!(rec.records_pool.iter().flatten().count(), 1);
    }
}
