//! Derived scene actor states and exact `CT_ACTORDATA` binary parsers for the
//! ten remaining `Game.exe` `C_mission::CreateActor` classes (`mafia-re`):
//!
//! - Kind `9`  (`ACTOR_DYN_OBJECT`,     `C_dyn_object`,     `0xc9c` B, `24 B` payload)
//! - Kind `10` (`ACTOR_BOTTLE`,         `C_bottle`,         `0x138` B, `0 B` payload)
//! - Kind `21` (`ACTOR_DOG`,            `C_dog`,            `0x310` B, `46 B` payload)
//! - Kind `22` (`ACTOR_AIRPLANE`,       `C_airplane`,       `0x3f0` B, `69 B` payload)
//! - Kind `23` (`ACTOR_SEAGULL`,        `C_seagull`,        `0x244` B, `0 B` payload)
//! - Kind `24` (`ACTOR_TURNOUT`,        `C_turnout`,        `0x1a0` B, `90 B` payload)
//! - Kind `29` (`ACTOR_SCATTER`,        `C_scatter`,        `0xa0`  B, `32 B` payload, no version byte)
//! - Kind `30` (`ACTOR_WAGON`,          `C_wagon`,          `0x1a8` B, `0 B` payload)
//! - Kind `31` (`ACTOR_IRENKA`,         `C_irenka`,         `0x10c` B, `0 B` payload)
//! - Kind `32` (`ACTOR_PUBLIC_PHYSICS`, `C_public_physics`, `0x38c` B, `0 B` payload;
//!   live runtime body is shared with `ActorWorld`'s existing `PublicPhysics` / `PhThingState`).
//!
//! All `LoadData` parsers follow `C_chunk::Read` field-by-field bounded semantics:
//! truncated tails preserve constructor defaults without failing, `C_dyn_object`
//! validates `version == 0x11` before reading past the 4-byte version word, and
//! finite IEEE-754 floats (including subnormals such as `0x00000002`/`0x00000001`
//! in retail `mise10-letiste/letadylko`) are preserved verbatim.
#![forbid(unsafe_code)]

use std::f32::consts::PI;

use crate::airplane_actor::{
    AIRPLANE_PARTICLE_DAMAGED, AIRPLANE_PARTICLE_DESTROYED, AIRPLANE_SNDID_FLIGHT,
    AIRPLANE_SNDID_IDLE, AIRPLANE_SNDID_TAKEOFF, AIRPLANE_STATE_NONE,
};
use crate::dog_actor::{DogState, DOG_DEFAULT_SOUND_IDS};
use crate::frame_transform::FrameKey;
use crate::human_actor::ActorDataReader;
use crate::native_transform::SMatrix;
use crate::script_scheduler::ActorReferenceId;

// ---------------------------------------------------------------------------
// Native actor kind codes & allocation sizes (`C_mission::CreateActor`)
// ---------------------------------------------------------------------------

pub const ACTOR_DYN_OBJECT: u32 = 9;
pub const ACTOR_BOTTLE: u32 = 10;
pub const ACTOR_DOG: u32 = 21;
pub const ACTOR_AIRPLANE: u32 = 22;
pub const ACTOR_SEAGULL: u32 = 23;
pub const ACTOR_TURNOUT: u32 = 24;
pub const ACTOR_SCATTER: u32 = 29;
pub const ACTOR_WAGON: u32 = 30;
pub const ACTOR_IRENKA: u32 = 31;
pub const ACTOR_PUBLIC_PHYSICS: u32 = 32;

pub const DYN_OBJECT_NATIVE_SIZE: u32 = 0xc9c;
pub const BOTTLE_NATIVE_SIZE: u32 = 0x138;
pub const DOG_NATIVE_SIZE: u32 = 0x310;
pub const AIRPLANE_NATIVE_SIZE: u32 = 0x3f0;
pub const SEAGULL_NATIVE_SIZE: u32 = 0x244;
pub const TURNOUT_NATIVE_SIZE: u32 = 0x1a0;
pub const SCATTER_NATIVE_SIZE: u32 = 0xa0;
pub const WAGON_NATIVE_SIZE: u32 = 0x1a8;
pub const IRENKA_NATIVE_SIZE: u32 = 0x10c;
pub const PUBLIC_PHYSICS_NATIVE_SIZE: u32 = 0x38c;

// ---------------------------------------------------------------------------
// `CT_ACTORDATA` payload constants
// ---------------------------------------------------------------------------

pub const DYN_OBJECT_DATA_VERSION: i32 = 0x11;
pub const DYN_OBJECT_DATA_SIZE: usize = 24;
pub const DOG_DATA_VERSION: u8 = 1;
pub const DOG_DATA_SIZE: usize = 46;
pub const DOG_SOUND_SLOTS: usize = 5;
pub const AIRPLANE_DATA_VERSION: u8 = 1;
pub const AIRPLANE_DATA_SIZE: usize = 69;
pub const AIRPLANE_SOUND_SLOTS: usize = 3;
pub const TURNOUT_DATA_VERSION: u8 = 0;
pub const TURNOUT_DATA_SIZE: usize = 90;
pub const TURNOUT_NAME_LEN: usize = 32;
pub const SCATTER_DATA_SIZE: usize = 32;
pub const SCATTER_MODEL_SLOTS: usize = 7;

fn read_finite_f32(reader: &mut ActorDataReader<'_>, target: &mut f32) -> bool {
    let mut word = [0u8; 4];
    if !reader.read_bounded(&mut word) {
        return false;
    }
    let value = f32::from_le_bytes(word);
    if value.is_finite() {
        *target = value;
    }
    true
}

fn read_i32(reader: &mut ActorDataReader<'_>, target: &mut i32) -> bool {
    let mut word = [0u8; 4];
    if !reader.read_bounded(&mut word) {
        return false;
    }
    *target = i32::from_le_bytes(word);
    true
}

fn read_u32(reader: &mut ActorDataReader<'_>, target: &mut u32) -> bool {
    let mut word = [0u8; 4];
    if !reader.read_bounded(&mut word) {
        return false;
    }
    *target = u32::from_le_bytes(word);
    true
}

fn read_bool(reader: &mut ActorDataReader<'_>, target: &mut bool) -> bool {
    let mut byte = [0u8; 1];
    if !reader.read_bounded(&mut byte) {
        return false;
    }
    *target = byte[0] != 0;
    true
}

fn fixed_name_buf(initial: &[u8]) -> [u8; TURNOUT_NAME_LEN] {
    let mut buf = [0u8; TURNOUT_NAME_LEN];
    let n = initial.len().min(TURNOUT_NAME_LEN - 1);
    buf[..n].copy_from_slice(&initial[..n]);
    buf
}

fn c_str_prefix(bytes: &[u8]) -> &[u8] {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    &bytes[..end]
}

fn vec3_dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn vec3_cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn vec3_len(v: [f32; 3]) -> f32 {
    let sq = vec3_dot(v, v);
    if !sq.is_finite() || sq <= 0.0 {
        0.0
    } else {
        sq.sqrt()
    }
}

fn vec3_normalize_or(v: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    let len = vec3_len(v);
    if len <= 1e-8 || !len.is_finite() {
        fallback
    } else {
        [v[0] / len, v[1] / len, v[2] / len]
    }
}

/// Orthonormalize the upper-left 3x3 rotation rows of `matrix` and zero the
/// translation row, matching `C_dyn_object::Orthonormalize` (`0x415c60`).
pub fn orthonormalize_rotation(mut matrix: SMatrix) -> SMatrix {
    matrix.elements[12] = 0.0;
    matrix.elements[13] = 0.0;
    matrix.elements[14] = 0.0;
    matrix.elements[15] = 1.0;
    matrix.elements[3] = 0.0;
    matrix.elements[7] = 0.0;
    matrix.elements[11] = 0.0;
    let r0 = vec3_normalize_or(
        [matrix.elements[0], matrix.elements[1], matrix.elements[2]],
        [1.0, 0.0, 0.0],
    );
    let raw_r1 = [matrix.elements[4], matrix.elements[5], matrix.elements[6]];
    let proj = vec3_dot(raw_r1, r0);
    let ortho_r1 = [
        raw_r1[0] - r0[0] * proj,
        raw_r1[1] - r0[1] * proj,
        raw_r1[2] - r0[2] * proj,
    ];
    let r1 = vec3_normalize_or(ortho_r1, [0.0, 1.0, 0.0]);
    let r2 = vec3_normalize_or(vec3_cross(r0, r1), [0.0, 0.0, 1.0]);
    matrix.elements[0..3].copy_from_slice(&r0);
    matrix.elements[4..7].copy_from_slice(&r1);
    matrix.elements[8..11].copy_from_slice(&r2);
    matrix
}

// ===========================================================================
// 1. Kind 9: `C_dyn_object` (`0xc9c` B, `24 B` CT_ACTORDATA)
// ===========================================================================

/// Failure mode for [`DynObjectActorState::load_data`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DynObjectLoadError {
    /// Fewer than 4 bytes were available for the required `i32` version word.
    TruncatedVersion,
    /// The version word did not equal `DYN_OBJECT_DATA_VERSION` (`0x11`).
    VersionMismatch { found: i32, expected: i32 },
}

/// Dummy collider shape discovered by `C_dyn_object::cbEnumColl` (`0x418e60`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DynObjectCollKind {
    /// `dynB` -> `DYNCOLL_OBB`
    Obb,
    /// `dynA` -> `DYNCOLL_DYNA` (`0x81`)
    DynA,
    /// `dynS` -> `DYNCOLL_DYNS` (`0x82`)
    DynS,
}

