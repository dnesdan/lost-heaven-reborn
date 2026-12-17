//! Owned PC car/player index file storage and the car-model lookup contract.
//! Table intake is a one-shot host read adapter, not a reconstruction of
//! G_CarDatabase::Init's dta handle, allocation and short-read fault behavior.
//! GAME SHA-256 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27:
//! GetCarModel RVA 0x20a6a0, REA ev_db6ce3f1a46c909e35446fc8fde7199c430dde2bf9942088caa9f158c85d9882;
//! Init RVA 0x20a350, REA ev_3c75140c2868961462f5e5b7cb3fe63de1ce7d48c96c1f1d67c553a8a00ea9f4.
#![forbid(unsafe_code)]

pub const CAR_INDEX_RECORD_BYTES: usize = 0xa8;
pub const PLAYER_INDEX_RECORD_BYTES: usize = 0x24;
pub const CAR_DETAILS_RECORD_BYTES: usize = 0xcc;
pub const CAR_DETAILS_PATH: &str = "tables\\carcyclopedia.def";

fn c_str_prefix(bytes: &[u8]) -> &[u8] {
    let end = bytes
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(bytes.len());
    &bytes[..end]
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
#[derive(Debug, Default)]
pub struct CarDatabase {
    cars: Option<Box<[u8]>>,
    players: Option<Box<[u8]>>,
    details: Option<Box<[u8]>>,
    details_ref: i32,
    intake: IndexIntake,
}

impl CarDatabase {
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

    pub fn index_storage_bytes(&self) -> usize {
        self.cars.as_ref().map_or(0, |bytes| bytes.len())
            + self.players.as_ref().map_or(0, |bytes| bytes.len())
    }

    /// Read complete files through the installation's existing loose/DTA owner.
    /// A source error retains the completed table prefix and forbids replay.
    /// Missing files leave the corresponding storage untouched. No native
    /// dtaRead result, exception, uninitialized bytes or allocator is invented.
    pub fn read_index_tables(
        &mut self,
        mut read: impl FnMut(&str) -> Result<Option<Vec<u8>>, String>,
    ) -> Result<(), CarDatabaseError> {
        if self.intake != IndexIntake::NotStarted {
            return Err(CarDatabaseError::IntakeAlreadyEntered);
        }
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
        let index = car & 0xffff;
        if index >= self.car_count() {
            return Ok(false);
        }
        let source = &self.cars.as_ref().unwrap()[index as usize * CAR_INDEX_RECORD_BYTES..];
        let length = source
            .iter()
            .position(|byte| *byte == 0)
            .ok_or(CarDatabaseError::UnterminatedCarId)?;
        let suffix = format!("{:02}.i3d", (car >> 24) + if second { 10 } else { 0 });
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

    /// `G_CarDatabase::LoadDetails`, GAME `0x60af70` (mafia-re c894500
    /// `game/ui/g_loadsave.cpp:2553-2570`).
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

    /// `G_CarDatabase::UnloadDetails`, GAME `0x60b000` (mafia-re c894500
    /// `game/ui/g_loadsave.cpp:2573-2582`).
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

    /// `G_CarDatabase::GetIdxByModel`, GAME `0x60a800` (mafia-re c894500
    /// `game/ui/g_loadsave.cpp:2316-2324`).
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
            let start = index as usize * CAR_INDEX_RECORD_BYTES;
            if c_str_prefix(&cars[start..]).eq_ignore_ascii_case(needle) {
                return index;
            }
        }
        0
    }

    /// `G_CarDatabase::GetIDByModel`, GAME `0x60a7e0` (mafia-re c894500
    /// `game/ui/g_loadsave.cpp:2309-2312`).
    ///
    /// Packs `(get_idx_by_model(model) & 0xffff) | (color << 24)`. `level` is
    /// ignored, matching the PC binary.
    pub fn get_id_by_model(&self, model: &[u8], _level: u32, color: u32) -> u32 {
        (self.get_idx_by_model(model) & 0xffff) | (color << 24)
    }

    /// `G_CarDatabase::GetCarMaxColor`, GAME `0x60a660` (mafia-re c894500
    /// `game/ui/g_loadsave.cpp:2248-2254`).
    ///
    /// Returns `details[car & 0xffff].num_colors - 1` when `index < car_count()`,
    /// `details` is loaded and covers `+0xa8..+0xac`, and `num_colors != 0`;
    /// otherwise returns `0`.
    pub fn get_car_max_color(&self, car: u32) -> u32 {
        let index = car & 0xffff;
        if index >= self.car_count() {
            return 0;
        }
        let Some(details) = self.details.as_deref() else {
            return 0;
        };
        let offset = index as usize * CAR_DETAILS_RECORD_BYTES + 0xa8;
        let Some(word) = details.get(offset..offset + 4) else {
            return 0;
        };
        let num_colors = u32::from_le_bytes(word.try_into().unwrap());
        if num_colors == 0 {
            0
        } else {
            num_colors - 1
        }
    }

    /// `G_CarDatabase::GetShadowByModel`, GAME `0x60aa20` (mafia-re c894500
    /// `game/ui/g_loadsave.cpp:2400-2420`).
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
            let start = index as usize * CAR_INDEX_RECORD_BYTES;
            if c_str_prefix(&cars[start..]).eq_ignore_ascii_case(needle) {
                return Some(c_str_prefix(&cars[start + 0x40..]));
            }
        }
        None
    }

    /// `G_CarDatabase::GetCivilMaskByModel`, GAME `0x60aad0` (mafia-re c894500
    /// `game/ui/g_loadsave.cpp:2424-2432`).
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
            let start = index as usize * CAR_INDEX_RECORD_BYTES;
            if c_str_prefix(&cars[start..]).eq_ignore_ascii_case(needle) {
                return u32::from_le_bytes(cars[start + 0x98..start + 0x9c].try_into().unwrap());
            }
        }
        0
    }

    /// `G_CarDatabase::GetPlayersByCivilMask`, GAME `0x60aef0` (mafia-re c894500
    /// `game/ui/g_loadsave.cpp:2541-2550`).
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
            let start = index as usize * PLAYER_INDEX_RECORD_BYTES;
            let flags = u32::from_le_bytes(players[start + 0x20..start + 0x24].try_into().unwrap());
            if flags & mask != 0 {
                list.push(c_str_prefix(&players[start..start + 0x20]));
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
}
