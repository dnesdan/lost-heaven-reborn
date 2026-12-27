//! Game.exe's live command scheduler (entry RVA 0x6ccb0), with a bounded
//! fixed-program adapter for selected base-dispatcher control and startup commands.
//! Names here are descriptive working names; no original Game symbols are claimed.
//! The adapter is not the original compiler, actor dispatcher, or full command VM.

use crate::named_script::{ProgramScheduler, ResetState};
use crate::replay_state::{self, ReplayError, ReplayOwnerId, ReplayReadBackend};
use crate::script_lookup::{self, LookupError, LookupWorldBackend};
use lhr_assets::script::parse_script;

/// Identity of retained eight-byte instruction storage, independent of its live length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InstructionView {
    pub allocation: u32,
    pub count: u32,
}

/// Every read is live. A callback may rebase/shrink storage, replace its dispatch
/// table, or synchronously invoke `run_scheduler` again. Implementations must report
/// unavailable storage/callees, including allocations invalidated by callbacks.
pub trait SchedulerBackend {
    type Error;
    fn instructions(&self) -> Result<Option<InstructionView>, Self::Error>;
    fn opcode(&self, allocation: u32, index: u32) -> Result<u32, Self::Error>;
    /// Invoke the currently bound virtual slot +0x1c, rather than a cached callee.
    fn dispatch(&mut self, state: &mut ResetState, delta: i32) -> Result<(), Self::Error>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SchedulerError<E> {
    Backend(E),
    BudgetExhausted,
    InvalidBudget,
    InvalidCount(u32),
}

/// Additional project work limit. The native scheduler has no dispatch limit.
/// The caller may reuse it across sequential invocations. Reentrant callbacks
/// must independently bound their nested invocations; this API does not pass
/// the outer budget to them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DispatchBudget {
    remaining: usize,
}
impl DispatchBudget {
    pub fn new(dispatches: usize) -> Result<Self, SchedulerError<std::convert::Infallible>> {
        if dispatches == 0 || dispatches > 1_000_000 {
            return Err(SchedulerError::InvalidBudget);
        }
        Ok(Self {
            remaining: dispatches,
        })
    }
    pub fn remaining(&self) -> usize {
        self.remaining
    }

    /// A nested actor callback can spend part of the outer tick's allowance.
    pub(crate) fn limit_to(&mut self, remaining: usize) {
        self.remaining = self.remaining.min(remaining);
    }
}

/// The native unsigned PC guard, END pre-clear, unchanged delta, and live rereads.
/// Null/empty/exhausted programs preserve continuation. A zero continuation does
/// not prevent the first dispatch. Errors preserve all changes already performed.
/// Valid backing spans are aligned eight-byte records below 2 GiB; malformed native
/// pointer arithmetic is outside this safe storage interface.
pub fn run_scheduler<B: SchedulerBackend>(
    state: &mut ResetState,
    backend: &mut B,
    delta: i32,
    budget: &mut DispatchBudget,
) -> Result<(), SchedulerError<B::Error>> {
    loop {
        let Some(view) = backend.instructions().map_err(SchedulerError::Backend)? else {
            return Ok(());
        };
        if view.count > 0x0fff_ffff {
            return Err(SchedulerError::InvalidCount(view.count));
        }
        if state.program_counter >= view.count {
            return Ok(());
        }
        // Safety limit is checked before the next dispatch's END pre-clear.
        if budget.remaining == 0 {
            return Err(SchedulerError::BudgetExhausted);
        }
        let opcode = backend
            .opcode(view.allocation, state.program_counter)
            .map_err(SchedulerError::Backend)?;
        if opcode == 6 {
            state.continuation = 0;
        }
        budget.remaining -= 1;
        backend
            .dispatch(state, delta)
            .map_err(SchedulerError::Backend)?;
        if state.continuation == 0 {
            return Ok(());
        }
    }
}

/// Original registry command names, with literal parameters only. Callers must
/// supply real world-effect implementations; the scheduler provides no no-op effects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartupCommand {
    GameNightMission(bool),
    UseLightcache,
    PoliceManagerOn {
        argument_0: i32,
        argument_1_nonzero: bool,
    },
    EnableMap(bool),
}

pub trait ScriptEffects {
    type Error;
    /// Runs synchronously after elapsed-time accumulation and before the common
    /// live-PC advance. Mutations and errors remain visible to the caller.
    fn execute(
        &mut self,
        command: StartupCommand,
        control: &mut ControlState,
        state: &mut ResetState,
        delta: i32,
    ) -> Result<(), Self::Error>;

    /// Lookup commands require an actual live world and a diagnostic backend.
    fn lookup_world(&mut self) -> Result<&mut dyn LookupWorldBackend, LookupError> {
        Err(LookupError::UnsupportedWorldBackend)
    }

