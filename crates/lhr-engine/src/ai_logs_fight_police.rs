#![forbid(unsafe_code)]
//! Behavioral port of Mafia (`Game.exe`) `ai_logs`, `ai_fight_modes`, and `C_shvestky`
//! from `mafia-re/game/ai/jp_ai_actor_history.cpp`, `jp_ai_entity.{h,cpp}`, and
//! `C_shvestky.{h,cpp}`.
//!
//! Covers all 41 functions in Wave 12 Slice 83 (`ai_logs_fight_police`).

// ============================================================================
// Actor, Faction, Event, Sense, Fight-Mode, and Police Constants
// ============================================================================

/// Null actor handle sentinel.
pub const ACTOR_ID_NONE: u32 = 0;

// Actor type identifiers (C_actor::type)
pub const ACTOR_ACTOR: u32 = 1;
pub const ACTOR_PLAYER: u32 = 2;
pub const ACTOR_HUMAN: u32 = 3;
pub const ACTOR_CAR: u32 = 4;
pub const ACTOR_DON_OCAS: u32 = 0x13;
pub const ACTOR_DOG: u32 = 0x15;
pub const ACTOR_ENTITY: u32 = 0x1b;
pub const ACTOR_IRENKA: u32 = 0x1f;

// Entity factions (C_entity::faction)
pub const ENTITY_FACTION_FRIEND: u32 = 0;
pub const ENTITY_FACTION_DEFAULT: u32 = 1;
pub const ENTITY_FACTION_POLICE: u32 = 2;
pub const ENTITY_FACTION_3: u32 = 3;
pub const ENTITY_FACTION_MAFIOSO: u32 = 4;
pub const ENTITY_FACTION_5: u32 = 5;
pub const ENTITY_FACTION_ARMED_DRIVER: u32 = 6;
/// Sentinel used when an actor is neither `ACTOR_PLAYER` nor `ACTOR_ENTITY`.
pub const ENTITY_FACTION_UNKNOWN: u32 = 666;

// Character log relations (ai_character_log::relation)
pub const LOGREL_FRIEND: u32 = 0;
pub const LOGREL_ENEMY: u32 = 1;
pub const LOGREL_SUSPECT: u32 = 2;
pub const LOGREL_NEUTRAL: u32 = 3;

/// Encounter sentinel marking a dead or dismissed character (`VISLOG_NONE`).
pub const VISLOG_NONE: u32 = 666;

// Entity event identifiers (C_entity::Event / ai_logs::Event)
pub const ENTITY_EVENT_ATTACKED: u32 = 0x0;
pub const ENTITY_EVENT_UNDER_ATTACK: u32 = 0x1;
pub const ENTITY_EVENT_HIT_ENEMY: u32 = 0x2;
pub const ENTITY_EVENT_SEE: u32 = 0x3;
pub const ENTITY_EVENT_LOST_SIGHT: u32 = 0x4;
pub const ENTITY_EVENT_HEAR_SHOT: u32 = 0x5;
pub const ENTITY_EVENT_HEAR_STEP: u32 = 0x6;
pub const ENTITY_EVENT_AVOID: u32 = 0x7;
pub const ENTITY_EVENT_SPAWN_POLICE: u32 = 0x14;
pub const ENTITY_EVENT_THROWN_FROM_CAR: u32 = 0x15;
pub const ENTITY_EVENT_SEE_CORPSE: u32 = 0x16;

// Sound arena identifiers
pub const ARENA_SOUND_STEP: u32 = 1;
pub const ARENA_SOUND_SHOT: u32 = 2;

// Inventory / item constants
pub const ITEMF_WEAPON: u32 = 0x20;
pub const GAMEITEM_THOMPSON: u32 = 10;
pub const GAMEITEM_SHOTGUN: u32 = 11;

// Fight mode indices (ai_fight_modes)
pub const FIGHTMODE_NORMAL: usize = 0;
pub const FIGHTMODE_CROUCH: usize = 1;
pub const FIGHTMODE_CORNER: usize = 2;
pub const FIGHTMODE_UNKNOWN_3: usize = 3;
pub const FIGHTMODE_UNKNOWN_4: usize = 4;
pub const FIGHTMODE_NONE: usize = 5;
pub const FIGHTMODES: usize = 6;

// Action / job constants used by ai_fight_modes::Select
pub const ENTITY_AI_WEBF: u32 = 0x3;
pub const CARJUMPF_ASKED: u32 = 0x1;
pub const CROUCHFIGHTF_STAND: u32 = 0x8;
pub const AIACTION_CORNERFIGHT: u32 = 0x1c;
pub const AIACTION_CROUCHFIGHT: u32 = 0x1d;
pub const AIACTION_NORMALFIGHT: u32 = 0x1e;

// Collision header flags (g_collision_header::flags)
pub const COLLHF_DYNAMIC: u32 = 0x40;
pub const COLF_ALL: u32 = 0xffff_ffff;

// Police record flags (S_shvestky::flags / flags2)
pub const SHVF_WEAPON: u16 = 0x0001;
pub const SHVF_FIRE: u16 = 0x0002;
pub const SHVF_SPEEDING: u16 = 0x0004;
pub const SHVF_CRASH: u16 = 0x0038;
pub const SHVF_CRASH_OBJECT: u16 = 0x0008;
pub const SHVF_CRASH_CAR: u16 = 0x0010;
pub const SHVF_CRASH_HUMAN: u16 = 0x0020;
pub const SHVF_ILLEGAL_PATH: u16 = 0x0040;
pub const SHVF_BOXING: u16 = 0x0200;
pub const SHVF_RED_LIGHT: u16 = 0x0400;
pub const SHVF_CAR_STEAL: u16 = 0x0800;
pub const SHVF_SIGNAL_MARK: u16 = 0x1000;
pub const SHVF_HIT_POLICEMAN: u16 = 0x2000;
pub const SHVF_FORCE_ARREST: u16 = 0x4000;
pub const SHVF_RAM_POLICE_CAR: u16 = 0x8000;
pub const SHVF2_CRASH: u16 = 0x0038;

// Police record states (S_shvestky::state / new_state)
pub const SHVSTATE_NONE: u16 = 0;
pub const SHVSTATE_FINE: u16 = 1;
pub const SHVSTATE_ARREST: u16 = 2;
pub const SHVSTATE_KILL: u16 = 3;

// Police record reasons (S_shvestky::reason)
pub const SHVREASON_WEAPON: i32 = 0;
pub const SHVREASON_FIRE: i32 = 1;
pub const SHVREASON_SPEEDING: i32 = 2;
pub const SHVREASON_CRASH: i32 = 3;
pub const SHVREASON_ILLEGAL_PATH: i32 = 4;
pub const SHVREASON_BOXING: i32 = 5;
pub const SHVREASON_RED_LIGHT: i32 = 6;
pub const SHVREASON_CAR_STEAL: i32 = 7;
pub const SHVREASON_SIGNAL_MARK: i32 = 8;
pub const SHVREASON_HIT_POLICEMAN: i32 = 9;
pub const SHVREASON_RAM_POLICE_CAR: i32 = 0xa;

// Police HUD / console / traffic constants
pub const SHVTEXT_ALERTED: u32 = 0x898;
pub const POLICE_RADAR_COLOR: u32 = 0xffff_0000;
pub const TRAFFIC_KIND_POLICE_B: u8 = 1;

/// Exposure table (`EXPOSURE_TABLE`, Game.exe `0x624f18`):
/// danger weight by relation (`[rest, aim, shoot]`).
pub const EXPOSURE_TABLE: [[f32; 3]; 4] = [
    [0.0, 0.0, 0.0],
    [0.75, 1.0, 1.25],
    [0.5, 0.75, 1.0],
    [0.0, 0.25, 0.5],
];

// ============================================================================
// Common Value Types & Math Helpers
// ============================================================================

/// Lightweight 3D vector matching `S_vector`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    /// Squared Euclidean length (`S_vector::Square`).
    pub fn square(self) -> f32 {
        let sq = self.x * self.x + self.y * self.y + self.z * self.z;
        if sq.is_finite() {
            sq
        } else {
            f32::INFINITY
        }
    }
}

impl std::ops::Sub for Vec3 {
    type Output = Self;

    fn sub(self, other: Self) -> Self::Output {
        Self {
            x: self.x - other.x,
            y: self.y - other.y,
            z: self.z - other.z,
        }
    }
}

/// Lightweight 2D ground vector matching `S_vector2`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

/// Time-ramped scalar modifier matching `ai_modifier`.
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

/// Periodic millisecond timer matching `S_timer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeriodicTimer {
    pub time: u32,
    pub period: u32,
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

#[inline]
fn finite_or_zero(v: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

#[inline]
fn clamp_non_negative(v: f32) -> f32 {
    if v.is_finite() && v > 0.0 {
        v
    } else {
        0.0
    }
}

#[inline]
fn clamp_unit(v: f32) -> f32 {
    if !v.is_finite() || v < 0.0 {
        0.0
    } else if v > 1.0 {
        1.0
    } else {
        v
    }
}

// ============================================================================
// Part 1: ai_logs & ai_character_log (jp_ai_actor_history.cpp)
// ============================================================================

/// Single character memory entry matching `ai_character_log`.
#[derive(Debug, Clone, PartialEq)]
pub struct AiCharacterLog {
    pub character: u32,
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

impl Default for AiCharacterLog {
    fn default() -> Self {
        Self {
            character: ACTOR_ID_NONE,
            encounters: 0,
            relation: LOGREL_NEUTRAL,
            damage_dealt: 0.0,
            damage_taken: 0.0,
            provocation: 0.0,
            contact_time: 0,
            contact_end: 0,
            event_time: 0,
            seen_time: 0,
            heard_time: 0,
            smelled_time: 0,
            armed_time: 0,
            shot_time: 0,
            tick_time: 0,
            damage_rate: 0.0,
            damage_rate_avg: 0.0,
            hostility: 0.0,
            ohrozeni: 0.0,
            anger: 0.0,
            fear: 0.0,
        }
    }
}

impl AiCharacterLog {
    /// Initializes a new character log entry (`ai_character_log::NewContact`, `0x4f6a60`).
    pub fn new_contact(&mut self, act: u32, relation: u32, game_time: u32) {
        self.character = act;
        self.relation = relation;
        self.damage_taken = 0.0;
        self.damage_dealt = 0.0;
        self.provocation = 0.0;
        self.damage_rate = 0.0;
        self.damage_rate_avg = 0.0;
        self.contact_time = 0;
        self.contact_end = 0;
        self.encounters = 0;
        self.seen_time = 0;
        self.heard_time = 0;
        self.smelled_time = 0;
        self.armed_time = 0;
        self.shot_time = 0;
        self.hostility = 0.0;
        self.ohrozeni = 0.0;
        self.anger = 0.0;
        self.fear = 0.0;
        self.tick_time = game_time;
    }

    /// Records the character hitting the owner (`ai_character_log::EventHit`, `0x4f7500`).
    pub fn event_hit(&mut self, damage: f32, game_time: u32) {
        let dmg = finite_or_zero(damage);
        if self.contact_time == 0 {
            self.contact_time = game_time;
            self.contact_end = game_time.wrapping_add(30_000);
            self.encounters = self.encounters.wrapping_add(1);
            self.damage_taken = dmg;
            self.damage_dealt = 0.0;
        } else {
            self.contact_end = game_time.wrapping_add(30_000);
            self.damage_taken += dmg;
        }
        match self.relation {
            LOGREL_FRIEND => {
                if self.hostility > 1.25 {
                    self.relation = LOGREL_ENEMY;
                } else if self.hostility > 1.125 {
                    self.relation = LOGREL_SUSPECT;
                }
            }
            LOGREL_SUSPECT | LOGREL_NEUTRAL => {
                self.relation = LOGREL_ENEMY;
            }
            _ => {}
        }
    }

    /// Records the owner hitting the character (`ai_character_log::EventEnemyHit`, `0x4f75b0`).
    pub fn event_enemy_hit(&mut self, damage: f32, game_time: u32) {
        let dmg = finite_or_zero(damage);
        if self.contact_time == 0 {
            self.contact_time = game_time;
            self.contact_end = game_time.wrapping_add(30_000);
            self.encounters = self.encounters.wrapping_add(1);
            self.damage_taken = 0.0;
            self.damage_dealt = dmg;
        } else {
            self.contact_end = game_time.wrapping_add(30_000);
            self.damage_dealt += dmg;
        }
    }

    /// Records the character hitting an ally (`ai_character_log::EventFriendHit`, `0x4f7620`).
    pub fn event_friend_hit(&mut self, damage: f32, game_time: u32) {
        let dmg = finite_or_zero(damage);
        if self.contact_time == 0 {
            self.contact_time = game_time;
            self.contact_end = game_time.wrapping_add(30_000);
            self.encounters = self.encounters.wrapping_add(1);
            self.damage_taken = 0.0;
            self.damage_dealt = 0.0;
            self.provocation = dmg;
        } else {
            self.contact_end = game_time.wrapping_add(30_000);
            self.provocation += dmg;
        }
        if matches!(self.relation, LOGREL_SUSPECT | LOGREL_NEUTRAL) {
            self.relation = LOGREL_ENEMY;
        }
    }

    /// Records gaining or losing visual contact (`ai_character_log::EventVisualCon`, `0x4f76b0`).
    pub fn event_visual_con(&mut self, see: bool, game_time: u32) {
        if see {
            if self.contact_time > 0 {
                return;
            }
            self.contact_time = game_time;
            self.contact_end = game_time.wrapping_add(20_000);
            self.encounters = self.encounters.wrapping_add(1);
            self.damage_taken = 0.0;
            self.damage_dealt = 0.0;
            self.damage_rate = self.damage_rate_avg;
        } else if self.contact_time != 0 {
            if self.contact_end == 0 {
                self.contact_end = game_time.wrapping_add(20_000);
            } else if self.contact_end.wrapping_sub(game_time) > 10_000 {
                self.contact_end = game_time.wrapping_add(10_000);
            }
        }
    }

    /// Records an acoustic contact (`ai_character_log::EventSoundCon`, `0x4f7730`).
    pub fn event_sound_con(&mut self, game_time: u32) {
        if self.contact_time > 0 {
            let candidate = game_time.wrapping_add(10_000);
            if candidate > self.contact_end {
                self.contact_end = candidate;
            }
        } else {
            self.contact_time = game_time;
            self.contact_end = game_time.wrapping_add(10_000);
            self.encounters = self.encounters.wrapping_add(1);
            self.damage_taken = 0.0;
            self.damage_dealt = 0.0;
            self.damage_rate = self.damage_rate_avg;
        }
    }

    fn reset_encounter(&mut self) {
        self.contact_time = 0;
        self.contact_end = 0;
        self.damage_rate_avg =
            finite_or_zero((self.damage_rate * 3.0 + self.damage_rate_avg) * 0.25);
        self.hostility = 0.0;
        self.ohrozeni = 0.0;
        self.anger = 0.0;
        self.fear = 0.0;
        self.provocation = 0.0;
    }
}

/// Owner parameters required by `AiLogs::compute_attitude`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AttitudeParams {
    pub moralka: f32,
    pub agresivita: f32,
    pub ohrozeni_scale: f32,
    pub anger_scale: f32,
    pub fear_scale: f32,
    pub energy: f32,
    pub max_energy: f32,
    pub game_time: u32,
}

impl Default for AttitudeParams {
    fn default() -> Self {
        Self {
            moralka: 0.5,
            agresivita: 0.5,
            ohrozeni_scale: 1.0,
            anger_scale: 1.0,
            fear_scale: 1.0,
            energy: 100.0,
            max_energy: 100.0,
            game_time: 0,
        }
    }
}

/// Snapshot of a tracked character's live state for `AiLogs::tick`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TrackedCharacterState {
    pub alive: bool,
    pub in_car: bool,
    pub has_weapon: bool,
    pub is_aimed: bool,
    pub last_fire_time: u32,
    pub world_pos: Vec3,
}

