#![forbid(unsafe_code)]
//! Day 3 VC6 Parity Port — Tools, I3D Cache, Main, Winstuff, Game & LoadSave tail (`Game.exe`).
//!
//! Faithful pure-std behavioral ports of all 21 missing VC6-matched functions across 7 files:
//! - `game/tools.cpp` (9 functions):
//!   - `C_sound_table::AddGroup` (`0x0055ef30`, RVA `0x15ef30`)
//!   - `C_sound_table::DelGroup` (`0x0055ef80`, RVA `0x15ef80`)
//!   - `C_sound_table::AddSound` (`0x0055f080`, RVA `0x15f080`)
//!   - `C_sound_table::DelSound` (`0x0055f120`, RVA `0x15f120`)
//!   - `C_sound_table::GetTableFromIDX` (`0x0055f210`, RVA `0x15f210`)
//!   - `C_sound_table::OptimalizeTable` (`0x0055f2d0`, RVA `0x15f2d0`)
//!   - `C_sound_table::SaveTables` (`0x0055f5e0`, RVA `0x15f5e0`)
//!   - `C_sound_table::TestConstructSound` (`0x0055fa00`, RVA `0x15fa00`)
//!   - `C_sound_table::ClearInvisibleFlag` (`0x0055fa10`, RVA `0x15fa10`)
//! - `game/tools.h` (1 function):
//!   - `C_sound_table::GetNumSounds` (`0x0055fd90`, RVA `0x15fd90`)
//! - `game/I3D_cache.h` (5 functions):
//!   - `C_I3D_model_cache::Duplicate` (`0x005c23a0`, RVA `0x1c23a0`)
//!   - `C_I3D_model_cache::cbClearData` (`0x005c23d0`, RVA `0x1c23d0`)
//!   - `C_I3D_model_cache::CreateNew` (`0x005c23e0`, RVA `0x1c23e0`)
//!   - `C_I3D_sound_cache::CreateNew` (`0x005c2430`, RVA `0x1c2430`)
//!   - `C_I3D_anim_cache::CreateNew` (`0x005c2440`, RVA `0x1c2440`)
//! - `game/Main.cpp` (2 functions):
//!   - `cbScene` (`0x005bd8d0`, RVA `0x1bd8d0`)
//!   - `GraphErrorHandler` (`0x005beb00`, RVA `0x1beb00`)
//! - `game/Winstuff.cpp` (1 function):
//!   - `FileExists` (`0x00566410`, RVA `0x166410`)
//! - `game/mission/game.cpp` (1 function):
//!   - `compare_car_snd` (`0x005ba0e0`, RVA `0x1ba0e0`)
//! - `game/ui/g_loadsave.cpp` (2 functions):
//!   - `GM_GarageEndOfMission::OnBeforeCreate` (`0x0060d480`, RVA `0x20d480`)
//!   - `GM_GarageManager::OnBeforeCreate` (`0x0060da70`, RVA `0x20da70`)

use std::path::Path;

// ============================================================================
// Engine & Game Constants (exact Game.exe / LS3DF VC6 values)
// ============================================================================

/// Sound table file format version (`game/tools.cpp:693, 751`).
pub const SOUND_TABLE_VERSION: i32 = 2;

/// Maximum files per sound table entry (`SOUND_TABLE_FILES`, `game/tools.h:320`).
pub const SOUND_TABLE_FILES: usize = 6;

/// Maximum parameter sets per sound table entry (`SOUND_TABLE_PARAMS`, `game/tools.h:321`).
pub const SOUND_TABLE_PARAMS: usize = 4;

/// Fixed byte width of `S_sound_group::name` (`0x20`, `game/tools.h:304`).
pub const SOUND_GROUP_NAME_LEN: usize = 32;

/// Serialized byte size of `S_sound_group` (`0x24`, `game/tools.h:302`).
pub const SOUND_GROUP_DISK_SIZE: usize = 36;

/// Serialized byte size of `C_sound_table::S_sound_param` (`0x24`, `game/tools.h:329`).
pub const SOUND_PARAM_DISK_SIZE: usize = 36;

/// Sound table parameter types (`SOUNDPARAM_*`, `game/tools.h:316-319`).
pub const SOUNDPARAM_AMBIENT: u8 = 0;
pub const SOUNDPARAM_POINT: u8 = 1;
pub const SOUNDPARAM_SPOT: u8 = 2;
pub const SOUNDPARAM_VOLUME: u8 = 3;

/// `I3D_SOUNDTYPE` values (`ls3df/I3D/frames/I3d_sound.h:7-12`).
pub const I3DSOUND_NULL: u32 = 0;
pub const I3DSOUND_POINT: u32 = 1;
pub const I3DSOUND_SPOT: u32 = 2;
pub const I3DSOUND_AMBIENT: u32 = 3;

/// `LS3D_RESULT` codes (`ls3df/ls3df.h:20-43`).
pub const I3D_OK: u32 = 0;
pub const I3DERR_NOFILE: u32 = 0x8000_0001;
pub const I3DERR_OUTOFMEM: u32 = 0x8000_0002;
pub const I3DERR_GENERIC: u32 = 0x8000_0005;
pub const I3DERR_CANCELED: u32 = 0x8000_000d;

/// `I3D_FRAME_TYPE` values (`ls3df/I3D/I3d_common.h:71-90`).
pub const FRAME_NULL: u32 = 0;
pub const FRAME_VISUAL: u32 = 1;
pub const FRAME_LIGHT: u32 = 2;
pub const FRAME_CAMERA: u32 = 3;
pub const FRAME_SOUND: u32 = 4;
pub const FRAME_SECTOR: u32 = 5;
pub const FRAME_DUMMY: u32 = 6;
pub const FRAME_TARGET: u32 = 7;
pub const FRAME_USER: u32 = 8;
pub const FRAME_MODEL: u32 = 9;
pub const FRAME_JOINT: u32 = 10;
pub const FRAME_VOLUME: u32 = 11;
pub const FRAME_OCCLUDER: u32 = 12;
pub const FRAME_SCENE: u32 = 13;
pub const FRAME_AREA: u32 = 14;
pub const FRAME_SHADOW: u32 = 15;

/// `EnumFrames` flags (`ls3df/I3D/I3d_common.h:221-238`).
pub const ENUMF_VISUAL: u32 = 0x0001;
pub const ENUMF_LIGHT: u32 = 0x0002;
pub const ENUMF_CAMERA: u32 = 0x0004;
pub const ENUMF_SOUND: u32 = 0x0008;
pub const ENUMF_SECTOR: u32 = 0x0010;
pub const ENUMF_DUMMY: u32 = 0x0020;
pub const ENUMF_TARGET: u32 = 0x0040;
pub const ENUMF_MODEL: u32 = 0x0080;
pub const ENUMF_USER: u32 = 0x0100;
pub const ENUMF_VOLUME: u32 = 0x0200;
pub const ENUMF_JOINT: u32 = 0x0400;
pub const ENUMF_OCCLUDER: u32 = 0x0800;
pub const ENUMF_AREA: u32 = 0x1000;
pub const ENUMF_SHADOW: u32 = 0x2000;
pub const ENUMF_ALL: u32 = 0xffff;

/// `SCN_CALLBACK_MESSAGE` values (`ls3df/I3D/I3d_scene.h:11-15`).
pub const SCN_CALLBACK_PRE_RENDER: u32 = 0;
pub const SCN_CALLBACK_POST_SCENE: u32 = 1;
pub const SCN_CALLBACK_POST_RENDER: u32 = 2;

/// `GM_Menu::Draw` full redraw flag (`MENUDRAW_ALL`, `game/ui/g_menu.h:20`).
pub const MENUDRAW_ALL: u32 = 0xffff_ffff;

/// `E_SEVERITY` values (`ls3df/IGraph/IGraph.h:133-138`).
pub const ERR_INFO: u32 = 0;
pub const ERR_WARNING: u32 = 1;
pub const ERR_ERROR: u32 = 2;
pub const ERR_FATAL: u32 = 3;

/// Direct3D8 clear flags (`D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER`).
pub const D3DCLEAR_TARGET: u32 = 0x0000_0001;
pub const D3DCLEAR_ZBUFFER: u32 = 0x0000_0002;

/// Win32 `MessageBox` icon flag (`MB_ICONERROR`).
pub const MB_ICONERROR: u32 = 0x0000_0010;

/// Game `MsgBox` button type (`MSGBOX_OK`, `game/Winstuff.h:9`).
pub const MSGBOX_OK: i32 = 0;

/// Exact strings referenced in `Main.cpp`, `tools.cpp`, and `g_loadsave.cpp`.
pub const SOUND_VOLUME_NOT_EXIST_TEXT: &str = "Sound type I3DSOUND_VOLUME not exist.";
pub const SOUND_CONSTRUCT_CAPTION: &str = "ConstructSound";
pub const VIDEO_MEMORY_OVERFLOW_TEXT: &str = "error: #8888\r\nVideo memory overflow...";
pub const GARAGE_END_OF_MISSION_MENU_NAME: &str = "garageendofmission";
pub const GARAGE_MANAGER_MENU_NAME: &str = "garagemanager";

/// Sentinel invalid file/find handle mirroring Win32 `INVALID_HANDLE_VALUE` (`-1`).
pub const INVALID_FIND_HANDLE: i64 = -1;

/// Maximum recursive traversal depth for model frame trees.
const MAX_FRAME_DEPTH: usize = 256;

// ============================================================================
// Section 1: C_sound_table (`game/tools.cpp` & `game/tools.h`, 10 functions)
// ============================================================================

