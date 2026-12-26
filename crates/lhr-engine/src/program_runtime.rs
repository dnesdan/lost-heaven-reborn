//! Bounded fresh C_program runtime owned by the actual source program.
//!
//! Game SHA256 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27:
//! Init RVA0x61580, Done RVA0x616a0, Compile RVA0x6c770, CallProcess RVA0x6ccb0.
//! Fresh compilation also owns the named payload family 13/18/43. Instruction
//! recognition retains its existing ASCII admission.
//! Process also executes FINDFRAME/FINDACTOR with an explicit borrowed lookup world,
//! the `{`/`}` compact-block flags, IFFLTINRANGE range jumps, the FRM_SETON
//! arena switch with deferred device side effects, the detector
//! SETSIGNAL store plus the ISSIGNAL signal jump (both ride Process
//! GAME 0x46d3b0), and the C_detector::Process tick dispatch (GAME RVA 0x33d10,
//! C_detector.cpp:189-271) for Detector-vtable programs: PROGRAM_STORAGE (38)
//! parks with ACTSTATE_NONE, DETECTOR_INRANGE (29) counts live in-range humans
//! into the float bank, DETECTOR_WAITFORUSE (32) reaches the unavailable
//! using-object owner, WAITFORHIT (33) latches before the unavailable static
//! collisions, and CREATEDYNCOLL (346)/ERASEDYNCOLL (347) latch before the
//! unavailable dynamic collisions. Base programs keep the base Process only.
//! Recording and remaining unsupported commands still stop when reached.
//! Recording and remaining unsupported commands still stop when reached.
//! Fresh compilation admits base, entity and detector sources (detector
//! decodes with the base table, entity with its table plus base fallback;
//! entity word-count admission only). Derived dispatch runs for the detector
//! tick (C_detector::Process GAME RVA 0x33d10 arms listed above) and the
//! C_entity::Process owner commands; other entity opcodes stop at
//! UnsupportedCommand, and CallSubroutine stays base-only.
//! Unsupported dependencies retain reached state and never become no-op success.
//! Saved-code chains, repeated Init and runtime-owning source destruction remain
//! outside admission. Explicit host discard releases actual Rust allocations;
//! it is additional cleanup, not original Done or a mission completion result.
use super::*;
use crate::game_housekeeping::{GameClockSource, GameRandomSource};
#[path = "program_runtime_lookup.rs"]
mod lookup;
pub use lookup::{LookupRuntimeBackend, RuntimeLookupWorld};
#[path = "program_act_state_parameters.rs"]
mod act_state_parameters;
#[path = "program_block_parameters.rs"]
mod block_parameters;
#[path = "program_detector_parameters.rs"]
mod detector_parameters;
#[path = "program_event_parameters.rs"]
mod event_parameters;
#[path = "program_flow_parameters.rs"]
mod flow_parameters;
#[path = "program_getactorsdist_parameters.rs"]
mod getactorsdist_parameters;
#[path = "program_human_property_parameters.rs"]
mod human_property_parameters;
#[path = "program_human_talk_parameters.rs"]
mod human_talk_parameters;
#[path = "program_ifflt_parameters.rs"]
mod ifflt_parameters;
#[path = "program_mission_parameters.rs"]
mod mission_parameters;
#[path = "program_name_parameters.rs"]
mod name_parameters;
#[path = "program_pair_parameters.rs"]
mod pair_parameters;
#[path = "program_quad_parameters.rs"]
mod quad_parameters;
#[path = "program_remaining_parameters.rs"]
mod remaining_parameters;
use crate::named_script::ResetState;
use crate::native_transform::ftol_low_word;
use crate::program_compiler::{self, CompileBackend, CompileDiagnostic, CompileProgress};
use crate::program_entity_parameters::{
    supports_entity_opcode, EntityParameter, EntityParameterError, EntityParameterSlot,
};
use crate::program_parameters::{
    ascii_float_prefix, ascii_integer_prefix, ScalarDecodeError, ScalarParameter,
    ScalarParameterBackend, ScalarParameterSlot,
};
use crate::program_parser::{c_length, extrude_params, extrude_string, ParserLocale};
use crate::script_scheduler::{
    run_scheduler, ActorReferenceId, DispatchBudget, FrameReferenceId, InstructionView,
    SchedulerBackend,
};
pub use act_state_parameters::{
    supports_act_state_opcode, ActState, ActStateDecodeError, ActStateParameter,
    ActStateParameterBackend, ActStateParameterSlot, AsciiActStateParameterBackend,
};
pub use block_parameters::{
    supports_block_opcode, AsciiBlockParameterBackend, BlockDecodeError, BlockParameter,
    BlockParameterBackend, BlockParameterSlot, BLOCK_MODE_DOWN, BLOCK_MODE_NONE, BLOCK_MODE_UP,
};
pub use detector_parameters::{
    supports_detector_signal_opcode, AsciiDetectorSignalParameterBackend, DetectorInRangeParameter,
    DetectorSignalDecodeError, DetectorSignalParameter, DetectorSignalParameterBackend,
    DetectorSignalParameterSlot, DetectorWaitForUseParameter,
};
pub use event_parameters::{
    decode_event_id, supports_event_opcode, supports_set_event_opcode, AsciiEventParameterBackend,
    AsciiSetEventParameterBackend, EventDecodeError, EventParameter, EventParameterBackend,
    EventParameterSlot, SetEventDecodeError, SetEventParameter, SetEventParameterBackend,
    SetEventParameterSlot,
};
pub use flow_parameters::{
    supports_flow_opcode, AsciiFlowParameterBackend, FlowDecodeError, FlowOperand, FlowParameter,
    FlowParameterBackend, FlowParameterSlot, GotoParameter, IfOp, IfParameter, LetOp, LetParameter,
};
pub use getactorsdist_parameters::{
    supports_getactorsdist_opcode, AsciiGetActorsDistParameterBackend, GetActorsDistDecodeError,
    GetActorsDistParameter, GetActorsDistParameterBackend, GetActorsDistParameterSlot,
};
pub use human_property_parameters::{
    human_property_index, supports_human_property_opcode, AsciiHumanPropertyParameterBackend,
    HumanPropertyDecodeError, HumanPropertyParameter, HumanPropertyParameterBackend,
    HumanPropertyParameterSlot, HUMAN_PROPERTY_NAMES,
};
pub use human_talk_parameters::{
    supports_human_talk_opcode, AsciiHumanTalkParameterBackend, HumanTalkDecodeError,
    HumanTalkParameter, HumanTalkParameterBackend, HumanTalkParameterSlot,
};
pub use ifflt_parameters::{
    supports_ifflt_opcode, AsciiIfFltParameterBackend, IfFltDecodeError, IfFltParameter,
    IfFltParameterBackend, IfFltParameterSlot,
};
pub use mission_parameters::{
    supports_change_mission_opcode, supports_end_of_mission_opcode, AsciiMissionFlowBackend,
    ChangeMissionBackend, ChangeMissionParameter, ChangeMissionParameterSlot, EndOfMissionBackend,
    EndOfMissionParameter, EndOfMissionParameterSlot, MissionFlowDecodeError,
};
pub use name_parameters::{
    supports_name_opcode, NameDecodeError, NameParameter, NameParameterBackend, NameParameterSlot,
};
pub use pair_parameters::{
    supports_pair_opcode, AsciiPairParameterBackend, PairDecodeError, PairParameter,
    PairParameterBackend, PairParameterSlot,
};
pub use quad_parameters::{
    supports_quad_opcode, AsciiQuadParameterBackend, QuadDecodeError, QuadParameter,
    QuadParameterBackend, QuadParameterSlot,
};
pub use remaining_parameters::{
    supports_remaining_opcode, AsciiRemainingParameterBackend, RemainingDecodeError,
    RemainingParameter, RemainingParameterBackend, RemainingParameterSlot, REMAINING_OPCODE_IDS,
};