/// Event payload for `AiLogs::event`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AiLogEventInput {
    pub actor: u32,
    pub actor_type: u32,
    pub actor_faction: u32,
    pub event_id: u32,
    pub damage: f32,
}

/// Environment interface used by `AiLogs` methods (`Tick`, `Event`, `LooseDistant`).
pub trait AiLogsHost {
    fn game_time(&self) -> u32;
    fn owner_faction(&self) -> u32;
    fn owner_world_pos(&self) -> Vec3;
    fn attitude_params(&self) -> AttitudeParams;
    fn character_state(&self, actor: u32) -> TrackedCharacterState;
    fn is_visible(&self, actor: u32) -> bool;
    fn is_hearable(&self, actor: u32, sound_id: u32, any_id: bool) -> bool;
    fn is_smellable(&self, actor: u32, time: u32) -> bool;
    fn sniff_time(&self, actor: u32) -> Option<u32>;
    fn on_fight_modes_hit(&mut self, damage: f32, decrease: bool);
}

/// Per-entity character memory table (`ai_logs`, `jp_ai_actor_history.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct AiLogs {
    pub unknown_0: [u8; 0x20],
    pub logs: Vec<AiCharacterLog>,
    pub owner: u32,
}

impl Default for AiLogs {
    fn default() -> Self {
        Self {
            unknown_0: [0u8; 0x20],
            logs: Vec::new(),
            owner: ACTOR_ID_NONE,
        }
    }
}

impl Drop for AiLogs {
    fn drop(&mut self) {
        self.dispose();
    }
}

impl AiLogs {
    /// Port of `ai_logs::Init` (`Game.exe` `0x004f6ac0`, RVA `0xf6ac0`).
    pub fn init(&mut self, owner: u32) {
        self.owner = owner;
        self.logs.clear();
        self.unknown_0 = [0u8; 0x20];
    }

    /// Port of `ai_logs::~ai_logs` (`Game.exe` `0x0056f330`, RVA `0x16f330`).
    ///
    /// Releases the internal log vector backing storage and clears owner state.
    pub fn dispose(&mut self) {
        self.logs.clear();
        self.logs.shrink_to_fit();
        self.owner = ACTOR_ID_NONE;
    }

    /// Port of `ai_logs::Tick` (`Game.exe` `0x004f6b10`, RVA `0xf6b10`).
    pub fn tick(&mut self, host: &dyn AiLogsHost) {
        let time = host.game_time();
        let params = host.attitude_params();
        let mut i = self.logs.len();
        while i > 0 {
            i -= 1;
            let character = self.logs[i].character;
            let state = host.character_state(character);
            if !state.alive {
                if self.logs[i].encounters == VISLOG_NONE {
                    if time.wrapping_sub(self.logs[i].contact_time) > 20_000 {
                        self.logs.remove(i);
                    }
                } else if self.logs[i].contact_time > 0 {
                    self.logs[i].encounters = VISLOG_NONE;
                    self.logs[i].ohrozeni = 0.0;
                    self.logs[i].contact_time = time;
                } else {
                    self.logs.remove(i);
                }
                continue;
            }

            let mut dt = time.wrapping_sub(self.logs[i].contact_time);
            if dt == 0 {
                dt = 10;
            }
            let diff = finite_or_zero(self.logs[i].damage_taken - self.logs[i].damage_dealt);
            self.logs[i].damage_rate = finite_or_zero(diff * 0.01 * 1000.0 / (dt as f32));

            if self.logs[i].contact_end > 0 && self.logs[i].contact_end < time {
                self.logs[i].reset_encounter();
            }

            if self.logs[i].tick_time < time {
                self.logs[i].tick_time = time.wrapping_add(250);
                let recent_shot = time > 250 && time.wrapping_sub(state.last_fire_time) < 250;
                if host.is_visible(character) {
                    self.logs[i].seen_time = time;
                    if !state.in_car && state.has_weapon {
                        self.logs[i].armed_time = time;
                    }
                    if state.in_car && state.has_weapon && state.is_aimed {
                        self.logs[i].armed_time = time;
                    }
                    if recent_shot {
                        self.logs[i].shot_time = time;
                    }
                    if self.logs[i].contact_end.wrapping_sub(time) < 20_000 {
                        self.logs[i].contact_end = time.wrapping_add(20_000);
                    }
                } else if host.is_hearable(character, 0, true) {
                    self.logs[i].heard_time = time;
                    if self.logs[i].contact_end.wrapping_sub(time) < 20_000 {
                        self.logs[i].contact_end = time.wrapping_add(20_000);
                    }
                    if recent_shot {
                        self.logs[i].shot_time = time;
                    }
                } else {
                    if host.is_hearable(character, ARENA_SOUND_SHOT, false) && recent_shot {
                        self.logs[i].shot_time = time;
                    }
                    if host.is_smellable(character, time) {
                        self.logs[i].smelled_time = time;
                        if self.logs[i].contact_end.wrapping_sub(time) < 10_000 {
                            self.logs[i].contact_end = time.wrapping_add(10_000);
                        }
                    }
                }
                let mut log_copy = self.logs[i].clone();
                Self::compute_attitude(&mut log_copy, &params);
                self.logs[i] = log_copy;
            }
        }
    }

    /// Computes initial log relation from owner faction and other actor's faction.
    pub(crate) fn initial_relation(owner_faction: u32, kind: u32) -> u32 {
        match owner_faction {
            ENTITY_FACTION_3 => match kind {
                ENTITY_FACTION_POLICE | ENTITY_FACTION_3 => LOGREL_FRIEND,
                _ => LOGREL_NEUTRAL,
            },
            ENTITY_FACTION_FRIEND => match kind {
                ENTITY_FACTION_FRIEND | ENTITY_FACTION_DEFAULT => LOGREL_FRIEND,
                ENTITY_FACTION_MAFIOSO => LOGREL_ENEMY,
                ENTITY_FACTION_5 | ENTITY_FACTION_ARMED_DRIVER => LOGREL_SUSPECT,
                _ => LOGREL_NEUTRAL,
            },
            ENTITY_FACTION_POLICE => LOGREL_SUSPECT,
            ENTITY_FACTION_MAFIOSO => match kind {
                ENTITY_FACTION_FRIEND | ENTITY_FACTION_5 => LOGREL_ENEMY,
                ENTITY_FACTION_POLICE | ENTITY_FACTION_ARMED_DRIVER => LOGREL_SUSPECT,
                ENTITY_FACTION_MAFIOSO => LOGREL_FRIEND,
                _ => LOGREL_NEUTRAL,
            },
            ENTITY_FACTION_5 => match kind {
                ENTITY_FACTION_FRIEND | ENTITY_FACTION_DEFAULT | ENTITY_FACTION_3 => LOGREL_NEUTRAL,
                ENTITY_FACTION_POLICE | ENTITY_FACTION_ARMED_DRIVER => LOGREL_SUSPECT,
                ENTITY_FACTION_MAFIOSO => LOGREL_ENEMY,
                ENTITY_FACTION_5 => LOGREL_FRIEND,
                _ => LOGREL_NEUTRAL,
            },
            ENTITY_FACTION_ARMED_DRIVER => match kind {
                ENTITY_FACTION_FRIEND
                | ENTITY_FACTION_POLICE
                | ENTITY_FACTION_MAFIOSO
                | ENTITY_FACTION_5 => LOGREL_SUSPECT,
                ENTITY_FACTION_ARMED_DRIVER => LOGREL_FRIEND,
                _ => LOGREL_NEUTRAL,
            },
            _ => LOGREL_NEUTRAL,
        }
    }

    /// Port of `ai_logs::Event` (`Game.exe` `0x004f6ea0`, RVA `0xf6ea0`).
    pub fn event(&mut self, input: AiLogEventInput, host: &mut dyn AiLogsHost) {
        if input.actor == ACTOR_ID_NONE || self.owner == input.actor {
            return;
        }
        let now = host.game_time();
        let owner_faction = host.owner_faction();
        let idx = if let Some(pos) = self.logs.iter().position(|l| l.character == input.actor) {
            pos
        } else {
            let kind = if input.actor_type == ACTOR_PLAYER {
                ENTITY_FACTION_FRIEND
            } else if input.actor_type == ACTOR_ENTITY {
                input.actor_faction
            } else {
                ENTITY_FACTION_UNKNOWN
            };
            let relation = Self::initial_relation(owner_faction, kind);
            let mut log = AiCharacterLog::default();
            log.new_contact(input.actor, relation, now);
            self.logs.push(log);
            self.logs.len() - 1
        };

        self.logs[idx].event_time = now;
        match input.event_id {
            ENTITY_EVENT_ATTACKED => {
                self.logs[idx].event_hit(input.damage, now);
                host.on_fight_modes_hit(input.damage, true);
            }
            ENTITY_EVENT_UNDER_ATTACK => {
                self.logs[idx].event_friend_hit(input.damage, now);
            }
            ENTITY_EVENT_HIT_ENEMY => {
                self.logs[idx].event_enemy_hit(input.damage, now);
                host.on_fight_modes_hit(input.damage, false);
            }
            ENTITY_EVENT_SEE => {
                self.logs[idx].event_visual_con(true, now);
            }
            ENTITY_EVENT_LOST_SIGHT => {
                self.logs[idx].event_visual_con(false, now);
            }
            ENTITY_EVENT_HEAR_SHOT | ENTITY_EVENT_HEAR_STEP => {
                self.logs[idx].event_sound_con(now);
            }
            ENTITY_EVENT_AVOID => {
                if input.actor_type == ACTOR_DOG {
                    self.logs[idx].provocation += 500.0;
                }
                if self.logs[idx].relation != LOGREL_FRIEND {
                    if input.actor_type == ACTOR_PLAYER && owner_faction == ENTITY_FACTION_3 {
                        return;
                    }
                    self.logs[idx].provocation += 5.0;
                }
            }
            ENTITY_EVENT_SPAWN_POLICE => {
                self.logs[idx].relation = LOGREL_ENEMY;
            }
            ENTITY_EVENT_THROWN_FROM_CAR => {
                let hit_event = AiLogEventInput {
                    actor: input.actor,
                    actor_type: input.actor_type,
                    actor_faction: input.actor_faction,
                    event_id: ENTITY_EVENT_ATTACKED,
                    damage: 25.0,
                };
                self.event(hit_event, host);
                self.event(hit_event, host);
            }
            ENTITY_EVENT_SEE_CORPSE => {
                let evt_time = self.logs[idx].event_time;
                match self.logs[idx].relation {
                    LOGREL_FRIEND => {
                        self.logs[idx].ohrozeni = 2.0;
                        self.logs[idx].encounters = VISLOG_NONE;
                        self.logs[idx].contact_time = evt_time;
                    }
                    LOGREL_ENEMY => {
                        self.logs[idx].ohrozeni = 0.0;
                        self.logs[idx].encounters = VISLOG_NONE;
                        self.logs[idx].contact_time = evt_time;
                    }
                    _ => {
                        self.logs[idx].ohrozeni = 1.0;
                        self.logs[idx].encounters = VISLOG_NONE;
                        self.logs[idx].contact_time = evt_time;
                    }
                }
            }
            _ => {}
        }
    }

    /// Port of `ai_logs::GetAimingWeight` (`Game.exe` `0x004f7270`, RVA `0xf7270`).
    pub fn get_aiming_weight(log: &AiCharacterLog, game_time: u32) -> f32 {
        if log.armed_time == 0 {
            return 0.0;
        }
        let elapsed = game_time.wrapping_sub(log.armed_time) as f32;
        clamp_non_negative(1.25 - elapsed / 5000.0)
    }

    /// Port of `ai_logs::GetShootingWeight` (`Game.exe` `0x004f72e0`, RVA `0xf72e0`).
    pub fn get_shooting_weight(log: &AiCharacterLog, game_time: u32) -> f32 {
        if log.shot_time == 0 {
            return 0.0;
        }
        let elapsed = game_time.wrapping_sub(log.shot_time) as f32;
        clamp_non_negative(1.25 - elapsed / 20_000.0)
    }

    /// Port of `ai_logs::ComputeAttitude` (`Game.exe` `0x004f7350`, RVA `0xf7350`).
    pub fn compute_attitude(log: &mut AiCharacterLog, params: &AttitudeParams) {
        let moralka = finite_or_zero(params.moralka);
        let agresivita = finite_or_zero(params.agresivita);
        let damage_rate = finite_or_zero(log.damage_rate);
        let provocation = finite_or_zero(log.provocation);

        let raw_hostility = if moralka >= 0.5 {
            if damage_rate >= 0.0 {
                1.0 + damage_rate * (1.5 - moralka)
            } else {
                1.0 + damage_rate * (moralka + 0.5)
            }
        } else if damage_rate >= 0.0 {
            1.0 + 2.0 * (damage_rate * (1.0 - moralka))
        } else {
            1.0 + damage_rate * (moralka + 0.5)
        };
        log.hostility = clamp_non_negative(raw_hostility);

        let shoot =
            clamp_non_negative(Self::get_shooting_weight(log, params.game_time) * log.hostility);
        let aim = clamp_non_negative(
            (1.0 - shoot) * (Self::get_aiming_weight(log, params.game_time) * log.hostility),
        );
        let rest = clamp_non_negative(1.0 - shoot - aim);

        let rel_idx = (log.relation as usize).min(EXPOSURE_TABLE.len() - 1);
        let exposure = EXPOSURE_TABLE[rel_idx];
        let ohrozeni_raw = rest * exposure[0] + aim * exposure[1] + shoot * exposure[2];
        log.ohrozeni = finite_or_zero(ohrozeni_raw * finite_or_zero(params.ohrozeni_scale));

        let energy_ratio = if params.max_energy.is_finite()
            && params.max_energy > 0.0
            && params.energy.is_finite()
        {
            params.energy / params.max_energy
        } else {
            1.0
        };
        let wounds = finite_or_zero(0.5 * (1.0 - energy_ratio));

        let anger_base = (agresivita + 0.5) * (log.ohrozeni + provocation * 0.05);
        log.anger = finite_or_zero(anger_base * finite_or_zero(params.anger_scale));

        let fear_base = 2.0 * ((1.0 - moralka) * (log.ohrozeni + wounds));
        log.fear = finite_or_zero(fear_base * finite_or_zero(params.fear_scale));
    }

