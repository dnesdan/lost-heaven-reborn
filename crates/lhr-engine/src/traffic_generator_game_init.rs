//! `C_traffic_generator::GameInit` and the `C_traffic_element::CreateModel`
//! it calls, over the live actor world, the model arena (frames, actor slots
//! and the driver's poses), the session's frame-actor buffer and model cache,
//! the game's CRT random stream and the generators' statics, with the host
//! release of what `GameInit` made.
//!
//! Game.exe 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27:
//! - `C_traffic_generator::GameInit` GAME 0x44e500 (mafia-re c894500
//!   game/ai/C_person_traffic.cpp:585-653, 100%; also read on the binary
//!   with llvm-objdump 0x44e500-0x44e7eb);
//! - `C_traffic_element::CreateModel` GAME 0x456a40 (mafia-re c894500
//!   game/ai/C_person_traffic.cpp:3016-3092, 95.57%, so read on the binary
//!   with llvm-objdump 0x456a40-0x456e9d);
//! - the element constructor GAME 0x4513a0 (mafia-re c894500
//!   game/ai/C_person_traffic.cpp:1597-1604) as the array `new` runs it
//!   (eh vector constructor GAME 0x611105, 0x200 bytes each, the count word
//!   first): it stores `generator`, `active`, `frame` and `machine`, and the
//!   embedded collision and using-object constructors clear the collision
//!   and the using object's matrix, frame, actor, sector, scripted byte and
//!   item. `scale`, `model_type`, `base`, `neck` and `max_dist` stay the
//!   allocation's bytes until `CreateModel` or `GameInit` stores them.
//!
//! HOST POLICY (not native behaviour): `GameInit`'s police test reads
//! `model_type[2]` whether or not `CreateModel` stored it. When it did not
//! (the cache `Open` failed with a native result word, there is no "back1"
//! child, or the back1 property is not six characters), the rewrite reads
//! the unwritten bytes as 0 through [`unwritten_model_type_host_policy`];
//! natively they are leftover heap memory and the read is undefined.
//!
//! The binary's spellings this port follows where the reference reads
//! differently: the back1 scale is `fild atoi(&prop[3])` times the binary32
//! 0.01 at 0x62348c (`fmul`, not a division by 100); the three `model_type`
//! bytes are stored after `Update`; `GetWorldPos`/`GetMatrix` refresh a
//! stale world matrix (`flags & 0x20` clear) before each read.
//!
//! Precision: every float operation is one binary32 multiply or add of
//! exact operands. `fild` of the admitted integers (|max_active| at most
//! 2^24, the counts at most 0x7fffff, atoi of three characters) is exact in
//! binary32, so the PC24 register result equals the binary32 one wherever
//! it is finite and normal; outside that range both truncate (`__ftol`,
//! GAME 0x6109d0) to the same low dword.
use super::game_init::{debustize_frame, get_frame_actor, no_shadow_frame, set_frame_actor};
use super::*;
use crate::animation_controller::PoseId;
use crate::frame_transform::{FrameKey, FrameKind};
use crate::game_collision::{
    DynamicCollisionKey, DynamicCollisionMatrix, DynamicCollisionObject, DYNCOLLF_HUMAN,
    DYNCOLL_OBB,
};
use crate::game_housekeeping::rnd_mod;
use crate::mission_scene_loading::{
    frm_act_buff_find_model, frm_act_buff_get_model, FrameActorBufferEntry,
};
use crate::model_loading::{ModelArena, ModelKey};
use crate::native_precision::{add, mul};
use crate::native_transform::{ftol_low_word, SMatrix};
use crate::scene_ownership::SceneKey;
use crate::traffic_generator::{
    TrafficGeneratorRatios, TrafficGeneratorStatics, TrafficRecordSlot, TrafficWord,
};
use crate::using_object::{
    GameItem, UsingObjectId, UsingObjectMatrix, UsingObjectRecord, GAMEITEM_SPECIAL_ACTION,
    USING_ACTION_TALK,
};

fn arena_error(stage: &str, error: impl std::fmt::Debug) -> String {
    format!("{stage}: {error:?}")
}

/// `C_traffic_element::model_type[2]` kinds the generators count as police
/// (`IS_POLICE_KIND`, mafia-re c894500 game/ai/C_person_traffic.h:14-20;
/// GAME 0x44e6fc/0x44e701 compare with 1 and 3).
pub fn is_police_kind(kind: u8) -> bool {
    kind == 1 || kind == 3
}

/// HOST POLICY for an undefined native read, not native behaviour: the
/// bytes `C_traffic_element::model_type` (+0x158..+0x15a) reads as when
/// `CreateModel` never stored them. Returns `[0, 0, 0]`.
///
/// Natively those bytes are whatever the heap block held. The element
/// constructor GAME 0x4513a0 never writes +0x158..+0x15a, and `GameInit`'s
/// `new C_traffic_element[n]` (GAME 0x44e631) is `operator new` GAME
/// 0x6106fc -> `_nh_malloc` GAME 0x612d88 -> `_heap_alloc` GAME 0x612db4,
/// which by the heap mode word at 0x6d9ca4 calls one of the CRT's two
/// small-block allocators (GAME 0x617e5c for mode 3 below the threshold at
/// 0x6d9c9c, GAME 0x6188ff for mode 2) or else `HeapAlloc(_crtheap, 0,
/// size)` (`_crtheap` at 0x6d9ca0, KERNEL32!HeapAlloc through the import
/// slot 0x6230d8). The `HeapAlloc` flags word is 0, so no
/// `HEAP_ZERO_MEMORY` (read on the binary with llvm-objdump and
/// llvm-readobj); that the small-block allocators do not zero either is
/// the CRT's design, not read through here. 0 is the value fresh, zeroed Windows
/// pages give; with it the kind is "AAA" and `model_type[2]` is 0, which
/// [`is_police_kind`] does not count: a non-police civilian. Every element
/// that takes this policy is listed in
/// [`TrafficGameInitReport::model_type_policy`].
pub const fn unwritten_model_type_host_policy() -> [u8; 3] {
    [0, 0, 0]
}

/// `C_traffic_element::model_type` (+0x158..+0x15a) as the rewrite holds
/// it: stored by `CreateModel`, or never written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ElementModelType {
    /// `CreateModel` stored these bytes after a six-character back1
    /// property.
    Stored([u8; 3]),
    /// Nothing stored them (natively the heap block's bytes).
    Unwritten,
}

impl ElementModelType {
    /// The bytes `GameInit`'s police test reads: the stored ones, or, for
    /// unwritten bytes, [`unwritten_model_type_host_policy`].
    pub fn read(self) -> [u8; 3] {
        match self {
            Self::Stored(bytes) => bytes,
            Self::Unwritten => unwritten_model_type_host_policy(),
        }
    }
    /// The stored bytes; `None` when unwritten.
    pub fn stored(self) -> Option<[u8; 3]> {
        match self {
            Self::Stored(bytes) => Some(bytes),
            Self::Unwritten => None,
        }
    }
}

