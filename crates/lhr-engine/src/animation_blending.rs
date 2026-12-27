//! Game actor animation blending machine (`C_animations_machine_de_luxe`).
//!
//! Reference: mafia-re pin 113b5b6, `game/actors/C_animations.cpp` and
//! `game/actors/C_animations.h`. Game.exe RVAs are quoted per function as
//! `RVA`/`VA` (`VA = RVA + 0x400000`); the quoted `C_animations.cpp` line
//! numbers are from that pin. No original-runtime validation is claimed here.
//!
//! Scope: the two-slot stage blend, `SetAnim` (`0x40e950`), `Tick`
//! (`0x40f1b0`), `LoadTrack` (`0x40e020`), the slot-2 extended animation and
//! the shared `.tck` track helpers. `GetTrack` (GAME 0x40e4a0) already lives
//! in `actor_animation` and is not re-claimed here.
#![forbid(unsafe_code)]

/// Version word accepted by `LoadTrack` (`C_animations.h:14`).
pub const TCK_VERSION: i32 = 4;

/// `I3DANIMOP_ONCE` (1) and `I3DANIMOP_LOOP` (2) set on `I3D_animation_set`
/// by `C_animations_machine_de_luxe::SetAnim` (GAME `0x40ec17..0x40ec20`).
pub const I3DANIMOP_ONCE: u32 = 1;
pub const I3DANIMOP_LOOP: u32 = 2;

/// Native blend weights `0.95f` (`0x3f733333`) and `0.05f` (`0x3d4ccccd`)
/// written by `SetAnim` (`0x40ece5`/`0x40ed0e`).
const SET_ANIM_BLEND_HIGH: f32 = f32::from_bits(0x3f73_3333);
const SET_ANIM_BLEND_LOW: f32 = f32::from_bits(0x3d4c_cccd);

/// `Tick` result bits (`C_animations.h:18-19`).
pub const ANIMTICK_END: u32 = 1;
/// `Tick` result bit for a missing model (`C_animations.h:19`).
pub const ANIMTICK_NO_MODEL: u32 = 2;

/// Typed projection of `C_animations_machine_de_luxe` blend/extended state.
///
/// Owner pointers are opaque nonzero identities; `None` is the native NULL.
/// Only the words read or written by the ported functions participate here;
/// collision offsets, jump-landing words and PS2-only matrix rows are not
/// modelled.
#[derive(Clone, Debug, PartialEq)]
pub struct AnimationMachine {
    pub actor: Option<u32>,
    pub element: Option<u32>,
    pub model: Option<u32>,
    pub anim0_on: bool,
    pub anim0_stop_blended: bool,
    pub anim0_once: bool,
    pub anim1_on: bool,
    pub anim1_stop_blended: bool,
    pub anim1_once: bool,
    pub stage_blending: bool,
    pub blend: f32,
    pub blend_speed: f32,
    pub anim_index: u32,
    pub track: i32,
    pub prev_track: i32,
    pub next_start: f32,
    pub track_time: u32,
    pub prev_track_time: u32,
    pub prev_blend: f32,
    pub prev_blend_speed: f32,
    pub track_pos: [f32; 3],
    pub prev_track_pos: [f32; 3],
    /// Row-vector 4x4; translation lives in row 3.
    pub track_matrix: [[f32; 4]; 4],
    pub prev_track_matrix: [[f32; 4]; 4],
    pub track_offset: [f32; 3],
    pub correcting: bool,
    pub correction_speed: f32,
    pub correction: f32,
    pub correction_offset: [f32; 3],
    pub ext_on: bool,
    pub ext_fading: bool,
    pub ext_blend: f32,
    pub ext_target: f32,
    pub ext_speed: f32,
    pub ext_once: bool,
    pub ext_end: i32,
    /// Native `unknown_10c`: while set with `ext_on`, the human is not ready.
    pub ext_blocks_ready: bool,
    pub unknown_10e: u16,
    pub disabled: bool,
    pub anim0_id: u32,
    pub anim1_id: u32,
    pub land_height: f32,
    pub land_reverse: bool,
    pub land_slot: u8,
}

impl AnimationMachine {
    fn base() -> Self {
        Self {
            actor: None,
            element: None,
            model: None,
            anim0_on: false,
            anim0_stop_blended: false,
            anim0_once: false,
            anim1_on: false,
            anim1_stop_blended: false,
            anim1_once: false,
            stage_blending: false,
            blend: 0.0,
            blend_speed: 0.0,
            anim_index: 0,
            track: -1,
            prev_track: -1,
            next_start: -1.0,
            track_time: 0,
            prev_track_time: 0,
            prev_blend: 0.0,
            prev_blend_speed: 0.0,
            track_pos: [0.0; 3],
            prev_track_pos: [0.0; 3],
            track_matrix: identity_matrix(),
            prev_track_matrix: identity_matrix(),
            track_offset: [0.0; 3],
            correcting: false,
            correction_speed: 0.0,
            correction: 0.0,
            correction_offset: [0.0; 3],
            ext_on: false,
            ext_fading: false,
            ext_blend: 0.0,
            ext_target: 0.0,
            ext_speed: 0.0,
            ext_once: false,
            ext_end: 0,
            ext_blocks_ready: false,
            unknown_10e: 0xffff,
            disabled: false,
            anim0_id: u32::MAX,
            anim1_id: u32::MAX,
            land_height: 0.0,
            land_reverse: false,
            land_slot: 0,
        }
    }
}

fn identity_matrix() -> [[f32; 4]; 4] {
    [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

/// One loaded `.tck` track (`S_track`, `C_animations.h:189`).
///
/// `name` keeps the file name (native `char[32]`); over-long host names are
/// truncated by the constructors below, never grown.
#[derive(Clone, Debug, PartialEq)]
pub struct AnimTrack {
    pub name: String,
    pub length: i32,
    pub key_time: i32,
    pub start_pos: [f32; 3],
    pub end_pos: [f32; 3],
    pub has_directions: bool,
    pub positions: Vec<[f32; 3]>,
    pub directions: Vec<[f32; 3]>,
}

impl AnimTrack {
    pub fn new(
        name: &str,
        length: i32,
        key_time: i32,
        positions: Vec<[f32; 3]>,
        directions: Vec<[f32; 3]>,
    ) -> Self {
        let short: String = name.chars().take(31).collect();
        let has_directions = !directions.is_empty();
        Self {
            name: short,
            length,
            key_time,
            start_pos: [0.0; 3],
            end_pos: [0.0; 3],
            has_directions,
            positions,
            directions,
        }
    }
}

/// FUNCTION: GAME 0x40e510, RVA 0x00e510 (`C_animations.cpp:106-116`,
/// `ClearNoBaseTracks`).
///
/// Drops tracks loaded after the base ones (from the back). With no counted
/// base (`base_track <= 0`) every track goes, matching the `ClearTracks`
/// fallback.
pub fn clear_no_base_tracks(tracks: &mut Vec<AnimTrack>, base_track: i32) {
    if base_track > 0 {
        let keep = (base_track as usize).min(tracks.len());
        tracks.truncate(keep);
    } else {
        tracks.clear();
    }
}

/// FUNCTION: GAME 0x40e660, RVA 0x00e660 (`C_animations.cpp:120-139`,
/// `Init(C_actor *)`).
///
/// Binds the machine to an actor/frame pair and clears the slot/blend/track
/// words exactly as `Reset` does, plus the id words.
pub fn init_actor_machine(actor: Option<u32>, model: Option<u32>) -> AnimationMachine {
    let mut machine = AnimationMachine::base();
    machine.actor = actor;
    machine.element = None;
    machine.model = model;
    machine
}

/// FUNCTION: GAME 0x40e6d0, RVA 0x00e6d0 (`C_animations.cpp:142-161`,
/// `Init(C_traffic_element *)`).
///
/// Same cleared words as the actor init, bound to a traffic element instead.
pub fn init_traffic_machine(element: Option<u32>, model: Option<u32>) -> AnimationMachine {
    let mut machine = AnimationMachine::base();
    machine.actor = None;
    machine.element = element;
    machine.model = model;
    machine
}

/// FUNCTION: GAME 0x40e740, RVA 0x00e740 (`C_animations.cpp:164-183`,
/// `Init(I3D_model *)`).
///
/// Same cleared words, bound directly to a model frame.
pub fn init_model_machine(model: Option<u32>) -> AnimationMachine {
    let mut machine = AnimationMachine::base();
    machine.model = model;
    machine
}

/// FUNCTION: GAME 0x40e7a0, RVA 0x00e7a0 (`C_animations.cpp:186-201`,
/// `Reset`).
///
/// Clears the slot/blend/track/extended words. Owner bindings
/// (`actor`/`element`/`model`) and track payloads are preserved, matching the
/// original which leaves the first three pointers alone.
pub fn reset_machine(machine: &mut AnimationMachine) {
    let base = AnimationMachine::base();
    machine.anim0_on = base.anim0_on;
    machine.anim0_stop_blended = base.anim0_stop_blended;
    machine.anim0_once = base.anim0_once;
    machine.anim1_on = base.anim1_on;
    machine.anim1_stop_blended = base.anim1_stop_blended;
    machine.anim1_once = base.anim1_once;
    machine.stage_blending = base.stage_blending;
    machine.blend = base.blend;
    machine.blend_speed = base.blend_speed;
    machine.anim_index = base.anim_index;
    machine.track = base.track;
    machine.prev_track = base.prev_track;
    machine.next_start = base.next_start;
    machine.ext_on = base.ext_on;
    machine.disabled = base.disabled;
    machine.unknown_10e = base.unknown_10e;
    machine.anim0_id = base.anim0_id;
    machine.anim1_id = base.anim1_id;
}

/// FUNCTION: GAME 0x40e7f0, RVA 0x00e7f0 (`C_animations.cpp:204-218`,
/// `EqualTime`).
///
/// Maps the source slot time into the destination animation length:
/// `dst_end * (src_time / src_len)` with `f32` truncation toward zero.
/// Returns `None` where the original early-outs (missing lengths or
/// `src_time > src_len`); model slot reads stay with the caller.
pub fn equal_time(src_len: u32, src_time: u32, dst_len: u32) -> Option<u32> {
    if src_len == 0 || src_time > src_len {
        return None;
    }
    Some((dst_len as f32 * (src_time as f32 / src_len as f32)) as u32)
}

/// FUNCTION: GAME 0x40e890, RVA 0x00e890 (`C_animations.cpp:221-233`,
/// `GetActiveAnimTime`).
///
/// Reports `(time, length)` of the active slot; `(0, 0)` without a model or
/// without a loaded set on that slot.
pub fn get_active_anim_time(
    model: Option<u32>,
    active_set_end: Option<u32>,
    active_slot_time: u32,
) -> (u32, u32) {
    match (model, active_set_end) {
        (Some(_), Some(length)) => (active_slot_time, length),
        _ => (0, 0),
    }
}

/// Slot-stop sink for `stop_anims` (native `I3D_model::StopAnimation`).
pub trait SlotStopBackend {
    fn stop_animation(&mut self, slot: u32);
}

/// FUNCTION: GAME 0x40e8e0, RVA 0x00e8e0 (`C_animations.cpp:236-243`,
/// `StopAnims`).
///
/// Stops slots 0..8 through the backend. No-op without a model.
pub fn stop_anims(model: Option<u32>, backend: &mut impl SlotStopBackend) {
    if model.is_some() {
        for slot in 0..8 {
            backend.stop_animation(slot);
        }
    }
}

/// FUNCTION: GAME 0x40e900, RVA 0x00e900 (`C_animations.cpp:249-254`,
/// `RecompileMatrix`).
///
/// Moves both stored track origins by `m`, then refreshes the track basis
/// from `local` with its translation row cleared.
pub fn recompile_matrix(machine: &mut AnimationMachine, m: [[f32; 4]; 4], local: [[f32; 4]; 4]) {
    machine.track_pos = transform_point(machine.track_pos, &m);
    machine.prev_track_pos = transform_point(machine.prev_track_pos, &m);
    let mut basis = local;
    basis[3][0] = 0.0;
    basis[3][1] = 0.0;
    basis[3][2] = 0.0;
    machine.track_matrix = basis;
}

fn transform_point(p: [f32; 3], m: &[[f32; 4]; 4]) -> [f32; 3] {
    [
        p[0] * m[0][0] + p[1] * m[1][0] + p[2] * m[2][0] + m[3][0],
        p[0] * m[0][1] + p[1] * m[1][1] + p[2] * m[2][1] + m[3][1],
        p[0] * m[0][2] + p[1] * m[1][2] + p[2] * m[2][2] + m[3][2],
    ]
}

/// `S_vector::operator*=(const S_matrix &)` (LS3DF RVA `0x2e920`, imported at
/// GAME `0x60fc54`): X sums `(z + y) + x + t`; Y and Z sum `(z + x) + y + t`.
fn transform_point_inplace_0x2e920(p: [f32; 3], m: &[[f32; 4]; 4]) -> [f32; 3] {
    [
        ((m[2][0] * p[2] + m[1][0] * p[1]) + m[0][0] * p[0]) + m[3][0],
        ((m[2][1] * p[2] + m[0][1] * p[0]) + m[1][1] * p[1]) + m[3][1],
        ((m[2][2] * p[2] + m[0][2] * p[0]) + m[1][2] * p[1]) + m[3][2],
    ]
}

/// Parameters of `C_animations_machine_de_luxe::SetAnim` (GAME `0x40e950`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SetAnimParams {
    pub stop_blended: bool,
    pub equal_time: bool,
    pub once: bool,
    pub speed: f32,
    pub start: f32,
    pub use_track: bool,
    pub load_track: bool,
    pub scale: Option<[f32; 3]>,
    pub keep_track: bool,
    pub id: u32,
}

/// Explicit host failure from [`set_anim`]: either a track host refusal
/// (buffer overrun, short `.tck`, out-of-range track index) or a model/cache
/// backend error. When an animation set was already acquired from the cache,
/// [`set_anim`] always releases that caller reference before returning `Err`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SetAnimError<E> {
    Track(String),
    Backend(E),
}