/// Live derived state for `C_dyn_object` (`ACTOR_DYN_OBJECT = 9`, `0xc9c` B,
/// vtable `0x6234f8`).
#[derive(Clone, Debug, PartialEq)]
pub struct DynObjectActorState {
    // Persisted `CT_ACTORDATA` settings (`0xc80..0xc94`).
    pub density: f32,
    pub friction: f32,
    pub side_friction: f32,
    pub restitution: f32,
    pub is_cylinder: bool,

    // Derived collider & rigid-body properties (`InitMass` / `GameInit`).
    pub half_size: [f32; 3],
    pub bbox: [[f32; 3]; 2],
    pub corners: [[f32; 3]; 8],
    pub radius: f32,
    pub mass: f32,
    pub inv_mass: f32,
    pub inertia: [f32; 3],
    pub inv_inertia: [f32; 3],
    pub linear_drag: f32,
    pub angular_drag: f32,

    // Motion / impulse / sleep state ready for `Hit` / `Collision` / `AI`.
    pub pose_pos: [f32; 3],
    pub pose_matrix: SMatrix,
    pub velocity: [f32; 3],
    pub rot_velocity: [f32; 3],
    pub force_sum: [f32; 3],
    pub torque_sum: [f32; 3],
    pub awake: bool,
    pub woke: bool,
    pub in_contact: bool,
    pub sleep_delay: i32,
    pub step_count: i32,
    pub tick: i32,
    pub contact_index: i32,

    // Discovered dummy collider frame metadata (`dynB` / `dynA` / `dynS`).
    pub coll_frame: Option<FrameKey>,
    pub coll_kind: Option<DynObjectCollKind>,
    pub coll_bbox: Option<[[f32; 3]; 2]>,
    pub game_init_entered: bool,
}

impl Default for DynObjectActorState {
    fn default() -> Self {
        Self::new()
    }
}

/// Collision proxy tuple resolved during `C_dyn_object::GameInit`.
pub type DynObjectCollSpec = (FrameKey, DynObjectCollKind, Option<[[f32; 3]; 2]>);

impl DynObjectActorState {
    /// Constructor / `C_dyn_object::Init` defaults (`C_dyn_object.cpp:830-872`).
    pub fn new() -> Self {
        Self {
            density: 50.0,
            friction: 0.4,
            side_friction: 2.5,
            restitution: 0.6,
            is_cylinder: false,
            half_size: [0.5, 0.5, 0.5],
            bbox: [[-0.5; 3], [0.5; 3]],
            corners: [[0.0; 3]; 8],
            radius: 0.0,
            mass: 1.0,
            inv_mass: 1.0,
            inertia: [1.0, 1.0, 1.0],
            inv_inertia: [1.0, 1.0, 1.0],
            linear_drag: 0.32,
            angular_drag: 0.5,
            pose_pos: [0.0; 3],
            pose_matrix: SMatrix::identity(),
            velocity: [0.0; 3],
            rot_velocity: [0.0; 3],
            force_sum: [0.0; 3],
            torque_sum: [0.0; 3],
            awake: false,
            woke: false,
            in_contact: false,
            sleep_delay: 0,
            step_count: 0,
            tick: 0,
            contact_index: -1,
            coll_frame: None,
            coll_kind: None,
            coll_bbox: None,
            game_init_entered: false,
        }
    }

    /// Exact `C_dyn_object::LoadData` (`GAME 0x419b80`, `24 B`):
    /// - `version: i32` MUST equal `0x11` (`17`); on mismatch or truncated
    ///   version word, returns `Err` immediately without reading further or
    ///   mutating fields.
    /// - Followed by `density: f32`, `friction: f32`, `side_friction: f32`,
    ///   `restitution: f32`, `is_cylinder: bool`, and 3 bytes alignment padding.
    /// - Truncated tails preserve prior/default values field-by-field.
    pub fn load_data(
        &mut self,
        reader: &mut ActorDataReader<'_>,
    ) -> Result<usize, DynObjectLoadError> {
        let start = reader.position();
        let mut version_bytes = [0u8; 4];
        if !reader.read_bounded(&mut version_bytes) {
            return Err(DynObjectLoadError::TruncatedVersion);
        }
        let version = i32::from_le_bytes(version_bytes);
        if version != DYN_OBJECT_DATA_VERSION {
            return Err(DynObjectLoadError::VersionMismatch {
                found: version,
                expected: DYN_OBJECT_DATA_VERSION,
            });
        }
        if read_finite_f32(reader, &mut self.density)
            && read_finite_f32(reader, &mut self.friction)
            && read_finite_f32(reader, &mut self.side_friction)
            && read_finite_f32(reader, &mut self.restitution)
            && read_bool(reader, &mut self.is_cylinder)
        {
            let mut pad = [0u8; 3];
            let _ = reader.read_bounded(&mut pad);
        }
        Ok(reader.position() - start)
    }

    /// Exact 24-byte `C_dyn_object::SaveData` serialization (`GAME 0x419b20`).
    pub fn save_data_bytes(&self) -> [u8; DYN_OBJECT_DATA_SIZE] {
        let mut out = [0u8; DYN_OBJECT_DATA_SIZE];
        out[0..4].copy_from_slice(&DYN_OBJECT_DATA_VERSION.to_le_bytes());
        out[4..8].copy_from_slice(&self.density.to_bits().to_le_bytes());
        out[8..12].copy_from_slice(&self.friction.to_bits().to_le_bytes());
        out[12..16].copy_from_slice(&self.side_friction.to_bits().to_le_bytes());
        out[16..20].copy_from_slice(&self.restitution.to_bits().to_le_bytes());
        out[20] = u8::from(self.is_cylinder);
        out
    }

    /// `C_dyn_object::InitMass` parameter clamps (`C_dyn_object.cpp:886-893`).
    pub fn clamp_physics_params(&mut self) {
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
    }

    /// Compute `half_size`, `mass`, `inv_mass`, `inertia`, `inv_inertia`,
    /// `radius`, and `corners` from the frame hierarchy bbox and scale
    /// (`C_dyn_object::InitMass` `0x418ab0` + `GameInit` `0x4195f0`).
    pub fn init_mass_from_bounds(&mut self, bbox: [[f32; 3]; 2], scale: [f32; 3]) {
        self.clamp_physics_params();
        let [min, max] = bbox;
        let valid_bbox = (0..3).all(|a| {
            min[a].is_finite() && max[a].is_finite() && scale[a].is_finite() && max[a] >= min[a]
        });
        let (min, max) = if valid_bbox {
            (min, max)
        } else {
            ([-0.5; 3], [0.5; 3])
        };
        self.bbox = [min, max];
        let mut hx = ((max[0] - min[0]) * scale[0] * 0.5).abs();
        let hy = ((max[1] - min[1]) * scale[1] * 0.5).abs();
        let mut hz = ((max[2] - min[2]) * scale[2] * 0.5).abs();
        if self.is_cylinder {
            let r = hx + (hz - hx) * 0.5;
            hx = r;
            hz = r;
        }
        self.half_size = [hx, hy, hz];
        let raw_mass = if self.is_cylinder {
            hy * hx * hx * self.density * (2.0 * PI)
        } else {
            hz * hy * hx * self.density * 8.0
        };
        let mass = if raw_mass.is_finite() && raw_mass >= 0.1 {
            raw_mass
        } else {
            0.1
        };
        self.mass = mass;
        self.inv_mass = 1.0 / mass;

        let safe_inv = |val: f32| {
            if val.is_finite() && val > 1e-8 {
                1.0 / val
            } else {
                0.0
            }
        };
        if self.is_cylinder {
            let t = 3.0 * hx * hx;
            let ix = (hy * hy * 4.0 + t) * mass * (1.0 / 12.0);
            let iy = (hx * hx + 1.0 / 3.0) * mass * 0.25;
            self.inertia = [ix, iy, ix];
            self.inv_inertia = [safe_inv(ix), safe_inv(iy), safe_inv(ix)];
        } else {
            let box_inertia = |a: f32, b: f32| (a * a + b * b) * mass / 3.0;
            let ix = box_inertia(hz, hy);
            let iy = box_inertia(hz, hx);
            let iz = box_inertia(hy, hx);
            self.inertia = [ix, iy, iz];
            self.inv_inertia = [safe_inv(ix), safe_inv(iy), safe_inv(iz)];
        }
        self.radius = vec3_len(self.half_size);

        let cx = min[0] + (max[0] - min[0]) * 0.5;
        let cz = min[2] + (max[2] - min[2]) * 0.5;
        self.corners = [[0.0; 3]; 8];
        if self.is_cylinder {
            self.corners[0] = [cx, min[1], cz];
            self.corners[1] = [cx, max[1], cz];
        } else {
            self.corners[0] = [min[0], min[1], min[2]];
            self.corners[1] = [max[0], min[1], min[2]];
            self.corners[2] = [max[0], max[1], min[2]];
            self.corners[3] = [min[0], max[1], min[2]];
            self.corners[4] = [min[0], min[1], max[2]];
            self.corners[5] = [max[0], min[1], max[2]];
            self.corners[6] = [max[0], max[1], max[2]];
            self.corners[7] = [min[0], max[1], max[2]];
        }
    }

    /// Classify a dummy frame property (`"dynB"`/`"dynA"`/`"dynS"`, case-insensitive).
    pub fn classify_dummy_property(property: &[u8]) -> Option<DynObjectCollKind> {
        let prop = c_str_prefix(property);
        if prop.len() < 4 || !prop[..3].eq_ignore_ascii_case(b"dyn") {
            return None;
        }
        match prop[3].to_ascii_lowercase() {
            b'b' => Some(DynObjectCollKind::Obb),
            b'a' => Some(DynObjectCollKind::DynA),
            b's' => Some(DynObjectCollKind::DynS),
            _ => None,
        }
    }