/// The largest `max_active` `fild` loads exactly into binary32.
const MAX_EXACT_MAX_ACTIVE: i32 = 1 << 24;
/// The largest element count whose `n * 0x200 + 4` array size and `n * 10`
/// shuffle count stay in 32 bits.
const MAX_ELEMENTS: i64 = 0x7f_ffff;
/// `strcpy` target of CreateModel's property copy: `[esp+0x18]` at
/// 0x456bb4, three registers pushed after `sub esp, 0x4c`, so the last 0x40
/// bytes of the frame, with the return address after them. A property of
/// 0x40 or more characters overruns it.
const BACK1_PROPERTY_BUFFER: usize = 0x40;
/// The binary32 0.01 at GAME 0x62348c (`fmul`, 0x456c01).
const BACK1_SCALE_STEP: f32 = f32::from_bits(0x3c23_d70a);
/// The binary32 0.9 at GAME 0x6236b8 (`fadd`, 0x456cd3).
const SPHERE_LIFT: f32 = 0.9;
/// The binary32 1.15 at GAME 0x624080 (`fmul`, 0x456d24).
const SPHERE_SCALE: f32 = 1.15;
/// The binary32 0.05 at GAME 0x6234e0 (`fcomp`, 0x44e562).
const RATIO_ALL_FLOOR: f32 = 0.05;
/// `try_do_rici` as GameInit stores it (0x84b at 0x44e7ce).
pub(crate) const TRY_DO_RICI_GAME_INIT: i32 = 2123;
/// The name CreateModel gives each pedestrian model (GAME string 0x632714).
pub(crate) const TRAFFIC_ELEMENT_FRAME_NAME: &[u8] = b"p_traff_elem";
/// `ENUMF_ALL` as CreateModel's two `FindChildFrame` calls pass it.
const ENUMF_ALL: u32 = 0xffff;
/// The visual types `base` takes (GAME 0x456b48/0x456b50 compare with
/// these).
use crate::driver_visual_factory::{VISUAL_SINGLEMESH, VISUAL_SINGLEMORPH};
/// The visit budget of the host's `FindChildFrame` walk.
const FIND_CHILD_VISITS: usize = crate::frame_lookup::MAX_LOOKUP_VISITS;

/// `(int)(count * ratio + .5f)` as GameInit spells it for `max_active` and
/// the police (`fild`, `fmul` the ratio, `fadd` the binary32 0.5 at
/// 0x6232fc, `__ftol`). The caller admits `count` exact in binary32.
pub(crate) fn scale_by_ratio(count: i32, ratio: f32) -> i32 {
    ftol_low_word(add(mul(count as f32, ratio), 0.5))
}

/// GameInit's `max_active` (0x44e52e-0x44e571): scaled by `ratio_all`, and
/// raised to 1 when it fell below 1 while `ratio_all > 0.05f` (an ordered
/// compare: a NaN ratio leaves it).
pub(crate) fn game_init_max_active(max_active: i32, ratio_all: f32) -> i32 {
    let scaled = scale_by_ratio(max_active, ratio_all);
    if scaled < 1 && ratio_all > RATIO_ALL_FLOOR {
        1
    } else {
        scaled
    }
}

/// GameInit's element order (0x44e5c6-0x44e620): `order[i] = i`, then
/// `n * 10` times `a = rnd(n)`, `b = rnd(n)` (GAME 0x408450, `rand() % n`
/// for `n >= 1`), each from `rand()` in that order, and `order[a]` swapped
/// with `order[b]`. `rand` is the game's CRT stream (GAME 0x610791).
pub(crate) fn traffic_element_order(
    num_elements: i32,
    rand: &mut dyn FnMut() -> Result<u32, String>,
) -> Result<Vec<i32>, String> {
    if !(1..=MAX_ELEMENTS as i32).contains(&num_elements) {
        return Err(format!(
            "element order for {num_elements} elements is outside the admitted range"
        ));
    }
    let mut order = Vec::new();
    order
        .try_reserve_exact(num_elements as usize)
        .map_err(|error| format!("new int[{num_elements}]: {error}"))?;
    order.extend(0..num_elements);
    for _ in 0..num_elements.wrapping_mul(10) {
        let a = rnd_mod(rand()?, num_elements) as usize;
        let b = rnd_mod(rand()?, num_elements) as usize;
        order.swap(a, b);
    }
    Ok(order)
}

/// MSVC `atoi` (GAME 0x610bf5) over a NUL-free byte string: leading
/// `isspace` bytes (0x09-0x0d, 0x20 in the "C" locale), one optional sign,
/// then decimal digits accumulated with wrapping.
pub(crate) fn crt_atoi(bytes: &[u8]) -> i32 {
    let mut at = 0;
    while at < bytes.len() && matches!(bytes[at], 0x09..=0x0d | 0x20) {
        at += 1;
    }
    let negative = at < bytes.len() && bytes[at] == b'-';
    if at < bytes.len() && matches!(bytes[at], b'-' | b'+') {
        at += 1;
    }
    let mut total = 0i32;
    while at < bytes.len() && bytes[at].is_ascii_digit() {
        total = total
            .wrapping_mul(10)
            .wrapping_add(i32::from(bytes[at] - b'0'));
        at += 1;
    }
    if negative {
        total.wrapping_neg()
    } else {
        total
    }
}

/// What a six-character back1 property gives a pedestrian.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Back1Property {
    /// `atoi(&prop[3])` after `strupr`.
    pub scale_integer: i32,
    /// `prop[i] - 'A'` for the first three characters after `strupr`.
    pub model_type: [u8; 3],
}

/// CreateModel's property read (0x456ba6-0x456c99): the property (NULL is
/// "") copied into its 0x40-byte buffer; only a six-character one is used,
/// upper-cased by `strupr` (GAME 0x610acc; "C" locale: `a`-`z` only). A
/// property that would overrun the buffer refuses.
pub(crate) fn parse_back1_property(property: &[u8]) -> Result<Option<Back1Property>, String> {
    if property.len() >= BACK1_PROPERTY_BUFFER {
        return Err(format!(
            "back1 property of {} bytes overruns CreateModel's 0x40-byte strcpy buffer",
            property.len()
        ));
    }
    if property.len() != 6 {
        return Ok(None);
    }
    let upper: Vec<u8> = property.iter().map(u8::to_ascii_uppercase).collect();
    Ok(Some(Back1Property {
        scale_integer: crt_atoi(&upper[3..]),
        model_type: [0, 1, 2].map(|i| upper[i].wrapping_sub(b'A')),
    }))
}

/// The back1 scale: `fild` of the integer, `fmul` 0.01f, stored binary32.
pub(crate) fn back1_scale(scale_integer: i32) -> f32 {
    mul(scale_integer as f32, BACK1_SCALE_STEP)
}

/// One `C_traffic_element` (0x200 bytes; mafia-re c894500
/// game/ai/C_person_traffic.h:22-499, names mafia-re's) as far as the constructor,
/// `CreateModel` and `GameInit` define it. `None` in an `Option` member is
/// storage nothing stored yet (the allocation's bytes), never a value.
#[derive(Debug)]
pub struct TrafficElement {
    /// +0x4, NULL from the constructor.
    pub(crate) generator: Option<ActorReferenceId>,
    /// +0xc.
    pub(crate) active: bool,
    /// +0x40, the pedestrian's model (NULL from the constructor, and again
    /// after a failed cache `Open`).
    pub(crate) frame: Option<ModelKey>,
    /// +0xb8, the "base" visual (`Some(None)` is a stored NULL).
    pub(crate) base: Option<Option<FrameReferenceId>>,
    /// +0x184, the pose `CreatePose` made for the neck; the element holds
    /// one reference.
    pub(crate) neck: Option<PoseId>,
    /// +0x154.
    pub(crate) scale: Option<f32>,
    /// +0x158..+0x15a; read through [`ElementModelType::read`].
    pub(crate) model_type: ElementModelType,
    /// +0x48, the generator's `max_dist` bits.
    pub(crate) max_dist: Option<u32>,
    /// +0x1a5.
    pub(crate) made_human: Option<bool>,
    /// +0xc4, cleared by the constructor; never inserted by CreateModel.
    pub(crate) coll: DynamicCollisionObject,
    /// +0x10c.
    pub(crate) inv_matrix: Option<SMatrix>,
    /// +0x1bc, set whole by CreateModel (the sector and scripted byte keep
    /// the constructor's zero); never `AddObject`ed by it.
    pub(crate) using_object: Option<UsingObjectRecord>,
}

