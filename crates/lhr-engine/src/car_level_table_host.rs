//! Reusable host adapter for `C_car::LoadLevelTables` (GAME `0x41e270`,
//! `tables\vehicles.bin`) over `&lhr_assets::Installation` and any
//! [`VehicleInitBackend`].
//!
//! Avoids duplicating `vehicles.bin` parsing or DTA file-handle state in
//! `MissionLoadSession` by routing the reconstructed `car_game_init_support`
//! `0x41e270` worker directly to the installation's loose/DTA file owner.

use crate::vehicle_init::{
    car_game_init_support, CarGameInitBackend, CarGameInitEffect, CarGameInitSupportBackend,
    CarGameInitSupportEffect, VehicleComponentTailMemory, VehicleInitBackend,
    VehicleInitEnumeration, VehicleInitFrameVector, VehicleInitQuery, VehicleInitUnavailable,
    VehicleUninitializedStorage,
};
use std::collections::BTreeMap;

/// Native read-only string literal address for `"tables\\vehicles.bin\0"` in
/// `Game.exe` (`0x63236c`, pushed at `0x41e2b8` by `C_car::LoadLevelTables`).
pub const LEVEL_TABLE_PATH_ADDRESS: u32 = 0x63236c;
/// Native NUL-terminated path literal passed to `dtaOpen` by `LoadLevelTables`.
pub const LEVEL_TABLE_PATH_LITERAL: &[u8] = b"tables\\vehicles.bin\0";
/// `sizeof(S_CARINIT_CAR)` (`0x113c` bytes per tuning-level record).
pub const LEVEL_TABLE_RECORD_BYTES: u32 = 0x113c;

struct LevelTableHandle {
    bytes: Vec<u8>,
    position: u64,
}

/// Outcome of invoking `C_car::LoadLevelTables` (`0x41e270`) through
/// [`InstallationLevelTableHost`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LevelTableLoadSummary {
    /// Original `bool` return byte from `C_car::LoadLevelTables`.
    /// `true` means `tables\vehicles.bin` opened with header version `1` and
    /// parsed to completion (even when `records == 0`).
    pub loaded: bool,
    /// Number of `S_CARINIT_CAR` (`0x113c`-byte) tuning records stored in
    /// `C_car::v_levels` (`car + 0x21b4..+0x21b8`).
    pub records: usize,
}

/// Host error returned by [`InstallationLevelTableHost`] when a memory,
/// installation, handle, or unsupported-effect boundary fails.
#[derive(Debug)]
pub enum LevelTableHostError<E> {
    Backend(E),
    Asset(String),
    InvalidPath,
    OpenFlags(u32),
    Handle(u32),
    HandleCapacity,
    UnsupportedEffect(CarGameInitSupportEffect),
    UnsupportedGameInitEffect(CarGameInitEffect),
}

impl<E: From<VehicleUninitializedStorage>> From<VehicleUninitializedStorage>
    for LevelTableHostError<E>
{
    fn from(error: VehicleUninitializedStorage) -> Self {
        Self::Backend(E::from(error))
    }
}

impl<E: std::fmt::Debug> std::fmt::Display for LevelTableHostError<E> {
    fn fmt(&self, output: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Backend(error) => write!(output, "level table backend: {error:?}"),
            Self::Asset(error) => write!(output, "level table original asset: {error}"),
            Self::InvalidPath => output.write_str("level table original path unavailable"),
            Self::OpenFlags(flags) => {
                write!(output, "level table file flags unavailable: {flags:#x}")
            }
            Self::Handle(handle) => {
                write!(output, "level table file handle unavailable: {handle:#x}")
            }
            Self::HandleCapacity => output.write_str("level table host handle capacity exhausted"),
            Self::UnsupportedEffect(effect) => {
                write!(output, "level table unsupported support effect: {effect:?}")
            }
            Self::UnsupportedGameInitEffect(effect) => {
                write!(
                    output,
                    "level table unsupported GameInit effect: {effect:?}"
                )
            }
        }
    }
}

