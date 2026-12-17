//! The moving objects of `gifCollision`: the cells of its grid (`S_dyn_grid`
//! `cells`, `tDynamicPolicko`), the free cells (+0x290 vector) and the cells
//! to check (`dyn_queue`, +0x2a0 vector), and the objects
//! (`tDynamicCollObject`) their owners embed.
//!
//! Game.exe 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27:
//! - `g_collision::DynInsert` GAME 0x5c36c0 (mafia-re c894500
//!   game/collision/g_c_glob.cpp:340-371, 100%);
//! - `g_collision::DynErase` GAME 0x5c38b0 (mafia-re c894500
//!   game/collision/g_c_glob.cpp:374-391, 100%);
//! - `g_collision::DynUpdate` GAME 0x5c3ac0 (mafia-re c894500
//!   game/collision/g_c_glob.cpp:394-439, 90.54%;
//!   read on the binary, REA
//!   ev_27c22a39c37a6cc33431ff460a315c8346fe15f00fdcfcd26625648505de8638 and
//!   llvm-objdump: no difference in effect from the source).
//!
//! The cell of a position: `(pos.x - min_x) / cell_size_x` and the z
//! counterpart, each one `fsub` and one `fdiv` rounded to binary32 (the
//! game's PC24 mode), converted by `__ftol` (GAME 0x6109d0: truncation to a
//! qword, low dword kept), then compared *unsigned* (`jb`) with the width and
//! height: a column or row at or past the edge, and any negative one, becomes
//! the last. The index is `y * width + x` in 32-bit arithmetic.
//!
//! Ownership: an object is embedded in its owner (an actor), which keeps it
//! as a [`DynamicCollisionObject`]; the cells list the objects by identity
//! ([`DynamicCollisionKey`]), as the native cells list pointers. A cell is
//! never freed while its grid lives (native cells move between the grid,
//! the free list and the queue until `DynWipeOut`), so cell identities are
//! the grid's serial and the cell's index. An object naming a cell of
//! another (deleted) grid, or one its cell does not exist in, is refused:
//! native code would dereference freed memory there.
//!
//! The free cells: DynInsert and DynUpdate take the last one for an empty
//! slot. Only `DynOptimizeTick` (GAME 0x5c3610, mafia-re c894500
//! game/collision/g_c_glob.cpp:324-337) fills that list, from the queued
//! cells left empty; it is not ported, so in production the list stays
//! empty and every empty slot gets a new cell. The arm is ported and tested
//! with a test-only seed.
use super::{DynamicCollisionGrid, GameCollision};
use crate::native_precision::{div, record_precision, sub};
use crate::native_transform::ftol_low_word;
use crate::script_scheduler::{ActorReferenceId, FrameReferenceId};
use std::sync::atomic::{AtomicU64, Ordering};

