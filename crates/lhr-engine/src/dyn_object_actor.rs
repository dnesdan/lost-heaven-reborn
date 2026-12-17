//! Ported `C_dyn_object` dynamic physics object (`Game.exe`) from `mafia-re`.
//!
//! Reference: `mafia-re` `game/actors/C_dyn_object.h` (vtable VA `0x6234f8`,
//! `0xc9c`-byte PC object) and `game/actors/C_dyn_object.cpp` (`0x413dc0..0x41ba90`).
//!
//! All 26 ported `Game.exe` functions (image base `0x400000`):
//! - `0x13dc0` (`0x413dc0`) `C_dyn_object::WakeTouching` -> [`DynObject::wake_touching`]
//! - `0x13e30` (`0x413e30`) `C_dyn_object::AddForce` -> [`DynObject::add_force`]
//! - `0x13f30` (`0x413f30`) `C_dyn_object::GetRVelMassJ` -> [`DynObject::get_r_vel_mass_j`]
//! - `0x14150` (`0x414150`) `C_dyn_object::GetRVelMass` -> [`DynObject::get_r_vel_mass`]
//! - `0x14240` (`0x414240`) `C_dyn_object::ContactDyn` -> [`DynObject::contact_dyn`]
//! - `0x14620` (`0x414620`) `C_dyn_object::ContactActor` -> [`DynObject::contact_actor`]
//! - `0x14950` (`0x414950`) `C_dyn_object::ExternalImpuls` -> [`DynObject::external_impuls`]
//! - `0x14ff0` (`0x414ff0`) `C_dyn_object::CalcForces` -> [`DynObject::calc_forces`]
//! - `0x15b60` (`0x415b60`) `C_dyn_object::RotateMatrix` -> [`DynObject::rotate_matrix`]
//! - `0x15bd0` (`0x415bd0`) `C_dyn_object::TransposeRot` -> [`DynObject::transpose_rot`]
//! - `0x15c60` (`0x415c60`) `C_dyn_object::Orthonormalize` -> [`DynObject::orthonormalize`]
//! - `0x160e0` (`0x4160e0`) `C_dyn_object::IntegrateStep` -> [`DynObject::integrate_step`]
//! - `0x16360` (`0x416360`) `C_dyn_object::ApplyContact` -> [`DynObject::apply_contact`]
//! - `0x16590` (`0x416590`) `C_dyn_object::AddContact` -> [`DynObject::add_contact`]
//! - `0x166f0` (`0x4166f0`) `C_dyn_object::RemoveContact` -> [`DynObject::remove_contact`]
//! - `0x16e20` (`0x416e20`) `C_dyn_object::TestOBB` -> [`DynObject::test_obb`]
//! - `0x17350` (`0x417350`) `C_dyn_object::BoxesOverlap` -> [`DynObject::boxes_overlap`]
//! - `0x17860` (`0x417860`) `C_dyn_object::FindContacts` -> [`DynObject::find_contacts`]
//! - `0x183f0` (`0x4183f0`) `C_dyn_object::ResolveContacts` -> [`DynObject::resolve_contacts`]
//! - `0x18930` (`0x418930`) `C_dyn_object::C_dyn_object` -> [`DynObject::new`]
//! - `0x189b0` (`0x4189b0`) `C_dyn_object::scalar deleting destructor` -> [`DynObject::scalar_deleting_destructor`]
//! - `0x18ab0` (`0x418ab0`) `C_dyn_object::InitMass` -> [`DynObject::init_mass`]
//! - `0x18e00` (`0x418e00`) `C_dyn_object::~C_dyn_object` -> [`DynObject::destroy`]
//! - `0x19b00` (`0x419b00`) `C_dyn_object::GameDone` -> [`DynObject::game_done`]
//! - `0x1b620` (`0x41b620`) `C_dyn_object::PlaceFrame` -> [`DynObject::place_frame`]
//! - `0x1ba90` (`0x41ba90`) `C_dyn_object::ClampMatrix` -> [`DynObject::clamp_matrix`]

#![forbid(unsafe_code)]

use crate::native_transform::{SMatrix, SQuat};

/// Number of rigid-body integration part buffers (`DYN_NUM_PARTS`, `C_dyn_object.h:41`).
pub const DYN_NUM_PARTS: usize = 3;
/// Capacity of the contact plane ring buffer (`DYN_NUM_RING`, `C_dyn_object.h:42`).
pub const DYN_NUM_RING: usize = 30;
/// Number of bounding-box corners tracked (`DYN_NUM_CORNERS`, `C_dyn_object.h:43`).
pub const DYN_NUM_CORNERS: usize = 8;
/// Maximum simultaneous contact hits recorded (`DYN_MAX_HITS`, `C_dyn_object.h:44`).
pub const DYN_MAX_HITS: usize = 50;
/// Maximum touching dynamic objects tracked for wake propagation (`DYN_MAX_TOUCHING`, `C_dyn_object.h:45`).
pub const DYN_MAX_TOUCHING: usize = 5;
/// Maximum plane crossings kept between `FindContacts` and `ResolveContacts` (`DYN_MAX_HIT_LIST`, `C_dyn_object.cpp:599`).
pub const DYN_MAX_HIT_LIST: usize = 40;
/// `SaveData` / `LoadData` version (`DYN_OBJECT_DATA_VERSION`, `C_dyn_object.h:47`).
pub const DYN_OBJECT_DATA_VERSION: i32 = 0x11;
/// Dynamic collision type for `dynA` dummy (`DYNCOLL_DYNA`, `C_dyn_object.h:49`).
pub const DYNCOLL_DYNA: u32 = 0x81;
/// Dynamic collision type for `dynS` dummy (`DYNCOLL_DYNS`, `C_dyn_object.h:50`).
pub const DYNCOLL_DYNS: u32 = 0x82;

/// Actor type constant `ACTOR_CAR` (`C_actor.h:21`).
pub const ACTOR_CAR: i32 = 4;
/// Actor type constant `ACTOR_DYN_OBJECT` (`C_actor.h:27`).
pub const ACTOR_DYN_OBJECT: i32 = 9;

/// Actor state constant `ACTSTATE_ACTIVE` (`C_actor.h:66`).
pub const ACTSTATE_ACTIVE: i32 = 0;
/// Actor state constant `ACTSTATE_INACTIVE` (`C_actor.h:67`).
pub const ACTSTATE_INACTIVE: i32 = 1;
/// Actor state constant `ACTSTATE_NONE` (`C_actor.h:68`).
pub const ACTSTATE_NONE: i32 = 2;

/// Native gravity acceleration (`GAME 0x63d698`, `C_dyn_object.cpp:20`).
pub const DYN_GRAVITY: [f32; 3] = [0.0, -9.81, 0.0];

/// Native `MRG_ZERO` threshold (`1e-8f`, `I3d_math.h`).
const MRG_ZERO: f32 = 1e-8;
/// Parallel-edge squared-norm threshold for OBB SAT edge-cross degeneracy guard.
const SAT_CROSS_EPS_SQ: f32 = 1e-12;
/// Matrix element clamp bound (`C_dyn_object::ClampMatrix`, `C_dyn_object.cpp:1579`).
const MATRIX_CLAMP_LIMIT: f32 = 1000.0;

/// Opaque actor identity used by touching/ring lists instead of raw C++ pointers.
pub type DynActorId = u32;

/// Ring-buffer actor reference pairing an opaque id with its native `C_actor::type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DynRingActor {
    pub id: DynActorId,
    pub actor_type: i32,
}

/// Owned pose (`S_dyn_pose`, `0x4c` bytes, `C_dyn_object.h:19-23`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DynPose {
    pub pos: [f32; 3],
    pub matrix: SMatrix,
}

impl Default for DynPose {
    fn default() -> Self {
        Self {
            pos: [0.0; 3],
            matrix: SMatrix::identity(),
        }
    }
}

/// One rigid-body integration state (`S_dyn_part`, `0xc8` bytes, `C_dyn_object.h:28-38`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DynPart {
    pub pose: DynPose,
    pub velocity: [f32; 3],
    pub rot_velocity: [f32; 3],
    pub force: [f32; 3],
    pub torque: [f32; 3],
    pub inv_matrix: SMatrix,
    pub rot_velocity_local: [f32; 3],
}

impl Default for DynPart {
    fn default() -> Self {
        Self {
            pose: DynPose::default(),
            velocity: [0.0; 3],
            rot_velocity: [0.0; 3],
            force: [0.0; 3],
            torque: [0.0; 3],
            inv_matrix: SMatrix::identity(),
            rot_velocity_local: [0.0; 3],
        }
    }
}

/// Owned representation of the `I3D_frame` fields accessed by `C_dyn_object`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DynFrameState {
    pub pos: [f32; 3],
    pub scale: [f32; 3],
    pub matrix: SMatrix,
    pub bbox_min: [f32; 3],
    pub bbox_max: [f32; 3],
    pub dir: [f32; 3],
    pub up: [f32; 3],
    pub rot: SQuat,
    pub on: bool,
    pub saved_pos: [f32; 3],
    pub saved_rot: SQuat,
    pub saved_on: bool,
    pub ref_count: u32,
}

impl Default for DynFrameState {
    fn default() -> Self {
        Self {
            pos: [0.0; 3],
            scale: [1.0, 1.0, 1.0],
            matrix: SMatrix::identity(),
            bbox_min: [-0.5, -0.5, -0.5],
            bbox_max: [0.5, 0.5, 0.5],
            dir: [0.0, 0.0, 1.0],
            up: [0.0, 1.0, 0.0],
            rot: SQuat {
                wxyz: [1.0, 0.0, 0.0, 0.0],
            },
            on: true,
            saved_pos: [0.0; 3],
            saved_rot: SQuat {
                wxyz: [1.0, 0.0, 0.0, 0.0],
            },
            saved_on: true,
            ref_count: 1,
        }
    }
}

/// Output of [`DynObject::get_r_vel_mass_j`] (`C_dyn_object::GetRVelMassJ`, `0x413f30`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DynRVelMassJ {
    pub rel: [f32; 3],
    pub point_vel: [f32; 3],
    pub mass: f32,
    pub rot_response: [f32; 3],
}

/// Output of [`DynObject::get_r_vel_mass`] (`C_dyn_object::GetRVelMass`, `0x414150`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DynRVelMass {
    pub rel: [f32; 3],
    pub point_vel: [f32; 3],
    pub mass: f32,
    pub inv_matrix: SMatrix,
}

/// Scratch state replacing `C_dyn_object.cpp`'s file-static contact crossing globals
/// (`push_offset` `0x63d438`, `hits_n` `0x63d2f0`, `hits_ring_indices` `0x63d2f8`,
/// `hits_corner_idx` `0x63d398`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DynContactScratch {
    pub push_offset: [f32; 3],
    pub hits_n: usize,
    pub hits_ring_indices: [usize; DYN_MAX_HIT_LIST],
    pub hits_corner_idx: [usize; DYN_MAX_HIT_LIST],
}

impl Default for DynContactScratch {
    fn default() -> Self {
        Self {
            push_offset: [0.0; 3],
            hits_n: 0,
            hits_ring_indices: [0; DYN_MAX_HIT_LIST],
            hits_corner_idx: [0; DYN_MAX_HIT_LIST],
        }
    }
}

/// Host lookup for waking touching `DynObject` siblings (`WakeTouching`, `AddForce`, `ExternalImpuls`).
pub trait DynWakeHost {
    fn get_dyn_object_mut(&mut self, id: DynActorId) -> Option<&mut DynObject>;
}

/// No-op [`DynWakeHost`] when no sibling dynamic objects need waking.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoopDynWakeHost;

impl DynWakeHost for NoopDynWakeHost {
    fn get_dyn_object_mut(&mut self, _id: DynActorId) -> Option<&mut DynObject> {
        None
    }
}

/// Collision callback boundary for [`DynObject::contact_actor`] (`other->Collision(...)`).
pub trait DynActorCollisionTarget {
    fn on_collision(&mut self, point: [f32; 3], impulse: [f32; 3], normal: [f32; 3], mass: f32);

    /// Deterministic replacement for the original uninitialized `other_vel` stack local
    /// in `C_dyn_object::ContactActor` (`C_dyn_object.cpp:125`). Defaults to zero.
    fn other_velocity(&self) -> [f32; 3] {
        [0.0; 3]
    }

    /// Deterministic replacement for the original uninitialized `other_inv_matrix` stack
    /// local in `C_dyn_object::ContactActor` (`C_dyn_object.cpp:126`). Defaults to zero.
    fn other_inv_matrix(&self) -> SMatrix {
        zero_matrix()
    }
}

/// Overlap oracle used by [`DynObject::find_contacts`] to test `BoxesOverlap` against
/// `ACTOR_DYN_OBJECT` / `ACTOR_CAR` entries stored in `ring_actor`.
pub trait DynOverlapOracle {
    fn boxes_overlap(&self, subject: &DynObject, actor: DynRingActor) -> bool;
}

/// Default [`DynOverlapOracle`] that reports overlap for every actor.
#[derive(Clone, Copy, Debug, Default)]
pub struct AlwaysOverlapOracle;

impl DynOverlapOracle for AlwaysOverlapOracle {
    fn boxes_overlap(&self, _subject: &DynObject, _actor: DynRingActor) -> bool {
        true
    }
}

/// Collision-grid / base-actor teardown boundary for [`DynObject::game_done`].
pub trait DynGameDoneHost {
    /// Native `gifCollision.DynErase(&coll)`.
    fn dyn_erase(&mut self, coll_id: u32);
    /// Native `C_actor::GameDone()` hook after frame placement restore.
    fn actor_game_done(&mut self, actor_id: DynActorId);
}

