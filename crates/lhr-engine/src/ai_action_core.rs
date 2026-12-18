//! Ported `ai_action_manager` core action orchestration (`Game.exe`) from `mafia-re`.
//!
//! Reference: `mafia-re` (`c894500`) `game/ai/jp_ai_entity.h` and `game/ai/jp_ai_entity.cpp`
//! (`Game.exe` SHA-256 `08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`):
//! - `0x124650` (VA `0x524650`) `ai_action_manager::Clear` -> [`AiActionManager::clear`]
//! - `0x124740` (VA `0x524740`) `ai_action_manager::GenUID` -> [`AiActionManager::gen_uid`]
//! - `0x1249f0` (VA `0x5249f0`) `ai_action_manager::InvalidatePath` -> [`AiActionManager::invalidate_path`]
//! - `0x124c00` (VA `0x524c00`) `ai_action_manager::Invalidate` -> [`AiActionManager::invalidate`]
//! - `0x124c80` (VA `0x524c80`) `ai_action_manager::NewMove` -> [`AiActionManager::new_move`]
//! - `0x124d30` (VA `0x524d30`) `ai_action_manager::NewFollow` -> [`AiActionManager::new_follow`]
//! - `0x124dc0` (VA `0x524dc0`) `ai_action_manager::NewTurnTo` -> [`AiActionManager::new_turn_to`]
//! - `0x124e20` (VA `0x524e20`) `ai_action_manager::NewFire` -> [`AiActionManager::new_fire`]
//! - `0x124ec0` (VA `0x524ec0`) `ai_action_manager::NewFollowLink` -> [`AiActionManager::new_follow_link`]
//! - `0x124f60` (VA `0x524f60`) `ai_action_manager::NewBlockedWay` -> [`AiActionManager::new_blocked_way`]
//! - `0x124fd0` (VA `0x524fd0`) `ai_action_manager::NewRunawayDist` -> [`AiActionManager::new_runaway_dist`]
//! - `0x125090` (VA `0x525090`) `ai_action_manager::NewSideLook` -> [`AiActionManager::new_side_look`]
//! - `0x125120` (VA `0x525120`) `ai_action_manager::NewBackLook` -> [`AiActionManager::new_back_look`]
//! - `0x1252c0` (VA `0x5252c0`) `ai_action_manager::NewUnLink` -> [`AiActionManager::new_un_link`]
//! - `0x125330` (VA `0x525330`) `ai_action_manager::NewRunCloserTo` -> [`AiActionManager::new_run_closer_to`]
//! - `0x125410` (VA `0x525410`) `ai_action_manager::NewFreeze` -> [`AiActionManager::new_freeze`]
//! - `0x125480` (VA `0x525480`) `ai_action_manager::NewMoveToCar` -> [`AiActionManager::new_move_to_car`]
//! - `0x125520` (VA `0x525520`) `ai_action_manager::NewStepAway` -> [`AiActionManager::new_step_away`]
//! - `0x125580` (VA `0x525580`) `ai_action_manager::NewStrafe` -> [`AiActionManager::new_strafe`]
//! - `0x125640` (VA `0x525640`) `ai_action_manager::NewJump` -> [`AiActionManager::new_jump`]
//! - `0x1256b0` (VA `0x5256b0`) `ai_action_manager::NewCornerLook` -> [`AiActionManager::new_corner_look`]
//! - `0x125730` (VA `0x525730`) `ai_action_manager::NewCornerCoverFire` -> [`AiActionManager::new_corner_cover_fire`]
//! - `0x1257b0` (VA `0x5257b0`) `ai_action_manager::NewCornerFire` -> [`AiActionManager::new_corner_fire`]
//! - `0x125830` (VA `0x525830`) `ai_action_manager::NewCornerTakePos` -> [`AiActionManager::new_corner_take_pos`]
//! - `0x1258b0` (VA `0x5258b0`) `ai_action_manager::NewCornerFight` -> [`AiActionManager::new_corner_fight`]
//! - `0x1259b0` (VA `0x5259b0`) `ai_action_manager::NewCrouchFight` -> [`AiActionManager::new_crouch_fight`]
//! - `0x125b60` (VA `0x525b60`) `ai_action_manager::NewNormalFight` -> [`AiActionManager::new_normal_fight`]
//! - `0x125cb0` (VA `0x525cb0`) `ai_action_manager::NewBarricadeFight` -> [`AiActionManager::new_barricade_fight`]
#![forbid(unsafe_code)]

// ---------------------------------------------------------------------------
// Action type identifiers (`AIACTION_*`, `jp_ai_entity.h:161-203`)
// ---------------------------------------------------------------------------

pub const AIACTION_MOVE: i32 = 0x00;
pub const AIACTION_FOLLOW: i32 = 0x01;
pub const AIACTION_UNKNOWN_2: i32 = 0x02;
pub const AIACTION_POSETO: i32 = 0x03;
pub const AIACTION_UNKNOWN_4: i32 = 0x04;
pub const AIACTION_TURNTO: i32 = 0x05;
pub const AIACTION_FIRE: i32 = 0x06;
pub const AIACTION_OPENDOOR: i32 = 0x07;
pub const AIACTION_FOLLOWLINK: i32 = 0x08;
pub const AIACTION_BLOCKEDWAY: i32 = 0x09;
pub const AIACTION_RUNAWAYDIST: i32 = 0x0a;
pub const AIACTION_SIDELOOK: i32 = 0x0b;
pub const AIACTION_BACKLOOK: i32 = 0x0c;
pub const AIACTION_UNLINK: i32 = 0x0d;
pub const AIACTION_UNKNOWN_E: i32 = 0x0e;
pub const AIACTION_UNKNOWN_F: i32 = 0x0f;
pub const AIACTION_RUNCLOSERTO: i32 = 0x10;
pub const AIACTION_LOOKAROUND: i32 = 0x11;
pub const AIACTION_FREEZE: i32 = 0x12;
pub const AIACTION_CLOSEDOOR: i32 = 0x13;
pub const AIACTION_MOVETOCAR: i32 = 0x14;
pub const AIACTION_STEPAWAY: i32 = 0x15;
pub const AIACTION_STRAFE: i32 = 0x16;
pub const AIACTION_JUMP: i32 = 0x17;
pub const AIACTION_CORNERTAKEPOS: i32 = 0x18;
pub const AIACTION_CORNERLOOK: i32 = 0x19;
pub const AIACTION_CORNERCOVERFIRE: i32 = 0x1a;
pub const AIACTION_CORNERFIRE: i32 = 0x1b;
pub const AIACTION_CORNERFIGHT: i32 = 0x1c;
pub const AIACTION_CROUCHFIGHT: i32 = 0x1d;
pub const AIACTION_NORMALFIGHT: i32 = 0x1e;
pub const AIACTION_BARRICADEFIGHT: i32 = 0x1f;
pub const AIACTION_FOLLOWINRAIL: i32 = 0x20;
pub const AIACTION_POLICEACTION: i32 = 0x21;
pub const AIACTION_SEARCH: i32 = 0x22;
pub const AIACTION_KICKDRIVER: i32 = 0x23;
pub const AIACTION_HOSTILECOVERAGE: i32 = 0x24;
pub const AIACTION_CARJUMP: i32 = 0x25;
pub const AIACTION_CARSTOP: i32 = 0x26;
pub const AIACTION_CARAIM: i32 = 0x27;
pub const AIACTION_POLICECALL: i32 = 0x28;
pub const AIACTION_STRAFEHIM: i32 = 0x29;
pub const AIACTION_STRAFEBEWARE: i32 = 0x2a;

// ---------------------------------------------------------------------------
// Native PC x86 parameter struct byte sizes (`jp_ai_entity.h:264-764`)
// ---------------------------------------------------------------------------

pub const PARAMS_SIZE_MOVE: u32 = 0x20;
pub const PARAMS_SIZE_FOLLOW: u32 = 0x14;
pub const PARAMS_SIZE_TURNTO: u32 = 0x04;
pub const PARAMS_SIZE_FIRE: u32 = 0x0c;
pub const PARAMS_SIZE_FOLLOWLINK: u32 = 0x18;
pub const PARAMS_SIZE_BLOCKEDWAY: u32 = 0x08;
pub const PARAMS_SIZE_RUNAWAYDIST: u32 = 0x20;
pub const PARAMS_SIZE_SIDELOOK: u32 = 0x18;
pub const PARAMS_SIZE_BACKLOOK: u32 = 0x20;
pub const PARAMS_SIZE_UNLINK: u32 = 0x04;
pub const PARAMS_SIZE_RUNCLOSERTO: u32 = 0x24;
pub const PARAMS_SIZE_LOOKAROUND: u32 = 0x10;
pub const PARAMS_SIZE_FREEZE: u32 = 0x04;
pub const PARAMS_SIZE_MOVETOCAR: u32 = 0x28;
pub const PARAMS_SIZE_STEPAWAY: u32 = 0x14;
pub const PARAMS_SIZE_STRAFE: u32 = 0x1c;
pub const PARAMS_SIZE_JUMP: u32 = 0x04;
pub const PARAMS_SIZE_CORNER: u32 = 0x10;
pub const PARAMS_SIZE_CORNERTAKEPOS: u32 = 0x40;
pub const PARAMS_SIZE_CORNERFIGHT: u32 = 0x48;
pub const PARAMS_SIZE_CROUCHFIGHT: u32 = 0x40;
pub const PARAMS_SIZE_NORMALFIGHT: u32 = 0x58;
pub const PARAMS_SIZE_BARRICADEFIGHT: u32 = 0x1c;
pub const PARAMS_SIZE_POLICEACTION: u32 = 0x60;
pub const PARAMS_SIZE_SEARCH: u32 = 0x34;
pub const PARAMS_SIZE_KICKDRIVER: u32 = 0x28;
pub const PARAMS_SIZE_HOSTILECOVERAGE: u32 = 0x84;
pub const PARAMS_SIZE_CAR: u32 = 0x20;
pub const PARAMS_SIZE_POLICECALL: u32 = 0x30;

// ---------------------------------------------------------------------------
// Action flags, kinds, results, mode & state constants (`jp_ai_entity.h`)
// ---------------------------------------------------------------------------

pub const AIACTIONF_STOP: i32 = 0x01;
pub const AIACTIONF_ABORT: i32 = 0x80;

pub const ACTIONKIND_JOB: u32 = 0;
pub const ACTIONKIND_IDLE: u32 = 1;
pub const ACTIONKIND_MODIFIER: u32 = 2;

pub const ACTIONRES_DONE: i32 = 1;
pub const ACTIONRES_IDLE: i32 = 2;
pub const ACTIONRES_BUSY: i32 = 3;

pub const MOVE_MODE_SHORTEST: u32 = 0;
pub const MOVE_MODE_CORNERNEAR: u32 = 1;
pub const MOVE_MODE_RUNAWAY: u32 = 2;
pub const MOVEF_RUN: u32 = 0x01;
pub const MOVEF_STOP_NEAR: u32 = 0x02;

pub const FOLLOWF_CROUCH: u32 = 0x01;
pub const FOLLOWF_LINK: u32 = 0x02;
pub const FOLLOWF_RETURN: u32 = 0x04;
pub const FOLLOWF_RUN: u32 = 0x08;
pub const FOLLOWF_SAME_CAR: u32 = 0x10;
pub const FOLLOWF_TO_PLAYER: u32 = FOLLOWF_LINK | FOLLOWF_RUN | FOLLOWF_SAME_CAR;
pub const FOLLOWF_TARGET: u32 = 0x4000_0000;
pub const FOLLOWF_NONEXT: u32 = 0x8000_0000;

pub const FIREF_DIST: u32 = 0x01;
pub const FIREF_NO_SEAT_SWITCH: u32 = 0x02;
pub const FIREF_UNKNOWN_4: u32 = 0x04;

pub const FOLLOWLINK_STARTED: u32 = 0x01;
pub const FOLLOWLINK_LOCKED: u32 = 0x02;
pub const FOLLOWLINK_CAR: u32 = 0x04;
pub const FOLLOWLINK_NEAR: u32 = 0x08;
pub const FOLLOWLINK_DONE: u32 = 0x10;
pub const FOLLOWLINK_RAIL: u32 = 0x20;

pub const RUNAWAY_MIN_DIST: f32 = 1.0;
pub const RUNAWAY_DEFAULT_DIST: f32 = 20.0;

pub const RUNCLOSERF_RUN: u32 = 0x01;
pub const RUNCLOSERF_END_NEAR: u32 = 0x02;

pub const MOVETOCARF_RUN: u32 = 0x01;
pub const MOVETOCARF_TIMED: u32 = 0x02;
pub const MOVETOCARF_GIVE_UP: u32 = 0x04;

pub const STRAFEF_DISTANCE: u32 = 0x01;
pub const STRAFEF_RUN: u32 = 0x02;
pub const STRAFEF_CROUCH: u32 = 0x04;
pub const STRAFEF_LEFT: u32 = 0x08;
pub const STRAFEF_RIGHT: u32 = 0x10;
pub const STRAFEF_FRONT: u32 = 0x20;
pub const STRAFEF_BACK: u32 = 0x40;
pub const STRAFEF_TESTCOL: u32 = 0x80;
pub const STRAFEF_STANDUP: u32 = 0x100;

pub const JUMPF_LEFT: u32 = 0x01;
pub const JUMPF_RIGHT: u32 = 0x02;
pub const JUMPF_FRONT: u32 = 0x04;
pub const JUMPF_TESTCOL: u32 = 0x08;
pub const JUMPF_STANDUP: u32 = 0x10;
pub const JUMPF_DONE: u32 = 0x80;

pub const CORNERF_WATCH: u32 = 0x01;

pub const CORNERFIGHT_STATE_FIRE: u32 = 0x0;
pub const CORNERFIGHT_STATE_COVERFIRE: u32 = 0x1;
pub const CORNERFIGHT_STATE_LOOK: u32 = 0x2;
pub const CORNERFIGHT_STATE_CHOOSE: u32 = 0x3;
pub const CORNERFIGHT_STATE_TAKEPOS: u32 = 0x4;
pub const CORNERFIGHT_STATE_GOTO_COVER: u32 = 0x5;
pub const CORNERFIGHT_STATE_SIDESTEP: u32 = 0x6;
pub const CORNERFIGHT_STATE_FACE: u32 = 0x7;
pub const CORNERFIGHT_STATE_CHECK: u32 = 0x8;
pub const CORNERFIGHT_STATE_ESCAPE: u32 = 0x9;
pub const CORNERFIGHT_STATE_JUMP: u32 = 0xa;
pub const CORNERFIGHT_STATE_STRAFE: u32 = 0xb;

