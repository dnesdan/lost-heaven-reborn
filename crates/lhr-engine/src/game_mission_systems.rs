//! Mission systems state (`InitStep::MissionSystems`): compass, semaphores,
//! road blocks, telephones, signal marks, taxi points, city music areas,
//! scream areas, and shadow sorting/ticking.
//!
//! Reference: mafia-re `c894500`, `game/mission/game.cpp:116-177, 609-635,
//! 2189-2196, 3627-3880, 6182-6430, 6849-6926`, `game/tools.cpp:116-123`.
//! Pinned `Game.exe` SHA-256
//! `08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`
//! (base `0x400000`):
//! - `C_compass::Activate`: VA `0x55d770`
//! - `C_game::CompareShadows`: VA `0x5acfb0`
//! - `C_game::S_hlp::cbFindSemaphores`: VA `0x5ad900`
//! - `C_game::LoadSemaphores`: VA `0x5add10`
//! - `C_game::FreeSemaphores`: VA `0x5add70`
//! - `C_game::TickSemaphores`: VA `0x5ade20`
//! - `C_game::LoadCityMusicAreas`: VA `0x5adee0`
//! - `C_game::S_hlp::cbCityMusic`: VA `0x5adf30`
//! - `C_game::LoadRoadBlocks`: VA `0x5b69d0`
//! - `C_game::S_hlp::cbRoadBlock`: VA `0x5b6a50`
//! - `C_game::LoadTaxiPoints`: VA `0x5b6b10`
//! - `C_game::S_hlp::cbFindTaxiPoints`: VA `0x5b6b60`
//! - `C_game::DelSemaphore`: VA `0x5b6d50`
//! - `C_game::LoadTelephones`: VA `0x5b6e00`
//! - `C_game::S_hlp::cbTelephones`: VA `0x5b71b0`
//! - `C_game::DelTelephones`: VA `0x5b7440`
//! - `C_game::IsTelephoneExist`: VA `0x5b7500`
//! - `C_game::CreateSignalMarkIDX`: VA `0x5b7860`
//! - `C_game::LoadScreamAreas`: VA `0x5b90b0`
//! - `C_game::S_hlp::cbScreamArea`: VA `0x5b9110`
//! - `C_game::TickScreamAreas`: VA `0x5b9390`
#![forbid(unsafe_code)]

use std::cmp::Ordering;

use crate::city_base_cache::{CacheBaseBlock, CacheModelSet, CityBaseCache};
use crate::game_housekeeping::{SemaphorePhase, SEMAPHORE_LIGHTS};
use crate::native_transform::{vector_add, vector_scale, vector_square, vector_sub};
use crate::road_network::{RoadNetwork, ROAD_INVALID_NODE};
use crate::script_scheduler::{ActorReferenceId, FrameReferenceId};

/// Semaphore phase advance timer period in milliseconds (`game.cpp:617`).
pub const SEMAPHORE_TIMER_PERIOD_MS: u32 = 3000;
/// Shadow sort/update timer period in milliseconds (`game.cpp:632`).
pub const SHADOW_TIMER_PERIOD_MS: u32 = 823;
/// Traffic sign model names matched by `CreateSignalMarkIDX` (`0x5b7860`,
/// `Game.exe` strings VA `0x6377f0..0x637860`).
pub const SIGNAL_MARK_MODEL_NAMES: [&str; 8] = [
    "dopravni1B.I3D",
    "dopravni2B.I3D",
    "dopravni3B.I3D",
    "dopravni4B.I3D",
    "dopravni5B.I3D",
    "dopravni6B.I3D",
    "dopravni7B.I3D",
    "dopravni8B.I3D",
];

/// Native `S_timer` (`mafia-re/game/tools.h:17-41`) used by semaphores and shadows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MissionTimer {
    pub time: u32,
    pub period: u32,
}

impl Default for MissionTimer {
    fn default() -> Self {
        Self {
            time: 0,
            period: 200,
        }
    }
}

impl MissionTimer {
    pub const fn new(period: u32) -> Self {
        Self { time: 0, period }
    }

    pub fn reset(&mut self, period: u32) {
        self.time = 0;
        self.period = period;
    }

    pub fn tick(&mut self, dt: u32) -> bool {
        self.time = self.time.wrapping_add(dt);
        if self.time <= self.period {
            return false;
        }
        self.time -= self.period;
        true
    }
}

/// Owned `C_compass` (`mafia-re/game/tools.h:141-158`, `tools.cpp:116-123`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CompassState {
    pub frame: Option<FrameReferenceId>,
    pub size_x: i32,
    pub size_y: i32,
    pub pos_x: i32,
    pub pos_y: i32,
}

impl CompassState {
    /// `C_compass::Activate(I3D_frame *frm)` (VA `0x55d770`, `tools.cpp:116-123`).
    pub fn activate(
        &mut self,
        frame: Option<FrameReferenceId>,
        screen_width: i32,
        screen_height: i32,
    ) {
        self.pos_x = screen_width / 25;
        self.pos_y = screen_height / 40;
        self.size_x = screen_width / 15;
        self.size_y = screen_height / 20;
        self.frame = frame;
    }
}

/// One traffic-light semaphore (`C_game::S_semaphore`, `game.h:35-44`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SemaphoreRecord {
    pub model: Option<FrameReferenceId>,
    pub red: Option<FrameReferenceId>,
    pub orange: Option<FrameReferenceId>,
    pub green: Option<FrameReferenceId>,
    pub phase: SemaphorePhase,
}

/// Scene model descriptor passed to [`MissionSystemsState::load_semaphores`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SemaphoreCandidate<'a> {
    pub file_name: &'a str,
    pub red: Option<FrameReferenceId>,
    pub orange: Option<FrameReferenceId>,
    pub green: Option<FrameReferenceId>,
    pub world_dir: [f32; 3],
}

/// Lamp toggle backend for `TickSemaphores` (`0x5ade20`) and `FreeSemaphores`
/// (`0x5add70`).
pub trait SemaphoreFrameBackend {
    fn set_on(&mut self, frame: FrameReferenceId, on: bool);
}

/// One police road block (`C_game::S_RoadBlock`, `game.h:204-214`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RoadBlock {
    pub node: u16,
    pub active: bool,
    pub actors: Vec<ActorReferenceId>,
}

