//! C_railway derived storage for the original PC actor lifecycle.
//!
//! Game.exe SHA25608398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27;
//! constructor RVA0x865b0, Init0x868c0, LoadData0x86a20, destructor0x86760.
//! The original PS2 kind8 factory calls __ct__9C_railwayFv. Member names below
//! are descriptive PC projections; no PS2 member layout is assumed.
//!
//! PR3 parity (mafia-re `pr3` ba71d6e): `SaveData` 0x486920 writes the type
//! byte plus six words (+0x1a8/+0x1b0/+0x1ac/+0x1b4/+0x1b8/+0x1bc);
//! `LoadData` 0x486a20 reads them back. [`RailwayState::save_payload`] and
//! [`RailwayState::load_payload`] implement that round-trip over caller-owned
//! bytes.

#![forbid(unsafe_code)]

#[path = "railway_game_init.rs"]
pub mod game_init;
pub use game_init::{
    REntry, RailAnimDef, RailDoors, RailDummy, RailDummyCollision, RailEntries, RailEntry,
    RailGlass, RailGlassBackend, RailHuman, RailHumanAnimBackend, RailLight, RailMaterialId,
    RailMeshId, RailSeatRow, RailSeats, RailSemaphore, RailTimer, RailWindow, RailwayGlobalState,
    RailwayRuntimeState, ScheduleItem, SeatOccupant, SemaphoreAxis,
};

use crate::actor_world::ACTSTATE_NONE;
use crate::animation_blending::AnimationMachine;
use crate::frame_sound::SoundKey;
use crate::frame_transform::FrameKey;
use crate::game_collision::{
    DynamicCollisionKey, DynamicCollisionObject, GameCollision, DYNCOLLF_LOWER, DYNCOLLF_RAIL,
    DYNCOLLF_UPPER, DYNCOLL_OBB, DYNCOLL_SPHERE,
};
use crate::mesh_bounds::MeshBoundVolume;
use crate::mission_components::WebPathView;
use crate::mission_session_navigation::{WEBF_ONEWAY, WEBF_SEMAPHORE, WEBF_STOP};
use crate::native_transform::{vector_length, SMatrix};
use crate::script_scheduler::{ActorReferenceId, FrameReferenceId};
use crate::using_object::UsingObjects;

/// 3D vector alias used in public return signatures (`S_vector`).
pub type RailVec3 = [f32; 3];

/// Anti-OOM cap on generated using-object entries (`(num_wagons + 1) * num_entries`).
pub const MAX_RAILWAY_ENTRIES: usize = 65_536;
/// Anti-OOM cap on simultaneous passengers tracked in `RailwayRuntimeState::persons`.
pub const MAX_RAILWAY_PERSONS: usize = 256;
/// Anti-OOM cap on `RailwayGlobalState::shedule_table` entries.
pub const MAX_RAILWAY_SCHEDULE_ITEMS: usize = 4_096;
/// Loop-safety cap on web-node traversal in `C_railway::FindVehicleAhead`.
pub const MAX_RAILWAY_AHEAD_STEPS: usize = 65_536;

/// `C_actor::type` constants tested by `C_railway::Collide` & `PreduceMovement`.
pub const RAILWAY_ACTOR_CAR: u32 = 4;
pub const RAILWAY_ACTOR_RAILWAY: u32 = 8;
pub const RAILWAY_ACTOR_DYN_OBJECT: u32 = 9;
pub const RAILWAY_ACTOR_DON_OCAS: u32 = 0x13;

/// `g_collision` constants used by `C_railway::Collide` (`g_colls.h:39,140`).
pub const RAILWAY_COLLHF_DYNAMIC: u32 = 0x40;
pub const RAILWAY_COLF_ALL: u32 = 0xffff_ffff;

const RAILWAY_MRG_ZERO: f32 = 1.0e-8_f32;
const RAILWAY_PI: f32 = core::f32::consts::PI;

/// Actual untouched allocation bytes after the inherited0x70-byte C_actor.
/// Pointer words overwritten by construction are not promoted into owners.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RailwaySeed {
    pub bytes_70_36f: [u8; 0x300],
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RailwayVectorSlot {
    At7c,
    AtA8,
    AtEc,
    At100,
    At250,
    At260,
    At278,
}
impl RailwayVectorSlot {
    pub fn control_offset(self) -> usize {
        match self {
            Self::At7c => 0x7c,
            Self::AtA8 => 0xa8,
            Self::AtEc => 0xec,
            Self::At100 => 0x100,
            Self::At250 => 0x250,
            Self::At260 => 0x260,
            Self::At278 => 0x278,
        }
    }
}
/// Non-owning identity of backing supplied by the actual heap owner. Native
/// addresses in static fixtures are identities, never host pointers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RailwayAllocation(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RailwayVectorHeader {
    pub control: u8,
    pub begin: Option<RailwayAllocation>,
    pub end: u32,
    pub capacity_end: u32,
}
#[derive(Debug)]
pub struct RailwayState {
    bytes_70_36f: [u8; 0x300],
    runtime: Option<RailwayRuntimeState>,
}
impl RailwayState {
    pub(crate) fn allocation(seed: RailwaySeed) -> Self {
        Self {
            bytes_70_36f: seed.bytes_70_36f,
            runtime: None,
        }
    }
    pub(crate) fn complete_constructor(&mut self, identity: u32) {
        let high = (identity >> 24) as u8;
        for slot in [
            RailwayVectorSlot::At7c,
            RailwayVectorSlot::AtA8,
            RailwayVectorSlot::AtEc,
            RailwayVectorSlot::At100,
            RailwayVectorSlot::At250,
            RailwayVectorSlot::At260,
            RailwayVectorSlot::At278,
        ] {
            let offset = slot.control_offset();
            self.byte_mut(offset, high);
            for field in [4, 8, 12] {
                self.put_word(offset + field, 0);
            }
        }
        for (offset, value) in [
            (0x158, 0),
            (0x15c, 200),
            // S_rail_human constructor4832e0 at railway+2b0; actual PS2
            // __ct__12S_rail_humanFv corroborates its role, not the PC layout. Its intermediate
            // +40=200 store is followed by+40=0 before returning.
            (0x2ec, 0),
            (0x2f0, 0),
            (0x2f4, 0x12),
            (0x340, 0),
            (0xdc, 0),
            (0x1a8, 1),
            (0x1b0, 0x41880000),
            (0x1ac, 0x41000000),
            (0x1b4, 0x41480000),
            (0x1b8, 0x40400000),
            (0x1bc, 0x461c4000),
            (0x1c0, 0x38d1b717),
            (0xd8, 10000),
            (0x2b8, 0),
            (0x2b4, 0),
            (0x28c, 0),
            (0x290, 0),
            (0x294, 0),
            (0x1dc, 0),
            (0x160, 0),
            (0x164, 0),
        ] {
            self.put_word(offset, value);
        }
        self.byte_mut(0x1d9, 0);
    }
    pub fn bytes(&self) -> &[u8; 0x300] {
        &self.bytes_70_36f
    }
    pub(crate) fn word(&self, offset: usize) -> u32 {
        u32::from_le_bytes(
            self.bytes_70_36f[offset - 0x70..offset - 0x70 + 4]
                .try_into()
                .unwrap(),
        )
    }
    pub fn vector(&self, slot: RailwayVectorSlot) -> RailwayVectorHeader {
        let offset = slot.control_offset();
        let begin = self.word(offset + 4);
        RailwayVectorHeader {
            control: self.bytes_70_36f[offset - 0x70],
            begin: (begin != 0).then_some(RailwayAllocation(begin)),
            end: self.word(offset + 8),
            capacity_end: self.word(offset + 12),
        }
    }
    pub(crate) fn put_word(&mut self, offset: usize, value: u32) {
        self.bytes_70_36f[offset - 0x70..offset - 0x70 + 4].copy_from_slice(&value.to_le_bytes());
    }
    fn byte_mut(&mut self, offset: usize, value: u8) {
        self.bytes_70_36f[offset - 0x70] = value;
    }
    pub(crate) fn clear_vector(&mut self, slot: RailwayVectorSlot) {
        for offset in [4, 8, 12] {
            self.put_word(slot.control_offset() + offset, 0);
        }
    }
    /// Original read-mode, opened nested-chunk branch. Insufficient remaining
    /// bytes skip that field without advancing, as the native guards do. The
    /// caller already owns the decoded file bytes; this does not emulate file
    /// write mode, unbounded chunk stacks or failed dtaRead side effects.
    pub(crate) fn load_payload(&mut self, bytes: &[u8]) -> usize {
        let mut position = usize::from(!bytes.is_empty()); // version byte discarded
        for offset in [0x1a8, 0x1b0, 0x1ac, 0x1b4, 0x1b8, 0x1bc] {
            if let Some(word) = bytes.get(position..position + 4) {
                self.put_word(offset, u32::from_le_bytes(word.try_into().unwrap()));
                position += 4;
            }
        }
        position
    }

    /// Original `C_railway::SaveData` 0x486920: type byte zero plus the six
    /// words in `load_payload` order. Returns the 25-byte payload; the caller
    /// owns the chunk framing.
    pub fn save_payload(&self) -> [u8; 25] {
        let mut out = [0u8; 25];
        out[0] = 0;
        for (i, offset) in [0x1a8, 0x1b0, 0x1ac, 0x1b4, 0x1b8, 0x1bc]
            .into_iter()
            .enumerate()
        {
            out[1 + i * 4..1 + (i + 1) * 4].copy_from_slice(&self.word(offset).to_le_bytes());
        }
        out
    }

    /// Material index read by `C_railway::GetMaterialID` (a materials.def
    /// index into the material list; descriptive name).
    pub fn material_word(&self) -> u32 {
        self.word(0x2ac)
    }

    /// Number of wagons (`+0x1a8`, `SaveData`/`LoadData`).
    pub fn num_wagons(&self) -> i32 {
        self.word(0x1a8) as i32
    }

    /// Vehicle body length (`+0x1ac`, default `8.0`).
    pub fn vehicle_length(&self) -> f32 {
        f32::from_bits(self.word(0x1ac))
    }

    /// Wagon length (`+0x1b0`, default `17.0`).
    pub fn wagon_length(&self) -> f32 {
        f32::from_bits(self.word(0x1b0))
    }

    /// Maximum speed (`+0x1b4`, default `12.5`).
    pub fn max_speed(&self) -> f32 {
        f32::from_bits(self.word(0x1b4))
    }

    /// Acceleration (`+0x1b8`, default `3.0`).
    pub fn acceleration(&self) -> f32 {
        f32::from_bits(self.word(0x1b8))
    }

    /// Vehicle mass (`+0x1bc`, default `10000.0`).
    pub fn vehicle_mass(&self) -> f32 {
        f32::from_bits(self.word(0x1bc))
    }

    /// Owned runtime state populated by `C_railway::GameInit`.
    pub fn runtime(&self) -> Option<&RailwayRuntimeState> {
        self.runtime.as_ref()
    }

    /// Mutable owned runtime state populated by `C_railway::GameInit`.
    pub fn runtime_mut(&mut self) -> Option<&mut RailwayRuntimeState> {
        self.runtime.as_mut()
    }

    /// Install or clear the owned [`RailwayRuntimeState`].
    pub fn set_runtime(&mut self, runtime: Option<RailwayRuntimeState>) {
        self.runtime = runtime;
    }

    /// Initialize an owned [`RailwayRuntimeState`] seeded from this actor's
    /// constructed/loaded parameters (`+0x1a8..+0x1bc`).
    pub fn init_runtime_from_loaded(&mut self) -> &mut RailwayRuntimeState {
        let mut rt = RailwayRuntimeState::new();
        rt.num_wagons = self.num_wagons();
        rt.vehicle_length = self.vehicle_length();
        rt.wagon_length = self.wagon_length();
        rt.max_speed = self.max_speed();
        rt.acceleration = self.acceleration();
        rt.vehicle_mass = self.vehicle_mass();
        rt.inv_mass = if rt.vehicle_mass != 0.0 {
            1.0_f32 / rt.vehicle_mass
        } else {
            0.0_f32
        };
        rt.material = self.material_word() as i32;
        self.runtime = Some(rt);
        self.runtime.as_mut().unwrap()
    }

    #[cfg(test)] // Test-only staging writer for the material word.
    pub(crate) fn set_material_word(&mut self, value: u32) {
        self.put_word(0x2ac, value);
    }

    /// Original `C_railway::DuplicateFrom`, GAME RVA 0x868f0 (VA 0x4868f0;
    /// mafia-re game/vehicles/C_railway.cpp:28-34 at pin 113b5b6): runs the
    /// base copy (caller-owned), then copies the two derived words
    /// (+0x1a8/+0x1b4). No other derived word is read.
    #[allow(dead_code)] // Credited RVA port; production caller (base copy owner) not wired yet.
    pub(crate) fn duplicate_from(&mut self, other: &Self) {
        for offset in [0x1a8, 0x1b4] {
            let word = other.word(offset);
            self.put_word(offset, word);
        }
    }
}

/// Extra save-game bytes written by `C_railway` past the base `C_actor`
/// payload (the save payload itself stays a `C_chunk` owner effect).
pub const RAILWAY_SAVE_GAME_EXTRA: i32 = 80;

/// Original `C_railway::SaveGameGetSize`, GAME RVA 0x96e40 (VA 0x496e40;
/// mafia-re game/vehicles/C_railway.cpp:101-105 at pin 113b5b6): the base
/// size plus 80. 32-bit wrapping matches the native `int` addition.
pub fn railway_save_game_size(base_size: i32) -> i32 {
    base_size.wrapping_add(RAILWAY_SAVE_GAME_EXTRA)
}

/// Original `C_railway::GetMaterialID`, GAME RVA 0x98a70 (VA 0x498a70;
/// mafia-re game/vehicles/C_railway.cpp:135-139 at pin 113b5b6): returns
/// the material word at +0x2ac, a materials.def index.
pub fn railway_material_id(state: &RailwayState) -> u32 {
    state.material_word()
}

/// `C_railway::Lock` entry, GAME RVA 0x97980 (VA 0x497980; mafia-re
/// `game/vehicles/C_railway.cpp:4688-4692`).
pub const RAILWAY_LOCK_ENTRY: u32 = 0x497980;
/// `C_railway::Unlock` entry, GAME RVA 0x97990 (VA 0x497990; mafia-re
/// `game/vehicles/C_railway.cpp:4695-4700`).
pub const RAILWAY_UNLOCK_ENTRY: u32 = 0x497990;
/// `C_railway::GetVagon` entry, GAME RVA 0x96e10 (VA 0x496e10; mafia-re
/// `game/vehicles/C_railway.cpp:4550-4558`).
pub const RAILWAY_GET_VAGON_ENTRY: u32 = 0x496e10;
/// `C_railway::GetEntry` entry, GAME RVA 0x95d30 (VA 0x495d30; mafia-re
/// `game/vehicles/C_railway.cpp:4165-4174`).
pub const RAILWAY_GET_ENTRY_ENTRY: u32 = 0x495d30;
/// `C_railway::SetRainDummy` entry, GAME RVA 0x989a0 (VA 0x4989a0; mafia-re
/// `game/vehicles/C_railway.cpp:4961-4980`).
pub const RAILWAY_SET_RAIN_DUMMY_ENTRY: u32 = 0x4989a0;
/// `C_railway::AddOuterEntries` entry, GAME RVA 0x95100 (VA 0x495100; mafia-re
/// `game/vehicles/C_railway.cpp:4015-4020`).
pub const RAILWAY_ADD_OUTER_ENTRIES_ENTRY: u32 = 0x495100;
/// `C_railway::AddInnerEntries` entry, GAME RVA 0x95160 (VA 0x495160; mafia-re
/// `game/vehicles/C_railway.cpp:4023-4028`).
pub const RAILWAY_ADD_INNER_ENTRIES_ENTRY: u32 = 0x495160;
/// `C_railway::RemoveOuterEntries` entry, GAME RVA 0x951c0 (VA 0x4951c0;
/// mafia-re `game/vehicles/C_railway.cpp:4031-4036`).
pub const RAILWAY_REMOVE_OUTER_ENTRIES_ENTRY: u32 = 0x4951c0;
/// `C_railway::RemoveInnerEntries` entry, GAME RVA 0x95220 (VA 0x495220;
/// mafia-re `game/vehicles/C_railway.cpp:4039-4044`).
pub const RAILWAY_REMOVE_INNER_ENTRIES_ENTRY: u32 = 0x495220;
/// `C_railway::ChangeState` entry, GAME RVA 0x98060 (VA 0x498060; mafia-re
/// `game/vehicles/C_railway.cpp:4779-4814`).
pub const RAILWAY_CHANGE_STATE_ENTRY: u32 = 0x498060;

/// Actor type discriminants tested by `C_railway::GetEntry` (`C_actor.h:19,20,46`).
pub const RAILWAY_ACTOR_PLAYER: u32 = 2;
pub const RAILWAY_ACTOR_HUMAN: u32 = 3;
pub const RAILWAY_ACTOR_ENTITY: u32 = 0x1b;

/// Actor snapshot passed to [`railway_get_entry`] (`C_railway::GetEntry`
/// `0x495d30`, `GetInnerEntry` `0x495ab0`, `GetOuterEntry` `0x495280`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RailwayEntryActor {
    /// `act->GetType()` (`ACTOR_PLAYER` = 2, `ACTOR_HUMAN` = 3, `ACTOR_ENTITY` = 0x1b).
    pub actor_type: u32,
    /// `((C_human *)act)->GetCar() != NULL`: true when the human is aboard a vehicle.
    pub in_car: bool,
    /// `act->frame->GetPos()` / `act->GetPos()`.
    pub pos: [f32; 3],
    /// `act->GetFrame()->GetWorldPos()`.
    pub world_pos: [f32; 3],
    /// `act->GetDir()`.
    pub dir: [f32; 3],
    /// `((C_human *)act)->wagon` (0 for main vehicle, 1..=num_wagons for wagons).
    pub wagon: u32,
}

/// Resolved boarding/exiting entry returned by [`railway_get_entry`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RailwayEntryResult {
    /// Entry stand point (local for inner entry, world for outer entry).
    pub pos: [f32; 3],
    /// Normalized direction (out of vehicle for inner entry, into vehicle for outer entry).
    pub dir: [f32; 3],
    /// Wagon index (0 for the vehicle itself, 1..=num_wagons for wagons).
    pub wagon: u32,
}

/// Backend hooks for [`railway_change_state`] (`C_railway::ChangeState` `0x498060`,
/// `mafia-re/game/vehicles/C_railway.cpp:4779-4814`).
pub trait RailwayChangeStateBackend {
    type Error;
    /// Equivalent of `sound->LinkTo(NULL, 0); sound->SetOn(false); sound->Release();`.
    fn release_sound(&mut self, sound: SoundKey) -> Result<(), Self::Error>;
    /// Equivalent of `extra_sound->LinkTo(NULL, 0); extra_sound->SetOn(false); extra_sound->Release();`.
    fn release_extra_sound(&mut self, frame: FrameKey) -> Result<(), Self::Error>;
    /// Equivalent of `mafiaIndicators.RadarRemoveObject(&colls[idx])`.
    fn radar_remove_object(&mut self, key: DynamicCollisionKey) -> Result<(), Self::Error>;
    /// Equivalent of `gifCollision.DynErase(&colls[idx])`.
    fn dyn_erase(&mut self, coll: &mut DynamicCollisionObject) -> Result<(), Self::Error>;
    /// Equivalent of `frame->SetOn(on)`.
    fn set_frame_on(&mut self, frame: FrameKey, on: bool) -> Result<(), Self::Error>;
}

/// Backend hooks for [`railway_set_rain_dummy`] (`C_railway::SetRainDummy`
/// `0x4989a0`, `mafia-re/game/vehicles/C_railway.cpp:4961-4980`).
pub trait RailwayRainDummyBackend {
    type Error;
    /// Equivalent of `act_mission->GetScene()->GetWeatherSystemParam(WS_PARAM_ON) != 0`.
    fn weather_system_on(&self) -> bool;
    /// Equivalent of `frm->GetHRBoundVolume(bvol)` returning `bvol.bbox`.
    fn get_hr_bound_box(&mut self, frame: FrameKey) -> Result<[[f32; 3]; 2], Self::Error>;
    /// Equivalent of `rain_dummy->SetBBox(bbox)`.
    fn set_dummy_bbox(&mut self, dummy: FrameKey, bbox: [[f32; 3]; 2]) -> Result<(), Self::Error>;
    /// Equivalent of `rain_dummy->LinkTo(parent, flags)`.
    fn link_frame(
        &mut self,
        child: FrameKey,
        parent: Option<FrameKey>,
        flags: u32,
    ) -> Result<(), Self::Error>;
    /// Equivalent of `act_mission->GetScene()->WeatherSystemAddDummy(rain_dummy)`.
    fn weather_add_dummy(&mut self, dummy: FrameKey) -> Result<(), Self::Error>;
    /// Equivalent of `act_mission->GetScene()->WeatherSystemDelDummy(rain_dummy)`.
    fn weather_del_dummy(&mut self, dummy: FrameKey) -> Result<(), Self::Error>;
}