pub const CORNERFIGHTF_CROUCH: u32 = 0x01;
pub const CORNERFIGHTF_STRAFE: u32 = 0x02;
pub const CORNERFIGHTF_JUMP: u32 = 0x04;
pub const CORNERFIGHTF_STANDUP: u32 = 0x08;

/// Initial `ai_cornerfight_params::last_job_state` set by `NewCornerFight` (`jp_ai_entity.cpp:12735`).
pub const CORNERFIGHT_INIT_LAST_JOB_STATE: u32 = 8;

pub const CROUCHFIGHT_MOVE_RIGHT: u32 = 0x0;
pub const CROUCHFIGHT_MOVE_LEFT: u32 = 0x1;
pub const CROUCHFIGHT_MOVE_FRONT: u32 = 0x2;
pub const CROUCHFIGHT_MOVE_BACK: u32 = 0x3;
pub const CROUCHFIGHT_MOVE_NONE: u32 = 0x4;

pub const CROUCHFIGHTF_STANDUP: u32 = 0x02;
pub const CROUCHFIGHTF_GUARD: u32 = 0x04;
pub const CROUCHFIGHTF_STAND: u32 = 0x08;
pub const CROUCHFIGHTF_NOHOSTILE: u32 = 0x10;

pub const FIGHTMODE_NORMAL: u32 = 0;
pub const FIGHTMODE_CROUCH: u32 = 1;
pub const FIGHTMODE_CORNER: u32 = 2;

pub const NORMALFIGHT_STATE_FINDWAY: i32 = 0x0;
pub const NORMALFIGHT_STATE_FIGHT: i32 = 0x1;
pub const NORMALFIGHT_STATE_LOST: i32 = 0x2;
pub const NORMALFIGHT_STATE_FINDWAY_LOST: i32 = 0x3;
pub const NORMALFIGHT_STATE_HEARD: i32 = 0x4;
pub const NORMALFIGHT_STATE_FINDWAY_HEARD: i32 = 0x5;
pub const NORMALFIGHT_STATE_TURN: i32 = 0x6;
pub const NORMALFIGHT_STATE_LOOK: i32 = 0x7;
pub const NORMALFIGHT_STATE_GIVE_UP: i32 = 0x8;
pub const NORMALFIGHT_STATE_FINDWAY_CLOSE: i32 = 0x9;
pub const NORMALFIGHT_STATE_WATCH: i32 = 0xa;
pub const NORMALFIGHT_STATE_WAIT_WEAPON: i32 = 0xb;

pub const BARRICADEFIGHT_STATE_WAIT: i32 = 0;
pub const BARRICADEFIGHT_STATE_FIGHT: i32 = 1;
/// Duration (ms) added to game time by `NewBarricadeFight` (`jp_ai_entity.cpp:12839`).
pub const BARRICADEFIGHT_TIMEOUT_MS: u32 = 60_000;

/// Speech flag `SAYF_ONCE` (`jp_ai_entity.h:1321`).
pub const SAYF_ONCE: u32 = 0x02;
/// Speech type emitted when an entity enters crouch/normal fight with an armed weapon.
pub const SAY_FIGHT_ARMED_TYPE: u32 = 0;
/// Speech type emitted when an entity enters crouch/normal fight seeing the enemy.
pub const SAY_FIGHT_ALERT_TYPE: u32 = 1;
pub const SAY_FIGHT_DELAY_MS: u32 = 5_000;
pub const SAY_FIGHT_DELAY_RANGE_MS: u32 = 2_000;
pub const SAY_FIGHT_PROBABILITY: u32 = 20;

/// Child frame name searched by `NewCrouchFight` and `NewNormalFight` (`jp_ai_entity.cpp:12768,12796`).
pub const AIM_CHILD_FRAME_NAME: &str = "Back2";

/// `ai_path::state` values (`jp_ai_main.h:117-121`).
pub const AIPATH_END: i32 = 0;
pub const AIPATH_NORMAL: i32 = 1;
pub const AIPATH_SPECIAL: i32 = 2;
pub const AIPATH_BLOCKED: i32 = 3;
pub const AIPATH_FAILED: i32 = 4;

/// Anti-OOM upper bound on actions stored in any single `AiActionManager` list.
pub const MAX_ACTIONS_PER_LIST: usize = 4_096;
/// Anti-OOM upper bound on special nodes attached to an [`AiPath`].
pub const MAX_PATH_SPECNODES: usize = 16_384;
/// Anti-OOM upper bound on evading actor records attached to an [`AiPath`].
pub const MAX_PATH_EVADING: usize = 16_384;
/// Anti-OOM upper bound on queued talkman speech commands.
pub const MAX_TALKMAN_QUEUE: usize = 1_024;

// ---------------------------------------------------------------------------
// Core value types
// ---------------------------------------------------------------------------

/// Borrowed actor handle (`C_actor *`, `C_human *`, `C_car *`, `C_railway *`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub struct ActorId(pub u32);

/// Borrowed frame handle (`I3D_frame *`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub struct FrameId(pub u32);

/// Borrowed character log handle (`ai_character_log *`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub struct CharacterLogId(pub u32);

/// Borrowed corner segment reference (`ai_seg_corner *`), carrying its native `flags` word.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub struct AiSegCornerRef {
    pub id: u32,
    pub flags: i32,
}

/// 3D vector mirroring `S_vector` (`ls3df/I3D/I3d_math.h`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AiVec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// `world_up(0.0f, 1.0f, 0.0f)` (`jp_ai_entity.cpp:45`).
pub const WORLD_UP: AiVec3 = AiVec3 {
    x: 0.0,
    y: 1.0,
    z: 0.0,
};

impl AiVec3 {
    pub const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    /// Replaces non-finite (`NaN`/`Inf`) components with `0.0`.
    pub fn sanitized(self) -> Self {
        Self {
            x: sanitize_f32(self.x, 0.0),
            y: sanitize_f32(self.y, 0.0),
            z: sanitize_f32(self.z, 0.0),
        }
    }

    /// Cross product matching `S_vector::Cross` (`I3d_math.h:296-299`).
    pub fn cross(self, v: Self) -> Self {
        Self {
            x: sanitize_f32(self.y * v.z - self.z * v.y, 0.0),
            y: sanitize_f32(self.z * v.x - self.x * v.z, 0.0),
            z: sanitize_f32(self.x * v.y - self.y * v.x, 0.0),
        }
    }

    pub fn negated(self) -> Self {
        Self {
            x: -self.x,
            y: -self.y,
            z: -self.z,
        }
    }

    pub fn added(self, rhs: Self) -> Self {
        Self {
            x: sanitize_f32(self.x + rhs.x, 0.0),
            y: sanitize_f32(self.y + rhs.y, 0.0),
            z: sanitize_f32(self.z + rhs.z, 0.0),
        }
    }

    pub fn scaled(self, factor: f32) -> Self {
        let f = sanitize_f32(factor, 0.0);
        Self {
            x: sanitize_f32(self.x * f, 0.0),
            y: sanitize_f32(self.y * f, 0.0),
            z: sanitize_f32(self.z * f, 0.0),
        }
    }
}

/// Replaces `NaN`/`Inf` with `fallback`.
fn sanitize_f32(v: f32, fallback: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        fallback
    }
}

/// Computes `v * v`, guarding against `NaN` and `Inf` overflow.
fn safe_square(v: f32) -> f32 {
    if !v.is_finite() {
        return 0.0;
    }
    let sq = v * v;
    if sq.is_finite() {
        sq
    } else {
        f32::MAX
    }
}

/// Corner peek/fire side (`C_human::E_corner_view`, `C_human.h:500-505`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u32)]
pub enum CornerView {
    #[default]
    Left = 0,
    Right = 1,
    Crouch = 2,
}

/// Error returned when bounded container operations hit capacity or host allocation limits.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AiActionError {
    CapacityLimitReached { max: usize },
    AllocationFailed,
}

/// Deterministic MSVC-compatible LCG implementing `rnd(int n)` (`C_actor.cpp:1743-1748`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AiRng {
    state: u32,
}

impl Default for AiRng {
    fn default() -> Self {
        Self::new(1)
    }
}

impl AiRng {
    pub const fn new(seed: u32) -> Self {
        Self { state: seed }
    }

    /// Advances the MSVC CRT LCG and returns a 15-bit integer in `0..=32767`.
    pub fn next_rand(&mut self) -> i32 {
        self.state = self.state.wrapping_mul(214_013).wrapping_add(2_531_011);
        ((self.state >> 16) & 0x7fff) as i32
    }

    /// Mirrors `rnd(int n)` (`GAME 0x408450`): returns `0` for `n < 1`, else `rand() % n`.
    pub fn rnd(&mut self, n: i32) -> i32 {
        if n < 1 {
            return 0;
        }
        self.next_rand() % n
    }
}

/// One queued `ai_talkman::Say` call (`jp_ai_entity.h:1361-1362`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AiSayCommand {
    pub speech_type: u32,
    pub delay: u32,
    pub delay_range: u32,
    pub first_delay: u32,
    pub first_delay_range: u32,
    pub probability: u32,
    pub flags: u32,
}

impl AiSayCommand {
    /// Builds the standard fight-entry `Say(type, 5000, 2000, 0, 0, 20, SAYF_ONCE)` command.
    pub const fn fight_entry(speech_type: u32) -> Self {
        Self {
            speech_type,
            delay: SAY_FIGHT_DELAY_MS,
            delay_range: SAY_FIGHT_DELAY_RANGE_MS,
            first_delay: 0,
            first_delay_range: 0,
            probability: SAY_FIGHT_PROBABILITY,
            flags: SAYF_ONCE,
        }
    }
}

/// Bounded log of `ai_talkman::Say` requests emitted during action creation.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AiTalkmanQueue {
    commands: Vec<AiSayCommand>,
}

impl AiTalkmanQueue {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn commands(&self) -> &[AiSayCommand] {
        &self.commands
    }

    pub fn clear(&mut self) {
        self.commands.clear();
    }

    pub fn push(&mut self, cmd: AiSayCommand) -> Result<(), AiActionError> {
        if self.commands.len() >= MAX_TALKMAN_QUEUE {
            return Err(AiActionError::CapacityLimitReached {
                max: MAX_TALKMAN_QUEUE,
            });
        }
        self.commands
            .try_reserve(1)
            .map_err(|_| AiActionError::AllocationFailed)?;
        self.commands.push(cmd);
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Path structures touched by `Clear` / `DestroyAction` / `InvalidatePath`
// ---------------------------------------------------------------------------

/// Special detour node along an `ai_path` (`ai_path_specnode`, `jp_ai_main.h:88-94`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AiPathSpecNode {
    pub pos: AiVec3,
    pub unknown_c: i32,
    pub actor: Option<ActorId>,
    pub coll_id: Option<u32>,
}

/// Actor currently evaded by an `ai_path` (`ai_actor_evading`, `jp_ai_main.h:96-102`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct AiActorEvading {
    pub time: u32,
    pub depth: u32,
    pub side: i32,
    pub actor: Option<ActorId>,
}

/// Navigation path owned by path-bearing AI actions (`ai_path`, `jp_ai_main.h:134-236`).
#[derive(Clone, Debug, PartialEq)]
pub struct AiPath {
    pub obstacle: Option<ActorId>,
    pub specnodes: Vec<AiPathSpecNode>,
    pub evading: Vec<AiActorEvading>,
    pub spec_index: i32,
    pub state: i32,
    pub destroyed: bool,
}

impl Default for AiPath {
    fn default() -> Self {
        Self {
            obstacle: None,
            specnodes: Vec::new(),
            evading: Vec::new(),
            spec_index: -1,
            state: AIPATH_NORMAL,
            destroyed: false,
        }
    }
}

impl AiPath {
    pub fn new() -> Self {
        Self::default()
    }

    /// Mirrors `ai_path::Destroy` cleanup when an action is destroyed.
    pub fn destroy(&mut self) {
        self.specnodes.clear();
        self.evading.clear();
        self.obstacle = None;
        self.spec_index = -1;
        self.state = AIPATH_END;
        self.destroyed = true;
    }

    pub fn push_specnode(&mut self, node: AiPathSpecNode) -> Result<(), AiActionError> {
        if self.specnodes.len() >= MAX_PATH_SPECNODES {
            return Err(AiActionError::CapacityLimitReached {
                max: MAX_PATH_SPECNODES,
            });
        }
        self.specnodes
            .try_reserve(1)
            .map_err(|_| AiActionError::AllocationFailed)?;
        self.specnodes.push(node);
        Ok(())
    }

    pub fn push_evading(&mut self, entry: AiActorEvading) -> Result<(), AiActionError> {
        if self.evading.len() >= MAX_PATH_EVADING {
            return Err(AiActionError::CapacityLimitReached {
                max: MAX_PATH_EVADING,
            });
        }
        self.evading
            .try_reserve(1)
            .map_err(|_| AiActionError::AllocationFailed)?;
        self.evading.push(entry);
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Action parameter records (`ai_*_params`, `jp_ai_entity.h:264-764`)
// ---------------------------------------------------------------------------

/// `ai_move_params` (`AIACTION_MOVE`, 0x20 bytes).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AiMoveParams {
    pub pos: AiVec3,
    pub mode: u32,
    pub way_mode: u32,
    pub flags: u32,
    pub dist: f32,
    pub path: Option<AiPath>,
}

/// `ai_follow_params` (`AIACTION_FOLLOW`, 0x14 bytes).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AiFollowParams {
    pub target: Option<ActorId>,
    pub dist: f32,
    pub flags: u32,
    pub way_mode: u32,
    pub path: Option<AiPath>,
}

/// `ai_turnto_params` (`AIACTION_TURNTO`, 0x04 bytes).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct AiTurnToParams {
    pub target: Option<ActorId>,
}

/// `ai_fire_params` (`AIACTION_FIRE`, 0x0c bytes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AiFireParams {
    pub dist: f32,
    pub flags: u32,
    pub target: Option<ActorId>,
}

