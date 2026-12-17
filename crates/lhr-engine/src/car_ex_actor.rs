//! `C_car_ex` extended storage and lifecycle ports for the original PC actor
//! (kind 36).
//!
//! Game.exe SHA-256 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27;
//! constructor VA 0x42e240, vtable VA 0x6237d8 (`C_actor`), 0x227c bytes
//! (PS2's 0x24f0): a `C_car` (0x221c bytes) plus the 0x60-byte truck tail.
//! Reference: mafia-re c894500 `game/vehicles/C_car_ex.h` and
//! `game/vehicles/C_car_ex.cpp`:
//! - `C_car_ex::Init` (GAME RVA 0x2e3a0 / VA 0x42e3a0, `C_car_ex.cpp:26-29`)
//! - `C_car_ex::GameInit` (GAME RVA 0x2e3c0 / VA 0x42e3c0, `C_car_ex.cpp:35-46`,
//!   with `cbEnumProp` at `C_car_ex.cpp:52-189`)
//! - `C_car_ex::GameDone` (GAME RVA 0x2ee30 / VA 0x42ee30, `C_car_ex.cpp:192-223`)
//! - `C_car_ex::Update` (GAME RVA 0x2f390 / VA 0x42f390, `C_car_ex.cpp:276-397`)
//! - `C_car_ex::CanUseTruck` (GAME RVA 0x7b6d0 / VA 0x47b6d0, `C_car_ex.h:65-68`)

#![forbid(unsafe_code)]

use crate::car_actor::CarSeed;
use crate::native_transform::{SMatrix, SQuat};
use crate::script_scheduler::{ActorReferenceId, FrameReferenceId};

/// `C_car_ex::Init` entry, GAME RVA 0x2e3a0 (VA 0x42e3a0).
pub const CAR_EX_INIT_ENTRY: u32 = 0x42e3a0;
/// `C_car_ex::GameInit` entry, GAME RVA 0x2e3c0 (VA 0x42e3c0).
pub const CAR_EX_GAME_INIT_ENTRY: u32 = 0x42e3c0;
/// `C_car_ex::GameDone` entry, GAME RVA 0x2ee30 (VA 0x42ee30).
pub const CAR_EX_GAME_DONE_ENTRY: u32 = 0x42ee30;
/// `C_car_ex::Update` entry, GAME RVA 0x2f390 (VA 0x42f390).
pub const CAR_EX_UPDATE_ENTRY: u32 = 0x42f390;

/// Native `6.283185f` phase wrap constant (`C_car_ex.cpp:64, 116, 356, 386`),
/// stored by exact IEEE-754 bits (`0x40c9_0fda`).
const TWO_PI_APPROX: f32 = f32::from_bits(0x40c9_0fda);
const HALF_PI: f32 = std::f32::consts::FRAC_PI_2;
/// Tilt angle threshold (radians) above which truck passengers are thrown off
/// (`C_car_ex.cpp:308`).
pub const CAR_EX_TILT_THROW_RAD: f32 = 0.785;
/// Burned passenger model passed to `_intern_ChangeModel` before truck
/// explosion ejection (`C_car_ex.cpp:290`).
pub const CAR_EX_BURNED_MODEL: &str = "ohorelec01.i3d";

/// Actual untouched allocation tail of one 0x227c-byte `car_ex` object: the
/// car prefix seed plus the 0x60 bytes past the 0x221c-byte `C_car`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CarExSeed {
    pub car: CarSeed,
    pub bytes_221c_227b: [u8; 0x60],
}

/// Flap entry (`S_clap`, `C_car_ex.h:9-20`) discovered by `cbEnumProp` on
/// frames whose property contains `"~C"`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarExClap {
    pub frame: FrameReferenceId,
    /// `true` for `"~CR*"` swing about `axis`, `false` for slide along `axis`.
    pub rotate: bool,
    pub axis: [f32; 3],
    pub phase: f32,
    pub amplitude: f32,
    pub pos: [f32; 3],
    pub rot: SQuat,
}

/// Hanging exhaust entry (`S_exh_top`, `C_car_ex.h:23-28`) discovered by
/// `cbEnumProp` on frames whose property contains `"~E"`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarExExhTop {
    pub frame: FrameReferenceId,
    pub phase: f32,
    pub rot: SQuat,
}

/// Dynamic collision entry (`S_dyn_coll`, `C_car_ex.h:31-37`) created by
/// `cbEnumProp` for dummy frames whose property contains `"~DCC"`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarExDynColl {
    pub coll_id: u32,
    pub frame: FrameReferenceId,
    pub bbox_min: [f32; 3],
    pub bbox_max: [f32; 3],
    pub bsphere_pos: [f32; 3],
    pub bsphere_radius: f32,
    pub matrix: SMatrix,
    pub inv_matrix: SMatrix,
}

/// Owned `car_ex` tail and extended truck runtime state (`C_car_ex.h:71-81`).
#[derive(Debug)]
pub struct CarExState {
    tail: [u8; 0x60],
    passengers: Vec<ActorReferenceId>,
    claps: Vec<CarExClap>,
    exh_tops: Vec<CarExExhTop>,
    dcs: Vec<CarExDynColl>,
}

impl CarExState {
    pub(crate) fn allocation(seed: CarExSeed) -> Self {
        Self {
            tail: seed.bytes_221c_227b,
            passengers: Vec::new(),
            claps: Vec::new(),
            exh_tops: Vec::new(),
            dcs: Vec::new(),
        }
    }

    pub fn tail_bytes(&self) -> &[u8; 0x60] {
        &self.tail
    }

    fn tail_word(&self, offset: usize) -> u32 {
        let relative = offset - 0x221c;
        u32::from_le_bytes(
            self.tail[relative..relative + 4]
                .try_into()
                .expect("car_ex word"),
        )
    }

