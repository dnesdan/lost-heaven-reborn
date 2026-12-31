#![forbid(unsafe_code)]
//! Day 4 VC6 Parity Port — RaceCam, Racing tail, Carcyclopedia Menu & Menu tail (`Game.exe`).
//!
//! Faithful pure-std behavioral ports of all 11 missing VC6-matched functions across 6 files:
//! - `game/camera/c_racecam.cpp` (3 functions):
//!   - `C_racecam::Init` (`0x00596250`, RVA `0x196250`)
//!   - `C_racecam::SaveData` (`0x005962b0`, RVA `0x1962b0`)
//!   - `C_racecam::DuplicateFrom` (`0x00596360`, RVA `0x196360`)
//! - `game/ui/racing.cpp` (3 functions):
//!   - `compareQtime` (`0x00552a20`, RVA `0x152a20`)
//!   - `compareChampPoint` (`0x00552a80`, RVA `0x152a80`)
//!   - `comparePos` (`0x00552aa0`, RVA `0x152aa0`)
//! - `game/ui/g_m_carc.cpp` (2 functions):
//!   - `GM_Carcyclopedia::OnCreate` (`0x005d7680`, RVA `0x1d7680`)
//!   - `GM_Carcyclopedia::OnTick` (`0x005d7b10`, RVA `0x1d7b10`)
//! - `game/ui/g_m_carc.h` (1 function):
//!   - `GM_Carcyclopedia::OnBeforeCreate` (`0x005bf510`, RVA `0x1bf510`)
//! - `game/ui/unnamed_114.cpp` (1 function):
//!   - `S_unknown_2508::S_unknown_2508` (`0x0060f850`, RVA `0x20f850`)
//! - `game/ui/g_menu.h` (1 function):
//!   - `GM_Menu::OnKey` (`0x005498f0`, RVA `0x1498f0`)

use std::cmp::Ordering;

// ============================================================================
// Exact VC6 Engine & Game Constants
// ============================================================================

/// Engine `PI` (`ls3df/I3D/I3d_math.h:11`: `#define PI 3.1415927f`, IEEE-754 bits `0x4049_0fdb`).
pub const PI: f32 = std::f32::consts::PI;

/// Actor type for `C_racecam` (`ACTOR_RACECAM`, `game/actors/C_actor.h:47`).
pub const ACTOR_RACECAM: u32 = 0x1c;

/// Actor states (`ACTSTATE_*`, `game/actors/C_actor.h:67-69`).
pub const ACTSTATE_ACTIVE: u32 = 0;
pub const ACTSTATE_INACTIVE: u32 = 1;
pub const ACTSTATE_NONE: u32 = 2;

/// Frame enumeration flags (`ENUMF_*`, `ls3df/I3D/I3d_common.h:221-238`).
pub const ENUMF_TARGET: u32 = 0x0040;
pub const ENUMF_ALL: u32 = 0xffff;

/// Serialized x86 byte size of `G_RaceCamera` (`0x18`, `game/camera/g_camera.h:24`).
pub const RACE_CAMERA_DISK_SIZE: usize = 0x18;

/// Default `C_racecam::Init` camera parameters (`game/camera/c_racecam.cpp:32-34`).
pub const RACE_CAMERA_DEFAULT_UNKNOWN_4: f32 = 70.0;
pub const RACE_CAMERA_DEFAULT_UNKNOWN_8: f32 = 70.0;
pub const RACE_CAMERA_DEFAULT_UNKNOWN_C: f32 = 1.0;

/// Camera mode for the car encyclopedia (`CAMERA_MENU`, `game/camera/g_camera.h:59`).
pub const CAMERA_MENU: u32 = 24;

/// `GM_Menu::flags` parent-draw bit (`MENUF_DRAW_PARENT`, `game/ui/g_menu.h:15`).
pub const MENUF_DRAW_PARENT: u32 = 0x0001_0000;

/// Close code passed by `GM_Menu::OnKey` on Escape (`(uint)-1`, `game/ui/g_menu.h:193`).
pub const MENU_CLOSE_CANCEL: u32 = u32::MAX;

/// Car encyclopedia menu item IDs (`CARC_*`, `game/ui/g_m_carc.h:12-19`).
pub const CARC_WINDOW_LIST: u32 = 1;
pub const CARC_WINDOW_SHOW: u32 = 2;
pub const CARC_VIEW: u32 = 3;
pub const CARC_LIST: u32 = 20;
pub const CARC_NAME: u32 = 50;
pub const CARC_SECOND_NAME: u32 = 51;
pub const CARC_DESCRIPTION: u32 = 52;
pub const CARC_COLORS: u32 = 102;

/// Car encyclopedia always-enabled car bit (`CARC_ALWAYS = 1 << ('Z' - 'A')`, `game/ui/g_m_carc.cpp:25`).
pub const CARC_ALWAYS: u32 = 1u32 << (b'Z' - b'A');

/// Default turntable angular velocity in degrees per second (`CARC_SPEED = 1000.0f / 60.0f`, `game/ui/g_m_carc.cpp:28`).
pub const CARC_SPEED: f32 = 1000.0 / 60.0;

/// Exact scene/menu string literals used by `GM_Carcyclopedia`.
pub const CARC_MENU_NAME: &str = "carcyclopedia";
pub const CARC_TURNTABLE_FRAME: &str = "NGon02";
pub const CARC_AUTOSALON_FRAME: &str = "autosalon";
pub const CARC_AUTOSALON2_FRAME: &str = "autosalon2";
pub const CARC_MODEL_NAME: &str = "CarcCar";

/// DirectInput key scancodes used by `GM_Menu::OnKey` and `GM_Carcyclopedia::OnTick`.
pub const DIK_ESCAPE: u8 = 0x01;
pub const DIK_UP: u8 = 0xc8;
pub const DIK_LEFT: u8 = 0xcb;
pub const DIK_RIGHT: u8 = 0xcd;
pub const DIK_DOWN: u8 = 0xd0;

/// `S_unknown_2508` table size and constructor defaults (`game/ui/unnamed_114.cpp:12-13`).
pub const UNKNOWN_2508_SIZE: usize = 0x2500;
pub const UNKNOWN_2508_DEFAULT: u32 = 25;
pub const UNKNOWN_2508_TOTAL_SIZE: usize = 0x2508;

// ============================================================================
// Shared 3D Vector (`S_vector`)
// ============================================================================

/// Minimal 3D vector mirroring `S_vector` (`ls3df/I3D/I3d_math.h:61`).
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
    pub const UNIT_X: Self = Self {
        x: 1.0,
        y: 0.0,
        z: 0.0,
    };
    pub const UNIT_Y: Self = Self {
        x: 0.0,
        y: 1.0,
        z: 0.0,
    };

    #[inline]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    #[inline]
    pub fn scale(self, s: f32) -> Self {
        Self {
            x: self.x * s,
            y: self.y * s,
            z: self.z * s,
        }
    }

    #[inline]
    pub fn add(self, rhs: Self) -> Self {
        Self {
            x: self.x + rhs.x,
            y: self.y + rhs.y,
            z: self.z + rhs.z,
        }
    }
}

// ============================================================================
// Section 1: C_racecam (`game/camera/c_racecam.cpp`, 3 functions)
// ============================================================================

/// Race camera payload (`G_RaceCamera`, 0x18 bytes, `game/camera/g_camera.h:24-35`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RaceCamera {
    /// Actor frame handle (`I3D_frame *frame`, offset `0x00`; `0` when null on disk).
    pub frame: Option<u32>,
    /// Offset `0x04` (initialized to `70.0f` by `C_racecam::Init`).
    pub unknown_4: f32,
    /// Offset `0x08` (initialized to `70.0f` by `C_racecam::Init`).
    pub unknown_8: f32,
    /// Offset `0x0c` (initialized to `1.0f` by `C_racecam::Init`).
    pub unknown_c: f32,
    /// Lower gate bound (`int gate_from`, offset `0x10`).
    pub gate_from: i32,
    /// Upper gate bound (`int gate_to`, offset `0x14`).
    pub gate_to: i32,
}

impl RaceCamera {
    /// Serializes `G_RaceCamera` in exact 24-byte x86 little-endian layout.
    pub fn to_disk_bytes(&self) -> [u8; RACE_CAMERA_DISK_SIZE] {
        let mut out = [0u8; RACE_CAMERA_DISK_SIZE];
        let frame_raw = self.frame.unwrap_or(0);
        out[0..4].copy_from_slice(&frame_raw.to_le_bytes());
        out[4..8].copy_from_slice(&self.unknown_4.to_le_bytes());
        out[8..12].copy_from_slice(&self.unknown_8.to_le_bytes());
        out[12..16].copy_from_slice(&self.unknown_c.to_le_bytes());
        out[16..20].copy_from_slice(&self.gate_from.to_le_bytes());
        out[20..24].copy_from_slice(&self.gate_to.to_le_bytes());
        out
    }

