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
use crate::frame_sound::SoundKey;
use crate::frame_transform::FrameKey;
use crate::game_collision::{DynamicCollisionKey, DynamicCollisionObject};
use crate::native_transform::{vector_length, SMatrix};
use crate::script_scheduler::ActorReferenceId;
use crate::using_object::UsingObjects;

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

fn vec3_square(v: [f32; 3]) -> f32 {
    v[0] * v[0] + v[1] * v[1] + v[2] * v[2]
}

fn vec3_normalize(v: [f32; 3]) -> [f32; 3] {
    let len = vector_length(v);
    if len > 0.0 {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        [0.0; 3]
    }
}

/// Helper matching `C_railway::GetNearestVagon` (`0x492d60`,
/// `mafia-re/game/vehicles/C_railway.cpp:3486-3502`): returns `0` for the main
/// vehicle or `1..=num_wagons` for the wagon whose position is nearest to `point`.
fn nearest_vagon(runtime: &RailwayRuntimeState, point: [f32; 3]) -> u32 {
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
        // C_railway::GetInnerEntry (0x495ab0, C_railway.cpp:4139-4162).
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
        return Some(RailwayEntryResult {
            pos: out_pos,
            dir,
            wagon: actor.wagon,
        });
    }

    // C_railway::GetOuterEntry (0x495280, C_railway.cpp:4048-4102).
    let wagon = nearest_vagon(runtime, actor.pos);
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
}