fn vec3_sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn vec3_add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn vec3_scale(v: [f32; 3], s: f32) -> [f32; 3] {
    [v[0] * s, v[1] * s, v[2] * s]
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

fn vec3_square(v: [f32; 3]) -> f32 {
    v[0] * v[0] + v[1] * v[1] + v[2] * v[2]
}

fn vec3_normalize(v: [f32; 3]) -> [f32; 3] {
    let len = vector_length(v);
    if len.is_finite() && len > 0.0 {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        [0.0; 3]
    }
}

fn vec3_angle_to(a: [f32; 3], b: [f32; 3]) -> f32 {
    let denom = vector_length(a) * vector_length(b);
    if !denom.is_finite() || denom <= RAILWAY_MRG_ZERO {
        return 0.0;
    }
    let cos = vec3_dot(a, b) / denom;
    if !cos.is_finite() {
        return 0.0;
    }
    cos.clamp(-1.0, 1.0).acos()
}

fn vec3_rotate_by_matrix(v: [f32; 3], m: &SMatrix) -> [f32; 3] {
    let e = &m.elements;
    [
        v[0] * e[0] + v[1] * e[4] + v[2] * e[8],
        v[0] * e[1] + v[1] * e[5] + v[2] * e[9],
        v[0] * e[2] + v[1] * e[6] + v[2] * e[10],
    ]
}

fn angle_to_2d(a: [f32; 2], b: [f32; 2]) -> f32 {
    let aa = a[1].atan2(a[0]);
    let ab = b[1].atan2(b[0]);
    let mut angle = ab - aa;
    if !angle.is_finite() {
        return 0.0;
    }
    if angle < -RAILWAY_PI {
        angle += RAILWAY_PI * 2.0_f32;
    }
    if angle > RAILWAY_PI {
        angle -= RAILWAY_PI * 2.0_f32;
    }
    angle
}

fn rotate_dir_y(v: [f32; 3], angle: f32) -> [f32; 3] {
    if !angle.is_finite() {
        return vec3_normalize([v[0], 0.0, v[2]]);
    }
    let s = angle.sin();
    let c = angle.cos();
    let x = v[0] * c - v[2] * s;
    let z = v[0] * s + v[2] * c;
    vec3_normalize([x, 0.0, z])
}

/// Original `C_railway::GetNearestVagon`, GAME RVA 0x92d60 (VA 0x492d60;
/// `mafia-re/game/vehicles/C_railway.cpp:3486-3502`): returns `0` for the main
/// vehicle or `1..=num_wagons` for the wagon whose position is nearest to `point`.
pub fn railway_get_nearest_vagon(runtime: &RailwayRuntimeState, point: RailVec3) -> u32 {
    let mut best = vec3_square(vec3_sub(runtime.pos, point));
    let mut nearest = 0u32;
    let num_wagons = runtime.num_wagons.max(0) as usize;
    for (i, &wpos) in runtime.wagon_pos.iter().take(num_wagons).enumerate() {
        let dist = vec3_square(vec3_sub(wpos, point));
        if dist < best {
            best = dist;
            nearest = (i + 1) as u32;
        }
    }
    nearest
}

/// Original `C_railway::Lock`, GAME RVA 0x97980 (VA 0x497980; mafia-re
/// `game/vehicles/C_railway.cpp:4688-4692`): increments `lock_count` for a
/// passenger boarding or leaving the rail vehicle.
pub fn railway_lock(runtime: &mut RailwayRuntimeState) {
    runtime.lock();
}

/// Original `C_railway::Unlock`, GAME RVA 0x97990 (VA 0x497990; mafia-re
/// `game/vehicles/C_railway.cpp:4695-4700`): decrements `lock_count` down to 0
/// when a passenger finishes boarding/leaving or dies in transit.
pub fn railway_unlock(runtime: &mut RailwayRuntimeState) {
    runtime.unlock();
}

/// Original `C_railway::GetVagon`, GAME RVA 0x96e10 (VA 0x496e10; mafia-re
/// `game/vehicles/C_railway.cpp:4550-4558`): returns the main vehicle's frame
/// when `wagon == 0`, `None` when `wagon > num_wagons`, or `wagon_frames[wagon - 1]`.
pub fn railway_get_vagon(
    runtime: &RailwayRuntimeState,
    main_frame: Option<FrameKey>,
    wagon: u32,
) -> Option<FrameKey> {
    if wagon == 0 {
        return main_frame;
    }
    if runtime.num_wagons < 0 || wagon > runtime.num_wagons as u32 {
        return None;
    }
    runtime
        .wagon_frames
        .get((wagon - 1) as usize)
        .copied()
        .flatten()
}

/// Original `C_railway::GetInnerEntry(C_actor*, S_vector*, S_vector*, uint*)`,
/// GAME RVA 0x95ab0 (VA 0x495ab0; `mafia-re/game/vehicles/C_railway.cpp:4139-4162`):
/// selects the nearest local inner entry to `actor.pos + actor.dir`, returning
/// its local position, normalized outward direction `outer - inner`, and
/// `actor.wagon`.
pub fn railway_get_inner_entry_actor(
    runtime: &RailwayRuntimeState,
    actor: &RailwayEntryActor,
) -> Option<RailwayEntryResult> {
    let mut best: Option<usize> = None;
    let mut best_dist = 1000.0_f32;
    let mut out_pos = [0.0_f32; 3];
    let p = vec3_add(actor.pos, actor.dir);
    for (i, entry) in runtime.entries.entries.iter().enumerate() {
        let dist = vec3_square(vec3_sub(entry.inner_pos, p));
        if dist < best_dist {
            best_dist = dist;
            out_pos = entry.inner_pos;
            best = Some(i);
        }
    }
    let best_idx = best?;
    let best_entry = runtime.entries.entries[best_idx];
    let dir = vec3_normalize(vec3_sub(best_entry.outer_pos, best_entry.inner_pos));
    Some(RailwayEntryResult {
        pos: out_pos,
        dir,
        wagon: actor.wagon,
    })
}

/// Original `C_railway::GetOuterEntry(C_actor*, S_vector*, S_vector*, uint*)`,
/// GAME RVA 0x95280 (VA 0x495280; `mafia-re/game/vehicles/C_railway.cpp:4048-4102`):
/// finds the nearest wagon to `actor.pos`, selects its nearest world-space outer
/// entry to `actor.world_pos`, and returns its world position, normalized inward
/// direction `inner_world - outer_world`, and wagon index.
pub fn railway_get_outer_entry_actor(
    runtime: &RailwayRuntimeState,
    actor: &RailwayEntryActor,
    main_frame_matrix: &SMatrix,
    wagon_frame_matrices: &[SMatrix],
) -> Option<RailwayEntryResult> {
    let wagon = railway_get_nearest_vagon(runtime, actor.pos);
    if runtime.num_wagons < 0
        || wagon > runtime.num_wagons as u32
        || runtime.entries.entries.is_empty()
    {
        return None;
    }
    let matrix = if wagon != 0 {
        wagon_frame_matrices.get((wagon - 1) as usize)?
    } else {
        main_frame_matrix
    };

    let mut best: Option<usize> = None;
    let mut best_dist = 1000.0_f32;
    let mut out_pos = [0.0_f32; 3];
    for (i, entry) in runtime.entries.entries.iter().enumerate() {
        let p = matrix.transform_point(entry.outer_pos);
        let d = vec3_sub(p, actor.world_pos);
        // Preserve C++ summation order: wagon branch sums y*y + x*x + z*z, main sums x*x + y*y + z*z.
        let dist = if wagon != 0 {
            d[1] * d[1] + d[0] * d[0] + d[2] * d[2]
        } else {
            vec3_square(d)
        };
        if dist < best_dist {
            best_dist = dist;
            out_pos = p;
            best = Some(i);
        }
    }
    let best_idx = best?;
    let inner_world = matrix.transform_point(runtime.entries.entries[best_idx].inner_pos);
    let dir = vec3_normalize(vec3_sub(inner_world, out_pos));
    Some(RailwayEntryResult {
        pos: out_pos,
        dir,
        wagon,
    })
}

/// Original `C_railway::GetEntry`, GAME RVA 0x95d30 (VA 0x495d30; mafia-re
/// `game/vehicles/C_railway.cpp:4165-4174`): selects the nearest inner entry
/// (`GetInnerEntry`, `0x495ab0`) when `actor` is `ACTOR_PLAYER`, `ACTOR_HUMAN`,
/// or `ACTOR_ENTITY` and currently aboard a vehicle (`in_car`); otherwise selects
/// the nearest outer entry (`GetOuterEntry`, `0x495280`) on the nearest wagon.
pub fn railway_get_entry(
    runtime: &RailwayRuntimeState,
    actor: &RailwayEntryActor,
    main_frame_matrix: &SMatrix,
    wagon_frame_matrices: &[SMatrix],
) -> Option<RailwayEntryResult> {
    let is_human_actor = matches!(
        actor.actor_type,
        RAILWAY_ACTOR_PLAYER | RAILWAY_ACTOR_HUMAN | RAILWAY_ACTOR_ENTITY
    );
    if is_human_actor && actor.in_car {
        return railway_get_inner_entry_actor(runtime, actor);
    }
    railway_get_outer_entry_actor(runtime, actor, main_frame_matrix, wagon_frame_matrices)
}

/// Original `C_railway::SetRainDummy`, GAME RVA 0x989a0 (VA 0x4989a0; mafia-re
/// `game/vehicles/C_railway.cpp:4961-4980`): when `inside` is true and the scene
/// weather system is on, copies `frame`'s hierarchical bounding box onto
/// `globals.rain_dummy`, links it to `frame` with flags `0`, and registers it
/// with the weather system; when `inside` is false, unlinks `rain_dummy` and
/// removes it from the weather system. Returns whether an action was applied.
pub fn railway_set_rain_dummy<B: RailwayRainDummyBackend>(
    globals: &RailwayGlobalState,
    inside: bool,
    frame: Option<FrameKey>,
    backend: &mut B,
) -> Result<bool, B::Error> {
    let Some(dummy) = globals.rain_dummy else {
        return Ok(false);
    };
    if inside {
        if backend.weather_system_on() {
            if let Some(frm) = frame {
                let bbox = backend.get_hr_bound_box(frm)?;
                backend.set_dummy_bbox(dummy, bbox)?;
                backend.link_frame(dummy, Some(frm), 0)?;
                backend.weather_add_dummy(dummy)?;
                return Ok(true);
            }
        }
        Ok(false)
    } else {
        backend.link_frame(dummy, None, 0)?;
        backend.weather_del_dummy(dummy)?;
        Ok(true)
    }
}

/// Original `C_railway::AddOuterEntries`, GAME RVA 0x95100 (VA 0x495100;
/// mafia-re `game/vehicles/C_railway.cpp:4015-4020`): registers all
/// `(num_wagons + 1) * entries.num_entries` outer boarding using objects.
pub fn railway_add_outer_entries(
    runtime: &RailwayRuntimeState,
    actor: ActorReferenceId,
    using_objects: &mut UsingObjects,
) {
    runtime.add_outer_entries(actor, using_objects);
}

/// Original `C_railway::AddInnerEntries`, GAME RVA 0x95160 (VA 0x495160;
/// mafia-re `game/vehicles/C_railway.cpp:4023-4028`): registers all
/// `(num_wagons + 1) * entries.num_entries` inner exit using objects.
pub fn railway_add_inner_entries(
    runtime: &RailwayRuntimeState,
    actor: ActorReferenceId,
    using_objects: &mut UsingObjects,
) {
    runtime.add_inner_entries(actor, using_objects);
}

/// Original `C_railway::RemoveOuterEntries`, GAME RVA 0x951c0 (VA 0x4951c0;
/// mafia-re `game/vehicles/C_railway.cpp:4031-4036`): unregisters all outer
/// boarding using objects.
pub fn railway_remove_outer_entries(
    runtime: &RailwayRuntimeState,
    actor: ActorReferenceId,
    using_objects: &mut UsingObjects,
) -> Result<(), String> {
    runtime.remove_outer_entries(actor, using_objects)
}

/// Original `C_railway::RemoveInnerEntries`, GAME RVA 0x95220 (VA 0x495220;
/// mafia-re `game/vehicles/C_railway.cpp:4039-4044`): unregisters all inner
/// exit using objects.
pub fn railway_remove_inner_entries(
    runtime: &RailwayRuntimeState,
    actor: ActorReferenceId,
    using_objects: &mut UsingObjects,
) -> Result<(), String> {
    runtime.remove_inner_entries(actor, using_objects)
}

/// Original `C_railway::ChangeState`, GAME RVA 0x98060 (VA 0x498060; mafia-re
/// `game/vehicles/C_railway.cpp:4779-4814`): when `act_state == ACTSTATE_NONE`,
/// unlinks/stops/releases all three sound slots and `extra_sound`, removes radar
/// markers (when `!metro`), erases main and wagon dynamic collisions, and turns
/// off main and wagon frames. Returns `Ok(true)` when the `ACTSTATE_NONE`
/// teardown ran, `Ok(false)` otherwise.
pub fn railway_change_state<B: RailwayChangeStateBackend>(
    runtime: &mut RailwayRuntimeState,
    act_state: u32,
    main_frame: Option<FrameKey>,
    backend: &mut B,
) -> Result<bool, B::Error> {
    if act_state != ACTSTATE_NONE {
        return Ok(false);
    }
    for slot in &mut runtime.sounds {
        if let Some(sound) = slot.take() {
            backend.release_sound(sound)?;
        }
    }
    if let Some(extra) = runtime.extra_sound.take() {
        backend.release_extra_sound(extra)?;
    }
    if !runtime.metro {
        if let Some(coll) = runtime.colls.first() {
            backend.radar_remove_object(coll.key())?;
        }
    }
    if let Some(coll) = runtime.colls.first_mut() {
        backend.dyn_erase(coll)?;
    }
    if let Some(frame) = main_frame {
        backend.set_frame_on(frame, false)?;
    }
    let num_wagons = runtime.num_wagons.max(0) as usize;
    for i in 0..num_wagons {
        if let Some(Some(wagon_frame)) = runtime.wagon_frames.get(i).copied() {
            backend.set_frame_on(wagon_frame, false)?;
        }
        if !runtime.metro {
            if let Some(coll) = runtime.colls.get(i + 1) {
                backend.radar_remove_object(coll.key())?;
            }
        }
        if let Some(coll) = runtime.colls.get_mut(i + 1) {
            backend.dyn_erase(coll)?;
        }
    }
    Ok(true)
}

// ---------------------------------------------------------------------------
// Wave 10 C_railway behavioral ports (39 functions, mafia-re c894500)
// ---------------------------------------------------------------------------

/// Backend hooks for [`railway_destroy`] (`C_railway::~C_railway`, `0x486760`)
/// and [`railway_scalar_deleting_destructor`] (`0x486740`).
pub trait RailwayDestructorBackend {
    type Error;
    /// Equivalent of `frame->GetType() == FRAME_MODEL`.
    fn frame_is_model(&self, frame: FrameKey) -> bool;
    /// Equivalent of `((I3D_model *)frame)->StopAnimation(slot)`.
    fn stop_model_animation(&mut self, frame: FrameKey, slot: u32) -> Result<(), Self::Error>;
}

/// One point along the railway look-ahead collision curve
/// (`g_collision::gcol_CurveSphereStruct`, 0x10 bytes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RailCurveSphere {
    pub pos: RailVec3,
    pub t: f32,
}

/// Car obstacle snapshot passed to [`railway_preduce_movement`]
/// (`C_railway::PreduceMovement`, `0x48e780`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RailwayObstacleCar {
    pub actor_type: u32,
    pub pos: RailVec3,
    pub dir: RailVec3,
    pub velocity: RailVec3,
    pub speed: f32,
    /// `car->GetAIPos(true)` (used when moving opposite to the railway's direction).
    pub ai_pos_front: RailVec3,
    /// `car->GetAIPos(false)` (used when moving along the railway's direction).
    pub ai_pos_back: RailVec3,
}

/// Pedestrian traffic element snapshot passed to [`railway_preduce_movement`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RailwayObstaclePedestrian {
    pub pos: RailVec3,
    pub dir: RailVec3,
}

/// Obstacle pools tested by [`railway_preduce_movement`].
#[derive(Clone, Copy, Debug, Default)]
pub struct RailwayObstacles<'a> {
    pub active_cars: &'a [RailwayObstacleCar],
    pub traffic_cars: &'a [RailwayObstacleCar],
    pub pedestrians: &'a [RailwayObstaclePedestrian],
    pub inactive_cars: &'a [RailwayObstacleCar],
}

/// Sphere sweep hit returned by [`RailwayCollideBackend::test_sphere_b`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RailwaySphereHit {
    pub flags: u32,
    pub owner: ActorReferenceId,
    pub owner_type: u32,
    pub frame: Option<FrameKey>,
    pub hitpos: RailVec3,
    pub normal: RailVec3,
}

/// Dynamic object kinematics returned by
/// [`RailwayCollideBackend::dyn_object_get_rvel_mass`] (`C_dyn_object::GetRVelMass`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RailwayDynObjectVelMass {
    pub r_rel: RailVec3,
    pub vel: RailVec3,
    pub mass: f32,
    pub inv_inertia_matrix: SMatrix,
}

/// Backend hooks for [`railway_collide`] (`C_railway::Collide`, `0x490140`).
pub trait RailwayCollideBackend {
    type Error;
    fn get_frame_pos(&self, frame: FrameKey) -> Result<RailVec3, Self::Error>;
    fn set_frame_transform_and_update(
        &mut self,
        frame: FrameKey,
        pos: RailVec3,
        dir: RailVec3,
    ) -> Result<(), Self::Error>;
    #[allow(clippy::too_many_arguments)]
    fn test_sphere_b(
        &mut self,
        exclude_owner: Option<DynamicCollisionKey>,
        from: RailVec3,
        move_vec: RailVec3,
        radius: f32,
        dyn_flags: u32,
        level_flags: u32,
    ) -> Result<Option<RailwaySphereHit>, Self::Error>;
    fn car_do_collision_static(
        &mut self,
        target: ActorReferenceId,
        hitpos: RailVec3,
        normal: RailVec3,
        velocity: RailVec3,
    ) -> Result<(), Self::Error>;
    fn dyn_object_get_rvel_mass(
        &mut self,
        target: ActorReferenceId,
        hitpos: RailVec3,
    ) -> Result<RailwayDynObjectVelMass, Self::Error>;
    fn actor_collision(
        &mut self,
        target: ActorReferenceId,
        hitpos: RailVec3,
        impulse: RailVec3,
        normal: RailVec3,
        mass: f32,
        hit_frame: Option<FrameKey>,
    ) -> Result<(), Self::Error>;
}

/// Sound hooks for [`railway_do_brousicka`] (`C_railway::DoBrousicka`, `0x497cc0`).
pub trait RailwayBrousickaBackend {
    type Error;
    fn set_volume(&mut self, sound: SoundKey, volume: f32) -> Result<(), Self::Error>;
    fn is_playing(&self, sound: SoundKey, streaming: bool) -> Result<bool, Self::Error>;
    fn set_on(&mut self, sound: SoundKey, on: bool) -> Result<(), Self::Error>;
    fn update(&mut self, sound: SoundKey) -> Result<(), Self::Error>;
}

/// Backend hooks for [`railway_add_person`] (`C_railway::AddPerson`, `0x4928e0`).
pub trait RailwayAddPersonBackend {
    type Error;
    fn get_frame_pos(&self, frame: FrameKey) -> Result<RailVec3, Self::Error>;
    fn get_world_matrix(&self, frame: FrameKey) -> Result<SMatrix, Self::Error>;
    fn get_hr_bound_volume(&self, frame: FrameKey) -> Result<MeshBoundVolume, Self::Error>;
    fn init_anim_machine(&mut self, frame: FrameKey) -> Result<AnimationMachine, Self::Error>;
    fn hide_target_frames(&mut self, frame: FrameKey) -> Result<(), Self::Error>;
    fn frame_reference(&self, frame: FrameKey) -> FrameReferenceId;
    fn rnd(&mut self, bound: u32) -> u32;
}

/// Backend hooks for [`railway_traffic_ai`] (`C_railway::trafficAI`, `0x4845f0`).
pub trait RailwayTrafficAiBackend: RailHumanAnimBackend {
    fn get_frame_pos(&self, frame: FrameKey) -> Result<RailVec3, Self::Error>;
    fn get_frame_world_pos(&self, frame: FrameKey) -> Result<RailVec3, Self::Error>;
    fn get_frame_dir(&self, frame: FrameKey) -> Result<RailVec3, Self::Error>;
    fn get_frame_world_dir(&self, frame: FrameKey) -> Result<RailVec3, Self::Error>;
    fn get_frame_world_matrix(&self, frame: FrameKey) -> Result<SMatrix, Self::Error>;
    fn set_frame_pos(&mut self, frame: FrameKey, pos: RailVec3) -> Result<(), Self::Error>;
    fn set_frame_dir(&mut self, frame: FrameKey, dir: RailVec3) -> Result<(), Self::Error>;
    fn update_frame(&mut self, frame: FrameKey) -> Result<(), Self::Error>;
    fn link_frame_to_parent(
        &mut self,
        child: FrameKey,
        parent: Option<FrameKey>,
    ) -> Result<(), Self::Error>;
    fn set_frame_sector(&mut self, frame: FrameKey) -> Result<(), Self::Error>;
    fn recompile_anim_matrix(
        &mut self,
        machine: &mut AnimationMachine,
        matrix: &SMatrix,
    ) -> Result<(), Self::Error>;
    fn active_anim_time(&self, machine: &AnimationMachine) -> Result<(u32, u32), Self::Error>;
    fn test_line_in_vehicle(
        &mut self,
        wagon_index: usize,
        from: RailVec3,
        dir: RailVec3,
        flags: u32,
    ) -> Result<Option<RailVec3>, Self::Error>;
    fn is_woman(&self, frame: FrameKey) -> Result<bool, Self::Error>;
    fn dying_neck_foot_in_parent(
        &self,
        frame: FrameKey,
    ) -> Result<Option<(RailVec3, RailVec3)>, Self::Error>;
    fn get_hr_bound_volume(&self, frame: FrameKey) -> Result<MeshBoundVolume, Self::Error>;
    fn frame_reference(&self, frame: FrameKey) -> FrameReferenceId;
    fn add_free_person(&mut self, frame: FrameKey, is_tram: bool) -> Result<(), Self::Error>;
    fn rnd(&mut self, bound: u32) -> u32;
}

/// Original `C_railway::C_railway`, GAME RVA 0x865b0 (VA 0x4865b0;
/// `mafia-re/game/vehicles/C_railway.cpp:1006-1027`): resets class static
/// `salina_v_kine = false` and initializes a fresh [`RailwayRuntimeState`] with
/// the native constructor defaults (`num_wagons = 1`, `wagon_length = 17.0`,
/// `vehicle_length = 8.0`, `max_speed = 12.5`, `acceleration = 3.0`,
/// `vehicle_mass = 10000.0`, `inv_mass = 1e-4`, `state_time = 10000`,
/// `rlw_state = RLW_DRIVE`, `collided = false`).
pub fn railway_construct(globals: &mut RailwayGlobalState) -> RailwayRuntimeState {
    globals.salina_v_kine = false;
    let mut rt = RailwayRuntimeState::new();
    rt.collided = false;
    rt.rlw_state = game_init::RLW_DRIVE;
    rt.num_wagons = 1;
    rt.wagon_length = 17.0_f32;
    rt.vehicle_length = 8.0_f32;
    rt.max_speed = 12.5_f32;
    rt.acceleration = 3.0_f32;
    rt.vehicle_mass = 10_000.0_f32;
    rt.inv_mass = 1.0_f32 / rt.vehicle_mass;
    rt.state_time = 10_000;
    rt.driver.anim_container = None;
    rt.driver.frame_model = None;
    rt.sounds = [None; 3];
    rt.semaphore_axis = None;
    rt.ahead = None;
    rt.coll_frame = None;
    rt
}

/// Original `C_railway::~C_railway`, GAME RVA 0x86760 (VA 0x486760;
/// `mafia-re/game/vehicles/C_railway.cpp:1031-1036`): stops animation 0 on the
/// main frame if it is a model frame, resets `horn_timer` to 0, and releases
/// owned runtime vectors.
pub fn railway_destroy<B: RailwayDestructorBackend>(
    runtime: &mut RailwayRuntimeState,
    main_frame: Option<FrameKey>,
    backend: &mut B,
) -> Result<(), B::Error> {
    if let Some(frame) = main_frame {
        if backend.frame_is_model(frame) {
            backend.stop_model_animation(frame, 0)?;
        }
    }
    runtime.horn_timer.reset(0);
    runtime.back_nodes.clear();
    runtime.forward_nodes.clear();
    runtime.dummy_colls.clear();
    runtime.person_colls.clear();
    runtime.persons.clear();
    runtime.lights.clear();
    Ok(())
}

/// Original `C_railway::`scalar deleting destructor'`, GAME RVA 0x86740
/// (VA 0x486740; `mafia-re/game/vehicles/C_railway.h:627-628`): executes
/// [`railway_destroy`] (`~C_railway`) and returns `true` when bit 0 of `flags`
/// requests heap deallocation.
pub fn railway_scalar_deleting_destructor<B: RailwayDestructorBackend>(
    runtime: &mut RailwayRuntimeState,
    main_frame: Option<FrameKey>,
    flags: u32,
    backend: &mut B,
) -> Result<bool, B::Error> {
    railway_destroy(runtime, main_frame, backend)?;
    Ok((flags & 1) != 0)
}

/// Original `C_railway::LoadData`, GAME RVA 0x86a20 (VA 0x486a20;
/// `mafia-re/game/vehicles/C_railway.cpp:1072-1083`): reads the version byte
/// plus the six serialized words (`num_wagons`, `wagon_length`,
/// `vehicle_length`, `max_speed`, `acceleration`, `vehicle_mass`) into
/// [`RailwayState`] and optionally synchronizes a live [`RailwayRuntimeState`].
pub fn railway_load_data(
    state: &mut RailwayState,
    runtime: Option<&mut RailwayRuntimeState>,
    bytes: &[u8],
) -> usize {
    let consumed = state.load_payload(bytes);
    if let Some(rt) = runtime {
        rt.num_wagons = state.num_wagons();
        rt.wagon_length = state.wagon_length();
        rt.vehicle_length = state.vehicle_length();
        rt.max_speed = state.max_speed();
        rt.acceleration = state.acceleration();
        rt.vehicle_mass = state.vehicle_mass();
        rt.inv_mass = if rt.vehicle_mass.is_finite() && rt.vehicle_mass.abs() > RAILWAY_MRG_ZERO {
            1.0_f32 / rt.vehicle_mass
        } else {
            0.0_f32
        };
    }
    consumed
}

/// Original `C_railway::SetSalinaVKine`, GAME RVA 0x11ad70 (VA 0x51ad70;
/// `mafia-re/game/vehicles/C_railway.h:471-474`): sets the class-level
/// `salina_v_kine` traffic-visibility flag.
pub fn railway_set_salina_v_kine(globals: &mut RailwayGlobalState, visible: bool) {
    globals.set_salina_v_kine(visible);
}

/// Original `C_railway::MemRead`, GAME RVA 0x132150 (VA 0x532150;
/// `mafia-re/game/vehicles/C_railway.cpp:4569-4573`): copies `count * size`
/// bytes from `buf[*cursor..]` into `dst` and advances `*cursor`, guarding
/// against multiplication/addition overflow and out-of-bounds slices.
pub fn railway_mem_read(
    buf: &[u8],
    cursor: &mut usize,
    dst: &mut [u8],
    count: u32,
    size: u32,
) -> Result<usize, &'static str> {
    let byte_len = (count as usize)
        .checked_mul(size as usize)
        .ok_or("MemRead byte length overflow")?;
    if dst.len() < byte_len {
        return Err("MemRead destination buffer too small");
    }
    let end = cursor
        .checked_add(byte_len)
        .ok_or("MemRead cursor overflow")?;
    if end > buf.len() {
        return Err("MemRead source buffer exhausted");
    }
    dst[..byte_len].copy_from_slice(&buf[*cursor..end]);
    *cursor = end;
    Ok(byte_len)
}