fn read_game_clock(clock: &Option<GameClockSource>) -> Result<u32, RuntimeError> {
    clock
        .as_ref()
        .and_then(GameClockSource::read)
        .map(|time| time as u32)
        .ok_or(RuntimeError::Domain("game clock owner unavailable"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeStage {
    Initializing,
    Ready,
    CompileInterrupted,
    ProcessInterrupted,
    DisposalInterrupted,
    Done,
}
/// Allocation does not establish a native reference value. Only reached
/// zero-fill slots become Empty; untouched slots remain explicitly unavailable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeReferenceSlot<T> {
    Uninitialized,
    Empty,
    Reference(T),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeReferenceError {
    Uninitialized,
}
impl<T> RuntimeReferenceSlot<T> {
    pub fn reference(&self) -> Result<Option<&T>, RuntimeReferenceError> {
        match self {
            Self::Uninitialized => Err(RuntimeReferenceError::Uninitialized),
            Self::Empty => Ok(None),
            Self::Reference(value) => Ok(Some(value)),
        }
    }
}
#[derive(Debug, Default)]
pub struct RuntimeFlags {
    pub stop_at_return: bool,
    pub in_block: bool,
    pub block_mode: u8,
}
/// Maximum depth of `gosub_stack` to prevent unbounded recursion growth.
const MAX_GOSUB_DEPTH: usize = 256;

/// Actual runtime owner fields. Scheduler legacy stack projections remain a
/// private compatibility boundary, not a new semantic stack/address API.
#[derive(Debug)]
pub struct RuntimeFields {
    pub flags: RuntimeFlags,
    // Existing scheduler compatibility state is private and in-place. Fresh
    // runtime admits no short-return/saved context; its raw words stay zero.
    scheduler: ResetState,
    pub last_pc: u32,
    pub elapsed: u32,
    pub command_budget_bits: u32,
    pub actor_count: u32,
    pub frame_count: u32,
    pub actors: Option<Box<[RuntimeReferenceSlot<ActorReferenceId>]>>,
    pub frames: Option<Box<[RuntimeReferenceSlot<FrameReferenceId>]>>,
    pub float_count: u32,
    pub floats: Option<Box<[f32]>>,
    pub gosub_stack: Vec<u32>,
    pub command_time: u32,
    pub event_command_time: u32,
    pub event_time: u32,
    game_clock: Option<GameClockSource>,
    random_source: Option<GameRandomSource>,
}
impl RuntimeFields {
    pub fn program_counter(&self) -> u32 {
        self.scheduler.program_counter
    }
    pub fn continuation(&self) -> bool {
        self.scheduler.continuation != 0
    }
}
impl RuntimeView<'_> {
    pub fn program_counter(&self) -> u32 {
        self.scheduler.program_counter
    }
    pub fn set_program_counter(&mut self, value: u32) {
        self.scheduler.program_counter = value;
    }
    pub fn continuation(&self) -> bool {
        self.scheduler.continuation != 0
    }
    pub fn set_continuation(&mut self, value: bool) {
        self.scheduler.continuation = u8::from(value);
    }
}
impl RuntimeFields {
    /// Original `C_program::GetFloatReg` (mafia-re game/mission/C_program.cpp
    /// at pin 113b5b6; FUNCTION: GAME VA 0x46ca80, RVA 0x6ca80): reads float
    /// register `index`. A negative or out-of-range index reads 0.0, as
    /// natively. A missing bank reads 0.0: `DIM_FLT` zero-fills the admitted
    /// bank, so no allocation happens here.
    pub fn get_float_reg(&self, index: i32) -> f32 {
        if index < 0 {
            return 0.0;
        }
        self.floats
            .as_ref()
            .and_then(|bank| bank.get(index as usize).copied())
            .unwrap_or(0.0)
    }

    /// Original `C_program::SetFloatReg` (mafia-re game/mission/C_program.cpp
    /// at pin 113b5b6; FUNCTION: GAME VA 0x46cae0, RVA 0x6cae0): stores float
    /// register `index`. A negative or out-of-range index stores nothing, and
    /// a missing bank stores nothing, as natively.
    pub fn set_float_reg(&mut self, index: i32, value: f32) {
        if index < 0 {
            return;
        }
        if let Some(bank) = self.floats.as_mut() {
            if let Some(slot) = bank.get_mut(index as usize) {
                *slot = value;
            }
        }
    }

    /// Original `C_program::GetFrameReg` (mafia-re game/mission/C_program.cpp
    /// at pin 113b5b6; FUNCTION: GAME VA 0x46caa0, RVA 0x6caa0): reads frame
    /// register `index`. Native null (a negative or out-of-range index, an
    /// empty slot, a missing bank) reads as `None`; a stored reference reads
    /// as `Some`. An uninitialized slot also reads as `None`: `DIM_FRM`
    /// zero-fills the admitted bank (native null), so it is unreachable in
    /// admitted state and disclosed here.
    pub fn get_frame_reg(&self, index: i32) -> Option<FrameReferenceId> {
        if index < 0 {
            return None;
        }
        match self.frames.as_ref()?.get(index as usize)? {
            RuntimeReferenceSlot::Reference(id) => Some(*id),
            RuntimeReferenceSlot::Empty | RuntimeReferenceSlot::Uninitialized => None,
        }
    }

    /// Original `C_program::SetFrameReg` (mafia-re game/mission/C_program.cpp
    /// at pin 113b5b6; FUNCTION: GAME VA 0x46cb00, RVA 0x6cb00): stores frame
    /// register `index`. Native null stores as an empty slot. A negative or
    /// out-of-range index stores nothing, and a missing bank stores nothing,
    /// as natively.
    pub fn set_frame_reg(&mut self, index: i32, frame: Option<FrameReferenceId>) {
        if index < 0 {
            return;
        }
        if let Some(bank) = self.frames.as_mut() {
            if let Some(slot) = bank.get_mut(index as usize) {
                *slot = match frame {
                    Some(id) => RuntimeReferenceSlot::Reference(id),
                    None => RuntimeReferenceSlot::Empty,
                };
            }
        }
    }

    /// Original `C_program::GetActorReg` (mafia-re game/mission/C_program.cpp
    /// at pin 113b5b6; FUNCTION: GAME VA 0x46cac0, RVA 0x6cac0): reads actor
    /// register `index`. Native null (a negative or out-of-range index, an
    /// empty slot, a missing bank) reads as `None`; a stored reference reads
    /// as `Some`. An uninitialized slot also reads as `None`, same admission
    /// as `get_frame_reg`.
    pub fn get_actor_reg(&self, index: i32) -> Option<ActorReferenceId> {
        if index < 0 {
            return None;
        }
        match self.actors.as_ref()?.get(index as usize)? {
            RuntimeReferenceSlot::Reference(id) => Some(*id),
            RuntimeReferenceSlot::Empty | RuntimeReferenceSlot::Uninitialized => None,
        }
    }

    /// Original `C_program::SetActorReg` (mafia-re game/mission/C_program.cpp
    /// at pin 113b5b6; FUNCTION: GAME VA 0x46cb20, RVA 0x6cb20): stores actor
    /// register `index`. Native null stores as an empty slot. A negative or
    /// out-of-range index stores nothing, and a missing bank stores nothing,
    /// as natively.
    pub fn set_actor_reg(&mut self, index: i32, actor: Option<ActorReferenceId>) {
        if index < 0 {
            return;
        }
        if let Some(bank) = self.actors.as_mut() {
            if let Some(slot) = bank.get_mut(index as usize) {
                *slot = match actor {
                    Some(id) => RuntimeReferenceSlot::Reference(id),
                    None => RuntimeReferenceSlot::Empty,
                };
            }
        }
    }

    /// Original `C_program::InvalidateActorReg` (mafia-re
    /// game/mission/C_program.cpp at pin 113b5b6; FUNCTION: GAME VA 0x46cec0,
    /// RVA 0x6cec0): clears every actor register holding `actor` back to the
    /// empty (native null) slot. The native back-to-front order is
    /// unobservable: every match is cleared either way.
    pub fn invalidate_actor_reg(&mut self, actor: ActorReferenceId) {
        if let Some(bank) = self.actors.as_mut() {
            for slot in bank.iter_mut() {
                if *slot == RuntimeReferenceSlot::Reference(actor) {
                    *slot = RuntimeReferenceSlot::Empty;
                }
            }
        }
    }
}

/// Still-unimplemented `C_program` register-adjacent calls. Entries name the
/// original PC addresses; the game actor, saved-code and chunk owners stay
/// outside this contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgramRegistryError {
    Unsupported { entry: u32 },
}

/// `C_program::FindActorLater` 0x46d380.
pub const FIND_ACTOR_LATER_ENTRY: u32 = 0x46d380;
/// `C_program::ClearAfterEnd` 0x46ccf0.
pub const CLEAR_AFTER_END_ENTRY: u32 = 0x46ccf0;
/// `C_program::SaveGameGetSize` 0x46cef0.
pub const PROGRAM_SAVE_GAME_SIZE_ENTRY: u32 = 0x46cef0;
/// `C_program::SaveGameSave` 0x46cf70.
pub const PROGRAM_SAVE_GAME_SAVE_ENTRY: u32 = 0x46cf70;
/// `C_program::SaveGameLoad` 0x46d100.
pub const PROGRAM_SAVE_GAME_LOAD_ENTRY: u32 = 0x46d100;

/// Original `C_program::IsEventID` (mafia-re game/mission/C_program.cpp at pin
/// 113b5b6; FUNCTION: GAME VA 0x46ce70, RVA 0x6ce70): whether the decoded
/// instructions hold an `EVENT` of that id, with its extra parameter. Scans
/// the active instructions back to front; the first hit from the end wins,
/// matching the native `while (i--)` order. Only decoded `EVENT` payloads
/// match (opcode 73, the same gate `try_set_event` uses). Like the native
/// `if (param) *param = p[1]`, a hit always reports the stored extra word
/// (the decoder stores 0 for a parameterless `event <id>`).
pub fn program_is_event_id(instructions: &InstructionStorage, id: i32) -> (bool, Option<i32>) {
    for instruction in instructions.active().iter().rev() {
        if instruction.opcode != 73 {
            continue;
        }
        if let Some(param) = instruction
            .parameter
            .as_ref()
            .and_then(|payload| payload.event_parameter())
        {
            if param.id() == Some(id) {
                return (true, param.extra());
            }
        }
    }
    (false, None)
}

/// Original `C_program::SetAIPriority` (mafia-re game/mission/C_program.h at
/// pin 113b5b6; FUNCTION: GAME VA 0x47b010, RVA 0x7b010): stores the `ai_priority`
/// word. The caller owns the word; this keeps the plain store with no
/// scheduling side effect.
pub fn program_set_ai_priority(slot: &mut f32, priority: f32) {
    *slot = priority;
}

/// Original `C_program::FindActorLater` (mafia-re game/mission/C_program.cpp
/// at pin 113b5b6; FUNCTION: GAME VA 0x46d380, RVA 0x6d380): writes the game's
/// actor of that GUID into the actor register. The game actor-by-GUID owner
/// (`C_game::GetActorFromGUID`) stays outside this contract, so the boundary
/// is explicit.
pub fn program_find_actor_later(_register: i32, _guid: u32) -> Result<(), ProgramRegistryError> {
    Err(ProgramRegistryError::Unsupported {
        entry: FIND_ACTOR_LATER_ENTRY,
    })
}

/// Original `C_program::ClearAfterEnd` (mafia-re game/mission/C_program.cpp at
/// pin 113b5b6; FUNCTION: GAME VA 0x46ccf0, RVA 0x6ccf0): restores the
/// saved-code chain and parks the program's actor. The saved-code chain and
/// the program actor owners stay outside this contract, so the boundary is
/// explicit.
pub fn program_clear_after_end() -> Result<(), ProgramRegistryError> {
    Err(ProgramRegistryError::Unsupported {
        entry: CLEAR_AFTER_END_ENTRY,
    })
}

/// Original `C_program::SaveGameGetSize` (mafia-re game/mission/C_program.cpp
/// at pin 113b5b6; STUB: GAME VA 0x46cef0, RVA 0x6cef0): the original only
/// logs and returns zero. The save-chunk owner stays outside this contract,
/// so the boundary is explicit.
pub fn program_save_game_size() -> Result<u32, ProgramRegistryError> {
    Err(ProgramRegistryError::Unsupported {
        entry: PROGRAM_SAVE_GAME_SIZE_ENTRY,
    })
}

/// Original `C_program::SaveGameSave` (mafia-re game/mission/C_program.cpp at
/// pin 113b5b6; STUB: GAME VA 0x46cf70, RVA 0x6cf70): the original only logs
/// and returns true. The save-chunk owner stays outside this contract, so the
/// boundary is explicit.
pub fn program_save_game_save() -> Result<bool, ProgramRegistryError> {
    Err(ProgramRegistryError::Unsupported {
        entry: PROGRAM_SAVE_GAME_SAVE_ENTRY,
    })
}

/// Original `C_program::SaveGameLoad` (mafia-re game/mission/C_program.cpp at
/// pin 113b5b6; STUB: GAME VA 0x46d100, RVA 0x6d100): the original only logs
/// and returns true. The save-chunk owner stays outside this contract, so the
/// boundary is explicit.
pub fn program_save_game_load() -> Result<bool, ProgramRegistryError> {
    Err(ProgramRegistryError::Unsupported {
        entry: PROGRAM_SAVE_GAME_LOAD_ENTRY,
    })
}
impl RuntimeFields {
    fn initialized() -> Self {
        Self {
            flags: RuntimeFlags::default(),
            scheduler: ResetState {
                program_counter: 0,
                short_stack_begin: 0,
                short_stack_end: 0,
                field_44: 0,
                continuation: 0,
            },
            last_pc: u32::MAX,
            elapsed: 0,
            command_budget_bits: 0x3f000000,
            actor_count: 0,
            frame_count: 0,
            actors: None,
            frames: None,
            float_count: 0,
            floats: None,
            gosub_stack: Vec::new(),
            command_time: 0,
            event_command_time: 0,
            event_time: 0,
            game_clock: None,
            random_source: None,
        }
    }
}
/// Decoded parameter payloads for base opcodes whose original `DecodeParams`
/// arms have exact typed layouts (mafia-re `fe7e746`
/// `game/mission/C_program.cpp`):
/// - `MODEL_PLAYANIM` (124) / `STREAM_CREATE` (181): `S_name_params { int reg; char name[64]; }` (:1081-1097)
/// - `SOUNDFADE` (36) / `STREAM_FADEVOL` (187): `S_fade_params { int value1, value2; float value3, value4; }` (:1372-1383)
/// - `COMPAREOWNERWITHEX` (101): `S_compareowner_params { int value1, value2; char name1[16], name2[16]; }` (:1581-1592)
/// - `POLICEMANAGER_ON` (135): `int[2]` with 0..=2 args defaulting to `(TEXT_ARRESTED=980000, 0)` (:788-803)
/// - `POLICEMANAGER_SETSPEED` (138): `float[2]` (:1384-1393)
/// - `GET_PM_STATE` (175): `int[3]` with third word `1 << clamp(atoi(p[2]), 0, 12)` (:934-950)
/// - `COMPAREACTORS` (308) / `COMPAREFRAMES` (310): `int[3]` (:1311-1321)
/// - `FREERIDE_SCORESET` (365) / `FREERIDE_SCOREADD` (367): `S_operand` (:878-888)
#[derive(Clone, Debug, PartialEq)]
pub enum ExtendedParameter {
    StreamCreate {
        register: i32,
        name: [u8; 64],
        name_len: u8,
    },
    ModelPlayAnim {
        register: i32,
        name: [u8; 64],
        name_len: u8,
    },
    Fade {
        value1: i32,
        value2: i32,
        value3: f32,
        value4: f32,
    },
    CompareOwner {
        value1: i32,
        value2: i32,
        name1: Box<[u8]>,
        name2: Box<[u8]>,
    },
    PoliceManagerOn {
        arrest_text: i32,
        unknown2: i32,
    },
    FloatPair(f32, f32),
    GetPmState {
        actor_reg: i32,
        float_reg: i32,
        mask: u32,
    },
    TripleInt(i32, i32, i32),
    Operand(FlowOperand),
    DebugText {
        text: [u8; 64],
        len: u8,
    },
}

fn supports_extended_opcode(opcode: u32) -> bool {
    matches!(
        opcode,
        36 | 56 | 85 | 101 | 124 | 135 | 138 | 175 | 181 | 187 | 236 | 308 | 310 | 365 | 367
    )
}

fn decode_extended_parameter(
    opcode: u32,
    source: &mut [u8],
) -> Result<Option<ExtendedParameter>, RuntimeError> {
    if matches!(opcode, 56 | 236) {
        let raw_len =
            c_length(source).map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?;
        let mut slice = &source[..raw_len];
        while slice.first().is_some_and(|b| *b == b' ' || *b == b'\t') {
            slice = &slice[1..];
        }
        while slice.last().is_some_and(|b| *b == b' ' || *b == b'\t') {
            slice = &slice[..slice.len() - 1];
        }
        if slice.len() >= 2 && slice[0] == b'"' && slice[slice.len() - 1] == b'"' {
            slice = &slice[1..slice.len() - 1];
        }
        let mut text = [0u8; 64];
        let copy_len = slice.len().min(64);
        text[..copy_len].copy_from_slice(&slice[..copy_len]);
        return Ok(Some(ExtendedParameter::DebugText {
            text,
            len: copy_len as u8,
        }));
    }
    let params =
        extrude_params(source).map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?;
    match opcode {
        124 | 181 => {
            if params.count != 2 {
                return Ok(None);
            }
            let first = params.offsets[0].expect("first token");
            let first_len = c_length(&source[first..])
                .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?;
            let register = ascii_integer_prefix(&source[first..first + first_len])
                .map_err(|error| RuntimeError::Parameter(error.to_string()))?;
            let second = params.offsets[1].expect("second token");
            let Some(range) = extrude_string(&mut source[second..])
                .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
            else {
                return Ok(None);
            };
            if range.len() >= 64 {
                return Err(RuntimeError::Parameter(format!(
                    "opcode {opcode} name length {} exceeds 63 bytes",
                    range.len()
                )));
            }
            let mut name = [0u8; 64];
            name[..range.len()].copy_from_slice(&source[second + range.start..second + range.end]);
            let name_len = range.len() as u8;
            Ok(Some(if opcode == 124 {
                ExtendedParameter::ModelPlayAnim {
                    register,
                    name,
                    name_len,
                }
            } else {
                ExtendedParameter::StreamCreate {
                    register,
                    name,
                    name_len,
                }
            }))
        }
        36 | 187 => {
            if params.count != 4 {
                return Ok(None);
            }
            let tok = |idx: usize| -> Result<&[u8], RuntimeError> {
                let off = params.offsets[idx].expect("counted token");
                let len = c_length(&source[off..])
                    .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?;
                Ok(&source[off..off + len])
            };
            let value1 = ascii_integer_prefix(tok(0)?)
                .map_err(|error| RuntimeError::Parameter(error.to_string()))?;
            let value2 = ascii_integer_prefix(tok(1)?)
                .map_err(|error| RuntimeError::Parameter(error.to_string()))?;
            let value3 = ascii_float_prefix(tok(2)?)
                .map_err(|error| RuntimeError::Parameter(error.to_string()))?;
            let value4 = ascii_float_prefix(tok(3)?)
                .map_err(|error| RuntimeError::Parameter(error.to_string()))?;
            Ok(Some(ExtendedParameter::Fade {
                value1,
                value2,
                value3,
                value4,
            }))
        }
        101 => {
            if params.count != 4 {
                return Ok(None);
            }
            let tok = |idx: usize| -> Result<&[u8], RuntimeError> {
                let off = params.offsets[idx].expect("counted token");
                let len = c_length(&source[off..])
                    .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?;
                Ok(&source[off..off + len])
            };
            let label1 = tok(2)?;
            let label2 = tok(3)?;
            if label1.len() > 15 || label2.len() > 15 {
                return Ok(None);
            }
            let value1 = ascii_integer_prefix(tok(0)?)
                .map_err(|error| RuntimeError::Parameter(error.to_string()))?;
            let value2 = ascii_integer_prefix(tok(1)?)
                .map_err(|error| RuntimeError::Parameter(error.to_string()))?;
            Ok(Some(ExtendedParameter::CompareOwner {
                value1,
                value2,
                name1: label1.into(),
                name2: label2.into(),
            }))
        }
        135 => {
            // C_program.cpp:788-803: num in 0..=2, defaults (TEXT_ARRESTED=980000, 0).
            if params.count > 2 {
                return Ok(None);
            }
            let arrest_text = if params.count > 0 {
                let off = params.offsets[0].expect("first token");
                let len = c_length(&source[off..])
                    .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?;
                ascii_integer_prefix(&source[off..off + len])
                    .map_err(|error| RuntimeError::Parameter(error.to_string()))?
            } else {
                980_000
            };
            let unknown2 = if params.count > 1 {
                let off = params.offsets[1].expect("second token");
                let len = c_length(&source[off..])
                    .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?;
                ascii_integer_prefix(&source[off..off + len])
                    .map_err(|error| RuntimeError::Parameter(error.to_string()))?
            } else {
                0
            };
            Ok(Some(ExtendedParameter::PoliceManagerOn {
                arrest_text,
                unknown2,
            }))
        }
        138 => {
            // C_program.cpp:1384-1393: float[2] speed limits in km/h.
            if params.count != 2 {
                return Ok(None);
            }
            let tok = |idx: usize| -> Result<&[u8], RuntimeError> {
                let off = params.offsets[idx].expect("counted token");
                let len = c_length(&source[off..])
                    .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?;
                Ok(&source[off..off + len])
            };
            let first = ascii_float_prefix(tok(0)?)
                .map_err(|error| RuntimeError::Parameter(error.to_string()))?;
            let second = ascii_float_prefix(tok(1)?)
                .map_err(|error| RuntimeError::Parameter(error.to_string()))?;
            Ok(Some(ExtendedParameter::FloatPair(first, second)))
        }
        175 => {
            // C_program.cpp:934-950: int[3] with bit clamped to 0..=12, stored as 1 << bit.
            if params.count != 3 {
                return Ok(None);
            }
            let tok = |idx: usize| -> Result<&[u8], RuntimeError> {
                let off = params.offsets[idx].expect("counted token");
                let len = c_length(&source[off..])
                    .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?;
                Ok(&source[off..off + len])
            };
            let actor_reg = ascii_integer_prefix(tok(0)?)
                .map_err(|error| RuntimeError::Parameter(error.to_string()))?;
            let float_reg = ascii_integer_prefix(tok(1)?)
                .map_err(|error| RuntimeError::Parameter(error.to_string()))?;
            let bit = ascii_integer_prefix(tok(2)?)
                .map_err(|error| RuntimeError::Parameter(error.to_string()))?
                .clamp(0, 12);
            Ok(Some(ExtendedParameter::GetPmState {
                actor_reg,
                float_reg,
                mask: 1u32 << (bit as u32),
            }))
        }
        308 | 310 => {
            // C_program.cpp:1311-1321: int[3] for COMPAREACTORS / COMPAREFRAMES.
            if params.count != 3 {
                return Ok(None);
            }
            let tok = |idx: usize| -> Result<&[u8], RuntimeError> {
                let off = params.offsets[idx].expect("counted token");
                let len = c_length(&source[off..])
                    .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?;
                Ok(&source[off..off + len])
            };
            let v0 = ascii_integer_prefix(tok(0)?)
                .map_err(|error| RuntimeError::Parameter(error.to_string()))?;
            let v1 = ascii_integer_prefix(tok(1)?)
                .map_err(|error| RuntimeError::Parameter(error.to_string()))?;
            let v2 = ascii_integer_prefix(tok(2)?)
                .map_err(|error| RuntimeError::Parameter(error.to_string()))?;
            Ok(Some(ExtendedParameter::TripleInt(v0, v1, v2)))
        }
        85 | 365 | 367 => {
            // C_program.cpp:878-888: S_operand for SETMISSIONNUMBER / FREERIDE_SCORESET / FREERIDE_SCOREADD.
            if params.count != 1 {
                return Ok(None);
            }
            let first = params.offsets[0].expect("first token");
            let Some(operand) = flow_parameters::decode_flow_operand(&mut source[first..])
                .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
            else {
                return Ok(None);
            };
            Ok(Some(ExtendedParameter::Operand(operand)))
        }
        _ => Err(RuntimeError::UnsupportedParameters(opcode)),
    }
}

/// The payload is owned once by its instruction, including a pending compile.
/// A named payload cannot also masquerade as a scalar allocation.
#[derive(Debug)]
pub enum InstructionParameter {
    Scalar(ScalarParameterSlot),
    Name(NameParameterSlot),
    Pair(PairParameterSlot),
    Flow(FlowParameterSlot),
    Entity(EntityParameterSlot),
    Event(EventParameterSlot),
    SetEvent(SetEventParameterSlot),
    DetectorSignal(DetectorSignalParameterSlot),
    GetActorsDist(GetActorsDistParameterSlot),
    HumanProperty(HumanPropertyParameterSlot),
    HumanTalk(HumanTalkParameterSlot),
    EndOfMission(EndOfMissionParameterSlot),
    ChangeMission(ChangeMissionParameterSlot),
    Remaining(RemainingParameterSlot),
    Quad(QuadParameterSlot),
    ActState(ActStateParameterSlot),
    Block(BlockParameterSlot),
    IfFlt(IfFltParameterSlot),
    Extended(Option<ExtendedParameter>),
}
impl InstructionParameter {
    /// Scalar-only accessor retained for existing runtime diagnostics.
    pub fn parameter(&self) -> Option<&ScalarParameter> {
        match self {
            Self::Scalar(slot) => slot.parameter(),
            _ => None,
        }
    }
    pub fn name_parameter(&self) -> Option<&NameParameter> {
        match self {
            Self::Name(slot) => slot.parameter(),
            _ => None,
        }
    }
    pub fn pair_parameter(&self) -> Option<&PairParameter> {
        match self {
            Self::Pair(slot) => slot.parameter(),
            _ => None,
        }
    }
    pub fn flow_parameter(&self) -> Option<&FlowParameter> {
        match self {
            Self::Flow(slot) => slot.parameter(),
            _ => None,
        }
    }
    pub fn entity_parameter(&self) -> Option<&EntityParameter> {
        match self {
            Self::Entity(slot) => slot.parameter(),
            _ => None,
        }
    }
    pub fn event_parameter(&self) -> Option<&EventParameter> {
        match self {
            Self::Event(slot) => slot.parameter(),
            _ => None,
        }
    }
    pub fn set_event_parameter(&self) -> Option<&SetEventParameter> {
        match self {
            Self::SetEvent(slot) => slot.parameter(),
            _ => None,
        }
    }
    pub fn detector_signal_parameter(&self) -> Option<&DetectorSignalParameter> {
        match self {
            Self::DetectorSignal(slot) => slot.parameter(),
            _ => None,
        }
    }
    pub fn getactorsdist_parameter(&self) -> Option<&GetActorsDistParameter> {
        match self {
            Self::GetActorsDist(slot) => slot.parameter(),
            _ => None,
        }
    }
    pub fn human_property_parameter(&self) -> Option<&HumanPropertyParameter> {
        match self {
            Self::HumanProperty(slot) => slot.parameter(),
            _ => None,
        }
    }
    pub fn human_talk_parameter(&self) -> Option<&HumanTalkParameter> {
        match self {
            Self::HumanTalk(slot) => slot.parameter(),
            _ => None,
        }
    }
    pub fn human_talk_parameter_mut(&mut self) -> Option<&mut HumanTalkParameter> {
        match self {
            Self::HumanTalk(slot) => slot.parameter_mut(),
            _ => None,
        }
    }
    pub fn end_of_mission_parameter(&self) -> Option<&EndOfMissionParameter> {
        match self {
            Self::EndOfMission(slot) => slot.parameter(),
            _ => None,
        }
    }
    pub fn change_mission_parameter(&self) -> Option<&ChangeMissionParameter> {
        match self {
            Self::ChangeMission(slot) => slot.parameter(),
            _ => None,
        }
    }
    pub fn remaining_parameter(&self) -> Option<&RemainingParameter> {
        match self {
            Self::Remaining(slot) => slot.parameter(),
            _ => None,
        }
    }
    pub fn quad_parameter(&self) -> Option<&QuadParameter> {
        match self {
            Self::Quad(slot) => slot.parameter(),
            _ => None,
        }
    }
    pub fn act_state_parameter(&self) -> Option<&ActStateParameter> {
        match self {
            Self::ActState(slot) => slot.parameter(),
            _ => None,
        }
    }
    pub fn block_parameter(&self) -> Option<&BlockParameter> {
        match self {
            Self::Block(slot) => slot.parameter(),
            _ => None,
        }
    }
    pub fn ifflt_parameter(&self) -> Option<&IfFltParameter> {
        match self {
            Self::IfFlt(slot) => slot.parameter(),
            _ => None,
        }
    }
    pub fn extended_parameter(&self) -> Option<&ExtendedParameter> {
        match self {
            Self::Extended(param) => param.as_ref(),
            _ => None,
        }
    }
}
#[derive(Debug)]
pub struct OwnedInstruction {
    pub opcode: u32,
    pub parameter: Option<InstructionParameter>,
}
#[derive(Debug, Default)]
pub struct InstructionStorage {
    records: Vec<OwnedInstruction>,
    logical_end: usize,
    native_capacity: usize,
}
impl InstructionStorage {
    pub fn active(&self) -> &[OwnedInstruction] {
        &self.records[..self.logical_end]
    }
    pub fn capacity(&self) -> usize {
        self.native_capacity
    }
}
#[derive(Debug)]
pub struct ProgramRuntime {
    waiting_for_global: std::sync::Weak<()>,
    pub stage: RuntimeStage,
    pub fields: RuntimeFields,
    pub instructions: InstructionStorage,
    pub working_source: Option<Vec<u8>>,
    pub pending: Option<OwnedInstruction>,
    pub diagnostic: CompileDiagnostic,
    pub compile_progress: Option<CompileProgress>,
}
/// Resolved target for `ENEMY_LOOKTO` (`0x1003`) and `HUMAN_LOOKTOACTOR` (`82`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptLookTarget {
    Actor(ActorReferenceId),
    Frame(FrameReferenceId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeEffect {
    AllocateWorkingSource(usize),
    ReleaseWorkingSource,
    AllocateScalar,
    ConvertScalar,
    AllocateName,
    ConvertNameRegister,
    ReleaseName(u32),
    AllocatePair,
    ConvertPair(usize),
    ReleasePair(u32),
    AllocateQuad,
    ConvertQuad(usize),
    ReleaseQuad(u32),
    AllocateActState,
    ConvertActStateActor,
    ConvertActState,
    ReleaseActState(u32),
    AllocateBlock,
    ReleaseBlock(u32),
    AllocateIfFlt,
    ConvertIfFlt(usize),
    ReleaseIfFlt(u32),
    AllocateEvent,
    ConvertEventId,
    ConvertEventExtra,
    ReleaseEvent(u32),
    AllocateSetEvent,
    ConvertSetEventRegister,
    ConvertSetEventId,
    ReleaseSetEvent(u32),
    AllocateDetectorSignal,
    ConvertDetectorSignalRegister,
    ReleaseDetectorSignal(u32),
    AllocateGetActorsDist,
    ConvertGetActorsDist(usize),
    ReleaseGetActorsDist(u32),
    /// POLICEMANAGER_ADD (136): registers the resolved human (and optional car)
    /// with `C_shvestky::AddPerson` (GAME `0x49c7e0`, `C_program.cpp:5060-5078`).
    PoliceManagerAdd {
        human: u32,
        car: Option<u32>,
    },
    /// POLICEMANAGER_DEL (137): removes the resolved human from
    /// `C_shvestky::DelPerson` (GAME `0x49ca50`, `C_program.cpp:5079-5094`).
    PoliceManagerDel(u32),
    /// POLICEMANAGER_SETSPEED (138): stores `(limit, arrest)` m/s on
    /// `C_shvestky::SetSpeed` (GAME `0x47b4f0`, `C_program.cpp:5817-5823`).
    PoliceManagerSetSpeed {
        limit_bits: u32,
        arrest_bits: u32,
    },
    /// GET_PM_STATE (175): writes `1.0` into `float_register` when
    /// `GetHumanStatus(human) & mask != 0` (`C_program.cpp:5447-5459`).
    GetPoliceHumanStatusBit {
        human: u32,
        float_register: usize,
        mask: u32,
    },
    /// GET_PM_CRASHTIME (176): writes `GetCrashTime(human)` into `float_register`
    /// (`C_program.cpp:5460-5471`).
    GetPoliceCrashTime {
        human: u32,
        float_register: usize,
    },
    /// GET_PM_FIRETIME (177): writes `GetFireTime(human)` into `float_register`
    /// (`C_program.cpp:5887-5899`).
    GetPoliceFireTime {
        human: u32,
        float_register: usize,
    },
    /// GET_PM_HUMANSTATE (179): writes `JakPicusNaTomJest(human)` into `float_register`
    /// (`C_program.cpp:7965-7977`).
    GetPoliceHumanState {
        human: u32,
        float_register: usize,
    },
    /// SETMISSIONNAMEID (121): `mafiaLoadSave.SetMissionNameID(id)` (`C_program.cpp:4823-4825`).
    SetMissionNameId(u32),
    /// GETACTIVEPLAYER (211): writes `act_mission->GetGame()->GetPlayer()` into
    /// `actor_register` (`C_program.cpp:5830-5837`).
    GetActivePlayer(usize),
    /// ENABLEMAP (313): `mafiaIndicators.MapEnable(on)` (`C_program.cpp:7010-7012`).
    HudEnableMap(bool),
    /// PM_SHOWSYMBOL (332): shows or hides HUD police symbol when police manager
    /// is inactive (`C_program.cpp:7214-7255`).
    PmShowSymbol(i32),
    /// PM_SHOWPROGRESS (333): toggles `INDF_PROGRESS` when police manager is
    /// inactive (`C_program.cpp:7256-7263`).
    PmShowProgress(bool),
    /// PM_SETPROGRESS (334): stores clamped progress `[0.0, 1.0]` when police
    /// manager is inactive (`C_program.cpp:7264-7278`).
    PmSetProgress(u32),
    /// WEATHER_PREPAREBUFFER (350): `SetWeatherBuffer(value)` (`C_program.cpp:7442-7444`).
    WeatherPrepareBuffer(i32),
    /// FREERIDE_SCOREON (364): `ScoreSetOn(on)` (`C_program.cpp:7578-7580`).
    FreerideScoreOn(bool),
    /// FREERIDE_SCORESET (365): `ScoreSet(value)` (`C_program.cpp:7589-7600`).
    FreerideScoreSet(i32),
    /// FREERIDE_SCOREGET (366): writes `GetScore()` into `float_register`
    /// (`C_program.cpp:7581-7588`).
    FreerideScoreGet(usize),
    /// FREERIDE_SCOREADD (367): `ScoreSet(GetScore() + delta)` (`C_program.cpp:7601-7611`).
    FreerideScoreAdd(i32),
    /// TIMER_GETINTERVAL (370): writes `TimerGetInterval` (or `0.0` if hidden)
    /// into `float_register` (`C_program.cpp:7636-7651`).
    TimerGetInterval(usize),
    /// TIMER_SETINTERVAL (371): `TimerSetInterval(interval)` when `INDF_TIMER`
    /// is shown (`C_program.cpp:7652-7661`).
    TimerSetInterval(u32),
    /// GETLASTSAVENUM (388): writes `SaveGameGetSelectedNumber()` into
    /// `float_register` (`C_program.cpp:7887-7894`).
    GetLastSaveNum(usize),
    /// DETECTOR_WAITFORUSE (32) (`C_detector.cpp:453-459`, `CreateUO` `0x433b80`):
    /// registers a detector waiting for player use `(actor, action, in_sector)`.
    /// Leaving `fields.scheduler.program_counter` unchanged parks the detector
    /// (`ACTSTATE_INACTIVE`); advancing it consumes a fired use trigger.
    DetectorWaitForUse {
        actor: ActorReferenceId,
        action: i32,
        in_sector: bool,
    },
    /// HUMAN_SET8SLOT (99) (`C_program.cpp:4396-4409`): toggles whether a
    /// resolved human actor may carry a big weapon in slot 8
    /// (`inventory.SetCanHaveBigWeapon(enabled, &items)`).
    HumanSet8Slot {
        human: u32,
        enabled: bool,
    },
    /// HUMAN_HOLSTER (118) (`C_program.cpp:4800-4807`): holsters the resolved
    /// human actor's active weapon (`C_human::Do_Holster`).
    HumanHolster(u32),
    /// GETMISSIONNUMBER (84) (`C_program.cpp:4153-4160`): writes
    /// `act_mission->GetMissionNumber()` into `float_register`.
    GetMissionNumber(usize),
    /// FRM_SETPOS (250) (`C_program.cpp:6312-6325`): updates the resolved
    /// frame's local position from three consecutive float registers.
    FrameSetPos {
        frame: FrameReferenceId,
        pos_bits: [u32; 3],
    },
    /// mafiaIndicators.FadeInOut(fade to dark, time ms, colour 0) (ZATMYSE).
    HudFadeInOut(bool, u32),
    /// mafiaIndicators.PlayerSetLives(lives).
    HudPlayerLives(u32),
    /// mafiaIndicators.PlayerSetWingmanName(slot, name).
    HudWingmanName(u32, u32),
    /// mafiaIndicators.PlayerSetWingmanLives(slot, lives).
    HudWingmanLives(u32, u32),
    /// mafiaIndicators.AddFlags(flags).
    HudAddFlags(u32),
    AllocateHumanProperty,
    ConvertHumanProperty(usize),
    ReleaseHumanProperty(u32),
    AllocateHumanTalk,
    ConvertHumanTalk(usize),
    ReleaseHumanTalk(u32),
    AllocateEndOfMission,
    ConvertEndOfMission(usize),
    ReleaseEndOfMission(u32),
    AllocateChangeMission,
    ReleaseChangeMission(u32),
    AllocateRemaining(usize),
    ConvertRemaining(usize),
    ReleaseRemaining(u32),
    AllocateFlow,
    ConvertFlowOperand(usize),
    ReleaseFlow(u32),
    AllocateRecords(usize),
    ReleaseOldRecordBacking,
    ReleaseScalar(u32),
    ReleaseActors,
    ReleaseFrames,
    AllocateActors(u32),
    AllocateFrames(u32),
    AllocateFloats(u32),
    ReleaseFloats,
    /// Game night-mission latch (`GAME_NIGHTMISSION` 81): true when the
    /// command's integer operand is nonzero, matching
    /// `SetNightMission(*(int *)params != 0)`. Unlike the allocation
    /// lifecycle variants above, this carries game state to the backend;
    /// a backend without game ownership records it without applying.
    SetNightMission(bool),
    /// Light-cache system switch (`USE_LIGHTCACHE` 180): matches
    /// `C_game::UseLightCacheSystem()` with no operands. REA Ghidra
    /// `ev_1dd1161a…` (24 instructions, 0 params, 1 callee) recovers the
    /// body: copy the game word at +0x16C to +0x170, store -1 at +0x178,
    /// then call `RecomputeLightCache` 0x5b5d40. That callee (REA
    /// `ev_a85d8749…`, 99 instructions) treats +0x16C/+0x170 as begin/end
    /// of a frame-pointer array: with a nonempty array it sets +0x178 to
    /// 0x7E7, refreshes stale world matrices (flag 0x20 at +0xAC), and
    /// switches each frame on/off by camera distance against its +0x16C
    /// range plus the camera +0x148 range plus 15.0, then stores -1 back.
    /// The backend records the request; the frame array, state words and
    /// culling pass belong to a future game owner and stay open.
    UseLightCache,
    /// City-traffic visibility latch (`SETCITYTRAFFICVISIBLE` 213): true when
    /// the command's integer operand is nonzero, matching
    /// `SetTrafficVisible(p[0] != 0)` (mafia-re 113b5b6
    /// game/mission/C_program.cpp:5677, C_game::SetTrafficVisible GAME
    /// 0x5a8470 STUB). A backend without game ownership records it without
    /// applying; the traffic_generator visible flag is the future owner.
    SetCityTrafficVisible(bool),
    /// Animation preload clear (`NOANIMPRELOAD` 307): matches
    /// `SetAnimPreload(false)` (mafia-re 113b5b6
    /// game/mission/C_program.cpp:6766, C_game::SetAnimPreload GAME 0x47b690).
    /// A backend without game ownership records it without applying; the
    /// animation_catalog preload flag is the future owner.
    DisableAnimPreload,
    /// Timer start (`TIMERON` 50): matches `TimerSetTime(p[0..2])`,
    /// `TimerSetInterval(p[3])`, `AddFlags(INDF_TIMER)` and
    /// `C_traffic_generator::ZrusVsechnyMavajici()` (mafia-re fe7e746
    /// game/mission/C_program.cpp:3547-3555). Carries the raw hour,
    /// minute, second and interval words; the HUD countdown display
    /// stays deferred.
    TimerOn(u32, u32, u32, u32),
    /// Mission objective staging (`MISSION_OBJECTIVES` 164): matches
    /// `ObjectivesAdd(*(int *)params)` (mafia-re 113b5b6
    /// game/mission/C_program.cpp:5164-5166, `G_LoadSaveClass::ObjectivesAdd`
    /// GAME 0x60b6c0). Carries the raw integer id; the cast to the objective
    /// word matches the native pass-by-value conversion.
    MissionObjectivesAdd(i32),
    /// Mission objective removal (`MISSION_OBJECTIVESREMOVE` 165): matches
    /// `ObjectivesRemove(*(int *)params)` (mafia-re 113b5b6
    /// game/mission/C_program.cpp:5167-5169,
    /// `G_LoadSaveClass::ObjectivesRemove` GAME 0x60b8a0). Carries the raw
    /// integer id.
    MissionObjectivesRemove(i32),
    /// Mission objective reset (`MISSION_OBJECTIVESCLEAR` 166): matches
    /// `ObjectivesClear()` (mafia-re 113b5b6
    /// game/mission/C_program.cpp:5170-5172, `G_LoadSaveClass::ObjectivesClear`
    /// GAME 0x60b690). No operands.
    MissionObjectivesClear,
    /// Mission 6 race initialization (`RACING_MISSION6_INIT` 167): matches
    /// `RacingMisse06(p[0], p[1], p[2], p[3])` (mafia-re
    /// game/mission/C_program.cpp:5618-5624; GAME 0x549d00).
    RacingMission6Init {
        laps: u32,
        opponents: u32,
        circuit: u32,
        car_id: u32,
    },
    /// Intro subtitle staging (`INTRO_SUBTITLE_ADD` 239): matches
    /// `IntroSubtitlesAdd(p[0], p[1])` (mafia-re 113b5b6
    /// game/mission/C_program.cpp:6033-6039). Carries the raw integer pair;
    /// HUD display stays deferred.
    IntroSubtitleAdd(u32, u32),
    /// Simple subtitle staging (`SUBTITLE_ADD` 240): matches
    /// `IntroSubtitlesAddSimple(*(int *)params)` (mafia-re 113b5b6
    /// game/mission/C_program.cpp:7554-7557). Carries the raw integer id.
    SubtitleAdd(u32),
    /// Stream play request (`STREAM_PLAY` 183): matches
    /// `GetIShow((int)float_regs[i])->Play()` with the music-volume,
    /// stored-volume and city-music follow-ups (mafia-re fe7e746
    /// game/mission/C_program.cpp:5301-5314). Carries the resolved integer
    /// show handle, not the float register. A missing show advances
    /// silently through the backend (native null guard); a live show
    /// needs the stream-audio application and stays deferred.
    PlayStream(i32),
    /// Script autosave request (`AUTOSAVEGAME` 129 / `AUTOSAVEGAMEFULL` 130):
    /// matches `mafiaLoadSave.SaveGameFromScript(p[0], full, p[1] != 0)`
    /// (mafia-re fe7e746 game/mission/C_program.cpp:4953-4964; GAME 0x6072f0).
    AutoSaveGame {
        slot: u32,
        full: bool,
        message: bool,
    },
    /// Stream create & open request (`STREAM_CREATE` 181): matches
    /// `show = CreateIShow(0); float_regs[reg] = (float)show; OpenIShow(name, show)`
    /// (mafia-re fe7e746 game/mission/C_program.cpp:5475-5485; GAME 0x5b5e90/0x5b6110).
    CreateStream {
        register: usize,
        name: [u8; 64],
        name_len: u8,
    },
    /// Model animation playback request (`MODEL_PLAYANIM` 124): matches
    /// `anim_cache.Create(name); anim->SetOptions(I3DANIMOP_LOOP);
    /// model->SetAnimation(anim, 0, 1.0f, I3DANIMOP_NONE);
    /// act_mission->AddAnimModel(model, true)`
    /// (mafia-re game/mission/C_program.cpp:5134-5152).
    ModelPlayAnim {
        frame_identity: u32,
        name: [u8; 64],
        name_len: u8,
    },
    /// Stream pause (`STREAM_PAUSE` 184, `C_program.cpp:5502-5512`).
    PauseStream(i32),
    /// Stream stop & rewind (`STREAM_STOP` 185, `C_program.cpp:5513-5526`).
    StopStream(i32),
    /// Stream destroy (`STREAM_DESTROY` 186, `C_program.cpp:5527-5533`; GAME 0x5b62c0).
    DestroyStream(i32),
    /// Stream volume fade (`STREAM_FADEVOL` 187, `C_program.cpp:5560-5566`; GAME 0x5b6710).
    FadeStream {
        handle: i32,
        from_bits: u32,
        to_bits: u32,
        time_ms: i32,
    },
    /// Stream loop switch (`STREAM_SETLOOP` 188, `C_program.cpp:5567-5573`; GAME 0x5b6580).
    LoopStream {
        handle: i32,
        looping: bool,
    },
    /// Police manager activation (`POLICEMANAGER_ON` 135, `C_program.cpp:5053-5058`;
    /// `C_shvestky::SetActive(true, arrest_text, unknown2)`, GAME 0x49b860).
    PoliceManagerOn {
        arrest_text: u32,
        unknown2: bool,
    },
    /// Timer off (`TIMEROFF` 51, `C_program.cpp:3729-3731`:
    /// `mafiaIndicators.RemoveFlags(INDF_TIMER)`).
    TimerOff,
    /// Clear differences (`CLEARDIFFERENCES` 69, `C_program.cpp:3967-3969`:
    /// `act_mission->GetGame()->SetClearDiffData()`).
    ClearDifferences,
    /// City music pause toggle (`CITYMUSIC_OFF` 318 -> `true`,
    /// `CITYMUSIC_ON` 319 -> `false`; `C_program.cpp:7046-7051`, GAME 0x5ae300).
    CityMusicPaused(bool),
    /// Sound volume fade (`SOUNDFADE` 36, `C_program.cpp:3735-3752`).
    SoundFade {
        frame: Option<FrameReferenceId>,
        duration_ms: i32,
        from_bits: u32,
        to_bits: u32,
    },
    /// Mission end (`ENDOFMISSION` 37, `C_program.cpp:4927-4972`).
    EndOfMission {
        status: i32,
        text_id: i32,
        sound_name: [u8; 64],
        sound_name_len: u8,
    },
    /// Mission transition (`CHANGE_MISSION` 52, `C_program.cpp:3791-3835`).
    /// `names[..mission_len]` holds the target mission name and
    /// `names[mission_len..mission_len + entry_len]` holds the optional entry frame.
    ChangeMission {
        names: [u8; 64],
        mission_len: u8,
        entry_len: u8,
        speed_bits: u32,
    },
    /// Difference file load request (`LOADDIFFERENCES` 68, `C_program.cpp:4059`).
    LoadDifferences {
        path: [u8; 64],
        path_len: u8,
    },
    /// Staged human speech (`HUMAN_TALK` 132, `C_program.cpp:5230-5252`).
    HumanTalk {
        actor: Option<ActorReferenceId>,
        speech_id: u32,
        kind: i32,
    },
    /// Compass destination update (`SETCOMPASS` 30, `C_program.cpp:3582-3595`).
    SetCompass(Option<FrameReferenceId>),
    /// Debug text / marker (`DEBUG_TEXT` 56, `[DEBUG_ME]` 236).
    DebugText {
        opcode: u32,
        text: [u8; 64],
        len: u8,
    },
    /// Console text ID (`CONSOLE_ADDTEXT` 217, `C_program.cpp:6173`).
    ConsoleAddText(u32),
    /// Mission number store (`SETMISSIONNUMBER` 85, `C_program.cpp:4293`).
    SetMissionNumber(i32),
    /// Model animation stop (`MODEL_STOPANIM` 125, `C_program.cpp:5153`).
    ModelStopAnim(FrameReferenceId),
    /// Entity waypoint move (`ENEMY_MOVE` 0x1000, `jp_ai_entity.cpp:9848`).
    EntityMove {
        actor: ActorReferenceId,
        node_id: i32,
        run: bool,
    },
    /// Entity animation playback (`ENEMY_PLAYANIM` 0x1001, `jp_ai_entity.cpp:9907`).
    EntityPlayAnim {
        actor: ActorReferenceId,
        name: [u8; 56],
        name_len: u8,
        simple: bool,
    },
    /// Entity AI state lock (`ENEMY_LOCKSTATE` 0x1026, `jp_ai_entity.cpp:11156`).
    EntityLockState {
        actor: ActorReferenceId,
        state: u32,
        substate: u32,
        lock_mode: u8,
        time_bits: u32,
    },
    /// Entity AI group creation (`ENEMY_GROUP_NEW` 0x102a, `jp_ai_entity.cpp:11264`).
    EntityGroupNew {
        actor: ActorReferenceId,
        float_register: usize,
    },
    /// Entity look-at target (`ENEMY_LOOKTO` 0x1003, `jp_ai_entity.cpp:9956`).
    EntityLookTo {
        actor: ActorReferenceId,
        target: Option<ScriptLookTarget>,
    },
    /// Entity AI group membership (`ENEMY_GROUP_ADD` 0x102b, `jp_ai_entity.cpp:11294`).
    EntityGroupAdd {
        actor: ActorReferenceId,
        group_id: u32,
        member: Option<ActorReferenceId>,
        priority: i32,
    },
    /// Entity car-approach and seat intent (`ENEMY_MOVE_TO_CAR` 0x100b, `jp_ai_entity.cpp:10228`).
    EntityMoveToCar {
        actor: ActorReferenceId,
        car: Option<ActorReferenceId>,
        seat: i32,
        run: bool,
    },
    /// Human mortality latch (`HUMAN_CANDIE` 352, `C_program.cpp:7470`).
    HumanCanDie {
        actor: Option<ActorReferenceId>,
        can_die: bool,
    },
    /// Human look-at-actor intent (`HUMAN_LOOKTOACTOR` 82, `C_program.cpp:4197`).
    HumanLookToActor {
        actor: ActorReferenceId,
        target: Option<ActorReferenceId>,
    },
    /// Particle emission request (`EMITPARTICLE` 113, `C_program.cpp:4864`).
    EmitParticle {
        particle_id: i32,
        target_frame: Option<FrameReferenceId>,
        count: i32,
    },
    /// Forced car seating (`HUMAN_FORCE_SETTOCAR` 106, `C_program.cpp:4621`).
    HumanForceSetToCar {
        human: Option<ActorReferenceId>,
        car: Option<ActorReferenceId>,
        seat: i32,
    },
    /// Clear queued cutscene recording actor bindings (`RECCLEAR` 42).
    RecClear,
    /// Queue an actor binding for the next `RECLOAD` (`RECADDACTOR` 43).
    RecAddActor {
        actor: ActorReferenceId,
        name: [u8; 48],
        name_len: u8,
    },
    /// Load a partial actor recording file (`RECLOAD` 44).
    RecLoad {
        name: [u8; 48],
        name_len: u8,
    },
    /// Load and start a full cutscene recording (`RECLOADFULL` 45).
    RecLoadFull {
        name: [u8; 48],
        name_len: u8,
    },
    /// Stop and unload the active cutscene recording (`RECUNLOAD` 47).
    RecUnload,
    /// Begin a dialogue camera session (`DIALOG_BEGIN` 78).
    DialogBegin {
        left_actor: Option<ActorReferenceId>,
        right_actor: Option<ActorReferenceId>,
        raw: [i32; 2],
    },
    /// End the active dialogue camera session (`DIALOG_END` 79).
    DialogEnd,
    /// Switch dialogue camera focus/mode (`DIALOG_CAMSWITCH` 80).
    DialogCamSwitch {
        actor: Option<ActorReferenceId>,
        mode: i32,
    },
}
/// Required external allocation boundary, borrowing actual fields at the call.
/// The runtime itself owns actual Rust allocations and performs release only
/// after callback success. No native allocator-pointer/layout equivalence.
/// This restricted backend cannot retire an instruction during its own borrow.
pub struct RuntimeView<'a> {
    pub flags: &'a mut RuntimeFlags,
    scheduler: &'a mut ResetState,
    pub last_pc: &'a mut u32,
    pub elapsed: &'a mut u32,
    pub command_budget_bits: &'a mut u32,
    pub actor_count: &'a mut u32,
    pub frame_count: &'a mut u32,
    pub actors: &'a mut Option<Box<[RuntimeReferenceSlot<ActorReferenceId>]>>,
    pub frames: &'a mut Option<Box<[RuntimeReferenceSlot<FrameReferenceId>]>>,
    pub float_count: &'a mut u32,
    pub floats: &'a mut Option<Box<[f32]>>,
    pub gosub_stack: &'a mut Vec<u32>,
    pub command_time: &'a mut u32,
    pub event_command_time: &'a mut u32,
    pub event_time: &'a mut u32,
}
impl RuntimeFields {
    fn view(&mut self) -> RuntimeView<'_> {
        RuntimeView {
            flags: &mut self.flags,
            scheduler: &mut self.scheduler,
            last_pc: &mut self.last_pc,
            elapsed: &mut self.elapsed,
            command_budget_bits: &mut self.command_budget_bits,
            actor_count: &mut self.actor_count,
            frame_count: &mut self.frame_count,
            actors: &mut self.actors,
            frames: &mut self.frames,
            float_count: &mut self.float_count,
            floats: &mut self.floats,
            gosub_stack: &mut self.gosub_stack,
            command_time: &mut self.command_time,
            event_command_time: &mut self.event_command_time,
            event_time: &mut self.event_time,
        }
    }
}
pub trait RuntimeBackend {
    /// A retained shared stream; absent owners fail only when RND reaches a draw.
    fn random_source(&self) -> Option<GameRandomSource> {
        None
    }