    /// Port of `ai_logs::hasLog` (`Game.exe` `0x004f7780`, RVA `0xf7780`).
    pub fn has_log(&self, act: u32, relation_out: Option<&mut u32>) -> bool {
        for log in &self.logs {
            if log.character == act {
                if let Some(out) = relation_out {
                    *out = log.relation;
                }
                return true;
            }
        }
        false
    }

    /// Port of `ai_logs::GetLog` (`Game.exe` `0x004f77f0`, RVA `0xf77f0`).
    pub fn get_log(&self, act: u32) -> Option<&AiCharacterLog> {
        self.logs.iter().find(|log| log.character == act)
    }

    /// Mutable counterpart to `get_log`.
    pub fn get_log_mut(&mut self, act: u32) -> Option<&mut AiCharacterLog> {
        self.logs.iter_mut().find(|log| log.character == act)
    }

    /// Port of `ai_logs::GetMaxAngryCharacter` (`Game.exe` `0x004f7850`, RVA `0xf7850`).
    pub fn get_max_angry_character(&self) -> Option<&AiCharacterLog> {
        let mut max = -666.0f32;
        let mut best: Option<usize> = None;
        for (i, log) in self.logs.iter().enumerate() {
            if log.encounters != VISLOG_NONE && log.contact_time > 0 && max < log.anger {
                max = log.anger;
                best = Some(i);
            }
        }
        best.map(|i| &self.logs[i])
    }

    /// Port of `ai_logs::GetMaxFearCharacter` (`Game.exe` `0x004f78e0`, RVA `0xf78e0`).
    pub fn get_max_fear_character(&self) -> Option<&AiCharacterLog> {
        let mut max = -666.0f32;
        let mut best: Option<usize> = None;
        for (i, log) in self.logs.iter().enumerate() {
            if log.encounters != VISLOG_NONE && log.contact_time > 0 && max < log.fear {
                max = log.fear;
                best = Some(i);
            }
        }
        best.map(|i| &self.logs[i])
    }

    /// Port of `ai_logs::GetMaxDeathCharacter` (`Game.exe` `0x004f7970`, RVA `0xf7970`).
    pub fn get_max_death_character(&self) -> Option<&AiCharacterLog> {
        let mut max = -666.0f32;
        let mut best: Option<usize> = None;
        for (i, log) in self.logs.iter().enumerate() {
            if log.encounters == VISLOG_NONE && log.contact_time > 0 && max < log.ohrozeni {
                max = log.ohrozeni;
                best = Some(i);
            }
        }
        best.map(|i| &self.logs[i])
    }

    /// Port of `ai_logs::GetMaxOhrozeni` (`Game.exe` `0x004f7a00`, RVA `0xf7a00`).
    pub fn get_max_ohrozeni(&self) -> f32 {
        let mut max = -666.0f32;
        let mut best: Option<usize> = None;
        for (i, log) in self.logs.iter().enumerate() {
            if log.encounters != VISLOG_NONE && log.contact_time > 0 && max < log.ohrozeni {
                max = log.ohrozeni;
                best = Some(i);
            }
        }
        best.map_or(0.0, |i| self.logs[i].ohrozeni)
    }

    /// Port of `ai_logs::Destroy` (`Game.exe` `0x004f7a90`, RVA `0xf7a90`).
    pub fn destroy(&mut self, act: u32) {
        let mut i = self.logs.len();
        while i > 0 {
            i -= 1;
            if self.logs[i].character == act {
                self.logs.remove(i);
                return;
            }
        }
    }

    /// Port of `ai_logs::LooseDistant` (`Game.exe` `0x004f7b30`, RVA `0xf7b30`).
    ///
    /// Preserves the original's cross-iteration `far_count` accumulator behavior:
    /// once three conditions are met, subsequent entries in the reverse pass also reset.
    pub fn loose_distant(&mut self, host: &dyn AiLogsHost) {
        let mut far_count: u32 = 0;
        let time = host.game_time();
        let owner_pos = host.owner_world_pos();
        let mut i = self.logs.len();
        while i > 0 {
            i -= 1;
            let character = self.logs[i].character;
            if character == ACTOR_ID_NONE {
                continue;
            }
            if time.wrapping_sub(self.logs[i].seen_time) > 15_000 {
                far_count = far_count.saturating_add(1);
            }
            if time.wrapping_sub(self.logs[i].heard_time) > 5_000 {
                far_count = far_count.saturating_add(1);
            }
            if let Some(sniff_t) = host.sniff_time(character) {
                if time.wrapping_sub(sniff_t) > 10_000 {
                    far_count = far_count.saturating_add(1);
                }
            } else {
                far_count = far_count.saturating_add(1);
            }
            let char_pos = host.character_state(character).world_pos;
            let diff = char_pos - owner_pos;
            if diff.square() > 40_000.0 {
                far_count = far_count.saturating_add(1);
            }
            if far_count > 2 {
                self.logs[i].reset_encounter();
            }
        }
    }
}

// ============================================================================
// Part 2: ai_fight_modes (jp_ai_entity.cpp)
// ============================================================================

/// Corner cover descriptor matching `ai_corner_hide_info`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AiCornerHideInfo {
    pub pos: Vec3,
    pub dir: Vec3,
    pub corner_id: u32,
    pub side: u32,
    pub distance: f32,
}

/// Per-mode weights and runtime score state matching `ai_fight_mode`.
#[derive(Debug, Clone, PartialEq)]
pub struct AiFightMode {
    pub weight: [f32; 5],
    pub score: f32,
    pub hit_stat: f32,
    pub priority: f32,
    pub last_time: u32,
    pub preffer: f32,
    pub preffer_time: u32,
    pub finish_requested: bool,
    pub corner_info: Option<Box<AiCornerHideInfo>>,
}

impl Default for AiFightMode {
    fn default() -> Self {
        Self {
            weight: [0.0; 5],
            score: 0.0,
            hit_stat: 0.0,
            priority: 0.0,
            last_time: 0,
            preffer: 0.0,
            preffer_time: 0,
            finish_requested: false,
            corner_info: None,
        }
    }
}

/// Summary of the currently active base job inspected by `AiFightModes::select`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BaseFightJob {
    pub action_type: u32,
    pub target: u32,
}

/// Host callbacks required by `AiFightModes::tick` and `AiFightModes::select`.
pub trait AiFightModesHost {
    fn game_time(&self) -> u32;
    fn weapon_is_armed(&self) -> bool;
    fn weapon_get_ready(&self) -> f32;
    fn owner_world_pos(&self) -> Vec3;
    fn actor_world_pos(&self, actor: u32) -> Option<Vec3>;
    fn actor_type(&self, actor: u32) -> u32;
    fn human_in_car(&self, actor: u32) -> bool;
    fn find_corner_near(&self, from: Vec3, to: Vec3) -> Option<AiCornerHideInfo>;
    fn base_job(&self) -> Option<BaseFightJob>;
    fn start_normal_fight(
        &mut self,
        target: u32,
        owner: u32,
        path_range: f32,
        way_mode: u32,
    ) -> u32;
    fn start_crouch_fight(&mut self, target: u32, owner: u32, range: f32, flags: u32) -> u32;
    fn start_corner_fight(&mut self, target: u32, corner_info: Option<AiCornerHideInfo>) -> u32;
    fn add_car_jump_modifier(&mut self, flags: u32, job_uid: u32);
    fn clear_actions(&mut self, reset_uid: bool);
    fn set_anger_scale(&mut self, modifier: AiModifier);
}

/// Fight-mode evaluator and job selector (`ai_fight_modes`, `jp_ai_entity.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct AiFightModes {
    pub modes: [AiFightMode; FIGHTMODES],
    pub mode: usize,
    pub prev_mode: usize,
    pub cycle: usize,
    pub next_time: u32,
    pub enemy: u32,
    pub owner: u32,
}

impl Default for AiFightModes {
    fn default() -> Self {
        Self {
            modes: std::array::from_fn(|_| AiFightMode::default()),
            mode: FIGHTMODE_NONE,
            prev_mode: FIGHTMODE_NONE,
            cycle: FIGHTMODE_NONE,
            next_time: 0,
            enemy: ACTOR_ID_NONE,
            owner: ACTOR_ID_NONE,
        }
    }
}

impl AiFightModes {
    /// Port of `ai_fight_modes::Init` (`Game.exe` `0x0052ea10`, RVA `0x12ea10`).
    pub fn init(&mut self, owner: u32) {
        self.owner = owner;
        self.invalidate();
        for (i, mode) in self.modes.iter_mut().enumerate() {
            mode.last_time = 0;
            mode.preffer_time = 0;
            mode.preffer = 0.0;
            mode.finish_requested = false;
            mode.score = 0.0;
            mode.hit_stat = 0.0;
            mode.priority = 1.0;
            match i {
                FIGHTMODE_NORMAL => {
                    mode.corner_info = None;
                    mode.weight = [0.5, 0.1, 0.5, 0.1, -0.5];
                }
                FIGHTMODE_CROUCH => {
                    mode.corner_info = None;
                    mode.weight = [0.35, 0.35, 0.5, 0.75, -0.5];
                }
                FIGHTMODE_CORNER => {
                    mode.corner_info = Some(Box::new(AiCornerHideInfo::default()));
                    mode.weight = [0.4, 0.9, 0.9, 1.0, -0.45];
                }
                FIGHTMODE_UNKNOWN_3 => {
                    mode.corner_info = None;
                    mode.weight = [-0.5, -1.0, 0.5, 1.0, -0.5];
                }
                FIGHTMODE_UNKNOWN_4 => {
                    mode.corner_info = None;
                    mode.weight = [0.0, 0.0, -100.0, -1000.0, 0.0];
                }
                FIGHTMODE_NONE => {
                    mode.corner_info = None;
                    mode.weight = [0.1, 0.1, 0.1, 0.0, 0.0];
                }
                _ => {}
            }
        }
    }

    /// Port of `ai_fight_modes::Destroy` (`Game.exe` `0x0052eb50`, RVA `0x12eb50`).
    pub fn destroy(&mut self) {
        self.modes[FIGHTMODE_CORNER].corner_info = None;
    }

    /// Port of `ai_fight_modes::SetEnemy` (`Game.exe` `0x0052eb80`, RVA `0x12eb80`).
    pub fn set_enemy(&mut self, act: u32, game_time: u32) {
        if act != self.enemy {
            self.invalidate();
            self.enemy = act;
            self.preffer_mode(FIGHTMODE_CORNER, 5.0, game_time);
            self.preffer_mode(FIGHTMODE_CROUCH, 1.5, game_time);
        }
    }

    /// Port of `ai_fight_modes::Invalidate` (`Game.exe` `0x0052ebc0`, RVA `0x12ebc0`).
    pub fn invalidate(&mut self) {
        for mode in &mut self.modes {
            mode.hit_stat = 0.0;
            mode.priority = 0.0;
            mode.score = 0.0;
        }
        self.enemy = ACTOR_ID_NONE;
        self.prev_mode = FIGHTMODE_NONE;
        self.cycle = FIGHTMODE_NONE;
        self.mode = FIGHTMODE_NONE;
        self.next_time = 0;
    }

    /// Port of `ai_fight_modes::Tick` (`Game.exe` `0x0052ec00`, RVA `0x12ec00`).
    pub fn tick(&mut self, situation: &[f32; 4], host: &dyn AiFightModesHost) {
        if !host.weapon_is_armed() {
            self.prev_mode = self.mode;
            self.mode = FIGHTMODE_NORMAL;
            return;
        }

        let ready = finite_or_zero(host.weapon_get_ready());
        let sit = [
            finite_or_zero(situation[0]),
            finite_or_zero(situation[1]),
            finite_or_zero(situation[2]),
            finite_or_zero(situation[3]),
        ];
        let mut repeat = if self.next_time == 0 { FIGHTMODES } else { 0 };
        let now = host.game_time();

        loop {
            if self.next_time < now {
                self.cycle = self.cycle.wrapping_add(1) % FIGHTMODES;
                self.next_time = now.wrapping_add(500);
                let cycle = self.cycle;

                match cycle {
                    FIGHTMODE_NORMAL => {
                        self.modes[cycle].priority = 1.0;
                    }
                    FIGHTMODE_CROUCH => {
                        self.modes[cycle].priority = ready + 1.0;
                    }
                    FIGHTMODE_CORNER => {
                        self.modes[cycle].priority = 0.0;
                        let from = host.owner_world_pos();
                        if let Some(to) = host.actor_world_pos(self.enemy) {
                            if (from - to).square() < 16.0 {
                                self.modes[cycle].priority = 0.0;
                            } else if let Some(found) = host.find_corner_near(from, to) {
                                let distance = finite_or_zero(found.distance);
                                if let Some(slot) = self.modes[cycle].corner_info.as_mut() {
                                    **slot = found;
                                } else {
                                    self.modes[cycle].corner_info = Some(Box::new(found));
                                }
                                let p = (10.0 - distance) * 0.1 * (ready + 1.0);
                                self.modes[cycle].priority = clamp_non_negative(p);
                            }
                        }
                    }
                    FIGHTMODE_UNKNOWN_3 | FIGHTMODE_UNKNOWN_4 => {
                        self.modes[cycle].priority = 0.0;
                    }
                    FIGHTMODE_NONE => {
                        self.modes[cycle].priority = 0.1;
                    }
                    _ => {}
                }

                let since =
                    clamp_unit((now.wrapping_sub(self.modes[cycle].last_time) as f32) / 10_000.0);
                let fresh = clamp_unit(
                    1.0 - (now.wrapping_sub(self.modes[cycle].preffer_time) as f32) / 10_000.0,
                );
                let preffer = finite_or_zero(self.modes[cycle].preffer);
                self.modes[cycle].priority =
                    finite_or_zero((fresh * preffer + 1.0) * self.modes[cycle].priority);

                if self.modes[cycle].priority > 0.0001 {
                    let w = self.modes[cycle].weight;
                    let dot = sit[0] * w[0] + sit[1] * w[1] + sit[2] * w[2] + sit[3] * w[3];
                    self.modes[cycle].score =
                        finite_or_zero((since * self.modes[cycle].priority) * dot);
                } else {
                    self.modes[cycle].score = 0.0;
                }
                self.modes[cycle].score =
                    clamp_non_negative(self.modes[cycle].score - self.modes[cycle].hit_stat);
            }

            if repeat == 0 {
                break;
            }
            repeat -= 1;
            self.next_time = 0;
        }

        let mut best = -1000.0f32;
        let mut best_mode = FIGHTMODE_NONE;
        for (i, m) in self.modes.iter().enumerate() {
            if m.score > best {
                best = m.score;
                best_mode = i;
            }
        }
        if self.prev_mode != self.mode && self.prev_mode < FIGHTMODES {
            self.modes[self.prev_mode].last_time = now;
        }
        self.prev_mode = self.mode;
        self.mode = best_mode;
    }