/// `ai_followlink_params` (`AIACTION_FOLLOWLINK`, 0x18 bytes).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AiFollowLinkParams {
    pub human: Option<ActorId>,
    pub rail: Option<ActorId>,
    pub way_mode: u32,
    pub flags: u32,
    pub dist_sq: f32,
    pub path: Option<AiPath>,
}

/// `ai_blockedway_params` (`AIACTION_BLOCKEDWAY`, 0x08 bytes).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct AiBlockedWayParams {
    pub until: u32,
    pub unknown_4: i32,
}

/// `ai_runawaydist_params` (`AIACTION_RUNAWAYDIST`, 0x20 bytes).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AiRunawayDistParams {
    pub actor: Option<ActorId>,
    pub dist: f32,
    pub way_mode: u32,
    pub last_shock: u32,
    pub look_wait: u32,
    pub unknown_14: i32,
    pub timer: u32,
    pub path: Option<AiPath>,
}

/// `ai_sidelook_params` (`AIACTION_SIDELOOK`, 0x18 bytes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AiSideLookParams {
    pub pos: AiVec3,
    pub unknown_c: f32,
    pub duration: u32,
    pub state: u32,
}

/// `ai_backlook_params` (`AIACTION_BACKLOOK`, 0x20 bytes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AiBackLookParams {
    pub pos: AiVec3,
    pub dir: AiVec3,
    pub state: u32,
    pub duration: u32,
}

/// `ai_unlink_params` (`AIACTION_UNLINK`, 0x04 bytes).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct AiUnLinkParams {
    pub unknown_0: u32,
}

/// `ai_runcloserto_params` (`AIACTION_RUNCLOSERTO`, 0x24 bytes).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AiRunCloserToParams {
    pub pos: AiVec3,
    pub actor: Option<ActorId>,
    pub dist_sq: f32,
    pub end_dist_sq: f32,
    pub way_mode: u32,
    pub flags: u32,
    pub path: Option<AiPath>,
}

/// `ai_lookaround_params` (`AIACTION_LOOKAROUND`, 0x10 bytes; path-bearing for `InvalidatePath`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AiLookAroundParams {
    pub wait_max: i32,
    pub unknown_4: i32,
    pub unknown_8: i32,
    pub path: Option<AiPath>,
}

/// `ai_freeze_params` (`AIACTION_FREEZE`, 0x04 bytes).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct AiFreezeParams {
    pub stage: u32,
}

/// `ai_movetocar_params` (`AIACTION_MOVETOCAR`, 0x28 bytes).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AiMoveToCarParams {
    pub pos: AiVec3,
    pub dist_sq: f32,
    pub end_dist_sq: f32,
    pub seat: i32,
    pub way_mode: u32,
    pub flags: u32,
    pub car: Option<ActorId>,
    pub path: Option<AiPath>,
}

/// `ai_stepaway_params` (`AIACTION_STEPAWAY`, 0x14 bytes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AiStepAwayParams {
    pub pos: AiVec3,
    pub state: u32,
    pub actor: Option<ActorId>,
}

/// `ai_strafe_params` (`AIACTION_STRAFE`, 0x1c bytes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AiStrafeParams {
    pub pos: AiVec3,
    pub radius_sq: f32,
    pub flags: u32,
    pub time: u32,
    pub duration: u32,
}

/// `ai_jump_params` (`AIACTION_JUMP`, 0x04 bytes).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct AiJumpParams {
    pub flags: u32,
}

/// `ai_corner_hide_info` (`jp_ai_entity.h:481-489`, 0x24 bytes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AiCornerHideInfo {
    pub pos: AiVec3,
    pub dir: AiVec3,
    pub corner: Option<AiSegCornerRef>,
    pub side: u32,
    pub distance: f32,
}

impl AiCornerHideInfo {
    pub fn sanitized(self) -> Self {
        Self {
            pos: self.pos.sanitized(),
            dir: self.dir.sanitized(),
            corner: self.corner,
            side: self.side,
            distance: sanitize_f32(self.distance, 0.0),
        }
    }
}

/// `ai_cornertakepos_params` (`AIACTION_CORNERTAKEPOS`, 0x40 bytes).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AiCornerTakePosParams {
    pub info: AiCornerHideInfo,
    pub target_pos: AiVec3,
    pub time: u32,
    pub state: u32,
    pub path: Option<AiPath>,
    pub target: Option<ActorId>,
}

/// `ai_corner_params` (`AIACTION_CORNERLOOK`, `AIACTION_CORNERCOVERFIRE`, `AIACTION_CORNERFIRE`, 0x10 bytes).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct AiCornerParams {
    pub flags: u32,
    pub state: u32,
    pub view: CornerView,
    pub target: Option<ActorId>,
}

/// `ai_cornerfight_params` (`AIACTION_CORNERFIGHT`, 0x48 bytes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AiCornerFightParams {
    pub info: AiCornerHideInfo,
    pub state: u32,
    pub last_job_state: u32,
    pub flags: u32,
    pub job_time: u32,
    pub log_time: u32,
    pub state_time: u32,
    pub view: CornerView,
    pub target: Option<ActorId>,
    pub log: Option<CharacterLogId>,
}

/// `ai_crouchfight_params` (`AIACTION_CROUCHFIGHT`, 0x40 bytes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AiCrouchFightParams {
    pub pos: AiVec3,
    pub last_pos: AiVec3,
    pub range_sq: f32,
    pub hit_stat: f32,
    pub hit_stat_change: f32,
    pub hit_stat_time: u32,
    pub move_time: u32,
    pub last_pos_time: u32,
    pub flags: u32,
    pub last_move: u32,
    pub target: Option<ActorId>,
    pub aim_frame: Option<FrameId>,
}

/// `ai_normal_fight_params` (`AIACTION_NORMALFIGHT`, 0x58 bytes).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AiNormalFightParams {
    pub pos: AiVec3,
    pub last_pos: AiVec3,
    pub last_dir: AiVec3,
    pub path_range: f32,
    pub path_time: u32,
    pub last_pos_time: u32,
    pub sense_time: u32,
    pub turn_time: u32,
    pub state: i32,
    pub way_mode: i32,
    pub path_mode: i32,
    pub unknown_44: i32,
    pub unknown_48: i32,
    pub target: Option<ActorId>,
    pub path: Option<AiPath>,
    pub aim_frame: Option<FrameId>,
}

/// `ai_barricadefight_params` (`AIACTION_BARRICADEFIGHT`, 0x1c bytes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AiBarricadeFightParams {
    pub pos: AiVec3,
    pub unknown_c: f32,
    pub radius: f32,
    pub state: i32,
    pub target: Option<ActorId>,
}

/// Path-bearing placeholder for combat/police action types whose paths `InvalidatePath` clears.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AiPathOnlyParams {
    pub path: Option<AiPath>,
}

/// Actor-list holder for `AIACTION_HOSTILECOVERAGE` destroyed by `Clear`/`DestroyAction`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AiHostileCoverageActors {
    pub actors: Vec<ActorId>,
}

/// Typed union of `ai_action::params` covering every core action and every path-bearing action.
#[derive(Clone, Debug, PartialEq)]
pub enum AiActionParams {
    Move(AiMoveParams),
    Follow(AiFollowParams),
    TurnTo(AiTurnToParams),
    Fire(AiFireParams),
    FollowLink(AiFollowLinkParams),
    BlockedWay(AiBlockedWayParams),
    RunawayDist(AiRunawayDistParams),
    SideLook(AiSideLookParams),
    BackLook(AiBackLookParams),
    UnLink(AiUnLinkParams),
    RunCloserTo(AiRunCloserToParams),
    LookAround(AiLookAroundParams),
    Freeze(AiFreezeParams),
    MoveToCar(AiMoveToCarParams),
    StepAway(AiStepAwayParams),
    Strafe(AiStrafeParams),
    Jump(AiJumpParams),
    CornerLook(AiCornerParams),
    CornerCoverFire(AiCornerParams),
    CornerFire(AiCornerParams),
    CornerTakePos(AiCornerTakePosParams),
    CornerFight(AiCornerFightParams),
    CrouchFight(AiCrouchFightParams),
    NormalFight(AiNormalFightParams),
    BarricadeFight(AiBarricadeFightParams),
    PoliceAction(AiPathOnlyParams),
    Search(AiPathOnlyParams),
    KickDriver(AiPathOnlyParams),
    HostileCoverage(AiHostileCoverageActors),
    CarStop(AiPathOnlyParams),
    CarAim(AiPathOnlyParams),
    PoliceCall(AiPathOnlyParams),
}

/// One entity job/idle/modifier record (`ai_action`, `jp_ai_entity.h:784-798`, 0x24 bytes).
#[derive(Clone, Debug, PartialEq)]
pub struct AiAction {
    pub action_type: i32,
    pub uid: u32,
    pub job_uid: u32,
    pub parent_id: u32,
    pub time: u32,
    pub params_size: u32,
    pub flags: i32,
    pub result: i32,
    pub params: AiActionParams,
}

// ---------------------------------------------------------------------------
// Input specification structs (keep every `pub fn` signature concise & clean)
// ---------------------------------------------------------------------------

/// Arguments for [`AiActionManager::new_move`] (`ai_action_manager::NewMove`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MoveSpec {
    pub pos: AiVec3,
    pub mode: u32,
    pub way_mode: u32,
    pub flags: u32,
    pub dist: f32,
    pub path: Option<AiPath>,
    pub job_uid: u32,
}

/// Arguments for [`AiActionManager::new_follow`] (`ai_action_manager::NewFollow`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FollowSpec {
    pub target: Option<ActorId>,
    pub dist: f32,
    pub way_mode: u32,
    pub flags: u32,
    pub path: Option<AiPath>,
    pub job_uid: u32,
}

/// Arguments for [`AiActionManager::new_follow_link`] (`ai_action_manager::NewFollowLink`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FollowLinkSpec {
    pub human: Option<ActorId>,
    pub way_mode: u32,
    pub flags: u32,
    pub dist: f32,
    pub path: Option<AiPath>,
    pub job_uid: u32,
}

/// Arguments for [`AiActionManager::new_runaway_dist`] (`ai_action_manager::NewRunawayDist`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RunawayDistSpec {
    pub actor: Option<ActorId>,
    pub dist: f32,
    pub last_shock: u32,
    pub look_wait: u32,
    pub way_mode: u32,
    pub path: Option<AiPath>,
    pub job_uid: u32,
}

/// Arguments for [`AiActionManager::new_run_closer_to`] (`ai_action_manager::NewRunCloserTo`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RunCloserToSpec {
    pub actor: Option<ActorId>,
    pub actor_world_pos: AiVec3,
    pub dist: f32,
    pub end_dist: f32,
    pub flags: u32,
    pub way_mode: u32,
    pub path: Option<AiPath>,
    pub job_uid: u32,
}

/// Arguments for [`AiActionManager::new_move_to_car`] (`ai_action_manager::NewMoveToCar`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MoveToCarSpec {
    pub car: Option<ActorId>,
    /// Seat placement world position resolved via `C_car::GetPlacementFromTCK1(seat, pos, dir, false)`.
    pub seat_placement_pos: AiVec3,
    pub dist: f32,
    pub end_dist: f32,
    pub seat: u32,
    pub flags: u32,
    pub way_mode: u32,
    pub path: Option<AiPath>,
    pub job_uid: u32,
}

/// Arguments for [`AiActionManager::new_strafe`] (`ai_action_manager::NewStrafe`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StrafeSpec {
    pub actor_world_pos: AiVec3,
    pub duration: u32,
    pub flags: u32,
    pub radius: f32,
    pub job_uid: u32,
}

/// Shared arguments for [`AiActionManager::new_corner_look`],
/// [`AiActionManager::new_corner_cover_fire`], and [`AiActionManager::new_corner_fire`].
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CornerActionSpec {
    pub target: Option<ActorId>,
    pub flags: u32,
    pub state: u32,
    pub view: CornerView,
    pub job_uid: u32,
}

/// Snapshot of an enemy actor's frame hierarchy needed by fight action constructors.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FightEnemySnapshot {
    pub actor: Option<ActorId>,
    pub world_pos: AiVec3,
    pub root_frame: Option<FrameId>,
    /// Result of `enemy->GetFrame()->FindChildFrame("Back2", ENUMF_ALL)`.
    pub back2_frame: Option<FrameId>,
}

/// Snapshot of the owning entity's state needed by fight action constructors.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FightEntitySnapshot {
    pub world_pos: AiVec3,
    /// Result of `entity->GetFightModes()->GetHitStat(FIGHTMODE_CROUCH)`.
    pub crouch_hit_stat: f32,
    /// Result of `entity->GetSensors()->isVisible(enemy)`.
    pub enemy_visible: bool,
    /// Result of `entity->WeaponIsArmed()`.
    pub weapon_armed: bool,
}

/// Arguments for [`AiActionManager::new_crouch_fight`] (`ai_action_manager::NewCrouchFight`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CrouchFightSpec {
    pub enemy: FightEnemySnapshot,
    pub entity: FightEntitySnapshot,
    pub range: f32,
    pub flags: u32,
    pub job_uid: u32,
}

/// Arguments for [`AiActionManager::new_normal_fight`] (`ai_action_manager::NewNormalFight`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NormalFightSpec {
    pub enemy: FightEnemySnapshot,
    pub entity: FightEntitySnapshot,
    pub path_range: f32,
    pub way_mode: u32,
    pub job_uid: u32,
}

/// Arguments for [`AiActionManager::new_barricade_fight`] (`ai_action_manager::NewBarricadeFight`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BarricadeFightSpec {
    pub enemy: Option<ActorId>,
    pub entity_world_pos: AiVec3,
    pub value: f32,
    pub radius: f32,
    pub job_uid: u32,
}

// ---------------------------------------------------------------------------
// `AiActionManager` (`ai_action_manager`, `jp_ai_entity.h:803-895`)
// ---------------------------------------------------------------------------

/// Core action manager holding an entity's job, idle, and modifier queues plus UID counter.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AiActionManager {
    jobs: Vec<AiAction>,
    idles: Vec<AiAction>,
    modifiers: Vec<AiAction>,
    uid: u32,
}

