//! Source-backed sounds.dat v2 intake and ConstructSound (GAME 0x55f820).
//! Numeric material and actor sound IDs select real table rows; they are never
//! interpreted as pointers.
//!
//! Game.exe 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27:
//! - `C_sound_table::Load` GAME 0x55f390 (RVA 0x15f390), called at process
//!   start (0x5bfd4b, right after `InitAnimIndex` at 0x5bfd3c) with
//!   STRING GAME 0x637bc8 `"tables\\sounds.dat"`;
//! - `C_sound_table::ConstructSound` GAME 0x55f820 (RVA 0x15f820);
//! - `C_sound_table` cleanup GAME 0x55ee00 (RVA 0x15ee00).
use crate::vehicle_init::VehicleInitBackend;

/// Native STRING GAME `0x637bc8` (`tables\sounds.dat`), as an
/// installation-relative path.
pub const SOUND_TABLE_PATH: &str = "tables/sounds.dat";

/// One filename + inclusive weighted threshold entry inside a `sounds.dat` row
/// (row `+0x0c..+0x24` pointers and `+0x24..+0x3c` thresholds).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SoundTableFile {
    pub name: Vec<u8>,
    pub threshold: u32,
}

/// One 36-byte sound parameter variant inside a `sounds.dat` row
/// (`row + 0x40 + variant * 36`). Stored as the raw 36 bytes read from disk so
/// every float bit pattern passes through bit-preserved.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SoundTableSetting {
    pub raw: [u8; 36],
}

impl SoundTableSetting {
    pub fn kind(&self) -> u8 {
        self.raw[0]
    }

    fn word(&self, offset: usize) -> u32 {
        u32::from_le_bytes(self.raw[offset..offset + 4].try_into().unwrap())
    }

    pub fn range_bits(&self) -> [u32; 4] {
        [
            self.word(0x04),
            self.word(0x08),
            self.word(0x0c),
            self.word(0x10),
        ]
    }

    pub fn range(&self) -> [f32; 4] {
        self.range_bits().map(f32::from_bits)
    }

    pub fn cone_bits(&self) -> [u32; 2] {
        [self.word(0x14), self.word(0x18)]
    }

    pub fn cone(&self) -> [f32; 2] {
        self.cone_bits().map(f32::from_bits)
    }

    pub fn volume_bits(&self) -> u32 {
        self.word(0x1c)
    }

    pub fn volume(&self) -> f32 {
        f32::from_bits(self.volume_bits())
    }

    pub fn out_volume_bits(&self) -> u32 {
        self.word(0x20)
    }

    pub fn out_volume(&self) -> f32 {
        f32::from_bits(self.out_volume_bits())
    }
}

/// One `0xd0`-byte row of `C_sound_table` (GAME `0x646f50`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SoundTableRow {
    pub id: u32,
    pub unknown: u32,
    pub enabled: bool,
    pub files: Vec<SoundTableFile>,
    pub settings: Vec<SoundTableSetting>,
}

/// Session-owned backend for typed [`SoundTable::construct_sound`] (GAME
/// `0x55f820`) over the live `RuntimeAudio`, `MissionCaches` (`sound_cache`),
/// and `GameRandomSource` (`holdrand` GAME `0x63a200`).
pub trait SessionSoundConstructBackend {
    type Error;

    /// GAME `0x408450` `rnd(limit)`: draws from the shared Game CRT stream
    /// (`holdrand`, GAME `0x63a200`). Returns `0` when `limit < 1`.
    fn rnd(&mut self, limit: u32) -> Result<u32, Self::Error>;

    /// GAME `0x408d90` `sound_cache.Open(sound, name, 0, NULL, NULL, NULL)`:
    /// returns `true` when the native HRESULT is `0` (`I3D_OK`), `false` on
    /// any non-zero HRESULT (which disables the row in `ConstructSound`).
    fn open_sound(&mut self, name: &[u8]) -> Result<bool, Self::Error>;

    /// `I3D_sound::SetSoundType` (vtable `+0x58`).
    fn set_sound_type(&mut self, sound_type: u32) -> Result<(), Self::Error>;

    /// `I3D_sound::SetRange` (vtable `+0x5c`), bit-exact 4 floats.
    fn set_range(&mut self, range: [f32; 4]) -> Result<(), Self::Error>;

    /// `I3D_sound::SetCone` (vtable `+0x60`), bit-exact 2 floats.
    fn set_cone(&mut self, cone: [f32; 2]) -> Result<(), Self::Error>;

