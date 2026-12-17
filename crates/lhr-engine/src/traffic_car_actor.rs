//! C_traffic_car derived storage for the original PC actor lifecycle (kind 12).
//!
//! Game.exe SHA25608398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27;
//! constructor VA0x4aa7a0, Init0x4aa860, LoadData0x4aad20,
//! vtable VA0x624c98, 0x26c bytes (PS2's 0x290). Actual PS2 SLUS_206.71
//! SHA256 adf4944c5cdac23fcc4e9af9ef3ec1ba6234497e57cec2af2ff1a7a15c62a46f
//! corroborates the class name only, not the PC member layout. Offsets below
//! are byte offsets into the derived object; the base C_actor occupies 0x70.
//! Member names are descriptive PC projections; no PS2 member layout is assumed.
//!
//! PR3 parity (mafia-re `pr3`, commits 32b1b33..b0c02ef): constructor stores,
//! `DecrementCount` 0x4b9560, `SaveGameSave` 0x4bc160 / `SaveGameLoad`
//! 0x4bc190 (u16 tag 1), `SaveData` 0x4aabf0 (version 5 + three tuning
//! words + field 0x21c + counted 0x20-byte names). `RemoveAllCars` 0x4bad80
//! and `RemoveCar` 0x4bbe90 remain unimplemented stubs; the previous vulgar
//! working names are retired. `LoadData` 0x4aad20 remains a stub. Static
//! coefficients live in [`TrafficTuning`]; the static traffic count lives in
//! [`TrafficCarCount`].

#[path = "ai_driver.rs"]
pub mod driver;

use crate::frame_transform::FrameKey;
use crate::native_precision::{add, div, mul, sub};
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

/// Still-unimplemented traffic-list removals. The entries name the original
/// PC addresses; the vulgar working names are retired.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrafficRemovalError {
    Unsupported { entry: u32 },
}

/// `C_traffic_car::RemoveAllCars` 0x4bad80: removes every active car.
/// Unimplemented; preserved as an explicit boundary.
pub const REMOVE_ALL_CARS_ENTRY: u32 = 0x4bad80;
/// `C_traffic_car::RemoveCar` 0x4bbe90: removes one actor's traffic car.
/// Unimplemented; preserved as an explicit boundary.
pub const REMOVE_CAR_ENTRY: u32 = 0x4bbe90;

pub fn remove_all_cars() -> Result<(), TrafficRemovalError> {
    Err(TrafficRemovalError::Unsupported {
        entry: REMOVE_ALL_CARS_ENTRY,
    })
}

pub fn remove_car(_actor: u32) -> Result<(), TrafficRemovalError> {
    Err(TrafficRemovalError::Unsupported {
        entry: REMOVE_CAR_ENTRY,
    })
}

/// `C_traffic_car::Scipni` entry, GAME RVA 0xaaa00 (VA 0x4aaa00; mafia-re
/// game/vehicles/C_trf_c.cpp:35-39 at pin fe7e746; `STUB: GAME` code in
/// Game.exe, not a data offset and not another binary): hides (`hide`) or
/// shows the traffic's cars. The frame/scene visibility owners stay outside
/// this contract, so the boundary is explicit.
pub const SCIPNI_ENTRY: u32 = 0x4aaa00;

/// Original `C_traffic_car::Scipni` stub: reports the visibility-owner
/// boundary instead of staging hidden state.
pub fn scipni(_hide: bool) -> Result<(), TrafficRemovalError> {
    Err(TrafficRemovalError::Unsupported {
        entry: SCIPNI_ENTRY,
    })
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

/// `C_traffic_car::Corovacka` entry, GAME RVA 0xb8480 (VA 0x4b8480;
/// mafia-re game/vehicles/C_trf_c.cpp:180-185 at pin 113b5b6): the model of
/// a traffic car's driver the player throws out of the car (NULL for a car
/// not of the traffic's). The native body is an unwritten STUB returning
/// NULL; the driver hand-off owner stays outside this contract, so the stub
/// is an explicit boundary reusing [`TrafficRemovalError`].
pub const COROVACKA_ENTRY: u32 = 0x4b8480;

/// Original `C_traffic_car::Corovacka` stub: always reports the boundary,
/// mirroring the native NULL (no driver model is handed out).
pub fn corovacka(_car: u32) -> Result<(), TrafficRemovalError> {
    Err(TrafficRemovalError::Unsupported {
        entry: COROVACKA_ENTRY,
    })
}

/// Still-unported base-delegating traffic-car overrides. The entries name
/// the original PC addresses; the `C_actor` base, scene/device, chunk and
/// collision owners stay outside this contract, so each stays an explicit
/// boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrafficOverrideError {
    Unsupported { entry: u32 },
}

