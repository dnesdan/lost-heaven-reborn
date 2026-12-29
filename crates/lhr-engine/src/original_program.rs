//! Owned Game C_program source lifetime, separate from the diagnostic scheduler.
//!
//! Source loading and replacement do not compile instructions or initialize a
//! running program. Init, Done, register ownership and instruction payloads are
//! outside this source-only lifetime. Explicit destruction calls the allocator;
//! dropping this host projection cannot perform native allocator effects.
use crate::script_scheduler::{ActorReferenceId, FrameReferenceId};

/// Host admission per raw name/source allocation, including its terminating
/// byte. This bounds untrusted advertised lengths; it is not a native limit.
pub const MAX_PROGRAM_BUFFER_BYTES: u32 = 16 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProgramAllocation(pub u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgramBuffer {
    Name,
    Source,
    ReturnStack,
    Instructions,
}
/// Unique nonzero allocations belong to one compatible backend identity domain.
/// Failed callbacks stop the operation; they must retain any unresolved backing.
pub trait ProgramBackend {
    fn allocate(
        &mut self,
        program: &CProgram,
        buffer: ProgramBuffer,
        bytes: u32,
    ) -> Result<ProgramAllocation, String>;
    fn free(
        &mut self,
        program: &CProgram,
        buffer: ProgramBuffer,
        allocation: Option<ProgramAllocation>,
    ) -> Result<(), String>;
}
/// Each call is one original chunk read. A failing reader may have written a
/// prefix; that storage remains inspectable but is not an admitted C string.
/// Readers must enforce open/read mode and the current nested chunk boundary.
pub trait ProgramReader {
    fn read_exact(&mut self, destination: &mut [u8]) -> Result<(), String>;
}
/// Bounded original-format intake for an already selected read-mode chunk.
pub struct ProgramSliceReader<'a> {
    bytes: &'a [u8],
    position: usize,
}
impl<'a> ProgramSliceReader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, position: 0 }
    }
    pub fn position(&self) -> usize {
        self.position
    }
}
impl ProgramReader for ProgramSliceReader<'_> {
    fn read_exact(&mut self, destination: &mut [u8]) -> Result<(), String> {
        let end = self
            .position
            .checked_add(destination.len())
            .ok_or("read extent")?;
        let source = self
            .bytes
            .get(self.position..end)
            .ok_or("truncated chunk")?;
        destination.copy_from_slice(source);
        self.position = end;
        Ok(())
    }
}
/// Fields untouched by source construction. No scheduler state is invented.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgramSeed {
    /// PUSH ECX / [ESP+3] copies the high byte of the native this address into
    /// both vector allocator bytes (+0xc and +0x30).
    pub address_high_byte: u8,
    pub padding_0d: [u8; 3],
    pub words_1c_2c: [u32; 5],
    pub padding_31: [u8; 3],
    pub word_40: u32,
    pub bytes_64: [u8; 4],
}
#[derive(Debug, PartialEq, Eq)]
pub struct ProgramString {
    pub allocation: ProgramAllocation,
    /// Advertised bytes plus the appended NUL. Before a failed read finishes,
    /// unwritten host bytes are zeroed and have no claimed native value.
    pub bytes: Vec<u8>,
    pub complete: bool,
    /// Destruction preserves pointer observations without retaining live backing.
    pub released: bool,
    /// A pending, failed or unwound free has no admitted live/freed result;
    /// bytes remain a host snapshot and the allocation token cannot be replayed.
    pub disposal_uncertain: bool,
}
impl ProgramString {
    pub fn c_bytes(&self) -> Option<&[u8]> {
        if !self.complete || self.released || self.disposal_uncertain {
            return None;
        }
        Some(c_prefix(&self.bytes))
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgramPhase {
    Source,
    Interrupted,
    /// A pending, failed or unwound disposal may already have freed backing.
    /// No operation may submit that token again; host drop discards snapshots.
    Poisoned,
    Destroying,
    Dead,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgramVtable {
    Base,
    Detector,
    Entity,
}
#[derive(Debug)]
pub struct CProgram {
    name: Option<ProgramString>,
    source: Option<ProgramString>,
    owner: Option<ActorReferenceId>,
    seed: ProgramSeed,
    phase: ProgramPhase,
    vtable: ProgramVtable,
    runtime: Option<ProgramRuntime>,
    /// Host fresh-runtime admission history; not a reconstructed native field.
    runtime_started: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProgramError {
    Unavailable,
    InvalidExtent,
    HostAllocation,
    InvalidAllocation,
    UnsupportedNullPath,
    UnsupportedLocale,
    Effect { stage: &'static str, detail: String },
}
/// These records own raw strings; None is a null pointer, never a wildcard.
/// Table population is a caller-owned dependency, not inferred from content.
#[derive(Debug, PartialEq, Eq)]
pub struct ProgramReplacement {
    pub mission: Option<Vec<u8>>,
    pub name: Option<Vec<u8>>,
    pub frame: Option<Vec<u8>>,
    pub source: Option<Vec<u8>>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnerFrameName<'a> {
    NoFrame,
    /// A frame with null +0x100 name compares as a nonnull empty string.
    Frame(Option<&'a [u8]>),
}
/// Resolve actual live mission and owner/frame context only when visited by the
/// native replacement loop. Missing context is an error, not a fabricated name.
pub trait ProgramContext {
    /// Admission of the original CRT's default C locale. Other locale tables
    /// require the unreconstructed multibyte/case conversion dependency.
    fn default_c_locale(&self) -> bool;
    fn mission_path(&mut self) -> Result<Option<&[u8]>, String>;
    fn owner_frame_name(
        &mut self,
        owner: Option<ActorReferenceId>,
    ) -> Result<OwnerFrameName<'_>, String>;
}
fn c_prefix(bytes: &[u8]) -> &[u8] {
    &bytes[..bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len())]
}
fn equal(a: &[u8], b: &[u8]) -> bool {
    c_prefix(a).eq_ignore_ascii_case(c_prefix(b))
}
fn optional_equal(a: Option<&[u8]>, b: Option<&[u8]>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => equal(a, b),
        _ => false,
    }
}
/// Original EqualFinalPath 0x4613c0 in the admitted default C locale. Compare
/// only final backslash components; forward slashes are ordinary bytes. Native
/// pointers are required nonnull (an allocated empty string is valid).
pub fn equal_final_path(a: &[u8], b: &[u8]) -> bool {
    fn component(path: &[u8]) -> &[u8] {
        c_prefix(path).rsplit(|b| *b == b'\\').next().unwrap()
    }
    equal(component(a), component(b))
}
impl CProgram {
    /// Source-only constructor: both vectors/register buffers and owner are null;
    /// budget +0x60 is 0.5. Untouched seed bytes are retained verbatim.
    pub fn construct(seed: ProgramSeed) -> Self {
        Self::construct_with_vtable(seed, ProgramVtable::Base)
    }
    pub fn construct_with_vtable(seed: ProgramSeed, vtable: ProgramVtable) -> Self {
        Self {
            name: None,
            source: None,
            owner: None,
            seed,
            phase: ProgramPhase::Source,
            vtable,
            runtime: None,
            runtime_started: false,
        }
    }
    pub fn name(&self) -> Option<&ProgramString> {
        self.name.as_ref()
    }
    pub fn source(&self) -> Option<&ProgramString> {
        self.source.as_ref()
    }
    pub fn owner(&self) -> Option<ActorReferenceId> {
        self.owner
    }
    pub fn seed(&self) -> &ProgramSeed {
        &self.seed
    }
    pub fn phase(&self) -> ProgramPhase {
        self.phase
    }
    pub fn vtable(&self) -> ProgramVtable {
        self.vtable
    }
    pub(crate) fn set_detector_vtable(&mut self) {
        self.vtable = ProgramVtable::Detector;
    }
    pub(crate) fn set_entity_vtable(&mut self) {
        self.vtable = ProgramVtable::Entity;
    }
    /// Used by the evidenced owning actor Init; does not compile or schedule.
    pub fn set_owner(&mut self, owner: Option<ActorReferenceId>) -> Result<(), ProgramError> {
        self.available()?;
        self.owner = owner;
        Ok(())
    }
    fn available(&self) -> Result<(), ProgramError> {
        if self.phase == ProgramPhase::Source && self.runtime.is_none() {
            Ok(())
        } else {
            Err(ProgramError::Unavailable)
        }
    }
    fn effect(&mut self, stage: &'static str, detail: String) -> ProgramError {
        self.phase = if stage == "free" {
            ProgramPhase::Poisoned
        } else {
            ProgramPhase::Interrupted
        };
        ProgramError::Effect { stage, detail }
    }
    fn clear<B: ProgramBackend + ?Sized>(
        &mut self,
        buffer: ProgramBuffer,
        backend: &mut B,
    ) -> Result<(), ProgramError> {
        let allocation = match buffer {
            ProgramBuffer::Name => self.name.as_ref(),
            ProgramBuffer::Source => self.source.as_ref(),
            _ => unreachable!(),
        }
        .map(|s| s.allocation);
        if let Some(allocation) = allocation {
            let previous_phase = self.phase;
            // The callback can finish the external free and then unwind. Latch
            // host uncertainty before entering it, retaining the native pointer
            // observation until successful completion. Never replay this token.
            self.phase = ProgramPhase::Poisoned;
            match buffer {
                ProgramBuffer::Name => self.name.as_mut(),
                _ => self.source.as_mut(),
            }
            .unwrap()
            .disposal_uncertain = true;
            if let Err(error) = backend.free(self, buffer, Some(allocation)) {
                return Err(self.effect("free", error));
            }
            match buffer {
                ProgramBuffer::Name => self.name = None,
                _ => self.source = None,
            }
            self.phase = previous_phase;
        }
        Ok(())
    }
    fn allocate<B: ProgramBackend + ?Sized>(
        &mut self,
        buffer: ProgramBuffer,
        len: usize,
        backend: &mut B,
    ) -> Result<(), ProgramError> {
        // Native len+1 wrapping, NULL allocation and huge extents are outside
        // this memory-safe admission. Prior field/read effects remain applied.
        let size = u32::try_from(len)
            .ok()
            .and_then(|v| v.checked_add(1))
            .filter(|n| *n <= MAX_PROGRAM_BUFFER_BYTES)
            .ok_or(ProgramError::InvalidExtent)?;
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(size as usize)
            .map_err(|_| ProgramError::HostAllocation)?;
        bytes.resize(size as usize, 0);
        let allocation = backend
            .allocate(self, buffer, size)
            .map_err(|e| self.effect("allocate", e))?;
        if allocation.0 == 0
            || self
                .name
                .as_ref()
                .is_some_and(|s| s.allocation == allocation)
            || self
                .source
                .as_ref()
                .is_some_and(|s| s.allocation == allocation)
        {
            self.phase = ProgramPhase::Interrupted;
            return Err(ProgramError::InvalidAllocation);
        }
        let value = Some(ProgramString {
            allocation,
            bytes,
            complete: false,
            released: false,
            disposal_uncertain: false,
        });
        match buffer {
            ProgramBuffer::Name => self.name = value,
            _ => self.source = value,
        }
        Ok(())
    }
    /// Free/zero old source first; nonnull empty allocates a single NUL byte.
    /// Input cannot alias this owned buffer through Rust's borrowing boundary.
    pub fn set_source_code<B: ProgramBackend + ?Sized>(
        &mut self,
        source: Option<&[u8]>,
        backend: &mut B,
    ) -> Result<(), ProgramError> {
        self.available()?;
        self.clear(ProgramBuffer::Source, backend)?;
        if let Some(source) = source {
            let source = c_prefix(source);
            self.allocate(ProgramBuffer::Source, source.len(), backend)?;
            let target = self.source.as_mut().unwrap();
            target.bytes[..source.len()].copy_from_slice(source);
            target.complete = true;
        }
        Ok(())
    }
    fn read<R: ProgramReader + ?Sized>(
        &mut self,
        reader: &mut R,
        output: &mut [u8],
    ) -> Result<(), ProgramError> {
        reader
            .read_exact(output)
            .map_err(|e| self.effect("read", e))
    }
    fn read_string<R: ProgramReader + ?Sized, B: ProgramBackend + ?Sized>(
        &mut self,
        buffer: ProgramBuffer,
        reader: &mut R,
        backend: &mut B,
    ) -> Result<(), ProgramError> {
        let mut length = [0; 4];
        self.read(reader, &mut length)?;
        let length = u32::from_le_bytes(length) as usize;
        if length != 0 {
            self.allocate(buffer, length, backend)?;
            let target = match buffer {
                ProgramBuffer::Name => self.name.as_mut(),
                _ => self.source.as_mut(),
            }
            .unwrap();
            let result = reader.read_exact(&mut target.bytes[..length]);
            if let Err(e) = result {
                return Err(self.effect("read", e));
            }
            let target = match buffer {
                ProgramBuffer::Name => self.name.as_mut(),
                _ => self.source.as_mut(),
            }
            .unwrap();
            target.bytes[length] = 0;
            target.complete = true;
        }
        Ok(())
    }
    /// Incremental LoadSourceCode: disposal precedes version/name/source reads;
    /// the ignored version byte is accepted verbatim. Host failures stop safely
    /// with the applied prefix retained; no native truncated-success claim.
    pub fn load_source_code<
        R: ProgramReader + ?Sized,
        B: ProgramBackend + ?Sized,
        C: ProgramContext + ?Sized,
    >(
        &mut self,
        reader: &mut R,
        replacements: &[ProgramReplacement],
        context: &mut C,
        backend: &mut B,
    ) -> Result<(), ProgramError> {
        self.available()?;
        self.clear(ProgramBuffer::Name, backend)?;
        self.clear(ProgramBuffer::Source, backend)?;
        self.read(reader, &mut [0])?;
        self.read_string(ProgramBuffer::Name, reader, backend)?;
        self.read_string(ProgramBuffer::Source, reader, backend)?;
        self.try_change_program_data(replacements, context, backend)
    }
    pub fn try_change_program_data<B: ProgramBackend + ?Sized, C: ProgramContext + ?Sized>(
        &mut self,
        replacements: &[ProgramReplacement],
        context: &mut C,
        backend: &mut B,
    ) -> Result<(), ProgramError> {
        self.available()?;
        for replacement in replacements.iter().rev() {
            if !context.default_c_locale() {
                return Err(ProgramError::UnsupportedLocale);
            }
            let path = context
                .mission_path()
                .map_err(|e| self.effect("mission_context", e))?;
            let path = path.ok_or(ProgramError::UnsupportedNullPath)?;
            let mission = replacement
                .mission
                .as_deref()
                .ok_or(ProgramError::UnsupportedNullPath)?;
            if !equal_final_path(mission, path) {
                continue;
            }
            let name_matches = optional_equal(
                self.name.as_ref().and_then(ProgramString::c_bytes),
                replacement.name.as_deref(),
            );
            // Native still reads frame context when the program-name comparison
            // fails; preserving that access matters for interrupted effects.
            let frame = context
                .owner_frame_name(self.owner)
                .map_err(|e| self.effect("frame_context", e))?;
            let frame_matches = match frame {
                OwnerFrameName::NoFrame => replacement.frame.is_none(),
                OwnerFrameName::Frame(name) => replacement
                    .frame
                    .as_deref()
                    .is_some_and(|r| equal(name.unwrap_or(b""), r)),
            };
            if name_matches && frame_matches {
                return self.set_source_code(replacement.source.as_deref(), backend);
            }
        }
        Ok(())
    }
    /// Nondeleting destructor, not Done: conditional name/source frees retain
    /// their pointer observations; null return/instruction backings are freed in
    /// order. Only constructor-owned empty vectors are admitted by this type.
    pub fn destruct<B: ProgramBackend + ?Sized>(
        &mut self,
        backend: &mut B,
    ) -> Result<(), ProgramError> {
        if self.runtime.is_some()
            || !matches!(self.phase, ProgramPhase::Source | ProgramPhase::Interrupted)
        {
            return Err(ProgramError::Unavailable);
        }
        self.phase = ProgramPhase::Destroying;
        self.vtable = ProgramVtable::Base;
        for buffer in [ProgramBuffer::Name, ProgramBuffer::Source] {
            let string = match buffer {
                ProgramBuffer::Name => &self.name,
                _ => &self.source,
            };
            if let Some(string) = string {
                if let Err(detail) = backend.free(self, buffer, Some(string.allocation)) {
                    match buffer {
                        ProgramBuffer::Name => self.name.as_mut(),
                        _ => self.source.as_mut(),
                    }
                    .unwrap()
                    .disposal_uncertain = true;
                    return Err(ProgramError::Effect {
                        stage: "destruct_free",
                        detail,
                    });
                }
                match buffer {
                    ProgramBuffer::Name => self.name.as_mut(),
                    _ => self.source.as_mut(),
                }
                .unwrap()
                .released = true;
            }
        }
        for buffer in [ProgramBuffer::ReturnStack, ProgramBuffer::Instructions] {
            backend
                .free(self, buffer, None)
                .map_err(|e| ProgramError::Effect {
                    stage: "destruct_free",
                    detail: e,
                })?;
        }
        self.phase = ProgramPhase::Dead;
        Ok(())
    }
}

/// Native `C_actor::act_state` value `ACTSTATE_NONE` (`mafia-re c894500`
/// `game/actors/C_actor.h:68`), passed to `actor->SetActState(ACTSTATE_NONE)`
/// by `C_program::ClearAfterEnd`.
pub const PROGRAM_ACTSTATE_NONE: u32 = 2;

/// Native `PROGRAM_SAVEGAME_VERSION` (`mafia-re c894500`
/// `game/mission/C_program.cpp:2858`).
pub const PROGRAM_SAVEGAME_VERSION: u8 = 2;

/// Packed byte size of `S_program_savegame` (`0x27` = 39 bytes, `mafia-re c894500`
/// `game/mission/C_program.cpp:2865-2882`).
pub const PROGRAM_SAVEGAME_HEADER_SIZE: usize = 0x27;

/// Minimum encoded byte size of one `C_actor::Actor_SaveGame*` reference record
/// (`2 * sizeof(int)` = 8 bytes, `mafia-re c894500` `game/actors/C_actor.cpp:1144-1183`).
pub const PROGRAM_ACTOR_SAVEGAME_REF_HEADER_SIZE: usize = 8;

/// Host anti-OOM upper bound for register counts per bank when loading an
/// untrusted `S_program_savegame` stream, applied in addition to remaining-buffer
/// bounds checks.
pub const MAX_PROGRAM_SAVEGAME_REGS: usize = 65_536;

/// Saved caller script frame (`C_program::S_saved_code`, `mafia-re c894500`
/// `game/mission/C_program.h:678-683`) pushed while a program temporarily
/// executes another actor's instruction list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgramSavedCode<I> {
    pub instructions: Vec<I>,
    pub return_command: i32,
    pub next: Option<Box<ProgramSavedCode<I>>>,
}

/// Mutable execution state touched by [`cprogram_clear_after_end`]
/// (`C_program::ClearAfterEnd`, GAME RVA `0x6ccf0`, VA `0x46ccf0`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgramClearAfterEndState<I> {
    pub cur_command: i32,
    pub instructions: Vec<I>,
    pub saved_code: Option<Box<ProgramSavedCode<I>>>,
    pub actor: Option<ActorReferenceId>,
}

/// Actor metadata read by `C_actor::Actor_SaveGameGetSize` / `Actor_SaveGameSave`
/// (`mafia-re c894500` `game/actors/C_actor.cpp:1144-1169`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProgramActorSaveRef<'a> {
    pub frame_name: Option<&'a [u8]>,
    pub actor_type: i32,
}

/// Complete saveable execution state of `C_program` (`mafia-re c894500`
/// `game/mission/C_program.h:797-824`, `C_program.cpp:2860-3026`).
#[derive(Clone, Debug, PartialEq)]
pub struct ProgramSaveGameState {
    pub cur_command: i32,
    pub command_time: u32,
    pub event_command_time: u32,
    pub event_time: u32,
    pub gosub_stack: Vec<u16>,
    pub float_regs: Vec<f32>,
    pub frame_regs: Vec<Option<FrameReferenceId>>,
    pub actor_regs: Vec<Option<ActorReferenceId>>,
    pub ai_priority: f32,
    pub run_through: bool,
    pub stop_at_return: bool,
    pub in_block: bool,
    pub block_mode: u8,
}

impl Default for ProgramSaveGameState {
    fn default() -> Self {
        Self {
            cur_command: 0,
            command_time: 0,
            event_command_time: 0,
            event_time: 0,
            gosub_stack: Vec::new(),
            float_regs: Vec::new(),
            frame_regs: Vec::new(),
            actor_regs: Vec::new(),
            ai_priority: 0.5,
            run_through: false,
            stop_at_return: false,
            in_block: false,
            block_mode: 0,
        }
    }
}

/// Read-only actor/frame name resolver used by [`cprogram_save_game_get_size`]
/// and [`cprogram_save_game_save`].
pub trait ProgramSaveGameResolveBackend {
    /// Resolves an actor register to its frame's C-string name and `C_actor::type`
    /// (`C_actor::Actor_SaveGameGetSize` / `Actor_SaveGameSave`, `C_actor.cpp:1144-1169`).
    /// Return `None` if the actor is absent or has no frame.
    fn resolve_actor(&self, actor: ActorReferenceId) -> Option<ProgramActorSaveRef<'_>>;

