//! Particle emitor tail + part_element/part_base CPU projections (PC LS3DF.dll
//! e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6,
//! GROUP Y2: 6 differential + 7 contract).
//!
//! Differential: LoadImage tail 0x3f9f0 (35 B/3 BB/18 insn), element ctor
//! 0x3fa20 (436 B/1 BB/90 insn), dtor remove-prefix 0x3fc00 (149 B/13 BB/54
//! insn), element Duplicate fields 0x3fca0 (409 B/6 BB/95 insn), base ctor
//! 0x406c0 (120 B/1 BB/23 insn), base Duplicate fields 0x40770 (173 B/7 BB/41
//! insn). Contract (no Ghidra body; entry/mid/RET probes only): emitor
//! Duplicate 0x3f6b0, KillElements 0x3f910, TickElements 0x3f960,
//! SetElementsOn 0x3f9b0, element Tick 0x3fe40, base m_AddFGroups 0x40820
//! (device boundary dominates despite the formed body), base m_RenderFGroup
//! 0x41320. Upstream names (mafia-re I3d_particle.cpp), never original symbols.
//! State reuses the Y1 emitor views (`crate::frame_emitor`) via the named
//! accessors below — field/word map in the module header; nothing here
//! redefines Y1 storage. Float policy: host f32 round-to-nearest; NaN/inf
//! inputs rejected before mutation. Device/render calls stay backend contracts
//! (no live device). Helper phases get no function credit; base-class tails
//! are backend effects.
#![forbid(unsafe_code)]

use crate::native_transform::{is_verified_scalar, SMatrix, SQuat};
use crate::scene_ownership::SectorKey;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleError {
    ContractBoundary { rva: u32 },
    UnverifiedFloat,
    InvalidParams,
    Generic,
    BackendFail,
}
pub type Out<T> = Result<T, ParticleError>;

fn check_f32(v: f32) -> Out<f32> {
    if is_verified_scalar(v) {
        Ok(v)
    } else {
        Err(ParticleError::UnverifiedFloat)
    }
}
fn check_vec(v: [f32; 3]) -> Out<[f32; 3]> {
    for x in v {
        check_f32(x)?;
    }
    Ok(v)
}

/// Named view over the Y1 emitor param storage (bind to Y1 words at use).
#[derive(Clone, Debug, PartialEq)]
pub struct EmitorParams {
    pub mesh: Option<u32>,
    pub emit_time: u32,
    pub emit_time_rnd: u32,
    pub life_time: u32,
    pub life_time_rnd: u32,
    pub scale: f32,
    pub grow_1: f32,
    pub grow_2: f32,
    pub pos_rnd: f32,
    pub dir_rnd: f32,
    pub fade_in: f32,
    pub fade_out: f32,
    pub dir_time: u32,
    pub dir_time_rnd: u32,
    pub dir_time_stray: f32,
    pub velocity: [f32; 3],
    pub velocity_end: [f32; 3],
    pub part_flags: u32,
    pub max_particles: u32,
    pub velocity_world: bool,
    pub velocity_end_world: bool,
    pub rot_speed_1: f32,
    pub rot_speed_2: f32,
    pub billboard: bool,
    pub rot_axis: u32,
    pub axis_mode: u32,
    pub pre_tick: u32,
    pub color: [f32; 3],
    pub color_end: [f32; 3],
    pub omni_sector: bool,
}

/// Named view over the Y1 part_element storage.
#[derive(Clone, Debug, PartialEq)]
pub struct PartElementFields {
    pub life: u32,
    pub life_max: u32,
    pub unknown_290: u32,
    pub dir_start: [f32; 3],
    pub dir_end: [f32; 3],
    pub dir: [f32; 3],
    pub dir_prev: [f32; 3],
    pub dir_time: u32,
    pub dir_time_stray: f32,
    pub speed_start: f32,
    pub speed_end: f32,
    pub grow: f32,
    pub color_start: [f32; 3],
    pub color_end: [f32; 3],
    pub age: u32,
    pub speed: f32,
    pub dir_period: i32,
    pub dir_counter: i32,
    pub lightness: f32,
    pub transparency: f32,
    pub fade: f32,
}

/// Named view over the Y1 part_base storage.
#[derive(Clone, Debug, PartialEq)]
pub struct PartBaseFields {
    pub color: [f32; 3],
    pub billboard: bool,
    pub rot_axis: u32,
    pub axis_mode: u32,
    pub sector_aliased: bool,
    pub sector: Option<SectorKey>,
    pub sort_group: u16,
    pub part_flags: u32,
}

impl PartBaseFields {
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6,
    /// RVA 0x417d0, VA 0x100417d0.
    /// I3D_part_base::SetSector (mafia-re ls3df/I3D/I3D.h:3560-3565), evidenced
    /// original symbol. Stores the sector pointer word verbatim (null clears).
    /// No reference counting, no validation, no backend effects.
    pub fn part_base_set_sector(&mut self, sector: Option<SectorKey>) {
        self.sector = sector;
    }
    /// LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6,
    /// RVA 0x417f0, VA 0x100417f0.
    /// I3D_part_base::GetSector (mafia-re ls3df/I3D/I3D.h:3566-3571), evidenced
    /// original symbol. Returns the stored sector pointer word verbatim.
    pub fn part_base_get_sector(&self) -> Option<SectorKey> {
        self.sector
    }
}

/// Backend for refcount/device-adjacent effects (no live device here).
pub trait ParticleMeshBackend {
    fn base_load_image(&mut self) -> Out<()>;
    fn load_mesh_image(&mut self) -> Out<Option<u32>>;
    fn set_mesh(&mut self, mesh: Option<u32>) -> Out<()>;
    fn release_mesh(&mut self, mesh: u32) -> Out<()>;
    fn base_element_ctor(&mut self) -> Out<()>;
    fn base_element_dtor_tail(&mut self) -> Out<()>;
    fn base_object_ctor(&mut self) -> Out<()>;
}

/// 0x3f9f0 LoadImage tail: base → load-mesh → set-mesh → conditional release.
/// Order is the semantic (18 insn, callees base + load-mesh).
pub fn emitor_load_image_tail<B: ParticleMeshBackend>(b: &mut B) -> Out<Option<u32>> {
    b.base_load_image()?;
    let m = b.load_mesh_image()?;
    b.set_mesh(m)?; // native set-mesh dispatch runs BEFORE the release
    if let Some(k) = m {
        b.release_mesh(k)?;
    }
    Ok(m)
}

/// 0x3fa20 element ctor defaults (90 insn/1 BB, two-phase: 0x42545250 phase
/// then 0x45545250 phase; unit float words; 0xffff/0x101). The
/// lightness/transparency/fade 1.0 triple is an inferred working default
/// (runtime-plausible, matches the 1.0 color convention) — NOT in the cited
/// 90-insn evidence, which pins dirs/speeds/grow/colors/age/counters only.
/// Re-probe before any differential upgrade of these three words.
pub fn part_element_ctor_defaults() -> Out<PartElementFields> {
    Ok(PartElementFields {
        life: 0,
        life_max: 0,
        unknown_290: 0,
        dir_start: [0., 0., 0.],
        dir_end: [0., 0., 0.],
        dir: [0., 0., 0.],
        dir_prev: [0., 0., 0.],
        dir_time: 0,
        dir_time_stray: 0.,
        speed_start: 0.,
        speed_end: 0.,
        grow: 0.,
        color_start: [1., 1., 1.],
        color_end: [1., 1., 1.],
        age: 0,
        speed: 0.,
        dir_period: 0,
        dir_counter: 0,
        lightness: 1.,
        transparency: 1.,
        fade: 1.,
    })
}

/// 0x406c0 base ctor defaults (23 insn/1 BB).
pub fn part_base_ctor_defaults() -> Out<PartBaseFields> {
    Ok(PartBaseFields {
        color: [1., 1., 1.],
        billboard: true,
        rot_axis: 0,
        axis_mode: 3,
        sector_aliased: false,
        sector: None,
        sort_group: 0xffff,
        part_flags: 0x101,
    })
}

