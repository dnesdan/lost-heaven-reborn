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
#[path = "program_runtime/actor_dispatch.rs"]
mod actor_dispatch;
#[path = "program_runtime/backend.rs"]
mod backend;
pub(crate) use backend::ScriptEnergyChange;
pub use backend::{
    MissionRacePoll, RemoteRegisterValue, RuntimeBackend, RuntimeEffect, RuntimeError,
    ScriptEnergyCommand, ScriptExplosion, ScriptFilmCommand, ScriptLoadDifferences,
    ScriptLookTarget, SessionCommand, SetpieceOpKind, SetpieceTarget,
};
#[path = "program_runtime/compiler.rs"]
mod compiler;
#[path = "program_runtime/entity_dispatch.rs"]
mod entity_dispatch;
#[path = "program_runtime/extended_decode.rs"]
mod extended_decode;
use extended_decode::{decode_extended_parameter, supports_extended_opcode, ExtendedTokens};
pub use extended_decode::{is_runtime_opcode_supported, ExtendedParameter};
#[path = "program_runtime/flow_dispatch.rs"]
mod flow_dispatch;
#[path = "program_runtime/vm_snapshot.rs"]
mod vm_snapshot;
pub use vm_snapshot::FullVmProgramSnapshot;
#[path = "program_runtime/world_dispatch.rs"]
mod world_dispatch;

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
            &mut compiler::Compiler {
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

/// Control outcome returned by domain dispatchers called from [`Process::execute`].
pub(super) enum ExecuteControl {
    Continue,
    Return(Option<Box<[u8]>>),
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
            40 | 41 | 86..=88 | 108..=110 | 144 | 205 | 225 | 226 | 300 | 349 => {
                self.dispatch_scene_object(state, opcode)?;
            }
            139 => self.force_arrest(state)?,
            83 => self.dispatch_human_look_to_frame(state)?,
            325 => self.dispatch_sound_get_volume(state)?,
            345 => self.dispatch_human_throw_grenade(state)?,
            379 => self.dispatch_npc_shutup(state)?,
            382 => self.dispatch_enemy_get_hostile_state(state)?,
            383 => self.dispatch_human_shutup(state)?,
            212 => self.angle_between_actors(state)?,
            34
            | 11
            | 12
            | 0
            | 70
            | 71
            | 20
            | 5
            | 56
            | 171
            | 236
            | 35
            | 1
            | 2
            | 3
            | 4
            | 6
            | 7
            | 8
            | 9
            | 10
            | 73
            | 74
            | 75
            | 27
            | 28
            | 29
            | 241..=246
            | 308
            | 309
            | 310
            | 311
            | 353
            | 354
            | 209
            | 210 => {
                if let ExecuteControl::Return(ret) =
                    self.dispatch_flow(state, opcode, delta, &mut advance)?
                {
                    return Ok(ret);
                }
            }
            174
            | 26
            | 132
            | 103
            | 102
            | 211
            | 101
            | 82
            | 352
            | 57
            | 105
            | 143
            | 151
            | 152
            | 215
            | 216
            | 339
            | 340
            | 112
            | 115
            | 117
            | 116
            | 128
            | 131
            | 170
            | 224
            | 222
            | 338
            | 342
            | 391
            | 14
            | 17
            | 39
            | 125
            | 233
            | 299
            | 360
            | 250
            | 124
            | 58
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
            | 392
            | 147
            | 204
            | 149
            | 150
            | 148
            | 191
            | 206
            | 235
            | 249
            | 256
            | 16
            | 54
            | 55
            | 141
            | 145
            | 160
            | 161
            | 162
            | 173
            | 203
            | 219
            | 220
            | 341
            | 390
            | 296
            | 306
            | 323
            | 385
            | 297
            | 298
            | 302
            | 314
            | 368
            | 384
            | 393
            | 394 => {
                self.dispatch_actor(state, opcode, &mut advance)?;
            }
            78
            | 79
            | 80
            | 181
            | 184..=186
            | 187
            | 188
            | 189
            | 190
            | 335
            | 336
            | 351
            | 318
            | 319
            | 36
            | 42
            | 43
            | 357
            | 44
            | 45
            | 46
            | 47
            | 183
            | 324
            | 53
            | 30
            | 217
            | 234
            | 122
            | 136
            | 137
            | 138
            | 377
            | 378
            | 175
            | 176..=178
            | 179
            | 121
            | 313
            | 332
            | 333
            | 334
            | 364
            | 365
            | 367
            | 366
            | 370
            | 371
            | 135
            | 51
            | 164
            | 165
            | 166
            | 239
            | 240
            | 50
            | 123
            | 85
            | 317
            | 389
            | 37
            | 52
            | 207
            | 208
            | 350
            | 388
            | 129
            | 130
            | 84
            | 69
            | 68
            | 49
            | 81
            | 180
            | 168
            | 167
            | 95
            | 213
            | 307
            | 31
            | 104
            | 316
            | 328 => {
                if let ExecuteControl::Return(ret) =
                    self.dispatch_world(state, opcode, &mut advance)?
                {
                    return Ok(ret);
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
#[path = "program_runtime/inline_tests.rs"]
mod inline_tests;