    /// Resolves a frame register to its `I3D_frame::GetName()` C-string bytes
    /// (`C_program.cpp:2897, 2934`). Return `None` if the frame handle is absent;
    /// an existing frame whose name is empty returns `Some(b"")` (native encodes
    /// `len = 1` followed by a single NUL byte).
    fn resolve_frame_name(&self, frame: FrameReferenceId) -> Option<&[u8]>;
}

/// World-lookup callbacks used by [`cprogram_save_game_load`].
pub trait ProgramSaveGameLoadBackend {
    /// Finds the first actor in `global_actors` whose frame name matches
    /// `frame_name` (exact byte match, native `strcmp`) and whose `type == actor_type`
    /// (`C_actor::Actor_SaveGameLoad`, `C_actor.cpp:1188-1197`).
    fn find_actor_by_frame_and_type(
        &mut self,
        frame_name: &[u8],
        actor_type: i32,
    ) -> Option<ActorReferenceId>;

    /// Resolves `act_mission->GetScene()->FindFrame(name, ENUMF_ALL)`
    /// (`C_program.cpp:3018`).
    fn find_frame_by_name(&mut self, frame_name: &[u8]) -> Option<FrameReferenceId>;
}

/// FUNCTION: GAME RVA `0x6d380`, VA `0x46d380` (`mafia-re c894500`
/// `game/mission/C_program.cpp:3029-3033`, `C_program::FindActorLater`):
/// when `reg` is within `0..actor_regs.len()`, resolves
/// `act_mission->GetGame()->GetActorFromGUID(guid)` and writes the result
/// (including `None` when not found) into `actor_regs[reg]`. Out-of-range
/// registers return `false` without invoking `get_actor_from_guid`.
pub fn cprogram_find_actor_later<F>(
    actor_regs: &mut [Option<ActorReferenceId>],
    reg: i32,
    guid: u32,
    get_actor_from_guid: F,
) -> bool
where
    F: FnOnce(u32) -> Option<ActorReferenceId>,
{
    if reg < 0 {
        return false;
    }
    let idx = reg as usize;
    if idx >= actor_regs.len() {
        return false;
    }
    actor_regs[idx] = get_actor_from_guid(guid);
    true
}

impl RuntimeFields {
    /// Applies `C_program::FindActorLater` (GAME RVA `0x6d380`, VA `0x46d380`,
    /// `mafia-re c894500` `game/mission/C_program.cpp:3029-3033`) directly to
    /// this live runtime's actor register bank.
    pub fn find_actor_later<F>(&mut self, reg: i32, guid: u32, get_actor_from_guid: F) -> bool
    where
        F: FnOnce(u32) -> Option<ActorReferenceId>,
    {
        if reg < 0 {
            return false;
        }
        let idx = reg as usize;
        let bank = match self.actors.as_mut() {
            Some(bank) => bank,
            None => return false,
        };
        let limit = (self.actor_count as usize).min(bank.len());
        if idx >= limit {
            return false;
        }
        bank[idx] = match get_actor_from_guid(guid) {
            Some(id) => RuntimeReferenceSlot::Reference(id),
            None => RuntimeReferenceSlot::Empty,
        };
        true
    }
}

/// FUNCTION: GAME RVA `0x6ccf0`, VA `0x46ccf0` (`mafia-re c894500`
/// `game/mission/C_program.cpp:2778-2792`, `C_program::ClearAfterEnd`):
/// if a saved caller code frame is present on `state.saved_code`, pops that
/// single top frame, restores `cur_command` from `return_command`, replaces
/// `instructions` with the saved instructions in order, and links `saved_code`
/// to `next`. Then, unconditionally whenever `state.actor` is `Some(actor)`,
/// calls `set_actor_act_state(actor, PROGRAM_ACTSTATE_NONE)` (`ACTSTATE_NONE = 2`).
pub fn cprogram_clear_after_end<I, F>(
    state: &mut ProgramClearAfterEndState<I>,
    mut set_actor_act_state: F,
) where
    F: FnMut(ActorReferenceId, u32),
{
    if let Some(code) = state.saved_code.take() {
        state.cur_command = code.return_command;
        state.instructions.clear();
        state.instructions.extend(code.instructions);
        state.saved_code = code.next;
    }
    if let Some(actor) = state.actor {
        set_actor_act_state(actor, PROGRAM_ACTSTATE_NONE);
    }
}

fn read_u16_le(slice: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([slice[offset], slice[offset + 1]])
}

fn read_i32_le(slice: &[u8], offset: usize) -> i32 {
    i32::from_le_bytes([
        slice[offset],
        slice[offset + 1],
        slice[offset + 2],
        slice[offset + 3],
    ])
}

fn read_u32_le(slice: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        slice[offset],
        slice[offset + 1],
        slice[offset + 2],
        slice[offset + 3],
    ])
}