    /// `I3D_sound::SetVolume` (vtable `+0x68`), bit-exact float.
    fn set_volume(&mut self, volume: f32) -> Result<(), Self::Error>;

    /// `I3D_sound::SetOutVol` (vtable `+0x64`), bit-exact float.
    fn set_out_volume(&mut self, out_volume: f32) -> Result<(), Self::Error>;
}

/// Typed session owner for `C_sound_table` (global GAME `0x646f50`), backed by
/// the same `sounds.dat` v2 parser and `ConstructSound` (`0x55f820`) contract
/// as [`load_sound_manager`] / [`construct_sound`].
///
/// Process-start global natively (`0x5bfd4b`); survives mission close and owns
/// no mission allocation.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SoundTable {
    header: [u32; 2],
    rows: Vec<SoundTableRow>,
    loaded: bool,
}

impl SoundTable {
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn is_loaded(&self) -> bool {
        self.loaded
    }

    pub fn header(&self) -> [u32; 2] {
        self.header
    }

    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    pub fn rows(&self) -> &[SoundTableRow] {
        &self.rows
    }

    /// Parse `sounds.dat` v2 bytes (`C_sound_table::Load`, GAME `0x55f390`).
    /// Returns `Ok(false)` without modifying existing rows when the file
    /// version is not `2` (matching `0x55f3be..0x55f3d3`).
    pub fn load_bytes(&mut self, data: &[u8]) -> Result<bool, &'static str> {
        let Some(table) = parse(data)? else {
            return Ok(false);
        };
        self.header = table.header;
        self.rows = table
            .rows
            .into_iter()
            .map(|row| SoundTableRow {
                id: row.id,
                unknown: row.unknown,
                enabled: true,
                files: row
                    .names
                    .into_iter()
                    .map(|(name, threshold)| SoundTableFile { name, threshold })
                    .collect(),
                settings: row
                    .settings
                    .into_iter()
                    .map(|raw| SoundTableSetting { raw })
                    .collect(),
            })
            .collect();
        self.loaded = true;
        Ok(true)
    }

    /// Load `tables\sounds.dat` (`0x5bfd4b` -> `0x55f390`) from an
    /// `Installation`. Absence (`Ok(None)`) matches native `ROpen == -1`
    /// (`0x55f3ab`) and leaves the table empty (`is_loaded() == false`).
    pub fn load_from_installation(installation: &lhr_assets::Installation) -> Result<Self, String> {
        let mut table = Self::empty();
        match installation.read_optional_original_path(SOUND_TABLE_PATH) {
            Ok(None) => Ok(table),
            Ok(Some(bytes)) => {
                table
                    .load_bytes(&bytes)
                    .map_err(|error| format!("C_sound_table::Load (GAME 0x55f390): {error}"))?;
                Ok(table)
            }
            Err(error) => Err(format!(
                "C_sound_table::Load (GAME 0x55f390) source {SOUND_TABLE_PATH}: {error}"
            )),
        }
    }

    /// Read-only reverse ID lookup matching `ConstructSound` (`0x55f85b..0x55f86d`):
    /// returns the last row with `row.id == id`, with no RNG draws or mutations.
    pub fn find_row(&self, id: u32) -> Option<&SoundTableRow> {
        self.rows.iter().rev().find(|row| row.id == id)
    }

    /// GAME `0x55fa10`: re-enables every row (`enabled = true`).
    pub fn reset_enabled(&mut self) {
        for row in self.rows.iter_mut().rev() {
            row.enabled = true;
        }
    }

    /// GAME `0x55f820` (`C_sound_table::ConstructSound`): reverse ID lookup,
    /// early return on disabled/empty row without touching RNG, `rnd(100)`
    /// inclusive weighted file pick, `rnd(variants)` setting pick,
    /// `sound_cache.Open` with load-failure row disable (`enabled = false`),
    /// and settings in exact binary order: `SetSoundType`, `SetRange`,
    /// `SetCone`, `SetVolume`, `SetOutVol`.
    pub fn construct_sound<B: SessionSoundConstructBackend>(
        &mut self,
        id: u32,
        backend: &mut B,
    ) -> Result<bool, IndexedSoundError<B::Error>> {
        let Some(row) = self.rows.iter_mut().rev().find(|row| row.id == id) else {
            return Ok(false);
        };
        if !row.enabled || row.files.is_empty() || row.settings.is_empty() {
            return Ok(false);
        }
        if row.files.len() > 6 || row.settings.len() > 4 {
            return Err(IndexedSoundError::Data("sound row fixed extent"));
        }
        let draw = backend.rnd(100).map_err(IndexedSoundError::Backend)? as i32;
        let mut choice = 0usize;
        while choice < row.files.len() && draw > row.files[choice].threshold as i32 {
            choice += 1;
        }
        if choice == row.files.len() {
            choice -= 1;
        }
        let variant = backend
            .rnd(row.settings.len() as u32)
            .map_err(IndexedSoundError::Backend)? as usize;
        let opened = backend
            .open_sound(&row.files[choice].name)
            .map_err(IndexedSoundError::Backend)?;
        if !opened {
            row.enabled = false;
            return Ok(false);
        }
        let setting = row.settings[variant];
        match setting.kind() {
            0 => backend
                .set_sound_type(3)
                .map_err(IndexedSoundError::Backend)?,
            1 => backend
                .set_sound_type(1)
                .map_err(IndexedSoundError::Backend)?,
            2 => backend
                .set_sound_type(2)
                .map_err(IndexedSoundError::Backend)?,
            3 => return Err(IndexedSoundError::UnsupportedSoundType(3)),
            _ => {}
        }
        backend
            .set_range(setting.range())
            .map_err(IndexedSoundError::Backend)?;
        backend
            .set_cone(setting.cone())
            .map_err(IndexedSoundError::Backend)?;
        backend
            .set_volume(setting.volume())
            .map_err(IndexedSoundError::Backend)?;
        backend
            .set_out_volume(setting.out_volume())
            .map_err(IndexedSoundError::Backend)?;
        Ok(true)
    }
}