    /// Reset dynamic runtime motion fields during `C_dyn_object::GameInit`.
    pub fn reset_runtime_for_game_init(
        &mut self,
        pose_pos: [f32; 3],
        world_matrix: SMatrix,
        coll: Option<DynObjectCollSpec>,
    ) {
        self.pose_pos = pose_pos;
        self.pose_matrix = orthonormalize_rotation(world_matrix);
        self.velocity = [0.0; 3];
        self.rot_velocity = [0.0; 3];
        self.force_sum = [0.0; 3];
        self.torque_sum = [0.0; 3];
        self.awake = false;
        self.woke = false;
        self.in_contact = false;
        self.sleep_delay = 0;
        self.step_count = 0;
        self.tick = 0;
        self.contact_index = -1;
        if let Some((frame, kind, bbox)) = coll {
            self.coll_frame = Some(frame);
            self.coll_kind = Some(kind);
            self.coll_bbox = bbox;
        } else {
            self.coll_frame = None;
            self.coll_kind = None;
            self.coll_bbox = None;
        }
        self.game_init_entered = true;
    }

    /// Apply a world-space impulse at `point` and wake the object (`Hit` / `Collision`).
    pub fn apply_external_impulse(&mut self, point: [f32; 3], impulse: [f32; 3]) {
        let rel = [
            point[0] - self.pose_pos[0],
            point[1] - self.pose_pos[1],
            point[2] - self.pose_pos[2],
        ];
        let torque = vec3_cross(rel, impulse);
        for axis in 0..3 {
            self.velocity[axis] += impulse[axis] * self.inv_mass;
            self.rot_velocity[axis] += torque[axis] * self.inv_inertia[axis];
        }
        self.awake = true;
        self.woke = true;
        self.sleep_delay = 5;
    }

    /// Accumulate a world-space force at `point` and wake the object (`AI`).
    pub fn apply_force(&mut self, point: [f32; 3], force: [f32; 3]) {
        let rel = [
            point[0] - self.pose_pos[0],
            point[1] - self.pose_pos[1],
            point[2] - self.pose_pos[2],
        ];
        let torque = vec3_cross(rel, force);
        for axis in 0..3 {
            self.force_sum[axis] += force[axis];
            self.torque_sum[axis] += torque[axis];
        }
        self.in_contact = false;
        self.awake = true;
        self.woke = true;
        self.sleep_delay = 5;
    }

    /// Clean `C_dyn_object::GameDone` runtime reset.
    pub fn reset_for_game_done(&mut self) {
        self.velocity = [0.0; 3];
        self.rot_velocity = [0.0; 3];
        self.force_sum = [0.0; 3];
        self.torque_sum = [0.0; 3];
        self.awake = false;
        self.woke = false;
        self.in_contact = false;
        self.sleep_delay = 0;
        self.coll_frame = None;
        self.coll_kind = None;
        self.coll_bbox = None;
        self.game_init_entered = false;
    }
}

// ===========================================================================
// 2. Kind 10: `C_bottle` (`0x138` B, `0 B` CT_ACTORDATA)
// ===========================================================================

/// Live derived state for `C_bottle` (`ACTOR_BOTTLE = 10`, `0x138` B, vtable `0x6233f0`).
#[derive(Clone, Debug, PartialEq)]
pub struct BottleActorState {
    pub move_dir: [f32; 3],
    pub speed: f32,
    pub fall_speed: f32,
    pub set_states: bool,
    pub bounce: f32,
    pub hit_normal: [f32; 3],
    pub rot_axis: [f32; 3],
    pub radius: f32,
    pub axis: [f32; 3],
    pub use_coll: bool,
    pub bounces: i32,
    pub hit: bool,
    pub start_pos: [f32; 3],
    pub start_motion: [f32; 3],
    pub start_fall_speed: f32,
    pub moving: bool,
    pub hit_material: i32,
    pub hit_actor: Option<ActorReferenceId>,
    pub level_only: bool,
    pub game_init_entered: bool,
}

impl Default for BottleActorState {
    fn default() -> Self {
        Self::new()
    }
}

impl BottleActorState {
    /// Constructor defaults (`C_bottle::C_bottle`, `GAME 0x412350`).
    pub fn new() -> Self {
        Self {
            move_dir: [0.0; 3],
            speed: 0.0,
            fall_speed: 0.0,
            set_states: true,
            bounce: 0.4,
            hit_normal: [0.0; 3],
            rot_axis: [0.0, 1.0, 0.0],
            radius: 0.1,
            axis: [0.0, 1.0, 0.0],
            use_coll: true,
            bounces: 0,
            hit: false,
            start_pos: [0.0; 3],
            start_motion: [0.0; 3],
            start_fall_speed: 0.0,
            moving: true,
            hit_material: 0,
            hit_actor: None,
            level_only: false,
            game_init_entered: false,
        }
    }

    /// `C_bottle::LoadData` (`0x4aa490`): 0-byte no-op returning success.
    pub fn load_data(&mut self, _reader: &mut ActorDataReader<'_>) -> usize {
        0
    }

    /// `C_bottle::GameInit` runtime initialization (`GAME 0x413120`).
    pub fn apply_game_init(
        &mut self,
        pos: [f32; 3],
        radius: f32,
        axis: [f32; 3],
        rot_axis: [f32; 3],
    ) {
        self.move_dir = [0.0; 3];
        self.speed = 0.0;
        self.fall_speed = 0.0;
        self.hit_normal = [0.0; 3];
        self.rot_axis = rot_axis;
        self.set_states = true;
        self.bounces = 0;
        self.hit = false;
        self.hit_material = 0;
        self.hit_actor = None;
        self.bounce = 0.4;
        self.level_only = false;
        self.use_coll = true;
        self.moving = true;
        self.radius = if radius.is_finite() && radius > 0.0 {
            radius
        } else {
            0.1
        };
        self.axis = vec3_normalize_or(axis, [0.0, 1.0, 0.0]);
        self.start_pos = pos;
        self.start_motion = [0.0; 3];
        self.start_fall_speed = 0.0;
        self.game_init_entered = true;
    }

    /// `C_bottle::AbsoluteImpulse` (`GAME 0x4136a0`).
    pub fn apply_absolute_impulse(&mut self, impulse: [f32; 3]) {
        self.speed = vec3_len(impulse);
        self.move_dir = vec3_normalize_or(impulse, [0.0, 0.0, 1.0]);
        self.fall_speed = 0.0;
        self.moving = true;
    }

    /// Clean `C_bottle::GameDone` runtime reset (`GAME 0x413440`).
    pub fn reset_for_game_done(&mut self) {
        self.speed = 0.0;
        self.fall_speed = 0.0;
        self.bounces = 0;
        self.hit = false;
        self.hit_actor = None;
        self.game_init_entered = false;
    }
}

// ===========================================================================
// 3. Kind 21: `C_dog` (`0x310` B, `46 B` CT_ACTORDATA)
// ===========================================================================

/// Live derived state for `C_dog` (`ACTOR_DOG = 21`, `0x310` B, vtable `0x623a70`).
#[derive(Clone, Debug, PartialEq)]
pub struct DogActorState {
    // Persisted `CT_ACTORDATA` settings (`46 B`).
    pub version: u8,
    pub walk_speed: f32,
    pub run_speed: f32,
    pub acceleration: f32,
    pub max_energy: f32,
    pub sound_ids: [i32; DOG_SOUND_SLOTS],
    pub damage: f32,
    pub attack_range: f32,
    pub aggressive: bool,

    // Runtime state (`GameInit` / `AI` / `Hit`).
    pub state: DogState,
    pub energy: f32,
    pub speed: f32,
    pub move_dir: [f32; 3],
    pub goal: [f32; 3],
    pub looks_for_enemy: bool,
    pub enemy: Option<ActorReferenceId>,
    pub blood_drops: i32,
    pub bloody_paws: bool,
    pub track_steps_max: i32,
    pub track_steps: i32,
    pub head_lost: bool,
    pub notify_frame: Option<FrameKey>,
    pub game_init_entered: bool,
}

impl Default for DogActorState {
    fn default() -> Self {
        Self::new()
    }
}

impl DogActorState {
    /// Constructor defaults (`C_dog::C_dog`, `GAME 0x434030`).
    pub fn new() -> Self {
        Self {
            version: DOG_DATA_VERSION,
            walk_speed: 1.0,
            run_speed: 5.5,
            acceleration: 4.0,
            max_energy: 100.0,
            sound_ids: DOG_DEFAULT_SOUND_IDS,
            damage: 40.0,
            attack_range: 20.0,
            aggressive: true,
            state: DogState::Idle,
            energy: 100.0,
            speed: 0.0,
            move_dir: [0.0, 0.0, 1.0],
            goal: [0.0; 3],
            looks_for_enemy: true,
            enemy: None,
            blood_drops: 10,
            bloody_paws: false,
            track_steps_max: 10,
            track_steps: 10,
            head_lost: false,
            notify_frame: None,
            game_init_entered: false,
        }
    }

    /// Exact `C_dog::LoadData` (`GAME 0x434410`, `46 B`):
    /// `version: u8` (1, ignored), `walk_speed`, `run_speed`, `acceleration`,
    /// `max_energy`, `sound_ids: [i32; 5]`, `damage`, `attack_range`, `aggressive: bool`.
    pub fn load_data(&mut self, reader: &mut ActorDataReader<'_>) -> usize {
        let start = reader.position();
        let mut version = [0u8; 1];
        if !reader.read_bounded(&mut version) {
            return reader.position() - start;
        }
        self.version = version[0];
        if !read_finite_f32(reader, &mut self.walk_speed)
            || !read_finite_f32(reader, &mut self.run_speed)
            || !read_finite_f32(reader, &mut self.acceleration)
            || !read_finite_f32(reader, &mut self.max_energy)
        {
            return reader.position() - start;
        }
        let mut sounds = [0u8; DOG_SOUND_SLOTS * 4];
        if !reader.read_bounded(&mut sounds) {
            return reader.position() - start;
        }
        for (slot, &chunk) in self.sound_ids.iter_mut().zip(sounds.as_chunks::<4>().0) {
            *slot = i32::from_le_bytes(chunk);
        }
        if !read_finite_f32(reader, &mut self.damage)
            || !read_finite_f32(reader, &mut self.attack_range)
        {
            return reader.position() - start;
        }
        let _ = read_bool(reader, &mut self.aggressive);
        reader.position() - start
    }

