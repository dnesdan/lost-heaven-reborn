//! `C_traffic_car` derived storage, runtime pool, and simulation lifecycle (kind 12).
//!
//! Game.exe SHA25608398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27;
//! constructor VA0x4aa7a0, Init0x4aa860, LoadData0x4aad20,
//! vtable VA0x624c98, 0x26c bytes (PS2's 0x290). Actual PS2 SLUS_206.71
//! SHA256 adf4944c5cdac23fcc4e9af9ef3ec1ba6234497e57cec2af2ff1a7a15c62a46f
//! corroborates the class name only, not the PC member layout. Offsets below
//! are byte offsets into the derived object; the base C_actor occupies 0x70.
//! Member names are descriptive PC projections; no PS2 member layout is assumed.
//!
//! Ported from `mafia-re/game/vehicles/C_trf_c.{h,cpp}`: constructor stores,
//! `Scipni` 0x4aaa00, `DuplicateFrom` 0x4aab20, `SaveData` 0x4aabf0,
//! `LoadData` 0x4aad20, `AI` 0x4afc40, `Update` 0x4b5270, `GameInit` 0x4b54a0,
//! `GameDone` 0x4b8010, `Corovacka` 0x4b8480, `GetParkingCars` 0x4b8540,
//! `ChlupatejVystrik` 0x4b9560, `MafianVystrik` 0x4b9580,
//! `IsPossibleColl` 0x4ba9c0, `Hit` 0x4baad0, `TakATedSiVasKupim_Vsecky`
//! (`RemoveAllCars`) 0x4bad80, `VypraskeeeKaaaru` (`RemoveCar`) 0x4bbe90,
//! `SaveGameGetSize` 0x4bc150, `SaveGameSave` 0x4bc160, `SaveGameLoad` 0x4bc190.

#![forbid(unsafe_code)]

#[path = "ai_driver.rs"]
pub mod driver;

use crate::actor_world::{ACTSTATE_ACTIVE, ACTSTATE_NONE};
use crate::frame_transform::FrameKey;
use crate::mission_options::{OPTION_HIGH, OPTION_LOW, OPTION_MEDIUM};
use crate::native_precision::{add, div, mul, sqrt, sub};
use crate::native_transform::ftol_low_word;
use crate::script_scheduler::ActorReferenceId;

/// Actual untouched allocation bytes of one 0x26c-byte traffic-car object.
/// Pointer words overwritten by construction are not promoted into owners.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrafficCarSeed {
    pub bytes_00_26b: [u8; 0x26c],
}

/// Owned traffic-car bytes after construction. Words the constructor stores
/// are observable state, not interpreted native pointers: their only admitted
/// readers are the documented Init/LoadData offsets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrafficCarState {
    bytes: [u8; 0x26c],
    elements: Vec<u8>,
}

impl TrafficCarState {
    pub(crate) fn allocation(seed: TrafficCarSeed) -> Self {
        Self {
            bytes: seed.bytes_00_26b,
            elements: Vec::new(),
        }
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Retained per-element records (0x20 bytes each): a NUL-terminated name
    /// plus flag words. Meanings are uninterpreted; the bytes round-trip for
    /// a future effect owner.
    pub fn elements(&self) -> &[u8] {
        &self.elements
    }

    pub fn element_count(&self) -> usize {
        self.elements.len() / 0x20
    }

    fn put_word(&mut self, offset: usize, value: u32) {
        self.bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn word(&self, offset: usize) -> u32 {
        u32::from_le_bytes(
            self.bytes[offset..offset + 4]
                .try_into()
                .expect("traffic word"),
        )
    }

    /// Original constructor body in dependency order: base C_actor
    /// construction runs first (owned by the caller through construct_base),
    /// then the zeroed words and the three float words (180.0/150.0/170.0 at
    /// +0x224/+0x228/+0x22c). The three unit floats go to shared game-global
    /// storage (see [`TrafficTuning`]).
    pub(crate) fn complete_constructor(&mut self) {
        for offset in [0x220, 0x21c, 0x234, 0x238] {
            self.put_word(offset, 0);
        }
        self.put_word(0x224, 0x43340000);
        self.put_word(0x228, 0x43160000);
        self.put_word(0x22c, 0x432a0000);
    }

    pub(crate) fn put_load_word(&mut self, offset: usize, value: u32) {
        self.put_word(offset, value);
    }

    /// Speed word at +0x224 selected by every LoadData version.
    pub fn speed_word(&self) -> u32 {
        self.word(0x224)
    }

    /// Element-count word at +0x238 read by every LoadData version.
    pub fn count_word(&self) -> u32 {
        self.word(0x238)
    }

    /// Working-name getter for the DuplicateFrom word at +0x21c.
    /// No RVA claimed: the original reads the word directly in
    /// DuplicateFrom/SaveData with no standalone C_traffic_car::Get*
    /// FUNCTION copy (mafia-re 113b5b6 game/vehicles/C_trf_c.h:68).
    pub fn field_21c_word(&self) -> u32 {
        self.word(0x21c)
    }

    /// Working-name getter for the reserved word at +0x220.
    /// No RVA claimed: the original zeroes the word in the constructor with
    /// no standalone C_traffic_car::Get* FUNCTION copy (mafia-re 113b5b6
    /// game/vehicles/C_trf_c.h:69).
    pub fn reserved_220_word(&self) -> u32 {
        self.word(0x220)
    }

    /// Working-name getter for the DuplicateFrom word at +0x228.
    /// No RVA claimed: the original reads the word directly in
    /// DuplicateFrom/SaveData with no standalone C_traffic_car::Get*
    /// FUNCTION copy (mafia-re 113b5b6 game/vehicles/C_trf_c.h:71).
    pub fn tuning_228_word(&self) -> u32 {
        self.word(0x228)
    }

    /// Working-name getter for the DuplicateFrom word at +0x22c.
    /// No RVA claimed: the original reads the word directly in
    /// DuplicateFrom/SaveData with no standalone C_traffic_car::Get*
    /// FUNCTION copy (mafia-re 113b5b6 game/vehicles/C_trf_c.h:72).
    pub fn tuning_22c_word(&self) -> u32 {
        self.word(0x22c)
    }

    /// Working-name getter for the reserved word at +0x230.
    /// No RVA claimed: the original leaves the word untouched with no
    /// standalone C_traffic_car::Get* FUNCTION copy (mafia-re 113b5b6
    /// game/vehicles/C_trf_c.h:73 unknown_230).
    pub fn reserved_230_word(&self) -> u32 {
        self.word(0x230)
    }

    /// Working-name read of the untouched tail at +0x23c (0x30 bytes).
    /// No RVA claimed: the original leaves `unknown_23c` untouched with no
    /// standalone C_traffic_car::Get* FUNCTION copy (mafia-re 113b5b6
    /// game/vehicles/C_trf_c.h:77; C_trf_c.cpp:73-90 copies only
    /// +0x21c/+0x224/+0x228/+0x22c plus the counted name records).
    pub fn tail_23c_bytes(&self) -> &[u8] {
        &self.bytes[TRAFFIC_TAIL_23C_OFFSET..TRAFFIC_TAIL_23C_OFFSET + TRAFFIC_TAIL_23C_LEN]
    }

    /// Working-name indexed word read of the untouched tail at +0x23c.
    /// No RVA claimed: the original reads no tail word through a standalone
    /// C_traffic_car::Get* FUNCTION copy (mafia-re 113b5b6
    /// game/vehicles/C_trf_c.h:77). Index counts 4-byte little-endian words
    /// from the tail start; out-of-range indices yield None.
    pub fn tail_23c_word_at(&self, index: usize) -> Option<u32> {
        let offset = TRAFFIC_TAIL_23C_OFFSET.checked_add(index.checked_mul(4)?)?;
        if offset.checked_add(4)? > TRAFFIC_TAIL_23C_OFFSET + TRAFFIC_TAIL_23C_LEN {
            return None;
        }
        Some(u32::from_le_bytes(
            self.bytes[offset..offset + 4].try_into().ok()?,
        ))
    }

    /// Working-name presence query over the counted name records.
    /// No RVA claimed: the original tests `num_names` directly with no
    /// standalone C_traffic_car::Get* FUNCTION copy (mafia-re 113b5b6
    /// game/vehicles/C_trf_c.h:74-76, C_trf_c.cpp:85-86).
    pub fn has_names(&self) -> bool {
        !self.elements.is_empty()
    }

    /// Working-name total size of the counted name payload in bytes.
    /// No RVA claimed: the original sizes `TRAFFIC_NAME_SIZE * num_names`
    /// inline with no standalone C_traffic_car::Get* FUNCTION copy
    /// (mafia-re 113b5b6 game/vehicles/C_trf_c.cpp:87).
    pub fn names_byte_len(&self) -> usize {
        self.elements.len()
    }

    /// Working-name indexed read of one copied 0x20-byte name record.
    /// No RVA claimed: the original indexes the name array per record with
    /// no standalone C_traffic_car::Get* FUNCTION copy (mafia-re 113b5b6
    /// game/vehicles/C_trf_c.cpp:88-89).
    pub fn name_record_at(&self, index: usize) -> Option<[u8; TRAFFIC_NAME_SIZE]> {
        let start = index.checked_mul(TRAFFIC_NAME_SIZE)?;
        let bytes = self
            .elements
            .get(start..start.checked_add(TRAFFIC_NAME_SIZE)?)?;
        let mut record = [0u8; TRAFFIC_NAME_SIZE];
        record.copy_from_slice(bytes);
        Some(record)
    }

    /// Working-name setter for the DuplicateFrom word at +0x21c.
    /// No RVA claimed: the original writes the word directly in
    /// DuplicateFrom with no standalone C_traffic_car::Set* FUNCTION copy
    /// (mafia-re 113b5b6 game/vehicles/C_trf_c.cpp:78, C_trf_c.h:68).
    pub fn set_field_21c_word(&mut self, value: u32) {
        self.put_word(0x21c, value);
    }

    /// Working-name setter for the speed word at +0x224.
    /// No RVA claimed: the original writes the word directly in
    /// DuplicateFrom with no standalone C_traffic_car::Set* FUNCTION copy
    /// (mafia-re 113b5b6 game/vehicles/C_trf_c.cpp:79, C_trf_c.h:70).
    pub fn set_speed_word(&mut self, value: u32) {
        self.put_word(0x224, value);
    }

    /// Working-name setter for the tuning word at +0x228.
    /// No RVA claimed: the original writes the word directly in
    /// DuplicateFrom with no standalone C_traffic_car::Set* FUNCTION copy
    /// (mafia-re 113b5b6 game/vehicles/C_trf_c.cpp:81, C_trf_c.h:71).
    pub fn set_tuning_228_word(&mut self, value: u32) {
        self.put_word(0x228, value);
    }

    /// Working-name setter for the tuning word at +0x22c.
    /// No RVA claimed: the original writes the word directly in
    /// DuplicateFrom with no standalone C_traffic_car::Set* FUNCTION copy
    /// (mafia-re 113b5b6 game/vehicles/C_trf_c.cpp:82, C_trf_c.h:72).
    pub fn set_tuning_22c_word(&mut self, value: u32) {
        self.put_word(0x22c, value);
    }

    /// Working-name setter for the name-count word at +0x238.
    /// No RVA claimed: the original copies `num_names` directly in
    /// DuplicateFrom with no standalone C_traffic_car::Set* FUNCTION copy
    /// (mafia-re 113b5b6 game/vehicles/C_trf_c.cpp:85, C_trf_c.h:76).
    /// This writes the word only; the element bytes stay owned separately
    /// and are replaced through `replace_elements`.
    pub fn set_count_word(&mut self, value: u32) {
        self.put_word(0x238, value);
    }

    pub(crate) fn replace_elements(&mut self, elements: Vec<u8>) {
        self.elements = elements;
    }
}

/// Shared traffic tuning words written by traffic-car construction (three unit
/// floats) and Init (one word copy). Later writes overwrite earlier ones,
/// matching the native static storage; traffic effects (unimplemented) read
/// these back.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrafficTuning {
    pub unit_floats: [u32; 3],
    pub copy_source: u32,
    pub copy_target: u32,
}

impl TrafficTuning {
    pub(crate) fn construction_defaults() -> Self {
        Self {
            unit_floats: [0x3f800000, 0x3f800000, 0x3f800000],
            copy_source: 0,
            copy_target: 0,
        }
    }

    pub(crate) fn init_copy(&mut self) {
        self.copy_target = self.copy_source;
    }

    /// Element coefficient at PC 0x63d7fc (`elems_coefff`, PS2 name).
    pub fn elems_coeff_bits(&self) -> u32 {
        self.unit_floats[0]
    }

    /// Mafia coefficient at PC 0x63d800 (`mafian_coefff`, PS2 name).
    pub fn mafian_coeff_bits(&self) -> u32 {
        self.unit_floats[1]
    }

    /// Police coefficient at PC 0x63d804 (`police_coefff`, PS2 name).
    pub fn police_coeff_bits(&self) -> u32 {
        self.unit_floats[2]
    }

    /// Working-name setter for the elems coefficient word (PC 0x63d7fc).
    /// No RVA claimed: the original writes the static directly with no
    /// standalone C_traffic_car::Set* FUNCTION copy (mafia-re 113b5b6
    /// game/vehicles/C_trf_c.h:93-94).
    pub fn set_elems_coeff_bits(&mut self, bits: u32) {
        self.unit_floats[0] = bits;
    }

    /// Working-name setter for the mafian coefficient word (PC 0x63d800).
    /// No RVA claimed: the original writes the static directly with no
    /// standalone C_traffic_car::Set* FUNCTION copy (mafia-re 113b5b6
    /// game/vehicles/C_trf_c.h:93-94).
    pub fn set_mafian_coeff_bits(&mut self, bits: u32) {
        self.unit_floats[1] = bits;
    }

    /// Working-name setter for the police coefficient word (PC 0x63d804).
    /// No RVA claimed: the original writes the static directly with no
    /// standalone C_traffic_car::Set* FUNCTION copy (mafia-re 113b5b6
    /// game/vehicles/C_trf_c.h:93-94).
    pub fn set_police_coeff_bits(&mut self, bits: u32) {
        self.unit_floats[2] = bits;
    }

    /// Working-name setter for the Init copy source word.
    /// No RVA claimed: the original Init copies the word directly with no
    /// standalone C_traffic_car::Set* FUNCTION copy (mafia-re 113b5b6
    /// game/vehicles/C_trf_c.cpp:59-64 stub context).
    pub fn set_copy_source(&mut self, value: u32) {
        self.copy_source = value;
    }

    /// Working-name getter for the Init copy source word.
    /// No RVA claimed: the original reads the word directly with no
    /// standalone C_traffic_car::Get* FUNCTION copy (mafia-re 113b5b6
    /// game/vehicles/C_trf_c.h:93-94 context).
    pub fn copy_source_bits(&self) -> u32 {
        self.copy_source
    }

    /// Working-name getter for the Init copy target word.
    /// No RVA claimed: the original reads the word directly with no
    /// standalone C_traffic_car::Get* FUNCTION copy (mafia-re 113b5b6
    /// game/vehicles/C_trf_c.h:93-94 context).
    pub fn copy_target_bits(&self) -> u32 {
        self.copy_target
    }
}

/// Static traffic count at PC 0x63d810 (`count`, descriptive name).
/// `DecrementCount` 0x4b9560 decrements and clamps at zero.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TrafficCarCount(pub i32);

impl TrafficCarCount {
    pub const fn new(value: i32) -> Self {
        Self(value)
    }

    pub const fn value(self) -> i32 {
        self.0
    }

    /// Original `C_traffic_car::DecrementCount`: `--count; if (count < 0)
    /// count = 0;`.
    pub fn decrement(&mut self) {
        self.0 = self.0.wrapping_sub(1);
        if self.0 < 0 {
            self.0 = 0;
        }
    }

    /// Working-name emptiness query over the static count word (PC 0x63d810).
    /// No RVA claimed: the original has no standalone IsEmpty FUNCTION copy;
    /// callers test the count word directly (mafia-re 113b5b6
    /// game/vehicles/C_trf_c.cpp:35-39 DecrementCount context).
    pub const fn is_empty(self) -> bool {
        self.0 <= 0
    }
}

/// Save-game tag for `C_traffic_car::SaveGameSave` 0x4bc160 /
/// `SaveGameLoad` 0x4bc190: u16 value 1 after the base `C_actor` payload.
pub const TRAFFIC_SAVEGAME_TAG: u16 = 1;

/// Save-game tag mismatch, preserving the observed tag bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrafficSaveGameError {
    Truncated { expected: usize, observed: usize },
    UnexpectedTag { expected: u16, observed: u16 },
}

pub fn encode_traffic_savegame_tag() -> [u8; 2] {
    TRAFFIC_SAVEGAME_TAG.to_le_bytes()
}

pub fn decode_traffic_savegame_tag(bytes: &[u8]) -> Result<(), TrafficSaveGameError> {
    if bytes.len() < 2 {
        return Err(TrafficSaveGameError::Truncated {
            expected: 2,
            observed: bytes.len(),
        });
    }
    let observed = u16::from_le_bytes([bytes[0], bytes[1]]);
    if observed != TRAFFIC_SAVEGAME_TAG {
        return Err(TrafficSaveGameError::UnexpectedTag {
            expected: TRAFFIC_SAVEGAME_TAG,
            observed,
        });
    }
    Ok(())
}

/// Name record size for `SaveData` 0x4aabf0 (`TRAFFIC_NAME_SIZE`, mafia-re name).
pub const TRAFFIC_NAME_SIZE: usize = 0x20;
/// Byte offset of the untouched tail (`unknown_23c`, mafia-re name).
pub const TRAFFIC_TAIL_23C_OFFSET: usize = 0x23c;
/// Byte length of the untouched tail (0x26c - 0x23c).
pub const TRAFFIC_TAIL_23C_LEN: usize = 0x30;
/// Version word written by `SaveData` 0x4aabf0.
pub const TRAFFIC_SAVEDATA_VERSION: u32 = 5;

/// Savegame payload of `C_traffic_car::SaveData`: version 5, the three
/// tuning words (+0x224/+0x228/+0x22c), field +0x21c, the name count and the
/// counted `TRAFFIC_NAME_SIZE` records. Offsets name PC derived fields;
/// values stay opaque words except for the counted layout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrafficSaveData {
    pub tuning_224: u32,
    pub tuning_228: u32,
    pub tuning_22c: u32,
    pub field_21c: u32,
    pub names: Vec<[u8; TRAFFIC_NAME_SIZE]>,
}

impl TrafficSaveData {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(20 + self.names.len() * TRAFFIC_NAME_SIZE);
        out.extend_from_slice(&TRAFFIC_SAVEDATA_VERSION.to_le_bytes());
        out.extend_from_slice(&self.tuning_224.to_le_bytes());
        out.extend_from_slice(&self.tuning_228.to_le_bytes());
        out.extend_from_slice(&self.tuning_22c.to_le_bytes());
        out.extend_from_slice(&self.field_21c.to_le_bytes());
        let count = u32::try_from(self.names.len()).unwrap_or(u32::MAX);
        out.extend_from_slice(&count.to_le_bytes());
        for name in &self.names {
            out.extend_from_slice(name);
        }
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<(Self, usize), TrafficSaveGameError> {
        if bytes.len() < 24 {
            return Err(TrafficSaveGameError::Truncated {
                expected: 24,
                observed: bytes.len(),
            });
        }
        let version = u32::from_le_bytes(bytes[0..4].try_into().unwrap());
        if version != TRAFFIC_SAVEDATA_VERSION {
            return Err(TrafficSaveGameError::UnexpectedTag {
                expected: TRAFFIC_SAVEDATA_VERSION as u16,
                observed: version as u16,
            });
        }
        let tuning_224 = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
        let tuning_228 = u32::from_le_bytes(bytes[8..12].try_into().unwrap());
        let tuning_22c = u32::from_le_bytes(bytes[12..16].try_into().unwrap());
        let field_21c = u32::from_le_bytes(bytes[16..20].try_into().unwrap());
        let count = u32::from_le_bytes(bytes[20..24].try_into().unwrap()) as usize;
        let needed = 24usize.saturating_add(count.saturating_mul(TRAFFIC_NAME_SIZE));
        if bytes.len() < needed {
            return Err(TrafficSaveGameError::Truncated {
                expected: needed,
                observed: bytes.len(),
            });
        }
        let mut names = Vec::with_capacity(count);
        for i in 0..count {
            let start = 24 + i * TRAFFIC_NAME_SIZE;
            let mut record = [0u8; TRAFFIC_NAME_SIZE];
            record.copy_from_slice(&bytes[start..start + TRAFFIC_NAME_SIZE]);
            names.push(record);
        }
        Ok((
            Self {
                tuning_224,
                tuning_228,
                tuning_22c,
                field_21c,
                names,
            },
            needed,
        ))
    }
}

/// `C_traffic_car::TakATedSiVasKupim_Vsecky` (`RemoveAllCars`) GAME VA `0x4bad80`,
/// RVA `0xbad80` (`mafia-re/game/vehicles/C_trf_c.cpp:3960-3969`).
pub const REMOVE_ALL_CARS_ENTRY: u32 = 0x4bad80;
/// `C_traffic_car::VypraskeeeKaaaru` (`RemoveCar`) GAME VA `0x4bbe90`,
/// RVA `0xbbe90` (`mafia-re/game/vehicles/C_trf_c.cpp:4173-4238`).
pub const REMOVE_CAR_ENTRY: u32 = 0x4bbe90;
/// `C_traffic_car::Scipni` GAME VA `0x4aaa00`, RVA `0xaaa00`
/// (`mafia-re/game/vehicles/C_trf_c.cpp:141-165`).
pub const SCIPNI_ENTRY: u32 = 0x4aaa00;