/// Model, `anim_cache`, and animation-set operations reached by
/// `C_animations_machine_de_luxe::SetAnim` (GAME `0x40e950`) and its inlined
/// `EqualTime` (`0x40e7f0`) / `GetAnimBaseDelta` (`0x40eeeb..0x40ef2f`).
pub trait SetAnimBackend {
    type Set: Copy;
    type Error;

    fn model_pos(&mut self) -> Result<[f32; 3], Self::Error>;
    fn model_local_matrix(&mut self) -> Result<[[f32; 4]; 4], Self::Error>;
    fn create_anim_set(&mut self, name: &[u8]) -> Result<Option<Self::Set>, Self::Error>;
    fn release_anim_set(&mut self, set: Self::Set) -> Result<(), Self::Error>;
    fn set_anim_options(&mut self, set: Self::Set, options: u32) -> Result<(), Self::Error>;
    fn anim_set_end_time(&self, set: Self::Set) -> Result<i32, Self::Error>;
    fn anim_base_delta(&self, set: Self::Set) -> Result<[f32; 3], Self::Error>;
    fn model_set_animation(
        &mut self,
        set: Self::Set,
        slot: u32,
        weight: f32,
        mode: i32,
    ) -> Result<(), Self::Error>;
    fn model_set_anim_blend(&mut self, slot: u32, blend: f32) -> Result<(), Self::Error>;
    fn model_stop_animation(&mut self, slot: u32) -> Result<(), Self::Error>;
    fn model_animation_set_end_time(&self, slot: u32) -> Result<Option<i32>, Self::Error>;
    fn model_anim_time(&self, slot: u32) -> Result<i32, Self::Error>;
    fn model_set_anim_time(&mut self, slot: u32, time: i32) -> Result<(), Self::Error>;
    fn model_tick(&mut self, delta: i32) -> Result<(), Self::Error>;
}

/// Inlined `C_animations_machine_de_luxe::GetAnimBaseDelta` (GAME
/// `0x40eeeb..0x40ef2f`, STRING `0x63228c` `"blnd"`): returns key 0's position
/// on the `"blnd"` track via exact byte `strcmp` (`LS3DF 0x10004a80`) and
/// bounds-checked word decoding (matching `GetPosKey` `LS3DF 0x10004c50` on
/// well-formed images without panicking on truncated word images), or
/// `[0.0; 3]` when absent or truncated.
pub fn anim_base_delta_from_owner(
    owner: &crate::animation_set_keys::AnimationSetOwner,
) -> [f32; 3] {
    use crate::animation_set_keys::{anim_index, StrcmpBackend};
    struct ByteStrcmp;
    impl StrcmpBackend for ByteStrcmp {
        fn strcmp(&mut self, a: &[u8], b: &[u8]) -> i32 {
            match a.cmp(b) {
                std::cmp::Ordering::Less => -1,
                std::cmp::Ordering::Equal => 0,
                std::cmp::Ordering::Greater => 1,
            }
        }
    }
    let link = anim_index(owner, b"blnd", &mut ByteStrcmp);
    if link >= 0 {
        if let Some(delta) = owner
            .anims()
            .and_then(|anims| anims.get(link as usize))
            .and_then(|anim| anim.first_position_key())
        {
            return delta;
        }
    }
    [0.0; 3]
}

fn equal_time_on_backend<B: SetAnimBackend>(
    backend: &mut B,
    src: u32,
    dst: u32,
) -> Result<(), B::Error> {
    let Some(src_len) = backend.model_animation_set_end_time(src)? else {
        return Ok(());
    };
    let src_time = backend.model_anim_time(src)?;
    if src_len == 0 || (src_time as u32) > (src_len as u32) {
        return Ok(());
    }
    let Some(dst_len) = backend.model_animation_set_end_time(dst)? else {
        return Ok(());
    };
    if let Some(mapped) = equal_time(src_len as u32, src_time as u32, dst_len as u32) {
        backend.model_set_anim_time(dst, mapped as i32)?;
    }
    Ok(())
}

/// FUNCTION: GAME 0x40e950, RVA 0x00e950 (`C_animations_machine_de_luxe::SetAnim`,
/// mafia-re c894500 `game/actors/C_animations.cpp:261-437`, 100%; verified on
/// `Game.exe` `0x40e950..0x40f168` via `llvm-objdump`).
///
/// Selects the next animation slot, updates track / `prev_track` / correction
/// state, acquires `name` through `anim_cache.Create`, sets `I3DANIMOP_ONCE`
/// (1) or `I3DANIMOP_LOOP` (2), binds and blends slots 0/1 on the model,
/// applies `EqualTime` or `start` (`Tick(0)` + `SetAnimTime`), computes the
/// track correction offset (with `LS3DF 0x2e920` vector-matrix association),
/// and releases the caller's animation-set reference on every exit path.
///
/// Host hardening: refuses track names that would overflow the native 64-byte
/// stack buffer (`buff[64]`), out-of-range `track`/`prev_track` indices, or a
/// `prev_track` with an empty `positions` vector (where native would index
/// `positions[-1]`).
pub fn set_anim<B: SetAnimBackend>(
    machine: &mut AnimationMachine,
    name: &[u8],
    params: SetAnimParams,
    tracks: &mut AnimationTracks,
    open_track: &mut TrackFileOpen<'_>,
    backend: &mut B,
) -> Result<(), SetAnimError<B::Error>> {
    set_anim_with_tick(
        machine,
        name,
        params,
        tracks,
        open_track,
        backend,
        |backend, _| backend.model_tick(0),
    )
}

// mafia-re 2a0d9f5 game/actors/C_animations.cpp:401-406. A key at time
// zero can reach the same live machine before SetAnimTime seeks the clip.
pub(crate) fn set_anim_with_tick<B: SetAnimBackend>(
    machine: &mut AnimationMachine,
    name: &[u8],
    params: SetAnimParams,
    tracks: &mut AnimationTracks,
    open_track: &mut TrackFileOpen<'_>,
    backend: &mut B,
    tick_zero: impl FnOnce(&mut B, &mut AnimationMachine) -> Result<(), B::Error>,
) -> Result<(), SetAnimError<B::Error>> {
    if machine.disabled || machine.model.is_none() {
        return Ok(());
    }
    let name = &name[..name.iter().position(|&b| b == 0).unwrap_or(name.len())];
    if params.keep_track {
        if machine.track != -1 {
            let idx = usize::try_from(machine.track)
                .ok()
                .filter(|&i| i < tracks.tracks().len())
                .ok_or_else(|| {
                    SetAnimError::Track(format!(
                        "SetAnim: track index {} out of range",
                        machine.track
                    ))
                })?;
            let rem_u = (tracks.tracks()[idx].length as u32).wrapping_sub(machine.track_time);
            machine.prev_track = if rem_u > 10 { machine.track } else { -1 };
        } else {
            machine.prev_track = -1;
        }
        if machine.prev_track != -1 {
            let prev = machine.prev_track as usize;
            let rest = tracks.tracks()[prev]
                .length
                .wrapping_sub(machine.track_time as i32);
            if rest >= 100 {
                machine.prev_blend = 0.0;
                machine.prev_blend_speed = 1.0f32 / (rest as f32);
                machine.prev_track_time = machine.track_time;
                machine.prev_track_pos = machine.track_pos;
                machine.prev_track_pos[1] += machine.land_height;
                machine.prev_track_matrix = machine.track_matrix;
            } else {
                machine.prev_track = -1;
            }
        }
    } else {
        machine.prev_track = -1;
    }

    let mut once = params.once;
    if params.use_track {
        if name.len() >= 64 {
            return Err(SetAnimError::Track(format!(
                "SetAnim: name {:?} overruns 64-byte stack buffer",
                String::from_utf8_lossy(name)
            )));
        }
        let stem = match name.iter().position(|&b| b == b'.') {
            Some(dot) => &name[..dot],
            None => name,
        };
        if stem.len() + 5 > 64 {
            return Err(SetAnimError::Track(format!(
                "SetAnim: track name for {:?} overruns 64-byte stack buffer",
                String::from_utf8_lossy(name)
            )));
        }
        let mut tck_name = Vec::with_capacity(stem.len() + 4);
        tck_name.extend_from_slice(stem);
        tck_name.extend_from_slice(b".tck");
        machine.track = if params.load_track {
            tracks
                .load_track(&tck_name, open_track)
                .map_err(SetAnimError::Track)?
        } else {
            tracks.get_track(&tck_name)
        };
        if machine.track != -1 {
            machine.track_offset = [0.0; 3];
            machine.land_height = 0.0;
            once = true;
            if machine.prev_track == -1 {
                machine.track_pos = backend.model_pos().map_err(SetAnimError::Backend)?;
            } else {
                let prev = machine.prev_track as usize;
                let last_pos = *tracks.tracks()[prev].positions.last().ok_or_else(|| {
                    SetAnimError::Track(format!("SetAnim: prev_track {prev} has no position keys"))
                })?;
                let rotated = transform_point_inplace_0x2e920(last_pos, &machine.prev_track_matrix);
                machine.track_pos = [
                    machine.prev_track_pos[0] + rotated[0],
                    machine.prev_track_pos[1] + rotated[1],
                    machine.prev_track_pos[2] + rotated[2],
                ];
            }
            machine.track_time = 0;
            let mut local = backend
                .model_local_matrix()
                .map_err(SetAnimError::Backend)?;
            local[3][0] = 0.0;
            local[3][1] = 0.0;
            local[3][2] = 0.0;
            if let Some(scale) = params.scale {
                local[0][0] *= scale[0];
                local[1][1] *= scale[1];
                local[2][2] *= scale[2];
            }
            machine.track_matrix = local;
        }
    } else {
        machine.track = -1;
    }

    let Some(set) = backend
        .create_anim_set(name)
        .map_err(SetAnimError::Backend)?
    else {
        return Ok(());
    };

    let body = set_anim_with_set(machine, set, params, once, tracks, backend, tick_zero);
    let release = backend.release_anim_set(set).map_err(SetAnimError::Backend);
    body?;
    release
}

fn set_anim_with_set<B: SetAnimBackend>(
    machine: &mut AnimationMachine,
    set: B::Set,
    params: SetAnimParams,
    once: bool,
    tracks: &AnimationTracks,
    backend: &mut B,
    tick_zero: impl FnOnce(&mut B, &mut AnimationMachine) -> Result<(), B::Error>,
) -> Result<(), SetAnimError<B::Error>> {
    backend
        .set_anim_options(set, if once { I3DANIMOP_ONCE } else { I3DANIMOP_LOOP })
        .map_err(SetAnimError::Backend)?;

    if !machine.anim0_on && !machine.anim1_on {
        // Note: Game.exe 0x40ec31..0x40ec76 leaves `anim0_once` untouched here.
        machine.anim0_on = true;
        machine.anim0_stop_blended = params.stop_blended;
        backend
            .model_set_animation(set, 0, 1.0, 0)
            .map_err(SetAnimError::Backend)?;
        backend
            .model_set_anim_blend(0, 1.0)
            .map_err(SetAnimError::Backend)?;
        backend
            .model_set_anim_blend(1, 0.0)
            .map_err(SetAnimError::Backend)?;
        machine.stage_blending = false;
        machine.anim_index = 0;
        machine.anim0_id = params.id;
    } else {
        if machine.anim0_on && machine.anim1_on {
            if machine.blend > 0.5 {
                machine.anim1_on = false;
                backend
                    .model_stop_animation(1)
                    .map_err(SetAnimError::Backend)?;
            } else {
                machine.anim0_on = false;
                backend
                    .model_stop_animation(0)
                    .map_err(SetAnimError::Backend)?;
            }
        }
        if machine.anim0_on {
            machine.anim1_on = true;
            machine.anim1_stop_blended = params.stop_blended;
            machine.anim1_once = once;
            machine.stage_blending = true;
            machine.blend = SET_ANIM_BLEND_HIGH;
            machine.blend_speed = -params.speed;
            machine.anim_index = 1;
            backend
                .model_set_animation(set, 1, 0.0, 0)
                .map_err(SetAnimError::Backend)?;
            backend
                .model_set_anim_blend(0, SET_ANIM_BLEND_HIGH)
                .map_err(SetAnimError::Backend)?;
            backend
                .model_set_anim_blend(1, SET_ANIM_BLEND_LOW)
                .map_err(SetAnimError::Backend)?;
            if params.equal_time {
                equal_time_on_backend(backend, 0, 1).map_err(SetAnimError::Backend)?;
            }
            machine.anim1_id = params.id;
        } else {
            machine.anim0_on = true;
            machine.anim0_stop_blended = params.stop_blended;
            machine.anim0_once = once;
            machine.stage_blending = true;
            machine.blend = SET_ANIM_BLEND_LOW;
            machine.blend_speed = params.speed;
            machine.anim_index = 0;
            backend
                .model_set_animation(set, 0, 0.0, 0)
                .map_err(SetAnimError::Backend)?;
            backend
                .model_set_anim_blend(0, SET_ANIM_BLEND_LOW)
                .map_err(SetAnimError::Backend)?;
            backend
                .model_set_anim_blend(1, SET_ANIM_BLEND_HIGH)
                .map_err(SetAnimError::Backend)?;
            if params.equal_time {
                equal_time_on_backend(backend, 1, 0).map_err(SetAnimError::Backend)?;
            }
            machine.anim0_id = params.id;
        }
    }

    let mut start = params.start;
    if machine.next_start > 0.0 {
        start = machine.next_start;
        machine.next_start = -1.0;
    }
    if !params.equal_time && start >= 0.0 {
        let end = backend
            .anim_set_end_time(set)
            .map_err(SetAnimError::Backend)? as u32;
        let time = ((end as f32) * start) as i64 as i32;
        tick_zero(backend, machine).map_err(SetAnimError::Backend)?;
        backend
            .model_set_anim_time(machine.anim_index, time)
            .map_err(SetAnimError::Backend)?;
    }

    if machine.prev_track != -1 {
        let prev = machine.prev_track as usize;
        machine.correcting = true;
        let rest =
            (tracks.tracks()[prev].length as u32).wrapping_sub(machine.prev_track_time) as f32;
        if rest > 0.0 {
            machine.correction_speed = 1.0f32 / rest;
            machine.correction = 0.0;
            let target = if machine.track != -1 {
                tracks.tracks()[machine.track as usize].start_pos
            } else {
                backend
                    .anim_base_delta(set)
                    .map_err(SetAnimError::Backend)?
            };
            let prev_end = tracks.tracks()[prev].end_pos;
            let diff = [
                prev_end[0] - target[0],
                prev_end[1] - target[1],
                prev_end[2] - target[2],
            ];
            if !tracks.tracks()[prev].directions.is_empty() {
                let mut m = backend
                    .model_local_matrix()
                    .map_err(SetAnimError::Backend)?;
                m[3][0] = 0.0;
                m[3][1] = 0.0;
                m[3][2] = 0.0;
                machine.correction_offset = transform_point_inplace_0x2e920(diff, &m);
            } else {
                machine.correction_offset =
                    transform_point_inplace_0x2e920(diff, &machine.track_matrix);
            }
        } else {
            machine.correcting = false;
        }
    } else {
        machine.correcting = false;
    }
    Ok(())
}