    /// Deserializes `G_RaceCamera` from exact 24-byte x86 little-endian layout.
    pub fn from_disk_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < RACE_CAMERA_DISK_SIZE {
            return None;
        }
        let frame_raw = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        let frame = if frame_raw == 0 {
            None
        } else {
            Some(frame_raw)
        };
        Some(Self {
            frame,
            unknown_4: f32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]),
            unknown_8: f32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]),
            unknown_c: f32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]),
            gate_from: i32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]),
            gate_to: i32::from_le_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]),
        })
    }
}

/// Chunk write sink matching `C_chunk::Write` (`game/C_chunk.h`).
pub trait ChunkWriter {
    fn write_bytes(&mut self, data: &[u8]) -> bool;
}

/// In-memory byte sink implementing `ChunkWriter`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MemoryChunk {
    pub bytes: Vec<u8>,
}

impl ChunkWriter for MemoryChunk {
    fn write_bytes(&mut self, data: &[u8]) -> bool {
        self.bytes.extend_from_slice(data);
        true
    }
}

/// Scene and mission host surface required by `C_actor::Init` / `C_racecam::Init`.
pub trait RaceCamInitHost {
    /// Returns the actor ID currently bound to `frame`, if any (`GetFrameActor(frm)`).
    fn frame_actor(&self, frame: u32) -> Option<u32>;
    /// Clears `frame->m_UserData = 0`.
    fn clear_frame_user_data(&mut self, frame: u32);
    /// Increments and returns `++act_mission->last_actor_number`.
    fn next_actor_number(&mut self) -> i32;
    /// Searches `parent` for a child frame named `name` with `enum_flags`.
    fn find_child_frame(&self, parent: u32, name: &str, enum_flags: u32) -> Option<u32>;
    /// Enables or disables `frame` (`I3D_frame::SetOn`).
    fn set_frame_on(&mut self, frame: u32, on: bool);
}

/// Race camera actor (`C_racecam`, `game/camera/c_racecam.h` & `c_racecam.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct RaceCamActor {
    /// Distinct actor identity used to verify `GetFrameActor(frm) != this`.
    pub actor_id: u32,
    /// `C_actor::type` (`ACTOR_RACECAM`).
    pub actor_type: u32,
    /// `C_actor::frame`.
    pub frame: Option<u32>,
    /// `C_actor::number` assigned by `C_actor::Init`.
    pub number: i32,
    /// `C_actor::own_frame` cleared by `C_actor::Init`.
    pub own_frame: bool,
    /// `C_actor::act_state`.
    pub act_state: u32,
    /// `C_racecam::race_camera` (offset `0x70`).
    pub race_camera: RaceCamera,
}

impl Default for RaceCamActor {
    fn default() -> Self {
        Self::new(0)
    }
}

impl RaceCamActor {
    /// Constructs a `C_racecam` (`type = ACTOR_RACECAM`).
    pub fn new(actor_id: u32) -> Self {
        Self {
            actor_id,
            actor_type: ACTOR_RACECAM,
            frame: None,
            number: 0,
            own_frame: false,
            act_state: ACTSTATE_ACTIVE,
            race_camera: RaceCamera::default(),
        }
    }

    /// Faithful port of `C_racecam::Init` (`Game.exe 0x00596250`, RVA `0x196250`,
    /// `game/camera/c_racecam.cpp:25`).
    ///
    /// Rejects null frames and frames already bound to another actor (via `C_actor::Init`),
    /// clears `m_UserData`, assigns the next mission actor number, hides `"targetE"` and
    /// `"targetN"` child targets (`ENUMF_TARGET`), activates the actor, and initializes
    /// `race_camera` with defaults `(70.0, 70.0, 1.0, 0, 0, frm)`.
    pub fn init(&mut self, frm: Option<u32>, host: &mut dyn RaceCamInitHost) -> bool {
        let Some(frame_id) = frm else {
            return false;
        };
        // Base C_actor::Init(frm) (`game/actors/C_actor.cpp:940`):
        if host
            .frame_actor(frame_id)
            .is_some_and(|existing| existing != self.actor_id)
        {
            return false;
        }
        self.frame = Some(frame_id);
        host.clear_frame_user_data(frame_id);
        self.number = host.next_actor_number();
        self.own_frame = false;
        if let Some(target_e) = host.find_child_frame(frame_id, "targetE", ENUMF_TARGET) {
            host.set_frame_on(target_e, false);
        }
        if let Some(target_n) = host.find_child_frame(frame_id, "targetN", ENUMF_TARGET) {
            host.set_frame_on(target_n, false);
        }
        self.act_state = ACTSTATE_ACTIVE;

        // C_racecam::Init body (`game/camera/c_racecam.cpp:32-38`):
        self.race_camera.unknown_4 = RACE_CAMERA_DEFAULT_UNKNOWN_4;
        self.race_camera.unknown_8 = RACE_CAMERA_DEFAULT_UNKNOWN_8;
        self.race_camera.unknown_c = RACE_CAMERA_DEFAULT_UNKNOWN_C;
        self.race_camera.gate_from = 0;
        self.race_camera.gate_to = 0;
        self.race_camera.frame = Some(frame_id);
        true
    }

    /// Faithful port of `C_racecam::SaveData` (`Game.exe 0x005962b0`, RVA `0x1962b0`,
    /// `game/camera/c_racecam.cpp:41`).
    ///
    /// Writes the exact 24-byte `G_RaceCamera` payload to `chunk` and returns `true`.
    pub fn save_data(&self, chunk: &mut dyn ChunkWriter) -> bool {
        let bytes = self.race_camera.to_disk_bytes();
        let _ = chunk.write_bytes(&bytes);
        true
    }

    /// Faithful port of `C_racecam::DuplicateFrom` (`Game.exe 0x00596360`, RVA `0x196360`,
    /// `game/camera/c_racecam.cpp:57`).
    ///
    /// `C_actor::DuplicateFrom` is empty; copies `race_camera` verbatim from `src`.
    pub fn duplicate_from(&mut self, src: &RaceCamActor) {
        self.race_camera = src.race_camera;
    }
}

// ============================================================================
// Section 2: Racing qsort Comparators (`game/ui/racing.cpp`, 3 functions)
// ============================================================================

/// Subset of `C_opponent` fields read by `compareQtime` and `comparePos` (`game/ui/racing.h:425`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RaceOpponent {
    /// `C_opponent::dead` (offset `0x78`).
    pub dead: bool,
    /// `C_opponent::qtime` (offset `0x38`, `-1` when unqualified).
    pub qtime: i32,
    /// `C_opponent::id` (offset `0x60`, also used as dead tie-breaker / final place).
    pub id: i32,
    /// `C_opponent::lap` (offset `0x64`).
    pub lap: u32,
    /// `C_opponent::starting` (offset `0x45`, `true` until two gates past start).
    pub starting: bool,
    /// `C_opponent::gate->GetNumber()` (`C_racing_gate::number`).
    pub gate_number: u32,
    /// `C_opponent::gate_progress` (offset `0x4c`, `0.0..=1.0` between gate and next).
    pub gate_progress: f32,
}

/// Championship standings entry (`S_champ_result`, `game/ui/racing.h:291`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChampResult {
    /// Logical opponent index / handle corresponding to `S_champ_result::opponent`.
    pub opponent_index: usize,
    /// Accumulated championship points (`S_champ_result::points`).
    pub points: u32,
}

/// Faithful port of `compareQtime` (`Game.exe 0x00552a20`, RVA `0x152a20`,
/// `game/ui/racing.cpp:1621`).
///
/// Orders racing opponents by qualifying time ascending:
/// - Either null pointer -> `0`
/// - Both dead -> `0`; dead sorts after alive (`1` / `-1`)
/// - Unqualified (`qtime == -1`) sorts after qualified; two `-1`s compare equal (`0`)
/// - Otherwise returns `x.qtime - y.qtime` (wrapping 32-bit subtraction matching VC6)
pub fn compare_qtime(a: Option<&RaceOpponent>, b: Option<&RaceOpponent>) -> i32 {
    let (Some(x), Some(y)) = (a, b) else {
        return 0;
    };
    if x.dead && y.dead {
        return 0;
    }
    if x.dead {
        return 1;
    }
    if y.dead {
        return -1;
    }
    let xt = x.qtime;
    let yt = y.qtime;
    if xt == -1 {
        return i32::from(yt != -1);
    }
    if yt == -1 {
        return -1;
    }
    xt.wrapping_sub(yt)
}