/// Vehicle body-collision detail flag (`VEHDETAIL_BODY_COLLS`, `C_Vehicle.h:342`).
pub const TRAFFIC_VEHDETAIL_BODY_COLLS: u32 = 0x10;
/// Human exit-vehicle action code (`HUMAN_USE_OUT`, `C_human.h:336`).
pub const TRAFFIC_HUMAN_USE_OUT: u32 = 2;
/// AI spawn/cull cadence in ms (`C_trf_c.cpp:1725`).
pub const TRAFFIC_SPAWN_PERIOD_MS: u32 = 350;
/// AI parking lane-change cadence in ms (`C_trf_c.cpp:1785`).
pub const TRAFFIC_LANE_CHANGE_PERIOD_MS: u32 = 5000;
/// Sound visibility squared-distance cutoffs by `game_effects` (`C_trf_c.cpp:1728-1733`).
pub const TRAFFIC_SOUND_RANGE_LOW: f32 = 3600.0;
pub const TRAFFIC_SOUND_RANGE_MEDIUM: f32 = 10_000.0;
pub const TRAFFIC_SOUND_RANGE_HIGH: f32 = 19_600.0;
/// Squared distance from player under which `VEHDETAIL_BODY_COLLS` is enabled (`C_trf_c.cpp:2035`).
pub const TRAFFIC_NEAR_PLAYER_DIST_SQ: f32 = 64.0;
/// Speed threshold below which mafia chase occupants exit (`C_trf_c.cpp:2755`).
pub const TRAFFIC_MAFIAN_EXIT_SPEED: f32 = 0.5;
/// Road near-node marker bit (`NEARNODE_FLAG`, `road_web.h:111`).
pub const TRAFFIC_NEARNODE_FLAG: u16 = 0x8000;

/// Backend hooks for [`remove_car`] (`C_traffic_car::VypraskeeeKaaaru`
/// `0x4bbe90`, `mafia-re/game/vehicles/C_trf_c.cpp:4173-4238`).
pub trait TrafficRemoveCarBackend {
    /// Equivalent of `act_mission->GetGame()->DelDriverMan(model)`.
    fn del_driver_man(&mut self, model: FrameKey);
    /// Equivalent of `model->LinkTo(NULL, 0); model->Release();`.
    fn unlink_and_release_frame(&mut self, model: FrameKey);
}

/// Backend hooks for [`scipni`] (`C_traffic_car::Scipni` `0x4aaa00`,
/// `mafia-re/game/vehicles/C_trf_c.cpp:141-165`).
pub trait TrafficScipniBackend {
    /// Equivalent of `act_mission->GetGame()->IsNightMission()`.
    fn is_night_mission(&self) -> bool;
    /// Equivalent of `car->GetUpperCollOn()`.
    fn get_upper_coll_on(&self, car: u32) -> bool;
    /// Equivalent of `car->SetMainLights(on)`.
    fn set_main_lights(&mut self, car: u32, on: bool);
    /// Equivalent of `car->SetDynamicCollsOn(on, upper)`.
    fn set_dynamic_colls_on(&mut self, car: u32, on: bool, upper: bool);
    /// Equivalent of `frame->SetOn(on)`.
    fn set_frame_on(&mut self, frame: u32, on: bool);
    /// Equivalent of `frame->Update()`.
    fn update_frame(&mut self, frame: u32);
    /// Equivalent of `car->Update(time_ms)`.
    fn update_car(&mut self, car: u32, time_ms: u32);
}

/// Original `C_traffic_car::TakATedSiVasKupim_Vsecky` (`RemoveAllCars`), GAME
/// RVA `0xbad80` (VA `0x4bad80`; `mafia-re/game/vehicles/C_trf_c.cpp:3960-3969`):
/// deactivates every active external (`elem->active && elem->external`) traffic
/// slot via `deactivate_elem(runtime, slot_index, false)`. Returns the number
/// of slots deactivated.
pub fn remove_all_cars<F>(runtime: &mut TrafficCarRuntime, mut deactivate_elem: F) -> usize
where
    F: FnMut(&mut TrafficCarRuntime, usize, bool),
{
    let count = runtime.num_elems.min(runtime.elems.len());
    let mut removed = 0usize;
    for i in 0..count {
        let should_deactivate = runtime
            .element_at(i)
            .is_some_and(|elem| elem.active && elem.external);
        if should_deactivate {
            deactivate_elem(runtime, i, false);
            removed += 1;
        }
    }
    removed
}

/// Original `C_traffic_car::VypraskeeeKaaaru` (`RemoveCar`), GAME RVA `0xbbe90`
/// (VA `0x4bbe90`; `mafia-re/game/vehicles/C_trf_c.cpp:4173-4238`): removes
/// `actor` from `statics.v_elems_external` if present (deleting its driver and
/// driver/passenger models and swap-removing the entry), otherwise searches
/// `runtime.elems[0..num_elems]` in reverse, tears down the matching element's
/// driver and models, clears the slot, and swap-removes matching entries from
/// `statics.v_elems`. Returns `true` if the car was found and removed.
pub fn remove_car<B: TrafficRemoveCarBackend>(
    runtime: &mut TrafficCarRuntime,
    statics: &mut TrafficCarStatics,
    actor: ActorReferenceId,
    backend: &mut B,
) -> bool {
    for i in (0..statics.v_elems_external.len()).rev() {
        if statics.v_elems_external[i].car == Some(actor) {
            let mut elem = statics.v_elems_external.swap_remove(i);
            elem.driver = None;
            if let Some(driver_model) = elem.driver_model.take() {
                backend.del_driver_man(driver_model);
                backend.unlink_and_release_frame(driver_model);
            }
            if let Some(passenger_model) = elem.passenger_model.take() {
                backend.del_driver_man(passenger_model);
                backend.unlink_and_release_frame(passenger_model);
            }
            return true;
        }
    }

    let limit = runtime.num_elems.min(runtime.elems.len());
    for j in (0..limit).rev() {
        let matches_actor = runtime
            .element_at(j)
            .is_some_and(|elem| elem.car == Some(actor));
        if matches_actor {
            if let Some(elem) = runtime.element_at_mut(j) {
                if elem.driver.is_some() {
                    elem.driver = None;
                    if let Some(driver_model) = elem.driver_model.take() {
                        backend.del_driver_man(driver_model);
                        backend.unlink_and_release_frame(driver_model);
                    }
                    if let Some(passenger_model) = elem.passenger_model.take() {
                        backend.del_driver_man(passenger_model);
                        backend.unlink_and_release_frame(passenger_model);
                    }
                    elem.active = false;
                }
            }
            runtime.elems[j] = None;
            let car_id = actor.identity();
            for k in (0..statics.v_elems.len()).rev() {
                if statics.v_elems[k].car == car_id {
                    statics.v_elems.swap_remove(k);
                }
            }
            return true;
        }
    }
    false
}

/// Original `C_traffic_car::Scipni`, GAME RVA `0xaaa00` (VA `0x4aaa00`;
/// `mafia-re/game/vehicles/C_trf_c.cpp:141-165`): sets `scipni_vcil = hide`,
/// then walks `v_elems` in reverse updating each traffic car's main lights
/// (turned off only on night missions when hiding; turned on unconditionally
/// when showing), dynamic collisions (preserving `GetUpperCollOn`), frame
/// visibility (`!hide`), frame update, and `car->Update(1)`. Returns the number
/// of traffic cars updated.
pub fn scipni<B: TrafficScipniBackend>(
    statics: &mut TrafficCarStatics,
    hide: bool,
    backend: &mut B,
) -> usize {
    statics.scipni_vcil = hide;
    let mut updated = 0usize;
    for slot in statics.v_elems.iter().rev() {
        if slot.is_empty() {
            continue;
        }
        let upper = backend.get_upper_coll_on(slot.car);
        if hide {
            if backend.is_night_mission() {
                backend.set_main_lights(slot.car, false);
            }
            backend.set_dynamic_colls_on(slot.car, false, upper);
        } else {
            backend.set_main_lights(slot.car, true);
            backend.set_dynamic_colls_on(slot.car, true, upper);
        }
        backend.set_frame_on(slot.frame, !hide);
        backend.update_frame(slot.frame);
        backend.update_car(slot.car, 1);
        updated += 1;
    }
    updated
}

/// One `C_traffic_car::S_ELEMENT` list slot (mafia-re game/vehicles/C_trf_c.h:56-61
/// at pin 113b5b6). Only the frame and car identities are admitted: both are
/// opaque native identities, never dereferenced on the host. The surrounding
/// unknown bytes carry no interpreted meaning and stay outside this contract.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TrafficListSlot {
    pub frame: u32,
    pub car: u32,
}

impl TrafficListSlot {
    /// Working-name frame-presence query over one `S_ELEMENT` slot.
    /// No RVA claimed: the original tests the `frame` member directly (NULL
    /// means none, as in `Corovacka`/`SebraliMiKaaaruSvine` returning NULL)
    /// with no standalone C_traffic_car::Get* FUNCTION copy (mafia-re
    /// 113b5b6 game/vehicles/C_trf_c.h:56-61, C_trf_c.cpp:180-192).
    pub fn has_frame(self) -> bool {
        self.frame != 0
    }

    /// Working-name car-presence query over one `S_ELEMENT` slot.
    /// No RVA claimed: the original tests the `car` member directly with no
    /// standalone C_traffic_car::Get* FUNCTION copy (mafia-re 113b5b6
    /// game/vehicles/C_trf_c.h:56-61, C_trf_c.cpp:180-192).
    pub fn has_car(self) -> bool {
        self.car != 0
    }

    /// Working-name emptiness query over one `S_ELEMENT` slot.
    /// No RVA claimed: both members are NULL with no standalone
    /// C_traffic_car::Get* FUNCTION copy (mafia-re 113b5b6
    /// game/vehicles/C_trf_c.h:56-61).
    pub fn is_empty(self) -> bool {
        self.frame == 0 && self.car == 0
    }

    /// Working-name occupancy query over one `S_ELEMENT` slot.
    /// No RVA claimed: either member set with no standalone
    /// C_traffic_car::Get* FUNCTION copy (mafia-re 113b5b6
    /// game/vehicles/C_trf_c.h:56-61). This is the negation of [`Self::is_empty`].
    pub fn is_occupied(self) -> bool {
        !self.is_empty()
    }
}

/// Owner of the two traffic-car lists: the parked cars (`v_elems_parking`,
/// GAME 0x63d834) and the traffic's cars (`v_elems`, GAME 0x63d844). Native
/// statics start empty; growth/shrink order is the caller's, this only owns
/// the slots the accessors below publish.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrafficCarLists {
    parking: Vec<TrafficListSlot>,
    elems: Vec<TrafficListSlot>,
}

impl TrafficCarLists {
    pub fn parking_cars(&self) -> &[TrafficListSlot] {
        &self.parking
    }

    pub fn parking_cars_mut(&mut self) -> &mut Vec<TrafficListSlot> {
        &mut self.parking
    }

    pub fn elems(&self) -> &[TrafficListSlot] {
        &self.elems
    }

    pub fn elems_mut(&mut self) -> &mut Vec<TrafficListSlot> {
        &mut self.elems
    }

    /// Working-name length query over the parked-car list (PC 0x63d834).
    /// No RVA claimed: the original uses std::vector::size directly with no
    /// standalone C_traffic_car::Get* FUNCTION copy (mafia-re 113b5b6
    /// game/vehicles/C_trf_c.h:64).
    pub fn parking_len(&self) -> usize {
        self.parking.len()
    }

    /// Working-name length query over the traffic-car list (PC 0x63d844).
    /// No RVA claimed: the original uses std::vector::size directly with no
    /// standalone C_traffic_car::Get* FUNCTION copy (mafia-re 113b5b6
    /// game/vehicles/C_trf_c.h:80-87).
    pub fn elems_len(&self) -> usize {
        self.elems.len()
    }

    /// Working-name emptiness query over the parked-car list.
    /// No RVA claimed: the original tests the vector directly with no
    /// standalone C_traffic_car::Get* FUNCTION copy.
    pub fn is_parking_empty(&self) -> bool {
        self.parking.is_empty()
    }

    /// Working-name emptiness query over the traffic-car list.
    /// No RVA claimed: the original tests the vector directly with no
    /// standalone C_traffic_car::Get* FUNCTION copy.
    pub fn is_elems_empty(&self) -> bool {
        self.elems.is_empty()
    }

    /// Working-name clear over the parked-car list.
    /// No RVA claimed: the original uses std::vector::clear directly with no
    /// standalone C_traffic_car::Set* FUNCTION copy.
    pub fn clear_parking(&mut self) {
        self.parking.clear();
    }

    /// Working-name clear over the traffic-car list.
    /// No RVA claimed: the original uses std::vector::clear directly with no
    /// standalone C_traffic_car::Set* FUNCTION copy.
    pub fn clear_elems(&mut self) {
        self.elems.clear();
    }

    /// Working-name indexed read over the parked-car list (PC 0x63d834).
    /// No RVA claimed: the original indexes the vector directly with no
    /// standalone C_traffic_car::Get* FUNCTION copy (mafia-re 113b5b6
    /// game/vehicles/C_trf_c.h:64).
    pub fn parking_car_at(&self, index: usize) -> Option<&TrafficListSlot> {
        self.parking.get(index)
    }

    /// Working-name indexed read over the traffic-car list (PC 0x63d844).
    /// No RVA claimed: the original indexes the vector directly with no
    /// standalone C_traffic_car::Get* FUNCTION copy (mafia-re 113b5b6
    /// game/vehicles/C_trf_c.h:80-87).
    pub fn elem_car_at(&self, index: usize) -> Option<&TrafficListSlot> {
        self.elems.get(index)
    }

    /// Working-name push onto the parked-car list.
    /// No RVA claimed: the original grows `v_elems_parking` with
    /// `std::vector::push_back` directly and offers no standalone
    /// C_traffic_car::Set* FUNCTION copy (mafia-re 113b5b6
    /// game/vehicles/C_trf_c.h:64,79).
    pub fn push_parking_slot(&mut self, slot: TrafficListSlot) {
        self.parking.push(slot);
    }

    /// Working-name push onto the traffic-car list.
    /// No RVA claimed: the original grows `v_elems` with
    /// `std::vector::push_back` directly and offers no standalone
    /// C_traffic_car::Set* FUNCTION copy (mafia-re 113b5b6
    /// game/vehicles/C_trf_c.h:80-87).
    pub fn push_elem_slot(&mut self, slot: TrafficListSlot) {
        self.elems.push(slot);
    }

    /// Working-name pop from the parked-car list.
    /// No RVA claimed: the original shrinks the vector directly with no
    /// standalone C_traffic_car::Get* FUNCTION copy (mafia-re 113b5b6
    /// game/vehicles/C_trf_c.h:64).
    pub fn pop_parking_slot(&mut self) -> Option<TrafficListSlot> {
        self.parking.pop()
    }

    /// Working-name pop from the traffic-car list.
    /// No RVA claimed: the original shrinks the vector directly with no
    /// standalone C_traffic_car::Get* FUNCTION copy (mafia-re 113b5b6
    /// game/vehicles/C_trf_c.h:80-87).
    pub fn pop_elem_slot(&mut self) -> Option<TrafficListSlot> {
        self.elems.pop()
    }

    /// Working-name order-swapping removal from the parked-car list.
    /// No RVA claimed: the original erases list entries directly with no
    /// standalone C_traffic_car::Set* FUNCTION copy (mafia-re 113b5b6
    /// game/vehicles/C_trf_c.h:64).
    pub fn swap_remove_parking(&mut self, index: usize) -> Option<TrafficListSlot> {
        if index >= self.parking.len() {
            return None;
        }
        Some(self.parking.swap_remove(index))
    }

    /// Working-name order-swapping removal from the traffic-car list.
    /// No RVA claimed: the original erases list entries directly with no
    /// standalone C_traffic_car::Set* FUNCTION copy (mafia-re 113b5b6
    /// game/vehicles/C_trf_c.h:80-87).
    pub fn swap_remove_elem(&mut self, index: usize) -> Option<TrafficListSlot> {
        if index >= self.elems.len() {
            return None;
        }
        Some(self.elems.swap_remove(index))
    }

    /// Working-name first-slot read over the parked-car list.
    /// No RVA claimed: the original reads `v_elems_parking` through
    /// `std::vector` front access directly with no standalone
    /// C_traffic_car::Get* FUNCTION copy (mafia-re 113b5b6
    /// game/vehicles/C_trf_c.h:64).
    pub fn parking_first(&self) -> Option<&TrafficListSlot> {
        self.parking.first()
    }

    /// Working-name last-slot read over the parked-car list.
    /// No RVA claimed: the original reads `v_elems_parking` through
    /// `std::vector` back access directly with no standalone
    /// C_traffic_car::Get* FUNCTION copy (mafia-re 113b5b6
    /// game/vehicles/C_trf_c.h:64).
    pub fn parking_last(&self) -> Option<&TrafficListSlot> {
        self.parking.last()
    }

    /// Working-name first-slot read over the traffic-car list.
    /// No RVA claimed: the original reads `v_elems` through `std::vector`
    /// front access directly with no standalone C_traffic_car::Get* FUNCTION
    /// copy (mafia-re 113b5b6 game/vehicles/C_trf_c.h:80-87).
    pub fn elem_first(&self) -> Option<&TrafficListSlot> {
        self.elems.first()
    }

    /// Working-name last-slot read over the traffic-car list.
    /// No RVA claimed: the original reads `v_elems` through `std::vector`
    /// back access directly with no standalone C_traffic_car::Get* FUNCTION
    /// copy (mafia-re 113b5b6 game/vehicles/C_trf_c.h:80-87).
    pub fn elem_last(&self) -> Option<&TrafficListSlot> {
        self.elems.last()
    }

    /// Working-name car-identity scan over the parked-car list.
    /// No RVA claimed: callers scan `v_elems_parking` inline with no
    /// standalone C_traffic_car::Get* FUNCTION copy (mafia-re 113b5b6
    /// game/vehicles/C_trf_c.h:64, C_trf_c.cpp:29-33).
    pub fn parking_contains_car(&self, car: u32) -> bool {
        self.parking.iter().any(|slot| slot.car == car)
    }

    /// Working-name car-identity scan over the traffic-car list.
    /// No RVA claimed: callers scan `v_elems` inline with no standalone
    /// C_traffic_car::Get* FUNCTION copy (mafia-re 113b5b6
    /// game/vehicles/C_trf_c.h:80-87, C_trf_c.cpp:82-87).
    pub fn elem_contains_car(&self, car: u32) -> bool {
        self.elems.iter().any(|slot| slot.car == car)
    }

    /// Working-name length clamp over the parked-car list.
    /// No RVA claimed: the original shrinks `v_elems_parking` through
    /// `std::vector` truncation directly with no standalone
    /// C_traffic_car::Set* FUNCTION copy (mafia-re 113b5b6
    /// game/vehicles/C_trf_c.h:64).
    pub fn truncate_parking(&mut self, len: usize) {
        self.parking.truncate(len);
    }

    /// Working-name length clamp over the traffic-car list.
    /// No RVA claimed: the original shrinks `v_elems` through `std::vector`
    /// truncation directly with no standalone C_traffic_car::Set* FUNCTION
    /// copy (mafia-re 113b5b6 game/vehicles/C_trf_c.h:80-87).
    pub fn truncate_elems(&mut self, len: usize) {
        self.elems.truncate(len);
    }
}

/// Original `C_traffic_car::GetParkingCars`, GAME RVA 0xb8540
/// (VA 0x4b8540; mafia-re game/vehicles/C_trf_c.cpp:29-33 at pin 113b5b6):
/// returns the parked-car list `v_elems_parking`, which
/// `C_traffic_generator::TryGoToAssHole` sends pedestrians to.
pub fn get_parking_cars(lists: &TrafficCarLists) -> &[TrafficListSlot] {
    lists.parking_cars()
}

/// Original `C_traffic_car::GetElems`, GAME RVA 0xa9ca0 (VA 0x4a9ca0;
/// mafia-re game/vehicles/C_trf_c.h:82-87 at pin 113b5b6): returns the
/// traffic's car list `v_elems`.
pub fn get_elems(lists: &TrafficCarLists) -> &[TrafficListSlot] {
    lists.elems()
}

/// Original `C_traffic_car::vfunc_38`, GAME RVA 0xab120 (VA 0x4ab120;
/// mafia-re game/vehicles/C_trf_c.cpp:106-110 at pin 113b5b6): the last
/// vtable slot; the body only returns false and reads no argument.
pub fn traffic_car_vfunc_38(_args: [i32; 12]) -> bool {
    false
}

/// Extra save-game bytes written by `C_traffic_car::SaveGameSave` past the
/// base `C_actor` payload (the u16 tag handled by
/// [`encode_traffic_savegame_tag`]).
pub const TRAFFIC_SAVE_GAME_EXTRA: i32 = 2;

/// Original `C_traffic_car::SaveGameGetSize`, GAME RVA 0xbc150
/// (VA 0x4bc150; mafia-re game/vehicles/C_trf_c.cpp:160-164 at pin 113b5b6):
/// the base size plus 2. 32-bit wrapping matches the native `int` addition.
pub fn traffic_car_save_game_size(base_size: i32) -> i32 {
    base_size.wrapping_add(TRAFFIC_SAVE_GAME_EXTRA)
}