/// `tDynamicCollObject::type` of an oriented box (`DYNCOLL_OBB`, mafia-re
/// c894500 game/collision/g_colls.h:52).
pub const DYNCOLL_OBB: u32 = 0x40;
/// `tDynamicCollObject::type` of an axis-aligned box (`DYNCOLL_AABB`, mafia-re
/// c894500 game/collision/g_colls.h:53).
pub const DYNCOLL_AABB: u32 = 0x41;
/// `tDynamicCollObject::type` of a sphere (`DYNCOLL_SPHERE`, mafia-re c894500
/// game/collision/g_colls.h:54; stored by `C_pumper::GameInit` GAME 0x47e37b).
pub const DYNCOLL_SPHERE: u32 = 0x42;
/// `tDynamicCollObject::type` of a track sphere (`DYNCOLL_TRACK_SPHERE`,
/// mafia-re c894500 game/collision/g_colls.h:55).
pub const DYNCOLL_TRACK_SPHERE: u32 = 0x44;
/// `tDynamicCollObject::type` of a track hook (`DYNCOLL_TRACK`, mafia-re
/// c894500 game/collision/g_colls.h:57).
pub const DYNCOLL_TRACK: u32 = 0x48;
/// `tDynamicCollObject::flags` `DYNCOLLF_LOWER` and `DYNCOLLF_UPPER` (mafia-re
/// c894500 game/collision/g_colls.h:76-77; stored by `C_pumper::GameInit`
/// GAME 0x47e3b7 and 0x47e4ad).
pub const DYNCOLLF_LOWER: u32 = 0x1;
pub const DYNCOLLF_UPPER: u32 = 0x2;
/// `tDynamicCollObject::flags` `DYNCOLLF_DOG_PUMPER` (mafia-re c894500
/// game/collision/g_colls.h:106; `0x100000`, stored by `C_pumper::GameInit`
/// GAME 0x47e3b7 and 0x47e4ad).
pub const DYNCOLLF_DOG_PUMPER: u32 = 0x10_0000;
/// `tDynamicCollObject::flags` `DYNCOLLF_TRACK` (mafia-re c894500
/// game/collision/g_colls.h:108; `0x200000`, stored by `C_bridge::GameInit`
/// GAME `0x569d7c` on `nadparnik_coll`).
pub const DYNCOLLF_TRACK: u32 = 0x20_0000;
/// `tDynamicCollObject::flags` of a physical thing (`DYNCOLLF_PHTHING`,
/// mafia-re c894500 game/collision/g_colls.h:94).
pub const DYNCOLLF_PHTHING: u32 = 0x800;
/// `tDynamicCollObject::flags` `DYNCOLLF_BOX` (mafia-re c894500
/// game/collision/g_colls.h:96), which `C_door::GameInit` gives its
/// collision (GAME 0x43a2bb stores 0x1000).
pub const DYNCOLLF_BOX: u32 = 0x1000;
/// `tDynamicCollObject::flags` `DYNCOLLF_HUMAN` (mafia-re c894500
/// game/collision/g_colls.h:84); `C_traffic_element::CreateModel` stores it
/// (GAME 0x456e1a `mov dword [ebp+0xcc], 0x100`).
pub const DYNCOLLF_HUMAN: u32 = 0x100;

/// The identity the cells list an object by: the owner whose storage embeds
/// it and which of its objects it is (natively the object's address, so an
/// owner reborn at the same address is the same identity, as there).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DynamicCollisionKey {
    /// An object embedded in an actor; `slot` 0 is the actor's own `coll`.
    Actor { actor: ActorReferenceId, slot: u32 },
}

/// One cell of one grid: the grid's serial and the cell's index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DynamicCellId {
    grid: u64,
    index: u32,
}

/// What `coll.matrix` and `coll.inv_matrix` point at: a matrix the owner
/// keeps live (not a copy), read through the owner when a query needs it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DynamicCollisionMatrix {
    /// `C_PhThing::matrix` (+0x10c) of the actor.
    PhThingMatrix(ActorReferenceId),
    /// `C_PhThing::inv_matrix` (+0x14c) of the actor.
    PhThingInvMatrix(ActorReferenceId),
    /// The world matrix of a frame (`&frame->GetMatrix()`).
    FrameWorld(FrameReferenceId),
    /// `C_door::inv_matrix` (+0xc0) of the actor.
    DoorInvMatrix(ActorReferenceId),
    /// `C_pumper::inv_matrix` (+0x268) of the actor.
    PumperInvMatrix(ActorReferenceId),
    /// `C_bridge::nadparnik_matrix` (+0xb8) of the actor.
    BridgeNadparnikMatrix(ActorReferenceId),
    /// `C_bridge::nadparnik_inv_matrix` (+0xf8) of the actor.
    BridgeNadparnikInvMatrix(ActorReferenceId),
    /// `C_traffic_element::inv_matrix` (+0x10c) of a generator's pedestrian,
    /// by the generator and the element's index in its `elements` array.
    TrafficElementInvMatrix {
        generator: ActorReferenceId,
        element: u32,
    },
}

