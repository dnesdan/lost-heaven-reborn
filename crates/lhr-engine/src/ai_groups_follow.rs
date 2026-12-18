#![forbid(unsafe_code)]
//! Port of `ai_group`, `ai_groups`, and `ai_follow_manager` (`Game.exe`, 38 functions)
//! from `mafia-re` (`game/ai/jp_ai_groups.cpp`, `jp_ai_groups.h`, `jp_ai_main.h`).
//!
//! Covers:
//! - `ai_group` (12 functions): `AddCar`, `Add`, `Del`, `GetSniff`, `UnderAttack`,
//!   `ProcessEvents`, `GetCarClosestAndUsable`, `~ai_group`, `canReceive`, `canCast`,
//!   `operator=`, and scalar deleting destructor.
//! - `ai_groups` (11 functions): `LockUntil`, `NewGroup`, `GetGroup`, `Destroy`, `Tick`,
//!   `GetSize`, `Save`, `Load`, `InvalidateActor`, `hasCarGroup`, and `~ai_groups`.
//! - `ai_follow_manager` (15 functions): `DelFollower`, `AddFollower` (2 overloads),
//!   `Update`, `Destroy`, `CanFolloshipFollow`, `GetCarSeat`, `Invalidate`, `Event`,
//!   `mustEnter`, `mustLeave`, `GetSize`, `Save`, `Load`, and `~ai_follow_manager`.

use std::collections::BTreeMap;
use std::fmt;
use std::ops::Sub;

// ============================================================================
// Constants (exact Game.exe / mafia-re values)
// ============================================================================

/// Fixed name record length in saved game buffers (`AIGROUPS_NAME_LEN`, `jp_ai_groups.h`).
pub const AIGROUPS_NAME_LEN: usize = 0x20;

/// Event type queued by `ai_group::UnderAttack` (`AIGROUPEVENT_UNDER_ATTACK`).
pub const AIGROUPEVENT_UNDER_ATTACK: i32 = 1;

/// `ai_group_member::role` values (`GROUPADD_*`, `jp_ai_entity.h`).
pub const GROUPADD_BOTH: u32 = 0;
pub const GROUPADD_RECEIVE: u32 = 1;
pub const GROUPADD_CAST: u32 = 2;

/// Entity event IDs dispatched by `ai_group` (`jp_ai_entity.h`).
pub const ENTITY_EVENT_UNDER_ATTACK: u32 = 0x1;
pub const ENTITY_EVENT_SNIFF: u32 = 0xb;

/// Actor type codes (`C_actor.h`).
pub const ACTOR_PLAYER: i32 = 2;
pub const ACTOR_CAR: i32 = 4;
pub const ACTOR_RAILWAY: i32 = 8;
pub const ACTOR_ENTITY: i32 = 0x1b;

/// Actor activation states (`C_actor.h`).
pub const ACTSTATE_ACTIVE: i32 = 0;
pub const ACTSTATE_INACTIVE: i32 = 1;
pub const ACTSTATE_NONE: i32 = 2;

/// Car death fade threshold below which `GetCarClosestAndUsable` accepts a car (`C_car.h`).
pub const CAR_DEATH_FADE_PARTY: u32 = 0x29a;

/// Car usability check flags (`C_car.h`).
pub const CARUSABLE_ORDER: u32 = 0x1;
pub const CARUSABLE_WHEELS: u32 = 0x2;
pub const CARUSABLE_SIDES: u32 = 0x4;

/// AI action types checked by `ai_follow_manager::Update` (`jp_ai_entity.h`).
pub const AIACTION_FOLLOW: u32 = 0x1;
pub const AIACTION_FIRE: u32 = 0x6;

/// `ai_follow_group::state` values (`FOLLOWSTATE_*`, `jp_ai_groups.h`).
pub const FOLLOWSTATE_GET_IN: i32 = 0;
pub const FOLLOWSTATE_GET_OUT: i32 = 1;
pub const FOLLOWSTATE_DRIVE: i32 = 2;
pub const FOLLOWSTATE_RIDE: i32 = 3;
pub const FOLLOWSTATE_STOP: i32 = 4;
pub const FOLLOWSTATE_WITH_LEADER: i32 = 5;

/// `ai_follow_group::flags` bits (`FOLLOWF_*`, `jp_ai_groups.h`).
pub const FOLLOWF_HAS_POS: u32 = 0x1;
pub const FOLLOWF_DRIVE_DONE: u32 = 0x10;
pub const FOLLOWF_MUSTLEAVE: u32 = 0x20;

/// `C_sledovacka::E_STATUS` values (`C_sledovacka.h`).
pub const SLED_STATUS_ACTIVE: u32 = 0;
pub const SLED_STATUS_DONE: u32 = 1;
pub const SLED_STATUS_FAILED: u32 = 2;
pub const SLED_STATUS_DRIVER_DEAD: u32 = 3;
pub const SLED_STATUS_NO_ENERGY: u32 = 4;

/// `ai_follow_manager::Event` codes (`jp_ai_groups.cpp`).
pub const FOLLOW_EVENT_DEL_FOLLOWER: u32 = 2;
pub const FOLLOW_EVENT_PASSENGER_ACTION: u32 = 3;
pub const FOLLOW_EVENT_LEADER_ACTION: u32 = 4;

/// Sentinel value for `ai_groups::unlock_time` meaning no control lock is active (`-1` as `u32`).
pub const UNLOCK_TIME_NONE: u32 = u32::MAX;

/// Delay (ms) before an under-attack event is broadcast to the group (`ai_group::UnderAttack`).
pub const UNDER_ATTACK_EVENT_DELAY_MS: u32 = 1000;

/// Squared search radius (50 m)^2 for `ai_group::GetCarClosestAndUsable`.
pub const CAR_SEARCH_MAX_DIST_SQ: f32 = 50.0 * 50.0;

/// Squared despawn distance (150 m)^2 for free actors in `ai_groups::Tick`.
pub const FREE_ACTOR_DESPAWN_DIST_SQ: f32 = 150.0 * 150.0;

/// Interval (ms) between follower action checks in `ai_follow_manager::Update`.
pub const FOLLOW_CHECK_INTERVAL_MS: u32 = 2000;

/// Drive time offset (ms) recorded when starting a follow car drive (`ai_follow_manager::Update`).
pub const FOLLOW_DRIVE_TIME_OFFSET_MS: u32 = 6000;

/// Stop duration (ms) when leader triggers event 4 while driving (`ai_follow_manager::Event`).
pub const FOLLOW_STOP_DURATION_MS: u32 = 7000;

/// Placeholder name written for a null car in `ai_follow_manager::Save`.
pub const NONE_ACTOR_NAME: &str = "<NONE>";

/// Defensive upper bounds for untrusted save-game deserialization.
pub const MAX_SERIALIZED_GROUPS: usize = 65_536;
pub const MAX_SERIALIZED_ITEMS_PER_GROUP: usize = 65_536;
pub const MAX_SERIALIZED_FREE_ACTORS: usize = 65_536;

/// Minimum serialized size of a single `ai_group` record (4 header ints + 3 vector counts = 28 B).
const MIN_AI_GROUP_RECORD_BYTES: usize = 0x14 + 4 + 4;
/// Minimum serialized size of a single `ai_follow_group` record (count + 32B fields + leader + car = 100 B).
const MIN_FOLLOW_GROUP_RECORD_BYTES: usize = 4 + 3 * AIGROUPS_NAME_LEN;

// ============================================================================
// Core Value Types
// ============================================================================

/// Opaque handle identifying a game actor (`C_actor*` / `C_entity*` / `C_car*`).
pub type ActorId = u32;

/// 3D vector matching `S_vector` (`x`, `y`, `z`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    #[inline]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    #[inline]
    pub const fn zero() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }
    }

    #[inline]
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    #[inline]
    pub fn length_sq(self) -> f32 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }
}

impl Sub for Vec3 {
    type Output = Self;

    #[inline]
    fn sub(self, rhs: Self) -> Self {
        Self {
            x: self.x - rhs.x,
            y: self.y - rhs.y,
            z: self.z - rhs.z,
        }
    }
}

/// Smell-contact payload created by `ai_group::GetSniff` (`ai_blob`, `jp_ai_groups.cpp:65`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AiBlob {
    pub pos: Vec3,
    pub dir: Vec3,
    pub time: u32,
    pub flags: u32,
    pub actor: ActorId,
}

/// Errors returned by binary save/load routines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiSerializeError {
    UnexpectedEof,
    CountExceedsCap {
        field: &'static str,
        count: usize,
        cap: usize,
    },
    SizeOverflow,
    NonFiniteFloat,
}

impl fmt::Display for AiSerializeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEof => write!(f, "unexpected end of serialized buffer"),
            Self::CountExceedsCap { field, count, cap } => {
                write!(f, "serialized {field} count {count} exceeds cap {cap}")
            }
            Self::SizeOverflow => write!(f, "serialized byte size overflow"),
            Self::NonFiniteFloat => write!(f, "serialized float is not finite"),
        }
    }
}

impl std::error::Error for AiSerializeError {}

// ============================================================================
// Binary Serialization Helpers (MemWrite / MemRead)
// ============================================================================

