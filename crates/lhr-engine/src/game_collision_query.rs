//! Live session collision line queries on [`GameCollision`] (`gifCollision`,
//! GAME `0x647f48`):
//! - `g_collision::DynSetNextCollOwner` (GAME `0x5c3d10`, RVA `0x1c3d10`)
//! - `g_collision::DynSetNextCollOwnerMult` (GAME `0x5c3d60`, RVA `0x1c3d60`)
//! - `g_collision::LineInDynamics` (GAME `0x5c5040`, RVA `0x1c5040`)
//! - `g_collision::TestLineV` / `_TestLineV` (GAME `0x5d5910` -> `0x5c6b10`,
//!   RVA `0x1d5910` -> `0x1c6b10`)
//!
//! Verified against `Game.exe` SHA-256
//! `08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`.
//!
//! Dynamic objects are queried first (when `selector != -1` and `dyn_grid` is
//! present), then the static `CollisionLevel` grid cells in row-major Z/X
//! order using the shared `LineQuery` (`best_fraction` starts at `1.0`, strict
//! `<` replacement so equal-distance ties keep the first hit in native order,
//! dynamic before static). Host errors are transactional and leave `outputs`
//! and `traversal` unchanged.
#![forbid(unsafe_code)]

use std::cell::Cell;
use std::convert::Infallible;

use lhr_assets::klz::{PrimitiveId, PrimitiveKind};

use crate::{
    collision_line::{
        line_in_tree_level_triangles, line_in_tree_level_triangles_permissive, LineQuery,
        QueryError, Triangle,
    },
    collision_query::{
        prepare_line_query, test_line_v_grid_continue, CollisionLineOutputs, CollisionLineRequest,
        CollisionQueryError, CollisionTraversalState, StaticGridGeometry, StaticQueryGrid,
    },
    collision_volumes::{line_in_volume, Volume, VolumeGeometry},
};

use super::{
    CellVolume, CollisionLevel, CollisionLevelPhase, DynamicCollisionKey, DynamicCollisionMatrix,
    DynamicCollisionObject, GameCollision, DYNCOLL_AABB, DYNCOLL_OBB, DYNCOLL_SPHERE,
    DYNCOLL_TRACK, DYNCOLL_TRACK_SPHERE,
};

const DYNAMIC_HIT_TAG: u32 = 0x1;
const STATIC_HIT_TAG: u32 = 0x2;

/// Read-only resolver supplying live [`DynamicCollisionObject`] descriptors
/// and live `4x4` row-major matrices referenced by [`DynamicCollisionMatrix`]
/// during `LineInDynamics` (`GAME 0x5c5040`).
pub trait DynamicCollisionResolver {
    type Error;
    /// Look up the live dynamic collision descriptor owned by `key`.
    fn dynamic_object(
        &self,
        key: DynamicCollisionKey,
    ) -> Result<Option<&DynamicCollisionObject>, Self::Error>;
    /// Read the live `4x4` row-major matrix referenced by `matrix` (may lazily
    /// update a frame's world matrix via `I3D_frame::GetMatrix()`).
    fn resolve_matrix(&mut self, matrix: DynamicCollisionMatrix) -> Result<[f32; 16], Self::Error>;
}

/// Empty resolver for static-only queries (`selector == -1`) or tests with no
/// dynamic collision descriptors.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoDynamicCollisionResolver;

impl DynamicCollisionResolver for NoDynamicCollisionResolver {
    type Error = Infallible;

    fn dynamic_object(
        &self,
        _key: DynamicCollisionKey,
    ) -> Result<Option<&DynamicCollisionObject>, Self::Error> {
        Ok(None)
    }

    fn resolve_matrix(
        &mut self,
        _matrix: DynamicCollisionMatrix,
    ) -> Result<[f32; 16], Self::Error> {
        unreachable!("NoDynamicCollisionResolver resolves no dynamic objects")
    }
}

/// Which collision record won `TestLineV` (`GAME 0x5d5910` -> `0x5c6b10`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SessionLineHitTarget {
    Dynamic(DynamicCollisionKey),
    Static(PrimitiveId),
}

/// Result of a hitting [`GameCollision::test_line_v`] call.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SessionLineHit {
    pub target: SessionLineHitTarget,
    pub fraction: f32,
}

/// Host admission or numeric failure during [`GameCollision::test_line_v`] or
/// [`GameCollision::line_in_dynamics`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SessionCollisionQueryError<E> {
    Query(CollisionQueryError),
    IncompleteLevel(CollisionLevelPhase),
    UnresolvedCellReference {
        cell: usize,
        reference: usize,
    },
    MissingVolumeRecord(PrimitiveId),
    MissingTriangleGeometry(usize),
    DynamicNumericDomain,
    DynamicStorageRange,
    MissingDynamicObject(DynamicCollisionKey),
    MissingDynamicMatrix {
        key: DynamicCollisionKey,
        inverse: bool,
    },
    UnsupportedTrackHook(DynamicCollisionKey),
    Resolver(E),
}

impl<E> From<CollisionQueryError> for SessionCollisionQueryError<E> {
    fn from(error: CollisionQueryError) -> Self {
        Self::Query(error)
    }
}

fn number(value: f32) -> Result<f32, CollisionQueryError> {
    if (value == 0.0 || value.is_normal()) && value.abs() <= (1_u64 << 40) as f32 {
        Ok(value)
    } else {
        Err(CollisionQueryError::NumericDomain)
    }
}

fn dyn_add<E>(a: f32, b: f32) -> Result<f32, SessionCollisionQueryError<E>> {
    crate::collision_swept::add(a, b).map_err(|_| SessionCollisionQueryError::DynamicNumericDomain)
}
fn dyn_sub<E>(a: f32, b: f32) -> Result<f32, SessionCollisionQueryError<E>> {
    crate::collision_swept::sub(a, b).map_err(|_| SessionCollisionQueryError::DynamicNumericDomain)
}
fn dyn_mul<E>(a: f32, b: f32) -> Result<f32, SessionCollisionQueryError<E>> {
    crate::collision_swept::mul(a, b).map_err(|_| SessionCollisionQueryError::DynamicNumericDomain)
}
fn dyn_div<E>(a: f32, b: f32) -> Result<f32, SessionCollisionQueryError<E>> {
    crate::collision_swept::div(a, b).map_err(|_| SessionCollisionQueryError::DynamicNumericDomain)
}
fn dyn_sqrt<E>(x: f32) -> Result<f32, SessionCollisionQueryError<E>> {
    crate::collision_swept::sqrt(x).map_err(|_| SessionCollisionQueryError::DynamicNumericDomain)
}

