//! Scene-owned portal and occluder visibility feeding the renderer's frame lists.
//! Reference LS3DF entries 0x45700/0x437f0/0x41df0/0x43000, SHA256
//! e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6.
//! This is a finite normal-or-zero PC24 source reconstruction, not an original
//! runtime comparison. Unsupported geometry/numerics return errors, never culls.
use crate::frame_camera::CameraKey;
use crate::frame_sector::{math, SectorError};
use crate::frame_transform::{FrameKey, FrameKind};
use crate::mesh_bounds::MeshBoundVolume;
use crate::model_loading::{ModelArena, ModelError};
use crate::native_transform::SMatrix;
use crate::scene_ownership::{SceneKey, SectorKey};
#[path = "scene_visibility_math.rs"]
pub(crate) mod arithmetic;

#[derive(Clone, Copy, Debug)]
pub struct SceneVisibilityOptions {
    pub viewport: [u32; 2],
    /// Supplied by the actual render caller; no parallel driver counter.
    pub render_number: u32,
    pub use_occlusion: bool,
}
#[derive(Debug)]
pub struct SceneVisibility {
    pub camera: CameraKey,
    pub camera_sector: SectorKey,
    pub backdrop: Vec<FrameKey>,
    pub main: Vec<FrameKey>,
    pub near: Vec<FrameKey>,
    pub visible_sectors: Vec<SectorKey>,
    pub portals_passed: usize,
    pub occluders_active: usize,
    pub visuals_occluded: usize,
}
#[derive(Clone, Debug, PartialEq)]
pub enum SceneVisibilityError {
    Model(ModelError),
    NoActiveCamera(SceneKey),
    CameraSceneMismatch,
    CameraData(&'static str),
    InvalidViewport,
    InvalidRing,
    Allocation,
    Unsupported(&'static str),
}
impl From<ModelError> for SceneVisibilityError {
    fn from(e: ModelError) -> Self {
        Self::Model(e)
    }
}
impl From<SectorError> for SceneVisibilityError {
    fn from(e: SectorError) -> Self {
        Self::Model(e.into())
    }
}
impl From<crate::frame_transform::FrameError> for SceneVisibilityError {
    fn from(e: crate::frame_transform::FrameError) -> Self {
        Self::Model(e.into())
    }
}
impl From<crate::frame_occluder::OccluderError> for SceneVisibilityError {
    fn from(e: crate::frame_occluder::OccluderError) -> Self {
        Self::Model(e.into())
    }
}
pub(crate) type Result<T> = std::result::Result<T, SceneVisibilityError>;
pub(crate) type Plane = [f32; 4];
pub(crate) const ON: u32 = 1;
pub(crate) const IN_VIEW: u32 = 0x10000;
pub(crate) const CLIP: u32 = 0x200000;
const NO_CULL: u32 = 0x08000000;
pub(crate) const VISIBLE: u32 = 1;
pub(crate) const CULLED: u32 = 0x10;
pub(crate) const IN_WALK: u32 = 2;

pub(crate) fn number(v: f32) -> Result<f32> {
    if v.is_finite() && !v.is_subnormal() {
        Ok(v)
    } else {
        Err(SceneVisibilityError::Unsupported(
            "visibility numeric exponent",
        ))
    }
}
fn ordered_distance(p: Plane, v: [f32; 3], order: [usize; 3]) -> Result<f32> {
    Ok(math::add(
        math::add(
            math::add(
                math::mul(p[order[0]], v[order[0]])?,
                math::mul(p[order[1]], v[order[1]])?,
            )?,
            math::mul(p[order[2]], v[order[2]])?,
        )?,
        p[3],
    )?)
}
/// Raw CTP sphere tests and ProcessOccluders sum Z,Y,X before adding d.
pub(crate) fn distance_zyx(p: Plane, v: [f32; 3]) -> Result<f32> {
    ordered_distance(p, v, [2, 1, 0])
}
/// Raw ParsePortalsInSector backfaces and outgoing TestVertList side tests.
pub(crate) fn distance_yzx(p: Plane, v: [f32; 3]) -> Result<f32> {
    ordered_distance(p, v, [1, 2, 0])
}
pub(crate) fn distance_xyz(p: Plane, v: [f32; 3]) -> Result<f32> {
    ordered_distance(p, v, [0, 1, 2])
}
pub(crate) fn distance_zxy(p: Plane, v: [f32; 3]) -> Result<f32> {
    ordered_distance(p, v, [2, 0, 1])
}

/// The native inline box test starts with d+X+Y+Z, then updates its running
/// value with corner deltas. Recomputing eight dots changes cancellation.
fn box_reaches_plane(bbox: [[f32; 3]; 2], p: Plane) -> Result<bool> {
    let x = math::mul(p[0], bbox[0][0])?;
    let y = math::mul(p[1], bbox[0][1])?;
    let z = math::mul(p[2], bbox[0][2])?;
    let mut t = math::add(math::add(math::add(p[3], x)?, y)?, z)?;
    if t >= 0. {
        return Ok(true);
    }
    let dz = math::sub(math::mul(p[2], bbox[1][2])?, z)?;
    t = math::add(t, dz)?;
    if t >= 0. {
        return Ok(true);
    }
    let dy = math::sub(math::mul(p[1], bbox[1][1])?, y)?;
    t = math::add(t, dy)?;
    if t >= 0. {
        return Ok(true);
    }
    t = math::sub(t, dz)?;
    if t >= 0. {
        return Ok(true);
    }
    let dx = math::sub(math::mul(p[0], bbox[1][0])?, x)?;
    t = math::add(t, dx)?;
    if t >= 0. {
        return Ok(true);
    }
    t = math::add(t, dz)?;
    if t >= 0. {
        return Ok(true);
    }
    t = math::sub(t, dy)?;
    if t >= 0. {
        return Ok(true);
    }
    Ok(math::sub(t, dz)? >= 0.)
}
pub(crate) fn vector_sub(a: [f32; 3], b: [f32; 3]) -> Result<[f32; 3]> {
    Ok([
        math::sub(a[0], b[0])?,
        math::sub(a[1], b[1])?,
        math::sub(a[2], b[2])?,
    ])
}
pub(crate) fn append<T>(items: &mut Vec<T>, item: T) -> Result<()> {
    items
        .try_reserve(1)
        .map_err(|_| SceneVisibilityError::Allocation)?;
    items.push(item);
    Ok(())
}
#[derive(Clone, Copy)]
pub(crate) struct CameraView {
    pub position: [f32; 3],
    pub inverse: SMatrix,
    pub projection: SMatrix,
    pub planes: [Plane; 5],
    pub near: f32,
    pub far: f32,
    pub near_xy: [f32; 2],
    pub fov_correction_2: f32,
}
impl CameraView {
    fn read(arena: &ModelArena, camera: CameraKey, scene: SceneKey, region: usize) -> Result<Self> {
        let cam = arena.camera(camera)?;
        let f = |at| {
            cam.scalar(at)
                .ok_or(SceneVisibilityError::CameraData("camera scalar"))
        };
        let matrix = |at| {
            cam.matrix(at)
                .ok_or(SceneVisibilityError::CameraData("camera matrix"))
        };
        let inverse = matrix(if region == 1 { 0x2a4 } else { 0x224 })?;
        let position = if region == 1 {
            [0.; 3]
        } else {
            // camera_update has already produced the canonical world cache.
            // GetWorldPos reads that cache; an inverse-view round trip can
            // change its translation bits for a rotated camera.
            arena.state(camera.frame())?.world.elements[12..15]
                .try_into()
                .unwrap()
        };
        let mut planes = [[0.; 4]; 5];
        for (i, p) in planes.iter_mut().enumerate() {
            for (j, n) in p[..3].iter_mut().enumerate() {
                *n = f(0x404 + region * 80 + i * 12 + j * 4)?;
            }
            p[3] = f(0x404 + region * 80 + 60 + i * 4)?;
        }
        let correction = number(crate::native_precision::div(
            f32::from_bits(0x3fc90fdb),
            f(0x140)?,
        ))?;
        let (near, far) = if region == 1 {
            let r = arena.scene_backdrop_range(scene)?;
            (r[0], r[1])
        } else if region == 2 {
            (f(0x150)?, f(0x154)?)
        } else {
            (f(0x144)?, f(0x148)?)
        };
        Ok(Self {
            position,
            inverse,
            projection: matrix(if region == 1 {
                0x324
            } else if region == 2 {
                0x3a4
            } else {
                0x1e4
            })?,
            planes,
            near,
            far,
            near_xy: [
                f(if region == 2 { 0x3ec } else { 0x3e4 })?,
                f(if region == 2 { 0x3f0 } else { 0x3e8 })?,
            ],
            fov_correction_2: math::mul(correction, correction)?,
        })
    }
    pub fn portal_planes(&self, clip: [[f32; 2]; 2]) -> Result<[Plane; 5]> {
        let x = math::mul(self.near_xy[0], 100.)?;
        let y = math::mul(self.near_xy[1], 100.)?;
        let z = math::mul(self.near, 100.)?;
        let mut corners = [[0.; 3]; 4];
        for (i, xy) in [
            [clip[0][0], clip[1][1]],
            clip[0],
            clip[1],
            [clip[1][0], clip[0][1]],
        ]
        .into_iter()
        .enumerate()
        {
            for axis in 0..3 {
                let m = self.inverse.elements;
                let center = math::add(math::mul(m[8 + axis], z)?, m[12 + axis])?;
                let a = math::mul(m[axis], x)?;
                let b = math::mul(m[4 + axis], y)?;
                corners[i][axis] = math::add(
                    math::add(center, math::mul(xy[1], b)?)?,
                    math::mul(xy[0], a)?,
                )?;
            }
        }
        Ok([
            self.planes[0],
            math::plane(self.position, corners[0], corners[1])?,
            math::plane(self.position, corners[3], corners[2])?,
            math::plane(self.position, corners[2], corners[0])?,
            math::plane(self.position, corners[1], corners[3])?,
        ])
    }
}

/// PC RVA 0x4e550 predicate core (contract: LAB_1004e550, no Ghidra body;
/// mafia-re I3d_scene.cpp:1629-1658 + byte-decoded null/type/flag probes +
/// x87 frustum math). Inputs are caller-resolved: sphere = visual world
/// bound for FRAME_VISUAL else HR bound W (after UpdateHRBoundVolW when
/// HR_BOUND_W_VALID is clear); frustum = camera frustums[0] with ncp/fcp.
/// Null frame/cam map to Ok(false) at the caller. Arithmetic order is native
/// (X,Y,Z then +d); rounding follows this module's PC24 policy, not host
/// f64. Non-finite/subnormal inputs are Unsupported, never visibility.
#[derive(Clone, Copy, Debug)]
pub struct SceneTestFrustum {
    pub normals: [[f32; 3]; 5],
    pub d: [f32; 5],
    pub ncp: f32,
    pub fcp: f32,
}
pub fn test_visibility_sphere(
    center: [f32; 3],
    radius: f32,
    frustum: &SceneTestFrustum,
) -> Result<bool> {
    let radius = number(radius)?;
    let mut p = [0f32; 3];
    for (slot, value) in p.iter_mut().zip(center) {
        *slot = number(value)?;
    }
    let plane = |index: usize| -> Result<f32> {
        Ok(math::add(
            math::add(
                math::add(
                    math::mul(number(frustum.normals[index][0])?, p[0])?,
                    math::mul(number(frustum.normals[index][1])?, p[1])?,
                )?,
                math::mul(number(frustum.normals[index][2])?, p[2])?,
            )?,
            number(frustum.d[index])?,
        )?)
    };
    let d = plane(0)?;
    if math::add(d, radius)? < number(frustum.ncp)? {
        return Ok(false);
    }
    if math::sub(d, radius)? > number(frustum.fcp)? {
        return Ok(false);
    }
    let neg_r = number(-radius)?;
    for index in 1..5 {
        if plane(index)? < neg_r {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Native sector projection flags (`I3d_sector.h:84, 86`).
pub const SCTF_BACKDROP: u32 = 0x1000;
pub const SCTF_NEAR: u32 = 0x4000;

const CTP_MAX_DEPTH: usize = 64;

/// Occluder entry attached to a sector for `CTP_EnumProcFirst`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CtpOccluder {
    pub center: [f32; 3],
    pub radius: f32,
    pub dist: f32,
    pub flags: u32,
}

/// Frame node walked by [`ctp_enum_proc_first`] and [`cull_thru_portal`].
#[derive(Clone, Debug, PartialEq)]
pub struct CtpFrameNode {
    pub is_visual: bool,
    pub is_sector: bool,
    pub flags: u32,
    pub bounds: MeshBoundVolume,
    pub sort_dist: f32,
    pub render_number: u32,
    pub children: Vec<usize>,
    pub occluders: Vec<CtpOccluder>,
}

/// Frustum and pass globals for [`ctp_enum_proc_first`] (`CTP_VFnormals`/`CTP_VFds`,
/// `CTP_Near`/`CTP_Far`, `CTP_pPortalW`, `RenderNumber`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CtpFrustumState {
    pub planes: [Plane; 5],
    pub near: f32,
    pub far: f32,
    pub thru_portal: bool,
    pub render_number: u32,
    pub camera_planes: [Plane; 5],
    pub camera_near: f32,
    pub camera_far: f32,
}

fn ctp_enum_proc_first_inner(
    root: usize,
    depth: usize,
    nodes: &mut [CtpFrameNode],
    state: &CtpFrustumState,
    visible_visuals: &mut Vec<usize>,
) -> Result<()> {
    if depth >= CTP_MAX_DEPTH || root >= nodes.len() {
        return Ok(());
    }
    let children = nodes[root].children.clone();
    for frm in children {
        if frm >= nodes.len() {
            continue;
        }
        nodes[frm].flags &= !(CLIP | IN_VIEW);
        let flags = nodes[frm].flags;
        if flags & NO_CULL != 0 || flags & ON == 0 {
            continue;
        }
        let bounds = nodes[frm].bounds;
        let r = number(bounds.radius)?;
        for value in bounds
            .center
            .into_iter()
            .chain(bounds.bbox.into_iter().flatten())
        {
            number(value)?;
        }
        let d = distance_zyx(state.planes[0], bounds.center)?;
        if nodes[frm].is_visual {
            let f = math::add(d, 10000.0)?;
            nodes[frm].sort_dist = if f < 0.0 { 0.0 } else { math::mul(f, 1000.0)? };
        }
        if math::add(d, r)? < state.near {
            continue;
        }
        if math::sub(d, state.near)? <= r {
            nodes[frm].flags |= CLIP;
        }
        if math::sub(d, r)? > state.far {
            continue;
        }
        if math::sub(state.far, d)? <= r {
            nodes[frm].flags |= CLIP;
        }
        if !state.thru_portal {
            let (visible, side_clip) =
                bounds_visible(bounds, &state.planes, state.near, state.far, true)?;
            if !visible {
                continue;
            }
            if side_clip {
                nodes[frm].flags |= CLIP;
            }
            nodes[frm].render_number = state.render_number;
            if nodes[frm].is_visual {
                append(visible_visuals, frm)?;
            }
        } else {
            nodes[frm].flags |= IN_VIEW;
        }
        if !nodes[frm].children.is_empty() {
            ctp_enum_proc_first_inner(frm, depth + 1, nodes, state, visible_visuals)?;
        }
    }
    if nodes[root].is_sector {
        for occluder in &mut nodes[root].occluders {
            let radius = number(occluder.radius)?;
            for coord in occluder.center {
                number(coord)?;
            }
            let dist = distance_zyx(state.camera_planes[0], occluder.center)?;
            occluder.dist = dist;
            if math::add(dist, radius)? > state.camera_near
                && math::sub(dist, radius)? < state.camera_far
            {
                let neg_r = number(-radius)?;
                let mut inside = true;
                for &plane in &state.camera_planes[1..5] {
                    if distance_zyx(plane, occluder.center)? <= neg_r {
                        inside = false;
                        break;
                    }
                }
                if inside {
                    occluder.flags |= IN_VIEW;
                }
            }
        }
    }
    Ok(())
}

/// LS3DF RVA 0x41df0, VA 0x10041df0. `CTP_EnumProcFirst` (mafia-re pin
/// 113b5b6 `ls3df/I3D/frames/I3d_portal.cpp:210-737`; LS3DF11 RVA 0x3fe70).
/// Clears `FRMFLAGS_CLIP | FRMFLAGS_IN_VIEW` on each child, skips `NO_CULL` or
/// disabled frames, computes `sort_dist = max(0, (d + 10000) * 1000)` on
/// visuals, tests near/far depth and (when not culling through a portal) the
/// four side planes plus 8-corner AABB refinement, stamps `render_number`,
/// queues visible visuals, recurses into children, and tests sector occluders
/// against the camera frustum.
pub fn ctp_enum_proc_first(
    root: usize,
    nodes: &mut [CtpFrameNode],
    state: &CtpFrustumState,
    visible_visuals: &mut Vec<usize>,
) -> Result<()> {
    number(state.near)?;
    number(state.far)?;
    number(state.camera_near)?;
    number(state.camera_far)?;
    for plane in state.planes.iter().chain(state.camera_planes.iter()) {
        for value in *plane {
            number(value)?;
        }
    }
    ctp_enum_proc_first_inner(root, 0, nodes, state, visible_visuals)
}

fn ctp_enum_proc_portal_inner(
    root: usize,
    depth: usize,
    nodes: &mut [CtpFrameNode],
    planes: &[Plane; 5],
    near: f32,
    far: f32,
    render_number: u32,
    visible_visuals: &mut Vec<usize>,
) -> Result<()> {
    if depth >= CTP_MAX_DEPTH || root >= nodes.len() {
        return Ok(());
    }
    let children = nodes[root].children.clone();
    for frm in children {
        if frm >= nodes.len() {
            continue;
        }
        if nodes[frm].render_number != render_number {
            if nodes[frm].flags & IN_VIEW == 0 {
                continue;
            }
            let bounds = nodes[frm].bounds;
            let (visible, side_clip) = bounds_visible(bounds, planes, near, far, true)?;
            if !visible {
                continue;
            }
            if side_clip {
                nodes[frm].flags |= CLIP;
            }
            nodes[frm].render_number = render_number;
            if nodes[frm].is_visual {
                append(visible_visuals, frm)?;
            }
        }
        if !nodes[frm].children.is_empty() {
            ctp_enum_proc_portal_inner(
                frm,
                depth + 1,
                nodes,
                planes,
                near,
                far,
                render_number,
                visible_visuals,
            )?;
        }
    }
    Ok(())
}

/// Camera inputs to [`cull_thru_portal`] (`CullThruPortal`, RVA `0x437f0`).
#[derive(Clone, Copy, Debug)]
pub struct CtpCameraInput {
    pub view_inv: SMatrix,
    pub backdrop_view_inv: SMatrix,
    pub world_pos: [f32; 3],
    pub ncp_x: f32,
    pub ncp_y: f32,
    pub ncp: f32,
    pub fcp: f32,
    pub near_ncp: f32,
    pub near_fcp: f32,
    pub backdrop_ncp: f32,
    pub backdrop_fcp: f32,
    pub view_plane0: Plane,
    pub near_plane0: Plane,
    pub backdrop_plane0: Plane,
    pub screen_size: [u32; 2],
}

/// Output produced by [`cull_thru_portal`].
#[derive(Clone, Debug, PartialEq)]
pub struct CtpCullOutcome {
    pub planes: [Plane; 5],
    pub near: f32,
    pub far: f32,
    pub partly_off_portal: bool,
    pub visible_visuals: Vec<usize>,
}

fn build_ctp_planes(
    inv: &SMatrix,
    cpos: [f32; 3],
    plane0: Plane,
    ncp_x: f32,
    ncp_y: f32,
    ncp: f32,
    clip: [[f32; 2]; 2],
) -> Result<[Plane; 5]> {
    let x = math::mul(number(ncp_x)?, 100.0)?;
    let y = math::mul(number(ncp_y)?, 100.0)?;
    let z = math::mul(number(ncp)?, 100.0)?;
    for value in cpos.into_iter().chain(plane0).chain(inv.elements) {
        number(value)?;
    }
    for coord in clip.into_iter().flatten() {
        number(coord)?;
    }
    let m = inv.elements;
    let mut corners = [[0.0f32; 3]; 4];
    for (i, xy) in [
        [clip[0][0], clip[1][1]], // v0 = (x0, y1)
        [clip[0][0], clip[0][1]], // v1 = (x0, y0)
        [clip[1][0], clip[1][1]], // v2 = (x1, y1)
        [clip[1][0], clip[0][1]], // v3 = (x1, y0)
    ]
    .into_iter()
    .enumerate()
    {
        for axis in 0..3 {
            let center = math::add(math::mul(m[8 + axis], z)?, m[12 + axis])?;
            let a = math::mul(m[axis], x)?;
            let b = math::mul(m[4 + axis], y)?;
            corners[i][axis] = math::add(
                math::add(center, math::mul(xy[1], b)?)?,
                math::mul(xy[0], a)?,
            )?;
        }
    }
    Ok([
        plane0,
        math::plane(cpos, corners[0], corners[1])?,
        math::plane(cpos, corners[3], corners[2])?,
        math::plane(cpos, corners[2], corners[0])?,
        math::plane(cpos, corners[1], corners[3])?,
    ])
}

/// LS3DF RVA 0x437f0, VA 0x100437f0. `CullThruPortal` (mafia-re pin 113b5b6
/// `ls3df/I3D/frames/I3d_portal.cpp:1238-1357`; LS3DF11 RVA 0x41870).
/// Builds the four side planes through the camera origin and the near-plane
/// corners (full `[-1, 1]` or clipped to `portal_clip`), selects the
/// backdrop/near/view projection plane and depth range, detects sub-10px
/// `CTP_PartlyOffPortal` portals, runs [`ctp_enum_proc_first`] once per sector
/// (`!sector_culled`), and performs the portal-side pass (`CTP_EnumProc`) when
/// culling through a portal.
#[allow(clippy::too_many_arguments)]
pub fn cull_thru_portal(
    root: usize,
    portal_clip: Option<[[f32; 2]; 2]>,
    sector_flags: u32,
    render_number: u32,
    camera: &CtpCameraInput,
    sector_culled: &mut bool,
    nodes: &mut [CtpFrameNode],
) -> Result<CtpCullOutcome> {
    let partly_off_portal = match portal_clip {
        Some([min, max]) => {
            if camera.screen_size[0] == 0 || camera.screen_size[1] == 0 {
                return Err(SceneVisibilityError::InvalidViewport);
            }
            let min_w = 10.0 * (2.0 / (camera.screen_size[0] as f32));
            let min_h = 10.0 * (2.0 / (camera.screen_size[1] as f32));
            (number(max[0])? - number(min[0])?) < min_w
                && (number(max[1])? - number(min[1])?) < min_h
        }
        None => false,
    };
    let inv = if sector_flags == SCTF_BACKDROP {
        &camera.backdrop_view_inv
    } else {
        &camera.view_inv
    };
    let (cpos, plane0, near, far) = match sector_flags {
        SCTF_BACKDROP => (
            [0.0, 0.0, 0.0],
            camera.backdrop_plane0,
            number(camera.backdrop_ncp)?,
            number(camera.backdrop_fcp)?,
        ),
        SCTF_NEAR => (
            camera.world_pos,
            camera.near_plane0,
            number(camera.near_ncp)?,
            number(camera.near_fcp)?,
        ),
        _ => (
            camera.world_pos,
            camera.view_plane0,
            number(camera.ncp)?,
            number(camera.fcp)?,
        ),
    };
    let clip = portal_clip.unwrap_or([[-1.0, -1.0], [1.0, 1.0]]);
    let planes = build_ctp_planes(
        inv,
        cpos,
        plane0,
        camera.ncp_x,
        camera.ncp_y,
        camera.ncp,
        clip,
    )?;
    let camera_planes = build_ctp_planes(
        &camera.view_inv,
        camera.world_pos,
        camera.view_plane0,
        camera.ncp_x,
        camera.ncp_y,
        camera.ncp,
        [[-1.0, -1.0], [1.0, 1.0]],
    )?;

    let mut visible_visuals = Vec::new();
    if !*sector_culled {
        let state = CtpFrustumState {
            planes,
            near,
            far,
            thru_portal: portal_clip.is_some(),
            render_number,
            camera_planes,
            camera_near: number(camera.ncp)?,
            camera_far: number(camera.fcp)?,
        };
        ctp_enum_proc_first(root, nodes, &state, &mut visible_visuals)?;
        *sector_culled = true;
    }
    if portal_clip.is_some() {
        ctp_enum_proc_portal_inner(
            root,
            0,
            nodes,
            &planes,
            near,
            far,
            render_number,
            &mut visible_visuals,
        )?;
    }
    Ok(CtpCullOutcome {
        planes,
        near,
        far,
        partly_off_portal,
        visible_visuals,
    })
}

/// Source sphere rejection followed by the eight-corner AABB refinement for
/// spheres crossing side planes. Side sphere equality rejects; box equality
/// survives, including both signed zero representations.
pub(crate) fn bounds_visible(
    bounds: MeshBoundVolume,
    planes: &[Plane; 5],
    near: f32,
    far: f32,
    sides: bool,
) -> Result<(bool, bool)> {
    let r = number(bounds.radius)?;
    for value in bounds
        .center
        .into_iter()
        .chain(bounds.bbox.into_iter().flatten())
    {
        number(value)?;
    }
    let d = distance_zyx(planes[0], bounds.center)?;
    if math::add(d, r)? < near || math::sub(d, r)? > far {
        return Ok((false, false));
    }
    let mut clipped = math::sub(d, near)? <= r || math::sub(far, d)? <= r;
    if sides {
        for &p in &planes[1..] {
            let d = distance_zyx(p, bounds.center)?;
            if d <= -r {
                return Ok((false, false));
            }
            if r > d {
                clipped = true;
                if !box_reaches_plane(bounds.bbox, p)? {
                    return Ok((false, false));
                }
            }
        }
    }
    Ok((true, clipped))
}

impl ModelArena {
    pub fn process_scene_visibility(
        &mut self,
        scene: SceneKey,
        options: SceneVisibilityOptions,
    ) -> Result<SceneVisibility> {
        if options.viewport.contains(&0) {
            return Err(SceneVisibilityError::InvalidViewport);
        }
        let si = self.scene_index(scene)?;
        let camera = self
            .scene_active_camera(scene)?
            .ok_or(SceneVisibilityError::NoActiveCamera(scene))?;
        if self.camera(camera)?.scene != Some(scene) {
            return Err(SceneVisibilityError::CameraSceneMismatch);
        }
        // These are the existing same-arena sector and portal geometry producers.
        let sectors = self.visibility_sector_ring(scene)?;
        for &sector in &sectors {
            self.sector_make_ready(sector)?;
            self.update_frame(sector.frame())?;
        }
        let portals = self.visibility_portal_ring(scene)?;
        for &p in &portals {
            self.update_portal(p)?;
        }
        self.update_portal_interconnection(scene)?;
        crate::occluder_visibility::update_lists(self, scene, &sectors)?;
        self.camera_update(camera)?;
        let camera_sector = self
            .camera(camera)?
            .sector
            .ok_or(SceneVisibilityError::CameraData("camera sector"))?;
        let views = [
            CameraView::read(self, camera, scene, 0)?,
            CameraView::read(self, camera, scene, 1)?,
            CameraView::read(self, camera, scene, 2)?,
        ];
        let special = self.scenes[si].sectors;
        for sector in sectors.iter().copied().chain(special) {
            let i = self.sector_index(sector)?;
            self.sectors[i].sector_flags &= !(VISIBLE | CULLED | 0x80 | IN_WALK);
            self.sectors[i].next_visual = None;
        }
        for &p in &portals {
            let i = self.portal_index(p)?;
            let flags = self.portal_frames[i].flags() & !(8 | 2);
            self.portal_frames[i].put(8, flags);
            self.portal_frames[i].bytes[0x108] = 0;
        }
        let mut output = SceneVisibility {
            camera,
            camera_sector,
            backdrop: Vec::new(),
            main: Vec::new(),
            near: Vec::new(),
            visible_sectors: Vec::new(),
            portals_passed: 0,
            occluders_active: 0,
            visuals_occluded: 0,
        };
        let mut walk = crate::portal_visibility::PortalWalk::new(options, views[0]);
        walk.walk(self, camera_sector, None, None, &mut output)?;
        for (sector, view, pass) in [
            (special[1], views[1], 1),
            (special[2], views[0], 0),
            (special[3], views[2], 2),
        ] {
            self.visibility_cull_sector(sector, None, false, view, options, pass, &mut output)?;
        }
        walk.process_occluders(self, &mut output)?;
        Ok(output)
    }

    // The explicit source CTP context travels together across sector and
    // hierarchy calls; keeping it visible avoids a second mutable scene owner.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn visibility_cull_sector(
        &mut self,
        sector: SectorKey,
        clip: Option<[[f32; 2]; 2]>,
        partly_off: bool,
        view: CameraView,
        options: SceneVisibilityOptions,
        pass: usize,
        output: &mut SceneVisibility,
    ) -> Result<()> {
        let si = self.sector_index(sector)?;
        let first = self.sectors[si].sector_flags & CULLED == 0;
        let planes = if let Some(clip) = clip {
            view.portal_planes(clip)?
        } else {
            view.planes
        };
        if first {
            self.visibility_initialize_children(
                sector.frame(),
                clip.is_some(),
                view,
                &planes,
                options,
                pass,
                output,
            )?;
            self.sectors[si].sector_flags |= CULLED;
        }
        if clip.is_some() {
            self.visibility_cull_children(
                sector.frame(),
                partly_off,
                &planes,
                options,
                pass,
                output,
            )?;
        }
        Ok(())
    }
    /// CTP_EnumProcFirst establishes depth eligibility throughout the hierarchy
    /// before any portal side test. Another portal may expose descendants later
    /// in this same render, even when the first aperture rejects their parent.
    // Mirrors the source first-pass CTP globals plus the owned output list.
    #[allow(clippy::too_many_arguments)]
    fn visibility_initialize_children(
        &mut self,
        root: FrameKey,
        thru_portal: bool,
        view: CameraView,
        planes: &[Plane; 5],
        options: SceneVisibilityOptions,
        pass: usize,
        output: &mut SceneVisibility,
    ) -> Result<()> {
        let mut child = self.links(root)?.child;
        while let Some(frame) = child {
            child = self.links(frame)?.next;
            let state = *self.state(frame)?;
            self.graph.projected_state_mut(frame)?.flags &= !(IN_VIEW | CLIP);
            if state.flags & NO_CULL != 0 || state.flags & ON == 0 {
                continue;
            }
            let bounds = self.hr_bound_volume_w(frame)?;
            // Through a portal the first pass only establishes depth eligibility.
            let (eligible, clip) =
                bounds_visible(bounds, planes, view.near, view.far, !thru_portal)?;
            if !eligible {
                continue;
            }
            if thru_portal {
                self.graph.projected_state_mut(frame)?.flags |= IN_VIEW;
            } else {
                self.visibility_publish(frame, options.render_number, pass, output)?;
            }
            if clip {
                self.graph.projected_state_mut(frame)?.flags |= CLIP;
            }
            self.visibility_initialize_children(
                frame,
                thru_portal,
                view,
                planes,
                options,
                pass,
                output,
            )?;
        }
        Ok(())
    }
    fn visibility_publish(
        &mut self,
        frame: FrameKey,
        render_number: u32,
        pass: usize,
        output: &mut SceneVisibility,
    ) -> Result<()> {
        let state = self.graph.projected_state_mut(frame)?;
        state.render_number = render_number;
        if matches!(
            state.kind,
            FrameKind::Mesh | FrameKind::Singlemesh | FrameKind::Projector
        ) {
            let list = match pass {
                1 => &mut output.backdrop,
                2 => &mut output.near,
                _ => &mut output.main,
            };
            if !list.contains(&frame) {
                append(list, frame)?;
            }
        }
        Ok(())
    }
    /// CTP_EnumProc: side-cull the initialized hierarchy for each aperture.
    /// Already-rendered parents are still walked, allowing disjoint apertures
    /// to contribute different children to one sector's final visual list.
    /// `pub(crate)` minimum: this walk owns the 0x43000 overlay entry, so it
    /// must be nameable outside the module (validator + future callers).
    pub(crate) fn visibility_cull_children(
        &mut self,
        root: FrameKey,
        partly_off: bool,
        planes: &[Plane; 5],
        options: SceneVisibilityOptions,
        pass: usize,
        output: &mut SceneVisibility,
    ) -> Result<()> {
        let mut child = self.links(root)?.child;
        while let Some(frame) = child {
            child = self.links(frame)?.next;
            let state = *self.state(frame)?;
            if state.render_number != options.render_number {
                if state.flags & IN_VIEW == 0 {
                    continue;
                }
                let bounds = self.hr_bound_volume_w(frame)?;
                let (visible, clip) = bounds_visible(bounds, planes, f32::MIN, f32::MAX, true)?;
                if !visible {
                    continue;
                }
                if clip {
                    self.graph.projected_state_mut(frame)?.flags |= CLIP;
                }
                self.visibility_publish(frame, options.render_number, pass, output)?;
            }
            let own_sector = self.state(root)?.kind == FrameKind::Sector
                && self.sector(SectorKey(root))?.sector_flags & 0x100 == 0;
            if !partly_off || own_sector {
                self.visibility_cull_children(frame, partly_off, planes, options, pass, output)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame_portal::PortalKey;
    use crate::scene_resources::SceneScreen;
    use std::sync::Arc;

    struct Screen;
    impl SceneScreen for Screen {
        type Error = ();
        fn screen_sx(&mut self) -> std::result::Result<i32, ()> {
            Ok(800)
        }
        fn screen_sy(&mut self) -> std::result::Result<i32, ()> {
            Ok(600)
        }
    }
    fn options(number: u32) -> SceneVisibilityOptions {
        SceneVisibilityOptions {
            viewport: [800, 600],
            render_number: number,
            use_occlusion: true,
        }
    }
    fn sector(arena: &mut ModelArena, scene: SceneKey, bounds: [[f32; 3]; 2]) -> SectorKey {
        let s = arena.create_sector_frame().unwrap();
        arena.set_frame_bound_volume(s.frame(), bounds).unwrap();
        arena.sector_add_to_scene_ring(s, Some(scene)).unwrap();
        s
    }
    fn portal(arena: &mut ModelArena, s: SectorKey, z: f32, reverse: bool) -> PortalKey {
        let p = arena.create_portal([0; 0x150]).unwrap();
        let mut v = [[-2., -2., z], [-2., 2., z], [2., 2., z], [2., -2., z]];
        if reverse {
            v.reverse();
        }
        let mut bytes = vec![4];
        bytes.extend(4u32.to_le_bytes());
        bytes.extend([0; 24]);
        for v in v {
            for x in v {
                bytes.extend(x.to_le_bytes());
            }
        }
        arena.portal_load_image(p, &bytes).unwrap();
        let pi = arena.portal_index(p).unwrap();
        arena.portal_frames[pi].sector = Some(s);
        let si = arena.sector_index(s).unwrap();
        arena.sectors[si].geometry.portals.push(p);
        arena.update_portal(p).unwrap();
        p
    }
    fn visual(
        arena: &mut ModelArena,
        scene: SceneKey,
        s: SectorKey,
        position: [f32; 3],
        installation: &lhr_assets::Installation,
    ) -> FrameKey {
        let mut source = crate::model_loading::tests::frame(1, None, position);
        source.render_flags = 0;
        source.logic_flags = 0;
        source.lods.push(lhr_assets::Lod {
            distance: 0.,
            uv_only: None,
            vertices: [[-0.5, -0.5, -0.5], [0.5, 0.5, 0.5], [0., 0., 0.]]
                .map(|position| lhr_assets::Vertex {
                    position,
                    normal: [0., 0., 1.],
                    uv: [0.; 2],
                })
                .to_vec(),
            groups: vec![lhr_assets::FaceGroup {
                material: lhr_assets::UNASSIGNED_MATERIAL,
                indices: vec![0, 1, 2],
            }],
        });
        let model = arena.create_model().unwrap();
        arena.scene_add_frame(scene, model.root()).unwrap();
        arena.link_frame(model.root(), Some(s.frame()), 0).unwrap();
        let frames = arena
            .load_parsed_into_model(
                model,
                Arc::new(lhr_assets::Model {
                    materials: vec![],
                    frames: vec![source],
                }),
            )
            .unwrap();
        let key = frames.frames()[0];
        arena
            .load_plain_visual_resources(model, installation)
            .unwrap();
        key
    }
    fn backdrop_submission_fixture() -> (
        crate::scene_render::CanonicalSceneSnapshot,
        crate::scene_render::CanonicalSceneSnapshot,
    ) {
        crate::native_precision::Pc24PrecisionState::default().run(|| {
            let dir = std::env::temp_dir().join(format!(
                "lhr-backdrop-gate-{}-{}",
                std::process::id(),
                crate::frame_lookup::incarnation()
            ));
            std::fs::create_dir(&dir).unwrap();
            let installation = lhr_assets::Installation::open(&dir).unwrap();
            let mut arena = ModelArena::default();
            let scene = arena.construct_scene_owner_prefix().unwrap();
            let [primary, backdrop, _, _] = arena.scene(scene).unwrap().sectors;
            let interior = sector(&mut arena, scene, [[-10., -10., -5.], [10., 10., 5.]]);
            let mut source = crate::model_loading::tests::frame(1, None, [0., 0., 10.]);
            source.render_flags = 0;
            source.logic_flags = 0;
            source.lods.push(lhr_assets::Lod {
                distance: 0.,
                uv_only: None,
                vertices: [[-1., -1., 0.], [0., 1., 0.], [1., -1., 0.]]
                    .map(|position| lhr_assets::Vertex {
                        position,
                        normal: [0., 0., -1.],
                        uv: [0.; 2],
                    })
                    .to_vec(),
                groups: vec![lhr_assets::FaceGroup {
                    material: lhr_assets::UNASSIGNED_MATERIAL,
                    indices: vec![0, 1, 2],
                }],
            });
            let model = arena.create_model().unwrap();
            arena.scene_add_frame(scene, model.root()).unwrap();
            arena
                .link_frame(model.root(), Some(backdrop.frame()), 0)
                .unwrap();
            let loaded = arena
                .load_parsed_into_model(
                    model,
                    Arc::new(lhr_assets::Model {
                        materials: vec![],
                        frames: vec![source],
                    }),
                )
                .unwrap();
            let sky = loaded.frames()[0];
            arena
                .load_plain_visual_resources(model, &installation)
                .unwrap();
            let camera = arena.create_camera(&mut Screen).unwrap();
            arena.scene_set_active_camera(scene, Some(camera)).unwrap();
            let viewport = crate::scene_resources::SceneViewport {
                rectangle: [0, 0, 800, 600],
                half_extent: [400., -300.],
                center: [400., 300.],
            };
            let visible = arena.process_scene_visibility(scene, options(1)).unwrap();
            assert_eq!(visible.camera_sector, interior);
            assert!(visible.backdrop.contains(&sky)); // CullSector is unconditional.
            assert_ne!(arena.sector(backdrop).unwrap().sector_flags & CULLED, 0);
            assert_eq!(arena.sector(primary).unwrap().sector_flags & VISIBLE, 0);
            let closed =
                crate::scene_render::snapshot_scene(&mut arena, scene, viewport, [800, 600], 2)
                    .unwrap();
            assert!(closed.draw_frames.is_empty());
            assert!(closed.frame.backdrop.draws.is_empty());
            // A portal with no matching interior sector connects to primary.
            portal(&mut arena, interior, 5., false);
            arena.graph.projected_state_mut(sky).unwrap().visual_flags |= 0x100;
            let open =
                crate::scene_render::snapshot_scene(&mut arena, scene, viewport, [800, 600], 3)
                    .unwrap();
            assert_ne!(arena.sector(primary).unwrap().sector_flags & VISIBLE, 0);
            assert_eq!(open.draw_frames, [sky]);
            assert_eq!(open.frame.backdrop.draws, [0]);
            assert!(matches!(
                open.scene.meshes[0].material,
                lhr_render::RenderMaterial::OriginalNull {
                    visual_z_bias: true,
                    ..
                }
            ));
            std::fs::remove_dir_all(dir).unwrap();
            (closed, open)
        })
    }
    #[test]
    fn closed_interior_culls_backdrop_but_submits_it_only_after_primary_is_visible() {
        backdrop_submission_fixture();
    }
    #[test]
    #[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
    fn closed_interior_backdrop_submission_gate_reaches_gpu_pixels() {
        let (closed, open) = backdrop_submission_fixture();
        let instance = lhr_render::instance();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        let mut renderer = pollster::block_on(lhr_render::Renderer::with_adapter(
            &adapter,
            &open.scene,
            wgpu::TextureFormat::Rgba8Unorm,
            false,
        ))
        .unwrap();
        for (index, lighting) in open.lighting.iter().enumerate() {
            if let Some(lighting) = lighting {
                renderer.set_mesh_lighting(index, lighting).unwrap();
            }
        }
        let hidden = renderer
            .readback_scene_frame(800, 600, &closed.frame)
            .unwrap();
        let shown = renderer
            .readback_scene_frame(800, 600, &open.frame)
            .unwrap();
        let center = (300 * 800 + 400) * 4;
        assert_eq!(&hidden[center..center + 4], &[6, 9, 14, 255]);
        // Null material receives black vertex lighting without registered lights.
        assert_eq!(&shown[center..center + 4], &[0, 0, 0, 255]);
        assert_ne!(hidden, shown);
    }
    #[test]
    fn canonical_scene_portals_select_render_frames_and_camera_motion_changes_list() {
        crate::native_precision::Pc24PrecisionState::default().run(|| {
            let dir = std::env::temp_dir().join(format!(
                "lhr-visibility-fixture-{}-{}",
                std::process::id(),
                crate::frame_lookup::incarnation()
            ));
            std::fs::create_dir(&dir).unwrap();
            let installation = lhr_assets::Installation::open(&dir).unwrap();
            let mut arena = ModelArena::default();
            let scene = arena.construct_scene_owner_prefix().unwrap();
            let a = sector(&mut arena, scene, [[-10., -10., -5.], [10., 10., 5.]]);
            let b = sector(&mut arena, scene, [[-10., -10., 5.], [10., 10., 15.]]);
            let disconnected = sector(&mut arena, scene, [[20., -10., 5.], [30., 10., 15.]]);
            let pa = portal(&mut arena, a, 5., false);
            let pb = portal(&mut arena, b, 5., true);
            let inside = visual(&mut arena, scene, b, [0., 0., 10.], &installation);
            let off_portal = visual(&mut arena, scene, b, [8., 0., 10.], &installation);
            let isolated = visual(
                &mut arena,
                scene,
                disconnected,
                [25., 0., 10.],
                &installation,
            );
            let camera = arena.create_camera(&mut Screen).unwrap();
            arena.scene_set_active_camera(scene, Some(camera)).unwrap();
            let mut snapshots = crate::scene_render::SceneSnapshotSequence::default();
            let visible = arena
                .process_scene_visibility(scene, options(snapshots.next_number().unwrap()))
                .unwrap();
            assert_eq!(visible.camera, camera);
            assert_eq!(visible.camera_sector, a);
            assert!(visible.main.contains(&inside));
            assert!(!visible.main.contains(&off_portal));
            assert!(!visible.main.contains(&isolated));
            assert_eq!(arena.portal(pa).unwrap().twin, Some(pb));
            assert_eq!(arena.portal(pb).unwrap().twin, Some(pa));
            assert_eq!(arena.sector(b).unwrap().geometry.incoming_portals, vec![pa]);
            // A startup preset or skipped surface presentation prepares another
            // output list without moving the camera. Its traversal still needs
            // a fresh identifier or cached portal children disappear.
            for _ in 0..3 {
                let repeated = arena
                    .process_scene_visibility(scene, options(snapshots.next_number().unwrap()))
                    .unwrap();
                assert!(repeated.main.contains(&inside));
                assert!(!repeated.main.contains(&off_portal));
                assert!(!repeated.main.contains(&isolated));
            }
            // The live camera's sector and list change without rebuilding a scene.
            arena.camera_set_position(camera, [8., 0., 8.]).unwrap();
            let visible = arena
                .process_scene_visibility(scene, options(snapshots.next_number().unwrap()))
                .unwrap();
            assert_eq!(visible.camera_sector, b);
            assert!(!visible.main.contains(&inside));
            assert!(visible.main.contains(&off_portal));
            std::fs::remove_dir_all(dir).unwrap();
        });
    }
    #[test]
    fn incoming_portal_allocation_failure_retains_stores_and_is_not_replayed_as_success() {
        let mut arena = ModelArena::default();
        let scene = arena.construct_scene_owner_prefix().unwrap();
        let a = sector(&mut arena, scene, [[-10.; 3], [10.; 3]]);
        let b = sector(&mut arena, scene, [[-10.; 3], [10.; 3]]);
        let pa = portal(&mut arena, a, 5., false);
        let pb = portal(&mut arena, b, 5., true);
        let call = arena.sector_storage().allocation_calls() + 1;
        arena.sector_storage_mut().fail_on_allocation(Some(call));
        assert!(arena.update_portal_interconnection(scene).is_err());
        assert_eq!(arena.portal(pa).unwrap().twin, Some(pb));
        assert_eq!(arena.portal(pa).unwrap().connected_sector, Some(b));
        assert!(arena
            .sector(a)
            .unwrap()
            .geometry
            .incoming_portals
            .is_empty());
        assert_eq!(arena.sector(a).unwrap().geometry.incoming_capacity, 32);
        assert!(arena.update_portal_interconnection(scene).is_err());
        assert!(arena.sector_make_ready(a).is_err());
    }
    #[test]
    fn canonical_occluder_shadow_hides_visual_and_disabling_it_restores_the_draw() {
        crate::native_precision::Pc24PrecisionState::default().run(|| {
            let dir = std::env::temp_dir().join(format!(
                "lhr-occlusion-fixture-{}-{}",
                std::process::id(),
                crate::frame_lookup::incarnation()
            ));
            std::fs::create_dir(&dir).unwrap();
            let installation = lhr_assets::Installation::open(&dir).unwrap();
            let mut arena = ModelArena::default();
            let scene = arena.construct_scene_owner_prefix().unwrap();
            let primary = arena.scene(scene).unwrap().sectors[0];
            let hidden = visual(&mut arena, scene, primary, [0., 0., 10.], &installation);
            let beside = visual(&mut arena, scene, primary, [3., 0., 10.], &installation);
            let occluder = arena.create_occluder().unwrap();
            assert_eq!(
                arena
                    .occluder_build(
                        occluder,
                        &[[-1., -1., 4.], [-1., 1., 4.], [1., 0., 4.]],
                        &[[0, 1, 2], [2, 1, 0]]
                    )
                    .unwrap(),
                0
            );
            arena.scene_add_frame(scene, occluder.frame()).unwrap();
            arena
                .link_frame(occluder.frame(), Some(primary.frame()), 0)
                .unwrap();
            let camera = arena.create_camera(&mut Screen).unwrap();
            arena.scene_set_active_camera(scene, Some(camera)).unwrap();
            let visible = arena.process_scene_visibility(scene, options(1)).unwrap();
            assert!(!visible.main.contains(&hidden));
            assert!(visible.main.contains(&beside));
            assert_eq!(visible.visuals_occluded, 1);
            assert_eq!(visible.occluders_active, 1);
            assert_eq!(arena.state(hidden).unwrap().render_number, 0);
            arena.set_frame_on(occluder.frame(), 0).unwrap();
            let visible = arena.process_scene_visibility(scene, options(2)).unwrap();
            assert!(visible.main.contains(&hidden));
            assert!(visible.main.contains(&beside));
            assert_eq!(visible.visuals_occluded, 0);
            std::fs::remove_dir_all(dir).unwrap();
        });
    }
    #[test]
    fn second_aperture_into_same_sector_reuses_first_depth_initialized_descendants() {
        crate::native_precision::Pc24PrecisionState::default().run(|| {
            let dir = std::env::temp_dir().join(format!(
                "lhr-two-apertures-{}-{}",
                std::process::id(),
                crate::frame_lookup::incarnation()
            ));
            std::fs::create_dir(&dir).unwrap();
            let installation = lhr_assets::Installation::open(&dir).unwrap();
            let mut arena = ModelArena::default();
            let scene = arena.construct_scene_owner_prefix().unwrap();
            let a = sector(&mut arena, scene, [[-10., -10., -5.], [10., 10., 5.]]);
            let b = sector(&mut arena, scene, [[-10., -10., 5.], [10., 10., 15.]]);
            let left = portal(&mut arena, a, 5., false);
            let right = portal(&mut arena, a, 5., false);
            for (p, center) in [(left, -1.), (right, 1.)] {
                let pi = arena.portal_index(p).unwrap();
                for i in 0..4 {
                    let x =
                        f32::from_bits(arena.portal_frames[pi].known_word(0x24 + i * 12).unwrap());
                    arena.portal_frames[pi].put(0x24 + i * 12, (center + x * 0.125).to_bits());
                }
                arena.update_portal(p).unwrap();
            }
            let target = visual(&mut arena, scene, b, [2., 0., 10.], &installation);
            let camera = arena.create_camera(&mut Screen).unwrap();
            arena.scene_set_active_camera(scene, Some(camera)).unwrap();
            let ri = arena.portal_index(right).unwrap();
            arena.portal_frames[ri].put(8, 0);
            let first = arena.process_scene_visibility(scene, options(1)).unwrap();
            assert!(!first.main.contains(&target));
            assert_ne!(
                arena.state(target).unwrap().flags & IN_VIEW,
                0,
                "first pass must initialize descendants even beyond the first aperture"
            );
            arena.portal_frames[ri].put(8, 4);
            let both = arena.process_scene_visibility(scene, options(2)).unwrap();
            assert!(both.main.contains(&target));
            assert_eq!(both.visible_sectors.iter().filter(|&&s| s == b).count(), 1);
            assert!(both.portals_passed >= 2);
            std::fs::remove_dir_all(dir).unwrap();
        });
    }
    #[test]
    fn test_visibility_true_false_matrix_and_null_policy() {
        // Inward-facing box [-10,10]^3: plane i is n_i.p + 10.
        let axis = SceneTestFrustum {
            normals: [
                [1., 0., 0.],
                [-1., 0., 0.],
                [0., 1., 0.],
                [0., -1., 0.],
                [0., 0., 1.],
            ],
            d: [10., 10., 10., 10., 10.],
            ncp: 0.5,
            fcp: 100.0,
        };
        assert!(test_visibility_sphere([0., 0., 5.], 1., &axis).unwrap());
        // Near-plane reject: d + r < ncp (d = x + 10).
        assert!(!test_visibility_sphere([-9.95, 0., 0.], 0.4, &axis).unwrap());
        // Far-plane reject: d - r > fcp.
        let far = SceneTestFrustum { fcp: 2.0, ..axis };
        assert!(!test_visibility_sphere([0., 0., 0.], 0.5, &far).unwrap());
        // Side-plane reject with negated radius: plane1: -x + 10 < -r.
        assert!(!test_visibility_sphere([10.5, 0., 0.], 0.4, &axis).unwrap());
        // Touching side boundary is visible (strict inequality).
        assert!(test_visibility_sphere([10.5, 0., 0.], 0.5, &axis).unwrap());
        // Non-finite input is Unsupported, never a visibility answer.
        assert!(test_visibility_sphere([f32::NAN, 0., 0.], 1., &axis).is_err());
        assert!(test_visibility_sphere([0., 0., 0.], f32::INFINITY, &axis).is_err());
    }
    #[test]
    fn side_plane_ties_refine_real_box_and_numeric_failure_is_not_invisibility() {
        let planes = [
            [0., 0., 1., 0.],
            [1., 0., 0., 0.],
            [0., 0., 0., 10.],
            [0., 0., 0., 10.],
            [0., 0., 0., 10.],
        ];
        let bounds = MeshBoundVolume {
            bbox: [[-2., -1., 4.], [0., 1., 6.]],
            center: [-1., 0., 5.],
            radius: 2.,
        };
        assert_eq!(
            bounds_visible(bounds, &planes, 1., 10., true).unwrap(),
            (true, true)
        );
        let bad = MeshBoundVolume {
            radius: f32::NAN,
            ..bounds
        };
        assert!(bounds_visible(bad, &planes, 1., 10., true).is_err());
        let outside = MeshBoundVolume {
            bbox: [[-3., -1., 4.], [-1., 1., 6.]],
            ..bounds
        };
        assert!(!bounds_visible(outside, &planes, 1., 10., true).unwrap().0);
    }
    #[test]
    fn raw_ctp_zyx_cancellation_preserves_depth_visibility_branch() {
        let p = [2f32 / 3., 2f32 / 3., -1f32 / 3., 0.];
        let center = [25_165_824., 1.5, 50_331_648.];
        assert_eq!(distance_xyz(p, center).unwrap(), 0.);
        assert_eq!(distance_zyx(p, center).unwrap(), 1.);
        let bounds = MeshBoundVolume {
            bbox: [center; 2],
            center,
            radius: 0.,
        };
        let mut planes = [[0.; 4]; 5];
        planes[0] = p;
        assert_eq!(
            bounds_visible(bounds, &planes, 0.5, 2., false).unwrap(),
            (true, false)
        );
        // The inline AABB path adds d before the products and reuses its
        // corner sum. A general XYZ dot would reject this boundary point.
        let plane = [p[0], p[1], p[2], -0.5];
        assert_eq!(distance_xyz(plane, center).unwrap(), -0.5);
        assert!(box_reaches_plane([center; 2], plane).unwrap());
    }
    #[test]
    fn rotated_camera_visibility_reuses_world_position_sector_lod_and_listener() {
        crate::native_precision::Pc24PrecisionState::default().run(|| {
            let mut arena = ModelArena::default();
            let scene = arena.construct_scene_owner_prefix().unwrap();
            let positions = [
                [10., 5., -10.],
                [1234.5, -987.25, 321.125],
                [3.25, 17.75, -23.5],
            ];
            let sectors = positions.map(|position| {
                crate::scene_lightness::loaded_sector_fixture(&mut arena, scene, position)
            });
            let camera = arena.create_camera(&mut Screen).unwrap();
            arena.scene_set_active_camera(scene, Some(camera)).unwrap();
            let mut roundtrip_differs = false;
            for (position, sector) in positions.into_iter().zip(sectors) {
                for direction in [[-1., -0.1, -1.], [1., 2., 3.], [3., -2., 1.]] {
                    arena.camera_set_position(camera, position).unwrap();
                    arena.camera_set_direction(camera, direction, 0.).unwrap();
                    arena.camera_update(camera).unwrap();
                    let world: [f32; 3] = arena.state(camera.frame()).unwrap().world.elements
                        [12..15]
                        .try_into()
                        .unwrap();
                    let inverse: [f32; 3] = arena
                        .camera(camera)
                        .unwrap()
                        .matrix(0x224)
                        .unwrap()
                        .elements[12..15]
                        .try_into()
                        .unwrap();
                    roundtrip_differs |= inverse.map(f32::to_bits) != world.map(f32::to_bits);
                    assert_eq!(world.map(f32::to_bits), position.map(f32::to_bits));
                    assert_eq!(arena.camera(camera).unwrap().sector, Some(sector));
                    for region in [0, 2] {
                        let view = CameraView::read(&arena, camera, scene, region).unwrap();
                        assert_eq!(view.position.map(f32::to_bits), world.map(f32::to_bits));
                        assert_eq!(
                            arena.scene_get_sector(scene, view.position, None).unwrap(),
                            sector
                        );
                    }
                    assert_eq!(
                        CameraView::read(&arena, camera, scene, 1).unwrap().position,
                        [0.; 3]
                    );
                    assert_eq!(
                        crate::scene_render::active_lod_view(&mut arena, scene, 1.)
                            .unwrap()
                            .camera_pc
                            .map(f32::to_bits),
                        world.map(f32::to_bits)
                    );
                    assert_eq!(
                        crate::scene_render::active_listener(&mut arena, scene)
                            .unwrap()
                            .0
                            .map(f32::to_bits),
                        world.map(f32::to_bits)
                    );
                }
            }
            assert!(
                roundtrip_differs,
                "fixture must expose the inverse-view reconstruction error"
            );
        });
    }

    #[test]
    fn portal_culling_0x41df0_and_0x437f0_cull_visuals_occluders_and_portals() {
        let identity = SMatrix::identity();
        let camera = CtpCameraInput {
            view_inv: identity,
            backdrop_view_inv: identity,
            world_pos: [0.0, 0.0, 0.0],
            ncp_x: 1.0,
            ncp_y: 1.0,
            ncp: 1.0,
            fcp: 100.0,
            near_ncp: 0.1,
            near_fcp: 5.0,
            backdrop_ncp: 0.5,
            backdrop_fcp: 500.0,
            view_plane0: [0.0, 0.0, 1.0, 0.0],
            near_plane0: [0.0, 0.0, 1.0, 0.0],
            backdrop_plane0: [0.0, 0.0, 1.0, 0.0],
            screen_size: [640, 480],
        };
        let make_bound = |c: [f32; 3], r: f32| MeshBoundVolume {
            bbox: [
                [c[0] - r, c[1] - r, c[2] - r],
                [c[0] + r, c[1] + r, c[2] + r],
            ],
            center: c,
            radius: r,
        };
        let mut nodes = vec![
            // 0: sector root with 2 occluders (one in view, one behind camera)
            CtpFrameNode {
                is_visual: false,
                is_sector: true,
                flags: ON,
                bounds: make_bound([0.0, 0.0, 10.0], 50.0),
                sort_dist: 0.0,
                render_number: 0,
                children: vec![1, 2, 3, 4],
                occluders: vec![
                    CtpOccluder {
                        center: [0.0, 0.0, 15.0],
                        radius: 2.0,
                        dist: 0.0,
                        flags: 0,
                    },
                    CtpOccluder {
                        center: [0.0, 0.0, -20.0],
                        radius: 1.0,
                        dist: 0.0,
                        flags: 0,
                    },
                ],
            },
            // 1: visible visual centered at z=10
            CtpFrameNode {
                is_visual: true,
                is_sector: false,
                flags: ON | CLIP | IN_VIEW,
                bounds: make_bound([0.0, 0.0, 10.0], 1.0),
                sort_dist: 0.0,
                render_number: 0,
                children: vec![],
                occluders: vec![],
            },
            // 2: visual behind camera (culled by near plane)
            CtpFrameNode {
                is_visual: true,
                is_sector: false,
                flags: ON,
                bounds: make_bound([0.0, 0.0, -10.0], 1.0),
                sort_dist: 0.0,
                render_number: 0,
                children: vec![],
                occluders: vec![],
            },
            // 3: visual off to the right (visible in full frustum, rejected by left-half portal)
            CtpFrameNode {
                is_visual: true,
                is_sector: false,
                flags: ON,
                bounds: make_bound([5.0, 0.0, 10.0], 0.5),
                sort_dist: 0.0,
                render_number: 0,
                children: vec![],
                occluders: vec![],
            },
            // 4: disabled visual (OFF)
            CtpFrameNode {
                is_visual: true,
                is_sector: false,
                flags: 0,
                bounds: make_bound([0.0, 0.0, 10.0], 1.0),
                sort_dist: 0.0,
                render_number: 0,
                children: vec![],
                occluders: vec![],
            },
        ];

        // Direct camera cull (no portal)
        let mut culled = false;
        let out = cull_thru_portal(0, None, 0, 7, &camera, &mut culled, &mut nodes).unwrap();
        assert!(culled);
        assert!(!out.partly_off_portal);
        assert_eq!(out.visible_visuals, vec![1, 3]);
        assert_eq!(nodes[1].render_number, 7);
        assert!((nodes[1].sort_dist - (10.0 + 10000.0) * 1000.0).abs() < 1.0);
        // Occluder 0 marked IN_VIEW, occluder 1 stays clear
        assert_ne!(nodes[0].occluders[0].flags & IN_VIEW, 0);
        assert_eq!(nodes[0].occluders[1].flags & IN_VIEW, 0);

        // Portal cull narrowed to left half [-1, 0] x [-1, 1]: node 1 passes, node 3 rejected
        let mut culled_portal = false;
        let out_portal = cull_thru_portal(
            0,
            Some([[-1.0, -1.0], [0.0, 1.0]]),
            0,
            8,
            &camera,
            &mut culled_portal,
            &mut nodes,
        )
        .unwrap();
        assert!(culled_portal);
        assert!(!out_portal.partly_off_portal);
        assert_eq!(out_portal.visible_visuals, vec![1]);
        assert_eq!(nodes[1].render_number, 8);
        assert_ne!(nodes[3].flags & IN_VIEW, 0);
        assert_eq!(nodes[3].render_number, 7);

        // Tiny portal (< 10px both axes) sets partly_off_portal
        let mut culled_tiny = false;
        let out_tiny = cull_thru_portal(
            0,
            Some([[0.0, 0.0], [0.005, 0.005]]),
            SCTF_NEAR,
            9,
            &camera,
            &mut culled_tiny,
            &mut nodes,
        )
        .unwrap();
        assert!(out_tiny.partly_off_portal);
        assert_eq!((out_tiny.near, out_tiny.far), (0.1, 5.0));

        // Non-finite camera input fails cleanly
        let mut bad_cam = camera;
        bad_cam.ncp = f32::NAN;
        let mut culled_bad = false;
        assert!(cull_thru_portal(0, None, 0, 10, &bad_cam, &mut culled_bad, &mut nodes).is_err());
    }
}