/// Safe Rust port of `Game.exe` `C_dyn_object` (`0xc9c` bytes, vtable `0x6234f8`).
#[derive(Clone, Debug, PartialEq)]
pub struct DynObject {
    /// Base `C_actor::type` (+0x10): `ACTOR_DYN_OBJECT` (9).
    pub actor_type: i32,
    /// Base `C_actor::act_state` (`ACTSTATE_*`).
    pub act_state: i32,
    /// Opaque actor identity for host callbacks.
    pub actor_id: DynActorId,
    /// Owned frame state mirroring `C_actor::frame`.
    pub frame: Option<DynFrameState>,
    /// Whether the base actor owns a frame-actor back-pointer (`C_actor::frame_actor_set`).
    pub frame_actor_set: bool,
    /// +0x70 `half_size`: scaled bounding-box half extents.
    pub half_size: [f32; 3],
    /// +0x7c `hit_state`: 0 = crossed plane, 1 = resting/moving into plane, 2 = none, 3 = deep behind plane.
    pub hit_state: i32,
    /// +0x80 `cur_part`: active integration buffer index (`0..DYN_NUM_PARTS`).
    pub cur_part: usize,
    /// +0x84 `next_part`: target integration buffer index (`0..DYN_NUM_PARTS`).
    pub next_part: usize,
    /// +0x88 `corners`: box corners (or cylinder axis endpoints) in frame space.
    pub corners: [[f32; 3]; DYN_NUM_CORNERS],
    /// +0xe8 `touching`: sibling dynamic objects woken together.
    pub touching: [Option<DynActorId>; DYN_MAX_TOUCHING],
    /// +0xfc `num_touching`.
    pub num_touching: usize,
    /// +0x100 `unknown_100`.
    pub unknown_100: bool,
    /// +0x104 `sleep_delay`.
    pub sleep_delay: i32,
    /// +0x108 `tick`.
    pub tick: i32,
    /// +0x10c `contact_index`: ring index of resting ground plane, `-1` for none.
    pub contact_index: i32,
    /// +0x110 `inv_mass`.
    pub inv_mass: f32,
    /// +0x114 `mass`.
    pub mass: f32,
    /// +0x118 `inv_inertia`.
    pub inv_inertia: [f32; 3],
    /// +0x124 `inertia`.
    pub inertia: [f32; 3],
    /// +0x130 `parts`: three rigid-body state buffers.
    pub parts: [DynPart; DYN_NUM_PARTS],
    /// +0x388 `linear_drag`.
    pub linear_drag: f32,
    /// +0x38c `angular_drag`.
    pub angular_drag: f32,
    /// +0x390 `force_sum`.
    pub force_sum: [f32; 3],
    /// +0x39c `torque_sum`.
    pub torque_sum: [f32; 3],
    /// +0x3a8 `in_contact`.
    pub in_contact: bool,
    /// +0x3ac `last_collider_frame`.
    pub last_collider_frame: Option<DynActorId>,
    /// +0x3b0 `step_count`.
    pub step_count: i32,
    /// +0x3b4 `ring_pos`: plane normals in the contact ring (`[0, 0, 0]` = free).
    pub ring_pos: [[f32; 3]; DYN_NUM_RING],
    /// +0x51c `ring_time`: plane `d` offsets in the contact ring.
    pub ring_time: [f32; DYN_NUM_RING],
    /// +0x594 `ring_actor`: optional actor owning each ring plane.
    pub ring_actor: [Option<DynRingActor>; DYN_NUM_RING],
    /// +0x60c `ring_start`.
    pub ring_start: usize,
    /// +0x610 `ring_count`.
    pub ring_count: usize,
    /// +0x614 `prev_world_corners`.
    pub prev_world_corners: [[f32; 3]; DYN_NUM_CORNERS],
    /// +0x674 `world_corners`.
    pub world_corners: [[f32; 3]; DYN_NUM_CORNERS],
    /// +0x6d4 `hit_contact`: ring indices of active hits.
    pub hit_contact: [i32; DYN_MAX_HITS],
    /// +0x79c `hit_pos`: world hit positions.
    pub hit_pos: [[f32; 3]; DYN_MAX_HITS],
    /// +0x9f4 `num_hits`.
    pub num_hits: usize,
    /// +0x9f8 `hit_time`: earliest crossing fraction in `(0, 1]`, or `-1.0` for none.
    pub hit_time: f32,
    /// +0x9fc `support_points`.
    pub support_points: [[f32; 3]; DYN_NUM_RING],
    /// +0xb64 `num_support_points`.
    pub num_support_points: usize,
    /// +0xb68 `awake`.
    pub awake: bool,
    /// +0xb69 `woke`.
    pub woke: bool,
    /// +0xbb4 `matrix`: collision matrix.
    pub matrix: SMatrix,
    /// +0xbf4 `inv_matrix`: inverse collision matrix.
    pub inv_matrix: SMatrix,
    /// +0xc34 `coll` handle identifier for dynamic collision grid insertion/erasure.
    pub coll_id: u32,
    /// Whether `coll` is currently registered in the dynamic collision grid.
    pub coll_registered: bool,
    /// +0xc80 `density`.
    pub density: f32,
    /// +0xc84 `friction`.
    pub friction: f32,
    /// +0xc88 `side_friction`.
    pub side_friction: f32,
    /// +0xc8c `restitution`.
    pub restitution: f32,
    /// +0xc90 `is_cylinder`.
    pub is_cylinder: bool,
    /// +0xc94 `radius`.
    pub radius: f32,
}

impl Default for DynObject {
    fn default() -> Self {
        Self::new()
    }
}

impl DynObject {
    /// `C_dyn_object::C_dyn_object` (GAME RVA `0x18930`, VA `0x418930`;
    /// `mafia-re` `C_dyn_object.cpp:827-831`).
    ///
    /// Sets `last_collider_frame = None` and `actor_type = ACTOR_DYN_OBJECT` (9),
    /// initializing the three `DynPart` buffers and remaining fields deterministically.
    pub fn new() -> Self {
        Self {
            actor_type: ACTOR_DYN_OBJECT,
            act_state: ACTSTATE_INACTIVE,
            actor_id: 0,
            frame: None,
            frame_actor_set: false,
            half_size: [0.0; 3],
            hit_state: 2,
            cur_part: 0,
            next_part: 1,
            corners: [[0.0; 3]; DYN_NUM_CORNERS],
            touching: [None; DYN_MAX_TOUCHING],
            num_touching: 0,
            unknown_100: false,
            sleep_delay: 0,
            tick: 0,
            contact_index: -1,
            inv_mass: 0.0,
            mass: 0.0,
            inv_inertia: [0.0; 3],
            inertia: [0.0; 3],
            parts: [DynPart::default(); DYN_NUM_PARTS],
            linear_drag: 0.32,
            angular_drag: 0.5,
            force_sum: [0.0; 3],
            torque_sum: [0.0; 3],
            in_contact: false,
            last_collider_frame: None,
            step_count: 0,
            ring_pos: [[0.0; 3]; DYN_NUM_RING],
            ring_time: [0.0; DYN_NUM_RING],
            ring_actor: [None; DYN_NUM_RING],
            ring_start: 0,
            ring_count: 0,
            prev_world_corners: [[0.0; 3]; DYN_NUM_CORNERS],
            world_corners: [[0.0; 3]; DYN_NUM_CORNERS],
            hit_contact: [0; DYN_MAX_HITS],
            hit_pos: [[0.0; 3]; DYN_MAX_HITS],
            num_hits: 0,
            hit_time: -1.0,
            support_points: [[0.0; 3]; DYN_NUM_RING],
            num_support_points: 0,
            awake: false,
            woke: false,
            matrix: SMatrix::identity(),
            inv_matrix: SMatrix::identity(),
            coll_id: 0,
            coll_registered: false,
            density: 50.0,
            friction: 0.4,
            side_friction: 2.5,
            restitution: 0.6,
            is_cylinder: false,
            radius: 0.0,
        }
    }

    /// `C_dyn_object::~C_dyn_object` (GAME RVA `0x18e00`, VA `0x418e00`;
    /// `mafia-re` `C_dyn_object.cpp:933-937`).
    ///
    /// Releases the owned `frame` reference when present, returning the remaining
    /// reference count (`None` if no frame was attached).
    pub fn destroy(&mut self) -> Option<u32> {
        if let Some(frame) = self.frame.as_mut() {
            frame.ref_count = frame.ref_count.saturating_sub(1);
            let remaining = frame.ref_count;
            if remaining == 0 {
                self.frame = None;
            }
            Some(remaining)
        } else {
            None
        }
    }

    /// `C_dyn_object::scalar deleting destructor` (GAME RVA `0x189b0`, VA `0x4189b0`;
    /// `mafia-re` `C_dyn_object.h:198-199`).
    ///
    /// Runs [`DynObject::destroy`] (`~C_dyn_object`) and returns whether the MSVC
    /// deleting-destructor flag bit (`flags & 1`) requested heap deallocation.
    pub fn scalar_deleting_destructor(&mut self, flags: u32) -> bool {
        let _ = self.destroy();
        (flags & 1) != 0
    }

    /// `C_dyn_object::WakeTouching` (GAME RVA `0x13dc0`, VA `0x413dc0`;
    /// `mafia-re` `C_dyn_object.cpp:24-36`).
    ///
    /// Wakes each sleeping dynamic object in `touching[0..num_touching]` (marking it
    /// `awake`, `ACTSTATE_ACTIVE`, and `woke`) and clears the touching list.
    pub fn wake_touching(&mut self, host: &mut impl DynWakeHost) {
        let count = self.num_touching.min(DYN_MAX_TOUCHING);
        for slot in self.touching.iter_mut().take(count) {
            if let Some(id) = slot.take() {
                if let Some(other) = host.get_dyn_object_mut(id) {
                    if !other.awake {
                        other.awake = true;
                        other.act_state = ACTSTATE_ACTIVE;
                        other.woke = true;
                    }
                }
            }
        }
        self.num_touching = 0;
    }

    /// `C_dyn_object::AddForce` (GAME RVA `0x13e30`, VA `0x413e30`;
    /// `mafia-re` `C_dyn_object.cpp:40-54`).
    ///
    /// Accumulates a world-space force and its resulting torque about the current
    /// part's centre, wakes this object and its touching list if asleep, sets
    /// `sleep_delay = 5`, and clears `in_contact`.
    pub fn add_force(&mut self, point: [f32; 3], force: [f32; 3], host: &mut impl DynWakeHost) {
        if !vec_is_finite(point) || !vec_is_finite(force) || self.cur_part >= DYN_NUM_PARTS {
            return;
        }
        let pose_pos = self.parts[self.cur_part].pose.pos;
        if !vec_is_finite(pose_pos) {
            return;
        }
        let rel = vec_sub(point, pose_pos);
        let next_force = vec_add(self.force_sum, force);
        let next_torque = vec_add(self.torque_sum, vec_cross(rel, force));
        if vec_is_finite(next_force) && vec_is_finite(next_torque) {
            self.force_sum = next_force;
            self.torque_sum = next_torque;
        }
        if !self.awake {
            self.awake = true;
            self.act_state = ACTSTATE_ACTIVE;
            self.woke = true;
            self.wake_touching(host);
        }
        self.sleep_delay = 5;
        self.in_contact = false;
    }

    /// `C_dyn_object::GetRVelMassJ` (GAME RVA `0x13f30`, VA `0x413f30`;
    /// `mafia-re` `C_dyn_object.cpp:59-75`).
    ///
    /// Computes the offset from centre `rel`, world point velocity `point_vel`,
    /// object `mass`, and angular impulse response `rot_response` along `axis`
    /// transformed through the frame's rotation matrix and inverse inertia.
    pub fn get_r_vel_mass_j(&self, point: [f32; 3], axis: [f32; 3]) -> DynRVelMassJ {
        if self.cur_part >= DYN_NUM_PARTS || !vec_is_finite(point) || !vec_is_finite(axis) {
            return DynRVelMassJ {
                rel: [0.0; 3],
                point_vel: [0.0; 3],
                mass: if self.mass.is_finite() {
                    self.mass
                } else {
                    0.0
                },
                rot_response: [0.0; 3],
            };
        }
        let part = &self.parts[self.cur_part];
        let rel = vec_sub(point, part.pose.pos);
        let point_vel = vec_add(part.velocity, vec_cross(part.rot_velocity_local, rel));
        let mut rot_matrix = self
            .frame
            .map_or_else(SMatrix::identity, |frame| frame.matrix);
        let mut inv_rot_matrix = rot_matrix;
        let _ = invert_matrix_in_place(&mut inv_rot_matrix);
        set_matrix_row(&mut rot_matrix, 3, [0.0; 3]);
        set_matrix_row(&mut inv_rot_matrix, 3, [0.0; 3]);
        let mut rot_response = vec_cross(rel, axis);
        rot_response = vec_mul_matrix(rot_response, &inv_rot_matrix);
        rot_response = vec_mul_components(rot_response, self.inv_inertia);
        rot_response = vec_mul_matrix(rot_response, &rot_matrix);
        if !vec_is_finite(rot_response) {
            rot_response = [0.0; 3];
        }
        DynRVelMassJ {
            rel,
            point_vel: sanitize_vec(point_vel),
            mass: if self.mass.is_finite() {
                self.mass
            } else {
                0.0
            },
            rot_response,
        }
    }

    /// `C_dyn_object::GetRVelMass` (GAME RVA `0x14150`, VA `0x414150`;
    /// `mafia-re` `C_dyn_object.cpp:80-88`).
    ///
    /// Returns the point offset `rel`, point velocity `point_vel`, mass, and current
    /// part's `inv_matrix` (used by `C_railway::Collide`).
    pub fn get_r_vel_mass(&self, point: [f32; 3]) -> DynRVelMass {
        if self.cur_part >= DYN_NUM_PARTS || !vec_is_finite(point) {
            return DynRVelMass {
                rel: [0.0; 3],
                point_vel: [0.0; 3],
                mass: if self.mass.is_finite() {
                    self.mass
                } else {
                    0.0
                },
                inv_matrix: SMatrix::identity(),
            };
        }
        let part = &self.parts[self.cur_part];
        let rel = vec_sub(point, part.pose.pos);
        let point_vel = vec_add(part.velocity, vec_cross(part.rot_velocity_local, rel));
        DynRVelMass {
            rel,
            point_vel: sanitize_vec(point_vel),
            mass: if self.mass.is_finite() {
                self.mass
            } else {
                0.0
            },
            inv_matrix: part.inv_matrix,
        }
    }