fn dyn_dot<E>(
    a: [f32; 3],
    b: [f32; 3],
    order: [usize; 3],
) -> Result<f32, SessionCollisionQueryError<E>> {
    dyn_add(
        dyn_add(
            dyn_mul(a[order[0]], b[order[0]])?,
            dyn_mul(a[order[1]], b[order[1]])?,
        )?,
        dyn_mul(a[order[2]], b[order[2]])?,
    )
}

fn dyn_integer<E>(x: f32) -> Result<i32, SessionCollisionQueryError<E>> {
    if !x.is_finite() || !(-2_147_483_648.0..2_147_483_648.0).contains(&x) {
        return Err(SessionCollisionQueryError::DynamicNumericDomain);
    }
    let n = x.trunc() as i32;
    crate::native_precision::record_precision(n as f32 != x);
    Ok(n)
}

fn dyn_length<E>(v: [f32; 3]) -> Result<f32, SessionCollisionQueryError<E>> {
    let s = dyn_dot(v, v, [0, 1, 2])?;
    if (s.to_bits() as i32) < 0x322b_cc77 {
        Ok(0.0)
    } else if dyn_sub(s, 1.0)?.abs() < 1.0e-8 {
        Ok(1.0)
    } else {
        dyn_sqrt(s)
    }
}

#[derive(Clone, Copy, Debug)]
enum LevelCellFault {
    UnresolvedCellReference { cell: usize, reference: usize },
    MissingVolumeRecord(PrimitiveId),
    MissingTriangleGeometry(usize),
}

struct LevelStaticGrid<'a> {
    level: &'a CollisionLevel,
    geometry: StaticGridGeometry,
    permissive: bool,
    last_static_hit: Cell<Option<PrimitiveId>>,
    cell_fault: Cell<Option<LevelCellFault>>,
}

impl StaticQueryGrid for LevelStaticGrid<'_> {
    fn geometry(&self) -> StaticGridGeometry {
        self.geometry
    }

    fn cell_count(&self) -> usize {
        self.level.cells.len()
    }

    fn cell(&self, index: usize) -> (f32, u32) {
        (self.level.cells[index].max_y, index as u32)
    }

    fn query_cell(&self, index: usize, query: &mut LineQuery) -> Result<(), CollisionQueryError> {
        let mut result = *query;
        let mut best_static = None;
        let mut previous_min: Option<f32> = None;
        for (ref_index, cell_ref) in self.level.cells[index].references.iter().enumerate() {
            let primitive = match *cell_ref {
                CellVolume::Primitive(primitive) => primitive,
                CellVolume::Unresolved(_) => {
                    self.cell_fault
                        .set(Some(LevelCellFault::UnresolvedCellReference {
                            cell: index,
                            reference: ref_index,
                        }));
                    return Err(CollisionQueryError::InvalidGrid);
                }
            };
            if primitive.kind == PrimitiveKind::Triangle {
                let Some(tri_entry) = self.level.triangles.get(primitive.index) else {
                    self.cell_fault
                        .set(Some(LevelCellFault::MissingTriangleGeometry(
                            primitive.index,
                        )));
                    return Err(CollisionQueryError::InvalidGrid);
                };
                if tri_entry.properties & result.reject_mask != 0 {
                    continue;
                }
                let (Some(vertices), Some(plane)) = (
                    self.level.triangle_positions(primitive.index),
                    self.level.triangle_plane(primitive.index),
                ) else {
                    self.cell_fault
                        .set(Some(LevelCellFault::MissingTriangleGeometry(
                            primitive.index,
                        )));
                    return Err(CollisionQueryError::InvalidGrid);
                };
                let minimum = vertices[0][0];
                if !self.permissive && previous_min.is_some_and(|x| x > minimum) {
                    return Err(CollisionQueryError::Triangle(
                        QueryError::UnsortedCandidates,
                    ));
                }
                previous_min = Some(minimum);
                if vertices[2][0] < result.min_xz[0] {
                    continue;
                }
                if minimum > result.max_xz[0] {
                    if self.permissive {
                        continue;
                    }
                    break;
                }
                let tri = Triangle {
                    properties: tri_entry.properties,
                    vertices,
                    plane,
                    identity: STATIC_HIT_TAG,
                };
                let hit = if self.permissive {
                    line_in_tree_level_triangles_permissive(std::slice::from_ref(&tri), &mut result)
                } else {
                    line_in_tree_level_triangles(std::slice::from_ref(&tri), &mut result)
                }
                .map_err(CollisionQueryError::Triangle)?;
                if hit {
                    best_static = Some(primitive);
                }
            } else {
                let Some(vol_entry) = self.level.volume(primitive) else {
                    self.cell_fault
                        .set(Some(LevelCellFault::MissingVolumeRecord(primitive)));
                    return Err(CollisionQueryError::InvalidGrid);
                };
                if vol_entry.properties & result.reject_mask != 0 {
                    continue;
                }
                let Some(geometry) = self.level.volume_geometry(primitive) else {
                    self.cell_fault
                        .set(Some(LevelCellFault::MissingVolumeRecord(primitive)));
                    return Err(CollisionQueryError::InvalidGrid);
                };
                let volume = Volume {
                    properties: vol_entry.properties,
                    identity: STATIC_HIT_TAG,
                    geometry,
                };
                if line_in_volume(&volume, &mut result).map_err(CollisionQueryError::Volume)? {
                    best_static = Some(primitive);
                }
            }
        }
        *query = result;
        if let Some(hit) = best_static {
            self.last_static_hit.set(Some(hit));
        }
        Ok(())
    }
}