/// Safe byte-cursor reader mirroring `MemRead(void **buf, void *dst, count, size)`.
struct ByteReader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> ByteReader<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }

    fn position(&self) -> usize {
        self.pos
    }

    fn read_bytes(&mut self, len: usize) -> Result<&'a [u8], AiSerializeError> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or(AiSerializeError::UnexpectedEof)?;
        if end > self.buf.len() {
            return Err(AiSerializeError::UnexpectedEof);
        }
        let slice = &self.buf[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn read_u32(&mut self) -> Result<u32, AiSerializeError> {
        let b = self.read_bytes(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_i32(&mut self) -> Result<i32, AiSerializeError> {
        let b = self.read_bytes(4)?;
        Ok(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_f32(&mut self) -> Result<f32, AiSerializeError> {
        let b = self.read_bytes(4)?;
        let val = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        if !val.is_finite() {
            return Err(AiSerializeError::NonFiniteFloat);
        }
        Ok(val)
    }

    fn read_vec3(&mut self) -> Result<Vec3, AiSerializeError> {
        let x = self.read_f32()?;
        let y = self.read_f32()?;
        let z = self.read_f32()?;
        let v = Vec3::new(x, y, z);
        if !v.is_finite() {
            return Err(AiSerializeError::NonFiniteFloat);
        }
        Ok(v)
    }

    fn read_fixed_name(&mut self) -> Result<String, AiSerializeError> {
        let raw = self.read_bytes(AIGROUPS_NAME_LEN)?;
        let nul_pos = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
        Ok(String::from_utf8_lossy(&raw[..nul_pos]).into_owned())
    }
}

/// Write a fixed-size null-terminated 32-byte name field safely on a UTF-8 char boundary.
fn write_fixed_name(out: &mut Vec<u8>, name: &str) {
    let max_content = AIGROUPS_NAME_LEN - 1;
    let mut end = name.len().min(max_content);
    while end > 0 && !name.is_char_boundary(end) {
        end -= 1;
    }
    let bytes = &name.as_bytes()[..end];
    out.extend_from_slice(bytes);
    let pad = AIGROUPS_NAME_LEN - bytes.len();
    out.resize(out.len() + pad, 0);
}

/// Pre-check serialized collection count against an upper cap and remaining bytes
/// before calling `Vec::with_capacity`.
fn validate_count_for_alloc(
    field: &'static str,
    count: usize,
    cap: usize,
    min_item_bytes: usize,
    remaining: usize,
) -> Result<usize, AiSerializeError> {
    if count > cap {
        return Err(AiSerializeError::CountExceedsCap { field, count, cap });
    }
    let required = count
        .checked_mul(min_item_bytes)
        .ok_or(AiSerializeError::UnexpectedEof)?;
    if required > remaining {
        return Err(AiSerializeError::UnexpectedEof);
    }
    Ok(count)
}

// ============================================================================
// World / Host Interface
// ============================================================================

/// Events delivered to entities by `ai_group::GetSniff` and `ai_group::ProcessEvents`.
#[derive(Debug, Clone, PartialEq)]
pub enum DeliveredEntityEvent {
    Sniff {
        entity: ActorId,
        blob: AiBlob,
    },
    UnderAttack {
        entity: ActorId,
        attacker: ActorId,
        damage: f32,
    },
}

/// Car chase / move-to action recorded in `C_sledovacka`.
#[derive(Debug, Clone, PartialEq)]
pub enum SledCarOrder {
    Hunt {
        target: Option<ActorId>,
        flags: u32,
        time: u32,
        pos: Vec3,
        factor: f32,
    },
    MoveTo {
        pos: Vec3,
        backwards: bool,
        stop: bool,
        flags: u32,
    },
}

/// Active `C_sledovacka` entry tracked for a car in [`AiWorldState`].
#[derive(Debug, Clone, PartialEq)]
pub struct SledCarState {
    pub order: SledCarOrder,
    pub status: u32,
}

/// Host world abstraction providing the mission, actor, car, and `C_sledovacka`
/// operations invoked by `ai_group`, `ai_groups`, and `ai_follow_manager`.
pub trait AiWorld {
    fn game_time(&self) -> u32;
    fn active_camera_world_pos(&self) -> Vec3;
    fn unlock_player_controls(&mut self);

    fn actor_type(&self, actor: ActorId) -> Option<i32>;
    fn actor_name(&self, actor: ActorId) -> Option<&str>;
    fn find_actor_by_name(&self, name: &str) -> Option<ActorId>;
    fn actor_world_pos(&self, actor: ActorId) -> Vec3;
    fn actor_world_dir(&self, actor: ActorId) -> Vec3;
    fn actor_set_frame_on(&mut self, actor: ActorId, on: bool);
    fn actor_update(&mut self, actor: ActorId, dt: u32);
    fn actor_set_act_state(&mut self, actor: ActorId, state: i32);

    fn entity_is_alive(&self, entity: ActorId) -> bool;
    fn entity_set_group_id(&mut self, entity: ActorId, group_id: i32);
    fn entity_get_group_position(&self, entity: ActorId, actor: ActorId) -> Option<Vec3>;
    fn entity_is_in_danger(&self, entity: ActorId) -> bool;
    fn entity_has_action(&self, entity: ActorId, action_type: u32, only_jobs: bool) -> bool;
    fn send_entity_sniff_event(&mut self, entity: ActorId, blob: AiBlob);
    fn send_entity_under_attack_event(&mut self, entity: ActorId, attacker: ActorId, damage: f32);

    fn human_car(&self, human: ActorId) -> Option<ActorId>;
    fn human_using_car(&self, human: ActorId) -> Option<ActorId>;

    fn car_death_fade_time(&self, car: ActorId) -> u32;
    fn car_speed(&self, car: ActorId) -> f32;
    fn car_is_usable(&self, car: ActorId, flags: u32) -> bool;
    fn car_is_traffic_car(&self, car: ActorId) -> bool;
    fn car_upper_coll_on(&self, car: ActorId) -> bool;
    fn car_set_dynamic_colls_on(&mut self, car: ActorId, dynamic_on: bool, upper_on: bool);
    fn car_seat_count(&self, car: ActorId) -> usize;
    fn car_seat_owner(&self, car: ActorId, seat: usize) -> Option<ActorId>;
    fn railway_num_wagons(&self, rail: ActorId) -> i32;
    fn railway_entry_count(&self, rail: ActorId) -> i32;

    fn active_actors(&self) -> &[ActorId];
    fn inactive_actors(&self) -> &[ActorId];
    fn parking_cars(&self) -> &[ActorId];
    fn sebrali_mi_kaaaru_svine(&mut self, car: ActorId) -> Option<ActorId>;

    fn sled_add_car_hunt(
        &mut self,
        car: ActorId,
        target: Option<ActorId>,
        flags: u32,
        time: u32,
        pos: Vec3,
        factor: f32,
    );
    fn sled_add_car_move_to(
        &mut self,
        car: ActorId,
        pos: Vec3,
        backwards: bool,
        stop: bool,
        flags: u32,
    );
    fn sled_remove_car(&mut self, car: ActorId);
    fn sled_action_status(&self, car: ActorId) -> u32;
}

/// Complete concrete actor record for [`AiWorldState`].
#[derive(Debug, Clone, PartialEq)]
pub struct ActorRecord {
    pub id: ActorId,
    pub name: String,
    pub actor_type: i32,
    pub act_state: i32,
    pub alive: bool,
    pub frame_on: bool,
    pub world_pos: Vec3,
    pub world_dir: Vec3,
    pub update_calls: Vec<u32>,
    pub group_id: i32,
    pub in_danger: bool,
    pub actions: Vec<u32>,
    pub car: Option<ActorId>,
    pub using_car: Option<ActorId>,
    pub speed: f32,
    pub death_fade_time: u32,
    pub usable_flags: u32,
    pub traffic_car: bool,
    pub dynamic_colls_on: bool,
    pub upper_coll_on: bool,
    pub seat_owners: Vec<Option<ActorId>>,
    pub railway_num_wagons: i32,
    pub railway_entry_count: i32,
}

impl ActorRecord {
    pub fn new_entity(id: ActorId, name: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
            actor_type: ACTOR_ENTITY,
            act_state: ACTSTATE_ACTIVE,
            alive: true,
            frame_on: true,
            world_pos: Vec3::zero(),
            world_dir: Vec3::new(0.0, 0.0, 1.0),
            update_calls: Vec::new(),
            group_id: 0,
            in_danger: false,
            actions: vec![AIACTION_FOLLOW],
            car: None,
            using_car: None,
            speed: 0.0,
            death_fade_time: 0,
            usable_flags: 0,
            traffic_car: false,
            dynamic_colls_on: false,
            upper_coll_on: false,
            seat_owners: Vec::new(),
            railway_num_wagons: 0,
            railway_entry_count: 0,
        }
    }

    pub fn new_player(id: ActorId, name: impl Into<String>) -> Self {
        let mut r = Self::new_entity(id, name);
        r.actor_type = ACTOR_PLAYER;
        r.actions.clear();
        r
    }

    pub fn new_car(id: ActorId, name: impl Into<String>, seats: usize) -> Self {
        Self {
            id,
            name: name.into(),
            actor_type: ACTOR_CAR,
            act_state: ACTSTATE_ACTIVE,
            alive: true,
            frame_on: true,
            world_pos: Vec3::zero(),
            world_dir: Vec3::new(0.0, 0.0, 1.0),
            update_calls: Vec::new(),
            group_id: 0,
            in_danger: false,
            actions: Vec::new(),
            car: None,
            using_car: None,
            speed: 0.0,
            death_fade_time: 0,
            usable_flags: CARUSABLE_ORDER | CARUSABLE_WHEELS | CARUSABLE_SIDES,
            traffic_car: false,
            dynamic_colls_on: true,
            upper_coll_on: true,
            seat_owners: vec![None; seats],
            railway_num_wagons: 0,
            railway_entry_count: 0,
        }
    }

    pub fn new_railway(
        id: ActorId,
        name: impl Into<String>,
        num_wagons: i32,
        entry_count: i32,
    ) -> Self {
        let mut r = Self::new_car(id, name, 0);
        r.actor_type = ACTOR_RAILWAY;
        r.railway_num_wagons = num_wagons;
        r.railway_entry_count = entry_count;
        r
    }
}

/// Self-contained world state implementing [`AiWorld`].
#[derive(Debug, Clone, Default)]
pub struct AiWorldState {
    pub game_time: u32,
    pub active_camera_pos: Vec3,
    pub player_controls_locked: bool,
    pub actors: BTreeMap<ActorId, ActorRecord>,
    pub active_actors: Vec<ActorId>,
    pub inactive_actors: Vec<ActorId>,
    pub parking_cars: Vec<ActorId>,
    pub group_positions: BTreeMap<(ActorId, ActorId), Vec3>,
    pub delivered_events: Vec<DeliveredEntityEvent>,
    pub sled_cars: BTreeMap<ActorId, SledCarState>,
    pub sled_removed_cars: Vec<ActorId>,
    pub traffic_car_conversions: BTreeMap<ActorId, Option<ActorId>>,
    pub traffic_car_converted_calls: Vec<ActorId>,
}

impl AiWorldState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert_actor(&mut self, record: ActorRecord) -> ActorId {
        let id = record.id;
        self.actors.insert(id, record);
        id
    }
}

impl AiWorld for AiWorldState {
    fn game_time(&self) -> u32 {
        self.game_time
    }

    fn active_camera_world_pos(&self) -> Vec3 {
        self.active_camera_pos
    }

    fn unlock_player_controls(&mut self) {
        self.player_controls_locked = false;
    }

    fn actor_type(&self, actor: ActorId) -> Option<i32> {
        self.actors.get(&actor).map(|a| a.actor_type)
    }

    fn actor_name(&self, actor: ActorId) -> Option<&str> {
        self.actors.get(&actor).map(|a| a.name.as_str())
    }

    fn find_actor_by_name(&self, name: &str) -> Option<ActorId> {
        self.actors.values().find(|a| a.name == name).map(|a| a.id)
    }

    fn actor_world_pos(&self, actor: ActorId) -> Vec3 {
        self.actors
            .get(&actor)
            .map(|a| a.world_pos)
            .unwrap_or_else(Vec3::zero)
    }

    fn actor_world_dir(&self, actor: ActorId) -> Vec3 {
        self.actors
            .get(&actor)
            .map(|a| a.world_dir)
            .unwrap_or_else(Vec3::zero)
    }

    fn actor_set_frame_on(&mut self, actor: ActorId, on: bool) {
        if let Some(a) = self.actors.get_mut(&actor) {
            a.frame_on = on;
        }
    }

    fn actor_update(&mut self, actor: ActorId, dt: u32) {
        if let Some(a) = self.actors.get_mut(&actor) {
            a.update_calls.push(dt);
        }
    }

    fn actor_set_act_state(&mut self, actor: ActorId, state: i32) {
        if let Some(a) = self.actors.get_mut(&actor) {
            a.act_state = state;
        }
    }

    fn entity_is_alive(&self, entity: ActorId) -> bool {
        self.actors.get(&entity).is_some_and(|a| a.alive)
    }

    fn entity_set_group_id(&mut self, entity: ActorId, group_id: i32) {
        if let Some(a) = self.actors.get_mut(&entity) {
            a.group_id = group_id;
        }
    }

    fn entity_get_group_position(&self, entity: ActorId, actor: ActorId) -> Option<Vec3> {
        self.group_positions.get(&(entity, actor)).copied()
    }

    fn entity_is_in_danger(&self, entity: ActorId) -> bool {
        self.actors.get(&entity).is_some_and(|a| a.in_danger)
    }

    fn entity_has_action(&self, entity: ActorId, action_type: u32, _only_jobs: bool) -> bool {
        self.actors
            .get(&entity)
            .is_some_and(|a| a.actions.contains(&action_type))
    }

    fn send_entity_sniff_event(&mut self, entity: ActorId, blob: AiBlob) {
        self.delivered_events
            .push(DeliveredEntityEvent::Sniff { entity, blob });
    }

    fn send_entity_under_attack_event(&mut self, entity: ActorId, attacker: ActorId, damage: f32) {
        self.delivered_events
            .push(DeliveredEntityEvent::UnderAttack {
                entity,
                attacker,
                damage,
            });
    }

    fn human_car(&self, human: ActorId) -> Option<ActorId> {
        self.actors.get(&human).and_then(|a| a.car)
    }

    fn human_using_car(&self, human: ActorId) -> Option<ActorId> {
        self.actors.get(&human).and_then(|a| a.using_car)
    }

    fn car_death_fade_time(&self, car: ActorId) -> u32 {
        self.actors
            .get(&car)
            .map(|a| a.death_fade_time)
            .unwrap_or(u32::MAX)
    }

    fn car_speed(&self, car: ActorId) -> f32 {
        self.actors
            .get(&car)
            .map(|a| a.speed)
            .unwrap_or(f32::INFINITY)
    }

    fn car_is_usable(&self, car: ActorId, flags: u32) -> bool {
        self.actors
            .get(&car)
            .is_some_and(|a| (a.usable_flags & flags) == flags)
    }

    fn car_is_traffic_car(&self, car: ActorId) -> bool {
        self.actors.get(&car).is_some_and(|a| a.traffic_car)
    }

    fn car_upper_coll_on(&self, car: ActorId) -> bool {
        self.actors.get(&car).is_some_and(|a| a.upper_coll_on)
    }

    fn car_set_dynamic_colls_on(&mut self, car: ActorId, dynamic_on: bool, upper_on: bool) {
        if let Some(a) = self.actors.get_mut(&car) {
            a.dynamic_colls_on = dynamic_on;
            a.upper_coll_on = upper_on;
        }
    }

    fn car_seat_count(&self, car: ActorId) -> usize {
        self.actors
            .get(&car)
            .map(|a| a.seat_owners.len())
            .unwrap_or(0)
    }

    fn car_seat_owner(&self, car: ActorId, seat: usize) -> Option<ActorId> {
        self.actors
            .get(&car)
            .and_then(|a| a.seat_owners.get(seat))
            .copied()
            .flatten()
    }

    fn railway_num_wagons(&self, rail: ActorId) -> i32 {
        self.actors
            .get(&rail)
            .map(|a| a.railway_num_wagons)
            .unwrap_or(0)
    }

    fn railway_entry_count(&self, rail: ActorId) -> i32 {
        self.actors
            .get(&rail)
            .map(|a| a.railway_entry_count)
            .unwrap_or(0)
    }

    fn active_actors(&self) -> &[ActorId] {
        &self.active_actors
    }

    fn inactive_actors(&self) -> &[ActorId] {
        &self.inactive_actors
    }

    fn parking_cars(&self) -> &[ActorId] {
        &self.parking_cars
    }

    fn sebrali_mi_kaaaru_svine(&mut self, car: ActorId) -> Option<ActorId> {
        self.traffic_car_converted_calls.push(car);
        if let Some(mapped) = self.traffic_car_conversions.get(&car) {
            *mapped
        } else {
            Some(car)
        }
    }

    fn sled_add_car_hunt(
        &mut self,
        car: ActorId,
        target: Option<ActorId>,
        flags: u32,
        time: u32,
        pos: Vec3,
        factor: f32,
    ) {
        self.sled_cars.insert(
            car,
            SledCarState {
                order: SledCarOrder::Hunt {
                    target,
                    flags,
                    time,
                    pos,
                    factor,
                },
                status: SLED_STATUS_ACTIVE,
            },
        );
    }

    fn sled_add_car_move_to(
        &mut self,
        car: ActorId,
        pos: Vec3,
        backwards: bool,
        stop: bool,
        flags: u32,
    ) {
        self.sled_cars.insert(
            car,
            SledCarState {
                order: SledCarOrder::MoveTo {
                    pos,
                    backwards,
                    stop,
                    flags,
                },
                status: SLED_STATUS_ACTIVE,
            },
        );
    }

    fn sled_remove_car(&mut self, car: ActorId) {
        self.sled_removed_cars.push(car);
        self.sled_cars.remove(&car);
    }

    fn sled_action_status(&self, car: ActorId) -> u32 {
        self.sled_cars
            .get(&car)
            .map(|s| s.status)
            .unwrap_or(SLED_STATUS_DONE)
    }
}

// ============================================================================
// ai_group (`jp_ai_groups.h`, `jp_ai_groups.cpp`)
// ============================================================================

/// A member of an `ai_group` (`ai_group_member`, 8 bytes in `Game.exe`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AiGroupMember {
    pub entity: ActorId,
    /// `GROUPADD_*` role: `0` = cast & receive, `1` (`GROUPADD_RECEIVE`) = receive only,
    /// `2` (`GROUPADD_CAST`) = cast only.
    pub role: i32,
}

/// A deferred event queued on an `ai_group` (`ai_group_event`, 0x14 bytes in `Game.exe`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AiGroupEvent {
    pub event_type: i32,
    pub time: u32,
    pub damage: f32,
    pub entity: ActorId,
    pub attacker: ActorId,
}