/// `C_traffic_car::Corovacka` entry, GAME RVA `0xb8480` (VA `0x4b8480`;
/// `mafia-re/game/vehicles/C_trf_c.cpp:3295-3321`).
pub const COROVACKA_ENTRY: u32 = 0x4b8480;
/// `C_traffic_car::AI` GAME VA `0x4afc40`, RVA `0xafc40`
/// (`mafia-re/game/vehicles/C_trf_c.cpp:1714-2116`).
pub const TRAFFIC_AI_ENTRY: u32 = 0x4afc40;
/// `C_traffic_car::Update` GAME VA `0x4b5270`, RVA `0xb5270`
/// (`mafia-re/game/vehicles/C_trf_c.cpp:2726-2772`).
pub const TRAFFIC_UPDATE_ENTRY: u32 = 0x4b5270;
/// `C_traffic_car::Hit` GAME VA `0x4baad0`, RVA `0xbaad0`
/// (`mafia-re/game/vehicles/C_trf_c.cpp:3921-3940`).
pub const TRAFFIC_HIT_ENTRY: u32 = 0x4baad0;
/// `C_traffic_car::IsPossibleColl` GAME VA `0x4ba9c0`, RVA `0xba9c0`
/// (`mafia-re/game/vehicles/C_trf_c.cpp:3892-3918`).
pub const TRAFFIC_IS_POSSIBLE_COLL_ENTRY: u32 = 0x4ba9c0;
/// `C_traffic_car::LoadData` GAME VA `0x4aad20`, RVA `0xaad20`
/// (`mafia-re/game/vehicles/C_trf_c.cpp:208-257`).
pub const TRAFFIC_LOAD_DATA_ENTRY: u32 = 0x4aad20;

/// Backend hooks for [`corovacka`] (`C_traffic_car::Corovacka` `0x4b8480`,
/// `mafia-re/game/vehicles/C_trf_c.cpp:3295-3321`).
pub trait TrafficCorovackaBackend {
    /// Equivalent of `act_mission->GetGame()->DelDriverMan(model)`.
    fn del_driver_man(&mut self, model: FrameKey);
    /// Equivalent of `model->SetOn(on)`.
    fn set_frame_on(&mut self, model: FrameKey, on: bool);
    /// Equivalent of `model->Update()`.
    fn update_frame(&mut self, model: FrameKey);
    /// Equivalent of `car->SetOwner(NULL, seat, 0.0f)`.
    fn clear_car_owner(&mut self, car: ActorReferenceId, seat: usize);
}

/// Original `C_traffic_car::Corovacka`, GAME RVA `0xb8480` (VA `0x4b8480`;
/// `mafia-re/game/vehicles/C_trf_c.cpp:3295-3321`): finds `car` in `elems` (from
/// the back), records it in `statics.v_car_corovacka`, detaches and hides
/// `passenger_model` (clearing it) or `driver_model` (leaving the slot intact),
/// marks `driver_out = true`, clears seat 0 owner, and returns the driver model
/// frame (or `None` when `car` is not in traffic).
pub fn corovacka<B: TrafficCorovackaBackend>(
    elems: &mut [TrafficCarElement],
    statics: &mut TrafficCarStatics,
    car: ActorReferenceId,
    backend: &mut B,
) -> Option<FrameKey> {
    let idx = elems.iter().rposition(|elem| elem.car == Some(car))?;
    statics.v_car_corovacka.push(car);
    let elem = &mut elems[idx];
    let model = if let Some(passenger) = elem.passenger_model.take() {
        Some(passenger)
    } else {
        elem.driver_model
    };
    if let Some(m) = model {
        backend.del_driver_man(m);
        backend.set_frame_on(m, false);
        backend.update_frame(m);
    }
    elem.driver_out = true;
    backend.clear_car_owner(car, 0);
    model
}

/// Outcome of ticking a traffic driver's door/entry animation inside [`traffic_ai`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrafficDoorAnimOutcome {
    /// Animation still running (`!(anims.Tick(time) & ANIMTICK_END)`).
    Running,
    /// Animation finished (`ANIMTICK_END`), caller clears `door_anim_on`.
    Finished,
}

/// Backend hooks for [`traffic_ai`] (`C_traffic_car::AI` `0x4afc40`,
/// `mafia-re/game/vehicles/C_trf_c.cpp:1714-2116`).
pub trait TrafficAiBackend {
    /// Active camera `(world_pos, world_dir)`.
    fn active_camera_pose(&self) -> ([f32; 3], [f32; 3]);
    /// `act_mission->GetOptions().game_effects` (`OPTION_LOW`/`MEDIUM`/`HIGH`).
    fn game_effects_level(&self) -> i32;
    /// `act_mission->GetGame()->GetPlayer()->GetWorldPos()` (or `None` if no player).
    fn player_world_pos(&self) -> Option<[f32; 3]>;
    /// `C_traffic_car::ActivateElems(update, index)`.
    fn activate_elems(&mut self, update: bool, index: i32);
    /// `C_traffic_car::DeactivateElem(index, game_done)`.
    fn deactivate_elem(&mut self, slot: usize, game_done: bool);
    /// `car->GetRendered()`.
    fn is_car_rendered(&self, car: ActorReferenceId) -> bool;
    /// `car->GetWorldPos()`.
    fn car_world_pos(&self, car: ActorReferenceId) -> [f32; 3];
    /// `car->GetPos()`.
    fn car_pos(&self, car: ActorReferenceId) -> [f32; 3];
    /// `frame->GetPos()`.
    fn frame_pos(&self, frame: FrameKey) -> [f32; 3];
    /// Raw owner identity count/tag for `(uint)car->GetOwner(0) < 2`.
    fn car_owner_raw(&self, car: ActorReferenceId) -> u32;
    /// `car->IsVehicleUnstable()`.
    fn is_vehicle_unstable(&self, car: ActorReferenceId) -> bool;
    /// `car->entry_pos = pos`.
    fn set_car_entry_pos(&mut self, car: ActorReferenceId, pos: [f32; 3]);
    /// `C_traffic_car::CheckCameraDistance(slot, pos)`: returns `false` if culled.
    fn check_camera_distance(&mut self, slot: usize, pos: [f32; 3]) -> bool;
    /// `driver->Tick(time_ms)` for slot `slot`.
    fn tick_driver(&mut self, slot: usize, time_ms: u32) -> bool;
    /// Advances `door_anim_on` animation for `getting_in` or parking exit.
    fn tick_door_anim(
        &mut self,
        slot: usize,
        getting_in: bool,
        time_ms: u32,
    ) -> TrafficDoorAnimOutcome;
    /// Starts the parking-exit door animation (`C_trf_c.cpp:1902-1961`).
    fn start_park_exit_anim(&mut self, slot: usize);
    /// Checks parking lane geometry (`lane.type == 3`, `dist > 25.0f`) and
    /// schedules lane change if eligible (`C_trf_c.cpp:1971-1991`).
    fn try_schedule_park_lane_change(&mut self, slot: usize, car_pos: [f32; 3]) -> bool;
    /// `C_traffic_car::ClearBlocking(slot, lock_index)`.
    fn clear_blocking(&mut self, slot: usize, lock_index: usize);
    /// `C_traffic_car::UpdateLockCrosses(slot, elem, drv)`.
    fn update_lock_crosses(&mut self, slot: usize);
    /// `car->SetMainLights(on)`.
    fn set_main_lights(&mut self, car: ActorReferenceId, on: bool);
    /// Road lane-count update on `DRIVER_STATE_CROSSING_PASSED` (`C_trf_c.cpp:2010-2022`).
    fn on_crossing_passed(&mut self, slot: usize);
    /// `frame->SetOn(on)` for driver/passenger sound model visibility.
    fn set_frame_on(&mut self, frame: FrameKey, on: bool);
    /// Extends the driver's path after `path_ending` (`NPC_FindPathToNextCross1`,
    /// `RecompilePath`, `PrepareNextDir`); returns `false` if path ended.
    fn extend_driver_path(&mut self, slot: usize, last_node: u16, prev_node: u16) -> bool;
    /// `car->axis = axis`.
    fn set_car_axis(&mut self, car: ActorReferenceId, axis: i32);
    /// Resolves mutual `lane_blocker` deadlocks (`C_trf_c.cpp:2084-2109`).
    fn resolve_mutual_lane_blockers(&mut self, slot: usize);
}

fn vec3_dist_sq(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = sub(a[0], b[0]);
    let dy = sub(a[1], b[1]);
    let dz = sub(a[2], b[2]);
    add(add(mul(dx, dx), mul(dy, dy)), mul(dz, dz))
}

/// Original `C_traffic_car::AI`, GAME RVA `0xafc40` (VA `0x4afc40`;
/// `mafia-re/game/vehicles/C_trf_c.cpp:1714-2116`): ticks spawn/cull cadence,
/// camera tracking, parking/lane-change decisions, door animations, crossing
/// locks, crossing-passed turn/signal bit updates, player proximity body-coll
/// detail flag, sound-frame visibility range, path trimming/extension, and
/// mutual lane-blocker deadlock resolution.
pub fn traffic_ai<B: TrafficAiBackend>(
    runtime: &mut TrafficCarRuntime,
    statics: &mut TrafficCarStatics,
    time_ms: u32,
    backend: &mut B,
) {
    if runtime.elems.is_empty() || statics.scipni_vcil {
        return;
    }

    let mut range = TRAFFIC_SOUND_RANGE_LOW;
    let num_elems = runtime.num_elems.min(runtime.elems.len());

    if runtime.spawn_enabled {
        let (cam_pos, cam_dir) = backend.active_camera_pose();
        runtime.cam_pos = cam_pos;
        runtime.cam_dir = cam_dir;
        runtime.spawn_timer = runtime.spawn_timer.wrapping_add(time_ms);
        if runtime.spawn_timer >= TRAFFIC_SPAWN_PERIOD_MS {
            range = match backend.game_effects_level() {
                OPTION_LOW => TRAFFIC_SOUND_RANGE_LOW,
                OPTION_MEDIUM => TRAFFIC_SOUND_RANGE_MEDIUM,
                OPTION_HIGH => TRAFFIC_SOUND_RANGE_HIGH,
                _ => range,
            };
            if statics.v_elems.len() < num_elems {
                if !statics.dame_slofika_vcil {
                    backend.activate_elems(false, -1);
                }
            } else if !statics.v_elems_external.is_empty() {
                let mut found: Option<usize> = None;
                let mut unrendered: Option<usize> = None;
                for j in (0..num_elems).rev() {
                    if let Some(elem) = runtime.element_at(j) {
                        if elem.active && elem.frame.is_some() {
                            if let Some(car) = elem.orig_car.or(elem.car) {
                                if !backend.is_car_rendered(car) {
                                    unrendered = Some(j);
                                    break;
                                }
                                if vec3_dist_sq(backend.car_world_pos(car), runtime.cam_pos) > 0.0 {
                                    found = Some(j);
                                }
                            }
                        }
                    }
                }
                if let Some(slot) = unrendered.or(found) {
                    backend.deactivate_elem(slot, false);
                }
            }
            runtime.spawn_timer = 0;
        }
    }

    if runtime.num_active == 0 {
        return;
    }

    if !runtime.spawn_enabled {
        let (cam_pos, cam_dir) = backend.active_camera_pose();
        runtime.cam_pos = cam_pos;
        runtime.cam_dir = cam_dir;
    }

    let player_pos = backend.player_world_pos().unwrap_or([0.0; 3]);
    runtime.lane_change_timer = runtime.lane_change_timer.wrapping_add(time_ms);
    let mut allow_park = runtime.lane_change_timer > TRAFFIC_LANE_CHANGE_PERIOD_MS;
    if statics.v_elems_parking.len() > num_elems / 3 {
        allow_park = false;
    }

    for i in 0..num_elems {
        let Some((pool_idx, elem_idx)) = runtime.elems[i] else {
            continue;
        };
        let Some(elem) = runtime
            .pools
            .get(pool_idx)
            .and_then(|pool| pool.elements.get(elem_idx))
        else {
            continue;
        };
        if elem.taken_over {
            backend.deactivate_elem(i, false);
            continue;
        }

        let active = elem.active;
        let frame = elem.frame;
        let driver_out = elem.driver_out;
        let external = elem.external;
        let car = elem.car;

        if let (true, Some(frame_key), false, Some(car_id)) = (active, frame, driver_out, car) {
            if backend.car_owner_raw(car_id) < 2 || external {
                let door_anim_on = elem.door_anim_on;
                let getting_in = elem.getting_in;
                if door_anim_on {
                    let outcome = backend.tick_door_anim(i, getting_in, time_ms);
                    if outcome == TrafficDoorAnimOutcome::Finished {
                        if let Some(e) = runtime.element_at_mut(i) {
                            e.door_anim_on = false;
                        }
                        if !getting_in {
                            statics.v_elems_parking.push(TrafficListSlot {
                                frame: frame_key.0,
                                car: car_id.identity(),
                            });
                        }
                    }
                    continue;
                }

                backend.set_car_entry_pos(car_id, [0.0, -900_000.0, 0.0]);
                let mut car_flags: i32 = if backend.is_vehicle_unstable(car_id) {
                    TRAFFIC_VEHDETAIL_BODY_COLLS as i32
                } else {
                    0
                };
                let car_frame_pos = backend.frame_pos(frame_key);
                let stop_node = runtime
                    .element_at(i)
                    .and_then(|e| e.driver.as_ref())
                    .map_or(-1, |d| d.stop_node);
                if stop_node < 0 && !backend.check_camera_distance(i, car_frame_pos) {
                    continue;
                }
                if !backend.tick_driver(i, time_ms) {
                    backend.deactivate_elem(i, false);
                    continue;
                }

                let (is_parked, can_try_park, has_driver_model, lock_count, crossing_passed) = {
                    let Some(e) = runtime.element_at_mut(i) else {
                        continue;
                    };
                    let Some(drv) = e.driver.as_mut() else {
                        continue;
                    };
                    drv.traffic_orders &= driver::DRIVER_ORDER_PARK;
                    if drv.flags & driver::DRIVER_FLAGS_PARK_BLOCKED != 0 {
                        let next_idx = drv.next_node as usize;
                        if let Some(node) = drv.path.get_mut(next_idx) {
                            node.cur_lane = node.cur_lane.saturating_sub(1);
                        }
                        drv.traffic_orders &= !driver::DRIVER_ORDER_PARK;
                    }
                    let parked = drv.flags & driver::DRIVER_FLAGS_PARKED != 0;
                    let park_eligible = allow_park
                        && !e.getting_in
                        && !e.police
                        && !e.no_lane_change
                        && !e.mafia
                        && (drv.traffic_orders & driver::DRIVER_ORDER_PARK == 0)
                        && (drv.state & driver::DRIVER_STATE_LANE_CHANGE == 0);
                    let passed = drv.state & driver::DRIVER_STATE_CROSSING_PASSED != 0;
                    (
                        parked,
                        park_eligible,
                        e.driver_model.is_some(),
                        drv.lock_crosses.len(),
                        passed,
                    )
                };

                if is_parked {
                    let already_parking = statics
                        .v_elems_parking
                        .iter()
                        .any(|slot| slot.car == car_id.identity());
                    if !already_parking && has_driver_model {
                        backend.start_park_exit_anim(i);
                        if let Some(e) = runtime.element_at_mut(i) {
                            e.door_anim_on = true;
                        }
                    }
                }

                if can_try_park && backend.try_schedule_park_lane_change(i, car_frame_pos) {
                    if let Some(drv) = runtime.element_at_mut(i).and_then(|e| e.driver.as_mut()) {
                        drv.traffic_orders |= driver::DRIVER_ORDER_PARK;
                    }
                    allow_park = false;
                    runtime.lane_change_timer = 0;
                }

                if is_parked {
                    for lock_idx in (0..lock_count).rev() {
                        backend.clear_blocking(i, lock_idx);
                    }
                    if let Some(drv) = runtime.element_at_mut(i).and_then(|e| e.driver.as_mut()) {
                        drv.lock_crosses.clear();
                    }
                    backend.set_main_lights(car_id, false);
                } else {
                    backend.update_lock_crosses(i);
                }

                if crossing_passed {
                    backend.on_crossing_passed(i);
                    if let Some(drv) = runtime.element_at_mut(i).and_then(|e| e.driver.as_mut()) {
                        let old_flags = drv.state;
                        drv.state &= !(driver::DRIVER_STATE_TURN_LEFT
                            | driver::DRIVER_STATE_TURN_RIGHT
                            | driver::DRIVER_STATE_SIGNAL_LEFT
                            | driver::DRIVER_STATE_SIGNAL_RIGHT);
                        drv.state |= (old_flags >> 16)
                            & (driver::DRIVER_STATE_SIGNAL_LEFT
                                | driver::DRIVER_STATE_SIGNAL_RIGHT);
                    }
                }

                if vec3_dist_sq(car_frame_pos, player_pos) < TRAFFIC_NEAR_PLAYER_DIST_SQ {
                    car_flags |= TRAFFIC_VEHDETAIL_BODY_COLLS as i32;
                }

                let car_world = backend.car_pos(car_id);
                let cam_dist_sq = vec3_dist_sq(car_world, runtime.cam_pos);
                let sound_frame = runtime
                    .element_at(i)
                    .and_then(|e| e.passenger_model.or(e.driver_model));
                if let Some(snd) = sound_frame {
                    backend.set_frame_on(snd, cam_dist_sq < range && !is_parked);
                }

                let path_ending_nodes = runtime.element_at_mut(i).and_then(|e| {
                    let drv = e.driver.as_mut()?;
                    if !drv.path_ending {
                        return None;
                    }
                    drv.path_ending = false;
                    if drv.path.len() < 2 {
                        return Some((0u16, 0u16, false));
                    }
                    let last_node = drv.path[drv.path.len() - 1].road_node;
                    let prev_node = drv.path[drv.path.len() - 2].road_node;
                    let passed = drv.next_node > 0;
                    if passed {
                        drv.next_node -= 1;
                    }
                    let trim = (drv.next_node as usize).min(drv.path.len());
                    if trim > 0 {
                        drv.path.drain(0..trim);
                    }
                    drv.next_node = if passed { 1 } else { 0 };
                    let can_extend = (last_node & TRAFFIC_NEARNODE_FLAG == 0)
                        && (prev_node & TRAFFIC_NEARNODE_FLAG != 0);
                    Some((last_node, prev_node, can_extend))
                });
                if let Some((last_node, prev_node, can_extend)) = path_ending_nodes {
                    if !can_extend || !backend.extend_driver_path(i, last_node, prev_node) {
                        backend.deactivate_elem(i, false);
                    }
                }

                let car_axis = runtime
                    .element_at(i)
                    .and_then(|e| e.driver.as_ref())
                    .map_or(0, |d| d.car_axis);
                backend.set_car_axis(car_id, car_axis | car_flags);
                backend.resolve_mutual_lane_blockers(i);
                continue;
            }
        }

        if let (true, Some(frame_key), true) = (active, frame, driver_out) {
            let pos = backend.frame_pos(frame_key);
            backend.check_camera_distance(i, pos);
        }
    }
}

/// Backend hooks for [`traffic_update`] (`C_traffic_car::Update` `0x4b5270`,
/// `mafia-re/game/vehicles/C_trf_c.cpp:2726-2772`).
pub trait TrafficUpdateBackend {
    /// `car->GetActState()`.
    fn car_act_state(&self, car: ActorReferenceId) -> u32;
    /// `car->GetDead()`.
    fn is_car_dead(&self, car: ActorReferenceId) -> bool;
    /// `car->GetSpeed()`.
    fn car_speed(&self, car: ActorReferenceId) -> f32;
    /// `car->C_actor::Tick(time_ms)`.
    fn tick_car(&mut self, car: ActorReferenceId, time_ms: u32);
    /// `C_traffic_car::DeactivateElem(slot, game_done)`.
    fn deactivate_elem(&mut self, slot: usize, game_done: bool);
    /// `act_mission->GetGame()->GetSledovacka()->ActionStatus(car) != 0`.
    fn sledovacka_action_status(&self, car: ActorReferenceId) -> bool;
    /// `act_mission->GetGame()->GetSledovacka()->RemoveCar(car)`.
    fn sledovacka_remove_car(&mut self, car: ActorReferenceId);
    /// `human->GetDead()`.
    fn is_human_dead(&self, human: ActorReferenceId) -> bool;
    /// `human->Use_Actor(car, HUMAN_USE_OUT, 0, 0)`.
    fn human_use_car_out(&mut self, human: ActorReferenceId, car: ActorReferenceId);
    /// `act_mission->GetGame()->GetShvestky()->AddDoRiciActor(actor)`.
    fn shvestky_add_do_rici_actor(&mut self, actor: ActorReferenceId);
}