    /// Bind a live game clock at Init. Allocation-only backends may omit it;
    /// reached time operations refuse rather than invent program-local time.
    fn game_clock(&self) -> Option<GameClockSource> {
        None
    }
    /// Whether this backend owns cutscene (`RECCLEAR`..`RECUNLOAD`) and
    /// dialogue camera (`DIALOG_BEGIN`..`DIALOG_CAMSWITCH`) effect staging.
    fn supports_cutscene_and_dialog_effects(&self) -> bool {
        false
    }
    /// Whether a cutscene recording is currently playing (polled by `RECWAITFOREND`).
    fn cutscene_is_playing(&self) -> bool {
        false
    }
    fn set_traffic_sector_sound(&mut self, _name: &[u8]) -> Result<(), RuntimeError> {
        Err(RuntimeError::Domain(
            "traffic sector sound owner unavailable",
        ))
    }
    fn freeride_traffic_setup(&mut self) -> Result<(), RuntimeError> {
        Err(RuntimeError::Domain(
            "freeride traffic setup owner unavailable",
        ))
    }
    fn effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        published: Option<&ScalarParameter>,
    ) -> Result<(), String>;
    /// The game's `act_state_changed` (C_game +0x10c, mafia-re c894500
    /// game/mission/game.h:458), which `C_actor::SetActState` (GAME
    /// 0x406da0) raises. Backends without a game owner lend none; a reached
    /// store then refuses instead of dropping the notification. A backend
    /// that owns the flag overrides this and both methods below (the
    /// defaults cannot borrow the flag and the lookup world at once).
    fn game_act_state_changed(&mut self) -> Option<&mut bool> {
        None
    }
    /// `C_actor::SetActState` (GAME 0x406da0) on a resolved actor through the
    /// lookup world. The default lends no game flag, so a store that would
    /// run refuses; see [`Self::game_act_state_changed`].
    fn set_actor_act_state(
        &mut self,
        actor: ActorReferenceId,
        state: u32,
    ) -> Result<(), crate::script_lookup::LookupError> {
        self.lookup_world()?.set_actor_act_state(actor, state, None)
    }
    /// `C_program::SetEvent` (GAME 0x46cd90) on a resolved actor's program
    /// through the lookup world. The default lends no game flag, so it
    /// refuses whenever the closing `SetActState` could store; see
    /// [`Self::game_act_state_changed`].
    fn set_program_event(
        &mut self,
        actor: ActorReferenceId,
        event_id: i32,
    ) -> Result<bool, crate::script_lookup::LookupError> {
        self.lookup_world()?
            .set_program_event(actor, event_id, None)
    }
    /// Required lookup world; allocation-only backends explicitly refuse lookup.
    fn lookup_world(
        &mut self,
    ) -> Result<&mut dyn crate::script_lookup::LookupWorldBackend, crate::script_lookup::LookupError>
    {
        Err(crate::script_lookup::LookupError::UnsupportedWorldBackend)
    }
    /// FINDACTOR diagnostic borrows the actual program state, including its owner.
    fn lookup_message_beep(
        &mut self,
        _fields: RuntimeView<'_>,
        _owner: &mut Option<ActorReferenceId>,
        _argument: i32,
    ) -> Result<(), crate::script_lookup::LookupError> {
        Err(crate::script_lookup::LookupError::Backend(
            "runtime lookup diagnostic unavailable".into(),
        ))
    }
    /// Named allocation/conversion/release uses the same required effect
    /// boundary. Backends may inspect its published payload by overriding this
    /// method; the default delegates, never manufactures effect success.
    fn name_parameter_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&NameParameter>,
    ) -> Result<(), String> {
        self.effect(fields, effect, None)
    }
    /// Paired numeric parameters have their own actual instruction-owned payload.
    /// A default backend still observes the required allocation/conversion/free.
    fn pair_parameter_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&PairParameter>,
    ) -> Result<(), String> {
        self.effect(fields, effect, None)
    }
    /// Event parameters have their own actual instruction-owned payload.
    /// A default backend still observes the required allocation/conversion/free.
    fn event_parameter_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&EventParameter>,
    ) -> Result<(), String> {
        self.effect(fields, effect, None)
    }
    /// Mission flow parameters have their own actual instruction-owned payload.
    /// A default backend still observes the required allocation/conversion/free.
    fn mission_end_of_mission_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&EndOfMissionParameter>,
    ) -> Result<(), String> {
        self.effect(fields, effect, None)
    }
    fn remaining_parameter_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&RemainingParameter>,
    ) -> Result<(), String> {
        self.effect(fields, effect, None)
    }
    fn mission_change_mission_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&ChangeMissionParameter>,
    ) -> Result<(), String> {
        self.effect(fields, effect, None)
    }
    /// HumanTalk parameters have their own actual instruction-owned payload.
    /// A default backend still observes the required allocation/conversion/free.
    fn human_talk_parameter_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&HumanTalkParameter>,
    ) -> Result<(), String> {
        self.effect(fields, effect, None)
    }
    /// SetEvent parameters have their own actual instruction-owned payload.
    /// A default backend still observes the required allocation/conversion/free.
    fn set_event_parameter_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&SetEventParameter>,
    ) -> Result<(), String> {
        self.effect(fields, effect, None)
    }
    /// Detector-signal parameters have their own actual instruction-owned payload.
    /// A default backend still observes the required allocation/conversion/free.
    fn detector_signal_parameter_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&DetectorSignalParameter>,
    ) -> Result<(), String> {
        self.effect(fields, effect, None)
    }
    /// GetActorsDist parameters have their own actual instruction-owned payload.
    /// A default backend still observes the required allocation/conversion/free.
    fn getactorsdist_parameter_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&GetActorsDistParameter>,
    ) -> Result<(), String> {
        self.effect(fields, effect, None)
    }
    /// HUMAN_SETPROPERTY/GETPROPERTY parameters have their own payload.
    /// A default backend still observes the required allocation/conversion/free.
    fn human_property_parameter_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&HumanPropertyParameter>,
    ) -> Result<(), String> {
        self.effect(fields, effect, None)
    }
    /// Four-integer parameters have their own actual instruction-owned payload.
    /// A default backend still observes the required allocation/conversion/free.
    fn quad_parameter_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&QuadParameter>,
    ) -> Result<(), String> {
        self.effect(fields, effect, None)
    }
    /// Act-state parameters have their own actual instruction-owned payload.
    /// A default backend still observes the required allocation/conversion/free.
    fn act_state_parameter_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&ActStateParameter>,
    ) -> Result<(), String> {
        self.effect(fields, effect, None)
    }
    /// Block parameters have their own actual instruction-owned payload.
    /// A default backend still observes the required allocation/free.
    fn block_parameter_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&BlockParameter>,
    ) -> Result<(), String> {
        self.effect(fields, effect, None)
    }
    /// Range parameters have their own actual instruction-owned payload.
    /// A default backend still observes the required allocation/conversion/free.
    fn ifflt_parameter_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&IfFltParameter>,
    ) -> Result<(), String> {
        self.effect(fields, effect, None)
    }
    /// Control-flow parameters have their own actual instruction-owned payload.
    /// A default backend still observes the required allocation/conversion/free.
    fn flow_parameter_effect(
        &mut self,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&FlowParameter>,
    ) -> Result<(), String> {
        self.effect(fields, effect, None)
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum RuntimeError {
    UnsupportedDerivedRuntime(ProgramVtable),
    Domain(&'static str),
    Effect(String),
    /// A required destructive callback may already have released backing.
    /// This is host uncertainty, not a reconstructed native poison field.
    DestructiveEffect {
        effect: RuntimeEffect,
        detail: String,
    },
    UnsupportedParameters(u32),
    Parameter(String),
    Compile(String),
    UnsupportedCommand(u32),
    GlobalProgramOwnerUnavailable(String),
    Lookup(crate::script_lookup::LookupError),
    ReferenceCount(u32),
    Allocation,
    Scheduler(String),
}
impl ProgramRuntime {
    fn fresh() -> Self {
        Self {
            waiting_for_global: Default::default(),
            stage: RuntimeStage::Initializing,
            fields: RuntimeFields::initialized(),
            instructions: InstructionStorage::default(),
            working_source: None,
            pending: None,
            diagnostic: CompileDiagnostic {
                position: 0,
                length: 0,
            },
            compile_progress: None,
        }
    }
}
struct ParameterBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> ScalarParameterBackend for ParameterBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_scalar(&mut self) -> Result<Option<Box<ScalarParameter>>, RuntimeError> {
        self.backend
            .effect(self.fields.view(), RuntimeEffect::AllocateScalar, None)
            .map_err(RuntimeError::Effect)?;
        Ok(Some(Box::new(ScalarParameter::default())))
    }
    fn convert_integer(
        &mut self,
        token: &[u8],
        published: &ScalarParameter,
    ) -> Result<i32, RuntimeError> {
        self.backend
            .effect(
                self.fields.view(),
                RuntimeEffect::ConvertScalar,
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        ascii_integer_prefix(token).map_err(|e| RuntimeError::Parameter(e.to_string()))
    }
}
struct PairBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> PairParameterBackend for PairBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_pair(&mut self) -> Result<Option<Box<PairParameter>>, RuntimeError> {
        self.backend
            .pair_parameter_effect(self.fields.view(), RuntimeEffect::AllocatePair, None)
            .map_err(RuntimeError::Effect)?;
        Ok(Some(Box::new(PairParameter::default())))
    }
    fn convert_integer(
        &mut self,
        index: usize,
        token: &[u8],
        published: &PairParameter,
    ) -> Result<i32, RuntimeError> {
        self.backend
            .pair_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertPair(index),
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        ascii_integer_prefix(token).map_err(|error| RuntimeError::Parameter(error.to_string()))
    }
}
struct QuadBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> QuadParameterBackend for QuadBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_quad(&mut self) -> Result<Option<Box<QuadParameter>>, RuntimeError> {
        self.backend
            .quad_parameter_effect(self.fields.view(), RuntimeEffect::AllocateQuad, None)
            .map_err(RuntimeError::Effect)?;
        Ok(Some(Box::new(QuadParameter::default())))
    }
    fn convert_integer(
        &mut self,
        index: usize,
        token: &[u8],
        published: &QuadParameter,
    ) -> Result<i32, RuntimeError> {
        self.backend
            .quad_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertQuad(index),
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        ascii_integer_prefix(token).map_err(|error| RuntimeError::Parameter(error.to_string()))
    }
}
struct EventBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> EventParameterBackend for EventBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_event(&mut self) -> Result<Option<Box<EventParameter>>, RuntimeError> {
        self.backend
            .event_parameter_effect(self.fields.view(), RuntimeEffect::AllocateEvent, None)
            .map_err(RuntimeError::Effect)?;
        Ok(Some(Box::new(EventParameter::default())))
    }
    fn convert_event_id(
        &mut self,
        token: &[u8],
        published: &EventParameter,
    ) -> Result<i32, RuntimeError> {
        self.backend
            .event_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertEventId,
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        decode_event_id(token).map_err(|e| RuntimeError::Parameter(e.to_string()))
    }
    fn convert_event_extra(
        &mut self,
        token: &[u8],
        published: &EventParameter,
    ) -> Result<i32, RuntimeError> {
        self.backend
            .event_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertEventExtra,
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        ascii_integer_prefix(token).map_err(|e| RuntimeError::Parameter(e.to_string()))
    }
}
struct SetEventBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> SetEventParameterBackend for SetEventBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_set_event(&mut self) -> Result<Option<Box<SetEventParameter>>, RuntimeError> {
        self.backend
            .set_event_parameter_effect(self.fields.view(), RuntimeEffect::AllocateSetEvent, None)
            .map_err(RuntimeError::Effect)?;
        Ok(Some(Box::new(SetEventParameter::default())))
    }
    fn convert_set_event_register(
        &mut self,
        token: &[u8],
        published: &SetEventParameter,
    ) -> Result<i32, RuntimeError> {
        self.backend
            .set_event_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertSetEventRegister,
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        ascii_integer_prefix(token).map_err(|e| RuntimeError::Parameter(e.to_string()))
    }
    fn convert_set_event_id(
        &mut self,
        token: &[u8],
        published: &SetEventParameter,
    ) -> Result<i32, RuntimeError> {
        self.backend
            .set_event_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertSetEventId,
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        ascii_integer_prefix(token).map_err(|e| RuntimeError::Parameter(e.to_string()))
    }
}
struct DetectorSignalBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> DetectorSignalParameterBackend for DetectorSignalBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_detector_signal(
        &mut self,
    ) -> Result<Option<Box<DetectorSignalParameter>>, RuntimeError> {
        self.backend
            .detector_signal_parameter_effect(
                self.fields.view(),
                RuntimeEffect::AllocateDetectorSignal,
                None,
            )
            .map_err(RuntimeError::Effect)?;
        Ok(Some(Box::new(DetectorSignalParameter::default())))
    }
    fn convert_detector_signal_register(
        &mut self,
        token: &[u8],
        published: &DetectorSignalParameter,
    ) -> Result<i32, RuntimeError> {
        self.backend
            .detector_signal_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertDetectorSignalRegister,
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        ascii_integer_prefix(token).map_err(|e| RuntimeError::Parameter(e.to_string()))
    }
}
struct GetActorsDistBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> GetActorsDistParameterBackend for GetActorsDistBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_getactorsdist(
        &mut self,
    ) -> Result<Option<Box<GetActorsDistParameter>>, RuntimeError> {
        self.backend
            .getactorsdist_parameter_effect(
                self.fields.view(),
                RuntimeEffect::AllocateGetActorsDist,
                None,
            )
            .map_err(RuntimeError::Effect)?;
        Ok(Some(Box::new(GetActorsDistParameter::default())))
    }
    fn convert_integer(
        &mut self,
        index: usize,
        token: &[u8],
        published: &GetActorsDistParameter,
    ) -> Result<i32, RuntimeError> {
        self.backend
            .getactorsdist_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertGetActorsDist(index),
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        ascii_integer_prefix(token).map_err(|error| RuntimeError::Parameter(error.to_string()))
    }
}
struct HumanPropertyBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> HumanPropertyParameterBackend for HumanPropertyBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_human_property(&mut self) -> Result<(), RuntimeError> {
        self.backend
            .human_property_parameter_effect(
                self.fields.view(),
                RuntimeEffect::AllocateHumanProperty,
                None,
            )
            .map_err(RuntimeError::Effect)
    }
    fn convert_human_property(&mut self, index: usize) -> Result<(), RuntimeError> {
        self.backend
            .human_property_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertHumanProperty(index),
                None,
            )
            .map_err(RuntimeError::Effect)
    }
}
struct EndOfMissionBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> EndOfMissionBackend for EndOfMissionBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_end_of_mission(
        &mut self,
    ) -> Result<Option<Box<EndOfMissionParameter>>, RuntimeError> {
        self.backend
            .mission_end_of_mission_effect(
                self.fields.view(),
                RuntimeEffect::AllocateEndOfMission,
                None,
            )
            .map_err(RuntimeError::Effect)?;
        Ok(Some(Box::new(EndOfMissionParameter::default())))
    }
    fn convert_int(
        &mut self,
        index: usize,
        token: &[u8],
        published: &EndOfMissionParameter,
    ) -> Result<i32, RuntimeError> {
        self.backend
            .mission_end_of_mission_effect(
                self.fields.view(),
                RuntimeEffect::ConvertEndOfMission(index),
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        crate::program_parameters::ascii_integer_prefix(token)
            .map_err(|e| RuntimeError::Parameter(e.to_string()))
    }
}
struct RemainingBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> RemainingParameterBackend for RemainingBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_remaining(
        &mut self,
        count: usize,
    ) -> Result<Option<Box<RemainingParameter>>, RuntimeError> {
        self.backend
            .remaining_parameter_effect(
                self.fields.view(),
                RuntimeEffect::AllocateRemaining(count),
                None,
            )
            .map_err(RuntimeError::Effect)?;
        Ok(Some(Box::new(RemainingParameter {
            values: vec![None; count],
        })))
    }
    fn convert_remaining(
        &mut self,
        index: usize,
        token: &[u8],
        published: &RemainingParameter,
    ) -> Result<i32, RuntimeError> {
        self.backend
            .remaining_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertRemaining(index),
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        crate::program_parameters::ascii_integer_prefix(token)
            .map_err(|e| RuntimeError::Parameter(e.to_string()))
    }
}
struct ChangeMissionBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> ChangeMissionBackend for ChangeMissionBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_change_mission(
        &mut self,
    ) -> Result<Option<Box<ChangeMissionParameter>>, RuntimeError> {
        self.backend
            .mission_change_mission_effect(
                self.fields.view(),
                RuntimeEffect::AllocateChangeMission,
                None,
            )
            .map_err(RuntimeError::Effect)?;
        Ok(Some(Box::new(ChangeMissionParameter::default())))
    }
}
struct HumanTalkBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> HumanTalkParameterBackend for HumanTalkBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_human_talk(&mut self) -> Result<Option<Box<HumanTalkParameter>>, RuntimeError> {
        self.backend
            .human_talk_parameter_effect(self.fields.view(), RuntimeEffect::AllocateHumanTalk, None)
            .map_err(RuntimeError::Effect)?;
        Ok(Some(Box::new(HumanTalkParameter::default())))
    }
    fn convert_human_talk(
        &mut self,
        index: usize,
        token: &[u8],
        published: &HumanTalkParameter,
    ) -> Result<i32, RuntimeError> {
        self.backend
            .human_talk_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertHumanTalk(index),
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        ascii_integer_prefix(token).map_err(|e| RuntimeError::Parameter(e.to_string()))
    }
}
struct ActStateBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> ActStateParameterBackend for ActStateBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_act_state(&mut self) -> Result<Option<Box<ActStateParameter>>, RuntimeError> {
        self.backend
            .act_state_parameter_effect(self.fields.view(), RuntimeEffect::AllocateActState, None)
            .map_err(RuntimeError::Effect)?;
        Ok(Some(Box::new(ActStateParameter::default())))
    }
    fn convert_actor(
        &mut self,
        token: &[u8],
        published: &ActStateParameter,
    ) -> Result<i32, RuntimeError> {
        self.backend
            .act_state_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertActStateActor,
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        ascii_integer_prefix(token).map_err(|error| RuntimeError::Parameter(error.to_string()))
    }
    fn convert_state(
        &mut self,
        token: &[u8],
        published: &ActStateParameter,
    ) -> Result<ActState, RuntimeError> {
        self.backend
            .act_state_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertActState,
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        if token.eq_ignore_ascii_case(b"ACTIVE") {
            Ok(ActState::Active)
        } else if token.eq_ignore_ascii_case(b"INACTIVE") {
            Ok(ActState::Inactive)
        } else {
            Ok(ActState::None)
        }
    }
}
struct BlockBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> BlockParameterBackend for BlockBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_block(&mut self) -> Result<Option<Box<BlockParameter>>, RuntimeError> {
        self.backend
            .block_parameter_effect(self.fields.view(), RuntimeEffect::AllocateBlock, None)
            .map_err(RuntimeError::Effect)?;
        Ok(Some(Box::new(BlockParameter::default())))
    }
}
struct IfFltBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> IfFltParameterBackend for IfFltBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_ifflt(&mut self) -> Result<Option<Box<IfFltParameter>>, RuntimeError> {
        self.backend
            .ifflt_parameter_effect(self.fields.view(), RuntimeEffect::AllocateIfFlt, None)
            .map_err(RuntimeError::Effect)?;
        Ok(Some(Box::new(IfFltParameter::default())))
    }
    fn convert_ifflt_register(
        &mut self,
        token: &[u8],
        published: &IfFltParameter,
    ) -> Result<i32, RuntimeError> {
        self.backend
            .ifflt_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertIfFlt(0),
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        ascii_integer_prefix(token).map_err(|error| RuntimeError::Parameter(error.to_string()))
    }
    fn convert_ifflt_min(
        &mut self,
        token: &[u8],
        published: &IfFltParameter,
    ) -> Result<f32, RuntimeError> {
        self.backend
            .ifflt_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertIfFlt(1),
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        crate::program_parameters::ascii_float_prefix(token)
            .map_err(|error| RuntimeError::Parameter(error.to_string()))
    }
    fn convert_ifflt_max(
        &mut self,
        token: &[u8],
        published: &IfFltParameter,
    ) -> Result<f32, RuntimeError> {
        self.backend
            .ifflt_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertIfFlt(2),
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        crate::program_parameters::ascii_float_prefix(token)
            .map_err(|error| RuntimeError::Parameter(error.to_string()))
    }
}
struct FlowBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> FlowParameterBackend for FlowBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_flow(&mut self) -> Result<bool, RuntimeError> {
        self.backend
            .flow_parameter_effect(self.fields.view(), RuntimeEffect::AllocateFlow, None)
            .map_err(RuntimeError::Effect)?;
        Ok(true)
    }
    fn convert_operand(
        &mut self,
        index: usize,
        token: &mut [u8],
        published: &FlowParameter,
    ) -> Result<Option<FlowOperand>, RuntimeError> {
        self.backend
            .flow_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertFlowOperand(index),
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        flow_parameters::decode_flow_operand(token)
            .map_err(|error| RuntimeError::Parameter(error.to_string()))
    }
}
struct NameBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
    opcode: u32,
}
impl<B: RuntimeBackend> NameParameterBackend for NameBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_name(&mut self) -> Result<Option<Box<NameParameter>>, RuntimeError> {
        self.backend
            .name_parameter_effect(self.fields.view(), RuntimeEffect::AllocateName, None)
            .map_err(RuntimeError::Effect)?;
        Ok(Some(Box::new(NameParameter::default())))
    }
    fn convert_register(
        &mut self,
        token: &[u8],
        published: &NameParameter,
    ) -> Result<i32, RuntimeError> {
        self.backend
            .name_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertNameRegister,
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        ascii_integer_prefix(token).map_err(|error| RuntimeError::Parameter(error.to_string()))
    }
    fn release_rejected_name(&mut self, published: &NameParameter) -> Result<(), RuntimeError> {
        self.backend
            .name_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ReleaseName(self.opcode),
                Some(published),
            )
            .map_err(|detail| RuntimeError::DestructiveEffect {
                effect: RuntimeEffect::ReleaseName(self.opcode),
                detail,
            })
    }
}
struct Compiler<'a, B> {
    fields: &'a mut RuntimeFields,
    instructions: &'a mut InstructionStorage,
    pending: &'a mut Option<OwnedInstruction>,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> CompileBackend for Compiler<'_, B> {
    type Error = RuntimeError;
    fn clear_instructions(&mut self) -> Result<(), RuntimeError> {
        // Initial fresh domain: no payloads may be silently dropped.
        if !self.instructions.records.is_empty() {
            return Err(RuntimeError::Domain("nonempty compile reset unavailable"));
        }
        self.instructions.logical_end = 0;
        Ok(())
    }
    fn decode_and_append(
        &mut self,
        opcode: i32,
        parameters: &mut [u8],
    ) -> Result<bool, RuntimeError> {
        let opcode = opcode as u32;
        let zero_payload = crate::program_zero_parameters::supports_zero_parameter_opcode(opcode);
        *self.pending = Some(OwnedInstruction {
            opcode,
            parameter: if zero_payload {
                None
            } else if supports_name_opcode(opcode) {
                Some(InstructionParameter::Name(NameParameterSlot::default()))
            } else if supports_pair_opcode(opcode) {
                Some(InstructionParameter::Pair(PairParameterSlot::default()))
            } else if supports_flow_opcode(opcode) {
                Some(InstructionParameter::Flow(FlowParameterSlot::default()))
            } else if supports_event_opcode(opcode) {
                Some(InstructionParameter::Event(EventParameterSlot::default()))
            } else if supports_set_event_opcode(opcode) {
                Some(InstructionParameter::SetEvent(
                    SetEventParameterSlot::default(),
                ))
            } else if supports_detector_signal_opcode(opcode) {
                Some(InstructionParameter::DetectorSignal(
                    DetectorSignalParameterSlot::default(),
                ))
            } else if supports_getactorsdist_opcode(opcode) {
                Some(InstructionParameter::GetActorsDist(
                    GetActorsDistParameterSlot::default(),
                ))
            } else if supports_human_property_opcode(opcode) {
                Some(InstructionParameter::HumanProperty(
                    HumanPropertyParameterSlot::default(),
                ))
            } else if supports_human_talk_opcode(opcode) {
                Some(InstructionParameter::HumanTalk(
                    HumanTalkParameterSlot::default(),
                ))
            } else if supports_end_of_mission_opcode(opcode) {
                Some(InstructionParameter::EndOfMission(
                    EndOfMissionParameterSlot::default(),
                ))
            } else if supports_change_mission_opcode(opcode) {
                Some(InstructionParameter::ChangeMission(
                    ChangeMissionParameterSlot::default(),
                ))
            } else if supports_extended_opcode(opcode) {
                Some(InstructionParameter::Extended(None))
            } else if supports_remaining_opcode(opcode) {
                Some(InstructionParameter::Remaining(
                    RemainingParameterSlot::default(),
                ))
            } else if supports_quad_opcode(opcode) {
                Some(InstructionParameter::Quad(QuadParameterSlot::default()))
            } else if supports_act_state_opcode(opcode) {
                Some(InstructionParameter::ActState(
                    ActStateParameterSlot::default(),
                ))
            } else if supports_block_opcode(opcode) {
                Some(InstructionParameter::Block(BlockParameterSlot::default()))
            } else if supports_ifflt_opcode(opcode) {
                Some(InstructionParameter::IfFlt(IfFltParameterSlot::default()))
            } else if supports_entity_opcode(opcode) {
                Some(InstructionParameter::Entity(EntityParameterSlot::default()))
            } else {
                Some(InstructionParameter::Scalar(ScalarParameterSlot::default()))
            },
        });
        let pending = self.pending.as_mut().unwrap();
        if zero_payload {
            crate::program_zero_parameters::decode_zero_parameters(opcode, parameters)
                .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?;
        } else {
            let accepted = match pending.parameter.as_mut().unwrap() {
                InstructionParameter::Scalar(slot) => {
                    let mut boundary = ParameterBoundary {
                        fields: self.fields,
                        backend: self.backend,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| match error {
                            ScalarDecodeError::UnsupportedOpcode(id) => {
                                RuntimeError::UnsupportedParameters(id)
                            }
                            other => RuntimeError::Parameter(format!("{other:?}")),
                        })?
                }
                InstructionParameter::Name(slot) => {
                    let mut boundary = NameBoundary {
                        fields: self.fields,
                        backend: self.backend,
                        opcode,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
                }
                InstructionParameter::Pair(slot) => {
                    let mut boundary = PairBoundary {
                        fields: self.fields,
                        backend: self.backend,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
                }
                InstructionParameter::Flow(slot) => {
                    let mut boundary = FlowBoundary {
                        fields: self.fields,
                        backend: self.backend,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
                }
                InstructionParameter::Entity(slot) => {
                    slot.decode(opcode, parameters)
                        .map_err(|error| match error {
                            EntityParameterError::UnsupportedOpcode(id) => {
                                RuntimeError::UnsupportedParameters(id)
                            }
                            other => RuntimeError::Parameter(format!("{other:?}")),
                        })?;
                    true
                }
                InstructionParameter::Event(slot) => {
                    let mut boundary = EventBoundary {
                        fields: self.fields,
                        backend: self.backend,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
                }
                InstructionParameter::SetEvent(slot) => {
                    let mut boundary = SetEventBoundary {
                        fields: self.fields,
                        backend: self.backend,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
                }
                InstructionParameter::DetectorSignal(slot) => {
                    let mut boundary = DetectorSignalBoundary {
                        fields: self.fields,
                        backend: self.backend,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
                }
                InstructionParameter::GetActorsDist(slot) => {
                    let mut boundary = GetActorsDistBoundary {
                        fields: self.fields,
                        backend: self.backend,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
                }
                InstructionParameter::HumanProperty(slot) => {
                    let mut boundary = HumanPropertyBoundary {
                        fields: self.fields,
                        backend: self.backend,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
                }
                InstructionParameter::HumanTalk(slot) => {
                    let mut boundary = HumanTalkBoundary {
                        fields: self.fields,
                        backend: self.backend,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
                }
                InstructionParameter::EndOfMission(slot) => {
                    let mut boundary = EndOfMissionBoundary {
                        fields: self.fields,
                        backend: self.backend,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
                }
                InstructionParameter::ChangeMission(slot) => {
                    let mut boundary = ChangeMissionBoundary {
                        fields: self.fields,
                        backend: self.backend,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
                }
                InstructionParameter::Remaining(slot) => {
                    let mut boundary = RemainingBoundary {
                        fields: self.fields,
                        backend: self.backend,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
                }
                InstructionParameter::Quad(slot) => {
                    let mut boundary = QuadBoundary {
                        fields: self.fields,
                        backend: self.backend,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
                }
                InstructionParameter::ActState(slot) => {
                    let mut boundary = ActStateBoundary {
                        fields: self.fields,
                        backend: self.backend,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
                }
                InstructionParameter::Block(slot) => {
                    let mut boundary = BlockBoundary {
                        fields: self.fields,
                        backend: self.backend,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
                }
                InstructionParameter::IfFlt(slot) => {
                    let mut boundary = IfFltBoundary {
                        fields: self.fields,
                        backend: self.backend,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
                }
                InstructionParameter::Extended(slot) => {
                    *slot = decode_extended_parameter(opcode, parameters)?;
                    slot.is_some()
                }
            };
            if !accepted {
                *self.pending = None;
                return Ok(false);
            }
        }
        let storage = &mut self.instructions;
        if storage.logical_end == storage.native_capacity {
            let growth = storage.logical_end.max(1);
            let capacity = storage
                .logical_end
                .checked_add(growth)
                .ok_or(RuntimeError::Allocation)?;
            self.backend
                .effect(
                    self.fields.view(),
                    RuntimeEffect::AllocateRecords(capacity),
                    None,
                )
                .map_err(RuntimeError::Effect)?;
            storage
                .records
                .try_reserve_exact(capacity.saturating_sub(storage.records.len()))
                .map_err(|_| RuntimeError::Allocation)?;
            // Original copies records, then erases old8byte elements, frees old backing,
            // then publishes replacement. Rust Vec storage is actual typed ownership;
            // reserve relocation is not claimed native allocator failure-prefix parity.
            self.backend
                .effect(
                    self.fields.view(),
                    RuntimeEffect::ReleaseOldRecordBacking,
                    None,
                )
                .map_err(RuntimeError::Effect)?;
            storage.native_capacity = capacity;
        }
        storage.records.push(self.pending.take().unwrap());
        storage.logical_end += 1;
        Ok(true)
    }
}
#[derive(Debug, PartialEq, Eq)]
pub struct HostRuntimeDiscard {
    pub scalar_allocations: usize,
    pub name_allocations: usize,
    pub pair_allocations: usize,
    pub flow_allocations: usize,
    pub event_allocations: usize,
    pub set_event_allocations: usize,
    pub detector_signal_allocations: usize,
    pub getactorsdist_allocations: usize,
    pub human_talk_allocations: usize,
    pub end_of_mission_allocations: usize,
    pub change_mission_allocations: usize,
    pub remaining_allocations: usize,
    pub quad_allocations: usize,
    pub act_state_allocations: usize,
    pub block_allocations: usize,
    pub ifflt_allocations: usize,
    pub actor_slots: usize,
    pub frame_slots: usize,
    pub float_slots: usize,
    pub working_source_bytes: usize,
}
#[derive(Debug, PartialEq, Eq)]
pub enum SetEventOutcome {
    NoEvent,
    Started,
    Busy,
}
impl CProgram {
    /// Original C_program::SetEvent (GAME 0x46cd90): search from the last
    /// instruction for the last EVENT of that id, check the gosub stack for
    /// an existing event, then jump and set the event times and actor state.
    /// Returns the outcome for the caller and world to act on. This handles
    /// the program-owned stack and times only; the caller's world handles the
    /// actor SetActState. Time is read live at the original store boundary.
    pub fn try_set_event(&mut self, event_id: i32) -> Result<SetEventOutcome, String> {
        let runtime = match &mut self.runtime {
            Some(runtime) => runtime,
            None => return Ok(SetEventOutcome::NoEvent),
        };
        // Native Done clears the instruction list, so a later SetEvent finds
        // no EVENT and reports none; only interrupted runtimes are refused.
        if runtime.stage == RuntimeStage::Done {
            return Ok(SetEventOutcome::NoEvent);
        }
        if runtime.stage != RuntimeStage::Ready {
            return Err("runtime not ready for event".into());
        }
        // Search for the last EVENT with that id (reverse search, first hit
        // from the end wins, matching the native while(i--) scan).
        let mut found: Option<usize> = None;
        for (index, instruction) in runtime.instructions.active().iter().enumerate().rev() {
            if instruction.opcode == 73 {
                if let Some(param) = instruction
                    .parameter
                    .as_ref()
                    .and_then(|p| p.event_parameter())
                {
                    if param.id() == Some(event_id) {
                        found = Some(index);
                        break;
                    }
                }
            }
        }
        let found = match found {
            Some(idx) => idx,
            None => return Ok(SetEventOutcome::NoEvent),
        };
        // Already inside an event if any stack entry has GOSUB_EVENT (0x8000).
        if runtime
            .fields
            .gosub_stack
            .iter()
            .any(|entry| entry & 0x8000 != 0)
        {
            return Ok(SetEventOutcome::Busy);
        }
        if runtime.fields.gosub_stack.len() >= MAX_GOSUB_DEPTH {
            return Err("gosub stack overflow".into());
        }
        // CallBack(CB_EVENT_BEGIN) is a no-op in the current reconstruction
        // (detector base is empty, entity is a stub that just logs).
        let cur = runtime.fields.scheduler.program_counter;
        runtime.fields.gosub_stack.push(cur | 0x8000 | 0x4000);
        runtime.fields.scheduler.program_counter = found as u32;
        runtime.fields.event_command_time = runtime.fields.command_time;
        runtime.fields.event_time = match read_game_clock(&runtime.fields.game_clock) {
            Ok(time) => time,
            Err(error) => {
                // Keep the reached stack/PC/time stores; never replay them.
                runtime.stage = RuntimeStage::ProcessInterrupted;
                return Err(format!("{error:?}"));
            }
        };
        runtime.fields.command_time = 0;
        // The native SetActState(ACTSTATE_0) on the program's actor is
        // handled by `ActorWorld::program_set_event` after this call, with
        // the game's act_state_changed (the program owns no actor state).
        Ok(SetEventOutcome::Started)
    }
    pub fn runtime(&self) -> Option<&ProgramRuntime> {
        self.runtime.as_ref()
    }
    /// Whether [`Self::init_fresh_runtime`] admits this program: a source
    /// program that never had a runtime. Read with no effect.
    pub fn fresh_init_admitted(&self) -> bool {
        self.runtime.is_none() && !self.runtime_started && self.phase == ProgramPhase::Source
    }
    /// First Init only. Allocation seedword40 is deliberately overwritten, not
    /// interpreted as an existing saved-code chain. Existing source stays immutable.
    pub fn init_fresh_runtime<B: RuntimeBackend>(
        &mut self,
        backend: &mut B,
    ) -> Result<CompileProgress, RuntimeError> {
        // Base programs decode with the 398-keyword table; entity programs
        // decode embedded AI sources with the entity table plus base fallback
        // (word-count admission only). Detector programs decode with the base
        // table: C_detector::DecodeInstruction/DecodeParams forward to
        // C_program (mafia-re 113b5b6 game/actors/C_detector.cpp:433ce0-433d00),
        // so this admits the C_detector::GameInit (GAME 0x432a00)
        // C_program::Init prefix (GAME 0x461580 plus Compile 0x46c770). No
        // vtable executes derived entity dispatch beyond the admitted owner
        // commands (other entity opcodes stop at UnsupportedCommand); detector
        // runtimes run C_detector::Process dispatch (GAME RVA 0x33d10) through
        // their Detector vtable inside CallProcess, and CallSubroutine stays
        // base-only.
        let decoder = match self.vtable {
            ProgramVtable::Base | ProgramVtable::Detector => {
                crate::program_instructions::InstructionDecoder::Base
            }
            ProgramVtable::Entity => crate::program_instructions::InstructionDecoder::Entity,
        };
        if self.runtime.is_some() || self.runtime_started || self.phase != ProgramPhase::Source {
            return Err(RuntimeError::Domain("fresh source program required"));
        }
        self.runtime_started = true;
        self.runtime = Some(ProgramRuntime::fresh());
        self.runtime.as_mut().unwrap().fields.game_clock = backend.game_clock();
        self.runtime.as_mut().unwrap().fields.random_source = backend.random_source();
        let runtime = self.runtime.as_mut().unwrap();
        let Some(source) = self.source.as_ref() else {
            runtime.fields.command_budget_bits = 0;
            runtime.stage = RuntimeStage::Ready;
            runtime.compile_progress = Some(CompileProgress::default());
            return Ok(CompileProgress::default());
        };
        let source = source
            .c_bytes()
            .ok_or(RuntimeError::Domain("live source C string required"))?;
        let size = source
            .len()
            .checked_add(1)
            .ok_or(RuntimeError::Allocation)?;
        if let Err(e) = backend.effect(
            runtime.fields.view(),
            RuntimeEffect::AllocateWorkingSource(size),
            None,
        ) {
            runtime.stage = RuntimeStage::CompileInterrupted;
            return Err(RuntimeError::Effect(e));
        }
        let mut working = Vec::new();
        working
            .try_reserve_exact(size)
            .map_err(|_| RuntimeError::Allocation)?;
        working.extend_from_slice(source);
        working.push(0);
        runtime.working_source = Some(working);
        // Split actual fields; mutable source is still an owned field of CProgram's
        // runtime throughout callbacks. No source-only program shadow is constructed.
        let result = program_compiler::compile(
            runtime.working_source.as_deref_mut(),
            false,
            Some(&mut runtime.diagnostic),
            ParserLocale::AsciiC,
            decoder,
            &mut Compiler {
                fields: &mut runtime.fields,
                instructions: &mut runtime.instructions,
                pending: &mut runtime.pending,
                backend,
            },
        );
        let progress = match result {
            Ok(p) => p,
            Err(e) => {
                runtime.stage = RuntimeStage::CompileInterrupted;
                return Err(RuntimeError::Compile(format!("{e:?}")));
            }
        };
        runtime.compile_progress = Some(progress);
        if let Err(e) = backend.effect(
            runtime.fields.view(),
            RuntimeEffect::ReleaseWorkingSource,
            None,
        ) {
            runtime.stage = RuntimeStage::DisposalInterrupted;
            return Err(RuntimeError::Effect(e));
        }
        runtime.working_source = None;
        if runtime.instructions.logical_end == 0 {
            runtime.fields.command_budget_bits = 0;
        }
        runtime.stage = RuntimeStage::Ready;
        Ok(progress)
    }
    /// Original CallSubroutine (RVA0x6cbc0): reset the actual program's PC,
    /// empty-return cursor and owner, enable continuation, then synchronously
    /// enter its owned CallProcess with delta1. No diagnostic program or state
    /// copy is constructed. Entity/Detector CallSubroutine remain unadmitted:
    /// compiled entity sources stop at UnsupportedCommand on dispatch and
    /// here; admitted detector runtimes run C_program::Process only on this
    /// path, never the C_detector::Process dispatch (GAME RVA 0x33d10 runs
    /// inside CallProcess through the Detector vtable).
    pub fn call_owned_subroutine<B: RuntimeBackend>(
        &mut self,
        budget: &mut DispatchBudget,
        backend: &mut B,
    ) -> Result<(), RuntimeError> {
        self.reset_owned_subroutine()?;
        self.call_owned_process(1, budget, backend)
    }

    fn reset_owned_subroutine(&mut self) -> Result<(), RuntimeError> {
        if self.vtable != ProgramVtable::Base {
            return Err(RuntimeError::UnsupportedDerivedRuntime(self.vtable));
        }
        let runtime = self
            .runtime
            .as_mut()
            .ok_or(RuntimeError::Domain("uninitialized program"))?;
        if runtime.stage != RuntimeStage::Ready {
            return Err(RuntimeError::Domain("runtime not ready"));
        }
        runtime.fields.scheduler.program_counter = 0;
        runtime.fields.scheduler.short_stack_end = runtime.fields.scheduler.short_stack_begin;
        // The native subroutine entry clears the return stack; the float bank,
        // command clock and random sequence persist across the call.
        runtime.fields.gosub_stack.clear();
        // CProgram's typed owner is authoritative. The legacy scheduler word
        // stays private/zero in this empty-return, no-saved-program boundary.
        self.owner = None;
        runtime.fields.scheduler.field_44 = 0;
        runtime.fields.scheduler.continuation = 1;
        Ok(())
    }

    pub(crate) fn awaits_global_return(&self, ticket: &GlobalReturn) -> bool {
        self.runtime.as_ref().is_some_and(|runtime| {
            runtime.stage == RuntimeStage::ProcessInterrupted
                && runtime
                    .waiting_for_global
                    .ptr_eq(&std::sync::Arc::downgrade(&ticket.0))
        })
    }

    pub(crate) fn run_mission_subroutine<B: RuntimeBackend>(
        &mut self,
        returning: Option<GlobalReturn>,
        budget: &mut DispatchBudget,
        backend: &mut B,
    ) -> Result<Option<PendingGlobalCall>, RuntimeError> {
        if let Some(ticket) = returning {
            if !self.awaits_global_return(&ticket) {
                return Err(RuntimeError::Domain("subroutine caller unavailable"));
            }
            let runtime = self.runtime.as_mut().unwrap();
            runtime.waiting_for_global = Default::default();
            let fields = &mut runtime.fields;
            Advance::Next.apply(
                &mut fields.scheduler,
                &mut fields.last_pc,
                &mut fields.elapsed,
                &mut fields.command_time,
                1,
            );
            runtime.stage = RuntimeStage::Ready;
            if !fields.continuation() {
                return Ok(None);
            }
        } else {
            self.reset_owned_subroutine()?;
        }
        Ok(self.run_process_segment(1, budget, backend)?.map(|name| {
            let ticket = std::sync::Arc::new(());
            self.runtime.as_mut().unwrap().waiting_for_global = std::sync::Arc::downgrade(&ticket);
            PendingGlobalCall {
                caller: GlobalReturn(ticket),
                target: name,
            }
        }))
    }
    pub fn call_owned_process<B: RuntimeBackend>(
        &mut self,
        delta: i32,
        budget: &mut DispatchBudget,
        backend: &mut B,
    ) -> Result<(), RuntimeError> {
        match self.run_process_segment(delta, budget, backend)? {
            None => Ok(()),
            Some(name) => Err(RuntimeError::GlobalProgramOwnerUnavailable(
                name.escape_ascii().to_string(),
            )),
        }
    }

    fn run_process_segment<B: RuntimeBackend>(
        &mut self,
        delta: i32,
        budget: &mut DispatchBudget,
        backend: &mut B,
    ) -> Result<Option<Box<[u8]>>, RuntimeError> {
        let runtime = self
            .runtime
            .as_mut()
            .ok_or(RuntimeError::Domain("uninitialized program"))?;
        if runtime.stage != RuntimeStage::Ready {
            return Err(RuntimeError::Domain("runtime not ready"));
        }
        // A diagnostic that unwinds must not leave executable state ready.
        runtime.stage = RuntimeStage::ProcessInterrupted;
        let RuntimeFields {
            flags,
            scheduler,
            last_pc,
            elapsed,
            command_budget_bits,
            actor_count,
            frame_count,
            actors,
            frames,
            float_count,
            floats,
            gosub_stack,
            command_time,
            event_command_time,
            event_time,
            game_clock,
            random_source,
        } = &mut runtime.fields;
        let mut dispatch = Process {
            owner: &mut self.owner,
            vtable: self.vtable,
            stage: &mut runtime.stage,
            flags,
            instructions: &runtime.instructions,
            last_pc,
            elapsed,
            command_budget_bits,
            actor_count,
            frame_count,
            actors,
            frames,
            float_count,
            floats,
            gosub_stack,
            command_time,
            event_command_time,
            event_time,
            game_clock,
            random_source,
            backend,
        };
        let result = run_scheduler(scheduler, &mut dispatch, delta, budget);
        if result.is_ok() {
            runtime.stage = RuntimeStage::Ready;
        }
        use crate::script_scheduler::SchedulerError;
        match result {
            Ok(()) => Ok(None),
            Err(SchedulerError::Backend(ProcessStop::CallGlobal(name))) => Ok(Some(name)),
            Err(SchedulerError::Backend(ProcessStop::Runtime(error))) => match error {
                RuntimeError::DestructiveEffect { .. } | RuntimeError::Lookup(_) => Err(error),
                other => Err(RuntimeError::Scheduler(format!("Backend({other:?})"))),
            },
            Err(other) => Err(RuntimeError::Scheduler(format!("{other:?}"))),
        }
    }
    /// Additional host cleanup of actual Rust allocations, not original Done.
    /// Source/name owners stay live for their ordinary explicit destructor.
    /// This consumes the fresh-runtime admission permanently, including after
    /// interrupted operations; no uncertain external free callback is retried.
    pub fn discard_runtime_host(&mut self) -> Result<HostRuntimeDiscard, RuntimeError> {
        let runtime = self
            .runtime
            .take()
            .ok_or(RuntimeError::Domain("no owned runtime"))?;
        let report = HostRuntimeDiscard {
            scalar_allocations: runtime
                .instructions
                .records
                .iter()
                .filter(|i| {
                    i.parameter
                        .as_ref()
                        .is_some_and(|p| p.parameter().is_some())
                })
                .count()
                + usize::from(
                    runtime
                        .pending
                        .as_ref()
                        .and_then(|i| i.parameter.as_ref())
                        .is_some_and(|p| p.parameter().is_some()),
                ),
            name_allocations: runtime
                .instructions
                .records
                .iter()
                .chain(runtime.pending.iter())
                .filter(|instruction| {
                    instruction
                        .parameter
                        .as_ref()
                        .is_some_and(|payload| payload.name_parameter().is_some())
                })
                .count(),
            pair_allocations: runtime
                .instructions
                .records
                .iter()
                .chain(runtime.pending.iter())
                .filter(|instruction| {
                    instruction
                        .parameter
                        .as_ref()
                        .is_some_and(|payload| payload.pair_parameter().is_some())
                })
                .count(),
            flow_allocations: runtime
                .instructions
                .records
                .iter()
                .chain(runtime.pending.iter())
                .filter(|instruction| {
                    instruction
                        .parameter
                        .as_ref()
                        .is_some_and(|payload| payload.flow_parameter().is_some())
                })
                .count(),
            event_allocations: runtime
                .instructions
                .records
                .iter()
                .chain(runtime.pending.iter())
                .filter(|instruction| {
                    instruction
                        .parameter
                        .as_ref()
                        .is_some_and(|payload| payload.event_parameter().is_some())
                })
                .count(),
            set_event_allocations: runtime
                .instructions
                .records
                .iter()
                .chain(runtime.pending.iter())
                .filter(|instruction| {
                    instruction
                        .parameter
                        .as_ref()
                        .is_some_and(|payload| payload.set_event_parameter().is_some())
                })
                .count(),
            detector_signal_allocations: runtime
                .instructions
                .records
                .iter()
                .chain(runtime.pending.iter())
                .filter(|instruction| {
                    instruction
                        .parameter
                        .as_ref()
                        .is_some_and(|payload| payload.detector_signal_parameter().is_some())
                })
                .count(),
            getactorsdist_allocations: runtime
                .instructions
                .records
                .iter()
                .chain(runtime.pending.iter())
                .filter(|instruction| {
                    instruction
                        .parameter
                        .as_ref()
                        .is_some_and(|payload| payload.getactorsdist_parameter().is_some())
                })
                .count(),
            human_talk_allocations: runtime
                .instructions
                .records
                .iter()
                .chain(runtime.pending.iter())
                .filter(|instruction| {
                    instruction
                        .parameter
                        .as_ref()
                        .is_some_and(|payload| payload.human_talk_parameter().is_some())
                })
                .count(),
            end_of_mission_allocations: runtime
                .instructions
                .records
                .iter()
                .chain(runtime.pending.iter())
                .filter(|instruction| {
                    instruction
                        .parameter
                        .as_ref()
                        .is_some_and(|payload| payload.end_of_mission_parameter().is_some())
                })
                .count(),
            change_mission_allocations: runtime
                .instructions
                .records
                .iter()
                .chain(runtime.pending.iter())
                .filter(|instruction| {
                    instruction
                        .parameter
                        .as_ref()
                        .is_some_and(|payload| payload.change_mission_parameter().is_some())
                })
                .count(),
            remaining_allocations: runtime
                .instructions
                .records
                .iter()
                .chain(runtime.pending.iter())
                .filter(|instruction| {
                    instruction
                        .parameter
                        .as_ref()
                        .is_some_and(|payload| payload.remaining_parameter().is_some())
                })
                .count(),
            quad_allocations: runtime
                .instructions
                .records
                .iter()
                .chain(runtime.pending.iter())
                .filter(|instruction| {
                    instruction
                        .parameter
                        .as_ref()
                        .is_some_and(|payload| payload.quad_parameter().is_some())
                })
                .count(),
            act_state_allocations: runtime
                .instructions
                .records
                .iter()
                .chain(runtime.pending.iter())
                .filter(|instruction| {
                    instruction
                        .parameter
                        .as_ref()
                        .is_some_and(|payload| payload.act_state_parameter().is_some())
                })
                .count(),
            block_allocations: runtime
                .instructions
                .records
                .iter()
                .chain(runtime.pending.iter())
                .filter(|instruction| {
                    instruction
                        .parameter
                        .as_ref()
                        .is_some_and(|payload| payload.block_parameter().is_some())
                })
                .count(),
            ifflt_allocations: runtime
                .instructions
                .records
                .iter()
                .chain(runtime.pending.iter())
                .filter(|instruction| {
                    instruction
                        .parameter
                        .as_ref()
                        .is_some_and(|payload| payload.ifflt_parameter().is_some())
                })
                .count(),
            actor_slots: runtime.fields.actors.as_ref().map_or(0, |a| a.len()),
            frame_slots: runtime.fields.frames.as_ref().map_or(0, |a| a.len()),
            float_slots: runtime.fields.floats.as_ref().map_or(0, |f| f.len()),
            working_source_bytes: runtime.working_source.as_ref().map_or(0, |s| s.len()),
        };
        drop(runtime);
        Ok(report)
    }
    pub fn done_fresh_runtime<B: RuntimeBackend>(
        &mut self,
        backend: &mut B,
    ) -> Result<(), RuntimeError> {
        let runtime = self
            .runtime
            .as_mut()
            .ok_or(RuntimeError::Domain("uninitialized program"))?;
        if !matches!(
            runtime.stage,
            RuntimeStage::Ready | RuntimeStage::ProcessInterrupted
        ) {
            return Err(RuntimeError::Domain(
                "Done requires completed Init; recovery unavailable",
            ));
        }
        // Fresh no saved-code/return-storage domain only. This is not destructor.
        if runtime.fields.scheduler.short_stack_begin != runtime.fields.scheduler.short_stack_end {
            return Err(RuntimeError::Domain(
                "nonempty short-return storage unavailable",
            ));
        }
        // Latch before the first external release. A host unwind may follow a
        // completed free just as an Err can; neither permits replay by Done.
        // RuntimeView exposes the actual fields, not this host admission state.
        runtime.stage = RuntimeStage::DisposalInterrupted;
        for index in (0..runtime.instructions.logical_end).rev() {
            let opcode = runtime.instructions.records[index].opcode;
            if let Some(payload) = runtime.instructions.records[index].parameter.as_ref() {
                let result = match payload {
                    InstructionParameter::Scalar(slot) => backend.effect(
                        runtime.fields.view(),
                        RuntimeEffect::ReleaseScalar(opcode),
                        slot.parameter(),
                    ),
                    InstructionParameter::Name(slot) => backend.name_parameter_effect(
                        runtime.fields.view(),
                        RuntimeEffect::ReleaseName(opcode),
                        slot.parameter(),
                    ),
                    InstructionParameter::Pair(slot) => backend.pair_parameter_effect(
                        runtime.fields.view(),
                        RuntimeEffect::ReleasePair(opcode),
                        slot.parameter(),
                    ),
                    InstructionParameter::Flow(slot) => backend.flow_parameter_effect(
                        runtime.fields.view(),
                        RuntimeEffect::ReleaseFlow(opcode),
                        slot.parameter(),
                    ),
                    InstructionParameter::Event(slot) => backend.event_parameter_effect(
                        runtime.fields.view(),
                        RuntimeEffect::ReleaseEvent(opcode),
                        slot.parameter(),
                    ),
                    InstructionParameter::SetEvent(slot) => backend.set_event_parameter_effect(
                        runtime.fields.view(),
                        RuntimeEffect::ReleaseSetEvent(opcode),
                        slot.parameter(),
                    ),
                    InstructionParameter::DetectorSignal(slot) => backend
                        .detector_signal_parameter_effect(
                            runtime.fields.view(),
                            RuntimeEffect::ReleaseDetectorSignal(opcode),
                            slot.parameter(),
                        ),
                    InstructionParameter::GetActorsDist(slot) => backend
                        .getactorsdist_parameter_effect(
                            runtime.fields.view(),
                            RuntimeEffect::ReleaseGetActorsDist(opcode),
                            slot.parameter(),
                        ),
                    InstructionParameter::HumanProperty(slot) => backend
                        .human_property_parameter_effect(
                            runtime.fields.view(),
                            RuntimeEffect::ReleaseHumanProperty(opcode),
                            slot.parameter(),
                        ),
                    InstructionParameter::HumanTalk(slot) => backend.human_talk_parameter_effect(
                        runtime.fields.view(),
                        RuntimeEffect::ReleaseHumanTalk(opcode),
                        slot.parameter(),
                    ),
                    InstructionParameter::EndOfMission(slot) => backend
                        .mission_end_of_mission_effect(
                            runtime.fields.view(),
                            RuntimeEffect::ReleaseEndOfMission(opcode),
                            slot.parameter(),
                        ),
                    InstructionParameter::ChangeMission(slot) => backend
                        .mission_change_mission_effect(
                            runtime.fields.view(),
                            RuntimeEffect::ReleaseChangeMission(opcode),
                            slot.parameter(),
                        ),
                    InstructionParameter::Remaining(slot) => backend.remaining_parameter_effect(
                        runtime.fields.view(),
                        RuntimeEffect::ReleaseRemaining(opcode),
                        slot.parameter(),
                    ),
                    InstructionParameter::Quad(slot) => backend.quad_parameter_effect(
                        runtime.fields.view(),
                        RuntimeEffect::ReleaseQuad(opcode),
                        slot.parameter(),
                    ),
                    InstructionParameter::ActState(slot) => backend.act_state_parameter_effect(
                        runtime.fields.view(),
                        RuntimeEffect::ReleaseActState(opcode),
                        slot.parameter(),
                    ),
                    InstructionParameter::Block(slot) => backend.block_parameter_effect(
                        runtime.fields.view(),
                        RuntimeEffect::ReleaseBlock(opcode),
                        slot.parameter(),
                    ),
                    InstructionParameter::IfFlt(slot) => backend.ifflt_parameter_effect(
                        runtime.fields.view(),
                        RuntimeEffect::ReleaseIfFlt(opcode),
                        slot.parameter(),
                    ),
                    // Entity and Extended payloads are pure host word copies:
                    // decode runs no backend allocation boundary, so disposal
                    // is host cleanup only, unlike the backend-allocated families.
                    InstructionParameter::Entity(_) | InstructionParameter::Extended(_) => Ok(()),
                };
                if let Err(error) = result {
                    runtime.stage = RuntimeStage::DisposalInterrupted;
                    return Err(RuntimeError::Effect(error));
                }
                runtime.instructions.records[index].parameter = None;
            }
        }
        runtime.instructions.logical_end = 0;
        // Native Done register release order is float, frame, actor; no float owner
        // can be produced by the initially admitted command subset.
        if runtime.fields.floats.is_some() {
            if let Err(e) =
                backend.effect(runtime.fields.view(), RuntimeEffect::ReleaseFloats, None)
            {
                runtime.stage = RuntimeStage::DisposalInterrupted;
                return Err(RuntimeError::Effect(e));
            }
            runtime.fields.floats = None;
        }
        runtime.fields.float_count = 0;
        if runtime.fields.frames.is_some() {
            if let Err(e) =
                backend.effect(runtime.fields.view(), RuntimeEffect::ReleaseFrames, None)
            {
                runtime.stage = RuntimeStage::DisposalInterrupted;
                return Err(RuntimeError::Effect(e));
            }
            runtime.fields.frames = None;
        }
        runtime.fields.frame_count = 0;
        if runtime.fields.actors.is_some() {
            if let Err(e) =
                backend.effect(runtime.fields.view(), RuntimeEffect::ReleaseActors, None)
            {
                runtime.stage = RuntimeStage::DisposalInterrupted;
                return Err(RuntimeError::Effect(e));
            }
            runtime.fields.actors = None;
        }
        runtime.fields.actor_count = 0;
        runtime.stage = RuntimeStage::Done;
        Ok(())
    }
}
/// DETECTOR_ISSIGNAL payload: actor register plus the two jump labels.
type DetectorSignalPayload = (i32, Box<[u8]>, Box<[u8]>);
struct Process<'a, B> {
    owner: &'a mut Option<ActorReferenceId>,
    /// The owning program's vtable selects derived dispatch: Detector-vtable
    /// programs run C_detector::Process (GAME RVA 0x33d10) arms before the
    /// base C_program::Process switch, mirroring the native override.
    vtable: ProgramVtable,
    stage: &'a mut RuntimeStage,
    flags: &'a mut RuntimeFlags,
    instructions: &'a InstructionStorage,
    last_pc: &'a mut u32,
    elapsed: &'a mut u32,
    command_budget_bits: &'a mut u32,
    actor_count: &'a mut u32,
    frame_count: &'a mut u32,
    actors: &'a mut Option<Box<[RuntimeReferenceSlot<ActorReferenceId>]>>,
    frames: &'a mut Option<Box<[RuntimeReferenceSlot<FrameReferenceId>]>>,
    float_count: &'a mut u32,
    floats: &'a mut Option<Box<[f32]>>,
    gosub_stack: &'a mut Vec<u32>,
    command_time: &'a mut u32,
    event_command_time: &'a mut u32,
    event_time: &'a mut u32,
    game_clock: &'a Option<GameClockSource>,
    random_source: &'a Option<GameRandomSource>,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> Process<'_, B> {
    /// Original actor-register read shared by register-addressed commands:
    /// negative or out-of-range registers and empty slots resolve to no
    /// actor, matching the native register-validity guards.
    fn actor_register(&self, register: i32) -> Option<ActorReferenceId> {
        if register < 0 {
            return None;
        }
        match self.actors.as_deref()?.get(register as usize)? {
            RuntimeReferenceSlot::Reference(actor) => Some(*actor),
            _ => None,
        }
    }
    /// Original frame-register read shared by register-addressed commands:
    /// negative or out-of-range registers and empty slots resolve to no frame.
    fn frame_register(&self, register: i32) -> Option<FrameReferenceId> {
        if register < 0 {
            return None;
        }
        match self.frames.as_deref()?.get(register as usize)? {
            RuntimeReferenceSlot::Reference(frame) => Some(*frame),
            _ => None,
        }
    }
    /// Original reverse scan over `act_mission->GetActors()` for
    /// `POLICEMANAGER_ADD` (136) and `POLICEMANAGER_DEL` (137)
    /// (`C_program.cpp:5060-5094`): matches the last `ACTOR_ENTITY | ACTOR_PLAYER`
    /// whose frame name equals `name` ASCII case-insensitively (`_stricmp`),
    /// returning the actor plus its car when that car is `ACTOR_CAR`.
    fn find_named_human_in_primary(
        &mut self,
        name: &[u8],
    ) -> Result<Option<(ActorReferenceId, Option<ActorReferenceId>)>, RuntimeError> {
        let world = self.backend.lookup_world().map_err(RuntimeError::Lookup)?;
        let primary: Vec<Option<ActorReferenceId>> =
            world.primary().map_err(RuntimeError::Lookup)?.to_vec();
        for actor in primary.into_iter().rev().flatten() {
            let Some(car) = world.human_car(actor).map_err(RuntimeError::Lookup)? else {
                continue;
            };
            let Some(frame) = world.actor_frame(actor).map_err(RuntimeError::Lookup)? else {
                continue;
            };
            let frame_view = world
                .frames()
                .map_err(RuntimeError::Lookup)?
                .frame(frame)
                .map_err(|error| RuntimeError::Lookup(error.into()))?;
            if let Some(frame_name) = frame_view.name {
                if frame_name.eq_ignore_ascii_case(name) {
                    let valid_car = match car {
                        Some(car_id)
                            if world
                                .is_car_usable(car_id)
                                .map_err(RuntimeError::Lookup)?
                                .is_some() =>
                        {
                            Some(car_id)
                        }
                        _ => None,
                    };
                    return Ok(Some((actor, valid_car)));
                }
            }
        }
        Ok(None)
    }
    /// The HUD lives value the property and wingman commands show: current
    /// energy as a whole percentage of its maximum, at least 1 unless the
    /// human is dead (C_program.cpp:4489-4500, 4837-4840).
    fn hud_lives(&mut self, actor: ActorReferenceId) -> Result<u32, RuntimeError> {
        let world = self.backend.lookup_world().map_err(RuntimeError::Lookup)?;
        let read = world
            .human_property(actor, crate::human_actor::HUMAN_PROPERTY_ENERGY)
            .map_err(RuntimeError::Lookup)?
            .ok_or(RuntimeError::Domain("hud lives read on a non-human"))?;
        let dead = world.actor_dead(actor).map_err(RuntimeError::Lookup)?;
        let mut lives = ftol_low_word(read.current / read.max * 100.0);
        if !dead {
            lives = lives.max(1);
        }
        Ok(lives as u32)
    }
    /// Current legacy integer words (the Remaining parameter family).
    fn current_remaining_words(
        &self,
        state: &ResetState,
    ) -> Result<Vec<Option<i32>>, RuntimeError> {
        self.instructions
            .active()
            .get(state.program_counter as usize)
            .and_then(|instruction| instruction.parameter.as_ref())
            .and_then(|parameter| parameter.remaining_parameter())
            .map(|parameter| parameter.values().to_vec())
            .ok_or(RuntimeError::Domain("current integer words unavailable"))
    }
    /// Current HUMAN_SETPROPERTY/GETPROPERTY payload.
    fn current_human_property(&self, state: &ResetState) -> Option<&HumanPropertyParameter> {
        self.instructions
            .active()
            .get(state.program_counter as usize)
            .and_then(|instruction| instruction.parameter.as_ref())
            .and_then(|parameter| parameter.human_property_parameter())
    }
    /// The shared register and type guards of the property commands: None
    /// for an out-of-range or empty register or a non-human, which the
    /// original skips; else the live property read.
    fn human_property_target(
        &mut self,
        register: i32,
        property: usize,
    ) -> Result<Option<crate::script_lookup::HumanPropertyRead>, RuntimeError> {
        if register >= *self.actor_count as i32 {
            return Ok(None);
        }
        let Some(actor) = self.actor_register(register) else {
            return Ok(None);
        };
        self.backend
            .lookup_world()
            .map_err(RuntimeError::Lookup)?
            .human_property(actor, property)
            .map_err(RuntimeError::Lookup)
    }
    /// Current ACT_SETSTATE payload: the actor register (negative selects the
    /// script's own actor) and the decoded state keyword.
    fn act_state_payload(&self, state: &ResetState) -> Result<(i32, ActState), RuntimeError> {
        let parameter = self
            .instructions
            .active()
            .get(state.program_counter as usize)
            .and_then(|instruction| instruction.parameter.as_ref())
            .and_then(|parameter| parameter.act_state_parameter())
            .ok_or(RuntimeError::Domain(
                "current act-state parameter unavailable",
            ))?;
        let actor = parameter
            .actor()
            .ok_or(RuntimeError::Domain("current act-state actor unavailable"))?;
        let state = parameter
            .state()
            .ok_or(RuntimeError::Domain("current act-state value unavailable"))?;
        Ok((actor, state))
    }
    /// Current SETEVENT payload: actor register, event id and unquoted label.
    fn set_event_payload(&self, state: &ResetState) -> Result<(i32, i32, Box<[u8]>), RuntimeError> {
        let parameter = self
            .instructions
            .active()
            .get(state.program_counter as usize)
            .and_then(|instruction| instruction.parameter.as_ref())
            .and_then(|parameter| parameter.set_event_parameter())
            .ok_or(RuntimeError::Domain(
                "current set-event parameter unavailable",
            ))?;
        let register = parameter.register().ok_or(RuntimeError::Domain(
            "current set-event register unavailable",
        ))?;
        let event = parameter
            .event()
            .ok_or(RuntimeError::Domain("current set-event id unavailable"))?;
        let label = parameter
            .label()
            .ok_or(RuntimeError::Domain("current set-event label unavailable"))?
            .to_vec()
            .into_boxed_slice();
        Ok((register, event, label))
    }
    /// Current DETECTOR_ISSIGNAL payload: actor register and the two jump
    /// labels selected by the live signal bit.
    fn detector_signal_payload(
        &self,
        state: &ResetState,
    ) -> Result<DetectorSignalPayload, RuntimeError> {
        let parameter = self
            .instructions
            .active()
            .get(state.program_counter as usize)
            .and_then(|instruction| instruction.parameter.as_ref())
            .and_then(|parameter| parameter.detector_signal_parameter())
            .ok_or(RuntimeError::Domain(
                "current detector-signal parameter unavailable",
            ))?;
        let register = parameter.register().ok_or(RuntimeError::Domain(
            "current detector-signal register unavailable",
        ))?;
        let label1 = parameter
            .label1()
            .ok_or(RuntimeError::Domain(
                "current detector-signal label1 unavailable",
            ))?
            .to_vec()
            .into_boxed_slice();
        let label2 = parameter
            .label2()
            .ok_or(RuntimeError::Domain(
                "current detector-signal label2 unavailable",
            ))?
            .to_vec()
            .into_boxed_slice();
        Ok((register, label1, label2))
    }
    /// Original detector-actor resolution shared by DETECTOR_SETSIGNAL and
    /// DETECTOR_ISSIGNAL (mafia-re 113b5b6 game/mission/C_program.cpp:3341-3365):
    /// a negative register keeps the script's own actor, an in-range register
    /// reads the live slot (an empty slot resolves to no actor, matching the
    /// native overwrite with NULL), and an out-of-range register without
    /// backing keeps the owner, like the ACT_SETSTATE arm.
    fn detector_actor(&self, register: i32) -> Option<ActorReferenceId> {
        if register < 0 {
            *self.owner
        } else if let Some(slots) = self.actors.as_deref() {
            if (register as usize) < slots.len() {
                match &slots[register as usize] {
                    RuntimeReferenceSlot::Reference(actor) => Some(*actor),
                    _ => None,
                }
            } else {
                *self.owner
            }
        } else {
            *self.owner
        }
    }
    /// Current `{` payload: the decoded command-block mode word.
    fn block_payload(&self, state: &ResetState) -> Result<BlockParameter, RuntimeError> {
        self.instructions
            .active()
            .get(state.program_counter as usize)
            .and_then(|instruction| instruction.parameter.as_ref())
            .and_then(|parameter| parameter.block_parameter())
            .cloned()
            .ok_or(RuntimeError::Domain("current block parameter unavailable"))
    }
    /// Current IFFLTINRANGE payload: float-bank register, inclusive bounds
    /// and jump label.
    fn ifflt_payload(&self, state: &ResetState) -> Result<IfFltParameter, RuntimeError> {
        self.instructions
            .active()
            .get(state.program_counter as usize)
            .and_then(|instruction| instruction.parameter.as_ref())
            .and_then(|parameter| parameter.ifflt_parameter())
            .cloned()
            .ok_or(RuntimeError::Domain("current range parameter unavailable"))
    }
    /// Current four-integer payload (TIMERON/HUMAN_ADDWEAPON and group).
    fn quad_payload(&self, state: &ResetState) -> Result<[i32; 4], RuntimeError> {
        let parameter = self
            .instructions
            .active()
            .get(state.program_counter as usize)
            .and_then(|instruction| instruction.parameter.as_ref())
            .and_then(|parameter| parameter.quad_parameter())
            .ok_or(RuntimeError::Domain("current quad parameter unavailable"))?;
        let values = parameter.values();
        if values.iter().all(|value| value.is_some()) {
            Ok([
                values[0].unwrap(),
                values[1].unwrap(),
                values[2].unwrap(),
                values[3].unwrap(),
            ])
        } else {
            Err(RuntimeError::Domain("current quad values unavailable"))
        }
    }
    /// C_entity::Process owner-command dispatch (GAME 0x51fda0) for the
    /// commands whose effects are fully evidenced: WAIT parks on the flag
    /// protocol, VIDIM/SHUT_UP/NAPRDELIVAUTE/FOLLOWPLAYER apply their words.
    /// The actor stays the authoritative state owner: every value is loaded
    /// through the lookup backend and round-tripped back after the command.
    /// WAIT's timer branch and the 0x2000/0x200 advance protocol have no
    /// producer yet; parked waits stay, which matches the native wait while
    /// its game condition is unmet.
    fn dispatch_entity(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
    ) -> Result<Advance, RuntimeError> {
        let owner = *self.owner;
        let world = self.backend.lookup_world().map_err(RuntimeError::Lookup)?;
        let mut process = world
            .load_entity_process_state(owner)
            .map_err(RuntimeError::Lookup)?;
        let advance = match opcode {
            0x1000 => {
                // ENEMY_MOVE (jp_ai_entity.cpp:8018, 9848):
                // word(0) = waypoint node ID (literal or flt[reg]), word(1) = optional "run".
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let word0 = param.word(0).ok_or(RuntimeError::Domain(
                    "current entity move target unavailable",
                ))?;
                let run = param
                    .word(1)
                    .is_some_and(|w| w.eq_ignore_ascii_case(b"run"));
                let mut buf = word0.to_vec();
                buf.push(0);
                let node_id = match flow_parameters::decode_flow_operand(&mut buf) {
                    Ok(Some(op)) => {
                        let raw = if op.register < 0 {
                            op.value
                        } else if (*self.float_count as i32) > op.register {
                            self.resolve_float(op.register, op.value).unwrap_or(-1.0)
                        } else {
                            -1.0
                        };
                        if raw.is_finite() {
                            raw as i32
                        } else {
                            -1
                        }
                    }
                    _ => ascii_integer_prefix(word0).unwrap_or(-1),
                };
                if run {
                    process.process_flags |= 0x4;
                } else {
                    process.process_flags &= !0x4;
                }
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    self.effect(
                        state,
                        RuntimeEffect::EntityMove {
                            actor,
                            node_id,
                            run,
                        },
                    )?;
                }
                return Ok(Advance::Next);
            }
            0x1001 => {
                // ENEMY_PLAYANIM (jp_ai_entity.cpp:8032, 9907):
                // word(0) = anim name (quoted), word(1) = optional result_reg,
                // word(2) = optional "SIMPLE".
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let raw0 = param.word(0).unwrap_or(b"unknown");
                let trimmed = if raw0.len() >= 2 && raw0[0] == b'"' && raw0[raw0.len() - 1] == b'"'
                {
                    &raw0[1..raw0.len() - 1]
                } else {
                    raw0
                };
                let mut name = [0u8; 56];
                let copy_len = trimmed.len().min(name.len());
                name[..copy_len].copy_from_slice(&trimmed[..copy_len]);
                let starts_with_signed_digit = |w: &[u8]| -> bool {
                    let mut iter = w.iter().copied().skip_while(|b| b.is_ascii_whitespace());
                    match iter.next() {
                        Some(b) if b.is_ascii_digit() => true,
                        Some(b'+' | b'-') => iter.next().is_some_and(|b| b.is_ascii_digit()),
                        _ => false,
                    }
                };
                let (result_reg, simple) = match param.word(1) {
                    Some(w) if w.eq_ignore_ascii_case(b"simple") => (-1, true),
                    Some(w) => {
                        let reg = if starts_with_signed_digit(w) {
                            ascii_integer_prefix(w).unwrap_or(-1)
                        } else {
                            -1
                        };
                        let simple = param
                            .word(2)
                            .is_some_and(|w2| w2.eq_ignore_ascii_case(b"simple"));
                        (reg, simple)
                    }
                    None => (-1, false),
                };
                if result_reg >= 0 && (*self.float_count as i32) > result_reg {
                    if let Some(bank) = self.floats.as_mut() {
                        if let Some(slot) = bank.get_mut(result_reg as usize) {
                            *slot = 0.0;
                        }
                    }
                }
                process.process_flags |= 0x2;
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    self.effect(
                        state,
                        RuntimeEffect::EntityPlayAnim {
                            actor,
                            name,
                            name_len: copy_len as u8,
                            simple,
                        },
                    )?;
                }
                return Ok(Advance::Next);
            }
            0x1003 => {
                // ENEMY_LOOKTO (jp_ai_entity.cpp:8074, 9956):
                // word(0) = target frame or actor register index (numeric, `flt[N]`, `act[N]`, or `frm[N]`).
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let word0 = param.word(0).ok_or(RuntimeError::Domain(
                    "current entity look target unavailable",
                ))?;
                let trimmed = trim_ascii_whitespace(word0);
                let target = if let Some(act_reg) = parse_indexed(trimmed, b"act") {
                    if act_reg >= 0 && (*self.actor_count as i32) > act_reg {
                        self.actor_register(act_reg).map(ScriptLookTarget::Actor)
                    } else {
                        None
                    }
                } else if let Some(frm_reg) = parse_indexed(trimmed, b"frm") {
                    if frm_reg >= 0 && (*self.frame_count as i32) > frm_reg {
                        self.frame_register(frm_reg).map(ScriptLookTarget::Frame)
                    } else {
                        None
                    }
                } else {
                    let reg = if let Some(flt_reg) = parse_indexed(trimmed, b"flt") {
                        if flt_reg >= 0 && (*self.float_count as i32) > flt_reg {
                            let raw = self.resolve_float(flt_reg, 0.0).unwrap_or(-1.0);
                            if raw.is_finite() {
                                raw as i32
                            } else {
                                -1
                            }
                        } else {
                            -1
                        }
                    } else {
                        parse_strict_int(trimmed).unwrap_or(-1)
                    };
                    if reg >= 0 {
                        if (*self.frame_count as i32) > reg {
                            self.frame_register(reg).map(ScriptLookTarget::Frame)
                        } else {
                            None
                        }
                        .or_else(|| {
                            if (*self.actor_count as i32) > reg {
                                self.actor_register(reg).map(ScriptLookTarget::Actor)
                            } else {
                                None
                            }
                        })
                    } else {
                        None
                    }
                };
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    self.effect(state, RuntimeEffect::EntityLookTo { actor, target })?;
                }
                return Ok(Advance::Next);
            }
            0x1004 => {
                if process.process_flags & 0x20 == 0 {
                    if process.process_flags & 0x10 == 0 {
                        Advance::Stay
                    } else {
                        Advance::Next
                    }
                } else {
                    Advance::Stay
                }
            }
            0x100b => {
                // ENEMY_MOVE_TO_CAR (jp_ai_entity.cpp:8243, 10228):
                // word(0) = car actor reg, word(1) = seat index,
                // word(2) = optional "run" keyword or MOVETOCARF_* bitmask.
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let car_reg = param
                    .word(0)
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"act").or_else(|| parse_strict_int(trimmed))
                    })
                    .unwrap_or(-1);
                let car = if car_reg >= 0 && (*self.actor_count as i32) > car_reg {
                    self.actor_register(car_reg)
                } else {
                    None
                };
                let seat = param
                    .word(1)
                    .and_then(|w| ascii_integer_prefix(w).ok())
                    .unwrap_or(0);
                let run = param.word(2).is_some_and(|w| {
                    w.eq_ignore_ascii_case(b"run")
                        || ascii_integer_prefix(w).is_ok_and(|flags| (flags & 1) != 0)
                });
                if run {
                    process.process_flags |= 0x4;
                } else {
                    process.process_flags &= !0x4;
                }
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    self.effect(
                        state,
                        RuntimeEffect::EntityMoveToCar {
                            actor,
                            car,
                            seat,
                            run,
                        },
                    )?;
                }
                return Ok(Advance::Next);
            }
            0x1026 => {
                // ENEMY_LOCKSTATE (jp_ai_entity.cpp:8759, 11156):
                // word(0) = state keyword, word(1) = optional time float,
                // word(2) = optional "NOW" | "UNLOCK".
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let (ai_state, substate) = param
                    .word(0)
                    .map(decode_entity_lockstate_keyword)
                    .unwrap_or((0, 0));
                let time = param
                    .word(1)
                    .and_then(|w| crate::program_parameters::ascii_float_prefix(w).ok())
                    .filter(|v| v.is_finite())
                    .unwrap_or(0.0);
                let lock_mode: u8 = match param.word(2) {
                    Some(w) if w.eq_ignore_ascii_case(b"now") => 1,
                    Some(w) if w.eq_ignore_ascii_case(b"unlock") => 2,
                    _ => 0,
                };
                // Guard fight substates set ESCRIPTF_IGNORE_CORPSE (0x100000).
                if lock_mode != 2 && ai_state == 3 && matches!(substate, 5..=7) {
                    process.process_flags |= 0x100000;
                }
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    self.effect(
                        state,
                        RuntimeEffect::EntityLockState {
                            actor,
                            state: ai_state,
                            substate,
                            lock_mode,
                            time_bits: time.to_bits(),
                        },
                    )?;
                }
                return Ok(Advance::Next);
            }
            0x102a => {
                // ENEMY_GROUP_NEW (jp_ai_entity.cpp:8861, 11264):
                // word(0) = float register index receiving newly allocated group ID.
                let reg = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .and_then(|parameter| parameter.word(0))
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"flt").or_else(|| parse_strict_int(trimmed))
                    })
                    .unwrap_or(-1);
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    if reg >= 0 && (*self.float_count as i32) > reg {
                        self.effect(
                            state,
                            RuntimeEffect::EntityGroupNew {
                                actor,
                                float_register: reg as usize,
                            },
                        )?;
                    }
                }
                return Ok(Advance::Next);
            }
            0x102b => {
                // ENEMY_GROUP_ADD (jp_ai_entity.cpp:8875, 11294):
                // word(0) = group float register (or direct ID), word(1) = member actor reg,
                // word(2) = optional role/priority.
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let word0 = param.word(0).ok_or(RuntimeError::Domain(
                    "current entity group operand unavailable",
                ))?;
                let trimmed0 = trim_ascii_whitespace(word0);
                let group_id = if let Some(flt_reg) = parse_indexed(trimmed0, b"flt") {
                    if flt_reg >= 0 && (*self.float_count as i32) > flt_reg {
                        let raw = self.resolve_float(flt_reg, 0.0).unwrap_or(0.0);
                        if raw.is_finite() && raw >= 0.0 {
                            raw as u32
                        } else {
                            0
                        }
                    } else {
                        0
                    }
                } else {
                    let raw_idx = parse_strict_int(trimmed0).unwrap_or(-1);
                    if raw_idx >= 0 && (*self.float_count as i32) > raw_idx {
                        let stored = self
                            .floats
                            .as_deref()
                            .and_then(|bank| bank.get(raw_idx as usize).copied())
                            .unwrap_or(0.0);
                        if stored.is_finite() && stored >= 0.0 {
                            stored as u32
                        } else {
                            0
                        }
                    } else if raw_idx >= 0 {
                        raw_idx as u32
                    } else {
                        0
                    }
                };
                let member_reg = param
                    .word(1)
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"act").or_else(|| parse_strict_int(trimmed))
                    })
                    .unwrap_or(-1);
                let member = if member_reg >= 0 && (*self.actor_count as i32) > member_reg {
                    self.actor_register(member_reg)
                } else {
                    None
                };
                let priority = param
                    .word(2)
                    .and_then(|w| ascii_integer_prefix(w).ok())
                    .unwrap_or(0);
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    self.effect(
                        state,
                        RuntimeEffect::EntityGroupAdd {
                            actor,
                            group_id,
                            member,
                            priority,
                        },
                    )?;
                }
                return Ok(Advance::Next);
            }
            0x101a | 0x1031 | 0x1034 | 0x103a | 0x103b => {
                let word = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .and_then(|parameter| parameter.word(0))
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                match opcode {
                    0x101a => {
                        let bits = decode_entity_vidim_bits(word);
                        if bits == 0 {
                            process.visibility_bits &= !2;
                        } else if bits == 1 {
                            process.visibility_bits |= 2;
                        }
                    }
                    0x1031 => {
                        process.shut_up = u8::from(decode_entity_yes_no(word) == 0);
                    }
                    0x1034 => {
                        if word.eq_ignore_ascii_case(b"tretera") {
                            process.process_flags |= 0x4000;
                        } else {
                            process.process_flags &= !0x4000;
                        }
                    }
                    0x103a => {
                        if decode_entity_yes_no_other(word) == 1 {
                            process.process_flags |= 0x8000;
                        } else {
                            process.process_flags &= !0x8000;
                        }
                    }
                    _ => {
                        if decode_entity_yes_no_other(word) == 1 {
                            process.process_flags |= 0x10000;
                        } else {
                            process.process_flags &= !0x10000;
                        }
                    }
                }
                Advance::Next
            }
            _ => return Err(RuntimeError::UnsupportedCommand(opcode)),
        };
        self.backend
            .lookup_world()
            .map_err(RuntimeError::Lookup)?
            .store_entity_process_state(owner, &process)
            .map_err(RuntimeError::Lookup)?;
        Ok(advance)
    }
    fn value_at(&self, state: &ResetState) -> Result<i32, RuntimeError> {
        self.instructions
            .active()
            .get(state.program_counter as usize)
            .and_then(|i| i.parameter.as_ref())
            .and_then(|p| p.parameter())
            .and_then(|p| p.value())
            .ok_or(RuntimeError::Domain("current scalar parameter unavailable"))
    }
    /// Current instruction's two-integer payload, in order. Native reads
    /// `((int *)params)[0..2]`; a missing or partial pair stops dispatch
    /// instead of inventing operands.
    fn pair_ints(&self, state: &ResetState) -> Result<[i32; 2], RuntimeError> {
        let values = self
            .instructions
            .active()
            .get(state.program_counter as usize)
            .and_then(|i| i.parameter.as_ref())
            .and_then(|p| p.pair_parameter())
            .map(|p| p.values())
            .ok_or(RuntimeError::Domain("current pair parameter unavailable"))?;
        match values {
            [Some(first), Some(second)] => Ok([first, second]),
            _ => Err(RuntimeError::Domain("current pair values unavailable")),
        }
    }
    /// Current Detector-vtable owner, implicit in every C_detector::Process
    /// arm (the scan and the flag/collision arms all run for the script's own
    /// detector, never through an actor register). Missing owners report like
    /// the entity arms ("entity command without owner" via the world), so the
    /// scheduler wrapper passes them through unwrapped.
    fn detector_owner(&self) -> Result<ActorReferenceId, RuntimeError> {
        (*self.owner).ok_or(RuntimeError::Lookup(
            crate::script_lookup::LookupError::Backend("detector command without owner".into()),
        ))
    }
    /// C_detector::Process dispatch (mafia-re 113b5b6
    /// game/actors/C_detector.cpp:189-271, GAME RVA 0x33d10) for
    /// Detector-vtable programs. Only the six detector commands route here
    /// (the match guard at the call site); every other opcode runs the base
    /// C_program::Process switch, which is the native default arm
    /// (`C_program::Process(time)` with `add_time = false`, since the shared
    /// dispatch top already added this tick's delta once).
    /// Clock model: arms that stay on their command (no NextCommand) return
    /// Stay and keep the top-added delta; arms that take NextCommand then add
    /// time return DetectorNext, whose tail resets to exactly this tick's
    /// delta (NextCommand zeroes, then `command_time += time`).
    fn dispatch_detector(
        &mut self,
        state: &mut ResetState,
        opcode: u32,
    ) -> Result<Advance, RuntimeError> {
        match opcode {
            38 => {
                // CMD_PROGRAM_STORAGE (C_detector.cpp:198-203): inactive where
                // the script runs no other's code. Without a saved-code chain
                // the actor parks in ACTSTATE_NONE (2, C_actor.h:61-63); with
                // one it advances. Fresh admission never carries a saved-code
                // chain (S_saved_code at C_program.h:679-684; the Done domain
                // check rejects nonempty return storage), so only the parking
                // branch runs here, staying on the command.
                let owner = self.detector_owner()?;
                self.backend
                    .set_actor_act_state(owner, 2)
                    .map_err(RuntimeError::Lookup)?;
                Ok(Advance::Stay)
            }
            29 => {
                // CMD_DETECTOR_INRANGE (C_detector.cpp:205-227): count the
                // live active actors near enough to the detector into the
                // register, then NextCommand plus the tick's delta.
                let values = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.remaining_parameter())
                    .map(|parameter| parameter.values())
                    .ok_or(RuntimeError::Domain(
                        "current inrange parameter unavailable",
                    ))?;
                let inrange = DetectorInRangeParameter::from_words(values)
                    .ok_or(RuntimeError::Domain("current inrange words unavailable"))?;
                let owner = self.detector_owner()?;
                let num = *self.float_count as i32;
                if num > inrange.register && inrange.register >= 0 {
                    let bank = self.floats.as_mut().ok_or(RuntimeError::Domain(
                        "float bank unavailable for admitted count",
                    ))?;
                    let slot =
                        bank.get_mut(inrange.register as usize)
                            .ok_or(RuntimeError::Domain(
                                "float destination outside admitted bank",
                            ))?;
                    *slot = 0.0;
                    // Live scan (C_detector.cpp:212-223): the detector's own
                    // frame, human-type mask and the game active-actor vector
                    // are reread here; each candidate's frame and position are
                    // read live like GETACTORSDIST, never from a snapshot.
                    let world = self.backend.lookup_world().map_err(RuntimeError::Lookup)?;
                    let human_types = world
                        .detector_human_types(owner)
                        .map_err(RuntimeError::Lookup)?;
                    let detector_frame = world.actor_frame(owner).map_err(RuntimeError::Lookup)?;
                    if let Some(detector_frame) = detector_frame {
                        let detector_pos = world
                            .frame_world_position(detector_frame)
                            .map_err(RuntimeError::Lookup)?;
                        // Copy the membership vector first: the per-candidate
                        // position reads below need the world mutably, which
                        // the borrowed slice would forbid.
                        let active: Vec<ActorReferenceId> = world
                            .active_actors()
                            .map_err(RuntimeError::Lookup)?
                            .iter()
                            .flatten()
                            .copied()
                            .collect();
                        for actor in active {
                            let candidate = world
                                .detector_inrange_candidate(actor)
                                .map_err(RuntimeError::Lookup)?;
                            let Some((frame, human_type)) = candidate else {
                                continue;
                            };
                            if human_type & human_types == 0 {
                                continue;
                            }
                            let Some(frame) = frame else {
                                // Frameless host-only actor: skip like the
                                // frameless GETACTORSDIST actors keep 0.0.
                                continue;
                            };
                            let pos = world
                                .frame_world_position(frame)
                                .map_err(RuntimeError::Lookup)?;
                            let dx = detector_pos[0] - pos[0];
                            let dy = detector_pos[1] - pos[1];
                            let dz = detector_pos[2] - pos[2];
                            if dx * dx + dy * dy + dz * dz <= inrange.range_squared {
                                let bank = self.floats.as_mut().ok_or(RuntimeError::Domain(
                                    "float bank unavailable for admitted count",
                                ))?;
                                let slot = bank.get_mut(inrange.register as usize).ok_or(
                                    RuntimeError::Domain("float destination outside admitted bank"),
                                )?;
                                *slot += 1.0;
                            }
                        }
                    }
                    // A frameless detector keeps the zeroed register, like the
                    // frameless GETACTORSDIST actors keep their 0.0.
                }
                Ok(Advance::DetectorNext)
            }
            32 => {
                // CMD_DETECTOR_WAITFORUSE (C_detector.cpp:453-459, CreateUO 0x433b80):
                // waits until the player uses it. Drops any prior use object and
                // arms CreateUO(first, second == 0), parking in ACTSTATE_INACTIVE
                // on the command until UseDetector() advances past it.
                let values = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.remaining_parameter())
                    .map(|parameter| parameter.values())
                    .ok_or(RuntimeError::Domain(
                        "current waitforuse parameter unavailable",
                    ))?;
                let wait = DetectorWaitForUseParameter::from_words(values)
                    .ok_or(RuntimeError::Domain("current waitforuse words unavailable"))?;
                let owner = self.detector_owner()?;
                let create_result = self.backend.lookup_world().and_then(|world| {
                    world.detector_create_use_object(owner, wait.first, wait.second_negated)
                });
                match create_result {
                    Ok(()) => Ok(Advance::Stay),
                    Err(crate::script_lookup::LookupError::UnsupportedWorldBackend)
                        if self.game_clock.is_some() =>
                    {
                        let pc_before = state.program_counter;
                        self.effect(
                            state,
                            RuntimeEffect::DetectorWaitForUse {
                                actor: owner,
                                action: wait.first,
                                in_sector: wait.second_negated,
                            },
                        )?;
                        if state.program_counter != pc_before {
                            state.program_counter = pc_before;
                            Ok(Advance::DetectorNext)
                        } else {
                            match self.backend.set_actor_act_state(owner, 1) {
                                Ok(())
                                | Err(crate::script_lookup::LookupError::UnsupportedWorldBackend) =>
                                    {}
                                Err(error) => return Err(RuntimeError::Lookup(error)),
                            }
                            state.continuation = 0;
                            Ok(Advance::Stay)
                        }
                    }
                    Err(error) => Err(RuntimeError::Lookup(error)),
                }
            }
            33 => {
                // CMD_DETECTOR_WAITFORHIT (C_detector.cpp:238-247): waits for
                // a hit with static collisions, unless dynamic ones run. The
                // arm stays on the command (no NextCommand) while it latches.
                let owner = self.detector_owner()?;
                let world = self.backend.lookup_world().map_err(RuntimeError::Lookup)?;
                let mut flags = world
                    .detector_collision_flags(owner)
                    .map_err(RuntimeError::Lookup)?;
                if !flags.dyn_colls {
                    flags.wait_for_hit = true;
                    world
                        .set_detector_collision_flags(owner, flags)
                        .map_err(RuntimeError::Lookup)?;
                    // ACTSTATE_INACTIVE (C_actor.h:61-63).
                    self.backend
                        .set_actor_act_state(owner, 1)
                        .map_err(RuntimeError::Lookup)?;
                    // Both collision calls await the dynamic-collision owner
                    // (CreateColls itself is a STUB, GAME 0x4330b0) and refuse
                    // loudly below; never a silent no-op.
                    let world = self.backend.lookup_world().map_err(RuntimeError::Lookup)?;
                    world
                        .detector_erase_colls(owner)
                        .map_err(RuntimeError::Lookup)?;
                    world
                        .detector_create_colls(owner, false)
                        .map_err(RuntimeError::Lookup)?;
                    Ok(Advance::Stay)
                } else {
                    Ok(Advance::DetectorNext)
                }
            }
            346 => {
                // CMD_DETECTOR_CREATEDYNCOLL (C_detector.cpp:249-256): latch
                // dynamic collisions unless waiting for a hit or already
                // latched, then advance past the command either way.
                let owner = self.detector_owner()?;
                let world = self.backend.lookup_world().map_err(RuntimeError::Lookup)?;
                let mut flags = world
                    .detector_collision_flags(owner)
                    .map_err(RuntimeError::Lookup)?;
                if !flags.wait_for_hit && !flags.dyn_colls {
                    flags.dyn_colls = true;
                    world
                        .set_detector_collision_flags(owner, flags)
                        .map_err(RuntimeError::Lookup)?;
                    // Both collision calls await the dynamic-collision owner
                    // (CreateColls itself is a STUB, GAME 0x4330b0) and refuse
                    // loudly below; never a silent no-op.
                    world
                        .detector_erase_colls(owner)
                        .map_err(RuntimeError::Lookup)?;
                    world
                        .detector_create_colls(owner, true)
                        .map_err(RuntimeError::Lookup)?;
                }
                Ok(Advance::DetectorNext)
            }
            347 => {
                // CMD_DETECTOR_ERASEDYNCOLL (C_detector.cpp:257-264): drop the
                // dynamic collisions unless waiting for a hit or none run,
                // then advance past the command either way.
                let owner = self.detector_owner()?;
                let world = self.backend.lookup_world().map_err(RuntimeError::Lookup)?;
                let mut flags = world
                    .detector_collision_flags(owner)
                    .map_err(RuntimeError::Lookup)?;
                if !flags.wait_for_hit && flags.dyn_colls {
                    flags.dyn_colls = false;
                    world
                        .set_detector_collision_flags(owner, flags)
                        .map_err(RuntimeError::Lookup)?;
                    // Erase awaits the dynamic-collision owner with the calls
                    // above and refuses loudly below; never a silent no-op.
                    world
                        .detector_erase_colls(owner)
                        .map_err(RuntimeError::Lookup)?;
                }
                Ok(Advance::DetectorNext)
            }
            _ => Err(RuntimeError::Domain(
                "detector dispatch without a detector command",
            )),
        }
    }
    fn effect(
        &mut self,
        state: &mut ResetState,
        effect: RuntimeEffect,
    ) -> Result<(), RuntimeError> {
        let destructive = matches!(
            effect,
            RuntimeEffect::ReleaseActors
                | RuntimeEffect::ReleaseFrames
                | RuntimeEffect::ReleaseFloats
        );
        if destructive {
            *self.stage = RuntimeStage::DisposalInterrupted;
        }
        let result = self.backend.effect(
            RuntimeView {
                flags: self.flags,
                scheduler: state,
                last_pc: self.last_pc,
                elapsed: self.elapsed,
                command_budget_bits: self.command_budget_bits,
                actor_count: self.actor_count,
                frame_count: self.frame_count,
                actors: self.actors,
                frames: self.frames,
                float_count: self.float_count,
                floats: self.floats,
                gosub_stack: self.gosub_stack,
                command_time: self.command_time,
                event_command_time: self.event_command_time,
                event_time: self.event_time,
            },
            effect,
            None,
        );
        if destructive && result.is_ok() {
            *self.stage = RuntimeStage::ProcessInterrupted;
        }
        result.map_err(|detail| {
            if destructive {
                RuntimeError::DestructiveEffect { effect, detail }
            } else {
                RuntimeError::Effect(detail)
            }
        })
    }
    fn flow_payload(&self, state: &ResetState) -> Result<FlowParameter, RuntimeError> {
        self.instructions
            .active()
            .get(state.program_counter as usize)
            .and_then(|i| i.parameter.as_ref())
            .and_then(|p| p.flow_parameter())
            .cloned()
            .ok_or(RuntimeError::Domain("current flow parameter unavailable"))
    }

    /// Reverse label search from the last instruction, ASCII case-insensitive,
    /// matching NextCommand. A missing label is not an error.
    fn jump_to_label(&self, label: &[u8]) -> Option<u32> {
        for (index, instruction) in self.instructions.active().iter().enumerate().rev() {
            if instruction.opcode != 0 {
                continue;
            }
            if let Some(FlowParameter::Label(name)) = instruction
                .parameter
                .as_ref()
                .and_then(|p| p.flow_parameter())
            {
                if name.eq_ignore_ascii_case(label) {
                    return Some(index as u32);
                }
            }
        }
        None
    }
    fn leave_compact_block(&mut self, state: &mut ResetState, up: bool) -> bool {
        if !self.flags.in_block {
            return false;
        }
        let dir: i32 = match self.flags.block_mode {
            1 => -1,
            2 => 1,
            _ => {
                if up {
                    1
                } else {
                    -1
                }
            }
        };
        while let Some(instr) = self
            .instructions
            .active()
            .get(state.program_counter as usize)
        {
            let opcode = instr.opcode;
            if opcode == 70 && dir == -1 {
                break;
            }
            if opcode == 71 && dir == 1 {
                break;
            }
            let next = state.program_counter as i32 + dir;
            if next < 0 {
                state.program_counter = 0;
                self.flags.in_block = false;
                self.flags.block_mode = BLOCK_MODE_NONE;
                break;
            }
            if next as usize >= self.instructions.active().len() {
                let len = self.instructions.active().len();
                self.flags.in_block = false;
                self.flags.block_mode = BLOCK_MODE_NONE;
                if len == 0 {
                    break;
                }
                state.program_counter = (len - 1) as u32;
                break;
            }
            state.program_counter = next as u32;
        }
        if self
            .instructions
            .active()
            .get(state.program_counter as usize)
            .is_none()
        {
            self.flags.in_block = false;
            self.flags.block_mode = BLOCK_MODE_NONE;
        }
        true
    }
    /// Original CMD_BLOCK_BEGIN/CMD_BLOCK_END (mafia-re 113b5b6
    /// game/mission/C_program.cpp:3785/3789): pure program VM state. The
    /// opener sets the compact flag and the decoded `{` mode word; the closer
    /// clears both (BLOCK_MODE_NONE). Nested openers overwrite the mode, as
    /// the original stores without a stack.
    fn dispatch_block(
        &mut self,
        state: &mut ResetState,
        begin: bool,
    ) -> Result<Advance, RuntimeError> {
        if begin {
            let mode = self
                .block_payload(state)?
                .mode()
                .ok_or(RuntimeError::Domain("current block mode unavailable"))?;
            self.flags.in_block = true;
            self.flags.block_mode = mode;
        } else {
            self.flags.in_block = false;
            self.flags.block_mode = BLOCK_MODE_NONE;
        }
        Ok(Advance::Next)
    }
    /// Original CMD_IFFLTINRANGE (mafia-re 113b5b6
    /// game/mission/C_program.cpp:3274): an inclusive float-range test on a
    /// live bank register jumps to the label, like NextCommand. A bad
    /// register, a missing bank slot, a value outside the closed interval, an
    /// empty label or a missing label all advance instead. NaN never matches,
    /// as both native comparisons are false for it.
    fn dispatch_ifflt_inrange(&mut self, state: &mut ResetState) -> Result<Advance, RuntimeError> {
        let payload = self.ifflt_payload(state)?;
        let (register, min, max, label) = (
            payload
                .register()
                .ok_or(RuntimeError::Domain("current range register unavailable"))?,
            payload.min().ok_or(RuntimeError::Domain(
                "current range lower bound unavailable",
            ))?,
            payload.max().ok_or(RuntimeError::Domain(
                "current range upper bound unavailable",
            ))?,
            payload
                .label()
                .ok_or(RuntimeError::Domain("current range label unavailable"))?
                .to_vec(),
        );
        let inside = register >= 0
            && (*self.float_count as i32) > register
            && self
                .floats
                .as_deref()
                .and_then(|bank| bank.get(register as usize).copied())
                .is_some_and(|value| value >= min && value <= max);
        if inside && !label.is_empty() {
            if let Some(target) = self.jump_to_label(&label) {
                return Ok(Advance::Jump(target));
            }
        }
        Ok(Advance::Next)
    }
    /// Original CMD_FRM_SETON (mafia-re 113b5b6
    /// game/mission/C_program.cpp:3134): the register's frame when the
    /// register names a live slot, else the script actor's frame. An empty
    /// slot, an out-of-range register without an owner, or no frame at all
    /// advances without effect, matching the native `if (frm)` guard. The
    /// world applies the core arena on/off store; sound, chase-camera,
    /// placement, projector and shadow side effects stay deferred with
    /// explicit unavailable markers in its outcome. A refusing world stops
    /// dispatch instead of faking the switch.
    fn dispatch_frm_seton(&mut self, state: &mut ResetState) -> Result<Advance, RuntimeError> {
        let pair = self
            .instructions
            .active()
            .get(state.program_counter as usize)
            .and_then(|instruction| instruction.parameter.as_ref())
            .and_then(|parameter| parameter.pair_parameter())
            .map(|parameter| parameter.values())
            .ok_or(RuntimeError::Domain("current seton parameter unavailable"))?;
        let (register, on_word) = (
            pair[0].ok_or(RuntimeError::Domain("current seton register unavailable"))?,
            pair[1].ok_or(RuntimeError::Domain("current seton switch unavailable"))?,
        );
        let frame = if register >= 0 && (*self.frame_count as i32) > register {
            match self
                .frames
                .as_deref()
                .and_then(|slots| slots.get(register as usize))
            {
                Some(RuntimeReferenceSlot::Reference(frame)) => Some(*frame),
                _ => None,
            }
        } else if let Some(owner) = *self.owner {
            self.backend
                .lookup_world()
                .map_err(RuntimeError::Lookup)?
                .actor_frame(owner)
                .map_err(RuntimeError::Lookup)?
        } else {
            None
        };
        if let Some(frame) = frame {
            self.backend
                .lookup_world()
                .map_err(RuntimeError::Lookup)?
                .set_frame_on(frame, on_word != 0)
                .map_err(RuntimeError::Lookup)?;
        }
        Ok(Advance::Next)
    }

    /// Operand resolution shared by WAIT/LET/IF/GOTO: -1 is the literal, a
    /// valid index reads the live float bank. Any other index is a fail-closed
    /// domain error; the original reads out of bounds there, which safe code
    /// must not reproduce. Counts compare signed, matching the original ints.
    fn resolve_float(&self, register: i32, literal: f32) -> Result<f32, RuntimeError> {
        if register == -1 {
            return Ok(literal);
        }
        let num = *self.float_count as i32;
        if register >= 0 && register < num {
            return self
                .floats
                .as_ref()
                .and_then(|bank| bank.get(register as usize).copied())
                .ok_or(RuntimeError::Domain(
                    "float bank unavailable for admitted count",
                ));
        }
        Err(RuntimeError::Domain("float register outside admitted bank"))
    }

    /// Original `(int)(value + .5f)` truncation for WAIT/GOTO-indirect words.
    /// In-domain values truncate toward zero exactly like the C cast;
    /// out-of-domain inputs saturate where the original is undefined.
    fn wait_word(value: f32) -> u32 {
        (value + 0.5) as i32 as u32
    }

    /// Original `sprintf(label, "%i", ...)` register-indirect jump name.
    fn indirect_label(value: f32) -> String {
        ((value + 0.5) as i32).to_string()
    }
}
/// Post-dispatch program-counter movement. Mirrors NextCommand: every taken
/// path resets the command clock; only staying on WAIT preserves it.
/// DetectorNext is the C_detector::Process detector-arm tail (NextCommand
/// plus `command_time += time`, C_detector.cpp:189-271): the shared dispatch
/// top already added this tick's delta, so the tail resets to exactly that
/// delta instead of zeroing.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Advance {
    Next,
    Jump(u32),
    Stay,
    DetectorNext,
}