fn read_f32_le(slice: &[u8], offset: usize) -> f32 {
    f32::from_le_bytes([
        slice[offset],
        slice[offset + 1],
        slice[offset + 2],
        slice[offset + 3],
    ])
}

/// FUNCTION: GAME RVA `0x6cef0`, VA `0x46cef0` (`mafia-re c894500`
/// `game/mission/C_program.cpp:2885-2900`, `C_program::SaveGameGetSize`):
/// computes the exact packed byte size of the program save record:
/// `sizeof(S_program_savegame) (39)` + `gosub_stack.len() * 2` +
/// `float_regs.len() * 4` + sum of `C_actor::Actor_SaveGameGetSize(actor_regs[i])` +
/// sum of `2 + (frame_regs[i] ? strlen(name) + 1 : 0)`.
/// Uses checked arithmetic and returns `None` if any count or string length
/// exceeds the native wire representation or overflows `i32`.
pub fn cprogram_save_game_get_size(
    state: &ProgramSaveGameState,
    backend: &impl ProgramSaveGameResolveBackend,
) -> Option<i32> {
    let _ = u16::try_from(state.gosub_stack.len()).ok()?;
    let _ = i32::try_from(state.float_regs.len()).ok()?;
    let _ = i32::try_from(state.frame_regs.len()).ok()?;
    let _ = i32::try_from(state.actor_regs.len()).ok()?;

    let mut size: usize = PROGRAM_SAVEGAME_HEADER_SIZE;
    let gosub_bytes = state.gosub_stack.len().checked_mul(2)?;
    size = size.checked_add(gosub_bytes)?;
    let float_bytes = state.float_regs.len().checked_mul(4)?;
    size = size.checked_add(float_bytes)?;

    for actor_slot in &state.actor_regs {
        size = size.checked_add(PROGRAM_ACTOR_SAVEGAME_REF_HEADER_SIZE)?;
        if let Some(actor_id) = *actor_slot {
            if let Some(info) = backend.resolve_actor(actor_id) {
                if let Some(raw_name) = info.frame_name {
                    let name = c_prefix(raw_name);
                    if !name.is_empty() {
                        let len_with_nul = name.len().checked_add(1)?;
                        let _ = i32::try_from(len_with_nul).ok()?;
                        size = size.checked_add(len_with_nul)?;
                    }
                }
            }
        }
    }

    for frame_slot in &state.frame_regs {
        size = size.checked_add(2)?;
        if let Some(frame_id) = *frame_slot {
            if let Some(raw_name) = backend.resolve_frame_name(frame_id) {
                let name = c_prefix(raw_name);
                let len_with_nul = name.len().checked_add(1)?;
                let _ = u16::try_from(len_with_nul).ok()?;
                size = size.checked_add(len_with_nul)?;
            }
        }
    }

    i32::try_from(size).ok()
}