    /// Port of `ai_fight_modes::Hit` (`Game.exe` `0x0052f070`, RVA `0x12f070`).
    pub fn hit(&mut self, amount: f32, decrease: bool) {
        if self.mode >= FIGHTMODES {
            return;
        }
        let delta = finite_or_zero(amount) * self.modes[self.mode].weight[4] * 0.01;
        if decrease {
            self.modes[self.mode].hit_stat = finite_or_zero(self.modes[self.mode].hit_stat - delta);
        } else {
            self.modes[self.mode].hit_stat = finite_or_zero(self.modes[self.mode].hit_stat + delta);
        }
    }

    /// Port of `ai_fight_modes::Select` (`Game.exe` `0x0052f0b0`, RVA `0x12f0b0`).
    pub fn select(&mut self, host: &mut dyn AiFightModesHost) {
        let act = self.enemy;
        if act == ACTOR_ID_NONE {
            return;
        }
        let job = host.base_job();
        match self.mode {
            FIGHTMODE_NORMAL => {
                if matches!(
                    job,
                    Some(j) if j.action_type == AIACTION_NORMALFIGHT && j.target == act
                ) {
                    return;
                }
                let path_range = if host.weapon_is_armed() { 5.0 } else { 2.0 };
                let uid = host.start_normal_fight(act, self.owner, path_range, ENTITY_AI_WEBF);
                host.add_car_jump_modifier(CARJUMPF_ASKED, uid);
            }
            FIGHTMODE_CROUCH => {
                if matches!(
                    job,
                    Some(j) if j.action_type == AIACTION_CROUCHFIGHT && j.target == act
                ) {
                    return;
                }
                let actor_type = host.actor_type(act);
                let is_human = actor_type == ACTOR_ENTITY || actor_type == ACTOR_PLAYER;
                let flags = if is_human && host.human_in_car(act) {
                    CROUCHFIGHTF_STAND
                } else {
                    0
                };
                let uid = host.start_crouch_fight(act, self.owner, 15.0, flags);
                host.add_car_jump_modifier(CARJUMPF_ASKED, uid);
            }
            FIGHTMODE_CORNER => {
                if matches!(
                    job,
                    Some(j) if j.action_type == AIACTION_CORNERFIGHT && j.target == act
                ) {
                    return;
                }
                let info = self.modes[FIGHTMODE_CORNER].corner_info.as_deref().copied();
                let uid = host.start_corner_fight(act, info);
                host.add_car_jump_modifier(CARJUMPF_ASKED, uid);
            }
            FIGHTMODE_NONE => {
                host.clear_actions(false);
                for m in &mut self.modes {
                    m.hit_stat = 0.0;
                }
                let now = host.game_time();
                self.preffer_mode(FIGHTMODE_CROUCH, 10.0, now);
                self.preffer_mode(FIGHTMODE_CORNER, -10.0, now);
                let time = 10_000u32;
                host.set_anger_scale(AiModifier {
                    value: 2.0,
                    rate: -1.0 / (time as f32),
                    time,
                });
            }
            _ => {}
        }
    }

    /// Port of `ai_fight_modes::GetHitStat` (`Game.exe` `0x0052f2e0`, RVA `0x12f2e0`).
    pub fn get_hit_stat(&self, mode: usize) -> f32 {
        self.modes.get(mode).map_or(0.0, |m| m.hit_stat)
    }

    /// Port of `ai_fight_modes::PrefferMode` (`Game.exe` `0x0052f300`, RVA `0x12f300`).
    pub fn preffer_mode(&mut self, mode: usize, amount: f32, game_time: u32) {
        if let Some(slot) = self.modes.get_mut(mode) {
            slot.preffer_time = game_time;
            slot.preffer = finite_or_zero(amount);
            self.next_time = 0;
        }
    }

    /// Port of `ai_fight_modes::FinishMode` (`Game.exe` `0x0052f340`, RVA `0x12f340`).
    pub fn finish_mode(&mut self) {
        self.prev_mode = FIGHTMODE_NONE;
        self.next_time = 0;
    }

    /// Port of `ai_fight_modes::RequestFinishMode` (`Game.exe` `0x0052f360`, RVA `0x12f360`).
    pub fn request_finish_mode(&mut self, mode: usize) {
        if let Some(slot) = self.modes.get_mut(mode) {
            slot.finish_requested = true;
        }
    }

    /// Port of `ai_fight_modes::ModeMustFinish` (`Game.exe` `0x0052f380`, RVA `0x12f380`).
    pub fn mode_must_finish(&mut self, mode: usize) -> bool {
        if let Some(slot) = self.modes.get_mut(mode) {
            if slot.finish_requested {
                slot.finish_requested = false;
                return true;
            }
        }
        false
    }

    /// Port of `ai_fight_modes::ForceMode` (`Game.exe` `0x0052f3a0`, RVA `0x12f3a0`).
    pub fn force_mode(&mut self, mode: usize, act: u32, game_time: u32) {
        self.set_enemy(act, game_time);
        if mode < FIGHTMODES {
            self.mode = mode;
            self.prev_mode = mode;
        }
    }
}

// ============================================================================
// Part 3: C_shvestky & S_shvestky (C_shvestky.h / C_shvestky.cpp)
// ============================================================================

/// Weapon / inventory item matching `S_GameItem`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PoliceGameItem {
    pub id: u32,
    pub ammo_loaded: i32,
    pub ammo_spare: i32,
}

/// Collision descriptor passed to `PoliceManager::car_collision`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PoliceCollisionHeader {
    pub flags: u32,
    pub owner_type: Option<u32>,
}

/// Watched-human record matching `C_shvestky::S_shvestky`.
#[derive(Debug, Clone, PartialEq)]
pub struct PoliceRecord {
    pub human: u32,
    pub car: Option<u32>,
    pub flags: u16,
    pub flags2: u16,
    pub car_steal_time: i32,
    pub fire_time: i32,
    pub illegal_path_time: i16,
    pub collision_time: i32,
    pub crash_time: i32,
    pub boxing_time: i32,
    pub signal_time: i32,
    pub offenses: i32,
    pub block_way: bool,
    pub pos: Vec2,
    pub state: u16,
    pub new_state: u16,
    pub hits_time: i32,
    pub wanted_time: i32,
    pub wanted_time_start: i32,
    pub hits: i32,
    pub alerted: bool,
    pub nevi: bool,
    pub known_car: Option<u32>,
    pub known_on_foot: bool,
    pub support_level: i32,
    pub rammed_car: Option<u32>,
    pub reason: i32,
    pub run_over: i32,
    pub hard_ram: bool,
    pub nasrany: Vec<u32>,
}

impl Default for PoliceRecord {
    fn default() -> Self {
        Self {
            human: ACTOR_ID_NONE,
            car: None,
            flags: 0,
            flags2: 0,
            car_steal_time: 0,
            fire_time: 0,
            illegal_path_time: 0,
            collision_time: 0,
            crash_time: 0,
            boxing_time: 0,
            signal_time: 0,
            offenses: 0,
            block_way: false,
            pos: Vec2::default(),
            state: SHVSTATE_NONE,
            new_state: SHVSTATE_NONE,
            hits_time: -1,
            wanted_time: -1,
            wanted_time_start: 0,
            hits: 0,
            alerted: false,
            nevi: false,
            known_car: None,
            known_on_foot: false,
            support_level: 0,
            rammed_car: None,
            reason: -1,
            run_over: 0,
            hard_ram: false,
            nasrany: Vec::new(),
        }
    }
}

impl PoliceRecord {
    /// Port of `C_shvestky::S_shvestky::AddNasrany` (`Game.exe` `0x0049f5d0`, RVA `0x9f5d0`).
    ///
    /// Adds an actor angry at this human if not already present.
    pub fn add_nasrany(&mut self, act: u32) {
        let mut i = self.nasrany.len();
        while i > 0 {
            i -= 1;
            if self.nasrany[i] == act {
                return;
            }
        }
        self.nasrany.push(act);
    }
}

/// Road-block vehicle pool slot matching `C_shvestky::S_road_block_car`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoadBlockCar {
    pub car: u32,
    pub model_name: String,
    pub free: bool,
    pub big: bool,
}

/// Road-block spike-strip pool slot matching `C_shvestky::S_road_block_iris`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoadBlockIris {
    pub actor: u32,
    pub free: bool,
}

/// Road-block police-entity pool slot matching `C_shvestky::S_road_block_enemy`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoadBlockEnemy {
    pub actor: u32,
    pub free: bool,
}

/// World/engine bridge required by `PoliceManager` (`C_shvestky`) methods.
pub trait PoliceWorldHost {
    fn init_frames(&self) -> u32;
    fn player_id(&self) -> u32;
    fn is_game_done(&self) -> bool;
    fn all_pedestrians_visible(&self) -> bool;
    fn active_camera_pos(&self) -> Vec3;
    fn actor_world_pos(&self, actor: u32) -> Vec3;
    fn rnd(&mut self, bound: u32) -> u32;
    fn test_line_ground(
        &self,
        origin: Vec3,
        dir: Vec3,
        col_flags: u32,
        col_flags2: u32,
    ) -> Option<Vec3>;

    fn frame_set_on(&mut self, actor: u32, on: bool);
    fn frame_set_pos(&mut self, actor: u32, pos: Vec3);
    fn frame_set_dir(&mut self, actor: u32, dir: Vec3, roll: f32);
    fn frame_update(&mut self, actor: u32);
    fn scene_set_frame_sector(&mut self, actor: u32);

    fn car_reset(&mut self, car: u32, param: f32, full: bool);
    fn car_rebirth(&mut self, car: u32);
    fn car_deactivate(&mut self, car: u32, mode: u32);
    fn car_set_light(&mut self, car: u32, on: bool);
    fn car_set_indicator_auto(&mut self, car: u32, on: bool);
    fn car_set_indicator_l(&mut self, car: u32, on: bool);
    fn car_set_indicator_r(&mut self, car: u32, on: bool);
    fn actor_set_not_saved(&mut self, actor: u32, not_saved: bool);

    fn iris_activate(&mut self, iris: u32);
    fn iris_rebirth(&mut self, iris: u32);

    fn enemy_activate(&mut self, enemy: u32);
    fn enemy_deactivate(&mut self, enemy: u32);
    fn enemy_reset(&mut self, enemy: u32);
    fn enemy_reset_state(&mut self, enemy: u32);
    fn enemy_rebirth(&mut self, enemy: u32);
    fn enemy_inventory_insert(&mut self, enemy: u32, item: PoliceGameItem, select: bool);
    fn enemy_inventory_select_by_id(&mut self, enemy: u32, item_id: u32);
    fn enemy_change_weapon_model(&mut self, enemy: u32);

    fn intern_temp_act_add(&mut self, actor: u32);
    fn intern_temp_act_del(&mut self, actor: u32);
    fn clear_frame_from_fire_hole(&mut self, actor: u32);
    fn scratch_delete_from_car(&mut self, car: u32);
    fn radar_add_car(&mut self, car: u32, color: u32);
    fn console_add_text_by_id(&mut self, text_id: u32, color: u32);
    fn police_invalidate_actor(&mut self, actor: u32);
    fn spawn_free_police_pedestrian_from_enemy(&mut self, enemy: u32, police_kind: u8);
}

/// Police manager matching `C_shvestky`.
#[derive(Debug, Clone, PartialEq)]
pub struct PoliceManager {
    pub active: bool,
    pub records_timer: PeriodicTimer,
    pub speed_limit: f32,
    pub speed_limit_arrest: f32,
    pub arresting_player: bool,
    pub records: Vec<PoliceRecord>,
    pub road_block_cars: Vec<RoadBlockCar>,
    pub road_block_irises: Vec<RoadBlockIris>,
    pub road_block_enemies: Vec<RoadBlockEnemy>,
}

impl Default for PoliceManager {
    fn default() -> Self {
        let mut records_timer = PeriodicTimer::default();
        records_timer.reset(330);
        Self {
            active: false,
            records_timer,
            speed_limit: 17.0,
            speed_limit_arrest: 28.0,
            arresting_player: false,
            records: Vec::new(),
            road_block_cars: Vec::new(),
            road_block_irises: Vec::new(),
            road_block_enemies: Vec::new(),
        }
    }
}

impl PoliceManager {
    fn get_temp_iris(&mut self) -> Option<u32> {
        let mut i = self.road_block_irises.len();
        while i > 0 {
            i -= 1;
            if self.road_block_irises[i].free {
                self.road_block_irises[i].free = false;
                return Some(self.road_block_irises[i].actor);
            }
        }
        None
    }

    fn get_temp_enemy(&mut self, host: &mut dyn PoliceWorldHost) -> Option<u32> {
        let mut count: u32 = 0;
        let mut i = self.road_block_enemies.len();
        while i > 0 {
            i -= 1;
            if self.road_block_enemies[i].free {
                count = count.saturating_add(1);
            }
        }
        if count == 0 {
            return None;
        }
        let mut which = host.rnd(count) % count;
        let mut i = self.road_block_enemies.len();
        while i > 0 {
            i -= 1;
            if self.road_block_enemies[i].free {
                if which == 0 {
                    self.road_block_enemies[i].free = false;
                    return Some(self.road_block_enemies[i].actor);
                }
                which -= 1;
            }
        }
        None
    }

