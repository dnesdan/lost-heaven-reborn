#![forbid(unsafe_code)]
//! Remaining Game.exe AI Fight/Police/Segments Part A (Game.exe) -- ported from mafia-re.
//!
//! Covers 43 `Game.exe` functions across:
//! - `ai_space_coverage` (`Tick`, `GetLook`, `Preffer`)
//! - `ai_ghost` (`Add`, `AddHuman`, `Init`, `Reset`, `Invalidate`)
//! - `ai_modifier` (`Tick`)
//! - `ai_fight_followship` (`SetCommander`, `CountFreeSeats`, `TakeCar`, `AddCarMember`,
//!   `ComputePosition`, `mustCarHunt`, `operator=`, destructor, scalar deleting destructor)
//! - `ai_fight_manager` (`JoinParty`, `LeaveParty`, `NewCarParty`, `DisbandCarParty`,
//!   `AdjustFormTime`, `GetParty`, `Destroy`, `Tick`, `Invalidate`, destructor)
//! - `ai_follow_group` (`operator=`, scalar deleting destructor)
//! - `ai_manager` (constructor, destructor)
//! - `ai_police_action` (`HosiKoncime`, `EventVsem`, `Tick`, `KolikatejSemSefe`,
//!   `PanoveCekamVasNaWCSesynchronizujemSiCas`, `TakZnovuDoToho`, `ZbavSeAutaSmrdi`,
//!   `operator=`)
//! - `ai_animitem_manager` (`Clear`)
//! - `check_seg` (`existIndex`, `NumSpecials`)

use std::collections::BTreeMap;
use std::f32::consts::PI;

// ============================================================================
// Constants (matching Game.exe / mafia-re headers)
// ============================================================================

/// Zero-length threshold (`MRG_ZERO`).
pub const MRG_ZERO: f32 = 1e-6;

/// Actor type IDs (`C_actor.h`).
pub const ACTOR_PLAYER: u32 = 2;
pub const ACTOR_CAR: u32 = 4;
pub const ACTOR_RAILWAY: u32 = 8;
pub const ACTOR_ENTITY: u32 = 0x1b;

/// Entity faction IDs (`jp_ai_entity.h`).
pub const ENTITY_FACTION_POLICE: u32 = 2;

/// Entity state / substate IDs (`jp_ai_entity.h`).
pub const ENTITY_STATE_FIGHT: u32 = 3;
pub const ENTITY_SUB_FIGHT_PARTY: u32 = 8;
pub const ENTITY_SUB_POLICE_IDLE: u32 = 0;
pub const ENTITY_SUB_POLICE_TO_CAR: u32 = 4;
pub const ENTITY_SUB_POLICE_ACTION: u32 = 7;
pub const ENTITY_SUB_POLICE_RIDE: u32 = 8;

/// Entity AI state flags (`jp_ai_entity.h`).
pub const AISTATEF_DISMISSED: u32 = 0x8;

/// Entity event IDs (`jp_ai_entity.h`).
pub const ENTITY_EVENT_SNIFF: u32 = 0xb;
pub const ENTITY_EVENT_POLICE_LEAVE: u32 = 0xc;
pub const ENTITY_EVENT_POLICE_KILL: u32 = 0xd;
pub const ENTITY_EVENT_POLICE_ARREST: u32 = 0xe;
pub const ENTITY_EVENT_POLICE_GET_OUT: u32 = 0xf;
pub const ENTITY_EVENT_POLICE_TO_CAR: u32 = 0x10;
pub const ENTITY_EVENT_POLICE_NOCAR: u32 = 0x11;
pub const ENTITY_EVENT_POLICE_CALL: u32 = 0x12;

/// Human vehicle use mode (`C_human.h`).
pub const HUMAN_USE_OUT: u32 = 2;

/// AI action job types (`jp_ai_entity.h`).
pub const AIACTION_FIRE: u32 = 0x6;
pub const AIACTION_NORMALFIGHT: u32 = 0x1e;
pub const AIACTION_POLICEACTION: u32 = 0x21;
pub const AIACTION_KICKDRIVER: u32 = 0x23;

/// `ai_policeaction_params::state` (`jp_ai_entity.h`).
pub const POLICEACTION_STATE_GOTO_LAST: i32 = 2;
pub const POLICEACTION_STATE_HEARD: i32 = 4;
pub const POLICEACTION_STATE_TURN: i32 = 6;
pub const POLICEACTION_STATE_LOOK: i32 = 7;
pub const POLICEACTION_STATE_WAIT: i32 = 8;
pub const POLICEACTION_STATE_SEARCH: i32 = 9;

/// `ai_normal_fight_params::state` (`jp_ai_entity.h`).
pub const NORMALFIGHT_STATE_LOST: i32 = 2;
pub const NORMALFIGHT_STATE_HEARD: i32 = 4;
pub const NORMALFIGHT_STATE_FINDWAY_HEARD: i32 = 5;
pub const NORMALFIGHT_STATE_TURN: i32 = 6;
pub const NORMALFIGHT_STATE_LOOK: i32 = 7;
pub const NORMALFIGHT_STATE_GIVE_UP: i32 = 8;
pub const NORMALFIGHT_STATE_WATCH: i32 = 0xa;

/// Car death fade constants and usability flags (`C_car.h`).
pub const CAR_DEATH_FADE_START: u32 = 0x534;
pub const CAR_DEATH_FADE_PARTY: u32 = 0x29a;
pub const CARUSABLE_ORDER: u32 = 0x1;
pub const CARUSABLE_WHEELS: u32 = 0x2;

/// Dynamic collision filter mask used by `CountFreeSeats` (`g_colls.h`).
pub const DYNCOLLF_UPPER: u32 = 0x2;
pub const DYNCOLLF_HUMAN: u32 = 0x100;
pub const DYNCOLLF_BOTTLE: u32 = 0x400;
pub const DYNCOLLF_SEAGULL: u32 = 0x40000;
pub const DYNCOLLF_DOG_PUMPER: u32 = 0x100000;
pub const SEAT_BLOCK_COLL_MASK: u32 =
    DYNCOLLF_UPPER | DYNCOLLF_HUMAN | DYNCOLLF_BOTTLE | DYNCOLLF_SEAGULL | DYNCOLLF_DOG_PUMPER;

/// Sledovacka chase flags (`C_sledovacka.h`).
pub const SLEDF_ROBERTEK: u32 = 0x200;
pub const SLEDF_BOKOVKA: u32 = 0x400;
pub const SLEDF_ZPET_NI_KROK: u32 = 0x800;

/// Sledovacka action statuses (`C_sledovacka::E_STATUS`).
pub const SLED_STATUS_RUNNING: u32 = 0;
pub const SLED_STATUS_DONE: u32 = 1;
pub const SLED_STATUS_FAILED: u32 = 2;
pub const SLED_STATUS_DRIVER_DEAD: u32 = 3;
pub const SLED_STATUS_NO_ENERGY: u32 = 4;

/// Fight party member states (`jp_ai_groups.h`).
pub const FIGHTSTATE_NEW: i32 = 0;
pub const FIGHTSTATE_GOTO_CAR: i32 = 1;
pub const FIGHTSTATE_FIGHT: i32 = 2;
pub const FIGHTSTATE_CROUCH: i32 = 3;
pub const FIGHTSTATE_TO_SEAT: i32 = 4;
pub const FIGHTSTATE_GET_IN: i32 = 5;
pub const FIGHTSTATE_GET_OUT: i32 = 6;
pub const FIGHTSTATE_DRIVER: i32 = 7;
pub const FIGHTSTATE_FIRE: i32 = 8;
pub const FIGHTSTATE_CARSTOP: i32 = 9;
pub const FIGHTSTATE_CARAIM: i32 = 10;
pub const FIGHTSTATE_SEAT_TAKEN: i32 = 11;

/// Fight party types (`jp_ai_groups.h`).
pub const FIGHTPARTY_ON_FOOT: i32 = 0;
pub const FIGHTPARTY_IN_CAR: i32 = 1;

/// Sentinel `stand_time` once a car hunt is abandoned (`jp_ai_groups.h`).
pub const FIGHT_HUNT_ENDED: u32 = 1_000_000;

/// Police action flags (`jp_ai_prislusnici.h`).
pub const POLICEACT_F_KICKING: i32 = 0x1;
pub const POLICEACT_F_RESTART: i32 = 0x2;
pub const POLICEACT_F_NO_CAR: i32 = 0x4;
pub const POLICEACT_F_ODD_SEAT_DOWN: i32 = 0x8;
pub const POLICEACT_F_EVEN_SEAT_UP: i32 = 0x10;
pub const POLICEACT_F_CHECK_ODD_SEAT: i32 = 0x20;
pub const POLICEACT_F_CHECK_EVEN_SEAT: i32 = 0x40;

/// Police action states (`jp_ai_prislusnici.h`).
pub const POLICEACT_KILL_CAR: i32 = 0;
pub const POLICEACT_KILL_FOOT: i32 = 1;
pub const POLICEACT_FINE_CAR: i32 = 2;
pub const POLICEACT_FINE_FOOT: i32 = 3;
pub const POLICEACT_ARREST_CAR: i32 = 4;
pub const POLICEACT_ARREST_FOOT: i32 = 5;
pub const POLICEACT_BARRICADE: i32 = 6;
pub const POLICEACT_ENDED: i32 = 7;

/// Police action substates (`jp_ai_prislusnici.h`).
pub const POLICEACT_SUB_CAR: i32 = 0;
pub const POLICEACT_SUB_FOOT: i32 = 1;

/// Sentinel returned by `KolikatejSemSefe` when the actor is not a member.
pub const POLICE_NOT_MEMBER: u32 = 666;

/// Initial direction sentinel in `ai_space_coverage::Compute`.
pub const COVERAGE_DIR_UNSET: u32 = 666;

/// Defensive maximum binary search steps in `check_seg::existIndex`.
pub const MAX_SEARCH_DEPTH: usize = 64;

/// Maximum seats taken in a single `ai_fight_followship::TakeCar` call.
pub const MAX_TAKE_CAR_SEATS: usize = 8;

/// Eight horizontal unit directions (`Dir8TableN`, `GAME 0x646c10`).
pub const DIR8_TABLE_N: [Vec3; 8] = [
    Vec3 {
        x: 0.0,
        y: 0.0,
        z: 1.0,
    },
    Vec3 {
        x: 0.707_106_77,
        y: 0.0,
        z: 0.707_106_77,
    },
    Vec3 {
        x: 1.0,
        y: 0.0,
        z: 0.0,
    },
    Vec3 {
        x: 0.707_106_77,
        y: 0.0,
        z: -0.707_106_77,
    },
    Vec3 {
        x: 0.0,
        y: 0.0,
        z: -1.0,
    },
    Vec3 {
        x: -0.707_106_77,
        y: 0.0,
        z: -0.707_106_77,
    },
    Vec3 {
        x: -1.0,
        y: 0.0,
        z: 0.0,
    },
    Vec3 {
        x: -0.707_106_77,
        y: 0.0,
        z: 0.707_106_77,
    },
];

// ============================================================================
// Core Geometry & ID Types
// ============================================================================

/// Strongly typed actor identifier replacing raw `C_actor*` / `C_entity*` / `C_car*` pointers.
pub type ActorId = u32;

/// Strongly typed dynamic collision handle replacing raw `tDynamicCollObject*`.
pub type CollId = u32;

/// Strongly typed frame identifier replacing raw `I3D_frame*`.
pub type FrameId = u32;

/// 3D vector (`S_vector`).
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

    pub fn diff(self, other: Self) -> Self {
        Self {
            x: self.x - other.x,
            y: self.y - other.y,
            z: self.z - other.z,
        }
    }

    pub fn scale(self, s: f32) -> Self {
        Self {
            x: self.x * s,
            y: self.y * s,
            z: self.z * s,
        }
    }

    pub fn square(self) -> f32 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }

    pub fn magnitude(self) -> f32 {
        let sq = self.square();
        if sq.is_finite() && sq > 0.0 {
            sq.sqrt()
        } else {
            0.0
        }
    }
}

/// Signed angle between 2D vectors `a` and `b` in `[-PI, PI]` (`AngleTo2`, `GAME 0x408490`).
pub fn angle_to_2(ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    if !ax.is_finite() || !ay.is_finite() || !bx.is_finite() || !by.is_finite() {
        return 0.0;
    }
    let aa = ay.atan2(ax);
    let ab = by.atan2(bx);
    let mut angle = ab - aa;
    if angle < -PI {
        angle += PI * 2.0;
    }
    if angle > PI {
        angle -= PI * 2.0;
    }
    angle
}

/// Maps a horizontal direction to its nearest `Dir8TableN` index `0..8` (`ai_manager::GetOrientation`).
pub fn get_orientation(dir: Vec3) -> u32 {
    if !dir.is_finite() {
        return 0;
    }
    let ref_x = DIR8_TABLE_N[0].x;
    let ref_y = DIR8_TABLE_N[0].z;
    let mut fx = dir.x;
    let mut fy = dir.z;
    let len = (fx * fx + fy * fy).sqrt();
    if len.is_finite() && len > MRG_ZERO {
        let r = 1.0 / len;
        fx *= r;
        fy *= r;
    }
    let mut angle = angle_to_2(fx, fy, ref_x, ref_y);
    if angle < 0.0 {
        angle += 2.0 * PI;
    }
    let sector = ((angle + PI / 8.0) * (4.0 / PI)).floor();
    if !sector.is_finite() || sector < 0.0 {
        return 0;
    }
    (sector as u32) & 7
}

// ============================================================================
// 1. ai_space_coverage (3 functions: 0x52f6d0, 0x52f7c0, 0x52f820)
// ============================================================================

/// Eight-direction spatial watch coverage tracker (`ai_space_coverage`, `jp_ai_entity.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct AiSpaceCoverage {
    pub pos: Vec3,
    pub coverage: [f32; 8],
    pub preffer: [f32; 8],
    pub next_time: u32,
    pub space: u32,
    pub threshold: f32,
    pub dir: u32,
}

impl Default for AiSpaceCoverage {
    fn default() -> Self {
        Self {
            pos: Vec3::ZERO,
            coverage: [0.0; 8],
            preffer: [0.0; 8],
            next_time: 0,
            space: 0,
            threshold: 0.0,
            dir: COVERAGE_DIR_UNSET,
        }
    }
}

impl AiSpaceCoverage {
    /// Initializes coverage around `pos` with a precomputed `space` bitmask and `threshold`.
    pub fn compute_with_space(&mut self, pos: Vec3, space: u32, threshold: f32, game_time: u32) {
        self.space = space;
        self.threshold = if threshold.is_finite() {
            threshold
        } else {
            0.0
        };
        self.pos = if pos.is_finite() { pos } else { Vec3::ZERO };
        self.next_time = game_time;
        self.dir = COVERAGE_DIR_UNSET;
        self.coverage = [0.0; 8];
        self.preffer = [0.0; 8];
    }

    /// Updates sector watch scores when the entity stays within `sqrt(0.5)` horizontally
    /// and `game_time > next_time` (`ai_space_coverage::Tick`, `GAME 0x52f6d0`).
    pub fn tick(&mut self, pos: Vec3, dir: Vec3, game_time: u32) {
        if !pos.is_finite() || !dir.is_finite() || !self.pos.is_finite() {
            return;
        }
        let dx = pos.x - self.pos.x;
        let dz = pos.z - self.pos.z;
        let dist_sq = dx * dx + dz * dz;
        if dist_sq <= 0.5 {
            let look = get_orientation(dir);
            if game_time > self.next_time {
                for i in 0..8usize {
                    let mask = 1u32 << i;
                    if (self.space & mask) == 0 && self.preffer[i] < 0.1 {
                        continue;
                    }
                    if i as u32 == look {
                        continue;
                    }
                    if ((i + 1) & 7) as u32 == look {
                        self.coverage[i] -= 0.05;
                    }
                    if (i.wrapping_sub(1) & 7) as u32 == look {
                        self.coverage[i] -= 0.05;
                    }
                    if self.preffer[i].is_finite() && self.coverage[i].is_finite() {
                        self.coverage[i] += self.preffer[i] + 0.1;
                    }
                }
                self.next_time = game_time.saturating_add(1000);
                self.dir = look;
            }
        }
    }

    /// Picks the sector with the highest coverage score and writes its unit direction
    /// (`ai_space_coverage::GetLook`, `GAME 0x52f7c0`).
    pub fn get_look(&self, dir: &mut Vec3) -> u32 {
        let mut best = -1.0_f32;
        let mut look: usize = 0;
        for i in 0..8usize {
            let val = self.coverage[i];
            if val.is_finite() && best < val {
                best = val;
                look = i;
            }
        }
        *dir = DIR8_TABLE_N[look];
        look as u32
    }

    /// Sets or accumulates preference weight for the sector aligned with `dir`
    /// (`ai_space_coverage::Preffer`, `GAME 0x52f820`).
    pub fn preffer(&mut self, dir: Vec3, amount: f32, add: bool) {
        if !dir.is_finite() || !amount.is_finite() {
            return;
        }
        let look = (get_orientation(dir) as usize) & 7;
        if add {
            if self.preffer[look].is_finite() {
                self.preffer[look] += amount;
            } else {
                self.preffer[look] = amount;
            }
        } else {
            self.preffer[look] = amount;
        }
    }
}

// ============================================================================
// 2. ai_ghost (5 functions: 0x52fb30, 0x52fde0, 0x52fe30, 0x52fe70, 0x52feb0)
// ============================================================================

/// Single actor/collision pair currently ignored by entity collisions (`ai_ghost_actor`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AiGhostActor {
    pub pos: Vec3,
    pub time: u32,
    pub radius_sq: f32,
    pub actor: ActorId,
    pub coll: CollId,
}

/// Ghost collision exclusion list (`ai_ghost`, `jp_ai_entity.h`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AiGhost {
    pub actors: Vec<AiGhostActor>,
    pub changed: bool,
}

impl AiGhost {
    /// Adds `(actor, coll)` or refreshes its expiry `time` if already present
    /// (`ai_ghost::Add`, `GAME 0x52fb30`).
    pub fn add(
        &mut self,
        actor: ActorId,
        actor_pos: Vec3,
        coll: CollId,
        time: u32,
        radius_sq: f32,
    ) {
        if !actor_pos.is_finite() || !radius_sq.is_finite() {
            return;
        }
        for item in &mut self.actors {
            if item.actor == actor && item.coll == coll {
                item.time = time;
                return;
            }
        }
        self.actors.push(AiGhostActor {
            pos: actor_pos,
            time,
            radius_sq,
            actor,
            coll,
        });
        self.changed = true;
    }

    /// Adds all collision objects owned by a human (`ai_ghost::AddHuman`, `GAME 0x52fde0`).
    pub fn add_human(
        &mut self,
        human: ActorId,
        human_pos: Vec3,
        human_colls: &[CollId],
        time: u32,
        radius_sq: f32,
    ) {
        for &coll in human_colls {
            self.add(human, human_pos, coll, time, radius_sq);
        }
    }