/// One telephone or police alarm box (`C_game::S_Telephone`, `game.h:217-222`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TelephoneRecord {
    /// Scene model frame (`Some`) for scene-enumerated telephones, `None` for
    /// base-cache block telephones.
    pub frame: Option<FrameReferenceId>,
    /// `(block_index, model_index)` inside `CityBaseCache::blocks()` for
    /// base-cache telephones, `None` for scene telephones.
    pub cache_model: Option<(usize, usize)>,
    /// `true` for `PHbox01.i3d`, `false` for `alarm01.i3d`.
    pub phone_box: bool,
}

/// One enemy scream area (`C_game::S_scream_area`, `game.h:413-417`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScreamArea {
    pub frame: FrameReferenceId,
    pub id: u16,
}

/// One shadow item tracked by `C_game::TickShadows` (`S_shadow_item`,
/// `game.h:230-239`).
#[derive(Clone, Debug, PartialEq)]
pub struct ShadowItemRecord {
    pub frame: FrameReferenceId,
    pub shadow_frame: FrameReferenceId,
    pub replaced_frame: Option<FrameReferenceId>,
    pub on: bool,
    pub name: Option<String>,
    pub model_index: u32,
    pub dist: f32,
}

/// Host scene operations invoked by `TickShadows` (`game.cpp:116-177`).
pub trait ShadowTickBackend {
    fn frame_world_pos(&self, frame: FrameReferenceId) -> [f32; 3];
    fn setup_shadow(&mut self, item: &ShadowItemRecord);
    fn link_shadow(&mut self, shadow_frame: FrameReferenceId, parent: Option<FrameReferenceId>);
    fn close_shadow(&mut self, shadow_frame: FrameReferenceId);
    fn update_frame(&mut self, frame: FrameReferenceId);
    fn set_frame_on(&mut self, frame: FrameReferenceId, on: bool);
}

/// Area containment & actor query backend for `TickScreamAreas` (`0x5b9390`).
pub trait ScreamAreaBackend {
    fn area_contains_point(&self, area: FrameReferenceId, pos: [f32; 3]) -> bool;
    fn actor_world_pos(&self, actor: ActorReferenceId) -> [f32; 3];
    fn set_human_scream_areas(&mut self, actor: ActorReferenceId, mask: u16);
}

/// Scene dummy frame candidate for road-block and taxi-point loading.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DummyFrameCandidate<'a> {
    pub frame: FrameReferenceId,
    pub name: &'a str,
    pub world_pos: [f32; 3],
}

/// Scene area frame candidate for city-music and scream-area loading.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AreaFrameCandidate<'a> {
    pub frame: FrameReferenceId,
    pub name: &'a str,
}

/// Scene model candidate for telephone loading (`cbTelephones` `0x5b71b0`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ModelFileCandidate<'a> {
    pub frame: FrameReferenceId,
    pub file_name: &'a str,
}

/// `C_game::CompareShadows` (VA `0x5acfb0`, `game.cpp:3627-3634`) raw integer
/// comparator: `0` when equal, `-1` when `a.dist < b.dist`, `1` otherwise.
pub fn compare_shadows_raw(a: &ShadowItemRecord, b: &ShadowItemRecord) -> i32 {
    if a.dist == b.dist {
        0
    } else if a.dist < b.dist {
        -1
    } else {
        1
    }
}

/// Total-order comparator agreeing with `CompareShadows` (`0x5acfb0`) on all
/// non-NaN distances (with `-0.0 == +0.0` as `Ordering::Equal` and NaNs sorted
/// last so `slice::sort_by` never panics).
pub fn compare_shadow_items(a: &ShadowItemRecord, b: &ShadowItemRecord) -> Ordering {
    if a.dist == b.dist {
        Ordering::Equal
    } else if a.dist < b.dist {
        Ordering::Less
    } else if a.dist > b.dist {
        Ordering::Greater
    } else {
        a.dist.is_nan().cmp(&b.dist.is_nan())
    }
}

/// Parses the hexadecimal ID from an `enm_scrm_*` area name (`cbScreamArea`,
/// VA `0x5b9110`, `game.cpp:6857-6883`). Returns `None` if the name does not
/// match `strlen(name) > 9 && !_strnicmp(name, "enm_scrm_", 9)`.
pub fn parse_scream_area_name(name: &str) -> Option<u16> {
    let bytes = name.as_bytes();
    if bytes.len() <= 9 || !bytes[..9].eq_ignore_ascii_case(b"enm_scrm_") {
        return None;
    }
    let Some(open) = name.find('(') else {
        return Some(0);
    };
    let rest = &name[open + 1..];
    let inner = match rest.find(')') {
        Some(close) => &rest[..close],
        None => rest,
    };
    Some(parse_c_strtoul_hex_u16(inner))
}

/// Approximates MSVC `strtoul(s, &e, 16)` truncated to `u16`: skips leading
/// ASCII whitespace, handles optional `+`/`-` sign and optional `0x`/`0X`
/// prefix, reads hexadecimal digits until the first non-hex character, and
/// truncates the resulting `u32` to `u16`.
fn parse_c_strtoul_hex_u16(s: &str) -> u16 {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c) {
        i += 1;
    }
    let mut neg = false;
    if i < bytes.len() {
        if bytes[i] == b'-' {
            neg = true;
            i += 1;
        } else if bytes[i] == b'+' {
            i += 1;
        }
    }
    if i + 2 <= bytes.len()
        && bytes[i] == b'0'
        && (bytes[i + 1] == b'x' || bytes[i + 1] == b'X')
        && bytes.get(i + 2).is_some_and(|b| b.is_ascii_hexdigit())
    {
        i += 2;
    }
    let mut val: u32 = 0;
    let mut overflow = false;
    let mut any = false;
    while i < bytes.len() {
        let digit = match bytes[i] {
            b'0'..=b'9' => (bytes[i] - b'0') as u32,
            b'a'..=b'f' => (bytes[i] - b'a' + 10) as u32,
            b'A'..=b'F' => (bytes[i] - b'A' + 10) as u32,
            _ => break,
        };
        any = true;
        match val.checked_mul(16).and_then(|v| v.checked_add(digit)) {
            Some(next) => val = next,
            None => overflow = true,
        }
        i += 1;
    }
    if !any {
        return 0;
    }
    let final_u32 = if overflow {
        u32::MAX
    } else if neg {
        val.wrapping_neg()
    } else {
        val
    };
    (final_u32 & 0xffff) as u16
}