/// `tDynamicCollObject` (0x48 bytes, mafia-re c894500
/// game/collision/g_colls.h:110-134; the member names are mafia-re's) as its
/// owner embeds it. Float members compare bit for bit. Not `Copy`: a copy
/// naming the same cell could list the key twice through DynUpdate.
#[derive(Clone, Debug)]
pub struct DynamicCollisionObject {
    key: DynamicCollisionKey,
    /// +0x0, `DYNCOLL_*`.
    pub kind: u32,
    /// +0x4, the frame it is the collision of.
    pub frame: Option<FrameReferenceId>,
    /// +0x8, `DYNCOLLF_*`.
    pub flags: u32,
    /// +0xc, the cell it is in; only the grid functions write it.
    cell: Option<DynamicCellId>,
    /// +0x10, the sphere's position, which places the object in the grid.
    pub sphere_pos: [f32; 3],
    /// +0x1c, the sphere's radius.
    pub sphere_radius: f32,
    /// +0x20, an upright cylinder's radius.
    pub cylinder_radius: f32,
    /// +0x24, the box: min, then max.
    pub bbox: [[f32; 3]; 2],
    /// +0x3c and +0x40.
    pub matrix: Option<DynamicCollisionMatrix>,
    pub inv_matrix: Option<DynamicCollisionMatrix>,
    /// +0x44, the actor whose collision it is.
    pub owner: Option<ActorReferenceId>,
}

impl PartialEq for DynamicCollisionObject {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
            && self.kind == other.kind
            && self.frame == other.frame
            && self.flags == other.flags
            && self.cell == other.cell
            && self.sphere_pos.map(f32::to_bits) == other.sphere_pos.map(f32::to_bits)
            && self.sphere_radius.to_bits() == other.sphere_radius.to_bits()
            && self.cylinder_radius.to_bits() == other.cylinder_radius.to_bits()
            && self.bbox.map(|v| v.map(f32::to_bits)) == other.bbox.map(|v| v.map(f32::to_bits))
            && self.matrix == other.matrix
            && self.inv_matrix == other.inv_matrix
            && self.owner == other.owner
    }
}

impl DynamicCollisionObject {
    /// The object with every member zero (`memset(&coll, 0, sizeof(coll))`,
    /// as `C_PhThing`'s constructor and `GameInit` clear it).
    pub fn zeroed(key: DynamicCollisionKey) -> Self {
        Self {
            key,
            kind: 0,
            frame: None,
            flags: 0,
            cell: None,
            sphere_pos: [0.0; 3],
            sphere_radius: 0.0,
            cylinder_radius: 0.0,
            bbox: [[0.0; 3]; 2],
            matrix: None,
            inv_matrix: None,
            owner: None,
        }
    }
    /// The same `memset` over this object: its storage (identity) stays. A
    /// cell still listing it keeps listing it, as natively.
    pub fn clear(&mut self) {
        *self = Self::zeroed(self.key);
    }
    pub fn key(&self) -> DynamicCollisionKey {
        self.key
    }
    /// Whether the object names a cell (`cell != NULL`).
    pub fn in_cell(&self) -> bool {
        self.cell.is_some()
    }
}

/// `tDynamicPolicko` (mafia-re c894500 game/collision/g_colls.h:178-182): its
/// place, as last stored, and its objects in insertion order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DynamicCell {
    pub x: u32,
    pub y: u32,
    pub objects: Vec<DynamicCollisionKey>,
}

/// The cells of one grid and the two cell lists.
#[derive(Clone, Debug)]
pub(super) struct DynamicCells {
    serial: u64,
    /// `S_dyn_grid::cells`, row by row; `None` where the slot is NULL.
    slots: Vec<Option<u32>>,
    /// Every `tDynamicPolicko` this grid allocated.
    cells: Vec<DynamicCell>,
    /// `free_cells` (+0x290), taken from the back; only the unported
    /// `DynOptimizeTick` fills it natively.
    free_cells: Vec<u32>,
    /// `dyn_queue` (+0x2a0), a cell once per time it became empty.
    queue: Vec<u32>,
}