pub(crate) struct GlobalReturn(std::sync::Arc<()>);

pub(crate) struct PendingGlobalCall {
    pub caller: GlobalReturn,
    pub target: Box<[u8]>,
}

#[derive(Debug)]
enum ProcessStop {
    CallGlobal(Box<[u8]>),
    Runtime(RuntimeError),
}

/// Original `1.0f / RAND_MAX` multiplier, evaluated once as in the C
/// translation unit.
const RAND_MAX_RECIPROCAL: f32 = 1.0 / 32767.0;

/// Original LET division guard (ls3df.h MRG_ZERO): magnitudes below this
/// divide to zero instead of running the division.
const MRG_ZERO: f32 = 1e-8;

/// C_entity::DecodeParams yes/no word decoding shared by the SHUT_UP,
/// NAPRDELIVAUTE and FOLLOWPLAYER arms. "yes" decodes to 1, "no" to 0; any
/// other admitted word is fail-closed to 0 (the native fallthrough keeps an
/// incidentally matching value there, which no shipped line exercises).
fn decode_entity_yes_no(word: &[u8]) -> u32 {
    u32::from(word.eq_ignore_ascii_case(b"yes"))
}

/// C_entity::DecodeParams NAPRDELIVAUTE/FOLLOWPLAYER word decoding, including
/// the native fallthrough: "yes" stores 1, "no" stores 0, any other admitted
/// word keeps the preseeded 1.
fn decode_entity_yes_no_other(word: &[u8]) -> u32 {
    if word.eq_ignore_ascii_case(b"yes") {
        1
    } else if word.eq_ignore_ascii_case(b"no") {
        0
    } else {
        1
    }
}