impl TrafficElement {
    fn constructed(generator: ActorReferenceId, index: u32) -> Self {
        Self {
            generator: None,
            active: false,
            frame: None,
            base: None,
            neck: None,
            scale: None,
            model_type: ElementModelType::Unwritten,
            max_dist: None,
            made_human: None,
            coll: DynamicCollisionObject::zeroed(DynamicCollisionKey::Actor {
                actor: generator,
                slot: index + 1,
            }),
            inv_matrix: None,
            using_object: None,
        }
    }
    pub fn generator(&self) -> Option<ActorReferenceId> {
        self.generator
    }
    pub fn active(&self) -> bool {
        self.active
    }
    pub fn frame(&self) -> Option<ModelKey> {
        self.frame
    }
    pub fn base(&self) -> Option<Option<FrameReferenceId>> {
        self.base
    }
    pub fn neck(&self) -> Option<PoseId> {
        self.neck
    }
    pub fn scale(&self) -> Option<f32> {
        self.scale
    }
    pub fn model_type(&self) -> ElementModelType {
        self.model_type
    }
    pub fn max_dist(&self) -> Option<u32> {
        self.max_dist
    }
    pub fn made_human(&self) -> Option<bool> {
        self.made_human
    }
    pub fn coll(&self) -> &DynamicCollisionObject {
        &self.coll
    }
    pub fn inv_matrix(&self) -> Option<&SMatrix> {
        self.inv_matrix.as_ref()
    }
    pub fn using_object(&self) -> Option<&UsingObjectRecord> {
        self.using_object.as_ref()
    }
}

/// What GameInit stored into the generator's own members; `None` is a
/// member it has not stored (yet). A stored member supersedes the
/// constructor-untouched seed word it names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TrafficGeneratorGameInit {
    /// +0x78 (`active`), seed `word_78`'s first byte.
    pub active: Option<bool>,
    /// +0xac (`max_active_orig`), seed `words_ac_b4[0]`.
    pub max_active_orig: Option<i32>,
    /// +0x80 (`num_active`) and +0x84 (`num_elements`), seed `words_80_84`.
    pub num_active: Option<i32>,
    pub num_elements: Option<i32>,
    /// +0xb0 (`next_try`) and +0xb4 (`police_last`), seed
    /// `words_ac_b4[1..]`.
    pub next_try: Option<i32>,
    pub police_last: Option<i32>,
}

/// What one CreateModel call did (diagnostics).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrafficCreateModelCall {
    /// The element index (`order[num_elements]`).
    pub element: u32,
    /// The model name passed.
    pub name: Vec<u8>,
    /// Whether the model came back from the frame-actor buffer.
    pub from_buffer: bool,
    /// The cache `Open` result, when it ran.
    pub open_result: Option<i32>,
    /// `SetPose("neck")`'s result, when it ran.
    pub set_pose_result: Option<u32>,
    /// The return value.
    pub created: bool,
}

/// What one GameInit did (diagnostics).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrafficGameInitReport {
    pub generator: Option<ActorReferenceId>,
    /// `max_active` as loaded, then as stored at the end.
    pub max_active_loaded: i32,
    pub max_active: i32,
    /// The element order after the shuffle (empty without elements).
    pub order: Vec<i32>,
    /// The CreateModel calls in call order.
    pub create_models: Vec<TrafficCreateModelCall>,
    /// The police counted, then as scaled by `ratio_police`.
    pub police_counted: i32,
    pub police_scaled: i32,
    pub police_last: i32,
    pub next_try: i32,
    /// The elements whose police test read unwritten `model_type` bytes
    /// through the host policy ([`unwritten_model_type_host_policy`]), with
    /// the model name `CreateModel` was given, in call order.
    pub model_type_policy: Vec<(u32, Vec<u8>)>,
}

/// `model_cache.Open(frame, name, 0, NULL, NULL, NULL)` over the arena: the
/// native result word, or a host stop.
pub type TrafficOpenModel<'a> =
    dyn FnMut(&mut ModelArena, ModelKey, &[u8]) -> Result<i32, String> + 'a;

/// The owners GameInit and CreateModel reach beyond the actor world.
pub struct TrafficGameInitOwners<'a> {
    pub arena: &'a mut ModelArena,
    pub scene: SceneKey,
    /// `C_mission::frame_actor_buffer` (+0xac), read by
    /// `FrmActBuff_GetModel` (GAME 0x5463d0).
    pub frame_actor_buffer: &'a mut Vec<FrameActorBufferEntry>,
    /// `driver->CreateFrame(FRAME_MODEL)` (vtable +0x50).
    pub create_model: &'a mut dyn FnMut(&mut ModelArena) -> Result<ModelKey, String>,
    /// `model_cache.Open(frame, name, 0, NULL, NULL, NULL)` (GAME 0x4087e0):
    /// its native result word, or a host stop.
    pub open_model: &'a mut TrafficOpenModel<'a>,
    /// The game's CRT `rand()` (GAME 0x610791).
    pub rand: &'a mut dyn FnMut() -> Result<u32, String>,
    /// `ratio_all` (0x632638) and `ratio_police` (0x63263c), read where
    /// GameInit reads them.
    pub ratios: &'a TrafficGeneratorRatios,
    pub statics: &'a mut TrafficGeneratorStatics,
    /// `act_mission->GetGame()->GetDonOcas()` (`[game+0x2a1c]`).
    pub don_ocas: Option<ActorReferenceId>,
}

/// What the host release took back from one generator.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TrafficGameInitRelease {
    pub elements: usize,
    pub models: usize,
    pub actor_slots: usize,
    pub poses: usize,
}

fn known_i32(word: &TrafficWord, what: &str) -> Result<i32, String> {
    word.bits()
        .map(|bits| bits as i32)
        .ok_or_else(|| format!("C_traffic_generator {what} was never stored"))
}

fn record_name(slot: Option<&TrafficRecordSlot>, model: usize) -> Result<Vec<u8>, String> {
    let record = match slot {
        Some(TrafficRecordSlot::Owned(record)) => record,
        other => {
            return Err(format!(
                "C_traffic_generator models[{model}] is not a live name ({other:?})"
            ))
        }
    };
    let mut name = Vec::new();
    for byte in record.bytes() {
        match byte {
            Some(0) => return Ok(name),
            Some(byte) => name.push(*byte),
            None => {
                return Err(format!(
                    "C_traffic_generator models[{model}] reads an unwritten byte before its NUL"
                ))
            }
        }
    }
    Err(format!(
        "C_traffic_generator models[{model}] has no NUL within its 17 bytes"
    ))
}

impl ActorWorld {
    fn traffic_state(&self, actor: ActorReferenceId) -> Result<&TrafficGeneratorState, String> {
        self.traffic_generator(actor)
            .map_err(|error| arena_error("C_traffic_generator", error))
    }