impl DynamicCells {
    pub(super) fn new(grid: &DynamicCollisionGrid) -> Self {
        static NEXT_GRID: AtomicU64 = AtomicU64::new(1);
        Self {
            serial: NEXT_GRID.fetch_add(1, Ordering::Relaxed),
            slots: vec![None; (grid.width * grid.height) as usize],
            cells: Vec::new(),
            free_cells: Vec::new(),
            queue: Vec::new(),
        }
    }
    pub(super) fn entry_count(&self) -> usize {
        self.cells.iter().map(|cell| cell.objects.len()).sum()
    }
    pub(super) fn slots(&self) -> &[Option<u32>] {
        &self.slots
    }
    pub(super) fn cell(&self, index: u32) -> Option<&DynamicCell> {
        self.cells.get(index as usize)
    }
}

/// Why a grid function refused. Native code has no error results; each
/// names a state where it would read freed or foreign memory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DynamicCollisionError {
    /// The object names a cell of another grid (one deleted since) or of none.
    ForeignCell(DynamicCollisionKey),
    /// `DynWipeOut` (GAME 0x5c3da0) over a grid that still lists objects is
    /// not ported; the grid is kept.
    ObjectsRemain(usize),
}

/// The cell a position falls in, clamped as the binary clamps it.
pub fn dynamic_cell_coordinates(grid: &DynamicCollisionGrid, pos: [f32; 3]) -> (u32, u32) {
    dynamic_cell_coordinates_clamped(grid, pos).0
}

/// [`dynamic_cell_coordinates`] and whether the unsigned clamp moved the
/// column or the row to the last one.
pub fn dynamic_cell_coordinates_clamped(
    grid: &DynamicCollisionGrid,
    pos: [f32; 3],
) -> ((u32, u32), bool) {
    let column = |value: f32, min: f32, size: f32, count: u32| {
        let quotient = div(sub(value, min), size);
        record_precision(quotient.is_finite() && quotient.trunc() != quotient);
        let index = ftol_low_word(quotient) as u32;
        if index >= count {
            (count - 1, true)
        } else {
            (index, false)
        }
    };
    let (x, clamped_x) = column(pos[0], grid.min_x, grid.cell_size_x, grid.width);
    let (y, clamped_y) = column(pos[2], grid.min_z, grid.cell_size_z, grid.height);
    ((x, y), clamped_x || clamped_y)
}

impl GameCollision {
    /// Test access: a dynamic grid with no cells, as `LoadCollision` makes.
    #[cfg(test)]
    pub(crate) fn install_dynamic_grid_for_test(&mut self, grid: DynamicCollisionGrid) {
        self.dyn_cells = Some(DynamicCells::new(&grid));
        self.dyn_grid = Some(grid);
    }
    /// Objects listed in the grid's cells.
    pub fn dynamic_entry_count(&self) -> usize {
        self.dyn_cells.as_ref().map_or(0, DynamicCells::entry_count)
    }
    /// The cell (column, row, objects) an object is in, for diagnostics.
    pub fn dynamic_cell(&self, object: &DynamicCollisionObject) -> Option<&DynamicCell> {
        let cells = self.dyn_cells.as_ref()?;
        let id = object.cell?;
        (id.grid == cells.serial)
            .then(|| cells.cells.get(id.index as usize))
            .flatten()
    }
    /// The grid slot's cell, for diagnostics.
    pub fn dynamic_slot(&self, x: u32, y: u32) -> Option<&DynamicCell> {
        let grid = self.dyn_grid.as_ref()?;
        let cells = self.dyn_cells.as_ref()?;
        if x >= grid.width || y >= grid.height {
            return None;
        }
        let index = cells.slots[(y * grid.width + x) as usize]?;
        cells.cells.get(index as usize)
    }
    /// The free cells and the cells to check, as indices, for diagnostics.
    pub fn dynamic_cell_lists(&self) -> (usize, usize) {
        self.dyn_cells
            .as_ref()
            .map_or((0, 0), |cells| (cells.free_cells.len(), cells.queue.len()))
    }