    /// Exact 46-byte `C_dog::SaveData` serialization (`GAME 0x4342d0`).
    pub fn save_data_bytes(&self) -> [u8; DOG_DATA_SIZE] {
        let mut out = [0u8; DOG_DATA_SIZE];
        out[0] = DOG_DATA_VERSION;
        out[1..5].copy_from_slice(&self.walk_speed.to_bits().to_le_bytes());
        out[5..9].copy_from_slice(&self.run_speed.to_bits().to_le_bytes());
        out[9..13].copy_from_slice(&self.acceleration.to_bits().to_le_bytes());
        out[13..17].copy_from_slice(&self.max_energy.to_bits().to_le_bytes());
        for (i, id) in self.sound_ids.iter().enumerate() {
            out[17 + i * 4..21 + i * 4].copy_from_slice(&id.to_le_bytes());
        }
        out[37..41].copy_from_slice(&self.damage.to_bits().to_le_bytes());
        out[41..45].copy_from_slice(&self.attack_range.to_bits().to_le_bytes());
        out[45] = u8::from(self.aggressive);
        out
    }

    /// `C_dog::GameInit` runtime initialization (`GAME 0x434690`).
    pub fn apply_game_init(&mut self, dir: [f32; 3], notify_frame: Option<FrameKey>) {
        self.state = DogState::Idle;
        self.energy = self.max_energy;
        self.looks_for_enemy = self.aggressive;
        self.speed = 0.0;
        self.move_dir = dir;
        self.enemy = None;
        self.blood_drops = 0;
        self.bloody_paws = false;
        self.track_steps_max = 10;
        self.track_steps = 10;
        self.head_lost = false;
        self.notify_frame = notify_frame;
        self.game_init_entered = true;
    }

    /// Clean `C_dog::GameDone` runtime reset (`GAME 0x434b70`).
    pub fn reset_for_game_done(&mut self) {
        self.state = DogState::Idle;
        self.speed = 0.0;
        self.enemy = None;
        self.notify_frame = None;
        self.game_init_entered = false;
    }
}

// ===========================================================================
// 4. Kind 22: `C_airplane` (`0x3f0` B, `69 B` CT_ACTORDATA)
// ===========================================================================

/// Live derived state for `C_airplane` (`ACTOR_AIRPLANE = 22`, `0x3f0` B,
/// vtable `0x623318`).
#[derive(Clone, Debug, PartialEq)]
pub struct AirplaneActorState {
    // Persisted `CT_ACTORDATA` settings (`69 B`).
    pub version: u8,
    pub acceleration: f32,
    pub max_speed: f32,
    pub start_speed: f32,
    pub turn_factor: f32,
    pub pitch_min: f32,
    pub pitch_max: f32,
    pub sound_ids: [i32; AIRPLANE_SOUND_SLOTS],
    pub propeller_turn_start: f32,
    pub propeller_turn_max: f32,
    pub propeller_turn_accel: f32,
    pub max_energy: f32,
    pub particle_damaged: i32,
    pub particle_destroyed: i32,
    pub propeller_speed: f32,
    pub taxi_speed: f32,

    // Runtime state (`GameInit` / `Start` / `Vrtule` / `AI_fly`).
    pub flight_state: i32,
    pub active_flight: bool,
    pub engine_energy_left: f32,
    pub engine_energy_right: f32,
    pub speed: f32,
    pub turn_progress: f32,
    pub propeller_angle: f32,
    pub propeller_turn: f32,
    pub propeller_axis: [f32; 3],
    pub show_vrt: bool,
    pub show_on_vrt: bool,
    pub show_damage: bool,
    pub smoke_state_left: i32,
    pub smoke_state_right: i32,
    pub smoke_particle_left: i32,
    pub smoke_particle_right: i32,
    pub vrt_frames: Vec<FrameKey>,
    pub on_vrt_frames: Vec<FrameKey>,
    pub saved_vrt_on: Vec<(FrameKey, bool)>,
    pub saved_on_vrt_on: Vec<(FrameKey, bool)>,
    pub part_frames: [Option<FrameKey>; 4],
    pub game_init_entered: bool,
}

impl Default for AirplaneActorState {
    fn default() -> Self {
        Self::new()
    }
}

impl AirplaneActorState {
    /// Constructor defaults (`C_airplane::C_airplane`, `GAME 0x409390`).
    pub fn new() -> Self {
        Self {
            version: AIRPLANE_DATA_VERSION,
            acceleration: 5.0,
            max_speed: 25.0,
            start_speed: 0.0,
            turn_factor: 1.0,
            pitch_min: 0.8,
            pitch_max: 1.5,
            sound_ids: [
                AIRPLANE_SNDID_IDLE,
                AIRPLANE_SNDID_TAKEOFF,
                AIRPLANE_SNDID_FLIGHT,
            ],
            propeller_turn_start: 0.01,
            propeller_turn_max: 0.1,
            propeller_turn_accel: 0.015,
            max_energy: 400.0,
            particle_damaged: AIRPLANE_PARTICLE_DAMAGED,
            particle_destroyed: AIRPLANE_PARTICLE_DESTROYED,
            propeller_speed: 5.0,
            taxi_speed: 9.0,
            flight_state: AIRPLANE_STATE_NONE,
            active_flight: false,
            engine_energy_left: 400.0,
            engine_energy_right: 400.0,
            speed: 0.0,
            turn_progress: 0.0,
            propeller_angle: 0.0,
            propeller_turn: 0.01,
            propeller_axis: [0.0, 0.0, 1.0],
            show_vrt: false,
            show_on_vrt: false,
            show_damage: false,
            smoke_state_left: 0,
            smoke_state_right: 0,
            smoke_particle_left: -1,
            smoke_particle_right: -1,
            vrt_frames: Vec::new(),
            on_vrt_frames: Vec::new(),
            saved_vrt_on: Vec::new(),
            saved_on_vrt_on: Vec::new(),
            part_frames: [None; 4],
            game_init_entered: false,
        }
    }

    /// Exact `C_airplane::LoadData` (`GAME 0x4097c0`, `69 B`).
    /// Accepts all finite `f32` values including IEEE-754 subnormals
    /// (`0x00000002` / `0x00000001` in retail `mise10-letiste/letadylko`).
    pub fn load_data(&mut self, reader: &mut ActorDataReader<'_>) -> usize {
        let start = reader.position();
        let mut version = [0u8; 1];
        if !reader.read_bounded(&mut version) {
            return reader.position() - start;
        }
        self.version = version[0];
        if !read_finite_f32(reader, &mut self.acceleration)
            || !read_finite_f32(reader, &mut self.max_speed)
            || !read_finite_f32(reader, &mut self.start_speed)
            || !read_finite_f32(reader, &mut self.turn_factor)
            || !read_finite_f32(reader, &mut self.pitch_min)
            || !read_finite_f32(reader, &mut self.pitch_max)
        {
            return reader.position() - start;
        }
        let mut sounds = [0u8; AIRPLANE_SOUND_SLOTS * 4];
        if !reader.read_bounded(&mut sounds) {
            return reader.position() - start;
        }
        for (slot, &chunk) in self.sound_ids.iter_mut().zip(sounds.as_chunks::<4>().0) {
            *slot = i32::from_le_bytes(chunk);
        }
        if !read_finite_f32(reader, &mut self.propeller_turn_start)
            || !read_finite_f32(reader, &mut self.propeller_turn_max)
            || !read_finite_f32(reader, &mut self.propeller_turn_accel)
            || !read_finite_f32(reader, &mut self.max_energy)
            || !read_i32(reader, &mut self.particle_damaged)
            || !read_i32(reader, &mut self.particle_destroyed)
            || !read_finite_f32(reader, &mut self.propeller_speed)
        {
            return reader.position() - start;
        }
        let _ = read_finite_f32(reader, &mut self.taxi_speed);
        reader.position() - start
    }

    /// Exact 69-byte `C_airplane::SaveData` serialization (`GAME 0x409580`).
    pub fn save_data_bytes(&self) -> [u8; AIRPLANE_DATA_SIZE] {
        let mut out = [0u8; AIRPLANE_DATA_SIZE];
        out[0] = AIRPLANE_DATA_VERSION;
        out[1..5].copy_from_slice(&self.acceleration.to_bits().to_le_bytes());
        out[5..9].copy_from_slice(&self.max_speed.to_bits().to_le_bytes());
        out[9..13].copy_from_slice(&self.start_speed.to_bits().to_le_bytes());
        out[13..17].copy_from_slice(&self.turn_factor.to_bits().to_le_bytes());
        out[17..21].copy_from_slice(&self.pitch_min.to_bits().to_le_bytes());
        out[21..25].copy_from_slice(&self.pitch_max.to_bits().to_le_bytes());
        for (i, id) in self.sound_ids.iter().enumerate() {
            out[25 + i * 4..29 + i * 4].copy_from_slice(&id.to_le_bytes());
        }
        out[37..41].copy_from_slice(&self.propeller_turn_start.to_bits().to_le_bytes());
        out[41..45].copy_from_slice(&self.propeller_turn_max.to_bits().to_le_bytes());
        out[45..49].copy_from_slice(&self.propeller_turn_accel.to_bits().to_le_bytes());
        out[49..53].copy_from_slice(&self.max_energy.to_bits().to_le_bytes());
        out[53..57].copy_from_slice(&self.particle_damaged.to_le_bytes());
        out[57..61].copy_from_slice(&self.particle_destroyed.to_le_bytes());
        out[61..65].copy_from_slice(&self.propeller_speed.to_bits().to_le_bytes());
        out[65..69].copy_from_slice(&self.taxi_speed.to_bits().to_le_bytes());
        out
    }

