#![forbid(unsafe_code)]
//! Ported `C_entity` Part B (Combat / AI / Serialization) (`Game.exe`) from `mafia-re`.
//!
//! Reference: `mafia-re` `game/ai/jp_ai_entity.h` and `game/ai/jp_ai_entity.cpp`
//! (lines 14135-16748).
//!
//! Pinned `Game.exe` base `0x400000`:
//! - `0x1297e0` (VA `0x005297e0`): `C_entity::SpawnPolice` -> [`AiEntityCombat::spawn_police`]
//! - `0x1299d0` (VA `0x005299d0`): `C_entity::LockSubstate` -> [`AiEntityCombat::lock_substate`]
//! - `0x129c70` (VA `0x00529c70`): `C_entity::UnlockSubstate` -> [`AiEntityCombat::unlock_substate`]
//! - `0x129d00` (VA `0x00529d00`): `C_entity::hasLockedState` -> [`AiEntityCombat::has_locked_state`]
//! - `0x129d10` (VA `0x00529d10`): `C_entity::hasLockedSubstate` -> [`AiEntityCombat::has_locked_substate`]
//! - `0x129da0` (VA `0x00529da0`): `C_entity::GetGroupPosition` -> [`AiEntityCombat::get_group_position`]
//! - `0x129e00` (VA `0x00529e00`): `C_entity::GetVisLogsSize` -> [`AiEntityCombat::get_vis_logs_size`]
//! - `0x129e10` (VA `0x00529e10`): `C_entity::SaveVisLogs` -> [`AiEntityCombat::save_vis_logs`]
//! - `0x129ee0` (VA `0x00529ee0`): `C_entity::LoadVisLogs` -> [`AiEntityCombat::load_vis_logs`]
//! - `0x129f80` (VA `0x00529f80`): `C_entity::GetSensorsSize` -> [`AiEntityCombat::get_sensors_size`]
//! - `0x129f90` (VA `0x00529f90`): `C_entity::SaveSensors` -> [`AiEntityCombat::save_sensors`]
//! - `0x12a2b0` (VA `0x0052a2b0`): `C_entity::LoadSensors` -> [`AiEntityCombat::load_sensors`]
//! - `0x12a540` (VA `0x0052a540`): `C_entity::GetLogsSize` -> [`AiEntityCombat::get_logs_size`]
//! - `0x12a5a0` (VA `0x0052a5a0`): `C_entity::SaveLogs` -> [`AiEntityCombat::save_logs`]
//! - `0x12a880` (VA `0x0052a880`): `C_entity::LoadLogs` -> [`AiEntityCombat::load_logs`]
//! - `0x12aab0` (VA `0x0052aab0`): `C_entity::GetCharacterSize` -> [`AiEntityCombat::get_character_size`]
//! - `0x12aac0` (VA `0x0052aac0`): `C_entity::SaveCharacter` -> [`AiEntityCombat::save_character`]
//! - `0x12ab80` (VA `0x0052ab80`): `C_entity::LoadCharacter` -> [`AiEntityCombat::load_character`]
//! - `0x12ac40` (VA `0x0052ac40`): `C_entity::GetStateSize` -> [`AiEntityCombat::get_state_size`]
//! - `0x12aca0` (VA `0x0052aca0`): `C_entity::SaveState` -> [`AiEntityCombat::save_state`]
//! - `0x12af90` (VA `0x0052af90`): `C_entity::LoadState` -> [`AiEntityCombat::load_state`]
//! - `0x12b4a0` (VA `0x0052b4a0`): `C_entity::GetActionSize` -> [`AiEntityCombat::get_action_size`]
//! - `0x12b600` (VA `0x0052b600`): `C_entity::GetActionManSize` -> [`AiEntityCombat::get_action_man_size`]
//! - `0x12b6c0` (VA `0x0052b6c0`): `C_entity::SaveActionMan` -> [`AiEntityCombat::save_action_man`]
//! - `0x12c400` (VA `0x0052c400`): `C_entity::LoadActionMan` -> [`AiEntityCombat::load_action_man`]
//! - `0x12db20` (VA `0x0052db20`): `C_entity::SaveGameGetSize(void)` -> [`AiEntityCombat::save_game_get_size`]
//! - `0x12db80` (VA `0x0052db80`): `C_entity::SaveGameSave(void **)` -> [`AiEntityCombat::save_game_save`]
//! - `0x12dc40` (VA `0x0052dc40`): `C_entity::SaveGameLoad(void **)` -> [`AiEntityCombat::save_game_load`]
//! - `0x12dd00` (VA `0x0052dd00`): `C_entity::isInEntityFireArea` -> [`AiEntityCombat::is_in_entity_fire_area`]
//! - `0x12e060` (VA `0x0052e060`): `C_entity::isInPlayerFireArea` -> [`AiEntityCombat::is_in_player_fire_area`]
//! - `0x12e590` (VA `0x0052e590`): `C_entity::GetFireMetrics` -> [`AiEntityCombat::get_fire_metrics`]
//! - `0x12e5f0` (VA `0x0052e5f0`): `C_entity::GetPlayerFireMetrics` -> [`AiEntityCombat::get_player_fire_metrics`]
//! - `0x12e690` (VA `0x0052e690`): `C_entity::GetTarget` -> [`AiEntityCombat::get_target`]
//! - `0x12e740` (VA `0x0052e740`): `C_entity::BewareCrossFire` -> [`AiEntityCombat::beware_cross_fire`]
//! - `0x12e9d0` (VA `0x0052e9d0`): `C_entity::isHearedShooting` -> [`AiEntityCombat::is_heared_shooting`]
//! - `0x12f850` (VA `0x0052f850`): `C_entity::IsInDanger` -> [`AiEntityCombat::is_in_danger`]
//! - `0x12ff50` (VA `0x0052ff50`): `C_entity::SedniNaPrdelASledujKino` -> [`AiEntityCombat::sedni_na_prdel_a_sleduj_kino`]
//! - `0x12ffe0` (VA `0x0052ffe0`): `C_entity::VzbudSeUzSouTitulky` -> [`AiEntityCombat::vzbud_se_uz_sou_titulky`]
//! - `0x130080` (VA `0x00530080`): `C_entity::AddBlockedCon` -> [`AiEntityCombat::add_blocked_con`]

use std::cmp::Ordering;
use std::f32::consts::PI;
use std::ops::Sub;

// ---------------------------------------------------------------------------
// Core Identifiers & Constants
// ---------------------------------------------------------------------------

/// Stable handle for an actor in the mission (`C_actor *`).
pub type ActorId = u32;
/// Stable handle for a segment corner (`ai_seg_corner *`).
pub type CornerId = u32;
/// Stable handle for a child aim frame (`I3D_frame *`).
pub type FrameId = u32;
/// Stable handle for a shadow registration (`C_entity::shadow`).
pub type ShadowHandle = u32;

/// Actor type constants (`C_actor.h`).
pub const ACTOR_PLAYER: i32 = 2;
pub const ACTOR_CAR: i32 = 4;
pub const ACTOR_ENTITY: i32 = 0x1b;

/// Actor cutscene flags (`C_actor.h`).
pub const ACTF_CUTSCENE_PLAYED: u32 = 0x1;
pub const ACTF_CUTSCENE_PLAY: u32 = 0x4;

/// Human action states (`C_human.h`).
pub const HUMAN_ACTION_STAND: i32 = 1;
pub const HUMAN_ACTION_WALK: i32 = 2;
pub const HUMAN_ACTION_CAR: i32 = 9;

/// Entity script flags (`jp_ai_entity.h`).
pub const ESCRIPTF_JOB_DONE: u32 = 0x200;
pub const ESCRIPTF_HIDDEN: u32 = 0x20000;
pub const ESCRIPTF_AZ_PO_PANICE: u32 = 0x40000;

/// Wayfinding mode for AI actions (`WEBF_PEDESTRIAN | WEBF_WALK_AREA`).
pub const ENTITY_AI_WEBF: u32 = 0x3;

/// Entity AI states & offsets (`jp_ai_entity.h`).
pub const ENTITY_STATE_SCRIPT: u32 = 0;
pub const ENTITY_STATE_1: u32 = 1;
pub const ENTITY_STATE_HOSTILE: u32 = 2;
pub const ENTITY_STATE_FIGHT: u32 = 3;
pub const ENTITY_STATE_PANIC: u32 = 4;
pub const ENTITY_STATE_POLICE: u32 = 6;
pub const ENTITY_STATE_BLOCKED: u32 = 666;
pub const ENTITY_STATE_NONE: u32 = 666;
pub const ENTITY_STATE_STOPPED: u32 = 10000;

/// Entity AI substates (`jp_ai_entity.h`).
pub const ENTITY_SUB_SCRIPT: i32 = 0;
pub const ENTITY_SUB_POLICE_IDLE: u32 = 0;
pub const ENTITY_SUB_POLICE_BARRICADE: u32 = 1;
pub const ENTITY_SUB_POLICE_FIGHT: u32 = 2;
pub const ENTITY_SUB_POLICE_FIRE: u32 = 3;
pub const ENTITY_SUB_POLICE_TO_CAR: u32 = 4;
pub const ENTITY_SUB_POLICE_GET_OUT: u32 = 5;
pub const ENTITY_SUB_POLICE_IN_CAR: u32 = 6;
pub const ENTITY_SUB_POLICE_ACTION: u32 = 7;

/// Entity AI state flags (`jp_ai_entity.h`).
pub const AISTATEF_DISMISSED: u32 = 0x8;
pub const AISTATEF_IN_FIRE_AREA: u32 = 0x10;
pub const AISTATEF_IN_FIRE_LINE: u32 = 0x20;

/// Entity factions (`jp_ai_entity.h`).
pub const ENTITY_FACTION_FRIEND: u32 = 0;
pub const ENTITY_FACTION_DEFAULT: u32 = 1;
pub const ENTITY_FACTION_POLICE: u32 = 2;
pub const ENTITY_FACTION_3: u32 = 3;
pub const ENTITY_FACTION_MAFIOSO: u32 = 4;
pub const ENTITY_FACTION_5: u32 = 5;
pub const ENTITY_FACTION_ARMED_DRIVER: u32 = 6;

/// Character log relations (`jp_ai_entity.h`).
pub const LOGREL_FRIEND: u32 = 0;
pub const LOGREL_ENEMY: u32 = 1;
pub const LOGREL_SUSPECT: u32 = 2;
pub const LOGREL_NEUTRAL: u32 = 3;

/// Sense constants (`jp_ai_entity.h`).
pub const SENSE_NUM_CONTACTS: usize = 8;
pub const AISENSORS_CONTACTS: usize = 8;
pub const AIVISLOGS_ENTRIES: usize = 8;
pub const VISLOG_NONE: f32 = 666.0;
pub const VISLOG_BONES: u32 = 6;
pub const SENSE_CON_NEW: i32 = 1;
pub const SENSE_CON_UPDATED: i32 = 2;
pub const ARENA_SOUND_STEP: u32 = 1;
pub const ARENA_SOUND_SHOT: u32 = 2;

/// Talkman constants (`jp_ai_entity.h`).
pub const AITALK_SLOTS: usize = 4;
pub const TALKF_SAID: u32 = 0x8;

/// Fight mode indices (`jp_ai_entity.h`).
pub const FIGHTMODE_NORMAL: usize = 0;
pub const FIGHTMODE_CROUCH: usize = 1;
pub const FIGHTMODE_CORNER: usize = 2;
pub const FIGHTMODE_NONE: usize = 5;
pub const FIGHTMODES: usize = 6;

/// Blocked connection node sentinel (`jp_ai_main.h`).
pub const BLOCKED_CON_NODE: u32 = 666;

/// Savegame constants (`jp_ai_entity.h`).
pub const ENTITY_SAVEGAME_VERSION: i32 = 1;
pub const ENTITY_NAME_LEN: usize = 0x20;
pub const AIACTION_NAME_LEN: usize = 0x20;
pub const SHADOW_TYPE_HUMAN: u32 = 0;

/// Action types (`jp_ai_entity.h`).
pub const AIACTION_MOVE: u32 = 0x0;
pub const AIACTION_FOLLOW: u32 = 0x1;
pub const AIACTION_UNKNOWN_2: u32 = 0x2;
pub const AIACTION_POSETO: u32 = 0x3;
pub const AIACTION_UNKNOWN_4: u32 = 0x4;
pub const AIACTION_TURNTO: u32 = 0x5;
pub const AIACTION_FIRE: u32 = 0x6;
pub const AIACTION_OPENDOOR: u32 = 0x7;
pub const AIACTION_FOLLOWLINK: u32 = 0x8;
pub const AIACTION_BLOCKEDWAY: u32 = 0x9;
pub const AIACTION_RUNAWAYDIST: u32 = 0xa;
pub const AIACTION_SIDELOOK: u32 = 0xb;
pub const AIACTION_BACKLOOK: u32 = 0xc;
pub const AIACTION_UNLINK: u32 = 0xd;
pub const AIACTION_UNKNOWN_E: u32 = 0xe;
pub const AIACTION_UNKNOWN_F: u32 = 0xf;
pub const AIACTION_RUNCLOSERTO: u32 = 0x10;
pub const AIACTION_LOOKAROUND: u32 = 0x11;
pub const AIACTION_FREEZE: u32 = 0x12;
pub const AIACTION_CLOSEDOOR: u32 = 0x13;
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

/// Action flags & state constants.
pub const CARJUMPF_ASKED: u32 = 0x1;
pub const BARRICADEFIGHT_STATE_WAIT: i32 = 0;
pub const POLICEACTION_STATE_CHASE: i32 = 1;

/// Deserialization allocation caps to prevent OOM on corrupt save streams.
pub const MAX_DESERIALIZED_LOGS: usize = 4096;
pub const MAX_DESERIALIZED_BLOCKED_CONS: usize = 4096;
pub const MAX_DESERIALIZED_SUBSTATE_LOCKS: usize = 4096;
pub const MAX_DESERIALIZED_ACTIONS: usize = 4096;

/// Native 32-bit `sizeof` values for action params.
const PARAMS_SIZE_BARRICADEFIGHT: u32 = 0x1c;
const PARAMS_SIZE_POLICEACTION: u32 = 0x60;
const PARAMS_SIZE_CARJUMP: u32 = 0x10;
const PARAMS_SIZE_STRAFEBEWARE: u32 = 0x30;

/// Native 32-bit `sizeof` values for state records.
const BLOCKED_CON_WIRE_SIZE: usize = 16;
const SUBSTATE_LOCK_WIRE_SIZE: usize = 12;
const STATE_FIXED_WIRE_SIZE: usize = 0x168;

// ---------------------------------------------------------------------------
// Math & Utility Helpers
// ---------------------------------------------------------------------------

#[inline]
fn sanitize_finite(v: f32, fallback: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        fallback
    }
}

/// 3D vector mirroring `S_vector`.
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

    pub fn dot(self, rhs: Self) -> f32 {
        self.x * rhs.x + self.y * rhs.y + self.z * rhs.z
    }

    pub fn magnitude_sq(self) -> f32 {
        self.dot(self)
    }

    pub fn magnitude(self) -> f32 {
        let sq = self.magnitude_sq();
        if sq.is_finite() && sq > 0.0 {
            sq.sqrt()
        } else {
            0.0
        }
    }

    pub fn div_scalar(self, s: f32) -> Self {
        if !s.is_finite() || s == 0.0 {
            return Self::ZERO;
        }
        Self {
            x: self.x / s,
            y: self.y / s,
            z: self.z / s,
        }
    }

    pub fn normalized(self) -> Self {
        let len = self.magnitude();
        if len > 0.0 && len.is_finite() {
            self.div_scalar(len)
        } else {
            Self::ZERO
        }
    }
}

impl Sub for Vec3 {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self::Output {
        Self {
            x: self.x - rhs.x,
            y: self.y - rhs.y,
            z: self.z - rhs.z,
        }
    }
}

// ---------------------------------------------------------------------------
// Safe Binary Serialization Buffers (`MemWrite` / `MemRead`)
// ---------------------------------------------------------------------------

/// Safe little-endian writer mirroring `C_entity::MemWrite`.
#[derive(Debug, Default)]
pub struct SaveWriter {
    buf: Vec<u8>,
}

impl SaveWriter {
    pub fn new() -> Self {
        Self { buf: Vec::new() }
    }

    pub fn with_capacity(cap: usize) -> Self {
        Self {
            buf: Vec::with_capacity(cap),
        }
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.buf
    }

    pub fn into_vec(self) -> Vec<u8> {
        self.buf
    }

    pub fn len(&self) -> usize {
        self.buf.len()
    }

    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    pub fn write_bytes(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    pub fn write_u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn write_i32(&mut self, v: i32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn write_f32(&mut self, v: f32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn write_vec3(&mut self, v: Vec3) {
        self.write_f32(v.x);
        self.write_f32(v.y);
        self.write_f32(v.z);
    }

    /// Writes a fixed-size NUL-terminated 32-byte C string (`ENTITY_NAME_LEN`).
    pub fn write_fixed_name(&mut self, name: &str) {
        let mut raw = [0u8; ENTITY_NAME_LEN];
        let src = name.as_bytes();
        let copy_len = src.len().min(ENTITY_NAME_LEN - 1);
        raw[..copy_len].copy_from_slice(&src[..copy_len]);
        self.buf.extend_from_slice(&raw);
    }
}

/// Safe little-endian reader mirroring `C_entity::MemRead`.
#[derive(Debug, Clone)]
pub struct SaveReader<'a> {
    buf: &'a [u8],
    cursor: usize,
}

impl<'a> SaveReader<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        Self { buf, cursor: 0 }
    }

    pub fn position(&self) -> usize {
        self.cursor
    }

    pub fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.cursor)
    }

    pub fn read_bytes(&mut self, len: usize) -> Option<&'a [u8]> {
        let end = self.cursor.checked_add(len)?;
        if end > self.buf.len() {
            return None;
        }
        let slice = &self.buf[self.cursor..end];
        self.cursor = end;
        Some(slice)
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
        Some(Vec3 { x, y, z })
    }

    /// Reads a fixed 32-byte NUL-terminated name (`ENTITY_NAME_LEN`).
    pub fn read_fixed_name(&mut self) -> Option<String> {
        let raw = self.read_bytes(ENTITY_NAME_LEN)?;
        let nul = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
        Some(String::from_utf8_lossy(&raw[..nul]).into_owned())
    }
}

// ---------------------------------------------------------------------------
// World / Mission Resolver Traits
// ---------------------------------------------------------------------------

/// External mission/game lookup hooks required by serialization & deserialization.
pub trait ActorResolver {
    /// Returns the actor's frame name (`act->GetFrame()->GetName()`).
    fn actor_name(&self, id: ActorId) -> Option<&str>;
    /// Returns whether `act->IsNotSaved()` is true.
    fn is_not_saved(&self, id: ActorId) -> bool;
    /// Returns `act->GetNumber()` (actor GUID).
    fn actor_number(&self, id: ActorId) -> Option<i32>;
    /// `act_mission->FindActorByName(name)`.
    fn find_actor_by_name(&self, name: &str) -> Option<ActorId>;
    /// `act_mission->GetGame()->GetActorFromGUID(guid)`.
    fn actor_from_guid(&self, guid: i32) -> Option<ActorId>;
    /// `target->GetFrame()->FindChildFrame("Back2", ENUMF_ALL)`.
    fn find_back2_frame(&self, actor: ActorId) -> Option<FrameId>;
    /// Searches `AIManager.GetSegments()` for special type 2 matching `corner`.
    fn find_corner_location(&self, corner: CornerId) -> Option<(u32, u32)>;
    /// Resolves `(seg_index, special_index)` to a corner if its special id is 2.
    fn get_corner_by_location(&self, seg_index: u32, special_index: u32) -> Option<CornerId>;
}

/// Snapshot of a player for `GetPlayerFireMetrics` / `isInPlayerFireArea` / `BewareCrossFire`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerFireView {
    pub actor_id: ActorId,
    pub world_pos: Vec3,
    pub world_dir: Vec3,
    /// `Some(weapon_model->GetWorldDir())` if `player->GetWeaponModel() != NULL`.
    pub weapon_model_dir: Option<Vec3>,
    /// `Some((range, accuracy))` if `player->GetInventory().GetWeaponInRightHand() != NULL`.
    pub right_hand_weapon: Option<(f32, f32)>,
    pub strike_time: u32,
    pub is_aimed: bool,
}

/// Snapshot of another entity for `BewareCrossFire`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EntityFireView {
    pub actor_id: ActorId,
    pub world_pos: Vec3,
    pub target_world_pos: Option<Vec3>,
    pub weapon_max_range: f32,
    pub weapon_rozptyl: f32,
    pub strike_time: u32,
    pub is_aimed: bool,
}

/// Actor snapshot returned by [`CrossFireWorld::inspect_actor`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CrossFireActor {
    Entity(EntityFireView),
    Player(PlayerFireView),
    Other { actor_type: i32 },
}

/// World query interface used by [`AiEntityCombat::beware_cross_fire`].
pub trait CrossFireWorld {
    fn inspect_actor(&self, actor_id: ActorId) -> Option<CrossFireActor>;
}

// ---------------------------------------------------------------------------
// Component Structs (matching `jp_ai_entity.h`)
// ---------------------------------------------------------------------------

/// `ai_fire_area` (`jp_ai_entity.h:30-39`), 0x28 bytes.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AiFireArea {
    pub pos: Vec3,
    pub dir: Vec3,
    pub range: f32,
    pub cos_near: f32,
    pub cos_far: f32,
    pub cos_dot: f32,
}

impl AiFireArea {
    fn write_to(&self, w: &mut SaveWriter) {
        w.write_vec3(self.pos);
        w.write_vec3(self.dir);
        w.write_f32(self.range);
        w.write_f32(self.cos_near);
        w.write_f32(self.cos_far);
        w.write_f32(self.cos_dot);
    }

    fn read_from(r: &mut SaveReader<'_>) -> Option<Self> {
        Some(Self {
            pos: r.read_vec3()?,
            dir: r.read_vec3()?,
            range: r.read_f32()?,
            cos_near: r.read_f32()?,
            cos_far: r.read_f32()?,
            cos_dot: r.read_f32()?,
        })
    }
}

/// `ai_corner_hide_info` (`jp_ai_entity.h:481-489`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AiCornerHideInfo {
    pub pos: Vec3,
    pub dir: Vec3,
    pub corner: Option<CornerId>,
    pub side: u32,
    pub distance: f32,
}