/// `C_animations_machine_de_luxe::tracks` (GAME 0x63d2d8, mafia-re c894500
/// game/actors/C_animations.h:204-205), the tracks every actor shares.
/// A process static natively; the owner holding it decides its lifetime.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnimationTracks {
    tracks: Vec<AnimTrack>,
}

/// What [`AnimationTracks::load_track`] would return for a name, predicted
/// with no effect.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrackLoadPrediction {
    /// A loaded track of that name (the last one), its index.
    Loaded(i32),
    /// The file reads as version 4: the track would be appended at this
    /// index, with its key counts.
    Appended {
        index: i32,
        positions: usize,
        directions: usize,
    },
    /// `-1`: no file, or another version.
    Fails { why: &'static str },
}

/// Callback opening an installation path such as `"anims\\turn1.tck"` for
/// [`AnimationTracks::load_track`].
pub type TrackFileOpen<'a> = dyn FnMut(&str) -> Result<Option<Vec<u8>>, String> + 'a;

impl AnimationTracks {
    pub fn tracks(&self) -> &[AnimTrack] {
        &self.tracks
    }

    /// `C_animations_machine_de_luxe::GetTrack` (GAME `0x40e4a0`): reverse
    /// case-insensitive scan returning the matching track index, or `-1`.
    pub fn get_track(&self, name: &[u8]) -> i32 {
        self.find(name).unwrap_or(-1)
    }

    /// The search `LoadTrack` and `GetTrack` (GAME 0x40e4a0) share: from the
    /// last track, `_strcmpi` of the names (the "C" locale's ASCII folding).
    fn find(&self, name: &[u8]) -> Option<i32> {
        (0..self.tracks.len())
            .rev()
            .find(|&index| {
                self.tracks[index]
                    .name
                    .as_bytes()
                    .eq_ignore_ascii_case(name)
            })
            .map(|index| index as i32)
    }

    /// FUNCTION: GAME 0x40e020 `C_animations_machine_de_luxe::LoadTrack`
    /// (mafia-re c894500 game/actors/C_animations.cpp:44-91, 100%; read
    /// with llvm-objdump 0x40e020-0x40e462): a loaded track of the name
    /// (searched from the last) returns its index; else
    /// `sprintf("anims\\%s")` and `C_chunk::OpenFile` (`dtaOpen`, here
    /// `open`, `None` for no file: -1), the version dword (not 4: -1), then
    /// `strcpy` of the name into the track, the start and end positions,
    /// the length and key time, the positions' count and keys, the
    /// directions' count and keys, `has_directions = count > 0`, the push
    /// and `tracks.size() - 1`.
    ///
    /// Host refusals, before any effect: a name that would overrun the
    /// 128-byte path or the 32-byte track name (native stack and record
    /// overruns), and a file shorter than what is read (natively the
    /// unread members keep uninitialized stack bytes); the layout is the
    /// one [`crate::car_effects::CarTrack::decode`] reads.
    pub fn load_track(&mut self, name: &[u8], open: &mut TrackFileOpen<'_>) -> Result<i32, String> {
        match self.predict_load_track_with(name, open)? {
            (TrackLoadPrediction::Loaded(index), _) => Ok(index),
            (TrackLoadPrediction::Fails { .. }, _) => Ok(-1),
            (TrackLoadPrediction::Appended { index, .. }, Some(track)) => {
                self.tracks.push(track);
                Ok(index)
            }
            (TrackLoadPrediction::Appended { .. }, None) => unreachable!("decoded track"),
        }
    }

    /// [`Self::load_track`]'s outcome with no effect (host diagnostics).
    pub fn predict_load_track(
        &self,
        name: &[u8],
        open: &mut TrackFileOpen<'_>,
    ) -> Result<TrackLoadPrediction, String> {
        self.predict_load_track_with(name, open)
            .map(|(prediction, _)| prediction)
    }

    /// Runs [`Self::load_track`] once and returns its [`TrackLoadPrediction`]
    /// so scratch census loops do not read the same `.tck` file twice.
    pub(crate) fn load_track_and_report(
        &mut self,
        name: &[u8],
        open: &mut TrackFileOpen<'_>,
    ) -> Result<TrackLoadPrediction, String> {
        let (prediction, track) = self.predict_load_track_with(name, open)?;
        if let Some(track) = track {
            self.tracks.push(track);
        }
        Ok(prediction)
    }

    fn predict_load_track_with(
        &self,
        name: &[u8],
        open: &mut TrackFileOpen<'_>,
    ) -> Result<(TrackLoadPrediction, Option<AnimTrack>), String> {
        if let Some(index) = self.find(name) {
            return Ok((TrackLoadPrediction::Loaded(index), None));
        }
        let shown = String::from_utf8_lossy(name);
        if name.len() + 7 > 128 || !name.is_ascii() || name.contains(&0) {
            return Err(format!(
                "LoadTrack({shown}): the name overruns the 128-byte path (or leaves the ASCII admission)"
            ));
        }
        let text = std::str::from_utf8(name).expect("ASCII");
        let path = format!("anims\\{text}");
        let Some(bytes) = open(&path)? else {
            return Ok((TrackLoadPrediction::Fails { why: "no file" }, None));
        };
        let decoded = crate::car_effects::CarTrack::decode(&bytes)
            .map_err(|error| format!("LoadTrack({shown}): {path}: {error:?}"))?;
        let Some(decoded) = decoded else {
            return Ok((
                TrackLoadPrediction::Fails {
                    why: "version is not 4",
                },
                None,
            ));
        };
        if name.len() >= 32 {
            return Err(format!(
                "LoadTrack({shown}): strcpy would overrun the 32-byte track name"
            ));
        }
        let vector = |bits: [u32; 3]| bits.map(f32::from_bits);
        let track = AnimTrack {
            name: text.to_string(),
            length: decoded.field20 as i32,
            key_time: decoded.field24 as i32,
            start_pos: vector(decoded.initial_vector),
            end_pos: vector(decoded.final_vector),
            has_directions: !decoded.rotations.is_empty(),
            positions: decoded.positions.iter().copied().map(vector).collect(),
            directions: decoded.rotations.iter().copied().map(vector).collect(),
        };
        let index = i32::try_from(self.tracks.len())
            .map_err(|_| "LoadTrack: the track count leaves int".to_string())?;
        Ok((
            TrackLoadPrediction::Appended {
                index,
                positions: track.positions.len(),
                directions: track.directions.len(),
            },
            Some(track),
        ))
    }

    /// Host release, not native: every track goes, as `ClearTracks` at
    /// process end (mafia-re c894500 game/Main.cpp:1330).
    pub fn clear(&mut self) {
        self.tracks.clear();
    }
}

/// FUNCTION: GAME 0x40f170, RVA 0x00f170 (`C_animations.cpp:459-462`,
/// `IsActive`).
///
/// True while stage blending runs, a track plays, or the extended animation
/// is active (fading or once-mode), unless disabled.
pub fn is_active(machine: &AnimationMachine) -> bool {
    !machine.disabled
        && (machine.stage_blending
            || machine.track != -1
            || (machine.ext_fading || machine.ext_once) && machine.ext_on)
}

/// Placement target updated by [`animation_tick`]: native dispatch checks
/// `actor`, then `element`, otherwise `model` (with `model->Update()`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AnimationTickTarget {
    Actor(u32),
    Element(u32),
    Model(u32),
}

/// Host failure from [`animation_tick`]: invalid track index/key table or
/// backend error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AnimationTickError<E> {
    Track(String),
    Backend(E),
}

/// Model, actor, and traffic-element operations reached by
/// `C_animations_machine_de_luxe::Tick` (GAME `0x40f1b0`).
pub trait AnimationTickBackend {
    type Error;

    fn model_anim_is_on(&self, slot: u32) -> Result<bool, Self::Error>;
    fn model_stop_animation(&mut self, slot: u32) -> Result<(), Self::Error>;
    fn model_set_anim_blend(&mut self, slot: u32, blend: f32) -> Result<(), Self::Error>;
    fn model_animation_set_end_time(&self, slot: u32) -> Result<Option<u32>, Self::Error>;
    fn model_anim_time(&self, slot: u32) -> Result<u32, Self::Error>;

    fn get_pos(&self, target: AnimationTickTarget) -> Result<[f32; 3], Self::Error>;
    fn set_pos(&mut self, target: AnimationTickTarget, pos: [f32; 3]) -> Result<(), Self::Error>;
    /// For [`AnimationTickTarget::Model`], native passes roll `0.0f`.
    fn set_dir(&mut self, target: AnimationTickTarget, dir: [f32; 3]) -> Result<(), Self::Error>;
    /// Native `model->Update()`, called after `set_pos` only when targeting
    /// [`AnimationTickTarget::Model`].
    fn model_update(&mut self) -> Result<(), Self::Error>;

    /// Called when a slot-2 extended animation fade-out completes on an actor:
    /// native repairs a displaced weapon on `ACTOR_ENTITY` / `ACTOR_PLAYER`.
    fn repair_displaced_weapon_if_needed(&mut self, actor: u32) -> Result<(), Self::Error>;
}

fn add_vec3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn set_pos_and_update<B: AnimationTickBackend>(
    target: AnimationTickTarget,
    pos: [f32; 3],
    backend: &mut B,
) -> Result<(), AnimationTickError<B::Error>> {
    backend
        .set_pos(target, pos)
        .map_err(AnimationTickError::Backend)?;
    if matches!(target, AnimationTickTarget::Model(_)) {
        backend
            .model_update()
            .map_err(AnimationTickError::Backend)?;
    }
    Ok(())
}

/// Inline `C_animations_machine_de_luxe::GetLandOffset` (`C_animations.cpp:466-480`).
fn get_land_offset<B: AnimationTickBackend>(
    machine: &AnimationMachine,
    backend: &B,
) -> Result<f32, B::Error> {
    if machine.model.is_none() {
        return Ok(0.0);
    }
    let slot = u32::from(machine.land_slot);
    let Some(end_time) = backend.model_animation_set_end_time(slot)? else {
        return Ok(0.0);
    };
    let length = end_time.wrapping_sub(240);
    let anim_time = backend.model_anim_time(slot)?;
    let mut f = if length == 0 {
        1.0
    } else {
        (anim_time as f32) / (length as f32)
    };
    if f > 1.0 {
        f = 1.0;
    }
    if machine.land_reverse {
        f = 1.0 - f;
    }
    Ok(f * machine.land_height)
}

fn lookup_track<'a, E>(
    tracks: &'a [AnimTrack],
    index: i32,
    label: &str,
) -> Result<&'a AnimTrack, AnimationTickError<E>> {
    let idx = usize::try_from(index)
        .ok()
        .filter(|&i| i < tracks.len())
        .ok_or_else(|| {
            AnimationTickError::Track(format!("Tick: {label} index {index} out of range"))
        })?;
    let track = &tracks[idx];
    if track.key_time <= 0 {
        return Err(AnimationTickError::Track(format!(
            "Tick: {label} index {index} has nonpositive key_time {}",
            track.key_time
        )));
    }
    Ok(track)
}

fn sample_track_position<E>(
    track: &AnimTrack,
    track_time: u32,
    label: &str,
) -> Result<[f32; 3], AnimationTickError<E>> {
    let key = (track_time / (track.key_time as u32)) as usize;
    let next = key + 1;
    if next < track.positions.len() {
        let rest = (track_time as i32).wrapping_sub((key as i32).wrapping_mul(track.key_time));
        let left = track.key_time.wrapping_sub(rest);
        let left_f = left as f32;
        let rest_f = rest as f32;
        let inv_key_time = 1.0f32 / (track.key_time as f32);
        let p0 = track.positions[key];
        let p1 = track.positions[next];
        Ok([
            (p0[0] * left_f + p1[0] * rest_f) * inv_key_time,
            (p0[1] * left_f + p1[1] * rest_f) * inv_key_time,
            (p0[2] * left_f + p1[2] * rest_f) * inv_key_time,
        ])
    } else {
        track.positions.get(key).copied().ok_or_else(|| {
            AnimationTickError::Track(format!(
                "Tick: {label} position key {key} out of range (len {})",
                track.positions.len()
            ))
        })
    }
}