    /// `C_airplane::IsDestroyed` (`GAME 0x40d6c0`): both engines depleted.
    pub fn is_destroyed(&self) -> bool {
        self.engine_energy_left <= 0.0 && self.engine_energy_right <= 0.0
    }

    /// `C_airplane::GameInit` runtime initialization (`GAME 0x409b00`).
    pub fn apply_game_init(
        &mut self,
        vrt_frames: Vec<(FrameKey, bool)>,
        on_vrt_frames: Vec<(FrameKey, bool)>,
        propeller_axis: Option<[f32; 3]>,
        part_frames: [Option<FrameKey>; 4],
    ) {
        self.engine_energy_left = self.max_energy;
        self.engine_energy_right = self.max_energy;
        self.speed = self.start_speed;
        self.propeller_turn = self.propeller_turn_start;
        self.propeller_angle = 0.0;
        self.turn_progress = 0.0;
        self.show_vrt = true;
        self.show_on_vrt = false;
        self.show_damage = false;
        self.active_flight = false;
        self.flight_state = AIRPLANE_STATE_NONE;
        self.smoke_state_left = 0;
        self.smoke_state_right = 0;
        self.smoke_particle_left = -1;
        self.smoke_particle_right = -1;
        if let Some(axis) = propeller_axis {
            self.propeller_axis = axis;
        }
        self.vrt_frames = vrt_frames.iter().map(|&(k, _)| k).collect();
        self.on_vrt_frames = on_vrt_frames.iter().map(|&(k, _)| k).collect();
        self.saved_vrt_on = vrt_frames;
        self.saved_on_vrt_on = on_vrt_frames;
        self.part_frames = part_frames;
        self.game_init_entered = true;
    }

    /// Clean `C_airplane::GameDone` runtime reset (`GAME 0x40a800`).
    pub fn reset_for_game_done(&mut self) {
        self.active_flight = false;
        self.flight_state = AIRPLANE_STATE_NONE;
        self.show_damage = false;
        self.vrt_frames.clear();
        self.on_vrt_frames.clear();
        self.saved_vrt_on.clear();
        self.saved_on_vrt_on.clear();
        self.part_frames = [None; 4];
        self.game_init_entered = false;
    }
}

// ===========================================================================
// 5. Kind 23: `C_seagull` (`0x244` B, `0 B` CT_ACTORDATA)
// ===========================================================================

/// Live derived state for `C_seagull` (`ACTOR_SEAGULL = 23`, `0x244` B).
#[derive(Clone, Debug, PartialEq)]
pub struct SeagullActorState {
    pub bbox: [[f32; 3]; 2],
    pub num_planes: usize,
    pub flock_count: usize,
    pub game_init_entered: bool,
}

impl Default for SeagullActorState {
    fn default() -> Self {
        Self::new()
    }
}

impl SeagullActorState {
    /// Constructor defaults (`C_seagull::C_seagull`, `GAME 0x59e7e0`).
    pub fn new() -> Self {
        Self {
            bbox: [[0.0; 3]; 2],
            num_planes: 0,
            flock_count: 0,
            game_init_entered: false,
        }
    }

    /// `C_seagull::LoadData` (`0x4aa440`): 0-byte no-op returning success.
    pub fn load_data(&mut self, _reader: &mut ActorDataReader<'_>) -> usize {
        0
    }

    /// `C_seagull::GameInit` runtime state (`GAME 0x59e890`).
    pub fn apply_game_init(&mut self) {
        self.bbox = [[f32::MAX; 3], [-f32::MAX; 3]];
        self.num_planes = 0;
        self.flock_count = 0;
        self.game_init_entered = true;
    }

    /// Clean `C_seagull::GameDone` runtime reset (`GAME 0x59f6a0`).
    pub fn reset_for_game_done(&mut self) {
        self.num_planes = 0;
        self.flock_count = 0;
        self.game_init_entered = false;
    }
}

// ===========================================================================
// 6. Kind 24: `C_turnout` (`0x1a0` B, `90 B` CT_ACTORDATA)
// ===========================================================================

/// Switch state for `C_turnout` (`TURNOUT_RAIL1`..`TURNOUT_TO_RAIL2`, `C_turnout.h:9-12`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum TurnoutRailState {
    Rail1 = 0,
    Rail2 = 1,
    ToRail1 = 2,
    ToRail2 = 3,
}

/// Live derived state for `C_turnout` (`ACTOR_TURNOUT = 24`, `0x1a0` B,
/// vtable `0x624d58`).
#[derive(Clone, Debug, PartialEq)]
pub struct TurnoutActorState {
    // Persisted `CT_ACTORDATA` settings (`90 B`).
    pub version: u8,
    pub switched: bool,
    pub max_angle: f32,
    pub turn_speed: f32,
    pub sound_id: i32,
    pub node_id: u32,
    pub rail1_node_id: u32,
    pub rail2_node_id: u32,
    pub rail1_name: [u8; TURNOUT_NAME_LEN],
    pub rail2_name: [u8; TURNOUT_NAME_LEN],

    // Runtime state (`GameInit` / `Start` / `AI`).
    pub state: TurnoutRailState,
    pub angle: f32,
    pub rail1_frame: Option<FrameKey>,
    pub rail2_frame: Option<FrameKey>,
    pub saved_rail1_on: Option<bool>,
    pub saved_rail2_on: Option<bool>,
    pub game_init_entered: bool,
}

impl Default for TurnoutActorState {
    fn default() -> Self {
        Self::new()
    }
}

impl TurnoutActorState {
    /// Constructor defaults (`C_turnout::C_turnout`, `GAME 0x4bc360`).
    pub fn new() -> Self {
        Self {
            version: TURNOUT_DATA_VERSION,
            switched: false,
            max_angle: 0.5,
            turn_speed: 0.004,
            sound_id: 0x85,
            node_id: 0x7b,
            rail1_node_id: 0x7c,
            rail2_node_id: 0x7d,
            rail1_name: fixed_name_buf(b"rail1"),
            rail2_name: fixed_name_buf(b"rail2"),
            state: TurnoutRailState::Rail1,
            angle: 0.5,
            rail1_frame: None,
            rail2_frame: None,
            saved_rail1_on: None,
            saved_rail2_on: None,
            game_init_entered: false,
        }
    }

    /// NUL-terminated prefix of `rail1_name`.
    pub fn rail1_name_bytes(&self) -> &[u8] {
        c_str_prefix(&self.rail1_name)
    }

    /// NUL-terminated prefix of `rail2_name`.
    pub fn rail2_name_bytes(&self) -> &[u8] {
        c_str_prefix(&self.rail2_name)
    }

    /// Exact `C_turnout::LoadData` (`GAME 0x4bc600`, `90 B`):
    /// `version: u8` (0, ignored), `switched: bool`, `max_angle: f32`,
    /// `turn_speed: f32`, `sound_id: i32`, `node_id: u32`, `rail1_node_id: u32`,
    /// `rail2_node_id: u32`, `rail1_name: [u8; 32]`, `rail2_name: [u8; 32]`.
    pub fn load_data(&mut self, reader: &mut ActorDataReader<'_>) -> usize {
        let start = reader.position();
        let mut version = [0u8; 1];
        if !reader.read_bounded(&mut version) {
            return reader.position() - start;
        }
        self.version = version[0];
        if !read_bool(reader, &mut self.switched)
            || !read_finite_f32(reader, &mut self.max_angle)
            || !read_finite_f32(reader, &mut self.turn_speed)
            || !read_i32(reader, &mut self.sound_id)
            || !read_u32(reader, &mut self.node_id)
            || !read_u32(reader, &mut self.rail1_node_id)
            || !read_u32(reader, &mut self.rail2_node_id)
        {
            return reader.position() - start;
        }
        let mut name = [0u8; TURNOUT_NAME_LEN];
        if !reader.read_bounded(&mut name) {
            return reader.position() - start;
        }
        self.rail1_name = name;
        if reader.read_bounded(&mut name) {
            self.rail2_name = name;
        }
        reader.position() - start
    }

    /// Exact 90-byte `C_turnout::SaveData` serialization (`GAME 0x4bc4a0`).
    pub fn save_data_bytes(&self) -> [u8; TURNOUT_DATA_SIZE] {
        let mut out = [0u8; TURNOUT_DATA_SIZE];
        out[0] = TURNOUT_DATA_VERSION;
        out[1] = u8::from(self.switched);
        out[2..6].copy_from_slice(&self.max_angle.to_bits().to_le_bytes());
        out[6..10].copy_from_slice(&self.turn_speed.to_bits().to_le_bytes());
        out[10..14].copy_from_slice(&self.sound_id.to_le_bytes());
        out[14..18].copy_from_slice(&self.node_id.to_le_bytes());
        out[18..22].copy_from_slice(&self.rail1_node_id.to_le_bytes());
        out[22..26].copy_from_slice(&self.rail2_node_id.to_le_bytes());
        out[26..58].copy_from_slice(&self.rail1_name);
        out[58..90].copy_from_slice(&self.rail2_name);
        out
    }