    fn traffic_state_mut(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<&mut TrafficGeneratorState, String> {
        let i = self
            .index(actor)
            .map_err(|error| arena_error("C_traffic_generator", error))?;
        self.actors[i]
            .traffic
            .as_mut()
            .ok_or_else(|| "C_traffic_generator: not a traffic generator".to_string())
    }

    fn traffic_model_count(&self, actor: ActorReferenceId, model: usize) -> Result<i32, String> {
        self.traffic_state(actor)?
            .weights
            .as_ref()
            .and_then(|weights| weights.word(model))
            .map(|word| word as i32)
            .ok_or_else(|| format!("C_traffic_generator model_counts[{model}] is not readable"))
    }

    fn traffic_model_name(&self, actor: ActorReferenceId, model: usize) -> Result<Vec<u8>, String> {
        let records =
            self.traffic_state(actor)?.records.as_ref().ok_or_else(|| {
                format!("C_traffic_generator models is NULL (models[{model}] read)")
            })?;
        record_name(records.records().get(model), model)
    }

    /// What `C_traffic_generator::GameInit` reads, checked with no effect:
    /// the base `C_actor::GameInit` admission; `num_models`, `max_active`
    /// (exact in binary32) and, for each model, its count (none negative,
    /// their sum at most 0x7fffff, so the array sizes stay in 32 bits) and,
    /// for each model with a positive count, a NUL-terminated name;
    /// `max_dist` when an element will be made; and no element array from
    /// an earlier GameInit. Returns the element count.
    pub fn traffic_generator_game_init_admission(
        &self,
        arena: &ModelArena,
        actor: ActorReferenceId,
    ) -> Result<i32, String> {
        self.base_game_init_admission(arena, actor)?;
        let state = self.traffic_state(actor)?;
        if state.elements.is_some() || state.game_init != TrafficGeneratorGameInit::default() {
            return Err("C_traffic_generator::GameInit already ran on this generator".into());
        }
        let num_models = known_i32(&state.count, "num_models")?;
        let max_active = known_i32(&state.total, "max_active")?;
        if !(-MAX_EXACT_MAX_ACTIVE..=MAX_EXACT_MAX_ACTIVE).contains(&max_active) {
            return Err(format!(
                "C_traffic_generator max_active {max_active} is not exact in binary32"
            ));
        }
        let mut total = 0i64;
        for model in 0..num_models.max(0) as usize {
            let count = self.traffic_model_count(actor, model)?;
            if count < 0 {
                return Err(format!(
                    "C_traffic_generator model_counts[{model}] is {count}: a negative count makes the element loop index past its array"
                ));
            }
            if count > 0 {
                self.traffic_model_name(actor, model)?;
            }
            total += i64::from(count);
            if total > MAX_ELEMENTS {
                return Err(format!(
                    "C_traffic_generator counts sum past {MAX_ELEMENTS} elements"
                ));
            }
        }
        if total > 0 {
            state
                .max_dist_bits()
                .ok_or("C_traffic_generator max_dist was never stored")?;
        }
        Ok(total as i32)
    }

    /// GAME 0x44e500 `C_traffic_generator::GameInit`, in binary order:
    /// - `taxi_timer = 0`, `active = false`, `C_actor::GameInit`;
    /// - `max_active_orig = max_active`, `max_active` scaled by `ratio_all`
    ///   (see [`game_init_max_active`]); `num_active`, `num_elements` and
    ///   `t_horn` cleared;
    /// - `num_elements` the wrapping sum of the model counts; when nonzero
    ///   the element order (see [`traffic_element_order`]), `new
    ///   C_traffic_element[n]`, then per model and per count (both reread)
    ///   `CreateModel(models[m], this)` on `elements[order[k]]` (see
    ///   [`Self::traffic_element_create_model`]), `max_dist` and
    ///   `made_human = false` stored, and a police kind counted;
    /// - the police scaled by `ratio_police`, `police_last` the last police
    ///   element kept within that count (scanning from 0, `num_elements`
    ///   read once); `max_active` capped at `num_elements`; `next_try =
    ///   max_active`, at most `num_elements - 1`;
    /// - `t_scream = 0`, `first_frame = true`, `try_do_rici = 2123`,
    ///   `all_visible = true`.
    ///
    /// Natively the return value of CreateModel is ignored and the police
    /// test reads `model_type[2]` whatever CreateModel stored; a model that
    /// failed to load, or whose back1 property is missing or not six
    /// characters, leaves that byte the heap block's. HOST POLICY, not
    /// native behaviour: those reads go through
    /// [`unwritten_model_type_host_policy`] (0, not police) and each such
    /// element is listed in the report. Host stops keep the effects made
    /// so far.
    pub fn traffic_generator_game_init(
        &mut self,
        owners: &mut TrafficGameInitOwners<'_>,
        actor: ActorReferenceId,
    ) -> Result<TrafficGameInitReport, String> {
        self.traffic_generator_game_init_admission(owners.arena, actor)?;
        let mut report = TrafficGameInitReport {
            generator: Some(actor),
            ..Default::default()
        };
        owners.statics.store_game_init_taxi_timer();
        self.traffic_state_mut(actor)?.game_init.active = Some(false);
        self.base_game_init(owners.arena, owners.scene, actor)?;
        let loaded = known_i32(&self.traffic_state(actor)?.total, "max_active")?;
        report.max_active_loaded = loaded;
        let ratio_all = f32::from_bits(owners.ratios.all_bits);
        {
            let state = self.traffic_state_mut(actor)?;
            state.game_init.max_active_orig = Some(loaded);
            state.total = TrafficWord::known(game_init_max_active(loaded, ratio_all) as u32);
            state.game_init.num_active = Some(0);
            state.game_init.num_elements = Some(0);
        }
        owners.statics.store_game_init_t_horn();
        let num_models = known_i32(&self.traffic_state(actor)?.count, "num_models")?;
        let mut num_elements = 0i32;
        for model in 0..num_models.max(0) as usize {
            num_elements = num_elements.wrapping_add(self.traffic_model_count(actor, model)?);
            self.traffic_state_mut(actor)?.game_init.num_elements = Some(num_elements);
        }
        let mut police = 0i32;
        if num_elements != 0 {
            let order = traffic_element_order(num_elements, owners.rand)?;
            report.order = order.clone();
            let mut elements = Vec::new();
            elements
                .try_reserve_exact(num_elements as usize)
                .map_err(|error| format!("new C_traffic_element[{num_elements}]: {error}"))?;
            for index in 0..num_elements as u32 {
                elements.push(TrafficElement::constructed(actor, index));
            }
            {
                let state = self.traffic_state_mut(actor)?;
                state.elements = Some(elements);
                state.game_init.num_elements = Some(0);
            }
            let mut made = 0i32;
            let mut model = 0usize;
            loop {
                let num_models = known_i32(&self.traffic_state(actor)?.count, "num_models")?;
                if model as i64 >= i64::from(num_models) {
                    break;
                }
                let mut k = 0i32;
                while k < self.traffic_model_count(actor, model)? {
                    let slot = *order.get(made as usize).ok_or_else(|| {
                        format!("order[{made}] is past the {num_elements}-element array")
                    })? as u32;
                    let name = self.traffic_model_name(actor, model)?;
                    let call = self.traffic_element_create_model(owners, actor, slot, &name)?;
                    report.create_models.push(call);
                    let max_dist = self
                        .traffic_state(actor)?
                        .max_dist_bits()
                        .ok_or("C_traffic_generator max_dist was never stored")?;
                    let element = self.traffic_element_mut(actor, slot)?;
                    element.max_dist = Some(max_dist);
                    element.made_human = Some(false);
                    let model_type = element.model_type;
                    if model_type == ElementModelType::Unwritten {
                        report.model_type_policy.push((slot, name.clone()));
                    }
                    // HOST POLICY for unwritten bytes (see
                    // `unwritten_model_type_host_policy`).
                    let kind = model_type.read()[2];
                    if is_police_kind(kind) {
                        police = police.wrapping_add(1);
                    }
                    made = made.wrapping_add(1);
                    self.traffic_state_mut(actor)?.game_init.num_elements = Some(made);
                    k += 1;
                }
                model += 1;
            }
        }
        report.police_counted = police;
        let ratio_police = f32::from_bits(owners.ratios.police_bits);
        let mut police = scale_by_ratio(police, ratio_police);
        report.police_scaled = police;
        let num_elements = self
            .traffic_state(actor)?
            .game_init
            .num_elements
            .ok_or("num_elements was never stored")?;
        self.traffic_state_mut(actor)?.game_init.police_last = Some(-1);
        let mut j = 0i32;
        while j < num_elements && police >= 1 {
            // HOST POLICY for unwritten bytes (see
            // `unwritten_model_type_host_policy`).
            let kind = self.traffic_element(actor, j as u32)?.model_type.read()[2];
            if is_police_kind(kind) {
                self.traffic_state_mut(actor)?.game_init.police_last = Some(j);
                police -= 1;
            }
            j += 1;
        }
        let state = self.traffic_state_mut(actor)?;
        let mut max_active = known_i32(&state.total, "max_active")?;
        if max_active > num_elements {
            max_active = num_elements;
            state.total = TrafficWord::known(max_active as u32);
        }
        let mut next_try = max_active;
        state.game_init.next_try = Some(next_try);
        if next_try >= num_elements {
            next_try = num_elements.wrapping_sub(1);
            state.game_init.next_try = Some(next_try);
        }
        report.police_last = state.game_init.police_last.unwrap_or(-1);
        owners.statics.store_game_init_end();
        report.max_active = max_active;
        report.next_try = next_try;
        Ok(report)
    }

    fn traffic_element(
        &self,
        actor: ActorReferenceId,
        index: u32,
    ) -> Result<&TrafficElement, String> {
        self.traffic_state(actor)?
            .elements
            .as_ref()
            .and_then(|elements| elements.get(index as usize))
            .ok_or_else(|| format!("C_traffic_generator elements[{index}] is not allocated"))
    }

    fn traffic_element_mut(
        &mut self,
        actor: ActorReferenceId,
        index: u32,
    ) -> Result<&mut TrafficElement, String> {
        self.traffic_state_mut(actor)?
            .elements
            .as_mut()
            .and_then(|elements| elements.get_mut(index as usize))
            .ok_or_else(|| format!("C_traffic_generator elements[{index}] is not allocated"))
    }

    /// GAME 0x456a40 `C_traffic_element::CreateModel(name, gen)` on
    /// `elements[index]`, in binary order:
    /// - `active = false`, `generator = gen`;
    /// - `frame = FrmActBuff_GetModel(name)`; else `CreateFrame(FRAME_MODEL)`
    ///   and `model_cache.Open`, whose nonzero result releases the frame,
    ///   stores NULL and returns false;
    /// - `SetName("p_traff_elem")` (the model's, LS3DF 0x33b30),
    ///   `SetOn(false)`, `DebustizeFrame`, `NoShadowFrame`;
    /// - `new C_actor *` holding `gen`, stored by the inline `SetFrameActor`;
    /// - `base` NULL, then the "base" child (`FindChildFrame`, `ENUMF_ALL`)
    ///   when it is a visual of type SNGM or SMMR;
    /// - `neck = CreatePose()` (LS3DF 0x19320), `SetPose("neck", neck)`
    ///   (LS3DF 0x34210; it makes the model's interpolator set, and a hit
    ///   retains the pose), result ignored;
    /// - `scale = 1.0f`; with a "back1" child whose property is six
    ///   characters (see [`parse_back1_property`]): `scale` from its
    ///   digits, the inline `SetScale` (LS3DF `S_quat::Make(matrix)` when
    ///   the rotation is stale, flags `& 0xfffffecb | 0x40000008`), `Update`,
    ///   then `model_type`;
    /// - the collision cleared, `DYNCOLL_OBB`, the sphere at the world
    ///   position 0.9 higher with radius `scale * 1.15f`, the box
    ///   (-0.5, 0, -0.5)-(0.5, 1.8, 0.5), `matrix` the frame's world matrix,
    ///   `inv_matrix` its inverse (LS3DF `S_matrix::Inverse`, result
    ///   ignored), `owner` don_ocas, `DYNCOLLF_HUMAN`, the frame;
    /// - the using object: pos (0, 1, 0), radius_sq 0.7f, the frame's world
    ///   matrix, flags 0, the frame, don_ocas, item `GAMEITEM_SPECIAL_ACTION`
    ///   with `USING_ACTION_TALK` pointing back at the object;
    /// - returns true.
    ///
    /// Host stops (an arena fault, a model that cannot be opened by the
    /// host loader) return an error and keep the effects made so far.
    pub(crate) fn traffic_element_create_model(
        &mut self,
        owners: &mut TrafficGameInitOwners<'_>,
        actor: ActorReferenceId,
        index: u32,
        name: &[u8],
    ) -> Result<TrafficCreateModelCall, String> {
        let mut call = TrafficCreateModelCall {
            element: index,
            name: name.to_vec(),
            from_buffer: false,
            open_result: None,
            set_pose_result: None,
            created: false,
        };
        {
            let element = self.traffic_element_mut(actor, index)?;
            element.active = false;
            element.generator = Some(actor);
        }
        let arena = &mut *owners.arena;
        // The entry is read before FrmActBuff_GetModel takes it, so a host
        // refusal leaves the model in the buffer rather than orphaned.
        let buffered = frm_act_buff_find_model(owners.frame_actor_buffer, name)
            .map(|index| owners.frame_actor_buffer[index].frame);
        let model = match buffered {
            Some(root) => {
                let model = arena
                    .model_by_root(root)
                    .map_err(|error| arena_error("FrmActBuff_GetModel", error))?;
                frm_act_buff_get_model(owners.frame_actor_buffer, name);
                call.from_buffer = true;
                self.traffic_element_mut(actor, index)?.frame = Some(model);
                model
            }
            None => {
                let model = (owners.create_model)(arena)
                    .map_err(|error| format!("CreateFrame(FRAME_MODEL): {error}"))?;
                self.traffic_element_mut(actor, index)?.frame = Some(model);
                let result = (owners.open_model)(arena, model, name).map_err(|error| {
                    format!(
                        "model_cache.Open({:?}): {error}",
                        String::from_utf8_lossy(name)
                    )
                })?;
                call.open_result = Some(result);
                if result != 0 {
                    arena
                        .release(model.root())
                        .map_err(|error| arena_error("frame->Release", error))?;
                    self.traffic_element_mut(actor, index)?.frame = None;
                    return Ok(call);
                }
                model
            }
        };
        let root = model.root();
        let reference = arena.lookup_reference(root);
        arena
            .rename_original_model(model, Some(TRAFFIC_ELEMENT_FRAME_NAME))
            .map_err(|error| arena_error("SetName", error))?;
        arena
            .set_frame_on(root, 0)
            .map_err(|error| arena_error("SetOn", error))?;
        debustize_frame(arena, Some(root))?;
        no_shadow_frame(arena, Some(root))?;
        let slot = arena
            .create_actor_data_record(Some(actor))
            .map_err(|error| arena_error("new C_actor *", error))?;
        if let Err(error) = set_frame_actor(arena, root, Some(slot)) {
            // The slot was never stored: retire it rather than orphan it.
            let stored = get_frame_actor(arena, root).ok().flatten() == Some(slot);
            if arena.actor_data_record(slot).is_ok() && !stored {
                arena
                    .retire_actor_data_record(slot)
                    .map_err(|error| arena_error("new C_actor * cleanup", error))?;
            }
            return Err(error);
        }
        self.traffic_element_mut(actor, index)?.base = Some(None);
        let base = crate::frame_lookup::find_child_frame(
            arena,
            root,
            Some(b"base"),
            ENUMF_ALL,
            FIND_CHILD_VISITS,
        )
        .map_err(|error| arena_error("FindChildFrame(base)", error))?;
        if let Some(base) = base {
            if single_visual_type(arena, base)? {
                self.traffic_element_mut(actor, index)?.base =
                    Some(Some(arena.lookup_reference(base)));
            }
        }
        let neck = arena
            .poses
            .create_pose()
            .map_err(|error| arena_error("CreatePose", error))?;
        self.traffic_element_mut(actor, index)?.neck = Some(neck);
        call.set_pose_result = Some(
            arena
                .set_model_pose_named_host(model, b"neck", neck)
                .map_err(|error| arena_error("SetPose(neck)", error))?,
        );
        let mut scale = 1.0f32;
        self.traffic_element_mut(actor, index)?.scale = Some(scale);
        let back = crate::frame_lookup::find_child_frame(
            arena,
            root,
            Some(b"back1"),
            ENUMF_ALL,
            FIND_CHILD_VISITS,
        )
        .map_err(|error| arena_error("FindChildFrame(back1)", error))?;
        if let Some(back) = back {
            let property = arena
                .frame_property_or_empty(back)
                .map_err(|error| arena_error("GetProperty", error))?
                .to_vec();
            if let Some(parsed) = parse_back1_property(&property)? {
                scale = back1_scale(parsed.scale_integer);
                self.traffic_element_mut(actor, index)?.scale = Some(scale);
                arena
                    .graph
                    .assign_scale(root, [scale; 3])
                    .map_err(|error| arena_error("SetScale", error))?;
                arena
                    .update_frame(root)
                    .map_err(|error| arena_error("Update", error))?;
                self.traffic_element_mut(actor, index)?.model_type =
                    ElementModelType::Stored(parsed.model_type);
            }
        }
        let don_ocas = owners.don_ocas;
        let position = arena
            .frame_world_position(root)
            .map_err(|error| arena_error("GetWorldPos", error))?;
        let world = arena
            .world_matrix(root)
            .map_err(|error| arena_error("GetMatrix", error))?;
        let (inverse, _) = world
            .inverse()
            .map_err(|error| arena_error("S_matrix::Inverse", error))?;
        let element = self.traffic_element_mut(actor, index)?;
        let coll = &mut element.coll;
        coll.clear();
        coll.kind = DYNCOLL_OBB;
        coll.sphere_pos = [position[0], add(position[1], SPHERE_LIFT), position[2]];
        coll.bbox[0] = [-0.5, 0.0, -0.5];
        coll.sphere_radius = mul(scale, SPHERE_SCALE);
        coll.bbox[1] = [0.5, f32::from_bits(0x3fe6_6666), 0.5];
        coll.matrix = Some(DynamicCollisionMatrix::FrameWorld(reference));
        element.inv_matrix = Some(inverse);
        coll.inv_matrix = Some(DynamicCollisionMatrix::TrafficElementInvMatrix {
            generator: actor,
            element: index,
        });
        coll.owner = don_ocas;
        coll.flags = DYNCOLLF_HUMAN;
        coll.frame = Some(reference);
        element.using_object = Some(UsingObjectRecord {
            pos: [0.0, 1.0, 0.0],
            radius_sq: f32::from_bits(0x3f33_3333),
            matrix: Some(UsingObjectMatrix::FrameWorld(reference)),
            flags: 0,
            frame: Some(reference),
            actor: don_ocas,
            sector: None,
            scripted: false,
            item: GameItem {
                id: GAMEITEM_SPECIAL_ACTION,
                ammo_loaded: USING_ACTION_TALK,
                using_object: Some(UsingObjectId::TrafficElement {
                    generator: actor,
                    element: index,
                }),
                ..GameItem::default()
            },
        });
        call.created = true;
        Ok(call)
    }

    /// Host release, not native, of what GameInit made on one generator:
    /// per element in array order, the frame's actor slot cleared (the slot
    /// freed), the model released (its interpolator set releases the neck
    /// pose it retained), then the element's own neck reference; then the
    /// element array. Natively `C_traffic_generator::GameDone` (GAME
    /// 0x44e7f0) stores each model into the frame-actor buffer for the next
    /// mission instead, from `C_game::Done`, which an interrupted `Init`
    /// never reaches.
    pub fn release_traffic_generator_game_init(
        &mut self,
        arena: &mut ModelArena,
        actor: ActorReferenceId,
    ) -> Result<TrafficGameInitRelease, String> {
        let mut released = TrafficGameInitRelease::default();
        let count = self
            .traffic_state(actor)?
            .elements
            .as_ref()
            .map_or(0, Vec::len);
        for index in 0..count as u32 {
            if let Some(model) = self.traffic_element(actor, index)?.frame {
                let root = model.root();
                if get_frame_actor(arena, root)?.is_some() {
                    set_frame_actor(arena, root, None)?;
                    released.actor_slots += 1;
                }
                arena
                    .release(root)
                    .map_err(|error| arena_error("model Release", error))?;
                self.traffic_element_mut(actor, index)?.frame = None;
                released.models += 1;
            }
            if let Some(neck) = self.traffic_element(actor, index)?.neck {
                arena
                    .poses
                    .release(neck)
                    .map_err(|error| arena_error("neck Release", error))?;
                self.traffic_element_mut(actor, index)?.neck = None;
                released.poses += 1;
            }
        }
        if let Some(elements) = self.traffic_state_mut(actor)?.elements.take() {
            released.elements = elements.len();
        }
        Ok(released)
    }

    /// Each model GameInit's loop will pass to CreateModel: its index, name
    /// and count, for the models with a positive count, in loop order (no
    /// effect; the admission has checked the names and counts).
    pub(crate) fn traffic_generator_counted_models(
        &self,
        actor: ActorReferenceId,
    ) -> Result<Vec<(usize, Vec<u8>, i32)>, String> {
        let num_models = known_i32(&self.traffic_state(actor)?.count, "num_models")?;
        let mut models = Vec::new();
        for model in 0..num_models.max(0) as usize {
            let count = self.traffic_model_count(actor, model)?;
            if count > 0 {
                models.push((model, self.traffic_model_name(actor, model)?, count));
            }
        }
        Ok(models)
    }

    /// The generators still holding a GameInit element array.
    pub fn traffic_generators_holding_game_init_state(&self) -> Vec<ActorReferenceId> {
        self.actors
            .iter()
            .filter(|entry| {
                entry
                    .traffic
                    .as_ref()
                    .is_some_and(|traffic| traffic.elements.is_some())
            })
            .map(|entry| entry.lifetime.reference())
            .collect()
    }

    /// Elements held by every generator's GameInit array.
    pub fn traffic_element_count(&self) -> usize {
        self.actors
            .iter()
            .filter_map(|entry| entry.traffic.as_ref()?.elements.as_ref())
            .map(Vec::len)
            .sum()
    }
}

/// One census model slot: its name (or why it cannot be read) and its count.
pub type TrafficCensusModel = (Result<Vec<u8>, String>, Option<i32>);

/// One generator in the census (host diagnostics; no native counterpart).
#[derive(Clone, Debug, PartialEq)]
pub struct TrafficGeneratorCensusEntry {
    pub actor: ActorReferenceId,
    pub num_models: Option<i32>,
    /// `max_active` as currently stored (as loaded before GameInit).
    pub max_active: Option<i32>,
    /// Each model's name (or why it cannot be read) with its count.
    pub models: Vec<TrafficCensusModel>,
    /// GameInit's admission (the element count) or refusal, before it ran;
    /// `None` once it ran.
    pub admission: Option<Result<i32, String>>,
    /// Whether GameInit ran on this generator (it stored its members).
    pub game_init_ran: bool,
    /// Once GameInit allocated them: the elements and those with a model.
    pub elements: Option<(usize, usize)>,
    /// Before GameInit ran, the elements it would make whose `model_type`
    /// stays unwritten and is read through the host policy
    /// ([`unwritten_model_type_host_policy`]): the model name, the element
    /// count and why (filled by the session's model prediction).
    pub model_type_policy: Vec<(Vec<u8>, i32, String)>,
}

/// What CreateModel would read from one loaded pedestrian model (host
/// diagnostics over a scratch arena; no session effect).
#[derive(Clone, Debug, PartialEq)]
pub struct TrafficModelShape {
    /// The "back1" child's property (`None`: no such child).
    pub back1_property: Option<Vec<u8>>,
    /// The property's parse (see [`parse_back1_property`]).
    pub back1: Result<Option<Back1Property>, String>,
    /// The scale CreateModel would store.
    pub scale_bits: u32,
    /// Whether a "base" child exists and is a SNGM/SMMR visual.
    pub base: Option<Result<bool, String>>,
    /// Whether a frame named "neck" exists below the root.
    pub neck: bool,
}

/// What `CreateModel` leaves in `model_type` for a loaded model (host
/// prediction).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CreatedModelType {
    /// Stored from a six-character back1 property.
    Stored([u8; 3]),
    /// Never stored, and why; `GameInit` reads it through the host policy
    /// ([`unwritten_model_type_host_policy`]).
    Unwritten(String),
}