    fn set_tail_word(&mut self, offset: usize, value: u32) {
        let relative = offset - 0x221c;
        self.tail[relative..relative + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn tail_floats(&self, offset: usize) -> [f32; 3] {
        [0, 4, 8].map(|delta| {
            f32::from_le_bytes(
                self.tail[offset - 0x221c + delta..offset - 0x221c + delta + 4]
                    .try_into()
                    .expect("car_ex vector"),
            )
        })
    }

    fn set_tail_floats(&mut self, offset: usize, v: [f32; 3]) {
        for (i, component) in v.iter().enumerate() {
            let relative = offset - 0x221c + i * 4;
            self.tail[relative..relative + 4].copy_from_slice(&component.to_bits().to_le_bytes());
        }
    }

    /// Truck-use flag at +0x223c (`C_car_ex.h:73`).
    pub fn truck_usable_flag(&self) -> bool {
        self.tail[0x223c - 0x221c] != 0
    }

    /// Sets `has_truck_pos` (+0x223c).
    pub fn set_truck_usable_flag(&mut self, value: bool) {
        self.tail[0x223c - 0x221c] = u8::from(value);
    }

    /// Opaque dynamic-collision vector word at +0x2258 (`C_car_ex.h:79`).
    pub fn dyn_colls_word(&self) -> u32 {
        self.tail_word(0x2258)
    }

    /// Original `C_car_ex::CanUseTruck` (`C_car_ex.h:65-68`, GAME 0x47b6d0):
    /// both `has_truck_pos` and `dyn_colls` are set.
    pub fn can_use_truck(&self) -> bool {
        self.truck_usable_flag() && self.dyn_colls_word() != 0
    }

    /// Truck bed position in the truck frame at +0x2240 (`C_car_ex.h:75`).
    pub fn truck_pos(&self) -> [f32; 3] {
        self.tail_floats(0x2240)
    }

    /// Sets `truck_pos` (+0x2240).
    pub fn set_truck_pos(&mut self, pos: [f32; 3]) {
        self.set_tail_floats(0x2240, pos);
    }

    /// Truck bed direction in the truck frame at +0x224c (`C_car_ex.h:76`).
    pub fn truck_dir(&self) -> [f32; 3] {
        self.tail_floats(0x224c)
    }

    /// Sets `truck_dir` (+0x224c).
    pub fn set_truck_dir(&mut self, dir: [f32; 3]) {
        self.set_tail_floats(0x224c, dir);
    }

    /// Live truck passenger owners (`persons` +0x226c).
    pub fn passengers(&self) -> &[ActorReferenceId] {
        &self.passengers
    }

    /// Live flap entries (`claps` +0x221c).
    pub fn claps(&self) -> &[CarExClap] {
        &self.claps
    }

    /// Live exhaust-top entries (`exh_tops` +0x222c).
    pub fn exh_tops(&self) -> &[CarExExhTop] {
        &self.exh_tops
    }

    /// Live dynamic-collision entries (`dcs` +0x225c).
    pub fn dyn_colls(&self) -> &[CarExDynColl] {
        &self.dcs
    }

    /// Retain one more passenger owner (`C_car_ex::DCAddPerson`, `C_car_ex.cpp:245-255`).
    /// Duplicate adds report `false` and keep a single owner.
    pub(crate) fn add_person(&mut self, human: ActorReferenceId) -> bool {
        if self.passengers.contains(&human) {
            return false;
        }
        self.passengers.push(human);
        true
    }

    /// Release a passenger owner (`C_car_ex::DCDelPerson`, `C_car_ex.cpp:258-269`).
    /// Absent owners report `false` and change nothing.
    pub(crate) fn remove_person(&mut self, human: ActorReferenceId) -> bool {
        if let Some(index) = self.passengers.iter().position(|owner| *owner == human) {
            self.passengers.remove(index);
            true
        } else {
            false
        }
    }
}

/// Base car `Init` delegation boundary for `C_car_ex::Init`.
pub trait CarExInitBackend {
    /// Native `C_car::Init(frm)`.
    fn base_car_init(&mut self, frame: Option<FrameReferenceId>) -> bool;
}

/// Snapshot of a frame visited by `cbEnumProp` during `C_car_ex::GameInit`.
#[derive(Clone, Debug, PartialEq)]
pub struct CarExFrameInfo {
    pub property: Option<String>,
    pub pos: [f32; 3],
    pub dir: [f32; 3],
    pub rot: SQuat,
    pub scale: [f32; 3],
    /// Present when `frm->GetType() == FRAME_DUMMY`: `(bbox_min, bbox_max)`.
    pub dummy_bbox: Option<([f32; 3], [f32; 3])>,
    pub children: Vec<FrameReferenceId>,
}

/// World/frame/collision boundary for `C_car_ex::GameInit` and `cbEnumProp`.
pub trait CarExGameInitBackend {
    /// Native `C_car::GameInit()`.
    fn base_car_game_init(&mut self);
    /// Inspect one frame in the model hierarchy.
    fn frame_info(&self, frame: FrameReferenceId) -> Option<CarExFrameInfo>;
    /// Native `rnd()` returning a sample in `[0.0, 1.0)`.
    fn next_rnd_unit(&mut self) -> f32;
    /// Allocate a `dyn_colls` group token (non-zero handle word for `+0x2258`).
    fn alloc_dyn_colls_group(&mut self) -> u32;
    /// Allocate and register one dynamic OBB collision via `gifCollision.DynGetIn`.
    fn dyn_get_in(&mut self, group_word: u32, coll: &CarExDynColl) -> u32;
}

/// World/frame/collision boundary for `C_car_ex::GameDone`.
pub trait CarExGameDoneBackend {
    /// Native `frm->SetPos(pos)`.
    fn frame_set_pos(&mut self, frame: FrameReferenceId, pos: [f32; 3]);
    /// Native `frm->SetRot(rot)`.
    fn frame_set_rot(&mut self, frame: FrameReferenceId, rot: SQuat);
    /// Native `frm->Update()`.
    fn frame_update(&mut self, frame: FrameReferenceId);
    /// Native `gifCollision.DynGetOut(coll, dyn_colls)`.
    fn dyn_get_out(&mut self, group_word: u32, coll_id: u32);
    /// Native `gifCollision.DynErase(coll); delete coll;`.
    fn dyn_erase_and_delete(&mut self, coll_id: u32);
    /// Native `delete dyn_colls`.
    fn free_dyn_colls_group(&mut self, group_word: u32);
    /// Native `C_car::GameDone()`.
    fn base_car_game_done(&mut self);
}

/// Snapshot of base `C_car` / `C_Vehicle` fields read by `C_car_ex::Update`
/// (`C_car_ex.cpp:276-397`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarExUpdateContext {
    pub dead: bool,
    pub explosion_pending: bool,
    pub record_playing: bool,
    pub temporary: bool,
    pub explosion_time: u32,
    pub explosion_delay: u32,
    pub world_dir: [f32; 3],
    pub dir: [f32; 3],
    pub seats_damage: f32,
    pub model_up: [f32; 3],
    pub speed: f32,
    pub velocity: [f32; 3],
    pub rendered: bool,
    pub game_effects_high: bool,
    pub engine_on: bool,
    pub rotations: f32,
    pub min_rotations: f32,
    pub max_rotations: f32,
}

impl Default for CarExUpdateContext {
    fn default() -> Self {
        Self {
            dead: false,
            explosion_pending: false,
            record_playing: false,
            temporary: false,
            explosion_time: 0,
            explosion_delay: 0,
            world_dir: [0.0, 0.0, 1.0],
            dir: [0.0, 0.0, 1.0],
            seats_damage: 0.0,
            model_up: [0.0, 1.0, 0.0],
            speed: 0.0,
            velocity: [0.0, 0.0, 0.0],
            rendered: false,
            game_effects_high: false,
            engine_on: false,
            rotations: 0.0,
            min_rotations: 0.0,
            max_rotations: 1.0,
        }
    }
}

/// World/passenger/frame boundary for `C_car_ex::Update`.
pub trait CarExUpdateBackend {
    /// Native `C_car::Update(time)`.
    fn base_car_update(&mut self, time_ms: u32);
    /// Native `rnd(2)` returning `0` or `1`.
    fn rnd_bit(&mut self) -> u32;
    /// Native `person->GetProperty(HUMAN_PROPERTY_ENERGY)`.
    fn person_energy(&self, person: ActorReferenceId) -> f32;
    /// Native `person->_intern_ChangeModel(model, reset)`.
    fn change_person_model(&mut self, person: ActorReferenceId, model: &str, reset: bool);
    /// Native `person->ThrowFromCarTruck(vel, damage)`.
    fn throw_from_car_truck(&mut self, person: ActorReferenceId, vel: [f32; 3], damage: f32);
    /// Native `person->Hit(HIT_SHOT, dir, person_pos, dir, damage, NULL, HIT_PART_BODY, NULL)`.
    fn hit_person(&mut self, person: ActorReferenceId, dir: [f32; 3], damage: f32);
    /// Native `frm->SetPos(pos)`.
    fn frame_set_pos(&mut self, frame: FrameReferenceId, pos: [f32; 3]);
    /// Native `frm->SetRot(rot)`.
    fn frame_set_rot(&mut self, frame: FrameReferenceId, rot: SQuat);
    /// Native `frm->Update()`.
    fn frame_update(&mut self, frame: FrameReferenceId);
}

/// Parse a leading C `atof`-style float prefix, stopping at the first
/// non-numeric byte (returning `0.0` if no number is present).
fn parse_c_atof(text: &str) -> f32 {
    let trimmed = text.trim_start();
    let bytes = trimmed.as_bytes();
    let mut i = 0;
    if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
        i += 1;
    }
    let mut has_digit = false;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        has_digit = true;
        i += 1;
    }
    if i < bytes.len() && bytes[i] == b'.' {
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            has_digit = true;
            i += 1;
        }
    }
    if !has_digit {
        return 0.0;
    }
    let end_mantissa = i;
    if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
        let mut j = i + 1;
        if j < bytes.len() && (bytes[j] == b'+' || bytes[j] == b'-') {
            j += 1;
        }
        let mut exp_digits = false;
        while j < bytes.len() && bytes[j].is_ascii_digit() {
            exp_digits = true;
            j += 1;
        }
        if exp_digits {
            i = j;
        } else {
            i = end_mantissa;
        }
    }
    trimmed[..i].parse::<f32>().unwrap_or(0.0)
}