    /// Initializes the ghost list as empty and unchanged (`ai_ghost::Init`, `GAME 0x52fe30`).
    pub fn init(&mut self) {
        self.changed = false;
        self.actors.clear();
    }

    /// Clears the ghost list and marks it dirty (`ai_ghost::Reset`, `GAME 0x52fe70`).
    pub fn reset(&mut self) {
        self.changed = true;
        self.actors.clear();
    }

    /// Removes all ghost entries referencing `actor` (`ai_ghost::Invalidate`, `GAME 0x52feb0`).
    pub fn invalidate(&mut self, actor: ActorId) {
        let mut i = self.actors.len();
        while i > 0 {
            i -= 1;
            if self.actors[i].actor == actor {
                self.actors.remove(i);
            }
        }
    }
}

// ============================================================================
// 3. ai_modifier (1 function: 0x51afc0)
// ============================================================================

/// Linearly ramped scalar modifier over milliseconds (`ai_modifier`, `jp_ai_entity.h`).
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

impl AiModifier {
    pub fn init(&mut self) {
        self.value = 1.0;
        self.rate = 0.0;
        self.time = 0;
    }

    /// Advances the modifier by `dt` milliseconds, clamped to remaining `time`
    /// (`ai_modifier::Tick`, `GAME 0x51afc0`).
    pub fn tick(&mut self, dt: u32) {
        if self.time != 0 {
            if !self.value.is_finite() || !self.rate.is_finite() {
                self.time = 0;
                return;
            }
            if self.time <= dt {
                self.value += (self.time as f32) * self.rate;
                self.time = 0;
            } else {
                self.value += (dt as f32) * self.rate;
                self.time = self.time.saturating_sub(dt);
            }
        }
    }
}

// ============================================================================
// 4. ai_follow_group (2 functions: 0x537c70, 0x538bf0)
// ============================================================================

/// Following group (`ai_follow_group`, `jp_ai_groups.h`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AiFollowGroup {
    pub followers: Vec<ActorId>,
    pub pos: Vec3,
    pub pos_w: f32,
    pub flags: u32,
    pub state: i32,
    pub stop_end: u32,
    pub drive_time: u32,
    pub leader: Option<ActorId>,
    pub car: Option<ActorId>,
}

impl AiFollowGroup {
    /// Deep copy assignment (`ai_follow_group::operator=`, `GAME 0x537c70`).
    pub fn assign_from(&mut self, other: &Self) {
        self.followers.clear();
        self.followers.extend_from_slice(&other.followers);
        self.pos = other.pos;
        self.pos_w = other.pos_w;
        self.flags = other.flags;
        self.state = other.state;
        self.stop_end = other.stop_end;
        self.drive_time = other.drive_time;
        self.leader = other.leader;
        self.car = other.car;
    }

    /// Scalar deleting destructor (`ai_follow_group::`scalar deleting destructor'`, `GAME 0x538bf0`).
    /// Clears owned follower storage and returns whether the caller requested heap deallocation (`flag & 1`).
    pub fn scalar_deleting_destroy(&mut self, delete_flag: u32) -> bool {
        self.followers.clear();
        self.leader = None;
        self.car = None;
        (delete_flag & 1) != 0
    }
}

// ============================================================================
// 5. ai_fight_followship & ai_fight_manager (18 functions: 0x5339f0..0x538c30)
// ============================================================================

/// Member of a fighting party (`ai_fight_member`, `jp_ai_groups.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AiFightMember {
    pub entity: ActorId,
    pub state: i32,
    pub unknown_8: i32,
    pub same_group: i32,
    pub unknown_10: i32,
}

impl AiFightMember {
    pub const fn new(entity: ActorId) -> Self {
        Self {
            entity,
            state: FIGHTSTATE_NEW,
            unknown_8: 0,
            same_group: 0,
            unknown_10: 0,
        }
    }
}

/// Sniff blob broadcast from a car party (`ai_blob`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AiSniffBlob {
    pub pos: Vec3,
    pub dir: Vec3,
    pub time: u32,
    pub flags: u32,
    pub actor: ActorId,
}

/// Per-target character contact timestamps (`ai_character_log`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AiCharacterLogEntry {
    pub shot_time: u32,
    pub seen_time: u32,
}

/// Recorded `LockSubstate` call on an entity.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SubstateLockCall {
    pub entity: ActorId,
    pub state: u32,
    pub substate: u32,
    pub param: f32,
    pub flags: u32,
    pub force: bool,
}

/// Recorded `Use_Actor` call on an entity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UseActorCall {
    pub entity: ActorId,
    pub target: ActorId,
    pub mode: u32,
    pub seat: u32,
    pub flags: u32,
}

/// Recorded `Intern_UseCar` call on an entity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InternUseCarCall {
    pub entity: ActorId,
    pub car: ActorId,
    pub seat: usize,
}

/// Recorded `C_sledovacka::AddCarHunt` call.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CarHuntCall {
    pub car: ActorId,
    pub target: Option<ActorId>,
    pub flags: u32,
    pub hunt_time: u32,
    pub pos: Vec3,
    pub speed_factor: f32,
}

/// Entity/human state in the fight simulation world.
#[derive(Debug, Clone, PartialEq)]
pub struct FightActorState {
    pub actor_type: u32,
    pub faction: u32,
    pub group_id: u32,
    pub alive: bool,
    pub pos: Vec3,
    pub dir: Vec3,
    pub car: Option<ActorId>,
    pub logs: BTreeMap<ActorId, AiCharacterLogEntry>,
    pub unlocked_substates: Vec<u32>,
    pub actions_cleared: u32,
    pub sniff_events: Vec<AiSniffBlob>,
}

impl Default for FightActorState {
    fn default() -> Self {
        Self {
            actor_type: ACTOR_ENTITY,
            faction: 0,
            group_id: 0,
            alive: true,
            pos: Vec3::ZERO,
            dir: Vec3::new(0.0, 0.0, 1.0),
            car: None,
            logs: BTreeMap::new(),
            unlocked_substates: Vec::new(),
            actions_cleared: 0,
            sniff_events: Vec::new(),
        }
    }
}

/// Seat placement result from `C_car::GetPlacementFromTCK1`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeatPlacement {
    pub pos: Vec3,
    pub dir: Vec3,
}

/// Car/railway state in the fight simulation world.
#[derive(Debug, Clone, PartialEq)]
pub struct FightCarState {
    pub actor_type: u32,
    pub pos: Vec3,
    pub speed: f32,
    pub death_fade_time: u32,
    pub engine_on: bool,
    pub seats: Vec<Option<ActorId>>,
    pub seat_placements: Vec<Option<SeatPlacement>>,
    pub seat_blocked: Vec<bool>,
    pub sled_status: u32,
}

impl Default for FightCarState {
    fn default() -> Self {
        Self {
            actor_type: ACTOR_CAR,
            pos: Vec3::ZERO,
            speed: 0.0,
            death_fade_time: 0,
            engine_on: false,
            seats: Vec::new(),
            seat_placements: Vec::new(),
            seat_blocked: Vec::new(),
            sled_status: SLED_STATUS_RUNNING,
        }
    }
}

impl FightCarState {
    pub fn owner(&self, seat: usize) -> Option<ActorId> {
        self.seats.get(seat).copied().flatten()
    }

    pub fn placement(&self, seat: usize) -> Option<SeatPlacement> {
        self.seat_placements.get(seat).copied().flatten()
    }
}

/// Group car metadata queried by `SetCommander` and `ai_fight_manager::Tick`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FightGroupInfo {
    pub cars: Vec<(ActorId, f32)>,
    pub closest_usable: Option<(ActorId, Option<Vec3>)>,
}

/// Self-contained world context for `AiFightManager` and `AiFightFollowship`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FightWorld {
    pub game_time: u32,
    pub player: Option<ActorId>,
    pub actors: BTreeMap<ActorId, FightActorState>,
    pub cars: BTreeMap<ActorId, FightCarState>,
    pub groups: BTreeMap<u32, FightGroupInfo>,
    pub substate_locks: Vec<SubstateLockCall>,
    pub use_actor_calls: Vec<UseActorCall>,
    pub intern_use_car_calls: Vec<InternUseCarCall>,
    pub sled_hunts: Vec<CarHuntCall>,
    pub sled_removed: Vec<ActorId>,
    pub sled_status_sets: Vec<(ActorId, u32)>,
    pub collision_queries: Vec<(Vec3, Vec3, u32)>,
}

impl FightWorld {
    pub fn has_car_group(&self, group_id: u32) -> bool {
        if group_id == 0 {
            return false;
        }
        self.groups
            .get(&group_id)
            .is_some_and(|g| !g.cars.is_empty())
    }

    pub fn group_car_factor(&self, group_id: u32, car: ActorId) -> f32 {
        if let Some(g) = self.groups.get(&group_id) {
            for &(cid, factor) in &g.cars {
                if cid == car && factor.is_finite() {
                    return factor;
                }
            }
        }
        1.0
    }

    pub fn get_car_closest_and_usable(&self, group_id: u32) -> Option<(ActorId, Option<Vec3>)> {
        self.groups.get(&group_id).and_then(|g| g.closest_usable)
    }

    pub fn actor_group_id(&self, actor: ActorId) -> u32 {
        self.actors.get(&actor).map_or(0, |a| a.group_id)
    }

    pub fn actor_faction(&self, actor: ActorId) -> u32 {
        self.actors.get(&actor).map_or(0, |a| a.faction)
    }

    pub fn actor_pos(&self, actor: ActorId) -> Vec3 {
        self.actors.get(&actor).map_or(Vec3::ZERO, |a| a.pos)
    }

    pub fn actor_car(&self, actor: ActorId) -> Option<ActorId> {
        self.actors.get(&actor).and_then(|a| a.car)
    }

    pub fn test_seat_line_blocked(
        &mut self,
        car_id: ActorId,
        seat: usize,
        pos: Vec3,
        neg_dir: Vec3,
    ) -> bool {
        self.collision_queries
            .push((pos, neg_dir, SEAT_BLOCK_COLL_MASK));
        self.cars
            .get(&car_id)
            .and_then(|c| c.seat_blocked.get(seat).copied())
            .unwrap_or(false)
    }
}

/// Fighting party (`ai_fight_followship`, `jp_ai_groups.h`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AiFightFollowship {
    pub pos: Vec3,
    pub car_place: Vec3,
    pub members: Vec<AiFightMember>,
    pub max_dist_sq: f32,
    pub check_time: u32,
    pub party_type: i32,
    pub place_mode: i32,
    pub stand_time: u32,
    pub commander: Option<ActorId>,
    pub target: Option<ActorId>,
    pub car: Option<ActorId>,
}

impl AiFightFollowship {
    pub fn get_type(&self) -> i32 {
        self.party_type
    }

    /// Re-elects the party commander and updates every member's `same_group` flag
    /// (`ai_fight_followship::SetCommander`, `GAME 0x533fc0`).
    pub fn set_commander(&mut self, world: &FightWorld) {
        if self.members.is_empty() {
            self.commander = None;
            return;
        }
        let mut first_with_group: Option<usize> = None;
        let mut chosen: Option<ActorId> = None;
        for (i, m) in self.members.iter().enumerate() {
            let group = world.actor_group_id(m.entity);
            if world.has_car_group(group) {
                chosen = Some(m.entity);
                break;
            }
            if first_with_group.is_none() && group != 0 {
                first_with_group = Some(i);
            }
        }
        self.commander = match chosen {
            Some(cmd) => Some(cmd),
            None => match first_with_group {
                Some(idx) => Some(self.members[idx].entity),
                None => Some(self.members[0].entity),
            },
        };
        let cmd_group = self.commander.map_or(0, |c| world.actor_group_id(c));
        for m in &mut self.members {
            let m_group = world.actor_group_id(m.entity);
            if cmd_group != 0 && cmd_group == m_group {
                m.same_group = 1;
            } else {
                m.same_group = 0;
            }
        }
    }

    /// Counts how many seats of `car_id` the party may take, or `0` if any seat is owned
    /// by a non-member, lacks placement, or has a blocked entry line
    /// (`ai_fight_followship::CountFreeSeats`, `GAME 0x5340d0`).
    pub fn count_free_seats(&self, car_id: ActorId, world: &mut FightWorld) -> u32 {
        let count = match world.cars.get(&car_id) {
            Some(c) => c.seats.len(),
            None => return 0,
        };
        if count == 0 {
            return 0;
        }
        if let Some(owner0) = world.cars.get(&car_id).and_then(|c| c.owner(0)) {
            if !self.members.iter().any(|m| m.entity == owner0) {
                return 0;
            }
        }
        for i in 0..count {
            let (owner, placement) = match world.cars.get(&car_id) {
                Some(c) => (c.owner(i), c.placement(i)),
                None => return 0,
            };
            if let Some(owner_id) = owner {
                if !self.members.iter().any(|m| m.entity == owner_id) {
                    return 0;
                }
            }
            let pl = match placement {
                Some(pl) if pl.pos.is_finite() && pl.dir.is_finite() => pl,
                _ => return 0,
            };
            let neg = pl.dir.scale(-1.0);
            if world.test_seat_line_blocked(car_id, i, pl.pos, neg) {
                return 0;
            }
        }
        count as u32
    }

    /// Splits eligible members (commander first, up to free seat count) into a new car party
    /// (`ai_fight_followship::TakeCar`, `GAME 0x534270`).
    pub fn take_car(&mut self, car_id: ActorId, world: &mut FightWorld) -> Option<Self> {
        let seats = self.count_free_seats(car_id, world) as usize;
        if seats == 0 {
            return None;
        }
        let max_seats = seats.min(MAX_TAKE_CAR_SEATS);
        let commander_id = self.commander?;
        let commander_group = world.actor_group_id(commander_id);

        let mut commander_slot: Option<usize> = None;
        let mut others: Vec<usize> = Vec::new();
        let mut count: usize = 0;

        for (i, m) in self.members.iter().enumerate() {
            if count >= max_seats {
                break;
            }
            let e = m.entity;
            let e_car = world.actor_car(e);
            let e_faction = world.actor_faction(e);
            let e_group = world.actor_group_id(e);
            if (e_car.is_none() || e_car == Some(car_id))
                && e_faction != ENTITY_FACTION_POLICE
                && commander_group == e_group
            {
                if e == commander_id {
                    commander_slot = Some(i);
                } else {
                    others.push(i);
                }
                count += 1;
            }
        }
        if count == 0 {
            return None;
        }
        let mut taken: Vec<usize> = Vec::with_capacity(count);
        if let Some(cmd_idx) = commander_slot {
            taken.push(cmd_idx);
        }
        taken.extend_from_slice(&others);

        let target_id = self.target?;
        let mut party = AiFightManager::new_car_party(car_id, target_id, world);
        for &idx in &taken {
            let ent = self.members[idx].entity;
            party.add_car_member(ent, world);
        }
        party.set_commander(world);
        party.place_mode = 0;

        for &idx in &taken {
            self.members[idx].same_group = 2;
        }
        let mut m_idx = self.members.len();
        while m_idx > 0 {
            m_idx -= 1;
            if self.members[m_idx].same_group == 2 {
                self.members.remove(m_idx);
            }
        }
        self.set_commander(world);
        Some(party)
    }

    /// Adds a member to a car party and assigns initial boarding/exiting/firing state
    /// (`ai_fight_followship::AddCarMember`, `GAME 0x534520`).
    pub fn add_car_member(&mut self, entity: ActorId, world: &mut FightWorld) {
        let mut how: i32 = 0;
        let ecar = world.actor_car(entity);
        if let Some(ecar_id) = ecar {
            let count = self.members.len();
            if Some(ecar_id) == self.car {
                if let Some(c) = world.cars.get(&ecar_id) {
                    if count < c.seats.len() && c.owner(count) == Some(entity) {
                        how = 2;
                    } else {
                        how = 1;
                    }
                } else {
                    how = 1;
                }
            } else if let Some(c) = world.cars.get(&ecar_id) {
                if c.actor_type != ACTOR_CAR {
                    how = 0;
                } else if c.speed.is_finite() && c.speed < 0.5 {
                    how = 1;
                }
            }
        }
        let state = match how {
            1 => {
                if let Some(ecar_id) = ecar {
                    world.use_actor_calls.push(UseActorCall {
                        entity,
                        target: ecar_id,
                        mode: HUMAN_USE_OUT,
                        seat: 0,
                        flags: 0,
                    });
                }
                FIGHTSTATE_GET_OUT
            }
            2 => FIGHTSTATE_FIRE,
            _ => FIGHTSTATE_NEW,
        };
        self.members.push(AiFightMember {
            entity,
            state,
            unknown_8: 0,
            same_group: 1,
            unknown_10: 0,
        });
    }

    /// Computes centroid `pos` and max squared spread `max_dist_sq` across members
    /// (`ai_fight_followship::ComputePosition`, `GAME 0x534810`).
    pub fn compute_position(&mut self, world: &FightWorld) {
        self.pos = Vec3::ZERO;
        self.max_dist_sq = 0.0;
        if self.members.is_empty() {
            return;
        }
        let mut sx = 0.0_f32;
        let mut sy = 0.0_f32;
        let mut sz = 0.0_f32;
        for m in &self.members {
            let p = world.actor_pos(m.entity);
            if p.is_finite() {
                sx += p.x;
                sy += p.y;
                sz += p.z;
            }
        }
        let inv = 1.0_f32 / (self.members.len() as f32);
        self.pos = Vec3::new(sx * inv, sy * inv, sz * inv);
        for m in &self.members {
            let p = world.actor_pos(m.entity);
            if p.is_finite() {
                let d = p.diff(self.pos);
                let dist_sq = d.square();
                if dist_sq.is_finite() && dist_sq > self.max_dist_sq {
                    self.max_dist_sq = dist_sq;
                }
            }
        }
    }

    /// Returns whether the party's car should pursue the target
    /// (`ai_fight_followship::mustCarHunt`, `GAME 0x534980`).
    pub fn must_car_hunt(&self, world: &FightWorld) -> bool {
        let target_id = match self.target {
            Some(t) => t,
            None => return false,
        };
        let target = match world.actors.get(&target_id) {
            Some(t) => t,
            None => return false,
        };
        if target.actor_type != ACTOR_PLAYER && target.actor_type != ACTOR_ENTITY {
            return false;
        }
        let frame_pos = match target.car {
            None => target.pos,
            Some(tc_id) => {
                let tc = match world.cars.get(&tc_id) {
                    Some(c) => c,
                    None => return false,
                };
                match tc.actor_type {
                    ACTOR_RAILWAY => {
                        if !tc.pos.is_finite() || !self.pos.is_finite() {
                            return false;
                        }
                        let d = self.pos.diff(tc.pos);
                        return d.square() > 10.0 * 10.0;
                    }
                    ACTOR_CAR => {
                        if tc.speed.is_finite()
                            && tc.speed > 2.0
                            && tc.pos.is_finite()
                            && self.pos.is_finite()
                        {
                            let d = self.pos.diff(tc.pos);
                            if d.square() > self.max_dist_sq {
                                return true;
                            }
                        }
                        tc.pos
                    }
                    _ => return false,
                }
            }
        };
        if !frame_pos.is_finite() || !self.pos.is_finite() {
            return false;
        }
        let dx = frame_pos.x - self.pos.x;
        let dz = frame_pos.z - self.pos.z;
        dx * dx + dz * dz > 100.0 * 100.0
    }