impl GameCollision {
    /// GAME `0x5c5040` (RVA `0x1c5040`) `g_collision::LineInDynamics` over the
    /// live session `dyn_grid` / `dyn_cells` and `next_coll_owners`.
    ///
    /// Matches `Game.exe` `0x5c5040..0x5c5560`: unsigned-clamped cell span,
    /// `flags & selector != 0` reject before reverse-order `next_coll_owners`
    /// check, bounding-sphere distance and XZ broadphase reject, then OBB
    /// (`0x40`), AABB (`0x41`), Sphere (`0x42`/`0x44`), or Track (`0x48`)
    /// worker. Returns the winning [`DynamicCollisionKey`] when a strictly
    /// nearer dynamic hit replaced `query.best_fraction`.
    pub fn line_in_dynamics<R: DynamicCollisionResolver + ?Sized>(
        &self,
        selector: u32,
        query: &mut LineQuery,
        resolver: &mut R,
    ) -> Result<Option<DynamicCollisionKey>, SessionCollisionQueryError<R::Error>> {
        self.line_in_dynamics_filtered(selector, query, resolver, |_| true)
    }

    /// Host queries that already handle other actor classes separately can
    /// restrict candidates without replacing the grid or its exclusion list.
    pub(crate) fn line_in_dynamics_filtered<R: DynamicCollisionResolver + ?Sized>(
        &self,
        selector: u32,
        query: &mut LineQuery,
        resolver: &mut R,
        mut include: impl FnMut(DynamicCollisionKey) -> bool,
    ) -> Result<Option<DynamicCollisionKey>, SessionCollisionQueryError<R::Error>> {
        if selector == u32::MAX {
            return Ok(None);
        }
        let (Some(grid), Some(cells)) = (self.dyn_grid, self.dyn_cells.as_ref()) else {
            return Ok(None);
        };
        if grid.width == 0
            || grid.height == 0
            || grid
                .width
                .checked_mul(grid.height)
                .is_none_or(|n| n as usize != cells.slots().len() || n > (1 << 24))
        {
            return Err(SessionCollisionQueryError::DynamicStorageRange);
        }
        let mut begin = [0i32; 2];
        let mut end = [0i32; 2];
        let mins = [grid.min_x, grid.min_z];
        let sizes = [grid.cell_size_x, grid.cell_size_z];
        let dims = [grid.width, grid.height];
        for axis in 0..2 {
            let inverse = dyn_div(1.0, sizes[axis])?;
            begin[axis] = dyn_integer(dyn_sub(
                dyn_mul(dyn_sub(query.min_xz[axis], mins[axis])?, inverse)?,
                1.0,
            )?)?
            .max(0);
            // Game.exe 0x5c50ef..0x5c5102 compares unsigned (`jbe`) against
            // `S_dyn_grid::{width, height}` (u32), clamping negative hi to dim.
            let hi = dyn_integer(dyn_add(
                dyn_mul(dyn_sub(query.max_xz[axis], mins[axis])?, inverse)?,
                2.0,
            )?)? as u32;
            end[axis] = hi.min(dims[axis]) as i32;
        }

        let mut work = *query;
        let mut best_key: Option<DynamicCollisionKey> = None;
        for z in begin[1]..end[1] {
            for x in begin[0]..end[0] {
                let slot = (z as u32 * grid.width + x as u32) as usize;
                let Some(cell_index) = cells.slots()[slot] else {
                    continue;
                };
                let Some(cell) = cells.cell(cell_index) else {
                    return Err(SessionCollisionQueryError::DynamicStorageRange);
                };
                for &key in &cell.objects {
                    if !include(key) {
                        continue;
                    }
                    let (flags, kind, sphere_pos, sphere_radius, bbox, matrix_ref, inv_matrix_ref) = {
                        let object = resolver
                            .dynamic_object(key)
                            .map_err(SessionCollisionQueryError::Resolver)?
                            .ok_or(SessionCollisionQueryError::MissingDynamicObject(key))?;
                        (
                            object.flags,
                            object.kind,
                            object.sphere_pos,
                            object.sphere_radius,
                            object.bbox,
                            object.matrix,
                            object.inv_matrix,
                        )
                    };
                    if flags & selector != 0 {
                        continue;
                    }
                    let mut excluded = false;
                    for &owner in self.next_coll_owners.iter().rev() {
                        if owner == key {
                            excluded = true;
                            break;
                        }
                    }
                    if excluded {
                        continue;
                    }
                    if self.line_in_dynamic_object(
                        key,
                        kind,
                        sphere_pos,
                        sphere_radius,
                        bbox,
                        matrix_ref,
                        inv_matrix_ref,
                        &mut work,
                        resolver,
                    )? {
                        best_key = Some(key);
                    }
                }
            }
        }
        *query = work;
        Ok(best_key)
    }