/// Faithful port of `compareChampPoint` (`Game.exe 0x00552a80`, RVA `0x152a80`,
/// `game/ui/racing.cpp:1643`).
///
/// Orders `S_champ_result` entries by `points` descending (`y->points - x->points`);
/// returns `0` if either pointer is null.
pub fn compare_champ_point(a: Option<&ChampResult>, b: Option<&ChampResult>) -> i32 {
    let (Some(x), Some(y)) = (a, b) else {
        return 0;
    };
    y.points.wrapping_sub(x.points) as i32
}

/// Faithful port of `comparePos` (`Game.exe 0x00552aa0`, RVA `0x152aa0`,
/// `game/ui/racing.cpp:1653`).
///
/// Orders racing opponents by live race standings:
/// - Either null pointer -> `0`
/// - Both dead -> `x.id - y.id`; single dead sorts behind alive (`1` / `-1`)
/// - Higher lap sorts ahead (`py - px`)
/// - Non-starting sorts ahead of starting (`1` / `-1`)
/// - Different gate number: non-starting gate `0` beats any non-zero gate, else `gy - gx`
/// - Same gate: `if x.gate_progress - y.gate_progress < 0.0 { 1 } else { -1 }`
pub fn compare_pos(a: Option<&RaceOpponent>, b: Option<&RaceOpponent>) -> i32 {
    let (Some(x), Some(y)) = (a, b) else {
        return 0;
    };
    if x.dead && y.dead {
        return x.id.wrapping_sub(y.id);
    }
    if x.dead {
        return 1;
    }
    if y.dead {
        return -1;
    }
    let py = y.lap as i32;
    let px = x.lap as i32;
    if px != py {
        return py.wrapping_sub(px);
    }
    if !y.starting && x.starting {
        return 1;
    }
    if y.starting && !x.starting {
        return -1;
    }
    let gy = y.gate_number;
    let gx = x.gate_number;
    if gx != gy {
        if gy == 0 && !y.starting {
            return 1;
        }
        if gx == 0 && !x.starting {
            return -1;
        }
        return gy.wrapping_sub(gx) as i32;
    }
    if x.gate_progress - y.gate_progress < 0.0 {
        1
    } else {
        -1
    }
}

/// Converts a C `qsort`-style integer comparison result to `std::cmp::Ordering`.
#[inline]
pub fn cmp_i32_to_ordering(cmp: i32) -> Ordering {
    cmp.cmp(&0)
}

// ============================================================================
// Section 3: GM_Carcyclopedia (`game/ui/g_m_carc.h` & `game/ui/g_m_carc.cpp`, 3 functions)
// ============================================================================

/// Host abstraction covering the car database, scene/camera, input, and menu widgets
/// accessed by `GM_Carcyclopedia::OnCreate`, `GM_Carcyclopedia::OnTick`, and `RefreshCar`.
pub trait CarcyclopediaHost {
    fn load_details(&mut self);
    fn freeride_get_enabled_cars(&self) -> u32;
    fn get_cars_by_carcyclopedia_mask(&self, mask: u32) -> Vec<u32>;
    fn get_car_name(&self, car_id: u32) -> String;
    fn get_car_max_color(&self, car_id: u32) -> u32;
    fn get_id_by_params(&self, car: u32, level: u32, color: u32) -> u32;
    fn get_car_second_name(&self, car_id: u32, color: u32) -> u32;
    fn get_car_details_text_id(&self, car_id: u32) -> Option<u32>;
    fn get_car_model(&self, car_id: u32, second: bool) -> String;

    fn find_child_frame(&self, name: &str, enum_flags: u32) -> Option<u32>;
    fn primary_sector(&self) -> u32;
    fn create_model_frame(&mut self) -> u32;
    fn release_model_frame(&mut self, model: u32);
    fn link_frame(&mut self, frame: u32, parent: u32, flags: u32);
    fn model_cache_open(&mut self, model: u32, name: &str);
    fn set_frame_pos(&mut self, frame: u32, pos: Vec3);
    fn set_frame_dir(&mut self, frame: u32, dir: Vec3, roll: f32);
    fn set_frame_dir1(&mut self, frame: u32, dir: Vec3, up: Vec3);
    fn set_frame_name(&mut self, frame: u32, name: &str);
    fn update_frame(&mut self, frame: u32);
    fn get_world_pos(&self, frame: u32) -> Vec3;
    fn get_world_dir(&self, frame: u32) -> Vec3;
    fn prepare_car_to_show(&mut self, model: u32);
    fn odjebaj_tu_strechu(&mut self, model: u32, roof_off: bool);

    fn camera_push_mode(&mut self);
    fn camera_set_mode(&mut self, mode: u32, begin: bool);
    fn active_camera_set_pos(&mut self, pos: Vec3);
    fn active_camera_set_dir(&mut self, dir: Vec3, roll: f32);
    fn active_camera_set_range(&mut self, near: f32, far: f32);
    fn indicators_set_camera_fov(&mut self, fov: f32);
    fn active_camera_update(&mut self);

    fn test_key(&self, key: u8) -> bool;

    fn set_list_names(&mut self, id: u32, names: &[String]);
    /// Mirrors `GM_Menu::SetDisabled(id, enabled)`: sets `COMPF_ENABLED` when `enabled == true`.
    fn set_disabled(&mut self, id: u32, enabled: bool);
    /// Mirrors `GM_Menu::SetHidden(id, visible)`: sets `COMPF_VISIBLE` when `visible == true`.
    fn set_hidden(&mut self, id: u32, visible: bool);
    fn set_text(&mut self, id: u32, text: &str);
    fn set_text_id(&mut self, id: u32, text_id: u32);
    fn set_dword(&mut self, id: u32, value: u32);
    fn get_dword(&self, id: u32) -> u32;
}

/// Car encyclopedia menu (`GM_Carcyclopedia`, 0x84 bytes, `game/ui/g_m_carc.h` & `g_m_carc.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmCarcyclopedia {
    /// Inherited `GM_Menu::flags` (`MENUF_DRAW_PARENT` set by `GM_Menu::GM_Menu()`).
    pub flags: u32,
    /// `0x30`: selected index in `cars`.
    pub car: i32,
    /// `0x34`: selected car variant / color index.
    pub color: u32,
    /// `0x38`: active turntable car model (`"CarcCar"`).
    pub model: Option<u32>,
    /// `0x3c`: untouched field preserved for layout parity.
    pub unknown_3c: u32,
    /// `0x40`: scene turntable frame (`"NGon02"`).
    pub turntable: Option<u32>,
    /// `0x44`: camera anchor at `zoom == 1.0` (`"autosalon"`).
    pub autosalon: Option<u32>,
    /// `0x48`: camera anchor at `zoom == 0.0` (`"autosalon2"`).
    pub autosalon2: Option<u32>,
    /// `0x4c`: turntable angle in degrees.
    pub angle: f32,
    /// `0x50`: initialized to `60.0f` in `OnCreate`.
    pub unknown_50: f32,
    /// `0x54`: camera blend factor from `autosalon2` (`0.0`) to `autosalon` (`1.0`).
    pub zoom: f32,
    /// `0x58`: turntable rotation speed in degrees/second.
    pub speed: f32,
    /// `0x5c`: `true` when arrow keys control camera/turntable instead of car selection.
    pub show_mode: bool,
    /// `0x60`: car descriptors returned by `GetCarsByCarcyclopediaMask`.
    pub cars: Vec<u32>,
    /// `0x70`: car display names passed to `CARC_LIST`.
    pub names: Vec<String>,
    /// `0x80`: roof-off toggle passed to `C_car::OdjebajTuStrechu`.
    pub roof_off: bool,
}

impl Default for GmCarcyclopedia {
    fn default() -> Self {
        Self::new()
    }
}

impl GmCarcyclopedia {
    /// Creates a new `GM_Carcyclopedia` with base `GM_Menu` flags (`MENUF_DRAW_PARENT`).
    pub fn new() -> Self {
        Self {
            flags: MENUF_DRAW_PARENT,
            car: 0,
            color: 0,
            model: None,
            unknown_3c: 0,
            turntable: None,
            autosalon: None,
            autosalon2: None,
            angle: 0.0,
            unknown_50: 0.0,
            zoom: 0.0,
            speed: 0.0,
            show_mode: false,
            cars: Vec::new(),
            names: Vec::new(),
            roof_off: false,
        }
    }