pub trait IndexedSoundBackend: VehicleInitBackend {
    fn indexed_sound_table(&mut self) -> Result<Vec<u8>, Self::Error>;
    fn indexed_sound_open(&mut self, sound: u32, name_pointer: u32) -> Result<bool, Self::Error>;
    fn indexed_sound_virtual(
        &mut self,
        sound: u32,
        slot: u32,
        args: &[u32],
    ) -> Result<u32, Self::Error>;
}
#[derive(Debug)]
pub enum IndexedSoundError<E> {
    Backend(E),
    Data(&'static str),
    AllocationFailed,
    UnsupportedSoundType(u8),
}
type Out<B, T> = Result<T, IndexedSoundError<<B as VehicleInitBackend>::Error>>;
fn word<B: VehicleInitBackend>(b: &mut B, a: u32) -> Out<B, u32> {
    b.read_word(a).map_err(IndexedSoundError::Backend)
}
fn put<B: VehicleInitBackend>(b: &mut B, a: u32, x: u32) -> Out<B, ()> {
    b.write_word(a, x).map_err(IndexedSoundError::Backend)
}
fn byte<B: VehicleInitBackend>(b: &mut B, a: u32) -> Out<B, u8> {
    b.read_byte(a).map_err(IndexedSoundError::Backend)
}
fn putb<B: VehicleInitBackend>(b: &mut B, a: u32, x: u8) -> Out<B, ()> {
    b.write_byte(a, x).map_err(IndexedSoundError::Backend)
}
struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}
impl Reader<'_> {
    fn bytes(&mut self, n: usize) -> Result<&[u8], &'static str> {
        let end = self.at.checked_add(n).ok_or("sounds.dat extent")?;
        let out = self.data.get(self.at..end).ok_or("truncated sounds.dat")?;
        self.at = end;
        Ok(out)
    }
    fn word(&mut self) -> Result<u32, &'static str> {
        Ok(u32::from_le_bytes(self.bytes(4)?.try_into().unwrap()))
    }
    fn byte(&mut self) -> Result<u8, &'static str> {
        Ok(self.bytes(1)?[0])
    }
}
struct Row {
    id: u32,
    unknown: u32,
    names: Vec<(Vec<u8>, u32)>,
    settings: Vec<[u8; 36]>,
}
struct Table {
    header: [u32; 2],
    rows: Vec<Row>,
}
fn parse(data: &[u8]) -> Result<Option<Table>, &'static str> {
    let mut r = Reader { data, at: 0 };
    if r.word()? != 2 {
        return Ok(None);
    }
    let header = [r.word()?, r.word()?];
    let ignored = r.word()?;
    let skip = (ignored as usize)
        .checked_mul(36)
        .ok_or("sounds.dat skipped extent")?;
    r.bytes(skip)?;
    let count = r.word()?;
    if count > 65536 {
        return Err("sounds.dat row limit");
    }
    let mut rows = Vec::new();
    for _ in 0..count {
        let description = r.word()?;
        r.bytes(description as usize)?;
        let id = r.word()?;
        let unknown = r.word()?;
        let files = r.byte()?;
        let variants = r.byte()?;
        if files > 6 || variants > 4 {
            return Err("sounds.dat fixed row extent");
        }
        let mut names = Vec::new();
        for _ in 0..files {
            let length = r.word()?;
            if length > 65535 {
                return Err("sounds.dat filename extent");
            }
            let name = r.bytes(length as usize)?.to_vec();
            if !name.is_ascii() || name.contains(&0) {
                return Err("sounds.dat filename domain");
            }
            let threshold = r.word()?;
            names.push((name, threshold));
        }
        let mut settings = Vec::new();
        for _ in 0..variants {
            settings.push(r.bytes(36)?.try_into().unwrap());
        }
        rows.push(Row {
            id,
            unknown,
            names,
            settings,
        });
    }
    Ok(Some(Table { header, rows }))
}
fn rows<B: VehicleInitBackend>(b: &mut B, m: u32) -> Out<B, (u32, u32)> {
    let p = word(b, m + 0x10)?;
    if p == 0 {
        return Ok((0, 0));
    }
    let end = word(b, m + 0x14)?;
    let bytes = end
        .checked_sub(p)
        .filter(|n| n.is_multiple_of(0xd0) && *n <= 65536 * 0xd0)
        .ok_or(IndexedSoundError::Data("sound manager row extent"))?;
    Ok((p, bytes / 0xd0))
}
/// Explicit original startup Load55f390 composition. Empty ConstructSound does
/// not manufacture a load; the standalone caller invokes this once at startup.
pub fn load_sound_manager<B: IndexedSoundBackend>(b: &mut B, manager: u32) -> Out<B, bool> {
    let data = b
        .indexed_sound_table()
        .map_err(IndexedSoundError::Backend)?;
    let Some(table) = parse(&data).map_err(IndexedSoundError::Data)? else {
        return Ok(false);
    };
    cleanup_sound_manager(b, manager)?;
    put(b, manager + 4, table.header[0])?;
    put(b, manager + 8, table.header[1])?;
    if table.rows.is_empty() {
        return Ok(true);
    }
    let allocation = b
        .allocate(table.rows.len() as u32 * 0xd0)
        .map_err(IndexedSoundError::Backend)?;
    if allocation == 0 {
        return Err(IndexedSoundError::AllocationFailed);
    }
    put(b, manager + 0x10, allocation)?;
    put(b, manager + 0x14, allocation)?;
    put(
        b,
        manager + 0x18,
        allocation + table.rows.len() as u32 * 0xd0,
    )?;
    for row in table.rows {
        let target = word(b, manager + 0x14)?;
        for i in 0..0x34 {
            put(b, target + i * 4, 0)?;
        }
        put(b, manager + 0x14, target + 0xd0)?;
        putb(b, target + 0x3e, 1)?;
        put(b, target + 4, row.id)?;
        put(b, target + 8, row.unknown)?;
        putb(b, target + 0x3c, row.names.len() as u8)?;
        putb(b, target + 0x3d, row.settings.len() as u8)?;
        for (i, (name, threshold)) in row.names.into_iter().enumerate() {
            if !name.is_empty() {
                let p = b
                    .allocate(name.len() as u32 + 1)
                    .map_err(IndexedSoundError::Backend)?;
                if p == 0 {
                    return Err(IndexedSoundError::AllocationFailed);
                }
                put(b, target + 0xc + i as u32 * 4, p)?;
                for (j, x) in name.into_iter().chain([0]).enumerate() {
                    putb(b, p + j as u32, x)?;
                }
            }
            put(b, target + 0x24 + i as u32 * 4, threshold)?;
        }
        for (i, setting) in row.settings.into_iter().enumerate() {
            for (j, x) in setting.into_iter().enumerate() {
                putb(b, target + 0x40 + i as u32 * 36 + j as u32, x)?;
            }
        }
    }
    Ok(true)
}
fn random<B: VehicleInitBackend>(b: &mut B, limit: u32) -> Out<B, u32> {
    if limit < 1 {
        return Ok(0);
    }
    let seed = word(b, 0x63a200)?;
    let next = seed.wrapping_mul(214013).wrapping_add(2531011);
    put(b, 0x63a200, next)?;
    Ok(((next >> 16) & 0x7fff) % limit)
}
fn virtual_call<B: IndexedSoundBackend>(
    b: &mut B,
    sound: u32,
    slot: u32,
    args: &[u32],
) -> Out<B, ()> {
    b.indexed_sound_virtual(sound, slot, args)
        .map_err(IndexedSoundError::Backend)?;
    Ok(())
}
/// Original55f820, preserving reverse ID lookup, two reached RNG draws,
/// inclusive weighted thresholds, load-failure row disable and setting order.
pub fn construct_sound<B: IndexedSoundBackend>(
    b: &mut B,
    manager: u32,
    sound: u32,
    id: u32,
) -> Out<B, bool> {
    let (base, count) = rows(b, manager)?;
    for i in (0..count).rev() {
        let row = base + i * 0xd0;
        if word(b, row + 4)? != id {
            continue;
        }
        let files = byte(b, row + 0x3c)?;
        let variants = byte(b, row + 0x3d)?;
        if byte(b, row + 0x3e)? == 0 || files == 0 || variants == 0 {
            return Ok(false);
        }
        if files > 6 || variants > 4 {
            return Err(IndexedSoundError::Data("sound row fixed extent"));
        }
        let draw = random(b, 100)? as i32;
        let mut choice = 0;
        while choice < u32::from(files) && draw > word(b, row + 0x24 + choice * 4)? as i32 {
            choice += 1;
        }
        if choice == u32::from(files) {
            choice -= 1
        }
        let variant = random(b, u32::from(variants))?;
        let p = word(b, row + 0xc + choice * 4)?;
        if !b
            .indexed_sound_open(sound, p)
            .map_err(IndexedSoundError::Backend)?
        {
            putb(b, row + 0x3e, 0)?;
            return Ok(false);
        }
        let config = row + 0x40 + variant * 36;
        let kind = byte(b, config)?;
        match kind {
            0 => virtual_call(b, sound, 0x58, &[3])?,
            1 => virtual_call(b, sound, 0x58, &[1])?,
            2 => virtual_call(b, sound, 0x58, &[2])?,
            3 => return Err(IndexedSoundError::UnsupportedSoundType(3)),
            _ => {}
        }
        let mut range = [0; 4];
        for (i, v) in range.iter_mut().enumerate() {
            *v = word(b, config + 4 + i as u32 * 4)?;
        }
        virtual_call(b, sound, 0x5c, &range)?;
        let cone = [word(b, config + 0x14)?, word(b, config + 0x18)?];
        virtual_call(b, sound, 0x60, &cone)?;
        let volume = word(b, config + 0x1c)?;
        virtual_call(b, sound, 0x68, &[volume])?;
        let out = word(b, config + 0x20)?;
        virtual_call(b, sound, 0x64, &[out])?;
        return Ok(true);
    }
    Ok(false)
}
/// Releases only owned table filename allocations and row storage. The voices
/// constructed from it retain their own existing RuntimeAudio source ownership.
pub fn cleanup_sound_manager<B: VehicleInitBackend>(b: &mut B, manager: u32) -> Out<B, ()> {
    let (base, count) = rows(b, manager)?;
    for i in 0..count {
        let row = base + i * 0xd0;
        let files = byte(b, row + 0x3c)?;
        if files > 6 {
            return Err(IndexedSoundError::Data("sound cleanup filename count"));
        }
        for j in 0..u32::from(files) {
            let p = word(b, row + 0xc + j * 4)?;
            if p != 0 {
                b.free(p).map_err(IndexedSoundError::Backend)?;
                put(b, row + 0xc + j * 4, 0)?;
            }
        }
    }
    if base != 0 {
        b.free(base).map_err(IndexedSoundError::Backend)?;
    }
    for o in [0x10, 0x14, 0x18] {
        put(b, manager + o, 0)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicle_frame_backend::{VehicleFrameMemory, VehicleMemoryError};
    use crate::vehicle_init::{
        VehicleInitEnumeration, VehicleInitFrameVector, VehicleInitQuery, VehicleInitUnavailable,
    };
    struct Owner {
        memory: VehicleFrameMemory,
        table: Vec<u8>,
        opens: Vec<Vec<u8>>,
        calls: Vec<(u32, Vec<u32>)>,
        accept: bool,
    }
    impl Owner {
        fn new(rows: &[(&str, u32)]) -> Self {
            let mut table = Vec::new();
            for x in [2u32, 7, 8, 0, rows.len() as u32] {
                table.extend(x.to_le_bytes());
            }
            for (name, id) in rows {
                table.extend(3u32.to_le_bytes());
                table.extend(b"row");
                table.extend(id.to_le_bytes());
                table.extend(99u32.to_le_bytes());
                table.extend([1, 1]);
                table.extend((name.len() as u32).to_le_bytes());
                table.extend(name.as_bytes());
                table.extend(99u32.to_le_bytes());
                let mut config = [0; 36];
                config[0] = 2;
                for (i, value) in [1f32, 10., 0.5, 0.25, 0.6, 1.2, 0.75, 0.2]
                    .into_iter()
                    .enumerate()
                {
                    config[4 + i * 4..8 + i * 4].copy_from_slice(&value.to_le_bytes());
                }
                table.extend(config);
            }
            let mut memory = VehicleFrameMemory::default();
            memory.map_bytes(0x646f50, &[0; 28]).unwrap();
            memory.map_bytes(0x63a200, &0u32.to_le_bytes()).unwrap();
            Self {
                memory,
                table,
                opens: Vec::new(),
                calls: Vec::new(),
                accept: true,
            }
        }
    }
    impl VehicleInitBackend for Owner {
        type Error = VehicleMemoryError;
        fn read_byte(&mut self, a: u32) -> Result<u8, Self::Error> {
            self.memory.read_byte(a)
        }
        fn read_word(&mut self, a: u32) -> Result<u32, Self::Error> {
            self.memory.read_word(a)
        }
        fn write_byte(&mut self, a: u32, v: u8) -> Result<(), Self::Error> {
            self.memory.write_byte(a, v)
        }
        fn write_word(&mut self, a: u32, v: u32) -> Result<(), Self::Error> {
            self.memory.write_word(a, v)
        }
        fn allocate(&mut self, n: u32) -> Result<u32, Self::Error> {
            self.memory.allocate(n)
        }
        fn free(&mut self, a: u32) -> Result<(), Self::Error> {
            self.memory.free(a)
        }
        fn collect_frame(
            &mut self,
            v: &mut VehicleInitFrameVector,
            f: u32,
        ) -> Result<(), Self::Error> {
            self.memory.collect_frame(v, f)
        }
        fn enumerate(
            &mut self,
            m: u32,
            q: VehicleInitQuery,
            t: &mut VehicleInitEnumeration<'_>,
        ) -> Result<(), VehicleInitUnavailable<Self::Error>> {
            self.memory.enumerate(m, q, t)
        }
    }
    impl IndexedSoundBackend for Owner {
        fn indexed_sound_table(&mut self) -> Result<Vec<u8>, Self::Error> {
            Ok(self.table.clone())
        }
        fn indexed_sound_open(&mut self, _: u32, p: u32) -> Result<bool, Self::Error> {
            let mut name = Vec::new();
            for i in 0..256 {
                let c = self.read_byte(p + i)?;
                if c == 0 {
                    break;
                }
                name.push(c);
            }
            self.opens.push(name);
            Ok(self.accept)
        }
        fn indexed_sound_virtual(&mut self, _: u32, s: u32, a: &[u32]) -> Result<u32, Self::Error> {
            self.calls.push((s, a.to_vec()));
            Ok(0)
        }
    }
    #[test]
    fn indexed_table_owns_names_configures_four_range_floats_and_cleans_up() {
        let mut b = Owner::new(&[("hit.wav", 42)]);
        assert!(!construct_sound(&mut b, 0x646f50, 0x123, 42).unwrap());
        assert!(b.opens.is_empty());
        assert!(load_sound_manager(&mut b, 0x646f50).unwrap());
        assert_eq!(b.read_word(0x646f54).unwrap(), 7);
        assert_eq!(b.read_word(0x646f58).unwrap(), 8);
        assert!(construct_sound(&mut b, 0x646f50, 0x123, 42).unwrap());
        assert_eq!(b.opens, vec![b"hit.wav".to_vec()]);
        assert_eq!(
            b.calls.iter().map(|x| x.0).collect::<Vec<_>>(),
            vec![0x58, 0x5c, 0x60, 0x68, 0x64]
        );
        assert_eq!(b.calls[0].1, vec![2]);
        assert_eq!(
            b.calls[1].1,
            vec![
                1f32.to_bits(),
                10f32.to_bits(),
                0.5f32.to_bits(),
                0.25f32.to_bits()
            ]
        );
        assert_eq!(b.calls[2].1, vec![0.6f32.to_bits(), 1.2f32.to_bits()]);
        assert_ne!(b.read_word(0x63a200).unwrap(), 0);
        cleanup_sound_manager(&mut b, 0x646f50).unwrap();
        assert_eq!(b.memory.allocations().count(), 0);
    }
    #[test]
    fn failed_reverse_id_match_disables_only_chosen_row_without_later_rng() {
        let mut b = Owner::new(&[("old.wav", 42), ("new.wav", 42)]);
        load_sound_manager(&mut b, 0x646f50).unwrap();
        b.accept = false;
        assert!(!construct_sound(&mut b, 0x646f50, 0x123, 42).unwrap());
        assert_eq!(b.opens, vec![b"new.wav".to_vec()]);
        let seed = b.read_word(0x63a200).unwrap();
        assert!(!construct_sound(&mut b, 0x646f50, 0x123, 42).unwrap());
        assert_eq!(b.read_word(0x63a200).unwrap(), seed);
        assert_eq!(b.opens.len(), 1);
        assert!(b.calls.is_empty());
        cleanup_sound_manager(&mut b, 0x646f50).unwrap();
        assert_eq!(b.memory.allocations().count(), 0);
    }

    struct TypedSoundRecorder {
        rng: crate::game_housekeeping::GameRandom,
        opens: Vec<Vec<u8>>,
        accept: bool,
        events: Vec<String>,
    }

    impl TypedSoundRecorder {
        fn new(seed: u32, accept: bool) -> Self {
            let mut rng = crate::game_housekeeping::GameRandom::default();
            rng.seed(seed);
            Self {
                rng,
                opens: Vec::new(),
                accept,
                events: Vec::new(),
            }
        }
    }

    impl SessionSoundConstructBackend for TypedSoundRecorder {
        type Error = &'static str;

        fn rnd(&mut self, limit: u32) -> Result<u32, Self::Error> {
            if limit < 1 {
                return Ok(0);
            }
            let raw = self.rng.source().next_raw().ok_or("rng dropped")?;
            let value = raw % limit;
            self.events.push(format!("rnd({limit})={value}"));
            Ok(value)
        }

        fn open_sound(&mut self, name: &[u8]) -> Result<bool, Self::Error> {
            self.opens.push(name.to_vec());
            self.events.push(format!(
                "open({})={}",
                String::from_utf8_lossy(name),
                self.accept
            ));
            Ok(self.accept)
        }

        fn set_sound_type(&mut self, sound_type: u32) -> Result<(), Self::Error> {
            self.events.push(format!("type={sound_type}"));
            Ok(())
        }

        fn set_range(&mut self, range: [f32; 4]) -> Result<(), Self::Error> {
            self.events.push(format!("range={range:?}"));
            Ok(())
        }

        fn set_cone(&mut self, cone: [f32; 2]) -> Result<(), Self::Error> {
            self.events.push(format!("cone={cone:?}"));
            Ok(())
        }

        fn set_volume(&mut self, volume: f32) -> Result<(), Self::Error> {
            self.events.push(format!("vol={volume}"));
            Ok(())
        }

        fn set_out_volume(&mut self, out_volume: f32) -> Result<(), Self::Error> {
            self.events.push(format!("out_vol={out_volume}"));
            Ok(())
        }
    }

    #[test]
    fn typed_sound_table_matches_construct_sound_order_thresholds_and_disable() {
        let mut bytes = Vec::new();
        for x in [2u32, 11, 22, 0, 2] {
            bytes.extend(x.to_le_bytes());
        }
        // Row 0: id 30, shadowed by Row 1 with same id 30
        bytes.extend(4u32.to_le_bytes());
        bytes.extend(b"old0");
        bytes.extend(30u32.to_le_bytes());
        bytes.extend(0u32.to_le_bytes());
        bytes.extend([1u8, 1u8]);
        bytes.extend(7u32.to_le_bytes());
        bytes.extend(b"old.wav");
        bytes.extend(100u32.to_le_bytes());
        bytes.extend([0u8; 36]);

        // Row 1: id 30, 2 files with inclusive thresholds [38, 100], 2 variants (kind 0=Ambient, kind 1=Point)
        bytes.extend(4u32.to_le_bytes());
        bytes.extend(b"new1");
        bytes.extend(30u32.to_le_bytes());
        bytes.extend(5u32.to_le_bytes());
        bytes.extend([2u8, 2u8]);
        bytes.extend(5u32.to_le_bytes());
        bytes.extend(b"a.wav");
        bytes.extend(38u32.to_le_bytes());
        bytes.extend(5u32.to_le_bytes());
        bytes.extend(b"b.wav");
        bytes.extend(100u32.to_le_bytes());
        let mut s0 = [0u8; 36];
        s0[0] = 0; // Ambient -> 3
        for (i, v) in [2.0f32, 12.0, 0.5, 0.25, 0.4, 0.8, 0.9, 0.1]
            .into_iter()
            .enumerate()
        {
            s0[4 + i * 4..8 + i * 4].copy_from_slice(&v.to_le_bytes());
        }
        let mut s1 = [0u8; 36];
        s1[0] = 1; // Point -> 1
        for (i, v) in [3.0f32, 20.0, 0.6, 0.3, 0.5, 1.0, 0.75, 0.2]
            .into_iter()
            .enumerate()
        {
            s1[4 + i * 4..8 + i * 4].copy_from_slice(&v.to_le_bytes());
        }
        bytes.extend(s0);
        bytes.extend(s1);

        let mut table = SoundTable::empty();
        assert!(!table.is_loaded());
        assert!(table.load_bytes(&bytes).unwrap());
        assert!(table.is_loaded());
        assert_eq!(table.header(), [11, 22]);
        assert_eq!(table.row_count(), 2);

        // Non-v2 header returns Ok(false) and keeps existing loaded rows intact.
        let mut bad = bytes.clone();
        bad[0..4].copy_from_slice(&3u32.to_le_bytes());
        assert!(!table.load_bytes(&bad).unwrap());
        assert_eq!(table.row_count(), 2);

        // Seed 0: first raw draw is 38 -> 38 % 100 = 38 <= threshold 38 -> chooses a.wav!
        // Second raw draw is 7719 -> 7719 % 2 = 1 -> chooses s1 (Point -> 1).
        let mut rec = TypedSoundRecorder::new(0, true);
        assert!(table.construct_sound(30, &mut rec).unwrap());
        assert_eq!(rec.opens, vec![b"a.wav".to_vec()]);
        assert_eq!(
            rec.events,
            vec![
                "rnd(100)=38",
                "rnd(2)=1",
                "open(a.wav)=true",
                "type=1",
                "range=[3.0, 20.0, 0.6, 0.3]",
                "cone=[0.5, 1.0]",
                "vol=0.75",
                "out_vol=0.2",
            ]
        );

        // Missing ID performs zero RNG draws.
        let rng_before = rec.rng.state();
        assert!(!table.construct_sound(999, &mut rec).unwrap());
        assert_eq!(rec.rng.state(), rng_before);

        // Failed open disables the latest matching row and blocks subsequent calls without RNG draws
        // (does NOT fall through to Row 0).
        let mut fail_rec = TypedSoundRecorder::new(1, false);
        assert!(!table.construct_sound(30, &mut fail_rec).unwrap());
        assert_eq!(fail_rec.opens, vec![b"b.wav".to_vec()]);
        assert!(!table.find_row(30).unwrap().enabled);
        let rng_after_disable = fail_rec.rng.state();
        assert!(!table.construct_sound(30, &mut fail_rec).unwrap());
        assert_eq!(fail_rec.rng.state(), rng_after_disable);
        assert_eq!(fail_rec.opens.len(), 1);

        // reset_enabled (0x55fa10) re-enables the row.
        table.reset_enabled();
        assert!(table.find_row(30).unwrap().enabled);
    }

    #[test]
    fn typed_sound_table_rejects_volume_kind_3_and_skips_unknown_kind() {
        let make = |kind: u8| {
            let mut bytes = Vec::new();
            for x in [2u32, 0, 0, 0, 1] {
                bytes.extend(x.to_le_bytes());
            }
            bytes.extend(0u32.to_le_bytes());
            bytes.extend(7u32.to_le_bytes());
            bytes.extend(0u32.to_le_bytes());
            bytes.extend([1u8, 1u8]);
            bytes.extend(5u32.to_le_bytes());
            bytes.extend(b"x.wav");
            bytes.extend(100u32.to_le_bytes());
            let mut setting = [0u8; 36];
            setting[0] = kind;
            bytes.extend(setting);
            let mut table = SoundTable::empty();
            table.load_bytes(&bytes).unwrap();
            table
        };
        let mut t3 = make(3);
        let mut rec = TypedSoundRecorder::new(0, true);
        assert!(matches!(
            t3.construct_sound(7, &mut rec),
            Err(IndexedSoundError::UnsupportedSoundType(3))
        ));

        let mut t4 = make(4);
        let mut rec4 = TypedSoundRecorder::new(0, true);
        assert!(t4.construct_sound(7, &mut rec4).unwrap());
        assert!(!rec4.events.iter().any(|e| e.starts_with("type=")));
    }
}