/// Owned `InitStep::MissionSystems` state (`game.cpp:609-635`).
#[derive(Clone, Debug, PartialEq)]
pub struct MissionSystemsState {
    pub game_failed: bool,
    pub compass: CompassState,
    pub removed_actors: Vec<ActorReferenceId>,

    pub semaphore_phase_x: i32,
    pub semaphore_phase_z: i32,
    pub semaphore_timer: MissionTimer,
    pub semaphores: Vec<SemaphoreRecord>,

    pub road_blocks: Vec<RoadBlock>,
    pub telephones: Vec<TelephoneRecord>,
    pub signal_mark_idx: Vec<u16>,

    pub taxi_points: Vec<FrameReferenceId>,
    pub taxi_passenger: Option<ActorReferenceId>,

    pub city_music_areas: Vec<FrameReferenceId>,
    pub city_music_area: Option<FrameReferenceId>,
    pub city_music_time: i32,
    pub city_music: i32,
    pub city_music_old: i32,
    pub city_music_paused: bool,

    pub scream_areas: Vec<ScreamArea>,
    pub scream_areas_time: i32,
    pub camera_scream_areas: u16,

    pub shadow_items: Vec<ShadowItemRecord>,
    pub car_shadow_items: Vec<ShadowItemRecord>,
    pub shadow_timer: MissionTimer,
    pub human_shadows_next: bool,
}

impl Default for MissionSystemsState {
    fn default() -> Self {
        Self::new()
    }
}

impl MissionSystemsState {
    pub fn new() -> Self {
        Self {
            game_failed: false,
            compass: CompassState::default(),
            removed_actors: Vec::new(),
            semaphore_phase_x: 0,
            semaphore_phase_z: 5,
            semaphore_timer: MissionTimer::new(SEMAPHORE_TIMER_PERIOD_MS),
            semaphores: Vec::new(),
            road_blocks: Vec::new(),
            telephones: Vec::new(),
            signal_mark_idx: Vec::new(),
            taxi_points: Vec::new(),
            taxi_passenger: None,
            city_music_areas: Vec::new(),
            city_music_area: None,
            city_music_time: -1,
            city_music: -1,
            city_music_old: -1,
            city_music_paused: false,
            scream_areas: Vec::new(),
            scream_areas_time: -1,
            camera_scream_areas: 1,
            shadow_items: Vec::new(),
            car_shadow_items: Vec::new(),
            shadow_timer: MissionTimer::new(SHADOW_TIMER_PERIOD_MS),
            human_shadows_next: true,
        }
    }

    /// Resets scalar state for `InitStep::MissionSystems` (`game.cpp:609-633`):
    /// `game_failed = false`, `compass.Activate(NULL)`, `removed_actors.clear()`,
    /// semaphore phases `0` / `5` and 3000ms timer, `taxi_passenger = None`,
    /// city-music defaults, scream-area defaults (`time = -1`, `camera = 1`),
    /// and shadow timer `Reset(823)` / `human_shadows_next = true`.
    pub fn reset_for_mission_init(&mut self, screen_width: i32, screen_height: i32) {
        self.game_failed = false;
        self.compass.activate(None, screen_width, screen_height);
        self.removed_actors.clear();
        self.semaphore_phase_x = 0;
        self.semaphore_phase_z = 5;
        self.semaphore_timer.time = 0;
        self.semaphore_timer.period = SEMAPHORE_TIMER_PERIOD_MS;
        self.taxi_passenger = None;
        self.city_music_area = None;
        self.city_music_time = -1;
        self.city_music = -1;
        self.city_music_old = -1;
        self.city_music_paused = false;
        self.scream_areas_time = -1;
        self.camera_scream_areas = 1;
        self.shadow_timer.reset(SHADOW_TIMER_PERIOD_MS);
        self.human_shadows_next = true;
    }