/// The `model_type` CreateModel stores for a loaded model of this shape:
/// stored, or unwritten (no "back1" child, or a property that is not six
/// characters). A host stop in CreateModel refuses (`Err`): a "base" child
/// whose visual type cannot be read (before the back1 read), or a property
/// that overruns the 0x40-byte copy buffer (native stack overrun).
pub(crate) fn created_model_type(shape: &TrafficModelShape) -> Result<CreatedModelType, String> {
    if let Some(Err(error)) = &shape.base {
        return Err(format!(
            "the \"base\" child's visual type is unreadable: {error}"
        ));
    }
    let Some(property) = &shape.back1_property else {
        return Ok(CreatedModelType::Unwritten("no \"back1\" child".into()));
    };
    match &shape.back1 {
        Ok(Some(parsed)) => Ok(CreatedModelType::Stored(parsed.model_type)),
        Ok(None) => Ok(CreatedModelType::Unwritten(format!(
            "back1 property {:?} is {} characters, not 6",
            String::from_utf8_lossy(property),
            property.len()
        ))),
        Err(error) => Err(error.clone()),
    }
}

/// Reads a loaded model as CreateModel's lookups would (host diagnostics).
pub(crate) fn inspect_pedestrian_model(
    arena: &ModelArena,
    model: ModelKey,
) -> Result<TrafficModelShape, String> {
    let root = model.root();
    let find = |name: &[u8]| {
        crate::frame_lookup::find_child_frame(arena, root, Some(name), ENUMF_ALL, FIND_CHILD_VISITS)
            .map_err(|error| arena_error("FindChildFrame", error))
    };
    let base = find(b"base")?.map(|base| single_visual_type(arena, base));
    let neck = find(b"neck")?.is_some();
    let back1_property = match find(b"back1")? {
        Some(back) => Some(
            arena
                .frame_property_or_empty(back)
                .map_err(|error| arena_error("GetProperty", error))?
                .to_vec(),
        ),
        None => None,
    };
    let back1 = match &back1_property {
        Some(property) => parse_back1_property(property),
        None => Ok(None),
    };
    let scale_bits = match &back1 {
        Ok(Some(parsed)) => back1_scale(parsed.scale_integer).to_bits(),
        _ => 1.0f32.to_bits(),
    };
    Ok(TrafficModelShape {
        back1_property,
        back1,
        scale_bits,
        base,
        neck,
    })
}