    /// `C_turnout::Start` (`GAME 0x4bd210`): begin swinging to the opposite rail.
    pub fn start_switch(&mut self) -> bool {
        match self.state {
            TurnoutRailState::Rail1 => {
                self.state = TurnoutRailState::ToRail2;
                true
            }
            TurnoutRailState::Rail2 => {
                self.state = TurnoutRailState::ToRail1;
                true
            }
            TurnoutRailState::ToRail1 | TurnoutRailState::ToRail2 => false,
        }
    }

    /// `C_turnout::GameInit` runtime initialization (`GAME 0x4bc8c0`).
    pub fn apply_game_init(
        &mut self,
        rail1: Option<(FrameKey, bool)>,
        rail2: Option<(FrameKey, bool)>,
    ) {
        self.rail1_frame = rail1.map(|(k, _)| k);
        self.saved_rail1_on = rail1.map(|(_, on)| on);
        self.rail2_frame = rail2.map(|(k, _)| k);
        self.saved_rail2_on = rail2.map(|(_, on)| on);
        if self.switched {
            self.state = TurnoutRailState::Rail2;
            self.angle = -self.max_angle;
        } else {
            self.state = TurnoutRailState::Rail1;
            self.angle = self.max_angle;
        }
        self.game_init_entered = true;
    }

    /// Clean `C_turnout::GameDone` runtime reset (`GAME 0x4bcd40`).
    pub fn reset_for_game_done(&mut self) {
        self.rail1_frame = None;
        self.rail2_frame = None;
        self.saved_rail1_on = None;
        self.saved_rail2_on = None;
        self.game_init_entered = false;
    }
}

// ===========================================================================
// 7. Kind 29: `C_scatter` (`0xa0` B, `32 B` CT_ACTORDATA — NO version byte!)
// ===========================================================================

/// Live derived state for `C_scatter` (`ACTOR_SCATTER = 29`, `0xa0` B,
/// vtable `0x6257d0`).
#[derive(Clone, Debug, PartialEq)]
pub struct ScatterActorState {
    // Persisted `CT_ACTORDATA` settings (`32 B`, no version byte).
    pub radius: f32,
    pub counts: [u32; SCATTER_MODEL_SLOTS],
    pub game_init_entered: bool,
}

impl Default for ScatterActorState {
    fn default() -> Self {
        Self::new()
    }
}

impl ScatterActorState {
    /// Constructor defaults (`C_scatter::C_scatter`, `GAME 0x58e350`).
    pub fn new() -> Self {
        Self {
            radius: 1.0,
            counts: [0; SCATTER_MODEL_SLOTS],
            game_init_entered: false,
        }
    }

    /// Exact `C_scatter::LoadData` (`GAME 0x58e470`, `32 B`, NO version byte):
    /// `radius: f32` (`1.0`), `counts: [u32; 7]` (`[0; 7]`).
    pub fn load_data(&mut self, reader: &mut ActorDataReader<'_>) -> usize {
        let start = reader.position();
        if !read_finite_f32(reader, &mut self.radius) {
            return reader.position() - start;
        }
        let mut raw_counts = [0u8; SCATTER_MODEL_SLOTS * 4];
        if reader.read_bounded(&mut raw_counts) {
            for (slot, &chunk) in self.counts.iter_mut().zip(raw_counts.as_chunks::<4>().0) {
                *slot = u32::from_le_bytes(chunk);
            }
        }
        reader.position() - start
    }

    /// Exact 32-byte `C_scatter::SaveData` serialization (`GAME 0x58e420`).
    pub fn save_data_bytes(&self) -> [u8; SCATTER_DATA_SIZE] {
        let mut out = [0u8; SCATTER_DATA_SIZE];
        out[0..4].copy_from_slice(&self.radius.to_bits().to_le_bytes());
        for (i, count) in self.counts.iter().enumerate() {
            out[4 + i * 4..8 + i * 4].copy_from_slice(&count.to_le_bytes());
        }
        out
    }

    pub fn total_instance_count(&self) -> u64 {
        self.counts.iter().map(|&c| u64::from(c)).sum()
    }

    pub fn apply_game_init(&mut self) {
        self.game_init_entered = true;
    }

    pub fn reset_for_game_done(&mut self) {
        self.game_init_entered = false;
    }
}

// ===========================================================================
// 8. Kind 30: `C_wagon` (`0x1a8` B, `0 B` CT_ACTORDATA)
// ===========================================================================

/// Live derived state for `C_wagon` (`ACTOR_WAGON = 30`, `0x1a8` B,
/// vtable `0x624e78`).
#[derive(Clone, Debug, PartialEq)]
pub struct WagonActorState {
    // Constructor defaults (`C_wagon::C_wagon`, `GAME 0x4f1b50`).
    pub num_wagons: i32,
    pub wagon_length: f32,
    pub vehicle_length: f32,
    pub max_speed: f32,
    pub acceleration: f32,

    // Runtime state (`C_wagon::GameInit` `0x4f4d70` / `AI` / `Update`).
    pub drive_speed: f32,
    pub safe_speed: f32,
    pub deactivate_count: i32,
    pub stop_time: u32,
    pub stopped: bool,
    pub found_next: bool,
    pub back_dist: f32,
    pub front_pos: [f32; 3],
    pub back_pos: [f32; 3],
    pub node_dir: [f32; 3],
    pub inv_wheel_radius: f32,
    pub wheel_frames: Vec<FrameKey>,
    pub forward_nodes: Vec<u32>,
    pub back_nodes: Vec<u32>,
    pub event_program: Option<ActorReferenceId>,
    pub event_id: i32,
    pub blocker: Option<ActorReferenceId>,
    pub game_init_entered: bool,
}

impl Default for WagonActorState {
    fn default() -> Self {
        Self::new()
    }
}

impl WagonActorState {
    /// Constructor defaults (`C_wagon::C_wagon`, `GAME 0x4f1b50`).
    pub fn new() -> Self {
        Self {
            num_wagons: 0,
            wagon_length: 9.4,
            vehicle_length: 5.2,
            max_speed: 5.0,
            acceleration: 0.5,
            drive_speed: 0.0,
            safe_speed: 5.0,
            deactivate_count: 2,
            stop_time: 0,
            stopped: false,
            found_next: true,
            back_dist: 9.4 + 30.0,
            front_pos: [0.0; 3],
            back_pos: [0.0; 3],
            node_dir: [0.0; 3],
            inv_wheel_radius: 1.0,
            wheel_frames: Vec::new(),
            forward_nodes: Vec::new(),
            back_nodes: Vec::new(),
            event_program: None,
            event_id: -1,
            blocker: None,
            game_init_entered: false,
        }
    }

    /// `C_wagon::LoadData` (`0x4aa440`): 0-byte no-op returning success.
    pub fn load_data(&mut self, _reader: &mut ActorDataReader<'_>) -> usize {
        0
    }

    /// Exact leaf-name matcher from `C_wagon::GameInit`'s `S_hlp::cbEnumFrame`
    /// (`GAME 0x4f5b30`): takes substring after the last `'.'` (up to first NUL)
    /// and checks case-insensitive prefix `"kolo"`.
    pub fn is_wheel_frame_name(name: &[u8]) -> bool {
        let name = c_str_prefix(name);
        let leaf = match name.iter().rposition(|&b| b == b'.') {
            Some(dot) => &name[dot + 1..],
            None => name,
        };
        leaf.len() >= 4 && leaf[..4].eq_ignore_ascii_case(b"kolo")
    }

    /// `C_wagon::GameInit` runtime initialization (`GAME 0x4f4d70`).
    pub fn apply_game_init(
        &mut self,
        pos: [f32; 3],
        dir: [f32; 3],
        wheel_frames: Vec<FrameKey>,
        inv_wheel_radius: f32,
    ) {
        let dir_n = vec3_normalize_or(dir, [0.0, 0.0, 1.0]);
        let half = self.vehicle_length * 0.5;
        self.node_dir = [0.0; 3];
        self.drive_speed = 0.0;
        self.safe_speed = self.max_speed;
        self.stop_time = 0;
        self.stopped = false;
        self.found_next = true;
        self.deactivate_count = 2;
        self.back_dist = (self.num_wagons.max(0) as f32 + 1.0) * self.wagon_length + 30.0;
        self.front_pos = [
            pos[0] + dir_n[0] * half,
            pos[1] + dir_n[1] * half,
            pos[2] + dir_n[2] * half,
        ];
        self.back_pos = [
            pos[0] - dir_n[0] * half,
            pos[1] - dir_n[1] * half,
            pos[2] - dir_n[2] * half,
        ];
        self.forward_nodes.clear();
        self.back_nodes.clear();
        self.event_program = None;
        self.blocker = None;
        self.wheel_frames = wheel_frames;
        self.inv_wheel_radius = if inv_wheel_radius.is_finite() && inv_wheel_radius > 0.0 {
            inv_wheel_radius
        } else {
            1.0
        };
        self.game_init_entered = true;
    }

    /// Clean `C_wagon::GameDone` runtime reset (`GAME 0x4f5bc0`).
    pub fn reset_for_game_done(&mut self) {
        self.drive_speed = 0.0;
        self.stopped = false;
        self.deactivate_count = 0;
        self.wheel_frames.clear();
        self.forward_nodes.clear();
        self.back_nodes.clear();
        self.event_program = None;
        self.blocker = None;
        self.game_init_entered = false;
    }
}

// ===========================================================================
// 9. Kind 31: `C_irenka` (`0x10c` B, `0 B` CT_ACTORDATA)
// ===========================================================================

/// Live derived state for `C_irenka` (`ACTOR_IRENKA = 31`, `0x10c` B,
/// vtable `0x623e08`).
#[derive(Clone, Debug, PartialEq)]
pub struct IrenkaActorState {
    pub road_block: bool,
    pub active: bool,
    pub line_start: [f32; 2],
    pub line_end: [f32; 2],
    pub spike_bbox: [[f32; 3]; 2],
    pub sphere_center: [f32; 3],
    pub sphere_radius: f32,
    pub inv_matrix: SMatrix,
    pub game_init_entered: bool,
}