/// FUNCTION: GAME RVA `0x6cf70`, VA `0x46cf70` (`mafia-re c894500`
/// `game/mission/C_program.cpp:2903-2948`, `C_program::SaveGameSave`):
/// serializes the packed 39-byte `S_program_savegame` header (`version = 2`),
/// `gosub_stack` (`u16` LE), `float_regs` (`f32` LE), `actor_regs`
/// (`C_actor::Actor_SaveGameSave`), and `frame_regs` (`u16` NUL-terminated
/// length followed by bytes, or `0` for `None`) into `out`. Validates sizes
/// and uses fallible reservation so invalid extents or allocation failures
/// return `false` without leaving partial bytes in `out`.
pub fn cprogram_save_game_save(
    state: &ProgramSaveGameState,
    out: &mut Vec<u8>,
    backend: &impl ProgramSaveGameResolveBackend,
) -> bool {
    let start_len = out.len();
    let total_size = match cprogram_save_game_get_size(state, backend) {
        Some(size) if size >= 0 => size as usize,
        _ => return false,
    };
    if out.try_reserve(total_size).is_err() {
        return false;
    }

    out.push(PROGRAM_SAVEGAME_VERSION);
    out.extend_from_slice(&state.cur_command.to_le_bytes());
    out.extend_from_slice(&state.command_time.to_le_bytes());
    out.extend_from_slice(&state.event_command_time.to_le_bytes());
    out.extend_from_slice(&state.event_time.to_le_bytes());
    out.extend_from_slice(&(state.gosub_stack.len() as u16).to_le_bytes());
    out.extend_from_slice(&(state.float_regs.len() as i32).to_le_bytes());
    out.extend_from_slice(&(state.frame_regs.len() as i32).to_le_bytes());
    out.extend_from_slice(&(state.actor_regs.len() as i32).to_le_bytes());
    out.extend_from_slice(&state.ai_priority.to_le_bytes());
    out.push(u8::from(state.run_through));
    out.push(u8::from(state.stop_at_return));
    out.push(u8::from(state.in_block));
    out.push(state.block_mode);

    for &entry in &state.gosub_stack {
        out.extend_from_slice(&entry.to_le_bytes());
    }
    for &value in &state.float_regs {
        out.extend_from_slice(&value.to_le_bytes());
    }

    for actor_slot in &state.actor_regs {
        let mut wrote_actor = false;
        if let Some(actor_id) = *actor_slot {
            if let Some(info) = backend.resolve_actor(actor_id) {
                if let Some(raw_name) = info.frame_name {
                    let name = c_prefix(raw_name);
                    if !name.is_empty() {
                        let len_with_nul = match name
                            .len()
                            .checked_add(1)
                            .and_then(|n| i32::try_from(n).ok())
                        {
                            Some(n) => n,
                            None => {
                                out.truncate(start_len);
                                return false;
                            }
                        };
                        out.extend_from_slice(&len_with_nul.to_le_bytes());
                        out.extend_from_slice(&info.actor_type.to_le_bytes());
                        out.extend_from_slice(name);
                        out.push(0);
                        wrote_actor = true;
                    }
                }
            }
        }
        if !wrote_actor {
            out.extend_from_slice(&0i32.to_le_bytes());
            out.extend_from_slice(&0i32.to_le_bytes());
        }
    }

    for frame_slot in &state.frame_regs {
        let mut wrote_frame = false;
        if let Some(frame_id) = *frame_slot {
            if let Some(raw_name) = backend.resolve_frame_name(frame_id) {
                let name = c_prefix(raw_name);
                let len_with_nul = match name
                    .len()
                    .checked_add(1)
                    .and_then(|n| u16::try_from(n).ok())
                {
                    Some(n) => n,
                    None => {
                        out.truncate(start_len);
                        return false;
                    }
                };
                out.extend_from_slice(&len_with_nul.to_le_bytes());
                out.extend_from_slice(name);
                out.push(0);
                wrote_frame = true;
            }
        }
        if !wrote_frame {
            out.extend_from_slice(&0u16.to_le_bytes());
        }
    }

    if out.len() - start_len != total_size {
        out.truncate(start_len);
        return false;
    }
    true
}