    fn own_cell(
        &self,
        object: &DynamicCollisionObject,
    ) -> Result<Option<u32>, DynamicCollisionError> {
        let Some(id) = object.cell else {
            return Ok(None);
        };
        match self.dyn_cells.as_ref() {
            Some(cells) if id.grid == cells.serial && (id.index as usize) < cells.cells.len() => {
                Ok(Some(id.index))
            }
            _ => Err(DynamicCollisionError::ForeignCell(object.key)),
        }
    }

    /// A cell for an empty slot: the last free cell (none in production
    /// until `DynOptimizeTick` is ported), else a new one; the slot takes it
    /// and it takes the slot's place.
    fn place_cell(cells: &mut DynamicCells, slot: usize, x: u32, y: u32) -> u32 {
        let index = match cells.free_cells.pop() {
            Some(index) => index,
            None => {
                cells.cells.push(DynamicCell::default());
                (cells.cells.len() - 1) as u32
            }
        };
        cells.slots[slot] = Some(index);
        let cell = &mut cells.cells[index as usize];
        cell.x = x;
        cell.y = y;
        index
    }

    /// The object out of the cell's list (its first occurrence); a cell left
    /// empty goes onto the cells to check. Not found changes nothing.
    fn remove_from_cell(cells: &mut DynamicCells, index: u32, key: DynamicCollisionKey) {
        let objects = &mut cells.cells[index as usize].objects;
        if let Some(at) = objects.iter().position(|&listed| listed == key) {
            objects.remove(at);
            if objects.is_empty() {
                cells.queue.push(index);
            }
        }
    }

    /// GAME 0x5c36c0 `g_collision::DynInsert`: without a grid, or for an
    /// object already in a cell, nothing. Otherwise the object joins the
    /// cell of its sphere's position: the slot's cell or, for an empty slot,
    /// the last free cell (unreachable in production, see the module docs),
    /// else a new one.
    pub fn dyn_insert(
        &mut self,
        object: &mut DynamicCollisionObject,
    ) -> Result<(), DynamicCollisionError> {
        let Some(grid) = self.dyn_grid else {
            return Ok(());
        };
        if object.cell.is_some() {
            return Ok(());
        }
        let (x, y) = dynamic_cell_coordinates(&grid, object.sphere_pos);
        let slot = y.wrapping_mul(grid.width).wrapping_add(x) as usize;
        let cells = self
            .dyn_cells
            .as_mut()
            .expect("a dynamic grid has its cells");
        let index = match cells.slots[slot] {
            Some(index) => index,
            None => Self::place_cell(cells, slot, x, y),
        };
        cells.cells[index as usize].objects.push(object.key);
        object.cell = Some(DynamicCellId {
            grid: cells.serial,
            index,
        });
        Ok(())
    }

    /// GAME 0x5c38b0 `g_collision::DynErase`: with a grid and a cell, the
    /// object leaves its cell's list (a cell left empty is queued) and its
    /// cell is cleared; otherwise nothing.
    pub fn dyn_erase(
        &mut self,
        object: &mut DynamicCollisionObject,
    ) -> Result<(), DynamicCollisionError> {
        if self.dyn_grid.is_none() {
            return Ok(());
        }
        let Some(index) = self.own_cell(object)? else {
            return Ok(());
        };
        let cells = self.dyn_cells.as_mut().expect("checked cell");
        Self::remove_from_cell(cells, index, object.key);
        object.cell = None;
        Ok(())
    }