impl ActorWorld {
    /// The mission's traffic generators (host diagnostics): their models
    /// and counts as stored, and GameInit's admission before it ran or its
    /// element array after.
    pub fn traffic_generator_census(&self, arena: &ModelArena) -> Vec<TrafficGeneratorCensusEntry> {
        let mut entries = Vec::new();
        for entry in &self.actors {
            let Some(traffic) = entry.traffic.as_ref() else {
                continue;
            };
            let actor = entry.lifetime.reference();
            let num_models = traffic.count.bits().map(|bits| bits as i32);
            let models = (0..num_models.unwrap_or(0).max(0) as usize)
                .map(|model| {
                    (
                        self.traffic_model_name(actor, model),
                        self.traffic_model_count(actor, model).ok(),
                    )
                })
                .collect();
            let elements = traffic.elements.as_ref().map(|elements| {
                (
                    elements.len(),
                    elements
                        .iter()
                        .filter(|element| element.frame.is_some())
                        .count(),
                )
            });
            let game_init_ran = traffic.elements.is_some()
                || traffic.game_init != TrafficGeneratorGameInit::default();
            let admission =
                (!game_init_ran).then(|| self.traffic_generator_game_init_admission(arena, actor));
            entries.push(TrafficGeneratorCensusEntry {
                actor,
                num_models,
                max_active: traffic.total.bits().map(|bits| bits as i32),
                models,
                admission,
                game_init_ran,
                elements,
                model_type_policy: Vec::new(),
            });
        }
        entries
    }
}