    /// The original RECWAITFOREND caller needs a live replay predicate. Existing
    /// startup-effect backends remain valid and explicitly reject this dependency.
    fn replay_busy(&mut self) -> Result<bool, ReplayWaitError<Self::Error>> {
        Err(ReplayWaitError::UnsupportedBackend)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReplayWaitError<E> {
    UnsupportedBackend,
    Backend(E),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReplayScriptError<E, R> {
    Effects(E),
    Replay(ReplayError<R>),
}

/// Supplies an existing replay owner and live global/storage reads to the fixed
/// program adapter. This does not initialize a replay or simulate its update.
pub struct ReplayScriptEffects<'a, E, B> {
    pub effects: &'a mut E,
    pub replay: &'a B,
    pub owner: Option<ReplayOwnerId>,
}

impl<E: ScriptEffects, B: ReplayReadBackend> ScriptEffects for ReplayScriptEffects<'_, E, B> {
    type Error = ReplayScriptError<E::Error, B::Error>;
    fn execute(
        &mut self,
        command: StartupCommand,
        control: &mut ControlState,
        state: &mut ResetState,
        delta: i32,
    ) -> Result<(), Self::Error> {
        self.effects
            .execute(command, control, state, delta)
            .map_err(ReplayScriptError::Effects)
    }
    fn lookup_world(&mut self) -> Result<&mut dyn LookupWorldBackend, LookupError> {
        self.effects.lookup_world()
    }
    fn replay_busy(&mut self) -> Result<bool, ReplayWaitError<Self::Error>> {
        replay_state::is_busy(self.replay, self.owner)
            .map_err(|error| ReplayWaitError::Backend(ReplayScriptError::Replay(error)))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProgramError {
    Source(String),
    TooManyStatements,
    Allocation,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExecutionError<E> {
    UnsupportedCommand { line: usize, command: String },
    InvalidProgramCounter(u32),
    InvalidInstructionAllocation(u32),
    InvalidControlWord(u16),
    InvalidReturnStorage,
    ReturnStackLimit,
    UnsupportedReturnFlags(u16),
    UnsupportedInterruptState,
    UnsupportedEndContext,
    Effects(E),
    Replay(ReplayWaitError<E>),
    ReferenceSlots(ReferenceSlotError),
    Lookup(LookupError),
}

#[derive(Clone, Debug)]
enum Operation {
    Label(String),
    Goto(String),
    Gosub(String),
    Return,
    Wait(u32),
    RecWaitForEnd,
    CommandBlock(bool),
    DimAct(u32),
    DimFrm(u32),
    FindActor(i32, Vec<u8>),
    FindFrame(i32, Vec<u8>),
    End,
    Startup(StartupCommand),
    Unsupported(String),
}
impl Operation {
    fn opcode(&self) -> Option<u32> {
        Some(match self {
            Self::Label(_) => 0,
            Self::Goto(_) => 1,
            Self::Gosub(_) => 2,
            Self::Return => 3,
            Self::Wait(_) => 4,
            Self::RecWaitForEnd => 0x2e,
            Self::End => 6,
            Self::CommandBlock(_) => 34,
            Self::DimAct(_) => 0x0c,
            Self::DimFrm(_) => 0x0b,
            Self::FindActor(..) => 0x12,
            Self::FindFrame(..) => 0x0d,
            Self::Startup(StartupCommand::GameNightMission(_)) => 0x51,
            Self::Startup(StartupCommand::UseLightcache) => 0xb4,
            Self::Startup(StartupCommand::PoliceManagerOn { .. }) => 0x87,
            Self::Startup(StartupCommand::EnableMap(_)) => 0x139,
            Self::Unsupported(_) => return None,
        })
    }
}

/// A read-only executable subset of diagnostic source intake. Unsupported lines
/// remain explicit execution frontiers; they are never erased or executed as no-ops.
/// Original source bytes are not rewritten. This is not a claim of compiler parity.
#[derive(Clone, Debug)]
pub struct Program {
    operations: Vec<(usize, Operation)>,
}
impl Program {
    pub fn from_source(source: &str) -> Result<Self, ProgramError> {
        let parsed = parse_script(source).map_err(|e| ProgramError::Source(e.to_string()))?;
        if parsed.statements.len() > 16_383 {
            return Err(ProgramError::TooManyStatements);
        }
        let mut operations = Vec::new();
        operations
            .try_reserve_exact(parsed.statements.len())
            .map_err(|_| ProgramError::Allocation)?;
        let mut raw_lines = source.split('\n');
        let mut raw_line = 0;
        for statement in parsed.statements {
            let mut raw = "";
            while raw_line < statement.line {
                raw = raw_lines.next().unwrap_or("");
                raw_line += 1;
            }
            let canonical = !raw.contains("//")
                && !raw
                    .chars()
                    .any(|c| c.is_whitespace() && !matches!(c, ' ' | '\r'));
            let argument = statement.arguments.as_str();
            let unsupported = || Operation::Unsupported(statement.command.clone());
            let operation = if !canonical {
                unsupported()
            } else {
                match statement.command.as_str() {
                    "label" if literal_label(argument, 31) => Operation::Label(argument.to_owned()),
                    "goto" if literal_label(argument, 15) => Operation::Goto(argument.to_owned()),
                    "gosub" if literal_label(argument, 15) => Operation::Gosub(argument.to_owned()),
                    "return" if argument.is_empty() => Operation::Return,
                    "end" if argument.is_empty() => Operation::End,
                    // Original registry name RECWAITFOREND, opcode 0x2e.
                    "recwaitforend" if argument.is_empty() => Operation::RecWaitForEnd,
                    "wait" => argument
                        .parse::<u32>()
                        .ok()
                        .filter(|&v| v <= 16_777_215)
                        .map_or_else(unsupported, Operation::Wait),
                    "commandblock" => argument
                        .parse::<i32>()
                        .map_or_else(|_| unsupported(), |v| Operation::CommandBlock(v != 0)),
                    // Literal adapter only: the original compiler/token evaluator
                    // is not reconstructed. Host limits are checked on dispatch.
                    "dim_act" => argument
                        .parse::<u32>()
                        .map_or_else(|_| unsupported(), Operation::DimAct),
                    "dim_frm" => argument
                        .parse::<u32>()
                        .map_or_else(|_| unsupported(), Operation::DimFrm),
                    "findactor" => lookup_literal(argument)
                        .map_or_else(unsupported, |(index, name)| {
                            Operation::FindActor(index, name)
                        }),
                    "findframe" => lookup_literal(argument)
                        .map_or_else(unsupported, |(index, name)| {
                            Operation::FindFrame(index, name)
                        }),
                    "game_nightmission" => argument.parse::<i32>().map_or_else(
                        |_| unsupported(),
                        |v| Operation::Startup(StartupCommand::GameNightMission(v != 0)),
                    ),
                    "use_lightcache" if argument.is_empty() => {
                        Operation::Startup(StartupCommand::UseLightcache)
                    }
                    "enablemap" => argument.parse::<i32>().map_or_else(
                        |_| unsupported(),
                        |v| Operation::Startup(StartupCommand::EnableMap(v != 0)),
                    ),
                    "policemanager_on" => match integer_pair(argument) {
                        Some((argument_0, enabled)) => {
                            Operation::Startup(StartupCommand::PoliceManagerOn {
                                argument_0,
                                argument_1_nonzero: enabled != 0,
                            })
                        }
                        None => unsupported(),
                    },
                    _ => unsupported(),
                }
            };
            operations.push((statement.line, operation));
        }
        Ok(Self { operations })
    }
    pub fn len(&self) -> usize {
        self.operations.len()
    }
    pub fn is_empty(&self) -> bool {
        self.operations.is_empty()
    }
}

/// Diagnostic literal intake, independent of the unreconstructed native compiler.
/// No escapes, expressions, embedded NUL or non-ASCII source names are admitted.
fn lookup_literal(argument: &str) -> Option<(i32, Vec<u8>)> {
    let (index, name) = argument.split_once(',')?;
    let index = index.trim_matches(' ').parse::<i32>().ok()?;
    let name = name
        .trim_matches(' ')
        .strip_prefix('"')?
        .strip_suffix('"')?;
    if name.len() > script_lookup::MAX_LOOKUP_NAME
        || !name.is_ascii()
        || name
            .bytes()
            .any(|b| b == 0 || b == b'"' || b.is_ascii_control())
    {
        return None;
    }
    Some((index, name.as_bytes().to_vec()))
}

fn literal_label(argument: &str, maximum: usize) -> bool {
    !argument.is_empty()
        && argument.len() <= maximum
        && argument.is_ascii()
        && !argument
            .bytes()
            .any(|c| c.is_ascii_whitespace() || matches!(c, b',' | b'"' | b'[' | b']'))
}
fn integer_pair(argument: &str) -> Option<(i32, i32)> {
    let (a, b) = argument.split_once(',')?;
    Some((
        a.trim_matches(' ').parse().ok()?,
        b.trim_matches(' ').parse().ok()?,
    ))
}

/// Host allocation limit, not an original command limit. Declaration parity is
/// restricted to successful allocations within this nonnegative count domain.
pub const MAX_REFERENCE_SLOTS: u32 = 65_536;

/// Nonowning identity of an existing actor in the caller's world. This is neither
/// a native pointer nor actor storage. The world backend must validate identity
/// and lifetime before use; a stored identity does not keep an actor alive.
/// Identity zero is valid; `None` in a slot represents native null.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ActorReferenceId(u32, u64);
impl ActorReferenceId {
    /// Legacy unscoped caller identity. Built-in live world/tree/model backends
    /// reject it; use the actual owner's ActorLifetime for checked resolution.
    pub const fn from_existing(identity: u32) -> Self {
        Self(identity, 0)
    }
    pub(crate) const fn scoped(identity: u32, incarnation: u64) -> Self {
        Self(identity, incarnation)
    }
    pub const fn identity(self) -> u32 {
        self.0
    }
}

/// Nonowning identity of an existing frame, with the same caller validation and
/// lifetime obligations as `ActorReferenceId`. The two identity types cannot be
/// interchanged. Identity zero is valid; `None` represents native null.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FrameReferenceId(u32, u64);
impl FrameReferenceId {
    /// Legacy unscoped identity, rejected by built-in live tree/model backends.
    /// Retaining it in a slot does not grant permission to dereference it.
    pub const fn from_existing(identity: u32) -> Self {
        Self(identity, 0)
    }
    pub(crate) const fn scoped(identity: u32, incarnation: u64) -> Self {
        Self(identity, incarnation)
    }
    pub const fn identity(self) -> u32 {
        self.0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReferenceSlotError {
    CountLimit { requested: u32, maximum: u32 },
    Allocation,
    IndexOutOfBounds { index: u32, count: u32 },
}

/// Shared storage behavior of DIM_ACT and DIM_FRM. A replacement is prepared
/// before dropping old storage: host allocation errors preserve the old slots.
/// Native free-before-allocation failure behavior is outside the admitted domain.
fn declare_references<T: Copy>(
    slots: &mut Vec<Option<T>>,
    requested: u32,
) -> Result<(), ReferenceSlotError> {
    if requested > MAX_REFERENCE_SLOTS {
        return Err(ReferenceSlotError::CountLimit {
            requested,
            maximum: MAX_REFERENCE_SLOTS,
        });
    }
    if requested == 0 {
        *slots = Vec::new();
    } else if requested as usize > slots.len() {
        let mut replacement = Vec::new();
        replacement
            .try_reserve_exact(requested as usize)
            .map_err(|_| ReferenceSlotError::Allocation)?;
        replacement.resize(requested as usize, None);
        *slots = replacement;
    }
    Ok(())
}

fn reference_at<T: Copy>(slots: &[Option<T>], index: u32) -> Result<Option<T>, ReferenceSlotError> {
    slots
        .get(index as usize)
        .copied()
        .ok_or(ReferenceSlotError::IndexOutOfBounds {
            index,
            count: slots.len() as u32,
        })
}

fn set_reference<T>(
    slots: &mut [Option<T>],
    index: u32,
    reference: Option<T>,
) -> Result<(), ReferenceSlotError> {
    let count = slots.len() as u32;
    let slot = slots
        .get_mut(index as usize)
        .ok_or(ReferenceSlotError::IndexOutOfBounds { index, count })?;
    *slot = reference;
    Ok(())
}

/// Selected base-dispatcher fields. The short-stack addresses remain in ResetState;
/// retained return storage is never shortened when the logical native end shrinks.
/// This control instance owns declaration arrays, but never the referenced world
/// objects. Slots persist across scheduling, PC reset and END; replacing/dropping
/// ControlState drops only its arrays. Native script construction/destruction and
/// program replacement are not reconstructed by this explicit adapter lifecycle.
#[derive(Clone, Debug)]
pub struct ControlState {
    pub last_program_counter: u32,
    pub elapsed: u32,
    pub control_word: u16,
    pub interrupt_on_return: u8,
    pub replacement_program_present: bool,
    return_storage: Vec<u16>,
    actor_references: Vec<Option<ActorReferenceId>>,
    frame_references: Vec<Option<FrameReferenceId>>,
}
impl ControlState {
    /// Explicit initial state, not an inferred native constructor. CW must describe
    /// the original caller's environment; scheduling itself never changes it.
    pub fn new(return_capacity: usize, control_word: u16) -> Result<Self, ProgramError> {
        if return_capacity > 1024 {
            return Err(ProgramError::Allocation);
        }
        let mut return_storage = Vec::new();
        return_storage
            .try_reserve_exact(return_capacity)
            .map_err(|_| ProgramError::Allocation)?;
        return_storage.resize(return_capacity, 0);
        Ok(Self {
            last_program_counter: u32::MAX,
            elapsed: 0,
            control_word,
            interrupt_on_return: 0,
            replacement_program_present: false,
            return_storage,
            actor_references: Vec::new(),
            frame_references: Vec::new(),
        })
    }
    pub fn return_storage(&self) -> &[u16] {
        &self.return_storage
    }
    pub fn return_storage_mut(&mut self) -> &mut [u16] {
        &mut self.return_storage
    }
    pub fn actor_references(&self) -> &[Option<ActorReferenceId>] {
        &self.actor_references
    }
    pub fn frame_references(&self) -> &[Option<FrameReferenceId>] {
        &self.frame_references
    }
    pub fn actor_reference(
        &self,
        index: u32,
    ) -> Result<Option<ActorReferenceId>, ReferenceSlotError> {
        reference_at(&self.actor_references, index)
    }
    pub fn frame_reference(
        &self,
        index: u32,
    ) -> Result<Option<FrameReferenceId>, ReferenceSlotError> {
        reference_at(&self.frame_references, index)
    }
    /// Checks declared storage bounds. The world backend must separately validate
    /// that a supplied nonnull identity still resolves to its existing actor.
    pub fn set_actor_reference(
        &mut self,
        index: u32,
        reference: Option<ActorReferenceId>,
    ) -> Result<(), ReferenceSlotError> {
        set_reference(&mut self.actor_references, index, reference)
    }
    /// Checks declared storage bounds; the caller validates existing-frame life.
    pub fn set_frame_reference(
        &mut self,
        index: u32,
        reference: Option<FrameReferenceId>,
    ) -> Result<(), ReferenceSlotError> {
        set_reference(&mut self.frame_references, index, reference)
    }
    fn stack_count<E>(&self, state: &ResetState) -> Result<usize, ExecutionError<E>> {
        let bytes = state
            .short_stack_end
            .checked_sub(state.short_stack_begin)
            .ok_or(ExecutionError::InvalidReturnStorage)?;
        if bytes % 2 != 0 || bytes as usize / 2 > self.return_storage.len() {
            return Err(ExecutionError::InvalidReturnStorage);
        }
        Ok(bytes as usize / 2)
    }
    fn advance(&mut self, state: &mut ResetState) {
        self.last_program_counter = state.program_counter;
        self.elapsed = 0;
        state.program_counter = state.program_counter.wrapping_add(1);
    }
    fn jump(&mut self, state: &mut ResetState, program: &Program, label: &str) {
        self.advance(state);
        if let Some(index) = program.operations.iter().rposition(
            |(_, op)| matches!(op, Operation::Label(name) if name.eq_ignore_ascii_case(label)),
        ) {
            state.program_counter = index as u32;
        }
    }
}

/// Adapter for a retained fixed program. Generic live collection/table mutation is
/// supported by SchedulerBackend; this adapter deliberately owns no actor, variable
/// evaluator, replacement program, interrupt delivery, or world initialization.
pub struct ProgramAdapter<'a, E> {
    pub program: &'a Program,
    pub control: &'a mut ControlState,
    pub effects: &'a mut E,
    pub budget: &'a mut DispatchBudget,
}
impl<E: ScriptEffects> ProgramScheduler for ProgramAdapter<'_, E> {
    type Error = SchedulerError<ExecutionError<E::Error>>;
    fn schedule(&mut self, state: &mut ResetState, delta: i32) -> Result<(), Self::Error> {
        // Reborrow the budget separately so callback errors preserve exact state.
        let mut backend = ProgramBackend {
            program: self.program,
            control: self.control,
            effects: self.effects,
        };
        run_scheduler(state, &mut backend, delta, self.budget)
    }
}
/// Fixed-program virtual-dispatch backend, usable with the generic live scheduler.
pub struct ProgramBackend<'a, E> {
    pub program: &'a Program,
    pub control: &'a mut ControlState,
    pub effects: &'a mut E,
}
impl<E: ScriptEffects> SchedulerBackend for ProgramBackend<'_, E> {
    type Error = ExecutionError<E::Error>;
    fn instructions(&self) -> Result<Option<InstructionView>, Self::Error> {
        Ok(Some(InstructionView {
            allocation: 0,
            count: self.program.operations.len() as u32,
        }))
    }
    fn opcode(&self, allocation: u32, index: u32) -> Result<u32, Self::Error> {
        if allocation != 0 {
            return Err(ExecutionError::InvalidInstructionAllocation(allocation));
        }
        let (line, operation) = self
            .program
            .operations
            .get(index as usize)
            .ok_or(ExecutionError::InvalidProgramCounter(index))?;
        operation
            .opcode()
            .ok_or_else(|| ExecutionError::UnsupportedCommand {
                line: *line,
                command: match operation {
                    Operation::Unsupported(command) => command.clone(),
                    _ => unreachable!(),
                },
            })
    }
    fn dispatch(&mut self, state: &mut ResetState, delta: i32) -> Result<(), Self::Error> {
        let (_, operation) = self
            .program
            .operations
            .get(state.program_counter as usize)
            .ok_or(ExecutionError::InvalidProgramCounter(state.program_counter))?;
        self.control.elapsed = self.control.elapsed.wrapping_add(delta as u32);
        match operation {
            Operation::Label(_) => self.control.advance(state),
            Operation::Goto(label) => self.control.jump(state, self.program, label),
            Operation::Gosub(label) => {
                let count = self.control.stack_count(state)?;
                if count == self.control.return_storage.len() {
                    return Err(ExecutionError::ReturnStackLimit);
                }
                let end = state
                    .short_stack_end
                    .checked_add(2)
                    .ok_or(ExecutionError::InvalidReturnStorage)?;
                self.control.return_storage[count] = (state.program_counter as u16).wrapping_add(1);
                state.short_stack_end = end;
                self.control.jump(state, self.program, label);
            }
            Operation::Return => {
                let count = self.control.stack_count(state)?;
                if count == 0 {
                    self.control.advance(state);
                } else {
                    let target = self.control.return_storage[count - 1];
                    if target & 0xc000 != 0 {
                        return Err(ExecutionError::UnsupportedReturnFlags(target));
                    }
                    if self.control.interrupt_on_return != 0 {
                        return Err(ExecutionError::UnsupportedInterruptState);
                    }
                    state.short_stack_end -= 2;
                    self.control.advance(state);
                    state.program_counter = (target & 0x3fff) as u32;
                }
            }
            Operation::Wait(value) => {
                let threshold = wait_threshold(*value, self.control.control_word)?;
                if self.control.elapsed >= threshold {
                    self.control.advance(state);
                }
            }
            Operation::RecWaitForEnd => {
                if !self.effects.replay_busy().map_err(ExecutionError::Replay)? {
                    self.control.advance(state);
                }
            }
            Operation::CommandBlock(enabled) => {
                state.continuation = u8::from(*enabled);
                self.control.advance(state);
            }
            // Original dispatcher arms 0x46d859/0x46d7e4, not separate functions.
            // DIM declarations own reference arrays, not actors or frames.
            Operation::DimAct(count) => {
                declare_references(&mut self.control.actor_references, *count)
                    .map_err(ExecutionError::ReferenceSlots)?;
                self.control.advance(state);
            }
            Operation::DimFrm(count) => {
                declare_references(&mut self.control.frame_references, *count)
                    .map_err(ExecutionError::ReferenceSlots)?;
                self.control.advance(state);
            }
            Operation::FindActor(index, name) => {
                let world = self
                    .effects
                    .lookup_world()
                    .map_err(ExecutionError::Lookup)?;
                script_lookup::find_actor(self.control, world, *index, name)
                    .map_err(ExecutionError::Lookup)?;
                self.control.advance(state);
            }
            Operation::FindFrame(index, name) => {
                // The native guard runs before any owner/scene/world read.
                if *index < 0 {
                    return Err(ExecutionError::Lookup(LookupError::NegativeIndex(*index)));
                }
                if (*index as usize) < self.control.frame_references.len() {
                    let world = self
                        .effects
                        .lookup_world()
                        .map_err(ExecutionError::Lookup)?;
                    script_lookup::find_frame(self.control, world, *index, name)
                        .map_err(ExecutionError::Lookup)?;
                }
                self.control.advance(state);
            }
            Operation::End => {
                if state.field_44 != 0 || self.control.replacement_program_present {
                    return Err(ExecutionError::UnsupportedEndContext);
                }
                // Native ownerless END preserves PC/elapsed/lastPC; scheduler pre-clears continuation.
            }
            Operation::Startup(command) => {
                self.effects
                    .execute(*command, self.control, state, delta)
                    .map_err(ExecutionError::Effects)?;
                self.control.advance(state);
            }
            Operation::Unsupported(command) => {
                return Err(ExecutionError::UnsupportedCommand {
                    line: self.program.operations[state.program_counter as usize].0,
                    command: command.clone(),
                })
            }
        }
        Ok(())
    }
}

/// Exact result of F32(integer literal) + 0.5 under the caller's x87 precision /
/// rounding policy followed by the original truncating signed conversion. Only
/// this nonnegative exact-integer source domain is supported; no host float mode leaks in.
fn wait_threshold<E>(literal: u32, word: u16) -> Result<u32, ExecutionError<E>> {
    if word & 0x3f != 0x3f || word & 0x300 == 0x100 || word & !0x1f7f != 0 {
        return Err(ExecutionError::InvalidControlWord(word));
    }
    if word & 0x300 == 0 && literal >= 0x80_0000 {
        Ok(match (word >> 10) & 3 {
            0 => literal + (literal & 1),
            2 => literal + 1,
            _ => literal,
        })
    } else {
        Ok(literal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::named_script::reset_and_start;

    struct Effects {
        events: Vec<(StartupCommand, i32, u32, u32)>,
        fail: bool,
    }
    impl ScriptEffects for Effects {
        type Error = &'static str;
        fn execute(
            &mut self,
            command: StartupCommand,
            control: &mut ControlState,
            state: &mut ResetState,
            delta: i32,
        ) -> Result<(), Self::Error> {
            self.events
                .push((command, delta, state.program_counter, control.elapsed));
            if self.fail {
                state.program_counter = 7;
                control.elapsed = 99;
                Err("missing effect dependency")
            } else {
                Ok(())
            }
        }
    }
    fn state() -> ResetState {
        ResetState {
            program_counter: 0,
            short_stack_begin: 100,
            short_stack_end: 100,
            field_44: 0,
            continuation: 0,
        }
    }
    fn effects() -> Effects {
        Effects {
            events: Vec::new(),
            fail: false,
        }
    }

    #[test]
    fn reset_start_wait_continuation_and_end_match_original_sequence() {
        let program = Program::from_source("commandblock 0\nwait 17\nend").unwrap();
        let mut control = ControlState::new(8, 0x3f).unwrap();
        control.elapsed = 19;
        let mut effects = effects();
        let mut budget = DispatchBudget::new(32).unwrap();
        let mut adapter = ProgramAdapter {
            program: &program,
            control: &mut control,
            effects: &mut effects,
            budget: &mut budget,
        };
        let mut state = state();
        state.short_stack_end += 4;
        state.field_44 = 42;
        reset_and_start(&mut state, &mut adapter).unwrap();
        assert_eq!(
            (
                state.program_counter,
                state.continuation,
                state.short_stack_end,
                state.field_44
            ),
            (1, 0, 100, 0)
        );
        adapter.schedule(&mut state, 16).unwrap();
        assert_eq!((state.program_counter, adapter.control.elapsed), (1, 16));
        adapter.schedule(&mut state, 16).unwrap();
        assert_eq!(
            (
                state.program_counter,
                adapter.control.elapsed,
                adapter.control.last_program_counter
            ),
            (2, 0, 1)
        );
        adapter.schedule(&mut state, 16).unwrap();
        assert_eq!(
            (
                state.program_counter,
                state.continuation,
                adapter.control.elapsed,
                adapter.control.last_program_counter
            ),
            (2, 0, 16, 1)
        );
    }

    #[test]
    fn reset_repeats_identical_delta_until_wait_and_end() {
        let program = Program::from_source("wait 7\nend").unwrap();
        let mut control = ControlState::new(0, 0x37f).unwrap();
        let mut effects = effects();
        let mut budget = DispatchBudget::new(32).unwrap();
        let mut state = state();
        reset_and_start(
            &mut state,
            &mut ProgramAdapter {
                program: &program,
                control: &mut control,
                effects: &mut effects,
                budget: &mut budget,
            },
        )
        .unwrap();
        assert_eq!(
            (
                state.program_counter,
                state.continuation,
                control.elapsed,
                budget.remaining()
            ),
            (1, 0, 1, 24)
        );
    }

    #[test]
    fn subroutine_duplicate_labels_and_retained_short_stack() {
        let program = Program::from_source("gosub a\nend\nlabel A\nend\nlabel a\nreturn").unwrap();
        let mut control = ControlState::new(2, 0x3f).unwrap();
        let mut effects = effects();
        let mut budget = DispatchBudget::new(16).unwrap();
        let mut state = state();
        reset_and_start(
            &mut state,
            &mut ProgramAdapter {
                program: &program,
                control: &mut control,
                effects: &mut effects,
                budget: &mut budget,
            },
        )
        .unwrap();
        assert_eq!(
            (
                state.program_counter,
                state.short_stack_end,
                control.elapsed,
                control.last_program_counter
            ),
            (1, 100, 1, 5)
        );
        assert_eq!(control.return_storage()[0], 1);
    }

    #[test]
    fn startup_callbacks_are_required_and_failures_keep_partial_state() {
        let program = Program::from_source(
            "game_nightmission 256\nuse_lightcache\npolicemanager_on -1,0\nenablemap 0\nend",
        )
        .unwrap();
        let mut control = ControlState::new(0, 0x3f).unwrap();
        let mut effects = effects();
        let mut budget = DispatchBudget::new(16).unwrap();
        let mut state = state();
        reset_and_start(
            &mut state,
            &mut ProgramAdapter {
                program: &program,
                control: &mut control,
                effects: &mut effects,
                budget: &mut budget,
            },
        )
        .unwrap();
        assert_eq!(
            effects.events,
            vec![
                (StartupCommand::GameNightMission(true), 1, 0, 1),
                (StartupCommand::UseLightcache, 1, 1, 1),
                (
                    StartupCommand::PoliceManagerOn {
                        argument_0: -1,
                        argument_1_nonzero: false
                    },
                    1,
                    2,
                    1
                ),
                (StartupCommand::EnableMap(false), 1, 3, 1),
            ]
        );
        effects.fail = true;
        state.program_counter = 0;
        let error = ProgramAdapter {
            program: &program,
            control: &mut control,
            effects: &mut effects,
            budget: &mut budget,
        }
        .schedule(&mut state, 16)
        .unwrap_err();
        assert_eq!(
            error,
            SchedulerError::Backend(ExecutionError::Effects("missing effect dependency"))
        );
        assert_eq!((state.program_counter, control.elapsed), (7, 99));
    }

    #[test]
    fn unknown_noncanonical_and_dynamic_lines_remain_frontiers() {
        for source in [
            "wait flt[0]",
            "wait 1 // comment",
            "\twait 1",
            "enablemap 1,2",
            "policemanager_on 0",
            "actor_stand 1",
            "end extra",
        ] {
            let program = Program::from_source(source).unwrap();
            let mut control = ControlState::new(0, 0x3f).unwrap();
            let mut effects = effects();
            let mut budget = DispatchBudget::new(8).unwrap();
            let mut state = state();
            let error = ProgramAdapter {
                program: &program,
                control: &mut control,
                effects: &mut effects,
                budget: &mut budget,
            }
            .schedule(&mut state, 16)
            .unwrap_err();
            assert!(matches!(
                error,
                SchedulerError::Backend(ExecutionError::UnsupportedCommand { .. })
            ));
            assert_eq!(
                (state.program_counter, control.elapsed, budget.remaining()),
                (0, 0, 8)
            );
        }
    }

    #[test]
    fn original_wait_pc24_ties_and_other_precision_modes() {
        // Original-body observed threshold for the exact integer literal 8,388,609.
        for (cw, threshold) in [
            (0x003f, 8_388_610),
            (0x043f, 8_388_609),
            (0x083f, 8_388_610),
            (0x0c3f, 8_388_609),
            (0x023f, 8_388_609),
            (0x063f, 8_388_609),
            (0x0a3f, 8_388_609),
            (0x0e3f, 8_388_609),
            (0x033f, 8_388_609),
            (0x073f, 8_388_609),
            (0x0b3f, 8_388_609),
            (0x0f3f, 8_388_609),
        ] {
            let program = Program::from_source("wait 8388609\nend").unwrap();
            let mut control = ControlState::new(0, cw).unwrap();
            control.elapsed = 8_388_609;
            let mut effects = effects();
            let mut budget = DispatchBudget::new(8).unwrap();
            let mut state = state();
            ProgramAdapter {
                program: &program,
                control: &mut control,
                effects: &mut effects,
                budget: &mut budget,
            }
            .schedule(&mut state, 0)
            .unwrap();
            assert_eq!(
                state.program_counter,
                u32::from(threshold == 8_388_609),
                "CW {cw:04x}"
            );
        }
    }

    #[test]
    fn explicit_safety_and_unsupported_state_boundaries() {
        assert!(DispatchBudget::new(0).is_err());
        let program = Program::from_source("goto a\nlabel a\ngoto a").unwrap();
        let mut control = ControlState::new(0, 0x3f).unwrap();
        let mut effects = effects();
        let mut budget = DispatchBudget::new(3).unwrap();
        let mut state = state();
        let error = reset_and_start(
            &mut state,
            &mut ProgramAdapter {
                program: &program,
                control: &mut control,
                effects: &mut effects,
                budget: &mut budget,
            },
        )
        .unwrap_err();
        assert_eq!(error, SchedulerError::BudgetExhausted);
        assert_eq!((state.program_counter, state.continuation), (1, 1));
        let program = Program::from_source("return").unwrap();
        let mut control = ControlState::new(1, 0x3f).unwrap();
        control.return_storage_mut()[0] = 0x8001;
        state.program_counter = 0;
        state.short_stack_end = 102;
        let mut budget = DispatchBudget::new(2).unwrap();
        let error = ProgramAdapter {
            program: &program,
            control: &mut control,
            effects: &mut effects,
            budget: &mut budget,
        }
        .schedule(&mut state, -1)
        .unwrap_err();
        assert_eq!(
            error,
            SchedulerError::Backend(ExecutionError::UnsupportedReturnFlags(0x8001))
        );
        assert_eq!((state.short_stack_end, control.elapsed), (102, u32::MAX));
        assert!(matches!(
            wait_threshold::<()>(1, 0x013f),
            Err(ExecutionError::InvalidControlWord(0x013f))
        ));
    }
}

#[cfg(test)]
mod reference_slot_tests {
    use super::*;
    use crate::named_script::reset_and_start;

    struct Effects;
    impl ScriptEffects for Effects {
        type Error = std::convert::Infallible;
        fn execute(
            &mut self,
            _: StartupCommand,
            _: &mut ControlState,
            _: &mut ResetState,
            _: i32,
        ) -> Result<(), Self::Error> {
            panic!("a declaration must not call world effects")
        }
    }

    fn state() -> ResetState {
        ResetState {
            program_counter: 0,
            short_stack_begin: 100,
            short_stack_end: 100,
            field_44: 0,
            continuation: 0,
        }
    }

    fn declare(control: &mut ControlState, source: &str) {
        let program = Program::from_source(source).unwrap();
        let mut state = state();
        let mut effects = Effects;
        let mut backend = ProgramBackend {
            program: &program,
            control,
            effects: &mut effects,
        };
        backend.dispatch(&mut state, 7).unwrap();
        assert_eq!(state.program_counter, 1);
        assert_eq!(state.continuation, 0);
        assert_eq!(backend.control.last_program_counter, 0);
        assert_eq!(backend.control.elapsed, 0);
    }

    #[test]
    fn actor_grow_clears_all_slots_and_nonzero_smaller_or_equal_retains_count_and_values() {
        let mut control = ControlState::new(0, 0x3f).unwrap();
        declare(&mut control, "DIM_ACT 3");
        assert_eq!(control.actor_references(), &[None; 3]);
        let actor = ActorReferenceId::from_existing(0);
        assert_eq!(actor.identity(), 0);
        control.set_actor_reference(2, Some(actor)).unwrap();
        for source in ["dim_act 3", "dim_act 1"] {
            declare(&mut control, source);
            assert_eq!(control.actor_references(), &[None, None, Some(actor)]);
        }
        declare(&mut control, "dim_act 4");
        assert_eq!(control.actor_references(), &[None; 4]);
        control.set_actor_reference(0, Some(actor)).unwrap();
        declare(&mut control, "dim_act 0");
        assert!(control.actor_references().is_empty());
        declare(&mut control, "dim_act 0");
        declare(&mut control, "dim_act 1");
        assert_eq!(control.actor_references(), &[None]);
    }

    #[test]
    fn frame_declarations_are_independent_and_apply_the_same_retention_rules() {
        let mut control = ControlState::new(0, 0x3f).unwrap();
        declare(&mut control, "dim_act 1");
        let actor = ActorReferenceId::from_existing(123);
        let frame = FrameReferenceId::from_existing(0);
        assert_eq!(frame.identity(), 0);
        control.set_actor_reference(0, Some(actor)).unwrap();
        declare(&mut control, "dim_frm 2");
        control.set_frame_reference(1, Some(frame)).unwrap();
        for source in ["dim_frm 1", "dim_frm 2"] {
            declare(&mut control, source);
            assert_eq!(control.frame_references(), &[None, Some(frame)]);
        }
        declare(&mut control, "dim_frm 3");
        assert_eq!(control.frame_references(), &[None; 3]);
        declare(&mut control, "dim_frm 0");
        assert!(control.frame_references().is_empty());
        assert_eq!(control.actor_reference(0), Ok(Some(actor)));
    }

    #[test]
    fn reference_access_validates_bounds_without_changing_storage() {
        let mut control = ControlState::new(0, 0x3f).unwrap();
        assert_eq!(
            control.actor_reference(0),
            Err(ReferenceSlotError::IndexOutOfBounds { index: 0, count: 0 })
        );
        declare(&mut control, "dim_act 1");
        declare(&mut control, "dim_frm 1");
        for index in [1, u32::MAX] {
            let error = ReferenceSlotError::IndexOutOfBounds { index, count: 1 };
            assert_eq!(control.actor_reference(index), Err(error.clone()));
            assert_eq!(control.frame_reference(index), Err(error.clone()));
            assert_eq!(
                control.set_actor_reference(index, Some(ActorReferenceId::from_existing(1))),
                Err(error.clone())
            );
            assert_eq!(
                control.set_frame_reference(index, Some(FrameReferenceId::from_existing(2))),
                Err(error)
            );
        }
        assert_eq!(control.actor_references(), &[None]);
        assert_eq!(control.frame_references(), &[None]);
    }

    #[test]
    fn host_count_limit_error_preserves_storage_and_pc_after_elapsed_accumulation() {
        let mut control = ControlState::new(0, 0x3f).unwrap();
        declare(&mut control, "dim_act 1");
        let actor = ActorReferenceId::from_existing(31);
        control.set_actor_reference(0, Some(actor)).unwrap();
        control.elapsed = 4;
        control.last_program_counter = 9;
        let program = Program::from_source("dim_act 65537").unwrap();
        let mut effects = Effects;
        let mut backend = ProgramBackend {
            program: &program,
            control: &mut control,
            effects: &mut effects,
        };
        let mut state = state();
        let mut budget = DispatchBudget::new(1).unwrap();
        assert_eq!(
            run_scheduler(&mut state, &mut backend, 3, &mut budget),
            Err(SchedulerError::Backend(ExecutionError::ReferenceSlots(
                ReferenceSlotError::CountLimit {
                    requested: 65_537,
                    maximum: MAX_REFERENCE_SLOTS,
                }
            )))
        );
        assert_eq!(state.program_counter, 0);
        assert_eq!(control.elapsed, 7);
        assert_eq!(control.last_program_counter, 9);
        assert_eq!(control.actor_reference(0), Ok(Some(actor)));
    }

    #[test]
    fn literal_intake_rejects_unreconstructed_parameters_and_lookup_requires_world() {
        let mut effects = Effects;
        let mut control = ControlState::new(0, 0x3f).unwrap();
        for source in [
            "dim_act",
            "dim_act -1",
            "dim_frm 1.0",
            "dim_act 1+1",
            "dim_act $n",
            "dim_act 4294967296",
            "dim_act 1,2",
            "dim_frm 1 // note",
        ] {
            let program = Program::from_source(source).unwrap();
            let backend = ProgramBackend {
                program: &program,
                control: &mut control,
                effects: &mut effects,
            };
            assert!(
                matches!(
                    backend.opcode(0, 0),
                    Err(ExecutionError::UnsupportedCommand { .. })
                ),
                "{source}"
            );
        }
        let program =
            Program::from_source("commandblock 1\ndim_act 2\ndim_frm 3\nfindactor 0, \"example\"")
                .unwrap();
        let mut backend = ProgramBackend {
            program: &program,
            control: &mut control,
            effects: &mut effects,
        };
        assert_eq!(backend.opcode(0, 1), Ok(0x0c));
        assert_eq!(backend.opcode(0, 2), Ok(0x0b));
        let mut state = state();
        let mut budget = DispatchBudget::new(8).unwrap();
        assert_eq!(
            run_scheduler(&mut state, &mut backend, 5, &mut budget),
            Err(SchedulerError::Backend(ExecutionError::Lookup(
                LookupError::UnsupportedWorldBackend
            )))
        );
        assert_eq!(state.program_counter, 3);
        assert_eq!(control.actor_references(), &[None; 2]);
        assert_eq!(control.frame_references(), &[None; 3]);
    }

    #[test]
    fn control_instance_retains_reference_arrays_across_explicit_pc_reset_and_end() {
        let mut control = ControlState::new(0, 0x3f).unwrap();
        declare(&mut control, "dim_act 1");
        let actor = ActorReferenceId::from_existing(7);
        control.set_actor_reference(0, Some(actor)).unwrap();
        let program = Program::from_source("end").unwrap();
        let mut effects = Effects;
        let mut budget = DispatchBudget::new(2).unwrap();
        let mut state = state();
        let mut adapter = ProgramAdapter {
            program: &program,
            control: &mut control,
            effects: &mut effects,
            budget: &mut budget,
        };
        reset_and_start(&mut state, &mut adapter).unwrap();
        assert_eq!(state.continuation, 0);
        assert_eq!(control.actor_reference(0), Ok(Some(actor)));
    }
}

#[cfg(test)]
mod replay_tests {
    use super::*;
    use std::cell::Cell;

    struct Effects;
    impl ScriptEffects for Effects {
        type Error = &'static str;
        fn execute(
            &mut self,
            _: StartupCommand,
            _: &mut ControlState,
            _: &mut ResetState,
            _: i32,
        ) -> Result<(), Self::Error> {
            Err("startup effect unavailable")
        }
    }
    struct Replay {
        global: Cell<u32>,
        state: Cell<u32>,
        reads: Cell<u32>,
        fail: bool,
    }
    impl ReplayReadBackend for Replay {
        type Error = &'static str;
        fn global_countdown(&self) -> Result<u32, Self::Error> {
            if self.fail {
                Err("global unavailable")
            } else {
                Ok(self.global.get())
            }
        }
        fn read_word(&self, address: u32) -> Result<u32, Self::Error> {
            assert_eq!(address, 0x10e4);
            self.reads.set(self.reads.get() + 1);
            Ok(self.state.get())
        }
    }
    fn replay() -> Replay {
        Replay {
            global: Cell::new(0),
            state: Cell::new(1),
            reads: Cell::new(0),
            fail: false,
        }
    }
    fn state(continuation: u8) -> ResetState {
        ResetState {
            program_counter: 0,
            short_stack_begin: 100,
            short_stack_end: 100,
            field_44: 0,
            continuation,
        }
    }

    #[test]
    fn recwait_busy_retains_pc_elapsed_and_continuation_then_uses_common_advance() {
        let program = Program::from_source("RECWAITFOREND\nend").unwrap();
        let mut control = ControlState::new(0, 0x3f).unwrap();
        control.elapsed = u32::MAX - 1;
        control.last_program_counter = 77;
        let replay = replay();
        let mut effects = Effects;
        let mut bridge = ReplayScriptEffects {
            effects: &mut effects,
            replay: &replay,
            owner: Some(ReplayOwnerId::new(0x1000).unwrap()),
        };
        let mut backend = ProgramBackend {
            program: &program,
            control: &mut control,
            effects: &mut bridge,
        };
        assert_eq!(backend.opcode(0, 0), Ok(0x2e));
        let mut state = state(0);
        let mut budget = DispatchBudget::new(8).unwrap();
        run_scheduler(&mut state, &mut backend, 5, &mut budget).unwrap();
        assert_eq!(
            (
                state.program_counter,
                state.continuation,
                backend.control.elapsed,
                backend.control.last_program_counter
            ),
            (0, 0, 3, 77)
        );
        replay.state.set(4);
        run_scheduler(&mut state, &mut backend, -1, &mut budget).unwrap();
        assert_eq!(
            (
                state.program_counter,
                state.continuation,
                backend.control.elapsed,
                backend.control.last_program_counter
            ),
            (1, 0, 0, 0)
        );
        assert_eq!(budget.remaining(), 6);
    }

    #[test]
    fn continuation_one_false_advances_and_dispatches_end_with_same_delta() {
        let program = Program::from_source("recwaitforend\nend").unwrap();
        let mut control = ControlState::new(0, 0x3f).unwrap();
        let replay = replay();
        replay.state.set(0);
        let mut effects = Effects;
        let mut bridge = ReplayScriptEffects {
            effects: &mut effects,
            replay: &replay,
            owner: Some(ReplayOwnerId::new(0x1000).unwrap()),
        };
        let mut backend = ProgramBackend {
            program: &program,
            control: &mut control,
            effects: &mut bridge,
        };
        let mut state = state(1);
        let mut budget = DispatchBudget::new(8).unwrap();
        run_scheduler(&mut state, &mut backend, 7, &mut budget).unwrap();
        assert_eq!(replay.reads.get(), 1);
        assert_eq!(
            (
                state.program_counter,
                state.continuation,
                backend.control.elapsed,
                backend.control.last_program_counter
            ),
            (1, 0, 7, 0)
        );
        assert_eq!(budget.remaining(), 6);
    }

    #[test]
    fn persistent_busy_exhausts_scheduler_budget_preserving_accumulated_elapsed() {
        let program = Program::from_source("recwaitforend").unwrap();
        let mut control = ControlState::new(0, 0x3f).unwrap();
        let replay = replay();
        let mut effects = Effects;
        let mut bridge = ReplayScriptEffects {
            effects: &mut effects,
            replay: &replay,
            owner: Some(ReplayOwnerId::new(0x1000).unwrap()),
        };
        let mut backend = ProgramBackend {
            program: &program,
            control: &mut control,
            effects: &mut bridge,
        };
        let mut state = state(1);
        let mut budget = DispatchBudget::new(3).unwrap();
        assert_eq!(
            run_scheduler(&mut state, &mut backend, -1, &mut budget),
            Err(SchedulerError::BudgetExhausted)
        );
        assert_eq!(
            (
                state.program_counter,
                state.continuation,
                backend.control.elapsed,
                backend.control.last_program_counter
            ),
            (0, 1, u32::MAX - 2, u32::MAX)
        );
    }

    #[test]
    fn unavailable_replay_and_owner_are_errors_after_elapsed_accumulation() {
        let program = Program::from_source("recwaitforend").unwrap();
        let mut control = ControlState::new(0, 0x3f).unwrap();
        let mut effects = Effects;
        let mut state = state(0);
        let mut budget = DispatchBudget::new(8).unwrap();
        let mut backend = ProgramBackend {
            program: &program,
            control: &mut control,
            effects: &mut effects,
        };
        assert_eq!(
            run_scheduler(&mut state, &mut backend, 5, &mut budget),
            Err(SchedulerError::Backend(ExecutionError::Replay(
                ReplayWaitError::UnsupportedBackend
            )))
        );
        assert_eq!((state.program_counter, backend.control.elapsed), (0, 5));
        let replay = replay();
        let mut bridge = ReplayScriptEffects {
            effects: &mut effects,
            replay: &replay,
            owner: None,
        };
        let mut backend = ProgramBackend {
            program: &program,
            control: &mut control,
            effects: &mut bridge,
        };
        assert_eq!(
            run_scheduler(&mut state, &mut backend, 7, &mut budget),
            Err(SchedulerError::Backend(ExecutionError::Replay(
                ReplayWaitError::Backend(ReplayScriptError::Replay(ReplayError::MissingOwner))
            )))
        );
        assert_eq!((state.program_counter, backend.control.elapsed), (0, 12));
        replay.global.set(1);
        run_scheduler(&mut state, &mut backend, 2, &mut budget).unwrap();
        assert_eq!((state.program_counter, backend.control.elapsed), (0, 14));
        assert_eq!(replay.reads.get(), 0);
    }

    #[test]
    fn replay_backend_error_has_no_advance_and_literal_intake_rejects_arguments() {
        let program = Program::from_source("recwaitforend").unwrap();
        let mut control = ControlState::new(0, 0x3f).unwrap();
        let replay = Replay {
            fail: true,
            ..replay()
        };
        let mut effects = Effects;
        let mut bridge = ReplayScriptEffects {
            effects: &mut effects,
            replay: &replay,
            owner: Some(ReplayOwnerId::new(0x1000).unwrap()),
        };
        let mut backend = ProgramBackend {
            program: &program,
            control: &mut control,
            effects: &mut bridge,
        };
        let mut state = state(1);
        let mut budget = DispatchBudget::new(8).unwrap();
        assert_eq!(
            run_scheduler(&mut state, &mut backend, 17, &mut budget),
            Err(SchedulerError::Backend(ExecutionError::Replay(
                ReplayWaitError::Backend(ReplayScriptError::Replay(ReplayError::Backend(
                    "global unavailable"
                )))
            )))
        );
        assert_eq!(
            (
                state.program_counter,
                state.continuation,
                backend.control.elapsed
            ),
            (0, 1, 17)
        );
        let program = Program::from_source("recwaitforend 1").unwrap();
        let backend = ProgramBackend {
            program: &program,
            control: &mut control,
            effects: &mut effects,
        };
        assert_eq!(
            backend.opcode(0, 0),
            Err(ExecutionError::UnsupportedCommand {
                line: 1,
                command: "recwaitforend".into()
            })
        );
    }
}

#[cfg(test)]
mod lookup_guard_tests {
    use super::*;
    struct NoWorld;
    impl ScriptEffects for NoWorld {
        type Error = ();
        fn execute(
            &mut self,
            _: StartupCommand,
            _: &mut ControlState,
            _: &mut ResetState,
            _: i32,
        ) -> Result<(), ()> {
            panic!("unexpected effect")
        }
    }
    #[test]
    fn frame_upper_guard_does_not_require_a_world() {
        let mut c = ControlState::new(0, 0x3f).unwrap();
        let mut effects = NoWorld;
        let p = Program::from_source("findframe 0,\"example\"\nfindframe -1,\"example\"").unwrap();
        let mut state = ResetState {
            program_counter: 0,
            short_stack_begin: 0,
            short_stack_end: 0,
            field_44: 0,
            continuation: 1,
        };
        let mut b = ProgramBackend {
            program: &p,
            control: &mut c,
            effects: &mut effects,
        };
        b.dispatch(&mut state, 3).unwrap();
        assert_eq!(state.program_counter, 1);
        assert_eq!(b.control.elapsed, 0);
        assert_eq!(
            b.dispatch(&mut state, 3),
            Err(ExecutionError::Lookup(LookupError::NegativeIndex(-1)))
        );
        assert_eq!(state.program_counter, 1);
        assert_eq!(b.control.elapsed, 3);
    }
}