/// Invert a rigid-body row-major 4x4 matrix (orthonormal 3x3 rotation in rows
/// 0..3, translation in row 3).
fn invert_rigid_matrix(m: &SMatrix) -> SMatrix {
    let e = &m.elements;
    let r00 = e[0];
    let r01 = e[1];
    let r02 = e[2];
    let r10 = e[4];
    let r11 = e[5];
    let r12 = e[6];
    let r20 = e[8];
    let r21 = e[9];
    let r22 = e[10];
    let tx = e[12];
    let ty = e[13];
    let tz = e[14];
    let itx = -(tx * r00 + ty * r01 + tz * r02);
    let ity = -(tx * r10 + ty * r11 + tz * r12);
    let itz = -(tx * r20 + ty * r21 + tz * r22);
    SMatrix {
        elements: [
            r00, r10, r20, 0.0, r01, r11, r21, 0.0, r02, r12, r22, 0.0, itx, ity, itz, 1.0,
        ],
    }
}

fn quat_from_axis_angle(axis: [f32; 3], angle: f32) -> SQuat {
    let len_sq = axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2];
    if len_sq <= 1e-12 {
        return SQuat {
            wxyz: [1.0, 0.0, 0.0, 0.0],
        };
    }
    let inv_len = 1.0 / len_sq.sqrt();
    let half = angle * 0.5;
    let s = half.sin() * inv_len;
    SQuat {
        wxyz: [half.cos(), axis[0] * s, axis[1] * s, axis[2] * s],
    }
}

fn angle_to(a: [f32; 3], b: [f32; 3]) -> f32 {
    let len_a = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    let len_b = (b[0] * b[0] + b[1] * b[1] + b[2] * b[2]).sqrt();
    let denom = len_a * len_b;
    if denom <= 1e-12 {
        return 0.0;
    }
    let dot = (a[0] * b[0] + a[1] * b[1] + a[2] * b[2]) / denom;
    dot.clamp(-1.0, 1.0).acos()
}