/// `C_traffic_car::AI` 0x4afc40: AI tick, base-delegating. Unimplemented;
/// preserved as an explicit boundary.
pub const TRAFFIC_AI_ENTRY: u32 = 0x4afc40;
/// `C_traffic_car::Update` 0x4b5270: per-frame update, base-delegating.
/// Unimplemented; preserved as an explicit boundary.
pub const TRAFFIC_UPDATE_ENTRY: u32 = 0x4b5270;
/// `C_traffic_car::Hit` 0x4baad0: collision hit response, base-delegating.
/// Unimplemented; preserved as an explicit boundary.
pub const TRAFFIC_HIT_ENTRY: u32 = 0x4baad0;
/// `C_traffic_car::IsPossibleColl` 0x4ba9c0: collision query,
/// base-delegating. Unimplemented; preserved as an explicit boundary.
pub const TRAFFIC_IS_POSSIBLE_COLL_ENTRY: u32 = 0x4ba9c0;
/// `C_traffic_car::LoadData` 0x4aad20: load payload, base-delegating.
/// Unimplemented; preserved as an explicit boundary.
pub const TRAFFIC_LOAD_DATA_ENTRY: u32 = 0x4aad20;

/// Original `C_traffic_car::AI` (GAME VA 0x4afc40, RVA 0xafc40; mafia-re
/// game/vehicles/C_trf_c.cpp:117-122 at pin 113b5b6): logs and runs the
/// `C_actor` base tick. The base/scene owners stay outside this contract,
/// so the boundary is explicit.
pub fn traffic_ai(_time_ms: u32) -> Result<(), TrafficOverrideError> {
    Err(TrafficOverrideError::Unsupported {
        entry: TRAFFIC_AI_ENTRY,
    })
}

/// Original `C_traffic_car::Update` (GAME VA 0x4b5270, RVA 0xb5270;
/// mafia-re game/vehicles/C_trf_c.cpp:124-129 at pin 113b5b6): logs and
/// runs the `C_actor` base update. The base/scene owners stay outside this
/// contract, so the boundary is explicit.
pub fn traffic_update(_time_ms: u32) -> Result<(), TrafficOverrideError> {
    Err(TrafficOverrideError::Unsupported {
        entry: TRAFFIC_UPDATE_ENTRY,
    })
}

/// Original `C_traffic_car::Hit` (GAME VA 0x4baad0, RVA 0xbaad0; mafia-re
/// game/vehicles/C_trf_c.cpp:152-158 at pin 113b5b6): logs and runs the
/// `C_actor` base hit response, returning its answer. The actor/vector,
/// frame and collision owners stay outside this contract, so the boundary
/// is explicit; the native `bool` answer is preserved in the return type.
pub fn traffic_hit() -> Result<bool, TrafficOverrideError> {
    Err(TrafficOverrideError::Unsupported {
        entry: TRAFFIC_HIT_ENTRY,
    })
}

/// Original `C_traffic_car::IsPossibleColl` (GAME VA 0x4ba9c0,
/// RVA 0xba9c0; mafia-re game/vehicles/C_trf_c.cpp:145-150 at pin
/// 113b5b6): logs and runs the `C_actor` base collision query, returning
/// its answer. The actor/vector and collision owners stay outside this
/// contract, so the boundary is explicit; the native `bool` answer is
/// preserved in the return type.
pub fn traffic_is_possible_coll() -> Result<bool, TrafficOverrideError> {
    Err(TrafficOverrideError::Unsupported {
        entry: TRAFFIC_IS_POSSIBLE_COLL_ENTRY,
    })
}