/// Swap-remove outcome for 0x3fc00: vtable stores precede list mutation;
/// count==1 fast path requires identity, else decrement-scan-shift.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ElementRemove {
    RemovedLast,
    RemovedShifted { moved_from_last: usize },
    Absent,
}
pub fn part_element_dtor_remove_index(
    count: u32,
    slots: &[u32],
    this: u32,
) -> (ElementRemove, u32) {
    if count == 0 {
        return (ElementRemove::Absent, 0);
    }
    if count == 1 {
        if slots.first() == Some(&this) {
            return (ElementRemove::RemovedLast, 0);
        }
        return (ElementRemove::Absent, count);
    }
    let n = (count - 1) as usize;
    match slots.iter().position(|s| *s == this) {
        // Swap-remove of the last slot itself moves nothing (native memmove
        // of zero); report RemovedLast, still decrementing the count.
        Some(i) if i < slots.len() => {
            if i == n {
                (ElementRemove::RemovedLast, count - 1)
            } else {
                (
                    ElementRemove::RemovedShifted { moved_from_last: n },
                    count - 1,
                )
            }
        }
        _ => (ElementRemove::Absent, count),
    }
}

/// 0x3fca0 Duplicate gate + 30-word copy (base result first,
/// gate visual m_Type word == 1 (FRAME_VISUAL) && fourcc==0x45545250
/// (PART_ELEMENT), then copy, return 0).
pub const PART_ELEMENT_FOURCC: u32 = 0x45545250;
pub fn part_element_duplicate_fields(
    base_result: i32,
    src_type: u32,
    src_fourcc: u32,
    src: &PartElementFields,
) -> Result<Option<PartElementFields>, i32> {
    if base_result < 0 {
        return Err(base_result);
    }
    if src_type == 1 && src_fourcc == PART_ELEMENT_FOURCC {
        // Host float-domain refusal maps to the caller's code (disclosed
        // conflation: Err(base_result) is Err(0) on success — identical to
        // I3D_OK. No callers yet; use a distinct error when these gain any).
        for v in [
            src.dir_start,
            src.dir_end,
            src.dir,
            src.dir_prev,
            src.color_start,
            src.color_end,
        ]
        .iter()
        .flatten()
        .chain(
            [
                src.dir_time_stray,
                src.speed_start,
                src.speed_end,
                src.grow,
                src.speed,
                src.lightness,
                src.transparency,
                src.fade,
            ]
            .iter(),
        ) {
            check_f32(*v).map_err(|_| base_result)?;
        }
        Ok(Some(src.clone()))
    } else {
        Ok(None)
    }
}

/// 0x40770 Duplicate gate + 9-word copy (object result first,
/// sector=NULL store, gate m_Type == 1 (FRAME_VISUAL) && (0x42545250 PART_BASE
/// |0x45545250 PART_ELEMENT), then copy; sector copies the source pointer —
/// alias, not deep).
pub fn part_base_duplicate_fields(
    object_result: i32,
    src_type: u32,
    src_fourcc: u32,
    src: &PartBaseFields,
) -> Result<Option<PartBaseFields>, i32> {
    if object_result < 0 {
        return Err(object_result);
    }
    if src_type == 1 && (src_fourcc == 0x42545250 || src_fourcc == PART_ELEMENT_FOURCC) {
        // Same disclosed Err(base_result) conflation as the element twin.
        check_vec(src.color).map_err(|_| object_result)?;
        Ok(Some(src.clone()))
    } else {
        Ok(None)
    }
}

/// Tick-step cap admitted from the 0x3fe40 walk (dt = min(time,10); boundary).
pub fn part_tick_step(time: i32) -> Out<i32> {
    if time <= 0 {
        return Err(ParticleError::InvalidParams);
    }
    Ok(time.min(10))
}

/// Opaque 8-byte `S_particle_item` slot for the particle render queue
/// (mafia-re ls3df/I3D/I3D.h:4714-4718; PC-only guessed names, 2 words:
/// visual pointer + sort value). Member names are not ported; size only
/// pins the `C_list` element width.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ParticleHlpEntry(pub [u32; 2]);
/// Host projection of `PARTICLE_HLP_STRUCT` queue state for LS3DF RVA
/// 0x659d0 (mafia-re ls3df/I3D/I3D.h:4721-4736). Upstream working name
/// `PARTICLE_HLP_STRUCT`, not an evidenced original symbol. Probe verified
/// a formed Ghidra body (FUN_100659d0, `visuals(0x2000)`); contract tier
/// (partial coverage: the evidenced store is pinned, the host-zero rest is
/// disclosed admission). Probe-pinned new ctor (not a corroboration: this
/// is the first host owner of these stores). Only the evidenced ctor store is owned
/// here: the `visuals` `C_list` with grow `0x2000` (array NULL, sizes
/// zero). The `sort` list starts empty (`base NULL, res_num 0, count 0`);
/// `unknown_1c` is left unwritten natively and starts at host zero
/// (disclosed, cleared by the separate `Clear`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParticleHlpQueue {
    pub visuals_grow: u32,
    pub visuals: Vec<ParticleHlpEntry>,
    pub sort: Vec<u32>,
    pub unknown_1c: u32,
}
impl ParticleHlpQueue {
    /// LS3DF RVA 0x659d0 `PARTICLE_HLP_STRUCT::ctor` (mafia-re
    /// ls3df/I3D/I3D.h:4728). Upstream working name, not original.
    pub fn new() -> Self {
        Self {
            visuals_grow: 0x2000,
            visuals: Vec::new(),
            sort: Vec::new(),
            unknown_1c: 0,
        }
    }
    /// Empties the queue (mafia-re I3D.h:4730-4734, working name `Clear`).
    /// Helper phase, no function credit.
    pub fn clear_queue(&mut self) {
        self.visuals.clear();
        self.sort.clear();
        self.unknown_1c = 0;
    }
}

/// Frame and visual flag bits read/written by `I3D_part_element::Tick` and
/// `I3D_part_base::m_AddFGroups` (mafia-re `I3d_common.h:265-293`,
/// `I3d_visual.h:29,48`, `I3d_particle.h:7-16`).
pub const FRMFLAGS_ON: u32 = 0x1;
pub const FRMFLAGS_ROT_VALID: u32 = 0x4;
pub const FRMFLAGS_QUAT_VALID: u32 = 0x8;
pub const FRMFLAGS_MAT_VALID: u32 = 0x10;
pub const FRMFLAGS_WMAT_VALID: u32 = 0x20;
pub const FRMFLAGS_HR_BOUND_W_VALID: u32 = 0x100;
pub const FRMFLAGS_CLIP: u32 = 0x20_0000;
pub const FRMFLAGS_UPDATE: u32 = 0x4000_0000;

pub const VISF_COLOR_CHANGED: u32 = 0x4;
pub const VISF_PROXY: u32 = 0x1_0000;

pub const PARTF_OPAQUE: u32 = 0x1;
pub const MATF_TEXTURE: u32 = 0x4_0000;
pub const PRIM_SORT_ALPHA: u32 = 0x8000_0000;
pub const PRIM_SORT_DIST_MASK: u32 = 0x3fff_ffff;
pub const PRIM_SORT_MAT_MASK: u32 = 0x7fff;
pub const HWCAPS_HWTL: u32 = 0x1;
pub const HWCAPS_TABLEFOG: u32 = 0x4;
const MRG_ZERO_BITS: u32 = 0x322b_cc77;
const MRG_ZERO: f32 = 1e-8;

fn check_finite(v: f32) -> Out<f32> {
    if v.is_finite() {
        Ok(v)
    } else {
        Err(ParticleError::UnverifiedFloat)
    }
}

fn check_finite_vec3(v: [f32; 3]) -> Out<[f32; 3]> {
    for x in v {
        check_finite(x)?;
    }
    Ok(v)
}

fn is_abs_mrg_zero(v: f32) -> bool {
    v.abs().to_bits() < MRG_ZERO_BITS
}

fn fistp_round(v: f32) -> Out<i32> {
    if !v.is_finite() {
        return Err(ParticleError::UnverifiedFloat);
    }
    let rounded = v.round_ties_even();
    if !rounded.is_finite() || rounded < -2_147_483_648.0 || rounded > 2_147_483_647.0 {
        return Err(ParticleError::UnverifiedFloat);
    }
    #[allow(clippy::cast_possible_truncation)]
    Ok(rounded as i32)
}