/// A group of sound table entries (`S_sound_group`, 0x24 bytes on disk, `game/tools.h:302`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SoundGroup {
    /// Fixed 32-byte NUL-terminated C string (`char name[0x20]`).
    pub name: [u8; SOUND_GROUP_NAME_LEN],
    /// Group identifier assigned sequentially by `C_sound_table::AddGroup`.
    pub id: i32,
}

impl SoundGroup {
    /// Builds a `SoundGroup`, copying up to 31 bytes of `name` followed by a NUL terminator.
    pub fn new(name: &str, id: i32) -> Self {
        let mut buf = [0u8; SOUND_GROUP_NAME_LEN];
        let bytes = name.as_bytes();
        let copy_len = bytes.len().min(SOUND_GROUP_NAME_LEN - 1);
        buf[..copy_len].copy_from_slice(&bytes[..copy_len]);
        Self { name: buf, id }
    }

    /// Returns the NUL-terminated group name as a UTF-8 lossy string slice length.
    pub fn name_str(&self) -> &str {
        let nul = self
            .name
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(SOUND_GROUP_NAME_LEN);
        std::str::from_utf8(&self.name[..nul]).unwrap_or("")
    }

    /// Serializes `S_sound_group` in exact 36-byte x86 little-endian layout.
    pub fn to_disk_bytes(&self) -> [u8; SOUND_GROUP_DISK_SIZE] {
        let mut out = [0u8; SOUND_GROUP_DISK_SIZE];
        out[..SOUND_GROUP_NAME_LEN].copy_from_slice(&self.name);
        out[SOUND_GROUP_NAME_LEN..SOUND_GROUP_DISK_SIZE].copy_from_slice(&self.id.to_le_bytes());
        out
    }

    /// Deserializes `S_sound_group` from exact 36-byte x86 little-endian layout.
    pub fn from_disk_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < SOUND_GROUP_DISK_SIZE {
            return None;
        }
        let mut name = [0u8; SOUND_GROUP_NAME_LEN];
        name.copy_from_slice(&bytes[..SOUND_GROUP_NAME_LEN]);
        let id = i32::from_le_bytes([bytes[32], bytes[33], bytes[34], bytes[35]]);
        Some(Self { name, id })
    }
}

/// Sound parameter preset (`C_sound_table::S_sound_param`, 0x24 bytes on disk, `game/tools.h:329`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SoundParam {
    /// Sound type (`SOUNDPARAM_AMBIENT..=SOUNDPARAM_VOLUME`), offset `0x00`.
    pub sound_type: u8,
    /// Near falloff range, offset `0x04`.
    pub near_range: f32,
    /// Far falloff range, offset `0x08`.
    pub far_range: f32,
    /// Mid-range interpolation point, offset `0x0c`.
    pub mid: f32,
    /// Volume at mid-range, offset `0x10`.
    pub mid_vol: f32,
    /// Inner cone angle, offset `0x14`.
    pub in_angle: f32,
    /// Outer cone angle, offset `0x18`.
    pub out_angle: f32,
    /// Master volume, offset `0x1c`.
    pub volume: f32,
    /// Outside-cone volume, offset `0x20`.
    pub out_vol: f32,
}

impl SoundParam {
    /// Serializes `S_sound_param` in exact 36-byte VC6 x86 little-endian layout (3 pad bytes at `0x01..0x04`).
    pub fn to_disk_bytes(&self) -> [u8; SOUND_PARAM_DISK_SIZE] {
        let mut out = [0u8; SOUND_PARAM_DISK_SIZE];
        out[0] = self.sound_type;
        out[4..8].copy_from_slice(&self.near_range.to_le_bytes());
        out[8..12].copy_from_slice(&self.far_range.to_le_bytes());
        out[12..16].copy_from_slice(&self.mid.to_le_bytes());
        out[16..20].copy_from_slice(&self.mid_vol.to_le_bytes());
        out[20..24].copy_from_slice(&self.in_angle.to_le_bytes());
        out[24..28].copy_from_slice(&self.out_angle.to_le_bytes());
        out[28..32].copy_from_slice(&self.volume.to_le_bytes());
        out[32..36].copy_from_slice(&self.out_vol.to_le_bytes());
        out
    }

    /// Deserializes `S_sound_param` from exact 36-byte VC6 x86 little-endian layout.
    pub fn from_disk_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < SOUND_PARAM_DISK_SIZE {
            return None;
        }
        Some(Self {
            sound_type: bytes[0],
            near_range: f32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]),
            far_range: f32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]),
            mid: f32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]),
            mid_vol: f32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]),
            in_angle: f32::from_le_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]),
            out_angle: f32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]),
            volume: f32::from_le_bytes([bytes[28], bytes[29], bytes[30], bytes[31]]),
            out_vol: f32::from_le_bytes([bytes[32], bytes[33], bytes[34], bytes[35]]),
        })
    }
}

/// A single entry in `C_sound_table` (`C_sound_table::S_sound_table`, `game/tools.h:344`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SoundTableEntry {
    /// Editor name (`NULL` when loaded by `LoadTables`).
    pub name: Option<String>,
    /// Sound table identifier queried by gameplay code.
    pub id: u32,
    /// Owning `SoundGroup::id`.
    pub group: i32,
    /// Candidate audio file paths (up to `SOUND_TABLE_FILES = 6`).
    pub file_names: [Option<String>; SOUND_TABLE_FILES],
    /// Cumulative percentage weights for each candidate file.
    pub file_probability: [i32; SOUND_TABLE_FILES],
    /// Active count of candidate files (`0..=6`).
    pub num_files: u8,
    /// Active count of parameter sets (`0..=4`).
    pub num_params: u8,
    /// Visibility flag cleared when opening a sound fails; restored by `ClearInvisibleFlag`.
    pub visible: bool,
    /// Parameter presets (up to `SOUND_TABLE_PARAMS = 4`).
    pub params: [SoundParam; SOUND_TABLE_PARAMS],
}

/// Configured sound instance populated by `C_sound_table::ConstructSound` / `TestConstructSound`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SoundInstance {
    pub opened_file: Option<String>,
    pub sound_type: Option<u32>,
    pub near_range: f32,
    pub far_range: f32,
    pub mid: f32,
    pub mid_vol: f32,
    pub in_angle: f32,
    pub out_angle: f32,
    pub volume: f32,
    pub out_vol: f32,
}

/// Storage backend for `C_sound_table::SaveTables` (`dtaOpenWrite` / `dtaWrite` / `dtaClose`).
pub trait SoundTableStorage {
    /// Opens a writable stream for `name`. Returns `Some(handle)` on success or `None` (`DTA_INVALID_HANDLE`).
    fn open_write(&mut self, name: &str) -> Option<u32>;
    /// Appends bytes to an open write handle.
    fn write(&mut self, handle: u32, data: &[u8]);
    /// Closes an open write handle.
    fn close(&mut self, handle: u32);
}

/// Host callbacks required by `C_sound_table::ConstructSound` and `TestConstructSound`.
pub trait SoundConstructHost {
    /// Deterministic RNG matching `rnd(max)` (`0..max`).
    fn rnd(&mut self, max: i32) -> i32;
    /// Opens `file_name` through `sound_cache.Open(sound, file_name, 0, NULL, NULL, NULL)`.
    fn sound_cache_open(&mut self, sound: &mut SoundInstance, file_name: &str) -> u32;
    /// Presents the current frame (`igraph->Present()`), invoked before the `SOUNDPARAM_VOLUME` message box.
    fn igraph_present(&mut self);
    /// Displays an error message box (`MsgBox(text, caption, box_type)`).
    fn msg_box(&mut self, text: &str, caption: &str, box_type: i32);
}

/// Game sound table (`C_sound_table`, `game/tools.h:325`, `game/tools.cpp:544-852`).
///
/// Owns both `tables` and the global `sound_group` vector (`0x646f6c`) that `AddGroup`,
/// `DelGroup`, `SaveTables`, and `LoadTables` manipulate directly.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SoundTable {
    pub next_group_id: i32,
    pub next_sound_id: u32,
    pub tables: Vec<SoundTableEntry>,
    pub sound_groups: Vec<SoundGroup>,
}

impl SoundTable {
    /// Constructs an empty sound table (`C_sound_table::C_sound_table`, `0x55edd0`).
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends a new sound group with `next_group_id` and increments `next_group_id`.
    ///
    /// Exact port of `C_sound_table::AddGroup` (`Game.exe` `0x0055ef30`, RVA `0x15ef30`, `game/tools.cpp:573`).
    pub fn add_group(&mut self, name: &str) {
        let group = SoundGroup::new(name, self.next_group_id);
        self.sound_groups.push(group);
        self.next_group_id = self.next_group_id.wrapping_add(1);
    }

    /// Removes the group at `index` (swap-removing with the last group) after deleting every sound
    /// whose `group` matches that group's `id`.
    ///
    /// Exact port of `C_sound_table::DelGroup` (`Game.exe` `0x0055ef80`, RVA `0x15ef80`, `game/tools.cpp:584`).
    pub fn del_group(&mut self, index: i32) {
        if index < 0 {
            return;
        }
        let idx = index as usize;
        if idx >= self.sound_groups.len() {
            return;
        }
        let target_group_id = self.sound_groups[idx].id;
        while let Some(sound_id) = self
            .tables
            .iter()
            .rev()
            .find(|entry| entry.group == target_group_id)
            .map(|entry| entry.id)
        {
            self.del_sound(sound_id);
        }
        self.sound_groups.swap_remove(idx);
    }

