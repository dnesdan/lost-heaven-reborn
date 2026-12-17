//! `C_driver::Tick` leading pure-state prefix (Game.exe chase AI, NOT LS3DF).
//!
//! Game.exe SHA-256 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27,
//! base 0x400000. Original entry VA 0x43c4f0 / RVA 0x3c4f0, evidenced name
//! `C_driver::Tick` (mafia-re `game/ai/C_driver.h:73`, `game/ai/C_driver.cpp:16`
//! @ 113b5b6; the mafia-re body is a stub, so no Tick semantics come from it).
//! The state fields below come from the evidenced header instead
//! (`game/ai/C_driver.h:45-68`: `path` vector, `next_node` +0x170, the ms time
//! word `unknown_220` +0x220, `flags` +0x1dc).
//!
//! Native evidence re-observed read-only in the authoring probe session
//! (closed; recorded here, not re-observed in review; no decompiler output
//! is trusted for runtime behavior; the decode below is a read-only capstone
//! projection of observed entry bytes, used only to order the ported effects):
//! REA `analyze_function` 0x43c4f0 parent ev_92c7676ef333da2b6eae2222ed0c273f42851e5f5f1cdb0d10fdbde4a73d8f73
//! with summary ev_378af46a02176159807f7927628b161012345e7f6924a9138eab7deb3d31bec0
//! (`FUN_0043c4f0`, non-thunk, body 0x43c4f0-0x43f043 contiguous 11092 bytes,
//! 2881 instructions / 339 basic blocks / 43 callees / 4 callers / 1 parameter)
//! plus entry `read_bytes` 0x43c4f0+160B
//! ev_7215919d2bc144d2664ec3bb20f553e46df8ae8d96c85ebc4594fdfc66fcaaeb.
//! The full 11KB body is far too large for one prefix; this module ports the
//! largest coherent leading slice 0x43c4f0-0x43c571 and halts at the first
//! world effect, the `CALL 0x4cb710` at 0x43c572 (subject+0x70 method, one
//! zero argument). Everything from that call on (frame/physics/collision,
//! the 0x43c577 flag reads at +0x1dc/+0x19c and zero stores at +0x1c4/+0x1bc,
//! and the whole remaining ~10.7KB incl. the 0x43f035 guard-convergence tail)
//! is DEFERRED with explicit markers below and gets no function credit.
//!
//! Ported slice, in native order (thiscall, ECX = driver, stack `time: u32`):
//! 1. `MOV BYTE [subject+0xAC],0` — sole external write of the slice, routed
//!    through [`AiDriverTickBackend`]. The native code dereferences the +0x10
//!    word unconditionally, so a null subject would fault natively; the port
//!    treats a missing subject as an explicit host precondition and skips the
//!    backend call instead of faulting (documented divergence, pinned by test).
//! 2. Path-size snapshot into +0x64: native computes
//!    `([live+8]-[live+4])/0x70` with the 0x92492493 IMUL + SAR 6 + bias
//!    sequence (full signed division by 112 = `sizeof(S_car_node)`), yielding
//!    0 for the null/empty vector. Note the live pointers sit at +0x164/+0x168
//!    (4 bytes past the header's `path` offset 0x160); the port keeps no raw
//!    layout and stores `path.len()` as the dword instead. The store precedes
//!    all three guards, so early exits still publish the snapshot.
//! 3. Guards, each converging (unverified tail) at 0x43f035: snapshot == 0,
//!    then `next_node >= snapshot` (both unsigned compares), then a null
//!    subject re-test (unreachable after step 1 natively unless a callback
//!    nulled it; kept as defensive order fidelity).
//! 4. `time_accum (+0x21C) += time` with x86 wrapping `ADD` semantics. This is
//!    4 bytes before the header's `unknown_220` ms-time word, so the working
//!    name below is deliberately distinct from it.
//!
//! Name-collision note: `lhr_engine::driver_lifecycle::driver_tick` is the
//! LS3DF `I3D_driver::Tick` (RVA 0x15730, wrapping int add) and is NOT this
//! function. The symbol here carries the `ai_` qualifier so the two owners
//! can never be confused; the overlay entry must key on RVA 0x3c4f0.
//!
//! All member names except the evidenced `Tick`, `path` and `next_node` are
//! working names (NOT original). Unknown native fields acquire no invented
//! meanings; unrecovered bytes are simply absent from this owner.
//!
//! Precision policy: all arithmetic is integer (`u32` wrapping add, `usize`
//! length truncated to the native dword); no float, no host f64, no fused ops.
//! The tests in this module are hand-derived vectors authored without cargo
//! (no execution is claimed).

#![forbid(unsafe_code)]

/// `sizeof(S_car_node)` in bytes, evidenced by the native /112 magic divide
/// (IMUL 0x92492493, SAR 6, bias) over the live path-vector word pair.
pub const DRIVER_PATH_NODE_BYTES: usize = 0x70;

/// One path node. Content is unknown (mafia-re `S_car_node` members are
/// guesses except the layout size), so the element stays opaque; the prefix
/// only ever counts elements, never reads them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AiDriverPathNode([u8; DRIVER_PATH_NODE_BYTES]);

impl AiDriverPathNode {
    /// Supply an opaque node without imposing any member interpretation.
    pub const fn from_bytes(bytes: [u8; DRIVER_PATH_NODE_BYTES]) -> Self {
        Self(bytes)
    }

    /// Raw node bytes, e.g. for future differential harnesses.
    pub const fn as_bytes(&self) -> &[u8; DRIVER_PATH_NODE_BYTES] {
        &self.0
    }
}

/// Opaque identity of the driven subject (native +0x10 word; working name —
/// likely the driven car, NOT proven: the constructor binding was not
/// re-observed this session). The word is never a host address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AiDriverSubject {
    word: u32,
}

impl AiDriverSubject {
    /// Interpret a raw +0x10 word: zero is the native null, anything else is
    /// an opaque live identity.
    pub const fn from_word(word: u32) -> Option<Self> {
        if word == 0 {
            None
        } else {
            Some(Self { word })
        }
    }

    /// The opaque native identity word back.
    pub const fn word(self) -> u32 {
        self.word
    }
}

/// Typed driver-tick owner for the ported leading slice. One authoritative
/// owner holds the subject identity, the live path, the +0x64 snapshot, the
/// +0x170 cursor and the +0x21C accumulator; later slices extend this struct,
/// they do not fork it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AiDriverTickState {
    /// Native +0x10 subject pointer (working name, see [`AiDriverSubject`]).
    pub subject: Option<AiDriverSubject>,
    /// Native `path` vector (`C_driver.h:51`); live words observed at
    /// +0x164/+0x168, 4 bytes past the header offset.
    pub path: Vec<AiDriverPathNode>,
    /// Native +0x64 path-size snapshot dword (working name, NOT original).
    pub path_len_snapshot: u32,
    /// Native `next_node` +0x170 (`C_driver.h:52`).
    pub next_node: u32,
    /// Native +0x21C wrapping time accumulator (working name, NOT original;
    /// distinct from the header's `unknown_220` ms-time word at +0x220).
    pub time_accum: u32,
}

/// World-effect boundary for the slice. The only external write in
/// 0x43c4f0-0x43c571 is the subject flag clear; the `CALL 0x4cb710` halt and
/// everything after it have no backend here yet (DEFERRED, see
/// [`ai_driver_tick_prefix`]).
pub trait AiDriverTickBackend {
    /// Native `MOV BYTE [subject+0xAC],0` (working name; that byte's meaning
    /// is unknown). Runs first, before the snapshot store.
    fn clear_subject_byte(&mut self);
}

/// DEFERRED world effects at and after the 0x43c572 halt (no backend, no
/// credit): the `CALL 0x4cb710` subject+0x70 method itself (one zero
/// argument), the post-call flag reads (+0x1dc/+0x19c), the zero stores
/// (+0x1c4/+0x1bc), and the remaining ~10.7KB of steering/frame/collision
/// work including the 0x43f035 guard-convergence tail.
pub const AI_DRIVER_TICK_DEFERRED_FROM: u32 = 0x43c572;

// ---------------------------------------------------------------------------
// AI ghost plumbing (marker-only contract scope) plus the C_game::Tick AI
// dispatch stub. Pedestrian C_entity AI Tick itself stays DEFERRED.
// ---------------------------------------------------------------------------

use crate::human_actor::HumanDynCollId;
use crate::script_scheduler::ActorReferenceId;
use crate::using_object::{UsingObjectId, UsingObjects};

/// GAME 0x508150 (RVA 0x108150) `C_entity::AI` (mafia-re 113b5b6
/// game/ai/jp_ai_entity.cpp:170-174, header game/ai/jp_ai_entity.h:164):
/// the pedestrian AI tick. CONTRACT CEILING: no AI behavior is owned here;
/// the whole body stays DEFERRED.
pub const ENTITY_AI_RVA: u32 = 0x108150;
/// Pedestrian `C_entity::AI` Tick runs no owned behavior in this contract.
pub const ENTITY_AI_TICK_DEFERRED: bool = true;
/// GAME 0x5074d0 (RVA 0x1074d0) `C_entity::GameInit` (mafia-re 113b5b6
/// game/ai/jp_ai_entity.cpp:120-124): calls `C_human::GameInit` and empties
/// the staged `ghost_colls` via GAME 0x507b50. Body DEFERRED; the emptying
/// leaf is `human_actor::HumanState::empty_ghost_colls`.
pub const ENTITY_GAMEINIT_RVA: u32 = 0x1074d0;
/// GAME 0x531340 (RVA 0x131340) `ai_groups::Tick` (mafia-re 113b5b6
/// game/ai/jp_ai_groups.cpp:56-83), called from `C_game::Tick`
/// (game/mission/game.cpp:2061). Body DEFERRED; dispatched only.
pub const AI_GROUPS_TICK_RVA: u32 = 0x131340;
/// GAME 0x5325a0 (RVA 0x1325a0) `ai_follow_manager::Update` (mafia-re 113b5b6
/// game/ai/jp_ai_groups.cpp:120-335), called from `C_game::Tick`
/// (game/mission/game.cpp:2062). Body DEFERRED; dispatched only.
pub const AI_FOLLOW_UPDATE_RVA: u32 = 0x1325a0;
/// GAME 0x5350b0 (RVA 0x1350b0) `ai_fight_manager::Tick` (mafia-re 113b5b6
/// game/ai/jp_ai_groups.cpp:410-836), called from `C_game::Tick`
/// (game/mission/game.cpp:2063). Body DEFERRED; dispatched only.
pub const AI_FIGHT_TICK_RVA: u32 = 0x1350b0;

/// One `ai_ghost_actor` item of `C_entity::ai_ghost` @0x1268 (mafia-re 113b5b6
/// game/actors/C_human.h:970-973: an actor, its collision, a time and a
/// radius, 0x24-byte vector first per game/ai/jp_ai_entity.h:284).
/// Working names and widths (NOT original): the actor rides the typed owner
/// handle, the collision rides the opaque dynamic-coll identity (never a host
/// pointer), the time word is an opaque `u32` (units unproven) and the radius
/// is the evidenced `f32` sweep radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AiGhostEntry {
    pub actor: Option<ActorReferenceId>,
    pub collision: HumanDynCollId,
    pub time: u32,
    pub radius: f32,
}

impl AiGhostEntry {
    /// Stage one ghost item without running any AI behavior.
    pub const fn from_parts(
        actor: Option<ActorReferenceId>,
        collision: HumanDynCollId,
        time: u32,
        radius: f32,
    ) -> Self {
        Self {
            actor,
            collision,
            time,
            radius,
        }
    }
}

/// Marker-only owner of the `C_entity::ai_ghost` @0x1268 vector (mafia-re
/// 113b5b6 game/ai/jp_ai_entity.h:284, described at
/// game/actors/C_human.h:970-973). Staging only: the pedestrian Tick refresh
/// (GAME 0x508150) stays DEFERRED, and publication into
/// `C_human::ghost_colls` @0x698 rides [`AiGhostStore::ghost_coll_snapshot`]
/// for the GAME 0x52f920 push leaf. Clearing rides
/// [`AiGhostStore::clear_for_game_init`] for the GAME 0x507b50 empty leaf.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AiGhostStore {
    items: Vec<AiGhostEntry>,
}

impl AiGhostStore {
    /// Stage an empty ghost vector (constructor state).
    pub fn new() -> Self {
        Self { items: Vec::new() }
    }

    /// Staged ghost items in push order.
    pub fn items(&self) -> &[AiGhostEntry] {
        &self.items
    }

    /// Number of staged ghosts.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether no ghost is staged.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// GAME 0x52f920 (RVA 0x12f920) staging leaf: remember one ghost item;
    /// the caller publishes `entry.collision` through
    /// `human_actor::HumanState::push_ghost_coll` into `ghost_colls` @0x698.
    pub fn push(&mut self, entry: AiGhostEntry) {
        self.items.push(entry);
    }

    /// GAME 0x507b50 (RVA 0x107b50) empty leaf for the `GameInit` lifecycle
    /// (called from `C_entity::GameInit`, GAME 0x5074d0): drops the staged
    /// ghosts. The caller also empties `HumanState::ghost_colls` so both
    /// sides of the lifecycle stay empty together.
    pub fn clear_for_game_init(&mut self) {
        self.items.clear();
    }