/// Exact LS3DF `S_vector::Normalize` fallback (`I3d_math.h:239-257`).
fn normalize_ls3df_vec3(mut v: [f32; 3]) -> [f32; 3] {
    let sq = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if (sq - 1.0).abs() < MRG_ZERO {
        return v;
    }
    if sq < MRG_ZERO {
        if v[0] != 0.0 {
            v[0] = if v[0] < 0.0 { -1.0 } else { 1.0 };
        } else if v[2] != 0.0 {
            v[2] = if v[2] < 0.0 { -1.0 } else { 1.0 };
        } else {
            v[1] = if v[1] < 0.0 { -1.0 } else { 1.0 };
        }
        return v;
    }
    let inv = 1.0 / sq.sqrt();
    [v[0] * inv, v[1] * inv, v[2] * inv]
}

/// Builds a unit quaternion for rotation around `+Z` (`S_quat::Make((0,0,1), angle)`).
fn make_quat_z(angle: f32) -> SQuat {
    let half = angle * 0.5;
    let s = half.cos();
    let vz = half.sin();
    let sq = vz * vz + s * s;
    if (sq - 1.0).abs() < MRG_ZERO {
        return SQuat {
            wxyz: [s, 0.0, 0.0, vz],
        };
    }
    if sq < MRG_ZERO {
        return SQuat {
            wxyz: [1.0, 0.0, 0.0, 0.0],
        };
    }
    let inv = 1.0 / sq.sqrt();
    SQuat {
        wxyz: [s * inv, 0.0, 0.0, vz * inv],
    }
}

/// Backend effects invoked by [`emitor_kill_elements`] (RVA 0x3f910).
pub trait EmitorKillBackend {
    /// `(*p)->emitor = NULL`.
    fn clear_emitor(&mut self, element_id: u32) -> Out<()>;
    /// `(*p)->LinkTo(NULL, 0)`.
    fn unlink_element(&mut self, element_id: u32) -> Out<()>;
    /// `(*p)->Release()`.
    fn release_element(&mut self, element_id: u32) -> Out<()>;
}

/// LS3DF RVA 0x3f910 (`VA 0x1003f910`) `I3D_emitor::KillElements` (mafia-re
/// `ls3df/I3D/visuals/I3d_particle.cpp:836-845`). Walks every active element in
/// forward order, detaching its back-pointer (`emitor = NULL`), unlinking it
/// from its parent (`LinkTo(NULL, 0)`), and releasing it (`Release()`), then
/// resets the emitter list count to zero while preserving buffer capacity.
pub fn emitor_kill_elements<B: EmitorKillBackend>(
    elements: &mut Vec<u32>,
    backend: &mut B,
) -> Out<usize> {
    let count = elements.len();
    for &id in &*elements {
        backend.clear_emitor(id)?;
        backend.unlink_element(id)?;
        backend.release_element(id)?;
    }
    elements.clear();
    Ok(count)
}

/// LS3DF RVA 0x3f960 (`VA 0x1003f960`) `I3D_emitor::TickElements` (mafia-re
/// `ls3df/I3D/visuals/I3d_particle.cpp:850-864`). Ticks elements in forward
/// order while faithfully handling swap-removal on element expiry (including
/// the native `i < 2` early-exit when an expired element shrinks the tail).
pub fn emitor_tick_elements<F>(
    elements: &mut Vec<u32>,
    time: i32,
    mut tick_element: F,
) -> Out<usize>
where
    F: FnMut(u32, i32, &mut Vec<u32>) -> Out<()>,
{
    let mut remaining = elements.len();
    let mut idx = 0usize;
    let mut ticked = 0usize;
    while remaining > 0 {
        remaining -= 1;
        if idx >= elements.len() {
            break;
        }
        let current = elements[idx];
        tick_element(current, time, elements)?;
        ticked += 1;
        if elements.get(idx).copied() != Some(current) {
            if remaining < 2 {
                break;
            }
            remaining -= 1;
        } else {
            idx += 1;
        }
    }
    Ok(ticked)
}

/// Backend effect invoked by [`emitor_set_elements_on`] (RVA 0x3f9b0).
pub trait EmitorSetOnBackend {
    /// `(*p)->SetOn(on)`.
    fn set_element_on(&mut self, element_id: u32, on: bool) -> Out<()>;
}

/// LS3DF RVA 0x3f9b0 (`VA 0x1003f9b0`) `I3D_emitor::SetElementsOn` (mafia-re
/// `ls3df/I3D/visuals/I3d_particle.cpp:868-873`). Propagates `SetOn(on)` to
/// every live element owned by the emitter in forward order.
pub fn emitor_set_elements_on<B: EmitorSetOnBackend>(
    elements: &[u32],
    on: bool,
    backend: &mut B,
) -> Out<usize> {
    for &id in elements {
        backend.set_element_on(id, on)?;
    }
    Ok(elements.len())
}

/// Full runtime state of an `I3D_part_element` instance ticked by
/// [`part_element_tick`] (RVA 0x3fe40).
#[derive(Clone, Debug, PartialEq)]
pub struct PartElementRuntime {
    pub id: u32,
    pub emitor_id: Option<u32>,
    pub frame_flags: u32,
    pub vis_flags: u32,
    pub fields: PartElementFields,
    pub dir_time_rnd: u32,
    pub rot_speed: f32,
    pub fade_in: u32,
    pub fade_out: u32,
    pub color: [f32; 3],
    pub pos: [f32; 3],
    pub scale: [f32; 3],
    pub rot: SQuat,
    pub local_matrix: SMatrix,
}

impl PartElementRuntime {
    /// Creates an active default element using `part_element_ctor_defaults()`.
    pub fn new(id: u32, emitor_id: Option<u32>) -> Self {
        Self {
            id,
            emitor_id,
            frame_flags: FRMFLAGS_ON | FRMFLAGS_QUAT_VALID | FRMFLAGS_MAT_VALID,
            vis_flags: 0,
            fields: part_element_ctor_defaults().expect("ctor defaults are valid"),
            dir_time_rnd: 0,
            rot_speed: 0.0,
            fade_in: 0,
            fade_out: 0,
            color: [1.0, 1.0, 1.0],
            pos: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            rot: SQuat {
                wxyz: [1.0, 0.0, 0.0, 0.0],
            },
            local_matrix: SMatrix::identity(),
        }
    }
}

/// Outcome of a single [`part_element_tick`] invocation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartElementTickOutcome {
    /// `FRMFLAGS_ON` was clear; no state mutated.
    Inactive,
    /// `age >= life`; element removed itself from tick list, parent, emitter, and owner.
    Expired,
    /// Element survived and integrated `substeps` sub-intervals (each `<= 10 ms`).
    Ticked { substeps: u32 },
}

/// Scene/RNG effects invoked by [`part_element_tick`] (RVA 0x3fe40).
pub trait PartElementTickBackend {
    /// Uniform sample in `[0.0, 1.0]` (`RandFloat`).
    fn next_rand_float(&mut self) -> Out<f32>;
    /// `pI3DDriver->DeleteFromSceneTickList(this)`.
    fn delete_from_scene_tick_list(&mut self, element_id: u32) -> Out<()>;
    /// `LinkTo(NULL, 0)`.
    fn unlink(&mut self, element_id: u32) -> Out<()>;
    /// `emitor->elements.remove(this)`.
    fn remove_from_emitor(&mut self, emitor_id: u32, element_id: u32) -> Out<()>;
    /// `DeleteFromOwner()`.
    fn delete_from_owner(&mut self, element_id: u32) -> Out<()>;
    /// `Update()`.
    fn update_frame(&mut self, element_id: u32) -> Out<()>;
}

fn validate_element_floats(e: &PartElementRuntime) -> Out<()> {
    check_finite_vec3(e.fields.dir_start)?;
    check_finite_vec3(e.fields.dir_end)?;
    check_finite_vec3(e.fields.dir)?;
    check_finite_vec3(e.fields.dir_prev)?;
    check_finite_vec3(e.fields.color_start)?;
    check_finite_vec3(e.fields.color_end)?;
    check_finite_vec3(e.color)?;
    check_finite_vec3(e.pos)?;
    check_finite_vec3(e.scale)?;
    for x in [
        e.fields.dir_time_stray,
        e.fields.speed_start,
        e.fields.speed_end,
        e.fields.grow,
        e.fields.speed,
        e.fields.lightness,
        e.fields.transparency,
        e.fields.fade,
        e.rot_speed,
    ] {
        check_finite(x)?;
    }
    for x in e.rot.wxyz {
        check_finite(x)?;
    }
    for x in e.local_matrix.elements {
        check_finite(x)?;
    }
    Ok(())
}