/// C_entity::DecodeParams VIDIM word decoding: the comparator maps "0" and
/// "<|>" to 1.0 and everything else to 0.0, and the Process compares the
/// float bits, so only 0.0 clears the blind bit while the 1 branch is dead
/// by decode. Both stages are mirrored exactly.
fn decode_entity_vidim_bits(word: &[u8]) -> u32 {
    if word.eq_ignore_ascii_case(b"0") || word.eq_ignore_ascii_case(b"<|>") {
        0x3f800000
    } else {
        0
    }
}

fn trim_ascii_whitespace(word: &[u8]) -> &[u8] {
    let start = word
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(word.len());
    let end = word
        .iter()
        .rposition(|b| !b.is_ascii_whitespace())
        .map_or(start, |i| i + 1);
    &word[start..end]
}

fn parse_strict_int(s: &[u8]) -> Option<i32> {
    let mut iter = s.iter().copied();
    let first = iter.next()?;
    let valid_start = match first {
        b if b.is_ascii_digit() => true,
        b'+' | b'-' => iter.next().is_some_and(|b| b.is_ascii_digit()),
        _ => false,
    };
    if valid_start && iter.all(|b| b.is_ascii_digit()) {
        ascii_integer_prefix(s).ok()
    } else {
        None
    }
}