    /// `C_game::LoadSemaphores` (VA `0x5add10`) + `cbFindSemaphores` (VA `0x5ad900`).
    /// Note: native `cbFindSemaphores` leaves `S_semaphore::model` unset (`None`).
    pub fn load_semaphores(&mut self, models: &[SemaphoreCandidate<'_>]) {
        self.semaphores.clear();
        for candidate in models {
            let base = basename_backslash(candidate.file_name);
            if !base.eq_ignore_ascii_case("semafor.i3d") {
                continue;
            }
            let phase = if candidate.world_dir[0].abs() > candidate.world_dir[2].abs() {
                SemaphorePhase::PhaseX
            } else {
                SemaphorePhase::PhaseZ
            };
            self.semaphores.push(SemaphoreRecord {
                model: None,
                red: candidate.red,
                orange: candidate.orange,
                green: candidate.green,
                phase,
            });
        }
    }

    /// `C_game::TickSemaphores` (VA `0x5ade20`, `game.cpp:3846-3857`): updates
    /// every semaphore's red/orange/green frames in reverse order from the
    /// 10-phase `SEMAPHORE_LIGHTS` table.
    pub fn tick_semaphores<B: SemaphoreFrameBackend>(&self, backend: &mut B) {
        let phase_x = (self.semaphore_phase_x.rem_euclid(10)) as usize;
        let phase_z = (self.semaphore_phase_z.rem_euclid(10)) as usize;
        let (rx, ox, gx) = SEMAPHORE_LIGHTS[phase_x];
        let (rz, oz, gz) = SEMAPHORE_LIGHTS[phase_z];

        for entry in self.semaphores.iter().rev() {
            let (r, o, g) = match entry.phase {
                SemaphorePhase::PhaseX => (rx, ox, gx),
                SemaphorePhase::PhaseZ => (rz, oz, gz),
            };
            if let Some(frame) = entry.red {
                backend.set_on(frame, r);
            }
            if let Some(frame) = entry.orange {
                backend.set_on(frame, o);
            }
            if let Some(frame) = entry.green {
                backend.set_on(frame, g);
            }
        }
    }

    /// Advances `semaphore_timer` by `dt` (`game.cpp:2189-2196`): when the
    /// 3000ms period elapses, advances both `semaphore_phase_x` and
    /// `semaphore_phase_z` (wrapping `> 9` to `0`) and calls
    /// [`Self::tick_semaphores`].
    pub fn tick_semaphore_timer<B: SemaphoreFrameBackend>(
        &mut self,
        dt: u32,
        backend: &mut B,
    ) -> bool {
        if !self.semaphore_timer.tick(dt) {
            return false;
        }
        self.semaphore_phase_x += 1;
        if self.semaphore_phase_x > 9 {
            self.semaphore_phase_x = 0;
        }
        self.semaphore_phase_z += 1;
        if self.semaphore_phase_z > 9 {
            self.semaphore_phase_z = 0;
        }
        self.tick_semaphores(backend);
        true
    }

    /// `C_game::FreeSemaphores` (VA `0x5add70`, `game.cpp:3830-3842`): turns
    /// all semaphore lamps back on in reverse order, then clears `semaphores`.
    pub fn free_semaphores<B: SemaphoreFrameBackend>(&mut self, backend: &mut B) {
        for entry in self.semaphores.iter().rev() {
            if let Some(frame) = entry.red {
                backend.set_on(frame, true);
            }
            if let Some(frame) = entry.orange {
                backend.set_on(frame, true);
            }
            if let Some(frame) = entry.green {
                backend.set_on(frame, true);
            }
        }
        self.semaphores.clear();
    }

    /// `C_game::DelSemaphore` (VA `0x5b6d50`, `game.cpp:6235-6248`).
    pub fn del_semaphore(&mut self, frame: FrameReferenceId) -> bool {
        for i in (0..self.semaphores.len()).rev() {
            if self.semaphores[i].model == Some(frame) {
                self.semaphores.swap_remove(i);
                return true;
            }
        }
        false
    }

    /// `C_game::LoadRoadBlocks` (VA `0x5b69d0`) + `cbRoadBlock` (VA `0x5b6a50`):
    /// matches dummy frames with ASCII-case-insensitive prefix `"ROADBLOCK"`
    /// (`"ROADBLOCK*"`), looks up the nearest road node, and pushes entries
    /// whose node is not `ROAD_INVALID_NODE` (`0xFFFF`).
    pub fn load_road_blocks(&mut self, dummies: &[DummyFrameCandidate<'_>], roads: &RoadNetwork) {
        self.road_blocks.clear();
        for dummy in dummies {
            let bytes = dummy.name.as_bytes();
            if bytes.len() < 9 || !bytes[..9].eq_ignore_ascii_case(b"ROADBLOCK") {
                continue;
            }
            let node = road_get_near_node_internal(roads, dummy.world_pos);
            if node != ROAD_INVALID_NODE {
                self.road_blocks.push(RoadBlock {
                    node,
                    active: false,
                    actors: Vec::new(),
                });
            }
        }
    }

    /// `C_game::LoadTelephones` (VA `0x5b6e00`) + `cbTelephones` (VA `0x5b71b0`):
    /// collects scene models of `alarm01.i3d` (`phone_box = false`) and
    /// `PHbox01.i3d` (`phone_box = true`), then appends matching models from an
    /// open [`CityBaseCache`].
    pub fn load_telephones(
        &mut self,
        scene_models: &[ModelFileCandidate<'_>],
        base_cache: Option<&CityBaseCache>,
    ) {
        self.telephones.clear();
        self.append_scene_telephones(scene_models);
        if let Some(cache) = base_cache.filter(|c| c.is_open()) {
            self.append_cache_telephones(cache.model_sets(), cache.blocks());
        }
    }

    /// Lower-level helper for `LoadTelephones` (`0x5b6e00`) accepting explicit
    /// model-set and block slices (useful when cache storage is staged outside
    /// [`CityBaseCache`]).
    pub fn append_cache_telephones(
        &mut self,
        model_sets: &[CacheModelSet],
        blocks: &[CacheBaseBlock],
    ) {
        let mut alarm = u16::MAX;
        let mut phone_box = u16::MAX;
        for (i, set) in model_sets.iter().enumerate().rev() {
            let name = trim_nul_ascii(&set.name);
            if name.eq_ignore_ascii_case(b"alarm01.i3d") {
                alarm = i as u16;
            }
            if name.eq_ignore_ascii_case(b"PHbox01.i3d") {
                phone_box = i as u16;
            }
        }
        for (block_idx, block) in blocks.iter().enumerate().rev() {
            for (model_idx, placement) in block.models.iter().enumerate().rev() {
                if placement.model_set == alarm {
                    self.telephones.push(TelephoneRecord {
                        frame: None,
                        cache_model: Some((block_idx, model_idx)),
                        phone_box: false,
                    });
                } else if placement.model_set == phone_box {
                    self.telephones.push(TelephoneRecord {
                        frame: None,
                        cache_model: Some((block_idx, model_idx)),
                        phone_box: true,
                    });
                }
            }
        }
    }

    fn append_scene_telephones(&mut self, scene_models: &[ModelFileCandidate<'_>]) {
        for model in scene_models {
            let base = basename_backslash(model.file_name);
            if base.eq_ignore_ascii_case("alarm01.i3d") {
                self.telephones.push(TelephoneRecord {
                    frame: Some(model.frame),
                    cache_model: None,
                    phone_box: false,
                });
            } else if base.eq_ignore_ascii_case("PHbox01.i3d") {
                self.telephones.push(TelephoneRecord {
                    frame: Some(model.frame),
                    cache_model: None,
                    phone_box: true,
                });
            }
        }
    }

    /// `C_game::DelTelephones` (VA `0x5b7440`, `game.cpp:6321-6334`).
    pub fn del_telephone(&mut self, frame: FrameReferenceId) -> bool {
        for i in (0..self.telephones.len()).rev() {
            if self.telephones[i].frame == Some(frame) {
                self.telephones.swap_remove(i);
                return true;
            }
        }
        false
    }

    /// `C_game::IsTelephoneExist` (VA `0x5b7500`, `game.cpp:6338-6348`).
    pub fn is_telephone_exist(&self, frame: FrameReferenceId) -> bool {
        self.telephones.iter().rev().any(|t| t.frame == Some(frame))
    }

    /// `C_game::CreateSignalMarkIDX` (VA `0x5b7860`, `game.cpp:6398-6430`):
    /// clears `signal_mark_idx`, then if `base_cache` is open scans its model
    /// sets in reverse for `dopravni1B.I3D`..`dopravni8B.I3D`.
    pub fn create_signal_mark_idx(&mut self, base_cache: Option<&CityBaseCache>) {
        self.signal_mark_idx.clear();
        let Some(cache) = base_cache else {
            return;
        };
        if !cache.is_open() {
            return;
        }
        self.create_signal_mark_idx_from_model_sets(cache.model_sets());
    }

    /// Slice-level helper for `CreateSignalMarkIDX` (`0x5b7860`).
    pub fn create_signal_mark_idx_from_model_sets(&mut self, model_sets: &[CacheModelSet]) {
        self.signal_mark_idx.clear();
        for (i, set) in model_sets.iter().enumerate().rev() {
            let name = trim_nul_ascii(&set.name);
            if SIGNAL_MARK_MODEL_NAMES
                .iter()
                .any(|target| name.eq_ignore_ascii_case(target.as_bytes()))
            {
                self.signal_mark_idx.push(i as u16);
            }
        }
    }

    /// `C_game::LoadTaxiPoints` (VA `0x5b6b10`) + `cbFindTaxiPoints` (VA `0x5b6b60`):
    /// collects dummy frames matching `"taxi_point*"` (ASCII case-insensitive).
    pub fn load_taxi_points(&mut self, dummies: &[DummyFrameCandidate<'_>]) {
        self.taxi_points.clear();
        for dummy in dummies {
            let bytes = dummy.name.as_bytes();
            if bytes.len() >= 10 && bytes[..10].eq_ignore_ascii_case(b"taxi_point") {
                self.taxi_points.push(dummy.frame);
            }
        }
    }

    /// `C_game::LoadCityMusicAreas` (VA `0x5adee0`) + `cbCityMusic` (VA `0x5adf30`):
    /// collects area frames whose name has `len > 12` and starts with
    /// `"city_music_"` (ASCII case-insensitive, matching `game.cpp:3876`).
    pub fn load_city_music_areas(&mut self, areas: &[AreaFrameCandidate<'_>]) {
        self.city_music_areas.clear();
        for area in areas {
            let bytes = area.name.as_bytes();
            if bytes.len() > 12 && bytes[..11].eq_ignore_ascii_case(b"city_music_") {
                self.city_music_areas.push(area.frame);
            }
        }
    }

    /// `C_game::LoadScreamAreas` (VA `0x5b90b0`) + `cbScreamArea` (VA `0x5b9110`):
    /// collects area frames matching `enm_scrm_*` (`len > 9`) with their
    /// parenthesized hexadecimal ID (`0` without parentheses).
    pub fn load_scream_areas(&mut self, areas: &[AreaFrameCandidate<'_>]) {
        self.scream_areas.clear();
        for area in areas {
            if let Some(id) = parse_scream_area_name(area.name) {
                self.scream_areas.push(ScreamArea {
                    frame: area.frame,
                    id,
                });
            }
        }
    }

    /// `C_game::TickScreamAreas` (VA `0x5b9390`, `game.cpp:6889-6926`):
    /// computes `camera_scream_areas` (OR of matching area IDs, or `1` when in
    /// none) and updates each active player/entity human's scream-area bitmask
    /// tested 1.0m above its world position.
    pub fn tick_scream_areas<B: ScreamAreaBackend>(
        &mut self,
        camera_world_pos: [f32; 3],
        active_humans: &[ActorReferenceId],
        backend: &mut B,
    ) {
        let mut none = true;
        let mut cam_mask: u16 = 0;
        for area in self.scream_areas.iter().rev() {
            if backend.area_contains_point(area.frame, camera_world_pos) {
                cam_mask |= area.id;
                none = false;
            }
        }
        self.camera_scream_areas = if none { 1 } else { cam_mask };

        for &human in active_humans.iter().rev() {
            let mut pos = backend.actor_world_pos(human);
            pos[1] += 1.0;
            let mut human_none = true;
            let mut ids: u16 = 0;
            for area in self.scream_areas.iter().rev() {
                if backend.area_contains_point(area.frame, pos) {
                    human_none = false;
                    ids |= area.id;
                }
            }
            if human_none {
                ids = 1;
            }
            backend.set_human_scream_areas(human, ids);
        }
    }

    /// `C_game::TickShadows` (`game.cpp:116-177`):
    /// ticks `shadow_timer`, alternates between `shadow_items` (humans) and
    /// `car_shadow_items` (cars), computes squared distance from
    /// `camera_world_pos + camera_world_dir * 3.0` (`0.0` for the player's own
    /// frame or car frame), sorts ascending via [`compare_shadow_items`], and
    /// activates the nearest `max_shadows` entries while deactivating the rest.
    pub fn tick_shadows<B: ShadowTickBackend>(
        &mut self,
        dt: u32,
        max_shadows: i32,
        has_shadow_templates: bool,
        camera_world_pos: [f32; 3],
        camera_world_dir: [f32; 3],
        player_frame: Option<FrameReferenceId>,
        player_car_frame: Option<FrameReferenceId>,
        backend: &mut B,
    ) -> bool {
        if !self.shadow_timer.tick(dt) {
            return false;
        }
        if !has_shadow_templates {
            return false;
        }
        let humans = self.human_shadows_next;
        self.human_shadows_next = !humans;

        let (list, own) = if humans {
            (&mut self.shadow_items, player_frame)
        } else {
            (&mut self.car_shadow_items, player_car_frame)
        };
        if list.is_empty() {
            return false;
        }

        let probe_pos = vector_add(camera_world_pos, vector_scale(camera_world_dir, 3.0));
        for item in list.iter_mut().rev() {
            if Some(item.frame) == own {
                item.dist = 0.0;
            } else {
                let world_pos = backend.frame_world_pos(item.frame);
                item.dist = vector_square(vector_sub(world_pos, probe_pos));
            }
        }

        list.sort_by(compare_shadow_items);

        for i in (0..list.len()).rev() {
            let item = &mut list[i];
            if (i as i32) < max_shadows {
                if !item.on {
                    backend.setup_shadow(item);
                    backend.link_shadow(item.shadow_frame, Some(item.frame));
                    backend.update_frame(item.frame);
                    item.on = true;
                    if let Some(replaced) = item.replaced_frame {
                        backend.set_frame_on(replaced, false);
                    }
                }
            } else if item.on {
                backend.link_shadow(item.shadow_frame, None);
                backend.close_shadow(item.shadow_frame);
                backend.update_frame(item.frame);
                item.on = false;
                if let Some(replaced) = item.replaced_frame {
                    backend.set_frame_on(replaced, true);
                }
            }
        }
        true
    }
}

fn basename_backslash(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or(path)
}

fn trim_nul_ascii(bytes: &[u8]) -> &[u8] {
    match bytes.iter().position(|&b| b == 0) {
        Some(pos) => &bytes[..pos],
        None => bytes,
    }
}

/// Self-contained `C_roads::GetNearNode` (`0x55b370`, `road_web.cpp:357-416`)
/// for [`MissionSystemsState::load_road_blocks`].
fn road_get_near_node_internal(roads: &RoadNetwork, pos: [f32; 3]) -> u16 {
    let links = &roads.links;
    if links.is_empty() {
        return ROAD_INVALID_NODE;
    }
    let last = (links.len() - 1) as u16;
    let mid_start: u16 = if pos[0] < links[0].position()[0] {
        0
    } else if pos[0] > links[last as usize].position()[0] {
        last
    } else {
        let mut lo: u16 = 0;
        let mut hi: u16 = last;
        loop {
            let mid = ((u32::from(lo) + u32::from(hi)) / 2) as u16;
            if pos[0] < links[mid as usize].position()[0] {
                hi = mid;
            } else {
                lo = mid;
            }
            if hi.saturating_sub(lo) <= 1 {
                break mid;
            }
        }
    };

    let mut best = 3.4e38_f32;
    let mut nearest = ROAD_INVALID_NODE;

    let mut down = mid_start;
    while down != ROAD_INVALID_NODE {
        let p = links[down as usize].position();
        let dy = pos[1] - p[1];
        let dx = pos[0] - p[0];
        if dx * dx > best {
            break;
        }
        let dz = pos[2] - p[2];
        let dist = dx * dx + dy * dy + dz * dz;
        if dist < best {
            best = dist;
            nearest = down;
        }
        down = down.wrapping_sub(1);
    }

    let mut up = mid_start.wrapping_add(1);
    while (up as usize) < links.len() {
        let p = links[up as usize].position();
        let dy = pos[1] - p[1];
        let dx = p[0] - pos[0];
        if dx * dx > best {
            break;
        }
        let dz = p[2] - pos[2];
        let dist = dx * dx + dy * dy + dz * dz;
        if dist < best {
            best = dist;
            nearest = up;
        }
        up = up.wrapping_add(1);
    }

    nearest
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::city_base_cache::CacheModelPlacement;
    use crate::road_network::{RoadLink, ROAD_LINK_SIZE, ROAD_POSITION_OFFSET};
    use std::collections::BTreeMap;

    fn frame(id: u32) -> FrameReferenceId {
        FrameReferenceId::from_existing(id)
    }

    fn actor(id: u32) -> ActorReferenceId {
        ActorReferenceId::from_existing(id)
    }

    fn make_link(pos: [f32; 3]) -> RoadLink {
        let mut bytes = [0u8; ROAD_LINK_SIZE];
        bytes[ROAD_POSITION_OFFSET..ROAD_POSITION_OFFSET + 4]
            .copy_from_slice(&pos[0].to_le_bytes());
        bytes[ROAD_POSITION_OFFSET + 4..ROAD_POSITION_OFFSET + 8]
            .copy_from_slice(&pos[1].to_le_bytes());
        bytes[ROAD_POSITION_OFFSET + 8..ROAD_POSITION_OFFSET + 12]
            .copy_from_slice(&pos[2].to_le_bytes());
        RoadLink { bytes }
    }

    struct MockLampBackend {
        states: BTreeMap<u32, bool>,
    }

    impl SemaphoreFrameBackend for MockLampBackend {
        fn set_on(&mut self, frame: FrameReferenceId, on: bool) {
            self.states.insert(frame.identity(), on);
        }
    }

    struct MockShadowBackend {
        positions: BTreeMap<u32, [f32; 3]>,
        linked: BTreeMap<u32, Option<u32>>,
        frame_on: BTreeMap<u32, bool>,
        closed: Vec<u32>,
    }

    impl ShadowTickBackend for MockShadowBackend {
        fn frame_world_pos(&self, frame: FrameReferenceId) -> [f32; 3] {
            *self.positions.get(&frame.identity()).unwrap_or(&[0.0; 3])
        }

        fn setup_shadow(&mut self, _item: &ShadowItemRecord) {}

        fn link_shadow(
            &mut self,
            shadow_frame: FrameReferenceId,
            parent: Option<FrameReferenceId>,
        ) {
            self.linked
                .insert(shadow_frame.identity(), parent.map(|f| f.identity()));
        }

        fn close_shadow(&mut self, shadow_frame: FrameReferenceId) {
            self.closed.push(shadow_frame.identity());
        }

        fn update_frame(&mut self, _frame: FrameReferenceId) {}

        fn set_frame_on(&mut self, frame: FrameReferenceId, on: bool) {
            self.frame_on.insert(frame.identity(), on);
        }
    }

    #[test]
    fn compass_activate_matches_0x55d770_integer_divisions() {
        let mut state = MissionSystemsState::new();
        state.reset_for_mission_init(800, 600);
        assert_eq!(state.compass.frame, None);
        assert_eq!(state.compass.pos_x, 800 / 25);
        assert_eq!(state.compass.pos_y, 600 / 40);
        assert_eq!(state.compass.size_x, 800 / 15);
        assert_eq!(state.compass.size_y, 600 / 20);

        state.compass.activate(Some(frame(77)), 1024, 768);
        assert_eq!(state.compass.frame, Some(frame(77)));
        assert_eq!(state.compass.pos_x, 1024 / 25);
        assert_eq!(state.compass.pos_y, 768 / 40);
        assert_eq!(state.compass.size_x, 1024 / 15);
        assert_eq!(state.compass.size_y, 768 / 20);
    }

    #[test]
    fn semaphores_load_tick_advance_and_free() {
        let mut state = MissionSystemsState::new();
        state.reset_for_mission_init(800, 600);
        state.load_semaphores(&[
            SemaphoreCandidate {
                file_name: "models\\SEMAFOR.I3D",
                red: Some(frame(1)),
                orange: Some(frame(2)),
                green: Some(frame(3)),
                world_dir: [1.0, 0.0, 0.2], // |x| > |z| -> PhaseX (starts 0 = red)
            },
            SemaphoreCandidate {
                file_name: "semafor.i3d",
                red: Some(frame(4)),
                orange: Some(frame(5)),
                green: Some(frame(6)),
                world_dir: [0.1, 0.0, -0.9], // |x| <= |z| -> PhaseZ (starts 5 = green)
            },
            SemaphoreCandidate {
                file_name: "lamp.i3d",
                red: Some(frame(7)),
                orange: None,
                green: None,
                world_dir: [1.0, 0.0, 0.0],
            },
        ]);
        assert_eq!(state.semaphores.len(), 2);

        let mut lamps = MockLampBackend {
            states: BTreeMap::new(),
        };
        state.tick_semaphores(&mut lamps);
        assert!(lamps.states[&1]); // X red
        assert!(!lamps.states[&2]);
        assert!(!lamps.states[&3]);
        assert!(!lamps.states[&4]);
        assert!(!lamps.states[&5]);
        assert!(lamps.states[&6]); // Z green

        // Advance 4 periods -> phase_x = 4 (red), phase_z = 9 (orange).
        for _ in 0..4 {
            assert!(state.tick_semaphore_timer(3001, &mut lamps));
        }
        assert_eq!(state.semaphore_phase_x, 4);
        assert_eq!(state.semaphore_phase_z, 9);
        assert!(lamps.states[&5]); // Z orange

        // One more period wraps phase_z from 9 -> 0 and moves phase_x -> 5 (green).
        assert!(state.tick_semaphore_timer(3001, &mut lamps));
        assert_eq!(state.semaphore_phase_x, 5);
        assert_eq!(state.semaphore_phase_z, 0);
        assert!(lamps.states[&3]); // X green
        assert!(lamps.states[&4]); // Z red

        state.free_semaphores(&mut lamps);
        assert!(state.semaphores.is_empty());
        assert!(lamps.states.values().all(|&on| on));
    }

    #[test]
    fn roadblocks_and_taxi_points_match_native_wildmasks() {
        let roads = RoadNetwork {
            nodes: Vec::new(),
            links: vec![make_link([10.0, 0.0, 0.0]), make_link([50.0, 0.0, 0.0])],
        };
        let dummies = [
            DummyFrameCandidate {
                frame: frame(1),
                name: "ROADBLOCK01",
                world_pos: [48.0, 0.0, 0.0],
            },
            DummyFrameCandidate {
                frame: frame(2),
                name: "roadblock_east",
                world_pos: [12.0, 0.0, 0.0],
            },
            DummyFrameCandidate {
                frame: frame(3),
                name: "taxi_point_01",
                world_pos: [0.0, 0.0, 0.0],
            },
            DummyFrameCandidate {
                frame: frame(4),
                name: "TAXI_POINT",
                world_pos: [0.0, 0.0, 0.0],
            },
            DummyFrameCandidate {
                frame: frame(5),
                name: "unrelated",
                world_pos: [0.0, 0.0, 0.0],
            },
        ];

        let mut state = MissionSystemsState::new();
        state.load_road_blocks(&dummies, &roads);
        assert_eq!(state.road_blocks.len(), 2);
        assert_eq!(state.road_blocks[0].node, 1);
        assert_eq!(state.road_blocks[1].node, 0);
        assert!(!state.road_blocks[0].active);

        state.load_taxi_points(&dummies);
        assert_eq!(state.taxi_points, vec![frame(3), frame(4)]);
    }

    #[test]
    fn telephones_and_signal_marks_scan_scene_and_cache_in_reverse() {
        let mut state = MissionSystemsState::new();
        state.load_telephones(
            &[
                ModelFileCandidate {
                    frame: frame(10),
                    file_name: "models\\ALARM01.I3D",
                },
                ModelFileCandidate {
                    frame: frame(11),
                    file_name: "models\\PHbox01.i3d",
                },
                ModelFileCandidate {
                    frame: frame(12),
                    file_name: "models\\chair.i3d",
                },
            ],
            None,
        );
        assert_eq!(state.telephones.len(), 2);
        assert!(!state.telephones[0].phone_box);
        assert!(state.telephones[1].phone_box);
        assert!(state.is_telephone_exist(frame(10)));
        assert!(state.del_telephone(frame(10)));
        assert!(!state.is_telephone_exist(frame(10)));

        let model_sets = vec![
            CacheModelSet {
                name: b"dopravni1B.I3D".to_vec(),
                ones: Vec::new(),
            },
            CacheModelSet {
                name: b"alarm01.i3d".to_vec(),
                ones: Vec::new(),
            },
            CacheModelSet {
                name: b"PHbox01.i3d".to_vec(),
                ones: Vec::new(),
            },
            CacheModelSet {
                name: b"DOPRAVNI8B.i3d".to_vec(),
                ones: Vec::new(),
            },
        ];
        let blocks = vec![CacheBaseBlock {
            unknown_0: 0,
            unknown_4: 0,
            values: Vec::new(),
            unknown_18: 0,
            unknown_1c: 0,
            unknown_20: 0,
            pairs_a: [[0; 8]; 4],
            pairs_b: [[0; 8]; 4],
            models: vec![
                CacheModelPlacement {
                    unknown_0: [0, 0],
                    model_set: 1, // alarm01
                    unknown_4: [0; 0x40],
                },
                CacheModelPlacement {
                    unknown_0: [0, 0],
                    model_set: 2, // PHbox01
                    unknown_4: [0; 0x40],
                },
            ],
        }];

        state.append_cache_telephones(&model_sets, &blocks);
        // Reverse block/model scan pushes PHbox01 (idx 1) then alarm01 (idx 0).
        assert_eq!(state.telephones.len(), 3);
        assert_eq!(state.telephones[1].cache_model, Some((0, 1)));
        assert!(state.telephones[1].phone_box);
        assert_eq!(state.telephones[2].cache_model, Some((0, 0)));
        assert!(!state.telephones[2].phone_box);

        state.create_signal_mark_idx_from_model_sets(&model_sets);
        // Reverse scan pushes index 3 (dopravni8B) then index 0 (dopravni1B).
        assert_eq!(state.signal_mark_idx, vec![3, 0]);
    }

    #[test]
    fn city_music_and_scream_areas_match_exact_native_rules() {
        let mut state = MissionSystemsState::new();
        state.load_city_music_areas(&[
            AreaFrameCandidate {
                frame: frame(1),
                name: "city_music_a", // len == 12 -> rejected by strlen(name) > 12!
            },
            AreaFrameCandidate {
                frame: frame(2),
                name: "CITY_MUSIC_01", // len == 13 -> accepted
            },
        ]);
        assert_eq!(state.city_music_areas, vec![frame(2)]);

        state.load_scream_areas(&[
            AreaFrameCandidate {
                frame: frame(10),
                name: "enm_scrm_", // len == 9 -> rejected by strlen > 9
            },
            AreaFrameCandidate {
                frame: frame(11),
                name: "enm_scrm_a(1a)",
            },
            AreaFrameCandidate {
                frame: frame(12),
                name: "ENM_SCRM_B(0x04)",
            },
            AreaFrameCandidate {
                frame: frame(13),
                name: "enm_scrm_plain",
            },
        ]);
        assert_eq!(
            state.scream_areas,
            vec![
                ScreamArea {
                    frame: frame(11),
                    id: 0x1a,
                },
                ScreamArea {
                    frame: frame(12),
                    id: 0x04,
                },
                ScreamArea {
                    frame: frame(13),
                    id: 0,
                },
            ]
        );

        struct MockScreamBackend {
            masks: BTreeMap<u32, u16>,
        }
        impl ScreamAreaBackend for MockScreamBackend {
            fn area_contains_point(&self, area: FrameReferenceId, pos: [f32; 3]) -> bool {
                match area.identity() {
                    11 => pos[0] > 0.0,
                    12 => pos[1] > 0.5,
                    _ => false,
                }
            }
            fn actor_world_pos(&self, id: ActorReferenceId) -> [f32; 3] {
                if id.identity() == 1 {
                    [5.0, 0.0, 0.0] // +1.0y => [5, 1, 0] hits 11 and 12 => 0x1e
                } else {
                    [-5.0, -5.0, 0.0] // +1.0y => [-5, -4, 0] hits none => 1
                }
            }
            fn set_human_scream_areas(&mut self, id: ActorReferenceId, mask: u16) {
                self.masks.insert(id.identity(), mask);
            }
        }

        let mut sb = MockScreamBackend {
            masks: BTreeMap::new(),
        };
        state.tick_scream_areas([-10.0, -10.0, 0.0], &[actor(1), actor(2)], &mut sb);
        assert_eq!(state.camera_scream_areas, 1);
        assert_eq!(sb.masks[&1], 0x1e);
        assert_eq!(sb.masks[&2], 1);
    }

    #[test]
    fn tick_shadows_sorts_by_distance_prioritizes_player_and_alternates_lists() {
        let mut state = MissionSystemsState::new();
        state.reset_for_mission_init(800, 600);
        state.shadow_items = vec![
            ShadowItemRecord {
                frame: frame(100), // far human
                shadow_frame: frame(200),
                replaced_frame: Some(frame(300)),
                on: true,
                name: None,
                model_index: 0,
                dist: 0.0,
            },
            ShadowItemRecord {
                frame: frame(101), // player (forced dist = 0.0 even if far)
                shadow_frame: frame(201),
                replaced_frame: Some(frame(301)),
                on: false,
                name: None,
                model_index: 0,
                dist: 0.0,
            },
            ShadowItemRecord {
                frame: frame(102), // near human
                shadow_frame: frame(202),
                replaced_frame: None,
                on: false,
                name: None,
                model_index: 0,
                dist: 0.0,
            },
        ];

        let mut backend = MockShadowBackend {
            positions: BTreeMap::from([
                (100, [50.0, 0.0, 0.0]),
                (101, [999.0, 0.0, 0.0]),
                (102, [4.0, 0.0, 0.0]),
            ]),
            linked: BTreeMap::new(),
            frame_on: BTreeMap::new(),
            closed: Vec::new(),
        };

        // Init calls TickShadows(period + 1) = 824; max_shadows = 2 -> player + near human ON, far OFF.
        let ran = state.tick_shadows(
            SHADOW_TIMER_PERIOD_MS + 1,
            2,
            true,
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0], // probe point at [3, 0, 0]
            Some(frame(101)),
            None,
            &mut backend,
        );
        assert!(ran);
        assert!(!state.human_shadows_next); // toggled to cars for next tick
        assert_eq!(state.shadow_items[0].frame, frame(101));
        assert_eq!(state.shadow_items[0].dist, 0.0);
        assert!(state.shadow_items[0].on);
        assert!(!backend.frame_on[&301]);

        assert_eq!(state.shadow_items[1].frame, frame(102));
        assert!(state.shadow_items[1].on);

        assert_eq!(state.shadow_items[2].frame, frame(100));
        assert!(!state.shadow_items[2].on);
        assert_eq!(backend.linked[&200], None);
        assert_eq!(backend.closed, vec![200]);
        assert!(backend.frame_on[&300]);

        assert_eq!(
            compare_shadows_raw(&state.shadow_items[0], &state.shadow_items[0]),
            0
        );
        assert_eq!(
            compare_shadows_raw(&state.shadow_items[0], &state.shadow_items[1]),
            -1
        );
        assert_eq!(
            compare_shadows_raw(&state.shadow_items[2], &state.shadow_items[1]),
            1
        );
    }
}