/// CreateModel's `base` test (0x456b39-0x456b56): a FRAME_VISUAL (type
/// word 1) whose visual type word is SNGM or SMMR. The arena's plain and
/// single-mesh visuals carry the type on their object resource; projectors
/// and lens flares have other types.
fn single_visual_type(arena: &ModelArena, frame: FrameKey) -> Result<bool, String> {
    let kind = arena
        .state(frame)
        .map_err(|error| arena_error("base GetType", error))?
        .kind;
    match kind {
        FrameKind::Mesh | FrameKind::Singlemesh => {
            let object = arena
                .frame_object_resources(frame)
                .map_err(|error| arena_error("base GetVisualType", error))?
                .ok_or("base GetVisualType: the visual has no object resource")?;
            let word = arena
                .loaded_visual_resources
                .as_ref()
                .ok_or("base GetVisualType: no loaded visual resources")?
                .objects()
                .visual_type_word(object)
                .map_err(|error| arena_error("base GetVisualType", error))?;
            Ok(word == VISUAL_SINGLEMESH || word == VISUAL_SINGLEMORPH)
        }
        _ => Ok(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The MSVC LCG (GAME 0x610791) for an independent expectation.
    fn lcg(state: &mut u32) -> u32 {
        *state = state.wrapping_mul(0x343fd).wrapping_add(0x269ec3);
        (*state >> 16) & 0x7fff
    }

    #[test]
    fn order_draws_a_then_b_for_ten_times_n_swaps() {
        let mut state = 12345u32;
        let mut draws = Vec::new();
        let order = traffic_element_order(5, &mut || {
            let value = lcg(&mut state);
            draws.push(value);
            Ok(value)
        })
        .unwrap();
        assert_eq!(draws.len(), 100);
        // Independent replay: pairs in draw order, a first.
        let mut expected = vec![0, 1, 2, 3, 4];
        for pair in draws.chunks(2) {
            expected.swap((pair[0] % 5) as usize, (pair[1] % 5) as usize);
        }
        assert_eq!(order, expected);
        // The stream advanced exactly 100 steps.
        let mut replay = 12345u32;
        for _ in 0..100 {
            lcg(&mut replay);
        }
        assert_eq!(state, replay);
    }

    #[test]
    fn order_is_the_pinned_sequence_for_a_known_seed() {
        // Seed 1 (the CRT default): the first draws are 41, 18467, 6334,
        // 26500, 19169, 15724 (MSVC rand()). With n = 3 the first swaps are
        // (41%3, 18467%3) = (2, 2), (6334%3, 26500%3) = (1, 1),
        // (19169%3, 15724%3) = (2, 1).
        let mut state = 1u32;
        let mut draws = Vec::new();
        let order = traffic_element_order(3, &mut || {
            let value = lcg(&mut state);
            draws.push(value);
            Ok(value)
        })
        .unwrap();
        assert_eq!(&draws[..6], &[41, 18467, 6334, 26500, 19169, 15724]);
        // Computed independently (a scratch replay of the LCG).
        assert_eq!(order, [1, 2, 0]);
        // A loop that drew all thirty a's before the b's, or paired each b
        // with the next a, gives [2, 0, 1] from the same sixty draws.
        let (a, b) = draws.split_at(30);
        let mut all_a_first = vec![0, 1, 2];
        for (x, y) in a.iter().zip(b) {
            all_a_first.swap((x % 3) as usize, (y % 3) as usize);
        }
        let mut shifted_draws = draws.clone();
        shifted_draws.rotate_left(1);
        let mut shifted = vec![0, 1, 2];
        for pair in shifted_draws.chunks(2) {
            shifted.swap((pair[0] % 3) as usize, (pair[1] % 3) as usize);
        }
        assert_eq!(all_a_first, [2, 0, 1]);
        assert_eq!(shifted, [2, 0, 1]);
    }

    #[test]
    fn order_refuses_outside_the_admitted_range_and_propagates_a_stream_stop() {
        assert!(traffic_element_order(0, &mut || Ok(0)).is_err());
        assert!(traffic_element_order(-1, &mut || Ok(0)).is_err());
        assert!(traffic_element_order(0x80_0000, &mut || Ok(0)).is_err());
        assert_eq!(
            traffic_element_order(2, &mut || Err("gone".into())),
            Err("gone".into())
        );
    }

    #[test]
    fn max_active_rounds_half_up_and_floors_at_one_above_the_ratio_floor() {
        assert_eq!(game_init_max_active(7, 1.0), 7);
        assert_eq!(game_init_max_active(5, 0.5), 3); // 2.5 + .5 = 3.0
        assert_eq!(game_init_max_active(5, 0.45), 2); // 2.25 + .5 truncates
        assert_eq!(game_init_max_active(1, 0.1), 1); // 0.6 -> 0, raised
        assert_eq!(game_init_max_active(1, 0.05), 0); // not above 0.05f
        assert_eq!(game_init_max_active(1, f32::NAN), 0); // unordered
        assert_eq!(game_init_max_active(0, 1.0), 1); // 0 raised as well
        assert_eq!(game_init_max_active(-3, 1.0), 1); // -2.5 -> -2, raised
                                                      // An infinite product truncates to the indefinite low dword 0,
                                                      // then the ordered compare raises it.
        assert_eq!(game_init_max_active(10, f32::INFINITY), 1);
        assert_eq!(scale_by_ratio(10, f32::INFINITY), 0);
        assert_eq!(scale_by_ratio(4, 0.5), 2);
        assert_eq!(scale_by_ratio(3, 0.5), 2);
    }

    #[test]
    fn back1_property_needs_six_characters_and_is_upper_cased() {
        assert_eq!(
            parse_back1_property(b"baa095"),
            Ok(Some(Back1Property {
                scale_integer: 95,
                model_type: [1, 0, 0],
            }))
        );
        assert_eq!(
            parse_back1_property(b"DDb100"),
            Ok(Some(Back1Property {
                scale_integer: 100,
                model_type: [3, 3, 1],
            }))
        );
        // Bytes below 'A' wrap.
        assert_eq!(
            parse_back1_property(b"0a+12x"),
            Ok(Some(Back1Property {
                scale_integer: 12,
                model_type: [0xef, 0, 0xea],
            }))
        );
        assert_eq!(parse_back1_property(b""), Ok(None));
        assert_eq!(parse_back1_property(b"aaa1000"), Ok(None));
        // 32 to 63 characters fit the 0x40-byte buffer: a native skip.
        assert_eq!(parse_back1_property(&[b'a'; 32]), Ok(None));
        assert_eq!(parse_back1_property(&[b'a'; 63]), Ok(None));
        assert!(parse_back1_property(&[b'a'; 64]).is_err());
    }

    #[test]
    fn crt_atoi_skips_space_takes_one_sign_and_stops_at_a_non_digit() {
        assert_eq!(crt_atoi(b"095"), 95);
        assert_eq!(crt_atoi(b" -7x"), -7);
        assert_eq!(crt_atoi(b"\t+12"), 12);
        assert_eq!(crt_atoi(b"--1"), 0);
        assert_eq!(crt_atoi(b"abc"), 0);
        assert_eq!(crt_atoi(b""), 0);
    }

    #[test]
    fn back1_scale_is_the_binary32_product_with_the_hundredth() {
        assert_eq!(back1_scale(95).to_bits(), (95.0f32 * 0.01f32).to_bits());
        assert_eq!(back1_scale(95).to_bits(), 0x3f73_3333);
        assert_eq!(back1_scale(100).to_bits(), 0x3f80_0000);
        assert_eq!(back1_scale(0).to_bits(), 0);
        // Not the quotient by 100 the reference spells.
        assert_eq!(back1_scale(5).to_bits(), 0x3d4c_cccc);
        assert_eq!((5.0f32 / 100.0).to_bits(), 0x3d4c_cccd);
    }

    #[test]
    fn police_kinds_are_b_and_d() {
        assert!(is_police_kind(1));
        assert!(is_police_kind(3));
        assert!(!is_police_kind(0));
        assert!(!is_police_kind(4));
    }
}