/// Original `C_traffic_car::Update`, GAME RVA `0xb5270` (VA `0x4b5270`;
/// `mafia-re/game/vehicles/C_trf_c.cpp:2726-2772`): ticks active, non-swapped,
/// non-external traffic cars (deactivating dead ones), then inspects
/// `statics.v_mafian` in reverse to disembark and hand off slowed/inactive
/// mafia chase vehicles to `C_shvestky::AddDoRiciActor`.
pub fn traffic_update<B: TrafficUpdateBackend>(
    runtime: &mut TrafficCarRuntime,
    statics: &mut TrafficCarStatics,
    time_ms: u32,
    backend: &mut B,
) {
    if runtime.elems.is_empty() || statics.scipni_vcil {
        return;
    }
    if runtime.num_active > 0 {
        let num_elems = runtime.num_elems.min(runtime.elems.len());
        for i in 0..num_elems {
            let candidate = runtime.element_at(i).and_then(|elem| {
                if elem.active && !elem.swapped && !elem.external {
                    elem.car
                } else {
                    None
                }
            });
            if let Some(car) = candidate {
                if backend.car_act_state(car) == ACTSTATE_ACTIVE {
                    if backend.is_car_dead(car) {
                        backend.deactivate_elem(i, false);
                    } else {
                        backend.tick_car(car, time_ms);
                    }
                }
            }
        }
    }

    for i in (0..statics.v_mafian.len()).rev() {
        let entry = statics.v_mafian[i];
        if backend.sledovacka_action_status(entry.car)
            && (backend.car_speed(entry.car) < TRAFFIC_MAFIAN_EXIT_SPEED
                || backend.car_act_state(entry.car) == ACTSTATE_NONE)
        {
            backend.sledovacka_remove_car(entry.car);
            if !backend.is_human_dead(entry.human1) {
                backend.human_use_car_out(entry.human1, entry.car);
            }
            if let Some(human2) = entry.human2 {
                if !backend.is_human_dead(human2) {
                    backend.human_use_car_out(human2, entry.car);
                }
            }
            backend.shvestky_add_do_rici_actor(entry.human1);
            if let Some(human2) = entry.human2 {
                backend.shvestky_add_do_rici_actor(human2);
            }
            backend.shvestky_add_do_rici_actor(entry.car);
            statics.v_mafian.swap_remove(i);
        }
    }
}

/// Backend hooks for [`traffic_hit`] (`C_traffic_car::Hit` `0x4baad0`,
/// `mafia-re/game/vehicles/C_trf_c.cpp:3921-3940`).
pub trait TrafficHitBackend {
    /// `car->GetPos()`.
    fn car_pos(&self, car: ActorReferenceId) -> [f32; 3];
    /// `car->Hit(hit_type, dir, origin, origin, scaled_force, attacker, flags, frame)`.
    #[allow(clippy::too_many_arguments)]
    fn car_hit(
        &mut self,
        car: ActorReferenceId,
        hit_type: i32,
        dir: [f32; 3],
        pos: [f32; 3],
        normal: [f32; 3],
        force: f32,
        attacker: Option<ActorReferenceId>,
        flags: u32,
        frame: Option<FrameKey>,
    );
}

/// Original `C_traffic_car::Hit`, GAME RVA `0xbaad0` (VA `0x4baad0`;
/// `mafia-re/game/vehicles/C_trf_c.cpp:3921-3940`): forwards radial hits
/// (such as explosions) to every active traffic car within `range[0]` of
/// `origin`, normalizing `car_pos - origin` and scaling `force` linearly by
/// `(1.0 - dist / range[0])`. Always returns `true`.
#[allow(clippy::too_many_arguments)]
pub fn traffic_hit<B: TrafficHitBackend>(
    elems: &[TrafficCarElement],
    hit_type: i32,
    _v1: [f32; 3],
    origin: [f32; 3],
    range: [f32; 3],
    force: f32,
    attacker: Option<ActorReferenceId>,
    flags: u32,
    frame: Option<FrameKey>,
    backend: &mut B,
) -> bool {
    let radius = range[0];
    for elem in elems.iter().rev() {
        if !elem.active {
            continue;
        }
        let Some(car) = elem.car else {
            continue;
        };
        let pos = backend.car_pos(car);
        let d = [
            sub(pos[0], origin[0]),
            sub(pos[1], origin[1]),
            sub(pos[2], origin[2]),
        ];
        let mag = sqrt(add(add(mul(d[0], d[0]), mul(d[1], d[1])), mul(d[2], d[2])));
        if mag < radius {
            let dir = if mag > 0.0 {
                [div(d[0], mag), div(d[1], mag), div(d[2], mag)]
            } else {
                [0.0; 3]
            };
            let falloff = sub(1.0_f32, div(mag, radius));
            let scaled = mul(falloff, force);
            backend.car_hit(
                car, hit_type, dir, origin, origin, scaled, attacker, flags, frame,
            );
        }
    }
    true
}

/// Backend hooks for [`traffic_is_possible_coll`]
/// (`C_traffic_car::IsPossibleColl` `0x4ba9c0`,
/// `mafia-re/game/vehicles/C_trf_c.cpp:3892-3918`).
pub trait TrafficCollisionBackend {
    /// Delegates to `car->IsPossibleColl(actor, v1, v2, radius, d, &hit)`,
    /// returning `Some((d, hit))` when a collision is reported.
    fn car_is_possible_coll(
        &mut self,
        car: ActorReferenceId,
        actor: ActorReferenceId,
        v1: [f32; 3],
        v2: [f32; 3],
        radius: f32,
    ) -> Option<(f32, Option<ActorReferenceId>)>;
}

/// Original `C_traffic_car::IsPossibleColl`, GAME RVA `0xba9c0` (VA `0x4ba9c0`;
/// `mafia-re/game/vehicles/C_trf_c.cpp:3892-3918`): initializes `*out_dist = f32::MAX`,
/// tests every active traffic car (`car != actor`) in reverse, ignores hits
/// with `d > 1.0`, and reports the nearest valid collision distance and actor.
#[allow(clippy::too_many_arguments)]
pub fn traffic_is_possible_coll<B: TrafficCollisionBackend>(
    elems: &[TrafficCarElement],
    actor: ActorReferenceId,
    v1: [f32; 3],
    v2: [f32; 3],
    radius: f32,
    out_dist: &mut f32,
    mut out_coll: Option<&mut Option<ActorReferenceId>>,
    backend: &mut B,
) -> bool {
    *out_dist = f32::MAX;
    let mut result = false;
    for elem in elems.iter().rev() {
        if !elem.active {
            continue;
        }
        let Some(car) = elem.car else {
            continue;
        };
        if car == actor {
            continue;
        }
        if let Some((d, hit)) = backend.car_is_possible_coll(car, actor, v1, v2, radius) {
            if d > 1.0_f32 {
                continue;
            }
            result = true;
            if d < *out_dist {
                *out_dist = d;
                if let Some(coll_slot) = out_coll.as_deref_mut() {
                    *coll_slot = hit;
                }
            }
        }
    }
    result
}

fn read_u32_le_opt(bytes: &[u8], offset: usize) -> Option<u32> {
    let end = offset.checked_add(4)?;
    let slice = bytes.get(offset..end)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

/// Original `C_traffic_car::LoadData`, GAME RVA `0xaad20` (VA `0x4aad20`;
/// `mafia-re/game/vehicles/C_trf_c.cpp:208-257`): parses the versioned
/// traffic-car chunk payload into `state`. Versions 4 and 5 read `remove_dist`
/// (`+0x224`), `reach_min` (`+0x228`), `reach_max` (`+0x22c`), `data_num_elems`
/// (`+0x21c`), `num_names` (`+0x238`), and `num_names` `0x20`-byte `S_CAR_NAME`
/// records; version 4 forces every entry's `mafia` flag (`+0x1e`) to `false`
/// and copies the NUL-terminated name prefix (`strcpy`). Unknown versions
/// consume only the version word. Rejects negative `i32` counts and bounds
/// allocation strictly to the records available in `bytes`. Returns
/// `(ok, bytes_consumed)`.
pub fn traffic_load_data(state: &mut TrafficCarState, bytes: &[u8]) -> (bool, usize) {
    let Some(version) = read_u32_le_opt(bytes, 0) else {
        return (true, 0);
    };
    let mut pos = 4usize;
    let mut ok = true;

    match TrafficLoadVersion::decode(version) {
        TrafficLoadVersion::V4 | TrafficLoadVersion::V5 => {
            let is_v4 = matches!(TrafficLoadVersion::decode(version), TrafficLoadVersion::V4);
            for offset in [0x224usize, 0x228, 0x22c, 0x21c] {
                if let Some(word) = read_u32_le_opt(bytes, pos) {
                    state.put_load_word(offset, word);
                    pos += 4;
                }
            }
            state.replace_elements(Vec::new());
            state.put_load_word(0x238, 0);
            if let Some(raw_count) = read_u32_le_opt(bytes, pos) {
                pos += 4;
                let signed_count = raw_count as i32;
                if signed_count < 0 {
                    return (false, pos);
                }
                let requested = signed_count as usize;
                let available = bytes.len().saturating_sub(pos) / TRAFFIC_NAME_SIZE;
                let actual_count = requested.min(available);
                if actual_count < requested {
                    ok = false;
                }
                state.put_load_word(0x238, actual_count as u32);
                if actual_count > 0 {
                    let total_bytes = actual_count * TRAFFIC_NAME_SIZE;
                    let mut elements = vec![0u8; total_bytes];
                    for chunk in elements.chunks_mut(TRAFFIC_NAME_SIZE) {
                        let Some(end) = pos.checked_add(TRAFFIC_NAME_SIZE) else {
                            break;
                        };
                        let Some(src) = bytes.get(pos..end) else {
                            break;
                        };
                        pos = end;
                        if is_v4 {
                            let name_slice = &src[..TRAFFIC_CAR_NAME_MAX_LEN];
                            let nul = name_slice
                                .iter()
                                .position(|&b| b == 0)
                                .unwrap_or(TRAFFIC_CAR_NAME_MAX_LEN);
                            chunk[..nul].copy_from_slice(&name_slice[..nul]);
                            chunk[TRAFFIC_CAR_NAME_WEIGHT_OFFSET
                                ..TRAFFIC_CAR_NAME_WEIGHT_OFFSET + 4]
                                .copy_from_slice(
                                    &src[TRAFFIC_CAR_NAME_WEIGHT_OFFSET
                                        ..TRAFFIC_CAR_NAME_WEIGHT_OFFSET + 4],
                                );
                            chunk[TRAFFIC_CAR_NAME_MAX_COLORS_OFFSET
                                ..TRAFFIC_CAR_NAME_MAX_COLORS_OFFSET + 4]
                                .copy_from_slice(
                                    &src[TRAFFIC_CAR_NAME_MAX_COLORS_OFFSET
                                        ..TRAFFIC_CAR_NAME_MAX_COLORS_OFFSET + 4],
                                );
                            chunk[TRAFFIC_CAR_NAME_POLICE_OFFSET] =
                                src[TRAFFIC_CAR_NAME_POLICE_OFFSET];
                            chunk[TRAFFIC_CAR_NAME_NO_LANE_CHANGE_OFFSET] =
                                src[TRAFFIC_CAR_NAME_NO_LANE_CHANGE_OFFSET];
                            chunk[TRAFFIC_CAR_NAME_MAFIA_OFFSET] = 0;
                        } else {
                            chunk.copy_from_slice(src);
                        }
                    }
                    state.replace_elements(elements);
                }
            }
        }
        TrafficLoadVersion::Unknown => {}
    }

    (ok, pos)
}

impl TrafficCarState {
    /// Original `C_traffic_car::DuplicateFrom`, GAME RVA 0xaab20
    /// (VA 0x4aab20; mafia-re game/vehicles/C_trf_c.cpp:73-90 at pin
    /// 113b5b6): runs the base copy (caller-owned), then copies the four
    /// derived words (+0x21c/+0x224/+0x228/+0x22c) and the counted
    /// `TRAFFIC_NAME_SIZE` name records. The host clones the admitted
    /// element bytes verbatim; native `strcpy` tail bytes past each NUL are
    /// uninitialized heap garbage and stay untracked.
    #[allow(dead_code)] // Credited RVA port; production caller (base copy owner) not wired yet.
    pub(crate) fn duplicate_from(&mut self, other: &Self) {
        for offset in [0x21c, 0x224, 0x228, 0x22c] {
            let word = other.word(offset);
            self.put_word(offset, word);
        }
        self.replace_elements(other.elements.clone());
    }
}

/// Payload versions admitted by C_traffic_car::LoadData. Versions 4 and 5
/// share the four-word header plus the counted 0x20-byte element array; any
/// other version consumes only its own version word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrafficLoadVersion {
    V4,
    V5,
    Unknown,
}

impl TrafficLoadVersion {
    pub fn decode(word: u32) -> Self {
        match word {
            4 => Self::V4,
            5 => Self::V5,
            _ => Self::Unknown,
        }
    }
}

/// Entry point of `C_traffic_car::GameInit` (GAME VA `0x4b54a0`, RVA `0xb54a0`).
pub const TRAFFIC_GAME_INIT_ENTRY: u32 = 0x4b54a0;
/// Entry point of `C_traffic_car::GameDone` (GAME VA `0x4b8010`, RVA `0xb8010`).
pub const TRAFFIC_GAME_DONE_ENTRY: u32 = 0x4b8010;
/// Entry point of `C_traffic_car::ChlupatejVystrik` (GAME VA `0x4b9560`, RVA `0xb9560`).
pub const CHLUPATEJ_VYSTRIK_ENTRY: u32 = 0x4b9560;
/// Entry point of `C_traffic_car::MafianVystrik` (GAME VA `0x4b9580`, RVA `0xb9580`).
pub const MAFIAN_VYSTRIK_ENTRY: u32 = 0x4b9580;

/// Length of `C_traffic_car::name_order` (`TRAFFIC_NAME_ORDER_SIZE` in `C_trf_c.h:21`).
pub const TRAFFIC_NAME_ORDER_SIZE: usize = 100;
/// Maximum number of per-car color slots (`bool colors[10]` in `GameInit` `0x4b5cdb`).
pub const TRAFFIC_MAX_CAR_COLORS: usize = 10;
/// Civil mask used for mafia traffic drivers (`TRAFFIC_CIVILMASK_MAFIA`, `C_trf_c.h:18`).
pub const TRAFFIC_CIVILMASK_MAFIA: u32 = 0x20;
/// Radar ARGB colors passed to `mafiaIndicators.RadarAddCar` (`C_trf_c.cpp:38-40`).
pub const TRAFFIC_RADAR_POLICE: u32 = 0xff00_9fff;
pub const TRAFFIC_RADAR_MAFIA: u32 = 0xffff_9f00;
pub const TRAFFIC_RADAR_CIVIL: u32 = 0xffb0_e0b0;

/// `C_traffic_car::S_CAR_NAME` field offsets (0x20-byte record, verified against
/// `mafia-re/game/vehicles/C_trf_c.h:81-89` and `Game.exe 0x4b5a0d..0x4b5d46`).
pub const TRAFFIC_CAR_NAME_MAX_LEN: usize = 0x14;
pub const TRAFFIC_CAR_NAME_WEIGHT_OFFSET: usize = 0x14;
pub const TRAFFIC_CAR_NAME_MAX_COLORS_OFFSET: usize = 0x18;
pub const TRAFFIC_CAR_NAME_POLICE_OFFSET: usize = 0x1c;
pub const TRAFFIC_CAR_NAME_NO_LANE_CHANGE_OFFSET: usize = 0x1d;
pub const TRAFFIC_CAR_NAME_MAFIA_OFFSET: usize = 0x1e;
/// `elems_coefff` threshold below which `num_elems == 0` stays 0 (`0.05f` at
/// `Game.exe 0x6234e0`, tested at `0x4b5a6f`).
pub const TRAFFIC_ELEMS_COEFF_FLOOR: f32 = f32::from_bits(0x3d4c_cccd);

/// Parsed `C_traffic_car::S_CAR_NAME` (0x20-byte record from `TrafficCarState::elements`).
#[derive(Clone, Debug, PartialEq)]
pub struct TrafficCarNameEntry {
    /// Model prefix bytes up to the first NUL (`+0x00..+0x14`).
    pub name: Vec<u8>,
    /// Share weight (`+0x14`, `f32`).
    pub weight: f32,
    /// Maximum color count cap (`+0x18`, `i32`).
    pub max_colors: i32,
    /// Police traffic flag (`+0x1c`, `bool`; scaled by `police_coefff`).
    pub police: bool,
    /// Disallows lane changes and parking (`+0x1d`, `bool`).
    pub no_lane_change: bool,
    /// Mafia traffic flag (`+0x1e`, `bool`; scaled by `mafian_coefff` when `!police`).
    pub mafia: bool,
}

impl TrafficCarNameEntry {
    /// Decode one 0x20-byte `S_CAR_NAME` record.
    pub fn from_record(record: &[u8; TRAFFIC_NAME_SIZE]) -> Self {
        let name_field = &record[..TRAFFIC_CAR_NAME_MAX_LEN];
        let name_end = name_field
            .iter()
            .position(|&byte| byte == 0)
            .unwrap_or(TRAFFIC_CAR_NAME_MAX_LEN);
        let weight = f32::from_le_bytes(
            record[TRAFFIC_CAR_NAME_WEIGHT_OFFSET..TRAFFIC_CAR_NAME_WEIGHT_OFFSET + 4]
                .try_into()
                .unwrap(),
        );
        let max_colors = i32::from_le_bytes(
            record[TRAFFIC_CAR_NAME_MAX_COLORS_OFFSET..TRAFFIC_CAR_NAME_MAX_COLORS_OFFSET + 4]
                .try_into()
                .unwrap(),
        );
        Self {
            name: name_field[..name_end].to_vec(),
            weight,
            max_colors,
            police: record[TRAFFIC_CAR_NAME_POLICE_OFFSET] != 0,
            no_lane_change: record[TRAFFIC_CAR_NAME_NO_LANE_CHANGE_OFFSET] != 0,
            mafia: record[TRAFFIC_CAR_NAME_MAFIA_OFFSET] != 0,
        }
    }

    /// Encode this entry back into a 0x20-byte `S_CAR_NAME` record.
    pub fn to_record(&self) -> [u8; TRAFFIC_NAME_SIZE] {
        let mut record = [0u8; TRAFFIC_NAME_SIZE];
        let copy_len = self.name.len().min(TRAFFIC_CAR_NAME_MAX_LEN);
        record[..copy_len].copy_from_slice(&self.name[..copy_len]);
        record[TRAFFIC_CAR_NAME_WEIGHT_OFFSET..TRAFFIC_CAR_NAME_WEIGHT_OFFSET + 4]
            .copy_from_slice(&self.weight.to_le_bytes());
        record[TRAFFIC_CAR_NAME_MAX_COLORS_OFFSET..TRAFFIC_CAR_NAME_MAX_COLORS_OFFSET + 4]
            .copy_from_slice(&self.max_colors.to_le_bytes());
        record[TRAFFIC_CAR_NAME_POLICE_OFFSET] = u8::from(self.police);
        record[TRAFFIC_CAR_NAME_NO_LANE_CHANGE_OFFSET] = u8::from(self.no_lane_change);
        record[TRAFFIC_CAR_NAME_MAFIA_OFFSET] = u8::from(self.mafia);
        record
    }

    /// Decode all whole 0x20-byte `S_CAR_NAME` records from a flat byte slice.
    pub fn parse_elements(bytes: &[u8]) -> Vec<Self> {
        let (chunks, _) = bytes.as_chunks::<TRAFFIC_NAME_SIZE>();
        chunks.iter().map(Self::from_record).collect()
    }

    /// Non-negative color cap suitable for [`select_valid_colors`].
    pub fn max_colors_usize(&self) -> usize {
        self.max_colors.max(0) as usize
    }
}

impl TrafficCarState {
    /// Parse all retained 0x20-byte `S_CAR_NAME` entries from `self.elements()`.
    pub fn parse_name_entries(&self) -> Vec<TrafficCarNameEntry> {
        TrafficCarNameEntry::parse_elements(&self.elements)
    }
}

/// Typed runtime owner for one `C_traffic_car::S_ELEMENT` (0x158 bytes in
/// `mafia-re/game/vehicles/C_trf_c.h:32-64`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrafficCarElement {
    /// `+0x00`: active in the traffic simulation.
    pub active: bool,
    /// `+0x04`: car's model frame.
    pub frame: Option<FrameKey>,
    /// `+0x08`: original frame saved while `swapped` is true.
    pub orig_frame: Option<FrameKey>,
    /// `+0x0c`: car actor handle.
    pub car: Option<ActorReferenceId>,
    /// `+0x10`: original car actor saved while `swapped` is true.
    pub orig_car: Option<ActorReferenceId>,
    /// `+0x14`: owned AI driver (`C_driver`).
    pub driver: Option<driver::AiDriver>,
    /// `+0x18`: last computed distance to camera.
    pub camera_dist: f32,
    /// `+0x1c`: seat-0 driver model frame.
    pub driver_model: Option<FrameKey>,
    /// `+0x20`: seat-1 passenger model frame.
    pub passenger_model: Option<FrameKey>,
    /// `+0x14c`: driver walked to car and opened door (`ChodDoRici`).
    pub door_anim_on: bool,
    /// `+0x14d`: driver pulled out (`Corovacka`).
    pub driver_out: bool,
    /// `+0x14e`: driver getting into car.
    pub getting_in: bool,
    /// `+0x14f`: copied from `S_CAR_NAME::no_lane_change`.
    pub no_lane_change: bool,
    /// `+0x150`: police traffic car flag.
    pub police: bool,
    /// `+0x151`: temporary car swap flag.
    pub swapped: bool,
    /// `+0x152`: replaced by a taken-over copy.
    pub taken_over: bool,
    /// `+0x153`: pool pick marker (`ActivateElems`).
    pub picked: u8,
    /// `+0x154`: externally owned car/driver (`NoTakMiTedaDajTuPleckuJaJuOdvezu`).
    pub external: bool,
    /// `+0x155`: mafia traffic car flag (always false when `police` is true).
    pub mafia: bool,
}