    /// Port of `C_shvestky::CarCollision` (`Game.exe` `0x0049cc90`, RVA `0x9cc90`).
    pub fn car_collision(
        &mut self,
        car: u32,
        coll: Option<&PoliceCollisionHeader>,
        force: f32,
        host: &dyn PoliceWorldHost,
    ) {
        if host.init_frames() < 10 {
            return;
        }
        if car == ACTOR_ID_NONE || !self.active {
            return;
        }
        let safe_force = finite_or_zero(force);
        let mut i = self.records.len();
        while i > 0 {
            i -= 1;
            if self.records[i].car != Some(car) {
                continue;
            }
            let rec = &mut self.records[i];
            let mut time: f32 = 0.0;
            match coll {
                None => {
                    rec.flags |= SHVF_CRASH_OBJECT;
                    rec.flags2 |= SHVF_CRASH_OBJECT;
                    time = (safe_force as i32) as f32;
                }
                Some(header)
                    if (header.flags & COLLHF_DYNAMIC) != 0 && header.owner_type.is_some() =>
                {
                    let owner_type = header.owner_type.unwrap_or(0);
                    match owner_type {
                        ACTOR_PLAYER | ACTOR_DON_OCAS | ACTOR_ENTITY => {
                            if safe_force > 2.8 {
                                rec.flags |= SHVF_CRASH_HUMAN;
                                rec.flags2 |= SHVF_CRASH_HUMAN;
                                if rec.new_state < SHVSTATE_KILL {
                                    if rec.run_over > 5 {
                                        rec.new_state = SHVSTATE_KILL;
                                    } else if safe_force < 8.3 {
                                        rec.new_state = SHVSTATE_FINE;
                                    } else {
                                        rec.new_state = SHVSTATE_ARREST;
                                    }
                                    if rec.hits_time < 0 {
                                        rec.hits_time = 5000;
                                        rec.hits = 1;
                                    } else {
                                        rec.hits = rec.hits.saturating_add(1);
                                    }
                                    rec.reason = SHVREASON_CRASH;
                                }
                                time = 2000.0;
                            }
                        }
                        ACTOR_CAR => {
                            if safe_force > 4.2 {
                                rec.flags |= SHVF_CRASH_CAR;
                                rec.flags2 |= SHVF_CRASH_CAR;
                                if safe_force > 13.9 {
                                    if rec.new_state < SHVSTATE_ARREST {
                                        rec.new_state = SHVSTATE_ARREST;
                                        rec.reason = SHVREASON_CRASH;
                                    }
                                } else if rec.new_state < SHVSTATE_FINE {
                                    rec.new_state = SHVSTATE_FINE;
                                    rec.reason = SHVREASON_CRASH;
                                }
                                time = 1000.0;
                            }
                        }
                        _ => {
                            if safe_force > 8.3 {
                                rec.flags |= SHVF_CRASH_OBJECT;
                                rec.flags2 |= SHVF_CRASH_OBJECT;
                                if safe_force > 19.4 {
                                    if rec.new_state < SHVSTATE_ARREST {
                                        rec.new_state = SHVSTATE_ARREST;
                                        rec.reason = SHVREASON_CRASH;
                                    }
                                } else if rec.new_state < SHVSTATE_FINE {
                                    rec.new_state = SHVSTATE_FINE;
                                    rec.reason = SHVREASON_CRASH;
                                }
                                time = 500.0;
                            }
                        }
                    }
                }
                Some(_) => {
                    rec.flags |= SHVF_CRASH_OBJECT;
                    rec.flags2 |= SHVF_CRASH_OBJECT;
                    time = (safe_force as i32) as f32;
                }
            }

            if time > (rec.collision_time as f32) {
                rec.collision_time = time as i32;
            }
            if rec.collision_time > 4000 {
                rec.collision_time = 4000;
            }
            let next_crash = finite_or_zero(time + time + (rec.crash_time as f32)) as i32;
            rec.crash_time = next_crash.min(20_000);
            return;
        }
    }

    /// Port of `C_shvestky::CreateCar` (`Game.exe` `0x0049d5f0`, RVA `0x9d5f0`).
    pub fn create_car(
        &mut self,
        pos: Vec3,
        dir: Vec3,
        _big: bool,
        host: &mut dyn PoliceWorldHost,
    ) -> Option<u32> {
        let car = self.get_temp_car(false, host)?;
        host.frame_set_on(car, true);
        host.frame_set_pos(car, pos);
        host.frame_set_dir(car, dir, 0.0);
        host.frame_update(car);
        host.scene_set_frame_sector(car);
        host.car_reset(car, 0.01, true);
        host.car_rebirth(car);
        host.intern_temp_act_add(car);
        host.car_set_light(car, true);
        host.car_set_indicator_auto(car, false);
        host.car_set_indicator_l(car, true);
        host.car_set_indicator_r(car, true);
        host.radar_add_car(car, POLICE_RADAR_COLOR);
        Some(car)
    }

    /// Port of `C_shvestky::CreateIris` (`Game.exe` `0x0049d750`, RVA `0x9d750`).
    pub fn create_iris(
        &mut self,
        mut pos: Vec3,
        dir: Vec3,
        host: &mut dyn PoliceWorldHost,
    ) -> Option<u32> {
        let iris = self.get_temp_iris()?;
        let ray_origin = Vec3::new(pos.x, pos.y + 1.0, pos.z);
        let ray_dir = Vec3::new(0.0, -5.0, 0.0);
        if let Some(ground) = host.test_line_ground(ray_origin, ray_dir, COLF_ALL, 0) {
            pos = ground;
        }
        host.frame_set_pos(iris, pos);
        host.frame_set_dir(iris, dir, 0.0);
        host.frame_update(iris);
        host.iris_activate(iris);
        host.iris_rebirth(iris);
        host.intern_temp_act_add(iris);
        Some(iris)
    }

    /// Port of `C_shvestky::CreateEnemy` (`Game.exe` `0x0049d860`, RVA `0x9d860`).
    pub fn create_enemy(
        &mut self,
        pos: Vec3,
        dir: Vec3,
        host: &mut dyn PoliceWorldHost,
    ) -> Option<u32> {
        let enemy = self.get_temp_enemy(host)?;
        host.frame_set_pos(enemy, pos);
        host.frame_set_dir(enemy, dir, 0.0);
        host.frame_update(enemy);
        host.enemy_activate(enemy);
        host.enemy_reset(enemy);
        host.enemy_rebirth(enemy);
        host.intern_temp_act_add(enemy);
        let item = if host.rnd(2) != 0 {
            PoliceGameItem {
                id: GAMEITEM_THOMPSON,
                ammo_loaded: 50,
                ammo_spare: 300,
            }
        } else {
            PoliceGameItem {
                id: GAMEITEM_SHOTGUN,
                ammo_loaded: 8,
                ammo_spare: 30,
            }
        };
        host.enemy_inventory_insert(enemy, item, false);
        host.enemy_inventory_select_by_id(enemy, GAMEITEM_THOMPSON);
        host.enemy_change_weapon_model(enemy);
        Some(enemy)
    }

    /// Port of `C_shvestky::MasVolnouPlecku` (`Game.exe` `0x0049e240`, RVA `0x9e240`).
    pub fn mas_volnou_plecku(&mut self, name: &str, host: &mut dyn PoliceWorldHost) -> Option<u32> {
        let mut i = self.road_block_cars.len();
        while i > 0 {
            i -= 1;
            if self.road_block_cars[i].free
                && self.road_block_cars[i]
                    .model_name
                    .eq_ignore_ascii_case(name)
            {
                self.road_block_cars[i].free = false;
                let car = self.road_block_cars[i].car;
                host.frame_set_on(car, true);
                host.car_set_light(car, true);
                host.car_set_indicator_auto(car, false);
                host.car_set_indicator_l(car, true);
                host.car_set_indicator_r(car, true);
                host.actor_set_not_saved(car, true);
                host.radar_add_car(car, POLICE_RADAR_COLOR);
                host.car_rebirth(car);
                host.intern_temp_act_add(car);
                host.clear_frame_from_fire_hole(car);
                host.scratch_delete_from_car(car);
                return Some(car);
            }
        }
        None
    }

    /// Port of `C_shvestky::GetTempCar` (`Game.exe` `0x0049e3c0`, RVA `0x9e3c0`).
    pub fn get_temp_car(&mut self, big: bool, host: &mut dyn PoliceWorldHost) -> Option<u32> {
        let mut count: u32 = 0;
        let mut i = self.road_block_cars.len();
        while i > 0 {
            i -= 1;
            if self.road_block_cars[i].free && (!big || self.road_block_cars[i].big) {
                count = count.saturating_add(1);
            }
        }
        if count == 0 {
            return None;
        }
        let mut which = host.rnd(count) % count;
        let mut i = self.road_block_cars.len();
        while i > 0 {
            i -= 1;
            if self.road_block_cars[i].free && (!big || self.road_block_cars[i].big) {
                if which == 0 {
                    self.road_block_cars[i].free = false;
                    let car = self.road_block_cars[i].car;
                    host.clear_frame_from_fire_hole(car);
                    host.scratch_delete_from_car(car);
                    host.actor_set_not_saved(car, true);
                    return Some(car);
                }
                which -= 1;
            }
        }
        None
    }

    /// Port of `C_shvestky::FreeTempCar` (`Game.exe` `0x0049e490`, RVA `0x9e490`).
    pub fn free_temp_car(&mut self, car: u32, host: &mut dyn PoliceWorldHost) -> bool {
        let mut i = self.road_block_cars.len();
        while i > 0 {
            i -= 1;
            if self.road_block_cars[i].car == car {
                if !self.road_block_cars[i].free {
                    self.road_block_cars[i].free = true;
                    host.intern_temp_act_del(car);
                    host.car_deactivate(car, 0);
                    host.frame_set_on(car, false);
                    host.actor_set_not_saved(car, true);
                    host.police_invalidate_actor(car);
                }
                return true;
            }
        }
        false
    }

    /// Port of `C_shvestky::FreeTempEnemy` (`Game.exe` `0x0049e690`, RVA `0x9e690`).
    pub fn free_temp_enemy(&mut self, enemy: u32, host: &mut dyn PoliceWorldHost) -> bool {
        let mut i = self.road_block_enemies.len();
        while i > 0 {
            i -= 1;
            if self.road_block_enemies[i].actor == enemy {
                if !self.road_block_enemies[i].free {
                    let cam_pos = host.active_camera_pos();
                    let enemy_pos = host.actor_world_pos(enemy);
                    let dist_sq = (cam_pos - enemy_pos).square();
                    if dist_sq < 150.0 * 150.0
                        && !host.is_game_done()
                        && host.all_pedestrians_visible()
                    {
                        host.spawn_free_police_pedestrian_from_enemy(enemy, TRAFFIC_KIND_POLICE_B);
                    }
                    self.road_block_enemies[i].free = true;
                    host.intern_temp_act_del(enemy);
                    host.enemy_deactivate(enemy);
                    host.enemy_reset_state(enemy);
                }
                return true;
            }
        }
        false
    }

    /// Port of `C_shvestky::AddNasrany` (`Game.exe` `0x0049f580`, RVA `0x9f580`).
    pub fn add_nasrany(&mut self, human: u32, act: u32) {
        let mut i = self.records.len();
        while i > 0 {
            i -= 1;
            if self.records[i].human == human {
                self.records[i].add_nasrany(act);
                return;
            }
        }
    }

    /// Port of `C_shvestky::NabonzovalJsemHo` (`Game.exe` `0x0049ff80`, RVA `0x9ff80`).
    pub fn nabonzoval_jsem_ho(&mut self, human: u32, host: &mut dyn PoliceWorldHost) {
        let player = host.player_id();
        let mut i = self.records.len();
        while i > 0 {
            i -= 1;
            if self.records[i].human == human {
                if !self.records[i].alerted && self.records[i].human == player {
                    host.console_add_text_by_id(SHVTEXT_ALERTED, POLICE_RADAR_COLOR);
                    match self.records[i].state {
                        SHVSTATE_FINE => self.records[i].wanted_time = 20_000,
                        SHVSTATE_ARREST => self.records[i].wanted_time = 40_000,
                        SHVSTATE_KILL => self.records[i].wanted_time = 60_000,
                        _ => {}
                    }
                    self.records[i].wanted_time_start = self.records[i].wanted_time;
                }
                self.records[i].alerted = true;
                return;
            }
        }
    }

    /// Port of `C_shvestky::StrcilJsemHoPoldumDoVyfuku` (`Game.exe` `0x004a00a0`, RVA `0xa00a0`).
    pub fn strcil_jsem_ho_poldum_do_vyfuku(&mut self, act: u32, car: Option<u32>, force: f32) {
        if !force.is_finite() || force < 2.8 {
            return;
        }
        let mut i = self.records.len();
        while i > 0 {
            i -= 1;
            if self.records[i].human == act {
                self.records[i].hard_ram = force > 9.7;
                self.records[i].flags |= SHVF_RAM_POLICE_CAR;
                self.records[i].rammed_car = car;
                let left = (self.records_timer.period as i64) - (self.records_timer.time as i64);
                if left > 0 {
                    self.records_timer.tick(left as u32);
                }
                return;
            }
        }
    }

    /// Port of `C_shvestky::SetArrestingPlayer` (`Game.exe` `0x0051ad80`, RVA `0x11ad80`).
    pub fn set_arresting_player(&mut self, value: bool) {
        self.arresting_player = value;
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet};

    // ---- Mock host for AiLogs ----

    struct MockLogsHost {
        game_time: u32,
        owner_faction: u32,
        owner_pos: Vec3,
        attitude: AttitudeParams,
        states: HashMap<u32, TrackedCharacterState>,
        visible: HashSet<u32>,
        hearable_any: HashSet<u32>,
        hearable_shot: HashSet<u32>,
        smellable: HashSet<u32>,
        sniff_times: HashMap<u32, u32>,
        fight_hits: Vec<(f32, bool)>,
    }

    impl Default for MockLogsHost {
        fn default() -> Self {
            Self {
                game_time: 1000,
                owner_faction: ENTITY_FACTION_FRIEND,
                owner_pos: Vec3::default(),
                attitude: AttitudeParams::default(),
                states: HashMap::new(),
                visible: HashSet::new(),
                hearable_any: HashSet::new(),
                hearable_shot: HashSet::new(),
                smellable: HashSet::new(),
                sniff_times: HashMap::new(),
                fight_hits: Vec::new(),
            }
        }
    }