    /// Deep copy assignment (`ai_fight_followship::operator=`, `GAME 0x537e10`).
    pub fn assign_from(&mut self, other: &Self) {
        self.pos = other.pos;
        self.car_place = other.car_place;
        self.members.clear();
        self.members.extend_from_slice(&other.members);
        self.max_dist_sq = other.max_dist_sq;
        self.check_time = other.check_time;
        self.party_type = other.party_type;
        self.place_mode = other.place_mode;
        self.stand_time = other.stand_time;
        self.commander = other.commander;
        self.target = other.target;
        self.car = other.car;
    }

    /// Destructor releasing member vector (`ai_fight_followship::~ai_fight_followship`, `GAME 0x538c30`).
    pub fn destroy_followship(&mut self) {
        self.members.clear();
        self.commander = None;
        self.target = None;
        self.car = None;
    }

    /// Scalar deleting destructor (`ai_fight_followship::`scalar deleting destructor'`, `GAME 0x538c10`).
    pub fn scalar_deleting_destroy(&mut self, delete_flag: u32) -> bool {
        self.destroy_followship();
        (delete_flag & 1) != 0
    }
}

/// Manager of active AI fighting parties (`ai_fight_manager`, `jp_ai_groups.h`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AiFightManager {
    pub parties: Vec<AiFightFollowship>,
}

impl AiFightManager {
    pub fn init(&mut self) {
        self.parties.clear();
    }

    /// Adds `entity` to an existing foot party matching `(target, faction)` or forms a new party
    /// (`ai_fight_manager::JoinParty`, `GAME 0x5339f0`).
    pub fn join_party(&mut self, entity: ActorId, target: ActorId, world: &FightWorld) {
        let e_faction = world.actor_faction(entity);
        for party in &mut self.parties {
            if party.target == Some(target) {
                let cmd_faction = party.commander.map_or(0, |c| world.actor_faction(c));
                if cmd_faction == e_faction && party.get_type() != FIGHTPARTY_IN_CAR {
                    if party.members.iter().any(|m| m.entity == entity) {
                        return;
                    }
                    party.members.push(AiFightMember::new(entity));
                    party.set_commander(world);
                    party.check_time = party.check_time.saturating_add(1000);
                    return;
                }
            }
        }
        let mut m = AiFightMember::new(entity);
        m.same_group = if world.actor_group_id(entity) != 0 {
            1
        } else {
            0
        };
        m.unknown_10 = 0;
        let mut np = AiFightFollowship {
            pos: Vec3::ZERO,
            car_place: Vec3::ZERO,
            members: vec![m],
            max_dist_sq: 0.0,
            check_time: world.game_time.saturating_add(500),
            party_type: FIGHTPARTY_ON_FOOT,
            place_mode: 0,
            stand_time: 0,
            commander: None,
            target: Some(target),
            car: None,
        };
        np.set_commander(world);
        self.parties.push(np);
    }

    /// Removes `entity` from its party (optionally restricted to `target`)
    /// (`ai_fight_manager::LeaveParty`, `GAME 0x533c50`).
    pub fn leave_party(
        &mut self,
        entity: ActorId,
        target: Option<ActorId>,
        world: &mut FightWorld,
    ) {
        let e_faction = world.actor_faction(entity);
        for i in 0..self.parties.len() {
            if let Some(t) = target {
                let cmd_faction = self.parties[i]
                    .commander
                    .map_or(0, |c| world.actor_faction(c));
                if self.parties[i].target != Some(t) || cmd_faction != e_faction {
                    continue;
                }
            }
            if let Some(j) = self.parties[i]
                .members
                .iter()
                .position(|m| m.entity == entity)
            {
                self.parties[i].members.remove(j);
                if self.parties[i].get_type() == FIGHTPARTY_IN_CAR {
                    if self.parties[i].members.is_empty() {
                        self.disband_car_party(i, false, world);
                    }
                } else if self.parties[i].members.is_empty() {
                    self.parties.remove(i);
                } else {
                    self.parties[i].set_commander(world);
                }
                return;
            }
        }
    }

    /// Creates a new `FIGHTPARTY_IN_CAR` party and marks the car's `death_fade_time`
    /// (`ai_fight_manager::NewCarParty`, `GAME 0x5344a0`).
    pub fn new_car_party(
        car: ActorId,
        target: ActorId,
        world: &mut FightWorld,
    ) -> AiFightFollowship {
        if let Some(c) = world.cars.get_mut(&car) {
            c.death_fade_time = CAR_DEATH_FADE_PARTY;
        }
        AiFightFollowship {
            pos: Vec3::ZERO,
            car_place: Vec3::ZERO,
            members: Vec::new(),
            max_dist_sq: 0.0,
            check_time: world.game_time,
            party_type: FIGHTPARTY_IN_CAR,
            place_mode: 0,
            stand_time: 0,
            commander: None,
            target: Some(target),
            car: Some(car),
        }
    }

    /// Disbands a car party, unlocks member fight substates, clears actions, and rejoins members on foot
    /// (`ai_fight_manager::DisbandCarParty`, `GAME 0x534b20`).
    pub fn disband_car_party(
        &mut self,
        party_index: usize,
        adjust_time: bool,
        world: &mut FightWorld,
    ) {
        if party_index >= self.parties.len() {
            return;
        }
        let target = self.parties[party_index].target;
        let car_id = self.parties[party_index].car;
        if let Some(cid) = car_id {
            if let Some(c) = world.cars.get_mut(&cid) {
                if c.death_fade_time >= CAR_DEATH_FADE_PARTY {
                    c.death_fade_time = c.death_fade_time.saturating_sub(CAR_DEATH_FADE_PARTY);
                }
            }
        }
        let entities: Vec<ActorId> = self.parties[party_index]
            .members
            .iter()
            .map(|m| m.entity)
            .collect();
        for &ent in &entities {
            if let Some(actor) = world.actors.get_mut(&ent) {
                actor.unlocked_substates.push(ENTITY_STATE_FIGHT);
                actor.actions_cleared = actor.actions_cleared.saturating_add(1);
            }
        }
        self.parties[party_index].members.clear();
        self.parties.remove(party_index);
        if let Some(t) = target {
            for &ent in &entities {
                self.join_party(ent, t, world);
            }
            if adjust_time {
                self.adjust_form_time(t);
            }
        }
    }

    /// Delays the next formation check by 10 s for all on-foot parties targeting `target`
    /// (`ai_fight_manager::AdjustFormTime`, `GAME 0x534d50`).
    pub fn adjust_form_time(&mut self, target: ActorId) {
        for party in &mut self.parties {
            if party.target == Some(target) && party.get_type() == FIGHTPARTY_ON_FOOT {
                party.check_time = party.check_time.saturating_add(10_000);
            }
        }
    }

    /// Finds the party containing `entity` (optionally filtered by `target`) and returns `(party, member_index)`
    /// (`ai_fight_manager::GetParty`, `GAME 0x534db0`).
    pub fn get_party(
        &self,
        entity: ActorId,
        target: Option<ActorId>,
    ) -> Option<(&AiFightFollowship, usize)> {
        for party in &self.parties {
            if let Some(t) = target {
                if party.target != Some(t) {
                    continue;
                }
            }
            for (j, m) in party.members.iter().enumerate() {
                if m.entity == entity {
                    return Some((party, j));
                }
            }
        }
        None
    }

    /// Clears all party member vectors and removes all parties
    /// (`ai_fight_manager::Destroy`, `GAME 0x534f70`).
    pub fn destroy(&mut self) {
        let mut i = self.parties.len();
        while i > 0 {
            i -= 1;
            self.parties[i].members.clear();
        }
        self.parties.clear();
    }

    /// Destructor (`ai_fight_manager::~ai_fight_manager`, `GAME 0x538af0`).
    pub fn drop_manager(&mut self) {
        self.destroy();
    }

    /// Advances all fighting parties for one frame
    /// (`ai_fight_manager::Tick`, `GAME 0x5350b0`).
    pub fn tick(&mut self, world: &mut FightWorld) {
        let time = world.game_time;
        let mut i = self.parties.len();
        while i > 0 {
            i -= 1;
            if self.parties[i].members.is_empty() {
                self.parties.remove(i);
                continue;
            }
            if self.parties[i].check_time >= time {
                if self.parties[i].get_type() == FIGHTPARTY_IN_CAR {
                    self.tick_car_party_members(i, time, world);
                }
            } else {
                self.parties[i].check_time = time.saturating_add(2000);
                self.parties[i].compute_position(world);
                match self.parties[i].get_type() {
                    FIGHTPARTY_ON_FOOT => {
                        self.tick_foot_party_form(i, world);
                    }
                    FIGHTPARTY_IN_CAR if self.tick_car_party_strategy(i, time, world) => {
                        return;
                    }
                    _ => {}
                }
            }
        }
    }

    fn tick_car_party_members(&mut self, party_idx: usize, time: u32, world: &mut FightWorld) {
        let party = &mut self.parties[party_idx];
        let mode1 = party.place_mode == 1;
        let mode2 = party.place_mode == 2;
        let member_count = party.members.len();
        let target_id = party.target;
        let commander_id = party.commander;
        let car_id = match party.car {
            Some(c) => c,
            None => return,
        };

        for j in 0..member_count {
            let ent = party.members[j].entity;
            world.substate_locks.push(SubstateLockCall {
                entity: ent,
                state: ENTITY_STATE_FIGHT,
                substate: ENTITY_SUB_FIGHT_PARTY,
                param: FIGHTSTATE_FIGHT as f32,
                flags: 0,
                force: false,
            });
            let (recent_shot, recent_seen) = match target_id
                .and_then(|tid| world.actors.get(&ent).and_then(|a| a.logs.get(&tid)))
            {
                Some(log) => (
                    time.wrapping_sub(log.shot_time) < 2000,
                    time.wrapping_sub(log.seen_time) < 3000,
                ),
                None => (false, false),
            };

            let m = &mut party.members[j];
            match m.state {
                FIGHTSTATE_NEW => {
                    if party.place_mode == 0 {
                        continue;
                    }
                    if j == 0 {
                        if !recent_shot || member_count > 2 {
                            m.state = FIGHTSTATE_CARSTOP;
                        } else {
                            m.state = FIGHTSTATE_FIGHT;
                        }
                    } else {
                        if party.place_mode == 2 {
                            m.state = FIGHTSTATE_FIGHT;
                        }
                        if party.place_mode == 1 {
                            m.state = FIGHTSTATE_GOTO_CAR;
                        }
                    }
                }
                FIGHTSTATE_GOTO_CAR => {
                    let pos = world.actor_pos(ent);
                    let car_pos = world.cars.get(&car_id).map_or(Vec3::ZERO, |c| c.pos);
                    let dist = car_pos.diff(pos).square();
                    if recent_shot && recent_seen {
                        if dist < 25.0 {
                            m.state = FIGHTSTATE_CROUCH;
                        } else {
                            m.state = FIGHTSTATE_FIGHT;
                        }
                    } else if Some(ent) == commander_id {
                        m.state = FIGHTSTATE_TO_SEAT;
                    } else if dist < 25.0 {
                        m.state = FIGHTSTATE_CROUCH;
                    } else {
                        world.substate_locks.push(SubstateLockCall {
                            entity: ent,
                            state: ENTITY_STATE_FIGHT,
                            substate: ENTITY_SUB_FIGHT_PARTY,
                            param: FIGHTSTATE_GOTO_CAR as f32,
                            flags: 0,
                            force: false,
                        });
                    }
                }
                FIGHTSTATE_CROUCH => {
                    world.substate_locks.push(SubstateLockCall {
                        entity: ent,
                        state: ENTITY_STATE_FIGHT,
                        substate: ENTITY_SUB_FIGHT_PARTY,
                        param: FIGHTSTATE_CROUCH as f32,
                        flags: 0,
                        force: false,
                    });
                }
                FIGHTSTATE_TO_SEAT => {
                    if recent_shot || mode2 {
                        m.state = FIGHTSTATE_CROUCH;
                        continue;
                    }
                    let placement = world.cars.get(&car_id).and_then(|c| c.placement(j));
                    if let Some(pl) = placement {
                        let ent_pos = world.actor_pos(ent);
                        let seat_owner = world.cars.get(&car_id).and_then(|c| c.owner(j));
                        if let Some(player_id) = world.player {
                            let player_pos = world.actor_pos(player_id);
                            if player_pos.diff(ent_pos).square() > 100.0 * 100.0
                                && ent_pos.diff(pl.pos).square() < 20.0 * 20.0
                                && seat_owner.is_none()
                            {
                                world.intern_use_car_calls.push(InternUseCarCall {
                                    entity: ent,
                                    car: car_id,
                                    seat: j,
                                });
                                if let Some(a) = world.actors.get_mut(&ent) {
                                    a.car = Some(car_id);
                                }
                                if let Some(c) = world.cars.get_mut(&car_id) {
                                    if j < c.seats.len() {
                                        c.seats[j] = Some(ent);
                                    }
                                    if j == 0 {
                                        c.engine_on = true;
                                    }
                                }
                                m.state = FIGHTSTATE_FIRE;
                                continue;
                            }
                        }
                        let dx = ent_pos.x - pl.pos.x;
                        let dz = ent_pos.z - pl.pos.z;
                        if dx * dx + dz * dz < 0.16 {
                            m.state = if seat_owner.is_some() {
                                FIGHTSTATE_SEAT_TAKEN
                            } else {
                                FIGHTSTATE_GET_IN
                            };
                        } else {
                            world.substate_locks.push(SubstateLockCall {
                                entity: ent,
                                state: ENTITY_STATE_FIGHT,
                                substate: ENTITY_SUB_FIGHT_PARTY,
                                param: FIGHTSTATE_TO_SEAT as f32,
                                flags: 0,
                                force: false,
                            });
                        }
                    } else {
                        m.state = FIGHTSTATE_CROUCH;
                    }
                }
                FIGHTSTATE_GET_IN => {
                    let ent_car = world.actor_car(ent);
                    if ent_car == Some(car_id) {
                        m.state = FIGHTSTATE_FIRE;
                        if j == 0 {
                            if let Some(c) = world.cars.get_mut(&car_id) {
                                c.engine_on = true;
                            }
                        }
                        continue;
                    }
                    if ent_car.is_some() {
                        m.state = FIGHTSTATE_GET_OUT;
                        continue;
                    }
                    if let Some(pl) = world.cars.get(&car_id).and_then(|c| c.placement(j)) {
                        let ent_pos = world.actor_pos(ent);
                        let dx = ent_pos.x - pl.pos.x;
                        let dz = ent_pos.z - pl.pos.z;
                        if dx * dx + dz * dz > 1.0 {
                            m.state = FIGHTSTATE_TO_SEAT;
                            continue;
                        }
                    }
                    world.substate_locks.push(SubstateLockCall {
                        entity: ent,
                        state: ENTITY_STATE_FIGHT,
                        substate: ENTITY_SUB_FIGHT_PARTY,
                        param: FIGHTSTATE_GET_IN as f32,
                        flags: 0,
                        force: false,
                    });
                }
                FIGHTSTATE_GET_OUT => {
                    if world.actor_car(ent).is_none() {
                        m.state = FIGHTSTATE_FIGHT;
                    } else {
                        world.substate_locks.push(SubstateLockCall {
                            entity: ent,
                            state: ENTITY_STATE_FIGHT,
                            substate: ENTITY_SUB_FIGHT_PARTY,
                            param: FIGHTSTATE_GET_OUT as f32,
                            flags: 0,
                            force: false,
                        });
                    }
                }
                FIGHTSTATE_DRIVER => {
                    world.substate_locks.push(SubstateLockCall {
                        entity: ent,
                        state: ENTITY_STATE_FIGHT,
                        substate: ENTITY_SUB_FIGHT_PARTY,
                        param: FIGHTSTATE_DRIVER as f32,
                        flags: 0,
                        force: false,
                    });
                }
                FIGHTSTATE_FIRE => {
                    world.substate_locks.push(SubstateLockCall {
                        entity: ent,
                        state: ENTITY_STATE_FIGHT,
                        substate: ENTITY_SUB_FIGHT_PARTY,
                        param: FIGHTSTATE_FIRE as f32,
                        flags: 0,
                        force: false,
                    });
                }
                FIGHTSTATE_CARSTOP => {
                    if recent_shot && recent_seen && j == 0 {
                        m.state = FIGHTSTATE_CROUCH;
                        continue;
                    }
                    if mode1 {
                        m.state = FIGHTSTATE_TO_SEAT;
                        continue;
                    }
                    world.substate_locks.push(SubstateLockCall {
                        entity: ent,
                        state: ENTITY_STATE_FIGHT,
                        substate: ENTITY_SUB_FIGHT_PARTY,
                        param: FIGHTSTATE_CARSTOP as f32,
                        flags: 0,
                        force: false,
                    });
                }
                FIGHTSTATE_CARAIM => {
                    if recent_shot && recent_seen && j == 0 {
                        m.state = FIGHTSTATE_CROUCH;
                        continue;
                    }
                    world.substate_locks.push(SubstateLockCall {
                        entity: ent,
                        state: ENTITY_STATE_FIGHT,
                        substate: ENTITY_SUB_FIGHT_PARTY,
                        param: FIGHTSTATE_CARAIM as f32,
                        flags: 0,
                        force: false,
                    });
                }
                FIGHTSTATE_SEAT_TAKEN => {
                    world.substate_locks.push(SubstateLockCall {
                        entity: ent,
                        state: ENTITY_STATE_FIGHT,
                        substate: ENTITY_SUB_FIGHT_PARTY,
                        param: FIGHTSTATE_SEAT_TAKEN as f32,
                        flags: 0,
                        force: false,
                    });
                }
                _ => {}
            }
        }
    }