/// `ai_substate_lock` (`jp_ai_entity.h:1450-1455`), 12 bytes.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AiSubstateLock {
    pub state: u32,
    pub substate: u32,
    pub time: f32,
}

/// `blocked_con` (`jp_ai_main.h:64-70`), 16 bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BlockedCon {
    pub node: u32,
    pub blocked_node: u32,
    pub conn: u32,
    pub time: u32,
}

/// `ai_modifier` (`jp_ai_entity.h:898-933`), 12 bytes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AiModifier {
    pub value: f32,
    pub rate: f32,
    pub time: u32,
}

impl Default for AiModifier {
    fn default() -> Self {
        Self {
            value: 1.0,
            rate: 0.0,
            time: 0,
        }
    }
}

/// `ai_talk_slot` (`jp_ai_entity.h:1336-1347`), 0x24 bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AiTalkSlot {
    pub flags: u32,
    pub slot_type: u32,
    pub last_sound: u32,
    pub delay: i32,
    pub delay_range: u32,
    pub last_time: u32,
    pub next_time: u32,
    pub probability: u32,
    pub priority: i32,
}

/// `ai_talkman` (`jp_ai_entity.h:1350-1371`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiTalkman {
    pub enabled: bool,
    pub slots: [AiTalkSlot; AITALK_SLOTS],
}

impl Default for AiTalkman {
    fn default() -> Self {
        let slot = AiTalkSlot {
            probability: 100,
            ..AiTalkSlot::default()
        };
        Self {
            enabled: true,
            slots: [slot; AITALK_SLOTS],
        }
    }
}

impl AiTalkman {
    /// Clears `TALKF_SAID` on all 4 slots (`ai_talkman::NewFrame`).
    pub fn new_frame(&mut self) {
        for slot in &mut self.slots {
            slot.flags &= !TALKF_SAID;
        }
    }
}

/// `ai_vis_entry` (`jp_ai_entity.h:1069-1076`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AiVisEntry {
    pub next_time: u32,
    pub distance: f32,
    pub visible_bits: u32,
    pub bone: u32,
    pub actor: Option<ActorId>,
}

impl Default for AiVisEntry {
    fn default() -> Self {
        Self {
            next_time: 0,
            distance: VISLOG_NONE,
            visible_bits: 0,
            bone: VISLOG_BONES - 1,
            actor: None,
        }
    }
}

/// `ai_vis_logs` (`jp_ai_entity.h:1078-1103`).
#[derive(Debug, Clone, PartialEq)]
pub struct AiVisLogs {
    pub entries: [AiVisEntry; AIVISLOGS_ENTRIES],
    pub tick_time: u32,
    pub corpse_time: u32,
    pub locked_entry: i32,
}

impl Default for AiVisLogs {
    fn default() -> Self {
        Self {
            entries: [AiVisEntry::default(); AIVISLOGS_ENTRIES],
            tick_time: 0,
            corpse_time: 0,
            locked_entry: 666,
        }
    }
}

/// `ai_blob` (`C_human.h:282-289`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AiBlob {
    pub pos: Vec3,
    pub dir: Vec3,
    pub time: u32,
    pub flags: u32,
    pub actor: Option<ActorId>,
}

/// `ai_visual_contact` (`jp_ai_entity.h:937-945`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AiVisualContact {
    pub first_time: u32,
    pub time: u32,
    pub state: i32,
    pub act: Option<ActorId>,
    pub level: f32,
    pub level_change: f32,
}

/// `ai_sound_contact` (`jp_ai_entity.h:962-970`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AiSoundContact {
    pub pos: Vec3,
    pub time: u32,
    pub id: u32,
    pub act: Option<ActorId>,
    pub level: f32,
    pub level_change: f32,
}

/// `ai_smell_contact` (`jp_ai_entity.h:974-983`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AiSmellContact {
    pub first_time: u32,
    pub time: u32,
    pub state: i32,
    pub blob: Option<AiBlob>,
    pub act: Option<ActorId>,
    pub level: f32,
    pub level_change: f32,
}

/// `ai_sensors` (`jp_ai_entity.h:996-1059`).
#[derive(Debug, Clone, PartialEq)]
pub struct AiSensors {
    pub visual: [AiVisualContact; SENSE_NUM_CONTACTS],
    pub sound: [AiSoundContact; SENSE_NUM_CONTACTS],
    pub smell: [AiSmellContact; SENSE_NUM_CONTACTS],
    pub visual_min: f32,
    pub sound_min: f32,
    pub smell_min: f32,
    pub visual_max: f32,
    pub sound_max: f32,
    pub smell_max: f32,
    pub visual_min_i: usize,
    pub sound_min_i: usize,
    pub smell_min_i: usize,
    pub visual_max_i: usize,
    pub sound_max_i: usize,
    pub smell_max_i: usize,
}

impl Default for AiSensors {
    fn default() -> Self {
        Self {
            visual: [AiVisualContact::default(); SENSE_NUM_CONTACTS],
            sound: [AiSoundContact::default(); SENSE_NUM_CONTACTS],
            smell: [AiSmellContact::default(); SENSE_NUM_CONTACTS],
            visual_min: 0.0,
            sound_min: 0.0,
            smell_min: 0.0,
            visual_max: 0.0,
            sound_max: 0.0,
            smell_max: 0.0,
            visual_min_i: 0,
            sound_min_i: 0,
            smell_min_i: 0,
            visual_max_i: 0,
            sound_max_i: 0,
            smell_max_i: 0,
        }
    }
}

impl AiSensors {
    pub fn has_visual_con(&self, act: ActorId) -> Option<usize> {
        self.visual
            .iter()
            .position(|c| c.state != 0 && c.act == Some(act))
    }

    pub fn has_smell_con(&self, act: ActorId) -> Option<usize> {
        self.smell
            .iter()
            .position(|c| c.state != 0 && c.act == Some(act))
    }

    /// `ai_sensors::isVisible` (`jp_ai_entity.cpp:455-461`).
    pub fn is_visible(&self, act: ActorId, sight: f32) -> bool {
        let Some(idx) = self.has_visual_con(act) else {
            return false;
        };
        let level = self.visual[idx].level;
        let threshold = 1.05 - sanitize_finite(sight, 0.0);
        level.is_finite() && level > threshold
    }

    /// `ai_sensors::AnalyzeBlob` (`jp_ai_entity.cpp:534-543`).
    pub fn analyze_blob(blob: AiBlob, game_time: u32) -> AiSmellContact {
        AiSmellContact {
            first_time: 0,
            time: game_time,
            state: SENSE_CON_NEW,
            blob: Some(blob),
            act: blob.actor,
            level: 1.0,
            level_change: 0.0,
        }
    }

    /// `ai_sensors::NewSmellCon` + `UpdateSmellCon` + `UpdateSMELL`.
    pub fn new_smell_con(&mut self, mut con: AiSmellContact) {
        let existing = con.act.and_then(|a| self.has_smell_con(a));
        if let Some(idx) = existing {
            let old_level = self.smell[idx].level;
            let delta = con.level - old_level;
            let slot = &mut self.smell[idx];
            slot.time = con.time;
            slot.state = SENSE_CON_UPDATED;
            slot.blob = con.blob;
            slot.level = con.level;
            slot.level_change = slot.level_change * 0.75 + delta * 0.25;
            self.recompute_smell_bounds();
        } else {
            let slot_idx = self.smell_min_i.min(SENSE_NUM_CONTACTS - 1);
            con.first_time = con.time;
            con.level_change = 0.0;
            self.smell[slot_idx] = con;
            self.recompute_smell_bounds();
        }
    }

    fn recompute_smell_bounds(&mut self) {
        let mut min_v = 1.0_f32;
        let mut max_v = 0.0_f32;
        let mut min_i = 0usize;
        let mut max_i = 0usize;
        for (i, s) in self.smell.iter().enumerate() {
            let lvl = sanitize_finite(s.level, 0.0);
            if lvl <= min_v {
                min_v = lvl;
                min_i = i;
            }
            if lvl >= max_v {
                max_v = lvl;
                max_i = i;
            }
        }
        self.smell_min = min_v;
        self.smell_min_i = min_i;
        self.smell_max = max_v;
        self.smell_max_i = max_i;
    }
}

/// `ai_character_log` (`jp_ai_entity.h:1127-1176`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AiCharacterLog {
    pub character: Option<ActorId>,
    pub encounters: u32,
    pub relation: u32,
    pub damage_dealt: f32,
    pub damage_taken: f32,
    pub provocation: f32,
    pub contact_time: u32,
    pub contact_end: u32,
    pub event_time: u32,
    pub seen_time: u32,
    pub heard_time: u32,
    pub smelled_time: u32,
    pub armed_time: u32,
    pub shot_time: u32,
    pub tick_time: u32,
    pub damage_rate: f32,
    pub damage_rate_avg: f32,
    pub hostility: f32,
    pub ohrozeni: f32,
    pub anger: f32,
    pub fear: f32,
}

/// `ai_logs` (`jp_ai_entity.h:1180-1222`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AiLogs {
    pub unknown_0: [u8; 0x20],
    pub logs: Vec<AiCharacterLog>,
}

impl AiLogs {
    pub fn get_log_index(&self, act: ActorId) -> Option<usize> {
        self.logs.iter().position(|l| l.character == Some(act))
    }

    /// Handles `ENTITY_EVENT_SPAWN_POLICE` (`jp_ai_actor_history.cpp:300-302`).
    pub fn record_spawn_police_event(&mut self, act: ActorId, game_time: u32) {
        if let Some(idx) = self.get_log_index(act) {
            self.logs[idx].event_time = game_time;
            self.logs[idx].relation = LOGREL_ENEMY;
        } else {
            let log = AiCharacterLog {
                character: Some(act),
                relation: LOGREL_ENEMY,
                event_time: game_time,
                ..AiCharacterLog::default()
            };
            self.logs.push(log);
        }
    }
}

/// `ai_character` (`jp_ai_entity.h:1226-1249`), 9 dwords serialized.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AiCharacter {
    pub unknown_0: i32,
    pub intelligence_bonus: f32,
    pub morale_bonus: f32,
    pub unknown_c: i32,
    pub aggresivity_bonus: f32,
    pub sight_bonus: f32,
    pub hearing_bonus: f32,
    pub unknown_1c: i32,
    pub unknown_20: i32,
}

/// `ai_fight_mode` (`jp_ai_entity.h:1261-1274`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AiFightMode {
    pub weight: [f32; 5],
    pub score: f32,
    pub hit_stat: f32,
    pub priority: f32,
    pub last_time: u32,
    pub preffer: f32,
    pub preffer_time: u32,
    pub finish_requested: bool,
    pub corner_info: Option<AiCornerHideInfo>,
}

/// `ai_fight_modes` (`jp_ai_entity.h:1278-1311`).
#[derive(Debug, Clone, PartialEq)]
pub struct AiFightModes {
    pub modes: [AiFightMode; FIGHTMODES],
    pub mode: usize,
    pub prev_mode: usize,
    pub cycle: usize,
    pub next_time: u32,
    pub enemy: Option<ActorId>,
}

impl Default for AiFightModes {
    fn default() -> Self {
        Self {
            modes: [AiFightMode::default(); FIGHTMODES],
            mode: FIGHTMODE_NONE,
            prev_mode: FIGHTMODE_NONE,
            cycle: FIGHTMODE_NONE,
            next_time: 0,
            enemy: None,
        }
    }
}

impl AiFightModes {
    pub fn invalidate(&mut self) {
        for m in &mut self.modes {
            m.hit_stat = 0.0;
            m.priority = 0.0;
            m.score = 0.0;
        }
        self.enemy = None;
        self.prev_mode = FIGHTMODE_NONE;
        self.cycle = FIGHTMODE_NONE;
        self.mode = FIGHTMODE_NONE;
        self.next_time = 0;
    }

    pub fn preffer_mode(&mut self, mode: usize, amount: f32, game_time: u32) {
        if mode < FIGHTMODES {
            self.modes[mode].preffer_time = game_time;
            self.modes[mode].preffer = amount;
            self.next_time = 0;
        }
    }

    /// `ai_fight_modes::SetEnemy` (`jp_ai_entity.cpp:16139-16147`).
    pub fn set_enemy(&mut self, act: Option<ActorId>, game_time: u32) {
        if act != self.enemy {
            self.invalidate();
            self.enemy = act;
            self.preffer_mode(FIGHTMODE_CORNER, 5.0, game_time);
            self.preffer_mode(FIGHTMODE_CROUCH, 1.5, game_time);
        }
    }
}

// ---------------------------------------------------------------------------
// Action Parameters & Action Manager (`ai_action`, `ai_action_manager`)
// ---------------------------------------------------------------------------

/// Tagged parameter payload for all `ai_action` variants.
#[derive(Debug, Clone, PartialEq)]
pub enum AiActionParams {
    Move {
        pos: Vec3,
        mode: u32,
        way_mode: u32,
        flags: u32,
        dist: f32,
    },
    Follow {
        target: Option<ActorId>,
        dist: f32,
        flags: u32,
        way_mode: u32,
    },
    PoseTo {
        actor: Option<ActorId>,
    },
    TurnTo {
        target: Option<ActorId>,
    },
    Fire {
        dist: f32,
        flags: u32,
        target: Option<ActorId>,
    },
    OpenDoor {
        door: Option<ActorId>,
    },
    FollowLink {
        human: Option<ActorId>,
        rail: Option<ActorId>,
        way_mode: u32,
        flags: u32,
        dist_sq: f32,
    },
    BlockedWay {
        until: u32,
        unknown_4: i32,
    },
    RunawayDist {
        actor: Option<ActorId>,
        dist: f32,
        way_mode: u32,
        last_shock: u32,
        look_wait: u32,
        unknown_14: i32,
        timer: u32,
    },
    SideLook {
        pos: Vec3,
        unknown_c: f32,
        duration: u32,
        state: u32,
    },
    BackLook {
        pos: Vec3,
        dir: Vec3,
        state: u32,
        duration: u32,
    },
    UnLink {
        unknown_0: u32,
    },
    RunCloserTo {
        pos: Vec3,
        actor: Option<ActorId>,
        dist_sq: f32,
        end_dist_sq: f32,
        way_mode: u32,
        flags: u32,
    },
    LookAround {
        wait_max: i32,
        unknown_4: i32,
        unknown_8: i32,
    },
    Freeze {
        stage: u32,
    },
    CloseDoor {
        door: Option<ActorId>,
    },
    StepAway {
        pos: Vec3,
        state: u32,
        actor: Option<ActorId>,
    },
    Strafe {
        pos: Vec3,
        radius_sq: f32,
        flags: u32,
        time: u32,
        duration: u32,
    },
    Jump {
        flags: u32,
    },
    CornerTakePos {
        info: AiCornerHideInfo,
        target_pos: Vec3,
        time: u32,
        state: u32,
        target: Option<ActorId>,
    },
    CornerLook {
        flags: u32,
        state: u32,
        view: i32,
        target: Option<ActorId>,
    },
    CornerCoverFire {
        flags: u32,
        state: u32,
        view: i32,
        target: Option<ActorId>,
    },
    CornerFire {
        flags: u32,
        state: u32,
        view: i32,
        target: Option<ActorId>,
    },
    CornerFight {
        info: AiCornerHideInfo,
        state: u32,
        last_job_state: u32,
        flags: u32,
        job_time: u32,
        log_time: u32,
        state_time: u32,
        view: i32,
        target: Option<ActorId>,
        log_index: Option<usize>,
    },
    CrouchFight {
        pos: Vec3,
        last_pos: Vec3,
        range_sq: f32,
        hit_stat: f32,
        hit_stat_change: f32,
        hit_stat_time: u32,
        move_time: u32,
        last_pos_time: u32,
        flags: u32,
        last_move: u32,
        target: Option<ActorId>,
        aim_frame: Option<FrameId>,
    },
    NormalFight {
        pos: Vec3,
        last_pos: Vec3,
        last_dir: Vec3,
        path_range: f32,
        path_time: u32,
        last_pos_time: u32,
        sense_time: u32,
        turn_time: u32,
        state: i32,
        way_mode: i32,
        path_mode: i32,
        unknown_44: i32,
        unknown_48: i32,
        target: Option<ActorId>,
        aim_frame: Option<FrameId>,
    },
    BarricadeFight {
        pos: Vec3,
        unknown_c: f32,
        radius: f32,
        state: i32,
        target: Option<ActorId>,
    },
    FollowInRail {
        pos: Vec3,
        state: i32,
        human: Option<ActorId>,
    },
    PoliceAction {
        target_pos: Vec3,
        last_pos: Vec3,
        last_dir: Vec3,
        path_range: f32,
        path_time: u32,
        last_pos_time: u32,
        state_time: u32,
        state: i32,
        way_mode: u32,
        look_timer: u32,
        look_delay: u32,
        mode: i32,
        call_time: u32,
        chase_timer: u32,
        warn_time: u32,
        warn_count: u32,
        target: Option<ActorId>,
    },
    Search {
        pos: Vec3,
        pos2: Vec3,
        max_center_dist_sq: f32,
        look_until: u32,
        state: i32,
        way_mode: u32,
        look_timer: u32,
        back_look_timer: u32,
    },
    KickDriver {
        pos: Vec3,
        max_dist_sq: f32,
        door_dist_sq: f32,
        way_mode: u32,
        state: i32,
        car: Option<ActorId>,
        human: Option<ActorId>,
    },
    CarJump {
        flags: u32,
        check_time: u32,
    },
    StrafeHim {
        flags: u32,
        time: u32,
        human: Option<ActorId>,
    },
    StrafeBeware {
        area: AiFireArea,
        flags: u32,
        time: u32,
    },
    Empty,
}

/// `ai_action` (`jp_ai_entity.h:784-798`).
#[derive(Debug, Clone, PartialEq)]
pub struct AiAction {
    pub action_type: u32,
    pub uid: u32,
    pub job_uid: u32,
    pub parent_id: u32,
    pub time: u32,
    pub params_size: u32,
    pub flags: i32,
    pub result: i32,
    pub params: AiActionParams,
}

/// `ai_action_manager` (`jp_ai_entity.h:803-894`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AiActionManager {
    pub jobs: Vec<AiAction>,
    pub idles: Vec<AiAction>,
    pub modifiers: Vec<AiAction>,
    pub uid: u32,
}

impl AiActionManager {
    pub fn gen_uid(&mut self) -> u32 {
        self.uid = self.uid.wrapping_add(1);
        self.uid
    }

    pub fn clear(&mut self, reset_uid: bool) {
        self.jobs.clear();
        self.idles.clear();
        self.modifiers.clear();
        if reset_uid {
            self.uid = 0;
        }
    }

    pub fn add_job(&mut self, action: AiAction) {
        self.jobs.push(action);
    }

    pub fn new_job(&mut self, action: AiAction) {
        self.clear(false);
        self.jobs.push(action);
    }

    pub fn add_modifier(&mut self, action: AiAction) {
        self.modifiers.push(action);
    }

    pub fn get_job(&self) -> Option<&AiAction> {
        self.jobs.last()
    }

    /// Last job with `parent_id == 0` (`ai_action_manager::GetBaseJob`).
    pub fn get_base_job(&self) -> Option<&AiAction> {
        self.jobs.iter().rev().find(|j| j.parent_id == 0)
    }

    /// Last job matching `action_type` (`ai_action_manager::GetJob(uint)`).
    pub fn get_job_by_type(&self, action_type: u32) -> Option<&AiAction> {
        self.jobs
            .iter()
            .rev()
            .find(|j| j.action_type == action_type)
    }

    /// Searches jobs (and modifiers + idles when `!only_jobs`) in reverse order (`hasAction`).
    pub fn has_action(&self, action_type: u32, only_jobs: bool) -> Option<&AiAction> {
        if let Some(a) = self
            .jobs
            .iter()
            .rev()
            .find(|a| a.action_type == action_type)
        {
            return Some(a);
        }
        if only_jobs {
            return None;
        }
        if let Some(a) = self
            .modifiers
            .iter()
            .rev()
            .find(|a| a.action_type == action_type)
        {
            return Some(a);
        }
        self.idles
            .iter()
            .rev()
            .find(|a| a.action_type == action_type)
    }

    fn adopt_modifiers(&mut self, uid: u32, parent: u32) {
        for m in self.modifiers.iter_mut().rev() {
            if m.job_uid != uid {
                break;
            }
            m.parent_id = parent;
        }
    }

    fn adopt_idles(&mut self, uid: u32, parent: u32) {
        for idle in self.idles.iter_mut().rev() {
            if idle.job_uid != uid {
                break;
            }
            idle.parent_id = parent;
        }
    }

    /// `ai_action_manager::DeriveJob` (`jp_ai_entity.cpp:13225-13235`).
    pub fn derive_job(&mut self, mut action: AiAction) {
        if let Some(parent_uid) = self.jobs.last().map(|j| j.uid) {
            self.adopt_modifiers(parent_uid, action.uid);
            self.adopt_idles(parent_uid, action.uid);
            action.parent_id = parent_uid;
        }
        self.jobs.push(action);
    }

    /// `ai_action_manager::NewBarricadeFight` (`jp_ai_entity.cpp:12821-12841`).
    pub fn make_barricade_fight(
        &mut self,
        enemy: ActorId,
        entity_pos: Vec3,
        value: f32,
        radius: f32,
        job_uid: u32,
        game_time: u32,
    ) -> AiAction {
        let uid = self.gen_uid();
        AiAction {
            action_type: AIACTION_BARRICADEFIGHT,
            uid,
            job_uid,
            parent_id: job_uid,
            time: game_time.wrapping_add(60000),
            params_size: PARAMS_SIZE_BARRICADEFIGHT,
            flags: 0,
            result: 0,
            params: AiActionParams::BarricadeFight {
                pos: entity_pos,
                unknown_c: value,
                radius,
                state: BARRICADEFIGHT_STATE_WAIT,
                target: Some(enemy),
            },
        }
    }