impl AiActionManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn jobs(&self) -> &[AiAction] {
        &self.jobs
    }

    pub fn idles(&self) -> &[AiAction] {
        &self.idles
    }

    pub fn modifiers(&self) -> &[AiAction] {
        &self.modifiers
    }

    pub fn current_uid(&self) -> u32 {
        self.uid
    }

    pub fn push_job(&mut self, action: AiAction) -> Result<(), AiActionError> {
        push_bounded(&mut self.jobs, action)
    }

    pub fn push_idle(&mut self, action: AiAction) -> Result<(), AiActionError> {
        push_bounded(&mut self.idles, action)
    }

    pub fn push_modifier(&mut self, action: AiAction) -> Result<(), AiActionError> {
        push_bounded(&mut self.modifiers, action)
    }

    /// Destroys all jobs, idles, and modifiers in reverse order (last first) and optionally resets
    /// the UID counter (`ai_action_manager::Clear`, `Game.exe` RVA `0x124650`, VA `0x524650`,
    /// `jp_ai_entity.cpp:11916-11930`).
    pub fn clear(&mut self, reset_uid: bool) {
        while let Some(mut action) = self.jobs.pop() {
            destroy_action_inner(&mut action);
        }
        while let Some(mut action) = self.idles.pop() {
            destroy_action_inner(&mut action);
        }
        while let Some(mut action) = self.modifiers.pop() {
            destroy_action_inner(&mut action);
        }
        self.jobs.clear();
        self.idles.clear();
        self.modifiers.clear();
        if reset_uid {
            self.uid = 0;
        }
    }

    /// Increments and returns the next unique action identifier (`ai_action_manager::GenUID`,
    /// `Game.exe` RVA `0x124740`, VA `0x524740`, `jp_ai_entity.cpp:11934-11937`).
    pub fn gen_uid(&mut self) -> u32 {
        self.uid = self.uid.wrapping_add(1);
        self.uid
    }

    /// Removes references to `act` from an action's path obstacle, special detour nodes, and
    /// evading list (`ai_action_manager::InvalidatePath`, `Game.exe` RVA `0x1249f0`, VA `0x5249f0`,
    /// `jp_ai_entity.cpp:12164-12232`).
    pub fn invalidate_path(action: &mut AiAction, act: ActorId) {
        let path_slot = match (action.action_type, &mut action.params) {
            (AIACTION_MOVE, AiActionParams::Move(p)) => p.path.as_mut(),
            (AIACTION_FOLLOW, AiActionParams::Follow(p)) => p.path.as_mut(),
            (AIACTION_FOLLOWLINK, AiActionParams::FollowLink(p)) => p.path.as_mut(),
            (AIACTION_RUNAWAYDIST, AiActionParams::RunawayDist(p)) => p.path.as_mut(),
            (AIACTION_RUNCLOSERTO, AiActionParams::RunCloserTo(p)) => p.path.as_mut(),
            (AIACTION_LOOKAROUND, AiActionParams::LookAround(p)) => p.path.as_mut(),
            (AIACTION_MOVETOCAR, AiActionParams::MoveToCar(p)) => p.path.as_mut(),
            (AIACTION_CORNERTAKEPOS, AiActionParams::CornerTakePos(p)) => p.path.as_mut(),
            (AIACTION_NORMALFIGHT, AiActionParams::NormalFight(p)) => p.path.as_mut(),
            (AIACTION_POLICEACTION, AiActionParams::PoliceAction(p)) => p.path.as_mut(),
            (AIACTION_SEARCH, AiActionParams::Search(p)) => p.path.as_mut(),
            (AIACTION_KICKDRIVER, AiActionParams::KickDriver(p)) => p.path.as_mut(),
            (AIACTION_CARSTOP, AiActionParams::CarStop(p)) => p.path.as_mut(),
            (AIACTION_CARAIM, AiActionParams::CarAim(p)) => p.path.as_mut(),
            (AIACTION_POLICECALL, AiActionParams::PoliceCall(p)) => p.path.as_mut(),
            _ => return,
        };

        let Some(path) = path_slot else {
            return;
        };

        if path.obstacle == Some(act) {
            path.obstacle = None;
        }
        let mut hit_spec = false;
        for node in &path.specnodes {
            if node.actor == Some(act) {
                hit_spec = true;
                break;
            }
        }
        if hit_spec {
            path.spec_index = -1;
            path.specnodes.clear();
            path.state = AIPATH_BLOCKED;
        }
        path.evading.retain(|entry| entry.actor != Some(act));
    }

    /// Invalidates `act` across the paths of every job, idle, and modifier
    /// (`ai_action_manager::Invalidate`, `Game.exe` RVA `0x124c00`, VA `0x524c00`,
    /// `jp_ai_entity.cpp:12236-12245`).
    pub fn invalidate(&mut self, act: ActorId) {
        for action in &mut self.jobs {
            Self::invalidate_path(action, act);
        }
        for action in &mut self.idles {
            Self::invalidate_path(action, act);
        }
        for action in &mut self.modifiers {
            Self::invalidate_path(action, act);
        }
    }

    /// Allocates an `AIACTION_MOVE` action (`ai_action_manager::NewMove`, `Game.exe` RVA
    /// `0x124c80`, VA `0x524c80`, `jp_ai_entity.cpp:12249-12270`).
    pub fn new_move(&mut self, spec: MoveSpec, game_time: u32) -> AiAction {
        let uid = self.gen_uid();
        let time = if spec.path.is_some() { game_time } else { 0 };
        AiAction {
            action_type: AIACTION_MOVE,
            uid,
            job_uid: spec.job_uid,
            parent_id: spec.job_uid,
            time,
            params_size: PARAMS_SIZE_MOVE,
            flags: 0,
            result: 0,
            params: AiActionParams::Move(AiMoveParams {
                pos: spec.pos.sanitized(),
                mode: spec.mode,
                way_mode: spec.way_mode,
                flags: spec.flags,
                dist: sanitize_f32(spec.dist, 0.0),
                path: spec.path,
            }),
        }
    }

    /// Allocates an `AIACTION_FOLLOW` action (`ai_action_manager::NewFollow`, `Game.exe` RVA
    /// `0x124d30`, VA `0x524d30`, `jp_ai_entity.cpp:12274-12294`).
    pub fn new_follow(&mut self, spec: FollowSpec, game_time: u32) -> AiAction {
        let uid = self.gen_uid();
        let time = if spec.path.is_some() { game_time } else { 0 };
        AiAction {
            action_type: AIACTION_FOLLOW,
            uid,
            job_uid: spec.job_uid,
            parent_id: spec.job_uid,
            time,
            params_size: PARAMS_SIZE_FOLLOW,
            flags: 0,
            result: 0,
            params: AiActionParams::Follow(AiFollowParams {
                target: spec.target,
                dist: sanitize_f32(spec.dist, 0.0),
                flags: spec.flags,
                way_mode: spec.way_mode,
                path: spec.path,
            }),
        }
    }

    /// Allocates an `AIACTION_TURNTO` action (`ai_action_manager::NewTurnTo`, `Game.exe` RVA
    /// `0x124dc0`, VA `0x524dc0`, `jp_ai_entity.cpp:12298-12312`).
    pub fn new_turn_to(&mut self, target: Option<ActorId>, job_uid: u32) -> AiAction {
        let uid = self.gen_uid();
        AiAction {
            action_type: AIACTION_TURNTO,
            uid,
            job_uid,
            parent_id: job_uid,
            time: 0,
            params_size: PARAMS_SIZE_TURNTO,
            flags: 0,
            result: 0,
            params: AiActionParams::TurnTo(AiTurnToParams { target }),
        }
    }

    /// Allocates an `AIACTION_FIRE` action (`ai_action_manager::NewFire`, `Game.exe` RVA
    /// `0x124e20`, VA `0x524e20`, `jp_ai_entity.cpp:12316-12336`).
    pub fn new_fire(
        &mut self,
        target: Option<ActorId>,
        dist: f32,
        flags: u32,
        job_uid: u32,
    ) -> AiAction {
        let uid = self.gen_uid();
        let has_dist = dist.is_finite() && dist >= 0.0;
        let combined_flags = (if has_dist { FIREF_DIST } else { 0 }) | flags;
        AiAction {
            action_type: AIACTION_FIRE,
            uid,
            job_uid,
            parent_id: job_uid,
            time: 0,
            params_size: PARAMS_SIZE_FIRE,
            flags: 0,
            result: 0,
            params: AiActionParams::Fire(AiFireParams {
                dist: sanitize_f32(dist, -1.0),
                flags: combined_flags,
                target,
            }),
        }
    }

    /// Allocates an `AIACTION_FOLLOWLINK` action (`ai_action_manager::NewFollowLink`, `Game.exe`
    /// RVA `0x124ec0`, VA `0x524ec0`, `jp_ai_entity.cpp:12340-12361`).
    pub fn new_follow_link(&mut self, spec: FollowLinkSpec, game_time: u32) -> AiAction {
        let uid = self.gen_uid();
        let time = if spec.path.is_some() { game_time } else { 0 };
        AiAction {
            action_type: AIACTION_FOLLOWLINK,
            uid,
            job_uid: spec.job_uid,
            parent_id: spec.job_uid,
            time,
            params_size: PARAMS_SIZE_FOLLOWLINK,
            flags: 0,
            result: 0,
            params: AiActionParams::FollowLink(AiFollowLinkParams {
                human: spec.human,
                rail: None,
                way_mode: spec.way_mode,
                flags: spec.flags,
                dist_sq: safe_square(spec.dist),
                path: spec.path,
            }),
        }
    }

    /// Allocates an `AIACTION_BLOCKEDWAY` action (`ai_action_manager::NewBlockedWay`, `Game.exe`
    /// RVA `0x124f60`, VA `0x524f60`, `jp_ai_entity.cpp:12365-12381`).
    pub fn new_blocked_way(
        &mut self,
        until: u32,
        unknown_4: u32,
        job_uid: u32,
        game_time: u32,
    ) -> AiAction {
        let uid = self.gen_uid();
        AiAction {
            action_type: AIACTION_BLOCKEDWAY,
            uid,
            job_uid,
            parent_id: job_uid,
            time: game_time,
            params_size: PARAMS_SIZE_BLOCKEDWAY,
            flags: 0,
            result: 0,
            params: AiActionParams::BlockedWay(AiBlockedWayParams {
                until,
                unknown_4: unknown_4 as i32,
            }),
        }
    }

    /// Allocates an `AIACTION_RUNAWAYDIST` action (`ai_action_manager::NewRunawayDist`, `Game.exe`
    /// RVA `0x124fd0`, VA `0x524fd0`, `jp_ai_entity.cpp:12385-12408`).
    pub fn new_runaway_dist(&mut self, spec: RunawayDistSpec, game_time: u32) -> AiAction {
        let uid = self.gen_uid();
        let time = if spec.path.is_some() { game_time } else { 0 };
        let dist = if spec.dist.is_finite() && spec.dist > RUNAWAY_MIN_DIST {
            spec.dist
        } else {
            RUNAWAY_DEFAULT_DIST
        };
        AiAction {
            action_type: AIACTION_RUNAWAYDIST,
            uid,
            job_uid: spec.job_uid,
            parent_id: spec.job_uid,
            time,
            params_size: PARAMS_SIZE_RUNAWAYDIST,
            flags: 0,
            result: 0,
            params: AiActionParams::RunawayDist(AiRunawayDistParams {
                actor: spec.actor,
                dist,
                way_mode: spec.way_mode,
                last_shock: spec.last_shock,
                look_wait: spec.look_wait,
                unknown_14: 0,
                timer: 0,
                path: spec.path,
            }),
        }
    }

    /// Allocates an `AIACTION_SIDELOOK` action (`ai_action_manager::NewSideLook`, `Game.exe` RVA
    /// `0x125090`, VA `0x525090`, `jp_ai_entity.cpp:12412-12430`).
    pub fn new_side_look(
        &mut self,
        pos: AiVec3,
        unknown_c: f32,
        duration: u32,
        job_uid: u32,
        game_time: u32,
    ) -> AiAction {
        let uid = self.gen_uid();
        AiAction {
            action_type: AIACTION_SIDELOOK,
            uid,
            job_uid,
            parent_id: job_uid,
            time: game_time,
            params_size: PARAMS_SIZE_SIDELOOK,
            flags: 0,
            result: 0,
            params: AiActionParams::SideLook(AiSideLookParams {
                pos: pos.sanitized(),
                unknown_c: sanitize_f32(unknown_c, 0.0),
                duration,
                state: 0,
            }),
        }
    }

    /// Allocates an `AIACTION_BACKLOOK` action (`ai_action_manager::NewBackLook`, `Game.exe` RVA
    /// `0x125120`, VA `0x525120`, `jp_ai_entity.cpp:12434-12454`).
    pub fn new_back_look(
        &mut self,
        pos: AiVec3,
        duration: u32,
        backwards: bool,
        job_uid: u32,
        game_time: u32,
    ) -> AiAction {
        let uid = self.gen_uid();
        let clean_pos = pos.sanitized();
        let cross = clean_pos.cross(WORLD_UP);
        let side_dir = if backwards { cross } else { cross.negated() };
        let back_dir = clean_pos.negated();
        let mid_pos = back_dir.added(side_dir).scaled(0.5);
        AiAction {
            action_type: AIACTION_BACKLOOK,
            uid,
            job_uid,
            parent_id: job_uid,
            time: game_time,
            params_size: PARAMS_SIZE_BACKLOOK,
            flags: 0,
            result: 0,
            params: AiActionParams::BackLook(AiBackLookParams {
                pos: mid_pos,
                dir: back_dir,
                state: 0,
                duration,
            }),
        }
    }

    /// Allocates an `AIACTION_UNLINK` action (`ai_action_manager::NewUnLink`, `Game.exe` RVA
    /// `0x1252c0`, VA `0x5252c0`, `jp_ai_entity.cpp:12458-12473`).
    pub fn new_un_link(&mut self, unknown_0: u32, job_uid: u32, game_time: u32) -> AiAction {
        let uid = self.gen_uid();
        AiAction {
            action_type: AIACTION_UNLINK,
            uid,
            job_uid,
            parent_id: job_uid,
            time: game_time,
            params_size: PARAMS_SIZE_UNLINK,
            flags: 0,
            result: 0,
            params: AiActionParams::UnLink(AiUnLinkParams { unknown_0 }),
        }
    }

    /// Allocates an `AIACTION_RUNCLOSERTO` action (`ai_action_manager::NewRunCloserTo`, `Game.exe`
    /// RVA `0x125330`, VA `0x525330`, `jp_ai_entity.cpp:12477-12502`).
    pub fn new_run_closer_to(&mut self, spec: RunCloserToSpec, game_time: u32) -> AiAction {
        let uid = self.gen_uid();
        let time = if spec.path.is_some() { game_time } else { 0 };
        AiAction {
            action_type: AIACTION_RUNCLOSERTO,
            uid,
            job_uid: spec.job_uid,
            parent_id: spec.job_uid,
            time,
            params_size: PARAMS_SIZE_RUNCLOSERTO,
            flags: 0,
            result: 0,
            params: AiActionParams::RunCloserTo(AiRunCloserToParams {
                pos: spec.actor_world_pos.sanitized(),
                actor: spec.actor,
                dist_sq: safe_square(spec.dist),
                end_dist_sq: safe_square(spec.end_dist),
                way_mode: spec.way_mode,
                flags: spec.flags,
                path: spec.path,
            }),
        }
    }

    /// Allocates an `AIACTION_FREEZE` action (`ai_action_manager::NewFreeze`, `Game.exe` RVA
    /// `0x125410`, VA `0x525410`, `jp_ai_entity.cpp:12506-12521`).
    pub fn new_freeze(&mut self, time: u32, stage: u32, job_uid: u32, game_time: u32) -> AiAction {
        let uid = self.gen_uid();
        AiAction {
            action_type: AIACTION_FREEZE,
            uid,
            job_uid,
            parent_id: job_uid,
            time: game_time.saturating_add(time),
            params_size: PARAMS_SIZE_FREEZE,
            flags: 0,
            result: 0,
            params: AiActionParams::Freeze(AiFreezeParams { stage }),
        }
    }

    /// Allocates an `AIACTION_MOVETOCAR` action (`ai_action_manager::NewMoveToCar`, `Game.exe` RVA
    /// `0x125480`, VA `0x525480`, `jp_ai_entity.cpp:12525-12549`).
    pub fn new_move_to_car(&mut self, spec: MoveToCarSpec) -> AiAction {
        let uid = self.gen_uid();
        AiAction {
            action_type: AIACTION_MOVETOCAR,
            uid,
            job_uid: spec.job_uid,
            parent_id: spec.job_uid,
            time: 0,
            params_size: PARAMS_SIZE_MOVETOCAR,
            flags: 0,
            result: 0,
            params: AiActionParams::MoveToCar(AiMoveToCarParams {
                pos: spec.seat_placement_pos.sanitized(),
                dist_sq: safe_square(spec.dist),
                end_dist_sq: safe_square(spec.end_dist),
                seat: spec.seat as i32,
                way_mode: spec.way_mode,
                flags: spec.flags,
                car: spec.car,
                path: spec.path,
            }),
        }
    }

    /// Allocates an `AIACTION_STEPAWAY` action (`ai_action_manager::NewStepAway`, `Game.exe` RVA
    /// `0x125520`, VA `0x525520`, `jp_ai_entity.cpp:12553-12569`).
    pub fn new_step_away(&mut self, actor: Option<ActorId>, job_uid: u32) -> AiAction {
        let uid = self.gen_uid();
        AiAction {
            action_type: AIACTION_STEPAWAY,
            uid,
            job_uid,
            parent_id: job_uid,
            time: 0,
            params_size: PARAMS_SIZE_STEPAWAY,
            flags: 0,
            result: 0,
            params: AiActionParams::StepAway(AiStepAwayParams {
                pos: AiVec3::ZERO,
                state: 0,
                actor,
            }),
        }
    }

    /// Allocates an `AIACTION_STRAFE` action (`ai_action_manager::NewStrafe`, `Game.exe` RVA
    /// `0x125580`, VA `0x525580`, `jp_ai_entity.cpp:12573-12592`).
    pub fn new_strafe(&mut self, spec: StrafeSpec, game_time: u32) -> AiAction {
        let uid = self.gen_uid();
        AiAction {
            action_type: AIACTION_STRAFE,
            uid,
            job_uid: spec.job_uid,
            parent_id: spec.job_uid,
            time: game_time,
            params_size: PARAMS_SIZE_STRAFE,
            flags: 0,
            result: 0,
            params: AiActionParams::Strafe(AiStrafeParams {
                pos: spec.actor_world_pos.sanitized(),
                radius_sq: safe_square(spec.radius),
                flags: spec.flags,
                time: game_time,
                duration: spec.duration,
            }),
        }
    }

    /// Allocates an `AIACTION_JUMP` action (`ai_action_manager::NewJump`, `Game.exe` RVA
    /// `0x125640`, VA `0x525640`, `jp_ai_entity.cpp:12596-12611`).
    pub fn new_jump(&mut self, flags: u32, job_uid: u32, game_time: u32) -> AiAction {
        let uid = self.gen_uid();
        AiAction {
            action_type: AIACTION_JUMP,
            uid,
            job_uid,
            parent_id: job_uid,
            time: game_time,
            params_size: PARAMS_SIZE_JUMP,
            flags: 0,
            result: 0,
            params: AiActionParams::Jump(AiJumpParams { flags }),
        }
    }

    /// Allocates an `AIACTION_CORNERLOOK` action (`ai_action_manager::NewCornerLook`, `Game.exe`
    /// RVA `0x1256b0`, VA `0x5256b0`, `jp_ai_entity.cpp:12615-12634`).
    pub fn new_corner_look(&mut self, spec: CornerActionSpec, game_time: u32) -> AiAction {
        let uid = self.gen_uid();
        AiAction {
            action_type: AIACTION_CORNERLOOK,
            uid,
            job_uid: spec.job_uid,
            parent_id: spec.job_uid,
            time: game_time,
            params_size: PARAMS_SIZE_CORNER,
            flags: 0,
            result: 0,
            params: AiActionParams::CornerLook(AiCornerParams {
                flags: spec.flags,
                state: spec.state,
                view: spec.view,
                target: spec.target,
            }),
        }
    }

    /// Allocates an `AIACTION_CORNERCOVERFIRE` action (`ai_action_manager::NewCornerCoverFire`,
    /// `Game.exe` RVA `0x125730`, VA `0x525730`, `jp_ai_entity.cpp:12638-12657`).
    pub fn new_corner_cover_fire(&mut self, spec: CornerActionSpec, game_time: u32) -> AiAction {
        let uid = self.gen_uid();
        AiAction {
            action_type: AIACTION_CORNERCOVERFIRE,
            uid,
            job_uid: spec.job_uid,
            parent_id: spec.job_uid,
            time: game_time,
            params_size: PARAMS_SIZE_CORNER,
            flags: 0,
            result: 0,
            params: AiActionParams::CornerCoverFire(AiCornerParams {
                flags: spec.flags,
                state: spec.state,
                view: spec.view,
                target: spec.target,
            }),
        }
    }

    /// Allocates an `AIACTION_CORNERFIRE` action (`ai_action_manager::NewCornerFire`, `Game.exe`
    /// RVA `0x1257b0`, VA `0x5257b0`, `jp_ai_entity.cpp:12661-12680`).
    pub fn new_corner_fire(&mut self, spec: CornerActionSpec, game_time: u32) -> AiAction {
        let uid = self.gen_uid();
        AiAction {
            action_type: AIACTION_CORNERFIRE,
            uid,
            job_uid: spec.job_uid,
            parent_id: spec.job_uid,
            time: game_time,
            params_size: PARAMS_SIZE_CORNER,
            flags: 0,
            result: 0,
            params: AiActionParams::CornerFire(AiCornerParams {
                flags: spec.flags,
                state: spec.state,
                view: spec.view,
                target: spec.target,
            }),
        }
    }

    /// Allocates an `AIACTION_CORNERTAKEPOS` action (`ai_action_manager::NewCornerTakePos`,
    /// `Game.exe` RVA `0x125830`, VA `0x525830`, `jp_ai_entity.cpp:12684-12702`).
    pub fn new_corner_take_pos(
        &mut self,
        target: Option<ActorId>,
        corner: Option<AiSegCornerRef>,
        job_uid: u32,
        game_time: u32,
    ) -> AiAction {
        let uid = self.gen_uid();
        AiAction {
            action_type: AIACTION_CORNERTAKEPOS,
            uid,
            job_uid,
            parent_id: job_uid,
            time: game_time,
            params_size: PARAMS_SIZE_CORNERTAKEPOS,
            flags: 0,
            result: 0,
            params: AiActionParams::CornerTakePos(AiCornerTakePosParams {
                info: AiCornerHideInfo {
                    corner,
                    ..AiCornerHideInfo::default()
                },
                target_pos: AiVec3::ZERO,
                time: 0,
                state: 0,
                path: None,
                target,
            }),
        }
    }

    /// Allocates an `AIACTION_CORNERFIGHT` action (`ai_action_manager::NewCornerFight`, `Game.exe`
    /// RVA `0x1258b0`, VA `0x5258b0`, `jp_ai_entity.cpp:12706-12741`).
    pub fn new_corner_fight(
        &mut self,
        target: Option<ActorId>,
        info: AiCornerHideInfo,
        job_uid: u32,
        game_time: u32,
        rng: &mut AiRng,
    ) -> AiAction {
        let uid = self.gen_uid();
        let clean_info = info.sanitized();
        let view = match clean_info.side {
            0 => CornerView::Right,
            1 => CornerView::Left,
            2 => CornerView::Crouch,
            _ => CornerView::Left,
        };
        let mut cf_flags = (rng.rnd(16) as u32) | CORNERFIGHTF_STRAFE;
        if let Some(corner) = clean_info.corner {
            if (corner.flags & 1) != 0 {
                cf_flags |= CORNERFIGHTF_CROUCH;
            }
        }
        AiAction {
            action_type: AIACTION_CORNERFIGHT,
            uid,
            job_uid,
            parent_id: job_uid,
            time: game_time,
            params_size: PARAMS_SIZE_CORNERFIGHT,
            flags: 0,
            result: 0,
            params: AiActionParams::CornerFight(AiCornerFightParams {
                info: clean_info,
                state: CORNERFIGHT_STATE_TAKEPOS,
                last_job_state: CORNERFIGHT_INIT_LAST_JOB_STATE,
                flags: cf_flags,
                job_time: game_time,
                log_time: 0,
                state_time: game_time,
                view,
                target,
                log: None,
            }),
        }
    }

    /// Allocates an `AIACTION_CROUCHFIGHT` action (`ai_action_manager::NewCrouchFight`, `Game.exe`
    /// RVA `0x1259b0`, VA `0x5259b0`, `jp_ai_entity.cpp:12745-12778`).
    pub fn new_crouch_fight(
        &mut self,
        spec: CrouchFightSpec,
        game_time: u32,
        rng: &mut AiRng,
        talkman: &mut AiTalkmanQueue,
    ) -> AiAction {
        let uid = self.gen_uid();
        let aim_frame = spec.enemy.back2_frame.or(spec.enemy.root_frame);
        let cf_flags = (rng.rnd(4) as u32) | spec.flags;
        emit_fight_entry_speech(spec.entity, talkman);
        AiAction {
            action_type: AIACTION_CROUCHFIGHT,
            uid,
            job_uid: spec.job_uid,
            parent_id: spec.job_uid,
            time: game_time,
            params_size: PARAMS_SIZE_CROUCHFIGHT,
            flags: 0,
            result: 0,
            params: AiActionParams::CrouchFight(AiCrouchFightParams {
                pos: spec.entity.world_pos.sanitized(),
                last_pos: spec.enemy.world_pos.sanitized(),
                range_sq: safe_square(spec.range),
                hit_stat: sanitize_f32(spec.entity.crouch_hit_stat, 0.0),
                hit_stat_change: 0.0,
                hit_stat_time: game_time,
                move_time: game_time,
                last_pos_time: game_time,
                flags: cf_flags,
                last_move: CROUCHFIGHT_MOVE_NONE,
                target: spec.enemy.actor,
                aim_frame,
            }),
        }
    }

    /// Allocates an `AIACTION_NORMALFIGHT` action (`ai_action_manager::NewNormalFight`, `Game.exe`
    /// RVA `0x125b60`, VA `0x525b60`, `jp_ai_entity.cpp:12782-12817`).
    pub fn new_normal_fight(
        &mut self,
        spec: NormalFightSpec,
        game_time: u32,
        talkman: &mut AiTalkmanQueue,
    ) -> AiAction {
        let uid = self.gen_uid();
        let aim_frame = spec.enemy.back2_frame.or(spec.enemy.root_frame);
        emit_fight_entry_speech(spec.entity, talkman);
        AiAction {
            action_type: AIACTION_NORMALFIGHT,
            uid,
            job_uid: spec.job_uid,
            parent_id: spec.job_uid,
            time: game_time,
            params_size: PARAMS_SIZE_NORMALFIGHT,
            flags: 0,
            result: 0,
            params: AiActionParams::NormalFight(AiNormalFightParams {
                pos: spec.enemy.world_pos.sanitized(),
                last_pos: AiVec3::ZERO,
                last_dir: AiVec3::ZERO,
                path_range: sanitize_f32(spec.path_range, 0.0),
                path_time: game_time,
                last_pos_time: game_time,
                sense_time: game_time,
                turn_time: 0,
                state: NORMALFIGHT_STATE_FIGHT,
                way_mode: spec.way_mode as i32,
                path_mode: 0,
                unknown_44: 0,
                unknown_48: 0,
                target: spec.enemy.actor,
                path: None,
                aim_frame,
            }),
        }
    }

    /// Allocates an `AIACTION_BARRICADEFIGHT` action (`ai_action_manager::NewBarricadeFight`,
    /// `Game.exe` RVA `0x125cb0`, VA `0x525cb0`, `jp_ai_entity.cpp:12821-12841`).
    pub fn new_barricade_fight(&mut self, spec: BarricadeFightSpec, game_time: u32) -> AiAction {
        let uid = self.gen_uid();
        AiAction {
            action_type: AIACTION_BARRICADEFIGHT,
            uid,
            job_uid: spec.job_uid,
            parent_id: spec.job_uid,
            time: game_time.saturating_add(BARRICADEFIGHT_TIMEOUT_MS),
            params_size: PARAMS_SIZE_BARRICADEFIGHT,
            flags: 0,
            result: 0,
            params: AiActionParams::BarricadeFight(AiBarricadeFightParams {
                pos: spec.entity_world_pos.sanitized(),
                unknown_c: sanitize_f32(spec.value, 0.0),
                radius: sanitize_f32(spec.radius, 0.0),
                state: BARRICADEFIGHT_STATE_WAIT,
                target: spec.enemy,
            }),
        }
    }
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