    impl AiLogsHost for MockLogsHost {
        fn game_time(&self) -> u32 {
            self.game_time
        }
        fn owner_faction(&self) -> u32 {
            self.owner_faction
        }
        fn owner_world_pos(&self) -> Vec3 {
            self.owner_pos
        }
        fn attitude_params(&self) -> AttitudeParams {
            let mut p = self.attitude;
            p.game_time = self.game_time;
            p
        }
        fn character_state(&self, actor: u32) -> TrackedCharacterState {
            self.states.get(&actor).copied().unwrap_or_default()
        }
        fn is_visible(&self, actor: u32) -> bool {
            self.visible.contains(&actor)
        }
        fn is_hearable(&self, actor: u32, sound_id: u32, any_id: bool) -> bool {
            if any_id {
                self.hearable_any.contains(&actor)
            } else if sound_id == ARENA_SOUND_SHOT {
                self.hearable_shot.contains(&actor)
            } else {
                false
            }
        }
        fn is_smellable(&self, actor: u32, _time: u32) -> bool {
            self.smellable.contains(&actor)
        }
        fn sniff_time(&self, actor: u32) -> Option<u32> {
            self.sniff_times.get(&actor).copied()
        }
        fn on_fight_modes_hit(&mut self, damage: f32, decrease: bool) {
            self.fight_hits.push((damage, decrease));
        }
    }

    #[test]
    fn ai_logs_init_and_dispose() {
        let mut logs = AiLogs::default();
        logs.unknown_0 = [0xAA; 0x20];
        logs.logs.push(AiCharacterLog {
            character: 99,
            ..AiCharacterLog::default()
        });
        logs.init(42);
        assert_eq!(logs.owner, 42);
        assert!(logs.logs.is_empty());
        assert_eq!(logs.unknown_0, [0u8; 0x20]);

        logs.logs.push(AiCharacterLog {
            character: 77,
            ..AiCharacterLog::default()
        });
        logs.dispose();
        assert_eq!(logs.owner, ACTOR_ID_NONE);
        assert!(logs.logs.is_empty());
        assert_eq!(logs.logs.capacity(), 0);
    }

    #[test]
    fn ai_logs_event_faction_relations_and_events() {
        let cases = [
            (
                ENTITY_FACTION_3,
                ACTOR_ENTITY,
                ENTITY_FACTION_POLICE,
                LOGREL_FRIEND,
            ),
            (
                ENTITY_FACTION_3,
                ACTOR_ENTITY,
                ENTITY_FACTION_3,
                LOGREL_FRIEND,
            ),
            (
                ENTITY_FACTION_3,
                ACTOR_PLAYER,
                ENTITY_FACTION_FRIEND,
                LOGREL_NEUTRAL,
            ),
            (ENTITY_FACTION_FRIEND, ACTOR_PLAYER, 99, LOGREL_FRIEND),
            (
                ENTITY_FACTION_FRIEND,
                ACTOR_ENTITY,
                ENTITY_FACTION_DEFAULT,
                LOGREL_FRIEND,
            ),
            (
                ENTITY_FACTION_FRIEND,
                ACTOR_ENTITY,
                ENTITY_FACTION_MAFIOSO,
                LOGREL_ENEMY,
            ),
            (
                ENTITY_FACTION_FRIEND,
                ACTOR_ENTITY,
                ENTITY_FACTION_5,
                LOGREL_SUSPECT,
            ),
            (
                ENTITY_FACTION_FRIEND,
                ACTOR_ENTITY,
                ENTITY_FACTION_ARMED_DRIVER,
                LOGREL_SUSPECT,
            ),
            (
                ENTITY_FACTION_FRIEND,
                ACTOR_ENTITY,
                ENTITY_FACTION_POLICE,
                LOGREL_NEUTRAL,
            ),
            (ENTITY_FACTION_POLICE, ACTOR_PLAYER, 0, LOGREL_SUSPECT),
            (ENTITY_FACTION_MAFIOSO, ACTOR_PLAYER, 0, LOGREL_ENEMY),
            (
                ENTITY_FACTION_MAFIOSO,
                ACTOR_ENTITY,
                ENTITY_FACTION_POLICE,
                LOGREL_SUSPECT,
            ),
            (
                ENTITY_FACTION_MAFIOSO,
                ACTOR_ENTITY,
                ENTITY_FACTION_MAFIOSO,
                LOGREL_FRIEND,
            ),
            (
                ENTITY_FACTION_MAFIOSO,
                ACTOR_ENTITY,
                ENTITY_FACTION_5,
                LOGREL_ENEMY,
            ),
            (
                ENTITY_FACTION_MAFIOSO,
                ACTOR_ENTITY,
                ENTITY_FACTION_ARMED_DRIVER,
                LOGREL_SUSPECT,
            ),
            (
                ENTITY_FACTION_MAFIOSO,
                ACTOR_ENTITY,
                ENTITY_FACTION_DEFAULT,
                LOGREL_NEUTRAL,
            ),
            (
                ENTITY_FACTION_5,
                ACTOR_ENTITY,
                ENTITY_FACTION_MAFIOSO,
                LOGREL_ENEMY,
            ),
            (
                ENTITY_FACTION_5,
                ACTOR_ENTITY,
                ENTITY_FACTION_5,
                LOGREL_FRIEND,
            ),
            (
                ENTITY_FACTION_5,
                ACTOR_ENTITY,
                ENTITY_FACTION_POLICE,
                LOGREL_SUSPECT,
            ),
            (
                ENTITY_FACTION_5,
                ACTOR_ENTITY,
                ENTITY_FACTION_FRIEND,
                LOGREL_NEUTRAL,
            ),
            (ENTITY_FACTION_ARMED_DRIVER, ACTOR_PLAYER, 0, LOGREL_SUSPECT),
            (
                ENTITY_FACTION_ARMED_DRIVER,
                ACTOR_ENTITY,
                ENTITY_FACTION_ARMED_DRIVER,
                LOGREL_FRIEND,
            ),
            (
                ENTITY_FACTION_ARMED_DRIVER,
                ACTOR_ENTITY,
                ENTITY_FACTION_DEFAULT,
                LOGREL_NEUTRAL,
            ),
            (ENTITY_FACTION_DEFAULT, ACTOR_PLAYER, 0, LOGREL_NEUTRAL),
        ];

        for (idx, &(owner_f, act_type, act_f, expected_rel)) in cases.iter().enumerate() {
            let mut logs = AiLogs::default();
            logs.init(1);
            let mut host = MockLogsHost {
                owner_faction: owner_f,
                game_time: 5000 + idx as u32,
                ..MockLogsHost::default()
            };
            logs.event(
                AiLogEventInput {
                    actor: 10,
                    actor_type: act_type,
                    actor_faction: act_f,
                    event_id: ENTITY_EVENT_SEE,
                    damage: 0.0,
                },
                &mut host,
            );
            let mut rel = 999;
            assert!(logs.has_log(10, Some(&mut rel)));
            assert_eq!(rel, expected_rel, "case {idx} failed");
        }
    }

    #[test]
    fn ai_logs_event_dispatch_and_thrown_from_car() {
        let mut logs = AiLogs::default();
        logs.init(1);
        let mut host = MockLogsHost {
            owner_faction: ENTITY_FACTION_DEFAULT,
            game_time: 2000,
            ..MockLogsHost::default()
        };

        // Null and self are ignored
        logs.event(
            AiLogEventInput {
                actor: ACTOR_ID_NONE,
                actor_type: ACTOR_PLAYER,
                actor_faction: 0,
                event_id: ENTITY_EVENT_SEE,
                damage: 0.0,
            },
            &mut host,
        );
        logs.event(
            AiLogEventInput {
                actor: 1,
                actor_type: ACTOR_ENTITY,
                actor_faction: ENTITY_FACTION_DEFAULT,
                event_id: ENTITY_EVENT_SEE,
                damage: 0.0,
            },
            &mut host,
        );
        assert!(logs.logs.is_empty());

        // Thrown from car triggers two 25-damage attacked events
        logs.event(
            AiLogEventInput {
                actor: 2,
                actor_type: ACTOR_PLAYER,
                actor_faction: 0,
                event_id: ENTITY_EVENT_THROWN_FROM_CAR,
                damage: 0.0,
            },
            &mut host,
        );
        let entry = logs.get_log(2).expect("log created");
        assert_eq!(entry.damage_taken, 50.0);
        assert_eq!(entry.relation, LOGREL_ENEMY);
        assert_eq!(host.fight_hits, vec![(25.0, true), (25.0, true)]);

        // Hit enemy notifies fight_modes with decrease=false
        logs.event(
            AiLogEventInput {
                actor: 2,
                actor_type: ACTOR_PLAYER,
                actor_faction: 0,
                event_id: ENTITY_EVENT_HIT_ENEMY,
                damage: 12.5,
            },
            &mut host,
        );
        assert_eq!(logs.get_log(2).unwrap().damage_dealt, 12.5);
        assert_eq!(host.fight_hits.last(), Some(&(12.5, false)));

        // Avoid dog adds 500 + 5 (since relation != FRIEND)
        logs.event(
            AiLogEventInput {
                actor: 3,
                actor_type: ACTOR_DOG,
                actor_faction: 0,
                event_id: ENTITY_EVENT_AVOID,
                damage: 0.0,
            },
            &mut host,
        );
        assert_eq!(logs.get_log(3).unwrap().provocation, 505.0);

        // Spawn police forces enemy
        logs.event(
            AiLogEventInput {
                actor: 4,
                actor_type: ACTOR_ENTITY,
                actor_faction: ENTITY_FACTION_FRIEND,
                event_id: ENTITY_EVENT_SPAWN_POLICE,
                damage: 0.0,
            },
            &mut host,
        );
        assert_eq!(logs.get_log(4).unwrap().relation, LOGREL_ENEMY);

        // See corpse sets VISLOG_NONE and ohrozeni by relation
        logs.event(
            AiLogEventInput {
                actor: 5,
                actor_type: ACTOR_ENTITY,
                actor_faction: ENTITY_FACTION_DEFAULT,
                event_id: ENTITY_EVENT_SEE_CORPSE,
                damage: 0.0,
            },
            &mut host,
        );
        let corpse = logs.get_log(5).unwrap();
        assert_eq!(corpse.encounters, VISLOG_NONE);
        assert_eq!(corpse.ohrozeni, 1.0);
        assert_eq!(corpse.contact_time, 2000);
    }

    #[test]
    fn ai_logs_weights_and_compute_attitude() {
        let mut log = AiCharacterLog::default();
        log.new_contact(7, LOGREL_ENEMY, 1000);
        assert_eq!(AiLogs::get_aiming_weight(&log, 2000), 0.0);
        assert_eq!(AiLogs::get_shooting_weight(&log, 2000), 0.0);

        log.armed_time = 1000;
        log.shot_time = 1000;
        assert!((AiLogs::get_aiming_weight(&log, 3500) - 0.75).abs() < 1e-5);
        assert_eq!(AiLogs::get_aiming_weight(&log, 20_000), 0.0);
        assert!((AiLogs::get_shooting_weight(&log, 11_000) - 0.75).abs() < 1e-5);
        assert_eq!(AiLogs::get_shooting_weight(&log, 50_000), 0.0);

        log.damage_rate = 0.5;
        log.provocation = 10.0;
        let params = AttitudeParams {
            moralka: 0.4,
            agresivita: 0.8,
            ohrozeni_scale: 1.5,
            anger_scale: 2.0,
            fear_scale: 1.2,
            energy: 50.0,
            max_energy: 100.0,
            game_time: 1000,
        };
        AiLogs::compute_attitude(&mut log, &params);
        // moralka < 0.5, damage_rate >= 0 -> hostility = 1 + 2*(0.5*(1-0.4)) = 1.6
        assert!((log.hostility - 1.6).abs() < 1e-5);
        assert!(log.ohrozeni > 0.0);
        assert!(log.anger > 0.0);
        assert!(log.fear > 0.0);

        // Zero max_energy must not produce NaN/Inf
        let zero_max = AttitudeParams {
            max_energy: 0.0,
            ..params
        };
        AiLogs::compute_attitude(&mut log, &zero_max);
        assert!(log.fear.is_finite());
        assert!(log.anger.is_finite());
        assert!(log.ohrozeni.is_finite());
    }

    #[test]
    fn ai_logs_tick_senses_death_and_expiry() {
        let mut logs = AiLogs::default();
        logs.init(1);
        let mut host = MockLogsHost {
            game_time: 1000,
            owner_faction: ENTITY_FACTION_MAFIOSO,
            ..MockLogsHost::default()
        };
        host.states.insert(
            2,
            TrackedCharacterState {
                alive: true,
                in_car: false,
                has_weapon: true,
                is_aimed: false,
                last_fire_time: 1200,
                world_pos: Vec3::new(5.0, 0.0, 0.0),
            },
        );
        host.visible.insert(2);

        logs.event(
            AiLogEventInput {
                actor: 2,
                actor_type: ACTOR_PLAYER,
                actor_faction: 0,
                event_id: ENTITY_EVENT_SEE,
                damage: 0.0,
            },
            &mut host,
        );
        host.game_time = 1300;
        logs.tick(&host);
        let log = logs.get_log(2).unwrap();
        assert_eq!(log.seen_time, 1300);
        assert_eq!(log.armed_time, 1300);
        assert_eq!(log.shot_time, 1300);
        assert_eq!(log.tick_time, 1550);
        assert!(log.ohrozeni > 0.0);

        // Kill actor 2 -> marked VISLOG_NONE with contact_time = death time
        host.states.get_mut(&2).unwrap().alive = false;
        host.game_time = 2000;
        logs.tick(&host);
        let dead = logs.get_log(2).unwrap();
        assert_eq!(dead.encounters, VISLOG_NONE);
        assert_eq!(dead.contact_time, 2000);
        assert_eq!(dead.ohrozeni, 0.0);

        // After 20s dead entry is erased
        host.game_time = 22_001;
        logs.tick(&host);
        assert!(!logs.has_log(2, None));
    }