/// LS3DF RVA 0x3fe40 (`VA 0x1003fe40`) `I3D_part_element::Tick` (mafia-re
/// `ls3df/I3D/visuals/I3d_particle.cpp:962-1033`).
///
/// Gates on `FRMFLAGS_ON`, advances `age`, tears down expired particles in
/// native order (`DeleteFromSceneTickList`, `LinkTo(NULL, 0)`,
/// `emitor->elements.remove`, `DeleteFromOwner`), otherwise steps in at-most
/// 10 ms sub-intervals updating stray direction periods, Z-axis quaternion
/// rotation, scale growth, fade-in/fade-out transparency, interpolated speed
/// and RGB color (flagging `VISF_COLOR_CHANGED` on non-marginal changes), and
/// blended-direction displacement, then calls `Update()`.
pub fn part_element_tick<B: PartElementTickBackend>(
    element: &mut PartElementRuntime,
    time: i32,
    backend: &mut B,
) -> Out<PartElementTickOutcome> {
    if (element.frame_flags & FRMFLAGS_ON) == 0 {
        return Ok(PartElementTickOutcome::Inactive);
    }
    if time < 0 {
        return Err(ParticleError::InvalidParams);
    }
    validate_element_floats(element)?;

    element.fields.age = element.fields.age.saturating_add(time as u32);
    if element.fields.age >= element.fields.life {
        backend.delete_from_scene_tick_list(element.id)?;
        backend.unlink(element.id)?;
        if let Some(emitor_id) = element.emitor_id.take() {
            backend.remove_from_emitor(emitor_id, element.id)?;
        }
        backend.delete_from_owner(element.id)?;
        return Ok(PartElementTickOutcome::Expired);
    }

    let mut remaining = time;
    let mut substeps = 0u32;
    while remaining > 0 {
        let dt = part_tick_step(remaining)?;
        remaining -= 10;
        substeps += 1;

        if element.fields.dir_period > 0 {
            element.fields.dir_counter = element.fields.dir_counter.saturating_add(dt);
            if element.fields.dir_counter >= element.fields.dir_period {
                element.fields.dir_counter = 0;
                let r_period = check_finite(backend.next_rand_float()?)?;
                #[allow(clippy::cast_possible_truncation)]
                let next_period = (r_period * (element.dir_time_rnd as f32)
                    + (element.fields.dir_time as f32)) as i32;
                element.fields.dir_period = next_period;
                element.fields.dir_prev = element.fields.dir;
                let stray = f64::from(element.fields.dir_time_stray);
                let mut next_dir = element.fields.dir_end;
                for comp in &mut next_dir {
                    let r = f64::from(check_finite(backend.next_rand_float()?)?);
                    *comp += (stray * 0.5 - r * stray) as f32;
                }
                element.fields.dir = normalize_ls3df_vec3(next_dir);
            }
        }

        let q = make_quat_z((dt as f32) * element.rot_speed);
        if (element.frame_flags & FRMFLAGS_QUAT_VALID) == 0 {
            element.frame_flags |= FRMFLAGS_QUAT_VALID;
            element.rot = SQuat::try_make_from_matrix(&element.local_matrix).unwrap_or(SQuat {
                wxyz: [1.0, 0.0, 0.0, 0.0],
            });
        }
        element.rot = element.rot.compose(q);
        element.rot.normalize();
        element.frame_flags = (element.frame_flags
            & !(FRMFLAGS_HR_BOUND_W_VALID
                | FRMFLAGS_WMAT_VALID
                | FRMFLAGS_MAT_VALID
                | FRMFLAGS_ROT_VALID))
            | FRMFLAGS_UPDATE
            | FRMFLAGS_QUAT_VALID;

        let scale_mult = (f64::from(dt) * f64::from(element.fields.grow) + 1.0) as f32;
        for s in &mut element.scale {
            *s *= scale_mult;
        }

        let a = element.fields.age;
        let life = element.fields.life;
        let alpha = if a < element.fade_in {
            (a as f32) / (element.fade_in as f32)
        } else if element.fade_out > 0 && a > life.saturating_sub(element.fade_out) {
            ((life - a) as f32) / (element.fade_out as f32)
        } else {
            1.0
        };
        if !is_abs_mrg_zero(alpha - element.fields.transparency) {
            element.fields.transparency = alpha;
            element.vis_flags |= VISF_COLOR_CHANGED;
        }

        let life_f = life as f32;
        let age_f = a as f32;
        element.fields.speed = (element.fields.speed_end - element.fields.speed_start) / life_f
            * age_f
            + element.fields.speed_start;
        let c = [
            (element.fields.color_end[0] - element.fields.color_start[0]) / life_f * age_f
                + element.fields.color_start[0],
            (element.fields.color_end[1] - element.fields.color_start[1]) / life_f * age_f
                + element.fields.color_start[1],
            (element.fields.color_end[2] - element.fields.color_start[2]) / life_f * age_f
                + element.fields.color_start[2],
        ];
        if !is_abs_mrg_zero(c[0] - element.color[0])
            || !is_abs_mrg_zero(c[1] - element.color[1])
            || !is_abs_mrg_zero(c[2] - element.color[2])
        {
            element.color = c;
            element.vis_flags |= VISF_COLOR_CHANGED;
        }

        let f = if element.fields.dir_period > 0 {
            let rem_life = element.fields.life_max.saturating_sub(a);
            let denom = (element.fields.dir_period as u32).min(rem_life);
            if denom > 0 {
                (element.fields.dir_counter as f32) / (denom as f32)
            } else {
                1.0
            }
        } else if element.fields.life_max > 0 {
            age_f / (element.fields.life_max as f32)
        } else {
            0.0
        };
        let d = [
            element.fields.dir[0] * f + element.fields.dir_prev[0] * (1.0 - f),
            element.fields.dir[1] * f + element.fields.dir_prev[1] * (1.0 - f),
            element.fields.dir[2] * f + element.fields.dir_prev[2] * (1.0 - f),
        ];
        let step_dist = (f64::from(dt) * 0.001 * f64::from(element.fields.speed)) as f32;
        element.pos[0] += d[0] * step_dist;
        element.pos[1] += d[1] * step_dist;
        element.pos[2] += d[2] * step_dist;
        element.local_matrix.elements[12] = element.pos[0];
        element.local_matrix.elements[13] = element.pos[1];
        element.local_matrix.elements[14] = element.pos[2];
    }

    backend.update_frame(element.id)?;
    Ok(PartElementTickOutcome::Ticked { substeps })
}

/// Source mesh vertex read by [`part_base_add_fgroups`] (`I3D_vertex`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PartBaseVertex {
    pub pos: [f32; 3],
    pub uv: [f32; 2],
}

/// Baked LOD vertex emitted by [`part_base_add_fgroups`] (`LVERTEX`/`TLVERTEX`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PartLodVertex {
    pub pos: [f32; 3],
    pub color: u32,
    pub specular: u32,
    pub uv: [f32; 2],
}

/// Face-group material descriptor read by [`part_base_add_fgroups`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PartFaceGroupDesc {
    pub fg_id: u32,
    pub mat_flags: u32,
    pub texture_uid: Option<u32>,
}

/// One LOD level of a particle mesh (`I3D_mesh_level`).
#[derive(Clone, Debug, PartialEq)]
pub struct PartMeshLevel {
    pub lod_dist: f32,
    pub vertices: Vec<PartBaseVertex>,
    pub fgroups: Vec<PartFaceGroupDesc>,
}

/// Particle mesh resource (`I3D_mesh_object` fields read by `m_AddFGroups`).
#[derive(Clone, Debug, PartialEq)]
pub struct PartMeshData {
    pub u_ofs: f32,
    pub v_ofs: f32,
    pub levels: Vec<PartMeshLevel>,
}

/// Per-LOD cached vertex buffer state owned by `I3D_part_base`.
#[derive(Clone, Debug, PartialEq)]
pub struct PartLodCache {
    pub dirty: bool,
    pub alpha_dirty: bool,
    pub update_count: u32,
    pub u_ofs: f32,
    pub v_ofs: f32,
    pub lights_changed: u32,
    pub light_key: u32,
    pub vertices: Vec<PartLodVertex>,
}