/// An AI group (`ai_group`, 0x60 bytes in `Game.exe`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AiGroup {
    pub id: i32,
    pub unknown_4: i32,
    pub unknown_8: i32,
    pub unknown_c: i32,
    pub members: Vec<AiGroupMember>,
    pub attackers: Vec<ActorId>,
    pub events: Vec<AiGroupEvent>,
    pub cars: Vec<ActorId>,
    pub car_factors: Vec<f32>,
}

impl AiGroup {
    pub fn new(id: i32) -> Self {
        Self {
            id,
            unknown_4: 0,
            unknown_8: 0,
            unknown_c: 0,
            members: Vec::new(),
            attackers: Vec::new(),
            events: Vec::new(),
            cars: Vec::new(),
            car_factors: Vec::new(),
        }
    }

    /// `ai_group::AddCar` (`0x00523390`, `jp_ai_groups.h:73`).
    pub fn add_car(&mut self, car: ActorId, factor: f32) {
        self.cars.push(car);
        self.car_factors.push(factor);
    }

    /// `ai_group::Add` (`0x005303d0`, `jp_ai_groups.cpp:27`).
    ///
    /// Adds `entity` with `role` if not already a member, clears pending events,
    /// and sets the entity's group ID to this group's ID.
    pub fn add<W: AiWorld>(&mut self, entity: ActorId, role: u32, world: &mut W) {
        if self.members.iter().any(|m| m.entity == entity) {
            return;
        }
        self.members.push(AiGroupMember {
            entity,
            role: role as i32,
        });
        self.events.clear();
        world.entity_set_group_id(entity, self.id);
    }

    /// `ai_group::Del` (`0x00530460`, `jp_ai_groups.cpp:44`).
    ///
    /// Removes `entity` from this group's members.
    pub fn del(&mut self, entity: ActorId) {
        self.members.retain(|m| m.entity != entity);
    }

    /// `ai_group::GetSniff` (`0x005304c0`, `jp_ai_groups.cpp:56`).
    ///
    /// If `entity` can receive group events, finds the first member with a group position
    /// for `actor`, builds an [`AiBlob`], and dispatches `ENTITY_EVENT_SNIFF` to `entity`.
    pub fn get_sniff<W: AiWorld>(
        &self,
        entity: ActorId,
        actor: ActorId,
        world: &mut W,
    ) -> Option<AiBlob> {
        if !self.can_receive(entity) {
            return None;
        }
        for member in &self.members {
            if let Some(pos) = world.entity_get_group_position(member.entity, actor) {
                let blob = AiBlob {
                    pos,
                    dir: world.actor_world_dir(actor),
                    time: world.game_time(),
                    flags: 0,
                    actor,
                };
                world.send_entity_sniff_event(entity, blob);
                return Some(blob);
            }
        }
        None
    }

    /// `ai_group::UnderAttack` (`0x005306c0`, `jp_ai_groups.cpp:80`).
    ///
    /// If `entity` can cast events, schedules an `AIGROUPEVENT_UNDER_ATTACK` event
    /// 1000 ms ahead of the current game time.
    pub fn under_attack<W: AiWorld>(
        &mut self,
        entity: ActorId,
        attacker: ActorId,
        damage: f32,
        world: &W,
    ) {
        if self.can_cast(entity) {
            self.events.push(AiGroupEvent {
                event_type: AIGROUPEVENT_UNDER_ATTACK,
                time: world
                    .game_time()
                    .saturating_add(UNDER_ATTACK_EVENT_DELAY_MS),
                damage,
                entity,
                attacker,
            });
        }
    }

    /// `ai_group::ProcessEvents` (`0x00530920`, `jp_ai_groups.cpp:97`).
    ///
    /// Walks queued events in reverse. Any event with `event.time <= time` is processed
    /// (if its entity is alive) and removed. Under-attack events notify all other receiving
    /// members once per unique attacker.
    pub fn process_events<W: AiWorld>(&mut self, time: u32, world: &mut W) {
        for i in (0..self.events.len()).rev() {
            if self.events[i].time <= time {
                let ev = self.events[i];
                if world.entity_is_alive(ev.entity) && ev.event_type == AIGROUPEVENT_UNDER_ATTACK {
                    let already_told = self.attackers.contains(&ev.attacker);
                    if !already_told {
                        for k in 0..self.members.len() {
                            let member_entity = self.members[k].entity;
                            if member_entity != ev.entity && self.can_receive(member_entity) {
                                world.send_entity_under_attack_event(
                                    member_entity,
                                    ev.attacker,
                                    ev.damage,
                                );
                            }
                        }
                        self.attackers.push(ev.attacker);
                    }
                }
                self.events.remove(i);
            }
        }
    }

    /// Helper mirroring `ai_group::GetCarFactor` (`jp_ai_groups.cpp:137`).
    pub fn get_car_factor(&self, car: ActorId) -> f32 {
        for (i, &c) in self.cars.iter().enumerate() {
            if c == car {
                if let Some(&factor) = self.car_factors.get(i) {
                    return factor;
                }
            }
        }
        1.0
    }

    /// `ai_group::GetCarClosestAndUsable` (`0x00530ad0`, `jp_ai_groups.cpp:152`).
    ///
    /// Finds the closest usable car within 50 m (`2500.0` squared):
    /// 1. Searches the group's own `cars` first (`speed <= 1.0`, `death_fade_time < 0x29a`).
    ///    If one is found, returns it directly.
    /// 2. Otherwise searches active actors (`ACTOR_CAR`, `speed <= 0.5`), inactive actors
    ///    (`ACTOR_CAR`), and parked traffic cars in reverse order sharing `best_dist`.
    ///    If the winning car is a traffic car, converts it via `SebraliMiKaaaruSvine`.
    ///
    /// `place` and `has_place` are retained for signature parity and left unmodified,
    /// matching the original binary.
    pub fn get_car_closest_and_usable<W: AiWorld>(
        &self,
        pos: Vec3,
        _place: Option<&mut Vec3>,
        _has_place: Option<&mut u32>,
        world: &mut W,
    ) -> Option<ActorId> {
        if !pos.is_finite() {
            return None;
        }
        let usable_mask = CARUSABLE_ORDER | CARUSABLE_WHEELS;
        let mut best: Option<ActorId> = None;
        let mut best_dist: f32 = CAR_SEARCH_MAX_DIST_SQ;

        for &car in &self.cars {
            let speed = world.car_speed(car);
            if world.car_death_fade_time(car) < CAR_DEATH_FADE_PARTY
                && speed.is_finite()
                && speed <= 1.0
            {
                let d = world.actor_world_pos(car) - pos;
                let dist = d.length_sq();
                if dist.is_finite() && world.car_is_usable(car, usable_mask) && dist < best_dist {
                    best = Some(car);
                    best_dist = dist;
                }
            }
        }
        if best.is_some() {
            return best;
        }

        best_dist = CAR_SEARCH_MAX_DIST_SQ;
        for &car in world.active_actors().iter().rev() {
            let speed = world.car_speed(car);
            if world.actor_type(car) == Some(ACTOR_CAR)
                && speed.is_finite()
                && speed <= 0.5
                && world.car_death_fade_time(car) < CAR_DEATH_FADE_PARTY
            {
                let d = world.actor_world_pos(car) - pos;
                let dist = d.length_sq();
                if dist.is_finite() && world.car_is_usable(car, usable_mask) && dist < best_dist {
                    best = Some(car);
                    best_dist = dist;
                }
            }
        }

        for &car in world.inactive_actors().iter().rev() {
            if world.actor_type(car) == Some(ACTOR_CAR)
                && world.car_death_fade_time(car) < CAR_DEATH_FADE_PARTY
            {
                let d = world.actor_world_pos(car) - pos;
                let dist = d.length_sq();
                if dist.is_finite() && world.car_is_usable(car, usable_mask) && dist < best_dist {
                    best = Some(car);
                    best_dist = dist;
                }
            }
        }

        for &car in world.parking_cars().iter().rev() {
            if world.car_death_fade_time(car) < CAR_DEATH_FADE_PARTY {
                let d = world.actor_world_pos(car) - pos;
                let dist = d.length_sq();
                if dist.is_finite() && world.car_is_usable(car, usable_mask) && dist < best_dist {
                    best = Some(car);
                    best_dist = dist;
                }
            }
        }

        if let Some(car) = best {
            if world.car_is_traffic_car(car) {
                return world.sebrali_mi_kaaaru_svine(car);
            }
            return Some(car);
        }
        None
    }

    /// `ai_group::canReceive` (`0x00532050`, `jp_ai_groups.cpp:503`).
    pub fn can_receive(&self, entity: ActorId) -> bool {
        for member in &self.members {
            if member.entity == entity {
                return member.role != GROUPADD_CAST as i32;
            }
        }
        false
    }

    /// `ai_group::canCast` (`0x00532090`, `jp_ai_groups.cpp:515`).
    pub fn can_cast(&self, entity: ActorId) -> bool {
        for member in &self.members {
            if member.entity == entity {
                return member.role != GROUPADD_RECEIVE as i32;
            }
        }
        false
    }

    /// `ai_group::operator=` (`0x00537a50`, `jp_ai_groups.h:380`).
    ///
    /// Copies all scalar metadata and deep-copies all five internal vectors from `other`.
    pub fn assign_from(&mut self, other: &Self) {
        self.id = other.id;
        self.unknown_4 = other.unknown_4;
        self.unknown_8 = other.unknown_8;
        self.unknown_c = other.unknown_c;
        self.members.clone_from(&other.members);
        self.attackers.clone_from(&other.attackers);
        self.events.clone_from(&other.events);
        self.cars.clone_from(&other.cars);
        self.car_factors.clone_from(&other.car_factors);
    }

    /// `ai_group::~ai_group` (`0x00531060`, `jp_ai_groups.h:313`).
    ///
    /// Releases all five owned vectors in reverse field declaration order.
    pub fn destructor(&mut self) {
        self.car_factors.clear();
        self.cars.clear();
        self.events.clear();
        self.attackers.clear();
        self.members.clear();
    }

    /// `ai_group::`scalar deleting destructor'` (`0x00538050`, `jp_ai_groups.h:391`).
    ///
    /// Invokes [`AiGroup::destructor`] and returns whether the MSVC delete bit (`flags & 1`) was set.
    pub fn scalar_deleting_destructor(mut self, flags: u32) -> bool {
        self.destructor();
        (flags & 1) != 0
    }
}

impl Drop for AiGroup {
    fn drop(&mut self) {
        self.destructor();
    }
}

// ============================================================================
// ai_groups (`jp_ai_groups.h`, `jp_ai_groups.cpp`, `jp_ai_main.h`)
// ============================================================================

/// Container managing all AI groups, player control lock timer, and free actors (`ai_groups`).
#[derive(Debug, Clone, PartialEq)]
pub struct AiGroups {
    pub unlock_time: u32,
    pub last_id: i32,
    pub groups: Vec<AiGroup>,
    pub free_actors: Vec<ActorId>,
}

impl Default for AiGroups {
    fn default() -> Self {
        Self::new()
    }
}

impl AiGroups {
    pub fn new() -> Self {
        Self {
            unlock_time: UNLOCK_TIME_NONE,
            last_id: 0,
            groups: Vec::new(),
            free_actors: Vec::new(),
        }
    }

    /// Helper mirroring `ai_groups::Init` (`jp_ai_groups.cpp:265`).
    pub fn init(&mut self) {
        self.unlock_time = UNLOCK_TIME_NONE;
        self.last_id = 0;
        self.groups.clear();
        self.free_actors.clear();
    }

    /// Helper mirroring `ai_groups::AddFreeActor` (`jp_ai_groups.h:128`).
    pub fn add_free_actor(&mut self, actor: ActorId) {
        self.free_actors.push(actor);
    }

    /// `ai_groups::LockUntil` (`0x0051af80`, `jp_ai_groups.h:100`).
    ///
    /// Keeps player controls locked at least until `time`.
    pub fn lock_until(&mut self, time: u32) {
        if self.unlock_time == UNLOCK_TIME_NONE || self.unlock_time < time {
            self.unlock_time = time;
        }
    }

    /// `ai_groups::NewGroup` (`0x00530e90`, `jp_ai_groups.cpp:238`).
    ///
    /// Increments `last_id`, appends a fresh empty [`AiGroup`], and returns its ID.
    pub fn new_group(&mut self) -> u32 {
        self.last_id = self.last_id.wrapping_add(1);
        let id = self.last_id;
        let g = AiGroup::new(id);
        self.groups.push(g);
        id as u32
    }

    /// `ai_groups::GetGroup` (`0x005310d0`, `jp_ai_groups.cpp:254`).
    pub fn get_group(&self, id: u32) -> Option<&AiGroup> {
        let target = id as i32;
        self.groups.iter().find(|g| g.id == target)
    }

    /// Mutable counterpart to [`AiGroups::get_group`].
    pub fn get_group_mut(&mut self, id: u32) -> Option<&mut AiGroup> {
        let target = id as i32;
        self.groups.iter_mut().find(|g| g.id == target)
    }

    /// `ai_groups::Destroy` (`0x005311a0`, `jp_ai_groups.cpp:274`).
    pub fn destroy(&mut self) {
        self.unlock_time = UNLOCK_TIME_NONE;
        self.last_id = 0;
        self.free_actors.clear();
        for i in (0..self.groups.len()).rev() {
            self.groups[i].members.clear();
            self.groups[i].attackers.clear();
            self.groups[i].events.clear();
            self.groups[i].cars.clear();
            self.groups[i].car_factors.clear();
        }
        self.groups.clear();
    }