/// Per-car-name pool allocated by `C_traffic_car::GameInit` (`pools[i]`, length
/// `pool_sizes[i]`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrafficCarPool {
    pub name_index: usize,
    pub elements: Vec<TrafficCarElement>,
}

/// Entry of `C_traffic_car::v_bridges` (`S_BRIDGE`, 8 bytes in `C_trf_c.h:74-78`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrafficCarBridge {
    pub bridge: ActorReferenceId,
    pub node: u16,
}

/// Entry of `C_traffic_car::v_mafian` (`S_MAFIAN`, 0x0c bytes in `C_trf_c.h:66-71`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrafficCarMafian {
    pub car: ActorReferenceId,
    pub human1: ActorReferenceId,
    pub human2: Option<ActorReferenceId>,
}

/// Per-instance runtime fields populated by `C_traffic_car::GameInit`
/// (`0x4b54a0`) and torn down by `C_traffic_car::GameDone` (`0x4b8010`).
#[derive(Clone, Debug, PartialEq)]
pub struct TrafficCarRuntime {
    /// `+0x70`: set by `GameInit`.
    pub spawn_enabled: bool,
    /// `+0x74`: active traffic slots (`num_elems` entries, referencing `(pool_index, elem_index)`).
    pub elems: Vec<Option<(usize, usize)>>,
    /// `+0x78`: zeroed by `GameInit`.
    pub unknown_78: i32,
    /// `+0x7c`: per-name car pools (`num_names` pools).
    pub pools: Vec<TrafficCarPool>,
    /// `+0x80`: size of each pool (`pool_sizes[i]`).
    pub pool_sizes: Vec<usize>,
    /// `+0x84`: weighted spawn order (`name_order[100]`).
    pub name_order: [usize; TRAFFIC_NAME_ORDER_SIZE],
    /// `+0x214`: cursor into `name_order`.
    pub name_order_index: usize,
    /// `+0x218`: count of active cars in `elems`.
    pub num_active: usize,
    /// `+0x220`: effective active car budget (`num_elems`).
    pub num_elems: usize,
    /// `+0x25c`: set at the end of `GameInit`.
    pub unknown_25c: bool,
    /// `+0x23c`: active camera world position copied by `AI`.
    pub cam_pos: [f32; 3],
    /// `+0x248`: active camera world direction copied by `AI`.
    pub cam_dir: [f32; 3],
    /// `+0x260`: spawn/cull accumulator in ms (`AI` resets at `>= 350`).
    pub spawn_timer: u32,
    /// `+0x268`: parking lane-change accumulator in ms (`AI` triggers at `> 5000`).
    pub lane_change_timer: u32,
}

impl Default for TrafficCarRuntime {
    fn default() -> Self {
        Self {
            spawn_enabled: false,
            elems: Vec::new(),
            unknown_78: 0,
            pools: Vec::new(),
            pool_sizes: Vec::new(),
            name_order: [0; TRAFFIC_NAME_ORDER_SIZE],
            name_order_index: 0,
            num_active: 0,
            num_elems: 0,
            unknown_25c: false,
            cam_pos: [0.0; 3],
            cam_dir: [0.0, 0.0, 1.0],
            spawn_timer: 0,
            lane_change_timer: 0,
        }
    }
}

impl TrafficCarRuntime {
    /// Resolve active slot `slot` into its pooled [`TrafficCarElement`].
    pub fn element_at(&self, slot: usize) -> Option<&TrafficCarElement> {
        let (pool_idx, elem_idx) = (*self.elems.get(slot)?)?;
        self.pools.get(pool_idx)?.elements.get(elem_idx)
    }

    /// Resolve active slot `slot` mutably into its pooled [`TrafficCarElement`].
    pub fn element_at_mut(&mut self, slot: usize) -> Option<&mut TrafficCarElement> {
        let (pool_idx, elem_idx) = (*self.elems.get(slot)?)?;
        self.pools.get_mut(pool_idx)?.elements.get_mut(elem_idx)
    }

    /// Tear down runtime pools and active slot pointers for `GameDone` (`0x4b8010`).
    pub fn clear_for_game_done(&mut self) {
        self.elems.clear();
        self.pools.clear();
        self.pool_sizes.clear();
        self.num_active = 0;
        self.name_order_index = 0;
    }
}

/// Static state owned by `C_traffic_car` (`C_trf_c.h:206-224`, `C_trf_c.cpp:42-70`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrafficCarStatics {
    /// Police traffic count (`GAME 0x63d810`, `chlupac_count`).
    pub chlupac_count: i32,
    /// Mafia traffic count (`GAME 0x63d80c`, `mafian_count`).
    pub mafian_count: i32,
    /// Traffic hidden flag (`GAME 0x63d809`, `scipni_vcil`).
    pub scipni_vcil: bool,
    /// Traffic sleep flag (`GAME 0x63d808`, `dame_slofika_vcil`).
    pub dame_slofika_vcil: bool,
    /// Next suffix counter for `"Corle auto"` / `"Police auto"` (`GAME 0x63d878`, `cores_count`).
    pub cores_count: i32,
    /// Registered mission bridges (`GAME 0x63d854`, `v_bridges`).
    pub v_bridges: Vec<TrafficCarBridge>,
    /// Active traffic elements (`GAME 0x63d844`, `v_elems`).
    pub v_elems: Vec<TrafficListSlot>,
    /// Parked traffic elements (`GAME 0x63d834`, `v_elems_parking`).
    pub v_elems_parking: Vec<TrafficListSlot>,
    /// External traffic elements (`GAME 0x63d868`, `v_elems_external`).
    pub v_elems_external: Vec<TrafficCarElement>,
    /// Cars in `v_car_corovacka` (`GAME 0x63d824`).
    pub v_car_corovacka: Vec<ActorReferenceId>,
    /// Active mafia chase entries (`GAME 0x63d814`, `v_mafian`).
    pub v_mafian: Vec<TrafficCarMafian>,
}

impl TrafficCarStatics {
    /// Port of `C_traffic_car::ChlupatejVystrik` (GAME VA `0x4b9560`, RVA `0xb9560`):
    /// decrements `chlupac_count` and clamps at 0.
    pub fn chlupatej_vystrik(&mut self) {
        self.chlupac_count = self.chlupac_count.wrapping_sub(1);
        if self.chlupac_count < 0 {
            self.chlupac_count = 0;
        }
    }

    /// Port of `C_traffic_car::MafianVystrik` (GAME VA `0x4b9580`, RVA `0xb9580`;
    /// verified in `Game.exe 0x4b9580..0x4b9597`): decrements `mafian_count`
    /// and clamps at 0.
    pub fn mafian_vystrik(&mut self) {
        self.mafian_count = self.mafian_count.wrapping_sub(1);
        if self.mafian_count < 0 {
            self.mafian_count = 0;
        }
    }

    /// Update `cores_count` from one car actor frame name as in
    /// `C_traffic_car::GameInit` (`Game.exe 0x4b7f71..0x4b7fb7`).
    pub fn observe_corle_auto_name(&mut self, name: &[u8]) {
        if let Some(value) = parse_corle_auto_index(name) {
            let value = value as i32;
            if value > self.cores_count {
                self.cores_count = value.wrapping_add(1);
            }
        }
    }

    /// Reset counters cleared at the start of `C_traffic_car::GameInit`
    /// (`Game.exe 0x4b54e6..0x4b54f1`).
    pub fn reset_for_game_init(&mut self) {
        self.chlupac_count = 0;
        self.mafian_count = 0;
    }

    /// Clear visibility/sleep flags at the end of `C_traffic_car::GameInit`
    /// (`Game.exe 0x4b7fcc..0x4b7fd9`).
    pub fn finish_game_init(&mut self) {
        self.dame_slofika_vcil = false;
        self.scipni_vcil = false;
    }

    /// Clear static vectors torn down by `C_traffic_car::GameDone`
    /// (`Game.exe 0x4b8010`, `C_trf_c.cpp:3190,3193,3288-3289`).
    pub fn clear_for_game_done(&mut self) {
        self.v_bridges.clear();
        self.v_elems_parking.clear();
        self.v_mafian.clear();
        self.v_elems_external.clear();
    }
}

/// Deterministic spawn plan produced by `C_traffic_car::GameInit`
/// (`Game.exe 0x4b59f4..0x4b5cc0`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrafficCarPlan {
    pub num_elems: usize,
    pub name_order: [usize; TRAFFIC_NAME_ORDER_SIZE],
    pub pool_sizes: Vec<usize>,
}

/// Compute `num_elems`, `name_order[100]`, and `pool_sizes[0..entries.len()]`
/// using exact PC24 single-precision arithmetic matching `C_traffic_car::GameInit`
/// (`Game.exe 0x4b59f4..0x4b5cc0`, mafia-re `game/vehicles/C_trf_c.cpp:2797-2867`).
///
/// - Accumulates `total` in reverse entry order (`n = num_names - 1` down to `0`)
///   with `police` taking precedence over `mafia`.
/// - Returns `None` if `entries` is empty, `total` is zero/non-positive/non-finite,
///   or `num_elems <= 0`.
/// - Runs the weighted Bresenham accumulator with the exact x87 `!(acc[k] >= 1.0f)`
///   branch (`Game.exe 0x4b5b86..0x4b5b93`: `fcomp 1.0f; fnstsw ax; and eax, 0x100; je`).
/// - Computes each entry's `pool_sizes[n]` as the cyclic sliding-window maximum
///   of width `num_elems` over `name_order[0..100]`.
pub fn compute_traffic_car_plan(
    entries: &[TrafficCarNameEntry],
    tuning: &TrafficTuning,
    data_num_elems: i32,
) -> Option<TrafficCarPlan> {
    if entries.is_empty() {
        return None;
    }

    let elems_coeff = f32::from_bits(tuning.elems_coeff_bits());
    let mafian_coeff = f32::from_bits(tuning.mafian_coeff_bits());
    let police_coeff = f32::from_bits(tuning.police_coeff_bits());

    // Reverse accumulation matching Game.exe 0x4b5a0d..0x4b5a39.
    let mut total = 0.0_f32;
    for entry in entries.iter().rev() {
        if entry.police {
            total = add(total, mul(police_coeff, entry.weight));
        } else if entry.mafia {
            total = add(total, mul(mafian_coeff, entry.weight));
        } else {
            total = add(total, entry.weight);
        }
    }
    if !total.is_finite() || total <= 0.0 {
        return None;
    }

    // Effective active car count (Game.exe 0x4b5a50..0x4b5a94).
    let mut num_elems = ftol_low_word(mul(data_num_elems as f32, elems_coeff));
    if elems_coeff > TRAFFIC_ELEMS_COEFF_FLOOR && num_elems == 0 {
        num_elems = 1;
    }
    if num_elems <= 0 {
        return None;
    }
    let num_elems = num_elems as usize;

    let scale = div(1.0_f32, total);
    if !scale.is_finite() || scale <= 0.0 {
        return None;
    }

    // Weighted Bresenham accumulator (Game.exe 0x4b5b31..0x4b5bc8).
    let mut acc = vec![0.0_f32; entries.len()];
    let mut name_order = [0usize; TRAFFIC_NAME_ORDER_SIZE];
    let mut k = 0usize;
    let mut m = 0usize;
    let step_cap = (TRAFFIC_NAME_ORDER_SIZE + 2)
        .saturating_mul(entries.len())
        .saturating_mul(16)
        .max(4096);
    let mut steps = 0usize;

    while m < TRAFFIC_NAME_ORDER_SIZE {
        if steps >= step_cap {
            return None;
        }
        steps += 1;
        let entry = &entries[k];
        let mut x = mul(scale, entry.weight);
        if entry.police {
            x = mul(x, police_coeff);
        } else if entry.mafia {
            x = mul(x, mafian_coeff);
        }
        acc[k] = add(acc[k], x);
        // Exact x87 `!(acc[k] >= 1.0f)` check (`0x4b5b8e: and eax, 0x100`).
        if acc[k].is_nan() || acc[k] < 1.0_f32 {
            k += 1;
            if k >= entries.len() {
                k = 0;
            }
            continue;
        }
        acc[k] = sub(acc[k], 1.0_f32);
        name_order[m] = k;
        k += 1;
        if k >= entries.len() {
            k = 0;
        }
        m += 1;
    }

    // Cyclic sliding-window maximum of width `num_elems` (Game.exe 0x4b5c07..0x4b5cc0).
    let mut pool_sizes = vec![0usize; entries.len()];
    for p in 0..TRAFFIC_NAME_ORDER_SIZE {
        acc.fill(0.0);
        for c in 0..num_elems {
            let at = (p + c) % TRAFFIC_NAME_ORDER_SIZE;
            let idx = name_order[at];
            acc[idx] = add(acc[idx], 1.0_f32);
        }
        for (pool, &count) in pool_sizes.iter_mut().zip(&acc) {
            if (*pool as f32) < count {
                *pool = ftol_low_word(count) as usize;
            }
        }
    }

    Some(TrafficCarPlan {
        num_elems,
        name_order,
        pool_sizes,
    })
}

/// Select the enabled color indices for car name entry `entry_index` given
/// `ncolors = GetCarMaxColor(id) + 1` and the entry's `max_colors` cap,
/// matching `C_traffic_car::GameInit` (`Game.exe 0x4b5cdb..0x4b5d8d`, mafia-re
/// `game/vehicles/C_trf_c.cpp:2871-2905`).
///
/// - When `ncolors == 0`: returns empty `Vec` (triggering native `last < 0` bailout).
/// - When `ncolors <= max_colors`: keeps all `[0..ncolors)` (capped at 10).
/// - When `ncolors > max_colors`:
///   - Odd `entry_index`: keeps `[0..max_colors)` (zeroes `[max_colors..10)`).
///   - Even `entry_index`: keeps `[ncolors - max_colors..ncolors)` (zeroes `[0..ncolors - max_colors)`).
pub fn select_valid_colors(entry_index: usize, ncolors: usize, max_colors: usize) -> Vec<usize> {
    let ncolors = ncolors.min(TRAFFIC_MAX_CAR_COLORS);
    if ncolors == 0 {
        return Vec::new();
    }
    let mut colors = [false; TRAFFIC_MAX_CAR_COLORS];
    colors[..ncolors].fill(true);
    if ncolors > max_colors {
        if entry_index & 1 != 0 {
            if max_colors < TRAFFIC_MAX_CAR_COLORS {
                colors[max_colors..].fill(false);
            }
        } else {
            let drop_count = ncolors - max_colors;
            colors[..drop_count].fill(false);
        }
    }
    colors
        .iter()
        .enumerate()
        .filter_map(|(idx, &enabled)| enabled.then_some(idx))
        .collect()
}

fn parse_c_atoi(bytes: &[u8]) -> i32 {
    let mut idx = 0usize;
    while idx < bytes.len() && matches!(bytes[idx], b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c) {
        idx += 1;
    }
    let mut negative = false;
    if idx < bytes.len() {
        if bytes[idx] == b'-' {
            negative = true;
            idx += 1;
        } else if bytes[idx] == b'+' {
            idx += 1;
        }
    }
    let mut acc: i32 = 0;
    while idx < bytes.len() && bytes[idx].is_ascii_digit() {
        acc = acc
            .wrapping_mul(10)
            .wrapping_add(i32::from(bytes[idx] - b'0'));
        idx += 1;
    }
    if negative {
        acc.wrapping_neg()
    } else {
        acc
    }
}