fn push_bounded(list: &mut Vec<AiAction>, action: AiAction) -> Result<(), AiActionError> {
    if list.len() >= MAX_ACTIONS_PER_LIST {
        return Err(AiActionError::CapacityLimitReached {
            max: MAX_ACTIONS_PER_LIST,
        });
    }
    list.try_reserve(1)
        .map_err(|_| AiActionError::AllocationFailed)?;
    list.push(action);
    Ok(())
}

/// Emits the visibility-gated `Say` lines shared by `NewCrouchFight` and `NewNormalFight`.
fn emit_fight_entry_speech(entity: FightEntitySnapshot, talkman: &mut AiTalkmanQueue) {
    if entity.enemy_visible {
        if entity.weapon_armed {
            let _ = talkman.push(AiSayCommand::fight_entry(SAY_FIGHT_ARMED_TYPE));
        }
        let _ = talkman.push(AiSayCommand::fight_entry(SAY_FIGHT_ALERT_TYPE));
    }
}

/// Tears down any owned `ai_path` or actor list before an action is dropped
/// (mirrors `ai_action_manager::DestroyAction`, `jp_ai_entity.cpp:11942-12160`).
fn destroy_action_inner(action: &mut AiAction) {
    match &mut action.params {
        AiActionParams::Move(p) => destroy_optional_path(&mut p.path),
        AiActionParams::Follow(p) => destroy_optional_path(&mut p.path),
        AiActionParams::FollowLink(p) => destroy_optional_path(&mut p.path),
        AiActionParams::RunawayDist(p) => destroy_optional_path(&mut p.path),
        AiActionParams::RunCloserTo(p) => destroy_optional_path(&mut p.path),
        AiActionParams::LookAround(p) => destroy_optional_path(&mut p.path),
        AiActionParams::MoveToCar(p) => destroy_optional_path(&mut p.path),
        AiActionParams::CornerTakePos(p) => destroy_optional_path(&mut p.path),
        AiActionParams::NormalFight(p) => destroy_optional_path(&mut p.path),
        AiActionParams::PoliceAction(p)
        | AiActionParams::Search(p)
        | AiActionParams::KickDriver(p)
        | AiActionParams::CarStop(p)
        | AiActionParams::CarAim(p)
        | AiActionParams::PoliceCall(p) => destroy_optional_path(&mut p.path),
        AiActionParams::HostileCoverage(hc) => hc.actors.clear(),
        AiActionParams::TurnTo(_)
        | AiActionParams::Fire(_)
        | AiActionParams::BlockedWay(_)
        | AiActionParams::SideLook(_)
        | AiActionParams::BackLook(_)
        | AiActionParams::UnLink(_)
        | AiActionParams::Freeze(_)
        | AiActionParams::StepAway(_)
        | AiActionParams::Strafe(_)
        | AiActionParams::Jump(_)
        | AiActionParams::CornerLook(_)
        | AiActionParams::CornerCoverFire(_)
        | AiActionParams::CornerFire(_)
        | AiActionParams::CornerFight(_)
        | AiActionParams::CrouchFight(_)
        | AiActionParams::BarricadeFight(_) => {}
    }
}