    /// `ai_action_manager::NewPoliceAction` (`jp_ai_entity.cpp:12869-12899`).
    pub fn make_police_action(
        &mut self,
        target: &SpawnPoliceTarget,
        mode: i32,
        value: f32,
        way_mode: u32,
        job_uid: u32,
        game_time: u32,
    ) -> AiAction {
        let uid = self.gen_uid();
        let look_delay = game_time.wrapping_mul(1664525).wrapping_add(1013904223) % 4000;
        AiAction {
            action_type: AIACTION_POLICEACTION,
            uid,
            job_uid,
            parent_id: job_uid,
            time: game_time,
            params_size: PARAMS_SIZE_POLICEACTION,
            flags: 0,
            result: 0,
            params: AiActionParams::PoliceAction {
                target_pos: target.world_pos,
                last_pos: Vec3::ZERO,
                last_dir: Vec3::ZERO,
                path_range: value,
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
                target: Some(target.actor_id),
            },
        }
    }

    /// `ai_action_manager::NewCarJump` (`jp_ai_entity.cpp:13002-13018`).
    pub fn make_car_jump(&mut self, flags: u32, job_uid: u32, game_time: u32) -> AiAction {
        let uid = self.gen_uid();
        AiAction {
            action_type: AIACTION_CARJUMP,
            uid,
            job_uid,
            parent_id: job_uid,
            time: game_time,
            params_size: PARAMS_SIZE_CARJUMP,
            flags: 0,
            result: 0,
            params: AiActionParams::CarJump {
                flags,
                check_time: 0,
            },
        }
    }

    /// `ai_action_manager::NewStrafeBeware` (`jp_ai_entity.cpp:13137-13154`).
    pub fn make_strafe_beware(
        &mut self,
        area: AiFireArea,
        flags: u32,
        job_uid: u32,
        game_time: u32,
    ) -> AiAction {
        let uid = self.gen_uid();
        AiAction {
            action_type: AIACTION_STRAFEBEWARE,
            uid,
            job_uid,
            parent_id: job_uid,
            time: game_time,
            params_size: PARAMS_SIZE_STRAFEBEWARE,
            flags: 0,
            result: 0,
            params: AiActionParams::StrafeBeware {
                area,
                flags,
                time: game_time.wrapping_add(800),
            },
        }
    }
}

// ---------------------------------------------------------------------------
// Input/Output Parameter & Effect Structs
// ---------------------------------------------------------------------------

/// Target descriptor for [`AiEntityCombat::spawn_police`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpawnPoliceTarget {
    pub actor_id: ActorId,
    pub world_pos: Vec3,
    pub latest_blob: Option<AiBlob>,
}

/// Side effects emitted by [`AiEntityCombat::sedni_na_prdel_a_sleduj_kino`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CutsceneBlockEffect {
    pub breathed: bool,
    pub hid_frame: bool,
    pub removed_shadow: bool,
    pub stopped_voice: bool,
}

/// Side effects emitted by [`AiEntityCombat::vzbud_se_uz_sou_titulky`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CutsceneWakeEffect {
    pub unhid_frame: bool,
    pub added_shadow: bool,
    pub reset_after_block: bool,
}

// ---------------------------------------------------------------------------
// Main `C_entity` Part B State (`AiEntityCombat`)
// ---------------------------------------------------------------------------

/// Behavioral state for `C_entity` Part B (combat, police spawn, locking,
/// fire area checks, crossfire avoidance, cutscene blocking, and savegame I/O).
#[derive(Debug, Clone, PartialEq)]
pub struct AiEntityCombat {
    // Actor / Human base fields touched by Part B methods
    pub actor_id: ActorId,
    pub world_pos: Vec3,
    pub alive: bool,
    pub in_car: bool,
    pub frame_on: bool,
    pub act_flags: u32,
    pub action_state: i32,
    pub ext_anim_on: bool,
    pub ext_anim_blocking: bool,
    pub ai_priority: f32,
    pub holding_box: bool,
    pub anim_set: i32,
    pub crouched: bool,
    pub pose_rotated: bool,
    pub blob_log_count: usize,
    pub breathing: bool,
    pub shadow: ShadowHandle,
    pub voice_on: bool,
    pub base_sight: f32,

    // C_entity subsystems
    pub vis_logs: AiVisLogs,
    pub sensors: AiSensors,
    pub logs: AiLogs,
    pub character: AiCharacter,

    // C_entity script/movement state
    pub look_pos: Vec3,
    pub walk_target: Vec3,
    pub walk_dir: Vec3,
    pub script_flags: u32,
    pub command_state: i32,
    pub script_walking: i32,
    pub walk_retry_time: u32,
    pub used_railway: Option<ActorId>,

    // Modifiers (`anger_scale`, `fear_scale`, `ohrozeni_scale`)
    pub anger_scale: AiModifier,
    pub fear_scale: AiModifier,
    pub ohrozeni_scale: AiModifier,

    // AI state machine fields
    pub ai_state: u32,
    pub ai_substate: i32,
    pub ai_state_flags: u32,
    pub faction: u32,
    pub ai_flags: u32,
    pub police_action_id: u32,
    pub ai_state_priority: f32,
    pub ai_state_param: f32,
    pub beware_time: i64,
    pub fight_modes: AiFightModes,
    pub substate_locks: Vec<AiSubstateLock>,
    pub locked_state: u32,
    pub locked_substate: i32,
    pub talkman: AiTalkman,
    pub action_manager: AiActionManager,
    pub blocked_cons: Vec<BlockedCon>,
    pub action_flags: u32,
    pub group_id: u32,
    pub head_dir: Vec3,

    // Weapon state block (0x20 bytes contiguous in native C_entity at 0x11d0..0x11f0)
    pub weapon_min_range: f32,
    pub weapon_max_range: f32,
    pub weapon_best_range: f32,
    pub weapon_rozptyl: f32,
    pub weapon_ready: f32,
    pub weapon_check: u32,
    pub weapon_state: i32,
    pub weapon_armed: bool,
    pub weapon_armed_pad: [u8; 3],

    // Crossfire working area (`C_entity::fire_area`)
    pub fire_area: AiFireArea,
}

impl Default for AiEntityCombat {
    fn default() -> Self {
        Self {
            actor_id: 0,
            world_pos: Vec3::ZERO,
            alive: true,
            in_car: false,
            frame_on: true,
            act_flags: 0,
            action_state: HUMAN_ACTION_STAND,
            ext_anim_on: false,
            ext_anim_blocking: false,
            ai_priority: 0.0,
            holding_box: false,
            anim_set: 0,
            crouched: false,
            pose_rotated: false,
            blob_log_count: 0,
            breathing: false,
            shadow: 0,
            voice_on: true,
            base_sight: 0.5,
            vis_logs: AiVisLogs::default(),
            sensors: AiSensors::default(),
            logs: AiLogs::default(),
            character: AiCharacter::default(),
            look_pos: Vec3::new(0.0, 0.0, 1.0),
            walk_target: Vec3::ZERO,
            walk_dir: Vec3::ZERO,
            script_flags: 0,
            command_state: 0,
            script_walking: 0,
            walk_retry_time: 0,
            used_railway: None,
            anger_scale: AiModifier::default(),
            fear_scale: AiModifier::default(),
            ohrozeni_scale: AiModifier::default(),
            ai_state: ENTITY_STATE_SCRIPT,
            ai_substate: ENTITY_SUB_SCRIPT,
            ai_state_flags: 0,
            faction: ENTITY_FACTION_DEFAULT,
            ai_flags: 0,
            police_action_id: 0,
            ai_state_priority: 0.0,
            ai_state_param: 0.0,
            beware_time: 0,
            fight_modes: AiFightModes::default(),
            substate_locks: Vec::new(),
            locked_state: ENTITY_STATE_NONE,
            locked_substate: 0,
            talkman: AiTalkman::default(),
            action_manager: AiActionManager::default(),
            blocked_cons: Vec::new(),
            action_flags: 0,
            group_id: 0,
            head_dir: Vec3::new(0.0, 0.0, 1.0),
            weapon_min_range: 0.0,
            weapon_max_range: 0.0,
            weapon_best_range: 0.0,
            weapon_rozptyl: 0.0,
            weapon_ready: 0.0,
            weapon_check: 0,
            weapon_state: 0,
            weapon_armed: false,
            weapon_armed_pad: [0; 3],
            fire_area: AiFireArea::default(),
        }
    }
}

impl AiEntityCombat {
    pub fn new(actor_id: ActorId) -> Self {
        Self {
            actor_id,
            ..Self::default()
        }
    }

    /// `ai_character::GetZrak` (`base_sight + sight_bonus`, clamped to `[0.0, 1.0]`).
    fn effective_sight(&self) -> f32 {
        let v = sanitize_finite(self.base_sight, 0.0)
            + sanitize_finite(self.character.sight_bonus, 0.0);
        v.clamp(0.0, 1.0)
    }

    /// Internal `ForceAI` helper (`jp_ai_entity.cpp:11624-11667`).
    fn force_ai_internal(&mut self, state: u32, substate: u32, flags: u32, param: f32) {
        if !matches!(self.ai_priority.partial_cmp(&0.75), Some(Ordering::Less)) {
            return;
        }
        if self.ai_state == ENTITY_STATE_SCRIPT && state != ENTITY_STATE_SCRIPT && self.holding_box
        {
            self.holding_box = false;
        }
        if (self.script_flags & ESCRIPTF_AZ_PO_PANICE) != 0
            && self.ai_state == ENTITY_STATE_PANIC
            && state != ENTITY_STATE_PANIC
        {
            return;
        }
        if self.ai_state != state {
            self.ai_state_flags = flags;
            self.anim_set = 0;
            self.pose_rotated = false;
        }
        self.ai_state = state;
        self.ai_substate = substate as i32;
        self.ai_state_priority = 1.0;
        self.ai_state_param = sanitize_finite(param, 0.0);
    }

    /// Internal `ResetAfterBlock` helper (`jp_ai_entity.cpp:1008-1013`).
    fn reset_after_block_internal(&mut self) {
        self.crouched = false;
        self.pose_rotated = false;
        self.blob_log_count = 0;
    }

    // -----------------------------------------------------------------------
    // 1. C_entity::SpawnPolice (0x1297e0 / VA 0x005297e0)
    // -----------------------------------------------------------------------

    /// Configures a police entity for an active police action against `target`.
    ///
    /// Mirrors `C_entity::SpawnPolice` (`jp_ai_entity.cpp:14135-14188`).
    pub fn spawn_police(
        &mut self,
        target: &SpawnPoliceTarget,
        substate: u32,
        action_mode: u32,
        radius: f32,
        action_id: u32,
        game_time: u32,
    ) {
        self.logs
            .record_spawn_police_event(target.actor_id, game_time);
        self.fight_modes.set_enemy(Some(target.actor_id), game_time);
        self.police_action_id = action_id;

        if let Some(blob) = target.latest_blob {
            let con = AiSensors::analyze_blob(blob, game_time);
            if con.level > 0.0 {
                self.sensors.new_smell_con(con);
            }
        }

        match substate {
            ENTITY_SUB_POLICE_FIGHT => {
                self.force_ai_internal(ENTITY_STATE_POLICE, ENTITY_SUB_POLICE_FIGHT, 0, 0.0);
            }
            ENTITY_SUB_POLICE_FIRE => {
                self.force_ai_internal(ENTITY_STATE_POLICE, ENTITY_SUB_POLICE_FIRE, 0, 0.0);
            }
            ENTITY_SUB_POLICE_BARRICADE => {
                let already_barricade = matches!(
                    self.action_manager.get_base_job(),
                    Some(AiAction {
                        action_type: AIACTION_BARRICADEFIGHT,
                        params: AiActionParams::BarricadeFight { target: t, .. },
                        ..
                    }) if *t == Some(target.actor_id)
                );
                if !already_barricade {
                    let clean_radius = sanitize_finite(radius, 0.0);
                    let job = self.action_manager.make_barricade_fight(
                        target.actor_id,
                        self.world_pos,
                        5.0,
                        clean_radius,
                        0,
                        game_time,
                    );
                    let job_uid = job.uid;
                    self.action_manager.new_job(job);
                    let car_jump =
                        self.action_manager
                            .make_car_jump(CARJUMPF_ASKED, job_uid, game_time);
                    self.action_manager.add_modifier(car_jump);
                }
                self.force_ai_internal(ENTITY_STATE_POLICE, ENTITY_SUB_POLICE_BARRICADE, 0, 0.0);
            }
            ENTITY_SUB_POLICE_IN_CAR => {
                self.action_manager.clear(false);
                self.force_ai_internal(ENTITY_STATE_POLICE, ENTITY_SUB_POLICE_IN_CAR, 0, 0.0);
            }
            ENTITY_SUB_POLICE_ACTION => {
                let expected_mode = action_mode as i32;
                let already_police = matches!(
                    self.action_manager.get_base_job(),
                    Some(AiAction {
                        action_type: AIACTION_POLICEACTION,
                        params: AiActionParams::PoliceAction { target: t, mode, .. },
                        ..
                    }) if *t == Some(target.actor_id) && *mode == expected_mode
                );
                if !already_police {
                    let job = self.action_manager.make_police_action(
                        target,
                        expected_mode,
                        5.0,
                        ENTITY_AI_WEBF,
                        0,
                        game_time,
                    );
                    let job_uid = job.uid;
                    self.action_manager.new_job(job);
                    let car_jump =
                        self.action_manager
                            .make_car_jump(CARJUMPF_ASKED, job_uid, game_time);
                    self.action_manager.add_modifier(car_jump);
                }
                self.force_ai_internal(ENTITY_STATE_POLICE, ENTITY_SUB_POLICE_ACTION, 0, 0.0);
            }
            _ => {}
        }
    }

    // -----------------------------------------------------------------------
    // 2. C_entity::LockSubstate (0x1299d0 / VA 0x005299d0)
    // -----------------------------------------------------------------------

    /// Locks a substate for `state`, replacing any existing lock for `state`.
    ///
    /// Mirrors `C_entity::LockSubstate` (`jp_ai_entity.cpp:14191-14207`).
    pub fn lock_substate(
        &mut self,
        state: u32,
        substate: u32,
        time: f32,
        param: u32,
        lock_state: bool,
    ) {
        if let Some(pos) = self.substate_locks.iter().position(|l| l.state == state) {
            self.substate_locks.remove(pos);
        }
        self.substate_locks.push(AiSubstateLock {
            state,
            substate,
            time: sanitize_finite(time, 0.0),
        });
        self.locked_substate = param as i32;
        if lock_state {
            self.locked_state = state;
        }
    }

    // -----------------------------------------------------------------------
    // 3. C_entity::UnlockSubstate (0x129c70 / VA 0x00529c70)
    // -----------------------------------------------------------------------

    /// Removes the substate lock matching `state`, if present.
    ///
    /// Mirrors `C_entity::UnlockSubstate` (`jp_ai_entity.cpp:14210-14218`).
    pub fn unlock_substate(&mut self, state: u32) {
        if let Some(pos) = self.substate_locks.iter().position(|l| l.state == state) {
            self.substate_locks.remove(pos);
        }
    }

    // -----------------------------------------------------------------------
    // 4. C_entity::hasLockedState (0x129d00 / VA 0x00529d00)
    // -----------------------------------------------------------------------

    /// Returns whether a state lock is currently active (`locked_state != ENTITY_STATE_NONE`).
    ///
    /// Mirrors `C_entity::hasLockedState` (`jp_ai_entity.cpp:14221-14224`).
    pub fn has_locked_state(&self) -> bool {
        self.locked_state != ENTITY_STATE_NONE
    }

    // -----------------------------------------------------------------------
    // 5. C_entity::hasLockedSubstate (0x129d10 / VA 0x00529d10)
    // -----------------------------------------------------------------------

    /// Looks up a locked substate for `state`, optionally writing `substate` and `time`.
    ///
    /// Mirrors `C_entity::hasLockedSubstate` (`jp_ai_entity.cpp:14227-14239`).
    pub fn has_locked_substate(
        &self,
        state: u32,
        substate: Option<&mut u32>,
        time: Option<&mut f32>,
    ) -> bool {
        for lock in &self.substate_locks {
            if lock.state == state {
                if let Some(out_sub) = substate {
                    *out_sub = lock.substate;
                }
                if let Some(out_time) = time {
                    *out_time = lock.time;
                }
                return true;
            }
        }
        false
    }

    // -----------------------------------------------------------------------
    // 6. C_entity::GetGroupPosition (0x129da0 / VA 0x00529da0)
    // -----------------------------------------------------------------------

    /// Reports an actor's position to a group if the entity currently sees it.
    ///
    /// Mirrors `C_entity::GetGroupPosition` (`jp_ai_entity.cpp:14242-14250`).
    pub fn get_group_position(
        &self,
        actor: ActorId,
        actor_world_pos: Vec3,
        pos_out: Option<&mut Vec3>,
    ) -> bool {
        if self.sensors.is_visible(actor, self.effective_sight()) {
            if let Some(out) = pos_out {
                *out = actor_world_pos;
            }
            return true;
        }
        false
    }

    // -----------------------------------------------------------------------
    // 7. C_entity::GetVisLogsSize (0x129e00 / VA 0x00529e00)
    // -----------------------------------------------------------------------

    /// Returns the serialized byte size of the visual logs (`4 + 8 * (32 + 16) = 388`).
    ///
    /// Mirrors `C_entity::GetVisLogsSize` (`jp_ai_entity.cpp:14254-14257`).
    pub fn get_vis_logs_size(&self) -> usize {
        4 + AIVISLOGS_ENTRIES * (ENTITY_NAME_LEN + 16)
    }

    // -----------------------------------------------------------------------
    // 8. C_entity::SaveVisLogs (0x129e10 / VA 0x00529e10)
    // -----------------------------------------------------------------------

    /// Serializes `vis_logs.tick_time` and all 8 visual log entries.
    ///
    /// Mirrors `C_entity::SaveVisLogs` (`jp_ai_entity.cpp:14262-14280`).
    pub fn save_vis_logs(&self, writer: &mut SaveWriter, resolver: &dyn ActorResolver) -> bool {
        writer.write_u32(self.vis_logs.tick_time);
        for e in &self.vis_logs.entries {
            let name = match e.actor {
                Some(id) if !resolver.is_not_saved(id) => {
                    resolver.actor_name(id).unwrap_or("<none>")
                }
                _ => "<none>",
            };
            writer.write_fixed_name(name);
            writer.write_u32(e.next_time);
            writer.write_f32(e.distance);
            writer.write_u32(e.visible_bits);
            writer.write_u32(e.bone);
        }
        true
    }

    // -----------------------------------------------------------------------
    // 9. C_entity::LoadVisLogs (0x129ee0 / VA 0x00529ee0)
    // -----------------------------------------------------------------------

    /// Deserializes visual logs atomically (does not mutate `self` on truncated input).
    ///
    /// Mirrors `C_entity::LoadVisLogs` (`jp_ai_entity.cpp:14284-14299`).
    pub fn load_vis_logs(
        &mut self,
        reader: &mut SaveReader<'_>,
        resolver: &dyn ActorResolver,
    ) -> bool {
        let mut staged = self.vis_logs.clone();
        let Some(tick_time) = reader.read_u32() else {
            return false;
        };
        staged.tick_time = tick_time;
        for entry in &mut staged.entries {
            let Some(name) = reader.read_fixed_name() else {
                return false;
            };
            let Some(next_time) = reader.read_u32() else {
                return false;
            };
            let Some(distance) = reader.read_f32() else {
                return false;
            };
            let Some(visible_bits) = reader.read_u32() else {
                return false;
            };
            let Some(bone) = reader.read_u32() else {
                return false;
            };
            entry.next_time = next_time;
            entry.distance = distance;
            entry.visible_bits = visible_bits;
            entry.bone = bone;
            entry.actor = resolver.find_actor_by_name(&name);
        }
        self.vis_logs = staged;
        true
    }

    // -----------------------------------------------------------------------
    // 10. C_entity::GetSensorsSize (0x129f80 / VA 0x00529f80)
    // -----------------------------------------------------------------------

    /// Returns the serialized byte size of the sensor tables (`8 * (0x18 + 0x20 + 0x3c) = 928`).
    ///
    /// Mirrors `C_entity::GetSensorsSize` (`jp_ai_entity.cpp:14304-14307`).
    pub fn get_sensors_size(&self) -> usize {
        AISENSORS_CONTACTS * (0x18 + 0x20 + 0x3c)
    }

    // -----------------------------------------------------------------------
    // 11. C_entity::SaveSensors (0x129f90 / VA 0x00529f90)
    // -----------------------------------------------------------------------

    /// Serializes visual, sound, and smell sensor contacts (with embedded smell blobs).
    ///
    /// Mirrors `C_entity::SaveSensors` (`jp_ai_entity.cpp:14313-14381`).
    pub fn save_sensors(&self, writer: &mut SaveWriter, resolver: &dyn ActorResolver) -> bool {
        for v in &self.sensors.visual {
            let id = match v.act {
                Some(act) if v.state != 0 && !resolver.is_not_saved(act) => {
                    resolver.actor_number(act).unwrap_or(-1)
                }
                _ => -1,
            };
            writer.write_i32(id);
            writer.write_u32(v.first_time);
            writer.write_u32(v.time);
            writer.write_i32(v.state);
            writer.write_f32(v.level);
            writer.write_f32(v.level_change);
        }
        for s in &self.sensors.sound {
            let id = match s.act {
                Some(act) if s.id != 0 && !resolver.is_not_saved(act) => {
                    resolver.actor_number(act).unwrap_or(-1)
                }
                _ => -1,
            };
            writer.write_i32(id);
            writer.write_u32(s.time);
            writer.write_u32(s.id);
            writer.write_f32(s.level);
            writer.write_f32(s.level_change);
            writer.write_vec3(s.pos);
        }
        for sm in &self.sensors.smell {
            let id = match sm.act {
                Some(act) if sm.state != 0 && !resolver.is_not_saved(act) => {
                    resolver.actor_number(act).unwrap_or(-1)
                }
                _ => -1,
            };
            writer.write_i32(id);
            writer.write_u32(sm.first_time);
            writer.write_u32(sm.time);
            writer.write_i32(sm.state);
            writer.write_f32(sm.level);
            writer.write_f32(sm.level_change);
            if let Some(blob) = sm.blob {
                writer.write_vec3(blob.pos);
                writer.write_vec3(blob.dir);
                writer.write_u32(blob.time);
                writer.write_u32(blob.flags);
                let blob_id = blob
                    .actor
                    .and_then(|a| resolver.actor_number(a))
                    .unwrap_or(-1);
                writer.write_i32(blob_id);
            } else {
                writer.write_vec3(Vec3::ZERO);
                writer.write_vec3(Vec3::ZERO);
                writer.write_i32(-1);
                writer.write_i32(-1);
                writer.write_i32(-1);
            }
        }
        true
    }