/// Parse the numeric suffix of a `"Corle auto<n>"` car frame name as in
/// `C_traffic_car::GameInit` (`Game.exe 0x4b7f71..0x4b7fa9`:
/// `strncmp("Corle auto", name, 10) == 0` followed by `atoi(name + 10)`).
///
/// Returns `None` if `name` does not begin with `"Corle auto"` or if `atoi`
/// produces a negative integer; otherwise returns `Some(v as u32)`.
pub fn parse_corle_auto_index(name: &[u8]) -> Option<u32> {
    const PREFIX: &[u8] = b"Corle auto";
    let trimmed = match name.iter().position(|&b| b == 0) {
        Some(end) => &name[..end],
        None => name,
    };
    let tail = trimmed.strip_prefix(PREFIX)?;
    u32::try_from(parse_c_atoi(tail)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn constructed() -> TrafficCarState {
        let mut state = TrafficCarState::allocation(TrafficCarSeed {
            bytes_00_26b: [0xaa; 0x26c],
        });
        state.complete_constructor();
        state
    }

    #[test]
    fn constructor_stores_exact_zero_and_float_words() {
        let state = constructed();
        for offset in [0x220, 0x21c, 0x234, 0x238] {
            assert_eq!(state.word(offset), 0, "{offset:#x}");
        }
        assert_eq!(state.word(0x224), 0x43340000);
        assert_eq!(state.word(0x228), 0x43160000);
        assert_eq!(state.word(0x22c), 0x432a0000);
        assert_eq!(
            f32::from_le_bytes(state.bytes[0x224..0x228].try_into().unwrap()),
            180.0
        );
        assert_eq!(
            f32::from_le_bytes(state.bytes[0x228..0x22c].try_into().unwrap()),
            150.0
        );
        assert_eq!(
            f32::from_le_bytes(state.bytes[0x22c..0x230].try_into().unwrap()),
            170.0
        );
        assert_eq!(state.elements(), &[]);
        // Untouched allocation survives outside the constructor writes.
        assert_eq!(state.bytes[0x00], 0xaa);
    }

    #[test]
    fn tuning_defaults_match_original_constant_writes() {
        let tuning = TrafficTuning::construction_defaults();
        assert_eq!(tuning.unit_floats, [0x3f800000; 3]);
        let mut tuning = tuning;
        tuning.copy_source = 0x12345678;
        tuning.init_copy();
        assert_eq!(tuning.copy_target, 0x12345678);
    }

    #[test]
    fn load_version_decodes_known_and_unknown_words() {
        assert_eq!(TrafficLoadVersion::decode(4), TrafficLoadVersion::V4);
        assert_eq!(TrafficLoadVersion::decode(5), TrafficLoadVersion::V5);
        assert_eq!(TrafficLoadVersion::decode(0), TrafficLoadVersion::Unknown);
        assert_eq!(TrafficLoadVersion::decode(6), TrafficLoadVersion::Unknown);
        assert_eq!(
            TrafficLoadVersion::decode(u32::MAX),
            TrafficLoadVersion::Unknown
        );
    }

    #[test]
    fn element_accounting_counts_whole_records() {
        let mut state = constructed();
        assert_eq!(state.element_count(), 0);
        state.replace_elements(vec![0u8; 0x40]);
        assert_eq!(state.element_count(), 2);
        assert_eq!(state.elements().len(), 0x40);
    }

    #[test]
    fn tuning_coefficients_map_to_pr3_static_order() {
        let tuning = TrafficTuning::construction_defaults();
        assert_eq!(tuning.elems_coeff_bits(), 0x3f800000);
        assert_eq!(tuning.mafian_coeff_bits(), 0x3f800000);
        assert_eq!(tuning.police_coeff_bits(), 0x3f800000);
    }

    #[test]
    fn decrement_count_clamps_at_zero() {
        let mut count = TrafficCarCount::new(2);
        count.decrement();
        assert_eq!(count.value(), 1);
        count.decrement();
        assert_eq!(count.value(), 0);
        count.decrement();
        assert_eq!(count.value(), 0);
        let mut negative = TrafficCarCount::new(-5);
        negative.decrement();
        assert_eq!(negative.value(), 0);
    }

    #[test]
    fn savegame_tag_round_trips_and_rejects_mismatch() {
        assert_eq!(encode_traffic_savegame_tag(), [1, 0]);
        assert_eq!(decode_traffic_savegame_tag(&[1, 0]), Ok(()));
        assert_eq!(
            decode_traffic_savegame_tag(&[2, 0]),
            Err(TrafficSaveGameError::UnexpectedTag {
                expected: 1,
                observed: 2
            })
        );
        assert_eq!(
            decode_traffic_savegame_tag(&[1]),
            Err(TrafficSaveGameError::Truncated {
                expected: 2,
                observed: 1
            })
        );
    }

    #[test]
    fn savedata_round_trips_names_and_rejects_truncation() {
        let mut first = [0u8; TRAFFIC_NAME_SIZE];
        first[..4].copy_from_slice(b"taxi");
        let payload = TrafficSaveData {
            tuning_224: 0x43340000,
            tuning_228: 0x43160000,
            tuning_22c: 0x432a0000,
            field_21c: 7,
            names: vec![first, [0xabu8; TRAFFIC_NAME_SIZE]],
        };
        let bytes = payload.encode();
        assert_eq!(bytes.len(), 24 + 2 * TRAFFIC_NAME_SIZE);
        let (decoded, consumed) = TrafficSaveData::decode(&bytes).unwrap();
        assert_eq!(decoded, payload);
        assert_eq!(consumed, bytes.len());
        assert_eq!(
            TrafficSaveData::decode(&bytes[..23]),
            Err(TrafficSaveGameError::Truncated {
                expected: 24,
                observed: 23
            })
        );
        let mut bad_version = bytes.clone();
        bad_version[0] = 6;
        assert!(TrafficSaveData::decode(&bad_version).is_err());
    }

    #[derive(Default)]
    struct MockRemoveCarBackend {
        events: Vec<String>,
    }

    impl TrafficRemoveCarBackend for MockRemoveCarBackend {
        fn del_driver_man(&mut self, model: FrameKey) {
            self.events.push(format!("del_driver:{}", model.0));
        }

        fn unlink_and_release_frame(&mut self, model: FrameKey) {
            self.events.push(format!("release:{}", model.0));
        }
    }

    #[test]
    fn rva_bad80_remove_all_cars_deactivates_active_external_slots_only() {
        assert_eq!(REMOVE_ALL_CARS_ENTRY, 0x4bad80);
        let mut runtime = TrafficCarRuntime {
            elems: vec![Some((0, 0)), Some((0, 1)), Some((0, 2)), None],
            pools: vec![TrafficCarPool {
                name_index: 0,
                elements: vec![
                    TrafficCarElement {
                        active: true,
                        external: true,
                        ..TrafficCarElement::default()
                    },
                    TrafficCarElement {
                        active: true,
                        external: false,
                        ..TrafficCarElement::default()
                    },
                    TrafficCarElement {
                        active: false,
                        external: true,
                        ..TrafficCarElement::default()
                    },
                ],
            }],
            num_elems: 4,
            ..TrafficCarRuntime::default()
        };
        let mut deactivated = Vec::new();
        let count = remove_all_cars(&mut runtime, |rt, idx, game_done| {
            deactivated.push((idx, game_done));
            if let Some(elem) = rt.element_at_mut(idx) {
                elem.active = false;
            }
        });
        assert_eq!(count, 1);
        assert_eq!(deactivated, vec![(0, false)]);
        assert!(!runtime.element_at(0).unwrap().active);
        assert!(runtime.element_at(1).unwrap().active);
    }

    #[test]
    fn rva_bbe90_remove_car_tears_down_external_and_pooled_entries() {
        assert_eq!(REMOVE_CAR_ENTRY, 0x4bbe90);
        let ext_car = ActorReferenceId::from_existing(50);
        let pool_car = ActorReferenceId::from_existing(60);
        let missing_car = ActorReferenceId::from_existing(70);

        let mut runtime = TrafficCarRuntime {
            elems: vec![Some((0, 0))],
            pools: vec![TrafficCarPool {
                name_index: 0,
                elements: vec![TrafficCarElement {
                    active: true,
                    car: Some(pool_car),
                    driver: Some(driver::AiDriver::new()),
                    driver_model: Some(FrameKey(201)),
                    passenger_model: Some(FrameKey(202)),
                    ..TrafficCarElement::default()
                }],
            }],
            num_elems: 1,
            ..TrafficCarRuntime::default()
        };
        let mut statics = TrafficCarStatics {
            v_elems: vec![
                TrafficListSlot { frame: 1, car: 60 },
                TrafficListSlot { frame: 2, car: 99 },
            ],
            v_elems_external: vec![TrafficCarElement {
                active: true,
                external: true,
                car: Some(ext_car),
                driver: Some(driver::AiDriver::new()),
                driver_model: Some(FrameKey(101)),
                passenger_model: None,
                ..TrafficCarElement::default()
            }],
            ..TrafficCarStatics::default()
        };

        let mut backend = MockRemoveCarBackend::default();
        assert!(remove_car(
            &mut runtime,
            &mut statics,
            ext_car,
            &mut backend
        ));
        assert!(statics.v_elems_external.is_empty());
        assert_eq!(backend.events, vec!["del_driver:101", "release:101"]);

        backend.events.clear();
        assert!(remove_car(
            &mut runtime,
            &mut statics,
            pool_car,
            &mut backend
        ));
        assert_eq!(runtime.elems[0], None);
        assert_eq!(statics.v_elems, vec![TrafficListSlot { frame: 2, car: 99 }]);
        assert_eq!(
            backend.events,
            vec![
                "del_driver:201",
                "release:201",
                "del_driver:202",
                "release:202",
            ]
        );

        assert!(!remove_car(
            &mut runtime,
            &mut statics,
            missing_car,
            &mut backend
        ));
    }

    #[derive(Default)]
    struct MockScipniBackend {
        night: bool,
        upper: bool,
        events: Vec<String>,
    }

    impl TrafficScipniBackend for MockScipniBackend {
        fn is_night_mission(&self) -> bool {
            self.night
        }

        fn get_upper_coll_on(&self, _car: u32) -> bool {
            self.upper
        }

        fn set_main_lights(&mut self, car: u32, on: bool) {
            self.events.push(format!("lights:{car}:{on}"));
        }

        fn set_dynamic_colls_on(&mut self, car: u32, on: bool, upper: bool) {
            self.events.push(format!("colls:{car}:{on}:{upper}"));
        }

        fn set_frame_on(&mut self, frame: u32, on: bool) {
            self.events.push(format!("frame_on:{frame}:{on}"));
        }

        fn update_frame(&mut self, frame: u32) {
            self.events.push(format!("frame_upd:{frame}"));
        }

        fn update_car(&mut self, car: u32, time_ms: u32) {
            self.events.push(format!("car_upd:{car}:{time_ms}"));
        }
    }

    #[test]
    fn rva_aaa00_scipni_hides_and_shows_traffic_cars() {
        // C_traffic_car::Scipni GAME RVA 0xaaa00 (VA 0x4aaa00).
        assert_eq!(SCIPNI_ENTRY, 0x4aaa00);
        let mut statics = TrafficCarStatics {
            v_elems: vec![
                TrafficListSlot { frame: 10, car: 1 },
                TrafficListSlot { frame: 20, car: 2 },
            ],
            ..TrafficCarStatics::default()
        };

        // Daytime hide: skips SetMainLights(false), iterates in reverse.
        let mut day = MockScipniBackend {
            night: false,
            upper: true,
            events: Vec::new(),
        };
        assert_eq!(scipni(&mut statics, true, &mut day), 2);
        assert!(statics.scipni_vcil);
        assert_eq!(
            day.events,
            vec![
                "colls:2:false:true",
                "frame_on:20:false",
                "frame_upd:20",
                "car_upd:2:1",
                "colls:1:false:true",
                "frame_on:10:false",
                "frame_upd:10",
                "car_upd:1:1",
            ]
        );

        // Nighttime hide: turns off main lights before disabling colls.
        let mut night = MockScipniBackend {
            night: true,
            upper: false,
            events: Vec::new(),
        };
        assert_eq!(scipni(&mut statics, true, &mut night), 2);
        assert_eq!(night.events[0], "lights:2:false");
        assert_eq!(night.events[5], "lights:1:false");

        // Show: unconditionally turns on main lights even during daytime.
        day.events.clear();
        assert_eq!(scipni(&mut statics, false, &mut day), 2);
        assert!(!statics.scipni_vcil);
        assert_eq!(day.events[0], "lights:2:true");
        assert_eq!(day.events[1], "colls:2:true:true");
        assert_eq!(day.events[2], "frame_on:20:true");
    }

    #[test]
    fn rva_b8540_get_parking_cars_returns_parking_list() {
        // C_traffic_car::GetParkingCars GAME RVA 0xb8540 (VA 0x4b8540).
        let mut lists = TrafficCarLists::default();
        assert!(get_parking_cars(&lists).is_empty());
        lists
            .parking_cars_mut()
            .push(TrafficListSlot { frame: 1, car: 2 });
        lists
            .parking_cars_mut()
            .push(TrafficListSlot { frame: 3, car: 4 });
        lists.elems_mut().push(TrafficListSlot { frame: 9, car: 9 });
        assert_eq!(
            get_parking_cars(&lists),
            &[
                TrafficListSlot { frame: 1, car: 2 },
                TrafficListSlot { frame: 3, car: 4 }
            ]
        );
    }

    #[test]
    fn rva_a9ca0_get_elems_returns_traffic_list() {
        // C_traffic_car::GetElems GAME RVA 0xa9ca0 (VA 0x4a9ca0).
        let mut lists = TrafficCarLists::default();
        assert!(get_elems(&lists).is_empty());
        lists.elems_mut().push(TrafficListSlot { frame: 7, car: 8 });
        lists
            .parking_cars_mut()
            .push(TrafficListSlot { frame: 1, car: 1 });
        assert_eq!(get_elems(&lists), &[TrafficListSlot { frame: 7, car: 8 }]);
    }

    #[test]
    fn rva_ab120_vfunc_38_always_false() {
        // C_traffic_car::vfunc_38 GAME RVA 0xab120 (VA 0x4ab120).
        assert!(!traffic_car_vfunc_38([0; 12]));
        assert!(!traffic_car_vfunc_38([
            1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12
        ]));
        assert!(!traffic_car_vfunc_38([i32::MIN; 12]));
    }

    #[test]
    fn rva_bc150_save_game_size_adds_two() {
        // C_traffic_car::SaveGameGetSize GAME RVA 0xbc150 (VA 0x4bc150).
        assert_eq!(TRAFFIC_SAVE_GAME_EXTRA, 2);
        assert_eq!(traffic_car_save_game_size(0), 2);
        assert_eq!(traffic_car_save_game_size(41), 43);
        assert_eq!(
            traffic_car_save_game_size(i32::MAX),
            i32::MIN.wrapping_add(1)
        );
    }

    #[test]
    fn rva_aab20_duplicate_from_copies_words_and_names() {
        // C_traffic_car::DuplicateFrom GAME RVA 0xaab20 (VA 0x4aab20).
        let mut source = constructed();
        source.put_load_word(0x21c, 0x11111111);
        source.put_load_word(0x224, 0x22222222);
        source.put_load_word(0x228, 0x33333333);
        source.put_load_word(0x22c, 0x44444444);
        source.replace_elements(vec![0x5au8; 0x40]);
        let mut target = constructed();
        target.put_load_word(0x224, 0xdeadbeef);
        target.duplicate_from(&source);
        for (offset, word) in [
            (0x21c, 0x11111111u32),
            (0x224, 0x22222222),
            (0x228, 0x33333333),
            (0x22c, 0x44444444),
        ] {
            assert_eq!(target.word(offset), word, "{offset:#x}");
        }
        assert_eq!(target.elements(), &[0x5au8; 0x40]);
        // Untouched words outside the four copied offsets survive.
        assert_eq!(target.word(0x220), 0);
    }

    #[derive(Default)]
    struct MockCorovackaBackend {
        events: Vec<String>,
    }

    impl TrafficCorovackaBackend for MockCorovackaBackend {
        fn del_driver_man(&mut self, model: FrameKey) {
            self.events.push(format!("del_driver:{}", model.0));
        }

        fn set_frame_on(&mut self, model: FrameKey, on: bool) {
            self.events.push(format!("frame_on:{}:{on}", model.0));
        }

        fn update_frame(&mut self, model: FrameKey) {
            self.events.push(format!("frame_upd:{}", model.0));
        }

        fn clear_car_owner(&mut self, car: ActorReferenceId, seat: usize) {
            self.events
                .push(format!("clear_owner:{}:{seat}", car.identity()));
        }
    }

    #[test]
    fn rva_b8480_corovacka_detaches_passenger_or_driver_model() {
        // C_traffic_car::Corovacka GAME RVA 0xb8480 (VA 0x4b8480).
        assert_eq!(COROVACKA_ENTRY, 0x4b8480);
        let car1 = ActorReferenceId::from_existing(11);
        let car2 = ActorReferenceId::from_existing(12);
        let unknown = ActorReferenceId::from_existing(99);
        let mut elems = vec![
            TrafficCarElement {
                car: Some(car1),
                driver_model: Some(FrameKey(100)),
                passenger_model: Some(FrameKey(101)),
                ..TrafficCarElement::default()
            },
            TrafficCarElement {
                car: Some(car2),
                driver_model: Some(FrameKey(200)),
                passenger_model: None,
                ..TrafficCarElement::default()
            },
        ];
        let mut statics = TrafficCarStatics::default();
        let mut backend = MockCorovackaBackend::default();

        // Unknown car -> None, no side effects.
        assert_eq!(
            corovacka(&mut elems, &mut statics, unknown, &mut backend),
            None
        );
        assert!(statics.v_car_corovacka.is_empty());

        // Car with passenger_model -> takes passenger_model (clears it), preserves driver_model.
        assert_eq!(
            corovacka(&mut elems, &mut statics, car1, &mut backend),
            Some(FrameKey(101))
        );
        assert_eq!(elems[0].passenger_model, None);
        assert_eq!(elems[0].driver_model, Some(FrameKey(100)));
        assert!(elems[0].driver_out);
        assert_eq!(statics.v_car_corovacka, vec![car1]);
        assert_eq!(
            backend.events,
            vec![
                "del_driver:101",
                "frame_on:101:false",
                "frame_upd:101",
                "clear_owner:11:0",
            ]
        );

        // Car with only driver_model -> returns driver_model without clearing slot.
        backend.events.clear();
        assert_eq!(
            corovacka(&mut elems, &mut statics, car2, &mut backend),
            Some(FrameKey(200))
        );
        assert_eq!(elems[1].driver_model, Some(FrameKey(200)));
        assert!(elems[1].driver_out);
        assert_eq!(statics.v_car_corovacka, vec![car1, car2]);
    }

    #[derive(Default)]
    struct MockTrafficAiBackend {
        cam_pos: [f32; 3],
        cam_dir: [f32; 3],
        effects: i32,
        player_pos: Option<[f32; 3]>,
        unstable: bool,
        tick_ok: bool,
        park_scheduled: bool,
        door_outcome: Option<TrafficDoorAnimOutcome>,
        events: Vec<String>,
    }

    impl TrafficAiBackend for MockTrafficAiBackend {
        fn active_camera_pose(&self) -> ([f32; 3], [f32; 3]) {
            (self.cam_pos, self.cam_dir)
        }

        fn game_effects_level(&self) -> i32 {
            self.effects
        }

        fn player_world_pos(&self) -> Option<[f32; 3]> {
            self.player_pos
        }

        fn activate_elems(&mut self, update: bool, index: i32) {
            self.events.push(format!("activate:{update}:{index}"));
        }

        fn deactivate_elem(&mut self, slot: usize, game_done: bool) {
            self.events.push(format!("deactivate:{slot}:{game_done}"));
        }

        fn is_car_rendered(&self, _car: ActorReferenceId) -> bool {
            false
        }

        fn car_world_pos(&self, _car: ActorReferenceId) -> [f32; 3] {
            [10.0, 0.0, 0.0]
        }

        fn car_pos(&self, _car: ActorReferenceId) -> [f32; 3] {
            [2.0, 0.0, 0.0]
        }

        fn frame_pos(&self, _frame: FrameKey) -> [f32; 3] {
            [2.0, 0.0, 0.0]
        }

        fn car_owner_raw(&self, _car: ActorReferenceId) -> u32 {
            0
        }

        fn is_vehicle_unstable(&self, _car: ActorReferenceId) -> bool {
            self.unstable
        }

        fn set_car_entry_pos(&mut self, car: ActorReferenceId, pos: [f32; 3]) {
            self.events
                .push(format!("entry_pos:{}:{}", car.identity(), pos[1] as i32));
        }

        fn check_camera_distance(&mut self, slot: usize, _pos: [f32; 3]) -> bool {
            self.events.push(format!("cam_dist:{slot}"));
            true
        }

        fn tick_driver(&mut self, slot: usize, time_ms: u32) -> bool {
            self.events.push(format!("tick_drv:{slot}:{time_ms}"));
            self.tick_ok
        }

        fn tick_door_anim(
            &mut self,
            slot: usize,
            getting_in: bool,
            _time_ms: u32,
        ) -> TrafficDoorAnimOutcome {
            self.events.push(format!("door_anim:{slot}:{getting_in}"));
            self.door_outcome.unwrap_or(TrafficDoorAnimOutcome::Running)
        }

        fn start_park_exit_anim(&mut self, slot: usize) {
            self.events.push(format!("start_park_exit:{slot}"));
        }

        fn try_schedule_park_lane_change(&mut self, slot: usize, _car_pos: [f32; 3]) -> bool {
            self.events.push(format!("try_park:{slot}"));
            self.park_scheduled
        }

        fn clear_blocking(&mut self, slot: usize, lock_index: usize) {
            self.events.push(format!("clear_block:{slot}:{lock_index}"));
        }

        fn update_lock_crosses(&mut self, slot: usize) {
            self.events.push(format!("upd_locks:{slot}"));
        }

        fn set_main_lights(&mut self, car: ActorReferenceId, on: bool) {
            self.events.push(format!("lights:{}:{on}", car.identity()));
        }

        fn on_crossing_passed(&mut self, slot: usize) {
            self.events.push(format!("cross_passed:{slot}"));
        }

        fn set_frame_on(&mut self, frame: FrameKey, on: bool) {
            self.events.push(format!("snd_on:{}:{on}", frame.0));
        }

        fn extend_driver_path(&mut self, slot: usize, last_node: u16, prev_node: u16) -> bool {
            self.events
                .push(format!("extend:{slot}:{last_node:#x}:{prev_node:#x}"));
            true
        }

        fn set_car_axis(&mut self, car: ActorReferenceId, axis: i32) {
            self.events
                .push(format!("axis:{}:{axis:#x}", car.identity()));
        }

        fn resolve_mutual_lane_blockers(&mut self, slot: usize) {
            self.events.push(format!("blockers:{slot}"));
        }
    }

    #[test]
    fn rva_afc40_ai_ticks_spawn_crossing_signals_and_axis_flags() {
        // C_traffic_car::AI GAME RVA 0xafc40 (VA 0x4afc40).
        assert_eq!(TRAFFIC_AI_ENTRY, 0x4afc40);
        let car = ActorReferenceId::from_existing(7);
        let mut drv = driver::AiDriver::new();
        drv.car_axis = 0x4;
        drv.state = driver::DRIVER_STATE_CROSSING_PASSED
            | driver::DRIVER_STATE_TURN_LEFT
            | (driver::DRIVER_STATE_SIGNAL_RIGHT << 16);
        let mut runtime = TrafficCarRuntime {
            spawn_enabled: true,
            elems: vec![Some((0, 0)), Some((0, 1))],
            pools: vec![TrafficCarPool {
                name_index: 0,
                elements: vec![
                    TrafficCarElement {
                        active: true,
                        frame: Some(FrameKey(30)),
                        car: Some(car),
                        driver: Some(drv),
                        driver_model: Some(FrameKey(31)),
                        ..TrafficCarElement::default()
                    },
                    TrafficCarElement {
                        active: true,
                        taken_over: true,
                        ..TrafficCarElement::default()
                    },
                ],
            }],
            num_active: 1,
            num_elems: 2,
            spawn_timer: 340,
            lane_change_timer: 4990,
            ..TrafficCarRuntime::default()
        };
        let mut statics = TrafficCarStatics::default();
        let mut backend = MockTrafficAiBackend {
            cam_pos: [0.0, 0.0, 0.0],
            cam_dir: [0.0, 0.0, 1.0],
            effects: OPTION_HIGH,
            player_pos: Some([0.0, 0.0, 0.0]),
            unstable: false,
            tick_ok: true,
            park_scheduled: true,
            door_outcome: None,
            events: Vec::new(),
        };

        // Hidden traffic (`scipni_vcil == true`) returns immediately.
        statics.scipni_vcil = true;
        traffic_ai(&mut runtime, &mut statics, 20, &mut backend);
        assert!(backend.events.is_empty());

        statics.scipni_vcil = false;
        traffic_ai(&mut runtime, &mut statics, 20, &mut backend);
        assert_eq!(runtime.spawn_timer, 0);
        assert_eq!(runtime.lane_change_timer, 0);
        assert!(backend.events.contains(&"activate:false:-1".to_string()));
        assert!(backend.events.contains(&"deactivate:1:false".to_string()));
        assert!(backend.events.contains(&"cross_passed:0".to_string()));
        assert!(backend.events.contains(&"snd_on:31:true".to_string()));
        // Near player (< 64.0 sq) adds VEHDETAIL_BODY_COLLS (0x10) to car_axis (0x4) -> 0x14.
        assert!(backend.events.contains(&"axis:7:0x14".to_string()));
        let drv_after = runtime.element_at(0).unwrap().driver.as_ref().unwrap();
        assert_eq!(
            drv_after.traffic_orders & driver::DRIVER_ORDER_PARK,
            driver::DRIVER_ORDER_PARK
        );
        assert_eq!(drv_after.state & driver::DRIVER_STATE_TURN_LEFT, 0);
        assert_ne!(drv_after.state & driver::DRIVER_STATE_SIGNAL_RIGHT, 0);
    }

    #[derive(Default)]
    struct MockTrafficUpdateBackend {
        dead_cars: Vec<ActorReferenceId>,
        inactive_cars: Vec<ActorReferenceId>,
        slow_cars: Vec<ActorReferenceId>,
        chase_done: Vec<ActorReferenceId>,
        dead_humans: Vec<ActorReferenceId>,
        events: Vec<String>,
    }

    impl TrafficUpdateBackend for MockTrafficUpdateBackend {
        fn car_act_state(&self, car: ActorReferenceId) -> u32 {
            if self.inactive_cars.contains(&car) {
                ACTSTATE_NONE
            } else {
                ACTSTATE_ACTIVE
            }
        }

        fn is_car_dead(&self, car: ActorReferenceId) -> bool {
            self.dead_cars.contains(&car)
        }

        fn car_speed(&self, car: ActorReferenceId) -> f32 {
            if self.slow_cars.contains(&car) {
                0.2
            } else {
                10.0
            }
        }

        fn tick_car(&mut self, car: ActorReferenceId, time_ms: u32) {
            self.events
                .push(format!("tick_car:{}:{time_ms}", car.identity()));
        }

        fn deactivate_elem(&mut self, slot: usize, game_done: bool) {
            self.events.push(format!("deactivate:{slot}:{game_done}"));
        }

        fn sledovacka_action_status(&self, car: ActorReferenceId) -> bool {
            self.chase_done.contains(&car)
        }

        fn sledovacka_remove_car(&mut self, car: ActorReferenceId) {
            self.events.push(format!("sled_remove:{}", car.identity()));
        }

        fn is_human_dead(&self, human: ActorReferenceId) -> bool {
            self.dead_humans.contains(&human)
        }

        fn human_use_car_out(&mut self, human: ActorReferenceId, car: ActorReferenceId) {
            self.events
                .push(format!("use_out:{}:{}", human.identity(), car.identity()));
        }

        fn shvestky_add_do_rici_actor(&mut self, actor: ActorReferenceId) {
            self.events.push(format!("do_rici:{}", actor.identity()));
        }
    }

    #[test]
    fn rva_b5270_update_ticks_live_cars_deactivates_dead_and_flushes_mafian() {
        // C_traffic_car::Update GAME RVA 0xb5270 (VA 0x4b5270).
        assert_eq!(TRAFFIC_UPDATE_ENTRY, 0x4b5270);
        let alive_car = ActorReferenceId::from_existing(1);
        let dead_car = ActorReferenceId::from_existing(2);
        let maf_car = ActorReferenceId::from_existing(3);
        let maf_h1 = ActorReferenceId::from_existing(4);
        let maf_h2 = ActorReferenceId::from_existing(5);

        let mut runtime = TrafficCarRuntime {
            elems: vec![Some((0, 0)), Some((0, 1))],
            pools: vec![TrafficCarPool {
                name_index: 0,
                elements: vec![
                    TrafficCarElement {
                        active: true,
                        car: Some(alive_car),
                        ..TrafficCarElement::default()
                    },
                    TrafficCarElement {
                        active: true,
                        car: Some(dead_car),
                        ..TrafficCarElement::default()
                    },
                ],
            }],
            num_active: 2,
            num_elems: 2,
            ..TrafficCarRuntime::default()
        };
        let mut statics = TrafficCarStatics {
            v_mafian: vec![TrafficCarMafian {
                car: maf_car,
                human1: maf_h1,
                human2: Some(maf_h2),
            }],
            ..TrafficCarStatics::default()
        };
        let mut backend = MockTrafficUpdateBackend {
            dead_cars: vec![dead_car],
            slow_cars: vec![maf_car],
            chase_done: vec![maf_car],
            dead_humans: vec![maf_h2],
            ..MockTrafficUpdateBackend::default()
        };

        traffic_update(&mut runtime, &mut statics, 16, &mut backend);
        assert!(statics.v_mafian.is_empty());
        assert_eq!(
            backend.events,
            vec![
                "tick_car:1:16",
                "deactivate:1:false",
                "sled_remove:3",
                "use_out:4:3",
                "do_rici:4",
                "do_rici:5",
                "do_rici:3",
            ]
        );
    }

    #[derive(Default)]
    struct MockTrafficHitBackend {
        positions: Vec<(ActorReferenceId, [f32; 3])>,
        hits: Vec<(ActorReferenceId, [f32; 3], f32)>,
    }

    impl TrafficHitBackend for MockTrafficHitBackend {
        fn car_pos(&self, car: ActorReferenceId) -> [f32; 3] {
            self.positions
                .iter()
                .find(|(id, _)| *id == car)
                .map_or([0.0; 3], |(_, p)| *p)
        }

        fn car_hit(
            &mut self,
            car: ActorReferenceId,
            _hit_type: i32,
            dir: [f32; 3],
            _pos: [f32; 3],
            _normal: [f32; 3],
            force: f32,
            _attacker: Option<ActorReferenceId>,
            _flags: u32,
            _frame: Option<FrameKey>,
        ) {
            self.hits.push((car, dir, force));
        }
    }

    #[test]
    fn rva_baad0_hit_propagates_linear_falloff_within_radius() {
        // C_traffic_car::Hit GAME RVA 0xbaad0 (VA 0x4baad0).
        assert_eq!(TRAFFIC_HIT_ENTRY, 0x4baad0);
        let near = ActorReferenceId::from_existing(1);
        let far = ActorReferenceId::from_existing(2);
        let inactive = ActorReferenceId::from_existing(3);
        let elems = vec![
            TrafficCarElement {
                active: true,
                car: Some(near),
                ..TrafficCarElement::default()
            },
            TrafficCarElement {
                active: true,
                car: Some(far),
                ..TrafficCarElement::default()
            },
            TrafficCarElement {
                active: false,
                car: Some(inactive),
                ..TrafficCarElement::default()
            },
        ];
        let mut backend = MockTrafficHitBackend {
            positions: vec![
                (near, [4.0, 0.0, 0.0]),
                (far, [12.0, 0.0, 0.0]),
                (inactive, [1.0, 0.0, 0.0]),
            ],
            hits: Vec::new(),
        };

        assert!(traffic_hit(
            &elems,
            5,
            [0.0; 3],
            [0.0; 3],
            [10.0, 0.0, 0.0],
            100.0,
            None,
            0,
            None,
            &mut backend,
        ));
        assert_eq!(backend.hits.len(), 1);
        assert_eq!(backend.hits[0].0, near);
        assert!((backend.hits[0].1[0] - 1.0).abs() < 1e-5);
        assert!((backend.hits[0].2 - 60.0).abs() < 1e-4);
    }

    type CollisionAnswer = (ActorReferenceId, Option<(f32, Option<ActorReferenceId>)>);

    struct MockTrafficCollisionBackend {
        answers: Vec<CollisionAnswer>,
    }

    impl TrafficCollisionBackend for MockTrafficCollisionBackend {
        fn car_is_possible_coll(
            &mut self,
            car: ActorReferenceId,
            _actor: ActorReferenceId,
            _v1: [f32; 3],
            _v2: [f32; 3],
            _radius: f32,
        ) -> Option<(f32, Option<ActorReferenceId>)> {
            self.answers
                .iter()
                .find(|(id, _)| *id == car)
                .and_then(|(_, ans)| *ans)
        }
    }

    #[test]
    fn rva_ba9c0_is_possible_coll_picks_nearest_under_one_and_skips_self() {
        // C_traffic_car::IsPossibleColl GAME RVA 0xba9c0 (VA 0x4ba9c0).
        assert_eq!(TRAFFIC_IS_POSSIBLE_COLL_ENTRY, 0x4ba9c0);
        let self_car = ActorReferenceId::from_existing(1);
        let car_too_far = ActorReferenceId::from_existing(2);
        let car_mid = ActorReferenceId::from_existing(3);
        let car_near = ActorReferenceId::from_existing(4);
        let elems = vec![
            TrafficCarElement {
                active: true,
                car: Some(self_car),
                ..TrafficCarElement::default()
            },
            TrafficCarElement {
                active: true,
                car: Some(car_too_far),
                ..TrafficCarElement::default()
            },
            TrafficCarElement {
                active: true,
                car: Some(car_mid),
                ..TrafficCarElement::default()
            },
            TrafficCarElement {
                active: true,
                car: Some(car_near),
                ..TrafficCarElement::default()
            },
        ];
        let mut backend = MockTrafficCollisionBackend {
            answers: vec![
                (self_car, Some((0.05, Some(self_car)))),
                (car_too_far, Some((1.5, Some(car_too_far)))),
                (car_mid, Some((0.7, Some(car_mid)))),
                (car_near, Some((0.3, Some(car_near)))),
            ],
        };
        let mut dist = 0.0;
        let mut coll = None;
        let hit = traffic_is_possible_coll(
            &elems,
            self_car,
            [0.0; 3],
            [0.0, 0.0, 1.0],
            1.0,
            &mut dist,
            Some(&mut coll),
            &mut backend,
        );
        assert!(hit);
        assert!((dist - 0.3).abs() < 1e-6);
        assert_eq!(coll, Some(car_near));

        // Only > 1.0 hits -> false and dist stays f32::MAX.
        let mut far_backend = MockTrafficCollisionBackend {
            answers: vec![(car_too_far, Some((1.01, Some(car_too_far))))],
        };
        let mut dist2 = 0.0;
        assert!(!traffic_is_possible_coll(
            &elems[1..2],
            self_car,
            [0.0; 3],
            [0.0, 0.0, 1.0],
            1.0,
            &mut dist2,
            None,
            &mut far_backend,
        ));
        assert_eq!(dist2, f32::MAX);
    }

    #[test]
    fn rva_aad20_load_data_parses_v4_v5_and_unknown_versions() {
        // C_traffic_car::LoadData GAME RVA 0xaad20 (VA 0x4aad20).
        assert_eq!(TRAFFIC_LOAD_DATA_ENTRY, 0x4aad20);
        let mut raw_rec = TrafficCarNameEntry {
            name: b"mafia".to_vec(),
            weight: 2.0,
            max_colors: 3,
            police: false,
            no_lane_change: true,
            mafia: true,
        }
        .to_record();
        // Put garbage after NUL to confirm v4 strcpy stops at NUL.
        raw_rec[6] = b'X';

        // Version 4 clears mafia flag and truncates name at NUL.
        let mut v4_bytes = Vec::new();
        v4_bytes.extend_from_slice(&4u32.to_le_bytes());
        v4_bytes.extend_from_slice(&190.0f32.to_le_bytes());
        v4_bytes.extend_from_slice(&140.0f32.to_le_bytes());
        v4_bytes.extend_from_slice(&165.0f32.to_le_bytes());
        v4_bytes.extend_from_slice(&9u32.to_le_bytes());
        v4_bytes.extend_from_slice(&1u32.to_le_bytes());
        v4_bytes.extend_from_slice(&raw_rec);

        let mut st4 = constructed();
        assert_eq!(
            traffic_load_data(&mut st4, &v4_bytes),
            (true, v4_bytes.len())
        );
        assert_eq!(st4.speed_word(), 190.0f32.to_bits());
        assert_eq!(st4.tuning_228_word(), 140.0f32.to_bits());
        assert_eq!(st4.tuning_22c_word(), 165.0f32.to_bits());
        assert_eq!(st4.field_21c_word(), 9);
        assert_eq!(st4.count_word(), 1);
        let parsed4 = st4.parse_name_entries();
        assert_eq!(parsed4.len(), 1);
        assert_eq!(parsed4[0].name, b"mafia");
        assert!(!parsed4[0].mafia);
        assert!(parsed4[0].no_lane_change);
        assert_eq!(st4.elements()[6], 0);

        // Version 5 preserves mafia flag verbatim.
        let mut v5_bytes = v4_bytes.clone();
        v5_bytes[0..4].copy_from_slice(&5u32.to_le_bytes());
        let mut st5 = constructed();
        assert_eq!(
            traffic_load_data(&mut st5, &v5_bytes),
            (true, v5_bytes.len())
        );
        let parsed5 = st5.parse_name_entries();
        assert!(parsed5[0].mafia);

        // Unknown version consumes only the 4-byte version word.
        let mut st_unk = constructed();
        assert_eq!(
            traffic_load_data(&mut st_unk, &[7, 0, 0, 0, 1, 2]),
            (true, 4)
        );
        assert_eq!(st_unk.count_word(), 0);

        // Crafted 24-byte buffers with negative (`0xffff_ffff`) or huge positive
        // (`0x7fff_ffff`) `num_names` must never over-allocate or OOM.
        let mut neg_buf = Vec::new();
        neg_buf.extend_from_slice(&5u32.to_le_bytes());
        for _ in 0..4 {
            neg_buf.extend_from_slice(&0u32.to_le_bytes());
        }
        neg_buf.extend_from_slice(&0xffff_ffffu32.to_le_bytes());
        let mut st_neg = constructed();
        assert_eq!(traffic_load_data(&mut st_neg, &neg_buf), (false, 24));
        assert_eq!(st_neg.count_word(), 0);
        assert!(st_neg.elements().is_empty());

        let mut huge_buf = neg_buf;
        huge_buf[20..24].copy_from_slice(&0x7fff_ffffu32.to_le_bytes());
        let mut st_huge = constructed();
        assert_eq!(traffic_load_data(&mut st_huge, &huge_buf), (false, 24));
        assert_eq!(st_huge.count_word(), 0);
        assert!(st_huge.elements().is_empty());
    }

    #[test]
    fn tuning_coeff_setters_round_trip() {
        // Working-name setters: no RVA claimed (inline static writes).
        let mut tuning = TrafficTuning::construction_defaults();
        tuning.set_elems_coeff_bits(0x3f000000);
        tuning.set_mafian_coeff_bits(0x3f800001);
        tuning.set_police_coeff_bits(0x40000000);
        assert_eq!(tuning.elems_coeff_bits(), 0x3f000000);
        assert_eq!(tuning.mafian_coeff_bits(), 0x3f800001);
        assert_eq!(tuning.police_coeff_bits(), 0x40000000);
        tuning.set_elems_coeff_bits(0x3f800000);
        assert_eq!(tuning.unit_floats, [0x3f800000, 0x3f800001, 0x40000000]);
    }

    #[test]
    fn tuning_copy_source_feeds_init_copy() {
        // Working-name setter: no RVA claimed (inline Init word write).
        let mut tuning = TrafficTuning::construction_defaults();
        tuning.set_copy_source(0xdeadbeef);
        tuning.init_copy();
        assert_eq!(tuning.copy_target, 0xdeadbeef);
        tuning.set_copy_source(0);
        tuning.init_copy();
        assert_eq!(tuning.copy_target, 0);
    }

    #[test]
    fn count_is_empty_agrees_with_value() {
        // Working-name query: no RVA claimed (direct count-word test).
        assert!(TrafficCarCount::new(0).is_empty());
        assert!(TrafficCarCount::new(-3).is_empty());
        assert!(!TrafficCarCount::new(1).is_empty());
        let mut count = TrafficCarCount::new(1);
        count.decrement();
        assert!(count.is_empty());
    }

    #[test]
    fn lists_len_and_emptiness_queries() {
        // Working-name queries: no RVA claimed (direct vector tests).
        let mut lists = TrafficCarLists::default();
        assert_eq!(lists.parking_len(), 0);
        assert_eq!(lists.elems_len(), 0);
        assert!(lists.is_parking_empty());
        assert!(lists.is_elems_empty());
        lists
            .parking_cars_mut()
            .push(TrafficListSlot { frame: 1, car: 2 });
        lists.elems_mut().push(TrafficListSlot { frame: 3, car: 4 });
        lists.elems_mut().push(TrafficListSlot { frame: 5, car: 6 });
        assert_eq!(lists.parking_len(), 1);
        assert_eq!(lists.elems_len(), 2);
        assert!(!lists.is_parking_empty());
        assert!(!lists.is_elems_empty());
        assert_eq!(get_parking_cars(&lists).len(), lists.parking_len());
        assert_eq!(get_elems(&lists).len(), lists.elems_len());
    }

    #[test]
    fn lists_clear_empties_both_vectors() {
        // Working-name clears: no RVA claimed (direct vector clear).
        let mut lists = TrafficCarLists::default();
        lists
            .parking_cars_mut()
            .push(TrafficListSlot { frame: 1, car: 1 });
        lists.elems_mut().push(TrafficListSlot { frame: 2, car: 2 });
        lists.clear_parking();
        assert!(lists.is_parking_empty());
        assert_eq!(lists.parking_len(), 0);
        assert!(!lists.is_elems_empty());
        lists.clear_elems();
        assert!(lists.is_elems_empty());
        assert_eq!(lists.elems_len(), 0);
        lists.clear_parking();
        lists.clear_elems();
        assert!(lists.is_parking_empty() && lists.is_elems_empty());
    }

    #[test]
    fn state_field_21c_and_reserved_220_words() {
        // Working-name getters: no RVA claimed (direct word reads).
        let mut state = constructed();
        assert_eq!(state.field_21c_word(), 0);
        assert_eq!(state.reserved_220_word(), 0);
        state.put_load_word(0x21c, 0x11223344);
        assert_eq!(state.field_21c_word(), 0x11223344);
        assert_eq!(state.word(0x21c), state.field_21c_word());
        // Constructor zero for 0x220 survives unrelated writes.
        state.put_load_word(0x21c, 0xffffffff);
        assert_eq!(state.reserved_220_word(), 0);
    }

    #[test]
    fn state_tuning_228_and_22c_words() {
        // Working-name getters: no RVA claimed (direct word reads).
        let state = constructed();
        assert_eq!(state.tuning_228_word(), 0x43160000);
        assert_eq!(state.tuning_22c_word(), 0x432a0000);
        let mut loaded = constructed();
        loaded.put_load_word(0x228, 0x01020304);
        loaded.put_load_word(0x22c, 0x05060708);
        assert_eq!(loaded.tuning_228_word(), 0x01020304);
        assert_eq!(loaded.tuning_22c_word(), 0x05060708);
        assert_eq!(loaded.speed_word(), 0x43340000);
    }

    #[test]
    fn state_reserved_230_word_round_trips() {
        // Working-name getter: no RVA claimed (direct word read).
        let mut state = constructed();
        assert_eq!(state.reserved_230_word(), 0xaaaaaaaa);
        state.put_load_word(0x230, 0x11223344);
        assert_eq!(state.reserved_230_word(), 0x11223344);
        assert_eq!(state.word(0x230), state.reserved_230_word());
        state.put_load_word(0x21c, 0xffffffff);
        assert_eq!(state.reserved_230_word(), 0x11223344);
    }

    #[test]
    fn tuning_copy_bits_round_trip() {
        // Working-name getters: no RVA claimed (direct word reads).
        let mut tuning = TrafficTuning::construction_defaults();
        assert_eq!(tuning.copy_source_bits(), 0);
        assert_eq!(tuning.copy_target_bits(), 0);
        tuning.set_copy_source(0x12345678);
        assert_eq!(tuning.copy_source_bits(), 0x12345678);
        assert_eq!(tuning.copy_target_bits(), 0);
        tuning.init_copy();
        assert_eq!(tuning.copy_target_bits(), 0x12345678);
    }

    #[test]
    fn lists_indexed_reads_match_vectors() {
        // Working-name indexed reads: no RVA claimed (direct vector index).
        let mut lists = TrafficCarLists::default();
        assert_eq!(lists.parking_car_at(0), None);
        assert_eq!(lists.elem_car_at(0), None);
        lists
            .parking_cars_mut()
            .push(TrafficListSlot { frame: 1, car: 2 });
        lists
            .parking_cars_mut()
            .push(TrafficListSlot { frame: 3, car: 4 });
        lists.elems_mut().push(TrafficListSlot { frame: 7, car: 8 });
        assert_eq!(
            lists.parking_car_at(0),
            Some(&TrafficListSlot { frame: 1, car: 2 })
        );
        assert_eq!(
            lists.parking_car_at(1),
            Some(&TrafficListSlot { frame: 3, car: 4 })
        );
        assert_eq!(lists.parking_car_at(2), None);
        assert_eq!(
            lists.elem_car_at(0),
            Some(&TrafficListSlot { frame: 7, car: 8 })
        );
        assert_eq!(lists.elem_car_at(1), None);
    }

    #[test]
    fn state_has_names_tracks_element_bytes() {
        // Working-name presence query: no RVA claimed (direct num_names test).
        let mut state = constructed();
        assert!(!state.has_names());
        state.replace_elements(vec![0u8; TRAFFIC_NAME_SIZE]);
        assert!(state.has_names());
        state.replace_elements(Vec::new());
        assert!(!state.has_names());
    }

    #[test]
    fn state_names_byte_len_counts_payload() {
        // Working-name size query: no RVA claimed (inline SIZE * count).
        let mut state = constructed();
        assert_eq!(state.names_byte_len(), 0);
        state.replace_elements(vec![0xabu8; TRAFFIC_NAME_SIZE * 3]);
        assert_eq!(state.names_byte_len(), TRAFFIC_NAME_SIZE * 3);
    }

    #[test]
    fn state_name_record_at_indexes_copied_records() {
        // Working-name indexed read: no RVA claimed (per-record indexing).
        let mut state = constructed();
        assert_eq!(state.name_record_at(0), None);
        let mut first = [0u8; TRAFFIC_NAME_SIZE];
        first[..4].copy_from_slice(b"taxi");
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&first);
        bytes.extend_from_slice(&[0x5au8; TRAFFIC_NAME_SIZE]);
        state.replace_elements(bytes);
        assert_eq!(state.name_record_at(0), Some(first));
        assert_eq!(state.name_record_at(1), Some([0x5au8; TRAFFIC_NAME_SIZE]));
        assert_eq!(state.name_record_at(2), None);
    }

    #[test]
    fn state_set_field_21c_word_round_trips() {
        // Working-name setter: no RVA claimed (direct DuplicateFrom write).
        let mut state = constructed();
        state.set_field_21c_word(0x11223344);
        assert_eq!(state.field_21c_word(), 0x11223344);
        state.set_field_21c_word(0);
        assert_eq!(state.field_21c_word(), 0);
    }

    #[test]
    fn state_set_speed_word_round_trips() {
        // Working-name setter: no RVA claimed (direct DuplicateFrom write).
        let mut state = constructed();
        assert_eq!(state.speed_word(), 0x43340000);
        state.set_speed_word(0x01020304);
        assert_eq!(state.speed_word(), 0x01020304);
    }

    #[test]
    fn state_set_tuning_228_word_round_trips() {
        // Working-name setter: no RVA claimed (direct DuplicateFrom write).
        let mut state = constructed();
        state.set_tuning_228_word(0x0a0b0c0d);
        assert_eq!(state.tuning_228_word(), 0x0a0b0c0d);
    }

    #[test]
    fn state_set_tuning_22c_word_round_trips() {
        // Working-name setter: no RVA claimed (direct DuplicateFrom write).
        let mut state = constructed();
        state.set_tuning_22c_word(0x0e0f1011);
        assert_eq!(state.tuning_22c_word(), 0x0e0f1011);
    }

    #[test]
    fn state_set_count_word_writes_word_only() {
        // Working-name setter: no RVA claimed (direct num_names write).
        let mut state = constructed();
        assert_eq!(state.count_word(), 0);
        assert_eq!(state.element_count(), 0);
        state.set_count_word(2);
        assert_eq!(state.count_word(), 2);
        // The word and the owned element bytes stay independent owners.
        assert_eq!(state.element_count(), 0);
        state.replace_elements(vec![0u8; TRAFFIC_NAME_SIZE * 2]);
        assert_eq!(state.element_count(), 2);
        assert_eq!(state.count_word(), 2);
    }

    #[test]
    fn lists_push_parking_slot_appends() {
        // Working-name push: no RVA claimed (direct vector push_back).
        let mut lists = TrafficCarLists::default();
        lists.push_parking_slot(TrafficListSlot { frame: 1, car: 2 });
        lists.push_parking_slot(TrafficListSlot { frame: 3, car: 4 });
        assert_eq!(lists.parking_len(), 2);
        assert_eq!(
            lists.parking_car_at(0),
            Some(&TrafficListSlot { frame: 1, car: 2 })
        );
        assert_eq!(get_parking_cars(&lists).len(), 2);
    }

    #[test]
    fn lists_push_elem_slot_appends() {
        // Working-name push: no RVA claimed (direct vector push_back).
        let mut lists = TrafficCarLists::default();
        lists.push_elem_slot(TrafficListSlot { frame: 7, car: 8 });
        assert_eq!(lists.elems_len(), 1);
        assert_eq!(
            lists.elem_car_at(0),
            Some(&TrafficListSlot { frame: 7, car: 8 })
        );
        assert_eq!(get_elems(&lists), &[TrafficListSlot { frame: 7, car: 8 }]);
    }

    #[test]
    fn lists_pop_parking_slot_returns_last() {
        // Working-name pop: no RVA claimed (direct vector shrink).
        let mut lists = TrafficCarLists::default();
        assert_eq!(lists.pop_parking_slot(), None);
        lists.push_parking_slot(TrafficListSlot { frame: 1, car: 1 });
        lists.push_parking_slot(TrafficListSlot { frame: 2, car: 2 });
        assert_eq!(
            lists.pop_parking_slot(),
            Some(TrafficListSlot { frame: 2, car: 2 })
        );
        assert_eq!(lists.parking_len(), 1);
        assert_eq!(
            lists.pop_parking_slot(),
            Some(TrafficListSlot { frame: 1, car: 1 })
        );
        assert!(lists.is_parking_empty());
    }

    #[test]
    fn lists_pop_elem_slot_returns_last() {
        // Working-name pop: no RVA claimed (direct vector shrink).
        let mut lists = TrafficCarLists::default();
        assert_eq!(lists.pop_elem_slot(), None);
        lists.push_elem_slot(TrafficListSlot { frame: 5, car: 6 });
        assert_eq!(
            lists.pop_elem_slot(),
            Some(TrafficListSlot { frame: 5, car: 6 })
        );
        assert!(lists.is_elems_empty());
    }

    #[test]
    fn lists_swap_remove_parking_compacts() {
        // Working-name removal: no RVA claimed (direct vector erase).
        let mut lists = TrafficCarLists::default();
        assert_eq!(lists.swap_remove_parking(0), None);
        lists.push_parking_slot(TrafficListSlot { frame: 1, car: 1 });
        lists.push_parking_slot(TrafficListSlot { frame: 2, car: 2 });
        lists.push_parking_slot(TrafficListSlot { frame: 3, car: 3 });
        assert_eq!(
            lists.swap_remove_parking(0),
            Some(TrafficListSlot { frame: 1, car: 1 })
        );
        assert_eq!(lists.parking_len(), 2);
        assert_eq!(lists.swap_remove_parking(5), None);
        assert_eq!(lists.parking_len(), 2);
    }

    #[test]
    fn lists_swap_remove_elem_compacts() {
        // Working-name removal: no RVA claimed (direct vector erase).
        let mut lists = TrafficCarLists::default();
        assert_eq!(lists.swap_remove_elem(0), None);
        lists.push_elem_slot(TrafficListSlot { frame: 7, car: 7 });
        lists.push_elem_slot(TrafficListSlot { frame: 8, car: 8 });
        assert_eq!(
            lists.swap_remove_elem(1),
            Some(TrafficListSlot { frame: 8, car: 8 })
        );
        assert_eq!(lists.elems_len(), 1);
        assert_eq!(
            lists.elem_car_at(0),
            Some(&TrafficListSlot { frame: 7, car: 7 })
        );
    }

    #[test]
    fn state_tail_23c_stays_untouched_and_indexed() {
        // Working-name tail reads: no RVA claimed (unknown_23c untouched).
        let state = constructed();
        assert_eq!(state.tail_23c_bytes().len(), TRAFFIC_TAIL_23C_LEN);
        assert_eq!(TRAFFIC_TAIL_23C_OFFSET, 0x23c);
        assert_eq!(TRAFFIC_TAIL_23C_LEN, 0x30);
        // Untouched allocation survives outside the constructor writes.
        assert!(state.tail_23c_bytes().iter().all(|&b| b == 0xaa));
        for index in 0..(TRAFFIC_TAIL_23C_LEN / 4) {
            assert_eq!(state.tail_23c_word_at(index), Some(0xaaaaaaaa));
        }
        assert_eq!(state.tail_23c_word_at(TRAFFIC_TAIL_23C_LEN / 4), None);
        assert_eq!(state.tail_23c_word_at(usize::MAX), None);
        let mut loaded = constructed();
        loaded.put_load_word(0x23c, 0x11223344);
        assert_eq!(loaded.tail_23c_word_at(0), Some(0x11223344));
        assert_eq!(&loaded.tail_23c_bytes()[0..4], &[0x44, 0x33, 0x22, 0x11]);
        // Unrelated writes leave the tail alone.
        loaded.put_load_word(0x21c, 0xffffffff);
        assert_eq!(loaded.tail_23c_word_at(1), Some(0xaaaaaaaa));
    }

    #[test]
    fn slot_presence_queries_match_null_identity() {
        // Working-name slot queries: no RVA claimed (direct member tests).
        let empty = TrafficListSlot { frame: 0, car: 0 };
        assert!(empty.is_empty());
        assert!(!empty.is_occupied());
        assert!(!empty.has_frame());
        assert!(!empty.has_car());
        let framed = TrafficListSlot { frame: 7, car: 0 };
        assert!(!framed.is_empty());
        assert!(framed.is_occupied());
        assert!(framed.has_frame());
        assert!(!framed.has_car());
        let full = TrafficListSlot { frame: 1, car: 2 };
        assert!(full.has_frame());
        assert!(full.has_car());
        assert!(full.is_occupied());
        assert!(!full.is_empty());
        assert!(!TrafficListSlot::default().is_occupied());
    }

    #[test]
    fn lists_first_last_match_indexed_ends() {
        // Working-name end reads: no RVA claimed (direct vector front/back).
        let mut lists = TrafficCarLists::default();
        assert_eq!(lists.parking_first(), None);
        assert_eq!(lists.parking_last(), None);
        assert_eq!(lists.elem_first(), None);
        assert_eq!(lists.elem_last(), None);
        lists.push_parking_slot(TrafficListSlot { frame: 1, car: 2 });
        lists.push_parking_slot(TrafficListSlot { frame: 3, car: 4 });
        lists.push_elem_slot(TrafficListSlot { frame: 7, car: 8 });
        assert_eq!(
            lists.parking_first(),
            Some(&TrafficListSlot { frame: 1, car: 2 })
        );
        assert_eq!(
            lists.parking_last(),
            Some(&TrafficListSlot { frame: 3, car: 4 })
        );
        assert_eq!(
            lists.elem_first(),
            Some(&TrafficListSlot { frame: 7, car: 8 })
        );
        assert_eq!(
            lists.elem_last(),
            Some(&TrafficListSlot { frame: 7, car: 8 })
        );
        assert_eq!(lists.parking_first(), lists.parking_car_at(0));
    }

    #[test]
    fn lists_contains_car_scans_by_identity() {
        // Working-name scans: no RVA claimed (inline vector search).
        let mut lists = TrafficCarLists::default();
        assert!(!lists.parking_contains_car(9));
        assert!(!lists.elem_contains_car(9));
        lists.push_parking_slot(TrafficListSlot { frame: 1, car: 9 });
        lists.push_elem_slot(TrafficListSlot { frame: 2, car: 10 });
        assert!(lists.parking_contains_car(9));
        assert!(!lists.parking_contains_car(10));
        assert!(lists.elem_contains_car(10));
        assert!(!lists.elem_contains_car(9));
        // Frame identity alone does not match a car scan.
        lists.push_parking_slot(TrafficListSlot { frame: 10, car: 0 });
        assert!(!lists.parking_contains_car(10));
    }

    #[test]
    fn lists_truncate_clamps_length_only() {
        // Working-name truncates: no RVA claimed (direct vector truncate).
        let mut lists = TrafficCarLists::default();
        lists.push_parking_slot(TrafficListSlot { frame: 1, car: 1 });
        lists.push_parking_slot(TrafficListSlot { frame: 2, car: 2 });
        lists.push_elem_slot(TrafficListSlot { frame: 3, car: 3 });
        lists.push_elem_slot(TrafficListSlot { frame: 4, car: 4 });
        lists.truncate_parking(1);
        lists.truncate_elems(0);
        assert_eq!(lists.parking_len(), 1);
        assert_eq!(lists.elems_len(), 0);
        assert_eq!(
            lists.parking_first(),
            Some(&TrafficListSlot { frame: 1, car: 1 })
        );
        // Truncating past the end keeps the vector intact.
        lists.truncate_parking(8);
        lists.truncate_elems(8);
        assert_eq!(lists.parking_len(), 1);
        assert_eq!(lists.elems_len(), 0);
        lists.truncate_parking(0);
        assert!(lists.is_parking_empty());
    }
}

