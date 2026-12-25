//! Owned PC car/player index file storage and the `G_CarDatabase` port.
//! GAME SHA-256 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27:
//! Full `G_CarDatabase` surface (`0x20a2f0..0x20b000`), preserving the one-shot
//! `read_index_tables` host startup adapter alongside direct `Init`/`Close` and
//! all query methods ported from `mafia-re/game/ui/g_loadsave.cpp`.
#![forbid(unsafe_code)]

pub const CAR_INDEX_RECORD_BYTES: usize = 0xa8;
pub const PLAYER_INDEX_RECORD_BYTES: usize = 0x24;
pub const CAR_DETAILS_RECORD_BYTES: usize = 0xcc;
pub const CAR_DETAILS_PATH: &str = "tables\\carcyclopedia.def";

pub const CAR_INDEX_MASK: u32 = 0xffff;
pub const CAR_LEVEL_SHIFT: u32 = 16;
pub const CAR_LEVEL_MASK: u32 = 0xff << CAR_LEVEL_SHIFT;
pub const CAR_VARIANT_SHIFT: u32 = 24;
pub const STEAL_TIME_DEFAULT: u32 = 15_000;
pub const NONE_CAR_ID: &[u8] = b"none";
pub const NONE_CAR_NAME: &[u8] = b"Spatny c|p-index.def";
pub const CAR_OUT_OF_RANGE_NAME: &[u8] = b"Car out of range";
pub const MISSING_PLAYER_MODEL: &[u8] = b"-";

fn c_str_prefix(bytes: &[u8]) -> &[u8] {
    let end = bytes
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(bytes.len());
    &bytes[..end]
}

fn read_u32_le(bytes: &[u8], offset: usize) -> Option<u32> {
    let end = offset.checked_add(4)?;
    let word = bytes.get(offset..end)?;
    Some(u32::from_le_bytes([word[0], word[1], word[2], word[3]]))
}

fn record_slice(bytes: &[u8], index: u32, stride: usize) -> Option<&[u8]> {
    let start = (index as usize).checked_mul(stride)?;
    let end = start.checked_add(stride)?;
    bytes.get(start..end)
}

fn copy_fixed_bytes<const N: usize>(bytes: &[u8], offset: usize) -> Option<[u8; N]> {
    let end = offset.checked_add(N)?;
    let src = bytes.get(offset..end)?;
    let mut out = [0u8; N];
    out.copy_from_slice(src);
    Some(out)
}

fn write_c_str<const N: usize>(dest: &mut [u8; N], src: &[u8]) {
    let len = src.len().min(N.saturating_sub(1));
    dest[..len].copy_from_slice(&src[..len]);
    if len < N {
        dest[len] = 0;
    }
}

/// A single `S_car_index` record (`tables\carindex.def`, `0xa8` bytes).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CarIndexRecord {
    pub id: [u8; 0x20],
    pub wreck_model: [u8; 0x20],
    pub shadow_model: [u8; 0x20],
    pub name: [u8; 0x20],
    pub manufacturer: u32,
    pub race_cars: u32,
    pub car_class: u32,
    pub steal_mask: u32,
    pub steal_time: u32,
    pub unknown_94: u32,
    pub civil_mask: u32,
    pub doors: u32,
    pub freeride_mask: u32,
    pub segment_id: u32,
}

impl CarIndexRecord {
    /// Fallback record initialized by `G_CarDatabase::G_CarDatabase` (`0x60a2f0`).
    pub fn none() -> Self {
        let mut record = Self::default();
        write_c_str(&mut record.id, NONE_CAR_ID);
        write_c_str(&mut record.name, NONE_CAR_NAME);
        record.car_class = 0;
        record
    }

    /// Bounds-checked little-endian parser for a `0xa8`-byte `S_car_index` record.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < CAR_INDEX_RECORD_BYTES {
            return None;
        }
        Some(Self {
            id: copy_fixed_bytes(bytes, 0x00)?,
            wreck_model: copy_fixed_bytes(bytes, 0x20)?,
            shadow_model: copy_fixed_bytes(bytes, 0x40)?,
            name: copy_fixed_bytes(bytes, 0x60)?,
            manufacturer: read_u32_le(bytes, 0x80)?,
            race_cars: read_u32_le(bytes, 0x84)?,
            car_class: read_u32_le(bytes, 0x88)?,
            steal_mask: read_u32_le(bytes, 0x8c)?,
            steal_time: read_u32_le(bytes, 0x90)?,
            unknown_94: read_u32_le(bytes, 0x94)?,
            civil_mask: read_u32_le(bytes, 0x98)?,
            doors: read_u32_le(bytes, 0x9c)?,
            freeride_mask: read_u32_le(bytes, 0xa0)?,
            segment_id: read_u32_le(bytes, 0xa4)?,
        })
    }

    pub fn to_bytes(&self) -> [u8; CAR_INDEX_RECORD_BYTES] {
        let mut out = [0u8; CAR_INDEX_RECORD_BYTES];
        out[0x00..0x20].copy_from_slice(&self.id);
        out[0x20..0x40].copy_from_slice(&self.wreck_model);
        out[0x40..0x60].copy_from_slice(&self.shadow_model);
        out[0x60..0x80].copy_from_slice(&self.name);
        out[0x80..0x84].copy_from_slice(&self.manufacturer.to_le_bytes());
        out[0x84..0x88].copy_from_slice(&self.race_cars.to_le_bytes());
        out[0x88..0x8c].copy_from_slice(&self.car_class.to_le_bytes());
        out[0x8c..0x90].copy_from_slice(&self.steal_mask.to_le_bytes());
        out[0x90..0x94].copy_from_slice(&self.steal_time.to_le_bytes());
        out[0x94..0x98].copy_from_slice(&self.unknown_94.to_le_bytes());
        out[0x98..0x9c].copy_from_slice(&self.civil_mask.to_le_bytes());
        out[0x9c..0xa0].copy_from_slice(&self.doors.to_le_bytes());
        out[0xa0..0xa4].copy_from_slice(&self.freeride_mask.to_le_bytes());
        out[0xa4..0xa8].copy_from_slice(&self.segment_id.to_le_bytes());
        out
    }

    pub fn id_bytes(&self) -> &[u8] {
        c_str_prefix(&self.id)
    }

    pub fn wreck_model_bytes(&self) -> &[u8] {
        c_str_prefix(&self.wreck_model)
    }

    pub fn shadow_model_bytes(&self) -> &[u8] {
        c_str_prefix(&self.shadow_model)
    }

    pub fn name_bytes(&self) -> &[u8] {
        c_str_prefix(&self.name)
    }
}

/// A single `S_player_index` record (`tables\playerindex.def`, `0x24` bytes).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PlayerIndexRecord {
    pub model: [u8; 0x20],
    pub flags: u32,
}

impl PlayerIndexRecord {
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < PLAYER_INDEX_RECORD_BYTES {
            return None;
        }
        Some(Self {
            model: copy_fixed_bytes(bytes, 0x00)?,
            flags: read_u32_le(bytes, 0x20)?,
        })
    }

    pub fn model_bytes(&self) -> &[u8] {
        c_str_prefix(&self.model)
    }
}

/// A single `S_car_details` record (`tables\carcyclopedia.def`, `0xcc` bytes).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CarDetailsRecord {
    pub car: CarIndexRecord,
    pub num_colors: u32,
    pub unknown_ac: u32,
    pub carcyclopedia_mask: u32,
    pub color_names: [u32; 5],
    pub text_id: u32,
}

impl CarDetailsRecord {
    /// Bounds-checked little-endian parser for a `0xcc`-byte `S_car_details` record.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < CAR_DETAILS_RECORD_BYTES {
            return None;
        }
        Some(Self {
            car: CarIndexRecord::from_bytes(&bytes[..CAR_INDEX_RECORD_BYTES])?,
            num_colors: read_u32_le(bytes, 0xa8)?,
            unknown_ac: read_u32_le(bytes, 0xac)?,
            carcyclopedia_mask: read_u32_le(bytes, 0xb0)?,
            color_names: [
                read_u32_le(bytes, 0xb4)?,
                read_u32_le(bytes, 0xb8)?,
                read_u32_le(bytes, 0xbc)?,
                read_u32_le(bytes, 0xc0)?,
                read_u32_le(bytes, 0xc4)?,
            ],
            text_id: read_u32_le(bytes, 0xc8)?,
        })
    }

    pub fn to_bytes(&self) -> [u8; CAR_DETAILS_RECORD_BYTES] {
        let mut out = [0u8; CAR_DETAILS_RECORD_BYTES];
        out[..CAR_INDEX_RECORD_BYTES].copy_from_slice(&self.car.to_bytes());
        out[0xa8..0xac].copy_from_slice(&self.num_colors.to_le_bytes());
        out[0xac..0xb0].copy_from_slice(&self.unknown_ac.to_le_bytes());
        out[0xb0..0xb4].copy_from_slice(&self.carcyclopedia_mask.to_le_bytes());
        for (slot, &name_id) in self.color_names.iter().enumerate() {
            let offset = 0xb4 + slot * 4;
            out[offset..offset + 4].copy_from_slice(&name_id.to_le_bytes());
        }
        out[0xc8..0xcc].copy_from_slice(&self.text_id.to_le_bytes());
        out
    }
}

/// Bitset filter (`G_EnabledCars`, `0x40` bytes) passed to
/// `GetCarsByClass` and `GetCarsByManufacturer`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct EnabledCars {
    pub cars: [u32; 4],
    pub level_cars: [[u32; 4]; 3],
}

impl EnabledCars {
    /// Sets the bit for `index` (if `< 128`) in the all-levels bitset and
    /// optionally in a specific `level` (`0..=2`).
    pub fn enable_car(&mut self, index: u32, level: Option<u32>) {
        let word = (index >> 5) as usize;
        let bit = 1u32 << (index & 31);
        if let Some(slot) = self.cars.get_mut(word) {
            *slot |= bit;
        }
        if let Some(level_idx) = level {
            if let Some(level_words) = self.level_cars.get_mut(level_idx as usize) {
                if let Some(slot) = level_words.get_mut(word) {
                    *slot |= bit;
                }
            }
        }
    }