/// Recursive `cbEnumProp` helper (`C_car_ex.cpp:52-189`).
fn enum_prop_recursive(
    frame: FrameReferenceId,
    state: &mut CarExState,
    backend: &mut impl CarExGameInitBackend,
) {
    let info = match backend.frame_info(frame) {
        Some(info) => info,
        None => return,
    };
    if let Some(ref prop) = info.property {
        if !prop.is_empty() {
            if prop.contains("~E") {
                let phase = backend.next_rnd_unit() * TWO_PI_APPROX;
                state.exh_tops.push(CarExExhTop {
                    frame,
                    phase,
                    rot: info.rot,
                });
            }
            if let Some(pos_c) = prop.find("~C") {
                let rest = &prop[pos_c + 2..];
                let bytes = rest.as_bytes();
                let mut offset = 0usize;
                let (rotate, axis) = match bytes.first().copied() {
                    Some(b'X' | b'x') => (
                        false,
                        [
                            1.0,
                            backend.next_rnd_unit() * 0.4,
                            backend.next_rnd_unit() * 0.4,
                        ],
                    ),
                    Some(b'Y' | b'y') => (
                        false,
                        [
                            backend.next_rnd_unit() * 0.4,
                            1.0,
                            backend.next_rnd_unit() * 0.4,
                        ],
                    ),
                    Some(b'Z' | b'z') => (
                        false,
                        [
                            backend.next_rnd_unit() * 0.4,
                            backend.next_rnd_unit() * 0.4,
                            1.0,
                        ],
                    ),
                    Some(b'R' | b'r') => {
                        offset = 1;
                        let rot_axis = match bytes.get(1).copied() {
                            Some(b'X' | b'x') => [1.0, 0.0, 0.0],
                            Some(b'Y' | b'y') => [0.0, 1.0, 0.0],
                            Some(b'Z' | b'z') => [0.0, 0.0, 1.0],
                            _ => [0.0, 0.0, 0.0],
                        };
                        (true, rot_axis)
                    }
                    _ => (false, [1.0, 1.0, 1.0]),
                };
                let phase = backend.next_rnd_unit() * TWO_PI_APPROX;
                let num_start = (offset + 1).min(rest.len());
                let after_axis = &rest[num_start..];
                let num_slice = match after_axis.find('~') {
                    Some(end) => &after_axis[..end],
                    None => after_axis,
                };
                let raw_amp = parse_c_atof(num_slice);
                let amplitude = if rotate {
                    raw_amp * 0.01745
                } else {
                    raw_amp * 0.001
                };
                state.claps.push(CarExClap {
                    frame,
                    rotate,
                    axis,
                    phase,
                    amplitude,
                    pos: info.pos,
                    rot: info.rot,
                });
            }
            if prop.contains("~DCS") {
                state.set_truck_usable_flag(true);
                state.set_truck_pos(info.pos);
                state.set_truck_dir(info.dir);
            }
            if prop.contains("~DCC") {
                if let Some((bb_min, bb_max)) = info.dummy_bbox {
                    let group_word = if state.dyn_colls_word() == 0 {
                        let token = backend.alloc_dyn_colls_group();
                        state.set_tail_word(0x2258, token);
                        token
                    } else {
                        state.dyn_colls_word()
                    };
                    let scaled_min = [
                        bb_min[0] * info.scale[0],
                        bb_min[1] * info.scale[1],
                        bb_min[2] * info.scale[2],
                    ];
                    let scaled_max = [
                        bb_max[0] * info.scale[0],
                        bb_max[1] * info.scale[1],
                        bb_max[2] * info.scale[2],
                    ];
                    let sq_min = scaled_min[0] * scaled_min[0]
                        + scaled_min[1] * scaled_min[1]
                        + scaled_min[2] * scaled_min[2];
                    let sq_max = scaled_max[0] * scaled_max[0]
                        + scaled_max[1] * scaled_max[1]
                        + scaled_max[2] * scaled_max[2];
                    let radius = if sq_min > sq_max {
                        sq_min.sqrt()
                    } else {
                        sq_max.sqrt()
                    };
                    let mut matrix = info.rot.rotation_matrix();
                    matrix.elements[12] = info.pos[0];
                    matrix.elements[13] = info.pos[1];
                    matrix.elements[14] = info.pos[2];
                    let inv_matrix = invert_rigid_matrix(&matrix);
                    let mut dc = CarExDynColl {
                        coll_id: 0,
                        frame,
                        bbox_min: scaled_min,
                        bbox_max: scaled_max,
                        bsphere_pos: info.pos,
                        bsphere_radius: radius,
                        matrix,
                        inv_matrix,
                    };
                    dc.coll_id = backend.dyn_get_in(group_word, &dc);
                    state.dcs.push(dc);
                }
            }
        }
    }
    for &child in info.children.iter().rev() {
        enum_prop_recursive(child, state, backend);
    }
}

/// Original `C_car_ex::Init`, GAME RVA 0x2e3a0 (VA 0x42e3a0; mafia-re c894500
/// `game/vehicles/C_car_ex.cpp:26-29`): delegates to `C_car::Init(frm)` and
/// returns its boolean result.
pub fn car_ex_init(frame: Option<FrameReferenceId>, backend: &mut impl CarExInitBackend) -> bool {
    backend.base_car_init(frame)
}

/// Original `C_car_ex::GameInit`, GAME RVA 0x2e3c0 (VA 0x42e3c0; mafia-re
/// c894500 `game/vehicles/C_car_ex.cpp:35-46` and `cbEnumProp` `:52-189`):
/// runs `C_car::GameInit()`, resets `claps`, `exh_tops`, `has_truck_pos`,
/// `dyn_colls`, `dcs`, and `persons`, and when `root_frame` is present walks
/// the model hierarchy via `cbEnumProp` to populate `"~E"`, `"~C"`, `"~DCS"`,
/// and `"~DCC"` parts.
pub fn car_ex_game_init(
    state: &mut CarExState,
    root_frame: Option<FrameReferenceId>,
    backend: &mut impl CarExGameInitBackend,
) {
    backend.base_car_game_init();
    state.claps.clear();
    state.exh_tops.clear();
    state.set_truck_usable_flag(false);
    state.set_tail_word(0x2258, 0);
    state.dcs.clear();
    state.passengers.clear();
    if let Some(frame) = root_frame {
        enum_prop_recursive(frame, state, backend);
    }
}