    /// `ai_groups::Tick` (`0x00531340`, `jp_ai_groups.cpp:293`).
    ///
    /// Unlocks player controls once `game_time > unlock_time`, processes pending events for
    /// all groups, and deactivates free actors farther than 150 m from the active camera.
    pub fn tick<W: AiWorld>(&mut self, world: &mut W) {
        let time = world.game_time();
        if self.unlock_time != UNLOCK_TIME_NONE && self.unlock_time < time {
            self.unlock_time = UNLOCK_TIME_NONE;
            world.unlock_player_controls();
        }
        for group in &mut self.groups {
            group.process_events(time, world);
        }
        let cam = world.active_camera_world_pos();
        if !cam.is_finite() {
            return;
        }
        for j in (0..self.free_actors.len()).rev() {
            let act = self.free_actors[j];
            let pos = world.actor_world_pos(act);
            if !pos.is_finite() {
                continue;
            }
            let d = pos - cam;
            let dist_sq = d.length_sq();
            if dist_sq.is_finite() && dist_sq > FREE_ACTOR_DESPAWN_DIST_SQ {
                if world.actor_type(act) == Some(ACTOR_CAR) {
                    world.actor_set_frame_on(act, false);
                    let upper_on = world.car_upper_coll_on(act);
                    world.car_set_dynamic_colls_on(act, false, upper_on);
                    world.actor_update(act, 1);
                }
                world.actor_set_act_state(act, ACTSTATE_NONE);
                self.free_actors.remove(j);
            }
        }
    }

    /// `ai_groups::GetSize` (`0x005314d0`, `jp_ai_groups.cpp:325`).
    ///
    /// Returns the exact byte size of the saved-game record written by [`AiGroups::save`].
    pub fn get_size(&self) -> u32 {
        let mut size: usize = 8;
        for g in &self.groups {
            size = size.saturating_add(0x14);
            size = size.saturating_add(
                g.members
                    .len()
                    .saturating_mul(4 + AIGROUPS_NAME_LEN)
                    .saturating_add(4),
            );
            size = size.saturating_add(
                g.attackers
                    .len()
                    .saturating_mul(AIGROUPS_NAME_LEN)
                    .saturating_add(4),
            );
            size = size.saturating_add(g.cars.len().saturating_mul(AIGROUPS_NAME_LEN));
            size = size.saturating_add(g.cars.len().saturating_mul(4));
        }
        size = size.saturating_add(4);
        size = size.saturating_add(self.free_actors.len().saturating_mul(AIGROUPS_NAME_LEN));
        u32::try_from(size).unwrap_or(u32::MAX)
    }

    /// `ai_groups::Save` (`0x005315b0`, `jp_ai_groups.cpp:344`).
    ///
    /// Serializes `last_id`, all groups (excluding transient events), and `free_actors`
    /// into `out`, returning the number of bytes written.
    pub fn save<W: AiWorld>(
        &self,
        out: &mut Vec<u8>,
        world: &W,
    ) -> Result<usize, AiSerializeError> {
        let start_len = out.len();
        out.extend_from_slice(&self.last_id.to_le_bytes());
        let group_count =
            u32::try_from(self.groups.len()).map_err(|_| AiSerializeError::SizeOverflow)?;
        out.extend_from_slice(&group_count.to_le_bytes());

        for g in &self.groups {
            out.extend_from_slice(&g.id.to_le_bytes());
            out.extend_from_slice(&g.unknown_4.to_le_bytes());
            out.extend_from_slice(&g.unknown_8.to_le_bytes());
            out.extend_from_slice(&g.unknown_c.to_le_bytes());

            let member_count =
                u32::try_from(g.members.len()).map_err(|_| AiSerializeError::SizeOverflow)?;
            out.extend_from_slice(&member_count.to_le_bytes());
            for m in &g.members {
                out.extend_from_slice(&m.role.to_le_bytes());
                let name = world.actor_name(m.entity).unwrap_or("");
                write_fixed_name(out, name);
            }

            let attacker_count =
                u32::try_from(g.attackers.len()).map_err(|_| AiSerializeError::SizeOverflow)?;
            out.extend_from_slice(&attacker_count.to_le_bytes());
            for &attacker in &g.attackers {
                let name = world.actor_name(attacker).unwrap_or("");
                write_fixed_name(out, name);
            }

            let car_count =
                u32::try_from(g.cars.len()).map_err(|_| AiSerializeError::SizeOverflow)?;
            out.extend_from_slice(&car_count.to_le_bytes());
            for (j, &car) in g.cars.iter().enumerate() {
                let name = world.actor_name(car).unwrap_or("");
                write_fixed_name(out, name);
                let factor = g.car_factors.get(j).copied().unwrap_or(1.0);
                out.extend_from_slice(&factor.to_le_bytes());
            }
        }

        let free_count =
            u32::try_from(self.free_actors.len()).map_err(|_| AiSerializeError::SizeOverflow)?;
        out.extend_from_slice(&free_count.to_le_bytes());
        for &act in &self.free_actors {
            let name = world.actor_name(act).unwrap_or("");
            write_fixed_name(out, name);
        }

        Ok(out.len() - start_len)
    }

    /// `ai_groups::Load` (`0x005318f0`, `jp_ai_groups.cpp:396`).
    ///
    /// Atomically parses a saved-game buffer into staged vectors (pre-checking upper caps
    /// and remaining bytes before allocation) and commits on success, returning bytes read.
    pub fn load<W: AiWorld>(&mut self, buf: &[u8], world: &W) -> Result<usize, AiSerializeError> {
        let mut reader = ByteReader::new(buf);
        let staged_last_id = reader.read_i32()?;
        let num_groups = reader.read_u32()? as usize;
        validate_count_for_alloc(
            "groups",
            num_groups,
            MAX_SERIALIZED_GROUPS,
            MIN_AI_GROUP_RECORD_BYTES,
            reader.remaining(),
        )?;

        let mut staged_groups = Vec::with_capacity(num_groups);
        for _ in 0..num_groups {
            let id = reader.read_i32()?;
            let unknown_4 = reader.read_i32()?;
            let unknown_8 = reader.read_i32()?;
            let unknown_c = reader.read_i32()?;

            let member_count = reader.read_u32()? as usize;
            validate_count_for_alloc(
                "members",
                member_count,
                MAX_SERIALIZED_ITEMS_PER_GROUP,
                4 + AIGROUPS_NAME_LEN,
                reader.remaining(),
            )?;
            let mut members = Vec::with_capacity(member_count);
            for _ in 0..member_count {
                let role = reader.read_i32()?;
                let name = reader.read_fixed_name()?;
                if let Some(act) = world.find_actor_by_name(&name) {
                    if world.actor_type(act) == Some(ACTOR_ENTITY) {
                        members.push(AiGroupMember { entity: act, role });
                    }
                }
            }

            let attacker_count = reader.read_u32()? as usize;
            validate_count_for_alloc(
                "attackers",
                attacker_count,
                MAX_SERIALIZED_ITEMS_PER_GROUP,
                AIGROUPS_NAME_LEN,
                reader.remaining(),
            )?;
            let mut attackers = Vec::with_capacity(attacker_count);
            for _ in 0..attacker_count {
                let name = reader.read_fixed_name()?;
                if let Some(act) = world.find_actor_by_name(&name) {
                    attackers.push(act);
                }
            }

            let car_count = reader.read_u32()? as usize;
            validate_count_for_alloc(
                "cars",
                car_count,
                MAX_SERIALIZED_ITEMS_PER_GROUP,
                AIGROUPS_NAME_LEN + 4,
                reader.remaining(),
            )?;
            let mut cars = Vec::with_capacity(car_count);
            let mut car_factors = Vec::with_capacity(car_count);
            for _ in 0..car_count {
                let name = reader.read_fixed_name()?;
                let factor = reader.read_f32()?;
                if let Some(act) = world.find_actor_by_name(&name) {
                    if world.actor_type(act) == Some(ACTOR_CAR) {
                        cars.push(act);
                        car_factors.push(factor);
                    }
                }
            }

            staged_groups.push(AiGroup {
                id,
                unknown_4,
                unknown_8,
                unknown_c,
                members,
                attackers,
                events: Vec::new(),
                cars,
                car_factors,
            });
        }

        let free_count = reader.read_u32()? as usize;
        validate_count_for_alloc(
            "free_actors",
            free_count,
            MAX_SERIALIZED_FREE_ACTORS,
            AIGROUPS_NAME_LEN,
            reader.remaining(),
        )?;
        let mut staged_free = Vec::with_capacity(free_count);
        for _ in 0..free_count {
            let name = reader.read_fixed_name()?;
            if let Some(act) = world.find_actor_by_name(&name) {
                staged_free.push(act);
            }
        }

        // Atomic commit: replace existing state only after complete validation.
        self.destroy();
        self.last_id = staged_last_id;
        self.groups = staged_groups;
        self.free_actors = staged_free;
        Ok(reader.position())
    }

    /// `ai_groups::InvalidateActor` (`0x00531dc0`, `jp_ai_groups.cpp:467`).
    ///
    /// Strips `actor` from every group's members, attackers, and events, erases the group
    /// emptied by member removal (if any), and removes `actor` from `free_actors`.
    pub fn invalidate_actor(&mut self, actor: ActorId) {
        let mut empty_group: Option<usize> = None;
        for (i, group) in self.groups.iter_mut().enumerate() {
            for j in (0..group.members.len()).rev() {
                if group.members[j].entity == actor {
                    group.members.remove(j);
                }
                if group.members.is_empty() {
                    empty_group = Some(i);
                }
            }
            for j in (0..group.attackers.len()).rev() {
                if group.attackers[j] == actor {
                    group.attackers.remove(j);
                }
            }
            for j in (0..group.events.len()).rev() {
                if group.events[j].entity == actor || group.events[j].attacker == actor {
                    group.events.remove(j);
                }
            }
        }
        if let Some(idx) = empty_group {
            self.groups.remove(idx);
        }
        for k in (0..self.free_actors.len()).rev() {
            if self.free_actors[k] == actor {
                self.free_actors.remove(k);
            }
        }
    }

    /// `ai_groups::hasCarGroup` (`0x005320d0`, `jp_ai_groups.cpp:527`).
    ///
    /// Returns `true` if `id != 0` and the group with `id` has at least one car.
    pub fn has_car_group(&self, id: u32) -> bool {
        if id != 0 {
            let target = id as i32;
            for g in &self.groups {
                if g.id == target {
                    return !g.cars.is_empty();
                }
            }
        }
        false
    }

    /// `ai_groups::~ai_groups` (`0x00538970`, `jp_ai_main.h:516`).
    pub fn destructor(&mut self) {
        self.free_actors.clear();
        for g in &mut self.groups {
            g.destructor();
        }
        self.groups.clear();
    }
}

impl Drop for AiGroups {
    fn drop(&mut self) {
        self.destructor();
    }
}

// ============================================================================
// ai_follow_manager (`jp_ai_groups.h`, `jp_ai_groups.cpp`, `jp_ai_main.h`)
// ============================================================================

/// A group of followers tracking a leader (`ai_follow_group`, 0x38 bytes in `Game.exe`).
#[derive(Debug, Clone, PartialEq)]
pub struct AiFollowGroup {
    pub followers: Vec<ActorId>,
    pub pos: Vec3,
    pub pos_w: f32,
    pub flags: u32,
    pub state: i32,
    pub stop_end: u32,
    pub drive_time: u32,
    pub leader: ActorId,
    pub car: Option<ActorId>,
}

/// Manages follower groups and vehicle boarding/driving state transitions (`ai_follow_manager`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AiFollowManager {
    pub groups: Vec<AiFollowGroup>,
    pub check_time: u32,
}