/// Face-group entry queued into `AddFGHlpStruct.fgroups` by `m_AddFGroups`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PartRenderFgEntry {
    pub vis_id: u32,
    pub fg_id: u32,
    pub sector: Option<SectorKey>,
    pub texture_uid: Option<u32>,
    pub sort_value: u32,
    pub clip: bool,
}

/// Render-pass face-group queue and global render parameters (`AddFGHlpStruct`).
#[derive(Clone, Debug, PartialEq)]
pub struct PartAddFgQueue {
    pub cam_pos: [f32; 3],
    pub sector: Option<SectorKey>,
    pub primary_sector: Option<SectorKey>,
    pub fgroups: Vec<PartRenderFgEntry>,
    pub num_opaque: u32,
    pub num_transparent: u32,
    pub hardware_caps: u32,
    pub rs_lod_quality: f32,
    pub vertex_light_mult: f32,
    pub render_camera_changed: bool,
    pub render_number_minus_1: u32,
    pub fog_start: f32,
    pub fog_end: f32,
}

impl Default for PartAddFgQueue {
    fn default() -> Self {
        Self {
            cam_pos: [0.0, 0.0, 0.0],
            sector: None,
            primary_sector: None,
            fgroups: Vec::new(),
            num_opaque: 0,
            num_transparent: 0,
            hardware_caps: HWCAPS_HWTL,
            rs_lod_quality: 1.0,
            vertex_light_mult: 255.0,
            render_camera_changed: false,
            render_number_minus_1: 0,
            fog_start: 0.0,
            fog_end: 100.0,
        }
    }
}

/// Live `I3D_part_base` state passed to [`part_base_add_fgroups`] (RVA 0x40820).
#[derive(Clone, Debug, PartialEq)]
pub struct PartBaseAddContext {
    pub vis_id: u32,
    pub base: PartBaseFields,
    pub vis_flags: u32,
    pub frame_flags: u32,
    pub fade: f32,
    pub transparency: f32,
    pub sort_dist: f32,
    pub world_scale: f32,
    pub bound_sphere_pos: [f32; 3],
    pub update_count: u32,
    pub render_number: u32,
    pub render_matrix: SMatrix,
    pub billboard_matrix: Option<SMatrix>,
    pub mesh: Option<PartMeshData>,
    pub lods: Vec<Option<PartLodCache>>,
    pub cur_lod: usize,
    pub parent_sector: Option<SectorKey>,
}

/// Outcome of [`part_base_add_fgroups`] (RVA 0x40820).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartBaseAddFGroupsOutcome {
    NoMesh,
    NoGeometry,
    Queued {
        lod_index: usize,
        fgroups_added: usize,
        color_baked: bool,
        software_transformed: bool,
        fog_processed: bool,
    },
    Proxied {
        fgroups_rewritten: usize,
        billboard_updated: bool,
    },
}

fn pack_part_color(
    vertex_light_mult: f32,
    color: [f32; 3],
    fade: f32,
    transparency: f32,
) -> Out<u32> {
    // Exact native PART_COLOR operand order: blue, green, red, alpha (`I3d_particle.cpp:156-159`).
    let b = fistp_round(vertex_light_mult * color[2])? as u32;
    let g = fistp_round(vertex_light_mult * color[1])? as u32;
    let r = fistp_round(vertex_light_mult * color[0])? as u32;
    let a = fistp_round(fade * transparency * 255.0)? as u32;
    Ok(b | g.wrapping_shl(8) | r.wrapping_shl(16) | a.wrapping_shl(24))
}

fn select_object_lod(
    levels: &[PartMeshLevel],
    dist_2: f32,
    rs_lod_quality: f32,
    world_scale: f32,
) -> usize {
    if levels.len() <= 1 {
        return 0;
    }
    let s = rs_lod_quality * world_scale;
    let scaled_dist_2 = if s.abs() > MRG_ZERO {
        dist_2 / (s * s)
    } else {
        dist_2
    };
    for (idx, level) in levels.iter().enumerate() {
        if level.lod_dist <= 0.0 || scaled_dist_2 <= level.lod_dist {
            return idx;
        }
    }
    levels.len() - 1
}