    #[test]
    fn ai_logs_max_queries_destroy_and_loose_distant() {
        let mut logs = AiLogs::default();
        logs.init(1);
        logs.logs.push(AiCharacterLog {
            character: 10,
            encounters: 1,
            contact_time: 100,
            anger: 3.0,
            fear: 1.0,
            ohrozeni: 2.0,
            seen_time: 0,
            heard_time: 0,
            ..AiCharacterLog::default()
        });
        logs.logs.push(AiCharacterLog {
            character: 20,
            encounters: 1,
            contact_time: 100,
            anger: 1.0,
            fear: 4.5,
            ohrozeni: 5.0,
            seen_time: 19_000,
            heard_time: 19_000,
            ..AiCharacterLog::default()
        });
        logs.logs.push(AiCharacterLog {
            character: 30,
            encounters: VISLOG_NONE,
            contact_time: 100,
            ohrozeni: 2.0,
            ..AiCharacterLog::default()
        });

        assert_eq!(logs.get_max_angry_character().unwrap().character, 10);
        assert_eq!(logs.get_max_fear_character().unwrap().character, 20);
        assert_eq!(logs.get_max_death_character().unwrap().character, 30);
        assert_eq!(logs.get_max_ohrozeni(), 5.0);

        logs.destroy(30);
        assert!(logs.get_max_death_character().is_none());

        let mut host = MockLogsHost {
            game_time: 20_000,
            owner_pos: Vec3::new(0.0, 0.0, 0.0),
            ..MockLogsHost::default()
        };
        host.states.insert(
            10,
            TrackedCharacterState {
                alive: true,
                world_pos: Vec3::new(300.0, 0.0, 0.0),
                ..TrackedCharacterState::default()
            },
        );
        host.states.insert(
            20,
            TrackedCharacterState {
                alive: true,
                world_pos: Vec3::new(1.0, 0.0, 0.0),
                ..TrackedCharacterState::default()
            },
        );
        host.sniff_times.insert(20, 19_500);

        logs.loose_distant(&host);
        // Actor 20 is close and recently sensed -> stays active
        assert_eq!(logs.get_log(20).unwrap().contact_time, 100);
        // Actor 10 is far and stale -> reset
        assert_eq!(logs.get_log(10).unwrap().contact_time, 0);
        assert_eq!(logs.get_log(10).unwrap().anger, 0.0);
    }

    // ---- Mock host for AiFightModes ----

    struct MockFightHost {
        game_time: u32,
        armed: bool,
        ready: f32,
        owner_pos: Vec3,
        enemy_pos: Vec3,
        enemy_type: u32,
        enemy_in_car: bool,
        corner: Option<AiCornerHideInfo>,
        base_job: Option<BaseFightJob>,
        next_uid: u32,
        started: Vec<(&'static str, u32, f32, u32)>,
        car_jumps: Vec<(u32, u32)>,
        cleared_actions: u32,
        anger_scale: Option<AiModifier>,
    }

    impl Default for MockFightHost {
        fn default() -> Self {
            Self {
                game_time: 20_000,
                armed: true,
                ready: 1.0,
                owner_pos: Vec3::new(0.0, 0.0, 0.0),
                enemy_pos: Vec3::new(20.0, 0.0, 0.0),
                enemy_type: ACTOR_PLAYER,
                enemy_in_car: false,
                corner: Some(AiCornerHideInfo {
                    pos: Vec3::new(3.0, 0.0, 0.0),
                    dir: Vec3::new(1.0, 0.0, 0.0),
                    corner_id: 7,
                    side: 1,
                    distance: 2.0,
                }),
                base_job: None,
                next_uid: 100,
                started: Vec::new(),
                car_jumps: Vec::new(),
                cleared_actions: 0,
                anger_scale: None,
            }
        }
    }

    impl AiFightModesHost for MockFightHost {
        fn game_time(&self) -> u32 {
            self.game_time
        }
        fn weapon_is_armed(&self) -> bool {
            self.armed
        }
        fn weapon_get_ready(&self) -> f32 {
            self.ready
        }
        fn owner_world_pos(&self) -> Vec3 {
            self.owner_pos
        }
        fn actor_world_pos(&self, _actor: u32) -> Option<Vec3> {
            Some(self.enemy_pos)
        }
        fn actor_type(&self, _actor: u32) -> u32 {
            self.enemy_type
        }
        fn human_in_car(&self, _actor: u32) -> bool {
            self.enemy_in_car
        }
        fn find_corner_near(&self, _from: Vec3, _to: Vec3) -> Option<AiCornerHideInfo> {
            self.corner
        }
        fn base_job(&self) -> Option<BaseFightJob> {
            self.base_job
        }
        fn start_normal_fight(
            &mut self,
            target: u32,
            _owner: u32,
            path_range: f32,
            way_mode: u32,
        ) -> u32 {
            let uid = self.next_uid;
            self.next_uid += 1;
            self.started.push(("normal", target, path_range, way_mode));
            uid
        }
        fn start_crouch_fight(&mut self, target: u32, _owner: u32, range: f32, flags: u32) -> u32 {
            let uid = self.next_uid;
            self.next_uid += 1;
            self.started.push(("crouch", target, range, flags));
            uid
        }
        fn start_corner_fight(
            &mut self,
            target: u32,
            corner_info: Option<AiCornerHideInfo>,
        ) -> u32 {
            let uid = self.next_uid;
            self.next_uid += 1;
            let dist = corner_info.map_or(-1.0, |c| c.distance);
            self.started.push(("corner", target, dist, 0));
            uid
        }
        fn add_car_jump_modifier(&mut self, flags: u32, job_uid: u32) {
            self.car_jumps.push((flags, job_uid));
        }
        fn clear_actions(&mut self, _reset_uid: bool) {
            self.cleared_actions += 1;
        }
        fn set_anger_scale(&mut self, modifier: AiModifier) {
            self.anger_scale = Some(modifier);
        }
    }

    #[test]
    fn ai_fight_modes_lifecycle_tick_select_and_controls() {
        let mut fm = AiFightModes::default();
        fm.init(1);
        assert_eq!(fm.owner, 1);
        assert!(fm.modes[FIGHTMODE_CORNER].corner_info.is_some());
        assert_eq!(fm.modes[FIGHTMODE_CROUCH].weight[3], 0.75);

        let mut host = MockFightHost::default();
        fm.set_enemy(55, host.game_time);
        assert_eq!(fm.enemy, 55);
        assert_eq!(fm.modes[FIGHTMODE_CORNER].preffer, 5.0);
        assert_eq!(fm.modes[FIGHTMODE_CROUCH].preffer, 1.5);

        let situation = [1.0, 0.8, 0.9, 0.7];
        fm.tick(&situation, &host);
        // Corner is preferred (5.0) and close (distance 2.0) -> wins
        assert_eq!(fm.mode, FIGHTMODE_CORNER);

        fm.select(&mut host);
        assert_eq!(host.started.len(), 1);
        assert_eq!(host.started[0].0, "corner");
        assert_eq!(host.car_jumps, vec![(CARJUMPF_ASKED, 100)]);

        // Hit updates hit_stat using weight[4] = -0.45
        fm.hit(100.0, true);
        assert!((fm.get_hit_stat(FIGHTMODE_CORNER) - 0.45).abs() < 1e-5);
        fm.hit(100.0, false);
        assert!(fm.get_hit_stat(FIGHTMODE_CORNER).abs() < 1e-5);

        // RequestFinishMode / ModeMustFinish / FinishMode / ForceMode
        assert!(!fm.mode_must_finish(FIGHTMODE_CORNER));
        fm.request_finish_mode(FIGHTMODE_CORNER);
        assert!(fm.mode_must_finish(FIGHTMODE_CORNER));
        assert!(!fm.mode_must_finish(FIGHTMODE_CORNER));

        fm.finish_mode();
        assert_eq!(fm.prev_mode, FIGHTMODE_NONE);
        assert_eq!(fm.next_time, 0);

        host.enemy_in_car = true;
        fm.force_mode(FIGHTMODE_CROUCH, 55, host.game_time);
        assert_eq!(fm.mode, FIGHTMODE_CROUCH);
        fm.select(&mut host);
        assert_eq!(host.started.last().unwrap().0, "crouch");
        assert_eq!(host.started.last().unwrap().3, CROUCHFIGHTF_STAND);

        // Unarmed forces FIGHTMODE_NORMAL and path_range = 2.0
        host.armed = false;
        fm.tick(&situation, &host);
        assert_eq!(fm.mode, FIGHTMODE_NORMAL);
        fm.select(&mut host);
        assert_eq!(host.started.last().unwrap().0, "normal");
        assert_eq!(host.started.last().unwrap().2, 2.0);

        // FIGHTMODE_NONE clears actions, resets hit_stats, boosts anger scale
        fm.force_mode(FIGHTMODE_NONE, 55, host.game_time);
        fm.select(&mut host);
        assert_eq!(host.cleared_actions, 1);
        let anger = host.anger_scale.expect("anger scale updated");
        assert_eq!(anger.time, 10_000);
        assert_eq!(anger.value, 2.0);
        assert!((anger.rate + 0.0001).abs() < 1e-7);

        fm.destroy();
        assert!(fm.modes[FIGHTMODE_CORNER].corner_info.is_none());
    }

    // ---- Mock host for PoliceManager (C_shvestky) ----

    struct MockPoliceHost {
        init_frames: u32,
        player_id: u32,
        game_done: bool,
        peds_visible: bool,
        camera_pos: Vec3,
        positions: HashMap<u32, Vec3>,
        rnd_seq: Vec<u32>,
        rnd_idx: usize,
        ground_hit: Option<Vec3>,
        events: Vec<String>,
        inserted_items: Vec<(u32, PoliceGameItem)>,
        selected_items: Vec<(u32, u32)>,
        console_texts: Vec<(u32, u32)>,
        radar_cars: Vec<(u32, u32)>,
        spawned_peds: Vec<(u32, u8)>,
        invalidated: Vec<u32>,
    }

    impl Default for MockPoliceHost {
        fn default() -> Self {
            Self {
                init_frames: 20,
                player_id: 1,
                game_done: false,
                peds_visible: true,
                camera_pos: Vec3::new(0.0, 0.0, 0.0),
                positions: HashMap::new(),
                rnd_seq: vec![0, 1, 0, 1],
                rnd_idx: 0,
                ground_hit: Some(Vec3::new(10.0, 0.25, 20.0)),
                events: Vec::new(),
                inserted_items: Vec::new(),
                selected_items: Vec::new(),
                console_texts: Vec::new(),
                radar_cars: Vec::new(),
                spawned_peds: Vec::new(),
                invalidated: Vec::new(),
            }
        }
    }

    impl PoliceWorldHost for MockPoliceHost {
        fn init_frames(&self) -> u32 {
            self.init_frames
        }
        fn player_id(&self) -> u32 {
            self.player_id
        }
        fn is_game_done(&self) -> bool {
            self.game_done
        }
        fn all_pedestrians_visible(&self) -> bool {
            self.peds_visible
        }
        fn active_camera_pos(&self) -> Vec3 {
            self.camera_pos
        }
        fn actor_world_pos(&self, actor: u32) -> Vec3 {
            self.positions.get(&actor).copied().unwrap_or_default()
        }
        fn rnd(&mut self, bound: u32) -> u32 {
            if bound == 0 {
                return 0;
            }
            let val = self.rnd_seq.get(self.rnd_idx).copied().unwrap_or(0);
            self.rnd_idx = (self.rnd_idx + 1) % self.rnd_seq.len().max(1);
            val % bound
        }
        fn test_line_ground(
            &self,
            _origin: Vec3,
            _dir: Vec3,
            _col_flags: u32,
            _col_flags2: u32,
        ) -> Option<Vec3> {
            self.ground_hit
        }
        fn frame_set_on(&mut self, actor: u32, on: bool) {
            self.events.push(format!("set_on:{actor}:{on}"));
        }
        fn frame_set_pos(&mut self, actor: u32, pos: Vec3) {
            self.positions.insert(actor, pos);
            self.events.push(format!("set_pos:{actor}"));
        }
        fn frame_set_dir(&mut self, actor: u32, _dir: Vec3, _roll: f32) {
            self.events.push(format!("set_dir:{actor}"));
        }
        fn frame_update(&mut self, actor: u32) {
            self.events.push(format!("update:{actor}"));
        }
        fn scene_set_frame_sector(&mut self, actor: u32) {
            self.events.push(format!("sector:{actor}"));
        }
        fn car_reset(&mut self, car: u32, _param: f32, _full: bool) {
            self.events.push(format!("car_reset:{car}"));
        }
        fn car_rebirth(&mut self, car: u32) {
            self.events.push(format!("car_rebirth:{car}"));
        }
        fn car_deactivate(&mut self, car: u32, _mode: u32) {
            self.events.push(format!("car_deact:{car}"));
        }
        fn car_set_light(&mut self, car: u32, on: bool) {
            self.events.push(format!("light:{car}:{on}"));
        }
        fn car_set_indicator_auto(&mut self, car: u32, on: bool) {
            self.events.push(format!("ind_auto:{car}:{on}"));
        }
        fn car_set_indicator_l(&mut self, car: u32, on: bool) {
            self.events.push(format!("ind_l:{car}:{on}"));
        }
        fn car_set_indicator_r(&mut self, car: u32, on: bool) {
            self.events.push(format!("ind_r:{car}:{on}"));
        }
        fn actor_set_not_saved(&mut self, actor: u32, not_saved: bool) {
            self.events.push(format!("not_saved:{actor}:{not_saved}"));
        }
        fn iris_activate(&mut self, iris: u32) {
            self.events.push(format!("iris_act:{iris}"));
        }
        fn iris_rebirth(&mut self, iris: u32) {
            self.events.push(format!("iris_rebirth:{iris}"));
        }
        fn enemy_activate(&mut self, enemy: u32) {
            self.events.push(format!("enemy_act:{enemy}"));
        }
        fn enemy_deactivate(&mut self, enemy: u32) {
            self.events.push(format!("enemy_deact:{enemy}"));
        }
        fn enemy_reset(&mut self, enemy: u32) {
            self.events.push(format!("enemy_reset:{enemy}"));
        }
        fn enemy_reset_state(&mut self, enemy: u32) {
            self.events.push(format!("enemy_reset_state:{enemy}"));
        }
        fn enemy_rebirth(&mut self, enemy: u32) {
            self.events.push(format!("enemy_rebirth:{enemy}"));
        }
        fn enemy_inventory_insert(&mut self, enemy: u32, item: PoliceGameItem, _select: bool) {
            self.inserted_items.push((enemy, item));
        }
        fn enemy_inventory_select_by_id(&mut self, enemy: u32, item_id: u32) {
            self.selected_items.push((enemy, item_id));
        }
        fn enemy_change_weapon_model(&mut self, enemy: u32) {
            self.events.push(format!("change_weapon:{enemy}"));
        }
        fn intern_temp_act_add(&mut self, actor: u32) {
            self.events.push(format!("temp_add:{actor}"));
        }
        fn intern_temp_act_del(&mut self, actor: u32) {
            self.events.push(format!("temp_del:{actor}"));
        }
        fn clear_frame_from_fire_hole(&mut self, actor: u32) {
            self.events.push(format!("clear_fire_hole:{actor}"));
        }
        fn scratch_delete_from_car(&mut self, car: u32) {
            self.events.push(format!("scratch_del:{car}"));
        }
        fn radar_add_car(&mut self, car: u32, color: u32) {
            self.radar_cars.push((car, color));
        }
        fn console_add_text_by_id(&mut self, text_id: u32, color: u32) {
            self.console_texts.push((text_id, color));
        }
        fn police_invalidate_actor(&mut self, actor: u32) {
            self.invalidated.push(actor);
        }
        fn spawn_free_police_pedestrian_from_enemy(&mut self, enemy: u32, police_kind: u8) {
            self.spawned_peds.push((enemy, police_kind));
        }
    }