fn parse_indexed(s: &[u8], prefix: &[u8]) -> Option<i32> {
    if s.len() > prefix.len() + 2
        && s[..prefix.len()].eq_ignore_ascii_case(prefix)
        && s[prefix.len()] == b'['
        && *s.last()? == b']'
    {
        parse_strict_int(trim_ascii_whitespace(&s[prefix.len() + 1..s.len() - 1]))
    } else {
        None
    }
}

/// C_entity::DecodeParams LOCKSTATE keyword mapping (jp_ai_entity.cpp:8765-8810).
fn decode_entity_lockstate_keyword(word: &[u8]) -> (u32, u32) {
    if word.eq_ignore_ascii_case(b"fight_dogfight") {
        (3, 0)
    } else if word.eq_ignore_ascii_case(b"fight_guard") {
        (3, 6)
    } else if word.eq_ignore_ascii_case(b"fight_guard_stand") {
        (3, 7)
    } else if word.eq_ignore_ascii_case(b"fight_guard_nohostile") {
        (3, 5)
    } else if word.eq_ignore_ascii_case(b"panic_freeze") {
        (4, 1)
    } else if word.eq_ignore_ascii_case(b"panic_runaway") {
        (4, 0)
    } else if word.eq_ignore_ascii_case(b"hostile_hostile") {
        (2, 2)
    } else if word.eq_ignore_ascii_case(b"hostile_search") {
        (2, 0)
    } else {
        (0, 0)
    }
}

impl<B: RuntimeBackend> SchedulerBackend for Process<'_, B> {
    type Error = ProcessStop;
    fn instructions(&self) -> Result<Option<InstructionView>, ProcessStop> {
        Ok(Some(InstructionView {
            allocation: 0,
            count: self.instructions.logical_end as u32,
        }))
    }
    fn opcode(&self, allocation: u32, index: u32) -> Result<u32, ProcessStop> {
        if allocation != 0 {
            return Err(ProcessStop::Runtime(RuntimeError::Domain(
                "foreign instruction storage",
            )));
        }
        self.instructions
            .active()
            .get(index as usize)
            .map(|i| i.opcode)
            .ok_or(ProcessStop::Runtime(RuntimeError::Domain(
                "instruction index",
            )))
    }
    fn dispatch(&mut self, state: &mut ResetState, delta: i32) -> Result<(), ProcessStop> {
        match self.execute(state, delta).map_err(ProcessStop::Runtime)? {
            Some(name) => Err(ProcessStop::CallGlobal(name)),
            None => Ok(()),
        }
    }
}