impl AiFollowManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Helper mirroring `ai_follow_manager::Init` (`jp_ai_groups.cpp:864`).
    pub fn init(&mut self) {
        self.check_time = 0;
        self.groups.clear();
    }

    /// `ai_follow_manager::DelFollower` (`0x00532190`, `jp_ai_groups.cpp:562`).
    ///
    /// Removes `actor` from any follower group and deletes groups left with no followers.
    pub fn del_follower(&mut self, actor: ActorId) {
        for i in (0..self.groups.len()).rev() {
            for j in (0..self.groups[i].followers.len()).rev() {
                if self.groups[i].followers[j] == actor {
                    self.groups[i].followers.remove(j);
                    if self.groups[i].followers.is_empty() {
                        self.groups.remove(i);
                        break;
                    }
                }
            }
        }
    }

    /// `ai_follow_manager::AddFollower(C_actor *, C_actor *)` (`0x00532320`, `jp_ai_groups.cpp:581`).
    ///
    /// Moves `follower` into `leader`'s group, creating a new group in `FOLLOWSTATE_WITH_LEADER`
    /// if `leader` has none.
    pub fn add_follower(&mut self, follower: ActorId, leader: ActorId) {
        self.del_follower(follower);
        for g in &mut self.groups {
            if g.leader == leader {
                g.followers.push(follower);
                return;
            }
        }
        self.groups.push(AiFollowGroup {
            followers: vec![follower],
            pos: Vec3::zero(),
            pos_w: 0.0,
            flags: 0,
            state: FOLLOWSTATE_WITH_LEADER,
            stop_end: 0,
            drive_time: 0,
            leader,
            car: None,
        });
    }

    /// `ai_follow_manager::AddFollower(C_actor *, C_actor *, S_vector &)`
    /// (`0x00532430`, `jp_ai_groups.cpp:608`).
    ///
    /// Adds `follower` to `leader`'s group with a drive destination `pos` (`FOLLOWF_HAS_POS`).
    /// A newly created group starts in `FOLLOWSTATE_GET_IN` when leader and follower already
    /// share a car, otherwise `FOLLOWSTATE_WITH_LEADER`.
    pub fn add_follower_to_pos<W: AiWorld>(
        &mut self,
        follower: ActorId,
        leader: ActorId,
        pos: Vec3,
        world: &W,
    ) {
        self.del_follower(follower);
        for g in &mut self.groups {
            if g.leader == leader {
                g.followers.push(follower);
                g.flags |= FOLLOWF_HAS_POS;
                g.pos = pos;
                return;
            }
        }
        let leader_car = world.human_car(leader);
        let follower_car = world.human_car(follower);
        let state = if leader_car.is_some() && leader_car == follower_car {
            FOLLOWSTATE_GET_IN
        } else {
            FOLLOWSTATE_WITH_LEADER
        };
        self.groups.push(AiFollowGroup {
            followers: vec![follower],
            pos,
            pos_w: 0.0,
            flags: FOLLOWF_HAS_POS,
            state,
            stop_end: 0,
            drive_time: 0,
            leader,
            car: None,
        });
    }

    /// `ai_follow_manager::Update` (`0x005325a0`, `jp_ai_groups.cpp:646`).
    ///
    /// Advances each follower group's state machine in reverse group order, driving
    /// `C_sledovacka` orders when appropriate, and every 2 seconds prunes entities that
    /// no longer hold `AIACTION_FOLLOW` or have entered `AIACTION_FIRE`.
    pub fn update<W: AiWorld>(&mut self, world: &mut W) {
        let mut check = false;
        let time = world.game_time();
        if time > self.check_time {
            self.check_time = time.saturating_add(FOLLOW_CHECK_INTERVAL_MS);
            check = true;
        }
        let mut is_car = false;

        for i in (0..self.groups.len()).rev() {
            let skip_check = {
                let g = &mut self.groups[i];
                match g.state {
                    FOLLOWSTATE_GET_IN => {
                        if let Some(car) = world.human_car(g.leader) {
                            is_car = world.actor_type(car) == Some(ACTOR_CAR);
                            let not_in_car = g
                                .followers
                                .iter()
                                .rev()
                                .filter(|&&f| world.human_car(f) != Some(car))
                                .count();
                            if not_in_car != 0 {
                                false
                            } else if (g.flags & FOLLOWF_HAS_POS) != 0
                                && is_car
                                && world
                                    .car_seat_owner(car, 0)
                                    .is_some_and(|drv| world.actor_type(drv) == Some(ACTOR_ENTITY))
                            {
                                g.drive_time = world
                                    .game_time()
                                    .saturating_add(FOLLOW_DRIVE_TIME_OFFSET_MS);
                                let danger = g
                                    .followers
                                    .iter()
                                    .rev()
                                    .any(|&f| world.entity_is_in_danger(f));
                                if danger {
                                    world.sled_add_car_hunt(car, None, 0, 0, g.pos, 1.0);
                                } else {
                                    world.sled_add_car_move_to(car, g.pos, false, true, 0);
                                }
                                g.state = FOLLOWSTATE_DRIVE;
                                true
                            } else {
                                g.state = FOLLOWSTATE_RIDE;
                                true
                            }
                        } else {
                            g.state = FOLLOWSTATE_GET_OUT;
                            true
                        }
                    }
                    FOLLOWSTATE_GET_OUT => {
                        if let Some(car) = world.human_car(g.leader) {
                            is_car = world.actor_type(car) == Some(ACTOR_CAR);
                            g.state = FOLLOWSTATE_GET_IN;
                            if is_car && g.car.is_some() && Some(car) != g.car {
                                g.car = None;
                                g.flags &= !FOLLOWF_MUSTLEAVE;
                            }
                            true
                        } else {
                            let still_in_car = g
                                .followers
                                .iter()
                                .rev()
                                .filter(|&&f| world.human_car(f).is_some())
                                .count();
                            if still_in_car != 0 {
                                false
                            } else {
                                g.state = FOLLOWSTATE_WITH_LEADER;
                                if is_car && g.car.is_none() {
                                    g.flags &= !FOLLOWF_MUSTLEAVE;
                                }
                                true
                            }
                        }
                    }
                    FOLLOWSTATE_DRIVE => {
                        if let Some(car) = world.human_car(g.leader) {
                            is_car = world.actor_type(car) == Some(ACTOR_CAR);
                            if !is_car {
                                g.state = FOLLOWSTATE_RIDE;
                                true
                            } else {
                                for &f in &g.followers {
                                    if world.human_car(f) != Some(car) {
                                        g.state = FOLLOWSTATE_GET_IN;
                                        break;
                                    }
                                }
                                match world.sled_action_status(car) {
                                    SLED_STATUS_DONE => {
                                        g.flags |= FOLLOWF_DRIVE_DONE;
                                        world.sled_remove_car(car);
                                        g.state = FOLLOWSTATE_WITH_LEADER;
                                    }
                                    SLED_STATUS_FAILED
                                    | SLED_STATUS_DRIVER_DEAD
                                    | SLED_STATUS_NO_ENERGY => {
                                        world.sled_remove_car(car);
                                        g.state = FOLLOWSTATE_GET_OUT;
                                        g.flags |= FOLLOWF_MUSTLEAVE;
                                        g.car = Some(car);
                                    }
                                    _ => {}
                                }
                                false
                            }
                        } else {
                            g.state = FOLLOWSTATE_GET_OUT;
                            true
                        }
                    }
                    FOLLOWSTATE_RIDE => {
                        let car = world.human_car(g.leader);
                        if car.is_none() {
                            g.state = FOLLOWSTATE_GET_OUT;
                        }
                        for &f in &g.followers {
                            if world.human_car(f) != car {
                                g.state = FOLLOWSTATE_GET_IN;
                                break;
                            }
                        }
                        false
                    }
                    FOLLOWSTATE_STOP => {
                        if let Some(car) = world.human_car(g.leader) {
                            is_car = world.actor_type(car) == Some(ACTOR_CAR);
                            if !is_car {
                                g.state = FOLLOWSTATE_RIDE;
                                g.stop_end = 0;
                            } else if g.stop_end < time {
                                g.drive_time = world
                                    .game_time()
                                    .saturating_add(FOLLOW_DRIVE_TIME_OFFSET_MS);
                                let danger = g
                                    .followers
                                    .iter()
                                    .rev()
                                    .any(|&f| world.entity_is_in_danger(f));
                                if danger {
                                    world.sled_add_car_hunt(car, None, 0, 0, g.pos, 1.0);
                                } else {
                                    world.sled_add_car_move_to(car, g.pos, false, true, 0);
                                }
                                g.state = FOLLOWSTATE_DRIVE;
                                g.stop_end = 0;
                            } else {
                                world.sled_remove_car(car);
                                for &f in &g.followers {
                                    if world.human_car(f) != Some(car) {
                                        g.state = FOLLOWSTATE_GET_IN;
                                        break;
                                    }
                                }
                            }
                        } else {
                            g.state = FOLLOWSTATE_GET_OUT;
                            g.stop_end = 0;
                        }
                        false
                    }
                    FOLLOWSTATE_WITH_LEADER => {
                        let car = world.human_car(g.leader);
                        for &f in &g.followers {
                            if world.human_car(f) != car {
                                g.state = if car.is_some() {
                                    FOLLOWSTATE_GET_IN
                                } else {
                                    FOLLOWSTATE_GET_OUT
                                };
                                if let Some(c) = car {
                                    if g.car.is_some()
                                        && world.actor_type(c) == Some(ACTOR_CAR)
                                        && Some(c) != g.car
                                    {
                                        g.car = None;
                                        g.flags &= !FOLLOWF_MUSTLEAVE;
                                    }
                                }
                                break;
                            }
                        }
                        false
                    }
                    _ => false,
                }
            };

            if skip_check || !check {
                continue;
            }

            for j in (0..self.groups[i].followers.len()).rev() {
                let f = self.groups[i].followers[j];
                if world.actor_type(f) == Some(ACTOR_ENTITY)
                    && (!world.entity_has_action(f, AIACTION_FOLLOW, false)
                        || world.entity_has_action(f, AIACTION_FIRE, false))
                {
                    self.groups[i].followers.remove(j);
                    if self.groups[i].followers.is_empty() {
                        self.groups.remove(i);
                        break;
                    }
                }
            }
        }
    }

    /// `ai_follow_manager::Destroy` (`0x00532e30`, `jp_ai_groups.cpp:871`).
    pub fn destroy(&mut self) {
        self.check_time = 0;
        for i in (0..self.groups.len()).rev() {
            self.groups[i].followers.clear();
        }
        self.groups.clear();
    }

    /// `ai_follow_manager::CanFolloshipFollow` (`0x00532f30`, `jp_ai_groups.cpp:881`).
    ///
    /// Returns whether `leader`'s current car or railway vehicle has enough seats
    /// for all followers in `leader`'s group.
    pub fn can_folloship_follow<W: AiWorld>(&self, leader: ActorId, world: &W) -> bool {
        for g in &self.groups {
            if g.leader == leader {
                let leader_type = world.actor_type(leader);
                if leader_type != Some(ACTOR_PLAYER) && leader_type != Some(ACTOR_ENTITY) {
                    return false;
                }
                let Some(car) = world.human_car(leader) else {
                    return false;
                };
                return match world.actor_type(car) {
                    Some(ACTOR_CAR) => {
                        let seat_count = world.car_seat_count(car);
                        let mut free_seats: usize = 0;
                        for seat in 1..seat_count {
                            if world.car_seat_owner(car, seat).is_none() {
                                free_seats += 1;
                            }
                        }
                        free_seats >= g.followers.len()
                    }
                    Some(ACTOR_RAILWAY) => {
                        let seats = railway_total_seats(car, world);
                        seats >= g.followers.len()
                    }
                    _ => false,
                };
            }
        }
        false
    }

    /// `ai_follow_manager::GetCarSeat` (`0x00533070`, `jp_ai_groups.cpp:924`).
    ///
    /// Computes the assigned seat index for `follower` in `leader`'s current car or railway
    /// vehicle, or `-1` if none is available.
    pub fn get_car_seat<W: AiWorld>(&self, follower: ActorId, leader: ActorId, world: &W) -> i32 {
        for g in &self.groups {
            if g.leader == leader {
                let leader_type = world.actor_type(leader);
                if leader_type != Some(ACTOR_PLAYER) && leader_type != Some(ACTOR_ENTITY) {
                    return -1;
                }
                let Some(car) = world.human_car(leader) else {
                    return -1;
                };
                match world.actor_type(car) {
                    Some(ACTOR_CAR) => {
                        let mut before: usize = 0;
                        for &f in &g.followers {
                            if f == follower {
                                let seat_count = world.car_seat_count(car);
                                let mut n: usize = 0;
                                for seat in 1..seat_count {
                                    if world.car_seat_owner(car, seat).is_none() {
                                        if n == before {
                                            return i32::try_from(seat).unwrap_or(-1);
                                        }
                                        n += 1;
                                    }
                                }
                                return -1;
                            }
                            if world.human_car(f) != Some(car)
                                && world.human_using_car(f) != Some(car)
                            {
                                before += 1;
                            }
                        }
                        return -1;
                    }
                    Some(ACTOR_RAILWAY) => {
                        let seats = railway_total_seats(car, world);
                        for (j, &f) in g.followers.iter().enumerate() {
                            if f == follower && j < seats {
                                return i32::try_from(j).unwrap_or(-1);
                            }
                        }
                        return -1;
                    }
                    _ => return -1,
                }
            }
        }
        -1
    }

    /// `ai_follow_manager::Invalidate` (`0x005331c0`, `jp_ai_groups.cpp:979`).
    ///
    /// Drops any group led by `actor`, clears matching group `car` references, strips `actor`
    /// from remaining follower lists, resets `check_time = 0`, and runs [`Self::update`].
    pub fn invalidate<W: AiWorld>(&mut self, actor: ActorId, world: &mut W) {
        for i in (0..self.groups.len()).rev() {
            if self.groups[i].leader == actor {
                self.groups.remove(i);
                continue;
            }
            if self.groups[i].car == Some(actor) {
                self.groups[i].car = None;
            }
            for j in (0..self.groups[i].followers.len()).rev() {
                if self.groups[i].followers[j] == actor {
                    self.groups[i].followers.remove(j);
                }
            }
        }
        self.check_time = 0;
        self.update(world);
    }

    /// `ai_follow_manager::Event` (`0x005332e0`, `jp_ai_groups.cpp:1005`).
    ///
    /// Handles follow events:
    /// - `2`: removes `actor` from follower groups via [`Self::del_follower`].
    /// - `3`: passenger action in `FOLLOWSTATE_DRIVE` / `FOLLOWSTATE_STOP` removes the
    ///   car from `C_sledovacka` and switches to `FOLLOWSTATE_RIDE`.
    /// - `4`: leader action toggles `FOLLOWSTATE_DRIVE` -> `FOLLOWSTATE_STOP` (for 7 s),
    ///   or `FOLLOWSTATE_STOP` -> `FOLLOWSTATE_GET_OUT`.
    pub fn event<W: AiWorld>(&mut self, event: u32, actor: ActorId, world: &mut W) {
        match event {
            FOLLOW_EVENT_DEL_FOLLOWER => {
                self.del_follower(actor);
            }
            FOLLOW_EVENT_PASSENGER_ACTION => {
                for g in &mut self.groups {
                    if g.state == FOLLOWSTATE_DRIVE || g.state == FOLLOWSTATE_STOP {
                        for &f in &g.followers {
                            if f == actor {
                                if let Some(car) = world.human_car(g.leader) {
                                    if world.actor_type(car) == Some(ACTOR_CAR) {
                                        world.sled_remove_car(car);
                                        g.state = FOLLOWSTATE_RIDE;
                                        return;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            FOLLOW_EVENT_LEADER_ACTION => {
                for g in &mut self.groups {
                    match g.state {
                        FOLLOWSTATE_DRIVE if g.leader == actor => {
                            g.state = FOLLOWSTATE_STOP;
                            g.stop_end = world.game_time().saturating_add(FOLLOW_STOP_DURATION_MS);
                            return;
                        }
                        FOLLOWSTATE_STOP if g.leader == actor => {
                            g.state = FOLLOWSTATE_GET_OUT;
                            g.stop_end = 0;
                            return;
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    /// `ai_follow_manager::mustEnter` (`0x00533440`, `jp_ai_groups.cpp:1069`).
    ///
    /// In `Game.exe`, `mustEnter` unconditionally returns `false`.
    pub fn must_enter(&self, _actor: ActorId) -> bool {
        false
    }

    /// `ai_follow_manager::mustLeave` (`0x00533450`, `jp_ai_groups.cpp:1076`).
    ///
    /// Returns `true` if `actor` belongs to a follow group in `FOLLOWSTATE_GET_OUT`
    /// or with `FOLLOWF_MUSTLEAVE` set in any of the other valid states.
    pub fn must_leave(&self, actor: ActorId) -> bool {
        for g in &self.groups {
            for &f in &g.followers {
                if f == actor {
                    return match g.state {
                        FOLLOWSTATE_GET_OUT => true,
                        FOLLOWSTATE_GET_IN
                        | FOLLOWSTATE_DRIVE
                        | FOLLOWSTATE_RIDE
                        | FOLLOWSTATE_STOP
                        | FOLLOWSTATE_WITH_LEADER => (g.flags & FOLLOWF_MUSTLEAVE) != 0,
                        _ => false,
                    };
                }
            }
        }
        false
    }

    /// `ai_follow_manager::GetSize` (`0x00533530`, `jp_ai_groups.cpp:1124`).
    ///
    /// Returns the exact byte size of the saved-game record written by [`Self::save`].
    pub fn get_size(&self) -> u32 {
        let mut size: usize = 8;
        for g in &self.groups {
            size = size.saturating_add(4);
            size = size.saturating_add(
                g.followers
                    .len()
                    .saturating_add(3)
                    .saturating_mul(AIGROUPS_NAME_LEN),
            );
        }
        u32::try_from(size).unwrap_or(u32::MAX)
    }

    /// `ai_follow_manager::Save` (`0x005335a0`, `jp_ai_groups.cpp:1139`).
    ///
    /// Serializes `check_time` and every follow group into `out`, returning bytes written.
    pub fn save<W: AiWorld>(
        &self,
        out: &mut Vec<u8>,
        world: &W,
    ) -> Result<usize, AiSerializeError> {
        let start_len = out.len();
        out.extend_from_slice(&self.check_time.to_le_bytes());
        let group_count =
            u32::try_from(self.groups.len()).map_err(|_| AiSerializeError::SizeOverflow)?;
        out.extend_from_slice(&group_count.to_le_bytes());

        for g in &self.groups {
            let follower_count =
                u32::try_from(g.followers.len()).map_err(|_| AiSerializeError::SizeOverflow)?;
            out.extend_from_slice(&follower_count.to_le_bytes());
            for &f in &g.followers {
                let name = world.actor_name(f).unwrap_or("");
                write_fixed_name(out, name);
            }
            out.extend_from_slice(&g.pos.x.to_le_bytes());
            out.extend_from_slice(&g.pos.y.to_le_bytes());
            out.extend_from_slice(&g.pos.z.to_le_bytes());
            out.extend_from_slice(&g.pos_w.to_le_bytes());
            out.extend_from_slice(&g.flags.to_le_bytes());
            out.extend_from_slice(&g.state.to_le_bytes());
            out.extend_from_slice(&g.stop_end.to_le_bytes());
            out.extend_from_slice(&g.drive_time.to_le_bytes());

            let leader_name = world.actor_name(g.leader).unwrap_or("");
            write_fixed_name(out, leader_name);

            let car_name = g
                .car
                .and_then(|c| world.actor_name(c))
                .unwrap_or(NONE_ACTOR_NAME);
            write_fixed_name(out, car_name);
        }

        Ok(out.len() - start_len)
    }

    /// `ai_follow_manager::Load` (`0x005337b0`, `jp_ai_groups.cpp:1176`).
    ///
    /// Atomically reads a saved-game buffer into staged state (pre-checking upper caps
    /// and remaining bytes before allocation) and commits on success, returning bytes read.
    ///
    /// Note: Preserves `Game.exe`'s exact `0x005337b0` behavior where the car name field is
    /// consumed from the stream without re-invoking `FindActorByName`, so `g.car` is tested
    /// against the leader lookup (`act`).
    pub fn load<W: AiWorld>(&mut self, buf: &[u8], world: &W) -> Result<usize, AiSerializeError> {
        let mut reader = ByteReader::new(buf);
        let staged_check_time = reader.read_u32()?;
        let count = reader.read_u32()? as usize;
        validate_count_for_alloc(
            "follow_groups",
            count,
            MAX_SERIALIZED_GROUPS,
            MIN_FOLLOW_GROUP_RECORD_BYTES,
            reader.remaining(),
        )?;

        let mut staged_groups = Vec::with_capacity(count);
        for _ in 0..count {
            let n = reader.read_u32()? as usize;
            validate_count_for_alloc(
                "followers",
                n,
                MAX_SERIALIZED_ITEMS_PER_GROUP,
                AIGROUPS_NAME_LEN,
                reader.remaining(),
            )?;
            let mut followers = Vec::with_capacity(n);
            for _ in 0..n {
                let name = reader.read_fixed_name()?;
                if let Some(act) = world.find_actor_by_name(&name) {
                    if world.actor_type(act) == Some(ACTOR_ENTITY) {
                        followers.push(act);
                    }
                }
            }
            let pos = reader.read_vec3()?;
            let pos_w = reader.read_f32()?;
            let flags = reader.read_u32()?;
            let state = reader.read_i32()?;
            let stop_end = reader.read_u32()?;
            let drive_time = reader.read_u32()?;

            let leader_name = reader.read_fixed_name()?;
            let act = world.find_actor_by_name(&leader_name);
            let leader = act.filter(|&a| {
                matches!(world.actor_type(a), Some(ACTOR_PLAYER) | Some(ACTOR_ENTITY))
            });

            // Consume the 32-byte car name slot; matches Game.exe 0x005337b0 which tests
            // `act` (from the leader lookup) against ACTOR_CAR without re-querying by name.
            let _car_name = reader.read_fixed_name()?;
            let car = act.filter(|&a| world.actor_type(a) == Some(ACTOR_CAR));

            if let (Some(leader_id), false) = (leader, followers.is_empty()) {
                staged_groups.push(AiFollowGroup {
                    followers,
                    pos,
                    pos_w,
                    flags,
                    state,
                    stop_end,
                    drive_time,
                    leader: leader_id,
                    car,
                });
            }
        }

        // Atomic commit: replace existing state only after complete validation.
        self.destroy();
        self.check_time = staged_check_time;
        self.groups = staged_groups;
        Ok(reader.position())
    }

    /// `ai_follow_manager::~ai_follow_manager` (`0x00538a80`, `jp_ai_main.h:519`).
    pub fn destructor(&mut self) {
        for g in &mut self.groups {
            g.followers.clear();
        }
        self.groups.clear();
    }
}

impl Drop for AiFollowManager {
    fn drop(&mut self) {
        self.destructor();
    }
}

/// Computes `(num_wagons + 1) * entry_count` safely for railway capacity checks
/// (`CanFolloshipFollow` and `GetCarSeat`).
fn railway_total_seats<W: AiWorld>(rail: ActorId, world: &W) -> usize {
    let wagons = world.railway_num_wagons(rail);
    let entries = world.railway_entry_count(rail);
    if wagons < 0 || entries <= 0 {
        return 0;
    }
    let total_wagons = (wagons as usize).saturating_add(1);
    total_wagons.saturating_mul(entries as usize)
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn make_world_with_actors() -> AiWorldState {
        let mut w = AiWorldState::new();
        w.game_time = 5_000;
        w.player_controls_locked = true;

        w.insert_actor(ActorRecord::new_player(1, "Tommy"));
        w.insert_actor(ActorRecord::new_entity(2, "Paulie"));
        w.insert_actor(ActorRecord::new_entity(3, "Sam"));
        w.insert_actor(ActorRecord::new_entity(4, "Vincenzo"));
        w.insert_actor(ActorRecord::new_entity(5, "EnemyA"));
        w.insert_actor(ActorRecord::new_car(10, "BoltAce", 4));
        w.insert_actor(ActorRecord::new_car(11, "SchubertSix", 2));
        w
    }

    // ------------------------------------------------------------------------
    // ai_group tests
    // ------------------------------------------------------------------------

    #[test]
    fn ai_group_add_del_roles_and_dedup() {
        let mut world = make_world_with_actors();
        let mut g = AiGroup::new(7);

        g.events.push(AiGroupEvent {
            event_type: AIGROUPEVENT_UNDER_ATTACK,
            time: 100,
            damage: 5.0,
            entity: 2,
            attacker: 5,
        });

        g.add(2, GROUPADD_BOTH, &mut world);
        assert_eq!(g.members.len(), 1);
        assert!(g.events.is_empty());
        assert_eq!(world.actors[&2].group_id, 7);

        // Duplicate add is a no-op and does not overwrite role or clear events.
        g.events.push(AiGroupEvent {
            event_type: AIGROUPEVENT_UNDER_ATTACK,
            time: 200,
            damage: 1.0,
            entity: 2,
            attacker: 5,
        });
        g.add(2, GROUPADD_CAST, &mut world);
        assert_eq!(g.members.len(), 1);
        assert_eq!(g.members[0].role, GROUPADD_BOTH as i32);
        assert_eq!(g.events.len(), 1);

        g.add(3, GROUPADD_RECEIVE, &mut world);
        g.add(4, GROUPADD_CAST, &mut world);

        assert!(g.can_receive(2));
        assert!(g.can_cast(2));

        assert!(g.can_receive(3));
        assert!(!g.can_cast(3));

        assert!(!g.can_receive(4));
        assert!(g.can_cast(4));

        assert!(!g.can_receive(99));
        assert!(!g.can_cast(99));

        g.del(3);
        assert_eq!(g.members.len(), 2);
        assert!(!g.can_receive(3));
    }

    #[test]
    fn ai_group_get_sniff_respects_can_receive_and_first_member() {
        let mut world = make_world_with_actors();
        world.game_time = 12_345;
        world.actors.get_mut(&5).unwrap().world_dir = Vec3::new(0.0, 0.0, -1.0);
        world
            .group_positions
            .insert((3, 5), Vec3::new(10.0, 2.0, 30.0));
        world
            .group_positions
            .insert((4, 5), Vec3::new(99.0, 0.0, 0.0));

        let mut g = AiGroup::new(1);
        g.add(2, GROUPADD_RECEIVE, &mut world);
        g.add(3, GROUPADD_BOTH, &mut world);
        g.add(4, GROUPADD_CAST, &mut world);

        // Cast-only member cannot receive sniff.
        assert!(g.get_sniff(4, 5, &mut world).is_none());
        assert!(world.delivered_events.is_empty());

        // Receiver gets the first member's position (member 3, not member 4).
        let blob = g.get_sniff(2, 5, &mut world).expect("expected sniff blob");
        assert_eq!(
            blob,
            AiBlob {
                pos: Vec3::new(10.0, 2.0, 30.0),
                dir: Vec3::new(0.0, 0.0, -1.0),
                time: 12_345,
                flags: 0,
                actor: 5,
            }
        );
        assert_eq!(world.delivered_events.len(), 1);
        assert_eq!(
            world.delivered_events[0],
            DeliveredEntityEvent::Sniff { entity: 2, blob }
        );
    }

    #[test]
    fn ai_group_under_attack_and_process_events() {
        let mut world = make_world_with_actors();
        world.game_time = 1_000;

        let mut g = AiGroup::new(1);
        g.add(2, GROUPADD_BOTH, &mut world);
        g.add(3, GROUPADD_RECEIVE, &mut world);
        g.add(4, GROUPADD_CAST, &mut world);

        // Receive-only entity cannot cast under-attack event.
        g.under_attack(3, 5, 25.0, &world);
        assert!(g.events.is_empty());

        // Both/Cast entity schedules event at game_time + 1000.
        g.under_attack(2, 5, 35.0, &world);
        assert_eq!(g.events.len(), 1);
        assert_eq!(g.events[0].time, 2_000);

        // Not due yet at 1999.
        g.process_events(1_999, &mut world);
        assert_eq!(g.events.len(), 1);
        assert!(world.delivered_events.is_empty());

        // Due at 2000: notifies member 3 (canReceive, != 2), skips 2 (self) and 4 (CAST only).
        g.process_events(2_000, &mut world);
        assert!(g.events.is_empty());
        assert_eq!(g.attackers, vec![5]);
        assert_eq!(
            world.delivered_events,
            vec![DeliveredEntityEvent::UnderAttack {
                entity: 3,
                attacker: 5,
                damage: 35.0,
            }]
        );

        // Second attack by same attacker is suppressed because attacker is already recorded.
        world.delivered_events.clear();
        world.game_time = 3_000;
        g.under_attack(4, 5, 10.0, &world);
        g.process_events(4_000, &mut world);
        assert!(world.delivered_events.is_empty());

        // Dead entity's event is discarded without notifying.
        world.actors.get_mut(&2).unwrap().alive = false;
        g.under_attack(2, 1, 50.0, &world);
        g.process_events(5_000, &mut world);
        assert!(world.delivered_events.is_empty());
        assert!(!g.attackers.contains(&1));
    }

    #[test]
    fn ai_group_get_car_closest_and_usable_priority_and_traffic() {
        let mut world = make_world_with_actors();
        let mut g = AiGroup::new(1);

        // Group car at distance 20 m (usable, speed 0.8 <= 1.0).
        world.actors.get_mut(&10).unwrap().world_pos = Vec3::new(20.0, 0.0, 0.0);
        world.actors.get_mut(&10).unwrap().speed = 0.8;
        g.add_car(10, 1.5);
        assert_eq!(g.get_car_factor(10), 1.5);
        assert_eq!(g.get_car_factor(11), 1.0);

        // Closer world car at 5 m should NOT beat group car!
        world.actors.get_mut(&11).unwrap().world_pos = Vec3::new(5.0, 0.0, 0.0);
        world.active_actors.push(11);

        let mut place = Vec3::new(1.0, 2.0, 3.0);
        let mut has_place = 7u32;
        let found = g.get_car_closest_and_usable(
            Vec3::zero(),
            Some(&mut place),
            Some(&mut has_place),
            &mut world,
        );
        assert_eq!(found, Some(10));
        // Unused out params remain untouched.
        assert_eq!(place, Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(has_place, 7);

        // Make group car too fast (> 1.0); now world search runs.
        world.actors.get_mut(&10).unwrap().speed = 1.2;
        // Active car 11 speed 0.6 > 0.5 -> rejected in active pass.
        world.actors.get_mut(&11).unwrap().speed = 0.6;

        // Add inactive car at 15 m and parked traffic car at 10 m.
        let mut car_inactive = ActorRecord::new_car(12, "InactiveCar", 4);
        car_inactive.world_pos = Vec3::new(15.0, 0.0, 0.0);
        car_inactive.speed = 5.0; // inactive pass ignores speed
        world.insert_actor(car_inactive);
        world.inactive_actors.push(12);

        let mut car_parked = ActorRecord::new_car(13, "ParkedTraffic", 4);
        car_parked.world_pos = Vec3::new(10.0, 0.0, 0.0);
        car_parked.traffic_car = true;
        world.insert_actor(car_parked);
        world.parking_cars.push(13);
        world.traffic_car_conversions.insert(13, Some(99));

        let found2 = g.get_car_closest_and_usable(Vec3::zero(), None, None, &mut world);
        assert_eq!(found2, Some(99));
        assert_eq!(world.traffic_car_converted_calls, vec![13]);

        // If conversion returns None, function returns None.
        world.traffic_car_conversions.insert(13, None);
        assert_eq!(
            g.get_car_closest_and_usable(Vec3::zero(), None, None, &mut world),
            None
        );

        // Non-finite query position returns None safely.
        assert_eq!(
            g.get_car_closest_and_usable(Vec3::new(f32::NAN, 0.0, 0.0), None, None, &mut world),
            None
        );
    }

    #[test]
    fn ai_group_assign_destructor_and_scalar_deleting_destructor() {
        let mut world = make_world_with_actors();
        let mut src = AiGroup::new(42);
        src.unknown_4 = 11;
        src.unknown_8 = 22;
        src.unknown_c = 33;
        src.add(2, GROUPADD_BOTH, &mut world);
        src.add_car(10, 0.75);
        src.under_attack(2, 5, 12.0, &world);
        src.attackers.push(5);

        let mut dst = AiGroup::new(0);
        dst.assign_from(&src);
        assert_eq!(dst, src);

        dst.destructor();
        assert!(dst.members.is_empty());
        assert!(dst.attackers.is_empty());
        assert!(dst.events.is_empty());
        assert!(dst.cars.is_empty());
        assert!(dst.car_factors.is_empty());

        let mut clone_a = src.clone();
        clone_a.id = 100;
        assert!(clone_a.scalar_deleting_destructor(1));
        assert!(!src.scalar_deleting_destructor(0));
    }

    // ------------------------------------------------------------------------
    // ai_groups tests
    // ------------------------------------------------------------------------

    #[test]
    fn ai_groups_lifecycle_lock_tick_and_free_actors() {
        let mut world = make_world_with_actors();
        let mut groups = AiGroups::new();
        groups.init();

        assert_eq!(groups.unlock_time, UNLOCK_TIME_NONE);
        groups.lock_until(6_000);
        assert_eq!(groups.unlock_time, 6_000);
        groups.lock_until(5_500);
        assert_eq!(groups.unlock_time, 6_000);
        groups.lock_until(7_000);
        assert_eq!(groups.unlock_time, 7_000);

        let gid = groups.new_group();
        assert_eq!(gid, 1);
        assert!(!groups.has_car_group(0));
        assert!(!groups.has_car_group(gid));
        {
            let g = groups.get_group_mut(gid).unwrap();
            g.add(2, GROUPADD_BOTH, &mut world);
            g.add(3, GROUPADD_RECEIVE, &mut world);
            g.add_car(10, 1.0);
            g.under_attack(2, 5, 20.0, &world);
        }
        assert!(groups.has_car_group(gid));
        assert!(groups.get_group(999).is_none());

        // Add one near car (100 m) and one far car (200 m) and one far entity (200 m).
        world.actors.get_mut(&10).unwrap().world_pos = Vec3::new(100.0, 0.0, 0.0);
        world.actors.get_mut(&11).unwrap().world_pos = Vec3::new(200.0, 0.0, 0.0);
        world.actors.get_mut(&11).unwrap().upper_coll_on = true;
        world.actors.get_mut(&4).unwrap().world_pos = Vec3::new(0.0, 0.0, 200.0);
        groups.add_free_actor(10);
        groups.add_free_actor(11);
        groups.add_free_actor(4);

        // Tick at 7000: unlock_time < time is false (7000 < 7000 is false).
        world.game_time = 7_000;
        groups.tick(&mut world);
        assert!(world.player_controls_locked);
        assert_eq!(groups.free_actors, vec![10]);
        assert!(!world.actors[&11].frame_on);
        assert!(!world.actors[&11].dynamic_colls_on);
        assert!(world.actors[&11].upper_coll_on);
        assert_eq!(world.actors[&11].update_calls, vec![1]);
        assert_eq!(world.actors[&11].act_state, ACTSTATE_NONE);
        assert_eq!(world.actors[&4].act_state, ACTSTATE_NONE);
        assert_eq!(world.delivered_events.len(), 1);

        // Tick at 7001 unlocks controls.
        world.game_time = 7_001;
        groups.tick(&mut world);
        assert!(!world.player_controls_locked);
        assert_eq!(groups.unlock_time, UNLOCK_TIME_NONE);

        groups.destroy();
        assert_eq!(groups.last_id, 0);
        assert!(groups.groups.is_empty());
        assert!(groups.free_actors.is_empty());
    }

    #[test]
    fn ai_groups_invalidate_actor_and_destructor() {
        let mut world = make_world_with_actors();
        let mut groups = AiGroups::new();
        let g1 = groups.new_group();
        let g2 = groups.new_group();

        groups
            .get_group_mut(g1)
            .unwrap()
            .add(2, GROUPADD_BOTH, &mut world);
        groups
            .get_group_mut(g2)
            .unwrap()
            .add(3, GROUPADD_BOTH, &mut world);
        groups
            .get_group_mut(g2)
            .unwrap()
            .add(4, GROUPADD_BOTH, &mut world);
        groups.get_group_mut(g2).unwrap().attackers.push(2);
        groups
            .get_group_mut(g2)
            .unwrap()
            .under_attack(3, 2, 15.0, &world);
        groups.add_free_actor(2);

        // Invalidating actor 2 empties g1 (removing g1), removes 2 from g2 attackers/events and free_actors.
        groups.invalidate_actor(2);
        assert!(groups.get_group(g1).is_none());
        let grp2 = groups.get_group(g2).unwrap();
        assert!(grp2.attackers.is_empty());
        assert!(grp2.events.is_empty());
        assert_eq!(grp2.members.len(), 2);
        assert!(groups.free_actors.is_empty());

        groups.destructor();
        assert!(groups.groups.is_empty());
    }

    #[test]
    fn ai_groups_save_load_roundtrip_and_hardening() {
        let mut world = make_world_with_actors();
        let mut groups = AiGroups::new();
        let g1 = groups.new_group();
        {
            let grp = groups.get_group_mut(g1).unwrap();
            grp.unknown_4 = 101;
            grp.unknown_8 = 202;
            grp.unknown_c = 303;
            grp.add(2, GROUPADD_RECEIVE, &mut world);
            grp.add(3, GROUPADD_CAST, &mut world);
            grp.attackers.push(5);
            grp.add_car(10, 2.5);
            grp.under_attack(3, 5, 9.0, &world); // events are not saved
        }
        groups.add_free_actor(4);

        let expected_size = groups.get_size() as usize;
        let mut buf = Vec::new();
        let written = groups.save(&mut buf, &world).unwrap();
        assert_eq!(written, expected_size);
        assert_eq!(buf.len(), expected_size);

        let mut loaded = AiGroups::new();
        let consumed = loaded.load(&buf, &world).unwrap();
        assert_eq!(consumed, expected_size);
        assert_eq!(loaded.last_id, 1);
        assert_eq!(loaded.groups.len(), 1);
        assert_eq!(loaded.groups[0].unknown_4, 101);
        assert_eq!(loaded.groups[0].unknown_8, 202);
        assert_eq!(loaded.groups[0].unknown_c, 303);
        assert_eq!(loaded.groups[0].members.len(), 2);
        assert_eq!(loaded.groups[0].attackers, vec![5]);
        assert_eq!(loaded.groups[0].cars, vec![10]);
        assert_eq!(loaded.groups[0].car_factors, vec![2.5]);
        assert!(loaded.groups[0].events.is_empty());
        assert_eq!(loaded.free_actors, vec![4]);

        // Truncated input fails atomically without destroying `loaded`.
        let err = loaded.load(&buf[..buf.len() - 5], &world).unwrap_err();
        assert_eq!(err, AiSerializeError::UnexpectedEof);
        assert_eq!(loaded.groups.len(), 1);

        // Huge group count is rejected before allocation.
        let mut malicious = Vec::new();
        malicious.extend_from_slice(&1i32.to_le_bytes());
        malicious.extend_from_slice(&(u32::MAX).to_le_bytes());
        let err = loaded.load(&malicious, &world).unwrap_err();
        assert!(matches!(err, AiSerializeError::CountExceedsCap { .. }));
        assert_eq!(loaded.groups.len(), 1);
    }

    // ------------------------------------------------------------------------
    // ai_follow_manager tests
    // ------------------------------------------------------------------------

    #[test]
    fn follow_manager_add_del_and_overloads() {
        let mut world = make_world_with_actors();
        let mut fm = AiFollowManager::new();
        fm.init();

        fm.add_follower(2, 1);
        assert_eq!(fm.groups.len(), 1);
        assert_eq!(fm.groups[0].state, FOLLOWSTATE_WITH_LEADER);
        assert_eq!(fm.groups[0].flags, 0);

        // Adding follower 2 to leader 4 moves it out of leader 1's group (which is erased).
        fm.add_follower(2, 4);
        assert_eq!(fm.groups.len(), 1);
        assert_eq!(fm.groups[0].leader, 4);

        // AddFollower with pos when leader and follower share a car starts in FOLLOWSTATE_GET_IN.
        world.actors.get_mut(&1).unwrap().car = Some(10);
        world.actors.get_mut(&3).unwrap().car = Some(10);
        let dest = Vec3::new(50.0, 0.0, -20.0);
        fm.add_follower_to_pos(3, 1, dest, &world);
        assert_eq!(fm.groups.len(), 2);
        assert_eq!(fm.groups[1].state, FOLLOWSTATE_GET_IN);
        assert_eq!(fm.groups[1].flags, FOLLOWF_HAS_POS);
        assert_eq!(fm.groups[1].pos, dest);

        // Adding another follower to same leader updates pos & flags.
        let dest2 = Vec3::new(100.0, 1.0, 200.0);
        fm.add_follower_to_pos(2, 1, dest2, &world);
        assert_eq!(fm.groups.len(), 1);
        assert_eq!(fm.groups[0].followers, vec![3, 2]);
        assert_eq!(fm.groups[0].pos, dest2);

        fm.del_follower(3);
        fm.del_follower(2);
        assert!(fm.groups.is_empty());
    }

    #[test]
    fn follow_manager_update_drive_stop_events_and_must_leave() {
        let mut world = make_world_with_actors();
        let mut fm = AiFollowManager::new();
        world.game_time = 10_000;

        // Entity 2 drives car 10, leader 1 and follower 2 are both inside car 10.
        world.actors.get_mut(&1).unwrap().car = Some(10);
        world.actors.get_mut(&2).unwrap().car = Some(10);
        world.actors.get_mut(&10).unwrap().seat_owners[0] = Some(2);

        let dest = Vec3::new(10.0, 0.0, 20.0);
        fm.add_follower_to_pos(2, 1, dest, &world);
        assert_eq!(fm.groups[0].state, FOLLOWSTATE_GET_IN);
        assert!(!fm.must_enter(2));
        assert!(!fm.must_leave(2));

        // Update transitions GET_IN -> DRIVE (AddCarMoveTo since not in danger).
        fm.update(&mut world);
        assert_eq!(fm.groups[0].state, FOLLOWSTATE_DRIVE);
        assert_eq!(fm.groups[0].drive_time, 16_000);
        assert!(matches!(
            world.sled_cars.get(&10).unwrap().order,
            SledCarOrder::MoveTo { .. }
        ));

        // Leader presses action (event 4) -> FOLLOWSTATE_STOP for 7 seconds.
        fm.event(FOLLOW_EVENT_LEADER_ACTION, 1, &mut world);
        assert_eq!(fm.groups[0].state, FOLLOWSTATE_STOP);
        assert_eq!(fm.groups[0].stop_end, 17_000);

        // Before stop_end expires, Update calls RemoveCar.
        world.game_time = 15_000;
        fm.update(&mut world);
        assert_eq!(fm.groups[0].state, FOLLOWSTATE_STOP);
        assert!(world.sled_removed_cars.contains(&10));

        // After stop_end expires with follower in danger -> AddCarHunt and FOLLOWSTATE_DRIVE.
        world.actors.get_mut(&2).unwrap().in_danger = true;
        world.game_time = 17_001;
        fm.update(&mut world);
        assert_eq!(fm.groups[0].state, FOLLOWSTATE_DRIVE);
        assert_eq!(fm.groups[0].stop_end, 0);
        assert!(matches!(
            world.sled_cars.get(&10).unwrap().order,
            SledCarOrder::Hunt { .. }
        ));

        // Sled fails -> FOLLOWSTATE_GET_OUT + FOLLOWF_MUSTLEAVE + car recorded.
        world.sled_cars.get_mut(&10).unwrap().status = SLED_STATUS_FAILED;
        fm.update(&mut world);
        assert_eq!(fm.groups[0].state, FOLLOWSTATE_GET_OUT);
        assert_ne!(fm.groups[0].flags & FOLLOWF_MUSTLEAVE, 0);
        assert_eq!(fm.groups[0].car, Some(10));
        assert!(fm.must_leave(2));

        // Leader enters a different car 11 -> clears FOLLOWF_MUSTLEAVE and g.car.
        world.actors.get_mut(&1).unwrap().car = Some(11);
        fm.update(&mut world);
        assert_eq!(fm.groups[0].state, FOLLOWSTATE_GET_IN);
        assert_eq!(fm.groups[0].flags & FOLLOWF_MUSTLEAVE, 0);
        assert_eq!(fm.groups[0].car, None);
        assert!(!fm.must_leave(2));

        // Test event 3 (passenger takes over driving -> FOLLOWSTATE_RIDE).
        fm.groups[0].state = FOLLOWSTATE_DRIVE;
        fm.event(FOLLOW_EVENT_PASSENGER_ACTION, 2, &mut world);
        assert_eq!(fm.groups[0].state, FOLLOWSTATE_RIDE);

        // Test event 4 from FOLLOWSTATE_STOP -> FOLLOWSTATE_GET_OUT.
        fm.groups[0].state = FOLLOWSTATE_STOP;
        fm.groups[0].stop_end = 99_999;
        fm.event(FOLLOW_EVENT_LEADER_ACTION, 1, &mut world);
        assert_eq!(fm.groups[0].state, FOLLOWSTATE_GET_OUT);
        assert_eq!(fm.groups[0].stop_end, 0);

        // Test event 2 (DelFollower).
        fm.event(FOLLOW_EVENT_DEL_FOLLOWER, 2, &mut world);
        assert!(fm.groups.is_empty());
    }

    #[test]
    fn follow_manager_seats_railway_check_prune_and_invalidate() {
        let mut world = make_world_with_actors();
        let mut fm = AiFollowManager::new();

        // Car 10 has 4 seats (0=driver, 1,2,3=passengers). Occupy seat 2.
        world.actors.get_mut(&1).unwrap().car = Some(10);
        world.actors.get_mut(&10).unwrap().seat_owners[0] = Some(1);
        world.actors.get_mut(&10).unwrap().seat_owners[2] = Some(5);

        fm.add_follower(2, 1);
        fm.add_follower(3, 1);
        assert!(fm.can_folloship_follow(1, &world)); // 2 free passenger seats (1, 3) for 2 followers
        assert_eq!(fm.get_car_seat(2, 1, &world), 1);
        assert_eq!(fm.get_car_seat(3, 1, &world), 3);

        // Adding a third follower exceeds 2 free seats.
        fm.add_follower(4, 1);
        assert!(!fm.can_folloship_follow(1, &world));
        assert_eq!(fm.get_car_seat(4, 1, &world), -1);

        // If follower 2 is already using the car, follower 3 shifts to first free seat (1).
        world.actors.get_mut(&2).unwrap().using_car = Some(10);
        assert_eq!(fm.get_car_seat(3, 1, &world), 1);
        assert_eq!(fm.get_car_seat(4, 1, &world), 3);

        // Railway vehicle: num_wagons=1 (2 total wagons) * 2 entries = 4 seats.
        world.insert_actor(ActorRecord::new_railway(20, "Tram", 1, 2));
        world.actors.get_mut(&1).unwrap().car = Some(20);
        assert!(fm.can_folloship_follow(1, &world));
        assert_eq!(fm.get_car_seat(2, 1, &world), 0);
        assert_eq!(fm.get_car_seat(3, 1, &world), 1);
        assert_eq!(fm.get_car_seat(4, 1, &world), 2);

        // Periodic check prunes followers with AIACTION_FIRE or missing AIACTION_FOLLOW.
        world
            .actors
            .get_mut(&3)
            .unwrap()
            .actions
            .push(AIACTION_FIRE);
        world.actors.get_mut(&4).unwrap().actions.clear();
        world.actors.get_mut(&1).unwrap().car = None;
        fm.groups[0].state = FOLLOWSTATE_WITH_LEADER;
        world.game_time = 20_000;
        fm.update(&mut world);
        assert_eq!(fm.groups[0].followers, vec![2]);

        // Invalidate leader removes the group.
        fm.invalidate(1, &mut world);
        assert!(fm.groups.is_empty());

        fm.add_follower(2, 1);
        fm.destroy();
        assert!(fm.groups.is_empty());
        assert_eq!(fm.check_time, 0);
    }

    #[test]
    fn follow_manager_save_load_roundtrip_and_hardening() {
        let world = make_world_with_actors();
        let mut fm = AiFollowManager::new();
        fm.check_time = 4_200;
        fm.add_follower_to_pos(2, 1, Vec3::new(1.5, 2.5, 3.5), &world);
        fm.add_follower(3, 1);
        fm.groups[0].pos_w = 1.0;
        fm.groups[0].flags = FOLLOWF_HAS_POS | FOLLOWF_DRIVE_DONE;
        fm.groups[0].state = FOLLOWSTATE_RIDE;
        fm.groups[0].stop_end = 777;
        fm.groups[0].drive_time = 888;
        fm.groups[0].car = Some(10);

        let expected_size = fm.get_size() as usize;
        let mut buf = Vec::new();
        let written = fm.save(&mut buf, &world).unwrap();
        assert_eq!(written, expected_size);
        assert_eq!(buf.len(), expected_size);

        let mut loaded = AiFollowManager::new();
        let consumed = loaded.load(&buf, &world).unwrap();
        assert_eq!(consumed, expected_size);
        assert_eq!(loaded.check_time, 4_200);
        assert_eq!(loaded.groups.len(), 1);
        assert_eq!(loaded.groups[0].followers, vec![2, 3]);
        assert_eq!(loaded.groups[0].pos, Vec3::new(1.5, 2.5, 3.5));
        assert_eq!(loaded.groups[0].pos_w, 1.0);
        assert_eq!(loaded.groups[0].flags, FOLLOWF_HAS_POS | FOLLOWF_DRIVE_DONE);
        assert_eq!(loaded.groups[0].state, FOLLOWSTATE_RIDE);
        assert_eq!(loaded.groups[0].stop_end, 777);
        assert_eq!(loaded.groups[0].drive_time, 888);
        assert_eq!(loaded.groups[0].leader, 1);
        // Matches Game.exe 0x005337b0: car is None after Load because `act` is leader.
        assert_eq!(loaded.groups[0].car, None);

        // Truncated buffer preserves prior state atomically.
        let err = loaded.load(&buf[..10], &world).unwrap_err();
        assert_eq!(err, AiSerializeError::UnexpectedEof);
        assert_eq!(loaded.groups.len(), 1);

        // Oversized follow group count is rejected before allocation.
        let mut malicious = Vec::new();
        malicious.extend_from_slice(&0u32.to_le_bytes());
        malicious.extend_from_slice(&(u32::MAX).to_le_bytes());
        let err = loaded.load(&malicious, &world).unwrap_err();
        assert!(matches!(err, AiSerializeError::CountExceedsCap { .. }));
        assert_eq!(loaded.groups.len(), 1);

        // Destructor clears groups cleanly.
        loaded.destructor();
        assert!(loaded.groups.is_empty());
    }

    #[test]
    fn follow_manager_drive_done_railway_and_utf8_name_truncation() {
        let mut world = make_world_with_actors();
        world.game_time = 30_000;
        // Multi-byte UTF-8 name exceeding 31 bytes must truncate cleanly on a char boundary.
        let long_utf8 = "Mafioso_\u{010C}\u{0160}\u{0158}\u{017D}\u{010C}\u{0160}\u{0158}\u{017D}\u{010C}\u{0160}\u{0158}\u{017D}\u{010C}\u{0160}\u{0158}\u{017D}";
        let mut out = Vec::new();
        write_fixed_name(&mut out, long_utf8);
        assert_eq!(out.len(), AIGROUPS_NAME_LEN);
        assert_eq!(out[AIGROUPS_NAME_LEN - 1], 0);
        let mut reader = ByteReader::new(&out);
        let decoded = reader.read_fixed_name().unwrap();
        assert!(long_utf8.starts_with(&decoded));
        assert!(decoded.len() < AIGROUPS_NAME_LEN);

        // SLED_STATUS_DONE sets FOLLOWF_DRIVE_DONE and transitions to FOLLOWSTATE_WITH_LEADER.
        let mut fm = AiFollowManager::new();
        world.actors.get_mut(&1).unwrap().car = Some(10);
        world.actors.get_mut(&2).unwrap().car = Some(10);
        world.actors.get_mut(&10).unwrap().seat_owners[0] = Some(2);
        fm.add_follower_to_pos(2, 1, Vec3::new(1.0, 0.0, 1.0), &world);
        fm.update(&mut world);
        assert_eq!(fm.groups[0].state, FOLLOWSTATE_DRIVE);

        world.sled_cars.get_mut(&10).unwrap().status = SLED_STATUS_DONE;
        fm.update(&mut world);
        assert_eq!(fm.groups[0].state, FOLLOWSTATE_WITH_LEADER);
        assert_ne!(fm.groups[0].flags & FOLLOWF_DRIVE_DONE, 0);

        // Railway in FOLLOWSTATE_DRIVE switches to FOLLOWSTATE_RIDE.
        world.insert_actor(ActorRecord::new_railway(25, "Tram2", 0, 2));
        world.actors.get_mut(&1).unwrap().car = Some(25);
        world.actors.get_mut(&2).unwrap().car = Some(25);
        fm.groups[0].state = FOLLOWSTATE_DRIVE;
        fm.update(&mut world);
        assert_eq!(fm.groups[0].state, FOLLOWSTATE_RIDE);

        // NaN car speed or death_fade_time >= CAR_DEATH_FADE_PARTY is rejected safely.
        let mut g = AiGroup::new(1);
        world.actors.get_mut(&10).unwrap().speed = f32::NAN;
        g.add_car(10, 1.0);
        assert_eq!(
            g.get_car_closest_and_usable(Vec3::zero(), None, None, &mut world),
            None
        );
        world.actors.get_mut(&10).unwrap().speed = 0.0;
        world.actors.get_mut(&10).unwrap().death_fade_time = CAR_DEATH_FADE_PARTY;
        assert_eq!(
            g.get_car_closest_and_usable(Vec3::zero(), None, None, &mut world),
            None
        );
    }

    #[test]
    fn serialize_rejects_non_finite_floats_in_groups_and_follow() {
        // Direct ByteReader checks for NaN and +/-Infinity in read_f32 and read_vec3.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let bytes = bad.to_le_bytes();
            let mut r = ByteReader::new(&bytes);
            assert_eq!(r.read_f32(), Err(AiSerializeError::NonFiniteFloat));

            let mut vbytes = Vec::new();
            vbytes.extend_from_slice(&1.0f32.to_le_bytes());
            vbytes.extend_from_slice(&bad.to_le_bytes());
            vbytes.extend_from_slice(&2.0f32.to_le_bytes());
            let mut vr = ByteReader::new(&vbytes);
            assert_eq!(vr.read_vec3(), Err(AiSerializeError::NonFiniteFloat));
        }

        // AiGroups::load rejects NaN car_factor without clobbering existing groups.
        let mut world = make_world_with_actors();
        let mut mgr = AiGroups::new();
        let gid = mgr.new_group();
        {
            let grp = mgr.get_group_mut(gid).unwrap();
            grp.add(2, GROUPADD_RECEIVE, &mut world);
            grp.add_car(10, 1.5);
        }
        let mut buf = Vec::new();
        mgr.save(&mut buf, &world).unwrap();

        // Patch the finite 1.5f32 car factor to NaN in the serialized stream.
        let needle = 1.5f32.to_le_bytes();
        let pos = buf
            .windows(4)
            .position(|w| w == needle)
            .expect("serialized car factor 1.5 should be present");
        buf[pos..pos + 4].copy_from_slice(&f32::NAN.to_le_bytes());

        let mut loaded = AiGroups::new();
        let existing = loaded.new_group();
        assert_eq!(
            loaded.load(&buf, &world),
            Err(AiSerializeError::NonFiniteFloat)
        );
        assert_eq!(loaded.groups.len(), 1);
        assert_eq!(loaded.groups[0].id, existing as i32);

        // AiFollowManager::load rejects Inf follow position / pos_w atomically.
        let mut fm = AiFollowManager::new();
        fm.add_follower_to_pos(2, 1, Vec3::new(11.25, 22.5, 33.75), &world);
        let mut fbuf = Vec::new();
        fm.save(&mut fbuf, &world).unwrap();

        let pos_needle = 22.5f32.to_le_bytes();
        let fpos = fbuf
            .windows(4)
            .position(|w| w == pos_needle)
            .expect("serialized follow pos.y should be present");
        fbuf[fpos..fpos + 4].copy_from_slice(&f32::INFINITY.to_le_bytes());

        let mut floaded = AiFollowManager::new();
        assert_eq!(
            floaded.load(&fbuf, &world),
            Err(AiSerializeError::NonFiniteFloat)
        );
        assert!(floaded.groups.is_empty());
    }
}