    /// Collisions to publish into `C_human::ghost_colls` @0x698, in the
    /// staged push order (one entry per ghost item).
    pub fn ghost_coll_snapshot(&self) -> Vec<HumanDynCollId> {
        self.items.iter().map(|item| item.collision).collect()
    }
}

// ---------------------------------------------------------------------------
// C_entity small accessors plus ai_groups/ai_action small state owners.
// The header-inline accessors below survive as out-of-line copies in the
// 0x460a50 block (docs/game-files.md); each entry cites its header
// definition. All arithmetic is integer; flags are plain `u32` bit ops.
// ---------------------------------------------------------------------------

/// Added-state base stripped at most once by `C_entity::GetAIState` (mafia-re
/// game/ai/jp_ai_entity.h:131-134 at pin fe7e746).
pub const ENTITY_STATE_10000: u32 = 10000;
/// Locked-substate marker stripped in a loop by `C_entity::GetAIState`
/// (mafia-re game/ai/jp_ai_entity.h:131-134 at pin fe7e746).
pub const ENTITY_STATE_666: u32 = 666;
/// `C_entity::ai_flags` no-return-from-panic bit (mafia-re
/// game/ai/jp_ai_entity.h:121-129 at pin fe7e746).
pub const ENTITYF_NORETURNFROMPANIC: u32 = 0x1;
/// `C_entity::ai_flags` no-state-switch bit (mafia-re
/// game/ai/jp_ai_entity.h:121-129 at pin fe7e746).
pub const ENTITYF_NOSTATESWITCH: u32 = 0x2;
/// GAME 0x47ba20 (RVA 0x7ba20) `ai_logs::Clear` (mafia-re
/// game/ai/jp_ai_entity.h:112-118 at pin fe7e746).
pub const AI_LOGS_CLEAR_RVA: u32 = 0x7ba20;
/// GAME 0x47ba50 (RVA 0x7ba50) `C_entity::GetVisLogs` (mafia-re
/// game/ai/jp_ai_entity.h:216-220 at pin fe7e746).
pub const ENTITY_GET_VIS_LOGS_RVA: u32 = 0x7ba50;
/// GAME 0x47ba60 (RVA 0x7ba60) `C_entity::GetSensors` (mafia-re
/// game/ai/jp_ai_entity.h:221-225 at pin fe7e746).
pub const ENTITY_GET_SENSORS_RVA: u32 = 0x7ba60;
/// GAME 0x47ba70 (RVA 0x7ba70) `C_entity::GetLogs` (mafia-re
/// game/ai/jp_ai_entity.h:226-230 at pin fe7e746).
pub const ENTITY_GET_LOGS_RVA: u32 = 0x7ba70;
/// GAME 0x47ba80 (RVA 0x7ba80) `C_entity::GetAIState` (mafia-re
/// game/ai/jp_ai_entity.h:231-242 at pin fe7e746).
pub const ENTITY_GET_AI_STATE_RVA: u32 = 0x7ba80;
/// GAME 0x47bac0 (RVA 0x7bac0) `C_entity::ReturnFromPanic` (mafia-re
/// game/ai/jp_ai_entity.h:243-251 at pin fe7e746).
pub const ENTITY_RETURN_FROM_PANIC_RVA: u32 = 0x7bac0;
/// GAME 0x47baf0 (RVA 0x7baf0) `C_entity::SetNoStateSwitch` (mafia-re
/// game/ai/jp_ai_entity.h:252-259 at pin fe7e746).
pub const ENTITY_SET_NO_STATE_SWITCH_RVA: u32 = 0x7baf0;
/// `C_entity::DelUsingObject` entry, GAME RVA 0x7bb20 (VA 0x47bb20; mafia-re
/// game/ai/jp_ai_entity.h:260-265 at pin fe7e746; `FUNCTION: GAME` code in
/// Game.exe, not a data offset and not another binary).
pub const ENTITY_DEL_USING_OBJECT_ENTRY: u32 = 0x47bb20;
/// GAME 0x47b870 (RVA 0x7b870) `ai_groups::AddFreeActor` (mafia-re
/// game/ai/jp_ai_groups.h:90-96 at pin fe7e746).
pub const AI_GROUPS_ADD_FREE_ACTOR_RVA: u32 = 0x7b870;
/// `ai_action_manager::GetBaseJob` entry, GAME RVA 0x127600 (VA 0x527600;
/// mafia-re game/ai/jp_ai_entity.cpp:48-53 at pin fe7e746; `STUB: GAME` code
/// in Game.exe, not a data offset and not another binary).
pub const AI_ACTION_GET_BASE_JOB_ENTRY: u32 = 0x527600;
/// `ai_group::GetCarFactor` entry, GAME RVA 0x130a70 (VA 0x530a70; mafia-re
/// game/ai/jp_ai_groups.cpp:844-849 at pin fe7e746; `STUB: GAME` code in
/// Game.exe, not a data offset and not another binary).
pub const AI_GROUP_GET_CAR_FACTOR_ENTRY: u32 = 0x530a70;

/// Reached-effect boundary for entity/group calls whose owners stay outside
/// this contract. Each `Err` names the original Game.exe entry it stands in
/// for; no destructive effect is replayed automatically.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AiEntityError {
    Unsupported { entry: u32 },
}

/// One remembered character of `ai_logs` (mafia-re
/// game/ai/jp_ai_entity.h:87-98 at pin fe7e746): only the two game-time words
/// the fights' `Tick` reads are carried (seen 0x24, shot 0x34); the remaining
/// bytes stay out of this contract. Working names, offsets evidenced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AiCharacterLog {
    pub seen_time: u32,
    pub shot_time: u32,
}

impl AiCharacterLog {
    /// Stage one remembered-character entry without running any AI behavior.
    /// Working-name constructor, NOT original.
    pub const fn from_parts(seen_time: u32, shot_time: u32) -> Self {
        Self {
            seen_time,
            shot_time,
        }
    }
}

/// Typed owner of the `ai_logs::logs` vector (mafia-re
/// game/ai/jp_ai_entity.h:100-119 at pin fe7e746). Staging only: the log
/// refresh itself stays deferred.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AiLogsState {
    entries: Vec<AiCharacterLog>,
}

impl AiLogsState {
    /// Stage an empty log vector (constructor state).
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Stage entries without running any AI behavior. Working-name staging
    /// constructor, NOT original.
    pub fn from_parts(entries: Vec<AiCharacterLog>) -> Self {
        Self { entries }
    }

    /// Staged log entries in push order.
    pub fn entries(&self) -> &[AiCharacterLog] {
        &self.entries
    }

    /// Number of staged log entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether no log entry is staged.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// GAME RVA 0x7ba20 (VA 0x47ba20) `ai_logs::Clear` (mafia-re
    /// game/ai/jp_ai_entity.h:112-118 at pin fe7e746; `FUNCTION: GAME` code in
    /// Game.exe, not a data offset and not another binary; the out-of-line
    /// copy lives in the 0x460a50 block): drops the staged log entries.
    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

/// Marker for `ai_vis_logs` (mafia-re game/ai/jp_ai_entity.h:62-72 at pin
/// fe7e746): `Init` clears its eight entries and keeps its owner, but the
/// entry layout is unknown, so this carries no behavior. Working name, NOT
/// original.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AiVisLogsMarker;

/// Marker for `ai_sensors` (mafia-re game/ai/jp_ai_entity.h:74-85 at pin
/// fe7e746): same staging-limit rationale as [`AiVisLogsMarker`]. Working
/// name, NOT original.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AiSensorsMarker;

/// Typed owner of the `C_entity` AI slice read by the small accessors
/// (mafia-re game/ai/jp_ai_entity.h:267-283 at pin fe7e746: `vis_logs` @0xb04,
/// `sensors` @0xbb4, `logs` @0xe88, `ai_state` @0xf40, `ai_flags` @0xf50).
/// One authoritative owner; later slices extend this struct, they do not fork
/// it. Member names are working names (NOT original) except where the header
/// evidences them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EntityAiState {
    vis_logs: AiVisLogsMarker,
    sensors: AiSensorsMarker,
    logs: AiLogsState,
    ai_state: u32,
    ai_flags: u32,
}

impl EntityAiState {
    /// Stage the constructor AI slice: empty logs, zero state and flags.
    pub fn new() -> Self {
        Self::default()
    }

    /// GAME RVA 0x7ba50 (VA 0x47ba50) `C_entity::GetVisLogs` (mafia-re
    /// game/ai/jp_ai_entity.h:216-220 at pin fe7e746; `FUNCTION: GAME` code in
    /// Game.exe, not a data offset and not another binary; the out-of-line
    /// copy lives in the 0x460a50 block): returns the staged vis-logs part.
    pub fn get_vis_logs(&self) -> &AiVisLogsMarker {
        &self.vis_logs
    }

    /// GAME RVA 0x7ba60 (VA 0x47ba60) `C_entity::GetSensors` (mafia-re
    /// game/ai/jp_ai_entity.h:221-225 at pin fe7e746; `FUNCTION: GAME` code in
    /// Game.exe, not a data offset and not another binary; the out-of-line
    /// copy lives in the 0x460a50 block): returns the staged sensors part.
    pub fn get_sensors(&self) -> &AiSensorsMarker {
        &self.sensors
    }

    /// GAME RVA 0x7ba70 (VA 0x47ba70) `C_entity::GetLogs` (mafia-re
    /// game/ai/jp_ai_entity.h:226-230 at pin fe7e746; `FUNCTION: GAME` code in
    /// Game.exe, not a data offset and not another binary; the out-of-line
    /// copy lives in the 0x460a50 block): returns the staged logs part.
    pub fn get_logs(&self) -> &AiLogsState {
        &self.logs
    }

    /// Mutable half of [`EntityAiState::get_logs`]: the original returns a
    /// non-const `ai_logs *`, so mutation runs through this accessor. Same
    /// entry (GAME RVA 0x7ba70, VA 0x47ba70).
    pub fn get_logs_mut(&mut self) -> &mut AiLogsState {
        &mut self.logs
    }

    /// GAME RVA 0x7ba80 (VA 0x47ba80) `C_entity::GetAIState` (mafia-re
    /// game/ai/jp_ai_entity.h:231-242 at pin fe7e746; `FUNCTION: GAME` code in
    /// Game.exe, not a data offset and not another binary; the out-of-line
    /// copy lives in the 0x460a50 block): the state without the added
    /// `ENTITY_STATE_*` markers. Subtracts 10000 at most once, then 666 in a
    /// loop (the original counts the loop by division; the loop is exact here
    /// for all `u32` inputs). Pure `u32` arithmetic, no float.
    pub fn get_ai_state(&self) -> u32 {
        let mut state = self.ai_state;
        if state >= ENTITY_STATE_10000 {
            state -= ENTITY_STATE_10000;
        }
        while state >= ENTITY_STATE_666 {
            state -= ENTITY_STATE_666;
        }
        state
    }

    /// Reads the raw `ai_flags` word. Working-name accessor, NOT original;
    /// the original reads the word inline at its call sites.
    pub fn ai_flags(&self) -> u32 {
        self.ai_flags
    }

    /// GAME RVA 0x7bac0 (VA 0x47bac0) `C_entity::ReturnFromPanic` (mafia-re
    /// game/ai/jp_ai_entity.h:243-251 at pin fe7e746; `FUNCTION: GAME` code in
    /// Game.exe, not a data offset and not another binary; the out-of-line
    /// copy lives in the 0x460a50 block): a set parameter clears
    /// `ENTITYF_NORETURNFROMPANIC`, an unset one sets it. Neighbor bits are
    /// preserved.
    pub fn return_from_panic(&mut self, on: bool) {
        if on {
            self.ai_flags &= !ENTITYF_NORETURNFROMPANIC;
        } else {
            self.ai_flags |= ENTITYF_NORETURNFROMPANIC;
        }
    }

    /// GAME RVA 0x7baf0 (VA 0x47baf0) `C_entity::SetNoStateSwitch` (mafia-re
    /// game/ai/jp_ai_entity.h:252-259 at pin fe7e746; `FUNCTION: GAME` code in
    /// Game.exe, not a data offset and not another binary; the out-of-line
    /// copy lives in the 0x460a50 block): a set parameter sets
    /// `ENTITYF_NOSTATESWITCH`, an unset one clears it. Neighbor bits are
    /// preserved.
    pub fn set_no_state_switch(&mut self, on: bool) {
        if on {
            self.ai_flags |= ENTITYF_NOSTATESWITCH;
        } else {
            self.ai_flags &= !ENTITYF_NOSTATESWITCH;
        }
    }
}

/// Original `C_entity::DelUsingObject`, GAME RVA 0x7bb20 (VA 0x47bb20;
/// mafia-re c894500 `game/ai/jp_ai_entity.h:1979-1983`): removes the entity's
/// embedded action-button object (`UsingObjectId::Entity(actor)`) from
/// `C_game::using_object` via `C_using_object::DelObject`. Returns whether the
/// entity's using object was listed, or an explicit error if the entry carries
/// `USINGF_FRAME`/`USINGF_DELETE`.
pub fn del_using_object_entity(
    actor: ActorReferenceId,
    using_objects: &mut UsingObjects,
) -> Result<bool, String> {
    using_objects.del_object(UsingObjectId::Entity(actor))
}