    /// `C_dyn_object::ContactDyn` (GAME RVA `0x14240`, VA `0x414240`;
    /// `mafia-re` `C_dyn_object.cpp:93-116`).
    ///
    /// Resolves a dynamic-vs-dynamic contact impulse on `parts[part]` and forwards the
    /// opposing collision impulse to `other` (`other->Collision` -> `other->ExternalImpuls`).
    /// Guards zero/degenerate effective mass and non-finite inputs.
    pub fn contact_dyn(
        &mut self,
        part: usize,
        normal: [f32; 3],
        point: [f32; 3],
        vel: [f32; 3],
        other: &mut DynObject,
        host: &mut impl DynWakeHost,
    ) -> bool {
        if part >= DYN_NUM_PARTS
            || other.cur_part >= DYN_NUM_PARTS
            || !vec_is_finite(normal)
            || !vec_is_finite(point)
            || !vec_is_finite(vel)
            || !self.inv_mass.is_finite()
            || !other.inv_mass.is_finite()
            || !self.restitution.is_finite()
        {
            return false;
        }
        let mine_pose_pos = self.parts[part].pose.pos;
        let mine_inv_matrix = self.parts[part].inv_matrix;
        let theirs = other.parts[other.cur_part];
        let their_rel = vec_sub(point, theirs.pose.pos);
        let their_vel = vec_add(
            vec_cross(theirs.rot_velocity_local, their_rel),
            theirs.velocity,
        );
        let rel = vec_sub(point, mine_pose_pos);
        let dv = vec_sub(vel, their_vel);
        let dv_dot_n = vec_dot(dv, normal);
        let da = vec_cross(
            vec_mul_matrix(vec_cross(their_rel, normal), &theirs.inv_matrix),
            their_rel,
        );
        let db = vec_cross(
            vec_mul_matrix(vec_cross(rel, normal), &mine_inv_matrix),
            rel,
        );
        let sum = vec_add(da, db);
        let denom = vec_dot(normal, sum) + other.inv_mass + self.inv_mass;
        if !denom.is_finite() || denom.abs() < MRG_ZERO {
            return false;
        }
        let j = dv_dot_n / denom;
        let impulse = vec_scale(normal, j);
        if !vec_is_finite(impulse) {
            return false;
        }
        let _mag = vec_magnitude(impulse);
        let push = vec_scale(impulse, -(self.restitution + 1.0));
        let mine = &mut self.parts[part];
        let new_vel = vec_add(mine.velocity, vec_scale(push, self.inv_mass));
        let new_rot = vec_add(mine.rot_velocity, vec_cross(rel, push));
        let new_rot_local = vec_mul_matrix(new_rot, &mine.inv_matrix);
        if !vec_is_finite(new_vel) || !vec_is_finite(new_rot) || !vec_is_finite(new_rot_local) {
            return false;
        }
        mine.velocity = new_vel;
        mine.rot_velocity = new_rot;
        mine.rot_velocity_local = new_rot_local;
        // Native `other->Collision(this, *point, impulse, *normal, mass, NULL)` for ACTOR_DYN_OBJECT:
        other.external_impuls(point, impulse, host);
        true
    }

    /// `C_dyn_object::ContactActor` (GAME RVA `0x14620`, VA `0x414620`;
    /// `mafia-re` `C_dyn_object.cpp:121-142`).
    ///
    /// Resolves a contact impulse against a non-`C_dyn_object` actor and delivers
    /// `other->Collision(this, point, impulse, normal, mass, NULL)`.
    /// Guards zero `speed` (avoiding `1.0 / 0.0`), zero denominator, and non-finite inputs.
    pub fn contact_actor(
        &mut self,
        part: usize,
        normal: [f32; 3],
        point: [f32; 3],
        vel: [f32; 3],
        other: &mut impl DynActorCollisionTarget,
    ) -> bool {
        if part >= DYN_NUM_PARTS
            || !vec_is_finite(normal)
            || !vec_is_finite(point)
            || !vec_is_finite(vel)
            || !self.inv_mass.is_finite()
            || !self.restitution.is_finite()
        {
            return false;
        }
        let other_vel = other.other_velocity();
        let other_inv_matrix = other.other_inv_matrix();
        if !vec_is_finite(other_vel) || !matrix_is_finite(&other_inv_matrix) {
            return false;
        }
        let mine_pose_pos = self.parts[part].pose.pos;
        let mine_inv_matrix = self.parts[part].inv_matrix;
        let rel = vec_sub(point, mine_pose_pos);
        let speed = vec_dot(vec_sub(vel, other_vel), normal);
        if !speed.is_finite() || speed.abs() < MRG_ZERO {
            return false;
        }
        let rel_x_n = vec_cross(rel, normal);
        let da = vec_cross(vec_mul_matrix(rel_x_n, &other_inv_matrix), rel);
        let db = vec_cross(vec_mul_matrix(rel_x_n, &mine_inv_matrix), rel);
        let den = vec_dot(normal, vec_add(da, db)) + (1.0 / speed) + self.inv_mass;
        if !den.is_finite() || den.abs() < MRG_ZERO {
            return false;
        }
        let j = speed / den;
        let impulse = vec_scale(normal, j);
        if !vec_is_finite(impulse) {
            return false;
        }
        let _mag = vec_magnitude(impulse);
        let push = vec_scale(impulse, -(self.restitution + 1.0));
        let mine = &mut self.parts[part];
        let new_vel = vec_add(mine.velocity, vec_scale(push, self.inv_mass));
        let new_rot = vec_add(mine.rot_velocity, vec_cross(rel, push));
        let new_rot_local = vec_mul_matrix(new_rot, &mine.inv_matrix);
        if !vec_is_finite(new_vel) || !vec_is_finite(new_rot) || !vec_is_finite(new_rot_local) {
            return false;
        }
        mine.velocity = new_vel;
        mine.rot_velocity = new_rot;
        mine.rot_velocity_local = new_rot_local;
        let safe_mass = if self.mass.is_finite() {
            self.mass
        } else {
            0.0
        };
        other.on_collision(point, impulse, normal, safe_mass);
        true
    }

    /// `C_dyn_object::ExternalImpuls` (GAME RVA `0x14950`, VA `0x414950`;
    /// `mafia-re` `C_dyn_object.cpp:147-164`).
    ///
    /// Applies a world-space impulse scaled by `-(restitution + 1.0)` (subtracted from
    /// linear/angular velocity), updates `rot_velocity_local`, wakes the object and its
    /// touching list if asleep, sets `sleep_delay = 5`, and clears `in_contact`.
    pub fn external_impuls(
        &mut self,
        point: [f32; 3],
        impulse: [f32; 3],
        host: &mut impl DynWakeHost,
    ) {
        if self.cur_part >= DYN_NUM_PARTS
            || !vec_is_finite(point)
            || !vec_is_finite(impulse)
            || !self.inv_mass.is_finite()
            || !self.restitution.is_finite()
        {
            return;
        }
        let part = &mut self.parts[self.cur_part];
        let rel = vec_sub(point, part.pose.pos);
        let push = vec_scale(impulse, -(self.restitution + 1.0));
        let new_vel = vec_sub(part.velocity, vec_scale(push, self.inv_mass));
        let new_rot = vec_sub(part.rot_velocity, vec_cross(rel, push));
        let new_rot_local = vec_mul_matrix(new_rot, &part.inv_matrix);
        if vec_is_finite(new_vel) && vec_is_finite(new_rot) && vec_is_finite(new_rot_local) {
            part.velocity = new_vel;
            part.rot_velocity = new_rot;
            part.rot_velocity_local = new_rot_local;
        }
        if !self.awake {
            self.awake = true;
            self.act_state = ACTSTATE_ACTIVE;
            self.woke = true;
            self.wake_touching(host);
        }
        self.sleep_delay = 5;
        self.in_contact = false;
    }

    /// `C_dyn_object::CalcForces` (GAME RVA `0x14ff0`, VA `0x414ff0`;
    /// `mafia-re` `C_dyn_object.cpp:228-277`).
    ///
    /// Computes force and torque on `parts[part]` from accumulated `force_sum`/`torque_sum`,
    /// gravity, linear/angular drag, and (when `in_contact`) contact friction, support-point
    /// torques, and rotational friction damping. Guards zero kinetic energy, zero
    /// `half_size.x`, out-of-range `contact_index`, and `num_support_points` bounds.
    pub fn calc_forces(&mut self, part: usize) {
        if part >= DYN_NUM_PARTS {
            return;
        }
        let mass = if self.mass.is_finite() {
            self.mass
        } else {
            0.0
        };
        let linear_drag = if self.linear_drag.is_finite() {
            self.linear_drag
        } else {
            0.0
        };
        let angular_drag = if self.angular_drag.is_finite() {
            self.angular_drag
        } else {
            0.0
        };
        let friction = if self.friction.is_finite() {
            self.friction
        } else {
            0.0
        };
        let side_friction = if self.side_friction.is_finite() {
            self.side_friction
        } else {
            0.0
        };
        let frame_up = self
            .frame
            .map_or([0.0, 1.0, 0.0], |frame| matrix_row(&frame.matrix, 1));

        let p = &mut self.parts[part];
        p.force = self.force_sum;
        p.torque = self.torque_sum;
        p.force = vec_add(p.force, vec_scale(DYN_GRAVITY, mass));
        p.force = vec_add(p.force, vec_scale(p.velocity, -linear_drag * mass));
        let torque_drag = -angular_drag;
        let ang_mom = vec_mul_components(p.rot_velocity_local, self.inertia);
        p.torque = vec_add(p.torque, vec_scale(ang_mom, torque_drag));

        if self.in_contact {
            let mut v = p.velocity;
            let mut d = [0.0_f32; 3];
            let mut axis = false;
            if self.is_cylinder {
                d = frame_up;
                let contact_idx = usize::try_from(self.contact_index)
                    .ok()
                    .filter(|&idx| idx < DYN_NUM_RING);
                axis = match contact_idx {
                    None => true,
                    Some(idx) => {
                        let angle = f64::from(vec_angle_to(d, self.ring_pos[idx]));
                        let half_pi = f64::from(std::f32::consts::PI) / 2.0;
                        (angle - half_pi).abs() <= std::f64::consts::PI / 10.0
                    }
                };
            }
            let fr = if axis {
                vec_normalize(&mut d);
                let mut fr = vec_scale(d, vec_dot(v, d));
                let mut n = fr;
                vec_normalize(&mut n);
                let f = -DYN_GRAVITY[1] * mass;
                fr = vec_scale(n, f * friction);
                let c = vec_cross(v, d);
                let e = vec_cross(c, d);
                let mut n2 = e;
                vec_normalize(&mut n2);
                let t = vec_scale(n2, vec_dot(v, n2));
                if self.half_size[0].is_finite() && self.half_size[0].abs() >= MRG_ZERO {
                    let side_scale = (0.01 / self.half_size[0]) * side_friction * f;
                    if side_scale.is_finite() {
                        fr = vec_add(fr, vec_scale(t, side_scale));
                    }
                }
                fr
            } else {
                vec_normalize(&mut v);
                let f = -DYN_GRAVITY[1] * mass;
                vec_scale(v, f * friction)
            };
            if vec_is_finite(fr) {
                p.force = vec_sub(p.force, fr);
                let support_count = self.num_support_points.min(DYN_NUM_RING);
                if support_count > 0 {
                    let fr_share = vec_scale(fr, 1.0 / (support_count as f32));
                    for sp in self.support_points.iter().take(support_count) {
                        let arm = vec_sub(*sp, p.pose.pos);
                        p.torque = vec_sub(p.torque, vec_cross(arm, fr_share));
                    }
                }
            }
            let rot_ke = vec_dot(ang_mom, p.rot_velocity_local) * 0.5;
            let lin_ke = vec_dot(p.velocity, p.velocity) * mass * 0.5;
            let ratio = if !lin_ke.is_finite() || lin_ke.abs() < MRG_ZERO {
                if rot_ke.is_finite() && rot_ke > 0.0 {
                    10.0
                } else {
                    0.1
                }
            } else {
                let raw = rot_ke / lin_ke;
                if raw.is_nan() {
                    0.1
                } else {
                    raw.clamp(0.1, 10.0)
                }
            };
            let s = ratio * angular_drag * friction * -30.0;
            if s.is_finite() {
                p.torque = vec_add(p.torque, vec_scale(ang_mom, s));
            }
        }
        p.force = sanitize_vec(p.force);
        p.torque = sanitize_vec(p.torque);
    }

    /// `C_dyn_object::RotateMatrix` (GAME RVA `0x15b60`, VA `0x415b60`;
    /// `mafia-re` `C_dyn_object.cpp:284-291`).
    ///
    /// Advances each basis row `i` of `src` by `(rot × src_row_i) * dt` into `dst`.
    /// Preserves row 3 and column 3 of `dst`; copies `src`'s 3x3 unchanged if `rot` or `dt`
    /// is non-finite.
    pub fn rotate_matrix(dst: &mut SMatrix, src: &SMatrix, rot: [f32; 3], dt: f32) {
        if !vec_is_finite(rot) || !dt.is_finite() {
            for i in 0..3 {
                for j in 0..3 {
                    dst.elements[i * 4 + j] = src.elements[i * 4 + j];
                }
            }
            return;
        }
        let s = src.elements;
        for i in 0..3 {
            let base = i * 4;
            let m0 = s[base];
            let m1 = s[base + 1];
            let m2 = s[base + 2];
            dst.elements[base] = m0 + (m2 * rot[1] - rot[2] * m1) * dt;
            dst.elements[base + 1] = m1 + (m0 * rot[2] - m2 * rot[0]) * dt;
            dst.elements[base + 2] = m2 + (rot[0] * m1 - m0 * rot[1]) * dt;
        }
    }

    /// `C_dyn_object::TransposeRot` (GAME RVA `0x15bd0`, VA `0x415bd0`;
    /// `mafia-re` `C_dyn_object.cpp:294-313`).
    ///
    /// Returns the transpose of `m`'s upper-left 3x3 rotation block with zero translation
    /// and homogeneous column `[0, 0, 0, 1]`.
    pub fn transpose_rot(m: &SMatrix) -> SMatrix {
        let e = m.elements;
        SMatrix {
            elements: [
                e[0], e[4], e[8], 0.0, e[1], e[5], e[9], 0.0, e[2], e[6], e[10], 0.0, 0.0, 0.0,
                0.0, 1.0,
            ],
        }
    }