/// Original `C_railway::MemWrite`, GAME RVA 0x1334f0 (VA 0x5334f0;
/// `mafia-re/game/vehicles/C_railway.cpp:4562-4566`): copies `count * size`
/// bytes from `src` into `buf[*cursor..]` and advances `*cursor`, guarding
/// against multiplication/addition overflow and out-of-bounds slices.
pub fn railway_mem_write(
    buf: &mut [u8],
    cursor: &mut usize,
    src: &[u8],
    count: u32,
    size: u32,
) -> Result<usize, &'static str> {
    let byte_len = (count as usize)
        .checked_mul(size as usize)
        .ok_or("MemWrite byte length overflow")?;
    if src.len() < byte_len {
        return Err("MemWrite source buffer too small");
    }
    let end = cursor
        .checked_add(byte_len)
        .ok_or("MemWrite cursor overflow")?;
    if end > buf.len() {
        return Err("MemWrite destination buffer exhausted");
    }
    buf[*cursor..end].copy_from_slice(&src[..byte_len]);
    *cursor = end;
    Ok(byte_len)
}

/// Original `C_railway::CreateBackVector`, GAME RVA 0x86c30 (VA 0x486c30;
/// `mafia-re/game/vehicles/C_railway.cpp:1093-1115`): extends `back_nodes`
/// backward along `WEBF_ONEWAY` connections up to 100 nodes or 3 nodes past
/// `back_dist`.
pub fn railway_create_back_vector(
    runtime: &mut RailwayRuntimeState,
    web: &WebPathView<'_>,
    pos: RailVec3,
) -> Result<(), String> {
    runtime.create_back_vector(web, pos)
}

/// Original `C_railway::CreateForwardVector`, GAME RVA 0x86db0 (VA 0x486db0;
/// `mafia-re/game/vehicles/C_railway.cpp:1121-1159`): extends `forward_nodes`
/// along open connections until accumulated length passes `dist` or 100 nodes.
pub fn railway_create_forward_vector(
    runtime: &mut RailwayRuntimeState,
    web: &WebPathView<'_>,
    index: u32,
    dist: f32,
) -> Result<(), String> {
    runtime.create_forward_vector(web, index, dist)
}

/// Original `C_railway::IsStopPoint`, GAME RVA 0xf28c0 (VA 0x4f28c0;
/// `mafia-re/game/vehicles/C_railway.cpp:1171-1174`): returns whether web node
/// `index` has the `WEBF_STOP` flag set.
pub fn railway_is_stop_point(web: &WebPathView<'_>, index: u32) -> Result<bool, String> {
    RailwayRuntimeState::is_stop_point(web, index)
}

/// Original `C_railway::IsSemaPoint`, GAME RVA 0x87120 (VA 0x487120;
/// `mafia-re/game/vehicles/C_railway.cpp:1179-1200`): checks whether `index` is
/// a registered semaphore node currently displaying `SEMAPHORE_RED` along the
/// dominant horizontal travel axis.
pub fn railway_is_sema_point(
    runtime: &mut RailwayRuntimeState,
    web: &WebPathView<'_>,
    globals: &RailwayGlobalState,
    index: u32,
    frame_dir: RailVec3,
    semaphore_phase_x: usize,
    semaphore_phase_z: usize,
) -> Result<bool, String> {
    runtime.is_sema_point(
        web,
        globals,
        index,
        frame_dir,
        semaphore_phase_x,
        semaphore_phase_z,
    )
}

/// Original `C_railway::MustStop`, GAME RVA 0x87510 (VA 0x487510;
/// `mafia-re/game/vehicles/C_railway.cpp:1208-1241`): computes the path
/// distance to the next stop or red semaphore ahead, or `-1.0` if none. Sets
/// `*flags` to `WEBF_STOP` for a stop at `back_nodes[0]`, `WEBF_SEMAPHORE` for
/// a red semaphore at `back_nodes[0]`, and `0` for a stop further along
/// `forward_nodes` (preserving the exact PC flag store).
#[allow(clippy::too_many_arguments)]
pub fn railway_must_stop(
    runtime: &mut RailwayRuntimeState,
    web: &WebPathView<'_>,
    globals: &RailwayGlobalState,
    frame_dir: RailVec3,
    semaphore_phase_x: usize,
    semaphore_phase_z: usize,
    flags: &mut u32,
) -> Result<f32, String> {
    *flags = 0;
    if runtime.back_nodes.is_empty() {
        return Ok(-1.0_f32);
    }
    let head = runtime.back_nodes[0];
    let head_pos = web
        .node(head as usize)
        .ok_or_else(|| format!("MustStop: web node {head} not live"))?
        .pos();
    let mut dist = vector_length(vec3_sub(runtime.front_pos, head_pos));
    let mut prev = head_pos;
    if railway_is_stop_point(web, head)? {
        *flags = u32::from(WEBF_STOP);
        return Ok(dist);
    }
    if railway_is_sema_point(
        runtime,
        web,
        globals,
        head,
        frame_dir,
        semaphore_phase_x,
        semaphore_phase_z,
    )? {
        *flags = u32::from(WEBF_SEMAPHORE);
        return Ok(dist);
    }
    for &fwd_idx in &runtime.forward_nodes {
        let cur = web
            .node(fwd_idx as usize)
            .ok_or_else(|| format!("MustStop: web node {fwd_idx} not live"))?
            .pos();
        dist += vector_length(vec3_sub(prev, cur));
        if railway_is_stop_point(web, fwd_idx)? {
            return Ok(dist);
        }
        prev = cur;
    }
    Ok(-1.0_f32)
}

/// Original `C_railway::FindBackPos`, GAME RVA 0x877a0 (VA 0x4877a0;
/// `mafia-re/game/vehicles/C_railway.cpp:1249-1289`): locates the point `dist`
/// behind `pos` along `back_nodes` starting from `*index`, advancing `*index`
/// when crossing onto a later segment.
pub fn railway_find_back_pos(
    runtime: &RailwayRuntimeState,
    web: &WebPathView<'_>,
    pos: RailVec3,
    dist: f32,
    index: &mut i32,
) -> Result<RailVec3, String> {
    runtime.find_back_pos(web, pos, dist, index)
}

/// Original `C_railway::SpringProcess`, GAME RVA 0x87d30 (VA 0x487d30;
/// `mafia-re/game/vehicles/C_railway.cpp:1294-1315`): advances the wagon's
/// oscillation angle and sways `front`/`back` along the frame's local X axis,
/// writing midpoint into `out` and normalized direction into `dir`. Guards
/// against out-of-range wagon index, zero/non-finite `max_speed`, and near-zero
/// `drive_speed`.
#[allow(clippy::too_many_arguments)]
pub fn railway_spring_process(
    runtime: &mut RailwayRuntimeState,
    time: u32,
    index: usize,
    frame_world_matrix: &SMatrix,
    out: &mut RailVec3,
    dir: &mut RailVec3,
    front: RailVec3,
    back: RailVec3,
) {
    if index >= runtime.wagon_angles.len() {
        return;
    }
    if !runtime.drive_speed.is_finite()
        || runtime.drive_speed < RAILWAY_MRG_ZERO
        || !runtime.max_speed.is_finite()
        || runtime.max_speed.abs() <= RAILWAY_MRG_ZERO
    {
        return;
    }
    let k = runtime.drive_speed / runtime.max_speed;
    if !k.is_finite() || (12.0_f32 * k).abs() <= 1.0e-12_f32 {
        return;
    }
    runtime.spring_process(time, index, frame_world_matrix, out, dir, front, back);
}

fn safe_curve_t(reach: f32, rem: f32) -> f32 {
    let covered = reach - rem;
    if reach.is_finite() && covered.is_finite() && reach > RAILWAY_MRG_ZERO && covered > 0.0_f32 {
        1.0_f32 / (reach / covered)
    } else {
        0.0_f32
    }
}

/// Original `C_railway::FillCurve`, GAME RVA 0x8dfd0 (VA 0x48dfd0;
/// `mafia-re/game/vehicles/C_railway.cpp:2764-2811`): populates `curve` with
/// time-parameterized spheres covering the path stretch `drive_speed * 6 + 0.2`
/// meters ahead of `front_pos + dir * 0.2`.
pub fn railway_fill_curve(
    runtime: &mut RailwayRuntimeState,
    web: &WebPathView<'_>,
    curve: &mut Vec<RailCurveSphere>,
) -> Result<(), String> {
    curve.clear();
    if runtime.back_nodes.is_empty() {
        return Ok(());
    }
    let speed = if runtime.drive_speed.is_finite() && runtime.drive_speed > 0.0_f32 {
        runtime.drive_speed
    } else {
        0.0_f32
    };
    let reach = speed * 6.0_f32 + 0.2_f32;
    let head = runtime.back_nodes[0];
    runtime.create_forward_vector(web, head, reach)?;

    let mut pt = RailCurveSphere {
        pos: vec3_add(vec3_scale(runtime.dir, 0.2_f32), runtime.front_pos),
        t: 0.0_f32,
    };
    curve.push(pt);

    let mut rem = reach;
    let mut cur = web
        .node(head as usize)
        .ok_or_else(|| format!("FillCurve: web node {head} not live"))?
        .pos();
    let mut len = vector_length(vec3_sub(cur, pt.pos));
    if len > rem {
        let d = vec3_scale(
            vec3_normalize(vec3_sub(cur, pt.pos)),
            (rem + 0.01_f32).abs(),
        );
        pt.pos = vec3_add(pt.pos, d);
        pt.t = 1.0_f32;
        curve.push(pt);
        return Ok(());
    }

    rem -= len;
    pt.pos = cur;
    pt.t = safe_curve_t(reach, rem);
    curve.push(pt);

    if runtime.forward_nodes.is_empty() {
        return Ok(());
    }

    let mut i = 0usize;
    cur = web
        .node(runtime.forward_nodes[i] as usize)
        .ok_or_else(|| format!("FillCurve: web node {} not live", runtime.forward_nodes[i]))?
        .pos();
    len = vector_length(vec3_sub(cur, pt.pos));
    while len < rem && i + 1 < runtime.forward_nodes.len() {
        rem -= len;
        pt.pos = cur;
        pt.t = safe_curve_t(reach, rem);
        curve.push(pt);
        i += 1;
        cur = web
            .node(runtime.forward_nodes[i] as usize)
            .ok_or_else(|| format!("FillCurve: web node {} not live", runtime.forward_nodes[i]))?
            .pos();
        len = vector_length(vec3_sub(cur, pt.pos));
    }

    let d = vec3_scale(
        vec3_normalize(vec3_sub(cur, pt.pos)),
        (rem + 0.01_f32).abs(),
    );
    pt.pos = vec3_add(pt.pos, d);
    pt.t = 1.0_f32;
    curve.push(pt);
    Ok(())
}

/// Exact `g_collision::TestSphereSphere` (`mafia-re/game/collision/g_colls.h:328-351`).
fn test_sphere_sphere(
    p0: RailVec3,
    d0: RailVec3,
    r0: f32,
    p1: RailVec3,
    d1: RailVec3,
    r1: f32,
) -> f32 {
    let dp = vec3_sub(p1, p0);
    let dv = vec3_sub(d1, d0);
    let r = r0 + r1;
    let dp_sq = vec3_dot(dp, dp);
    if dp_sq <= r * r {
        return 0.0_f32;
    }
    let a = vec3_dot(dv, dv);
    if !a.is_finite() || a <= 0.0_f32 {
        return -1.0_f32;
    }
    let b = 2.0_f32 * vec3_dot(dv, dp);
    let c = dp_sq - r * r;
    let disc = b * b - 4.0_f32 * a * c;
    if !disc.is_finite() || disc < 0.0_f32 {
        return disc;
    }
    let s = disc.sqrt();
    let inv = 1.0_f32 / (2.0_f32 * a);
    let t1 = (-b + s) * inv;
    let t2 = (-b - s) * inv;
    if t1 < t2 {
        t1
    } else {
        t2
    }
}

/// Exact `TestMovingCurve` (`C_railway.cpp:2815-2837`) & `TestSphereCurve` (`0x497710`).
fn test_sphere_against_curve(
    pos: RailVec3,
    vel: RailVec3,
    radius: f32,
    curve: &[RailCurveSphere],
    curve_radius: f32,
    empty_sentinel: f32,
) -> f32 {
    if curve.len() < 2 {
        return empty_sentinel;
    }
    let mut best = 1000.0_f32;
    for pair in curve.windows(2) {
        let a = pair[0];
        let a1 = pair[1];
        let dt = a1.t - a.t;
        let t_seg = test_sphere_sphere(
            vec3_add(pos, vec3_scale(vel, a.t)),
            vec3_scale(vel, dt),
            radius,
            a.pos,
            vec3_sub(a1.pos, a.pos),
            curve_radius,
        );
        let t = t_seg * dt + a.t;
        if t.is_finite() && t >= 0.0_f32 {
            if t < best {
                best = t;
            } else {
                break;
            }
        }
    }
    best
}

/// Original `C_railway::PreduceMovement`, GAME RVA 0x8e780 (VA 0x48e780;
/// `mafia-re/game/vehicles/C_railway.cpp:2846-2958`): tests active cars,
/// traffic cars, pedestrians, and inactive cars against the railway's
/// look-ahead sphere curve. Returns `true` (and zeroes `state_time` on curve
/// hit, or clears `collided` on prior collision) when the vehicle must brake;
/// always `false` for `metro`.
pub fn railway_preduce_movement(
    runtime: &mut RailwayRuntimeState,
    web: &WebPathView<'_>,
    obstacles: &RailwayObstacles<'_>,
) -> Result<bool, String> {
    if runtime.metro {
        return Ok(false);
    }
    if runtime.collided {
        runtime.collided = false;
        return Ok(true);
    }
    let mut reach = runtime.brake_dist + 4.3_f32;
    if !reach.is_finite() || reach < 4.0_f32 {
        reach = 4.0_f32;
    }
    let mut curve = Vec::new();
    railway_fill_curve(runtime, web, &mut curve)?;

    let margin = runtime.drive_speed * 6.0_f32 + 0.2_f32;
    let probe_origin = vec3_add(vec3_scale(runtime.dir, 0.2_f32), runtime.front_pos);
    let mut best = f32::MAX;

    // 1. Active cars (standing cars override car_pos with car.pos).
    for car in obstacles.active_cars.iter().rev() {
        if car.actor_type != RAILWAY_ACTOR_CAR {
            continue;
        }
        let vel_len = vector_length(car.velocity);
        let (car_dir, vel6, radius) = if vel_len < 0.1_f32 {
            (car.dir, vec3_scale(car.dir, 0.1_f32), 1.0_f32)
        } else {
            (car.velocity, vec3_scale(car.velocity, 6.0_f32), 0.9_f32)
        };
        let mut car_pos = if vec3_dot(car_dir, runtime.dir) < 0.0_f32 {
            car.ai_pos_front
        } else {
            car.ai_pos_back
        };
        if vel_len < 0.1_f32 {
            car_pos = car.pos;
        }
        let car_reach = car.speed * 6.0_f32 + 0.1_f32;
        let dist = vector_length(vec3_sub(probe_origin, car_pos));
        if (dist < car_reach + margin || dist < 4.0_f32) && dist < reach {
            let meet = test_sphere_against_curve(car_pos, vel6, radius, &curve, 1.0_f32, f32::MAX);
            if meet != f32::MAX && (0.0_f32..1.0_f32).contains(&meet) && meet < best {
                best = meet;
            }
        }
    }

    // 2. Traffic cars (standing cars keep GetAIPos rather than car.pos).
    for car in obstacles.traffic_cars.iter().rev() {
        let vel_len = vector_length(car.velocity);
        let (car_dir, vel6, radius) = if vel_len < 0.1_f32 {
            (car.dir, vec3_scale(car.dir, 0.1_f32), 1.0_f32)
        } else {
            (car.velocity, vec3_scale(car.velocity, 6.0_f32), 0.9_f32)
        };
        let car_pos = if vec3_dot(car_dir, runtime.dir) < 0.0_f32 {
            car.ai_pos_front
        } else {
            car.ai_pos_back
        };
        let car_reach = car.speed * 6.0_f32 + 0.1_f32;
        let dist = vector_length(vec3_sub(probe_origin, car_pos));
        if (dist < car_reach + margin || dist < 4.0_f32) && dist < reach {
            let meet = test_sphere_against_curve(car_pos, vel6, radius, &curve, 1.0_f32, f32::MAX);
            if meet != f32::MAX && (0.0_f32..1.0_f32).contains(&meet) && meet < best {
                best = meet;
            }
        }
    }

    // 3. Pedestrian traffic elements (trf_elem_array).
    for ped in obstacles.pedestrians.iter().rev() {
        let dist = vector_length(vec3_sub(probe_origin, ped.pos));
        if (dist < margin + 1.0_f32 || dist < 4.0_f32) && dist < reach {
            let meet =
                test_sphere_against_curve(ped.pos, ped.dir, 0.4_f32, &curve, 1.0_f32, f32::MAX);
            if meet != f32::MAX && (0.0_f32..1.0_f32).contains(&meet) && meet < best {
                best = meet;
            }
        }
    }

    // 4. Inactive cars (TestSphereCurve with radius 1.5).
    for car in obstacles.inactive_cars.iter().rev() {
        if car.actor_type != RAILWAY_ACTOR_CAR {
            continue;
        }
        let car_pos = car.pos;
        let car_reach = car.speed * 6.0_f32 + 0.1_f32;
        let dist = vector_length(vec3_sub(probe_origin, car_pos));
        if (dist < car_reach + margin || dist < 4.0_f32) && dist < reach {
            let meet = test_sphere_against_curve(
                car_pos,
                vec3_scale(car.dir, 0.1_f32),
                1.5_f32,
                &curve,
                1.0_f32,
                1000.0_f32,
            );
            if meet != f32::MAX && (0.0_f32..1.0_f32).contains(&meet) && meet < best {
                best = meet;
            }
        }
    }

    if best != f32::MAX {
        runtime.state_time = 0;
        return Ok(true);
    }
    Ok(false)
}

/// Original `C_railway::Collide`, GAME RVA 0x90140 (VA 0x490140;
/// `mafia-re/game/vehicles/C_railway.cpp:3046-3141`): updates the main frame to
/// `runtime.pos`/`dir`, sweeps a 1.5 m sphere from `front_pos + (0, 0.7, 0)`
/// along `move = pos - old_pos`, and dispatches impulse/collision callbacks for
/// cars, dynamic objects, humans/player/entities, and `ACTOR_DON_OCAS`.
pub fn railway_collide<B: RailwayCollideBackend>(
    runtime: &mut RailwayRuntimeState,
    main_frame: FrameKey,
    backend: &mut B,
) -> Result<bool, B::Error> {
    let old_pos = backend.get_frame_pos(main_frame)?;
    backend.set_frame_transform_and_update(main_frame, runtime.pos, runtime.dir)?;
    let move_vec = vec3_sub(runtime.pos, old_pos);
    let len = vector_length(move_vec);
    if !len.is_finite() || len <= 0.0001_f32 {
        return Ok(false);
    }
    let ndir = [move_vec[0] / len, move_vec[1] / len, move_vec[2] / len];
    let from = [
        runtime.front_pos[0],
        runtime.front_pos[1] + 0.7_f32,
        runtime.front_pos[2],
    ];
    let exclude = runtime.colls.first().map(|c| c.key());
    let Some(hit) = backend.test_sphere_b(
        exclude,
        from,
        move_vec,
        1.5_f32,
        DYNCOLLF_UPPER,
        RAILWAY_COLF_ALL,
    )?
    else {
        return Ok(false);
    };

    let hitpos = vec3_add(hit.hitpos, vec3_scale(hit.normal, -1.5_f32));
    if (hit.flags & RAILWAY_COLLHF_DYNAMIC) == 0 {
        return Ok(false);
    }

    match hit.owner_type {
        RAILWAY_ACTOR_CAR => {
            let normal = vec3_normalize([hit.normal[0], 0.0_f32, hit.normal[2]]);
            runtime.move_velocity = vec3_scale(ndir, runtime.drive_speed);
            backend.car_do_collision_static(hit.owner, hitpos, normal, runtime.move_velocity)?;
            runtime.collided = true;
        }
        RAILWAY_ACTOR_DYN_OBJECT => {
            let normal = vec3_normalize([hit.normal[0], 0.0_f32, hit.normal[2]]);
            let dv = backend.dyn_object_get_rvel_mass(hit.owner, hitpos)?;
            runtime.move_velocity = vec3_scale(ndir, runtime.drive_speed);
            let r = vec3_sub(hitpos, runtime.pos);
            let rel = vec3_dot(vec3_sub(runtime.move_velocity, dv.vel), normal);
            let c = vec3_scale(vec3_cross(r, normal), runtime.inv_inertia);
            let a = vec3_cross(c, r);
            let t = vec3_cross(dv.r_rel, normal);
            let u = vec3_add(
                vec3_cross(vec3_rotate_by_matrix(t, &dv.inv_inertia_matrix), dv.r_rel),
                a,
            );
            let inv_m = if runtime.vehicle_mass.is_finite()
                && runtime.vehicle_mass.abs() > RAILWAY_MRG_ZERO
            {
                1.0_f32 / runtime.vehicle_mass
            } else {
                0.0_f32
            };
            let inv_obj_m = if dv.mass.is_finite() && dv.mass.abs() > RAILWAY_MRG_ZERO {
                1.0_f32 / dv.mass
            } else {
                0.0_f32
            };
            let mut den = vec3_dot(u, normal) + inv_obj_m + inv_m;
            if !den.is_finite() || den.abs() < 1.0e-5_f32 {
                den = 1.0e-5_f32;
            }
            let j = rel / den;
            let v = vec3_scale(normal, j);
            let y = vec3_scale(v, inv_m * dv.mass);
            let impulse = vec3_add(v, y);
            backend.actor_collision(
                hit.owner,
                hitpos,
                impulse,
                normal,
                runtime.vehicle_mass,
                None,
            )?;
        }
        RAILWAY_ACTOR_PLAYER | RAILWAY_ACTOR_HUMAN | RAILWAY_ACTOR_ENTITY => {
            runtime.move_velocity = vec3_scale(ndir, runtime.drive_speed);
            let k = 23.199999_f32;
            let v = [
                runtime.move_velocity[0] * k,
                0.0_f32,
                runtime.move_velocity[2] * k,
            ];
            backend.actor_collision(hit.owner, hitpos, v, hit.normal, 1.0_f32, None)?;
            runtime.collided = true;
        }
        RAILWAY_ACTOR_DON_OCAS => {
            runtime.move_velocity = vec3_scale(ndir, runtime.drive_speed);
            let k = 23.199999_f32;
            let v = [
                runtime.move_velocity[0] * k,
                0.0_f32,
                runtime.move_velocity[2] * k,
            ];
            backend.actor_collision(hit.owner, hitpos, v, hit.normal, 1.0_f32, hit.frame)?;
            runtime.collided = true;
        }
        _ => {}
    }
    Ok(true)
}

fn finalize_safe_speed(acc: f32, max_speed: f32, metro: bool) -> f32 {
    if !acc.is_finite() {
        return 5.0_f32;
    }
    let s = if f64::from(acc) > 0.9865_f64 {
        max_speed
    } else {
        acc * if metro { 15.0_f32 } else { 10.0_f32 }
    };
    if !s.is_finite() || s < 5.0_f32 {
        5.0_f32
    } else {
        s
    }
}