    // -----------------------------------------------------------------------
    // 12. C_entity::LoadSensors (0x12a2b0 / VA 0x0052a2b0)
    // -----------------------------------------------------------------------

    /// Deserializes visual, sound, and smell sensor contacts atomically.
    ///
    /// Mirrors `C_entity::LoadSensors` (`jp_ai_entity.cpp:14386-14440`).
    pub fn load_sensors(
        &mut self,
        reader: &mut SaveReader<'_>,
        resolver: &dyn ActorResolver,
    ) -> bool {
        let mut staged = self.sensors.clone();
        for v in &mut staged.visual {
            let Some(id) = reader.read_i32() else {
                return false;
            };
            let Some(first_time) = reader.read_u32() else {
                return false;
            };
            let Some(time) = reader.read_u32() else {
                return false;
            };
            let Some(state) = reader.read_i32() else {
                return false;
            };
            let Some(level) = reader.read_f32() else {
                return false;
            };
            let Some(level_change) = reader.read_f32() else {
                return false;
            };
            v.first_time = first_time;
            v.time = time;
            v.state = state;
            v.level = level;
            v.level_change = level_change;
            v.act = resolver.actor_from_guid(id);
            if v.act.is_none() {
                v.state = 0;
            }
        }
        for s in &mut staged.sound {
            let Some(id) = reader.read_i32() else {
                return false;
            };
            let Some(time) = reader.read_u32() else {
                return false;
            };
            let Some(sound_id) = reader.read_u32() else {
                return false;
            };
            let Some(level) = reader.read_f32() else {
                return false;
            };
            let Some(level_change) = reader.read_f32() else {
                return false;
            };
            let Some(pos) = reader.read_vec3() else {
                return false;
            };
            s.time = time;
            s.id = sound_id;
            s.level = level;
            s.level_change = level_change;
            s.pos = pos;
            s.act = resolver.actor_from_guid(id);
            if s.act.is_none() {
                s.id = 0;
            }
        }
        for sm in &mut staged.smell {
            let Some(id) = reader.read_i32() else {
                return false;
            };
            let Some(first_time) = reader.read_u32() else {
                return false;
            };
            let Some(time) = reader.read_u32() else {
                return false;
            };
            let Some(state) = reader.read_i32() else {
                return false;
            };
            let Some(level) = reader.read_f32() else {
                return false;
            };
            let Some(level_change) = reader.read_f32() else {
                return false;
            };
            sm.first_time = first_time;
            sm.time = time;
            sm.state = state;
            sm.level = level;
            sm.level_change = level_change;
            sm.act = resolver.actor_from_guid(id);
            if sm.act.is_none() {
                sm.state = 0;
            }

            let Some(blob_pos) = reader.read_vec3() else {
                return false;
            };
            let Some(blob_dir) = reader.read_vec3() else {
                return false;
            };
            let Some(blob_time) = reader.read_u32() else {
                return false;
            };
            let Some(blob_flags) = reader.read_u32() else {
                return false;
            };
            let Some(blob_actor_id) = reader.read_i32() else {
                return false;
            };
            let blob_actor = resolver.actor_from_guid(blob_actor_id);
            if blob_actor.is_none() || blob_time == u32::MAX || sm.act.is_none() {
                sm.blob = None;
                sm.state = 0;
            } else {
                sm.blob = Some(AiBlob {
                    pos: blob_pos,
                    dir: blob_dir,
                    time: blob_time,
                    flags: blob_flags,
                    actor: blob_actor,
                });
            }
        }
        self.sensors = staged;
        true
    }

    // -----------------------------------------------------------------------
    // 13. C_entity::GetLogsSize (0x12a540 / VA 0x0052a540)
    // -----------------------------------------------------------------------

    /// Returns the serialized byte size of character logs (`0x24 + saved_logs * 0x70`).
    ///
    /// Mirrors `C_entity::GetLogsSize` (`jp_ai_entity.cpp:14445-14454`).
    pub fn get_logs_size(&self, resolver: &dyn ActorResolver) -> usize {
        let mut size = 0usize;
        for log in &self.logs.logs {
            let is_saved = log
                .character
                .map(|id| !resolver.is_not_saved(id))
                .unwrap_or(false);
            if is_saved {
                size = size.saturating_add(ENTITY_NAME_LEN + 0x50);
            }
        }
        size.saturating_add(0x24)
    }

    // -----------------------------------------------------------------------
    // 14. C_entity::SaveLogs (0x12a5a0 / VA 0x0052a5a0)
    // -----------------------------------------------------------------------

    /// Serializes all saveable character logs plus the 32-byte trailing block.
    ///
    /// Mirrors `C_entity::SaveLogs` (`jp_ai_entity.cpp:14459-14502`).
    pub fn save_logs(&self, writer: &mut SaveWriter, resolver: &dyn ActorResolver) -> bool {
        let saved_count = self
            .logs
            .logs
            .iter()
            .filter(|log| {
                log.character
                    .map(|id| !resolver.is_not_saved(id))
                    .unwrap_or(false)
            })
            .count();
        writer.write_u32(u32::try_from(saved_count).unwrap_or(u32::MAX));
        for log in &self.logs.logs {
            let Some(actor_id) = log.character else {
                continue;
            };
            if resolver.is_not_saved(actor_id) {
                continue;
            }
            let name = resolver.actor_name(actor_id).unwrap_or("<none>");
            writer.write_fixed_name(name);
            writer.write_u32(log.encounters);
            writer.write_u32(log.relation);
            writer.write_f32(log.damage_dealt);
            writer.write_f32(log.damage_taken);
            writer.write_f32(log.provocation);
            writer.write_u32(log.contact_time);
            writer.write_u32(log.contact_end);
            writer.write_u32(log.event_time);
            writer.write_u32(log.seen_time);
            writer.write_u32(log.heard_time);
            writer.write_u32(log.smelled_time);
            writer.write_u32(log.armed_time);
            writer.write_u32(log.shot_time);
            writer.write_u32(log.tick_time);
            writer.write_f32(log.damage_rate);
            writer.write_f32(log.damage_rate_avg);
            writer.write_f32(log.hostility);
            writer.write_f32(log.ohrozeni);
            writer.write_f32(log.anger);
            writer.write_f32(log.fear);
        }
        writer.write_bytes(&self.logs.unknown_0);
        true
    }

    // -----------------------------------------------------------------------
    // 15. C_entity::LoadLogs (0x12a880 / VA 0x0052a880)
    // -----------------------------------------------------------------------

    /// Deserializes character logs atomically with allocation cap.
    ///
    /// Mirrors `C_entity::LoadLogs` (`jp_ai_entity.cpp:14507-14543`).
    pub fn load_logs(&mut self, reader: &mut SaveReader<'_>, resolver: &dyn ActorResolver) -> bool {
        let Some(n) = reader.read_u32() else {
            return false;
        };
        let count = n as usize;
        if count > MAX_DESERIALIZED_LOGS
            || reader.remaining() < count.saturating_mul(112).saturating_add(0x20)
        {
            return false;
        }
        let mut staged_logs = Vec::with_capacity(count);
        for _ in 0..count {
            let Some(name) = reader.read_fixed_name() else {
                return false;
            };
            let Some(encounters) = reader.read_u32() else {
                return false;
            };
            let Some(relation) = reader.read_u32() else {
                return false;
            };
            let Some(damage_dealt) = reader.read_f32() else {
                return false;
            };
            let Some(damage_taken) = reader.read_f32() else {
                return false;
            };
            let Some(provocation) = reader.read_f32() else {
                return false;
            };
            let Some(contact_time) = reader.read_u32() else {
                return false;
            };
            let Some(contact_end) = reader.read_u32() else {
                return false;
            };
            let Some(event_time) = reader.read_u32() else {
                return false;
            };
            let Some(seen_time) = reader.read_u32() else {
                return false;
            };
            let Some(heard_time) = reader.read_u32() else {
                return false;
            };
            let Some(smelled_time) = reader.read_u32() else {
                return false;
            };
            let Some(armed_time) = reader.read_u32() else {
                return false;
            };
            let Some(shot_time) = reader.read_u32() else {
                return false;
            };
            let Some(tick_time) = reader.read_u32() else {
                return false;
            };
            let Some(damage_rate) = reader.read_f32() else {
                return false;
            };
            let Some(damage_rate_avg) = reader.read_f32() else {
                return false;
            };
            let Some(hostility) = reader.read_f32() else {
                return false;
            };
            let Some(ohrozeni) = reader.read_f32() else {
                return false;
            };
            let Some(anger) = reader.read_f32() else {
                return false;
            };
            let Some(fear) = reader.read_f32() else {
                return false;
            };
            staged_logs.push(AiCharacterLog {
                character: resolver.find_actor_by_name(&name),
                encounters,
                relation,
                damage_dealt,
                damage_taken,
                provocation,
                contact_time,
                contact_end,
                event_time,
                seen_time,
                heard_time,
                smelled_time,
                armed_time,
                shot_time,
                tick_time,
                damage_rate,
                damage_rate_avg,
                hostility,
                ohrozeni,
                anger,
                fear,
            });
        }
        let Some(trailing) = reader.read_bytes(0x20) else {
            return false;
        };
        let mut unknown_0 = [0u8; 0x20];
        unknown_0.copy_from_slice(trailing);
        self.logs.logs = staged_logs;
        self.logs.unknown_0 = unknown_0;
        true
    }

    // -----------------------------------------------------------------------
    // 16. C_entity::GetCharacterSize (0x12aab0 / VA 0x0052aab0)
    // -----------------------------------------------------------------------

    /// Returns the serialized byte size of `ai_character` (`9 * 4 = 36`).
    ///
    /// Mirrors `C_entity::GetCharacterSize` (`jp_ai_entity.cpp:14547-14550`).
    pub fn get_character_size(&self) -> usize {
        9 * 4
    }

    // -----------------------------------------------------------------------
    // 17. C_entity::SaveCharacter (0x12aac0 / VA 0x0052aac0)
    // -----------------------------------------------------------------------

    /// Serializes the 9 `ai_character` fields.
    ///
    /// Mirrors `C_entity::SaveCharacter` (`jp_ai_entity.cpp:14554-14566`).
    pub fn save_character(&self, writer: &mut SaveWriter) -> bool {
        writer.write_i32(self.character.unknown_0);
        writer.write_f32(self.character.intelligence_bonus);
        writer.write_f32(self.character.morale_bonus);
        writer.write_i32(self.character.unknown_c);
        writer.write_f32(self.character.aggresivity_bonus);
        writer.write_f32(self.character.sight_bonus);
        writer.write_f32(self.character.hearing_bonus);
        writer.write_i32(self.character.unknown_1c);
        writer.write_i32(self.character.unknown_20);
        true
    }

    // -----------------------------------------------------------------------
    // 18. C_entity::LoadCharacter (0x12ab80 / VA 0x0052ab80)
    // -----------------------------------------------------------------------

    /// Deserializes the 9 `ai_character` fields atomically.
    ///
    /// Mirrors `C_entity::LoadCharacter` (`jp_ai_entity.cpp:14570-14582`).
    pub fn load_character(&mut self, reader: &mut SaveReader<'_>) -> bool {
        let Some(unknown_0) = reader.read_i32() else {
            return false;
        };
        let Some(intelligence_bonus) = reader.read_f32() else {
            return false;
        };
        let Some(morale_bonus) = reader.read_f32() else {
            return false;
        };
        let Some(unknown_c) = reader.read_i32() else {
            return false;
        };
        let Some(aggresivity_bonus) = reader.read_f32() else {
            return false;
        };
        let Some(sight_bonus) = reader.read_f32() else {
            return false;
        };
        let Some(hearing_bonus) = reader.read_f32() else {
            return false;
        };
        let Some(unknown_1c) = reader.read_i32() else {
            return false;
        };
        let Some(unknown_20) = reader.read_i32() else {
            return false;
        };
        self.character = AiCharacter {
            unknown_0,
            intelligence_bonus,
            morale_bonus,
            unknown_c,
            aggresivity_bonus,
            sight_bonus,
            hearing_bonus,
            unknown_1c,
            unknown_20,
        };
        true
    }

    // -----------------------------------------------------------------------
    // 19. C_entity::GetStateSize (0x12ac40 / VA 0x0052ac40)
    // -----------------------------------------------------------------------

    /// Returns the serialized byte size of entity state (`0x168 + blocked_cons * 16 + locks * 12`).
    ///
    /// Mirrors `C_entity::GetStateSize` (`jp_ai_entity.cpp:14586-14591`).
    pub fn get_state_size(&self) -> usize {
        STATE_FIXED_WIRE_SIZE
            .saturating_add(
                self.blocked_cons
                    .len()
                    .saturating_mul(BLOCKED_CON_WIRE_SIZE),
            )
            .saturating_add(
                self.substate_locks
                    .len()
                    .saturating_mul(SUBSTATE_LOCK_WIRE_SIZE),
            )
    }

    // -----------------------------------------------------------------------
    // 20. C_entity::SaveState (0x12aca0 / VA 0x0052aca0)
    // -----------------------------------------------------------------------

    /// Serializes entity AI state, weapon block, modifiers, talk slots, blocked ways, and locks.
    ///
    /// Mirrors `C_entity::SaveState` (`jp_ai_entity.cpp:14596-14637`).
    pub fn save_state(&self, writer: &mut SaveWriter, resolver: &dyn ActorResolver) -> bool {
        let railway_name = self
            .used_railway
            .and_then(|id| resolver.actor_name(id))
            .unwrap_or("<none>");

        writer.write_vec3(self.look_pos);
        writer.write_vec3(self.walk_target);
        writer.write_vec3(self.walk_dir);
        writer.write_u32(self.script_flags);
        writer.write_i32(self.command_state);
        writer.write_i32(self.script_walking);
        writer.write_u32(self.walk_retry_time);
        writer.write_fixed_name(railway_name);
        writer.write_u32(self.ai_state);
        writer.write_i32(self.ai_substate);
        writer.write_u32(self.ai_state_flags);
        writer.write_u32(self.faction);
        writer.write_u32(self.ai_flags);
        writer.write_f32(self.ai_state_priority);
        writer.write_f32(self.ai_state_param);
        writer.write_u32(self.action_flags);
        writer.write_u32(self.group_id);

        // 0x20-byte contiguous weapon block (`weapon_min_range..weapon_armed`)
        writer.write_f32(self.weapon_min_range);
        writer.write_f32(self.weapon_max_range);
        writer.write_f32(self.weapon_best_range);
        writer.write_f32(self.weapon_rozptyl);
        writer.write_f32(self.weapon_ready);
        writer.write_u32(self.weapon_check);
        writer.write_i32(self.weapon_state);
        writer.write_bytes(&[
            u8::from(self.weapon_armed),
            self.weapon_armed_pad[0],
            self.weapon_armed_pad[1],
            self.weapon_armed_pad[2],
        ]);

        writer.write_vec3(self.head_dir);

        writer.write_u32(u32::try_from(self.blocked_cons.len()).unwrap_or(u32::MAX));
        for con in &self.blocked_cons {
            writer.write_u32(con.node);
            writer.write_u32(con.blocked_node);
            writer.write_u32(con.conn);
            writer.write_u32(con.time);
        }

        for m in [&self.anger_scale, &self.fear_scale, &self.ohrozeni_scale] {
            writer.write_f32(m.value);
            writer.write_f32(m.rate);
            writer.write_u32(m.time);
        }

        for slot in &self.talkman.slots {
            writer.write_u32(slot.flags);
            writer.write_u32(slot.slot_type);
            writer.write_u32(slot.last_sound);
            writer.write_i32(slot.delay);
            writer.write_u32(slot.delay_range);
            writer.write_u32(slot.last_time);
            writer.write_u32(slot.next_time);
            writer.write_u32(slot.probability);
            writer.write_i32(slot.priority);
        }

        writer.write_u32(self.locked_state);
        writer.write_i32(self.locked_substate);
        writer.write_u32(u32::try_from(self.substate_locks.len()).unwrap_or(u32::MAX));
        for lock in &self.substate_locks {
            writer.write_u32(lock.state);
            writer.write_u32(lock.substate);
            writer.write_f32(lock.time);
        }
        true
    }

    // -----------------------------------------------------------------------
    // 21. C_entity::LoadState (0x12af90 / VA 0x0052af90)
    // -----------------------------------------------------------------------

    /// Deserializes entity state atomically with capped allocations and blocked-con deduplication.
    ///
    /// Mirrors `C_entity::LoadState` (`jp_ai_entity.cpp:14641-14688`).
    pub fn load_state(
        &mut self,
        reader: &mut SaveReader<'_>,
        resolver: &dyn ActorResolver,
    ) -> bool {
        let Some(look_pos) = reader.read_vec3() else {
            return false;
        };
        let Some(walk_target) = reader.read_vec3() else {
            return false;
        };
        let Some(walk_dir) = reader.read_vec3() else {
            return false;
        };
        let Some(script_flags) = reader.read_u32() else {
            return false;
        };
        let Some(command_state) = reader.read_i32() else {
            return false;
        };
        let Some(script_walking) = reader.read_i32() else {
            return false;
        };
        let Some(walk_retry_time) = reader.read_u32() else {
            return false;
        };
        let Some(railway_name) = reader.read_fixed_name() else {
            return false;
        };
        let Some(ai_state) = reader.read_u32() else {
            return false;
        };
        let Some(ai_substate) = reader.read_i32() else {
            return false;
        };
        let Some(ai_state_flags) = reader.read_u32() else {
            return false;
        };
        let Some(faction) = reader.read_u32() else {
            return false;
        };
        let Some(ai_flags) = reader.read_u32() else {
            return false;
        };
        let Some(ai_state_priority) = reader.read_f32() else {
            return false;
        };
        let Some(ai_state_param) = reader.read_f32() else {
            return false;
        };
        let Some(action_flags) = reader.read_u32() else {
            return false;
        };
        let Some(group_id) = reader.read_u32() else {
            return false;
        };

        let Some(weapon_min_range) = reader.read_f32() else {
            return false;
        };
        let Some(weapon_max_range) = reader.read_f32() else {
            return false;
        };
        let Some(weapon_best_range) = reader.read_f32() else {
            return false;
        };
        let Some(weapon_rozptyl) = reader.read_f32() else {
            return false;
        };
        let Some(weapon_ready) = reader.read_f32() else {
            return false;
        };
        let Some(weapon_check) = reader.read_u32() else {
            return false;
        };
        let Some(weapon_state) = reader.read_i32() else {
            return false;
        };
        let Some(armed_bytes) = reader.read_bytes(4) else {
            return false;
        };
        let weapon_armed = armed_bytes[0] != 0;
        let weapon_armed_pad = [armed_bytes[1], armed_bytes[2], armed_bytes[3]];

        let Some(head_dir) = reader.read_vec3() else {
            return false;
        };

        let Some(blocked_count_u32) = reader.read_u32() else {
            return false;
        };
        let blocked_count = blocked_count_u32 as usize;
        if blocked_count > MAX_DESERIALIZED_BLOCKED_CONS
            || reader.remaining() < blocked_count.saturating_mul(BLOCKED_CON_WIRE_SIZE)
        {
            return false;
        }
        let mut raw_blocked = Vec::with_capacity(blocked_count);
        for _ in 0..blocked_count {
            let Some(node) = reader.read_u32() else {
                return false;
            };
            let Some(blocked_node) = reader.read_u32() else {
                return false;
            };
            let Some(conn) = reader.read_u32() else {
                return false;
            };
            let Some(time) = reader.read_u32() else {
                return false;
            };
            raw_blocked.push(BlockedCon {
                node,
                blocked_node,
                conn,
                time,
            });
        }

        let mut mods = [AiModifier::default(); 3];
        for m in &mut mods {
            let Some(value) = reader.read_f32() else {
                return false;
            };
            let Some(rate) = reader.read_f32() else {
                return false;
            };
            let Some(time) = reader.read_u32() else {
                return false;
            };
            *m = AiModifier { value, rate, time };
        }

        let mut slots = [AiTalkSlot::default(); AITALK_SLOTS];
        for slot in &mut slots {
            let Some(flags) = reader.read_u32() else {
                return false;
            };
            let Some(slot_type) = reader.read_u32() else {
                return false;
            };
            let Some(last_sound) = reader.read_u32() else {
                return false;
            };
            let Some(delay) = reader.read_i32() else {
                return false;
            };
            let Some(delay_range) = reader.read_u32() else {
                return false;
            };
            let Some(last_time) = reader.read_u32() else {
                return false;
            };
            let Some(next_time) = reader.read_u32() else {
                return false;
            };
            let Some(probability) = reader.read_u32() else {
                return false;
            };
            let Some(priority) = reader.read_i32() else {
                return false;
            };
            *slot = AiTalkSlot {
                flags,
                slot_type,
                last_sound,
                delay,
                delay_range,
                last_time,
                next_time,
                probability,
                priority,
            };
        }

        let Some(locked_state) = reader.read_u32() else {
            return false;
        };
        let Some(locked_substate) = reader.read_i32() else {
            return false;
        };
        let Some(lock_count_u32) = reader.read_u32() else {
            return false;
        };
        let lock_count = lock_count_u32 as usize;
        if lock_count > MAX_DESERIALIZED_SUBSTATE_LOCKS
            || reader.remaining() < lock_count.saturating_mul(SUBSTATE_LOCK_WIRE_SIZE)
        {
            return false;
        }
        let mut staged_locks = Vec::with_capacity(lock_count);
        for _ in 0..lock_count {
            let Some(state) = reader.read_u32() else {
                return false;
            };
            let Some(substate) = reader.read_u32() else {
                return false;
            };
            let Some(time) = reader.read_f32() else {
                return false;
            };
            staged_locks.push(AiSubstateLock {
                state,
                substate,
                time,
            });
        }

        let used_railway = resolver.find_actor_by_name(&railway_name);

        // Commit atomically after all reads succeed
        self.look_pos = look_pos;
        self.walk_target = walk_target;
        self.walk_dir = walk_dir;
        self.script_flags = script_flags;
        self.command_state = command_state;
        self.script_walking = script_walking;
        self.walk_retry_time = walk_retry_time;
        self.used_railway = used_railway;
        self.ai_state = ai_state;
        self.ai_substate = ai_substate;
        self.ai_state_flags = ai_state_flags;
        self.faction = faction;
        self.ai_flags = ai_flags;
        self.ai_state_priority = ai_state_priority;
        self.ai_state_param = ai_state_param;
        self.action_flags = action_flags;
        self.group_id = group_id;
        self.weapon_min_range = weapon_min_range;
        self.weapon_max_range = weapon_max_range;
        self.weapon_best_range = weapon_best_range;
        self.weapon_rozptyl = weapon_rozptyl;
        self.weapon_ready = weapon_ready;
        self.weapon_check = weapon_check;
        self.weapon_state = weapon_state;
        self.weapon_armed = weapon_armed;
        self.weapon_armed_pad = weapon_armed_pad;
        self.head_dir = head_dir;

        self.blocked_cons.clear();
        for con in raw_blocked {
            self.add_blocked_con(con);
        }

        self.anger_scale = mods[0];
        self.fear_scale = mods[1];
        self.ohrozeni_scale = mods[2];
        self.talkman.slots = slots;
        self.locked_state = locked_state;
        self.locked_substate = locked_substate;
        self.substate_locks = staged_locks;
        true
    }