    /// `G_EnabledCars::HaveCar` (`0x60a250`) with safe word bounds checks.
    pub fn have_car(&self, car: u32, by_level: bool) -> bool {
        let index = car & CAR_INDEX_MASK;
        let word = (index >> 5) as usize;
        let bit = 1u32 << (index & 31);
        if by_level {
            let level = (car >> CAR_LEVEL_SHIFT) & 0xff;
            let words = match level {
                0 => &self.level_cars[0],
                1 => &self.level_cars[1],
                2 => &self.level_cars[2],
                _ => return false,
            };
            words.get(word).is_some_and(|&bits| (bits & bit) != 0)
        } else {
            self.cars.get(word).is_some_and(|&bits| (bits & bit) != 0)
        }
    }
}

/// Car actor view read by `G_CarDatabase::GetIDByActor` (`0x60a910`):
/// the model frame's optional `file_name` and `C_car::GetActualLevel()`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CarActorModel<'a> {
    pub file_name: Option<&'a [u8]>,
    pub actual_level: i32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IndexTable {
    Cars,
    Players,
}

impl IndexTable {
    pub fn path(self) -> &'static str {
        match self {
            Self::Cars => "tables\\carindex.def",
            Self::Players => "tables\\playerindex.def",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum IndexIntake {
    #[default]
    NotStarted,
    Reading(IndexTable),
    Interrupted(IndexTable),
    Complete,
}

#[derive(Debug, Eq, PartialEq)]
pub enum CarDatabaseError {
    IntakeAlreadyEntered,
    Source { table: IndexTable, error: String },
    FileExtent(IndexTable),
    DetailsSource(String),
    DetailsExtent,
    UnterminatedCarId,
    OutputExtent { required: usize, available: usize },
}

/// Byte arrays are file-record storage, not a simulated native game object.
/// Incomplete final records remain owned but do not increase the native count.
#[derive(Debug)]
pub struct CarDatabase {
    cars: Option<Box<[u8]>>,
    players: Option<Box<[u8]>>,
    none: CarIndexRecord,
    details: Option<Box<[u8]>>,
    details_ref: i32,
    intake: IndexIntake,
}

impl Default for CarDatabase {
    fn default() -> Self {
        Self::new()
    }
}

impl CarDatabase {
    /// `G_CarDatabase::G_CarDatabase`, GAME `0x60a2f0` (RVA `0x20a2f0`,
    /// `mafia-re/game/ui/g_loadsave.cpp:2102-2116`).
    ///
    /// Zeroes table pointers/counts and `details_ref`, and initializes the
    /// fallback `none` record (`id = "none"`, `name = "Spatny c|p-index.def"`,
    /// `car_class = 0`).
    pub fn new() -> Self {
        Self {
            cars: None,
            players: None,
            none: CarIndexRecord::none(),
            details: None,
            details_ref: 0,
            intake: IndexIntake::NotStarted,
        }
    }

    pub fn intake(&self) -> IndexIntake {
        self.intake
    }

    pub fn car_count(&self) -> u32 {
        (self.cars.as_ref().map_or(0, |bytes| bytes.len()) / CAR_INDEX_RECORD_BYTES) as u32
    }

    pub fn player_count(&self) -> u32 {
        (self.players.as_ref().map_or(0, |bytes| bytes.len()) / PLAYER_INDEX_RECORD_BYTES) as u32
    }

    pub fn details_count(&self) -> u32 {
        (self.details.as_ref().map_or(0, |bytes| bytes.len()) / CAR_DETAILS_RECORD_BYTES) as u32
    }

    pub fn details_ref(&self) -> i32 {
        self.details_ref
    }

    pub fn details_loaded(&self) -> bool {
        self.details.is_some()
    }

    pub fn none_car(&self) -> &CarIndexRecord {
        &self.none
    }

    pub fn index_storage_bytes(&self) -> usize {
        self.cars.as_ref().map_or(0, |bytes| bytes.len())
            + self.players.as_ref().map_or(0, |bytes| bytes.len())
    }

    /// `G_CarDatabase::Init`, GAME `0x60a350` (RVA `0x20a350`,
    /// `mafia-re/game/ui/g_loadsave.cpp:2119-2147`).
    ///
    /// Reads `tables\carindex.def` and `tables\playerindex.def` via `read`.
    /// When a file is present (`Ok(Some(bytes))`), any previous buffer for that
    /// table is replaced and its record count becomes `bytes.len() / stride`;
    /// missing files (`Ok(None)`) leave the existing buffer untouched.
    pub fn init(
        &mut self,
        mut read: impl FnMut(&str) -> Result<Option<Vec<u8>>, String>,
    ) -> Result<(), CarDatabaseError> {
        for table in [IndexTable::Cars, IndexTable::Players] {
            self.intake = IndexIntake::Reading(table);
            let bytes = match read(table.path()) {
                Ok(bytes) => bytes,
                Err(error) => {
                    self.intake = IndexIntake::Interrupted(table);
                    return Err(CarDatabaseError::Source { table, error });
                }
            };
            if let Some(bytes) = bytes {
                if bytes.len() > i32::MAX as usize {
                    self.intake = IndexIntake::Interrupted(table);
                    return Err(CarDatabaseError::FileExtent(table));
                }
                match table {
                    IndexTable::Cars => self.cars = Some(bytes.into_boxed_slice()),
                    IndexTable::Players => self.players = Some(bytes.into_boxed_slice()),
                }
            }
        }
        self.intake = IndexIntake::Complete;
        Ok(())
    }

    /// `G_CarDatabase::Close`, GAME `0x60a420` (RVA `0x20a420`,
    /// `mafia-re/game/ui/g_loadsave.cpp:2150-2160`).
    ///
    /// Frees the `cars` and `players` buffers and zeroes their counts without
    /// touching `details` or `details_ref`, matching the PC binary.
    pub fn close(&mut self) {
        self.cars = None;
        self.players = None;
        self.intake = IndexIntake::NotStarted;
    }

    /// Read complete files through the installation's existing loose/DTA owner.
    /// A source error retains the completed table prefix and forbids replay.
    /// Missing files leave the corresponding storage untouched. No native
    /// dtaRead result, exception, uninitialized bytes or allocator is invented.
    pub fn read_index_tables(
        &mut self,
        read: impl FnMut(&str) -> Result<Option<Vec<u8>>, String>,
    ) -> Result<(), CarDatabaseError> {
        if self.intake != IndexIntake::NotStarted {
            return Err(CarDatabaseError::IntakeAlreadyEntered);
        }
        self.init(read)
    }

    /// `G_CarDatabase::GetCar`, GAME `0x60a460` (RVA `0x20a460`,
    /// `mafia-re/game/ui/g_loadsave.cpp:2164-2172`).
    ///
    /// Returns the fallback `none` record when `cars` is unloaded (or contains
    /// no complete record); returns record `0` (`cars[0]`) when `car & 0xffff`
    /// is out of range; otherwise returns record `car & 0xffff`.
    pub fn get_car(&self, car: u32) -> CarIndexRecord {
        let Some(cars) = self.cars.as_deref() else {
            return self.none;
        };
        let count = self.car_count();
        if count == 0 {
            return self.none;
        }
        let index = car & CAR_INDEX_MASK;
        let record_index = if index >= count { 0 } else { index };
        record_slice(cars, record_index, CAR_INDEX_RECORD_BYTES)
            .and_then(CarIndexRecord::from_bytes)
            .unwrap_or(self.none)
    }

    /// `G_CarDatabase::GetCarDetails`, GAME `0x60a4a0` (RVA `0x20a4a0`,
    /// `mafia-re/game/ui/g_loadsave.cpp:2175-2184`).
    ///
    /// Returns the parsed `S_car_details` record when `details` is loaded and
    /// `(car & 0xffff) < details_count()`, or `None` otherwise.
    pub fn get_car_details(&self, car: u32) -> Option<CarDetailsRecord> {
        let details = self.details.as_deref()?;
        let index = car & CAR_INDEX_MASK;
        if index >= self.details_count() {
            return None;
        }
        record_slice(details, index, CAR_DETAILS_RECORD_BYTES)
            .and_then(CarDetailsRecord::from_bytes)
    }

    /// `G_CarDatabase::GetPlayerModel`, GAME `0x60a4e0` (RVA `0x20a4e0`,
    /// `mafia-re/game/ui/g_loadsave.cpp:2187-2197`).
    ///
    /// Returns `players[id & 0xffff].model` when `players` is loaded and in
    /// range, or `b"-"` otherwise.
    pub fn get_player_model(&self, id: u32) -> &[u8] {
        let Some(players) = self.players.as_deref() else {
            return MISSING_PLAYER_MODEL;
        };
        let index = id & CAR_INDEX_MASK;
        if index >= self.player_count() {
            return MISSING_PLAYER_MODEL;
        }
        let Some(record) = record_slice(players, index, PLAYER_INDEX_RECORD_BYTES) else {
            return MISSING_PLAYER_MODEL;
        };
        c_str_prefix(&record[..0x20])
    }

    /// `G_CarDatabase::GetCarName`, GAME `0x60a510` (RVA `0x20a510`,
    /// `mafia-re/game/ui/g_loadsave.cpp:2200-2207`).
    ///
    /// Returns `cars[car & 0xffff].name` (`+0x60..+0x80`), or
    /// `b"Car out of range"` when the index is out of range.
    pub fn get_car_name(&self, car: u32) -> &[u8] {
        let index = car & CAR_INDEX_MASK;
        if index >= self.car_count() {
            return CAR_OUT_OF_RANGE_NAME;
        }
        let Some(cars) = self.cars.as_deref() else {
            return CAR_OUT_OF_RANGE_NAME;
        };
        let Some(record) = record_slice(cars, index, CAR_INDEX_RECORD_BYTES) else {
            return CAR_OUT_OF_RANGE_NAME;
        };
        c_str_prefix(&record[0x60..0x80])
    }

    /// `G_CarDatabase::GetCarSecondName`, GAME `0x60a540` (RVA `0x20a540`,
    /// `mafia-re/game/ui/g_loadsave.cpp:2211-2234`).
    ///
    /// Returns the text-database ID for a car color variant from
    /// `details[car & 0xffff].color_names`. Uses `car >> 24` when `color == 0`;
    /// variants `1..=4` index `color_names[1..=4]` and all other values fall
    /// back to `color_names[0]`. Returns `0` if `index >= car_count()` or
    /// `details` does not cover `index`.
    pub fn get_car_second_name(&self, car: u32, mut color: u32) -> u32 {
        let index = car & CAR_INDEX_MASK;
        if index >= self.car_count() {
            return 0;
        }
        let Some(details) = self.details.as_deref() else {
            return 0;
        };
        let Some(record) = record_slice(details, index, CAR_DETAILS_RECORD_BYTES) else {
            return 0;
        };
        if color == 0 {
            color = car >> CAR_VARIANT_SHIFT;
        }
        let field_offset = match color {
            1 => 0xb8,
            2 => 0xbc,
            3 => 0xc0,
            4 => 0xc4,
            _ => 0xb4,
        };
        read_u32_le(record, field_offset).unwrap_or(0)
    }

    /// `G_CarDatabase::RepairIndex`, GAME `0x60a600` (RVA `0x20a600`,
    /// `mafia-re/game/ui/g_loadsave.cpp:2237-2245`).
    ///
    /// Leaves `0` unchanged; resets `*car = 0` when `(car & 0xffff) >= car_count()`;
    /// otherwise when `details` is loaded and `(car >> 24) >= details[index].num_colors`,
    /// masks `*car &= 0xffff`.
    pub fn repair_index(&self, car: &mut u32) {
        if *car == 0 {
            return;
        }
        let index = *car & CAR_INDEX_MASK;
        if index >= self.car_count() {
            *car = 0;
            return;
        }
        if let Some(details) = self.details.as_deref() {
            if let Some(record) = record_slice(details, index, CAR_DETAILS_RECORD_BYTES) {
                if let Some(num_colors) = read_u32_le(record, 0xa8) {
                    if (*car >> CAR_VARIANT_SHIFT) >= num_colors {
                        *car &= CAR_INDEX_MASK;
                    }
                }
            }
        }
    }

    /// G_CarDatabase::GetCarModel, GAME RVA 0x20a6a0, mafia-re fe7e746.
    /// The output is an actual mutable C-string destination. An invalid index
    /// returns false without touching it. Host admission refuses an unterminated
    /// source allocation or undersized destination before any undefined access.
    pub fn get_car_model(
        &self,
        car: u32,
        destination: &mut [u8],
        second: bool,
    ) -> Result<bool, CarDatabaseError> {
        let index = car & CAR_INDEX_MASK;
        if index >= self.car_count() {
            return Ok(false);
        }
        let Some(cars) = self.cars.as_deref() else {
            return Ok(false);
        };
        let Some(start) = (index as usize).checked_mul(CAR_INDEX_RECORD_BYTES) else {
            return Ok(false);
        };
        let Some(source) = cars.get(start..) else {
            return Ok(false);
        };
        let length = source
            .iter()
            .position(|byte| *byte == 0)
            .ok_or(CarDatabaseError::UnterminatedCarId)?;
        let suffix = format!(
            "{:02}.i3d",
            (car >> CAR_VARIANT_SHIFT) + if second { 10 } else { 0 }
        );
        let required = length + suffix.len() + 1;
        if required > destination.len() {
            return Err(CarDatabaseError::OutputExtent {
                required,
                available: destination.len(),
            });
        }
        destination[..length].copy_from_slice(&source[..length]);
        destination[length..required - 1].copy_from_slice(suffix.as_bytes());
        destination[required - 1] = 0;
        Ok(true)
    }

    /// `G_CarDatabase::GetCarParams`, GAME `0x60a730` (RVA `0x20a730`,
    /// `mafia-re/game/ui/g_loadsave.cpp:2273-2299`).
    ///
    /// Zeroes all provided outputs, returns `false` when `(car & 0xffff) >= car_count()`,
    /// otherwise unpacks `index`, `level` (always `0` because the PC binary clears
    /// `CAR_LEVEL_MASK` before reading it), and `variant` (clamped to `0` if `> 4`).
    pub fn get_car_params(
        &self,
        mut car: u32,
        index: Option<&mut u32>,
        level: Option<&mut u32>,
        variant: Option<&mut u32>,
    ) -> bool {
        let mut index = index;
        let mut level = level;
        let mut variant = variant;
        if let Some(out) = index.as_deref_mut() {
            *out = 0;
        }
        if let Some(out) = level.as_deref_mut() {
            *out = 0;
        }
        if let Some(out) = variant.as_deref_mut() {
            *out = 0;
        }
        let car_index = car & CAR_INDEX_MASK;
        if car_index >= self.car_count() {
            return false;
        }
        if let Some(out) = index {
            *out = car_index;
        }
        car &= !CAR_LEVEL_MASK;
        if let Some(out) = level {
            let decoded_level = (car >> CAR_LEVEL_SHIFT) & 0xff;
            *out = if decoded_level > 2 { 0 } else { decoded_level };
        }
        if let Some(out) = variant {
            let decoded_variant = car >> CAR_VARIANT_SHIFT;
            *out = if decoded_variant > 4 {
                0
            } else {
                decoded_variant
            };
        }
        true
    }

    /// `G_CarDatabase::GetIDByParams`, GAME `0x60a7c0` (RVA `0x20a7c0`,
    /// `mafia-re/game/ui/g_loadsave.cpp:2302-2305`).
    ///
    /// Packs `(car & 0xffff) | (color << 24)`. `level` is ignored, matching the
    /// PC binary.
    pub fn get_id_by_params(&self, car: u32, _level: u32, color: u32) -> u32 {
        (car & CAR_INDEX_MASK) | (color << CAR_VARIANT_SHIFT)
    }

    /// `G_CarDatabase::LoadDetails`, GAME `0x60af70` (RVA `0x20af70`,
    /// `mafia-re/game/ui/g_loadsave.cpp:2553-2570`).
    ///
    /// Increments `details_ref`; if the new value is `> 1`, returns without
    /// re-reading. Otherwise resets `details_ref = 0`, reads
    /// `tables\carcyclopedia.def`, and when present stores the buffer and sets
    /// `details_ref = 1`. Missing files (`Ok(None)`) clear `details` and leave
    /// `details_ref == 0`.
    pub fn load_details(
        &mut self,
        mut read: impl FnMut(&str) -> Result<Option<Vec<u8>>, String>,
    ) -> Result<(), CarDatabaseError> {
        self.details_ref = self.details_ref.wrapping_add(1);
        if self.details_ref > 1 {
            return Ok(());
        }
        self.details_ref = 0;
        let bytes = read(CAR_DETAILS_PATH).map_err(CarDatabaseError::DetailsSource)?;
        let Some(bytes) = bytes else {
            self.details = None;
            return Ok(());
        };
        if bytes.len() > i32::MAX as usize {
            return Err(CarDatabaseError::DetailsExtent);
        }
        self.details = Some(bytes.into_boxed_slice());
        self.details_ref = 1;
        Ok(())
    }

    /// `G_CarDatabase::UnloadDetails`, GAME `0x60b000` (RVA `0x20b000`,
    /// `mafia-re/game/ui/g_loadsave.cpp:2573-2582`).
    ///
    /// Decrements `details_ref`; drops `details` only when the decremented
    /// count is `<= 0`, then unconditionally resets `details_ref = 0`
    /// (preserving the PC binary's double-load / single-unload behavior).
    pub fn unload_details(&mut self) {
        self.details_ref = self.details_ref.wrapping_sub(1);
        if self.details_ref <= 0 && self.details.is_some() {
            self.details = None;
        }
        self.details_ref = 0;
    }

    /// `G_CarDatabase::GetIdxByModel`, GAME `0x60a800` (RVA `0x20a800`,
    /// `mafia-re/game/ui/g_loadsave.cpp:2316-2324`).
    ///
    /// Scans from index `1` (`0` is skipped natively) for the first record
    /// whose `id` matches `model` ASCII-case-insensitively (`strcmpi`).
    /// Returns `0` when no match is found.
    pub fn get_idx_by_model(&self, model: &[u8]) -> u32 {
        let count = self.car_count();
        let Some(cars) = self.cars.as_deref() else {
            return 0;
        };
        let needle = c_str_prefix(model);
        for index in 1..count {
            let Some(start) = (index as usize).checked_mul(CAR_INDEX_RECORD_BYTES) else {
                break;
            };
            let Some(tail) = cars.get(start..) else {
                break;
            };
            if c_str_prefix(tail).eq_ignore_ascii_case(needle) {
                return index;
            }
        }
        0
    }

    /// `G_CarDatabase::GetIdxByModelLong`, GAME `0x60a850` (RVA `0x20a850`,
    /// `mafia-re/game/ui/g_loadsave.cpp:2329-2353`).
    ///
    /// Strips any path prefix up to the last `'\\'`, validates basename length
    /// `7..=31`, extracts `*variant = name[len - 5] - '0'` (clamped to `0` if
    /// `> 4`), strips the trailing 6 bytes (`"<d><d>.i3d"`), and scans from
    /// index `1` for an ASCII case-insensitive match on `id`. Returns `0` when
    /// invalid or not found.
    pub fn get_idx_by_model_long(&self, model: &[u8], variant: &mut u32) -> u32 {
        let full = c_str_prefix(model);
        let name = match full.iter().rposition(|&byte| byte == b'\\' || byte == b'/') {
            Some(pos) => &full[pos + 1..],
            None => full,
        };
        let len = name.len();
        if !(7..=31).contains(&len) {
            return 0;
        }
        let parsed_variant = u32::from(name[len - 5]).wrapping_sub(u32::from(b'0'));
        *variant = if parsed_variant > 4 {
            0
        } else {
            parsed_variant
        };
        let id = &name[..len - 6];
        let count = self.car_count();
        let Some(cars) = self.cars.as_deref() else {
            return 0;
        };
        for index in 1..count {
            let Some(start) = (index as usize).checked_mul(CAR_INDEX_RECORD_BYTES) else {
                break;
            };
            let Some(tail) = cars.get(start..) else {
                break;
            };
            if c_str_prefix(tail).eq_ignore_ascii_case(id) {
                return index;
            }
        }
        0
    }

    /// `G_CarDatabase::GetIDByActor`, GAME `0x60a910` (RVA `0x20a910`,
    /// `mafia-re/game/ui/g_loadsave.cpp:2357-2370`).
    ///
    /// Resolves a car actor's model `file_name` through `get_idx_by_model_long`,
    /// packs `variant << 24`, ORs clamped `actual_level << 16`, and masks off
    /// `CAR_LEVEL_MASK` (`0x00ff_0000`), matching the PC binary.
    pub fn get_id_by_actor(&self, actor: Option<&CarActorModel<'_>>) -> u32 {
        let Some(actor) = actor else {
            return 0;
        };
        let file_name = actor.file_name.unwrap_or(b"");
        let mut variant = 0u32;
        let mut id = self.get_idx_by_model_long(file_name, &mut variant);
        id |= variant << CAR_VARIANT_SHIFT;
        let level = if actor.actual_level < 0 {
            0u32
        } else {
            actor.actual_level as u32
        };
        id |= level << CAR_LEVEL_SHIFT;
        id & !CAR_LEVEL_MASK
    }

    /// `G_CarDatabase::GetIDByModel`, GAME `0x60a7e0` (RVA `0x20a7e0`,
    /// `mafia-re/game/ui/g_loadsave.cpp:2309-2312`).
    ///
    /// Packs `(get_idx_by_model(model) & 0xffff) | (color << 24)`. `level` is
    /// ignored, matching the PC binary.
    pub fn get_id_by_model(&self, model: &[u8], _level: u32, color: u32) -> u32 {
        (self.get_idx_by_model(model) & CAR_INDEX_MASK) | (color << CAR_VARIANT_SHIFT)
    }

    /// `G_CarDatabase::GetCarMaxColor`, GAME `0x60a660` (RVA `0x20a660`,
    /// `mafia-re/game/ui/g_loadsave.cpp:2248-2254`).
    ///
    /// Returns `details[car & 0xffff].num_colors - 1` when `index < car_count()`,
    /// `details` is loaded and covers `+0xa8..+0xac`, and `num_colors != 0`;
    /// otherwise returns `0`.
    pub fn get_car_max_color(&self, car: u32) -> u32 {
        let index = car & CAR_INDEX_MASK;
        if index >= self.car_count() {
            return 0;
        }
        let Some(details) = self.details.as_deref() else {
            return 0;
        };
        let Some(offset) = (index as usize)
            .checked_mul(CAR_DETAILS_RECORD_BYTES)
            .and_then(|base| base.checked_add(0xa8))
        else {
            return 0;
        };
        let Some(num_colors) = read_u32_le(details, offset) else {
            return 0;
        };
        if num_colors == 0 {
            0
        } else {
            num_colors - 1
        }
    }

    /// `G_CarDatabase::GetWreckageByModel`, GAME `0x60a970` (RVA `0x20a970`,
    /// `mafia-re/game/ui/g_loadsave.cpp:2375-2396`).
    ///
    /// Strips a case-sensitive `"FMV"` prefix if present, then scans from
    /// index `1` for an ASCII case-insensitive match on `id` and returns the
    /// record's `wreck_model` C-string slice (at `+0x20`), or `None`.
    pub fn get_wreckage_by_model(&self, model: &[u8]) -> Option<&[u8]> {
        let count = self.car_count();
        let cars = self.cars.as_deref()?;
        let needle = c_str_prefix(model);
        let needle = needle.strip_prefix(b"FMV").unwrap_or(needle);
        for index in 1..count {
            let start = (index as usize).checked_mul(CAR_INDEX_RECORD_BYTES)?;
            let wreck_start = start.checked_add(0x20)?;
            if c_str_prefix(cars.get(start..)?).eq_ignore_ascii_case(needle) {
                return Some(c_str_prefix(cars.get(wreck_start..)?));
            }
        }
        None
    }

    /// `G_CarDatabase::GetShadowByModel`, GAME `0x60aa20` (RVA `0x20aa20`,
    /// `mafia-re/game/ui/g_loadsave.cpp:2400-2420`).
    ///
    /// Strips a case-sensitive `"FMV"` prefix if present, then scans from
    /// index `1` for an ASCII case-insensitive match on `id` and returns the
    /// record's `shadow_model` C-string slice (at `+0x40`), or `None`.
    pub fn get_shadow_by_model(&self, model: &[u8]) -> Option<&[u8]> {
        let count = self.car_count();
        let cars = self.cars.as_deref()?;
        let needle = c_str_prefix(model);
        let needle = needle.strip_prefix(b"FMV").unwrap_or(needle);
        for index in 1..count {
            let start = (index as usize).checked_mul(CAR_INDEX_RECORD_BYTES)?;
            let shadow_start = start.checked_add(0x40)?;
            if c_str_prefix(cars.get(start..)?).eq_ignore_ascii_case(needle) {
                return Some(c_str_prefix(cars.get(shadow_start..)?));
            }
        }
        None
    }

    /// `G_CarDatabase::GetCivilMaskByModel`, GAME `0x60aad0` (RVA `0x20aad0`,
    /// `mafia-re/game/ui/g_loadsave.cpp:2424-2432`).
    ///
    /// Scans from index `1` for an ASCII case-insensitive match on `id` and
    /// returns `civil_mask` (`+0x98`), or `0` if not found.
    pub fn get_civil_mask_by_model(&self, model: &[u8]) -> u32 {
        let count = self.car_count();
        let Some(cars) = self.cars.as_deref() else {
            return 0;
        };
        let needle = c_str_prefix(model);
        for index in 1..count {
            let Some(start) = (index as usize).checked_mul(CAR_INDEX_RECORD_BYTES) else {
                break;
            };
            let Some(tail) = cars.get(start..) else {
                break;
            };
            if c_str_prefix(tail).eq_ignore_ascii_case(needle) {
                return read_u32_le(tail, 0x98).unwrap_or(0);
            }
        }
        0
    }

    /// `G_CarDatabase::GetCarsByClass`, GAME `0x60ab30` (RVA `0x20ab30`,
    /// `mafia-re/game/ui/g_loadsave.cpp:2435-2447`).
    ///
    /// Clears `list`, scans from index `0` for cars whose `car_class` (`+0x88`)
    /// shares a bit with `car_class` (and passes `enabled.have_car(i, false)`
    /// when `enabled` is `Some`), appends their indices, and returns `list.len()`.
    pub fn get_cars_by_class(
        &self,
        car_class: u32,
        list: &mut Vec<u32>,
        enabled: Option<&EnabledCars>,
    ) -> u32 {
        list.clear();
        let count = self.car_count();
        let Some(cars) = self.cars.as_deref() else {
            return 0;
        };
        for index in 0..count {
            let Some(record) = record_slice(cars, index, CAR_INDEX_RECORD_BYTES) else {
                break;
            };
            let Some(record_class) = read_u32_le(record, 0x88) else {
                break;
            };
            if (record_class & car_class) != 0
                && enabled.is_none_or(|filter| filter.have_car(index, false))
                && list.try_reserve(1).is_ok()
            {
                list.push(index);
            }
        }
        list.len() as u32
    }

    /// `G_CarDatabase::GetCarsByManufacturer`, GAME `0x60abe0` (RVA `0x20abe0`,
    /// `mafia-re/game/ui/g_loadsave.cpp:2450-2463`).
    ///
    /// Clears `list`, computes `mask = 1u32.wrapping_shl(manufacturer)`, scans
    /// from index `0` for cars whose `manufacturer` (`+0x80`) matches `mask`
    /// (and passes `enabled.have_car(i, false)` when `enabled` is `Some`),
    /// appends their indices, and returns `list.len()`.
    pub fn get_cars_by_manufacturer(
        &self,
        manufacturer: u32,
        list: &mut Vec<u32>,
        enabled: Option<&EnabledCars>,
    ) -> u32 {
        let mask = 1u32.wrapping_shl(manufacturer);
        list.clear();
        let count = self.car_count();
        let Some(cars) = self.cars.as_deref() else {
            return 0;
        };
        for index in 0..count {
            let Some(record) = record_slice(cars, index, CAR_INDEX_RECORD_BYTES) else {
                break;
            };
            let Some(record_manufacturer) = read_u32_le(record, 0x80) else {
                break;
            };
            if (record_manufacturer & mask) != 0
                && enabled.is_none_or(|filter| filter.have_car(index, false))
                && list.try_reserve(1).is_ok()
            {
                list.push(index);
            }
        }
        list.len() as u32
    }

    /// `G_CarDatabase::GetCarsByCarcyclopediaMask`, GAME `0x60aca0`
    /// (RVA `0x20aca0`, `mafia-re/game/ui/g_loadsave.cpp:2466-2477`).
    ///
    /// Clears `list`, returns `0` when `details` is unloaded, otherwise scans
    /// `0..details_count()` for records whose `carcyclopedia_mask` (`+0xb0`)
    /// shares a bit with `mask`, appends their indices, and returns `list.len()`.
    pub fn get_cars_by_carcyclopedia_mask(&self, mask: u32, list: &mut Vec<u32>) -> u32 {
        list.clear();
        let Some(details) = self.details.as_deref() else {
            return 0;
        };
        let count = self.details_count();
        for index in 0..count {
            let Some(record) = record_slice(details, index, CAR_DETAILS_RECORD_BYTES) else {
                break;
            };
            let Some(entry_mask) = read_u32_le(record, 0xb0) else {
                break;
            };
            if (entry_mask & mask) != 0 && list.try_reserve(1).is_ok() {
                list.push(index);
            }
        }
        list.len() as u32
    }

    /// `G_CarDatabase::IsEnabledForRace`, GAME `0x60ad40` (RVA `0x20ad40`,
    /// `mafia-re/game/ui/g_loadsave.cpp:2480-2486`).
    ///
    /// Tests `(cars[car & 0xffff].race_cars & mask) != 0` (`+0x84`).
    pub fn is_enabled_for_race(&self, car: u32, mask: u32) -> bool {
        let index = car & CAR_INDEX_MASK;
        if index >= self.car_count() {
            return false;
        }
        let Some(cars) = self.cars.as_deref() else {
            return false;
        };
        let Some(record) = record_slice(cars, index, CAR_INDEX_RECORD_BYTES) else {
            return false;
        };
        read_u32_le(record, 0x84).is_some_and(|race_cars| (race_cars & mask) != 0)
    }

    /// `G_CarDatabase::IsEnabledForChampionship`, GAME `0x60ad80`
    /// (RVA `0x20ad80`, `mafia-re/game/ui/g_loadsave.cpp:2489-2495`).
    ///
    /// Tests `(cars[car & 0xffff].car_class & mask) != 0` (`+0x88`).
    pub fn is_enabled_for_championship(&self, car: u32, mask: u32) -> bool {
        let index = car & CAR_INDEX_MASK;
        if index >= self.car_count() {
            return false;
        }
        let Some(cars) = self.cars.as_deref() else {
            return false;
        };
        let Some(record) = record_slice(cars, index, CAR_INDEX_RECORD_BYTES) else {
            return false;
        };
        read_u32_le(record, 0x88).is_some_and(|car_class| (car_class & mask) != 0)
    }

    /// `G_CarDatabase::IsEnabledForFreeride`, GAME `0x60adc0` (RVA `0x20adc0`,
    /// `mafia-re/game/ui/g_loadsave.cpp:2498-2504`).
    ///
    /// Tests `(cars[car & 0xffff].freeride_mask & mask) != 0` (`+0xa0`).
    pub fn is_enabled_for_freeride(&self, car: u32, mask: u32) -> bool {
        let index = car & CAR_INDEX_MASK;
        if index >= self.car_count() {
            return false;
        }
        let Some(cars) = self.cars.as_deref() else {
            return false;
        };
        let Some(record) = record_slice(cars, index, CAR_INDEX_RECORD_BYTES) else {
            return false;
        };
        read_u32_le(record, 0xa0).is_some_and(|freeride_mask| (freeride_mask & mask) != 0)
    }

    /// `G_CarDatabase::GetCarClass`, GAME `0x60ae00` (RVA `0x20ae00`,
    /// `mafia-re/game/ui/g_loadsave.cpp:2507-2513`).
    ///
    /// Returns `cars[car & 0xffff].car_class` (`+0x88`), or `0` if out of range.
    pub fn get_car_class(&self, car: u32) -> u32 {
        let index = car & CAR_INDEX_MASK;
        if index >= self.car_count() {
            return 0;
        }
        let Some(cars) = self.cars.as_deref() else {
            return 0;
        };
        let Some(record) = record_slice(cars, index, CAR_INDEX_RECORD_BYTES) else {
            return 0;
        };
        read_u32_le(record, 0x88).unwrap_or(0)
    }

    /// `G_CarDatabase::GetStealTime`, GAME `0x60ae30` (RVA `0x20ae30`,
    /// `mafia-re/game/ui/g_loadsave.cpp:2517-2525`).
    ///
    /// Scans from index `1` for an ASCII case-insensitive match on `id` and
    /// returns `steal_time` (`+0x90`, milliseconds), or `STEAL_TIME_DEFAULT`
    /// (`15000`) when not found.
    pub fn get_steal_time(&self, model: &[u8]) -> u32 {
        let count = self.car_count();
        let Some(cars) = self.cars.as_deref() else {
            return STEAL_TIME_DEFAULT;
        };
        let needle = c_str_prefix(model);
        for index in 1..count {
            let Some(start) = (index as usize).checked_mul(CAR_INDEX_RECORD_BYTES) else {
                break;
            };
            let Some(tail) = cars.get(start..) else {
                break;
            };
            if c_str_prefix(tail).eq_ignore_ascii_case(needle) {
                return read_u32_le(tail, 0x90).unwrap_or(STEAL_TIME_DEFAULT);
            }
        }
        STEAL_TIME_DEFAULT
    }

    /// `G_CarDatabase::GetPlayerCivilMaskByModel`, GAME `0x60aea0`
    /// (RVA `0x20aea0`, `mafia-re/game/ui/g_loadsave.cpp:2528-2536`).
    ///
    /// Scans `tables\playerindex.def` from index `0` for an ASCII
    /// case-insensitive match on `model` (`+0x00..+0x20`) and returns `flags`
    /// (`+0x20`), or `0` if not found.
    pub fn get_player_civil_mask_by_model(&self, model: &[u8]) -> u32 {
        let count = self.player_count();
        let Some(players) = self.players.as_deref() else {
            return 0;
        };
        let needle = c_str_prefix(model);
        for index in 0..count {
            let Some(record) = record_slice(players, index, PLAYER_INDEX_RECORD_BYTES) else {
                break;
            };
            if c_str_prefix(&record[..0x20]).eq_ignore_ascii_case(needle) {
                return read_u32_le(record, 0x20).unwrap_or(0);
            }
        }
        0
    }

    /// `G_CarDatabase::GetPlayersByCivilMask`, GAME `0x60aef0` (RVA `0x20aef0`,
    /// `mafia-re/game/ui/g_loadsave.cpp:2541-2550`).
    ///
    /// Scans `tables\playerindex.def` from index `0`, returning each record's
    /// `model` C-string slice (`+0x00`, stride `0x24`) whose `flags` (`+0x20`)
    /// share at least one bit with `mask`.
    pub fn get_players_by_civil_mask(&self, mask: u32) -> Vec<&[u8]> {
        let count = self.player_count();
        let Some(players) = self.players.as_deref() else {
            return Vec::new();
        };
        let mut list = Vec::new();
        for index in 0..count {
            let Some(record) = record_slice(players, index, PLAYER_INDEX_RECORD_BYTES) else {
                break;
            };
            let Some(flags) = read_u32_le(record, 0x20) else {
                break;
            };
            if (flags & mask) != 0 && list.try_reserve(1).is_ok() {
                list.push(c_str_prefix(&record[..0x20]));
            }
        }
        list
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(ids: &[&[u8]], trailing: usize) -> Vec<u8> {
        let mut bytes = vec![0; ids.len() * CAR_INDEX_RECORD_BYTES + trailing];
        for (index, id) in ids.iter().enumerate() {
            let start = index * CAR_INDEX_RECORD_BYTES;
            bytes[start..start + id.len()].copy_from_slice(id);
        }
        bytes
    }

    fn database(bytes: Vec<u8>) -> CarDatabase {
        let mut database = CarDatabase::default();
        let mut bytes = Some(bytes);
        database
            .read_index_tables(|path| {
                Ok(if path == IndexTable::Cars.path() {
                    bytes.take()
                } else {
                    None
                })
            })
            .unwrap();
        database
    }

    #[test]
    fn original_record_strides_floor_counts_and_preserve_trailing_bytes() {
        let mut database = CarDatabase::default();
        let mut paths = Vec::new();
        database
            .read_index_tables(|path| {
                paths.push(path.to_owned());
                Ok(Some(match path {
                    "tables\\carindex.def" => table(&[b"alpha", b"beta"], 167),
                    "tables\\playerindex.def" => vec![0x81; 3 * 0x24 + 35],
                    _ => panic!("unexpected path"),
                }))
            })
            .unwrap();
        assert_eq!(paths, ["tables\\carindex.def", "tables\\playerindex.def"]);
        assert_eq!(database.intake(), IndexIntake::Complete);
        assert_eq!(database.car_count(), 2);
        assert_eq!(database.player_count(), 3);
        assert_eq!(
            database.index_storage_bytes(),
            2 * 0xa8 + 167 + 3 * 0x24 + 35
        );
    }

    #[test]
    fn missing_files_remain_empty_and_intake_cannot_be_replayed() {
        let mut database = CarDatabase::default();
        database.read_index_tables(|_| Ok(None)).unwrap();
        assert_eq!(database.car_count(), 0);
        assert_eq!(database.player_count(), 0);
        assert_eq!(database.index_storage_bytes(), 0);
        assert_eq!(
            database.read_index_tables(|_| panic!("must not read")),
            Err(CarDatabaseError::IntakeAlreadyEntered)
        );
    }

    #[test]
    fn source_failure_keeps_the_completed_prefix_and_is_sticky() {
        for fail in [IndexTable::Cars, IndexTable::Players] {
            let mut database = CarDatabase::default();
            assert_eq!(
                database.read_index_tables(|path| {
                    if path == fail.path() {
                        Err("interrupted".into())
                    } else {
                        Ok(Some(table(&[b"retained"], 0)))
                    }
                }),
                Err(CarDatabaseError::Source {
                    table: fail,
                    error: "interrupted".into(),
                })
            );
            assert_eq!(database.intake(), IndexIntake::Interrupted(fail));
            assert_eq!(database.car_count(), u32::from(fail == IndexTable::Players));
            assert_eq!(database.player_count(), 0);
            assert_eq!(
                database.read_index_tables(|_| panic!("must not retry")),
                Err(CarDatabaseError::IntakeAlreadyEntered)
            );
        }
    }

    #[test]
    fn descriptor_mask_shift_second_variant_and_minimum_decimal_width() {
        let database = database(table(&[b"first", b"second"], 0));
        for (descriptor, second, expected) in [
            (1, false, b"second00.i3d".as_slice()),
            (0x00ff_0001, false, b"second00.i3d".as_slice()),
            (0x0900_0001, false, b"second09.i3d".as_slice()),
            (0x0a00_0000, false, b"first10.i3d".as_slice()),
            (0xff00_0001, false, b"second255.i3d".as_slice()),
            (0, true, b"first10.i3d".as_slice()),
            (0xff00_0001, true, b"second265.i3d".as_slice()),
        ] {
            let mut output = [0xa5; 64];
            assert_eq!(
                database.get_car_model(descriptor, &mut output, second),
                Ok(true)
            );
            assert_eq!(&output[..expected.len()], expected);
            assert_eq!(output[expected.len()], 0);
            assert!(output[expected.len() + 1..]
                .iter()
                .all(|byte| *byte == 0xa5));
        }
    }

    #[test]
    fn invalid_indices_do_not_read_or_modify_the_destination() {
        for database in [CarDatabase::default(), database(table(&[b"valid"], 167))] {
            for descriptor in [1, 0xffff, u32::MAX] {
                let mut output = [0x81; 19];
                assert_eq!(
                    database.get_car_model(descriptor, &mut output, true),
                    Ok(false)
                );
                assert_eq!(output, [0x81; 19]);
            }
            assert_eq!(database.get_car_model(u32::MAX, &mut [], false), Ok(false));
        }
    }

    #[test]
    fn source_c_string_is_not_truncated_to_the_nominal_id_field() {
        let mut bytes = vec![b'x'; CAR_INDEX_RECORD_BYTES];
        bytes[36] = 0;
        let database = database(bytes);
        let mut output = [0; 64];
        assert_eq!(database.get_car_model(0, &mut output, false), Ok(true));
        assert_eq!(&output[..36], &[b'x'; 36]);
        assert_eq!(&output[36..43], b"00.i3d\0");
    }

    #[test]
    fn raw_bytes_and_host_refusals_do_not_invent_a_filename() {
        let database = database(table(&[&[0xff, 0x81]], 0));
        let mut output = [0xa5; 8];
        assert!(matches!(
            database.get_car_model(0, &mut output, false),
            Err(CarDatabaseError::OutputExtent {
                required: 9,
                available: 8
            })
        ));
        assert_eq!(output, [0xa5; 8]);
        let mut output = [0xa5; 9];
        assert_eq!(database.get_car_model(0, &mut output, false), Ok(true));
        assert_eq!(&output, b"\xff\x8100.i3d\0");
        let database = CarDatabase {
            cars: Some(vec![0xff; CAR_INDEX_RECORD_BYTES].into_boxed_slice()),
            ..Default::default()
        };
        let mut output = [0xa5; 256];
        assert_eq!(
            database.get_car_model(0, &mut output, false),
            Err(CarDatabaseError::UnterminatedCarId)
        );
        assert_eq!(output, [0xa5; 256]);
    }

    fn car_table_with_fields(entries: &[(&[u8], &[u8], u32)]) -> Vec<u8> {
        let mut bytes = vec![0; entries.len() * CAR_INDEX_RECORD_BYTES];
        for (index, &(id, shadow, civil_mask)) in entries.iter().enumerate() {
            let start = index * CAR_INDEX_RECORD_BYTES;
            bytes[start..start + id.len()].copy_from_slice(id);
            bytes[start + 0x40..start + 0x40 + shadow.len()].copy_from_slice(shadow);
            bytes[start + 0x98..start + 0x9c].copy_from_slice(&civil_mask.to_le_bytes());
        }
        bytes
    }

    fn player_table(entries: &[(&[u8], u32)]) -> Vec<u8> {
        let mut bytes = vec![0; entries.len() * PLAYER_INDEX_RECORD_BYTES];
        for (index, &(model, flags)) in entries.iter().enumerate() {
            let start = index * PLAYER_INDEX_RECORD_BYTES;
            bytes[start..start + model.len()].copy_from_slice(model);
            bytes[start + 0x20..start + 0x24].copy_from_slice(&flags.to_le_bytes());
        }
        bytes
    }

    fn details_table(num_colors: &[u32], trailing: usize) -> Vec<u8> {
        let mut bytes = vec![0; num_colors.len() * CAR_DETAILS_RECORD_BYTES + trailing];
        for (index, &colors) in num_colors.iter().enumerate() {
            let start = index * CAR_DETAILS_RECORD_BYTES;
            bytes[start + 0xa8..start + 0xac].copy_from_slice(&colors.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn load_and_unload_details_match_native_refcount_and_reset_quirk() {
        let mut database = CarDatabase::default();
        assert_eq!(database.details_ref(), 0);
        assert_eq!(database.details_count(), 0);
        assert!(!database.details_loaded());

        let mut reads = 0usize;
        database
            .load_details(|path| {
                assert_eq!(path, CAR_DETAILS_PATH);
                reads += 1;
                Ok(Some(details_table(&[1, 3, 5], 17)))
            })
            .unwrap();
        assert_eq!(reads, 1);
        assert_eq!(database.details_ref(), 1);
        assert_eq!(database.details_count(), 3);
        assert!(database.details_loaded());

        // Second load increments details_ref to 2 without reading again.
        database
            .load_details(|_| {
                reads += 1;
                panic!("second load must not re-read while details_ref == 1");
            })
            .unwrap();
        assert_eq!(reads, 1);
        assert_eq!(database.details_ref(), 2);
        assert_eq!(database.details_count(), 3);

        // First unload decrements 2 -> 1 (> 0), so details remain allocated,
        // then unconditionally resets details_ref = 0 (GAME 0x60b038).
        database.unload_details();
        assert_eq!(database.details_ref(), 0);
        assert!(database.details_loaded());
        assert_eq!(database.details_count(), 3);

        // Next load sees details_ref == 0 -> increments to 1 -> reads fresh table.
        database
            .load_details(|path| {
                assert_eq!(path, CAR_DETAILS_PATH);
                reads += 1;
                Ok(Some(details_table(&[2, 4], 0)))
            })
            .unwrap();
        assert_eq!(reads, 2);
        assert_eq!(database.details_ref(), 1);
        assert_eq!(database.details_count(), 2);

        // Unload from ref 1 decrements 1 -> 0 (<= 0) and frees details.
        database.unload_details();
        assert_eq!(database.details_ref(), 0);
        assert!(!database.details_loaded());
        assert_eq!(database.details_count(), 0);

        // Missing file leaves details empty and details_ref == 0.
        database.load_details(|_| Ok(None)).unwrap();
        assert_eq!(database.details_ref(), 0);
        assert!(!database.details_loaded());

        // Source error propagates and leaves details_ref == 0.
        assert_eq!(
            database.load_details(|_| Err("io failure".into())),
            Err(CarDatabaseError::DetailsSource("io failure".into()))
        );
        assert_eq!(database.details_ref(), 0);
    }

    #[test]
    fn get_idx_and_id_by_model_skip_index_zero_and_match_ascii_case_insensitively() {
        let database = database(table(&[b"sentinel", b"fordttud", b"schubert"], 0));
        assert_eq!(database.get_idx_by_model(b"sentinel"), 0);
        assert_eq!(database.get_idx_by_model(b"fordttud"), 1);
        assert_eq!(database.get_idx_by_model(b"FORDTTUD"), 1);
        assert_eq!(database.get_idx_by_model(b"ScHuBeRt\0ignored"), 2);
        assert_eq!(database.get_idx_by_model(b"missing"), 0);

        // Level argument is ignored; color is shifted left by 24 bits.
        assert_eq!(database.get_id_by_model(b"FORDTTUD", 2, 3), 0x0300_0001);
        assert_eq!(database.get_id_by_model(b"schubert", 0xff, 0), 2);
        assert_eq!(database.get_id_by_model(b"missing", 1, 4), 0x0400_0000);
        assert_eq!(CarDatabase::default().get_idx_by_model(b"fordttud"), 0);
    }

    #[test]
    fn get_car_max_color_reads_details_plus_a8_and_handles_missing_and_zero() {
        let mut database = database(table(&[b"zero", b"one", b"two", b"three"], 0));
        // Unloaded details always return 0.
        assert_eq!(database.get_car_max_color(1), 0);

        // Details shorter than cars tests safe bounds on index 3.
        database
            .load_details(|_| Ok(Some(details_table(&[5, 0, 4], 0))))
            .unwrap();
        assert_eq!(database.get_car_max_color(0), 4);
        assert_eq!(database.get_car_max_color(0x07ff_0000), 4);
        assert_eq!(database.get_car_max_color(1), 0);
        assert_eq!(database.get_car_max_color(2), 3);
        assert_eq!(database.get_car_max_color(3), 0);
        assert_eq!(database.get_car_max_color(4), 0);
        assert_eq!(database.get_car_max_color(0xffff), 0);

        database.unload_details();
        assert_eq!(database.get_car_max_color(2), 0);
    }

    #[test]
    fn get_shadow_and_civil_mask_by_model_follow_native_prefix_and_index_rules() {
        let database = database(car_table_with_fields(&[
            (b"zero", b"zeroS.i3d", 0x1111),
            (b"fordttud", b"fordTrunS.i3d", 0x0000_002a),
            (b"blackha", b"blackS.i3d", 0x8000_0001),
        ]));
        // Index 0 is skipped by both lookups.
        assert_eq!(database.get_shadow_by_model(b"zero"), None);
        assert_eq!(database.get_shadow_by_model(b"FMVzero"), None);
        assert_eq!(database.get_civil_mask_by_model(b"zero"), 0);

        // Shadow lookup strips exact uppercase "FMV" prefix only.
        assert_eq!(
            database.get_shadow_by_model(b"FORDTTUD"),
            Some(b"fordTrunS.i3d".as_slice())
        );
        assert_eq!(
            database.get_shadow_by_model(b"FMVfordttud"),
            Some(b"fordTrunS.i3d".as_slice())
        );
        assert_eq!(
            database.get_shadow_by_model(b"FMVBLACKHA\0tail"),
            Some(b"blackS.i3d".as_slice())
        );
        assert_eq!(database.get_shadow_by_model(b"fmvfordttud"), None);
        assert_eq!(database.get_shadow_by_model(b"unknown"), None);

        // Civil mask lookup does not strip "FMV" and reads +0x98 LE.
        assert_eq!(database.get_civil_mask_by_model(b"fordttud"), 0x2a);
        assert_eq!(database.get_civil_mask_by_model(b"BLACKHA"), 0x8000_0001);
        assert_eq!(database.get_civil_mask_by_model(b"FMVfordttud"), 0);
        assert_eq!(database.get_civil_mask_by_model(b"unknown"), 0);
    }

    #[test]
    fn get_players_by_civil_mask_includes_index_zero_and_filters_by_flags() {
        let mut database = CarDatabase::default();
        assert!(database.get_players_by_civil_mask(0xffff_ffff).is_empty());

        let players = player_table(&[
            (b"civil00.i3d", 0x0001),
            (b"mafia01.i3d", 0x0004),
            (b"both02.i3d", 0x0005),
            (b"none03.i3d", 0x0000),
        ]);
        let mut players = Some(players);
        database
            .read_index_tables(|path| {
                Ok(if path == IndexTable::Players.path() {
                    players.take()
                } else {
                    None
                })
            })
            .unwrap();

        assert_eq!(
            database.get_players_by_civil_mask(0x0001),
            vec![b"civil00.i3d".as_slice(), b"both02.i3d".as_slice()]
        );
        assert_eq!(
            database.get_players_by_civil_mask(0x0004),
            vec![b"mafia01.i3d".as_slice(), b"both02.i3d".as_slice()]
        );
        assert!(database.get_players_by_civil_mask(0x0008).is_empty());
        assert!(database.get_players_by_civil_mask(0).is_empty());
    }

    struct CarSpec<'a> {
        id: &'a [u8],
        wreck: &'a [u8],
        shadow: &'a [u8],
        name: &'a [u8],
        manufacturer: u32,
        race_cars: u32,
        car_class: u32,
        steal_time: u32,
        civil_mask: u32,
        freeride_mask: u32,
    }

    fn make_car_record(spec: CarSpec<'_>) -> CarIndexRecord {
        let mut record = CarIndexRecord::default();
        write_c_str(&mut record.id, spec.id);
        write_c_str(&mut record.wreck_model, spec.wreck);
        write_c_str(&mut record.shadow_model, spec.shadow);
        write_c_str(&mut record.name, spec.name);
        record.manufacturer = spec.manufacturer;
        record.race_cars = spec.race_cars;
        record.car_class = spec.car_class;
        record.steal_time = spec.steal_time;
        record.civil_mask = spec.civil_mask;
        record.freeride_mask = spec.freeride_mask;
        record
    }

    fn serialize_cars(records: &[CarIndexRecord]) -> Vec<u8> {
        let mut out = Vec::with_capacity(records.len() * CAR_INDEX_RECORD_BYTES);
        for rec in records {
            out.extend_from_slice(&rec.to_bytes());
        }
        out
    }

    fn serialize_details(records: &[CarDetailsRecord]) -> Vec<u8> {
        let mut out = Vec::with_capacity(records.len() * CAR_DETAILS_RECORD_BYTES);
        for rec in records {
            out.extend_from_slice(&rec.to_bytes());
        }
        out
    }

    fn sample_cars() -> Vec<CarIndexRecord> {
        vec![
            make_car_record(CarSpec {
                id: b"sentinel",
                wreck: b"sentW.i3d",
                shadow: b"sentS.i3d",
                name: b"Sentinel Zero",
                manufacturer: 1 << 0,
                race_cars: 0x0001,
                car_class: 0x0001,
                steal_time: 4000,
                civil_mask: 0x01,
                freeride_mask: 0x0001,
            }),
            make_car_record(CarSpec {
                id: b"fordttud",
                wreck: b"fordTrun.I3D",
                shadow: b"fordTrunS.i3d",
                name: b"Bolt Ace Tudor",
                manufacturer: 1 << 1,
                race_cars: 0x0002,
                car_class: 0x0006,
                steal_time: 5500,
                civil_mask: 0x02,
                freeride_mask: 0x0004,
            }),
            make_car_record(CarSpec {
                id: b"schubert",
                wreck: b"schubW.i3d",
                shadow: b"schubS.i3d",
                name: b"Schubert Six",
                manufacturer: 1 << 2,
                race_cars: 0x0004,
                car_class: 0x0004,
                steal_time: 7250,
                civil_mask: 0x08,
                freeride_mask: 0x0010,
            }),
            make_car_record(CarSpec {
                id: b"blackha",
                wreck: b"blackW.i3d",
                shadow: b"blackS.i3d",
                name: b"Blackhawk 16",
                manufacturer: (1 << 1) | (1 << 3),
                race_cars: 0x000a,
                car_class: 0x0002,
                steal_time: 9100,
                civil_mask: 0x10,
                freeride_mask: 0x0024,
            }),
        ]
    }

    #[test]
    fn constructor_initializes_none_record_and_zero_state() {
        let db = CarDatabase::new();
        assert_eq!(db.car_count(), 0);
        assert_eq!(db.player_count(), 0);
        assert_eq!(db.details_count(), 0);
        assert_eq!(db.details_ref(), 0);
        assert!(!db.details_loaded());
        assert_eq!(db.intake(), IndexIntake::NotStarted);
        assert_eq!(db.none_car().id_bytes(), b"none");
        assert_eq!(db.none_car().name_bytes(), b"Spatny c|p-index.def");
        assert_eq!(db.none_car().car_class, 0);
        assert_eq!(db.get_car(0), *db.none_car());
        assert_eq!(db.get_car(42), *db.none_car());
    }

    #[test]
    fn init_and_close_replace_tables_and_close_preserves_details() {
        let mut db = CarDatabase::new();
        let cars1 = serialize_cars(&sample_cars()[..2]);
        let players1 = player_table(&[(b"civil00.i3d", 0x1), (b"mafia01.i3d", 0x2)]);
        db.init(|path| match path {
            "tables\\carindex.def" => Ok(Some(cars1.clone())),
            "tables\\playerindex.def" => Ok(Some(players1.clone())),
            _ => panic!("unexpected path {path}"),
        })
        .unwrap();
        assert_eq!(db.car_count(), 2);
        assert_eq!(db.player_count(), 2);

        // Load details before calling Init again and Close.
        db.load_details(|_| Ok(Some(details_table(&[3, 2], 0))))
            .unwrap();
        assert!(db.details_loaded());
        assert_eq!(db.details_ref(), 1);

        // Second Init replaces cars when present and leaves players untouched when missing.
        let cars2 = serialize_cars(&sample_cars());
        db.init(|path| match path {
            "tables\\carindex.def" => Ok(Some(cars2.clone())),
            "tables\\playerindex.def" => Ok(None),
            _ => panic!("unexpected path {path}"),
        })
        .unwrap();
        assert_eq!(db.car_count(), 4);
        assert_eq!(db.player_count(), 2);

        // Close frees cars and players but does NOT touch details/details_ref.
        db.close();
        assert_eq!(db.car_count(), 0);
        assert_eq!(db.player_count(), 0);
        assert_eq!(db.intake(), IndexIntake::NotStarted);
        assert!(db.details_loaded());
        assert_eq!(db.details_ref(), 1);
        assert_eq!(db.get_car(0), *db.none_car());
    }

    #[test]
    fn get_car_get_car_details_get_player_model_and_get_car_name_match_native() {
        let mut db = CarDatabase::new();
        assert_eq!(db.get_car(0).id_bytes(), b"none");
        assert_eq!(db.get_car_details(0), None);
        assert_eq!(db.get_player_model(0), b"-");
        assert_eq!(db.get_car_name(0), b"Car out of range");

        let cars = sample_cars();
        let players = player_table(&[(b"civil00.i3d", 0x1), (b"tommy.i3d", 0x4)]);
        db.init(|path| match path {
            "tables\\carindex.def" => Ok(Some(serialize_cars(&cars))),
            "tables\\playerindex.def" => Ok(Some(players.clone())),
            _ => Ok(None),
        })
        .unwrap();

        // Valid index and out-of-range fallback to cars[0] (GetCar 0x60a460).
        assert_eq!(db.get_car(1), cars[1]);
        assert_eq!(db.get_car(0x0302_0002), cars[2]);
        assert_eq!(db.get_car(4), cars[0]);
        assert_eq!(db.get_car(0xffff), cars[0]);

        // GetCarName masks low 16 bits and returns "Car out of range" when >= num_cars.
        assert_eq!(db.get_car_name(0), b"Sentinel Zero");
        assert_eq!(db.get_car_name(0x0201_0001), b"Bolt Ace Tudor");
        assert_eq!(db.get_car_name(3), b"Blackhawk 16");
        assert_eq!(db.get_car_name(4), b"Car out of range");

        // GetPlayerModel masks low 16 bits and returns "-" out of range.
        assert_eq!(db.get_player_model(0), b"civil00.i3d");
        assert_eq!(db.get_player_model(0x0500_0001), b"tommy.i3d");
        assert_eq!(db.get_player_model(2), b"-");

        // GetCarDetails checks num_details independently of num_cars.
        let detail0 = CarDetailsRecord {
            car: cars[0],
            num_colors: 2,
            unknown_ac: 3,
            carcyclopedia_mask: 0x05,
            color_names: [100, 101, 102, 103, 104],
            text_id: 9001,
        };
        let detail1 = CarDetailsRecord {
            car: cars[1],
            num_colors: 5,
            unknown_ac: 3,
            carcyclopedia_mask: 0x0a,
            color_names: [200, 201, 202, 203, 204],
            text_id: 9002,
        };
        db.load_details(|_| Ok(Some(serialize_details(&[detail0, detail1]))))
            .unwrap();
        assert_eq!(db.get_car_details(0), Some(detail0));
        assert_eq!(db.get_car_details(0x0400_0001), Some(detail1));
        assert_eq!(db.get_car_details(2), None);
    }

    #[test]
    fn get_car_second_name_and_repair_index_match_native_edge_cases() {
        let mut db = CarDatabase::new();
        let cars = sample_cars();
        db.init(|path| match path {
            "tables\\carindex.def" => Ok(Some(serialize_cars(&cars))),
            _ => Ok(None),
        })
        .unwrap();

        // Without details: GetCarSecondName returns 0; RepairIndex only clears out-of-range.
        assert_eq!(db.get_car_second_name(1, 0), 0);
        let mut zero = 0u32;
        db.repair_index(&mut zero);
        assert_eq!(zero, 0);
        let mut out_of_range = 0x0200_0009u32;
        db.repair_index(&mut out_of_range);
        assert_eq!(out_of_range, 0);
        let mut in_range_high_color = 0x0901_0001u32;
        db.repair_index(&mut in_range_high_color);
        assert_eq!(in_range_high_color, 0x0901_0001);

        // Load details for indices 0..3 (index 3 missing to verify bounds check).
        let details = [
            CarDetailsRecord {
                car: cars[0],
                num_colors: 0,
                unknown_ac: 3,
                carcyclopedia_mask: 0,
                color_names: [10, 11, 12, 13, 14],
                text_id: 1,
            },
            CarDetailsRecord {
                car: cars[1],
                num_colors: 3,
                unknown_ac: 3,
                carcyclopedia_mask: 0,
                color_names: [20, 21, 22, 23, 24],
                text_id: 2,
            },
            CarDetailsRecord {
                car: cars[2],
                num_colors: 5,
                unknown_ac: 3,
                carcyclopedia_mask: 0,
                color_names: [30, 31, 32, 33, 34],
                text_id: 3,
            },
        ];
        db.load_details(|_| Ok(Some(serialize_details(&details))))
            .unwrap();

        // GetCarSecondName: color == 0 reads car >> 24; 1..=4 index color_names[1..=4]; others -> [0].
        assert_eq!(db.get_car_second_name(0x0000_0001, 0), 20);
        assert_eq!(db.get_car_second_name(0x0100_0001, 0), 21);
        assert_eq!(db.get_car_second_name(0x0200_0001, 0), 22);
        assert_eq!(db.get_car_second_name(0x0300_0001, 0), 23);
        assert_eq!(db.get_car_second_name(0x0400_0001, 0), 24);
        assert_eq!(db.get_car_second_name(0x0500_0001, 0), 20);
        // Explicit non-zero color overrides descriptor variant; > 4 falls back to [0].
        assert_eq!(db.get_car_second_name(0x0400_0001, 2), 22);
        assert_eq!(db.get_car_second_name(0x0400_0001, 5), 20);
        // Out of car_count or missing details record -> 0.
        assert_eq!(db.get_car_second_name(3, 1), 0);
        assert_eq!(db.get_car_second_name(4, 1), 0);

        // RepairIndex with details loaded: variant >= num_colors masks to CAR_INDEX_MASK.
        let mut ok_color = 0x0201_0001u32;
        db.repair_index(&mut ok_color);
        assert_eq!(ok_color, 0x0201_0001);

        let mut bad_color = 0x0301_0001u32;
        db.repair_index(&mut bad_color);
        assert_eq!(bad_color, 0x0000_0001);

        // num_colors == 0: even variant 0 satisfies 0 >= 0, clearing upper bits.
        let mut zero_colors = 0x0002_0000u32;
        db.repair_index(&mut zero_colors);
        assert_eq!(zero_colors, 0x0000_0000);
    }

    #[test]
    fn get_car_params_and_get_id_by_params_match_native_bit_packing() {
        let db = database(serialize_cars(&sample_cars()));

        // Out of range zeroes every supplied output and returns false.
        let (mut idx, mut lvl, mut var) = (99u32, 99u32, 99u32);
        assert!(!db.get_car_params(0x0201_0004, Some(&mut idx), Some(&mut lvl), Some(&mut var)));
        assert_eq!((idx, lvl, var), (0, 0, 0));

        // Valid descriptor: level is always cleared to 0, variant clamped if > 4.
        assert!(db.get_car_params(0x0302_0001, Some(&mut idx), Some(&mut lvl), Some(&mut var)));
        assert_eq!((idx, lvl, var), (1, 0, 3));

        assert!(db.get_car_params(0x0501_0002, Some(&mut idx), Some(&mut lvl), Some(&mut var)));
        assert_eq!((idx, lvl, var), (2, 0, 0));

        // Optional output pointers may be None.
        let mut only_var = 77u32;
        assert!(db.get_car_params(0x0400_0003, None, None, Some(&mut only_var)));
        assert_eq!(only_var, 4);

        // GetIDByParams ignores level and masks car to low 16 bits.
        assert_eq!(db.get_id_by_params(0xabcd_0002, 2, 3), 0x0300_0002);
        assert_eq!(db.get_id_by_params(1, 0xff, 0), 1);
    }

    #[test]
    fn get_idx_by_model_long_and_get_id_by_actor_parse_paths_variants_and_levels() {
        let db = database(serialize_cars(&sample_cars()));

        // Too short (< 7) or too long (> 31) leave variant untouched and return 0.
        let mut variant = 7u32;
        assert_eq!(db.get_idx_by_model_long(b"a00.i3", &mut variant), 0);
        assert_eq!(variant, 7);
        assert_eq!(
            db.get_idx_by_model_long(b"abcdefghijklmnopqrstuvwxyz00.i3d", &mut variant),
            0
        );
        assert_eq!(variant, 7);

        // Strips directory prefix before last '\\', extracts single digit at len - 5, skips index 0.
        assert_eq!(
            db.get_idx_by_model_long(b"models\\cars\\FORDTTUD03.i3d", &mut variant),
            1
        );
        assert_eq!(variant, 3);
        assert_eq!(
            db.get_idx_by_model_long(b"models/cars/FORDTTUD02.i3d", &mut variant),
            1
        );
        assert_eq!(variant, 2);

        // Variant digit > '4' or < '0' clamps to 0.
        assert_eq!(
            db.get_idx_by_model_long(b"models\\schubert09.i3d", &mut variant),
            2
        );
        assert_eq!(variant, 0);
        assert_eq!(
            db.get_idx_by_model_long(b"models\\blackha0!.i3d", &mut variant),
            3
        );
        assert_eq!(variant, 0);

        // Index 0 is skipped even when matched by basename, though variant is still written.
        variant = 99;
        assert_eq!(db.get_idx_by_model_long(b"sentinel02.i3d", &mut variant), 0);
        assert_eq!(variant, 2);

        // GetIDByActor: None -> 0; valid actor packs variant << 24 and clears level bits.
        assert_eq!(db.get_id_by_actor(None), 0);
        let actor_ok = CarActorModel {
            file_name: Some(b"models\\fordttud04.i3d"),
            actual_level: 2,
        };
        assert_eq!(db.get_id_by_actor(Some(&actor_ok)), 0x0400_0001);

        let actor_neg_level = CarActorModel {
            file_name: Some(b"models\\schubert01.i3d"),
            actual_level: -1,
        };
        assert_eq!(db.get_id_by_actor(Some(&actor_neg_level)), 0x0100_0002);

        let actor_no_name = CarActorModel {
            file_name: None,
            actual_level: 1,
        };
        assert_eq!(db.get_id_by_actor(Some(&actor_no_name)), 0);
    }

    #[test]
    fn get_wreckage_by_model_strips_uppercase_fmv_and_skips_zero() {
        let db = database(serialize_cars(&sample_cars()));
        assert_eq!(db.get_wreckage_by_model(b"sentinel"), None);
        assert_eq!(db.get_wreckage_by_model(b"FMVsentinel"), None);
        assert_eq!(
            db.get_wreckage_by_model(b"FORDTTUD"),
            Some(b"fordTrun.I3D".as_slice())
        );
        assert_eq!(
            db.get_wreckage_by_model(b"FMVfordttud"),
            Some(b"fordTrun.I3D".as_slice())
        );
        assert_eq!(db.get_wreckage_by_model(b"fmvfordttud"), None);
        assert_eq!(db.get_wreckage_by_model(b"missing"), None);
    }

    #[test]
    fn filter_queries_by_class_manufacturer_and_carcyclopedia_mask() {
        let mut db = CarDatabase::new();
        let cars = sample_cars();
        db.init(|path| match path {
            "tables\\carindex.def" => Ok(Some(serialize_cars(&cars))),
            _ => Ok(None),
        })
        .unwrap();

        let mut list = vec![999];
        // GetCarsByClass includes index 0 and clears list first.
        assert_eq!(db.get_cars_by_class(0x0002, &mut list, None), 2);
        assert_eq!(list, vec![1, 3]);
        assert_eq!(db.get_cars_by_class(0x0001, &mut list, None), 1);
        assert_eq!(list, vec![0]);

        let mut enabled = EnabledCars::default();
        enabled.enable_car(1, Some(0));
        enabled.enable_car(2, Some(2));
        assert!(enabled.have_car(1, false));
        assert!(enabled.have_car(1, true));
        assert!(!enabled.have_car(0x0001_0001, true));
        assert!(enabled.have_car(0x0002_0002, true));
        assert!(!enabled.have_car(0x0003_0002, true));
        assert!(!enabled.have_car(500, false));

        assert_eq!(db.get_cars_by_class(0x0002, &mut list, Some(&enabled)), 1);
        assert_eq!(list, vec![1]);

        // GetCarsByManufacturer shifts 1 << manufacturer (wrapping at 32).
        assert_eq!(db.get_cars_by_manufacturer(1, &mut list, None), 2);
        assert_eq!(list, vec![1, 3]);
        assert_eq!(db.get_cars_by_manufacturer(1, &mut list, Some(&enabled)), 1);
        assert_eq!(list, vec![1]);
        assert_eq!(db.get_cars_by_manufacturer(0, &mut list, None), 1);
        assert_eq!(list, vec![0]);
        assert_eq!(db.get_cars_by_manufacturer(32, &mut list, None), 1);
        assert_eq!(list, vec![0]);

        // GetCarsByCarcyclopediaMask clears list and returns 0 when details unloaded.
        assert_eq!(db.get_cars_by_carcyclopedia_mask(0xffff, &mut list), 0);
        assert!(list.is_empty());

        let details = [
            CarDetailsRecord {
                car: cars[0],
                carcyclopedia_mask: 0x01,
                ..Default::default()
            },
            CarDetailsRecord {
                car: cars[1],
                carcyclopedia_mask: 0x04,
                ..Default::default()
            },
            CarDetailsRecord {
                car: cars[2],
                carcyclopedia_mask: 0x05,
                ..Default::default()
            },
        ];
        db.load_details(|_| Ok(Some(serialize_details(&details))))
            .unwrap();
        assert_eq!(db.get_cars_by_carcyclopedia_mask(0x01, &mut list), 2);
        assert_eq!(list, vec![0, 2]);
        assert_eq!(db.get_cars_by_carcyclopedia_mask(0x04, &mut list), 2);
        assert_eq!(list, vec![1, 2]);
    }

    #[test]
    fn enable_flags_car_class_steal_time_and_player_civil_mask_match_native() {
        let mut db = CarDatabase::new();
        let cars = sample_cars();
        let players = player_table(&[(b"civil00.i3d", 0x0003), (b"mafia01.i3d", 0x0010)]);
        db.init(|path| match path {
            "tables\\carindex.def" => Ok(Some(serialize_cars(&cars))),
            "tables\\playerindex.def" => Ok(Some(players.clone())),
            _ => Ok(None),
        })
        .unwrap();

        // IsEnabledForRace (+0x84)
        assert!(db.is_enabled_for_race(1, 0x0002));
        assert!(!db.is_enabled_for_race(1, 0x0004));
        assert!(db.is_enabled_for_race(0x0200_0003, 0x0008));
        assert!(!db.is_enabled_for_race(4, 0xffff));

        // IsEnabledForChampionship (+0x88)
        assert!(db.is_enabled_for_championship(1, 0x0004));
        assert!(!db.is_enabled_for_championship(1, 0x0001));
        assert!(!db.is_enabled_for_championship(4, 0xffff));

        // IsEnabledForFreeride (+0xa0)
        assert!(db.is_enabled_for_freeride(1, 0x0004));
        assert!(!db.is_enabled_for_freeride(1, 0x0008));
        assert!(db.is_enabled_for_freeride(0x0100_0003, 0x0020));
        assert!(!db.is_enabled_for_freeride(4, 0xffff));

        // GetCarClass (+0x88)
        assert_eq!(db.get_car_class(0), 0x0001);
        assert_eq!(db.get_car_class(0x0300_0001), 0x0006);
        assert_eq!(db.get_car_class(4), 0);

        // GetStealTime (+0x90, skips index 0, default 15000)
        assert_eq!(db.get_steal_time(b"sentinel"), STEAL_TIME_DEFAULT);
        assert_eq!(db.get_steal_time(b"FORDTTUD"), 5500);
        assert_eq!(db.get_steal_time(b"schubert\0tail"), 7250);
        assert_eq!(db.get_steal_time(b"unknown"), STEAL_TIME_DEFAULT);

        // GetPlayerCivilMaskByModel (includes index 0, ASCII case-insensitive)
        assert_eq!(db.get_player_civil_mask_by_model(b"CIVIL00.I3D"), 0x0003);
        assert_eq!(db.get_player_civil_mask_by_model(b"mafia01.i3d"), 0x0010);
        assert_eq!(db.get_player_civil_mask_by_model(b"missing.i3d"), 0);
    }
}