/// Reusable `CarGameInitSupportBackend` host that services `LoadLevelTables`'
/// original DTA open/read/seek/close operations against an
/// `&lhr_assets::Installation` while delegating memory/allocation to `inner`.
pub struct InstallationLevelTableHost<'a, B> {
    inner: &'a mut B,
    installation: &'a lhr_assets::Installation,
    handles: BTreeMap<u32, LevelTableHandle>,
    next_handle: u32,
}

impl<'a, B> InstallationLevelTableHost<'a, B> {
    pub fn new(inner: &'a mut B, installation: &'a lhr_assets::Installation) -> Self {
        Self {
            inner,
            installation,
            handles: BTreeMap::new(),
            next_handle: 0,
        }
    }

    pub fn open_handles(&self) -> usize {
        self.handles.len()
    }

    /// Drops any retained host file buffers after an interrupted call.
    pub fn release_host_handles(&mut self) {
        self.handles.clear();
    }
}

impl<B: VehicleInitBackend> InstallationLevelTableHost<'_, B>
where
    B::Error: std::fmt::Debug,
{
    /// Runs `C_car::LoadLevelTables` (GAME `0x41e270`) over `car` using `memory`
    /// and post-prologue `stack`.
    ///
    /// `stack` must address writable initialized backing storage covering
    /// `[stack - 0x14, stack + 0x22b0)` and address `0x6d87c4` must hold `0`
    /// (C locale).
    pub fn load_level_tables(
        &mut self,
        mut memory: VehicleComponentTailMemory<'_>,
        car: u32,
        stack: u32,
    ) -> Result<LevelTableLoadSummary, String> {
        let result = car_game_init_support(self, memory.reborrow(), car, stack, 0x41e270, 0)
            .map_err(|failure| format!("C_car::LoadLevelTables (0x41e270): {failure:?}"))?;
        let begin = memory
            .read_word_with_backend(self, car.wrapping_add(0x21b4))
            .map_err(|error| format!("C_car::LoadLevelTables begin: {error}"))?;
        let end = memory
            .read_word_with_backend(self, car.wrapping_add(0x21b8))
            .map_err(|error| format!("C_car::LoadLevelTables end: {error}"))?;
        let bytes = end
            .checked_sub(begin)
            .filter(|n| n.is_multiple_of(LEVEL_TABLE_RECORD_BYTES))
            .ok_or("C_car::LoadLevelTables produced an invalid v_levels extent")?;
        if self.open_handles() != 0 {
            return Err("C_car::LoadLevelTables retained an open file handle".into());
        }
        Ok(LevelTableLoadSummary {
            loaded: result as u8 != 0,
            records: bytes as usize / LEVEL_TABLE_RECORD_BYTES as usize,
        })
    }
}

fn map_init_error<E>(
    error: VehicleInitUnavailable<E>,
) -> VehicleInitUnavailable<LevelTableHostError<E>> {
    match error {
        VehicleInitUnavailable::Storage(address) => VehicleInitUnavailable::Storage(address),
        VehicleInitUnavailable::Effect(error) => {
            VehicleInitUnavailable::Effect(LevelTableHostError::Backend(error))
        }
        VehicleInitUnavailable::AlreadyStarted => VehicleInitUnavailable::AlreadyStarted,
        VehicleInitUnavailable::ProjectionBackendUnavailable => {
            VehicleInitUnavailable::ProjectionBackendUnavailable
        }
    }
}

