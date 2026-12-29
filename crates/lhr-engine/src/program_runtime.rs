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
//! mafia-re 2a0d9f5 game/actors/C_detector.cpp:412-495) for Detector-vtable
//! programs: PROGRAM_STORAGE (38) parks with ACTSTATE_NONE,
//! DETECTOR_INRANGE (29) counts live in-range humans
//! into the float bank, DETECTOR_WAITFORUSE (32) registers a live gameplay
//! interaction, WAITFORHIT (33) parks on stationary collision shapes,
//! and CREATEDYNCOLL (346)/ERASEDYNCOLL (347) register or retire collisions
//! following the actor. Base programs keep the base Process only.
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
use crate::game_housekeeping::{GameClockSource, GameRandomSource, GameScriptEvent};
#[path = "program_runtime_lookup.rs"]
mod lookup;
pub use lookup::{LookupRuntimeBackend, RuntimeLookupWorld};
#[path = "program_runtime/player_controls.rs"]
mod player_controls;
#[path = "program_runtime/player_police.rs"]
mod player_police;
pub use player_police::PlayerPoliceQuery;
#[path = "program_runtime/actions.rs"]
mod actions;
pub use actions::{
    ScriptCarStep, ScriptCarUse, ScriptDistance, ScriptDriveDeath, ScriptDriveOrder,
    ScriptDriveStatus, ScriptEntityAction, ScriptHumanAction, ScriptJobPoll,
};
#[path = "program_runtime/boxes.rs"]
mod boxes;
pub use boxes::ScriptBoxCommand;
#[path = "program_runtime/entity_control.rs"]
mod entity_control;
#[path = "program_runtime/events.rs"]
mod events;
pub use events::{ScriptControl, ScriptEventProgram};
#[path = "program_runtime/garage.rs"]
mod garage;
#[path = "program_runtime/gun_shop.rs"]
mod gun_shop;
#[path = "program_runtime/inventory.rs"]
mod inventory;
#[path = "program_runtime/menu.rs"]
mod menu;
pub use garage::{ScriptGarageCommand, ScriptGarageResult};
pub use gun_shop::{GunShopStatus, ScriptGunShopCall};
pub use menu::{ScriptMenuTicket, ScriptMenuTicket as GarageManagerTicket};
#[path = "program_runtime/presentation.rs"]
mod presentation;
pub use presentation::{ScriptPresentationCommand, ScriptPresentationWorld, ScriptSoundFade};
#[path = "program_runtime/remote_registers.rs"]
mod remote_registers;
pub use remote_registers::ScriptRegisterSource;
#[path = "program_runtime/scene_object.rs"]
mod scene_object;
pub use scene_object::{
    ScriptActorPlacement, ScriptHandAction, ScriptObjectCommand, ScriptObjectWorld,
};
#[path = "program_runtime/vectors.rs"]
mod vectors;
pub use vectors::ScriptLineHit;
#[path = "program_runtime/vehicle.rs"]
mod vehicle;
pub use vehicle::{ScriptCarLight, ScriptLightMode, ScriptVehicleCommand};

/// A valid source register has been selected, but no snapshot is made until
/// the live human and current mission stacks are borrowed by the backend.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScriptStackCommand {
    PushInventory(ActorReferenceId),
    PopInventory(ActorReferenceId),
    PushCharacter(ActorReferenceId),
    PopCharacter(ActorReferenceId),
    PushFloat(usize),
    PopFloat(usize),
}
#[path = "program_act_state_parameters.rs"]
mod act_state_parameters;
#[path = "program_block_parameters.rs"]
mod block_parameters;
#[path = "program_detector_parameters.rs"]
mod detector_parameters;
#[path = "program_event_parameters.rs"]
mod event_parameters;
pub(crate) use event_parameters::{EVENT_DETECTOR_HIT, EVENT_ENEMY_TO_SCRIPT};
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
use crate::program_parser::{
    c_length, extrude_params, extrude_string, ExtrudedParams, ParserLocale,
};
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
    ctrl_read_type, find_near_actor_type, supports_remaining_opcode,
    AsciiRemainingParameterBackend, RemainingDecodeError, RemainingParameter,
    RemainingParameterBackend, RemainingParameterSlot, CTRL_READ_TYPES, FINDNEARACTOR_ACTOR_TYPES,
    REMAINING_OPCODE_IDS,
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
    script_menu: Option<ScriptMenuTicket>,
    entity_command_state: Option<u32>,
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
    /// C_program's priority word (mafia-re 2a0d9f5 game/mission/C_program.cpp:312).
    pub fn ai_priority(&self) -> f32 {
        f32::from_bits(self.command_budget_bits)
    }

    pub fn program_counter(&self) -> u32 {
        self.scheduler.program_counter
    }
    pub fn continuation(&self) -> bool {
        self.scheduler.continuation != 0
    }
}
impl<'a> RuntimeView<'a> {
    pub(crate) fn command_location(&self, actor_name: Option<&[u8]>) -> String {
        let Some(source) = self.source else {
            return format!("program (pc={})", self.program_counter());
        };
        let name = source.name.filter(|name| !name.is_empty()).or(actor_name);
        let name = name
            .map(String::from_utf8_lossy)
            .unwrap_or_else(|| format!("{:?}", source.owner).into());
        describe_instruction(&name, self.program_counter(), source.opcode)
    }

    pub(crate) fn program_actor(&self) -> Option<ActorReferenceId> {
        self.source.and_then(|source| source.owner)
    }

    pub(crate) fn recording_filename(&self) -> Result<&'a [u8], String> {
        match self
            .parameter
            .and_then(InstructionParameter::flow_parameter)
        {
            Some(FlowParameter::QuotedName(Some(name))) => Ok(name),
            _ => Err("recording filename unavailable".into()),
        }
    }

    pub(crate) fn extended(&self) -> Option<&'a ExtendedParameter> {
        self.parameter
            .and_then(InstructionParameter::extended_parameter)
    }

    /// Full decoded model filename for `HUMAN_CHANGEMODEL` (`128`), preserving
    /// up to all 63 native bytes even when exceeding the compact 48-byte inline
    /// buffer on [`RuntimeEffect::HumanChangeModel`].
    pub fn human_change_model_name(&self) -> Option<&'a [u8]> {
        match self.extended() {
            Some(ExtendedParameter::HumanChangeModel { name, name_len, .. }) => {
                Some(&name[..usize::from(*name_len).min(name.len())])
            }
            _ => None,
        }
    }

    fn mission_change(&self) -> Result<(&'a [u8], &'a [u8], f32), String> {
        let p = self
            .parameter
            .and_then(InstructionParameter::change_mission_parameter)
            .ok_or("current change_mission parameter unavailable")?;
        Ok((
            p.name1().unwrap_or_default(),
            p.name2().unwrap_or_default(),
            p.value().unwrap_or(0.0),
        ))
    }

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
        ProgramActorRegisters(self.actors.as_deref_mut()).invalidate(actor);
    }
}

/// Only the actor slots of the program borrowed for the current instruction.
/// A program without DIM_ACT still owns its dispatch lease.
pub struct ProgramActorRegisters<'a>(Option<&'a mut [RuntimeReferenceSlot<ActorReferenceId>]>);

impl ProgramActorRegisters<'_> {
    pub(crate) fn invalidate(self, actor: ActorReferenceId) {
        if let Some(bank) = self.0 {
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
/// - `EXPLOSION` (49) / `POLICEMANAGER_SETSPEED` (138): `float[2]`
///   (mafia-re 2a0d9f5 game/mission/C_program.cpp:1384-1393)
/// - `GET_PM_STATE` (175): `int[3]` with third word `1 << clamp(atoi(p[2]), 0, 12)` (:934-950)
/// - `COMPAREACTORS` (308) / `COMPAREFRAMES` (310): `int[3]` (:1311-1321)
/// - `CAMERA_SETFOV` (358), `FREERIDE_SCORESET` (365), `FREERIDE_SCOREADD` (367)
///   and `POLICE_SPEED_FACTOR` (377) share `S_operand` with `SETMISSIONNUMBER` (85).
#[derive(Clone, Debug, PartialEq)]
pub enum ExtendedParameter {
    VectorSet {
        start: i32,
        value: [f32; 3],
    },
    CollisionLine {
        result: i32,
        origin: i32,
        delta: i32,
        point: i32,
        normal: i32,
    },
    PlaySound {
        name: Box<[u8]>,
        frame_reg: i32,
        range: f32,
        volume: f32,
        result_reg: i32,
        fade: f32,
    },
    PlaySoundStop {
        number_reg: i32,
        fade: f32,
    },
    SoundSetVolume {
        frame_reg: i32,
        // FLT[-1] selects the literal slot without initializing it.
        volume: Option<FlowOperand>,
    },
    SetAiPriority(f32),
    EnemyChangeAnim {
        primary: Box<[u8]>,
        secondary: Box<[u8]>,
    },
    HumanChangeAnim {
        actor_reg: i32,
        primary: Box<[u8]>,
        secondary: Box<[u8]>,
    },
    PersonPlayAnim {
        actor_reg: i32,
        name: Box<[u8]>,
        result_reg: i32,
        simple: bool,
        load_track: bool,
    },
    CarPermissionLetter(u8),
    DoorSetOpenPose {
        actor_reg: i32,
        percent: f32,
    },
    CarSetSpeed {
        actor_reg: i32,
        speed_kmh: f32,
    },
    CreatePhysicalObject {
        frame_reg: i32,
        impulse: i32,
        vertical_speed: f32,
        weight: f32,
    },
    CarSetActLevel {
        actor_reg: i32,
        level: FlowOperand,
    },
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
    HumanChangeModel {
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
    WeatherSetParam {
        param: i32,
        is_float: bool,
        value_reg: i32,
        int_value: i32,
        float_value: f32,
    },
    /// `CMD_CAMERA_SETSWING` (`53`, `C_program.cpp:1452-1462`):
    /// `S_float_int_params { value1 = on, value = swing, value2 = frame_reg }`.
    CameraSetSwing {
        on: i32,
        swing: f32,
        frame_reg: i32,
    },
    /// `CMD_AIRPLANE_START` (`54`) and `CMD_CAR_SETDOOROPEN` (`141`)
    /// (`C_program.cpp:1463-1472`):
    /// `S_float_int_params { value1, value2, value }`.
    IntIntFloat {
        value1: i32,
        value2: i32,
        value: f32,
    },
    /// `CMD_SETNPCKILLEVENT` (`342`, `C_program.cpp:1214-1231`):
    /// `S_event_params { value1 = actor_reg, value2 = event_id, name }`
    /// with raw third token `<= 31` bytes and quoted string extraction.
    SetNpcKillEvent {
        actor_reg: i32,
        event_id: i32,
        name: [u8; 32],
        name_len: u8,
    },
    /// `CMD_VECT_MUL_SCL` (`263`, `C_program.cpp:1695-1709`):
    /// `S_reg_operand_params { reg = start, value_reg/value = scalar }`.
    VectorMulScalar {
        start: i32,
        scalar: FlowOperand,
    },
    /// `CMD_HUMAN_THROWGRENADE` (`345`, `C_program.cpp:1723-1735`):
    /// `S_grenade_params { reg = actor_reg, value1 = angle_deg, value2 = speed }`.
    HumanThrowGrenade {
        actor_reg: i32,
        angle_deg: f32,
        speed: f32,
    },
}

fn supports_extended_opcode(opcode: u32) -> bool {
    matches!(
        opcode,
        5 | 21
            | 22
            | 36
            | 49
            | 53
            | 54
            | 56
            | 72
            | 76
            | 77
            | 85
            | 96
            | 101
            | 111
            | 124
            | 128
            | 135
            | 138
            | 141
            | 144
            | 148
            | 171
            | 175
            | 181
            | 187
            | 199
            | 205
            | 208
            | 218
            | 236
            | 261
            | 263
            | 295
            | 308
            | 310
            | 326
            | 342
            | 345
            | 358
            | 363
            | 365
            | 367
            | 377
            | 380
    )
}

/// One writable argument list. Conversion reads only the counted token, and
/// quoted strings and register operands retain their in-place terminator writes.
struct ExtendedTokens<'a> {
    source: &'a mut [u8],
    params: ExtrudedParams,
}

impl ExtendedTokens<'_> {
    fn offset(&self, index: usize) -> usize {
        self.params.offsets[index].expect("counted parameter")
    }

    fn token(&self, index: usize) -> Result<&[u8], RuntimeError> {
        let token = &self.source[self.offset(index)..];
        let len = c_length(token).map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?;
        Ok(&token[..len])
    }

    fn integer(&self, index: usize) -> Result<i32, RuntimeError> {
        ascii_integer_prefix(self.token(index)?)
            .map_err(|error| RuntimeError::Parameter(error.to_string()))
    }

    fn float(&self, index: usize) -> Result<f32, RuntimeError> {
        ascii_float_prefix(self.token(index)?)
            .map_err(|error| RuntimeError::Parameter(error.to_string()))
    }

    fn operand(&mut self, index: usize) -> Result<Option<FlowOperand>, RuntimeError> {
        let start = self.offset(index);
        flow_parameters::decode_flow_operand(&mut self.source[start..])
            .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))
    }

    fn quoted_name(&mut self, opcode: u32, index: usize) -> Result<Option<&[u8]>, RuntimeError> {
        let start = self.offset(index);
        let token = &mut self.source[start..];
        let Some(range) =
            extrude_string(token).map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
        else {
            return Ok(None);
        };
        // mafia-re 2a0d9f5 game/mission/C_program.h:515-529,541-549,602-613.
        // The fixed 64-byte fields must also hold the terminating NUL.
        if range.len() >= 64 {
            return Err(RuntimeError::Parameter(format!(
                "opcode {opcode} name length {} exceeds 63 bytes",
                range.len()
            )));
        }
        Ok(Some(&token[range]))
    }
}