    /// Appends a zero-initialized sound entry with `name`, `next_sound_id`, and `group`,
    /// then increments `next_sound_id`.
    ///
    /// Exact port of `C_sound_table::AddSound` (`Game.exe` `0x0055f080`, RVA `0x15f080`, `game/tools.cpp:607`).
    pub fn add_sound(&mut self, name: &str, group: u32) {
        let entry = SoundTableEntry {
            name: Some(name.to_string()),
            id: self.next_sound_id,
            group: group as i32,
            ..SoundTableEntry::default()
        };
        self.tables.push(entry);
        self.next_sound_id = self.next_sound_id.wrapping_add(1);
    }

    /// Searches from the end of `tables` for `id`, frees its strings, and erases it preserving order.
    ///
    /// Exact port of `C_sound_table::DelSound` (`Game.exe` `0x0055f120`, RVA `0x15f120`, `game/tools.cpp:620`).
    pub fn del_sound(&mut self, id: u32) {
        if let Some(idx) = self.tables.iter().rposition(|entry| entry.id == id) {
            self.tables.remove(idx);
        }
    }

    /// Searches from the end of `tables` for the entry with matching `id`.
    ///
    /// Exact port of `C_sound_table::GetTableFromIDX` (`Game.exe` `0x0055f210`, RVA `0x15f210`, `game/tools.cpp:640`).
    pub fn get_table_from_idx(&self, id: u32) -> Option<&SoundTableEntry> {
        self.tables.iter().rev().find(|entry| entry.id == id)
    }

    /// Mutable counterpart of `get_table_from_idx`, scanning from the end of `tables`.
    pub fn get_table_from_idx_mut(&mut self, id: u32) -> Option<&mut SoundTableEntry> {
        self.tables.iter_mut().rev().find(|entry| entry.id == id)
    }

    /// Selection-sorts a sound entry's candidate files in ascending order of `file_probability`.
    ///
    /// Exact port of `C_sound_table::OptimalizeTable` (`Game.exe` `0x0055f2d0`, RVA `0x15f2d0`, `game/tools.cpp:666`).
    pub fn optimalize_table(table: &mut SoundTableEntry) {
        let count = usize::from(table.num_files).min(SOUND_TABLE_FILES);
        if count < 2 {
            return;
        }
        for i in 0..(count - 1) {
            let mut best = i;
            for j in (i + 1)..count {
                if table.file_probability[j] < table.file_probability[best] {
                    best = j;
                }
            }
            if i != best {
                table.file_probability.swap(i, best);
                table.file_names.swap(i, best);
            }
        }
    }

    /// Serializes the sound groups and tables in version-2 `tables\sounds.dat` format.
    ///
    /// Exact port of `C_sound_table::SaveTables` (`Game.exe` `0x0055f5e0`, RVA `0x15f5e0`, `game/tools.cpp:746`).
    pub fn save_tables<W: SoundTableStorage>(&self, storage: &mut W, name: &str) {
        let Some(handle) = storage.open_write(name) else {
            return;
        };
        storage.write(handle, &SOUND_TABLE_VERSION.to_le_bytes());
        storage.write(handle, &self.next_group_id.to_le_bytes());
        storage.write(handle, &self.next_sound_id.to_le_bytes());

        let num_groups = self.sound_groups.len() as i32;
        storage.write(handle, &num_groups.to_le_bytes());
        for group in &self.sound_groups {
            storage.write(handle, &group.to_disk_bytes());
        }

        let num_tables = self.tables.len() as i32;
        storage.write(handle, &num_tables.to_le_bytes());
        for entry in &self.tables {
            let name_bytes = entry.name.as_deref().unwrap_or("").as_bytes();
            let name_len = name_bytes.len() as i32;
            storage.write(handle, &name_len.to_le_bytes());
            if !name_bytes.is_empty() {
                storage.write(handle, name_bytes);
            }

            storage.write(handle, &(entry.id as i32).to_le_bytes());
            storage.write(handle, &entry.group.to_le_bytes());
            let num_files = entry.num_files.min(SOUND_TABLE_FILES as u8);
            let num_params = entry.num_params.min(SOUND_TABLE_PARAMS as u8);
            storage.write(handle, &[num_files]);
            storage.write(handle, &[num_params]);

            for (file_opt, &prob) in entry
                .file_names
                .iter()
                .zip(entry.file_probability.iter())
                .take(usize::from(num_files))
            {
                let file_bytes = file_opt.as_deref().unwrap_or("").as_bytes();
                let file_len = file_bytes.len() as i32;
                storage.write(handle, &file_len.to_le_bytes());
                if !file_bytes.is_empty() {
                    storage.write(handle, file_bytes);
                }
                storage.write(handle, &prob.to_le_bytes());
            }

            for param in entry.params.iter().take(usize::from(num_params)) {
                storage.write(handle, &param.to_disk_bytes());
            }
        }

        storage.close(handle);
    }

    /// Parses a version-2 `tables\sounds.dat` byte buffer (companion to `SaveTables`, matching `LoadTables` `0x55f390`).
    pub fn load_tables_from_bytes(&mut self, data: &[u8]) -> bool {
        let mut cursor = 0usize;
        let Some(version) = read_i32_le(data, &mut cursor) else {
            return false;
        };
        if version != SOUND_TABLE_VERSION {
            return false;
        }
        let Some(next_group_id) = read_i32_le(data, &mut cursor) else {
            return false;
        };
        let Some(next_sound_id) = read_u32_le(data, &mut cursor) else {
            return false;
        };
        let Some(num_groups) = read_i32_le(data, &mut cursor) else {
            return false;
        };
        if num_groups < 0 {
            return false;
        }
        let group_skip = (num_groups as usize).saturating_mul(SOUND_GROUP_DISK_SIZE);
        if cursor.saturating_add(group_skip) > data.len() {
            return false;
        }
        self.next_group_id = next_group_id;
        self.next_sound_id = next_sound_id;
        self.sound_groups.clear();
        cursor += group_skip;

        self.tables.clear();
        let Some(num_tables) = read_i32_le(data, &mut cursor) else {
            return false;
        };
        if num_tables < 0 {
            return false;
        }
        for _ in 0..(num_tables as usize) {
            let mut entry = SoundTableEntry {
                visible: true,
                ..SoundTableEntry::default()
            };
            let Some(name_len) = read_i32_le(data, &mut cursor) else {
                return false;
            };
            if name_len < 0 || cursor.saturating_add(name_len as usize) > data.len() {
                return false;
            }
            cursor += name_len as usize;

            let Some(id) = read_u32_le(data, &mut cursor) else {
                return false;
            };
            let Some(group) = read_i32_le(data, &mut cursor) else {
                return false;
            };
            let Some(num_files) = read_u8(data, &mut cursor) else {
                return false;
            };
            let Some(num_params) = read_u8(data, &mut cursor) else {
                return false;
            };
            entry.id = id;
            entry.group = group;
            entry.num_files = num_files;
            entry.num_params = num_params;

            let clamped_files = usize::from(num_files).min(SOUND_TABLE_FILES);
            for j in 0..usize::from(num_files) {
                let Some(file_len) = read_i32_le(data, &mut cursor) else {
                    return false;
                };
                if file_len < 0 || cursor.saturating_add(file_len as usize) > data.len() {
                    return false;
                }
                let file_slice = &data[cursor..cursor + (file_len as usize)];
                cursor += file_len as usize;
                let Some(prob) = read_i32_le(data, &mut cursor) else {
                    return false;
                };
                if j < clamped_files {
                    if file_len > 0 {
                        entry.file_names[j] = Some(String::from_utf8_lossy(file_slice).into_owned());
                    }
                    entry.file_probability[j] = prob;
                }
            }

            let clamped_params = usize::from(num_params).min(SOUND_TABLE_PARAMS);
            for p in 0..usize::from(num_params) {
                if cursor.saturating_add(SOUND_PARAM_DISK_SIZE) > data.len() {
                    return false;
                }
                let Some(param) = SoundParam::from_disk_bytes(&data[cursor..cursor + SOUND_PARAM_DISK_SIZE]) else {
                    return false;
                };
                cursor += SOUND_PARAM_DISK_SIZE;
                if p < clamped_params {
                    entry.params[p] = param;
                }
            }
            self.tables.push(entry);
        }
        true
    }

    /// Constructs a sound from the table entry matching `id` (`C_sound_table::ConstructSound`, `0x55f820`).
    pub fn construct_sound<H: SoundConstructHost>(
        &mut self,
        host: &mut H,
        sound: &mut SoundInstance,
        id: u32,
    ) -> bool {
        let Some(entry) = self.tables.iter_mut().rev().find(|entry| entry.id == id) else {
            return false;
        };
        let num_files = usize::from(entry.num_files).min(SOUND_TABLE_FILES);
        let num_params = usize::from(entry.num_params).min(SOUND_TABLE_PARAMS);
        if !entry.visible || num_files == 0 || num_params == 0 {
            return false;
        }

        let r = host.rnd(100);
        let mut f = 0usize;
        while f < num_files && r > entry.file_probability[f] {
            f += 1;
        }
        if f == num_files {
            f -= 1;
        }

        let p_raw = host.rnd(num_params as i32);
        let p = if p_raw <= 0 {
            0
        } else {
            (p_raw as usize).min(num_params - 1)
        };

        let file_name = entry.file_names[f].as_deref().unwrap_or("");
        if host.sound_cache_open(sound, file_name) != I3D_OK {
            entry.visible = false;
            return false;
        }

        let param = entry.params[p];
        match param.sound_type {
            SOUNDPARAM_AMBIENT => sound.sound_type = Some(I3DSOUND_AMBIENT),
            SOUNDPARAM_POINT => sound.sound_type = Some(I3DSOUND_POINT),
            SOUNDPARAM_SPOT => sound.sound_type = Some(I3DSOUND_SPOT),
            SOUNDPARAM_VOLUME => {
                host.igraph_present();
                host.msg_box(
                    SOUND_VOLUME_NOT_EXIST_TEXT,
                    SOUND_CONSTRUCT_CAPTION,
                    MSGBOX_OK,
                );
            }
            _ => {}
        }

        sound.near_range = param.near_range;
        sound.far_range = param.far_range;
        sound.mid = param.mid;
        sound.mid_vol = param.mid_vol;
        sound.in_angle = param.in_angle;
        sound.out_angle = param.out_angle;
        sound.volume = param.volume;
        sound.out_vol = param.out_vol;
        true
    }