    #[allow(clippy::too_many_arguments)]
    fn line_in_dynamic_object<R: DynamicCollisionResolver + ?Sized>(
        &self,
        key: DynamicCollisionKey,
        kind: u32,
        center: [f32; 3],
        radius: f32,
        bbox: [[f32; 3]; 2],
        matrix_ref: Option<DynamicCollisionMatrix>,
        inv_matrix_ref: Option<DynamicCollisionMatrix>,
        q: &mut LineQuery,
        resolver: &mut R,
    ) -> Result<bool, SessionCollisionQueryError<R::Error>> {
        let square = dyn_dot(q.delta, q.delta, [0, 1, 2])?;
        let distance = if square >= 1.0e-8 {
            let offset = [
                dyn_sub(center[0], q.origin[0])?,
                dyn_sub(center[1], q.origin[1])?,
                dyn_sub(center[2], q.origin[2])?,
            ];
            let t = dyn_div(dyn_dot(offset, q.delta, [0, 2, 1])?, square)?;
            let residual = [
                dyn_sub(dyn_add(q.origin[0], dyn_mul(t, q.delta[0])?)?, center[0])?,
                dyn_sub(dyn_add(q.origin[1], dyn_mul(t, q.delta[1])?)?, center[1])?,
                dyn_sub(dyn_add(q.origin[2], dyn_mul(t, q.delta[2])?)?, center[2])?,
            ];
            dyn_length(residual)?
        } else {
            -1.0e16
        };
        if distance > radius
            || q.min_xz[0] > dyn_add(radius, center[0])?
            || dyn_sub(center[0], radius)? > q.max_xz[0]
            || q.min_xz[1] > dyn_add(radius, center[2])?
            || dyn_sub(center[2], radius)? > q.max_xz[1]
        {
            return Ok(false);
        }
        match kind as u8 as u32 {
            DYNCOLL_OBB | DYNCOLL_AABB => {
                let min = bbox[0];
                let max = bbox[1];
                let geometry =
                    if (kind as u8 as u32) == DYNCOLL_OBB {
                        // Host eagerness: both `matrix` and `inv_matrix` are resolved
                        // before calling `collision_volumes::line_in_volume` (which
                        // takes `VolumeGeometry::XtObb` with both matrices); native
                        // `Game.exe 0x5c54bf..0x5c54d6` reads `obj->matrix` only after
                        // the inverse-space box hit.
                        let forward_ref =
                            matrix_ref.ok_or(SessionCollisionQueryError::MissingDynamicMatrix {
                                key,
                                inverse: false,
                            })?;
                        let inverse_ref = inv_matrix_ref.ok_or(
                            SessionCollisionQueryError::MissingDynamicMatrix { key, inverse: true },
                        )?;
                        let matrix = resolver
                            .resolve_matrix(forward_ref)
                            .map_err(SessionCollisionQueryError::Resolver)?;
                        let inverse = resolver
                            .resolve_matrix(inverse_ref)
                            .map_err(SessionCollisionQueryError::Resolver)?;
                        VolumeGeometry::XtObb {
                            min: [0.0; 3],
                            max: [0.0; 3],
                            extent_min: min,
                            extent_max: max,
                            matrix,
                            inverse,
                        }
                    } else {
                        VolumeGeometry::Aabb { min, max }
                    };
                let volume = Volume {
                    properties: if (kind as u8 as u32) == DYNCOLL_OBB {
                        0x80
                    } else {
                        0x81
                    },
                    identity: DYNAMIC_HIT_TAG,
                    geometry,
                };
                let saved_mask = q.reject_mask;
                q.reject_mask = 0;
                let result = line_in_volume(&volume, q)
                    .map_err(|_| SessionCollisionQueryError::DynamicNumericDomain);
                q.reject_mask = saved_mask;
                result
            }
            DYNCOLL_SPHERE | DYNCOLL_TRACK_SPHERE => {
                let offset = [
                    dyn_sub(center[0], q.origin[0])?,
                    dyn_sub(center[1], q.origin[1])?,
                    dyn_sub(center[2], q.origin[2])?,
                ];
                let projection = dyn_dot(offset, q.delta, [2, 1, 0])?;
                let delta_square = dyn_dot(q.delta, q.delta, [2, 1, 0])?;
                let discriminant = dyn_sub(
                    dyn_mul(projection, projection)?,
                    dyn_mul(
                        dyn_sub(
                            dyn_dot(offset, offset, [2, 1, 0])?,
                            dyn_mul(radius, radius)?,
                        )?,
                        delta_square,
                    )?,
                )?;
                if discriminant < 0.0 {
                    return Ok(false);
                }
                let t = dyn_div(dyn_sub(projection, dyn_sqrt(discriminant)?)?, delta_square)?;
                if t < 0.0 || t >= q.best_fraction {
                    return Ok(false);
                }
                for (axis, c) in center.into_iter().enumerate() {
                    q.normal[axis] =
                        dyn_sub(c, dyn_add(dyn_mul(t, q.delta[axis])?, q.origin[axis])?)?;
                }
                q.best_fraction = t;
                q.primitive = Some(DYNAMIC_HIT_TAG);
                Ok(true)
            }
            DYNCOLL_TRACK => {
                if self.step_actor.is_some() {
                    Err(SessionCollisionQueryError::UnsupportedTrackHook(key))
                } else {
                    Ok(false)
                }
            }
            _ => Ok(false),
        }
    }

    /// GAME `0x5d5910` (`g_collision::TestLineV`, thunking to `_TestLineV`
    /// GAME `0x5c6b10`) over this owner's live `CollisionLevel` and
    /// `DynamicCells`.
    ///
    /// Returns `Ok(None)` immediately when no level is installed (matching
    /// `0x5c6b10` before reading the request). Otherwise runs
    /// `LineInDynamics` when `request.selector != -1` and `dyn_grid` is
    /// present, then walks the static level grid in row-major Z/X order and
    /// writes the optional hit point and outward unit normal into `outputs`.
    pub fn test_line_v<R: DynamicCollisionResolver + ?Sized>(
        &self,
        request: &CollisionLineRequest,
        outputs: &mut CollisionLineOutputs,
        traversal: &mut CollisionTraversalState,
        resolver: &mut R,
    ) -> Result<Option<SessionLineHit>, SessionCollisionQueryError<R::Error>> {
        let Some(level) = self.level.as_ref() else {
            return Ok(None);
        };
        if level.phase() != CollisionLevelPhase::Coherent {
            return Err(SessionCollisionQueryError::IncompleteLevel(level.phase()));
        }
        let Some(grid) = level.grid() else {
            return Err(CollisionQueryError::InvalidGrid.into());
        };
        let (Ok(width), Ok(height)) = (u32::try_from(grid.width), u32::try_from(grid.height))
        else {
            return Err(CollisionQueryError::InvalidGrid.into());
        };
        let geometry = StaticGridGeometry {
            origin_xz: [grid.min_x, grid.min_z],
            cell_size_xz: [grid.cell_size_x, grid.cell_size_z],
            width,
            height,
            dynamic_candidates_present: self.dyn_grid.is_some(),
        };
        for value in request
            .origin
            .into_iter()
            .chain(request.delta)
            .chain(geometry.origin_xz)
            .chain(geometry.cell_size_xz)
        {
            number(value)?;
        }
        if geometry.width > i32::MAX as u32
            || geometry.height > i32::MAX as u32
            || geometry.cell_size_xz.iter().any(|&size| size <= 0.0)
            || (geometry.width as usize).checked_mul(geometry.height as usize)
                != Some(level.cells.len())
        {
            return Err(CollisionQueryError::InvalidGrid.into());
        }
        let (mut query, min_y) = prepare_line_query(request)?;
        let dynamic_hit = if request.selector != -1 && self.dyn_grid.is_some() {
            self.line_in_dynamics(request.selector as u32, &mut query, resolver)?
        } else {
            None
        };
        let static_grid = LevelStaticGrid {
            level,
            geometry,
            permissive: self.permissive_original_data(),
            last_static_hit: Cell::new(None),
            cell_fault: Cell::new(None),
        };
        let hit = match test_line_v_grid_continue(
            &static_grid,
            request,
            outputs,
            traversal,
            query,
            min_y,
        ) {
            Ok(hit) => hit,
            Err(error) => {
                if let Some(fault) = static_grid.cell_fault.get() {
                    return Err(match fault {
                        LevelCellFault::UnresolvedCellReference { cell, reference } => {
                            SessionCollisionQueryError::UnresolvedCellReference { cell, reference }
                        }
                        LevelCellFault::MissingVolumeRecord(primitive) => {
                            SessionCollisionQueryError::MissingVolumeRecord(primitive)
                        }
                        LevelCellFault::MissingTriangleGeometry(triangle) => {
                            SessionCollisionQueryError::MissingTriangleGeometry(triangle)
                        }
                    });
                }
                return Err(error.into());
            }
        };
        let Some(hit) = hit else {
            return Ok(None);
        };
        let target = match hit.primitive {
            DYNAMIC_HIT_TAG => SessionLineHitTarget::Dynamic(
                dynamic_hit.expect("DYNAMIC_HIT_TAG requires a dynamic hit key"),
            ),
            STATIC_HIT_TAG => SessionLineHitTarget::Static(
                static_grid
                    .last_static_hit
                    .get()
                    .expect("STATIC_HIT_TAG requires a static primitive"),
            ),
            _ => unreachable!("unexpected hit tag"),
        };
        Ok(Some(SessionLineHit {
            target,
            fraction: hit.fraction,
        }))
    }