    fn tick_foot_party_form(&mut self, party_idx: usize, world: &mut FightWorld) {
        let target_id = match self.parties[party_idx].target {
            Some(t) => t,
            None => return,
        };
        let (target_type, target_car) = match world.actors.get(&target_id) {
            Some(a) => (a.actor_type, a.car),
            None => return,
        };
        if target_type != ACTOR_PLAYER && target_type != ACTOR_ENTITY {
            return;
        }
        let tc_id = match target_car {
            Some(c) => c,
            None => return,
        };
        let (tc_type, tc_pos, tc_speed) = match world.cars.get(&tc_id) {
            Some(c) => (c.actor_type, c.pos, c.speed),
            None => return,
        };
        if tc_type != ACTOR_CAR || !tc_pos.is_finite() || !tc_speed.is_finite() {
            return;
        }
        let d = tc_pos.diff(self.parties[party_idx].pos);
        if d.square() > 20.0 * 20.0 && tc_speed > 3.0 {
            let cmd_group = self.parties[party_idx]
                .commander
                .map_or(0, |c| world.actor_group_id(c));
            if let Some((car_id, maybe_place)) = world.get_car_closest_and_usable(cmd_group) {
                if let Some(mut new_party) = self.parties[party_idx].take_car(car_id, world) {
                    if let Some(place) = maybe_place {
                        new_party.place_mode = 2;
                        new_party.car_place = place;
                    } else {
                        new_party.place_mode = 1;
                    }
                    self.parties.push(new_party);
                }
            }
        }
    }

    /// Returns `true` when `ai_fight_manager::Tick` exits early (matching C++ `return;`).
    fn tick_car_party_strategy(
        &mut self,
        party_idx: usize,
        time: u32,
        world: &mut FightWorld,
    ) -> bool {
        let car_id = match self.parties[party_idx].car {
            Some(c) => c,
            None => return false,
        };
        let target_id = match self.parties[party_idx].target {
            Some(t) => t,
            None => return false,
        };
        let (target_pos, target_dir, target_type, target_car) = match world.actors.get(&target_id) {
            Some(a) => (a.pos, a.dir, a.actor_type, a.car),
            None => return false,
        };

        let blob = AiSniffBlob {
            pos: target_pos,
            dir: target_dir,
            time,
            flags: 0,
            actor: target_id,
        };
        let num = self.parties[party_idx].members.len();
        let mut in_car: usize = 0;
        for j in 0..num {
            let ent = self.parties[party_idx].members[j].entity;
            if let Some(actor) = world.actors.get_mut(&ent) {
                if actor.car == Some(car_id) {
                    in_car += 1;
                }
                actor.sniff_events.push(blob);
            }
        }

        let car_speed = world.cars.get(&car_id).map_or(0.0, |c| c.speed);
        if self.parties[party_idx].stand_time < FIGHT_HUNT_ENDED {
            if num == in_car && car_speed.is_finite() && car_speed < 2.0 {
                self.parties[party_idx].stand_time =
                    self.parties[party_idx].stand_time.saturating_add(2000);
            } else {
                self.parties[party_idx].stand_time = 4000;
            }
        }
        if self.parties[party_idx].stand_time >= 10_000
            && self.parties[party_idx].stand_time < FIGHT_HUNT_ENDED
        {
            if let Some(c) = world.cars.get_mut(&car_id) {
                c.sled_status = SLED_STATUS_FAILED;
            }
            world.sled_status_sets.push((car_id, SLED_STATUS_FAILED));
            self.parties[party_idx].stand_time = FIGHT_HUNT_ENDED;
        }

        if num == in_car {
            if (target_type == ACTOR_PLAYER || target_type == ACTOR_ENTITY) && target_car.is_none()
            {
                let car_pos = world.cars.get(&car_id).map_or(Vec3::ZERO, |c| c.pos);
                let d = target_pos.diff(car_pos);
                if d.square() < 25.0 * 25.0 {
                    world.sled_removed.push(car_id);
                }
                if car_speed.is_finite() && car_speed < 0.5 {
                    for m in &mut self.parties[party_idx].members {
                        m.state = FIGHTSTATE_GET_OUT;
                    }
                }
            } else {
                let driver_dead = world
                    .cars
                    .get(&car_id)
                    .and_then(|c| c.owner(0))
                    .and_then(|owner_id| world.actors.get(&owner_id))
                    .is_some_and(|owner| !owner.alive);
                if driver_dead {
                    world.sled_removed.push(car_id);
                    if car_speed.is_finite() && car_speed < 0.5 {
                        for m in &mut self.parties[party_idx].members {
                            m.state = FIGHTSTATE_GET_OUT;
                        }
                        if let Some(c) = world.cars.get_mut(&car_id) {
                            c.death_fade_time = 0;
                        }
                    }
                } else if self.parties[party_idx].stand_time >= FIGHT_HUNT_ENDED {
                    if let Some(c) = world.cars.get_mut(&car_id) {
                        c.death_fade_time = CAR_DEATH_FADE_START;
                    }
                    world.sled_removed.push(car_id);
                    for m in &mut self.parties[party_idx].members {
                        m.state = FIGHTSTATE_GET_OUT;
                    }
                    return true;
                } else {
                    for (j, m) in self.parties[party_idx].members.iter_mut().enumerate() {
                        m.state = if j == 0 {
                            FIGHTSTATE_DRIVER
                        } else {
                            FIGHTSTATE_FIRE
                        };
                    }
                    let cmd_group = self.parties[party_idx]
                        .commander
                        .map_or(0, |c| world.actor_group_id(c));
                    let factor = world.group_car_factor(cmd_group, car_id);
                    world.sled_hunts.push(CarHuntCall {
                        car: car_id,
                        target: Some(target_id),
                        flags: SLEDF_ROBERTEK,
                        hunt_time: 300,
                        pos: Vec3::ZERO,
                        speed_factor: factor,
                    });
                    let status = world
                        .cars
                        .get(&car_id)
                        .map_or(SLED_STATUS_RUNNING, |c| c.sled_status);
                    match status {
                        SLED_STATUS_DONE | SLED_STATUS_DRIVER_DEAD => {
                            world.sled_removed.push(car_id);
                            for m in &mut self.parties[party_idx].members {
                                m.state = FIGHTSTATE_GET_OUT;
                            }
                            return true;
                        }
                        SLED_STATUS_FAILED => {
                            self.parties[party_idx].stand_time = FIGHT_HUNT_ENDED;
                            if let Some(c) = world.cars.get_mut(&car_id) {
                                c.death_fade_time = CAR_DEATH_FADE_START;
                            }
                            world.sled_removed.push(car_id);
                            for m in &mut self.parties[party_idx].members {
                                m.state = FIGHTSTATE_GET_OUT;
                            }
                            return true;
                        }
                        SLED_STATUS_NO_ENERGY => {
                            if let Some(c) = world.cars.get_mut(&car_id) {
                                c.death_fade_time = CAR_DEATH_FADE_START;
                            }
                            world.sled_removed.push(car_id);
                            for m in &mut self.parties[party_idx].members {
                                m.state = FIGHTSTATE_GET_OUT;
                            }
                            return true;
                        }
                        _ => {}
                    }
                }
            }
            false
        } else if self.parties[party_idx].must_car_hunt(world)
            && self.parties[party_idx].stand_time < FIGHT_HUNT_ENDED
        {
            if car_speed.is_finite() && car_speed > 0.5 {
                return false;
            }
            self.parties[party_idx].stand_time = 0;
            let car_pos = world.cars.get(&car_id).map_or(Vec3::ZERO, |c| c.pos);
            let mut d = car_pos.diff(self.parties[party_idx].pos);
            d.y = 0.0;
            d = d.scale(0.8);
            let dist = d.square();
            let cmd_in_car = self.parties[party_idx]
                .commander
                .and_then(|c| world.actor_car(c))
                == Some(car_id);
            let close_enough = dist <= self.parties[party_idx].max_dist_sq && dist <= 7.0 * 7.0;

            if cmd_in_car || close_enough {
                for m in &mut self.parties[party_idx].members {
                    if world.actor_car(m.entity) == Some(car_id) {
                        m.state = FIGHTSTATE_FIRE;
                    } else {
                        m.state = FIGHTSTATE_TO_SEAT;
                    }
                }
            } else {
                for m in &mut self.parties[party_idx].members {
                    if world.actor_car(m.entity) == Some(car_id) {
                        m.state = FIGHTSTATE_FIRE;
                    } else {
                        if m.state == FIGHTSTATE_FIGHT {
                            m.state = FIGHTSTATE_GOTO_CAR;
                        }
                        if m.state == FIGHTSTATE_CROUCH {
                            m.state = FIGHTSTATE_TO_SEAT;
                        }
                    }
                }
            }
            false
        } else {
            world.sled_removed.push(car_id);
            if car_speed.is_finite() && car_speed < 0.5 {
                let mut waiting: usize = 0;
                for m in &mut self.parties[party_idx].members {
                    let ent_car = world.actor_car(m.entity);
                    if ent_car.is_some() {
                        m.state = FIGHTSTATE_GET_OUT;
                    }
                    if ent_car.is_none() && m.state != FIGHTSTATE_GET_IN {
                        m.state = FIGHTSTATE_FIGHT;
                    }
                    if m.state == FIGHTSTATE_GET_IN {
                        waiting += 1;
                    }
                }
                if waiting == 0 {
                    self.disband_car_party(party_idx, false, world);
                }
            }
            true
        }
    }

    /// Removes `actor` from all fighting parties (as target, car, or member)
    /// (`ai_fight_manager::Invalidate`, `GAME 0x536200`).
    pub fn invalidate(&mut self, actor: ActorId, world: &mut FightWorld) {
        let mut i = self.parties.len();
        while i > 0 {
            i -= 1;
            if self.parties[i].target == Some(actor) {
                if self.parties[i].get_type() == FIGHTPARTY_IN_CAR {
                    if let Some(cid) = self.parties[i].car {
                        world.sled_removed.push(cid);
                    }
                    self.parties[i].target = None;
                    self.disband_car_party(i, false, world);
                } else {
                    self.parties.remove(i);
                }
            } else if self.parties[i].car == Some(actor) {
                self.disband_car_party(i, false, world);
            } else {
                let mut j = self.parties[i].members.len();
                while j > 0 {
                    j -= 1;
                    if self.parties[i].members[j].entity == actor {
                        self.parties[i].members.remove(j);
                    }
                }
                if self.parties[i].members.is_empty() {
                    if self.parties[i].get_type() == FIGHTPARTY_IN_CAR {
                        if let Some(cid) = self.parties[i].car {
                            world.sled_removed.push(cid);
                        }
                        self.disband_car_party(i, false, world);
                    } else {
                        self.parties.remove(i);
                    }
                } else {
                    self.parties[i].set_commander(world);
                }
            }
        }
    }
}

// ============================================================================
// 6. ai_police_action & ai_animitem_manager (9 functions: 0x538c80..0x53e270)
// ============================================================================

/// Tri-state suspect vehicle tracking (`C_car*` where `-1` means unseen, `NULL` means on foot).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SuspectCar {
    #[default]
    Unknown,
    None,
    Car(ActorId),
}

impl SuspectCar {
    pub fn matches(self, actual: Option<ActorId>) -> bool {
        match (self, actual) {
            (Self::None, None) => true,
            (Self::Car(a), Some(b)) => a == b,
            _ => false,
        }
    }
}

/// Optional payload attached to an officer event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PoliceEventData {
    #[default]
    None,
    PhoneIndex(usize),
}

/// Recorded officer event dispatched by `ai_police_action`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoliceEventRecord {
    pub recipient: ActorId,
    pub sender: Option<ActorId>,
    pub event: u32,
    pub data: PoliceEventData,
}

/// Summary of an officer's current base job for `PanoveCekamVasNaWCSesynchronizujemSiCas`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OfficerBaseJob {
    pub job_type: u32,
    pub state: i32,
    pub has_path: bool,
    pub time: u32,
}

/// State of an officer or suspect in the police simulation world.
#[derive(Debug, Clone, PartialEq)]
pub struct PoliceActorState {
    pub actor_type: u32,
    pub alive: bool,
    pub pos: Vec3,
    pub car: Option<ActorId>,
    pub ai_substate: u32,
    pub ai_state_flags: u32,
    pub killer: Option<ActorId>,
    pub has_kickdriver: bool,
    pub visible_suspects: Vec<ActorId>,
    pub hearable_suspects: Vec<ActorId>,
    pub base_job: Option<OfficerBaseJob>,
    pub log_touches: Vec<ActorId>,
}

impl Default for PoliceActorState {
    fn default() -> Self {
        Self {
            actor_type: ACTOR_ENTITY,
            alive: true,
            pos: Vec3::ZERO,
            car: None,
            ai_substate: ENTITY_SUB_POLICE_IDLE,
            ai_state_flags: 0,
            killer: None,
            has_kickdriver: false,
            visible_suspects: Vec::new(),
            hearable_suspects: Vec::new(),
            base_job: None,
            log_touches: Vec::new(),
        }
    }
}

/// State of a vehicle in the police simulation world.
#[derive(Debug, Clone, PartialEq)]
pub struct PoliceCarState {
    pub actor_type: u32,
    pub pos: Vec3,
    pub speed: f32,
    pub drive_speed: f32,
    pub velocity: Vec3,
    pub owner0: Option<ActorId>,
    pub usable_flags: u32,
    pub siren: bool,
    pub police_car: bool,
    pub must_steal: bool,
    pub sled_status: u32,
    pub vole_mode: i32,
    pub devaaateee_timer: u32,
    pub traffic_reclaims: bool,
}

impl Default for PoliceCarState {
    fn default() -> Self {
        Self {
            actor_type: ACTOR_CAR,
            pos: Vec3::ZERO,
            speed: 0.0,
            drive_speed: 0.0,
            velocity: Vec3::ZERO,
            owner0: None,
            usable_flags: CARUSABLE_ORDER | CARUSABLE_WHEELS,
            siren: false,
            police_car: true,
            must_steal: false,
            sled_status: SLED_STATUS_RUNNING,
            vole_mode: 0,
            devaaateee_timer: 0,
            traffic_reclaims: false,
        }
    }
}

impl PoliceCarState {
    pub fn is_usable(&self, mask: u32) -> bool {
        (self.usable_flags & mask) == mask
    }
}

/// Telephone booth entry (`C_game::S_Telephone`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PoliceTelephone {
    pub frame_pos: Option<Vec3>,
    pub cache_pos: Vec3,
}

impl PoliceTelephone {
    pub fn world_pos(&self) -> Vec3 {
        self.frame_pos.unwrap_or(self.cache_pos)
    }
}

/// Self-contained world context for `AiPoliceAction`.
#[derive(Debug, Clone, PartialEq)]
pub struct PoliceWorld {
    pub game_time: u32,
    pub speed_factor: f32,
    pub camera_pos: Vec3,
    pub actors: BTreeMap<ActorId, PoliceActorState>,
    pub cars: BTreeMap<ActorId, PoliceCarState>,
    pub telephones: Vec<PoliceTelephone>,
    pub district_wanted: Vec<ActorId>,
    pub events: Vec<PoliceEventRecord>,
    pub finished_actions: Vec<i32>,
    pub filed_reports: Vec<(ActorId, SuspectCar, bool)>,
    pub district_reports: Vec<ActorId>,
    pub roadblock_requests: Vec<ActorId>,
    pub kill_escalations: Vec<ActorId>,
    pub arrest_escalations: Vec<ActorId>,
    pub change_tables_history: Vec<bool>,
    pub coll_frames_removed: Vec<ActorId>,
    pub coll_frames_added: Vec<(ActorId, f32)>,
    pub sled_removed: Vec<ActorId>,
    pub sled_hunts: Vec<CarHuntCall>,
}

impl Default for PoliceWorld {
    fn default() -> Self {
        Self {
            game_time: 0,
            speed_factor: 1.0,
            camera_pos: Vec3::ZERO,
            actors: BTreeMap::new(),
            cars: BTreeMap::new(),
            telephones: Vec::new(),
            district_wanted: Vec::new(),
            events: Vec::new(),
            finished_actions: Vec::new(),
            filed_reports: Vec::new(),
            district_reports: Vec::new(),
            roadblock_requests: Vec::new(),
            kill_escalations: Vec::new(),
            arrest_escalations: Vec::new(),
            change_tables_history: Vec::new(),
            coll_frames_removed: Vec::new(),
            coll_frames_added: Vec::new(),
            sled_removed: Vec::new(),
            sled_hunts: Vec::new(),
        }
    }
}

impl PoliceWorld {
    pub fn is_district_wanted(&self, suspect: ActorId) -> bool {
        self.district_wanted.contains(&suspect)
    }

    pub fn report_to_district(&mut self, suspect: ActorId) {
        if !self.district_wanted.contains(&suspect) {
            self.district_wanted.push(suspect);
        }
        self.district_reports.push(suspect);
    }

    pub fn actor_pos(&self, id: ActorId) -> Vec3 {
        self.actors.get(&id).map_or(Vec3::ZERO, |a| a.pos)
    }

    pub fn car_pos(&self, id: ActorId) -> Vec3 {
        self.cars.get(&id).map_or(Vec3::ZERO, |c| c.pos)
    }

    pub fn emit_event(
        &mut self,
        recipient: ActorId,
        sender: Option<ActorId>,
        event: u32,
        data: PoliceEventData,
    ) {
        self.events.push(PoliceEventRecord {
            recipient,
            sender,
            event,
            data,
        });
    }
}

/// Active police pursuit/fine/arrest action (`ai_police_action`, `jp_ai_prislusnici.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct AiPoliceAction {
    pub last_pos: Vec3,
    pub last_dir: Vec3,
    pub members: Vec<ActorId>,
    pub last_pos_time: u32,
    pub state: i32,
    pub id: i32,
    pub substate: i32,
    pub block_way_time: u32,
    pub start_time: u32,
    pub last_seen: u32,
    pub seen_time: u32,
    pub next_call_time: u32,
    pub unusable_time: u32,
    pub flags: i32,
    pub seat_reset_time: u32,
    pub unknown_58: i32,
    pub car: Option<ActorId>,
    pub suspect: Option<ActorId>,
    pub suspect_car: SuspectCar,
    pub on_foot: bool,
}

impl Default for AiPoliceAction {
    fn default() -> Self {
        Self {
            last_pos: Vec3::ZERO,
            last_dir: Vec3::new(1.0, 0.0, 0.0),
            members: Vec::new(),
            last_pos_time: 0,
            state: POLICEACT_ENDED,
            id: 0,
            substate: POLICEACT_SUB_FOOT,
            block_way_time: 0,
            start_time: 0,
            last_seen: 0,
            seen_time: 0,
            next_call_time: 0,
            unusable_time: 0,
            flags: 0,
            seat_reset_time: 0,
            unknown_58: 0,
            car: None,
            suspect: None,
            suspect_car: SuspectCar::Unknown,
            on_foot: false,
        }
    }
}

impl AiPoliceAction {
    /// Deep copy assignment (`ai_police_action::operator=`, `GAME 0x53e270`).
    pub fn assign_from(&mut self, other: &Self) {
        self.last_pos = other.last_pos;
        self.last_dir = other.last_dir;
        self.members.clear();
        self.members.extend_from_slice(&other.members);
        self.last_pos_time = other.last_pos_time;
        self.state = other.state;
        self.id = other.id;
        self.substate = other.substate;
        self.block_way_time = other.block_way_time;
        self.start_time = other.start_time;
        self.last_seen = other.last_seen;
        self.seen_time = other.seen_time;
        self.next_call_time = other.next_call_time;
        self.unusable_time = other.unusable_time;
        self.flags = other.flags;
        self.seat_reset_time = other.seat_reset_time;
        self.unknown_58 = other.unknown_58;
        self.car = other.car;
        self.suspect = other.suspect;
        self.suspect_car = other.suspect_car;
        self.on_foot = other.on_foot;
    }