    /// Virtual editor wrapper forwarding directly to `ConstructSound`.
    ///
    /// Exact port of `C_sound_table::TestConstructSound` (`Game.exe` `0x0055fa00`, RVA `0x15fa00`, `game/tools.cpp:841`).
    pub fn test_construct_sound<H: SoundConstructHost>(
        &mut self,
        host: &mut H,
        sound: &mut SoundInstance,
        id: u32,
    ) -> bool {
        self.construct_sound(host, sound, id)
    }

    /// Marks every entry in `tables` visible again.
    ///
    /// Exact port of `C_sound_table::ClearInvisibleFlag` (`Game.exe` `0x0055fa10`, RVA `0x15fa10`, `game/tools.cpp:847`).
    pub fn clear_invisible_flag(&mut self) {
        for entry in self.tables.iter_mut().rev() {
            entry.visible = true;
        }
    }

    /// Returns the number of entries in `tables`.
    ///
    /// Exact port of `C_sound_table::GetNumSounds` (`Game.exe` `0x0055fd90`, RVA `0x15fd90`, `game/tools.h:374`).
    pub fn get_num_sounds(&self) -> u32 {
        self.tables.len() as u32
    }
}

fn read_u8(data: &[u8], cursor: &mut usize) -> Option<u8> {
    let val = *data.get(*cursor)?;
    *cursor += 1;
    Some(val)
}

fn read_i32_le(data: &[u8], cursor: &mut usize) -> Option<i32> {
    let end = cursor.checked_add(4)?;
    let slice = data.get(*cursor..end)?;
    *cursor = end;
    Some(i32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_u32_le(data: &[u8], cursor: &mut usize) -> Option<u32> {
    let end = cursor.checked_add(4)?;
    let slice = data.get(*cursor..end)?;
    *cursor = end;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

// ============================================================================
// Section 2: C_I3D_*_cache derived methods (`game/I3D_cache.h`, 5 functions)
// ============================================================================

/// Frame enumeration callback return value (`I3DENUMRET`, `ls3df/I3D/I3d_common.h:214`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum I3dEnumRet {
    Ok = 0,
    SkipChildren = 1,
    Cancel = 2,
}

/// Frame node in a cached model hierarchy (`I3D_frame`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheFrame {
    pub name: String,
    pub frame_type: u32,
    pub user_data: usize,
    pub children: Vec<CacheFrame>,
}

impl Default for CacheFrame {
    fn default() -> Self {
        Self {
            name: String::new(),
            frame_type: FRAME_MODEL,
            user_data: 0,
            children: Vec::new(),
        }
    }
}

impl CacheFrame {
    /// Creates a new frame node with given name, type, and user data.
    pub fn new(name: impl Into<String>, frame_type: u32, user_data: usize) -> Self {
        Self {
            name: name.into(),
            frame_type,
            user_data,
            children: Vec::new(),
        }
    }

    fn matches_type_flags(&self, flags: u32) -> bool {
        let type_flags = flags & ENUMF_ALL;
        if type_flags == ENUMF_ALL {
            return true;
        }
        let bit = match self.frame_type {
            FRAME_VISUAL => ENUMF_VISUAL,
            FRAME_LIGHT => ENUMF_LIGHT,
            FRAME_CAMERA => ENUMF_CAMERA,
            FRAME_SOUND => ENUMF_SOUND,
            FRAME_SECTOR => ENUMF_SECTOR,
            FRAME_DUMMY => ENUMF_DUMMY,
            FRAME_TARGET => ENUMF_TARGET,
            FRAME_MODEL => ENUMF_MODEL,
            FRAME_USER => ENUMF_USER,
            FRAME_VOLUME => ENUMF_VOLUME,
            FRAME_JOINT => ENUMF_JOINT,
            FRAME_OCCLUDER => ENUMF_OCCLUDER,
            FRAME_AREA => ENUMF_AREA,
            FRAME_SHADOW => ENUMF_SHADOW,
            _ => 0,
        };
        (type_flags & bit) != 0
    }

    fn enum_subtree(
        &mut self,
        proc: fn(&mut CacheFrame, u32) -> I3dEnumRet,
        context: u32,
        flags: u32,
        mask: Option<&str>,
        depth: usize,
    ) -> u32 {
        if depth >= MAX_FRAME_DEPTH {
            return I3D_OK;
        }
        let name_ok = match mask {
            None => true,
            Some(m) => self.name.eq_ignore_ascii_case(m),
        };
        if self.matches_type_flags(flags) && name_ok {
            match proc(self, context) {
                I3dEnumRet::Cancel => return I3DERR_CANCELED,
                I3dEnumRet::SkipChildren => return I3D_OK,
                I3dEnumRet::Ok => {}
            }
        }
        for child in &mut self.children {
            if child.enum_subtree(proc, context, flags, mask, depth + 1) == I3DERR_CANCELED {
                return I3DERR_CANCELED;
            }
        }
        I3D_OK
    }
}

/// Model frame hierarchy (`I3D_model`) used by `C_I3D_model_cache::Duplicate`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ModelHierarchy {
    pub root: CacheFrame,
}

impl ModelHierarchy {
    /// Creates a new model hierarchy rooted at `root`.
    pub fn new(root: CacheFrame) -> Self {
        Self { root }
    }

    /// Duplicates `src`'s frame hierarchy into `self` (`I3D_model::DuplicateHierarchy`).
    ///
    /// Mirrors LS3DF `I3D_frame::Duplicate` + child cloning: copies frame metadata and child
    /// subtrees from `src` while preserving `self.root.user_data`.
    pub fn duplicate_hierarchy(&mut self, src: &ModelHierarchy) {
        self.root.name = src.root.name.clone();
        self.root.frame_type = src.root.frame_type;
        self.root.children = src.root.children.clone();
    }

    /// Enumerates all descendant frames matching `flags` and optional `mask` (`I3D_frame::EnumFrames`).
    pub fn enum_frames(
        &mut self,
        proc: fn(&mut CacheFrame, u32) -> I3dEnumRet,
        context: u32,
        flags: u32,
        mask: Option<&str>,
    ) -> u32 {
        for child in &mut self.root.children {
            if child.enum_subtree(proc, context, flags, mask, 0) == I3DERR_CANCELED {
                return I3DERR_CANCELED;
            }
        }
        I3D_OK
    }
}

/// Driver allocation host for `C_I3D_*_cache::CreateNew`.
pub trait CacheDriverHost {
    /// Allocates a new frame of `frame_type` (`driver->CreateFrame(frame_type)`).
    fn create_frame(&mut self, frame_type: u32) -> Option<u32>;
    /// Allocates a new animation set (`driver->CreateAnimationSet()`).
    fn create_animation_set(&mut self) -> Option<u32>;
}

/// Model cache specialization (`C_I3D_model_cache`, `game/I3D_cache.h:413`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ModelCache;

impl ModelCache {
    /// Duplicates `src` into `dst` and clears `m_UserData` on every enumerated frame in `dst`.
    ///
    /// Exact port of `C_I3D_model_cache::Duplicate` (`Game.exe` `0x005c23a0`, RVA `0x1c23a0`, `game/I3D_cache.h:418`).
    pub fn duplicate(&self, dst: &mut ModelHierarchy, src: &ModelHierarchy) {
        dst.duplicate_hierarchy(src);
        dst.enum_frames(Self::cb_clear_data, 0, ENUMF_ALL, None);
    }

    /// Enumeration callback that clears `frm->m_UserData = 0` and continues traversal.
    ///
    /// Exact port of `C_I3D_model_cache::cbClearData` (`Game.exe` `0x005c23d0`, RVA `0x1c23d0`, `game/I3D_cache.h:425`).
    pub fn cb_clear_data(frm: &mut CacheFrame, _context: u32) -> I3dEnumRet {
        frm.user_data = 0;
        I3dEnumRet::Ok
    }

    /// Allocates a new `FRAME_MODEL` via `driver->CreateFrame(FRAME_MODEL)`.
    ///
    /// Exact port of `C_I3D_model_cache::CreateNew` (`Game.exe` `0x005c23e0`, RVA `0x1c23e0`, `game/I3D_cache.h:432`).
    pub fn create_new<D: CacheDriverHost>(&self, driver: &mut D) -> Option<u32> {
        driver.create_frame(FRAME_MODEL)
    }
}

/// Sound cache specialization (`C_I3D_sound_cache`, `game/I3D_cache.h:439`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SoundCache;

impl SoundCache {
    /// Allocates a new `FRAME_SOUND` via `driver->CreateFrame(FRAME_SOUND)`.
    ///
    /// Exact port of `C_I3D_sound_cache::CreateNew` (`Game.exe` `0x005c2430`, RVA `0x1c2430`, `game/I3D_cache.h:454`).
    pub fn create_new<D: CacheDriverHost>(&self, driver: &mut D) -> Option<u32> {
        driver.create_frame(FRAME_SOUND)
    }
}

/// Animation cache specialization (`C_I3D_anim_cache`, `game/I3D_cache.h:465`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AnimCache;

