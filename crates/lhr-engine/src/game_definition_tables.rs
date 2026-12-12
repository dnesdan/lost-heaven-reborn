//! Owned PC game definitions read by G_LoadSaveClass::Init.
//!
//! mafia-re f42a25d, game/g_material.cpp, Game.exe LoadMaterialsFromBin
//! 0x60f5c0 and UnloadMaterials 0x60f780. The file/table names are based on
//! PC paths; `g_material` and the C++ table type names originate from PS2 or
//! upstream research. No native pointer/allocator or complete function credit
//! is represented by these host-owned source buffers.

mod installation;

pub(crate) use installation::InstalledDefinitionSource;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DefinitionKind {
    Items,
    Materials,
    Particles,
    Voices,
}
impl DefinitionKind {
    pub const ORDER: [Self; 4] = [Self::Items, Self::Materials, Self::Particles, Self::Voices];
    fn index(self) -> usize {
        match self {
            Self::Items => 0,
            Self::Materials => 1,
            Self::Particles => 2,
            Self::Voices => 3,
        }
    }
    pub fn path(self) -> &'static str {
        match self {
            Self::Items => "tables/predmety.def",
            Self::Materials => "tables/materials.def",
            Self::Particles => "tables/particles.def",
            Self::Voices => "tables/voices.def",
        }
    }
    pub fn stride(self) -> usize {
        match self {
            Self::Items => 0xbc,
            Self::Materials => 0x170,
            Self::Particles => 0xa4,
            Self::Voices => 0xa4,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TableFile(pub u64);

/// Backend must operate on the real archive/file and allocation owner. A
/// synthetic backend can inject failure and mutations to check reached prefixes.
pub trait DefinitionTableBackend {
    type Error;
    fn open(&mut self, kind: DefinitionKind) -> Result<Option<TableFile>, Self::Error>;
    fn seek_end(&mut self, file: TableFile) -> Result<usize, Self::Error>;
    fn seek_begin(&mut self, file: TableFile) -> Result<(), Self::Error>;
    /// Provide the actual owner storage with its allocation-state bytes.
    fn allocate(&mut self, bytes: usize) -> Result<Vec<u8>, Self::Error>;
    /// Read into that storage. Partial mutations remain visible on error.
    fn read_into(&mut self, file: TableFile, bytes: &mut [u8]) -> Result<(), Self::Error>;
    fn close(&mut self, file: TableFile) -> Result<(), Self::Error>;
}

#[derive(Debug, PartialEq, Eq)]
pub enum TableLoadError<E> {
    Backend(E),
    Interrupted,
}

#[derive(Debug, PartialEq, Eq)]
pub enum TableUnloadError {
    PendingFile(TableFile),
    InterruptedLoad,
}

/// The actual owned source buffers consumed by later vehicle/material work.
/// A failed later open retains earlier tables; an interrupted read retains the
/// just-published allocation and any bytes the backend wrote before failure.
pub struct GameDefinitionTables {
    tables: [Option<Vec<u8>>; 4],
    counts: [usize; 4],
    pending_file: Option<TableFile>,
    interrupted: bool,
}
impl Default for GameDefinitionTables {
    fn default() -> Self {
        Self {
            tables: std::array::from_fn(|_| None),
            counts: [0; 4],
            pending_file: None,
            interrupted: false,
        }
    }
}
impl GameDefinitionTables {
    pub fn table(&self, kind: DefinitionKind) -> Option<&[u8]> {
        self.tables[kind.index()].as_deref()
    }
    pub fn count(&self, kind: DefinitionKind) -> usize {
        self.counts[kind.index()]
    }
    pub fn pending_file(&self) -> Option<TableFile> {
        self.pending_file
    }
    pub fn interrupted(&self) -> bool {
        self.interrupted
    }
    fn effect<T, E>(&mut self, result: Result<T, E>) -> Result<T, TableLoadError<E>> {
        result.map_err(|error| {
            self.interrupted = true;
            TableLoadError::Backend(error)
        })
    }
    /// Open, replace, seek, allocate, read and close each file in source order.
    /// Missing file is the source's false return, with previously loaded tables
    /// left owned. There is no automatic rollback after any failed boundary.
    pub fn load<B: DefinitionTableBackend>(
        &mut self,
        backend: &mut B,
    ) -> Result<bool, TableLoadError<B::Error>> {
        if self.interrupted {
            return Err(TableLoadError::Interrupted);
        }
        for kind in DefinitionKind::ORDER {
            let Some(file) = self.effect(backend.open(kind))? else {
                return Ok(false);
            };
            self.pending_file = Some(file);
            // Native deletes the prior array after successful open, before
            // seeking. Its old count remains until the new file is closed.
            self.tables[kind.index()] = None;
            let size = self.effect(backend.seek_end(file))?;
            self.effect(backend.seek_begin(file))?;
            let bytes = self.effect(backend.allocate(size))?;
            self.tables[kind.index()] = Some(bytes);
            // Take the live allocation temporarily so the backend can mutate
            // it while `self` records an error; restore it even after failure.
            let mut bytes = self.tables[kind.index()].take().unwrap();
            let read = backend.read_into(file, &mut bytes);
            self.tables[kind.index()] = Some(bytes);
            self.effect(read)?;
            self.effect(backend.close(file))?;
            self.pending_file = None;
            self.counts[kind.index()] = size / kind.stride();
        }
        Ok(true)
    }
    /// UnloadMaterials deletes the four table arrays and zeroes each count in
    /// items, materials, particles, voices order. It does not close a file left
    /// at an unavailable backend boundary; that external owner remains visible.
    /// A host backend interruption cannot be completed as native Unload:
    /// the file identity and partial allocation must remain available for
    /// diagnostics or an explicit, separately evidenced cleanup owner.
    pub fn ensure_unload_ready(&self) -> Result<(), TableUnloadError> {
        if let Some(file) = self.pending_file {
            return Err(TableUnloadError::PendingFile(file));
        }
        if self.interrupted {
            return Err(TableUnloadError::InterruptedLoad);
        }
        Ok(())
    }
    pub fn unload(&mut self) -> Result<(), TableUnloadError> {
        self.ensure_unload_ready()?;
        for kind in DefinitionKind::ORDER {
            self.tables[kind.index()] = None;
            self.counts[kind.index()] = 0;
        }
        Ok(())
    }
    /// Borrowed view of particle definition `index` (`gameParticleTable[i]`)
    /// inside the live particle table. None when the live count does not
    /// cover it or the buffer is shorter than the counted records.
    pub fn particle_definition(&self, index: usize) -> Option<ParticleDefinition<'_>> {
        if index >= self.count(DefinitionKind::Particles) {
            return None;
        }
        let start = index.checked_mul(PARTICLE_DEFINITION_STRIDE)?;
        let rest = self.table(DefinitionKind::Particles)?.get(start..)?;
        (rest.len() >= PARTICLE_DEFINITION_STRIDE).then_some(ParticleDefinition { rest })
    }
    /// A completed particle intake of `bytes` holding `count` records.
    #[cfg(test)]
    pub(crate) fn with_particle_table_for_test(bytes: Vec<u8>, count: usize) -> Self {
        let mut tables = Self::default();
        tables.tables[DefinitionKind::Particles.index()] = Some(bytes);
        tables.counts[DefinitionKind::Particles.index()] = count;
        tables
    }
}

/// `S_particle_def` record size (tables/particles.def).
pub const PARTICLE_DEFINITION_STRIDE: usize = 0xa4;

/// One live `S_particle_def` record (mafia-re c894500 game/g_material.h:75-103)
/// read in place when a caller reaches the field. The layout offsets live only
/// in this file-record adapter. `rest` runs to the end of the table because
/// the record's name is a C string the original reads without a bound.
#[derive(Clone, Copy, Debug)]
pub struct ParticleDefinition<'a> {
    rest: &'a [u8],
}
impl<'a> ParticleDefinition<'a> {
    fn word(&self, offset: usize) -> u32 {
        u32::from_le_bytes(self.rest[offset..offset + 4].try_into().unwrap())
    }
    fn float(&self, offset: usize) -> f32 {
        f32::from_bits(self.word(offset))
    }
    fn vector(&self, offset: usize) -> [f32; 3] {
        std::array::from_fn(|lane| self.float(offset + lane * 4))
    }
    /// The model name (`name[0x20]` at 0x0) up to its terminating NUL. None
    /// when no NUL occurs before the table ends: the original would read past
    /// its allocation, which no host owner reproduces.
    pub fn name(&self) -> Option<&'a [u8]> {
        let end = self.rest.iter().position(|&byte| byte == 0)?;
        Some(&self.rest[..end])
    }
    pub fn emit_time(&self) -> u32 {
        self.word(0x20)
    }
    pub fn emit_time_rnd(&self) -> u32 {
        self.word(0x24)
    }
    pub fn life_time(&self) -> u32 {
        self.word(0x28)
    }
    pub fn life_time_rnd(&self) -> u32 {
        self.word(0x2c)
    }
    pub fn grow_1(&self) -> f32 {
        self.float(0x30)
    }
    pub fn grow_2(&self) -> f32 {
        self.float(0x34)
    }
    pub fn pos_rnd(&self) -> f32 {
        self.float(0x38)
    }
    pub fn dir_rnd(&self) -> f32 {
        self.float(0x3c)
    }
    pub fn dir_time(&self) -> u32 {
        self.word(0x40)
    }
    pub fn dir_time_rnd(&self) -> u32 {
        self.word(0x44)
    }
    pub fn dir_time_stray(&self) -> f32 {
        self.float(0x48)
    }
    pub fn fade_in(&self) -> f32 {
        self.float(0x4c)
    }
    pub fn fade_out(&self) -> f32 {
        self.float(0x50)
    }
    pub fn velocity(&self) -> [f32; 3] {
        self.vector(0x54)
    }
    pub fn velocity_end(&self) -> [f32; 3] {
        self.vector(0x60)
    }
    pub fn flags(&self) -> u32 {
        self.word(0x6c)
    }
    pub fn max_particles(&self) -> i32 {
        self.word(0x70) as i32
    }
    pub fn rot_speed_1(&self) -> f32 {
        self.float(0x7c)
    }
    pub fn rot_speed_2(&self) -> f32 {
        self.float(0x80)
    }
    pub fn scale(&self) -> f32 {
        self.float(0x84)
    }
    pub fn color(&self) -> [f32; 3] {
        self.vector(0x8c)
    }
    pub fn color_end(&self) -> [f32; 3] {
        self.vector(0x98)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Clone, Debug, Eq, PartialEq)]
    enum Event {
        Open(DefinitionKind),
        SeekEnd(TableFile),
        SeekBegin(TableFile),
        Allocate(usize),
        Read(TableFile, usize),
        Close(TableFile),
    }
    #[derive(Default)]
    struct Source {
        events: Vec<Event>,
        missing: Option<DefinitionKind>,
        fail_read: Option<DefinitionKind>,
    }
    impl DefinitionTableBackend for Source {
        type Error = &'static str;
        fn open(&mut self, kind: DefinitionKind) -> Result<Option<TableFile>, Self::Error> {
            self.events.push(Event::Open(kind));
            Ok((self.missing != Some(kind)).then_some(TableFile(kind.index() as u64 + 1)))
        }
        fn seek_end(&mut self, file: TableFile) -> Result<usize, Self::Error> {
            self.events.push(Event::SeekEnd(file));
            Ok(DefinitionKind::ORDER[file.0 as usize - 1].stride() + 1)
        }
        fn seek_begin(&mut self, file: TableFile) -> Result<(), Self::Error> {
            self.events.push(Event::SeekBegin(file));
            Ok(())
        }
        fn allocate(&mut self, bytes: usize) -> Result<Vec<u8>, Self::Error> {
            self.events.push(Event::Allocate(bytes));
            Ok(vec![0xa5; bytes])
        }
        fn read_into(&mut self, file: TableFile, bytes: &mut [u8]) -> Result<(), Self::Error> {
            self.events.push(Event::Read(file, bytes.len()));
            let midpoint = bytes.len() / 2;
            bytes[..midpoint].fill(file.0 as u8);
            if self.fail_read == Some(DefinitionKind::ORDER[file.0 as usize - 1]) {
                Err("read")
            } else {
                bytes[midpoint..].fill(file.0 as u8);
                Ok(())
            }
        }
        fn close(&mut self, file: TableFile) -> Result<(), Self::Error> {
            self.events.push(Event::Close(file));
            Ok(())
        }
    }
    #[test]
    fn full_load_publishes_all_four_actual_buffers_and_floor_counts() {
        let mut tables = GameDefinitionTables::default();
        let mut source = Source::default();
        assert_eq!(tables.load(&mut source), Ok(true));
        assert_eq!(source.events.len(), 24);
        for kind in DefinitionKind::ORDER {
            assert_eq!(tables.count(kind), 1);
            assert_eq!(tables.table(kind).unwrap().len(), kind.stride() + 1);
        }
        tables.unload().unwrap();
        assert!(DefinitionKind::ORDER
            .iter()
            .all(|&kind| tables.table(kind).is_none() && tables.count(kind) == 0));
    }
    #[test]
    fn particle_definition_view_reads_the_live_record_layout() {
        let mut record = vec![0u8; 2 * PARTICLE_DEFINITION_STRIDE + 7];
        let put = |bytes: &mut Vec<u8>, at: usize, word: u32| {
            bytes[at..at + 4].copy_from_slice(&word.to_le_bytes())
        };
        record[..10].copy_from_slice(b"2stone.i3d");
        for (offset, word) in [
            (0x20, 100),
            (0x24, 60),
            (0x28, 1000),
            (0x2c, 200),
            (0x30, 0.5f32.to_bits()),
            (0x34, 1.5f32.to_bits()),
            (0x38, 0.25f32.to_bits()),
            (0x3c, 1.2f32.to_bits()),
            (0x40, 7),
            (0x44, 8),
            (0x48, 0.125f32.to_bits()),
            (0x4c, 0.1f32.to_bits()),
            (0x50, 0.9f32.to_bits()),
            (0x54, 1f32.to_bits()),
            (0x58, 2f32.to_bits()),
            (0x5c, 0x7f80_0001),
            (0x60, 4f32.to_bits()),
            (0x64, 5f32.to_bits()),
            (0x68, 6f32.to_bits()),
            (0x6c, 0x102),
            (0x70, u32::MAX),
            (0x7c, 3f32.to_bits()),
            (0x80, (-3f32).to_bits()),
            (0x84, 0.75f32.to_bits()),
            (0x8c, 0.2f32.to_bits()),
            (0x94, 1.5f32.to_bits()),
            (0x98, (-0.5f32).to_bits()),
            (0xa0, 0.4f32.to_bits()),
        ] {
            put(&mut record, offset, word);
        }
        // The second record's name runs to the end of the table: no NUL.
        record[PARTICLE_DEFINITION_STRIDE..].fill(b'x');
        let mut tables = GameDefinitionTables::default();
        tables.tables[DefinitionKind::Particles.index()] = Some(record);
        tables.counts[DefinitionKind::Particles.index()] = 2;
        let first = tables.particle_definition(0).unwrap();
        assert_eq!(first.name(), Some(&b"2stone.i3d"[..]));
        assert_eq!(
            [first.emit_time(), first.emit_time_rnd(), first.life_time()],
            [100, 60, 1000]
        );
        assert_eq!(first.life_time_rnd(), 200);
        assert_eq!([first.grow_1(), first.grow_2()], [0.5, 1.5]);
        assert_eq!([first.pos_rnd(), first.dir_rnd()], [0.25, 1.2]);
        assert_eq!([first.dir_time(), first.dir_time_rnd()], [7, 8]);
        assert_eq!(first.dir_time_stray(), 0.125);
        assert_eq!([first.fade_in(), first.fade_out()], [0.1, 0.9]);
        assert_eq!(first.velocity()[..2], [1., 2.]);
        assert_eq!(first.velocity()[2].to_bits(), 0x7f80_0001);
        assert_eq!(first.velocity_end(), [4., 5., 6.]);
        assert_eq!((first.flags(), first.max_particles()), (0x102, -1));
        assert_eq!([first.rot_speed_1(), first.rot_speed_2()], [3., -3.]);
        assert_eq!(first.scale(), 0.75);
        assert_eq!(first.color(), [0.2, 0., 1.5]);
        assert_eq!(first.color_end(), [-0.5, 0., 0.4]);
        assert_eq!(tables.particle_definition(1).unwrap().name(), None);
        assert!(tables.particle_definition(2).is_none());
        tables.counts[DefinitionKind::Particles.index()] = 3;
        assert!(tables.particle_definition(2).is_none());
    }
    #[test]
    fn missing_later_open_retains_completed_earlier_tables() {
        let mut tables = GameDefinitionTables::default();
        let mut source = Source {
            missing: Some(DefinitionKind::Particles),
            ..Default::default()
        };
        assert_eq!(tables.load(&mut source), Ok(false));
        assert_eq!(tables.count(DefinitionKind::Items), 1);
        assert_eq!(tables.count(DefinitionKind::Materials), 1);
        assert_eq!(tables.table(DefinitionKind::Particles), None);
        assert_eq!(tables.pending_file(), None);
        assert_eq!(
            source.events.last(),
            Some(&Event::Open(DefinitionKind::Particles))
        );
    }
    #[test]
    fn read_error_keeps_seed_and_partial_bytes_and_open_file_owner() {
        let mut tables = GameDefinitionTables::default();
        let mut source = Source {
            fail_read: Some(DefinitionKind::Materials),
            ..Default::default()
        };
        assert_eq!(
            tables.load(&mut source),
            Err(TableLoadError::Backend("read"))
        );
        let bytes = tables.table(DefinitionKind::Materials).unwrap();
        assert!(bytes[..bytes.len() / 2].iter().all(|&b| b == 2));
        assert!(bytes[bytes.len() / 2..].iter().all(|&b| b == 0xa5));
        assert_eq!(tables.count(DefinitionKind::Materials), 0);
        let length = bytes.len();
        assert_eq!(tables.pending_file(), Some(TableFile(2)));
        assert_eq!(
            tables.unload(),
            Err(TableUnloadError::PendingFile(TableFile(2)))
        );
        assert_eq!(
            tables.table(DefinitionKind::Materials).unwrap().len(),
            length
        );
        assert_eq!(tables.load(&mut source), Err(TableLoadError::Interrupted));
        assert_eq!(
            source.events.last(),
            Some(&Event::Read(TableFile(2), length))
        );
    }
}