    #[test]
    fn police_car_collision_rules() {
        let mut pm = PoliceManager {
            active: true,
            ..PoliceManager::default()
        };
        pm.records.push(PoliceRecord {
            human: 1,
            car: Some(100),
            ..PoliceRecord::default()
        });
        let host = MockPoliceHost::default();

        // Hit human with medium force -> FINE, collision_time 2000, crash_time 4000
        let human_coll = PoliceCollisionHeader {
            flags: COLLHF_DYNAMIC,
            owner_type: Some(ACTOR_ENTITY),
        };
        pm.car_collision(100, Some(&human_coll), 5.0, &host);
        let rec = &pm.records[0];
        assert_eq!(rec.flags & SHVF_CRASH_HUMAN, SHVF_CRASH_HUMAN);
        assert_eq!(rec.new_state, SHVSTATE_FINE);
        assert_eq!(rec.hits, 1);
        assert_eq!(rec.hits_time, 5000);
        assert_eq!(rec.collision_time, 2000);
        assert_eq!(rec.crash_time, 4000);
        assert_eq!(rec.reason, SHVREASON_CRASH);

        // Hit car at > 13.9 -> escalates to ARREST
        let car_coll = PoliceCollisionHeader {
            flags: COLLHF_DYNAMIC,
            owner_type: Some(ACTOR_CAR),
        };
        pm.car_collision(100, Some(&car_coll), 15.0, &host);
        assert_eq!(pm.records[0].new_state, SHVSTATE_ARREST);
        assert_eq!(pm.records[0].crash_time, 6000);

        // After 6 run-overs, hitting human escalates to KILL
        pm.records[0].run_over = 6;
        pm.car_collision(100, Some(&human_coll), 3.0, &host);
        assert_eq!(pm.records[0].new_state, SHVSTATE_KILL);
        assert_eq!(pm.records[0].hits, 2);

        // Static / null collision clamps collision_time at 4000 and crash_time at 20000
        pm.car_collision(100, None, 15_000.0, &host);
        assert_eq!(pm.records[0].collision_time, 4000);
        assert_eq!(pm.records[0].crash_time, 20_000);
    }

    #[test]
    fn police_road_block_pools_and_creation() {
        let mut pm = PoliceManager {
            active: true,
            ..PoliceManager::default()
        };
        pm.road_block_cars.push(RoadBlockCar {
            car: 201,
            model_name: "poli00.i3d".to_string(),
            free: true,
            big: false,
        });
        pm.road_block_cars.push(RoadBlockCar {
            car: 202,
            model_name: "polCad00.i3d".to_string(),
            free: true,
            big: true,
        });
        pm.road_block_irises.push(RoadBlockIris {
            actor: 301,
            free: true,
        });
        pm.road_block_enemies.push(RoadBlockEnemy {
            actor: 401,
            free: true,
        });

        let mut host = MockPoliceHost {
            rnd_seq: vec![0, 1],
            ..MockPoliceHost::default()
        };

        // Case-insensitive match via MasVolnouPlecku
        let cad = pm.mas_volnou_plecku("POLCAD00.I3D", &mut host);
        assert_eq!(cad, Some(202));
        assert!(!pm.road_block_cars[1].free);
        assert!(pm.mas_volnou_plecku("POLCAD00.I3D", &mut host).is_none());

        // CreateCar takes remaining free car (201)
        let car = pm.create_car(
            Vec3::new(1.0, 2.0, 3.0),
            Vec3::new(0.0, 0.0, 1.0),
            true,
            &mut host,
        );
        assert_eq!(car, Some(201));
        assert!(pm.get_temp_car(false, &mut host).is_none());

        // FreeTempCar releases car and invalidates in police board
        assert!(pm.free_temp_car(201, &mut host));
        assert!(pm.road_block_cars[0].free);
        assert_eq!(host.invalidated, vec![201]);
        assert!(!pm.free_temp_car(999, &mut host));

        // CreateIris snaps to ground from collision test
        let iris = pm.create_iris(
            Vec3::new(10.0, 5.0, 20.0),
            Vec3::new(1.0, 0.0, 0.0),
            &mut host,
        );
        assert_eq!(iris, Some(301));
        assert_eq!(host.positions.get(&301), Some(&Vec3::new(10.0, 0.25, 20.0)));

        // CreateEnemy equips Thompson when rnd(2) == 1
        host.rnd_seq = vec![0, 1];
        host.rnd_idx = 0;
        let enemy = pm.create_enemy(
            Vec3::new(5.0, 0.0, 5.0),
            Vec3::new(0.0, 0.0, 1.0),
            &mut host,
        );
        assert_eq!(enemy, Some(401));
        assert_eq!(host.inserted_items[0].1.id, GAMEITEM_THOMPSON);
        assert_eq!(host.selected_items[0], (401, GAMEITEM_THOMPSON));

        // FreeTempEnemy within 150m spawns a free police pedestrian
        assert!(pm.free_temp_enemy(401, &mut host));
        assert!(pm.road_block_enemies[0].free);
        assert_eq!(host.spawned_peds, vec![(401, TRAFFIC_KIND_POLICE_B)]);
    }

    #[test]
    fn police_nasrany_alert_ram_and_arresting_player() {
        let mut pm = PoliceManager {
            active: true,
            ..PoliceManager::default()
        };
        pm.records.push(PoliceRecord {
            human: 1,
            state: SHVSTATE_ARREST,
            ..PoliceRecord::default()
        });
        let mut host = MockPoliceHost::default();

        // AddNasrany deduplicates
        pm.add_nasrany(1, 50);
        pm.add_nasrany(1, 50);
        pm.add_nasrany(1, 51);
        assert_eq!(pm.records[0].nasrany, vec![50, 51]);

        // NabonzovalJsemHo alerts player once and sets wanted_time by state (ARREST -> 40000)
        pm.nabonzoval_jsem_ho(1, &mut host);
        assert!(pm.records[0].alerted);
        assert_eq!(pm.records[0].wanted_time, 40_000);
        assert_eq!(pm.records[0].wanted_time_start, 40_000);
        assert_eq!(
            host.console_texts,
            vec![(SHVTEXT_ALERTED, POLICE_RADAR_COLOR)]
        );

        // Calling again does not re-emit console alert
        pm.nabonzoval_jsem_ho(1, &mut host);
        assert_eq!(host.console_texts.len(), 1);

        // StrcilJsemHoPoldumDoVyfuku ignores force < 2.8 and NaN
        pm.strcil_jsem_ho_poldum_do_vyfuku(1, Some(88), 2.5);
        pm.strcil_jsem_ho_poldum_do_vyfuku(1, Some(88), f32::NAN);
        assert_eq!(pm.records[0].flags & SHVF_RAM_POLICE_CAR, 0);

        // Ram above 9.7 sets hard_ram, rammed_car, and advances records_timer to period
        pm.records_timer.reset(330);
        pm.records_timer.time = 100;
        pm.strcil_jsem_ho_poldum_do_vyfuku(1, Some(88), 12.0);
        assert_eq!(
            pm.records[0].flags & SHVF_RAM_POLICE_CAR,
            SHVF_RAM_POLICE_CAR
        );
        assert!(pm.records[0].hard_ram);
        assert_eq!(pm.records[0].rammed_car, Some(88));
        assert_eq!(pm.records_timer.time, 330);

        // SetArrestingPlayer
        assert!(!pm.arresting_player);
        pm.set_arresting_player(true);
        assert!(pm.arresting_player);
    }

    #[test]
    fn ai_logs_tick_hearable_smellable_in_car_and_contact_expiry() {
        let mut logs = AiLogs::default();
        logs.init(1);
        let mut host = MockLogsHost {
            game_time: 1000,
            owner_faction: ENTITY_FACTION_FRIEND,
            ..MockLogsHost::default()
        };
        // Actor 11: in car, armed + aimed, visible
        host.states.insert(
            11,
            TrackedCharacterState {
                alive: true,
                in_car: true,
                has_weapon: true,
                is_aimed: true,
                last_fire_time: 0,
                world_pos: Vec3::new(1.0, 0.0, 0.0),
            },
        );
        host.visible.insert(11);
        // Actor 12: not visible, hearable (any_id)
        host.states.insert(
            12,
            TrackedCharacterState {
                alive: true,
                last_fire_time: 1200,
                ..TrackedCharacterState::default()
            },
        );
        host.hearable_any.insert(12);
        // Actor 13: not visible, not hearable any_id, hearable shot + smellable
        host.states.insert(
            13,
            TrackedCharacterState {
                alive: true,
                last_fire_time: 1250,
                ..TrackedCharacterState::default()
            },
        );
        host.hearable_shot.insert(13);
        host.smellable.insert(13);

        for actor in [11, 12, 13] {
            logs.event(
                AiLogEventInput {
                    actor,
                    actor_type: ACTOR_ENTITY,
                    actor_faction: ENTITY_FACTION_MAFIOSO,
                    event_id: ENTITY_EVENT_HEAR_STEP,
                    damage: 0.0,
                },
                &mut host,
            );
        }

        host.game_time = 1300;
        logs.tick(&host);
        assert_eq!(logs.get_log(11).unwrap().armed_time, 1300);
        assert_eq!(logs.get_log(12).unwrap().heard_time, 1300);
        assert_eq!(logs.get_log(12).unwrap().shot_time, 1300);
        assert_eq!(logs.get_log(13).unwrap().shot_time, 1300);
        assert_eq!(logs.get_log(13).unwrap().smelled_time, 1300);

        // Contact expires past contact_end -> encounter resets and averages damage_rate
        let end = logs.get_log(11).unwrap().contact_end;
        host.visible.remove(&11);
        host.game_time = end + 100;
        logs.tick(&host);
        assert_eq!(logs.get_log(11).unwrap().contact_time, 0);
        assert_eq!(logs.get_log(11).unwrap().contact_end, 0);
    }

    #[test]
    fn ai_fight_modes_bounds_and_nan_hardening() {
        let mut fm = AiFightModes::default();
        fm.init(9);
        // Out-of-bounds mode indices must be safely ignored / return defaults
        assert_eq!(fm.get_hit_stat(99), 0.0);
        fm.preffer_mode(99, f32::NAN, 1000);
        fm.request_finish_mode(99);
        assert!(!fm.mode_must_finish(99));
        fm.force_mode(99, 77, 1000);
        assert!(fm.mode < FIGHTMODES);

        // NaN situation and NaN hit amounts must not poison state
        let host = MockFightHost {
            ready: f32::NAN,
            ..MockFightHost::default()
        };
        fm.hit(f32::NAN, true);
        fm.hit(f32::INFINITY, false);
        assert!(fm.get_hit_stat(fm.mode).is_finite());
        fm.tick(&[f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1.0], &host);
        assert!(fm.mode < FIGHTMODES);
        for m in &fm.modes {
            assert!(m.score.is_finite());
            assert!(m.priority.is_finite());
        }
    }

    #[test]
    fn police_edge_cases_init_frames_big_cars_shotgun_far_enemy_and_states() {
        let mut pm = PoliceManager {
            active: true,
            ..PoliceManager::default()
        };
        pm.records.push(PoliceRecord {
            human: 1,
            car: Some(100),
            state: SHVSTATE_FINE,
            ..PoliceRecord::default()
        });
        pm.records.push(PoliceRecord {
            human: 2,
            state: SHVSTATE_KILL,
            ..PoliceRecord::default()
        });

        let mut host = MockPoliceHost {
            init_frames: 5,
            ..MockPoliceHost::default()
        };
        // init_frames < 10 ignores car collision
        pm.car_collision(100, None, 100.0, &host);
        assert_eq!(pm.records[0].flags, 0);

        // Default dynamic object > 19.4 triggers ARREST
        host.init_frames = 15;
        let obj_coll = PoliceCollisionHeader {
            flags: COLLHF_DYNAMIC,
            owner_type: Some(ACTOR_ACTOR),
        };
        pm.car_collision(100, Some(&obj_coll), 25.0, &host);
        assert_eq!(pm.records[0].new_state, SHVSTATE_ARREST);
        assert_eq!(pm.records[0].collision_time, 500);

        // GetTempCar(true) filters strictly to big cars
        pm.road_block_cars.push(RoadBlockCar {
            car: 301,
            model_name: "poli00.i3d".to_string(),
            free: true,
            big: false,
        });
        pm.road_block_cars.push(RoadBlockCar {
            car: 302,
            model_name: "polCad00.i3d".to_string(),
            free: true,
            big: true,
        });
        assert_eq!(pm.get_temp_car(true, &mut host), Some(302));
        assert_eq!(pm.get_temp_car(true, &mut host), None);

        // CreateEnemy with rnd(2) == 0 inserts shotgun but still selects Thompson
        pm.road_block_enemies.push(RoadBlockEnemy {
            actor: 501,
            free: true,
        });
        host.rnd_seq = vec![0, 0];
        host.rnd_idx = 0;
        let e = pm.create_enemy(
            Vec3::new(500.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
            &mut host,
        );
        assert_eq!(e, Some(501));
        assert_eq!(host.inserted_items.last().unwrap().1.id, GAMEITEM_SHOTGUN);
        assert_eq!(host.selected_items.last(), Some(&(501, GAMEITEM_THOMPSON)));

        // FreeTempEnemy beyond 150m does not spawn a pedestrian
        assert!(pm.free_temp_enemy(501, &mut host));
        assert!(host.spawned_peds.is_empty());

        // NabonzovalJsemHo for player in FINE sets 20000; non-player sets alerted without console message
        pm.nabonzoval_jsem_ho(1, &mut host);
        assert_eq!(pm.records[0].wanted_time, 20_000);
        assert_eq!(host.console_texts.len(), 1);
        pm.nabonzoval_jsem_ho(2, &mut host);
        assert!(pm.records[1].alerted);
        assert_eq!(host.console_texts.len(), 1);
    }

    #[test]
    fn ai_fight_modes_tick_wraps_cycle_without_overflow_at_usize_max() {
        let mut fm = AiFightModes::default();
        fm.init(1);
        fm.cycle = usize::MAX;
        fm.next_time = 100;

        let host = MockFightHost {
            game_time: 1_000,
            armed: true,
            ready: 0.5,
            ..MockFightHost::default()
        };
        fm.tick(&[0.5, 0.5, 0.5, 0.5], &host);
        assert_eq!(fm.cycle, 0);
        assert_eq!(fm.next_time, 1_500);
    }
}