/// Original `C_traffic_car::LoadData` (GAME VA 0x4aad20, RVA 0xaad20;
/// mafia-re game/vehicles/C_trf_c.cpp:99-104 at pin 113b5b6): logs and
/// runs the `C_actor` base load, returning its answer. The chunk owner
/// stays outside this contract, so the boundary is explicit; the native
/// `bool` answer is preserved in the return type.
pub fn traffic_load_data() -> Result<bool, TrafficOverrideError> {
    Err(TrafficOverrideError::Unsupported {
        entry: TRAFFIC_LOAD_DATA_ENTRY,
    })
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
        }
    }
}

impl TrafficCarRuntime {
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

    #[test]
    fn removals_stay_explicit_unsupported_boundaries() {
        assert_eq!(
            remove_all_cars(),
            Err(TrafficRemovalError::Unsupported {
                entry: REMOVE_ALL_CARS_ENTRY
            })
        );
        assert_eq!(
            remove_all_cars(),
            Err(TrafficRemovalError::Unsupported { entry: 0x4bad80 })
        );
        assert_eq!(
            remove_car(0x1234),
            Err(TrafficRemovalError::Unsupported { entry: 0x4bbe90 })
        );
    }

    #[test]
    fn rva_aaa00_scipni_reports_unsupported() {
        // C_traffic_car::Scipni GAME RVA 0xaaa00 (VA 0x4aaa00).
        assert_eq!(SCIPNI_ENTRY, 0x4aaa00);
        assert_eq!(
            scipni(true),
            Err(TrafficRemovalError::Unsupported { entry: 0x4aaa00 })
        );
        assert_eq!(
            scipni(false),
            Err(TrafficRemovalError::Unsupported { entry: 0x4aaa00 })
        );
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

    #[test]
    fn rva_b8480_corovacka_reports_unsupported_null() {
        // C_traffic_car::Corovacka GAME RVA 0xb8480 (VA 0x4b8480): STUB NULL.
        assert_eq!(COROVACKA_ENTRY, 0x4b8480);
        assert_eq!(
            corovacka(0x1234),
            Err(TrafficRemovalError::Unsupported { entry: 0x4b8480 })
        );
    }

    #[test]
    fn rva_afc40_ai_reports_unsupported() {
        // C_traffic_car::AI GAME RVA 0xafc40 (VA 0x4afc40): base-delegating STUB.
        assert_eq!(TRAFFIC_AI_ENTRY, 0x4afc40);
        assert_eq!(
            traffic_ai(16),
            Err(TrafficOverrideError::Unsupported { entry: 0x4afc40 })
        );
    }

    #[test]
    fn rva_b5270_update_reports_unsupported() {
        // C_traffic_car::Update GAME RVA 0xb5270 (VA 0x4b5270): base-delegating STUB.
        assert_eq!(TRAFFIC_UPDATE_ENTRY, 0x4b5270);
        assert_eq!(
            traffic_update(16),
            Err(TrafficOverrideError::Unsupported { entry: 0x4b5270 })
        );
    }

    #[test]
    fn rva_baad0_hit_reports_unsupported() {
        // C_traffic_car::Hit GAME RVA 0xbaad0 (VA 0x4baad0): base-delegating STUB.
        assert_eq!(TRAFFIC_HIT_ENTRY, 0x4baad0);
        assert_eq!(
            traffic_hit(),
            Err(TrafficOverrideError::Unsupported { entry: 0x4baad0 })
        );
    }

    #[test]
    fn rva_ba9c0_is_possible_coll_reports_unsupported() {
        // C_traffic_car::IsPossibleColl GAME RVA 0xba9c0 (VA 0x4ba9c0): base-delegating STUB.
        assert_eq!(TRAFFIC_IS_POSSIBLE_COLL_ENTRY, 0x4ba9c0);
        assert_eq!(
            traffic_is_possible_coll(),
            Err(TrafficOverrideError::Unsupported { entry: 0x4ba9c0 })
        );
    }

    #[test]
    fn rva_aad20_load_data_reports_unsupported() {
        // C_traffic_car::LoadData GAME RVA 0xaad20 (VA 0x4aad20): base-delegating STUB.
        assert_eq!(TRAFFIC_LOAD_DATA_ENTRY, 0x4aad20);
        assert_eq!(
            traffic_load_data(),
            Err(TrafficOverrideError::Unsupported { entry: 0x4aad20 })
        );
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