/// Original `C_railway::GetSafeSpeed`, GAME RVA 0x914c0 (VA 0x4914c0;
/// `mafia-re/game/vehicles/C_railway.cpp:3335-3419`): evaluates the turn
/// cosines along the path stretch `brake_dist + 4.0` meters ahead, updates
/// `cos_turn` on multi-segment stretches, and returns the clamped target speed
/// (`>= 5.0`, or `max_speed` when `acc > 0.9865`).
pub fn railway_get_safe_speed(
    runtime: &RailwayRuntimeState,
    web: &WebPathView<'_>,
    cos_turn: &mut f32,
) -> Result<f32, String> {
    if runtime.back_nodes.is_empty() {
        return Ok(runtime.max_speed);
    }
    let head = runtime.back_nodes[0];
    let head_pos = web
        .node(head as usize)
        .ok_or_else(|| format!("GetSafeSpeed: web node {head} not live"))?
        .pos();
    let limit = runtime.brake_dist + 4.0_f32;
    let mut pos = runtime.front_pos;
    let mut p = head_pos;
    let mut d = vec3_sub(p, pos);
    let mut dist = vector_length(d);
    let mut len = dist;
    let mut n = 0usize;
    while dist < limit && n < runtime.forward_nodes.len() {
        pos = p;
        let idx = runtime.forward_nodes[n] as usize;
        n += 1;
        p = web
            .node(idx)
            .ok_or_else(|| format!("GetSafeSpeed: web node {idx} not live"))?
            .pos();
        p[1] += 0.5_f32;
        d = vec3_sub(p, pos);
        len = vector_length(d);
        dist += len;
    }

    let extra = if len.is_finite() && len > RAILWAY_MRG_ZERO {
        vec3_scale(d, (limit - dist + len) / len)
    } else {
        [0.0_f32; 3]
    };

    match n {
        0 => Ok(runtime.max_speed),
        1 => {
            let a = vec3_normalize(vec3_sub(head_pos, runtime.front_pos));
            let b = vec3_normalize(extra);
            let acc = vec3_dot(a, b);
            Ok(finalize_safe_speed(acc, runtime.max_speed, runtime.metro))
        }
        2 => {
            let fwd0 = web
                .node(runtime.forward_nodes[0] as usize)
                .ok_or_else(|| "GetSafeSpeed: forward_nodes[0] not live".to_string())?
                .pos();
            let a = vec3_normalize(vec3_sub(head_pos, runtime.front_pos));
            let b = vec3_normalize(vec3_sub(fwd0, head_pos));
            let f = vec3_dot(a, b);
            let a2 = vec3_normalize(extra);
            *cos_turn = vec3_dot(a2, b);
            let acc = *cos_turn * f;
            Ok(finalize_safe_speed(acc, runtime.max_speed, runtime.metro))
        }
        _ => {
            let fwd0 = web
                .node(runtime.forward_nodes[0] as usize)
                .ok_or_else(|| "GetSafeSpeed: forward_nodes[0] not live".to_string())?
                .pos();
            let fwd1 = web
                .node(runtime.forward_nodes[1] as usize)
                .ok_or_else(|| "GetSafeSpeed: forward_nodes[1] not live".to_string())?
                .pos();
            let a = vec3_normalize(vec3_sub(head_pos, runtime.front_pos));
            let b = vec3_normalize(vec3_sub(fwd0, head_pos));
            let f = vec3_dot(a, b);
            let a2 = vec3_normalize(vec3_sub(fwd1, fwd0));
            *cos_turn = vec3_dot(a2, b);
            let mut acc = *cos_turn * f;
            for i in 0..n.saturating_sub(2) {
                let Some(&idx2) = runtime.forward_nodes.get(i + 2) else {
                    break;
                };
                let p0 = web
                    .node(runtime.forward_nodes[i] as usize)
                    .ok_or_else(|| "GetSafeSpeed: forward_nodes[i] not live".to_string())?
                    .pos();
                let p1 = web
                    .node(runtime.forward_nodes[i + 1] as usize)
                    .ok_or_else(|| "GetSafeSpeed: forward_nodes[i+1] not live".to_string())?
                    .pos();
                let p2 = web
                    .node(idx2 as usize)
                    .ok_or_else(|| "GetSafeSpeed: forward_nodes[i+2] not live".to_string())?
                    .pos();
                let va = vec3_normalize(vec3_sub(p1, p0));
                let vb = vec3_normalize(vec3_sub(p2, p1));
                *cos_turn = vec3_dot(va, vb);
                acc *= *cos_turn;
            }
            Ok(finalize_safe_speed(acc, runtime.max_speed, runtime.metro))
        }
    }
}

/// Original `C_railway::AddPerson`, GAME RVA 0x928e0 (VA 0x4928e0;
/// `mafia-re/game/vehicles/C_railway.cpp:3423-3465`): attaches a pedestrian
/// model to the requested wagon (or nearest wagon when out of range) if that
/// wagon has a free seat, creating its lower box collision and upper sphere
/// boarding collision and hiding `"targetE"` / `"targetN"`.
#[allow(clippy::too_many_arguments)]
pub fn railway_add_person<B: RailwayAddPersonBackend>(
    runtime: &mut RailwayRuntimeState,
    actor: ActorReferenceId,
    model: Option<FrameKey>,
    wagon: i32,
    entry: i32,
    collision: &mut GameCollision,
    backend: &mut B,
) -> Result<bool, String>
where
    B::Error: std::fmt::Debug,
{
    let Some(model_frame) = model else {
        return Ok(false);
    };
    let pos = backend
        .get_frame_pos(model_frame)
        .map_err(|e| format!("AddPerson get_frame_pos: {e:?}"))?;
    let mut wagon_num = railway_get_nearest_vagon(runtime, pos) as i32;
    if wagon >= 0 && wagon <= runtime.num_wagons {
        wagon_num = wagon;
    }
    if runtime.seats.num_free_seats(wagon_num) == 0 {
        return Ok(false);
    }
    if runtime.persons.len() >= MAX_RAILWAY_PERSONS {
        return Ok(false);
    }
    runtime
        .persons
        .try_reserve(1)
        .map_err(|e| format!("AddPerson persons reserve: {e}"))?;
    runtime
        .person_colls
        .try_reserve(1)
        .map_err(|e| format!("AddPerson person_colls reserve: {e}"))?;

    let mut rh = RailHuman::new();
    rh.state = game_init::RH_CHOOSE_ENTRY;
    rh.frame_model = Some(model_frame);
    rh.should_keep_sitting = (backend.rnd(2) as i32).wrapping_add(2);
    rh.wagon_index = wagon_num as u32;
    rh.animation_number = -1;
    if wagon == wagon_num && entry >= 0 && (entry as usize) < runtime.entries.entries.len() {
        rh.animation_number = entry;
    }
    rh.new_animation_number = game_init::RANIM_BREATH;
    rh.anim_container = Some(
        backend
            .init_anim_machine(model_frame)
            .map_err(|e| format!("AddPerson init_anim_machine: {e:?}"))?,
    );
    rh.anim_running = false;

    let bvol = backend
        .get_hr_bound_volume(model_frame)
        .map_err(|e| format!("AddPerson get_hr_bound_volume: {e:?}"))?;
    let mat = backend
        .get_world_matrix(model_frame)
        .map_err(|e| format!("AddPerson get_world_matrix: {e:?}"))?;
    let inv_mat = mat
        .inverse()
        .map(|(inv, _)| inv)
        .unwrap_or_else(|_| SMatrix::identity());
    let frame_ref = backend.frame_reference(model_frame);
    let world_sphere_pos = mat.transform_point(bvol.center);

    let slot_base = 2000u32.saturating_add((runtime.persons.len() as u32).saturating_mul(2));
    let mut lower_coll = DynamicCollisionObject::zeroed(DynamicCollisionKey::Actor {
        actor,
        slot: slot_base,
    });
    lower_coll.kind = DYNCOLL_OBB;
    lower_coll.frame = Some(frame_ref);
    lower_coll.owner = Some(actor);
    lower_coll.bbox = bvol.bbox;
    lower_coll.sphere_pos = world_sphere_pos;
    lower_coll.sphere_radius = bvol.radius;
    lower_coll.flags = DYNCOLLF_LOWER;
    collision
        .dyn_insert(&mut lower_coll)
        .map_err(|e| format!("AddPerson CreateColl DynInsert: {e:?}"))?;
    rh.inverse_global_matrix = inv_mat;
    rh.collision_data = Some(lower_coll);

    backend
        .hide_target_frames(model_frame)
        .map_err(|e| format!("AddPerson hide_target_frames: {e:?}"))?;

    runtime.persons.push(rh);

    let mut sphere_coll = DynamicCollisionObject::zeroed(DynamicCollisionKey::Actor {
        actor,
        slot: slot_base.saturating_add(1),
    });
    sphere_coll.kind = DYNCOLL_SPHERE;
    sphere_coll.frame = Some(frame_ref);
    sphere_coll.owner = Some(actor);
    sphere_coll.sphere_pos = world_sphere_pos;
    sphere_coll.sphere_radius = bvol.radius;
    sphere_coll.flags = DYNCOLLF_RAIL | DYNCOLLF_UPPER;
    collision
        .dyn_insert(&mut sphere_coll)
        .map_err(|e| format!("AddPerson person_colls DynInsert: {e:?}"))?;
    runtime.person_colls.push(sphere_coll);
    Ok(true)
}

/// Original `C_railway::RemovePerson`, GAME RVA 0x92cc0 (VA 0x492cc0;
/// `mafia-re/game/vehicles/C_railway.cpp:3469-3482`): removes the matching
/// passenger from `persons`, tears down its animation container and dynamic
/// collision (`S_rail_human::Done`), and hands its model frame back via
/// `on_free_person(frame, !metro)`.
pub fn railway_remove_person<F, E>(
    runtime: &mut RailwayRuntimeState,
    person_frame: FrameKey,
    collision: &mut GameCollision,
    mut on_free_person: F,
) -> Result<bool, String>
where
    F: FnMut(FrameKey, bool) -> Result<(), E>,
    E: std::fmt::Debug,
{
    let is_tram = !runtime.metro;
    let mut removed = false;
    let mut i = 0usize;
    while i < runtime.persons.len() {
        if runtime.persons[i].frame_model == Some(person_frame) {
            let mut person = runtime.persons.remove(i);
            person
                .done(collision)
                .map_err(|e| format!("RemovePerson Done: {e:?}"))?;
            on_free_person(person_frame, is_tram)
                .map_err(|e| format!("RemovePerson AddFreePerson: {e:?}"))?;
            removed = true;
        } else {
            i += 1;
        }
    }
    Ok(removed)
}

/// Original `C_railway::DestroyEntries`, GAME RVA 0x94d50 (VA 0x494d50;
/// `mafia-re/game/vehicles/C_railway.cpp:3943-3949`): frees generated
/// `inner_entries` and `outer_entries` using-object arrays.
pub fn railway_destroy_entries(runtime: &mut RailwayRuntimeState) {
    runtime.destroy_entries();
}

/// Original `C_railway::GenEntries`, GAME RVA 0x94d80 (VA 0x494d80;
/// `mafia-re/game/vehicles/C_railway.cpp:3954-4012`): generates outer boarding
/// and inner exit using-object records for the main vehicle and all wagons,
/// enforcing [`MAX_RAILWAY_ENTRIES`] to prevent OOM on corrupted wagon counts.
pub fn railway_gen_entries(
    runtime: &mut RailwayRuntimeState,
    actor: ActorReferenceId,
    main_frame: FrameReferenceId,
    wagon_frame_refs: &[FrameReferenceId],
) -> Result<usize, &'static str> {
    let num_wagons = runtime.num_wagons.max(0) as usize;
    let cars = num_wagons
        .checked_add(1)
        .ok_or("GenEntries car count overflow")?;
    let total = cars
        .checked_mul(runtime.entries.entries.len())
        .ok_or("GenEntries entry count overflow")?;
    if total > MAX_RAILWAY_ENTRIES {
        return Err("GenEntries exceeds MAX_RAILWAY_ENTRIES");
    }
    runtime.gen_entries(actor, main_frame, wagon_frame_refs);
    Ok(runtime.outer_entries.len())
}

/// Original `C_railway::GetOuterEntry(uint, uint, S_vector*, S_vector*)`,
/// GAME RVA 0x95780 (VA 0x495780; `mafia-re/game/vehicles/C_railway.cpp:4106-4135`):
/// resolves entry `entry` on `wagon` (`0` for the main vehicle, `1..=num_wagons`
/// for wagons), returning its world position and horizontal normalized inward
/// direction.
pub fn railway_get_outer_entry_by_index(
    runtime: &RailwayRuntimeState,
    wagon: u32,
    entry: u32,
    main_frame_matrix: &SMatrix,
    wagon_frame_matrices: &[SMatrix],
) -> Option<RailwayEntryResult> {
    if runtime.num_wagons < 0
        || wagon > runtime.num_wagons as u32
        || runtime.entries.entries.is_empty()
        || (entry as usize) >= runtime.entries.entries.len()
    {
        return None;
    }
    let matrix = if wagon != 0 {
        wagon_frame_matrices.get((wagon - 1) as usize)?
    } else {
        main_frame_matrix
    };
    let e = runtime.entries.entries[entry as usize];
    let pos = matrix.transform_point(e.outer_pos);
    let mut d = vec3_sub(matrix.transform_point(e.inner_pos), pos);
    d[1] = 0.0_f32;
    let dir = vec3_normalize(d);
    Some(RailwayEntryResult { pos, dir, wagon })
}

/// Original `C_railway::GetOuterEntry(S_vector, S_vector*, S_vector*, uint*)`,
/// GAME RVA 0x95d70 (VA 0x495d70; `mafia-re/game/vehicles/C_railway.cpp:4179-4233`):
/// selects the nearest right-side (`outer_pos.x > 0.0`) outer entry on the
/// nearest wagon to world position `pos`, returning world position, horizontal
/// normalized inward direction, and wagon index.
pub fn railway_get_outer_entry_pos(
    runtime: &RailwayRuntimeState,
    pos: RailVec3,
    main_frame_matrix: &SMatrix,
    wagon_frame_matrices: &[SMatrix],
) -> Option<RailwayEntryResult> {
    let wagon = railway_get_nearest_vagon(runtime, pos);
    if runtime.num_wagons < 0
        || wagon > runtime.num_wagons as u32
        || runtime.entries.entries.is_empty()
    {
        return None;
    }
    let matrix = if wagon != 0 {
        wagon_frame_matrices.get((wagon - 1) as usize)?
    } else {
        main_frame_matrix
    };

    let mut best: Option<usize> = None;
    let mut best_dist = 1000.0_f32;
    let mut out_pos = [0.0_f32; 3];
    for (i, entry) in runtime.entries.entries.iter().enumerate() {
        let p = matrix.transform_point(entry.outer_pos);
        let dist = vec3_square(vec3_sub(p, pos));
        if dist < best_dist && entry.outer_pos[0] > 0.0_f32 {
            best_dist = dist;
            out_pos = p;
            best = Some(i);
        }
    }
    let best_idx = best?;
    let mut d = vec3_sub(
        matrix.transform_point(runtime.entries.entries[best_idx].inner_pos),
        out_pos,
    );
    d[1] = 0.0_f32;
    let dir = vec3_normalize(d);
    Some(RailwayEntryResult {
        pos: out_pos,
        dir,
        wagon,
    })
}

/// Original `C_railway::GetInnerEntry(S_vector, S_vector*, S_vector*, uint*)`,
/// GAME RVA 0x96200 (VA 0x496200; `mafia-re/game/vehicles/C_railway.cpp:4237-4257`):
/// selects the nearest right-side (`inner_pos.x > 0.0`) local inner entry to
/// local position `pos`, returning local position and horizontal normalized
/// outward direction.
pub fn railway_get_inner_entry_pos(
    runtime: &RailwayRuntimeState,
    pos: RailVec3,
) -> Option<RailwayEntryResult> {
    let mut best: Option<usize> = None;
    let mut best_dist = 1000.0_f32;
    let mut out_pos = [0.0_f32; 3];
    for (i, entry) in runtime.entries.entries.iter().enumerate() {
        let dist = vec3_square(vec3_sub(entry.inner_pos, pos));
        if dist < best_dist && entry.inner_pos[0] > 0.0_f32 {
            best_dist = dist;
            out_pos = entry.inner_pos;
            best = Some(i);
        }
    }
    let best_idx = best?;
    let best_entry = runtime.entries.entries[best_idx];
    let mut d = vec3_sub(best_entry.outer_pos, best_entry.inner_pos);
    d[1] = 0.0_f32;
    let dir = vec3_normalize(d);
    Some(RailwayEntryResult {
        pos: out_pos,
        dir,
        wagon: 0,
    })
}

/// Original `C_railway::ExportEntries`, GAME RVA 0x96400 (VA 0x496400;
/// `mafia-re/game/vehicles/C_railway.cpp:4262-4314`): collects world-space
/// right-facing boarding entries (`(inner - outer).x < 0`) across the main car
/// and all wagons for `C_traffic_generator::RailwayInStation`.
pub fn railway_export_entries(
    runtime: &RailwayRuntimeState,
    main_frame_matrix: &SMatrix,
    wagon_frame_matrices: &[SMatrix],
) -> Vec<REntry> {
    let mut out = Vec::new();
    let collect_for_car = |wagon: u32, m: &SMatrix, list: &mut Vec<REntry>| {
        let mut rot = *m;
        rot.elements[12] = 0.0_f32;
        rot.elements[13] = 0.0_f32;
        rot.elements[14] = 0.0_f32;
        for (i, entry) in runtime.entries.entries.iter().enumerate() {
            let pos = m.transform_point(entry.outer_pos);
            let mut dir = vec3_sub(entry.inner_pos, entry.outer_pos);
            dir[1] = 0.0_f32;
            if dir[0] < 0.0_f32 {
                let norm = vec3_normalize(dir);
                let world_dir = vec3_rotate_by_matrix(norm, &rot);
                list.push(REntry {
                    wagon,
                    entry: i as u32,
                    pos,
                    dir: world_dir,
                });
            }
        }
    };

    collect_for_car(0, main_frame_matrix, &mut out);
    let num_wagons = runtime.num_wagons.max(0) as usize;
    for (w, m) in wagon_frame_matrices.iter().take(num_wagons).enumerate() {
        collect_for_car((w + 1) as u32, m, &mut out);
    }
    out
}

/// Original `C_railway::isInStation`, GAME RVA 0x96d90 (VA 0x496d90;
/// `mafia-re/game/vehicles/C_railway.cpp:4520-4525`): returns `true` when
/// `rlw_state` is in `RLW_STOPPED..=RLW_DOORS_OPEN` (states 1..=4).
pub fn railway_is_in_station(runtime: &RailwayRuntimeState) -> bool {
    runtime.rlw_state > game_init::RLW_DRIVE && runtime.rlw_state <= game_init::RLW_DOORS_OPEN
}

/// Original `C_railway::isInStop`, GAME RVA 0x96db0 (VA 0x496db0;
/// `mafia-re/game/vehicles/C_railway.cpp:4529-4547`): returns `true` during
/// station states (`RLW_STOPPED..=RLW_DOORS_OPEN`), or during blocking states
/// (`RLW_OBSTACLE`, `RLW_SIGNAL_SLOW`, `RLW_NO_DRIVER`, `RLW_FOLLOW`) when
/// `!metro && drive_speed == 0.0`.
pub fn railway_is_in_stop(runtime: &RailwayRuntimeState) -> bool {
    match runtime.rlw_state {
        game_init::RLW_OBSTACLE
        | game_init::RLW_SIGNAL_SLOW
        | game_init::RLW_NO_DRIVER
        | game_init::RLW_FOLLOW => !runtime.metro && runtime.drive_speed == 0.0_f32,
        game_init::RLW_STOPPED
        | game_init::RLW_LEAVING
        | game_init::RLW_ENTERING
        | game_init::RLW_DOORS_OPEN => true,
        _ => false,
    }
}

/// Original `C_railway::IsOnSchedule`, GAME RVA 0x979b0 (VA 0x4979b0;
/// `mafia-re/game/vehicles/C_railway.cpp:4705-4724`): returns `true` for `None`
/// or for a stop node not visited in the last 60,000 ms (updating or inserting
/// its timestamp in `globals.shedule_table`), else `false`.
pub fn railway_is_on_schedule(
    globals: &mut RailwayGlobalState,
    node_index: Option<usize>,
    now_ms: u32,
) -> bool {
    let Some(node) = node_index else {
        return true;
    };
    for item in &mut globals.shedule_table {
        if item.node_index == node {
            if now_ms.wrapping_sub(item.time_ms) > 60_000 {
                item.time_ms = now_ms;
                return true;
            }
            return false;
        }
    }
    if globals.shedule_table.len() < MAX_RAILWAY_SCHEDULE_ITEMS {
        globals.shedule_table.push(ScheduleItem {
            node_index: node,
            time_ms: now_ms,
        });
    }
    true
}

/// Original `C_railway::DoPanic`, GAME RVA 0x97c00 (VA 0x497c00;
/// `mafia-re/game/vehicles/C_railway.cpp:4728-4738` + `S_rail_human::DoPanic`
/// `0x484550`): panics every non-driver passenger in `wagon` for a randomized
/// `[0.8, 1.0]` fraction of `time` ms.
pub fn railway_do_panic<B, FU, FI>(
    runtime: &mut RailwayRuntimeState,
    time: u32,
    wagon: u32,
    anim_backend: &mut B,
    mut rnd_unit: FU,
    mut rnd_int: FI,
) -> Result<usize, B::Error>
where
    B: RailHumanAnimBackend,
    FU: FnMut() -> f32,
    FI: FnMut(u32) -> u32,
{
    let mut panicked = 0usize;
    for p in &mut runtime.persons {
        if p.wagon_index != wagon {
            continue;
        }
        let u = rnd_unit();
        let u_clamped = if u.is_finite() {
            u.clamp(0.0_f32, 1.0_f32)
        } else {
            0.0_f32
        };
        let r = u_clamped * 0.2_f32 + 0.8_f32;
        let dur_f64 = (f64::from(r) * f64::from(time)).clamp(0.0_f64, f64::from(u32::MAX));
        let duration = dur_f64 as u32;
        match p.state {
            game_init::RH_FIND_SEAT
            | game_init::RH_TO_SEAT
            | game_init::RH_SIT_DOWN
            | game_init::RH_STAND_UP
            | game_init::RH_TO_EXIT
            | game_init::RH_TURN_TO_EXIT
            | game_init::RH_ALIGHT_ANIM
            | game_init::RH_WALK_OUT
            | game_init::RH_UNLINK => {
                p.old_state = p.state;
                p.state = game_init::RH_PANIC;
                p.new_animation_number = (rnd_int(6) % 6) as i32 + game_init::RANIM_PANIKA_STOJ;
                p.old_animation_number = p.animation_number;
                p.fear.reset(duration);
                p.set_anim(1, anim_backend)?;
                panicked += 1;
            }
            game_init::RH_SITTING => {
                p.state = game_init::RH_SCARED_SITTING;
                p.new_animation_number = (rnd_int(2) % 2) as i32 + game_init::RANIM_SED_PANIKA;
                p.fear.reset(duration);
                p.set_anim(1, anim_backend)?;
                panicked += 1;
            }
            _ => {}
        }
    }
    Ok(panicked)
}

/// Original `C_railway::DoBrousicka`, GAME RVA 0x97cc0 (VA 0x497cc0;
/// `mafia-re/game/vehicles/C_railway.cpp:4752-4775`): plays the wheel-grinding
/// sound (`RAILSND_BROUSICKA`) when the vehicle is within 5 m of `back_nodes[0]`
/// and the rail bend angle lies strictly in `(0.17, PI/2 - 0.17)`.
pub fn railway_do_brousicka<B: RailwayBrousickaBackend>(
    runtime: &RailwayRuntimeState,
    web: &WebPathView<'_>,
    frame_pos: RailVec3,
    backend: &mut B,
) -> Result<bool, String>
where
    B::Error: std::fmt::Debug,
{
    if runtime.back_nodes.len() <= 1 || runtime.forward_nodes.is_empty() {
        return Ok(false);
    }
    let a_pos = web
        .node(runtime.back_nodes[0] as usize)
        .ok_or_else(|| "DoBrousicka: back_nodes[0] not live".to_string())?
        .pos();
    if vec3_square(vec3_sub(frame_pos, a_pos)) >= 25.0_f32 {
        return Ok(false);
    }
    let b_pos = web
        .node(runtime.back_nodes[1] as usize)
        .ok_or_else(|| "DoBrousicka: back_nodes[1] not live".to_string())?
        .pos();
    let f_pos = web
        .node(runtime.forward_nodes[0] as usize)
        .ok_or_else(|| "DoBrousicka: forward_nodes[0] not live".to_string())?
        .pos();
    let v1 = vec3_sub(a_pos, b_pos);
    let v2 = vec3_sub(f_pos, a_pos);
    let angle = vec3_angle_to(v1, v2);
    if angle > 0.17_f32 && angle < (RAILWAY_PI * 0.5_f32 - 0.17_f32) {
        if let Some(sound) = runtime.sounds[game_init::RAILSND_BROUSICKA] {
            backend
                .set_volume(sound, 1.0_f32)
                .map_err(|e| format!("DoBrousicka set_volume: {e:?}"))?;
            let playing = backend
                .is_playing(sound, false)
                .map_err(|e| format!("DoBrousicka is_playing: {e:?}"))?;
            if !playing {
                backend
                    .set_on(sound, true)
                    .map_err(|e| format!("DoBrousicka set_on: {e:?}"))?;
            }
            backend
                .update(sound)
                .map_err(|e| format!("DoBrousicka update: {e:?}"))?;
            return Ok(true);
        }
    }
    Ok(false)
}