    /// Ends the police action ("lads, we're finishing")
    /// (`ai_police_action::HosiKoncime`, `GAME 0x538c80`).
    pub fn hosi_koncime(
        &mut self,
        actor: Option<ActorId>,
        except_actor: bool,
        world: &mut PoliceWorld,
    ) {
        if let Some(car_id) = self.car {
            if let Some(c) = world.cars.get_mut(&car_id) {
                c.siren = false;
            }
            world.coll_frames_removed.push(car_id);
            world.change_tables_history.push(true);
            world.sled_removed.push(car_id);
            self.substate = self.state;
            self.state = POLICEACT_ENDED;
            for &member in &self.members {
                if !except_actor || actor != Some(member) {
                    world.emit_event(
                        member,
                        None,
                        ENTITY_EVENT_POLICE_NOCAR,
                        PoliceEventData::None,
                    );
                }
            }
            if let Some(suspect_id) = self.suspect {
                world
                    .filed_reports
                    .push((suspect_id, self.suspect_car, self.on_foot));
            }
        } else {
            for &member in &self.members {
                if !except_actor || actor != Some(member) {
                    world.emit_event(
                        member,
                        None,
                        ENTITY_EVENT_POLICE_NOCAR,
                        PoliceEventData::None,
                    );
                }
            }
            self.members.clear();
            world.finished_actions.push(self.id);
        }
    }

    /// Broadcasts `event` to every officer except `actor`
    /// (`ai_police_action::EventVsem`, `GAME 0x538da0`).
    pub fn event_vsem(
        &self,
        actor: Option<ActorId>,
        event: u32,
        data: PoliceEventData,
        world: &mut PoliceWorld,
    ) {
        for &member in &self.members {
            if Some(member) != actor {
                world.emit_event(member, actor, event, data);
            }
        }
    }

    /// Returns the 0-based slot of `actor` in `members`, or `POLICE_NOT_MEMBER` (666)
    /// (`ai_police_action::KolikatejSemSefe`, `GAME 0x53b240`).
    pub fn kolikatej_sem_sefe(&self, actor: ActorId) -> u32 {
        for (i, &member) in self.members.iter().enumerate() {
            if member == actor {
                return i as u32;
            }
        }
        POLICE_NOT_MEMBER
    }