    /// `C_dyn_object::Orthonormalize` (GAME RVA `0x15c60`, VA `0x415c60`;
    /// `mafia-re` `C_dyn_object.cpp:318-331`).
    ///
    /// Orthonormalizes rows 0, 1, 2 in place: normalizes row 0 (`x`), sets `z = norm(x × y)`,
    /// and sets `y = norm(z × x)`. Falls back cleanly to a valid right-handed orthonormal basis
    /// when rows 0 and 1 are non-finite or collinear.
    pub fn orthonormalize(m: &mut SMatrix) {
        let mut x = matrix_row(m, 0);
        let mut y = matrix_row(m, 1);
        if !vec_is_finite(x) || !vec_is_finite(y) {
            set_matrix_row(m, 0, [1.0, 0.0, 0.0]);
            set_matrix_row(m, 1, [0.0, 1.0, 0.0]);
            set_matrix_row(m, 2, [0.0, 0.0, 1.0]);
            return;
        }
        vec_normalize(&mut x);
        let mut z = vec_cross(x, y);
        if vec_square(z) < MRG_ZERO {
            // Degenerate / collinear input: pick a fallback axis not parallel to x.
            let fallback = if x[0].abs() < 0.9 {
                [1.0, 0.0, 0.0]
            } else {
                [0.0, 1.0, 0.0]
            };
            z = vec_cross(x, fallback);
        }
        vec_normalize(&mut z);
        y = vec_cross(z, x);
        vec_normalize(&mut y);
        set_matrix_row(m, 0, x);
        set_matrix_row(m, 1, y);
        set_matrix_row(m, 2, z);
    }

    /// `C_dyn_object::IntegrateStep` (GAME RVA `0x160e0`, VA `0x4160e0`;
    /// `mafia-re` `C_dyn_object.cpp:337-357`).
    ///
    /// Integrates position, orientation, linear/angular velocity from `parts[cur_part]`
    /// to `parts[next_part]` over `dt`, clamps matrices, orthonormalizes orientation,
    /// rebuilds `next.inv_matrix`, and computes `next.rot_velocity_local`.
    pub fn integrate_step(&mut self, dt: f32) {
        if !dt.is_finite()
            || self.cur_part >= DYN_NUM_PARTS
            || self.next_part >= DYN_NUM_PARTS
            || !self.inv_mass.is_finite()
            || !vec_is_finite(self.inv_inertia)
        {
            return;
        }
        let cur = self.parts[self.cur_part];
        let mut next = self.parts[self.next_part];

        next.pose.pos = sanitize_vec(vec_add(cur.pose.pos, vec_scale(cur.velocity, dt)));
        Self::rotate_matrix(
            &mut next.pose.matrix,
            &cur.pose.matrix,
            cur.rot_velocity_local,
            dt,
        );
        next.velocity = sanitize_vec(vec_add(
            vec_scale(cur.force, dt * self.inv_mass),
            cur.velocity,
        ));
        next.rot_velocity = sanitize_vec(vec_add(vec_scale(cur.torque, dt), cur.rot_velocity));

        self.step_count = self.step_count.wrapping_add(1);
        if self.step_count % 3 == 0 {
            Self::clamp_matrix(&mut next.pose.matrix);
        }
        Self::orthonormalize(&mut next.pose.matrix);
        Self::clamp_matrix(&mut next.inv_matrix);

        let rot = next.pose.matrix;
        for i in 0..3 {
            let r00 = rot.elements[0];
            let r01 = rot.elements[1];
            let r02 = rot.elements[2];
            let r10 = rot.elements[4];
            let r11 = rot.elements[5];
            let r12 = rot.elements[6];
            let r20 = rot.elements[8];
            let r21 = rot.elements[9];
            let r22 = rot.elements[10];

            let r0i = rot.elements[i];
            let r1i = rot.elements[4 + i];
            let r2i = rot.elements[8 + i];

            next.inv_matrix.elements[i * 4] =
                (r20 * r2i + r00 * r0i + r10 * r1i) * self.inv_inertia[0];
            next.inv_matrix.elements[i * 4 + 1] =
                (r21 * r2i + r11 * r1i + r01 * r0i) * self.inv_inertia[1];
            next.inv_matrix.elements[i * 4 + 2] =
                (r02 * r0i + r22 * r2i + r12 * r1i) * self.inv_inertia[2];
        }
        next.rot_velocity_local = sanitize_vec(vec_mul_matrix(next.rot_velocity, &next.inv_matrix));
        self.parts[self.next_part] = next;
    }

    /// `C_dyn_object::ApplyContact` (GAME RVA `0x16360`, VA `0x416360`;
    /// `mafia-re` `C_dyn_object.cpp:364-384`).
    ///
    /// Applies a static-plane contact impulse to `parts[part]`, returning `false` when the
    /// resulting impulse magnitude is `< 1e-8` (or when inputs / effective mass are degenerate).
    pub fn apply_contact(
        &mut self,
        part: usize,
        normal: [f32; 3],
        point: [f32; 3],
        vel: [f32; 3],
    ) -> bool {
        if part >= DYN_NUM_PARTS
            || !vec_is_finite(normal)
            || !vec_is_finite(point)
            || !vec_is_finite(vel)
            || !self.inv_mass.is_finite()
            || !self.restitution.is_finite()
        {
            return false;
        }
        let p = &mut self.parts[part];
        let rel = vec_sub(point, p.pose.pos);
        let num = -(vec_dot(vel, normal) * (self.restitution + 1.0));
        let t = vec_cross(rel, normal);
        let denom =
            vec_dot(vec_cross(vec_mul_matrix(t, &p.inv_matrix), rel), normal) + self.inv_mass;
        if !denom.is_finite() || denom.abs() < MRG_ZERO {
            return false;
        }
        let j = num / denom;
        let imp = vec_scale(normal, j);
        if !vec_is_finite(imp) {
            return false;
        }
        let result = vec_magnitude(imp) >= MRG_ZERO;
        let new_vel = vec_add(p.velocity, vec_scale(imp, self.inv_mass));
        let new_rot = vec_add(p.rot_velocity, vec_cross(rel, imp));
        let new_rot_local = vec_mul_matrix(new_rot, &p.inv_matrix);
        if !vec_is_finite(new_vel) || !vec_is_finite(new_rot) || !vec_is_finite(new_rot_local) {
            return false;
        }
        p.velocity = new_vel;
        p.rot_velocity = new_rot;
        p.rot_velocity_local = new_rot_local;
        result
    }

    /// `C_dyn_object::AddContact` (GAME RVA `0x16590`, VA `0x416590`;
    /// `mafia-re` `C_dyn_object.cpp:390-414`).
    ///
    /// Inserts or deduplicates a contact plane `(pos, time, act)` into the 30-entry ring
    /// buffer, returning its ring index (or `-1` if `pos`/`time` is non-finite).
    pub fn add_contact(&mut self, pos: [f32; 3], time: f32, act: Option<DynRingActor>) -> i32 {
        if !vec_is_finite(pos) || !time.is_finite() {
            return -1;
        }
        self.ring_start %= DYN_NUM_RING;
        self.ring_count = self.ring_count.min(DYN_NUM_RING);

        let mut free_index: Option<usize> = None;
        let mut index = self.ring_start;
        for _ in 0..self.ring_count {
            let diff = vec_sub(self.ring_pos[index], pos);
            if f64::from(vec_dot(diff, diff)) < 0.0001
                && f64::from((self.ring_time[index] - time).abs()) < 0.01
            {
                return index as i32;
            }
            let p = self.ring_pos[index];
            if p[0] == 0.0 && p[1] == 0.0 && p[2] == 0.0 {
                free_index = Some(index);
            }
            index = (index + 1) % DYN_NUM_RING;
        }
        let target = match free_index {
            Some(idx) => idx,
            None => {
                let idx = (self.ring_start + self.ring_count) % DYN_NUM_RING;
                self.ring_count += 1;
                if self.ring_count > DYN_NUM_RING {
                    self.ring_count = DYN_NUM_RING;
                    self.ring_start = (self.ring_start + 1) % DYN_NUM_RING;
                }
                idx
            }
        };
        self.ring_pos[target] = pos;
        self.ring_time[target] = time;
        self.ring_actor[target] = act;
        target as i32
    }

    /// `C_dyn_object::RemoveContact` (GAME RVA `0x166f0`, VA `0x4166f0`;
    /// `mafia-re` `C_dyn_object.cpp:418-426`).
    ///
    /// Marks the active ring slot matching `index` as free by zeroing `ring_pos[index]`.
    pub fn remove_contact(&mut self, index: i32) {
        if index < 0 || index >= DYN_NUM_RING as i32 {
            return;
        }
        let target = index as usize;
        self.ring_start %= DYN_NUM_RING;
        let count = self.ring_count.min(DYN_NUM_RING);
        let mut i = self.ring_start;
        for _ in 0..count {
            if i == target {
                self.ring_pos[i] = [0.0; 3];
            }
            i = (i + 1) % DYN_NUM_RING;
        }
    }

    /// `C_dyn_object::TestOBB` (GAME RVA `0x16e20`, VA `0x416e20`;
    /// `mafia-re` `C_dyn_object.cpp:494-551`).
    ///
    /// Runs the 15-axis Gottschalk OBB separating-axis test (`rot` = B in A's frame,
    /// `dist` = centre offset in A's frame, `half_a`, `half_b` = half-extents).
    /// Returns `1` on overlap and `0` on separation. Guards NaN/Inf inputs and
    /// near-parallel edge-cross degeneracies (`|A_i × B_j|² <= 1e-12`).
    pub fn test_obb(rot: &SMatrix, dist: [f32; 3], half_a: [f32; 3], half_b: [f32; 3]) -> i32 {
        if !matrix_3x3_is_finite(rot)
            || !vec_is_finite(dist)
            || !vec_is_finite(half_a)
            || !vec_is_finite(half_b)
        {
            return 0;
        }
        let r00 = rot.elements[0];
        let r01 = rot.elements[1];
        let r02 = rot.elements[2];
        let r10 = rot.elements[4];
        let r11 = rot.elements[5];
        let r12 = rot.elements[6];
        let r20 = rot.elements[8];
        let r21 = rot.elements[9];
        let r22 = rot.elements[10];

        let a00 = r00.abs();
        let a01 = r01.abs();
        let a02 = r02.abs();
        let a10 = r10.abs();
        let a11 = r11.abs();
        let a12 = r12.abs();
        let a20 = r20.abs();
        let a21 = r21.abs();
        let a22 = r22.abs();

        let ha = [half_a[0].abs(), half_a[1].abs(), half_a[2].abs()];
        let hb = [half_b[0].abs(), half_b[1].abs(), half_b[2].abs()];

        // 1. A0
        if dist[0].abs() > a01 * hb[1] + a02 * hb[2] + a00 * hb[0] + ha[0] {
            return 0;
        }
        // 2. B0
        if (r00 * dist[0] + dist[2] * r20 + dist[1] * r10).abs()
            > a10 * ha[1] + a20 * ha[2] + a00 * ha[0] + hb[0]
        {
            return 0;
        }
        // 3. A1
        if dist[1].abs() > a11 * hb[1] + a12 * hb[2] + a10 * hb[0] + ha[1] {
            return 0;
        }
        // 4. A2
        if dist[2].abs() > a22 * hb[2] + a21 * hb[1] + a20 * hb[0] + ha[2] {
            return 0;
        }
        // 5. B1
        if (dist[2] * r21 + dist[1] * r11 + dist[0] * r01).abs()
            > a11 * ha[1] + a21 * ha[2] + a01 * ha[0] + hb[1]
        {
            return 0;
        }
        // 6. B2
        if (dist[2] * r22 + dist[1] * r12 + dist[0] * r02).abs()
            > a22 * ha[2] + a12 * ha[1] + a02 * ha[0] + hb[2]
        {
            return 0;
        }
        // 7. A0 x B0 (cross axis norm^2 = r10^2 + r20^2)
        if r10 * r10 + r20 * r20 > SAT_CROSS_EPS_SQ
            && (dist[2] * r10 - dist[1] * r20).abs()
                > a10 * ha[2] + a01 * hb[2] + a02 * hb[1] + a20 * ha[1]
        {
            return 0;
        }
        // 8. A0 x B1 (cross axis norm^2 = r11^2 + r21^2)
        if r11 * r11 + r21 * r21 > SAT_CROSS_EPS_SQ
            && (dist[2] * r11 - dist[1] * r21).abs()
                > a11 * ha[2] + a21 * ha[1] + a00 * hb[2] + a02 * hb[0]
        {
            return 0;
        }
        // 9. A0 x B2 (cross axis norm^2 = r12^2 + r22^2)
        if r12 * r12 + r22 * r22 > SAT_CROSS_EPS_SQ
            && (dist[2] * r12 - dist[1] * r22).abs()
                > a22 * ha[1] + a12 * ha[2] + a00 * hb[1] + a01 * hb[0]
        {
            return 0;
        }
        // 10. A1 x B0 (cross axis norm^2 = r00^2 + r20^2)
        if r00 * r00 + r20 * r20 > SAT_CROSS_EPS_SQ
            && (dist[0] * r20 - dist[2] * r00).abs()
                > a11 * hb[2] + a12 * hb[1] + a00 * ha[2] + a20 * ha[0]
        {
            return 0;
        }
        // 11. A1 x B1 (cross axis norm^2 = r01^2 + r21^2)
        if r01 * r01 + r21 * r21 > SAT_CROSS_EPS_SQ
            && (dist[0] * r21 - dist[2] * r01).abs()
                > a10 * hb[2] + a01 * ha[2] + a21 * ha[0] + a12 * hb[0]
        {
            return 0;
        }
        // 12. A1 x B2 (cross axis norm^2 = r02^2 + r22^2)
        if r02 * r02 + r22 * r22 > SAT_CROSS_EPS_SQ
            && (dist[0] * r22 - dist[2] * r02).abs()
                > a10 * hb[1] + a02 * ha[2] + a22 * ha[0] + a11 * hb[0]
        {
            return 0;
        }
        // 13. A2 x B0 (cross axis norm^2 = r00^2 + r10^2)
        if r00 * r00 + r10 * r10 > SAT_CROSS_EPS_SQ
            && (dist[1] * r00 - dist[0] * r10).abs()
                > a22 * hb[1] + a21 * hb[2] + a00 * ha[1] + a10 * ha[0]
        {
            return 0;
        }
        // 14. A2 x B1 (cross axis norm^2 = r01^2 + r11^2)
        if r01 * r01 + r11 * r11 > SAT_CROSS_EPS_SQ
            && (dist[1] * r01 - dist[0] * r11).abs()
                > a01 * ha[1] + a20 * hb[2] + a11 * ha[0] + a22 * hb[0]
        {
            return 0;
        }
        // 15. A2 x B2 (cross axis norm^2 = r02^2 + r12^2)
        if r02 * r02 + r12 * r12 > SAT_CROSS_EPS_SQ
            && (dist[1] * r02 - dist[0] * r12).abs()
                > a02 * ha[1] + a20 * hb[1] + a12 * ha[0] + a21 * hb[0]
        {
            return 0;
        }
        1
    }