impl AnimCache {
    /// Allocates a new `I3D_animation_set` via `driver->CreateAnimationSet()`.
    ///
    /// Exact port of `C_I3D_anim_cache::CreateNew` (`Game.exe` `0x005c2440`, RVA `0x1c2440`, `game/I3D_cache.h:472`).
    pub fn create_new<D: CacheDriverHost>(&self, driver: &mut D) -> Option<u32> {
        driver.create_animation_set()
    }
}

// ============================================================================
// Section 3: Main.cpp callbacks (`game/Main.cpp`, 2 functions)
// ============================================================================

/// Host operations invoked by the scene callback `cbScene`.
pub trait SceneCallbackHost {
    /// Renders queued debug/world lines (`DrawLines()`).
    fn draw_lines(&mut self);
    /// Clears the queued lines buffer (`ClearLines()`).
    fn clear_lines(&mut self);
    /// Draws HUD indicators (`mafiaIndicators.DrawAll()`).
    fn draw_indicators(&mut self);
    /// Returns whether `GM_Menu::activeMenuWindow` is non-null.
    fn has_active_menu_window(&self) -> bool;
    /// Draws the active menu window (`GM_Menu::activeMenuWindow->Draw(flags)`).
    fn draw_active_menu(&mut self, draw_flags: u32);
    /// Draws developer/script consoles (`ConsoleRender()`).
    fn console_render(&mut self);
}

/// Scene render-stage callback registered by `InitSystem`.
///
/// On `SCN_CALLBACK_POST_RENDER`, draws lines, clears lines, draws HUD indicators,
/// draws the active menu with `MENUDRAW_ALL` if present, and renders consoles.
/// On `SCN_CALLBACK_POST_SCENE` (or any other message), performs no work.
/// Always returns `0`.
///
/// Exact port of `cbScene` (`Game.exe` `0x005bd8d0`, RVA `0x1bd8d0`, `game/Main.cpp:227`).
pub fn cb_scene<H: SceneCallbackHost>(
    host: &mut H,
    message: u32,
    _param1: u32,
    _param2: u32,
) -> u32 {
    if message == SCN_CALLBACK_POST_RENDER {
        host.draw_lines();
        host.clear_lines();
        host.draw_indicators();
        if host.has_active_menu_window() {
            host.draw_active_menu(MENUDRAW_ALL);
        }
        host.console_render();
    }
    // `SCN_CALLBACK_POST_SCENE` and all other messages perform no action.
    0
}

/// Graphics settings subset mutated by `GraphErrorHandler` (`S_settings`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameSettings {
    pub texture_true_color: bool,
}

impl Default for GameSettings {
    fn default() -> Self {
        Self {
            texture_true_color: true,
        }
    }
}

/// Host operations invoked by `GraphErrorHandler` on `I3DERR_OUTOFMEM`.
pub trait GraphErrorHost {
    /// Persists updated settings (`SaveSettings(setting)`).
    fn save_settings(&mut self, settings: &GameSettings);
    /// Clears render target and z-buffer (`igraph->Clear(color, z, flags)`).
    fn igraph_clear(&mut self, color: u32, z: f32, flags: u32);
    /// Presents the cleared frame (`igraph->Present()`).
    fn igraph_present(&mut self);
    /// Returns `igraph ? igraph->GetMainHWND() : NULL`.
    fn igraph_main_hwnd(&self) -> Option<usize>;
    /// Displays the fatal error message box (`MessageBox(hwnd, text, caption, style)`).
    fn message_box(&mut self, hwnd: Option<usize>, text: &str, caption: Option<&str>, style: u32);
    /// Shuts down `IGraph` (`igraph->Close()`).
    fn igraph_close(&mut self);
    /// Terminates the process (`exit(code)`).
    fn exit_process(&mut self, code: i32);
}

/// IGraph error handler installed by `InitSystem`.
///
/// When `result == I3DERR_OUTOFMEM`, disables `setting.texture_true_color`, persists settings,
/// clears and presents the framebuffer, shows the `#8888` video memory overflow dialog with
/// `MB_ICONERROR`, closes `IGraph`, and exits with code `0`. All other results are ignored.
///
/// Exact port of `GraphErrorHandler` (`Game.exe` `0x005beb00`, RVA `0x1beb00`, `game/Main.cpp:620`).
pub fn graph_error_handler<H: GraphErrorHost>(
    host: &mut H,
    settings: &mut GameSettings,
    result: u32,
    _severity: u32,
    _message: &str,
) {
    if result == I3DERR_OUTOFMEM {
        settings.texture_true_color = false;
        host.save_settings(settings);
        host.igraph_clear(0, 1.0, D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER);
        host.igraph_present();
        let hwnd = host.igraph_main_hwnd();
        host.message_box(hwnd, VIDEO_MEMORY_OVERFLOW_TEXT, None, MB_ICONERROR);
        host.igraph_close();
        host.exit_process(0);
    }
}

// ============================================================================
// Section 4: Winstuff.cpp (`game/Winstuff.cpp`, 1 function)
// ============================================================================

/// Win32 `FindFirstFile` / `FindClose` host abstraction for deterministic handle-lifecycle testing.
pub trait FindFileHost {
    /// Mirrors `FindFirstFile(name, &data)`, returning `INVALID_FIND_HANDLE` (`-1`) if not found.
    fn find_first_file(&mut self, name: &str) -> i64;
    /// Mirrors `FindClose(handle)`.
    fn find_close(&mut self, handle: i64);
}

/// Tests whether `name` exists using a `FindFirstFile` / `FindClose` host.
///
/// Closes the handle if and only if `find_first_file` returns a value other than `INVALID_FIND_HANDLE`.
pub fn file_exists_with_host<H: FindFileHost>(host: &mut H, name: &str) -> bool {
    let find = host.find_first_file(name);
    if find == INVALID_FIND_HANDLE {
        return false;
    }
    host.find_close(find);
    true
}

/// Case-insensitive Win32-style `*`/`?` wildcard matcher over ASCII/UTF-8 characters.
fn wildcard_match_ci(pattern: &[char], text: &[char]) -> bool {
    let (mut p, mut t) = (0usize, 0usize);
    let mut star_p: Option<usize> = None;
    let mut star_t = 0usize;

    while t < text.len() {
        if p < pattern.len()
            && (pattern[p] == '?' || pattern[p].to_ascii_lowercase() == text[t].to_ascii_lowercase())
        {
            p += 1;
            t += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star_p = Some(p);
            p += 1;
            star_t = t;
        } else if let Some(sp) = star_p {
            p = sp + 1;
            star_t += 1;
            t = star_t;
        } else {
            return false;
        }
    }
    while p < pattern.len() && pattern[p] == '*' {
        p += 1;
    }
    p == pattern.len()
}

/// Tests whether the file or wildcard pattern `name` exists on disk.
///
/// Mirrors Win32 `FindFirstFile`/`FindClose` behavior in pure `std` without `unsafe`:
/// returns `false` for empty strings, checks `std::fs::metadata` directly for literal paths,
/// and scans the parent directory when the filename contains Win32 wildcards (`*` or `?`).
///
/// Exact port of `FileExists` (`Game.exe` `0x00566410`, RVA `0x166410`, `game/Winstuff.cpp:121`).
pub fn file_exists(name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    let path = Path::new(name);
    if !name.contains('*') && !name.contains('?') {
        return std::fs::metadata(path).is_ok();
    }
    let Some(file_pat) = path.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    let parent = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let Ok(entries) = std::fs::read_dir(parent) else {
        return false;
    };
    let pat_chars: Vec<char> = file_pat.chars().collect();
    for entry in entries.flatten() {
        if let Some(entry_name) = entry.file_name().to_str() {
            let text_chars: Vec<char> = entry_name.chars().collect();
            if wildcard_match_ci(&pat_chars, &text_chars) {
                return true;
            }
        }
    }
    false
}

// ============================================================================
// Section 5: mission/game.cpp (`game/mission/game.cpp`, 1 function)
// ============================================================================

/// Car sound priority entry (`S_car_snd`, `game/mission/game.cpp:7265`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CarSoundEntry {
    /// Handle identifying the `C_car` actor.
    pub car_id: u32,
    /// Squared distance from the active camera.
    pub dist: f32,
}

/// `qsort` comparator ordering car sound entries by ascending squared distance from the camera.
///
/// Preserves exact VC6 floating-point branch order:
/// - `0` if `a.dist == b.dist`
/// - `-1` if `a.dist < b.dist`
/// - `1` otherwise (including `a.dist > b.dist` and `NaN` operands)
///
/// Exact port of `compare_car_snd` (`Game.exe` `0x005ba0e0`, RVA `0x1ba0e0`, `game/mission/game.cpp:7272`).
pub fn compare_car_snd(a: &CarSoundEntry, b: &CarSoundEntry) -> i32 {
    if a.dist == b.dist {
        return 0;
    }
    if a.dist < b.dist {
        return -1;
    }
    1
}

// ============================================================================
// Section 6: ui/g_loadsave.cpp (`game/ui/g_loadsave.cpp`, 2 functions)
// ============================================================================

/// End-of-mission garage menu descriptor (`GM_GarageEndOfMission`, `game/ui/g_loadsave.cpp:3490`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GmGarageEndOfMission;

impl GmGarageEndOfMission {
    /// Returns the menu definition name `"garageendofmission"` (`tables\menu\garageendofmission.mnu`).
    ///
    /// Exact port of `GM_GarageEndOfMission::OnBeforeCreate`
    /// (`Game.exe` `0x0060d480`, RVA `0x20d480`, `game/ui/g_loadsave.cpp:3490`).
    pub fn on_before_create(&self) -> &'static str {
        GARAGE_END_OF_MISSION_MENU_NAME
    }
}