/// Computes a camera-facing billboard matrix centered at `render_matrix`
/// translation (`ProductBillMatrix` facing projection for particle quads).
fn compute_billboard_matrix(cam_pos: [f32; 3], render_matrix: &SMatrix) -> SMatrix {
    let pos = [
        render_matrix.elements[12],
        render_matrix.elements[13],
        render_matrix.elements[14],
    ];
    let sx = (render_matrix.elements[0] * render_matrix.elements[0]
        + render_matrix.elements[1] * render_matrix.elements[1]
        + render_matrix.elements[2] * render_matrix.elements[2])
        .sqrt();
    let sy = (render_matrix.elements[4] * render_matrix.elements[4]
        + render_matrix.elements[5] * render_matrix.elements[5]
        + render_matrix.elements[6] * render_matrix.elements[6])
        .sqrt();
    let sz = (render_matrix.elements[8] * render_matrix.elements[8]
        + render_matrix.elements[9] * render_matrix.elements[9]
        + render_matrix.elements[10] * render_matrix.elements[10])
        .sqrt();
    let fwd = normalize_ls3df_vec3([
        cam_pos[0] - pos[0],
        cam_pos[1] - pos[1],
        cam_pos[2] - pos[2],
    ]);
    let up_ref = if fwd[1].abs() > 0.99 {
        [0.0, 0.0, 1.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let right = normalize_ls3df_vec3([
        up_ref[1] * fwd[2] - up_ref[2] * fwd[1],
        up_ref[2] * fwd[0] - up_ref[0] * fwd[2],
        up_ref[0] * fwd[1] - up_ref[1] * fwd[0],
    ]);
    let up = [
        fwd[1] * right[2] - fwd[2] * right[1],
        fwd[2] * right[0] - fwd[0] * right[2],
        fwd[0] * right[1] - fwd[1] * right[0],
    ];
    SMatrix {
        elements: [
            right[0] * sx,
            right[1] * sx,
            right[2] * sx,
            0.0,
            up[0] * sy,
            up[1] * sy,
            up[2] * sy,
            0.0,
            fwd[0] * sz,
            fwd[1] * sz,
            fwd[2] * sz,
            0.0,
            pos[0],
            pos[1],
            pos[2],
            1.0,
        ],
    }
}

/// LS3DF RVA 0x40820 (`VA 0x10040820`) `I3D_part_base::m_AddFGroups` (mafia-re
/// `ls3df/I3D/visuals/I3d_particle.cpp:1083-1239`).
///
/// Handles the `VISF_PROXY` delegation path (copying `part_flags`, resolving
/// sector, rewriting queued `vis_id`, updating billboard matrix), distance-based
/// LOD selection and far-LOD fade computation, lazy LOD vertex buffer creation
/// and UV offset rebaking, camera-facing billboard matrix calculation,
/// `PART_COLOR` vertex baking on color/move/alpha changes, software T&L vertex
/// transform + per-vertex fog factor when `HWCAPS_HWTL` is absent, and
/// opaque/transparent face-group queueing with native `PRIM_SORT_*` keys.
pub fn part_base_add_fgroups(
    ctx: &mut PartBaseAddContext,
    queue: &mut PartAddFgQueue,
    proxy_target: Option<&mut PartBaseAddContext>,
) -> Out<PartBaseAddFGroupsOutcome> {
    if ctx.mesh.is_none() {
        return Ok(PartBaseAddFGroupsOutcome::NoMesh);
    }
    check_finite_vec3(queue.cam_pos)?;
    check_finite_vec3(ctx.bound_sphere_pos)?;
    check_finite_vec3(ctx.base.color)?;
    check_finite(ctx.transparency)?;
    check_finite(ctx.sort_dist)?;
    check_finite(ctx.world_scale)?;
    check_finite(queue.rs_lod_quality)?;
    check_finite(queue.vertex_light_mult)?;

    if (ctx.vis_flags & VISF_PROXY) != 0 {
        let target = proxy_target.ok_or(ParticleError::InvalidParams)?;
        ctx.base.part_flags = target.base.part_flags;
        queue.sector = target
            .base
            .sector
            .or(target.parent_sector)
            .or(queue.primary_sector);
        let first = queue.fgroups.len();
        part_base_add_fgroups(target, queue, None)?;
        let rewritten = queue.fgroups.len().saturating_sub(first);
        for entry in &mut queue.fgroups[first..] {
            entry.vis_id = ctx.vis_id;
        }
        let billboard_updated = if target.base.billboard {
            ctx.billboard_matrix =
                Some(compute_billboard_matrix(queue.cam_pos, &ctx.render_matrix));
            true
        } else {
            false
        };
        return Ok(PartBaseAddFGroupsOutcome::Proxied {
            fgroups_rewritten: rewritten,
            billboard_updated,
        });
    }

    let mesh = match ctx.mesh.as_ref() {
        Some(m) => m,
        None => return Ok(PartBaseAddFGroupsOutcome::NoMesh),
    };
    check_finite(mesh.u_ofs)?;
    check_finite(mesh.v_ofs)?;
    if mesh.levels.is_empty() {
        return Ok(PartBaseAddFGroupsOutcome::NoGeometry);
    }

    let dx = ctx.bound_sphere_pos[0] - queue.cam_pos[0];
    let dy = ctx.bound_sphere_pos[1] - queue.cam_pos[1];
    let dz = ctx.bound_sphere_pos[2] - queue.cam_pos[2];
    let dist_2 = dx * dx + dy * dy + dz * dz;
    let lod_index = select_object_lod(&mesh.levels, dist_2, queue.rs_lod_quality, ctx.world_scale);
    ctx.cur_lod = lod_index;

    let level = &mesh.levels[lod_index];
    if level.fgroups.is_empty() || level.vertices.is_empty() {
        return Ok(PartBaseAddFGroupsOutcome::NoGeometry);
    }
    for v in &level.vertices {
        check_finite_vec3(v.pos)?;
        check_finite(v.uv[0])?;
        check_finite(v.uv[1])?;
    }

    if ctx.lods.len() <= lod_index {
        ctx.lods.resize_with(lod_index + 1, || None);
    }
    let needs_create = match &ctx.lods[lod_index] {
        None => true,
        Some(l) => l.dirty || l.vertices.len() != level.vertices.len(),
    };
    if needs_create {
        let verts = level
            .vertices
            .iter()
            .map(|v| PartLodVertex {
                pos: v.pos,
                color: 0xffff_ffff,
                specular: 0,
                uv: [v.uv[0] + mesh.u_ofs, v.uv[1] + mesh.v_ofs],
            })
            .collect();
        ctx.lods[lod_index] = Some(PartLodCache {
            dirty: false,
            alpha_dirty: true,
            update_count: ctx.update_count.wrapping_sub(1),
            u_ofs: mesh.u_ofs,
            v_ofs: mesh.v_ofs,
            lights_changed: u32::MAX,
            light_key: u32::MAX,
            vertices: verts,
        });
    }

    // Far-LOD distance fade (`I3d_particle.cpp:1145-1155`).
    if lod_index == mesh.levels.len() - 1 && level.lod_dist > 0.0 {
        let mut f = level.lod_dist * 0.5;
        if mesh.levels.len() > 1 {
            f += mesh.levels[lod_index - 1].lod_dist;
        }
        let s = queue.rs_lod_quality * ctx.world_scale;
        let denom_s = s * s;
        let span = level.lod_dist - f;
        let d = if denom_s.abs() > MRG_ZERO && span.abs() > MRG_ZERO {
            (1.0 - (dist_2 / denom_s - f) / span).min(1.0)
        } else {
            1.0
        };
        ctx.fade = d;
    } else {
        ctx.fade = 1.0;
    }

    let lod = ctx.lods[lod_index]
        .as_mut()
        .expect("LOD cache initialized above");

    let moved = if lod.update_count != ctx.update_count {
        lod.update_count = ctx.update_count;
        true
    } else {
        false
    };

    if !is_abs_mrg_zero(mesh.u_ofs - lod.u_ofs) || !is_abs_mrg_zero(mesh.v_ofs - lod.v_ofs) {
        for (dst, src) in lod.vertices.iter_mut().zip(level.vertices.iter()) {
            dst.uv = [src.uv[0] + mesh.u_ofs, src.uv[1] + mesh.v_ofs];
        }
        lod.u_ofs = mesh.u_ofs;
        lod.v_ofs = mesh.v_ofs;
    }

    let draw_matrix = if ctx.base.billboard {
        let m = compute_billboard_matrix(queue.cam_pos, &ctx.render_matrix);
        ctx.billboard_matrix = Some(m);
        m
    } else {
        ctx.render_matrix
    };

    let color_baked = if (ctx.vis_flags & VISF_COLOR_CHANGED) != 0 || moved || lod.alpha_dirty {
        lod.alpha_dirty = false;
        ctx.vis_flags &= !VISF_COLOR_CHANGED;
        let packed = pack_part_color(
            queue.vertex_light_mult,
            ctx.base.color,
            ctx.fade,
            ctx.transparency,
        )?;
        for v in &mut lod.vertices {
            v.color = packed;
        }
        true
    } else {
        false
    };

    let mut software_transformed = false;
    let mut fog_processed = false;
    if (queue.render_camera_changed || ctx.render_number != queue.render_number_minus_1 || moved)
        && (queue.hardware_caps & HWCAPS_HWTL) == 0
    {
        for (dst, src) in lod.vertices.iter_mut().zip(level.vertices.iter()) {
            dst.pos = draw_matrix.transform_point(src.pos);
        }
        software_transformed = true;
        if (queue.hardware_caps & HWCAPS_TABLEFOG) == 0 {
            let span = queue.fog_end - queue.fog_start;
            for v in &mut lod.vertices {
                let factor = if span.abs() > MRG_ZERO {
                    ((queue.fog_end - v.pos[2]) / span).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let fog_byte = (factor * 255.0).round_ties_even().clamp(0.0, 255.0) as u32;
                v.specular = (v.specular & 0x00ff_ffff) | (fog_byte << 24);
            }
            fog_processed = true;
        }
    }

    let clip = (ctx.frame_flags & FRMFLAGS_CLIP) != 0;
    let effective_sector = ctx.base.sector.or(queue.sector);
    let opaque_ready =
        (ctx.base.part_flags & PARTF_OPAQUE) != 0 && (ctx.fade * ctx.transparency) >= 1.0;
    let transparent_sort =
        ((fistp_round(ctx.sort_dist)? as u32) & PRIM_SORT_DIST_MASK) | PRIM_SORT_ALPHA;

    let mut added = 0usize;
    for fg in &level.fgroups {
        let texture_uid = if (fg.mat_flags & MATF_TEXTURE) != 0 {
            fg.texture_uid
        } else {
            None
        };
        let sort_value = if opaque_ready {
            queue.num_opaque += 1;
            texture_uid.map_or(0, |uid| uid & PRIM_SORT_MAT_MASK)
        } else {
            queue.num_transparent += 1;
            transparent_sort
        };
        queue.fgroups.push(PartRenderFgEntry {
            vis_id: ctx.vis_id,
            fg_id: fg.fg_id,
            sector: effective_sector,
            texture_uid,
            sort_value,
            clip,
        });
        added += 1;
    }

    Ok(PartBaseAddFGroupsOutcome::Queued {
        lod_index,
        fgroups_added: added,
        color_baked,
        software_transformed,
        fog_processed,
    })
}

#[cfg(test)]
mod particle_y2_tests {
    use super::*;
    use crate::frame_transform::FrameKey;

    struct SeqBackend {
        calls: Vec<&'static str>,
        mesh: Option<u32>,
    }
    impl ParticleMeshBackend for SeqBackend {
        fn base_load_image(&mut self) -> Out<()> {
            self.calls.push("base");
            Ok(())
        }
        fn load_mesh_image(&mut self) -> Out<Option<u32>> {
            self.calls.push("load");
            Ok(self.mesh)
        }
        fn set_mesh(&mut self, m: Option<u32>) -> Out<()> {
            self.calls.push("set");
            assert_eq!(m, self.mesh);
            Ok(())
        }
        fn release_mesh(&mut self, m: u32) -> Out<()> {
            self.calls.push("release");
            assert_eq!(Some(m), self.mesh);
            Ok(())
        }
        fn base_element_ctor(&mut self) -> Out<()> {
            Ok(())
        }
        fn base_element_dtor_tail(&mut self) -> Out<()> {
            Ok(())
        }
        fn base_object_ctor(&mut self) -> Out<()> {
            Ok(())
        }
    }
    #[test]
    fn load_image_tail_order_set_before_release() {
        let mut b = SeqBackend {
            calls: vec![],
            mesh: Some(7),
        };
        assert_eq!(emitor_load_image_tail(&mut b).unwrap(), Some(7));
        assert_eq!(b.calls, ["base", "load", "set", "release"]);
        let mut n = SeqBackend {
            calls: vec![],
            mesh: None,
        };
        assert_eq!(emitor_load_image_tail(&mut n).unwrap(), None);
        assert_eq!(n.calls, ["base", "load", "set"]);
    }
    #[test]
    fn tick_order_dead_swap_moves_last_into_place() {
        let mut slots = vec![10u32, 20, 30];
        let (r, n) = part_element_dtor_remove_index(3, &slots, 10);
        assert_eq!(
            (r, n),
            (ElementRemove::RemovedShifted { moved_from_last: 2 }, 2)
        );
        slots[0] = *slots.last().unwrap();
        slots.pop();
        assert_eq!(slots, [30, 20]);
        // Removing the last slot itself moves nothing.
        let (r, n) = part_element_dtor_remove_index(3, &[10, 20, 30], 30);
        assert_eq!((r, n), (ElementRemove::RemovedLast, 2));
    }
    #[test]
    fn kill_residue_zeroes_count_keeps_slots() {
        let count = 3u32;
        let (r, n) = part_element_dtor_remove_index(count, &[1, 2, 3], 9);
        assert_eq!((r, n), (ElementRemove::Absent, 3));
        let (_, z) = part_element_dtor_remove_index(1, &[5], 5);
        assert_eq!(z, 0);
    }
    #[test]
    fn duplicate_equality_gated_copies() {
        let e = part_element_ctor_defaults().unwrap();
        assert_eq!(
            part_element_duplicate_fields(0, 1, PART_ELEMENT_FOURCC, &e).unwrap(),
            Some(e.clone())
        );
        assert_eq!(
            part_element_duplicate_fields(0, 1, 0x42545250, &e).unwrap(),
            None
        );
        assert_eq!(
            part_element_duplicate_fields(-1, 1, PART_ELEMENT_FOURCC, &e),
            Err(-1)
        );
        let b = part_base_ctor_defaults().unwrap();
        assert_eq!(
            part_base_duplicate_fields(0, 1, 0x42545250, &b).unwrap(),
            Some(b.clone())
        );
        assert_eq!(
            part_base_duplicate_fields(0, 2, 0x42545250, &b).unwrap(),
            None
        );
        assert!(part_element_duplicate_fields(
            0,
            1,
            PART_ELEMENT_FOURCC,
            &PartElementFields {
                dir: [f32::NAN, 0., 0.],
                ..e
            }
        )
        .is_err());
    }

    struct KillLog {
        events: Vec<(&'static str, u32)>,
    }
    impl EmitorKillBackend for KillLog {
        fn clear_emitor(&mut self, element_id: u32) -> Out<()> {
            self.events.push(("clear_emitor", element_id));
            Ok(())
        }
        fn unlink_element(&mut self, element_id: u32) -> Out<()> {
            self.events.push(("unlink", element_id));
            Ok(())
        }
        fn release_element(&mut self, element_id: u32) -> Out<()> {
            self.events.push(("release", element_id));
            Ok(())
        }
    }

    #[test]
    fn emitor_kill_elements_0x3f910_detaches_unlinks_releases_and_resets_count() {
        let mut elements = Vec::with_capacity(8);
        elements.extend_from_slice(&[11, 22, 33]);
        let cap_before = elements.capacity();
        let mut log = KillLog { events: Vec::new() };

        let killed = emitor_kill_elements(&mut elements, &mut log).unwrap();
        assert_eq!(killed, 3);
        assert!(elements.is_empty());
        assert_eq!(elements.capacity(), cap_before);
        assert_eq!(
            log.events,
            vec![
                ("clear_emitor", 11),
                ("unlink", 11),
                ("release", 11),
                ("clear_emitor", 22),
                ("unlink", 22),
                ("release", 22),
                ("clear_emitor", 33),
                ("unlink", 33),
                ("release", 33),
            ]
        );
    }

    #[test]
    fn emitor_tick_elements_0x3f960_matches_swap_remove_and_i_lt_2_quirk() {
        // Case 1: 4 elements, first dies -> swap moves last (40) into slot 0;
        // remaining is 3 (>= 2), so decrements to 2, ticks 40 then 20, stops.
        let mut elements = vec![10, 20, 30, 40];
        let mut ticked_ids = Vec::new();
        let n = emitor_tick_elements(&mut elements, 16, |id, _t, slots| {
            ticked_ids.push(id);
            if id == 10 {
                let (rem, _) = part_element_dtor_remove_index(slots.len() as u32, slots, id);
                if let ElementRemove::RemovedShifted { moved_from_last } = rem {
                    let pos = slots.iter().position(|&x| x == id).unwrap();
                    slots[pos] = slots[moved_from_last];
                    slots.pop();
                }
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(n, 3);
        assert_eq!(ticked_ids, vec![10, 40, 20]);
        assert_eq!(elements, vec![40, 20, 30]);

        // Case 2: 2 elements, first dies -> remaining is 1 (< 2), breaks immediately!
        let mut pair = vec![1, 2];
        let mut ticked_pair = Vec::new();
        let n2 = emitor_tick_elements(&mut pair, 16, |id, _t, slots| {
            ticked_pair.push(id);
            if id == 1 {
                slots.swap_remove(0);
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(n2, 1);
        assert_eq!(ticked_pair, vec![1]);
        assert_eq!(pair, vec![2]);
    }

    struct SetOnLog {
        calls: Vec<(u32, bool)>,
    }
    impl EmitorSetOnBackend for SetOnLog {
        fn set_element_on(&mut self, element_id: u32, on: bool) -> Out<()> {
            self.calls.push((element_id, on));
            Ok(())
        }
    }

    #[test]
    fn emitor_set_elements_on_0x3f9b0_broadcasts_flag_to_all_elements() {
        let mut log = SetOnLog { calls: Vec::new() };
        let count = emitor_set_elements_on(&[5, 6, 7], false, &mut log).unwrap();
        assert_eq!(count, 3);
        assert_eq!(log.calls, vec![(5, false), (6, false), (7, false)]);
    }

    struct TickTestBackend {
        rands: Vec<f32>,
        rand_cursor: usize,
        events: Vec<String>,
    }
    impl TickTestBackend {
        fn new(rands: Vec<f32>) -> Self {
            Self {
                rands,
                rand_cursor: 0,
                events: Vec::new(),
            }
        }
    }
    impl PartElementTickBackend for TickTestBackend {
        fn next_rand_float(&mut self) -> Out<f32> {
            let v = self.rands.get(self.rand_cursor).copied().unwrap_or(0.5);
            self.rand_cursor += 1;
            Ok(v)
        }
        fn delete_from_scene_tick_list(&mut self, element_id: u32) -> Out<()> {
            self.events.push(format!("del_tick:{element_id}"));
            Ok(())
        }
        fn unlink(&mut self, element_id: u32) -> Out<()> {
            self.events.push(format!("unlink:{element_id}"));
            Ok(())
        }
        fn remove_from_emitor(&mut self, emitor_id: u32, element_id: u32) -> Out<()> {
            self.events
                .push(format!("rem_emit:{emitor_id}:{element_id}"));
            Ok(())
        }
        fn delete_from_owner(&mut self, element_id: u32) -> Out<()> {
            self.events.push(format!("del_owner:{element_id}"));
            Ok(())
        }
        fn update_frame(&mut self, element_id: u32) -> Out<()> {
            self.events.push(format!("update:{element_id}"));
            Ok(())
        }
    }

    #[test]
    fn part_element_tick_0x3fe40_integrates_substeps_fade_color_scale_and_expiry() {
        assert_eq!(part_tick_step(25).unwrap(), 10);
        assert_eq!(part_tick_step(7).unwrap(), 7);

        let mut el = PartElementRuntime::new(7, Some(3));
        el.fields.life = 100;
        el.fields.life_max = 100;
        el.fields.dir_start = [0.0, 1.0, 0.0];
        el.fields.dir_end = [0.0, 1.0, 0.0];
        el.fields.dir_prev = [0.0, 1.0, 0.0];
        el.fields.dir = [0.0, 1.0, 0.0];
        el.fields.speed_start = 10.0;
        el.fields.speed_end = 20.0;
        el.fields.grow = 0.01;
        el.fields.color_start = [1.0, 0.0, 0.0];
        el.fields.color_end = [0.0, 1.0, 0.0];
        el.color = [1.0, 0.0, 0.0];
        el.fade_in = 50;
        el.fade_out = 20;
        el.rot_speed = 0.02;

        let mut backend = TickTestBackend::new(vec![]);
        // Inactive element does nothing.
        el.frame_flags &= !FRMFLAGS_ON;
        assert_eq!(
            part_element_tick(&mut el, 25, &mut backend).unwrap(),
            PartElementTickOutcome::Inactive
        );
        assert_eq!(el.fields.age, 0);

        // Active tick of 25 ms executes 3 substeps (10, 10, 5).
        el.frame_flags |= FRMFLAGS_ON;
        assert_eq!(
            part_element_tick(&mut el, 25, &mut backend).unwrap(),
            PartElementTickOutcome::Ticked { substeps: 3 }
        );
        assert_eq!(el.fields.age, 25);
        // Transparency ramps in: age=25 / fade_in=50 -> 0.5.
        assert!((el.fields.transparency - 0.5).abs() < 1e-6);
        // Speed interpolated at age=25/100: 10 + 0.25 * 10 = 12.5.
        assert!((el.fields.speed - 12.5).abs() < 1e-6);
        // Color interpolated at 25/100: [0.75, 0.25, 0.0].
        assert!((el.color[0] - 0.75).abs() < 1e-6);
        assert!((el.color[1] - 0.25).abs() < 1e-6);
        assert_ne!(el.vis_flags & VISF_COLOR_CHANGED, 0);
        // Scale grew by (1.1 * 1.1 * 1.05) = 1.2705.
        assert!((el.scale[0] - 1.2705).abs() < 1e-5);
        // Moved upward along +Y: 25ms * 0.001 * 12.5 = 0.3125.
        assert!((el.pos[1] - 0.3125).abs() < 1e-5);
        assert_eq!(backend.events, vec!["update:7"]);

        // Expiry at age >= life invokes exact native teardown order.
        backend.events.clear();
        assert_eq!(
            part_element_tick(&mut el, 75, &mut backend).unwrap(),
            PartElementTickOutcome::Expired
        );
        assert_eq!(el.emitor_id, None);
        assert_eq!(
            backend.events,
            vec!["del_tick:7", "unlink:7", "rem_emit:3:7", "del_owner:7"]
        );
    }

    #[test]
    fn part_base_add_fgroups_0x40820_bakes_color_transforms_swtl_queues_and_proxies() {
        let mesh = PartMeshData {
            u_ofs: 0.25,
            v_ofs: 0.5,
            levels: vec![PartMeshLevel {
                lod_dist: 100.0,
                vertices: vec![
                    PartBaseVertex {
                        pos: [-0.5, -0.5, 0.0],
                        uv: [0.0, 1.0],
                    },
                    PartBaseVertex {
                        pos: [0.5, 0.5, 0.0],
                        uv: [1.0, 0.0],
                    },
                ],
                fgroups: vec![PartFaceGroupDesc {
                    fg_id: 10,
                    mat_flags: MATF_TEXTURE,
                    texture_uid: Some(0x123),
                }],
            }],
        };

        let mut base = part_base_ctor_defaults().unwrap();
        base.color = [1.0, 0.5, 0.25];
        base.billboard = true;
        base.part_flags = PARTF_OPAQUE;
        base.sector = Some(SectorKey(FrameKey(4)));

        let mut ctx = PartBaseAddContext {
            vis_id: 77,
            base,
            vis_flags: VISF_COLOR_CHANGED,
            frame_flags: FRMFLAGS_CLIP,
            fade: 1.0,
            transparency: 1.0,
            sort_dist: 42.0,
            world_scale: 1.0,
            bound_sphere_pos: [0.0, 0.0, 5.0],
            update_count: 1,
            render_number: 2,
            render_matrix: SMatrix::identity(),
            billboard_matrix: None,
            mesh: Some(mesh.clone()),
            lods: Vec::new(),
            cur_lod: 0,
            parent_sector: None,
        };

        // Software T&L without table fog exercises color bake, transform, and fog factor.
        let mut queue = PartAddFgQueue {
            cam_pos: [0.0, 0.0, 0.0],
            hardware_caps: 0,
            fog_start: 0.0,
            fog_end: 10.0,
            ..Default::default()
        };

        let outcome = part_base_add_fgroups(&mut ctx, &mut queue, None).unwrap();
        assert_eq!(
            outcome,
            PartBaseAddFGroupsOutcome::Queued {
                lod_index: 0,
                fgroups_added: 1,
                color_baked: true,
                software_transformed: true,
                fog_processed: true,
            }
        );
        // dist_2 = 25 <= lod_dist * 0.5 = 50 -> fade clamped to 1.0 -> opaque!
        assert_eq!(queue.num_opaque, 1);
        assert_eq!(queue.num_transparent, 0);
        assert_eq!(queue.fgroups.len(), 1);
        assert_eq!(queue.fgroups[0].vis_id, 77);
        assert_eq!(queue.fgroups[0].sort_value, 0x123);
        assert_eq!(queue.fgroups[0].sector, Some(SectorKey(FrameKey(4))));
        assert!(queue.fgroups[0].clip);
        assert!(ctx.billboard_matrix.is_some());
        assert_eq!(ctx.vis_flags & VISF_COLOR_CHANGED, 0);

        // Proxy visual copies part_flags, delegates to target, and rewrites vis_id.
        let mut proxy = ctx.clone();
        proxy.vis_id = 999;
        proxy.vis_flags = VISF_PROXY;
        proxy.base.part_flags = 0;
        ctx.transparency = 0.5; // transparent path now!
        let proxy_out = part_base_add_fgroups(&mut proxy, &mut queue, Some(&mut ctx)).unwrap();
        assert_eq!(
            proxy_out,
            PartBaseAddFGroupsOutcome::Proxied {
                fgroups_rewritten: 1,
                billboard_updated: true,
            }
        );
        assert_eq!(proxy.base.part_flags, PARTF_OPAQUE);
        assert_eq!(queue.num_transparent, 1);
        assert_eq!(queue.fgroups[1].vis_id, 999);
        assert_eq!(queue.fgroups[1].sort_value, 42 | PRIM_SORT_ALPHA);
    }

    #[test]
    fn particle_hlp_ctor_pins_grow_and_empty_queues() {
        // LS3DF RVA 0x659d0 `PARTICLE_HLP_STRUCT::ctor`
        // (mafia-re ls3df/I3D/I3D.h:4728, working name).
        let queue = ParticleHlpQueue::new();
        assert_eq!(queue.visuals_grow, 0x2000);
        assert!(queue.visuals.is_empty());
        assert!(queue.sort.is_empty());
        assert_eq!(queue.unknown_1c, 0);
        assert_eq!(std::mem::size_of::<ParticleHlpEntry>(), 8);
        let mut queued = ParticleHlpQueue::new();
        queued.visuals.push(ParticleHlpEntry([3, 9]));
        queued.sort.push(1);
        queued.clear_queue();
        assert!(queued.visuals.is_empty() && queued.sort.is_empty());
        assert_eq!(queued.visuals_grow, 0x2000);
    }
}

#[cfg(test)]
mod part_base_sector_rva_tests {
    use super::*;
    use crate::frame_transform::FrameKey;
    use crate::scene_ownership::SectorKey;

    #[test]
    fn part_base_set_sector_rva_0x417d0_stores_pointer_verbatim() {
        let mut base = part_base_ctor_defaults().unwrap();
        assert_eq!(base.part_base_get_sector(), None);
        let sector = SectorKey(FrameKey(7));
        base.part_base_set_sector(Some(sector));
        assert_eq!(base.part_base_get_sector(), Some(sector));
        base.part_base_set_sector(None);
        assert_eq!(base.part_base_get_sector(), None);
    }

    #[test]
    fn part_base_get_sector_rva_0x417f0_returns_stored_word() {
        let mut base = part_base_ctor_defaults().unwrap();
        let first = SectorKey(FrameKey(3));
        let second = SectorKey(FrameKey(9));
        base.part_base_set_sector(Some(first));
        assert_eq!(base.part_base_get_sector(), Some(first));
        base.part_base_set_sector(Some(second));
        assert_eq!(base.part_base_get_sector(), Some(second));
    }
}