    /// Reads the KLZ material id (`(properties >> 24) as u8`, native
    /// `g_collision_header::material`) for a winning [`SessionLineHit`].
    /// Returns `(properties >> 24) as u8` for static triangle or volume
    /// primitives in the installed `CollisionLevel`, and `0` for dynamic hits
    /// or when no matching static primitive is present.
    pub fn hit_material(&self, hit: SessionLineHit) -> u8 {
        match hit.target {
            SessionLineHitTarget::Dynamic(_) => 0,
            SessionLineHitTarget::Static(primitive) => {
                let Some(level) = self.level.as_ref() else {
                    return 0;
                };
                let properties = if primitive.kind == PrimitiveKind::Triangle {
                    level
                        .triangles
                        .get(primitive.index)
                        .map(|tri| tri.properties)
                } else {
                    level.volume(primitive).map(|vol| vol.properties)
                };
                properties.map_or(0, |word| (word >> 24) as u8)
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        collision_query::{CollisionLineOutputs, CollisionLineRequest, CollisionTraversalState},
        frame_transform::FrameKey,
        game_collision::{
            CollisionLevelScene, DynamicCollisionGrid, GameCollision, LoadCollisionOutcome,
            LodVertexBuffer, KLZ_LEVEL_VERTICES, KLZ_MAGIC,
        },
        native_transform::SMatrix,
        script_scheduler::ActorReferenceId,
    };
    use std::collections::HashMap;

    struct StaticSourceScene {
        bytes: Vec<u8>,
    }
    impl CollisionLevelScene for StaticSourceScene {
        type Error = Infallible;
        fn read_source(&mut self, _name: &str) -> Result<Option<Vec<u8>>, Self::Error> {
            Ok(Some(self.bytes.clone()))
        }
        fn find_frame_fast(&mut self, _name: &[u8]) -> Result<Option<FrameKey>, Self::Error> {
            Ok(None)
        }
        fn frame_type(&mut self, _frame: FrameKey) -> Result<u32, Self::Error> {
            Ok(0)
        }
        fn set_visual_space_world(&mut self, _frame: FrameKey) -> Result<(), Self::Error> {
            Ok(())
        }
        fn lock_lod0_vertices(
            &mut self,
            _frame: FrameKey,
        ) -> Result<Option<LodVertexBuffer>, Self::Error> {
            Ok(None)
        }
    }

    fn push_u32(out: &mut Vec<u8>, v: u32) {
        out.extend_from_slice(&v.to_le_bytes());
    }
    fn push_f32(out: &mut Vec<u8>, v: f32) {
        out.extend_from_slice(&v.to_le_bytes());
    }

    /// Build a minimal valid KLZ with 1x1 cell `[-10, 10] x [-10, 10]`, one
    /// horizontal floor triangle at `y = 0` (`[0, 0, 0]`, `[0, 0, 4]`, `[4, 0, 0]`)
    /// and an optional static AABB volume.
    pub(crate) fn build_minimal_klz(include_aabb: bool, aabb_y: [f32; 2]) -> Vec<u8> {
        let mut data = Vec::new();
        // tCollisionLevel header (0x68 bytes):
        push_f32(&mut data, -10.0); // min_x
        push_f32(&mut data, -10.0); // min_z
        push_f32(&mut data, 10.0); // max_x
        push_f32(&mut data, 10.0); // max_z
        push_f32(&mut data, 20.0); // cell_size_x
        push_f32(&mut data, 20.0); // cell_size_z
        push_u32(&mut data, 1); // width
        push_u32(&mut data, 1); // height
        push_f32(&mut data, 20.0); // dyn_cell_size
                                   // 0x24..0x68:
        push_u32(&mut data, 0); // +0x24
        push_u32(&mut data, 0); // +0x28
        push_u32(&mut data, 0); // +0x2c
        push_u32(&mut data, 1); // +0x30 face_count = 1
        push_u32(&mut data, 0); // +0x34
        push_u32(&mut data, 0); // +0x38 xtobb_count
        push_u32(&mut data, 0); // +0x3c
        push_u32(&mut data, u32::from(include_aabb)); // +0x40 aabb_count
        push_u32(&mut data, 0); // +0x44
        push_u32(&mut data, 0); // +0x48 sphere_count
        push_u32(&mut data, 0); // +0x4c
        push_u32(&mut data, 0); // +0x50 obb_count
        push_u32(&mut data, 0); // +0x54
        push_u32(&mut data, 0); // +0x58 cylinder_count
        push_u32(&mut data, 0); // +0x5c
        push_u32(&mut data, 3); // +0x60 vertex_count = 3
        push_u32(&mut data, 0); // +0x64
        assert_eq!(data.len(), 0x68);
        // Padding arrays: 4*(width+1) + 4*(height+2) = 8 + 12 = 20 bytes
        data.resize(data.len() + 20, 0);
        // 1 face (32 bytes): properties, v0/link, v1, v2, plane[4]
        push_u32(&mut data, 0); // properties (GrantCoherence will classify to 3)
        push_u32(&mut data, (u32::from(KLZ_LEVEL_VERTICES) << 16) | 0);
        push_u32(&mut data, 1);
        push_u32(&mut data, 2);
        push_f32(&mut data, 0.0);
        push_f32(&mut data, -1.0);
        push_f32(&mut data, 0.0);
        push_f32(&mut data, 0.0);
        // Optional AABB (32 bytes): properties (0x81), link (0), min[3], max[3]
        if include_aabb {
            push_u32(&mut data, 0x81);
            push_u32(&mut data, 0);
            push_f32(&mut data, -1.0);
            push_f32(&mut data, aabb_y[0]);
            push_f32(&mut data, -1.0);
            push_f32(&mut data, 5.0);
            push_f32(&mut data, aabb_y[1]);
            push_f32(&mut data, 5.0);
        }
        // 3 level vertices (3 * 12 bytes): [0,0,0], [0,0,4], [4,0,0]
        for v in [[0.0, 0.0, 0.0], [0.0, 0.0, 4.0], [4.0, 0.0, 0.0]] {
            for c in v {
                push_f32(&mut data, c);
            }
        }
        // 4-byte sentinel before cells (g_c_glob.cpp:179 `vertices + num_vertices*12 + 4`)
        push_u32(&mut data, 0);
        // Cell 0 header (16 bytes): count, reserved[2], max_y
        let ref_count = 1u32 + u32::from(include_aabb);
        push_u32(&mut data, ref_count);
        push_u32(&mut data, 0);
        push_u32(&mut data, 0);
        push_f32(&mut data, 10.0);
        // Cell references: optional AABB first, then Triangle 0
        if include_aabb {
            push_u32(&mut data, (u32::from(PrimitiveKind::Aabb.tag()) << 24) | 0);
        }
        push_u32(
            &mut data,
            (u32::from(PrimitiveKind::Triangle.tag()) << 24) | 0,
        );
        // Material bytes + 4-byte alignment
        let pad = ref_count as usize + (((4 - (ref_count & 3)) & 3) as usize);
        data.resize(data.len() + pad, 0);

        let mut file = Vec::new();
        let link_count = u32::from(include_aabb);
        // S_klz_header (0x18 bytes): magic, version, data_offset, link_count, unk, unk
        let data_offset = if include_aabb {
            // 0x18 header + 4-byte link table + 8-byte link record (flags=0 + "a\0" + pad)
            0x18 + 4 + 8
        } else {
            0x18
        };
        push_u32(&mut file, KLZ_MAGIC);
        push_u32(&mut file, 5);
        push_u32(&mut file, data_offset);
        push_u32(&mut file, link_count);
        push_u32(&mut file, 0);
        push_u32(&mut file, 0);
        if include_aabb {
            push_u32(&mut file, 0x18 + 4); // offset of link 0 in names block
            push_u32(&mut file, 0); // link 0 flags (non-visual)
            file.extend_from_slice(b"a\0\0\0");
        }
        assert_eq!(file.len(), data_offset as usize);
        file.extend_from_slice(&data);
        file
    }

    struct MapResolver {
        objects: HashMap<DynamicCollisionKey, DynamicCollisionObject>,
        matrices: HashMap<u32, [f32; 16]>,
    }

    impl DynamicCollisionResolver for MapResolver {
        type Error = String;
        fn dynamic_object(
            &self,
            key: DynamicCollisionKey,
        ) -> Result<Option<&DynamicCollisionObject>, Self::Error> {
            Ok(self.objects.get(&key))
        }
        fn resolve_matrix(
            &mut self,
            matrix: DynamicCollisionMatrix,
        ) -> Result<[f32; 16], Self::Error> {
            let slot = match matrix {
                DynamicCollisionMatrix::PumperInvMatrix(actor) => actor.identity() + 1000,
                DynamicCollisionMatrix::FrameWorld(frame) => frame.identity(),
                _ => return Err("unexpected matrix kind".into()),
            };
            self.matrices
                .get(&slot)
                .copied()
                .ok_or_else(|| format!("missing matrix {slot}"))
        }
    }

    #[test]
    fn test_line_v_no_level_returns_none_and_preserves_outputs() {
        let collision = GameCollision::default();
        let req = CollisionLineRequest {
            origin: [0.5, 1.0, 0.5],
            delta: [0.0, -2.5, 0.0],
            selector: 0xffdf_fffe_u32 as i32,
            reject_mask: 0,
        };
        let mut outputs = CollisionLineOutputs {
            point: Some([9.0; 3]),
            normal: Some([8.0; 3]),
        };
        let saved = outputs;
        let mut traversal = CollisionTraversalState::default();
        assert_eq!(
            collision.test_line_v(
                &req,
                &mut outputs,
                &mut traversal,
                &mut NoDynamicCollisionResolver
            ),
            Ok(None)
        );
        assert_eq!(outputs, saved);
        assert_eq!(traversal, CollisionTraversalState::default());
    }

    #[test]
    fn dyn_set_next_coll_owner_and_mult_store_keys_and_flag() {
        let mut collision = GameCollision::default();
        let actor = ActorReferenceId::from_existing(7);
        let k0 = DynamicCollisionKey::Actor { actor, slot: 0 };
        let k1 = DynamicCollisionKey::Actor { actor, slot: 1 };
        collision.dyn_set_next_coll_owner_mult(Some(&[k0, k1]), 3);
        assert_eq!(collision.next_coll_owners(), &[k0, k1]);
        assert_eq!(collision.next_coll_flag(), 3);
        collision.dyn_set_next_coll_owner(Some(k1), 5);
        assert_eq!(collision.next_coll_owners(), &[k1]);
        assert_eq!(collision.next_coll_flag(), 5);
        collision.dyn_set_next_coll_owner(None, 0);
        assert!(collision.next_coll_owners().is_empty());
        assert_eq!(collision.next_coll_flag(), 0);
    }

    #[test]
    fn test_line_v_hits_static_triangle_and_aabb_with_nearest_tie_break() {
        let mut collision = GameCollision::default();
        let mut scene = StaticSourceScene {
            bytes: build_minimal_klz(true, [-1.0, 0.5]),
        };
        assert_eq!(
            collision.load_collision("tree.klz", true, &mut scene),
            Ok(LoadCollisionOutcome::Installed)
        );
        let req = CollisionLineRequest {
            origin: [1.0, 1.5, 1.0],
            delta: [0.0, -2.5, 0.0],
            selector: -1,
            reject_mask: 0,
        };
        let mut outputs = CollisionLineOutputs {
            point: Some([0.0; 3]),
            normal: Some([0.0; 3]),
        };
        let mut traversal = CollisionTraversalState::default();
        let hit = collision
            .test_line_v(
                &req,
                &mut outputs,
                &mut traversal,
                &mut NoDynamicCollisionResolver,
            )
            .unwrap()
            .unwrap();
        // Static AABB top is at y=0.5 (t = 1.0/2.5 = 0.4), nearer than triangle y=0 (t=0.6).
        assert_eq!(
            hit.target,
            SessionLineHitTarget::Static(PrimitiveId {
                kind: PrimitiveKind::Aabb,
                index: 0
            })
        );
        assert_eq!(outputs.point, Some([1.0, 0.5, 1.0]));
        assert_eq!(outputs.normal, Some([0.0, 1.0, 0.0]));

        // With AABB disabled by reject_mask (0x80 = nonface), the ray hits Triangle 0 at y=0.
        let req_tri = CollisionLineRequest {
            reject_mask: 0x80,
            ..req
        };
        let hit = collision
            .test_line_v(
                &req_tri,
                &mut outputs,
                &mut traversal,
                &mut NoDynamicCollisionResolver,
            )
            .unwrap()
            .unwrap();
        assert_eq!(
            hit.target,
            SessionLineHitTarget::Static(PrimitiveId {
                kind: PrimitiveKind::Triangle,
                index: 0
            })
        );
        assert_eq!(outputs.point, Some([1.0, 0.0, 1.0]));
        assert_eq!(outputs.normal, Some([0.0, 1.0, 0.0]));
    }

    #[test]
    fn test_line_v_pumper_ground_excludes_own_colls_and_hits_static_floor_and_dynamic_beats_equal_tie(
    ) {
        let mut collision = GameCollision::default();
        let mut scene = StaticSourceScene {
            bytes: build_minimal_klz(false, [0.0, 0.0]),
        };
        assert_eq!(
            collision.load_collision("tree.klz", true, &mut scene),
            Ok(LoadCollisionOutcome::Installed)
        );
        let actor = ActorReferenceId::from_existing(42);
        let k0 = DynamicCollisionKey::Actor { actor, slot: 0 };
        let k1 = DynamicCollisionKey::Actor { actor, slot: 1 };
        let mut c0 = DynamicCollisionObject::zeroed(k0);
        c0.kind = DYNCOLL_SPHERE;
        c0.flags = 0x1; // eligible under selector 0xffdffffe
        c0.sphere_pos = [1.0, 0.5, 1.0];
        c0.sphere_radius = 0.25;
        let mut c1 = DynamicCollisionObject::zeroed(k1);
        c1.kind = DYNCOLL_OBB;
        c1.flags = 0x1;
        c1.sphere_pos = [1.0, 0.0, 1.0];
        c1.sphere_radius = 2.0;
        c1.bbox = [[-0.5, -0.5, -0.5], [0.5, 0.0, 0.5]];
        let mut world = SMatrix::identity();
        world.elements[12] = 1.0;
        world.elements[14] = 1.0;
        let (inv, _) = world.inverse().unwrap();
        let frame_ref = crate::script_scheduler::FrameReferenceId::from_existing(9);
        c1.matrix = Some(DynamicCollisionMatrix::FrameWorld(frame_ref));
        c1.inv_matrix = Some(DynamicCollisionMatrix::PumperInvMatrix(actor));

        collision.dyn_insert(&mut c0).unwrap();
        collision.dyn_insert(&mut c1).unwrap();

        let mut resolver = MapResolver {
            objects: HashMap::new(),
            matrices: HashMap::new(),
        };
        resolver.objects.insert(k0, c0);
        resolver.objects.insert(k1, c1);
        resolver.matrices.insert(9, world.elements);
        resolver.matrices.insert(1042, inv.elements);

        let req = CollisionLineRequest {
            origin: [1.0, 1.0, 1.0],
            delta: [0.0, -2.5, 0.0],
            selector: 0xffdf_fffe_u32 as i32,
            reject_mask: 0,
        };
        let mut outputs = CollisionLineOutputs {
            point: Some([0.0; 3]),
            normal: Some([0.0; 3]),
        };
        let mut traversal = CollisionTraversalState::default();

        // 1. Without exclusion, dynamic sphere c0 at y=0.75 (center 0.5 + r 0.25) hits first.
        let hit = collision
            .test_line_v(&req, &mut outputs, &mut traversal, &mut resolver)
            .unwrap()
            .unwrap();
        assert_eq!(hit.target, SessionLineHitTarget::Dynamic(k0));
        assert_eq!(outputs.point, Some([1.0, 0.75, 1.0]));
        assert_eq!(outputs.normal, Some([0.0, 1.0, 0.0]));

        // 2. Excluding c0 alone: dynamic OBB c1 top is at y=0.0, tied with static Triangle 0 at y=0.0;
        //    dynamic runs first and strictly-less tie-break retains c1!
        collision.dyn_set_next_coll_owner(Some(k0), 0);
        let hit = collision
            .test_line_v(&req, &mut outputs, &mut traversal, &mut resolver)
            .unwrap()
            .unwrap();
        assert_eq!(hit.target, SessionLineHitTarget::Dynamic(k1));
        assert_eq!(outputs.point, Some([1.0, 0.0, 1.0]));

        // 3. Excluding both c0 and c1 (as C_pumper::ground does): ray reaches static Triangle 0!
        collision.dyn_set_next_coll_owner_mult(Some(&[k0, k1]), 0);
        let hit = collision
            .test_line_v(&req, &mut outputs, &mut traversal, &mut resolver)
            .unwrap()
            .unwrap();
        assert_eq!(
            hit.target,
            SessionLineHitTarget::Static(PrimitiveId {
                kind: PrimitiveKind::Triangle,
                index: 0
            })
        );
        assert_eq!(outputs.point, Some([1.0, 0.0, 1.0]));
        assert_eq!(outputs.normal, Some([0.0, 1.0, 0.0]));
        collision.dyn_set_next_coll_owner(None, 0);
    }

    #[test]
    fn line_in_dynamics_skips_objects_by_selector_mask() {
        let mut collision = GameCollision::default();
        collision.install_dynamic_grid_for_test(DynamicCollisionGrid {
            min_x: -10.0,
            min_z: -10.0,
            cell_size_x: 20.0,
            cell_size_z: 20.0,
            width: 1,
            height: 1,
        });
        let actor = ActorReferenceId::from_existing(5);
        let key = DynamicCollisionKey::Actor { actor, slot: 0 };
        let mut obj = DynamicCollisionObject::zeroed(key);
        obj.kind = DYNCOLL_SPHERE;
        obj.flags =
            crate::game_collision::DYNCOLLF_DOG_PUMPER | crate::game_collision::DYNCOLLF_UPPER;
        obj.sphere_pos = [0.0, 0.0, 0.0];
        obj.sphere_radius = 1.0;
        collision.dyn_insert(&mut obj).unwrap();

        let mut resolver = MapResolver {
            objects: HashMap::new(),
            matrices: HashMap::new(),
        };
        resolver.objects.insert(key, obj);

        let req = CollisionLineRequest {
            origin: [0.0, 2.0, 0.0],
            delta: [0.0, -4.0, 0.0],
            selector: 0xffdf_fffe_u32 as i32,
            reject_mask: 0,
        };
        let (mut q, _) = prepare_line_query(&req).unwrap();
        // 0x100002 & 0xffdffffe != 0 => skipped.
        assert_eq!(
            collision.line_in_dynamics(0xffdf_fffe, &mut q, &mut resolver),
            Ok(None)
        );
        // selector = 0 => eligible => hits sphere at y = 1.0 (t = 0.25).
        assert_eq!(
            collision.line_in_dynamics(0, &mut q, &mut resolver),
            Ok(Some(key))
        );
        assert_eq!(q.best_fraction, 0.25);
    }

    #[test]
    fn line_in_dynamics_error_is_transactional_and_preserves_query() {
        let mut collision = GameCollision::default();
        collision.install_dynamic_grid_for_test(DynamicCollisionGrid {
            min_x: -10.0,
            min_z: -10.0,
            cell_size_x: 20.0,
            cell_size_z: 20.0,
            width: 1,
            height: 1,
        });
        let actor = ActorReferenceId::from_existing(9);
        let k0 = DynamicCollisionKey::Actor { actor, slot: 0 };
        let k1 = DynamicCollisionKey::Actor { actor, slot: 1 };
        let mut hit_obj = DynamicCollisionObject::zeroed(k0);
        hit_obj.kind = DYNCOLL_SPHERE;
        hit_obj.flags = 0;
        hit_obj.sphere_pos = [0.0, 0.0, 0.0];
        hit_obj.sphere_radius = 1.0;
        let mut missing_obj = DynamicCollisionObject::zeroed(k1);
        missing_obj.kind = DYNCOLL_SPHERE;
        missing_obj.flags = 0;
        missing_obj.sphere_pos = [0.0, 0.0, 0.0];
        missing_obj.sphere_radius = 1.0;
        collision.dyn_insert(&mut hit_obj).unwrap();
        collision.dyn_insert(&mut missing_obj).unwrap();

        let mut resolver = MapResolver {
            objects: HashMap::new(),
            matrices: HashMap::new(),
        };
        // Only k0 is registered; k1 triggers MissingDynamicObject AFTER k0 hits.
        resolver.objects.insert(k0, hit_obj);

        let req = CollisionLineRequest {
            origin: [0.0, 2.0, 0.0],
            delta: [0.0, -4.0, 0.0],
            selector: 0,
            reject_mask: 0,
        };
        let (mut q, _) = prepare_line_query(&req).unwrap();
        let before = q;
        assert_eq!(
            collision.line_in_dynamics(0, &mut q, &mut resolver),
            Err(SessionCollisionQueryError::MissingDynamicObject(k1))
        );
        assert_eq!(q, before);
    }

    #[test]
    fn hit_material_reads_high_byte_for_static_triangle_and_volume_and_zero_for_dynamic() {
        let mut klz = build_minimal_klz(true, [1.0, 2.0]);
        // data_offset is 0x18 + 4 + 8 = 0x24; level header is 0x68; padding is 20 bytes.
        // Triangle 0 properties sits at 0x24 + 0x68 + 20 = 0xa0.
        // AABB 0 properties sits 32 bytes later at 0xc0.
        let tri_prop_off = 0x24 + 0x68 + 20;
        let aabb_prop_off = tri_prop_off + 32;
        // Set material 24 (MAT_GLASS) on the triangle and material 41 (MAT_CRASH) on the AABB.
        let tri_word = u32::from_le_bytes(klz[tri_prop_off..tri_prop_off + 4].try_into().unwrap());
        klz[tri_prop_off..tri_prop_off + 4]
            .copy_from_slice(&(tri_word | (24u32 << 24)).to_le_bytes());
        let aabb_word =
            u32::from_le_bytes(klz[aabb_prop_off..aabb_prop_off + 4].try_into().unwrap());
        klz[aabb_prop_off..aabb_prop_off + 4]
            .copy_from_slice(&(aabb_word | (41u32 << 24)).to_le_bytes());

        let mut collision = GameCollision::default();
        let mut scene = StaticSourceScene { bytes: klz };
        assert_eq!(
            collision
                .load_collision("mat.klz", true, &mut scene)
                .unwrap(),
            LoadCollisionOutcome::Installed
        );

        let tri_hit = SessionLineHit {
            target: SessionLineHitTarget::Static(PrimitiveId {
                kind: PrimitiveKind::Triangle,
                index: 0,
            }),
            fraction: 0.5,
        };
        let aabb_hit = SessionLineHit {
            target: SessionLineHitTarget::Static(PrimitiveId {
                kind: PrimitiveKind::Aabb,
                index: 0,
            }),
            fraction: 0.25,
        };
        let missing_hit = SessionLineHit {
            target: SessionLineHitTarget::Static(PrimitiveId {
                kind: PrimitiveKind::Triangle,
                index: 99,
            }),
            fraction: 0.5,
        };
        let dyn_hit = SessionLineHit {
            target: SessionLineHitTarget::Dynamic(DynamicCollisionKey::Actor {
                actor: ActorReferenceId::from_existing(7),
                slot: 0,
            }),
            fraction: 0.1,
        };

        assert_eq!(collision.hit_material(tri_hit), 24);
        assert_eq!(collision.hit_material(aabb_hit), 41);
        assert_eq!(collision.hit_material(missing_hit), 0);
        assert_eq!(collision.hit_material(dyn_hit), 0);
    }
}