/// Garage car manager menu descriptor (`GM_GarageManager`, `game/ui/g_loadsave.cpp:3610`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GmGarageManager;

impl GmGarageManager {
    /// Returns the menu definition name `"garagemanager"` (`tables\menu\garagemanager.mnu`).
    ///
    /// Exact port of `GM_GarageManager::OnBeforeCreate`
    /// (`Game.exe` `0x0060da70`, RVA `0x20da70`, `game/ui/g_loadsave.cpp:3610`).
    pub fn on_before_create(&self) -> &'static str {
        GARAGE_MANAGER_MENU_NAME
    }
}

// ============================================================================
// Unit Tests (covering all 21 ported functions and edge cases)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::cmp::Ordering;
    use std::collections::BTreeMap;

    // ------------------------------------------------------------------------
    // Mock hosts for deterministic tests
    // ------------------------------------------------------------------------

    #[derive(Default)]
    struct MockSoundStorage {
        fail_open: bool,
        next_handle: u32,
        open_handles: Vec<u32>,
        closed_handles: Vec<u32>,
        files: BTreeMap<String, Vec<u8>>,
        handle_to_name: BTreeMap<u32, String>,
    }

    impl SoundTableStorage for MockSoundStorage {
        fn open_write(&mut self, name: &str) -> Option<u32> {
            if self.fail_open {
                return None;
            }
            self.next_handle += 1;
            let h = self.next_handle;
            self.open_handles.push(h);
            self.handle_to_name.insert(h, name.to_string());
            self.files.insert(name.to_string(), Vec::new());
            Some(h)
        }

        fn write(&mut self, handle: u32, data: &[u8]) {
            if let Some(buf) = self
                .handle_to_name
                .get(&handle)
                .and_then(|name| self.files.get_mut(name))
            {
                buf.extend_from_slice(data);
            }
        }

        fn close(&mut self, handle: u32) {
            self.closed_handles.push(handle);
        }
    }

    #[derive(Default)]
    struct MockSoundConstructHost {
        rnd_queue: Vec<i32>,
        rnd_idx: usize,
        open_result: u32,
        opened_files: Vec<String>,
        present_calls: usize,
        msg_boxes: Vec<(String, String, i32)>,
    }

    impl SoundConstructHost for MockSoundConstructHost {
        fn rnd(&mut self, _max: i32) -> i32 {
            let val = self.rnd_queue.get(self.rnd_idx).copied().unwrap_or(0);
            self.rnd_idx += 1;
            val
        }

        fn sound_cache_open(&mut self, sound: &mut SoundInstance, file_name: &str) -> u32 {
            self.opened_files.push(file_name.to_string());
            if self.open_result == I3D_OK {
                sound.opened_file = Some(file_name.to_string());
            }
            self.open_result
        }

        fn igraph_present(&mut self) {
            self.present_calls += 1;
        }

        fn msg_box(&mut self, text: &str, caption: &str, box_type: i32) {
            self.msg_boxes
                .push((text.to_string(), caption.to_string(), box_type));
        }
    }

    #[derive(Default)]
    struct MockCacheDriver {
        next_id: u32,
        fail_alloc: bool,
        requested_frame_types: Vec<u32>,
        anim_set_calls: usize,
    }

    impl CacheDriverHost for MockCacheDriver {
        fn create_frame(&mut self, frame_type: u32) -> Option<u32> {
            self.requested_frame_types.push(frame_type);
            if self.fail_alloc {
                return None;
            }
            self.next_id += 1;
            Some(self.next_id)
        }

        fn create_animation_set(&mut self) -> Option<u32> {
            self.anim_set_calls += 1;
            if self.fail_alloc {
                return None;
            }
            self.next_id += 1;
            Some(self.next_id)
        }
    }

    #[derive(Default)]
    struct MockSceneHost {
        active_menu: bool,
        events: Vec<String>,
    }

    impl SceneCallbackHost for MockSceneHost {
        fn draw_lines(&mut self) {
            self.events.push("draw_lines".to_string());
        }
        fn clear_lines(&mut self) {
            self.events.push("clear_lines".to_string());
        }
        fn draw_indicators(&mut self) {
            self.events.push("draw_indicators".to_string());
        }
        fn has_active_menu_window(&self) -> bool {
            self.active_menu
        }
        fn draw_active_menu(&mut self, draw_flags: u32) {
            self.events.push(format!("draw_menu:{draw_flags:#x}"));
        }
        fn console_render(&mut self) {
            self.events.push("console_render".to_string());
        }
    }

    #[derive(Default)]
    struct MockGraphErrorHost {
        hwnd: Option<usize>,
        events: Vec<String>,
        saved_true_color: Option<bool>,
    }

    impl GraphErrorHost for MockGraphErrorHost {
        fn save_settings(&mut self, settings: &GameSettings) {
            self.saved_true_color = Some(settings.texture_true_color);
            self.events
                .push(format!("save_settings:{}", settings.texture_true_color));
        }

        fn igraph_clear(&mut self, color: u32, z: f32, flags: u32) {
            self.events
                .push(format!("clear:{color}:{z:.1}:{flags:#x}"));
        }

        fn igraph_present(&mut self) {
            self.events.push("present".to_string());
        }

        fn igraph_main_hwnd(&self) -> Option<usize> {
            self.hwnd
        }

        fn message_box(
            &mut self,
            hwnd: Option<usize>,
            text: &str,
            caption: Option<&str>,
            style: u32,
        ) {
            self.events.push(format!(
                "msgbox:{hwnd:?}:{text}:{caption:?}:{style:#x}"
            ));
        }

        fn igraph_close(&mut self) {
            self.events.push("close".to_string());
        }

        fn exit_process(&mut self, code: i32) {
            self.events.push(format!("exit:{code}"));
        }
    }

    struct MockFindHost {
        return_handle: i64,
        queried: Vec<String>,
        closed: Vec<i64>,
    }

    impl FindFileHost for MockFindHost {
        fn find_first_file(&mut self, name: &str) -> i64 {
            self.queried.push(name.to_string());
            self.return_handle
        }

        fn find_close(&mut self, handle: i64) {
            self.closed.push(handle);
        }
    }

    // ------------------------------------------------------------------------
    // Tests: C_sound_table (10 functions)
    // ------------------------------------------------------------------------

    #[test]
    fn sound_table_add_group_assigns_sequential_ids_and_truncates_name() {
        let mut st = SoundTable::new();
        st.add_group("Weapons");
        st.add_group("0123456789012345678901234567890123456789");

        assert_eq!(st.next_group_id, 2);
        assert_eq!(st.sound_groups.len(), 2);
        assert_eq!(st.sound_groups[0].id, 0);
        assert_eq!(st.sound_groups[0].name_str(), "Weapons");
        assert_eq!(st.sound_groups[1].id, 1);
        assert_eq!(st.sound_groups[1].name_str().len(), SOUND_GROUP_NAME_LEN - 1);
        assert_eq!(st.sound_groups[1].name[SOUND_GROUP_NAME_LEN - 1], 0);
    }

    #[test]
    fn sound_table_del_group_deletes_matching_sounds_and_swap_removes_group() {
        let mut st = SoundTable::new();
        st.add_group("G0");
        st.add_group("G1");
        st.add_group("G2");
        st.add_sound("s0_g0", 0);
        st.add_sound("s1_g1", 1);
        st.add_sound("s2_g2", 2);
        st.add_sound("s3_g1", 1);

        // Out-of-bounds indices are no-ops.
        st.del_group(-1);
        st.del_group(3);
        assert_eq!(st.sound_groups.len(), 3);
        assert_eq!(st.get_num_sounds(), 4);

        // Delete G1 (index 1): removes s1_g1 and s3_g1, swaps G2 into index 1.
        st.del_group(1);
        assert_eq!(st.sound_groups.len(), 2);
        assert_eq!(st.sound_groups[0].name_str(), "G0");
        assert_eq!(st.sound_groups[1].name_str(), "G2");
        assert_eq!(st.get_num_sounds(), 2);
        assert!(st.get_table_from_idx(0).is_some());
        assert!(st.get_table_from_idx(1).is_none());
        assert!(st.get_table_from_idx(2).is_some());
        assert!(st.get_table_from_idx(3).is_none());
    }

    #[test]
    fn sound_table_add_sound_del_sound_get_num_sounds_and_get_table_from_idx() {
        let mut st = SoundTable::new();
        assert_eq!(st.get_num_sounds(), 0);

        st.add_sound("shot_pistol", 7);
        st.add_sound("shot_rifle", 7);
        st.add_sound("explosion", 9);

        assert_eq!(st.next_sound_id, 3);
        assert_eq!(st.get_num_sounds(), 3);

        // AddSound zeroes entry fields including `visible`.
        let Some(first) = st.get_table_from_idx(0) else {
            panic!("expected sound id 0");
        };
        assert_eq!(first.name.as_deref(), Some("shot_pistol"));
        assert_eq!(first.group, 7);
        assert!(!first.visible);
        assert_eq!(first.num_files, 0);
        assert_eq!(first.num_params, 0);
        assert!(st.get_table_from_idx(999).is_none());

        // DelSound removes in-place preserving order of remaining sounds.
        st.del_sound(1);
        assert_eq!(st.get_num_sounds(), 2);
        assert_eq!(st.tables[0].id, 0);
        assert_eq!(st.tables[1].id, 2);

        // Deleting missing ID is a no-op.
        st.del_sound(1);
        assert_eq!(st.get_num_sounds(), 2);

        // Reverse scan on GetTableFromIDX returns the last matching entry when IDs collide.
        st.tables.push(SoundTableEntry {
            name: Some("dup_tail".to_string()),
            id: 2,
            ..SoundTableEntry::default()
        });
        let Some(dup) = st.get_table_from_idx(2) else {
            panic!("expected duplicate sound id 2");
        };
        assert_eq!(dup.name.as_deref(), Some("dup_tail"));
    }

    #[test]
    fn sound_table_optimalize_table_selection_sorts_files_by_probability() {
        let mut entry = SoundTableEntry {
            num_files: 4,
            file_names: [
                Some("d.wav".to_string()),
                Some("a.wav".to_string()),
                Some("c.wav".to_string()),
                Some("b.wav".to_string()),
                Some("untouched.wav".to_string()),
                None,
            ],
            file_probability: [100, 20, 75, 50, 1, 0],
            ..SoundTableEntry::default()
        };

        SoundTable::optimalize_table(&mut entry);

        assert_eq!(entry.file_probability, [20, 50, 75, 100, 1, 0]);
        assert_eq!(entry.file_names[0].as_deref(), Some("a.wav"));
        assert_eq!(entry.file_names[1].as_deref(), Some("b.wav"));
        assert_eq!(entry.file_names[2].as_deref(), Some("c.wav"));
        assert_eq!(entry.file_names[3].as_deref(), Some("d.wav"));
        assert_eq!(entry.file_names[4].as_deref(), Some("untouched.wav"));

        // Edge cases: 0 and 1 files do not panic or modify state.
        let mut empty = SoundTableEntry::default();
        SoundTable::optimalize_table(&mut empty);
        assert_eq!(empty.num_files, 0);

        let mut single = SoundTableEntry {
            num_files: 1,
            file_names: [Some("only.wav".to_string()), None, None, None, None, None],
            file_probability: [100, 0, 0, 0, 0, 0],
            ..SoundTableEntry::default()
        };
        SoundTable::optimalize_table(&mut single);
        assert_eq!(single.file_names[0].as_deref(), Some("only.wav"));
    }

    #[test]
    fn sound_table_save_tables_writes_exact_version_2_format_and_round_trips() {
        let mut st = SoundTable::new();
        st.add_group("Ambient");
        st.add_sound("fire_burn", 0);
        if let Some(entry) = st.get_table_from_idx_mut(0) {
            entry.num_files = 2;
            entry.file_names[0] = Some("fire1.wav".to_string());
            entry.file_probability[0] = 40;
            entry.file_names[1] = Some("fire2.wav".to_string());
            entry.file_probability[1] = 100;
            entry.num_params = 1;
            entry.params[0] = SoundParam {
                sound_type: SOUNDPARAM_POINT,
                near_range: 1.5,
                far_range: 25.0,
                mid: 0.5,
                mid_vol: 0.75,
                in_angle: 30.0,
                out_angle: 90.0,
                volume: 0.9,
                out_vol: 0.2,
            };
        }

        // Failed open returns without writing or closing.
        let mut fail_storage = MockSoundStorage {
            fail_open: true,
            ..MockSoundStorage::default()
        };
        st.save_tables(&mut fail_storage, "tables\\sounds.dat");
        assert!(fail_storage.files.is_empty());
        assert!(fail_storage.closed_handles.is_empty());

        // Successful save writes exact binary layout and closes handle.
        let mut storage = MockSoundStorage::default();
        st.save_tables(&mut storage, "tables\\sounds.dat");
        assert_eq!(storage.open_handles, vec![1]);
        assert_eq!(storage.closed_handles, vec![1]);

        let Some(bytes) = storage.files.get("tables\\sounds.dat") else {
            panic!("expected saved bytes");
        };
        // Header: version(4) + next_group_id(4) + next_sound_id(4) + num_groups(4) + 1*36
        // + num_tables(4) + name_len(4) + "fire_burn"(9) + id(4) + group(4) + num_files(1) + num_params(1)
        // + (4+9+4) + (4+9+4) + 1*36 = 16 + 36 + 4 + 23 + 34 + 36 = 149 bytes.
        assert_eq!(bytes.len(), 149);
        assert_eq!(i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]), 2);

        // Round-trip through LoadTables semantics.
        let mut loaded = SoundTable::new();
        assert!(loaded.load_tables_from_bytes(bytes));
        assert_eq!(loaded.next_group_id, 1);
        assert_eq!(loaded.next_sound_id, 1);
        assert!(loaded.sound_groups.is_empty()); // LoadTables skips editor groups
        assert_eq!(loaded.get_num_sounds(), 1);
        let Some(loaded_entry) = loaded.get_table_from_idx(0) else {
            panic!("expected loaded sound 0");
        };
        assert_eq!(loaded_entry.name, None); // LoadTables skips editor name
        assert!(loaded_entry.visible);
        assert_eq!(loaded_entry.num_files, 2);
        assert_eq!(loaded_entry.file_names[0].as_deref(), Some("fire1.wav"));
        assert_eq!(loaded_entry.file_names[1].as_deref(), Some("fire2.wav"));
        assert_eq!(loaded_entry.file_probability[0], 40);
        assert_eq!(loaded_entry.file_probability[1], 100);
        assert_eq!(loaded_entry.num_params, 1);
        assert_eq!(loaded_entry.params[0].sound_type, SOUNDPARAM_POINT);
        assert_eq!(loaded_entry.params[0].near_range.to_bits(), 1.5_f32.to_bits());
        assert_eq!(loaded_entry.params[0].far_range.to_bits(), 25.0_f32.to_bits());
        assert_eq!(loaded_entry.params[0].out_vol.to_bits(), 0.2_f32.to_bits());
    }

    #[test]
    fn sound_table_test_construct_sound_and_clear_invisible_flag() {
        let mut st = SoundTable::new();
        st.add_sound("multi", 0);
        if let Some(entry) = st.get_table_from_idx_mut(0) {
            entry.num_files = 2;
            entry.file_names[0] = Some("low.wav".to_string());
            entry.file_probability[0] = 30;
            entry.file_names[1] = Some("high.wav".to_string());
            entry.file_probability[1] = 80;
            entry.num_params = 4;
            entry.params[0] = SoundParam {
                sound_type: SOUNDPARAM_AMBIENT,
                near_range: 1.0,
                far_range: 10.0,
                mid: 0.4,
                mid_vol: 0.6,
                in_angle: 15.0,
                out_angle: 45.0,
                volume: 0.8,
                out_vol: 0.3,
            };
            entry.params[1] = SoundParam {
                sound_type: SOUNDPARAM_SPOT,
                volume: 0.5,
                ..SoundParam::default()
            };
            entry.params[2] = SoundParam {
                sound_type: SOUNDPARAM_VOLUME,
                volume: 0.7,
                ..SoundParam::default()
            };
            entry.params[3] = SoundParam {
                sound_type: SOUNDPARAM_POINT,
                volume: 1.0,
                ..SoundParam::default()
            };
        }

        let mut host = MockSoundConstructHost {
            rnd_queue: vec![95, 0], // r=95 > 80 clamps f to last index (1 -> "high.wav"); param 0 (ambient)
            open_result: I3D_OK,
            ..MockSoundConstructHost::default()
        };
        let mut snd = SoundInstance::default();

        // Initially `visible == false` right after `add_sound`, so construction fails.
        assert!(!st.test_construct_sound(&mut host, &mut snd, 0));

        // ClearInvisibleFlag restores visibility for all entries.
        st.clear_invisible_flag();
        assert!(st.test_construct_sound(&mut host, &mut snd, 0));
        assert_eq!(snd.opened_file.as_deref(), Some("high.wav"));
        assert_eq!(snd.sound_type, Some(I3DSOUND_AMBIENT));
        assert_eq!(snd.near_range.to_bits(), 1.0_f32.to_bits());
        assert_eq!(snd.far_range.to_bits(), 10.0_f32.to_bits());
        assert_eq!(snd.out_vol.to_bits(), 0.3_f32.to_bits());

        // Test SOUNDPARAM_VOLUME triggers Present() + MsgBox without setting sound_type.
        let mut vol_host = MockSoundConstructHost {
            rnd_queue: vec![10, 2], // r=10 <= 30 -> "low.wav"; param 2 -> SOUNDPARAM_VOLUME
            open_result: I3D_OK,
            ..MockSoundConstructHost::default()
        };
        let mut vol_snd = SoundInstance::default();
        assert!(st.test_construct_sound(&mut vol_host, &mut vol_snd, 0));
        assert_eq!(vol_snd.opened_file.as_deref(), Some("low.wav"));
        assert_eq!(vol_snd.sound_type, None);
        assert_eq!(vol_host.present_calls, 1);
        assert_eq!(
            vol_host.msg_boxes,
            vec![(
                SOUND_VOLUME_NOT_EXIST_TEXT.to_string(),
                SOUND_CONSTRUCT_CAPTION.to_string(),
                MSGBOX_OK,
            )]
        );

        // Failed open clears `visible = false` and returns false.
        let mut fail_host = MockSoundConstructHost {
            rnd_queue: vec![0, 3],
            open_result: I3DERR_NOFILE,
            ..MockSoundConstructHost::default()
        };
        let mut fail_snd = SoundInstance::default();
        assert!(!st.test_construct_sound(&mut fail_host, &mut fail_snd, 0));
        assert!(!st.tables[0].visible);

        // ClearInvisibleFlag re-enables it for subsequent calls.
        st.clear_invisible_flag();
        assert!(st.tables[0].visible);
        assert!(!st.test_construct_sound(&mut fail_host, &mut fail_snd, 42));
    }

    // ------------------------------------------------------------------------
    // Tests: C_I3D_*_cache derived methods (5 functions)
    // ------------------------------------------------------------------------

    #[test]
    fn model_cache_duplicate_and_cb_clear_data_clear_all_cloned_children() {
        let mut wheel = CacheFrame::new("wheel_fl", FRAME_VISUAL, 0x1111);
        wheel
            .children
            .push(CacheFrame::new("hubcap", FRAME_DUMMY, 0x2222));
        let mut src_root = CacheFrame::new("car_root", FRAME_MODEL, 0x9999);
        src_root.children.push(wheel);
        src_root
            .children
            .push(CacheFrame::new("engine_snd", FRAME_SOUND, 0x3333));
        let src = ModelHierarchy::new(src_root);

        let mut dst = ModelHierarchy::new(CacheFrame::new("empty", FRAME_MODEL, 0x7777));
        let cache = ModelCache;
        cache.duplicate(&mut dst, &src);

        // Hierarchy duplicated, every descendant's user_data cleared, dst root's own user_data untouched.
        assert_eq!(dst.root.name, "car_root");
        assert_eq!(dst.root.user_data, 0x7777);
        assert_eq!(dst.root.children.len(), 2);
        assert_eq!(dst.root.children[0].name, "wheel_fl");
        assert_eq!(dst.root.children[0].user_data, 0);
        assert_eq!(dst.root.children[0].children[0].name, "hubcap");
        assert_eq!(dst.root.children[0].children[0].user_data, 0);
        assert_eq!(dst.root.children[1].name, "engine_snd");
        assert_eq!(dst.root.children[1].user_data, 0);

        // Source hierarchy remains unmodified.
        assert_eq!(src.root.children[0].user_data, 0x1111);
        assert_eq!(src.root.children[0].children[0].user_data, 0x2222);
        assert_eq!(src.root.children[1].user_data, 0x3333);

        // Direct test of cb_clear_data.
        let mut single = CacheFrame::new("direct", FRAME_DUMMY, 0xdead_beef);
        assert_eq!(ModelCache::cb_clear_data(&mut single, 123), I3dEnumRet::Ok);
        assert_eq!(single.user_data, 0);
    }

    #[test]
    fn caches_create_new_request_exact_driver_types() {
        let mut driver = MockCacheDriver::default();

        assert_eq!(ModelCache.create_new(&mut driver), Some(1));
        assert_eq!(SoundCache.create_new(&mut driver), Some(2));
        assert_eq!(AnimCache.create_new(&mut driver), Some(3));
        assert_eq!(driver.requested_frame_types, vec![FRAME_MODEL, FRAME_SOUND]);
        assert_eq!(driver.anim_set_calls, 1);

        driver.fail_alloc = true;
        assert_eq!(ModelCache.create_new(&mut driver), None);
        assert_eq!(SoundCache.create_new(&mut driver), None);
        assert_eq!(AnimCache.create_new(&mut driver), None);
    }

    // ------------------------------------------------------------------------
    // Tests: Main.cpp callbacks (2 functions)
    // ------------------------------------------------------------------------

    #[test]
    fn cb_scene_dispatches_post_render_in_exact_order_and_ignores_other_stages() {
        let mut host = MockSceneHost {
            active_menu: true,
            events: Vec::new(),
        };
        assert_eq!(cb_scene(&mut host, SCN_CALLBACK_POST_RENDER, 0, 0), 0);
        assert_eq!(
            host.events,
            vec![
                "draw_lines",
                "clear_lines",
                "draw_indicators",
                "draw_menu:0xffffffff",
                "console_render",
            ]
        );

        let mut host_no_menu = MockSceneHost {
            active_menu: false,
            events: Vec::new(),
        };
        assert_eq!(cb_scene(&mut host_no_menu, SCN_CALLBACK_POST_RENDER, 1, 2), 0);
        assert_eq!(
            host_no_menu.events,
            vec!["draw_lines", "clear_lines", "draw_indicators", "console_render"]
        );

        let mut host_other = MockSceneHost {
            active_menu: true,
            events: Vec::new(),
        };
        assert_eq!(cb_scene(&mut host_other, SCN_CALLBACK_POST_SCENE, 0, 0), 0);
        assert_eq!(cb_scene(&mut host_other, SCN_CALLBACK_PRE_RENDER, 0, 0), 0);
        assert!(host_other.events.is_empty());
    }

    #[test]
    fn graph_error_handler_handles_out_of_mem_and_ignores_other_errors() {
        let mut settings = GameSettings {
            texture_true_color: true,
        };
        let mut host = MockGraphErrorHost {
            hwnd: Some(0x1234),
            ..MockGraphErrorHost::default()
        };

        // Non-OOM results are ignored completely.
        graph_error_handler(&mut host, &mut settings, I3D_OK, ERR_INFO, "ok");
        graph_error_handler(&mut host, &mut settings, I3DERR_GENERIC, ERR_FATAL, "generic");
        assert!(settings.texture_true_color);
        assert!(host.events.is_empty());

        // I3DERR_OUTOFMEM executes exact shutdown sequence.
        graph_error_handler(&mut host, &mut settings, I3DERR_OUTOFMEM, ERR_ERROR, "oom");
        assert!(!settings.texture_true_color);
        assert_eq!(host.saved_true_color, Some(false));
        assert_eq!(
            host.events,
            vec![
                "save_settings:false",
                "clear:0:1.0:0x3",
                "present",
                "msgbox:Some(4660):error: #8888\r\nVideo memory overflow...:None:0x10",
                "close",
                "exit:0",
            ]
        );

        // Null igraph HWND passes None cleanly.
        let mut host_null_hwnd = MockGraphErrorHost {
            hwnd: None,
            ..MockGraphErrorHost::default()
        };
        let mut settings2 = GameSettings::default();
        graph_error_handler(
            &mut host_null_hwnd,
            &mut settings2,
            I3DERR_OUTOFMEM,
            ERR_FATAL,
            "",
        );
        assert_eq!(
            host_null_hwnd.events[3],
            "msgbox:None:error: #8888\r\nVideo memory overflow...:None:0x10"
        );
    }

    // ------------------------------------------------------------------------
    // Tests: Winstuff.cpp FileExists (1 function)
    // ------------------------------------------------------------------------

    #[test]
    fn file_exists_checks_literal_wildcard_and_find_handle_lifecycle() {
        // Host handle lifecycle: valid handle is closed; invalid handle is not closed.
        let mut found_host = MockFindHost {
            return_handle: 42,
            queried: Vec::new(),
            closed: Vec::new(),
        };
        assert!(file_exists_with_host(&mut found_host, "C:\\MafiaGame\\a1.dta"));
        assert_eq!(found_host.queried, vec!["C:\\MafiaGame\\a1.dta"]);
        assert_eq!(found_host.closed, vec![42]);

        let mut missing_host = MockFindHost {
            return_handle: INVALID_FIND_HANDLE,
            queried: Vec::new(),
            closed: Vec::new(),
        };
        assert!(!file_exists_with_host(&mut missing_host, "Z:\\missing.dta"));
        assert!(missing_host.closed.is_empty());

        // Real filesystem checks via pure std::fs in temp_dir.
        assert!(!file_exists(""));

        let pid = std::process::id();
        let temp_dir = std::env::temp_dir();
        let file_name = format!("lhr_vc6_file_exists_test_{pid}.tmp");
        let full_path = temp_dir.join(&file_name);
        let wildcard_path = temp_dir.join(format!("lhr_vc6_file_exists_test_{pid}.*"));

        if let Some(full_str) = full_path.to_str() {
            let _ = std::fs::remove_file(&full_path);
            assert!(!file_exists(full_str));
            if std::fs::write(&full_path, b"mafia").is_ok() {
                assert!(file_exists(full_str));
                if let Some(wild_str) = wildcard_path.to_str() {
                    assert!(file_exists(wild_str));
                }
                let _ = std::fs::remove_file(&full_path);
                assert!(!file_exists(full_str));
            }
        }
    }

    // ------------------------------------------------------------------------
    // Tests: mission/game.cpp compare_car_snd (1 function)
    // ------------------------------------------------------------------------

    #[test]
    fn compare_car_snd_orders_by_distance_with_exact_vc6_float_semantics() {
        let near = CarSoundEntry { car_id: 1, dist: 4.0 };
        let mid = CarSoundEntry { car_id: 2, dist: 16.0 };
        let far = CarSoundEntry { car_id: 3, dist: 100.0 };
        let neg_zero = CarSoundEntry { car_id: 4, dist: -0.0 };
        let pos_zero = CarSoundEntry { car_id: 5, dist: 0.0 };
        let nan_entry = CarSoundEntry { car_id: 6, dist: f32::NAN };

        assert_eq!(compare_car_snd(&near, &mid), -1);
        assert_eq!(compare_car_snd(&mid, &mid), 0);
        assert_eq!(compare_car_snd(&far, &mid), 1);
        assert_eq!(compare_car_snd(&neg_zero, &pos_zero), 0);
        assert_eq!(compare_car_snd(&nan_entry, &near), 1);
        assert_eq!(compare_car_snd(&near, &nan_entry), 1);

        let mut list = [far, near, mid];
        list.sort_by(|a, b| match compare_car_snd(a, b) {
            x if x < 0 => Ordering::Less,
            0 => Ordering::Equal,
            _ => Ordering::Greater,
        });
        assert_eq!(list.map(|e| e.car_id), [1, 2, 3]);
    }

    // ------------------------------------------------------------------------
    // Tests: ui/g_loadsave.cpp garage menu descriptors (2 functions)
    // ------------------------------------------------------------------------

    #[test]
    fn garage_menus_on_before_create_return_exact_menu_names() {
        let end_of_mission = GmGarageEndOfMission;
        let manager = GmGarageManager;
        assert_eq!(end_of_mission.on_before_create(), "garageendofmission");
        assert_eq!(manager.on_before_create(), "garagemanager");
    }
}