    /// `C_dyn_object::BoxesOverlap` (GAME RVA `0x17350`, VA `0x417350`;
    /// `mafia-re` `C_dyn_object.cpp:560-593`).
    ///
    /// Tests whether this object's OBB and `other`'s OBB overlap after removing translation
    /// and frame scale, matching the native `TestOBB` call. Guards missing frames and zero
    /// scale components.
    pub fn boxes_overlap(&self, other: &DynObject) -> i32 {
        let frame1 = match self.frame {
            Some(f) => f,
            None => return 0,
        };
        let frame2 = match other.frame {
            Some(f) => f,
            None => return 0,
        };
        let mut m1 = frame1.matrix;
        let mut m2 = frame2.matrix;
        let pos2 = matrix_row(&m2, 3);
        let pos1 = matrix_row(&m1, 3);
        set_matrix_row(&mut m1, 3, [0.0; 3]);
        set_matrix_row(&mut m2, 3, [0.0; 3]);

        // Native reads `frame->GetScale()` for both m1 and m2 (`C_dyn_object.cpp:568,574`).
        let scale1 = frame1.scale;
        if scale1 != [1.0, 1.0, 1.0] {
            divide_matrix_rows_by_scale(&mut m1, scale1);
        }
        let scale2 = frame1.scale;
        if scale2 != [1.0, 1.0, 1.0] {
            divide_matrix_rows_by_scale(&mut m2, scale2);
        }

        let mut rel = m1;
        rel.elements[1] = m1.elements[4];
        rel.elements[2] = m1.elements[8];
        rel.elements[4] = m1.elements[1];
        rel.elements[6] = m1.elements[9];
        rel.elements[8] = m1.elements[2];
        rel.elements[9] = m1.elements[6];
        rel = mul_affine(&rel, &m2);

        let dist = vec_mul_matrix(vec_sub(pos2, pos1), &m1);
        Self::test_obb(&rel, dist, self.half_size, other.half_size)
    }

    /// `C_dyn_object::FindContacts` (GAME RVA `0x17860`, VA `0x417860`;
    /// `mafia-re` `C_dyn_object.cpp:618-761`).
    ///
    /// Tests corners of `parts[part]` against every active plane in the contact ring:
    /// - Returns `3` with `scratch.push_offset` when a corner already lay behind a plane
    ///   within `0.4` units (checking `overlap_oracle` for dynamic/car actors).
    /// - Returns `0` with earliest crossing time in `hit_time` and crossings appended to
    ///   `scratch` (`hits_n` capped at `DYN_MAX_HIT_LIST`).
    /// - Returns `1` with resting contacts in `hit_contact`/`hit_pos` (`num_hits` capped
    ///   at `DYN_MAX_HITS`).
    /// - Returns `2` when no contact or crossing was found.
    pub fn find_contacts(
        &mut self,
        part: usize,
        scratch: &mut DynContactScratch,
        overlap_oracle: &impl DynOverlapOracle,
    ) -> i32 {
        self.hit_state = 2;
        if self.ring_count == 0 || part >= DYN_NUM_PARTS {
            return self.hit_state;
        }
        self.ring_start %= DYN_NUM_RING;
        let ring_count = self.ring_count.min(DYN_NUM_RING);
        self.hit_time = -1.0;
        self.num_hits = 0;
        scratch.hits_n = 0;
        let mut last_corner: i32 = -1;
        let p = self.parts[part];
        let cur_pose_pos = if self.cur_part < DYN_NUM_PARTS {
            self.parts[self.cur_part].pose.pos
        } else {
            p.pose.pos
        };

        if !self.is_cylinder {
            for i in 0..DYN_NUM_CORNERS {
                let mut idx = self.ring_start;
                for _ in 0..ring_count {
                    let normal = self.ring_pos[idx];
                    let plane_d = self.ring_time[idx];
                    if normal != [0.0, 0.0, 0.0] && vec_is_finite(normal) && plane_d.is_finite() {
                        let dist = vec_dot(normal, self.world_corners[i]) + plane_d;
                        if dist.is_finite() && dist < -0.001 {
                            let dist_prev = vec_dot(normal, self.prev_world_corners[i]) + plane_d;
                            if dist_prev.is_finite() {
                                if dist_prev < -0.001 {
                                    let skip_overlap = match self.ring_actor[idx] {
                                        Some(other)
                                            if other.actor_type == ACTOR_DYN_OBJECT
                                                || other.actor_type == ACTOR_CAR =>
                                        {
                                            !overlap_oracle.boxes_overlap(self, other)
                                        }
                                        _ => false,
                                    };
                                    if !skip_overlap && f64::from(dist_prev) >= -0.4 {
                                        scratch.push_offset = vec_scale(normal, dist_prev);
                                        self.hit_state = 3;
                                        return self.hit_state;
                                    }
                                } else {
                                    self.hit_state = 0;
                                    if scratch.hits_n < DYN_MAX_HIT_LIST {
                                        scratch.hits_corner_idx[scratch.hits_n] = i;
                                        scratch.hits_ring_indices[scratch.hits_n] = idx;
                                        scratch.hits_n += 1;
                                    }
                                    let t = if dist_prev >= 0.001 {
                                        let span = dist_prev - dist;
                                        if span > MRG_ZERO {
                                            dist_prev / span
                                        } else {
                                            0.000_01
                                        }
                                    } else {
                                        0.000_01
                                    };
                                    if t < self.hit_time || self.hit_time == -1.0 {
                                        self.hit_time = t;
                                    }
                                }
                            }
                        } else if dist.is_finite() && dist < 0.001 && self.hit_state != 0 {
                            let rel = vec_sub(self.world_corners[i], p.pose.pos);
                            let v = vec_add(vec_cross(p.rot_velocity_local, rel), p.velocity);
                            if vec_dot(v, normal) < 0.0 {
                                self.hit_state = 1;
                                if last_corner != i as i32 && self.num_hits < DYN_MAX_HITS {
                                    self.hit_contact[self.num_hits] = idx as i32;
                                    last_corner = i as i32;
                                    self.hit_pos[self.num_hits] = self.world_corners[i];
                                    self.num_hits += 1;
                                }
                            }
                        }
                    }
                    idx = (idx + 1) % DYN_NUM_RING;
                }
            }
        } else {
            let mut transposed = false;
            let mut rot = SMatrix::identity();
            for i in 0..2 {
                let mut idx = self.ring_start;
                for _ in 0..ring_count {
                    let normal = self.ring_pos[idx];
                    let plane_d = self.ring_time[idx];
                    if normal != [0.0, 0.0, 0.0] && vec_is_finite(normal) && plane_d.is_finite() {
                        let point = cylinder_surface_point(
                            self.world_corners[i],
                            p.pose.pos,
                            normal,
                            self.half_size[0],
                        );
                        let dist = vec_dot(point, normal) + plane_d;
                        if dist.is_finite() && dist < -0.001 {
                            let point_prev = cylinder_surface_point(
                                self.prev_world_corners[i],
                                cur_pose_pos,
                                normal,
                                self.half_size[0],
                            );
                            let dist_prev = vec_dot(point_prev, normal) + plane_d;
                            if dist_prev.is_finite() {
                                if dist_prev < -0.001 {
                                    let skip_overlap = match self.ring_actor[idx] {
                                        Some(other)
                                            if other.actor_type == ACTOR_DYN_OBJECT
                                                || other.actor_type == ACTOR_CAR =>
                                        {
                                            !overlap_oracle.boxes_overlap(self, other)
                                        }
                                        _ => false,
                                    };
                                    if !skip_overlap && f64::from(dist_prev) >= -0.4 {
                                        scratch.push_offset = vec_scale(normal, dist_prev);
                                        self.hit_state = 3;
                                        return self.hit_state;
                                    }
                                } else {
                                    self.hit_state = 0;
                                    if scratch.hits_n < DYN_MAX_HIT_LIST {
                                        scratch.hits_ring_indices[scratch.hits_n] = idx;
                                        scratch.hits_corner_idx[scratch.hits_n] = i;
                                        scratch.hits_n += 1;
                                    }
                                    let t = if dist_prev >= 0.001 {
                                        let span = dist_prev - dist;
                                        if span > MRG_ZERO {
                                            dist_prev / span
                                        } else {
                                            0.05
                                        }
                                    } else {
                                        0.05
                                    };
                                    if t < self.hit_time || self.hit_time == -1.0 {
                                        self.hit_time = t;
                                    }
                                }
                            }
                        } else if dist.is_finite() && dist < 0.001 && self.hit_state != 0 {
                            let rel_hit = vec_sub(point, p.pose.pos);
                            if !transposed {
                                transposed = true;
                                rot = Self::transpose_rot(&p.pose.matrix);
                            }
                            let mut v = vec_rotate_by_matrix(p.rot_velocity_local, &rot);
                            v[1] = 0.0;
                            v = vec_rotate_by_matrix(v, &p.pose.matrix);
                            v = vec_add(vec_cross(v, rel_hit), p.velocity);
                            if vec_dot(v, normal) < 0.0 {
                                self.hit_state = 1;
                                if last_corner != i as i32 && self.num_hits < DYN_MAX_HITS {
                                    self.hit_contact[self.num_hits] = idx as i32;
                                    last_corner = i as i32;
                                    self.hit_pos[self.num_hits] = point;
                                    self.num_hits += 1;
                                }
                            }
                        }
                    }
                    idx = (idx + 1) % DYN_NUM_RING;
                }
            }
        }
        self.hit_state
    }

    /// `C_dyn_object::ResolveContacts` (GAME RVA `0x183f0`, VA `0x4183f0`;
    /// `mafia-re` `C_dyn_object.cpp:766-824`).
    ///
    /// Re-evaluates the plane crossings collected in `scratch` at `parts[part]`'s updated
    /// pose, populating `hit_contact`/`hit_pos` for corners moving into their plane and
    /// returning `hit_state` (`1` if any contact was found, else `2`).
    pub fn resolve_contacts(&mut self, part: usize, scratch: &DynContactScratch) -> i32 {
        self.hit_state = 2;
        let mut last_corner: i32 = -1;
        self.num_hits = 0;
        if part >= DYN_NUM_PARTS {
            return self.hit_state;
        }
        let p = self.parts[part];
        let rot = if self.is_cylinder {
            Self::transpose_rot(&p.pose.matrix)
        } else {
            SMatrix::identity()
        };
        let count = scratch.hits_n.min(DYN_MAX_HIT_LIST);
        for k in 0..count {
            let idx = scratch.hits_ring_indices[k];
            let c = scratch.hits_corner_idx[k];
            if idx >= DYN_NUM_RING || c >= DYN_NUM_CORNERS {
                continue;
            }
            let normal = self.ring_pos[idx];
            let plane_d = self.ring_time[idx];
            if !vec_is_finite(normal) || !plane_d.is_finite() {
                continue;
            }
            if !self.is_cylinder {
                let dist = plane_d + vec_dot(normal, self.world_corners[c]);
                if dist.is_finite() && dist < 0.001 {
                    let rel = vec_sub(self.world_corners[c], p.pose.pos);
                    let v = vec_add(vec_cross(p.rot_velocity_local, rel), p.velocity);
                    if vec_dot(v, normal) < 0.0 {
                        self.hit_state = 1;
                        if last_corner != c as i32 && self.num_hits < DYN_MAX_HITS {
                            self.hit_contact[self.num_hits] = idx as i32;
                            last_corner = c as i32;
                            self.hit_pos[self.num_hits] = self.world_corners[c];
                            self.num_hits += 1;
                        }
                    }
                }
            } else {
                let point = cylinder_surface_point(
                    self.world_corners[c],
                    p.pose.pos,
                    normal,
                    self.half_size[0],
                );
                let dist = vec_dot(point, normal) + plane_d;
                if dist.is_finite() && dist < 0.001 {
                    let rel_hit = vec_sub(point, p.pose.pos);
                    let mut v = vec_rotate_by_matrix(p.rot_velocity_local, &rot);
                    v[1] = 0.0;
                    v = vec_rotate_by_matrix(v, &p.pose.matrix);
                    let vel = vec_add(p.velocity, vec_cross(v, rel_hit));
                    if vec_dot(vel, normal) < 0.0 {
                        self.hit_state = 1;
                        if last_corner != c as i32 && self.num_hits < DYN_MAX_HITS {
                            self.hit_contact[self.num_hits] = idx as i32;
                            last_corner = c as i32;
                            self.hit_pos[self.num_hits] = point;
                            self.num_hits += 1;
                        }
                    }
                }
            }
        }
        self.hit_state
    }

    /// `C_dyn_object::InitMass` (GAME RVA `0x18ab0`, VA `0x418ab0`;
    /// `mafia-re` `C_dyn_object.cpp:883-930`).
    ///
    /// Clamps material factors to positive defaults, computes scaled `half_size`, `mass`
    /// (minimum `0.1`), `inv_mass`, `inertia`, and `inv_inertia` for either a box or a
    /// cylinder. Guards degenerate zero bounding boxes / scales so `inv_inertia` never
    /// divides by zero or produces `Inf`/`NaN`.
    pub fn init_mass(&mut self) {
        if !self.density.is_finite() || self.density <= 0.0 {
            self.density = 1.0;
        }
        if !self.friction.is_finite() || self.friction <= 0.0 {
            self.friction = 0.1;
        }
        if !self.restitution.is_finite() || self.restitution <= 0.0 {
            self.restitution = 0.1;
        }
        if !self.side_friction.is_finite() || self.side_friction <= 0.0 {
            self.side_friction = 0.1;
        }

        let (bbox_min, bbox_max, scale) = match self.frame {
            Some(frame) => (frame.bbox_min, frame.bbox_max, frame.scale),
            None => ([0.0; 3], [0.0; 3], [1.0; 3]),
        };
        let hx = (bbox_max[0] - bbox_min[0]) * scale[0] * 0.5;
        let hy = (bbox_max[1] - bbox_min[1]) * scale[1] * 0.5;
        let hz = (bbox_max[2] - bbox_min[2]) * scale[2] * 0.5;
        self.half_size = [
            if hx.is_finite() { hx } else { 0.0 },
            if hy.is_finite() { hy } else { 0.0 },
            if hz.is_finite() { hz } else { 0.0 },
        ];

        if self.is_cylinder {
            let avg = self.half_size[0] + (self.half_size[2] - self.half_size[0]) * 0.5;
            self.half_size[0] = avg;
            self.half_size[2] = avg;
            let mut m = self.half_size[1]
                * self.half_size[0]
                * self.half_size[0]
                * self.density
                * (2.0 * std::f32::consts::PI);
            if !m.is_finite() || m < 0.1 {
                m = 0.1;
            }
            self.inv_mass = 1.0 / m;
            self.mass = m;
            let t = 3.0 * (self.half_size[0] * self.half_size[0]);
            let ix_denom = (self.half_size[1] * self.half_size[1] * 4.0 + t) * m;
            let iy_denom = (self.half_size[0] * self.half_size[0] + 1.0 / 3.0) * m;
            self.inv_inertia = [
                safe_div(12.0, ix_denom),
                safe_div(4.0, iy_denom),
                safe_div(12.0, ix_denom),
            ];
            let ix = ix_denom * (1.0 / 12.0);
            let iy = iy_denom * 0.25;
            self.inertia = [
                if ix.is_finite() { ix } else { 0.0 },
                if iy.is_finite() { iy } else { 0.0 },
                if ix.is_finite() { ix } else { 0.0 },
            ];
        } else {
            let mut m =
                self.half_size[2] * self.half_size[1] * self.half_size[0] * self.density * 8.0;
            if !m.is_finite() || m < 0.1 {
                m = 0.1;
            }
            self.inv_mass = 1.0 / m;
            self.mass = m;
            self.inv_inertia = [
                box_inv_inertia(self.half_size[2], self.half_size[1], m),
                box_inv_inertia(self.half_size[2], self.half_size[0], m),
                box_inv_inertia(self.half_size[1], self.half_size[0], m),
            ];
            self.inertia = [
                box_inertia(self.half_size[2], self.half_size[1], m),
                box_inertia(self.half_size[2], self.half_size[0], m),
                box_inertia(self.half_size[1], self.half_size[0], m),
            ];
        }
    }