impl Default for IrenkaActorState {
    fn default() -> Self {
        Self::new()
    }
}

impl IrenkaActorState {
    /// Constructor defaults (`C_irenka::C_irenka`, `GAME 0x445850`).
    pub fn new() -> Self {
        Self {
            road_block: false,
            active: false,
            line_start: [0.0; 2],
            line_end: [0.0; 2],
            spike_bbox: [[-0.05, 0.0, 0.0], [0.05, 1.0, 0.0]],
            sphere_center: [0.0; 3],
            sphere_radius: 0.5,
            inv_matrix: SMatrix::identity(),
            game_init_entered: false,
        }
    }

    /// `C_irenka::LoadData` (`0x4aa490`): 0-byte no-op returning success.
    pub fn load_data(&mut self, _reader: &mut ActorDataReader<'_>) -> usize {
        0
    }

    /// Compute XZ spike segment (`line_start`/`line_end`) and narrowed spike
    /// box from the frame hierarchy bounds and world matrix
    /// (`C_irenka::GameInit` `GAME 0x4458c0` / `Activate` `GAME 0x445be0`).
    pub fn apply_game_init(
        &mut self,
        bbox: [[f32; 3]; 2],
        sphere_local_center: [f32; 3],
        world_matrix: SMatrix,
        world_scale: [f32; 3],
    ) {
        self.road_block = false;
        self.active = true;
        let min_z = if bbox[0][2].is_finite() {
            bbox[0][2]
        } else {
            -1.0
        };
        let max_z = if bbox[1][2].is_finite() {
            bbox[1][2]
        } else {
            1.0
        };
        let (min_z, max_z) = if max_z >= min_z {
            (min_z, max_z)
        } else {
            (-1.0, 1.0)
        };
        self.spike_bbox = [[-0.05, 0.0, min_z], [0.05, 1.0, max_z]];
        let max_scale = world_scale[0]
            .abs()
            .max(world_scale[1].abs())
            .max(world_scale[2].abs());
        let max_scale = if max_scale.is_finite() && max_scale > 0.0 {
            max_scale
        } else {
            1.0
        };
        let diag = [
            self.spike_bbox[1][0] - self.spike_bbox[0][0],
            self.spike_bbox[1][1] - self.spike_bbox[0][1],
            self.spike_bbox[1][2] - self.spike_bbox[0][2],
        ];
        self.sphere_radius = vec3_len(diag) * max_scale * 0.5;
        let center_local = if sphere_local_center.iter().all(|v| v.is_finite()) {
            [
                sphere_local_center[0],
                sphere_local_center[1] + 0.5,
                sphere_local_center[2],
            ]
        } else {
            [0.0, 0.5, (min_z + max_z) * 0.5]
        };
        self.sphere_center = world_matrix.transform_point(center_local);
        self.inv_matrix = world_matrix
            .inverse()
            .map(|(inv, _)| inv)
            .unwrap_or_else(|_| SMatrix::identity());

        let start = world_matrix.transform_point([0.0, 0.0, min_z]);
        let end = world_matrix.transform_point([0.0, 0.0, max_z]);
        self.line_start = [start[0], start[2]];
        self.line_end = [end[0], end[2]];
        self.game_init_entered = true;
    }

    /// 2D XZ tire-path intersection against the spike segment (`C_irenka::ZapichameSi`,
    /// `GAME 0x445da0`).
    pub fn zapichame_si(&self, from: [f32; 3], to: [f32; 3]) -> bool {
        let p = [from[0], from[2]];
        let mut d = [to[0] - from[0], to[2] - from[2]];
        let d_sq = d[0] * d[0] + d[1] * d[1];
        if !d_sq.is_finite() {
            return false;
        }
        if d_sq < 0.01 {
            let len = d_sq.sqrt();
            if len > 1e-8 {
                d = [d[0] / len * 0.1, d[1] / len * 0.1];
            } else {
                d = [0.0, 0.1];
            }
        }
        let e = [
            self.line_end[0] - self.line_start[0],
            self.line_end[1] - self.line_start[1],
        ];
        let denom = e[0] * d[1] - e[1] * d[0];
        if !denom.is_finite() || denom.abs() < 1e-8 {
            return false;
        }
        let diff = [p[0] - self.line_start[0], p[1] - self.line_start[1]];
        let t_spike = (diff[0] * d[1] - diff[1] * d[0]) / denom;
        let t_move = (diff[0] * e[1] - diff[1] * e[0]) / denom;
        (0.0..=1.0).contains(&t_spike) && (0.0..=1.0).contains(&t_move)
    }