/// Typed owner of the `ai_groups::free_actors` vector (mafia-re
/// game/ai/jp_ai_groups.h:64-73 at pin fe7e746). Staging only: the `Tick`
/// disposal scan stays deferred.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AiFreeActorStore {
    actors: Vec<ActorReferenceId>,
}

impl AiFreeActorStore {
    /// Stage an empty free-actor vector (constructor state).
    pub fn new() -> Self {
        Self { actors: Vec::new() }
    }

    /// Staged free actors in push order.
    pub fn actors(&self) -> &[ActorReferenceId] {
        &self.actors
    }

    /// Number of staged free actors.
    pub fn len(&self) -> usize {
        self.actors.len()
    }

    /// Whether no free actor is staged.
    pub fn is_empty(&self) -> bool {
        self.actors.is_empty()
    }

    /// GAME RVA 0x7b870 (VA 0x47b870) `ai_groups::AddFreeActor` (mafia-re
    /// game/ai/jp_ai_groups.h:90-96 at pin fe7e746; `FUNCTION: GAME` code in
    /// Game.exe, not a data offset and not another binary; the out-of-line
    /// copy lives in the 0x460a50 block): remembers one released actor. The
    /// inline copy's `push_back` insert is inlined here in the same order.
    pub fn add_free_actor(&mut self, actor: ActorReferenceId) {
        self.actors.push(actor);
    }

    /// The `free_actors.erase(begin, end)` that `ai_groups::Init` (GAME
    /// 0x531130, copy loop 0x531187-0x531195) inlines: drops the borrowed
    /// identities without touching the actors.
    pub fn clear_for_init(&mut self) {
        self.actors.clear();
    }
}

/// One `ai_action` job of an entity (mafia-re game/ai/jp_ai_entity.h:31-43 at
/// pin fe7e746): only the `type` and `parent_id` (0xc) words the base-job
/// walk reads are carried. Working names for the struct, offsets evidenced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AiActionEntry {
    pub action_type: i32,
    pub parent_id: i32,
}

impl AiActionEntry {
    /// Stage one job entry without running any AI behavior. Working-name
    /// constructor, NOT original.
    pub const fn new(action_type: i32, parent_id: i32) -> Self {
        Self {
            action_type,
            parent_id,
        }
    }
}

/// Typed owner of the `ai_action_manager::jobs` vector (mafia-re
/// game/ai/jp_ai_entity.h:45-60 at pin fe7e746). The `idles`/`modifiers`
/// vectors stay out of this contract: `GetBaseJob` walks `jobs` from the
/// last, and whether it consults the others is unproven.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AiActionManager {
    jobs: Vec<AiActionEntry>,
}

impl AiActionManager {
    /// Stage an empty job vector (constructor state).
    pub fn new() -> Self {
        Self { jobs: Vec::new() }
    }

    /// Stage jobs without running any AI behavior. Working-name staging
    /// constructor, NOT original.
    pub fn from_parts(jobs: Vec<AiActionEntry>) -> Self {
        Self { jobs }
    }

    /// Number of staged jobs.
    pub fn len(&self) -> usize {
        self.jobs.len()
    }

    /// Whether no job is staged.
    pub fn is_empty(&self) -> bool {
        self.jobs.is_empty()
    }

    /// GAME RVA 0x127600 (VA 0x527600) `ai_action_manager::GetBaseJob`
    /// (mafia-re game/ai/jp_ai_entity.cpp:48-53 and
    /// game/ai/jp_ai_entity.h:55-59 at pin fe7e746; `STUB: GAME` code in
    /// Game.exe, not a data offset and not another binary): the kept body only
    /// logs and returns NULL, but the header-evidenced contract is the last
    /// job whose `parent_id` is 0, `None` for none. The port implements that
    /// contract over the staged `jobs` from the last; `idles`/`modifiers`
    /// stay out of scope.
    pub fn get_base_job(&self) -> Option<&AiActionEntry> {
        self.jobs.iter().rev().find(|job| job.parent_id == 0)
    }
}

/// Opaque identity of a `C_car` in an `ai_group` car list. The native word is
/// a pointer; the port never dereferences it. Working name, NOT original.
pub type AiGroupCarId = u64;

/// Typed owner of an `ai_group`'s car list and factor list (mafia-re
/// game/ai/jp_ai_groups.h:50-54 at pin fe7e746: `cars` @0x40 and
/// `car_factors` @0x50). Staging only.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AiGroupCars {
    cars: Vec<AiGroupCarId>,
    factors: Vec<f32>,
}

impl AiGroupCars {
    /// Stage empty car/factor lists (constructor state).
    pub fn new() -> Self {
        Self {
            cars: Vec::new(),
            factors: Vec::new(),
        }
    }

    /// Stage car/factor lists without running any AI behavior. Working-name
    /// staging constructor, NOT original.
    pub fn from_parts(cars: Vec<AiGroupCarId>, factors: Vec<f32>) -> Self {
        Self { cars, factors }
    }

    /// Number of staged cars.
    pub fn len(&self) -> usize {
        self.cars.len()
    }

    /// Whether no car is staged.
    pub fn is_empty(&self) -> bool {
        self.cars.is_empty()
    }

    /// GAME RVA 0x130a70 (VA 0x530a70) `ai_group::GetCarFactor` (mafia-re
    /// c894500 `game/ai/jp_ai_groups.cpp:136-145` and
    /// `game/ai/jp_ai_groups.h:66`): returns `car_factors[i]` at the index `i`
    /// where `cars[i] == car && i < car_factors.len()`, or `1.0` otherwise.
    /// Bit-exact `f32` copy; no arithmetic, no fused ops.
    pub fn get_car_factor(&self, car: AiGroupCarId) -> f32 {
        for (i, &candidate) in self.cars.iter().enumerate() {
            if candidate == car && i < self.factors.len() {
                return self.factors[i];
            }
        }
        1.0
    }
}

/// Owned dispatch boundary for the `C_game::Tick` AI slice (mafia-re 113b5b6
/// game/mission/game.cpp:2061-2063). Each arm runs exactly one deferred
/// manager body; no AI behavior is owned here.
pub trait AiManagerTickBackend {
    /// `ai_groups::Tick` (GAME 0x531340). Body DEFERRED.
    fn tick_groups(&mut self);
    /// `ai_follow_manager::Update` (GAME 0x5325a0). Body DEFERRED.
    fn update_follow(&mut self);
    /// `ai_fight_manager::Tick` (GAME 0x5350b0). Body DEFERRED.
    fn tick_fight(&mut self);
}

/// `C_game::Tick` AI dispatch stub (mafia-re 113b5b6
/// game/mission/game.cpp:2061-2063), in the original's order: groups, then
/// follow, then fight. Owned dispatch only; every arm body stays DEFERRED
/// behind [`AiManagerTickBackend`] and is never replayed automatically.
pub fn ai_manager_tick_dispatch(backend: &mut impl AiManagerTickBackend) {
    backend.tick_groups();
    backend.update_follow();
    backend.tick_fight();
}

/// `C_driver::Tick` leading prefix, native bytes 0x43c4f0-0x43c571.
///
/// Effect order matches the entry decode: subject-byte clear (via backend,
/// skipped only for the null subject that would fault natively), path-size
/// snapshot store, the three unsigned guards (empty path, cursor past end,
/// null subject), then the wrapping time accumulation. Any guard halts the
/// tick with the snapshot already published and no accumulation. The halt at
/// [`AI_DRIVER_TICK_DEFERRED_FROM`] is a plain return here; the deferred call
/// is never replayed automatically.
pub fn ai_driver_tick_prefix(
    state: &mut AiDriverTickState,
    time: u32,
    backend: &mut impl AiDriverTickBackend,
) {
    if state.subject.is_some() {
        backend.clear_subject_byte();
    }
    // Native dword store of the element count (byte-size/112 for 0x70-byte
    // nodes); path lengths fit u32 in practice, so the `as` cast is exact
    // for all inhabitable states.
    let snapshot = state.path.len() as u32;
    state.path_len_snapshot = snapshot;
    if snapshot == 0 {
        return;
    }
    if state.next_node >= snapshot {
        return;
    }
    if state.subject.is_none() {
        return;
    }
    state.time_accum = state.time_accum.wrapping_add(time);
}

// ---------------------------------------------------------------------------
// Full `C_driver::Tick` port (GAME RVA 0x3c4f0 / VA 0x43c4f0, mafia-re
// c894500 `game/ai/C_driver.h:20-267` and `game/ai/C_driver.cpp:151-739`).
// ---------------------------------------------------------------------------

/// `C_driver::state` bits (`C_driver.h:21-43`).
pub const DRIVER_STATE_REVERSING: u32 = 0x1;
pub const DRIVER_STATE_LANE_CHANGE: u32 = 0x2;
pub const DRIVER_STATE_SKIP_NODE: u32 = 0x4;
pub const DRIVER_STATE_PARKING: u32 = 0x8;
pub const DRIVER_STATE_REVERSE_TO_NODE: u32 = 0x10;
pub const DRIVER_STATE_SIGNAL_LEFT: u32 = 0x100;
pub const DRIVER_STATE_SIGNAL_RIGHT: u32 = 0x200;
pub const DRIVER_STATE_CROSSING_PASSED: u32 = 0x10000;
pub const DRIVER_STATE_BLOCKED: u32 = 0x4000_0000;
pub const DRIVER_STATE_ONCOMING: u32 = 0x8000_0000;

/// `C_driver::traffic_orders` and `C_driver::flags` bits (`C_driver.h:47-52`).
pub const DRIVER_ORDER_FORCE_LANE_CHANGE: i32 = 0x1;
pub const DRIVER_ORDER_PARK: i32 = 0x2;
pub const DRIVER_FLAGS_PARK_BLOCKED: u32 = 0x1;
pub const DRIVER_FLAGS_PARKED: u32 = 0x2;
pub const DRIVER_FLAGS_CHASED_IN_WAY: u32 = 0x1000;
pub const DRIVER_FLAGS_INSERTED_NODE: u32 = 0x1000_0000;

/// `C_driver::mode` (`C_driver.h:55-57`).
pub const DRIVER_MODE_TRAFFIC: i32 = 0;
pub const DRIVER_MODE_CHASE: i32 = 1;
pub const DRIVER_MODE_RACE: i32 = 2;

/// `C_driver::signals` bits (`C_driver.h:84-88`).
pub const DRIVER_SIGNAL_LEFT: u32 = 0x1;
pub const DRIVER_SIGNAL_RIGHT: u32 = 0x2;
pub const DRIVER_SIGNAL_BRAKE: u32 = 0x100;
pub const DRIVER_SIGNAL_FLASH: u32 = 0x100_0000;
pub const DRIVER_SIGNAL_HORN: u32 = 0x200_0000;

/// `NEARNODE_FLAG` (`game/ai/road_web.h:111`).
pub const DRIVER_NEARNODE_FLAG: u16 = 0x8000;

/// `SEMAPHORE_*` colors (`game/mission/game.h:48-50`) and the 10-phase table
/// (`GLOBAL: GAME 0x623bbc`, `C_driver.cpp:153-157`).
pub const DRIVER_SEMAPHORE_RED: i32 = 1;
pub const DRIVER_SEMAPHORE_ORANGE: i32 = 2;
pub const DRIVER_SEMAPHORE_GREEN: i32 = 4;
pub const DRIVER_SEMAPHORE_COLORS: [i32; 10] = [
    DRIVER_SEMAPHORE_RED,
    DRIVER_SEMAPHORE_RED,
    DRIVER_SEMAPHORE_RED,
    DRIVER_SEMAPHORE_RED,
    DRIVER_SEMAPHORE_RED,
    DRIVER_SEMAPHORE_GREEN,
    DRIVER_SEMAPHORE_GREEN,
    DRIVER_SEMAPHORE_GREEN,
    DRIVER_SEMAPHORE_GREEN,
    DRIVER_SEMAPHORE_ORANGE,
];

/// `S_DRIVER_FLASH_LIGHTS` (`C_driver.h:67-73`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DriverFlashLights {
    pub on: [u16; 6],
    pub off: [u16; 6],
    pub count: u16,
    pub limit: u16,
}

/// `S_DRIVER_FLASH_HORN` (`C_driver.h:75-81`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DriverFlashHorn {
    pub on: [u16; 4],
    pub off: [u16; 4],
    pub count: u16,
    pub limit: u16,
}

/// Typed `S_car_node` (`C_driver.h:94-123`) used by full `C_driver::Tick`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AiDriverNode {
    pub pos: [[f32; 3]; 4],
    pub distance: [f32; 4],
    pub lane: [u8; 4],
    pub cur_lane: u8,
    pub num_lanes: u8,
    pub num_type2: u8,
    pub speed: f32,
    pub reach_radius: f32,
    pub turn_radius: f32,
    pub priority: bool,
    pub straight_count: Option<u8>,
    pub turn_count: Option<u8>,
    pub road_node: u16,
    pub semaphore_phase: Option<usize>,
    pub fixed: bool,
}