    /// Synchronizes `last_seen` and `seen_time` from officer visibility, hearing, chase timer,
    /// and active base jobs (`ai_police_action::PanoveCekamVasNaWCSesynchronizujemSiCas`,
    /// `GAME 0x53b270`).
    pub fn panove_cekam_vas_na_wc_sesynchronizujem_si_cas(
        &mut self,
        time: u32,
        world: &PoliceWorld,
    ) {
        let suspect_id = match self.suspect {
            Some(s) => s,
            None => return,
        };
        let game_time = world.game_time;
        let suspect_matches = || -> bool {
            let s = match world.actors.get(&suspect_id) {
                Some(a) => a,
                None => return false,
            };
            if s.actor_type != ACTOR_PLAYER && s.actor_type != ACTOR_ENTITY {
                return false;
            }
            (s.car.is_none() && self.on_foot) || self.suspect_car.matches(s.car)
        };

        match self.state {
            POLICEACT_KILL_CAR | POLICEACT_FINE_CAR | POLICEACT_ARREST_CAR => {
                if self.substate == POLICEACT_SUB_CAR {
                    let b = suspect_matches();
                    let r = self
                        .car
                        .and_then(|cid| world.cars.get(&cid))
                        .map_or(1, |c| c.devaaateee_timer);
                    if b && r == 0 {
                        self.last_seen = game_time;
                        self.seen_time = self.seen_time.saturating_add(time);
                    }
                } else {
                    for &member_id in &self.members {
                        let b = suspect_matches();
                        let e = match world.actors.get(&member_id) {
                            Some(a) => a,
                            None => continue,
                        };
                        if b {
                            if e.visible_suspects.contains(&suspect_id) {
                                self.last_seen = game_time;
                                self.seen_time = self.seen_time.saturating_add(time);
                                continue;
                            }
                            if e.hearable_suspects.contains(&suspect_id) {
                                self.last_seen = game_time;
                                self.seen_time = self.seen_time.saturating_add(time);
                                continue;
                            }
                        }
                        if b {
                            if let Some(job) = e.base_job {
                                if job.job_type == AIACTION_FIRE {
                                    match job.state {
                                        POLICEACTION_STATE_GOTO_LAST
                                        | POLICEACTION_STATE_HEARD
                                        | POLICEACTION_STATE_TURN
                                        | POLICEACTION_STATE_LOOK
                                        | POLICEACTION_STATE_WAIT
                                        | POLICEACTION_STATE_SEARCH => {}
                                        _ => {
                                            if job.has_path
                                                && game_time.wrapping_sub(job.time) > 400
                                            {
                                                self.last_seen = game_time;
                                            }
                                        }
                                    }
                                }
                                if job.job_type == AIACTION_NORMALFIGHT {
                                    match job.state {
                                        NORMALFIGHT_STATE_LOST
                                        | NORMALFIGHT_STATE_HEARD
                                        | NORMALFIGHT_STATE_FINDWAY_HEARD
                                        | NORMALFIGHT_STATE_TURN
                                        | NORMALFIGHT_STATE_LOOK
                                        | NORMALFIGHT_STATE_GIVE_UP
                                        | NORMALFIGHT_STATE_WATCH => {}
                                        _ => {
                                            if job.has_path
                                                && game_time.wrapping_sub(job.time) > 400
                                            {
                                                self.last_seen = game_time;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            POLICEACT_KILL_FOOT | POLICEACT_FINE_FOOT | POLICEACT_ARREST_FOOT => {
                for &member_id in &self.members {
                    let b = suspect_matches();
                    let e = match world.actors.get(&member_id) {
                        Some(a) => a,
                        None => continue,
                    };
                    if b {
                        if e.visible_suspects.contains(&suspect_id) {
                            self.last_seen = game_time;
                            self.seen_time = self.seen_time.saturating_add(time);
                            continue;
                        }
                        if e.hearable_suspects.contains(&suspect_id) {
                            self.last_seen = game_time;
                            self.seen_time = self.seen_time.saturating_add(time);
                            continue;
                        }
                    }
                    if b {
                        if let Some(job) = e.base_job {
                            if job.job_type == AIACTION_POLICEACTION {
                                match job.state {
                                    POLICEACTION_STATE_GOTO_LAST
                                    | POLICEACTION_STATE_HEARD
                                    | POLICEACTION_STATE_TURN
                                    | POLICEACTION_STATE_LOOK
                                    | POLICEACTION_STATE_WAIT
                                    | POLICEACTION_STATE_SEARCH => {}
                                    _ => {
                                        if job.has_path && game_time.wrapping_sub(job.time) > 400 {
                                            self.last_seen = game_time;
                                        }
                                    }
                                }
                            }
                            if job.job_type == AIACTION_NORMALFIGHT {
                                match job.state {
                                    NORMALFIGHT_STATE_LOST
                                    | NORMALFIGHT_STATE_HEARD
                                    | NORMALFIGHT_STATE_FINDWAY_HEARD
                                    | NORMALFIGHT_STATE_TURN
                                    | NORMALFIGHT_STATE_LOOK
                                    | NORMALFIGHT_STATE_GIVE_UP
                                    | NORMALFIGHT_STATE_WATCH => {}
                                    _ => {
                                        if job.has_path && game_time.wrapping_sub(job.time) > 400 {
                                            self.last_seen = game_time;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            POLICEACT_ENDED => {
                for &member_id in &self.members {
                    let b = suspect_matches();
                    let e = match world.actors.get(&member_id) {
                        Some(a) => a,
                        None => continue,
                    };
                    if b {
                        if e.visible_suspects.contains(&suspect_id) {
                            self.last_seen = game_time;
                            self.seen_time = self.seen_time.saturating_add(time);
                            continue;
                        }
                        if e.hearable_suspects.contains(&suspect_id) {
                            self.last_seen = game_time;
                            self.seen_time = self.seen_time.saturating_add(time);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    /// Restarts an interrupted or ended action ("so, into it again")
    /// (`ai_police_action::TakZnovuDoToho`, `GAME 0x53b750`).
    pub fn tak_znovu_do_toho(&mut self, world: &mut PoliceWorld) {
        let mut done = false;
        match self.state {
            POLICEACT_KILL_CAR | POLICEACT_FINE_CAR | POLICEACT_ARREST_CAR => {
                let car_id = match self.car {
                    Some(c) => c,
                    None => return,
                };
                let car_speed = world.cars.get(&car_id).map_or(0.0, |c| c.speed);
                if self.substate == POLICEACT_SUB_CAR {
                    let members = self.members.clone();
                    for member_id in members {
                        if let Some(a) = world.actors.get_mut(&member_id) {
                            a.ai_state_flags &= !AISTATEF_DISMISSED;
                        }
                        let in_car = world.actors.get(&member_id).and_then(|a| a.car).is_some();
                        if in_car {
                            world.emit_event(
                                member_id,
                                None,
                                ENTITY_EVENT_POLICE_TO_CAR,
                                PoliceEventData::None,
                            );
                        } else if !done && car_speed.is_finite() && car_speed < 0.5 {
                            world.change_tables_history.push(true);
                            world.sled_removed.push(car_id);
                            if let Some(c) = world.cars.get_mut(&car_id) {
                                c.siren = false;
                                c.must_steal = true;
                            }
                            self.event_vsem(
                                None,
                                ENTITY_EVENT_POLICE_GET_OUT,
                                PoliceEventData::None,
                                world,
                            );
                            self.substate = POLICEACT_SUB_FOOT;
                            done = true;
                        }
                    }
                } else if car_speed.is_finite() && car_speed < 0.5 {
                    let members = self.members.clone();
                    for member_id in members {
                        let (ent_car, ai_sub) = match world.actors.get_mut(&member_id) {
                            Some(a) => {
                                a.ai_state_flags &= !AISTATEF_DISMISSED;
                                (a.car, a.ai_substate)
                            }
                            None => continue,
                        };
                        let in_actor_car = ent_car
                            .and_then(|cid| world.cars.get(&cid))
                            .is_some_and(|c| c.actor_type == ACTOR_CAR);
                        if in_actor_car {
                            world.emit_event(
                                member_id,
                                None,
                                ENTITY_EVENT_POLICE_GET_OUT,
                                PoliceEventData::None,
                            );
                        }
                        if ai_sub == ENTITY_SUB_POLICE_RIDE {
                            world.emit_event(
                                member_id,
                                None,
                                ENTITY_EVENT_POLICE_GET_OUT,
                                PoliceEventData::None,
                            );
                        }
                    }
                }
            }
            POLICEACT_KILL_FOOT | POLICEACT_FINE_FOOT | POLICEACT_ARREST_FOOT => {
                self.substate = POLICEACT_SUB_FOOT;
                let members = self.members.clone();
                for member_id in members {
                    let (ent_car, ai_sub) = match world.actors.get_mut(&member_id) {
                        Some(a) => {
                            a.ai_state_flags &= !AISTATEF_DISMISSED;
                            (a.car, a.ai_substate)
                        }
                        None => continue,
                    };
                    let car_opt = ent_car.and_then(|cid| {
                        world
                            .cars
                            .get(&cid)
                            .filter(|c| c.actor_type == ACTOR_CAR)
                            .map(|c| c.speed)
                    });
                    if let Some(spd) = car_opt {
                        if spd.is_finite() && spd < 0.5 {
                            world.emit_event(
                                member_id,
                                None,
                                ENTITY_EVENT_POLICE_GET_OUT,
                                PoliceEventData::None,
                            );
                        }
                    } else if ai_sub == ENTITY_SUB_POLICE_TO_CAR {
                        world.emit_event(
                            member_id,
                            None,
                            ENTITY_EVENT_POLICE_GET_OUT,
                            PoliceEventData::None,
                        );
                    }
                }
            }
            POLICEACT_ENDED => {
                self.state = self.substate;
                self.substate = POLICEACT_SUB_FOOT;
                for &member_id in &self.members {
                    if let Some(a) = world.actors.get_mut(&member_id) {
                        a.ai_state_flags &= !AISTATEF_DISMISSED;
                    }
                }
                self.event_vsem(
                    None,
                    ENTITY_EVENT_POLICE_GET_OUT,
                    PoliceEventData::None,
                    world,
                );
            }
            _ => {}
        }
    }

    /// Abandons the action's police car and downgrades car states to foot states
    /// ("get rid of the car, stinker") (`ai_police_action::ZbavSeAutaSmrdi`, `GAME 0x53b9a0`).
    pub fn zbav_se_auta_smrdi(&mut self, quiet: bool, world: &mut PoliceWorld) {
        self.car = None;
        self.flags |= POLICEACT_F_NO_CAR;
        match self.state {
            POLICEACT_KILL_CAR => {
                self.state = POLICEACT_KILL_FOOT;
                self.substate = POLICEACT_SUB_FOOT;
                self.event_vsem(
                    None,
                    ENTITY_EVENT_POLICE_GET_OUT,
                    PoliceEventData::None,
                    world,
                );
            }
            POLICEACT_FINE_CAR => {
                self.state = POLICEACT_FINE_FOOT;
                self.substate = POLICEACT_SUB_FOOT;
                self.event_vsem(
                    None,
                    ENTITY_EVENT_POLICE_GET_OUT,
                    PoliceEventData::None,
                    world,
                );
            }
            POLICEACT_ARREST_CAR => {
                self.state = POLICEACT_ARREST_FOOT;
                self.substate = POLICEACT_SUB_FOOT;
                self.event_vsem(
                    None,
                    ENTITY_EVENT_POLICE_GET_OUT,
                    PoliceEventData::None,
                    world,
                );
            }
            POLICEACT_ENDED if !quiet => {
                self.event_vsem(
                    None,
                    ENTITY_EVENT_POLICE_GET_OUT,
                    PoliceEventData::None,
                    world,
                );
            }
            _ => {}
        }
    }

    fn try_call_police_phone(
        &mut self,
        suspect_id: ActorId,
        require_police_action_substate: bool,
        allow_must_enter: bool,
        must_enter: bool,
        world: &mut PoliceWorld,
    ) {
        let game_time = world.game_time;
        self.next_call_time = game_time.saturating_add(3000);
        let human_pos = world.actor_pos(suspect_id);
        let members = self.members.clone();
        for member_id in members {
            let (ai_sub, member_pos) = match world.actors.get(&member_id) {
                Some(a) => (a.ai_substate, a.pos),
                None => continue,
            };
            if require_police_action_substate && ai_sub != ENTITY_SUB_POLICE_ACTION {
                continue;
            }
            let dist2 = member_pos.diff(human_pos).square();
            if dist2 > 20.0 * 20.0 || (allow_must_enter && must_enter) {
                for phone_idx in 0..world.telephones.len() {
                    let phone_pos = world.telephones[phone_idx].world_pos();
                    let diff = phone_pos.diff(member_pos);
                    if diff.square() < 40.0 * 40.0 {
                        self.next_call_time = self.next_call_time.saturating_add(10_000);
                        world.emit_event(
                            member_id,
                            None,
                            ENTITY_EVENT_POLICE_CALL,
                            PoliceEventData::PhoneIndex(phone_idx),
                        );
                        break;
                    }
                }
            }
        }
    }

    /// Advances the police action by `time` milliseconds
    /// (`ai_police_action::Tick`, `GAME 0x538df0`).
    pub fn tick(&mut self, time: u32, world: &mut PoliceWorld) {
        let suspect_id = match self.suspect {
            Some(s) => s,
            None => return,
        };
        let game_time = world.game_time;
        let suspect_alive = world.actors.get(&suspect_id).is_some_and(|a| a.alive);
        if !suspect_alive {
            self.hosi_koncime(None, false, world);
            return;
        }
        if (self.flags & POLICEACT_F_RESTART) != 0 {
            self.flags &= !POLICEACT_F_RESTART;
            self.tak_znovu_do_toho(world);
        }
        if game_time > self.seat_reset_time {
            self.flags = (self.flags & !(POLICEACT_F_ODD_SEAT_DOWN | POLICEACT_F_EVEN_SEAT_UP))
                | POLICEACT_F_CHECK_ODD_SEAT
                | POLICEACT_F_CHECK_EVEN_SEAT;
            self.seat_reset_time = game_time.saturating_add(3000);
        }
        self.flags &= !POLICEACT_F_KICKING;
        let mut i = self.members.len();
        while i > 0 {
            i -= 1;
            let member_id = self.members[i];
            let (kicking, alive, killer, member_car) = match world.actors.get(&member_id) {
                Some(a) => (a.has_kickdriver, a.alive, a.killer, a.car),
                None => (false, false, None, None),
            };
            if kicking {
                self.flags |= POLICEACT_F_KICKING;
            }
            if !alive {
                self.members.remove(i);
                if killer == Some(suspect_id) && member_car.is_none() {
                    world.kill_escalations.push(suspect_id);
                }
                if self.members.is_empty() {
                    if let Some(car_id) = self.car {
                        world.coll_frames_removed.push(car_id);
                        world.change_tables_history.push(true);
                        world.sled_removed.push(car_id);
                        if let Some(c) = world.cars.get_mut(&car_id) {
                            c.siren = false;
                        }
                    }
                    world.finished_actions.push(self.id);
                    return;
                }
            }
        }

        if let Some(car_id) = self.car {
            let mut outside = self.members.len() as i32;
            let mut owner_in = false;
            let owner0 = world.cars.get(&car_id).and_then(|c| c.owner0);
            for &member_id in self.members.iter().rev() {
                if let Some(m) = world.actors.get(&member_id) {
                    if m.ai_substate == ENTITY_SUB_POLICE_RIDE && m.car == Some(car_id) {
                        outside -= 1;
                        if Some(member_id) == owner0 {
                            owner_in = true;
                        }
                    }
                    if m.ai_substate == ENTITY_SUB_POLICE_IDLE {
                        outside -= 1;
                        if Some(member_id) == owner0 {
                            owner_in = true;
                        }
                    }
                }
            }
            if outside == 0 && owner_in {
                world.change_tables_history.push(true);
                world.sled_removed.push(car_id);
                world.coll_frames_removed.push(car_id);
                let reclaimed = world.cars.get(&car_id).is_some_and(|c| c.traffic_reclaims);
                if reclaimed {
                    return;
                }
                let speed = world.cars.get(&car_id).map_or(0.0, |c| c.speed);
                if speed.is_finite() && speed < 1.0 {
                    if let Some(c) = world.cars.get_mut(&car_id) {
                        c.police_car = false;
                    }
                    self.zbav_se_auta_smrdi(false, world);
                }
                return;
            }
            let (wheels_ok, order_ok, car_speed) = match world.cars.get(&car_id) {
                Some(c) => (
                    c.is_usable(CARUSABLE_WHEELS),
                    c.is_usable(CARUSABLE_ORDER),
                    c.speed,
                ),
                None => (false, false, 0.0),
            };
            if wheels_ok {
                self.unusable_time = 0;
            } else {
                self.unusable_time = self.unusable_time.saturating_add(time);
            }
            if !order_ok {
                self.unusable_time = 20_000;
            }
            if self.unusable_time > 10_000 {
                world.sled_removed.push(car_id);
                if let Some(c) = world.cars.get_mut(&car_id) {
                    c.siren = false;
                }
                if car_speed.is_finite() && car_speed < 0.5 {
                    self.event_vsem(
                        None,
                        ENTITY_EVENT_POLICE_GET_OUT,
                        PoliceEventData::None,
                        world,
                    );
                }
                let empty_car = self
                    .members
                    .iter()
                    .all(|&mid| world.actors.get(&mid).is_none_or(|a| a.car != Some(car_id)));
                if empty_car {
                    self.car = None;
                    match self.state {
                        POLICEACT_KILL_CAR => {
                            self.state = POLICEACT_KILL_FOOT;
                            self.substate = POLICEACT_SUB_FOOT;
                        }
                        POLICEACT_FINE_CAR => {
                            self.state = POLICEACT_FINE_FOOT;
                            self.substate = POLICEACT_SUB_FOOT;
                        }
                        POLICEACT_ARREST_CAR => {
                            self.state = POLICEACT_ARREST_FOOT;
                            self.substate = POLICEACT_SUB_FOOT;
                        }
                        POLICEACT_ENDED => {
                            self.hosi_koncime(None, false, world);
                            return;
                        }
                        _ => {}
                    }
                }
            }
        }

        if let Some(car_id) = self.car {
            if self.state != POLICEACT_ENDED {
                let vole = world.cars.get(&car_id).map_or(0, |c| c.vole_mode);
                let human_car = world.actors.get(&suspect_id).and_then(|a| a.car);
                if !self.suspect_car.matches(human_car) {
                    if self.substate == POLICEACT_SUB_CAR {
                        if self.last_pos_time > 0 {
                            if vole == 1 || vole == 3 {
                                world.change_tables_history.push(false);
                                world.sled_removed.push(car_id);
                                world.sled_hunts.push(CarHuntCall {
                                    car: car_id,
                                    target: None,
                                    flags: 0,
                                    hunt_time: 0,
                                    pos: self.last_pos,
                                    speed_factor: world.speed_factor,
                                });
                            }
                        } else {
                            world.change_tables_history.push(true);
                            world.sled_removed.push(car_id);
                            if let Some(c) = world.cars.get_mut(&car_id) {
                                c.siren = false;
                            }
                            self.hosi_koncime(None, false, world);
                            return;
                        }
                    }
                } else if vole != 0 {
                    if (2..=4).contains(&vole) {
                        let (hunt_flags, hunt_time) = match self.state {
                            POLICEACT_KILL_CAR => (SLEDF_BOKOVKA, 60),
                            POLICEACT_FINE_CAR => (SLEDF_ZPET_NI_KROK, 15),
                            POLICEACT_ARREST_CAR => (SLEDF_ROBERTEK, 30),
                            _ => (0, 15),
                        };
                        if let Some(c) = world.cars.get_mut(&car_id) {
                            c.siren = true;
                        }
                        world.change_tables_history.push(true);
                        world.sled_removed.push(car_id);
                        world.sled_hunts.push(CarHuntCall {
                            car: car_id,
                            target: Some(suspect_id),
                            flags: hunt_flags,
                            hunt_time,
                            pos: Vec3::ZERO,
                            speed_factor: world.speed_factor,
                        });
                    }
                } else if self.substate != POLICEACT_SUB_FOOT {
                    let (hunt_flags, hunt_time) = match self.state {
                        POLICEACT_KILL_CAR => (SLEDF_BOKOVKA, 40),
                        POLICEACT_FINE_CAR => (SLEDF_ZPET_NI_KROK, 15),
                        POLICEACT_ARREST_CAR => (SLEDF_ROBERTEK, 23),
                        _ => (0, 15),
                    };
                    if let Some(c) = world.cars.get_mut(&car_id) {
                        c.siren = true;
                    }
                    world.change_tables_history.push(true);
                    world.sled_removed.push(car_id);
                    world.sled_hunts.push(CarHuntCall {
                        car: car_id,
                        target: Some(suspect_id),
                        flags: hunt_flags,
                        hunt_time,
                        pos: Vec3::ZERO,
                        speed_factor: world.speed_factor,
                    });
                    world.coll_frames_removed.push(car_id);
                }
            }
        }

        self.panove_cekam_vas_na_wc_sesynchronizujem_si_cas(time, world);

        let suspect_car_now = world.actors.get(&suspect_id).and_then(|a| a.car);
        let mut must_enter = true;
        if self.suspect_car.matches(suspect_car_now) {
            must_enter = false;
        }
        if suspect_car_now.is_none() && self.on_foot {
            must_enter = false;
        }

        match self.state {
            POLICEACT_KILL_CAR => {
                if self.substate == POLICEACT_SUB_CAR {
                    if self.seen_time > 40_000 && !world.is_district_wanted(suspect_id) {
                        world.report_to_district(suspect_id);
                    }
                    if game_time.wrapping_sub(self.last_seen) > 30_000 {
                        if let Some(car_id) = self.car {
                            let dist2 = world
                                .car_pos(car_id)
                                .diff(world.actor_pos(suspect_id))
                                .square();
                            if dist2 > 150.0 * 150.0 {
                                self.hosi_koncime(None, false, world);
                                return;
                            }
                            if dist2 > 20.0 * 20.0 || must_enter {
                                if !world.is_district_wanted(suspect_id) {
                                    world.report_to_district(suspect_id);
                                }
                                self.hosi_koncime(None, false, world);
                                return;
                            }
                        }
                    }
                } else {
                    let dt = game_time.wrapping_sub(self.last_seen);
                    if !world.is_district_wanted(suspect_id)
                        && dt > 10_000
                        && self.next_call_time < game_time
                    {
                        self.try_call_police_phone(suspect_id, true, true, must_enter, world);
                    }
                    if dt > 40_000 {
                        let human_pos = world.actor_pos(suspect_id);
                        for &member_id in &self.members {
                            let dist2 = world.actor_pos(member_id).diff(human_pos).square();
                            if dist2 > 20.0 * 20.0 || must_enter {
                                world.emit_event(
                                    member_id,
                                    None,
                                    ENTITY_EVENT_POLICE_NOCAR,
                                    PoliceEventData::None,
                                );
                            }
                        }
                    }
                    if dt > 5_000 {
                        let human_pos = world.actor_pos(suspect_id);
                        for &member_id in &self.members {
                            let dist2 = world.actor_pos(member_id).diff(human_pos).square();
                            if dist2 > 200.0 * 200.0 {
                                world.emit_event(
                                    member_id,
                                    None,
                                    ENTITY_EVENT_POLICE_NOCAR,
                                    PoliceEventData::None,
                                );
                            }
                        }
                    }
                }
            }
            POLICEACT_FINE_CAR => {
                if self.substate == POLICEACT_SUB_CAR {
                    if self.seen_time > 15_000 {
                        if let Some(hc_id) = suspect_car_now {
                            if let Some(hc) = world.cars.get(&hc_id) {
                                match hc.actor_type {
                                    ACTOR_CAR if hc.speed.is_finite() && hc.speed > 5.0 => {
                                        world.arrest_escalations.push(suspect_id);
                                    }
                                    ACTOR_RAILWAY
                                        if hc.drive_speed.is_finite() && hc.drive_speed > 4.0 =>
                                    {
                                        world.arrest_escalations.push(suspect_id);
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                    if game_time.wrapping_sub(self.last_seen) > 30_000 {
                        if let Some(car_id) = self.car {
                            let dist2 = world
                                .car_pos(car_id)
                                .diff(world.actor_pos(suspect_id))
                                .square();
                            if dist2 > 150.0 * 150.0 {
                                self.hosi_koncime(None, false, world);
                                return;
                            }
                        }
                    }
                } else {
                    let dt = game_time.wrapping_sub(self.last_seen);
                    if dt > 15_000 {
                        let human_pos = world.actor_pos(suspect_id);
                        for &member_id in &self.members {
                            let dist2 = world.actor_pos(member_id).diff(human_pos).square();
                            if dist2 > 20.0 * 20.0 || must_enter {
                                world.emit_event(
                                    member_id,
                                    None,
                                    ENTITY_EVENT_POLICE_NOCAR,
                                    PoliceEventData::None,
                                );
                            }
                        }
                    }
                    if dt > 5_000 {
                        let human_pos = world.actor_pos(suspect_id);
                        for &member_id in &self.members {
                            let dist2 = world.actor_pos(member_id).diff(human_pos).square();
                            if dist2 > 200.0 * 200.0 {
                                world.emit_event(
                                    member_id,
                                    None,
                                    ENTITY_EVENT_POLICE_NOCAR,
                                    PoliceEventData::None,
                                );
                            }
                        }
                    }
                }
            }
            POLICEACT_ARREST_CAR => {
                if self.substate == POLICEACT_SUB_CAR {
                    if self.seen_time > 40_000 && !world.is_district_wanted(suspect_id) {
                        world.report_to_district(suspect_id);
                    }
                    if game_time.wrapping_sub(self.last_seen) > 30_000 {
                        if let Some(car_id) = self.car {
                            let dist2 = world
                                .car_pos(car_id)
                                .diff(world.actor_pos(suspect_id))
                                .square();
                            if dist2 > 150.0 * 150.0 {
                                self.hosi_koncime(None, false, world);
                                return;
                            }
                            if dist2 > 20.0 * 20.0 || must_enter {
                                if !world.is_district_wanted(suspect_id) {
                                    world.report_to_district(suspect_id);
                                }
                                self.hosi_koncime(None, false, world);
                                return;
                            }
                        }
                    }
                } else {
                    let elapsed = game_time.wrapping_sub(self.last_seen);
                    if !world.is_district_wanted(suspect_id)
                        && elapsed > 10_000
                        && self.next_call_time < game_time
                    {
                        self.try_call_police_phone(suspect_id, true, true, must_enter, world);
                    }
                    if elapsed > 5_000 {
                        let human_pos = world.actor_pos(suspect_id);
                        for &member_id in &self.members {
                            if world.actor_pos(member_id).diff(human_pos).square() > 200.0 * 200.0 {
                                world.emit_event(
                                    member_id,
                                    None,
                                    ENTITY_EVENT_POLICE_NOCAR,
                                    PoliceEventData::None,
                                );
                            }
                        }
                    }
                    if elapsed > 30_000 {
                        let human_pos = world.actor_pos(suspect_id);
                        for &member_id in &self.members {
                            if world.actor_pos(member_id).diff(human_pos).square() > 20.0 * 20.0
                                || must_enter
                            {
                                world.emit_event(
                                    member_id,
                                    None,
                                    ENTITY_EVENT_POLICE_NOCAR,
                                    PoliceEventData::None,
                                );
                            }
                        }
                    }
                }
            }
            POLICEACT_KILL_FOOT => {
                if game_time.wrapping_sub(self.start_time) > 30_000
                    && !world.is_district_wanted(suspect_id)
                {
                    world.report_to_district(suspect_id);
                }
                let elapsed = game_time.wrapping_sub(self.last_seen);
                if elapsed > 40_000 {
                    let human_pos = world.actor_pos(suspect_id);
                    for &member_id in &self.members {
                        if world.actor_pos(member_id).diff(human_pos).square() > 20.0 * 20.0
                            || must_enter
                        {
                            world.emit_event(
                                member_id,
                                None,
                                ENTITY_EVENT_POLICE_LEAVE,
                                PoliceEventData::None,
                            );
                        }
                    }
                }
                if elapsed > 5_000 {
                    let human_pos = world.actor_pos(suspect_id);
                    for &member_id in &self.members {
                        if world.actor_pos(member_id).diff(human_pos).square() > 200.0 * 200.0 {
                            world.emit_event(
                                member_id,
                                None,
                                ENTITY_EVENT_POLICE_LEAVE,
                                PoliceEventData::None,
                            );
                        }
                    }
                }
                if !world.is_district_wanted(suspect_id)
                    && elapsed > 10_000
                    && self.next_call_time < game_time
                {
                    self.try_call_police_phone(suspect_id, false, false, must_enter, world);
                }
            }
            POLICEACT_FINE_FOOT => {
                let elapsed = game_time.wrapping_sub(self.last_seen);
                if elapsed > 15_000 {
                    let human_pos = world.actor_pos(suspect_id);
                    for &member_id in &self.members {
                        if world.actor_pos(member_id).diff(human_pos).square() > 20.0 * 20.0
                            || must_enter
                        {
                            world.emit_event(
                                member_id,
                                None,
                                ENTITY_EVENT_POLICE_LEAVE,
                                PoliceEventData::None,
                            );
                        }
                    }
                }
                if elapsed > 5_000 {
                    let human_pos = world.actor_pos(suspect_id);
                    for &member_id in &self.members {
                        if world.actor_pos(member_id).diff(human_pos).square() > 200.0 * 200.0 {
                            world.emit_event(
                                member_id,
                                None,
                                ENTITY_EVENT_POLICE_LEAVE,
                                PoliceEventData::None,
                            );
                        }
                    }
                }
            }
            POLICEACT_ARREST_FOOT => {
                let elapsed = game_time.wrapping_sub(self.last_seen);
                if !world.is_district_wanted(suspect_id)
                    && elapsed > 10_000
                    && self.next_call_time < game_time
                {
                    self.try_call_police_phone(suspect_id, true, false, must_enter, world);
                }
                if elapsed > 30_000 {
                    let human_pos = world.actor_pos(suspect_id);
                    for &member_id in &self.members {
                        if world.actor_pos(member_id).diff(human_pos).square() > 20.0 * 20.0
                            || must_enter
                        {
                            world.emit_event(
                                member_id,
                                None,
                                ENTITY_EVENT_POLICE_LEAVE,
                                PoliceEventData::None,
                            );
                        }
                    }
                }
                if elapsed > 5_000 {
                    let human_pos = world.actor_pos(suspect_id);
                    for &member_id in &self.members {
                        if world.actor_pos(member_id).diff(human_pos).square() > 200.0 * 200.0 {
                            world.emit_event(
                                member_id,
                                None,
                                ENTITY_EVENT_POLICE_LEAVE,
                                PoliceEventData::None,
                            );
                        }
                    }
                }
            }
            POLICEACT_ENDED => {
                let cam_pos = world.camera_pos;
                for &member_id in &self.members {
                    if world.actor_pos(member_id).diff(cam_pos).square() > 200.0 * 200.0 {
                        world.emit_event(
                            member_id,
                            None,
                            ENTITY_EVENT_POLICE_LEAVE,
                            PoliceEventData::None,
                        );
                    }
                }
            }
            _ => {}
        }

        match self.state {
            POLICEACT_KILL_CAR | POLICEACT_FINE_CAR | POLICEACT_ARREST_CAR => {
                if self.state == POLICEACT_KILL_CAR && self.block_way_time < game_time {
                    world.roadblock_requests.push(suspect_id);
                }
                if let Some(car_id) = self.car {
                    match self.substate {
                        POLICEACT_SUB_FOOT => {
                            let car_pos = world.car_pos(car_id);
                            let human_pos = world.actor_pos(suspect_id);
                            let dist = human_pos.diff(car_pos).square();
                            let suspect_speed =
                                match suspect_car_now.and_then(|cid| world.cars.get(&cid)) {
                                    Some(hc) => match hc.actor_type {
                                        ACTOR_CAR => hc.speed,
                                        ACTOR_RAILWAY => hc.drive_speed,
                                        _ => hc.velocity.magnitude(),
                                    },
                                    None => 0.0,
                                };
                            let should_board = (suspect_car_now.is_some()
                                && suspect_speed.is_finite()
                                && suspect_speed > 1.4)
                                || dist > 80.0 * 80.0;
                            let mut aborted_for_ride = false;
                            if should_board {
                                let mut outside = 0usize;
                                let members = self.members.clone();
                                for member_id in members {
                                    let (m_type, m_sub, m_car, m_pos) =
                                        match world.actors.get(&member_id) {
                                            Some(a) => (a.actor_type, a.ai_substate, a.car, a.pos),
                                            None => continue,
                                        };
                                    if m_type == ACTOR_ENTITY {
                                        if m_sub == ENTITY_SUB_POLICE_RIDE {
                                            aborted_for_ride = true;
                                            break;
                                        }
                                        if m_car != Some(car_id) {
                                            outside += 1;
                                        }
                                        let human_dist = human_pos.diff(m_pos).square();
                                        let car_dist = car_pos.diff(m_pos).square();
                                        if human_dist > car_dist || human_dist > 50.0 * 50.0 {
                                            world.emit_event(
                                                member_id,
                                                None,
                                                ENTITY_EVENT_POLICE_TO_CAR,
                                                PoliceEventData::None,
                                            );
                                        }
                                    }
                                }
                                if !aborted_for_ride && outside == 0 {
                                    let (hunt_flags, hunt_time) = match self.state {
                                        POLICEACT_KILL_CAR => (SLEDF_BOKOVKA, 60),
                                        POLICEACT_FINE_CAR => (SLEDF_ZPET_NI_KROK, 15),
                                        POLICEACT_ARREST_CAR => (SLEDF_ROBERTEK, 30),
                                        _ => (0, 15),
                                    };
                                    if let Some(c) = world.cars.get_mut(&car_id) {
                                        c.siren = true;
                                    }
                                    world.change_tables_history.push(true);
                                    world.sled_removed.push(car_id);
                                    world.sled_hunts.push(CarHuntCall {
                                        car: car_id,
                                        target: Some(suspect_id),
                                        flags: hunt_flags,
                                        hunt_time,
                                        pos: Vec3::ZERO,
                                        speed_factor: world.speed_factor,
                                    });
                                    world.coll_frames_removed.push(car_id);
                                    self.substate = POLICEACT_SUB_CAR;
                                }
                            } else {
                                let members = self.members.clone();
                                for member_id in members {
                                    let (m_type, m_sub, m_car) = match world.actors.get(&member_id)
                                    {
                                        Some(a) => (a.actor_type, a.ai_substate, a.car),
                                        None => continue,
                                    };
                                    if m_type == ACTOR_ENTITY {
                                        if m_sub == ENTITY_SUB_POLICE_RIDE {
                                            break;
                                        }
                                        if let Some(mc_id) = m_car {
                                            if let Some(mc) = world.cars.get(&mc_id) {
                                                if mc.actor_type == ACTOR_CAR
                                                    && mc.speed.is_finite()
                                                    && mc.speed < 0.5
                                                {
                                                    world.emit_event(
                                                        member_id,
                                                        None,
                                                        ENTITY_EVENT_POLICE_GET_OUT,
                                                        PoliceEventData::None,
                                                    );
                                                }
                                            }
                                        } else if m_sub == ENTITY_SUB_POLICE_TO_CAR {
                                            let c_speed =
                                                world.cars.get(&car_id).map_or(0.0, |c| c.speed);
                                            if c_speed.is_finite() && c_speed < 0.5 {
                                                self.event_vsem(
                                                    None,
                                                    ENTITY_EVENT_POLICE_GET_OUT,
                                                    PoliceEventData::None,
                                                    world,
                                                );
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        POLICEACT_SUB_CAR => {
                            let (status, c_speed) = match world.cars.get(&car_id) {
                                Some(c) => (c.sled_status, c.speed),
                                None => (SLED_STATUS_RUNNING, 0.0),
                            };
                            match status {
                                SLED_STATUS_DONE if c_speed.is_finite() && c_speed < 0.5 => {
                                    world.coll_frames_added.push((car_id, 10.0));
                                    world.change_tables_history.push(true);
                                    world.sled_removed.push(car_id);
                                    if let Some(c) = world.cars.get_mut(&car_id) {
                                        c.siren = false;
                                        c.must_steal = true;
                                    }
                                    self.event_vsem(
                                        None,
                                        ENTITY_EVENT_POLICE_GET_OUT,
                                        PoliceEventData::None,
                                        world,
                                    );
                                    self.substate = POLICEACT_SUB_FOOT;
                                }
                                SLED_STATUS_FAILED => {
                                    world.change_tables_history.push(true);
                                    world.sled_removed.push(car_id);
                                    if let Some(c) = world.cars.get_mut(&car_id) {
                                        c.siren = false;
                                    }
                                    self.hosi_koncime(None, false, world);
                                    return;
                                }
                                SLED_STATUS_DRIVER_DEAD | SLED_STATUS_NO_ENERGY
                                    if c_speed.is_finite() && c_speed < 0.5 =>
                                {
                                    world.coll_frames_added.push((car_id, 10.0));
                                    world.change_tables_history.push(true);
                                    world.sled_removed.push(car_id);
                                    if let Some(c) = world.cars.get_mut(&car_id) {
                                        c.siren = false;
                                        c.must_steal = true;
                                    }
                                    self.event_vsem(
                                        None,
                                        ENTITY_EVENT_POLICE_GET_OUT,
                                        PoliceEventData::None,
                                        world,
                                    );
                                    self.substate = POLICEACT_SUB_FOOT;
                                    world.roadblock_requests.push(suspect_id);
                                }
                                _ => {}
                            }
                        }
                        _ => {}
                    }
                }
                if self.block_way_time < game_time {
                    for &member_id in &self.members {
                        if let Some(a) = world.actors.get_mut(&member_id) {
                            a.log_touches.push(suspect_id);
                        }
                    }
                }
            }
            POLICEACT_KILL_FOOT | POLICEACT_FINE_FOOT | POLICEACT_ARREST_FOOT
                if self.block_way_time < game_time =>
            {
                for &member_id in &self.members {
                    if let Some(a) = world.actors.get_mut(&member_id) {
                        a.log_touches.push(suspect_id);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Frame record tracked by `ai_animitem_manager` (`ai_anim_item`, `jp_ai_prislusnici.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AiAnimItem {
    pub unknown_0: i32,
    pub unknown_4: i32,
    pub unknown_8: i32,
    pub frame: Option<FrameId>,
}

/// Frame lifecycle state updated by `ai_animitem_manager::Clear`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnimFrameState {
    pub parent: Option<FrameId>,
    pub on: bool,
    pub released: bool,
}

impl Default for AnimFrameState {
    fn default() -> Self {
        Self {
            parent: None,
            on: true,
            released: false,
        }
    }
}

/// Police animation frame manager (`ai_animitem_manager`, `jp_ai_prislusnici.h`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AiAnimItemManager {
    pub items: Vec<AiAnimItem>,
}

impl AiAnimItemManager {
    /// Unlinks, disables, releases, and removes every animation item from back to front
    /// (`ai_animitem_manager::Clear`, `GAME 0x53d8c0`).
    pub fn clear(&mut self, frames: &mut BTreeMap<FrameId, AnimFrameState>) {
        let mut i = self.items.len();
        while i > 0 {
            i -= 1;
            if let Some(frame_id) = self.items[i].frame.take() {
                if let Some(st) = frames.get_mut(&frame_id) {
                    st.parent = None;
                    st.on = false;
                    st.released = true;
                }
            }
            self.items.remove(i);
        }
        self.items.clear();
    }
}

// ============================================================================
// 7. check_seg (2 functions: 0x53e4b0, 0x53e510)
// ============================================================================

/// AI navigation check segment (`check_seg`, `jp_ai_segments.h`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CheckSeg {
    pub pos: Vec3,
    pub indexes: Vec<u32>,
    pub flags: u32,
    pub radius: f32,
}

impl CheckSeg {
    /// Binary search over sorted `indexes[lo..=hi]` (`check_seg::existIndex`, `GAME 0x53e4b0`).
    pub fn exist_index(&self, value: u32, lo: u32, hi: u32) -> bool {
        if self.indexes.is_empty() || lo > hi {
            return false;
        }
        let len = self.indexes.len();
        let mut lo_idx = lo as usize;
        let mut hi_idx = hi as usize;
        if hi_idx >= len {
            return false;
        }
        for _ in 0..MAX_SEARCH_DEPTH {
            if lo_idx > hi_idx {
                return false;
            }
            if self.indexes[lo_idx] == value {
                return true;
            }
            if self.indexes[hi_idx] == value {
                return true;
            }
            if lo_idx == hi_idx {
                return false;
            }
            let mid = lo_idx + (hi_idx - lo_idx) / 2;
            let mid_val = self.indexes[mid];
            if value < mid_val {
                if mid == 0 {
                    return false;
                }
                hi_idx = mid - 1;
            } else if mid_val < value {
                if mid == hi_idx {
                    return false;
                }
                lo_idx = mid + 1;
            } else {
                return true;
            }
        }
        false
    }

    /// Returns the number of specials stored in the top 4 bits of `flags`
    /// (`check_seg::NumSpecials`, `GAME 0x53e510`).
    pub fn num_specials(&self) -> u32 {
        self.flags >> 28
    }
}

// ============================================================================
// 8. ai_manager (2 functions: 0x538760, 0x5385c0)
// ============================================================================

/// Sub-manager aggregate for the global `AIManager` (`ai_manager`, `jp_ai_main.h`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AiManagerState {
    pub unknown_0: i32,
    pub segments: Vec<CheckSeg>,
    pub wayfind_path_nodes: Vec<u32>,
    pub police_actions: Vec<AiPoliceAction>,
    pub police_anim_items: AiAnimItemManager,
    pub group_ids: Vec<u32>,
    pub follow_groups: Vec<AiFollowGroup>,
    pub fight: AiFightManager,
    pub sight_a: Vec<u32>,
    pub sight_b: Vec<u32>,
}

impl AiManagerState {
    /// Implicit constructor initializing every `ai_manager` sub-object
    /// (`ai_manager::ai_manager`, `GAME 0x538760`).
    pub fn new() -> Self {
        Self {
            unknown_0: 0,
            segments: Vec::new(),
            wayfind_path_nodes: Vec::new(),
            police_actions: Vec::new(),
            police_anim_items: AiAnimItemManager::default(),
            group_ids: Vec::new(),
            follow_groups: Vec::new(),
            fight: AiFightManager::default(),
            sight_a: Vec::new(),
            sight_b: Vec::new(),
        }
    }

    /// Implicit destructor tearing down sub-objects in reverse construction order
    /// (`ai_manager::~ai_manager`, `GAME 0x5385c0`).
    pub fn destroy_manager(&mut self) {
        self.sight_b.clear();
        self.sight_a.clear();
        self.fight.drop_manager();
        for g in &mut self.follow_groups {
            g.scalar_deleting_destroy(0);
        }
        self.follow_groups.clear();
        self.group_ids.clear();
        for a in &mut self.police_actions {
            a.members.clear();
        }
        self.police_actions.clear();
        self.police_anim_items.items.clear();
        self.wayfind_path_nodes.clear();
        for seg in &mut self.segments {
            seg.indexes.clear();
        }
        self.segments.clear();
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn space_coverage_tick_preffer_and_get_look() {
        let mut cov = AiSpaceCoverage::default();
        cov.compute_with_space(Vec3::new(10.0, 0.0, 20.0), 0b0000_0101, 2.0, 1000);
        assert_eq!(cov.dir, COVERAGE_DIR_UNSET);

        // Prefer east (+x, sector 2) and south (-z, sector 4).
        cov.preffer(Vec3::new(1.0, 0.0, 0.0), 0.5, false);
        cov.preffer(Vec3::new(1.0, 0.0, 0.0), 0.25, true);
        assert!((cov.preffer[2] - 0.75).abs() < 1e-6);

        cov.preffer(Vec3::new(0.0, 0.0, -1.0), 0.2, false);
        assert!((cov.preffer[4] - 0.2).abs() < 1e-6);

        // Before next_time: no update.
        cov.tick(Vec3::new(10.1, 0.0, 20.1), Vec3::new(0.0, 0.0, 1.0), 1000);
        assert_eq!(cov.dir, COVERAGE_DIR_UNSET);

        // Too far horizontally (dx^2 + dz^2 > 0.5): no update.
        cov.tick(Vec3::new(11.0, 0.0, 20.0), Vec3::new(0.0, 0.0, 1.0), 1500);
        assert_eq!(cov.dir, COVERAGE_DIR_UNSET);

        // Within range and after next_time, looking north (sector 0).
        cov.tick(Vec3::new(10.2, 0.0, 20.2), Vec3::new(0.0, 0.0, 1.0), 1500);
        assert_eq!(cov.dir, 0);
        assert_eq!(cov.next_time, 2500);
        // Sector 0 skipped (look == 0), sector 2 gets 0.75 + 0.1 = 0.85, sector 4 gets 0.2 + 0.1 = 0.30.
        assert!((cov.coverage[0] - 0.0).abs() < 1e-6);
        assert!((cov.coverage[2] - 0.85).abs() < 1e-6);
        assert!((cov.coverage[4] - 0.30).abs() < 1e-6);

        let mut best_dir = Vec3::ZERO;
        let best_idx = cov.get_look(&mut best_dir);
        assert_eq!(best_idx, 2);
        assert_eq!(best_dir, DIR8_TABLE_N[2]);

        // Looking at sector 1 penalizes neighbor sector 2 by 0.05 before adding preffer + 0.1.
        cov.tick(Vec3::new(10.0, 0.0, 20.0), Vec3::new(1.0, 0.0, 1.0), 3000);
        assert!((cov.coverage[2] - (0.85 - 0.05 + 0.85)).abs() < 1e-5);
    }

    #[test]
    fn space_coverage_rejects_non_finite_inputs() {
        let mut cov = AiSpaceCoverage::default();
        cov.compute_with_space(Vec3::ZERO, 0xff, 1.0, 0);
        cov.preffer(Vec3::new(f32::NAN, 0.0, 1.0), 1.0, false);
        cov.preffer(Vec3::new(0.0, 0.0, 1.0), f32::INFINITY, false);
        cov.tick(Vec3::new(f32::NAN, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0), 100);
        assert_eq!(cov.dir, COVERAGE_DIR_UNSET);
    }

    #[test]
    fn ai_ghost_lifecycle_add_human_and_invalidate() {
        let mut ghost = AiGhost::default();
        ghost.init();
        assert!(!ghost.changed);
        assert!(ghost.actors.is_empty());

        ghost.add(10, Vec3::new(1.0, 2.0, 3.0), 100, 5000, 4.0);
        assert!(ghost.changed);
        assert_eq!(ghost.actors.len(), 1);

        // Updating existing (actor, coll) refreshes time without duplicating or toggling changed.
        ghost.changed = false;
        ghost.add(10, Vec3::new(9.0, 9.0, 9.0), 100, 7500, 9.0);
        assert!(!ghost.changed);
        assert_eq!(ghost.actors.len(), 1);
        assert_eq!(ghost.actors[0].time, 7500);
        assert_eq!(ghost.actors[0].pos, Vec3::new(1.0, 2.0, 3.0));

        // AddHuman adds all collisions for the human.
        ghost.add_human(20, Vec3::new(5.0, 0.0, 5.0), &[201, 202, 203], 9000, 2.0);
        assert!(ghost.changed);
        assert_eq!(ghost.actors.len(), 4);

        // Invalidate removes all entries for actor 20 only.
        ghost.invalidate(20);
        assert_eq!(ghost.actors.len(), 1);
        assert_eq!(ghost.actors[0].actor, 10);

        // Reset clears list and sets changed = true.
        ghost.changed = false;
        ghost.reset();
        assert!(ghost.changed);
        assert!(ghost.actors.is_empty());
    }

    #[test]
    fn ai_modifier_tick_ramps_and_clamps() {
        let mut m = AiModifier {
            value: 1.0,
            rate: 0.002,
            time: 500,
        };
        m.tick(200);
        assert!((m.value - 1.4).abs() < 1e-6);
        assert_eq!(m.time, 300);

        m.tick(400);
        assert!((m.value - 2.0).abs() < 1e-6);
        assert_eq!(m.time, 0);

        // Further ticks do nothing once time == 0.
        m.tick(100);
        assert!((m.value - 2.0).abs() < 1e-6);
    }

    #[test]
    fn check_seg_exist_index_and_num_specials() {
        let seg = CheckSeg {
            pos: Vec3::ZERO,
            indexes: vec![3, 7, 12, 19, 25, 40, 100],
            flags: (5u32 << 28) | 0x2,
            radius: 4.0,
        };
        assert_eq!(seg.num_specials(), 5);
        let hi = (seg.indexes.len() - 1) as u32;
        for &v in &seg.indexes {
            assert!(seg.exist_index(v, 0, hi));
        }
        assert!(!seg.exist_index(0, 0, hi));
        assert!(!seg.exist_index(13, 0, hi));
        assert!(!seg.exist_index(101, 0, hi));
        // Out-of-bounds and inverted ranges safely return false.
        assert!(!seg.exist_index(7, 5, 2));
        assert!(!seg.exist_index(7, 0, 99));
        // Subrange search.
        assert!(seg.exist_index(19, 2, 4));
        assert!(!seg.exist_index(3, 2, 4));
    }

    #[test]
    fn follow_group_and_manager_copy_and_destroy() {
        let g1 = AiFollowGroup {
            followers: vec![1, 2, 3],
            pos: Vec3::new(1.0, 2.0, 3.0),
            pos_w: 1.0,
            flags: 0x11,
            state: 2,
            stop_end: 900,
            drive_time: 6000,
            leader: Some(99),
            car: Some(50),
        };
        let mut g2 = AiFollowGroup::default();
        g2.assign_from(&g1);
        assert_eq!(g2, g1);
        assert!(g2.scalar_deleting_destroy(1));
        assert!(g2.followers.is_empty());
        assert!(!g2.scalar_deleting_destroy(0));

        let mut mgr = AiManagerState::new();
        mgr.follow_groups.push(g1);
        mgr.segments.push(CheckSeg {
            pos: Vec3::ZERO,
            indexes: vec![1, 2],
            flags: 1 << 28,
            radius: 1.0,
        });
        mgr.destroy_manager();
        assert!(mgr.follow_groups.is_empty());
        assert!(mgr.segments.is_empty());
        assert!(mgr.fight.parties.is_empty());
    }

    fn make_fight_world() -> FightWorld {
        let mut w = FightWorld {
            game_time: 10_000,
            player: Some(1),
            ..FightWorld::default()
        };
        w.actors.insert(
            1,
            FightActorState {
                actor_type: ACTOR_PLAYER,
                faction: 1,
                pos: Vec3::new(200.0, 0.0, 0.0),
                ..FightActorState::default()
            },
        );
        w.actors.insert(
            10,
            FightActorState {
                actor_type: ACTOR_ENTITY,
                faction: 3,
                group_id: 7,
                pos: Vec3::new(0.0, 0.0, 0.0),
                ..FightActorState::default()
            },
        );
        w.actors.insert(
            11,
            FightActorState {
                actor_type: ACTOR_ENTITY,
                faction: 3,
                group_id: 7,
                pos: Vec3::new(2.0, 0.0, 0.0),
                ..FightActorState::default()
            },
        );
        w.actors.insert(
            12,
            FightActorState {
                actor_type: ACTOR_ENTITY,
                faction: 3,
                group_id: 0,
                pos: Vec3::new(4.0, 0.0, 0.0),
                ..FightActorState::default()
            },
        );
        w.cars.insert(
            50,
            FightCarState {
                actor_type: ACTOR_CAR,
                pos: Vec3::new(3.0, 0.0, 0.0),
                speed: 0.0,
                seats: vec![None, None],
                seat_placements: vec![
                    Some(SeatPlacement {
                        pos: Vec3::new(3.0, 0.0, 1.0),
                        dir: Vec3::new(0.0, 0.0, 1.0),
                    }),
                    Some(SeatPlacement {
                        pos: Vec3::new(3.0, 0.0, -1.0),
                        dir: Vec3::new(0.0, 0.0, -1.0),
                    }),
                ],
                seat_blocked: vec![false, false],
                ..FightCarState::default()
            },
        );
        w.groups.insert(
            7,
            FightGroupInfo {
                cars: vec![(50, 0.85)],
                closest_usable: Some((50, None)),
            },
        );
        w
    }

    #[test]
    fn fight_party_join_commander_take_car_and_disband() {
        let mut w = make_fight_world();
        let mut fm = AiFightManager::default();
        fm.join_party(12, 1, &w);
        fm.join_party(10, 1, &w);
        fm.join_party(11, 1, &w);
        assert_eq!(fm.parties.len(), 1);
        assert_eq!(fm.parties[0].members.len(), 3);
        // Member 10 has car-group 7, so 10 becomes commander even though 12 joined first.
        assert_eq!(fm.parties[0].commander, Some(10));
        assert_eq!(fm.parties[0].members[0].same_group, 0);
        assert_eq!(fm.parties[0].members[1].same_group, 1);
        assert_eq!(fm.parties[0].members[2].same_group, 1);

        let (party_ref, idx) = fm.get_party(10, Some(1)).expect("member 10 in party");
        assert_eq!(idx, 1);
        assert_eq!(party_ref.get_type(), FIGHTPARTY_ON_FOOT);

        fm.adjust_form_time(1);
        assert_eq!(fm.parties[0].check_time, 10_000 + 500 + 2000 + 10_000);

        // ComputePosition and mustCarHunt (player is 200m away > 100m).
        fm.parties[0].compute_position(&w);
        assert!((fm.parties[0].pos.x - 2.0).abs() < 1e-5);
        assert!((fm.parties[0].max_dist_sq - 4.0).abs() < 1e-5);
        assert!(fm.parties[0].must_car_hunt(&w));

        // TakeCar takes members 10 (commander, slot 0) and 11 (same group), leaving 12.
        let car_party = fm.parties[0]
            .take_car(50, &mut w)
            .expect("car party created");
        assert_eq!(car_party.members.len(), 2);
        assert_eq!(car_party.members[0].entity, 10);
        assert_eq!(car_party.members[1].entity, 11);
        assert_eq!(
            w.cars.get(&50).unwrap().death_fade_time,
            CAR_DEATH_FADE_PARTY
        );
        assert_eq!(fm.parties[0].members.len(), 1);
        assert_eq!(fm.parties[0].commander, Some(12));

        // Copy & scalar deleting destructor on AiFightFollowship.
        let mut copy_p = AiFightFollowship::default();
        copy_p.assign_from(&car_party);
        assert_eq!(copy_p, car_party);
        assert!(copy_p.scalar_deleting_destroy(1));
        assert!(copy_p.members.is_empty());

        fm.parties.push(car_party);
        fm.disband_car_party(1, true, &mut w);
        assert_eq!(w.cars.get(&50).unwrap().death_fade_time, 0);
        assert_eq!(fm.parties.len(), 1);
        assert_eq!(fm.parties[0].members.len(), 3);
        assert_eq!(w.actors.get(&10).unwrap().actions_cleared, 1);

        // LeaveParty and Invalidate.
        fm.leave_party(11, Some(1), &mut w);
        assert_eq!(fm.parties[0].members.len(), 2);
        fm.invalidate(1, &mut w);
        assert!(fm.parties.is_empty());
    }

    #[test]
    fn fight_manager_tick_forms_car_party_and_hunts() {
        let mut w = make_fight_world();
        // Put target (player 1) in a fast-moving car 40m away.
        w.cars.insert(
            60,
            FightCarState {
                actor_type: ACTOR_CAR,
                pos: Vec3::new(40.0, 0.0, 0.0),
                speed: 10.0,
                ..FightCarState::default()
            },
        );
        w.actors.get_mut(&1).unwrap().car = Some(60);

        let mut fm = AiFightManager::default();
        fm.join_party(10, 1, &w);
        fm.join_party(11, 1, &w);

        // Advance time past check_time so the foot party takes car 50.
        // Tick 1 appends the new car party while emptying the original foot party.
        w.game_time = 20_000;
        fm.tick(&mut w);
        assert_eq!(fm.parties.len(), 2);
        assert!(fm.parties[0].members.is_empty());
        assert_eq!(fm.parties[1].get_type(), FIGHTPARTY_IN_CAR);
        assert_eq!(fm.parties[1].place_mode, 1);

        // Tick 2 updates the car party (FIGHTSTATE_NEW -> CARSTOP / GOTO_CAR) and prunes empty party 0.
        fm.tick(&mut w);
        assert_eq!(fm.parties.len(), 1);
        assert_eq!(fm.parties[0].members[0].state, FIGHTSTATE_CARSTOP);
        assert_eq!(fm.parties[0].members[1].state, FIGHTSTATE_GOTO_CAR);

        // Seat both members in car 50 and advance past check_time to trigger AddCarHunt.
        w.actors.get_mut(&10).unwrap().car = Some(50);
        w.actors.get_mut(&11).unwrap().car = Some(50);
        w.cars.get_mut(&50).unwrap().seats = vec![Some(10), Some(11)];
        w.game_time = 25_000;
        fm.tick(&mut w);
        assert_eq!(w.sled_hunts.len(), 1);
        assert_eq!(w.sled_hunts[0].car, 50);
        assert_eq!(w.sled_hunts[0].flags, SLEDF_ROBERTEK);
        assert!((w.sled_hunts[0].speed_factor - 0.85).abs() < 1e-6);
        assert_eq!(fm.parties[0].members[0].state, FIGHTSTATE_DRIVER);
        assert_eq!(fm.parties[0].members[1].state, FIGHTSTATE_FIRE);

        // When sledovacka reports STATUS_FAILED, stand_time becomes FIGHT_HUNT_ENDED and members exit.
        w.cars.get_mut(&50).unwrap().sled_status = SLED_STATUS_FAILED;
        w.game_time = 28_000;
        fm.tick(&mut w);
        assert_eq!(fm.parties[0].stand_time, FIGHT_HUNT_ENDED);
        assert_eq!(
            w.cars.get(&50).unwrap().death_fade_time,
            CAR_DEATH_FADE_START
        );
        assert_eq!(fm.parties[0].members[0].state, FIGHTSTATE_GET_OUT);
        assert_eq!(fm.parties[0].members[1].state, FIGHTSTATE_GET_OUT);
    }

    #[test]
    fn fight_count_free_seats_and_must_car_hunt_variants() {
        let mut w = make_fight_world();
        let mut party = AiFightFollowship {
            members: vec![AiFightMember::new(10), AiFightMember::new(11)],
            commander: Some(10),
            target: Some(1),
            pos: Vec3::ZERO,
            max_dist_sq: 16.0,
            ..AiFightFollowship::default()
        };
        assert_eq!(party.count_free_seats(50, &mut w), 2);

        // Non-member occupying seat 1 blocks the car.
        w.cars.get_mut(&50).unwrap().seats[1] = Some(99);
        assert_eq!(party.count_free_seats(50, &mut w), 0);

        // Member occupying seat 1 is allowed, unless entry line is blocked.
        w.cars.get_mut(&50).unwrap().seats[1] = Some(11);
        assert_eq!(party.count_free_seats(50, &mut w), 2);
        w.cars.get_mut(&50).unwrap().seat_blocked[0] = true;
        assert_eq!(party.count_free_seats(50, &mut w), 0);

        // Target on railway > 10m away triggers must_car_hunt; <= 10m does not.
        w.cars.insert(
            70,
            FightCarState {
                actor_type: ACTOR_RAILWAY,
                pos: Vec3::new(12.0, 0.0, 0.0),
                ..FightCarState::default()
            },
        );
        w.actors.get_mut(&1).unwrap().car = Some(70);
        assert!(party.must_car_hunt(&w));
        w.cars.get_mut(&70).unwrap().pos = Vec3::new(5.0, 0.0, 0.0);
        assert!(!party.must_car_hunt(&w));

        // AddCarMember for an entity already in the party's car at the matching seat -> FIGHTSTATE_FIRE.
        party.car = Some(50);
        party.members.clear();
        w.actors.get_mut(&10).unwrap().car = Some(50);
        w.cars.get_mut(&50).unwrap().seats[0] = Some(10);
        party.add_car_member(10, &mut w);
        assert_eq!(party.members[0].state, FIGHTSTATE_FIRE);
    }

    #[test]
    fn police_action_dead_member_unusable_car_and_ended_restore() {
        let mut w = PoliceWorld {
            game_time: 20_000,
            camera_pos: Vec3::ZERO,
            ..PoliceWorld::default()
        };
        w.actors.insert(
            1,
            PoliceActorState {
                actor_type: ACTOR_PLAYER,
                alive: true,
                pos: Vec3::new(5.0, 0.0, 0.0),
                ..PoliceActorState::default()
            },
        );
        w.actors.insert(
            20,
            PoliceActorState {
                actor_type: ACTOR_ENTITY,
                alive: false,
                killer: Some(1),
                car: None,
                ..PoliceActorState::default()
            },
        );
        w.actors.insert(
            21,
            PoliceActorState {
                actor_type: ACTOR_ENTITY,
                alive: true,
                pos: Vec3::new(250.0, 0.0, 0.0),
                car: None,
                ai_state_flags: AISTATEF_DISMISSED,
                base_job: Some(OfficerBaseJob {
                    job_type: AIACTION_POLICEACTION,
                    state: 1,
                    has_path: true,
                    time: 19_000,
                }),
                ..PoliceActorState::default()
            },
        );
        w.cars.insert(
            80,
            PoliceCarState {
                actor_type: ACTOR_CAR,
                usable_flags: CARUSABLE_WHEELS, // missing CARUSABLE_ORDER -> unusable_time = 20000
                speed: 0.0,
                ..PoliceCarState::default()
            },
        );

        let mut act = AiPoliceAction {
            id: 99,
            state: POLICEACT_KILL_CAR,
            substate: POLICEACT_SUB_FOOT,
            members: vec![20, 21],
            car: Some(80),
            suspect: Some(1),
            suspect_car: SuspectCar::None,
            on_foot: true,
            last_seen: 10_000,
            block_way_time: 15_000,
            ..AiPoliceAction::default()
        };

        // Tick: dead officer 20 killed by suspect -> kill escalation; unusable car -> drops to KILL_FOOT;
        // officer 21 has active POLICEACTION base job -> last_seen synced to game_time.
        act.tick(100, &mut w);
        assert_eq!(w.kill_escalations, vec![1]);
        assert_eq!(act.members, vec![21]);
        assert!(act.car.is_none());
        assert_eq!(act.state, POLICEACT_KILL_FOOT);
        assert_eq!(act.last_seen, 20_000);

        // Ended state with TakZnovuDoToho restores previous state from substate.
        act.state = POLICEACT_ENDED;
        act.substate = POLICEACT_ARREST_FOOT;
        act.tak_znovu_do_toho(&mut w);
        assert_eq!(act.state, POLICEACT_ARREST_FOOT);
        assert_eq!(act.substate, POLICEACT_SUB_FOOT);
        assert_eq!(
            w.actors.get(&21).unwrap().ai_state_flags & AISTATEF_DISMISSED,
            0
        );

        // POLICEACT_ENDED emits POLICE_LEAVE when officer > 200m from camera.
        w.events.clear();
        act.state = POLICEACT_ENDED;
        act.tick(100, &mut w);
        assert!(w
            .events
            .iter()
            .any(|e| e.recipient == 21 && e.event == ENTITY_EVENT_POLICE_LEAVE));
    }

    #[test]
    fn police_action_lifecycle_sync_restart_drop_car_and_tick() {
        let mut w = PoliceWorld {
            game_time: 10_000,
            speed_factor: 0.9,
            camera_pos: Vec3::ZERO,
            ..PoliceWorld::default()
        };
        w.actors.insert(
            1,
            PoliceActorState {
                actor_type: ACTOR_PLAYER,
                alive: true,
                pos: Vec3::new(0.0, 0.0, 0.0),
                car: Some(90),
                ..PoliceActorState::default()
            },
        );
        w.cars.insert(
            90,
            PoliceCarState {
                actor_type: ACTOR_CAR,
                pos: Vec3::new(0.0, 0.0, 0.0),
                speed: 8.0,
                ..PoliceCarState::default()
            },
        );
        w.actors.insert(
            20,
            PoliceActorState {
                actor_type: ACTOR_ENTITY,
                alive: true,
                pos: Vec3::new(1.0, 0.0, 0.0),
                car: Some(80),
                ai_substate: ENTITY_SUB_POLICE_ACTION,
                ai_state_flags: AISTATEF_DISMISSED,
                visible_suspects: vec![1],
                ..PoliceActorState::default()
            },
        );
        w.cars.insert(
            80,
            PoliceCarState {
                actor_type: ACTOR_CAR,
                pos: Vec3::new(1.0, 0.0, 0.0),
                speed: 0.0,
                owner0: Some(20),
                devaaateee_timer: 0,
                vole_mode: 0,
                ..PoliceCarState::default()
            },
        );

        let mut act = AiPoliceAction {
            id: 42,
            state: POLICEACT_FINE_CAR,
            substate: POLICEACT_SUB_CAR,
            members: vec![20],
            car: Some(80),
            suspect: Some(1),
            suspect_car: SuspectCar::Car(90),
            on_foot: false,
            start_time: 1000,
            last_seen: 9000,
            seen_time: 15_000,
            block_way_time: 90_000,
            ..AiPoliceAction::default()
        };

        assert_eq!(act.kolikatej_sem_sefe(20), 0);
        assert_eq!(act.kolikatej_sem_sefe(99), POLICE_NOT_MEMBER);

        // Copy assignment test.
        let mut copy_act = AiPoliceAction::default();
        copy_act.assign_from(&act);
        assert_eq!(copy_act, act);

        // Tick: vole == 0 starts car hunt, syncs seen_time -> 15_500 (> 15_000) with suspect speed 8 > 5 -> arrest escalation.
        act.tick(500, &mut w);
        assert_eq!(act.seen_time, 15_500);
        assert_eq!(act.last_seen, 10_000);
        assert_eq!(w.sled_hunts.len(), 1);
        assert_eq!(w.sled_hunts[0].flags, SLEDF_ZPET_NI_KROK);
        assert_eq!(w.arrest_escalations, vec![1]);

        // TakZnovuDoToho clears AISTATEF_DISMISSED and emits POLICE_TO_CAR for in-car officer.
        act.flags |= POLICEACT_F_RESTART;
        act.tick(100, &mut w);
        assert_eq!(
            w.actors.get(&20).unwrap().ai_state_flags & AISTATEF_DISMISSED,
            0
        );
        assert!(w
            .events
            .iter()
            .any(|e| e.event == ENTITY_EVENT_POLICE_TO_CAR));

        // ZbavSeAutaSmrdi drops car, transitions FINE_CAR -> FINE_FOOT, and emits POLICE_GET_OUT.
        act.zbav_se_auta_smrdi(false, &mut w);
        assert!(act.car.is_none());
        assert_eq!(act.state, POLICEACT_FINE_FOOT);
        assert_eq!(act.substate, POLICEACT_SUB_FOOT);
        assert_ne!(act.flags & POLICEACT_F_NO_CAR, 0);
        assert!(w
            .events
            .iter()
            .any(|e| e.event == ENTITY_EVENT_POLICE_GET_OUT));

        // HosiKoncime without car notifies members and finishes action.
        act.hosi_koncime(None, false, &mut w);
        assert!(act.members.is_empty());
        assert_eq!(w.finished_actions, vec![42]);
    }

    #[test]
    fn police_action_phone_call_and_animitem_clear() {
        let mut w = PoliceWorld {
            game_time: 50_000,
            ..PoliceWorld::default()
        };
        w.actors.insert(
            1,
            PoliceActorState {
                actor_type: ACTOR_PLAYER,
                alive: true,
                pos: Vec3::new(0.0, 0.0, 0.0),
                ..PoliceActorState::default()
            },
        );
        w.actors.insert(
            20,
            PoliceActorState {
                actor_type: ACTOR_ENTITY,
                alive: true,
                pos: Vec3::new(30.0, 0.0, 0.0),
                ai_substate: ENTITY_SUB_POLICE_ACTION,
                ..PoliceActorState::default()
            },
        );
        w.telephones.push(PoliceTelephone {
            frame_pos: None,
            cache_pos: Vec3::new(35.0, 0.0, 0.0),
        });

        let mut act = AiPoliceAction {
            id: 7,
            state: POLICEACT_ARREST_FOOT,
            substate: POLICEACT_SUB_FOOT,
            members: vec![20],
            suspect: Some(1),
            suspect_car: SuspectCar::None,
            on_foot: true,
            last_seen: 35_000, // elapsed = 15_000 > 10_000
            next_call_time: 0,
            block_way_time: 90_000,
            ..AiPoliceAction::default()
        };
        act.tick(100, &mut w);
        assert!(w.events.iter().any(|e| {
            e.recipient == 20
                && e.event == ENTITY_EVENT_POLICE_CALL
                && e.data == PoliceEventData::PhoneIndex(0)
        }));
        assert_eq!(act.next_call_time, 50_000 + 3_000 + 10_000);

        // ai_animitem_manager::Clear unlinks, turns off, and releases all frames.
        let mut frames = BTreeMap::new();
        frames.insert(
            100,
            AnimFrameState {
                parent: Some(1),
                on: true,
                released: false,
            },
        );
        frames.insert(
            101,
            AnimFrameState {
                parent: Some(2),
                on: true,
                released: false,
            },
        );
        let mut anim = AiAnimItemManager {
            items: vec![
                AiAnimItem {
                    unknown_0: 0,
                    unknown_4: 0,
                    unknown_8: 0,
                    frame: Some(100),
                },
                AiAnimItem {
                    unknown_0: 0,
                    unknown_4: 0,
                    unknown_8: 0,
                    frame: Some(101),
                },
            ],
        };
        anim.clear(&mut frames);
        assert!(anim.items.is_empty());
        for st in frames.values() {
            assert_eq!(st.parent, None);
            assert!(!st.on);
            assert!(st.released);
        }
    }

    #[test]
    fn regression_m19_r1_invalidate_car_party_target_and_take_car_commander() {
        // #19: invalidate(target) on a FIGHTPARTY_IN_CAR must clear target before disbanding
        // so disbanded members do not re-join a new party targeting the invalidated actor.
        let mut world = FightWorld::default();
        world.actors.insert(
            1,
            FightActorState {
                actor_type: ACTOR_PLAYER,
                alive: true,
                ..FightActorState::default()
            },
        );
        world.actors.insert(
            10,
            FightActorState {
                actor_type: ACTOR_ENTITY,
                alive: true,
                group_id: 2,
                ..FightActorState::default()
            },
        );
        world.cars.insert(
            100,
            FightCarState {
                actor_type: ACTOR_CAR,
                seats: vec![None],
                seat_placements: vec![Some(SeatPlacement {
                    pos: Vec3::ZERO,
                    dir: Vec3::new(0.0, 0.0, 1.0),
                })],
                seat_blocked: vec![false],
                ..FightCarState::default()
            },
        );

        let mut mgr = AiFightManager::default();
        let mut car_party = AiFightManager::new_car_party(100, 1, &mut world);
        car_party.add_car_member(10, &mut world);
        car_party.set_commander(&world);
        mgr.parties.push(car_party);

        mgr.invalidate(1, &mut world);
        assert!(
            mgr.parties.is_empty(),
            "disbanded members must not re-join a party targeting invalidated actor 1"
        );
        assert!(world.sled_removed.contains(&100));

        // #36: take_car must update commander unconditionally so commander is None when all
        // members move into the car party.
        let mut member = AiFightMember::new(10);
        member.state = FIGHTSTATE_FIGHT;
        member.same_group = 1;
        let mut foot = AiFightFollowship {
            members: vec![member],
            party_type: FIGHTPARTY_ON_FOOT,
            commander: Some(10),
            target: Some(1),
            ..AiFightFollowship::default()
        };
        let spawned = foot
            .take_car(100, &mut world)
            .expect("car party should be formed");
        assert_eq!(spawned.members.len(), 1);
        assert!(foot.members.is_empty());
        assert_eq!(
            foot.commander, None,
            "commander must be cleared when all members leave the foot party"
        );
    }
}