    /// GAME 0x5c3ac0 `g_collision::DynUpdate`: the slot of the sphere's
    /// position read; when its cell is the object's (both NULL included: an
    /// object in no cell over an empty slot stays out), nothing. Otherwise
    /// the object leaves its old cell's list (queued when left empty; its
    /// cell word is not cleared first), the slot gets the last free or a new
    /// cell when empty, and the object joins it.
    pub fn dyn_update(
        &mut self,
        object: &mut DynamicCollisionObject,
    ) -> Result<(), DynamicCollisionError> {
        let Some(grid) = self.dyn_grid else {
            return Ok(());
        };
        let old = self.own_cell(object)?;
        let (x, y) = dynamic_cell_coordinates(&grid, object.sphere_pos);
        let slot = y.wrapping_mul(grid.width).wrapping_add(x) as usize;
        let cells = self
            .dyn_cells
            .as_mut()
            .expect("a dynamic grid has its cells");
        let target = cells.slots[slot];
        if target == old {
            return Ok(());
        }
        if let Some(old) = old {
            Self::remove_from_cell(cells, old, object.key);
        }
        let index = match target {
            Some(index) => index,
            None => Self::place_cell(cells, slot, x, y),
        };
        cells.cells[index as usize].objects.push(object.key);
        object.cell = Some(DynamicCellId {
            grid: cells.serial,
            index,
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(width: u32, height: u32) -> GameCollision {
        let grid = DynamicCollisionGrid {
            min_x: -10.0,
            min_z: 20.0,
            cell_size_x: 5.0,
            cell_size_z: 4.0,
            width,
            height,
        };
        GameCollision {
            dyn_cells: Some(DynamicCells::new(&grid)),
            dyn_grid: Some(grid),
            ..Default::default()
        }
    }

    fn object(slot: u32, pos: [f32; 3]) -> DynamicCollisionObject {
        let mut object = DynamicCollisionObject::zeroed(DynamicCollisionKey::Actor {
            actor: ActorReferenceId::from_existing(0x1000),
            slot,
        });
        object.sphere_pos = pos;
        object
    }

    fn at(owner: &GameCollision, object: &DynamicCollisionObject) -> (u32, u32) {
        let cell = owner.dynamic_cell(object).unwrap();
        (cell.x, cell.y)
    }

    #[test]
    fn cell_coordinates_truncate_and_clamp_unsigned() {
        let owner = grid(4, 3);
        let g = owner.dynamic_grid().unwrap();
        // (2.9 + 10) / 5 = 2.58 -> 2; (27.9 - 20) / 4 = 1.975 -> 1.
        assert_eq!(dynamic_cell_coordinates(g, [2.9, 0.0, 27.9]), (2, 1));
        // Past the edge: the last column and row.
        assert_eq!(dynamic_cell_coordinates(g, [1e6, 0.0, 1e6]), (3, 2));
        // Negative quotients compare unsigned: the last column and row,
        // not the first. (-10.5 + 10) / 5 = -0.1 truncates to 0 though.
        assert_eq!(dynamic_cell_coordinates(g, [-20.0, 0.0, 0.0]), (3, 2));
        assert_eq!(dynamic_cell_coordinates(g, [-10.5, 0.0, 19.5]), (0, 0));
        assert_eq!(
            dynamic_cell_coordinates_clamped(g, [-20.0, 0.0, 0.0]),
            ((3, 2), true)
        );
        assert_eq!(
            dynamic_cell_coordinates_clamped(g, [2.9, 0.0, 27.9]),
            ((2, 1), false)
        );
        // NaN and infinities store the indefinite qword, low dword 0.
        assert_eq!(
            dynamic_cell_coordinates(g, [f32::NAN, 0.0, f32::INFINITY]),
            (0, 0)
        );
    }

    #[test]
    fn insert_joins_the_slot_cell_or_a_new_one_and_erase_queues_emptied_cells() {
        let mut owner = grid(4, 3);
        let mut a = object(0, [0.0, 0.0, 20.0]);
        let mut b = object(1, [0.0, 0.0, 20.0]);
        let mut c = object(2, [9.0, 0.0, 31.0]);
        owner.dyn_insert(&mut a).unwrap();
        owner.dyn_insert(&mut b).unwrap();
        owner.dyn_insert(&mut c).unwrap();
        assert_eq!(at(&owner, &a), (2, 0));
        assert_eq!(at(&owner, &c), (3, 2));
        assert_eq!(owner.dynamic_entry_count(), 3);
        assert_eq!(
            owner.dynamic_cell(&a).unwrap().objects,
            vec![a.key(), b.key()]
        );
        // Already in a cell: nothing.
        let before = owner.dynamic_cell(&a).unwrap().clone();
        a.sphere_pos = [9.0, 0.0, 31.0];
        owner.dyn_insert(&mut a).unwrap();
        assert_eq!(owner.dynamic_cell(&a).unwrap(), &before);
        // Erase leaves the cell in its slot and queues it once emptied.
        owner.dyn_erase(&mut c).unwrap();
        assert!(!c.in_cell());
        assert_eq!(owner.dynamic_cell_lists(), (0, 1));
        assert_eq!(owner.dynamic_slot(3, 2).unwrap().objects, vec![]);
        // Erasing again (no cell) changes nothing.
        owner.dyn_erase(&mut c).unwrap();
        assert_eq!(owner.dynamic_cell_lists(), (0, 1));
    }

    #[test]
    fn update_moves_between_cells_and_skips_an_empty_slot_for_an_unplaced_object() {
        let mut owner = grid(4, 3);
        let mut a = object(0, [0.0, 0.0, 20.0]);
        // Not in a cell over an empty slot: NULL == NULL, nothing.
        owner.dyn_update(&mut a).unwrap();
        assert!(!a.in_cell());
        assert_eq!(owner.dynamic_entry_count(), 0);
        owner.dyn_insert(&mut a).unwrap();
        // Same cell: nothing.
        owner.dyn_update(&mut a).unwrap();
        assert_eq!(owner.dynamic_entry_count(), 1);
        a.sphere_pos = [-6.0, 0.0, 25.0];
        owner.dyn_update(&mut a).unwrap();
        assert_eq!(at(&owner, &a), (0, 1));
        assert_eq!(owner.dynamic_entry_count(), 1);
        // The emptied (2, 0) cell is queued but stays in its slot.
        assert_eq!(owner.dynamic_cell_lists(), (0, 1));
        assert!(owner.dynamic_slot(2, 0).is_some());
        // An object over an occupied slot without a cell of its own joins it.
        let mut b = object(1, [-6.0, 0.0, 25.0]);
        owner.dyn_update(&mut b).unwrap();
        assert_eq!(
            owner.dynamic_cell(&b).unwrap().objects,
            vec![a.key(), b.key()]
        );
    }

    #[test]
    fn a_cell_of_a_deleted_grid_is_refused_and_remaining_objects_keep_the_grid() {
        let mut owner = grid(2, 2);
        let mut a = object(0, [0.0, 0.0, 20.0]);
        owner.dyn_insert(&mut a).unwrap();
        assert_eq!(
            owner.game_done(),
            Err(DynamicCollisionError::ObjectsRemain(1))
        );
        assert!(owner.dynamic_grid().is_some());
        let mut stale = a.clone();
        owner.dyn_erase(&mut a).unwrap();
        owner.game_done().unwrap();
        let mut fresh = grid(2, 2);
        assert_eq!(
            fresh.dyn_erase(&mut stale),
            Err(DynamicCollisionError::ForeignCell(stale.key()))
        );
        // Without a grid, insert and erase do nothing.
        let mut none = GameCollision::default();
        let mut b = object(1, [0.0; 3]);
        none.dyn_insert(&mut b).unwrap();
        none.dyn_update(&mut b).unwrap();
        assert!(!b.in_cell());
    }

    /// Test-only seed of the free cells (natively `DynOptimizeTick`'s):
    /// `count` cells in no slot, pushed in index order.
    fn seed_free_cells(owner: &mut GameCollision, count: usize) -> Vec<u32> {
        let cells = owner.dyn_cells.as_mut().unwrap();
        (0..count)
            .map(|_| {
                cells.cells.push(DynamicCell {
                    x: 99,
                    y: 99,
                    objects: Vec::new(),
                });
                let index = (cells.cells.len() - 1) as u32;
                cells.free_cells.push(index);
                index
            })
            .collect()
    }

    fn cell_index(object: &DynamicCollisionObject) -> u32 {
        object.cell.unwrap().index
    }

    #[test]
    fn insert_and_update_take_free_cells_from_the_back() {
        let mut owner = grid(4, 3);
        let free = seed_free_cells(&mut owner, 3);
        let mut a = object(0, [0.0, 0.0, 20.0]);
        owner.dyn_insert(&mut a).unwrap();
        // The last free cell, re-placed at the slot.
        assert_eq!(cell_index(&a), free[2]);
        assert_eq!(at(&owner, &a), (2, 0));
        assert_eq!(owner.dynamic_cell_lists(), (2, 0));
        // An object joining an occupied slot takes no free cell.
        let mut b = object(1, [0.0, 0.0, 20.0]);
        owner.dyn_insert(&mut b).unwrap();
        assert_eq!(cell_index(&b), free[2]);
        assert_eq!(owner.dynamic_cell_lists(), (2, 0));
        // DynUpdate to an empty slot takes the next from the back.
        b.sphere_pos = [9.0, 0.0, 31.0];
        owner.dyn_update(&mut b).unwrap();
        assert_eq!(cell_index(&b), free[1]);
        assert_eq!(at(&owner, &b), (3, 2));
        assert_eq!(owner.dynamic_cell_lists(), (1, 0));
        let mut c = object(2, [-6.0, 0.0, 25.0]);
        owner.dyn_insert(&mut c).unwrap();
        assert_eq!(cell_index(&c), free[0]);
        assert_eq!(at(&owner, &c), (0, 1));
        // With the free cells used up, a new cell.
        let mut d = object(3, [-6.0, 0.0, 29.0]);
        owner.dyn_insert(&mut d).unwrap();
        assert_eq!(cell_index(&d), 3);
        assert_eq!(owner.dynamic_cell_lists(), (0, 0));
    }

    #[test]
    fn erase_and_update_keep_the_order_of_the_objects_left_in_a_cell() {
        let mut owner = grid(4, 3);
        let mut first = object(0, [0.0, 0.0, 20.0]);
        let mut middle = object(1, [0.0, 0.0, 20.0]);
        let mut third = object(2, [0.0, 0.0, 20.0]);
        for object in [&mut first, &mut middle, &mut third] {
            owner.dyn_insert(object).unwrap();
        }
        owner.dyn_erase(&mut middle).unwrap();
        assert_eq!(
            owner.dynamic_cell(&first).unwrap().objects,
            vec![first.key(), third.key()]
        );
        // DynUpdate out of a shared cell keeps the rest in order too.
        let mut fourth = object(3, [0.0, 0.0, 20.0]);
        owner.dyn_insert(&mut fourth).unwrap();
        let mut moved = first;
        moved.sphere_pos = [9.0, 0.0, 31.0];
        owner.dyn_update(&mut moved).unwrap();
        assert_eq!(
            owner.dynamic_slot(2, 0).unwrap().objects,
            vec![third.key(), fourth.key()]
        );
        assert_eq!(
            owner.dynamic_cell(&moved).unwrap().objects,
            vec![moved.key()]
        );
        // Not emptied: nothing queued.
        assert_eq!(owner.dynamic_cell_lists(), (0, 0));
    }
}
