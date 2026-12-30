//! Behavioral port of Mafia `C_entity` Part A (Core, State, Movement, Weapons, Events,
//! Scripting, and `actionTick` dispatch) from `mafia-re/game/ai/jp_ai_entity.{h,cpp}`.
//!
//! Covers all 39 functions in Wave 11 Slice 66 (`ai_entity_core`).

#![forbid(unsafe_code)]

#[cfg(test)]
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_4, PI};
use std::ops::{Add, Neg, Sub};

// ============================================================================
// Actor / Human / Weapon / Script / AI Constants
// ============================================================================

pub const ACTOR_NONE: u32 = 0;
pub const ACTOR_PLAYER: u32 = 2;
pub const ACTOR_HUMAN: u32 = 3;
pub const ACTOR_CAR: u32 = 4;
pub const ACTOR_DOOR: u32 = 6;
pub const ACTOR_RAILWAY: u32 = 8;
pub const ACTOR_TRAFFIC_CAR: u32 = 12;
pub const ACTOR_DON_OCAS: u32 = 19;
pub const ACTOR_ENTITY: u32 = 27;

// Human action states (C_human::action_state)
pub const HUMAN_ACTION_STAND: u32 = 1;
pub const HUMAN_ACTION_WALK: u32 = 2;
pub const HUMAN_ACTION_FALL: u32 = 3;
pub const HUMAN_ACTION_TRACK: u32 = 4;
pub const HUMAN_ACTION_WAIT: u32 = 5;
pub const HUMAN_ACTION_STEPS: u32 = 6;
pub const HUMAN_ACTION_AGONY: u32 = 7;
pub const HUMAN_ACTION_DEAD: u32 = 8;
pub const HUMAN_ACTION_CAR: u32 = 9;
pub const HUMAN_ACTION_STEAL: u32 = 10;
pub const HUMAN_ACTION_JUMP: u32 = 11;

pub const HUMAN_USE_IN: u32 = 0;
pub const HUMAN_USE_OUT: u32 = 1;

// Human types
pub const HUMAN_TYPE_PLAYER: u32 = 1;
pub const HUMAN_TYPE_FRIEND: u32 = 2;
pub const HUMAN_TYPE_POLICE: u32 = 4;
pub const HUMAN_TYPE_UNKNOWN_8: u32 = 8;
pub const HUMAN_TYPE_MAFIA: u32 = 0x10;
pub const HUMAN_TYPE_UNKNOWN_20: u32 = 0x20;
pub const HUMAN_TYPE_CIVILIAN_ARMED: u32 = 0x40;
pub const HUMAN_TYPE_CIVILIAN: u32 = 0x80;

// Human properties indices
pub const HUMAN_PROPERTY_COUNT: usize = 16;
pub const HUMAN_PROPERTY_AGGRESIVITY: usize = 8;
pub const HUMAN_PROPERTY_INTELLIGENCE: usize = 9;
pub const HUMAN_PROPERTY_SHOOTING: usize = 10;
pub const HUMAN_PROPERTY_SIGHT: usize = 11;
pub const HUMAN_PROPERTY_HEARING: usize = 12;
pub const HUMAN_PROPERTY_MORALE: usize = 15;

// Item flags & IDs
pub const ITEMF_MELEE: u32 = 0x4;
pub const ITEMF_WEAPON: u32 = 0x20;
pub const GAMEITEM_NONE: u32 = 0;
pub const GAMEITEM_SPECIAL_ACTION: u32 = 1;
pub const GAMEITEM_SW_MP: u32 = 8;
pub const GAMEITEM_THOMPSON: u32 = 10;

// Weapon kinds
pub const WEAPON_KIND_FISTS: i32 = 0;
pub const WEAPON_KIND_PISTOL: i32 = 1;
pub const WEAPON_KIND_RIFLE: i32 = 2;
pub const WEAPON_KIND_SMG: i32 = 3;
pub const WEAPON_KIND_THROWN: i32 = 4;
pub const WEAPON_KIND_KNUCKLEDUSTER: i32 = 5;
pub const WEAPON_KIND_KNIFE: i32 = 6;
pub const WEAPON_KIND_BAT: i32 = 7;

// Fire actions
pub const FIRE_ACTION_RELOAD: i32 = 1;
pub const FIRE_ACTION_CARTRIDGE: i32 = 2;
pub const FIRE_ACTION_END: i32 = 3;
pub const FIRE_ACTION_RESTART: i32 = 4;

// Program base commands used by C_entity
pub const CMD_LABEL: u32 = 0;
pub const CMD_GOTO: u32 = 1;
pub const CMD_WAIT: u32 = 4;

// Entity script commands (0x1000..=0x103f)
pub const CMD_ENTITY_MOVE: u32 = 0x1000;
pub const CMD_ENTITY_PLAYANIM: u32 = 0x1001;
pub const CMD_ENTITY_STOPANIM: u32 = 0x1002;
pub const CMD_ENTITY_LOOKTO: u32 = 0x1003;
pub const CMD_ENTITY_WAIT: u32 = 0x1004;
pub const CMD_ENTITY_LOOK: u32 = 0x1005;
pub const CMD_ENTITY_TALK: u32 = 0x1006;
pub const CMD_ENTITY_STOP: u32 = 0x1007;
pub const CMD_ENTITY_USECAR: u32 = 0x1008;
pub const CMD_COMPAREOWNERWITH: u32 = 0x1009;
pub const CMD_ENTITY_FINDCORNER: u32 = 0x100a;
pub const CMD_ENTITY_MOVE_TO_CAR: u32 = 0x100b;
pub const CMD_ENTITY_CAR_HUNT: u32 = 0x100c;
pub const CMD_ENTITY_CAR_ESCAPE: u32 = 0x100d;
pub const CMD_ENTITY_CAR_MOVETO: u32 = 0x100e;
pub const CMD_ENTITY_BLUESCREEN: u32 = 0x100f;
pub const CMD_ENTITY_TEXT: u32 = 0x1010;
pub const CMD_ENTITY_ACTION_MOVE: u32 = 0x1011;
pub const CMD_ENTITY_ACTION_FOLLOW: u32 = 0x1012;
pub const CMD_ENTITY_ENTER_DOOR: u32 = 0x1013;
pub const CMD_ENTITY_ACTION_FIRE: u32 = 0x1014;
pub const CMD_ENTITY_USE_RAILWAY: u32 = 0x1015;
pub const CMD_ENTITY_ACTION_RUNAWAY: u32 = 0x1016;
pub const CMD_ENTITY_ACTION_SIDELOOK: u32 = 0x1017;
pub const CMD_ENTITY_ACTION_BACKLOOK: u32 = 0x1018;
pub const CMD_ENTITY_ACTION_RUNCLOSERTO: u32 = 0x1019;
pub const CMD_ENTITY_VIDIM: u32 = 0x101a;
pub const CMD_ENTITY_EXIT_RAILWAY: u32 = 0x101b;
pub const CMD_ENTITY_MOVE_TO_FRAME: u32 = 0x101c;
pub const CMD_ENTITY_GETSTATE: u32 = 0x101d;
pub const CMD_ENTITY_BOX_GOTO: u32 = 0x101e;
pub const CMD_ENTITY_BOX_TAKE: u32 = 0x101f;
pub const CMD_ENTITY_BOX_PUT: u32 = 0x1020;
pub const CMD_ENTITY_ACTION_STEPAWAY: u32 = 0x1021;
pub const CMD_ENTITY_ACTION_STRAFE: u32 = 0x1022;
pub const CMD_ENTITY_ACTION_JUMP: u32 = 0x1023;
pub const CMD_ENTITY_USE_DETECTOR: u32 = 0x1024;
pub const CMD_ENTITY_SETSTATE: u32 = 0x1025;
pub const CMD_ENTITY_LOCKSTATE: u32 = 0x1026;
pub const CMD_ENTITY_TURNBACK: u32 = 0x1027;
pub const CMD_ENTITY_BRAINWASH: u32 = 0x1028;
pub const CMD_ENTITY_KICKDRIVER: u32 = 0x1029;
pub const CMD_ENTITY_GROUP_NEW: u32 = 0x102a;
pub const CMD_ENTITY_GROUP_ADD: u32 = 0x102b;
pub const CMD_ENTITY_GROUP_DEL: u32 = 0x102c;
pub const CMD_ENTITY_ARREST_PLAYER: u32 = 0x102d;
pub const CMD_ENTITY_NASERSE: u32 = 0x102e;
pub const CMD_ENTITY_ACTIONSCLEAR: u32 = 0x102f;
pub const CMD_ENTITY_BLOCK_CHECKPOINT: u32 = 0x1030;
pub const CMD_ENTITY_SHUT_UP: u32 = 0x1031;
pub const CMD_ENTITY_DEBUG_GRAPHS: u32 = 0x1032;
pub const CMD_ENTITY_ACTION_CARJUMP: u32 = 0x1033;
pub const CMD_ENTITY_PODVADIM_JAK: u32 = 0x1034;
pub const CMD_ENTITY_WATCH: u32 = 0x1035;
pub const CMD_ENTITY_GROUP_ADDCAR: u32 = 0x1036;
pub const CMD_ENTITY_GROUP_CHCIPNI_HAJZLE: u32 = 0x1037;
pub const CMD_ENTITY_NAROHYSEVYSER: u32 = 0x1038;
pub const CMD_ENTITY_ACTION_PHONECALL: u32 = 0x1039;
pub const CMD_ENTITY_NAPRDELIVAUTE: u32 = 0x103a;
pub const CMD_ENTITY_FOLLOWPLAYER: u32 = 0x103b;
pub const CMD_ENTITY_AZ_PO_PANICE_HOVNO: u32 = 0x103c;
pub const CMD_ENEMY_NEVYHAZUJ: u32 = 0x103d;
pub const CMD_ENTITY_IGNORE_CORPSE: u32 = 0x103e;
pub const CMD_ENTITY_BLASTFIRE: u32 = 0x103f;

// Script flags (C_entity::script_flags)
pub const ESCRIPTF_ANIM: u32 = 0x2;
pub const ESCRIPTF_RUN: u32 = 0x4;
pub const ESCRIPTF_JOB: u32 = 0x8;
pub const ESCRIPTF_STOPPED: u32 = 0x10;
pub const ESCRIPTF_TALKING: u32 = 0x20;
pub const ESCRIPTF_ENTER_DOOR: u32 = 0x80;
pub const ESCRIPTF_RAILWAY: u32 = 0x100;
pub const ESCRIPTF_JOB_DONE: u32 = 0x200;
pub const ESCRIPTF_JOB_DONE2: u32 = 0x400;
pub const ESCRIPTF_JOB_RUNNING: u32 = 0x800;
pub const ESCRIPTF_JOB_STATE: u32 = 0xe00;
pub const ESCRIPTF_NONEXT: u32 = 0x1000;
pub const ESCRIPTF_NEXT: u32 = 0x2000;
pub const ESCRIPTF_PODVADIM_JAK: u32 = 0x4000;
pub const ESCRIPTF_NAPRDELIVAUTE: u32 = 0x8000;
pub const ESCRIPTF_FOLLOWPLAYER: u32 = 0x10000;
pub const ESCRIPTF_KEEP_SCRIPT: u32 = 0x1c000;
pub const ESCRIPTF_HIDDEN: u32 = 0x20000;
pub const ESCRIPTF_AZ_PO_PANICE: u32 = 0x40000;
pub const ESCRIPTF_NEVYHAZUJ: u32 = 0x80000;
pub const ESCRIPTF_IGNORE_CORPSE: u32 = 0x100000;
pub const ESCRIPTF_BLASTFIRE: u32 = 0x200000;

// Wayfind web flags
pub const ENTITY_SCRIPT_WEBF: u32 = 0x13;
pub const ENTITY_AI_WEBF: u32 = 0x3;

// Action types (AIACTION_*)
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

// Action flags, kinds, results
pub const AIACTIONF_STOP: u32 = 0x1;
pub const AIACTIONF_ABORT: u32 = 0x80;
pub const ACTIONKIND_JOB: u32 = 0;
pub const ACTIONKIND_IDLE: u32 = 1;
pub const ACTIONKIND_MODIFIER: u32 = 2;
pub const ACTIONRES_NONE: u32 = 0;
pub const ACTIONRES_DONE: u32 = 1;
pub const ACTIONRES_IDLE: u32 = 2;
pub const ACTIONRES_BUSY: u32 = 3;

pub const ACTIONSF_BREATHE: u32 = 0x1;
pub const ACTIONSF_UNKNOWN_2: u32 = 0x2;
pub const ACTIONSF_FORCED: u32 = 0x4;
pub const ACTIONSF_FORCED_BEFORE: u32 = 0x8;

// Move / Follow / Fire / FollowLink / RunCloser / MoveToCar / Strafe / Jump / Corner flags
pub const MOVE_MODE_SHORTEST: u32 = 0;
pub const MOVE_MODE_CORNERNEAR: u32 = 1;
pub const MOVE_MODE_RUNAWAY: u32 = 2;
pub const MOVEF_RUN: u32 = 0x1;
pub const MOVEF_STOP_NEAR: u32 = 0x2;

pub const FOLLOWF_CROUCH: u32 = 0x1;
pub const FOLLOWF_LINK: u32 = 0x2;
pub const FOLLOWF_RETURN: u32 = 0x4;
pub const FOLLOWF_RUN: u32 = 0x8;
pub const FOLLOWF_SAME_CAR: u32 = 0x10;
pub const FOLLOWF_TO_PLAYER: u32 = FOLLOWF_LINK | FOLLOWF_RUN | FOLLOWF_SAME_CAR;

pub const FIREF_DIST: u32 = 0x1;
pub const FIREF_NO_SEAT_SWITCH: u32 = 0x2;

pub const FOLLOWLINK_STARTED: u32 = 0x1;
pub const FOLLOWLINK_LOCKED: u32 = 0x2;
pub const FOLLOWLINK_CAR: u32 = 0x4;
pub const FOLLOWLINK_NEAR: u32 = 0x8;
pub const FOLLOWLINK_DONE: u32 = 0x10;
pub const FOLLOWLINK_RAIL: u32 = 0x20;

pub const RUNCLOSERF_RUN: u32 = 0x1;
pub const RUNCLOSERF_END_NEAR: u32 = 0x2;

pub const MOVETOCARF_RUN: u32 = 0x1;
pub const MOVETOCARF_TIMED: u32 = 0x2;
pub const MOVETOCARF_GIVE_UP: u32 = 0x4;

pub const STRAFEF_DISTANCE: u32 = 0x1;
pub const STRAFEF_RUN: u32 = 0x2;
pub const STRAFEF_CROUCH: u32 = 0x4;
pub const STRAFEF_LEFT: u32 = 0x8;
pub const STRAFEF_RIGHT: u32 = 0x10;
pub const STRAFEF_FRONT: u32 = 0x20;
pub const STRAFEF_BACK: u32 = 0x40;
pub const STRAFEF_TESTCOL: u32 = 0x80;
pub const STRAFEF_STANDUP: u32 = 0x100;

pub const JUMPF_LEFT: u32 = 0x1;
pub const JUMPF_RIGHT: u32 = 0x2;
pub const JUMPF_FRONT: u32 = 0x4;
pub const JUMPF_TESTCOL: u32 = 0x8;
pub const JUMPF_STANDUP: u32 = 0x10;
pub const JUMPF_DONE: u32 = 0x80;

pub const CORNERF_WATCH: u32 = 0x1;

// CornerFight states & flags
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

pub const CORNERFIGHTF_CROUCH: u32 = 0x1;
pub const CORNERFIGHTF_STRAFE: u32 = 0x2;
pub const CORNERFIGHTF_JUMP: u32 = 0x4;
pub const CORNERFIGHTF_STANDUP: u32 = 0x8;

// CrouchFight moves & flags
pub const CROUCHFIGHT_MOVE_RIGHT: u32 = 0;
pub const CROUCHFIGHT_MOVE_LEFT: u32 = 1;
pub const CROUCHFIGHT_MOVE_FRONT: u32 = 2;
pub const CROUCHFIGHT_MOVE_BACK: u32 = 3;
pub const CROUCHFIGHT_MOVE_NONE: u32 = 4;
pub const CROUCHFIGHTF_STANDUP: u32 = 0x2;
pub const CROUCHFIGHTF_GUARD: u32 = 0x4;
pub const CROUCHFIGHTF_STAND: u32 = 0x8;
pub const CROUCHFIGHTF_NOHOSTILE: u32 = 0x10;

// NormalFight states
pub const NORMALFIGHT_STATE_FINDWAY: i32 = 0;
pub const NORMALFIGHT_STATE_FIGHT: i32 = 1;
pub const NORMALFIGHT_STATE_LOST: i32 = 2;
pub const NORMALFIGHT_STATE_FINDWAY_LOST: i32 = 3;
pub const NORMALFIGHT_STATE_HEARD: i32 = 4;
pub const NORMALFIGHT_STATE_FINDWAY_HEARD: i32 = 5;
pub const NORMALFIGHT_STATE_TURN: i32 = 6;
pub const NORMALFIGHT_STATE_LOOK: i32 = 7;
pub const NORMALFIGHT_STATE_GIVE_UP: i32 = 8;
pub const NORMALFIGHT_STATE_FINDWAY_CLOSE: i32 = 9;
pub const NORMALFIGHT_STATE_WATCH: i32 = 10;
pub const NORMALFIGHT_STATE_WAIT_WEAPON: i32 = 11;

// BarricadeFight / FollowInRail / PoliceAction / Search / KickDriver / HostileCoverage / Car / PoliceCall states
pub const BARRICADEFIGHT_STATE_WAIT: i32 = 0;
pub const BARRICADEFIGHT_STATE_FIGHT: i32 = 1;

pub const FOLLOWINRAIL_STATE_WALK: i32 = 0x1;
pub const FOLLOWINRAIL_STATE_WALKED: i32 = 0x2;
pub const FOLLOWINRAIL_STATE_WATCH: i32 = 0x4;
pub const FOLLOWINRAIL_STATE_LOOK: i32 = 0x8;
pub const FOLLOWINRAIL_STATE_WAIT_STOP: i32 = 0x10;
pub const FOLLOWINRAIL_STATE_GET_OUT: i32 = 0x20;

pub const POLICEACTION_STATE_FINDWAY: i32 = 0;
pub const POLICEACTION_STATE_CHASE: i32 = 1;
pub const POLICEACTION_STATE_GOTO_LAST: i32 = 2;
pub const POLICEACTION_STATE_FINDWAY_LAST: i32 = 3;
pub const POLICEACTION_STATE_HEARD: i32 = 4;
pub const POLICEACTION_STATE_FINDWAY_HEARD: i32 = 5;
pub const POLICEACTION_STATE_TURN: i32 = 6;
pub const POLICEACTION_STATE_LOOK: i32 = 7;
pub const POLICEACTION_STATE_WAIT: i32 = 8;
pub const POLICEACTION_STATE_SEARCH: i32 = 9;
pub const POLICEACTION_STATE_ARREST_PLACE: i32 = 10;
pub const POLICEACTION_STATE_ARREST: i32 = 11;
pub const POLICEACTION_STATE_END: i32 = 12;
pub const POLICEACTION_MODE_ARREST: i32 = 0;
pub const POLICEACTION_MODE_FINE: i32 = 1;
pub const SOUND_POLICE_WHISTLE: u32 = 0xa3;

pub const SEARCH_STATE_FINDWAY: i32 = 0;
pub const SEARCH_STATE_WALK: i32 = 1;
pub const SEARCH_STATE_WALK2: i32 = 2;
pub const SEARCH_STATE_FINDWAY2: i32 = 3;
pub const SEARCH_STATE_LOOK: i32 = 4;

pub const KICKDRIVER_STATE_GOTO: i32 = 0;
pub const KICKDRIVER_STATE_KICKED: i32 = 1;
pub const KICKDRIVER_STATE_WAIT: i32 = 2;

pub const HOSTILECOVERAGE_STATE_NEW: i32 = 0;
pub const HOSTILECOVERAGE_STATE_POSE: i32 = 1;
pub const HOSTILECOVERAGE_STATE_POSE_TURNED: i32 = 2;
pub const HOSTILECOVERAGE_STATE_LOOK: i32 = 3;
pub const HOSTILECOVERAGE_STATE_WATCH: i32 = 4;

pub const CARJUMPF_ASKED: u32 = 0x1;
pub const CARSTOP_STATE_FINDWAY: i32 = 0;
pub const CARSTOP_STATE_WALK: i32 = 1;
pub const CARSTOP_STATE_KNOCK: i32 = 2;
pub const CARSTOP_STATE_DODGE: i32 = 3;
pub const CARAIM_STATE_FINDWAY: i32 = 0;
pub const CARAIM_STATE_WALK: i32 = 1;
pub const CARAIM_STATE_AIM: i32 = 2;

pub const POLICECALL_STATE_WALK: i32 = 0;
pub const POLICECALL_STATE_FACE: i32 = 1;
pub const POLICECALL_STATE_COME: i32 = 2;
pub const POLICECALL_STATE_DIAL: i32 = 3;
pub const POLICECALL_STATE_TALK: i32 = 4;
pub const POLICECALL_STATE_REPORT: i32 = 5;
pub const POLICECALL_STATE_HANGUP: i32 = 6;

pub const STRAFEDIR_MASK: u32 = 0xf;
pub const STRAFEDIR_CHOSEN: u32 = 0x10;
pub const STRAFEDIR_FRONT: u32 = 0;
pub const STRAFEDIR_FRONT_RIGHT: u32 = 1;
pub const STRAFEDIR_RIGHT: u32 = 2;
pub const STRAFEDIR_BACK_RIGHT: u32 = 3;
pub const STRAFEDIR_BACK: u32 = 4;
pub const STRAFEDIR_BACK_LEFT: u32 = 5;
pub const STRAFEDIR_LEFT: u32 = 6;
pub const STRAFEDIR_FRONT_LEFT: u32 = 7;

// Entity AI states, substates, flags, factions
pub const ENTITY_STATE_STOPPED: u32 = 10000;
pub const ENTITY_STATE_BLOCKED: u32 = 666;
pub const ENTITY_STATE_NONE: u32 = 666;
pub const ENTITY_STATE_SCRIPT: u32 = 0;
pub const ENTITY_STATE_1: u32 = 1;
pub const ENTITY_STATE_HOSTILE: u32 = 2;
pub const ENTITY_STATE_FIGHT: u32 = 3;
pub const ENTITY_STATE_PANIC: u32 = 4;
pub const ENTITY_STATE_POLICE: u32 = 6;

pub const ENTITY_SUB_SCRIPT: i32 = 0;
pub const ENTITY_SUB_HOSTILE_SEARCH: u32 = 0;
pub const ENTITY_SUB_PANIC_RUNAWAY: u32 = 0;
pub const ENTITY_SUB_PANIC_FREEZE: u32 = 1;
pub const ENTITY_SUB_FIGHT_DOGFIGHT: u32 = 0;
pub const ENTITY_SUB_FIGHT_GUARD_NOHOSTILE: u32 = 5;
pub const ENTITY_SUB_FIGHT_GUARD: u32 = 6;
pub const ENTITY_SUB_FIGHT_GUARD_STAND: u32 = 7;

pub const ENTITY_SUB_POLICE_IDLE: i32 = 0;
pub const ENTITY_SUB_POLICE_BARRICADE: i32 = 1;
pub const ENTITY_SUB_POLICE_FIGHT: i32 = 2;
pub const ENTITY_SUB_POLICE_FIRE: i32 = 3;
pub const ENTITY_SUB_POLICE_TO_CAR: i32 = 4;
pub const ENTITY_SUB_POLICE_GET_OUT: i32 = 5;
pub const ENTITY_SUB_POLICE_IN_CAR: i32 = 6;
pub const ENTITY_SUB_POLICE_ACTION: i32 = 7;
pub const ENTITY_SUB_POLICE_RIDE: i32 = 8;
pub const ENTITY_SUB_POLICE_CALL: i32 = 9;

pub const ENTITY_FACTION_FRIEND: u32 = 0;
pub const ENTITY_FACTION_DEFAULT: u32 = 1;
pub const ENTITY_FACTION_POLICE: u32 = 2;
pub const ENTITY_FACTION_3: u32 = 3;
pub const ENTITY_FACTION_MAFIOSO: u32 = 4;
pub const ENTITY_FACTION_5: u32 = 5;
pub const ENTITY_FACTION_ARMED_DRIVER: u32 = 6;

pub const ENTITYF_NORETURNFROMPANIC: u32 = 0x1;
pub const ENTITYF_NOSTATESWITCH: u32 = 0x2;

pub const AISTATEF_DISMISSED: u32 = 0x8;
pub const AISTATEF_IN_FIRE_AREA: u32 = 0x10;
pub const AISTATEF_IN_FIRE_LINE: u32 = 0x20;

// Entity events
pub const ENTITY_EVENT_ATTACKED: u32 = 0x0;
pub const ENTITY_EVENT_UNDER_ATTACK: u32 = 0x1;
pub const ENTITY_EVENT_HIT_ENEMY: u32 = 0x2;
pub const ENTITY_EVENT_SEE: u32 = 0x3;
pub const ENTITY_EVENT_LOST_SIGHT: u32 = 0x4;
pub const ENTITY_EVENT_HEAR_SHOT: u32 = 0x5;
pub const ENTITY_EVENT_HEAR_STEP: u32 = 0x6;
pub const ENTITY_EVENT_AVOID: u32 = 0x7;
pub const ENTITY_EVENT_STEP_AWAY: u32 = 0x8;
pub const ENTITY_EVENT_STRAFE: u32 = 0x9;
pub const ENTITY_EVENT_INIT: u32 = 0xa;
pub const ENTITY_EVENT_SNIFF: u32 = 0xb;
pub const ENTITY_EVENT_POLICE_LEAVE: u32 = 0xc;
pub const ENTITY_EVENT_POLICE_KILL: u32 = 0xd;
pub const ENTITY_EVENT_POLICE_ARREST: u32 = 0xe;
pub const ENTITY_EVENT_POLICE_GET_OUT: u32 = 0xf;
pub const ENTITY_EVENT_POLICE_TO_CAR: u32 = 0x10;
pub const ENTITY_EVENT_POLICE_NOCAR: u32 = 0x11;
pub const ENTITY_EVENT_POLICE_CALL: u32 = 0x12;
pub const ENTITY_EVENT_DISMISS: u32 = 0x13;
pub const ENTITY_EVENT_SPAWN_POLICE: u32 = 0x14;
pub const ENTITY_EVENT_THROWN_FROM_CAR: u32 = 0x15;
pub const ENTITY_EVENT_SEE_CORPSE: u32 = 0x16;
pub const ENTITY_EVENT_POLICE_PATROL: u32 = 0x17;
pub const ENTITY_EVENT_POLICE_RELEASE: u32 = 0x18;
pub const ENTITY_EVENT_IN_FIRE_LINE: u32 = 0x1b;

// Script program event IDs
pub const EVENT_USE_AB: u32 = 1;
pub const EVENT_ENEMY_TO_AI: u32 = 8;
pub const EVENT_ENEMY_TO_SCRIPT: u32 = 9;

// Log relations
pub const LOGREL_FRIEND: u32 = 0;
pub const LOGREL_ENEMY: u32 = 1;
pub const LOGREL_SUSPECT: u32 = 2;
pub const LOGREL_NEUTRAL: u32 = 3;

// Talkman flags
pub const SAYF_ONCE: u32 = 0x2;
pub const SAYF_RANDOM_DELAY: u32 = 0x4;
pub const SAYF_FORCE: u32 = 0x10;
pub const SAYF_FREE: u32 = 0x40;
pub const TALKF_ACTIVE: u32 = 0x1;
pub const TALKF_ONCE: u32 = 0x2;
pub const TALKF_SAID: u32 = 0x8;
pub const AITALK_SLOTS: usize = 4;

// Sensors & VisLogs
pub const SENSE_NUM_CONTACTS: usize = 8;
pub const SENSE_CON_NEW: i32 = 1;
pub const SENSE_CON_UPDATED: i32 = 2;
pub const ARENA_SOUND_STEP: u32 = 1;
pub const ARENA_SOUND_SHOT: u32 = 2;

pub const VISLOG_NONE: u32 = 666;
pub const VISLOG_ENTRIES: usize = 8;
pub const VISLOG_BONES: u32 = 6;

// Fight modes
pub const FIGHTMODE_NORMAL: usize = 0;
pub const FIGHTMODE_CROUCH: usize = 1;
pub const FIGHTMODE_CORNER: usize = 2;
pub const FIGHTMODE_NONE: usize = 5;
pub const FIGHTMODES: usize = 6;

// Path states
pub const AIPATH_END: u32 = 0;
pub const AIPATH_NORMAL: u32 = 1;
pub const AIPATH_SPECIAL: u32 = 2;
pub const AIPATH_BLOCKED: u32 = 3;
pub const AIPATH_FAILED: u32 = 4;

// Door states
pub const DOOR_STATE_CLOSED: u32 = 0;
pub const DOOR_STATE_OPENING: u32 = 1;
pub const DOOR_STATE_OPEN: u32 = 2;
pub const DOOR_STATE_CLOSING: u32 = 3;

// Police action flags & states
pub const POLICEACT_ENDED: u32 = 0;
pub const POLICEACT_F_NO_CAR: u32 = 0x1;
pub const POLICEACT_F_RESTART: u32 = 0x2;

// Animation IDs
pub const ANIM_BREATH01A: u32 = 1;
pub const ANIM_USKOK_LEFT_BACK: u32 = 0x62;
pub const ANIM_USKOK_RIGHT_FRONT: u32 = 0x64;
pub const ANIM_USKOK_BACK_RIGHT: u32 = 0x66;
pub const ANIM_USKOK_FRONT_LEFT: u32 = 0x68;

pub const CARUSABLE_WHEELS: u32 = 2;

// Static tables from jp_ai_entity.cpp
pub const HEARD_MIN_Y: f32 = -1.4;
pub const COS_FACING: f32 = 0.9848;
pub const COS_BEHIND: f32 = -0.96;
pub const FINE_DIST_SQ: f32 = 12.25;
pub const DIR8_INDICES_BEWARE: [u32; 8] = [2, 6, 3, 5, 1, 7, 0, 4];

pub const CORNERFIGHT_TABLE: [[f32; 8]; 5] = [
    [1.0, 0.8, 0.7, 0.0, 0.65, 1.0, 0.0, 0.25],
    [0.9, 1.0, 0.85, 0.05, 0.75, 0.9, 0.0, 0.5],
    [0.7, 0.7, 1.0, 1.0, 0.2, 0.5, 1.0, 1.5],
    [0.7, 1.0, 0.35, 0.75, 0.7, 0.45, 2.1, 1.0],
    [0.85, 0.75, 0.7, 0.9, 0.92, 1.0, 0.0, 1.0],
];

// Serialization safety caps
pub const MAX_SOURCE_CODE_BYTES: usize = 1024 * 1024;
pub const MAX_SERIALIZED_ITEMS: usize = 65536;

// ============================================================================
// Safe Math & Deterministic PRNG
// ============================================================================

#[inline]
pub fn sanitize_f32(v: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

#[inline]
pub fn safe_div(num: f32, den: f32) -> f32 {
    if !num.is_finite() || !den.is_finite() || den.abs() <= 1e-12 {
        0.0
    } else {
        let q = num / den;
        if q.is_finite() {
            q
        } else {
            0.0
        }
    }
}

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
    pub const WORLD_UP: Self = Self {
        x: 0.0,
        y: 1.0,
        z: 0.0,
    };
    pub const FORWARD: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 1.0,
    };

    #[inline]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    #[inline]
    pub fn scale(self, s: f32) -> Self {
        let s = sanitize_f32(s);
        Self::new(
            sanitize_f32(self.x * s),
            sanitize_f32(self.y * s),
            sanitize_f32(self.z * s),
        )
    }

    #[inline]
    pub fn dot(self, o: Self) -> f32 {
        sanitize_f32(self.x * o.x + self.y * o.y + self.z * o.z)
    }

    #[inline]
    pub fn cross(self, o: Self) -> Self {
        Self::new(
            sanitize_f32(self.y * o.z - self.z * o.y),
            sanitize_f32(self.z * o.x - self.x * o.z),
            sanitize_f32(self.x * o.y - self.y * o.x),
        )
    }

    #[inline]
    pub fn up_cross(self) -> Self {
        Self::WORLD_UP.cross(self)
    }

    #[inline]
    pub fn cross_up(self) -> Self {
        self.cross(Self::WORLD_UP)
    }

    #[inline]
    pub fn square(self) -> f32 {
        let sq = self.x * self.x + self.y * self.y + self.z * self.z;
        if sq.is_finite() && sq >= 0.0 {
            sq
        } else {
            0.0
        }
    }

    #[inline]
    pub fn magnitude(self) -> f32 {
        self.square().sqrt()
    }

    #[inline]
    pub fn normalize(self) -> Self {
        let len = self.magnitude();
        if len > 1e-6 {
            self.scale(1.0 / len)
        } else {
            Self::ZERO
        }
    }

    #[inline]
    pub fn angle_to(self, other: Self) -> f32 {
        let denom = self.magnitude() * other.magnitude();
        if denom <= 1e-6 {
            return 0.0;
        }
        let c = safe_div(self.dot(other), denom).clamp(-1.0, 1.0);
        c.acos()
    }

    #[inline]
    pub fn rotate_y(self, radians: f32) -> Self {
        let r = sanitize_f32(radians);
        let (s, c) = r.sin_cos();
        Self::new(
            sanitize_f32(self.x * c + self.z * s),
            sanitize_f32(self.y),
            sanitize_f32(-self.x * s + self.z * c),
        )
    }
}

impl Add for Vec3 {
    type Output = Self;

    #[inline]
    fn add(self, o: Self) -> Self {
        Self::new(
            sanitize_f32(self.x + o.x),
            sanitize_f32(self.y + o.y),
            sanitize_f32(self.z + o.z),
        )
    }
}

impl Sub for Vec3 {
    type Output = Self;

    #[inline]
    fn sub(self, o: Self) -> Self {
        Self::new(
            sanitize_f32(self.x - o.x),
            sanitize_f32(self.y - o.y),
            sanitize_f32(self.z - o.z),
        )
    }
}

impl Neg for Vec3 {
    type Output = Self;

    #[inline]
    fn neg(self) -> Self {
        Self::new(
            -sanitize_f32(self.x),
            -sanitize_f32(self.y),
            -sanitize_f32(self.z),
        )
    }
}

pub const DIR8_TABLE_N: [Vec3; 8] = [
    Vec3::new(0.0, 0.0, 1.0),
    Vec3::new(FRAC_1_SQRT_2, 0.0, FRAC_1_SQRT_2),
    Vec3::new(1.0, 0.0, 0.0),
    Vec3::new(FRAC_1_SQRT_2, 0.0, -FRAC_1_SQRT_2),
    Vec3::new(0.0, 0.0, -1.0),
    Vec3::new(-FRAC_1_SQRT_2, 0.0, -FRAC_1_SQRT_2),
    Vec3::new(-1.0, 0.0, 0.0),
    Vec3::new(-FRAC_1_SQRT_2, 0.0, FRAC_1_SQRT_2),
];

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    #[inline]
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    #[inline]
    pub fn square(self) -> f32 {
        let sq = self.x * self.x + self.y * self.y;
        if sq.is_finite() && sq >= 0.0 {
            sq
        } else {
            0.0
        }
    }

    #[inline]
    pub fn magnitude(self) -> f32 {
        self.square().sqrt()
    }

    #[inline]
    pub fn normalize(self) -> Self {
        let len = self.magnitude();
        if len > 1e-6 {
            Self::new(self.x / len, self.y / len)
        } else {
            Self::new(0.0, 0.0)
        }
    }

    #[inline]
    pub fn angle_to(self, other: Self) -> f32 {
        let a = self.normalize();
        let b = other.normalize();
        let dot = sanitize_f32(a.x * b.x + a.y * b.y).clamp(-1.0, 1.0);
        let cross = sanitize_f32(a.x * b.y - a.y * b.x);
        cross.atan2(dot)
    }

    #[inline]
    pub fn distance_to_line(self, origin: Self, dir: Self) -> f32 {
        let len = dir.magnitude();
        if len <= 1e-6 {
            return 0.0;
        }
        let dx = self.x - origin.x;
        let dy = self.y - origin.y;
        safe_div(dir.x * dy - dir.y * dx, len)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntityRng {
    state: u64,
}

impl Default for EntityRng {
    fn default() -> Self {
        Self {
            state: 0x517c_c1b7_2722_0a95,
        }
    }
}

impl EntityRng {
    pub const fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 {
                0x9e37_79b9_7f4a_7c15
            } else {
                seed
            },
        }
    }

    pub fn next_u32(&mut self) -> u32 {
        self.state = self
            .state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.state >> 32) as u32
    }

    pub fn rnd(&mut self, max: u32) -> u32 {
        if max == 0 {
            0
        } else {
            self.next_u32() % max
        }
    }
}

// ============================================================================
// Identifiers & Subsystems
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ActorId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct CornerId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct FrameId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CornerView {
    #[default]
    Left,
    Right,
    Crouch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FireAction {
    pub action: i32,
    pub time: u16,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ItemDef {
    pub id: u32,
    pub flags: u32,
    pub kind: i32,
    pub min_range: f32,
    pub best_range: f32,
    pub range: f32,
    pub accuracy: f32,
    pub fire: [FireAction; 6],
}

impl Default for ItemDef {
    fn default() -> Self {
        Self {
            id: GAMEITEM_NONE,
            flags: 0,
            kind: WEAPON_KIND_FISTS,
            min_range: 0.0,
            best_range: 1.5,
            range: 2.0,
            accuracy: 1.0,
            fire: [
                FireAction {
                    action: FIRE_ACTION_END,
                    time: 0,
                },
                FireAction {
                    action: FIRE_ACTION_END,
                    time: 0,
                },
                FireAction {
                    action: FIRE_ACTION_END,
                    time: 0,
                },
                FireAction {
                    action: FIRE_ACTION_END,
                    time: 0,
                },
                FireAction {
                    action: FIRE_ACTION_END,
                    time: 0,
                },
                FireAction {
                    action: FIRE_ACTION_END,
                    time: 0,
                },
            ],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GameItem {
    pub id: u32,
    pub clip_out: u16,
    pub ammo_loaded: i32,
    pub ammo_spare: i32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Inventory {
    pub right_hand: GameItem,
    pub items: Vec<GameItem>,
    pub can_have_big_weapon: bool,
    pub item_table: HashMap<u32, ItemDef>,
}

impl Inventory {
    pub fn new() -> Self {
        let mut item_table = HashMap::new();
        item_table.insert(GAMEITEM_NONE, ItemDef::default());
        Self {
            right_hand: GameItem::default(),
            items: Vec::new(),
            can_have_big_weapon: true,
            item_table,
        }
    }

    pub fn register_item_def(&mut self, def: ItemDef) {
        self.item_table.insert(def.id, def);
    }

    pub fn get_item_def(&self, id: u32) -> ItemDef {
        self.item_table.get(&id).cloned().unwrap_or_default()
    }

    pub fn get_weapon_in_right_hand(&self) -> ItemDef {
        self.get_item_def(self.right_hand.id)
    }

    pub fn get_ammo(&self) -> (u32, i32) {
        (
            self.right_hand.ammo_loaded.max(0) as u32,
            self.right_hand.ammo_spare.max(0),
        )
    }

    pub fn get_ammo_by_id(&self, id: u32) -> (u32, i32) {
        if self.right_hand.id == id {
            return self.get_ammo();
        }
        if let Some(it) = self.items.iter().find(|i| i.id == id) {
            return (it.ammo_loaded.max(0) as u32, it.ammo_spare.max(0));
        }
        (0, 0)
    }

    pub fn have_items(&self, flag_mask: u32) -> Vec<GameItem> {
        let mut out = Vec::new();
        if self.right_hand.id != 0 {
            let def = self.get_item_def(self.right_hand.id);
            if (def.flags & flag_mask) != 0 {
                out.push(self.right_hand);
            }
        }
        for item in &self.items {
            let def = self.get_item_def(item.id);
            if (def.flags & flag_mask) != 0 {
                out.push(*item);
            }
        }
        out
    }

    pub fn select_by_id(&mut self, id: u32) -> (bool, Vec<GameItem>) {
        if self.right_hand.id == id {
            return (true, Vec::new());
        }
        if let Some(pos) = self.items.iter().position(|it| it.id == id) {
            let picked = self.items.remove(pos);
            let mut dropped = Vec::new();
            if self.right_hand.id != 0 {
                let prev = self.right_hand;
                if self.items.len() < 8 {
                    self.items.push(prev);
                } else {
                    dropped.push(prev);
                }
            }
            self.right_hand = picked;
            return (true, dropped);
        }
        (false, Vec::new())
    }

    pub fn holster(&mut self) -> Vec<GameItem> {
        let mut dropped = Vec::new();
        if self.right_hand.id != 0 {
            let prev = self.right_hand;
            self.right_hand = GameItem::default();
            if self.items.len() < 8 {
                self.items.push(prev);
            } else {
                dropped.push(prev);
            }
        }
        dropped
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AiBlob {
    pub pos: Vec3,
    pub dir: Vec3,
    pub time: u32,
    pub flags: u32,
    pub actor: Option<ActorId>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiBlobLog {
    pub blobs: [Option<AiBlob>; 16],
    pub last: i32,
}

impl Default for AiBlobLog {
    fn default() -> Self {
        Self {
            blobs: [None; 16],
            last: -1,
        }
    }
}

impl AiBlobLog {
    pub fn clear(&mut self) {
        self.blobs = [None; 16];
        self.last = -1;
    }

    pub fn push(&mut self, blob: AiBlob) {
        let next = self.last.wrapping_add(1).rem_euclid(16);
        self.last = next;
        self.blobs[next as usize] = Some(blob);
    }

    pub fn get_blob(&self, back: usize) -> Option<AiBlob> {
        if self.last < 0 || back >= 16 {
            return None;
        }
        let idx = self.last.wrapping_sub(back as i32).rem_euclid(16) as usize;
        self.blobs[idx]
    }
}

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

    pub fn tick(&mut self, dt: u32) {
        if self.time > 0 {
            if self.time <= dt {
                self.value = sanitize_f32(self.value + (self.time as f32) * self.rate);
                self.time = 0;
            } else {
                self.value = sanitize_f32(self.value + (dt as f32) * self.rate);
                self.time = self.time.saturating_sub(dt);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AiVisualContact {
    pub first_time: u32,
    pub time: u32,
    pub state: i32,
    pub act: Option<ActorId>,
    pub level: f32,
    pub level_change: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AiSoundContact {
    pub pos: Vec3,
    pub time: u32,
    pub id: u32,
    pub act: Option<ActorId>,
    pub level: f32,
    pub level_change: f32,
}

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

#[derive(Debug, Clone, PartialEq, Default)]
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

impl AiSensors {
    pub fn destroy(&mut self) {
        self.visual = [AiVisualContact::default(); SENSE_NUM_CONTACTS];
        self.sound = [AiSoundContact::default(); SENSE_NUM_CONTACTS];
        self.smell = [AiSmellContact::default(); SENSE_NUM_CONTACTS];
        self.visual_min = 0.0;
        self.sound_min = 0.0;
        self.smell_min = 0.0;
        self.visual_max = 0.0;
        self.sound_max = 0.0;
        self.smell_max = 0.0;
        self.visual_min_i = 0;
        self.sound_min_i = 0;
        self.smell_min_i = 0;
        self.visual_max_i = 0;
        self.sound_max_i = 0;
        self.smell_max_i = 0;
    }

    pub fn has_visual_con(&self, act: ActorId) -> Option<usize> {
        self.visual
            .iter()
            .position(|c| c.act == Some(act) && c.state != 0)
    }

    pub fn has_sound_con(&self, act: ActorId, id: u32, any_id: bool) -> Option<usize> {
        if any_id {
            self.sound
                .iter()
                .position(|c| c.act == Some(act) && c.id != 0)
        } else {
            self.sound
                .iter()
                .position(|c| c.act == Some(act) && c.id == id)
        }
    }

    pub fn has_smell_con(&self, act: ActorId) -> Option<usize> {
        self.smell
            .iter()
            .position(|c| c.act == Some(act) && c.state != 0)
    }

    pub fn cancel_visual_con(&mut self, act: ActorId) {
        if let Some(i) = self.has_visual_con(act) {
            self.visual[i].state = 0;
            self.visual[i].level = 0.0;
            self.recompute_visual_bounds();
        }
    }

    pub fn cancel_sound_con(&mut self, act: ActorId, id: u32) {
        if let Some(i) = self.has_sound_con(act, id, false) {
            self.sound[i].id = 0;
            self.sound[i].level = 0.0;
            self.recompute_sound_bounds();
        }
    }

    pub fn cancel_smell_con(&mut self, act: ActorId) {
        if let Some(i) = self.has_smell_con(act) {
            self.smell[i].state = 0;
            self.smell[i].blob = None;
            self.smell[i].level = 0.0;
            self.recompute_smell_bounds();
        }
    }

    pub fn new_visual_con(&mut self, mut con: AiVisualContact) {
        let Some(act) = con.act else { return };
        con.level = sanitize_f32(con.level);
        if let Some(i) = self.has_visual_con(act) {
            let change = con.level - self.visual[i].level;
            self.visual[i].level = con.level;
            self.visual[i].level_change = (self.visual[i].level_change * 3.0 + change) * 0.25;
            self.visual[i].time = con.time;
            self.visual[i].state = SENSE_CON_UPDATED;
        } else if self.visual_min < con.level {
            con.state = SENSE_CON_NEW;
            con.first_time = con.time;
            con.level_change = 0.0;
            let idx = self.visual_min_i.min(SENSE_NUM_CONTACTS - 1);
            self.visual[idx] = con;
        }
        self.recompute_visual_bounds();
    }

    pub fn new_sound_con(&mut self, mut con: AiSoundContact) {
        let Some(act) = con.act else { return };
        con.level = sanitize_f32(con.level);
        if let Some(i) = self.has_sound_con(act, con.id, false) {
            let change = con.level - self.sound[i].level;
            self.sound[i].level = con.level;
            self.sound[i].level_change = (self.sound[i].level_change * 3.0 + change) * 0.25;
            self.sound[i].time = con.time;
            self.sound[i].pos = con.pos;
        } else if self.sound_min < con.level {
            con.level_change = 0.0;
            let idx = self.sound_min_i.min(SENSE_NUM_CONTACTS - 1);
            self.sound[idx] = con;
        }
        self.recompute_sound_bounds();
    }

    pub fn new_smell_con(&mut self, mut con: AiSmellContact) {
        let Some(act) = con.act else { return };
        con.level = sanitize_f32(con.level);
        if let Some(i) = self.has_smell_con(act) {
            let change = con.level - self.smell[i].level;
            self.smell[i].level_change = (self.smell[i].level_change * 3.0 + change) * 0.25;
            self.smell[i].time = con.time;
            self.smell[i].blob = con.blob;
        } else {
            con.first_time = con.time;
            con.level_change = 0.0;
            let idx = self.smell_min_i.min(SENSE_NUM_CONTACTS - 1);
            self.smell[idx] = con;
        }
        self.recompute_smell_bounds();
    }

    pub fn is_visible(&self, act: ActorId, zrak: f32) -> bool {
        if let Some(i) = self.has_visual_con(act) {
            self.visual[i].level > 1.05 - sanitize_f32(zrak)
        } else {
            false
        }
    }

    pub fn is_hearable(
        &mut self,
        act: ActorId,
        id: u32,
        any_id: bool,
        sluch: f32,
        now: u32,
    ) -> bool {
        if let Some(i) = self.has_sound_con(act, id, any_id) {
            if self.sound[i].time.saturating_add(4000) < now {
                let sid = self.sound[i].id;
                self.cancel_sound_con(act, sid);
                return false;
            }
            return 1.05 - sanitize_f32(sluch) < self.sound[i].level;
        }
        false
    }

    pub fn hear(&self, act: ActorId, id: u32, sluch: f32) -> Option<(Vec3, u32)> {
        if let Some(i) = self.has_sound_con(act, id, false) {
            if 1.0 - sanitize_f32(sluch) < self.sound[i].level {
                return Some((self.sound[i].pos, self.sound[i].time));
            }
        }
        None
    }

    pub fn sniff(
        &self,
        act: ActorId,
        zrak: f32,
        script_flags: u32,
        now: u32,
        world: &dyn AiWorldContext,
    ) -> Option<(Vec3, Vec3, u32, u32)> {
        if (script_flags & ESCRIPTF_PODVADIM_JAK) != 0 {
            let pos = world.actor_world_pos(act).unwrap_or(Vec3::ZERO);
            let dir = world.actor_world_dir(act).unwrap_or(Vec3::FORWARD);
            return Some((pos, dir, now, 0));
        }
        if let Some(i) = self.has_smell_con(act) {
            if 1.0 - sanitize_f32(zrak) < self.smell[i].level {
                if let Some(blob) = self.smell[i].blob {
                    return Some((blob.pos, blob.dir, blob.time, blob.flags));
                }
            }
        }
        None
    }

    pub fn is_heard_shooting(&self, now: u32, window: u32) -> bool {
        self.sound
            .iter()
            .any(|s| s.id == ARENA_SOUND_SHOT && now.saturating_sub(s.time) <= window)
    }

    fn recompute_visual_bounds(&mut self) {
        self.visual_min = 1.0;
        self.visual_max = 0.0;
        self.visual_min_i = 0;
        self.visual_max_i = 0;
        for (j, c) in self.visual.iter().enumerate() {
            let lvl = if c.state != 0 {
                sanitize_f32(c.level)
            } else {
                0.0
            };
            if lvl <= self.visual_min {
                self.visual_min = lvl;
                self.visual_min_i = j;
            }
            if lvl >= self.visual_max {
                self.visual_max = lvl;
                self.visual_max_i = j;
            }
        }
    }

    fn recompute_sound_bounds(&mut self) {
        self.sound_min = 1.0;
        self.sound_max = 0.0;
        self.sound_min_i = 0;
        self.sound_max_i = 0;
        for (j, c) in self.sound.iter().enumerate() {
            let lvl = if c.id != 0 {
                sanitize_f32(c.level)
            } else {
                0.0
            };
            if lvl <= self.sound_min {
                self.sound_min = lvl;
                self.sound_min_i = j;
            }
            if lvl >= self.sound_max {
                self.sound_max = lvl;
                self.sound_max_i = j;
            }
        }
    }

    fn recompute_smell_bounds(&mut self) {
        self.smell_min = 1.0;
        self.smell_max = 0.0;
        self.smell_min_i = 0;
        self.smell_max_i = 0;
        for (j, c) in self.smell.iter().enumerate() {
            let lvl = if c.state != 0 {
                sanitize_f32(c.level)
            } else {
                0.0
            };
            if lvl <= self.smell_min {
                self.smell_min = lvl;
                self.smell_min_i = j;
            }
            if lvl >= self.smell_max {
                self.smell_max = lvl;
                self.smell_max_i = j;
            }
        }
    }
}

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
            distance: VISLOG_NONE as f32,
            visible_bits: 0,
            bone: VISLOG_BONES - 1,
            actor: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiVisLogs {
    pub entries: [AiVisEntry; VISLOG_ENTRIES],
    pub tick_time: u32,
    pub corpse_time: u32,
    pub locked_entry: u32,
}

impl Default for AiVisLogs {
    fn default() -> Self {
        Self {
            entries: [AiVisEntry::default(); VISLOG_ENTRIES],
            tick_time: 0,
            corpse_time: 0,
            locked_entry: VISLOG_NONE,
        }
    }
}

impl AiVisLogs {
    pub fn init(&mut self) {
        self.entries = [AiVisEntry::default(); VISLOG_ENTRIES];
        self.locked_entry = VISLOG_NONE;
        self.tick_time = 0;
        self.corpse_time = 0;
    }

    pub fn del_entity(&mut self, act: ActorId, unlock: bool) {
        for e in &mut self.entries {
            if e.actor == Some(act) {
                *e = AiVisEntry::default();
                if unlock {
                    self.locked_entry = VISLOG_NONE;
                }
                return;
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AiCharacterLog {
    pub character: ActorId,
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

#[derive(Debug, Clone, PartialEq, Default)]
pub struct AiLogs {
    pub entries: Vec<AiCharacterLog>,
}

impl AiLogs {
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn get_log(&self, act: ActorId) -> Option<&AiCharacterLog> {
        self.entries.iter().find(|e| e.character == act)
    }

    pub fn get_log_mut(&mut self, act: ActorId) -> Option<&mut AiCharacterLog> {
        self.entries.iter_mut().find(|e| e.character == act)
    }

    pub fn has_log(&self, act: ActorId) -> Option<u32> {
        self.get_log(act).map(|e| e.relation)
    }

    pub fn destroy(&mut self, act: ActorId) {
        self.entries.retain(|e| e.character != act);
    }

    pub fn loose_distant(&mut self) {
        for e in &mut self.entries {
            if e.encounters != VISLOG_NONE {
                e.contact_end = 0;
            }
        }
    }

    pub fn event(&mut self, act: ActorId, id: u32, damage: Option<f32>, now: u32) {
        if let Some(log) = self.get_log_mut(act) {
            log.event_time = now;
            match id {
                ENTITY_EVENT_ATTACKED => {
                    let d = sanitize_f32(damage.unwrap_or(0.0));
                    log.damage_taken = sanitize_f32(log.damage_taken + d);
                    log.relation = LOGREL_ENEMY;
                    log.anger = sanitize_f32(log.anger + d * 0.05);
                }
                ENTITY_EVENT_HIT_ENEMY => {
                    let d = sanitize_f32(damage.unwrap_or(0.0));
                    log.damage_dealt = sanitize_f32(log.damage_dealt + d);
                }
                ENTITY_EVENT_SEE => {
                    log.seen_time = now;
                }
                ENTITY_EVENT_HEAR_SHOT => {
                    log.heard_time = now;
                    log.shot_time = now;
                }
                ENTITY_EVENT_HEAR_STEP => {
                    log.heard_time = now;
                }
                ENTITY_EVENT_SNIFF => {
                    log.smelled_time = now;
                }
                ENTITY_EVENT_AVOID => {
                    log.provocation = sanitize_f32(log.provocation + 5.0);
                }
                _ => {}
            }
        }
    }

    pub fn get_max_angry_character(&self) -> Option<&AiCharacterLog> {
        let mut best: Option<&AiCharacterLog> = None;
        let mut best_val = 0.0f32;
        for log in &self.entries {
            if log.encounters == VISLOG_NONE {
                continue;
            }
            let v = sanitize_f32(log.anger);
            if v > best_val {
                best_val = v;
                best = Some(log);
            }
        }
        best
    }

    pub fn get_max_fear_character(&self) -> Option<&AiCharacterLog> {
        let mut best: Option<&AiCharacterLog> = None;
        let mut best_val = 0.0f32;
        for log in &self.entries {
            if log.encounters == VISLOG_NONE {
                continue;
            }
            let v = sanitize_f32(log.fear);
            if v > best_val {
                best_val = v;
                best = Some(log);
            }
        }
        best
    }

    pub fn get_max_death_character(&self) -> Option<&AiCharacterLog> {
        let mut best: Option<&AiCharacterLog> = None;
        let mut best_val = 0.0f32;
        for log in &self.entries {
            if log.encounters != VISLOG_NONE {
                continue;
            }
            let v = sanitize_f32(log.ohrozeni);
            if v > best_val {
                best_val = v;
                best = Some(log);
            }
        }
        best
    }

    pub fn get_max_ohrozeni(&self) -> f32 {
        let mut best = 0.0f32;
        for log in &self.entries {
            if log.encounters != VISLOG_NONE {
                let v = sanitize_f32(log.ohrozeni);
                if v > best {
                    best = v;
                }
            }
        }
        best
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AiCharacter {
    pub intelligence_bonus: f32,
    pub morale_bonus: f32,
    pub aggresivity_bonus: f32,
    pub sight_bonus: f32,
    pub hearing_bonus: f32,
}

impl AiCharacter {
    pub fn get_zrak(&self, properties: &[f32; HUMAN_PROPERTY_COUNT]) -> f32 {
        sanitize_f32(properties[HUMAN_PROPERTY_SIGHT] + self.sight_bonus).clamp(0.0, 1.0)
    }

    pub fn get_sluch(&self, properties: &[f32; HUMAN_PROPERTY_COUNT]) -> f32 {
        sanitize_f32(properties[HUMAN_PROPERTY_HEARING] + self.hearing_bonus).clamp(0.0, 1.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AiCornerHideInfo {
    pub pos: Vec3,
    pub dir: Vec3,
    pub corner: Option<CornerId>,
    pub side: u32,
    pub distance: f32,
}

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
            cycle: 0,
            next_time: 0,
            enemy: None,
        }
    }
}

impl AiFightModes {
    pub fn set_enemy(&mut self, act: Option<ActorId>) {
        self.enemy = act;
    }

    pub fn get_enemy(&self) -> Option<ActorId> {
        self.enemy
    }

    pub fn invalidate(&mut self) {
        self.enemy = None;
        self.mode = FIGHTMODE_NONE;
    }

    pub fn get_hit_stat(&self, mode: usize) -> f32 {
        if mode < FIGHTMODES {
            sanitize_f32(self.modes[mode].hit_stat)
        } else {
            0.0
        }
    }

    pub fn preffer_mode(&mut self, mode: usize, amount: f32, now: u32) {
        if mode < FIGHTMODES {
            self.modes[mode].preffer = sanitize_f32(self.modes[mode].preffer + amount);
            self.modes[mode].preffer_time = now;
        }
    }

    pub fn finish_mode(&mut self, now: u32) {
        if self.mode < FIGHTMODES {
            self.modes[self.mode].last_time = now;
            self.modes[self.mode].finish_requested = false;
        }
        self.prev_mode = self.mode;
        self.mode = FIGHTMODE_NONE;
    }

    pub fn request_finish_mode(&mut self, mode: usize) {
        if mode < FIGHTMODES {
            self.modes[mode].finish_requested = true;
        }
    }

    pub fn mode_must_finish(&mut self, mode: usize) -> bool {
        if mode < FIGHTMODES && self.modes[mode].finish_requested {
            self.modes[mode].finish_requested = false;
            return true;
        }
        false
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AiTalkSlot {
    pub flags: u32,
    pub speech_type: u32,
    pub last_sound: u32,
    pub delay: u32,
    pub delay_range: u32,
    pub last_time: u32,
    pub next_time: u32,
    pub probability: u32,
    pub priority: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiTalkman {
    pub enabled: bool,
    pub slots: [AiTalkSlot; AITALK_SLOTS],
}

impl Default for AiTalkman {
    fn default() -> Self {
        Self {
            enabled: true,
            slots: [AiTalkSlot::default(); AITALK_SLOTS],
        }
    }
}

impl AiTalkman {
    #[allow(clippy::too_many_arguments)]
    pub fn say(
        &mut self,
        speech_type: u32,
        delay: u32,
        delay_range: u32,
        first_delay: u32,
        first_delay_range: u32,
        probability: u32,
        flags: u32,
        now: u32,
        rng: &mut EntityRng,
    ) {
        if !self.enabled {
            return;
        }
        let mut chosen = None;
        for (i, slot) in self.slots.iter().enumerate() {
            if slot.speech_type == speech_type
                && ((flags & SAYF_FORCE) != 0
                    || ((flags & SAYF_FREE) != 0 && (slot.flags & TALKF_ACTIVE) == 0)
                    || (slot.flags & TALKF_ACTIVE) != 0)
            {
                chosen = Some(i);
                break;
            }
        }
        let idx = chosen.or_else(|| {
            self.slots
                .iter()
                .position(|s| (s.flags & TALKF_ACTIVE) == 0)
        });
        if let Some(i) = idx {
            let extra = if (flags & SAYF_RANDOM_DELAY) != 0 {
                rng.rnd(first_delay_range.saturating_add(1))
                    .saturating_add(first_delay_range.saturating_mul(2))
            } else {
                rng.rnd(first_delay_range.saturating_add(1))
            };
            self.slots[i] = AiTalkSlot {
                flags: TALKF_ACTIVE
                    | TALKF_SAID
                    | if (flags & SAYF_ONCE) != 0 {
                        TALKF_ONCE
                    } else {
                        0
                    },
                speech_type,
                last_sound: self.slots[i].last_sound,
                delay,
                delay_range,
                last_time: now,
                next_time: now.saturating_add(first_delay).saturating_add(extra),
                probability,
                priority: 50,
            };
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AiSpaceCoverage {
    pub pos: Vec3,
    pub coverage: [f32; 8],
    pub preffer: [f32; 8],
    pub next_time: u32,
    pub space: u32,
    pub threshold: f32,
    pub dir: u32,
}

impl AiSpaceCoverage {
    pub fn compute(&mut self, pos: Vec3) {
        self.pos = pos;
        self.coverage = [0.0; 8];
        self.preffer = [0.0; 8];
        self.space = 0xff;
        self.dir = 666;
    }

    pub fn preffer(&mut self, dir: Vec3, amount: f32, add: bool) {
        let nd = dir.normalize();
        let amount = sanitize_f32(amount);
        for (i, d8) in DIR8_TABLE_N.iter().enumerate() {
            let dot = nd.dot(*d8);
            if dot > 0.0 {
                if add {
                    self.preffer[i] = sanitize_f32(self.preffer[i] + dot * amount);
                } else {
                    self.preffer[i] = sanitize_f32(dot * amount);
                }
            }
        }
    }

    pub fn tick(&mut self, pos: Vec3, dir: Vec3, now: u32) {
        self.pos = pos;
        let nd = dir.normalize();
        for (i, d8) in DIR8_TABLE_N.iter().enumerate() {
            let dot = nd.dot(*d8);
            if dot > 0.7 {
                self.coverage[i] = sanitize_f32(self.coverage[i] - 0.1).max(0.0);
            } else {
                self.coverage[i] = sanitize_f32(self.coverage[i] + 0.05 + self.preffer[i] * 0.1);
            }
        }
        self.next_time = now;
    }

    pub fn get_look(&self) -> (u32, Vec3) {
        let mut best_i = 0usize;
        let mut best_val = f32::NEG_INFINITY;
        for (i, &c) in self.coverage.iter().enumerate() {
            let v = sanitize_f32(c + self.preffer[i]);
            if v.total_cmp(&best_val).is_gt() {
                best_val = v;
                best_i = i;
            }
        }
        (best_i as u32, DIR8_TABLE_N[best_i])
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AiGhostActor {
    pub pos: Vec3,
    pub time: u32,
    pub radius_sq: f32,
    pub act: ActorId,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct AiGhost {
    pub actors: Vec<AiGhostActor>,
    pub changed: bool,
}

impl AiGhost {
    pub fn reset(&mut self) {
        self.actors.clear();
        self.changed = true;
    }

    pub fn invalidate(&mut self, act: ActorId) {
        let prev = self.actors.len();
        self.actors.retain(|a| a.act != act);
        if self.actors.len() != prev {
            self.changed = true;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AiSubstateLock {
    pub state: u32,
    pub substate: u32,
    pub time: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BlockedCon {
    pub node: u32,
    pub conn: u32,
    pub time: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AiFireArea {
    pub pos: Vec3,
    pub dir: Vec3,
    pub range: f32,
    pub cos_near: f32,
    pub cos_far: f32,
    pub cos_dot: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct UsingObject {
    pub pos: Vec3,
    pub radius_sq: f32,
    pub flags: u32,
    pub actor: Option<ActorId>,
    pub item: GameItem,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct AiPathSpecial {
    pub pos: Vec3,
    pub radius: f32,
    pub name: String,
    pub actor: Option<ActorId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AiPathNode {
    pub web_node: u32,
    pub pos: Vec3,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct AiPath {
    pub state: u32,
    pub nodes: Vec<AiPathNode>,
    pub current_idx: usize,
    pub target: Vec3,
    pub reach_sq: f32,
    pub stuck_count: u32,
    pub spec_nodes_count: usize,
    pub blocked: BlockedCon,
    pub special: Option<AiPathSpecial>,
}

impl AiPath {
    pub fn from_destination(dest: Vec3) -> Self {
        Self {
            state: AIPATH_NORMAL,
            nodes: vec![AiPathNode {
                web_node: 0,
                pos: dest,
            }],
            current_idx: 0,
            target: dest,
            reach_sq: 0.25,
            stuck_count: 0,
            spec_nodes_count: 0,
            blocked: BlockedCon::default(),
            special: None,
        }
    }

    pub fn is_blocked(&self) -> bool {
        self.state == AIPATH_BLOCKED
    }

    pub fn is_failed(&self) -> bool {
        self.state == AIPATH_FAILED
    }

    pub fn has_blocked_con(&self) -> bool {
        self.blocked.time > 0
    }

    pub fn is_last_normal_waypoint(&self) -> bool {
        self.current_idx + 1 >= self.nodes.len()
    }

    pub fn get_node_pos(&self) -> Vec3 {
        self.nodes
            .get(self.current_idx)
            .map(|n| n.pos)
            .unwrap_or(self.target)
    }

    pub fn get_destination(&self) -> Option<Vec3> {
        self.nodes.last().map(|n| n.pos)
    }

    pub fn get_next_normal_waypoint(&mut self, from: Vec3) {
        if self.nodes.is_empty() || self.current_idx >= self.nodes.len() {
            self.state = AIPATH_END;
            return;
        }
        if self.current_idx + 1 < self.nodes.len() {
            self.current_idx += 1;
            self.target = self.nodes[self.current_idx].pos;
            self.state = AIPATH_NORMAL;
        } else if self.nodes[self.current_idx].pos.sub(from).square() <= self.reach_sq.max(0.09) {
            self.state = AIPATH_END;
        } else {
            self.target = self.nodes[self.current_idx].pos;
            self.state = AIPATH_NORMAL;
        }
    }

    pub fn get_next_spec_waypoint(&mut self) {
        if self.spec_nodes_count > 0 {
            self.spec_nodes_count -= 1;
            if self.spec_nodes_count == 0 {
                self.state = AIPATH_END;
            }
        } else {
            self.state = AIPATH_END;
        }
    }

    pub fn update_spec(&mut self, _pos: Vec3) -> u32 {
        if self.spec_nodes_count > 0 {
            self.state = AIPATH_SPECIAL;
            2
        } else if !self.nodes.is_empty() && self.current_idx < self.nodes.len() {
            self.state = AIPATH_NORMAL;
            1
        } else {
            0
        }
    }

    pub fn tick_towards(
        &mut self,
        entity_pos: &mut Vec3,
        entity_dir: &mut Vec3,
        dt: u32,
        run: bool,
    ) {
        if self.state != AIPATH_NORMAL && self.state != AIPATH_SPECIAL {
            return;
        }
        let delta = self.target.sub(*entity_pos);
        let flat = Vec3::new(delta.x, 0.0, delta.z);
        let dist = flat.magnitude();
        let speed = if run { 4.5 } else { 1.8 };
        let step = speed * (dt as f32 / 1000.0);
        if dist <= step.max(0.15) {
            *entity_pos = self.target;
            if self.current_idx + 1 < self.nodes.len() {
                self.current_idx += 1;
                self.target = self.nodes[self.current_idx].pos;
            } else {
                self.state = AIPATH_END;
            }
        } else if dist > 1e-6 {
            let dir = flat.scale(1.0 / dist);
            *entity_dir = dir;
            *entity_pos = entity_pos.add(dir.scale(step));
        }
    }
}

// ============================================================================
// Script Instructions & Parameters (for DecompileCommand and isFakeScript)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ScriptOperand {
    pub reg: i32,
    pub value: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ScriptParam {
    None,
    Text(String),
    Int1(i32),
    Int2(i32, i32),
    Int3(i32, i32, i32),
    Float1(f32),
    IntFloat(i32, f32),
    Vec3(Vec3),
    Move {
        node: ScriptOperand,
        run: bool,
    },
    PlayAnim {
        anim: String,
        result_reg: i32,
        simple: bool,
    },
    Talk {
        reg: i32,
        speech: u32,
        kind: u32,
    },
    UseCar {
        reg: i32,
        seat: i32,
    },
    CompareOwner {
        reg: i32,
        value_same: i32,
        value_other: i32,
    },
    CarHunt {
        car_reg: i32,
        target_reg: i32,
        how: u32,
        time: u32,
        factor: u32,
        result_reg: i32,
    },
    CarEscape {
        car_reg: i32,
        target_reg: i32,
        frame_reg: i32,
        stop: i32,
        speed: f32,
        dist: f32,
        factor: f32,
    },
    CarMoveTo {
        car_reg: i32,
        frame_reg: i32,
        back: i32,
        stop: i32,
        flags: u32,
    },
    ActionFollow {
        reg: i32,
        flags: u32,
        frame_reg: i32,
        dist: f32,
    },
    Runaway {
        value: i32,
        flags: u32,
        distance: f32,
    },
    RunCloserTo {
        reg: u32,
        value1: f32,
        value2: f32,
    },
    MoveToFrame {
        reg: u32,
        flags: u32,
        value: f32,
    },
    EntityState {
        state: i32,
        substate: i32,
        lock: i32,
        time: f32,
    },
    Watch {
        watcher_reg: u32,
        target_reg: u32,
        result_reg: u32,
        threshold: f32,
        range: f32,
    },
    GroupAddCar {
        group_reg: u32,
        actor_reg: u32,
        factor: u32,
    },
    Goto {
        label: String,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScriptInstruction {
    pub command: u32,
    pub param: ScriptParam,
}

// ============================================================================
// AI Action Parameters & Action Manager
// ============================================================================

#[derive(Debug, Clone, PartialEq)]
pub struct AiMoveParams {
    pub pos: Vec3,
    pub mode: u32,
    pub way_mode: u32,
    pub flags: u32,
    pub dist: f32,
    pub path: Option<AiPath>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiFollowParams {
    pub target: ActorId,
    pub dist: f32,
    pub flags: u32,
    pub way_mode: u32,
    pub path: Option<AiPath>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiFireParams {
    pub dist: f32,
    pub flags: u32,
    pub target: ActorId,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiFollowLinkParams {
    pub human: ActorId,
    pub rail: Option<ActorId>,
    pub way_mode: u32,
    pub flags: u32,
    pub dist_sq: f32,
    pub path: Option<AiPath>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiRunawayDistParams {
    pub actor: ActorId,
    pub dist: f32,
    pub way_mode: u32,
    pub last_shock: u32,
    pub look_wait: u32,
    pub timer: u32,
    pub path: Option<AiPath>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiSideLookParams {
    pub pos: Vec3,
    pub unknown_c: f32,
    pub duration: u32,
    pub state: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiBackLookParams {
    pub pos: Vec3,
    pub dir: Vec3,
    pub state: u32,
    pub duration: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiRunCloserToParams {
    pub pos: Vec3,
    pub actor: ActorId,
    pub dist_sq: f32,
    pub end_dist_sq: f32,
    pub way_mode: u32,
    pub flags: u32,
    pub path: Option<AiPath>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiMoveToCarParams {
    pub pos: Vec3,
    pub dist_sq: f32,
    pub end_dist_sq: f32,
    pub seat: i32,
    pub way_mode: u32,
    pub flags: u32,
    pub car: ActorId,
    pub path: Option<AiPath>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiStepAwayParams {
    pub pos: Vec3,
    pub state: u32,
    pub actor: ActorId,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiStrafeParams {
    pub pos: Vec3,
    pub radius_sq: f32,
    pub flags: u32,
    pub time: u32,
    pub duration: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiCornerTakePosParams {
    pub info: AiCornerHideInfo,
    pub target_pos: Vec3,
    pub time: u32,
    pub state: u32,
    pub path: Option<AiPath>,
    pub target: ActorId,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiCornerParams {
    pub flags: u32,
    pub state: u32,
    pub view: CornerView,
    pub target: ActorId,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiCornerFightParams {
    pub info: AiCornerHideInfo,
    pub state: u32,
    pub last_job_state: u32,
    pub flags: u32,
    pub job_time: u32,
    pub log_time: u32,
    pub state_time: u32,
    pub view: CornerView,
    pub target: ActorId,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiCrouchFightParams {
    pub pos: Vec3,
    pub last_pos: Vec3,
    pub range_sq: f32,
    pub hit_stat: f32,
    pub hit_stat_change: f32,
    pub hit_stat_time: u32,
    pub move_time: u32,
    pub last_pos_time: u32,
    pub flags: u32,
    pub last_move: u32,
    pub target: ActorId,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiNormalFightParams {
    pub pos: Vec3,
    pub last_pos: Vec3,
    pub last_dir: Vec3,
    pub path_range: f32,
    pub path_time: u32,
    pub last_pos_time: u32,
    pub sense_time: u32,
    pub turn_time: u32,
    pub state: i32,
    pub way_mode: u32,
    pub path_mode: i32,
    pub target: ActorId,
    pub path: Option<AiPath>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiBarricadeFightParams {
    pub pos: Vec3,
    pub unknown_c: f32,
    pub radius: f32,
    pub state: i32,
    pub target: ActorId,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiFollowInRailParams {
    pub pos: Vec3,
    pub state: i32,
    pub human: ActorId,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiPoliceActionParams {
    pub target_pos: Vec3,
    pub last_pos: Vec3,
    pub last_dir: Vec3,
    pub path_range: f32,
    pub path_time: u32,
    pub last_pos_time: u32,
    pub state_time: u32,
    pub state: i32,
    pub way_mode: u32,
    pub look_timer: u32,
    pub look_delay: u32,
    pub mode: i32,
    pub call_time: u32,
    pub chase_timer: u32,
    pub warn_time: u32,
    pub warn_count: u32,
    pub target: ActorId,
    pub path: Option<AiPath>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiSearchParams {
    pub pos: Vec3,
    pub pos2: Vec3,
    pub max_center_dist_sq: f32,
    pub look_until: u32,
    pub state: i32,
    pub way_mode: u32,
    pub look_timer: u32,
    pub back_look_timer: u32,
    pub path: Option<AiPath>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiKickDriverParams {
    pub pos: Vec3,
    pub max_dist_sq: f32,
    pub door_dist_sq: f32,
    pub way_mode: u32,
    pub state: i32,
    pub car: ActorId,
    pub human: ActorId,
    pub path: Option<AiPath>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiHostileCoverageParams {
    pub coverage: AiSpaceCoverage,
    pub look_dir: Vec3,
    pub next_time: u32,
    pub interval: u32,
    pub look: u32,
    pub state: i32,
    pub look_dot: f32,
    pub entity: ActorId,
    pub actors: Vec<ActorId>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiCarParams {
    pub pos: Vec3,
    pub state: i32,
    pub time: u32,
    pub way_mode: u32,
    pub path: Option<AiPath>,
    pub car: ActorId,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiPoliceCallParams {
    pub pos: Vec3,
    pub phone_pos: Vec3,
    pub deadline: u32,
    pub next_check: u32,
    pub phone: i32,
    pub state: i32,
    pub way_mode: u32,
    pub path: Option<AiPath>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ActionParams {
    None,
    UnknownE(i32),
    Move(Box<AiMoveParams>),
    Follow(Box<AiFollowParams>),
    PoseTo {
        actor: ActorId,
    },
    TurnTo {
        target: ActorId,
    },
    Fire(Box<AiFireParams>),
    OpenDoor {
        door: Option<ActorId>,
    },
    FollowLink(Box<AiFollowLinkParams>),
    BlockedWay {
        until: u32,
    },
    RunawayDist(Box<AiRunawayDistParams>),
    SideLook(Box<AiSideLookParams>),
    BackLook(Box<AiBackLookParams>),
    UnLink,
    RunCloserTo(Box<AiRunCloserToParams>),
    LookAround {
        wait_max: u32,
    },
    Freeze {
        stage: u32,
    },
    CloseDoor {
        door: Option<ActorId>,
    },
    MoveToCar(Box<AiMoveToCarParams>),
    StepAway(Box<AiStepAwayParams>),
    Strafe(Box<AiStrafeParams>),
    Jump {
        flags: u32,
    },
    CornerTakePos(Box<AiCornerTakePosParams>),
    CornerLook(Box<AiCornerParams>),
    CornerCoverFire(Box<AiCornerParams>),
    CornerFire(Box<AiCornerParams>),
    CornerFight(Box<AiCornerFightParams>),
    CrouchFight(Box<AiCrouchFightParams>),
    NormalFight(Box<AiNormalFightParams>),
    BarricadeFight(Box<AiBarricadeFightParams>),
    FollowInRail(Box<AiFollowInRailParams>),
    PoliceAction(Box<AiPoliceActionParams>),
    Search(Box<AiSearchParams>),
    KickDriver(Box<AiKickDriverParams>),
    HostileCoverage(Box<AiHostileCoverageParams>),
    CarJump {
        flags: u32,
        check_time: u32,
    },
    CarStop(Box<AiCarParams>),
    CarAim(Box<AiCarParams>),
    PoliceCall(Box<AiPoliceCallParams>),
    StrafeHim {
        flags: u32,
        time: u32,
        human: ActorId,
    },
    StrafeBeware {
        area: AiFireArea,
        flags: u32,
        time: u32,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiAction {
    pub action_type: u32,
    pub uid: u32,
    pub job_uid: u32,
    pub parent_id: u32,
    pub time: u32,
    pub flags: u32,
    pub result: u32,
    pub params: ActionParams,
}

impl AiAction {
    pub fn references_actor(&self, act: ActorId) -> bool {
        match &self.params {
            ActionParams::Follow(p) => p.target == act,
            ActionParams::PoseTo { actor } => *actor == act,
            ActionParams::TurnTo { target } => *target == act,
            ActionParams::Fire(p) => p.target == act,
            ActionParams::OpenDoor { door } | ActionParams::CloseDoor { door } => {
                *door == Some(act)
            }
            ActionParams::FollowLink(p) => p.human == act || p.rail == Some(act),
            ActionParams::RunawayDist(p) => p.actor == act,
            ActionParams::RunCloserTo(p) => p.actor == act,
            ActionParams::MoveToCar(p) => p.car == act,
            ActionParams::StepAway(p) => p.actor == act,
            ActionParams::CornerTakePos(p) => p.target == act,
            ActionParams::CornerLook(p)
            | ActionParams::CornerCoverFire(p)
            | ActionParams::CornerFire(p) => p.target == act,
            ActionParams::CornerFight(p) => p.target == act,
            ActionParams::CrouchFight(p) => p.target == act,
            ActionParams::NormalFight(p) => p.target == act,
            ActionParams::BarricadeFight(p) => p.target == act,
            ActionParams::FollowInRail(p) => p.human == act,
            ActionParams::PoliceAction(p) => p.target == act,
            ActionParams::KickDriver(p) => p.human == act || p.car == act,
            ActionParams::HostileCoverage(p) => p.entity == act || p.actors.contains(&act),
            ActionParams::CarStop(p) | ActionParams::CarAim(p) => p.car == act,
            ActionParams::StrafeHim { human, .. } => *human == act,
            _ => false,
        }
    }

    pub fn combat_target(&self) -> Option<ActorId> {
        match &self.params {
            ActionParams::Fire(p) => Some(p.target),
            ActionParams::CornerFight(p) => Some(p.target),
            ActionParams::CrouchFight(p) => Some(p.target),
            ActionParams::NormalFight(p) => Some(p.target),
            ActionParams::BarricadeFight(p) => Some(p.target),
            ActionParams::PoliceAction(p) => Some(p.target),
            ActionParams::KickDriver(p) => Some(p.human),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct AiActionManager {
    pub jobs: Vec<AiAction>,
    pub idles: Vec<AiAction>,
    pub modifiers: Vec<AiAction>,
    pub uid_counter: u32,
}

impl AiActionManager {
    pub fn gen_uid(&mut self) -> u32 {
        self.uid_counter = self.uid_counter.wrapping_add(1);
        if self.uid_counter == 0 {
            self.uid_counter = 1;
        }
        self.uid_counter
    }

    pub fn clear(&mut self, reset_uid: bool) {
        self.jobs.clear();
        self.idles.clear();
        self.modifiers.clear();
        if reset_uid {
            self.uid_counter = 0;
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

    pub fn new_modifier(&mut self, action: AiAction) {
        self.modifiers.clear();
        self.modifiers.push(action);
    }

    pub fn add_idle(&mut self, action: AiAction) {
        self.idles.push(action);
    }

    pub fn new_idle(&mut self, action: AiAction) {
        self.idles.clear();
        self.idles.push(action);
    }

    pub fn derive_job(&mut self, mut action: AiAction) {
        if let Some(cur) = self.jobs.last() {
            action.parent_id = cur.uid;
        }
        self.jobs.push(action);
    }

    pub fn get_job(&self) -> Option<&AiAction> {
        self.jobs.last()
    }

    pub fn get_base_job(&self) -> Option<&AiAction> {
        self.jobs.iter().rev().find(|j| j.parent_id == 0)
    }

    pub fn get_base_job_mut(&mut self) -> Option<&mut AiAction> {
        self.jobs.iter_mut().rev().find(|j| j.parent_id == 0)
    }

    pub fn next_job(&mut self) {
        if let Some(done) = self.jobs.pop() {
            self.modifiers
                .retain(|m| m.job_uid != done.uid && m.parent_id != done.uid);
            self.idles
                .retain(|m| m.job_uid != done.uid && m.parent_id != done.uid);
        }
    }

    pub fn next_modifier(&mut self) {
        self.modifiers.pop();
    }

    pub fn next_idle(&mut self) {
        self.idles.pop();
    }

    pub fn has_idle(&self, job_uid: u32) -> bool {
        self.idles
            .iter()
            .any(|i| i.job_uid == job_uid || i.parent_id == job_uid)
    }

    pub fn has_action(&self, action_type: u32, only_jobs: bool) -> bool {
        if self.jobs.iter().any(|a| a.action_type == action_type) {
            return true;
        }
        if !only_jobs {
            if self.modifiers.iter().any(|a| a.action_type == action_type) {
                return true;
            }
            if self.idles.iter().any(|a| a.action_type == action_type) {
                return true;
            }
        }
        false
    }

    pub fn signal_to_childs(&mut self, signal: u32, uid: u32) {
        for m in &mut self.modifiers {
            if m.job_uid == uid || m.parent_id == uid {
                m.flags |= signal;
            }
        }
        for i in &mut self.idles {
            if i.job_uid == uid || i.parent_id == uid {
                i.flags |= signal;
            }
        }
    }

    pub fn invalidate(&mut self, act: ActorId) {
        self.jobs.retain(|a| !a.references_actor(act));
        self.modifiers.retain(|a| !a.references_actor(act));
        self.idles.retain(|a| !a.references_actor(act));
    }

    pub fn make_action(
        &mut self,
        action_type: u32,
        job_uid: u32,
        time: u32,
        params: ActionParams,
    ) -> AiAction {
        let uid = self.gen_uid();
        AiAction {
            action_type,
            uid,
            job_uid,
            parent_id: 0,
            time,
            flags: 0,
            result: 0,
            params,
        }
    }
}

// ============================================================================
// Events, Chunk Serialization, & World Context Abstraction
// ============================================================================

#[derive(Debug, Clone, PartialEq)]
pub enum EventData {
    None,
    Damage(f32),
    Blob(AiBlob),
    Caller(u32),
    Actor(ActorId),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChunkWriter {
    pub bytes: Vec<u8>,
}

impl Default for ChunkWriter {
    fn default() -> Self {
        Self::new()
    }
}

impl ChunkWriter {
    pub fn new() -> Self {
        Self { bytes: Vec::new() }
    }

    pub fn write_u8(&mut self, v: u8) {
        self.bytes.push(v);
    }

    pub fn write_u32(&mut self, v: u32) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    pub fn write_f32(&mut self, v: f32) {
        self.bytes.extend_from_slice(&sanitize_f32(v).to_le_bytes());
    }

    pub fn write_bytes(&mut self, data: &[u8]) {
        self.bytes.extend_from_slice(data);
    }
}

#[derive(Debug, Clone)]
pub struct ChunkReader<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> ChunkReader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }

    pub fn read_u8(&mut self) -> Option<u8> {
        let b = *self.bytes.get(self.offset)?;
        self.offset += 1;
        Some(b)
    }

    pub fn read_u32(&mut self) -> Option<u32> {
        let end = self.offset.checked_add(4)?;
        let slice = self.bytes.get(self.offset..end)?;
        self.offset = end;
        Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
    }

    pub fn read_f32(&mut self) -> Option<f32> {
        let bits = self.read_u32()?;
        Some(sanitize_f32(f32::from_bits(bits)))
    }

    pub fn read_bytes(&mut self, len: usize) -> Option<&'a [u8]> {
        let end = self.offset.checked_add(len)?;
        let slice = self.bytes.get(self.offset..end)?;
        self.offset = end;
        Some(slice)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PoliceActionSnapshot {
    pub id: u32,
    pub state: u32,
    pub flags: u32,
    pub suspect: Option<ActorId>,
    pub car: Option<ActorId>,
    pub suspect_car: Option<ActorId>,
    pub on_foot: bool,
    pub members: Vec<ActorId>,
    pub last_pos: Vec3,
    pub last_dir: Vec3,
    pub last_pos_time: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CornerSnapshot {
    pub id: CornerId,
    pub user: Option<ActorId>,
    pub use_time: u32,
    pub hide_pos: Vec3,
    pub hide_dir: Vec3,
    pub hide_side: u32,
    pub valid_hide: bool,
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq)]
pub struct ActorSnapshot {
    pub id: ActorId,
    pub name: String,
    pub actor_type: u32,
    pub has_frame: bool,
    pub alive: bool,
    pub ready: bool,
    pub crouching: bool,
    pub vehicle_action: u32,
    pub pos: Vec3,
    pub dir: Vec3,
    pub velocity: Vec3,
    pub speed: f32,
    pub car: Option<ActorId>,
    pub neck_pos: Option<Vec3>,
    pub has_weapon_in_hand: bool,
    pub blob_log: AiBlobLog,
    // Car / Railway / Door fields
    pub num_seats: u32,
    pub seat_owners: Vec<Option<ActorId>>,
    pub window_open: Vec<bool>,
    pub model_right: Vec3,
    pub tank_pos: Vec3,
    pub car_usable_wheels: bool,
    pub rail_in_stop: bool,
    pub rail_num_entries: u32,
    pub door_state: u32,
}

#[cfg(test)]
impl Default for ActorSnapshot {
    fn default() -> Self {
        Self {
            id: ActorId(0),
            name: String::new(),
            actor_type: ACTOR_ENTITY,
            has_frame: true,
            alive: true,
            ready: true,
            crouching: false,
            vehicle_action: 0,
            pos: Vec3::ZERO,
            dir: Vec3::FORWARD,
            velocity: Vec3::ZERO,
            speed: 0.0,
            car: None,
            neck_pos: None,
            has_weapon_in_hand: false,
            blob_log: AiBlobLog::default(),
            num_seats: 4,
            seat_owners: vec![None; 4],
            window_open: vec![true; 4],
            model_right: Vec3::new(1.0, 0.0, 0.0),
            tank_pos: Vec3::ZERO,
            car_usable_wheels: true,
            rail_in_stop: true,
            rail_num_entries: 2,
            door_state: DOOR_STATE_CLOSED,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineHit {
    pub dynamic: bool,
    pub owner: Option<ActorId>,
}

/// World interaction surface used by `AiEntity` methods.
pub trait AiWorldContext {
    fn game_time(&self) -> u32;
    fn player_id(&self) -> Option<ActorId>;
    fn actor_type(&self, id: ActorId) -> Option<u32>;
    fn actor_has_frame(&self, id: ActorId) -> bool;
    fn actor_alive(&self, id: ActorId) -> bool;
    fn actor_ready(&self, id: ActorId) -> bool;
    fn actor_crouching(&self, id: ActorId) -> bool;
    fn actor_vehicle_action(&self, id: ActorId) -> u32;
    fn actor_world_pos(&self, id: ActorId) -> Option<Vec3>;
    fn actor_world_dir(&self, id: ActorId) -> Option<Vec3>;
    fn actor_neck_pos(&self, id: ActorId) -> Option<Vec3>;
    fn actor_velocity(&self, id: ActorId) -> Vec3;
    fn actor_car(&self, id: ActorId) -> Option<ActorId>;
    fn actor_has_weapon_in_hand(&self, id: ActorId) -> bool;
    fn actor_blob(&self, id: ActorId, back: usize) -> Option<AiBlob>;
    fn find_actor_by_name(&self, name: &str) -> Option<ActorId>;
    fn active_actor_ids(&self) -> Vec<ActorId>;

    // Car / Railway / Door queries & commands
    fn car_speed(&self, car: ActorId) -> f32;
    fn car_num_seats(&self, car: ActorId) -> u32;
    fn car_seat_owner(&self, car: ActorId, seat: u32) -> Option<ActorId>;
    fn car_is_window_open(&self, car: ActorId, seat: u32) -> bool;
    fn car_open_window(&mut self, car: ActorId, seat: u32, open: bool);
    fn car_model_right(&self, car: ActorId) -> Vec3;
    fn car_seat_is_left(&self, car: ActorId, seat: u32) -> bool;
    fn car_tank_pos(&self, car: ActorId) -> Vec3;
    fn car_is_usable(&self, car: ActorId, mask: u32) -> bool;
    fn car_placement(&self, car: ActorId, seat: u32) -> Option<(Vec3, Vec3)>;
    fn rail_in_stop(&self, rail: ActorId) -> bool;
    fn rail_outer_entry(&self, rail: ActorId, seat: i32) -> Option<(Vec3, Vec3)>;
    fn rail_lock(&mut self, rail: ActorId);
    fn rail_unlock(&mut self, rail: ActorId);
    fn set_salina_v_kine(&mut self, on: bool);
    fn door_state(&self, door: ActorId) -> u32;
    fn door_set_state(&mut self, door: ActorId, state: u32, user: ActorId);

    // Collision & Pathfinding
    fn test_line_h(&self, from: Vec3, delta: Vec3) -> Option<LineHit>;
    fn test_line_h_dynamic(&self, from: Vec3, delta: Vec3) -> bool;
    fn test_sphere_b(&self, from: Vec3, delta: Vec3, radius: f32) -> bool;
    fn find_way_shortest(
        &mut self,
        from: Vec3,
        to: Vec3,
        way_mode: u32,
        rerouted: bool,
    ) -> Option<AiPath>;
    fn find_way_runaway(
        &mut self,
        threat: Vec3,
        from: Vec3,
        dist: f32,
        way_mode: u32,
        rerouted: bool,
    ) -> Option<AiPath>;
    fn find_way_corner_near(
        &mut self,
        from: Vec3,
        threat: Vec3,
        way_mode: u32,
        rerouted: bool,
    ) -> Option<(AiPath, AiCornerHideInfo)>;
    fn find_way_forward(
        &mut self,
        from: Vec3,
        to: Vec3,
        end_dist_sq: f32,
        way_mode: u32,
        rerouted: bool,
    ) -> Option<AiPath>;
    fn find_way_search(
        &mut self,
        from: Vec3,
        center: Vec3,
        max_center_dist_sq: f32,
        way_mode: u32,
        rerouted: bool,
    ) -> Option<AiPath>;
    fn corner_query(&self, corner: CornerId) -> Option<CornerSnapshot>;
    fn corner_claim(&mut self, corner: CornerId, user: ActorId, now: u32);
    fn has_corner_vis_hide(
        &self,
        corner: CornerId,
        threat: Vec3,
        crouching: bool,
    ) -> Option<(Vec3, Vec3, u32)>;

    // Follow, Groups, Police, Telephones, Misc
    fn follow_add_follower(&mut self, follower: ActorId, target: ActorId);
    fn follow_del_follower(&mut self, target: ActorId);
    fn follow_must_leave(&self, entity: ActorId) -> bool;
    fn follow_must_enter(&self, entity: ActorId) -> bool;
    fn follow_can_follow(&self, target: ActorId) -> bool;
    fn follow_get_car_seat(&self, entity: ActorId, target: ActorId) -> i32;
    fn follow_event(&mut self, ev: u32, entity: ActorId);

    fn group_under_attack(
        &mut self,
        group_id: u32,
        victim: ActorId,
        attacker: Option<ActorId>,
        weight: f32,
    );
    fn group_get_sniff(&mut self, group_id: u32, entity: ActorId, target: ActorId);
    fn groups_lock_until(&mut self, until: u32);

    fn police_action_by_id(&self, action_id: u32) -> Option<PoliceActionSnapshot>;
    fn police_action_for_entity(&self, entity: ActorId) -> Option<PoliceActionSnapshot>;
    fn police_restart_action(&mut self, action_id: u32);
    fn police_set_action_flag(&mut self, action_id: u32, flag: u32);
    fn police_invalidate_actor(&mut self, act: ActorId);
    fn police_escalate_kill(&mut self, suspect: ActorId);
    fn police_escalate_arrest(&mut self, suspect: ActorId);
    fn police_warn_driver(&mut self, target: ActorId, officer: ActorId);
    fn police_is_busting(&self, target: ActorId) -> bool;
    fn police_report_call(&mut self, suspect: ActorId);
    fn police_arrest_begin(&mut self, officer: ActorId, target: ActorId);
    fn police_arrest_end(&mut self, officer: ActorId, target: ActorId, is_fine: bool);
    fn police_whistle_alert(&mut self, target: ActorId, pos: Vec3, radius: f32);

    fn telephones(&self) -> Vec<Vec3>;
    fn find_child_frame(&self, actor: ActorId, name: &str) -> Option<FrameId>;
    fn register_using_object(&mut self, obj: UsingObject);
    fn emit_entity_event(&mut self, target: ActorId, sender: ActorId, event_id: u32);
    fn death_human_talk(&mut self, entity: ActorId);
    fn target_drop_weapon(&mut self, target: ActorId);
    fn target_set_pose(&mut self, target: ActorId, pos: Vec3, dir: Vec3);
    fn target_play_anim(&mut self, target: ActorId, anim: &str) -> u32;
    fn score_add(&mut self, delta: i32);
}

#[cfg(test)]
#[derive(Debug, Clone, Default)]
pub struct MockWorld {
    pub time: u32,
    pub player: Option<ActorId>,
    pub actors: BTreeMap<ActorId, ActorSnapshot>,
    pub corners: BTreeMap<CornerId, CornerSnapshot>,
    pub police_actions: BTreeMap<u32, PoliceActionSnapshot>,
    pub child_frames: HashMap<(ActorId, String), FrameId>,
    pub telephones: Vec<Vec3>,
    pub line_hits: Vec<LineHit>,
    pub sphere_blocked: bool,
    pub dynamic_line_blocked: bool,
    pub wayfind_enabled: bool,
    pub using_objects: Vec<UsingObject>,
    pub emitted_events: Vec<(ActorId, ActorId, u32)>,
    pub group_attacks: Vec<(u32, ActorId, Option<ActorId>, f32)>,
    pub police_escalations: Vec<(ActorId, &'static str)>,
    pub police_invalidations: Vec<ActorId>,
    pub death_talks: Vec<ActorId>,
    pub score: i32,
    pub salina_v_kine: bool,
    pub follow_events: Vec<(u32, ActorId)>,
}

#[cfg(test)]
impl MockWorld {
    pub fn new(time: u32) -> Self {
        Self {
            time,
            wayfind_enabled: true,
            ..Self::default()
        }
    }

    pub fn insert_actor(&mut self, snap: ActorSnapshot) {
        self.actors.insert(snap.id, snap);
    }
}

#[cfg(test)]
impl AiWorldContext for MockWorld {
    fn game_time(&self) -> u32 {
        self.time
    }

    fn player_id(&self) -> Option<ActorId> {
        self.player
    }

    fn actor_type(&self, id: ActorId) -> Option<u32> {
        self.actors.get(&id).map(|a| a.actor_type)
    }

    fn actor_has_frame(&self, id: ActorId) -> bool {
        self.actors.get(&id).map(|a| a.has_frame).unwrap_or(false)
    }

    fn actor_alive(&self, id: ActorId) -> bool {
        self.actors.get(&id).map(|a| a.alive).unwrap_or(false)
    }

    fn actor_ready(&self, id: ActorId) -> bool {
        self.actors.get(&id).map(|a| a.ready).unwrap_or(false)
    }

    fn actor_crouching(&self, id: ActorId) -> bool {
        self.actors.get(&id).map(|a| a.crouching).unwrap_or(false)
    }

    fn actor_vehicle_action(&self, id: ActorId) -> u32 {
        self.actors.get(&id).map(|a| a.vehicle_action).unwrap_or(0)
    }

    fn actor_world_pos(&self, id: ActorId) -> Option<Vec3> {
        self.actors.get(&id).map(|a| a.pos)
    }

    fn actor_world_dir(&self, id: ActorId) -> Option<Vec3> {
        self.actors.get(&id).map(|a| a.dir)
    }

    fn actor_neck_pos(&self, id: ActorId) -> Option<Vec3> {
        self.actors.get(&id).and_then(|a| a.neck_pos)
    }

    fn actor_velocity(&self, id: ActorId) -> Vec3 {
        self.actors
            .get(&id)
            .map(|a| a.velocity)
            .unwrap_or(Vec3::ZERO)
    }

    fn actor_car(&self, id: ActorId) -> Option<ActorId> {
        self.actors.get(&id).and_then(|a| a.car)
    }

    fn actor_has_weapon_in_hand(&self, id: ActorId) -> bool {
        self.actors
            .get(&id)
            .map(|a| a.has_weapon_in_hand)
            .unwrap_or(false)
    }

    fn actor_blob(&self, id: ActorId, back: usize) -> Option<AiBlob> {
        self.actors.get(&id).and_then(|a| a.blob_log.get_blob(back))
    }

    fn find_actor_by_name(&self, name: &str) -> Option<ActorId> {
        self.actors.values().find(|a| a.name == name).map(|a| a.id)
    }

    fn active_actor_ids(&self) -> Vec<ActorId> {
        self.actors.keys().copied().collect()
    }

    fn car_speed(&self, car: ActorId) -> f32 {
        self.actors.get(&car).map(|c| c.speed).unwrap_or(0.0)
    }

    fn car_num_seats(&self, car: ActorId) -> u32 {
        self.actors.get(&car).map(|c| c.num_seats).unwrap_or(0)
    }

    fn car_seat_owner(&self, car: ActorId, seat: u32) -> Option<ActorId> {
        self.actors
            .get(&car)
            .and_then(|c| c.seat_owners.get(seat as usize).copied().flatten())
    }

    fn car_is_window_open(&self, car: ActorId, seat: u32) -> bool {
        self.actors
            .get(&car)
            .and_then(|c| c.window_open.get(seat as usize).copied())
            .unwrap_or(false)
    }

    fn car_open_window(&mut self, car: ActorId, seat: u32, open: bool) {
        if let Some(c) = self.actors.get_mut(&car) {
            if let Some(slot) = c.window_open.get_mut(seat as usize) {
                *slot = open;
            }
        }
    }

    fn car_model_right(&self, car: ActorId) -> Vec3 {
        self.actors
            .get(&car)
            .map(|c| c.model_right)
            .unwrap_or(Vec3::new(1.0, 0.0, 0.0))
    }

    fn car_seat_is_left(&self, _car: ActorId, seat: u32) -> bool {
        (seat & 1) == 0
    }

    fn car_tank_pos(&self, car: ActorId) -> Vec3 {
        self.actors
            .get(&car)
            .map(|c| c.tank_pos)
            .unwrap_or(Vec3::ZERO)
    }

    fn car_is_usable(&self, car: ActorId, _mask: u32) -> bool {
        self.actors
            .get(&car)
            .map(|c| c.car_usable_wheels)
            .unwrap_or(false)
    }

    fn car_placement(&self, car: ActorId, seat: u32) -> Option<(Vec3, Vec3)> {
        let c = self.actors.get(&car)?;
        let side = if (seat & 1) == 0 { -1.5 } else { 1.5 };
        Some((c.pos.add(c.model_right.scale(side)), c.dir))
    }

    fn rail_in_stop(&self, rail: ActorId) -> bool {
        self.actors
            .get(&rail)
            .map(|r| r.rail_in_stop)
            .unwrap_or(false)
    }

    fn rail_outer_entry(&self, rail: ActorId, seat: i32) -> Option<(Vec3, Vec3)> {
        let r = self.actors.get(&rail)?;
        let n = r.rail_num_entries.clamp(1, i32::MAX as u32) as i32;
        let idx = seat.rem_euclid(n) as f32;
        Some((r.pos.add(Vec3::new(idx * 2.0, 0.0, 0.0)), r.dir))
    }

    fn rail_lock(&mut self, _rail: ActorId) {}
    fn rail_unlock(&mut self, _rail: ActorId) {}

    fn set_salina_v_kine(&mut self, on: bool) {
        self.salina_v_kine = on;
    }

    fn door_state(&self, door: ActorId) -> u32 {
        self.actors
            .get(&door)
            .map(|d| d.door_state)
            .unwrap_or(DOOR_STATE_CLOSED)
    }

    fn door_set_state(&mut self, door: ActorId, state: u32, _user: ActorId) {
        if let Some(d) = self.actors.get_mut(&door) {
            d.door_state = state;
        }
    }

    fn test_line_h(&self, _from: Vec3, _delta: Vec3) -> Option<LineHit> {
        self.line_hits.first().copied()
    }

    fn test_line_h_dynamic(&self, _from: Vec3, _delta: Vec3) -> bool {
        self.dynamic_line_blocked
    }

    fn test_sphere_b(&self, _from: Vec3, _delta: Vec3, _radius: f32) -> bool {
        self.sphere_blocked
    }

    fn find_way_shortest(
        &mut self,
        _from: Vec3,
        to: Vec3,
        _way_mode: u32,
        _rerouted: bool,
    ) -> Option<AiPath> {
        if !self.wayfind_enabled {
            return None;
        }
        Some(AiPath::from_destination(to))
    }

    fn find_way_runaway(
        &mut self,
        threat: Vec3,
        from: Vec3,
        dist: f32,
        _way_mode: u32,
        _rerouted: bool,
    ) -> Option<AiPath> {
        if !self.wayfind_enabled {
            return None;
        }
        let away = from.sub(threat).normalize();
        let dir = if away.square() > 1e-6 {
            away
        } else {
            Vec3::FORWARD
        };
        Some(AiPath::from_destination(from.add(dir.scale(dist.max(1.0)))))
    }

    fn find_way_corner_near(
        &mut self,
        _from: Vec3,
        _threat: Vec3,
        _way_mode: u32,
        _rerouted: bool,
    ) -> Option<(AiPath, AiCornerHideInfo)> {
        if !self.wayfind_enabled {
            return None;
        }
        let c = self.corners.values().next()?;
        let info = AiCornerHideInfo {
            pos: c.hide_pos,
            dir: c.hide_dir,
            corner: Some(c.id),
            side: c.hide_side,
            distance: 5.0,
        };
        Some((AiPath::from_destination(c.hide_pos), info))
    }

    fn find_way_forward(
        &mut self,
        _from: Vec3,
        to: Vec3,
        _end_dist_sq: f32,
        _way_mode: u32,
        _rerouted: bool,
    ) -> Option<AiPath> {
        if !self.wayfind_enabled {
            return None;
        }
        Some(AiPath::from_destination(to))
    }

    fn find_way_search(
        &mut self,
        _from: Vec3,
        center: Vec3,
        _max_center_dist_sq: f32,
        _way_mode: u32,
        _rerouted: bool,
    ) -> Option<AiPath> {
        if !self.wayfind_enabled {
            return None;
        }
        Some(AiPath::from_destination(center))
    }

    fn corner_query(&self, corner: CornerId) -> Option<CornerSnapshot> {
        self.corners.get(&corner).cloned()
    }

    fn corner_claim(&mut self, corner: CornerId, user: ActorId, now: u32) {
        if let Some(c) = self.corners.get_mut(&corner) {
            c.user = Some(user);
            c.use_time = now;
        }
    }

    fn has_corner_vis_hide(
        &self,
        corner: CornerId,
        _threat: Vec3,
        _crouching: bool,
    ) -> Option<(Vec3, Vec3, u32)> {
        let c = self.corners.get(&corner)?;
        if c.valid_hide {
            Some((c.hide_pos, c.hide_dir, c.hide_side))
        } else {
            None
        }
    }

    fn follow_add_follower(&mut self, _follower: ActorId, _target: ActorId) {}
    fn follow_del_follower(&mut self, _target: ActorId) {}
    fn follow_must_leave(&self, _entity: ActorId) -> bool {
        false
    }
    fn follow_must_enter(&self, _entity: ActorId) -> bool {
        false
    }
    fn follow_can_follow(&self, _target: ActorId) -> bool {
        true
    }
    fn follow_get_car_seat(&self, _entity: ActorId, target: ActorId) -> i32 {
        if let Some(car) = self.actor_car(target) {
            if let Some(c) = self.actors.get(&car) {
                for (i, owner) in c.seat_owners.iter().enumerate() {
                    if owner.is_none() {
                        return i as i32;
                    }
                }
            }
        }
        -1
    }
    fn follow_event(&mut self, ev: u32, entity: ActorId) {
        self.follow_events.push((ev, entity));
    }

    fn group_under_attack(
        &mut self,
        group_id: u32,
        victim: ActorId,
        attacker: Option<ActorId>,
        weight: f32,
    ) {
        self.group_attacks
            .push((group_id, victim, attacker, weight));
    }
    fn group_get_sniff(&mut self, _group_id: u32, _entity: ActorId, _target: ActorId) {}
    fn groups_lock_until(&mut self, _until: u32) {}

    fn police_action_by_id(&self, action_id: u32) -> Option<PoliceActionSnapshot> {
        self.police_actions.get(&action_id).cloned()
    }

    fn police_action_for_entity(&self, entity: ActorId) -> Option<PoliceActionSnapshot> {
        self.police_actions
            .values()
            .find(|a| a.members.contains(&entity))
            .cloned()
    }

    fn police_restart_action(&mut self, action_id: u32) {
        if let Some(a) = self.police_actions.get_mut(&action_id) {
            a.state = 1;
        }
    }

    fn police_set_action_flag(&mut self, action_id: u32, flag: u32) {
        if let Some(a) = self.police_actions.get_mut(&action_id) {
            a.flags |= flag;
        }
    }

    fn police_invalidate_actor(&mut self, act: ActorId) {
        self.police_invalidations.push(act);
    }

    fn police_escalate_kill(&mut self, suspect: ActorId) {
        self.police_escalations.push((suspect, "kill"));
    }

    fn police_escalate_arrest(&mut self, suspect: ActorId) {
        self.police_escalations.push((suspect, "arrest"));
    }

    fn police_warn_driver(&mut self, _target: ActorId, _officer: ActorId) {}
    fn police_is_busting(&self, _target: ActorId) -> bool {
        false
    }
    fn police_report_call(&mut self, suspect: ActorId) {
        self.police_escalations.push((suspect, "report"));
    }
    fn police_arrest_begin(&mut self, _officer: ActorId, _target: ActorId) {}
    fn police_arrest_end(&mut self, _officer: ActorId, _target: ActorId, _is_fine: bool) {}
    fn police_whistle_alert(&mut self, _target: ActorId, _pos: Vec3, _radius: f32) {}

    fn telephones(&self) -> Vec<Vec3> {
        self.telephones.clone()
    }

    fn find_child_frame(&self, actor: ActorId, name: &str) -> Option<FrameId> {
        self.child_frames.get(&(actor, name.to_string())).copied()
    }

    fn register_using_object(&mut self, obj: UsingObject) {
        self.using_objects.push(obj);
    }

    fn emit_entity_event(&mut self, target: ActorId, sender: ActorId, event_id: u32) {
        self.emitted_events.push((target, sender, event_id));
    }

    fn death_human_talk(&mut self, entity: ActorId) {
        self.death_talks.push(entity);
    }

    fn target_drop_weapon(&mut self, _target: ActorId) {}
    fn target_set_pose(&mut self, target: ActorId, pos: Vec3, dir: Vec3) {
        if let Some(a) = self.actors.get_mut(&target) {
            a.pos = pos;
            a.dir = dir;
        }
    }
    fn target_play_anim(&mut self, _target: ActorId, _anim: &str) -> u32 {
        2000
    }

    fn score_add(&mut self, delta: i32) {
        self.score = self.score.saturating_add(delta);
    }
}

// ============================================================================
// C_entity Core Struct & Behavioral Methods
// ============================================================================

#[derive(Debug, Clone, PartialEq)]
pub struct AiEntity {
    // Base actor / human state
    pub id: ActorId,
    pub actor_type: u32,
    pub alive: bool,
    pub action_state: u32,
    pub anim_blocking: bool,
    pub anim_set: u32,
    pub anim_id: u32,
    pub next_anim_id: u32,
    pub human_type: u32,
    pub human_flags: u32,
    pub properties: [f32; HUMAN_PROPERTY_COUNT],
    pub hit_ratio: f32,
    pub pos: Vec3,
    pub dir: Vec3,
    pub last_velocity: Vec3,
    pub velocity_ramp: f32,
    pub car: Option<ActorId>,
    pub has_box: bool,
    pub crouching: bool,
    pub aimed: bool,
    pub fire_held: bool,
    pub shoot_active: bool,
    pub shoot_dir: Option<Vec3>,
    pub throw_dir: Vec3,
    pub pose_target: Option<Vec3>,
    pub right_hand_pos: Option<Vec3>,
    pub right_hand_dir: Option<Vec3>,
    pub left_hand_pos: Option<Vec3>,
    pub left_hand_dir: Option<Vec3>,
    pub weapon_model_pos: Option<Vec3>,
    pub weapon_model_dir: Option<Vec3>,
    pub move_coll: Option<ActorId>,
    pub weapon_kind: i32,
    pub fire_step: usize,
    pub fire_actions: [FireAction; 6],
    pub inventory: Inventory,
    pub blob_log: AiBlobLog,
    pub breathe_count: u32,
    pub reload_count: u32,
    pub shock_up_count: u32,
    pub dropped_items: Vec<GameItem>,
    pub last_played_anim: Option<String>,

    // Base C_program state
    pub instructions: Vec<ScriptInstruction>,
    pub cur_command: usize,
    pub ai_priority: f32,
    pub source_code: Vec<u8>,
    pub event_ids: HashMap<u32, i32>,
    pub triggered_events: Vec<u32>,
    pub compact_block_active: bool,

    // C_entity fields
    pub vis_logs: AiVisLogs,
    pub sensors: AiSensors,
    pub logs: AiLogs,
    pub character: AiCharacter,
    pub look_pos: Vec3,
    pub walk_target: Vec3,
    pub walk_dir: Vec3,
    pub script_flags: u32,
    pub command_state: i32,
    pub script_walking: i32,
    pub walk_retry_time: u32,
    pub used_railway: Option<ActorId>,
    pub anger_scale: AiModifier,
    pub fear_scale: AiModifier,
    pub ohrozeni_scale: AiModifier,
    pub ai_state: u32,
    pub ai_substate: i32,
    pub ai_state_flags: u32,
    pub faction: u32,
    pub ai_flags: u32,
    pub police_action_id: u32,
    pub ai_state_priority: f32,
    pub ai_state_param: f32,
    pub beware_time: i32,
    pub fight_modes: AiFightModes,
    pub substate_locks: Vec<AiSubstateLock>,
    pub locked_state: u32,
    pub locked_substate: i32,
    pub talkman: AiTalkman,
    pub action_manager: AiActionManager,
    pub blocked_cons: Vec<BlockedCon>,
    pub action_flags: u32,
    pub group_id: u32,
    pub path: Option<AiPath>,
    pub head_dir: Vec3,
    pub head_pos: Vec3,
    pub neck: Option<FrameId>,
    pub weapon_min_range: f32,
    pub weapon_max_range: f32,
    pub weapon_best_range: f32,
    pub weapon_rozptyl: f32,
    pub weapon_ready: f32,
    pub weapon_check_time: u32,
    pub weapon_changing: u8,
    pub weapon_state: i32,
    pub weapon_armed: bool,
    pub burst_duration: i32,
    pub pause_duration_range: i32,
    pub pause_duration: i32,
    pub burst_duration_range: i32,
    pub burst_end_time: u32,
    pub pause_end_time: u32,
    pub fire_area: AiFireArea,
    pub using_object: UsingObject,
    pub ghost: AiGhost,
    pub flee_from: Option<ActorId>,
    pub fight_target: Option<ActorId>,
    pub party_target: Option<ActorId>,
    pub party_time: u32,
    pub rng: EntityRng,
}

impl Default for AiEntity {
    fn default() -> Self {
        Self::new()
    }
}

impl AiEntity {
    /// Port of `C_entity::C_entity` (`0x005071a0`).
    pub fn new() -> Self {
        let mut properties = [0.5; HUMAN_PROPERTY_COUNT];
        properties[HUMAN_PROPERTY_SIGHT] = 0.5;
        properties[HUMAN_PROPERTY_HEARING] = 0.5;
        properties[HUMAN_PROPERTY_MORALE] = 0.5;
        Self {
            id: ActorId(1),
            actor_type: ACTOR_ENTITY,
            alive: true,
            action_state: HUMAN_ACTION_STAND,
            anim_blocking: false,
            anim_set: 0,
            anim_id: ANIM_BREATH01A,
            next_anim_id: 0,
            human_type: HUMAN_TYPE_CIVILIAN,
            human_flags: 0,
            properties,
            hit_ratio: 1.0,
            pos: Vec3::ZERO,
            dir: Vec3::FORWARD,
            last_velocity: Vec3::ZERO,
            velocity_ramp: 0.0,
            car: None,
            has_box: false,
            crouching: false,
            aimed: false,
            fire_held: false,
            shoot_active: false,
            shoot_dir: None,
            throw_dir: Vec3::ZERO,
            pose_target: None,
            right_hand_pos: None,
            right_hand_dir: None,
            left_hand_pos: None,
            left_hand_dir: None,
            weapon_model_pos: None,
            weapon_model_dir: None,
            move_coll: None,
            weapon_kind: WEAPON_KIND_FISTS,
            fire_step: 0,
            fire_actions: [FireAction {
                action: FIRE_ACTION_END,
                time: 0,
            }; 6],
            inventory: Inventory::new(),
            blob_log: AiBlobLog::default(),
            breathe_count: 0,
            reload_count: 0,
            shock_up_count: 0,
            dropped_items: Vec::new(),
            last_played_anim: None,
            instructions: Vec::new(),
            cur_command: 0,
            ai_priority: 0.0,
            source_code: Vec::new(),
            event_ids: HashMap::new(),
            triggered_events: Vec::new(),
            compact_block_active: false,
            vis_logs: AiVisLogs::default(),
            sensors: AiSensors::default(),
            logs: AiLogs::default(),
            character: AiCharacter::default(),
            look_pos: Vec3::FORWARD,
            walk_target: Vec3::ZERO,
            walk_dir: Vec3::ZERO,
            script_flags: ESCRIPTF_STOPPED,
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
            ai_flags: ENTITYF_NORETURNFROMPANIC,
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
            path: None,
            head_dir: Vec3::FORWARD,
            head_pos: Vec3::ZERO,
            neck: None,
            weapon_min_range: 0.0,
            weapon_max_range: 2.0,
            weapon_best_range: 1.5,
            weapon_rozptyl: 1.0,
            weapon_ready: 0.0,
            weapon_check_time: 0,
            weapon_changing: 0,
            weapon_state: 0,
            weapon_armed: false,
            burst_duration: 2000,
            pause_duration_range: 1000,
            pause_duration: 1000,
            burst_duration_range: 2000,
            burst_end_time: 0,
            pause_end_time: 0,
            fire_area: AiFireArea::default(),
            using_object: UsingObject::default(),
            ghost: AiGhost::default(),
            flee_from: None,
            fight_target: None,
            party_target: None,
            party_time: 0,
            rng: EntityRng::default(),
        }
    }

    /// Port of `C_entity::~C_entity` (`0x00507310`).
    pub fn destroy(&mut self) {
        self.action_manager.clear(true);
        self.sensors.destroy();
        self.vis_logs.init();
        self.logs.clear();
        self.fight_modes.invalidate();
        self.ghost.reset();
        self.substate_locks.clear();
        self.blocked_cons.clear();
        self.path = None;
        self.instructions.clear();
        self.source_code.clear();
        self.event_ids.clear();
        self.triggered_events.clear();
        self.blob_log.clear();
        self.flee_from = None;
        self.fight_target = None;
        self.party_target = None;
        self.using_object.active = false;
    }

    /// Port of ``C_entity::`scalar deleting destructor'`` (`0x005072f0`).
    ///
    /// Runs `destroy()` and honors the MSVC deleting flag (`(flags & 1) != 0`),
    /// returning `true` when the owning allocation would be freed.
    pub fn scalar_deleting_destructor(&mut self, flags: u32) -> bool {
        self.destroy();
        (flags & 1) != 0
    }

    /// Port of `C_entity::DuplicateFrom` (`0x00507490`).
    pub fn duplicate_from(&mut self, other: &Self) {
        // C_human::DuplicateFrom
        self.human_type = other.human_type;
        self.human_flags = other.human_flags;
        self.properties = other.properties;
        self.hit_ratio = sanitize_f32(other.hit_ratio);
        self.pos = other.pos;
        self.dir = other.dir;
        self.faction = other.faction;
        self.inventory = other.inventory.clone();
        self.weapon_kind = other.weapon_kind;
        self.character = other.character;

        // C_program::DuplicateProgramFrom
        self.instructions = other.instructions.clone();
        self.source_code = other.source_code.clone();
        self.event_ids = other.event_ids.clone();
        self.cur_command = 0;
        self.ai_priority = sanitize_f32(other.ai_priority);
    }

    /// Port of `C_entity::ResetState` (`0x00507c80`).
    pub fn reset_state(&mut self) {
        self.ai_state = ENTITY_STATE_SCRIPT;
        self.ai_substate = ENTITY_SUB_SCRIPT;
        self.ai_state_flags = 0;
        self.ai_flags = ENTITYF_NORETURNFROMPANIC;
        self.ai_state_param = 0.0;
        self.ai_state_priority = 0.0;
        self.logs.clear();
        self.sensors.destroy();
        self.vis_logs.init();
        self.action_manager.clear(false);
    }

    /// Port of `C_entity::ResetAfterBlock` (`0x00507d10`).
    pub fn reset_after_block(&mut self) {
        self.do_crouched(false);
        self.pose_null_rotate();
        self.blob_log.clear();
    }

    /// Port of `C_entity::SaveData` (`0x00507dd0`).
    ///
    /// Writes human data header + properties, entity format version byte (`1`),
    /// and program source code into `chunk`.
    pub fn save_data(&self, chunk: &mut ChunkWriter) -> bool {
        if self.source_code.len() > MAX_SOURCE_CODE_BYTES {
            return false;
        }
        // C_human::SaveData (version 6 + properties + human_type + pos/dir)
        chunk.write_u8(6);
        chunk.write_u32(self.human_type);
        chunk.write_u32(self.human_flags);
        chunk.write_f32(self.hit_ratio);
        for &prop in &self.properties {
            chunk.write_f32(prop);
        }
        chunk.write_f32(self.pos.x);
        chunk.write_f32(self.pos.y);
        chunk.write_f32(self.pos.z);
        chunk.write_f32(self.dir.x);
        chunk.write_f32(self.dir.y);
        chunk.write_f32(self.dir.z);

        // C_entity::SaveData version byte = 1
        chunk.write_u8(1);

        // C_program::SaveSourceCode
        chunk.write_u32(self.source_code.len() as u32);
        chunk.write_bytes(&self.source_code);
        true
    }

    /// Companion loader with atomic staging and allocation caps to verify `save_data`.
    pub fn load_data_staged(&mut self, bytes: &[u8]) -> bool {
        let mut r = ChunkReader::new(bytes);
        let Some(human_ver) = r.read_u8() else {
            return false;
        };
        if human_ver != 6 {
            return false;
        }
        let Some(human_type) = r.read_u32() else {
            return false;
        };
        let Some(human_flags) = r.read_u32() else {
            return false;
        };
        let Some(hit_ratio) = r.read_f32() else {
            return false;
        };
        let mut properties = [0.0f32; HUMAN_PROPERTY_COUNT];
        for slot in &mut properties {
            let Some(v) = r.read_f32() else { return false };
            *slot = v;
        }
        let (Some(px), Some(py), Some(pz)) = (r.read_f32(), r.read_f32(), r.read_f32()) else {
            return false;
        };
        let (Some(dx), Some(dy), Some(dz)) = (r.read_f32(), r.read_f32(), r.read_f32()) else {
            return false;
        };
        let Some(_entity_ver) = r.read_u8() else {
            return false;
        };
        let Some(src_len) = r.read_u32() else {
            return false;
        };
        let src_len = src_len as usize;
        if src_len > MAX_SOURCE_CODE_BYTES {
            return false;
        }
        let Some(src_slice) = r.read_bytes(src_len) else {
            return false;
        };
        let staged_source = src_slice.to_vec();

        // Atomic commit after full validation
        self.human_type = human_type;
        self.human_flags = human_flags;
        self.hit_ratio = hit_ratio;
        self.properties = properties;
        self.pos = Vec3::new(px, py, pz);
        self.dir = Vec3::new(dx, dy, dz);
        self.source_code = staged_source;
        true
    }

    /// Port of `C_entity::cbHitInfo` (`0x005080e0`).
    pub fn cb_hit_info(
        &mut self,
        _hit_type: i32,
        damage: f32,
        act: ActorId,
        world: &mut dyn AiWorldContext,
    ) {
        let dmg = sanitize_f32(damage);
        if let Some(rel) = self.logs.get_log(act).map(|l| l.relation) {
            if rel == LOGREL_ENEMY {
                self.event(act, ENTITY_EVENT_HIT_ENEMY, EventData::Damage(dmg), world);
                if dmg > 25.0 {
                    let now = world.game_time();
                    self.talkman.say(
                        12,
                        0,
                        0,
                        1000,
                        0,
                        30,
                        SAYF_ONCE | SAYF_RANDOM_DELAY | SAYF_FREE,
                        now,
                        &mut self.rng,
                    );
                }
            }
        }
    }

    /// Port of `C_entity::GetFaction` (`0x0051b030`).
    pub fn get_faction(&self) -> i32 {
        self.faction as i32
    }

    /// Port of `C_entity::GetFightModes` (`0x0051b040`).
    pub fn get_fight_modes(&self) -> &AiFightModes {
        &self.fight_modes
    }

    pub fn get_fight_modes_mut(&mut self) -> &mut AiFightModes {
        &mut self.fight_modes
    }

    /// Port of `C_entity::GetVisibleRange` (`0x00523c10`).
    pub fn get_visible_range(&self) -> f32 {
        self.character.get_zrak(&self.properties) * 200.0
    }

    /// Port of `C_entity::GetHearQuality` (`0x00523c30`).
    pub fn get_hear_quality(&self) -> f32 {
        self.character.get_sluch(&self.properties)
    }

    /// Port of `C_entity::GetHeadDir` (`0x00523c40`).
    pub fn get_head_dir(&self) -> Vec3 {
        self.head_dir
    }

    /// Port of `C_entity::GetHeadPos` (`0x00523c70`).
    pub fn get_head_pos(&self) -> Vec3 {
        self.head_pos
    }

    /// Port of `C_entity::ScriptSwitch` (`0x00523ca0`).
    pub fn script_switch(&mut self) {
        if self.ai_state != ENTITY_STATE_SCRIPT {
            return;
        }
        match self.ai_substate {
            ENTITY_SUB_SCRIPT
                if sanitize_f32(self.ai_priority) < sanitize_f32(self.ai_state_priority) =>
            {
                self.script_flags &= ESCRIPTF_KEEP_SCRIPT;
                self.compact_block_active = false;
                self.ai_substate = 1;
            }
            1 if sanitize_f32(self.ai_priority) > sanitize_f32(self.ai_state_priority) => {
                self.ai_substate = ENTITY_SUB_SCRIPT;
                if (self.script_flags & ESCRIPTF_JOB_DONE) != 0 {
                    self.script_flags |= ESCRIPTF_JOB_DONE2;
                }
            }
            _ => {}
        }
    }

    /// Port of `C_entity::ForceAI` (`0x00523d30`).
    pub fn force_ai(
        &mut self,
        state: u32,
        substate: u32,
        flags: u32,
        param: f32,
        world: &mut dyn AiWorldContext,
    ) {
        if sanitize_f32(self.ai_priority) >= 0.75 {
            return;
        }
        if self.ai_state == ENTITY_STATE_SCRIPT && state != ENTITY_STATE_SCRIPT {
            if self.has_box {
                self.has_box = false;
            }
            if (self.script_flags & ESCRIPTF_JOB_DONE) == 0 {
                world.death_human_talk(self.id);
            }
        }
        if (self.script_flags & ESCRIPTF_AZ_PO_PANICE) != 0
            && self.ai_state == ENTITY_STATE_PANIC
            && state != ENTITY_STATE_PANIC
        {
            return;
        }
        if (self.ai_state == ENTITY_STATE_SCRIPT && self.ai_substate == ENTITY_SUB_SCRIPT)
            || self.ai_state == ENTITY_STATE_1
        {
            if self.faction == ENTITY_FACTION_DEFAULT && state == ENTITY_STATE_PANIC {
                self.free_hand();
            }
            if self.ai_state != ENTITY_STATE_1 {
                self.triggered_events.push(EVENT_ENEMY_TO_AI);
            }
        }
        if self.ai_state != state && self.group_id != 0 {
            if state == ENTITY_STATE_FIGHT {
                world.group_under_attack(self.group_id, self.id, self.fight_target, 1.0);
            } else if state == ENTITY_STATE_PANIC {
                if let Some(flee) = self.flee_from {
                    if let Some(log) = self.logs.get_log(flee) {
                        if log.relation == LOGREL_ENEMY {
                            world.group_under_attack(self.group_id, self.id, Some(flee), 1.0);
                        }
                    }
                }
            }
        }
        if self.ai_state != state {
            self.ai_state_flags = flags;
            if self.anim_set == 3 {
                self.do_shock_up();
            }
            self.anim_set = 0;
            self.pose_null_rotate();
        }
        self.ai_state = state;
        self.ai_substate = substate as i32;
        self.ai_state_priority = 1.0;
        self.ai_state_param = sanitize_f32(param);
    }

    /// Port of `C_entity::isFakeScript` (`0x00523ed0`).
    pub fn is_fake_script(&mut self) -> bool {
        let count = self.instructions.len();
        if self.cur_command >= count {
            self.ai_priority = 0.0;
            return true;
        }
        let label_idx: Option<usize> = match self.instructions[self.cur_command].command {
            CMD_LABEL => Some(self.cur_command),
            CMD_GOTO => {
                if self.cur_command > 1 {
                    Some(self.cur_command - 2)
                } else {
                    None
                }
            }
            CMD_WAIT => {
                if self.cur_command > 0 {
                    Some(self.cur_command - 1)
                } else {
                    None
                }
            }
            _ => None,
        };
        if let Some(label) = label_idx {
            if label + 2 < count
                && self.instructions[label].command == CMD_LABEL
                && self.instructions[label + 1].command == CMD_WAIT
                && self.instructions[label + 2].command == CMD_GOTO
            {
                let label_name = match &self.instructions[label].param {
                    ScriptParam::Text(s) => s.as_str(),
                    _ => "",
                };
                let goto_name = match &self.instructions[label + 2].param {
                    ScriptParam::Goto { label } => label.as_str(),
                    ScriptParam::Text(s) => s.as_str(),
                    _ => "",
                };
                if !goto_name.is_empty() && goto_name.eq_ignore_ascii_case(label_name) {
                    return true;
                }
            }
        }
        false
    }

    /// Port of `C_entity::ForceScript` (`0x00523f80`).
    pub fn force_script(&mut self, keep_running: bool, world: &mut dyn AiWorldContext) -> bool {
        if self.ai_state == ENTITY_STATE_SCRIPT && keep_running {
            return true;
        }
        if self.faction == ENTITY_FACTION_DEFAULT
            && self.ai_state == ENTITY_STATE_PANIC
            && (self.ai_flags & ENTITYF_NORETURNFROMPANIC) != 0
        {
            return false;
        }
        world.follow_event(3, self.id);
        if self.is_fake_script() {
            return false;
        }
        if self.anim_set == 3 {
            self.do_shock_up();
        }
        self.anim_set = 0;
        self.triggered_events.push(EVENT_ENEMY_TO_SCRIPT);
        self.ai_state = ENTITY_STATE_SCRIPT;
        self.ai_substate = ENTITY_SUB_SCRIPT;
        self.ai_state_flags = 0;
        self.ai_state_priority = 0.0;
        self.do_aimed(false);
        self.action_manager.clear(false);
        self.do_breath();
        self.pose_null_rotate();
        self.do_aimed(false);
        self.command_state = 0;
        if !keep_running && (self.script_flags & ESCRIPTF_NONEXT) != 0 {
            self.script_flags &= !ESCRIPTF_NONEXT;
            self.script_flags |= ESCRIPTF_NEXT;
        }
        true
    }

    /// Port of `C_entity::Event` (`0x005240a0`).
    pub fn event(
        &mut self,
        act: ActorId,
        id: u32,
        data: EventData,
        world: &mut dyn AiWorldContext,
    ) {
        let now = world.game_time();
        let dmg = match data {
            EventData::Damage(d) => Some(d),
            _ => None,
        };
        self.logs.event(act, id, dmg, now);

        match id {
            ENTITY_EVENT_ATTACKED => {
                if self.group_id != 0 {
                    world.group_under_attack(self.group_id, self.id, Some(act), 50.0);
                    match self.faction {
                        ENTITY_FACTION_DEFAULT => {
                            self.talkman
                                .say(0xb, 0, 0, 500, 500, 50, 70, now, &mut self.rng);
                        }
                        ENTITY_FACTION_3
                        | ENTITY_FACTION_MAFIOSO
                        | ENTITY_FACTION_5
                        | ENTITY_FACTION_ARMED_DRIVER
                            if self.ai_state != ENTITY_STATE_PANIC =>
                        {
                            self.talkman
                                .say(5, 0, 0, 1000, 2000, 75, 70, now, &mut self.rng);
                        }
                        _ => {}
                    }
                }
            }
            ENTITY_EVENT_AVOID => {
                if !self.action_manager.has_action(AIACTION_STEPAWAY, false) {
                    if let Some(base_uid) = self.action_manager.get_base_job().map(|j| j.uid) {
                        let step = self.action_manager.make_action(
                            AIACTION_STEPAWAY,
                            base_uid,
                            0,
                            ActionParams::StepAway(Box::new(AiStepAwayParams {
                                pos: Vec3::ZERO,
                                state: 0,
                                actor: act,
                            })),
                        );
                        self.action_manager.add_modifier(step);
                    }
                }
            }
            ENTITY_EVENT_STEP_AWAY => {
                if !self.action_manager.has_action(AIACTION_STEPAWAY, false) {
                    if let Some(job) = self.action_manager.get_base_job() {
                        if job.action_type == AIACTION_FOLLOW {
                            let uid = job.uid;
                            let step = self.action_manager.make_action(
                                AIACTION_STEPAWAY,
                                uid,
                                0,
                                ActionParams::StepAway(Box::new(AiStepAwayParams {
                                    pos: Vec3::ZERO,
                                    state: 0,
                                    actor: act,
                                })),
                            );
                            self.action_manager.add_modifier(step);
                        }
                    }
                }
            }
            ENTITY_EVENT_STRAFE => {
                let strafe = self.action_manager.make_action(
                    AIACTION_STRAFE,
                    0,
                    now,
                    ActionParams::Strafe(Box::new(AiStrafeParams {
                        pos: self.pos,
                        radius_sq: 0.25,
                        flags: 64,
                        time: now,
                        duration: 1000,
                    })),
                );
                self.action_manager.add_job(strafe);
            }
            ENTITY_EVENT_SNIFF => {
                if let EventData::Blob(blob) = data {
                    let con = AiSmellContact {
                        first_time: now,
                        time: now,
                        state: SENSE_CON_NEW,
                        blob: Some(blob),
                        act: blob.actor.or(Some(act)),
                        level: 1.0,
                        level_change: 0.0,
                    };
                    self.sensors.new_smell_con(con);
                }
            }
            ENTITY_EVENT_POLICE_LEAVE => {
                if self.ai_state == ENTITY_STATE_POLICE {
                    if let Some(action) = world.police_action_for_entity(self.id) {
                        if (action.flags & POLICEACT_F_NO_CAR) != 0
                            && (self.car.is_some()
                                || !self.alive
                                || (self.action_state != HUMAN_ACTION_STAND
                                    && self.action_state != HUMAN_ACTION_WALK
                                    && self.action_state != HUMAN_ACTION_CAR)
                                || self.anim_blocking)
                        {
                            return;
                        }
                    }
                    self.action_manager.clear(false);
                    self.ai_substate = ENTITY_SUB_POLICE_IDLE;
                    self.ai_state_flags |= AISTATEF_DISMISSED;
                }
            }
            ENTITY_EVENT_DISMISS => {
                self.ai_state_flags |= AISTATEF_DISMISSED;
            }
            ENTITY_EVENT_POLICE_KILL => {
                if let Some(action) = world.police_action_for_entity(self.id) {
                    if action.state == POLICEACT_ENDED {
                        world.police_restart_action(action.id);
                    }
                    if let Some(suspect) = action.suspect {
                        let sub = if self.car.is_some() {
                            ENTITY_SUB_POLICE_FIRE as u32
                        } else {
                            ENTITY_SUB_POLICE_FIGHT as u32
                        };
                        self.spawn_police_internal(suspect, sub, 0, 0.0, action.id, world);
                    }
                }
            }
            ENTITY_EVENT_POLICE_ARREST => {
                if let Some(action) = world.police_action_for_entity(self.id) {
                    if action.state == POLICEACT_ENDED {
                        world.police_restart_action(action.id);
                    }
                    if let Some(suspect) = action.suspect {
                        let sub = if self.car.is_some() {
                            ENTITY_SUB_POLICE_IN_CAR as u32
                        } else {
                            ENTITY_SUB_POLICE_ACTION as u32
                        };
                        self.spawn_police_internal(suspect, sub, 0, 0.0, action.id, world);
                    }
                }
            }
            ENTITY_EVENT_POLICE_GET_OUT => {
                if self.ai_state == ENTITY_STATE_POLICE {
                    self.ai_substate = ENTITY_SUB_POLICE_GET_OUT;
                }
            }
            ENTITY_EVENT_POLICE_TO_CAR => {
                if self.ai_state == ENTITY_STATE_POLICE {
                    self.ai_substate = ENTITY_SUB_POLICE_TO_CAR;
                }
            }
            ENTITY_EVENT_POLICE_NOCAR => {
                if self.ai_state == ENTITY_STATE_POLICE {
                    if let Some(action) = world.police_action_for_entity(self.id) {
                        if action.car.is_some() {
                            self.ai_substate = ENTITY_SUB_POLICE_RIDE;
                            return;
                        }
                    }
                    self.event(self.id, ENTITY_EVENT_POLICE_LEAVE, EventData::None, world);
                }
            }
            ENTITY_EVENT_POLICE_CALL => {
                let caller = match data {
                    EventData::Caller(c) => c as i32,
                    _ => -1,
                };
                if self.ai_state == ENTITY_STATE_POLICE {
                    if let Some(action) = world.police_action_for_entity(self.id) {
                        if action.car.is_none() {
                            if self.ai_substate != ENTITY_SUB_POLICE_CALL {
                                let phones = world.telephones();
                                let phone_pos = if caller >= 0 && (caller as usize) < phones.len() {
                                    phones[caller as usize]
                                } else {
                                    Vec3::ZERO
                                };
                                let call_job = self.action_manager.make_action(
                                    AIACTION_POLICECALL,
                                    0,
                                    now,
                                    ActionParams::PoliceCall(Box::new(AiPoliceCallParams {
                                        pos: phone_pos,
                                        phone_pos,
                                        deadline: now.saturating_add(20000),
                                        next_check: now,
                                        phone: caller,
                                        state: POLICECALL_STATE_WALK,
                                        way_mode: ENTITY_AI_WEBF,
                                        path: None,
                                    })),
                                );
                                self.action_manager.new_job(call_job);
                            }
                            self.ai_substate = ENTITY_SUB_POLICE_CALL;
                        }
                    }
                }
            }
            ENTITY_EVENT_POLICE_PATROL => {
                if let EventData::Actor(target) = data {
                    if act != self.id {
                        if let Some(job) = self.action_manager.get_base_job_mut() {
                            if let ActionParams::PoliceAction(p) = &mut job.params {
                                if p.target == target {
                                    p.warn_time = now.saturating_add(1000);
                                }
                            }
                        }
                    }
                }
            }
            ENTITY_EVENT_POLICE_RELEASE => {
                if self.ai_state == ENTITY_STATE_POLICE {
                    if let EventData::Actor(target) = data {
                        if let Some(action) = world.police_action_for_entity(self.id) {
                            if action.suspect == Some(target) {
                                world.police_escalate_kill(target);
                            }
                        }
                    }
                }
            }
            ENTITY_EVENT_THROWN_FROM_CAR => {
                if self.ai_state == ENTITY_STATE_POLICE {
                    if let Some(action) = world.police_action_for_entity(self.id) {
                        if action.state == POLICEACT_ENDED && action.suspect != Some(act) {
                            self.ai_state_flags &= !AISTATEF_DISMISSED;
                        } else {
                            world.police_set_action_flag(action.id, POLICEACT_F_RESTART);
                        }
                    }
                }
            }
            ENTITY_EVENT_IN_FIRE_LINE => {
                self.ai_state_flags |= AISTATEF_IN_FIRE_LINE;
            }
            _ => {}
        }
    }

    /// Port of `C_entity::WeaponChoose(void)` (`0x00527c70`).
    pub fn weapon_choose(&mut self, world: &dyn AiWorldContext) {
        if !self.alive {
            return;
        }
        let mut id = self.inventory.right_hand.id;
        let item_for_timing: ItemDef;
        let ammo: u32;
        let spare: i32;

        if id == 0 && self.weapon_state != 3 {
            let weapons = self.inventory.have_items(ITEMF_WEAPON);
            for w in &weapons {
                let (a, s) = self.inventory.get_ammo_by_id(w.id);
                if a > 0 || s > 0 {
                    id = w.id;
                    let (_, dropped) = self.inventory.select_by_id(id);
                    self.dropped_items.extend(dropped);
                    self.weapon_changing = 0xf;
                    let item = self.inventory.get_weapon_in_right_hand();
                    self.weapon_kind = item.kind;
                    let (cur_ammo, cur_spare) = self.inventory.get_ammo();
                    self.weapon_min_range = item.min_range;
                    self.weapon_max_range = item.range;
                    self.weapon_best_range = item.best_range;
                    self.weapon_rozptyl = item.accuracy;
                    self.weapon_armed = true;
                    self.weapon_ready = 0.0;
                    self.weapon_state = 4;
                    self.weapon_timing_setup(id, world);
                    self.weapon_choose_timing(&item, cur_ammo, cur_spare, world);
                    return;
                }
            }
            let melees = self.inventory.have_items(ITEMF_MELEE);
            let item = if let Some(m) = melees.first() {
                id = m.id;
                let (_, dropped) = self.inventory.select_by_id(id);
                self.dropped_items.extend(dropped);
                let it = self.inventory.get_weapon_in_right_hand();
                self.weapon_kind = it.kind;
                it
            } else {
                self.weapon_kind = WEAPON_KIND_FISTS;
                self.inventory.get_item_def(GAMEITEM_NONE)
            };
            self.weapon_min_range = item.min_range;
            self.weapon_max_range = item.range;
            self.weapon_best_range = item.best_range;
            self.weapon_rozptyl = item.accuracy;
            self.weapon_armed = false;
            self.weapon_ready = 0.0;
            if self.weapon_state != 6 {
                self.weapon_state = if self.weapon_state == 2 { 6 } else { 3 };
            }
            self.weapon_timing_setup(id, world);
            if let Some((st, _)) = self.has_locked_substate(ENTITY_STATE_FIGHT) {
                if (5..=7).contains(&st) {
                    self.unlock_substate(ENTITY_STATE_FIGHT);
                }
            }
            return;
        }

        if self.weapon_kind > WEAPON_KIND_FISTS && self.weapon_kind <= WEAPON_KIND_SMG {
            self.weapon_changing = 0;
            if self.weapon_state == 2 {
                self.weapon_state = 4;
            }
            if self.weapon_state == 1 {
                let melees = self.inventory.have_items(ITEMF_MELEE);
                if let Some(m) = melees.first() {
                    let mid = m.id;
                    let (_, dropped) = self.inventory.select_by_id(mid);
                    self.dropped_items.extend(dropped);
                    let item = self.inventory.get_weapon_in_right_hand();
                    self.weapon_kind = item.kind;
                    self.weapon_min_range = item.min_range;
                    self.weapon_max_range = item.range;
                    self.weapon_best_range = item.best_range;
                    self.weapon_rozptyl = item.accuracy;
                    self.weapon_armed = false;
                    self.weapon_ready = 0.0;
                    self.weapon_state = 3;
                    self.weapon_timing_setup(mid, world);
                }
                let hands = self.inventory.get_item_def(GAMEITEM_NONE);
                self.do_holster();
                self.weapon_min_range = hands.min_range;
                self.weapon_max_range = hands.range;
                self.weapon_best_range = hands.best_range;
                self.weapon_rozptyl = hands.accuracy;
                self.weapon_armed = false;
                self.weapon_ready = 0.0;
                self.weapon_state = 3;
                self.weapon_timing_setup(0, world);
                if let Some((st, _)) = self.has_locked_substate(ENTITY_STATE_FIGHT) {
                    if (5..=7).contains(&st) {
                        self.unlock_substate(ENTITY_STATE_FIGHT);
                    }
                }
                return;
            }
            self.weapon_armed = true;
            item_for_timing = self.inventory.get_weapon_in_right_hand();
            let (a, s) = self.inventory.get_ammo();
            ammo = a;
            spare = s;
        } else {
            if self.weapon_state == 1 {
                self.weapon_state = 3;
            }
            if self.weapon_state == 2 {
                let weapons = self.inventory.have_items(ITEMF_WEAPON);
                if let Some(w) = weapons.first() {
                    let wid = w.id;
                    let (a, s) = self.inventory.get_ammo_by_id(wid);
                    if a > 0 || s > 0 {
                        let (_, dropped) = self.inventory.select_by_id(wid);
                        self.dropped_items.extend(dropped);
                        self.weapon_changing = 0xf;
                        let item = self.inventory.get_weapon_in_right_hand();
                        self.weapon_kind = item.kind;
                        let (cur_ammo, cur_spare) = self.inventory.get_ammo();
                        self.weapon_min_range = item.min_range;
                        self.weapon_max_range = item.range;
                        self.weapon_best_range = item.best_range;
                        self.weapon_rozptyl = item.accuracy;
                        self.weapon_armed = true;
                        self.weapon_ready = 0.0;
                        self.weapon_state = 4;
                        self.weapon_timing_setup(wid, world);
                        self.weapon_choose_timing(&item, cur_ammo, cur_spare, world);
                        return;
                    }
                }
                self.weapon_state = 6;
            }
            self.weapon_armed = false;
            self.weapon_ready = 0.0;
            if self.weapon_changing == 0 {
                if let Some((st, _)) = self.has_locked_substate(ENTITY_STATE_FIGHT) {
                    if (5..=7).contains(&st) {
                        self.unlock_substate(ENTITY_STATE_FIGHT);
                    }
                }
            }
            return;
        }

        self.weapon_choose_timing(&item_for_timing, ammo, spare, world);
    }

    fn weapon_choose_timing(
        &mut self,
        item: &ItemDef,
        ammo: u32,
        spare: i32,
        world: &dyn AiWorldContext,
    ) {
        let now = world.game_time();
        if self.weapon_check_time.saturating_add(500) < now {
            self.weapon_check_time = now & 0x0fff_ffff;
            if ammo == 0 {
                if spare <= 0 {
                    self.weapon_ready = 1.0;
                    self.weapon_armed = false;
                    self.do_holster();
                    return;
                }
                if self.fire_actions[0].action == FIRE_ACTION_RELOAD {
                    self.weapon_ready = 1.0;
                    return;
                }
                self.do_reload();
            }
            let mut total: u64 = 0;
            for fa in &item.fire {
                if fa.action != FIRE_ACTION_RELOAD && fa.action != FIRE_ACTION_END {
                    total = total.saturating_add(fa.time as u64);
                }
                if fa.action == FIRE_ACTION_END {
                    break;
                }
            }
            let scaled = (total.saturating_mul(ammo as u64)) as f32 / 4000.0;
            self.weapon_ready = sanitize_f32(1.0 - scaled).clamp(0.0, 1.0);
        }
    }

    /// Port of `C_entity::WeaponChoose(unsigned int)` (`0x00528370`).
    pub fn weapon_choose_by_id(&mut self, id: u32, world: &dyn AiWorldContext) -> bool {
        if self.inventory.right_hand.id == id {
            return true;
        }
        let items = self.inventory.have_items(ITEMF_WEAPON | ITEMF_MELEE);
        if items.is_empty() {
            return false;
        }
        for it in items {
            if it.id == id {
                let (_, dropped) = self.inventory.select_by_id(it.id);
                self.dropped_items.extend(dropped);
                self.weapon_changing = 0;
                self.weapon_check_time = 0;
                let def = self.inventory.get_item_def(it.id);
                self.weapon_kind = def.kind;
                self.weapon_min_range = def.min_range;
                self.weapon_max_range = def.range;
                self.weapon_best_range = def.best_range;
                self.weapon_rozptyl = def.accuracy;
                if (def.flags & ITEMF_WEAPON) != 0 {
                    self.weapon_armed = true;
                    self.weapon_ready = 0.0;
                    self.weapon_state = 4;
                } else {
                    self.weapon_armed = false;
                    self.weapon_ready = 0.0;
                    self.weapon_state = 3;
                }
                self.weapon_timing_setup(it.id, world);
                return true;
            }
        }
        false
    }

    /// Port of `C_entity::WeaponGetMaxRange` (`0x005285c0`).
    pub fn weapon_get_max_range(&self) -> f32 {
        self.weapon_max_range
    }

    /// Port of `C_entity::WeaponGetBestRange` (`0x005285d0`).
    pub fn weapon_get_best_range(&self) -> f32 {
        self.weapon_best_range
    }

    /// Port of `C_entity::WeaponGetRozptyl` (`0x005285e0`).
    pub fn weapon_get_rozptyl(&self) -> f32 {
        self.weapon_rozptyl
    }

    /// Port of `C_entity::WeaponGetReady` (`0x005285f0`).
    pub fn weapon_get_ready(&self) -> f32 {
        self.weapon_ready
    }

    /// Port of `C_entity::WeaponIsArmed` (`0x00528600`).
    pub fn weapon_is_armed(&self) -> bool {
        self.weapon_armed
    }

    /// Port of `C_entity::WeaponGetInfo` (`0x00528610`).
    pub fn weapon_get_info(&mut self) {
        let item = self.inventory.get_weapon_in_right_hand();
        self.weapon_min_range = item.min_range;
        self.weapon_max_range = item.range;
        self.weapon_best_range = item.best_range;
        self.weapon_rozptyl = item.accuracy;
        if self.weapon_kind > WEAPON_KIND_FISTS && self.weapon_kind <= WEAPON_KIND_SMG {
            self.weapon_armed = true;
            self.weapon_ready = 0.0;
        } else {
            self.weapon_armed = false;
            self.weapon_ready = 0.0;
        }
    }

    /// Port of `C_entity::Do_Shoot_Timed` (`0x00528680`).
    pub fn do_shoot_timed(
        &mut self,
        shoot: bool,
        dir: Option<Vec3>,
        act: Option<ActorId>,
        world: &dyn AiWorldContext,
    ) {
        let time = world.game_time();
        if shoot {
            if let Some(target) = act {
                if let Some(t) = world.actor_type(target) {
                    if t == ACTOR_PLAYER || t == ACTOR_ENTITY {
                        let step_action = self
                            .fire_actions
                            .get(self.fire_step)
                            .map(|f| f.action)
                            .unwrap_or(FIRE_ACTION_END);
                        if world.actor_vehicle_action(target) != 0 || step_action != FIRE_ACTION_END
                        {
                            return;
                        }
                    }
                }
            }
            if self.burst_end_time < time {
                if self.pause_end_time < time {
                    let b_rnd = self.rng.rnd(self.burst_duration_range.max(0) as u32);
                    let b_dur = self.burst_duration.max(0) as u32;
                    self.burst_end_time = time.saturating_add(b_dur).saturating_add(b_rnd);
                    let p_rnd = self.rng.rnd(self.pause_duration_range.max(0) as u32);
                    let p_dur = self.pause_duration.max(0) as u32;
                    self.pause_end_time = self
                        .burst_end_time
                        .saturating_add(p_dur)
                        .saturating_add(p_rnd);
                }
            } else {
                self.do_shoot(true, dir);
            }
        } else {
            self.do_shoot(false, None);
        }
    }

    /// Port of `C_entity::WeaponTimingSetup` (`0x00528750`).
    pub fn weapon_timing_setup(&mut self, id: u32, world: &dyn AiWorldContext) {
        match self.weapon_kind {
            WEAPON_KIND_PISTOL => {
                self.burst_duration = 600;
                self.pause_duration_range = 1000;
                self.pause_duration = 1000;
                self.burst_duration_range = 1500;
            }
            WEAPON_KIND_RIFLE => {
                self.burst_duration = 2000;
                self.pause_duration_range = 1000;
                self.pause_duration = 2500;
                self.burst_duration_range = 3000;
            }
            WEAPON_KIND_SMG => {
                if id == GAMEITEM_THOMPSON {
                    self.burst_duration = 2000;
                    self.pause_duration_range = 750;
                    self.pause_duration = 1500;
                    self.burst_duration_range = 2000;
                } else {
                    self.burst_duration = 1000;
                    self.pause_duration_range = 500;
                    self.pause_duration = 2000;
                    self.burst_duration_range = 3000;
                }
            }
            _ => {
                self.burst_duration = 2500;
                self.pause_duration_range = 1500;
                self.pause_duration = 1000;
                self.burst_duration_range = 2000;
            }
        }
        let time = world.game_time();
        let b_rnd = self.rng.rnd(self.burst_duration_range.max(0) as u32);
        let p_rnd = self.rng.rnd(self.pause_duration_range.max(0) as u32);
        self.burst_end_time = time
            .saturating_add(self.burst_duration.max(0) as u32)
            .saturating_add(b_rnd);
        self.pause_end_time = self
            .burst_end_time
            .saturating_add(self.pause_duration.max(0) as u32)
            .saturating_add(p_rnd);
    }

    /// Port of `C_entity::InvalidateActor` (`0x00528890`).
    pub fn invalidate_actor(&mut self, act: ActorId, world: &mut dyn AiWorldContext) {
        if !world.actor_has_frame(act) {
            return;
        }
        self.sensors.cancel_visual_con(act);
        self.sensors.cancel_sound_con(act, 1);
        self.sensors.cancel_sound_con(act, 2);
        self.sensors.cancel_sound_con(act, 3);
        self.sensors.cancel_sound_con(act, 4);
        self.sensors.cancel_smell_con(act);
        self.logs.destroy(act);
        let is_player = world.actor_type(act) == Some(ACTOR_PLAYER);
        self.vis_logs.del_entity(act, is_player);
        if self.ai_state == ENTITY_STATE_POLICE
            && matches!(
                world.actor_type(act),
                Some(ACTOR_PLAYER) | Some(ACTOR_ENTITY) | Some(ACTOR_CAR)
            )
        {
            world.police_invalidate_actor(act);
        }
        if self.fight_modes.get_enemy() == Some(act) {
            self.fight_modes.invalidate();
        }
        self.move_coll = None;
        if self.flee_from == Some(act) {
            self.flee_from = None;
        }
        if self.fight_target == Some(act) {
            self.fight_target = None;
        }
        let current_target = self.get_target_internal();
        self.action_manager.invalidate(act);
        self.ghost.invalidate(act);
        if current_target == Some(act) {
            self.action_manager.clear(false);
        }
    }

    /// Port of `C_entity::InvalidateSelf` (`0x005289b0`).
    pub fn invalidate_self(&mut self, world: &dyn AiWorldContext) {
        self.neck = world
            .find_child_frame(self.id, "Neck")
            .or_else(|| world.find_child_frame(self.id, "neck"));
    }

    /// Port of `C_entity::CanSafeShoot` (`0x005289f0`).
    pub fn can_safe_shoot(
        &self,
        act: ActorId,
        ignore_rel3: bool,
        ignore_rel2: bool,
        world: &mut dyn AiWorldContext,
    ) -> bool {
        let Some(target) = world.actor_world_pos(act) else {
            return true;
        };
        let pos = self.pos;
        let diff = target.sub(pos);
        let len = diff.magnitude() + 0.0001;
        let dir = diff.scale(safe_div(1.0, len));
        let cos_limit = if len > 3.0 {
            sanitize_f32(self.weapon_get_rozptyl() * 0.0008 / PI + 0.17).cos()
        } else {
            0.0
        };

        for entry in &self.vis_logs.entries {
            let Some(other) = entry.actor else { continue };
            if other == act {
                continue;
            }
            let Some(other_type) = world.actor_type(other) else {
                continue;
            };
            if other_type != ACTOR_PLAYER && other_type != ACTOR_ENTITY {
                continue;
            }
            let Some(rel) = self.logs.has_log(other) else {
                continue;
            };
            let should_check = match rel {
                LOGREL_ENEMY => false,
                LOGREL_NEUTRAL => !ignore_rel3,
                LOGREL_SUSPECT => !ignore_rel2,
                LOGREL_FRIEND => true,
                _ => false,
            };
            if !should_check {
                continue;
            }
            let Some(other_pos) = world.actor_world_pos(other) else {
                continue;
            };
            let odiff = other_pos.sub(pos);
            let olen = odiff.magnitude() + 0.0001;
            let odir = odiff.scale(safe_div(1.0, olen));
            if olen - len > 1.0 {
                continue;
            }
            if dir.dot(odir) > cos_limit {
                if other_type == ACTOR_ENTITY {
                    world.emit_entity_event(other, self.id, ENTITY_EVENT_IN_FIRE_LINE);
                }
                return false;
            }
        }
        true
    }

    /// Port of `C_entity::TraceHuman` (`0x00529030`).
    pub fn trace_human(&self, human: ActorId, world: &dyn AiWorldContext) -> Option<AiBlob> {
        let pos = self.pos;
        for i in 0..16 {
            if let Some(blob) = world.actor_blob(human, i) {
                let dir = blob.pos.sub(pos);
                if world.test_line_h(pos, dir).is_none() {
                    return Some(blob);
                }
            }
        }
        None
    }

    /// Port of `C_entity::AddUsingObject` (`0x00529100`).
    pub fn add_using_object(&mut self, world: &mut dyn AiWorldContext) {
        if let Some(&action) = self.event_ids.get(&EVENT_USE_AB) {
            self.using_object = UsingObject {
                pos: Vec3::new(0.0, 1.0, 0.0),
                radius_sq: 0.7,
                flags: 0,
                actor: Some(self.id),
                item: GameItem {
                    id: GAMEITEM_SPECIAL_ACTION,
                    clip_out: 0,
                    ammo_loaded: action,
                    ammo_spare: 0,
                },
                active: true,
            };
            world.register_using_object(self.using_object);
        }
    }

    /// Port of `C_entity::StateSwitcher` (`0x005291d0`).
    pub fn state_switcher(&mut self, world: &mut dyn AiWorldContext) {
        if (self.ai_flags & ENTITYF_NOSTATESWITCH) != 0 {
            return;
        }
        if self.has_locked_state() {
            let fear = self.logs.get_max_fear_character().map(|l| l.character);
            let angry = self.logs.get_max_angry_character().map(|l| l.character);
            self.flee_from = fear;
            self.fight_target = angry;
            return;
        }
        let fear = self.logs.get_max_fear_character().copied();
        let angry = self.logs.get_max_angry_character().copied();
        let death = self.logs.get_max_death_character().copied();
        self.flee_from = fear.map(|l| l.character);
        self.fight_target = angry.map(|l| l.character);

        match self.faction {
            ENTITY_FACTION_DEFAULT => {
                if let Some(f) = fear {
                    if f.fear > 1.0 {
                        if let Some((sub, t)) = self.has_locked_substate(ENTITY_STATE_PANIC) {
                            self.force_ai(ENTITY_STATE_PANIC, sub, 0, t, world);
                        } else {
                            self.force_ai(
                                ENTITY_STATE_PANIC,
                                ENTITY_SUB_PANIC_RUNAWAY,
                                0,
                                0.0,
                                world,
                            );
                        }
                        return;
                    }
                    if f.fear > 0.4 {
                        if let Some((sub, t)) = self.has_locked_substate(ENTITY_STATE_PANIC) {
                            self.force_ai(ENTITY_STATE_PANIC, sub, 0, t, world);
                        } else {
                            self.force_ai(
                                ENTITY_STATE_PANIC,
                                ENTITY_SUB_PANIC_FREEZE,
                                0,
                                0.0,
                                world,
                            );
                        }
                        return;
                    }
                }
                if (self.script_flags & ESCRIPTF_IGNORE_CORPSE) == 0 {
                    if let Some(d) = death {
                        if d.ohrozeni > 0.5 {
                            self.flee_from = Some(d.character);
                            if let Some((sub, t)) = self.has_locked_substate(ENTITY_STATE_PANIC) {
                                self.force_ai(ENTITY_STATE_PANIC, sub, 0, t, world);
                            } else {
                                self.force_ai(
                                    ENTITY_STATE_PANIC,
                                    ENTITY_SUB_PANIC_RUNAWAY,
                                    0,
                                    0.0,
                                    world,
                                );
                            }
                            return;
                        }
                    }
                }
                self.flee_from = None;
                self.fight_target = None;
                self.force_script(true, world);
            }
            ENTITY_FACTION_MAFIOSO | ENTITY_FACTION_5 | ENTITY_FACTION_ARMED_DRIVER => {
                if let (Some(f), Some(a)) = (fear, angry) {
                    let diff = sanitize_f32(a.anger - f.fear);
                    let (hi, lo) = Self::relation_thresholds(a.relation);
                    if diff > hi {
                        let (sub, t) = self
                            .has_locked_substate(ENTITY_STATE_FIGHT)
                            .unwrap_or((0, 0.0));
                        if matches!(
                            sub,
                            ENTITY_SUB_FIGHT_DOGFIGHT
                                | ENTITY_SUB_FIGHT_GUARD
                                | ENTITY_SUB_FIGHT_GUARD_STAND
                                | ENTITY_SUB_FIGHT_GUARD_NOHOSTILE
                        ) {
                            self.fight_modes.set_enemy(self.fight_target);
                        }
                        self.force_ai(ENTITY_STATE_FIGHT, sub, 0, t, world);
                        return;
                    }
                    if diff < lo {
                        if let Some((sub, t)) = self.has_locked_substate(ENTITY_STATE_PANIC) {
                            self.force_ai(ENTITY_STATE_PANIC, sub, 0, t, world);
                        } else {
                            self.force_ai(
                                ENTITY_STATE_PANIC,
                                ENTITY_SUB_PANIC_RUNAWAY,
                                0,
                                0.0,
                                world,
                            );
                        }
                        return;
                    }
                } else if (self.script_flags & ESCRIPTF_IGNORE_CORPSE) == 0 {
                    if let Some(d) = death {
                        if d.ohrozeni > 0.5 {
                            if let Some((sub, t)) = self.has_locked_substate(ENTITY_STATE_HOSTILE) {
                                if t < 1_000_000.0 {
                                    self.force_ai(ENTITY_STATE_HOSTILE, sub, 0, t, world);
                                }
                            } else {
                                self.force_ai(
                                    ENTITY_STATE_HOSTILE,
                                    ENTITY_SUB_HOSTILE_SEARCH,
                                    0,
                                    40.0,
                                    world,
                                );
                            }
                            return;
                        }
                    }
                }
                self.flee_from = None;
                self.fight_target = None;
                let _ = self.logs.get_max_ohrozeni();
                self.force_script(true, world);
            }
            ENTITY_FACTION_3 => {
                if let (Some(f), Some(a)) = (fear, angry) {
                    let diff = sanitize_f32(a.anger - f.fear);
                    let (hi, lo) = Self::relation_thresholds(a.relation);
                    if diff > hi && a.relation != LOGREL_FRIEND {
                        let (sub, t) = self
                            .has_locked_substate(ENTITY_STATE_FIGHT)
                            .unwrap_or((0, 0.0));
                        if matches!(
                            sub,
                            ENTITY_SUB_FIGHT_DOGFIGHT
                                | ENTITY_SUB_FIGHT_GUARD
                                | ENTITY_SUB_FIGHT_GUARD_STAND
                                | ENTITY_SUB_FIGHT_GUARD_NOHOSTILE
                        ) {
                            self.fight_modes.set_enemy(self.fight_target);
                        }
                        self.force_ai(ENTITY_STATE_FIGHT, sub, 0, t, world);
                        return;
                    }
                    if diff < lo {
                        if let Some((sub, t)) = self.has_locked_substate(ENTITY_STATE_PANIC) {
                            self.force_ai(ENTITY_STATE_PANIC, sub, 0, t, world);
                        } else {
                            self.force_ai(
                                ENTITY_STATE_PANIC,
                                ENTITY_SUB_PANIC_RUNAWAY,
                                0,
                                0.0,
                                world,
                            );
                        }
                        return;
                    }
                }
                self.flee_from = None;
                self.fight_target = None;
                if let Some((sub, t)) = self.has_locked_substate(ENTITY_STATE_HOSTILE) {
                    if t < 1_000_000.0 {
                        self.force_ai(ENTITY_STATE_HOSTILE, sub, 0, t, world);
                        return;
                    }
                }
                if (self.script_flags & ESCRIPTF_IGNORE_CORPSE) == 0 {
                    if let Some(d) = death {
                        if d.ohrozeni > 0.5 {
                            self.force_ai(
                                ENTITY_STATE_HOSTILE,
                                ENTITY_SUB_HOSTILE_SEARCH,
                                0,
                                40.0,
                                world,
                            );
                        }
                    }
                }
                self.force_script(true, world);
            }
            ENTITY_FACTION_FRIEND => {
                if let (Some(f), Some(a)) = (fear, angry) {
                    let diff = sanitize_f32(a.anger - f.fear);
                    let (hi, lo) = Self::relation_thresholds(a.relation);
                    if diff > hi {
                        let (sub, t) = self
                            .has_locked_substate(ENTITY_STATE_FIGHT)
                            .unwrap_or((0, 0.0));
                        if matches!(
                            sub,
                            ENTITY_SUB_FIGHT_DOGFIGHT
                                | ENTITY_SUB_FIGHT_GUARD
                                | ENTITY_SUB_FIGHT_GUARD_STAND
                                | ENTITY_SUB_FIGHT_GUARD_NOHOSTILE
                        ) {
                            self.fight_modes.set_enemy(self.fight_target);
                        }
                        self.force_ai(ENTITY_STATE_FIGHT, sub, 0, t, world);
                        return;
                    }
                    if diff < lo {
                        if let Some((sub, t)) = self.has_locked_substate(ENTITY_STATE_PANIC) {
                            self.force_ai(ENTITY_STATE_PANIC, sub, 0, t, world);
                        } else {
                            self.force_ai(
                                ENTITY_STATE_PANIC,
                                ENTITY_SUB_PANIC_RUNAWAY,
                                0,
                                0.0,
                                world,
                            );
                        }
                        return;
                    }
                }
                self.flee_from = None;
                self.fight_target = None;
                let _ = self.logs.get_max_ohrozeni();
                if !self.force_script(true, world) && self.action_manager.get_base_job().is_none() {
                    self.do_breath();
                }
            }
            _ => {}
        }
    }

    fn relation_thresholds(relation: u32) -> (f32, f32) {
        match relation {
            LOGREL_ENEMY => (0.0, 0.0),
            LOGREL_SUSPECT | LOGREL_NEUTRAL => (0.1, -0.1),
            LOGREL_FRIEND => (666.0, -666.0),
            _ => (0.1, -0.1),
        }
    }

    /// Port of `C_entity::DecompileCommand` (`0x0051f3e0`).
    pub fn decompile_command(&self, index: usize) -> Option<String> {
        let ins = self.instructions.get(index)?;
        let text = match (ins.command, &ins.param) {
            (CMD_ENTITY_MOVE, ScriptParam::Move { node, run }) => {
                let mode = if *run { "run" } else { "walk" };
                if node.reg == -1 {
                    format!("Entity_Move {:.0}, {}", sanitize_f32(node.value), mode)
                } else {
                    format!("Entity_Move flt[{}], {}", node.reg, mode)
                }
            }
            (
                CMD_ENTITY_PLAYANIM,
                ScriptParam::PlayAnim {
                    anim,
                    result_reg,
                    simple,
                },
            ) => {
                format!(
                    "Entity_Playanim {},{},{}",
                    anim,
                    result_reg,
                    if *simple { "single" } else { "loop" }
                )
            }
            (CMD_ENTITY_STOPANIM, _) => "Entity_Stopanim ()".to_string(),
            (CMD_ENTITY_LOOKTO, ScriptParam::Vec3(v)) => {
                format!(
                    "Entity_LookTo({:.2},{:.2},{:.2})",
                    sanitize_f32(v.x),
                    sanitize_f32(v.y),
                    sanitize_f32(v.z)
                )
            }
            (CMD_ENTITY_LOOK, ScriptParam::Int1(a)) => format!("Entity_Look({})", a),
            (CMD_ENTITY_WAIT, _) => "Entity_Wait()".to_string(),
            (CMD_ENTITY_TALK, ScriptParam::Talk { reg, speech, .. }) => {
                format!("Entity_Talk({},{})", reg, speech)
            }
            (CMD_ENTITY_STOP, _) => "Entity_Stop()".to_string(),
            (CMD_ENTITY_USECAR, ScriptParam::UseCar { reg, seat }) => {
                format!("Enemy_UseCar act[{}], {}", reg, seat)
            }
            (
                CMD_COMPAREOWNERWITH,
                ScriptParam::CompareOwner {
                    reg,
                    value_same,
                    value_other,
                },
            ) => {
                format!(
                    "CompareOwnerWith act[{}], {}, {}",
                    reg, value_same, value_other
                )
            }
            (CMD_ENTITY_FINDCORNER, ScriptParam::Int1(a)) => format!("Entity_FindCorner({})", a),
            (CMD_ENTITY_MOVE_TO_CAR, ScriptParam::Int3(a, b, c)) => {
                format!("Entity_MoveToCar({},{},{})", a, b, c)
            }
            (
                CMD_ENTITY_CAR_HUNT,
                ScriptParam::CarHunt {
                    car_reg,
                    target_reg,
                    how,
                    time,
                    factor,
                    ..
                },
            ) => {
                format!(
                    "Entity_CarHunt({},{},{},{},{:.6})",
                    car_reg,
                    target_reg,
                    how,
                    time,
                    (*factor as f32) * 0.01
                )
            }
            (
                CMD_ENTITY_CAR_ESCAPE,
                ScriptParam::CarEscape {
                    car_reg,
                    target_reg,
                    frame_reg,
                    stop,
                    speed,
                    dist,
                    factor,
                },
            ) => {
                format!(
                    "Entity_CarEscape({},{},{},{},{:.6},{:.6},{:.6})",
                    car_reg,
                    target_reg,
                    frame_reg,
                    stop,
                    sanitize_f32(*speed),
                    sanitize_f32(*dist),
                    sanitize_f32(*factor)
                )
            }
            (
                CMD_ENTITY_CAR_MOVETO,
                ScriptParam::CarMoveTo {
                    car_reg,
                    frame_reg,
                    back,
                    stop,
                    flags,
                },
            ) => {
                format!(
                    "Entity_CarMoveTo({},{},{},{},{})",
                    car_reg, frame_reg, back, stop, flags
                )
            }
            (CMD_ENTITY_BLUESCREEN, _) => "Entity_BlueScreen()".to_string(),
            (CMD_ENTITY_TEXT, ScriptParam::Text(s)) => format!("Entity_Text({})", s),
            (CMD_ENTITY_ACTION_MOVE, ScriptParam::Int2(a, b)) => {
                format!("Entity_ActionMove({},{})", a, b)
            }
            (
                CMD_ENTITY_ACTION_FOLLOW,
                ScriptParam::ActionFollow {
                    reg,
                    flags,
                    frame_reg,
                    dist,
                },
            ) => {
                format!(
                    "Entity_ActionFollow({},{:.6},{},{})",
                    reg,
                    sanitize_f32(*dist),
                    if (*flags & FOLLOWF_CROUCH) != 0 {
                        "CROUCH"
                    } else {
                        ""
                    },
                    frame_reg
                )
            }
            (CMD_ENTITY_ENTER_DOOR, ScriptParam::Int2(a, b)) => {
                format!("Entity_EnterDoor({},{})", a, b)
            }
            (CMD_ENTITY_ACTION_FIRE, ScriptParam::IntFloat(a, b)) => {
                format!("Entity_ActionFire({},{:.6})", a, sanitize_f32(*b))
            }
            (CMD_ENTITY_USE_RAILWAY, ScriptParam::Float1(f)) => {
                let v = sanitize_f32(*f).max(0.0).sqrt();
                format!("Entity_UseRailway({:.6})", v)
            }
            (
                CMD_ENTITY_ACTION_RUNAWAY,
                ScriptParam::Runaway {
                    value,
                    flags,
                    distance,
                },
            ) => {
                format!(
                    "Entity_ActionRunaway({},{:.6},{})",
                    value,
                    sanitize_f32(*distance),
                    flags
                )
            }
            (CMD_ENTITY_ACTION_SIDELOOK, ScriptParam::IntFloat(a, b)) => {
                format!("Entity_ActionSidelook({},{:.6})", a, sanitize_f32(*b))
            }
            (CMD_ENTITY_ACTION_BACKLOOK, ScriptParam::Float1(a)) => {
                format!("Entity_ActionBacklook({:.6})", sanitize_f32(*a))
            }
            (
                CMD_ENTITY_ACTION_RUNCLOSERTO,
                ScriptParam::RunCloserTo {
                    reg,
                    value1,
                    value2,
                },
            ) => {
                format!(
                    "Entity_ActionRunCloserTo({},{:.6},{:.6})",
                    reg,
                    sanitize_f32(*value1),
                    sanitize_f32(*value2)
                )
            }
            (CMD_ENTITY_VIDIM, ScriptParam::Int1(a)) => format!("Entity_Blind({})", a),
            (CMD_ENTITY_EXIT_RAILWAY, _) => "Entity_ExitRailway()".to_string(),
            (CMD_ENTITY_MOVE_TO_FRAME, ScriptParam::MoveToFrame { reg, value, .. }) => {
                format!("EntityMoveToFrame({},{:.6})", reg, sanitize_f32(*value))
            }
            (CMD_ENTITY_GETSTATE, ScriptParam::Int1(a)) => format!("Entity_GetState({})", a),
            (CMD_ENTITY_BOX_GOTO, ScriptParam::IntFloat(a, b)) => {
                format!("Entity_BoxGoto({},{:.6})", a, sanitize_f32(*b))
            }
            (CMD_ENTITY_BOX_TAKE, ScriptParam::Int1(a)) => format!("Entity_BoxTake({})", a),
            (CMD_ENTITY_BOX_PUT, _) => "Entity_BoxPut()".to_string(),
            (CMD_ENTITY_USE_DETECTOR, ScriptParam::Int1(a)) => format!("Entity_UseDetector({})", a),
            (
                CMD_ENTITY_SETSTATE,
                ScriptParam::EntityState {
                    state,
                    substate,
                    lock,
                    time,
                },
            ) => {
                format!(
                    "Entity_SetState({},{},{},{:.6})",
                    state,
                    substate,
                    lock,
                    sanitize_f32(*time)
                )
            }
            (
                CMD_ENTITY_LOCKSTATE,
                ScriptParam::EntityState {
                    state,
                    substate,
                    lock,
                    time,
                },
            ) => {
                format!(
                    "Entity_LockState({},{},{},{:.6})",
                    state,
                    substate,
                    lock,
                    sanitize_f32(*time)
                )
            }
            (CMD_ENTITY_TURNBACK, ScriptParam::Int1(a)) => format!("Entity_TurnBack({})", a),
            (CMD_ENTITY_BRAINWASH, _) => "Entity_BrainWash()".to_string(),
            (CMD_ENTITY_GROUP_NEW, ScriptParam::Int1(a)) => format!("Entity_GroupNew({})", a),
            (CMD_ENTITY_GROUP_ADD, ScriptParam::Int3(a, b, c)) => {
                format!("Entity_GroupAdd({},{},{})", a, b, c)
            }
            (CMD_ENTITY_GROUP_DEL, ScriptParam::Int2(a, b)) => {
                format!("Entity_GroupDel({},{})", a, b)
            }
            (CMD_ENTITY_ARREST_PLAYER, _) => "Entity_ArrestPlayer()".to_string(),
            (CMD_ENTITY_NASERSE, ScriptParam::IntFloat(a, b)) => {
                format!("Entity_NaserSe({},{:.6})", a, sanitize_f32(*b))
            }
            (CMD_ENTITY_ACTIONSCLEAR, _) => "Entity_ActionsClear()".to_string(),
            (CMD_ENTITY_BLOCK_CHECKPOINT, ScriptParam::Int1(a)) => {
                format!("Entity_BlockCheckpoint({})", a)
            }
            (CMD_ENTITY_SHUT_UP, ScriptParam::Int1(a)) => format!("Entity_ShutUp({})", a),
            (CMD_ENTITY_PODVADIM_JAK, ScriptParam::Int1(a)) => {
                if *a > 0 {
                    "Entity_Podvadim_jak_Pavel_Tretera".to_string()
                } else {
                    "Entity_Nepodvadim".to_string()
                }
            }
            (
                CMD_ENTITY_WATCH,
                ScriptParam::Watch {
                    watcher_reg,
                    target_reg,
                    result_reg,
                    threshold,
                    range,
                },
            ) => {
                format!(
                    "Entity_Watch({},{},{},{:.6},{:.6})",
                    watcher_reg,
                    target_reg,
                    result_reg,
                    sanitize_f32(*threshold),
                    sanitize_f32(*range)
                )
            }
            (
                CMD_ENTITY_GROUP_ADDCAR,
                ScriptParam::GroupAddCar {
                    group_reg,
                    actor_reg,
                    factor,
                },
            ) => {
                format!(
                    "Entity_GroupAddCar({},{},{:.6})",
                    group_reg,
                    actor_reg,
                    (*factor as f32) * 0.01
                )
            }
            (CMD_ENTITY_GROUP_CHCIPNI_HAJZLE, ScriptParam::Int2(a, b)) => {
                format!("Entity_GroupCHcipniHajzle({},{})", a, b)
            }
            (CMD_ENTITY_NAROHYSEVYSER, _) => "Entity_NaRohySeVyser".to_string(),
            (CMD_ENTITY_NAPRDELIVAUTE, ScriptParam::Int1(a)) => {
                format!(
                    "Entity_NaPrdeliVaute {}",
                    if *a == 1 { "yes" } else { "no" }
                )
            }
            (CMD_ENTITY_FOLLOWPLAYER, ScriptParam::Int1(a)) => {
                format!("Entity_FollowPlayer {}", if *a == 1 { "yes" } else { "no" })
            }
            (CMD_ENTITY_AZ_PO_PANICE_HOVNO, _) => "Entity_PoPaniceHovno".to_string(),
            (CMD_ENEMY_NEVYHAZUJ, _) => "Entity_Nevyhazuj".to_string(),
            (CMD_ENTITY_IGNORE_CORPSE, _) => "Entity_IgnoreCorpse".to_string(),
            (CMD_ENTITY_BLASTFIRE, _) => "Entity_BlastFire".to_string(),
            (CMD_LABEL, ScriptParam::Text(s)) => format!("label {}", s),
            (CMD_GOTO, ScriptParam::Goto { label }) => format!("goto {}", label),
            (CMD_WAIT, ScriptParam::Int1(ms)) => format!("wait {}", ms),
            (cmd, _) => format!("ProgramCommand(0x{:x})", cmd),
        };
        Some(text)
    }

    /// Port of `C_entity::scriptTick` (`0x00523540`).
    pub fn script_tick(&mut self, dt: u32, world: &mut dyn AiWorldContext) {
        if !self.alive {
            return;
        }
        if self.action_state != HUMAN_ACTION_STAND
            && self.action_state != HUMAN_ACTION_WALK
            && self.action_state != HUMAN_ACTION_CAR
        {
            return;
        }
        if self.anim_blocking || self.action_state == HUMAN_ACTION_CAR {
            return;
        }

        let walking = self.script_walking;
        match walking {
            1 => {
                if let Some(mut path) = self.path.take() {
                    let run = (self.script_flags & ESCRIPTF_RUN) != 0;
                    match path.state {
                        AIPATH_NORMAL => {
                            let mut reached = false;
                            if !path.is_last_normal_waypoint() {
                                let wp = path.get_node_pos();
                                if path.reach_sq > self.pos.sub(wp).square() {
                                    reached = true;
                                }
                            }
                            if !reached && self.human_move_to(path.target, dt, run) {
                                self.path = Some(path);
                                return;
                            }
                            path.get_next_normal_waypoint(self.pos);
                            let next_state = path.state;
                            match next_state {
                                AIPATH_END => {
                                    self.script_walking = 0;
                                    self.script_flags |= ESCRIPTF_STOPPED;
                                    self.do_breath();
                                }
                                AIPATH_NORMAL if path.update_spec(self.pos) == 2 => {
                                    path.get_next_spec_waypoint();
                                }
                                _ => {}
                            }
                            self.path = Some(path);
                        }
                        AIPATH_SPECIAL => {
                            if self.human_move_to(path.target, dt, run) {
                                self.path = Some(path);
                                return;
                            }
                            path.get_next_spec_waypoint();
                            if path.state == AIPATH_END {
                                let probe = self.pos.add(self.dir.scale(0.5));
                                match path.update_spec(probe) {
                                    1 => path.get_next_normal_waypoint(self.pos),
                                    2 => path.get_next_spec_waypoint(),
                                    _ => {}
                                }
                            }
                            self.path = Some(path);
                        }
                        AIPATH_BLOCKED => {
                            if path.blocked.time > 0 {
                                self.add_blocked_con(path.blocked);
                            }
                            if let Some(mut new_path) = world.find_way_shortest(
                                self.pos,
                                self.walk_target,
                                ENTITY_SCRIPT_WEBF,
                                true,
                            ) {
                                new_path.get_next_normal_waypoint(self.pos);
                                self.path = Some(new_path);
                            } else {
                                self.walk_retry_time = world.game_time().saturating_add(5500);
                                self.do_breath();
                            }
                        }
                        AIPATH_FAILED => {
                            if let Some(mut new_path) = world.find_way_shortest(
                                self.pos,
                                self.walk_target,
                                ENTITY_SCRIPT_WEBF,
                                false,
                            ) {
                                new_path.get_next_normal_waypoint(self.pos);
                                self.path = Some(new_path);
                            } else {
                                self.walk_retry_time = world.game_time().saturating_add(5500);
                                self.do_breath();
                            }
                        }
                        AIPATH_END => {
                            self.script_walking = 0;
                            self.script_flags |= ESCRIPTF_STOPPED;
                            self.do_breath();
                            self.path = Some(path);
                        }
                        _ => {
                            self.path = Some(path);
                        }
                    }
                } else if world.game_time() > self.walk_retry_time {
                    if let Some(mut new_path) = world.find_way_shortest(
                        self.pos,
                        self.walk_target,
                        ENTITY_SCRIPT_WEBF,
                        false,
                    ) {
                        new_path.get_next_normal_waypoint(self.pos);
                        self.path = Some(new_path);
                    }
                }
            }
            0 if (self.script_flags & ESCRIPTF_JOB) != 0
                && !self.human_look_to(self.look_pos, dt) =>
            {
                self.script_flags = (self.script_flags & !ESCRIPTF_JOB) | ESCRIPTF_STOPPED;
                self.do_breath();
            }
            _ => {}
        }
    }

    /// Port of `C_entity::actionsTick` (`0x0051b050`).
    pub fn actions_tick(&mut self, dt: u32, world: &mut dyn AiWorldContext) {
        if (self.action_flags & ACTIONSF_FORCED_BEFORE) != 0 {
            self.action_flags &= !(ACTIONSF_FORCED_BEFORE | ACTIONSF_FORCED);
        }
        if (self.action_flags & ACTIONSF_FORCED) == 0 && !self.is_ready() {
            return;
        }
        if (self.action_flags & ACTIONSF_FORCED) != 0 {
            self.action_flags |= ACTIONSF_FORCED_BEFORE;
        }
        if self.action_manager.jobs.is_empty() {
            if self.is_ready() {
                self.do_breath();
            }
            self.ai_state_priority = 0.0;
            return;
        }

        self.action_flags = (self.action_flags & !ACTIONSF_UNKNOWN_2) | ACTIONSF_BREATHE;
        let mut flags = self.action_flags;
        let mut job = self.action_manager.jobs.pop().unwrap();
        let job_uid = job.uid;
        let result = self.action_tick(&mut job, dt, ACTIONKIND_JOB, &mut flags, world);
        job.result = result;
        self.action_manager.jobs.push(job);
        self.action_flags = flags;

        match result {
            ACTIONRES_DONE => {
                self.action_manager.next_job();
                let car_not_car = self
                    .car
                    .is_some_and(|c| world.actor_type(c) != Some(ACTOR_CAR));
                if car_not_car || self.car.is_none() {
                    self.do_breath();
                }
            }
            ACTIONRES_IDLE => {
                self.tick_attached_list(job_uid, dt, ACTIONKIND_MODIFIER, world);
                self.tick_attached_list(job_uid, dt, ACTIONKIND_IDLE, world);
            }
            ACTIONRES_BUSY => {
                self.tick_attached_list(job_uid, dt, ACTIONKIND_MODIFIER, world);
            }
            _ => {}
        }

        if (self.action_flags & ACTIONSF_BREATHE) != 0 && self.is_ready() {
            let car_not_car = self
                .car
                .is_some_and(|c| world.actor_type(c) != Some(ACTOR_CAR));
            if self.car.is_none() || car_not_car {
                self.do_breath();
            }
        }
    }

    fn tick_attached_list(
        &mut self,
        job_uid: u32,
        dt: u32,
        kind: u32,
        world: &mut dyn AiWorldContext,
    ) {
        let len = if kind == ACTIONKIND_MODIFIER {
            self.action_manager.modifiers.len()
        } else {
            self.action_manager.idles.len()
        };
        for idx in (0..len).rev() {
            let matches = if kind == ACTIONKIND_MODIFIER {
                self.action_manager
                    .modifiers
                    .get(idx)
                    .is_some_and(|m| m.job_uid == job_uid || m.parent_id == job_uid)
            } else {
                self.action_manager
                    .idles
                    .get(idx)
                    .is_some_and(|m| m.job_uid == job_uid || m.parent_id == job_uid)
            };
            if !matches {
                break;
            }
            let mut item = if kind == ACTIONKIND_MODIFIER {
                self.action_manager.modifiers.remove(idx)
            } else {
                self.action_manager.idles.remove(idx)
            };
            let mut flags = self.action_flags;
            let res = self.action_tick(&mut item, dt, kind, &mut flags, world);
            item.result = res;
            self.action_flags = flags;
            if res != ACTIONRES_DONE {
                if kind == ACTIONKIND_MODIFIER {
                    let pos = idx.min(self.action_manager.modifiers.len());
                    self.action_manager.modifiers.insert(pos, item);
                } else {
                    let pos = idx.min(self.action_manager.idles.len());
                    self.action_manager.idles.insert(pos, item);
                }
            }
        }
    }

    // Internal helpers matching C_human / C_entity support methods

    pub fn is_ready(&self) -> bool {
        self.alive
            && !self.anim_blocking
            && (self.action_state == HUMAN_ACTION_STAND
                || self.action_state == HUMAN_ACTION_WALK
                || self.action_state == HUMAN_ACTION_CAR)
    }

    pub fn has_locked_state(&self) -> bool {
        self.locked_state != ENTITY_STATE_NONE
    }

    pub fn has_locked_substate(&self, state: u32) -> Option<(u32, f32)> {
        self.substate_locks
            .iter()
            .find(|l| l.state == state)
            .map(|l| (l.substate, l.time))
    }

    pub fn unlock_substate(&mut self, state: u32) {
        if let Some(pos) = self.substate_locks.iter().position(|l| l.state == state) {
            self.substate_locks.remove(pos);
        }
    }

    pub fn add_blocked_con(&mut self, con: BlockedCon) {
        if self.blocked_cons.len() < 128 {
            self.blocked_cons.push(con);
        }
    }

    fn get_target_internal(&self) -> Option<ActorId> {
        self.action_manager
            .get_base_job()
            .and_then(|j| j.combat_target())
    }

    fn spawn_police_internal(
        &mut self,
        human: ActorId,
        substate: u32,
        action_mode: u32,
        radius: f32,
        action_id: u32,
        world: &mut dyn AiWorldContext,
    ) {
        self.event(human, ENTITY_EVENT_SPAWN_POLICE, EventData::None, world);
        self.fight_modes.set_enemy(Some(human));
        self.police_action_id = action_id;
        if let Some(blob) = world.actor_blob(human, 0) {
            let now = world.game_time();
            self.sensors.new_smell_con(AiSmellContact {
                first_time: now,
                time: now,
                state: SENSE_CON_NEW,
                blob: Some(blob),
                act: Some(human),
                level: 1.0,
                level_change: 0.0,
            });
        }
        match substate as i32 {
            ENTITY_SUB_POLICE_FIGHT | ENTITY_SUB_POLICE_FIRE => {
                self.force_ai(ENTITY_STATE_POLICE, substate, 0, 0.0, world);
            }
            ENTITY_SUB_POLICE_BARRICADE => {
                let already = self.action_manager.get_base_job().is_some_and(
                    |j| matches!(&j.params, ActionParams::BarricadeFight(p) if p.target == human),
                );
                if !already {
                    let now = world.game_time();
                    let job = self.action_manager.make_action(
                        AIACTION_BARRICADEFIGHT,
                        0,
                        now,
                        ActionParams::BarricadeFight(Box::new(AiBarricadeFightParams {
                            pos: self.pos,
                            unknown_c: 5.0,
                            radius,
                            state: BARRICADEFIGHT_STATE_WAIT,
                            target: human,
                        })),
                    );
                    let uid = job.uid;
                    self.action_manager.new_job(job);
                    let cj = self.action_manager.make_action(
                        AIACTION_CARJUMP,
                        uid,
                        now,
                        ActionParams::CarJump {
                            flags: CARJUMPF_ASKED,
                            check_time: now,
                        },
                    );
                    self.action_manager.add_modifier(cj);
                }
                self.force_ai(
                    ENTITY_STATE_POLICE,
                    ENTITY_SUB_POLICE_BARRICADE as u32,
                    0,
                    0.0,
                    world,
                );
            }
            ENTITY_SUB_POLICE_IN_CAR => {
                self.action_manager.clear(false);
                self.force_ai(
                    ENTITY_STATE_POLICE,
                    ENTITY_SUB_POLICE_IN_CAR as u32,
                    0,
                    0.0,
                    world,
                );
            }
            ENTITY_SUB_POLICE_ACTION => {
                let already = self.action_manager.get_base_job().is_some_and(|j| {
                    matches!(&j.params, ActionParams::PoliceAction(p) if p.target == human && p.mode == action_mode as i32)
                });
                if !already {
                    let now = world.game_time();
                    let job = self.action_manager.make_action(
                        AIACTION_POLICEACTION,
                        0,
                        now,
                        ActionParams::PoliceAction(Box::new(AiPoliceActionParams {
                            target_pos: Vec3::ZERO,
                            last_pos: Vec3::ZERO,
                            last_dir: Vec3::FORWARD,
                            path_range: 5.0,
                            path_time: 0,
                            last_pos_time: 0,
                            state_time: 0,
                            state: POLICEACTION_STATE_FINDWAY,
                            way_mode: ENTITY_AI_WEBF,
                            look_timer: 0,
                            look_delay: 2000,
                            mode: action_mode as i32,
                            call_time: 0,
                            chase_timer: 0,
                            warn_time: 0,
                            warn_count: 0,
                            target: human,
                            path: None,
                        })),
                    );
                    let uid = job.uid;
                    self.action_manager.new_job(job);
                    let cj = self.action_manager.make_action(
                        AIACTION_CARJUMP,
                        uid,
                        now,
                        ActionParams::CarJump {
                            flags: CARJUMPF_ASKED,
                            check_time: now,
                        },
                    );
                    self.action_manager.add_modifier(cj);
                }
                self.force_ai(
                    ENTITY_STATE_POLICE,
                    ENTITY_SUB_POLICE_ACTION as u32,
                    0,
                    0.0,
                    world,
                );
            }
            _ => {}
        }
    }

    fn do_crouched(&mut self, crouch: bool) {
        self.crouching = crouch;
    }

    fn do_aimed(&mut self, aimed: bool) {
        self.aimed = aimed;
    }

    fn can_aimed(&self) -> bool {
        self.alive && !self.anim_blocking && !self.aimed
    }

    fn do_breath(&mut self) {
        self.breathe_count = self.breathe_count.saturating_add(1);
        self.anim_id = ANIM_BREATH01A;
    }

    fn do_holster(&mut self) {
        let dropped = self.inventory.holster();
        self.dropped_items.extend(dropped);
        self.weapon_kind = WEAPON_KIND_FISTS;
    }

    fn free_hand(&mut self) {
        self.do_holster();
    }

    fn do_reload(&mut self) {
        self.reload_count = self.reload_count.saturating_add(1);
    }

    fn do_shock_up(&mut self) {
        self.shock_up_count = self.shock_up_count.saturating_add(1);
    }

    fn do_shoot(&mut self, shoot: bool, dir: Option<Vec3>) {
        self.shoot_active = shoot;
        self.shoot_dir = dir;
        self.fire_held = shoot;
    }

    fn pose_null_rotate(&mut self) {
        self.pose_target = None;
    }

    fn pose_set_pose(&mut self, target: Vec3) -> bool {
        self.pose_target = Some(target);
        let to = target.sub(self.pos).normalize();
        to.dot(self.dir.normalize()) > 0.9
    }

    fn turn_turn(&mut self) {
        self.dir = self.dir.neg();
    }

    fn do_play_anim(&mut self, name: &str) -> u32 {
        self.last_played_anim = Some(name.to_string());
        2000
    }

    fn human_move_to(&mut self, target: Vec3, dt: u32, run: bool) -> bool {
        let delta = target.sub(self.pos);
        let flat = Vec3::new(delta.x, 0.0, delta.z);
        let dist = flat.magnitude();
        if dist <= 0.15 {
            self.pos = Vec3::new(target.x, self.pos.y, target.z);
            return false;
        }
        let speed = if run { 4.5 } else { 1.8 };
        let step = speed * (dt as f32 / 1000.0);
        let dir = flat.scale(1.0 / dist);
        self.dir = dir;
        if step >= dist {
            self.pos = Vec3::new(target.x, self.pos.y, target.z);
            false
        } else {
            self.pos = self.pos.add(dir.scale(step));
            true
        }
    }

    fn human_look_to(&mut self, target: Vec3, dt: u32) -> bool {
        let delta = target.sub(self.pos);
        let flat = Vec3::new(delta.x, 0.0, delta.z);
        if flat.square() <= 1e-6 {
            return false;
        }
        let wanted = flat.normalize();
        let cur = Vec3::new(self.dir.x, 0.0, self.dir.z).normalize();
        if cur.square() <= 1e-6 {
            self.dir = wanted;
            return false;
        }
        let dot = cur.dot(wanted).clamp(-1.0, 1.0);
        if dot > 0.995 {
            self.dir = wanted;
            return false;
        }
        let max_turn = 3.5 * (dt.max(16) as f32 / 1000.0);
        let angle = dot.acos();
        if angle <= max_turn {
            self.dir = wanted;
            false
        } else {
            let sign = if cur.x * wanted.z - cur.z * wanted.x >= 0.0 {
                1.0
            } else {
                -1.0
            };
            self.dir = cur.rotate_y(sign * max_turn).normalize();
            true
        }
    }

    fn step_dir(&mut self, local_dir: Vec3, run: bool) {
        let speed = if run { 0.35 } else { 0.15 };
        let n = local_dir.normalize();
        if n.square() > 1e-6 {
            self.pos = self.pos.add(n.scale(speed));
        }
    }

    fn go_front(&mut self, run: bool) {
        let d = self.dir;
        self.step_dir(d, run);
    }

    fn go_back(&mut self) {
        let d = self.dir.neg();
        self.step_dir(d, false);
    }

    fn go_right(&mut self, run: bool) {
        let d = self.dir.up_cross();
        self.step_dir(d, run);
    }

    fn go_left(&mut self, run: bool) {
        let d = self.dir.cross_up();
        self.step_dir(d, run);
    }

    fn go_octant(&mut self, octant: u32, run: bool) {
        let angle = (octant & 7) as f32 * -FRAC_PI_4;
        let d = self.dir.rotate_y(angle);
        self.step_dir(d, run);
    }

    fn handle_path_special(&self, path: &mut AiPath, world: &dyn AiWorldContext) -> bool {
        if let Some(sp) = path.special.as_mut() {
            let mut d = sp.pos.sub(self.pos);
            d.y = 0.0;
            let r = sanitize_f32(sp.radius);
            if d.square() < r * r {
                if sp.actor.is_none() {
                    sp.actor = world.find_actor_by_name(&sp.name);
                }
                path.special = None;
                return true;
            }
        }
        false
    }
}

// ============================================================================
// C_entity::actionTick (0x0050a2c0) & Action Handlers
// ============================================================================

impl AiEntity {
    /// Port of `C_entity::actionTick` (`0x0050a2c0`).
    ///
    /// Executes one tick of an `AiAction` across all 43 `AIACTION_*` variants.
    pub fn action_tick(
        &mut self,
        action: &mut AiAction,
        time: u32,
        kind: u32,
        flags: &mut u32,
        world: &mut dyn AiWorldContext,
    ) -> u32 {
        if (*flags & ACTIONSF_FORCED) == 0 && !self.is_ready() {
            return ACTIONRES_BUSY;
        }

        match action.action_type {
            AIACTION_MOVE => self.tick_move(action, time, flags, world),
            AIACTION_FOLLOW => self.tick_follow(action, time, flags, world),
            AIACTION_TURNTO => self.tick_turnto(action, kind, flags, world),
            AIACTION_FIRE => self.tick_fire(action, flags, world),
            AIACTION_POSETO => self.tick_poseto(action, world),
            AIACTION_OPENDOOR => self.tick_opendoor(action, flags, world),
            AIACTION_FOLLOWLINK => self.tick_followlink(action, time, flags, world),
            AIACTION_BLOCKEDWAY => match &action.params {
                ActionParams::BlockedWay { until } => {
                    if world.game_time() < *until {
                        ACTIONRES_IDLE
                    } else {
                        ACTIONRES_DONE
                    }
                }
                _ => ACTIONRES_DONE,
            },
            AIACTION_RUNAWAYDIST => self.tick_runawaydist(action, time, kind, flags, world),
            AIACTION_SIDELOOK => self.tick_sidelook(action, world),
            AIACTION_BACKLOOK => self.tick_backlook(action, kind, flags, world),
            AIACTION_UNLINK => self.tick_unlink(world),
            AIACTION_RUNCLOSERTO => self.tick_runcloserto(action, time, kind, flags, world),
            AIACTION_LOOKAROUND => self.tick_lookaround(action, world),
            AIACTION_FREEZE => self.tick_freeze(action, flags, world),
            AIACTION_CLOSEDOOR => self.tick_closedoor(action, flags, world),
            AIACTION_UNKNOWN_E => match action.params {
                ActionParams::UnknownE(0) => ACTIONRES_DONE,
                _ => ACTIONRES_NONE,
            },
            AIACTION_UNKNOWN_2 | AIACTION_UNKNOWN_4 | AIACTION_UNKNOWN_F => ACTIONRES_NONE,
            AIACTION_MOVETOCAR => self.tick_movetocar(action, time, flags, world),
            AIACTION_STEPAWAY => self.tick_stepaway(action, flags, world),
            AIACTION_STRAFE => self.tick_strafe(action, flags, world),
            AIACTION_JUMP => self.tick_jump(action, flags, world),
            AIACTION_CORNERLOOK => self.tick_corner_look(action, flags),
            AIACTION_CORNERCOVERFIRE => self.tick_corner_coverfire(action, flags, world),
            AIACTION_CORNERFIRE => self.tick_corner_fire(action, flags, world),
            AIACTION_CORNERTAKEPOS => self.tick_corner_takepos(action, time, kind, flags, world),
            AIACTION_CORNERFIGHT => self.tick_corner_fight(action, time, kind, flags, world),
            AIACTION_CROUCHFIGHT => self.tick_crouch_fight(action, time, flags, world),
            AIACTION_NORMALFIGHT => self.tick_normal_fight(action, time, flags, world),
            AIACTION_BARRICADEFIGHT => self.tick_barricade_fight(action, time, flags, world),
            AIACTION_FOLLOWINRAIL => self.tick_follow_in_rail(action, time, flags, world),
            AIACTION_POLICEACTION => self.tick_police_action(action, time, flags, world),
            AIACTION_SEARCH => self.tick_search(action, time, flags, world),
            AIACTION_KICKDRIVER => self.tick_kick_driver(action, time, flags, world),
            AIACTION_HOSTILECOVERAGE => self.tick_hostile_coverage(action, time, flags, world),
            AIACTION_CARJUMP => self.tick_car_jump(action, world),
            AIACTION_CARSTOP => self.tick_car_stop(action, time, flags, world),
            AIACTION_CARAIM => self.tick_car_aim(action, time, flags, world),
            AIACTION_POLICECALL => self.tick_police_call(action, time, flags, world),
            AIACTION_STRAFEHIM => self.tick_strafe_him(action, flags, world),
            AIACTION_STRAFEBEWARE => self.tick_strafe_beware(action, flags, world),
            _ => ACTIONRES_NONE,
        }
    }

    fn is_following_player(&self) -> bool {
        (self.script_flags & ESCRIPTF_FOLLOWPLAYER) != 0
            || self
                .instructions
                .get(self.cur_command)
                .is_some_and(|i| i.command == CMD_ENTITY_ACTION_FOLLOW)
    }

    fn maybe_derive_follow_player(&mut self, world: &mut dyn AiWorldContext) -> bool {
        if !self.is_following_player() {
            return false;
        }
        let Some(player) = world.player_id() else {
            return false;
        };
        if self.car != world.actor_car(player) {
            let job = self.action_manager.make_action(
                AIACTION_FOLLOW,
                0,
                0,
                ActionParams::Follow(Box::new(AiFollowParams {
                    target: player,
                    dist: 1.0,
                    flags: FOLLOWF_TO_PLAYER,
                    way_mode: ENTITY_AI_WEBF,
                    path: None,
                })),
            );
            self.action_manager.derive_job(job);
            world.follow_add_follower(self.id, player);
            return true;
        }
        false
    }

    fn tick_move(
        &mut self,
        action: &mut AiAction,
        dt: u32,
        flags: &mut u32,
        world: &mut dyn AiWorldContext,
    ) -> u32 {
        let ActionParams::Move(m) = &mut action.params else {
            return ACTIONRES_NONE;
        };
        if self.car.is_some() {
            let unlink =
                self.action_manager
                    .make_action(AIACTION_UNLINK, 0, 0, ActionParams::UnLink);
            self.action_manager.derive_job(unlink);
            return ACTIONRES_BUSY;
        }
        let active_path = action.time != 0
            && m.path
                .as_ref()
                .is_some_and(|p| !p.is_blocked() && !p.is_failed());
        if active_path {
            if (m.flags & MOVEF_STOP_NEAR) != 0 {
                let mut diff = m.pos.sub(self.pos);
                if diff.y < 2.0 && diff.y > -2.0 {
                    diff.y = 0.0;
                }
                let r = sanitize_f32(m.dist);
                if diff.square() < r * r {
                    return ACTIONRES_DONE;
                }
            }
            self.do_crouched(false);
            let run = (m.flags & MOVEF_RUN) != 0;
            if let Some(p) = m.path.as_mut() {
                p.tick_towards(&mut self.pos, &mut self.dir, dt, run);
                if p.state == AIPATH_FAILED {
                    return ACTIONRES_BUSY;
                }
                if self.handle_path_special(p, world) {
                    *flags &= !ACTIONSF_BREATHE;
                    return ACTIONRES_BUSY;
                }
            }
        } else {
            let mut rerouted = false;
            if let Some(p) = m.path.as_ref() {
                if p.is_blocked() {
                    if p.has_blocked_con() {
                        self.add_blocked_con(p.blocked);
                    }
                    rerouted = true;
                } else if p.is_failed() {
                    rerouted = true;
                }
            }
            m.path = None;
            let new_path = match m.mode {
                MOVE_MODE_RUNAWAY => {
                    world.find_way_runaway(m.pos, self.pos, m.dist, m.way_mode, rerouted)
                }
                MOVE_MODE_CORNERNEAR => world
                    .find_way_corner_near(self.pos, m.pos, m.way_mode, rerouted)
                    .map(|(p, _)| p),
                _ => world.find_way_shortest(self.pos, m.pos, m.way_mode, rerouted),
            };
            if let Some(mut p) = new_path {
                p.get_next_normal_waypoint(self.pos);
                p.tick_towards(&mut self.pos, &mut self.dir, dt, (m.flags & MOVEF_RUN) != 0);
                let failed = p.state == AIPATH_FAILED;
                m.path = Some(p);
                if failed {
                    return ACTIONRES_BUSY;
                }
                action.time = world.game_time();
            } else {
                let bw = self.action_manager.make_action(
                    AIACTION_BLOCKEDWAY,
                    0,
                    0,
                    ActionParams::BlockedWay {
                        until: world.game_time().saturating_add(2000),
                    },
                );
                self.action_manager.derive_job(bw);
                return ACTIONRES_BUSY;
            }
        }

        let Some(p) = m.path.as_ref() else {
            return ACTIONRES_BUSY;
        };
        if p.state == AIPATH_END {
            return ACTIONRES_DONE;
        }
        *flags &= !ACTIONSF_BREATHE;
        ACTIONRES_BUSY
    }

    fn tick_follow(
        &mut self,
        action: &mut AiAction,
        dt: u32,
        flags: &mut u32,
        world: &mut dyn AiWorldContext,
    ) -> u32 {
        let ActionParams::Follow(f) = &mut action.params else {
            return ACTIONRES_NONE;
        };
        let target = f.target;
        if !world.actor_alive(target) {
            world.follow_del_follower(target);
            return ACTIONRES_DONE;
        }
        let target_pos = world.actor_world_pos(target).unwrap_or(self.pos);
        let target_type = world.actor_type(target).unwrap_or(ACTOR_NONE);
        let target_car = world.actor_car(target);
        let r = sanitize_f32(f.dist);

        if (f.flags & FOLLOWF_LINK) != 0 {
            if (f.flags & FOLLOWF_RETURN) != 0 && target_pos.sub(self.pos).square() < r * r {
                world.follow_del_follower(target);
                return ACTIONRES_DONE;
            }
            if target_type == ACTOR_PLAYER || target_type == ACTOR_ENTITY {
                if (f.flags & FOLLOWF_SAME_CAR) != 0 {
                    if self.car == target_car {
                        world.follow_del_follower(target);
                        return ACTIONRES_DONE;
                    }
                    if self.car.is_none() {
                        self.logs.loose_distant();
                    }
                }
                if self.car.is_none()
                    && target_car.is_some()
                    && !world.follow_must_leave(self.id)
                    && world.follow_can_follow(target)
                {
                    let link_flags = if (f.flags & FOLLOWF_RETURN) != 0 {
                        9
                    } else {
                        1
                    };
                    let dist_sq = if (f.flags & FOLLOWF_RETURN) != 0 {
                        r * r
                    } else {
                        0.0
                    };
                    let fl = self.action_manager.make_action(
                        AIACTION_FOLLOWLINK,
                        0,
                        0,
                        ActionParams::FollowLink(Box::new(AiFollowLinkParams {
                            human: target,
                            rail: None,
                            way_mode: f.way_mode,
                            flags: link_flags,
                            dist_sq,
                            path: None,
                        })),
                    );
                    self.action_manager.derive_job(fl);
                    return ACTIONRES_BUSY;
                }
                if self.car.is_some()
                    && (world.follow_must_leave(self.id)
                        || (self.car != target_car && !world.follow_must_enter(self.id)))
                {
                    *flags &= !ACTIONSF_BREATHE;
                    let unlink = self.action_manager.make_action(
                        AIACTION_UNLINK,
                        0,
                        0,
                        ActionParams::UnLink,
                    );
                    self.action_manager.derive_job(unlink);
                    return ACTIONRES_BUSY;
                }
                if self.car.is_some() && self.car == target_car {
                    *flags &= !ACTIONSF_BREATHE;
                    return ACTIONRES_BUSY;
                }
            }
        }

        if (f.flags & FOLLOWF_CROUCH) != 0
            && (target_type == ACTOR_PLAYER || target_type == ACTOR_ENTITY)
        {
            if self.rng.rnd(16) == 6 {
                self.do_crouched(world.actor_crouching(target));
            }
        } else {
            self.do_crouched(false);
        }

        if self.car.is_some() {
            *flags &= !ACTIONSF_BREATHE;
            return ACTIONRES_IDLE;
        }

        let zrak = self.character.get_zrak(&self.properties);
        let visible = self.sensors.is_visible(target, zrak);
        let active_path = action.time != 0
            && f.path
                .as_ref()
                .is_some_and(|p| !p.is_blocked() && !p.is_failed());

        if active_path {
            let dist_sq = target_pos.sub(self.pos).square();
            let run = (f.flags & FOLLOWF_RUN) != 0 || 3.0 * (r * r) < dist_sq;
            if (dist_sq < r * r && visible) || (dist_sq < 4.0 && !visible) || dist_sq < 0.36 {
                if (f.flags & FOLLOWF_RETURN) != 0 {
                    world.follow_del_follower(target);
                    return ACTIONRES_DONE;
                }
                return ACTIONRES_IDLE;
            }
            let dest_dist_sq = f
                .path
                .as_ref()
                .and_then(|p| p.get_destination())
                .map(|d| d.sub(target_pos).square())
                .unwrap_or(666_666.0);
            if dest_dist_sq > r * r {
                f.path = world.find_way_shortest(self.pos, target_pos, f.way_mode, false);
                let Some(p) = f.path.as_mut() else {
                    let bw = self.action_manager.make_action(
                        AIACTION_BLOCKEDWAY,
                        0,
                        0,
                        ActionParams::BlockedWay {
                            until: world.game_time().saturating_add(2500),
                        },
                    );
                    self.action_manager.derive_job(bw);
                    return ACTIONRES_BUSY;
                };
                p.get_next_normal_waypoint(self.pos);
                action.time = world.game_time();
            }
            if let Some(p) = f.path.as_mut() {
                p.tick_towards(&mut self.pos, &mut self.dir, dt, run);
                if p.state == AIPATH_FAILED {
                    return ACTIONRES_BUSY;
                }
                if self.handle_path_special(p, world) {
                    *flags &= !ACTIONSF_BREATHE;
                    return ACTIONRES_BUSY;
                }
            }
        } else {
            let mut rerouted = false;
            if let Some(p) = f.path.as_ref() {
                if p.is_blocked() {
                    if p.has_blocked_con() {
                        self.add_blocked_con(p.blocked);
                    }
                    rerouted = true;
                }
            }
            f.path = None;
            let dist_sq = target_pos.sub(self.pos).square();
            let rad = r + 0.3;
            if dist_sq < rad * rad {
                if (f.flags & FOLLOWF_RETURN) != 0 {
                    world.follow_del_follower(target);
                    return ACTIONRES_DONE;
                }
                return ACTIONRES_IDLE;
            }
            f.path = world.find_way_shortest(self.pos, target_pos, f.way_mode, rerouted);
            if let Some(p) = f.path.as_mut() {
                p.get_next_normal_waypoint(self.pos);
                action.time = world.game_time();
            } else {
                let bw = self.action_manager.make_action(
                    AIACTION_BLOCKEDWAY,
                    0,
                    0,
                    ActionParams::BlockedWay {
                        until: world.game_time().saturating_add(2500),
                    },
                );
                self.action_manager.derive_job(bw);
                return ACTIONRES_BUSY;
            }
        }

        if f.path.as_ref().is_some_and(|p| p.state != AIPATH_END) {
            *flags &= !ACTIONSF_BREATHE;
            return ACTIONRES_BUSY;
        }
        if (f.flags & FOLLOWF_RETURN) != 0 {
            world.follow_del_follower(target);
            return ACTIONRES_DONE;
        }
        ACTIONRES_IDLE
    }

    fn tick_turnto(
        &mut self,
        action: &AiAction,
        kind: u32,
        flags: &mut u32,
        world: &dyn AiWorldContext,
    ) -> u32 {
        let ActionParams::TurnTo { target } = action.params else {
            return ACTIONRES_NONE;
        };
        let other = world.actor_world_pos(target).unwrap_or(self.pos);
        if !self.human_look_to(other, kind.max(16)) {
            return ACTIONRES_IDLE;
        }
        *flags &= !ACTIONSF_BREATHE;
        ACTIONRES_BUSY
    }

    fn tick_fire(
        &mut self,
        action: &AiAction,
        flags: &mut u32,
        world: &mut dyn AiWorldContext,
    ) -> u32 {
        let ActionParams::Fire(f) = &action.params else {
            return ACTIONRES_NONE;
        };
        let target = f.target;
        let fire_flags = f.flags;
        let fire_dist = sanitize_f32(f.dist);
        let mut car = self.car.filter(|&c| world.actor_type(c) == Some(ACTOR_CAR));
        if car.is_none() {
            self.anim_set = 0;
        }

        if self.is_following_player() {
            if let Some(player) = world.player_id() {
                if let Some(c) = car {
                    if world.actor_car(player).is_none()
                        && world.car_seat_owner(c, 0) == Some(self.id)
                    {
                        return ACTIONRES_BUSY;
                    }
                }
                if self.maybe_derive_follow_player(world) {
                    return ACTIONRES_BUSY;
                }
            }
        }

        self.weapon_choose(world);
        let can_fire_ready = self.weapon_get_ready() <= 0.9999;
        let mut seat = 0u32;
        if !self.weapon_is_armed() {
            if car.is_some() {
                self.do_aimed(false);
                return ACTIONRES_BUSY;
            }
        } else if let Some(c) = car {
            let mut found = false;
            for s in 0..world.car_num_seats(c) {
                if world.car_seat_owner(c, s) == Some(self.id) {
                    seat = s;
                    found = true;
                    break;
                }
            }
            if !found {
                car = None;
            }
        }

        let mut visible_ok = true;
        if self.faction == ENTITY_FACTION_POLICE {
            if let Some(police) = world.police_action_by_id(self.police_action_id) {
                let tcar = world.actor_car(target);
                if (tcar.is_some() || !police.on_foot) && tcar != police.suspect_car {
                    visible_ok = false;
                }
            }
        }

        if !world.actor_alive(target) {
            if car.is_some() {
                self.pose_null_rotate();
            }
            self.do_aimed(false);
            if let Some(c) = car {
                world.car_open_window(c, seat, false);
            }
            return ACTIONRES_DONE;
        }

        let now = world.game_time();
        let zrak = self.character.get_zrak(&self.properties);
        let (since, recent) = if let Some(log) = self.logs.get_log(target) {
            let seen = log.seen_time;
            let limit = if car.is_some() { 3000 } else { 1000 };
            let s = now.saturating_sub(seen);
            if visible_ok && seen == 0 {
                visible_ok = self.sensors.is_visible(target, zrak);
            }
            (s, s < limit && visible_ok)
        } else {
            (30_000, false)
        };

        if car.is_some() && !can_fire_ready {
            self.do_aimed(false);
            self.do_reload();
            return ACTIONRES_BUSY;
        }

        if recent {
            let mut aim_pos = world.actor_world_pos(target).unwrap_or(self.pos);
            let diff = aim_pos.sub(self.pos);
            if let Some(c) = car {
                world.car_open_window(c, seat, true);
            }
            let max_r = if (fire_flags & FIREF_DIST) != 0 {
                fire_dist
            } else {
                self.weapon_get_max_range()
            };
            let margin = max_r * max_r - diff.square();

            let ttype = world.actor_type(target).unwrap_or(ACTOR_NONE);
            let mut blast_aim = false;
            let mut neck_pos = None;
            let mut aim_high = 1.2f32;
            if ttype != ACTOR_PLAYER && ttype != ACTOR_ENTITY {
                aim_high = 0.0;
            } else if let Some(tcar) = world.actor_car(target) {
                if (self.script_flags & ESCRIPTF_BLASTFIRE) != 0
                    && world.actor_type(tcar) == Some(ACTOR_CAR)
                {
                    blast_aim = true;
                    aim_pos = world.car_tank_pos(tcar);
                }
                neck_pos = world.actor_neck_pos(target);
            } else if world.actor_crouching(target) {
                aim_high = 0.7;
            }

            let can_fire = car.is_none_or(|c| world.car_is_window_open(c, seat));
            let mut use_alt = false;
            let mut alt_pos = Vec3::ZERO;
            if let Some(c) = car {
                let to_t = aim_pos.sub(self.pos).normalize();
                let mut side = world.car_model_right(c);
                if !world.car_seat_is_left(c, seat) {
                    side = side.neg();
                }
                let dot = to_t.dot(side);
                if dot < -0.25
                    && (fire_flags & FIREF_NO_SEAT_SWITCH) == 0
                    && (seat != 0 || world.car_speed(c) <= 0.5)
                {
                    return ACTIONRES_BUSY;
                }
                if dot < 0.25 {
                    use_alt = true;
                    let mut fwd = self.dir;
                    if fwd.dot(to_t) < 0.0 {
                        fwd = fwd.neg();
                    }
                    alt_pos = Vec3::new(side.x * 0.2 + fwd.x, 0.0, side.z * 0.2 + fwd.z)
                        .scale(5.0)
                        .add(self.pos);
                }
            }

            if can_fire && margin > 0.0 && self.can_safe_shoot(target, true, false, world) {
                self.do_aimed(true);
                if !blast_aim {
                    if let Some(np) = neck_pos {
                        aim_pos = np;
                    } else {
                        aim_pos.y += aim_high;
                    }
                }
                if car.is_some() {
                    self.throw_dir = if use_alt { alt_pos } else { aim_pos };
                }
                let mut dot = 1.0f32;
                if car.is_none() {
                    if let (Some(hp), Some(hd)) = (self.right_hand_pos, self.right_hand_dir) {
                        dot = aim_pos.sub(hp).normalize().dot(hd);
                    }
                } else if seat == 0 {
                    if let (Some(hp), Some(hd)) = (self.left_hand_pos, self.left_hand_dir) {
                        dot = aim_pos.sub(hp).normalize().dot(hd) + 0.25;
                    }
                } else if let (Some(hp), Some(hd)) = (self.right_hand_pos, self.right_hand_dir) {
                    dot = aim_pos.sub(hp).normalize().dot(hd) + 0.25;
                }
                if dot > 0.707 {
                    self.do_shoot_timed(true, Some(aim_pos), Some(target), world);
                    self.do_shoot_timed(false, None, None, world);
                }
                *flags &= !ACTIONSF_BREATHE;
                return ACTIONRES_BUSY;
            }

            if car.is_some() {
                self.do_aimed(true);
                self.throw_dir = if use_alt { alt_pos } else { aim_pos };
                *flags &= !ACTIONSF_BREATHE;
                return ACTIONRES_BUSY;
            }
            if !self.aimed && self.can_aimed() {
                self.do_aimed(true);
            }
            return ACTIONRES_BUSY;
        }

        if (car.is_some() && since > 2000) || since > 4000 {
            self.do_aimed(false);
        }
        if since > 10_000 {
            if let Some(c) = car {
                world.car_open_window(c, seat, false);
            }
        }
        ACTIONRES_BUSY
    }

    fn tick_poseto(&mut self, action: &AiAction, world: &dyn AiWorldContext) -> u32 {
        let ActionParams::PoseTo { actor } = action.params else {
            return ACTIONRES_NONE;
        };
        if world.game_time().saturating_sub(action.time) > 500 {
            let target = world
                .actor_world_pos(actor)
                .unwrap_or(self.pos)
                .add(Vec3::new(0.0, 1.5, 0.0));
            return if self.pose_set_pose(target) {
                ACTIONRES_IDLE
            } else {
                ACTIONRES_BUSY
            };
        }
        ACTIONRES_BUSY
    }

    fn tick_opendoor(
        &mut self,
        action: &AiAction,
        flags: &mut u32,
        world: &mut dyn AiWorldContext,
    ) -> u32 {
        let ActionParams::OpenDoor { door } = action.params else {
            return ACTIONRES_NONE;
        };
        *flags &= !ACTIONSF_BREATHE;
        let Some(d) = door else {
            return ACTIONRES_DONE;
        };
        match world.door_state(d) {
            DOOR_STATE_OPEN => ACTIONRES_DONE,
            DOOR_STATE_CLOSED | DOOR_STATE_CLOSING => {
                world.door_set_state(d, DOOR_STATE_OPENING, self.id);
                ACTIONRES_BUSY
            }
            DOOR_STATE_OPENING => ACTIONRES_IDLE,
            _ => ACTIONRES_NONE,
        }
    }

    fn tick_followlink(
        &mut self,
        action: &mut AiAction,
        dt: u32,
        flags: &mut u32,
        world: &mut dyn AiWorldContext,
    ) -> u32 {
        let ActionParams::FollowLink(p) = &mut action.params else {
            return ACTIONRES_NONE;
        };
        if (p.flags & FOLLOWLINK_DONE) != 0 {
            return ACTIONRES_DONE;
        }
        if (p.flags & FOLLOWLINK_RAIL) != 0 {
            p.flags |= FOLLOWLINK_DONE;
            let job = self.action_manager.make_action(
                AIACTION_FOLLOWINRAIL,
                0,
                0,
                ActionParams::FollowInRail(Box::new(AiFollowInRailParams {
                    pos: self.pos,
                    state: FOLLOWINRAIL_STATE_WALK,
                    human: p.human,
                })),
            );
            self.action_manager.add_job(job);
            return ACTIONRES_BUSY;
        }
        if (p.flags & FOLLOWLINK_NEAR) != 0 {
            let hpos = world.actor_world_pos(p.human).unwrap_or(self.pos);
            if hpos.sub(self.pos).square() < p.dist_sq {
                return ACTIONRES_DONE;
            }
        }
        let Some(hcar) = world.actor_car(p.human) else {
            if (p.flags & FOLLOWLINK_LOCKED) != 0 {
                if let Some(r) = p.rail {
                    world.rail_unlock(r);
                }
            }
            return ACTIONRES_DONE;
        };
        let hcar_type = world.actor_type(hcar).unwrap_or(ACTOR_NONE);
        let ok = match hcar_type {
            ACTOR_CAR => world.car_speed(hcar) < 0.5,
            ACTOR_RAILWAY => world.rail_in_stop(hcar),
            _ => false,
        };
        if !ok {
            if (p.flags & FOLLOWLINK_LOCKED) != 0 {
                if let Some(r) = p.rail {
                    world.rail_unlock(r);
                }
            }
            p.flags |= FOLLOWLINK_DONE;
            return ACTIONRES_BUSY;
        }

        let seat = world.follow_get_car_seat(self.id, p.human);
        if seat < 0 {
            if (p.flags & FOLLOWLINK_LOCKED) != 0 {
                if let Some(r) = p.rail {
                    world.rail_unlock(r);
                }
            }
            p.flags |= FOLLOWLINK_DONE;
            return ACTIONRES_BUSY;
        }
        let entry = match hcar_type {
            ACTOR_CAR => world.car_placement(hcar, seat as u32),
            ACTOR_RAILWAY => world.rail_outer_entry(hcar, seat),
            _ => None,
        };
        let Some((entry_pos, _)) = entry else {
            p.flags |= FOLLOWLINK_DONE;
            return ACTIONRES_BUSY;
        };

        let active_path = action.time != 0
            && p.path
                .as_ref()
                .is_some_and(|pa| !pa.is_blocked() && !pa.is_failed());
        if active_path {
            if entry_pos.sub(self.pos).square() < 1.0 {
                self.car = Some(hcar);
                world.follow_event(0, self.id);
                if hcar_type != ACTOR_RAILWAY {
                    p.flags |= FOLLOWLINK_DONE;
                    return ACTIONRES_BUSY;
                }
                p.flags |= FOLLOWLINK_RAIL;
                if (p.flags & FOLLOWLINK_LOCKED) != 0 {
                    if let Some(r) = p.rail {
                        world.rail_unlock(r);
                    }
                }
                return ACTIONRES_BUSY;
            }
            let dest = p
                .path
                .as_ref()
                .and_then(|pa| pa.get_destination())
                .unwrap_or(self.pos);
            if dest.sub(entry_pos).square() < 1.0 {
                if let Some(pa) = p.path.as_mut() {
                    pa.tick_towards(&mut self.pos, &mut self.dir, dt, true);
                    if pa.state == AIPATH_FAILED {
                        return ACTIONRES_BUSY;
                    }
                }
                *flags &= !ACTIONSF_BREATHE;
                return ACTIONRES_BUSY;
            }
            p.path = world.find_way_shortest(self.pos, entry_pos, p.way_mode, false);
            if let Some(pa) = p.path.as_mut() {
                pa.get_next_normal_waypoint(self.pos);
                action.time = world.game_time();
                *flags &= !ACTIONSF_BREATHE;
            } else {
                let bw = self.action_manager.make_action(
                    AIACTION_BLOCKEDWAY,
                    0,
                    0,
                    ActionParams::BlockedWay {
                        until: world.game_time().saturating_add(2500),
                    },
                );
                self.action_manager.derive_job(bw);
            }
            return ACTIONRES_BUSY;
        }

        let mut rerouted = false;
        if let Some(pa) = p.path.as_ref() {
            if pa.is_blocked() {
                if pa.has_blocked_con() {
                    self.add_blocked_con(pa.blocked);
                }
                rerouted = true;
            }
        }
        p.path = world.find_way_shortest(self.pos, entry_pos, p.way_mode, rerouted);
        if let Some(pa) = p.path.as_mut() {
            pa.get_next_normal_waypoint(self.pos);
            action.time = world.game_time();
            *flags &= !ACTIONSF_BREATHE;
        } else {
            let bw = self.action_manager.make_action(
                AIACTION_BLOCKEDWAY,
                0,
                0,
                ActionParams::BlockedWay {
                    until: world.game_time().saturating_add(2500),
                },
            );
            self.action_manager.derive_job(bw);
            return ACTIONRES_BUSY;
        }
        if (p.flags & FOLLOWLINK_STARTED) != 0 && p.rail.is_none() {
            if hcar_type == ACTOR_RAILWAY {
                p.rail = Some(hcar);
                world.rail_lock(hcar);
                p.flags |= FOLLOWLINK_LOCKED;
            } else if hcar_type == ACTOR_CAR {
                p.rail = Some(hcar);
                p.flags |= FOLLOWLINK_CAR;
            }
        }
        ACTIONRES_BUSY
    }

    fn tick_runawaydist(
        &mut self,
        action: &mut AiAction,
        dt: u32,
        kind: u32,
        flags: &mut u32,
        world: &mut dyn AiWorldContext,
    ) -> u32 {
        let ActionParams::RunawayDist(p) = &mut action.params else {
            return ACTIONRES_NONE;
        };
        p.timer = p.timer.saturating_add(dt);
        if self.maybe_derive_follow_player(world) {
            return ACTIONRES_BUSY;
        }
        if self.car.is_some() {
            *flags &= !ACTIONSF_BREATHE;
            return ACTIONRES_BUSY;
        }
        self.do_crouched(false);
        self.anim_set = 3;
        let now = world.game_time();
        let zrak = self.character.get_zrak(&self.properties);
        let sluch = self.character.get_sluch(&self.properties);
        let seen = self.sensors.is_visible(p.actor, zrak)
            || self.sensors.is_hearable(p.actor, 0, true, sluch, now);
        let sniffed = self
            .sensors
            .sniff(p.actor, zrak, self.script_flags, now, world)
            .is_some_and(|(_, _, t, _)| now.saturating_sub(t) < 5000);
        let threat_pos = world.actor_world_pos(p.actor).unwrap_or(self.pos);
        let dist = sanitize_f32(p.dist).max(1.0);

        let path_ok = p
            .path
            .as_ref()
            .is_some_and(|pa| !pa.is_blocked() && !pa.is_failed());
        if path_ok {
            if p.path.as_ref().is_some_and(|pa| pa.stuck_count > 10)
                && self.has_locked_substate(ENTITY_STATE_PANIC).is_none()
            {
                let freeze_t = now.saturating_add(6000 + self.rng.rnd(4000));
                let stage = self.rng.rnd(3);
                let fr = self.action_manager.make_action(
                    AIACTION_FREEZE,
                    0,
                    freeze_t,
                    ActionParams::Freeze { stage },
                );
                self.action_manager.add_job(fr);
                return ACTIONRES_BUSY;
            }
            if seen {
                if threat_pos.sub(self.pos).square() < dist * dist {
                    if action.time < now {
                        if let Some(mut np) =
                            world.find_way_runaway(threat_pos, self.pos, dist, p.way_mode, true)
                        {
                            np.get_next_normal_waypoint(self.pos);
                            p.path = Some(np);
                            action.time = now.saturating_add(5000);
                        } else {
                            let stage = self.rng.rnd(3);
                            let fr = self.action_manager.make_action(
                                AIACTION_FREEZE,
                                0,
                                now.saturating_add(10_000),
                                ActionParams::Freeze { stage },
                            );
                            self.action_manager.add_job(fr);
                        }
                        return ACTIONRES_BUSY;
                    }
                } else if (p.last_shock & 8) != 0 {
                    self.anim_set = 0;
                    return ACTIONRES_DONE;
                }
            }
            self.pose_null_rotate();
            if let Some(pa) = p.path.as_mut() {
                if self.handle_path_special(pa, world) {
                    return ACTIONRES_BUSY;
                }
                pa.tick_towards(&mut self.pos, &mut self.dir, dt, true);
                if pa.state == AIPATH_END {
                    p.path = None;
                    action.time = now.saturating_add(3000);
                }
            }
            *flags &= !ACTIONSF_BREATHE;
            if action.result == ACTIONRES_IDLE && kind == 0 {
                self.pose_null_rotate();
                self.action_manager
                    .signal_to_childs(AIACTIONF_STOP, action.uid);
            }
            return ACTIONRES_BUSY;
        }

        if let Some(pa) = p.path.as_ref() {
            if pa.is_failed() || pa.is_blocked() {
                if pa.has_blocked_con() {
                    self.add_blocked_con(pa.blocked);
                }
                p.path = None;
                if let Some(mut np) =
                    world.find_way_runaway(threat_pos, self.pos, dist, p.way_mode, true)
                {
                    np.get_next_normal_waypoint(self.pos);
                    action.time = now.saturating_add(2000);
                    let first_node = np.nodes.first().map(|n| n.web_node);
                    let trapped = first_node.is_some_and(|wn| {
                        self.blocked_cons
                            .iter()
                            .any(|b| b.conn == 666 && b.node == wn)
                    });
                    if !trapped {
                        p.path = Some(np);
                        return ACTIONRES_BUSY;
                    }
                }
                let stage = self.rng.rnd(3);
                let fr = self.action_manager.make_action(
                    AIACTION_FREEZE,
                    0,
                    now.saturating_add(10_000),
                    ActionParams::Freeze { stage },
                );
                self.action_manager.add_job(fr);
                return ACTIONRES_BUSY;
            }
        }

        if seen {
            if threat_pos.sub(self.pos).square() < dist * dist {
                if !sniffed {
                    p.last_shock = 0;
                }
                if let Some(mut np) =
                    world.find_way_runaway(threat_pos, self.pos, dist, p.way_mode, true)
                {
                    np.get_next_normal_waypoint(self.pos);
                    p.path = Some(np);
                    action.time = now.saturating_add(5000);
                } else {
                    let stage = self.rng.rnd(3);
                    let fr = self.action_manager.make_action(
                        AIACTION_FREEZE,
                        0,
                        now.saturating_add(10_000),
                        ActionParams::Freeze { stage },
                    );
                    self.action_manager.add_job(fr);
                }
                return ACTIONRES_BUSY;
            }
            return ACTIONRES_IDLE;
        }

        if (p.last_shock & 8) != 0 {
            self.anim_set = 0;
            return ACTIONRES_DONE;
        }

        if kind == 0 {
            if action.result != ACTIONRES_IDLE {
                let d = self.dir;
                let bl = self.action_manager.make_action(
                    AIACTION_BACKLOOK,
                    action.uid,
                    0,
                    ActionParams::BackLook(Box::new(AiBackLookParams {
                        pos: d,
                        dir: d.neg(),
                        state: 0,
                        duration: 4000,
                    })),
                );
                self.action_manager.new_idle(bl);
            } else if !self.action_manager.has_idle(action.uid)
                && self.rng.rnd(p.look_wait.max(1)) < p.timer
            {
                let d = self.dir;
                let idle = match self.rng.rnd(3) {
                    0 => {
                        p.last_shock = 0;
                        self.action_manager.make_action(
                            AIACTION_BACKLOOK,
                            action.uid,
                            0,
                            ActionParams::BackLook(Box::new(AiBackLookParams {
                                pos: d,
                                dir: d.neg(),
                                state: 0,
                                duration: 3000,
                            })),
                        )
                    }
                    1 => {
                        p.last_shock = 1;
                        let side = d.cross_up().add(Vec3::new(d.x * 0.1, 0.0, d.z * 0.1));
                        self.action_manager.make_action(
                            AIACTION_SIDELOOK,
                            action.uid,
                            0,
                            ActionParams::SideLook(Box::new(AiSideLookParams {
                                pos: side,
                                unknown_c: 1.0,
                                duration: 2000,
                                state: 0,
                            })),
                        )
                    }
                    _ => {
                        p.last_shock = 2;
                        let side = d.cross_up().neg().add(Vec3::new(d.x * 0.1, 0.0, d.z * 0.1));
                        self.action_manager.make_action(
                            AIACTION_SIDELOOK,
                            action.uid,
                            0,
                            ActionParams::SideLook(Box::new(AiSideLookParams {
                                pos: side,
                                unknown_c: 1.0,
                                duration: 2000,
                                state: 0,
                            })),
                        )
                    }
                };
                self.action_manager.add_idle(idle);
                p.timer = 0;
            }
        }
        ACTIONRES_IDLE
    }

    fn tick_sidelook(&mut self, action: &mut AiAction, world: &dyn AiWorldContext) -> u32 {
        let ActionParams::SideLook(p) = &mut action.params else {
            return ACTIONRES_NONE;
        };
        if (action.flags & AIACTIONF_STOP) != 0 {
            return ACTIONRES_DONE;
        }
        let now = world.game_time();
        if now <= action.time {
            return ACTIONRES_BUSY;
        }
        match p.state {
            0 => {
                let target = self.head_pos.add(p.pos.scale(10.0));
                self.pose_set_pose(target);
                p.state = 1;
                action.time = now.saturating_add(p.duration);
                ACTIONRES_BUSY
            }
            1 => {
                self.pose_null_rotate();
                ACTIONRES_DONE
            }
            _ => ACTIONRES_NONE,
        }
    }

    fn tick_backlook(
        &mut self,
        action: &mut AiAction,
        kind: u32,
        flags: &mut u32,
        world: &dyn AiWorldContext,
    ) -> u32 {
        let ActionParams::BackLook(p) = &mut action.params else {
            return ACTIONRES_NONE;
        };
        if (action.flags & AIACTIONF_STOP) != 0 {
            return ACTIONRES_DONE;
        }
        let now = world.game_time();
        if now <= action.time {
            return ACTIONRES_IDLE;
        }
        match p.state {
            0 => {
                let target = self.head_pos.add(p.pos);
                if self.human_look_to(target, kind.max(16)) {
                    *flags &= !ACTIONSF_BREATHE;
                    return ACTIONRES_BUSY;
                }
                p.state = 1;
                ACTIONRES_BUSY
            }
            1 => {
                let target = self.head_pos.add(p.dir.scale(10.0));
                self.pose_set_pose(target);
                p.state = 2;
                action.time = now.saturating_add(p.duration);
                ACTIONRES_BUSY
            }
            2 => {
                self.pose_null_rotate();
                p.state = 3;
                ACTIONRES_BUSY
            }
            3 => {
                let target = self.head_pos.sub(p.dir);
                if !self.human_look_to(target, kind.max(16)) {
                    return ACTIONRES_DONE;
                }
                *flags &= !ACTIONSF_BREATHE;
                ACTIONRES_BUSY
            }
            _ => ACTIONRES_NONE,
        }
    }

    fn tick_unlink(&mut self, world: &mut dyn AiWorldContext) -> u32 {
        let Some(c) = self.car else {
            return ACTIONRES_DONE;
        };
        if world.actor_type(c) == Some(ACTOR_CAR) {
            world.follow_event(1, self.id);
            if world.car_speed(c) >= 0.5 {
                return ACTIONRES_BUSY;
            }
        }
        self.car = None;
        if self.is_following_player() {
            self.logs.loose_distant();
        }
        ACTIONRES_DONE
    }

    fn tick_runcloserto(
        &mut self,
        action: &mut AiAction,
        dt: u32,
        kind: u32,
        flags: &mut u32,
        world: &mut dyn AiWorldContext,
    ) -> u32 {
        let ActionParams::RunCloserTo(p) = &mut action.params else {
            return ACTIONRES_NONE;
        };
        let other = world.actor_world_pos(p.actor).unwrap_or(self.pos);
        if other.sub(self.pos).square() < p.end_dist_sq {
            if (p.flags & RUNCLOSERF_END_NEAR) != 0 {
                return ACTIONRES_DONE;
            }
            p.path = None;
            return ACTIONRES_IDLE;
        }
        let now = world.game_time();
        let need_blocked = p.path.as_ref().is_some_and(|pa| pa.is_blocked());
        let need_repath = p.path.is_none()
            || p.path.as_ref().is_some_and(|pa| pa.is_failed())
            || (now > action.time && other.sub(p.pos).square() > 4.0);

        if need_blocked {
            if let Some(pa) = p.path.as_ref() {
                if pa.has_blocked_con() {
                    self.add_blocked_con(pa.blocked);
                }
            }
            p.path = world.find_way_forward(self.pos, other, p.end_dist_sq, p.way_mode, true);
            if let Some(pa) = p.path.as_mut() {
                pa.get_next_normal_waypoint(self.pos);
                action.time = now.saturating_add(5000);
                p.pos = other;
            } else {
                action.time = now.saturating_add(2000);
            }
        } else if need_repath {
            p.path = world.find_way_forward(self.pos, other, p.end_dist_sq, p.way_mode, false);
            if let Some(pa) = p.path.as_mut() {
                pa.get_next_normal_waypoint(self.pos);
                p.pos = other;
            }
            action.time = now.saturating_add(5000);
        } else if let Some(pa) = p.path.as_mut() {
            if !self.handle_path_special(pa, world) {
                pa.tick_towards(
                    &mut self.pos,
                    &mut self.dir,
                    dt,
                    (p.flags & RUNCLOSERF_RUN) != 0,
                );
                if pa.state == AIPATH_END {
                    p.path = None;
                    action.time = now.saturating_add(3000);
                } else if pa.state == AIPATH_FAILED {
                    return ACTIONRES_BUSY;
                } else {
                    *flags &= !ACTIONSF_BREATHE;
                }
            }
        }

        if action.result == ACTIONRES_IDLE && kind == 0 {
            self.pose_null_rotate();
            self.action_manager
                .signal_to_childs(AIACTIONF_STOP, action.uid);
        }
        ACTIONRES_BUSY
    }

    fn tick_lookaround(&mut self, action: &mut AiAction, world: &dyn AiWorldContext) -> u32 {
        let ActionParams::LookAround { wait_max } = action.params else {
            return ACTIONRES_NONE;
        };
        if self.car.is_some() {
            return ACTIONRES_BUSY;
        }
        let now = world.game_time();
        let elapsed = now.saturating_sub(action.time);
        if self.rng.rnd(wait_max.max(1)) < elapsed {
            let dir = self.dir;
            let idle = match self.rng.rnd(3) {
                0 => self.action_manager.make_action(
                    AIACTION_BACKLOOK,
                    action.uid,
                    0,
                    ActionParams::BackLook(Box::new(AiBackLookParams {
                        pos: dir,
                        dir: dir.neg(),
                        state: 0,
                        duration: 2000,
                    })),
                ),
                1 => self.action_manager.make_action(
                    AIACTION_SIDELOOK,
                    action.uid,
                    0,
                    ActionParams::SideLook(Box::new(AiSideLookParams {
                        pos: dir.cross_up(),
                        unknown_c: 1.0,
                        duration: 2000,
                        state: 0,
                    })),
                ),
                _ => self.action_manager.make_action(
                    AIACTION_SIDELOOK,
                    action.uid,
                    0,
                    ActionParams::SideLook(Box::new(AiSideLookParams {
                        pos: dir.cross_up().neg(),
                        unknown_c: 1.0,
                        duration: 2000,
                        state: 0,
                    })),
                ),
            };
            self.action_manager.add_idle(idle);
            action.time = now;
        }
        ACTIONRES_IDLE
    }

    fn tick_freeze(
        &mut self,
        action: &mut AiAction,
        flags: &mut u32,
        world: &dyn AiWorldContext,
    ) -> u32 {
        let ActionParams::Freeze { stage } = &mut action.params else {
            return ACTIONRES_NONE;
        };
        let now = world.game_time();
        if self.car.is_some() {
            *flags &= !ACTIONSF_BREATHE;
            return ACTIONRES_BUSY;
        }
        if action.time < now && !self.sensors.is_heard_shooting(now, 2000) {
            self.do_shock_up();
            self.anim_set = 0;
            *flags &= !ACTIONSF_BREATHE;
            return ACTIONRES_DONE;
        }
        if *stage < 3 {
            self.anim_set = 3;
            *stage += 3;
        } else if self.anim_id == ANIM_BREATH01A {
            *stage = stage.saturating_sub(3);
        }
        *flags &= !ACTIONSF_BREATHE;
        ACTIONRES_BUSY
    }

    fn tick_closedoor(
        &mut self,
        action: &AiAction,
        flags: &mut u32,
        world: &mut dyn AiWorldContext,
    ) -> u32 {
        let ActionParams::CloseDoor { door } = action.params else {
            return ACTIONRES_NONE;
        };
        *flags &= !ACTIONSF_BREATHE;
        let Some(d) = door else {
            return ACTIONRES_DONE;
        };
        let now = world.game_time();
        if action.time.saturating_add(2000) > now {
            return ACTIONRES_IDLE;
        }
        if action.time.saturating_add(5000) < now {
            return ACTIONRES_DONE;
        }
        let dpos = world.actor_world_pos(d).unwrap_or(self.pos);
        let dist_sq = dpos.sub(self.pos).square();
        if dist_sq > 9.0 {
            return ACTIONRES_DONE;
        }
        if dist_sq < 2.0 {
            return ACTIONRES_IDLE;
        }
        match world.door_state(d) {
            DOOR_STATE_OPEN => {
                world.door_set_state(d, DOOR_STATE_CLOSING, self.id);
                ACTIONRES_BUSY
            }
            DOOR_STATE_CLOSED | DOOR_STATE_CLOSING => ACTIONRES_DONE,
            DOOR_STATE_OPENING => ACTIONRES_IDLE,
            _ => ACTIONRES_NONE,
        }
    }

    fn tick_movetocar(
        &mut self,
        action: &mut AiAction,
        dt: u32,
        flags: &mut u32,
        world: &mut dyn AiWorldContext,
    ) -> u32 {
        let ActionParams::MoveToCar(p) = &mut action.params else {
            return ACTIONRES_NONE;
        };
        self.do_crouched(false);
        if self.car.is_some() {
            return ACTIONRES_DONE;
        }
        let Some((place_pos, place_dir)) = world.car_placement(p.car, p.seat.max(0) as u32) else {
            return ACTIONRES_DONE;
        };
        if (p.flags & MOVETOCARF_TIMED) != 0 && (p.flags >> 16) > 20_000 {
            p.flags |= MOVETOCARF_GIVE_UP;
        }
        let delta = self.pos.sub(place_pos);
        let flat = Vec2::new(delta.x, delta.z);
        if flat.square() < p.end_dist_sq {
            if self.human_look_to(place_pos.add(place_dir), dt) {
                *flags &= !ACTIONSF_BREATHE;
                return ACTIONRES_BUSY;
            }
            return ACTIONRES_DONE;
        }
        let now = world.game_time();
        let active_path = action.time != 0
            && p.path
                .as_ref()
                .is_some_and(|pa| !pa.is_blocked() && !pa.is_failed());
        if active_path {
            let moved_sq = place_pos.sub(p.pos).square();
            p.pos = place_pos;
            if moved_sq <= p.end_dist_sq {
                if let Some(pa) = p.path.as_mut() {
                    if pa.spec_nodes_count > 0 || pa.stuck_count > 5 {
                        let spent = (p.flags >> 16).saturating_add(dt).min(0xffff);
                        p.flags = (p.flags & 0xffff) | (spent << 16);
                    }
                    pa.tick_towards(
                        &mut self.pos,
                        &mut self.dir,
                        dt,
                        (p.flags & MOVETOCARF_RUN) != 0,
                    );
                    if self.handle_path_special(pa, world) {
                        return ACTIONRES_BUSY;
                    }
                    if pa.state != AIPATH_END {
                        *flags &= !ACTIONSF_BREATHE;
                        return ACTIONRES_BUSY;
                    }
                }
                p.path = None;
                return ACTIONRES_BUSY;
            }
        } else if let Some(pa) = p.path.as_ref() {
            if pa.is_blocked() {
                let spent = (p.flags >> 16).saturating_add(dt).min(0xffff);
                p.flags = (p.flags & 0xffff) | (spent << 16);
                if pa.has_blocked_con() {
                    self.add_blocked_con(pa.blocked);
                }
                p.path = world.find_way_shortest(self.pos, place_pos, p.way_mode, true);
                action.time = now;
                if let Some(np) = p.path.as_mut() {
                    np.get_next_normal_waypoint(self.pos);
                }
                return ACTIONRES_BUSY;
            }
            if !pa.is_failed() && action.time.saturating_add(1000) >= now {
                return ACTIONRES_BUSY;
            }
        } else if action.time.saturating_add(1000) >= now {
            return ACTIONRES_BUSY;
        }

        let spent = (p.flags >> 16).saturating_add(2000).min(0xffff);
        p.flags = (p.flags & 0xffff) | (spent << 16);
        p.path = world.find_way_shortest(self.pos, place_pos, p.way_mode, false);
        if let Some(np) = p.path.as_mut() {
            np.get_next_normal_waypoint(self.pos);
        }
        action.time = now;
        ACTIONRES_BUSY
    }

    fn tick_stepaway(
        &mut self,
        action: &mut AiAction,
        flags: &mut u32,
        world: &mut dyn AiWorldContext,
    ) -> u32 {
        let ActionParams::StepAway(p) = &mut action.params else {
            return ACTIONRES_NONE;
        };
        let now = world.game_time();
        match p.state {
            0 => {
                action.time = now;
                p.pos = self.pos;
                let dir = self.dir;
                let away = self
                    .pos
                    .sub(world.actor_world_pos(p.actor).unwrap_or(self.pos));
                let angle = Vec2::new(dir.x, dir.z).angle_to(Vec2::new(away.x, away.z));
                let from = self.pos.add(Vec3::new(0.0, 1.0, 0.0));
                let right = Vec3::new(dir.z, 0.0, -dir.x);
                let left = right.neg();
                let back = dir.neg();

                let candidates: [(Vec3, u32); 3] = if angle > -FRAC_PI_4 && angle < FRAC_PI_4 {
                    [(right, 3), (left, 4), (dir, 1)]
                } else if !(-2.356..=2.356).contains(&angle) {
                    [(right, 3), (left, 4), (back, 2)]
                } else if angle < 0.0 {
                    [(dir, 1), (back, 2), (left, 4)]
                } else {
                    [(dir, 1), (back, 2), (right, 3)]
                };

                let mut hits = Vec::new();
                for (probe, state_choice) in candidates {
                    match world.test_line_h(from, probe) {
                        None => {
                            p.state = state_choice;
                            break;
                        }
                        Some(h) => hits.push(h),
                    }
                }
                if p.state == 0 {
                    for h in hits {
                        if h.dynamic {
                            if let Some(owner) = h.owner {
                                if world.actor_type(owner) == Some(ACTOR_ENTITY) {
                                    world.emit_entity_event(owner, self.id, ENTITY_EVENT_STEP_AWAY);
                                }
                            }
                        }
                    }
                    return ACTIONRES_DONE;
                }
            }
            1 => self.go_front(false),
            2 => self.go_back(),
            3 => self.go_right(false),
            4 => self.go_left(false),
            _ => return ACTIONRES_DONE,
        }

        if p.pos.sub(self.pos).square() > 1.0 {
            return ACTIONRES_DONE;
        }
        if action.time != 0 && action.time.saturating_add(1800) < now {
            self.do_breath();
            return ACTIONRES_DONE;
        }
        *flags &= !ACTIONSF_BREATHE;
        ACTIONRES_BUSY
    }

    fn tick_strafe(
        &mut self,
        action: &mut AiAction,
        flags: &mut u32,
        world: &dyn AiWorldContext,
    ) -> u32 {
        let ActionParams::Strafe(p) = &mut action.params else {
            return ACTIONRES_NONE;
        };
        let now = world.game_time();
        let end_strafe = ((p.flags & STRAFEF_DISTANCE) != 0
            && self.pos.sub(p.pos).square() - p.radius_sq > 0.0)
            || now > action.time.saturating_add(p.duration);
        if end_strafe {
            if (p.flags & STRAFEF_STANDUP) != 0 {
                self.do_crouched(false);
            }
            return ACTIONRES_DONE;
        }
        if (p.flags & STRAFEF_TESTCOL) != 0 && p.time < now {
            p.time = now.saturating_add(1000);
            let origin = self.pos.add(Vec3::new(0.0, 0.5, 0.0));
            let probe = if (p.flags & STRAFEF_LEFT) != 0 {
                Some(self.dir.cross_up().scale(0.6))
            } else if (p.flags & STRAFEF_RIGHT) != 0 {
                Some(self.dir.up_cross().scale(0.6))
            } else if (p.flags & STRAFEF_FRONT) != 0 {
                Some(self.dir.scale(0.6))
            } else if (p.flags & STRAFEF_BACK) != 0 {
                Some(self.dir.scale(-0.6))
            } else {
                None
            };
            if let Some(d) = probe {
                if world.test_sphere_b(origin, d, 0.3) {
                    if (p.flags & STRAFEF_STANDUP) != 0 {
                        self.do_crouched(false);
                    }
                    return ACTIONRES_DONE;
                }
            }
        }
        if (p.flags & STRAFEF_CROUCH) != 0 {
            self.do_crouched(true);
        }
        let run = (p.flags & STRAFEF_RUN) != 0;
        if (p.flags & STRAFEF_LEFT) != 0 {
            self.go_left(run);
        }
        if (p.flags & STRAFEF_RIGHT) != 0 {
            self.go_right(run);
        }
        if (p.flags & STRAFEF_FRONT) != 0 {
            self.go_front(run);
        }
        if (p.flags & STRAFEF_BACK) != 0 {
            self.go_back();
        }
        *flags &= !ACTIONSF_BREATHE;
        ACTIONRES_BUSY
    }

    fn tick_jump(
        &mut self,
        action: &mut AiAction,
        flags: &mut u32,
        world: &dyn AiWorldContext,
    ) -> u32 {
        let ActionParams::Jump { flags: jf } = &mut action.params else {
            return ACTIONRES_NONE;
        };
        if (*jf & JUMPF_DONE) != 0 {
            if (*jf & JUMPF_STANDUP) != 0 {
                self.do_crouched(false);
            }
            if self.is_ready() {
                return ACTIONRES_DONE;
            }
        }
        let origin = self.pos.add(Vec3::new(0.0, 0.5, 0.0));
        if (*jf & JUMPF_LEFT) != 0 {
            self.do_crouched(true);
            let blocked = (*jf & JUMPF_TESTCOL) != 0
                && world.test_sphere_b(origin, self.dir.cross_up().scale(1.25), 0.2);
            if !blocked {
                self.go_left(false);
            }
        } else if (*jf & JUMPF_RIGHT) != 0 {
            self.do_crouched(true);
            let blocked = (*jf & JUMPF_TESTCOL) != 0
                && world.test_sphere_b(origin, self.dir.up_cross().scale(1.2), 0.25);
            if !blocked {
                self.go_right(false);
            }
        } else if (*jf & JUMPF_FRONT) != 0 {
            self.do_crouched(false);
            let blocked = (*jf & JUMPF_TESTCOL) != 0 && world.test_sphere_b(origin, self.dir, 0.25);
            if !blocked {
                self.go_front(true);
            }
        }
        *jf |= JUMPF_DONE;
        *flags &= !ACTIONSF_BREATHE;
        ACTIONRES_BUSY
    }

    fn tick_corner_look(&mut self, action: &mut AiAction, flags: &mut u32) -> u32 {
        let ActionParams::CornerLook(p) = &mut action.params else {
            return ACTIONRES_NONE;
        };
        match p.state {
            2 => ACTIONRES_DONE,
            1 => {
                *flags &= !(ACTIONSF_BREATHE | ACTIONSF_FORCED_BEFORE);
                *flags |= ACTIONSF_FORCED;
                if self.is_ready() {
                    p.state = 2;
                    return ACTIONRES_BUSY;
                }
                let zrak = self.character.get_zrak(&self.properties);
                if (p.flags & CORNERF_WATCH) != 0 && self.sensors.is_visible(p.target, zrak) {
                    return ACTIONRES_DONE;
                }
                ACTIONRES_BUSY
            }
            0 => {
                p.state = 1;
                *flags &= !(ACTIONSF_BREATHE | ACTIONSF_FORCED_BEFORE);
                *flags |= ACTIONSF_FORCED;
                ACTIONRES_BUSY
            }
            _ => ACTIONRES_NONE,
        }
    }

    fn tick_corner_coverfire(
        &mut self,
        action: &mut AiAction,
        flags: &mut u32,
        world: &dyn AiWorldContext,
    ) -> u32 {
        let ActionParams::CornerCoverFire(p) = &mut action.params else {
            return ACTIONRES_NONE;
        };
        if self.can_aimed() {
            self.do_aimed(true);
        }
        match p.state {
            2 => {
                *flags &= !ACTIONSF_BREATHE;
                ACTIONRES_DONE
            }
            1 => {
                *flags &= !(ACTIONSF_BREATHE | ACTIONSF_FORCED_BEFORE);
                *flags |= ACTIONSF_FORCED;
                if let (Some(wm_pos), Some(wm_dir)) = (self.weapon_model_pos, self.weapon_model_dir)
                {
                    let zrak = self.character.get_zrak(&self.properties);
                    let tpos = world.actor_world_pos(p.target).unwrap_or(self.pos);
                    if self.sensors.is_visible(p.target, zrak) {
                        self.throw_dir = tpos.add(Vec3::new(0.0, 0.8, 0.0));
                    } else {
                        let mut td = wm_pos.add(wm_dir);
                        td.y = tpos.y + 0.6;
                        self.throw_dir = td;
                    }
                }
                if self.is_ready() {
                    p.state = 2;
                }
                ACTIONRES_BUSY
            }
            0 => {
                *flags &= !(ACTIONSF_BREATHE | ACTIONSF_FORCED_BEFORE);
                *flags |= ACTIONSF_FORCED;
                p.state = if self.weapon_model_pos.is_none() {
                    2
                } else {
                    1
                };
                ACTIONRES_BUSY
            }
            _ => ACTIONRES_NONE,
        }
    }

    fn tick_corner_fire(
        &mut self,
        action: &mut AiAction,
        flags: &mut u32,
        world: &dyn AiWorldContext,
    ) -> u32 {
        let ActionParams::CornerFire(p) = &mut action.params else {
            return ACTIONRES_NONE;
        };
        if self.can_aimed() {
            self.do_aimed(true);
        }
        match p.state {
            2 => {
                *flags &= !ACTIONSF_BREATHE;
                ACTIONRES_DONE
            }
            1 => {
                *flags &= !(ACTIONSF_BREATHE | ACTIONSF_FORCED_BEFORE);
                *flags |= ACTIONSF_FORCED;
                let zrak = self.character.get_zrak(&self.properties);
                let tpos = world.actor_world_pos(p.target).unwrap_or(self.pos);
                if self.sensors.is_visible(p.target, zrak) {
                    self.throw_dir = tpos.add(Vec3::new(0.0, 0.7, 0.0));
                } else {
                    if let (Some(wm_pos), Some(wm_dir)) =
                        (self.weapon_model_pos, self.weapon_model_dir)
                    {
                        let mut td = wm_pos.add(wm_dir);
                        td.y = tpos.y + 0.6;
                        self.throw_dir = td.add(tpos).scale(0.5);
                    }
                    if self.fire_held && (p.flags & CORNERF_WATCH) != 0 {
                        self.fire_held = false;
                        p.state = 2;
                        return ACTIONRES_BUSY;
                    }
                }
                if self.is_ready() {
                    p.state = 2;
                }
                ACTIONRES_BUSY
            }
            0 => {
                *flags &= !(ACTIONSF_BREATHE | ACTIONSF_FORCED_BEFORE);
                *flags |= ACTIONSF_FORCED;
                p.state = if self.weapon_model_pos.is_none() {
                    2
                } else {
                    1
                };
                ACTIONRES_BUSY
            }
            _ => ACTIONRES_NONE,
        }
    }

    fn tick_corner_takepos(
        &mut self,
        action: &mut AiAction,
        dt: u32,
        kind: u32,
        flags: &mut u32,
        world: &mut dyn AiWorldContext,
    ) -> u32 {
        let ActionParams::CornerTakePos(p) = &mut action.params else {
            return ACTIONRES_NONE;
        };
        let now = world.game_time();
        if let Some(cid) = p.info.corner {
            if let Some(snap) = world.corner_query(cid) {
                if snap.user.is_some()
                    && snap.user != Some(self.id)
                    && snap.use_time.saturating_add(5000) > now
                {
                    self.fight_modes.preffer_mode(FIGHTMODE_CORNER, -5.0, now);
                    self.fight_modes.request_finish_mode(FIGHTMODE_CORNER);
                    return ACTIONRES_DONE;
                }
            }
            world.corner_claim(cid, self.id, now);
        }

        match p.state {
            0 => {
                self.do_aimed(false);
                let tpos = world.actor_world_pos(p.target).unwrap_or(self.pos);
                p.target_pos = tpos;
                if let Some(cid) = p.info.corner {
                    let Some((hpos, hdir, hside)) =
                        world.has_corner_vis_hide(cid, tpos, self.crouching)
                    else {
                        self.fight_modes.preffer_mode(FIGHTMODE_CROUCH, 1.0, now);
                        self.fight_modes.preffer_mode(FIGHTMODE_CORNER, -5.0, now);
                        self.fight_modes.request_finish_mode(FIGHTMODE_CORNER);
                        return ACTIONRES_DONE;
                    };
                    p.info.pos = hpos;
                    p.info.dir = hdir;
                    p.info.side = hside;
                    if p.path.is_none() {
                        p.path =
                            world.find_way_shortest(self.pos, p.info.pos, ENTITY_AI_WEBF, false);
                        let Some(pa) = p.path.as_mut() else {
                            self.fight_modes.preffer_mode(FIGHTMODE_CORNER, -5.0, now);
                            self.fight_modes.request_finish_mode(FIGHTMODE_CORNER);
                            return ACTIONRES_DONE;
                        };
                        pa.get_next_normal_waypoint(self.pos);
                    }
                } else if let Some((mut pa, info)) =
                    world.find_way_corner_near(self.pos, tpos, ENTITY_AI_WEBF, false)
                {
                    p.info = info;
                    pa.get_next_normal_waypoint(self.pos);
                    p.path = Some(pa);
                } else {
                    self.fight_modes.preffer_mode(FIGHTMODE_CORNER, -5.0, now);
                    self.fight_modes.request_finish_mode(FIGHTMODE_CORNER);
                    return ACTIONRES_DONE;
                }
                p.state = 1;
                p.time = now.saturating_add(2000);
                *flags &= !ACTIONSF_BREATHE;
                ACTIONRES_BUSY
            }
            1 => {
                let mut tpos = world.actor_world_pos(p.target).unwrap_or(self.pos);
                let moved = tpos.sub(p.target_pos).square();
                let mut to_cover = self.pos.sub(p.info.pos);
                to_cover.y = 0.0;
                tpos.y += 1.0;
                let zrak = self.character.get_zrak(&self.properties);
                let visible = self.sensors.is_visible(p.target, zrak);
                let aligned_body = visible
                    && self
                        .right_hand_pos
                        .map(|hp| tpos.sub(hp).normalize().dot(self.dir) > 0.7)
                        .unwrap_or(true);
                self.do_aimed(aligned_body);
                if visible && self.aimed && self.can_safe_shoot(p.target, true, false, world) {
                    let dot = match (self.right_hand_pos, self.right_hand_dir) {
                        (Some(hp), Some(hd)) => tpos.sub(hp).normalize().dot(hd),
                        _ => 1.0,
                    };
                    if dot > 0.707 {
                        self.do_shoot_timed(true, Some(tpos), Some(p.target), world);
                        self.do_shoot_timed(false, None, None, world);
                    }
                }
                if to_cover.square() < 0.12 {
                    p.state = 2;
                    *flags &= !ACTIONSF_BREATHE;
                    return ACTIONRES_BUSY;
                }
                if moved > 9.0 && now > p.time {
                    *flags &= !ACTIONSF_BREATHE;
                    p.path = None;
                    p.state = 0;
                    return ACTIONRES_BUSY;
                }
                let bad_path = p
                    .path
                    .as_ref()
                    .is_none_or(|pa| pa.is_blocked() || pa.is_failed() || pa.stuck_count > 30);
                if bad_path {
                    self.fight_modes.preffer_mode(FIGHTMODE_CROUCH, 1.0, now);
                    self.fight_modes.preffer_mode(FIGHTMODE_CORNER, -5.0, now);
                    self.fight_modes.request_finish_mode(FIGHTMODE_CORNER);
                    return ACTIONRES_DONE;
                }
                self.do_crouched(false);
                if let Some(pa) = p.path.as_mut() {
                    pa.tick_towards(&mut self.pos, &mut self.dir, dt, true);
                    if pa.state == AIPATH_END {
                        p.state = 2;
                    }
                }
                *flags &= !ACTIONSF_BREATHE;
                ACTIONRES_BUSY
            }
            2 => {
                self.do_aimed(true);
                let away = self.pos.sub(p.target_pos).normalize();
                if away.dot(self.dir) < -0.1 {
                    self.turn_turn();
                    return ACTIONRES_BUSY;
                }
                if self.human_look_to(self.pos.add(away), kind.max(16)) {
                    *flags &= !ACTIONSF_BREATHE;
                    return ACTIONRES_BUSY;
                }
                *flags &= !ACTIONSF_BREATHE;
                p.state = 5;
                ACTIONRES_BUSY
            }
            3 => {
                *flags &= !ACTIONSF_BREATHE;
                ACTIONRES_BUSY
            }
            4 => {
                let view = match p.info.side {
                    0 => CornerView::Right,
                    1 => CornerView::Left,
                    _ => CornerView::Crouch,
                };
                if p.info.side == 1 {
                    let cf = self.action_manager.make_action(
                        AIACTION_CORNERCOVERFIRE,
                        0,
                        0,
                        ActionParams::CornerCoverFire(Box::new(AiCornerParams {
                            flags: 0,
                            state: 0,
                            view,
                            target: p.target,
                        })),
                    );
                    self.action_manager.add_job(cf);
                }
                let f = self.action_manager.make_action(
                    AIACTION_CORNERFIRE,
                    0,
                    0,
                    ActionParams::CornerFire(Box::new(AiCornerParams {
                        flags: 0,
                        state: 0,
                        view,
                        target: p.target,
                    })),
                );
                self.action_manager.add_job(f);
                p.state = 5;
                ACTIONRES_BUSY
            }
            5 => {
                if self.can_aimed() {
                    self.do_aimed(true);
                }
                *flags &= !ACTIONSF_BREATHE;
                ACTIONRES_DONE
            }
            _ => ACTIONRES_NONE,
        }
    }

    fn tick_corner_fight(
        &mut self,
        action: &mut AiAction,
        dt: u32,
        kind: u32,
        flags: &mut u32,
        world: &mut dyn AiWorldContext,
    ) -> u32 {
        let ActionParams::CornerFight(p) = &mut action.params else {
            return ACTIONRES_NONE;
        };
        let now = world.game_time();
        if self.fight_modes.mode_must_finish(FIGHTMODE_CORNER) {
            self.fight_modes.finish_mode(now);
            return ACTIONRES_DONE;
        }
        if (self.script_flags & ESCRIPTF_BLASTFIRE) != 0 {
            if let Some(tc) = world.actor_car(p.target) {
                if world.actor_type(tc) == Some(ACTOR_CAR) {
                    self.fight_modes.preffer_mode(FIGHTMODE_NORMAL, 10.0, now);
                    self.fight_modes.preffer_mode(FIGHTMODE_CORNER, -10.0, now);
                }
            }
        }
        self.anim_set = 0;
        if self.maybe_derive_follow_player(world) {
            return ACTIONRES_BUSY;
        }
        if self.faction == ENTITY_FACTION_POLICE {
            if let Some(pa) = world.police_action_by_id(self.police_action_id) {
                let tc = world.actor_car(p.target);
                if (tc.is_some() || !pa.on_foot) && tc != pa.suspect_car {
                    self.do_crouched(false);
                    self.fight_modes.preffer_mode(FIGHTMODE_CORNER, -5.0, now);
                    self.fight_modes.preffer_mode(FIGHTMODE_CROUCH, -5.0, now);
                    self.fight_modes.preffer_mode(FIGHTMODE_NORMAL, 5.0, now);
                    self.fight_modes.finish_mode(now);
                    return ACTIONRES_DONE;
                }
            }
        }
        if let Some(cid) = p.info.corner {
            if let Some(snap) = world.corner_query(cid) {
                if snap.user.is_some()
                    && snap.user != Some(self.id)
                    && snap.use_time.saturating_add(5000) > now
                {
                    self.fight_modes.finish_mode(now);
                    self.fight_modes.preffer_mode(FIGHTMODE_CORNER, -5.0, now);
                    return ACTIONRES_DONE;
                }
            }
            world.corner_claim(cid, self.id, now);
        }

        match p.state {
            CORNERFIGHT_STATE_TAKEPOS => {
                let tp = self.action_manager.make_action(
                    AIACTION_CORNERTAKEPOS,
                    0,
                    0,
                    ActionParams::CornerTakePos(Box::new(AiCornerTakePosParams {
                        info: p.info,
                        target_pos: Vec3::ZERO,
                        time: 0,
                        state: 0,
                        path: None,
                        target: p.target,
                    })),
                );
                self.action_manager.derive_job(tp);
                p.state = CORNERFIGHT_STATE_CHECK;
                *flags &= !ACTIONSF_BREATHE;
                ACTIONRES_BUSY
            }
            CORNERFIGHT_STATE_CHOOSE => {
                let mut to_cover = p.info.pos.sub(self.pos);
                to_cover.y = 0.0;
                let enemy_pos = world.actor_world_pos(p.target).unwrap_or(self.pos);
                let k_dist =
                    sanitize_f32(1.0 - enemy_pos.sub(self.pos).square() / 100.0).clamp(0.0, 1.0);
                *flags &= !ACTIONSF_BREATHE;
                if to_cover.square() > 0.25 {
                    p.state = CORNERFIGHT_STATE_CHECK;
                    return ACTIONRES_BUSY;
                }
                if (p.flags & CORNERFIGHTF_CROUCH) != 0 {
                    self.do_crouched(true);
                }
                if now.saturating_sub(p.job_time) < 2000 {
                    return ACTIONRES_BUSY;
                }
                let log = self.logs.get_log(p.target).copied().unwrap_or_default();
                p.log_time = log.contact_time.max(log.seen_time);
                let k_wait = (now.saturating_sub(p.state_time) as f32) / 10_000.0 + 0.25;
                let k_anger = sanitize_f32(log.anger);
                let k_fear = sanitize_f32(log.fear);
                let k_state = (now.saturating_sub(p.job_time) as f32) / 10_000.0;
                let k_last = (now.saturating_sub(p.log_time) as f32) / 10_000.0;
                let k_hit = self.fight_modes.get_hit_stat(FIGHTMODE_CORNER);
                let k_ready = self.weapon_get_ready();

                let candidates = [
                    (0usize, CORNERFIGHT_STATE_FIRE),
                    (1, CORNERFIGHT_STATE_COVERFIRE),
                    (2, CORNERFIGHT_STATE_LOOK),
                    (3, CORNERFIGHT_STATE_CHOOSE),
                    (4, CORNERFIGHT_STATE_ESCAPE),
                ];
                let mut pick = CORNERFIGHT_STATE_FIRE;
                let mut best = f32::NEG_INFINITY;
                for (row, state_id) in candidates {
                    let ready_weight = if row < 4 {
                        CORNERFIGHT_TABLE[3][6]
                    } else {
                        CORNERFIGHT_TABLE[4][6]
                    };
                    let mut score = CORNERFIGHT_TABLE[row][0] * k_anger
                        + CORNERFIGHT_TABLE[row][1] * k_fear
                        + CORNERFIGHT_TABLE[row][2] * k_state
                        + CORNERFIGHT_TABLE[row][3] * k_last
                        + CORNERFIGHT_TABLE[row][4] * k_hit
                        + CORNERFIGHT_TABLE[row][5] * k_dist
                        + ready_weight * k_ready;
                    if p.last_job_state == state_id {
                        score -= k_wait * CORNERFIGHT_TABLE[row][7];
                    }
                    let score = sanitize_f32(score);
                    if score.total_cmp(&best).is_gt() {
                        best = score;
                        pick = state_id;
                    }
                }
                if p.state != pick && pick != CORNERFIGHT_STATE_CHOOSE {
                    p.state_time = now;
                }
                p.state = pick;
                ACTIONRES_BUSY
            }
            CORNERFIGHT_STATE_CHECK => {
                *flags &= !ACTIONSF_BREATHE;
                let tpos = world.actor_world_pos(p.target).unwrap_or(self.pos);
                let hide = p
                    .info
                    .corner
                    .and_then(|cid| world.has_corner_vis_hide(cid, tpos, self.crouching));
                if let Some((hpos, hdir, hside)) = hide {
                    p.info.pos = hpos;
                    p.info.dir = hdir;
                    p.info.side = hside;
                    let mut d = hpos.sub(self.pos);
                    d.y = 0.0;
                    let dist = d.magnitude();
                    if dist > 1.0 {
                        p.state = CORNERFIGHT_STATE_ESCAPE;
                        self.fight_modes.preffer_mode(FIGHTMODE_CORNER, -10.0, now);
                        return ACTIONRES_BUSY;
                    }
                    p.state = CORNERFIGHT_STATE_GOTO_COVER;
                    let until = now.saturating_add((dist * 1.8) as u32) & 0x0fff_ffff;
                    p.flags = (p.flags & 0xf) | (until << 4);
                    return ACTIONRES_BUSY;
                }
                self.fight_modes.preffer_mode(FIGHTMODE_CROUCH, 1.0, now);
                self.fight_modes.preffer_mode(FIGHTMODE_CORNER, -10.0, now);
                self.fight_modes.finish_mode(now);
                ACTIONRES_DONE
            }
            CORNERFIGHT_STATE_GOTO_COVER => {
                let until = p.flags >> 4;
                if until != 0 && now > until {
                    if now.saturating_add(2000) <= until {
                        self.fight_modes.preffer_mode(FIGHTMODE_CROUCH, 1.0, now);
                        self.fight_modes.preffer_mode(FIGHTMODE_CORNER, -10.0, now);
                        self.fight_modes.finish_mode(now);
                        return ACTIONRES_DONE;
                    }
                    if self.human_look_to(p.info.pos.add(p.info.dir), (kind * 2).max(16)) {
                        *flags &= !ACTIONSF_BREATHE;
                        return ACTIONRES_BUSY;
                    }
                    p.state = CORNERFIGHT_STATE_STRAFE;
                    return ACTIONRES_BUSY;
                }
                let mut d = p.info.pos.sub(self.pos);
                d.y = 0.0;
                let dist = d.magnitude();
                if dist > 1.5 {
                    p.state = CORNERFIGHT_STATE_TAKEPOS;
                    return ACTIONRES_BUSY;
                }
                if dist < 0.3 || !self.human_move_to(p.info.pos, dt, true) {
                    p.state = CORNERFIGHT_STATE_FACE;
                }
                *flags &= !ACTIONSF_BREATHE;
                ACTIONRES_BUSY
            }
            CORNERFIGHT_STATE_SIDESTEP => {
                let until = p.flags >> 4;
                if until != 0 && now > until {
                    self.fight_modes.preffer_mode(FIGHTMODE_CROUCH, 1.0, now);
                    self.fight_modes.preffer_mode(FIGHTMODE_CORNER, -10.0, now);
                    self.fight_modes.finish_mode(now);
                    return ACTIONRES_DONE;
                }
                let mut d = p.info.pos.sub(self.pos);
                d.y = 0.0;
                let dist = d.magnitude();
                if dist < 0.35 {
                    p.state = CORNERFIGHT_STATE_FACE;
                    return ACTIONRES_BUSY;
                }
                let nd = d.scale(safe_div(1.0, dist));
                let side = nd.dot(self.dir.up_cross());
                if side > 0.65 {
                    self.go_right(true);
                } else if side < -0.65 {
                    self.go_left(true);
                } else {
                    p.state = CORNERFIGHT_STATE_GOTO_COVER;
                }
                *flags &= !ACTIONSF_BREATHE;
                ACTIONRES_BUSY
            }
            CORNERFIGHT_STATE_FACE => {
                let until = p.flags >> 4;
                if until != 0 && now > until {
                    self.fight_modes.preffer_mode(FIGHTMODE_CROUCH, 1.0, now);
                    self.fight_modes.preffer_mode(FIGHTMODE_CORNER, -10.0, now);
                    self.fight_modes.finish_mode(now);
                    return ACTIONRES_DONE;
                }
                let mut cur = self.dir;
                cur.y = 0.0;
                let facing = cur.normalize().dot(p.info.dir);
                if facing > 0.95 {
                    p.state = CORNERFIGHT_STATE_CHOOSE;
                    return ACTIONRES_BUSY;
                }
                if facing < -0.8 {
                    p.state = CORNERFIGHT_STATE_CHOOSE;
                    self.turn_turn();
                    return ACTIONRES_BUSY;
                }
                if !self.human_look_to(p.info.pos.add(p.info.dir), dt.saturating_mul(2)) {
                    p.state = CORNERFIGHT_STATE_CHOOSE;
                    return ACTIONRES_BUSY;
                }
                *flags &= !ACTIONSF_BREATHE;
                ACTIONRES_BUSY
            }
            CORNERFIGHT_STATE_FIRE | CORNERFIGHT_STATE_COVERFIRE | CORNERFIGHT_STATE_LOOK => {
                let mut d = p.info.pos.sub(self.pos);
                d.y = 0.0;
                if d.square() > 0.35 {
                    p.state = CORNERFIGHT_STATE_CHECK;
                    return ACTIONRES_BUSY;
                }
                *flags &= !ACTIONSF_BREATHE;
                let (atype, params) = match p.state {
                    CORNERFIGHT_STATE_FIRE => (
                        AIACTION_CORNERFIRE,
                        ActionParams::CornerFire(Box::new(AiCornerParams {
                            flags: 3,
                            state: 0,
                            view: p.view,
                            target: p.target,
                        })),
                    ),
                    CORNERFIGHT_STATE_COVERFIRE => (
                        AIACTION_CORNERCOVERFIRE,
                        ActionParams::CornerCoverFire(Box::new(AiCornerParams {
                            flags: 3,
                            state: 0,
                            view: p.view,
                            target: p.target,
                        })),
                    ),
                    _ => (
                        AIACTION_CORNERLOOK,
                        ActionParams::CornerLook(Box::new(AiCornerParams {
                            flags: 0,
                            state: 0,
                            view: p.view,
                            target: p.target,
                        })),
                    ),
                };
                let derived = self.action_manager.make_action(atype, 0, 0, params);
                self.action_manager.derive_job(derived);
                p.job_time = now;
                p.last_job_state = p.state;
                p.state = CORNERFIGHT_STATE_CHECK;
                ACTIONRES_BUSY
            }
            CORNERFIGHT_STATE_ESCAPE => {
                if (p.flags & CORNERFIGHTF_JUMP) != 0 {
                    self.turn_turn();
                    p.state = CORNERFIGHT_STATE_JUMP;
                    *flags &= !ACTIONSF_BREATHE;
                    return ACTIONRES_BUSY;
                }
                if (p.flags & CORNERFIGHTF_STRAFE) != 0 {
                    self.turn_turn();
                    p.state = CORNERFIGHT_STATE_STRAFE;
                    *flags &= !ACTIONSF_BREATHE;
                    return ACTIONRES_BUSY;
                }
                self.fight_modes.preffer_mode(FIGHTMODE_CROUCH, 5.0, now);
                self.fight_modes.preffer_mode(FIGHTMODE_CORNER, -5.0, now);
                self.fight_modes.finish_mode(now);
                ACTIONRES_DONE
            }
            CORNERFIGHT_STATE_JUMP => {
                let mut jf = match p.view {
                    CornerView::Left => JUMPF_TESTCOL | JUMPF_RIGHT,
                    _ => JUMPF_TESTCOL | JUMPF_LEFT,
                };
                if (p.flags & CORNERFIGHTF_STANDUP) != 0 {
                    jf |= JUMPF_STANDUP;
                }
                let j = self.action_manager.make_action(
                    AIACTION_JUMP,
                    0,
                    0,
                    ActionParams::Jump { flags: jf },
                );
                self.action_manager.derive_job(j);
                p.flags = 0;
                p.state = CORNERFIGHT_STATE_ESCAPE;
                ACTIONRES_BUSY
            }
            CORNERFIGHT_STATE_STRAFE => {
                let mut sf = match p.view {
                    CornerView::Left => {
                        STRAFEF_TESTCOL | STRAFEF_DISTANCE | STRAFEF_RUN | STRAFEF_RIGHT
                    }
                    _ => STRAFEF_TESTCOL | STRAFEF_DISTANCE | STRAFEF_RUN | STRAFEF_LEFT,
                };
                if (p.flags & CORNERFIGHTF_STANDUP) != 0 {
                    sf |= STRAFEF_STANDUP;
                }
                let st = self.action_manager.make_action(
                    AIACTION_STRAFE,
                    0,
                    now,
                    ActionParams::Strafe(Box::new(AiStrafeParams {
                        pos: self.pos,
                        radius_sq: 2.25,
                        flags: sf,
                        time: now,
                        duration: 2000,
                    })),
                );
                self.action_manager.derive_job(st);
                p.flags = 0;
                p.state = CORNERFIGHT_STATE_ESCAPE;
                ACTIONRES_BUSY
            }
            _ => ACTIONRES_NONE,
        }
    }
}

impl AiEntity {
    fn tick_crouch_fight(
        &mut self,
        action: &mut AiAction,
        dt: u32,
        flags: &mut u32,
        world: &mut dyn AiWorldContext,
    ) -> u32 {
        let ActionParams::CrouchFight(q) = &mut action.params else {
            return ACTIONRES_NONE;
        };
        let now = world.game_time();
        self.anim_set = 0;
        if self.maybe_derive_follow_player(world) {
            return ACTIONRES_BUSY;
        }
        let target = q.target;
        let other_pos = world.actor_world_pos(target).unwrap_or(self.pos);
        let to_enemy = other_pos.sub(self.pos);
        let dist2 = to_enemy.square();

        if self.faction == ENTITY_FACTION_POLICE {
            if let Some(pa) = world.police_action_by_id(self.police_action_id) {
                let tc = world.actor_car(target);
                if (tc.is_some() || !pa.on_foot) && tc != pa.suspect_car {
                    self.fight_modes.preffer_mode(FIGHTMODE_CROUCH, -5.0, now);
                    self.fight_modes.preffer_mode(FIGHTMODE_NORMAL, 5.0, now);
                    self.fight_modes.finish_mode(now);
                    if (q.flags & CROUCHFIGHTF_GUARD) == 0 {
                        if (q.flags & CROUCHFIGHTF_STANDUP) != 0 {
                            self.do_crouched(false);
                        }
                        return ACTIONRES_DONE;
                    }
                    return ACTIONRES_BUSY;
                }
            }
        }

        let mut can_fire = true;
        let mut seen = false;
        let zrak = self.character.get_zrak(&self.properties);
        let sluch = self.character.get_sluch(&self.properties);

        if dist2 < 1.0 {
            if !self.action_manager.has_action(AIACTION_STEPAWAY, false)
                && !self.action_manager.has_action(AIACTION_STRAFE, false)
            {
                let m = if self.rng.rnd(4) != 3 {
                    self.action_manager.make_action(
                        AIACTION_STRAFE,
                        action.uid,
                        now,
                        ActionParams::Strafe(Box::new(AiStrafeParams {
                            pos: self.pos,
                            radius_sq: 0.25,
                            flags: STRAFEF_BACK,
                            time: now,
                            duration: 1000,
                        })),
                    )
                } else {
                    self.action_manager.make_action(
                        AIACTION_STEPAWAY,
                        action.uid,
                        0,
                        ActionParams::StepAway(Box::new(AiStepAwayParams {
                            pos: Vec3::ZERO,
                            state: 0,
                            actor: target,
                        })),
                    )
                };
                self.action_manager.add_modifier(m);
            }
        } else {
            let max_r = self.weapon_get_max_range();
            if dist2 > max_r * max_r * sanitize_f32(self.hit_ratio) {
                self.do_aimed(false);
                self.fight_modes.preffer_mode(FIGHTMODE_CROUCH, -5.0, now);
                self.fight_modes.preffer_mode(FIGHTMODE_CORNER, -5.0, now);
                self.fight_modes.preffer_mode(FIGHTMODE_NORMAL, 5.0, now);
                self.fight_modes.finish_mode(now);
                if (q.flags & CROUCHFIGHTF_GUARD) == 0 {
                    if (q.flags & CROUCHFIGHTF_STANDUP) != 0 {
                        self.do_crouched(false);
                    }
                    return ACTIONRES_DONE;
                }
                can_fire = false;
            }
            seen = self.sensors.is_visible(target, zrak);
            if seen {
                self.talkman
                    .say(2, 20000, 10000, 5000, 0, 25, 0, now, &mut self.rng);
            }
            if self.weapon_ready > 0.98 {
                self.talkman.say(4, 0, 0, 400, 0, 5, 2, now, &mut self.rng);
            }
            let mut heard = false;
            let mut sniffed = false;
            if !seen {
                heard = self.sensors.is_hearable(target, 0, true, sluch, now);
                if let Some((lp, _, lt, _)) =
                    self.sensors
                        .sniff(target, zrak, self.script_flags, now, world)
                {
                    q.last_pos = lp;
                    q.last_pos_time = lt;
                    if lt.saturating_add(5000) >= now {
                        sniffed = true;
                    }
                }
                let is_guard = (q.flags & CROUCHFIGHTF_GUARD) != 0;
                if !sniffed && !heard && !is_guard {
                    self.do_aimed(false);
                    if (q.flags & CROUCHFIGHTF_STANDUP) != 0 {
                        self.do_crouched(false);
                    }
                    self.fight_modes.preffer_mode(FIGHTMODE_CROUCH, -5.0, now);
                    self.fight_modes.preffer_mode(FIGHTMODE_NORMAL, 5.0, now);
                    self.fight_modes.finish_mode(now);
                    return ACTIONRES_DONE;
                }
            }

            if (q.flags & CROUCHFIGHTF_STAND) != 0 {
                if self.crouching {
                    self.do_crouched(false);
                }
            } else if !self.crouching {
                self.do_crouched(true);
            }

            if q.move_time.saturating_add(1000) <= now {
                q.hit_stat_change = self.fight_modes.get_hit_stat(FIGHTMODE_CROUCH) - q.hit_stat;
                q.hit_stat += q.hit_stat_change;
                q.hit_stat_time = now;
                let diff = self.dir;
                let side = diff.up_cross();
                let rel = self.pos.sub(q.pos);
                let inv_range_sq = safe_div(1.0, q.range_sq.max(0.01));
                let mut k1 = sanitize_f32(1.0 - rel.add(side).square() * inv_range_sq).max(0.0);
                let mut k2 = sanitize_f32(1.0 - rel.sub(side).square() * inv_range_sq).max(0.0);
                let mut k3 = sanitize_f32(1.0 - rel.add(diff).square() * inv_range_sq).max(0.0);
                let mut k4 = sanitize_f32(1.0 - rel.sub(diff).square() * inv_range_sq).max(0.0);
                let mut threshold = 0.7f32;
                let jump_chance: u32;
                let mut do_pick = true;

                if (q.flags & CROUCHFIGHTF_GUARD) == 0 && self.rng.rnd(8) == 1 {
                    q.pos = self.pos;
                }
                if q.hit_stat_change > 0.1 {
                    jump_chance = 2;
                    k3 *= 0.25;
                    threshold = 0.035;
                    match q.last_move {
                        CROUCHFIGHT_MOVE_RIGHT => k1 = (k1 - 0.2).max(0.0),
                        CROUCHFIGHT_MOVE_LEFT => k2 = (k2 - 0.2).max(0.0),
                        CROUCHFIGHT_MOVE_FRONT => k3 = (k3 - 0.35).max(0.0),
                        CROUCHFIGHT_MOVE_BACK => k4 = (k4 - 0.1).max(0.0),
                        CROUCHFIGHT_MOVE_NONE => {
                            k4 += 0.1;
                            threshold = 0.0;
                        }
                        _ => {}
                    }
                } else {
                    jump_chance = 16;
                    if self.rng.rnd(3) != 1 {
                        q.move_time = now;
                        do_pick = false;
                    } else {
                        let r = self.rng.rnd(10) as f32 * 0.1;
                        match q.last_move {
                            CROUCHFIGHT_MOVE_RIGHT => {
                                k3 += r * 0.4;
                                k2 += 0.05;
                                k1 += 0.1;
                                k4 -= 0.15;
                            }
                            CROUCHFIGHT_MOVE_LEFT => {
                                k3 += r * 0.4;
                                k2 += 0.1;
                                k1 += 0.05;
                                k4 -= 0.15;
                            }
                            CROUCHFIGHT_MOVE_FRONT => {
                                k3 += r * 0.45;
                                k2 += 0.15;
                                k1 += 0.15;
                                k4 -= 0.25;
                            }
                            CROUCHFIGHT_MOVE_BACK => {
                                k3 += r * 0.25;
                                k2 += 0.15;
                                k1 += 0.15;
                                k4 -= 0.2;
                            }
                            _ => {
                                k3 += r * 0.25;
                                k2 += 0.15;
                                k1 += 0.15;
                                k4 -= 0.15;
                            }
                        }
                    }
                }

                if do_pick {
                    let mut best = threshold;
                    let mut pick = CROUCHFIGHT_MOVE_NONE;
                    let mut jump_flags = 0u32;
                    let mut strafe_flags = 0u32;
                    let crouch_bit = if self.crouching { STRAFEF_CROUCH } else { 0 };
                    if k1 > best {
                        best = k1;
                        pick = CROUCHFIGHT_MOVE_RIGHT;
                        strafe_flags = STRAFEF_DISTANCE | STRAFEF_RUN | crouch_bit | STRAFEF_RIGHT;
                        jump_flags = JUMPF_TESTCOL | JUMPF_RIGHT;
                    }
                    if k2 > best {
                        best = k2;
                        pick = CROUCHFIGHT_MOVE_LEFT;
                        strafe_flags = STRAFEF_DISTANCE | STRAFEF_RUN | crouch_bit | STRAFEF_LEFT;
                        jump_flags = JUMPF_TESTCOL | JUMPF_LEFT;
                    }
                    if k3 > best {
                        best = k3;
                        pick = CROUCHFIGHT_MOVE_FRONT;
                        strafe_flags = STRAFEF_DISTANCE | STRAFEF_RUN | crouch_bit | STRAFEF_FRONT;
                        jump_flags = 0;
                    }
                    if k4 > best {
                        pick = CROUCHFIGHT_MOVE_BACK;
                        strafe_flags = STRAFEF_DISTANCE | STRAFEF_RUN | crouch_bit | STRAFEF_BACK;
                        jump_flags = 0;
                    }
                    strafe_flags |= STRAFEF_TESTCOL;
                    q.move_time = now;
                    q.last_move = pick;
                    q.hit_stat_change = 0.0;
                    if pick != CROUCHFIGHT_MOVE_NONE {
                        let m = if jump_flags != 0 && self.rng.rnd(jump_chance) == 1 {
                            self.action_manager.make_action(
                                AIACTION_JUMP,
                                action.uid,
                                0,
                                ActionParams::Jump { flags: jump_flags },
                            )
                        } else {
                            self.action_manager.make_action(
                                AIACTION_STRAFE,
                                action.uid,
                                now,
                                ActionParams::Strafe(Box::new(AiStrafeParams {
                                    pos: self.pos,
                                    radius_sq: 1.0,
                                    flags: strafe_flags,
                                    time: now,
                                    duration: 2000,
                                })),
                            )
                        };
                        self.action_manager.add_modifier(m);
                    }
                }
            }

            let mut look_target = other_pos;
            if sniffed {
                look_target = q.last_pos;
            }
            if heard {
                if let Some((hp, _)) = self
                    .sensors
                    .hear(target, ARENA_SOUND_STEP, sluch)
                    .or_else(|| self.sensors.hear(target, ARENA_SOUND_SHOT, sluch))
                {
                    look_target = hp;
                    if !sniffed {
                        q.last_pos = hp;
                        q.last_pos_time = now;
                    }
                }
            }
            if !seen && !sniffed && !heard {
                if (q.flags & CROUCHFIGHTF_NOHOSTILE) != 0 {
                    if let Some((sp, _, _, _)) =
                        self.sensors
                            .sniff(target, zrak, self.script_flags, now, world)
                    {
                        if self.human_look_to(sp, dt) {
                            *flags &= !ACTIONSF_BREATHE;
                        }
                    }
                } else if q.last_pos_time.saturating_add(10_000) < now
                    && !self
                        .action_manager
                        .has_action(AIACTION_HOSTILECOVERAGE, false)
                {
                    let mut cov = AiSpaceCoverage::default();
                    cov.compute(self.head_pos);
                    let hc = self.action_manager.make_action(
                        AIACTION_HOSTILECOVERAGE,
                        action.uid,
                        now,
                        ActionParams::HostileCoverage(Box::new(AiHostileCoverageParams {
                            coverage: cov,
                            look_dir: self.dir,
                            next_time: now,
                            interval: 4000,
                            look: 666,
                            state: HOSTILECOVERAGE_STATE_WATCH,
                            look_dot: 0.0,
                            entity: self.id,
                            actors: vec![target],
                        })),
                    );
                    self.action_manager.add_modifier(hc);
                }
            } else {
                self.action_manager
                    .signal_to_childs(AIACTIONF_STOP, action.uid);
                if self.human_look_to(look_target, dt) {
                    *flags &= !ACTIONSF_BREATHE;
                    if to_enemy.normalize().dot(self.dir) <= 0.96 {
                        return ACTIONRES_BUSY;
                    }
                }
            }
        }

        if self.can_aimed() {
            self.do_aimed(true);
        }
        if seen && can_fire && self.can_safe_shoot(target, true, false, world) {
            let mut aim = other_pos.add(Vec3::new(0.0, 1.0, 0.0));
            if let Some(tcar) = world.actor_car(target) {
                if let Some(np) = world.actor_neck_pos(target) {
                    aim = np;
                }
                if (self.script_flags & ESCRIPTF_BLASTFIRE) != 0
                    && world.actor_type(tcar) == Some(ACTOR_CAR)
                {
                    aim = world.car_tank_pos(tcar);
                }
            }
            if let (Some(hp), Some(hd)) = (self.right_hand_pos, self.right_hand_dir) {
                if aim.sub(hp).normalize().dot(hd).abs() <= 0.707 {
                    return ACTIONRES_BUSY;
                }
            }
            self.do_shoot_timed(true, Some(aim), Some(target), world);
            self.do_shoot_timed(false, None, None, world);
            return ACTIONRES_BUSY;
        }
        if self.can_aimed() {
            self.do_aimed(true);
        }
        ACTIONRES_BUSY
    }

    fn add_hostile_coverage_modifier(&mut self, target: ActorId, job_uid: u32, now: u32) {
        if !self
            .action_manager
            .has_action(AIACTION_HOSTILECOVERAGE, false)
        {
            let mut cov = AiSpaceCoverage::default();
            cov.compute(self.head_pos);
            let hc = self.action_manager.make_action(
                AIACTION_HOSTILECOVERAGE,
                job_uid,
                now,
                ActionParams::HostileCoverage(Box::new(AiHostileCoverageParams {
                    coverage: cov,
                    look_dir: self.dir,
                    next_time: now,
                    interval: 2000,
                    look: 666,
                    state: HOSTILECOVERAGE_STATE_WATCH,
                    look_dot: 0.0,
                    entity: self.id,
                    actors: vec![target],
                })),
            );
            self.action_manager.add_modifier(hc);
        }
    }

    fn tick_normal_fight(
        &mut self,
        action: &mut AiAction,
        dt: u32,
        flags: &mut u32,
        world: &mut dyn AiWorldContext,
    ) -> u32 {
        let ActionParams::NormalFight(p) = &mut action.params else {
            return ACTIONRES_NONE;
        };
        let now = world.game_time();
        self.anim_set = 0;
        if self.maybe_derive_follow_player(world) {
            return ACTIONRES_BUSY;
        }
        let target = p.target;
        let zrak = self.character.get_zrak(&self.properties);
        let sluch = self.character.get_sluch(&self.properties);
        let mut visible_ok = true;
        let mut seen = self.sensors.is_visible(target, zrak);
        let mut heard = false;
        let mut sniffed = false;
        if !seen {
            heard = self.sensors.is_hearable(target, 0, true, sluch, now);
            if let Some((lp, ld, lt, _)) =
                self.sensors
                    .sniff(target, zrak, self.script_flags, now, world)
            {
                p.last_pos = lp;
                p.last_dir = ld;
                p.last_pos_time = lt;
                sniffed = true;
            }
        }
        if self.faction == ENTITY_FACTION_POLICE {
            if let Some(pa) = world.police_action_by_id(self.police_action_id) {
                let tc = world.actor_car(target);
                if (tc.is_some() || !pa.on_foot) && tc != pa.suspect_car {
                    visible_ok = false;
                    seen = false;
                    heard = false;
                    sniffed = false;
                    p.last_pos_time = pa.last_pos_time;
                    if pa.last_pos_time > 0 {
                        sniffed = true;
                        p.last_pos = pa.last_pos;
                        p.last_dir = pa.last_dir;
                    }
                }
            }
        } else if seen {
            self.talkman
                .say(2, 20000, 10000, 5000, 0, 25, 0, now, &mut self.rng);
        }
        if self.weapon_ready > 0.98 {
            self.talkman.say(4, 0, 0, 400, 0, 5, 2, now, &mut self.rng);
        }

        let target_pos = world.actor_world_pos(target).unwrap_or(self.pos);
        match p.state {
            NORMALFIGHT_STATE_FINDWAY => {
                let mut rerouted = false;
                if let Some(pa) = p.path.as_ref() {
                    if pa.is_blocked() {
                        rerouted = true;
                        if pa.has_blocked_con() {
                            self.add_blocked_con(pa.blocked);
                        }
                    }
                }
                p.path = world.find_way_shortest(self.pos, target_pos, p.way_mode, rerouted);
                if let Some(pa) = p.path.as_mut() {
                    pa.get_next_normal_waypoint(self.pos);
                    p.path_mode = 2;
                    p.pos = target_pos;
                    p.path_time = now.saturating_add(1500);
                    p.state = NORMALFIGHT_STATE_FIGHT;
                    return ACTIONRES_BUSY;
                }
                self.fight_modes.preffer_mode(FIGHTMODE_CROUCH, 10.0, now);
                self.human_look_to(target_pos, dt);
                if self.get_faction() != ENTITY_FACTION_POLICE as i32 {
                    p.state = NORMALFIGHT_STATE_GIVE_UP;
                    return ACTIONRES_BUSY;
                }
                if now.saturating_sub(p.path_time) >= 4000 {
                    self.event(self.id, ENTITY_EVENT_POLICE_NOCAR, EventData::None, world);
                }
                p.state = NORMALFIGHT_STATE_FIGHT;
                ACTIONRES_BUSY
            }
            NORMALFIGHT_STATE_FIGHT => {
                if !self.weapon_is_armed() {
                    p.state = NORMALFIGHT_STATE_WAIT_WEAPON;
                    return ACTIONRES_BUSY;
                }
                if !visible_ok {
                    p.path = None;
                    p.state = NORMALFIGHT_STATE_LOST;
                    self.pose_null_rotate();
                    return ACTIONRES_BUSY;
                }
                if !seen {
                    let Some(log) = self.logs.get_log(target) else {
                        self.add_hostile_coverage_modifier(target, action.uid, now);
                        self.pose_null_rotate();
                        p.state = NORMALFIGHT_STATE_WATCH;
                        p.path = None;
                        p.path_time = now;
                        return ACTIONRES_BUSY;
                    };
                    if log.seen_time.saturating_add(3000) < now {
                        self.pose_null_rotate();
                        self.do_aimed(false);
                        if p.turn_time.saturating_add(250) < now {
                            p.turn_time = now;
                        }
                        p.path = None;
                        if sniffed {
                            p.sense_time = now;
                            p.state = NORMALFIGHT_STATE_LOST;
                            return ACTIONRES_BUSY;
                        }
                        if heard {
                            p.sense_time = now;
                            p.state = NORMALFIGHT_STATE_HEARD;
                            return ACTIONRES_BUSY;
                        }
                        self.add_hostile_coverage_modifier(target, action.uid, now);
                        p.state = NORMALFIGHT_STATE_WATCH;
                        p.path_time = now;
                        return ACTIONRES_BUSY;
                    }
                }

                let mut flat = target_pos.sub(self.pos);
                flat.y = 0.0;
                let mut dist2 = flat.square();
                let mut stay_put = false;
                if let Some(tcar) = world.actor_car(target) {
                    if world.actor_type(tcar) == Some(ACTOR_CAR) {
                        if self.car.is_none()
                            && world.car_speed(tcar) < 0.5
                            && dist2 < 16.0
                            && world.car_is_usable(tcar, CARUSABLE_WHEELS)
                            && (self.script_flags & ESCRIPTF_NEVYHAZUJ) == 0
                        {
                            let kd = self.action_manager.make_action(
                                AIACTION_KICKDRIVER,
                                0,
                                0,
                                ActionParams::KickDriver(Box::new(AiKickDriverParams {
                                    pos: Vec3::ZERO,
                                    max_dist_sq: 10_000.0,
                                    door_dist_sq: 0.09,
                                    way_mode: ENTITY_AI_WEBF,
                                    state: KICKDRIVER_STATE_GOTO,
                                    car: tcar,
                                    human: target,
                                    path: None,
                                })),
                            );
                            self.action_manager.derive_job(kd);
                            return ACTIONRES_BUSY;
                        }
                        if dist2 < 25.0 && !world.car_is_usable(tcar, CARUSABLE_WHEELS) {
                            self.fight_modes.preffer_mode(FIGHTMODE_CROUCH, 3.0, now);
                            stay_put = true;
                        }
                    }
                }
                if dist2 < 1.0
                    && !self.action_manager.has_action(AIACTION_STEPAWAY, false)
                    && !self.action_manager.has_action(AIACTION_STRAFE, false)
                {
                    let m = if self.rng.rnd(4) != 3 {
                        self.action_manager.make_action(
                            AIACTION_STRAFE,
                            action.uid,
                            now,
                            ActionParams::Strafe(Box::new(AiStrafeParams {
                                pos: self.pos,
                                radius_sq: 0.25,
                                flags: STRAFEF_BACK,
                                time: now,
                                duration: 1000,
                            })),
                        )
                    } else {
                        self.action_manager.make_action(
                            AIACTION_STEPAWAY,
                            action.uid,
                            0,
                            ActionParams::StepAway(Box::new(AiStepAwayParams {
                                pos: Vec3::ZERO,
                                state: 0,
                                actor: target,
                            })),
                        )
                    };
                    self.action_manager.add_modifier(m);
                }

                let max_sq = self.weapon_get_max_range()
                    * self.weapon_get_max_range()
                    * sanitize_f32(self.hit_ratio);
                let mut in_range = false;
                let mut can_fire = false;
                if max_sq * 0.8 > dist2 {
                    in_range = true;
                    can_fire = true;
                } else if max_sq * 1.2 > dist2 {
                    can_fire = true;
                }
                if (self.ai_state_flags & AISTATEF_IN_FIRE_AREA) != 0 {
                    stay_put = true;
                    in_range = true;
                }
                let safe_shoot = self.can_safe_shoot(target, true, false, world);
                if seen && safe_shoot && in_range {
                    if self.human_look_to(target_pos, dt) {
                        *flags &= !ACTIONSF_BREATHE;
                    }
                } else {
                    let can_walk = !stay_put
                        && p.path
                            .as_ref()
                            .is_some_and(|pa| !pa.is_blocked() && !pa.is_failed());
                    if can_walk {
                        self.do_crouched(false);
                        dist2 = (dist2 * 0.01).min(4.0) * p.path_range * p.path_range;
                        if p.path_time < now && target_pos.sub(p.pos).square() > dist2 {
                            p.path = None;
                            p.state = NORMALFIGHT_STATE_FINDWAY;
                        } else if let Some(pa) = p.path.as_mut() {
                            pa.tick_towards(&mut self.pos, &mut self.dir, dt, true);
                            if pa.state == AIPATH_END {
                                p.path = None;
                            } else {
                                *flags &= !ACTIONSF_BREATHE;
                                if self.handle_path_special(pa, world)
                                    && p.turn_time.saturating_add(250) < now
                                {
                                    self.pose_null_rotate();
                                    p.turn_time = now;
                                }
                            }
                        }
                    } else if self.human_look_to(target_pos, dt) {
                        *flags &= !ACTIONSF_BREATHE;
                    }
                    if !can_fire {
                        self.do_aimed(false);
                        if p.turn_time.saturating_add(250) < now {
                            self.pose_null_rotate();
                            p.turn_time = now;
                        }
                        if p.path.is_none() {
                            p.state = NORMALFIGHT_STATE_FINDWAY;
                        }
                        return ACTIONRES_BUSY;
                    }
                }

                if self.can_aimed() {
                    self.do_aimed(true);
                }
                let mut aim = target_pos.add(Vec3::new(0.0, 1.0, 0.0));
                if let Some(tcar) = world.actor_car(target) {
                    if let Some(np) = world.actor_neck_pos(target) {
                        aim = np;
                    }
                    if (self.script_flags & ESCRIPTF_BLASTFIRE) != 0
                        && world.actor_type(tcar) == Some(ACTOR_CAR)
                    {
                        aim = world.car_tank_pos(tcar);
                    }
                }
                if p.turn_time.saturating_add(250) < now {
                    p.turn_time = now;
                }
                if safe_shoot {
                    let aligned = match (self.right_hand_pos, self.right_hand_dir) {
                        (Some(hp), Some(hd)) => aim.sub(hp).normalize().dot(hd) > 0.707,
                        _ => true,
                    };
                    if aligned {
                        self.do_shoot_timed(true, Some(aim), Some(target), world);
                        self.do_shoot_timed(false, None, None, world);
                    }
                }
                if p.path.is_none() {
                    p.state = NORMALFIGHT_STATE_FINDWAY;
                }
                ACTIONRES_BUSY
            }
            NORMALFIGHT_STATE_WAIT_WEAPON => {
                let stay_put = (self.ai_state_flags & AISTATEF_IN_FIRE_AREA) != 0;
                if self.weapon_get_ready() > 0.75 {
                    p.state = NORMALFIGHT_STATE_FINDWAY_CLOSE;
                    return ACTIONRES_BUSY;
                }
                if !seen {
                    let Some(log) = self.logs.get_log(target) else {
                        self.add_hostile_coverage_modifier(target, action.uid, now);
                        p.state = NORMALFIGHT_STATE_WATCH;
                        p.path = None;
                        p.path_time = now;
                        return ACTIONRES_BUSY;
                    };
                    if log.seen_time.saturating_add(2000) < now {
                        self.do_aimed(false);
                        if p.turn_time.saturating_add(150) < now {
                            self.pose_null_rotate();
                            p.turn_time = now;
                        }
                        p.path = None;
                        if sniffed {
                            p.sense_time = now;
                            p.state = NORMALFIGHT_STATE_LOST;
                            return ACTIONRES_BUSY;
                        }
                        if heard {
                            p.sense_time = now;
                            p.state = NORMALFIGHT_STATE_HEARD;
                            return ACTIONRES_BUSY;
                        }
                        self.add_hostile_coverage_modifier(target, action.uid, now);
                        p.state = NORMALFIGHT_STATE_WATCH;
                        p.path_time = now;
                        return ACTIONRES_BUSY;
                    }
                }
                if let Some(tcar) = world.actor_car(target) {
                    if self.car.is_none()
                        && world.actor_type(tcar) == Some(ACTOR_CAR)
                        && world.car_speed(tcar) < 0.5
                        && world.car_is_usable(tcar, CARUSABLE_WHEELS)
                        && (self.script_flags & ESCRIPTF_NEVYHAZUJ) == 0
                    {
                        let kd = self.action_manager.make_action(
                            AIACTION_KICKDRIVER,
                            0,
                            0,
                            ActionParams::KickDriver(Box::new(AiKickDriverParams {
                                pos: Vec3::ZERO,
                                max_dist_sq: 10_000.0,
                                door_dist_sq: 0.09,
                                way_mode: ENTITY_AI_WEBF,
                                state: KICKDRIVER_STATE_GOTO,
                                car: tcar,
                                human: target,
                                path: None,
                            })),
                        );
                        self.action_manager.derive_job(kd);
                        return ACTIONRES_BUSY;
                    }
                }
                let mut flat = target_pos.sub(self.pos);
                flat.y = 0.0;
                let len = flat.magnitude() + 0.001;
                let dir_to = flat.scale(safe_div(1.0, len));
                self.do_aimed(len < 1.5);
                let dot = dir_to.dot(self.dir);
                if (seen && len < 2.0) || stay_put {
                    if p.turn_time.saturating_add(150) < now {
                        self.pose_null_rotate();
                        p.turn_time = now;
                    }
                    if dot < COS_BEHIND {
                        self.turn_turn();
                        *flags &= !ACTIONSF_BREATHE;
                    }
                    if self.human_look_to(target_pos, dt) {
                        *flags &= !ACTIONSF_BREATHE;
                    }
                    if !stay_put {
                        if len > 1.5 {
                            self.go_front(true);
                            *flags &= !ACTIONSF_BREATHE;
                        } else if len > 1.0 {
                            self.go_front(false);
                            *flags &= !ACTIONSF_BREATHE;
                        } else {
                            self.do_breath();
                        }
                    } else {
                        self.do_crouched(true);
                    }
                    if dot > COS_FACING && len < 1.2 {
                        let strike = target_pos.add(Vec3::new(0.0, 1.5, 0.0));
                        self.do_breath();
                        self.do_crouched(world.actor_crouching(target));
                        self.do_shoot_timed(true, Some(strike), Some(target), world);
                        self.do_shoot_timed(false, None, None, world);
                    }
                    return ACTIONRES_BUSY;
                }
                if p.path
                    .as_ref()
                    .is_some_and(|pa| !pa.is_blocked() && !pa.is_failed())
                {
                    self.do_crouched(false);
                    if target_pos.sub(p.pos).square() > p.path_range * p.path_range {
                        p.path = None;
                    } else if let Some(pa) = p.path.as_mut() {
                        pa.tick_towards(&mut self.pos, &mut self.dir, dt, true);
                        if pa.state == AIPATH_END {
                            p.path = None;
                        } else {
                            *flags &= !ACTIONSF_BREATHE;
                            if self.handle_path_special(pa, world)
                                && p.turn_time.saturating_add(250) < now
                            {
                                self.pose_null_rotate();
                                p.turn_time = now;
                                return ACTIONRES_BUSY;
                            }
                        }
                        if p.turn_time.saturating_add(150) < now {
                            p.turn_time = now;
                        }
                        return ACTIONRES_BUSY;
                    }
                }
                p.state = NORMALFIGHT_STATE_FINDWAY;
                ACTIONRES_BUSY
            }
            NORMALFIGHT_STATE_LOST => {
                self.do_crouched(false);
                if seen {
                    *flags &= !ACTIONSF_BREATHE;
                    p.path = None;
                    p.state = NORMALFIGHT_STATE_FIGHT;
                    return ACTIONRES_BUSY;
                }
                if !visible_ok
                    && ((p.last_pos.sub(self.pos).square() < 25.0
                        && p.sense_time.saturating_add(8000) < now)
                        || p.sense_time.saturating_add(30_000) < now)
                {
                    self.add_hostile_coverage_modifier(target, action.uid, now);
                    p.state = NORMALFIGHT_STATE_WATCH;
                    p.path_time = now;
                    return ACTIONRES_BUSY;
                }
                self.talkman
                    .say(8, 12000, 5000, 4000, 0, 50, 0, now, &mut self.rng);
                if p.path
                    .as_ref()
                    .is_some_and(|pa| !pa.is_blocked() && !pa.is_failed())
                {
                    if let Some(pa) = p.path.as_mut() {
                        pa.tick_towards(&mut self.pos, &mut self.dir, dt, true);
                        if pa.state != AIPATH_END {
                            *flags &= !ACTIONSF_BREATHE;
                            return ACTIONRES_BUSY;
                        }
                    }
                    self.sensors.cancel_smell_con(target);
                    p.state = NORMALFIGHT_STATE_TURN;
                    p.sense_time = now;
                    return ACTIONRES_BUSY;
                }
                if visible_ok {
                    if let Some(blob) = self.trace_human(target, world) {
                        if p.last_pos_time < blob.time {
                            self.event(target, ENTITY_EVENT_SNIFF, EventData::Blob(blob), world);
                            p.path = None;
                            p.state = NORMALFIGHT_STATE_FINDWAY_LOST;
                            p.sense_time = now;
                            return ACTIONRES_BUSY;
                        }
                    }
                }
                if p.path.is_none() && p.sense_time.saturating_add(5000) < now {
                    self.add_hostile_coverage_modifier(target, action.uid, now);
                    p.state = NORMALFIGHT_STATE_WATCH;
                    p.path_time = now;
                    return ACTIONRES_BUSY;
                }
                p.state = NORMALFIGHT_STATE_FINDWAY_LOST;
                ACTIONRES_BUSY
            }
            NORMALFIGHT_STATE_FINDWAY_LOST | NORMALFIGHT_STATE_FINDWAY_HEARD => {
                let mut rerouted = false;
                if let Some(pa) = p.path.as_ref() {
                    if pa.is_blocked() {
                        rerouted = true;
                        if pa.has_blocked_con() {
                            self.add_blocked_con(pa.blocked);
                        }
                    }
                }
                p.path = world.find_way_shortest(self.pos, p.last_pos, p.way_mode, rerouted);
                if let Some(pa) = p.path.as_mut() {
                    pa.get_next_normal_waypoint(self.pos);
                    p.path_mode = 2;
                    p.state = if p.state == NORMALFIGHT_STATE_FINDWAY_LOST {
                        NORMALFIGHT_STATE_LOST
                    } else {
                        NORMALFIGHT_STATE_HEARD
                    };
                    return ACTIONRES_BUSY;
                }
                self.add_hostile_coverage_modifier(target, action.uid, now);
                p.state = NORMALFIGHT_STATE_WATCH;
                p.path_time = now;
                ACTIONRES_BUSY
            }
            NORMALFIGHT_STATE_HEARD => {
                self.do_crouched(false);
                if seen {
                    *flags &= !ACTIONSF_BREATHE;
                    p.path = None;
                    p.state = NORMALFIGHT_STATE_FIGHT;
                    return ACTIONRES_BUSY;
                }
                if let Some((hp, _)) = self.sensors.hear(target, ARENA_SOUND_SHOT, sluch) {
                    p.last_pos = hp;
                    let rel = hp.sub(self.pos);
                    if rel.square() < 64.0 && rel.y > HEARD_MIN_Y && rel.y < 1.4 {
                        let blob = AiBlob {
                            pos: hp,
                            dir: rel.normalize(),
                            time: now,
                            flags: 0,
                            actor: Some(target),
                        };
                        self.event(target, ENTITY_EVENT_SNIFF, EventData::Blob(blob), world);
                        p.state = NORMALFIGHT_STATE_FIGHT;
                        return ACTIONRES_BUSY;
                    }
                    p.sense_time = now;
                    p.last_dir = rel.normalize();
                    p.state = NORMALFIGHT_STATE_TURN;
                    return ACTIONRES_BUSY;
                }
                if let Some((hp, _)) = self.sensors.hear(target, ARENA_SOUND_STEP, sluch) {
                    p.last_pos = hp;
                    p.sense_time = now;
                    p.last_dir = hp.sub(self.pos).normalize();
                    p.state = NORMALFIGHT_STATE_TURN;
                    return ACTIONRES_BUSY;
                }
                p.state = NORMALFIGHT_STATE_FIGHT;
                ACTIONRES_BUSY
            }
            NORMALFIGHT_STATE_TURN => {
                if self.dir.dot(p.last_dir) < 0.05 {
                    self.turn_turn();
                    *flags &= !ACTIONSF_BREATHE;
                    p.state = NORMALFIGHT_STATE_LOOK;
                    return ACTIONRES_BUSY;
                }
                let strafe_f = (self.rng.rnd(256) & (STRAFEF_STANDUP | STRAFEF_CROUCH))
                    | STRAFEF_FRONT
                    | STRAFEF_RUN;
                let st = self.action_manager.make_action(
                    AIACTION_STRAFE,
                    action.uid,
                    now,
                    ActionParams::Strafe(Box::new(AiStrafeParams {
                        pos: self.pos,
                        radius_sq: 1.0,
                        flags: strafe_f,
                        time: now,
                        duration: 500,
                    })),
                );
                let sl = self.action_manager.make_action(
                    AIACTION_SIDELOOK,
                    action.uid,
                    0,
                    ActionParams::SideLook(Box::new(AiSideLookParams {
                        pos: p.last_dir,
                        unknown_c: 1.0,
                        duration: 500,
                        state: 0,
                    })),
                );
                self.action_manager.add_modifier(st);
                self.action_manager.add_modifier(sl);
                p.state = NORMALFIGHT_STATE_LOOK;
                ACTIONRES_BUSY
            }
            NORMALFIGHT_STATE_LOOK => {
                if seen {
                    p.state = NORMALFIGHT_STATE_FIGHT;
                    self.talkman
                        .say(0, 0, 0, 0, 500, 25, SAYF_ONCE, now, &mut self.rng);
                    return ACTIONRES_BUSY;
                }
                if heard {
                    p.state = NORMALFIGHT_STATE_FIGHT;
                    return ACTIONRES_BUSY;
                }
                self.talkman
                    .say(8, 12000, 5000, 4000, 0, 50, 0, now, &mut self.rng);
                if p.sense_time.saturating_add(2000) < now {
                    self.pose_null_rotate();
                    self.add_hostile_coverage_modifier(target, action.uid, now);
                    p.state = NORMALFIGHT_STATE_WATCH;
                    p.path_time = now;
                }
                ACTIONRES_BUSY
            }
            NORMALFIGHT_STATE_GIVE_UP => {
                self.pose_null_rotate();
                self.fight_modes.preffer_mode(FIGHTMODE_NORMAL, -1.0, now);
                self.fight_modes.finish_mode(now);
                self.talkman
                    .say(9, 0, 0, 0, 0, 25, SAYF_ONCE, now, &mut self.rng);
                ACTIONRES_DONE
            }
            NORMALFIGHT_STATE_FINDWAY_CLOSE => {
                let mut rerouted = false;
                if let Some(pa) = p.path.as_ref() {
                    if pa.is_blocked() {
                        rerouted = true;
                        if pa.has_blocked_con() {
                            self.add_blocked_con(pa.blocked);
                        }
                    }
                }
                let len = target_pos.sub(self.pos).magnitude();
                p.path = world.find_way_runaway(self.pos, target_pos, len, p.way_mode, rerouted);
                if let Some(pa) = p.path.as_mut() {
                    pa.get_next_normal_waypoint(self.pos);
                    p.path_mode = 3;
                    p.pos = target_pos;
                    p.path_time = now.saturating_add(1500);
                    p.state = NORMALFIGHT_STATE_FIGHT;
                    return ACTIONRES_BUSY;
                }
                self.human_look_to(target_pos, dt);
                self.fight_modes.preffer_mode(FIGHTMODE_CROUCH, 1.0, now);
                self.add_hostile_coverage_modifier(target, action.uid, now);
                p.state = NORMALFIGHT_STATE_WATCH;
                p.path_time = now;
                ACTIONRES_BUSY
            }
            NORMALFIGHT_STATE_WATCH => {
                if self.get_faction() == ENTITY_FACTION_POLICE as i32 {
                    self.fight_modes.preffer_mode(FIGHTMODE_NORMAL, 3.0, now);
                    if seen || heard || (sniffed && visible_ok) {
                        self.action_manager
                            .signal_to_childs(AIACTIONF_STOP, action.uid);
                        p.state = NORMALFIGHT_STATE_FIGHT;
                        return ACTIONRES_BUSY;
                    }
                    if sniffed || !visible_ok {
                        self.talkman
                            .say(8, 12000, 5000, 2000, 0, 50, 0, now, &mut self.rng);
                        return ACTIONRES_BUSY;
                    }
                } else if seen || heard || sniffed {
                    self.talkman.say(
                        0,
                        0,
                        0,
                        500,
                        0,
                        25,
                        SAYF_FREE | SAYF_ONCE,
                        now,
                        &mut self.rng,
                    );
                    p.state = NORMALFIGHT_STATE_FIGHT;
                    return ACTIONRES_BUSY;
                }
                if self.group_id != 0 {
                    world.group_get_sniff(self.group_id, self.id, target);
                }
                self.talkman
                    .say(8, 12000, 5000, 2000, 0, 50, 0, now, &mut self.rng);
                ACTIONRES_BUSY
            }
            _ => ACTIONRES_NONE,
        }
    }

    fn tick_barricade_fight(
        &mut self,
        action: &mut AiAction,
        dt: u32,
        flags: &mut u32,
        world: &mut dyn AiWorldContext,
    ) -> u32 {
        let ActionParams::BarricadeFight(p) = &mut action.params else {
            return ACTIONRES_NONE;
        };
        let now = world.game_time();
        let tpos = world.actor_world_pos(p.target).unwrap_or(self.pos);
        let r = sanitize_f32(p.radius);
        let inside = tpos.sub(p.pos).square() < r * r;
        if action.time.saturating_add(10_000) < now {
            self.ai_state_flags |= AISTATEF_DISMISSED;
        }
        match p.state {
            BARRICADEFIGHT_STATE_WAIT => {
                if self.human_look_to(tpos, dt) {
                    *flags &= !ACTIONSF_BREATHE;
                }
                if inside {
                    action.time = now;
                    p.state = BARRICADEFIGHT_STATE_FIGHT;
                    if self.rng.rnd(3) > 1 {
                        self.do_crouched(true);
                    }
                }
                ACTIONRES_BUSY
            }
            BARRICADEFIGHT_STATE_FIGHT => {
                if !inside {
                    p.state = BARRICADEFIGHT_STATE_WAIT;
                    return ACTIONRES_BUSY;
                }
                if self.human_look_to(tpos, dt) {
                    *flags &= !ACTIONSF_BREATHE;
                }
                self.weapon_choose(world);
                let zrak = self.character.get_zrak(&self.properties);
                if !self.sensors.is_visible(p.target, zrak) {
                    self.do_aimed(false);
                    return ACTIONRES_BUSY;
                }
                let max_r = self.weapon_get_max_range();
                if max_r * max_r < tpos.sub(self.pos).square() {
                    self.do_aimed(false);
                    return ACTIONRES_BUSY;
                }
                if self.can_aimed() {
                    self.do_aimed(true);
                }
                if !self.can_safe_shoot(p.target, true, true, world) {
                    return ACTIONRES_BUSY;
                }
                let mut aim = tpos.add(Vec3::new(0.0, 1.0, 0.0));
                if world.actor_car(p.target).is_some() {
                    if let Some(np) = world.actor_neck_pos(p.target) {
                        aim = np;
                    }
                }
                if let (Some(hp), Some(hd)) = (self.right_hand_pos, self.right_hand_dir) {
                    if aim.sub(hp).normalize().dot(hd) <= 0.707 {
                        return ACTIONRES_BUSY;
                    }
                }
                self.do_shoot_timed(true, Some(aim), Some(p.target), world);
                self.do_shoot_timed(false, None, None, world);
                ACTIONRES_BUSY
            }
            _ => ACTIONRES_NONE,
        }
    }

    fn tick_follow_in_rail(
        &mut self,
        action: &mut AiAction,
        dt: u32,
        flags: &mut u32,
        world: &mut dyn AiWorldContext,
    ) -> u32 {
        let ActionParams::FollowInRail(p) = &mut action.params else {
            return ACTIONRES_NONE;
        };
        let Some(rail) = self
            .car
            .filter(|&c| world.actor_type(c) == Some(ACTOR_RAILWAY))
        else {
            return ACTIONRES_DONE;
        };
        match p.state {
            FOLLOWINRAIL_STATE_WALK => {
                let mut d = p.pos.sub(self.pos);
                d.y = 0.0;
                if d.square() > 1.0 {
                    p.state = FOLLOWINRAIL_STATE_WALKED;
                    return ACTIONRES_BUSY;
                }
                self.go_front(false);
                *flags &= !ACTIONSF_BREATHE;
                ACTIONRES_BUSY
            }
            FOLLOWINRAIL_STATE_WALKED => {
                p.state = FOLLOWINRAIL_STATE_WATCH;
                ACTIONRES_BUSY
            }
            FOLLOWINRAIL_STATE_WATCH => {
                let hpos = world.actor_world_pos(p.human).unwrap_or(self.pos);
                if self.human_look_to(hpos, dt) {
                    *flags &= !ACTIONSF_BREATHE;
                }
                if self.car != world.actor_car(p.human) {
                    p.state = FOLLOWINRAIL_STATE_LOOK;
                }
                ACTIONRES_BUSY
            }
            FOLLOWINRAIL_STATE_LOOK => {
                if self.human_look_to(p.pos, dt) {
                    *flags &= !ACTIONSF_BREATHE;
                    return ACTIONRES_BUSY;
                }
                p.state = FOLLOWINRAIL_STATE_WAIT_STOP;
                ACTIONRES_BUSY
            }
            FOLLOWINRAIL_STATE_WAIT_STOP => {
                if !world.rail_in_stop(rail) {
                    return ACTIONRES_BUSY;
                }
                world.rail_lock(rail);
                p.state = FOLLOWINRAIL_STATE_GET_OUT;
                ACTIONRES_BUSY
            }
            FOLLOWINRAIL_STATE_GET_OUT => {
                if self.human_look_to(p.pos, dt) {
                    *flags &= !ACTIONSF_BREATHE;
                    return ACTIONRES_BUSY;
                }
                let mut d = p.pos.sub(self.pos);
                d.y = 0.0;
                if d.square() < 0.09 {
                    self.car = None;
                    world.rail_unlock(rail);
                    return ACTIONRES_DONE;
                }
                *flags &= !ACTIONSF_BREATHE;
                self.go_front(false);
                ACTIONRES_BUSY
            }
            _ => ACTIONRES_NONE,
        }
    }

    fn tick_police_action(
        &mut self,
        action: &mut AiAction,
        dt: u32,
        flags: &mut u32,
        world: &mut dyn AiWorldContext,
    ) -> u32 {
        let ActionParams::PoliceAction(p) = &mut action.params else {
            return ACTIONRES_NONE;
        };
        let now = world.game_time();
        let target = p.target;
        let zrak = self.character.get_zrak(&self.properties);
        let sluch = self.character.get_sluch(&self.properties);
        let mut visible = self.sensors.is_visible(target, zrak);
        let mut heard = false;
        let mut sniffed = false;
        let mut same_car = true;
        if !visible {
            heard = self.sensors.is_hearable(target, 0, true, sluch, now);
            if let Some((lp, ld, lt, _)) =
                self.sensors
                    .sniff(target, zrak, self.script_flags, now, world)
            {
                p.last_pos = lp;
                p.last_dir = ld;
                p.last_pos_time = lt;
                sniffed = true;
            }
        }
        if let Some(pa) = world.police_action_by_id(self.police_action_id) {
            let tc = world.actor_car(target);
            if (tc.is_some() || !pa.on_foot) && tc != pa.suspect_car {
                same_car = false;
                visible = false;
                heard = false;
                sniffed = false;
                p.last_pos_time = pa.last_pos_time;
                if pa.last_pos_time > 0 {
                    sniffed = true;
                    p.last_pos = pa.last_pos;
                    p.last_dir = pa.last_dir;
                }
            }
        }
        let target_pos = world.actor_world_pos(target).unwrap_or(self.pos);

        match p.state {
            POLICEACTION_STATE_FINDWAY => {
                let mut rerouted = false;
                if let Some(pa) = p.path.as_ref() {
                    if pa.is_blocked() {
                        rerouted = true;
                        if pa.has_blocked_con() {
                            self.add_blocked_con(pa.blocked);
                        }
                    }
                }
                p.path = world.find_way_shortest(self.pos, target_pos, p.way_mode, rerouted);
                if let Some(pa) = p.path.as_mut() {
                    pa.get_next_normal_waypoint(self.pos);
                    p.target_pos = target_pos;
                    p.path_time = now.saturating_add(1000);
                    p.state = POLICEACTION_STATE_CHASE;
                    return ACTIONRES_BUSY;
                }
                p.state_time = now.saturating_add(3000);
                p.state = POLICEACTION_STATE_SEARCH;
                ACTIONRES_BUSY
            }
            POLICEACTION_STATE_CHASE => {
                let diff = target_pos.sub(self.pos);
                let dist2 = diff.square();
                if dist2 < 16.0 && world.police_is_busting(target) {
                    if self.human_look_to(target_pos, dt) {
                        *flags &= !ACTIONSF_BREATHE;
                    }
                    return ACTIONRES_BUSY;
                }
                let vel = if let Some(tc) = world.actor_car(target) {
                    world.actor_velocity(tc)
                } else {
                    world.actor_velocity(target)
                };
                if vel.magnitude() + 0.0001 > 0.5 && vel.dot(diff.normalize()) > 0.1 {
                    p.chase_timer = p.chase_timer.saturating_add(dt);
                    if p.mode == POLICEACTION_MODE_FINE && p.chase_timer > 15_000 {
                        world.police_escalate_arrest(target);
                    }
                    if p.call_time < now {
                        if self.rng.rnd(2) == 1 {
                            self.talkman.say(
                                15,
                                0,
                                0,
                                0,
                                0,
                                100,
                                SAYF_FREE | SAYF_ONCE,
                                now,
                                &mut self.rng,
                            );
                        }
                        world.police_whistle_alert(target, self.pos, 30.0);
                        p.call_time = now.saturating_add(self.rng.rnd(3000)).saturating_add(4000);
                    }
                }
                if let Some(tcar) = world.actor_car(target) {
                    if world.actor_type(tcar) == Some(ACTOR_CAR) {
                        if p.mode == POLICEACTION_MODE_FINE
                            && world.car_speed(tcar) < 1.0
                            && dist2 < FINE_DIST_SQ
                        {
                            if p.warn_time.saturating_add(5000) < now {
                                p.warn_count = p.warn_count.saturating_add(1);
                                self.talkman.say(
                                    14,
                                    0,
                                    0,
                                    0,
                                    0,
                                    100,
                                    SAYF_FREE | SAYF_ONCE,
                                    now,
                                    &mut self.rng,
                                );
                                p.warn_time = now;
                                world.police_warn_driver(target, self.id);
                                if p.warn_count > 3 && p.warn_time.saturating_add(7000) > now {
                                    world.police_escalate_arrest(target);
                                    return ACTIONRES_BUSY;
                                }
                            }
                            if self.human_look_to(target_pos, dt) {
                                *flags &= !ACTIONSF_BREATHE;
                            }
                            return ACTIONRES_BUSY;
                        }
                        if p.mode == POLICEACTION_MODE_ARREST {
                            if self.car.is_none()
                                && world.car_speed(tcar) < 0.5
                                && !world.police_is_busting(target)
                                && world.car_is_usable(tcar, CARUSABLE_WHEELS)
                            {
                                let kd = self.action_manager.make_action(
                                    AIACTION_KICKDRIVER,
                                    0,
                                    0,
                                    ActionParams::KickDriver(Box::new(AiKickDriverParams {
                                        pos: Vec3::ZERO,
                                        max_dist_sq: 10_000.0,
                                        door_dist_sq: 0.09,
                                        way_mode: ENTITY_AI_WEBF,
                                        state: KICKDRIVER_STATE_GOTO,
                                        car: tcar,
                                        human: target,
                                        path: None,
                                    })),
                                );
                                self.action_manager.derive_job(kd);
                                return ACTIONRES_BUSY;
                            }
                            if dist2 < 16.0 && !world.car_is_usable(tcar, CARUSABLE_WHEELS) {
                                if self.human_look_to(target_pos, dt) {
                                    *flags &= !ACTIONSF_BREATHE;
                                }
                                return ACTIONRES_BUSY;
                            }
                        }
                    }
                }
                let Some(log) = self.logs.get_log(target).copied() else {
                    p.state = POLICEACTION_STATE_SEARCH;
                    p.path = None;
                    self.pose_null_rotate();
                    return ACTIONRES_BUSY;
                };
                if !same_car {
                    p.path = None;
                    p.state = POLICEACTION_STATE_GOTO_LAST;
                    p.state_time = now;
                    self.pose_null_rotate();
                    return ACTIONRES_BUSY;
                }
                if !visible && log.seen_time.saturating_add(2000) < now {
                    self.do_aimed(false);
                    self.pose_null_rotate();
                    p.path = None;
                    p.state_time = now;
                    p.state = if sniffed {
                        POLICEACTION_STATE_GOTO_LAST
                    } else if heard {
                        POLICEACTION_STATE_HEARD
                    } else {
                        POLICEACTION_STATE_SEARCH
                    };
                    return ACTIONRES_BUSY;
                }
                if dist2 < 1.0
                    && world.actor_ready(target)
                    && self.car.is_none()
                    && world.actor_car(target).is_none()
                {
                    p.state_time = now.saturating_add(800);
                    p.state = POLICEACTION_STATE_ARREST_PLACE;
                    if p.mode == POLICEACTION_MODE_ARREST {
                        let speech = if world.actor_has_weapon_in_hand(target) {
                            17
                        } else {
                            16
                        };
                        self.talkman.say(
                            speech,
                            0,
                            0,
                            1000,
                            0,
                            100,
                            SAYF_FREE | SAYF_RANDOM_DELAY | SAYF_ONCE,
                            now,
                            &mut self.rng,
                        );
                    }
                    world.police_arrest_begin(self.id, target);
                    if world.actor_type(target) == Some(ACTOR_PLAYER) {
                        world.set_salina_v_kine(true);
                    }
                    return ACTIONRES_BUSY;
                }
                if (dist2 < 9.0 && !world.actor_ready(target))
                    || (world.actor_car(target).is_some() && dist2 < 9.0)
                {
                    if self.human_look_to(target_pos, dt) {
                        *flags &= !ACTIONSF_BREATHE;
                    }
                    return ACTIONRES_BUSY;
                }
                if log.shot_time > 0 && now.saturating_sub(log.shot_time) < 2000 {
                    world.police_escalate_kill(target);
                    return ACTIONRES_BUSY;
                }
                let tol = if dist2 > 100.0 { 9.0 } else { 1.0 };
                if p.path
                    .as_ref()
                    .is_none_or(|pa| pa.is_blocked() || pa.is_failed())
                {
                    p.state = POLICEACTION_STATE_FINDWAY;
                    return ACTIONRES_BUSY;
                }
                self.do_crouched(false);
                if p.path_time < now && target_pos.sub(p.target_pos).square() > tol {
                    p.path = None;
                    p.state = POLICEACTION_STATE_FINDWAY;
                    return ACTIONRES_BUSY;
                }
                if let Some(pa) = p.path.as_mut() {
                    pa.tick_towards(&mut self.pos, &mut self.dir, dt, dist2 > 4.0);
                    if pa.state != AIPATH_END {
                        *flags &= !ACTIONSF_BREATHE;
                    }
                    let _ = self.handle_path_special(pa, world);
                }
                ACTIONRES_BUSY
            }
            POLICEACTION_STATE_GOTO_LAST => {
                self.do_crouched(false);
                if visible {
                    *flags &= !ACTIONSF_BREATHE;
                    p.path = None;
                    p.call_time = p.call_time.saturating_add(2000);
                    p.state = POLICEACTION_STATE_CHASE;
                    return ACTIONRES_BUSY;
                }
                if !same_car
                    && ((p.last_pos.sub(self.pos).square() < 25.0
                        && p.state_time.saturating_add(8000) < now)
                        || p.state_time.saturating_add(30_000) < now)
                {
                    p.state = POLICEACTION_STATE_SEARCH;
                    p.path_time = now;
                    return ACTIONRES_BUSY;
                }
                if p.path
                    .as_ref()
                    .is_some_and(|pa| !pa.is_blocked() && !pa.is_failed())
                {
                    if let Some(pa) = p.path.as_mut() {
                        pa.tick_towards(&mut self.pos, &mut self.dir, dt, true);
                        if pa.state != AIPATH_END {
                            *flags &= !ACTIONSF_BREATHE;
                            return ACTIONRES_BUSY;
                        }
                    }
                    p.state = POLICEACTION_STATE_TURN;
                    p.state_time = now;
                    self.sensors.cancel_smell_con(target);
                    return ACTIONRES_BUSY;
                }
                if same_car {
                    if let Some(blob) = self.trace_human(target, world) {
                        if p.last_pos_time < blob.time {
                            self.event(target, ENTITY_EVENT_SNIFF, EventData::Blob(blob), world);
                            p.path = None;
                            p.state = POLICEACTION_STATE_FINDWAY_LAST;
                            return ACTIONRES_BUSY;
                        }
                    }
                }
                if p.path.is_none() && p.state_time.saturating_add(5000) < now {
                    p.state = POLICEACTION_STATE_SEARCH;
                    p.chase_timer = p.chase_timer.saturating_add(5000);
                    return ACTIONRES_BUSY;
                }
                p.state = if sniffed {
                    POLICEACTION_STATE_FINDWAY_LAST
                } else {
                    POLICEACTION_STATE_SEARCH
                };
                ACTIONRES_BUSY
            }
            POLICEACTION_STATE_FINDWAY_LAST | POLICEACTION_STATE_FINDWAY_HEARD => {
                let mut rerouted = false;
                if let Some(pa) = p.path.as_ref() {
                    if pa.is_blocked() {
                        rerouted = true;
                        if pa.has_blocked_con() {
                            self.add_blocked_con(pa.blocked);
                        }
                    }
                }
                p.path = world.find_way_shortest(self.pos, p.last_pos, p.way_mode, rerouted);
                if let Some(pa) = p.path.as_mut() {
                    pa.get_next_normal_waypoint(self.pos);
                    if p.state == POLICEACTION_STATE_FINDWAY_LAST {
                        p.state = POLICEACTION_STATE_GOTO_LAST;
                    } else {
                        p.state_time = now;
                        p.state = POLICEACTION_STATE_HEARD;
                    }
                    return ACTIONRES_BUSY;
                }
                if p.state == POLICEACTION_STATE_FINDWAY_LAST {
                    self.sensors.cancel_smell_con(target);
                }
                p.state = POLICEACTION_STATE_SEARCH;
                ACTIONRES_BUSY
            }
            POLICEACTION_STATE_HEARD => {
                self.do_crouched(false);
                if visible {
                    *flags &= !ACTIONSF_BREATHE;
                    p.path = None;
                    p.call_time = p.call_time.saturating_add(2000);
                    p.state = POLICEACTION_STATE_CHASE;
                    return ACTIONRES_BUSY;
                }
                if self.sensors.hear(target, ARENA_SOUND_SHOT, sluch).is_some() {
                    world.police_escalate_kill(target);
                    return ACTIONRES_DONE;
                }
                if let Some((hp, _)) = self.sensors.hear(target, ARENA_SOUND_STEP, sluch) {
                    p.last_pos = hp;
                    p.state_time = now;
                    p.last_dir = hp.sub(self.pos).normalize();
                    p.state = POLICEACTION_STATE_TURN;
                    return ACTIONRES_BUSY;
                }
                p.call_time = p.call_time.saturating_add(2000);
                p.state = POLICEACTION_STATE_CHASE;
                ACTIONRES_BUSY
            }
            POLICEACTION_STATE_TURN => {
                if self.dir.dot(p.last_dir) < 0.05 {
                    self.turn_turn();
                    *flags &= !ACTIONSF_BREATHE;
                    p.state = POLICEACTION_STATE_LOOK;
                    p.state_time = now;
                    return ACTIONRES_BUSY;
                }
                let sf = (self.rng.rnd(256) & (STRAFEF_STANDUP | STRAFEF_CROUCH))
                    | STRAFEF_FRONT
                    | STRAFEF_RUN;
                let st = self.action_manager.make_action(
                    AIACTION_STRAFE,
                    action.uid,
                    now,
                    ActionParams::Strafe(Box::new(AiStrafeParams {
                        pos: self.pos,
                        radius_sq: 1.0,
                        flags: sf,
                        time: now,
                        duration: 1000,
                    })),
                );
                let sl = self.action_manager.make_action(
                    AIACTION_SIDELOOK,
                    action.uid,
                    0,
                    ActionParams::SideLook(Box::new(AiSideLookParams {
                        pos: p.last_dir,
                        unknown_c: 1.0,
                        duration: 500,
                        state: 0,
                    })),
                );
                self.action_manager.add_modifier(st);
                self.action_manager.add_modifier(sl);
                p.state = POLICEACTION_STATE_LOOK;
                ACTIONRES_BUSY
            }
            POLICEACTION_STATE_LOOK => {
                if visible || heard {
                    p.call_time = p.call_time.saturating_add(2000);
                    p.state = POLICEACTION_STATE_CHASE;
                    return ACTIONRES_BUSY;
                }
                if p.state_time.saturating_add(3000) < now {
                    p.state = POLICEACTION_STATE_SEARCH;
                    p.chase_timer = p.chase_timer.saturating_add(5000);
                }
                ACTIONRES_BUSY
            }
            POLICEACTION_STATE_WAIT => {
                p.chase_timer = p.chase_timer.saturating_add(dt);
                if p.state_time < now {
                    p.call_time = p.call_time.saturating_add(2000);
                    p.state = POLICEACTION_STATE_CHASE;
                }
                ACTIONRES_BUSY
            }
            POLICEACTION_STATE_SEARCH => {
                if visible || heard || (sniffed && same_car) {
                    p.call_time = p.call_time.saturating_add(2000);
                    p.state = POLICEACTION_STATE_CHASE;
                    self.action_manager
                        .signal_to_childs(AIACTIONF_STOP, action.uid);
                    return ACTIONRES_BUSY;
                }
                p.chase_timer = p.chase_timer.saturating_add(dt);
                p.look_timer = p.look_timer.saturating_add(dt);
                if p.look_delay < p.look_timer {
                    let dir = self.dir;
                    let m = match self.rng.rnd(5) {
                        0 | 1 => self.action_manager.make_action(
                            AIACTION_SIDELOOK,
                            action.uid,
                            0,
                            ActionParams::SideLook(Box::new(AiSideLookParams {
                                pos: dir.cross_up(),
                                unknown_c: 1.0,
                                duration: 1000,
                                state: 0,
                            })),
                        ),
                        2 | 3 => self.action_manager.make_action(
                            AIACTION_SIDELOOK,
                            action.uid,
                            0,
                            ActionParams::SideLook(Box::new(AiSideLookParams {
                                pos: dir.up_cross(),
                                unknown_c: 1.0,
                                duration: 1000,
                                state: 0,
                            })),
                        ),
                        _ => self.action_manager.make_action(
                            AIACTION_BACKLOOK,
                            action.uid,
                            0,
                            ActionParams::BackLook(Box::new(AiBackLookParams {
                                pos: dir,
                                dir: dir.neg(),
                                state: 0,
                                duration: 2000,
                            })),
                        ),
                    };
                    self.action_manager.new_modifier(m);
                    p.look_timer = 0;
                    p.look_delay = self.rng.rnd(10_000);
                }
                ACTIONRES_BUSY
            }
            POLICEACTION_STATE_ARREST_PLACE => {
                world.target_drop_weapon(target);
                if p.state_time > now {
                    return ACTIONRES_BUSY;
                }
                let _ = self.weapon_choose_by_id(GAMEITEM_SW_MP, world);
                if world.actor_vehicle_action(target) != 0 {
                    return ACTIONRES_IDLE;
                }
                self.action_manager
                    .signal_to_childs(AIACTIONF_ABORT, action.uid);
                let mut other = target_pos;
                let mut cur = self.pos;
                if other.y > cur.y {
                    cur.y = other.y;
                } else {
                    other.y = cur.y;
                }
                let mut d = cur.sub(other);
                d.y = 0.0;
                d = d.normalize();
                if d.square() <= 1e-6 {
                    d = Vec3::FORWARD;
                }
                let (dist_scale, rot_angle) = if p.mode == POLICEACTION_MODE_FINE {
                    self.do_holster();
                    (1.569_289_2, 0.09948)
                } else {
                    (1.16636, 0.3213)
                };
                let mut offset = d.scale(dist_scale);
                let mut placed = other.add(offset);
                for _ in 0..32 {
                    placed = other.add(offset);
                    if !world.test_line_h_dynamic(
                        other.add(Vec3::new(0.0, 0.75, 0.0)),
                        placed.sub(other),
                    ) {
                        break;
                    }
                    offset = offset.rotate_y(0.196);
                }
                let mut face = placed.sub(other);
                face.y = 0.0;
                face = face.normalize().rotate_y(rot_angle);
                world.target_set_pose(target, other, face);
                self.pos = placed;
                self.dir = face.neg();
                p.state = POLICEACTION_STATE_ARREST;
                p.state_time = 0;
                ACTIONRES_BUSY
            }
            POLICEACTION_STATE_ARREST => {
                if p.state_time > now {
                    self.do_breath();
                    return ACTIONRES_BUSY;
                }
                *flags &= !ACTIONSF_BREATHE;
                let (l1, l2) = if p.mode == POLICEACTION_MODE_FINE {
                    (
                        self.do_play_anim("PolicajtPokutujici.I3D"),
                        world.target_play_anim(target, "PolicajtPokutovany.I3D"),
                    )
                } else {
                    (
                        self.do_play_anim("PolicajtZatykajici.I3D"),
                        world.target_play_anim(target, "PolicajtZatykany.I3D"),
                    )
                };
                p.state_time = now.saturating_add(l1.max(l2));
                p.state = POLICEACTION_STATE_END;
                ACTIONRES_BUSY
            }
            POLICEACTION_STATE_END => {
                if now <= p.state_time {
                    *flags &= !ACTIONSF_BREATHE;
                    return ACTIONRES_BUSY;
                }
                world.police_arrest_end(self.id, target, p.mode == POLICEACTION_MODE_FINE);
                if world.actor_type(target) == Some(ACTOR_PLAYER) {
                    world.set_salina_v_kine(false);
                    world.score_add(-1000);
                }
                self.event(self.id, ENTITY_EVENT_POLICE_NOCAR, EventData::None, world);
                ACTIONRES_DONE
            }
            _ => ACTIONRES_NONE,
        }
    }

    fn tick_search(
        &mut self,
        action: &mut AiAction,
        dt: u32,
        flags: &mut u32,
        world: &mut dyn AiWorldContext,
    ) -> u32 {
        let ActionParams::Search(p) = &mut action.params else {
            return ACTIONRES_NONE;
        };
        if (action.flags & AIACTIONF_STOP) != 0 {
            self.pose_null_rotate();
            return ACTIONRES_DONE;
        }
        let now = world.game_time();
        self.do_aimed(false);
        match p.state {
            SEARCH_STATE_FINDWAY => {
                let mut rerouted = false;
                if let Some(pa) = p.path.as_ref() {
                    if pa.is_blocked() {
                        rerouted = true;
                        if pa.has_blocked_con() {
                            self.add_blocked_con(pa.blocked);
                        }
                    }
                }
                p.path = world.find_way_search(
                    self.pos,
                    p.pos,
                    p.max_center_dist_sq,
                    p.way_mode,
                    rerouted,
                );
                if let Some(pa) = p.path.as_mut() {
                    pa.get_next_normal_waypoint(self.pos);
                    p.state = SEARCH_STATE_WALK;
                    return ACTIONRES_BUSY;
                }
                p.look_until = now.saturating_add(self.rng.rnd(2000)).saturating_add(2000);
                p.look_timer = 0;
                p.back_look_timer = 0;
                p.state = SEARCH_STATE_LOOK;
                ACTIONRES_BUSY
            }
            SEARCH_STATE_WALK => {
                if p.path
                    .as_ref()
                    .is_some_and(|pa| !pa.is_blocked() && !pa.is_failed())
                {
                    self.do_crouched(false);
                    if let Some(pa) = p.path.as_mut() {
                        pa.tick_towards(&mut self.pos, &mut self.dir, dt, true);
                        if pa.state != AIPATH_END {
                            *flags &= !ACTIONSF_BREATHE;
                            let _ = self.handle_path_special(pa, world);
                            return ACTIONRES_BUSY;
                        }
                    }
                    p.look_until = now.saturating_add(self.rng.rnd(2000)).saturating_add(2000);
                    p.look_timer = 0;
                    p.back_look_timer = 0;
                    p.state = SEARCH_STATE_LOOK;
                    p.path = None;
                    return ACTIONRES_BUSY;
                }
                p.state = SEARCH_STATE_FINDWAY;
                ACTIONRES_BUSY
            }
            SEARCH_STATE_WALK2 => {
                if p.path
                    .as_ref()
                    .is_some_and(|pa| !pa.is_blocked() && !pa.is_failed())
                {
                    self.do_crouched(false);
                    if let Some(pa) = p.path.as_mut() {
                        pa.tick_towards(&mut self.pos, &mut self.dir, dt, true);
                        if pa.state != AIPATH_END {
                            *flags &= !ACTIONSF_BREATHE;
                        }
                        if self.handle_path_special(pa, world) {
                            return ACTIONRES_BUSY;
                        }
                    }
                }
                p.state = SEARCH_STATE_FINDWAY2;
                ACTIONRES_BUSY
            }
            SEARCH_STATE_FINDWAY2 => {
                let mut rerouted = false;
                if let Some(pa) = p.path.as_ref() {
                    if pa.is_blocked() {
                        rerouted = true;
                        if pa.has_blocked_con() {
                            self.add_blocked_con(pa.blocked);
                        }
                    }
                }
                p.path = world.find_way_shortest(self.pos, p.pos2, p.way_mode, rerouted);
                if let Some(pa) = p.path.as_mut() {
                    pa.get_next_normal_waypoint(self.pos);
                    p.state = SEARCH_STATE_WALK2;
                    return ACTIONRES_BUSY;
                }
                p.look_until = now.saturating_add(self.rng.rnd(2000)).saturating_add(2000);
                p.look_timer = 0;
                p.back_look_timer = 0;
                p.state = SEARCH_STATE_LOOK;
                ACTIONRES_BUSY
            }
            SEARCH_STATE_LOOK => {
                if p.look_until < now {
                    p.state = SEARCH_STATE_WALK;
                    return ACTIONRES_BUSY;
                }
                p.look_timer = p.look_timer.saturating_add(dt);
                p.back_look_timer = p.back_look_timer.saturating_add(dt);
                if self.rng.rnd(10_000) < p.look_timer {
                    let look_dir = if self.rng.rnd(2) == 0 {
                        self.dir.cross_up()
                    } else {
                        self.dir.up_cross()
                    };
                    let sl = self.action_manager.make_action(
                        AIACTION_SIDELOOK,
                        action.uid,
                        0,
                        ActionParams::SideLook(Box::new(AiSideLookParams {
                            pos: look_dir,
                            unknown_c: 1.0,
                            duration: 1000,
                            state: 0,
                        })),
                    );
                    self.action_manager.new_modifier(sl);
                    p.look_timer = 0;
                    return ACTIONRES_BUSY;
                }
                if self.rng.rnd(16_000) == p.back_look_timer {
                    let dir = self.dir;
                    let bl = self.action_manager.make_action(
                        AIACTION_BACKLOOK,
                        action.uid,
                        0,
                        ActionParams::BackLook(Box::new(AiBackLookParams {
                            pos: dir,
                            dir: dir.neg(),
                            state: 0,
                            duration: 2000,
                        })),
                    );
                    self.action_manager.new_modifier(bl);
                    p.back_look_timer = 0;
                }
                ACTIONRES_BUSY
            }
            _ => ACTIONRES_NONE,
        }
    }

    fn tick_kick_driver(
        &mut self,
        action: &mut AiAction,
        dt: u32,
        flags: &mut u32,
        world: &mut dyn AiWorldContext,
    ) -> u32 {
        let ActionParams::KickDriver(p) = &mut action.params else {
            return ACTIONRES_NONE;
        };
        let now = world.game_time();
        if p.state == KICKDRIVER_STATE_KICKED {
            action.time = now;
            p.state = KICKDRIVER_STATE_WAIT;
            return ACTIONRES_BUSY;
        }
        if p.state == KICKDRIVER_STATE_WAIT {
            let hpos = world.actor_world_pos(p.human).unwrap_or(self.pos);
            if world.actor_vehicle_action(p.human) != 0 && self.human_look_to(hpos, dt) {
                *flags &= !ACTIONSF_BREATHE;
            }
            return if now.saturating_sub(action.time) > 5000 {
                ACTIONRES_DONE
            } else {
                ACTIONRES_BUSY
            };
        }
        let Some(log) = self.logs.get_log(p.human) else {
            return ACTIONRES_DONE;
        };
        if now.saturating_sub(log.seen_time) > 20_000 {
            return ACTIONRES_DONE;
        }
        if self.car.is_some() {
            self.car = None;
            return ACTIONRES_BUSY;
        }
        let Some(hcar) = world.actor_car(p.human) else {
            return ACTIONRES_DONE;
        };
        if world.actor_type(hcar) != Some(ACTOR_CAR) || p.car != hcar {
            return ACTIONRES_DONE;
        }
        let mut seat = None;
        for s in 0..world.car_num_seats(hcar) {
            if world.car_seat_owner(hcar, s) == Some(p.human) {
                seat = Some(s);
            }
        }
        let Some(seat) = seat else {
            return ACTIONRES_DONE;
        };
        let Some((target_pos, seat_dir)) = world.car_placement(hcar, seat) else {
            return ACTIONRES_DONE;
        };
        let hpos = world.actor_world_pos(p.human).unwrap_or(self.pos);
        if self.pos.sub(hpos).square() > p.max_dist_sq {
            return ACTIONRES_DONE;
        }
        let diff = self.pos.sub(target_pos);
        let flat_sq = Vec2::new(diff.x, diff.z).square();
        let can_kick = if flat_sq < p.door_dist_sq {
            true
        } else if flat_sq < 25.0 && !world.car_is_usable(hcar, CARUSABLE_WHEELS) {
            if self.action_manager.has_action(AIACTION_NORMALFIGHT, false)
                || self.action_manager.has_action(AIACTION_CROUCHFIGHT, false)
                || self.action_manager.has_action(AIACTION_CORNERFIGHT, false)
                || self.action_manager.has_action(AIACTION_FIRE, false)
                || self.action_manager.has_action(AIACTION_POLICEACTION, false)
            {
                return ACTIONRES_DONE;
            }
            true
        } else {
            false
        };
        if can_kick {
            if self.human_look_to(target_pos.add(seat_dir), dt) {
                *flags &= !ACTIONSF_BREATHE;
                return ACTIONRES_BUSY;
            }
            p.state = KICKDRIVER_STATE_KICKED;
            return ACTIONRES_BUSY;
        }

        let active_path = action.time != 0
            && p.path
                .as_ref()
                .is_some_and(|pa| !pa.is_blocked() && !pa.is_failed());
        if active_path {
            let mut moved = target_pos.sub(p.pos);
            moved.y = 0.0;
            let sq = moved.square();
            if sq > p.door_dist_sq {
                if flat_sq > 16.0 {
                    if sq > 4.0 {
                        p.path = None;
                        if self.human_look_to(target_pos, dt) {
                            *flags &= !ACTIONSF_BREATHE;
                        }
                        return ACTIONRES_BUSY;
                    }
                } else {
                    p.path = None;
                    if self.human_look_to(target_pos, dt) {
                        *flags &= !ACTIONSF_BREATHE;
                    }
                    if action.time.saturating_add(400) >= now {
                        return ACTIONRES_BUSY;
                    }
                    p.path = world.find_way_shortest(self.pos, target_pos, p.way_mode, false);
                    action.time = now;
                    if let Some(pa) = p.path.as_mut() {
                        pa.get_next_normal_waypoint(self.pos);
                        p.pos = target_pos;
                    }
                    return ACTIONRES_BUSY;
                }
            }
            if let Some(pa) = p.path.as_mut() {
                pa.tick_towards(&mut self.pos, &mut self.dir, dt, true);
                if self.handle_path_special(pa, world) {
                    return ACTIONRES_BUSY;
                }
                if pa.state != AIPATH_END {
                    *flags &= !ACTIONSF_BREATHE;
                    return ACTIONRES_BUSY;
                }
            }
            p.path = world.find_way_shortest(self.pos, target_pos, p.way_mode, false);
            action.time = now;
            if let Some(pa) = p.path.as_mut() {
                pa.get_next_normal_waypoint(self.pos);
                p.pos = target_pos;
            }
            return ACTIONRES_BUSY;
        }

        if let Some(pa) = p.path.as_ref() {
            if pa.is_blocked() {
                if pa.has_blocked_con() {
                    self.add_blocked_con(pa.blocked);
                }
                p.path = world.find_way_shortest(self.pos, target_pos, p.way_mode, true);
                action.time = now;
                if let Some(np) = p.path.as_mut() {
                    np.get_next_normal_waypoint(self.pos);
                }
                return ACTIONRES_BUSY;
            }
        }
        if p.path.as_ref().is_some_and(|pa| pa.is_failed())
            || action.time.saturating_add(1000) < now
        {
            p.path = world.find_way_shortest(self.pos, target_pos, p.way_mode, false);
            action.time = now;
            if let Some(np) = p.path.as_mut() {
                np.get_next_normal_waypoint(self.pos);
                p.pos = target_pos;
            }
            return ACTIONRES_BUSY;
        }
        if self.human_look_to(target_pos, dt) {
            *flags &= !ACTIONSF_BREATHE;
        }
        ACTIONRES_BUSY
    }

    fn tick_hostile_coverage(
        &mut self,
        action: &mut AiAction,
        dt: u32,
        flags: &mut u32,
        world: &dyn AiWorldContext,
    ) -> u32 {
        let ActionParams::HostileCoverage(p) = &mut action.params else {
            return ACTIONRES_NONE;
        };
        if (action.flags & AIACTIONF_STOP) != 0 {
            self.pose_null_rotate();
            return ACTIONRES_DONE;
        }
        if self.car.is_some() {
            return ACTIONRES_BUSY;
        }
        let now = world.game_time();
        match p.state {
            HOSTILECOVERAGE_STATE_NEW => {
                self.pose_null_rotate();
                if p.look_dot > 0.7 {
                    p.state = HOSTILECOVERAGE_STATE_POSE;
                } else {
                    if p.look_dot < -0.7 {
                        self.turn_turn();
                    }
                    p.state = HOSTILECOVERAGE_STATE_LOOK;
                    return ACTIONRES_BUSY;
                }
            }
            HOSTILECOVERAGE_STATE_POSE | HOSTILECOVERAGE_STATE_POSE_TURNED => {
                let target = self.head_pos.add(p.look_dir.scale(10.0));
                self.pose_set_pose(target);
                p.state = HOSTILECOVERAGE_STATE_WATCH;
                return ACTIONRES_BUSY;
            }
            HOSTILECOVERAGE_STATE_LOOK => {
                let target = self.head_pos.add(p.look_dir.scale(10.0));
                if self.human_look_to(target, dt) {
                    *flags &= !ACTIONSF_BREATHE;
                    return ACTIONRES_BUSY;
                }
                p.state = HOSTILECOVERAGE_STATE_WATCH;
            }
            _ => {}
        }

        let pos = self.head_pos;
        let dir = self.head_dir;
        if p.coverage.pos.sub(pos).square() > 0.25 {
            p.coverage.compute(pos);
            let zrak = self.character.get_zrak(&self.properties);
            for &act in &p.actors {
                if let Some((sp, _, _, _)) =
                    self.sensors.sniff(act, zrak, self.script_flags, now, world)
                {
                    let mut d = sp.sub(pos);
                    d.y = 0.0;
                    let w = self.logs.get_log(act).map(|l| l.ohrozeni).unwrap_or(1.0);
                    p.coverage.preffer(d.normalize(), w, true);
                }
                if let Some(ap) = world.actor_world_pos(act) {
                    let mut d = ap.sub(pos);
                    d.y = 0.0;
                    p.coverage.preffer(d.normalize(), 0.6, true);
                }
            }
        }
        p.coverage.tick(pos, dir, now);
        if now <= p.next_time {
            return ACTIONRES_BUSY;
        }
        let (look, look_dir) = p.coverage.get_look();
        p.next_time = now
            .saturating_add(self.rng.rnd(p.interval.max(1)))
            .saturating_add(p.interval);
        if look == p.look {
            return ACTIONRES_BUSY;
        }
        p.state = HOSTILECOVERAGE_STATE_NEW;
        p.look_dir = Vec3::new(look_dir.x, 0.0, look_dir.z);
        p.look = look;
        p.look_dot = dir.dot(look_dir);
        ACTIONRES_BUSY
    }

    fn tick_car_jump(&mut self, action: &mut AiAction, world: &dyn AiWorldContext) -> u32 {
        let ActionParams::CarJump {
            flags: cf,
            check_time,
        } = &mut action.params
        else {
            return ACTIONRES_NONE;
        };
        if (action.flags & AIACTIONF_ABORT) != 0 {
            return ACTIONRES_DONE;
        }
        if self.car.is_some() {
            return ACTIONRES_BUSY;
        }
        let now = world.game_time();
        if (*cf & CARJUMPF_ASKED) != 0 && check_time.saturating_add(1000) > now {
            return ACTIONRES_IDLE;
        }
        *check_time = now;

        let mut found: Option<ActorId> = None;
        for act in world.active_actor_ids().into_iter().rev() {
            let Some(atype) = world.actor_type(act) else {
                continue;
            };
            if atype != ACTOR_CAR && atype != ACTOR_TRAFFIC_CAR {
                continue;
            }
            let Some(cpos) = world.actor_world_pos(act) else {
                continue;
            };
            let rel = self.pos.sub(cpos);
            if rel.y.abs() > 2.0 {
                continue;
            }
            let speed = world.car_speed(act);
            if speed < 0.7 {
                continue;
            }
            let dist = rel.magnitude();
            if dist > speed * 1.8 {
                continue;
            }
            let vel = world.actor_velocity(act);
            let angle = rel.angle_to(vel);
            if angle > 1.6 || angle.sin() * dist >= 2.0 {
                continue;
            }
            let cdir = world.actor_world_dir(act).unwrap_or(Vec3::FORWARD);
            let facing_angle = self.dir.angle_to(cdir);
            let mut limit = if atype == ACTOR_CAR { 900.0 } else { 400.0 };
            if facing_angle < FRAC_PI_4 {
                limit = if atype == ACTOR_CAR { 540.0 } else { 200.0 };
            }
            if facing_angle < 3.0 * FRAC_PI_4 {
                limit *= if atype == ACTOR_CAR { 0.8 } else { 0.75 };
            }
            if cpos.sub(self.pos).square() <= limit {
                found = Some(act);
                break;
            }
        }

        let Some(car_id) = found else {
            return if (*cf & CARJUMPF_ASKED) != 0 {
                ACTIONRES_IDLE
            } else {
                ACTIONRES_DONE
            };
        };

        let velocity = world.actor_velocity(car_id);
        let cpos = world.actor_world_pos(car_id).unwrap_or(self.pos);
        let angle = self.dir.angle_to(velocity);
        self.ghost.reset();
        self.next_anim_id = if angle < FRAC_PI_4 {
            ANIM_USKOK_LEFT_BACK
        } else if angle > 3.0 * FRAC_PI_4 {
            ANIM_USKOK_RIGHT_FRONT
        } else {
            let a = Vec2::new(self.dir.x, self.dir.z).angle_to(Vec2::new(velocity.x, velocity.z));
            if a > 0.0 {
                ANIM_USKOK_BACK_RIGHT
            } else {
                ANIM_USKOK_FRONT_LEFT
            }
        };
        let pos2 = Vec2::new(self.pos.x, self.pos.z);
        let vel2 = Vec2::new(velocity.x, velocity.z);
        let car2 = Vec2::new(cpos.x, cpos.z);
        if pos2.distance_to_line(car2, vel2) < 0.0 {
            self.next_anim_id = self.next_anim_id.saturating_add(1);
        }
        if (*cf & CARJUMPF_ASKED) != 0 {
            ACTIONRES_BUSY
        } else {
            ACTIONRES_DONE
        }
    }

    fn tick_car_stop(
        &mut self,
        action: &mut AiAction,
        dt: u32,
        flags: &mut u32,
        world: &mut dyn AiWorldContext,
    ) -> u32 {
        let ActionParams::CarStop(p) = &mut action.params else {
            return ACTIONRES_NONE;
        };
        if (action.flags & AIACTIONF_ABORT) != 0 {
            return ACTIONRES_DONE;
        }
        let now = world.game_time();
        let car_pos = world.actor_world_pos(p.car).unwrap_or(self.pos);
        match p.state {
            CARSTOP_STATE_FINDWAY => {
                let mut had_way = false;
                if let Some(pa) = p.path.as_ref() {
                    if pa.is_blocked() {
                        had_way = true;
                        if pa.has_blocked_con() {
                            self.add_blocked_con(pa.blocked);
                        }
                    }
                }
                p.path = None;
                if p.time > now {
                    return ACTIONRES_BUSY;
                }
                p.path = world.find_way_shortest(self.pos, p.pos, p.way_mode, had_way);
                if p.path.is_some() {
                    p.state = CARSTOP_STATE_WALK;
                }
                p.time = now.saturating_add(1500);
                ACTIONRES_BUSY
            }
            CARSTOP_STATE_WALK => {
                if self.pos.sub(car_pos).square() < 16.0 {
                    p.path = None;
                    p.state = CARSTOP_STATE_DODGE;
                    return ACTIONRES_BUSY;
                }
                let mut d = self.pos.sub(p.pos);
                d.y = 0.0;
                if d.square() < 0.1 {
                    p.state = CARSTOP_STATE_KNOCK;
                    p.path = None;
                    return ACTIONRES_BUSY;
                }
                if action.time != 0
                    && p.path
                        .as_ref()
                        .is_some_and(|pa| !pa.is_blocked() && !pa.is_failed())
                {
                    if let Some(pa) = p.path.as_mut() {
                        pa.tick_towards(&mut self.pos, &mut self.dir, dt, true);
                        if self.handle_path_special(pa, world) {
                            *flags &= !ACTIONSF_BREATHE;
                            return ACTIONRES_BUSY;
                        }
                        if pa.state != AIPATH_END {
                            *flags &= !ACTIONSF_BREATHE;
                        }
                    }
                    return ACTIONRES_BUSY;
                }
                p.state = CARSTOP_STATE_FINDWAY;
                ACTIONRES_BUSY
            }
            CARSTOP_STATE_KNOCK => {
                if self.pos.sub(car_pos).square() < 16.0 {
                    p.path = None;
                    p.state = CARSTOP_STATE_DODGE;
                    return ACTIONRES_BUSY;
                }
                if !self.human_look_to(car_pos, dt) {
                    self.do_holster();
                    self.do_aimed(false);
                    let _ = self.do_play_anim("BuseniNaDvere.I3D");
                }
                *flags &= !ACTIONSF_BREATHE;
                ACTIONRES_BUSY
            }
            CARSTOP_STATE_DODGE => {
                let to_car = car_pos.sub(self.pos);
                let dist = to_car.magnitude();
                let dir_to_car = to_car.scale(safe_div(1.0, dist));
                let speed = world.car_speed(p.car);
                if dir_to_car.dot(self.dir) > 0.866 {
                    if dist < 3.0 && speed > 3.0 {
                        if speed > 8.0 {
                            let cj = self.action_manager.make_action(
                                AIACTION_CARJUMP,
                                action.uid,
                                now,
                                ActionParams::CarJump {
                                    flags: CARJUMPF_ASKED,
                                    check_time: now,
                                },
                            );
                            self.action_manager.add_modifier(cj);
                            return ACTIONRES_BUSY;
                        }
                        self.go_back();
                        *flags &= !ACTIONSF_BREATHE;
                        return ACTIONRES_BUSY;
                    }
                    if !self.human_look_to(car_pos, dt) {
                        self.do_holster();
                        self.do_aimed(false);
                        let _ = self.do_play_anim("BuseniNaDvere.I3D");
                    }
                    *flags &= !ACTIONSF_BREATHE;
                    return ACTIONRES_BUSY;
                }
                if self.human_look_to(car_pos, dt) {
                    *flags &= !ACTIONSF_BREATHE;
                }
                if dist < 3.0 && speed > 3.0 {
                    if speed > 9.0 {
                        let cj = self.action_manager.make_action(
                            AIACTION_CARJUMP,
                            action.uid,
                            now,
                            ActionParams::CarJump {
                                flags: CARJUMPF_ASKED,
                                check_time: now,
                            },
                        );
                        self.action_manager.add_modifier(cj);
                        return ACTIONRES_BUSY;
                    }
                    if self.dir.up_cross().dot(dir_to_car) > 0.0 {
                        self.go_left(true);
                    } else {
                        self.go_right(true);
                    }
                    *flags &= !ACTIONSF_BREATHE;
                }
                ACTIONRES_BUSY
            }
            _ => ACTIONRES_NONE,
        }
    }

    fn tick_car_aim(
        &mut self,
        action: &mut AiAction,
        dt: u32,
        flags: &mut u32,
        world: &mut dyn AiWorldContext,
    ) -> u32 {
        let ActionParams::CarAim(p) = &mut action.params else {
            return ACTIONRES_NONE;
        };
        if (action.flags & AIACTIONF_ABORT) != 0 {
            return ACTIONRES_DONE;
        }
        let now = world.game_time();
        match p.state {
            CARAIM_STATE_FINDWAY => {
                let mut had_way = false;
                if let Some(pa) = p.path.as_ref() {
                    if pa.is_blocked() {
                        had_way = true;
                        if pa.has_blocked_con() {
                            self.add_blocked_con(pa.blocked);
                        }
                    }
                }
                p.path = None;
                if p.time > now {
                    return ACTIONRES_BUSY;
                }
                p.path = world.find_way_shortest(self.pos, p.pos, p.way_mode, had_way);
                if p.path.is_some() {
                    p.state = CARAIM_STATE_WALK;
                }
                p.time = now.saturating_add(1500);
                ACTIONRES_BUSY
            }
            CARAIM_STATE_WALK => {
                if self.pos.sub(p.pos).square() < 25.0 {
                    p.path = None;
                    p.state = CARAIM_STATE_AIM;
                    return ACTIONRES_BUSY;
                }
                if action.time != 0
                    && p.path
                        .as_ref()
                        .is_some_and(|pa| !pa.is_blocked() && !pa.is_failed())
                {
                    if let Some(pa) = p.path.as_mut() {
                        pa.tick_towards(&mut self.pos, &mut self.dir, dt, true);
                        if self.handle_path_special(pa, world) {
                            *flags &= !ACTIONSF_BREATHE;
                            return ACTIONRES_BUSY;
                        }
                        if pa.state != AIPATH_END {
                            *flags &= !ACTIONSF_BREATHE;
                        }
                    }
                    return ACTIONRES_BUSY;
                }
                p.state = CARAIM_STATE_FINDWAY;
                ACTIONRES_BUSY
            }
            CARAIM_STATE_AIM => {
                let car_pos = world.actor_world_pos(p.car).unwrap_or(self.pos);
                self.do_aimed(true);
                if self.human_look_to(car_pos, dt) {
                    *flags &= !ACTIONSF_BREATHE;
                    return ACTIONRES_BUSY;
                }
                self.do_aimed(true);
                ACTIONRES_BUSY
            }
            _ => ACTIONRES_NONE,
        }
    }

    fn tick_police_call(
        &mut self,
        action: &mut AiAction,
        dt: u32,
        flags: &mut u32,
        world: &mut dyn AiWorldContext,
    ) -> u32 {
        let ActionParams::PoliceCall(p) = &mut action.params else {
            return ACTIONRES_NONE;
        };
        let now = world.game_time();
        if p.deadline < now {
            return ACTIONRES_DONE;
        }
        if p.next_check < now && p.phone != -1 {
            p.next_check = now.saturating_add(5000);
            let phones = world.telephones();
            let mut valid = false;
            if p.phone >= 0
                && (p.phone as usize) < phones.len()
                && phones[p.phone as usize].sub(p.phone_pos).square() <= 1.0
            {
                valid = true;
            }
            if !valid && !phones.is_empty() {
                let start = (p.phone.max(0) as usize).min(phones.len() - 1);
                for i in (0..=start).rev() {
                    if phones[i].sub(p.phone_pos).square() < 1.0 {
                        p.phone = i as i32;
                        valid = true;
                        break;
                    }
                }
            }
            if !valid {
                return ACTIONRES_DONE;
            }
        }

        match p.state {
            POLICECALL_STATE_WALK => {
                if p.path.as_ref().is_some_and(|pa| pa.stuck_count > 30) {
                    if !self.action_manager.has_action(AIACTION_STRAFEHIM, false) {
                        let sh = self.action_manager.make_action(
                            AIACTION_STRAFEHIM,
                            action.uid,
                            now,
                            ActionParams::StrafeHim {
                                flags: 0,
                                time: now.saturating_add(800),
                                human: self.id,
                            },
                        );
                        self.action_manager.add_modifier(sh);
                    }
                    return ACTIONRES_BUSY;
                }
                let mut d = p.pos.sub(self.pos);
                d.y = 0.0;
                if d.square() < 0.09 {
                    p.path = None;
                    p.state = POLICECALL_STATE_COME;
                    return if p.phone != -1 {
                        ACTIONRES_BUSY
                    } else {
                        ACTIONRES_DONE
                    };
                }
                if action.time != 0
                    && p.path
                        .as_ref()
                        .is_some_and(|pa| !pa.is_blocked() && !pa.is_failed())
                {
                    if let Some(pa) = p.path.as_mut() {
                        pa.tick_towards(&mut self.pos, &mut self.dir, dt, true);
                        if self.handle_path_special(pa, world) {
                            return ACTIONRES_BUSY;
                        }
                        if pa.state != AIPATH_END {
                            *flags &= !ACTIONSF_BREATHE;
                            return ACTIONRES_BUSY;
                        }
                    }
                } else if let Some(pa) = p.path.as_ref() {
                    if pa.is_blocked() && pa.has_blocked_con() {
                        self.add_blocked_con(pa.blocked);
                    }
                }
                p.path = world.find_way_shortest(self.pos, p.pos, p.way_mode, true);
                if let Some(pa) = p.path.as_mut() {
                    pa.get_next_normal_waypoint(self.pos);
                    ACTIONRES_BUSY
                } else {
                    ACTIONRES_DONE
                }
            }
            POLICECALL_STATE_FACE => {
                let mut d = p.phone_pos.sub(self.pos);
                d.y = 0.0;
                if d.square() > 0.25 {
                    p.state = POLICECALL_STATE_COME;
                    return ACTIONRES_BUSY;
                }
                let look = self.pos.add(p.phone_pos.sub(p.pos));
                if self.human_look_to(look, dt) {
                    *flags &= !ACTIONSF_BREATHE;
                    return ACTIONRES_BUSY;
                }
                p.path = None;
                p.state = POLICECALL_STATE_DIAL;
                ACTIONRES_BUSY
            }
            POLICECALL_STATE_COME => {
                if p.path.as_ref().is_some_and(|pa| pa.stuck_count > 10) {
                    return ACTIONRES_DONE;
                }
                let mut d = p.phone_pos.sub(self.pos);
                d.y = 0.0;
                if d.square() < 0.01 {
                    p.state = POLICECALL_STATE_FACE;
                    self.do_breath();
                    return ACTIONRES_BUSY;
                }
                if action.time != 0
                    && p.path
                        .as_ref()
                        .is_some_and(|pa| !pa.is_blocked() && !pa.is_failed())
                {
                    if let Some(pa) = p.path.as_mut() {
                        pa.tick_towards(&mut self.pos, &mut self.dir, dt, true);
                        if self.handle_path_special(pa, world) {
                            return ACTIONRES_BUSY;
                        }
                        if pa.state != AIPATH_END {
                            *flags &= !ACTIONSF_BREATHE;
                            return ACTIONRES_BUSY;
                        }
                    }
                } else if let Some(pa) = p.path.as_ref() {
                    if pa.is_blocked() && pa.has_blocked_con() {
                        self.add_blocked_con(pa.blocked);
                    }
                }
                p.path = world.find_way_shortest(self.pos, p.phone_pos, p.way_mode, true);
                if let Some(pa) = p.path.as_mut() {
                    pa.get_next_normal_waypoint(self.pos);
                    ACTIONRES_BUSY
                } else {
                    ACTIONRES_DONE
                }
            }
            POLICECALL_STATE_DIAL => {
                p.deadline = now.saturating_add(8000);
                p.state = POLICECALL_STATE_TALK;
                p.path = None;
                self.last_velocity = Vec3::ZERO;
                self.velocity_ramp = 0.0;
                let _ = self.do_play_anim("TelVytoceni.I3D");
                *flags &= !ACTIONSF_BREATHE;
                ACTIONRES_BUSY
            }
            POLICECALL_STATE_TALK => {
                if self.anim_id != ANIM_BREATH01A {
                    p.state = POLICECALL_STATE_COME;
                    return ACTIONRES_BUSY;
                }
                if p.deadline.saturating_sub(now) < 5000 {
                    p.state = POLICECALL_STATE_REPORT;
                }
                *flags &= !ACTIONSF_BREATHE;
                ACTIONRES_BUSY
            }
            POLICECALL_STATE_REPORT => {
                if self.anim_id != ANIM_BREATH01A {
                    p.state = POLICECALL_STATE_COME;
                    return ACTIONRES_BUSY;
                }
                let suspect = world
                    .police_action_for_entity(self.id)
                    .and_then(|pa| pa.suspect)
                    .or_else(|| world.player_id());
                if let Some(s) = suspect {
                    world.police_report_call(s);
                }
                p.state = POLICECALL_STATE_HANGUP;
                ACTIONRES_BUSY
            }
            POLICECALL_STATE_HANGUP => {
                if self.anim_id == ANIM_BREATH01A && p.deadline.saturating_sub(now) >= 3000 {
                    *flags &= !ACTIONSF_BREATHE;
                    return ACTIONRES_BUSY;
                }
                p.state = POLICECALL_STATE_WALK;
                p.phone = -1;
                ACTIONRES_BUSY
            }
            _ => ACTIONRES_NONE,
        }
    }

    fn tick_strafe_him(
        &mut self,
        action: &mut AiAction,
        flags: &mut u32,
        world: &mut dyn AiWorldContext,
    ) -> u32 {
        let ActionParams::StrafeHim {
            flags: sf,
            time: until,
            human,
        } = &mut action.params
        else {
            return ACTIONRES_NONE;
        };
        let target = *human;
        if target != self.id && !world.actor_alive(target) {
            return ACTIONRES_DONE;
        }
        if target == self.id && !self.alive {
            return ACTIONRES_DONE;
        }
        let now = world.game_time();
        if now > *until {
            return ACTIONRES_DONE;
        }
        if (*sf & STRAFEDIR_CHOSEN) != 0 {
            let oct = *sf & STRAFEDIR_MASK;
            if target == self.id {
                self.go_octant(oct, false);
                *flags &= !ACTIONSF_BREATHE;
            } else if world.actor_type(target) == Some(ACTOR_ENTITY) {
                *flags &= !ACTIONSF_BREATHE;
            }
            return ACTIONRES_BUSY;
        }
        let from = (if target == self.id {
            self.pos
        } else {
            world.actor_world_pos(target).unwrap_or(self.pos)
        })
        .add(Vec3::new(0.0, 0.6, 0.0));
        let mut dir = if target == self.id {
            self.dir
        } else {
            world.actor_world_dir(target).unwrap_or(Vec3::FORWARD)
        };
        for i in 0..8u32 {
            if !world.test_sphere_b(from, dir.scale(0.7), 0.3) {
                *sf |= i | STRAFEDIR_CHOSEN;
                if world.actor_type(target) == Some(ACTOR_PLAYER) {
                    world.groups_lock_until(now.saturating_add(800));
                }
                return ACTIONRES_BUSY;
            }
            dir = dir.rotate_y(-FRAC_PI_4);
        }
        ACTIONRES_DONE
    }

    fn tick_strafe_beware(
        &mut self,
        action: &mut AiAction,
        flags: &mut u32,
        world: &dyn AiWorldContext,
    ) -> u32 {
        let ActionParams::StrafeBeware {
            area,
            flags: sf,
            time: until,
        } = &mut action.params
        else {
            return ACTIONRES_NONE;
        };
        *flags &= !ACTIONSF_BREATHE;
        if world.game_time() > *until {
            return ACTIONRES_DONE;
        }
        if (*sf & STRAFEDIR_CHOSEN) != 0 {
            self.go_octant(*sf & STRAFEDIR_MASK, false);
            return ACTIONRES_BUSY;
        }
        let from = self.pos.add(Vec3::new(0.0, 0.6, 0.0));
        let dir = self.dir;
        let a2 = Vec2::new(dir.x, dir.z);
        let b2 = Vec2::new(area.dir.x, area.dir.z);
        let first = (a2.angle_to(b2) / FRAC_PI_4) as i32;
        for i in 0..8i32 {
            let k = (i - first).rem_euclid(8) as usize;
            let oct = DIR8_INDICES_BEWARE[k];
            let rdir = dir.rotate_y((oct as f32) * -FRAC_PI_4);
            if !world.test_sphere_b(from, rdir.scale(0.8), 0.3) {
                *sf |= oct | STRAFEDIR_CHOSEN;
                return ACTIONRES_BUSY;
            }
        }
        ACTIONRES_DONE
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn make_pistol_def(id: u32) -> ItemDef {
        let mut def = ItemDef {
            id,
            flags: ITEMF_WEAPON,
            kind: WEAPON_KIND_PISTOL,
            min_range: 1.0,
            best_range: 15.0,
            range: 45.0,
            accuracy: 0.85,
            fire: [FireAction {
                action: FIRE_ACTION_END,
                time: 0,
            }; 6],
        };
        def.fire[0] = FireAction {
            action: FIRE_ACTION_CARTRIDGE,
            time: 200,
        };
        def.fire[1] = FireAction {
            action: FIRE_ACTION_RELOAD,
            time: 1500,
        };
        def.fire[2] = FireAction {
            action: FIRE_ACTION_END,
            time: 0,
        };
        def
    }

    fn make_thompson_def() -> ItemDef {
        let mut def = make_pistol_def(GAMEITEM_THOMPSON);
        def.kind = WEAPON_KIND_SMG;
        def.range = 60.0;
        def
    }

    fn make_melee_def(id: u32) -> ItemDef {
        ItemDef {
            id,
            flags: ITEMF_MELEE,
            kind: WEAPON_KIND_BAT,
            min_range: 0.0,
            best_range: 1.5,
            range: 2.5,
            accuracy: 1.0,
            fire: [FireAction {
                action: FIRE_ACTION_END,
                time: 0,
            }; 6],
        }
    }

    #[test]
    fn test_ctor_dtor_duplicate_and_resets() {
        let mut src = AiEntity::new();
        assert_eq!(src.actor_type, ACTOR_ENTITY);
        assert_eq!(src.get_faction(), ENTITY_FACTION_DEFAULT as i32);
        src.faction = ENTITY_FACTION_MAFIOSO;
        src.source_code = b"entity_wait\n".to_vec();
        src.instructions.push(ScriptInstruction {
            command: CMD_ENTITY_WAIT,
            param: ScriptParam::None,
        });
        src.ai_priority = 0.42;

        let mut dst = AiEntity::new();
        dst.duplicate_from(&src);
        assert_eq!(dst.get_faction(), ENTITY_FACTION_MAFIOSO as i32);
        assert_eq!(dst.instructions.len(), 1);
        assert_eq!(dst.source_code, b"entity_wait\n");
        assert!((dst.ai_priority - 0.42).abs() < 1e-6);

        dst.ai_state = ENTITY_STATE_FIGHT;
        dst.ai_substate = 5;
        dst.ai_state_priority = 1.0;
        dst.logs.entries.push(AiCharacterLog::default());
        dst.reset_state();
        assert_eq!(dst.ai_state, ENTITY_STATE_SCRIPT);
        assert_eq!(dst.ai_substate, ENTITY_SUB_SCRIPT);
        assert_eq!(dst.ai_flags, ENTITYF_NORETURNFROMPANIC);
        assert!(dst.logs.entries.is_empty());

        dst.crouching = true;
        dst.pose_target = Some(Vec3::new(1.0, 2.0, 3.0));
        dst.blob_log.push(AiBlob::default());
        dst.reset_after_block();
        assert!(!dst.crouching);
        assert!(dst.pose_target.is_none());
        assert!(dst.blob_log.get_blob(0).is_none());

        assert!(!dst.scalar_deleting_destructor(0));
        assert!(dst.scalar_deleting_destructor(1));
        assert!(dst.instructions.is_empty());
    }

    #[test]
    fn test_save_data_roundtrip_and_allocation_cap() {
        let mut ent = AiEntity::new();
        ent.human_type = HUMAN_TYPE_POLICE;
        ent.pos = Vec3::new(10.0, 2.5, -4.0);
        ent.dir = Vec3::new(0.0, 0.0, -1.0);
        ent.source_code = b"dim_flt 1\nentity_wait\n".to_vec();

        let mut writer = ChunkWriter::new();
        assert!(ent.save_data(&mut writer));

        let mut loaded = AiEntity::new();
        assert!(loaded.load_data_staged(&writer.bytes));
        assert_eq!(loaded.human_type, HUMAN_TYPE_POLICE);
        assert_eq!(loaded.pos, ent.pos);
        assert_eq!(loaded.source_code, ent.source_code);

        // Oversized source_code length must be rejected without mutating target
        let mut bad = writer.bytes.clone();
        let len_offset = bad.len() - ent.source_code.len() - 4;
        let huge = (MAX_SOURCE_CODE_BYTES as u32 + 1).to_le_bytes();
        bad[len_offset..len_offset + 4].copy_from_slice(&huge);
        let prev_type = loaded.human_type;
        assert!(!loaded.load_data_staged(&bad));
        assert_eq!(loaded.human_type, prev_type);
    }

    #[test]
    fn test_cb_hit_info_and_getters() {
        let mut ent = AiEntity::new();
        ent.properties[HUMAN_PROPERTY_SIGHT] = 0.6;
        ent.character.sight_bonus = 0.2;
        ent.properties[HUMAN_PROPERTY_HEARING] = 0.4;
        ent.character.hearing_bonus = 0.1;
        ent.head_pos = Vec3::new(1.0, 1.7, 2.0);
        ent.head_dir = Vec3::new(0.0, 0.0, 1.0);
        assert!((ent.get_visible_range() - 160.0).abs() < 1e-4);
        assert!((ent.get_hear_quality() - 0.5).abs() < 1e-4);
        assert_eq!(ent.get_head_pos(), Vec3::new(1.0, 1.7, 2.0));
        assert_eq!(ent.get_head_dir(), Vec3::new(0.0, 0.0, 1.0));
        assert_eq!(ent.get_fight_modes().mode, FIGHTMODE_NONE);

        let enemy = ActorId(99);
        ent.logs.entries.push(AiCharacterLog {
            character: enemy,
            relation: LOGREL_ENEMY,
            ..AiCharacterLog::default()
        });
        let mut world = MockWorld::new(5000);
        ent.cb_hit_info(0, 30.0, enemy, &mut world);
        assert!((ent.logs.get_log(enemy).unwrap().damage_dealt - 30.0).abs() < 1e-5);
        assert!(ent
            .talkman
            .slots
            .iter()
            .any(|s| s.speech_type == 12 && (s.flags & TALKF_ACTIVE) != 0));
    }

    #[test]
    fn test_script_switch_force_ai_fake_script_and_force_script() {
        let mut ent = AiEntity::new();
        let mut world = MockWorld::new(1000);
        ent.group_id = 7;
        ent.fight_target = Some(ActorId(42));
        ent.has_box = true;

        // ScriptSwitch substate 0 -> 1 -> 0
        ent.ai_state = ENTITY_STATE_SCRIPT;
        ent.ai_substate = ENTITY_SUB_SCRIPT;
        ent.ai_priority = 0.2;
        ent.ai_state_priority = 0.5;
        ent.script_flags = ESCRIPTF_JOB_DONE | ESCRIPTF_FOLLOWPLAYER;
        ent.script_switch();
        assert_eq!(ent.ai_substate, 1);
        assert_eq!(ent.script_flags, ESCRIPTF_FOLLOWPLAYER);

        ent.script_flags |= ESCRIPTF_JOB_DONE;
        ent.ai_priority = 0.8;
        ent.script_switch();
        assert_eq!(ent.ai_substate, ENTITY_SUB_SCRIPT);
        assert!((ent.script_flags & ESCRIPTF_JOB_DONE2) != 0);

        // ForceAI blocked when ai_priority >= 0.75
        ent.force_ai(ENTITY_STATE_FIGHT, 0, 0, 1.0, &mut world);
        assert_eq!(ent.ai_state, ENTITY_STATE_SCRIPT);

        // ForceAI succeeds when ai_priority < 0.75
        ent.ai_priority = 0.5;
        ent.script_flags = 0;
        ent.force_ai(ENTITY_STATE_FIGHT, 2, 0x4, 12.0, &mut world);
        assert_eq!(ent.ai_state, ENTITY_STATE_FIGHT);
        assert_eq!(ent.ai_substate, 2);
        assert!(!ent.has_box);
        assert_eq!(world.death_talks, vec![ent.id]);
        assert_eq!(world.group_attacks.len(), 1);
        assert!(ent.triggered_events.contains(&EVENT_ENEMY_TO_AI));

        // Fake script detection: LABEL "loop" / WAIT / GOTO "LOOP"
        ent.instructions = vec![
            ScriptInstruction {
                command: CMD_LABEL,
                param: ScriptParam::Text("loop".into()),
            },
            ScriptInstruction {
                command: CMD_WAIT,
                param: ScriptParam::Int1(100),
            },
            ScriptInstruction {
                command: CMD_GOTO,
                param: ScriptParam::Goto {
                    label: "LOOP".into(),
                },
            },
        ];
        ent.cur_command = 1;
        assert!(ent.is_fake_script());
        assert!(!ent.force_script(false, &mut world));

        // Real script allows ForceScript and converts NONEXT -> NEXT
        ent.instructions = vec![ScriptInstruction {
            command: CMD_ENTITY_WAIT,
            param: ScriptParam::None,
        }];
        ent.cur_command = 0;
        ent.script_flags = ESCRIPTF_NONEXT;
        assert!(!ent.is_fake_script());
        assert!(ent.force_script(false, &mut world));
        assert_eq!(ent.ai_state, ENTITY_STATE_SCRIPT);
        assert!((ent.script_flags & ESCRIPTF_NEXT) != 0);
        assert_eq!(ent.script_flags & ESCRIPTF_NONEXT, 0);
    }

    #[test]
    fn test_decompile_command_formats() {
        let mut ent = AiEntity::new();
        ent.instructions = vec![
            ScriptInstruction {
                command: CMD_ENTITY_MOVE,
                param: ScriptParam::Move {
                    node: ScriptOperand {
                        reg: -1,
                        value: 42.0,
                    },
                    run: true,
                },
            },
            ScriptInstruction {
                command: CMD_ENTITY_MOVE,
                param: ScriptParam::Move {
                    node: ScriptOperand { reg: 3, value: 0.0 },
                    run: false,
                },
            },
            ScriptInstruction {
                command: CMD_ENTITY_LOOKTO,
                param: ScriptParam::Vec3(Vec3::new(1.25, 2.5, -3.75)),
            },
            ScriptInstruction {
                command: CMD_ENTITY_USE_RAILWAY,
                param: ScriptParam::Float1(16.0),
            },
            ScriptInstruction {
                command: CMD_ENTITY_PODVADIM_JAK,
                param: ScriptParam::Int1(1),
            },
            ScriptInstruction {
                command: CMD_ENTITY_FOLLOWPLAYER,
                param: ScriptParam::Int1(1),
            },
            ScriptInstruction {
                command: CMD_ENTITY_BLASTFIRE,
                param: ScriptParam::None,
            },
        ];
        assert_eq!(
            ent.decompile_command(0).as_deref(),
            Some("Entity_Move 42, run")
        );
        assert_eq!(
            ent.decompile_command(1).as_deref(),
            Some("Entity_Move flt[3], walk")
        );
        assert_eq!(
            ent.decompile_command(2).as_deref(),
            Some("Entity_LookTo(1.25,2.50,-3.75)")
        );
        assert_eq!(
            ent.decompile_command(3).as_deref(),
            Some("Entity_UseRailway(4.000000)")
        );
        assert_eq!(
            ent.decompile_command(4).as_deref(),
            Some("Entity_Podvadim_jak_Pavel_Tretera")
        );
        assert_eq!(
            ent.decompile_command(5).as_deref(),
            Some("Entity_FollowPlayer yes")
        );
        assert_eq!(
            ent.decompile_command(6).as_deref(),
            Some("Entity_BlastFire")
        );
        assert!(ent.decompile_command(99).is_none());
    }

    #[test]
    fn test_weapons_choose_info_timing_and_shoot() {
        let mut ent = AiEntity::new();
        let pistol = make_pistol_def(9);
        let thompson = make_thompson_def();
        let bat = make_melee_def(4);
        ent.inventory.register_item_def(pistol);
        ent.inventory.register_item_def(thompson);
        ent.inventory.register_item_def(bat);
        ent.inventory.items.push(GameItem {
            id: 9,
            clip_out: 0,
            ammo_loaded: 7,
            ammo_spare: 14,
        });
        ent.inventory.items.push(GameItem {
            id: GAMEITEM_THOMPSON,
            clip_out: 0,
            ammo_loaded: 50,
            ammo_spare: 100,
        });
        ent.inventory.items.push(GameItem {
            id: 4,
            clip_out: 0,
            ammo_loaded: 0,
            ammo_spare: 0,
        });

        let mut world = MockWorld::new(1000);
        ent.weapon_choose(&world);
        assert!(ent.weapon_is_armed());
        assert_eq!(ent.inventory.right_hand.id, 9);
        assert!((ent.weapon_get_max_range() - 45.0).abs() < 1e-5);
        assert!((ent.weapon_get_best_range() - 15.0).abs() < 1e-5);
        assert!((ent.weapon_get_rozptyl() - 0.85).abs() < 1e-5);
        assert_eq!(ent.burst_duration, 600);

        // Timing computation after 500ms
        world.time = 2000;
        ent.weapon_choose(&world);
        // total=200, ammo=7 => 1.0 - 1400/4000 = 0.65
        assert!((ent.weapon_get_ready() - 0.65).abs() < 1e-4);

        // Choose Thompson by ID
        assert!(ent.weapon_choose_by_id(GAMEITEM_THOMPSON, &world));
        assert_eq!(ent.burst_duration, 2000);
        assert_eq!(ent.pause_duration, 1500);
        ent.weapon_get_info();
        assert!(ent.weapon_is_armed());
        assert!((ent.weapon_get_max_range() - 60.0).abs() < 1e-5);

        // Timed shooting fires within burst window, pauses after burst_end_time
        ent.burst_end_time = 2500;
        ent.pause_end_time = 3500;
        ent.do_shoot_timed(true, Some(Vec3::new(0.0, 0.0, 10.0)), None, &world);
        assert!(ent.shoot_active);
        world.time = 3000;
        ent.do_shoot_timed(false, None, None, &world);
        assert!(!ent.shoot_active);
        ent.do_shoot_timed(true, Some(Vec3::new(0.0, 0.0, 10.0)), None, &world);
        assert!(!ent.shoot_active); // paused until 3500
        world.time = 4000;
        ent.do_shoot_timed(true, Some(Vec3::new(0.0, 0.0, 10.0)), None, &world);
        assert!(ent.burst_end_time >= 4000);

        // Unknown weapon ID returns false
        assert!(!ent.weapon_choose_by_id(999, &world));
    }

    #[test]
    fn test_can_safe_shoot_trace_human_invalidate_and_using_object() {
        let mut ent = AiEntity::new();
        ent.pos = Vec3::ZERO;
        ent.weapon_rozptyl = 0.5;
        let enemy = ActorId(10);
        let friend = ActorId(11);

        let mut world = MockWorld::new(1000);
        let mut enemy_snap = ActorSnapshot {
            id: enemy,
            actor_type: ACTOR_ENTITY,
            pos: Vec3::new(0.0, 0.0, 20.0),
            ..ActorSnapshot::default()
        };
        enemy_snap.blob_log.push(AiBlob {
            pos: Vec3::new(0.0, 1.0, 18.0),
            dir: Vec3::FORWARD,
            time: 900,
            flags: 0,
            actor: Some(enemy),
        });
        let friend_snap = ActorSnapshot {
            id: friend,
            actor_type: ACTOR_ENTITY,
            pos: Vec3::new(0.0, 0.0, 10.0),
            ..ActorSnapshot::default()
        };
        world.insert_actor(enemy_snap);
        world.insert_actor(friend_snap);
        world
            .child_frames
            .insert((ent.id, "neck".to_string()), FrameId(77));

        ent.vis_logs.entries[0].actor = Some(friend);
        ent.logs.entries.push(AiCharacterLog {
            character: friend,
            relation: LOGREL_FRIEND,
            ..AiCharacterLog::default()
        });

        // Friend directly in line of fire blocks shot and receives ENTITY_EVENT_IN_FIRE_LINE
        assert!(!ent.can_safe_shoot(enemy, true, true, &mut world));
        assert!(world
            .emitted_events
            .contains(&(friend, ent.id, ENTITY_EVENT_IN_FIRE_LINE)));

        // TraceHuman returns visible blob when line is clear
        let blob = ent.trace_human(enemy, &world);
        assert!(blob.is_some());
        assert_eq!(blob.unwrap().time, 900);

        // InvalidateSelf resolves lowercase "neck" fallback
        ent.invalidate_self(&world);
        assert_eq!(ent.neck, Some(FrameId(77)));

        // AddUsingObject registers action button object
        ent.event_ids.insert(EVENT_USE_AB, 123);
        ent.add_using_object(&mut world);
        assert!(ent.using_object.active);
        assert_eq!(ent.using_object.item.id, GAMEITEM_SPECIAL_ACTION);
        assert_eq!(ent.using_object.item.ammo_loaded, 123);
        assert_eq!(world.using_objects.len(), 1);

        // InvalidateActor purges all references to `friend`
        ent.fight_target = Some(friend);
        ent.flee_from = Some(friend);
        ent.fight_modes.set_enemy(Some(friend));
        ent.invalidate_actor(friend, &mut world);
        assert!(ent.fight_target.is_none());
        assert!(ent.flee_from.is_none());
        assert!(ent.fight_modes.get_enemy().is_none());
        assert!(ent.logs.get_log(friend).is_none());
        assert!(ent.vis_logs.entries[0].actor.is_none());
    }

    #[test]
    fn test_state_switcher_and_events() {
        let mut ent = AiEntity::new();
        ent.faction = ENTITY_FACTION_DEFAULT;
        ent.ai_priority = 0.0;
        let threat = ActorId(50);
        ent.logs.entries.push(AiCharacterLog {
            character: threat,
            relation: LOGREL_ENEMY,
            fear: 1.5,
            anger: 0.2,
            ..AiCharacterLog::default()
        });
        let mut world = MockWorld::new(2000);
        ent.state_switcher(&mut world);
        assert_eq!(ent.ai_state, ENTITY_STATE_PANIC);
        assert_eq!(ent.ai_substate, ENTITY_SUB_PANIC_RUNAWAY as i32);

        // Mafioso chooses fight when anger > fear
        ent.reset_state();
        ent.faction = ENTITY_FACTION_MAFIOSO;
        ent.logs.entries.push(AiCharacterLog {
            character: threat,
            relation: LOGREL_ENEMY,
            fear: 0.2,
            anger: 1.2,
            ..AiCharacterLog::default()
        });
        ent.state_switcher(&mut world);
        assert_eq!(ent.ai_state, ENTITY_STATE_FIGHT);
        assert_eq!(ent.fight_modes.get_enemy(), Some(threat));

        // Police events
        ent.reset_state();
        ent.ai_state = ENTITY_STATE_POLICE;
        ent.faction = ENTITY_FACTION_POLICE;
        world.police_actions.insert(
            5,
            PoliceActionSnapshot {
                id: 5,
                state: 1,
                flags: 0,
                suspect: Some(threat),
                car: None,
                suspect_car: None,
                on_foot: true,
                members: vec![ent.id],
                last_pos: Vec3::ZERO,
                last_dir: Vec3::FORWARD,
                last_pos_time: 0,
            },
        );
        ent.event(
            threat,
            ENTITY_EVENT_POLICE_ARREST,
            EventData::None,
            &mut world,
        );
        assert_eq!(ent.ai_substate, ENTITY_SUB_POLICE_ACTION);
        assert!(ent.action_manager.has_action(AIACTION_POLICEACTION, true));

        ent.event(
            ent.id,
            ENTITY_EVENT_IN_FIRE_LINE,
            EventData::None,
            &mut world,
        );
        assert!((ent.ai_state_flags & AISTATEF_IN_FIRE_LINE) != 0);
    }

    #[test]
    fn test_script_tick_actions_tick_and_action_tick_variants() {
        let mut ent = AiEntity::new();
        let mut world = MockWorld::new(1000);

        // script_tick walking to target
        ent.script_walking = 1;
        ent.walk_target = Vec3::new(0.0, 0.0, 1.0);
        ent.path = Some(AiPath::from_destination(Vec3::new(0.0, 0.0, 1.0)));
        ent.script_tick(1000, &mut world);
        assert_eq!(ent.script_walking, 0);
        assert!((ent.script_flags & ESCRIPTF_STOPPED) != 0);

        // actions_tick + action_tick MOVE reaching destination
        let move_job = ent.action_manager.make_action(
            AIACTION_MOVE,
            0,
            0,
            ActionParams::Move(Box::new(AiMoveParams {
                pos: Vec3::new(0.0, 0.0, 2.0),
                mode: MOVE_MODE_SHORTEST,
                way_mode: ENTITY_AI_WEBF,
                flags: MOVEF_RUN | MOVEF_STOP_NEAR,
                dist: 0.5,
                path: None,
            })),
        );
        ent.action_manager.new_job(move_job);
        ent.actions_tick(1000, &mut world);
        assert!(ent.action_manager.jobs.is_empty());

        // action_tick OPENDOOR
        let door = ActorId(70);
        world.insert_actor(ActorSnapshot {
            id: door,
            actor_type: ACTOR_DOOR,
            door_state: DOOR_STATE_CLOSED,
            ..ActorSnapshot::default()
        });
        let mut open_act = ent.action_manager.make_action(
            AIACTION_OPENDOOR,
            0,
            0,
            ActionParams::OpenDoor { door: Some(door) },
        );
        let mut flags = ACTIONSF_BREATHE;
        assert_eq!(
            ent.action_tick(&mut open_act, 16, ACTIONKIND_JOB, &mut flags, &mut world),
            ACTIONRES_BUSY
        );
        assert_eq!(world.door_state(door), DOOR_STATE_OPENING);

        // action_tick STRAFEBEWARE chooses an octant and handles non-finite gracefully
        let mut sb = ent.action_manager.make_action(
            AIACTION_STRAFEBEWARE,
            0,
            1000,
            ActionParams::StrafeBeware {
                area: AiFireArea {
                    dir: Vec3::new(f32::NAN, 0.0, 1.0),
                    ..AiFireArea::default()
                },
                flags: 0,
                time: 2000,
            },
        );
        assert_eq!(
            ent.action_tick(&mut sb, 16, ACTIONKIND_MODIFIER, &mut flags, &mut world),
            ACTIONRES_BUSY
        );
        if let ActionParams::StrafeBeware { flags: sf, .. } = sb.params {
            assert!((sf & STRAFEDIR_CHOSEN) != 0);
        }

        // action_tick UNKNOWN_E(0) returns DONE, UNKNOWN_2 returns NONE
        let mut ue =
            ent.action_manager
                .make_action(AIACTION_UNKNOWN_E, 0, 0, ActionParams::UnknownE(0));
        assert_eq!(
            ent.action_tick(&mut ue, 16, ACTIONKIND_JOB, &mut flags, &mut world),
            ACTIONRES_DONE
        );
        let mut u2 = ent
            .action_manager
            .make_action(AIACTION_UNKNOWN_2, 0, 0, ActionParams::None);
        assert_eq!(
            ent.action_tick(&mut u2, 16, ACTIONKIND_JOB, &mut flags, &mut world),
            ACTIONRES_NONE
        );
    }

    #[test]
    fn mock_world_btree_maps_guarantee_deterministic_actor_corner_and_police_selection() {
        let mut world_a = MockWorld::new(1000);
        let mut world_b = MockWorld::new(1000);

        for id in [30u32, 10, 20] {
            world_a.insert_actor(ActorSnapshot {
                id: ActorId(id),
                name: "guard".to_string(),
                ..ActorSnapshot::default()
            });
            world_a.corners.insert(
                CornerId(id),
                CornerSnapshot {
                    id: CornerId(id),
                    user: None,
                    use_time: 0,
                    hide_pos: Vec3::new(id as f32, 0.0, 0.0),
                    hide_dir: Vec3::FORWARD,
                    hide_side: 1,
                    valid_hide: true,
                },
            );
            world_a.police_actions.insert(
                id,
                PoliceActionSnapshot {
                    id,
                    state: 0,
                    flags: 0,
                    suspect: None,
                    car: None,
                    suspect_car: None,
                    on_foot: false,
                    members: vec![ActorId(99)],
                    last_pos: Vec3::ZERO,
                    last_dir: Vec3::FORWARD,
                    last_pos_time: 0,
                },
            );
        }

        for id in [20u32, 30, 10] {
            world_b.insert_actor(ActorSnapshot {
                id: ActorId(id),
                name: "guard".to_string(),
                ..ActorSnapshot::default()
            });
            world_b.corners.insert(
                CornerId(id),
                CornerSnapshot {
                    id: CornerId(id),
                    user: None,
                    use_time: 0,
                    hide_pos: Vec3::new(id as f32, 0.0, 0.0),
                    hide_dir: Vec3::FORWARD,
                    hide_side: 1,
                    valid_hide: true,
                },
            );
            world_b.police_actions.insert(
                id,
                PoliceActionSnapshot {
                    id,
                    state: 0,
                    flags: 0,
                    suspect: None,
                    car: None,
                    suspect_car: None,
                    on_foot: false,
                    members: vec![ActorId(99)],
                    last_pos: Vec3::ZERO,
                    last_dir: Vec3::FORWARD,
                    last_pos_time: 0,
                },
            );
        }

        assert_eq!(world_a.find_actor_by_name("guard"), Some(ActorId(10)));
        assert_eq!(world_b.find_actor_by_name("guard"), Some(ActorId(10)));

        let (_, info_a) = world_a
            .find_way_corner_near(Vec3::ZERO, Vec3::FORWARD, 0, false)
            .expect("corner a");
        let (_, info_b) = world_b
            .find_way_corner_near(Vec3::ZERO, Vec3::FORWARD, 0, false)
            .expect("corner b");
        assert_eq!(info_a.corner, Some(CornerId(10)));
        assert_eq!(info_b.corner, Some(CornerId(10)));

        assert_eq!(
            world_a.police_action_for_entity(ActorId(99)).map(|a| a.id),
            Some(10)
        );
        assert_eq!(
            world_b.police_action_for_entity(ActorId(99)).map(|a| a.id),
            Some(10)
        );
    }
}