    /// Clean `C_irenka::GameDone` runtime reset (`GAME 0x445b70`).
    pub fn reset_for_game_done(&mut self) {
        self.active = false;
        self.game_init_entered = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode_hex(hex: &str) -> Vec<u8> {
        let clean: String = hex.chars().filter(|c| !c.is_whitespace()).collect();
        assert_eq!(clean.len() % 2, 0);
        (0..clean.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&clean[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn retail_mise11_vila_zidle_dyn_object_24b_roundtrip() {
        // Exact 24-byte CT_ACTORDATA from retail A1.dta `missions\MISE11-VILA\scene2.bin` `@zidle`.
        let retail = decode_hex("11000000 00002042 9a99193f 00000041 cdcc4c3e 00 cdcdcd");
        assert_eq!(retail.len(), DYN_OBJECT_DATA_SIZE);
        let mut state = DynObjectActorState::new();
        let mut reader = ActorDataReader::new(&retail);
        assert_eq!(state.load_data(&mut reader), Ok(DYN_OBJECT_DATA_SIZE));
        assert_eq!(reader.position(), DYN_OBJECT_DATA_SIZE);
        assert_eq!(state.density.to_bits(), 0x4220_0000); // 40.0
        assert_eq!(state.friction.to_bits(), 0x3f19_999a); // 0.6
        assert_eq!(state.side_friction.to_bits(), 0x4100_0000); // 8.0
        assert_eq!(state.restitution.to_bits(), 0x3e4c_cccd); // 0.2
        assert!(!state.is_cylinder);

        // SaveData round-trip matches all semantic bytes (bytes 0..21; tail 21..24 is padding).
        let saved = state.save_data_bytes();
        assert_eq!(&saved[..21], &retail[..21]);
        let mut reloaded = DynObjectActorState::new();
        let mut r2 = ActorDataReader::new(&saved);
        assert_eq!(reloaded.load_data(&mut r2), Ok(DYN_OBJECT_DATA_SIZE));
        assert_eq!(reloaded, state);
    }

    #[test]
    fn dyn_object_bad_version_rejected_without_reading_further_and_truncated_tail_keeps_defaults() {
        // Version != 0x11 must fail immediately after the 4-byte version word.
        let mut bad = decode_hex("10000000 00002042 9a99193f 00000041 cdcc4c3e 01 000000");
        let defaults = DynObjectActorState::new();
        let mut state = DynObjectActorState::new();
        let mut reader = ActorDataReader::new(&bad);
        assert_eq!(
            state.load_data(&mut reader),
            Err(DynObjectLoadError::VersionMismatch {
                found: 0x10,
                expected: 0x11,
            })
        );
        assert_eq!(reader.position(), 4);
        assert_eq!(state, defaults);

        // Truncated version (< 4 B) must fail without advancing or mutating defaults.
        let mut short_reader = ActorDataReader::new(&[0x11, 0x00]);
        assert_eq!(
            state.load_data(&mut short_reader),
            Err(DynObjectLoadError::TruncatedVersion)
        );
        assert_eq!(short_reader.position(), 0);
        assert_eq!(state, defaults);

        // Truncated tail after valid version 0x11 preserves remaining defaults field-by-field.
        bad[0] = 0x11;
        let mut state = DynObjectActorState::new();
        let mut trunc = ActorDataReader::new(&bad[..12]); // version + density + friction only
        assert_eq!(state.load_data(&mut trunc), Ok(12));
        assert_eq!(state.density, 40.0);
        assert_eq!(state.friction.to_bits(), 0x3f19_999a);
        assert_eq!(state.side_friction, 2.5);
        assert_eq!(state.restitution, 0.6);
        assert!(!state.is_cylinder);

        // GameInit clamping turns non-positive parameters into native floors.
        state.density = 0.0;
        state.friction = -1.0;
        state.side_friction = 0.0;
        state.restitution = -0.5;
        state.clamp_physics_params();
        assert_eq!(state.density, 1.0);
        assert_eq!(state.friction, 0.1);
        assert_eq!(state.side_friction, 0.1);
        assert_eq!(state.restitution, 0.1);
    }

    #[test]
    fn retail_mise04_motorest_pes_dog_46b_roundtrip_and_truncation() {
        // Exact 46-byte CT_ACTORDATA from retail A1.dta `missions\MISE04-MOTOREST\scene2.bin` `pes`.
        let retail = decode_hex(
            "01 3333b33f 0000b040 00008040 00004842 \
             7f000000 7f000000 7e000000 81000000 80000000 \
             00002042 0000a041 01",
        );
        assert_eq!(retail.len(), DOG_DATA_SIZE);
        let mut state = DogActorState::new();
        let mut reader = ActorDataReader::new(&retail);
        assert_eq!(state.load_data(&mut reader), DOG_DATA_SIZE);
        assert_eq!(state.version, 1);
        assert_eq!(state.walk_speed.to_bits(), 0x3fb3_3333); // 1.4
        assert_eq!(state.run_speed, 5.5);
        assert_eq!(state.acceleration, 4.0);
        assert_eq!(state.max_energy, 50.0);
        assert_eq!(state.sound_ids, [0x7f, 0x7f, 0x7e, 0x81, 0x80]);
        assert_eq!(state.damage, 40.0);
        assert_eq!(state.attack_range, 20.0);
        assert!(state.aggressive);
        assert_eq!(state.save_data_bytes().as_slice(), retail.as_slice());

        // Truncated 9-byte payload updates version/walk_speed/run_speed and keeps other defaults.
        let mut partial = DogActorState::new();
        let mut r_trunc = ActorDataReader::new(&retail[..9]);
        assert_eq!(partial.load_data(&mut r_trunc), 9);
        assert_eq!(partial.walk_speed.to_bits(), 0x3fb3_3333);
        assert_eq!(partial.run_speed, 5.5);
        assert_eq!(partial.acceleration, 4.0);
        assert_eq!(partial.max_energy, 100.0);
        assert_eq!(partial.sound_ids, DOG_DEFAULT_SOUND_IDS);
        assert!(partial.aggressive);
    }

    #[test]
    fn retail_mise10_letiste_letadylko_airplane_69b_preserves_subnormals() {
        // Exact 69-byte CT_ACTORDATA from retail A1.dta `missions\MISE10-LETISTE\scene2.bin` `letadylko`.
        // Contains subnormal IEEE-754 f32 values `0x00000002` and `0x00000001` in
        // `propeller_turn_start` / `propeller_turn_max`.
        let retail = decode_hex(
            "01 00002041 56550542 0000c841 000080bf 0000803f 00002041 \
             84000000 84000000 84000000 \
             02000000 01000000 8fc2753c 0000803f \
             02000000 01000000 0000a040 0000a041",
        );
        assert_eq!(retail.len(), AIRPLANE_DATA_SIZE);
        let mut state = AirplaneActorState::new();
        let mut reader = ActorDataReader::new(&retail);
        assert_eq!(state.load_data(&mut reader), AIRPLANE_DATA_SIZE);
        assert_eq!(state.version, 1);
        assert_eq!(state.acceleration, 10.0);
        assert_eq!(state.max_speed.to_bits(), 0x4205_5556);
        assert_eq!(state.start_speed, 25.0);
        assert_eq!(state.turn_factor, -1.0);
        assert_eq!(state.pitch_min, 1.0);
        assert_eq!(state.pitch_max, 10.0);
        assert_eq!(state.sound_ids, [0x84, 0x84, 0x84]);
        assert!(state.propeller_turn_start.is_subnormal());
        assert!(state.propeller_turn_max.is_subnormal());
        assert_eq!(state.propeller_turn_start.to_bits(), 0x0000_0002);
        assert_eq!(state.propeller_turn_max.to_bits(), 0x0000_0001);
        assert_eq!(state.propeller_turn_accel.to_bits(), 0x3c75_c28f); // 0.015
        assert_eq!(state.max_energy, 1.0);
        assert_eq!(state.particle_damaged, 2);
        assert_eq!(state.particle_destroyed, 1);
        assert_eq!(state.propeller_speed, 5.0);
        assert_eq!(state.taxi_speed, 20.0);
        assert_eq!(state.save_data_bytes().as_slice(), retail.as_slice());
    }

    #[test]
    fn retail_mise16_letiste_xletadlo17413_airplane_69b_roundtrip() {
        // Exact 69-byte CT_ACTORDATA from retail A1.dta `missions\MISE16-LETISTE\scene2.bin` `xletadlo17413`.
        let retail = decode_hex(
            "01 00000040 1dc7b141 00000000 0000803f cdcc4c3f 6666e63f \
             82000000 83000000 84000000 \
             0ad7233c cdcccc3d 8fc2753c 00007a43 \
             09000000 06000000 56558540 398e1b41",
        );
        assert_eq!(retail.len(), AIRPLANE_DATA_SIZE);
        let mut state = AirplaneActorState::new();
        let mut reader = ActorDataReader::new(&retail);
        assert_eq!(state.load_data(&mut reader), AIRPLANE_DATA_SIZE);
        assert_eq!(state.acceleration, 2.0);
        assert_eq!(state.max_speed.to_bits(), 0x41b1_c71d);
        assert_eq!(state.start_speed, 0.0);
        assert_eq!(state.turn_factor, 1.0);
        assert_eq!(state.pitch_min.to_bits(), 0x3f4c_cccd);
        assert_eq!(state.pitch_max.to_bits(), 0x3fe6_6666);
        assert_eq!(state.sound_ids, [0x82, 0x83, 0x84]);
        assert_eq!(state.propeller_turn_start.to_bits(), 0x3c23_d70a);
        assert_eq!(state.propeller_turn_max.to_bits(), 0x3dcc_cccd);
        assert_eq!(state.propeller_turn_accel.to_bits(), 0x3c75_c28f);
        assert_eq!(state.max_energy, 250.0);
        assert_eq!(state.particle_damaged, 9);
        assert_eq!(state.particle_destroyed, 6);
        assert_eq!(state.propeller_speed.to_bits(), 0x4085_5556);
        assert_eq!(state.taxi_speed.to_bits(), 0x411b_8e39);
        assert_eq!(state.save_data_bytes().as_slice(), retail.as_slice());
    }

    #[test]
    fn retail_mise15_pristav_vrch_turnout_90b_roundtrip_and_truncation() {
        // Exact 90-byte CT_ACTORDATA from retail A1.dta `missions\MISE15-PRISTAV\scene2.bin` `vrch`.
        let retail = decode_hex(
            "00 00 9a99993f 6f12833b 85000000 01000000 02000000 03000000 \
             767968626b330000cdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd \
             767968626b340000cdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd",
        );
        assert_eq!(retail.len(), TURNOUT_DATA_SIZE);
        let mut state = TurnoutActorState::new();
        let mut reader = ActorDataReader::new(&retail);
        assert_eq!(state.load_data(&mut reader), TURNOUT_DATA_SIZE);
        assert_eq!(state.version, 0);
        assert!(!state.switched);
        assert_eq!(state.max_angle.to_bits(), 0x3f99_999a); // 1.2
        assert_eq!(state.turn_speed.to_bits(), 0x3b83_126f); // 0.004
        assert_eq!(state.sound_id, 0x85);
        assert_eq!(state.node_id, 1);
        assert_eq!(state.rail1_node_id, 2);
        assert_eq!(state.rail2_node_id, 3);
        assert_eq!(state.rail1_name_bytes(), b"vyhbk3");
        assert_eq!(state.rail2_name_bytes(), b"vyhbk4");
        assert_eq!(state.save_data_bytes().as_slice(), retail.as_slice());

        // Truncated 10-byte payload leaves node ids & rail names at constructor defaults.
        let mut partial = TurnoutActorState::new();
        let mut r_trunc = ActorDataReader::new(&retail[..10]);
        assert_eq!(partial.load_data(&mut r_trunc), 10);
        assert_eq!(partial.max_angle.to_bits(), 0x3f99_999a);
        assert_eq!(partial.turn_speed.to_bits(), 0x3b83_126f);
        assert_eq!(partial.sound_id, 0x85);
        assert_eq!(partial.node_id, 0x7b);
        assert_eq!(partial.rail1_node_id, 0x7c);
        assert_eq!(partial.rail2_node_id, 0x7d);
        assert_eq!(partial.rail1_name_bytes(), b"rail1");
        assert_eq!(partial.rail2_name_bytes(), b"rail2");
    }

    #[test]
    fn scatter_32b_no_version_byte_roundtrip_and_truncation() {
        let mut src = ScatterActorState::new();
        src.radius = 7.5;
        src.counts = [12, 0, 5, 3, 0, 1, 9];
        let bytes = src.save_data_bytes();
        assert_eq!(bytes.len(), SCATTER_DATA_SIZE);

        let mut loaded = ScatterActorState::new();
        let mut reader = ActorDataReader::new(&bytes);
        assert_eq!(loaded.load_data(&mut reader), SCATTER_DATA_SIZE);
        assert_eq!(loaded, src);
        assert_eq!(loaded.total_instance_count(), 30);

        // Truncated 4B reads only radius, keeping default counts `[0; 7]`.
        let mut partial = ScatterActorState::new();
        let mut r_trunc = ActorDataReader::new(&bytes[..4]);
        assert_eq!(partial.load_data(&mut r_trunc), 4);
        assert_eq!(partial.radius, 7.5);
        assert_eq!(partial.counts, [0; SCATTER_MODEL_SLOTS]);
    }

    #[test]
    fn wagon_wheel_name_matching_and_irenka_spike_segment() {
        assert!(WagonActorState::is_wheel_frame_name(b"kolo1"));
        assert!(WagonActorState::is_wheel_frame_name(b"vag.Kolo_LP"));
        assert!(WagonActorState::is_wheel_frame_name(
            b"train.sub.KOLO02\0tail"
        ));
        assert!(!WagonActorState::is_wheel_frame_name(b"kol"));
        assert!(!WagonActorState::is_wheel_frame_name(b"xkolo1"));
        assert!(!WagonActorState::is_wheel_frame_name(b"kolo.body"));

        let mut spike = IrenkaActorState::new();
        let mut world = SMatrix::identity();
        world.elements[12] = 10.0;
        world.elements[14] = 20.0;
        spike.apply_game_init(
            [[-0.2, 0.0, -2.0], [0.2, 0.3, 2.0]],
            [0.0, 0.0, 0.0],
            world,
            [1.0, 1.0, 1.0],
        );
        assert_eq!(spike.line_start, [10.0, 18.0]);
        assert_eq!(spike.line_end, [10.0, 22.0]);
        assert!(spike.zapichame_si([9.0, 0.0, 20.0], [11.0, 0.0, 20.0]));
        assert!(!spike.zapichame_si([9.0, 0.0, 25.0], [11.0, 0.0, 25.0]));
    }
}