/// Original `C_car_ex::GameDone`, GAME RVA 0x2ee30 (VA 0x42ee30; mafia-re
/// c894500 `game/vehicles/C_car_ex.cpp:192-223`):
/// restores all `claps` (`SetPos`, `SetRot`, `Update`) and `exh_tops` (`SetRot`,
/// `Update`) in reverse order, removes and deletes all dynamic collisions in
/// reverse order when `dyn_colls` is live, zeroes `dyn_colls`, and finishes
/// with `C_car::GameDone()`.
pub fn car_ex_game_done(state: &mut CarExState, backend: &mut impl CarExGameDoneBackend) {
    for clap in state.claps.iter().rev() {
        backend.frame_set_pos(clap.frame, clap.pos);
        backend.frame_set_rot(clap.frame, clap.rot);
        backend.frame_update(clap.frame);
    }
    state.claps.clear();

    for exh in state.exh_tops.iter().rev() {
        backend.frame_set_rot(exh.frame, exh.rot);
        backend.frame_update(exh.frame);
    }
    state.exh_tops.clear();

    let group_word = state.dyn_colls_word();
    if group_word != 0 {
        for dc in state.dcs.iter().rev() {
            backend.dyn_get_out(group_word, dc.coll_id);
            backend.dyn_erase_and_delete(dc.coll_id);
        }
        state.dcs.clear();
        backend.free_dyn_colls_group(group_word);
        state.set_tail_word(0x2258, 0);
    }

    backend.base_car_game_done();
}