fn next_open_web_node(web: &WebPathView<'_>, node_idx: usize) -> Option<usize> {
    let node = web.node(node_idx)?;
    for i in 0..usize::from(node.connection_count()) {
        if let Some(conn) = node.connection(i) {
            if conn.flags() & WEBF_ONEWAY == 0 {
                return Some(usize::from(conn.node_index));
            }
        }
    }
    Some(node_idx)
}

/// Original `C_railway::FindVehicleAhead`, GAME RVA 0x98790 (VA 0x498790;
/// `mafia-re/game/vehicles/C_railway.cpp:4917-4941`): walks open web-path
/// connections forward from `back_nodes[0]` until finding the first node
/// matching another railway's `back_nodes[0]`, or stores `Some(self_actor)`
/// when none is ahead.
pub fn railway_find_vehicle_ahead(
    runtime: &mut RailwayRuntimeState,
    self_actor: ActorReferenceId,
    web: &WebPathView<'_>,
    rlws: &[(ActorReferenceId, Option<u32>)],
) -> Option<ActorReferenceId> {
    if let Some(&head) = runtime.back_nodes.first() {
        let start = head as usize;
        if let Some(mut node) = next_open_web_node(web, start) {
            let mut steps = 0usize;
            'walk: while node != start && steps < MAX_RAILWAY_AHEAD_STEPS {
                steps += 1;
                for &(other_actor, other_head) in rlws {
                    if other_head == Some(node as u32) {
                        runtime.ahead = Some(other_actor);
                        break 'walk;
                    }
                }
                let Some(next) = next_open_web_node(web, node) else {
                    break;
                };
                if next == node {
                    break;
                }
                node = next;
            }
        }
    }
    if runtime.ahead.is_none() {
        runtime.ahead = Some(self_actor);
    }
    runtime.ahead
}

/// Original `C_railway::StopBehindVehicleAhead`, GAME RVA 0x98910 (VA 0x498910;
/// `mafia-re/game/vehicles/C_railway.cpp:4945-4958`): transitions to
/// `RLW_FOLLOW` (saving `rlw_state` into `saved_rlw_state`) when `ahead` is
/// another railway whose tail wagon (or main car if `num_wagons == 0`) is
/// closer than 40 meters.
pub fn railway_stop_behind_vehicle_ahead(
    runtime: &mut RailwayRuntimeState,
    self_actor: ActorReferenceId,
    self_pos: RailVec3,
    ahead_state: Option<&RailwayRuntimeState>,
) -> bool {
    if runtime.ahead.is_some()
        && runtime.ahead != Some(self_actor)
        && runtime.rlw_state != game_init::RLW_FOLLOW
    {
        if let Some(ahead) = ahead_state {
            let tail_pos = if ahead.num_wagons > 0 {
                ahead
                    .wagon_pos
                    .get((ahead.num_wagons - 1) as usize)
                    .copied()
                    .unwrap_or(ahead.pos)
            } else {
                ahead.pos
            };
            if vec3_square(vec3_sub(self_pos, tail_pos)) < 40.0_f32 * 40.0_f32 {
                runtime.saved_rlw_state = runtime.rlw_state;
                runtime.set_rlw_state(game_init::RLW_FOLLOW, |_| {});
                return true;
            }
        }
    }
    false
}

/// Original `C_railway::WantLeave`, GAME RVA 0x86320 (VA 0x486320;
/// `mafia-re/game/vehicles/C_railway.cpp:950-965`): returns `true` when the
/// vehicle is shown (or about to be shown) and at least one non-dying,
/// non-dead passenger has `should_keep_sitting == 0`.
pub fn railway_want_leave(runtime: &RailwayRuntimeState) -> bool {
    if runtime.visibility != game_init::RAILVIS_SHOWN
        && runtime.visibility != game_init::RAILVIS_TO_SHOW
    {
        return false;
    }
    for p in &runtime.persons {
        if p.state == game_init::RH_DYING
            || p.state == game_init::RH_DEAD
            || p.should_keep_sitting != 0
        {
            continue;
        }
        return true;
    }
    false
}

/// Original `C_railway::WantEnter`, GAME RVA 0x86380 (VA 0x486380;
/// `mafia-re/game/vehicles/C_railway.cpp:969-983`): returns `true` when the
/// vehicle is shown (or about to be shown) and at least one passenger is still
/// in a pre-seat boarding state (`(state as u32) < RH_FIND_SEAT`).
pub fn railway_want_enter(runtime: &RailwayRuntimeState) -> bool {
    if runtime.visibility != game_init::RAILVIS_SHOWN
        && runtime.visibility != game_init::RAILVIS_TO_SHOW
    {
        return false;
    }
    for p in &runtime.persons {
        if (p.state as u32) < (game_init::RH_FIND_SEAT as u32) {
            return true;
        }
    }
    false
}

/// `S_rail_human::RotateTo` (`0x483310`, `C_railway.cpp:282-298`).
fn rail_human_rotate_to<B: RailwayTrafficAiBackend>(
    p: &mut RailHuman,
    target_dir: RailVec3,
    time: u32,
    backend: &mut B,
) -> Result<bool, B::Error> {
    let Some(frm) = p.frame_model else {
        return Ok(false);
    };
    let dir = backend.get_frame_dir(frm)?;
    let angle = angle_to_2d([target_dir[0], target_dir[2]], [dir[0], dir[2]]);
    p.new_animation_number = if angle > 0.0_f32 {
        game_init::RANIM_RIGHT
    } else {
        game_init::RANIM_LEFT
    };
    let step = (if angle > 0.0_f32 { -2.0_f32 } else { 2.0_f32 }) * ((time as f32) * 0.001_f32);
    if step.abs() > angle.abs() {
        p.new_animation_number = game_init::RANIM_BREATH;
        backend.set_frame_dir(frm, target_dir)?;
        return Ok(false);
    }
    let rotated = rotate_dir_y(dir, step);
    backend.set_frame_dir(frm, rotated)?;
    Ok(true)
}

/// `S_rail_human::MoveTo` (`0x483580`, `C_railway.cpp:304-416`).
fn rail_human_move_to<B: RailwayTrafficAiBackend>(
    p: &mut RailHuman,
    pos: RailVec3,
    time: u32,
    backend: &mut B,
) -> Result<bool, B::Error> {
    let Some(frm) = p.frame_model else {
        return Ok(false);
    };
    let cur_pos = backend.get_frame_pos(frm)?;
    let mut move_dir = vec3_sub(pos, cur_pos);
    let dist = vector_length(move_dir);
    if !dist.is_finite() || f64::from(dist) < 0.01_f64 {
        p.new_animation_number = game_init::RANIM_BREATH;
        return Ok(false);
    }
    move_dir = vec3_scale(move_dir, 1.0_f32 / dist);
    let mut dir = backend.get_frame_dir(frm)?;
    let angle = angle_to_2d([move_dir[0], move_dir[2]], [dir[0], dir[2]]);
    let t = (time as f32) * 0.001_f32;
    let two_deg = 2.0_f32 * RAILWAY_PI / 180.0_f32;

    if angle > 0.0_f32 {
        if angle > two_deg {
            p.new_animation_number = game_init::RANIM_RIGHT;
            let step = -2.0_f32 * t;
            if step.abs() > angle.abs() {
                p.new_animation_number = game_init::RANIM_WALK;
                backend.set_frame_dir(frm, move_dir)?;
                return Ok(true);
            }
            let flat = rotate_dir_y(dir, step);
            backend.set_frame_dir(frm, flat)?;
            return Ok(true);
        }
        p.new_animation_number = game_init::RANIM_WALK;
        let step = t * -2.0_f32;
        if step.abs() > angle.abs() {
            dir = move_dir;
            let flat = vec3_normalize([dir[0], 0.0_f32, dir[2]]);
            backend.set_frame_dir(frm, flat)?;
        } else {
            dir = rotate_dir_y(dir, step);
            backend.set_frame_dir(frm, dir)?;
        }
    } else {
        if angle < -two_deg {
            p.new_animation_number = game_init::RANIM_LEFT;
            let step = 2.0_f32 * t;
            if step.abs() > angle.abs() {
                p.new_animation_number = game_init::RANIM_WALK;
                let flat = vec3_normalize([move_dir[0], 0.0_f32, move_dir[2]]);
                backend.set_frame_dir(frm, flat)?;
                return Ok(true);
            }
            let flat = rotate_dir_y(dir, step);
            backend.set_frame_dir(frm, flat)?;
            return Ok(true);
        }
        p.new_animation_number = game_init::RANIM_WALK;
        let step = t * -2.0_f32;
        if step.abs() > angle.abs() {
            dir = move_dir;
            let flat = vec3_normalize([dir[0], 0.0_f32, dir[2]]);
            backend.set_frame_dir(frm, flat)?;
        } else {
            dir = rotate_dir_y(dir, step);
            backend.set_frame_dir(frm, dir)?;
        }
    }

    if t * 1.7_f32 >= dist {
        backend.set_frame_pos(frm, pos)?;
        p.new_animation_number = game_init::RANIM_BREATH;
        return Ok(false);
    }
    let next_pos = vec3_add(vec3_scale(dir, t * 1.7_f32), cur_pos);
    backend.set_frame_pos(frm, next_pos)?;
    p.new_animation_number = game_init::RANIM_WALK;
    Ok(true)
}

/// `S_rail_human::UpdateColl` (`0x484430`, `C_railway.cpp:553-563`).
fn rail_human_update_coll<B: RailwayTrafficAiBackend>(
    p: &mut RailHuman,
    collision: &mut GameCollision,
    backend: &mut B,
) -> Result<(), String>
where
    B::Error: std::fmt::Debug,
{
    let Some(frm) = p.frame_model else {
        return Ok(());
    };
    if let Some(coll) = p.collision_data.as_mut() {
        let bvol = backend
            .get_hr_bound_volume(frm)
            .map_err(|e| format!("UpdateColl get_hr_bound_volume: {e:?}"))?;
        let mat = backend
            .get_frame_world_matrix(frm)
            .map_err(|e| format!("UpdateColl get_frame_world_matrix: {e:?}"))?;
        coll.sphere_pos = mat.transform_point(bvol.center);
        p.inverse_global_matrix = mat
            .inverse()
            .map(|(inv, _)| inv)
            .unwrap_or_else(|_| SMatrix::identity());
        collision
            .dyn_update(coll)
            .map_err(|e| format!("UpdateColl DynUpdate: {e:?}"))?;
    }
    Ok(())
}