fn decode_extended_parameter(
    opcode: u32,
    source: &mut [u8],
) -> Result<Option<ExtendedParameter>, RuntimeError> {
    if matches!(opcode, 5 | 56 | 171 | 236) {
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
    let count = params.count;
    let mut args = ExtendedTokens { source, params };
    let parameter = match (opcode, count) {
        // mafia-re 2a0d9f5 game/mission/C_program.cpp:836-847,1710-1722.
        (199 | 261, 4) => ExtendedParameter::VectorSet {
            start: args.integer(0)?,
            value: [args.float(1)?, args.float(2)?, args.float(3)?],
        },
        // mafia-re game/mission/C_program.cpp:1695-1709 (VECT_MUL_SCL).
        (263, 2) => {
            let start = args.integer(0)?;
            let Some(scalar) = args.operand(1)? else {
                return Ok(None);
            };
            ExtendedParameter::VectorMulScalar { start, scalar }
        }
        // mafia-re game/mission/C_program.cpp:1723-1735 (HUMAN_THROWGRENADE).
        (345, 3) => ExtendedParameter::HumanThrowGrenade {
            actor_reg: args.integer(0)?,
            angle_deg: args.float(1)?,
            speed: args.float(2)?,
        },
        (295, 5) => ExtendedParameter::CollisionLine {
            result: args.integer(0)?,
            origin: args.integer(1)?,
            delta: args.integer(2)?,
            point: args.integer(3)?,
            normal: args.integer(4)?,
        },
        // mafia-re 2a0d9f5 game/mission/C_program.cpp:1131-1161. Fade
        // is stored as a float before the optional reciprocal conversion.
        (21, 4..=6) => {
            let Some(name) = args.quoted_name(opcode, 0)? else {
                return Ok(None);
            };
            let name = Box::from(name);
            let frame_reg = args.integer(1)?;
            let range = args.float(2)?;
            let volume = args.float(3)?;
            let result_reg = if count >= 5 { args.integer(4)? } else { 0 };
            let fade = if count == 6 { args.float(5)? } else { 0.0 };
            ExtendedParameter::PlaySound {
                name,
                frame_reg,
                range,
                volume,
                result_reg,
                fade: presentation::fade_rate(fade),
            }
        }
        // mafia-re 2a0d9f5 game/mission/C_program.cpp:1323-1338.
        // This duration uses atoi, then a binary32 spill before division.
        (22, 1 | 2) => {
            let number_reg = args.integer(0)?;
            let duration = if count == 2 { args.integer(1)? } else { 0 };
            let single = duration as f32;
            crate::native_precision::record_precision(f64::from(single) != f64::from(duration));
            ExtendedParameter::PlaySoundStop {
                number_reg,
                fade: presentation::fade_rate(single),
            }
        }
        // mafia-re 2a0d9f5 game/mission/C_program.cpp:1372-1383,6040-6056.
        (36 | 187, 4) => ExtendedParameter::Fade {
            value1: args.integer(0)?,
            value2: args.integer(1)?,
            value3: args.float(2)?,
            value4: args.float(3)?,
        },
        // mafia-re 2a0d9f5 game/mission/C_program.cpp:1339-1350.
        (144 | 148, 2) => {
            let actor_reg = args.integer(0)?;
            let raw = args.integer(1)?;
            let single = raw as f32;
            crate::native_precision::record_precision(f64::from(single) != f64::from(raw));
            if opcode == 144 {
                ExtendedParameter::DoorSetOpenPose {
                    actor_reg,
                    percent: single,
                }
            } else {
                ExtendedParameter::CarSetSpeed {
                    actor_reg,
                    speed_kmh: single,
                }
            }
        }
        (205, 4) => ExtendedParameter::CreatePhysicalObject {
            frame_reg: args.integer(0)?,
            impulse: args.integer(1)?,
            vertical_speed: args.float(2)?,
            weight: args.float(3)?,
        },
        // mafia-re 2a0d9f5 game/mission/C_program.cpp:1474-1482,4077-4086.
        // Clamping and priority inversion belong to Process.
        (72, 1) => ExtendedParameter::SetAiPriority(args.float(0)?),
        // mafia-re 2a0d9f5 game/mission/C_program.cpp:1483-1527. HUMAN
        // reads a signed register before the same pair of names as ENEMY.
        // A missing or unquoted second name leaves the field empty.
        (76, 1 | 2) | (77, 2 | 3) => {
            let actor_reg = (opcode == 77).then(|| args.integer(0)).transpose()?;
            let first = usize::from(actor_reg.is_some());
            let Some(primary) = args.quoted_name(opcode, first)? else {
                return Ok(None);
            };
            let primary = Box::from(primary);
            let secondary = if count == first + 2 {
                args.quoted_name(opcode, first + 1)?
                    .unwrap_or_default()
                    .into()
            } else {
                Box::default()
            };
            match actor_reg {
                Some(actor_reg) => ExtendedParameter::HumanChangeAnim {
                    actor_reg,
                    primary,
                    secondary,
                },
                None => ExtendedParameter::EnemyChangeAnim { primary, secondary },
            }
        }
        // mafia-re 2a0d9f5 game/mission/C_program.cpp:878-888,1695-1709.
        // Resolve register operands only when the command executes.
        (85 | 358 | 365 | 367 | 377, 1) => {
            return Ok(args.operand(0)?.map(ExtendedParameter::Operand));
        }
        (326, 2) => return presentation::decode_sound_volume(&mut args),
        (363, 2) => {
            let actor_reg = args.integer(0)?;
            let Some(level) = args.operand(1)? else {
                return Ok(None);
            };
            ExtendedParameter::CarSetActLevel { actor_reg, level }
        }
        // mafia-re 2a0d9f5 game/mission/C_program.cpp:1055-1080.
        (96, 2..=5) => {
            let actor_reg = args.integer(0)?;
            let Some(name) = args.quoted_name(opcode, 1)? else {
                return Ok(None);
            };
            ExtendedParameter::PersonPlayAnim {
                actor_reg,
                name: name.into(),
                result_reg: if count >= 3 { args.integer(2)? } else { -1 },
                simple: count >= 4 && args.token(3)?.eq_ignore_ascii_case(b"SIMPLE"),
                load_track: count < 5 || args.integer(4)? != 0,
            }
        }
        (101, 4) => {
            let label1 = args.token(2)?;
            let label2 = args.token(3)?;
            if label1.len() > 15 || label2.len() > 15 {
                return Ok(None);
            }
            ExtendedParameter::CompareOwner {
                value1: args.integer(0)?,
                value2: args.integer(1)?,
                name1: label1.into(),
                name2: label2.into(),
            }
        }
        // mafia-re 2a0d9f5 game/mission/C_program.cpp:1684-1694. Uppercase
        // the whole token in the working source, store just the first byte.
        (111 | 380, 1) => {
            let start = args.offset(0);
            let end = start + args.token(0)?.len();
            args.source[start..end].make_ascii_uppercase();
            ExtendedParameter::CarPermissionLetter(args.source[start])
        }
        (124 | 128 | 181, 2) => {
            let register = args.integer(0)?;
            let Some(bytes) = args.quoted_name(opcode, 1)? else {
                return Ok(None);
            };
            let mut name = [0u8; 64];
            name[..bytes.len()].copy_from_slice(bytes);
            let name_len = bytes.len() as u8;
            match opcode {
                124 => ExtendedParameter::ModelPlayAnim {
                    register,
                    name,
                    name_len,
                },
                128 => ExtendedParameter::HumanChangeModel {
                    register,
                    name,
                    name_len,
                },
                _ => ExtendedParameter::StreamCreate {
                    register,
                    name,
                    name_len,
                },
            }
        }
        (135, 0..=2) => ExtendedParameter::PoliceManagerOn {
            arrest_text: if count >= 1 {
                args.integer(0)?
            } else {
                980_000
            },
            unknown2: if count == 2 { args.integer(1)? } else { 0 },
        },
        (49 | 138 | 218, 2) => ExtendedParameter::FloatPair(args.float(0)?, args.float(1)?),
        (175, 3) => ExtendedParameter::GetPmState {
            actor_reg: args.integer(0)?,
            float_reg: args.integer(1)?,
            mask: 1u32 << args.integer(2)?.clamp(0, 12),
        },
        (308 | 310, 3) => {
            ExtendedParameter::TripleInt(args.integer(0)?, args.integer(1)?, args.integer(2)?)
        }
        (208, 2) => {
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:1640-1690.
            const WEATHER_PROPS: [&[u8]; 15] = [
                b"ON",
                b"SECTORS",
                b"DUMMIES",
                b"COLORH",
                b"COLORL",
                b"SPEED",
                b"LEN",
                b"WIDTH",
                b"MAX_DIST",
                b"MAX_HEIGHT",
                b"MAX_CNT",
                b"DIR_X",
                b"DIR_Y",
                b"DIR_Z",
                b"MODE",
            ];
            let prop_token = args.token(0)?;
            let Some(param) = WEATHER_PROPS
                .iter()
                .rposition(|name| prop_token.eq_ignore_ascii_case(name))
                .map(|idx| idx as i32)
            else {
                return Ok(None);
            };
            let is_float = matches!(param, 5 | 6 | 7 | 8 | 9 | 11 | 12 | 13);
            let raw_int = ascii_integer_prefix(args.token(1)?).unwrap_or(0);
            let Some(operand) = args.operand(1)? else {
                return Ok(None);
            };
            ExtendedParameter::WeatherSetParam {
                param,
                is_float,
                value_reg: operand.register,
                int_value: raw_int,
                float_value: operand.value,
            }
        }
        // mafia-re game/mission/C_program.cpp:1452-1462.
        (53, 3) => ExtendedParameter::CameraSetSwing {
            on: args.integer(0)?,
            swing: args.float(1)?,
            frame_reg: args.integer(2)?,
        },
        // mafia-re game/mission/C_program.cpp:1463-1472.
        (54 | 141, 3) => ExtendedParameter::IntIntFloat {
            value1: args.integer(0)?,
            value2: args.integer(1)?,
            value: args.float(2)?,
        },
        // mafia-re game/mission/C_program.cpp:1214-1231.
        // Raw third token must be <= 31 bytes (including quotes) and quoted.
        (342, 3) => {
            if args.token(2)?.len() > 31 {
                return Ok(None);
            }
            let actor_reg = args.integer(0)?;
            let event_id = args.integer(1)?;
            let Some(bytes) = args.quoted_name(opcode, 2)? else {
                return Ok(None);
            };
            let mut name = [0u8; 32];
            name[..bytes.len()].copy_from_slice(bytes);
            ExtendedParameter::SetNpcKillEvent {
                actor_reg,
                event_id,
                name,
                name_len: bytes.len() as u8,
            }
        }
        _ if supports_extended_opcode(opcode) => return Ok(None),
        _ => return Err(RuntimeError::UnsupportedParameters(opcode)),
    };
    Ok(Some(parameter))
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
/// Returns `true` iff `opcode` is dispatched by the live `C_program` /
/// `C_detector` / `C_entity` VM without returning
/// [`RuntimeError::UnsupportedCommand`] under a live session backend.
pub fn is_runtime_opcode_supported(opcode: u32, vtable: ProgramVtable) -> bool {
    match opcode {
        // Detector overrides (`C_detector::Process`).
        29 | 32 | 33 | 38 | 346 | 347 if vtable == ProgramVtable::Detector => true,
        // Entity-only control & officer arrest overrides (`C_entity::Process`).
        0x1024 | 0x1028 | 0x102d if vtable == ProgramVtable::Entity => true,
        // Entity-domain commands (`0x1000..=0x103f`).
        0x1000..=0x1009
        | 0x100b..=0x100e
        | 0x1012..=0x1023
        | 0x1025
        | 0x1026
        | 0x102a..=0x102c
        | 0x102e..=0x1031
        | 0x1034..=0x1038
        | 0x103a..=0x103f => true,
        // Base `C_program::Process` commands.
        0..=14
        | 16..=18
        | 20..=23
        | 26..=31
        | 34..=37
        | 39..=47
        | 49..=66
        | 68..=125
        | 128..=141
        | 143..=162
        | 164..=181
        | 183..=218
        | 219..=222
        | 224..=236
        | 238..=246
        | 249..=250
        | 256
        | 261..=263
        | 268
        | 271
        | 295..=300
        | 302..=304
        | 306..=326
        | 328
        | 330..=343
        | 345
        | 348..=355
        | 357..=358
        | 360
        | 363..=368
        | 370..=371
        | 376..=377
        | 379..=394 => true,
        _ => false,
    }
}

#[derive(Debug)]
pub struct ProgramRuntime {
    waiting_for_global: std::sync::Weak<()>,
    // Only a successful SetEvent on a verified live caller can redirect
    // the PC between dispatch of a session instruction and its return.
    session_event: Option<(SessionCommand, u32)>,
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
    Node(u16),
    Actor(ActorReferenceId),
    Frame(FrameReferenceId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptFilmCommand {
    SetMusic(i32),
    GetMusic { register: usize, index: i32 },
    SetPosition { handle: i32, position_ms: u32 },
    GetPosition { handle: i32, register: usize },
    Credits,
}

/// Compact setpiece, chapter, and mode script action tag carried by
/// [`RuntimeEffect::SetpieceOp`]. Keeps `size_of::<RuntimeEffect>() <= 80`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetpieceOpKind {
    /// `CMD_CAMERA_SETSWING` (`53`, `C_program.cpp:3848-3859`):
    /// `target` = `Frame(frm)` or `None`; `arg0` = `on` (0/1);
    /// `arg2_bits` = `(swing * 0.01f32).to_bits()`.
    CameraSetSwing,
    /// `CMD_AIRPLANE_START` (`54`, `C_program.cpp:3860-3872`):
    /// `target` = `Actor(plane)`; `arg0` = mode/path;
    /// `arg2_bits` = `(speed_kmh / 3.6f32).to_bits()` (m/s).
    AirplaneStart,
    /// `CMD_AIRPLANE_START2` (`55`, `C_program.cpp:5540-5547`):
    /// `target` = `Actor(plane)`.
    AirplaneStart2,
    /// `CMD_AIRPLANESHOWDAMAGE` (`341`, `C_program.cpp:7895-7902`):
    /// `target` = `Actor(plane)`; `arg0` = `show` (0/1).
    AirplaneShowDamage,
    /// `CMD_WAGON_SETEVENT` (`160`, `C_program.cpp:5548-5555`):
    /// `target` = `ActorPair(wagon, owner)` when the issuing program has an
    /// owner actor else `Actor(wagon)`; `arg0` = `event_id`.
    WagonSetEvent,
    /// `CMD_CAR_SETDOOROPEN` (`141`, `C_program.cpp:5337-5355`):
    /// `target` = `Actor(car)`; `arg0` = `seat` (`>= 0`);
    /// `arg2_bits` = `(open_percent * 0.01f32).clamp(0.0, 1.0).to_bits()`.
    CarSetDoorOpen,
    /// `CMD_CAR_SETSPECCOLL` (`162`, `C_program.cpp:5565-5590`):
    /// `target` = `Actor(car)`; `arg0` = `enable` (0/1).
    CarSetSpecColl,
    /// `CMD_SETMODELTOCAR` (`173`, `C_program.cpp:5679-5697`):
    /// `target` = `Frame(model_frame)`.
    SetModelToCar,
    /// `CMD_HUMAN_ENTERTOTRUCK` (`338`, `C_program.cpp:7859-7878`):
    /// `target` = `ActorPair(human, truck)`; `arg0` = `enter` (0/1).
    HumanEnterToTruck,
    /// `CMD_SETPLAYERWFALLEVENT` (`302`, `C_program.cpp:4993-5006`):
    /// `target` = `Actor(recipient)` to register or `None` to clear `(NULL, 0)`;
    /// `arg0` = `event_id` (`0` when clearing).
    SetPlayerWFallEvent,
    /// `CMD_BRIDGE_SHUTDOWN` (`316`, `C_program.cpp:7573-7580`):
    /// `target` = `Actor(bridge)`; `arg0` = `shut_down` (0/1).
    BridgeShutdown,
    /// `CMD_ACTOR_DELETE` (`220`, `C_program.cpp:6301-6308`):
    /// `target` = `Actor(temp_actor)`.
    ActorDelete,
    /// `CMD_CITYCACHING_TICK` (`328`, `C_program.cpp:7711-7718`):
    /// `target` = `None`.
    CityCachingTick,
    /// `CMD_TAXIDRIVER_ENABLE` (`368`, `C_program.cpp:8228-8234`):
    /// `target` = `None`; `arg0` = `enable` (0/1).
    TaxiDriverEnable,
    /// `CMD_M7_ZASTAVZKURVENEPOLISE` (`393`, `C_program.cpp:8642-8645`):
    /// `target` = `None`. Stops motorized police units (`ZastavMotorizovaneJednotky`).
    M7StopMotorizedPolice,
    /// `CMD_ENTITY_USE_RAILWAY` (`0x1015`, `jp_ai_entity.cpp:8454, 10590-10719`):
    /// `target` = `Actor(entity)`; `arg2_bits` = `radius_sq.to_bits()`
    /// where `radius_sq = (d * d) as f32`.
    EntityUseRailway,
    /// `CMD_ENTITY_EXIT_RAILWAY` (`0x101b`, `jp_ai_entity.cpp:8560, 10862-10921`):
    /// `target` = `Actor(entity)`.
    EntityExitRailway,
    /// `CMD_ENTITY_BOX_GOTO` (`0x101e`, `jp_ai_entity.cpp:8598, 10983-11016`):
    /// `target` = `Actor(entity)`; `arg0` = `box_group_id`;
    /// `arg2_bits` = `stop_dist.to_bits()` (defaults to `2.0f32` when omitted).
    EntityBoxGoto,
    /// `CMD_ENTITY_BOX_TAKE` (`0x101f`, `jp_ai_entity.cpp:8618, 11017-11035`):
    /// `target` = `Actor(entity)`; `arg0` = `box_group_id`.
    EntityBoxTake,
    /// `CMD_ENTITY_BOX_PUT` (`0x1020`, `jp_ai_entity.cpp:8631, 11036-11050`):
    /// `target` = `Actor(entity)`.
    EntityBoxPut,
    /// `CMD_HUMAN_LOOKTOFRAME` (`83`, `C_program.cpp:4251-4283`):
    /// - Look at frame (`arg1 == 1`): `target` = `ActorFrame(human, frame)`;
    ///   `arg0 == 1` calls `SetLookFrame(frame)`, `arg0 == 0` calls
    ///   `PoseSetPoseNormal(frame.world_pos)` (NO `+1.7` Y offset).
    /// - Clear (`arg1 == 0`, out-of-range `frame_reg`): `target` = `Actor(human)`,
    ///   calls `PoseNullRotate()`.
    HumanLookToFrame,
    /// `CMD_CAR_SETPROJECTOR` (`199`, `C_program.cpp:6019-6030`):
    /// `target` = `Actor(car)`; `arg0` = `x.to_bits() as i32`,
    /// `arg1` = `y.to_bits() as i32`, `arg2_bits` = `z.to_bits()`
    /// (`C_car::SetProjectorSize(VLIGHT_PROJECTOR_MAIN, [x, y, z])`).
    CarSetProjector,
    /// `CMD_HUMAN_THROWGRENADE` (`345`, `C_program.cpp:7986-8012`):
    /// `target` = `Actor(human)`; `arg0` = `clamped_angle_deg.to_bits() as i32`
    /// (already clamped with exact PC quirk `< -45.0 => 45.0`, `> 80.0 => 80.0`);
    /// `arg2_bits` = `speed.to_bits()`.
    HumanThrowGrenade,
    /// `CMD_NPC_SHUTUP` (`379`, `C_program.cpp:8373-8376`):
    /// `target` = `None`; `arg0` = `valid_scream` (`1` when script arg `== 0`,
    /// `0` when script arg `!= 0`, matching `SetGlobalValidScream(val == 0)` /
    /// `TrafficGameFlags::set_valid_scream(arg0 != 0)`);
    /// `arg1` = `shut_up` (`1` when script arg `!= 0`, `0` when `== 0`).
    NpcShutUp,
    /// `CMD_HUMAN_SHUTUP` (`383`, `C_program.cpp:8418-8427`):
    /// `target` = `Actor(human)`; `arg0` = `shut_up` (`0/1`, `C_human::SetShutUp`).
    HumanShutUp,
    /// `CMD_ENTITY_ACTION_SIDELOOK` (`0x1017`, `jp_ai_entity.cpp:10747-10776`):
    /// `target` = `ActorPair(entity, target_actor)`; `arg0` = `duration_ms`.
    EntitySideLook,
    /// `CMD_ENTITY_ACTION_BACKLOOK` (`0x1018`, `jp_ai_entity.cpp:10777-10808`):
    /// `target` = `Actor(entity)`; `arg0` = `2000` (`AIACTION_HOSTILECOVERAGE` duration ms).
    EntityBackLook,
    /// `CMD_ENTITY_GROUP_DEL` (`0x102c`, `jp_ai_entity.cpp:11289-11309`):
    /// `target` = `Actor(member_entity)`; `arg0` = `group_id as i32`,
    /// `arg2_bits` = `group_id` (`u32`).
    EntityGroupDel,
    /// `CMD_ENTITY_NAROHYSEVYSER` (`0x1038`, `jp_ai_entity.cpp:11620-11628`):
    /// `target` = `Actor(entity)`; zeroes `fight_modes.modes[FIGHTMODE_CORNER].weight`.
    EnemyIgnoreCorners,
}

/// Typed actor/frame reference payload for [`RuntimeEffect::SetpieceOp`],
/// preserving live [`ActorReferenceId`] and [`FrameReferenceId`] incarnations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetpieceTarget {
    None,
    Actor(ActorReferenceId),
    Frame(FrameReferenceId),
    ActorPair(ActorReferenceId, ActorReferenceId),
    ActorFrame(ActorReferenceId, FrameReferenceId),
}

/// Value payload for [`RuntimeEffect::RemoteRegisterWrite`]
/// (`SET_REMOTE_FLOAT` 230, `SET_REMOTE_FRAME` 231, `SET_REMOTE_ACTOR` 232).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteRegisterValue {
    Float(u32),
    Frame(Option<FrameReferenceId>),
    Actor(Option<ActorReferenceId>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeEffect {
    Film(ScriptFilmCommand),
    SceneObject(ScriptObjectCommand),
    Presentation(ScriptPresentationCommand),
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
    /// Host notification after a VM change to the live human's inventory.
    /// Only the current player owns the HUD and keyboard shortcuts.
    InventoryWritten(ActorReferenceId),
    /// Read-only diagnostic after HUMAN_SET8SLOT has changed the live owner.
    HumanSet8Slot {
        human: u32,
        enabled: bool,
    },
    /// GETMISSIONNUMBER (84) (`C_program.cpp:4153-4160`): writes
    /// `act_mission->GetMissionNumber()` into `float_register`.
    GetMissionNumber(usize),
    /// FRM_SETPOS (250) (mafia-re 2a0d9f5 game/mission/C_program.cpp:6690-6712): updates the resolved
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
    /// Session backends collect the active scene's lights at dispatch.
    /// Recording backends keep the operandless request.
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
    /// minute, second and interval words.
    TimerOn(u32, u32, u32, u32),
    RegisterEvent(GameScriptEvent, Option<ActorReferenceId>, i32),
    MissionStack(ScriptStackCommand),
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
    /// silently through the backend (native null guard). The session
    /// starts a live show and the audio bridge consumes its next block.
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
    /// Mission end (`ENDOFMISSION` 37, `C_program.cpp:4927-4972`).
    EndOfMission {
        status: i32,
        text_id: i32,
        sound_name: [u8; 64],
        sound_name_len: u8,
    },
    /// Mission transition (`CHANGE_MISSION` 52, `C_program.cpp:3791-3835`).
    /// The two byte strings remain borrowed from the current instruction.
    ChangeMission {
        owner: Option<ActorReferenceId>,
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
    /// An in-range empty frame still enables the compass with no destination.
    SetCompass {
        enabled: bool,
        target: Option<FrameReferenceId>,
    },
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
    /// A resolved script order for the live C_entity action manager.
    EntityAction {
        actor: ActorReferenceId,
        action: ScriptEntityAction,
    },
    /// Entity waypoint move (`ENEMY_MOVE` 0x1000, `jp_ai_entity.cpp:9848`).
    EntityMove {
        actor: ActorReferenceId,
        node_id: i32,
        run: bool,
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
    /// Weather system reset (`WEATHER_RESET` 207, `C_program.cpp:6064`).
    WeatherReset,
    /// Weather system parameter write (`WEATHER_SETPARAM` 208, `C_program.cpp:6068`).
    WeatherSetParam {
        param: i32,
        value_bits: u32,
    },
    /// Car invulnerability toggle (`CAR_UNBREAKABLE` 348, `C_program.cpp:8013`).
    CarUnbreakable {
        car: ActorReferenceId,
        unbreakable: bool,
    },
    /// Car full repair (`CAR_REPAIR` 376, `C_program.cpp:8342`).
    CarRepair {
        car: ActorReferenceId,
    },
    /// Entity door entry intent (`ENEMY_ENTER_DOOR` 0x1013, `jp_ai_entity.cpp:10402`).
    EntityEnterDoor {
        actor: ActorReferenceId,
        door: Option<ActorReferenceId>,
        close: bool,
    },
    /// Entity move-to-frame job (`ENEMY_MOVE_TO_FRAME` 0x101c, `jp_ai_entity.cpp:10922`).
    EntityMoveToFrame {
        actor: ActorReferenceId,
        frame: Option<FrameReferenceId>,
        distance_bits: u32,
        run: bool,
    },
    /// Entity run-closer-to job (`ENEMY_ACTION_RUNCLOSERTO` 0x1019, `jp_ai_entity.cpp:10812`).
    EntityRunCloserTo {
        actor: ActorReferenceId,
        target: Option<ActorReferenceId>,
        min_dist_bits: u32,
        max_dist_bits: u32,
    },
    /// Entity step-away job (`ENEMY_ACTION_STEPAWAY` 0x1021, `jp_ai_entity.cpp:11051`).
    EntityStepAway {
        actor: ActorReferenceId,
        target: Option<ActorReferenceId>,
    },
    /// Entity strafe job (`ENEMY_ACTION_STRAFE` 0x1022, `jp_ai_entity.cpp:11085`).
    EntityStrafe {
        actor: ActorReferenceId,
        time_bits: u32,
        flags: u32,
    },
    /// Entity jump job (`ENEMY_ACTION_JUMP` 0x1023, `jp_ai_entity.cpp:11111`).
    EntityJump {
        actor: ActorReferenceId,
        flags: u32,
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
    /// Vehicle commands run synchronously, including in global subroutines.
    Vehicle(ScriptVehicleCommand),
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
    /// Standalone PlayLogo call, separate from the optional recorder movie.
    PlayAviIntro,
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
    /// Lightmap level switch on a lit visual or sector (`SETLMLEVEL` 31,
    /// `C_program.cpp:3600-3617`).
    SetLmLevel {
        frame: FrameReferenceId,
        level: i32,
    },
    /// Disable all collisions bound to a frame (`DISABLECOLLS` 104,
    /// `C_program.cpp:4675-4687`).
    DisableColls {
        frame: FrameReferenceId,
    },
    /// Remove a companion wingman HUD indicator (`WINGMAN_DELINDICATOR` 123,
    /// `C_program.cpp:5072-5097`).
    WingmanDelIndicator {
        actor: ActorReferenceId,
        slot: i32,
    },
    /// Swap a human actor's model / disguise (`HUMAN_CHANGEMODEL` 128,
    /// `C_program.cpp:5164-5172`). Full 63-byte name is also available via
    /// [`RuntimeView::human_change_model_name`].
    HumanChangeModel {
        actor: ActorReferenceId,
        name: [u8; 48],
        name_len: u8,
    },
    /// Queue a human actor onto the game's deferred death list (`HUMAN_DEATH`
    /// 131, `C_program.cpp:5187-5195`, `C_game::DeathActorAdd`).
    HumanDeath {
        actor: ActorReferenceId,
    },
    /// Reset a car's linear speed in m/s (`CAR_SETSPEED` 148,
    /// `C_program.cpp:6178-6195`; script km/h divided by `3.6`).
    CarSetSpeed {
        car: ActorReferenceId,
        speed_mps_bits: u32,
    },
    /// Force a human out of their car at `frame` (`HUMAN_FROMCAR` 170,
    /// `C_program.cpp:5647-5670`).
    HumanFromCar {
        human: ActorReferenceId,
        frame: FrameReferenceId,
    },
    /// Query active police pursuer count (`GET_PM_NUMPREDATORS` 178,
    /// `C_program.cpp:6212-6227`, `C_shvestky::PocetNasranych`).
    GetPoliceNumPredators {
        human: u32,
        float_register: usize,
    },
    /// Set shootable fuel-tank hit count on a car (`SETTANKHITCOUNT` 191,
    /// `C_program.cpp:5852-5859`).
    SetTankHitCount {
        car: ActorReferenceId,
        count: i32,
    },
    /// Remove a temporary dynamic physical object by frame
    /// (`DESTROY_PHYSICALOBJECT` 206, `C_program.cpp:7480-7497`).
    DestroyPhysicalObject {
        frame: FrameReferenceId,
    },
    /// Stop active speech/dialogue on a human (`HUMAN_STOPTALK` 224,
    /// `C_program.cpp:6374-6384`, `C_game::DeathHumanTalk`).
    HumanStopTalk {
        actor: ActorReferenceId,
    },
    /// Toggle player car-damage HUD bar (`CARDAMAGEVISIBLE` 235,
    /// `C_program.cpp:6542-6556`).
    CarDamageVisible(bool),
    /// Disband an AI squad group (`GROUP_DISBAND` 385,
    /// `C_program.cpp:8430-8503`).
    GroupDisband {
        group_id: u32,
    },
    /// Fleeing-driver chase order (`ENEMY_CAR_ESCAPE` 0x100d,
    /// `jp_ai_entity.cpp:8213-8263, 10213-10259`).
    EntityCarEscape {
        actor: ActorReferenceId,
        car: ActorReferenceId,
        target: ActorReferenceId,
        destination: FrameReferenceId,
        stop: bool,
        speed_bits: u32,
        dist_bits: u32,
        factor_bits: u32,
    },
    /// Direct AI state transition (`ENTITY_SETSTATE` 0x1025,
    /// `jp_ai_entity.cpp:8704-8758, 11148-11155`).
    EntitySetState {
        actor: ActorReferenceId,
        state: u32,
        substate: u32,
        time_bits: u32,
    },
    /// Block a web-path checkpoint node and incoming connections
    /// (`ENTITY_BLOCK_CHECKPOINT` 0x1030, `jp_ai_entity.cpp:8940-8952, 11350-11367`).
    EntityBlockCheckpoint {
        actor: ActorReferenceId,
        node_id: u16,
    },
    /// Register a car with an AI squad group (`ENEMY_GROUP_ADDCAR` 0x1036,
    /// `jp_ai_entity.cpp:9055-9076, 11583-11600`).
    EntityGroupAddCar {
        actor: ActorReferenceId,
        group_id: u32,
        car: ActorReferenceId,
        factor_bits: u32,
    },
    /// Alert an entity and its AI squad group that `target` is attacking
    /// (`ENEMY_GROUP_CHCIPNI_HAJZLE` 0x1037, `jp_ai_entity.cpp:9077-9090, 11601-11619`).
    EntityGroupChcipniHajzle {
        actor: ActorReferenceId,
        group_id: u32,
        target: ActorReferenceId,
    },
    /// Grouped setpiece, chapter, and mode script action (M62-A).
    SetpieceOp {
        op: SetpieceOpKind,
        target: SetpieceTarget,
        arg0: i32,
        arg1: i32,
        arg2_bits: u32,
    },
    /// Register an NPC kill event listener (`CMD_SETNPCKILLEVENT` 342,
    /// `C_program.cpp:1214-1231, 7903-7915`). `name[..name_len]` holds the
    /// unquoted ASCII pattern (raw token <= 31 bytes, zero truncation).
    SetNpcKillEvent {
        actor: ActorReferenceId,
        event_id: i32,
        name: [u8; 32],
        name_len: u8,
    },
    /// Cross-script register write (`SET_REMOTE_FLOAT` 230,
    /// `SET_REMOTE_FRAME` 231, `SET_REMOTE_ACTOR` 232; `C_program.cpp:6457-6517`).
    RemoteRegisterWrite {
        target: ActorReferenceId,
        remote_reg: i32,
        value: RemoteRegisterValue,
    },
    /// Apply an external physics impulse to a `C_box_new` (`ACTOR_BOX_NEW` = 35)
    /// (`CMD_PHOBJ_IMPULS` 349, `C_program.cpp:8021-8034`).
    /// `point_bits` = application point (`flt[p1..p1+3]`, 2nd arg to `ExternalImpuls`);
    /// `impulse_bits` = impulse vector (`flt[p2..p2+3]`, 1st arg to `ExternalImpuls`).
    PhObjImpuls {
        actor: ActorReferenceId,
        point_bits: [u32; 3],
        impulse_bits: [u32; 3],
    },
}
/// Required external allocation boundary, borrowing actual fields at the call.
/// The runtime itself owns actual Rust allocations and performs release only
/// after callback success. No native allocator-pointer/layout equivalence.
/// This restricted backend cannot retire an instruction during its own borrow.
pub struct RuntimeView<'a> {
    source: Option<InstructionSource<'a>>,
    /// Borrowed for the duration of a command only. Named operands stay in
    /// their compiled instruction even for effects carrying two full names.
    parameter: Option<&'a InstructionParameter>,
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
#[derive(Clone, Copy)]
struct InstructionSource<'a> {
    name: Option<&'a [u8]>,
    owner: Option<ActorReferenceId>,
    opcode: u32,
}

fn describe_instruction(name: &str, pc: u32, opcode: u32) -> String {
    use crate::program_instructions::{ENTITY_INSTRUCTION_KEYWORDS, INSTRUCTION_KEYWORDS};
    let keyword = INSTRUCTION_KEYWORDS
        .iter()
        .chain(&ENTITY_INSTRUCTION_KEYWORDS)
        .find(|word| word.id as u32 == opcode)
        .map_or("<unknown>", |word| word.name.trim_end());
    format!("program {name:?} {keyword} (pc={pc}, opcode={opcode})")
}

impl RuntimeFields {
    fn view(&mut self) -> RuntimeView<'_> {
        RuntimeView {
            source: None,
            parameter: None,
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
/// The race loop suspends the issuing instruction until the live race has
/// returned. Only the original program may write the saved result register.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MissionRacePoll {
    Waiting,
    Finished,
    Write { register: u32, result: u32 },
}

pub trait RuntimeBackend {
    fn poll_mission_race(
        &mut self,
        _owner: Option<ActorReferenceId>,
        _pc: u32,
        _register: Option<u32>,
    ) -> Result<MissionRacePoll, RuntimeError> {
        Err(RuntimeError::Domain("mission race owner unavailable"))
    }

    /// Resolve the game player at dispatch for holstering and the implicit
    /// garage target. A missing game binding differs from an empty player slot.
    fn script_player(&self) -> Result<Option<ActorReferenceId>, RuntimeError> {
        Err(RuntimeError::Domain("script player owner unavailable"))
    }

    /// A displaced item is still owned by the actor until the mission
    /// consumes this command's suffix of the pending list.
    fn drop_script_items(
        &mut self,
        _human: ActorReferenceId,
        _first: usize,
    ) -> Result<(), RuntimeError> {
        Err(RuntimeError::Domain("script weapon drop owner unavailable"))
    }

    fn script_player_controls(&mut self, locked: bool) -> Result<(), RuntimeError> {
        self.lookup_world()
            .and_then(|world| world.set_player_controls_locked(locked))
            .map_err(RuntimeError::Lookup)
    }

    fn script_frame_set_on(
        &mut self,
        frame: FrameReferenceId,
        on: bool,
    ) -> Result<(), RuntimeError> {
        self.lookup_world()
            .and_then(|world| world.set_frame_on(frame, on))
            .map(|_| ())
            .map_err(RuntimeError::Lookup)
    }

    /// Detached lookup backends own the core switch. Live sessions also
    /// supply the camera, frame placements, projectors and shadow lists.
    fn execute_frame_set_on(
        &mut self,
        world: &mut dyn RuntimeLookupWorld,
        frame: FrameReferenceId,
        on: bool,
    ) -> Result<(), RuntimeError> {
        world
            .set_frame_on(frame, on)
            .map(|_| ())
            .map_err(RuntimeError::Lookup)
    }

    fn script_indicators_mut(&mut self) -> Option<&mut crate::indicators::IndicatorsState> {
        None
    }

    fn interrupt_player_theft(
        &mut self,
        _player: ActorReferenceId,
        _human: &mut crate::human_actor::HumanState,
        _arena: &mut crate::model_loading::ModelArena,
    ) -> Result<(), String> {
        Err("player theft session unavailable".into())
    }

    fn script_garage(
        &mut self,
        _command: ScriptGarageCommand,
    ) -> Result<ScriptGarageResult, RuntimeError> {
        Err(RuntimeError::Domain("garage script owner unavailable"))
    }

    fn script_gun_shop(
        &mut self,
        _call: &ScriptGunShopCall,
    ) -> Result<GunShopStatus, RuntimeError> {
        Err(RuntimeError::Domain("gun shop script owner unavailable"))
    }

    /// Hold CHANGE_MISSION at its current instruction while the game's
    /// player-caught latch is set. Backends without a player cannot be caught.
    fn mission_change_blocked(&self) -> bool {
        false
    }

    /// Only the gameplay dispatcher can return the leased program to its
    /// actor and lend the whole session to a potentially reentrant death.
    fn supports_scripted_death(&self) -> bool {
        false
    }

    fn supports_difference_loading(&self) -> bool {
        false
    }

    /// Session effects borrow the live world before NextCommand. Detached
    /// consumers retain the ordinary recorder effect queue.
    fn supports_recording_session(&self) -> bool {
        false
    }

    /// Only the live session can release the world and synchronously run
    /// the victims' scripts. Record-only backends still observe Vehicle.
    fn supports_car_explosion_session(&self) -> bool {
        false
    }

    fn execute_recording(
        &mut self,
        _world: ScriptObjectWorld<'_>,
        _fields: RuntimeView<'_>,
        _command: RuntimeEffect,
    ) -> Result<(), String> {
        Err("script recording owner unavailable".into())
    }

    fn execute_mission_stack(
        &mut self,
        _world: &mut crate::actor_world::ActorWorld,
        _fields: RuntimeView<'_>,
        _command: ScriptStackCommand,
    ) -> Result<(), String> {
        Err("mission stack owner unavailable".into())
    }

    fn execute_mission_change(
        &mut self,
        _world: &mut crate::actor_world::ActorWorld,
        _arena: &mut crate::model_loading::ModelArena,
        _owner: Option<ActorReferenceId>,
        _mission: &[u8],
        _entry: &[u8],
        _speed: f32,
    ) -> Result<(), String> {
        Err("mission transition owners unavailable".into())
    }

    fn script_control(&mut self, _command: ScriptControl<'_>) -> Result<(), RuntimeError> {
        Err(RuntimeError::Domain("script control world unavailable"))
    }

    fn script_officer_arrest(
        &mut self,
        _officer: ActorReferenceId,
        _active: ScriptEventProgram<'_>,
    ) -> Result<(), RuntimeError> {
        Err(RuntimeError::Domain("officer arrest world unavailable"))
    }

    fn execute_officer_arrest(
        &mut self,
        _world: &mut crate::actor_world::ActorWorld,
        _arena: &mut crate::model_loading::ModelArena,
        _officer: ActorReferenceId,
        _active: ScriptEventProgram<'_>,
    ) -> Result<(), String> {
        Err("officer arrest owners unavailable".into())
    }

    fn execute_script_control(
        &mut self,
        _world: &mut crate::actor_world::ActorWorld,
        _arena: &mut crate::model_loading::ModelArena,
        _command: ScriptControl<'_>,
    ) -> Result<(), String> {
        Err("script control owners unavailable".into())
    }

    fn script_drive(
        &mut self,
        _owner: ActorReferenceId,
        _car: ActorReferenceId,
        _order: ScriptDriveOrder,
    ) -> Result<ScriptDriveStatus, RuntimeError> {
        Err(RuntimeError::Domain("script drive world unavailable"))
    }

    fn execute_script_drive(
        &mut self,
        _world: &mut crate::actor_world::ActorWorld,
        _arena: &mut crate::model_loading::ModelArena,
        _owner: ActorReferenceId,
        _car: ActorReferenceId,
        _order: ScriptDriveOrder,
    ) -> Result<ScriptDriveStatus, String> {
        Err("script chase manager unavailable".into())
    }

    fn script_human_action(
        &mut self,
        _actor: ActorReferenceId,
        _action: ScriptHumanAction<'_>,
    ) -> Result<(), RuntimeError> {
        Err(RuntimeError::Domain("script human world unavailable"))
    }

    fn execute_human_action(
        &mut self,
        _world: &mut crate::actor_world::ActorWorld,
        _arena: &mut crate::model_loading::ModelArena,
        _actor: ActorReferenceId,
        _action: ScriptHumanAction<'_>,
    ) -> Result<(), String> {
        Err("script human action session unavailable".into())
    }

    fn script_move_in_progress(&mut self, _actor: ActorReferenceId) -> Result<bool, RuntimeError> {
        Err(RuntimeError::Domain("script movement world unavailable"))
    }

    fn script_car_use(
        &mut self,
        _actor: ActorReferenceId,
        _pc: u32,
        _request: ScriptCarUse,
    ) -> Result<ScriptCarStep, RuntimeError> {
        Err(RuntimeError::Domain("USECAR world unavailable"))
    }

    fn check_script_car_use(
        &mut self,
        _world: &mut crate::actor_world::ActorWorld,
        _arena: &mut crate::model_loading::ModelArena,
        _actor: ActorReferenceId,
        _pc: u32,
        _request: ScriptCarUse,
    ) -> Result<ScriptCarStep, String> {
        Err("USECAR session unavailable".into())
    }

    fn poll_event_job(
        &mut self,
        _actor: ActorReferenceId,
        _pc: u32,
    ) -> Result<ScriptJobPoll, RuntimeError> {
        Err(RuntimeError::Domain("script event job owner unavailable"))
    }

    fn script_human_seat_index(
        &mut self,
        _actor: ActorReferenceId,
    ) -> Result<Option<i32>, RuntimeError> {
        Err(RuntimeError::Domain("script human seat owner unavailable"))
    }

    fn script_door_state(&mut self, _actor: ActorReferenceId) -> Result<Option<u32>, RuntimeError> {
        Err(RuntimeError::Domain("script door state owner unavailable"))
    }

    fn script_car_seat_count(
        &mut self,
        _actor: ActorReferenceId,
    ) -> Result<Option<usize>, RuntimeError> {
        Err(RuntimeError::Domain(
            "script car seat count owner unavailable",
        ))
    }

    fn execute_entity_action(
        &mut self,
        _world: &mut crate::actor_world::ActorWorld,
        _arena: &mut crate::model_loading::ModelArena,
        _actor: ActorReferenceId,
        _pc: u32,
        _action: ScriptEntityAction,
    ) -> Result<(), String> {
        Err("script entity action session unavailable".into())
    }

    fn script_box_command(&mut self, _command: ScriptBoxCommand<'_>) -> Result<(), RuntimeError> {
        Err(RuntimeError::Domain("script box world unavailable"))
    }

    fn execute_box_command(
        &mut self,
        _world: ScriptObjectWorld<'_>,
        _command: ScriptBoxCommand<'_>,
    ) -> Result<(), String> {
        Err("script box placement session unavailable".into())
    }

    fn execute_scene_object(
        &mut self,
        _world: ScriptObjectWorld<'_>,
        _command: ScriptObjectCommand,
        _registers: Option<ProgramActorRegisters<'_>>,
    ) -> Result<(), String> {
        Err("script scene object session unavailable".into())
    }

    /// A session needs the live actor and frame owners at the command.
    /// Record-only backends still observe the original scalar effect.
    fn execute_traffic_visibility(
        &mut self,
        _world: &mut dyn RuntimeLookupWorld,
        visible: bool,
        fields: RuntimeView<'_>,
        published: Option<&ScalarParameter>,
    ) -> Result<(), String> {
        self.effect(
            fields,
            RuntimeEffect::SetCityTrafficVisible(visible),
            published,
        )
    }

    /// Recording backends retain the ordinary effect. Session backends
    /// borrow the scene at this instruction, after any earlier callbacks.
    fn execute_light_cache(
        &mut self,
        _world: &mut dyn RuntimeLookupWorld,
        fields: RuntimeView<'_>,
        published: Option<&ScalarParameter>,
    ) -> Result<(), String> {
        self.effect(fields, RuntimeEffect::UseLightCache, published)
    }

    fn execute_presentation(
        &mut self,
        _world: ScriptPresentationWorld<'_>,
        _fields: RuntimeView<'_>,
        _command: ScriptPresentationCommand,
    ) -> Result<(), String> {
        Err("script presentation session unavailable".into())
    }

    /// The lookup adapter lends the live mission actors and arena for this
    /// instruction. The backend supplies the session's remaining owners.
    fn execute_vehicle(
        &mut self,
        _world: &mut crate::actor_world::ActorWorld,
        _arena: &mut crate::model_loading::ModelArena,
        _command: ScriptVehicleCommand,
    ) -> Result<(), String> {
        Err("script vehicle session unavailable".into())
    }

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
    /// Read before the frame bank, including when a low setting suppresses
    /// the command. Allocation-only backends need not install mission options.
    fn particles_option(&self) -> Option<i32> {
        None
    }
    fn set_traffic_sector_sound(&mut self, _name: &[u8]) -> Result<(), RuntimeError> {
        Err(RuntimeError::Domain(
            "traffic sector sound owner unavailable",
        ))
    }
    /// `CMD_FINDNEARACTOR` (`116`, `C_program.cpp:4895-4924`).
    fn script_find_near_actor(
        &mut self,
        _source: ActorReferenceId,
        _actor_type: i32,
        _exclude: Option<ActorReferenceId>,
    ) -> Result<Option<ActorReferenceId>, RuntimeError> {
        Ok(None)
    }
    /// `CMD_FRM_GETPOS` (`249`, `C_program.cpp:6674-6689`).
    fn script_frame_local_pos(
        &mut self,
        _frame: FrameReferenceId,
    ) -> Result<[f32; 3], RuntimeError> {
        Ok([0.0; 3])
    }
    /// `CMD_FRM_GETWORLDPOS` (`256`, `C_program.cpp:7324-7334`).
    fn script_frame_world_pos(
        &mut self,
        frame: FrameReferenceId,
    ) -> Result<[f32; 3], RuntimeError> {
        match self.lookup_world() {
            Ok(world) => match world.frame_world_position(frame) {
                Ok(pos) => Ok(pos),
                Err(crate::script_lookup::LookupError::UnsupportedWorldBackend) => Ok([0.0; 3]),
                Err(error) => Err(RuntimeError::Lookup(error)),
            },
            Err(crate::script_lookup::LookupError::UnsupportedWorldBackend) => Ok([0.0; 3]),
            Err(error) => Err(RuntimeError::Lookup(error)),
        }
    }
    /// `CMD_ISPOINTINAREA` (`323`, `C_program.cpp:7637-7655`). Returns `None`
    /// when `frame` is not `FrameKind::Area` (leaving the destination float
    /// register untouched), or `Some(inside)` after testing.
    fn script_is_point_in_area(
        &mut self,
        _frame: FrameReferenceId,
        _point: [f32; 3],
    ) -> Result<Option<bool>, RuntimeError> {
        Ok(None)
    }
    /// `CMD_GETACTIVECAMERA` (`324`, `C_program.cpp:7598-7605`).
    fn script_active_camera(&mut self) -> Result<Option<FrameReferenceId>, RuntimeError> {
        Ok(None)
    }
    /// `CMD_ENTITY_GETSTATE` (`0x101d`, `jp_ai_entity.cpp:10957-10982`).
    /// Defaults to querying `lookup_world().entity_ai_state(actor)` or `0`.
    fn enemy_state(&mut self, actor: ActorReferenceId) -> Result<u32, RuntimeError> {
        match self.lookup_world() {
            Ok(world) => Ok(world.entity_ai_state(actor).ok().flatten().unwrap_or(0)),
            Err(_) => Ok(0),
        }
    }
    /// `CMD_ENTITY_WATCH` (`0x1035`, `jp_ai_entity.cpp:11411-11581`).
    /// Defaults to `Ok(false)` for mock backends; wired via `RuntimeLookupWorld`
    /// in live gameplay.
    fn enemy_can_see(
        &mut self,
        _observer: ActorReferenceId,
        _target: ActorReferenceId,
        _max_dist: f32,
        _fov_cos: f32,
    ) -> Result<bool, RuntimeError> {
        Ok(false)
    }
    /// `CMD_FRM_ISON` (`16`, `C_program.cpp:8602-8612`).
    fn script_frame_is_on(&mut self, _frame: FrameReferenceId) -> Result<bool, RuntimeError> {
        Ok(false)
    }
    /// `CMD_AIRPLANE_ISDESTROYED` (`145`, `C_program.cpp:5383-5390`).
    /// Returns `Some(destroyed)` when `actor` is `ACTOR_AIRPLANE`, or `None`
    /// to preserve the destination float register.
    fn script_airplane_is_destroyed(
        &mut self,
        _actor: ActorReferenceId,
    ) -> Result<Option<bool>, RuntimeError> {
        Ok(None)
    }
    /// `CMD_WAGON_GETLASTNODE` (`161`, `C_program.cpp:5556-5564`).
    /// Returns `Some(last_node)` when `actor` is `ACTOR_WAGON`, or `None`
    /// to preserve the destination float register.
    fn script_wagon_last_node(
        &mut self,
        _actor: ActorReferenceId,
    ) -> Result<Option<i32>, RuntimeError> {
        Ok(None)
    }
    /// `CMD_CAR_INWATER` (`203`, `C_program.cpp:6010-6018`).
    /// Returns `Some(in_water)` when `actor` is `ACTOR_CAR`, or `None`
    /// to preserve the destination float register.
    fn script_car_in_water(
        &mut self,
        _actor: ActorReferenceId,
    ) -> Result<Option<bool>, RuntimeError> {
        Ok(None)
    }
    /// `CMD_ACTOR_DUPLICATE` (`219`, `C_program.cpp:6246-6300`).
    /// Duplicates a model actor (with `"D"` suffix) into a temporary actor
    /// (`ACTOR_ACTOR` when `plain_actor`, else the source actor's type).
    fn script_actor_duplicate(
        &mut self,
        _source: ActorReferenceId,
        _plain_actor: bool,
    ) -> Result<Option<ActorReferenceId>, RuntimeError> {
        Ok(None)
    }
    /// `CMD_HUMAN_HAVEBOX` (`222`, `C_program.cpp:6335-6359`).
    /// Returns `None` for non-humans (preserving float registers), `Some(None)`
    /// for a human carrying no box, or `Some(Some(box_index))` when carrying.
    fn script_human_have_box(
        &mut self,
        _actor: ActorReferenceId,
    ) -> Result<Option<Option<i32>>, RuntimeError> {
        Ok(None)
    }
    /// `CMD_CTRL_READ` (`297`, `pressed = false`) and `CMD_CTRL_READEX` (`298`,
    /// `pressed = true`, `CONTROLS_PRESSED`) (`C_program.cpp:7379-7406`).
    fn script_ctrl_read(&mut self, _control_id: i32, _pressed: bool) -> Result<f32, RuntimeError> {
        Ok(0.0)
    }
    /// `CMD_FRAMEISTELEPHONE` (`314`, `C_program.cpp:7556-7563`).
    fn script_frame_is_telephone(
        &mut self,
        _frame: FrameReferenceId,
    ) -> Result<bool, RuntimeError> {
        Ok(false)
    }
    /// `CMD_PUMPER_CANWORK` (`384`, `C_program.cpp:8504-8511`, `C_pumper::ScriptCanPump`):
    /// returns `1` (can pump), `0` (in panic), or `-1` (no pumper with `pumper_id`).
    fn script_pumper_can_work(&mut self, _pumper_id: u32) -> Result<i32, RuntimeError> {
        Ok(-1)
    }
    /// `CMD_POCZKURVENYCHBEDENCAR` (`390`, `C_program.cpp:8552-8564`).
    /// Returns `Some(count)` when `car` is `ACTOR_CAR`, or `None` to preserve
    /// the destination float register.
    fn script_car_box_count(
        &mut self,
        _car: ActorReferenceId,
        _group_id: i32,
    ) -> Result<Option<i32>, RuntimeError> {
        Ok(None)
    }
    /// `CMD_HUMAN_GETACTANIMID` (`391`, `C_program.cpp:8580-8593`).
    /// Returns `Some(anim_id)` for `ACTOR_PLAYER | ACTOR_ENTITY`, or `None` to
    /// preserve the destination float register.
    fn script_human_act_anim_id(
        &mut self,
        _actor: ActorReferenceId,
    ) -> Result<Option<i32>, RuntimeError> {
        Ok(None)
    }
    /// `CMD_ISVALIDTAXIPASSENGER` (`394`, `C_program.cpp:8646-8653`).
    fn script_is_valid_taxi_passenger(&mut self) -> Result<bool, RuntimeError> {
        Ok(false)
    }
    /// `CMD_SOUND_GETVOLUME` (`325`, `C_program.cpp:7656-7664`): returns
    /// `Some(volume)` when `frame` is a live `FRAME_SOUND`, or `None` to leave
    /// the destination float register untouched.
    fn script_sound_volume(
        &mut self,
        _frame: FrameReferenceId,
    ) -> Result<Option<f32>, RuntimeError> {
        Ok(None)
    }
    /// `CMD_GETCARLINENUMFROMTABLE` (`381`, `C_program.cpp:8386-8398`): returns
    /// `Some(idx)` when `car` is `ACTOR_CAR`, or `None` to leave the destination
    /// float register untouched.
    fn script_car_table_line(
        &mut self,
        _car: ActorReferenceId,
    ) -> Result<Option<u32>, RuntimeError> {
        Ok(None)
    }
    /// `CMD_ENEMY_GETHOSTILESTATE` (`382`, `C_program.cpp:8400-8417`): returns
    /// `Some(true)` when `actor` is `ACTOR_ENTITY` whose base job is
    /// `AIACTION_NORMALFIGHT` in `NORMALFIGHT_STATE_WATCH`, `Some(false)` for
    /// any other `ACTOR_ENTITY`, or `None` for non-entities.
    fn script_enemy_hostile_state(
        &mut self,
        _actor: ActorReferenceId,
    ) -> Result<Option<bool>, RuntimeError> {
        Ok(None)
    }
    fn freeride_traffic_setup(&mut self) -> Result<(), RuntimeError> {
        Err(RuntimeError::Domain(
            "freeride traffic setup owner unavailable",
        ))
    }
    /// The current AIManager police board is separate from the traffic
    /// speed limits managed by POLICEMANAGER_SETSPEED.
    fn ai_police_mut(&mut self) -> Option<&mut crate::ai_manager::AiPoliceNastenka> {
        None
    }
    fn arm_detector_use(
        &mut self,
        _world: &mut crate::actor_world::ActorWorld,
        _arena: &mut crate::model_loading::ModelArena,
        _actor: ActorReferenceId,
        _action: i32,
        _in_sector: bool,
    ) -> Result<(), String> {
        Err("detector interaction owner unavailable".into())
    }
    fn police_manager(&self) -> Option<&crate::police_state::PoliceGameInitState> {
        None
    }
    fn police_manager_mut(&mut self) -> Option<&mut crate::police_state::PoliceGameInitState> {
        None
    }
    fn incoming_police_player(&self) -> Option<ActorReferenceId> {
        None
    }
    fn player_police_query(&mut self, _query: PlayerPoliceQuery) -> Result<bool, RuntimeError> {
        Err(RuntimeError::Domain(
            "player police query requires the mission world",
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
    fn game_collision(&mut self) -> Option<&mut crate::game_collision::GameCollision> {
        None
    }
    fn script_test_line(
        &mut self,
        _origin: [f32; 3],
        _delta: [f32; 3],
    ) -> Result<Option<ScriptLineHit>, RuntimeError> {
        Err(RuntimeError::Domain(
            "COLL_TESTLINE requires a live collision world",
        ))
    }
    fn detector_erase_colls(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<(), crate::script_lookup::LookupError> {
        self.lookup_world()?.detector_erase_colls(actor, None)
    }
    fn detector_create_colls(
        &mut self,
        actor: ActorReferenceId,
        dynamic: bool,
    ) -> Result<(), crate::script_lookup::LookupError> {
        self.lookup_world()?
            .detector_create_colls(actor, dynamic, None)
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
    fn script_register_source(
        &mut self,
        _actor: ActorReferenceId,
    ) -> Result<ScriptRegisterSource<'_>, RuntimeError> {
        Err(RuntimeError::Domain("script register owner unavailable"))
    }
    /// Only the live session can distinguish its suspended caller from
    /// an interrupted program that has already failed.
    fn suspended_session_command(&self, _actor: ActorReferenceId) -> Option<SessionCommand> {
        None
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
/// The live session must regain its actors before NewExplosion can invoke
/// Hit or a nested death program. A callback on the issuer itself can take
/// over its continuation before the explosion returns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScriptExplosion {
    pub(crate) source: ActorReferenceId,
    pc: u32,
    pub(crate) range_bits: u32,
    pub(crate) power_bits: u32,
}

/// The register was resolved by Process. The target need not be the issuer.
/// Keep the binary32 result of the script operand, never a copy of the human.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScriptEnergyCommand {
    pub(crate) issuer: ActorReferenceId,
    pc: u32,
    pub(crate) target: ActorReferenceId,
    pub(crate) change: ScriptEnergyChange,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScriptEnergyChange {
    SetEnergy { stored_bits: u32 },
    PopCharacter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScriptLoadDifferences {
    pub(crate) issuer: ActorReferenceId,
    pc: u32,
}

impl ScriptLoadDifferences {
    pub(crate) fn path(self, program: &CProgram) -> Result<&[u8], RuntimeError> {
        SessionCommand::LoadDifferences(self).validate(program)?;
        let payload = program.runtime().unwrap().instructions.active()[self.pc as usize]
            .parameter
            .as_ref()
            .and_then(InstructionParameter::flow_parameter);
        match payload {
            Some(FlowParameter::QuotedName(Some(path))) => Ok(path),
            _ => Err(RuntimeError::Domain("LOADDIFFERENCES path unavailable")),
        }
    }
}

/// A synchronous instruction whose effects run outside the program lease.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionCommand {
    DriveDeath(ScriptDriveDeath),
    Explosion(ScriptExplosion),
    CarExplosion {
        issuer: ActorReferenceId,
        pc: u32,
        car: ActorReferenceId,
    },
    Energy(ScriptEnergyCommand),
    LoadDifferences(ScriptLoadDifferences),
}

impl SessionCommand {
    pub(crate) fn issuer(self) -> ActorReferenceId {
        match self {
            Self::DriveDeath(call) => call.issuer,
            Self::Explosion(call) => call.source,
            Self::CarExplosion { issuer, .. } => issuer,
            Self::Energy(call) => call.issuer,
            Self::LoadDifferences(call) => call.issuer,
        }
    }

    fn validate(self, program: &CProgram) -> Result<(), RuntimeError> {
        let (pc, opcode) = match self {
            Self::DriveDeath(call) => (call.pc, call.opcode),
            Self::Explosion(call) => (call.pc, 49),
            Self::CarExplosion { pc, .. } => (pc, 169),
            Self::LoadDifferences(call) => (call.pc, 68),
            Self::Energy(call) => match call.change {
                ScriptEnergyChange::SetEnergy { .. } => (call.pc, 102),
                ScriptEnergyChange::PopCharacter => (call.pc, 216),
            },
        };
        if program.owner() != Some(self.issuer()) {
            return Err(RuntimeError::Domain("session instruction owner changed"));
        }
        if !program.runtime().is_some_and(|runtime| {
            runtime.stage == RuntimeStage::ProcessInterrupted
                && match runtime.session_event {
                    None => runtime.fields.program_counter() == pc,
                    Some((call, entry)) => {
                        call == self
                            && runtime.fields.program_counter() == entry
                            && runtime
                                .instructions
                                .active()
                                .get(entry as usize)
                                .is_some_and(|i| i.opcode == 73)
                    }
                }
                && runtime
                    .instructions
                    .active()
                    .get(pc as usize)
                    .is_some_and(|i| i.opcode == opcode)
        }) {
            return Err(RuntimeError::Domain("session instruction changed"));
        }
        Ok(())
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
    DriveDeathRequiresSession(ScriptDriveDeath),
    ExplosionRequiresSession(ScriptExplosion),
    CarExplosionRequiresSession {
        issuer: Option<ActorReferenceId>,
        pc: u32,
        car: ActorReferenceId,
    },
    EnergyRequiresSession(ScriptEnergyCommand),
    LoadDifferencesRequiresSession(ScriptLoadDifferences),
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
            session_event: None,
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

const FULL_VM_MAX_GOSUB_DEPTH: usize = 64;
const FULL_VM_MAX_FLOATS: usize = 1024;
const FULL_VM_MAX_REG_REFS: usize = 64;

/// Full live `C_program` VM execution snapshot (`VMS2`), storing execution
/// cursors, timers, block/priority flags, `gosub_stack`, float registers, and
/// stably-named actor/frame registers that survive scene reloads.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FullVmProgramSnapshot {
    pub pc: u32,
    pub elapsed: u32,
    pub command_time: u32,
    pub event_time: u32,
    pub event_command_time: u32,
    pub continuation: bool,
    pub in_block: bool,
    pub block_mode: u8,
    pub ai_priority: u8,
    pub gosub_stack: Vec<u32>,
    pub floats: Vec<f32>,
    pub actor_reg_names: Vec<Option<String>>,
    pub frame_reg_names: Vec<Option<String>>,
}

impl CProgram {
    pub fn runtime(&self) -> Option<&ProgramRuntime> {
        self.runtime.as_ref()
    }

    /// Read the live instruction before returning a failed or suspended call.
    pub(crate) fn command_location(&self) -> String {
        self.command_location_for(None)
    }

    pub(crate) fn command_location_for(&self, actor_name: Option<&[u8]>) -> String {
        let name = self
            .name()
            .and_then(|name| name.c_bytes())
            .filter(|name| !name.is_empty())
            .or(actor_name)
            .map(String::from_utf8_lossy)
            .unwrap_or_else(|| "<unnamed>".into());
        let Some(runtime) = self.runtime() else {
            return format!("program {name:?} (no runtime)");
        };
        let pc = runtime.fields.program_counter();
        let Some(instruction) = runtime.instructions.active().get(pc as usize) else {
            return format!("program {name:?} (pc={pc}, outside instruction list)");
        };
        describe_instruction(&name, pc, instruction.opcode)
    }

    // mafia-re 2a0d9f5 game/mission/C_program.cpp:2850-2858. An uncompiled
    // program has no register bank. Never create a runtime for invalidation.
    pub(crate) fn invalidate_actor_reg(&mut self, actor: ActorReferenceId) {
        if let Some(runtime) = &mut self.runtime {
            runtime.fields.invalidate_actor_reg(actor);
        }
    }

    pub(crate) fn restore_vm_state(
        &mut self,
        program_counter: u32,
        elapsed: u32,
        command_time: u32,
        continuation: bool,
        floats: &[f32],
    ) -> bool {
        let Some(rt) = self.runtime.as_mut() else {
            return false;
        };
        if rt.stage != RuntimeStage::Ready {
            return false;
        }
        let count = rt.instructions.active().len();
        if count == 0 {
            return false;
        }
        let clamped_pc = program_counter.min((count - 1) as u32);
        rt.fields.scheduler.program_counter = clamped_pc;
        rt.fields.last_pc = clamped_pc;
        rt.fields.elapsed = elapsed;
        rt.fields.command_time = command_time;
        rt.fields.scheduler.continuation = u8::from(continuation);
        rt.fields.gosub_stack.clear();
        rt.fields.flags.entity_command_state = None;
        rt.fields.event_command_time = 0;
        rt.fields.event_time = 0;
        if let Some(bank) = rt.fields.floats.as_mut() {
            bank.fill(0.0);
            for (dst, &src) in bank.iter_mut().zip(floats.iter()) {
                if src.is_finite() {
                    *dst = src;
                }
            }
        }
        true
    }

    /// Direct in-place remote float register write (`SET_REMOTE_FLOAT` 230).
    ///
    /// Allows `Ready | Done`, mutates only `floats[idx]`, and preserves every
    /// other register slot (zero truncation at 64), `pc`, `last_pc`, `flags`,
    /// `Uninitialized` slots, and `command_budget_bits`.
    pub(crate) fn set_remote_float_reg(&mut self, idx: usize, val: f32) -> bool {
        let Some(rt) = self.runtime.as_mut() else {
            return false;
        };
        if !matches!(rt.stage, RuntimeStage::Ready | RuntimeStage::Done) {
            return false;
        }
        if idx >= rt.fields.float_count as usize {
            return false;
        }
        let Some(slot) = rt.fields.floats.as_mut().and_then(|bank| bank.get_mut(idx)) else {
            return false;
        };
        *slot = if val.is_finite() { val } else { 0.0 };
        true
    }

    /// Direct in-place remote actor register write (`SET_REMOTE_ACTOR` 232).
    ///
    /// Allows `Ready | Done`, mutates only `actors[idx]`, and preserves every
    /// other register slot (zero truncation at 64), `pc`, `last_pc`, `flags`,
    /// `Uninitialized` slots, and `command_budget_bits`.
    pub(crate) fn set_remote_actor_reg(
        &mut self,
        idx: usize,
        val: Option<ActorReferenceId>,
    ) -> bool {
        let Some(rt) = self.runtime.as_mut() else {
            return false;
        };
        if !matches!(rt.stage, RuntimeStage::Ready | RuntimeStage::Done) {
            return false;
        }
        if idx >= rt.fields.actor_count as usize {
            return false;
        }
        let Some(slot) = rt.fields.actors.as_mut().and_then(|bank| bank.get_mut(idx)) else {
            return false;
        };
        *slot = match val {
            Some(id) => RuntimeReferenceSlot::Reference(id),
            None => RuntimeReferenceSlot::Empty,
        };
        true
    }

    /// Direct in-place remote frame register write (`SET_REMOTE_FRAME` 231).
    ///
    /// Allows `Ready | Done`, mutates only `frames[idx]`, and preserves every
    /// other register slot (zero truncation at 64), `pc`, `last_pc`, `flags`,
    /// `Uninitialized` slots, and `command_budget_bits`.
    pub(crate) fn set_remote_frame_reg(
        &mut self,
        idx: usize,
        val: Option<FrameReferenceId>,
    ) -> bool {
        let Some(rt) = self.runtime.as_mut() else {
            return false;
        };
        if !matches!(rt.stage, RuntimeStage::Ready | RuntimeStage::Done) {
            return false;
        }
        if idx >= rt.fields.frame_count as usize {
            return false;
        }
        let Some(slot) = rt.fields.frames.as_mut().and_then(|bank| bank.get_mut(idx)) else {
            return false;
        };
        *slot = match val {
            Some(id) => RuntimeReferenceSlot::Reference(id),
            None => RuntimeReferenceSlot::Empty,
        };
        true
    }

    /// Capture full live VM execution state (`VMS2`) for a `Ready` program,
    /// translating volatile `ActorReferenceId` / `FrameReferenceId` registers
    /// into stable names via caller-provided resolvers so saves survive reloads.
    pub fn capture_full_vm_state<FA, FF>(
        &self,
        mut resolve_actor_name: FA,
        mut resolve_frame_name: FF,
    ) -> Option<FullVmProgramSnapshot>
    where
        FA: FnMut(ActorReferenceId) -> Option<String>,
        FF: FnMut(FrameReferenceId) -> Option<String>,
    {
        let rt = self.runtime.as_ref()?;
        if rt.stage != RuntimeStage::Ready {
            return None;
        }
        let budget = f32::from_bits(rt.fields.command_budget_bits);
        let ai_priority = if budget.is_finite() {
            ((1.0 - budget.clamp(0.0, 1.0)) * 100.0)
                .round()
                .clamp(0.0, 100.0) as u8
        } else {
            50
        };
        let block_mode = match rt.fields.flags.block_mode {
            BLOCK_MODE_UP => BLOCK_MODE_UP,
            BLOCK_MODE_DOWN => BLOCK_MODE_DOWN,
            _ => BLOCK_MODE_NONE,
        };
        let gosub_stack = rt
            .fields
            .gosub_stack
            .iter()
            .copied()
            .take(FULL_VM_MAX_GOSUB_DEPTH)
            .collect();
        let floats = rt
            .fields
            .floats
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .take(FULL_VM_MAX_FLOATS)
            .map(|&v| if v.is_finite() { v } else { 0.0 })
            .collect();
        let actor_reg_names = rt
            .fields
            .actors
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .take(FULL_VM_MAX_REG_REFS)
            .map(|slot| match slot {
                RuntimeReferenceSlot::Reference(id) => resolve_actor_name(*id),
                RuntimeReferenceSlot::Empty | RuntimeReferenceSlot::Uninitialized => None,
            })
            .collect();
        let frame_reg_names = rt
            .fields
            .frames
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .take(FULL_VM_MAX_REG_REFS)
            .map(|slot| match slot {
                RuntimeReferenceSlot::Reference(id) => resolve_frame_name(*id),
                RuntimeReferenceSlot::Empty | RuntimeReferenceSlot::Uninitialized => None,
            })
            .collect();
        Some(FullVmProgramSnapshot {
            pc: rt.fields.program_counter(),
            elapsed: rt.fields.elapsed,
            command_time: rt.fields.command_time,
            event_time: rt.fields.event_time,
            event_command_time: rt.fields.event_command_time,
            continuation: rt.fields.continuation(),
            in_block: rt.fields.flags.in_block,
            block_mode,
            ai_priority,
            gosub_stack,
            floats,
            actor_reg_names,
            frame_reg_names,
        })
    }

    /// Restore full live VM execution state (`VMS2`) onto a `Ready` program,
    /// clamping instruction indices to valid bounds, validating and zero-padding
    /// float banks, and re-resolving stable actor/frame names to live IDs.
    pub fn restore_full_vm_state<FA, FF>(
        &mut self,
        snapshot: &FullVmProgramSnapshot,
        mut resolve_actor_by_name: FA,
        mut resolve_frame_by_name: FF,
    ) -> bool
    where
        FA: FnMut(&str) -> Option<ActorReferenceId>,
        FF: FnMut(&str) -> Option<FrameReferenceId>,
    {
        let Some(rt) = self.runtime.as_mut() else {
            return false;
        };
        if rt.stage != RuntimeStage::Ready {
            return false;
        }
        let count = rt.instructions.active().len();
        if count == 0 {
            return false;
        }
        // Allow `pc == count` so finished scripts at end-of-stream are never
        // rewound onto their last instruction (`count - 1`).
        let max_pc = count as u32;
        let clamped_pc = snapshot.pc.min(max_pc);
        rt.fields.scheduler.program_counter = clamped_pc;
        rt.fields.last_pc = clamped_pc;
        rt.fields.elapsed = snapshot.elapsed;
        rt.fields.command_time = snapshot.command_time;
        rt.fields.event_time = snapshot.event_time;
        rt.fields.event_command_time = snapshot.event_command_time;
        rt.fields.scheduler.continuation = u8::from(snapshot.continuation);
        rt.fields.flags.in_block = snapshot.in_block;
        rt.fields.flags.block_mode = match snapshot.block_mode {
            BLOCK_MODE_UP => BLOCK_MODE_UP,
            BLOCK_MODE_DOWN => BLOCK_MODE_DOWN,
            _ => BLOCK_MODE_NONE,
        };
        rt.fields.flags.stop_at_return = false;
        rt.fields.flags.entity_command_state = None;
        let clamped_priority = snapshot.ai_priority.min(100);
        let budget = (100.0 - f32::from(clamped_priority)) * 0.01;
        rt.fields.command_budget_bits = budget.to_bits();

        rt.fields.gosub_stack.clear();
        for &ret_pc in snapshot
            .gosub_stack
            .iter()
            .take(FULL_VM_MAX_GOSUB_DEPTH.min(MAX_GOSUB_DEPTH))
        {
            rt.fields.gosub_stack.push(ret_pc.min(max_pc));
        }

        let bounded_floats_len = snapshot.floats.len().min(FULL_VM_MAX_FLOATS);
        if let Some(bank) = rt.fields.floats.as_mut() {
            if bounded_floats_len <= bank.len() {
                let clear_end = bank.len().min(FULL_VM_MAX_FLOATS);
                bank[..clear_end].fill(0.0);
                for (dst, &src) in bank[..bounded_floats_len]
                    .iter_mut()
                    .zip(snapshot.floats.iter().take(bounded_floats_len))
                {
                    if src.is_finite() {
                        *dst = src;
                    }
                }
            } else {
                let mut resized = vec![0.0f32; bounded_floats_len].into_boxed_slice();
                for (dst, &src) in resized
                    .iter_mut()
                    .zip(snapshot.floats.iter().take(bounded_floats_len))
                {
                    if src.is_finite() {
                        *dst = src;
                    }
                }
                rt.fields.float_count = resized.len() as u32;
                rt.fields.floats = Some(resized);
            }
        } else if bounded_floats_len > 0 {
            let mut allocated = vec![0.0f32; bounded_floats_len].into_boxed_slice();
            for (dst, &src) in allocated
                .iter_mut()
                .zip(snapshot.floats.iter().take(bounded_floats_len))
            {
                if src.is_finite() {
                    *dst = src;
                }
            }
            rt.fields.float_count = allocated.len() as u32;
            rt.fields.floats = Some(allocated);
        }

        let bounded_actors_len = snapshot.actor_reg_names.len().min(FULL_VM_MAX_REG_REFS);
        if let Some(bank) = rt.fields.actors.as_mut() {
            if bounded_actors_len <= bank.len() {
                // Overwrite only the snapshot prefix so trailing slots beyond
                // `snapshot.actor_reg_names.len()` (e.g. > `FULL_VM_MAX_REG_REFS`)
                // are preserved instead of wiped.
                for (dst, opt_name) in bank[..bounded_actors_len]
                    .iter_mut()
                    .zip(snapshot.actor_reg_names.iter().take(bounded_actors_len))
                {
                    *dst = match opt_name.as_deref().and_then(&mut resolve_actor_by_name) {
                        Some(id) => RuntimeReferenceSlot::Reference(id),
                        None => RuntimeReferenceSlot::Empty,
                    };
                }
            } else {
                let mut resized =
                    vec![RuntimeReferenceSlot::Empty; bounded_actors_len].into_boxed_slice();
                for (dst, opt_name) in resized
                    .iter_mut()
                    .zip(snapshot.actor_reg_names.iter().take(bounded_actors_len))
                {
                    if let Some(name) = opt_name.as_deref() {
                        if let Some(id) = resolve_actor_by_name(name) {
                            *dst = RuntimeReferenceSlot::Reference(id);
                        }
                    }
                }
                rt.fields.actor_count = resized.len() as u32;
                rt.fields.actors = Some(resized);
            }
        } else if bounded_actors_len > 0 {
            let mut allocated =
                vec![RuntimeReferenceSlot::Empty; bounded_actors_len].into_boxed_slice();
            for (dst, opt_name) in allocated
                .iter_mut()
                .zip(snapshot.actor_reg_names.iter().take(bounded_actors_len))
            {
                if let Some(name) = opt_name.as_deref() {
                    if let Some(id) = resolve_actor_by_name(name) {
                        *dst = RuntimeReferenceSlot::Reference(id);
                    }
                }
            }
            rt.fields.actor_count = allocated.len() as u32;
            rt.fields.actors = Some(allocated);
        }

        let bounded_frames_len = snapshot.frame_reg_names.len().min(FULL_VM_MAX_REG_REFS);
        if let Some(bank) = rt.fields.frames.as_mut() {
            if bounded_frames_len <= bank.len() {
                // Overwrite only the snapshot prefix so trailing slots beyond
                // `snapshot.frame_reg_names.len()` (e.g. > `FULL_VM_MAX_REG_REFS`)
                // are preserved instead of wiped.
                for (dst, opt_name) in bank[..bounded_frames_len]
                    .iter_mut()
                    .zip(snapshot.frame_reg_names.iter().take(bounded_frames_len))
                {
                    *dst = match opt_name.as_deref().and_then(&mut resolve_frame_by_name) {
                        Some(id) => RuntimeReferenceSlot::Reference(id),
                        None => RuntimeReferenceSlot::Empty,
                    };
                }
            } else {
                let mut resized =
                    vec![RuntimeReferenceSlot::Empty; bounded_frames_len].into_boxed_slice();
                for (dst, opt_name) in resized
                    .iter_mut()
                    .zip(snapshot.frame_reg_names.iter().take(bounded_frames_len))
                {
                    if let Some(name) = opt_name.as_deref() {
                        if let Some(id) = resolve_frame_by_name(name) {
                            *dst = RuntimeReferenceSlot::Reference(id);
                        }
                    }
                }
                rt.fields.frame_count = resized.len() as u32;
                rt.fields.frames = Some(resized);
            }
        } else if bounded_frames_len > 0 {
            let mut allocated =
                vec![RuntimeReferenceSlot::Empty; bounded_frames_len].into_boxed_slice();
            for (dst, opt_name) in allocated
                .iter_mut()
                .zip(snapshot.frame_reg_names.iter().take(bounded_frames_len))
            {
                if let Some(name) = opt_name.as_deref() {
                    if let Some(id) = resolve_frame_by_name(name) {
                        *dst = RuntimeReferenceSlot::Reference(id);
                    }
                }
            }
            rt.fields.frame_count = allocated.len() as u32;
            rt.fields.frames = Some(allocated);
        }

        true
    }

    // The host dispatch lease spans AI and the following collision Update.
    // A partial Update must also prevent the direct VM entry points from
    // replaying an actor, even if they do not have the session pause list.
    pub(crate) fn with_detector_update(
        &mut self,
        update: impl FnOnce() -> Result<(), RuntimeError>,
    ) -> Result<(), RuntimeError> {
        let runtime = self
            .runtime
            .as_mut()
            .filter(|runtime| runtime.stage == RuntimeStage::Ready)
            .ok_or(RuntimeError::Domain("detector runtime not ready"))?;
        runtime.stage = RuntimeStage::ProcessInterrupted;
        update()?;
        runtime.stage = RuntimeStage::Ready;
        Ok(())
    }

    /// An error can follow a successfully dispatched Death callback. Keep
    /// its live PC and stack, and prevent direct VM entry from continuing.
    pub(crate) fn interrupt_session_command(&mut self, detail: String) -> RuntimeError {
        if let Some(runtime) = self.runtime.as_mut() {
            runtime.session_event = None;
            if runtime.stage == RuntimeStage::Ready {
                runtime.stage = RuntimeStage::ProcessInterrupted;
            }
        }
        RuntimeError::Effect(detail)
    }

    pub(crate) fn complete_session_command(
        &mut self,
        command: SessionCommand,
    ) -> Result<bool, RuntimeError> {
        command.validate(self)?;
        let runtime = self.runtime.as_mut().expect("validated session command");
        // NextCommand acts on the live PC, including a nested EVENT marker
        // (mafia-re 2a0d9f5 game/mission/C_program.cpp:2697-2705,2798-2825).
        runtime.session_event = None;
        let fields = &mut runtime.fields;
        Advance::Next.apply(
            &mut fields.scheduler,
            &mut fields.last_pc,
            &mut fields.elapsed,
            &mut fields.command_time,
            0,
        );
        runtime.stage = RuntimeStage::Ready;
        Ok(fields.continuation())
    }

    pub(crate) fn complete_global_car_explosion(&mut self, pc: u32) -> Result<bool, RuntimeError> {
        if self.owner().is_some() {
            return Err(RuntimeError::Domain("global car explosion mismatch"));
        }
        let runtime = self
            .runtime
            .as_mut()
            .filter(|runtime| runtime.stage == RuntimeStage::ProcessInterrupted)
            .ok_or(RuntimeError::Domain("global session command not suspended"))?;
        if runtime.fields.scheduler.program_counter != pc
            || runtime
                .instructions
                .active()
                .get(pc as usize)
                .map(|i| i.opcode)
                != Some(169)
        {
            return Err(RuntimeError::Domain("global car explosion mismatch"));
        }
        runtime.session_event = None;
        let fields = &mut runtime.fields;
        Advance::Next.apply(
            &mut fields.scheduler,
            &mut fields.last_pc,
            &mut fields.elapsed,
            &mut fields.command_time,
            0,
        );
        runtime.stage = RuntimeStage::Ready;
        Ok(fields.continuation())
    }

    /// Hit and UseDetector call NextCommand(NULL) outside Process. The command
    /// clock starts at zero (mafia-re 2a0d9f5 game/mission/C_program.cpp:2697-2705).
    pub(crate) fn next_detector_command(&mut self) {
        let fields = &mut self
            .runtime
            .as_mut()
            .expect("checked detector command")
            .fields;
        Advance::Next.apply(
            &mut fields.scheduler,
            &mut fields.last_pc,
            &mut fields.elapsed,
            &mut fields.command_time,
            0,
        );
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
        if runtime.fields.flags.script_menu.is_some() {
            return Err(RuntimeError::Domain("script menu call still suspended"));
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
        } else if self.script_menu_ticket().is_none() {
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
            program_name: self.name.as_ref().and_then(|name| name.c_bytes()),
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
            Err(SchedulerError::Backend(ProcessStop::ScriptMenu)) => {
                runtime.stage = RuntimeStage::Ready;
                Ok(None)
            }
            Err(SchedulerError::Backend(ProcessStop::CallGlobal(name))) => Ok(Some(name)),
            Err(SchedulerError::Backend(ProcessStop::Runtime(error))) => match error {
                RuntimeError::DestructiveEffect { .. }
                | RuntimeError::DriveDeathRequiresSession(_)
                | RuntimeError::ExplosionRequiresSession(_)
                | RuntimeError::CarExplosionRequiresSession { .. }
                | RuntimeError::EnergyRequiresSession(_)
                | RuntimeError::LoadDifferencesRequiresSession(_)
                | RuntimeError::Lookup(_) => Err(error),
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
    program_name: Option<&'a [u8]>,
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
    /// An admitted but unreadable slot must never select the command's
    /// null-frame branch (for example FRM_LINKTO's primary sector).
    fn frame_operand(
        &self,
        command: &'static str,
        register: i32,
    ) -> Result<Option<FrameReferenceId>, RuntimeError> {
        presentation::reference(register, *self.frame_count, self.frames.as_deref()).map_err(
            |why| RuntimeError::Parameter(format!("{command} frame register {register}: {why:?}")),
        )
    }
    /// Original reverse scan over `act_mission->GetActors()` for
    /// `POLICEMANAGER_ADD` (136) and `POLICEMANAGER_DEL` (137)
    /// (mafia-re 2a0d9f5 game/mission/C_program.cpp:5291-5327).
    /// Matches the last `ACTOR_ENTITY | ACTOR_PLAYER`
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
                        Some(car_id) if world.is_car(car_id).map_err(RuntimeError::Lookup)? => {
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
    /// mafia-re 2a0d9f5 game/mission/C_program.cpp:1307-1321,6140-6157.
    /// The output survives an absent actor. Both positions and the forward
    /// direction are in world space, including the vertical component.
    fn angle_between_actors(&mut self, state: &ResetState) -> Result<(), RuntimeError> {
        let words = self.instructions.active()[state.program_counter as usize]
            .parameter
            .as_ref()
            .and_then(InstructionParameter::remaining_parameter)
            .ok_or(RuntimeError::Domain(
                "GETANGLEACTORTOACTOR missing parameters",
            ))?;
        let [Some(a), Some(b), Some(out)] = words.values()[..] else {
            return Err(RuntimeError::Domain(
                "GETANGLEACTORTOACTOR requires three registers",
            ));
        };
        let actor = |reg| presentation::reference(reg, *self.actor_count, self.actors.as_deref());
        let Some(a) = actor(a)? else { return Ok(()) };
        let Some(b) = actor(b)? else { return Ok(()) };
        if !(0..*self.float_count as i32).contains(&out) {
            return Ok(());
        }
        let world = self.backend.lookup_world().map_err(RuntimeError::Lookup)?;
        let frame_a =
            world
                .actor_frame(a)
                .map_err(RuntimeError::Lookup)?
                .ok_or(RuntimeError::Domain(
                    "GETANGLEACTORTOACTOR source frame unavailable",
                ))?;
        let frame_b =
            world
                .actor_frame(b)
                .map_err(RuntimeError::Lookup)?
                .ok_or(RuntimeError::Domain(
                    "GETANGLEACTORTOACTOR target frame unavailable",
                ))?;
        let from = world
            .frame_world_position(frame_a)
            .map_err(RuntimeError::Lookup)?;
        let to = world
            .frame_world_position(frame_b)
            .map_err(RuntimeError::Lookup)?;
        let dir = world
            .frame_world_direction(frame_a)
            .map_err(RuntimeError::Lookup)?;
        let delta = std::array::from_fn(|i| crate::native_precision::sub(to[i], from[i]));
        let radians = crate::native_transform::try_vector_angle_to(dir, delta)
            .map_err(|_| RuntimeError::Domain("GETANGLEACTORTOACTOR AngleTo failed"))?;
        let dest = self
            .floats
            .as_mut()
            .and_then(|bank| bank.get_mut(out as usize))
            .ok_or(RuntimeError::Domain(
                "GETANGLEACTORTOACTOR destination unavailable",
            ))?;
        *dest = crate::native_precision::mul(radians, 180.0 / std::f32::consts::PI);
        Ok(())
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
    /// Host orders publish the live movement and speech flags during
    /// dispatch, including before a WAIT inside the same command block.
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
                // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:8018,9848.
                // Game.exe RVAs 0x11fe33-0x11ff5a: test the signed register
                // bound and the full converted -1 before FindNodeID(u16).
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
                let operand = flow_parameters::decode_flow_operand(&mut buf)
                    .map_err(|error| RuntimeError::Parameter(error.to_string()))?
                    .ok_or(RuntimeError::Domain("invalid MOVE operand"))?;
                if operand.register >= *self.float_count as i32 {
                    return Ok(Advance::Next);
                }
                let value = if operand.register < 0 {
                    operand.value
                } else {
                    self.resolve_float(operand.register, operand.value)?
                };
                if !(-2_147_483_648.0..2_147_483_648.0).contains(&value) {
                    return Err(RuntimeError::Domain(
                        "MOVE node outside signed integer range",
                    ));
                }
                let node_id = value as i32;
                if node_id == -1 {
                    return Ok(Advance::Next);
                }
                let actor = owner.ok_or(RuntimeError::Domain("MOVE without entity owner"))?;
                // Host scheduling in place of the native ForceAI/ScriptSwitch
                // round trip. Adjacent MOVE instructions must visit both
                // points. Leave the second on the VM until the first retires
                // so its route starts at the actual position after collision.
                if process.process_flags & crate::ai_entity_core::ESCRIPTF_JOB_RUNNING != 0
                    && self.backend.script_move_in_progress(actor)?
                {
                    state.continuation = 0;
                    return Ok(Advance::Stay);
                }
                self.effect(
                    state,
                    RuntimeEffect::EntityMove {
                        actor,
                        node_id,
                        run,
                    },
                )?;
                self.effect(
                    state,
                    RuntimeEffect::EntityAction {
                        actor,
                        action: ScriptEntityAction::Move {
                            node_id: node_id as u16,
                            run,
                        },
                    },
                )?;
                return Ok(Advance::Next);
            }
            0x1001 => {
                // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:9907-9921.
                // Game.exe RVAs 0x11ff5f..0x11ffe6 (REA ev_de8ea02106).
                // SetAnim and the optional duration write precede the flag.
                let actor =
                    owner.ok_or(RuntimeError::Domain("ENEMY_PLAYANIM requires an entity"))?;
                self.effect(
                    state,
                    RuntimeEffect::Presentation(ScriptPresentationCommand::EntityPlayAnim(actor)),
                )?;
                let world = self.backend.lookup_world().map_err(RuntimeError::Lookup)?;
                let mut live = world
                    .load_entity_process_state(owner)
                    .map_err(RuntimeError::Lookup)?;
                live.process_flags |= crate::ai_entity_core::ESCRIPTF_ANIM;
                world
                    .store_entity_process_state(owner, &live)
                    .map_err(RuntimeError::Lookup)?;
                return Ok(Advance::Next);
            }
            0x1003 => {
                // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:8057-8065,9931-9938.
                // Numeric LOOKTO names a web point. Explicit bank syntax
                // is a host extension and must never shadow a numeric ID.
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
                } else if let Some(reg) = parse_indexed(trimmed, b"flt") {
                    if reg >= 0 && reg < *self.float_count as i32 {
                        let raw = self.resolve_float(reg, 0.0)?;
                        (-2_147_483_648.0..2_147_483_648.0)
                            .contains(&raw)
                            .then_some(ScriptLookTarget::Node(raw as i32 as u16))
                    } else {
                        None
                    }
                } else {
                    parse_strict_int(trimmed).map(|id| ScriptLookTarget::Node(id as u16))
                };
                let actor = owner.ok_or(RuntimeError::Domain("LOOKTO without entity owner"))?;
                self.effect(state, RuntimeEffect::EntityLookTo { actor, target })?;
                if let Some(target) = target {
                    self.effect(
                        state,
                        RuntimeEffect::EntityAction {
                            actor,
                            action: ScriptEntityAction::LookTo { target },
                        },
                    )?;
                }
                return Ok(Advance::Next);
            }
            0x1004 => {
                // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:9959-9980.
                // Game.exe RVAs 0x1200ff-0x120161. The host speech clock
                // owns TALKING independently of the motion owner's STOPPED.
                if process.process_flags & 0x20 != 0 || process.process_flags & 0x10 == 0 {
                    state.continuation = 0;
                    Advance::Stay
                } else {
                    Advance::Next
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
                    // Legacy seat-intent diagnostics also accept non-car actors.
                    // Only a live car can produce an approach job.
                    if let Some(car) = car {
                        if self
                            .backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .car_speed(car)
                            .map_err(RuntimeError::Lookup)?
                            .is_some()
                        {
                            self.effect(
                                state,
                                RuntimeEffect::EntityAction {
                                    actor,
                                    action: ScriptEntityAction::ApproachCar { car, seat, run },
                                },
                            )?;
                        }
                    }
                }
                return Ok(Advance::Next);
            }
            0x100d => {
                // ENEMY_CAR_ESCAPE (mafia-re game/ai/jp_ai_entity.cpp:8213-8263, 10213-10259):
                // count 3: car, target, frame (defaults: stop=false, speed=30, dist=1000, factor=1)
                // count 4: car, target, frame, "stop"
                // count 6: car, target, frame, speed, dist, factor
                // count 7: car, target, frame, "stop", speed, dist, factor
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
                        parse_indexed(trimmed, b"act")
                            .or_else(|| ascii_integer_prefix(trimmed).ok())
                    })
                    .unwrap_or(-1);
                let target_reg = param
                    .word(1)
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"act")
                            .or_else(|| ascii_integer_prefix(trimmed).ok())
                    })
                    .unwrap_or(-1);
                let frame_reg = param
                    .word(2)
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"frm")
                            .or_else(|| ascii_integer_prefix(trimmed).ok())
                    })
                    .unwrap_or(-1);
                let count = param.count();
                let stop = matches!(count, 4 | 7)
                    && param
                        .word(3)
                        .map(trim_ascii_whitespace)
                        .is_some_and(|w| w.eq_ignore_ascii_case(b"stop"));
                let (speed, dist, factor) = match count {
                    6 => (
                        param
                            .word(3)
                            .and_then(|w| ascii_float_prefix(w).ok())
                            .filter(|v| v.is_finite())
                            .unwrap_or(30.0),
                        param
                            .word(4)
                            .and_then(|w| ascii_float_prefix(w).ok())
                            .filter(|v| v.is_finite())
                            .unwrap_or(1000.0),
                        param
                            .word(5)
                            .and_then(|w| ascii_float_prefix(w).ok())
                            .filter(|v| v.is_finite())
                            .unwrap_or(1.0),
                    ),
                    7 => (
                        param
                            .word(4)
                            .and_then(|w| ascii_float_prefix(w).ok())
                            .filter(|v| v.is_finite())
                            .unwrap_or(30.0),
                        param
                            .word(5)
                            .and_then(|w| ascii_float_prefix(w).ok())
                            .filter(|v| v.is_finite())
                            .unwrap_or(1000.0),
                        param
                            .word(6)
                            .and_then(|w| ascii_float_prefix(w).ok())
                            .filter(|v| v.is_finite())
                            .unwrap_or(1.0),
                    ),
                    _ => (30.0, 1000.0, 1.0),
                };
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    if (car_reg as u32) < *self.actor_count
                        && (target_reg as u32) < *self.actor_count
                        && (frame_reg as u32) < *self.frame_count
                    {
                        if let (Some(car), Some(target), Some(destination)) = (
                            self.actor_register(car_reg),
                            self.actor_register(target_reg),
                            self.frame_register(frame_reg),
                        ) {
                            self.effect(
                                state,
                                RuntimeEffect::EntityCarEscape {
                                    actor,
                                    car,
                                    target,
                                    destination,
                                    stop,
                                    speed_bits: speed.to_bits(),
                                    dist_bits: dist.to_bits(),
                                    factor_bits: factor.to_bits(),
                                },
                            )?;
                        }
                    }
                }
                return Ok(Advance::Next);
            }
            0x1025 => {
                // ENTITY_SETSTATE / ENEMY_SETSTATE (mafia-re
                // game/ai/jp_ai_entity.cpp:8704-8758, 11148-11155):
                // word(0) = "SLEEP" | "FREEZE" | "RUNAWAY" | "HOSTILE" | "SEARCH",
                // optional word(1) = time (only when count == 2).
                // Calls ForceAI(state, substate, 0, time) and sets ai_flags = ENTITYF_NOSTATESWITCH.
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let (ai_state, substate) = param
                    .word(0)
                    .map(trim_ascii_whitespace)
                    .map(decode_entity_setstate_keyword)
                    .unwrap_or((0, 0));
                let time = if param.count() == 2 {
                    param
                        .word(1)
                        .and_then(|w| ascii_float_prefix(w).ok())
                        .filter(|v| v.is_finite())
                        .unwrap_or(0.0)
                } else {
                    0.0
                };
                process.visibility_bits |= crate::entity_actor::game_init::ENTITYF_NOSTATESWITCH;
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    self.effect(
                        state,
                        RuntimeEffect::EntitySetState {
                            actor,
                            state: ai_state,
                            substate,
                            time_bits: time.to_bits(),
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
            0x1013 => {
                // ENEMY_ENTER_DOOR (mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:8410,10402):
                // word(0) = door actor reg, word(1) = optional "CLOSE".
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let door_reg = param
                    .word(0)
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"act")
                            .or_else(|| ascii_integer_prefix(trimmed).ok())
                    })
                    .unwrap_or(-1);
                let door = if door_reg >= 0 && (*self.actor_count as i32) > door_reg {
                    self.actor_register(door_reg)
                } else {
                    None
                };
                let close = param
                    .word(1)
                    .is_some_and(|w| w.eq_ignore_ascii_case(b"close"));
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    self.effect(state, RuntimeEffect::EntityEnterDoor { actor, door, close })?;
                }
                return Ok(Advance::Next);
            }
            0x1019 => {
                // ENEMY_ACTION_RUNCLOSERTO (mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:8520,10812):
                // word(0) = target actor reg, word(1) = min_dist, word(2) = max_dist.
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let target_reg = param
                    .word(0)
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"act")
                            .or_else(|| ascii_integer_prefix(trimmed).ok())
                    })
                    .unwrap_or(-1);
                let target = if target_reg >= 0 && (*self.actor_count as i32) > target_reg {
                    self.actor_register(target_reg)
                } else {
                    None
                };
                let min_dist = param
                    .word(1)
                    .and_then(|w| ascii_float_prefix(w).ok())
                    .filter(|v| v.is_finite())
                    .unwrap_or(0.0);
                let max_dist = param
                    .word(2)
                    .and_then(|w| ascii_float_prefix(w).ok())
                    .filter(|v| v.is_finite())
                    .unwrap_or(0.0);
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    self.effect(
                        state,
                        RuntimeEffect::EntityRunCloserTo {
                            actor,
                            target,
                            min_dist_bits: min_dist.to_bits(),
                            max_dist_bits: max_dist.to_bits(),
                        },
                    )?;
                }
                return Ok(Advance::Next);
            }
            0x1015 => {
                // ENEMY_USE_RAILWAY / ENTITY_USE_RAILWAY
                // (mafia-re game/ai/jp_ai_entity.cpp:8454-8467, 10590-10719):
                // word(0) = search radius float; DecodeParams stores `d * d`.
                let radius = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .and_then(|parameter| parameter.word(0))
                    .map(trim_ascii_whitespace)
                    .and_then(|w| ascii_float_prefix(w).ok())
                    .filter(|v| v.is_finite())
                    .unwrap_or(0.0);
                let radius_sq = (f64::from(radius) * f64::from(radius)) as f32;
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    self.effect(
                        state,
                        RuntimeEffect::SetpieceOp {
                            op: SetpieceOpKind::EntityUseRailway,
                            target: SetpieceTarget::Actor(actor),
                            arg0: 0,
                            arg1: 0,
                            arg2_bits: radius_sq.to_bits(),
                        },
                    )?;
                }
                return Ok(Advance::Next);
            }
            0x101b => {
                // ENEMY_EXIT_RAILWAY / ENTITY_EXIT_RAILWAY
                // (mafia-re game/ai/jp_ai_entity.cpp:8560-8561, 10862-10921).
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    self.effect(
                        state,
                        RuntimeEffect::SetpieceOp {
                            op: SetpieceOpKind::EntityExitRailway,
                            target: SetpieceTarget::Actor(actor),
                            arg0: 0,
                            arg1: 0,
                            arg2_bits: 0,
                        },
                    )?;
                }
                return Ok(Advance::Next);
            }
            0x101c => {
                // ENEMY_MOVE_TO_FRAME (mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:8562,10922):
                // word(0) = frame reg, word(1) = stop distance, word(2) = optional "run".
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let frame_reg = param
                    .word(0)
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"frm")
                            .or_else(|| ascii_integer_prefix(trimmed).ok())
                    })
                    .unwrap_or(-1);
                let frame = if frame_reg >= 0 && (*self.frame_count as i32) > frame_reg {
                    self.frame_register(frame_reg)
                } else {
                    None
                };
                let distance = param
                    .word(1)
                    .and_then(|w| ascii_float_prefix(w).ok())
                    .filter(|v| v.is_finite())
                    .unwrap_or(0.0);
                let run = param
                    .word(2)
                    .is_some_and(|w| w.eq_ignore_ascii_case(b"run"));
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    self.effect(
                        state,
                        RuntimeEffect::EntityMoveToFrame {
                            actor,
                            frame,
                            distance_bits: distance.to_bits(),
                            run,
                        },
                    )?;
                }
                return Ok(Advance::Next);
            }
            0x101d => {
                // ENEMY_GETSTATE (mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:8585,10957-10982):
                // word(0) = float register receiving current normalized entity AI state.
                let float_reg = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .and_then(|parameter| parameter.word(0))
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"flt")
                            .or_else(|| ascii_integer_prefix(trimmed).ok())
                    })
                    .unwrap_or(-1);
                if float_reg >= 0 && (*self.float_count as i32) > float_reg {
                    let mut ai_state = if let Some(actor) = owner {
                        self.backend.enemy_state(actor)?
                    } else {
                        0
                    };
                    if ai_state >= crate::ai_entity_core::ENTITY_STATE_STOPPED {
                        ai_state -= crate::ai_entity_core::ENTITY_STATE_STOPPED;
                    }
                    if ai_state >= crate::ai_entity_core::ENTITY_STATE_BLOCKED {
                        ai_state -= crate::ai_entity_core::ENTITY_STATE_BLOCKED;
                    }
                    if let Some(slot) = self
                        .floats
                        .as_deref_mut()
                        .and_then(|bank| bank.get_mut(float_reg as usize))
                    {
                        *slot = ai_state as f32;
                    }
                }
                Advance::Next
            }
            0x101e => {
                // ENEMY_BOX_GOTO / ENTITY_BOX_GOTO
                // (mafia-re game/ai/jp_ai_entity.cpp:8598-8617, 10983-11016):
                // word(0) = box group id, optional word(1) = stop distance (default 2.0).
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let box_group = param
                    .word(0)
                    .map(trim_ascii_whitespace)
                    .and_then(|w| ascii_integer_prefix(w).ok())
                    .unwrap_or(0);
                let stop_dist = if param.count() >= 2 {
                    param
                        .word(1)
                        .map(trim_ascii_whitespace)
                        .and_then(|w| ascii_float_prefix(w).ok())
                        .filter(|v| v.is_finite())
                        .unwrap_or(0.0)
                } else {
                    2.0
                };
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    self.effect(
                        state,
                        RuntimeEffect::SetpieceOp {
                            op: SetpieceOpKind::EntityBoxGoto,
                            target: SetpieceTarget::Actor(actor),
                            arg0: box_group,
                            arg1: 0,
                            arg2_bits: stop_dist.to_bits(),
                        },
                    )?;
                }
                return Ok(Advance::Next);
            }
            0x101f => {
                // ENEMY_BOX_TAKE / ENTITY_BOX_TAKE
                // (mafia-re game/ai/jp_ai_entity.cpp:8618-8630, 11017-11035):
                // word(0) = box group id.
                let box_group = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .and_then(|parameter| parameter.word(0))
                    .map(trim_ascii_whitespace)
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
                        RuntimeEffect::SetpieceOp {
                            op: SetpieceOpKind::EntityBoxTake,
                            target: SetpieceTarget::Actor(actor),
                            arg0: box_group,
                            arg1: 0,
                            arg2_bits: 0,
                        },
                    )?;
                }
                return Ok(Advance::Next);
            }
            0x1020 => {
                // ENEMY_BOX_PUT / ENTITY_BOX_PUT
                // (mafia-re game/ai/jp_ai_entity.cpp:8631-8633, 11036-11050).
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    self.effect(
                        state,
                        RuntimeEffect::SetpieceOp {
                            op: SetpieceOpKind::EntityBoxPut,
                            target: SetpieceTarget::Actor(actor),
                            arg0: 0,
                            arg1: 0,
                            arg2_bits: 0,
                        },
                    )?;
                }
                return Ok(Advance::Next);
            }
            0x1021 => {
                // ENEMY_ACTION_STEPAWAY (mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:8634,11051):
                // word(0) = target actor reg.
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let target_reg = param
                    .word(0)
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"act")
                            .or_else(|| ascii_integer_prefix(trimmed).ok())
                    })
                    .unwrap_or(-1);
                let target = if target_reg >= 0 && (*self.actor_count as i32) > target_reg {
                    self.actor_register(target_reg)
                } else {
                    None
                };
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    self.effect(state, RuntimeEffect::EntityStepAway { actor, target })?;
                }
                return Ok(Advance::Next);
            }
            0x1022 => {
                // ENEMY_ACTION_STRAFE (mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:8641,11085):
                // word(0) = duration/distance float, word(1..) = STRAFEF_* flag keywords.
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let time = param
                    .word(0)
                    .and_then(|w| ascii_float_prefix(w).ok())
                    .filter(|v| v.is_finite())
                    .unwrap_or(0.0);
                let mut flags = 0u32;
                for i in 1..param.count() {
                    if let Some(w) = param.word(i) {
                        if w.eq_ignore_ascii_case(b"distance") {
                            flags |= crate::ai_entity_core::STRAFEF_DISTANCE;
                        }
                        if w.eq_ignore_ascii_case(b"run") {
                            flags |= crate::ai_entity_core::STRAFEF_RUN;
                        }
                        if w.eq_ignore_ascii_case(b"crouch") {
                            flags |= crate::ai_entity_core::STRAFEF_CROUCH;
                        }
                        if w.eq_ignore_ascii_case(b"left") {
                            flags |= crate::ai_entity_core::STRAFEF_LEFT;
                        }
                        if w.eq_ignore_ascii_case(b"right") {
                            flags |= crate::ai_entity_core::STRAFEF_RIGHT;
                        }
                        if w.eq_ignore_ascii_case(b"testcol") {
                            flags |= crate::ai_entity_core::STRAFEF_TESTCOL;
                        }
                        if w.eq_ignore_ascii_case(b"standup") {
                            flags |= crate::ai_entity_core::STRAFEF_STANDUP;
                        }
                    }
                }
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    self.effect(
                        state,
                        RuntimeEffect::EntityStrafe {
                            actor,
                            time_bits: time.to_bits(),
                            flags,
                        },
                    )?;
                }
                return Ok(Advance::Next);
            }
            0x1023 => {
                // ENEMY_ACTION_JUMP (mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:8676,11111):
                // word(0..) = JUMPF_* flag keywords.
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let mut flags = 0u32;
                for i in 0..param.count() {
                    if let Some(w) = param.word(i) {
                        if w.eq_ignore_ascii_case(b"left") {
                            flags |= crate::ai_entity_core::JUMPF_LEFT;
                        }
                        if w.eq_ignore_ascii_case(b"right") {
                            flags |= crate::ai_entity_core::JUMPF_RIGHT;
                        }
                        if w.eq_ignore_ascii_case(b"front") {
                            flags |= crate::ai_entity_core::JUMPF_FRONT;
                        }
                        if w.eq_ignore_ascii_case(b"testcol") {
                            flags |= crate::ai_entity_core::JUMPF_TESTCOL;
                        }
                        if w.eq_ignore_ascii_case(b"standup") {
                            flags |= crate::ai_entity_core::JUMPF_STANDUP;
                        }
                    }
                }
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    self.effect(state, RuntimeEffect::EntityJump { actor, flags })?;
                }
                return Ok(Advance::Next);
            }
            0x1030 => {
                // ENTITY_BLOCK_CHECKPOINT / ENEMY_BLOCK_CHECKPOINT
                // (mafia-re game/ai/jp_ai_entity.cpp:8940-8952, 11350-11367):
                // word(0) = web-path node ID (u16) to mark WEBF_BLOCKED.
                let node_id = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .and_then(|parameter| parameter.word(0))
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        if let Some(flt_reg) = parse_indexed(trimmed, b"flt") {
                            if flt_reg >= 0 && (*self.float_count as i32) > flt_reg {
                                self.resolve_float(flt_reg, 0.0)
                                    .ok()
                                    .filter(|v| v.is_finite())
                                    .map(|v| (v as i32) as u16)
                            } else {
                                None
                            }
                        } else {
                            ascii_integer_prefix(trimmed).ok().map(|v| v as u16)
                        }
                    });
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let (Some(actor), Some(node_id)) = (owner, node_id) {
                    self.effect(
                        state,
                        RuntimeEffect::EntityBlockCheckpoint { actor, node_id },
                    )?;
                }
                return Ok(Advance::Next);
            }
            0x1035 => {
                // ENEMY_WATCH (mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:9038,11411-11581):
                // word(0) = watcher_reg, word(1) = target_reg, word(2) = result_reg,
                // word(3) = threshold (fov_cos), word(4) = range (max_dist).
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let watcher_reg = param
                    .word(0)
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"act")
                            .or_else(|| ascii_integer_prefix(trimmed).ok())
                    })
                    .unwrap_or(-1);
                let target_reg = param
                    .word(1)
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"act")
                            .or_else(|| ascii_integer_prefix(trimmed).ok())
                    })
                    .unwrap_or(-1);
                let result_reg = param
                    .word(2)
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"flt")
                            .or_else(|| ascii_integer_prefix(trimmed).ok())
                    })
                    .unwrap_or(-1);
                let fov_cos = param
                    .word(3)
                    .and_then(|w| ascii_float_prefix(w).ok())
                    .filter(|v| v.is_finite())
                    .unwrap_or(0.0);
                let max_dist = param
                    .word(4)
                    .and_then(|w| ascii_float_prefix(w).ok())
                    .filter(|v| v.is_finite())
                    .unwrap_or(0.0);
                if watcher_reg >= 0
                    && (*self.actor_count as i32) > watcher_reg
                    && target_reg >= 0
                    && (*self.actor_count as i32) > target_reg
                    && result_reg >= 0
                    && (*self.float_count as i32) > result_reg
                {
                    if let (Some(observer), Some(target)) = (
                        self.actor_register(watcher_reg),
                        self.actor_register(target_reg),
                    ) {
                        let visible = self
                            .backend
                            .enemy_can_see(observer, target, max_dist, fov_cos)?;
                        if let Some(slot) = self
                            .floats
                            .as_deref_mut()
                            .and_then(|bank| bank.get_mut(result_reg as usize))
                        {
                            *slot = if visible { 1.0 } else { 0.0 };
                        }
                    }
                }
                Advance::Next
            }
            0x1036 => {
                // ENEMY_GROUP_ADDCAR / ENTITY_GROUP_ADDCAR
                // (mafia-re game/ai/jp_ai_entity.cpp:9055-9076, 11583-11600):
                // word(0) = group float reg, word(1) = car actor reg,
                // optional word(2) = factor float (stored in hundredths, default 100 -> 1.0).
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let group_reg = param
                    .word(0)
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"flt").or_else(|| parse_strict_int(trimmed))
                    })
                    .unwrap_or(-1);
                let car_reg = param
                    .word(1)
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"act").or_else(|| parse_strict_int(trimmed))
                    })
                    .unwrap_or(-1);
                let factor_hundredths = match param.word(2) {
                    Some(w) => {
                        let raw = ascii_float_prefix(w)
                            .ok()
                            .filter(|v| v.is_finite())
                            .unwrap_or(1.0);
                        (f64::from(raw) * 100.0) as i32
                    }
                    None => 100,
                };
                let factor = (factor_hundredths as f32) * 0.01;
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    if (group_reg as u32) < *self.float_count
                        && (car_reg as u32) < *self.actor_count
                    {
                        if let Some(car) = self.actor_register(car_reg) {
                            let raw_group = self
                                .floats
                                .as_deref()
                                .and_then(|bank| bank.get(group_reg as usize).copied())
                                .unwrap_or(0.0);
                            let group_id = if raw_group.is_finite() && raw_group >= 0.0 {
                                raw_group as u32
                            } else {
                                0
                            };
                            self.effect(
                                state,
                                RuntimeEffect::EntityGroupAddCar {
                                    actor,
                                    group_id,
                                    car,
                                    factor_bits: factor.to_bits(),
                                },
                            )?;
                        }
                    }
                }
                return Ok(Advance::Next);
            }
            0x1037 => {
                // ENEMY_GROUP_CHCIPNI_HAJZLE / ENTITY_GROUP_CHCIPNI_HAJZLE
                // (mafia-re game/ai/jp_ai_entity.cpp:9077-9090, 11601-11619):
                // word(0) = group float reg, word(1) = target actor reg.
                // Fires ENTITY_EVENT_UNDER_ATTACK (damage=1000) and group->UnderAttack(owner, target, 100).
                let param = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(|parameter| parameter.entity_parameter())
                    .ok_or(RuntimeError::Domain("current entity parameter unavailable"))?;
                let group_reg = param
                    .word(0)
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"flt").or_else(|| parse_strict_int(trimmed))
                    })
                    .unwrap_or(-1);
                let target_reg = param
                    .word(1)
                    .map(trim_ascii_whitespace)
                    .and_then(|trimmed| {
                        parse_indexed(trimmed, b"act").or_else(|| parse_strict_int(trimmed))
                    })
                    .unwrap_or(-1);
                self.backend
                    .lookup_world()
                    .map_err(RuntimeError::Lookup)?
                    .store_entity_process_state(owner, &process)
                    .map_err(RuntimeError::Lookup)?;
                if let Some(actor) = owner {
                    if (group_reg as u32) < *self.float_count
                        && (target_reg as u32) < *self.actor_count
                    {
                        if let Some(target) = self.actor_register(target_reg) {
                            let raw_group = self
                                .floats
                                .as_deref()
                                .and_then(|bank| bank.get(group_reg as usize).copied())
                                .unwrap_or(0.0);
                            let group_id = if raw_group.is_finite() && raw_group >= 0.0 {
                                raw_group as u32
                            } else {
                                0
                            };
                            self.effect(
                                state,
                                RuntimeEffect::EntityGroupChcipniHajzle {
                                    actor,
                                    group_id,
                                    target,
                                },
                            )?;
                        }
                    }
                }
                return Ok(Advance::Next);
            }
            0x1017 | 0x1018 => {
                return self.dispatch_entity_look_job(state, opcode, owner, process);
            }
            0x102c | 0x1038 => {
                return self.dispatch_entity_group_or_corner(state, opcode, owner, &process);
            }
            0x103c => {
                // ENTITY_AZ_PO_PANICE_HOVNO (mafia-re game/ai/jp_ai_entity.cpp:11683):
                // sets ESCRIPTF_AZ_PO_PANICE (0x40000) on the entity's script flags.
                process.process_flags |= crate::ai_entity_core::ESCRIPTF_AZ_PO_PANICE;
                Advance::Next
            }
            0x103d => {
                // ENEMY_NEVYHAZUJ (mafia-re game/ai/jp_ai_entity.cpp:11690):
                // sets ESCRIPTF_NEVYHAZUJ (0x80000) on the entity's script flags.
                process.process_flags |= crate::ai_entity_core::ESCRIPTF_NEVYHAZUJ;
                Advance::Next
            }
            0x103e => {
                // ENEMY_IGNORE_CORPSE (mafia-re game/ai/jp_ai_entity.cpp:11697):
                // sets ESCRIPTF_IGNORE_CORPSE (0x100000) on the entity's script flags.
                process.process_flags |= crate::ai_entity_core::ESCRIPTF_IGNORE_CORPSE;
                Advance::Next
            }
            0x103f => {
                // ENEMY_BLASTFIRE (mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:11704):
                // sets ESCRIPTF_BLASTFIRE on the entity's script flags.
                process.process_flags |= crate::ai_entity_core::ESCRIPTF_BLASTFIRE;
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
                    // mafia-re 2a0d9f5 game/actors/C_detector.cpp:428-449.
                    // The native scan visits the game list in reverse and
                    // reaches world transforms only for matching humans.
                    let world = self.backend.lookup_world().map_err(RuntimeError::Lookup)?;
                    let count = world.active_actor_count().map_err(RuntimeError::Lookup)?;
                    for index in (0..count).rev() {
                        let Some(actor) =
                            world.active_actor_at(index).map_err(RuntimeError::Lookup)?
                        else {
                            continue;
                        };
                        let Some((frame, human_type)) = world
                            .detector_inrange_candidate(actor)
                            .map_err(RuntimeError::Lookup)?
                        else {
                            continue;
                        };
                        let human_types = world
                            .detector_human_types(owner)
                            .map_err(RuntimeError::Lookup)?;
                        if human_type & human_types == 0 {
                            continue;
                        }
                        // Frameless host actors keep the existing GETACTORSDIST
                        // behavior. A stale frame still interrupts the scan.
                        let (Some(detector_frame), Some(frame)) = (
                            world.actor_frame(owner).map_err(RuntimeError::Lookup)?,
                            frame,
                        ) else {
                            continue;
                        };
                        let detector_pos = world
                            .frame_world_position(detector_frame)
                            .map_err(RuntimeError::Lookup)?;
                        let pos = world
                            .frame_world_position(frame)
                            .map_err(RuntimeError::Lookup)?;
                        let dx = detector_pos[0] - pos[0];
                        let dy = detector_pos[1] - pos[1];
                        let dz = detector_pos[2] - pos[2];
                        if dx * dx + dy * dy + dz * dz <= inrange.range_squared {
                            *slot += 1.0;
                        }
                    }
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
                            self.backend
                                .set_actor_act_state(owner, crate::actor_world::ACTSTATE_INACTIVE)
                                .map_err(RuntimeError::Lookup)?;
                            state.continuation = 0;
                            Ok(Advance::Stay)
                        }
                    }
                    Err(error) => Err(RuntimeError::Lookup(error)),
                }
            }
            33 => {
                // CMD_DETECTOR_WAITFORHIT (C_detector.cpp:461-470): waits for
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
                    // mafia-re 2a0d9f5 game/actors/C_detector.cpp:461-470.
                    self.backend
                        .detector_erase_colls(owner)
                        .map_err(RuntimeError::Lookup)?;
                    self.backend
                        .detector_create_colls(owner, false)
                        .map_err(RuntimeError::Lookup)?;
                    // Host scheduling boundary, like WAITFORUSE. An inactive
                    // actor must not re-arm in a running command block.
                    state.continuation = 0;
                    Ok(Advance::Stay)
                } else {
                    Ok(Advance::DetectorNext)
                }
            }
            346 => {
                // CMD_DETECTOR_CREATEDYNCOLL (C_detector.cpp:471-479): latch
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
                    self.backend
                        .detector_erase_colls(owner)
                        .map_err(RuntimeError::Lookup)?;
                    self.backend
                        .detector_create_colls(owner, true)
                        .map_err(RuntimeError::Lookup)?;
                }
                Ok(Advance::DetectorNext)
            }
            347 => {
                // CMD_DETECTOR_ERASEDYNCOLL (C_detector.cpp:480-488): drop the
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
                    self.backend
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
        let instruction = self
            .instructions
            .active()
            .get(state.program_counter as usize);
        let result = self.backend.effect(
            RuntimeView {
                source: instruction.map(|instruction| InstructionSource {
                    name: self.program_name,
                    owner: *self.owner,
                    opcode: instruction.opcode,
                }),
                parameter: instruction.and_then(|instruction| instruction.parameter.as_ref()),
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
    /// Original CMD_FRM_SETON (mafia-re 2a0d9f5
    /// game/mission/C_program.cpp:3334-3387): the register's frame when the
    /// register names a live slot, else the script actor's frame. An empty
    /// slot, an out-of-range register without an owner, or no frame at all
    /// advances without effect, matching the native `if (frm)` guard. The
    /// world applies the frame switch, including immediate sound playback.
    /// A refusing world stops dispatch at the instruction.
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
            self.frame_operand("FRM_SETON", register)?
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
            self.backend.script_frame_set_on(frame, on_word != 0)?;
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
/// The detector and entity overrides can add the tick delta after NextCommand
/// instead of leaving the new command's clock at zero.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Advance {
    Next,
    Jump(u32),
    Stay,
    DetectorNext,
    EntityNext,
    EntityJump(u32),
}

pub(crate) struct GlobalReturn(std::sync::Arc<()>);

pub(crate) struct PendingGlobalCall {
    pub caller: GlobalReturn,
    pub target: Box<[u8]>,
}

#[derive(Debug)]
enum ProcessStop {
    ScriptMenu,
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

/// C_entity::DecodeParams SETSTATE keyword mapping (jp_ai_entity.cpp:8708-8750).
fn decode_entity_setstate_keyword(word: &[u8]) -> (u32, u32) {
    if word.eq_ignore_ascii_case(b"sleep") {
        (0, 2)
    } else if word.eq_ignore_ascii_case(b"freeze") {
        (4, 1)
    } else if word.eq_ignore_ascii_case(b"runaway") {
        (4, 0)
    } else if word.eq_ignore_ascii_case(b"hostile") {
        (2, 2)
    } else if word.eq_ignore_ascii_case(b"search") {
        (2, 0)
    } else {
        (0, 0)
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
            None if self.flags.script_menu.is_some() => Err(ProcessStop::ScriptMenu),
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
        if self.vtable == ProgramVtable::Entity && self.flags.script_menu.is_none() {
            self.consume_entity_next(state)?;
        }
        let instruction = &self.instructions.active()[state.program_counter as usize];
        let opcode = instruction.opcode;
        // A synchronous menu return completes the same instruction. It
        // cannot add the next host frame's delta or reply to a different PC.
        if let Some(ticket) = &self.flags.script_menu {
            if !ticket.matches(opcode, *self.owner, state.program_counter) {
                return Err(RuntimeError::Domain("script menu caller changed"));
            }
        } else {
            *self.elapsed = self.elapsed.wrapping_add(delta as u32);
            *self.command_time = self.command_time.wrapping_add(delta as u32);
        }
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
            227 => self.get_remote_float(state)?,
            228 => self.get_remote_frame(state)?,
            229 => self.get_remote_actor(state)?,
            230 => self.set_remote_float(state)?,
            231 => self.set_remote_frame(state)?,
            232 => self.set_remote_actor(state)?,
            261 | 262 | 263 | 268 | 271 | 295 => self.dispatch_vector(state, opcode)?,
            59..=66 | 99 | 118 | 156 | 386 => self.dispatch_inventory(state, opcode)?,
            153..=155 | 157..=159 => self.dispatch_boxes(state, opcode)?,
            89..=94 | 111 | 200..=202 | 312 | 355 | 380 => {
                self.dispatch_garage(state, opcode)?;
                if self.flags.script_menu.is_some() {
                    return Ok(None);
                }
            }
            98 => {
                self.dispatch_gun_shop(state)?;
                if self.flags.script_menu.is_some() {
                    return Ok(None);
                }
            }
            72 => self.dispatch_ai_priority(state)?,
            100 | 172 => self.dispatch_control(state, opcode)?,
            0x1024 | 0x1028 if self.vtable == ProgramVtable::Entity => {
                advance = self.dispatch_entity_control(state, opcode)?;
            }
            0x102d if self.vtable == ProgramVtable::Entity => {
                advance = self.dispatch_officer_arrest(state)?;
            }
            133 | 134 | 192 | 221 | 0x1002 => self.dispatch_human_action(state, opcode)?,
            0x102e => self.dispatch_naserse(state)?,
            0x100c | 0x100e => advance = self.dispatch_drive(state, opcode, delta)?,
            146 => self.dispatch_return_from_panic(state)?,
            21..=23 | 76 | 77 | 96 | 97 | 113 | 114 | 119 | 120 | 218 | 326 | 358 => {
                self.dispatch_presentation(state, opcode)?
            }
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
                // FRM_LINKTO (mafia-re 2a0d9f5 game/mission/C_program.cpp:3438-3451):
                // links `frame_regs[p[0]]` to `frame_regs[p[1]]`, or to the
                // scene's primary sector when p[1] is out of range or empty.
                let [child_reg, parent_reg] = self.pair_ints(state)?;
                if let Some(child) = self.frame_operand("FRM_LINKTO", child_reg)? {
                    let parent = self.frame_operand("FRM_LINKTO", parent_reg)?;
                    self.backend
                        .lookup_world()
                        .and_then(|world| world.link_frame_to(child, parent))
                        .map_err(RuntimeError::Lookup)?;
                }
            }
            30 => {
                // mafia-re 2a0d9f5 game/mission/C_program.cpp:3582-3599.
                // Only an invalid index skips CompassSetDestination.
                let reg = self.value_at(state)?;
                let enabled = (0..*self.frame_count as i32).contains(&reg);
                let target = self.frame_operand("SETCOMPASS", reg)?;
                self.effect(state, RuntimeEffect::SetCompass { enabled, target })?;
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
            40 | 41 | 86..=88 | 108..=110 | 144 | 205 | 225 | 226 | 300 | 349 => {
                self.dispatch_scene_object(state, opcode)?;
            }
            5 | 56 | 171 | 236 => {
                // BEEP (5) / DEBUG_TEXT (56) / [BREAK] (171) / [DEBUG_ME] (236):
                // record debug/diagnostic marker and advance cleanly without stalling.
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
            125 => {
                // MODEL_STOPANIM (mafia-re 2a0d9f5 game/mission/C_program.cpp:5153-5162):
                // stops slot-0 animation on `frame_regs[p[0]]` when it is a model.
                let reg = self.value_at(state)?;
                if let Some(frame) = self.frame_operand("MODEL_STOPANIM", reg)? {
                    self.backend
                        .lookup_world()
                        .and_then(|world| world.stop_model_anim(frame))
                        .map_err(RuntimeError::Lookup)?;
                    self.effect(state, RuntimeEffect::ModelStopAnim(frame))?;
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
                if let Some(&ret) = self.gosub_stack.last() {
                    let is_event = ret & 0x8000 != 0;
                    let back_in_time = ret & 0x4000 != 0;
                    if is_event {
                        self.end_entity_event()?;
                    }
                    self.gosub_stack.pop();
                    self.flags.entity_command_state = None;
                    let target = ret & 0x3FFF;
                    // Native does NextCommand(NULL) (prev=cur, command_time=0, cur++)
                    // then cur=ret, then optional time restore and stop_at_return.
                    // We model the same: last_pc becomes RETURN's PC, command_time
                    // cleared, cur set to target, then LeaveCompactBlock check.
                    *self.last_pc = state.program_counter;
                    *self.elapsed = 0;
                    *self.command_time = 0;
                    state.program_counter = target;
                    // EVENT_USE_CB can set the time bit on a nested ordinary
                    // GOSUB too (mafia-re 2a0d9f5 game/mission/C_program.cpp:3094-3110).
                    if back_in_time && !self.leave_compact_block(state, false) {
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
                // Fresh programs have no saved code. ClearAfterEnd still parks
                // the owner (mafia-re 2a0d9f5 game/mission/C_program.cpp:2781-2795).
                if let Some(actor) = *self.owner {
                    self.backend
                        .set_actor_act_state(actor, crate::actor_world::ACTSTATE_NONE)
                        .map_err(RuntimeError::Lookup)?;
                }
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
                    let ok = self.set_event_target(state, actor, event_id)?;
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
                // mafia-re 2a0d9f5 game/mission/C_program.cpp:4927-4973.
                // The fade belongs to the HUD, so two scripts cannot start
                // two effects or wind the same fade back on every frame.
                let live_hud = self.backend.script_indicators_mut();
                let interactive = live_hud.is_some();
                if let Some(hud) = live_hud {
                    if !hud.fade_in_out_get_state() {
                        state.continuation = 0;
                        return Ok(None);
                    }
                    if !hud.fade_in_out_is_dark() {
                        hud.fade_in_out(true, 1000, 0);
                        state.continuation = 0;
                        self.effect(
                            state,
                            RuntimeEffect::Presentation(ScriptPresentationCommand::MissionEndSound),
                        )?;
                        return Ok(None);
                    }
                }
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
                if status == 0 && interactive {
                    // The native call blocks inside the menu. Both host
                    // choices tear down the program without another command.
                    state.continuation = 0;
                    advance = Advance::Stay;
                } else if let Some(hud) = self.backend.script_indicators_mut() {
                    hud.fade_in_out(false, 0, 0);
                }
            }
            52 if self.backend.mission_change_blocked() => {
                // mafia-re 2a0d9f5 game/mission/C_program.cpp:3795
                state.continuation = 0;
                advance = Advance::Stay;
            }
            52 => {
                self.effect(state, RuntimeEffect::ChangeMission { owner: *self.owner })?;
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
                // mafia-re 2a0d9f5 game/mission/C_program.cpp:4629-4674.
                // A threshold crossing needs the target's frame, a virtual
                // Hit and fresh HUD reads. Return the lease before the store
                // so that the session owns that whole ordered sequence.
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
                    let target = self.actor_register(actor).ok_or(RuntimeError::Domain(
                        "setproperty actor vanished after its read",
                    ))?;
                    // `!(x < .01)` keeps the original's NaN behaviour.
                    if property == crate::human_actor::HUMAN_PROPERTY_ENERGY
                        && read.energy.partial_cmp(&0.01) != Some(std::cmp::Ordering::Less)
                        && stored < 0.01
                    {
                        if !self.backend.supports_scripted_death() {
                            return Err(RuntimeError::UnsupportedCommand(opcode));
                        }
                        return Err(RuntimeError::EnergyRequiresSession(ScriptEnergyCommand {
                            issuer: self
                                .owner
                                .ok_or(RuntimeError::Domain("missing energy command owner"))?,
                            pc: state.program_counter,
                            target,
                            change: ScriptEnergyChange::SetEnergy {
                                stored_bits: stored.to_bits(),
                            },
                        }));
                    }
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
            139 => self.force_arrest(state)?,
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
            377 => {
                // mafia-re 2a0d9f5 game/mission/C_program.cpp:8350-8366.
                // Beyond the upper bound the factor stays zero. A negative
                // register other than the literal sentinel must not index
                // before the float bank.
                let Some(&ExtendedParameter::Operand(operand)) = instruction
                    .parameter
                    .as_ref()
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain("police speed operand unavailable"));
                };
                let factor =
                    if operand.register == -1 || operand.register < *self.float_count as i32 {
                        self.resolve_float(operand.register, operand.value)?
                    } else {
                        0.0
                    };
                self.backend
                    .ai_police_mut()
                    .ok_or(RuntimeError::Domain("AI police owner unavailable"))?
                    .set_speed_factor(factor);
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
            176..=178 => {
                // GET_PM_CRASHTIME (176, C_program.cpp:5460-5471, GAME 0x49d3e0),
                // GET_PM_FIRETIME (177, C_program.cpp:5887-5899, GAME 0x49d420), and
                // GET_PM_NUMPREDATORS (178, C_program.cpp:6212-6227, PocetNasranych).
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
                            let effect = match opcode {
                                176 => RuntimeEffect::GetPoliceCrashTime {
                                    human: actor.identity(),
                                    float_register: float_reg as usize,
                                },
                                177 => RuntimeEffect::GetPoliceFireTime {
                                    human: actor.identity(),
                                    float_register: float_reg as usize,
                                },
                                _ => RuntimeEffect::GetPoliceNumPredators {
                                    human: actor.identity(),
                                    float_register: float_reg as usize,
                                },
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
            296 | 306 => {
                let register = self.value_at(state)?;
                if register >= 0 && register < *self.float_count as i32 {
                    let query = if opcode == 296 {
                        PlayerPoliceQuery::RecentlySeen
                    } else {
                        PlayerPoliceQuery::PoliceItch
                    };
                    let result = self.backend.player_police_query(query)?;
                    let slot = self
                        .floats
                        .as_mut()
                        .and_then(|bank| bank.get_mut(register as usize))
                        .ok_or(RuntimeError::Domain("police query float slot unavailable"))?;
                    *slot = if result { 1.0 } else { 0.0 };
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
            207 => {
                // WEATHER_RESET (mafia-re 2a0d9f5 game/mission/C_program.cpp:6064).
                self.effect(state, RuntimeEffect::WeatherReset)?;
            }
            208 => {
                // WEATHER_SETPARAM (mafia-re 2a0d9f5 game/mission/C_program.cpp:6068-6097).
                let Some(&ExtendedParameter::WeatherSetParam {
                    param,
                    is_float,
                    value_reg,
                    int_value,
                    float_value,
                }) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current weather parameter unavailable",
                    ));
                };
                let value_bits = if value_reg == -1 {
                    Some(if is_float {
                        float_value.to_bits()
                    } else {
                        int_value as u32
                    })
                } else if value_reg >= 0 && (*self.float_count as i32) > value_reg {
                    let f = self.resolve_float(value_reg, 0.0)?;
                    Some(if is_float {
                        f.to_bits()
                    } else if f.is_finite() {
                        (f as i32) as u32
                    } else {
                        0
                    })
                } else {
                    None
                };
                if let Some(value_bits) = value_bits {
                    self.effect(state, RuntimeEffect::WeatherSetParam { param, value_bits })?;
                }
            }
            233 | 299 => {
                // GETACTORFRAME (233, C_program.cpp:6520): p[0] = actor_reg, p[1] = frame_reg.
                // GETFRAMEFROMACTOR (299, C_program.cpp:7407): p[0] = frame_reg, p[1] = actor_reg.
                let [p0, p1] = self.pair_ints(state)?;
                let (actor_reg, frame_reg) = if opcode == 233 { (p0, p1) } else { (p1, p0) };
                if actor_reg >= 0
                    && (*self.actor_count as i32) > actor_reg
                    && frame_reg >= 0
                    && (*self.frame_count as i32) > frame_reg
                {
                    if let Some(actor) = self.actor_register(actor_reg) {
                        let frame = self
                            .backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .actor_frame(actor)
                            .map_err(RuntimeError::Lookup)?;
                        let slot = self
                            .frames
                            .as_deref_mut()
                            .and_then(|bank| bank.get_mut(frame_reg as usize))
                            .ok_or(RuntimeError::Domain("frame register bank unavailable"))?;
                        *slot = match frame {
                            Some(id) => RuntimeReferenceSlot::Reference(id),
                            None => RuntimeReferenceSlot::Empty,
                        };
                    }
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
            360 => {
                // DOOR_GETSTATE (mafia-re 2a0d9f5 game/mission/C_program.cpp:8137-8146).
                let [actor_reg, float_reg] = self.pair_ints(state)?;
                if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    if let Some(actor) = self.actor_register(actor_reg) {
                        if let Some(door_state) = self.backend.script_door_state(actor)? {
                            if float_reg >= 0 && (*self.float_count as i32) > float_reg {
                                let slot = self
                                    .floats
                                    .as_deref_mut()
                                    .and_then(|bank| bank.get_mut(float_reg as usize))
                                    .ok_or(RuntimeError::Domain(
                                        "door state float register unavailable",
                                    ))?;
                                *slot = door_state as f32;
                                crate::native_precision::record_binary32_store(
                                    door_state as f64,
                                    *slot,
                                );
                            }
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
            250 => {
                // mafia-re 2a0d9f5 game/mission/C_program.cpp:6690-6712.
                let [frame_reg, float_reg] = self.pair_ints(state)?;
                if let Some(frame) = self.frame_operand("FRM_SETPOS", frame_reg)? {
                    if float_reg >= 0
                        && float_reg
                            .checked_add(2)
                            .is_some_and(|last| last < *self.float_count as i32)
                    {
                        let idx = float_reg as usize;
                        let pos = self
                            .floats
                            .as_deref()
                            .and_then(|bank| bank.get(idx..idx + 3))
                            .ok_or(RuntimeError::Domain("FRM_SETPOS float bank unavailable"))?;
                        let pos_bits = [pos[0], pos[1], pos[2]].map(f32::to_bits);
                        self.effect(state, RuntimeEffect::FrameSetPos { frame, pos_bits })?;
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
                // Original CMD_MODEL_PLAYANIM (mafia-re 2a0d9f5
                // game/mission/C_program.cpp:5134-5152, dispatching
                // C_program::Process GAME 0x46d3b0):
                // if (reg >= 0 && reg < num_frame_regs && frame_regs[reg])
                //   anim_cache.Create(name); SetAnimation; AddAnimModel;
                let Some(&ExtendedParameter::ModelPlayAnim { register, .. }) = self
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
                if let Some(frame) = self.frame_operand("MODEL_PLAYANIM", register)? {
                    self.effect(
                        state,
                        RuntimeEffect::Presentation(ScriptPresentationCommand::ModelPlayAnim(
                            frame,
                        )),
                    )?;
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
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:7916-7942.
            189 | 190 => {
                let [stream, position] = self.pair_ints(state)?;
                let valid = 0..*self.float_count as i32;
                if valid.contains(&stream) && valid.contains(&position) {
                    let bank = self.floats.as_deref().ok_or(RuntimeError::Domain(
                        "stream position float bank unavailable",
                    ))?;
                    let read = |reg: i32| {
                        bank.get(reg as usize)
                            .copied()
                            .map(ftol_low_word)
                            .ok_or(RuntimeError::Domain("stream position register unavailable"))
                    };
                    let handle = read(stream)?;
                    let command = if opcode == 189 {
                        ScriptFilmCommand::SetPosition {
                            handle,
                            position_ms: read(position)? as u32,
                        }
                    } else {
                        ScriptFilmCommand::GetPosition {
                            handle,
                            register: position as usize,
                        }
                    };
                    self.effect(state, RuntimeEffect::Film(command))?;
                }
            }
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:7749-7764.
            335 => {
                let register = self.value_at(state)?;
                if (0..*self.float_count as i32).contains(&register) {
                    let handle = self
                        .floats
                        .as_deref()
                        .and_then(|bank| bank.get(register as usize))
                        .copied()
                        .ok_or(RuntimeError::Domain("SETFILMMUSIC register unavailable"))?;
                    let command = ScriptFilmCommand::SetMusic(ftol_low_word(handle));
                    self.effect(state, RuntimeEffect::Film(command))?;
                }
            }
            336 => {
                let [register, index] = self.pair_ints(state)?;
                if (0..*self.float_count as i32).contains(&register) {
                    let command = ScriptFilmCommand::GetMusic {
                        register: register as usize,
                        index,
                    };
                    self.effect(state, RuntimeEffect::Film(command))?;
                }
            }
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:8045-8048.
            351 => self.effect(state, RuntimeEffect::Film(ScriptFilmCommand::Credits))?,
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
                if !self.dispatch_sound_fade(state)? {
                    return Ok(None);
                }
            }
            68 => {
                // mafia-re 2a0d9f5 game/mission/C_program.cpp:4059.
                // LoadDiffData needs the world, caches and actor factory
                // together, before this instruction's NextCommand.
                if self.vtable == ProgramVtable::Detector
                    && self.backend.supports_difference_loading()
                {
                    let issuer = self
                        .owner
                        .ok_or(RuntimeError::Domain("LOADDIFFERENCES missing detector"))?;
                    return Err(RuntimeError::LoadDifferencesRequiresSession(
                        ScriptLoadDifferences {
                            issuer,
                            pc: state.program_counter,
                        },
                    ));
                }
                let FlowParameter::QuotedName(Some(raw_path)) = self.flow_payload(state)? else {
                    return Err(RuntimeError::Domain(
                        "current loaddifferences path unavailable",
                    ));
                };
                let mut path = [0u8; 64];
                let path_len = raw_path.len();
                if path_len > path.len() {
                    return Err(RuntimeError::Domain(
                        "LOADDIFFERENCES path exceeds effect capacity",
                    ));
                }
                path[..path_len].copy_from_slice(&raw_path);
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
            357 if self.backend.supports_recording_session() => {
                // mafia-re 2a0d9f5 game/mission/C_program.cpp:8112-8115.
                self.effect(state, RuntimeEffect::PlayAviIntro)?;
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
            49 => {
                // mafia-re 2a0d9f5 game/mission/C_program.cpp:3767-3775.
                // The session reads this actor's world position before the
                // common NextCommand tail. No actor register is involved.
                let source = self
                    .owner
                    .ok_or(RuntimeError::Domain("EXPLOSION requires a program actor"))?;
                let Some(&ExtendedParameter::FloatPair(range, power)) = instruction
                    .parameter
                    .as_ref()
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain("EXPLOSION parameters unavailable"));
                };
                return Err(RuntimeError::ExplosionRequiresSession(ScriptExplosion {
                    source,
                    pc: state.program_counter,
                    range_bits: range.to_bits(),
                    power_bits: power.to_bits(),
                }));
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
            83 => self.dispatch_human_look_to_frame(state)?,
            58
            | 106
            | 107
            | 140
            | 169
            | 193..=199
            | 214
            | 238
            | 303
            | 304
            | 315
            | 330
            | 331
            | 337
            | 343
            | 348
            | 363
            | 376
            | 381
            | 387
            | 392 => {
                self.vehicle_command(state, opcode)?;
            }
            325 => self.dispatch_sound_get_volume(state)?,
            345 => self.dispatch_human_throw_grenade(state)?,
            379 => self.dispatch_npc_shutup(state)?,
            382 => self.dispatch_enemy_get_hostile_state(state)?,
            383 => self.dispatch_human_shutup(state)?,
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
            212 => self.angle_between_actors(state)?,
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
            168 => {
                // mafia-re 2a0d9f5 game/mission/C_program.cpp:5625-5638.
                // An invalid destination still starts the race, with no writeback.
                let index = self.value_at(state)? as u32;
                let output = (index < *self.float_count).then_some(index);
                match self
                    .backend
                    .poll_mission_race(*self.owner, state.program_counter, output)?
                {
                    MissionRacePoll::Waiting => {
                        state.continuation = 0;
                        advance = Advance::Stay;
                    }
                    MissionRacePoll::Finished => {}
                    MissionRacePoll::Write { register, result } => {
                        let value = self
                            .floats
                            .as_deref_mut()
                            .and_then(|bank| bank.get_mut(register as usize))
                            .ok_or(RuntimeError::Domain("race result bank was released"))?;
                        *value = result as f32;
                    }
                }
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
                // mafia-re 2a0d9f5 game/mission/C_program.cpp:4518-4525.
                let value = self.value_at(state)?;
                self.backend.script_player_controls(value != 0)?;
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
                // mafia-re 2a0d9f5 game/mission/C_program.cpp:5374-5380.
                // ISCARUSABLE stores 1.0 or 0.0. A missing register or
                // resolved non-car leaves the destination unchanged.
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
            151 | 152 | 215 | 216 => {
                // mafia-re 2a0d9f5 game/mission/C_program.cpp:5436-5474.
                use ScriptStackCommand::*;
                if let Some(actor) = self.actor_register(self.value_at(state)?) {
                    let command = match opcode {
                        151 => PushInventory(actor),
                        152 => PopInventory(actor),
                        215 => PushCharacter(actor),
                        216 if self.backend.supports_scripted_death() => {
                            return Err(RuntimeError::EnergyRequiresSession(ScriptEnergyCommand {
                                issuer: self
                                    .owner
                                    .ok_or(RuntimeError::Domain("missing character pop owner"))?,
                                pc: state.program_counter,
                                target: actor,
                                change: ScriptEnergyChange::PopCharacter,
                            }));
                        }
                        216 => PopCharacter(actor),
                        _ => unreachable!(),
                    };
                    self.effect(state, RuntimeEffect::MissionStack(command))?;
                }
            }
            339 | 340 => {
                // mafia-re 2a0d9f5 game/mission/C_program.cpp:7879-7894.
                let reg = self.value_at(state)?;
                if reg >= 0 && (reg as u32) < *self.float_count {
                    let command = if opcode == 339 {
                        ScriptStackCommand::PushFloat(reg as usize)
                    } else {
                        ScriptStackCommand::PopFloat(reg as usize)
                    };
                    self.effect(state, RuntimeEffect::MissionStack(command))?;
                }
            }
            112 | 115 | 117 => {
                // mafia-re 2a0d9f5 game/mission/C_program.cpp:4838-4867,4977-4992.
                // A wrong actor type keeps the binding. A null register
                // clears it, with the original horn-to-fire quirk.
                use GameScriptEvent::{PlayerFire, PlayerHorn, Timeout};
                let [register, event] = self.pair_ints(state)?;
                let recipient = self.actor_register(register);
                let kind = match (opcode, recipient) {
                    (112, _) => Timeout,
                    (117, Some(_)) => PlayerHorn,
                    _ => PlayerFire,
                };
                match recipient {
                    None => self.effect(state, RuntimeEffect::RegisterEvent(kind, None, 0))?,
                    Some(actor)
                        if self
                            .backend
                            .lookup_world()
                            .map_err(RuntimeError::Lookup)?
                            .has_event_program_type(actor)
                            .map_err(RuntimeError::Lookup)? =>
                    {
                        self.effect(
                            state,
                            RuntimeEffect::RegisterEvent(kind, Some(actor), event),
                        )?;
                    }
                    Some(_) => {}
                }
            }
            204 => {
                let register = self.value_at(state)?;
                if let Some(actor) = self.actor_register(register) {
                    self.backend
                        .lookup_world()
                        .map_err(RuntimeError::Lookup)?
                        .force_human_fall(actor)
                        .map_err(RuntimeError::Lookup)?;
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
            31 => {
                // SETLMLEVEL (mafia-re game/mission/C_program.cpp:3600-3617):
                // p[0] = frame_reg (visual lit object or sector), p[1] = lightmap level.
                let [frame_reg, level] = self.pair_ints(state)?;
                if let Some(frame) = self.frame_operand("SETLMLEVEL", frame_reg)? {
                    self.effect(state, RuntimeEffect::SetLmLevel { frame, level })?;
                }
            }
            104 => {
                // DISABLECOLLS (mafia-re game/mission/C_program.cpp:4675-4687):
                // scalar frame register whose collision headers get COLLHF_DISABLED.
                let reg = self.value_at(state)?;
                if let Some(frame) = self.frame_operand("DISABLECOLLS", reg)? {
                    self.effect(state, RuntimeEffect::DisableColls { frame })?;
                }
            }
            116 => {
                // FINDNEARACTOR (mafia-re game/mission/C_program.cpp:4895-4924):
                // p[0] = source actor reg, p[1] = dest actor reg, p[2] = ACTOR_* type code.
                let words = self.current_remaining_words(state)?;
                let [Some(src_reg), Some(dst_reg), Some(actor_type)] = words[..] else {
                    return Err(RuntimeError::Domain(
                        "FINDNEARACTOR requires three parameters",
                    ));
                };
                let act_count = *self.actor_count as i32;
                if src_reg >= 0 && src_reg < act_count && dst_reg >= 0 && dst_reg < act_count {
                    if let Some(source) = self.actor_register(src_reg) {
                        let found =
                            self.backend
                                .script_find_near_actor(source, actor_type, *self.owner)?;
                        let slot = self
                            .actors
                            .as_deref_mut()
                            .and_then(|bank| bank.get_mut(dst_reg as usize))
                            .ok_or(RuntimeError::Domain(
                                "FINDNEARACTOR destination actor bank unavailable",
                            ))?;
                        *slot = found
                            .map_or(RuntimeReferenceSlot::Empty, RuntimeReferenceSlot::Reference);
                    }
                }
            }
            123 => {
                // WINGMAN_DELINDICATOR (mafia-re game/mission/C_program.cpp:5072-5097):
                // p[0] = actor reg (human), p[1] = HUD wingman slot (0..=3).
                let [actor_reg, slot] = self.pair_ints(state)?;
                if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    if let Some(actor) = self.actor_register(actor_reg) {
                        self.effect(state, RuntimeEffect::WingmanDelIndicator { actor, slot })?;
                    }
                }
            }
            128 => {
                // HUMAN_CHANGEMODEL (mafia-re game/mission/C_program.cpp:5164-5172):
                // S_name_params: actor register + quoted model filename.
                let Some(&ExtendedParameter::HumanChangeModel {
                    register,
                    name: full_name,
                    name_len: full_len,
                }) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current human_changemodel parameter unavailable",
                    ));
                };
                if register >= 0 && (*self.actor_count as i32) > register {
                    if let Some(actor) = self.actor_register(register) {
                        let mut name = [0u8; 48];
                        let copy_len = (full_len as usize).min(name.len());
                        name[..copy_len].copy_from_slice(&full_name[..copy_len]);
                        self.effect(
                            state,
                            RuntimeEffect::HumanChangeModel {
                                actor,
                                name,
                                name_len: copy_len as u8,
                            },
                        )?;
                    }
                }
            }
            131 => {
                // HUMAN_DEATH (mafia-re game/mission/C_program.cpp:5187-5195):
                // scalar actor reg -> DeathActorAdd(actor).
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.actor_count as i32) > reg {
                    if let Some(actor) = self.actor_register(reg) {
                        self.effect(state, RuntimeEffect::HumanDeath { actor })?;
                    }
                }
            }
            148 => {
                // CAR_SETSPEED (mafia-re game/mission/C_program.cpp:6178-6195):
                // S_int_float_params: car actor reg + speed in km/h (divided by 3.6f -> m/s).
                let Some(&ExtendedParameter::CarSetSpeed {
                    actor_reg,
                    speed_kmh,
                }) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current car_setspeed parameter unavailable",
                    ));
                };
                if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    if let Some(car) = self.actor_register(actor_reg) {
                        self.effect(
                            state,
                            RuntimeEffect::CarSetSpeed {
                                car,
                                speed_mps_bits: (speed_kmh / 3.6).to_bits(),
                            },
                        )?;
                    }
                }
            }
            170 => {
                // HUMAN_FROMCAR (mafia-re game/mission/C_program.cpp:5647-5670):
                // p[0] = human actor reg, p[1] = destination exit frame reg.
                let [actor_reg, frame_reg] = self.pair_ints(state)?;
                if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    if let Some(human) = self.actor_register(actor_reg) {
                        if let Some(frame) = self.frame_operand("HUMAN_FROMCAR", frame_reg)? {
                            self.effect(state, RuntimeEffect::HumanFromCar { human, frame })?;
                        }
                    }
                }
            }
            191 => {
                // SETTANKHITCOUNT (mafia-re game/mission/C_program.cpp:5852-5859):
                // p[0] = car actor reg, p[1] = tank hit count.
                let [actor_reg, count] = self.pair_ints(state)?;
                if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    if let Some(car) = self.actor_register(actor_reg) {
                        self.effect(state, RuntimeEffect::SetTankHitCount { car, count })?;
                    }
                }
            }
            206 => {
                // DESTROY_PHYSICALOBJECT (mafia-re game/mission/C_program.cpp:7480-7497):
                // scalar frame reg identifying temporary ACTOR_PUBLIC_PHYSICS to remove.
                let reg = self.value_at(state)?;
                if let Some(frame) = self.frame_operand("DESTROY_PHYSICALOBJECT", reg)? {
                    self.effect(state, RuntimeEffect::DestroyPhysicalObject { frame })?;
                }
            }
            224 => {
                // HUMAN_STOPTALK (mafia-re game/mission/C_program.cpp:6374-6384):
                // scalar human actor reg -> DeathHumanTalk(human).
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.actor_count as i32) > reg {
                    if let Some(actor) = self.actor_register(reg) {
                        self.effect(state, RuntimeEffect::HumanStopTalk { actor })?;
                    }
                }
            }
            235 => {
                // CARDAMAGEVISIBLE (mafia-re game/mission/C_program.cpp:6542-6556):
                // scalar flag toggling player car damage HUD visibility.
                let on = self.value_at(state)?;
                self.effect(state, RuntimeEffect::CarDamageVisible(on != 0))?;
            }
            249 | 256 => {
                // FRM_GETPOS (249, C_program.cpp:6674-6689) and
                // FRM_GETWORLDPOS (256, C_program.cpp:7324-7334):
                // p[0] = frame reg, p[1] = start of 3 consecutive float regs [x, y, z].
                let [frame_reg, float_reg] = self.pair_ints(state)?;
                let op_name = if opcode == 249 {
                    "FRM_GETPOS"
                } else {
                    "FRM_GETWORLDPOS"
                };
                if let Some(frame) = self.frame_operand(op_name, frame_reg)? {
                    if float_reg >= 0
                        && float_reg
                            .checked_add(2)
                            .is_some_and(|last| last < *self.float_count as i32)
                    {
                        let pos = if opcode == 249 {
                            self.backend.script_frame_local_pos(frame)?
                        } else {
                            self.backend.script_frame_world_pos(frame)?
                        };
                        let idx = float_reg as usize;
                        let dst = self
                            .floats
                            .as_deref_mut()
                            .and_then(|bank| bank.get_mut(idx..idx + 3))
                            .ok_or(RuntimeError::Domain(
                                "frame position float bank unavailable",
                            ))?;
                        dst.copy_from_slice(&pos);
                    }
                }
            }
            323 => {
                // ISPOINTINAREA (mafia-re game/mission/C_program.cpp:7637-7655):
                // p[0] = point float reg (3 floats), p[1] = area frame reg, p[2] = result float reg.
                let words = self.current_remaining_words(state)?;
                let [Some(point_reg), Some(frame_reg), Some(result_reg)] = words[..] else {
                    return Err(RuntimeError::Domain(
                        "ISPOINTINAREA requires three registers",
                    ));
                };
                let flt_count = *self.float_count as i32;
                if point_reg >= 0
                    && point_reg
                        .checked_add(2)
                        .is_some_and(|last| last < flt_count)
                    && result_reg >= 0
                    && result_reg < flt_count
                {
                    if let Some(frame) = self.frame_operand("ISPOINTINAREA", frame_reg)? {
                        let idx = point_reg as usize;
                        let point = {
                            let bank = self.floats.as_deref().ok_or(RuntimeError::Domain(
                                "ISPOINTINAREA float bank unavailable",
                            ))?;
                            [bank[idx], bank[idx + 1], bank[idx + 2]]
                        };
                        if let Some(inside) = self.backend.script_is_point_in_area(frame, point)? {
                            let slot = self
                                .floats
                                .as_deref_mut()
                                .and_then(|bank| bank.get_mut(result_reg as usize))
                                .ok_or(RuntimeError::Domain(
                                    "ISPOINTINAREA result register unavailable",
                                ))?;
                            *slot = if inside { 1.0 } else { 0.0 };
                        }
                    }
                }
            }
            324 => {
                // GETACTIVECAMERA (mafia-re game/mission/C_program.cpp:7598-7605):
                // scalar frame reg <- act_mission->GetScene()->GetActiveCamera().
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.frame_count as i32) > reg {
                    let camera = self.backend.script_active_camera()?;
                    let slot = self
                        .frames
                        .as_deref_mut()
                        .and_then(|bank| bank.get_mut(reg as usize))
                        .ok_or(RuntimeError::Domain(
                            "GETACTIVECAMERA frame bank unavailable",
                        ))?;
                    *slot =
                        camera.map_or(RuntimeReferenceSlot::Empty, RuntimeReferenceSlot::Reference);
                }
            }
            385 => {
                // GROUP_DISBAND (mafia-re game/mission/C_program.cpp:8430-8503):
                // p[0] = float reg holding AI group ID (unsigned bounds check).
                let words = self.current_remaining_words(state)?;
                let Some(reg) = words.first().copied().flatten() else {
                    return Err(RuntimeError::Domain(
                        "GROUP_DISBAND group register unavailable",
                    ));
                };
                if (reg as u32) < *self.float_count {
                    let raw = self
                        .floats
                        .as_deref()
                        .and_then(|bank| bank.get(reg as usize).copied())
                        .unwrap_or(0.0);
                    let group_id = if raw.is_finite() && raw >= 0.0 {
                        raw as u32
                    } else {
                        0
                    };
                    self.effect(state, RuntimeEffect::GroupDisband { group_id })?;
                }
            }
            16 => {
                // FRM_ISON (mafia-re game/mission/C_program.cpp:8602-8612):
                // p[0] = frame reg, p[1] = float reg (null frame leaves dst untouched).
                let [frame_reg, float_reg] = self.pair_ints(state)?;
                if let Some(frame) = self.frame_operand("FRM_ISON", frame_reg)? {
                    if float_reg >= 0 && (*self.float_count as i32) > float_reg {
                        let on = self.backend.script_frame_is_on(frame)?;
                        let slot = self
                            .floats
                            .as_deref_mut()
                            .and_then(|bank| bank.get_mut(float_reg as usize))
                            .ok_or(RuntimeError::Domain("FRM_ISON float bank unavailable"))?;
                        *slot = if on { 1.0 } else { 0.0 };
                    }
                }
            }
            53 => {
                // CAMERA_SETSWING (mafia-re game/mission/C_program.cpp:1452-1462, 3848-3859):
                // on != 0 requires frame_reg in bounds; on == 0 needs no frame.
                let Some(&ExtendedParameter::CameraSetSwing {
                    on,
                    swing,
                    frame_reg,
                }) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current camera_setswing parameter unavailable",
                    ));
                };
                let frame_in_range = frame_reg >= 0 && (*self.frame_count as i32) > frame_reg;
                if frame_in_range || on == 0 {
                    let target = if frame_in_range {
                        self.frame_register(frame_reg)
                            .map_or(SetpieceTarget::None, SetpieceTarget::Frame)
                    } else {
                        SetpieceTarget::None
                    };
                    self.effect(
                        state,
                        RuntimeEffect::SetpieceOp {
                            op: SetpieceOpKind::CameraSetSwing,
                            target,
                            arg0: i32::from(on != 0),
                            arg1: 0,
                            arg2_bits: (swing * 0.01f32).to_bits(),
                        },
                    )?;
                }
            }
            54 => {
                // AIRPLANE_START (mafia-re game/mission/C_program.cpp:1463-1472, 3860-3872):
                // value1 = actor reg, value2 = mode, value = speed in km/h (converted to m/s).
                let Some(&ExtendedParameter::IntIntFloat {
                    value1: actor_reg,
                    value2: mode,
                    value: speed_kmh,
                }) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current airplane_start parameter unavailable",
                    ));
                };
                if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    if let Some(plane) = self.actor_register(actor_reg) {
                        self.effect(
                            state,
                            RuntimeEffect::SetpieceOp {
                                op: SetpieceOpKind::AirplaneStart,
                                target: SetpieceTarget::Actor(plane),
                                arg0: mode,
                                arg1: 0,
                                arg2_bits: (speed_kmh / 3.6f32).to_bits(),
                            },
                        )?;
                    }
                }
            }
            55 => {
                // AIRPLANE_START2 (mafia-re game/mission/C_program.cpp:5540-5547):
                // scalar actor reg -> ((C_airplane *)actor)->Start2().
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.actor_count as i32) > reg {
                    if let Some(plane) = self.actor_register(reg) {
                        self.effect(
                            state,
                            RuntimeEffect::SetpieceOp {
                                op: SetpieceOpKind::AirplaneStart2,
                                target: SetpieceTarget::Actor(plane),
                                arg0: 0,
                                arg1: 0,
                                arg2_bits: 0,
                            },
                        )?;
                    }
                }
            }
            141 => {
                // CAR_SETDOOROPEN (mafia-re game/mission/C_program.cpp:1463-1472, 5337-5355):
                // value1 = car actor reg, value2 = seat index (>= 0),
                // value = open percentage (* 0.01f, clamped to [0.0, 1.0]).
                let Some(&ExtendedParameter::IntIntFloat {
                    value1: actor_reg,
                    value2: seat,
                    value: open_pct,
                }) = self
                    .instructions
                    .active()
                    .get(state.program_counter as usize)
                    .and_then(|instruction| instruction.parameter.as_ref())
                    .and_then(InstructionParameter::extended_parameter)
                else {
                    return Err(RuntimeError::Domain(
                        "current car_setdooropen parameter unavailable",
                    ));
                };
                if seat >= 0 && actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    if let Some(car) = self.actor_register(actor_reg) {
                        let open = (open_pct * 0.01f32).clamp(0.0, 1.0);
                        self.effect(
                            state,
                            RuntimeEffect::SetpieceOp {
                                op: SetpieceOpKind::CarSetDoorOpen,
                                target: SetpieceTarget::Actor(car),
                                arg0: seat,
                                arg1: 0,
                                arg2_bits: open.to_bits(),
                            },
                        )?;
                    }
                }
            }
            145 => {
                // AIRPLANE_ISDESTROYED (mafia-re game/mission/C_program.cpp:5383-5390):
                // p[0] = airplane actor reg, p[1] = float reg.
                let [actor_reg, float_reg] = self.pair_ints(state)?;
                if actor_reg >= 0
                    && (*self.actor_count as i32) > actor_reg
                    && float_reg >= 0
                    && (*self.float_count as i32) > float_reg
                {
                    if let Some(actor) = self.actor_register(actor_reg) {
                        if let Some(destroyed) = self.backend.script_airplane_is_destroyed(actor)? {
                            let slot = self
                                .floats
                                .as_deref_mut()
                                .and_then(|bank| bank.get_mut(float_reg as usize))
                                .ok_or(RuntimeError::Domain(
                                    "AIRPLANE_ISDESTROYED float bank unavailable",
                                ))?;
                            *slot = if destroyed { 1.0 } else { 0.0 };
                        }
                    }
                }
            }
            160 => {
                // WAGON_SETEVENT (mafia-re game/mission/C_program.cpp:5548-5555):
                // p[0] = wagon actor reg, p[1] = event id; binds to calling program `this`.
                let [actor_reg, event_id] = self.pair_ints(state)?;
                if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    if let Some(wagon) = self.actor_register(actor_reg) {
                        let target = match *self.owner {
                            Some(owner) => SetpieceTarget::ActorPair(wagon, owner),
                            None => SetpieceTarget::Actor(wagon),
                        };
                        self.effect(
                            state,
                            RuntimeEffect::SetpieceOp {
                                op: SetpieceOpKind::WagonSetEvent,
                                target,
                                arg0: event_id,
                                arg1: 0,
                                arg2_bits: 0,
                            },
                        )?;
                    }
                }
            }
            161 => {
                // WAGON_GETLASTNODE (mafia-re game/mission/C_program.cpp:5556-5564):
                // p[0] = wagon actor reg, p[1] = float reg.
                let [actor_reg, float_reg] = self.pair_ints(state)?;
                if actor_reg >= 0
                    && (*self.actor_count as i32) > actor_reg
                    && float_reg >= 0
                    && (*self.float_count as i32) > float_reg
                {
                    if let Some(actor) = self.actor_register(actor_reg) {
                        if let Some(node) = self.backend.script_wagon_last_node(actor)? {
                            let slot = self
                                .floats
                                .as_deref_mut()
                                .and_then(|bank| bank.get_mut(float_reg as usize))
                                .ok_or(RuntimeError::Domain(
                                    "WAGON_GETLASTNODE float bank unavailable",
                                ))?;
                            *slot = node as f32;
                        }
                    }
                }
            }
            162 => {
                // CAR_SETSPECCOLL (mafia-re game/mission/C_program.cpp:5565-5590):
                // p[0] = car actor reg, p[1] = enable flag.
                let [actor_reg, enable] = self.pair_ints(state)?;
                if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    if let Some(car) = self.actor_register(actor_reg) {
                        self.effect(
                            state,
                            RuntimeEffect::SetpieceOp {
                                op: SetpieceOpKind::CarSetSpecColl,
                                target: SetpieceTarget::Actor(car),
                                arg0: i32::from(enable != 0),
                                arg1: 0,
                                arg2_bits: 0,
                            },
                        )?;
                    }
                }
            }
            173 => {
                // SETMODELTOCAR (mafia-re game/mission/C_program.cpp:5679-5697):
                // scalar frame reg identifying a FRAME_MODEL parented to a car model.
                let reg = self.value_at(state)?;
                if let Some(frame) = self.frame_operand("SETMODELTOCAR", reg)? {
                    self.effect(
                        state,
                        RuntimeEffect::SetpieceOp {
                            op: SetpieceOpKind::SetModelToCar,
                            target: SetpieceTarget::Frame(frame),
                            arg0: 0,
                            arg1: 0,
                            arg2_bits: 0,
                        },
                    )?;
                }
            }
            203 => {
                // CAR_INWATER (mafia-re game/mission/C_program.cpp:6010-6018):
                // p[0] = car actor reg, p[1] = float reg.
                let [actor_reg, float_reg] = self.pair_ints(state)?;
                if actor_reg >= 0
                    && (*self.actor_count as i32) > actor_reg
                    && float_reg >= 0
                    && (*self.float_count as i32) > float_reg
                {
                    if let Some(car) = self.actor_register(actor_reg) {
                        if let Some(in_water) = self.backend.script_car_in_water(car)? {
                            let slot = self
                                .floats
                                .as_deref_mut()
                                .and_then(|bank| bank.get_mut(float_reg as usize))
                                .ok_or(RuntimeError::Domain(
                                    "CAR_INWATER float bank unavailable",
                                ))?;
                            *slot = if in_water { 1.0 } else { 0.0 };
                        }
                    }
                }
            }
            219 => {
                // ACTOR_DUPLICATE (mafia-re game/mission/C_program.cpp:6246-6300):
                // p[0] = src actor reg, p[1] = dst actor reg, p[2] = plain_actor flag.
                let words = self.current_remaining_words(state)?;
                let [Some(src_reg), Some(dst_reg), Some(plain_flag)] = words[..] else {
                    return Err(RuntimeError::Domain(
                        "ACTOR_DUPLICATE requires three parameters",
                    ));
                };
                let act_count = *self.actor_count as i32;
                if src_reg >= 0 && src_reg < act_count && dst_reg >= 0 && dst_reg < act_count {
                    if let Some(source) = self.actor_register(src_reg) {
                        // Clear destination to NULL first, matching `actor_regs[p[1]] = NULL`.
                        {
                            let slot = self
                                .actors
                                .as_deref_mut()
                                .and_then(|bank| bank.get_mut(dst_reg as usize))
                                .ok_or(RuntimeError::Domain(
                                    "ACTOR_DUPLICATE destination actor bank unavailable",
                                ))?;
                            *slot = RuntimeReferenceSlot::Empty;
                        }
                        let duplicated = self
                            .backend
                            .script_actor_duplicate(source, plain_flag != 0)?;
                        if let Some(new_actor) = duplicated {
                            let slot = self
                                .actors
                                .as_deref_mut()
                                .and_then(|bank| bank.get_mut(dst_reg as usize))
                                .ok_or(RuntimeError::Domain(
                                    "ACTOR_DUPLICATE destination actor bank unavailable",
                                ))?;
                            *slot = RuntimeReferenceSlot::Reference(new_actor);
                        }
                    }
                }
            }
            220 => {
                // ACTOR_DELETE (mafia-re game/mission/C_program.cpp:6301-6308):
                // scalar actor reg -> RemoveTemporaryActor(actor).
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.actor_count as i32) > reg {
                    if let Some(actor) = self.actor_register(reg) {
                        self.effect(
                            state,
                            RuntimeEffect::SetpieceOp {
                                op: SetpieceOpKind::ActorDelete,
                                target: SetpieceTarget::Actor(actor),
                                arg0: 0,
                                arg1: 0,
                                arg2_bits: 0,
                            },
                        )?;
                    }
                }
            }
            222 => {
                // HUMAN_HAVEBOX (mafia-re game/mission/C_program.cpp:1040-1052, 6335-6359):
                // p[0] = human actor reg, p[1] = has_box float reg, p[2] = box_index float reg (-1 if omitted).
                let words = self.current_remaining_words(state)?;
                let [Some(actor_reg), Some(has_box_reg), Some(box_idx_reg)] = words[..] else {
                    return Err(RuntimeError::Domain(
                        "HUMAN_HAVEBOX requires three decoded slots",
                    ));
                };
                if actor_reg >= 0
                    && (*self.actor_count as i32) > actor_reg
                    && has_box_reg >= 0
                    && (*self.float_count as i32) > has_box_reg
                {
                    if let Some(actor) = self.actor_register(actor_reg) {
                        if let Some(carried) = self.backend.script_human_have_box(actor)? {
                            let flt_count = *self.float_count as i32;
                            let bank = self.floats.as_deref_mut().ok_or(RuntimeError::Domain(
                                "HUMAN_HAVEBOX float bank unavailable",
                            ))?;
                            let slot =
                                bank.get_mut(has_box_reg as usize)
                                    .ok_or(RuntimeError::Domain(
                                        "HUMAN_HAVEBOX float register unavailable",
                                    ))?;
                            *slot = if carried.is_some() { 1.0 } else { 0.0 };
                            if box_idx_reg >= 0 && box_idx_reg < flt_count {
                                let idx_slot = bank.get_mut(box_idx_reg as usize).ok_or(
                                    RuntimeError::Domain(
                                        "HUMAN_HAVEBOX index register unavailable",
                                    ),
                                )?;
                                *idx_slot = carried.map_or(-1.0, |idx| idx as f32);
                            }
                        }
                    }
                }
            }
            297 | 298 => {
                // CTRL_READ (297) / CTRL_READEX (298, CONTROLS_PRESSED)
                // (mafia-re game/mission/C_program.cpp:1232-1250, 7379-7406).
                let words = self.current_remaining_words(state)?;
                let [Some(float_reg), Some(ctrl_id)] = words[..] else {
                    return Err(RuntimeError::Domain("CTRL_READ requires two parameters"));
                };
                if float_reg >= 0 && (*self.float_count as i32) > float_reg && ctrl_id >= 0 {
                    let val = self.backend.script_ctrl_read(ctrl_id, opcode == 298)?;
                    let slot = self
                        .floats
                        .as_deref_mut()
                        .and_then(|bank| bank.get_mut(float_reg as usize))
                        .ok_or(RuntimeError::Domain("CTRL_READ float bank unavailable"))?;
                    *slot = val;
                }
            }
            302 => {
                // SETPLAYERWFALLEVENT (mafia-re game/mission/C_program.cpp:4993-5006):
                // p[0] = actor reg, p[1] = event id; null/OOB clears with (NULL, 0).
                let [actor_reg, event_id] = self.pair_ints(state)?;
                let (target, arg0) = if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    match self.actor_register(actor_reg) {
                        Some(actor) => (SetpieceTarget::Actor(actor), event_id),
                        None => (SetpieceTarget::None, 0),
                    }
                } else {
                    (SetpieceTarget::None, 0)
                };
                self.effect(
                    state,
                    RuntimeEffect::SetpieceOp {
                        op: SetpieceOpKind::SetPlayerWFallEvent,
                        target,
                        arg0,
                        arg1: 0,
                        arg2_bits: 0,
                    },
                )?;
            }
            314 => {
                // FRAMEISTELEPHONE (mafia-re game/mission/C_program.cpp:7556-7563):
                // p[0] = frame reg, p[1] = float reg (null frame writes 0.0).
                let [frame_reg, float_reg] = self.pair_ints(state)?;
                if frame_reg >= 0
                    && (*self.frame_count as i32) > frame_reg
                    && float_reg >= 0
                    && (*self.float_count as i32) > float_reg
                {
                    let is_phone = match self.frame_operand("FRAMEISTELEPHONE", frame_reg)? {
                        Some(frame) => self.backend.script_frame_is_telephone(frame)?,
                        None => false,
                    };
                    let slot = self
                        .floats
                        .as_deref_mut()
                        .and_then(|bank| bank.get_mut(float_reg as usize))
                        .ok_or(RuntimeError::Domain(
                            "FRAMEISTELEPHONE float bank unavailable",
                        ))?;
                    *slot = if is_phone { 1.0 } else { 0.0 };
                }
            }
            316 => {
                // BRIDGE_SHUTDOWN (mafia-re game/mission/C_program.cpp:7573-7580):
                // p[0] = bridge actor reg, p[1] = shut_down flag.
                let [actor_reg, shut_down] = self.pair_ints(state)?;
                if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    if let Some(bridge) = self.actor_register(actor_reg) {
                        self.effect(
                            state,
                            RuntimeEffect::SetpieceOp {
                                op: SetpieceOpKind::BridgeShutdown,
                                target: SetpieceTarget::Actor(bridge),
                                arg0: i32::from(shut_down != 0),
                                arg1: 0,
                                arg2_bits: 0,
                            },
                        )?;
                    }
                }
            }
            328 => {
                // CITYCACHING_TICK (mafia-re game/mission/C_program.cpp:7711-7718).
                self.effect(
                    state,
                    RuntimeEffect::SetpieceOp {
                        op: SetpieceOpKind::CityCachingTick,
                        target: SetpieceTarget::None,
                        arg0: 0,
                        arg1: 0,
                        arg2_bits: 0,
                    },
                )?;
            }
            338 => {
                // HUMAN_ENTERTOTRUCK (mafia-re game/mission/C_program.cpp:7859-7878):
                // p[0] = human actor reg, p[1] = truck actor reg, p[2] = enter flag.
                let words = self.current_remaining_words(state)?;
                let [Some(human_reg), Some(truck_reg), Some(enter)] = words[..] else {
                    return Err(RuntimeError::Domain(
                        "HUMAN_ENTERTOTRUCK requires three parameters",
                    ));
                };
                let act_count = *self.actor_count as i32;
                if human_reg >= 0
                    && human_reg < act_count
                    && truck_reg >= 0
                    && truck_reg < act_count
                {
                    if let (Some(human), Some(truck)) = (
                        self.actor_register(human_reg),
                        self.actor_register(truck_reg),
                    ) {
                        self.effect(
                            state,
                            RuntimeEffect::SetpieceOp {
                                op: SetpieceOpKind::HumanEnterToTruck,
                                target: SetpieceTarget::ActorPair(human, truck),
                                arg0: i32::from(enter != 0),
                                arg1: 0,
                                arg2_bits: 0,
                            },
                        )?;
                    }
                }
            }
            341 => {
                // AIRPLANESHOWDAMAGE (mafia-re game/mission/C_program.cpp:7895-7902):
                // p[0] = airplane actor reg, p[1] = show flag.
                let [actor_reg, show] = self.pair_ints(state)?;
                if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    if let Some(plane) = self.actor_register(actor_reg) {
                        self.effect(
                            state,
                            RuntimeEffect::SetpieceOp {
                                op: SetpieceOpKind::AirplaneShowDamage,
                                target: SetpieceTarget::Actor(plane),
                                arg0: i32::from(show != 0),
                                arg1: 0,
                                arg2_bits: 0,
                            },
                        )?;
                    }
                }
            }
            342 => {
                // SETNPCKILLEVENT (mafia-re game/mission/C_program.cpp:1214-1231, 7903-7915):
                // S_event_params: actor_reg, event_id, quoted NPC name pattern.
                let Some(&ExtendedParameter::SetNpcKillEvent {
                    actor_reg,
                    event_id,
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
                        "current setnpckillevent parameter unavailable",
                    ));
                };
                if actor_reg >= 0 && (*self.actor_count as i32) > actor_reg {
                    if let Some(actor) = self.actor_register(actor_reg) {
                        self.effect(
                            state,
                            RuntimeEffect::SetNpcKillEvent {
                                actor,
                                event_id,
                                name,
                                name_len,
                            },
                        )?;
                    }
                }
            }
            368 => {
                // TAXIDRIVER_ENABLE (mafia-re game/mission/C_program.cpp:8228-8234).
                let on = self.value_at(state)?;
                self.effect(
                    state,
                    RuntimeEffect::SetpieceOp {
                        op: SetpieceOpKind::TaxiDriverEnable,
                        target: SetpieceTarget::None,
                        arg0: i32::from(on != 0),
                        arg1: 0,
                        arg2_bits: 0,
                    },
                )?;
            }
            384 => {
                // PUMPER_CANWORK (mafia-re game/mission/C_program.cpp:8504-8511,
                // C_pumper::ScriptCanPump GAME 0x481840): p[0] = pumper id, p[1] = float reg.
                let [pumper_id, float_reg] = self.pair_ints(state)?;
                if float_reg >= 0 && (*self.float_count as i32) > float_reg {
                    let status = self.backend.script_pumper_can_work(pumper_id as u32)?;
                    let slot = self
                        .floats
                        .as_deref_mut()
                        .and_then(|bank| bank.get_mut(float_reg as usize))
                        .ok_or(RuntimeError::Domain(
                            "PUMPER_CANWORK float bank unavailable",
                        ))?;
                    *slot = status as f32;
                }
            }
            390 => {
                // POCZKURVENYCHBEDENCAR (mafia-re game/mission/C_program.cpp:8552-8564):
                // p[0] = car actor reg, p[1] = float reg, p[2] = box group id.
                let words = self.current_remaining_words(state)?;
                let [Some(car_reg), Some(float_reg), Some(group_id)] = words[..] else {
                    return Err(RuntimeError::Domain(
                        "POCZKURVENYCHBEDENCAR requires three parameters",
                    ));
                };
                if float_reg >= 0
                    && (*self.float_count as i32) > float_reg
                    && car_reg >= 0
                    && (*self.actor_count as i32) > car_reg
                {
                    if let Some(car) = self.actor_register(car_reg) {
                        if let Some(count) = self.backend.script_car_box_count(car, group_id)? {
                            let slot = self
                                .floats
                                .as_deref_mut()
                                .and_then(|bank| bank.get_mut(float_reg as usize))
                                .ok_or(RuntimeError::Domain(
                                    "POCZKURVENYCHBEDENCAR float bank unavailable",
                                ))?;
                            *slot = count as f32;
                        }
                    }
                }
            }
            391 => {
                // HUMAN_GETACTANIMID (mafia-re game/mission/C_program.cpp:8580-8593):
                // p[0] = human actor reg, p[1] = float reg.
                let [actor_reg, float_reg] = self.pair_ints(state)?;
                if actor_reg >= 0
                    && (*self.actor_count as i32) > actor_reg
                    && float_reg >= 0
                    && (*self.float_count as i32) > float_reg
                {
                    if let Some(actor) = self.actor_register(actor_reg) {
                        if let Some(anim_id) = self.backend.script_human_act_anim_id(actor)? {
                            let slot = self
                                .floats
                                .as_deref_mut()
                                .and_then(|bank| bank.get_mut(float_reg as usize))
                                .ok_or(RuntimeError::Domain(
                                    "HUMAN_GETACTANIMID float bank unavailable",
                                ))?;
                            *slot = anim_id as f32;
                        }
                    }
                }
            }
            393 => {
                // M7_ZASTAVZKURVENEPOLISE (mafia-re game/mission/C_program.cpp:8642-8645):
                // AIManager.police.ZastavMotorizovaneJednotky().
                self.effect(
                    state,
                    RuntimeEffect::SetpieceOp {
                        op: SetpieceOpKind::M7StopMotorizedPolice,
                        target: SetpieceTarget::None,
                        arg0: 0,
                        arg1: 0,
                        arg2_bits: 0,
                    },
                )?;
            }
            394 => {
                // ISVALIDTAXIPASSENGER (mafia-re game/mission/C_program.cpp:8646-8653):
                // scalar float reg <- IsValidTaxiPassenger() ? 1.0f : 0.0f.
                let reg = self.value_at(state)?;
                if reg >= 0 && (*self.float_count as i32) > reg {
                    let valid = self.backend.script_is_valid_taxi_passenger()?;
                    let slot = self
                        .floats
                        .as_deref_mut()
                        .and_then(|bank| bank.get_mut(reg as usize))
                        .ok_or(RuntimeError::Domain(
                            "ISVALIDTAXIPASSENGER float bank unavailable",
                        ))?;
                    *slot = if valid { 1.0 } else { 0.0 };
                }
            }
            0x1000 | 0x100b | 0x1012 | 0x1014 | 0x1016 => {
                advance = self.dispatch_entity_job(state, opcode)?;
            }
            0x1005..=0x1009 | 0x102f => {
                advance = self.dispatch_entity_action(state, opcode)?;
            }
            0x1001 | 0x1003 | 0x1004 | 0x100d | 0x1013 | 0x1015 | 0x1017 | 0x1018 | 0x1019
            | 0x101a | 0x101b | 0x101c | 0x101d | 0x101e | 0x101f | 0x1020 | 0x1021 | 0x1022
            | 0x1023 | 0x1025 | 0x1026 | 0x102a | 0x102b | 0x102c | 0x1030 | 0x1031 | 0x1034
            | 0x1035 | 0x1036 | 0x1037 | 0x1038 | 0x103a | 0x103b | 0x103c | 0x103d | 0x103e
            | 0x103f => {
                advance = self.dispatch_entity(state, opcode)?;
            }
            0x1000..=0x103f => return Err(RuntimeError::UnsupportedCommand(opcode)),
            opcode => return Err(RuntimeError::UnsupportedCommand(opcode)),
        }
        // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:11710-11720 and
        // game/mission/C_program.cpp:2697-2720,3049-3054. Game.exe RVAs 0x120007-0x12001e,
        // 0x12048d-0x1204d6,0x12322c-0x12323b (REA ev_de8ea02106).
        // Both labelled and sequential NextCommand reset the clock before
        // the entity adds this dispatch's delta. A held PC already counted
        // that delta at entry. Base commands keep their own timing.
        if self.vtable == ProgramVtable::Entity && (0x1000..=0x103f).contains(&opcode) {
            advance = match advance {
                Advance::Next => Advance::EntityNext,
                Advance::Jump(target) => Advance::EntityJump(target),
                other => other,
            };
        }
        advance.apply(state, self.last_pc, self.elapsed, self.command_time, delta);
        Ok(None)
    }

    /// Helper reading a remote reference bank (`frames` or `actors`) matching
    /// `C_program::GetFrameReg` / `GetActorReg` (mafia-re `C_program.cpp:2658-2672`).
    fn read_remote_ref<T: Copy>(
        index: i32,
        count: u32,
        bank: Option<&[RuntimeReferenceSlot<T>]>,
        err: &'static str,
    ) -> Result<Option<T>, RuntimeError> {
        if !(0..count as i32).contains(&index) {
            return Ok(None);
        }
        bank.and_then(|slots| slots.get(index as usize))
            .ok_or(RuntimeError::Domain(err))?
            .reference()
            .map(|value| value.copied())
            .map_err(|_| RuntimeError::Domain(err))
    }

    /// `CMD_GET_REMOTE_FRAME` (`228`, `C_program.cpp:6415-6435`).
    fn get_remote_frame(&mut self, state: &ResetState) -> Result<(), RuntimeError> {
        let words = self.current_remaining_words(state)?;
        let [Some(dst), Some(actor_reg), Some(src)] = words[..] else {
            return Err(RuntimeError::Domain(
                "GET_REMOTE_FRAME requires three registers",
            ));
        };
        if !(0..*self.frame_count as i32).contains(&dst) {
            return Ok(());
        }
        let Some(actor) =
            presentation::reference(actor_reg, *self.actor_count, self.actors.as_deref())?
        else {
            return Ok(());
        };
        let suspended = self.backend.suspended_session_command(actor);
        let value = match self.backend.script_register_source(actor)? {
            ScriptRegisterSource::Unscripted => return Ok(()),
            ScriptRegisterSource::Stored(program) => {
                if suspended.is_none() && program.fresh_init_admitted() {
                    None
                } else {
                    let runtime = program
                        .runtime()
                        .filter(|runtime| {
                            program.phase() == ProgramPhase::Source
                                && match suspended {
                                    Some(call) => call.validate(program).is_ok(),
                                    None => matches!(
                                        runtime.stage,
                                        RuntimeStage::Ready | RuntimeStage::Done
                                    ),
                                }
                        })
                        .ok_or(RuntimeError::Domain(
                            "GET_REMOTE_FRAME source runtime unavailable",
                        ))?;
                    Self::read_remote_ref(
                        src,
                        runtime.fields.frame_count,
                        runtime.fields.frames.as_deref(),
                        "GET_REMOTE_FRAME source storage unavailable",
                    )?
                }
            }
            ScriptRegisterSource::Leased(kind) => {
                if *self.owner != Some(actor) || self.vtable != kind {
                    return Err(RuntimeError::Domain(
                        "GET_REMOTE_FRAME foreign dispatch lease",
                    ));
                }
                Self::read_remote_ref(
                    src,
                    *self.frame_count,
                    self.frames.as_deref(),
                    "GET_REMOTE_FRAME source storage unavailable",
                )?
            }
        };
        let destination = self
            .frames
            .as_deref_mut()
            .and_then(|slots| slots.get_mut(dst as usize))
            .ok_or(RuntimeError::Domain(
                "GET_REMOTE_FRAME destination storage unavailable",
            ))?;
        *destination = value.map_or(RuntimeReferenceSlot::Empty, RuntimeReferenceSlot::Reference);
        Ok(())
    }

    /// `CMD_GET_REMOTE_ACTOR` (`229`, `C_program.cpp:6436-6456`).
    fn get_remote_actor(&mut self, state: &ResetState) -> Result<(), RuntimeError> {
        let words = self.current_remaining_words(state)?;
        let [Some(dst), Some(actor_reg), Some(src)] = words[..] else {
            return Err(RuntimeError::Domain(
                "GET_REMOTE_ACTOR requires three registers",
            ));
        };
        if !(0..*self.actor_count as i32).contains(&dst) {
            return Ok(());
        }
        let Some(actor) =
            presentation::reference(actor_reg, *self.actor_count, self.actors.as_deref())?
        else {
            return Ok(());
        };
        let suspended = self.backend.suspended_session_command(actor);
        let value = match self.backend.script_register_source(actor)? {
            ScriptRegisterSource::Unscripted => return Ok(()),
            ScriptRegisterSource::Stored(program) => {
                if suspended.is_none() && program.fresh_init_admitted() {
                    None
                } else {
                    let runtime = program
                        .runtime()
                        .filter(|runtime| {
                            program.phase() == ProgramPhase::Source
                                && match suspended {
                                    Some(call) => call.validate(program).is_ok(),
                                    None => matches!(
                                        runtime.stage,
                                        RuntimeStage::Ready | RuntimeStage::Done
                                    ),
                                }
                        })
                        .ok_or(RuntimeError::Domain(
                            "GET_REMOTE_ACTOR source runtime unavailable",
                        ))?;
                    Self::read_remote_ref(
                        src,
                        runtime.fields.actor_count,
                        runtime.fields.actors.as_deref(),
                        "GET_REMOTE_ACTOR source storage unavailable",
                    )?
                }
            }
            ScriptRegisterSource::Leased(kind) => {
                if *self.owner != Some(actor) || self.vtable != kind {
                    return Err(RuntimeError::Domain(
                        "GET_REMOTE_ACTOR foreign dispatch lease",
                    ));
                }
                Self::read_remote_ref(
                    src,
                    *self.actor_count,
                    self.actors.as_deref(),
                    "GET_REMOTE_ACTOR source storage unavailable",
                )?
            }
        };
        let destination = self
            .actors
            .as_deref_mut()
            .and_then(|slots| slots.get_mut(dst as usize))
            .ok_or(RuntimeError::Domain(
                "GET_REMOTE_ACTOR destination storage unavailable",
            ))?;
        *destination = value.map_or(RuntimeReferenceSlot::Empty, RuntimeReferenceSlot::Reference);
        Ok(())
    }

    /// `CMD_SET_REMOTE_FLOAT` (`230`, `C_program.cpp:6457-6476`).
    fn set_remote_float(&mut self, state: &mut ResetState) -> Result<(), RuntimeError> {
        let words = self.current_remaining_words(state)?;
        let [Some(src_local), Some(actor_reg), Some(dst_remote)] = words[..] else {
            return Err(RuntimeError::Domain(
                "SET_REMOTE_FLOAT requires three registers",
            ));
        };
        if !(0..*self.float_count as i32).contains(&src_local) {
            return Ok(());
        }
        let Some(target) =
            presentation::reference(actor_reg, *self.actor_count, self.actors.as_deref())?
        else {
            return Ok(());
        };
        let value = self
            .floats
            .as_deref()
            .and_then(|bank| bank.get(src_local as usize).copied())
            .ok_or(RuntimeError::Domain(
                "SET_REMOTE_FLOAT source storage unavailable",
            ))?;
        if *self.owner == Some(target) {
            if (0..*self.float_count as i32).contains(&dst_remote) {
                let dst = self
                    .floats
                    .as_deref_mut()
                    .and_then(|bank| bank.get_mut(dst_remote as usize))
                    .ok_or(RuntimeError::Domain(
                        "SET_REMOTE_FLOAT self destination storage unavailable",
                    ))?;
                *dst = value;
            }
            return Ok(());
        }
        self.effect(
            state,
            RuntimeEffect::RemoteRegisterWrite {
                target,
                remote_reg: dst_remote,
                value: RemoteRegisterValue::Float(value.to_bits()),
            },
        )
    }

    /// `CMD_SET_REMOTE_FRAME` (`231`, `C_program.cpp:6477-6496`).
    fn set_remote_frame(&mut self, state: &mut ResetState) -> Result<(), RuntimeError> {
        let words = self.current_remaining_words(state)?;
        let [Some(src_local), Some(actor_reg), Some(dst_remote)] = words[..] else {
            return Err(RuntimeError::Domain(
                "SET_REMOTE_FRAME requires three registers",
            ));
        };
        if !(0..*self.frame_count as i32).contains(&src_local) {
            return Ok(());
        }
        let Some(target) =
            presentation::reference(actor_reg, *self.actor_count, self.actors.as_deref())?
        else {
            return Ok(());
        };
        let frame = presentation::reference(src_local, *self.frame_count, self.frames.as_deref())?;
        if *self.owner == Some(target) {
            if (0..*self.frame_count as i32).contains(&dst_remote) {
                let dst = self
                    .frames
                    .as_deref_mut()
                    .and_then(|bank| bank.get_mut(dst_remote as usize))
                    .ok_or(RuntimeError::Domain(
                        "SET_REMOTE_FRAME self destination storage unavailable",
                    ))?;
                *dst = frame.map_or(RuntimeReferenceSlot::Empty, RuntimeReferenceSlot::Reference);
            }
            return Ok(());
        }
        self.effect(
            state,
            RuntimeEffect::RemoteRegisterWrite {
                target,
                remote_reg: dst_remote,
                value: RemoteRegisterValue::Frame(frame),
            },
        )
    }

    /// `CMD_SET_REMOTE_ACTOR` (`232`, `C_program.cpp:6497-6517`).
    fn set_remote_actor(&mut self, state: &mut ResetState) -> Result<(), RuntimeError> {
        let words = self.current_remaining_words(state)?;
        let [Some(src_local), Some(actor_reg), Some(dst_remote)] = words[..] else {
            return Err(RuntimeError::Domain(
                "SET_REMOTE_ACTOR requires three registers",
            ));
        };
        if !(0..*self.actor_count as i32).contains(&src_local) {
            return Ok(());
        }
        let Some(target) =
            presentation::reference(actor_reg, *self.actor_count, self.actors.as_deref())?
        else {
            return Ok(());
        };
        let actor_val =
            presentation::reference(src_local, *self.actor_count, self.actors.as_deref())?;
        if *self.owner == Some(target) {
            if (0..*self.actor_count as i32).contains(&dst_remote) {
                let dst = self
                    .actors
                    .as_deref_mut()
                    .and_then(|bank| bank.get_mut(dst_remote as usize))
                    .ok_or(RuntimeError::Domain(
                        "SET_REMOTE_ACTOR self destination storage unavailable",
                    ))?;
                *dst =
                    actor_val.map_or(RuntimeReferenceSlot::Empty, RuntimeReferenceSlot::Reference);
            }
            return Ok(());
        }
        self.effect(
            state,
            RuntimeEffect::RemoteRegisterWrite {
                target,
                remote_reg: dst_remote,
                value: RemoteRegisterValue::Actor(actor_val),
            },
        )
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
            Advance::Jump(target) | Advance::EntityJump(target) => {
                *command_time = if matches!(self, Advance::EntityJump(_)) {
                    delta as u32
                } else {
                    0
                };
                state.program_counter = target;
            }
            Advance::Stay => {}
            Advance::DetectorNext | Advance::EntityNext => {
                // C_detector::Process and C_entity::Process: NextCommand(NULL),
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

#[cfg(test)]
mod review_b_tests {
    use super::*;
    use crate::entity_actor::EntityProcessState;
    use crate::script_lookup::{LookupError, LookupWorldBackend};
    use std::collections::HashMap;

    #[derive(Default)]
    struct TestWorld {
        states: HashMap<ActorReferenceId, EntityProcessState>,
    }

    impl LookupWorldBackend for TestWorld {
        fn diagnostic_default_c_locale(&self) -> bool {
            true
        }

        fn owner(&self) -> Result<Option<ActorReferenceId>, LookupError> {
            Err(LookupError::UnsupportedWorldBackend)
        }

        fn actor_frame(
            &self,
            actor: ActorReferenceId,
        ) -> Result<Option<FrameReferenceId>, LookupError> {
            Err(LookupError::StaleActor(actor))
        }

        fn primary(&self) -> Result<&[Option<ActorReferenceId>], LookupError> {
            Ok(&[])
        }

        fn players(&self) -> Result<[Option<ActorReferenceId>; 2], LookupError> {
            Err(LookupError::UnsupportedWorldBackend)
        }

        fn secondary(&self) -> Result<&[Option<ActorReferenceId>], LookupError> {
            Err(LookupError::UnsupportedWorldBackend)
        }

        fn frames(&self) -> Result<&dyn crate::frame_lookup::FrameLookupBackend, LookupError> {
            Err(LookupError::UnsupportedWorldBackend)
        }

        fn scene(&self) -> Result<crate::frame_lookup::SceneRoots, LookupError> {
            Err(LookupError::UnsupportedWorldBackend)
        }

        fn message_beep(&mut self, _: i32) -> Result<(), LookupError> {
            Err(LookupError::UnsupportedWorldBackend)
        }

        fn load_entity_process_state(
            &mut self,
            owner: Option<ActorReferenceId>,
        ) -> Result<EntityProcessState, LookupError> {
            let actor = owner.ok_or_else(|| LookupError::Backend("missing entity owner".into()))?;
            Ok(self.states.get(&actor).copied().unwrap_or_default())
        }

        fn store_entity_process_state(
            &mut self,
            owner: Option<ActorReferenceId>,
            state: &EntityProcessState,
        ) -> Result<(), LookupError> {
            let actor = owner.ok_or_else(|| LookupError::Backend("missing entity owner".into()))?;
            self.states.insert(actor, *state);
            Ok(())
        }
    }

    #[derive(Default)]
    struct TestBackend {
        next: u64,
        events: Vec<RuntimeEffect>,
        world: TestWorld,
    }

    impl ProgramBackend for TestBackend {
        fn allocate(
            &mut self,
            _: &CProgram,
            _: ProgramBuffer,
            _: u32,
        ) -> Result<ProgramAllocation, String> {
            self.next += 1;
            Ok(ProgramAllocation(self.next))
        }

        fn free(
            &mut self,
            _: &CProgram,
            _: ProgramBuffer,
            _: Option<ProgramAllocation>,
        ) -> Result<(), String> {
            Ok(())
        }
    }

    impl RuntimeBackend for TestBackend {
        fn effect(
            &mut self,
            _: RuntimeView<'_>,
            effect: RuntimeEffect,
            _: Option<&ScalarParameter>,
        ) -> Result<(), String> {
            self.events.push(effect);
            Ok(())
        }

        fn lookup_world(&mut self) -> Result<&mut dyn LookupWorldBackend, LookupError> {
            Ok(&mut self.world)
        }
    }

    fn build_program(source: &[u8], backend: &mut TestBackend) -> CProgram {
        let mut p = CProgram::construct(ProgramSeed {
            address_high_byte: 0x81,
            padding_0d: [5; 3],
            words_1c_2c: [0xdeadbeef; 5],
            padding_31: [7; 3],
            word_40: 0x12345678,
            bytes_64: [0xff; 4],
        });
        p.set_source_code(Some(source), backend).unwrap();
        p
    }

    #[test]
    fn m53_entity_opcodes_accept_bracketed_register_syntax() {
        let mut backend = TestBackend::default();
        let owner = ActorReferenceId::from_existing(501);
        let door = ActorReferenceId::from_existing(502);
        let target = ActorReferenceId::from_existing(503);
        let frame = FrameReferenceId::from_existing(601);
        backend
            .world
            .states
            .insert(owner, EntityProcessState::default());

        let source = b"commandblock 1\ndim_flt 2\nlet flt[0] = 5.0\nlet flt[1] = 7.0\nenemy_enter_door act[0], CLOSE\nenemy_action_runcloserto act[1], 2.5, 6.0\nenemy_move_to_frame frm[0], 1.5, run\nenemy_getstate flt[0]\nenemy_action_stepaway act[1]\nenemy_watch act[0], act[1], flt[1], 0.5, 25.0\ncommandblock 0";
        let mut p = build_program(source, &mut backend);
        p.set_entity_vtable();
        p.set_owner(Some(owner)).unwrap();
        let progress = p.init_fresh_runtime(&mut backend).unwrap();
        assert_eq!(progress.errors, 0);
        {
            let fields = &mut p.runtime.as_mut().unwrap().fields;
            fields.actor_count = 2;
            fields.actors = Some(
                vec![
                    RuntimeReferenceSlot::Reference(door),
                    RuntimeReferenceSlot::Reference(target),
                ]
                .into_boxed_slice(),
            );
            fields.frame_count = 1;
            fields.frames = Some(vec![RuntimeReferenceSlot::Reference(frame)].into_boxed_slice());
        }
        p.call_owned_process(16, &mut DispatchBudget::new(64).unwrap(), &mut backend)
            .unwrap();

        let floats = p.runtime().unwrap().fields.floats.as_deref().unwrap();
        assert_eq!(floats[0], 0.0, "ENEMY_GETSTATE should write flt[0]");
        assert_eq!(floats[1], 0.0, "ENEMY_WATCH should write flt[1]");

        assert!(backend.events.contains(&RuntimeEffect::EntityEnterDoor {
            actor: owner,
            door: Some(door),
            close: true,
        }));
        assert!(backend.events.contains(&RuntimeEffect::EntityRunCloserTo {
            actor: owner,
            target: Some(target),
            min_dist_bits: 2.5f32.to_bits(),
            max_dist_bits: 6.0f32.to_bits(),
        }));
        assert!(backend.events.contains(&RuntimeEffect::EntityMoveToFrame {
            actor: owner,
            frame: Some(frame),
            distance_bits: 1.5f32.to_bits(),
            run: true,
        }));
        assert!(backend.events.contains(&RuntimeEffect::EntityStepAway {
            actor: owner,
            target: Some(target),
        }));
        p.discard_runtime_host().unwrap();
    }

    #[test]
    fn restore_vm_state_clears_stale_stack_timers_and_floats() {
        let mut backend = TestBackend::default();
        let source = b"dim_flt 4\nlet flt[0] = 1.0\nlet flt[1] = 2.0\nlet flt[2] = 3.0\nlet flt[3] = 4.0\nend";
        let mut p = build_program(source, &mut backend);
        let progress = p.init_fresh_runtime(&mut backend).unwrap();
        assert_eq!(progress.errors, 0);

        {
            let fields = &mut p.runtime.as_mut().unwrap().fields;
            fields.gosub_stack.push(3);
            fields.event_command_time = 999;
            fields.event_time = 888;
            fields.float_count = 4;
            fields.floats = Some(vec![10.0, 20.0, 30.0, 40.0].into_boxed_slice());
        }

        assert!(p.restore_vm_state(1, 50, 25, true, &[1.5, f32::NAN]));
        let fields = &p.runtime().unwrap().fields;
        assert!(fields.gosub_stack.is_empty());
        assert_eq!(fields.event_command_time, 0);
        assert_eq!(fields.event_time, 0);
        assert_eq!(fields.floats.as_deref().unwrap(), &[1.5, 0.0, 0.0, 0.0]);
        p.discard_runtime_host().unwrap();
    }

    #[test]
    fn m60a_full_vm_state_capture_and_restore_survives_volatile_id_rebind() {
        let mut backend = TestBackend::default();
        let source = b"dim_flt 4\ndim_act 3\ndim_frm 2\nlet flt[0] = 1.0\nlet flt[1] = 2.0\nend";
        let mut p1 = build_program(source, &mut backend);
        assert_eq!(p1.init_fresh_runtime(&mut backend).unwrap().errors, 0);

        let old_paulie = ActorReferenceId::from_existing(101);
        let old_salieri = ActorReferenceId::from_existing(102);
        let old_door = FrameReferenceId::from_existing(201);

        {
            let fields = &mut p1.runtime.as_mut().unwrap().fields;
            fields.scheduler.program_counter = 4;
            fields.elapsed = 12_345;
            fields.command_time = 678;
            fields.event_time = 910;
            fields.event_command_time = 1112;
            fields.scheduler.continuation = 1;
            fields.flags.in_block = true;
            fields.flags.block_mode = BLOCK_MODE_DOWN;
            fields.command_budget_bits = ((100.0 - 75.0_f32) * 0.01).to_bits();
            fields.gosub_stack = vec![2, 5];
            fields.float_count = 4;
            fields.floats = Some(vec![1.25, -3.5, 0.0, 42.0].into_boxed_slice());
            fields.actor_count = 3;
            fields.actors = Some(
                vec![
                    RuntimeReferenceSlot::Reference(old_paulie),
                    RuntimeReferenceSlot::Empty,
                    RuntimeReferenceSlot::Reference(old_salieri),
                ]
                .into_boxed_slice(),
            );
            fields.frame_count = 2;
            fields.frames = Some(
                vec![
                    RuntimeReferenceSlot::Empty,
                    RuntimeReferenceSlot::Reference(old_door),
                ]
                .into_boxed_slice(),
            );
        }

        let snap = p1
            .capture_full_vm_state(
                |id| {
                    if id == old_paulie {
                        Some("paulie".to_string())
                    } else if id == old_salieri {
                        Some("salieri".to_string())
                    } else {
                        None
                    }
                },
                |id| (id == old_door).then(|| "bar_door01".to_string()),
            )
            .expect("Ready program should capture full VM snapshot");

        assert_eq!(snap.pc, 4);
        assert_eq!(snap.elapsed, 12_345);
        assert_eq!(snap.command_time, 678);
        assert_eq!(snap.event_time, 910);
        assert_eq!(snap.event_command_time, 1112);
        assert!(snap.continuation);
        assert!(snap.in_block);
        assert_eq!(snap.block_mode, BLOCK_MODE_DOWN);
        assert_eq!(snap.ai_priority, 75);
        assert_eq!(snap.gosub_stack, vec![2, 5]);
        assert_eq!(snap.floats, vec![1.25, -3.5, 0.0, 42.0]);
        assert_eq!(
            snap.actor_reg_names,
            vec![
                Some("paulie".to_string()),
                None,
                Some("salieri".to_string()),
            ]
        );
        assert_eq!(
            snap.frame_reg_names,
            vec![None, Some("bar_door01".to_string())]
        );

        // Restore onto a freshly compiled program (no DIM_* executed yet) with brand-new IDs.
        let mut p2 = build_program(source, &mut backend);
        assert_eq!(p2.init_fresh_runtime(&mut backend).unwrap().errors, 0);
        let new_paulie = ActorReferenceId::from_existing(9001);
        let new_salieri = ActorReferenceId::from_existing(9002);
        let new_door = FrameReferenceId::from_existing(8001);

        assert!(p2.restore_full_vm_state(
            &snap,
            |name| match name {
                "paulie" => Some(new_paulie),
                "salieri" => Some(new_salieri),
                _ => None,
            },
            |name| (name == "bar_door01").then_some(new_door),
        ));

        let f2 = &p2.runtime().unwrap().fields;
        assert_eq!(f2.program_counter(), 4);
        assert_eq!(f2.elapsed, 12_345);
        assert_eq!(f2.command_time, 678);
        assert_eq!(f2.event_time, 910);
        assert_eq!(f2.event_command_time, 1112);
        assert!(f2.continuation());
        assert!(f2.flags.in_block);
        assert_eq!(f2.flags.block_mode, BLOCK_MODE_DOWN);
        assert!((f2.ai_priority() - 0.25).abs() < 1e-6);
        assert_eq!(f2.gosub_stack, vec![2, 5]);
        assert_eq!(f2.float_count, 4);
        assert_eq!(f2.floats.as_deref().unwrap(), &[1.25, -3.5, 0.0, 42.0]);
        assert_eq!(f2.actor_count, 3);
        assert_eq!(f2.get_actor_reg(0), Some(new_paulie));
        assert_eq!(f2.get_actor_reg(1), None);
        assert_eq!(f2.get_actor_reg(2), Some(new_salieri));
        assert_eq!(f2.frame_count, 2);
        assert_eq!(f2.get_frame_reg(0), None);
        assert_eq!(f2.get_frame_reg(1), Some(new_door));

        p1.discard_runtime_host().unwrap();
        p2.discard_runtime_host().unwrap();
    }

    #[test]
    fn m60a_full_vm_state_restore_clamps_bounds_sanitizes_floats_and_zero_pads() {
        let mut backend = TestBackend::default();
        let source = b"dim_flt 4\nlet flt[0] = 1.0\nend";
        let mut p = build_program(source, &mut backend);
        // Program without runtime rejects capture & restore.
        assert!(p.capture_full_vm_state(|_| None, |_| None).is_none());
        assert!(!p.restore_full_vm_state(&FullVmProgramSnapshot::default(), |_| None, |_| None));

        assert_eq!(p.init_fresh_runtime(&mut backend).unwrap().errors, 0);
        {
            let fields = &mut p.runtime.as_mut().unwrap().fields;
            fields.float_count = 4;
            fields.floats = Some(vec![9.0, 8.0, 7.0, 6.0].into_boxed_slice());
        }

        let max_pc = p.runtime().unwrap().instructions.active().len() as u32;
        let snap = FullVmProgramSnapshot {
            pc: 9999,
            elapsed: 50,
            command_time: 10,
            event_time: 20,
            event_command_time: 30,
            continuation: false,
            in_block: true,
            block_mode: 99,
            ai_priority: 250,
            gosub_stack: vec![0, 5000, max_pc],
            floats: vec![2.5, f32::NAN, f32::INFINITY],
            actor_reg_names: vec![Some("missing_actor".to_string())],
            frame_reg_names: vec![Some("missing_frame".to_string())],
        };
        assert!(p.restore_full_vm_state(&snap, |_| None, |_| None));
        let fields = &p.runtime().unwrap().fields;
        assert_eq!(fields.program_counter(), max_pc);
        assert_eq!(fields.gosub_stack, vec![0, max_pc, max_pc]);
        assert_eq!(fields.flags.block_mode, BLOCK_MODE_NONE);
        assert_eq!(fields.ai_priority(), 0.0);
        assert_eq!(fields.floats.as_deref().unwrap(), &[2.5, 0.0, 0.0, 0.0]);
        assert_eq!(fields.get_actor_reg(0), None);
        assert_eq!(fields.get_frame_reg(0), None);
        p.discard_runtime_host().unwrap();
    }

    #[test]
    fn direct_remote_reg_writes_and_restore_preserve_high_slots_and_end_pc() {
        let mut backend = TestBackend::default();
        let source = b"dim_flt 2\ndim_act 70\ndim_frm 70\nend";
        let mut p = build_program(source, &mut backend);
        assert_eq!(p.init_fresh_runtime(&mut backend).unwrap().errors, 0);

        let a_low = ActorReferenceId::from_existing(101);
        let a_high = ActorReferenceId::from_existing(202);
        let f_high = FrameReferenceId::from_existing(303);
        let instr_count = p.runtime().unwrap().instructions.active().len() as u32;
        {
            let rt = p.runtime.as_mut().unwrap();
            rt.fields.float_count = 2;
            rt.fields.floats = Some(vec![1.0, 2.0].into_boxed_slice());
            let mut actors = vec![RuntimeReferenceSlot::Uninitialized; 70];
            actors[0] = RuntimeReferenceSlot::Reference(a_low);
            actors[68] = RuntimeReferenceSlot::Reference(a_high);
            rt.fields.actor_count = 70;
            rt.fields.actors = Some(actors.into_boxed_slice());
            let mut frames = vec![RuntimeReferenceSlot::Uninitialized; 70];
            frames[69] = RuntimeReferenceSlot::Reference(f_high);
            rt.fields.frame_count = 70;
            rt.fields.frames = Some(frames.into_boxed_slice());
            rt.fields.scheduler.program_counter = instr_count;
            rt.fields.last_pc = instr_count - 1;
            rt.fields.flags.stop_at_return = true;
            rt.fields.command_budget_bits = 0.37f32.to_bits();
        }

        // Direct remote writes work past index 64 and preserve all untouched state.
        let a_new = ActorReferenceId::from_existing(404);
        let f_new = FrameReferenceId::from_existing(505);
        assert!(p.set_remote_float_reg(1, 9.25));
        assert!(p.set_remote_actor_reg(67, Some(a_new)));
        assert!(p.set_remote_frame_reg(66, Some(f_new)));
        assert!(!p.set_remote_actor_reg(70, Some(a_new)));
        {
            let rt = p.runtime().unwrap();
            assert_eq!(rt.fields.program_counter(), instr_count);
            assert_eq!(rt.fields.last_pc, instr_count - 1);
            assert!(rt.fields.flags.stop_at_return);
            assert_eq!(rt.fields.command_budget_bits, 0.37f32.to_bits());
            assert_eq!(rt.fields.floats.as_deref(), Some(&[1.0, 9.25][..]));
            assert_eq!(
                rt.fields.actors.as_deref().unwrap()[2],
                RuntimeReferenceSlot::Uninitialized
            );
            assert_eq!(rt.fields.get_actor_reg(67), Some(a_new));
            assert_eq!(rt.fields.get_actor_reg(68), Some(a_high));
            assert_eq!(rt.fields.get_frame_reg(66), Some(f_new));
            assert_eq!(rt.fields.get_frame_reg(69), Some(f_high));
        }

        // `restore_full_vm_state` keeps `pc == count` and preserves trailing slots >= 64.
        let snap = p
            .capture_full_vm_state(|id| (id == a_low).then(|| "a_low".to_string()), |_| None)
            .expect("Ready program captures snapshot");
        assert_eq!(snap.pc, instr_count);
        assert_eq!(snap.actor_reg_names.len(), FULL_VM_MAX_REG_REFS);
        assert_eq!(snap.frame_reg_names.len(), FULL_VM_MAX_REG_REFS);
        assert!(p.restore_full_vm_state(
            &snap,
            |name| (name == "a_low").then_some(a_low),
            |_| None,
        ));
        {
            let rt = p.runtime().unwrap();
            assert_eq!(
                rt.fields.program_counter(),
                instr_count,
                "finished script at pc == count must not be rewound"
            );
            assert_eq!(rt.fields.get_actor_reg(0), Some(a_low));
            assert_eq!(rt.fields.get_actor_reg(67), Some(a_new));
            assert_eq!(rt.fields.get_actor_reg(68), Some(a_high));
            assert_eq!(rt.fields.get_frame_reg(66), Some(f_new));
            assert_eq!(rt.fields.get_frame_reg(69), Some(f_high));
        }

        // Direct remote writes also succeed on `Done` programs.
        p.runtime.as_mut().unwrap().stage = RuntimeStage::Done;
        assert!(p.set_remote_float_reg(0, -4.5));
        assert!(p.set_remote_actor_reg(68, None));
        assert_eq!(
            p.runtime().unwrap().fields.floats.as_deref(),
            Some(&[-4.5, 9.25][..])
        );
        assert_eq!(p.runtime().unwrap().fields.get_actor_reg(68), None);
        p.discard_runtime_host().unwrap();
    }

    #[test]
    fn weather_setparam_int_param_from_negative_float_register_preserves_signed_bits() {
        let mut backend = TestBackend::default();
        let source = b"commandblock 1\ndim_flt 2\nlet flt[0] = -3.0\nweather_setparam ON, flt[0]\ncommandblock 0";
        let mut p = build_program(source, &mut backend);
        let progress = p.init_fresh_runtime(&mut backend).unwrap();
        assert_eq!(progress.errors, 0);

        p.call_owned_process(16, &mut DispatchBudget::new(64).unwrap(), &mut backend)
            .unwrap();
        assert!(backend.events.contains(&RuntimeEffect::WeatherSetParam {
            param: 0,
            value_bits: (-3i32) as u32,
        }));
        p.discard_runtime_host().unwrap();
    }
}

#[cfg(test)]
mod m59a_tests {
    use super::*;
    use crate::entity_actor::EntityProcessState;
    use crate::script_lookup::{LookupError, LookupWorldBackend};
    use std::collections::{HashMap, HashSet};

    #[derive(Default)]
    struct M59aWorld {
        states: HashMap<ActorReferenceId, EntityProcessState>,
        humans: HashSet<ActorReferenceId>,
        world_positions: HashMap<FrameReferenceId, [f32; 3]>,
    }

    impl LookupWorldBackend for M59aWorld {
        fn diagnostic_default_c_locale(&self) -> bool {
            true
        }
        fn owner(&self) -> Result<Option<ActorReferenceId>, LookupError> {
            Err(LookupError::UnsupportedWorldBackend)
        }
        fn actor_frame(
            &self,
            actor: ActorReferenceId,
        ) -> Result<Option<FrameReferenceId>, LookupError> {
            Err(LookupError::StaleActor(actor))
        }
        fn primary(&self) -> Result<&[Option<ActorReferenceId>], LookupError> {
            Ok(&[])
        }
        fn players(&self) -> Result<[Option<ActorReferenceId>; 2], LookupError> {
            Err(LookupError::UnsupportedWorldBackend)
        }
        fn secondary(&self) -> Result<&[Option<ActorReferenceId>], LookupError> {
            Err(LookupError::UnsupportedWorldBackend)
        }
        fn frames(&self) -> Result<&dyn crate::frame_lookup::FrameLookupBackend, LookupError> {
            Err(LookupError::UnsupportedWorldBackend)
        }
        fn scene(&self) -> Result<crate::frame_lookup::SceneRoots, LookupError> {
            Err(LookupError::UnsupportedWorldBackend)
        }
        fn message_beep(&mut self, _: i32) -> Result<(), LookupError> {
            Err(LookupError::UnsupportedWorldBackend)
        }
        fn load_entity_process_state(
            &mut self,
            owner: Option<ActorReferenceId>,
        ) -> Result<EntityProcessState, LookupError> {
            let actor = owner.ok_or_else(|| LookupError::Backend("missing entity owner".into()))?;
            Ok(self.states.get(&actor).copied().unwrap_or_default())
        }
        fn store_entity_process_state(
            &mut self,
            owner: Option<ActorReferenceId>,
            state: &EntityProcessState,
        ) -> Result<(), LookupError> {
            let actor = owner.ok_or_else(|| LookupError::Backend("missing entity owner".into()))?;
            self.states.insert(actor, *state);
            Ok(())
        }
        fn human_car(
            &self,
            actor: ActorReferenceId,
        ) -> Result<Option<Option<ActorReferenceId>>, LookupError> {
            Ok(self.humans.contains(&actor).then_some(None))
        }
        fn frame_world_position(
            &mut self,
            frame: FrameReferenceId,
        ) -> Result<[f32; 3], LookupError> {
            self.world_positions
                .get(&frame)
                .copied()
                .ok_or(LookupError::UnsupportedWorldBackend)
        }
    }

    #[derive(Default)]
    struct M59aBackend {
        next: u64,
        events: Vec<RuntimeEffect>,
        full_model_names: Vec<Vec<u8>>,
        world: M59aWorld,
        near_actor_calls: Vec<(ActorReferenceId, i32, Option<ActorReferenceId>)>,
        near_actor_results: HashMap<i32, Option<ActorReferenceId>>,
        local_positions: HashMap<FrameReferenceId, [f32; 3]>,
        area_results: HashMap<FrameReferenceId, Option<bool>>,
        area_calls: Vec<(FrameReferenceId, [f32; 3])>,
        active_camera: Option<FrameReferenceId>,
        enemy_states: HashMap<ActorReferenceId, u32>,
        watch_calls: Vec<(ActorReferenceId, ActorReferenceId, f32, f32)>,
        watch_result: bool,
    }

    impl ProgramBackend for M59aBackend {
        fn allocate(
            &mut self,
            _: &CProgram,
            _: ProgramBuffer,
            _: u32,
        ) -> Result<ProgramAllocation, String> {
            self.next += 1;
            Ok(ProgramAllocation(self.next))
        }
        fn free(
            &mut self,
            _: &CProgram,
            _: ProgramBuffer,
            _: Option<ProgramAllocation>,
        ) -> Result<(), String> {
            Ok(())
        }
    }

    impl RuntimeBackend for M59aBackend {
        fn effect(
            &mut self,
            fields: RuntimeView<'_>,
            effect: RuntimeEffect,
            _: Option<&ScalarParameter>,
        ) -> Result<(), String> {
            if matches!(effect, RuntimeEffect::HumanChangeModel { .. }) {
                if let Some(name) = fields.human_change_model_name() {
                    self.full_model_names.push(name.to_vec());
                }
            }
            self.events.push(effect);
            Ok(())
        }

        fn lookup_world(&mut self) -> Result<&mut dyn LookupWorldBackend, LookupError> {
            Ok(&mut self.world)
        }

        fn script_find_near_actor(
            &mut self,
            source: ActorReferenceId,
            actor_type: i32,
            exclude: Option<ActorReferenceId>,
        ) -> Result<Option<ActorReferenceId>, RuntimeError> {
            self.near_actor_calls.push((source, actor_type, exclude));
            Ok(self.near_actor_results.get(&actor_type).copied().flatten())
        }

        fn script_frame_local_pos(
            &mut self,
            frame: FrameReferenceId,
        ) -> Result<[f32; 3], RuntimeError> {
            Ok(self
                .local_positions
                .get(&frame)
                .copied()
                .unwrap_or([0.0; 3]))
        }

        fn script_is_point_in_area(
            &mut self,
            frame: FrameReferenceId,
            point: [f32; 3],
        ) -> Result<Option<bool>, RuntimeError> {
            self.area_calls.push((frame, point));
            Ok(self.area_results.get(&frame).copied().flatten())
        }

        fn script_active_camera(&mut self) -> Result<Option<FrameReferenceId>, RuntimeError> {
            Ok(self.active_camera)
        }

        fn enemy_state(&mut self, actor: ActorReferenceId) -> Result<u32, RuntimeError> {
            Ok(self.enemy_states.get(&actor).copied().unwrap_or(0))
        }

        fn enemy_can_see(
            &mut self,
            observer: ActorReferenceId,
            target: ActorReferenceId,
            max_dist: f32,
            fov_cos: f32,
        ) -> Result<bool, RuntimeError> {
            self.watch_calls.push((observer, target, max_dist, fov_cos));
            Ok(self.watch_result)
        }
    }

    fn build_program(source: &[u8], backend: &mut M59aBackend) -> CProgram {
        let mut p = CProgram::construct(ProgramSeed {
            address_high_byte: 0x81,
            padding_0d: [5; 3],
            words_1c_2c: [0xdeadbeef; 5],
            padding_31: [7; 3],
            word_40: 0x12345678,
            bytes_64: [0xff; 4],
        });
        p.set_source_code(Some(source), backend).unwrap();
        p
    }

    #[test]
    fn m59a_runtime_effect_size_within_80_bytes() {
        assert!(
            std::mem::size_of::<RuntimeEffect>() <= 80,
            "RuntimeEffect grew to {} bytes (limit 80)",
            std::mem::size_of::<RuntimeEffect>()
        );
    }

    #[test]
    fn m59a_top16_base_opcodes_and_group_disband_compile_and_execute() {
        let mut backend = M59aBackend::default();
        let owner = ActorReferenceId::from_existing(700);
        let human = ActorReferenceId::from_existing(701);
        let car = ActorReferenceId::from_existing(702);
        let found_car = ActorReferenceId::from_existing(703);
        let frm_lit = FrameReferenceId::from_existing(801);
        let frm_exit = FrameReferenceId::from_existing(802);
        let frm_area_in = FrameReferenceId::from_existing(803);
        let frm_area_out = FrameReferenceId::from_existing(804);
        let frm_non_area = FrameReferenceId::from_existing(805);
        let frm_cam = FrameReferenceId::from_existing(806);

        backend.world.humans.insert(human);
        backend.near_actor_results.insert(4, Some(found_car)); // ACTOR_CAR
        backend.near_actor_results.insert(0x1b, None); // ACTOR_ENTITY miss
        backend.local_positions.insert(frm_lit, [1.5, 2.5, -3.5]);
        backend
            .world
            .world_positions
            .insert(frm_lit, [10.0, 20.0, 30.0]);
        backend.area_results.insert(frm_area_in, Some(true));
        backend.area_results.insert(frm_area_out, Some(false));
        backend.area_results.insert(frm_non_area, None);
        backend.active_camera = Some(frm_cam);

        let long_model = "models/characters/very_long_disguise_model_name_54.i3d";
        assert!(long_model.len() > 48 && long_model.len() < 64);

        let source = format!(
            concat!(
                "commandblock 1\n",
                "dim_flt 12\n",
                "let flt[6] = 9.0\n",
                "let flt[7] = 9.0\n",
                "let flt[8] = 9.0\n",
                "let flt[9] = 4.0\n",
                "let flt[10] = 5.0\n",
                "let flt[11] = 12.0\n",
                "setlmlevel 0, 2\n",
                "disablecolls 0\n",
                "findnearactor 0, 2, Car\n",
                "findnearactor 0, 3, Enemy\n",
                "wingman_delindicator 0, 1\n",
                "human_changemodel 0, \"TommySailor.i3d\"\n",
                "human_changemodel 0, \"{long_model}\"\n",
                "human_death 0\n",
                "car_setspeed 1, 72\n",
                "human_fromcar 0, 1\n",
                "get_pm_numpredators 0, 9\n",
                "get_pm_numpredators 1, 10\n",
                "settankhitcount 1, 3\n",
                "destroy_physicalobject 1\n",
                "human_stoptalk 0\n",
                "cardamagevisible 1\n",
                "cardamagevisible 0\n",
                "frm_getpos 0, 0\n",
                "frm_getworldpos 0, 3\n",
                "ispointinarea 3, 2, 6\n",
                "ispointinarea 3, 3, 7\n",
                "ispointinarea 3, 4, 8\n",
                "getactivecamera 5\n",
                "group_disband 11\n",
                "commandblock 0"
            ),
            long_model = long_model
        );

        let mut p = build_program(source.as_bytes(), &mut backend);
        p.set_owner(Some(owner)).unwrap();
        let progress = p.init_fresh_runtime(&mut backend).unwrap();
        assert_eq!(progress.errors, 0);
        {
            let fields = &mut p.runtime.as_mut().unwrap().fields;
            fields.actor_count = 4;
            fields.actors = Some(
                vec![
                    RuntimeReferenceSlot::Reference(human),
                    RuntimeReferenceSlot::Reference(car),
                    RuntimeReferenceSlot::Empty,
                    RuntimeReferenceSlot::Reference(car),
                ]
                .into_boxed_slice(),
            );
            fields.frame_count = 6;
            fields.frames = Some(
                vec![
                    RuntimeReferenceSlot::Reference(frm_lit),
                    RuntimeReferenceSlot::Reference(frm_exit),
                    RuntimeReferenceSlot::Reference(frm_area_in),
                    RuntimeReferenceSlot::Reference(frm_area_out),
                    RuntimeReferenceSlot::Reference(frm_non_area),
                    RuntimeReferenceSlot::Empty,
                ]
                .into_boxed_slice(),
            );
        }

        p.call_owned_process(16, &mut DispatchBudget::new(128).unwrap(), &mut backend)
            .unwrap();

        let fields = &p.runtime().unwrap().fields;
        // FINDNEARACTOR: reg 2 receives found_car, reg 3 cleared to Empty on miss.
        assert_eq!(fields.get_actor_reg(2), Some(found_car));
        assert_eq!(fields.get_actor_reg(3), None);
        assert_eq!(
            backend.near_actor_calls,
            vec![(human, 4, Some(owner)), (human, 0x1b, Some(owner))]
        );

        // FRM_GETPOS (local) -> flt[0..3], FRM_GETWORLDPOS (world) -> flt[3..6].
        let floats = fields.floats.as_deref().unwrap();
        assert_eq!(&floats[0..3], &[1.5, 2.5, -3.5]);
        assert_eq!(&floats[3..6], &[10.0, 20.0, 30.0]);

        // ISPOINTINAREA: inside -> 1.0, outside -> 0.0, non-area -> preserved (9.0).
        assert_eq!(floats[6], 1.0);
        assert_eq!(floats[7], 0.0);
        assert_eq!(floats[8], 9.0);
        assert_eq!(
            backend.area_calls,
            vec![
                (frm_area_in, [10.0, 20.0, 30.0]),
                (frm_area_out, [10.0, 20.0, 30.0]),
                (frm_non_area, [10.0, 20.0, 30.0]),
            ]
        );

        // GET_PM_NUMPREDATORS zeroes both before checking human type, and only emits for human.
        assert_eq!(floats[9], 0.0);
        assert_eq!(floats[10], 0.0);
        assert!(backend
            .events
            .contains(&RuntimeEffect::GetPoliceNumPredators {
                human: human.identity(),
                float_register: 9,
            }));
        assert!(!backend
            .events
            .contains(&RuntimeEffect::GetPoliceNumPredators {
                human: car.identity(),
                float_register: 10,
            }));

        // GETACTIVECAMERA stores active camera frame in frm[5].
        assert_eq!(fields.get_frame_reg(5), Some(frm_cam));

        // Verify all emitted effects.
        assert!(backend.events.contains(&RuntimeEffect::SetLmLevel {
            frame: frm_lit,
            level: 2,
        }));
        assert!(backend
            .events
            .contains(&RuntimeEffect::DisableColls { frame: frm_lit }));
        assert!(backend
            .events
            .contains(&RuntimeEffect::WingmanDelIndicator {
                actor: human,
                slot: 1,
            }));
        let mut expected_name = [0u8; 48];
        expected_name[..15].copy_from_slice(b"TommySailor.i3d");
        assert!(backend.events.contains(&RuntimeEffect::HumanChangeModel {
            actor: human,
            name: expected_name,
            name_len: 15,
        }));
        assert_eq!(
            backend.full_model_names,
            vec![b"TommySailor.i3d".to_vec(), long_model.as_bytes().to_vec()]
        );
        assert!(backend
            .events
            .contains(&RuntimeEffect::HumanDeath { actor: human }));
        assert!(backend.events.contains(&RuntimeEffect::CarSetSpeed {
            car,
            speed_mps_bits: (72.0f32 / 3.6).to_bits(),
        }));
        assert!(backend.events.contains(&RuntimeEffect::HumanFromCar {
            human,
            frame: frm_exit,
        }));
        assert!(backend
            .events
            .contains(&RuntimeEffect::SetTankHitCount { car, count: 3 }));
        assert!(backend
            .events
            .contains(&RuntimeEffect::DestroyPhysicalObject { frame: frm_exit }));
        assert!(backend
            .events
            .contains(&RuntimeEffect::HumanStopTalk { actor: human }));
        assert!(backend
            .events
            .contains(&RuntimeEffect::CarDamageVisible(true)));
        assert!(backend
            .events
            .contains(&RuntimeEffect::CarDamageVisible(false)));
        assert!(backend
            .events
            .contains(&RuntimeEffect::GroupDisband { group_id: 12 }));

        p.discard_runtime_host().unwrap();
    }

    #[test]
    fn m59a_base_opcodes_reject_malformed_parameters_and_handle_aliasing() {
        for invalid in [
            "human_changemodel 0, unquoted",
            "human_changemodel 0",
            "human_changemodel 0, \"a\", 1",
            "car_setspeed 0",
            "car_setspeed 0, 50, 1",
            "findnearactor 0, 1",
            "findnearactor 0, 1, Car, 2",
            "ispointinarea 0, 1",
            "group_disband",
            "group_disband 0, 1",
        ] {
            let mut backend = M59aBackend::default();
            let src = format!("{invalid}\nend");
            let mut p = build_program(src.as_bytes(), &mut backend);
            let progress = p.init_fresh_runtime(&mut backend).unwrap();
            assert_eq!((progress.accepted, progress.errors), (1, 1), "{invalid}");
            p.discard_runtime_host().unwrap();
        }

        // Aliasing test: ISPOINTINAREA with result_reg == point_reg reads [x, y, z] before writing result.
        let mut backend = M59aBackend::default();
        let area = FrameReferenceId::from_existing(810);
        backend.area_results.insert(area, Some(true));
        let mut p = build_program(
            b"commandblock 1\ndim_flt 3\nlet flt[0] = 3.0\nlet flt[1] = 4.0\nlet flt[2] = 5.0\nispointinarea 0, 0, 0\ncommandblock 0",
            &mut backend,
        );
        let progress = p.init_fresh_runtime(&mut backend).unwrap();
        assert_eq!(progress.errors, 0);
        {
            let fields = &mut p.runtime.as_mut().unwrap().fields;
            fields.frame_count = 1;
            fields.frames = Some(vec![RuntimeReferenceSlot::Reference(area)].into_boxed_slice());
        }
        p.call_owned_process(16, &mut DispatchBudget::new(32).unwrap(), &mut backend)
            .unwrap();
        assert_eq!(backend.area_calls, vec![(area, [3.0, 4.0, 5.0])]);
        assert_eq!(
            p.runtime().unwrap().fields.floats.as_deref().unwrap(),
            &[1.0, 4.0, 5.0]
        );
        p.discard_runtime_host().unwrap();
    }

    #[test]
    fn m59a_entity_and_ai_group_opcodes_bare_and_bracketed_syntax() {
        let mut backend = M59aBackend::default();
        let owner = ActorReferenceId::from_existing(900);
        let car = ActorReferenceId::from_existing(901);
        let target = ActorReferenceId::from_existing(902);
        let dest_frame = FrameReferenceId::from_existing(950);
        backend.world.states.insert(
            owner,
            EntityProcessState {
                process_flags: 0,
                visibility_bits: crate::entity_actor::game_init::ENTITYF_NORETURNFROMPANIC,
                shut_up: 0,
            },
        );

        let source = concat!(
            "commandblock 1\n",
            "dim_flt 3\n",
            "let flt[0] = 7.0\n",
            "let flt[1] = 42.0\n",
            "enemy_car_escape 0, 1, 0\n",
            "entity_car_escape act[0], act[1], frm[0], stop\n",
            "enemy_car_escape act[0], act[1], frm[0], 45.0, 500.0, 1.5\n",
            "enemy_car_escape 0, 1, 0, STOP, 60.0, 800.0, 2.0\n",
            "entity_setstate SLEEP\n",
            "enemy_setstate FREEZE, 3.5\n",
            "entity_setstate RUNAWAY\n",
            "entity_setstate HOSTILE, 12.0\n",
            "entity_setstate SEARCH\n",
            "entity_block_checkpoint 123\n",
            "enemy_block_checkpoint flt[1]\n",
            "enemy_group_addcar 0, 0\n",
            "entity_group_addcar flt[0], act[0], 0.75\n",
            "enemy_group_addcar bogus, act[0]\n",
            "enemy_group_chcipni_hajzle 0, 1\n",
            "entity_group_chcipni_hajzle flt[0], act[1]\n",
            "commandblock 0"
        );

        let mut p = build_program(source.as_bytes(), &mut backend);
        p.set_entity_vtable();
        p.set_owner(Some(owner)).unwrap();
        let progress = p.init_fresh_runtime(&mut backend).unwrap();
        assert_eq!(progress.errors, 0);
        {
            let fields = &mut p.runtime.as_mut().unwrap().fields;
            fields.actor_count = 2;
            fields.actors = Some(
                vec![
                    RuntimeReferenceSlot::Reference(car),
                    RuntimeReferenceSlot::Reference(target),
                ]
                .into_boxed_slice(),
            );
            fields.frame_count = 1;
            fields.frames =
                Some(vec![RuntimeReferenceSlot::Reference(dest_frame)].into_boxed_slice());
        }

        p.call_owned_process(16, &mut DispatchBudget::new(128).unwrap(), &mut backend)
            .unwrap();

        // ENTITY_SETSTATE sets ai_flags |= ENTITYF_NOSTATESWITCH (0x2), preserving prior bits.
        assert_ne!(
            backend.world.states[&owner].visibility_bits
                & crate::entity_actor::game_init::ENTITYF_NOSTATESWITCH,
            0
        );

        // Verify all 4 ENEMY_CAR_ESCAPE arities.
        let escapes: Vec<RuntimeEffect> = backend
            .events
            .iter()
            .copied()
            .filter(|e| matches!(e, RuntimeEffect::EntityCarEscape { .. }))
            .collect();
        assert_eq!(
            escapes,
            vec![
                RuntimeEffect::EntityCarEscape {
                    actor: owner,
                    car,
                    target,
                    destination: dest_frame,
                    stop: false,
                    speed_bits: 30.0f32.to_bits(),
                    dist_bits: 1000.0f32.to_bits(),
                    factor_bits: 1.0f32.to_bits(),
                },
                RuntimeEffect::EntityCarEscape {
                    actor: owner,
                    car,
                    target,
                    destination: dest_frame,
                    stop: true,
                    speed_bits: 30.0f32.to_bits(),
                    dist_bits: 1000.0f32.to_bits(),
                    factor_bits: 1.0f32.to_bits(),
                },
                RuntimeEffect::EntityCarEscape {
                    actor: owner,
                    car,
                    target,
                    destination: dest_frame,
                    stop: false,
                    speed_bits: 45.0f32.to_bits(),
                    dist_bits: 500.0f32.to_bits(),
                    factor_bits: 1.5f32.to_bits(),
                },
                RuntimeEffect::EntityCarEscape {
                    actor: owner,
                    car,
                    target,
                    destination: dest_frame,
                    stop: true,
                    speed_bits: 60.0f32.to_bits(),
                    dist_bits: 800.0f32.to_bits(),
                    factor_bits: 2.0f32.to_bits(),
                },
            ]
        );

        // Verify all 5 ENTITY_SETSTATE keyword mappings.
        let set_states: Vec<RuntimeEffect> = backend
            .events
            .iter()
            .copied()
            .filter(|e| matches!(e, RuntimeEffect::EntitySetState { .. }))
            .collect();
        assert_eq!(
            set_states,
            vec![
                RuntimeEffect::EntitySetState {
                    actor: owner,
                    state: 0,
                    substate: 2,
                    time_bits: 0.0f32.to_bits(),
                },
                RuntimeEffect::EntitySetState {
                    actor: owner,
                    state: 4,
                    substate: 1,
                    time_bits: 3.5f32.to_bits(),
                },
                RuntimeEffect::EntitySetState {
                    actor: owner,
                    state: 4,
                    substate: 0,
                    time_bits: 0.0f32.to_bits(),
                },
                RuntimeEffect::EntitySetState {
                    actor: owner,
                    state: 2,
                    substate: 2,
                    time_bits: 12.0f32.to_bits(),
                },
                RuntimeEffect::EntitySetState {
                    actor: owner,
                    state: 2,
                    substate: 0,
                    time_bits: 0.0f32.to_bits(),
                },
            ]
        );

        // Verify ENTITY_BLOCK_CHECKPOINT literal and float-register forms.
        let checkpoints: Vec<u16> = backend
            .events
            .iter()
            .filter_map(|e| match *e {
                RuntimeEffect::EntityBlockCheckpoint { actor, node_id } if actor == owner => {
                    Some(node_id)
                }
                _ => None,
            })
            .collect();
        assert_eq!(checkpoints, vec![123, 42]);

        // Verify ENEMY_GROUP_ADDCAR default + explicit factor, ignoring bogus token.
        let add_cars: Vec<RuntimeEffect> = backend
            .events
            .iter()
            .copied()
            .filter(|e| matches!(e, RuntimeEffect::EntityGroupAddCar { .. }))
            .collect();
        assert_eq!(
            add_cars,
            vec![
                RuntimeEffect::EntityGroupAddCar {
                    actor: owner,
                    group_id: 7,
                    car,
                    factor_bits: 1.0f32.to_bits(),
                },
                RuntimeEffect::EntityGroupAddCar {
                    actor: owner,
                    group_id: 7,
                    car,
                    factor_bits: 0.75f32.to_bits(),
                },
            ]
        );

        // Verify ENEMY_GROUP_CHCIPNI_HAJZLE bare and bracketed forms.
        let attacks: Vec<RuntimeEffect> = backend
            .events
            .iter()
            .copied()
            .filter(|e| matches!(e, RuntimeEffect::EntityGroupChcipniHajzle { .. }))
            .collect();
        assert_eq!(
            attacks,
            vec![
                RuntimeEffect::EntityGroupChcipniHajzle {
                    actor: owner,
                    group_id: 7,
                    target,
                },
                RuntimeEffect::EntityGroupChcipniHajzle {
                    actor: owner,
                    group_id: 7,
                    target,
                },
            ]
        );

        p.discard_runtime_host().unwrap();
    }

    #[test]
    fn m59a_enemy_getstate_and_enemy_watch_query_live_lookup_methods() {
        let mut backend = M59aBackend::default();
        let owner = ActorReferenceId::from_existing(910);
        let watcher = ActorReferenceId::from_existing(911);
        let target = ActorReferenceId::from_existing(912);
        backend
            .world
            .states
            .insert(owner, EntityProcessState::default());
        // Raw STOPPED + FIGHT (10003) should normalize to 3.0.
        backend.enemy_states.insert(owner, 10_003);
        backend.watch_result = true;

        let source = b"commandblock 1\ndim_flt 2\nenemy_getstate flt[0]\nenemy_watch act[0], act[1], flt[1], 0.65, 35.0\ncommandblock 0";
        let mut p = build_program(source, &mut backend);
        p.set_entity_vtable();
        p.set_owner(Some(owner)).unwrap();
        let progress = p.init_fresh_runtime(&mut backend).unwrap();
        assert_eq!(progress.errors, 0);
        {
            let fields = &mut p.runtime.as_mut().unwrap().fields;
            fields.actor_count = 2;
            fields.actors = Some(
                vec![
                    RuntimeReferenceSlot::Reference(watcher),
                    RuntimeReferenceSlot::Reference(target),
                ]
                .into_boxed_slice(),
            );
        }

        p.call_owned_process(16, &mut DispatchBudget::new(32).unwrap(), &mut backend)
            .unwrap();

        let floats = p.runtime().unwrap().fields.floats.as_deref().unwrap();
        assert_eq!(floats[0], 3.0);
        assert_eq!(floats[1], 1.0);
        assert_eq!(backend.watch_calls, vec![(watcher, target, 35.0, 0.65)]);
        p.discard_runtime_host().unwrap();
    }

    #[derive(Default)]
    struct M62aBackend {
        next: u64,
        world: M59aWorld,
        events: Vec<RuntimeEffect>,
        frame_on: HashMap<FrameReferenceId, bool>,
        airplane_destroyed: HashMap<ActorReferenceId, Option<bool>>,
        wagon_last_node: HashMap<ActorReferenceId, Option<i32>>,
        car_in_water: HashMap<ActorReferenceId, Option<bool>>,
        duplicate_result: HashMap<(ActorReferenceId, bool), Option<ActorReferenceId>>,
        duplicate_calls: Vec<(ActorReferenceId, bool)>,
        human_box: HashMap<ActorReferenceId, Option<Option<i32>>>,
        ctrl_values: HashMap<(i32, bool), f32>,
        ctrl_calls: Vec<(i32, bool)>,
        telephone_frames: HashSet<FrameReferenceId>,
        pumper_status: HashMap<u32, i32>,
        car_boxes: HashMap<(ActorReferenceId, i32), Option<i32>>,
        human_anim_id: HashMap<ActorReferenceId, Option<i32>>,
        valid_taxi_passenger: bool,
        remote_programs: HashMap<ActorReferenceId, CProgram>,
        leased_actors: HashMap<ActorReferenceId, ProgramVtable>,
    }

    impl ProgramBackend for M62aBackend {
        fn allocate(
            &mut self,
            _: &CProgram,
            _: ProgramBuffer,
            _: u32,
        ) -> Result<ProgramAllocation, String> {
            self.next += 1;
            Ok(ProgramAllocation(self.next))
        }
        fn free(
            &mut self,
            _: &CProgram,
            _: ProgramBuffer,
            _: Option<ProgramAllocation>,
        ) -> Result<(), String> {
            Ok(())
        }
    }

    impl RuntimeBackend for M62aBackend {
        fn effect(
            &mut self,
            _: RuntimeView<'_>,
            effect: RuntimeEffect,
            _: Option<&ScalarParameter>,
        ) -> Result<(), String> {
            self.events.push(effect);
            Ok(())
        }
        fn lookup_world(&mut self) -> Result<&mut dyn LookupWorldBackend, LookupError> {
            Ok(&mut self.world)
        }
        fn script_register_source(
            &mut self,
            actor: ActorReferenceId,
        ) -> Result<ScriptRegisterSource<'_>, RuntimeError> {
            if let Some(&vtable) = self.leased_actors.get(&actor) {
                return Ok(ScriptRegisterSource::Leased(vtable));
            }
            if let Some(program) = self.remote_programs.get(&actor) {
                return Ok(ScriptRegisterSource::Stored(program));
            }
            Ok(ScriptRegisterSource::Unscripted)
        }
        fn script_frame_is_on(&mut self, frame: FrameReferenceId) -> Result<bool, RuntimeError> {
            Ok(self.frame_on.get(&frame).copied().unwrap_or(false))
        }
        fn script_airplane_is_destroyed(
            &mut self,
            actor: ActorReferenceId,
        ) -> Result<Option<bool>, RuntimeError> {
            Ok(self.airplane_destroyed.get(&actor).copied().flatten())
        }
        fn script_wagon_last_node(
            &mut self,
            actor: ActorReferenceId,
        ) -> Result<Option<i32>, RuntimeError> {
            Ok(self.wagon_last_node.get(&actor).copied().flatten())
        }
        fn script_car_in_water(
            &mut self,
            actor: ActorReferenceId,
        ) -> Result<Option<bool>, RuntimeError> {
            Ok(self.car_in_water.get(&actor).copied().flatten())
        }
        fn script_actor_duplicate(
            &mut self,
            source: ActorReferenceId,
            plain_actor: bool,
        ) -> Result<Option<ActorReferenceId>, RuntimeError> {
            self.duplicate_calls.push((source, plain_actor));
            Ok(self
                .duplicate_result
                .get(&(source, plain_actor))
                .copied()
                .flatten())
        }
        fn script_human_have_box(
            &mut self,
            actor: ActorReferenceId,
        ) -> Result<Option<Option<i32>>, RuntimeError> {
            Ok(self.human_box.get(&actor).copied().flatten())
        }
        fn script_ctrl_read(
            &mut self,
            control_id: i32,
            pressed: bool,
        ) -> Result<f32, RuntimeError> {
            self.ctrl_calls.push((control_id, pressed));
            Ok(self
                .ctrl_values
                .get(&(control_id, pressed))
                .copied()
                .unwrap_or(0.0))
        }
        fn script_frame_is_telephone(
            &mut self,
            frame: FrameReferenceId,
        ) -> Result<bool, RuntimeError> {
            Ok(self.telephone_frames.contains(&frame))
        }
        fn script_pumper_can_work(&mut self, pumper_id: u32) -> Result<i32, RuntimeError> {
            Ok(self.pumper_status.get(&pumper_id).copied().unwrap_or(-1))
        }
        fn script_car_box_count(
            &mut self,
            car: ActorReferenceId,
            group_id: i32,
        ) -> Result<Option<i32>, RuntimeError> {
            Ok(self.car_boxes.get(&(car, group_id)).copied().flatten())
        }
        fn script_human_act_anim_id(
            &mut self,
            actor: ActorReferenceId,
        ) -> Result<Option<i32>, RuntimeError> {
            Ok(self.human_anim_id.get(&actor).copied().flatten())
        }
        fn script_is_valid_taxi_passenger(&mut self) -> Result<bool, RuntimeError> {
            Ok(self.valid_taxi_passenger)
        }
    }

    fn build_m62a_program(source: &[u8], backend: &mut M62aBackend) -> CProgram {
        let mut p = CProgram::construct(ProgramSeed {
            address_high_byte: 0x81,
            padding_0d: [5; 3],
            words_1c_2c: [0xdeadbeef; 5],
            padding_31: [7; 3],
            word_40: 0x12345678,
            bytes_64: [0xff; 4],
        });
        p.set_source_code(Some(source), backend).unwrap();
        p
    }

    #[test]
    fn m62a_runtime_effect_size_remains_within_80_bytes() {
        assert!(
            std::mem::size_of::<RuntimeEffect>() <= 80,
            "RuntimeEffect grew to {} bytes (limit 80)",
            std::mem::size_of::<RuntimeEffect>()
        );
    }

    #[test]
    fn m62a_setpiece_chapter_and_mode_base_opcodes_compile_and_execute() {
        let mut backend = M62aBackend::default();
        let owner = ActorReferenceId::from_existing(1000);
        let plane = ActorReferenceId::from_existing(1001);
        let wagon = ActorReferenceId::from_existing(1002);
        let car = ActorReferenceId::from_existing(1003);
        let human = ActorReferenceId::from_existing(1004);
        let bridge = ActorReferenceId::from_existing(1005);
        let dup_out = ActorReferenceId::from_existing(1006);
        let frm_on = FrameReferenceId::from_existing(2001);
        let frm_off = FrameReferenceId::from_existing(2002);
        let frm_phone = FrameReferenceId::from_existing(2003);
        let frm_swing = FrameReferenceId::from_existing(2004);

        backend.frame_on.insert(frm_on, true);
        backend.frame_on.insert(frm_off, false);
        backend.airplane_destroyed.insert(plane, Some(true));
        backend.airplane_destroyed.insert(car, None);
        backend.wagon_last_node.insert(wagon, Some(14));
        backend.car_in_water.insert(car, Some(true));
        backend.duplicate_result.insert((car, false), Some(dup_out));
        backend.duplicate_result.insert((plane, true), None);
        backend.human_box.insert(human, Some(Some(5)));
        backend.human_box.insert(car, None);
        backend.ctrl_values.insert((0x0c, false), 0.75); // FIRE
        backend.ctrl_values.insert((0x29, true), 1.0); // HANDBRAKE
        backend.telephone_frames.insert(frm_phone);
        backend.pumper_status.insert(7, 1);
        backend.pumper_status.insert(8, 0);
        backend.car_boxes.insert((car, 3), Some(6));
        backend.human_anim_id.insert(human, Some(42));
        backend.valid_taxi_passenger = true;

        let source = concat!(
            "commandblock 1\n",
            "dim_flt 20\n",
            "let flt[2] = 99.0\n",
            "let flt[4] = 99.0\n",
            "let flt[7] = 99.0\n",
            "let flt[13] = 99.0\n",
            // Airplanes: 54, 55, 145, 341
            "airplane_start 0, 2, 180.0\n",
            "airplane_start2 0\n",
            "airplane_isdestroyed 0, 0\n",
            "airplane_isdestroyed 2, 2\n",
            "airplaneshowdamage 0, 1\n",
            // Frame / Wagons: 16, 160, 161
            "frm_ison 0, 1\n",
            "frm_ison 1, 3\n",
            "frm_ison 4, 4\n",
            "wagon_setevent 1, 77\n",
            "wagon_getlastnode 1, 5\n",
            // Crates / Trucks / Car Props: 141, 162, 173, 222, 338, 390
            "car_setdooropen 2, 1, 150.0\n",
            "car_setdooropen 2, 0, -25.0\n",
            "car_setdooropen 2, -1, 50.0\n",
            "car_setspeccoll 2, 1\n",
            "setmodeltocar 0\n",
            "human_havebox 3, 6\n",
            "human_havebox 2, 7\n",
            "human_havebox 3, 8, 9\n",
            "human_entertotruck 3, 2, 1\n",
            "poczkurvenychbedencar 2, 10, 3\n",
            // Steamboat / Bridge / Camera Swing: 53, 302, 316
            "camera_setswing 1, 45.0, 3\n",
            "camera_setswing 0, 0.0, 99\n",
            "setplayerwfallevent 3, 55\n",
            "setplayerwfallevent 99, 55\n",
            "bridge_shutdown 4, 1\n",
            // Actor Dup / Del / NPC Kill / M7 Police: 219, 220, 342, 393
            "actor_duplicate 2, 5, 0\n",
            "actor_duplicate 0, 6, 1\n",
            "actor_delete 5\n",
            "setnpckillevent 3, 88, \"enemy_guard\"\n",
            "m7_zastavzkurvenepolise\n",
            // Tutorial / Freeride / Extreme: 203, 297, 298, 314, 328, 368, 384, 391, 394
            "car_inwater 2, 11\n",
            "ctrl_read 12, FIRE\n",
            "ctrl_read 13, UNKNOWN_CTRL\n",
            "ctrl_readex 14, handbrake\n",
            "frameistelephone 2, 15\n",
            "frameistelephone 4, 16\n",
            "citycaching_tick\n",
            "taxidriver_enable 1\n",
            "pumper_canwork 7, 17\n",
            "pumper_canwork 8, 18\n",
            "human_getactanimid 3, 19\n",
            "isvalidtaxipassenger 9\n",
            "commandblock 0"
        );

        let mut p = build_m62a_program(source.as_bytes(), &mut backend);
        p.set_owner(Some(owner)).unwrap();
        let progress = p.init_fresh_runtime(&mut backend).unwrap();
        assert_eq!(progress.errors, 0);
        {
            let fields = &mut p.runtime.as_mut().unwrap().fields;
            fields.actor_count = 7;
            fields.actors = Some(
                vec![
                    RuntimeReferenceSlot::Reference(plane),
                    RuntimeReferenceSlot::Reference(wagon),
                    RuntimeReferenceSlot::Reference(car),
                    RuntimeReferenceSlot::Reference(human),
                    RuntimeReferenceSlot::Reference(bridge),
                    RuntimeReferenceSlot::Empty,
                    RuntimeReferenceSlot::Reference(car), // cleared by ACTOR_DUPLICATE miss
                ]
                .into_boxed_slice(),
            );
            fields.frame_count = 5;
            fields.frames = Some(
                vec![
                    RuntimeReferenceSlot::Reference(frm_on),
                    RuntimeReferenceSlot::Reference(frm_off),
                    RuntimeReferenceSlot::Reference(frm_phone),
                    RuntimeReferenceSlot::Reference(frm_swing),
                    RuntimeReferenceSlot::Empty,
                ]
                .into_boxed_slice(),
            );
        }

        p.call_owned_process(16, &mut DispatchBudget::new(128).unwrap(), &mut backend)
            .unwrap();

        let fields = &p.runtime().unwrap().fields;
        let flts = fields.floats.as_deref().unwrap();
        // AIRPLANE_ISDESTROYED: airplane -> 1.0, non-airplane preserves 99.0.
        assert_eq!(flts[0], 1.0);
        assert_eq!(flts[2], 99.0);
        // FRM_ISON: on -> 1.0, off -> 0.0, null frame preserves 99.0.
        assert_eq!(flts[1], 1.0);
        assert_eq!(flts[3], 0.0);
        assert_eq!(flts[4], 99.0);
        // WAGON_GETLASTNODE: 14.0.
        assert_eq!(flts[5], 14.0);
        // HUMAN_HAVEBOX: 2-arg -> 1.0, non-human preserves 99.0, 3-arg quirk writes box_index (5.0) to flt[8].
        assert_eq!(flts[6], 1.0);
        assert_eq!(flts[7], 99.0);
        assert_eq!(flts[8], 5.0);
        // ISVALIDTAXIPASSENGER -> flt[9] = 1.0.
        assert_eq!(flts[9], 1.0);
        // POCZKURVENYCHBEDENCAR -> 6.0.
        assert_eq!(flts[10], 6.0);
        // CAR_INWATER -> 1.0.
        assert_eq!(flts[11], 1.0);
        // CTRL_READ / CTRL_READEX: FIRE -> 0.75, unknown (-1) preserves 99.0, HANDBRAKE -> 1.0.
        assert_eq!(flts[12], 0.75);
        assert_eq!(flts[13], 99.0);
        assert_eq!(flts[14], 1.0);
        assert_eq!(backend.ctrl_calls, vec![(0x0c, false), (0x29, true)]);
        // FRAMEISTELEPHONE: phone -> 1.0, null frame -> 0.0.
        assert_eq!(flts[15], 1.0);
        assert_eq!(flts[16], 0.0);
        // PUMPER_CANWORK: id 7 -> 1.0, id 8 -> 0.0.
        assert_eq!(flts[17], 1.0);
        assert_eq!(flts[18], 0.0);
        // HUMAN_GETACTANIMID: 42.0.
        assert_eq!(flts[19], 42.0);

        // ACTOR_DUPLICATE: reg 5 receives dup_out, reg 6 cleared to Empty on miss.
        assert_eq!(fields.get_actor_reg(5), Some(dup_out));
        assert_eq!(fields.get_actor_reg(6), None);
        assert_eq!(backend.duplicate_calls, vec![(car, false), (plane, true)]);

        // Verify all emitted SetpieceOp and SetNpcKillEvent effects.
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::AirplaneStart,
            target: SetpieceTarget::Actor(plane),
            arg0: 2,
            arg1: 0,
            arg2_bits: (180.0f32 / 3.6).to_bits(),
        }));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::AirplaneStart2,
            target: SetpieceTarget::Actor(plane),
            arg0: 0,
            arg1: 0,
            arg2_bits: 0,
        }));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::AirplaneShowDamage,
            target: SetpieceTarget::Actor(plane),
            arg0: 1,
            arg1: 0,
            arg2_bits: 0,
        }));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::WagonSetEvent,
            target: SetpieceTarget::ActorPair(wagon, owner),
            arg0: 77,
            arg1: 0,
            arg2_bits: 0,
        }));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::CarSetDoorOpen,
            target: SetpieceTarget::Actor(car),
            arg0: 1,
            arg1: 0,
            arg2_bits: 1.0f32.to_bits(),
        }));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::CarSetDoorOpen,
            target: SetpieceTarget::Actor(car),
            arg0: 0,
            arg1: 0,
            arg2_bits: 0.0f32.to_bits(),
        }));
        // Negative seat must NOT emit CarSetDoorOpen.
        assert!(!backend.events.iter().any(|e| matches!(
            e,
            RuntimeEffect::SetpieceOp {
                op: SetpieceOpKind::CarSetDoorOpen,
                arg0: -1,
                ..
            }
        )));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::CarSetSpecColl,
            target: SetpieceTarget::Actor(car),
            arg0: 1,
            arg1: 0,
            arg2_bits: 0,
        }));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::SetModelToCar,
            target: SetpieceTarget::Frame(frm_on),
            arg0: 0,
            arg1: 0,
            arg2_bits: 0,
        }));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::HumanEnterToTruck,
            target: SetpieceTarget::ActorPair(human, car),
            arg0: 1,
            arg1: 0,
            arg2_bits: 0,
        }));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::CameraSetSwing,
            target: SetpieceTarget::Frame(frm_swing),
            arg0: 1,
            arg1: 0,
            arg2_bits: (45.0f32 * 0.01).to_bits(),
        }));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::CameraSetSwing,
            target: SetpieceTarget::None,
            arg0: 0,
            arg1: 0,
            arg2_bits: 0.0f32.to_bits(),
        }));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::SetPlayerWFallEvent,
            target: SetpieceTarget::Actor(human),
            arg0: 55,
            arg1: 0,
            arg2_bits: 0,
        }));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::SetPlayerWFallEvent,
            target: SetpieceTarget::None,
            arg0: 0,
            arg1: 0,
            arg2_bits: 0,
        }));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::BridgeShutdown,
            target: SetpieceTarget::Actor(bridge),
            arg0: 1,
            arg1: 0,
            arg2_bits: 0,
        }));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::ActorDelete,
            target: SetpieceTarget::Actor(dup_out),
            arg0: 0,
            arg1: 0,
            arg2_bits: 0,
        }));
        let mut expected_kill_name = [0u8; 32];
        expected_kill_name[..11].copy_from_slice(b"enemy_guard");
        assert!(backend.events.contains(&RuntimeEffect::SetNpcKillEvent {
            actor: human,
            event_id: 88,
            name: expected_kill_name,
            name_len: 11,
        }));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::M7StopMotorizedPolice,
            target: SetpieceTarget::None,
            arg0: 0,
            arg1: 0,
            arg2_bits: 0,
        }));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::CityCachingTick,
            target: SetpieceTarget::None,
            arg0: 0,
            arg1: 0,
            arg2_bits: 0,
        }));
        assert!(backend.events.contains(&RuntimeEffect::SetpieceOp {
            op: SetpieceOpKind::TaxiDriverEnable,
            target: SetpieceTarget::None,
            arg0: 1,
            arg1: 0,
            arg2_bits: 0,
        }));

        p.discard_runtime_host().unwrap();
    }

    #[test]
    fn m62a_remote_register_reads_and_writes_cover_stored_self_and_unscripted() {
        let mut backend = M62aBackend::default();
        let owner = ActorReferenceId::from_existing(3000);
        let peer = ActorReferenceId::from_existing(3001);
        let unscripted = ActorReferenceId::from_existing(3002);
        let remote_actor_val = ActorReferenceId::from_existing(3003);
        let local_actor_val = ActorReferenceId::from_existing(3004);
        let remote_frame_val = FrameReferenceId::from_existing(4001);
        let local_frame_val = FrameReferenceId::from_existing(4002);

        // Prepare stored peer CProgram with populated registers.
        let mut peer_prog = build_m62a_program(b"end", &mut backend);
        peer_prog.set_owner(Some(peer)).unwrap();
        peer_prog.init_fresh_runtime(&mut backend).unwrap();
        {
            let fields = &mut peer_prog.runtime.as_mut().unwrap().fields;
            fields.frame_count = 2;
            fields.frames = Some(
                vec![
                    RuntimeReferenceSlot::Reference(remote_frame_val),
                    RuntimeReferenceSlot::Empty,
                ]
                .into_boxed_slice(),
            );
            fields.actor_count = 2;
            fields.actors = Some(
                vec![
                    RuntimeReferenceSlot::Reference(remote_actor_val),
                    RuntimeReferenceSlot::Empty,
                ]
                .into_boxed_slice(),
            );
        }
        backend.remote_programs.insert(peer, peer_prog);
        backend.leased_actors.insert(owner, ProgramVtable::Base);

        let source = concat!(
            "commandblock 1\n",
            "dim_flt 3\n",
            "let flt[0] = 12.5\n",
            // GET_REMOTE_FRAME / GET_REMOTE_ACTOR from peer, unscripted, and self (leased)
            "get_remote_frame 1, 1, 0\n",
            "get_remote_frame 2, 2, 0\n",
            "get_remote_frame 3, 0, 0\n",
            "get_remote_actor 4, 1, 0\n",
            "get_remote_actor 5, 2, 0\n",
            "get_remote_actor 6, 0, 3\n",
            // SET_REMOTE_FLOAT/FRAME/ACTOR to peer (emits effect) and self (direct mutation)
            "set_remote_float 0, 1, 4\n",
            "set_remote_float 0, 0, 2\n",
            "set_remote_frame 0, 1, 5\n",
            "set_remote_frame 4, 1, 6\n",
            "set_remote_frame 0, 0, 4\n",
            "set_remote_actor 3, 1, 7\n",
            "set_remote_actor 7, 1, 8\n",
            "set_remote_actor 3, 0, 7\n",
            "commandblock 0"
        );

        let mut p = build_m62a_program(source.as_bytes(), &mut backend);
        p.set_owner(Some(owner)).unwrap();
        let progress = p.init_fresh_runtime(&mut backend).unwrap();
        assert_eq!(progress.errors, 0);
        {
            let fields = &mut p.runtime.as_mut().unwrap().fields;
            fields.actor_count = 8;
            fields.actors = Some(
                vec![
                    RuntimeReferenceSlot::Reference(owner),      // act[0] = self
                    RuntimeReferenceSlot::Reference(peer),       // act[1] = peer
                    RuntimeReferenceSlot::Reference(unscripted), // act[2] = unscripted
                    RuntimeReferenceSlot::Reference(local_actor_val), // act[3]
                    RuntimeReferenceSlot::Empty,                 // act[4] <- peer.act[0]
                    RuntimeReferenceSlot::Reference(local_actor_val), // act[5] preserved by unscripted
                    RuntimeReferenceSlot::Empty,                      // act[6] <- self.act[3]
                    RuntimeReferenceSlot::Empty, // act[7] null src, then self-written
                ]
                .into_boxed_slice(),
            );
            fields.frame_count = 5;
            fields.frames = Some(
                vec![
                    RuntimeReferenceSlot::Reference(local_frame_val), // frm[0]
                    RuntimeReferenceSlot::Empty,                      // frm[1] <- peer.frm[0]
                    RuntimeReferenceSlot::Reference(local_frame_val), // frm[2] preserved by unscripted
                    RuntimeReferenceSlot::Empty,                      // frm[3] <- self.frm[0]
                    RuntimeReferenceSlot::Empty, // frm[4] null src, then self-written
                ]
                .into_boxed_slice(),
            );
        }

        p.call_owned_process(16, &mut DispatchBudget::new(64).unwrap(), &mut backend)
            .unwrap();

        let fields = &p.runtime().unwrap().fields;
        // Remote reads:
        assert_eq!(fields.get_frame_reg(1), Some(remote_frame_val));
        assert_eq!(fields.get_frame_reg(2), Some(local_frame_val));
        assert_eq!(fields.get_frame_reg(3), Some(local_frame_val));
        assert_eq!(fields.get_actor_reg(4), Some(remote_actor_val));
        assert_eq!(fields.get_actor_reg(5), Some(local_actor_val));
        assert_eq!(fields.get_actor_reg(6), Some(local_actor_val));
        // Self writes via SET_REMOTE_*:
        assert_eq!(fields.floats.as_deref().unwrap()[2], 12.5);
        assert_eq!(fields.get_frame_reg(4), Some(local_frame_val));
        assert_eq!(fields.get_actor_reg(7), Some(local_actor_val));

        // Emitted cross-script writes to peer (not for self!):
        let writes: Vec<RuntimeEffect> = backend
            .events
            .iter()
            .copied()
            .filter(|e| matches!(e, RuntimeEffect::RemoteRegisterWrite { .. }))
            .collect();
        assert_eq!(
            writes,
            vec![
                RuntimeEffect::RemoteRegisterWrite {
                    target: peer,
                    remote_reg: 4,
                    value: RemoteRegisterValue::Float(12.5f32.to_bits()),
                },
                RuntimeEffect::RemoteRegisterWrite {
                    target: peer,
                    remote_reg: 5,
                    value: RemoteRegisterValue::Frame(Some(local_frame_val)),
                },
                RuntimeEffect::RemoteRegisterWrite {
                    target: peer,
                    remote_reg: 6,
                    value: RemoteRegisterValue::Frame(None),
                },
                RuntimeEffect::RemoteRegisterWrite {
                    target: peer,
                    remote_reg: 7,
                    value: RemoteRegisterValue::Actor(Some(local_actor_val)),
                },
                RuntimeEffect::RemoteRegisterWrite {
                    target: peer,
                    remote_reg: 8,
                    value: RemoteRegisterValue::Actor(None),
                },
            ]
        );

        p.discard_runtime_host().unwrap();
        for mut rp in backend.remote_programs.into_values() {
            rp.discard_runtime_host().unwrap();
        }
    }

    #[test]
    fn m62a_entity_railway_and_box_opcodes_and_malformed_rejections() {
        // Verify malformed parameter rejection for all moved ExtendedParameter opcodes.
        for invalid in [
            "camera_setswing 1, 20.0",
            "camera_setswing 1, 20.0, 0, extra",
            "airplane_start 0, 1",
            "airplane_start 0, 1, 100.0, extra",
            "car_setdooropen 0, 1",
            "car_setdooropen 0, 1, 50.0, extra",
            "setnpckillevent 0, 1",
            "setnpckillevent 0, 1, unquoted",
            "setnpckillevent 0, 1, \"1234567890123456789012345678901\"",
            "setnpckillevent 0, 1, \"ok\", extra",
        ] {
            let mut backend = M62aBackend::default();
            let src = format!("{invalid}\nend");
            let mut p = build_m62a_program(src.as_bytes(), &mut backend);
            let progress = p.init_fresh_runtime(&mut backend).unwrap();
            assert_eq!((progress.accepted, progress.errors), (1, 1), "{invalid}");
            p.discard_runtime_host().unwrap();
        }

        // Verify all 5 entity railway/box opcodes (0x1015, 0x101b, 0x101e, 0x101f, 0x1020).
        let mut backend = M62aBackend::default();
        let owner = ActorReferenceId::from_existing(5000);
        backend
            .world
            .states
            .insert(owner, EntityProcessState::default());

        let source = concat!(
            "commandblock 1\n",
            "enemy_use_railway 12.5\n",
            "enemy_exit_railway\n",
            "enemy_box_goto 3\n",
            "entity_box_goto 4, 1.25\n",
            "enemy_box_take 4\n",
            "enemy_box_put\n",
            "commandblock 0"
        );
        let mut p = build_m62a_program(source.as_bytes(), &mut backend);
        p.set_entity_vtable();
        p.set_owner(Some(owner)).unwrap();
        let progress = p.init_fresh_runtime(&mut backend).unwrap();
        assert_eq!(progress.errors, 0);

        p.call_owned_process(16, &mut DispatchBudget::new(64).unwrap(), &mut backend)
            .unwrap();

        let ops: Vec<RuntimeEffect> = backend
            .events
            .iter()
            .copied()
            .filter(|e| matches!(e, RuntimeEffect::SetpieceOp { .. }))
            .collect();
        assert_eq!(
            ops,
            vec![
                RuntimeEffect::SetpieceOp {
                    op: SetpieceOpKind::EntityUseRailway,
                    target: SetpieceTarget::Actor(owner),
                    arg0: 0,
                    arg1: 0,
                    arg2_bits: (12.5f32 * 12.5).to_bits(),
                },
                RuntimeEffect::SetpieceOp {
                    op: SetpieceOpKind::EntityExitRailway,
                    target: SetpieceTarget::Actor(owner),
                    arg0: 0,
                    arg1: 0,
                    arg2_bits: 0,
                },
                RuntimeEffect::SetpieceOp {
                    op: SetpieceOpKind::EntityBoxGoto,
                    target: SetpieceTarget::Actor(owner),
                    arg0: 3,
                    arg1: 0,
                    arg2_bits: 2.0f32.to_bits(),
                },
                RuntimeEffect::SetpieceOp {
                    op: SetpieceOpKind::EntityBoxGoto,
                    target: SetpieceTarget::Actor(owner),
                    arg0: 4,
                    arg1: 0,
                    arg2_bits: 1.25f32.to_bits(),
                },
                RuntimeEffect::SetpieceOp {
                    op: SetpieceOpKind::EntityBoxTake,
                    target: SetpieceTarget::Actor(owner),
                    arg0: 4,
                    arg1: 0,
                    arg2_bits: 0,
                },
                RuntimeEffect::SetpieceOp {
                    op: SetpieceOpKind::EntityBoxPut,
                    target: SetpieceTarget::Actor(owner),
                    arg0: 0,
                    arg1: 0,
                    arg2_bits: 0,
                },
            ]
        );
        p.discard_runtime_host().unwrap();
    }
}