    // -----------------------------------------------------------------------
    // 22. C_entity::GetActionSize (0x12b4a0 / VA 0x0052b4a0)
    // -----------------------------------------------------------------------

    /// Returns the serialized parameter payload size for an `AIACTION_*` type.
    ///
    /// Mirrors `C_entity::GetActionSize` (`jp_ai_entity.cpp:14711-14814`).
    pub fn get_action_size(action_type: u32) -> usize {
        match action_type {
            AIACTION_MOVE => 0x1c,
            AIACTION_FOLLOW => 0x2c,
            AIACTION_POSETO => 0x20,
            AIACTION_TURNTO => 0x20,
            AIACTION_FIRE => 0x28,
            AIACTION_OPENDOOR => 0x20,
            AIACTION_FOLLOWLINK => 0x4c,
            AIACTION_BLOCKEDWAY => 8,
            AIACTION_RUNAWAYDIST => 0x38,
            AIACTION_SIDELOOK => 0x18,
            AIACTION_BACKLOOK => 0x20,
            AIACTION_UNLINK => 4,
            AIACTION_RUNCLOSERTO => 0x3c,
            AIACTION_LOOKAROUND => 0xc,
            AIACTION_FREEZE => 4,
            AIACTION_CLOSEDOOR => 0x20,
            AIACTION_STEPAWAY => 0x14,
            AIACTION_STRAFE => 0x1c,
            AIACTION_JUMP => 4,
            AIACTION_CORNERTAKEPOS => 0x40,
            AIACTION_CORNERLOOK => 0x10,
            AIACTION_CORNERCOVERFIRE => 0x10,
            AIACTION_CORNERFIRE => 0x10,
            AIACTION_CORNERFIGHT => 0x48,
            AIACTION_CROUCHFIGHT => 0x40,
            AIACTION_NORMALFIGHT => 0x50,
            AIACTION_BARRICADEFIGHT => 0x1c,
            AIACTION_FOLLOWINRAIL => 0x14,
            AIACTION_SEARCH => 0x30,
            AIACTION_KICKDRIVER => 0x24,
            AIACTION_STRAFEHIM => 0xc,
            AIACTION_STRAFEBEWARE => 0x30,
            _ => 0,
        }
    }

    // -----------------------------------------------------------------------
    // 23. C_entity::GetActionManSize (0x12b600 / VA 0x0052b600)
    // -----------------------------------------------------------------------

    /// Returns the PC savegame reservation size for the action manager.
    ///
    /// Note: Preserves the native PC `+ 4` trailing count quirk (`jp_ai_entity.cpp:14819-14832`).
    pub fn get_action_man_size(&self) -> usize {
        let mut size = 4usize;
        for j in &self.action_manager.jobs {
            size = size.saturating_add(Self::get_action_size(j.action_type) + 0x20);
        }
        size = size.saturating_add(4);
        for m in &self.action_manager.modifiers {
            size = size.saturating_add(Self::get_action_size(m.action_type) + 0x20);
        }
        size = size.saturating_add(4);
        for i in &self.action_manager.idles {
            size = size.saturating_add(Self::get_action_size(i.action_type) + 0x20);
        }
        size.saturating_add(4)
    }

    // -----------------------------------------------------------------------
    // 24. C_entity::SaveActionMan (0x12b6c0 / VA 0x0052b6c0)
    // -----------------------------------------------------------------------

    /// Serializes jobs, modifiers, and idles in exact PC savegame wire order.
    ///
    /// Mirrors `C_entity::SaveActionMan` (`jp_ai_entity.cpp:14838-15250`).
    pub fn save_action_man(&self, writer: &mut SaveWriter, resolver: &dyn ActorResolver) -> bool {
        let lists = [
            &self.action_manager.jobs,
            &self.action_manager.modifiers,
            &self.action_manager.idles,
        ];
        for list in lists {
            writer.write_u32(u32::try_from(list.len()).unwrap_or(u32::MAX));
            for a in list {
                writer.write_u32(a.action_type);
                writer.write_u32(a.uid);
                writer.write_u32(a.job_uid);
                writer.write_u32(a.parent_id);
                writer.write_u32(a.time);
                writer.write_u32(a.params_size);
                writer.write_i32(a.flags);
                writer.write_i32(a.result);
                Self::write_action_params(writer, a, resolver);
            }
        }
        true
    }

    fn actor_name_or_none(actor: Option<ActorId>, resolver: &dyn ActorResolver) -> &str {
        actor
            .and_then(|id| resolver.actor_name(id))
            .unwrap_or("<none>")
    }

    fn actor_number_or_neg1(actor: Option<ActorId>, resolver: &dyn ActorResolver) -> i32 {
        actor.and_then(|id| resolver.actor_number(id)).unwrap_or(-1)
    }

    fn write_action_params(writer: &mut SaveWriter, a: &AiAction, resolver: &dyn ActorResolver) {
        match &a.params {
            AiActionParams::Move {
                pos,
                mode,
                way_mode,
                flags,
                dist,
            } => {
                writer.write_vec3(*pos);
                writer.write_u32(*mode);
                writer.write_u32(*way_mode);
                writer.write_u32(*flags);
                writer.write_f32(*dist);
            }
            AiActionParams::Follow {
                target,
                dist,
                flags,
                way_mode,
            } => {
                writer.write_fixed_name(Self::actor_name_or_none(*target, resolver));
                writer.write_f32(*dist);
                writer.write_u32(*flags);
                writer.write_u32(*way_mode);
            }
            AiActionParams::PoseTo { actor } => {
                writer.write_fixed_name(Self::actor_name_or_none(*actor, resolver));
            }
            AiActionParams::TurnTo { target } => {
                writer.write_fixed_name(Self::actor_name_or_none(*target, resolver));
            }
            AiActionParams::Fire {
                dist,
                flags,
                target,
            } => {
                writer.write_fixed_name(Self::actor_name_or_none(*target, resolver));
                writer.write_f32(*dist);
                writer.write_u32(*flags);
            }
            AiActionParams::OpenDoor { door } | AiActionParams::CloseDoor { door } => {
                writer.write_fixed_name(Self::actor_name_or_none(*door, resolver));
            }
            AiActionParams::FollowLink {
                human,
                rail,
                way_mode,
                flags,
                dist_sq,
            } => {
                writer.write_fixed_name(Self::actor_name_or_none(*human, resolver));
                writer.write_fixed_name(Self::actor_name_or_none(*rail, resolver));
                writer.write_u32(*way_mode);
                writer.write_u32(*flags);
                writer.write_f32(*dist_sq);
            }
            AiActionParams::BlockedWay { until, unknown_4 } => {
                writer.write_u32(*until);
                writer.write_i32(*unknown_4);
            }
            AiActionParams::RunawayDist {
                actor,
                dist,
                way_mode,
                last_shock,
                look_wait,
                unknown_14,
                timer,
            } => {
                writer.write_fixed_name(Self::actor_name_or_none(*actor, resolver));
                writer.write_f32(*dist);
                writer.write_u32(*way_mode);
                writer.write_u32(*last_shock);
                writer.write_u32(*look_wait);
                writer.write_i32(*unknown_14);
                writer.write_u32(*timer);
            }
            AiActionParams::SideLook {
                pos,
                unknown_c,
                duration,
                state,
            } => {
                writer.write_vec3(*pos);
                writer.write_f32(*unknown_c);
                writer.write_u32(*duration);
                writer.write_u32(*state);
            }
            AiActionParams::BackLook {
                pos,
                dir,
                state,
                duration,
            } => {
                writer.write_vec3(*pos);
                writer.write_vec3(*dir);
                writer.write_u32(*state);
                writer.write_u32(*duration);
            }
            AiActionParams::UnLink { unknown_0 } => {
                writer.write_u32(*unknown_0);
            }
            AiActionParams::RunCloserTo {
                pos,
                actor,
                dist_sq,
                end_dist_sq,
                way_mode,
                flags,
            } => {
                writer.write_fixed_name(Self::actor_name_or_none(*actor, resolver));
                writer.write_vec3(*pos);
                writer.write_f32(*dist_sq);
                writer.write_f32(*end_dist_sq);
                writer.write_u32(*way_mode);
                writer.write_u32(*flags);
            }
            AiActionParams::LookAround {
                wait_max,
                unknown_4,
                unknown_8,
            } => {
                writer.write_i32(*wait_max);
                writer.write_i32(*unknown_4);
                writer.write_i32(*unknown_8);
            }
            AiActionParams::Freeze { stage } => {
                writer.write_u32(*stage);
            }
            AiActionParams::StepAway { pos, state, actor } => {
                writer.write_vec3(*pos);
                writer.write_u32(*state);
                writer.write_i32(Self::actor_number_or_neg1(*actor, resolver));
            }
            AiActionParams::Strafe {
                pos,
                radius_sq,
                flags,
                time,
                duration,
            } => {
                writer.write_vec3(*pos);
                writer.write_f32(*radius_sq);
                writer.write_u32(*flags);
                writer.write_u32(*time);
                writer.write_u32(*duration);
            }
            AiActionParams::Jump { flags } => {
                writer.write_u32(*flags);
            }
            AiActionParams::CornerTakePos {
                info,
                target_pos,
                time,
                state,
                target,
            } => {
                let (seg_index, special_index) = info
                    .corner
                    .and_then(|c| resolver.find_corner_location(c))
                    .unwrap_or((u32::MAX, u32::MAX));
                writer.write_u32(seg_index);
                writer.write_u32(special_index);
                writer.write_vec3(info.pos);
                writer.write_vec3(info.dir);
                writer.write_u32(info.side);
                writer.write_f32(info.distance);
                writer.write_vec3(*target_pos);
                writer.write_u32(*time);
                writer.write_u32(*state);
                writer.write_i32(Self::actor_number_or_neg1(*target, resolver));
            }
            AiActionParams::CornerLook {
                flags,
                state,
                view,
                target,
            }
            | AiActionParams::CornerCoverFire {
                flags,
                state,
                view,
                target,
            }
            | AiActionParams::CornerFire {
                flags,
                state,
                view,
                target,
            } => {
                writer.write_u32(*flags);
                writer.write_u32(*state);
                writer.write_i32(*view);
                writer.write_i32(Self::actor_number_or_neg1(*target, resolver));
            }
            AiActionParams::CornerFight {
                info,
                state,
                last_job_state,
                flags,
                job_time,
                log_time,
                state_time,
                view,
                target,
                ..
            } => {
                let (seg_index, special_index) = info
                    .corner
                    .and_then(|c| resolver.find_corner_location(c))
                    .unwrap_or((u32::MAX, u32::MAX));
                writer.write_u32(seg_index);
                writer.write_u32(special_index);
                writer.write_vec3(info.pos);
                writer.write_vec3(info.dir);
                writer.write_u32(info.side);
                writer.write_f32(info.distance);
                writer.write_u32(*state);
                writer.write_u32(*last_job_state);
                writer.write_u32(*flags);
                writer.write_u32(*job_time);
                writer.write_u32(*log_time);
                writer.write_u32(*state_time);
                writer.write_i32(*view);
                writer.write_i32(Self::actor_number_or_neg1(*target, resolver));
            }
            AiActionParams::CrouchFight {
                pos,
                last_pos,
                range_sq,
                hit_stat,
                hit_stat_change,
                hit_stat_time,
                move_time,
                last_pos_time,
                flags,
                last_move,
                target,
                ..
            } => {
                writer.write_vec3(*pos);
                writer.write_vec3(*last_pos);
                writer.write_f32(*range_sq);
                writer.write_f32(*hit_stat);
                writer.write_f32(*hit_stat_change);
                writer.write_u32(*hit_stat_time);
                // Native PC SaveActionMan writes `move_time` twice (`jp_ai_entity.cpp:15154-15155`).
                writer.write_u32(*move_time);
                writer.write_u32(*move_time);
                writer.write_u32(*last_pos_time);
                writer.write_u32(*flags);
                writer.write_u32(*last_move);
                writer.write_i32(Self::actor_number_or_neg1(*target, resolver));
            }
            AiActionParams::NormalFight {
                pos,
                last_pos,
                last_dir,
                path_range,
                path_time,
                last_pos_time,
                sense_time,
                turn_time,
                state,
                way_mode,
                path_mode,
                unknown_44,
                unknown_48,
                target,
                ..
            } => {
                writer.write_vec3(*pos);
                writer.write_vec3(*last_pos);
                writer.write_vec3(*last_dir);
                writer.write_f32(*path_range);
                writer.write_u32(*path_time);
                writer.write_u32(*last_pos_time);
                writer.write_u32(*sense_time);
                writer.write_u32(*turn_time);
                writer.write_i32(*state);
                writer.write_i32(*way_mode);
                writer.write_i32(*path_mode);
                writer.write_i32(*unknown_44);
                writer.write_i32(*unknown_48);
                writer.write_i32(Self::actor_number_or_neg1(*target, resolver));
            }
            AiActionParams::BarricadeFight {
                pos,
                unknown_c,
                radius,
                state,
                target,
            } => {
                writer.write_vec3(*pos);
                writer.write_f32(*unknown_c);
                writer.write_f32(*radius);
                writer.write_i32(*state);
                writer.write_i32(Self::actor_number_or_neg1(*target, resolver));
            }
            AiActionParams::FollowInRail { pos, state, human } => {
                writer.write_vec3(*pos);
                writer.write_i32(*state);
                writer.write_i32(Self::actor_number_or_neg1(*human, resolver));
            }
            AiActionParams::Search {
                pos,
                pos2,
                max_center_dist_sq,
                look_until,
                state,
                way_mode,
                look_timer,
                back_look_timer,
            } => {
                writer.write_vec3(*pos);
                writer.write_vec3(*pos2);
                writer.write_f32(*max_center_dist_sq);
                writer.write_u32(*look_until);
                writer.write_i32(*state);
                writer.write_u32(*way_mode);
                writer.write_u32(*look_timer);
                writer.write_u32(*back_look_timer);
            }
            AiActionParams::KickDriver {
                pos,
                max_dist_sq,
                door_dist_sq,
                way_mode,
                state,
                car,
                human,
            } => {
                writer.write_vec3(*pos);
                writer.write_f32(*max_dist_sq);
                writer.write_f32(*door_dist_sq);
                writer.write_u32(*way_mode);
                writer.write_i32(*state);
                writer.write_i32(Self::actor_number_or_neg1(*car, resolver));
                writer.write_i32(Self::actor_number_or_neg1(*human, resolver));
            }
            AiActionParams::StrafeHim { flags, time, human } => {
                writer.write_u32(*flags);
                writer.write_u32(*time);
                writer.write_i32(Self::actor_number_or_neg1(*human, resolver));
            }
            AiActionParams::StrafeBeware { area, flags, time } => {
                area.write_to(writer);
                writer.write_u32(*flags);
                writer.write_u32(*time);
            }
            // Unsaved action types write 0 parameter bytes (`MOVETOCAR`, `POLICEACTION`, `CARJUMP`, etc.)
            AiActionParams::PoliceAction { .. }
            | AiActionParams::CarJump { .. }
            | AiActionParams::Empty => {}
        }
    }

    // -----------------------------------------------------------------------
    // 25. C_entity::LoadActionMan (0x12c400 / VA 0x0052c400)
    // -----------------------------------------------------------------------

    /// Deserializes jobs, modifiers, and idles atomically with allocation caps.
    ///
    /// If any action references a missing actor, missing corner, missing `"Back2"` frame,
    /// or an unsaved action type, all actions are cleared and `true` is returned (matching
    /// `C_entity::LoadActionMan` at `jp_ai_entity.cpp:15257-15792`). Returns `false` without
    /// mutating `self` if the stream is truncated or exceeds allocation limits.
    pub fn load_action_man(
        &mut self,
        reader: &mut SaveReader<'_>,
        resolver: &dyn ActorResolver,
    ) -> bool {
        let mut ok = true;
        let mut staged_jobs = Vec::new();
        let mut staged_modifiers = Vec::new();
        let mut staged_idles = Vec::new();

        for pass in 0..3u32 {
            let Some(n_u32) = reader.read_u32() else {
                return false;
            };
            let n = n_u32 as usize;
            if n > MAX_DESERIALIZED_ACTIONS {
                return false;
            }
            for _ in 0..n {
                let Some(action_type) = reader.read_u32() else {
                    return false;
                };
                let Some(uid) = reader.read_u32() else {
                    return false;
                };
                let Some(job_uid) = reader.read_u32() else {
                    return false;
                };
                let Some(parent_id) = reader.read_u32() else {
                    return false;
                };
                let Some(time) = reader.read_u32() else {
                    return false;
                };
                let Some(params_size) = reader.read_u32() else {
                    return false;
                };
                let Some(flags) = reader.read_i32() else {
                    return false;
                };
                let Some(result) = reader.read_i32() else {
                    return false;
                };

                let Some((params, item_ok)) =
                    self.read_action_params(action_type, reader, resolver)
                else {
                    return false;
                };
                if !item_ok {
                    ok = false;
                }
                if !ok {
                    continue;
                }
                let action = AiAction {
                    action_type,
                    uid,
                    job_uid,
                    parent_id,
                    time,
                    params_size,
                    flags,
                    result,
                    params,
                };
                match pass {
                    0 => staged_jobs.push(action),
                    1 => staged_modifiers.push(action),
                    2 => staged_idles.push(action),
                    _ => {}
                }
            }
        }

        if ok {
            self.action_manager.jobs = staged_jobs;
            self.action_manager.modifiers = staged_modifiers;
            self.action_manager.idles = staged_idles;
        } else {
            self.action_manager.clear(false);
        }
        true
    }