impl Default for AiDriverNode {
    fn default() -> Self {
        Self {
            pos: [[0.0; 3]; 4],
            distance: [0.0; 4],
            lane: [0; 4],
            cur_lane: 0,
            num_lanes: 0,
            num_type2: 0,
            speed: 0.0,
            reach_radius: 0.0,
            turn_radius: 0.0,
            priority: false,
            straight_count: None,
            turn_count: None,
            road_node: 0,
            semaphore_phase: None,
            fixed: false,
        }
    }
}

impl AiDriverNode {
    /// Active lane position `pos[cur_lane]` (bounds-safe fallback to lane 0).
    pub fn active_pos(&self) -> [f32; 3] {
        let lane = usize::from(self.cur_lane).min(3);
        self.pos[lane]
    }

    /// Active lane distance `distance[cur_lane]` (bounds-safe fallback to lane 0).
    pub fn active_distance(&self) -> f32 {
        let lane = usize::from(self.cur_lane).min(3);
        self.distance[lane]
    }
}

/// Full typed `C_driver` state read and mutated by `C_driver::Tick`
/// (`game/ai/C_driver.h:129-242`).
#[derive(Clone, Debug, PartialEq)]
pub struct AiDriverFullState {
    pub car: Option<AiDriverSubject>,
    pub front_probe: [f32; 3],
    pub probe_radius: f32,
    pub node_distance: f32,
    pub brake_distance: f32,
    pub num_nodes: u32,
    pub target_pos: [f32; 3],
    pub inserted_node: u32,
    pub power_coeff: f32,
    pub hidden_power_coeff: f32,
    pub power_factor: f32,
    pub to_target: [f32; 3],
    pub forward: [f32; 3],
    pub side: [f32; 3],
    pub up: [f32; 3],
    pub car_pos: [f32; 3],
    pub steer_dir: [f32; 3],
    pub brake: f32,
    pub grip: f32,
    pub throttle: f32,
    pub brake_node: i32,
    pub lights_flash: DriverFlashLights,
    pub horn_flash: DriverFlashHorn,
    pub path: Vec<AiDriverNode>,
    pub next_node: u32,
    pub prev_node: i32,
    pub speed_limit: f32,
    pub state: u32,
    pub blocking_car_is_player: bool,
    pub tolerance_node: i32,
    pub max_speed: f32,
    pub car_axis: i32,
    pub traffic_orders: i32,
    pub flags: u32,
    pub steer: f32,
    pub signals: u32,
    pub flash_time: u32,
    pub flash_index: u16,
    pub horn_time: u32,
    pub horn_index: u16,
    pub ignored_target_word: u32,
    pub ignored_chased_word: u32,
    pub mode: i32,
    pub clear_time: u32,
    pub brake_path: f32,
    pub follow_path: bool,
    pub end_speed: f32,
    pub drive_time: i32,
    pub moving_time: u32,
    pub stop_node: i32,
}

impl Default for AiDriverFullState {
    fn default() -> Self {
        Self::new()
    }
}

impl AiDriverFullState {
    /// Constructor defaults matching `C_driver::C_driver` (`C_driver.cpp:20-57`).
    pub fn new() -> Self {
        Self {
            car: None,
            front_probe: [0.0; 3],
            probe_radius: 0.5,
            node_distance: 0.0,
            brake_distance: 0.0,
            num_nodes: 0,
            target_pos: [0.0; 3],
            inserted_node: 0,
            power_coeff: 1.0,
            hidden_power_coeff: 1.0,
            power_factor: 1.0,
            to_target: [0.0; 3],
            forward: [0.0, 0.0, 1.0],
            side: [1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            car_pos: [0.0; 3],
            steer_dir: [0.0; 3],
            brake: 0.0,
            grip: 10000.0,
            throttle: 1.0,
            brake_node: 0,
            lights_flash: DriverFlashLights::default(),
            horn_flash: DriverFlashHorn::default(),
            path: Vec::new(),
            next_node: 0,
            prev_node: 0,
            speed_limit: 17.0,
            state: 0,
            blocking_car_is_player: false,
            tolerance_node: 0,
            max_speed: 0.0,
            car_axis: 0,
            traffic_orders: 0,
            flags: 0,
            steer: 0.0,
            signals: 0,
            flash_time: 0,
            flash_index: 0,
            horn_time: 0,
            horn_index: 0,
            ignored_target_word: 0,
            ignored_chased_word: 0,
            mode: DRIVER_MODE_TRAFFIC,
            clear_time: 2000,
            brake_path: 0.0,
            follow_path: true,
            end_speed: 0.0,
            drive_time: 1,
            moving_time: 0,
            stop_node: -1,
        }
    }
}

/// Snapshot of the driven `C_car` fields queried by `C_driver::Tick`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AiDriverCarSnapshot {
    pub mass: f32,
    pub speed: f32,
    pub gear: i32,
    pub steer: f32,
    pub steer_max: f32,
    pub vehicle_size: [f32; 3],
    pub rendered: bool,
    pub hit_rear_static: bool,
    pub hit_rear: bool,
    pub hit_front_static: bool,
    pub hit_front: bool,
    pub usable_flags4: bool,
    pub ai_pos: [f32; 3],
    pub vehicle_pos_y: f32,
    pub world_pos_y: f32,
    pub front_probe_world: [f32; 3],
}

impl Default for AiDriverCarSnapshot {
    fn default() -> Self {
        Self {
            mass: 1000.0,
            speed: 0.0,
            gear: 1,
            steer: 0.0,
            steer_max: 0.5,
            vehicle_size: [2.0, 1.5, 4.0],
            rendered: true,
            hit_rear_static: false,
            hit_rear: false,
            hit_front_static: false,
            hit_front: false,
            usable_flags4: true,
            ai_pos: [0.0; 3],
            vehicle_pos_y: 0.0,
            world_pos_y: 0.0,
            front_probe_world: [0.0; 3],
        }
    }
}

/// World/car/sub-helper boundary for full `C_driver::Tick`
/// (`game/ai/C_driver.cpp:163-739`).
pub trait AiDriverFullBackend {
    fn car_snapshot(&self) -> AiDriverCarSnapshot;
    fn car_set_steer_to_point(&mut self, value: bool);
    fn car_set_handbrake(&mut self, value: bool);
    fn car_set_auto_gearing(&mut self, value: bool);
    fn car_set_gear(&mut self, gear: i32);
    fn car_set_engine_on(&mut self, on: bool, instant: bool);
    fn car_set_indicator_auto(&mut self, value: bool);
    fn car_set_light_r(&mut self, value: bool);
    fn car_set_light_l(&mut self, value: bool);
    fn car_set_indicator_l(&mut self, value: bool);
    fn car_set_brake_light_auto(&mut self, value: bool);
    fn car_set_light(&mut self, value: bool);
    fn car_set_horn(&mut self, value: bool);
    fn car_set_analog_inputs(&mut self, a: bool, b: bool, c: bool, d: bool);
    fn car_set_speed_limit(&mut self, limit: f32);
    fn car_set_steering_linearity(&mut self, value: f32);
    fn car_set_power(&mut self, power: f32, auto: bool);
    fn car_set_brake(&mut self, brake: f32);
    fn car_set_steer(&mut self, steer: f32);
    fn car_set_grip_bonus(&mut self, bonus: f32);
    fn car_set_driver_power_coeff(&mut self, coeff: f32);
    fn car_set_traction_control(&mut self, gear: i32, stability: bool);

    // Sub-methods of `C_driver` invoked by `Tick`.
    fn fill_start_values(&mut self, driver: &mut AiDriverFullState, time: u32, first: bool);
    fn optimize_next_checkpoints(&mut self, driver: &mut AiDriverFullState);
    fn nevim_jak_to_nazvat(&mut self, driver: &mut AiDriverFullState);
    fn tak_na_cem_to_ubrzdim(&mut self, driver: &mut AiDriverFullState);
    fn last_route_in_brake_path_plus_tolerance(
        &mut self,
        driver: &mut AiDriverFullState,
        tolerance: f32,
    );
    fn min_s_old(&mut self, driver: &mut AiDriverFullState, dt_sec: f32);
    fn last_route_in_brake_path(&mut self, driver: &mut AiDriverFullState) -> f32;
    fn min_v(&mut self, driver: &mut AiDriverFullState);
    fn path_correction(&mut self, driver: &mut AiDriverFullState);
    fn prejezd_z_pruhu_do_pruhu_a_parkovani(&mut self, driver: &mut AiDriverFullState);
    fn predvidaci_koule_prip_prejezdu_mezi_pruhy(&mut self, driver: &mut AiDriverFullState);
    fn predvidaci_kolize(&mut self, driver: &mut AiDriverFullState, look_dist: f32);
    fn sniz_rychlost_v_zatacce(&mut self, driver: &mut AiDriverFullState) -> bool;
    fn uteklo_prase_zase(&mut self, driver: &mut AiDriverFullState);
    fn zatoc(&mut self, driver: &mut AiDriverFullState);
    fn do_lights(&mut self, driver: &mut AiDriverFullState, time: u32, braking: f32);
    fn do_sounds(&mut self, driver: &mut AiDriverFullState, time: u32);

    // Collision & RNG queries.
    fn test_line_h_static(&mut self, from: [f32; 3], dir: [f32; 3]) -> Option<[f32; 3]>;
    fn test_sphere_b(&mut self, from: [f32; 3], dir: [f32; 3], radius: f32) -> bool;
    fn test_line_v(&mut self, from: [f32; 3], dir: [f32; 3]) -> Option<[f32; 3]>;
    fn next_rand(&mut self) -> u32;
}

fn drv_sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn drv_add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn drv_scale(v: [f32; 3], s: f32) -> [f32; 3] {
    [v[0] * s, v[1] * s, v[2] * s]
}

fn drv_dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn drv_cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn drv_mag(v: [f32; 3]) -> f32 {
    drv_dot(v, v).sqrt()
}

fn drv_normalize(v: [f32; 3]) -> [f32; 3] {
    let m = drv_mag(v);
    if m > 1e-12 {
        [v[0] / m, v[1] / m, v[2] / m]
    } else {
        v
    }
}

fn drv_angle_to(a: [f32; 3], b: [f32; 3]) -> f32 {
    let denom = drv_mag(a) * drv_mag(b);
    if denom <= 1e-12 {
        return 0.0;
    }
    (drv_dot(a, b) / denom).clamp(-1.0, 1.0).acos()
}

/// Insert the 2-node back-out path used by Chase/Race front-collision recovery
/// (`C_driver.cpp:520-559, 670-712`).
fn insert_backout_nodes(
    driver: &mut AiDriverFullState,
    first_pos: [f32; 3],
    use_vehicle_pos_y: bool,
    backend: &mut impl AiDriverFullBackend,
) {
    let mut from = first_pos;
    if let Some(hit_pos) = backend.test_line_v([from[0], from[1] + 4.0, from[2]], [0.0, -10.0, 0.0])
    {
        from = [hit_pos[0], hit_pos[1] + 0.3, hit_pos[2]];
    }
    let idx = (driver.next_node as usize).min(driver.path.len());
    let mut node1 = AiDriverNode {
        cur_lane: 0,
        num_lanes: 1,
        num_type2: 1,
        speed: 100.0,
        reach_radius: 1.0,
        priority: true,
        ..Default::default()
    };
    node1.pos[0] = from;
    driver.path.insert(idx, node1);

    let car = backend.car_snapshot();
    let mut from3 = drv_sub(car.ai_pos, drv_scale(driver.forward, 3.5));
    from3[1] = if use_vehicle_pos_y {
        car.vehicle_pos_y
    } else {
        car.world_pos_y
    };
    let pos2 = match backend.test_line_v(from3, [0.0, -5.0, 0.0]) {
        Some(hit) => [hit[0], hit[1] + 0.5, hit[2]],
        None => {
            let mut p = drv_sub(car.ai_pos, drv_scale(driver.forward, 3.5));
            p[1] = car.world_pos_y;
            p
        }
    };
    let mut node2 = AiDriverNode {
        cur_lane: 0,
        num_lanes: 1,
        num_type2: 1,
        speed: 10.0,
        reach_radius: 1.0,
        priority: true,
        ..Default::default()
    };
    node2.pos[0] = pos2;
    if driver.prev_node >= 0 && (driver.prev_node as usize) < driver.path.len() {
        let prev_p = driver.path[driver.prev_node as usize].active_pos();
        node2.distance[0] = drv_mag(drv_sub(prev_p, pos2));
    }
    driver.path.insert(idx, node2);
    if idx + 1 < driver.path.len() {
        let next_p = driver.path[idx + 1].active_pos();
        driver.path[idx + 1].distance[0] = drv_mag(drv_sub(next_p, pos2));
    }
    driver.inserted_node = idx as u32;
    driver.state |= DRIVER_STATE_REVERSE_TO_NODE;
    driver.flags |= DRIVER_FLAGS_INSERTED_NODE;
}