impl<B: VehicleInitBackend> VehicleInitBackend for InstallationLevelTableHost<'_, B> {
    type Error = LevelTableHostError<B::Error>;

    fn read_byte(&mut self, address: u32) -> Result<u8, Self::Error> {
        if let Some(index) = address.checked_sub(LEVEL_TABLE_PATH_ADDRESS) {
            if let Some(&byte) = LEVEL_TABLE_PATH_LITERAL.get(index as usize) {
                return Ok(byte);
            }
        }
        self.inner
            .read_byte(address)
            .map_err(LevelTableHostError::Backend)
    }

    fn read_word(&mut self, address: u32) -> Result<u32, Self::Error> {
        self.inner
            .read_word(address)
            .map_err(LevelTableHostError::Backend)
    }

    fn write_byte(&mut self, address: u32, value: u8) -> Result<(), Self::Error> {
        self.inner
            .write_byte(address, value)
            .map_err(LevelTableHostError::Backend)
    }

    fn write_word(&mut self, address: u32, value: u32) -> Result<(), Self::Error> {
        self.inner
            .write_word(address, value)
            .map_err(LevelTableHostError::Backend)
    }

    fn free(&mut self, allocation: u32) -> Result<(), Self::Error> {
        self.inner
            .free(allocation)
            .map_err(LevelTableHostError::Backend)
    }

    fn allocate(&mut self, bytes: u32) -> Result<u32, Self::Error> {
        self.inner
            .allocate(bytes)
            .map_err(LevelTableHostError::Backend)
    }

    fn allocate_projected(
        &mut self,
        memory: &mut VehicleComponentTailMemory<'_>,
        bytes: u32,
    ) -> Result<u32, Self::Error> {
        self.inner
            .allocate_projected(memory, bytes)
            .map_err(LevelTableHostError::Backend)
    }

    fn free_projected(
        &mut self,
        memory: &mut VehicleComponentTailMemory<'_>,
        allocation: u32,
    ) -> Result<(), Self::Error> {
        self.inner
            .free_projected(memory, allocation)
            .map_err(LevelTableHostError::Backend)
    }

    fn collect_frame(
        &mut self,
        vector: &mut VehicleInitFrameVector,
        frame: u32,
    ) -> Result<(), Self::Error> {
        self.inner
            .collect_frame(vector, frame)
            .map_err(LevelTableHostError::Backend)
    }

    fn collect_frame_projected(
        &mut self,
        memory: VehicleComponentTailMemory<'_>,
        header: u32,
        frame: u32,
    ) -> Result<u32, VehicleInitUnavailable<Self::Error>> {
        self.inner
            .collect_frame_projected(memory, header, frame)
            .map_err(map_init_error)
    }

    fn enumerate(
        &mut self,
        model: u32,
        query: VehicleInitQuery,
        target: &mut VehicleInitEnumeration<'_>,
    ) -> Result<(), VehicleInitUnavailable<Self::Error>> {
        self.inner
            .enumerate(model, query, target)
            .map_err(map_init_error)
    }
}

impl<B: VehicleInitBackend> CarGameInitBackend for InstallationLevelTableHost<'_, B> {
    fn game_init_effect(
        &mut self,
        _memory: VehicleComponentTailMemory<'_>,
        effect: CarGameInitEffect,
    ) -> Result<u32, Self::Error> {
        Err(LevelTableHostError::UnsupportedGameInitEffect(effect))
    }
}