/// Original `C_railway::trafficAI`, GAME RVA 0x845f0 (VA 0x4845f0;
/// `mafia-re/game/vehicles/C_railway.cpp:614-925`): advances every passenger
/// (and `driver` when `driver_in_persons` is set) through the full `RH_*`
/// boarding/seating/alighting/dying/panic state machine, updates animation
/// playback (`SetAnim`), and synchronizes dynamic collisions (`UpdateColl`).
#[allow(clippy::too_many_arguments)]
pub fn railway_traffic_ai<B: RailwayTrafficAiBackend>(
    runtime: &mut RailwayRuntimeState,
    globals: &mut RailwayGlobalState,
    time: u32,
    main_frame: Option<FrameKey>,
    main_frame_matrix: &SMatrix,
    wagon_frame_matrices: &[SMatrix],
    collision: &mut GameCollision,
    backend: &mut B,
) -> Result<(), String>
where
    B::Error: std::fmt::Debug,
{
    let mut i = 0usize;
    while i < runtime.persons.len() {
        let mut p = runtime.persons.remove(i);
        let Some(frm) = p.frame_model else {
            runtime.persons.insert(i, p);
            i += 1;
            continue;
        };
        let mut removed = false;
        match p.state {
            game_init::RH_CHOOSE_ENTRY => {
                let world_pos = backend
                    .get_frame_world_pos(frm)
                    .map_err(|e| format!("trafficAI world_pos: {e:?}"))?;
                if p.animation_number != -1 {
                    // Preserve C++ line 625 call order (animation_number, wagon_index) with world_pos fallback.
                    let resolved = railway_get_outer_entry_by_index(
                        runtime,
                        p.animation_number as u32,
                        p.wagon_index,
                        main_frame_matrix,
                        wagon_frame_matrices,
                    )
                    .or_else(|| {
                        railway_get_outer_entry_pos(
                            runtime,
                            world_pos,
                            main_frame_matrix,
                            wagon_frame_matrices,
                        )
                    });
                    if let Some(entry) = resolved {
                        p.target_position = entry.pos;
                        p.look_target = entry.dir;
                        p.wagon_index = entry.wagon;
                    }
                    p.animation_number = -1;
                    p.state = game_init::RH_TO_ENTRY;
                    runtime.lock();
                } else {
                    if let Some(entry) = railway_get_outer_entry_pos(
                        runtime,
                        world_pos,
                        main_frame_matrix,
                        wagon_frame_matrices,
                    ) {
                        p.target_position = entry.pos;
                        p.look_target = entry.dir;
                        p.wagon_index = entry.wagon;
                    }
                    p.state = game_init::RH_TO_ENTRY;
                    runtime.lock();
                }
            }
            game_init::RH_TO_ENTRY => {
                let target = p.target_position;
                let moving = rail_human_move_to(&mut p, target, time, backend)
                    .map_err(|e| format!("trafficAI RH_TO_ENTRY MoveTo: {e:?}"))?;
                if !moving {
                    p.state = game_init::RH_TURN_TO_DOOR;
                }
            }
            game_init::RH_TURN_TO_DOOR => {
                let look = p.look_target;
                let turning = rail_human_rotate_to(&mut p, look, time, backend)
                    .map_err(|e| format!("trafficAI RH_TURN_TO_DOOR RotateTo: {e:?}"))?;
                if !turning {
                    if runtime.metro {
                        p.state = game_init::RH_WALK_IN;
                        p.new_animation_number = game_init::RANIM_WALK;
                        let pos = backend
                            .get_frame_pos(frm)
                            .map_err(|e| format!("trafficAI RH_TURN_TO_DOOR pos: {e:?}"))?;
                        let dir = backend
                            .get_frame_dir(frm)
                            .map_err(|e| format!("trafficAI RH_TURN_TO_DOOR dir: {e:?}"))?;
                        p.target_position = vec3_add(pos, dir);
                    } else {
                        p.state = game_init::RH_BOARD_ANIM;
                        p.new_animation_number = game_init::RANIM_SALINA_NASTUP;
                        p.anim_running = true;
                    }
                }
            }
            game_init::RH_BOARD_ANIM => {
                if !p.anim_running {
                    p.state = game_init::RH_LINK;
                }
            }
            game_init::RH_WALK_IN => {
                let target = p.target_position;
                let moving = rail_human_move_to(&mut p, target, time, backend)
                    .map_err(|e| format!("trafficAI RH_WALK_IN MoveTo: {e:?}"))?;
                if !moving {
                    p.state = game_init::RH_LINK;
                }
            }
            game_init::RH_LINK => {
                let wagon_frame = railway_get_vagon(runtime, main_frame, p.wagon_index);
                let wm = if p.wagon_index != 0 {
                    wagon_frame_matrices
                        .get((p.wagon_index - 1) as usize)
                        .copied()
                        .unwrap_or(*main_frame_matrix)
                } else {
                    *main_frame_matrix
                };
                let (m, _) = wm.inverse().unwrap_or((SMatrix::identity(), false));
                let anim_m = m;
                let world_pos = backend
                    .get_frame_world_pos(frm)
                    .map_err(|e| format!("trafficAI RH_LINK world_pos: {e:?}"))?;
                let mut world_dir = backend
                    .get_frame_world_dir(frm)
                    .map_err(|e| format!("trafficAI RH_LINK world_dir: {e:?}"))?;
                world_dir[1] = 0.0_f32;
                world_dir = vec3_normalize(world_dir);
                let local_pos = m.transform_point(world_pos);
                let local_dir = vec3_rotate_by_matrix(world_dir, &m);
                backend
                    .link_frame_to_parent(frm, wagon_frame)
                    .map_err(|e| format!("trafficAI RH_LINK link: {e:?}"))?;
                backend
                    .set_frame_pos(frm, local_pos)
                    .map_err(|e| format!("trafficAI RH_LINK set_pos: {e:?}"))?;
                backend
                    .set_frame_dir(frm, local_dir)
                    .map_err(|e| format!("trafficAI RH_LINK set_dir: {e:?}"))?;
                backend
                    .update_frame(frm)
                    .map_err(|e| format!("trafficAI RH_LINK update: {e:?}"))?;
                if let Some(machine) = p.anim_container.as_mut() {
                    backend
                        .recompile_anim_matrix(machine, &anim_m)
                        .map_err(|e| format!("trafficAI RH_LINK recompile: {e:?}"))?;
                }
                p.new_animation_number = game_init::RANIM_WALK;
                p.state = game_init::RH_FIND_SEAT;

                let cur_pos = backend
                    .get_frame_pos(frm)
                    .map_err(|e| format!("trafficAI RH_LINK cur_pos: {e:?}"))?;
                let from = vec3_add(cur_pos, [0.0_f32, 0.3_f32, 0.0_f32]);
                let down = [0.0_f32, -0.6_f32, 0.0_f32];
                let hit = backend
                    .test_line_in_vehicle(p.wagon_index as usize, from, down, DYNCOLLF_UPPER)
                    .map_err(|e| format!("trafficAI RH_LINK test_line: {e:?}"))?;
                let hit_y = if let Some(h) = hit {
                    backend
                        .set_frame_pos(frm, h)
                        .map_err(|e| format!("trafficAI RH_LINK set_hit_pos: {e:?}"))?;
                    h[1]
                } else {
                    cur_pos[1]
                };
                let after_pos = backend
                    .get_frame_pos(frm)
                    .map_err(|e| format!("trafficAI RH_LINK after_pos: {e:?}"))?;
                p.target_position = [0.0_f32, hit_y, after_pos[2]];
                p.look_target = vec3_normalize(vec3_sub(p.target_position, after_pos));

                let frm_ref = backend.frame_reference(frm);
                if let Some(j) = runtime
                    .person_colls
                    .iter()
                    .position(|c| c.frame == Some(frm_ref))
                {
                    let mut coll = runtime.person_colls.remove(j);
                    collision
                        .dyn_erase(&mut coll)
                        .map_err(|e| format!("trafficAI RH_LINK DynErase person_colls: {e:?}"))?;
                }
                if let Some(mut coll) = p.collision_data.take() {
                    collision
                        .dyn_erase(&mut coll)
                        .map_err(|e| format!("trafficAI RH_LINK DynErase collision_data: {e:?}"))?;
                }
                runtime.unlock();
            }
            game_init::RH_FIND_SEAT => {
                let target = p.target_position;
                let moving = rail_human_move_to(&mut p, target, time, backend)
                    .map_err(|e| format!("trafficAI RH_FIND_SEAT MoveTo: {e:?}"))?;
                if !moving {
                    let pos = backend
                        .get_frame_pos(frm)
                        .map_err(|e| format!("trafficAI RH_FIND_SEAT pos: {e:?}"))?;
                    let seat = runtime.seats.find_free_seat(
                        &mut globals.seat_counter,
                        p.wagon_index,
                        Some(pos),
                        runtime.center_z,
                    );
                    if seat != game_init::RSEAT_NONE {
                        let seat_pos = runtime.seats.get_seat_pos(seat);
                        p.target_position = [0.0_f32, pos[1], seat_pos[2]];
                        runtime.seats.reserve_seat(seat, SeatOccupant::Frame(frm));
                        p.seat_index = seat as i32;
                        p.state = game_init::RH_TO_SEAT;
                        let from = vec3_add(pos, [0.0_f32, 0.3_f32, 0.0_f32]);
                        let down = [0.0_f32, -0.6_f32, 0.0_f32];
                        if let Some(hit) = backend
                            .test_line_in_vehicle(
                                p.wagon_index as usize,
                                from,
                                down,
                                DYNCOLLF_UPPER,
                            )
                            .map_err(|e| format!("trafficAI RH_FIND_SEAT test_line: {e:?}"))?
                        {
                            backend
                                .set_frame_pos(frm, hit)
                                .map_err(|e| format!("trafficAI RH_FIND_SEAT set_pos: {e:?}"))?;
                        }
                    } else {
                        if let Some(entry) = railway_get_inner_entry_pos(runtime, pos) {
                            p.target_position = entry.pos;
                            p.look_target = entry.dir;
                        }
                        p.state = game_init::RH_TO_EXIT;
                    }
                }
            }
            game_init::RH_TO_SEAT => {
                let target = p.target_position;
                let moving = rail_human_move_to(&mut p, target, time, backend)
                    .map_err(|e| format!("trafficAI RH_TO_SEAT MoveTo: {e:?}"))?;
                if !moving {
                    let cur_pos = backend
                        .get_frame_pos(frm)
                        .map_err(|e| format!("trafficAI RH_TO_SEAT pos: {e:?}"))?;
                    let seat = p.seat_index.max(0) as u32;
                    let mut sp = runtime.seats.get_seat_pos(seat);
                    sp[1] = cur_pos[1];
                    sp[0] = if sp[0] < 0.0_f32 { -0.5_f32 } else { 0.5_f32 };
                    p.target_position = sp;
                    p.look_target = runtime.seats.get_seat_dir(seat);
                    p.state = game_init::RH_SIT_DOWN;
                }
            }
            game_init::RH_SIT_DOWN => {
                let target = p.target_position;
                let moving = rail_human_move_to(&mut p, target, time, backend)
                    .map_err(|e| format!("trafficAI RH_SIT_DOWN MoveTo: {e:?}"))?;
                if !moving {
                    let look = p.look_target;
                    let turning = rail_human_rotate_to(&mut p, look, time, backend)
                        .map_err(|e| format!("trafficAI RH_SIT_DOWN RotateTo: {e:?}"))?;
                    if !turning {
                        p.state = game_init::RH_SITTING;
                        let woman = backend
                            .is_woman(frm)
                            .map_err(|e| format!("trafficAI RH_SIT_DOWN is_woman: {e:?}"))?;
                        p.new_animation_number = if woman {
                            (backend.rnd(2) % 2) as i32 + game_init::RANIM_ZEN_SALSEZ
                        } else {
                            game_init::RANIM_SED
                        };
                        runtime
                            .seats
                            .full_seat(p.seat_index.max(0) as u32, SeatOccupant::Frame(frm));
                    }
                }
            }
            game_init::RH_SITTING => {
                if p.should_keep_sitting == 0 {
                    let seat = p.seat_index.max(0) as u32;
                    runtime.seats.empty_seat(seat, SeatOccupant::Frame(frm));
                    let cur_pos = backend
                        .get_frame_pos(frm)
                        .map_err(|e| format!("trafficAI RH_SITTING pos: {e:?}"))?;
                    let sdir = runtime.seats.get_seat_dir(seat);
                    let mut tp = vec3_add(cur_pos, vec3_scale(sdir, 0.5_f32));
                    tp[1] = cur_pos[1];
                    p.target_position = tp;
                    p.state = game_init::RH_STAND_UP;
                    runtime.lock();
                }
            }
            game_init::RH_STAND_UP => {
                let target = p.target_position;
                let moving = rail_human_move_to(&mut p, target, time, backend)
                    .map_err(|e| format!("trafficAI RH_STAND_UP MoveTo: {e:?}"))?;
                if !moving {
                    let cur_pos = backend
                        .get_frame_pos(frm)
                        .map_err(|e| format!("trafficAI RH_STAND_UP pos: {e:?}"))?;
                    if let Some(entry) = railway_get_inner_entry_pos(runtime, cur_pos) {
                        p.look_target = entry.dir;
                        let mut tp = vec3_sub(entry.pos, vec3_scale(entry.dir, 0.5_f32));
                        tp[1] = cur_pos[1];
                        p.target_position = tp;
                    }
                    p.state = game_init::RH_TO_EXIT;
                }
            }
            game_init::RH_TO_EXIT => {
                let target = p.target_position;
                let moving = rail_human_move_to(&mut p, target, time, backend)
                    .map_err(|e| format!("trafficAI RH_TO_EXIT MoveTo: {e:?}"))?;
                if !moving {
                    let cur_pos = backend
                        .get_frame_pos(frm)
                        .map_err(|e| format!("trafficAI RH_TO_EXIT pos: {e:?}"))?;
                    let mut tp = vec3_add(p.target_position, vec3_scale(p.look_target, 0.5_f32));
                    tp[1] = cur_pos[1];
                    p.target_position = tp;
                    p.state = game_init::RH_TURN_TO_EXIT;
                }
            }
            game_init::RH_TURN_TO_EXIT => {
                let look = p.look_target;
                let turning = rail_human_rotate_to(&mut p, look, time, backend)
                    .map_err(|e| format!("trafficAI RH_TURN_TO_EXIT RotateTo: {e:?}"))?;
                if !turning {
                    if runtime.metro {
                        p.state = game_init::RH_WALK_OUT;
                        p.new_animation_number = game_init::RANIM_WALK;
                        let pos = backend
                            .get_frame_pos(frm)
                            .map_err(|e| format!("trafficAI RH_TURN_TO_EXIT pos: {e:?}"))?;
                        let dir = backend
                            .get_frame_dir(frm)
                            .map_err(|e| format!("trafficAI RH_TURN_TO_EXIT dir: {e:?}"))?;
                        p.target_position = vec3_add(pos, dir);
                    } else {
                        p.state = game_init::RH_ALIGHT_ANIM;
                        p.new_animation_number = game_init::RANIM_SALINA_VYSTUP;
                    }
                }
            }
            game_init::RH_ALIGHT_ANIM => {
                if !p.anim_running {
                    p.state = game_init::RH_UNLINK;
                }
            }
            game_init::RH_WALK_OUT => {
                let target = p.target_position;
                let moving = rail_human_move_to(&mut p, target, time, backend)
                    .map_err(|e| format!("trafficAI RH_WALK_OUT MoveTo: {e:?}"))?;
                if !moving {
                    p.state = game_init::RH_UNLINK;
                }
            }
            game_init::RH_UNLINK => {
                let wagon_frame = railway_get_vagon(runtime, main_frame, p.wagon_index);
                let m = if p.wagon_index != 0 {
                    wagon_frame_matrices
                        .get((p.wagon_index - 1) as usize)
                        .copied()
                        .unwrap_or(*main_frame_matrix)
                } else {
                    *main_frame_matrix
                };
                let anim_m = m;
                let local_pos = backend
                    .get_frame_pos(frm)
                    .map_err(|e| format!("trafficAI RH_UNLINK pos: {e:?}"))?;
                let local_dir = backend
                    .get_frame_dir(frm)
                    .map_err(|e| format!("trafficAI RH_UNLINK dir: {e:?}"))?;
                let world_pos = m.transform_point(local_pos);
                let world_dir = vec3_rotate_by_matrix(local_dir, &m);
                backend
                    .link_frame_to_parent(frm, None)
                    .map_err(|e| format!("trafficAI RH_UNLINK link: {e:?}"))?;
                backend
                    .set_frame_pos(frm, world_pos)
                    .map_err(|e| format!("trafficAI RH_UNLINK set_pos: {e:?}"))?;
                backend
                    .set_frame_dir(frm, world_dir)
                    .map_err(|e| format!("trafficAI RH_UNLINK set_dir: {e:?}"))?;
                backend
                    .update_frame(frm)
                    .map_err(|e| format!("trafficAI RH_UNLINK update: {e:?}"))?;
                if let Some(machine) = p.anim_container.as_mut() {
                    backend
                        .recompile_anim_matrix(machine, &anim_m)
                        .map_err(|e| format!("trafficAI RH_UNLINK recompile: {e:?}"))?;
                }
                if let Some(wf) = wagon_frame {
                    backend
                        .set_frame_sector(wf)
                        .map_err(|e| format!("trafficAI RH_UNLINK set_frame_sector: {e:?}"))?;
                }
                p.state = game_init::RH_WALK_AWAY;
                p.new_animation_number = game_init::RANIM_WALK;
                p.target_position = vec3_add(world_pos, world_dir);
            }
            game_init::RH_WALK_AWAY => {
                let target = p.target_position;
                let moving = rail_human_move_to(&mut p, target, time, backend)
                    .map_err(|e| format!("trafficAI RH_WALK_AWAY MoveTo: {e:?}"))?;
                if !moving {
                    p.done(collision)
                        .map_err(|e| format!("trafficAI RH_WALK_AWAY Done: {e:?}"))?;
                    backend
                        .add_free_person(frm, !runtime.metro)
                        .map_err(|e| format!("trafficAI RH_WALK_AWAY add_free_person: {e:?}"))?;
                    runtime.unlock();
                    removed = true;
                }
            }
            game_init::RH_DYING => {
                if let Some((mut np, fp)) = backend
                    .dying_neck_foot_in_parent(frm)
                    .map_err(|e| format!("trafficAI RH_DYING neck_foot: {e:?}"))?
                {
                    let d = vec3_normalize(vec3_sub(np, fp));
                    np = vec3_add(np, vec3_scale(d, 0.2_f32));
                    let mut delta = [0.0_f32; 3];
                    let bmin = runtime.bound.bbox[0];
                    let bmax = runtime.bound.bbox[1];
                    if np[0] > bmax[0] {
                        delta[0] = bmax[0] - np[0];
                    } else if np[0] < bmin[0] {
                        delta[0] = bmin[0] - np[0];
                    }
                    if np[2] > bmax[2] {
                        delta[2] = bmax[2] - np[2];
                    } else if np[2] < bmin[2] {
                        delta[2] = bmin[2] - np[2];
                    }
                    let cur_pos = backend
                        .get_frame_pos(frm)
                        .map_err(|e| format!("trafficAI RH_DYING pos: {e:?}"))?;
                    backend
                        .set_frame_pos(frm, vec3_add(cur_pos, delta))
                        .map_err(|e| format!("trafficAI RH_DYING set_pos: {e:?}"))?;
                    backend
                        .update_frame(frm)
                        .map_err(|e| format!("trafficAI RH_DYING update: {e:?}"))?;
                }
                if let Some(machine) = p.anim_container.as_ref() {
                    let (t, length) = backend
                        .active_anim_time(machine)
                        .map_err(|e| format!("trafficAI RH_DYING anim_time: {e:?}"))?;
                    if t.saturating_add(250) > length {
                        p.state = game_init::RH_DEAD;
                    }
                }
            }
            game_init::RH_SCARED_SITTING => {
                if p.fear.tick(time) {
                    p.state = game_init::RH_SITTING;
                    let woman = backend
                        .is_woman(frm)
                        .map_err(|e| format!("trafficAI RH_SCARED_SITTING is_woman: {e:?}"))?;
                    p.new_animation_number = if woman {
                        (backend.rnd(2) % 2) as i32 + game_init::RANIM_ZEN_SALSEZ
                    } else {
                        game_init::RANIM_SED
                    };
                }
            }
            game_init::RH_PANIC => {
                if let Some(machine) = p.anim_container.as_ref() {
                    let (t, length) = backend
                        .active_anim_time(machine)
                        .map_err(|e| format!("trafficAI RH_PANIC anim_time: {e:?}"))?;
                    if t.saturating_add(250) > length
                        && p.new_animation_number == p.animation_number
                    {
                        for _ in 0..16 {
                            let cand = (backend.rnd(6) % 6) as i32 + game_init::RANIM_PANIKA_STOJ;
                            p.new_animation_number = cand;
                            if cand != p.animation_number {
                                break;
                            }
                        }
                        if p.new_animation_number == p.animation_number {
                            let offset = p
                                .animation_number
                                .wrapping_sub(game_init::RANIM_PANIKA_STOJ)
                                .wrapping_add(1)
                                .rem_euclid(6);
                            p.new_animation_number = game_init::RANIM_PANIKA_STOJ + offset;
                        }
                    }
                }
                if p.fear.tick(time) {
                    p.state = p.old_state;
                    p.new_animation_number = p.old_animation_number;
                }
            }
            _ => {}
        }

        if !removed {
            p.set_anim(time, backend)
                .map_err(|e| format!("trafficAI SetAnim: {e:?}"))?;
            rail_human_update_coll(&mut p, collision, backend)?;
            runtime.persons.insert(i, p);
            i += 1;
        }
    }

    // Also tick driver when registered as a passenger (`driver_in_persons`).
    if runtime.driver_in_persons {
        if let Some(frm) = runtime.driver.frame_model {
            if runtime.driver.state == game_init::RH_DYING {
                if let Some((mut np, fp)) = backend
                    .dying_neck_foot_in_parent(frm)
                    .map_err(|e| format!("trafficAI driver RH_DYING neck_foot: {e:?}"))?
                {
                    let d = vec3_normalize(vec3_sub(np, fp));
                    np = vec3_add(np, vec3_scale(d, 0.2_f32));
                    let mut delta = [0.0_f32; 3];
                    let bmin = runtime.bound.bbox[0];
                    let bmax = runtime.bound.bbox[1];
                    if np[0] > bmax[0] {
                        delta[0] = bmax[0] - np[0];
                    } else if np[0] < bmin[0] {
                        delta[0] = bmin[0] - np[0];
                    }
                    if np[2] > bmax[2] {
                        delta[2] = bmax[2] - np[2];
                    } else if np[2] < bmin[2] {
                        delta[2] = bmin[2] - np[2];
                    }
                    let cur_pos = backend
                        .get_frame_pos(frm)
                        .map_err(|e| format!("trafficAI driver RH_DYING pos: {e:?}"))?;
                    backend
                        .set_frame_pos(frm, vec3_add(cur_pos, delta))
                        .map_err(|e| format!("trafficAI driver RH_DYING set_pos: {e:?}"))?;
                    backend
                        .update_frame(frm)
                        .map_err(|e| format!("trafficAI driver RH_DYING update: {e:?}"))?;
                }
                if let Some(machine) = runtime.driver.anim_container.as_ref() {
                    let (t, length) = backend
                        .active_anim_time(machine)
                        .map_err(|e| format!("trafficAI driver RH_DYING anim_time: {e:?}"))?;
                    if t.saturating_add(250) > length {
                        runtime.driver.state = game_init::RH_DRIVER_DEAD;
                    }
                }
            }
            runtime
                .driver
                .set_anim(time, backend)
                .map_err(|e| format!("trafficAI driver SetAnim: {e:?}"))?;
            rail_human_update_coll(&mut runtime.driver, collision, backend)?;
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> RailwayState {
        RailwayState::allocation(RailwaySeed {
            bytes_70_36f: [0xaa; 0x300],
        })
    }

    #[test]
    fn save_payload_round_trips_six_words() {
        let mut value = state();
        let words = [
            (0x1a8, 0x11111111u32),
            (0x1b0, 0x22222222),
            (0x1ac, 0x33333333),
            (0x1b4, 0x44444444),
            (0x1b8, 0x55555555),
            (0x1bc, 0x66666666),
        ];
        for (offset, word) in words {
            value.put_word(offset, word);
        }
        let saved = value.save_payload();
        assert_eq!(saved[0], 0);
        let mut restored = state();
        let consumed = restored.load_payload(&saved);
        assert_eq!(consumed, 25);
        for (offset, word) in words {
            assert_eq!(restored.word(offset), word, "{offset:#x}");
        }
    }

    #[test]
    fn load_payload_skips_missing_tail_without_advancing() {
        let mut value = state();
        let before = value.word(0x1bc);
        let consumed = value.load_payload(&[0u8; 1 + 5 * 4]);
        assert_eq!(consumed, 1 + 5 * 4);
        assert_eq!(value.word(0x1bc), before);
    }

    #[test]
    fn rva_868f0_duplicate_from_copies_two_words_only() {
        // C_railway::DuplicateFrom GAME RVA 0x868f0 (VA 0x4868f0).
        let mut source = state();
        source.put_word(0x1a8, 0x11111111);
        source.put_word(0x1b4, 0x22222222);
        source.put_word(0x1ac, 0x33333333);
        let mut target = state();
        target.duplicate_from(&source);
        assert_eq!(target.word(0x1a8), 0x11111111);
        assert_eq!(target.word(0x1b4), 0x22222222);
        // +0x1ac is saved/loaded but not duplicated: the untouched seed stays.
        assert_eq!(target.word(0x1ac), 0xaaaaaaaa);
    }

    #[test]
    fn rva_96e40_save_game_size_adds_eighty() {
        // C_railway::SaveGameGetSize GAME RVA 0x96e40 (VA 0x496e40).
        assert_eq!(RAILWAY_SAVE_GAME_EXTRA, 80);
        assert_eq!(railway_save_game_size(0), 80);
        assert_eq!(railway_save_game_size(100), 180);
        assert_eq!(railway_save_game_size(i32::MAX), i32::MIN.wrapping_add(79));
    }

    #[test]
    fn rva_98a70_get_material_id_reads_material_word() {
        // C_railway::GetMaterialID GAME RVA 0x98a70 (VA 0x498a70).
        let mut value = state();
        value.set_material_word(7);
        assert_eq!(railway_material_id(&value), 7);
        assert_eq!(value.material_word(), 7);
        value.set_material_word(0);
        assert_eq!(railway_material_id(&value), 0);
    }

    #[test]
    fn rva_97980_lock_increments_lock_count() {
        // C_railway::Lock GAME RVA 0x97980 (VA 0x497980).
        assert_eq!(RAILWAY_LOCK_ENTRY, 0x497980);
        let mut rt = RailwayRuntimeState::new();
        assert_eq!(rt.lock_count, 0);
        railway_lock(&mut rt);
        assert_eq!(rt.lock_count, 1);
        railway_lock(&mut rt);
        assert_eq!(rt.lock_count, 2);
    }

    #[test]
    fn rva_97990_unlock_decrements_and_clamps_at_zero() {
        // C_railway::Unlock GAME RVA 0x97990 (VA 0x497990).
        assert_eq!(RAILWAY_UNLOCK_ENTRY, 0x497990);
        let mut rt = RailwayRuntimeState::new();
        railway_unlock(&mut rt);
        assert_eq!(rt.lock_count, 0);
        railway_lock(&mut rt);
        railway_lock(&mut rt);
        railway_unlock(&mut rt);
        assert_eq!(rt.lock_count, 1);
        railway_unlock(&mut rt);
        assert_eq!(rt.lock_count, 0);
        railway_unlock(&mut rt);
        assert_eq!(rt.lock_count, 0);
    }

    #[test]
    fn rva_96e10_get_vagon_resolves_main_wagons_and_bounds() {
        // C_railway::GetVagon GAME RVA 0x96e10 (VA 0x496e10).
        assert_eq!(RAILWAY_GET_VAGON_ENTRY, 0x496e10);
        let mut rt = RailwayRuntimeState::new();
        rt.num_wagons = 2;
        let main = FrameKey(10);
        let w1 = FrameKey(11);
        let w2 = FrameKey(12);
        rt.wagon_frames = vec![Some(w1), Some(w2)];

        assert_eq!(railway_get_vagon(&rt, Some(main), 0), Some(main));
        assert_eq!(railway_get_vagon(&rt, None, 0), None);
        assert_eq!(railway_get_vagon(&rt, Some(main), 1), Some(w1));
        assert_eq!(railway_get_vagon(&rt, Some(main), 2), Some(w2));
        assert_eq!(railway_get_vagon(&rt, Some(main), 3), None);
        assert_eq!(railway_get_vagon(&rt, Some(main), u32::MAX), None);
    }

    #[test]
    fn rva_95d30_get_entry_dispatches_inner_and_outer_entries() {
        // C_railway::GetEntry GAME RVA 0x95d30 (VA 0x495d30).
        assert_eq!(RAILWAY_GET_ENTRY_ENTRY, 0x495d30);
        let mut rt = RailwayRuntimeState::new();
        rt.num_wagons = 1;
        rt.pos = [0.0, 0.0, 0.0];
        rt.wagon_pos = vec![[0.0, 0.0, -20.0]];
        rt.entries.add_entry(RailEntry {
            inner_pos: [1.0, 0.0, 2.0],
            outer_pos: [3.0, 0.0, 2.0],
        });
        rt.entries.add_entry(RailEntry {
            inner_pos: [-1.0, 0.0, -2.0],
            outer_pos: [-3.0, 0.0, -2.0],
        });

        let main_mat = SMatrix::identity();
        let mut wagon_mat = SMatrix::identity();
        wagon_mat.elements[14] = -20.0;

        // Player inside car -> GetInnerEntry selects nearest local inner_pos and dir = normalize(outer - inner).
        let aboard_player = RailwayEntryActor {
            actor_type: RAILWAY_ACTOR_PLAYER,
            in_car: true,
            pos: [0.5, 0.0, 1.5],
            world_pos: [0.5, 0.0, 1.5],
            dir: [0.5, 0.0, 0.5],
            wagon: 1,
        };
        let inner = railway_get_entry(&rt, &aboard_player, &main_mat, &[wagon_mat]).unwrap();
        assert_eq!(inner.pos, [1.0, 0.0, 2.0]);
        assert!((inner.dir[0] - 1.0).abs() < 1e-5);
        assert!(inner.dir[1].abs() < 1e-5);
        assert!(inner.dir[2].abs() < 1e-5);
        assert_eq!(inner.wagon, 1);

        // Human outside near wagon 1 -> GetOuterEntry transforms by wagon_mat and points inward (-X).
        let outside_human = RailwayEntryActor {
            actor_type: RAILWAY_ACTOR_HUMAN,
            in_car: false,
            pos: [3.5, 0.0, -18.0],
            world_pos: [3.5, 0.0, -18.0],
            dir: [0.0, 0.0, 1.0],
            wagon: 0,
        };
        let outer = railway_get_entry(&rt, &outside_human, &main_mat, &[wagon_mat]).unwrap();
        assert_eq!(outer.wagon, 1);
        assert_eq!(outer.pos, [3.0, 0.0, -18.0]);
        assert!((outer.dir[0] + 1.0).abs() < 1e-5);

        // Non-human actor (even with in_car=true) takes outer path on wagon 0.
        let non_human = RailwayEntryActor {
            actor_type: 99,
            in_car: true,
            pos: [-3.2, 0.0, -2.0],
            world_pos: [-3.2, 0.0, -2.0],
            dir: [0.0, 0.0, 1.0],
            wagon: 1,
        };
        let outer0 = railway_get_entry(&rt, &non_human, &main_mat, &[wagon_mat]).unwrap();
        assert_eq!(outer0.wagon, 0);
        assert_eq!(outer0.pos, [-3.0, 0.0, -2.0]);
        assert!((outer0.dir[0] - 1.0).abs() < 1e-5);

        // Empty entries -> None.
        rt.entries.destroy();
        assert_eq!(
            railway_get_entry(&rt, &outside_human, &main_mat, &[wagon_mat]),
            None
        );
    }

    #[derive(Default)]
    struct MockRainDummyBackend {
        weather_on: bool,
        bbox: [[f32; 3]; 2],
        events: Vec<String>,
    }

    impl RailwayRainDummyBackend for MockRainDummyBackend {
        type Error = &'static str;

        fn weather_system_on(&self) -> bool {
            self.weather_on
        }

        fn get_hr_bound_box(&mut self, frame: FrameKey) -> Result<[[f32; 3]; 2], Self::Error> {
            self.events.push(format!("bbox:{}", frame.0));
            Ok(self.bbox)
        }

        fn set_dummy_bbox(
            &mut self,
            dummy: FrameKey,
            bbox: [[f32; 3]; 2],
        ) -> Result<(), Self::Error> {
            self.events.push(format!("set_bbox:{}:{:?}", dummy.0, bbox));
            Ok(())
        }

        fn link_frame(
            &mut self,
            child: FrameKey,
            parent: Option<FrameKey>,
            flags: u32,
        ) -> Result<(), Self::Error> {
            self.events.push(format!(
                "link:{}:{:?}:{}",
                child.0,
                parent.map(|f| f.0),
                flags
            ));
            Ok(())
        }

        fn weather_add_dummy(&mut self, dummy: FrameKey) -> Result<(), Self::Error> {
            self.events.push(format!("add:{}", dummy.0));
            Ok(())
        }

        fn weather_del_dummy(&mut self, dummy: FrameKey) -> Result<(), Self::Error> {
            self.events.push(format!("del:{}", dummy.0));
            Ok(())
        }
    }

    #[test]
    fn rva_989a0_set_rain_dummy_attaches_and_detaches() {
        // C_railway::SetRainDummy GAME RVA 0x989a0 (VA 0x4989a0).
        assert_eq!(RAILWAY_SET_RAIN_DUMMY_ENTRY, 0x4989a0);
        let mut globals = RailwayGlobalState::new();
        let mut backend = MockRainDummyBackend {
            weather_on: true,
            bbox: [[-1.0, 0.0, -4.0], [1.0, 3.0, 4.0]],
            events: Vec::new(),
        };
        // No rain_dummy allocated -> no-op.
        assert_eq!(
            railway_set_rain_dummy(&globals, true, Some(FrameKey(5)), &mut backend),
            Ok(false)
        );
        assert!(backend.events.is_empty());

        globals.rain_dummy = Some(FrameKey(77));
        // Weather off -> entering does nothing.
        backend.weather_on = false;
        assert_eq!(
            railway_set_rain_dummy(&globals, true, Some(FrameKey(5)), &mut backend),
            Ok(false)
        );
        assert!(backend.events.is_empty());

        // Weather on -> bbox, set_bbox, link to wagon, add dummy.
        backend.weather_on = true;
        assert_eq!(
            railway_set_rain_dummy(&globals, true, Some(FrameKey(5)), &mut backend),
            Ok(true)
        );
        assert_eq!(
            backend.events,
            vec![
                "bbox:5".to_string(),
                "set_bbox:77:[[-1.0, 0.0, -4.0], [1.0, 3.0, 4.0]]".to_string(),
                "link:77:Some(5):0".to_string(),
                "add:77".to_string(),
            ]
        );

        // Exiting -> unlink and remove dummy regardless of weather_on.
        backend.events.clear();
        backend.weather_on = false;
        assert_eq!(
            railway_set_rain_dummy(&globals, false, None, &mut backend),
            Ok(true)
        );
        assert_eq!(
            backend.events,
            vec!["link:77:None:0".to_string(), "del:77".to_string()]
        );
    }

    fn runtime_with_generated_entries(actor: ActorReferenceId) -> RailwayRuntimeState {
        use crate::script_scheduler::FrameReferenceId;
        let mut rt = RailwayRuntimeState::new();
        rt.num_wagons = 1;
        rt.entries.add_entry(RailEntry {
            inner_pos: [1.0, 0.0, 0.0],
            outer_pos: [2.0, 0.0, 0.0],
        });
        rt.gen_entries(
            actor,
            FrameReferenceId::from_existing(10),
            &[FrameReferenceId::from_existing(11)],
        );
        rt
    }

    #[test]
    fn rva_95100_951c0_outer_entries_add_and_remove() {
        // C_railway::AddOuterEntries (0x95100) & RemoveOuterEntries (0x951c0).
        assert_eq!(RAILWAY_ADD_OUTER_ENTRIES_ENTRY, 0x495100);
        assert_eq!(RAILWAY_REMOVE_OUTER_ENTRIES_ENTRY, 0x4951c0);
        let actor = ActorReferenceId::from_existing(42);
        let rt = runtime_with_generated_entries(actor);
        let mut using_objects = UsingObjects::default();

        railway_add_outer_entries(&rt, actor, &mut using_objects);
        assert_eq!(using_objects.objects().len(), 2);
        // Idempotent duplicate add (C_using_object::AddObject dedupes).
        railway_add_outer_entries(&rt, actor, &mut using_objects);
        assert_eq!(using_objects.objects().len(), 2);

        assert_eq!(
            railway_remove_outer_entries(&rt, actor, &mut using_objects),
            Ok(())
        );
        assert!(using_objects.objects().is_empty());
    }

    #[test]
    fn rva_95160_95220_inner_entries_add_and_remove() {
        // C_railway::AddInnerEntries (0x95160) & RemoveInnerEntries (0x95220).
        assert_eq!(RAILWAY_ADD_INNER_ENTRIES_ENTRY, 0x495160);
        assert_eq!(RAILWAY_REMOVE_INNER_ENTRIES_ENTRY, 0x495220);
        let actor = ActorReferenceId::from_existing(43);
        let rt = runtime_with_generated_entries(actor);
        let mut using_objects = UsingObjects::default();

        railway_add_inner_entries(&rt, actor, &mut using_objects);
        assert_eq!(using_objects.objects().len(), 2);

        assert_eq!(
            railway_remove_inner_entries(&rt, actor, &mut using_objects),
            Ok(())
        );
        assert!(using_objects.objects().is_empty());
    }

    #[derive(Default)]
    struct MockChangeStateBackend {
        events: Vec<String>,
    }

    impl RailwayChangeStateBackend for MockChangeStateBackend {
        type Error = &'static str;

        fn release_sound(&mut self, sound: SoundKey) -> Result<(), Self::Error> {
            self.events
                .push(format!("release_sound:{}", sound.frame().0));
            Ok(())
        }

        fn release_extra_sound(&mut self, frame: FrameKey) -> Result<(), Self::Error> {
            self.events.push(format!("release_extra:{}", frame.0));
            Ok(())
        }

        fn radar_remove_object(&mut self, key: DynamicCollisionKey) -> Result<(), Self::Error> {
            self.events.push(format!("radar_remove:{key:?}"));
            Ok(())
        }

        fn dyn_erase(&mut self, coll: &mut DynamicCollisionObject) -> Result<(), Self::Error> {
            self.events.push(format!("dyn_erase:{:?}", coll.key()));
            Ok(())
        }

        fn set_frame_on(&mut self, frame: FrameKey, on: bool) -> Result<(), Self::Error> {
            self.events.push(format!("frame_on:{}:{on}", frame.0));
            Ok(())
        }
    }

    #[test]
    fn rva_98060_change_state_tears_down_on_actstate_none_only() {
        // C_railway::ChangeState GAME RVA 0x98060 (VA 0x498060).
        assert_eq!(RAILWAY_CHANGE_STATE_ENTRY, 0x498060);
        let actor = ActorReferenceId::from_existing(7);
        let mut rt = RailwayRuntimeState::new();
        rt.num_wagons = 1;
        rt.metro = false;
        rt.sounds = [
            Some(SoundKey::for_test(
                FrameKey(1),
                crate::script_scheduler::FrameReferenceId::from_existing(1),
            )),
            None,
            Some(SoundKey::for_test(
                FrameKey(3),
                crate::script_scheduler::FrameReferenceId::from_existing(3),
            )),
        ];
        rt.extra_sound = Some(FrameKey(99));
        rt.wagon_frames = vec![Some(FrameKey(20))];
        rt.colls = vec![
            DynamicCollisionObject::zeroed(DynamicCollisionKey::Actor { actor, slot: 0 }),
            DynamicCollisionObject::zeroed(DynamicCollisionKey::Actor { actor, slot: 1 }),
        ];

        let mut backend = MockChangeStateBackend::default();
        // Active state -> no-op.
        assert_eq!(
            railway_change_state(&mut rt, 0, Some(FrameKey(10)), &mut backend),
            Ok(false)
        );
        assert!(backend.events.is_empty());
        assert!(rt.sounds[0].is_some());

        // ACTSTATE_NONE -> releases sounds, extra_sound, radar marks, collisions, frames.
        assert_eq!(
            railway_change_state(&mut rt, ACTSTATE_NONE, Some(FrameKey(10)), &mut backend),
            Ok(true)
        );
        assert_eq!(rt.sounds, [None, None, None]);
        assert_eq!(rt.extra_sound, None);
        assert_eq!(
            backend.events,
            vec![
                "release_sound:1".to_string(),
                "release_sound:3".to_string(),
                "release_extra:99".to_string(),
                format!(
                    "radar_remove:{:?}",
                    DynamicCollisionKey::Actor { actor, slot: 0 }
                ),
                format!(
                    "dyn_erase:{:?}",
                    DynamicCollisionKey::Actor { actor, slot: 0 }
                ),
                "frame_on:10:false".to_string(),
                "frame_on:20:false".to_string(),
                format!(
                    "radar_remove:{:?}",
                    DynamicCollisionKey::Actor { actor, slot: 1 }
                ),
                format!(
                    "dyn_erase:{:?}",
                    DynamicCollisionKey::Actor { actor, slot: 1 }
                ),
            ]
        );

        // Metro skips radar removal.
        let mut metro_rt = RailwayRuntimeState::new();
        metro_rt.num_wagons = 1;
        metro_rt.metro = true;
        metro_rt.wagon_frames = vec![Some(FrameKey(31))];
        metro_rt.colls = vec![
            DynamicCollisionObject::zeroed(DynamicCollisionKey::Actor { actor, slot: 0 }),
            DynamicCollisionObject::zeroed(DynamicCollisionKey::Actor { actor, slot: 1 }),
        ];
        let mut metro_backend = MockChangeStateBackend::default();
        assert_eq!(
            railway_change_state(
                &mut metro_rt,
                ACTSTATE_NONE,
                Some(FrameKey(30)),
                &mut metro_backend
            ),
            Ok(true)
        );
        assert!(metro_backend
            .events
            .iter()
            .all(|e| !e.starts_with("radar_remove:")));
        assert_eq!(metro_backend.events.len(), 4);
    }

    // -----------------------------------------------------------------------
    // Wave 10 comprehensive unit tests (all 39 C_railway ports)
    // -----------------------------------------------------------------------

    use crate::mission_components::{
        MissionAllocation, MissionAllocator, MissionComponent, MissionComponentKind,
        MissionMemoryDomain, MissionMemoryDomainId, WebArrayKind, WebPathAllocator, WebPathChunk,
    };
    use crate::mission_session_navigation::WEBF_RAIL;

    struct TestNavAlloc {
        domain: MissionMemoryDomainId,
        next: u32,
    }
    impl TestNavAlloc {
        fn new() -> Self {
            Self {
                domain: MissionMemoryDomainId::fresh(),
                next: 0x40000,
            }
        }
        fn alloc(&mut self, len: usize) -> MissionAllocation {
            let id = self.next;
            self.next += (len as u32 + 16).max(32);
            MissionAllocation {
                domain: self.domain,
                identity: id,
                bytes: vec![0u8; len],
            }
        }
    }
    impl MissionMemoryDomain for TestNavAlloc {
        fn mission_memory_domain(&self) -> MissionMemoryDomainId {
            self.domain
        }
    }
    impl MissionAllocator for TestNavAlloc {
        type Error = ();
        fn allocate(
            &mut self,
            kind: MissionComponentKind,
        ) -> Result<Option<MissionAllocation>, ()> {
            Ok(Some(self.alloc(kind.allocation_size())))
        }
        fn free(&mut self, _identity: u32) -> Result<(), ()> {
            Ok(())
        }
        fn open_effects_table(&mut self) -> Result<bool, ()> {
            Ok(false)
        }
    }
    impl WebPathAllocator for TestNavAlloc {
        fn allocate_web_array(
            &mut self,
            _kind: WebArrayKind,
            _elements: u32,
            byte_length: u32,
        ) -> Result<Option<MissionAllocation>, ()> {
            Ok(Some(self.alloc(byte_length as usize)))
        }
    }
    struct SliceChunk<'a> {
        bytes: &'a [u8],
        pos: usize,
    }
    impl<'a> WebPathChunk for SliceChunk<'a> {
        type Error = ();
        type Bound = i32;
        fn is_open(&self) -> bool {
            true
        }
        fn is_writing(&self) -> bool {
            false
        }
        fn active_bound(&self) -> Option<i32> {
            Some(self.bytes.len() as i32)
        }
        fn seek_current(&mut self) -> Result<i32, ()> {
            Ok(self.pos as i32)
        }
        fn read_bound(&self, bound: i32) -> Result<i32, ()> {
            Ok(bound)
        }
        fn read_data(&mut self, dst: &mut [u8]) -> Result<usize, ()> {
            let n = (self.bytes.len() - self.pos).min(dst.len());
            dst[..n].copy_from_slice(&self.bytes[self.pos..self.pos + n]);
            self.pos += n;
            Ok(n)
        }
    }

    fn build_rail_web(nodes: &[([f32; 3], u16)]) -> MissionComponent {
        let n = nodes.len();
        let mut payload = 0x01ab_cedfu32.to_le_bytes().to_vec();
        payload.extend_from_slice(&(n as u32).to_le_bytes());
        for (idx, &(pos, flags)) in nodes.iter().enumerate() {
            let mut b = [0u8; 30];
            b[0..4].copy_from_slice(&pos[0].to_le_bytes());
            b[4..8].copy_from_slice(&pos[1].to_le_bytes());
            b[8..12].copy_from_slice(&pos[2].to_le_bytes());
            b[12..14].copy_from_slice(&flags.to_le_bytes());
            b[14..16].copy_from_slice(&(idx as u16).to_le_bytes());
            b[29] = 2;
            payload.extend_from_slice(&b);
        }
        for idx in 0..n {
            let next = ((idx + 1) % n) as u16;
            let prev = ((idx + n - 1) % n) as u16;
            let mut c_fwd = [0u8; 8];
            c_fwd[0..2].copy_from_slice(&next.to_le_bytes());
            c_fwd[2..4].copy_from_slice(&WEBF_RAIL.to_le_bytes());
            payload.extend_from_slice(&c_fwd);
            let mut c_back = [0u8; 8];
            c_back[0..2].copy_from_slice(&prev.to_le_bytes());
            c_back[2..4].copy_from_slice(&(WEBF_RAIL | WEBF_ONEWAY).to_le_bytes());
            payload.extend_from_slice(&c_back);
        }
        let mut alloc = TestNavAlloc::new();
        let comp_alloc = alloc
            .allocate(MissionComponentKind::WebPath)
            .unwrap()
            .unwrap();
        let mut comp =
            MissionComponent::construct(MissionComponentKind::WebPath, comp_alloc).unwrap();
        let mut chunk = SliceChunk {
            bytes: &payload,
            pos: 0,
        };
        comp.load_web_nodes(&mut alloc, &mut chunk).unwrap();
        comp
    }

    #[derive(Default)]
    struct MockDestructorBackend {
        is_model: bool,
        stopped: Vec<(FrameKey, u32)>,
    }
    impl RailwayDestructorBackend for MockDestructorBackend {
        type Error = &'static str;
        fn frame_is_model(&self, _frame: FrameKey) -> bool {
            self.is_model
        }
        fn stop_model_animation(&mut self, frame: FrameKey, slot: u32) -> Result<(), Self::Error> {
            self.stopped.push((frame, slot));
            Ok(())
        }
    }

    #[test]
    fn rva_865b0_86740_86760_11ad70_construct_destroy_scalar_dtor_and_salina_v_kine() {
        let mut globals = RailwayGlobalState::new();
        railway_set_salina_v_kine(&mut globals, true);
        assert!(globals.salina_v_kine);

        let mut rt = railway_construct(&mut globals);
        assert!(!globals.salina_v_kine);
        assert_eq!(rt.num_wagons, 1);
        assert_eq!(rt.wagon_length, 17.0);
        assert_eq!(rt.vehicle_length, 8.0);
        assert_eq!(rt.max_speed, 12.5);
        assert_eq!(rt.acceleration, 3.0);
        assert_eq!(rt.vehicle_mass, 10_000.0);
        assert!((rt.inv_mass - 1.0e-4).abs() < 1e-8);
        assert_eq!(rt.state_time, 10_000);
        assert_eq!(rt.rlw_state, game_init::RLW_DRIVE);
        assert!(!rt.collided);

        rt.back_nodes.push(1);
        rt.forward_nodes.push(2);
        rt.horn_timer.reset(7000);
        let mut backend = MockDestructorBackend {
            is_model: true,
            stopped: Vec::new(),
        };
        railway_destroy(&mut rt, Some(FrameKey(55)), &mut backend).unwrap();
        assert_eq!(backend.stopped, vec![(FrameKey(55), 0)]);
        assert_eq!(rt.horn_timer.period, 0);
        assert!(rt.back_nodes.is_empty());
        assert!(rt.forward_nodes.is_empty());

        // Scalar deleting destructor: bit 0 controls deallocation flag; non-model skips StopAnimation.
        backend.is_model = false;
        backend.stopped.clear();
        assert_eq!(
            railway_scalar_deleting_destructor(&mut rt, Some(FrameKey(55)), 0, &mut backend),
            Ok(false)
        );
        assert!(backend.stopped.is_empty());
        assert_eq!(
            railway_scalar_deleting_destructor(&mut rt, Some(FrameKey(55)), 1, &mut backend),
            Ok(true)
        );
    }

    #[test]
    fn rva_86a20_132150_1334f0_load_data_and_mem_read_write_guards() {
        let mut st = state();
        let mut rt = RailwayRuntimeState::new();
        let mut payload = [0u8; 25];
        payload[0] = 0;
        payload[1..5].copy_from_slice(&3i32.to_le_bytes());
        payload[5..9].copy_from_slice(&18.5f32.to_le_bytes());
        payload[9..13].copy_from_slice(&9.25f32.to_le_bytes());
        payload[13..17].copy_from_slice(&14.0f32.to_le_bytes());
        payload[17..21].copy_from_slice(&2.5f32.to_le_bytes());
        payload[21..25].copy_from_slice(&0.0f32.to_le_bytes()); // zero mass -> safe inv_mass=0

        let consumed = railway_load_data(&mut st, Some(&mut rt), &payload);
        assert_eq!(consumed, 25);
        assert_eq!(rt.num_wagons, 3);
        assert_eq!(rt.wagon_length, 18.5);
        assert_eq!(rt.vehicle_length, 9.25);
        assert_eq!(rt.max_speed, 14.0);
        assert_eq!(rt.acceleration, 2.5);
        assert_eq!(rt.vehicle_mass, 0.0);
        assert_eq!(rt.inv_mass, 0.0);

        // MemWrite & MemRead round-trip + overflow/bounds guards.
        let mut buf = [0u8; 16];
        let mut wcur = 0usize;
        assert_eq!(
            railway_mem_write(&mut buf, &mut wcur, &[1, 2, 3, 4, 5, 6, 7, 8], 2, 4),
            Ok(8)
        );
        assert_eq!(wcur, 8);
        assert!(railway_mem_write(&mut buf, &mut wcur, &[0; 16], 3, 4).is_err());
        assert!(railway_mem_write(&mut buf, &mut wcur, &[0; 4], u32::MAX, 4).is_err());

        let mut rcur = 0usize;
        let mut dst = [0u8; 8];
        assert_eq!(railway_mem_read(&buf, &mut rcur, &mut dst, 2, 4), Ok(8));
        assert_eq!(dst, [1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(rcur, 8);
        assert!(railway_mem_read(&buf, &mut rcur, &mut dst, 4, 4).is_err());
        assert!(railway_mem_read(&buf, &mut rcur, &mut dst[..2], 1, 4).is_err());
    }

    #[test]
    fn rva_86c30_86db0_f28c0_87120_87510_877a0_87d30_path_must_stop_and_spring() {
        let comp = build_rail_web(&[
            ([0.0, 0.0, 0.0], WEBF_RAIL),
            ([0.0, 0.0, 10.0], WEBF_RAIL),
            ([0.0, 0.0, 20.0], WEBF_RAIL | WEBF_SEMAPHORE),
            ([0.0, 0.0, 30.0], WEBF_RAIL | WEBF_STOP),
            ([0.0, 0.0, 40.0], WEBF_RAIL),
        ]);
        let web = comp.web_path().unwrap();
        let mut globals = RailwayGlobalState::new();
        globals.semaphores.push(RailSemaphore {
            crossing_index: 0,
            node_index: 2,
        });

        let mut rt = railway_construct(&mut globals);
        rt.back_dist = 15.0;
        rt.front_pos = [0.0, 0.0, 15.0];
        rt.back_nodes.push(2);
        let front = rt.front_pos;
        railway_create_back_vector(&mut rt, &web, front).unwrap();
        assert!(rt.back_nodes.len() >= 2);
        railway_create_forward_vector(&mut rt, &web, 2, 25.0).unwrap();
        assert_eq!(rt.forward_nodes.first(), Some(&3));

        assert!(railway_is_stop_point(&web, 3).unwrap());
        assert!(!railway_is_stop_point(&web, 2).unwrap());

        // Red semaphore at back_nodes[0] (phase 0 is RED on Z axis).
        assert!(railway_is_sema_point(&mut rt, &web, &globals, 2, [0.0, 0.0, 1.0], 5, 0).unwrap());
        let mut flags = 99u32;
        let dist_sema =
            railway_must_stop(&mut rt, &web, &globals, [0.0, 0.0, 1.0], 5, 0, &mut flags).unwrap();
        assert!((dist_sema - 5.0).abs() < 1e-4);
        assert_eq!(flags, u32::from(WEBF_SEMAPHORE));

        // Green semaphore at back_nodes[0] (phase 5 is GREEN) -> falls through to stop at node 3 with flags == 0!
        let dist_fwd_stop =
            railway_must_stop(&mut rt, &web, &globals, [0.0, 0.0, 1.0], 5, 5, &mut flags).unwrap();
        assert!((dist_fwd_stop - 15.0).abs() < 1e-4);
        assert_eq!(flags, 0);

        // Stop directly at back_nodes[0] -> WEBF_STOP.
        rt.back_nodes[0] = 3;
        rt.front_pos = [0.0, 0.0, 26.0];
        let dist_head_stop =
            railway_must_stop(&mut rt, &web, &globals, [0.0, 0.0, 1.0], 5, 5, &mut flags).unwrap();
        assert!((dist_head_stop - 4.0).abs() < 1e-4);
        assert_eq!(flags, u32::from(WEBF_STOP));

        // FindBackPos along back_nodes.
        rt.back_nodes = vec![2, 1, 0];
        let mut idx = 1i32;
        let bp = railway_find_back_pos(&rt, &web, [0.0, 0.0, 15.0], 8.0, &mut idx).unwrap();
        assert!((bp[2] - 7.0).abs() < 1e-4);

        // SpringProcess normal + zero/NaN max_speed safety guards.
        rt.wagon_angles = vec![0.0];
        rt.drive_speed = 10.0;
        rt.max_speed = 12.5;
        let mut out = [0.0; 3];
        let mut dir = [0.0; 3];
        railway_spring_process(
            &mut rt,
            100,
            0,
            &SMatrix::identity(),
            &mut out,
            &mut dir,
            [0.0, 0.0, 10.0],
            [0.0, 0.0, 2.0],
        );
        assert!((out[2] - 6.0).abs() < 1e-4);
        assert!(dir[2] > 0.9);

        // Guard: max_speed == 0 or out-of-range index must not panic or produce NaN.
        rt.max_speed = 0.0;
        let prev_out = out;
        railway_spring_process(
            &mut rt,
            100,
            0,
            &SMatrix::identity(),
            &mut out,
            &mut dir,
            [0.0, 0.0, 10.0],
            [0.0, 0.0, 2.0],
        );
        assert_eq!(out, prev_out);
        railway_spring_process(
            &mut rt,
            100,
            99,
            &SMatrix::identity(),
            &mut out,
            &mut dir,
            [0.0, 0.0, 10.0],
            [0.0, 0.0, 2.0],
        );
    }

    #[test]
    fn rva_8dfd0_8e780_914c0_fill_curve_preduce_movement_and_safe_speed() {
        // Track with a straight run then a 90-degree turn.
        let comp = build_rail_web(&[
            ([0.0, 0.0, 0.0], WEBF_RAIL),
            ([0.0, 0.0, 10.0], WEBF_RAIL),
            ([0.0, 0.0, 20.0], WEBF_RAIL),
            ([10.0, 0.0, 20.0], WEBF_RAIL),
            ([20.0, 0.0, 20.0], WEBF_RAIL),
            ([20.0, 0.0, 0.0], WEBF_RAIL),
        ]);
        let web = comp.web_path().unwrap();
        let mut rt = RailwayRuntimeState::new();
        rt.front_pos = [0.0, 0.0, 2.0];
        rt.dir = [0.0, 0.0, 1.0];
        rt.drive_speed = 5.0;
        rt.brake_dist = 15.0;
        rt.max_speed = 12.5;
        rt.back_nodes = vec![1];
        rt.forward_nodes = vec![2, 3, 4];

        // FillCurve generates monotonic time-parameterized curve ending at t=1.0.
        let mut curve = Vec::new();
        railway_fill_curve(&mut rt, &web, &mut curve).unwrap();
        assert!(curve.len() >= 2);
        assert_eq!(curve.first().unwrap().t, 0.0);
        assert_eq!(curve.last().unwrap().t, 1.0);

        // GetSafeSpeed: case 0 (short brake_dist), case 1, case 2, and default (3+ segments with turn).
        let mut cos_turn = 1.0_f32;
        rt.brake_dist = 1.0; // limit=5 < dist(8) -> n=0 -> max_speed
        assert_eq!(
            railway_get_safe_speed(&rt, &web, &mut cos_turn).unwrap(),
            12.5
        );

        rt.brake_dist = 10.0; // limit=14 -> n=1
        let s1 = railway_get_safe_speed(&rt, &web, &mut cos_turn).unwrap();
        assert!((5.0..=12.5).contains(&s1));

        rt.brake_dist = 20.0; // limit=24 -> n=2 (hits 90 deg turn at node 2->3)
        let s2 = railway_get_safe_speed(&rt, &web, &mut cos_turn).unwrap();
        assert_eq!(s2, 5.0);
        assert!(cos_turn.abs() < 0.2);

        rt.brake_dist = 32.0; // limit=36 -> n=3 (default branch)
        let s3 = railway_get_safe_speed(&rt, &web, &mut cos_turn).unwrap();
        assert_eq!(s3, 5.0);

        // PreduceMovement: metro always false; collided clears flag and returns true.
        rt.metro = true;
        assert!(!railway_preduce_movement(&mut rt, &web, &RailwayObstacles::default()).unwrap());
        rt.metro = false;
        rt.collided = true;
        assert!(railway_preduce_movement(&mut rt, &web, &RailwayObstacles::default()).unwrap());
        assert!(!rt.collided);

        // Standing active car directly on track ahead triggers braking and zeroes state_time.
        rt.state_time = 500;
        rt.brake_dist = 10.0;
        let blocking_car = RailwayObstacleCar {
            actor_type: RAILWAY_ACTOR_CAR,
            pos: [0.0, 0.0, 5.0],
            dir: [0.0, 0.0, 1.0],
            velocity: [0.0, 0.0, 0.0],
            speed: 0.0,
            ai_pos_front: [0.0, 0.0, 5.0],
            ai_pos_back: [0.0, 0.0, 5.0],
        };
        let obs = RailwayObstacles {
            active_cars: &[blocking_car],
            ..Default::default()
        };
        assert!(railway_preduce_movement(&mut rt, &web, &obs).unwrap());
        assert_eq!(rt.state_time, 0);

        // Far-off pedestrian does not trigger braking.
        let far_ped = RailwayObstaclePedestrian {
            pos: [50.0, 0.0, 50.0],
            dir: [0.0, 0.0, 1.0],
        };
        let obs_far = RailwayObstacles {
            pedestrians: &[far_ped],
            ..Default::default()
        };
        assert!(!railway_preduce_movement(&mut rt, &web, &obs_far).unwrap());
    }

    struct MockCollideBackend {
        frame_pos: RailVec3,
        hit: Option<RailwaySphereHit>,
        dyn_vm: RailwayDynObjectVelMass,
        events: Vec<String>,
    }
    impl RailwayCollideBackend for MockCollideBackend {
        type Error = &'static str;
        fn get_frame_pos(&self, _frame: FrameKey) -> Result<RailVec3, Self::Error> {
            Ok(self.frame_pos)
        }
        fn set_frame_transform_and_update(
            &mut self,
            frame: FrameKey,
            pos: RailVec3,
            _dir: RailVec3,
        ) -> Result<(), Self::Error> {
            self.frame_pos = pos;
            self.events.push(format!("update:{}", frame.0));
            Ok(())
        }
        fn test_sphere_b(
            &mut self,
            _exclude_owner: Option<DynamicCollisionKey>,
            _from: RailVec3,
            _move_vec: RailVec3,
            radius: f32,
            dyn_flags: u32,
            level_flags: u32,
        ) -> Result<Option<RailwaySphereHit>, Self::Error> {
            self.events
                .push(format!("sphere:{radius}:{dyn_flags:#x}:{level_flags:#x}"));
            Ok(self.hit)
        }
        fn car_do_collision_static(
            &mut self,
            target: ActorReferenceId,
            _hitpos: RailVec3,
            _normal: RailVec3,
            vel: RailVec3,
        ) -> Result<(), Self::Error> {
            self.events.push(format!("car:{:?}:{:.1}", target, vel[2]));
            Ok(())
        }
        fn dyn_object_get_rvel_mass(
            &mut self,
            _target: ActorReferenceId,
            _hitpos: RailVec3,
        ) -> Result<RailwayDynObjectVelMass, Self::Error> {
            Ok(self.dyn_vm)
        }
        fn actor_collision(
            &mut self,
            target: ActorReferenceId,
            _hitpos: RailVec3,
            impulse: RailVec3,
            _normal: RailVec3,
            mass: f32,
            hit_frame: Option<FrameKey>,
        ) -> Result<(), Self::Error> {
            self.events.push(format!(
                "actor:{:?}:{:.1}:{:.1}:{:?}",
                target, impulse[2], mass, hit_frame
            ));
            Ok(())
        }
    }

    #[test]
    fn rva_90140_collide_handles_car_dyn_object_human_and_don_ocas() {
        let main = FrameKey(10);
        let target = ActorReferenceId::from_existing(77);
        let mut rt = RailwayRuntimeState::new();
        rt.pos = [0.0, 0.0, 2.0];
        rt.front_pos = [0.0, 0.0, 6.0];
        rt.dir = [0.0, 0.0, 1.0];
        rt.drive_speed = 10.0;
        rt.vehicle_mass = 10_000.0;

        // 1. ACTOR_CAR hit sets collided=true and invokes DoCollisionStatic.
        let mut backend = MockCollideBackend {
            frame_pos: [0.0, 0.0, 0.0],
            hit: Some(RailwaySphereHit {
                flags: RAILWAY_COLLHF_DYNAMIC,
                owner: target,
                owner_type: RAILWAY_ACTOR_CAR,
                frame: None,
                hitpos: [0.0, 0.5, 7.0],
                normal: [0.0, 0.2, 1.0],
            }),
            dyn_vm: RailwayDynObjectVelMass {
                r_rel: [0.0, 0.0, 0.5],
                vel: [0.0, 0.0, 0.0],
                mass: 50.0,
                inv_inertia_matrix: SMatrix::identity(),
            },
            events: Vec::new(),
        };
        assert_eq!(railway_collide(&mut rt, main, &mut backend), Ok(true));
        assert!(rt.collided);
        assert!(backend.events.iter().any(|e| e.starts_with("car:")));

        // 2. ACTOR_DYN_OBJECT computes impulse without setting collided.
        rt.collided = false;
        backend.frame_pos = [0.0, 0.0, 0.0];
        backend.events.clear();
        backend.hit.as_mut().unwrap().owner_type = RAILWAY_ACTOR_DYN_OBJECT;
        assert_eq!(railway_collide(&mut rt, main, &mut backend), Ok(true));
        assert!(!rt.collided);
        assert!(backend.events.iter().any(|e| e.starts_with("actor:")));

        // 3. ACTOR_HUMAN scales velocity by 23.199999 and passes hit_frame=None.
        backend.frame_pos = [0.0, 0.0, 0.0];
        backend.events.clear();
        backend.hit.as_mut().unwrap().owner_type = RAILWAY_ACTOR_HUMAN;
        backend.hit.as_mut().unwrap().frame = Some(FrameKey(88));
        assert_eq!(railway_collide(&mut rt, main, &mut backend), Ok(true));
        assert!(rt.collided);
        assert!(backend.events.iter().any(|e| e.contains("232.0:1.0:None")));

        // 4. ACTOR_DON_OCAS forwards hit.frame.
        rt.collided = false;
        backend.frame_pos = [0.0, 0.0, 0.0];
        backend.events.clear();
        backend.hit.as_mut().unwrap().owner_type = RAILWAY_ACTOR_DON_OCAS;
        assert_eq!(railway_collide(&mut rt, main, &mut backend), Ok(true));
        assert!(rt.collided);
        assert!(backend
            .events
            .iter()
            .any(|e| e.contains("Some(FrameKey(88))")));

        // 5. No movement -> returns false without sphere sweep.
        backend.events.clear();
        assert_eq!(railway_collide(&mut rt, main, &mut backend), Ok(false));
        assert!(!backend.events.iter().any(|e| e.starts_with("sphere:")));
    }

    #[test]
    fn rva_92d60_94d50_94d80_95280_95780_95ab0_95d70_96200_96400_entries_and_wagons() {
        let mut rt = RailwayRuntimeState::new();
        rt.num_wagons = 1;
        rt.pos = [0.0, 0.0, 0.0];
        rt.wagon_pos = vec![[0.0, 0.0, -20.0]];
        // Right-side entry (x > 0) and left-side entry (x < 0).
        rt.entries.add_entry(RailEntry {
            inner_pos: [1.0, 0.0, 2.0],
            outer_pos: [3.0, 0.0, 2.0],
        });
        rt.entries.add_entry(RailEntry {
            inner_pos: [-1.0, 0.0, -2.0],
            outer_pos: [-3.0, 0.0, -2.0],
        });

        assert_eq!(railway_get_nearest_vagon(&rt, [0.0, 0.0, 1.0]), 0);
        assert_eq!(railway_get_nearest_vagon(&rt, [0.0, 0.0, -19.0]), 1);

        let main_mat = SMatrix::identity();
        let mut wagon_mat = SMatrix::identity();
        wagon_mat.elements[14] = -20.0;

        // GenEntries + anti-OOM cap + DestroyEntries.
        let actor = ActorReferenceId::from_existing(5);
        let count = railway_gen_entries(
            &mut rt,
            actor,
            FrameReferenceId::from_existing(10),
            &[FrameReferenceId::from_existing(11)],
        )
        .unwrap();
        assert_eq!(count, 4);
        railway_destroy_entries(&mut rt);
        assert!(rt.outer_entries.is_empty());
        assert!(rt.inner_entries.is_empty());

        // Overflow guard on GenEntries.
        let mut huge_rt = rt.clone();
        huge_rt.num_wagons = i32::MAX;
        assert!(railway_gen_entries(
            &mut huge_rt,
            actor,
            FrameReferenceId::from_existing(10),
            &[],
        )
        .is_err());

        // GetOuterEntry(wagon, entry)
        let by_idx = railway_get_outer_entry_by_index(&rt, 1, 0, &main_mat, &[wagon_mat]).unwrap();
        assert_eq!(by_idx.pos, [3.0, 0.0, -18.0]);
        assert!((by_idx.dir[0] + 1.0).abs() < 1e-5);
        assert!(railway_get_outer_entry_by_index(&rt, 2, 0, &main_mat, &[wagon_mat]).is_none());

        // GetOuterEntry(pos) only picks right-side entries (outer_pos.x > 0).
        let outer_pos =
            railway_get_outer_entry_pos(&rt, [-3.0, 0.0, -2.0], &main_mat, &[wagon_mat]).unwrap();
        assert_eq!(outer_pos.pos, [3.0, 0.0, 2.0]);
        assert_eq!(outer_pos.wagon, 0);

        // GetInnerEntry(pos) only picks right-side entries (inner_pos.x > 0).
        let inner_pos = railway_get_inner_entry_pos(&rt, [-1.0, 0.0, -2.0]).unwrap();
        assert_eq!(inner_pos.pos, [1.0, 0.0, 2.0]);
        assert!((inner_pos.dir[0] - 1.0).abs() < 1e-5);

        // GetOuterEntry(actor) & GetInnerEntry(actor).
        let act = RailwayEntryActor {
            actor_type: RAILWAY_ACTOR_HUMAN,
            in_car: true,
            pos: [-0.8, 0.0, -2.0],
            world_pos: [-3.1, 0.0, -2.0],
            dir: [0.0, 0.0, 0.0],
            wagon: 1,
        };
        let inner_act = railway_get_inner_entry_actor(&rt, &act).unwrap();
        assert_eq!(inner_act.pos, [-1.0, 0.0, -2.0]);
        assert_eq!(inner_act.wagon, 1);
        let outer_act = railway_get_outer_entry_actor(&rt, &act, &main_mat, &[wagon_mat]).unwrap();
        assert_eq!(outer_act.pos, [-3.0, 0.0, -2.0]);

        // ExportEntries only exports entries with (inner - outer).x < 0 (entry 0 on car 0 and wagon 1).
        let exported = railway_export_entries(&rt, &main_mat, &[wagon_mat]);
        assert_eq!(exported.len(), 2);
        assert_eq!(exported[0].wagon, 0);
        assert_eq!(exported[0].entry, 0);
        assert_eq!(exported[1].wagon, 1);
        assert_eq!(exported[1].pos, [3.0, 0.0, -18.0]);
    }

    #[test]
    fn rva_96d90_96db0_979b0_97c00_97cc0_98790_98910_station_stop_schedule_panic_brousicka_ahead() {
        let mut rt = RailwayRuntimeState::new();
        rt.rlw_state = game_init::RLW_DRIVE;
        assert!(!railway_is_in_station(&rt));
        assert!(!railway_is_in_stop(&rt));

        rt.rlw_state = game_init::RLW_DOORS_OPEN;
        assert!(railway_is_in_station(&rt));
        assert!(railway_is_in_stop(&rt));

        rt.rlw_state = game_init::RLW_OBSTACLE;
        rt.metro = false;
        rt.drive_speed = 0.0;
        assert!(!railway_is_in_station(&rt));
        assert!(railway_is_in_stop(&rt));
        rt.metro = true;
        assert!(!railway_is_in_stop(&rt));

        // IsOnSchedule: None -> true; new node -> true; within 60s -> false; after 60s -> true.
        let mut globals = RailwayGlobalState::new();
        assert!(railway_is_on_schedule(&mut globals, None, 1_000));
        assert!(railway_is_on_schedule(&mut globals, Some(5), 10_000));
        assert!(!railway_is_on_schedule(&mut globals, Some(5), 70_000));
        assert!(railway_is_on_schedule(&mut globals, Some(5), 70_001));

        // DoPanic: panics sitting and standing passengers in target wagon only.
        struct MockAnim {
            calls: usize,
        }
        impl RailHumanAnimBackend for MockAnim {
            type Error = &'static str;
            fn set_anim(
                &mut self,
                _m: &mut AnimationMachine,
                _d: &RailAnimDef,
            ) -> Result<(), Self::Error> {
                self.calls += 1;
                Ok(())
            }
            fn tick_anim(
                &mut self,
                _m: &mut AnimationMachine,
                _t: u32,
            ) -> Result<u32, Self::Error> {
                Ok(0)
            }
            fn tick_and_update_frame(&mut self, _f: FrameKey, _t: u32) -> Result<(), Self::Error> {
                Ok(())
            }
        }
        let mut p_sit = RailHuman::new();
        p_sit.state = game_init::RH_SITTING;
        p_sit.wagon_index = 1;
        let mut p_walk = RailHuman::new();
        p_walk.state = game_init::RH_TO_SEAT;
        p_walk.wagon_index = 1;
        let mut p_other = RailHuman::new();
        p_other.state = game_init::RH_SITTING;
        p_other.wagon_index = 0;
        rt.persons = vec![p_sit, p_walk, p_other];
        let mut anim = MockAnim { calls: 0 };
        let count = railway_do_panic(&mut rt, 10_000, 1, &mut anim, || 0.5, |n| n - 1).unwrap();
        assert_eq!(count, 2);
        assert_eq!(rt.persons[0].state, game_init::RH_SCARED_SITTING);
        assert_eq!(rt.persons[0].fear.period, 9_000);
        assert_eq!(rt.persons[1].state, game_init::RH_PANIC);
        assert_eq!(rt.persons[1].old_state, game_init::RH_TO_SEAT);
        assert_eq!(rt.persons[2].state, game_init::RH_SITTING);

        // DoBrousicka on a 45-degree rail bend near back_nodes[0].
        let comp = build_rail_web(&[
            ([0.0, 0.0, 0.0], WEBF_RAIL),
            ([0.0, 0.0, 10.0], WEBF_RAIL),
            ([10.0, 0.0, 20.0], WEBF_RAIL),
            ([10.0, 0.0, 0.0], WEBF_RAIL),
        ]);
        let web = comp.web_path().unwrap();
        rt.back_nodes = vec![1, 0];
        rt.forward_nodes = vec![2];
        rt.sounds[game_init::RAILSND_BROUSICKA] = Some(SoundKey::for_test(
            FrameKey(9),
            FrameReferenceId::from_existing(9),
        ));
        struct MockBrousicka {
            vol: f32,
            on: bool,
            updates: usize,
        }
        impl RailwayBrousickaBackend for MockBrousicka {
            type Error = &'static str;
            fn set_volume(&mut self, _s: SoundKey, volume: f32) -> Result<(), Self::Error> {
                self.vol = volume;
                Ok(())
            }
            fn is_playing(&self, _s: SoundKey, _st: bool) -> Result<bool, Self::Error> {
                Ok(self.on)
            }
            fn set_on(&mut self, _s: SoundKey, on: bool) -> Result<(), Self::Error> {
                self.on = on;
                Ok(())
            }
            fn update(&mut self, _s: SoundKey) -> Result<(), Self::Error> {
                self.updates += 1;
                Ok(())
            }
        }
        let mut br = MockBrousicka {
            vol: 0.0,
            on: false,
            updates: 0,
        };
        assert!(railway_do_brousicka(&rt, &web, [0.0, 0.0, 9.0], &mut br).unwrap());
        assert_eq!(br.vol, 1.0);
        assert!(br.on);
        assert_eq!(br.updates, 1);
        // Far away -> false.
        assert!(!railway_do_brousicka(&rt, &web, [0.0, 0.0, 0.0], &mut br).unwrap());

        // FindVehicleAhead & StopBehindVehicleAhead.
        let a1 = ActorReferenceId::from_existing(1);
        let a2 = ActorReferenceId::from_existing(2);
        rt.ahead = None;
        rt.back_nodes = vec![0];
        let found = railway_find_vehicle_ahead(&mut rt, a1, &web, &[(a1, Some(0)), (a2, Some(2))]);
        assert_eq!(found, Some(a2));

        let mut ahead_rt = RailwayRuntimeState::new();
        ahead_rt.num_wagons = 1;
        ahead_rt.pos = [0.0, 0.0, 50.0];
        ahead_rt.wagon_pos = vec![[0.0, 0.0, 30.0]];
        rt.rlw_state = game_init::RLW_DRIVE;
        assert!(railway_stop_behind_vehicle_ahead(
            &mut rt,
            a1,
            [0.0, 0.0, 0.0],
            Some(&ahead_rt),
        ));
        assert_eq!(rt.rlw_state, game_init::RLW_FOLLOW);
        assert_eq!(rt.saved_rlw_state, game_init::RLW_DRIVE);

        // Alone on loop -> ahead becomes self.
        rt.ahead = None;
        assert_eq!(
            railway_find_vehicle_ahead(&mut rt, a1, &web, &[(a1, Some(0))]),
            Some(a1)
        );
    }

    struct MockAddPersonBackend {
        pos: RailVec3,
        hidden: Vec<FrameKey>,
    }
    impl RailwayAddPersonBackend for MockAddPersonBackend {
        type Error = &'static str;
        fn get_frame_pos(&self, _frame: FrameKey) -> Result<RailVec3, Self::Error> {
            Ok(self.pos)
        }
        fn get_world_matrix(&self, _frame: FrameKey) -> Result<SMatrix, Self::Error> {
            Ok(SMatrix::identity())
        }
        fn get_hr_bound_volume(&self, _frame: FrameKey) -> Result<MeshBoundVolume, Self::Error> {
            Ok(MeshBoundVolume::CONSTRUCTOR)
        }
        fn init_anim_machine(&mut self, _frame: FrameKey) -> Result<AnimationMachine, Self::Error> {
            Ok(crate::animation_blending::init_model_machine(None))
        }
        fn hide_target_frames(&mut self, frame: FrameKey) -> Result<(), Self::Error> {
            self.hidden.push(frame);
            Ok(())
        }
        fn frame_reference(&self, frame: FrameKey) -> FrameReferenceId {
            FrameReferenceId::from_existing(frame.0)
        }
        fn rnd(&mut self, _bound: u32) -> u32 {
            1
        }
    }

    #[test]
    fn rva_86320_86380_928e0_92cc0_add_remove_person_and_want_enter_leave() {
        let mut rt = RailwayRuntimeState::new();
        rt.num_wagons = 0;
        rt.metro = false;
        rt.visibility = game_init::RAILVIS_SHOWN;
        rt.entries.add_entry(RailEntry {
            inner_pos: [1.0, 0.0, 0.0],
            outer_pos: [2.0, 0.0, 0.0],
        });
        rt.seats.add_row(RailSeatRow {
            start: [1.0, 0.0, 0.0],
            end: [1.0, 0.0, 2.0],
            ..Default::default()
        });
        rt.seats.init(0);

        let actor = ActorReferenceId::from_existing(12);
        let person_frm = FrameKey(301);
        let mut coll = GameCollision::default();
        let mut backend = MockAddPersonBackend {
            pos: [2.0, 0.0, 0.0],
            hidden: Vec::new(),
        };

        assert!(!railway_want_enter(&rt));
        assert!(!railway_want_leave(&rt));
        assert!(!railway_add_person(&mut rt, actor, None, 0, 0, &mut coll, &mut backend).unwrap());
        assert!(railway_add_person(
            &mut rt,
            actor,
            Some(person_frm),
            0,
            0,
            &mut coll,
            &mut backend
        )
        .unwrap());
        assert_eq!(rt.persons.len(), 1);
        assert_eq!(rt.person_colls.len(), 1);
        assert_eq!(rt.persons[0].should_keep_sitting, 3);
        assert_eq!(rt.persons[0].animation_number, 0);
        assert_eq!(backend.hidden, vec![person_frm]);

        assert!(railway_want_enter(&rt));
        assert!(!railway_want_leave(&rt));
        rt.persons[0].should_keep_sitting = 0;
        assert!(railway_want_leave(&rt));

        // Hidden vehicle reports false for both WantEnter and WantLeave.
        rt.visibility = game_init::RAILVIS_HIDDEN;
        assert!(!railway_want_enter(&rt));
        assert!(!railway_want_leave(&rt));

        // RemovePerson releases passenger and invokes callback with !metro == true.
        let mut freed = Vec::new();
        assert!(
            railway_remove_person(&mut rt, person_frm, &mut coll, |f, is_tram| {
                freed.push((f, is_tram));
                Ok::<(), ()>(())
            })
            .unwrap()
        );
        assert!(rt.persons.is_empty());
        assert_eq!(freed, vec![(person_frm, true)]);
    }

    struct MockTrafficAiBackend {
        pos: RailVec3,
        dir: RailVec3,
        linked_to: Option<FrameKey>,
        freed: Vec<(FrameKey, bool)>,
        anim_time: (u32, u32),
        woman: bool,
    }
    impl RailHumanAnimBackend for MockTrafficAiBackend {
        type Error = &'static str;
        fn set_anim(
            &mut self,
            _m: &mut AnimationMachine,
            _d: &RailAnimDef,
        ) -> Result<(), Self::Error> {
            Ok(())
        }
        fn tick_anim(&mut self, _m: &mut AnimationMachine, _t: u32) -> Result<u32, Self::Error> {
            Ok(game_init::ANIMTICK_END)
        }
        fn tick_and_update_frame(&mut self, _f: FrameKey, _t: u32) -> Result<(), Self::Error> {
            Ok(())
        }
    }
    impl RailwayTrafficAiBackend for MockTrafficAiBackend {
        fn get_frame_pos(&self, _f: FrameKey) -> Result<RailVec3, Self::Error> {
            Ok(self.pos)
        }
        fn get_frame_world_pos(&self, _f: FrameKey) -> Result<RailVec3, Self::Error> {
            Ok(self.pos)
        }
        fn get_frame_dir(&self, _f: FrameKey) -> Result<RailVec3, Self::Error> {
            Ok(self.dir)
        }
        fn get_frame_world_dir(&self, _f: FrameKey) -> Result<RailVec3, Self::Error> {
            Ok(self.dir)
        }
        fn get_frame_world_matrix(&self, _f: FrameKey) -> Result<SMatrix, Self::Error> {
            Ok(SMatrix::identity())
        }
        fn set_frame_pos(&mut self, _f: FrameKey, pos: RailVec3) -> Result<(), Self::Error> {
            self.pos = pos;
            Ok(())
        }
        fn set_frame_dir(&mut self, _f: FrameKey, dir: RailVec3) -> Result<(), Self::Error> {
            self.dir = dir;
            Ok(())
        }
        fn update_frame(&mut self, _f: FrameKey) -> Result<(), Self::Error> {
            Ok(())
        }
        fn link_frame_to_parent(
            &mut self,
            _c: FrameKey,
            parent: Option<FrameKey>,
        ) -> Result<(), Self::Error> {
            self.linked_to = parent;
            Ok(())
        }
        fn set_frame_sector(&mut self, _f: FrameKey) -> Result<(), Self::Error> {
            Ok(())
        }
        fn recompile_anim_matrix(
            &mut self,
            _m: &mut AnimationMachine,
            _mat: &SMatrix,
        ) -> Result<(), Self::Error> {
            Ok(())
        }
        fn active_anim_time(&self, _m: &AnimationMachine) -> Result<(u32, u32), Self::Error> {
            Ok(self.anim_time)
        }
        fn test_line_in_vehicle(
            &mut self,
            _w: usize,
            from: RailVec3,
            _d: RailVec3,
            _fl: u32,
        ) -> Result<Option<RailVec3>, Self::Error> {
            Ok(Some([from[0], 0.0, from[2]]))
        }
        fn is_woman(&self, _f: FrameKey) -> Result<bool, Self::Error> {
            Ok(self.woman)
        }
        fn dying_neck_foot_in_parent(
            &self,
            _f: FrameKey,
        ) -> Result<Option<(RailVec3, RailVec3)>, Self::Error> {
            Ok(Some(([2.5, 1.5, 0.0], [1.5, 0.0, 0.0])))
        }
        fn get_hr_bound_volume(&self, _f: FrameKey) -> Result<MeshBoundVolume, Self::Error> {
            Ok(MeshBoundVolume::CONSTRUCTOR)
        }
        fn frame_reference(&self, frame: FrameKey) -> FrameReferenceId {
            FrameReferenceId::from_existing(frame.0)
        }
        fn add_free_person(&mut self, frame: FrameKey, is_tram: bool) -> Result<(), Self::Error> {
            self.freed.push((frame, is_tram));
            Ok(())
        }
        fn rnd(&mut self, _bound: u32) -> u32 {
            0
        }
    }

    #[test]
    fn rva_845f0_traffic_ai_full_board_sit_alight_and_death_lifecycle() {
        let mut globals = RailwayGlobalState::new();
        let mut rt = railway_construct(&mut globals);
        rt.num_wagons = 0;
        rt.metro = false;
        rt.center_z = 0.0;
        rt.bound.bbox = [[-1.5, 0.0, -4.0], [1.5, 2.5, 4.0]];
        rt.entries.add_entry(RailEntry {
            inner_pos: [1.0, 0.0, 1.0],
            outer_pos: [2.0, 0.0, 1.0],
        });
        rt.seats.add_row(RailSeatRow {
            start: [1.0, 0.0, 0.5],
            end: [1.0, 0.0, 2.5],
            ..Default::default()
        });
        rt.seats.init(0);

        let main = FrameKey(10);
        let p_frm = FrameKey(500);
        let mut p = RailHuman::new();
        p.state = game_init::RH_CHOOSE_ENTRY;
        p.frame_model = Some(p_frm);
        p.anim_container = Some(crate::animation_blending::init_model_machine(None));
        p.should_keep_sitting = 1;
        p.animation_number = 0;
        p.wagon_index = 0;
        rt.persons.push(p);

        let mut coll = GameCollision::default();
        let mut backend = MockTrafficAiBackend {
            pos: [2.0, 0.0, 1.0],
            dir: [-1.0, 0.0, 0.0],
            linked_to: None,
            freed: Vec::new(),
            anim_time: (800, 1000),
            woman: true,
        };
        let main_mat = SMatrix::identity();

        // Advance passenger from RH_CHOOSE_ENTRY all the way to RH_SITTING.
        for _ in 0..32 {
            railway_traffic_ai(
                &mut rt,
                &mut globals,
                500,
                Some(main),
                &main_mat,
                &[],
                &mut coll,
                &mut backend,
            )
            .unwrap();
            if rt.persons[0].state == game_init::RH_SITTING {
                break;
            }
        }
        assert_eq!(rt.persons[0].state, game_init::RH_SITTING);
        assert_eq!(
            rt.persons[0].new_animation_number,
            game_init::RANIM_ZEN_SALSEZ
        );
        assert_eq!(backend.linked_to, Some(main));
        assert_eq!(rt.lock_count, 0);

        // Trigger alighting (should_keep_sitting = 0) and run until removed & freed.
        rt.persons[0].should_keep_sitting = 0;
        for _ in 0..32 {
            railway_traffic_ai(
                &mut rt,
                &mut globals,
                500,
                Some(main),
                &main_mat,
                &[],
                &mut coll,
                &mut backend,
            )
            .unwrap();
            if rt.persons.is_empty() {
                break;
            }
        }
        assert!(rt.persons.is_empty());
        assert_eq!(backend.freed, vec![(p_frm, true)]);
        assert_eq!(rt.lock_count, 0);

        // Verify RH_DYING clamps neck inside vehicle bbox and transitions driver to RH_DRIVER_DEAD.
        rt.driver_in_persons = true;
        rt.driver.frame_model = Some(FrameKey(600));
        rt.driver.anim_container = Some(crate::animation_blending::init_model_machine(None));
        rt.driver.state = game_init::RH_DYING;
        backend.pos = [1.0, 0.0, 0.0];
        railway_traffic_ai(
            &mut rt,
            &mut globals,
            100,
            Some(main),
            &main_mat,
            &[],
            &mut coll,
            &mut backend,
        )
        .unwrap();
        assert_eq!(rt.driver.state, game_init::RH_DRIVER_DEAD);
        assert!(backend.pos[0] < 1.0);
    }
}