    /// `C_dyn_object::GameDone` (GAME RVA `0x19b00`, VA `0x419b00`;
    /// `mafia-re` `C_dyn_object.cpp:1103-1107`).
    ///
    /// Removes the dynamic collision entry via `host.dyn_erase`, restores the frame's
    /// saved placement (`C_actor::GameDone`), clears `frame_actor_set`, and notifies
    /// `host.actor_game_done`.
    pub fn game_done(&mut self, host: &mut impl DynGameDoneHost) {
        host.dyn_erase(self.coll_id);
        self.coll_registered = false;
        if let Some(frame) = self.frame.as_mut() {
            frame.pos = frame.saved_pos;
            frame.rot = frame.saved_rot;
            frame.on = frame.saved_on;
            set_matrix_row(&mut frame.matrix, 3, frame.saved_pos);
        }
        self.frame_actor_set = false;
        host.actor_game_done(self.actor_id);
    }

    /// `C_dyn_object::PlaceFrame` (GAME RVA `0x1b620`, VA `0x41b620`;
    /// `mafia-re` `C_dyn_object.cpp:1489-1494`).
    ///
    /// Clamps `pose.matrix` to `[-1000, 1000]` and updates the owned frame's position
    /// (`SetPos`) and orientation basis (`SetDir1(pose.matrix(2), pose.matrix(1))`).
    pub fn place_frame(&mut self, pose: &mut DynPose) {
        Self::clamp_matrix(&mut pose.matrix);
        if let Some(frame) = self.frame.as_mut() {
            let pos = sanitize_vec(pose.pos);
            frame.pos = pos;
            set_matrix_row(&mut frame.matrix, 3, pos);
            let dir = matrix_row(&pose.matrix, 2);
            let up = matrix_row(&pose.matrix, 1);
            set_dir3(&mut frame.matrix, dir, up);
            frame.dir = matrix_row(&frame.matrix, 2);
            frame.up = matrix_row(&frame.matrix, 1);
        }
    }

    /// `C_dyn_object::ClampMatrix` (GAME RVA `0x1ba90`, VA `0x41ba90`;
    /// `mafia-re` `C_dyn_object.cpp:1573-1585`).
    ///
    /// Clamps every element of `m` to `[-1000.0, 1000.0]`, replacing `NaN` with `0.0`.
    pub fn clamp_matrix(m: &mut SMatrix) {
        for elem in &mut m.elements {
            if elem.is_nan() {
                *elem = 0.0;
            } else {
                *elem = elem.clamp(-MATRIX_CLAMP_LIMIT, MATRIX_CLAMP_LIMIT);
            }
        }
    }
}

fn zero_matrix() -> SMatrix {
    SMatrix {
        elements: [0.0; 16],
    }
}

fn vec_is_finite(v: [f32; 3]) -> bool {
    v[0].is_finite() && v[1].is_finite() && v[2].is_finite()
}

fn sanitize_vec(v: [f32; 3]) -> [f32; 3] {
    [
        if v[0].is_finite() { v[0] } else { 0.0 },
        if v[1].is_finite() { v[1] } else { 0.0 },
        if v[2].is_finite() { v[2] } else { 0.0 },
    ]
}

fn matrix_is_finite(m: &SMatrix) -> bool {
    m.elements.iter().all(|v| v.is_finite())
}

fn matrix_3x3_is_finite(m: &SMatrix) -> bool {
    for r in 0..3 {
        for c in 0..3 {
            if !m.elements[r * 4 + c].is_finite() {
                return false;
            }
        }
    }
    true
}

fn matrix_row(m: &SMatrix, row: usize) -> [f32; 3] {
    let base = row * 4;
    [m.elements[base], m.elements[base + 1], m.elements[base + 2]]
}

fn set_matrix_row(m: &mut SMatrix, row: usize, v: [f32; 3]) {
    let base = row * 4;
    m.elements[base] = v[0];
    m.elements[base + 1] = v[1];
    m.elements[base + 2] = v[2];
}

fn vec_add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn vec_sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn vec_scale(v: [f32; 3], s: f32) -> [f32; 3] {
    [v[0] * s, v[1] * s, v[2] * s]
}

fn vec_mul_components(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] * b[0], a[1] * b[1], a[2] * b[2]]
}

fn vec_dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn vec_square(v: [f32; 3]) -> f32 {
    v[0] * v[0] + v[1] * v[1] + v[2] * v[2]
}

fn vec_cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Native `S_vector::Magnitude` (`I3d_math.h:220-228`).
fn vec_magnitude(v: [f32; 3]) -> f32 {
    let sq = vec_square(v);
    if !sq.is_finite() || sq < MRG_ZERO {
        return 0.0;
    }
    if (sq - 1.0).abs() < MRG_ZERO {
        return 1.0;
    }
    sq.sqrt()
}

/// Native `S_vector::Normalize` (`I3d_math.h:239-257`).
fn vec_normalize(v: &mut [f32; 3]) {
    if !vec_is_finite(*v) {
        *v = [0.0, 1.0, 0.0];
        return;
    }
    let sq = vec_square(*v);
    if (sq - 1.0).abs() < MRG_ZERO {
        return;
    }
    if sq < MRG_ZERO {
        if v[0] != 0.0 {
            v[0] = if v[0] < 0.0 { -1.0 } else { 1.0 };
        } else if v[2] != 0.0 {
            v[2] = if v[2] < 0.0 { -1.0 } else { 1.0 };
        } else {
            v[1] = if v[1] < 0.0 { -1.0 } else { 1.0 };
        }
        return;
    }
    let inv = 1.0 / sq.sqrt();
    v[0] *= inv;
    v[1] *= inv;
    v[2] *= inv;
}

/// Native `S_vector::AngleTo` (`I3d_math.cpp:802-809`).
fn vec_angle_to(a: [f32; 3], b: [f32; 3]) -> f32 {
    let f = vec_magnitude(a) * vec_magnitude(b);
    if !f.is_finite() || f < MRG_ZERO {
        return 0.0;
    }
    let cos_val = (vec_dot(a, b) / f).clamp(-1.0, 1.0);
    let angle = cos_val.acos();
    if angle.is_finite() {
        angle
    } else {
        0.0
    }
}

/// Native row-vector `S_vector::operator*(const S_matrix&)` (`I3d_math.cpp:827-866`).
fn vec_mul_matrix(v: [f32; 3], m: &SMatrix) -> [f32; 3] {
    let e = m.elements;
    [
        v[0] * e[0] + v[1] * e[4] + v[2] * e[8] + e[12],
        v[0] * e[1] + v[1] * e[5] + v[2] * e[9] + e[13],
        v[0] * e[2] + v[1] * e[6] + v[2] * e[10] + e[14],
    ]
}

/// Native `S_vector::RotateByMatrix` (`I3d_math.cpp:870-906`, linear part only).
fn vec_rotate_by_matrix(v: [f32; 3], m: &SMatrix) -> [f32; 3] {
    let e = m.elements;
    [
        v[0] * e[0] + v[1] * e[4] + v[2] * e[8],
        v[0] * e[1] + v[1] * e[5] + v[2] * e[9],
        v[0] * e[2] + v[1] * e[6] + v[2] * e[10],
    ]
}

/// Native affine matrix product `S_matrix::Make` (`I3d_math.cpp:254-377`).
fn mul_affine(a: &SMatrix, b: &SMatrix) -> SMatrix {
    let ae = a.elements;
    let be = b.elements;
    let mut out = SMatrix::identity();
    for r in 0..3 {
        for c in 0..3 {
            out.elements[r * 4 + c] =
                ae[r * 4] * be[c] + ae[r * 4 + 1] * be[4 + c] + ae[r * 4 + 2] * be[8 + c];
        }
    }
    for c in 0..3 {
        out.elements[12 + c] =
            ae[12] * be[c] + ae[13] * be[4 + c] + ae[14] * be[8 + c] + be[12 + c];
    }
    out
}

/// Native `S_matrix::Inverse` (`I3d_math.cpp:221-249`), returning identity on singular/non-finite matrices.
fn invert_matrix_in_place(m: &mut SMatrix) -> bool {
    let s = m.elements;
    if !matrix_is_finite(m) {
        *m = SMatrix::identity();
        return false;
    }
    let c00 = s[5] * s[10] - s[9] * s[6];
    let c10 = s[10] * s[4] - s[8] * s[6];
    let c20 = s[9] * s[4] - s[5] * s[8];
    let det = s[0] * c00 - c10 * s[1] + c20 * s[2];
    if !det.is_finite() || det.abs() < MRG_ZERO {
        *m = SMatrix::identity();
        return false;
    }
    let inv_det = 1.0 / det;
    let m00 = inv_det * c00;
    let m01 = -(s[10] * s[1] - s[9] * s[2]) * inv_det;
    let m02 = (s[6] * s[1] - s[2] * s[5]) * inv_det;
    let m10 = -inv_det * c10;
    let m11 = (s[0] * s[10] - s[2] * s[8]) * inv_det;
    let m12 = -(s[0] * s[6] - s[2] * s[4]) * inv_det;
    let m20 = inv_det * c20;
    let m21 = -(s[9] * s[0] - s[8] * s[1]) * inv_det;
    let m22 = (s[5] * s[0] - s[4] * s[1]) * inv_det;
    let m30 = -(s[12] * m00 + s[13] * m10 + s[14] * m20);
    let m31 = -(s[12] * m01 + s[13] * m11 + s[14] * m21);
    let m32 = -(s[12] * m02 + s[13] * m12 + s[14] * m22);
    let inv = SMatrix {
        elements: [
            m00, m01, m02, 0.0, m10, m11, m12, 0.0, m20, m21, m22, 0.0, m30, m31, m32, 1.0,
        ],
    };
    if !matrix_is_finite(&inv) {
        *m = SMatrix::identity();
        return false;
    }
    *m = inv;
    true
}

/// Native `S_matrix::SetDir3` (`I3d_math.cpp:654-668`), invoked by `I3D_frame::SetDir1`.
fn set_dir3(m: &mut SMatrix, dir: [f32; 3], up: [f32; 3]) {
    let mut z = dir;
    vec_normalize(&mut z);
    let mut u = vec_sub(up, vec_scale(z, vec_dot(up, z)));
    if vec_dot(u, u) < MRG_ZERO {
        u = vec_sub([0.0, 0.0, 1.0], vec_scale(z, z[2]));
        if vec_dot(u, u) < MRG_ZERO {
            u = vec_sub([0.0, 1.0, 0.0], vec_scale(z, z[1]));
            if vec_dot(u, u) < MRG_ZERO {
                u = [0.0, 1.0, 0.0];
            }
        }
    }
    let mut y = u;
    vec_normalize(&mut y);
    let mut x = vec_cross(u, dir);
    if vec_square(x) < MRG_ZERO {
        x = vec_cross(y, z);
    }
    vec_normalize(&mut x);
    set_matrix_row(m, 0, x);
    set_matrix_row(m, 1, y);
    set_matrix_row(m, 2, z);
}

fn divide_matrix_rows_by_scale(m: &mut SMatrix, scale: [f32; 3]) {
    for (row, s) in scale.iter().copied().enumerate() {
        if s.is_finite() && s.abs() >= MRG_ZERO {
            let inv = 1.0 / s;
            let r = matrix_row(m, row);
            set_matrix_row(m, row, vec_scale(r, inv));
        }
    }
}

fn cylinder_surface_point(
    corner: [f32; 3],
    center: [f32; 3],
    normal: [f32; 3],
    radius: f32,
) -> [f32; 3] {
    if !radius.is_finite() {
        return corner;
    }
    let raw_point = vec_sub(corner, vec_scale(normal, radius));
    let rel = vec_sub(corner, center);
    let off = vec_sub(raw_point, corner);
    let rel_sq = vec_dot(rel, rel);
    let perp = if rel_sq.is_finite() && rel_sq > MRG_ZERO {
        vec_add(off, vec_scale(rel, -(vec_dot(off, rel) / rel_sq)))
    } else {
        off
    };
    let len = vec_magnitude(perp);
    if len != 0.0 && len.is_finite() {
        vec_add(vec_scale(perp, radius / len), corner)
    } else {
        corner
    }
}

fn safe_div(num: f32, denom: f32) -> f32 {
    if !denom.is_finite() || denom.abs() < MRG_ZERO {
        0.0
    } else {
        let q = num / denom;
        if q.is_finite() {
            q
        } else {
            0.0
        }
    }
}

fn box_inv_inertia(a: f32, b: f32, mass: f32) -> f32 {
    safe_div(3.0, (a * a + b * b) * mass)
}