/// FUNCTION: GAME RVA `0x6d100`, VA `0x46d100` (`mafia-re c894500`
/// `game/mission/C_program.cpp:2953-3026`, `C_program::SaveGameLoad`):
/// clears `gosub_stack`, `float_regs`, `frame_regs`, and `actor_regs` first (as
/// natively), validates `S_program_savegame::version == 2`, checks every count
/// and string length with checked arithmetic against both remaining buffer bytes
/// and anti-OOM caps before allocating or invoking `backend`, then restores all
/// header fields, stacks, register banks, and advances `*cursor`. Returns `false`
/// without advancing `*cursor` on wrong version, truncation, corruption, or
/// oversized counts.
pub fn cprogram_save_game_load(
    state: &mut ProgramSaveGameState,
    buf: &[u8],
    cursor: &mut usize,
    backend: &mut impl ProgramSaveGameLoadBackend,
) -> bool {
    state.gosub_stack.clear();
    state.float_regs.clear();
    state.frame_regs.clear();
    state.actor_regs.clear();

    let header_end = match cursor.checked_add(PROGRAM_SAVEGAME_HEADER_SIZE) {
        Some(end) if end <= buf.len() => end,
        _ => return false,
    };
    let header = &buf[*cursor..header_end];
    if header[0] != PROGRAM_SAVEGAME_VERSION {
        return false;
    }

    let cur_command = read_i32_le(header, 0x01);
    let command_time = read_u32_le(header, 0x05);
    let event_command_time = read_u32_le(header, 0x09);
    let event_time = read_u32_le(header, 0x0d);
    let num_gosub = read_u16_le(header, 0x11) as usize;
    let num_float_regs_raw = read_i32_le(header, 0x13);
    let num_frame_regs_raw = read_i32_le(header, 0x17);
    let num_actor_regs_raw = read_i32_le(header, 0x1b);
    let ai_priority = read_f32_le(header, 0x1f);
    let run_through = header[0x23] != 0;
    let stop_at_return = header[0x24] != 0;
    let in_block = header[0x25] != 0;
    let block_mode = header[0x26];

    let num_float_regs = match usize::try_from(num_float_regs_raw) {
        Ok(n) if n <= MAX_PROGRAM_SAVEGAME_REGS => n,
        _ => return false,
    };
    let num_frame_regs = match usize::try_from(num_frame_regs_raw) {
        Ok(n) if n <= MAX_PROGRAM_SAVEGAME_REGS => n,
        _ => return false,
    };
    let num_actor_regs = match usize::try_from(num_actor_regs_raw) {
        Ok(n) if n <= MAX_PROGRAM_SAVEGAME_REGS => n,
        _ => return false,
    };

    let remaining = buf.len() - header_end;
    let gosub_bytes = match num_gosub.checked_mul(2) {
        Some(b) => b,
        None => return false,
    };
    let float_bytes = match num_float_regs.checked_mul(4) {
        Some(b) => b,
        None => return false,
    };
    let min_actor_bytes = match num_actor_regs.checked_mul(PROGRAM_ACTOR_SAVEGAME_REF_HEADER_SIZE) {
        Some(b) => b,
        None => return false,
    };
    let min_frame_bytes = match num_frame_regs.checked_mul(2) {
        Some(b) => b,
        None => return false,
    };
    let min_total = match gosub_bytes
        .checked_add(float_bytes)
        .and_then(|n| n.checked_add(min_actor_bytes))
        .and_then(|n| n.checked_add(min_frame_bytes))
    {
        Some(b) if b <= remaining => b,
        _ => return false,
    };
    let _ = min_total;

    let gosub_start = header_end;
    let float_start = gosub_start + gosub_bytes;
    let actor_start = float_start + float_bytes;

    // Pass 1: validate variable-length actor and frame reference spans and NUL
    // termination before allocating or firing any backend lookups.
    let mut scan = actor_start;
    for _ in 0..num_actor_regs {
        let entry_hdr_end = match scan.checked_add(PROGRAM_ACTOR_SAVEGAME_REF_HEADER_SIZE) {
            Some(end) if end <= buf.len() => end,
            _ => return false,
        };
        let len_raw = read_i32_le(buf, scan);
        scan = entry_hdr_end;
        if len_raw < 0 {
            return false;
        }
        if len_raw > 0 {
            let len = len_raw as usize;
            if len > MAX_PROGRAM_BUFFER_BYTES as usize {
                return false;
            }
            let name_end = match scan.checked_add(len) {
                Some(end) if end <= buf.len() => end,
                _ => return false,
            };
            if !buf[scan..name_end].contains(&0) {
                return false;
            }
            scan = name_end;
        }
    }

    let frame_start = scan;
    for _ in 0..num_frame_regs {
        let len_end = match scan.checked_add(2) {
            Some(end) if end <= buf.len() => end,
            _ => return false,
        };
        let len = read_u16_le(buf, scan) as usize;
        scan = len_end;
        if len > 0 {
            let name_end = match scan.checked_add(len) {
                Some(end) if end <= buf.len() => end,
                _ => return false,
            };
            if !buf[scan..name_end].contains(&0) {
                return false;
            }
            scan = name_end;
        }
    }
    let record_end = scan;

    let mut gosub_stack = Vec::new();
    if gosub_stack.try_reserve_exact(num_gosub).is_err() {
        return false;
    }
    for i in 0..num_gosub {
        gosub_stack.push(read_u16_le(buf, gosub_start + i * 2));
    }

    let mut float_regs = Vec::new();
    if float_regs.try_reserve_exact(num_float_regs).is_err() {
        return false;
    }
    for i in 0..num_float_regs {
        float_regs.push(read_f32_le(buf, float_start + i * 4));
    }

    let mut actor_regs = Vec::new();
    if actor_regs.try_reserve_exact(num_actor_regs).is_err() {
        return false;
    }
    let mut pos = actor_start;
    for _ in 0..num_actor_regs {
        let len = read_i32_le(buf, pos);
        let actor_type = read_i32_le(buf, pos + 4);
        pos += PROGRAM_ACTOR_SAVEGAME_REF_HEADER_SIZE;
        if len == 0 {
            actor_regs.push(None);
        } else {
            let name_len = len as usize;
            let name = c_prefix(&buf[pos..pos + name_len]);
            pos += name_len;
            actor_regs.push(backend.find_actor_by_frame_and_type(name, actor_type));
        }
    }

    let mut frame_regs = Vec::new();
    if frame_regs.try_reserve_exact(num_frame_regs).is_err() {
        return false;
    }
    pos = frame_start;
    for _ in 0..num_frame_regs {
        let len = read_u16_le(buf, pos) as usize;
        pos += 2;
        if len == 0 {
            frame_regs.push(None);
        } else {
            let name = c_prefix(&buf[pos..pos + len]);
            pos += len;
            frame_regs.push(backend.find_frame_by_name(name));
        }
    }

    state.cur_command = cur_command;
    state.command_time = command_time;
    state.event_command_time = event_command_time;
    state.event_time = event_time;
    state.gosub_stack = gosub_stack;
    state.float_regs = float_regs;
    state.frame_regs = frame_regs;
    state.actor_regs = actor_regs;
    state.ai_priority = ai_priority;
    state.run_through = run_through;
    state.stop_at_return = stop_at_return;
    state.in_block = in_block;
    state.block_mode = block_mode;
    *cursor = record_end;
    true
}