/// Working-name empty tick for the linker's folded C_traffic_car::NetDirect
/// slot (GAME 0x4ab130; mafia-re game/vehicles/C_trf_c.cpp:112-114 at pin
/// 113b5b6 carries no FUNCTION tag, so no distinct RVA is claimed): the
/// reference describes a folded empty out-of-line body, hence an explicit
/// no-op boundary with no scene/device owners and no state.
pub fn traffic_net_direct_empty(_time_ms: u32) {}

#[cfg(test)]
mod traffic_net_direct_empty_tests {
    use super::*;

    #[test]
    fn net_direct_working_name_is_empty_noop() {
        // No FUNCTION tag in mafia-re (C_trf_c.cpp:112-114); working name only.
        traffic_net_direct_empty(0);
        traffic_net_direct_empty(16);
        traffic_net_direct_empty(u32::MAX);
    }

    fn make_entry(
        name: &[u8],
        weight: f32,
        max_colors: i32,
        police: bool,
        no_lane_change: bool,
        mafia: bool,
    ) -> TrafficCarNameEntry {
        TrafficCarNameEntry {
            name: name.to_vec(),
            weight,
            max_colors,
            police,
            no_lane_change,
            mafia,
        }
    }

    #[test]
    fn name_entry_parses_exact_0x20_layout_from_state_elements() {
        let entry0 = make_entry(b"taxi", 2.5, 4, false, true, false);
        let entry1 = make_entry(b"polic", 1.25, 2, true, false, true);
        let rec0 = entry0.to_record();
        let rec1 = entry1.to_record();
        assert_eq!(&rec0[0..5], b"taxi\0");
        assert_eq!(
            f32::from_le_bytes(rec0[0x14..0x18].try_into().unwrap()),
            2.5
        );
        assert_eq!(i32::from_le_bytes(rec0[0x18..0x1c].try_into().unwrap()), 4);
        assert_eq!(rec0[0x1c], 0);
        assert_eq!(rec0[0x1d], 1);
        assert_eq!(rec0[0x1e], 0);
        assert_eq!(rec1[0x1c], 1);
        assert_eq!(rec1[0x1d], 0);
        assert_eq!(rec1[0x1e], 1);

        let mut payload = Vec::new();
        payload.extend_from_slice(&rec0);
        payload.extend_from_slice(&rec1);
        let mut state = TrafficCarState::allocation(TrafficCarSeed {
            bytes_00_26b: [0; 0x26c],
        });
        state.complete_constructor();
        state.replace_elements(payload);
        assert_eq!(state.parse_name_entries(), vec![entry0, entry1]);
    }