fn box_inertia(a: f32, b: f32, mass: f32) -> f32 {
    let val = (a * a + b * b) * mass / 3.0;
    if val.is_finite() {
        val
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct MapWakeHost {
        objects: HashMap<DynActorId, DynObject>,
    }

    impl DynWakeHost for MapWakeHost {
        fn get_dyn_object_mut(&mut self, id: DynActorId) -> Option<&mut DynObject> {
            self.objects.get_mut(&id)
        }
    }

    struct RecordedCollision {
        point: [f32; 3],
        impulse: [f32; 3],
        normal: [f32; 3],
        mass: f32,
    }

    #[derive(Default)]
    struct RecordingCollisionTarget {
        calls: Vec<RecordedCollision>,
        vel: [f32; 3],
    }

    impl DynActorCollisionTarget for RecordingCollisionTarget {
        fn on_collision(
            &mut self,
            point: [f32; 3],
            impulse: [f32; 3],
            normal: [f32; 3],
            mass: f32,
        ) {
            self.calls.push(RecordedCollision {
                point,
                impulse,
                normal,
                mass,
            });
        }

        fn other_velocity(&self) -> [f32; 3] {
            self.vel
        }
    }

    #[derive(Default)]
    struct RecordingGameDoneHost {
        erased: Vec<u32>,
        done_actors: Vec<DynActorId>,
    }

    impl DynGameDoneHost for RecordingGameDoneHost {
        fn dyn_erase(&mut self, coll_id: u32) {
            self.erased.push(coll_id);
        }

        fn actor_game_done(&mut self, actor_id: DynActorId) {
            self.done_actors.push(actor_id);
        }
    }

    struct BoolOracle(bool);
    impl DynOverlapOracle for BoolOracle {
        fn boxes_overlap(&self, _subject: &DynObject, _actor: DynRingActor) -> bool {
            self.0
        }
    }

    fn make_box_object(half: [f32; 3], density: f32) -> DynObject {
        let mut obj = DynObject::new();
        obj.density = density;
        obj.frame = Some(DynFrameState {
            bbox_min: [-half[0], -half[1], -half[2]],
            bbox_max: [half[0], half[1], half[2]],
            scale: [1.0, 1.0, 1.0],
            ..DynFrameState::default()
        });
        obj.init_mass();
        for p in &mut obj.parts {
            p.inv_matrix = SMatrix {
                elements: [
                    obj.inv_inertia[0],
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    obj.inv_inertia[1],
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    obj.inv_inertia[2],
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    1.0,
                ],
            };
        }
        obj
    }

    fn approx_eq(a: f32, b: f32, eps: f32) -> bool {
        (a - b).abs() <= eps
    }

    #[test]
    fn constructor_destructor_and_scalar_deleting_destructor() {
        let mut obj = DynObject::new();
        assert_eq!(obj.actor_type, ACTOR_DYN_OBJECT);
        assert_eq!(obj.last_collider_frame, None);
        assert_eq!(obj.contact_index, -1);

        let frame = DynFrameState {
            ref_count: 2,
            ..DynFrameState::default()
        };
        obj.frame = Some(frame);
        assert_eq!(obj.destroy(), Some(1));
        assert!(obj.frame.is_some());

        assert!(!obj.scalar_deleting_destructor(0));
        assert!(obj.frame.is_none());
        assert!(obj.scalar_deleting_destructor(1));
        assert_eq!(obj.destroy(), None);
    }

    #[test]
    fn wake_touching_wakes_sleeping_siblings_and_clears_list() {
        let mut a = DynObject::new();
        let mut b = DynObject::new();
        let mut c = DynObject::new();
        c.awake = true;
        c.woke = false;

        let mut host = MapWakeHost {
            objects: HashMap::from([(10, b), (20, c)]),
        };
        a.touching[0] = Some(10);
        a.touching[1] = Some(20);
        a.num_touching = 2;

        a.wake_touching(&mut host);
        assert_eq!(a.num_touching, 0);
        assert_eq!(a.touching[0], None);

        b = host.objects.remove(&10).unwrap();
        assert!(b.awake);
        assert!(b.woke);
        assert_eq!(b.act_state, ACTSTATE_ACTIVE);

        let c_after = host.objects.remove(&20).unwrap();
        assert!(c_after.awake);
        assert!(!c_after.woke);
    }

    #[test]
    fn add_force_accumulates_force_torque_and_wakes_chain() {
        let mut obj = make_box_object([1.0, 1.0, 1.0], 10.0);
        obj.in_contact = true;
        obj.touching[0] = Some(42);
        obj.num_touching = 1;

        let mut host = MapWakeHost {
            objects: HashMap::from([(42, DynObject::new())]),
        };

        obj.add_force([0.0, 2.0, 0.0], [10.0, 0.0, 0.0], &mut host);
        assert_eq!(obj.force_sum, [10.0, 0.0, 0.0]);
        // rel = (0, 2, 0), force = (10, 0, 0) => rel x force = (0, 0, -20)
        assert_eq!(obj.torque_sum, [0.0, 0.0, -20.0]);
        assert!(obj.awake);
        assert!(obj.woke);
        assert_eq!(obj.act_state, ACTSTATE_ACTIVE);
        assert_eq!(obj.sleep_delay, 5);
        assert!(!obj.in_contact);
        assert!(host.objects.get(&42).unwrap().awake);

        // Non-finite force does not poison sums.
        obj.add_force([0.0, 0.0, 0.0], [f32::NAN, 1.0, 0.0], &mut host);
        assert_eq!(obj.force_sum, [10.0, 0.0, 0.0]);
    }

    #[test]
    fn get_r_vel_mass_and_get_r_vel_mass_j_match_kinematics() {
        let mut obj = make_box_object([1.0, 1.0, 1.0], 1.0);
        obj.parts[0].pose.pos = [1.0, 2.0, 3.0];
        obj.parts[0].velocity = [4.0, 0.0, 0.0];
        obj.parts[0].rot_velocity_local = [0.0, 2.0, 0.0];

        let point = [1.0, 2.0, 5.0]; // rel = (0, 0, 2)
        let r = obj.get_r_vel_mass(point);
        assert_eq!(r.rel, [0.0, 0.0, 2.0]);
        // rot_vel x rel = (0, 2, 0) x (0, 0, 2) = (4, 0, 0); + velocity (4, 0, 0) = (8, 0, 0)
        assert_eq!(r.point_vel, [8.0, 0.0, 0.0]);
        assert!(approx_eq(r.mass, 8.0, 1e-5));
        assert_eq!(r.inv_matrix, obj.parts[0].inv_matrix);

        let rj = obj.get_r_vel_mass_j(point, [1.0, 0.0, 0.0]);
        assert_eq!(rj.rel, [0.0, 0.0, 2.0]);
        assert_eq!(rj.point_vel, [8.0, 0.0, 0.0]);
        // rel x axis = (0, 0, 2) x (1, 0, 0) = (0, 2, 0); scaled by inv_inertia.y
        assert!(approx_eq(
            rj.rot_response[1],
            2.0 * obj.inv_inertia[1],
            1e-5
        ));
        assert!(approx_eq(rj.rot_response[0], 0.0, 1e-5));
        assert!(approx_eq(rj.rot_response[2], 0.0, 1e-5));
    }

    #[test]
    fn external_impuls_applies_restitution_and_wakes_object() {
        let mut obj = make_box_object([0.5, 0.5, 0.5], 1.0); // volume=1, mass=1, inv_mass=1
        obj.restitution = 0.5;
        let mut host = NoopDynWakeHost;
        obj.external_impuls([0.0, 0.0, 0.0], [2.0, 0.0, 0.0], &mut host);
        // push = impulse * -(1 + 0.5) = (-3, 0, 0); velocity -= push * inv_mass = (+3, 0, 0)
        assert!(approx_eq(obj.parts[0].velocity[0], 3.0, 1e-5));
        assert!(obj.awake);
        assert_eq!(obj.sleep_delay, 5);
        assert!(!obj.in_contact);
    }

    #[test]
    fn contact_dyn_exchanges_impulse_and_guards_zero_mass() {
        let mut a = make_box_object([0.5, 0.5, 0.5], 1.0);
        let mut b = make_box_object([0.5, 0.5, 0.5], 1.0);
        a.restitution = 0.5;
        b.restitution = 0.5;
        a.parts[0].velocity = [0.0, -4.0, 0.0];
        let mut host = NoopDynWakeHost;

        let ok = a.contact_dyn(
            0,
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, -4.0, 0.0],
            &mut b,
            &mut host,
        );
        assert!(ok);
        // dv = (0, -4, 0), denom = 2.0, j = -2.0, impulse = (0, -2, 0)
        // push on a = (0, -2, 0) * -1.5 = (0, +3, 0) => a.vel.y = -1.0
        assert!(approx_eq(a.parts[0].velocity[1], -1.0, 1e-5));
        // b gets ExternalImpuls((0,0,0), (0,-2,0)) => b.vel.y = -3.0 and wakes up
        assert!(approx_eq(b.parts[0].velocity[1], -3.0, 1e-5));
        assert!(b.awake);

        // Zero inv_mass on both -> guarded, returns false.
        a.inv_mass = 0.0;
        b.inv_mass = 0.0;
        assert!(!a.contact_dyn(
            0,
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, -4.0, 0.0],
            &mut b,
            &mut host,
        ));
    }

    #[test]
    fn contact_actor_applies_impulse_and_guards_zero_speed() {
        let mut obj = make_box_object([0.5, 0.5, 0.5], 1.0);
        obj.restitution = 0.5;
        let mut target = RecordingCollisionTarget::default();

        // Zero normal speed would divide 1.0 / 0.0 without guard -> returns false safely.
        assert!(!obj.contact_actor(
            0,
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            &mut target,
        ));
        assert!(target.calls.is_empty());

        assert!(obj.contact_actor(
            0,
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, -2.0, 0.0],
            &mut target,
        ));
        assert_eq!(target.calls.len(), 1);
        assert_eq!(target.calls[0].point, [0.0, 0.0, 0.0]);
        assert_eq!(target.calls[0].normal, [0.0, 1.0, 0.0]);
        assert!(vec_is_finite(target.calls[0].impulse));
        assert!(approx_eq(target.calls[0].mass, obj.mass, 1e-5));
        assert!(obj.parts[0].velocity[1].is_finite());
        assert!(obj.parts[0].velocity[1] > 0.0);
    }

    #[test]
    fn calc_forces_handles_free_fall_box_contact_cylinder_and_zero_velocity() {
        // Free-fall + drag
        let mut obj = make_box_object([0.5, 0.5, 0.5], 2.0); // mass = 2
        obj.parts[0].velocity = [1.0, 0.0, 0.0];
        obj.calc_forces(0);
        assert!(approx_eq(obj.parts[0].force[1], -9.81 * 2.0, 1e-4));
        assert!(approx_eq(obj.parts[0].force[0], -0.32 * 2.0, 1e-4));

        // In contact with zero velocity (guards 0 / 0 kinetic energy ratio -> no NaN!)
        obj.in_contact = true;
        obj.parts[0].velocity = [0.0, 0.0, 0.0];
        obj.parts[0].rot_velocity_local = [0.0, 1.0, 0.0];
        obj.support_points[0] = [0.5, -0.5, 0.0];
        obj.num_support_points = 1;
        obj.calc_forces(0);
        assert!(vec_is_finite(obj.parts[0].force));
        assert!(vec_is_finite(obj.parts[0].torque));

        // Cylinder path with zero half_size.x (guards 0.01 / 0.0)
        obj.is_cylinder = true;
        obj.half_size[0] = 0.0;
        obj.contact_index = -1;
        obj.parts[0].velocity = [1.0, 0.0, 0.0];
        obj.calc_forces(0);
        assert!(vec_is_finite(obj.parts[0].force));
        assert!(vec_is_finite(obj.parts[0].torque));
    }

    #[test]
    fn rotate_transpose_orthonormalize_and_clamp_matrix() {
        let id = SMatrix::identity();
        let mut rotated = SMatrix::identity();
        DynObject::rotate_matrix(&mut rotated, &id, [0.0, 1.0, 0.0], 0.1);
        // Row 0 = (1, 0, 0) + ((0, 1, 0) x (1, 0, 0)) * 0.1 = (1, 0, -0.1)
        assert!(approx_eq(rotated.elements[0], 1.0, 1e-6));
        assert!(approx_eq(rotated.elements[2], -0.1, 1e-6));

        let tr = DynObject::transpose_rot(&rotated);
        assert!(approx_eq(tr.elements[8], rotated.elements[2], 1e-6));
        assert_eq!(tr.elements[12], 0.0);
        assert_eq!(tr.elements[15], 1.0);

        DynObject::orthonormalize(&mut rotated);
        let r0 = matrix_row(&rotated, 0);
        let r1 = matrix_row(&rotated, 1);
        let r2 = matrix_row(&rotated, 2);
        assert!(approx_eq(vec_magnitude(r0), 1.0, 1e-5));
        assert!(approx_eq(vec_magnitude(r1), 1.0, 1e-5));
        assert!(approx_eq(vec_magnitude(r2), 1.0, 1e-5));
        assert!(approx_eq(vec_dot(r0, r1), 0.0, 1e-5));
        assert!(approx_eq(vec_dot(r0, r2), 0.0, 1e-5));
        assert!(approx_eq(vec_dot(r1, r2), 0.0, 1e-5));

        // Collinear/NaN orthonormalize falls back cleanly to an orthonormal basis.
        let mut degenerate = SMatrix::identity();
        set_matrix_row(&mut degenerate, 0, [0.0, 1.0, 0.0]);
        set_matrix_row(&mut degenerate, 1, [0.0, 1.0, 0.0]);
        DynObject::orthonormalize(&mut degenerate);
        assert!(approx_eq(
            vec_dot(matrix_row(&degenerate, 0), matrix_row(&degenerate, 1)),
            0.0,
            1e-5
        ));

        let mut extreme = SMatrix::identity();
        extreme.elements[0] = 5000.0;
        extreme.elements[5] = -9999.0;
        extreme.elements[10] = f32::NAN;
        extreme.elements[12] = f32::INFINITY;
        DynObject::clamp_matrix(&mut extreme);
        assert_eq!(extreme.elements[0], 1000.0);
        assert_eq!(extreme.elements[5], -1000.0);
        assert_eq!(extreme.elements[10], 0.0);
        assert_eq!(extreme.elements[12], 1000.0);
    }

    #[test]
    fn integrate_step_and_apply_contact() {
        let mut obj = make_box_object([0.5, 0.5, 0.5], 1.0);
        obj.cur_part = 0;
        obj.next_part = 1;
        obj.parts[0].velocity = [0.0, -2.0, 0.0];
        obj.parts[0].force = [0.0, -10.0, 0.0];
        obj.parts[0].torque = [0.0, 1.0, 0.0];

        obj.integrate_step(0.1);
        assert_eq!(obj.step_count, 1);
        assert!(approx_eq(obj.parts[1].pose.pos[1], -0.2, 1e-5));
        assert!(approx_eq(obj.parts[1].velocity[1], -3.0, 1e-5));
        assert!(approx_eq(obj.parts[1].rot_velocity[1], 0.1, 1e-5));
        assert!(approx_eq(
            obj.parts[1].rot_velocity_local[1],
            0.1 * obj.inv_inertia[1],
            1e-5
        ));

        // Apply contact impulse on part 1 bouncing off y = 0 floor.
        obj.restitution = 0.5;
        let hit = obj.apply_contact(
            1,
            [0.0, 1.0, 0.0],
            obj.parts[1].pose.pos,
            obj.parts[1].velocity,
        );
        assert!(hit);
        // v_y = -3.0, bounces to +1.5 (delta = +4.5)
        assert!(approx_eq(obj.parts[1].velocity[1], 1.5, 1e-5));

        // Negligible velocity yields false.
        let tiny = obj.apply_contact(1, [0.0, 1.0, 0.0], obj.parts[1].pose.pos, [0.0; 3]);
        assert!(!tiny);
    }

    #[test]
    fn add_contact_and_remove_contact_ring_lifecycle() {
        let mut obj = DynObject::new();
        let i0 = obj.add_contact([0.0, 1.0, 0.0], 0.0, None);
        assert_eq!(i0, 0);
        assert_eq!(obj.ring_count, 1);

        // Deduplicates near-identical plane.
        let dup = obj.add_contact([0.001, 1.0, 0.0], 0.002, None);
        assert_eq!(dup, 0);
        assert_eq!(obj.ring_count, 1);

        // Removing marks slot free and next AddContact reuses it.
        obj.remove_contact(0);
        assert_eq!(obj.ring_pos[0], [0.0, 0.0, 0.0]);
        let reused = obj.add_contact([1.0, 0.0, 0.0], 1.0, None);
        assert_eq!(reused, 0);

        // Fill past DYN_NUM_RING to verify ring wraparound and cap.
        for k in 1..=(DYN_NUM_RING + 5) {
            let idx = obj.add_contact([0.0, 1.0, 0.0], k as f32, None);
            assert!((0..DYN_NUM_RING as i32).contains(&idx));
        }
        assert_eq!(obj.ring_count, DYN_NUM_RING);
        assert_eq!(obj.add_contact([f32::NAN, 0.0, 0.0], 0.0, None), -1);
    }

    #[test]
    fn test_obb_and_boxes_overlap_including_edge_degeneracy() {
        let id = SMatrix::identity();
        // Overlapping axis-aligned boxes
        assert_eq!(
            DynObject::test_obb(&id, [0.5, 0.0, 0.0], [1.0, 1.0, 1.0], [1.0, 1.0, 1.0]),
            1
        );
        // Separated along X
        assert_eq!(
            DynObject::test_obb(&id, [2.5, 0.0, 0.0], [1.0, 1.0, 1.0], [1.0, 1.0, 1.0]),
            0
        );
        // Near-parallel edge degeneracy on flat box must not produce false separation.
        let mut nearly_id = SMatrix::identity();
        nearly_id.elements[4] = 1e-7; // tiny drift on R[1][0]
        assert_eq!(
            DynObject::test_obb(
                &nearly_id,
                [0.0, 0.0, 0.5],
                [1.0, 1.0, 0.0],
                [1.0, 1.0, 1.0]
            ),
            1
        );
        // NaN input safely returns 0.
        assert_eq!(
            DynObject::test_obb(&id, [f32::NAN, 0.0, 0.0], [1.0, 1.0, 1.0], [1.0, 1.0, 1.0]),
            0
        );

        let mut a = make_box_object([1.0, 1.0, 1.0], 10.0);
        let mut b = make_box_object([1.0, 1.0, 1.0], 10.0);
        set_matrix_row(&mut b.frame.as_mut().unwrap().matrix, 3, [1.5, 0.0, 0.0]);
        assert_eq!(a.boxes_overlap(&b), 1);

        set_matrix_row(&mut b.frame.as_mut().unwrap().matrix, 3, [3.0, 0.0, 0.0]);
        assert_eq!(a.boxes_overlap(&b), 0);

        // Zero scale on frame is safely guarded.
        a.frame.as_mut().unwrap().scale = [0.0, 0.0, 0.0];
        let _ = a.boxes_overlap(&b);
    }

    #[test]
    fn find_contacts_and_resolve_contacts_cover_all_states_and_cylinder() {
        let mut obj = make_box_object([0.5, 0.5, 0.5], 1.0);
        let mut scratch = DynContactScratch::default();

        // Ground plane y = 0 (normal = (0, 1, 0), d = 0)
        obj.add_contact([0.0, 1.0, 0.0], 0.0, None);

        // State 2: all corners above plane.
        obj.world_corners.fill([0.0, 1.0, 0.0]);
        obj.prev_world_corners.fill([0.0, 1.5, 0.0]);
        assert_eq!(obj.find_contacts(0, &mut scratch, &AlwaysOverlapOracle), 2);

        // State 0: corner 0 crossed from y = +0.01 to y = -0.01 -> hit_time = 0.5.
        obj.prev_world_corners[0] = [0.0, 0.01, 0.0];
        obj.world_corners[0] = [0.0, -0.01, 0.0];
        assert_eq!(obj.find_contacts(0, &mut scratch, &AlwaysOverlapOracle), 0);
        assert!(approx_eq(obj.hit_time, 0.5, 1e-5));
        assert_eq!(scratch.hits_n, 1);

        // ResolveContacts at y = 0.0 moving downward -> state 1, 1 hit.
        obj.world_corners[0] = [0.0, 0.0, 0.0];
        obj.parts[0].velocity = [0.0, -1.0, 0.0];
        assert_eq!(obj.resolve_contacts(0, &scratch), 1);
        assert_eq!(obj.num_hits, 1);
        assert_eq!(obj.hit_contact[0], 0);

        // State 3: corner already behind plane within 0.4 -> push_offset set.
        obj.prev_world_corners[0] = [0.0, -0.1, 0.0];
        obj.world_corners[0] = [0.0, -0.15, 0.0];
        assert_eq!(obj.find_contacts(0, &mut scratch, &AlwaysOverlapOracle), 3);
        assert!(approx_eq(scratch.push_offset[1], -0.1, 1e-5));

        // Overlap oracle false skips state 3 for dynamic actor plane.
        obj.ring_actor[0] = Some(DynRingActor {
            id: 7,
            actor_type: ACTOR_DYN_OBJECT,
        });
        assert_eq!(obj.find_contacts(0, &mut scratch, &BoolOracle(false)), 2);

        // Cylinder path: horizontal cylinder (axis along X) crossing y = 0 + resolve.
        obj.is_cylinder = true;
        obj.half_size = [0.25, 0.5, 0.25];
        obj.ring_actor[0] = None;
        obj.cur_part = 0;
        obj.parts[0].pose.pos = [0.0, 0.2, 0.0];
        obj.prev_world_corners[0] = [-0.5, 0.3, 0.0];
        obj.prev_world_corners[1] = [0.5, 0.3, 0.0];
        obj.world_corners[0] = [-0.5, 0.2, 0.0];
        obj.world_corners[1] = [0.5, 0.2, 0.0];
        let cyl_state = obj.find_contacts(0, &mut scratch, &AlwaysOverlapOracle);
        assert_eq!(cyl_state, 0);
        // Bottom surface at y = 0.25 - 0.25 = 0.0, moving down -> state 1.
        obj.parts[0].pose.pos = [0.0, 0.25, 0.0];
        obj.world_corners[0] = [-0.5, 0.25, 0.0];
        obj.world_corners[1] = [0.5, 0.25, 0.0];
        assert_eq!(obj.resolve_contacts(0, &scratch), 1);
        assert_eq!(obj.num_hits, 2);
    }

    #[test]
    fn init_mass_box_cylinder_and_degenerate_guards() {
        let mut obj = DynObject::new();
        obj.density = -5.0;
        obj.friction = 0.0;
        obj.restitution = f32::NAN;
        obj.side_friction = -1.0;
        // Degenerate zero bbox -> mass clamps to 0.1 and inv_inertia stays finite (0.0).
        obj.frame = Some(DynFrameState {
            bbox_min: [0.0; 3],
            bbox_max: [0.0; 3],
            ..DynFrameState::default()
        });
        obj.init_mass();
        assert_eq!(obj.density, 1.0);
        assert_eq!(obj.friction, 0.1);
        assert_eq!(obj.restitution, 0.1);
        assert_eq!(obj.side_friction, 0.1);
        assert!(approx_eq(obj.mass, 0.1, 1e-6));
        assert!(approx_eq(obj.inv_mass, 10.0, 1e-5));
        assert!(vec_is_finite(obj.inv_inertia));

        // Cylinder mass and inertia.
        obj.is_cylinder = true;
        obj.density = 10.0;
        obj.frame = Some(DynFrameState {
            bbox_min: [-1.0, -2.0, -1.0],
            bbox_max: [1.0, 2.0, 1.0],
            ..DynFrameState::default()
        });
        obj.init_mass();
        assert!(approx_eq(
            obj.mass,
            2.0 * 1.0 * 1.0 * 10.0 * 2.0 * std::f32::consts::PI,
            1e-3
        ));
        assert!(vec_is_finite(obj.inv_inertia));
        assert!(obj.inv_inertia[0] > 0.0);
        assert!(obj.inv_inertia[1] > 0.0);
    }

    #[test]
    fn place_frame_and_game_done() {
        let mut obj = DynObject::new();
        obj.actor_id = 99;
        obj.coll_id = 777;
        obj.coll_registered = true;
        obj.frame_actor_set = true;
        obj.frame = Some(DynFrameState {
            saved_pos: [1.0, 2.0, 3.0],
            saved_on: false,
            ..DynFrameState::default()
        });

        let mut pose = DynPose {
            pos: [10.0, 20.0, 30.0],
            matrix: SMatrix {
                elements: [
                    2000.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0,
                    1.0,
                ],
            },
        };
        obj.place_frame(&mut pose);
        assert_eq!(pose.matrix.elements[0], 1000.0);
        let frame = obj.frame.unwrap();
        assert_eq!(frame.pos, [10.0, 20.0, 30.0]);
        assert!(approx_eq(frame.dir[2], 1.0, 1e-5));
        assert!(approx_eq(frame.up[1], 1.0, 1e-5));

        let mut host = RecordingGameDoneHost::default();
        obj.game_done(&mut host);
        assert_eq!(host.erased, vec![777]);
        assert_eq!(host.done_actors, vec![99]);
        assert!(!obj.coll_registered);
        assert!(!obj.frame_actor_set);
        let restored = obj.frame.unwrap();
        assert_eq!(restored.pos, [1.0, 2.0, 3.0]);
        assert!(!restored.on);
    }

    #[test]
    fn rotated_obb_sat_and_integrate_step_third_clamp() {
        // 45-degree Y rotation: diagonal half-extent of unit cube is sqrt(2) ~= 1.4142.
        let c = std::f32::consts::FRAC_1_SQRT_2;
        let rot_y45 = SMatrix {
            elements: [
                c, 0.0, -c, 0.0, 0.0, 1.0, 0.0, 0.0, c, 0.0, c, 0.0, 0.0, 0.0, 0.0, 1.0,
            ],
        };
        // Distance 2.3 < 1.0 + 1.4142 -> overlaps
        assert_eq!(
            DynObject::test_obb(&rot_y45, [2.3, 0.0, 0.0], [1.0, 1.0, 1.0], [1.0, 1.0, 1.0]),
            1
        );
        // Distance 2.5 > 1.0 + 1.4142 -> separated
        assert_eq!(
            DynObject::test_obb(&rot_y45, [2.5, 0.0, 0.0], [1.0, 1.0, 1.0], [1.0, 1.0, 1.0]),
            0
        );

        let mut obj = make_box_object([0.5, 0.5, 0.5], 1.0);
        obj.step_count = 2; // next step is 3 -> triggers ClampMatrix on pose.matrix
        obj.parts[0].pose.matrix.elements[12] = 5000.0;
        obj.parts[1].pose.matrix.elements[12] = 5000.0;
        obj.integrate_step(0.05);
        assert_eq!(obj.step_count, 3);
        assert_eq!(obj.parts[1].pose.matrix.elements[12], 1000.0);

        // Non-finite dt is a no-op.
        let before = obj.parts[1];
        obj.integrate_step(f32::NAN);
        assert_eq!(obj.parts[1], before);
        assert_eq!(obj.step_count, 3);
    }

    #[test]
    fn calc_forces_cylinder_side_friction_and_find_contacts_resting() {
        let mut obj = make_box_object([0.5, 1.0, 0.5], 2.0);
        obj.is_cylinder = true;
        obj.init_mass();
        obj.in_contact = true;
        // Ground normal (0, 1, 0), cylinder frame up along X -> angle to normal is pi/2 (axis = true).
        let idx = obj.add_contact([0.0, 1.0, 0.0], 0.0, None);
        obj.contact_index = idx;
        let frame = obj.frame.as_mut().unwrap();
        set_matrix_row(&mut frame.matrix, 1, [1.0, 0.0, 0.0]);
        obj.parts[0].velocity = [2.0, 0.0, 3.0];
        obj.calc_forces(0);
        assert!(vec_is_finite(obj.parts[0].force));
        assert!(vec_is_finite(obj.parts[0].torque));
        // Friction opposes motion along +X and +Z.
        assert!(obj.parts[0].force[0] < 0.0);
        assert!(obj.parts[0].force[2] < 0.0);

        // Resting cylinder contact directly in FindContacts -> state 1.
        let mut scratch = DynContactScratch::default();
        obj.parts[0].pose.pos = [0.0, 0.5, 0.0];
        obj.parts[0].velocity = [0.0, -0.5, 0.0];
        obj.world_corners[0] = [-1.0, 0.5, 0.0];
        obj.world_corners[1] = [1.0, 0.5, 0.0];
        assert_eq!(obj.find_contacts(0, &mut scratch, &AlwaysOverlapOracle), 1);
        assert_eq!(obj.num_hits, 2);
    }
}