/// FUNCTION: GAME 0x40f1b0, RVA 0x00f1b0 (`C_animations.cpp:490-739`,
/// `C_animations_machine_de_luxe::Tick`).
///
/// Advances the animation machine by `time` milliseconds:
/// 1. Stops finished once-mode animations in slots 0 and 1.
/// 2. Advances two-slot stage blending (without `model->Tick(0)`).
/// 3. Interpolates `track` (and `prev_track` blend) or `prev_track` alone,
///    applying `track_matrix`, `track_pos`, `track_offset`, and jump
///    `GetLandOffset`, then dispatches `SetDir`/`SetPos` (`+ Update` for bare
///    models) and sets `ANIMTICK_END` in the track's last 250 ms.
/// 4. Spreads `correction_offset` over `correction_speed` while `correcting`.
/// 5. Fades the slot-2 extended animation (calling weapon repair on actor
///    fade-out completion) and triggers `DelExtendedAnim(4.0f)` when
///    `ext_once` counts down to `<= 0`.
pub fn animation_tick<B: AnimationTickBackend>(
    machine: &mut AnimationMachine,
    time: u32,
    tracks: &[AnimTrack],
    backend: &mut B,
) -> Result<u32, AnimationTickError<B::Error>> {
    if machine.disabled {
        return Ok(0);
    }
    let mut flags: u32 = 0;
    let Some(model_id) = machine.model else {
        return Ok(ANIMTICK_NO_MODEL);
    };
    let target = if let Some(actor) = machine.actor {
        AnimationTickTarget::Actor(actor)
    } else if let Some(element) = machine.element {
        AnimationTickTarget::Element(element)
    } else {
        AnimationTickTarget::Model(model_id)
    };

    if machine.anim0_on && machine.anim0_once {
        let on = backend
            .model_anim_is_on(0)
            .map_err(AnimationTickError::Backend)?;
        if !on {
            backend
                .model_stop_animation(0)
                .map_err(AnimationTickError::Backend)?;
            machine.anim0_on = false;
            machine.stage_blending = false;
            machine.prev_track = -1;
            machine.anim0_once = false;
        }
    }
    if machine.anim1_on && machine.anim1_once {
        let on = backend
            .model_anim_is_on(1)
            .map_err(AnimationTickError::Backend)?;
        if !on {
            backend
                .model_stop_animation(1)
                .map_err(AnimationTickError::Backend)?;
            machine.anim1_on = false;
            machine.stage_blending = false;
            machine.prev_track = -1;
            machine.anim1_once = false;
        }
    }

    if machine.stage_blending {
        machine.blend += (time as f32 * 0.001f32) * machine.blend_speed;
        if machine.blend >= 1.0 {
            machine.blend = 1.0;
            machine.stage_blending = false;
            machine.prev_track = -1;
            if machine.anim1_on {
                backend
                    .model_stop_animation(1)
                    .map_err(AnimationTickError::Backend)?;
                machine.anim1_on = false;
            }
            if machine.anim0_on && machine.anim0_stop_blended {
                backend
                    .model_stop_animation(0)
                    .map_err(AnimationTickError::Backend)?;
                machine.anim0_on = false;
            }
        } else if machine.blend <= 0.0 {
            machine.blend = 0.0;
            machine.stage_blending = false;
            machine.prev_track = -1;
            if machine.anim0_on {
                backend
                    .model_stop_animation(0)
                    .map_err(AnimationTickError::Backend)?;
                machine.anim0_on = false;
            }
            if machine.anim1_on && machine.anim1_stop_blended {
                backend
                    .model_stop_animation(1)
                    .map_err(AnimationTickError::Backend)?;
                machine.anim1_on = false;
            }
        }
        let blend1 = 1.0 - machine.blend;
        backend
            .model_set_anim_blend(0, machine.blend)
            .map_err(AnimationTickError::Backend)?;
        backend
            .model_set_anim_blend(1, blend1)
            .map_err(AnimationTickError::Backend)?;
    }

    if machine.track != -1 {
        let track = lookup_track(tracks, machine.track, "track")?;
        machine.track_time = machine.track_time.wrapping_add(time);
        if machine.track_time > (track.length as u32) {
            machine.track_time = track.length as u32;
        }
        let key = (machine.track_time / (track.key_time as u32)) as usize;
        let next = key + 1;
        let mut dir = None;
        let mut pos = if next < track.positions.len() {
            let rest =
                (machine.track_time as i32).wrapping_sub((key as i32).wrapping_mul(track.key_time));
            let left = track.key_time.wrapping_sub(rest);
            let left_f = left as f32;
            let rest_f = rest as f32;
            let inv_key_time = 1.0f32 / (track.key_time as f32);
            let p0 = track.positions[key];
            let p1 = track.positions[next];
            if track.has_directions {
                let d0 = *track.directions.get(key).ok_or_else(|| {
                    AnimationTickError::Track(format!(
                        "Tick: track direction key {key} out of range (len {})",
                        track.directions.len()
                    ))
                })?;
                let d1 = *track.directions.get(next).ok_or_else(|| {
                    AnimationTickError::Track(format!(
                        "Tick: track direction key {next} out of range (len {})",
                        track.directions.len()
                    ))
                })?;
                let d = [
                    (d0[0] * left_f + d1[0] * rest_f) * inv_key_time,
                    (d0[1] * left_f + d1[1] * rest_f) * inv_key_time,
                    (d0[2] * left_f + d1[2] * rest_f) * inv_key_time,
                ];
                dir = Some(transform_point_inplace_0x2e920(d, &machine.track_matrix));
            }
            [
                (p0[0] * left_f + p1[0] * rest_f) * inv_key_time,
                (p0[1] * left_f + p1[1] * rest_f) * inv_key_time,
                (p0[2] * left_f + p1[2] * rest_f) * inv_key_time,
            ]
        } else {
            let p = track.positions.get(key).copied().ok_or_else(|| {
                AnimationTickError::Track(format!(
                    "Tick: track position key {key} out of range (len {})",
                    track.positions.len()
                ))
            })?;
            if track.has_directions {
                let d = *track.directions.get(key).ok_or_else(|| {
                    AnimationTickError::Track(format!(
                        "Tick: track direction key {key} out of range (len {})",
                        track.directions.len()
                    ))
                })?;
                dir = Some(transform_point_inplace_0x2e920(d, &machine.track_matrix));
            }
            p
        };

        pos = transform_point_inplace_0x2e920(pos, &machine.track_matrix);
        pos = add_vec3(pos, machine.track_pos);
        pos = add_vec3(pos, machine.track_offset);
        if machine.land_height != 0.0 {
            pos[1] += get_land_offset(machine, backend).map_err(AnimationTickError::Backend)?;
        }

        if machine.prev_track != -1 {
            let prev = lookup_track(tracks, machine.prev_track, "prev_track")?;
            let mut prev_ended = false;
            machine.prev_blend += (time as f32) * machine.prev_blend_speed;
            if machine.prev_blend >= 1.0 {
                prev_ended = true;
                machine.prev_blend = 1.0;
            }
            let prev_weight = 1.0 - machine.prev_blend;
            machine.prev_track_time = machine.prev_track_time.wrapping_add(time);
            if machine.prev_track_time > (prev.length as u32) {
                machine.prev_track_time = prev.length as u32;
            }
            let mut prev_pos = sample_track_position(prev, machine.prev_track_time, "prev_track")?;
            prev_pos = transform_point_inplace_0x2e920(prev_pos, &machine.prev_track_matrix);
            prev_pos = add_vec3(prev_pos, machine.prev_track_pos);
            prev_pos = add_vec3(prev_pos, machine.track_offset);
            if machine.land_height != 0.0 {
                prev_pos[1] +=
                    get_land_offset(machine, backend).map_err(AnimationTickError::Backend)?;
            }
            pos = [
                pos[0] * machine.prev_blend + prev_pos[0] * prev_weight,
                pos[1] * machine.prev_blend + prev_pos[1] * prev_weight,
                pos[2] * machine.prev_blend + prev_pos[2] * prev_weight,
            ];
            if prev_ended {
                machine.prev_track = -1;
            }
        }

        if let Some(d) = dir {
            backend
                .set_dir(target, d)
                .map_err(AnimationTickError::Backend)?;
        }
        set_pos_and_update(target, pos, backend)?;
        if machine.track_time > (track.length.wrapping_sub(250) as u32) {
            flags |= ANIMTICK_END;
        }
    } else if machine.prev_track != -1 {
        let prev = lookup_track(tracks, machine.prev_track, "prev_track")?;
        machine.prev_track_time = machine.prev_track_time.wrapping_add(time);
        let mut prev_ended = false;
        if machine.prev_track_time > (prev.length as u32) {
            machine.prev_track_time = prev.length as u32;
            prev_ended = true;
        }
        let mut pos = sample_track_position(prev, machine.prev_track_time, "prev_track")?;
        pos = transform_point_inplace_0x2e920(pos, &machine.prev_track_matrix);
        pos = add_vec3(pos, machine.prev_track_pos);
        pos = add_vec3(pos, machine.track_offset);
        if prev_ended {
            machine.prev_track = -1;
        }
        set_pos_and_update(target, pos, backend)?;
    }

    if machine.correcting {
        machine.correction += (time as f32) * machine.correction_speed;
        if machine.correction >= 1.0 {
            machine.correction = 1.0;
            machine.track_pos = add_vec3(machine.track_pos, machine.correction_offset);
            machine.correcting = false;
            // Native tests `!track` (track == 0, not -1; PS2 tests 0 too).
            if machine.track == 0 {
                machine.prev_track = -1;
            }
        }
        let mut corrected = backend
            .get_pos(target)
            .map_err(AnimationTickError::Backend)?;
        corrected[0] += machine.correction_offset[0] * machine.correction;
        corrected[1] += machine.correction_offset[1] * machine.correction;
        corrected[2] += machine.correction_offset[2] * machine.correction;
        set_pos_and_update(target, corrected, backend)?;
    }

    if machine.ext_fading && machine.ext_on {
        let mut set_blend = true;
        machine.ext_blend += (time as f32 * 0.001f32) * machine.ext_speed;
        if machine.ext_speed < 0.0 {
            if machine.ext_blend <= machine.ext_target {
                machine.ext_on = false;
                machine.ext_fading = false;
                backend
                    .model_stop_animation(2)
                    .map_err(AnimationTickError::Backend)?;
                set_blend = false;
                if let Some(actor_id) = machine.actor {
                    backend
                        .repair_displaced_weapon_if_needed(actor_id)
                        .map_err(AnimationTickError::Backend)?;
                }
            }
        } else if machine.ext_blend >= machine.ext_target {
            machine.ext_blend = machine.ext_target;
            machine.ext_fading = false;
        }
        if set_blend {
            backend
                .model_set_anim_blend(2, machine.ext_blend)
                .map_err(AnimationTickError::Backend)?;
        }
    }

    if machine.ext_once && machine.ext_on {
        machine.ext_end = machine.ext_end.wrapping_sub(time as i32);
        if machine.ext_end <= 0 {
            del_extended_anim(machine, 4.0);
        }
    }

    Ok(flags)
}

/// FUNCTION: GAME 0x410060, RVA 0x010060 (`C_animations.cpp:745-777`,
/// `SetExtendedAnim`).
///
/// Starts the slot-2 extended animation. `set_end` is the slot-2 set length
/// (`None` = missing set, early return like `!set`). With `speed > 0` the
/// blend fades from 0 to `target`; otherwise it snaps to `target`.
/// Once-mode arms `ext_end` 250 ms before the end (half length for short
/// animations). Returns whether the machine changed.
pub fn set_extended_anim(
    machine: &mut AnimationMachine,
    set_end: Option<u32>,
    target: f32,
    speed: f32,
    once: bool,
) -> bool {
    if machine.disabled || set_end.is_none() {
        return false;
    }
    machine.ext_blocks_ready = false;
    machine.unknown_10e = 0xffff;
    if speed > 0.0 {
        machine.ext_fading = true;
        machine.ext_blend = 0.0;
        machine.ext_target = target;
        machine.ext_speed = speed;
    } else {
        machine.ext_blend = target;
        machine.ext_fading = false;
    }
    machine.ext_once = once;
    machine.ext_on = true;
    if once {
        let length = set_end.unwrap_or(0) as i32;
        let mut end = length - 250;
        if end < 0 {
            end = length / 2;
        }
        machine.ext_end = end;
    }
    true
}

/// FUNCTION: GAME 0x410150, RVA 0x010150 (`C_animations.cpp:780-799`,
/// `DelExtendedAnim`).
///
/// Fades the slot-2 animation out at `speed`, or stops it immediately when
/// `speed <= 0`. No-op while disabled or when no extended animation is on.
/// Returns whether the machine changed.
pub fn del_extended_anim(machine: &mut AnimationMachine, speed: f32) -> bool {
    if machine.disabled || !machine.ext_on {
        return false;
    }
    machine.unknown_10e = 0xffff;
    if speed > 0.0 {
        machine.ext_speed = -speed;
        machine.ext_fading = true;
        machine.ext_target = 0.0;
        machine.ext_once = false;
    } else {
        machine.ext_on = false;
        machine.ext_fading = false;
        machine.ext_once = false;
    }
    true
}

fn find_track<'a>(tracks: &'a [AnimTrack], name: &str) -> Option<&'a AnimTrack> {
    tracks
        .iter()
        .rev()
        .find(|t| t.name.eq_ignore_ascii_case(name))
}