fn destroy_optional_path(path: &mut Option<AiPath>) {
    if let Some(p) = path.as_mut() {
        p.destroy();
    }
    *path = None;
}

// ---------------------------------------------------------------------------
// Comprehensive unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_path_with_actor(act: ActorId, other: ActorId) -> AiPath {
        let mut path = AiPath::new();
        path.obstacle = Some(act);
        path.spec_index = 2;
        path.state = AIPATH_SPECIAL;
        path.push_specnode(AiPathSpecNode {
            pos: AiVec3::new(1.0, 2.0, 3.0),
            unknown_c: 1,
            actor: Some(other),
            coll_id: Some(10),
        })
        .unwrap();
        path.push_specnode(AiPathSpecNode {
            pos: AiVec3::new(4.0, 5.0, 6.0),
            unknown_c: 1,
            actor: Some(act),
            coll_id: Some(11),
        })
        .unwrap();
        path.push_evading(AiActorEvading {
            time: 100,
            depth: 1,
            side: 1,
            actor: Some(act),
        })
        .unwrap();
        path.push_evading(AiActorEvading {
            time: 110,
            depth: 2,
            side: 2,
            actor: Some(other),
        })
        .unwrap();
        path.push_evading(AiActorEvading {
            time: 120,
            depth: 3,
            side: 1,
            actor: Some(act),
        })
        .unwrap();
        path
    }

    #[test]
    fn gen_uid_increments_and_wraps_safely() {
        let mut mgr = AiActionManager::new();
        assert_eq!(mgr.current_uid(), 0);
        assert_eq!(mgr.gen_uid(), 1);
        assert_eq!(mgr.gen_uid(), 2);
        mgr.uid = u32::MAX;
        assert_eq!(mgr.gen_uid(), 0);
        assert_eq!(mgr.gen_uid(), 1);
    }

    #[test]
    fn clear_empties_all_lists_and_honors_reset_uid() {
        let mut mgr = AiActionManager::new();
        let a1 = mgr.new_move(
            MoveSpec {
                pos: AiVec3::new(1.0, 0.0, 2.0),
                path: Some(AiPath::new()),
                job_uid: 0,
                ..MoveSpec::default()
            },
            1_000,
        );
        let a2 = mgr.new_jump(JUMPF_FRONT, a1.uid, 1_050);
        let a3 = mgr.new_side_look(AiVec3::new(0.0, 0.0, 1.0), 1.0, 500, a1.uid, 1_100);
        mgr.push_job(a1).unwrap();
        mgr.push_modifier(a2).unwrap();
        mgr.push_idle(a3).unwrap();
        assert_eq!(mgr.current_uid(), 3);

        mgr.clear(false);
        assert!(mgr.jobs().is_empty());
        assert!(mgr.idles().is_empty());
        assert!(mgr.modifiers().is_empty());
        assert_eq!(mgr.current_uid(), 3);

        let a4 = mgr.new_turn_to(Some(ActorId(9)), 0);
        assert_eq!(a4.uid, 4);
        mgr.push_job(a4).unwrap();
        mgr.clear(true);
        assert!(mgr.jobs().is_empty());
        assert_eq!(mgr.current_uid(), 0);
        assert_eq!(mgr.gen_uid(), 1);
    }

    #[test]
    fn invalidate_path_updates_all_fifteen_path_bearing_action_types() {
        let victim = ActorId(42);
        let survivor = ActorId(99);

        let mut actions = vec![
            AiAction {
                action_type: AIACTION_MOVE,
                uid: 1,
                job_uid: 0,
                parent_id: 0,
                time: 0,
                params_size: PARAMS_SIZE_MOVE,
                flags: 0,
                result: 0,
                params: AiActionParams::Move(AiMoveParams {
                    path: Some(sample_path_with_actor(victim, survivor)),
                    ..AiMoveParams::default()
                }),
            },
            AiAction {
                action_type: AIACTION_FOLLOW,
                uid: 2,
                job_uid: 0,
                parent_id: 0,
                time: 0,
                params_size: PARAMS_SIZE_FOLLOW,
                flags: 0,
                result: 0,
                params: AiActionParams::Follow(AiFollowParams {
                    path: Some(sample_path_with_actor(victim, survivor)),
                    ..AiFollowParams::default()
                }),
            },
            AiAction {
                action_type: AIACTION_FOLLOWLINK,
                uid: 3,
                job_uid: 0,
                parent_id: 0,
                time: 0,
                params_size: PARAMS_SIZE_FOLLOWLINK,
                flags: 0,
                result: 0,
                params: AiActionParams::FollowLink(AiFollowLinkParams {
                    path: Some(sample_path_with_actor(victim, survivor)),
                    ..AiFollowLinkParams::default()
                }),
            },
            AiAction {
                action_type: AIACTION_RUNAWAYDIST,
                uid: 4,
                job_uid: 0,
                parent_id: 0,
                time: 0,
                params_size: PARAMS_SIZE_RUNAWAYDIST,
                flags: 0,
                result: 0,
                params: AiActionParams::RunawayDist(AiRunawayDistParams {
                    path: Some(sample_path_with_actor(victim, survivor)),
                    ..AiRunawayDistParams::default()
                }),
            },
            AiAction {
                action_type: AIACTION_RUNCLOSERTO,
                uid: 5,
                job_uid: 0,
                parent_id: 0,
                time: 0,
                params_size: PARAMS_SIZE_RUNCLOSERTO,
                flags: 0,
                result: 0,
                params: AiActionParams::RunCloserTo(AiRunCloserToParams {
                    path: Some(sample_path_with_actor(victim, survivor)),
                    ..AiRunCloserToParams::default()
                }),
            },
            AiAction {
                action_type: AIACTION_LOOKAROUND,
                uid: 6,
                job_uid: 0,
                parent_id: 0,
                time: 0,
                params_size: PARAMS_SIZE_LOOKAROUND,
                flags: 0,
                result: 0,
                params: AiActionParams::LookAround(AiLookAroundParams {
                    path: Some(sample_path_with_actor(victim, survivor)),
                    ..AiLookAroundParams::default()
                }),
            },
            AiAction {
                action_type: AIACTION_MOVETOCAR,
                uid: 7,
                job_uid: 0,
                parent_id: 0,
                time: 0,
                params_size: PARAMS_SIZE_MOVETOCAR,
                flags: 0,
                result: 0,
                params: AiActionParams::MoveToCar(AiMoveToCarParams {
                    path: Some(sample_path_with_actor(victim, survivor)),
                    ..AiMoveToCarParams::default()
                }),
            },
            AiAction {
                action_type: AIACTION_CORNERTAKEPOS,
                uid: 8,
                job_uid: 0,
                parent_id: 0,
                time: 0,
                params_size: PARAMS_SIZE_CORNERTAKEPOS,
                flags: 0,
                result: 0,
                params: AiActionParams::CornerTakePos(AiCornerTakePosParams {
                    path: Some(sample_path_with_actor(victim, survivor)),
                    ..AiCornerTakePosParams::default()
                }),
            },
            AiAction {
                action_type: AIACTION_NORMALFIGHT,
                uid: 9,
                job_uid: 0,
                parent_id: 0,
                time: 0,
                params_size: PARAMS_SIZE_NORMALFIGHT,
                flags: 0,
                result: 0,
                params: AiActionParams::NormalFight(AiNormalFightParams {
                    path: Some(sample_path_with_actor(victim, survivor)),
                    ..AiNormalFightParams::default()
                }),
            },
            AiAction {
                action_type: AIACTION_POLICEACTION,
                uid: 10,
                job_uid: 0,
                parent_id: 0,
                time: 0,
                params_size: PARAMS_SIZE_POLICEACTION,
                flags: 0,
                result: 0,
                params: AiActionParams::PoliceAction(AiPathOnlyParams {
                    path: Some(sample_path_with_actor(victim, survivor)),
                }),
            },
            AiAction {
                action_type: AIACTION_SEARCH,
                uid: 11,
                job_uid: 0,
                parent_id: 0,
                time: 0,
                params_size: PARAMS_SIZE_SEARCH,
                flags: 0,
                result: 0,
                params: AiActionParams::Search(AiPathOnlyParams {
                    path: Some(sample_path_with_actor(victim, survivor)),
                }),
            },
            AiAction {
                action_type: AIACTION_KICKDRIVER,
                uid: 12,
                job_uid: 0,
                parent_id: 0,
                time: 0,
                params_size: PARAMS_SIZE_KICKDRIVER,
                flags: 0,
                result: 0,
                params: AiActionParams::KickDriver(AiPathOnlyParams {
                    path: Some(sample_path_with_actor(victim, survivor)),
                }),
            },
            AiAction {
                action_type: AIACTION_CARSTOP,
                uid: 13,
                job_uid: 0,
                parent_id: 0,
                time: 0,
                params_size: PARAMS_SIZE_CAR,
                flags: 0,
                result: 0,
                params: AiActionParams::CarStop(AiPathOnlyParams {
                    path: Some(sample_path_with_actor(victim, survivor)),
                }),
            },
            AiAction {
                action_type: AIACTION_CARAIM,
                uid: 14,
                job_uid: 0,
                parent_id: 0,
                time: 0,
                params_size: PARAMS_SIZE_CAR,
                flags: 0,
                result: 0,
                params: AiActionParams::CarAim(AiPathOnlyParams {
                    path: Some(sample_path_with_actor(victim, survivor)),
                }),
            },
            AiAction {
                action_type: AIACTION_POLICECALL,
                uid: 15,
                job_uid: 0,
                parent_id: 0,
                time: 0,
                params_size: PARAMS_SIZE_POLICECALL,
                flags: 0,
                result: 0,
                params: AiActionParams::PoliceCall(AiPathOnlyParams {
                    path: Some(sample_path_with_actor(victim, survivor)),
                }),
            },
        ];

        assert_eq!(actions.len(), 15);
        for action in &mut actions {
            AiActionManager::invalidate_path(action, victim);
            let path = match &action.params {
                AiActionParams::Move(p) => p.path.as_ref().unwrap(),
                AiActionParams::Follow(p) => p.path.as_ref().unwrap(),
                AiActionParams::FollowLink(p) => p.path.as_ref().unwrap(),
                AiActionParams::RunawayDist(p) => p.path.as_ref().unwrap(),
                AiActionParams::RunCloserTo(p) => p.path.as_ref().unwrap(),
                AiActionParams::LookAround(p) => p.path.as_ref().unwrap(),
                AiActionParams::MoveToCar(p) => p.path.as_ref().unwrap(),
                AiActionParams::CornerTakePos(p) => p.path.as_ref().unwrap(),
                AiActionParams::NormalFight(p) => p.path.as_ref().unwrap(),
                AiActionParams::PoliceAction(p)
                | AiActionParams::Search(p)
                | AiActionParams::KickDriver(p)
                | AiActionParams::CarStop(p)
                | AiActionParams::CarAim(p)
                | AiActionParams::PoliceCall(p) => p.path.as_ref().unwrap(),
                _ => panic!("expected path-bearing action"),
            };
            assert_eq!(path.obstacle, None);
            assert_eq!(path.spec_index, -1);
            assert!(path.specnodes.is_empty());
            assert_eq!(path.state, AIPATH_BLOCKED);
            assert_eq!(path.evading.len(), 1);
            assert_eq!(path.evading[0].actor, Some(survivor));
        }
    }

    #[test]
    fn invalidate_walks_jobs_idles_and_modifiers_and_ignores_non_matching_actors() {
        let mut mgr = AiActionManager::new();
        let target = ActorId(7);
        let bystander = ActorId(8);

        let job = mgr.new_move(
            MoveSpec {
                pos: AiVec3::ZERO,
                path: Some(sample_path_with_actor(target, bystander)),
                ..MoveSpec::default()
            },
            500,
        );
        let idle = mgr.new_follow(
            FollowSpec {
                target: Some(bystander),
                path: Some(sample_path_with_actor(target, bystander)),
                ..FollowSpec::default()
            },
            500,
        );
        let modifier = mgr.new_run_closer_to(
            RunCloserToSpec {
                actor: Some(bystander),
                path: Some(sample_path_with_actor(target, bystander)),
                ..RunCloserToSpec::default()
            },
            500,
        );
        let non_path = mgr.new_turn_to(Some(target), 0);

        mgr.push_job(job).unwrap();
        mgr.push_job(non_path).unwrap();
        mgr.push_idle(idle).unwrap();
        mgr.push_modifier(modifier).unwrap();

        // Invalidating an unrelated actor leaves specnodes and obstacle intact.
        mgr.invalidate(ActorId(999));
        if let AiActionParams::Move(p) = &mgr.jobs()[0].params {
            let path = p.path.as_ref().unwrap();
            assert_eq!(path.obstacle, Some(target));
            assert_eq!(path.specnodes.len(), 2);
            assert_eq!(path.evading.len(), 3);
        } else {
            panic!("expected Move");
        }

        // Invalidating `target` clears it across jobs, idles, and modifiers.
        mgr.invalidate(target);
        if let AiActionParams::Move(p) = &mgr.jobs()[0].params {
            let path = p.path.as_ref().unwrap();
            assert_eq!(path.obstacle, None);
            assert_eq!(path.state, AIPATH_BLOCKED);
            assert_eq!(path.evading.len(), 1);
        } else {
            panic!("expected Move");
        }
        if let AiActionParams::Follow(p) = &mgr.idles()[0].params {
            let path = p.path.as_ref().unwrap();
            assert_eq!(path.obstacle, None);
            assert_eq!(path.state, AIPATH_BLOCKED);
        } else {
            panic!("expected Follow");
        }
        if let AiActionParams::RunCloserTo(p) = &mgr.modifiers()[0].params {
            let path = p.path.as_ref().unwrap();
            assert_eq!(path.obstacle, None);
            assert_eq!(path.state, AIPATH_BLOCKED);
        } else {
            panic!("expected RunCloserTo");
        }
    }

    #[test]
    fn new_move_and_new_follow_set_time_only_when_path_present() {
        let mut mgr = AiActionManager::new();

        let mv_no_path = mgr.new_move(
            MoveSpec {
                pos: AiVec3::new(10.0, 2.0, -5.0),
                mode: MOVE_MODE_CORNERNEAR,
                way_mode: 3,
                flags: MOVEF_RUN | MOVEF_STOP_NEAR,
                dist: 2.5,
                path: None,
                job_uid: 11,
            },
            7_777,
        );
        assert_eq!(mv_no_path.action_type, AIACTION_MOVE);
        assert_eq!(mv_no_path.uid, 1);
        assert_eq!(mv_no_path.job_uid, 11);
        assert_eq!(mv_no_path.parent_id, 11);
        assert_eq!(mv_no_path.time, 0);
        assert_eq!(mv_no_path.params_size, PARAMS_SIZE_MOVE);

        let mv_with_path = mgr.new_move(
            MoveSpec {
                pos: AiVec3::new(f32::NAN, 1.0, f32::INFINITY),
                mode: MOVE_MODE_SHORTEST,
                way_mode: 1,
                flags: MOVEF_RUN,
                dist: f32::NAN,
                path: Some(AiPath::new()),
                job_uid: 0,
            },
            7_777,
        );
        assert_eq!(mv_with_path.time, 7_777);
        if let AiActionParams::Move(p) = mv_with_path.params {
            assert_eq!(p.pos, AiVec3::new(0.0, 1.0, 0.0));
            assert_eq!(p.dist, 0.0);
        } else {
            panic!("expected Move");
        }

        let flw = mgr.new_follow(
            FollowSpec {
                target: Some(ActorId(3)),
                dist: 4.0,
                way_mode: 2,
                flags: FOLLOWF_TO_PLAYER,
                path: Some(AiPath::new()),
                job_uid: 1,
            },
            8_888,
        );
        assert_eq!(flw.action_type, AIACTION_FOLLOW);
        assert_eq!(flw.time, 8_888);
        assert_eq!(flw.params_size, PARAMS_SIZE_FOLLOW);
        if let AiActionParams::Follow(p) = flw.params {
            assert_eq!(p.target, Some(ActorId(3)));
            assert_eq!(p.dist, 4.0);
            assert_eq!(p.flags, FOLLOWF_TO_PLAYER);
            assert_eq!(p.way_mode, 2);
        } else {
            panic!("expected Follow");
        }
    }

    #[test]
    fn new_turn_to_and_new_fire_flag_behavior() {
        let mut mgr = AiActionManager::new();

        let turn = mgr.new_turn_to(Some(ActorId(5)), 22);
        assert_eq!(turn.action_type, AIACTION_TURNTO);
        assert_eq!(turn.params_size, PARAMS_SIZE_TURNTO);
        assert_eq!(turn.job_uid, 22);
        assert_eq!(turn.parent_id, 22);
        assert_eq!(
            turn.params,
            AiActionParams::TurnTo(AiTurnToParams {
                target: Some(ActorId(5))
            })
        );

        let fire_with_dist = mgr.new_fire(Some(ActorId(6)), 0.0, FIREF_NO_SEAT_SWITCH, 3);
        assert_eq!(fire_with_dist.action_type, AIACTION_FIRE);
        assert_eq!(fire_with_dist.params_size, PARAMS_SIZE_FIRE);
        assert_eq!(
            fire_with_dist.params,
            AiActionParams::Fire(AiFireParams {
                dist: 0.0,
                flags: FIREF_DIST | FIREF_NO_SEAT_SWITCH,
                target: Some(ActorId(6)),
            })
        );

        let fire_neg_dist = mgr.new_fire(Some(ActorId(6)), -1.0, FIREF_UNKNOWN_4, 3);
        assert_eq!(
            fire_neg_dist.params,
            AiActionParams::Fire(AiFireParams {
                dist: -1.0,
                flags: FIREF_UNKNOWN_4,
                target: Some(ActorId(6)),
            })
        );

        let fire_nan = mgr.new_fire(Some(ActorId(6)), f32::NAN, 0, 3);
        if let AiActionParams::Fire(p) = fire_nan.params {
            assert_eq!(p.flags & FIREF_DIST, 0);
            assert_eq!(p.dist, -1.0);
        } else {
            panic!("expected Fire");
        }
    }

    #[test]
    fn new_follow_link_blocked_way_and_runaway_dist() {
        let mut mgr = AiActionManager::new();

        let fl = mgr.new_follow_link(
            FollowLinkSpec {
                human: Some(ActorId(10)),
                way_mode: 4,
                flags: FOLLOWLINK_NEAR,
                dist: 3.5,
                path: Some(AiPath::new()),
                job_uid: 7,
            },
            1_234,
        );
        assert_eq!(fl.action_type, AIACTION_FOLLOWLINK);
        assert_eq!(fl.time, 1_234);
        assert_eq!(fl.params_size, PARAMS_SIZE_FOLLOWLINK);
        if let AiActionParams::FollowLink(p) = fl.params {
            assert_eq!(p.human, Some(ActorId(10)));
            assert_eq!(p.rail, None);
            assert!((p.dist_sq - 12.25).abs() < 1e-6);
        } else {
            panic!("expected FollowLink");
        }

        let bw = mgr.new_blocked_way(9_000, 0, 7, 1_500);
        assert_eq!(bw.action_type, AIACTION_BLOCKEDWAY);
        assert_eq!(bw.time, 1_500);
        assert_eq!(bw.params_size, PARAMS_SIZE_BLOCKEDWAY);
        assert_eq!(
            bw.params,
            AiActionParams::BlockedWay(AiBlockedWayParams {
                until: 9_000,
                unknown_4: 0,
            })
        );

        // dist <= 1.0 falls back to 20.0; dist > 1.0 is preserved.
        let ra_default = mgr.new_runaway_dist(
            RunawayDistSpec {
                actor: Some(ActorId(11)),
                dist: 1.0,
                last_shock: 2,
                look_wait: 3_000,
                way_mode: 5,
                path: None,
                job_uid: 0,
            },
            2_000,
        );
        assert_eq!(ra_default.action_type, AIACTION_RUNAWAYDIST);
        assert_eq!(ra_default.time, 0);
        assert_eq!(ra_default.params_size, PARAMS_SIZE_RUNAWAYDIST);
        if let AiActionParams::RunawayDist(p) = ra_default.params {
            assert_eq!(p.dist, 20.0);
            assert_eq!(p.last_shock, 2);
            assert_eq!(p.look_wait, 3_000);
            assert_eq!(p.unknown_14, 0);
            assert_eq!(p.timer, 0);
        } else {
            panic!("expected RunawayDist");
        }

        let ra_custom = mgr.new_runaway_dist(
            RunawayDistSpec {
                actor: Some(ActorId(11)),
                dist: 35.0,
                last_shock: 1,
                look_wait: 500,
                way_mode: 5,
                path: Some(AiPath::new()),
                job_uid: 9,
            },
            2_500,
        );
        assert_eq!(ra_custom.time, 2_500);
        if let AiActionParams::RunawayDist(p) = ra_custom.params {
            assert_eq!(p.dist, 35.0);
        } else {
            panic!("expected RunawayDist");
        }
    }

    #[test]
    fn new_side_look_back_look_and_un_link() {
        let mut mgr = AiActionManager::new();

        let sl = mgr.new_side_look(AiVec3::new(1.0, 0.0, 0.0), 1.0, 1_500, 4, 3_000);
        assert_eq!(sl.action_type, AIACTION_SIDELOOK);
        assert_eq!(sl.time, 3_000);
        assert_eq!(sl.params_size, PARAMS_SIZE_SIDELOOK);
        assert_eq!(
            sl.params,
            AiActionParams::SideLook(AiSideLookParams {
                pos: AiVec3::new(1.0, 0.0, 0.0),
                unknown_c: 1.0,
                duration: 1_500,
                state: 0,
            })
        );

        // pos = (0, 0, 1), world_up = (0, 1, 0) => pos.Cross(world_up) = (-1, 0, 0)
        // backwards = true => side = (-1, 0, 0), dir = (0, 0, -1), mid = (-0.5, 0, -0.5)
        let bl_true = mgr.new_back_look(AiVec3::new(0.0, 0.0, 1.0), 800, true, 4, 3_100);
        assert_eq!(bl_true.action_type, AIACTION_BACKLOOK);
        assert_eq!(bl_true.time, 3_100);
        assert_eq!(bl_true.params_size, PARAMS_SIZE_BACKLOOK);
        if let AiActionParams::BackLook(p) = bl_true.params {
            assert_eq!(p.pos, AiVec3::new(-0.5, 0.0, -0.5));
            assert_eq!(p.dir, AiVec3::new(0.0, 0.0, -1.0));
            assert_eq!(p.state, 0);
            assert_eq!(p.duration, 800);
        } else {
            panic!("expected BackLook");
        }

        // backwards = false => side = (1, 0, 0), dir = (0, 0, -1), mid = (0.5, 0, -0.5)
        let bl_false = mgr.new_back_look(AiVec3::new(0.0, 0.0, 1.0), 800, false, 4, 3_200);
        if let AiActionParams::BackLook(p) = bl_false.params {
            assert_eq!(p.pos, AiVec3::new(0.5, 0.0, -0.5));
            assert_eq!(p.dir, AiVec3::new(0.0, 0.0, -1.0));
        } else {
            panic!("expected BackLook");
        }

        let ul = mgr.new_un_link(0, 4, 3_300);
        assert_eq!(ul.action_type, AIACTION_UNLINK);
        assert_eq!(ul.time, 3_300);
        assert_eq!(ul.params_size, PARAMS_SIZE_UNLINK);
        assert_eq!(
            ul.params,
            AiActionParams::UnLink(AiUnLinkParams { unknown_0: 0 })
        );
    }

    #[test]
    fn new_run_closer_to_freeze_move_to_car_step_away_strafe_and_jump() {
        let mut mgr = AiActionManager::new();

        let rc = mgr.new_run_closer_to(
            RunCloserToSpec {
                actor: Some(ActorId(12)),
                actor_world_pos: AiVec3::new(10.0, 0.0, 20.0),
                dist: 6.0,
                end_dist: 2.0,
                flags: RUNCLOSERF_RUN | RUNCLOSERF_END_NEAR,
                way_mode: 1,
                path: Some(AiPath::new()),
                job_uid: 2,
            },
            4_000,
        );
        assert_eq!(rc.action_type, AIACTION_RUNCLOSERTO);
        assert_eq!(rc.time, 4_000);
        assert_eq!(rc.params_size, PARAMS_SIZE_RUNCLOSERTO);
        if let AiActionParams::RunCloserTo(p) = rc.params {
            assert_eq!(p.pos, AiVec3::new(10.0, 0.0, 20.0));
            assert_eq!(p.dist_sq, 36.0);
            assert_eq!(p.end_dist_sq, 4.0);
        } else {
            panic!("expected RunCloserTo");
        }

        // NewFreeze saturates instead of overflowing on u32::MAX.
        let frz = mgr.new_freeze(500, 3, 2, u32::MAX - 100);
        assert_eq!(frz.action_type, AIACTION_FREEZE);
        assert_eq!(frz.time, u32::MAX);
        assert_eq!(frz.params_size, PARAMS_SIZE_FREEZE);
        assert_eq!(
            frz.params,
            AiActionParams::Freeze(AiFreezeParams { stage: 3 })
        );

        // NewMoveToCar sets action.time = 0 even when path is present.
        let mtc = mgr.new_move_to_car(MoveToCarSpec {
            car: Some(ActorId(77)),
            seat_placement_pos: AiVec3::new(3.0, 0.5, -1.0),
            dist: 5.0,
            end_dist: 1.5,
            seat: 2,
            flags: MOVETOCARF_RUN,
            way_mode: 1,
            path: Some(AiPath::new()),
            job_uid: 8,
        });
        assert_eq!(mtc.action_type, AIACTION_MOVETOCAR);
        assert_eq!(mtc.time, 0);
        assert_eq!(mtc.params_size, PARAMS_SIZE_MOVETOCAR);
        if let AiActionParams::MoveToCar(p) = mtc.params {
            assert_eq!(p.car, Some(ActorId(77)));
            assert_eq!(p.pos, AiVec3::new(3.0, 0.5, -1.0));
            assert_eq!(p.dist_sq, 25.0);
            assert!((p.end_dist_sq - 2.25).abs() < 1e-6);
            assert_eq!(p.seat, 2);
        } else {
            panic!("expected MoveToCar");
        }

        let sa = mgr.new_step_away(Some(ActorId(13)), 8);
        assert_eq!(sa.action_type, AIACTION_STEPAWAY);
        assert_eq!(sa.time, 0);
        assert_eq!(sa.params_size, PARAMS_SIZE_STEPAWAY);
        assert_eq!(
            sa.params,
            AiActionParams::StepAway(AiStepAwayParams {
                pos: AiVec3::ZERO,
                state: 0,
                actor: Some(ActorId(13)),
            })
        );

        let st = mgr.new_strafe(
            StrafeSpec {
                actor_world_pos: AiVec3::new(-4.0, 1.0, 9.0),
                duration: 1_200,
                flags: STRAFEF_LEFT | STRAFEF_RUN,
                radius: 3.0,
                job_uid: 8,
            },
            5_000,
        );
        assert_eq!(st.action_type, AIACTION_STRAFE);
        assert_eq!(st.time, 5_000);
        assert_eq!(st.params_size, PARAMS_SIZE_STRAFE);
        assert_eq!(
            st.params,
            AiActionParams::Strafe(AiStrafeParams {
                pos: AiVec3::new(-4.0, 1.0, 9.0),
                radius_sq: 9.0,
                flags: STRAFEF_LEFT | STRAFEF_RUN,
                time: 5_000,
                duration: 1_200,
            })
        );

        let jmp = mgr.new_jump(JUMPF_RIGHT | JUMPF_STANDUP, 8, 5_100);
        assert_eq!(jmp.action_type, AIACTION_JUMP);
        assert_eq!(jmp.time, 5_100);
        assert_eq!(jmp.params_size, PARAMS_SIZE_JUMP);
        assert_eq!(
            jmp.params,
            AiActionParams::Jump(AiJumpParams {
                flags: JUMPF_RIGHT | JUMPF_STANDUP,
            })
        );
    }

    #[test]
    fn corner_actions_and_corner_fight_side_mapping() {
        let mut mgr = AiActionManager::new();
        let spec = CornerActionSpec {
            target: Some(ActorId(21)),
            flags: CORNERF_WATCH,
            state: 1,
            view: CornerView::Right,
            job_uid: 10,
        };

        let cl = mgr.new_corner_look(spec, 6_000);
        assert_eq!(cl.action_type, AIACTION_CORNERLOOK);
        assert_eq!(cl.params_size, PARAMS_SIZE_CORNER);
        assert_eq!(cl.time, 6_000);

        let ccf = mgr.new_corner_cover_fire(spec, 6_010);
        assert_eq!(ccf.action_type, AIACTION_CORNERCOVERFIRE);
        assert_eq!(ccf.params_size, PARAMS_SIZE_CORNER);
        assert_eq!(ccf.time, 6_010);

        let cf = mgr.new_corner_fire(spec, 6_020);
        assert_eq!(cf.action_type, AIACTION_CORNERFIRE);
        assert_eq!(cf.params_size, PARAMS_SIZE_CORNER);
        assert_eq!(cf.time, 6_020);

        let corner_ref = AiSegCornerRef { id: 55, flags: 1 };
        let ctp = mgr.new_corner_take_pos(Some(ActorId(21)), Some(corner_ref), 10, 6_030);
        assert_eq!(ctp.action_type, AIACTION_CORNERTAKEPOS);
        assert_eq!(ctp.params_size, PARAMS_SIZE_CORNERTAKEPOS);
        if let AiActionParams::CornerTakePos(p) = ctp.params {
            assert_eq!(p.target, Some(ActorId(21)));
            assert_eq!(p.state, 0);
            assert_eq!(p.info.corner, Some(corner_ref));
            assert_eq!(p.path, None);
        } else {
            panic!("expected CornerTakePos");
        }

        // Verify side 0 -> Right, side 1 -> Left, side 2 -> Crouch, plus CORNERFIGHTF_CROUCH bit.
        let mut rng = AiRng::new(42);
        let expected_views = [
            (0, CornerView::Right, 1, true),
            (1, CornerView::Left, 0, false),
            (2, CornerView::Crouch, 3, true),
        ];
        for (side, expected_view, cflags, expect_crouch) in expected_views {
            let mut rng_copy = rng;
            let expected_roll = rng_copy.rnd(16) as u32;
            let info = AiCornerHideInfo {
                pos: AiVec3::new(1.0, 0.0, 2.0),
                dir: AiVec3::new(0.0, 0.0, 1.0),
                corner: Some(AiSegCornerRef {
                    id: 7,
                    flags: cflags,
                }),
                side,
                distance: 4.5,
            };
            let act = mgr.new_corner_fight(Some(ActorId(21)), info, 10, 6_100, &mut rng);
            assert_eq!(act.action_type, AIACTION_CORNERFIGHT);
            assert_eq!(act.params_size, PARAMS_SIZE_CORNERFIGHT);
            if let AiActionParams::CornerFight(p) = act.params {
                assert_eq!(p.view, expected_view);
                assert_eq!(p.state, CORNERFIGHT_STATE_TAKEPOS);
                assert_eq!(p.last_job_state, CORNERFIGHT_INIT_LAST_JOB_STATE);
                assert_eq!(p.job_time, 6_100);
                assert_eq!(p.state_time, 6_100);
                assert_eq!(p.log, None);
                let expected_flags = expected_roll
                    | CORNERFIGHTF_STRAFE
                    | if expect_crouch {
                        CORNERFIGHTF_CROUCH
                    } else {
                        0
                    };
                assert_eq!(p.flags, expected_flags);
            } else {
                panic!("expected CornerFight");
            }
        }
    }

    #[test]
    fn crouch_fight_normal_fight_and_barricade_fight() {
        let mut mgr = AiActionManager::new();
        let mut rng = AiRng::new(123);
        let mut talkman = AiTalkmanQueue::new();

        let enemy_with_back2 = FightEnemySnapshot {
            actor: Some(ActorId(30)),
            world_pos: AiVec3::new(20.0, 0.0, 30.0),
            root_frame: Some(FrameId(100)),
            back2_frame: Some(FrameId(101)),
        };
        let entity_armed_vis = FightEntitySnapshot {
            world_pos: AiVec3::new(5.0, 0.0, 5.0),
            crouch_hit_stat: 0.35,
            enemy_visible: true,
            weapon_armed: true,
        };

        let mut rng_peek = rng;
        let expected_roll = rng_peek.rnd(4) as u32;
        let crouch = mgr.new_crouch_fight(
            CrouchFightSpec {
                enemy: enemy_with_back2,
                entity: entity_armed_vis,
                range: 12.0,
                flags: CROUCHFIGHTF_GUARD,
                job_uid: 0,
            },
            7_000,
            &mut rng,
            &mut talkman,
        );
        assert_eq!(crouch.action_type, AIACTION_CROUCHFIGHT);
        assert_eq!(crouch.params_size, PARAMS_SIZE_CROUCHFIGHT);
        assert_eq!(crouch.time, 7_000);
        if let AiActionParams::CrouchFight(p) = crouch.params {
            assert_eq!(p.pos, AiVec3::new(5.0, 0.0, 5.0));
            assert_eq!(p.last_pos, AiVec3::new(20.0, 0.0, 30.0));
            assert_eq!(p.range_sq, 144.0);
            assert!((p.hit_stat - 0.35).abs() < 1e-6);
            assert_eq!(p.hit_stat_change, 0.0);
            assert_eq!(p.hit_stat_time, 7_000);
            assert_eq!(p.move_time, 7_000);
            assert_eq!(p.last_pos_time, 7_000);
            assert_eq!(p.flags, expected_roll | CROUCHFIGHTF_GUARD);
            assert_eq!(p.last_move, CROUCHFIGHT_MOVE_NONE);
            assert_eq!(p.aim_frame, Some(FrameId(101)));
        } else {
            panic!("expected CrouchFight");
        }
        // Visible + armed emits Say(0, ...) then Say(1, ...).
        assert_eq!(
            talkman.commands(),
            &[
                AiSayCommand::fight_entry(SAY_FIGHT_ARMED_TYPE),
                AiSayCommand::fight_entry(SAY_FIGHT_ALERT_TYPE),
            ]
        );

        // NormalFight without Back2 falls back to root_frame; visible + unarmed emits only Say(1).
        talkman.clear();
        let enemy_no_back2 = FightEnemySnapshot {
            actor: Some(ActorId(31)),
            world_pos: AiVec3::new(8.0, 1.0, -4.0),
            root_frame: Some(FrameId(200)),
            back2_frame: None,
        };
        let entity_unarmed_vis = FightEntitySnapshot {
            world_pos: AiVec3::ZERO,
            crouch_hit_stat: 0.0,
            enemy_visible: true,
            weapon_armed: false,
        };
        let normal = mgr.new_normal_fight(
            NormalFightSpec {
                enemy: enemy_no_back2,
                entity: entity_unarmed_vis,
                path_range: 15.0,
                way_mode: 2,
                job_uid: 5,
            },
            7_500,
            &mut talkman,
        );
        assert_eq!(normal.action_type, AIACTION_NORMALFIGHT);
        assert_eq!(normal.params_size, PARAMS_SIZE_NORMALFIGHT);
        assert_eq!(normal.time, 7_500);
        if let AiActionParams::NormalFight(p) = normal.params {
            assert_eq!(p.aim_frame, Some(FrameId(200)));
            assert_eq!(p.path_range, 15.0);
            assert_eq!(p.pos, AiVec3::new(8.0, 1.0, -4.0));
            assert_eq!(p.path_time, 7_500);
            assert_eq!(p.last_pos_time, 7_500);
            assert_eq!(p.sense_time, 7_500);
            assert_eq!(p.turn_time, 0);
            assert_eq!(p.state, NORMALFIGHT_STATE_FIGHT);
            assert_eq!(p.way_mode, 2);
            assert_eq!(p.path_mode, 0);
            assert_eq!(p.path, None);
            assert_eq!(p.unknown_44, 0);
            assert_eq!(p.unknown_48, 0);
        } else {
            panic!("expected NormalFight");
        }
        assert_eq!(
            talkman.commands(),
            &[AiSayCommand::fight_entry(SAY_FIGHT_ALERT_TYPE)]
        );

        // Invisible enemy emits no speech at all.
        talkman.clear();
        let entity_invisible = FightEntitySnapshot {
            enemy_visible: false,
            weapon_armed: true,
            ..FightEntitySnapshot::default()
        };
        let _ = mgr.new_normal_fight(
            NormalFightSpec {
                enemy: enemy_no_back2,
                entity: entity_invisible,
                path_range: 5.0,
                way_mode: 1,
                job_uid: 0,
            },
            7_600,
            &mut talkman,
        );
        assert!(talkman.commands().is_empty());

        // BarricadeFight adds 60000 ms (saturating on overflow).
        let bar = mgr.new_barricade_fight(
            BarricadeFightSpec {
                enemy: Some(ActorId(32)),
                entity_world_pos: AiVec3::new(1.0, 2.0, 3.0),
                value: 5.0,
                radius: 10.0,
                job_uid: 9,
            },
            8_000,
        );
        assert_eq!(bar.action_type, AIACTION_BARRICADEFIGHT);
        assert_eq!(bar.params_size, PARAMS_SIZE_BARRICADEFIGHT);
        assert_eq!(bar.time, 68_000);
        assert_eq!(
            bar.params,
            AiActionParams::BarricadeFight(AiBarricadeFightParams {
                pos: AiVec3::new(1.0, 2.0, 3.0),
                unknown_c: 5.0,
                radius: 10.0,
                state: BARRICADEFIGHT_STATE_WAIT,
                target: Some(ActorId(32)),
            })
        );

        let bar_sat = mgr.new_barricade_fight(
            BarricadeFightSpec {
                enemy: None,
                entity_world_pos: AiVec3::ZERO,
                value: 5.0,
                radius: 10.0,
                job_uid: 0,
            },
            u32::MAX - 10,
        );
        assert_eq!(bar_sat.time, u32::MAX);
    }

    #[test]
    fn anti_oom_caps_and_rng_non_positive_guard() {
        let mut rng = AiRng::default();
        assert_eq!(rng.rnd(0), 0);
        assert_eq!(rng.rnd(-5), 0);
        let roll = rng.rnd(16);
        assert!((0..16).contains(&roll));

        let mut talkman = AiTalkmanQueue::new();
        for _ in 0..MAX_TALKMAN_QUEUE {
            talkman
                .push(AiSayCommand::fight_entry(SAY_FIGHT_ALERT_TYPE))
                .unwrap();
        }
        assert_eq!(
            talkman.push(AiSayCommand::fight_entry(SAY_FIGHT_ALERT_TYPE)),
            Err(AiActionError::CapacityLimitReached {
                max: MAX_TALKMAN_QUEUE
            })
        );
    }
}