#[path = "program_runtime.rs"]
mod owned_runtime;
pub use owned_runtime::*;

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct TestSaveWorld {
        actors: HashMap<ActorReferenceId, (Option<Vec<u8>>, i32)>,
        frames: HashMap<FrameReferenceId, Vec<u8>>,
        actor_lookup: Vec<(Vec<u8>, i32, ActorReferenceId)>,
        frame_lookup: HashMap<Vec<u8>, FrameReferenceId>,
        actor_queries: Vec<(Vec<u8>, i32)>,
        frame_queries: Vec<Vec<u8>>,
    }

    impl TestSaveWorld {
        fn new() -> Self {
            Self {
                actors: HashMap::new(),
                frames: HashMap::new(),
                actor_lookup: Vec::new(),
                frame_lookup: HashMap::new(),
                actor_queries: Vec::new(),
                frame_queries: Vec::new(),
            }
        }

        fn insert_actor(&mut self, id: ActorReferenceId, name: Option<&[u8]>, actor_type: i32) {
            self.actors
                .insert(id, (name.map(|s| s.to_vec()), actor_type));
            if let Some(n) = name {
                self.actor_lookup
                    .push((c_prefix(n).to_vec(), actor_type, id));
            }
        }

        fn insert_frame(&mut self, id: FrameReferenceId, name: &[u8]) {
            self.frames.insert(id, name.to_vec());
            self.frame_lookup.insert(c_prefix(name).to_vec(), id);
        }
    }

    impl ProgramSaveGameResolveBackend for TestSaveWorld {
        fn resolve_actor(&self, actor: ActorReferenceId) -> Option<ProgramActorSaveRef<'_>> {
            let (name, actor_type) = self.actors.get(&actor)?;
            Some(ProgramActorSaveRef {
                frame_name: name.as_deref(),
                actor_type: *actor_type,
            })
        }

        fn resolve_frame_name(&self, frame: FrameReferenceId) -> Option<&[u8]> {
            self.frames.get(&frame).map(Vec::as_slice)
        }
    }

    impl ProgramSaveGameLoadBackend for TestSaveWorld {
        fn find_actor_by_frame_and_type(
            &mut self,
            frame_name: &[u8],
            actor_type: i32,
        ) -> Option<ActorReferenceId> {
            self.actor_queries.push((frame_name.to_vec(), actor_type));
            for (name, ty, id) in &self.actor_lookup {
                if name.as_slice() == frame_name && *ty == actor_type {
                    return Some(*id);
                }
            }
            None
        }

        fn find_frame_by_name(&mut self, frame_name: &[u8]) -> Option<FrameReferenceId> {
            self.frame_queries.push(frame_name.to_vec());
            self.frame_lookup.get(frame_name).copied()
        }
    }

    fn actor_id(id: u32) -> ActorReferenceId {
        ActorReferenceId::from_existing(id)
    }

    fn frame_id(id: u32) -> FrameReferenceId {
        FrameReferenceId::from_existing(id)
    }

    // ---- RVA 0x6d380 (VA 0x46d380) C_program::FindActorLater ----

    #[test]
    fn rva_6d380_find_actor_later_writes_resolved_and_null_within_bounds() {
        let mut regs = [None, Some(actor_id(77)), None];
        let mut queries = Vec::new();

        assert!(cprogram_find_actor_later(&mut regs, 0, 1001, |guid| {
            queries.push(guid);
            Some(actor_id(42))
        }));
        assert_eq!(regs[0], Some(actor_id(42)));
        assert_eq!(queries, vec![1001]);

        // Missing GUID overwrites existing actor register with None (native NULL).
        assert!(cprogram_find_actor_later(&mut regs, 1, 9999, |guid| {
            queries.push(guid);
            None
        }));
        assert_eq!(regs[1], None);
        assert_eq!(regs[2], None);
        assert_eq!(queries, vec![1001, 9999]);
    }

    #[test]
    fn rva_6d380_find_actor_later_skips_lookup_when_reg_out_of_range() {
        let mut regs = [Some(actor_id(5)), Some(actor_id(6))];
        let mut called = false;

        for bad_reg in [-1, i32::MIN, 2, 100, i32::MAX] {
            assert!(!cprogram_find_actor_later(&mut regs, bad_reg, 55, |_| {
                called = true;
                Some(actor_id(99))
            }));
        }
        assert!(!called);
        assert_eq!(regs, [Some(actor_id(5)), Some(actor_id(6))]);

        let mut empty: [Option<ActorReferenceId>; 0] = [];
        assert!(!cprogram_find_actor_later(&mut empty, 0, 1, |_| {
            called = true;
            Some(actor_id(1))
        }));
        assert!(!called);
    }

    // ---- RVA 0x6ccf0 (VA 0x46ccf0) C_program::ClearAfterEnd ----

    #[test]
    fn rva_6ccf0_clear_after_end_pops_saved_code_one_frame_and_parks_actor() {
        let outer_code = Box::new(ProgramSavedCode {
            instructions: vec![10u32, 20, 30],
            return_command: 2,
            next: None,
        });
        let inner_code = Box::new(ProgramSavedCode {
            instructions: vec![100u32, 200],
            return_command: 1,
            next: Some(outer_code),
        });
        let mut state = ProgramClearAfterEndState {
            cur_command: 7,
            instructions: vec![999u32],
            saved_code: Some(inner_code),
            actor: Some(actor_id(12)),
        };

        let mut act_state_calls = Vec::new();
        cprogram_clear_after_end(&mut state, |actor, act_state| {
            act_state_calls.push((actor, act_state));
        });

        assert_eq!(state.cur_command, 1);
        assert_eq!(state.instructions, vec![100, 200]);
        assert!(state.saved_code.is_some());
        assert_eq!(act_state_calls, vec![(actor_id(12), PROGRAM_ACTSTATE_NONE)]);

        // Second call pops the remaining outer frame and parks the actor again.
        cprogram_clear_after_end(&mut state, |actor, act_state| {
            act_state_calls.push((actor, act_state));
        });
        assert_eq!(state.cur_command, 2);
        assert_eq!(state.instructions, vec![10, 20, 30]);
        assert!(state.saved_code.is_none());
        assert_eq!(
            act_state_calls,
            vec![
                (actor_id(12), PROGRAM_ACTSTATE_NONE),
                (actor_id(12), PROGRAM_ACTSTATE_NONE),
            ]
        );
    }

    #[test]
    fn rva_6ccf0_clear_after_end_handles_absent_saved_code_and_absent_actor() {
        // No saved code, actor present: instructions/pc untouched, actor still parked.
        let mut with_actor = ProgramClearAfterEndState {
            cur_command: 5,
            instructions: vec![1u32, 2, 3],
            saved_code: None,
            actor: Some(actor_id(33)),
        };
        let mut calls = Vec::new();
        cprogram_clear_after_end(&mut with_actor, |a, s| calls.push((a, s)));
        assert_eq!(with_actor.cur_command, 5);
        assert_eq!(with_actor.instructions, vec![1, 2, 3]);
        assert_eq!(calls, vec![(actor_id(33), PROGRAM_ACTSTATE_NONE)]);

        // Saved code present, actor absent: code restored, callback not invoked.
        let mut no_actor = ProgramClearAfterEndState {
            cur_command: 9,
            instructions: vec![88u32],
            saved_code: Some(Box::new(ProgramSavedCode {
                instructions: vec![4u32, 5],
                return_command: 1,
                next: None,
            })),
            actor: None,
        };
        calls.clear();
        cprogram_clear_after_end(&mut no_actor, |a, s| calls.push((a, s)));
        assert_eq!(no_actor.cur_command, 1);
        assert_eq!(no_actor.instructions, vec![4, 5]);
        assert!(no_actor.saved_code.is_none());
        assert!(calls.is_empty());
    }

    // ---- RVA 0x6cef0 / 0x6cf70 / 0x6d100 SaveGameGetSize / Save / Load ----

    #[test]
    fn rva_6cef0_6cf70_6d100_empty_program_header_wire_layout() {
        let world = TestSaveWorld::new();
        let state = ProgramSaveGameState {
            cur_command: 14,
            command_time: 1234,
            event_command_time: 567,
            event_time: 89012,
            gosub_stack: Vec::new(),
            float_regs: Vec::new(),
            frame_regs: Vec::new(),
            actor_regs: Vec::new(),
            ai_priority: 0.75,
            run_through: true,
            stop_at_return: false,
            in_block: true,
            block_mode: 2,
        };

        assert_eq!(
            cprogram_save_game_get_size(&state, &world),
            Some(PROGRAM_SAVEGAME_HEADER_SIZE as i32)
        );
        let mut buf = Vec::new();
        assert!(cprogram_save_game_save(&state, &mut buf, &world));
        assert_eq!(buf.len(), 0x27);

        // Verify exact packed S_program_savegame field offsets (C_program.cpp:2865-2881).
        assert_eq!(buf[0x00], PROGRAM_SAVEGAME_VERSION);
        assert_eq!(read_i32_le(&buf, 0x01), 14);
        assert_eq!(read_u32_le(&buf, 0x05), 1234);
        assert_eq!(read_u32_le(&buf, 0x09), 567);
        assert_eq!(read_u32_le(&buf, 0x0d), 89012);
        assert_eq!(read_u16_le(&buf, 0x11), 0);
        assert_eq!(read_i32_le(&buf, 0x13), 0);
        assert_eq!(read_i32_le(&buf, 0x17), 0);
        assert_eq!(read_i32_le(&buf, 0x1b), 0);
        assert_eq!(read_f32_le(&buf, 0x1f).to_bits(), 0.75f32.to_bits());
        assert_eq!(buf[0x23], 1);
        assert_eq!(buf[0x24], 0);
        assert_eq!(buf[0x25], 1);
        assert_eq!(buf[0x26], 2);

        let mut loaded = ProgramSaveGameState::default();
        let mut cursor = 0;
        let mut load_world = TestSaveWorld::new();
        assert!(cprogram_save_game_load(
            &mut loaded,
            &buf,
            &mut cursor,
            &mut load_world
        ));
        assert_eq!(cursor, buf.len());
        assert_eq!(loaded, state);
    }

    #[test]
    fn rva_6cef0_6cf70_6d100_full_roundtrip_registers_and_c_string_semantics() {
        let mut world = TestSaveWorld::new();
        world.insert_actor(actor_id(1), Some(b"tommy\0ignored"), 2);
        world.insert_actor(actor_id(2), Some(b""), 4);
        world.insert_actor(actor_id(3), None, 6);
        world.insert_actor(actor_id(4), Some(b"taxi01"), 4);

        world.insert_frame(frame_id(10), b"door_main\0tail");
        world.insert_frame(frame_id(11), b"");

        let state = ProgramSaveGameState {
            cur_command: 42,
            command_time: 500,
            event_command_time: 120,
            event_time: 99_000,
            gosub_stack: vec![3, 0xc007, 0x8012],
            float_regs: vec![1.5, -0.0, 42.25, f32::from_bits(0x3f80_0001)],
            actor_regs: vec![
                Some(actor_id(1)),  // "tommy" (5+1) + 8 = 14
                Some(actor_id(2)),  // empty name -> 8 (null)
                Some(actor_id(3)),  // no frame -> 8 (null)
                None,               // null -> 8
                Some(actor_id(4)),  // "taxi01" (6+1) + 8 = 15
                Some(actor_id(99)), // unresolved -> 8 (null)
            ],
            frame_regs: vec![
                Some(frame_id(10)), // 2 + 10 ("door_main\0") = 12
                None,               // 2 (len 0)
                Some(frame_id(11)), // 2 + 1 ("\0") = 3 (non-null empty-name frame)
                Some(frame_id(99)), // unresolved -> 2 (len 0)
            ],
            ai_priority: 0.25,
            run_through: false,
            stop_at_return: true,
            in_block: false,
            block_mode: 1,
        };

        let expected_size = 39 // header
            + 3 * 2 // gosub
            + 4 * 4 // floats
            + (14 + 8 + 8 + 8 + 15 + 8) // actors
            + (12 + 2 + 3 + 2); // frames
        assert_eq!(
            cprogram_save_game_get_size(&state, &world),
            Some(expected_size)
        );

        let mut buf = vec![0xaa, 0xbb, 0xcc]; // non-zero prefix to test append/cursor
        assert!(cprogram_save_game_save(&state, &mut buf, &world));
        assert_eq!(buf.len(), 3 + expected_size as usize);
        buf.extend_from_slice(&[0xde, 0xad]); // trailing bytes untouched

        let mut loaded = ProgramSaveGameState::default();
        let mut cursor = 3;
        assert!(cprogram_save_game_load(
            &mut loaded,
            &buf,
            &mut cursor,
            &mut world
        ));
        assert_eq!(cursor, 3 + expected_size as usize);
        assert_eq!(&buf[cursor..], &[0xde, 0xad]);

        assert_eq!(loaded.cur_command, 42);
        assert_eq!(loaded.command_time, 500);
        assert_eq!(loaded.event_command_time, 120);
        assert_eq!(loaded.event_time, 99_000);
        assert_eq!(loaded.gosub_stack, vec![3, 0xc007, 0x8012]);
        assert_eq!(loaded.float_regs.len(), 4);
        assert_eq!(loaded.float_regs[0].to_bits(), 1.5f32.to_bits());
        assert_eq!(loaded.float_regs[1].to_bits(), (-0.0f32).to_bits());
        assert_eq!(loaded.float_regs[2].to_bits(), 42.25f32.to_bits());
        assert_eq!(loaded.float_regs[3].to_bits(), 0x3f80_0001);
        assert_eq!(
            loaded.actor_regs,
            vec![Some(actor_id(1)), None, None, None, Some(actor_id(4)), None,]
        );
        assert_eq!(
            loaded.frame_regs,
            vec![Some(frame_id(10)), None, Some(frame_id(11)), None]
        );
        assert_eq!(loaded.ai_priority.to_bits(), 0.25f32.to_bits());
        assert!(!loaded.run_through);
        assert!(loaded.stop_at_return);
        assert!(!loaded.in_block);
        assert_eq!(loaded.block_mode, 1);

        // Verify exact resolver calls: empty/null actor entries never called lookup,
        // while non-null empty-name frame DID call FindFrame("").
        assert_eq!(
            world.actor_queries,
            vec![(b"tommy".to_vec(), 2), (b"taxi01".to_vec(), 4)]
        );
        assert_eq!(
            world.frame_queries,
            vec![b"door_main".to_vec(), b"".to_vec()]
        );
    }

    #[test]
    fn rva_6d100_load_clears_banks_before_rejecting_wrong_version() {
        let mut world = TestSaveWorld::new();
        let mut state = ProgramSaveGameState {
            cur_command: 77,
            command_time: 88,
            gosub_stack: vec![1, 2],
            float_regs: vec![3.0],
            frame_regs: vec![Some(frame_id(9))],
            actor_regs: vec![Some(actor_id(8))],
            ai_priority: 0.9,
            ..ProgramSaveGameState::default()
        };

        let mut bad_buf = vec![0u8; PROGRAM_SAVEGAME_HEADER_SIZE];
        bad_buf[0] = 1; // wrong version (native expects 2)
        let mut cursor = 0;
        assert!(!cprogram_save_game_load(
            &mut state,
            &bad_buf,
            &mut cursor,
            &mut world
        ));
        assert_eq!(cursor, 0);
        // Native clears gosub_stack and register banks before the version check,
        // while scalar fields remain untouched.
        assert!(state.gosub_stack.is_empty());
        assert!(state.float_regs.is_empty());
        assert!(state.frame_regs.is_empty());
        assert!(state.actor_regs.is_empty());
        assert_eq!(state.cur_command, 77);
        assert_eq!(state.command_time, 88);
        assert_eq!(state.ai_priority.to_bits(), 0.9f32.to_bits());
    }

    #[test]
    fn rva_6d100_load_rejects_every_truncated_prefix_safely() {
        let mut world = TestSaveWorld::new();
        world.insert_actor(actor_id(1), Some(b"paulie"), 27);
        world.insert_frame(frame_id(2), b"cam01");

        let state = ProgramSaveGameState {
            cur_command: 9,
            gosub_stack: vec![1, 2],
            float_regs: vec![1.0, 2.0],
            actor_regs: vec![Some(actor_id(1)), None],
            frame_regs: vec![Some(frame_id(2)), None],
            ..ProgramSaveGameState::default()
        };

        let mut full = Vec::new();
        assert!(cprogram_save_game_save(&state, &mut full, &world));

        for trunc_len in 0..full.len() {
            let mut target = ProgramSaveGameState::default();
            let mut cursor = 0;
            world.actor_queries.clear();
            world.frame_queries.clear();
            assert!(
                !cprogram_save_game_load(&mut target, &full[..trunc_len], &mut cursor, &mut world),
                "truncated length {trunc_len} of {} must fail",
                full.len()
            );
            assert_eq!(cursor, 0);
            assert!(world.actor_queries.is_empty());
            assert!(world.frame_queries.is_empty());
        }
    }

    #[test]
    fn rva_6d100_load_rejects_negative_oversized_and_corrupt_inputs_without_oom() {
        let mut world = TestSaveWorld::new();
        let make_header = |gosub: u16, flt: i32, frm: i32, act: i32| {
            let mut buf = vec![0u8; PROGRAM_SAVEGAME_HEADER_SIZE];
            buf[0] = PROGRAM_SAVEGAME_VERSION;
            buf[0x11..0x13].copy_from_slice(&gosub.to_le_bytes());
            buf[0x13..0x17].copy_from_slice(&flt.to_le_bytes());
            buf[0x17..0x1b].copy_from_slice(&frm.to_le_bytes());
            buf[0x1b..0x1f].copy_from_slice(&act.to_le_bytes());
            buf
        };

        // Negative or huge counts in a 39-byte header must never allocate or panic.
        let bad_headers = [
            make_header(0, -1, 0, 0),
            make_header(0, i32::MIN, 0, 0),
            make_header(0, 0, -1, 0),
            make_header(0, 0, 0, -1),
            make_header(0, i32::MAX, 0, 0),
            make_header(0, 0, i32::MAX, 0),
            make_header(0, 0, 0, i32::MAX),
            make_header(u16::MAX, 0, 0, 0),
            make_header(0, (MAX_PROGRAM_SAVEGAME_REGS + 1) as i32, 0, 0),
        ];
        for buf in &bad_headers {
            let mut target = ProgramSaveGameState::default();
            let mut cursor = 0;
            assert!(!cprogram_save_game_load(
                &mut target,
                buf,
                &mut cursor,
                &mut world
            ));
            assert_eq!(cursor, 0);
        }

        // Corrupt actor reference: negative string length.
        let mut neg_actor_len = make_header(0, 0, 0, 1);
        neg_actor_len.extend_from_slice(&(-4i32).to_le_bytes());
        neg_actor_len.extend_from_slice(&0i32.to_le_bytes());
        let mut cursor = 0;
        assert!(!cprogram_save_game_load(
            &mut ProgramSaveGameState::default(),
            &neg_actor_len,
            &mut cursor,
            &mut world
        ));

        // Corrupt actor reference: huge string length (i32::MAX).
        let mut huge_actor_len = make_header(0, 0, 0, 1);
        huge_actor_len.extend_from_slice(&i32::MAX.to_le_bytes());
        huge_actor_len.extend_from_slice(&2i32.to_le_bytes());
        cursor = 0;
        assert!(!cprogram_save_game_load(
            &mut ProgramSaveGameState::default(),
            &huge_actor_len,
            &mut cursor,
            &mut world
        ));

        // Corrupt actor reference: missing NUL terminator.
        let mut missing_nul_actor = make_header(0, 0, 0, 1);
        missing_nul_actor.extend_from_slice(&4i32.to_le_bytes());
        missing_nul_actor.extend_from_slice(&2i32.to_le_bytes());
        missing_nul_actor.extend_from_slice(b"ABCD");
        cursor = 0;
        assert!(!cprogram_save_game_load(
            &mut ProgramSaveGameState::default(),
            &missing_nul_actor,
            &mut cursor,
            &mut world
        ));

        // Corrupt frame reference: length exceeds remaining buffer.
        let mut bad_frame_len = make_header(0, 0, 1, 0);
        bad_frame_len.extend_from_slice(&100u16.to_le_bytes());
        bad_frame_len.extend_from_slice(b"ab\0");
        cursor = 0;
        assert!(!cprogram_save_game_load(
            &mut ProgramSaveGameState::default(),
            &bad_frame_len,
            &mut cursor,
            &mut world
        ));

        // Corrupt frame reference: missing NUL terminator.
        let mut missing_nul_frame = make_header(0, 0, 1, 0);
        missing_nul_frame.extend_from_slice(&3u16.to_le_bytes());
        missing_nul_frame.extend_from_slice(b"XYZ");
        cursor = 0;
        assert!(!cprogram_save_game_load(
            &mut ProgramSaveGameState::default(),
            &missing_nul_frame,
            &mut cursor,
            &mut world
        ));

        // Cursor past buffer end.
        let valid = make_header(0, 0, 0, 0);
        let mut oob_cursor = valid.len() + 1;
        assert!(!cprogram_save_game_load(
            &mut ProgramSaveGameState::default(),
            &valid,
            &mut oob_cursor,
            &mut world
        ));
        assert_eq!(oob_cursor, valid.len() + 1);
    }

    #[test]
    fn rva_6cef0_6cf70_reject_oversized_gosub_and_frame_name_preserving_out() {
        let mut world = TestSaveWorld::new();
        let oversized_gosub = ProgramSaveGameState {
            gosub_stack: vec![0u16; u16::MAX as usize + 1],
            ..ProgramSaveGameState::default()
        };
        assert_eq!(cprogram_save_game_get_size(&oversized_gosub, &world), None);
        let mut out = vec![1, 2, 3];
        assert!(!cprogram_save_game_save(&oversized_gosub, &mut out, &world));
        assert_eq!(out, vec![1, 2, 3]);

        // Frame name of length u16::MAX cannot fit `len + 1` in a u16.
        let long_name = vec![b'a'; u16::MAX as usize];
        world.insert_frame(frame_id(7), &long_name);
        let oversized_frame = ProgramSaveGameState {
            frame_regs: vec![Some(frame_id(7))],
            ..ProgramSaveGameState::default()
        };
        assert_eq!(cprogram_save_game_get_size(&oversized_frame, &world), None);
        assert!(!cprogram_save_game_save(&oversized_frame, &mut out, &world));
        assert_eq!(out, vec![1, 2, 3]);
    }

    #[test]
    fn rva_6cf70_6d100_back_to_back_records_and_nonzero_bool_bytes() {
        let mut world = TestSaveWorld::new();
        world.insert_actor(actor_id(5), Some(b"sam"), 27);
        world.insert_frame(frame_id(8), b"sector0");

        let first = ProgramSaveGameState {
            cur_command: 1,
            float_regs: vec![9.5],
            actor_regs: vec![Some(actor_id(5))],
            ..ProgramSaveGameState::default()
        };
        let second = ProgramSaveGameState {
            cur_command: 2,
            frame_regs: vec![Some(frame_id(8))],
            run_through: true,
            stop_at_return: true,
            in_block: true,
            block_mode: 2,
            ..ProgramSaveGameState::default()
        };

        let mut buf = Vec::new();
        assert!(cprogram_save_game_save(&first, &mut buf, &world));
        let second_offset = buf.len();
        assert!(cprogram_save_game_save(&second, &mut buf, &world));
        // Overwrite bool bytes of second header with non-1 nonzero bytes (0xff, 0x02, 0x7f).
        buf[second_offset + 0x23] = 0xff;
        buf[second_offset + 0x24] = 0x02;
        buf[second_offset + 0x25] = 0x7f;

        let mut cursor = 0;
        let mut loaded1 = ProgramSaveGameState::default();
        let mut loaded2 = ProgramSaveGameState::default();
        assert!(cprogram_save_game_load(
            &mut loaded1,
            &buf,
            &mut cursor,
            &mut world
        ));
        assert_eq!(cursor, second_offset);
        assert_eq!(loaded1, first);

        assert!(cprogram_save_game_load(
            &mut loaded2,
            &buf,
            &mut cursor,
            &mut world
        ));
        assert_eq!(cursor, buf.len());
        assert_eq!(loaded2, second);
    }

    #[test]
    fn rva_6d380_runtime_fields_find_actor_later_updates_live_bank() {
        struct MemBackend {
            next: u64,
        }
        impl ProgramBackend for MemBackend {
            fn allocate(
                &mut self,
                _program: &CProgram,
                _buffer: ProgramBuffer,
                _bytes: u32,
            ) -> Result<ProgramAllocation, String> {
                self.next += 1;
                Ok(ProgramAllocation(self.next))
            }
            fn free(
                &mut self,
                _program: &CProgram,
                _buffer: ProgramBuffer,
                _allocation: Option<ProgramAllocation>,
            ) -> Result<(), String> {
                Ok(())
            }
        }
        struct NoopRuntimeBackend;
        impl RuntimeBackend for NoopRuntimeBackend {
            fn effect(
                &mut self,
                _fields: RuntimeView<'_>,
                _effect: RuntimeEffect,
                _published: Option<&crate::program_parameters::ScalarParameter>,
            ) -> Result<(), String> {
                Ok(())
            }
        }

        let seed = ProgramSeed {
            address_high_byte: 0,
            padding_0d: [0; 3],
            words_1c_2c: [0; 5],
            padding_31: [0; 3],
            word_40: 0,
            bytes_64: [0; 4],
        };
        let mut mem = MemBackend { next: 0 };
        let mut prog = CProgram::construct(seed);
        prog.set_source_code(Some(b"dim_act 2\nend"), &mut mem)
            .unwrap();
        let mut rt_backend = NoopRuntimeBackend;
        prog.init_fresh_runtime(&mut rt_backend).unwrap();
        let mut budget = crate::script_scheduler::DispatchBudget::new(8).unwrap();
        prog.call_owned_process(16, &mut budget, &mut rt_backend)
            .unwrap();

        let fields = &mut prog.runtime.as_mut().unwrap().fields;
        assert!(fields.find_actor_later(1, 500, |guid| {
            assert_eq!(guid, 500);
            Some(actor_id(77))
        }));
        assert_eq!(fields.get_actor_reg(1), Some(actor_id(77)));
        assert!(!fields.find_actor_later(-1, 500, |_| Some(actor_id(1))));
        assert!(!fields.find_actor_later(2, 500, |_| Some(actor_id(1))));
        assert!(fields.find_actor_later(1, 501, |_| None));
        assert_eq!(fields.get_actor_reg(1), None);
    }
}