    /// Faithful port of `GM_Carcyclopedia::OnBeforeCreate` (`Game.exe 0x005bf510`,
    /// RVA `0x1bf510`, `game/ui/g_m_carc.h:48`).
    pub fn on_before_create(&self) -> &'static str {
        CARC_MENU_NAME
    }

    /// Helper mirroring `GM_Carcyclopedia::RefreshCar` (`game/ui/g_m_carc.cpp:283`), invoked
    /// directly by both `on_create` and `on_tick`.
    pub fn refresh_car(&mut self, host: &mut dyn CarcyclopediaHost) {
        let selected_car = usize::try_from(self.car)
            .ok()
            .and_then(|idx| self.cars.get(idx).copied());
        let id = if let Some(car_desc) = selected_car {
            if self.color > host.get_car_max_color(car_desc) {
                self.color = 0;
            }
            host.get_id_by_params(car_desc, 0, self.color)
        } else {
            1
        };

        host.set_disabled(CARC_COLORS, host.get_car_max_color(id) != 0);
        let car_name = host.get_car_name(id);
        host.set_text(CARC_NAME, &car_name);
        host.set_text_id(CARC_SECOND_NAME, host.get_car_second_name(id, self.color));
        if let Some(desc_id) = host.get_car_details_text_id(id) {
            host.set_text_id(CARC_DESCRIPTION, desc_id);
        }

        let model_file = host.get_car_model(id, false);
        if let Some(old_model) = self.model.take() {
            host.release_model_frame(old_model);
        }
        let new_model = host.create_model_frame();
        self.model = Some(new_model);
        let parent = self.turntable.unwrap_or_else(|| host.primary_sector());
        host.link_frame(new_model, parent, 0);
        host.model_cache_open(new_model, &model_file);
        host.set_frame_pos(new_model, Vec3::new(0.0, -0.01, 0.0));
        host.set_frame_dir1(new_model, Vec3::UNIT_X, Vec3::UNIT_Y);
        host.update_frame(new_model);
        host.set_frame_name(new_model, CARC_MODEL_NAME);
        host.prepare_car_to_show(new_model);
        host.odjebaj_tu_strechu(new_model, self.roof_off);
        host.set_dword(CARC_LIST, self.car as u32);
    }

    /// Faithful port of `GM_Carcyclopedia::OnCreate` (`Game.exe 0x005d7680`,
    /// RVA `0x1d7680`, `game/ui/g_m_carc.cpp:31`).
    pub fn on_create(&mut self, host: &mut dyn CarcyclopediaHost) -> i32 {
        self.flags &= !MENUF_DRAW_PARENT;
        host.load_details();
        let mask = host.freeride_get_enabled_cars() | CARC_ALWAYS;
        self.cars = host.get_cars_by_carcyclopedia_mask(mask);
        self.names.clear();
        for &car_desc in &self.cars {
            self.names.push(host.get_car_name(car_desc));
        }
        host.set_list_names(CARC_LIST, &self.names);

        self.show_mode = false;
        self.car = 0;
        self.color = 0;

        self.turntable = host.find_child_frame(CARC_TURNTABLE_FRAME, ENUMF_ALL);
        let init_model = host.create_model_frame();
        self.model = Some(init_model);
        let parent = self.turntable.unwrap_or_else(|| host.primary_sector());
        host.link_frame(init_model, parent, 0);
        host.set_frame_pos(init_model, Vec3::ZERO);
        host.set_frame_dir1(init_model, Vec3::UNIT_X, Vec3::UNIT_Y);
        host.update_frame(init_model);

        // Original calls LoadDetails() a second time here (g_m_carc.cpp:52).
        host.load_details();
        self.angle = 0.0;
        self.unknown_50 = 60.0;
        self.car = 0;
        self.speed = CARC_SPEED;
        self.roof_off = false;
        self.refresh_car(host);

        host.camera_push_mode();
        host.camera_set_mode(CAMERA_MENU, true);
        self.zoom = 1.0;
        self.autosalon = host.find_child_frame(CARC_AUTOSALON_FRAME, ENUMF_ALL);
        self.autosalon2 = host.find_child_frame(CARC_AUTOSALON2_FRAME, ENUMF_ALL);
        if let Some(autosalon) = self.autosalon {
            let pos = host.get_world_pos(autosalon);
            let dir = host.get_world_dir(autosalon);
            host.active_camera_set_pos(pos);
            host.active_camera_set_dir(dir, 0.0);
            host.active_camera_set_range(1.0, 500.0);
            host.indicators_set_camera_fov(PI / 3.0);
            host.active_camera_update();
        }
        host.set_hidden(CARC_WINDOW_LIST, !self.show_mode);
        host.set_hidden(CARC_WINDOW_SHOW, self.show_mode);
        0
    }

    /// Faithful port of `GM_Carcyclopedia::OnTick` (`Game.exe 0x005d7b10`,
    /// RVA `0x1d7b10`, `game/ui/g_m_carc.cpp:91`).
    pub fn on_tick(&mut self, time_ms: u32, host: &mut dyn CarcyclopediaHost) -> i32 {
        let t = (time_ms as f32) * 0.001_f32;
        if self.show_mode {
            if host.test_key(DIK_UP) {
                self.zoom -= t * 0.2_f32;
            }
            if host.test_key(DIK_DOWN) {
                self.zoom += t * 0.2_f32;
            }
            if host.test_key(DIK_RIGHT) {
                self.speed = 100.0;
                self.angle += t * 10.0;
            }
            if host.test_key(DIK_LEFT) {
                self.speed = -100.0;
                self.angle -= t * 10.0;
            }
        }
        if self.angle > 360.0 {
            self.angle -= 360.0;
        }
        if self.angle < 0.0 {
            self.angle += 360.0;
        }
        if let Some(turntable) = self.turntable {
            let a = self.angle * (PI / 180.0_f32);
            let dir = Vec3::new(
                f64::from(a).sin() as f32,
                0.0,
                (-f64::from(a).cos()) as f32,
            );
            host.set_frame_dir(turntable, dir, 0.0);
            host.update_frame(turntable);
        }
        if let (Some(autosalon), Some(autosalon2)) = (self.autosalon, self.autosalon2) {
            if self.zoom < 0.0 {
                self.zoom = 0.0;
            }
            if self.zoom > 1.0 {
                self.zoom = 1.0;
            }
            let z = self.zoom;
            let pos = host
                .get_world_pos(autosalon)
                .scale(z)
                .add(host.get_world_pos(autosalon2).scale(1.0 - z));
            let dir = host
                .get_world_dir(autosalon)
                .scale(z)
                .add(host.get_world_dir(autosalon2).scale(1.0 - z));
            host.active_camera_set_pos(pos);
            host.active_camera_set_dir(dir, 0.0);
            host.active_camera_update();
        }
        let selected = host.get_dword(CARC_LIST);
        if selected != (self.car as u32) {
            self.car = selected as i32;
            self.refresh_car(host);
        }
        0
    }
}

// ============================================================================
// Section 4: S_unknown_2508 (`game/ui/unnamed_114.cpp`, 1 function)
// ============================================================================

/// Global static object at `0x6d4c30` (`S_unknown_2508`, 0x2508 bytes,
/// `game/ui/unnamed_114.cpp:16-34`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unknown2508 {
    /// `0x0000..0x2500`: opaque 0x2500-byte table (zero-initialized in `.bss`).
    pub unknown_0: Box<[u8]>,
    /// `0x2500`: count field initialized to `0`.
    pub unknown_2500: u32,
    /// `0x2504`: default capacity/size field initialized to `25`.
    pub unknown_2504: u32,
}

impl Default for Unknown2508 {
    fn default() -> Self {
        Self::new()
    }
}

impl Unknown2508 {
    /// Faithful port of `S_unknown_2508::S_unknown_2508` (`Game.exe 0x0060f850`,
    /// RVA `0x20f850`, `game/ui/unnamed_114.cpp:30`).
    ///
    /// Allocates the `0x2500`-byte table (zeroed like `.bss` at `0x6d4c30`) and sets
    /// `unknown_2500 = 0`, `unknown_2504 = 25`.
    pub fn new() -> Self {
        let mut obj = Self {
            unknown_0: vec![0u8; UNKNOWN_2508_SIZE].into_boxed_slice(),
            unknown_2500: 0,
            unknown_2504: 0,
        };
        obj.construct_in_place();
        obj
    }

    /// Runs the exact constructor body on pre-existing storage without disturbing `unknown_0`.
    pub fn construct_in_place(&mut self) {
        self.unknown_2500 = 0;
        self.unknown_2504 = UNKNOWN_2508_DEFAULT;
    }

    /// Total native byte size of `S_unknown_2508` (`0x2508`).
    pub fn total_byte_size(&self) -> usize {
        self.unknown_0.len() + std::mem::size_of::<u32>() * 2
    }
}

// ============================================================================
// Section 5: GM_Menu::OnKey (`game/ui/g_menu.h`, 1 function)
// ============================================================================

/// Parent/self notification hooks invoked by `GM_Menu::MenuClose` (`game/ui/g_menu.cpp:1049`).
pub trait MenuCloseHooks {
    fn on_close_child(&mut self, open_id: u32, code: u32);
    fn on_close(&mut self);
}

/// Base `GM_Menu` close/key state (`game/ui/g_menu.h:174-308`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GmMenuBase {
    /// Whether `GM_Menu::parent` is non-null.
    pub has_parent: bool,
    /// `GM_Menu::open_id` passed back to `parent->OnCloseChild`.
    pub open_id: u32,
    /// `GM_Menu::closing` set by `MenuClose`.
    pub closing: bool,
    /// `GM_Menu::close_code` stored by `MenuClose`.
    pub close_code: i32,
    /// `GM_Menu::flags` (`MENUF_DRAW_PARENT` by default).
    pub flags: u32,
}