/// Original `C_car_ex::Update`, GAME RVA 0x2f390 (VA 0x42f390; mafia-re c894500
/// `game/vehicles/C_car_ex.cpp:276-397`):
///
/// 1. When an active truck is about to explode (`explosion_time + time > explosion_delay`),
///    switches each passenger on the bed to `"ohorelec01.i3d"` and throws them off
///    sideways with lethal energy damage.
/// 2. Delegates to `C_car::Update(time)`.
/// 3. Propagates `seats_damage > 0.1` to every passenger in reverse order.
/// 4. When `dyn_colls` is active and the truck tilts more than `0.785` rad off
///    world up, throws every passenger off sideways with speed-scaled damage
///    (`(speed - 3.0) * 3.6` when `speed > 3.0`, else `0.0`).
/// 5. When rendered with high game effects, either tilts exhaust tops flat
///    (`-PI/2` about Z) while the engine is off or animates flaps and exhaust
///    tops according to engine RPM ratio.
pub fn car_ex_update(
    state: &mut CarExState,
    time_ms: u32,
    ctx: &CarExUpdateContext,
    backend: &mut impl CarExUpdateBackend,
) {
    if !state.passengers.is_empty()
        && !ctx.dead
        && ctx.explosion_pending
        && !ctx.record_playing
        && !ctx.temporary
        && ctx.explosion_time.wrapping_add(time_ms) > ctx.explosion_delay
    {
        while !state.passengers.is_empty() {
            let person = state.passengers.remove(0);
            let mut v = [ctx.world_dir[2], ctx.world_dir[1], -ctx.world_dir[0]];
            if backend.rnd_bit() == 0 {
                v = [-v[0], -v[1], -v[2]];
            }
            let energy = backend.person_energy(person);
            backend.change_person_model(person, CAR_EX_BURNED_MODEL, false);
            backend.throw_from_car_truck(person, v, energy);
        }
    }

    backend.base_car_update(time_ms);

    if ctx.seats_damage > 0.1 {
        for &person in state.passengers.iter().rev() {
            backend.hit_person(person, ctx.dir, ctx.seats_damage);
        }
    }

    if state.dyn_colls_word() != 0
        && angle_to(ctx.model_up, [0.0, 1.0, 0.0]) > CAR_EX_TILT_THROW_RAD
    {
        while !state.passengers.is_empty() {
            let person = state.passengers.remove(0);
            let spd = ctx.speed;
            let base_v = if spd < 0.1 {
                ctx.world_dir
            } else {
                ctx.velocity
            };
            let mut v = [base_v[2], base_v[1], -base_v[0]];
            if backend.rnd_bit() == 0 {
                v = [-v[0], -v[1], -v[2]];
            }
            let damage = if spd > 3.0 { (spd - 3.0) * 3.6 } else { 0.0 };
            backend.throw_from_car_truck(person, v, damage);
        }
    }

    if ctx.rendered && ctx.game_effects_high {
        if !ctx.engine_on {
            let tilt = quat_from_axis_angle([0.0, 0.0, 1.0], -HALF_PI);
            for exh in state.exh_tops.iter().rev() {
                let r = exh.rot.compose(tilt);
                backend.frame_set_rot(exh.frame, r);
                backend.frame_update(exh.frame);
            }
        } else {
            let max_rev = ctx.max_rotations - ctx.min_rotations;
            let mut rev = ctx.rotations - ctx.min_rotations;
            if rev < 0.0 {
                rev = 0.0;
            }
            if rev > max_rev {
                rev = max_rev;
            }
            let ratio = if max_rev > 0.0 { rev / max_rev } else { 0.0 };
            let dt = time_ms as f32;
            let clap_step = (ratio * 0.02 + 0.04) * dt;
            for clap in state.claps.iter_mut().rev() {
                clap.phase += clap_step;
                if clap.phase > TWO_PI_APPROX {
                    clap.phase -= TWO_PI_APPROX;
                }
                let s = (clap.phase.sin() * clap.amplitude) * (1.0 - ratio * 0.5);
                if !clap.rotate {
                    let p = [
                        clap.pos[0] + clap.axis[0] * s,
                        clap.pos[1] + clap.axis[1] * s,
                        clap.pos[2] + clap.axis[2] * s,
                    ];
                    backend.frame_set_pos(clap.frame, p);
                    backend.frame_update(clap.frame);
                } else {
                    let t = quat_from_axis_angle(clap.axis, s);
                    let r = clap.rot.compose(t);
                    backend.frame_set_rot(clap.frame, r);
                    backend.frame_update(clap.frame);
                }
            }
            let exh_step = dt * 0.006;
            for exh in state.exh_tops.iter_mut().rev() {
                exh.phase += exh_step;
                if exh.phase > TWO_PI_APPROX {
                    exh.phase -= TWO_PI_APPROX;
                }
                let angle = -((1.0 - ratio) * HALF_PI - exh.phase.sin().abs() * (1.0 - ratio));
                let t = quat_from_axis_angle([0.0, 0.0, 1.0], angle);
                let r = exh.rot.compose(t);
                backend.frame_set_rot(exh.frame, r);
                backend.frame_update(exh.frame);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn human(identity: u32) -> ActorReferenceId {
        ActorReferenceId::from_existing(identity)
    }

    fn frame(identity: u32) -> FrameReferenceId {
        FrameReferenceId::from_existing(identity)
    }

    fn seed_with(tail: [u8; 0x60]) -> CarExSeed {
        CarExSeed {
            car: CarSeed {
                allocator_fill: 0xa5,
                constructor_allocator_tag: 0x79,
                vehicle_allocator_tag: 0xb3,
            },
            bytes_221c_227b: tail,
        }
    }

    struct MockInitBackend {
        result: bool,
        received: Option<Option<FrameReferenceId>>,
    }

    impl CarExInitBackend for MockInitBackend {
        fn base_car_init(&mut self, frm: Option<FrameReferenceId>) -> bool {
            self.received = Some(frm);
            self.result
        }
    }

    struct MockGameInitBackend {
        base_called: bool,
        frames: HashMap<FrameReferenceId, CarExFrameInfo>,
        rnd_seq: Vec<f32>,
        rnd_idx: usize,
        next_coll_id: u32,
        dyn_in_log: Vec<(u32, u32)>,
    }

    impl MockGameInitBackend {
        fn new() -> Self {
            Self {
                base_called: false,
                frames: HashMap::new(),
                rnd_seq: vec![0.5, 0.25, 0.75, 0.125],
                rnd_idx: 0,
                next_coll_id: 10,
                dyn_in_log: Vec::new(),
            }
        }
    }

    impl CarExGameInitBackend for MockGameInitBackend {
        fn base_car_game_init(&mut self) {
            self.base_called = true;
        }

        fn frame_info(&self, frm: FrameReferenceId) -> Option<CarExFrameInfo> {
            self.frames.get(&frm).cloned()
        }

        fn next_rnd_unit(&mut self) -> f32 {
            let v = self.rnd_seq[self.rnd_idx % self.rnd_seq.len()];
            self.rnd_idx += 1;
            v
        }

        fn alloc_dyn_colls_group(&mut self) -> u32 {
            0xfeed_0001
        }

        fn dyn_get_in(&mut self, group_word: u32, _coll: &CarExDynColl) -> u32 {
            let id = self.next_coll_id;
            self.next_coll_id += 1;
            self.dyn_in_log.push((group_word, id));
            id
        }
    }

    #[derive(Default)]
    struct MockGameDoneBackend {
        events: Vec<String>,
    }

    impl CarExGameDoneBackend for MockGameDoneBackend {
        fn frame_set_pos(&mut self, frm: FrameReferenceId, _pos: [f32; 3]) {
            self.events.push(format!("set_pos:{}", frm.identity()));
        }

        fn frame_set_rot(&mut self, frm: FrameReferenceId, _rot: SQuat) {
            self.events.push(format!("set_rot:{}", frm.identity()));
        }

        fn frame_update(&mut self, frm: FrameReferenceId) {
            self.events.push(format!("update:{}", frm.identity()));
        }

        fn dyn_get_out(&mut self, group_word: u32, coll_id: u32) {
            self.events
                .push(format!("dyn_out:{group_word:#x}:{coll_id}"));
        }

        fn dyn_erase_and_delete(&mut self, coll_id: u32) {
            self.events.push(format!("dyn_erase:{coll_id}"));
        }

        fn free_dyn_colls_group(&mut self, group_word: u32) {
            self.events.push(format!("free_group:{group_word:#x}"));
        }

        fn base_car_game_done(&mut self) {
            self.events.push("base_game_done".to_string());
        }
    }

    #[derive(Default)]
    struct MockUpdateBackend {
        events: Vec<String>,
        rnd_bits: Vec<u32>,
        rnd_idx: usize,
        pos_updates: Vec<(FrameReferenceId, [f32; 3])>,
        rot_updates: Vec<(FrameReferenceId, SQuat)>,
    }

    impl CarExUpdateBackend for MockUpdateBackend {
        fn base_car_update(&mut self, time_ms: u32) {
            self.events.push(format!("base_update:{time_ms}"));
        }

        fn rnd_bit(&mut self) -> u32 {
            if self.rnd_bits.is_empty() {
                return 1;
            }
            let b = self.rnd_bits[self.rnd_idx % self.rnd_bits.len()];
            self.rnd_idx += 1;
            b
        }

        fn person_energy(&self, _person: ActorReferenceId) -> f32 {
            100.0
        }

        fn change_person_model(&mut self, person: ActorReferenceId, model: &str, reset: bool) {
            self.events
                .push(format!("model:{}:{model}:{reset}", person.identity()));
        }

        fn throw_from_car_truck(&mut self, person: ActorReferenceId, vel: [f32; 3], damage: f32) {
            self.events.push(format!(
                "throw:{}:{:.2},{:.2},{:.2}:{:.2}",
                person.identity(),
                vel[0],
                vel[1],
                vel[2],
                damage
            ));
        }

        fn hit_person(&mut self, person: ActorReferenceId, _dir: [f32; 3], damage: f32) {
            self.events
                .push(format!("hit:{}:{:.2}", person.identity(), damage));
        }

        fn frame_set_pos(&mut self, frm: FrameReferenceId, pos: [f32; 3]) {
            self.pos_updates.push((frm, pos));
            self.events.push(format!("set_pos:{}", frm.identity()));
        }

        fn frame_set_rot(&mut self, frm: FrameReferenceId, rot: SQuat) {
            self.rot_updates.push((frm, rot));
            self.events.push(format!("set_rot:{}", frm.identity()));
        }

        fn frame_update(&mut self, frm: FrameReferenceId) {
            self.events.push(format!("update:{}", frm.identity()));
        }
    }

    #[test]
    fn constructor_retains_tail_and_starts_empty() {
        let state = CarExState::allocation(seed_with([0x3c; 0x60]));
        assert_eq!(state.tail_bytes(), &[0x3c; 0x60]);
        assert!(state.passengers().is_empty());
        assert!(state.truck_usable_flag());
        assert_eq!(state.dyn_colls_word(), 0x3c3c3c3c);
        assert!(state.can_use_truck());
    }

    #[test]
    fn can_use_truck_needs_flag_and_collisions() {
        for (flag, collisions, expected) in [
            (0u8, 0u32, false),
            (1u8, 0u32, false),
            (0u8, 1u32, false),
            (1u8, 1u32, true),
        ] {
            let mut tail = [0u8; 0x60];
            tail[0x223c - 0x221c] = flag;
            tail[0x2258 - 0x221c..0x225c - 0x221c].copy_from_slice(&collisions.to_le_bytes());
            let state = CarExState::allocation(seed_with(tail));
            assert_eq!(state.truck_usable_flag(), flag != 0);
            assert_eq!(state.dyn_colls_word(), collisions);
            assert_eq!(state.can_use_truck(), expected);
        }
    }

    #[test]
    fn truck_vectors_decode_absolute_tail_offsets() {
        let mut tail = [0u8; 0x60];
        for (offset, value) in [
            (0x2240usize, 1.0f32),
            (0x2244, 2.0),
            (0x2248, 3.0),
            (0x224c, 4.0),
            (0x2250, 5.0),
            (0x2254, 6.0),
        ] {
            tail[offset - 0x221c..offset - 0x221c + 4].copy_from_slice(&value.to_le_bytes());
        }
        let state = CarExState::allocation(seed_with(tail));
        assert_eq!(state.truck_pos(), [1.0, 2.0, 3.0]);
        assert_eq!(state.truck_dir(), [4.0, 5.0, 6.0]);
    }

    #[test]
    fn passenger_owners_add_once_and_remove() {
        let mut state = CarExState::allocation(seed_with([0; 0x60]));
        assert!(state.add_person(human(7)));
        assert!(!state.add_person(human(7)));
        assert!(state.add_person(human(9)));
        assert_eq!(state.passengers(), &[human(7), human(9)]);
        assert!(!state.remove_person(human(11)));
        assert!(state.remove_person(human(7)));
        assert_eq!(state.passengers(), &[human(9)]);
        assert!(!state.remove_person(human(7)));
    }

    #[test]
    fn rva_2e3a0_car_ex_init_delegates_to_base_car_init() {
        // C_car_ex::Init GAME RVA 0x2e3a0 (VA 0x42e3a0), mafia-re c894500
        // game/vehicles/C_car_ex.cpp:26-29.
        assert_eq!(CAR_EX_INIT_ENTRY, 0x42e3a0);
        let mut ok_backend = MockInitBackend {
            result: true,
            received: None,
        };
        assert!(car_ex_init(Some(frame(42)), &mut ok_backend));
        assert_eq!(ok_backend.received, Some(Some(frame(42))));

        let mut fail_backend = MockInitBackend {
            result: false,
            received: None,
        };
        assert!(!car_ex_init(None, &mut fail_backend));
        assert_eq!(fail_backend.received, Some(None));
    }

    #[test]
    fn rva_2e3c0_car_ex_game_init_enumerates_flaps_exhaust_dcs_and_dcc() {
        // C_car_ex::GameInit GAME RVA 0x2e3c0 (VA 0x42e3c0), mafia-re c894500
        // game/vehicles/C_car_ex.cpp:35-46 + cbEnumProp :52-189.
        assert_eq!(CAR_EX_GAME_INIT_ENTRY, 0x42e3c0);
        let mut state = CarExState::allocation(seed_with([0xff; 0x60]));
        state.add_person(human(1));

        let id_quat = SQuat {
            wxyz: [1.0, 0.0, 0.0, 0.0],
        };
        let mut backend = MockGameInitBackend::new();
        backend.frames.insert(
            frame(1),
            CarExFrameInfo {
                property: None,
                pos: [0.0, 0.0, 0.0],
                dir: [0.0, 0.0, 1.0],
                rot: id_quat,
                scale: [1.0, 1.0, 1.0],
                dummy_bbox: None,
                children: vec![frame(2), frame(3), frame(4), frame(5)],
            },
        );
        backend.frames.insert(
            frame(2),
            CarExFrameInfo {
                property: Some("~E".to_string()),
                pos: [0.0, 0.0, 0.0],
                dir: [0.0, 0.0, 1.0],
                rot: id_quat,
                scale: [1.0, 1.0, 1.0],
                dummy_bbox: None,
                children: vec![],
            },
        );
        backend.frames.insert(
            frame(3),
            CarExFrameInfo {
                property: Some("~CRY20~".to_string()),
                pos: [1.0, 2.0, 3.0],
                dir: [0.0, 0.0, 1.0],
                rot: id_quat,
                scale: [1.0, 1.0, 1.0],
                dummy_bbox: None,
                children: vec![],
            },
        );
        backend.frames.insert(
            frame(4),
            CarExFrameInfo {
                property: Some("~DCS".to_string()),
                pos: [0.0, 1.2, -2.5],
                dir: [0.0, 0.0, -1.0],
                rot: id_quat,
                scale: [1.0, 1.0, 1.0],
                dummy_bbox: None,
                children: vec![],
            },
        );
        backend.frames.insert(
            frame(5),
            CarExFrameInfo {
                property: Some("~DCC".to_string()),
                pos: [0.0, 1.0, -2.0],
                dir: [0.0, 0.0, 1.0],
                rot: id_quat,
                scale: [2.0, 1.0, 1.0],
                dummy_bbox: Some(([-1.0, 0.0, -1.0], [1.0, 2.0, 1.0])),
                children: vec![],
            },
        );

        car_ex_game_init(&mut state, Some(frame(1)), &mut backend);
        assert!(backend.base_called);
        assert!(state.passengers().is_empty());
        assert!(state.can_use_truck());
        assert_eq!(state.truck_pos(), [0.0, 1.2, -2.5]);
        assert_eq!(state.truck_dir(), [0.0, 0.0, -1.0]);
        assert_eq!(state.exh_tops().len(), 1);
        assert_eq!(state.exh_tops()[0].frame, frame(2));
        assert_eq!(state.claps().len(), 1);
        assert_eq!(state.claps()[0].frame, frame(3));
        assert!(state.claps()[0].rotate);
        assert_eq!(state.claps()[0].axis, [0.0, 1.0, 0.0]);
        assert!((state.claps()[0].amplitude - 20.0 * 0.01745).abs() < 1e-6);
        assert_eq!(state.dyn_colls().len(), 1);
        assert_eq!(state.dyn_colls()[0].coll_id, 10);
        assert_eq!(state.dyn_colls()[0].bbox_min, [-2.0, 0.0, -1.0]);
        assert_eq!(state.dyn_colls()[0].bbox_max, [2.0, 2.0, 1.0]);
        // Matrix * inv_matrix == identity translation cancellation
        let prod = state.dyn_colls()[0]
            .matrix
            .mul_affine(&state.dyn_colls()[0].inv_matrix);
        assert!((prod.elements[12]).abs() < 1e-6);
        assert!((prod.elements[13]).abs() < 1e-6);
        assert!((prod.elements[14]).abs() < 1e-6);
        assert_eq!(backend.dyn_in_log, vec![(0xfeed_0001, 10)]);
    }

    #[test]
    fn rva_2ee30_car_ex_game_done_restores_transforms_and_releases_colls() {
        // C_car_ex::GameDone GAME RVA 0x2ee30 (VA 0x42ee30), mafia-re c894500
        // game/vehicles/C_car_ex.cpp:192-223.
        assert_eq!(CAR_EX_GAME_DONE_ENTRY, 0x42ee30);
        let mut state = CarExState::allocation(seed_with([0; 0x60]));
        let id_quat = SQuat {
            wxyz: [1.0, 0.0, 0.0, 0.0],
        };
        state.claps.push(CarExClap {
            frame: frame(10),
            rotate: false,
            axis: [1.0, 0.0, 0.0],
            phase: 0.0,
            amplitude: 0.01,
            pos: [1.0, 0.0, 0.0],
            rot: id_quat,
        });
        state.exh_tops.push(CarExExhTop {
            frame: frame(20),
            phase: 0.0,
            rot: id_quat,
        });
        state.set_tail_word(0x2258, 0xabcd);
        state.dcs.push(CarExDynColl {
            coll_id: 77,
            frame: frame(30),
            bbox_min: [0.0; 3],
            bbox_max: [1.0; 3],
            bsphere_pos: [0.0; 3],
            bsphere_radius: 1.0,
            matrix: SMatrix::identity(),
            inv_matrix: SMatrix::identity(),
        });

        let mut backend = MockGameDoneBackend::default();
        car_ex_game_done(&mut state, &mut backend);
        assert!(state.claps().is_empty());
        assert!(state.exh_tops().is_empty());
        assert!(state.dyn_colls().is_empty());
        assert_eq!(state.dyn_colls_word(), 0);
        assert_eq!(
            backend.events,
            vec![
                "set_pos:10",
                "set_rot:10",
                "update:10",
                "set_rot:20",
                "update:20",
                "dyn_out:0xabcd:77",
                "dyn_erase:77",
                "free_group:0xabcd",
                "base_game_done",
            ]
        );
    }

    #[test]
    fn rva_2f390_car_ex_update_handles_explosion_damage_tilt_and_effects() {
        // C_car_ex::Update GAME RVA 0x2f390 (VA 0x42f390), mafia-re c894500
        // game/vehicles/C_car_ex.cpp:276-397.
        assert_eq!(CAR_EX_UPDATE_ENTRY, 0x42f390);
        let id_quat = SQuat {
            wxyz: [1.0, 0.0, 0.0, 0.0],
        };

        // 1. Pre-explosion ejection + engine-off exhaust tilt.
        let mut state = CarExState::allocation(seed_with([0; 0x60]));
        state.add_person(human(5));
        state.exh_tops.push(CarExExhTop {
            frame: frame(2),
            phase: 0.0,
            rot: id_quat,
        });
        let mut backend = MockUpdateBackend {
            rnd_bits: vec![0],
            ..Default::default()
        };
        let ctx = CarExUpdateContext {
            explosion_pending: true,
            explosion_time: 990,
            explosion_delay: 1000,
            world_dir: [0.0, 0.0, 1.0],
            rendered: true,
            game_effects_high: true,
            engine_on: false,
            ..Default::default()
        };
        car_ex_update(&mut state, 16, &ctx, &mut backend);
        assert!(state.passengers().is_empty());
        assert_eq!(
            backend.events,
            vec![
                "model:5:ohorelec01.i3d:false",
                "throw:5:-1.00,-0.00,0.00:100.00",
                "base_update:16",
                "set_rot:2",
                "update:2",
            ]
        );

        // 2. Seats damage + tilt throw + engine-on flap/exhaust shake.
        let mut state2 = CarExState::allocation(seed_with([0; 0x60]));
        state2.set_tail_word(0x2258, 1);
        state2.add_person(human(8));
        state2.claps.push(CarExClap {
            frame: frame(3),
            rotate: false,
            axis: [0.0, 1.0, 0.0],
            phase: 0.0,
            amplitude: 0.05,
            pos: [0.0, 0.0, 0.0],
            rot: id_quat,
        });
        state2.exh_tops.push(CarExExhTop {
            frame: frame(4),
            phase: 0.0,
            rot: id_quat,
        });
        let mut backend2 = MockUpdateBackend {
            rnd_bits: vec![1],
            ..Default::default()
        };
        let ctx2 = CarExUpdateContext {
            seats_damage: 12.5,
            model_up: [1.0, 0.0, 0.0], // 90 deg tilt > 0.785 rad
            speed: 8.0,
            velocity: [0.0, 0.0, 8.0],
            rendered: true,
            game_effects_high: true,
            engine_on: true,
            rotations: 1500.0,
            min_rotations: 500.0,
            max_rotations: 2500.0,
            ..Default::default()
        };
        car_ex_update(&mut state2, 16, &ctx2, &mut backend2);
        assert!(state2.passengers().is_empty());
        assert_eq!(
            backend2.events,
            vec![
                "base_update:16",
                "hit:8:12.50",
                "throw:8:8.00,0.00,-0.00:18.00",
                "set_pos:3",
                "update:3",
                "set_rot:4",
                "update:4",
            ]
        );
        assert!((state2.claps[0].phase - (0.5 * 0.02 + 0.04) * 16.0).abs() < 1e-6);
        assert!((state2.exh_tops[0].phase - 16.0 * 0.006).abs() < 1e-6);
    }
}