/// Full port of `C_driver::Tick` (GAME RVA 0x3c4f0 / VA 0x43c4f0; mafia-re
/// c894500 `game/ai/C_driver.cpp:163-739`).
///
/// Covers every control-flow path of `C_driver::Tick`:
/// - Subject clear, path snapshot, empty/cursor/null-car early `false` guards,
///   wrapping `drive_time += time`, handbrake release, flag mask.
/// - `DRIVER_STATE_REVERSE_TO_NODE` reverse-to-inserted-node driving and
///   chase/race completion cleanup.
/// - `DRIVER_MODE_TRAFFIC` parking, semaphore/crossing/stop-node halting,
///   30m turn indicators, oncoming flash/horn pattern generation, lane-change
///   park clamping, static wall probing, and oncoming yield wait.
/// - `DRIVER_MODE_CHASE` reversing, follow-path brake-node interpolation,
///   handbrake cornering, wall braking, inserted-node removal, and stuck
///   front-hit back-out node insertion.
/// - `DRIVER_MODE_RACE` grip bonus, visibility-selected power coeff, reversing,
///   front-hit recovery, and traction/stability control.
/// - Epilogue: `moving_time`, analog inputs, speed limit, steering linearity,
///   `drive_time > 0 && IsCarUsable(4)` power gate, brake/steer outputs,
///   `DoLights`, `DoSounds`, returning `true`.
pub fn ai_driver_tick(
    driver: &mut AiDriverFullState,
    time: u32,
    backend: &mut impl AiDriverFullBackend,
) -> bool {
    if driver.car.is_some() {
        backend.car_set_steer_to_point(false);
    }
    driver.num_nodes = driver.path.len() as u32;
    if driver.num_nodes < 1 || driver.next_node >= driver.num_nodes || driver.car.is_none() {
        return false;
    }
    driver.drive_time = driver.drive_time.wrapping_add(time as i32);
    let mut moved = false;
    backend.car_set_handbrake(false);
    driver.car_axis = 0;
    driver.tolerance_node = 0;
    driver.throttle = 1.0;
    driver.brake = 0.0;
    driver.flags &= DRIVER_FLAGS_INSERTED_NODE | DRIVER_FLAGS_PARKED;

    if (driver.state & DRIVER_STATE_REVERSE_TO_NODE) != 0 {
        backend.fill_start_values(driver, time, false);
        backend.nevim_jak_to_nazvat(driver);
        let car = backend.car_snapshot();
        if car.mass * 2.0 > driver.grip {
            return true;
        }
        backend.car_set_auto_gearing(false);
        backend.car_set_gear(-1);
        let car_after_gear = backend.car_snapshot();
        if car_after_gear.gear != -1 {
            driver.throttle = 0.0;
            driver.brake = 1.0;
        }
        if driver.mode == DRIVER_MODE_TRAFFIC {
            driver.max_speed = driver.end_speed;
        }
        backend.uteklo_prase_zase(driver);
        driver.speed_limit = 3.0;
        driver.steer = 0.0;
        let mut negative = false;
        let steer_max = car_after_gear.steer_max;
        if drv_mag(driver.to_target) > 0.2 {
            driver.steer_dir = drv_cross(drv_cross(driver.to_target, driver.up), driver.up);
            driver.steer = drv_angle_to(driver.steer_dir, driver.forward);
            if driver.steer > steer_max {
                driver.steer = steer_max;
            }
            if drv_dot(driver.side, driver.to_target) < 0.0 {
                negative = true;
            }
        }
        if steer_max.abs() > 1e-12 {
            if negative {
                driver.steer *= -1.0 / steer_max;
            } else {
                driver.steer /= steer_max;
            }
        }
        if driver.mode == DRIVER_MODE_CHASE
            && (driver.next_node > driver.inserted_node
                || (car_after_gear.hit_rear_static && car_after_gear.gear == -1))
        {
            driver.state &= !DRIVER_STATE_REVERSE_TO_NODE;
            driver.next_node = driver.inserted_node;
            let idx = driver.inserted_node as usize;
            if idx < driver.path.len() {
                driver.path.remove(idx);
            }
        }
        if driver.mode == DRIVER_MODE_RACE
            && (driver.next_node > driver.inserted_node
                || (car_after_gear.hit_rear && car_after_gear.gear == -1))
        {
            driver.state &= !DRIVER_STATE_REVERSE_TO_NODE;
            driver.next_node = driver.inserted_node;
            let idx = driver.inserted_node as usize;
            if idx < driver.path.len() {
                driver.path.remove(idx);
            }
        }
        moved = true;
    } else {
        match driver.mode {
            DRIVER_MODE_TRAFFIC => {
                driver.ignored_target_word = 1;
                driver.ignored_chased_word = 1;
                if (driver.state & DRIVER_STATE_PARKING) != 0 {
                    if (driver.traffic_orders & DRIVER_ORDER_PARK) != 0 {
                        let car = backend.car_snapshot();
                        if (driver.flags & DRIVER_FLAGS_PARKED) == 0 && car.speed < 0.4 {
                            backend.car_set_engine_on(false, false);
                            backend.car_set_indicator_auto(true);
                            backend.car_set_light_r(false);
                            backend.car_set_light_l(false);
                            backend.car_set_indicator_l(false);
                            backend.car_set_brake_light_auto(true);
                            backend.car_set_auto_gearing(true);
                            backend.car_set_speed_limit(1000.0);
                            backend.car_set_analog_inputs(false, false, false, false);
                            backend.car_set_horn(false);
                        }
                        if (driver.flags & DRIVER_FLAGS_PARKED) == 0
                            && car.speed.partial_cmp(&0.1) != Some(std::cmp::Ordering::Less)
                        {
                            driver.throttle = 0.0;
                        } else {
                            driver.flags |= DRIVER_FLAGS_PARKED;
                            return true;
                        }
                    } else {
                        backend.car_set_brake_light_auto(true);
                        driver.state &= !DRIVER_STATE_PARKING;
                    }
                }
                backend.car_set_light(false);
                backend.car_set_brake_light_auto(false);
                driver.state &= !DRIVER_STATE_CROSSING_PASSED;
                backend.fill_start_values(driver, time, true);
                backend.optimize_next_checkpoints(driver);
                backend.nevim_jak_to_nazvat(driver);
                let car = backend.car_snapshot();
                if car.mass * 2.0 > driver.grip {
                    return true;
                }
                backend.tak_na_cem_to_ubrzdim(driver);
                backend.last_route_in_brake_path_plus_tolerance(driver, 15.0);
                backend.min_s_old(driver, (time as f32) * 0.001);
                let _ = backend.last_route_in_brake_path(driver);
                backend.min_v(driver);
                if driver.node_distance <= driver.brake_distance {
                    if let Some(node) = driver.path.get(driver.next_node as usize) {
                        let red_or_orange = match node.semaphore_phase {
                            Some(phase) if phase < DRIVER_SEMAPHORE_COLORS.len() => {
                                (DRIVER_SEMAPHORE_COLORS[phase] & DRIVER_SEMAPHORE_GREEN) == 0
                            }
                            _ => false,
                        };
                        let signaling_turn = (driver.state
                            & (DRIVER_STATE_SIGNAL_LEFT | DRIVER_STATE_SIGNAL_RIGHT))
                            != 0;
                        let straight_blocked = match node.straight_count {
                            Some(c) => !signaling_turn && c > 0,
                            None => false,
                        };
                        let turn_blocked = match node.turn_count {
                            Some(c) => signaling_turn && c > 0,
                            None => false,
                        };
                        if red_or_orange
                            || straight_blocked
                            || turn_blocked
                            || driver.stop_node == driver.next_node as i32
                        {
                            driver.max_speed = 0.0;
                        }
                    }
                    let n = drv_normalize(driver.to_target);
                    driver.to_target = drv_scale(n, driver.brake_distance);
                }
                backend.path_correction(driver);
                driver.flags &= !DRIVER_FLAGS_CHASED_IN_WAY;
                backend.prejezd_z_pruhu_do_pruhu_a_parkovani(driver);
                backend.predvidaci_koule_prip_prejezdu_mezi_pruhy(driver);
                backend.predvidaci_kolize(driver, car.speed * 6.0);
                let dist = drv_mag(drv_sub(driver.car_pos, driver.target_pos));
                let next_plus_1_ok = match driver.path.get((driver.next_node as usize) + 1) {
                    Some(n) => (n.road_node & DRIVER_NEARNODE_FLAG) == 0,
                    None => false,
                };
                if (driver.signals & (DRIVER_SIGNAL_LEFT | DRIVER_SIGNAL_RIGHT)) == 0
                    && (driver.state & (DRIVER_STATE_SIGNAL_LEFT | DRIVER_STATE_SIGNAL_RIGHT)) != 0
                    && dist < 30.0
                    && next_plus_1_ok
                {
                    if (driver.state & DRIVER_STATE_SIGNAL_LEFT) != 0 {
                        driver.signals |= DRIVER_SIGNAL_LEFT;
                    } else if (driver.state & DRIVER_STATE_SIGNAL_RIGHT) != 0 {
                        driver.signals |= DRIVER_SIGNAL_RIGHT;
                    }
                }
                if (driver.signals & DRIVER_SIGNAL_FLASH) == 0
                    && (driver.state & DRIVER_STATE_ONCOMING) != 0
                {
                    driver.signals |= DRIVER_SIGNAL_FLASH;
                    driver.lights_flash.count = 0;
                    let n = ((backend.next_rand() % 5) + 2) as usize;
                    for i in 0..n {
                        driver.lights_flash.on[i] = ((backend.next_rand() % 150) + 100) as u16;
                        driver.lights_flash.off[i] = ((backend.next_rand() % 150) + 100) as u16;
                        driver.lights_flash.count += 1;
                    }
                    driver.lights_flash.limit = ((backend.next_rand() % 4000) + 1000) as u16;
                    driver.flash_time = 0;
                    driver.flash_index = 0;
                }
                if (driver.signals & DRIVER_SIGNAL_HORN) == 0
                    && (driver.state & DRIVER_STATE_ONCOMING) != 0
                {
                    driver.signals |= DRIVER_SIGNAL_HORN;
                    driver.horn_flash.count = 0;
                    let n = ((backend.next_rand() % 3) + 2) as usize;
                    for i in 0..n {
                        driver.horn_flash.on[i] = ((backend.next_rand() % 300) + 100) as u16;
                        driver.horn_flash.off[i] = ((backend.next_rand() % 300) + 100) as u16;
                        driver.horn_flash.count += 1;
                    }
                    driver.horn_flash.limit = ((backend.next_rand() % 4000) + 1000) as u16;
                    driver.horn_time = 0;
                    driver.horn_index = 0;
                }
                if (driver.traffic_orders & DRIVER_ORDER_PARK) != 0
                    && (driver.state & DRIVER_STATE_LANE_CHANGE) != 0
                {
                    if driver.max_speed > 4.0 {
                        driver.max_speed = 4.0;
                    }
                    if driver.speed_limit > 4.0 {
                        driver.speed_limit = 4.0;
                    }
                }
                let _ = backend.sniz_rychlost_v_zatacce(driver);
                if (driver.state & DRIVER_STATE_PARKING) != 0 {
                    driver.to_target = [0.0, 0.0, 0.0];
                    driver.max_speed = 0.0;
                }
                if driver.next_node >= driver.num_nodes.saturating_sub(1)
                    && driver.max_speed > driver.end_speed
                {
                    driver.max_speed = driver.end_speed;
                }
                backend.uteklo_prase_zase(driver);
                let car_now = backend.car_snapshot();
                if car_now.speed < 0.3 {
                    driver.brake = 0.0;
                }
                if car_now.speed < 2.0 && driver.brake > 0.0 && car_now.gear > 0 {
                    backend.car_set_auto_gearing(false);
                } else {
                    backend.car_set_auto_gearing(true);
                }
                backend.zatoc(driver);
                driver.clear_time = driver.clear_time.wrapping_add(time);
                if backend
                    .test_line_h_static(driver.car_pos, driver.to_target)
                    .is_some()
                {
                    driver.clear_time = 0;
                }
                if (driver.state & DRIVER_STATE_ONCOMING) != 0 {
                    driver.drive_time = if driver.blocking_car_is_player {
                        -3000
                    } else {
                        -1500
                    };
                }
            }
            DRIVER_MODE_CHASE => {
                backend.car_set_brake_light_auto(false);
                let reversing = (driver.state & DRIVER_STATE_REVERSING) != 0;
                backend.fill_start_values(driver, time, !reversing);
                driver.state &= !DRIVER_STATE_CROSSING_PASSED;
                if reversing {
                    let car = backend.car_snapshot();
                    driver.speed_limit = 3.0;
                    driver.steer = 0.0;
                    driver.steer_dir = drv_cross(drv_cross(driver.to_target, driver.up), driver.up);
                    driver.steer = drv_angle_to(driver.steer_dir, driver.forward);
                    if driver.steer > car.steer_max {
                        driver.steer = car.steer_max;
                    }
                    if car.steer_max.abs() > 1e-12 {
                        if drv_dot(driver.to_target, driver.side) < 0.0 {
                            driver.steer /= car.steer_max;
                        } else {
                            driver.steer *= -1.0 / car.steer_max;
                        }
                    }
                    backend.car_set_auto_gearing(false);
                    backend.car_set_gear(-1);
                    let car_after = backend.car_snapshot();
                    driver.throttle = if car_after.gear == -1 { 1.0 } else { 0.0 };
                    driver.brake = 0.0;
                    if (drv_angle_to(driver.forward, driver.to_target) < 0.34
                        && car_after.gear == -1)
                        || car_after.hit_rear_static
                    {
                        driver.state &= !DRIVER_STATE_REVERSING;
                    }
                    moved = true;
                } else {
                    if (driver.flags & DRIVER_FLAGS_INSERTED_NODE) == 0 {
                        backend.optimize_next_checkpoints(driver);
                    }
                    backend.nevim_jak_to_nazvat(driver);
                    let car = backend.car_snapshot();
                    if car.mass * 2.0 > driver.grip {
                        return true;
                    }
                    backend.tak_na_cem_to_ubrzdim(driver);
                    backend.last_route_in_brake_path_plus_tolerance(driver, 15.0);
                    backend.min_s_old(driver, (time as f32) * 0.001);
                    let _ = backend.last_route_in_brake_path(driver);
                    backend.min_v(driver);
                    driver.max_speed *= 1.5;
                    if driver.brake_path > 30.0 {
                        driver.brake_path = 30.0;
                    }
                    let brake_dist = backend.last_route_in_brake_path(driver);
                    if (driver.flags & DRIVER_FLAGS_INSERTED_NODE) == 0 && driver.follow_path {
                        let bn = driver.brake_node;
                        if bn > driver.next_node as i32 {
                            let bn_u = bn as usize;
                            if bn != 0 && bn_u < driver.path.len() {
                                let d = driver.path[bn_u].active_distance();
                                let mut t = if d.abs() > 1e-12 {
                                    (brake_dist - driver.brake_path) / d
                                } else {
                                    1.0
                                };
                                if t > 1.0 {
                                    t = 1.0;
                                }
                                let p_bn = driver.path[bn_u].active_pos();
                                let p_prev = driver.path[bn_u - 1].active_pos();
                                driver.target_pos =
                                    drv_add(p_bn, drv_scale(drv_sub(p_prev, p_bn), t));
                            } else if bn >= 0 && bn_u < driver.path.len() {
                                driver.target_pos = driver.path[bn_u].active_pos();
                            }
                            driver.to_target = drv_sub(driver.target_pos, driver.car_pos);
                        } else if brake_dist > 30.0 && bn > 0 && (bn as usize) < driver.path.len() {
                            let bn_u = bn as usize;
                            let p_bn = driver.path[bn_u].active_pos();
                            let p_prev = driver.path[bn_u - 1].active_pos();
                            let half = brake_dist * 0.5;
                            let dir_seg = drv_normalize(drv_sub(p_prev, p_bn));
                            driver.target_pos = drv_add(drv_scale(dir_seg, half), p_bn);
                            driver.to_target = drv_sub(driver.target_pos, driver.car_pos);
                        }
                    }
                    driver.flags &= !DRIVER_FLAGS_CHASED_IN_WAY;
                    backend.predvidaci_kolize(driver, car.speed * 6.0);
                    if backend.sniz_rychlost_v_zatacce(driver)
                        && car.speed > 2.0
                        && (driver.clear_time as f32) > 1000.0
                    {
                        backend.car_set_handbrake(true);
                    }
                    if driver.next_node >= driver.num_nodes.saturating_sub(1)
                        && driver.max_speed > driver.end_speed
                    {
                        driver.max_speed = driver.end_speed;
                    }
                    backend.uteklo_prase_zase(driver);
                    let car_now = backend.car_snapshot();
                    if car_now.speed < 2.0 && driver.brake > 0.0 && car_now.gear > 0 {
                        backend.car_set_auto_gearing(false);
                    } else {
                        backend.car_set_auto_gearing(true);
                    }
                    backend.zatoc(driver);
                    driver.clear_time = driver.clear_time.wrapping_add(time);
                    let mut d = drv_scale(driver.side, car_now.vehicle_size[0] * 0.5);
                    if car_now.steer < 0.0 {
                        d = drv_scale(d, -1.0);
                    }
                    if let Some(nrm) =
                        backend.test_line_h_static(drv_add(d, driver.car_pos), driver.to_target)
                    {
                        if nrm[1].abs() < 0.5 {
                            driver.clear_time = 0;
                            if car_now.speed > 10.0 {
                                driver.brake = 1.0;
                            }
                        }
                    }
                    if (driver.flags & DRIVER_FLAGS_INSERTED_NODE) != 0 {
                        moved = true;
                        if driver.next_node > driver.inserted_node {
                            driver.next_node = driver.inserted_node;
                            let idx = driver.inserted_node as usize;
                            if idx < driver.path.len() {
                                driver.path.remove(idx);
                            }
                            driver.flags &= !DRIVER_FLAGS_INSERTED_NODE;
                        }
                    }
                    let mut skip_oncoming_check = false;
                    if car_now.hit_front_static
                        && car_now.speed < 2.0
                        && (driver.state & (DRIVER_STATE_REVERSING | DRIVER_STATE_REVERSE_TO_NODE))
                            == 0
                        && car_now.gear > 0
                    {
                        if (driver.flags & DRIVER_FLAGS_INSERTED_NODE) != 0 {
                            let idx = driver.next_node as usize;
                            if idx < driver.path.len() {
                                driver.path.remove(idx);
                            }
                            driver.flags &= !DRIVER_FLAGS_INSERTED_NODE;
                            skip_oncoming_check = true;
                        } else {
                            let wp = car_now.front_probe_world;
                            if drv_angle_to(driver.forward, driver.to_target) > 0.5 {
                                if backend.test_sphere_b(wp, driver.forward, driver.probe_radius) {
                                    driver.state |= DRIVER_STATE_REVERSING;
                                }
                            } else {
                                let mut from = drv_sub(wp, drv_scale(driver.side, 3.0));
                                let fwd2 = drv_scale(driver.forward, 2.0);
                                let mut blocked =
                                    backend.test_sphere_b(from, fwd2, driver.probe_radius);
                                if blocked {
                                    from = drv_add(wp, drv_scale(driver.side, 3.0));
                                    blocked =
                                        backend.test_sphere_b(from, fwd2, driver.probe_radius);
                                }
                                if !blocked {
                                    insert_backout_nodes(driver, from, true, backend);
                                }
                            }
                        }
                    }
                    if !skip_oncoming_check && (driver.state & DRIVER_STATE_ONCOMING) != 0 {
                        moved = true;
                    }
                }
            }
            DRIVER_MODE_RACE => {
                let car_init = backend.car_snapshot();
                backend.car_set_grip_bonus(0.3);
                backend.car_set_driver_power_coeff(if car_init.rendered {
                    driver.power_coeff
                } else {
                    driver.hidden_power_coeff
                });
                backend.car_set_brake_light_auto(false);
                let reversing = (driver.state & DRIVER_STATE_REVERSING) != 0;
                backend.fill_start_values(driver, time, !reversing);
                driver.state &= !DRIVER_STATE_CROSSING_PASSED;
                if reversing {
                    let car = backend.car_snapshot();
                    driver.speed_limit = 3.0;
                    driver.steer = 0.0;
                    driver.steer_dir = drv_cross(drv_cross(driver.to_target, driver.up), driver.up);
                    driver.steer = drv_angle_to(driver.steer_dir, driver.forward);
                    if driver.steer > car.steer_max {
                        driver.steer = car.steer_max;
                    }
                    if car.steer_max.abs() > 1e-12 {
                        if drv_dot(driver.to_target, driver.side) < 0.0 {
                            driver.steer /= car.steer_max;
                        } else {
                            driver.steer *= -1.0 / car.steer_max;
                        }
                    }
                    backend.car_set_auto_gearing(false);
                    backend.car_set_gear(-1);
                    let car_after = backend.car_snapshot();
                    driver.throttle = if car_after.gear == -1 { 1.0 } else { 0.0 };
                    driver.brake = 0.0;
                    if (drv_angle_to(driver.forward, driver.to_target) < 0.34
                        && car_after.gear == -1)
                        || car_after.hit_rear_static
                    {
                        driver.state &= !DRIVER_STATE_REVERSING;
                    }
                    moved = true;
                } else {
                    if (driver.flags & DRIVER_FLAGS_INSERTED_NODE) == 0 {
                        backend.optimize_next_checkpoints(driver);
                    }
                    backend.nevim_jak_to_nazvat(driver);
                    let car = backend.car_snapshot();
                    if car.mass * 2.0 > driver.grip {
                        return true;
                    }
                    backend.tak_na_cem_to_ubrzdim(driver);
                    backend.last_route_in_brake_path_plus_tolerance(driver, 15.0);
                    backend.min_s_old(driver, (time as f32) * 0.001);
                    let _ = backend.last_route_in_brake_path(driver);
                    backend.min_v(driver);
                    backend.path_correction(driver);
                    driver.flags &= !DRIVER_FLAGS_CHASED_IN_WAY;
                    backend.predvidaci_kolize(driver, car.speed * 6.0);
                    let _ = backend.sniz_rychlost_v_zatacce(driver);
                    if driver.next_node >= driver.num_nodes.saturating_sub(1)
                        && driver.max_speed > driver.end_speed
                    {
                        driver.max_speed = driver.end_speed;
                    }
                    backend.uteklo_prase_zase(driver);
                    let car_now = backend.car_snapshot();
                    if car_now.speed < 2.0 && driver.brake > 0.0 && car_now.gear > 0 {
                        backend.car_set_auto_gearing(false);
                    } else {
                        backend.car_set_auto_gearing(true);
                    }
                    backend.zatoc(driver);
                    driver.clear_time = driver.clear_time.wrapping_add(time);
                    let mut d = drv_scale(driver.side, car_now.vehicle_size[0] * 0.5);
                    if car_now.steer < 0.0 {
                        d = drv_scale(d, -1.0);
                    }
                    if let Some(nrm) =
                        backend.test_line_h_static(drv_add(d, driver.car_pos), driver.to_target)
                    {
                        if nrm[1].abs() < 0.5 {
                            driver.clear_time = 0;
                            if car_now.speed > 10.0 {
                                driver.brake = 1.0;
                            }
                        }
                    }
                    if (driver.flags & DRIVER_FLAGS_INSERTED_NODE) != 0 {
                        moved = true;
                        if driver.next_node > driver.inserted_node {
                            driver.next_node = driver.inserted_node;
                            let idx = driver.inserted_node as usize;
                            if idx < driver.path.len() {
                                driver.path.remove(idx);
                            }
                            driver.flags &= !DRIVER_FLAGS_INSERTED_NODE;
                        }
                    }
                    let mut broke_early = false;
                    if car_now.hit_front
                        && car_now.speed < 2.0
                        && (driver.state & (DRIVER_STATE_REVERSING | DRIVER_STATE_REVERSE_TO_NODE))
                            == 0
                        && car_now.gear > 0
                    {
                        if (driver.flags & DRIVER_FLAGS_INSERTED_NODE) != 0 {
                            let idx = driver.next_node as usize;
                            if idx < driver.path.len() {
                                driver.path.remove(idx);
                            }
                            driver.flags &= !DRIVER_FLAGS_INSERTED_NODE;
                            broke_early = true;
                        } else {
                            let wp = car_now.front_probe_world;
                            if drv_angle_to(driver.forward, driver.to_target) > 0.5 {
                                if backend.test_sphere_b(wp, driver.forward, driver.probe_radius) {
                                    driver.state |= DRIVER_STATE_REVERSING;
                                }
                            } else {
                                let from1 = drv_sub(wp, drv_scale(driver.side, 3.0));
                                let fwd2 = drv_scale(driver.forward, 2.0);
                                let mut hit =
                                    backend.test_sphere_b(from1, fwd2, driver.probe_radius);
                                if hit {
                                    let from2 = drv_add(wp, drv_scale(driver.side, 3.0));
                                    hit = backend.test_sphere_b(from2, fwd2, driver.probe_radius);
                                }
                                if !hit {
                                    insert_backout_nodes(driver, d, false, backend);
                                }
                            }
                        }
                    }
                    if !broke_early {
                        backend.car_set_traction_control(0, true);
                    }
                }
            }
            _ => {}
        }
    }

    if moved {
        driver.moving_time = driver.moving_time.wrapping_add(time);
    } else {
        driver.moving_time = 0;
    }
    let final_car = backend.car_snapshot();
    backend.car_set_analog_inputs(true, true, true, false);
    backend.car_set_speed_limit(driver.speed_limit);
    backend.car_set_steering_linearity(1.0);
    if driver.drive_time > 0 && final_car.usable_flags4 {
        backend.car_set_power(driver.power_factor * driver.throttle, true);
    } else {
        backend.car_set_power(0.0, true);
    }
    backend.car_set_brake(driver.brake);
    backend.car_set_steer(driver.steer);
    driver.steer *= final_car.steer_max;
    backend.do_lights(driver, time, driver.brake);
    backend.do_sounds(driver, time);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    struct LogBackend {
        clears: u32,
    }

    impl AiDriverTickBackend for LogBackend {
        fn clear_subject_byte(&mut self) {
            self.clears += 1;
        }
    }

    fn node() -> AiDriverPathNode {
        AiDriverPathNode::from_bytes([0u8; DRIVER_PATH_NODE_BYTES])
    }

    fn state_with(
        subject_word: u32,
        path_len: usize,
        next_node: u32,
        accum: u32,
    ) -> AiDriverTickState {
        AiDriverTickState {
            subject: AiDriverSubject::from_word(subject_word),
            path: vec![node(); path_len],
            path_len_snapshot: 0xdead_beef,
            next_node,
            time_accum: accum,
        }
    }

    #[test]
    fn empty_path_publishes_zero_snapshot_and_skips_accum() {
        let mut state = state_with(0x77, 0, 0, 7);
        let mut backend = LogBackend { clears: 0 };
        ai_driver_tick_prefix(&mut state, 5, &mut backend);
        assert_eq!(backend.clears, 1, "subject clear runs before the guard");
        assert_eq!(state.path_len_snapshot, 0);
        assert_eq!(state.time_accum, 7, "halted tick must not accumulate");
    }

    #[test]
    fn cursor_past_end_publishes_snapshot_and_skips_accum() {
        for next_node in [2u32, 3, u32::MAX] {
            let mut state = state_with(0x77, 2, next_node, 9);
            let mut backend = LogBackend { clears: 0 };
            ai_driver_tick_prefix(&mut state, 4, &mut backend);
            assert_eq!(backend.clears, 1);
            assert_eq!(state.path_len_snapshot, 2);
            assert_eq!(state.time_accum, 9);
        }
    }

    #[test]
    fn cursor_at_last_node_still_ticks() {
        let mut state = state_with(0x77, 3, 2, 100);
        let mut backend = LogBackend { clears: 0 };
        ai_driver_tick_prefix(&mut state, 23, &mut backend);
        assert_eq!(state.path_len_snapshot, 3);
        assert_eq!(state.time_accum, 123);
    }

    #[test]
    fn null_subject_skips_backend_clear_but_stores_snapshot() {
        // Native would fault on the unconditional [subject+0xAC] dereference;
        // the port records the host-precondition skip and keeps guard order.
        let mut state = state_with(0, 2, 0, 11);
        let mut backend = LogBackend { clears: 0 };
        ai_driver_tick_prefix(&mut state, 6, &mut backend);
        assert_eq!(backend.clears, 0);
        assert_eq!(state.path_len_snapshot, 2);
        assert_eq!(state.time_accum, 11, "null-subject guard halts the tick");
    }

    #[test]
    fn time_accumulation_wraps_like_x86_add() {
        let mut state = state_with(0x77, 1, 0, 0xffff_fff0);
        let mut backend = LogBackend { clears: 0 };
        ai_driver_tick_prefix(&mut state, 0x20, &mut backend);
        assert_eq!(state.time_accum, 0x10);
        ai_driver_tick_prefix(&mut state, 0xffff_fff0, &mut backend);
        assert_eq!(state.time_accum, 0);
        assert_eq!(backend.clears, 2);
    }

    #[test]
    fn snapshot_tracks_path_length_as_native_dword() {
        for len in [1usize, 2, 3, 5, 17] {
            let mut state = state_with(0x77, len, 0, 0);
            let mut backend = LogBackend { clears: 0 };
            ai_driver_tick_prefix(&mut state, 0, &mut backend);
            assert_eq!(state.path_len_snapshot, len as u32);
            assert_eq!(state.time_accum, 0);
        }
    }

    #[test]
    fn subject_word_zero_is_null_and_element_span_is_evidence() {
        assert_eq!(AiDriverSubject::from_word(0), None);
        assert_eq!(
            AiDriverSubject::from_word(1).map(AiDriverSubject::word),
            Some(1)
        );
        assert_eq!(
            std::mem::size_of::<AiDriverPathNode>(),
            DRIVER_PATH_NODE_BYTES,
            "opaque element must stay 112B to match the native /112 divisor"
        );
    }

    struct OrderBackend {
        order: Vec<&'static str>,
    }

    impl AiManagerTickBackend for OrderBackend {
        fn tick_groups(&mut self) {
            self.order.push("groups");
        }
        fn update_follow(&mut self) {
            self.order.push("follow");
        }
        fn tick_fight(&mut self) {
            self.order.push("fight");
        }
    }

    #[test]
    fn ghost_store_push_snapshot_and_game_init_empty_match_lifecycle() {
        // Marker-only contract for C_entity::ai_ghost @0x1268 items
        // (actor + collision + time + radius, mafia-re 113b5b6
        // game/actors/C_human.h:970-973): GAME 0x52f920 pushes stage items
        // whose collisions snapshot into ghost_colls @0x698 in push order;
        // GAME 0x507b50 (from C_entity::GameInit, GAME 0x5074d0) empties.
        use crate::script_scheduler::ActorReferenceId;
        let mut store = AiGhostStore::new();
        assert!(store.is_empty());
        assert_eq!(store.len(), 0);
        assert!(store.ghost_coll_snapshot().is_empty());
        store.push(AiGhostEntry::from_parts(
            Some(ActorReferenceId::from_existing(11)),
            HumanDynCollId::from_raw(7),
            120,
            0.5,
        ));
        store.push(AiGhostEntry::from_parts(
            None,
            HumanDynCollId::from_raw(9),
            240,
            1.25,
        ));
        assert_eq!(store.len(), 2);
        assert_eq!(
            store.items()[0].actor,
            Some(ActorReferenceId::from_existing(11))
        );
        assert_eq!(
            store.ghost_coll_snapshot(),
            vec![HumanDynCollId::from_raw(7), HumanDynCollId::from_raw(9)]
        );
        store.clear_for_game_init();
        assert!(store.is_empty());
        assert!(store.ghost_coll_snapshot().is_empty());
        const { assert!(ENTITY_AI_TICK_DEFERRED) };
        assert_eq!(ENTITY_AI_RVA, 0x108150);
    }

    #[test]
    fn game_tick_dispatch_runs_groups_follow_fight_in_order() {
        // Owned dispatch stub for C_game::Tick (mafia-re 113b5b6
        // game/mission/game.cpp:2061-2063): groups (GAME 0x531340), follow
        // update (GAME 0x5325a0), fight (GAME 0x5350b0); bodies DEFERRED.
        let mut backend = OrderBackend { order: Vec::new() };
        ai_manager_tick_dispatch(&mut backend);
        assert_eq!(backend.order, vec!["groups", "follow", "fight"]);
        assert_eq!(AI_GROUPS_TICK_RVA, 0x131340);
        assert_eq!(AI_FOLLOW_UPDATE_RVA, 0x1325a0);
        assert_eq!(AI_FIGHT_TICK_RVA, 0x1350b0);
    }

    #[test]
    fn rva_7ba20_ai_logs_clear_empties_staged_logs() {
        // ai_logs::Clear GAME VA 0x47ba20 (RVA 0x7ba20): drops staged entries.
        assert_eq!(AI_LOGS_CLEAR_RVA, 0x7ba20);
        let mut logs = AiLogsState::from_parts(vec![
            AiCharacterLog::from_parts(100, 200),
            AiCharacterLog::from_parts(300, 400),
        ]);
        assert_eq!(logs.len(), 2);
        assert!(!logs.is_empty());
        logs.clear();
        assert!(logs.is_empty());
        assert!(logs.entries().is_empty());
        // Clearing an empty log stays a no-op.
        logs.clear();
        assert!(logs.is_empty());
    }

    #[test]
    fn rva_7ba50_7ba60_7ba70_entity_accessors_return_owned_parts() {
        // C_entity::GetVisLogs/GetSensors/GetLogs GAME VAs
        // 0x47ba50/0x47ba60/0x47ba70 (RVAs 0x7ba50/0x7ba60/0x7ba70): each
        // returns its own staged part.
        assert_eq!(ENTITY_GET_VIS_LOGS_RVA, 0x7ba50);
        assert_eq!(ENTITY_GET_SENSORS_RVA, 0x7ba60);
        assert_eq!(ENTITY_GET_LOGS_RVA, 0x7ba70);
        let mut state = EntityAiState::new();
        assert_eq!(state.get_vis_logs(), &AiVisLogsMarker);
        assert_eq!(state.get_sensors(), &AiSensorsMarker);
        assert!(state.get_logs().is_empty());
        state.get_logs_mut().clear();
        assert_eq!(state.ai_flags(), 0);
    }

    #[test]
    fn rva_7ba80_get_ai_state_strips_added_state() {
        // C_entity::GetAIState GAME VA 0x47ba80 (RVA 0x7ba80): 10000 off at
        // most once, then 666 in a loop.
        assert_eq!(ENTITY_GET_AI_STATE_RVA, 0x7ba80);
        for (raw, expected) in [
            (0u32, 0u32),
            (665, 665),
            (666, 0),
            (667, 1),
            (1998, 0),
            (10000, 0),
            (10001, 1),
            (10666, 0),
            (10667, 1),
            (20000, 10),
            (10000 + 666 * 7 + 5, 5),
        ] {
            let state = EntityAiState {
                ai_state: raw,
                ..Default::default()
            };
            assert_eq!(state.get_ai_state(), expected, "raw {raw}");
        }
    }

    #[test]
    fn rva_7bac0_return_from_panic_toggles_no_return_flag() {
        // C_entity::ReturnFromPanic GAME VA 0x47bac0 (RVA 0x7bac0): an unset
        // parameter sets ENTITYF_NORETURNFROMPANIC, a set one clears it.
        assert_eq!(ENTITY_RETURN_FROM_PANIC_RVA, 0x7bac0);
        let mut state = EntityAiState::new();
        state.return_from_panic(false);
        assert_eq!(state.ai_flags(), ENTITYF_NORETURNFROMPANIC);
        state.return_from_panic(true);
        assert_eq!(state.ai_flags(), 0);
        // Neighbor bits are preserved both ways.
        state = EntityAiState {
            ai_flags: ENTITYF_NOSTATESWITCH,
            ..Default::default()
        };
        state.return_from_panic(false);
        assert_eq!(
            state.ai_flags(),
            ENTITYF_NOSTATESWITCH | ENTITYF_NORETURNFROMPANIC
        );
        state.return_from_panic(true);
        assert_eq!(state.ai_flags(), ENTITYF_NOSTATESWITCH);
    }

    #[test]
    fn rva_7baf0_set_no_state_switch_toggles_flag() {
        // C_entity::SetNoStateSwitch GAME VA 0x47baf0 (RVA 0x7baf0): a set
        // parameter sets ENTITYF_NOSTATESWITCH, an unset one clears it.
        assert_eq!(ENTITY_SET_NO_STATE_SWITCH_RVA, 0x7baf0);
        let mut state = EntityAiState::new();
        state.set_no_state_switch(true);
        assert_eq!(state.ai_flags(), ENTITYF_NOSTATESWITCH);
        state.set_no_state_switch(false);
        assert_eq!(state.ai_flags(), 0);
        state = EntityAiState {
            ai_flags: ENTITYF_NORETURNFROMPANIC,
            ..Default::default()
        };
        state.set_no_state_switch(true);
        assert_eq!(
            state.ai_flags(),
            ENTITYF_NORETURNFROMPANIC | ENTITYF_NOSTATESWITCH
        );
        state.set_no_state_switch(false);
        assert_eq!(state.ai_flags(), ENTITYF_NORETURNFROMPANIC);
    }

    #[test]
    fn rva_7bb20_del_using_object_removes_entity_entry_from_using_objects() {
        // C_entity::DelUsingObject GAME VA 0x47bb20 (RVA 0x7bb20), mafia-re
        // c894500 game/ai/jp_ai_entity.h:1979-1983.
        use crate::using_object::UsingObjectEntry;
        assert_eq!(ENTITY_DEL_USING_OBJECT_ENTRY, 0x47bb20);
        let entity = ActorReferenceId::from_existing(55);
        let other = ActorReferenceId::from_existing(99);
        let mut using_objects = UsingObjects::default();
        using_objects.add_object(UsingObjectEntry {
            object: UsingObjectId::Entity(entity),
            flags: 0,
            frame: None,
        });
        using_objects.add_object(UsingObjectEntry {
            object: UsingObjectId::Entity(other),
            flags: 0,
            frame: None,
        });
        assert_eq!(
            del_using_object_entity(entity, &mut using_objects),
            Ok(true)
        );
        assert_eq!(using_objects.objects().len(), 1);
        assert_eq!(
            using_objects.objects()[0].object,
            UsingObjectId::Entity(other)
        );
        // Second removal reports absent without error.
        assert_eq!(
            del_using_object_entity(entity, &mut using_objects),
            Ok(false)
        );
    }

    #[test]
    fn rva_7b870_add_free_actor_pushes_in_order() {
        // ai_groups::AddFreeActor GAME VA 0x47b870 (RVA 0x7b870).
        use crate::script_scheduler::ActorReferenceId;
        assert_eq!(AI_GROUPS_ADD_FREE_ACTOR_RVA, 0x7b870);
        let mut store = AiFreeActorStore::new();
        assert!(store.is_empty());
        store.add_free_actor(ActorReferenceId::from_existing(4));
        store.add_free_actor(ActorReferenceId::from_existing(9));
        assert_eq!(store.len(), 2);
        assert_eq!(
            store.actors(),
            &[
                ActorReferenceId::from_existing(4),
                ActorReferenceId::from_existing(9)
            ]
        );
    }

    #[test]
    fn rva_127600_get_base_job_returns_last_parent_zero_job() {
        // ai_action_manager::GetBaseJob GAME VA 0x527600 (RVA 0x127600).
        assert_eq!(AI_ACTION_GET_BASE_JOB_ENTRY, 0x527600);
        assert_eq!(AiActionManager::new().get_base_job(), None);
        let manager = AiActionManager::from_parts(vec![
            AiActionEntry::new(1, 7),
            AiActionEntry::new(2, 0),
            AiActionEntry::new(3, 0),
            AiActionEntry::new(4, 9),
        ]);
        assert_eq!(manager.get_base_job(), Some(&AiActionEntry::new(3, 0)));
        let parented =
            AiActionManager::from_parts(vec![AiActionEntry::new(1, 5), AiActionEntry::new(2, 6)]);
        assert_eq!(parented.get_base_job(), None);
    }

    #[test]
    fn rva_130a70_get_car_factor_returns_index_factor_or_one() {
        // ai_group::GetCarFactor GAME VA 0x530a70 (RVA 0x130a70).
        assert_eq!(AI_GROUP_GET_CAR_FACTOR_ENTRY, 0x530a70);
        let grouped = AiGroupCars::from_parts(vec![11, 22, 33], vec![0.5, 2.0]);
        assert_eq!(grouped.get_car_factor(11), 0.5);
        assert_eq!(grouped.get_car_factor(22), 2.0);
        // A short factor list falls back to 1.0 instead of reading past it.
        assert_eq!(grouped.get_car_factor(33), 1.0);
        // A car without an entry counts 1.0.
        assert_eq!(grouped.get_car_factor(44), 1.0);
        assert_eq!(AiGroupCars::new().get_car_factor(11), 1.0);
    }

    struct MockDriverBackend {
        car: AiDriverCarSnapshot,
        events: Vec<String>,
        corner_slow: bool,
        brake_dist_ret: f32,
        wall_hit: Option<[f32; 3]>,
        sphere_hit: bool,
        ground_hit: Option<[f32; 3]>,
        rand_state: u32,
        last_power: Option<f32>,
        last_brake: Option<f32>,
        last_steer: Option<f32>,
    }

    impl Default for MockDriverBackend {
        fn default() -> Self {
            Self {
                car: AiDriverCarSnapshot::default(),
                events: Vec::new(),
                corner_slow: false,
                brake_dist_ret: 10.0,
                wall_hit: None,
                sphere_hit: false,
                ground_hit: None,
                rand_state: 1,
                last_power: None,
                last_brake: None,
                last_steer: None,
            }
        }
    }

    impl AiDriverFullBackend for MockDriverBackend {
        fn car_snapshot(&self) -> AiDriverCarSnapshot {
            self.car
        }
        fn car_set_steer_to_point(&mut self, value: bool) {
            self.events.push(format!("steer_to_point:{value}"));
        }
        fn car_set_handbrake(&mut self, value: bool) {
            self.events.push(format!("handbrake:{value}"));
        }
        fn car_set_auto_gearing(&mut self, value: bool) {
            self.events.push(format!("auto_gearing:{value}"));
        }
        fn car_set_gear(&mut self, gear: i32) {
            self.car.gear = gear;
            self.events.push(format!("gear:{gear}"));
        }
        fn car_set_engine_on(&mut self, on: bool, instant: bool) {
            self.events.push(format!("engine:{on}:{instant}"));
        }
        fn car_set_indicator_auto(&mut self, value: bool) {
            self.events.push(format!("ind_auto:{value}"));
        }
        fn car_set_light_r(&mut self, value: bool) {
            self.events.push(format!("light_r:{value}"));
        }
        fn car_set_light_l(&mut self, value: bool) {
            self.events.push(format!("light_l:{value}"));
        }
        fn car_set_indicator_l(&mut self, value: bool) {
            self.events.push(format!("ind_l:{value}"));
        }
        fn car_set_brake_light_auto(&mut self, value: bool) {
            self.events.push(format!("brake_light_auto:{value}"));
        }
        fn car_set_light(&mut self, value: bool) {
            self.events.push(format!("light:{value}"));
        }
        fn car_set_horn(&mut self, value: bool) {
            self.events.push(format!("horn:{value}"));
        }
        fn car_set_analog_inputs(&mut self, a: bool, b: bool, c: bool, d: bool) {
            self.events.push(format!("analog:{a}:{b}:{c}:{d}"));
        }
        fn car_set_speed_limit(&mut self, limit: f32) {
            self.events.push(format!("speed_limit:{limit}"));
        }
        fn car_set_steering_linearity(&mut self, value: f32) {
            self.events.push(format!("steer_lin:{value}"));
        }
        fn car_set_power(&mut self, power: f32, _auto: bool) {
            self.last_power = Some(power);
        }
        fn car_set_brake(&mut self, brake: f32) {
            self.last_brake = Some(brake);
        }
        fn car_set_steer(&mut self, steer: f32) {
            self.last_steer = Some(steer);
        }
        fn car_set_grip_bonus(&mut self, bonus: f32) {
            self.events.push(format!("grip_bonus:{bonus}"));
        }
        fn car_set_driver_power_coeff(&mut self, coeff: f32) {
            self.events.push(format!("power_coeff:{coeff}"));
        }
        fn car_set_traction_control(&mut self, gear: i32, stability: bool) {
            self.events.push(format!("tc:{gear}:{stability}"));
        }
        fn fill_start_values(&mut self, _driver: &mut AiDriverFullState, _time: u32, _first: bool) {
        }
        fn optimize_next_checkpoints(&mut self, _driver: &mut AiDriverFullState) {}
        fn nevim_jak_to_nazvat(&mut self, _driver: &mut AiDriverFullState) {}
        fn tak_na_cem_to_ubrzdim(&mut self, _driver: &mut AiDriverFullState) {}
        fn last_route_in_brake_path_plus_tolerance(
            &mut self,
            _driver: &mut AiDriverFullState,
            _tolerance: f32,
        ) {
        }
        fn min_s_old(&mut self, _driver: &mut AiDriverFullState, _dt_sec: f32) {}
        fn last_route_in_brake_path(&mut self, _driver: &mut AiDriverFullState) -> f32 {
            self.brake_dist_ret
        }
        fn min_v(&mut self, _driver: &mut AiDriverFullState) {}
        fn path_correction(&mut self, _driver: &mut AiDriverFullState) {}
        fn prejezd_z_pruhu_do_pruhu_a_parkovani(&mut self, _driver: &mut AiDriverFullState) {}
        fn predvidaci_koule_prip_prejezdu_mezi_pruhy(&mut self, _driver: &mut AiDriverFullState) {}
        fn predvidaci_kolize(&mut self, _driver: &mut AiDriverFullState, _look_dist: f32) {}
        fn sniz_rychlost_v_zatacce(&mut self, _driver: &mut AiDriverFullState) -> bool {
            self.corner_slow
        }
        fn uteklo_prase_zase(&mut self, _driver: &mut AiDriverFullState) {}
        fn zatoc(&mut self, _driver: &mut AiDriverFullState) {}
        fn do_lights(&mut self, _driver: &mut AiDriverFullState, _time: u32, _braking: f32) {
            self.events.push("do_lights".to_string());
        }
        fn do_sounds(&mut self, _driver: &mut AiDriverFullState, _time: u32) {
            self.events.push("do_sounds".to_string());
        }
        fn test_line_h_static(&mut self, _from: [f32; 3], _dir: [f32; 3]) -> Option<[f32; 3]> {
            self.wall_hit
        }
        fn test_sphere_b(&mut self, _from: [f32; 3], _dir: [f32; 3], _radius: f32) -> bool {
            self.sphere_hit
        }
        fn test_line_v(&mut self, _from: [f32; 3], _dir: [f32; 3]) -> Option<[f32; 3]> {
            self.ground_hit
        }
        fn next_rand(&mut self) -> u32 {
            self.rand_state = self.rand_state.wrapping_mul(1103515245).wrapping_add(12345);
            self.rand_state >> 16
        }
    }

    #[test]
    fn rva_3c4f0_full_tick_guards_and_traffic_semaphore_oncoming_park() {
        // C_driver::Tick GAME RVA 0x3c4f0 (VA 0x43c4f0), mafia-re c894500
        // game/ai/C_driver.cpp:163-375 & 722-739.
        let mut backend = MockDriverBackend::default();
        let mut driver = AiDriverFullState::new();
        driver.car = AiDriverSubject::from_word(0x55);

        // Empty path returns false.
        assert!(!ai_driver_tick(&mut driver, 16, &mut backend));
        assert_eq!(driver.num_nodes, 0);

        // Traffic mode: red semaphore stops max_speed, oncoming generates flash/horn and sets negative drive_time.
        driver.path = vec![
            AiDriverNode {
                semaphore_phase: Some(0), // RED
                ..Default::default()
            },
            AiDriverNode {
                road_node: 0,
                ..Default::default()
            },
        ];
        driver.max_speed = 12.0;
        driver.node_distance = 5.0;
        driver.brake_distance = 10.0;
        driver.to_target = [0.0, 0.0, 4.0];
        driver.car_pos = [0.0, 0.0, 0.0];
        driver.target_pos = [0.0, 0.0, 10.0];
        driver.state = DRIVER_STATE_SIGNAL_LEFT | DRIVER_STATE_ONCOMING;
        driver.blocking_car_is_player = true;
        backend.car.speed = 1.0;

        assert!(ai_driver_tick(&mut driver, 20, &mut backend));
        assert_eq!(driver.max_speed, 0.0);
        assert_ne!(driver.signals & DRIVER_SIGNAL_LEFT, 0);
        assert_ne!(driver.signals & DRIVER_SIGNAL_FLASH, 0);
        assert_ne!(driver.signals & DRIVER_SIGNAL_HORN, 0);
        assert!(driver.lights_flash.count >= 2);
        assert!(driver.horn_flash.count >= 2);
        assert_eq!(driver.drive_time, -3000);
        // Because drive_time <= 0, power is gated to 0.0.
        assert_eq!(backend.last_power, Some(0.0));

        // Parking shut-down when stopped under DRIVER_ORDER_PARK returns true early.
        backend.events.clear();
        driver.state = DRIVER_STATE_PARKING;
        driver.traffic_orders = DRIVER_ORDER_PARK;
        backend.car.speed = 0.05;
        assert!(ai_driver_tick(&mut driver, 16, &mut backend));
        assert_ne!(driver.flags & DRIVER_FLAGS_PARKED, 0);
        assert!(backend.events.iter().any(|e| e == "engine:false:false"));
    }

    #[test]
    fn rva_3c4f0_full_tick_chase_race_and_reverse_to_node() {
        // C_driver::Tick Chase, Race, and REVERSE_TO_NODE branches
        // (game/ai/C_driver.cpp:178-229, 376-739).
        let mut backend = MockDriverBackend {
            corner_slow: true,
            wall_hit: Some([0.0, 0.0, 1.0]),
            ..Default::default()
        };
        backend.car.speed = 15.0;
        backend.car.hit_front_static = false;

        // Chase mode: 1.5x max_speed, handbrake on corner slow, wall hit sets brake = 1.0.
        let mut chase = AiDriverFullState::new();
        chase.car = AiDriverSubject::from_word(0x77);
        chase.mode = DRIVER_MODE_CHASE;
        chase.max_speed = 10.0;
        chase.end_speed = 100.0;
        chase.path = vec![AiDriverNode::default(), AiDriverNode::default()];
        assert!(ai_driver_tick(&mut chase, 16, &mut backend));
        assert_eq!(chase.max_speed, 15.0);
        assert_eq!(chase.clear_time, 0);
        assert_eq!(chase.brake, 1.0);
        assert!(backend.events.iter().any(|e| e == "handbrake:true"));

        // Chase stuck front-hit inserts 2 back-out nodes and sets REVERSE_TO_NODE.
        backend.events.clear();
        backend.wall_hit = None;
        backend.sphere_hit = false;
        backend.car.hit_front_static = true;
        backend.car.speed = 0.5;
        backend.car.gear = 1;
        chase.to_target = [0.0, 0.0, 5.0];
        assert!(ai_driver_tick(&mut chase, 16, &mut backend));
        assert_eq!(chase.path.len(), 4);
        assert_ne!(chase.state & DRIVER_STATE_REVERSE_TO_NODE, 0);
        assert_ne!(chase.flags & DRIVER_FLAGS_INSERTED_NODE, 0);

        // Next tick runs REVERSE_TO_NODE and exits when hit_rear_static && gear == -1.
        backend.car.hit_rear_static = true;
        assert!(ai_driver_tick(&mut chase, 25, &mut backend));
        assert_eq!(chase.state & DRIVER_STATE_REVERSE_TO_NODE, 0);
        assert_eq!(chase.path.len(), 3);
        assert_eq!(chase.moving_time, 25);

        // Race mode sets grip bonus, power coeff, and traction control.
        let mut race_backend = MockDriverBackend::default();
        race_backend.car.rendered = false;
        let mut race = AiDriverFullState::new();
        race.car = AiDriverSubject::from_word(0x88);
        race.mode = DRIVER_MODE_RACE;
        race.hidden_power_coeff = 0.85;
        race.path = vec![AiDriverNode::default()];
        assert!(ai_driver_tick(&mut race, 16, &mut race_backend));
        assert!(race_backend.events.iter().any(|e| e == "grip_bonus:0.3"));
        assert!(race_backend.events.iter().any(|e| e == "power_coeff:0.85"));
        assert!(race_backend.events.iter().any(|e| e == "tc:0:true"));
        assert_eq!(race_backend.last_power, Some(1.0));
    }
}