    #[test]
    fn compute_plan_matches_exact_pc24_bresenham_and_cyclic_window() {
        let tuning = TrafficTuning::construction_defaults();

        // 3:1 civil ratio with data_num_elems = 8.
        let entries_3_1 = vec![
            make_entry(b"fordt", 3.0, 5, false, false, false),
            make_entry(b"taxi", 1.0, 2, false, false, false),
        ];
        let plan = compute_traffic_car_plan(&entries_3_1, &tuning, 8).unwrap();
        assert_eq!(plan.num_elems, 8);
        assert_eq!(
            &plan.name_order[..12],
            &[0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1]
        );
        assert_eq!(plan.name_order.iter().filter(|&&x| x == 0).count(), 75);
        assert_eq!(plan.name_order.iter().filter(|&&x| x == 1).count(), 25);
        assert_eq!(plan.pool_sizes, vec![6, 2]);

        // Civil (1.0), Police (1.0 * 2.0), Mafia (1.0 * 0.5) with data_num_elems = 7.
        let mut scaled = TrafficTuning::construction_defaults();
        scaled.set_police_coeff_bits(2.0_f32.to_bits());
        scaled.set_mafian_coeff_bits(0.5_f32.to_bits());
        let entries_mixed = vec![
            make_entry(b"fordt", 1.0, 5, false, false, false),
            make_entry(b"polic", 1.0, 1, true, false, true), // police takes precedence over mafia
            make_entry(b"mafia", 1.0, 3, false, false, true),
        ];
        let plan2 = compute_traffic_car_plan(&entries_mixed, &scaled, 7).unwrap();
        assert_eq!(plan2.num_elems, 7);
        assert_eq!(
            &plan2.name_order[..14],
            &[1, 0, 1, 1, 0, 1, 2, 1, 0, 1, 1, 0, 1, 2]
        );
        assert_eq!(plan2.name_order.iter().filter(|&&x| x == 0).count(), 29);
        assert_eq!(plan2.name_order.iter().filter(|&&x| x == 1).count(), 57);
        assert_eq!(plan2.name_order.iter().filter(|&&x| x == 2).count(), 14);
        assert_eq!(plan2.pool_sizes, vec![3, 4, 1]);
    }

    #[test]
    fn compute_plan_handles_zero_total_and_elems_coeff_floor() {
        let mut tuning = TrafficTuning::construction_defaults();
        // Empty entries -> None.
        assert_eq!(compute_traffic_car_plan(&[], &tuning, 10), None);
        // Zero total weight -> None.
        let zero_entries = vec![make_entry(b"taxi", 0.0, 1, false, false, false)];
        assert_eq!(compute_traffic_car_plan(&zero_entries, &tuning, 10), None);

        // elems_coefff > 0.05 raises truncated num_elems == 0 to 1.
        let one_entry = vec![make_entry(b"taxi", 1.0, 1, false, false, false)];
        tuning.set_elems_coeff_bits(0.1_f32.to_bits());
        let raised = compute_traffic_car_plan(&one_entry, &tuning, 1).unwrap();
        assert_eq!(raised.num_elems, 1);
        assert_eq!(raised.pool_sizes, vec![1]);

        // elems_coefff <= 0.05 leaves num_elems == 0 -> returns None.
        tuning.set_elems_coeff_bits(TRAFFIC_ELEMS_COEFF_FLOOR.to_bits());
        assert_eq!(compute_traffic_car_plan(&one_entry, &tuning, 1), None);
    }

    #[test]
    fn select_valid_colors_matches_game_init_parity_trimming() {
        // ncolors == 0 -> empty (native bailout).
        assert_eq!(select_valid_colors(0, 0, 3), Vec::<usize>::new());
        assert_eq!(select_valid_colors(1, 0, 3), Vec::<usize>::new());
        // ncolors <= max_colors -> keeps all [0..ncolors).
        assert_eq!(select_valid_colors(0, 3, 5), vec![0, 1, 2]);
        assert_eq!(select_valid_colors(1, 3, 3), vec![0, 1, 2]);
        // ncolors > max_colors: odd i keeps [0..max_colors), even i keeps [ncolors - max_colors..ncolors).
        assert_eq!(select_valid_colors(1, 5, 3), vec![0, 1, 2]);
        assert_eq!(select_valid_colors(0, 5, 3), vec![2, 3, 4]);
        assert_eq!(select_valid_colors(2, 6, 2), vec![4, 5]);
        assert_eq!(select_valid_colors(3, 6, 2), vec![0, 1]);
        // max_colors == 0 clears all slots.
        assert_eq!(select_valid_colors(0, 4, 0), Vec::<usize>::new());
        assert_eq!(select_valid_colors(1, 4, 0), Vec::<usize>::new());
    }

    #[test]
    fn parse_corle_auto_index_matches_strncmp_and_atoi() {
        assert_eq!(parse_corle_auto_index(b"Corle auto0"), Some(0));
        assert_eq!(parse_corle_auto_index(b"Corle auto7"), Some(7));
        assert_eq!(parse_corle_auto_index(b"Corle auto42extra"), Some(42));
        assert_eq!(parse_corle_auto_index(b"Corle auto  15\0tail"), Some(15));
        assert_eq!(parse_corle_auto_index(b"Corle auto+9"), Some(9));
        assert_eq!(parse_corle_auto_index(b"Corle auto"), Some(0));
        assert_eq!(parse_corle_auto_index(b"Corle auto-1"), None);
        assert_eq!(parse_corle_auto_index(b"Police auto5"), None);
        assert_eq!(parse_corle_auto_index(b"Corle aut"), None);
    }

    #[test]
    fn statics_mafian_vystrik_corle_auto_and_game_done_cleanup() {
        assert_eq!(TRAFFIC_GAME_INIT_ENTRY, 0x4b54a0);
        assert_eq!(TRAFFIC_GAME_DONE_ENTRY, 0x4b8010);
        assert_eq!(CHLUPATEJ_VYSTRIK_ENTRY, 0x4b9560);
        assert_eq!(MAFIAN_VYSTRIK_ENTRY, 0x4b9580);

        let mut statics = TrafficCarStatics {
            chlupac_count: 1,
            mafian_count: 2,
            scipni_vcil: true,
            dame_slofika_vcil: true,
            cores_count: 0,
            v_bridges: vec![TrafficCarBridge {
                bridge: ActorReferenceId::from_existing(10),
                node: 4,
            }],
            v_elems: vec![TrafficListSlot { frame: 1, car: 2 }],
            v_elems_parking: vec![TrafficListSlot { frame: 3, car: 4 }],
            v_elems_external: vec![TrafficCarElement {
                driver: Some(driver::AiDriver::new()),
                external: true,
                ..TrafficCarElement::default()
            }],
            v_car_corovacka: vec![ActorReferenceId::from_existing(20)],
            v_mafian: vec![TrafficCarMafian {
                car: ActorReferenceId::from_existing(30),
                human1: ActorReferenceId::from_existing(31),
                human2: None,
            }],
        };

        // MafianVystrik 0x4b9580 decrements and clamps at 0.
        statics.mafian_vystrik();
        assert_eq!(statics.mafian_count, 1);
        statics.mafian_vystrik();
        assert_eq!(statics.mafian_count, 0);
        statics.mafian_vystrik();
        assert_eq!(statics.mafian_count, 0);

        // ChlupatejVystrik 0x4b9560 decrements and clamps at 0.
        statics.chlupatej_vystrik();
        assert_eq!(statics.chlupac_count, 0);
        statics.chlupatej_vystrik();
        assert_eq!(statics.chlupac_count, 0);

        // Corle auto observation: strictly greater updates cores_count to v + 1.
        statics.observe_corle_auto_name(b"Corle auto0");
        assert_eq!(statics.cores_count, 0);
        statics.observe_corle_auto_name(b"Corle auto3");
        assert_eq!(statics.cores_count, 4);
        statics.observe_corle_auto_name(b"Corle auto4");
        assert_eq!(statics.cores_count, 4);
        statics.observe_corle_auto_name(b"Corle auto5");
        assert_eq!(statics.cores_count, 6);

        statics.finish_game_init();
        assert!(!statics.scipni_vcil);
        assert!(!statics.dame_slofika_vcil);

        statics.clear_for_game_done();
        assert!(statics.v_bridges.is_empty());
        assert!(statics.v_elems_parking.is_empty());
        assert!(statics.v_mafian.is_empty());
        assert!(statics.v_elems_external.is_empty());

        let mut runtime = TrafficCarRuntime {
            spawn_enabled: true,
            elems: vec![Some((0, 0))],
            pools: vec![TrafficCarPool {
                name_index: 0,
                elements: vec![TrafficCarElement::default()],
            }],
            pool_sizes: vec![1],
            num_active: 1,
            num_elems: 1,
            ..TrafficCarRuntime::default()
        };
        runtime.clear_for_game_done();
        assert!(runtime.elems.is_empty());
        assert!(runtime.pools.is_empty());
        assert!(runtime.pool_sizes.is_empty());
        assert_eq!(runtime.num_active, 0);
    }
}