    fn read_action_params(
        &self,
        action_type: u32,
        reader: &mut SaveReader<'_>,
        resolver: &dyn ActorResolver,
    ) -> Option<(AiActionParams, bool)> {
        let mut item_ok = true;
        let params = match action_type {
            AIACTION_MOVE => AiActionParams::Move {
                pos: reader.read_vec3()?,
                mode: reader.read_u32()?,
                way_mode: reader.read_u32()?,
                flags: reader.read_u32()?,
                dist: reader.read_f32()?,
            },
            AIACTION_FOLLOW => {
                let name = reader.read_fixed_name()?;
                let dist = reader.read_f32()?;
                let flags = reader.read_u32()?;
                let way_mode = reader.read_u32()?;
                let target = resolver.find_actor_by_name(&name);
                if target.is_none() {
                    item_ok = false;
                }
                AiActionParams::Follow {
                    target,
                    dist,
                    flags,
                    way_mode,
                }
            }
            AIACTION_POSETO => {
                let name = reader.read_fixed_name()?;
                let actor = resolver.find_actor_by_name(&name);
                if actor.is_none() {
                    item_ok = false;
                }
                AiActionParams::PoseTo { actor }
            }
            AIACTION_TURNTO => {
                let name = reader.read_fixed_name()?;
                let target = resolver.find_actor_by_name(&name);
                if target.is_none() {
                    item_ok = false;
                }
                AiActionParams::TurnTo { target }
            }
            AIACTION_FIRE => {
                let name = reader.read_fixed_name()?;
                let dist = reader.read_f32()?;
                let flags = reader.read_u32()?;
                let target = resolver.find_actor_by_name(&name);
                if target.is_none() {
                    item_ok = false;
                }
                AiActionParams::Fire {
                    dist,
                    flags,
                    target,
                }
            }
            AIACTION_OPENDOOR => {
                let name = reader.read_fixed_name()?;
                let door = resolver.find_actor_by_name(&name);
                if door.is_none() {
                    item_ok = false;
                }
                AiActionParams::OpenDoor { door }
            }
            AIACTION_FOLLOWLINK => {
                let human_name = reader.read_fixed_name()?;
                let human = resolver.find_actor_by_name(&human_name);
                let rail_name = reader.read_fixed_name()?;
                let rail = resolver.find_actor_by_name(&rail_name);
                let way_mode = reader.read_u32()?;
                let flags = reader.read_u32()?;
                let dist_sq = reader.read_f32()?;
                if human.is_none() {
                    item_ok = false;
                }
                AiActionParams::FollowLink {
                    human,
                    rail,
                    way_mode,
                    flags,
                    dist_sq,
                }
            }
            AIACTION_BLOCKEDWAY => AiActionParams::BlockedWay {
                until: reader.read_u32()?,
                unknown_4: reader.read_i32()?,
            },
            AIACTION_RUNAWAYDIST => {
                let name = reader.read_fixed_name()?;
                let dist = reader.read_f32()?;
                let way_mode = reader.read_u32()?;
                let last_shock = reader.read_u32()?;
                let look_wait = reader.read_u32()?;
                let unknown_14 = reader.read_i32()?;
                let timer = reader.read_u32()?;
                let actor = resolver.find_actor_by_name(&name);
                if actor.is_none() {
                    item_ok = false;
                }
                AiActionParams::RunawayDist {
                    actor,
                    dist,
                    way_mode,
                    last_shock,
                    look_wait,
                    unknown_14,
                    timer,
                }
            }
            AIACTION_SIDELOOK => AiActionParams::SideLook {
                pos: reader.read_vec3()?,
                unknown_c: reader.read_f32()?,
                duration: reader.read_u32()?,
                state: reader.read_u32()?,
            },
            AIACTION_BACKLOOK => AiActionParams::BackLook {
                pos: reader.read_vec3()?,
                dir: reader.read_vec3()?,
                state: reader.read_u32()?,
                duration: reader.read_u32()?,
            },
            AIACTION_UNLINK => AiActionParams::UnLink {
                unknown_0: reader.read_u32()?,
            },
            AIACTION_RUNCLOSERTO => {
                let name = reader.read_fixed_name()?;
                let pos = reader.read_vec3()?;
                let dist_sq = reader.read_f32()?;
                let end_dist_sq = reader.read_f32()?;
                let way_mode = reader.read_u32()?;
                let flags = reader.read_u32()?;
                let actor = resolver.find_actor_by_name(&name);
                if actor.is_none() {
                    item_ok = false;
                }
                AiActionParams::RunCloserTo {
                    pos,
                    actor,
                    dist_sq,
                    end_dist_sq,
                    way_mode,
                    flags,
                }
            }
            AIACTION_LOOKAROUND => AiActionParams::LookAround {
                wait_max: reader.read_i32()?,
                unknown_4: reader.read_i32()?,
                unknown_8: reader.read_i32()?,
            },
            AIACTION_FREEZE => AiActionParams::Freeze {
                stage: reader.read_u32()?,
            },
            AIACTION_CLOSEDOOR => {
                let name = reader.read_fixed_name()?;
                let door = resolver.find_actor_by_name(&name);
                if door.is_none() {
                    item_ok = false;
                }
                AiActionParams::CloseDoor { door }
            }
            AIACTION_STEPAWAY => {
                let pos = reader.read_vec3()?;
                let state = reader.read_u32()?;
                let number = reader.read_i32()?;
                let actor = resolver.actor_from_guid(number);
                if actor.is_none() {
                    item_ok = false;
                }
                AiActionParams::StepAway { pos, state, actor }
            }
            AIACTION_STRAFE => AiActionParams::Strafe {
                pos: reader.read_vec3()?,
                radius_sq: reader.read_f32()?,
                flags: reader.read_u32()?,
                time: reader.read_u32()?,
                duration: reader.read_u32()?,
            },
            AIACTION_JUMP => AiActionParams::Jump {
                flags: reader.read_u32()?,
            },
            AIACTION_CORNERTAKEPOS => {
                let seg_index = reader.read_u32()?;
                let special_index = reader.read_u32()?;
                let corner = if seg_index != u32::MAX && special_index != u32::MAX {
                    resolver.get_corner_by_location(seg_index, special_index)
                } else {
                    None
                };
                let info = AiCornerHideInfo {
                    pos: reader.read_vec3()?,
                    dir: reader.read_vec3()?,
                    corner,
                    side: reader.read_u32()?,
                    distance: reader.read_f32()?,
                };
                let target_pos = reader.read_vec3()?;
                let time = reader.read_u32()?;
                let state = reader.read_u32()?;
                let id = reader.read_i32()?;
                let target = resolver.actor_from_guid(id);
                if info.corner.is_none() || target.is_none() {
                    item_ok = false;
                }
                AiActionParams::CornerTakePos {
                    info,
                    target_pos,
                    time,
                    state,
                    target,
                }
            }
            AIACTION_CORNERLOOK | AIACTION_CORNERCOVERFIRE | AIACTION_CORNERFIRE => {
                let flags = reader.read_u32()?;
                let state = reader.read_u32()?;
                let view = reader.read_i32()?;
                let number = reader.read_i32()?;
                let target = resolver.actor_from_guid(number);
                if target.is_none() {
                    item_ok = false;
                }
                match action_type {
                    AIACTION_CORNERLOOK => AiActionParams::CornerLook {
                        flags,
                        state,
                        view,
                        target,
                    },
                    AIACTION_CORNERCOVERFIRE => AiActionParams::CornerCoverFire {
                        flags,
                        state,
                        view,
                        target,
                    },
                    _ => AiActionParams::CornerFire {
                        flags,
                        state,
                        view,
                        target,
                    },
                }
            }
            AIACTION_CORNERFIGHT => {
                let seg_index = reader.read_u32()?;
                let special_index = reader.read_u32()?;
                let corner = if seg_index != u32::MAX && special_index != u32::MAX {
                    resolver.get_corner_by_location(seg_index, special_index)
                } else {
                    None
                };
                let info = AiCornerHideInfo {
                    pos: reader.read_vec3()?,
                    dir: reader.read_vec3()?,
                    corner,
                    side: reader.read_u32()?,
                    distance: reader.read_f32()?,
                };
                let state = reader.read_u32()?;
                let last_job_state = reader.read_u32()?;
                let flags = reader.read_u32()?;
                let job_time = reader.read_u32()?;
                let log_time = reader.read_u32()?;
                let state_time = reader.read_u32()?;
                let view = reader.read_i32()?;
                let id = reader.read_i32()?;
                let target = resolver.actor_from_guid(id);
                let log_index = target.and_then(|t| self.logs.get_log_index(t));
                if info.corner.is_none() || target.is_none() {
                    item_ok = false;
                }
                AiActionParams::CornerFight {
                    info,
                    state,
                    last_job_state,
                    flags,
                    job_time,
                    log_time,
                    state_time,
                    view,
                    target,
                    log_index,
                }
            }
            AIACTION_CROUCHFIGHT => {
                let pos = reader.read_vec3()?;
                let last_pos = reader.read_vec3()?;
                let range_sq = reader.read_f32()?;
                let hit_stat = reader.read_f32()?;
                let hit_stat_change = reader.read_f32()?;
                let hit_stat_time = reader.read_u32()?;
                // Native PC LoadActionMan reads `move_time` twice (`jp_ai_entity.cpp:15630-15631`).
                let _first_move_time = reader.read_u32()?;
                let move_time = reader.read_u32()?;
                let last_pos_time = reader.read_u32()?;
                let flags = reader.read_u32()?;
                let last_move = reader.read_u32()?;
                let number = reader.read_i32()?;
                let target = resolver.actor_from_guid(number);
                let aim_frame = target.and_then(|t| resolver.find_back2_frame(t));
                if target.is_none() || aim_frame.is_none() {
                    item_ok = false;
                }
                AiActionParams::CrouchFight {
                    pos,
                    last_pos,
                    range_sq,
                    hit_stat,
                    hit_stat_change,
                    hit_stat_time,
                    move_time,
                    last_pos_time,
                    flags,
                    last_move,
                    target,
                    aim_frame,
                }
            }
            AIACTION_NORMALFIGHT => {
                let pos = reader.read_vec3()?;
                let last_pos = reader.read_vec3()?;
                let last_dir = reader.read_vec3()?;
                let path_range = reader.read_f32()?;
                let path_time = reader.read_u32()?;
                let last_pos_time = reader.read_u32()?;
                let sense_time = reader.read_u32()?;
                let turn_time = reader.read_u32()?;
                let state = reader.read_i32()?;
                let way_mode = reader.read_i32()?;
                let path_mode = reader.read_i32()?;
                let unknown_44 = reader.read_i32()?;
                let unknown_48 = reader.read_i32()?;
                let number = reader.read_i32()?;
                let target = resolver.actor_from_guid(number);
                let aim_frame = target.and_then(|t| resolver.find_back2_frame(t));
                if target.is_none() || aim_frame.is_none() {
                    item_ok = false;
                }
                AiActionParams::NormalFight {
                    pos,
                    last_pos,
                    last_dir,
                    path_range,
                    path_time,
                    last_pos_time,
                    sense_time,
                    turn_time,
                    state,
                    way_mode,
                    path_mode,
                    unknown_44,
                    unknown_48,
                    target,
                    aim_frame,
                }
            }
            AIACTION_BARRICADEFIGHT => {
                let pos = reader.read_vec3()?;
                let unknown_c = reader.read_f32()?;
                let radius = reader.read_f32()?;
                let state = reader.read_i32()?;
                let number = reader.read_i32()?;
                let target = resolver.actor_from_guid(number);
                if target.is_none() {
                    item_ok = false;
                }
                AiActionParams::BarricadeFight {
                    pos,
                    unknown_c,
                    radius,
                    state,
                    target,
                }
            }
            AIACTION_FOLLOWINRAIL => {
                let pos = reader.read_vec3()?;
                let state = reader.read_i32()?;
                let number = reader.read_i32()?;
                let human = resolver.actor_from_guid(number);
                if human.is_none() {
                    item_ok = false;
                }
                AiActionParams::FollowInRail { pos, state, human }
            }
            AIACTION_SEARCH => AiActionParams::Search {
                pos: reader.read_vec3()?,
                pos2: reader.read_vec3()?,
                max_center_dist_sq: reader.read_f32()?,
                look_until: reader.read_u32()?,
                state: reader.read_i32()?,
                way_mode: reader.read_u32()?,
                look_timer: reader.read_u32()?,
                back_look_timer: reader.read_u32()?,
            },
            AIACTION_KICKDRIVER => {
                let pos = reader.read_vec3()?;
                let max_dist_sq = reader.read_f32()?;
                let door_dist_sq = reader.read_f32()?;
                let way_mode = reader.read_u32()?;
                let state = reader.read_i32()?;
                let number = reader.read_i32()?;
                let number2 = reader.read_i32()?;
                let car = resolver.actor_from_guid(number);
                let human = resolver.actor_from_guid(number2);
                if car.is_none() || human.is_none() {
                    item_ok = false;
                }
                AiActionParams::KickDriver {
                    pos,
                    max_dist_sq,
                    door_dist_sq,
                    way_mode,
                    state,
                    car,
                    human,
                }
            }
            AIACTION_STRAFEHIM => {
                let flags = reader.read_u32()?;
                let time = reader.read_u32()?;
                let number = reader.read_i32()?;
                let human = resolver.actor_from_guid(number);
                if human.is_none() {
                    item_ok = false;
                }
                AiActionParams::StrafeHim { flags, time, human }
            }
            AIACTION_STRAFEBEWARE => AiActionParams::StrafeBeware {
                area: AiFireArea::read_from(reader)?,
                flags: reader.read_u32()?,
                time: reader.read_u32()?,
            },
            AIACTION_UNKNOWN_2 | AIACTION_UNKNOWN_4 | AIACTION_UNKNOWN_E | AIACTION_UNKNOWN_F => {
                AiActionParams::Empty
            }
            _ => {
                item_ok = false;
                AiActionParams::Empty
            }
        };
        Some((params, item_ok))
    }

    // -----------------------------------------------------------------------
    // 26. C_entity::SaveGameGetSize (0x12db20 / VA 0x0052db20)
    // -----------------------------------------------------------------------

    /// Computes total entity savegame size (`C_human + C_program + version + entity parts`).
    ///
    /// Mirrors `C_entity::SaveGameGetSize` (`jp_ai_entity.cpp:15796-15803`).
    pub fn save_game_get_size(
        &self,
        human_size: usize,
        program_size: usize,
        resolver: &dyn ActorResolver,
    ) -> usize {
        human_size
            .saturating_add(program_size)
            .saturating_add(self.get_sensors_size())
            .saturating_add(self.get_vis_logs_size())
            .saturating_add(4)
            .saturating_add(self.get_action_man_size())
            .saturating_add(self.get_state_size())
            .saturating_add(self.get_logs_size(resolver))
            .saturating_add(self.get_character_size())
    }

    // -----------------------------------------------------------------------
    // 27. C_entity::SaveGameSave (0x12db80 / VA 0x0052db80)
    // -----------------------------------------------------------------------

    /// Saves `C_human`, `C_program`, `ENTITY_SAVEGAME_VERSION`, and all 6 entity sections.
    ///
    /// Mirrors `C_entity::SaveGameSave` (`jp_ai_entity.cpp:15807-15826`).
    pub fn save_game_save<FH, FP>(
        &self,
        writer: &mut SaveWriter,
        resolver: &dyn ActorResolver,
        save_human: FH,
        save_program: FP,
    ) -> bool
    where
        FH: FnOnce(&mut SaveWriter) -> bool,
        FP: FnOnce(&mut SaveWriter) -> bool,
    {
        if !save_human(writer) {
            return false;
        }
        if !save_program(writer) {
            return false;
        }
        writer.write_i32(ENTITY_SAVEGAME_VERSION);
        if !self.save_vis_logs(writer, resolver) {
            return false;
        }
        if !self.save_sensors(writer, resolver) {
            return false;
        }
        if !self.save_logs(writer, resolver) {
            return false;
        }
        if !self.save_character(writer) {
            return false;
        }
        if !self.save_state(writer, resolver) {
            return false;
        }
        self.save_action_man(writer, resolver)
    }

    // -----------------------------------------------------------------------
    // 28. C_entity::SaveGameLoad (0x12dc40 / VA 0x0052dc40)
    // -----------------------------------------------------------------------