/// FUNCTION: GAME 0x410310, RVA 0x010310 (`C_animations.cpp:825-832`,
/// `GetEndPointOfTCK`).
///
/// Returns the last key position of the named track. Pure lookup: missing
/// tracks report `None` (the original would try `LoadTrack` through the
/// chunk-file device, which has no owner here).
pub fn get_end_point_of_tck(tracks: &[AnimTrack], name: &str) -> Option<[f32; 3]> {
    find_track(tracks, name)?.positions.last().copied()
}

/// FUNCTION: GAME 0x410350, RVA 0x010350 (`C_animations.cpp:836-848`,
/// `GetMixingPointOfTCK`).
///
/// Returns the key 250 ms before the track end
/// (`positions[count - 250 / key_time]`). `None` without the track, for
/// tracks of 250 ms or less, for nonpositive `key_time`, or for a short key
/// list. Pure lookup; file loading stays with the caller.
pub fn get_mixing_point_of_tck(tracks: &[AnimTrack], name: &str) -> Option<[f32; 3]> {
    let track = find_track(tracks, name)?;
    if track.length as u32 <= 250 || track.key_time <= 0 {
        return None;
    }
    let back = 250 / track.key_time;
    if back <= 0 {
        return None;
    }
    let index = track.positions.len().checked_sub(back as usize)?;
    track.positions.get(index).copied()
}

fn rotate_xz(v: [f32; 3], angle: f32) -> [f32; 3] {
    let (s, c) = angle.sin_cos();
    [v[0] * c + v[2] * s, v[1], -v[0] * s + v[2] * c]
}

/// FUNCTION: GAME 0x4101d0, RVA 0x0101d0 (`C_animations.cpp:804-822`,
/// `GetPlacementFromTCK`).
///
/// Displacement from the last key to the first (`first - last`) plus the
/// facing after the turn from the first to the last key direction. The angle
/// is the signed XZ turn `atan2(first) - atan2(last)`; `dir` is `(0,0,1)`
/// rotated by it and the displacement is rotated the same way. `None`
/// without the track or without keys. Pure lookup; file loading stays with
/// the caller.
pub fn get_placement_from_tck(tracks: &[AnimTrack], name: &str) -> Option<([f32; 3], [f32; 3])> {
    let track = find_track(tracks, name)?;
    let first = *track.positions.first()?;
    let last = *track.positions.last()?;
    let mut pos = [first[0] - last[0], first[1] - last[1], first[2] - last[2]];
    if track.has_directions && !track.directions.is_empty() {
        let first_dir = *track.directions.first()?;
        let last_dir = *track.directions.last()?;
        let angle = first_dir[0].atan2(first_dir[2]) - last_dir[0].atan2(last_dir[2]);
        pos = rotate_xz(pos, angle);
        return Some((pos, rotate_xz([0.0, 0.0, 1.0], angle)));
    }
    Some((pos, [0.0, 0.0, 1.0]))
}

/// Stage-blend sink (native `StopAnimation`/`SetAnimBlend`/`Tick`).
pub trait StageBlendBackend {
    fn stop_animation(&mut self, slot: u32);
    fn set_anim_blend(&mut self, slot: u32, blend: f32);
    fn tick_model(&mut self, delta: u32);
}