impl<B: VehicleInitBackend> CarGameInitSupportBackend for InstallationLevelTableHost<'_, B> {
    fn car_game_init_support_effect(
        &mut self,
        mut memory: VehicleComponentTailMemory<'_>,
        effect: CarGameInitSupportEffect,
    ) -> Result<u32, Self::Error> {
        match effect {
            CarGameInitSupportEffect::OpenLevelTable { path, flags } => {
                if flags != 0 {
                    return Err(LevelTableHostError::OpenFlags(flags));
                }
                let mut name = Vec::new();
                for i in 0..32768u32 {
                    let byte = memory.read_byte_with_backend(self, path.wrapping_add(i))?;
                    if byte == 0 {
                        break;
                    }
                    if !byte.is_ascii() {
                        return Err(LevelTableHostError::InvalidPath);
                    }
                    name.push(byte);
                    if i == 32767 {
                        return Err(LevelTableHostError::InvalidPath);
                    }
                }
                let name =
                    std::str::from_utf8(&name).map_err(|_| LevelTableHostError::InvalidPath)?;
                let bytes = match self.installation.read_original_path(name) {
                    Ok(bytes) => bytes,
                    Err(error) if error.0 == "original asset unavailable" => return Ok(u32::MAX),
                    Err(error) => return Err(LevelTableHostError::Asset(error.0)),
                };
                let handle = self
                    .next_handle
                    .checked_add(1)
                    .filter(|&handle| handle != u32::MAX)
                    .ok_or(LevelTableHostError::HandleCapacity)?;
                self.next_handle = handle;
                self.handles
                    .insert(handle, LevelTableHandle { bytes, position: 0 });
                Ok(handle)
            }
            CarGameInitSupportEffect::ReadLevelTable {
                handle,
                target,
                bytes,
            } => {
                let file = self
                    .handles
                    .get(&handle)
                    .ok_or(LevelTableHostError::Handle(handle))?;
                let remaining = (file.bytes.len() as u64).saturating_sub(file.position);
                let count = u64::from(bytes).min(remaining) as u32;
                for offset in 0..count {
                    let file = self.handles.get(&handle).unwrap();
                    let byte = file.bytes[file.position as usize];
                    memory.write_byte_with_backend(self, target.wrapping_add(offset), byte)?;
                    self.handles.get_mut(&handle).unwrap().position += 1;
                }
                Ok(count)
            }
            CarGameInitSupportEffect::SeekLevelTable {
                handle,
                offset,
                origin,
            } => {
                let file = self
                    .handles
                    .get_mut(&handle)
                    .ok_or(LevelTableHostError::Handle(handle))?;
                let base = match origin {
                    0 => 0i64,
                    1 => i64::try_from(file.position)
                        .map_err(|_| LevelTableHostError::Handle(handle))?,
                    2 => file.bytes.len() as i64,
                    _ => return Ok(u32::MAX),
                };
                let Some(position) = base
                    .checked_add(i64::from(offset as i32))
                    .filter(|&position| position >= 0)
                else {
                    return Ok(u32::MAX);
                };
                file.position = position as u64;
                Ok(0)
            }
            CarGameInitSupportEffect::CloseLevelTable { handle } => {
                self.handles
                    .remove(&handle)
                    .ok_or(LevelTableHostError::Handle(handle))?;
                Ok(0)
            }
            other => Err(LevelTableHostError::UnsupportedEffect(other)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicle_frame_backend::VehicleFrameMemory;
    use crate::vehicle_init::{
        CarInitRegisters, CarInitScratch, VehicleComponentTailScratch, VehicleInitState,
        CAR_INIT_STACK_BYTES, VEHICLE_INIT_STACK_BYTES,
    };

    const TEST_CAR: u32 = 0x10000;
    const TEST_STACK: u32 = 0x0080_4000;

    struct TempDir(std::path::PathBuf);
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn temp_installation(vehicles_bin: Option<&[u8]>) -> (TempDir, lhr_assets::Installation) {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "lhr-level-table-host-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        if let Some(bytes) = vehicles_bin {
            std::fs::create_dir(path.join("tables")).unwrap();
            std::fs::write(path.join("tables/vehicles.bin"), bytes).unwrap();
        }
        let installation = lhr_assets::Installation::open(&path).unwrap();
        (TempDir(path), installation)
    }

    fn make_car_and_memory(
        model_name: &[u8],
    ) -> (
        VehicleInitState,
        VehicleComponentTailScratch,
        VehicleFrameMemory,
    ) {
        let mut car_bytes = vec![0u8; 0x221c];
        car_bytes[0x218c..0x218c + model_name.len()].copy_from_slice(model_name);
        // Set valid positive mass at car + 0x664 (vehicle + 0x5f4) for packed conversion.
        car_bytes[0x664..0x668].copy_from_slice(&1200.0_f32.to_le_bytes());
        let car = VehicleInitState::from_car_bytes(
            TEST_CAR,
            car_bytes,
            CarInitScratch {
                address: 0x0082_0000,
                bytes: [0; CAR_INIT_STACK_BYTES],
            },
            CarInitRegisters {
                saved_base: 0,
                saved_frame: 0,
                saved_source: 0,
                saved_dest: 0,
            },
        )
        .unwrap();
        let scratch = VehicleComponentTailScratch {
            address: 0x0083_0000,
            bytes: [0; VEHICLE_INIT_STACK_BYTES],
        };
        let mut memory = VehicleFrameMemory::default();
        // C locale at 0x6d87c4 == 0, plus initialized stack backing [TEST_STACK - 0x100, TEST_STACK + 0x2400).
        memory.map_bytes(0x6d87c4, &0u32.to_le_bytes()).unwrap();
        memory
            .map_bytes(TEST_STACK - 0x100, &[0u8; 0x2500])
            .unwrap();
        (car, scratch, memory)
    }

    fn build_vehicles_bin(entries: &[(&[u8], &[Vec<u8>])]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
        for (name, levels) in entries {
            let mut payload = Vec::new();
            let mut fixed_name = [0u8; 0x20];
            fixed_name[..name.len()].copy_from_slice(name);
            payload.extend_from_slice(&fixed_name);
            payload.extend_from_slice(&(levels.len() as u32).to_le_bytes());
            for packed in *levels {
                payload.extend_from_slice(&(packed.len() as u32).to_le_bytes());
                payload.extend_from_slice(packed);
            }
            out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            out.extend_from_slice(&payload);
        }
        out
    }

    #[test]
    fn missing_or_wrong_version_vehicles_bin_returns_not_loaded_with_zero_handles() {
        // Missing tables\vehicles.bin -> dtaOpen returns u32::MAX, LoadLevelTables returns 0.
        let (_dir, installation) = temp_installation(None);
        let (mut car, mut scratch, mut memory) = make_car_and_memory(b"FORDTTUD");
        let mut host = InstallationLevelTableHost::new(&mut memory, &installation);
        let summary = host
            .load_level_tables(
                car.car_live_memory(&mut scratch).unwrap(),
                TEST_CAR,
                TEST_STACK,
            )
            .unwrap();
        assert_eq!(
            summary,
            LevelTableLoadSummary {
                loaded: false,
                records: 0,
            }
        );
        assert_eq!(host.open_handles(), 0);
        assert_eq!(memory.allocations().count(), 0);

        // Wrong header version (2 != 1) closes the handle and returns loaded=false.
        let (_dir, installation) = temp_installation(Some(&2u32.to_le_bytes()));
        let (mut car, mut scratch, mut memory) = make_car_and_memory(b"FORDTTUD");
        let mut host = InstallationLevelTableHost::new(&mut memory, &installation);
        let summary = host
            .load_level_tables(
                car.car_live_memory(&mut scratch).unwrap(),
                TEST_CAR,
                TEST_STACK,
            )
            .unwrap();
        assert_eq!(
            summary,
            LevelTableLoadSummary {
                loaded: false,
                records: 0,
            }
        );
        assert_eq!(host.open_handles(), 0);
        assert_eq!(memory.allocations().count(), 0);
    }

    #[test]
    fn load_level_tables_skips_unmatched_entries_and_populates_v_levels_vector() {
        let mut packed = vec![0u8; 4385];
        // Write a distinctive mass float (1450.0) at offset 0 of STCars so we can verify conversion.
        packed[0..4].copy_from_slice(&1450.0_f32.to_le_bytes());
        let table = build_vehicles_bin(&[
            (b"othercar", &[vec![0u8; 64]]),
            (b"fordttud", &[packed.clone(), packed]),
        ]);
        let (_dir, installation) = temp_installation(Some(&table));
        let (mut car, mut scratch, mut memory) = make_car_and_memory(b"FORDTTUD");
        let mut host = InstallationLevelTableHost::new(&mut memory, &installation);
        let summary = host
            .load_level_tables(
                car.car_live_memory(&mut scratch).unwrap(),
                TEST_CAR,
                TEST_STACK,
            )
            .unwrap();
        assert_eq!(
            summary,
            LevelTableLoadSummary {
                loaded: true,
                records: 2,
            }
        );
        assert_eq!(host.open_handles(), 0);

        let bytes = car.car_bytes().unwrap();
        let begin = u32::from_le_bytes(bytes[0x21b4..0x21b8].try_into().unwrap());
        let end = u32::from_le_bytes(bytes[0x21b8..0x21bc].try_into().unwrap());
        assert_ne!(begin, 0);
        assert_eq!(end - begin, 2 * LEVEL_TABLE_RECORD_BYTES);
        // Temporary packed buffers were freed; only the v_levels vector block remains live.
        assert_eq!(memory.allocations().count(), 1);
        assert_eq!(
            VehicleInitBackend::read_word(&mut memory, begin).unwrap(),
            1450.0_f32.to_bits()
        );
        assert_eq!(
            VehicleInitBackend::read_word(&mut memory, begin + LEVEL_TABLE_RECORD_BYTES).unwrap(),
            1450.0_f32.to_bits()
        );
    }

    #[test]
    fn handle_operations_enforce_flags_bounds_and_independent_cursors() {
        let (_dir, installation) = temp_installation(Some(b"01234567"));
        let (mut car, mut scratch, mut memory) = make_car_and_memory(b"TEST");
        memory.map_bytes(0x600000, &[0xaa; 8]).unwrap();
        let mut host = InstallationLevelTableHost::new(&mut memory, &installation);
        let mut view = car.car_live_memory(&mut scratch).unwrap();

        // Non-zero flags are rejected.
        assert!(matches!(
            host.car_game_init_support_effect(
                view.reborrow(),
                CarGameInitSupportEffect::OpenLevelTable {
                    path: LEVEL_TABLE_PATH_ADDRESS,
                    flags: 1,
                },
            ),
            Err(LevelTableHostError::OpenFlags(1))
        ));

        let h1 = host
            .car_game_init_support_effect(
                view.reborrow(),
                CarGameInitSupportEffect::OpenLevelTable {
                    path: LEVEL_TABLE_PATH_ADDRESS,
                    flags: 0,
                },
            )
            .unwrap();
        let h2 = host
            .car_game_init_support_effect(
                view.reborrow(),
                CarGameInitSupportEffect::OpenLevelTable {
                    path: LEVEL_TABLE_PATH_ADDRESS,
                    flags: 0,
                },
            )
            .unwrap();
        assert_ne!(h1, h2);
        assert_eq!(host.open_handles(), 2);

        // Seek h1 from END by -2 -> position 6; invalid origin returns u32::MAX.
        assert_eq!(
            host.car_game_init_support_effect(
                view.reborrow(),
                CarGameInitSupportEffect::SeekLevelTable {
                    handle: h1,
                    offset: (-2i32) as u32,
                    origin: 2,
                },
            )
            .unwrap(),
            0
        );
        assert_eq!(
            host.car_game_init_support_effect(
                view.reborrow(),
                CarGameInitSupportEffect::SeekLevelTable {
                    handle: h1,
                    offset: 0,
                    origin: 99,
                },
            )
            .unwrap(),
            u32::MAX
        );
        // Short read on h1 reads 2 bytes ("67"), leaving remaining bytes untouched.
        assert_eq!(
            host.car_game_init_support_effect(
                view.reborrow(),
                CarGameInitSupportEffect::ReadLevelTable {
                    handle: h1,
                    target: 0x600000,
                    bytes: 4,
                },
            )
            .unwrap(),
            2
        );
        assert_eq!(
            host.car_game_init_support_effect(
                view.reborrow(),
                CarGameInitSupportEffect::ReadLevelTable {
                    handle: h2,
                    target: 0x600004,
                    bytes: 3,
                },
            )
            .unwrap(),
            3
        );
        assert_eq!(
            host.read_word(0x600000).unwrap(),
            u32::from_le_bytes([b'6', b'7', 0xaa, 0xaa])
        );
        assert_eq!(
            host.read_word(0x600004).unwrap(),
            u32::from_le_bytes([b'0', b'1', b'2', 0xaa])
        );

        host.car_game_init_support_effect(
            view.reborrow(),
            CarGameInitSupportEffect::CloseLevelTable { handle: h1 },
        )
        .unwrap();
        assert_eq!(host.open_handles(), 1);
        assert!(matches!(
            host.car_game_init_support_effect(
                view.reborrow(),
                CarGameInitSupportEffect::CloseLevelTable { handle: h1 },
            ),
            Err(LevelTableHostError::Handle(h)) if h == h1
        ));
        host.release_host_handles();
        assert_eq!(host.open_handles(), 0);
    }
}