    /// Loads `C_human`, `C_program`, verifies `ENTITY_SAVEGAME_VERSION`, and loads all 6
    /// entity sections atomically (leaving `self` untouched if any section fails).
    ///
    /// Mirrors `C_entity::SaveGameLoad` (`jp_ai_entity.cpp:15829-15850`).
    pub fn save_game_load<FH, FP>(
        &mut self,
        reader: &mut SaveReader<'_>,
        resolver: &dyn ActorResolver,
        load_human: FH,
        load_program: FP,
    ) -> bool
    where
        FH: FnOnce(&mut SaveReader<'_>) -> bool,
        FP: FnOnce(&mut SaveReader<'_>) -> bool,
    {
        if !load_human(reader) {
            return false;
        }
        if !load_program(reader) {
            return false;
        }
        let Some(version) = reader.read_i32() else {
            return false;
        };
        if version != ENTITY_SAVEGAME_VERSION {
            return false;
        }
        let mut staged = self.clone();
        if !staged.load_vis_logs(reader, resolver) {
            return false;
        }
        if !staged.load_sensors(reader, resolver) {
            return false;
        }
        if !staged.load_logs(reader, resolver) {
            return false;
        }
        if !staged.load_character(reader) {
            return false;
        }
        if !staged.load_state(reader, resolver) {
            return false;
        }
        if !staged.load_action_man(reader, resolver) {
            return false;
        }
        *self = staged;
        true
    }

    // -----------------------------------------------------------------------
    // 29. C_entity::isInEntityFireArea (0x12dd00 / VA 0x0052dd00)
    // -----------------------------------------------------------------------

    /// Tests whether `self` stands inside another entity's line of fire toward `target_pos`.
    ///
    /// Mirrors `C_entity::isInEntityFireArea` (`jp_ai_entity.cpp:15854-15880`).
    pub fn is_in_entity_fire_area(
        &self,
        shooter_pos: Vec3,
        target_pos: Vec3,
        area: &mut AiFireArea,
    ) -> bool {
        if !self.world_pos.is_finite()
            || !shooter_pos.is_finite()
            || !target_pos.is_finite()
            || !area.range.is_finite()
            || !area.cos_far.is_finite()
            || !area.cos_near.is_finite()
        {
            return false;
        }
        let diff = self.world_pos - shooter_pos;
        let len = diff.magnitude() + 0.00001;
        if !len.is_finite() || len <= 0.0 {
            return false;
        }
        if len <= area.range {
            let dir = diff.div_scalar(len);
            let to_act = target_pos - shooter_pos;
            let to_dir = to_act.normalized();
            let dot = to_dir.dot(dir);
            if len < 10.0 {
                if area.cos_far > 0.86 {
                    area.cos_far = 0.86;
                }
                if area.cos_near > 0.94 {
                    area.cos_near = 0.94;
                }
            }
            if dot.is_finite() && dot > area.cos_far {
                area.pos = shooter_pos;
                area.dir = to_dir;
                area.cos_dot = dot;
                return true;
            }
        }
        false
    }

    // -----------------------------------------------------------------------
    // 30. C_entity::isInPlayerFireArea (0x12e060 / VA 0x0052e060)
    // -----------------------------------------------------------------------

    /// Tests whether `self` stands inside the player's current weapon aim cone.
    ///
    /// Mirrors `C_entity::isInPlayerFireArea` (`jp_ai_entity.cpp:15884-15912`).
    pub fn is_in_player_fire_area(&self, player: &PlayerFireView, area: &mut AiFireArea) -> bool {
        let Some(weapon_dir) = player.weapon_model_dir else {
            return false;
        };
        if !self.world_pos.is_finite()
            || !player.world_pos.is_finite()
            || !player.world_dir.is_finite()
            || !weapon_dir.is_finite()
            || !area.range.is_finite()
            || !area.cos_far.is_finite()
            || !area.cos_near.is_finite()
        {
            return false;
        }
        let diff = self.world_pos - player.world_pos;
        let len = diff.magnitude() + 0.00001;
        if !len.is_finite() || len <= 0.0 {
            return false;
        }
        if len <= area.range {
            let dir = diff.div_scalar(len);
            let mut shot_dir = player.world_dir;
            shot_dir.y = weapon_dir.y;
            let shot_dir = shot_dir.normalized();
            let dot = shot_dir.dot(dir);
            if len < 10.0 {
                if area.cos_far > 0.86 {
                    area.cos_far = 0.86;
                }
                if area.cos_near > 0.94 {
                    area.cos_near = 0.94;
                }
            }
            if dot.is_finite() && dot > area.cos_far {
                area.pos = player.world_pos;
                area.dir = shot_dir;
                area.cos_dot = dot;
                return true;
            }
        }
        false
    }

    // -----------------------------------------------------------------------
    // 31. C_entity::GetFireMetrics (0x12e590 / VA 0x0052e590)
    // -----------------------------------------------------------------------

    /// Computes fire cone metrics (`range`, `cos_far`, `cos_near`) from this entity's weapon.
    ///
    /// Mirrors `C_entity::GetFireMetrics` (`jp_ai_entity.cpp:15915-15925`).
    pub fn get_fire_metrics(&self, area: &mut AiFireArea) {
        Self::fill_fire_metrics(self.weapon_max_range, self.weapon_rozptyl, area);
    }

    fn fill_fire_metrics(max_range: f32, spread: f32, area: &mut AiFireArea) {
        let range = sanitize_finite(max_range, 0.0);
        area.range = range;
        if range < 4.0 {
            area.cos_far = 0.0;
            area.cos_near = 0.0;
            return;
        }
        let rozptyl = sanitize_finite(spread, 0.0);
        area.cos_far = (rozptyl * 0.0008 / PI + 0.17).cos();
        area.cos_near = (rozptyl * 0.0016 / PI + 0.17).cos();
    }

    // -----------------------------------------------------------------------
    // 32. C_entity::GetPlayerFireMetrics (0x12e5f0 / VA 0x0052e5f0)
    // -----------------------------------------------------------------------

    /// Computes fire cone metrics from the player's equipped right-hand weapon.
    ///
    /// Mirrors `C_entity::GetPlayerFireMetrics` (`jp_ai_entity.cpp:15928-15944`).
    pub fn get_player_fire_metrics(player: &PlayerFireView, area: &mut AiFireArea) {
        let Some((range, accuracy)) = player.right_hand_weapon else {
            area.range = 1.5;
            area.cos_far = 0.0;
            area.cos_near = 0.0;
            return;
        };
        Self::fill_fire_metrics(range, accuracy, area);
    }

    // -----------------------------------------------------------------------
    // 33. C_entity::GetTarget (0x12e690 / VA 0x0052e690)
    // -----------------------------------------------------------------------

    /// Returns the actor targeted by the current base fight/fire job, or any active `FIRE` action.
    ///
    /// Mirrors `C_entity::GetTarget` (`jp_ai_entity.cpp:15948-15967`).
    pub fn get_target(&self) -> Option<ActorId> {
        let job = self.action_manager.get_base_job()?;
        match (&job.action_type, &job.params) {
            (&AIACTION_NORMALFIGHT, AiActionParams::NormalFight { target, .. }) => *target,
            (&AIACTION_CROUCHFIGHT, AiActionParams::CrouchFight { target, .. }) => *target,
            (&AIACTION_CORNERFIGHT, AiActionParams::CornerFight { target, .. }) => *target,
            (&AIACTION_FIRE, AiActionParams::Fire { target, .. }) => *target,
            _ => match self.action_manager.has_action(AIACTION_FIRE, false) {
                Some(AiAction {
                    params: AiActionParams::Fire { target, .. },
                    ..
                }) => *target,
                _ => None,
            },
        }
    }

    // -----------------------------------------------------------------------
    // 34. C_entity::BewareCrossFire (0x12e740 / VA 0x0052e740)
    // -----------------------------------------------------------------------

    /// Scans logged shooters every 500 ms and spawns an `AIACTION_STRAFEBEWARE` job when in crossfire.
    ///
    /// Mirrors `C_entity::BewareCrossFire` (`jp_ai_entity.cpp:15972-16049`).
    pub fn beware_cross_fire(&mut self, time: u32, world: &dyn CrossFireWorld) {
        if self.in_car {
            return;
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
        if self.ext_anim_on && self.ext_anim_blocking {
            return;
        }
        let time_i64 = i64::from(time);
        if self.beware_time > time_i64 {
            return;
        }
        self.beware_time = time_i64.saturating_add(500);
        if self
            .action_manager
            .has_action(AIACTION_STRAFEBEWARE, true)
            .is_some()
        {
            return;
        }
        self.ai_state_flags &= !AISTATEF_IN_FIRE_AREA;

        let my_target = self.get_target();
        let log_count = self.logs.logs.len();
        for idx in 0..log_count {
            let log = self.logs.logs[idx];
            if log.contact_time == 0 {
                continue;
            }
            let Some(char_id) = log.character else {
                continue;
            };
            let Some(actor_view) = world.inspect_actor(char_id) else {
                continue;
            };

            let mut seen = log.armed_time;
            let mut shot = log.shot_time;
            match actor_view {
                CrossFireActor::Entity(e) => {
                    if e.strike_time > shot {
                        shot = e.strike_time;
                    }
                    if e.is_aimed {
                        seen = time;
                    }
                }
                CrossFireActor::Player(p) => {
                    if p.strike_time > shot {
                        shot = p.strike_time;
                    }
                    if p.is_aimed {
                        seen = time;
                    }
                }
                CrossFireActor::Other { .. } => {}
            }

            let recent = (self.ai_state_flags & AISTATEF_IN_FIRE_LINE) != 0
                && time.wrapping_sub(seen) < 2000;
            if time.wrapping_sub(shot) >= 500 && !recent {
                continue;
            }

            match actor_view {
                CrossFireActor::Entity(other) => {
                    if log.relation == LOGREL_ENEMY {
                        continue;
                    }
                    let Some(target_pos) = other.target_world_pos else {
                        continue;
                    };
                    if my_target == Some(other.actor_id) {
                        continue;
                    }
                    let mut area = self.fire_area;
                    Self::fill_fire_metrics(
                        other.weapon_max_range,
                        other.weapon_rozptyl,
                        &mut area,
                    );
                    let in_area =
                        self.is_in_entity_fire_area(other.world_pos, target_pos, &mut area);
                    self.fire_area = area;
                    if !in_area {
                        continue;
                    }
                    self.ai_state_flags =
                        (self.ai_state_flags & !AISTATEF_IN_FIRE_LINE) | AISTATEF_IN_FIRE_AREA;
                    if !matches!(
                        self.fire_area.cos_dot.partial_cmp(&self.fire_area.cos_near),
                        Some(Ordering::Greater)
                    ) {
                        return;
                    }
                    let has_base = self.action_manager.get_base_job().is_some();
                    let job = self
                        .action_manager
                        .make_strafe_beware(self.fire_area, 0, 0, time);
                    if has_base {
                        self.action_manager.derive_job(job);
                    } else {
                        self.action_manager.add_job(job);
                    }
                    return;
                }
                CrossFireActor::Player(player) => {
                    if my_target == Some(player.actor_id) {
                        continue;
                    }
                    let mut area = self.fire_area;
                    Self::get_player_fire_metrics(&player, &mut area);
                    let in_area = self.is_in_player_fire_area(&player, &mut area);
                    self.fire_area = area;
                    if !in_area {
                        continue;
                    }
                    self.ai_state_flags =
                        (self.ai_state_flags & !AISTATEF_IN_FIRE_LINE) | AISTATEF_IN_FIRE_AREA;
                    if !matches!(
                        self.fire_area.cos_dot.partial_cmp(&self.fire_area.cos_near),
                        Some(Ordering::Greater)
                    ) {
                        return;
                    }
                    let has_base = self.action_manager.get_base_job().is_some();
                    let job = self
                        .action_manager
                        .make_strafe_beware(self.fire_area, 0, 0, time);
                    if has_base {
                        self.action_manager.derive_job(job);
                    } else {
                        self.action_manager.add_job(job);
                    }
                    return;
                }
                CrossFireActor::Other { .. } => {}
            }
        }
    }

    // -----------------------------------------------------------------------
    // 35. C_entity::isHearedShooting (0x12e9d0 / VA 0x0052e9d0)
    // -----------------------------------------------------------------------

    /// Returns whether any sound sensor slot recorded a shot within `window` ms of `now`.
    ///
    /// Mirrors `C_entity::isHearedShooting` (`jp_ai_entity.cpp:16053-16060`).
    pub fn is_heared_shooting(&self, now: u32, window: u32) -> bool {
        let now_u64 = u64::from(now);
        let window_u64 = u64::from(window);
        for s in &self.sensors.sound {
            if s.id == ARENA_SOUND_SHOT && u64::from(s.time).saturating_add(window_u64) > now_u64 {
                return true;
            }
        }
        false
    }

    // -----------------------------------------------------------------------
    // 36. C_entity::IsInDanger (0x12f850 / VA 0x0052f850)
    // -----------------------------------------------------------------------

    /// Returns whether any active entity currently has a combat/police/fire job targeting `self`.
    ///
    /// Mirrors `C_entity::IsInDanger` (`jp_ai_entity.cpp:16573-16600`).
    pub fn is_in_danger(&self, active_entities: &[&AiEntityCombat]) -> bool {
        let me = Some(self.actor_id);
        for entity in active_entities {
            let mgr = &entity.action_manager;
            if let Some(AiAction {
                params: AiActionParams::NormalFight { target, .. },
                ..
            }) = mgr.get_job_by_type(AIACTION_NORMALFIGHT)
            {
                if *target == me {
                    return true;
                }
            }
            if let Some(AiAction {
                params: AiActionParams::CrouchFight { target, .. },
                ..
            }) = mgr.get_job_by_type(AIACTION_CROUCHFIGHT)
            {
                if *target == me {
                    return true;
                }
            }
            if let Some(AiAction {
                params: AiActionParams::CornerFight { target, .. },
                ..
            }) = mgr.get_job_by_type(AIACTION_CORNERFIGHT)
            {
                if *target == me {
                    return true;
                }
            }
            if let Some(AiAction {
                params: AiActionParams::PoliceAction { target, .. },
                ..
            }) = mgr.get_job_by_type(AIACTION_POLICEACTION)
            {
                if *target == me {
                    return true;
                }
            }
            if let Some(AiAction {
                params: AiActionParams::Fire { target, .. },
                ..
            }) = mgr.get_job_by_type(AIACTION_FIRE)
            {
                if *target == me {
                    return true;
                }
            }
        }
        false
    }

    // -----------------------------------------------------------------------
    // 37. C_entity::SedniNaPrdelASledujKino (0x12ff50 / VA 0x0052ff50)
    // -----------------------------------------------------------------------

    /// Blocks entity AI for a cutscene and optionally hides the entity, its shadow, and voice.
    ///
    /// mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:16962-16974. The state
    /// increment is a 32-bit ADD (Game.exe RVA 0x12ff59).
    pub fn sedni_na_prdel_a_sleduj_kino(&mut self, hide: bool) -> CutsceneBlockEffect {
        self.ai_state = self.ai_state.wrapping_add(ENTITY_STATE_BLOCKED);
        self.breathing = true;
        let mut effect = CutsceneBlockEffect {
            breathed: true,
            ..CutsceneBlockEffect::default()
        };
        if hide
            && self.frame_on
            && self.alive
            && (self.act_flags & (ACTF_CUTSCENE_PLAYED | ACTF_CUTSCENE_PLAY)) == 0
        {
            self.script_flags |= ESCRIPTF_HIDDEN;
            self.frame_on = false;
            self.shadow = 0;
            self.voice_on = false;
            effect.hid_frame = true;
            effect.removed_shadow = true;
            effect.stopped_voice = true;
        }
        effect
    }

    // -----------------------------------------------------------------------
    // 38. C_entity::VzbudSeUzSouTitulky (0x12ffe0 / VA 0x0052ffe0)
    // -----------------------------------------------------------------------

    /// Unblocks entity AI after a cutscene, restoring visibility/shadow and resetting pose.
    ///
    /// Mirrors `C_entity::VzbudSeUzSouTitulky` (`jp_ai_entity.cpp:16708-16722`).
    pub fn vzbud_se_uz_sou_titulky(&mut self, game_initialized: bool) -> CutsceneWakeEffect {
        if self.ai_state >= ENTITY_STATE_BLOCKED {
            self.ai_state -= ENTITY_STATE_BLOCKED;
        }
        let mut effect = CutsceneWakeEffect::default();
        if (self.script_flags & ESCRIPTF_HIDDEN) != 0 {
            self.frame_on = true;
            effect.unhid_frame = true;
            if game_initialized && !self.in_car {
                self.shadow = self.actor_id.max(1);
                effect.added_shadow = true;
            }
        }
        self.script_flags &= !ESCRIPTF_HIDDEN;
        if self.ai_state < ENTITY_STATE_BLOCKED {
            self.reset_after_block_internal();
            effect.reset_after_block = true;
        }
        self.talkman.new_frame();
        effect
    }

    // -----------------------------------------------------------------------
    // 39. C_entity::AddBlockedCon (0x130080 / VA 0x00530080)
    // -----------------------------------------------------------------------

    /// Adds a blocked web connection or node unless an equivalent entry already exists.
    ///
    /// Mirrors `C_entity::AddBlockedCon` (`jp_ai_entity.cpp:16727-16748`).
    pub fn add_blocked_con(&mut self, con: BlockedCon) {
        if con.conn == BLOCKED_CON_NODE {
            for existing in self.blocked_cons.iter().rev() {
                if existing.conn == BLOCKED_CON_NODE && con.node == existing.node {
                    return;
                }
            }
            self.blocked_cons.push(con);
        } else {
            for existing in self.blocked_cons.iter().rev() {
                if con.node == existing.node
                    && con.blocked_node == existing.blocked_node
                    && con.conn == existing.conn
                {
                    return;
                }
            }
            self.blocked_cons.push(con);
        }
    }
}

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    struct MockResolver {
        names: HashMap<ActorId, String>,
        numbers: HashMap<ActorId, i32>,
        not_saved: HashMap<ActorId, bool>,
        back2_frames: HashMap<ActorId, FrameId>,
        corners: HashMap<CornerId, (u32, u32)>,
    }

    impl MockResolver {
        fn register(&mut self, id: ActorId, name: &str, guid: i32, not_saved: bool) {
            self.names.insert(id, name.to_string());
            self.numbers.insert(id, guid);
            self.not_saved.insert(id, not_saved);
            self.back2_frames.insert(id, id * 100 + 2);
        }

        fn register_corner(&mut self, corner: CornerId, seg: u32, special: u32) {
            self.corners.insert(corner, (seg, special));
        }
    }

    impl ActorResolver for MockResolver {
        fn actor_name(&self, id: ActorId) -> Option<&str> {
            self.names.get(&id).map(String::as_str)
        }

        fn is_not_saved(&self, id: ActorId) -> bool {
            self.not_saved.get(&id).copied().unwrap_or(false)
        }

        fn actor_number(&self, id: ActorId) -> Option<i32> {
            self.numbers.get(&id).copied()
        }

        fn find_actor_by_name(&self, name: &str) -> Option<ActorId> {
            self.names
                .iter()
                .find(|(_, v)| v.as_str() == name)
                .map(|(&k, _)| k)
        }

        fn actor_from_guid(&self, guid: i32) -> Option<ActorId> {
            self.numbers
                .iter()
                .find(|(_, &v)| v == guid)
                .map(|(&k, _)| k)
        }

        fn find_back2_frame(&self, actor: ActorId) -> Option<FrameId> {
            self.back2_frames.get(&actor).copied()
        }

        fn find_corner_location(&self, corner: CornerId) -> Option<(u32, u32)> {
            self.corners.get(&corner).copied()
        }

        fn get_corner_by_location(&self, seg_index: u32, special_index: u32) -> Option<CornerId> {
            self.corners
                .iter()
                .find(|(_, &(s, sp))| s == seg_index && sp == special_index)
                .map(|(&c, _)| c)
        }
    }

    #[derive(Default)]
    struct MockWorld {
        actors: HashMap<ActorId, CrossFireActor>,
    }

    impl CrossFireWorld for MockWorld {
        fn inspect_actor(&self, actor_id: ActorId) -> Option<CrossFireActor> {
            self.actors.get(&actor_id).copied()
        }
    }

    #[test]
    fn test_spawn_police_substates_and_blob_smell() {
        let mut officer = AiEntityCombat::new(10);
        officer.world_pos = Vec3::new(1.0, 2.0, 3.0);

        let target = SpawnPoliceTarget {
            actor_id: 99,
            world_pos: Vec3::new(10.0, 0.0, 5.0),
            latest_blob: Some(AiBlob {
                pos: Vec3::new(10.0, 1.0, 5.0),
                dir: Vec3::new(0.0, 0.0, 1.0),
                time: 4000,
                flags: 1,
                actor: Some(99),
            }),
        };

        // Barricade substate creates BarricadeFight + CarJump modifier
        officer.spawn_police(&target, ENTITY_SUB_POLICE_BARRICADE, 0, 12.5, 77, 5000);
        assert_eq!(officer.police_action_id, 77);
        assert_eq!(officer.ai_state, ENTITY_STATE_POLICE);
        assert_eq!(officer.ai_substate, ENTITY_SUB_POLICE_BARRICADE as i32);
        assert_eq!(officer.fight_modes.enemy, Some(99));
        assert_eq!(officer.logs.logs.len(), 1);
        assert_eq!(officer.logs.logs[0].relation, LOGREL_ENEMY);
        assert!(officer.sensors.has_smell_con(99).is_some());
        assert_eq!(officer.action_manager.jobs.len(), 1);
        assert_eq!(
            officer.action_manager.jobs[0].action_type,
            AIACTION_BARRICADEFIGHT
        );
        assert_eq!(officer.action_manager.modifiers.len(), 1);
        assert_eq!(
            officer.action_manager.modifiers[0].action_type,
            AIACTION_CARJUMP
        );
        let first_uid = officer.action_manager.jobs[0].uid;

        // Re-invoking with same target keeps existing BarricadeFight job
        officer.spawn_police(&target, ENTITY_SUB_POLICE_BARRICADE, 0, 12.5, 77, 5100);
        assert_eq!(officer.action_manager.jobs[0].uid, first_uid);

        // Action substate replaces job with PoliceAction + CarJump
        officer.spawn_police(&target, ENTITY_SUB_POLICE_ACTION, 1, 5.0, 78, 5200);
        assert_eq!(officer.ai_substate, ENTITY_SUB_POLICE_ACTION as i32);
        assert_eq!(
            officer.action_manager.jobs[0].action_type,
            AIACTION_POLICEACTION
        );
        assert_eq!(officer.action_manager.modifiers.len(), 1);

        // InCar clears action manager
        officer.spawn_police(&target, ENTITY_SUB_POLICE_IN_CAR, 0, 0.0, 79, 5300);
        assert!(officer.action_manager.jobs.is_empty());
        assert!(officer.action_manager.modifiers.is_empty());
        assert_eq!(officer.ai_substate, ENTITY_SUB_POLICE_IN_CAR as i32);

        // Fight & Fire substates
        officer.spawn_police(&target, ENTITY_SUB_POLICE_FIGHT, 0, 0.0, 80, 5400);
        assert_eq!(officer.ai_substate, ENTITY_SUB_POLICE_FIGHT as i32);
        officer.spawn_police(&target, ENTITY_SUB_POLICE_FIRE, 0, 0.0, 81, 5500);
        assert_eq!(officer.ai_substate, ENTITY_SUB_POLICE_FIRE as i32);
    }

    #[test]
    fn test_substate_locking_and_queries() {
        let mut ent = AiEntityCombat::new(1);
        assert!(!ent.has_locked_state());
        assert!(!ent.has_locked_substate(ENTITY_STATE_FIGHT, None, None));

        ent.lock_substate(ENTITY_STATE_FIGHT, 6, 1500.0, 42, false);
        assert!(!ent.has_locked_state());
        assert_eq!(ent.locked_substate, 42);

        let mut sub = 0u32;
        let mut time = 0.0f32;
        assert!(ent.has_locked_substate(ENTITY_STATE_FIGHT, Some(&mut sub), Some(&mut time)));
        assert_eq!(sub, 6);
        assert_eq!(time, 1500.0);

        // Replacing same state updates lock and sets locked_state when lock_state = true
        ent.lock_substate(ENTITY_STATE_FIGHT, 7, 3000.0, 99, true);
        assert!(ent.has_locked_state());
        assert_eq!(ent.substate_locks.len(), 1);
        assert!(ent.has_locked_substate(ENTITY_STATE_FIGHT, Some(&mut sub), Some(&mut time)));
        assert_eq!(sub, 7);
        assert_eq!(time, 3000.0);

        ent.unlock_substate(ENTITY_STATE_FIGHT);
        assert!(!ent.has_locked_substate(ENTITY_STATE_FIGHT, None, None));
        assert!(ent.has_locked_state());
    }

    #[test]
    fn test_get_group_position_visibility_threshold() {
        let mut ent = AiEntityCombat::new(1);
        ent.base_sight = 0.5;
        ent.character.sight_bonus = 0.25; // effective sight = 0.75 -> threshold = 0.30
        ent.sensors.visual[0] = AiVisualContact {
            first_time: 100,
            time: 200,
            state: SENSE_CON_NEW,
            act: Some(55),
            level: 0.31,
            level_change: 0.0,
        };
        let mut out = Vec3::ZERO;
        assert!(ent.get_group_position(55, Vec3::new(3.0, 4.0, 5.0), Some(&mut out)));
        assert_eq!(out, Vec3::new(3.0, 4.0, 5.0));

        // Below threshold -> false, out untouched
        ent.sensors.visual[0].level = 0.25;
        let mut out2 = Vec3::new(9.0, 9.0, 9.0);
        assert!(!ent.get_group_position(55, Vec3::new(1.0, 1.0, 1.0), Some(&mut out2)));
        assert_eq!(out2, Vec3::new(9.0, 9.0, 9.0));
    }

    #[test]
    fn test_vis_logs_sensors_logs_character_state_roundtrip() {
        let mut resolver = MockResolver::default();
        resolver.register(10, "Tommy", 1010, false);
        resolver.register(20, "Paulie", 1020, false);
        resolver.register(30, "TempPed", 1030, true);
        resolver.register(40, "Tram01", 1040, false);

        let mut ent = AiEntityCombat::new(1);
        ent.vis_logs.tick_time = 9876;
        ent.vis_logs.entries[0] = AiVisEntry {
            next_time: 111,
            distance: 12.5,
            visible_bits: 0x15,
            bone: 2,
            actor: Some(10),
        };
        ent.vis_logs.entries[1] = AiVisEntry {
            next_time: 222,
            distance: 8.0,
            visible_bits: 0x3,
            bone: 1,
            actor: Some(30), // not saved -> becomes "<none>" -> None on load
        };

        ent.sensors.visual[0] = AiVisualContact {
            first_time: 10,
            time: 20,
            state: SENSE_CON_NEW,
            act: Some(10),
            level: 0.9,
            level_change: 0.1,
        };
        ent.sensors.sound[1] = AiSoundContact {
            pos: Vec3::new(4.0, 5.0, 6.0),
            time: 500,
            id: ARENA_SOUND_SHOT,
            act: Some(20),
            level: 0.8,
            level_change: 0.05,
        };
        ent.sensors.smell[2] = AiSmellContact {
            first_time: 300,
            time: 400,
            state: SENSE_CON_UPDATED,
            blob: Some(AiBlob {
                pos: Vec3::new(7.0, 8.0, 9.0),
                dir: Vec3::new(0.0, 0.0, 1.0),
                time: 400,
                flags: 3,
                actor: Some(10),
            }),
            act: Some(10),
            level: 1.0,
            level_change: 0.0,
        };

        ent.logs.unknown_0 = [0xAB; 0x20];
        ent.logs.logs.push(AiCharacterLog {
            character: Some(10),
            encounters: 3,
            relation: LOGREL_ENEMY,
            damage_dealt: 25.0,
            damage_taken: 10.0,
            provocation: 5.0,
            contact_time: 1000,
            contact_end: 5000,
            event_time: 1500,
            seen_time: 1400,
            heard_time: 1300,
            smelled_time: 1200,
            armed_time: 1100,
            shot_time: 1450,
            tick_time: 1600,
            damage_rate: -0.5,
            damage_rate_avg: -0.25,
            hostility: 1.5,
            ohrozeni: 2.0,
            anger: 3.0,
            fear: 0.5,
        });
        ent.logs.logs.push(AiCharacterLog {
            character: Some(30), // not saved, skipped in SaveLogs & GetLogsSize
            encounters: 1,
            ..AiCharacterLog::default()
        });

        ent.character = AiCharacter {
            unknown_0: 1,
            intelligence_bonus: 0.1,
            morale_bonus: 0.2,
            unknown_c: 2,
            aggresivity_bonus: 0.3,
            sight_bonus: 0.4,
            hearing_bonus: 0.5,
            unknown_1c: 3,
            unknown_20: 4,
        };

        ent.look_pos = Vec3::new(1.0, 0.0, 0.0);
        ent.walk_target = Vec3::new(2.0, 0.0, 3.0);
        ent.walk_dir = Vec3::new(0.0, 0.0, -1.0);
        ent.script_flags = 0x1234;
        ent.command_state = 2;
        ent.script_walking = 1;
        ent.walk_retry_time = 777;
        ent.used_railway = Some(40);
        ent.ai_state = ENTITY_STATE_FIGHT;
        ent.ai_substate = 6;
        ent.ai_state_flags = AISTATEF_IN_FIRE_AREA;
        ent.faction = ENTITY_FACTION_MAFIOSO;
        ent.ai_flags = 1;
        ent.ai_state_priority = 0.9;
        ent.ai_state_param = 40.0;
        ent.action_flags = 5;
        ent.group_id = 12;
        ent.weapon_min_range = 1.0;
        ent.weapon_max_range = 45.0;
        ent.weapon_best_range = 20.0;
        ent.weapon_rozptyl = 12.0;
        ent.weapon_ready = 0.85;
        ent.weapon_check = 0x12345;
        ent.weapon_state = 4;
        ent.weapon_armed = true;
        ent.head_dir = Vec3::new(0.0, 1.0, 0.0);
        ent.add_blocked_con(BlockedCon {
            node: 10,
            blocked_node: 11,
            conn: 2,
            time: 9000,
        });
        ent.add_blocked_con(BlockedCon {
            node: 50,
            blocked_node: 0,
            conn: BLOCKED_CON_NODE,
            time: 9500,
        });
        ent.anger_scale = AiModifier {
            value: 1.8,
            rate: -0.0001,
            time: 8000,
        };
        ent.talkman.slots[0].flags = TALKF_SAID;
        ent.talkman.slots[0].probability = 75;
        ent.lock_substate(ENTITY_STATE_FIGHT, 6, 5000.0, 3, true);

        // Verify exact sizes match written bytes
        let mut w_vis = SaveWriter::new();
        assert!(ent.save_vis_logs(&mut w_vis, &resolver));
        assert_eq!(w_vis.len(), ent.get_vis_logs_size());

        let mut w_sens = SaveWriter::new();
        assert!(ent.save_sensors(&mut w_sens, &resolver));
        assert_eq!(w_sens.len(), ent.get_sensors_size());

        let mut w_logs = SaveWriter::new();
        assert!(ent.save_logs(&mut w_logs, &resolver));
        assert_eq!(w_logs.len(), ent.get_logs_size(&resolver));

        let mut w_char = SaveWriter::new();
        assert!(ent.save_character(&mut w_char));
        assert_eq!(w_char.len(), ent.get_character_size());

        let mut w_state = SaveWriter::new();
        assert!(ent.save_state(&mut w_state, &resolver));
        assert_eq!(w_state.len(), ent.get_state_size());

        // Load back into fresh entity
        let mut dst = AiEntityCombat::new(1);
        assert!(dst.load_vis_logs(&mut SaveReader::new(w_vis.as_slice()), &resolver));
        assert_eq!(dst.vis_logs.tick_time, 9876);
        assert_eq!(dst.vis_logs.entries[0].actor, Some(10));
        assert_eq!(dst.vis_logs.entries[1].actor, None);

        assert!(dst.load_sensors(&mut SaveReader::new(w_sens.as_slice()), &resolver));
        assert_eq!(dst.sensors.visual[0].act, Some(10));
        assert_eq!(dst.sensors.sound[1].act, Some(20));
        assert_eq!(dst.sensors.smell[2].blob.unwrap().actor, Some(10));
        assert!(dst.sensors.smell[0].blob.is_none());

        assert!(dst.load_logs(&mut SaveReader::new(w_logs.as_slice()), &resolver));
        assert_eq!(dst.logs.logs.len(), 1);
        assert_eq!(dst.logs.logs[0], ent.logs.logs[0]);
        assert_eq!(dst.logs.unknown_0, [0xAB; 0x20]);

        assert!(dst.load_character(&mut SaveReader::new(w_char.as_slice())));
        assert_eq!(dst.character, ent.character);

        assert!(dst.load_state(&mut SaveReader::new(w_state.as_slice()), &resolver));
        assert_eq!(dst.used_railway, Some(40));
        assert_eq!(dst.weapon_max_range, 45.0);
        assert!(dst.weapon_armed);
        assert_eq!(dst.blocked_cons, ent.blocked_cons);
        assert_eq!(dst.substate_locks, ent.substate_locks);
        assert_eq!(dst.locked_state, ENTITY_STATE_FIGHT);
        assert_eq!(dst.anger_scale, ent.anger_scale);
        assert_eq!(dst.talkman.slots[0].probability, 75);
    }

    #[test]
    fn test_action_man_and_savegame_roundtrip_all_key_actions() {
        let mut resolver = MockResolver::default();
        resolver.register(10, "Tommy", 1010, false);
        resolver.register(20, "Car01", 1020, false);
        resolver.register(30, "Door01", 1030, false);
        resolver.register_corner(500, 3, 7);

        let mut ent = AiEntityCombat::new(1);
        ent.logs.logs.push(AiCharacterLog {
            character: Some(10),
            relation: LOGREL_ENEMY,
            ..AiCharacterLog::default()
        });

        let sample_actions = vec![
            AiAction {
                action_type: AIACTION_MOVE,
                uid: 1,
                job_uid: 0,
                parent_id: 0,
                time: 100,
                params_size: 0x20,
                flags: 0,
                result: 2,
                params: AiActionParams::Move {
                    pos: Vec3::new(1.0, 2.0, 3.0),
                    mode: 1,
                    way_mode: 3,
                    flags: 1,
                    dist: 2.5,
                },
            },
            AiAction {
                action_type: AIACTION_CROUCHFIGHT,
                uid: 2,
                job_uid: 0,
                parent_id: 0,
                time: 200,
                params_size: 0x40,
                flags: 0,
                result: 2,
                params: AiActionParams::CrouchFight {
                    pos: Vec3::new(4.0, 0.0, 5.0),
                    last_pos: Vec3::new(6.0, 0.0, 7.0),
                    range_sq: 225.0,
                    hit_stat: 0.2,
                    hit_stat_change: 0.05,
                    hit_stat_time: 150,
                    move_time: 180,
                    last_pos_time: 190,
                    flags: 4,
                    last_move: 1,
                    target: Some(10),
                    aim_frame: Some(1002),
                },
            },
            AiAction {
                action_type: AIACTION_CORNERFIGHT,
                uid: 3,
                job_uid: 0,
                parent_id: 0,
                time: 300,
                params_size: 0x48,
                flags: 0,
                result: 2,
                params: AiActionParams::CornerFight {
                    info: AiCornerHideInfo {
                        pos: Vec3::new(1.0, 0.0, 1.0),
                        dir: Vec3::new(0.0, 0.0, 1.0),
                        corner: Some(500),
                        side: 1,
                        distance: 3.5,
                    },
                    state: 4,
                    last_job_state: 1,
                    flags: 2,
                    job_time: 250,
                    log_time: 260,
                    state_time: 270,
                    view: 1,
                    target: Some(10),
                    log_index: Some(0),
                },
            },
            AiAction {
                action_type: AIACTION_KICKDRIVER,
                uid: 4,
                job_uid: 0,
                parent_id: 0,
                time: 400,
                params_size: 0x28,
                flags: 0,
                result: 2,
                params: AiActionParams::KickDriver {
                    pos: Vec3::new(2.0, 0.0, 2.0),
                    max_dist_sq: 100.0,
                    door_dist_sq: 4.0,
                    way_mode: 3,
                    state: 0,
                    car: Some(20),
                    human: Some(10),
                },
            },
        ];

        ent.action_manager.jobs = sample_actions;
        ent.action_manager.modifiers.push(AiAction {
            action_type: AIACTION_OPENDOOR,
            uid: 5,
            job_uid: 1,
            parent_id: 1,
            time: 0,
            params_size: 4,
            flags: 0,
            result: 0,
            params: AiActionParams::OpenDoor { door: Some(30) },
        });
        ent.action_manager.idles.push(AiAction {
            action_type: AIACTION_STRAFEBEWARE,
            uid: 6,
            job_uid: 1,
            parent_id: 1,
            time: 500,
            params_size: 0x30,
            flags: 0,
            result: 0,
            params: AiActionParams::StrafeBeware {
                area: AiFireArea {
                    pos: Vec3::new(1.0, 2.0, 3.0),
                    dir: Vec3::new(0.0, 0.0, 1.0),
                    range: 30.0,
                    cos_near: 0.9,
                    cos_far: 0.8,
                    cos_dot: 0.95,
                },
                flags: 0x12,
                time: 1300,
            },
        });

        // GetActionManSize has the native PC +4 extra count byte over SaveActionMan
        let mut w_am = SaveWriter::new();
        assert!(ent.save_action_man(&mut w_am, &resolver));
        assert_eq!(w_am.len() + 4, ent.get_action_man_size());

        // Full SaveGameGetSize / SaveGameSave / SaveGameLoad roundtrip
        let human_blob = [0x11u8, 0x22, 0x33, 0x44];
        let program_blob = [0xAAu8, 0xBB];
        let expected_size = ent.save_game_get_size(human_blob.len(), program_blob.len(), &resolver);

        let mut full_writer = SaveWriter::new();
        let ok = ent.save_game_save(
            &mut full_writer,
            &resolver,
            |w| {
                w.write_bytes(&human_blob);
                true
            },
            |w| {
                w.write_bytes(&program_blob);
                true
            },
        );
        assert!(ok);
        // Full stream is 4 bytes smaller than SaveGameGetSize because of GetActionManSize's +4 quirk
        assert_eq!(full_writer.len() + 4, expected_size);

        let mut loaded = AiEntityCombat::new(1);
        let mut read_human = Vec::new();
        let mut read_prog = Vec::new();
        let mut full_reader = SaveReader::new(full_writer.as_slice());
        assert!(loaded.save_game_load(
            &mut full_reader,
            &resolver,
            |r| {
                let Some(b) = r.read_bytes(human_blob.len()) else {
                    return false;
                };
                read_human.extend_from_slice(b);
                true
            },
            |r| {
                let Some(b) = r.read_bytes(program_blob.len()) else {
                    return false;
                };
                read_prog.extend_from_slice(b);
                true
            }
        ));
        assert_eq!(read_human, human_blob);
        assert_eq!(read_prog, program_blob);
        assert_eq!(loaded.action_manager.jobs, ent.action_manager.jobs);
        assert_eq!(
            loaded.action_manager.modifiers,
            ent.action_manager.modifiers
        );
        assert_eq!(loaded.action_manager.idles, ent.action_manager.idles);

        // Unsaved action type (e.g. CarJump) in stream causes LoadActionMan to clear actions & return true
        ent.action_manager.jobs.push(AiAction {
            action_type: AIACTION_CARJUMP,
            uid: 99,
            job_uid: 0,
            parent_id: 0,
            time: 0,
            params_size: 0x10,
            flags: 0,
            result: 0,
            params: AiActionParams::CarJump {
                flags: 1,
                check_time: 0,
            },
        });
        let mut w_bad = SaveWriter::new();
        assert!(ent.save_action_man(&mut w_bad, &resolver));
        assert!(loaded.load_action_man(&mut SaveReader::new(w_bad.as_slice()), &resolver));
        assert!(loaded.action_manager.jobs.is_empty());
        assert!(loaded.action_manager.modifiers.is_empty());
        assert!(loaded.action_manager.idles.is_empty());
    }

    #[test]
    fn test_savegame_load_atomic_rollback_and_caps() {
        let resolver = MockResolver::default();
        let mut ent = AiEntityCombat::new(7);
        ent.ai_state = ENTITY_STATE_FIGHT;
        ent.character.morale_bonus = 0.77;

        // Wrong version rejects without mutating `ent`
        let mut bad_ver = SaveWriter::new();
        bad_ver.write_i32(99);
        assert!(!ent.save_game_load(
            &mut SaveReader::new(bad_ver.as_slice()),
            &resolver,
            |_| true,
            |_| true
        ));
        assert_eq!(ent.ai_state, ENTITY_STATE_FIGHT);
        assert_eq!(ent.character.morale_bonus, 0.77);

        // Excessive log count triggers cap without allocating or mutating
        let mut huge_logs = SaveWriter::new();
        huge_logs.write_u32((MAX_DESERIALIZED_LOGS as u32) + 1);
        assert!(!ent.load_logs(&mut SaveReader::new(huge_logs.as_slice()), &resolver));

        // Truncated character stream leaves character intact
        assert!(!ent.load_character(&mut SaveReader::new(&[0u8; 8])));
        assert_eq!(ent.character.morale_bonus, 0.77);
    }

    #[test]
    fn test_fire_metrics_and_fire_areas_and_nan_guards() {
        let mut ent = AiEntityCombat::new(1);
        ent.world_pos = Vec3::new(0.0, 0.0, 5.0);
        ent.weapon_max_range = 3.5;
        ent.weapon_rozptyl = 10.0;

        let mut area = AiFireArea::default();
        ent.get_fire_metrics(&mut area);
        assert_eq!(area.range, 3.5);
        assert_eq!(area.cos_far, 0.0);
        assert_eq!(area.cos_near, 0.0);

        ent.weapon_max_range = 40.0;
        ent.get_fire_metrics(&mut area);
        assert_eq!(area.range, 40.0);
        assert!((area.cos_far - (10.0 * 0.0008 / PI + 0.17).cos()).abs() < 1e-6);
        assert!((area.cos_near - (10.0 * 0.0016 / PI + 0.17).cos()).abs() < 1e-6);

        // Entity standing directly along shooter -> target line at distance 5 (< 10 clamps cosines)
        assert!(ent.is_in_entity_fire_area(Vec3::ZERO, Vec3::new(0.0, 0.0, 20.0), &mut area));
        assert!((area.cos_far - 0.86).abs() < 1e-6);
        assert!((area.cos_near - 0.94).abs() < 1e-6);
        assert!(area.cos_dot > 0.99);

        // Player with no weapon gets range 1.5 and 0 cosines
        let unarmed_player = PlayerFireView {
            actor_id: 2,
            world_pos: Vec3::ZERO,
            world_dir: Vec3::new(0.0, 0.0, 1.0),
            weapon_model_dir: None,
            right_hand_weapon: None,
            strike_time: 0,
            is_aimed: false,
        };
        let mut p_area = AiFireArea::default();
        AiEntityCombat::get_player_fire_metrics(&unarmed_player, &mut p_area);
        assert_eq!(p_area.range, 1.5);
        assert_eq!(p_area.cos_far, 0.0);
        assert!(!ent.is_in_player_fire_area(&unarmed_player, &mut p_area));

        // Armed player aiming straight at entity
        let armed_player = PlayerFireView {
            actor_id: 2,
            world_pos: Vec3::ZERO,
            world_dir: Vec3::new(0.0, 0.0, 1.0),
            weapon_model_dir: Some(Vec3::new(0.0, 0.0, 1.0)),
            right_hand_weapon: Some((50.0, 5.0)),
            strike_time: 1000,
            is_aimed: true,
        };
        AiEntityCombat::get_player_fire_metrics(&armed_player, &mut p_area);
        assert!(ent.is_in_player_fire_area(&armed_player, &mut p_area));
        assert!(p_area.cos_dot > 0.99);

        // NaN inputs fail safely without panicking
        assert!(!ent.is_in_entity_fire_area(
            Vec3::new(f32::NAN, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 10.0),
            &mut area
        ));
    }

    #[test]
    fn test_get_target_beware_cross_fire_hearing_and_danger() {
        let mut ally = AiEntityCombat::new(10);
        ally.world_pos = Vec3::new(0.0, 0.0, 5.0);
        ally.logs.logs.push(AiCharacterLog {
            character: Some(20),
            relation: LOGREL_FRIEND,
            contact_time: 100,
            shot_time: 900,
            ..AiCharacterLog::default()
        });

        let mut world = MockWorld::default();
        world.actors.insert(
            20,
            CrossFireActor::Entity(EntityFireView {
                actor_id: 20,
                world_pos: Vec3::ZERO,
                target_world_pos: Some(Vec3::new(0.0, 0.0, 30.0)),
                weapon_max_range: 40.0,
                weapon_rozptyl: 5.0,
                strike_time: 950,
                is_aimed: true,
            }),
        );

        ally.beware_cross_fire(1000, &world);
        assert_ne!(ally.ai_state_flags & AISTATEF_IN_FIRE_AREA, 0);
        assert_eq!(ally.action_manager.jobs.len(), 1);
        assert_eq!(
            ally.action_manager.jobs[0].action_type,
            AIACTION_STRAFEBEWARE
        );
        // Cooldown prevents re-checking before time + 500
        assert_eq!(ally.beware_time, 1500);

        // GetTarget checks base job and falls back to modifier/idle FIRE action
        let mut shooter = AiEntityCombat::new(20);
        assert_eq!(shooter.get_target(), None);
        shooter.action_manager.add_job(AiAction {
            action_type: AIACTION_MOVE,
            uid: 1,
            job_uid: 0,
            parent_id: 0,
            time: 0,
            params_size: 0x20,
            flags: 0,
            result: 0,
            params: AiActionParams::Move {
                pos: Vec3::ZERO,
                mode: 0,
                way_mode: 3,
                flags: 0,
                dist: 1.0,
            },
        });
        shooter.action_manager.add_modifier(AiAction {
            action_type: AIACTION_FIRE,
            uid: 2,
            job_uid: 1,
            parent_id: 1,
            time: 0,
            params_size: 0xc,
            flags: 0,
            result: 0,
            params: AiActionParams::Fire {
                dist: 20.0,
                flags: 0,
                target: Some(10),
            },
        });
        assert_eq!(shooter.get_target(), Some(10));

        // IsInDanger detects combat jobs targeting `ally`
        assert!(!ally.is_in_danger(&[&shooter])); // FIRE is in modifiers, IsInDanger checks GetJob (jobs vec)
        shooter.action_manager.add_job(AiAction {
            action_type: AIACTION_NORMALFIGHT,
            uid: 3,
            job_uid: 0,
            parent_id: 0,
            time: 0,
            params_size: 0x58,
            flags: 0,
            result: 0,
            params: AiActionParams::NormalFight {
                pos: Vec3::ZERO,
                last_pos: Vec3::ZERO,
                last_dir: Vec3::ZERO,
                path_range: 5.0,
                path_time: 0,
                last_pos_time: 0,
                sense_time: 0,
                turn_time: 0,
                state: 1,
                way_mode: 3,
                path_mode: 0,
                unknown_44: 0,
                unknown_48: 0,
                target: Some(10),
                aim_frame: None,
            },
        });
        assert!(ally.is_in_danger(&[&shooter]));

        // isHearedShooting checks ARENA_SOUND_SHOT with overflow-safe u64 addition
        ally.sensors.sound[3] = AiSoundContact {
            pos: Vec3::ZERO,
            time: u32::MAX - 10,
            id: ARENA_SOUND_SHOT,
            act: Some(20),
            level: 0.9,
            level_change: 0.0,
        };
        assert!(ally.is_heared_shooting(u32::MAX, 50));
        assert!(!ally.is_heared_shooting(u32::MAX, 5));
    }

    #[test]
    fn test_cutscene_block_wake_and_add_blocked_con() {
        let mut ent = AiEntityCombat::new(5);
        ent.ai_state = ENTITY_STATE_FIGHT;
        ent.crouched = true;
        ent.pose_rotated = true;
        ent.blob_log_count = 4;
        ent.shadow = 99;
        ent.talkman.slots[0].flags = TALKF_SAID;

        let blk = ent.sedni_na_prdel_a_sleduj_kino(true);
        assert!(blk.breathed);
        assert!(blk.hid_frame);
        assert!(blk.removed_shadow);
        assert!(blk.stopped_voice);
        assert_eq!(ent.ai_state, ENTITY_STATE_FIGHT + ENTITY_STATE_BLOCKED);
        assert!(!ent.frame_on);
        assert_eq!(ent.shadow, 0);
        assert!(!ent.voice_on);
        assert_ne!(ent.script_flags & ESCRIPTF_HIDDEN, 0);

        let wake = ent.vzbud_se_uz_sou_titulky(true);
        assert!(wake.unhid_frame);
        assert!(wake.added_shadow);
        assert!(wake.reset_after_block);
        assert_eq!(ent.ai_state, ENTITY_STATE_FIGHT);
        assert!(ent.frame_on);
        assert_ne!(ent.shadow, 0);
        assert_eq!(ent.script_flags & ESCRIPTF_HIDDEN, 0);
        assert!(!ent.crouched);
        assert!(!ent.pose_rotated);
        assert_eq!(ent.blob_log_count, 0);
        assert_eq!(ent.talkman.slots[0].flags & TALKF_SAID, 0);

        // AddBlockedCon deduplicates whole-node blocks by `node` and edge blocks by `(node, blocked_node, conn)`
        ent.add_blocked_con(BlockedCon {
            node: 7,
            blocked_node: 0,
            conn: BLOCKED_CON_NODE,
            time: 100,
        });
        ent.add_blocked_con(BlockedCon {
            node: 7,
            blocked_node: 99,
            conn: BLOCKED_CON_NODE,
            time: 200,
        });
        assert_eq!(ent.blocked_cons.len(), 1);

        ent.add_blocked_con(BlockedCon {
            node: 7,
            blocked_node: 8,
            conn: 1,
            time: 300,
        });
        ent.add_blocked_con(BlockedCon {
            node: 7,
            blocked_node: 8,
            conn: 1,
            time: 400,
        });
        ent.add_blocked_con(BlockedCon {
            node: 7,
            blocked_node: 8,
            conn: 2,
            time: 500,
        });
        assert_eq!(ent.blocked_cons.len(), 3);
    }

    #[test]
    fn test_get_action_size_all_known_variants() {
        assert_eq!(AiEntityCombat::get_action_size(AIACTION_MOVE), 0x1c);
        assert_eq!(AiEntityCombat::get_action_size(AIACTION_FOLLOW), 0x2c);
        assert_eq!(AiEntityCombat::get_action_size(AIACTION_POSETO), 0x20);
        assert_eq!(AiEntityCombat::get_action_size(AIACTION_TURNTO), 0x20);
        assert_eq!(AiEntityCombat::get_action_size(AIACTION_FIRE), 0x28);
        assert_eq!(AiEntityCombat::get_action_size(AIACTION_OPENDOOR), 0x20);
        assert_eq!(AiEntityCombat::get_action_size(AIACTION_FOLLOWLINK), 0x4c);
        assert_eq!(AiEntityCombat::get_action_size(AIACTION_BLOCKEDWAY), 8);
        assert_eq!(AiEntityCombat::get_action_size(AIACTION_RUNAWAYDIST), 0x38);
        assert_eq!(AiEntityCombat::get_action_size(AIACTION_SIDELOOK), 0x18);
        assert_eq!(AiEntityCombat::get_action_size(AIACTION_BACKLOOK), 0x20);
        assert_eq!(AiEntityCombat::get_action_size(AIACTION_UNLINK), 4);
        assert_eq!(AiEntityCombat::get_action_size(AIACTION_RUNCLOSERTO), 0x3c);
        assert_eq!(AiEntityCombat::get_action_size(AIACTION_LOOKAROUND), 0xc);
        assert_eq!(AiEntityCombat::get_action_size(AIACTION_FREEZE), 4);
        assert_eq!(AiEntityCombat::get_action_size(AIACTION_CLOSEDOOR), 0x20);
        assert_eq!(AiEntityCombat::get_action_size(AIACTION_STEPAWAY), 0x14);
        assert_eq!(AiEntityCombat::get_action_size(AIACTION_STRAFE), 0x1c);
        assert_eq!(AiEntityCombat::get_action_size(AIACTION_JUMP), 4);
        assert_eq!(
            AiEntityCombat::get_action_size(AIACTION_CORNERTAKEPOS),
            0x40
        );
        assert_eq!(AiEntityCombat::get_action_size(AIACTION_CORNERLOOK), 0x10);
        assert_eq!(
            AiEntityCombat::get_action_size(AIACTION_CORNERCOVERFIRE),
            0x10
        );
        assert_eq!(AiEntityCombat::get_action_size(AIACTION_CORNERFIRE), 0x10);
        assert_eq!(AiEntityCombat::get_action_size(AIACTION_CORNERFIGHT), 0x48);
        assert_eq!(AiEntityCombat::get_action_size(AIACTION_CROUCHFIGHT), 0x40);
        assert_eq!(AiEntityCombat::get_action_size(AIACTION_NORMALFIGHT), 0x50);
        assert_eq!(
            AiEntityCombat::get_action_size(AIACTION_BARRICADEFIGHT),
            0x1c
        );
        assert_eq!(AiEntityCombat::get_action_size(AIACTION_FOLLOWINRAIL), 0x14);
        assert_eq!(AiEntityCombat::get_action_size(AIACTION_SEARCH), 0x30);
        assert_eq!(AiEntityCombat::get_action_size(AIACTION_KICKDRIVER), 0x24);
        assert_eq!(AiEntityCombat::get_action_size(AIACTION_STRAFEHIM), 0xc);
        assert_eq!(AiEntityCombat::get_action_size(AIACTION_STRAFEBEWARE), 0x30);
        assert_eq!(AiEntityCombat::get_action_size(AIACTION_CARJUMP), 0);
        assert_eq!(AiEntityCombat::get_action_size(999), 0);
    }
}