/// FUNCTION: GAME 0x4103d0, RVA 0x0103d0 (`C_animations.cpp:851-892`,
/// `StageBlendingTick`).
///
/// Advances `blend` by `time_ms * 0.001 * blend_speed`, clamps at `[0, 1]`,
/// stops the blended-out slot (honouring its `stop_blended` word), writes
/// both slot blends and ticks the model with 0. Returns whether the model
/// was ticked; `false` leaves every word untouched.
pub fn stage_blending_tick(
    machine: &mut AnimationMachine,
    time_ms: u32,
    backend: &mut impl StageBlendBackend,
) -> bool {
    if machine.disabled || machine.model.is_none() || !machine.stage_blending {
        return false;
    }
    machine.blend += (time_ms as f32 * 0.001) * machine.blend_speed;
    if machine.blend >= 1.0 {
        machine.blend = 1.0;
        machine.stage_blending = false;
        machine.prev_track = -1;
        if machine.anim1_on {
            backend.stop_animation(1);
            machine.anim1_on = false;
        }
        if machine.anim0_on && machine.anim0_stop_blended {
            backend.stop_animation(0);
            machine.anim0_on = false;
        }
    } else if machine.blend <= 0.0 {
        machine.blend = 0.0;
        machine.stage_blending = false;
        machine.prev_track = -1;
        if machine.anim0_on {
            backend.stop_animation(0);
            machine.anim0_on = false;
        }
        if machine.anim1_on && machine.anim1_stop_blended {
            backend.stop_animation(1);
            machine.anim1_on = false;
        }
    }
    let blend1 = 1.0 - machine.blend;
    backend.set_anim_blend(0, machine.blend);
    backend.set_anim_blend(1, blend1);
    backend.tick_model(0);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_tracks() -> Vec<AnimTrack> {
        vec![
            AnimTrack {
                name: "walk.tck".to_string(),
                length: 1000,
                key_time: 100,
                start_pos: [0.0; 3],
                end_pos: [9.0, 0.0, 0.0],
                has_directions: false,
                positions: vec![[0.0, 0.0, 0.0], [9.0, 0.0, 0.0]],
                directions: vec![],
            },
            AnimTrack {
                name: "run.tck".to_string(),
                length: 500,
                key_time: 50,
                start_pos: [0.0; 3],
                end_pos: [4.0, 0.0, 0.0],
                has_directions: true,
                positions: (0..10).map(|i| [i as f32, 0.0, 0.0]).collect(),
                directions: vec![[0.0, 0.0, 1.0]; 10],
            },
        ]
    }

    fn tck(version: u32, positions: &[[f32; 3]], directions: &[[f32; 3]]) -> Vec<u8> {
        let mut bytes = version.to_le_bytes().to_vec();
        for value in [1.0f32, 2.0, 3.0, -4.0, 5.5, f32::from_bits(0x8000_0000)] {
            bytes.extend(value.to_bits().to_le_bytes());
        }
        bytes.extend(1300u32.to_le_bytes());
        bytes.extend(25u32.to_le_bytes());
        for keys in [positions, directions] {
            bytes.extend((keys.len() as u32).to_le_bytes());
            for key in keys {
                for value in key {
                    bytes.extend(value.to_bits().to_le_bytes());
                }
            }
        }
        bytes
    }

    #[test]
    fn rva_00e020_load_track_reads_the_tck_layout_and_appends() {
        // GAME 0x40e020, mafia-re c894500 game/actors/C_animations.cpp:44-91.
        let file = tck(
            4,
            &[[0.25, 0.0, -1.0], [0.5, 0.0, -2.0]],
            &[[0.0, 0.0, 1.0]],
        );
        let mut paths = Vec::new();
        let mut open = |path: &str| {
            paths.push(path.to_string());
            Ok(match path {
                "anims\\turn1.tck" => Some(file.clone()),
                "anims\\old.tck" => Some(tck(3, &[], &[])),
                _ => None,
            })
        };
        let mut tracks = AnimationTracks::default();
        assert_eq!(tracks.load_track(b"turn1.tck", &mut open), Ok(0));
        let track = &tracks.tracks()[0];
        assert_eq!(track.name, "turn1.tck");
        assert_eq!((track.length, track.key_time), (1300, 25));
        assert_eq!(track.start_pos, [1.0, 2.0, 3.0]);
        // The bits are kept, -0.0 included.
        assert_eq!(track.end_pos[2].to_bits(), 0x8000_0000);
        assert_eq!(track.positions, vec![[0.25, 0.0, -1.0], [0.5, 0.0, -2.0]]);
        assert_eq!(track.directions, vec![[0.0, 0.0, 1.0]]);
        assert!(track.has_directions);
        // A loaded name, in any case, returns its index without a file.
        assert_eq!(tracks.load_track(b"TURN1.TCK", &mut open), Ok(0));
        // Duplicate names in the vector resolve from the last index (reverse scan).
        tracks.tracks.push(AnimTrack {
            name: "TURN1.tck".into(),
            ..tracks.tracks[0].clone()
        });
        assert_eq!(tracks.load_track(b"turn1.tck", &mut open), Ok(1));
        tracks.tracks.pop();
        // No file and another version: -1 with nothing appended.
        assert_eq!(tracks.load_track(b"Nuda01.tck", &mut open), Ok(-1));
        assert_eq!(tracks.load_track(b"old.tck", &mut open), Ok(-1));
        assert_eq!(tracks.tracks().len(), 1);
        assert_eq!(
            paths,
            ["anims\\turn1.tck", "anims\\Nuda01.tck", "anims\\old.tck"]
        );
    }

    #[test]
    fn rva_00e020_load_track_refuses_short_files_and_overruns_with_no_effect() {
        let file = tck(4, &[[1.0; 3]], &[]);
        let opened_paths = std::cell::RefCell::new(Vec::new());
        let mut open = |path: &str| {
            opened_paths.borrow_mut().push(path.to_string());
            Ok(match path {
                "anims\\short.tck" => Some(file[..file.len() - 2].to_vec()),
                "anims\\empty.tck" => Some(Vec::new()),
                "anims\\tiny.tck" => Some(vec![4, 0, 0]),
                "anims\\negcount.tck" => {
                    let mut bad = tck(4, &[], &[]);
                    let pos_count_offset = 4 + 24 + 8;
                    bad[pos_count_offset..pos_count_offset + 4]
                        .copy_from_slice(&0xffff_ffffu32.to_le_bytes());
                    Some(bad)
                }
                "anims\\nodirs.tck" => Some(file.clone()),
                p if p.ends_with(".miss") => None,
                p if p.ends_with(".v3") => Some(tck(3, &[], &[])),
                _ => Some(file.clone()),
            })
        };
        let mut tracks = AnimationTracks::default();
        assert!(tracks.load_track(b"short.tck", &mut open).is_err());
        assert!(tracks.load_track(b"empty.tck", &mut open).is_err());
        assert!(tracks.load_track(b"tiny.tck", &mut open).is_err());
        assert!(tracks.load_track(b"negcount.tck", &mut open).is_err());
        // Embedded NUL and non-ASCII are refused before opening.
        let calls_before = opened_paths.borrow().len();
        assert!(tracks.load_track(b"a\0b.tck", &mut open).is_err());
        assert!(tracks.load_track(&[0x80, b'a'], &mut open).is_err());
        // 122 bytes + 7 ("anims\\" + NUL) = 129 > 128: refused before open.
        let path_over = [b'x'; 122];
        assert!(tracks.load_track(&path_over, &mut open).is_err());
        assert_eq!(opened_paths.borrow().len(), calls_before);
        // 121 bytes + 7 = 128 fits path[128]: reaches open, returns -1 on miss or version != 4.
        let mut path_fit_miss = vec![b'm'; 116];
        path_fit_miss.extend_from_slice(b".miss");
        assert_eq!(path_fit_miss.len(), 121);
        assert_eq!(tracks.load_track(&path_fit_miss, &mut open), Ok(-1));
        assert_eq!(opened_paths.borrow().len(), calls_before + 1);
        let mut name_32_v3 = vec![b'v'; 29];
        name_32_v3.extend_from_slice(b".v3");
        assert_eq!(name_32_v3.len(), 32);
        assert_eq!(tracks.load_track(&name_32_v3, &mut open), Ok(-1));
        // 32-byte name with version 4 overruns char name[32] strcpy.
        let long = [b'a'; 32];
        assert!(tracks.load_track(&long, &mut open).is_err());
        assert!(tracks.tracks().is_empty());
        // 31-byte name fits char name[32] (with NUL terminator).
        let exact_31 = [b'b'; 31];
        assert_eq!(tracks.load_track(&exact_31, &mut open), Ok(0));
        assert_eq!(tracks.tracks()[0].name.len(), 31);
        assert_eq!(
            tracks.predict_load_track(b"nodirs.tck", &mut open),
            Ok(TrackLoadPrediction::Appended {
                index: 1,
                positions: 1,
                directions: 0
            })
        );
        assert_eq!(tracks.tracks().len(), 1, "the prediction has no effect");
        assert_eq!(tracks.load_track(b"nodirs.tck", &mut open), Ok(1));
        assert!(!tracks.tracks()[1].has_directions);
        assert_eq!(
            tracks.predict_load_track(b"NODIRS.tck", &mut open),
            Ok(TrackLoadPrediction::Loaded(1))
        );
    }

    #[test]
    fn rva_00e510_clear_no_base_tracks_truncates() {
        // RVA 0x00e510.
        let mut tracks = sample_tracks();
        clear_no_base_tracks(&mut tracks, 1);
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].name, "walk.tck");
        clear_no_base_tracks(&mut tracks, 0);
        assert!(tracks.is_empty());
    }

    #[test]
    fn rva_00e660_init_actor_machine_clears_words() {
        // RVA 0x00e660.
        let machine = init_actor_machine(Some(7), Some(9));
        assert_eq!((machine.actor, machine.model), (Some(7), Some(9)));
        assert_eq!(machine.element, None);
        assert!(!machine.anim0_on && !machine.stage_blending);
        assert_eq!((machine.track, machine.prev_track), (-1, -1));
        assert_eq!(machine.next_start, -1.0);
        assert_eq!((machine.anim0_id, machine.anim1_id), (u32::MAX, u32::MAX));
    }

    #[test]
    fn rva_00e6d0_init_traffic_machine_binds_element() {
        // RVA 0x00e6d0.
        let machine = init_traffic_machine(Some(3), Some(4));
        assert_eq!((machine.element, machine.model), (Some(3), Some(4)));
        assert_eq!(machine.actor, None);
        assert_eq!(machine.unknown_10e, 0xffff);
    }

    #[test]
    fn rva_00e740_init_model_machine_binds_model_only() {
        // RVA 0x00e740.
        let machine = init_model_machine(Some(11));
        assert_eq!(machine.model, Some(11));
        assert_eq!((machine.actor, machine.element), (None, None));
        assert!(!machine.ext_on && !machine.disabled);
    }

    #[test]
    fn rva_00e7a0_reset_machine_keeps_owners() {
        // RVA 0x00e7a0.
        let mut machine = init_actor_machine(Some(1), Some(2));
        machine.anim0_on = true;
        machine.track = 5;
        machine.anim0_id = 42;
        reset_machine(&mut machine);
        assert_eq!((machine.actor, machine.model), (Some(1), Some(2)));
        assert!(!machine.anim0_on);
        assert_eq!(machine.track, -1);
        assert_eq!(machine.anim0_id, u32::MAX);
    }

    #[test]
    fn rva_00e7f0_equal_time_scales_proportionally() {
        // RVA 0x00e7f0.
        assert_eq!(equal_time(1000, 500, 2000), Some(1000));
        assert_eq!(equal_time(0, 0, 10), None);
        assert_eq!(equal_time(100, 150, 100), None);
    }

    #[test]
    fn rva_00e890_get_active_anim_time_needs_model_and_set() {
        // RVA 0x00e890.
        assert_eq!(get_active_anim_time(Some(1), Some(800), 123), (123, 800));
        assert_eq!(get_active_anim_time(None, Some(800), 123), (0, 0));
        assert_eq!(get_active_anim_time(Some(1), None, 123), (0, 0));
    }

    #[test]
    fn rva_00e8e0_stop_anims_stops_eight_slots() {
        // RVA 0x00e8e0.
        struct Log {
            stops: Vec<u32>,
        }
        impl SlotStopBackend for Log {
            fn stop_animation(&mut self, slot: u32) {
                self.stops.push(slot);
            }
        }
        let mut log = Log { stops: vec![] };
        stop_anims(Some(1), &mut log);
        assert_eq!(log.stops, (0..8).collect::<Vec<_>>());
        stop_anims(None, &mut log);
        assert_eq!(log.stops.len(), 8);
    }

    #[test]
    fn rva_00e900_recompile_matrix_moves_origins_and_clears_basis() {
        // RVA 0x00e900.
        let mut machine = init_model_machine(Some(1));
        machine.track_pos = [1.0, 0.0, 0.0];
        let shift = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [5.0, 0.0, 0.0, 1.0],
        ];
        recompile_matrix(&mut machine, shift, shift);
        assert_eq!(machine.track_pos, [6.0, 0.0, 0.0]);
        assert_eq!(
            (machine.track_matrix[3][0], machine.track_matrix[3][2]),
            (0.0, 0.0)
        );
    }

    #[test]
    fn rva_00e950_set_anim_slots_blending_tracks_and_correction() {
        // GAME 0x40e950: verified against llvm-objdump 0x40e950..0x40f168.
        #[derive(Default)]
        struct FakeBackend {
            pos: [f32; 3],
            local: [[f32; 4]; 4],
            next_set: u32,
            sets: std::collections::HashMap<u32, (i32, u32, [f32; 3], i32)>,
            slot_sets: [Option<u32>; 2],
            slot_times: [i32; 2],
            slot_blends: [f32; 2],
            slot_on: [bool; 2],
            ops: Vec<String>,
            fail_tick: bool,
            missing: bool,
        }
        impl SetAnimBackend for FakeBackend {
            type Set = u32;
            type Error = &'static str;
            fn model_pos(&mut self) -> Result<[f32; 3], Self::Error> {
                Ok(self.pos)
            }
            fn model_local_matrix(&mut self) -> Result<[[f32; 4]; 4], Self::Error> {
                Ok(self.local)
            }
            fn create_anim_set(&mut self, name: &[u8]) -> Result<Option<u32>, Self::Error> {
                let s = String::from_utf8_lossy(name).into_owned();
                self.ops.push(format!("create({s})"));
                if self.missing {
                    return Ok(None);
                }
                self.next_set += 1;
                let id = self.next_set;
                let (end_ms, delta) = match name {
                    b"breath01a.i3d" => (2000, [0.0; 3]),
                    b"walk.i3d" => (1000, [0.5, 0.25, -0.5]),
                    b"run.i3d" => (500, [0.0; 3]),
                    _ => (1200, [1.0, 2.0, 3.0]),
                };
                self.sets.insert(id, (end_ms, 0, delta, 1));
                Ok(Some(id))
            }
            fn release_anim_set(&mut self, set: u32) -> Result<(), Self::Error> {
                self.ops.push(format!("release({set})"));
                self.sets.get_mut(&set).unwrap().3 -= 1;
                Ok(())
            }
            fn set_anim_options(&mut self, set: u32, options: u32) -> Result<(), Self::Error> {
                self.ops.push(format!("options({set},{options})"));
                self.sets.get_mut(&set).unwrap().1 = options;
                Ok(())
            }
            fn anim_set_end_time(&self, set: u32) -> Result<i32, Self::Error> {
                Ok(self.sets[&set].0)
            }
            fn anim_base_delta(&self, set: u32) -> Result<[f32; 3], Self::Error> {
                Ok(self.sets[&set].2)
            }
            fn model_set_animation(
                &mut self,
                set: u32,
                slot: u32,
                weight: f32,
                mode: i32,
            ) -> Result<(), Self::Error> {
                self.ops.push(format!(
                    "set_anim(slot={slot},set={set},w={weight},m={mode})"
                ));
                self.slot_sets[slot as usize] = Some(set);
                self.slot_on[slot as usize] = true;
                Ok(())
            }
            fn model_set_anim_blend(&mut self, slot: u32, blend: f32) -> Result<(), Self::Error> {
                self.ops
                    .push(format!("blend({slot},{:#010x})", blend.to_bits()));
                self.slot_blends[slot as usize] = blend;
                Ok(())
            }
            fn model_stop_animation(&mut self, slot: u32) -> Result<(), Self::Error> {
                self.ops.push(format!("stop({slot})"));
                self.slot_on[slot as usize] = false;
                Ok(())
            }
            fn model_animation_set_end_time(&self, slot: u32) -> Result<Option<i32>, Self::Error> {
                Ok(self.slot_sets[slot as usize].map(|id| self.sets[&id].0))
            }
            fn model_anim_time(&self, slot: u32) -> Result<i32, Self::Error> {
                Ok(self.slot_times[slot as usize])
            }
            fn model_set_anim_time(&mut self, slot: u32, time: i32) -> Result<(), Self::Error> {
                self.ops.push(format!("set_time({slot},{time})"));
                self.slot_times[slot as usize] = time;
                Ok(())
            }
            fn model_tick(&mut self, delta: i32) -> Result<(), Self::Error> {
                self.ops.push(format!("tick({delta})"));
                if self.fail_tick {
                    return Err("tick failed");
                }
                Ok(())
            }
        }

        let mut no_open = |_: &str| Ok(None);
        let mut tracks = AnimationTracks::default();
        let mut backend = FakeBackend {
            pos: [10.0, 2.0, -3.0],
            local: [
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [-1.0, 0.0, 0.0, 0.0],
                [99.0, 88.0, 77.0, 1.0],
            ],
            ..Default::default()
        };

        // Disabled or model-less machines return early with zero backend calls.
        let mut none_model = init_model_machine(None);
        let p0 = SetAnimParams {
            stop_blended: false,
            equal_time: false,
            once: true,
            speed: 4.0,
            start: 0.0,
            use_track: false,
            load_track: false,
            scale: None,
            keep_track: false,
            id: 7,
        };
        set_anim(
            &mut none_model,
            b"breath01a.i3d",
            p0,
            &mut tracks,
            &mut no_open,
            &mut backend,
        )
        .unwrap();
        assert!(backend.ops.is_empty());

        // First animation: slot 0 immediately, anim0_once stays false (native 0x40ec31), Tick(0) + SetAnimTime(0, 500).
        let mut machine = init_model_machine(Some(1));
        set_anim(
            &mut machine,
            b"breath01a.i3d",
            SetAnimParams { start: 0.25, ..p0 },
            &mut tracks,
            &mut no_open,
            &mut backend,
        )
        .unwrap();
        assert!(machine.anim0_on && !machine.anim1_on && !machine.stage_blending);
        assert!(
            !machine.anim0_once,
            "first-anim branch does not write anim0_once"
        );
        assert_eq!((machine.anim_index, machine.anim0_id), (0, 7));
        assert_eq!(backend.slot_times[0], 500);
        assert_eq!(backend.sets[&1].1, I3DANIMOP_ONCE);
        assert_eq!(backend.sets[&1].3, 0, "caller reference released");

        // Second animation with equal_time=true: blends into slot 1, maps 500/2000 * 1000 = 250.
        set_anim(
            &mut machine,
            b"walk.i3d",
            SetAnimParams {
                stop_blended: true,
                equal_time: true,
                once: false,
                speed: 3.5,
                start: 0.5,
                use_track: false,
                load_track: false,
                scale: None,
                keep_track: false,
                id: 8,
            },
            &mut tracks,
            &mut no_open,
            &mut backend,
        )
        .unwrap();
        assert!(machine.anim0_on && machine.anim1_on && machine.stage_blending);
        assert_eq!(machine.blend.to_bits(), SET_ANIM_BLEND_HIGH.to_bits());
        assert_eq!(machine.blend_speed, -3.5);
        assert_eq!((machine.anim_index, machine.anim1_id), (1, 8));
        assert_eq!(backend.slot_times[1], 250);
        assert_eq!(backend.sets[&2].1, I3DANIMOP_LOOP);
        assert_eq!(backend.sets[&2].3, 0);

        // Third animation while both active & blend > 0.5: stops slot 1 and starts new anim in slot 1.
        // Also tests next_start overriding start.
        machine.next_start = 0.5;
        set_anim(
            &mut machine,
            b"run.i3d",
            SetAnimParams {
                start: -1.0,
                id: 9,
                ..p0
            },
            &mut tracks,
            &mut no_open,
            &mut backend,
        )
        .unwrap();
        assert_eq!(machine.next_start, -1.0);
        assert_eq!(machine.anim_index, 1);
        assert_eq!(machine.anim1_id, 9);
        assert_eq!(backend.slot_times[1], 250);
        assert!(backend.ops.iter().any(|op| op == "stop(1)"));

        // Fourth animation with blend <= 0.5: stops slot 0 and starts new anim in slot 0.
        machine.blend = 0.5;
        set_anim(
            &mut machine,
            b"walk.i3d",
            SetAnimParams {
                start: -1.0,
                id: 10,
                ..p0
            },
            &mut tracks,
            &mut no_open,
            &mut backend,
        )
        .unwrap();
        assert_eq!(machine.anim_index, 0);
        assert_eq!(machine.anim0_id, 10);
        assert_eq!(machine.blend.to_bits(), SET_ANIM_BLEND_LOW.to_bits());
        assert_eq!(machine.blend_speed, 4.0);
        assert!(backend.ops.iter().any(|op| op == "stop(0)"));

        // Track + keep_track + correction with "blnd" base delta and directions local matrix.
        tracks.tracks.push(AnimTrack {
            name: "walk.tck".into(),
            length: 500,
            key_time: 50,
            start_pos: [1.0, 0.0, 0.0],
            end_pos: [4.5, 1.25, 2.5],
            has_directions: true,
            positions: vec![[1.0, 0.0, 0.0], [4.5, 1.25, 2.5]],
            directions: vec![[0.0, 0.0, 1.0]],
        });
        machine.track = -1;
        set_anim(
            &mut machine,
            b"walk.i3d",
            SetAnimParams {
                once: false,
                use_track: true,
                load_track: false,
                scale: Some([2.0, 3.0, 4.0]),
                start: -1.0,
                ..p0
            },
            &mut tracks,
            &mut no_open,
            &mut backend,
        )
        .unwrap();
        assert_eq!(machine.track, 0);
        assert_eq!(machine.track_pos, [10.0, 2.0, -3.0]);
        assert_eq!(machine.track_matrix[3], [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(machine.track_matrix[1][1], 3.0);
        // Track forced once = true -> I3DANIMOP_ONCE even though params.once was false.
        assert_eq!(backend.sets[&5].1, I3DANIMOP_ONCE);

        // Transition off the track with keep_track=true, remaining = 500 - 100 = 400 >= 100.
        machine.track_time = 100;
        machine.land_height = 0.5;
        set_anim(
            &mut machine,
            b"walk.i3d",
            SetAnimParams {
                use_track: false,
                keep_track: true,
                start: -1.0,
                ..p0
            },
            &mut tracks,
            &mut no_open,
            &mut backend,
        )
        .unwrap();
        assert_eq!((machine.prev_track, machine.track), (0, -1));
        assert_eq!(machine.prev_track_pos, [10.0, 2.5, -3.0]);
        assert_eq!(machine.prev_blend_speed, 1.0f32 / 400.0);
        assert!(machine.correcting);
        assert_eq!(machine.correction_speed, 1.0f32 / 400.0);
        // diff = end_pos [4.5, 1.25, 2.5] - blnd delta [0.5, 0.25, -0.5] = [4.0, 1.0, 3.0].
        // Rotated by local (row0=[0,0,1], row1=[0,1,0], row2=[-1,0,0], row3=0) -> [-3.0, 1.0, 4.0].
        assert_eq!(machine.correction_offset, [-3.0, 1.0, 4.0]);

        // Tick error still releases the acquired animation set (zero refcount leak).
        backend.fail_tick = true;
        let err = set_anim(
            &mut machine,
            b"breath01a.i3d",
            SetAnimParams { start: 0.0, ..p0 },
            &mut tracks,
            &mut no_open,
            &mut backend,
        );
        assert_eq!(err, Err(SetAnimError::Backend("tick failed")));
        assert_eq!(
            backend.sets[&7].3, 0,
            "set released even when model_tick fails"
        );

        // Cache miss returns Ok(()) without touching slots after updating track state.
        backend.fail_tick = false;
        backend.missing = true;
        let before_index = machine.anim_index;
        set_anim(
            &mut machine,
            b"absent.i3d",
            p0,
            &mut tracks,
            &mut no_open,
            &mut backend,
        )
        .unwrap();
        assert_eq!(machine.anim_index, before_index);
    }

    #[test]
    fn rva_00e950_set_anim_track_chaining_boundaries_load_track_and_blnd_delta() {
        // Covers track-to-track chaining (prev_track != -1 -> next_track),
        // keep_track unsigned > 10 & signed >= 100 boundaries, directions.is_empty()
        // track_matrix correction, load_track=true, buff[64] overrun refusals,
        // and anim_base_delta_from_owner on present, absent, and truncated "blnd".
        #[derive(Default)]
        struct MinimalBackend {
            pos: [f32; 3],
            local: [[f32; 4]; 4],
            released: u32,
        }
        impl SetAnimBackend for MinimalBackend {
            type Set = u32;
            type Error = ();
            fn model_pos(&mut self) -> Result<[f32; 3], ()> {
                Ok(self.pos)
            }
            fn model_local_matrix(&mut self) -> Result<[[f32; 4]; 4], ()> {
                Ok(self.local)
            }
            fn create_anim_set(&mut self, _: &[u8]) -> Result<Option<u32>, ()> {
                Ok(Some(1))
            }
            fn release_anim_set(&mut self, _: u32) -> Result<(), ()> {
                self.released += 1;
                Ok(())
            }
            fn set_anim_options(&mut self, _: u32, _: u32) -> Result<(), ()> {
                Ok(())
            }
            fn anim_set_end_time(&self, _: u32) -> Result<i32, ()> {
                Ok(1000)
            }
            fn anim_base_delta(&self, _: u32) -> Result<[f32; 3], ()> {
                Ok([0.0; 3])
            }
            fn model_set_animation(&mut self, _: u32, _: u32, _: f32, _: i32) -> Result<(), ()> {
                Ok(())
            }
            fn model_set_anim_blend(&mut self, _: u32, _: f32) -> Result<(), ()> {
                Ok(())
            }
            fn model_stop_animation(&mut self, _: u32) -> Result<(), ()> {
                Ok(())
            }
            fn model_animation_set_end_time(&self, _: u32) -> Result<Option<i32>, ()> {
                Ok(Some(1000))
            }
            fn model_anim_time(&self, _: u32) -> Result<i32, ()> {
                Ok(0)
            }
            fn model_set_anim_time(&mut self, _: u32, _: i32) -> Result<(), ()> {
                Ok(())
            }
            fn model_tick(&mut self, _: i32) -> Result<(), ()> {
                Ok(())
            }
        }

        let mut tracks = AnimationTracks::default();
        // Track 0 ("a.tck"): NO directions -> correction uses track_matrix (not model local).
        tracks.tracks.push(AnimTrack {
            name: "a.tck".into(),
            length: 500,
            key_time: 50,
            start_pos: [0.0; 3],
            end_pos: [6.0, 2.0, 4.0],
            has_directions: false,
            positions: vec![[0.0; 3], [2.0, 0.0, 1.0]],
            directions: vec![],
        });
        // Loadable track "b.tck" via load_track=true.
        let b_tck = tck(4, &[[0.0; 3], [1.0, 0.0, 0.0]], &[]);
        let mut open = |path: &str| {
            Ok(if path == "anims\\b.tck" {
                Some(b_tck.clone())
            } else {
                None
            })
        };
        let mut backend = MinimalBackend {
            pos: [0.0; 3],
            local: [
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [-1.0, 0.0, 0.0, 0.0],
                [50.0, 60.0, 70.0, 1.0],
            ],
            released: 0,
        };
        let base_params = SetAnimParams {
            stop_blended: false,
            equal_time: false,
            once: false,
            speed: 4.0,
            start: -1.0,
            use_track: false,
            load_track: false,
            scale: None,
            keep_track: true,
            id: 1,
        };

        // 1. keep_track boundaries on track 0 (length = 500):
        // rem_u == 10 -> <= 10 -> prev_track = -1.
        let mut m = init_model_machine(Some(1));
        m.track = 0;
        m.track_time = 490;
        set_anim(
            &mut m,
            b"a.i3d",
            base_params,
            &mut tracks,
            &mut open,
            &mut backend,
        )
        .unwrap();
        assert_eq!(m.prev_track, -1);

        // 10 < rem_u < 100 (rest == 99 < 100) -> prev_track = -1.
        m.track = 0;
        m.track_time = 401;
        set_anim(
            &mut m,
            b"a.i3d",
            base_params,
            &mut tracks,
            &mut open,
            &mut backend,
        )
        .unwrap();
        assert_eq!(m.prev_track, -1);

        // track_time > length -> unsigned wrap rem_u > 10, then signed rest < 100 -> prev_track = -1.
        m.track = 0;
        m.track_time = 510;
        set_anim(
            &mut m,
            b"a.i3d",
            base_params,
            &mut tracks,
            &mut open,
            &mut backend,
        )
        .unwrap();
        assert_eq!(m.prev_track, -1);

        // 2. Track-to-track chaining at rest == 100 with load_track=true & directions empty:
        // prev_track = 0 (a.tck), next track = 1 (b.tck loaded from open, start_pos=[1,2,3]).
        m.track = 0;
        m.track_time = 400; // rest = 100 >= 100
        m.track_pos = [10.0, 1.0, 20.0];
        m.land_height = 0.5;
        // prev_track_matrix scales by 2 along X and swaps nothing.
        m.track_matrix = [
            [2.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 3.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        set_anim(
            &mut m,
            b"b.i3d",
            SetAnimParams {
                use_track: true,
                load_track: true,
                ..base_params
            },
            &mut tracks,
            &mut open,
            &mut backend,
        )
        .unwrap();
        assert_eq!((m.prev_track, m.track), (0, 1));
        assert_eq!(m.prev_track_pos, [10.0, 1.5, 20.0]);
        // track_pos = prev_track_pos + (last_pos [2,0,1] *= prev_track_matrix diag(2,1,3)) = [14, 1.5, 23].
        assert_eq!(m.track_pos, [14.0, 1.5, 23.0]);
        // b.tck start_pos = [1,2,3], a.tck end_pos = [6,2,4] -> diff = [5,0,1].
        // a.tck has no directions -> uses m.track_matrix (copied from backend.local with row 3 zeroed):
        // X = 1*(-1) + 0 + 5*0 = -1, Y = 0, Z = 1*0 + 5*1 = 5.
        assert!(m.correcting);
        assert_eq!(m.correction_speed, 1.0f32 / 100.0);
        assert_eq!(m.correction_offset, [-1.0, 0.0, 5.0]);

        // 3. buff[64] overrun refusals (name.len() >= 64 and stem.len() + 5 > 64).
        let name_64 = [b'a'; 64];
        assert!(matches!(
            set_anim(
                &mut m,
                &name_64,
                SetAnimParams {
                    use_track: true,
                    ..base_params
                },
                &mut tracks,
                &mut open,
                &mut backend,
            ),
            Err(SetAnimError::Track(_))
        ));
        let stem_60_no_ext = [b'b'; 60]; // 60 + 5 (".tck\0") = 65 > 64
        assert!(matches!(
            set_anim(
                &mut m,
                &stem_60_no_ext,
                SetAnimParams {
                    use_track: true,
                    ..base_params
                },
                &mut tracks,
                &mut open,
                &mut backend,
            ),
            Err(SetAnimError::Track(_))
        ));

        // 4. anim_base_delta_from_owner: present, absent, and truncated "blnd" (never panics).
        use crate::animation_set_keys::{
            AnimationSetData, AnimationSetOwner, FrameAnim, ANIMF_POS,
        };
        let push_f32 = |words: &mut Vec<u16>, v: f32| {
            let bits = v.to_bits();
            words.push((bits & 0xffff) as u16);
            words.push((bits >> 16) as u16);
        };
        let mut blnd_words = vec![ANIMF_POS as u16, 0, 1, 0];
        for v in [1.25f32, -2.5, 3.75] {
            push_f32(&mut blnd_words, v);
        }
        let make_owner = |name: &[u8], keys_words: Vec<u16>| AnimationSetOwner {
            vtable_ls3df: 0x1009_b3e0,
            refcount: 1,
            options: 1,
            data: Some(AnimationSetData {
                num_anims: 1,
                end_time: 10,
                anims: vec![FrameAnim {
                    frame_name: name.to_vec(),
                    keys_words,
                    guard_lo: 0,
                    guard_hi: 0,
                }],
            }),
        };
        assert_eq!(
            anim_base_delta_from_owner(&make_owner(b"blnd", blnd_words)),
            [1.25, -2.5, 3.75]
        );
        assert_eq!(
            anim_base_delta_from_owner(&make_owner(b"other", vec![ANIMF_POS as u16, 0, 1, 0])),
            [0.0; 3]
        );
        // Truncated right after count word -> returns [0.0; 3] without panicking!
        assert_eq!(
            anim_base_delta_from_owner(&make_owner(b"blnd", vec![ANIMF_POS as u16, 0, 1])),
            [0.0; 3]
        );
    }

    #[test]
    fn rva_00f170_is_active_matches_native_terms() {
        // RVA 0x00f170.
        let mut machine = init_model_machine(Some(1));
        assert!(!is_active(&machine));
        machine.stage_blending = true;
        assert!(is_active(&machine));
        machine.stage_blending = false;
        machine.track = 2;
        assert!(is_active(&machine));
        machine.track = -1;
        machine.ext_on = true;
        machine.ext_once = true;
        assert!(is_active(&machine));
        machine.disabled = true;
        assert!(!is_active(&machine));
    }

    struct TickProbe {
        anim_on: [bool; 3],
        end_times: [Option<u32>; 3],
        anim_times: [u32; 3],
        pos: [f32; 3],
        events: Vec<String>,
    }

    impl TickProbe {
        fn new() -> Self {
            Self {
                anim_on: [true, true, true],
                end_times: [Some(1000), Some(1000), Some(1000)],
                anim_times: [0, 0, 0],
                pos: [0.0; 3],
                events: Vec::new(),
            }
        }
    }

    impl AnimationTickBackend for TickProbe {
        type Error = &'static str;

        fn model_anim_is_on(&self, slot: u32) -> Result<bool, Self::Error> {
            Ok(self.anim_on[slot as usize])
        }
        fn model_stop_animation(&mut self, slot: u32) -> Result<(), Self::Error> {
            self.anim_on[slot as usize] = false;
            self.events.push(format!("stop({slot})"));
            Ok(())
        }
        fn model_set_anim_blend(&mut self, slot: u32, blend: f32) -> Result<(), Self::Error> {
            self.events.push(format!("blend({slot},{blend:.3})"));
            Ok(())
        }
        fn model_animation_set_end_time(&self, slot: u32) -> Result<Option<u32>, Self::Error> {
            Ok(self.end_times[slot as usize])
        }
        fn model_anim_time(&self, slot: u32) -> Result<u32, Self::Error> {
            Ok(self.anim_times[slot as usize])
        }
        fn get_pos(&self, _target: AnimationTickTarget) -> Result<[f32; 3], Self::Error> {
            Ok(self.pos)
        }
        fn set_pos(
            &mut self,
            target: AnimationTickTarget,
            pos: [f32; 3],
        ) -> Result<(), Self::Error> {
            self.pos = pos;
            self.events.push(format!(
                "set_pos({target:?},{:.2},{:.2},{:.2})",
                pos[0], pos[1], pos[2]
            ));
            Ok(())
        }
        fn set_dir(
            &mut self,
            target: AnimationTickTarget,
            dir: [f32; 3],
        ) -> Result<(), Self::Error> {
            self.events.push(format!(
                "set_dir({target:?},{:.2},{:.2},{:.2})",
                dir[0], dir[1], dir[2]
            ));
            Ok(())
        }
        fn model_update(&mut self) -> Result<(), Self::Error> {
            self.events.push("update".to_string());
            Ok(())
        }
        fn repair_displaced_weapon_if_needed(&mut self, actor: u32) -> Result<(), Self::Error> {
            self.events.push(format!("repair_weapon({actor})"));
            Ok(())
        }
    }

    #[test]
    fn rva_00f1b0_animation_tick_disabled_and_no_model_gates() {
        // RVA 0x00f1b0: disabled returns 0; missing model returns ANIMTICK_NO_MODEL.
        let mut probe = TickProbe::new();
        let mut disabled = init_model_machine(None);
        disabled.disabled = true;
        assert_eq!(animation_tick(&mut disabled, 16, &[], &mut probe), Ok(0));
        assert!(probe.events.is_empty());

        let mut no_model = init_model_machine(None);
        assert_eq!(
            animation_tick(&mut no_model, 16, &[], &mut probe),
            Ok(ANIMTICK_NO_MODEL)
        );
        assert!(probe.events.is_empty());
    }

    #[test]
    fn rva_00f1b0_animation_tick_stops_finished_once_slots_and_stage_blends() {
        // RVA 0x00f1b0: finished once-mode slots stop and clear stage_blending/prev_track;
        // stage blending clamps at [0, 1], honours stop_blended, and sets slot 0/1 blends.
        let mut probe = TickProbe::new();
        probe.anim_on[0] = false;
        let mut machine = init_model_machine(Some(1));
        machine.anim0_on = true;
        machine.anim0_once = true;
        machine.stage_blending = true;
        machine.prev_track = 0;
        assert_eq!(animation_tick(&mut machine, 16, &[], &mut probe), Ok(0));
        assert!(!machine.anim0_on && !machine.anim0_once && !machine.stage_blending);
        assert_eq!(machine.prev_track, -1);
        assert_eq!(probe.events, vec!["stop(0)"]);

        // Positive blend reaching >= 1.0 stops slot 1 and respects anim0_stop_blended.
        let mut probe2 = TickProbe::new();
        let mut m2 = init_model_machine(Some(1));
        m2.anim0_on = true;
        m2.anim0_stop_blended = true;
        m2.anim1_on = true;
        m2.stage_blending = true;
        m2.blend = 0.8;
        m2.blend_speed = 4.0;
        m2.prev_track = 1;
        assert_eq!(animation_tick(&mut m2, 100, &[], &mut probe2), Ok(0));
        assert_eq!(m2.blend, 1.0);
        assert!(!m2.stage_blending && !m2.anim0_on && !m2.anim1_on);
        assert_eq!(m2.prev_track, -1);
        assert_eq!(
            probe2.events,
            vec!["stop(1)", "stop(0)", "blend(0,1.000)", "blend(1,0.000)"]
        );

        // Negative blend reaching <= 0.0 stops slot 0 and respects anim1_stop_blended.
        let mut probe3 = TickProbe::new();
        let mut m3 = init_model_machine(Some(1));
        m3.anim0_on = true;
        m3.anim1_on = true;
        m3.anim1_stop_blended = true;
        m3.stage_blending = true;
        m3.blend = 0.1;
        m3.blend_speed = -5.0;
        assert_eq!(animation_tick(&mut m3, 50, &[], &mut probe3), Ok(0));
        assert_eq!(m3.blend, 0.0);
        assert!(!m3.stage_blending && !m3.anim0_on && !m3.anim1_on);
        assert_eq!(
            probe3.events,
            vec!["stop(0)", "stop(1)", "blend(0,0.000)", "blend(1,1.000)"]
        );
    }

    #[test]
    fn rva_00f1b0_animation_tick_interpolates_track_dir_land_and_end_flag() {
        // RVA 0x00f1b0: interpolates track pos + dir, adds track_pos + track_offset + land_offset,
        // updates bare model with Update(), and signals ANIMTICK_END in the final 250 ms.
        let tracks = vec![AnimTrack {
            name: "step.tck".to_string(),
            length: 400,
            key_time: 100,
            start_pos: [0.0; 3],
            end_pos: [4.0, 0.0, 0.0],
            has_directions: true,
            positions: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [2.0, 0.0, 0.0],
                [3.0, 0.0, 0.0],
                [4.0, 0.0, 0.0],
            ],
            directions: vec![
                [0.0, 0.0, 1.0],
                [0.0, 0.0, 1.0],
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
            ],
        }];
        let mut probe = TickProbe::new();
        // Land offset: end_time = 1000 -> length = 760, anim_time = 380 -> f = 0.5 -> +1.0 y.
        probe.end_times[0] = Some(1000);
        probe.anim_times[0] = 380;

        let mut machine = init_model_machine(Some(7));
        machine.track = 0;
        machine.track_time = 100;
        machine.track_pos = [10.0, 0.0, 0.0];
        machine.track_offset = [0.0, 0.0, 2.0];
        machine.land_height = 2.0;
        machine.land_reverse = false;
        machine.land_slot = 0;

        // Step 50 ms -> track_time = 150 (exact midpoint between key 1 and key 2).
        // 150 <= 400 - 250 (150), so ANIMTICK_END is NOT set yet.
        let flags = animation_tick(&mut machine, 50, &tracks, &mut probe).unwrap();
        assert_eq!(flags, 0);
        assert_eq!(machine.track_time, 150);
        assert_eq!(
            probe.events,
            vec![
                "set_dir(Model(7),0.50,0.00,0.50)",
                "set_pos(Model(7),11.50,1.00,2.00)",
                "update",
            ]
        );

        // Step 1 ms -> track_time = 151 > 150 -> ANIMTICK_END set!
        probe.events.clear();
        machine.land_reverse = true; // 1.0 - 0.5 = 0.5, still +1.0 y.
        let flags2 = animation_tick(&mut machine, 1, &tracks, &mut probe).unwrap();
        assert_eq!(flags2, ANIMTICK_END);
        assert_eq!(machine.track_time, 151);
    }

    #[test]
    fn rva_00f1b0_animation_tick_blends_prev_track_and_prev_only_path() {
        // RVA 0x00f1b0: track + prev_track blend and prev_track-only path on actor/element targets.
        let tracks = vec![
            AnimTrack {
                name: "old.tck".to_string(),
                length: 200,
                key_time: 100,
                start_pos: [0.0; 3],
                end_pos: [2.0, 0.0, 0.0],
                has_directions: false,
                positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]],
                directions: vec![],
            },
            AnimTrack {
                name: "new.tck".to_string(),
                length: 400,
                key_time: 100,
                start_pos: [0.0; 3],
                end_pos: [4.0, 0.0, 0.0],
                has_directions: false,
                positions: vec![
                    [0.0, 0.0, 0.0],
                    [10.0, 0.0, 0.0],
                    [20.0, 0.0, 0.0],
                    [30.0, 0.0, 0.0],
                    [40.0, 0.0, 0.0],
                ],
                directions: vec![],
            },
        ];

        // Blended track + prev_track on an Actor (no model->Update).
        let mut probe = TickProbe::new();
        let mut machine = init_actor_machine(Some(42), Some(9));
        machine.track = 1;
        machine.track_time = 0;
        machine.prev_track = 0;
        machine.prev_track_time = 0;
        machine.prev_blend = 0.0;
        machine.prev_blend_speed = 0.005; // 100 ms -> prev_blend = 0.5
        let flags = animation_tick(&mut machine, 100, &tracks, &mut probe).unwrap();
        assert_eq!(flags, 0);
        assert_eq!(machine.prev_track, 0);
        // track pos = 10.0, prev pos = 1.0, blend 0.5 -> 5.5
        assert_eq!(probe.events, vec!["set_pos(Actor(42),5.50,0.00,0.00)"]);

        // Next 100 ms -> prev_blend reaches 1.0 -> prev_track cleared to -1.
        probe.events.clear();
        let flags2 = animation_tick(&mut machine, 100, &tracks, &mut probe).unwrap();
        assert_eq!(flags2, ANIMTICK_END); // track_time = 200 > 400 - 250 = 150
        assert_eq!(machine.prev_track, -1);
        assert_eq!(probe.events, vec!["set_pos(Actor(42),20.00,0.00,0.00)"]);

        // prev_track-only path (track == -1) on a traffic Element, finishing at length.
        let mut probe3 = TickProbe::new();
        let mut elem = init_traffic_machine(Some(77), Some(9));
        elem.track = -1;
        elem.prev_track = 0;
        elem.prev_track_time = 150;
        elem.prev_track_pos = [1.0, 2.0, 3.0];
        let flags3 = animation_tick(&mut elem, 100, &tracks, &mut probe3).unwrap();
        assert_eq!(flags3, 0);
        assert_eq!(elem.prev_track, -1);
        assert_eq!(elem.prev_track_time, 200);
        assert_eq!(probe3.events, vec!["set_pos(Element(77),3.00,2.00,3.00)"]);
    }

    #[test]
    fn rva_00f1b0_animation_tick_correction_and_extended_fade_and_once() {
        // RVA 0x00f1b0: correction spreading, track==0 clears prev_track, ext fade-in/out + weapon repair,
        // and ext_once countdown calling DelExtendedAnim(4.0).
        let mut probe = TickProbe::new();
        probe.pos = [10.0, 0.0, 0.0];
        let mut machine = init_actor_machine(Some(99), Some(3));
        machine.track = -1;
        machine.correcting = true;
        machine.correction = 0.0;
        machine.correction_speed = 0.01;
        machine.correction_offset = [4.0, 0.0, 0.0];
        machine.track_pos = [1.0, 0.0, 0.0];
        // Also test ext_once triggering DelExtendedAnim(4.0).
        set_extended_anim(&mut machine, Some(300), 1.0, 2.0, true);
        assert_eq!(machine.ext_end, 50);

        // 50 ms: correction = 0.5 -> corrected = 10 + 2 = 12; ext_blend = 0.1; ext_end = 0 -> DelExtendedAnim(4.0).
        animation_tick(&mut machine, 50, &[], &mut probe).unwrap();
        assert!(machine.correcting);
        assert_eq!(probe.pos, [12.0, 0.0, 0.0]);
        assert_eq!(machine.ext_speed, -4.0);
        assert_eq!(machine.ext_target, 0.0);
        assert!(!machine.ext_once && machine.ext_fading && machine.ext_on);

        // Next 50 ms: correction hits 1.0 -> track_pos += [4,0,0], correcting = false;
        // ext_blend = 0.1 - 0.2 = -0.1 <= 0.0 -> stop slot 2 + repair weapon on actor 99!
        probe.events.clear();
        animation_tick(&mut machine, 50, &[], &mut probe).unwrap();
        assert!(!machine.correcting);
        assert_eq!(machine.track_pos, [5.0, 0.0, 0.0]);
        assert_eq!(probe.pos, [16.0, 0.0, 0.0]);
        assert!(!machine.ext_on && !machine.ext_fading);
        assert!(probe.events.contains(&"stop(2)".to_string()));
        assert!(probe.events.contains(&"repair_weapon(99)".to_string()));
    }

    #[test]
    fn rva_010060_set_extended_anim_fades_and_arms_end() {
        // RVA 0x010060.
        let mut machine = init_model_machine(Some(1));
        assert!(set_extended_anim(&mut machine, Some(1000), 0.7, 2.0, true));
        assert!(machine.ext_on && machine.ext_fading && machine.ext_once);
        assert_eq!((machine.ext_blend, machine.ext_target), (0.0, 0.7));
        assert_eq!(machine.ext_end, 750);
        assert!(!set_extended_anim(&mut machine, None, 1.0, 1.0, false));
        machine.disabled = true;
        assert!(!set_extended_anim(&mut machine, Some(100), 1.0, 1.0, false));
    }

    #[test]
    fn rva_010150_del_extended_anim_fades_or_stops() {
        // RVA 0x010150.
        let mut machine = init_model_machine(Some(1));
        assert!(!del_extended_anim(&mut machine, 1.0));
        set_extended_anim(&mut machine, Some(500), 1.0, 0.0, false);
        assert!(del_extended_anim(&mut machine, 4.0));
        assert_eq!(machine.ext_speed, -4.0);
        assert!(del_extended_anim(&mut machine, 0.0));
        assert!(!machine.ext_on && !machine.ext_fading);
    }

    #[test]
    fn rva_0101d0_get_placement_from_tck_reports_displacement() {
        // RVA 0x0101d0.
        let tracks = sample_tracks();
        let (pos, dir) = get_placement_from_tck(&tracks, "WALK.TCK").unwrap();
        assert_eq!(pos, [-9.0, 0.0, 0.0]);
        assert_eq!(dir, [0.0, 0.0, 1.0]);
        assert!(get_placement_from_tck(&tracks, "missing.tck").is_none());
    }

    #[test]
    fn rva_010310_get_end_point_of_tck_returns_last_key() {
        // RVA 0x010310.
        let tracks = sample_tracks();
        assert_eq!(
            get_end_point_of_tck(&tracks, "run.tck"),
            Some([9.0, 0.0, 0.0])
        );
        assert_eq!(get_end_point_of_tck(&tracks, "missing.tck"), None);
    }

    #[test]
    fn rva_010350_get_mixing_point_of_tck_steps_back_250ms() {
        // RVA 0x010350.
        let tracks = sample_tracks();
        // run: 10 keys, key_time 50 -> index 10 - 5 = 5.
        assert_eq!(
            get_mixing_point_of_tck(&tracks, "run.tck"),
            Some([5.0, 0.0, 0.0])
        );
        let mut short = sample_tracks();
        short[1].length = 200;
        assert_eq!(get_mixing_point_of_tck(&short, "run.tck"), None);
    }

    #[test]
    fn rva_0103d0_stage_blending_tick_clamps_and_ticks() {
        // RVA 0x0103d0.
        struct Log {
            blends: Vec<(u32, f32)>,
            stops: Vec<u32>,
            ticks: Vec<u32>,
        }
        impl StageBlendBackend for Log {
            fn stop_animation(&mut self, slot: u32) {
                self.stops.push(slot);
            }
            fn set_anim_blend(&mut self, slot: u32, blend: f32) {
                self.blends.push((slot, blend));
            }
            fn tick_model(&mut self, delta: u32) {
                self.ticks.push(delta);
            }
        }
        let mut machine = init_model_machine(Some(1));
        machine.stage_blending = true;
        machine.blend = 0.05;
        machine.blend_speed = 100.0;
        machine.anim1_on = true;
        let mut log = Log {
            blends: vec![],
            stops: vec![],
            ticks: vec![],
        };
        assert!(stage_blending_tick(&mut machine, 100, &mut log));
        assert_eq!(machine.blend, 1.0);
        assert!(!machine.stage_blending && !machine.anim1_on);
        assert_eq!(log.ticks, vec![0]);
        assert_eq!(log.blends.len(), 2);
        let mut idle = init_model_machine(Some(1));
        let mut log2 = Log {
            blends: vec![],
            stops: vec![],
            ticks: vec![],
        };
        assert!(!stage_blending_tick(&mut idle, 16, &mut log2));
    }
}