impl<B: RuntimeBackend> Process<'_, B> {
    fn execute(
        &mut self,
        state: &mut ResetState,
        delta: i32,
    ) -> Result<Option<Box<[u8]>>, RuntimeError> {
        *self.elapsed = self.elapsed.wrapping_add(delta as u32);
        *self.command_time = self.command_time.wrapping_add(delta as u32);
        let instruction = &self.instructions.active()[state.program_counter as usize];
        let opcode = instruction.opcode;
        let mut advance = Advance::Next;
        match opcode {
            29 | 32 | 33 | 38 | 346 | 347 if self.vtable == ProgramVtable::Detector => {
                // C_detector::Process override (GAME RVA 0x33d10,
                // game/actors/C_detector.cpp:189-271): the six detector arms
                // replace the base switch here. Every other opcode runs the
                // base arms below, which is the native default arm
                // (C_program::Process with add_time = false, since the shared
                // top already added this tick's delta once).
                advance = self.dispatch_detector(state, opcode)?;
            }
            13 | 18 => self.dispatch_lookup(state, opcode == 18)?,
            34 => {
                let value = self.value_at(state)?;
                state.continuation = u8::from(value != 0);
            }
            11 | 12 => {
                let value = self.value_at(state)?;
                let requested = value as u32;
                let actors = opcode == 12;
                let current = if actors {
                    *self.actor_count
                } else {
                    *self.frame_count
                };
                if requested == 0 || (current as i32) < value {
                    let allocated = if actors {
                        self.actors.is_some()
                    } else {
                        self.frames.is_some()
                    };
                    if allocated {
                        self.effect(
                            state,
                            if actors {
                                RuntimeEffect::ReleaseActors
                            } else {
                                RuntimeEffect::ReleaseFrames
                            },
                        )?;
                        if actors {
                            *self.actors = None
                        } else {
                            *self.frames = None
                        }
                    }
                    // Original reloads current PC/instruction parameter after release callback.
                    let requested = self.value_at(state)? as u32;
                    if actors {
                        *self.actor_count = requested
                    } else {
                        *self.frame_count = requested
                    }
                    if requested != 0 {
                        // Host allocation admission is reached only after the
                        // native free/pointer-clear/live reload/count store.
                        if requested > 65536 {
                            return Err(RuntimeError::ReferenceCount(requested));
                        }
                        self.effect(
                            state,
                            if actors {
                                RuntimeEffect::AllocateActors(requested)
                            } else {
                                RuntimeEffect::AllocateFrames(requested)
                            },
                        )?;
                        if actors {
                            *self.actors = Some(
                                vec![RuntimeReferenceSlot::Uninitialized; requested as usize]
                                    .into_boxed_slice(),
                            )
                        } else {
                            *self.frames = Some(
                                vec![RuntimeReferenceSlot::Uninitialized; requested as usize]
                                    .into_boxed_slice(),
                            )
                        }
                        // Native publishes allocation then rereads live count for zero fill.
                        let zero_count = if actors {
                            *self.actor_count
                        } else {
                            *self.frame_count
                        };
                        // Original SHL2 then SHR2 converts the live32-bit
                        // count to the reached number of zeroed reference words.
                        let zero_count = zero_count & 0x3fff_ffff;
                        for index in 0..zero_count as usize {
                            if actors {
                                let slot = self.actors.as_mut().unwrap().get_mut(index).ok_or(
                                    RuntimeError::Domain("zero fill reached beyond allocation"),
                                )?;
                                *slot = RuntimeReferenceSlot::Empty;
                            } else {
                                let slot = self.frames.as_mut().unwrap().get_mut(index).ok_or(
                                    RuntimeError::Domain("zero fill reached beyond allocation"),
                                )?;
                                *slot = RuntimeReferenceSlot::Empty;
                            }
                        }
                    }
                }
            }
            0 => {
                // LABEL has no Process case; the common tail advances past it.
            }
            70 | 71 => {
                advance = self.dispatch_block(state, opcode == 70)?;
            }
            20 => {
                advance = self.dispatch_ifflt_inrange(state)?;
            }
            14 => {
                advance = self.dispatch_frm_seton(state)?;
            }
            17 => {
                // FRM_LINKTO (mafia-re C_program.cpp:3438-3451):
                // links `frame_regs[p[0]]` to `frame_regs[p[1]]`, or to the
                // scene's primary sector when p[1] is out of range or empty.
                let [child_reg, parent_reg] = self.pair_ints(state)?;
                if child_reg >= 0 && (*self.frame_count as i32) > child_reg {
                    if let Some(child) = self.frame_register(child_reg) {
                        let parent = if parent_reg >= 0 && (*self.frame_count as i32) > parent_reg {
                            self.frame_register(parent_reg)
                        } else {
                            None
                        };
                        self.backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .link_frame_to(child, parent)
                            .map_err(RuntimeError::Lookup)?;
                    }
                }
            }
            30 => {
                // SETCOMPASS (mafia-re C_program.cpp:3582-3595):
                // enables HUD compass toward `frame_regs[reg]`, or clears it
                // when `reg` is out of range or empty.
                let reg = self.value_at(state)?;
                let target = if reg >= 0 && (*self.frame_count as i32) > reg {
                    self.frame_register(reg)
                } else {
                    None
                };
                self.effect(state, RuntimeEffect::SetCompass(target))?;
            }
            39 => {
                // DOOR_LOCK (mafia-re C_program.cpp:3618-3625):
                // mutates `DoorState::locked` on target `ACTOR_DOOR`.
                let [actor_reg, locked] = self.pair_ints(state)?;
                if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    if let Some(actor) = self.actor_register(actor_reg) {
                        self.backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .set_door_locked(actor, locked != 0)
                            .map_err(RuntimeError::Lookup)?;
                    }
                }
            }
            41 => {
                // DOOR_ENABLEUS (mafia-re C_program.cpp:3648-3655):
                // toggles `DOORF_NO_USE` in `DoorState::flags` on target `ACTOR_DOOR`.
                let [actor_reg, enabled] = self.pair_ints(state)?;
                if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    if let Some(actor) = self.actor_register(actor_reg) {
                        self.backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .set_door_enable_using(actor, enabled != 0)
                            .map_err(RuntimeError::Lookup)?;
                    }
                }
            }
            56 | 236 => {
                // DEBUG_TEXT (56) / [DEBUG_ME] (236): record debug message and
                // advance cleanly without stalling execution.
                let (text, len) = match self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                {
                    Some(&ExtendedParameter::DebugText { text, len }) => (text, len),
                    _ => ([0u8; 64], 0u8),
                };
                self.effect(state, RuntimeEffect::DebugText { opcode, text, len })?;
            }
            60 => {
                // HUMAN_CANADDWEAPON (mafia-re C_program.cpp:3936-3952):
                // p[0] = actor_reg, p[1] = weapon_id, p[2] = float_reg.
                let values = self.current_remaining_words(state)?;
                let actor_reg = values.first().copied().flatten().unwrap_or(-1);
                let weapon_id = values.get(1).copied().flatten().unwrap_or(0);
                let float_reg = values.get(2).copied().flatten().unwrap_or(-1);
                if float_reg >= 0 && (*self.float_count as i32) > float_reg {
                    if let Some(bank) = self.floats.as_mut() {
                        if let Some(slot) = bank.get_mut(float_reg as usize) {
                            *slot = 0.0;
                        }
                    }
                    if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                        if let Some(actor) = self.actor_register(actor_reg) {
                            if let Some(can_add) = self
                                .backend
                                .lookup_world()
                                .map_err(RuntimeError::Lookup)?
                                .human_can_add_weapon(actor, weapon_id as u16)
                                .map_err(RuntimeError::Lookup)?
                            {
                                if let Some(bank) = self.floats.as_mut() {
                                    if let Some(slot) = bank.get_mut(float_reg as usize) {
                                        *slot = if can_add { 1.0 } else { 0.0 };
                                    }
                                }
                            }
                        }
                    }
                }
            }
            62 => {
                // HUMAN_ISWEAPON (mafia-re C_program.cpp:4029-4046):
                // p[0] = actor_reg, p[1] = float_reg, p[2] = weapon_id.
                let values = self.current_remaining_words(state)?;
                let actor_reg = values.first().copied().flatten().unwrap_or(-1);
                let float_reg = values.get(1).copied().flatten().unwrap_or(-1);
                let weapon_id = values.get(2).copied().flatten().unwrap_or(0);
                if float_reg >= 0 && (*self.float_count as i32) > float_reg {
                    if let Some(bank) = self.floats.as_mut() {
                        if let Some(slot) = bank.get_mut(float_reg as usize) {
                            *slot = 0.0;
                        }
                    }
                    if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                        if let Some(actor) = self.actor_register(actor_reg) {
                            if let Some(has_weapon) = self
                                .backend
                                .lookup_world()
                                .map_err(RuntimeError::Lookup)?
                                .human_is_weapon(actor, weapon_id as u16)
                                .map_err(RuntimeError::Lookup)?
                            {
                                if let Some(bank) = self.floats.as_mut() {
                                    if let Some(slot) = bank.get_mut(float_reg as usize) {
                                        *slot = if has_weapon { 1.0 } else { 0.0 };
                                    }
                                }
                            }
                        }
                    }
                }
            }
            85 => {
                // SETMISSIONNUMBER (mafia-re C_program.cpp:4293-4303):
                // evaluates S_operand (literal or float register), rounds
                // `(val + 0.5) as i32`, and stores pending mission number.
                let Some(&ExtendedParameter::Operand(operand)) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current setmissionnumber parameter unavailable",
                    ));
                };
                let value = if operand.register == -1 {
                    operand.value
                } else if operand.register >= 0 && (*self.float_count as i32) > operand.register {
                    self.resolve_float(operand.register, operand.value)?
                } else {
                    0.0
                };
                let number = if value.is_finite() {
                    value.round() as i32
                } else {
                    0
                };
                self.effect(state, RuntimeEffect::SetMissionNumber(number))?;
            }
            110 => {
                // ACTOR_SETPLACEMENT (mafia-re C_program.cpp:4787-4826):
                // positions & orients `actor_regs[p[0]]` to `frame_regs[p[1]]`.
                let [actor_reg, frame_reg] = self.pair_ints(state)?;
                if actor_reg >= 0
                    && (*self.actor_count as i32) > actor_reg
                    && frame_reg >= 0
                    && (*self.frame_count as i32) > frame_reg
                {
                    if let (Some(actor), Some(target_frame)) = (
                        self.actor_register(actor_reg),
                        self.frame_register(frame_reg),
                    ) {
                        self.backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .set_actor_placement(actor, target_frame)
                            .map_err(RuntimeError::Lookup)?;
                    }
                }
            }
            125 => {
                // MODEL_STOPANIM (mafia-re C_program.cpp:5153-5162):
                // stops slot-0 animation on `frame_regs[p[0]]` when it is a model.
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.frame_count as i32) > reg {
                    if let Some(frame) = self.frame_register(reg) {
                        match self
                            .backend
                            .lookup_world()
                            .and_then(|world| world.stop_model_anim(frame))
                        {
                            Ok(())
                            | Err(crate::script_lookup::LookupError::UnsupportedWorldBackend) => {}
                            Err(error) => return Err(RuntimeError::Lookup(error)),
                        }
                        self.effect(state, RuntimeEffect::ModelStopAnim(frame))?;
                    }
                }
            }
            174 => {
                // GETENEMYAISTATE (mafia-re C_program.cpp:5698-5712):
                // writes normalized `C_entity::GetAIState()` into `float_regs[p[1]]`.
                let [actor_reg, float_reg] = self.pair_ints(state)?;
                if actor_reg >= 0
                    && (*self.actor_count as i32) > actor_reg
                    && float_reg >= 0
                    && (*self.float_count as i32) > float_reg
                {
                    if let Some(actor) = self.actor_register(actor_reg) {
                        if let Some(ai_state) = self
                            .backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .entity_ai_state(actor)
                            .map_err(RuntimeError::Lookup)?
                        {
                            if let Some(bank) = self.floats.as_mut() {
                                if let Some(slot) = bank.get_mut(float_reg as usize) {
                                    *slot = ai_state as f32;
                                }
                            }
                        }
                    }
                }
            }
            217 => {
                // CONSOLE_ADDTEXT (mafia-re C_program.cpp:6173):
                // records HUD console text ID and advances cleanly.
                let text_id = self.value_at(state)?;
                self.effect(state, RuntimeEffect::ConsoleAddText(text_id as u32))?;
            }
            35 => match self.flow_payload(state)? {
                FlowParameter::CallSubroutine(Some(name)) => {
                    return Ok(Some(name));
                }
                _ => return Err(RuntimeError::Domain("current subroutine name unavailable")),
            },
            317 => {
                let Some(FlowParameter::TrafficSectorSound(Some(name))) = instruction
                    .parameter
                    .as_ref()
                    .and_then(InstructionParameter::flow_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current traffic sector name unavailable",
                    ));
                };
                self.backend.set_traffic_sector_sound(name)?;
            }
            389 => self.backend.freeride_traffic_setup()?,
            1 | 2 => {
                if opcode == 2 {
                    if self.gosub_stack.len() >= MAX_GOSUB_DEPTH {
                        return Err(RuntimeError::Domain("gosub stack overflow"));
                    }
                    self.gosub_stack.push(state.program_counter.wrapping_add(1));
                }
                let goto = match self.flow_payload(state)? {
                    FlowParameter::Goto(goto) => goto,
                    _ => {
                        return Err(RuntimeError::Domain("current goto parameter unavailable"));
                    }
                };
                if !goto.label.is_empty() {
                    if let Some(target) = self.jump_to_label(&goto.label) {
                        advance = Advance::Jump(target);
                    }
                } else {
                    // Register-indirect jumps always carry a register: the
                    // label form never leaves the label empty. Anything else
                    // would read out of bounds in the original.
                    if goto.target.register < 0 {
                        return Err(RuntimeError::Domain(
                            "register-indirect jump without register",
                        ));
                    }
                    // Native signed-count guard precedes the bank read.
                    // GOSUB's return push above remains visible on a skipped jump.
                    if (*self.float_count as i32) > goto.target.register {
                        let value = self.resolve_float(goto.target.register, goto.target.value)?;
                        let name = Self::indirect_label(value);
                        if let Some(target) = self.jump_to_label(name.as_bytes()) {
                            advance = Advance::Jump(target);
                        }
                    }
                }
            }
            3 => {
                if let Some(ret) = self.gosub_stack.pop() {
                    let is_event = ret & 0x8000 != 0;
                    let back_in_time = ret & 0x4000 != 0;
                    // CallBack(CB_EVENT_END) is a no-op in the current
                    // reconstruction (detector base empty, entity stub).
                    let target = ret & 0x3FFF;
                    // Native does NextCommand(NULL) (prev=cur, command_time=0, cur++)
                    // then cur=ret, then optional time restore and stop_at_return.
                    // We model the same: last_pc becomes RETURN's PC, command_time
                    // cleared, cur set to target, then LeaveCompactBlock check.
                    *self.last_pc = state.program_counter;
                    *self.elapsed = 0;
                    *self.command_time = 0;
                    state.program_counter = target;
                    if is_event && back_in_time && !self.leave_compact_block(state, false) {
                        *self.command_time = self.event_command_time.wrapping_add(
                            read_game_clock(self.game_clock)?.wrapping_sub(*self.event_time),
                        );
                    }
                    if self.flags.stop_at_return {
                        self.flags.stop_at_return = false;
                        state.continuation = 0;
                    }
                    return Ok(None);
                }
            }
            4 => {
                let operand = match self.flow_payload(state)? {
                    FlowParameter::Wait(operand) => operand,
                    _ => {
                        return Err(RuntimeError::Domain("current wait parameter unavailable"));
                    }
                };
                // Native WAIT defaults to zero when the register's upper
                // bound fails; neither backing nor operand value is read then.
                let wait =
                    if operand.register == -1 || (*self.float_count as i32) > operand.register {
                        Self::wait_word(self.resolve_float(operand.register, operand.value)?)
                    } else {
                        0
                    };
                if *self.command_time < wait {
                    advance = Advance::Stay;
                }
            }
            6 => {
                // ClearAfterEnd needs the saved-code chain and actor owners,
                // which do not exist yet; the scheduler already stopped the
                // loop. Stay without advancing so a repeated call observes the
                // same end instead of running past it.
                advance = Advance::Stay;
            }
            7 => {
                let value = self.value_at(state)?;
                let requested = value as u32;
                let current = *self.float_count;
                if requested == 0 || (current as i32) < value {
                    let allocated = self.floats.is_some();
                    if allocated {
                        self.effect(state, RuntimeEffect::ReleaseFloats)?;
                        *self.floats = None;
                    }
                    // Original reloads current PC/instruction parameter after
                    // the release callback.
                    let requested = self.value_at(state)? as u32;
                    *self.float_count = requested;
                    if requested != 0 {
                        // Host allocation admission is reached only after the
                        // native free/count store, matching the bank arms.
                        if requested > 65536 {
                            return Err(RuntimeError::ReferenceCount(requested));
                        }
                        self.effect(state, RuntimeEffect::AllocateFloats(requested))?;
                        *self.floats = Some(vec![0.0f32; requested as usize].into_boxed_slice());
                    }
                }
            }
            8 => {
                let let_param = match self.flow_payload(state)? {
                    FlowParameter::Let(let_param) => let_param,
                    _ => {
                        return Err(RuntimeError::Domain("current let parameter unavailable"));
                    }
                };
                let num = *self.float_count as i32;
                if num > let_param.dest
                    && let_param.dest >= 0
                    && num > let_param.a.register
                    && num > let_param.b.register
                {
                    // Native register guards precede source operand reads.
                    let a = self.resolve_float(let_param.a.register, let_param.a.value)?;
                    let b = self.resolve_float(let_param.b.register, let_param.b.value)?;
                    let result = match let_param.op {
                        LetOp::None => a,
                        LetOp::Add => a + b,
                        LetOp::Sub => a - b,
                        LetOp::Mul => a * b,
                        LetOp::Div => {
                            if b.abs() < MRG_ZERO {
                                0.0
                            } else {
                                a / b
                            }
                        }
                    };
                    let bank = self
                        .floats
                        .as_mut()
                        .ok_or(RuntimeError::Domain("float bank unavailable for store"))?;
                    let slot =
                        bank.get_mut(let_param.dest as usize)
                            .ok_or(RuntimeError::Domain(
                                "float destination outside admitted bank",
                            ))?;
                    *slot = result;
                }
            }
            9 => {
                let if_param = match self.flow_payload(state)? {
                    FlowParameter::If(if_param) => if_param,
                    _ => {
                        return Err(RuntimeError::Domain("current if parameter unavailable"));
                    }
                };
                let num = *self.float_count as i32;
                if num > if_param.a.register && num > if_param.b.register {
                    // An invalid register skips IF without touching either source.
                    let a = self.resolve_float(if_param.a.register, if_param.a.value)?;
                    let b = self.resolve_float(if_param.b.register, if_param.b.value)?;
                    let result = match if_param.op {
                        IfOp::Less => a < b,
                        IfOp::Greater => a > b,
                        IfOp::Equal => a == b,
                        IfOp::NotEqual => a != b,
                    };
                    let label = if result {
                        &if_param.label1
                    } else {
                        &if_param.label2
                    };
                    // NextCommand falls through to the next instruction when
                    // the label is missing; only a found label jumps.
                    if let Some(target) = self.jump_to_label(label) {
                        advance = Advance::Jump(target);
                    }
                }
            }
            10 => {
                let pair = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|i| i.parameter.as_ref())
                    .and_then(|p| p.pair_parameter())
                    .and_then(|p| p.values().into_iter().collect::<Option<Vec<_>>>())
                    .ok_or(RuntimeError::Domain("current rnd parameter unavailable"))?;
                let (reg, range) = (pair[0], pair[1]);
                if reg < 0 {
                    return Err(RuntimeError::Domain("rnd target outside admitted bank"));
                }
                let num = *self.float_count as i32;
                if num > reg {
                    // The original calls rnd(range) for range > 1 and the
                    // float rnd() otherwise; rnd(int) itself guards n < 1,
                    // which the range check already excludes here.
                    let raw = self
                        .random_source
                        .as_ref()
                        .cloned()
                        .and_then(|mut source| source.next_raw())
                        .ok_or(RuntimeError::Domain("game random owner unavailable"))?;
                    let sample = if range > 1 {
                        (raw % (range as u32)) as f32
                    } else {
                        raw as f32 * RAND_MAX_RECIPROCAL
                    };
                    let bank = self
                        .floats
                        .as_mut()
                        .ok_or(RuntimeError::Domain("float bank unavailable for store"))?;
                    let slot = bank
                        .get_mut(reg as usize)
                        .ok_or(RuntimeError::Domain("rnd target outside admitted bank"))?;
                    *slot = sample;
                }
            }
            26 => {
                // Original CMD_ACT_SETSTATE: the script's actor without a
                // register, else the register's actor. Unresolved actors
                // advance without effect; host defects propagate.
                let (register, act) = self.act_state_payload(state)?;
                // Out-of-range and negative registers keep the script's
                // owner; an in-range empty slot resolves to no actor (the
                // native overwrite with NULL), never back to the owner.
                let actor = if register < 0 {
                    *self.owner
                } else if let Some(slots) = self.actors.as_deref() {
                    if (register as usize) < slots.len() {
                        match &slots[register as usize] {
                            RuntimeReferenceSlot::Reference(actor) => Some(*actor),
                            _ => None,
                        }
                    } else {
                        *self.owner
                    }
                } else {
                    *self.owner
                };
                if let Some(actor) = actor {
                    // Upstream-assigned ACT_STATE_* decodes to ACTSTATE_2/0/1,
                    // not identity.
                    let native = match act {
                        ActState::None => 2,
                        ActState::Active => 0,
                        ActState::Inactive => 1,
                    };
                    self.backend
                        .set_actor_act_state(actor, native)
                        .map_err(RuntimeError::Lookup)?;
                }
            }
            59 => {
                // Original CMD_HUMAN_ADDWEAPON: the register's actor must
                // resolve (no owner fallback); anything else advances without
                // effect. Model attach and weapon choice stay open.
                let values = self.quad_payload(state)?;
                let actor = if values[0] >= 0 {
                    self.actor_register(values[0])
                } else {
                    None
                };
                if let Some(actor) = actor {
                    self.backend
                        .lookup_world()
                        .map_err(RuntimeError::Lookup)?
                        .human_add_weapon(actor, values[1] as u16, values[2], values[3])
                        .map_err(RuntimeError::Lookup)?;
                }
            }
            73 => {
                // Original CMD_EVENT: no Process case; the common tail
                // advances past the marker. Treat as a no-op (like LABEL).
            }
            74 => {
                // Original CMD_SETEVENT: the event of an AI human's or
                // detector's script; where it can't begin now, jump to the
                // label. Bad or missing actor registers advance without effect;
                // non-entity/detector actors also advance; only the
                // target's SetEvent decides the jump.
                let (register, event_id, label) = self.set_event_payload(state)?;
                let target_actor = if register < 0 {
                    None
                } else {
                    self.actor_register(register)
                };
                if let Some(actor) = target_actor {
                    let ok = self
                        .backend
                        .set_program_event(actor, event_id)
                        .map_err(RuntimeError::Lookup)?;
                    if ok {
                        advance = Advance::Next;
                    } else if !label.is_empty() {
                        if let Some(target) = self.jump_to_label(&label) {
                            advance = Advance::Jump(target);
                        }
                    }
                }
            }
            75 => {
                // Original CMD_EVENT_USE_CB: toggles GOSUB_EVENT_TIME on the
                // top of the gosub stack. Empty stack advances without effect.
                let value = self.value_at(state)?;
                if let Some(top) = self.gosub_stack.last_mut() {
                    if value != 0 {
                        *top |= 0x4000;
                    } else {
                        *top &= !0x4000;
                    }
                }
            }
            78 => {
                // DIALOG_BEGIN (78): begin dialogue camera between two actor registers.
                if !self.backend.supports_cutscene_and_dialog_effects() {
                    return Err(RuntimeError::UnsupportedCommand(opcode));
                }
                let [p0, p1] = self.pair_ints(state)?;
                let left_actor = if p0 >= 0 && (*self.actor_count as i32) > p0 {
                    self.actor_register(p0)
                } else {
                    None
                };
                let right_actor = if p1 >= 0 && (*self.actor_count as i32) > p1 {
                    self.actor_register(p1)
                } else {
                    None
                };
                self.effect(
                    state,
                    RuntimeEffect::DialogBegin {
                        left_actor,
                        right_actor,
                        raw: [p0, p1],
                    },
                )?;
            }
            79 => {
                // DIALOG_END (79): end active dialogue camera.
                if !self.backend.supports_cutscene_and_dialog_effects() {
                    return Err(RuntimeError::UnsupportedCommand(opcode));
                }
                self.effect(state, RuntimeEffect::DialogEnd)?;
            }
            80 => {
                // DIALOG_CAMSWITCH (80): switch dialogue camera focus/mode.
                if !self.backend.supports_cutscene_and_dialog_effects() {
                    return Err(RuntimeError::UnsupportedCommand(opcode));
                }
                let [actor_reg, mode] = self.pair_ints(state)?;
                let actor = if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    self.actor_register(actor_reg)
                } else {
                    None
                };
                self.effect(state, RuntimeEffect::DialogCamSwitch { actor, mode })?;
            }
            132 => {
                // HUMAN_TALK (mafia-re C_program.cpp:5230-5252):
                // p[0] = actor_reg, p[1] = speech_id, p[2] = kind.
                let values = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::human_talk_parameter)
                    .map(HumanTalkParameter::values)
                    .ok_or(RuntimeError::Domain(
                        "current human_talk parameter unavailable",
                    ))?;
                let actor_reg = values[0].unwrap_or(-1);
                let speech_id = values[1].unwrap_or(0) as u32;
                let kind = values[2].unwrap_or(0);
                let actor = if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    self.actor_register(actor_reg)
                } else {
                    None
                };
                self.effect(
                    state,
                    RuntimeEffect::HumanTalk {
                        actor,
                        speech_id,
                        kind,
                    },
                )?;
            }
            37 => {
                // ENDOFMISSION (mafia-re C_program.cpp:4927-4972):
                // value1 = passed/status, value2 = text_id, name = optional sound.
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::end_of_mission_parameter)
                    .ok_or(RuntimeError::Domain(
                        "current endofmission parameter unavailable",
                    ))?;
                let status = param.value1().unwrap_or(0);
                let text_id = param.value2().unwrap_or(0);
                let raw_name = param.name().unwrap_or(b"");
                let mut sound_name = [0u8; 64];
                let copy_len = raw_name.len().min(64);
                sound_name[..copy_len].copy_from_slice(&raw_name[..copy_len]);
                self.effect(
                    state,
                    RuntimeEffect::EndOfMission {
                        status,
                        text_id,
                        sound_name,
                        sound_name_len: copy_len as u8,
                    },
                )?;
            }
            52 => {
                // CHANGE_MISSION (mafia-re C_program.cpp:3791-3835):
                // name1 = target mission, name2 = entry frame, value = speed.
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::change_mission_parameter)
                    .ok_or(RuntimeError::Domain(
                        "current change_mission parameter unavailable",
                    ))?;
                let raw1 = param.name1().unwrap_or(b"");
                let raw2 = param.name2().unwrap_or(b"");
                let speed = param.value().unwrap_or(0.0);
                let mut names = [0u8; 64];
                let mission_len = raw1.len().min(64);
                names[..mission_len].copy_from_slice(&raw1[..mission_len]);
                let entry_len = raw2.len().min(64 - mission_len);
                names[mission_len..mission_len + entry_len].copy_from_slice(&raw2[..entry_len]);
                self.effect(
                    state,
                    RuntimeEffect::ChangeMission {
                        names,
                        mission_len: mission_len as u8,
                        entry_len: entry_len as u8,
                        speed_bits: speed.to_bits(),
                    },
                )?;
            }
            27 => {
                // Original CMD_DETECTOR_ISSIGNAL (mafia-re 113b5b6
                // game/mission/C_program.cpp:3351-3365, dispatching
                // C_program::Process GAME 0x46d3b0; read
                // C_detector::GetSignal, mafia-re game/actors/C_detector.h:60-64,
                // GAME 0x47b750): with a negative register keeps the script's
                // actor, else the register's actor (in-range slot wins,
                // out-of-range keeps the owner). A detector jumps to label1
                // when its signal bit reads set, else to label2, like
                // NextCommand (an empty or missing label advances instead). A missing actor
                // or a non-detector advances without effect; only a refusing
                // world stops dispatch.
                let (register, label1, label2) = self.detector_signal_payload(state)?;
                if let Some(actor) = self.detector_actor(register) {
                    let signal = self
                        .backend
                        .lookup_world()
                        .map_err(RuntimeError::Lookup)?
                        .detector_signal(actor)
                        .map_err(RuntimeError::Lookup)?;
                    if let Some(signal) = signal {
                        let label = if signal { &label1 } else { &label2 };
                        if !label.is_empty() {
                            if let Some(target) = self.jump_to_label(label) {
                                advance = Advance::Jump(target);
                            }
                        }
                    }
                }
            }
            28 => {
                // Original CMD_DETECTOR_SETSIGNAL (mafia-re 113b5b6
                // game/mission/C_program.cpp:3341-3350, same Process 0x46d3b0;
                // store C_detector::SetSignal, mafia-re
                // game/actors/C_detector.h:65-71, GAME 0x47b760): with a
                // negative register keeps the script's actor, else the
                // register's actor (in-range slot wins, out-of-range keeps
                // the owner). Only a
                // detector stores p[1] != 0 (the world applies the silent type
                // gate, then clears the base +0x65 byte with the +0xdc bit).
                // An unresolved actor advances without effect; host defects
                // propagate.
                let pair = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.pair_parameter())
                    .map(|parameter| parameter.values())
                    .ok_or(RuntimeError::Domain(
                        "current setsignal parameter unavailable",
                    ))?;
                let (register, on) = (
                    pair[0].ok_or(RuntimeError::Domain(
                        "current setsignal register unavailable",
                    ))?,
                    pair[1].ok_or(RuntimeError::Domain("current setsignal switch unavailable"))?,
                );
                if let Some(actor) = self.detector_actor(register) {
                    self.backend
                        .lookup_world()
                        .map_err(RuntimeError::Lookup)?
                        .set_detector_signal(actor, on != 0)
                        .map_err(RuntimeError::Lookup)?;
                }
            }
            29 => {
                // detector_inrange in a base program: the base Process switch
                // has no case for it, so the original falls through to the
                // next command. Detector-vtable programs never reach this
                // arm: the C_detector::Process guard above runs the live
                // INRANGE scan (GAME RVA 0x33d10) instead.
            }
            103 => {
                // HUMAN_GETPROPERTY (mafia-re c894500
                // game/mission/C_program.cpp:4438-4454): a bad actor
                // register, a non-human or a bad float register advance
                // without effect. Otherwise the float register gets the
                // property as a percentage of its maximum (0 for a zero
                // maximum), and a not-alive human reads 0 energy.
                let Some(&HumanPropertyParameter::Get {
                    actor,
                    float_register,
                    property,
                }) = self.current_human_property(state)
                else {
                    return Err(RuntimeError::Domain(
                        "current getproperty parameter unavailable",
                    ));
                };
                if let Some(read) = self.human_property_target(actor, property)? {
                    if float_register >= 0 && float_register < *self.float_count as i32 {
                        let mut value = if read.max == 0.0 {
                            0.0
                        } else {
                            read.current / read.max * 100.0
                        };
                        if property == crate::human_actor::HUMAN_PROPERTY_ENERGY && !read.alive {
                            value = 0.0;
                        }
                        let bank = self.floats.as_mut().ok_or(RuntimeError::Domain(
                            "float bank unavailable for admitted count",
                        ))?;
                        *bank
                            .get_mut(float_register as usize)
                            .ok_or(RuntimeError::Domain(
                                "float destination outside admitted bank",
                            ))? = value;
                    }
                }
            }
            102 => {
                // HUMAN_SETPROPERTY (mafia-re c894500
                // game/mission/C_program.cpp:4456-4501): a bad actor
                // register or a non-human advances without effect. The value
                // is the literal, or the float register when it is in range;
                // the property becomes that percentage of its maximum. Energy
                // dropping below 0.01 needs the death C_human::Hit, which has
                // no owner yet, so the command stops before any store there.
                // The player's or a wingman's lives then go to the HUD; a
                // missing HUD stops after the store, which a retry repeats
                // with the same value.
                let Some(&HumanPropertyParameter::Set {
                    actor,
                    value,
                    property,
                }) = self.current_human_property(state)
                else {
                    return Err(RuntimeError::Domain(
                        "current setproperty parameter unavailable",
                    ));
                };
                if let Some(read) = self.human_property_target(actor, property)? {
                    let mut percent = value.value;
                    if value.register >= 0 && value.register < *self.float_count as i32 {
                        percent = *self
                            .floats
                            .as_ref()
                            .and_then(|bank| bank.get(value.register as usize))
                            .ok_or(RuntimeError::Domain("float source outside admitted bank"))?;
                    }
                    let stored = percent * 0.01 * read.max;
                    let energy_after = if property == crate::human_actor::HUMAN_PROPERTY_ENERGY {
                        stored
                    } else {
                        read.energy
                    };
                    // `!(x < .01)` keeps the original's NaN behaviour.
                    if read.energy.partial_cmp(&0.01) != Some(std::cmp::Ordering::Less)
                        && energy_after < 0.01
                    {
                        return Err(RuntimeError::UnsupportedCommand(opcode));
                    }
                    let target = self.actor_register(actor).ok_or(RuntimeError::Domain(
                        "setproperty actor vanished after its read",
                    ))?;
                    self.backend
                        .lookup_world()
                        .map_err(RuntimeError::Lookup)?
                        .set_human_property(target, property, stored)
                        .map_err(RuntimeError::Lookup)?;
                    if read.game_player || read.wingman > -1 {
                        let lives = self.hud_lives(target)?;
                        let effect = if read.game_player {
                            RuntimeEffect::HudPlayerLives(lives)
                        } else {
                            RuntimeEffect::HudWingmanLives(read.wingman as u32, lives)
                        };
                        self.effect(state, effect)?;
                    }
                }
            }
            234 => {
                // ZATMYSE (mafia-re c894500 game/mission/C_program.cpp
                // :6177-6185): the screen fades to dark (nonzero first word)
                // or back over the second word's milliseconds (500 when
                // omitted), in colour 0.
                let values = self.current_remaining_words(state)?;
                let (on, time) = (
                    values
                        .first()
                        .copied()
                        .flatten()
                        .ok_or(RuntimeError::Domain("current zatmyse switch unavailable"))?,
                    values
                        .get(1)
                        .copied()
                        .flatten()
                        .ok_or(RuntimeError::Domain("current zatmyse time unavailable"))?,
                );
                self.effect(state, RuntimeEffect::HudFadeInOut(on != 0, time as u32))?;
            }
            122 => {
                // WINGMAN_SETINDICATOR (mafia-re c894500
                // game/mission/C_program.cpp:4827-4857): for a PLAYER/ENTITY
                // in the register and a slot below MAX_WINGMEN, the human
                // becomes that HUD wingman with the name word, and the HUD
                // shows its name, lives and slot flag. Otherwise nothing.
                // A missing HUD stops after SetWingman; a retry stores the
                // same slot and name again.
                let values = self.current_remaining_words(state)?;
                let (register, name, slot) = (
                    values
                        .first()
                        .copied()
                        .flatten()
                        .ok_or(RuntimeError::Domain("current wingman register unavailable"))?,
                    values
                        .get(1)
                        .copied()
                        .flatten()
                        .ok_or(RuntimeError::Domain("current wingman name unavailable"))?,
                    values
                        .get(2)
                        .copied()
                        .flatten()
                        .ok_or(RuntimeError::Domain("current wingman slot unavailable"))?,
                );
                let target = if (0..crate::indicators::MAX_WINGMEN as i32).contains(&slot) {
                    self.human_property_target(register, crate::human_actor::HUMAN_PROPERTY_ENERGY)?
                        .and_then(|_| self.actor_register(register))
                } else {
                    None
                };
                if let Some(target) = target {
                    self.backend
                        .lookup_world()
                        .map_err(RuntimeError::Lookup)?
                        .set_human_wingman(target, slot, name as u32)
                        .map_err(RuntimeError::Lookup)?;
                    self.effect(
                        state,
                        RuntimeEffect::HudWingmanName(slot as u32, name as u32),
                    )?;
                    let lives = self.hud_lives(target)?;
                    self.effect(state, RuntimeEffect::HudWingmanLives(slot as u32, lives))?;
                    self.effect(
                        state,
                        RuntimeEffect::HudAddFlags(crate::indicators::INDF_WINGMAN1 << slot),
                    )?;
                }
            }
            136 => {
                // POLICEMANAGER_ADD (mafia-re c894500
                // game/mission/C_program.cpp:5060-5078): find the mission
                // human by frame name (back to front), then C_shvestky::AddPerson
                // (GAME 0x49c7e0) with its ACTOR_CAR if driving one.
                let FlowParameter::QuotedName(Some(name)) = self.flow_payload(state)? else {
                    return Err(RuntimeError::Domain(
                        "current policemanager_add name unavailable",
                    ));
                };
                if let Some((actor, car)) = self.find_named_human_in_primary(&name)? {
                    self.effect(
                        state,
                        RuntimeEffect::PoliceManagerAdd {
                            human: actor.identity(),
                            car: car.map(ActorReferenceId::identity),
                        },
                    )?;
                }
            }
            137 => {
                // POLICEMANAGER_DEL (mafia-re c894500
                // game/mission/C_program.cpp:5079-5094): find the mission
                // human by frame name (back to front), then C_shvestky::DelPerson
                // (GAME 0x49ca50).
                let FlowParameter::QuotedName(Some(name)) = self.flow_payload(state)? else {
                    return Err(RuntimeError::Domain(
                        "current policemanager_del name unavailable",
                    ));
                };
                if let Some((actor, _)) = self.find_named_human_in_primary(&name)? {
                    self.effect(state, RuntimeEffect::PoliceManagerDel(actor.identity()))?;
                }
            }
            138 => {
                // POLICEMANAGER_SETSPEED (mafia-re c894500
                // game/mission/C_program.cpp:5817-5823): converts km/h limits
                // to m/s and calls C_shvestky::SetSpeed (GAME 0x47b4f0).
                let Some(&ExtendedParameter::FloatPair(limit_kmh, arrest_kmh)) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current policemanager_setspeed parameter unavailable",
                    ));
                };
                self.effect(
                    state,
                    RuntimeEffect::PoliceManagerSetSpeed {
                        limit_bits: (limit_kmh / 3.6).to_bits(),
                        arrest_bits: (arrest_kmh / 3.6).to_bits(),
                    },
                )?;
            }
            175 => {
                // GET_PM_STATE (mafia-re c894500
                // game/mission/C_program.cpp:5447-5459): tests bit `mask` in
                // C_shvestky::GetHumanStatus (GAME 0x49d340).
                let Some(&ExtendedParameter::GetPmState {
                    actor_reg,
                    float_reg,
                    mask,
                }) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current get_pm_state parameter unavailable",
                    ));
                };
                if actor_reg >= 0
                    && (*self.actor_count as i32) > actor_reg
                    && float_reg >= 0
                    && (*self.float_count as i32) > float_reg
                {
                    if let Some(actor) = self.actor_register(actor_reg) {
                        if let Some(bank) = self.floats.as_mut() {
                            if let Some(slot) = bank.get_mut(float_reg as usize) {
                                *slot = 0.0;
                            }
                        }
                        if self
                            .backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .human_car(actor)
                            .map_err(RuntimeError::Lookup)?
                            .is_some()
                        {
                            self.effect(
                                state,
                                RuntimeEffect::GetPoliceHumanStatusBit {
                                    human: actor.identity(),
                                    float_register: float_reg as usize,
                                    mask,
                                },
                            )?;
                        }
                    }
                }
            }
            176 | 177 => {
                // GET_PM_CRASHTIME (176, C_program.cpp:5460-5471, GAME 0x49d3e0)
                // and GET_PM_FIRETIME (177, C_program.cpp:5887-5899, GAME 0x49d420).
                let [actor_reg, float_reg] = self.pair_ints(state)?;
                if actor_reg >= 0
                    && (*self.actor_count as i32) > actor_reg
                    && float_reg >= 0
                    && (*self.float_count as i32) > float_reg
                {
                    if let Some(actor) = self.actor_register(actor_reg) {
                        if let Some(bank) = self.floats.as_mut() {
                            if let Some(slot) = bank.get_mut(float_reg as usize) {
                                *slot = 0.0;
                            }
                        }
                        if self
                            .backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .human_car(actor)
                            .map_err(RuntimeError::Lookup)?
                            .is_some()
                        {
                            let effect = if opcode == 176 {
                                RuntimeEffect::GetPoliceCrashTime {
                                    human: actor.identity(),
                                    float_register: float_reg as usize,
                                }
                            } else {
                                RuntimeEffect::GetPoliceFireTime {
                                    human: actor.identity(),
                                    float_register: float_reg as usize,
                                }
                            };
                            self.effect(state, effect)?;
                        }
                    }
                }
            }
            179 => {
                // GET_PM_HUMANSTATE (179, C_program.cpp:7965-7977,
                // C_shvestky::JakPicusNaTomJest GAME 0x49d390).
                let [actor_reg, float_reg] = self.pair_ints(state)?;
                if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    if let Some(actor) = self.actor_register(actor_reg) {
                        if self
                            .backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .human_car(actor)
                            .map_err(RuntimeError::Lookup)?
                            .is_some()
                            && float_reg >= 0
                            && (*self.float_count as i32) > float_reg
                        {
                            self.effect(
                                state,
                                RuntimeEffect::GetPoliceHumanState {
                                    human: actor.identity(),
                                    float_register: float_reg as usize,
                                },
                            )?;
                        }
                    }
                }
            }
            121 => {
                // SETMISSIONNAMEID (C_program.cpp:4823-4825):
                // mafiaLoadSave.SetMissionNameID(p[0]).
                let id = self.value_at(state)?;
                self.effect(state, RuntimeEffect::SetMissionNameId(id as u32))?;
            }
            211 => {
                // GETACTIVEPLAYER (C_program.cpp:5830-5837):
                // actor_regs[reg] = act_mission->GetGame()->GetPlayer().
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.actor_count as i32) > reg {
                    self.effect(state, RuntimeEffect::GetActivePlayer(reg as usize))?;
                }
            }
            241..=246 => {
                // MATH_COS (241) / MATH_SIN (242) / MATH_ACOS (243) /
                // MATH_ASIN (244) / MATH_ATAN (245) / MATH_ABS (246)
                // (C_program.cpp:6225-6273): in-place degree math on float_regs[reg].
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.float_count as i32) > reg {
                    if let Some(bank) = self.floats.as_mut() {
                        if let Some(slot) = bank.get_mut(reg as usize) {
                            let val = *slot;
                            let deg_to_rad = std::f32::consts::PI / 180.0;
                            let rad_to_deg = 180.0 / std::f32::consts::PI;
                            *slot = match opcode {
                                241 => ((val * deg_to_rad) as f64).cos() as f32,
                                242 => ((val * deg_to_rad) as f64).sin() as f32,
                                243 => ((val as f64).clamp(-1.0, 1.0).acos() as f32) * rad_to_deg,
                                244 => ((val as f64).clamp(-1.0, 1.0).asin() as f32) * rad_to_deg,
                                245 => ((val as f64).atan() as f32) * rad_to_deg,
                                _ => val.abs(),
                            };
                        }
                    }
                }
            }
            308 => {
                // COMPAREACTORS (C_program.cpp:6989-6997):
                // float_regs[p[2]] = (actor_regs[p[0]] == actor_regs[p[1]]) ? 1.0f : 0.0f.
                let Some(&ExtendedParameter::TripleInt(a0, a1, freg)) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current compareactors parameter unavailable",
                    ));
                };
                let act_num = *self.actor_count as i32;
                let flt_num = *self.float_count as i32;
                if a0 >= 0 && a0 < act_num && a1 >= 0 && a1 < act_num && freg >= 0 && freg < flt_num
                {
                    let equal = self.actor_register(a0) == self.actor_register(a1);
                    if let Some(bank) = self.floats.as_mut() {
                        if let Some(slot) = bank.get_mut(freg as usize) {
                            *slot = if equal { 1.0 } else { 0.0 };
                        }
                    }
                }
            }
            309 => {
                // SETNULLACTOR (C_program.cpp:6970-6977): actor_regs[p[0]] = NULL.
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.actor_count as i32) > reg {
                    if let Some(bank) = self.actors.as_mut() {
                        if let Some(slot) = bank.get_mut(reg as usize) {
                            *slot = RuntimeReferenceSlot::Empty;
                        }
                    }
                }
            }
            310 => {
                // COMPAREFRAMES (C_program.cpp:6998-7009):
                // float_regs[p[2]] = (frame_regs[p[0]] == frame_regs[p[1]]) ? 1.0f : 0.0f.
                let Some(&ExtendedParameter::TripleInt(f0, f1, freg)) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current compareframes parameter unavailable",
                    ));
                };
                let frm_num = *self.frame_count as i32;
                let flt_num = *self.float_count as i32;
                if f0 >= 0 && f0 < frm_num && f1 >= 0 && f1 < frm_num && freg >= 0 && freg < flt_num
                {
                    let equal = self.frame_register(f0) == self.frame_register(f1);
                    if let Some(bank) = self.floats.as_mut() {
                        if let Some(slot) = bank.get_mut(freg as usize) {
                            *slot = if equal { 1.0 } else { 0.0 };
                        }
                    }
                }
            }
            311 => {
                // SETNULLFRAME (C_program.cpp:6978-6985): frame_regs[p[0]] = NULL.
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.frame_count as i32) > reg {
                    if let Some(bank) = self.frames.as_mut() {
                        if let Some(slot) = bank.get_mut(reg as usize) {
                            *slot = RuntimeReferenceSlot::Empty;
                        }
                    }
                }
            }
            313 => {
                // ENABLEMAP (C_program.cpp:7010-7012):
                // mafiaIndicators.MapEnable(p[0] != 0).
                let value = self.value_at(state)?;
                self.effect(state, RuntimeEffect::HudEnableMap(value != 0))?;
            }
            332 => {
                // PM_SHOWSYMBOL (C_program.cpp:7214-7255).
                let value = self.value_at(state)?;
                self.effect(state, RuntimeEffect::PmShowSymbol(value))?;
            }
            333 => {
                // PM_SHOWPROGRESS (C_program.cpp:7256-7263).
                let value = self.value_at(state)?;
                self.effect(state, RuntimeEffect::PmShowProgress(value != 0))?;
            }
            334 => {
                // PM_SETPROGRESS (C_program.cpp:7264-7278).
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.float_count as i32) > reg {
                    let raw = self
                        .floats
                        .as_deref()
                        .and_then(|bank| bank.get(reg as usize).copied())
                        .unwrap_or(0.0);
                    let progress = if raw.is_finite() {
                        raw.clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    self.effect(state, RuntimeEffect::PmSetProgress(progress.to_bits()))?;
                }
            }
            350 => {
                // WEATHER_PREPAREBUFFER (C_program.cpp:7442-7444).
                let value = self.value_at(state)?;
                self.effect(state, RuntimeEffect::WeatherPrepareBuffer(value))?;
            }
            353 | 354 => {
                // VERSION_IS_GERMANY (353) / VERSION_IS_EDITOR (354)
                // (C_program.cpp:7448-7456): stores 0.0f on retail PC.
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.float_count as i32) > reg {
                    if let Some(bank) = self.floats.as_mut() {
                        if let Some(slot) = bank.get_mut(reg as usize) {
                            *slot = 0.0;
                        }
                    }
                }
            }
            364 => {
                // FREERIDE_SCOREON (C_program.cpp:7578-7580):
                // act_mission->GetGame()->ScoreSetOn(p[0] != 0).
                let value = self.value_at(state)?;
                self.effect(state, RuntimeEffect::FreerideScoreOn(value != 0))?;
            }
            365 | 367 => {
                // FREERIDE_SCORESET (365, C_program.cpp:7589-7600) and
                // FREERIDE_SCOREADD (367, C_program.cpp:7601-7611).
                let Some(&ExtendedParameter::Operand(operand)) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current freeride score operand unavailable",
                    ));
                };
                let score = if operand.register == -1 {
                    operand.value
                } else if operand.register >= 0 && (*self.float_count as i32) > operand.register {
                    self.resolve_float(operand.register, operand.value)?
                } else {
                    0.0
                };
                let rounded = if score.is_finite() {
                    score.round() as i32
                } else {
                    0
                };
                let effect = if opcode == 365 {
                    RuntimeEffect::FreerideScoreSet(rounded)
                } else {
                    RuntimeEffect::FreerideScoreAdd(rounded)
                };
                self.effect(state, effect)?;
            }
            366 => {
                // FREERIDE_SCOREGET (C_program.cpp:7581-7588):
                // float_regs[reg] = (float)act_mission->GetGame()->GetScore().
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.float_count as i32) > reg {
                    self.effect(state, RuntimeEffect::FreerideScoreGet(reg as usize))?;
                }
            }
            370 => {
                // TIMER_GETINTERVAL (C_program.cpp:7636-7651):
                // writes TimerGetInterval when INDF_TIMER is shown, else 0.0.
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.float_count as i32) > reg {
                    self.effect(state, RuntimeEffect::TimerGetInterval(reg as usize))?;
                }
            }
            371 => {
                // TIMER_SETINTERVAL (C_program.cpp:7652-7661):
                // sets TimerSetInterval((int)float_regs[reg]) when INDF_TIMER is shown.
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.float_count as i32) > reg {
                    let raw = self
                        .floats
                        .as_deref()
                        .and_then(|bank| bank.get(reg as usize).copied())
                        .unwrap_or(0.0);
                    let interval = if raw.is_finite() {
                        raw.max(0.0) as u32
                    } else {
                        0
                    };
                    self.effect(state, RuntimeEffect::TimerSetInterval(interval))?;
                }
            }
            388 => {
                // GETLASTSAVENUM (C_program.cpp:7887-7894):
                // float_regs[reg] = (float)mafiaLoadSave.SaveGameGetSelectedNumber().
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.float_count as i32) > reg {
                    self.effect(state, RuntimeEffect::GetLastSaveNum(reg as usize))?;
                }
            }
            129 | 130 => {
                // AUTOSAVEGAME (129) / AUTOSAVEGAMEFULL (130) (mafia-re
                // fe7e746 game/mission/C_program.cpp:4953-4964):
                // mafiaLoadSave.SaveGameFromScript(p[0], opcode == 130, p[1] != 0).
                let values = self.current_remaining_words(state)?;
                let (slot, message) = (
                    values
                        .first()
                        .copied()
                        .flatten()
                        .ok_or(RuntimeError::Domain(
                            "current autosavegame slot unavailable",
                        ))?,
                    values
                        .get(1)
                        .copied()
                        .flatten()
                        .ok_or(RuntimeError::Domain(
                            "current autosavegame message unavailable",
                        ))?,
                );
                self.effect(
                    state,
                    RuntimeEffect::AutoSaveGame {
                        slot: slot as u32,
                        full: opcode == 130,
                        message: message != 0,
                    },
                )?;
            }
            84 => {
                // GETMISSIONNUMBER (84, mafia-re C_program.cpp:4153-4160):
                // `float_regs[reg] = (float)act_mission->GetMissionNumber()`.
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.float_count as i32) > reg {
                    self.effect(state, RuntimeEffect::GetMissionNumber(reg as usize))?;
                }
            }
            99 => {
                // HUMAN_SET8SLOT (99, mafia-re C_program.cpp:4396-4409):
                // `((C_human *)actor_regs[p[0]])->inventory.SetCanHaveBigWeapon(p[1] != 0, &items)`.
                // Bounds-checked safely in Rust; PLAYER/ENTITY type gate via `human_car`.
                let [actor_reg, enabled] = self.pair_ints(state)?;
                if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    if let Some(actor) = self.actor_register(actor_reg) {
                        if self
                            .backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .human_car(actor)
                            .map_err(RuntimeError::Lookup)?
                            .is_some()
                        {
                            self.effect(
                                state,
                                RuntimeEffect::HumanSet8Slot {
                                    human: actor.identity(),
                                    enabled: enabled != 0,
                                },
                            )?;
                        }
                    }
                }
            }
            118 => {
                // HUMAN_HOLSTER (118, mafia-re C_program.cpp:4800-4807):
                // `((C_human *)actor_regs[reg])->Do_Holster()`.
                // Bounds-checked safely; PLAYER/ENTITY type gate via `human_car`.
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.actor_count as i32) > reg {
                    if let Some(actor) = self.actor_register(reg) {
                        if self
                            .backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .human_car(actor)
                            .map_err(RuntimeError::Lookup)?
                            .is_some()
                        {
                            self.effect(state, RuntimeEffect::HumanHolster(actor.identity()))?;
                        }
                    }
                }
            }
            250 => {
                // FRM_SETPOS (250, mafia-re C_program.cpp:6312-6325):
                // moves `frame_regs[p[0]]` to `(flt[p[1]], flt[p[1]+1], flt[p[1]+2])`.
                let [frame_reg, float_reg] = self.pair_ints(state)?;
                if frame_reg >= 0
                    && (*self.frame_count as i32) > frame_reg
                    && float_reg >= 0
                    && float_reg
                        .checked_add(2)
                        .is_some_and(|last| (*self.float_count as i32) > last)
                {
                    let frame = self
                        .frames
                        .as_deref()
                        .and_then(|slots| slots.get(frame_reg as usize))
                        .and_then(|slot| match slot {
                            RuntimeReferenceSlot::Reference(frame) => Some(*frame),
                            _ => None,
                        });
                    if let Some(frame) = frame {
                        let floats = self.floats.as_deref().unwrap_or(&[]);
                        let idx = float_reg as usize;
                        let x = floats.get(idx).copied().unwrap_or(0.0);
                        let y = floats.get(idx + 1).copied().unwrap_or(0.0);
                        let z = floats.get(idx + 2).copied().unwrap_or(0.0);
                        self.effect(
                            state,
                            RuntimeEffect::FrameSetPos {
                                frame,
                                pos_bits: [x.to_bits(), y.to_bits(), z.to_bits()],
                            },
                        )?;
                    }
                }
            }
            101 => {
                // COMPAREOWNERWITHEX (mafia-re fe7e746
                // game/mission/C_program.cpp:4418-4437): compares human's live
                // car (`GetCar`) against `actor_regs[value2]` (including empty
                // slot == None) and jumps to `name1` if equal, `name2` if not.
                // Out-of-range registers, missing actor1, or non-human actor1
                // fall through (`NextCommand(NULL)`).
                let Some(ExtendedParameter::CompareOwner {
                    value1,
                    value2,
                    name1,
                    name2,
                }) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current compareownerwithex parameter unavailable",
                    ));
                };
                let (v1, v2) = (*value1, *value2);
                let num = *self.actor_count as i32;
                let mut target_label: Option<&[u8]> = None;
                if v1 >= 0 && v1 < num && v2 >= 0 && v2 < num {
                    if let Some(actor1) = self.actor_register(v1) {
                        if let Some(car) = self
                            .backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .human_car(actor1)
                            .map_err(RuntimeError::Lookup)?
                        {
                            let actor2 = self.actor_register(v2);
                            target_label = Some(if car == actor2 {
                                name1.as_ref()
                            } else {
                                name2.as_ref()
                            });
                        }
                    }
                }
                if let Some(label) = target_label {
                    if let Some(target) = self.jump_to_label(label) {
                        advance = Advance::Jump(target);
                    }
                }
            }
            135 => {
                // POLICEMANAGER_ON (mafia-re fe7e746
                // game/mission/C_program.cpp:5053-5058):
                // act_mission->GetGame()->GetShvestky()->SetActive(true, p[0], p[1] != 0).
                let Some(&ExtendedParameter::PoliceManagerOn {
                    arrest_text,
                    unknown2,
                }) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current policemanager_on parameter unavailable",
                    ));
                };
                self.effect(
                    state,
                    RuntimeEffect::PoliceManagerOn {
                        arrest_text: arrest_text as u32,
                        unknown2: unknown2 != 0,
                    },
                )?;
            }
            124 => {
                // Original CMD_MODEL_PLAYANIM (mafia-re
                // game/mission/C_program.cpp:5134-5152, dispatching
                // C_program::Process GAME 0x46d3b0):
                // if (reg >= 0 && reg < num_frame_regs && frame_regs[reg])
                //   anim_cache.Create(name); SetAnimation; AddAnimModel;
                let Some(&ExtendedParameter::ModelPlayAnim {
                    register,
                    name,
                    name_len,
                }) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current model_playanim parameter unavailable",
                    ));
                };
                if register >= 0 && (*self.frame_count as i32) > register {
                    let frame = self
                        .frames
                        .as_ref()
                        .and_then(|bank| bank.get(register as usize))
                        .and_then(|slot| match slot {
                            RuntimeReferenceSlot::Reference(id) => Some(*id),
                            _ => None,
                        });
                    if let Some(frame) = frame {
                        self.effect(
                            state,
                            RuntimeEffect::ModelPlayAnim {
                                frame_identity: frame.identity(),
                                name,
                                name_len,
                            },
                        )?;
                    }
                }
            }
            181 => {
                // STREAM_CREATE (mafia-re fe7e746
                // game/mission/C_program.cpp:5475-5485):
                // if (reg >= 0 && reg < num_float_regs) {
                //   show = CreateIShow(0); float_regs[reg] = (float)show;
                //   OpenIShow(name, show);
                // }
                let Some(&ExtendedParameter::StreamCreate {
                    register,
                    name,
                    name_len,
                }) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current stream_create parameter unavailable",
                    ));
                };
                if register >= 0 && (*self.float_count as i32) > register {
                    self.effect(
                        state,
                        RuntimeEffect::CreateStream {
                            register: register as usize,
                            name,
                            name_len,
                        },
                    )?;
                }
            }
            184..=186 => {
                // STREAM_PAUSE (184) / STREAM_STOP (185) / STREAM_DESTROY (186)
                // (mafia-re fe7e746 game/mission/C_program.cpp:5502-5533).
                let register = self.value_at(state)?;
                if register >= 0 && (*self.float_count as i32) > register {
                    let handle = self
                        .floats
                        .as_deref()
                        .and_then(|bank| bank.get(register as usize).copied())
                        .unwrap_or(0.0) as i32;
                    let effect = match opcode {
                        184 => RuntimeEffect::PauseStream(handle),
                        185 => RuntimeEffect::StopStream(handle),
                        _ => RuntimeEffect::DestroyStream(handle),
                    };
                    self.effect(state, effect)?;
                }
            }
            187 => {
                // STREAM_FADEVOL (mafia-re fe7e746
                // game/mission/C_program.cpp:5560-5566):
                // if (num_float_regs > f->value1 && f->value1 >= 0)
                //   IShowFade((int)float_regs[f->value1], f->value3, f->value4, f->value2);
                let Some(&ExtendedParameter::Fade {
                    value1,
                    value2,
                    value3,
                    value4,
                }) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current stream_fadevol parameter unavailable",
                    ));
                };
                if value1 >= 0 && (*self.float_count as i32) > value1 {
                    let handle = self
                        .floats
                        .as_deref()
                        .and_then(|bank| bank.get(value1 as usize).copied())
                        .unwrap_or(0.0) as i32;
                    self.effect(
                        state,
                        RuntimeEffect::FadeStream {
                            handle,
                            from_bits: value3.to_bits(),
                            to_bits: value4.to_bits(),
                            time_ms: value2,
                        },
                    )?;
                }
            }
            188 => {
                // STREAM_SETLOOP (mafia-re fe7e746
                // game/mission/C_program.cpp:5567-5573):
                // if (num_float_regs > p[0] && p[0] >= 0)
                //   IShowLoop((int)float_regs[p[0]], p[1] != 0);
                let [register, looping] = self.pair_ints(state)?;
                if register >= 0 && (*self.float_count as i32) > register {
                    let handle = self
                        .floats
                        .as_deref()
                        .and_then(|bank| bank.get(register as usize).copied())
                        .unwrap_or(0.0) as i32;
                    self.effect(
                        state,
                        RuntimeEffect::LoopStream {
                            handle,
                            looping: looping != 0,
                        },
                    )?;
                }
            }
            51 => {
                // TIMEROFF (mafia-re fe7e746 game/mission/C_program.cpp:3729-3731):
                // mafiaIndicators.RemoveFlags(INDF_TIMER).
                self.effect(state, RuntimeEffect::TimerOff)?;
            }
            69 => {
                // CLEARDIFFERENCES (mafia-re fe7e746
                // game/mission/C_program.cpp:3967-3969):
                // act_mission->GetGame()->SetClearDiffData().
                self.effect(state, RuntimeEffect::ClearDifferences)?;
            }
            318 | 319 => {
                // CITYMUSIC_OFF (318) / CITYMUSIC_ON (319) (mafia-re fe7e746
                // game/mission/C_program.cpp:7046-7051):
                // act_mission->GetGame()->CityMusicPaused(opcode == 318).
                self.effect(state, RuntimeEffect::CityMusicPaused(opcode == 318))?;
            }
            36 => {
                // SOUNDFADE (mafia-re C_program.cpp:3735-3752):
                // value1 = frame_reg, value2 = duration_ms, value3 = from, value4 = to.
                let Some(&ExtendedParameter::Fade {
                    value1,
                    value2,
                    value3,
                    value4,
                }) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current soundfade parameter unavailable",
                    ));
                };
                let frame = if value1 >= 0 && (*self.frame_count as i32) > value1 {
                    self.frame_register(value1)
                } else {
                    None
                };
                self.effect(
                    state,
                    RuntimeEffect::SoundFade {
                        frame,
                        duration_ms: value2,
                        from_bits: value3.to_bits(),
                        to_bits: value4.to_bits(),
                    },
                )?;
            }
            68 => {
                // LOADDIFFERENCES (mafia-re C_program.cpp:4059):
                // stages the requested difference file path.
                let FlowParameter::QuotedName(Some(raw_path)) = self.flow_payload(state)? else {
                    return Err(RuntimeError::Domain(
                        "current loaddifferences path unavailable",
                    ));
                };
                let mut path = [0u8; 64];
                let path_len = raw_path.len().min(64);
                path[..path_len].copy_from_slice(&raw_path[..path_len]);
                self.effect(
                    state,
                    RuntimeEffect::LoadDifferences {
                        path,
                        path_len: path_len as u8,
                    },
                )?;
            }
            42 => {
                // RECCLEAR (42): clear queued cutscene actor bindings.
                if !self.backend.supports_cutscene_and_dialog_effects() {
                    return Err(RuntimeError::UnsupportedCommand(opcode));
                }
                self.effect(state, RuntimeEffect::RecClear)?;
            }
            43 => {
                // RECADDACTOR (43): queue actor register + record name for RECLOAD.
                if !self.backend.supports_cutscene_and_dialog_effects() {
                    return Err(RuntimeError::UnsupportedCommand(opcode));
                }
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::name_parameter)
                    .ok_or(RuntimeError::Domain(
                        "current recaddactor parameter unavailable",
                    ))?;
                let register = param.register().ok_or(RuntimeError::Domain(
                    "current recaddactor register unavailable",
                ))?;
                let raw_name = param.name().unwrap_or(b"");
                let mut name = [0u8; 48];
                let copy_len = raw_name.len().min(48);
                name[..copy_len].copy_from_slice(&raw_name[..copy_len]);
                if register >= 0 && (*self.actor_count as i32) > register {
                    if let Some(actor) = self.actor_register(register) {
                        self.effect(
                            state,
                            RuntimeEffect::RecAddActor {
                                actor,
                                name,
                                name_len: copy_len as u8,
                            },
                        )?;
                    }
                }
            }
            44 | 45 => {
                // RECLOAD (44) / RECLOADFULL (45): load a cutscene recording file.
                if !self.backend.supports_cutscene_and_dialog_effects() {
                    return Err(RuntimeError::UnsupportedCommand(opcode));
                }
                let FlowParameter::QuotedName(Some(raw_name)) = self.flow_payload(state)? else {
                    return Err(RuntimeError::Domain("current recload filename unavailable"));
                };
                let mut name = [0u8; 48];
                let copy_len = raw_name.len().min(48);
                name[..copy_len].copy_from_slice(&raw_name[..copy_len]);
                let effect = if opcode == 44 {
                    RuntimeEffect::RecLoad {
                        name,
                        name_len: copy_len as u8,
                    }
                } else {
                    RuntimeEffect::RecLoadFull {
                        name,
                        name_len: copy_len as u8,
                    }
                };
                self.effect(state, effect)?;
            }
            46 => {
                // RECWAITFOREND (46): yield current tick while cutscene playback is active.
                if !self.backend.supports_cutscene_and_dialog_effects() {
                    return Err(RuntimeError::UnsupportedCommand(opcode));
                }
                if self.backend.cutscene_is_playing() {
                    state.continuation = 0;
                    advance = Advance::Stay;
                }
            }
            47 => {
                // RECUNLOAD (47): stop and unload the active cutscene recording.
                if !self.backend.supports_cutscene_and_dialog_effects() {
                    return Err(RuntimeError::UnsupportedCommand(opcode));
                }
                self.effect(state, RuntimeEffect::RecUnload)?;
            }
            82 => {
                // HUMAN_LOOKTOACTOR (mafia-re C_program.cpp:4197):
                // p[0] = actor_reg, p[1] = optional target_actor_reg (default -1),
                // p[2] = optional flags (default 0).
                let values = self.current_remaining_words(state)?;
                let actor_reg = values.first().copied().flatten().unwrap_or(-1);
                let target_reg = values.get(1).copied().flatten().unwrap_or(-1);
                if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    if let Some(actor) = self.actor_register(actor_reg) {
                        let target = if target_reg >= 0 && (*self.actor_count as i32) > target_reg {
                            self.actor_register(target_reg)
                        } else {
                            None
                        };
                        self.effect(state, RuntimeEffect::HumanLookToActor { actor, target })?;
                    }
                }
            }
            106 => {
                // HUMAN_FORCE_SETTOCAR (mafia-re C_program.cpp:4621):
                // p[0] = human_reg, p[1] = car_reg, p[2] = seat index.
                let values = self.current_remaining_words(state)?;
                let human_reg = values.first().copied().flatten().unwrap_or(-1);
                let car_reg = values.get(1).copied().flatten().unwrap_or(-1);
                let seat = values.get(2).copied().flatten().unwrap_or(0);
                let human = if human_reg >= 0 && (*self.actor_count as i32) > human_reg {
                    self.actor_register(human_reg)
                } else {
                    None
                };
                let car = if car_reg >= 0 && (*self.actor_count as i32) > car_reg {
                    self.actor_register(car_reg)
                } else {
                    None
                };
                self.effect(
                    state,
                    RuntimeEffect::HumanForceSetToCar { human, car, seat },
                )?;
            }
            113 => {
                // EMITPARTICLE (mafia-re C_program.cpp:4864):
                // p[0] = particle_id, p[1] = frame_reg, p[2] = optional count (default -1).
                let values = self.current_remaining_words(state)?;
                let particle_id = values.first().copied().flatten().unwrap_or(0);
                let frame_reg = values.get(1).copied().flatten().unwrap_or(-1);
                let count = values.get(2).copied().flatten().unwrap_or(-1);
                let target_frame = if frame_reg >= 0 && (*self.frame_count as i32) > frame_reg {
                    self.frame_register(frame_reg)
                } else {
                    None
                };
                self.effect(
                    state,
                    RuntimeEffect::EmitParticle {
                        particle_id,
                        target_frame,
                        count,
                    },
                )?;
            }
            352 => {
                // HUMAN_CANDIE (mafia-re C_program.cpp:7470):
                // scalar int flag toggling whether the program's owner human can die.
                let value = self.value_at(state)?;
                self.effect(
                    state,
                    RuntimeEffect::HumanCanDie {
                        actor: *self.owner,
                        can_die: value != 0,
                    },
                )?;
            }
            57 => {
                // Original CMD_GETACTORSDIST (mafia-re 113b5b6
                // game/mission/C_program.cpp:3631-3650, dispatching
                // C_program::Process GAME 0x46d3b0; S_vector::Magnitude):
                // with a bad float register breaks leaving the bank
                // untouched, else stores 0.0 first. Bad or missing actor
                // registers leave that 0.0 and advance. Live frames supply
                // world positions for the distance; a missing frame leaves
                // 0.0. With the fourth word set and the second actor dead,
                // the distance clamps to at least 0.1 then negates. Only a
                // refusing world stops dispatch.
                let values = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.getactorsdist_parameter())
                    .map(|parameter| parameter.values())
                    .ok_or(RuntimeError::Domain(
                        "current getactorsdist parameter unavailable",
                    ))?;
                let (areg_a, areg_b, freg, dead_flag) = (
                    values[0].ok_or(RuntimeError::Domain(
                        "current getactorsdist actor-a unavailable",
                    ))?,
                    values[1].ok_or(RuntimeError::Domain(
                        "current getactorsdist actor-b unavailable",
                    ))?,
                    values[2].ok_or(RuntimeError::Domain(
                        "current getactorsdist float register unavailable",
                    ))?,
                    values[3].ok_or(RuntimeError::Domain(
                        "current getactorsdist dead flag unavailable",
                    ))?,
                );
                if freg < 0 || (*self.float_count as i32) <= freg {
                    // Native float-register guard breaks first.
                } else {
                    let bank = self.floats.as_mut().ok_or(RuntimeError::Domain(
                        "float bank unavailable for admitted count",
                    ))?;
                    let slot = bank.get_mut(freg as usize).ok_or(RuntimeError::Domain(
                        "float destination outside admitted bank",
                    ))?;
                    *slot = 0.0;
                    if let (Some(actor_a), Some(actor_b)) =
                        (self.actor_register(areg_a), self.actor_register(areg_b))
                    {
                        let mut distance: Option<f32> = None;
                        // Resolve frames live; frameless actors are a host-only
                        // state with no native branch (the original
                        // dereferences GetFrame() unconditionally), so they
                        // keep the stored 0.0 instead of touching null.
                        let frame_a = self
                            .backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .actor_frame(actor_a)
                            .map_err(RuntimeError::Lookup)?;
                        let frame_b = self
                            .backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .actor_frame(actor_b)
                            .map_err(RuntimeError::Lookup)?;
                        if let (Some(frame_a), Some(frame_b)) = (frame_a, frame_b) {
                            let pos_a = self
                                .backend
                                .lookup_world()
                                .map_err(RuntimeError::Lookup)?
                                .frame_world_position(frame_a)
                                .map_err(RuntimeError::Lookup)?;
                            let pos_b = self
                                .backend
                                .lookup_world()
                                .map_err(RuntimeError::Lookup)?
                                .frame_world_position(frame_b)
                                .map_err(RuntimeError::Lookup)?;
                            let dx = pos_a[0] - pos_b[0];
                            let dy = pos_a[1] - pos_b[1];
                            let dz = pos_a[2] - pos_b[2];
                            distance = Some((dx * dx + dy * dy + dz * dz).sqrt());
                        }
                        if let Some(mut value) = distance {
                            if dead_flag != 0 {
                                let dead_b = self
                                    .backend
                                    .lookup_world()
                                    .map_err(RuntimeError::Lookup)?
                                    .actor_dead(actor_b)
                                    .map_err(RuntimeError::Lookup)?;
                                if dead_b {
                                    if value < 0.1 {
                                        value = 0.1;
                                    }
                                    value *= -1.0;
                                }
                            }
                            let bank = self.floats.as_mut().ok_or(RuntimeError::Domain(
                                "float bank unavailable for admitted count",
                            ))?;
                            let slot = bank.get_mut(freg as usize).ok_or(RuntimeError::Domain(
                                "float destination outside admitted bank",
                            ))?;
                            *slot = value;
                        }
                    }
                    // Bad or missing actor registers leave the stored 0.0.
                }
            }
            209 => {
                // GETTICKTIME: float_regs[reg] = delta
                let reg = self.value_at(state)?;
                if reg >= 0 {
                    if let Some(bank) = self.floats.as_mut() {
                        if let Some(slot) = bank.get_mut(reg as usize) {
                            *slot = delta as f32;
                        }
                    }
                }
            }
            210 => {
                // GETGAMETIME: float_regs[reg] = game_time
                let reg = self.value_at(state)?;
                if reg >= 0 {
                    if let Some(bank) = self.floats.as_mut() {
                        if let Some(slot) = bank.get_mut(reg as usize) {
                            *slot = (read_game_clock(self.game_clock)? as i32) as f32;
                        }
                    }
                }
            }
            81 => {
                // GAME_NIGHTMISSION: SetNightMission(int_param != 0)
                let value = self.value_at(state)?;
                self.effect(state, RuntimeEffect::SetNightMission(value != 0))?;
            }
            180 => {
                // USE_LIGHTCACHE: C_game::UseLightCacheSystem(), no operands
                self.effect(state, RuntimeEffect::UseLightCache)?;
            }
            164 => {
                // MISSION_OBJECTIVES: ObjectivesAdd(*(int *)params)
                let id = self.value_at(state)?;
                self.effect(state, RuntimeEffect::MissionObjectivesAdd(id))?;
            }
            165 => {
                // MISSION_OBJECTIVESREMOVE: ObjectivesRemove(*(int *)params)
                let id = self.value_at(state)?;
                self.effect(state, RuntimeEffect::MissionObjectivesRemove(id))?;
            }
            166 => {
                // MISSION_OBJECTIVESCLEAR: ObjectivesClear(), no operands
                self.effect(state, RuntimeEffect::MissionObjectivesClear)?;
            }
            167 => {
                // Original CMD_RACING_MISSION6_INIT (mafia-re
                // game/mission/C_program.cpp:5618-5624, dispatching
                // C_program::Process GAME 0x46d3b0): calls
                // `RacingMisse06(p[0], p[1], p[2], p[3])` and advances.
                let [laps, opponents, circuit, car_id] = self.quad_payload(state)?;
                self.effect(
                    state,
                    RuntimeEffect::RacingMission6Init {
                        laps: laps as u32,
                        opponents: opponents as u32,
                        circuit: circuit as u32,
                        car_id: car_id as u32,
                    },
                )?;
            }
            239 => {
                // INTRO_SUBTITLE_ADD: IntroSubtitlesAdd(p[0], p[1])
                let [a, b] = self.pair_ints(state)?;
                self.effect(state, RuntimeEffect::IntroSubtitleAdd(a as u32, b as u32))?;
            }
            240 => {
                // SUBTITLE_ADD: IntroSubtitlesAddSimple(*(int *)params)
                let id = self.value_at(state)?;
                self.effect(state, RuntimeEffect::SubtitleAdd(id as u32))?;
            }
            95 => {
                // Original CMD_PLAYER_LOCKCONTROLS (mafia-re 113b5b6
                // game/mission/C_program.cpp:4172-4180, dispatching
                // C_program::Process GAME 0x46d3b0; C_player::LockControls
                // GAME 0x595f00 STUB): records `param != 0` on the game player
                // for a future owner; the native body is an empty STUB
                // storing nothing. No player advances without effect; Do_Breath stays
                // DEFERRED (needs the player breath/animation owner). Only a
                // refusing world stops dispatch.
                let value = self.value_at(state)?;
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .set_player_controls_locked(value != 0)
                    .map_err(RuntimeError::Lookup)?;
            }
            105 => {
                // Original CMD_HUMAN_GETOWNER (mafia-re 113b5b6
                // game/mission/C_program.cpp:4325-4339, dispatching
                // C_program::Process GAME 0x46d3b0; C_human::GetCar GAME
                // 0x47b7b0): with out-of-range registers or a missing source
                // actor breaks leaving the destination untouched, like the
                // native register guards. A resolved non-human advances
                // without dest write (native type gate). A human writes its
                // live car latch (null becomes empty). The three-conjunct
                // nulling gate (GetCar()->GetType() == ACTOR_CAR plus
                // action_state != HUMAN_ACTION_CAR 9 per C_human.h:145 with
                // seat > -1) needs enter-car AI and stays DEFERRED: the car
                // latch is an untyped ActorReferenceId, so the type conjunct
                // is deferred with the seat/action writers. Only a refusing
                // world stops dispatch.
                let pair = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.pair_parameter())
                    .map(|parameter| parameter.values())
                    .ok_or(RuntimeError::Domain(
                        "current getowner parameter unavailable",
                    ))?;
                let (src, dst) = (
                    pair[0].ok_or(RuntimeError::Domain("current getowner source unavailable"))?,
                    pair[1].ok_or(RuntimeError::Domain(
                        "current getowner destination unavailable",
                    ))?,
                );
                if src < 0
                    || dst < 0
                    || (*self.actor_count as i32) <= src
                    || (*self.actor_count as i32) <= dst
                {
                    // Native register guards break first.
                } else if let Some(actor) = self.actor_register(src) {
                    let car = self
                        .backend
                        .lookup_world()
                        .map_err(RuntimeError::Lookup)?
                        .human_car(actor)
                        .map_err(RuntimeError::Lookup)?;
                    if let Some(car) = car {
                        let actors = self.actors.as_mut().ok_or(RuntimeError::Domain(
                            "actor bank unavailable for admitted count",
                        ))?;
                        let slot = actors.get_mut(dst as usize).ok_or(RuntimeError::Domain(
                            "actor destination outside admitted bank",
                        ))?;
                        *slot = car
                            .map_or(RuntimeReferenceSlot::Empty, RuntimeReferenceSlot::Reference);
                    }
                }
            }
            143 => {
                // Original CMD_ISCARUSABLE (mafia-re 113b5b6
                // game/mission/C_program.cpp:4954-4960, dispatching
                // C_program::Process GAME 0x46d3b0; C_car::IsCarUsable GAME
                // 0x429850 STUB false): with bad registers breaks leaving the
                // float bank untouched. A resolved non-car advances without
                // store (native type gate). A car stores the predicate as a
                // float (1.0/0.0; always 0.0 until the stub is replaced).
                // Partial: the full usable predicate stays DEFERRED. Only a
                // refusing world stops dispatch.
                let pair = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.pair_parameter())
                    .map(|parameter| parameter.values())
                    .ok_or(RuntimeError::Domain(
                        "current iscarusable parameter unavailable",
                    ))?;
                let (areg, freg) = (
                    pair[0].ok_or(RuntimeError::Domain(
                        "current iscarusable actor unavailable",
                    ))?,
                    pair[1].ok_or(RuntimeError::Domain(
                        "current iscarusable float register unavailable",
                    ))?,
                );
                if areg < 0
                    || freg < 0
                    || (*self.actor_count as i32) <= areg
                    || (*self.float_count as i32) <= freg
                {
                } else if let Some(actor) = self.actor_register(areg) {
                    let usable = self
                        .backend
                        .lookup_world()
                        .map_err(RuntimeError::Lookup)?
                        .is_car_usable(actor)
                        .map_err(RuntimeError::Lookup)?;
                    if let Some(usable) = usable {
                        let bank = self.floats.as_mut().ok_or(RuntimeError::Domain(
                            "float bank unavailable for admitted count",
                        ))?;
                        let slot = bank.get_mut(freg as usize).ok_or(RuntimeError::Domain(
                            "float destination outside admitted bank",
                        ))?;
                        *slot = if usable { 1.0 } else { 0.0 };
                    }
                }
            }
            147 => {
                // Original CMD_CAR_GETSPEED (mafia-re 113b5b6
                // game/mission/C_program.cpp:4994-5000, dispatching
                // C_program::Process GAME 0x46d3b0; C_Vehicle::GetSpeed GAME
                // 0x47b0f0 reads speed at 0x59c m/s): with bad registers
                // breaks leaving the float bank untouched. A resolved non-car
                // advances without store (native type gate). A car stores
                // `speed * 3.6f` km/h. The dynamics producer (SetVelocity)
                // stays open. Only a refusing world stops dispatch.
                let pair = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.pair_parameter())
                    .map(|parameter| parameter.values())
                    .ok_or(RuntimeError::Domain(
                        "current getspeed parameter unavailable",
                    ))?;
                let (areg, freg) = (
                    pair[0].ok_or(RuntimeError::Domain("current getspeed actor unavailable"))?,
                    pair[1].ok_or(RuntimeError::Domain(
                        "current getspeed float register unavailable",
                    ))?,
                );
                if areg < 0
                    || freg < 0
                    || (*self.actor_count as i32) <= areg
                    || (*self.float_count as i32) <= freg
                {
                } else if let Some(actor) = self.actor_register(areg) {
                    let speed = self
                        .backend
                        .lookup_world()
                        .map_err(RuntimeError::Lookup)?
                        .car_speed(actor)
                        .map_err(RuntimeError::Lookup)?;
                    if let Some(speed) = speed {
                        let bank = self.floats.as_mut().ok_or(RuntimeError::Domain(
                            "float bank unavailable for admitted count",
                        ))?;
                        let slot = bank.get_mut(freg as usize).ok_or(RuntimeError::Domain(
                            "float destination outside admitted bank",
                        ))?;
                        *slot = speed * 3.6;
                    }
                }
            }
            149 => {
                // Original CMD_CAR_FORCESTOP (mafia-re 113b5b6
                // game/mission/C_program.cpp:5803-5814, dispatching
                // C_program::Process GAME 0x46d3b0: `Deactivate(0)` +
                // `Reset(0.0f, true)`): with a bad register or a missing
                // actor breaks. A resolved non-car advances without effect
                // (native type gate). A car latches the stop; the
                // physics/AI effects of those calls stay DEFERRED (needs
                // vehicle dynamics, camera, HUD). Only a refusing world stops
                // dispatch.
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.actor_count as i32) > reg {
                    if let Some(actor) = self.actor_register(reg) {
                        self.backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .force_stop_car(actor)
                            .map_err(RuntimeError::Lookup)?;
                    }
                }
            }
            150 => {
                // Original CMD_CAR_BREAKMOTOR (mafia-re 113b5b6
                // game/mission/C_program.cpp:5002-5008, dispatching
                // C_program::Process GAME 0x46d3b0; C_car::SetBreakMotor GAME
                // 0x47b3e0 stores break_motor at 0x210d): with a bad actor
                // register breaks. A resolved non-car advances without effect
                // (native type gate). A car stores `p[1]`. Only a refusing
                // world stops dispatch.
                let pair = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.pair_parameter())
                    .map(|parameter| parameter.values())
                    .ok_or(RuntimeError::Domain(
                        "current breakmotor parameter unavailable",
                    ))?;
                let (areg, on) = (
                    pair[0].ok_or(RuntimeError::Domain("current breakmotor actor unavailable"))?,
                    pair[1].ok_or(RuntimeError::Domain(
                        "current breakmotor switch unavailable",
                    ))?,
                );
                if areg >= 0 && (*self.actor_count as i32) > areg {
                    if let Some(actor) = self.actor_register(areg) {
                        self.backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .set_car_break_motor(actor, on != 0)
                            .map_err(RuntimeError::Lookup)?;
                    }
                }
            }
            213 => {
                // Original CMD_SETCITYTRAFFICVISIBLE (mafia-re 113b5b6
                // game/mission/C_program.cpp:5677-5682, dispatching
                // C_program::Process GAME 0x46d3b0; C_game::SetTrafficVisible
                // GAME 0x5a8470 STUB): stores `p[0] != 0`. A backend without
                // game ownership records it without applying; the
                // traffic_generator visible flag is the future owner.
                let value = self.value_at(state)?;
                self.effect(state, RuntimeEffect::SetCityTrafficVisible(value != 0))?;
            }
            307 => {
                // Original CMD_NOANIMPRELOAD (mafia-re 113b5b6
                // game/mission/C_program.cpp:6766, dispatching
                // C_program::Process GAME 0x46d3b0; C_game::SetAnimPreload
                // GAME 0x47b690): stores false with no operands. A backend
                // without game ownership records it without applying; the
                // animation_catalog preload flag is the future owner.
                self.effect(state, RuntimeEffect::DisableAnimPreload)?;
            }
            183 => {
                // Original CMD_STREAM_PLAY (mafia-re fe7e746
                // game/mission/C_program.cpp:5301-5314, dispatching
                // C_program::Process GAME 0x46d3b0): `int i =
                // *(int *)params; if (0 <= i < num_float_regs) { show =
                // GetIShow((int)float_regs[i]); if (show) { Play, SetVolume,
                // IShowStoreVolume, CityMusicOff } }`. The bounds check
                // runs before the bank read (native short-circuit); a bad
                // register or a missing float bank advances silently like
                // the empty-bank 0.0 reads elsewhere. The backend resolves
                // the show handle against the live registry.
                let register = self.value_at(state)?;
                if register >= 0 && (*self.float_count as i32) > register {
                    let handle = self
                        .floats
                        .as_deref()
                        .and_then(|bank| bank.get(register as usize).copied())
                        .unwrap_or(0.0) as i32;
                    self.effect(state, RuntimeEffect::PlayStream(handle))?;
                }
            }
            50 => {
                // Original CMD_TIMERON (mafia-re fe7e746
                // game/mission/C_program.cpp:3547-3555, dispatching
                // C_program::Process GAME 0x46d3b0): `TimerSetTime(p[0..2])`,
                // `TimerSetInterval(p[3])`, `AddFlags(INDF_TIMER)` and
                // `C_traffic_generator::ZrusVsechnyMavajici()`. The four
                // words ride the quad payload; the backend stages the
                // timer and cancels waving over its live pedestrians.
                let [hour, minute, second, interval] = self.quad_payload(state)?;
                self.effect(
                    state,
                    RuntimeEffect::TimerOn(
                        hour as u32,
                        minute as u32,
                        second as u32,
                        interval as u32,
                    ),
                )?;
            }
            0x1000 | 0x1001 | 0x1003 | 0x1004 | 0x100b | 0x101a | 0x1026 | 0x102a | 0x102b
            | 0x1031 | 0x1034 | 0x103a | 0x103b => {
                advance = self.dispatch_entity(state, opcode)?;
            }
            0x1000..=0x103f => return Err(RuntimeError::UnsupportedCommand(opcode)),
            opcode => return Err(RuntimeError::UnsupportedCommand(opcode)),
        }
        advance.apply(state, self.last_pc, self.elapsed, self.command_time, delta);
        Ok(None)
    }
}

impl Advance {
    fn apply(
        self,
        state: &mut ResetState,
        last_pc: &mut u32,
        elapsed: &mut u32,
        command_time: &mut u32,
        delta: i32,
    ) {
        *last_pc = state.program_counter;
        *elapsed = 0;
        match self {
            Advance::Next => {
                *command_time = 0;
                state.program_counter = state.program_counter.wrapping_add(1);
            }
            Advance::Jump(target) => {
                *command_time = 0;
                state.program_counter = target;
            }
            Advance::Stay => {}
            Advance::DetectorNext => {
                // C_detector::Process detector-arm tail: NextCommand(NULL),
                // then `command_time += time`. The shared dispatch top already
                // added this tick's delta once, so reset to exactly that
                // delta instead of zeroing.
                *command_time = delta as u32;
                state.program_counter = state.program_counter.wrapping_add(1);
            }
        }
    }
}
#[cfg(test)]
#[path = "program_runtime_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "program_runtime_name_tests.rs"]
mod name_tests;