impl Default for GmMenuBase {
    fn default() -> Self {
        Self::new()
    }
}

impl GmMenuBase {
    pub fn new() -> Self {
        Self {
            has_parent: false,
            open_id: 0,
            closing: false,
            close_code: 0,
            flags: MENUF_DRAW_PARENT,
        }
    }

    /// Mirrors `GM_Menu::MenuClose` (`game/ui/g_menu.cpp:1049`): notifies parent first,
    /// records `close_code` and `closing = true`, then invokes `OnClose`.
    pub fn menu_close(&mut self, code: u32, hooks: &mut dyn MenuCloseHooks) {
        if self.has_parent {
            hooks.on_close_child(self.open_id, code);
        }
        self.close_code = code as i32;
        self.closing = true;
        hooks.on_close();
    }

    /// Faithful port of `GM_Menu::OnKey` (`Game.exe 0x005498f0`, RVA `0x1498f0`,
    /// `game/ui/g_menu.h:190`).
    ///
    /// Closes the menu with code `-1` (`u32::MAX`) when `key == DIK_ESCAPE` (`1`), and
    /// always returns `0`.
    pub fn on_key(&mut self, key: u8, _shift_keys: u32, hooks: &mut dyn MenuCloseHooks) -> i32 {
        if key == DIK_ESCAPE {
            self.menu_close(MENU_CLOSE_CANCEL, hooks);
        }
        0
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    // ------------------------------------------------------------------------
    // Mock hosts for C_racecam, GM_Carcyclopedia, and GM_Menu
    // ------------------------------------------------------------------------

    #[derive(Default)]
    struct MockRaceCamHost {
        frame_actors: BTreeMap<u32, u32>,
        cleared_user_data: Vec<u32>,
        last_actor_number: i32,
        children: BTreeMap<(u32, String, u32), u32>,
        frame_on: BTreeMap<u32, bool>,
    }

    impl RaceCamInitHost for MockRaceCamHost {
        fn frame_actor(&self, frame: u32) -> Option<u32> {
            self.frame_actors.get(&frame).copied()
        }

        fn clear_frame_user_data(&mut self, frame: u32) {
            self.cleared_user_data.push(frame);
        }

        fn next_actor_number(&mut self) -> i32 {
            self.last_actor_number += 1;
            self.last_actor_number
        }

        fn find_child_frame(&self, parent: u32, name: &str, enum_flags: u32) -> Option<u32> {
            self.children
                .get(&(parent, name.to_owned(), enum_flags))
                .copied()
        }

        fn set_frame_on(&mut self, frame: u32, on: bool) {
            self.frame_on.insert(frame, on);
        }
    }

    #[derive(Clone)]
    struct CarDbEntry {
        mask: u32,
        name: String,
        max_color: u32,
        second_name_base: u32,
        details_text_id: Option<u32>,
        model_prefix: String,
    }

    struct MockCarcHost {
        load_details_calls: usize,
        freeride_enabled_cars: u32,
        car_db: BTreeMap<u32, CarDbEntry>,
        named_frames: BTreeMap<String, u32>,
        primary_sector_id: u32,
        next_model_id: u32,
        released_models: Vec<u32>,
        frame_links: BTreeMap<u32, (u32, u32)>,
        frame_pos: BTreeMap<u32, Vec3>,
        frame_dir: BTreeMap<u32, (Vec3, f32)>,
        frame_dir1: BTreeMap<u32, (Vec3, Vec3)>,
        frame_names: BTreeMap<u32, String>,
        frame_updates: Vec<u32>,
        world_pos: BTreeMap<u32, Vec3>,
        world_dir: BTreeMap<u32, Vec3>,
        opened_models: Vec<(u32, String)>,
        prepared_models: Vec<u32>,
        roof_calls: Vec<(u32, bool)>,
        camera_pushed: usize,
        camera_modes: Vec<(u32, bool)>,
        active_cam_pos: Option<Vec3>,
        active_cam_dir: Option<(Vec3, f32)>,
        active_cam_range: Option<(f32, f32)>,
        active_cam_fov: Option<f32>,
        active_cam_updates: usize,
        pressed_keys: BTreeSet<u8>,
        list_names: BTreeMap<u32, Vec<String>>,
        disabled_flags: BTreeMap<u32, bool>,
        hidden_flags: BTreeMap<u32, bool>,
        texts: BTreeMap<u32, String>,
        text_ids: BTreeMap<u32, u32>,
        dwords: BTreeMap<u32, u32>,
    }

    impl MockCarcHost {
        fn new() -> Self {
            let mut car_db = BTreeMap::new();
            car_db.insert(
                1,
                CarDbEntry {
                    mask: CARC_ALWAYS,
                    name: "Bolt Ace".to_owned(),
                    max_color: 2,
                    second_name_base: 500,
                    details_text_id: Some(700),
                    model_prefix: "fordt".to_owned(),
                },
            );
            car_db.insert(
                2,
                CarDbEntry {
                    mask: 1u32 << 0,
                    name: "Schubert Six".to_owned(),
                    max_color: 0,
                    second_name_base: 510,
                    details_text_id: None,
                    model_prefix: "chevr".to_owned(),
                },
            );
            car_db.insert(
                3,
                CarDbEntry {
                    mask: 1u32 << 3,
                    name: "Lassiter V16".to_owned(),
                    max_color: 3,
                    second_name_base: 520,
                    details_text_id: Some(720),
                    model_prefix: "cadil".to_owned(),
                },
            );

            let mut named_frames = BTreeMap::new();
            named_frames.insert(CARC_TURNTABLE_FRAME.to_owned(), 100);
            named_frames.insert(CARC_AUTOSALON_FRAME.to_owned(), 101);
            named_frames.insert(CARC_AUTOSALON2_FRAME.to_owned(), 102);

            let mut world_pos = BTreeMap::new();
            world_pos.insert(101, Vec3::new(10.0, 2.0, 20.0));
            world_pos.insert(102, Vec3::new(2.0, 4.0, 8.0));

            let mut world_dir = BTreeMap::new();
            world_dir.insert(101, Vec3::new(0.0, 0.0, 1.0));
            world_dir.insert(102, Vec3::new(1.0, 0.0, 0.0));

            Self {
                load_details_calls: 0,
                freeride_enabled_cars: 1u32 << 0,
                car_db,
                named_frames,
                primary_sector_id: 999,
                next_model_id: 1000,
                released_models: Vec::new(),
                frame_links: BTreeMap::new(),
                frame_pos: BTreeMap::new(),
                frame_dir: BTreeMap::new(),
                frame_dir1: BTreeMap::new(),
                frame_names: BTreeMap::new(),
                frame_updates: Vec::new(),
                world_pos,
                world_dir,
                opened_models: Vec::new(),
                prepared_models: Vec::new(),
                roof_calls: Vec::new(),
                camera_pushed: 0,
                camera_modes: Vec::new(),
                active_cam_pos: None,
                active_cam_dir: None,
                active_cam_range: None,
                active_cam_fov: None,
                active_cam_updates: 0,
                pressed_keys: BTreeSet::new(),
                list_names: BTreeMap::new(),
                disabled_flags: BTreeMap::new(),
                hidden_flags: BTreeMap::new(),
                texts: BTreeMap::new(),
                text_ids: BTreeMap::new(),
                dwords: BTreeMap::new(),
            }
        }
    }

    impl CarcyclopediaHost for MockCarcHost {
        fn load_details(&mut self) {
            self.load_details_calls += 1;
        }

        fn freeride_get_enabled_cars(&self) -> u32 {
            self.freeride_enabled_cars
        }

        fn get_cars_by_carcyclopedia_mask(&self, mask: u32) -> Vec<u32> {
            self.car_db
                .iter()
                .filter_map(|(&id, entry)| {
                    if (entry.mask & mask) != 0 {
                        Some(id)
                    } else {
                        None
                    }
                })
                .collect()
        }

        fn get_car_name(&self, car_id: u32) -> String {
            let idx = car_id & 0xffff;
            self.car_db
                .get(&idx)
                .map(|e| e.name.clone())
                .unwrap_or_default()
        }

        fn get_car_max_color(&self, car_id: u32) -> u32 {
            let idx = car_id & 0xffff;
            self.car_db.get(&idx).map(|e| e.max_color).unwrap_or(0)
        }

        fn get_id_by_params(&self, car: u32, _level: u32, color: u32) -> u32 {
            (car & 0xffff) | (color << 24)
        }

        fn get_car_second_name(&self, car_id: u32, color: u32) -> u32 {
            let idx = car_id & 0xffff;
            self.car_db
                .get(&idx)
                .map(|e| e.second_name_base + color)
                .unwrap_or(0)
        }

        fn get_car_details_text_id(&self, car_id: u32) -> Option<u32> {
            let idx = car_id & 0xffff;
            self.car_db.get(&idx).and_then(|e| e.details_text_id)
        }

        fn get_car_model(&self, car_id: u32, second: bool) -> String {
            let idx = car_id & 0xffff;
            let variant = (car_id >> 24) + if second { 10 } else { 0 };
            let prefix = self
                .car_db
                .get(&idx)
                .map(|e| e.model_prefix.as_str())
                .unwrap_or("none");
            format!("{prefix}{variant:02}.i3d")
        }

        fn find_child_frame(&self, name: &str, enum_flags: u32) -> Option<u32> {
            if enum_flags != ENUMF_ALL {
                return None;
            }
            self.named_frames.get(name).copied()
        }

        fn primary_sector(&self) -> u32 {
            self.primary_sector_id
        }

        fn create_model_frame(&mut self) -> u32 {
            let id = self.next_model_id;
            self.next_model_id += 1;
            id
        }

        fn release_model_frame(&mut self, model: u32) {
            self.released_models.push(model);
        }

        fn link_frame(&mut self, frame: u32, parent: u32, flags: u32) {
            self.frame_links.insert(frame, (parent, flags));
        }

        fn model_cache_open(&mut self, model: u32, name: &str) {
            self.opened_models.push((model, name.to_owned()));
        }

        fn set_frame_pos(&mut self, frame: u32, pos: Vec3) {
            self.frame_pos.insert(frame, pos);
        }

        fn set_frame_dir(&mut self, frame: u32, dir: Vec3, roll: f32) {
            self.frame_dir.insert(frame, (dir, roll));
        }

        fn set_frame_dir1(&mut self, frame: u32, dir: Vec3, up: Vec3) {
            self.frame_dir1.insert(frame, (dir, up));
        }

        fn set_frame_name(&mut self, frame: u32, name: &str) {
            self.frame_names.insert(frame, name.to_owned());
        }

        fn update_frame(&mut self, frame: u32) {
            self.frame_updates.push(frame);
        }

        fn get_world_pos(&self, frame: u32) -> Vec3 {
            self.world_pos.get(&frame).copied().unwrap_or(Vec3::ZERO)
        }

        fn get_world_dir(&self, frame: u32) -> Vec3 {
            self.world_dir.get(&frame).copied().unwrap_or(Vec3::ZERO)
        }

        fn prepare_car_to_show(&mut self, model: u32) {
            self.prepared_models.push(model);
        }

        fn odjebaj_tu_strechu(&mut self, model: u32, roof_off: bool) {
            self.roof_calls.push((model, roof_off));
        }

        fn camera_push_mode(&mut self) {
            self.camera_pushed += 1;
        }

        fn camera_set_mode(&mut self, mode: u32, begin: bool) {
            self.camera_modes.push((mode, begin));
        }

        fn active_camera_set_pos(&mut self, pos: Vec3) {
            self.active_cam_pos = Some(pos);
        }

        fn active_camera_set_dir(&mut self, dir: Vec3, roll: f32) {
            self.active_cam_dir = Some((dir, roll));
        }

        fn active_camera_set_range(&mut self, near: f32, far: f32) {
            self.active_cam_range = Some((near, far));
        }

        fn indicators_set_camera_fov(&mut self, fov: f32) {
            self.active_cam_fov = Some(fov);
        }

        fn active_camera_update(&mut self) {
            self.active_cam_updates += 1;
        }

        fn test_key(&self, key: u8) -> bool {
            self.pressed_keys.contains(&key)
        }

        fn set_list_names(&mut self, id: u32, names: &[String]) {
            self.list_names.insert(id, names.to_vec());
        }

        fn set_disabled(&mut self, id: u32, enabled: bool) {
            self.disabled_flags.insert(id, enabled);
        }

        fn set_hidden(&mut self, id: u32, visible: bool) {
            self.hidden_flags.insert(id, visible);
        }

        fn set_text(&mut self, id: u32, text: &str) {
            self.texts.insert(id, text.to_owned());
        }

        fn set_text_id(&mut self, id: u32, text_id: u32) {
            self.text_ids.insert(id, text_id);
        }

        fn set_dword(&mut self, id: u32, value: u32) {
            self.dwords.insert(id, value);
        }

        fn get_dword(&self, id: u32) -> u32 {
            self.dwords.get(&id).copied().unwrap_or(0)
        }
    }

    #[derive(Default)]
    struct MockMenuHooks {
        events: Vec<String>,
    }

    impl MenuCloseHooks for MockMenuHooks {
        fn on_close_child(&mut self, open_id: u32, code: u32) {
            self.events.push(format!("child:{open_id}:{code:#x}"));
        }

        fn on_close(&mut self) {
            self.events.push("close".to_owned());
        }
    }

    // ------------------------------------------------------------------------
    // Tests: C_racecam (`game/camera/c_racecam.cpp`)
    // ------------------------------------------------------------------------

    #[test]
    fn racecam_init_sets_defaults_and_disables_targets() {
        let mut host = MockRaceCamHost {
            last_actor_number: 41,
            ..Default::default()
        };
        host.children.insert((77, "targetE".to_owned(), ENUMF_TARGET), 78);
        host.children.insert((77, "targetN".to_owned(), ENUMF_TARGET), 79);
        host.frame_on.insert(78, true);
        host.frame_on.insert(79, true);

        let mut cam = RaceCamActor::new(10);
        cam.own_frame = true;
        cam.act_state = ACTSTATE_NONE;
        cam.race_camera.gate_from = 5;
        cam.race_camera.gate_to = 9;

        assert!(cam.init(Some(77), &mut host));
        assert_eq!(cam.actor_type, ACTOR_RACECAM);
        assert_eq!(cam.frame, Some(77));
        assert_eq!(cam.number, 42);
        assert!(!cam.own_frame);
        assert_eq!(cam.act_state, ACTSTATE_ACTIVE);
        assert_eq!(host.cleared_user_data, vec![77]);
        assert_eq!(host.frame_on.get(&78), Some(&false));
        assert_eq!(host.frame_on.get(&79), Some(&false));
        assert_eq!(cam.race_camera.unknown_4, 70.0);
        assert_eq!(cam.race_camera.unknown_8, 70.0);
        assert_eq!(cam.race_camera.unknown_c, 1.0);
        assert_eq!(cam.race_camera.gate_from, 0);
        assert_eq!(cam.race_camera.gate_to, 0);
        assert_eq!(cam.race_camera.frame, Some(77));
    }

    #[test]
    fn racecam_init_rejects_null_and_foreign_owned_frame() {
        let mut host = MockRaceCamHost::default();
        host.frame_actors.insert(50, 999);

        let mut cam = RaceCamActor::new(10);
        assert!(!cam.init(None, &mut host));
        assert!(!cam.init(Some(50), &mut host));
        assert_eq!(cam.frame, None);
        assert_eq!(cam.race_camera.frame, None);
        assert_eq!(cam.race_camera.unknown_4, 0.0);

        // Same actor owning the frame is permitted by C_actor::Init.
        host.frame_actors.insert(50, 10);
        assert!(cam.init(Some(50), &mut host));
        assert_eq!(cam.race_camera.frame, Some(50));
    }

    #[test]
    fn racecam_save_data_writes_exact_24_byte_layout() {
        let mut cam = RaceCamActor::new(1);
        cam.race_camera = RaceCamera {
            frame: Some(0x1234_5678),
            unknown_4: 70.0,
            unknown_8: 55.5,
            unknown_c: 1.25,
            gate_from: 3,
            gate_to: 14,
        };

        let mut chunk = MemoryChunk::default();
        assert!(cam.save_data(&mut chunk));
        assert_eq!(chunk.bytes.len(), RACE_CAMERA_DISK_SIZE);

        let decoded = RaceCamera::from_disk_bytes(&chunk.bytes);
        assert_eq!(decoded, Some(cam.race_camera));
        assert_eq!(&chunk.bytes[0..4], &0x1234_5678_u32.to_le_bytes());
        assert_eq!(&chunk.bytes[4..8], &70.0_f32.to_le_bytes());
        assert_eq!(&chunk.bytes[16..20], &3_i32.to_le_bytes());
        assert_eq!(&chunk.bytes[20..24], &14_i32.to_le_bytes());
    }

    #[test]
    fn racecam_duplicate_from_copies_race_camera_only() {
        let mut src = RaceCamActor::new(1);
        src.number = 5;
        src.frame = Some(88);
        src.race_camera = RaceCamera {
            frame: Some(88),
            unknown_4: 65.0,
            unknown_8: 72.0,
            unknown_c: 1.5,
            gate_from: 2,
            gate_to: 11,
        };

        let mut dst = RaceCamActor::new(2);
        dst.number = 9;
        dst.frame = Some(99);
        dst.duplicate_from(&src);

        assert_eq!(dst.race_camera, src.race_camera);
        assert_eq!(dst.actor_id, 2);
        assert_eq!(dst.number, 9);
        assert_eq!(dst.frame, Some(99));
    }

    // ------------------------------------------------------------------------
    // Tests: racing.cpp comparators (`compareQtime`, `compareChampPoint`, `comparePos`)
    // ------------------------------------------------------------------------

    #[test]
    fn compare_qtime_handles_null_dead_unqualified_and_ascending_times() {
        let fast = RaceOpponent {
            qtime: 12_000,
            ..Default::default()
        };
        let slow = RaceOpponent {
            qtime: 15_500,
            ..Default::default()
        };
        let unqual_a = RaceOpponent {
            qtime: -1,
            ..Default::default()
        };
        let unqual_b = RaceOpponent {
            qtime: -1,
            ..Default::default()
        };
        let dead_a = RaceOpponent {
            dead: true,
            qtime: 1_000,
            ..Default::default()
        };
        let dead_b = RaceOpponent {
            dead: true,
            qtime: 9_000,
            ..Default::default()
        };

        assert_eq!(compare_qtime(None, Some(&fast)), 0);
        assert_eq!(compare_qtime(Some(&fast), None), 0);
        assert_eq!(compare_qtime(Some(&dead_a), Some(&dead_b)), 0);
        assert_eq!(compare_qtime(Some(&dead_a), Some(&unqual_a)), 1);
        assert_eq!(compare_qtime(Some(&unqual_a), Some(&dead_a)), -1);
        assert_eq!(compare_qtime(Some(&unqual_a), Some(&unqual_b)), 0);
        assert_eq!(compare_qtime(Some(&unqual_a), Some(&fast)), 1);
        assert_eq!(compare_qtime(Some(&fast), Some(&unqual_a)), -1);
        assert_eq!(compare_qtime(Some(&fast), Some(&slow)), -3_500);
        assert_eq!(compare_qtime(Some(&slow), Some(&fast)), 3_500);

        let mut grid = [dead_a, unqual_a, slow, fast];
        grid.sort_by(|a, b| cmp_i32_to_ordering(compare_qtime(Some(a), Some(b))));
        assert_eq!(grid[0].qtime, 12_000);
        assert_eq!(grid[1].qtime, 15_500);
        assert_eq!(grid[2].qtime, -1);
        assert!(grid[3].dead);
    }

    #[test]
    fn compare_champ_point_sorts_descending_and_handles_null() {
        let leader = ChampResult {
            opponent_index: 0,
            points: 30,
        };
        let second = ChampResult {
            opponent_index: 1,
            points: 18,
        };
        let tied = ChampResult {
            opponent_index: 2,
            points: 18,
        };

        assert_eq!(compare_champ_point(None, Some(&leader)), 0);
        assert_eq!(compare_champ_point(Some(&leader), None), 0);
        assert_eq!(compare_champ_point(Some(&leader), Some(&second)), -12);
        assert_eq!(compare_champ_point(Some(&second), Some(&leader)), 12);
        assert_eq!(compare_champ_point(Some(&second), Some(&tied)), 0);

        let mut table = [second, leader, ChampResult { opponent_index: 3, points: 5 }];
        table.sort_by(|a, b| cmp_i32_to_ordering(compare_champ_point(Some(a), Some(b))));
        assert_eq!(table.map(|r| r.points), [30, 18, 5]);
    }

    #[test]
    fn compare_pos_covers_dead_laps_starting_gate_zero_and_progress() {
        let dead_low = RaceOpponent {
            dead: true,
            id: 2,
            lap: 5,
            ..Default::default()
        };
        let dead_high = RaceOpponent {
            dead: true,
            id: 7,
            lap: 5,
            ..Default::default()
        };
        let lap2_gate1 = RaceOpponent {
            lap: 2,
            starting: false,
            gate_number: 1,
            gate_progress: 0.2,
            ..Default::default()
        };
        let lap1_starting = RaceOpponent {
            lap: 1,
            starting: true,
            gate_number: 0,
            gate_progress: 0.9,
            ..Default::default()
        };
        let lap1_gate0_running = RaceOpponent {
            lap: 1,
            starting: false,
            gate_number: 0,
            gate_progress: 0.1,
            ..Default::default()
        };
        let lap1_gate5_low = RaceOpponent {
            lap: 1,
            starting: false,
            gate_number: 5,
            gate_progress: 0.3,
            ..Default::default()
        };
        let lap1_gate5_high = RaceOpponent {
            lap: 1,
            starting: false,
            gate_number: 5,
            gate_progress: 0.8,
            ..Default::default()
        };

        assert_eq!(compare_pos(None, Some(&lap2_gate1)), 0);
        assert_eq!(compare_pos(Some(&lap2_gate1), None), 0);
        // Both dead: ascending by id
        assert_eq!(compare_pos(Some(&dead_low), Some(&dead_high)), -5);
        // Dead behind alive
        assert_eq!(compare_pos(Some(&dead_low), Some(&lap1_starting)), 1);
        assert_eq!(compare_pos(Some(&lap1_starting), Some(&dead_low)), -1);
        // Higher lap wins
        assert_eq!(compare_pos(Some(&lap2_gate1), Some(&lap1_gate5_high)), -1);
        assert_eq!(compare_pos(Some(&lap1_gate5_high), Some(&lap2_gate1)), 1);
        // Non-starting ahead of starting on same lap
        assert_eq!(compare_pos(Some(&lap1_starting), Some(&lap1_gate5_low)), 1);
        assert_eq!(compare_pos(Some(&lap1_gate5_low), Some(&lap1_starting)), -1);
        // Non-starting gate 0 beats any non-zero gate on same lap
        assert_eq!(compare_pos(Some(&lap1_gate5_high), Some(&lap1_gate0_running)), 1);
        assert_eq!(compare_pos(Some(&lap1_gate0_running), Some(&lap1_gate5_high)), -1);
        // Higher gate number beats lower non-zero gate
        let lap1_gate3 = RaceOpponent {
            lap: 1,
            starting: false,
            gate_number: 3,
            ..Default::default()
        };
        assert_eq!(compare_pos(Some(&lap1_gate5_low), Some(&lap1_gate3)), -2);
        // Same gate: higher gate_progress wins; equal returns -1 per VC6
        assert_eq!(compare_pos(Some(&lap1_gate5_low), Some(&lap1_gate5_high)), 1);
        assert_eq!(compare_pos(Some(&lap1_gate5_high), Some(&lap1_gate5_low)), -1);
        assert_eq!(compare_pos(Some(&lap1_gate5_high), Some(&lap1_gate5_high)), -1);
    }

    // ------------------------------------------------------------------------
    // Tests: GM_Carcyclopedia (`g_m_carc.h` & `g_m_carc.cpp`)
    // ------------------------------------------------------------------------

    #[test]
    fn carcyclopedia_on_before_create_returns_exact_menu_name() {
        let menu = GmCarcyclopedia::new();
        assert_eq!(menu.on_before_create(), "carcyclopedia");
    }

    #[test]
    fn carcyclopedia_on_create_initializes_scene_camera_and_first_car() {
        let mut host = MockCarcHost::new();
        let mut menu = GmCarcyclopedia::new();

        assert_eq!(menu.on_create(&mut host), 0);
        // MENUF_DRAW_PARENT cleared
        assert_eq!(menu.flags & MENUF_DRAW_PARENT, 0);
        // LoadDetails called twice (original VC6 parity)
        assert_eq!(host.load_details_calls, 2);
        // Cars matching freeride bit 0 | CARC_ALWAYS
        assert_eq!(menu.cars, vec![1, 2]);
        assert_eq!(menu.names, vec!["Bolt Ace".to_owned(), "Schubert Six".to_owned()]);
        assert_eq!(host.list_names.get(&CARC_LIST), Some(&menu.names));

        // Turntable and autosalon frames resolved
        assert_eq!(menu.turntable, Some(100));
        assert_eq!(menu.autosalon, Some(101));
        assert_eq!(menu.autosalon2, Some(102));

        // Initial model (1000) created then released by RefreshCar, replaced by 1001
        assert_eq!(host.released_models, vec![1000]);
        assert_eq!(menu.model, Some(1001));
        assert_eq!(host.frame_links.get(&1001), Some(&(100, 0)));
        assert_eq!(host.frame_pos.get(&1001), Some(&Vec3::new(0.0, -0.01, 0.0)));
        assert_eq!(host.frame_dir1.get(&1000), Some(&(Vec3::UNIT_X, Vec3::UNIT_Y)));
        assert_eq!(host.frame_dir1.get(&1001), Some(&(Vec3::UNIT_X, Vec3::UNIT_Y)));
        assert_eq!(host.frame_updates, vec![1000, 1001]);
        assert_eq!(host.frame_names.get(&1001).map(String::as_str), Some("CarcCar"));
        assert_eq!(host.opened_models, vec![(1001, "fordt00.i3d".to_owned())]);
        assert_eq!(host.prepared_models, vec![1001]);
        assert_eq!(host.roof_calls, vec![(1001, false)]);

        // Menu fields & widgets
        assert_eq!(menu.angle, 0.0);
        assert_eq!(menu.unknown_50, 60.0);
        assert_eq!(menu.zoom, 1.0);
        assert_eq!(menu.speed, CARC_SPEED);
        assert!(!menu.show_mode);
        assert!(!menu.roof_off);
        assert_eq!(host.disabled_flags.get(&CARC_COLORS), Some(&true));
        assert_eq!(host.texts.get(&CARC_NAME).map(String::as_str), Some("Bolt Ace"));
        assert_eq!(host.text_ids.get(&CARC_SECOND_NAME), Some(&500));
        assert_eq!(host.text_ids.get(&CARC_DESCRIPTION), Some(&700));
        assert_eq!(host.hidden_flags.get(&CARC_WINDOW_LIST), Some(&true));
        assert_eq!(host.hidden_flags.get(&CARC_WINDOW_SHOW), Some(&false));

        // Camera state
        assert_eq!(host.camera_pushed, 1);
        assert_eq!(host.camera_modes, vec![(CAMERA_MENU, true)]);
        assert_eq!(host.active_cam_pos, Some(Vec3::new(10.0, 2.0, 20.0)));
        assert_eq!(host.active_cam_dir, Some((Vec3::new(0.0, 0.0, 1.0), 0.0)));
        assert_eq!(host.active_cam_range, Some((1.0, 500.0)));
        assert_eq!(host.active_cam_fov, Some(PI / 3.0));
        assert_eq!(host.active_cam_updates, 1);
    }

    #[test]
    fn carcyclopedia_on_create_falls_back_to_primary_sector_when_turntable_missing() {
        let mut host = MockCarcHost::new();
        host.named_frames.remove(CARC_TURNTABLE_FRAME);
        host.named_frames.remove(CARC_AUTOSALON_FRAME);

        let mut menu = GmCarcyclopedia::new();
        assert_eq!(menu.on_create(&mut host), 0);
        assert_eq!(menu.turntable, None);
        assert_eq!(menu.autosalon, None);
        assert_eq!(host.frame_links.get(&1001), Some(&(999, 0)));
        assert_eq!(host.active_cam_updates, 0);
    }

    #[test]
    fn carcyclopedia_on_tick_updates_show_mode_turntable_camera_and_selection() {
        let mut host = MockCarcHost::new();
        let mut menu = GmCarcyclopedia::new();
        menu.on_create(&mut host);

        // Enter show mode, press UP and RIGHT for 2500 ms -> zoom = 1.0 - 0.5 = 0.5, angle = 25 deg
        menu.show_mode = true;
        host.pressed_keys.insert(DIK_UP);
        host.pressed_keys.insert(DIK_RIGHT);
        assert_eq!(menu.on_tick(2_500, &mut host), 0);

        assert!((menu.zoom - 0.5).abs() < 1e-5);
        assert!((menu.angle - 25.0).abs() < 1e-5);
        assert_eq!(menu.speed, 100.0);

        let expected_rad = f64::from(25.0_f32 * (PI / 180.0_f32));
        let (tt_dir, tt_roll) = host
            .frame_dir
            .get(&100)
            .copied()
            .unwrap_or((Vec3::ZERO, -1.0));
        assert!((tt_dir.x - expected_rad.sin() as f32).abs() < 1e-6);
        assert_eq!(tt_dir.y, 0.0);
        assert!((tt_dir.z - (-expected_rad.cos()) as f32).abs() < 1e-6);
        assert_eq!(tt_roll, 0.0);

        // Camera interpolated halfway between autosalon (10,2,20) and autosalon2 (2,4,8)
        assert_eq!(host.active_cam_pos, Some(Vec3::new(6.0, 3.0, 14.0)));
        assert_eq!(host.active_cam_dir, Some((Vec3::new(0.5, 0.0, 0.5), 0.0)));

        // Test angle wrap below 0 and zoom clamp above 1, plus list selection change
        host.pressed_keys.clear();
        host.pressed_keys.insert(DIK_LEFT);
        host.pressed_keys.insert(DIK_DOWN);
        menu.angle = 2.0;
        menu.zoom = 0.95;
        host.set_dword(CARC_LIST, 1);
        assert_eq!(menu.on_tick(1_000, &mut host), 0);

        // angle = 2.0 - 10.0 = -8.0 -> wrapped +360 = 352.0
        assert!((menu.angle - 352.0).abs() < 1e-5);
        assert_eq!(menu.speed, -100.0);
        // zoom = 0.95 + 0.2 = 1.15 -> clamped to 1.0
        assert_eq!(menu.zoom, 1.0);
        // Selection changed to car 1 ("Schubert Six", max_color == 0)
        assert_eq!(menu.car, 1);
        assert_eq!(host.texts.get(&CARC_NAME).map(String::as_str), Some("Schubert Six"));
        assert_eq!(host.disabled_flags.get(&CARC_COLORS), Some(&false));
        assert_eq!(menu.model, Some(1002));

        // Test angle wrap above 360 and zoom clamp below 0
        host.pressed_keys.clear();
        host.pressed_keys.insert(DIK_RIGHT);
        host.pressed_keys.insert(DIK_UP);
        menu.angle = 355.0;
        menu.zoom = 0.05;
        assert_eq!(menu.on_tick(1_000, &mut host), 0);
        assert!((menu.angle - 5.0).abs() < 1e-5);
        assert_eq!(menu.zoom, 0.0);
        assert_eq!(host.active_cam_pos, Some(Vec3::new(2.0, 4.0, 8.0)));
        assert_eq!(host.active_cam_dir, Some((Vec3::new(1.0, 0.0, 0.0), 0.0)));
    }

    // ------------------------------------------------------------------------
    // Tests: S_unknown_2508 (`game/ui/unnamed_114.cpp`)
    // ------------------------------------------------------------------------

    #[test]
    fn unknown_2508_constructor_initializes_exact_layout_and_defaults() {
        let mut obj = Unknown2508::new();
        assert_eq!(obj.unknown_0.len(), UNKNOWN_2508_SIZE);
        assert_eq!(obj.total_byte_size(), UNKNOWN_2508_TOTAL_SIZE);
        assert_eq!(obj.unknown_2500, 0);
        assert_eq!(obj.unknown_2504, 25);
        assert!(obj.unknown_0.iter().all(|&b| b == 0));

        // Constructor body leaves unknown_0 untouched while resetting the two trailing fields.
        obj.unknown_0[0] = 0xab;
        obj.unknown_0[UNKNOWN_2508_SIZE - 1] = 0xcd;
        obj.unknown_2500 = 99;
        obj.unknown_2504 = 0;
        obj.construct_in_place();
        assert_eq!(obj.unknown_0[0], 0xab);
        assert_eq!(obj.unknown_0[UNKNOWN_2508_SIZE - 1], 0xcd);
        assert_eq!(obj.unknown_2500, 0);
        assert_eq!(obj.unknown_2504, UNKNOWN_2508_DEFAULT);
    }

    // ------------------------------------------------------------------------
    // Tests: GM_Menu::OnKey (`game/ui/g_menu.h`)
    // ------------------------------------------------------------------------

    #[test]
    fn menu_on_key_closes_only_on_escape_and_returns_zero() {
        let mut menu = GmMenuBase::new();
        menu.has_parent = true;
        menu.open_id = 42;
        let mut hooks = MockMenuHooks::default();

        // Non-Escape key does not close
        assert_eq!(menu.on_key(DIK_UP, 0, &mut hooks), 0);
        assert!(!menu.closing);
        assert_eq!(menu.close_code, 0);
        assert!(hooks.events.is_empty());

        // Escape key (DIK_ESCAPE == 1) calls MenuClose(-1)
        assert_eq!(menu.on_key(DIK_ESCAPE, 0, &mut hooks), 0);
        assert!(menu.closing);
        assert_eq!(menu.close_code, -1);
        assert_eq!(hooks.events, vec!["child:42:0xffffffff", "close"]);
    }

    #[test]
    fn menu_on_key_without_parent_skips_parent_callback() {
        let mut menu = GmMenuBase::new();
        let mut hooks = MockMenuHooks::default();

        assert_eq!(menu.on_key(DIK_ESCAPE, 0, &mut hooks), 0);
        assert!(menu.closing);
        assert_eq!(menu.close_code, -1);
        assert_eq!(hooks.events, vec!["close"]);
    }
}
