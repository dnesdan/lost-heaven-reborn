//! C_game housekeeping slice: sector enumeration, animation preload naming,
//! diff-program dispatch, frame-placement cleanup and inter-mission stacks.
//!
//! Reference: mafia-re pin 113b5b6, `game/mission/game.cpp` and
//! `game/mission/game.h`. Game.exe RVAs are quoted per function; the quoted
//! `game.cpp` line numbers are from that pin. No original-runtime validation
//! is claimed here.
//!
//! Legacy callback contracts use integer frame handles and marker placements;
//! the live Init lists instead retain typed borrowed identities and saved
//! placement records. Native callback side effects (projector-light
//! registration, track loading, subroutine execution) use caller-supplied
//! backends. The following larger ownership boundaries remain DEFERRED:
//! - `C_game::Done` (GAME 0x5a3c60, `game.cpp:1071`) needs the render device,
//!   indicators, camera, traffic, garage and actor owners.
//! - `C_game::ClearDiffData` (GAME 0x5af860, `game.cpp:3143` region) needs the
//!   mission scene owner (frame deletion) and the actor owner.
//! - `C_game::TickShoot` (GAME 0x5a8e70) needs the collision and effects
//!   owners.
//! - `SaveGame*` (GAME region near `game.h:612`) needs the save-game owner.
#![forbid(unsafe_code)]

use crate::frame_transform::FrameKey;

#[path = "game_clock.rs"]
mod game_clock;
pub use game_clock::{GameClock, GameClockSource};
#[path = "game_random.rs"]
mod game_random;
pub use game_random::{GameRandom, GameRandomSource};

#[cfg(test)]
#[path = "game_tick_counters_tests.rs"]
mod tick_counters_tests;

/// Opaque frame handle. Native `I3D_frame*` identity is the caller's concern.
pub type FrameId = u32;

/// Minimal placement record. The original `S_frame_placement`
/// (`game.h:226`) also stores position, rotation, scale, parent and the on
/// flag; only the compared `frame` member participates in this slice.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FramePlacement {
    pub frame: FrameId,
}

/// Synthetic frame subtree used by the enumeration and cleanup callbacks.
/// The native tree is walked through `GetChild`/`NumChildren` (indexed) or
/// the `m_pChild`/`m_pNext` link list; both views agree on membership here.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HousekeepingFrame {
    pub id: FrameId,
    /// Mirrors the `GetType() == FRAME_SECTOR` check.
    pub is_sector: bool,
    pub children: Vec<HousekeepingFrame>,
}

impl HousekeepingFrame {
    pub fn leaf(id: FrameId, is_sector: bool) -> Self {
        Self {
            id,
            is_sector,
            children: Vec::new(),
        }
    }
}

/// Native `C_Vehicle::AddSectorForProjectorLights` (GAME 0x4ce560) sink for
/// `cb_enum_sectors`.
pub trait SectorLightBackend<F> {
    fn add_sector_for_projector_lights(&mut self, sector: F);
}

/// The live frame reads `cb_enum_sectors` performs, in its order. Each read
/// borrows the caller's actual frame graph when the native body reads it.
pub trait SectorEnumFrames {
    type Frame: Copy;
    type Error;
    /// `GetType() == FRAME_SECTOR`: the inline type-word compare against 5
    /// (`cmp [edi+0x110], 5` at GAME 0x5a3b94).
    fn is_sector(&self, frame: Self::Frame) -> Result<bool, Self::Error>;
    /// `NumChildren`: the inline child-count read (`mov esi, [edi+0x11c]` at
    /// GAME 0x5a3ba2), read once before the loop.
    fn num_children(&self, frame: Self::Frame) -> Result<u32, Self::Error>;
    /// `GetChild(index)`: the frame virtual at GAME 0x5a3bb1 (`call
    /// [eax+0x30]`). `None` is its NULL return.
    fn child(&self, frame: Self::Frame, index: u32) -> Result<Option<Self::Frame>, Self::Error>;
}

/// Where `cb_enum_sectors` stopped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CbEnumSectorsError<E> {
    /// The frame graph could not supply a read the native body performs.
    Frame(E),
    /// `GetChild` returned NULL: the native recursion would read the type
    /// word through NULL (`cmp [edi+0x110]` with `edi = 0`), so the walk
    /// stops here with every earlier registration kept.
    NullChild { index: u32 },
}

/// Native `C_animations_machine_de_luxe::LoadTrack` sink for `preload_anim`.
/// The associated handle covers both original return shapes (`bool` on some
/// builds, a track handle on others); the backend decides.
pub trait AnimTrackBackend {
    type Handle;
    fn load_track(&mut self, track: &str) -> Self::Handle;
}

/// Native `C_program::CallSubroutine` sink for `global_program_run`.
/// The index identifies the matched entry of the caller's program list.
pub trait DiffProgramBackend {
    fn call_subroutine(&mut self, index: usize);
}

/// Entry of the game's own script list (`game.h:410`, `diff_programs`).
/// Program lifetime and execution stay with the mission owner; only the
/// compared `name` member participates here.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DiffProgram {
    pub name: String,
}

/// Marker for a kept player inventory (`game.h:439`, `G_Inventory*`).
/// The inventory object itself stays with the actor owner; dropping the
/// entry stands in for the original per-element `delete`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InventorySnapshot {
    pub marker: u32,
}

/// FUNCTION: GAME 0x5a3b90 (`game.cpp:1072` at pin fe7e746,
/// `S_hlp::cbEnumSectors`; PS2 name per mafia-re).
/// Registers the frame when it is a sector (`C_Vehicle::
/// AddSectorForProjectorLights`, GAME 0x4ce560), then reads the child count
/// once and recurses into `GetChild(i)` for `i = count - 1` down to 0,
/// matching the original `for (i = NumChildren(); i--;)` loop. The walk
/// borrows the live graph; nothing is snapshotted. A failed read or a NULL
/// child stops the walk and keeps the registrations already made.
pub fn cb_enum_sectors<G: SectorEnumFrames>(
    graph: &G,
    frame: G::Frame,
    backend: &mut impl SectorLightBackend<G::Frame>,
) -> Result<(), CbEnumSectorsError<G::Error>> {
    if graph.is_sector(frame).map_err(CbEnumSectorsError::Frame)? {
        backend.add_sector_for_projector_lights(frame);
    }
    let mut index = graph
        .num_children(frame)
        .map_err(CbEnumSectorsError::Frame)?;
    while index != 0 {
        index -= 1;
        let child = graph
            .child(frame, index)
            .map_err(CbEnumSectorsError::Frame)?
            .ok_or(CbEnumSectorsError::NullChild { index })?;
        cb_enum_sectors(graph, child, backend)?;
    }
    Ok(())
}

/// FUNCTION: GAME 0x5a3bd0 (`game.cpp:1057`, `S_hlp::PreloadAnim`).
/// Copies the animation name, truncates it at the first `.` (if any),
/// appends `.tck` and loads that track through the backend.
/// The original copies into a fixed 128-byte buffer; this spelling takes
/// `&str` and therefore cannot overflow that buffer.
pub fn preload_anim<B: AnimTrackBackend>(backend: &mut B, name: &str) -> B::Handle {
    let stem = name.split('.').next().unwrap_or(name);
    let mut track = String::with_capacity(stem.len() + 4);
    track.push_str(stem);
    track.push_str(".tck");
    backend.load_track(&track)
}

/// FUNCTION: GAME 0x5afd50 (`game.cpp:3181`, `C_game::GlobalProgramRun`).
/// Scans the game's own scripts from the back, runs the first entry whose
/// name matches case-insensitively (`_stricmp`, approximated with ASCII
/// case folding), and reports whether one ran.
pub fn global_program_run(
    programs: &[DiffProgram],
    name: &str,
    backend: &mut impl DiffProgramBackend,
) -> bool {
    for (index, program) in programs.iter().enumerate().rev() {
        if program.name.eq_ignore_ascii_case(name) {
            backend.call_subroutine(index);
            return true;
        }
    }
    false
}

/// FUNCTION: GAME 0x5afca0 (`game.cpp:3164`, `S_hlp::cbFreeFramePlacement`).
/// Removes the single last-listed placement of `frame` (swap-remove with
/// `break`, scanning from the back), then recurses into children in reverse
/// order.
pub fn cb_free_frame_placement(frame: &HousekeepingFrame, list: &mut Vec<FramePlacement>) {
    for index in (0..list.len()).rev() {
        if list[index].frame == frame.id {
            list.swap_remove(index);
            break;
        }
    }
    for child in frame.children.iter().rev() {
        cb_free_frame_placement(child, list);
    }
}

/// FUNCTION: GAME 0x5b0210 (`game.cpp:3202`, `C_game::InvalidateFrame`).
/// A null frame is a no-op; otherwise the frame and its subtree leave the
/// placement list through `cb_del_frame`.
pub fn invalidate_frame(frame: Option<&HousekeepingFrame>, list: &mut Vec<FramePlacement>) {
    if let Some(frame) = frame {
        cb_del_frame(frame, list);
    }
}

/// FUNCTION: GAME 0x5b0230 (`game.cpp:3209`, `S_hlp::cbDelFrame`).
/// Removes every placement of `frame` (no `break`: all occurrences go),
/// then recurses only into children that themselves have children, matching
/// the original `if (child->m_pChild)` guard. A leaf child's own placements
/// therefore survive, as do the placements of the skipped subtrees.
pub fn cb_del_frame(frame: &HousekeepingFrame, list: &mut Vec<FramePlacement>) {
    for index in (0..list.len()).rev() {
        if list[index].frame == frame.id {
            list.swap_remove(index);
        }
    }
    for child in &frame.children {
        if !child.children.is_empty() {
            cb_del_frame(child, list);
        }
    }
}

/// Native `C_game::AddFramePlacement` entry (GAME RVA 0x1b0300, VA 0x5b0300).
pub const ADD_FRAME_PLACEMENT_ENTRY: u32 = 0x5b0300;

/// Full value record of `C_game::S_frame_placement` (`game.h:363-371`) used by
/// [`add_frame_placement`]: frame handle, parent (`None` for native NULL),
/// local position, PC-layout quaternion `[s, x, y, z]`, local scale, and
/// visibility flag.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FramePlacementRecord {
    pub frame: FrameId,
    pub parent: Option<FrameId>,
    pub pos: [f32; 3],
    pub rot: [f32; 4],
    pub scale: [f32; 3],
    pub on: bool,
}

/// Frame-state reader for [`add_frame_placement`] (`game.cpp:4504-4525`).
pub trait FramePlacementBackend {
    /// Returns `true` when `GetFrameActor(frm)` holds a non-NULL actor pointer.
    fn frame_has_actor(&self, frame: FrameId) -> bool;
    fn get_parent(&self, frame: FrameId) -> Option<FrameId>;
    fn get_pos(&self, frame: FrameId) -> [f32; 3];
    fn get_rot(&self, frame: FrameId) -> [f32; 4];
    fn get_scale(&self, frame: FrameId) -> [f32; 3];
    fn is_on(&self, frame: FrameId) -> bool;
}

/// FUNCTION: GAME RVA 0x1b0300, VA 0x5b0300 (`game.cpp:4503-4525`,
/// `C_game::AddFramePlacement`).
/// Records a non-actor frame's current placement once in `placements` (reverse
/// scan for duplicates), reading `parent`, `pos`, `rot`, `scale`, and `on` in
/// native order. Returns `true` when appended, `false` when `frame` is `None`,
/// belongs to an actor, or is already listed.
pub fn add_frame_placement(
    placements: &mut Vec<FramePlacementRecord>,
    frame: Option<FrameId>,
    backend: &impl FramePlacementBackend,
) -> bool {
    let Some(frame) = frame else {
        return false;
    };
    if backend.frame_has_actor(frame) {
        return false;
    }
    for existing in placements.iter().rev() {
        if existing.frame == frame {
            return false;
        }
    }
    let parent = backend.get_parent(frame);
    let pos = backend.get_pos(frame);
    let rot = backend.get_rot(frame);
    let scale = backend.get_scale(frame);
    let on = backend.is_on(frame);
    placements.push(FramePlacementRecord {
        frame,
        parent,
        pos,
        rot,
        scale,
        on,
    });
    true
}

/// FUNCTION: GAME 0x5b1da0 (`game.cpp:3252`, `C_game::InventoryStackClear`).
/// Drops every kept inventory snapshot (`game.h:439`); the `Vec` drain runs
/// the per-element destruction the original loop spells out with `delete`.
pub fn inventory_stack_clear(stack: &mut Vec<InventorySnapshot>) {
    stack.clear();
}

/// FUNCTION: GAME 0x5b2320 (`game.cpp:3272`, `C_game::FloatStackClear`).
pub fn float_stack_clear(stack: &mut Vec<f32>) {
    stack.clear();
}

/// FUNCTION: GAME 0x5b2590 (`game.cpp:3290`, `C_game::CharacterStackClear`).
pub fn character_stack_clear(stack: &mut Vec<u32>) {
    stack.clear();
}

/// `HUMAN_PROPERTY_*` indices (`game/actors/C_human.h:19-91`).
pub const HUMAN_PROPERTY_STRENGTH: usize = 0;
pub const HUMAN_PROPERTY_ENERGY: usize = 1;
pub const HUMAN_PROPERTY_ENERGY_HAND_L: usize = 2;
pub const HUMAN_PROPERTY_ENERGY_HAND_R: usize = 3;
pub const HUMAN_PROPERTY_ENERGY_LEG_L: usize = 4;
pub const HUMAN_PROPERTY_ENERGY_LEG_R: usize = 5;
pub const HUMAN_PROPERTY_REACTIONS: usize = 6;
pub const HUMAN_PROPERTY_SPEED: usize = 7;
pub const HUMAN_PROPERTY_AGGRESIVITY: usize = 8;
pub const HUMAN_PROPERTY_INTELLIGENCE: usize = 9;
pub const HUMAN_PROPERTY_SHOOTING: usize = 10;
pub const HUMAN_PROPERTY_SIGHT: usize = 11;
pub const HUMAN_PROPERTY_HEARING: usize = 12;
pub const HUMAN_PROPERTY_DRIVING: usize = 13;
pub const HUMAN_PROPERTY_MASS: usize = 14;
pub const HUMAN_PROPERTY_MORALE: usize = 15;
pub const NUM_HUMAN_PROPERTIES: usize = 16;

/// Native push order of the 16 human properties in `C_game::CharacterStackPush`
/// (`game.cpp:4953-4968`), popped in reverse by `C_game::CharacterStackPop`.
pub const CHARACTER_STACK_PROPERTY_ORDER: [usize; NUM_HUMAN_PROPERTIES] = [
    HUMAN_PROPERTY_STRENGTH,
    HUMAN_PROPERTY_SPEED,
    HUMAN_PROPERTY_SIGHT,
    HUMAN_PROPERTY_SHOOTING,
    HUMAN_PROPERTY_REACTIONS,
    HUMAN_PROPERTY_MORALE,
    HUMAN_PROPERTY_MASS,
    HUMAN_PROPERTY_INTELLIGENCE,
    HUMAN_PROPERTY_HEARING,
    HUMAN_PROPERTY_ENERGY_LEG_R,
    HUMAN_PROPERTY_ENERGY_LEG_L,
    HUMAN_PROPERTY_ENERGY_HAND_R,
    HUMAN_PROPERTY_ENERGY_HAND_L,
    HUMAN_PROPERTY_ENERGY,
    HUMAN_PROPERTY_DRIVING,
    HUMAN_PROPERTY_AGGRESIVITY,
];

/// Inter-mission stacks (`C_game::stacks_clear`, `inventory_stack`,
/// `float_stack`, `character_stack`; `game.h:594-599`). The first push after
/// `Init` (`stacks_clear == true`) clears all three stacks before pushing.
#[derive(Clone, Debug, PartialEq)]
pub struct InterMissionStacks<I = InventorySnapshot> {
    pub stacks_clear: bool,
    pub inventory_stack: Vec<I>,
    pub float_stack: Vec<f32>,
    pub character_stack: Vec<f32>,
}

impl<I> Default for InterMissionStacks<I> {
    fn default() -> Self {
        Self {
            stacks_clear: false,
            inventory_stack: Vec::new(),
            float_stack: Vec::new(),
            character_stack: Vec::new(),
        }
    }
}

impl<I> InterMissionStacks<I> {
    pub(crate) fn prepare_live_push(&mut self, game: &mut GameInlineState) {
        self.stacks_clear |= std::mem::take(&mut game.stacks_clear);
        self.clear_if_armed();
    }

    fn clear_if_armed(&mut self) {
        if self.stacks_clear {
            self.stacks_clear = false;
            self.float_stack.clear();
            self.character_stack.clear();
            self.inventory_stack.clear();
        }
    }
}

/// Human inventory backend for [`inventory_stack_push`] and
/// [`inventory_stack_pop`] (`game.cpp:4867-4902`).
pub trait InventoryStackBackend<I> {
    fn clone_inventory(&self, human: ActorId) -> I;
    fn set_inventory(&mut self, human: ActorId, inventory: I);
    fn get_player(&self) -> Option<ActorId>;
    /// Mirrors `human->car && human->car->GetType() == ACTOR_CAR && human->seat != -1`.
    fn is_human_in_car_seat(&self, human: ActorId) -> bool;
    /// Mirrors `inventory.SetInCar(in_car, in_car ? NULL : &dropped)`.
    fn set_inventory_in_car(&mut self, human: ActorId, in_car: bool);
}

/// Native `C_game::InventoryStackPush` entry (GAME RVA 0x1b1e10, VA 0x5b1e10).
pub const INVENTORY_STACK_PUSH_ENTRY: u32 = 0x5b1e10;

/// FUNCTION: GAME RVA 0x1b1e10, VA 0x5b1e10 (`game.cpp:4866-4879`,
/// `C_game::InventoryStackPush`).
/// No-op (`false`) when `human` is `None`. When `stacks.stacks_clear` is set,
/// clears the float, character, and inventory stacks first and clears the flag,
/// then clones `human`'s inventory onto `stacks.inventory_stack`.
pub fn inventory_stack_push<I>(
    stacks: &mut InterMissionStacks<I>,
    human: Option<ActorId>,
    backend: &impl InventoryStackBackend<I>,
) -> bool {
    let Some(human) = human else {
        return false;
    };
    stacks.clear_if_armed();
    stacks.inventory_stack.push(backend.clone_inventory(human));
    true
}

/// Native `C_game::InventoryStackPop` entry (GAME RVA 0x1b20b0, VA 0x5b20b0).
pub const INVENTORY_STACK_POP_ENTRY: u32 = 0x5b20b0;

/// FUNCTION: GAME RVA 0x1b20b0, VA 0x5b20b0 (`game.cpp:4883-4902`,
/// `C_game::InventoryStackPop`).
/// Restores the last pushed inventory onto `human` and pops it. When `human`
/// is the active player, updates `SetInCar(true)` if seated in an `ACTOR_CAR`,
/// or `SetInCar(false)` otherwise. Returns `false` if `human` is `None` or the
/// stack is empty.
pub fn inventory_stack_pop<I>(
    stacks: &mut InterMissionStacks<I>,
    human: Option<ActorId>,
    backend: &mut impl InventoryStackBackend<I>,
) -> bool {
    let Some(human) = human else {
        return false;
    };
    let Some(saved) = stacks.inventory_stack.pop() else {
        return false;
    };
    backend.set_inventory(human, saved);
    if backend.get_player() == Some(human) {
        let in_car = backend.is_human_in_car_seat(human);
        backend.set_inventory_in_car(human, in_car);
    }
    true
}

/// Native `C_game::FloatStackPush` entry (GAME RVA 0x1b2350, VA 0x5b2350).
pub const FLOAT_STACK_PUSH_ENTRY: u32 = 0x5b2350;

/// FUNCTION: GAME RVA 0x1b2350, VA 0x5b2350 (`game.cpp:4911-4922`,
/// `C_game::FloatStackPush`).
/// Clears all inter-mission stacks if `stacks_clear` is armed, then pushes
/// `value` onto `stacks.float_stack`.
pub fn float_stack_push<I>(stacks: &mut InterMissionStacks<I>, value: f32) {
    stacks.clear_if_armed();
    stacks.float_stack.push(value);
}

/// Native `C_game::FloatStackPop` entry (GAME RVA 0x1b2530, VA 0x5b2530).
pub const FLOAT_STACK_POP_ENTRY: u32 = 0x5b2530;

/// FUNCTION: GAME RVA 0x1b2530, VA 0x5b2530 (`game.cpp:4924-4932`,
/// `C_game::FloatStackPop`).
/// Pops the top float into `*value` and returns `true`; leaves `*value`
/// untouched and returns `false` when the stack is empty.
pub fn float_stack_pop<I>(stacks: &mut InterMissionStacks<I>, value: &mut f32) -> bool {
    if let Some(top) = stacks.float_stack.pop() {
        *value = top;
        true
    } else {
        false
    }
}

/// Human property and HUD backend for [`character_stack_push`] and
/// [`character_stack_pop`] (`game.cpp:4942-5017`).
pub trait CharacterStackBackend {
    fn get_property(&self, human: ActorId, property: usize) -> f32;
    fn set_property(&mut self, human: ActorId, property: usize, value: f32);
    fn get_max_property(&self, human: ActorId, property: usize) -> f32;
    fn is_dead(&self, human: ActorId) -> bool;
    fn intern_force_death(&mut self, human: ActorId);
    fn get_player(&self) -> Option<ActorId>;
    fn get_wingman(&self, human: ActorId) -> i32;
    fn player_set_lives(&mut self, lives: u32);
    fn player_set_wingman_lives(&mut self, wingman: i32, lives: i32);
}

/// Native `C_game::CharacterStackPush` entry (GAME RVA 0x1b25c0, VA 0x5b25c0).
pub const CHARACTER_STACK_PUSH_ENTRY: u32 = 0x5b25c0;

/// FUNCTION: GAME RVA 0x1b25c0, VA 0x5b25c0 (`game.cpp:4941-4969`,
/// `C_game::CharacterStackPush`).
/// Pushes all 16 human properties onto `stacks.character_stack` in exact native
/// order (`STRENGTH`, `SPEED`, `SIGHT`, `SHOOTING`, `REACTIONS`, `MORALE`,
/// `MASS`, `INTELLIGENCE`, `HEARING`, `ENERGY_LEG_R`, `ENERGY_LEG_L`,
/// `ENERGY_HAND_R`, `ENERGY_HAND_L`, `ENERGY`, `DRIVING`, `AGGRESIVITY`),
/// clearing all stacks first if `stacks_clear` is armed.
pub fn character_stack_push<I>(
    stacks: &mut InterMissionStacks<I>,
    human: Option<ActorId>,
    backend: &impl CharacterStackBackend,
) -> bool {
    let Some(human) = human else {
        return false;
    };
    stacks.clear_if_armed();
    for property in CHARACTER_STACK_PROPERTY_ORDER {
        stacks
            .character_stack
            .push(backend.get_property(human, property));
    }
    true
}

/// Native `C_game::CharacterStackPop` entry (GAME RVA 0x1b2740, VA 0x5b2740).
pub const CHARACTER_STACK_POP_ENTRY: u32 = 0x5b2740;

/// FUNCTION: GAME RVA 0x1b2740, VA 0x5b2740 (`game.cpp:4973-5017`,
/// `C_game::CharacterStackPop`).
/// Pops 16 property values from `stacks.character_stack` (no-op if `human` is
/// `None` or fewer than 16 entries remain), restoring only the five energy
/// properties (`ENERGY`, `ENERGY_HAND_L`, `ENERGY_HAND_R`, `ENERGY_LEG_L`,
/// `ENERGY_LEG_R`). Forces death when restored energy is `< 0.01`, and refreshes
/// player and/or wingman HUD life gauges.
pub fn character_stack_pop<I>(
    stacks: &mut InterMissionStacks<I>,
    human: Option<ActorId>,
    backend: &mut impl CharacterStackBackend,
) -> bool {
    let Some(human) = human else {
        return false;
    };
    if stacks.character_stack.len() < NUM_HUMAN_PROPERTIES {
        return false;
    }
    let _ = stacks.character_stack.pop(); // AGGRESIVITY
    let _ = stacks.character_stack.pop(); // DRIVING
    if let Some(v) = stacks.character_stack.pop() {
        backend.set_property(human, HUMAN_PROPERTY_ENERGY, v);
    }
    if let Some(v) = stacks.character_stack.pop() {
        backend.set_property(human, HUMAN_PROPERTY_ENERGY_HAND_L, v);
    }
    if let Some(v) = stacks.character_stack.pop() {
        backend.set_property(human, HUMAN_PROPERTY_ENERGY_HAND_R, v);
    }
    if let Some(v) = stacks.character_stack.pop() {
        backend.set_property(human, HUMAN_PROPERTY_ENERGY_LEG_L, v);
    }
    if let Some(v) = stacks.character_stack.pop() {
        backend.set_property(human, HUMAN_PROPERTY_ENERGY_LEG_R, v);
    }
    for _ in 0..9 {
        let _ = stacks.character_stack.pop();
    }
    let cur_energy = backend.get_property(human, HUMAN_PROPERTY_ENERGY);
    if cur_energy < 0.01f32 {
        backend.intern_force_death(human);
    }
    let max_energy = backend.get_max_property(human, HUMAN_PROPERTY_ENERGY);
    if backend.get_player() == Some(human) {
        let raw_lives = if max_energy != 0.0 {
            ((cur_energy / max_energy) * 100.0f32) as i32
        } else {
            0
        };
        let mut lives = raw_lives as u32;
        if !backend.is_dead(human) && lives < 1 {
            lives = 1;
        }
        backend.player_set_lives(lives);
    }
    let wingman = backend.get_wingman(human);
    if wingman > -1 {
        let mut lives = if max_energy != 0.0 {
            ((cur_energy / max_energy) * 100.0f32) as i32
        } else {
            0
        };
        if !backend.is_dead(human) && lives < 1 {
            lives = 1;
        }
        backend.player_set_wingman_lives(wingman, lives);
    }
    true
}

/// Marker-only projection of `C_game::S_shadow_item` (mafia-re
/// `game/mission/game.h:142`).
///
/// Only the compared `dist` member (distance from the camera,
/// `game.h:150`) participates here; frame/model ownership and the shadow
/// tick stay with their owners (DEFERRED).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadowItem {
    pub dist: f32,
}

/// FUNCTION: GAME 0x5acfb0 (`game.cpp:2865`, `C_game::CompareShadows`).
///
/// qsort comparator by `dist`: 0 when equal, -1 when nearer, 1 otherwise.
/// The two-comparison sequence is the whole contract; NaN behavior beyond
/// it is explicitly out of scope.
pub fn compare_shadows(a: &ShadowItem, b: &ShadowItem) -> i32 {
    if a.dist == b.dist {
        0
    } else if a.dist < b.dist {
        -1
    } else {
        1
    }
}

/// FUNCTION: GAME RVA 0x1b6b60, VA 0x5b6b60 (`game.cpp:3627-3632`,
/// `C_game::S_hlp::cbFindTaxiPoints`).
/// Records every visited frame; the original pushes the frame pointer into
/// the taxi-point list and returns `I3DENUMRET_OK` to continue enumeration.
pub fn cb_find_taxi_points(frame: &HousekeepingFrame, list: &mut Vec<FrameId>) {
    list.push(frame.id);
}

/// Marker for an owned lightness entry (mafia-re `game/mission/game.h`
/// lightness list). The original holds pointers deleted one by one; dropping
/// the entry stands in for the per-element `delete`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LightnessEntry {
    pub marker: u32,
}

/// FUNCTION: GAME RVA 0x1b5780, VA 0x5b5780 (`game.cpp:3419`, `C_game::LightnessClear`).
/// Deletes every lightness entry and empties the list; the `Vec` drain runs
/// the per-element destruction the original loop spells out with `delete`.
pub fn lightness_clear(lightness: &mut Vec<LightnessEntry>) {
    lightness.clear();
}

/// `I3D_LIGHTNESS_TESTCOL` (`ls3df/I3D/I3d_scene.h:20`).
pub const I3D_LIGHTNESS_TESTCOL: u32 = 0x1;

/// Native `C_game::LightnessTick` entry (GAME RVA 0x1b57e0, VA 0x5b57e0).
pub const LIGHTNESS_TICK_ENTRY: u32 = 0x5b57e0;

/// Full `S_lightness` record (`game.h:327-336`) using `ActorId` / `FrameId`
/// handles for [`lightness_tick`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightnessTickItem {
    pub actor: Option<ActorId>,
    pub frame: FrameId,
    pub flags: u16,
    pub pos: [f32; 3],
    pub lightness: f32,
    pub target: f32,
    pub time: u32,
}

/// Scene/frame/actor backend for [`lightness_tick`] (`game.cpp:5835-5914`).
pub trait LightnessTickBackend {
    fn camera_world_pos(&self) -> [f32; 3];
    fn frame_world_pos(&self, frame: FrameId) -> [f32; 3];
    fn actor_frame(&self, actor: ActorId) -> Option<FrameId>;
    fn actor_is_rendered(&self, actor: ActorId) -> bool;
    fn actor_act_state(&self, actor: ActorId) -> i32;
    fn frame_is_sector(&self, frame: FrameId) -> bool;
    fn frame_parent(&self, frame: FrameId) -> Option<FrameId>;
    fn frame_is_on(&self, frame: FrameId) -> bool;
    fn frame_set_on(&mut self, frame: FrameId, on: bool);
    fn scene_get_lightness(
        &mut self,
        pos: [f32; 3],
        sector: Option<FrameId>,
        flags: u32,
        exclude_frame: FrameId,
    ) -> f32;
    fn set_frame_lightness(&mut self, frame: FrameId, lightness: f32);
    fn set_subtree_lightness(&mut self, frame: FrameId, lightness: f32);
}

/// FUNCTION: GAME RVA 0x1b57e0, VA 0x5b57e0 (`game.cpp:5834-5894`,
/// `C_game::LightnessTick`).
/// Round-robins one lightness entry per tick: when more than 250 ms have
/// elapsed since its last measurement and it lies within 40 m of the camera,
/// measures scene lightness at the actor's frame world position plus `pos`
/// (hiding the actor frame while measuring, skipping non-rendered, non-active,
/// or `LIGHTNESSF_SUBTREE` entries). Then moves every entry's `lightness`
/// towards `target` at `4.0 / s` (`time * 0.004`) in reverse order.
pub fn lightness_tick(
    entries: &mut [LightnessTickItem],
    lightness_next: &mut usize,
    game_time: u32,
    time: u32,
    backend: &mut impl LightnessTickBackend,
) {
    const MRG_ZERO: f32 = 1e-8;
    const MAX_SECTOR_WALK: usize = 256;
    if entries.is_empty() {
        return;
    }
    if *lightness_next >= entries.len() {
        *lightness_next = 0;
    }
    let idx = *lightness_next;
    let cam_pos = backend.camera_world_pos();
    let frame_pos = backend.frame_world_pos(entries[idx].frame);
    let diff = sub_vec3(cam_pos, frame_pos);
    let dist_sq = dot_vec3(diff, diff);
    if game_time.wrapping_sub(entries[idx].time) > 250 && dist_sq < 40.0 * 40.0 {
        entries[idx].time = game_time;
        let mut frm: Option<FrameId> = None;
        let mut sector: Option<FrameId> = None;
        let mut pos = entries[idx].pos;
        let mut measure = true;
        if let Some(actor) = entries[idx].actor {
            frm = backend.actor_frame(actor);
            if let Some(actor_frm) = frm {
                let actor_pos = backend.frame_world_pos(actor_frm);
                pos = [
                    pos[0] + actor_pos[0],
                    pos[1] + actor_pos[1],
                    pos[2] + actor_pos[2],
                ];
                let mut cur = Some(actor_frm);
                let mut steps = 0usize;
                while let Some(node) = cur {
                    if backend.frame_is_sector(node) {
                        sector = Some(node);
                        break;
                    }
                    steps += 1;
                    if steps >= MAX_SECTOR_WALK {
                        break;
                    }
                    cur = backend.frame_parent(node);
                }
            }
            if !backend.actor_is_rendered(actor)
                || backend.actor_act_state(actor) != ACTOR_STATE_ACTIVE
                || (entries[idx].flags & LIGHTNESSF_SUBTREE) != 0
            {
                measure = false;
            }
        }
        if measure {
            if let Some(actor_frm) = frm {
                let was_on = backend.frame_is_on(actor_frm);
                backend.frame_set_on(actor_frm, false);
                entries[idx].target = backend.scene_get_lightness(
                    pos,
                    sector,
                    I3D_LIGHTNESS_TESTCOL,
                    entries[idx].frame,
                );
                backend.frame_set_on(actor_frm, was_on);
            }
        }
    }
    *lightness_next = lightness_next.wrapping_add(1);
    let step = time as f32 * 0.004f32;
    for entry in entries.iter_mut().rev() {
        let delta = (entry.target - entry.lightness).abs();
        if delta > MRG_ZERO {
            if delta < step {
                entry.lightness = entry.target;
            } else if entry.target > entry.lightness {
                entry.lightness += step;
            } else {
                entry.lightness -= step;
            }
            if (entry.flags & LIGHTNESSF_SUBTREE) != 0 {
                backend.set_subtree_lightness(entry.frame, entry.lightness);
            } else {
                backend.set_frame_lightness(entry.frame, entry.lightness);
            }
        }
    }
}

/// Current score and its HUD switch (`game.h`, `score` / `score_on`).
/// Lifetime and rendering stay with the mission/HUD owners; only the
/// stored scalars participate here.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ScoreState {
    pub score: i32,
    pub score_on: bool,
}

/// Native `mafiaIndicators.BonusSetCount` sink for `ScoreSet`/`ScoreSetOn`.
pub trait HudBonusBackend {
    fn bonus_set_count(&mut self, count: i32);
}

/// FUNCTION: GAME 0x5b9fe0 (`game.cpp:3969`, `C_game::ScoreSet`).
/// Stores the score; while the switch is on the HUD bonus counter follows.
pub fn score_set(state: &mut ScoreState, value: i32, hud: &mut impl HudBonusBackend) {
    state.score = value;
    if state.score_on {
        hud.bonus_set_count(state.score);
    }
}

/// FUNCTION: GAME RVA 0x1b9fa0, VA 0x5b9fa0 (`game.cpp:3958`, `C_game::ScoreSetOn`).
/// Flips the switch; the HUD bonus counter shows the score, or `0x7fffffff`
/// (nothing) while off.
pub fn score_set_on(state: &mut ScoreState, on: bool, hud: &mut impl HudBonusBackend) {
    state.score_on = on;
    if on {
        hud.bonus_set_count(state.score);
    } else {
        hud.bonus_set_count(0x7fffffff);
    }
}

impl ScoreState {
    /// FUNCTION: GAME 0x47b6b0 (RVA 0x7b6b0, VA 0x47b6b0; `game.h:952-956`,
    /// `C_game::GetScore`): reads the stored score.
    pub fn get_score(&self) -> i32 {
        self.score
    }

    /// Working name (no outline RVA; flag read, `game.h:522`,
    /// `C_game::score_on`): whether the HUD bonus counter follows the
    /// score. No outline getter exists in the reference; `ScoreSetOn`
    /// (`game.cpp:3958-3965`) and `ScoreSet` (`game.cpp:3969-3974`) are the
    /// writers, so no Game.exe function entry is claimed. The HUD update
    /// stays with the indicators owner behind `HudBonusBackend`.
    pub fn is_score_on(&self) -> bool {
        self.score_on
    }
}

/// Opaque actor handle. Native `C_actor*` identity is the caller's concern.
pub type ActorId = u32;

fn swap_remove_one(list: &mut Vec<ActorId>, actor: ActorId) {
    for index in (0..list.len()).rev() {
        if list[index] == actor {
            list.swap_remove(index);
            break;
        }
    }
}

/// FUNCTION: GAME 0x5a79f0 (`game.cpp:2441`, `C_game::InternTempActDel`).
/// No-op when the actor is already listed as removed; otherwise
/// swap-removes its single occurrence from each of the temporary, active
/// and inactive lists (one `break` per list). The host vectors are
/// parameters because the actor owner is DEFERRED.
pub fn intern_temp_act_del(
    removed_actors: &[ActorId],
    temporary_actors: &mut Vec<ActorId>,
    active_actors: &mut Vec<ActorId>,
    inactive_actors: &mut Vec<ActorId>,
    actor: ActorId,
) {
    if removed_actors.contains(&actor) {
        return;
    }
    swap_remove_one(temporary_actors, actor);
    swap_remove_one(active_actors, actor);
    swap_remove_one(inactive_actors, actor);
}

/// Marker for a collected telephone (`game.h`, `S_Telephone`).
/// Only the compared `phone_box` flag and the source frame participate
/// here; the cache-model link stays with the scene owner.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TelephoneEntry {
    pub frame: FrameId,
    pub phone_box: bool,
}

/// FUNCTION: GAME 0x5b71b0 (`game.cpp:3686`, `S_hlp::cbTelephones`).
/// Pure mapping without I3D: the basename after the last `\`
/// (case-insensitive) `alarm01.i3d` yields `phone_box = false`,
/// `PHbox01.i3d` yields `true`; anything else is not a telephone and leaves
/// the list untouched. Returns whether an entry was pushed.
pub fn cb_telephones(frame: FrameId, file_name: &str, out: &mut Vec<TelephoneEntry>) -> bool {
    let base = file_name.rsplit('\\').next().unwrap_or(file_name);
    let phone_box = if base.eq_ignore_ascii_case("alarm01.i3d") {
        false
    } else if base.eq_ignore_ascii_case("PHbox01.i3d") {
        true
    } else {
        return false;
    };
    out.push(TelephoneEntry { frame, phone_box });
    true
}

/// Pure model-set fragment of `C_game::LoadTelephones` (part of the occupied
/// GAME 0x5b6e00 body; sibling `game.cpp:3649-3660`, cited only): scan the
/// base-cache model-set names from the back for `alarm01.i3d` and
/// `PHbox01.i3d` (ASCII-case-insensitive, the native `_stricmp`), returning
/// the kept indices. Each plain assignment while scanning backwards keeps
/// the lowest matching index; `None` is the native `0xffff` (no match).
/// The scene enumeration (`EnumFrames`) and the block expansion below stay
/// with the scene/cache owners (DEFERRED). No function credit is taken.
pub fn telephone_model_indices(model_sets: &[impl AsRef<str>]) -> (Option<u16>, Option<u16>) {
    let mut alarm: Option<u16> = None;
    let mut box_: Option<u16> = None;
    for (index, name) in model_sets.iter().enumerate().rev() {
        let name = name.as_ref();
        let base = name.rsplit('\\').next().unwrap_or(name);
        if base.eq_ignore_ascii_case("alarm01.i3d") {
            alarm = Some(index as u16);
        }
        if base.eq_ignore_ascii_case("PHbox01.i3d") {
            box_ = Some(index as u16);
        }
    }
    (alarm, box_)
}

/// Null-frame marker for [`collect_block_telephones`]: stands in for the
/// native NULL `frame` of base-cache telephone records (the scene owner
/// links the real cache model later). Scene-enumerated records always carry
/// real nonzero handles.
pub const TELEPHONE_NULL_FRAME: FrameId = 0;

/// Pure block fragment of `C_game::LoadTelephones` (part of the occupied
/// GAME 0x5b6e00 body; sibling `game.cpp:3661-3682`, cited only): expand the
/// base-cache blocks from the back, each block's models from the back. A
/// model matching the alarm index pushes a non-phone-box record, one
/// matching the box index a phone-box record (the alarm arm wins ties, the
/// native `if`/`else if`); other models push nothing. All pushed records
/// carry [`TELEPHONE_NULL_FRAME`]. The caller appends the run to the
/// collected telephones. No function credit is taken.
pub fn collect_block_telephones(
    alarm: Option<u16>,
    box_: Option<u16>,
    blocks: &[Vec<u16>],
) -> Vec<TelephoneEntry> {
    let mut out = Vec::new();
    for models in blocks.iter().rev() {
        for &model in models.iter().rev() {
            if Some(model) == alarm {
                out.push(TelephoneEntry {
                    frame: TELEPHONE_NULL_FRAME,
                    phone_box: false,
                });
            } else if Some(model) == box_ {
                out.push(TelephoneEntry {
                    frame: TELEPHONE_NULL_FRAME,
                    phone_box: true,
                });
            }
        }
    }
    out
}

/// `S_semaphore_lights` phase table (`game.cpp:90-97` at pin 113b5b6; the
/// name is a mafia-re working guess, the values are evidenced). Each entry
/// is `(red, orange, green)`: red for the first five phases, green for the
/// next four, orange for the last; the two driving directions run five
/// phases apart.
pub const SEMAPHORE_LIGHTS: [(bool, bool, bool); 10] = [
    (true, false, false),
    (true, false, false),
    (true, false, false),
    (true, false, false),
    (true, false, false),
    (false, false, true),
    (false, false, true),
    (false, false, true),
    (false, false, true),
    (false, true, false),
];

/// Which mission phase word a semaphore follows (`game.cpp:2942-2946` at pin
/// 113b5b6): the model faces along x where `|dir.x| > |dir.z|` (`phase_x`),
/// otherwise along z (`phase_z`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SemaphorePhase {
    PhaseX,
    PhaseZ,
}

/// Marker for one collected semaphore (mafia-re `S_semaphore` as used at
/// `game.cpp:2935-2947`). Only the lamp frames (`None` is the native NULL)
/// and the phase selection participate here; the `FindChildFrame` lookups
/// and the scene enumeration stay with the scene owner.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SemaphoreEntry {
    pub red: Option<FrameId>,
    pub orange: Option<FrameId>,
    pub green: Option<FrameId>,
    pub use_phase_x: bool,
}

/// FUNCTION: GAME VA 0x5ad900 (RVA 0x1ad900; `game.cpp:2924-2949`,
/// `C_game::S_hlp::cbFindSemaphores`): pure admission half. The model-type
/// check and the `RED`/`ORANGE`/`GREEN` child lookups stay with the scene
/// owner, which calls this only for models; the basename after the last `\`
/// (case-insensitive) `semafor.i3d` is kept and mapped to its phase by the
/// model direction, anything else is skipped. Returns the phase where kept.
pub fn classify_semaphore_phase(file_name: &str, dir_x: f32, dir_z: f32) -> Option<SemaphorePhase> {
    let base = file_name.rsplit('\\').next().unwrap_or(file_name);
    if !base.eq_ignore_ascii_case("semafor.i3d") {
        return None;
    }
    if dir_x.abs() > dir_z.abs() {
        Some(SemaphorePhase::PhaseX)
    } else {
        Some(SemaphorePhase::PhaseZ)
    }
}

/// FUNCTION: GAME VA 0x5add10 (RVA 0x1add10; `game.cpp:2951-2957`,
/// `C_game::LoadSemaphores`): reset half. Empties the list; the sector
/// enumeration (`EnumFrames` with `cbFindSemaphores`) stays with the scene
/// owner.
pub fn load_semaphores_reset(semaphores: &mut Vec<SemaphoreEntry>) {
    semaphores.clear();
}

/// Native per-lamp sink for [`tick_semaphores`]: switching one lamp frame
/// on or off.
pub trait SemaphoreLightBackend {
    fn set_light(&mut self, frame: FrameId, on: bool);
}

/// FUNCTION: GAME VA 0x5ade20 (RVA 0x1ade20; `game.cpp:2975-2988`,
/// `C_game::TickSemaphores`). Applies each semaphore's direction phase from
/// the lights table, from the back like the original; absent lamps
/// (`None`) are skipped. The caller stages `phase_x`/`phase_z` in `0..10`
/// (native `Init` starts them at 0/5 and `Tick` wraps past 9 back to 0).
pub fn tick_semaphores(
    semaphores: &[SemaphoreEntry],
    phase_x: usize,
    phase_z: usize,
    backend: &mut impl SemaphoreLightBackend,
) {
    let (red_x, orange_x, green_x) = SEMAPHORE_LIGHTS[phase_x];
    let (red_z, orange_z, green_z) = SEMAPHORE_LIGHTS[phase_z];
    for entry in semaphores.iter().rev() {
        let (red, orange, green) = if entry.use_phase_x {
            (red_x, orange_x, green_x)
        } else {
            (red_z, orange_z, green_z)
        };
        if let Some(frame) = entry.red {
            backend.set_light(frame, red);
        }
        if let Some(frame) = entry.orange {
            backend.set_light(frame, orange);
        }
        if let Some(frame) = entry.green {
            backend.set_light(frame, green);
        }
    }
}

/// FUNCTION: GAME 0x5add70 (RVA 0x1add70, VA 0x5add70; `game.cpp:2959-2973`,
/// `C_game::FreeSemaphores`): switches every collected lamp back on from the
/// back, then empties the list. Absent lamps (`None`) are skipped; the scene
/// enumeration that collected the entries stays with the scene owner.
pub fn free_semaphores(
    semaphores: &mut Vec<SemaphoreEntry>,
    backend: &mut impl SemaphoreLightBackend,
) {
    for index in (0..semaphores.len()).rev() {
        let entry = semaphores[index];
        if let Some(frame) = entry.red {
            backend.set_light(frame, true);
        }
        if let Some(frame) = entry.orange {
            backend.set_light(frame, true);
        }
        if let Some(frame) = entry.green {
            backend.set_light(frame, true);
        }
    }
    semaphores.clear();
}

/// FUNCTION: GAME VA 0x5b6e00 (RVA 0x1b6e00; `game.cpp:3641-3648`,
/// `C_game::LoadTelephones`): reset half. Empties the list; the sector
/// enumeration runs through the already ported [`cb_telephones`], and the
/// base-cache model-set pass stays with the cache owner.
pub fn load_telephones_reset(telephones: &mut Vec<TelephoneEntry>) {
    telephones.clear();
}

/// Marker for a collected scream area (`game.h`, `S_scream_area`).
/// Only the parsed hexadecimal `id` and the source frame participate here.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScreamAreaEntry {
    pub frame: FrameId,
    pub id: u16,
}

/// FUNCTION: GAME 0x5b9110 (`game.cpp:3859`, `S_hlp::cbScreamArea`).
/// Pure parser without I3D: non-area frames and names without the
/// case-insensitive `enm_scrm_` prefix (which needs more than the 9 prefix
/// characters, `strlen(name) > 9`) are skipped; otherwise the hexadecimal
/// number after `(` up to `)` (rest of the string when `)` is missing)
/// parses with `strtoul(..., 16)` semantics approximated as the leading
/// ASCII-whitespace-skipped hex-digit run, `0` without one, truncated to
/// `u16`. Returns whether an entry was pushed.
pub fn cb_scream_area(
    frame: FrameId,
    name: &str,
    is_area: bool,
    out: &mut Vec<ScreamAreaEntry>,
) -> bool {
    if !is_area {
        return false;
    }
    if name.len() <= 9 || !name[..9].eq_ignore_ascii_case("enm_scrm_") {
        return false;
    }
    let mut id: u16 = 0;
    if let Some(open) = name.find('(') {
        let rest = &name[open + 1..];
        let digits = match rest.find(')') {
            Some(close) => &rest[..close],
            None => rest,
        };
        let digits = digits.trim_start();
        let mut value: u32 = 0;
        let mut any = false;
        for byte in digits.bytes() {
            let digit = match byte {
                b'0'..=b'9' => (byte - b'0') as u32,
                b'a'..=b'f' => (byte - b'a' + 10) as u32,
                b'A'..=b'F' => (byte - b'A' + 10) as u32,
                _ => break,
            };
            any = true;
            value = value.wrapping_mul(16).wrapping_add(digit);
        }
        if any {
            // Matches the original `(ushort)` truncation: the low 16 bits
            // survive `u32` wrapping exactly.
            id = (value & 0xffff) as u16;
        }
    }
    out.push(ScreamAreaEntry { frame, id });
    true
}

/// FUNCTION: GAME 0x408450 (`C_actor.cpp:1734-1740`, free `rnd(int n)`).
/// Marker-only: `if (n < 1) return 0; return rand() % n`. The CRT `rand()`
/// call has no Rust owner here; the caller passes its `u32` result as
/// `random` and this keeps only the pure bound/guard step.
pub fn rnd_mod(random: u32, n: i32) -> i32 {
    if n < 1 {
        return 0;
    }
    (random % n as u32) as i32
}

/// FUNCTION: GAME 0x408470 (`C_actor.cpp:1742-1746`, free `rnd()`).
/// Marker-only: `rand() * (1.0f / RAND_MAX)` with MSVC `RAND_MAX = 0x7fff`.
/// The caller supplies the `rand()` result; this is the pure scaling step
/// (reciprocal then multiply, no wider intermediate).
pub fn rnd_unit(random: u32) -> f32 {
    random as f32 * (1.0f32 / 32767.0f32)
}

/// `MAX_HOLES` (mafia-re c894500 game/mission/game.h:529, `holes[MAX_HOLES]`,
/// cleared as 0x64 dwords at GAME 0x5a1b8a).
pub const MAX_HOLES: usize = 100;
/// `MAX_SCRATCHES` (mafia-re c894500 game/mission/game.h:654,
/// `scratches[MAX_SCRATCHES]`, four dwords each, cleared as
/// 0x190 dwords at GAME 0x5a1b99).
pub const MAX_SCRATCHES: usize = 100;

/// One `S_scratch` (mafia-re c894500 game/mission/game.h:404-411; the
/// members' names are mafia-re's): the projector, the car whose scratches
/// it marks, the car frame it projects on, and the hits counted since it
/// was taken.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GameScratchSlot {
    pub frame: Option<crate::script_scheduler::FrameReferenceId>,
    pub car: Option<crate::script_scheduler::ActorReferenceId>,
    pub car_frame: Option<crate::script_scheduler::FrameReferenceId>,
    pub hits: i32,
}

/// `C_game::holes` (+0x5b8, copies of the holes' models) and
/// `C_game::scratches` (+0x2fd8), NULL at process start. No ported writer
/// fills them yet (the track resources `Init` loads later and the hole and
/// scratch producers are unported); `num_holes` (+0x748) and
/// `hole_models` (+0x74c) are not part of this owner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameTrackSlots {
    holes: [Option<crate::script_scheduler::FrameReferenceId>; MAX_HOLES],
    scratches: [GameScratchSlot; MAX_SCRATCHES],
}

impl Default for GameTrackSlots {
    fn default() -> Self {
        Self {
            holes: [None; MAX_HOLES],
            scratches: [GameScratchSlot::default(); MAX_SCRATCHES],
        }
    }
}

impl GameTrackSlots {
    pub fn holes(&self) -> &[Option<crate::script_scheduler::FrameReferenceId>; MAX_HOLES] {
        &self.holes
    }

    pub fn scratches(&self) -> &[GameScratchSlot; MAX_SCRATCHES] {
        &self.scratches
    }

    /// `memset(holes, 0, sizeof(holes)); memset(scratches, 0,
    /// sizeof(scratches))` in `C_game::Init` (GAME 0x5a1b8a-0x5a1ba4,
    /// mafia-re c894500 game/mission/game.cpp:570-574): every slot NULL,
    /// nothing released (the frames are not owned through these slots).
    pub fn clear_for_init(&mut self) {
        self.holes = [None; MAX_HOLES];
        self.scratches = [GameScratchSlot::default(); MAX_SCRATCHES];
    }

    #[cfg(test)]
    pub(crate) fn stage_for_test(
        &mut self,
        hole: crate::script_scheduler::FrameReferenceId,
        scratch: GameScratchSlot,
    ) {
        self.holes[MAX_HOLES - 1] = Some(hole);
        self.scratches[0] = scratch;
    }
}

/// `RACE6_STATE_*` values (`game.h:47-52` at pin 113b5b6; the enumerator
/// names are mafia-re working guesses, the values are evidenced).
pub const RACE6_STATE_NONE: i32 = 0;
pub const RACE6_STATE_RUNNING: i32 = 1;
pub const RACE6_STATE_STARTED: i32 = 2;
pub const RACE6_STATE_END: i32 = 10;

mod script_events;
use script_events::EventBinding;
pub use script_events::GameScriptEvent;

/// Minimal scalar/event state behind the `C_game` inline accessors
/// (`game.h:841-961` at pin 113b5b6). The camera, using-object,
/// sledovacka, sound-arena and shvestky objects stay with their owners;
/// only the scalar, flag, handle and event-pair fields these inlines read
/// or write are owned here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GameInlineState {
    /// `player` (+0xe4, mafia-re c894500 game/mission/game.h:448-449; the
    /// name is mafia-re's, not an original symbol): the mission's last
    /// non-cutscene `ACTOR_PLAYER`, selected by `Init` over the live mission
    /// actors.
    player: Option<crate::script_scheduler::ActorReferenceId>,
    /// `player_pos` (+0x2a10) and `player_speed` (+0x2a0c; game.h:543-546,
    /// names mafia-re's), kept as their f32 bit patterns; `Init` stores the
    /// player's (or the camera's) world position and a zero speed.
    player_pos_bits: [u32; 3],
    player_speed_bits: u32,
    /// `camera_human` (+0xe8; game.h:450-452, name mafia-re's): `Init`
    /// stores the selected player as is.
    camera_human: Option<crate::script_scheduler::ActorReferenceId>,
    /// `don_ocas` (+0x2a1c): the `C_don_ocas` actor `Init` creates for the
    /// pedestrians' frames and collisions; NULL when `operator new` fails.
    don_ocas: Option<crate::script_scheduler::ActorReferenceId>,
    /// `act_state_changed` (+0x10c byte; game.h:458, name mafia-re's):
    /// `Init` clears it before the
    /// actors' `GameInit`; `ChangeActState` runs when it is set afterwards.
    act_state_changed: bool,
    clear_diff_data: bool,
    game_time: GameClock,
    game_frames: i32,
    random: GameRandom,
    init_frames: u32,
    timeout: EventBinding,
    player_fire: EventBinding,
    player_horn: EventBinding,
    player_wfall: EventBinding,
    /// `game_done` (+0x2ed8), `mission_end` (+0x48) and
    /// `growing_projectors` (+0x29e8).
    mission_end: MissionEndFlags,
    race6_state: i32,
    mission_passed: bool,
    /// `cheat_keys` (+0x2ef4) and the raw cheat word (+0x2f14) read by
    /// [`GameInlineState::get_cheats_bit6`] (`game.h:834-840` at pin
    /// 113b5b6). No cheat word toggles bit 6; the `CheatKey` writer stays
    /// with the cheat owner (DEFERRED).
    cheat_input: CheatKeysState,
    /// Staged identities for the object accessors below. The native bodies
    /// return references owned elsewhere (`G_Camera`, `C_using_object`,
    /// `C_sledovacka`, `soundArena`, `C_shvestky`); the host stages the
    /// caller-provided handle and the getters read it back. `None` is the
    /// native NULL.
    camera: Option<u32>,
    using_object: Option<u32>,
    sledovacka: Option<u32>,
    sound_arena: Option<u32>,
    shvestky: Option<u32>,
    actor_lightness: bool,
    anim_preload: bool,
    /// +0x363c `intern_load` / +0x363d `intern_loaded` (game.h:641-645,
    /// mafia-re names): `ResetIntern` sets the first and clears the second;
    /// `Init`'s `intern_load` gates read the first. Zero at process start.
    intern_load: bool,
    intern_loaded: bool,
    /// `holes` (+0x5b8) and `scratches` (+0x2fd8), cleared by `Init` when
    /// `intern_load` is set.
    track_slots: GameTrackSlots,
    /// `wheel_anim_time` (+0x2d88) and `wheel_anim_time_formula` (+0x2d8c),
    /// the steering wheels' animation lengths in ms (mafia-re c894500
    /// game/mission/game.h:586-588), kept as their f32 bit patterns.
    wheel_anim_time_bits: u32,
    wheel_anim_time_formula_bits: u32,
    weather_buffer: i32,
    /// Night-mission switch (`game.h:419`, offset 0x2d44, `GAME_NIGHTMISSION's`).
    /// Written by [`GameInlineState::set_night_mission`].
    night_mission: bool,
    /// Staged mission objective ids (`mafiaLoadSave` objectives list,
    /// mafia-re game/mission/C_program.cpp:5164-5172 at pin fe7e746).
    /// Written by the `mission_objectives*` setters below; per-id text and
    /// HUD display stay with the text/indicator owners.
    pub objectives: Vec<u32>,
    /// Staged mission-help calls shadowing the indicator owner. Applied by
    /// the objective leaves; read out for evidence or later HUD application.
    pub mission_help_log: crate::game_loadsave_lifecycle::MissionHelpLog,
    /// Staged subtitle requests (`INTRO_SUBTITLE_ADD` pairs and
    /// `SUBTITLE_ADD` ids, mafia-re game/mission/C_program.cpp:6033-6039 and
    /// 7554-7557 at pin fe7e746). Written by the `mission_subtitle*`
    /// setters below; text lookup and HUD display stay deferred.
    pub subtitles: Vec<StagedSubtitle>,
    /// Retained light-cache collection (`C_game::light_cache` plus the reset
    /// words, mafia-re game/mission/game.cpp:314-315, 5923-5928 at pin fe7e746).
    /// `None` until a `UseLightCache` effect collects it; per-frame culling
    /// runs through [`GameInlineState::light_cache_time`] and the session
    /// light-cache tick owner.
    pub light_cache: Option<crate::mission_effects::SessionLightCache>,
    /// Staged timer request (`TIMERON` 50: `TimerSetTime(h, m, s)` plus
    /// `TimerSetInterval(i)` and the `INDF_TIMER` flag, mafia-re
    /// game/mission/C_program.cpp:3547-3555 at pin fe7e746). Written by the
    /// `timer_on` setter below. The indicators own the running clock.
    pub timer_request: Option<StagedTimer>,
    /// Live IShow ids (`C_game::i_shows` ids at +0x2f18, mafia-re
    /// game/mission/game.h:592 at pin fe7e746). Empty until `STREAM_CREATE`
    /// lands; `GetIShow` misses on an empty registry, so `STREAM_PLAY`
    /// advances silently without any show object. Show objects themselves
    /// stay with the future IShow owner.
    pub ishows: std::collections::BTreeSet<i32>,
    /// Light-cache countdown word (`C_game::light_cache_time`, +0x178,
    /// mafia-re game/mission/game.cpp:315, 1676-1681, 5926, 5951-5953 at pin
    /// fe7e746). `UseLightCacheSystem` and `RecomputeLightCache` store -1;
    /// the per-frame tick stores 2023 on expiry and subtracts the tick while
    /// positive. Written by [`GameInlineState::set_light_cache_time`].
    pub light_cache_time: i32,
    /// Script float-register handle for `RACING_MISSION6_START` (`game.h:459`,
    /// offset 0x2ee0). `None` is the native NULL; the register itself stays
    /// with the script owner. Written by [`GameInlineState::set_race6_result`].
    race6_result: Option<u32>,
    /// Player-failure latch (`game.h:404`, offset 0x2ad8). `C_human` sets it,
    /// `C_car` clears it; `Tick` runs the failure menu once the screen has
    /// faded out. Written by [`GameInlineState::set_game_failed`].
    game_failed: bool,
    /// `score_on` (+0x363e) and `score` (+0x3640), the single owner of the
    /// pair `ScoreSetOn`/`ScoreSet` and `C_game::Init` write.
    score: ScoreState,
    /// `SetCameraRotRepair`'s flag (+0x3644) and the captured quaternion.
    /// Clearing the flag in `Init` (GAME 0x5a0960) retires the saved value.
    camera_rot_repair: Option<[u32; 4]>,
    /// `heal_cheat` (+0x3664): set by `Init` (GAME 0x5a0966), cleared by the
    /// `KREFJEZIVOT` cheat once it heals.
    heal_cheat: bool,
    /// `stacks_clear` (+0x2e4c): set by `Init` (GAME 0x5a096d); the first
    /// inter-mission stack push empties the stacks first and clears it.
    stacks_clear: bool,
    /// `death_fade_time` (+0x2fd4): 7000 from `Init` (GAME 0x5a0974).
    death_fade_time: i32,
    /// `next_i_show_id` (+0x2f38), the id `CreateIShow` gives next.
    next_i_show_id: i32,
    /// `next_sound_number` (+0x30c), the number `Play3DSound` returns next.
    next_sound_number: i32,
    /// `sounds_fading` (+0x310).
    sounds_fading: i32,
    /// `lightness_next` (+0x160), the entry `LightnessTick` checks next.
    lightness_next: i32,
    /// `diff_programs` (+0x2afc), the game's own scripts `GlobalProgramRun`
    /// (GAME 0x5afd50) searches before the mission's. Only the script
    /// command `LoadDiffData` (GAME 0x5ae480, unported) adds to it, so a
    /// fresh session holds it empty, as a fresh native game does.
    diff_programs: Vec<DiffProgram>,
    /// `sound_play_timer` (+0x304), an `S_timer` (mafia-re game/tools.h:17-22
    /// at pin fe7e746: `uint time`, `uint period`, constructed `0, 200`).
    sound_play_timer: SoundPlayTimer,
    /// `semaphore_phase_x` (+0x19c) and `semaphore_phase_z` (+0x1a0; mafia-re
    /// `c894500` `game/mission/game.h:482-483`): signed traffic-light phase
    /// indices into [`SEMAPHORE_LIGHTS`] (`0..10`), default `0`.
    semaphore_phase_x: i32,
    semaphore_phase_z: i32,
    /// `mafiaLoadSave` autosave slot state (`skip_save`, `mission_name_id`,
    /// `savegame`, `savegames`) and host-staged log driven by `AUTOSAVEGAME`
    /// (129) and `AUTOSAVEGAMEFULL` (130) via `SaveGameFromScript` (GAME
    /// `0x6072f0`).
    pub autosave_state: crate::game_loadsave_lifecycle::SaveGameSlotState,
    pub autosave_log: crate::game_loadsave_lifecycle::StagedAutoSaveLog,
    /// Host-owned `C_game` IShow stream registry (`i_shows` +0x2f18,
    /// `i_show_fades` +0x2f28, `city_music_paused` +0x2fb0; mafia-re `fe7e746`
    /// `game/mission/game.h:592-606`, `game.cpp:5980-6178`), driven by
    /// `STREAM_CREATE`/`PLAY`/`PAUSE`/`STOP`/`DESTROY`/`FADEVOL`/`SETLOOP`
    /// and `CITYMUSIC_OFF`/`ON`.
    pub stream_shows: GameStreamRegistry,
}

/// `C_game::sound_play_timer`'s `S_timer`, the existing port shared with the
/// police manager.
pub type SoundPlayTimer = crate::police_state::PoliceTimer;

/// `sound_play_timer.period` from `C_game::Init` (`mov [esi+0x308], 0x32d`
/// at GAME 0x5a0b6f).
pub const GAME_INIT_SOUND_PLAY_PERIOD: u32 = 813;

/// One staged subtitle request, in call order. Host staging for the HUD
/// side of `INTRO_SUBTITLE_ADD`/`SUBTITLE_ADD`; text lookup and display
/// stay deferred with the text/indicator owners.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StagedSubtitle {
    /// `IntroSubtitlesAdd(a, b)` pair.
    Intro(u32, u32),
    /// `IntroSubtitlesAddSimple(id)` id.
    Simple(u32),
}

/// One host-owned `S_i_show` stream entry (`game.h:189-196`) plus its staged
/// playback transport state. Float fields are stored as bit patterns so
/// [`GameInlineState`] preserves `PartialEq, Eq`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameStreamEntry {
    pub show: u32,
    pub id: i32,
    pub flags: u32,
    pub name: Option<Vec<u8>>,
    pub own_volume_bits: u32,
    pub device_volume_bits: u32,
    pub playing: bool,
    pub paused: bool,
    pub position_ms: u32,
    /// Retain the exact audio frame within a millisecond across mixer blocks.
    pub(crate) sub_ms_frames: u32,
    /// Set from the opened source. A requested .ogg may actually be an MP3.
    pub(crate) vorbis: bool,
    pub(crate) play_source: Option<String>,
}

impl GameStreamEntry {
    pub(crate) fn seek_ms(&mut self, ms: u32) {
        self.position_ms = ms;
        self.sub_ms_frames = 0;
        // mafia-re 2a0d9f5 ls3df/IGraph/IShow.cpp:923-945. A seek while
        // stopped primes the Ogg buffer for Play at this position.
        if self.vorbis && !self.playing {
            self.paused = true;
        }
    }

    pub fn own_volume(&self) -> f32 {
        f32::from_bits(self.own_volume_bits)
    }

    pub fn device_volume(&self) -> f32 {
        f32::from_bits(self.device_volume_bits)
    }

    pub fn is_looping(&self) -> bool {
        (self.flags & crate::ishow_renderer::ISHOWF_LOOP) != 0
    }
}

/// One active stream volume fade (`C_game::S_i_show_fade`, `game.h:198-205`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameStreamFade {
    pub id: i32,
    pub from_bits: u32,
    pub to_bits: u32,
    pub time: i16,
    pub length: i16,
}

impl GameStreamFade {
    pub fn from_volume(&self) -> f32 {
        f32::from_bits(self.from_bits)
    }

    pub fn to_volume(&self) -> f32 {
        f32::from_bits(self.to_bits)
    }
}

/// Host-owned `C_game` stream/show list (`i_shows`, `i_show_fades`,
/// `city_music_paused`), kept in sync with `GameInlineState::ishows` and
/// `next_i_show_id`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GameStreamRegistry {
    pub shows: Vec<GameStreamEntry>,
    pub fades: Vec<GameStreamFade>,
    pub city_music_paused: bool,
    pub city_music_off_calls: u32,
    next_token: u32,
}

impl GameStreamRegistry {
    pub fn clear(&mut self) {
        self.shows.clear();
        self.fades.clear();
        self.city_music_paused = false;
        self.city_music_off_calls = 0;
        self.next_token = 0;
    }

    /// Script IShows share the native game-clock fade list. The mixer applies
    /// the device music setting once, after combining all stream gains.
    /// mafia-re 2a0d9f5 game/mission/game.cpp:2131-2171, confirmed in
    /// GAME 0x5a6459..0x5a65ce (16-bit age, signed comparison, PC24 math).
    pub(crate) fn tick_script_fades(&mut self, elapsed_ms: u32) {
        use crate::native_precision::{add, div, mul, sub};
        let mut index = 0;
        while index < self.fades.len() {
            let fade = &mut self.fades[index];
            fade.time = fade.time.wrapping_add(elapsed_ms as i16);
            let fade = *fade;
            let done = fade.time >= fade.length;
            if let Some(pos) = self.find_index(fade.id) {
                let show = &mut self.shows[pos];
                let (from, to) = (fade.from_volume(), fade.to_volume());
                if done && to < 0.005 && to < from {
                    // The fade calls Stop only. STREAM_STOP also seeks to zero.
                    show.playing = false;
                    show.paused = false;
                } else {
                    let volume = if done {
                        to
                    } else {
                        let amount = div(fade.time as f32, fade.length as f32);
                        add(mul(amount, sub(to, from)), from)
                    };
                    show.device_volume_bits = volume.to_bits();
                    show.own_volume_bits = volume.to_bits();
                }
            }
            if done {
                self.fades.swap_remove(index);
            } else {
                index += 1;
            }
        }
    }

    pub fn find(&self, id: i32) -> Option<&GameStreamEntry> {
        self.shows.iter().rev().find(|entry| entry.id == id)
    }

    fn find_index(&self, id: i32) -> Option<usize> {
        (0..self.shows.len())
            .rev()
            .find(|&i| self.shows[i].id == id)
    }
}

/// One staged timer request, in call order. Host staging for the HUD
/// side of `TIMERON`; the countdown display and the traffic wave-cancel
/// run through their own owners (the cancel is staged alongside).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StagedTimer {
    /// `TimerSetTime` hour word.
    pub hour: u32,
    /// `TimerSetTime` minute word.
    pub minute: u32,
    /// `TimerSetTime` second word.
    pub second: u32,
    /// `TimerSetInterval` seconds.
    pub interval: u32,
}

impl GameInlineState {
    /// FUNCTION: GAME 0x47b520 (RVA 0x7b520, VA 0x47b520; mafia-re c894500 `game/mission/game.h:1050-1053`,
    /// `C_game::GetPlayer`): reads the player `Init` selected (the
    /// mission's last `ACTOR_PLAYER` without `ACTF_CUTSCENE`). `None` is the
    /// native NULL.
    pub fn get_player(&self) -> Option<crate::script_scheduler::ActorReferenceId> {
        self.player
    }

    /// Store of [`GameInlineState::get_player`]'s slot; `Init`'s selection
    /// runs in `MissionLoadSession::player_select_for_init` over the live
    /// mission actors.
    pub fn set_player(&mut self, player: Option<crate::script_scheduler::ActorReferenceId>) {
        self.player = player;
    }

    /// `player_pos` (+0x2a10) as stored by `Init`.
    pub fn player_pos(&self) -> [f32; 3] {
        self.player_pos_bits.map(f32::from_bits)
    }

    pub fn set_player_pos(&mut self, pos: [f32; 3]) {
        self.player_pos_bits = pos.map(f32::to_bits);
    }

    /// `player_speed` (+0x2a0c) as stored by `Init`.
    pub fn player_speed(&self) -> f32 {
        f32::from_bits(self.player_speed_bits)
    }

    pub fn set_player_speed(&mut self, speed: f32) {
        self.player_speed_bits = speed.to_bits();
    }

    /// `camera_human` (+0xe8).
    pub fn camera_human(&self) -> Option<crate::script_scheduler::ActorReferenceId> {
        self.camera_human
    }

    pub fn set_camera_human(&mut self, human: Option<crate::script_scheduler::ActorReferenceId>) {
        self.camera_human = human;
    }

    /// `don_ocas` (+0x2a1c).
    pub fn don_ocas(&self) -> Option<crate::script_scheduler::ActorReferenceId> {
        self.don_ocas
    }

    pub fn set_don_ocas(&mut self, actor: Option<crate::script_scheduler::ActorReferenceId>) {
        self.don_ocas = actor;
    }

    /// `act_state_changed` (+0x10c).
    pub fn act_state_changed(&self) -> bool {
        self.act_state_changed
    }

    pub fn set_act_state_changed(&mut self, changed: bool) {
        self.act_state_changed = changed;
    }
    /// `holes` and `scratches` (see [`GameTrackSlots`]).
    pub fn track_slots(&self) -> &GameTrackSlots {
        &self.track_slots
    }

    pub fn track_slots_mut(&mut self) -> &mut GameTrackSlots {
        &mut self.track_slots
    }

    /// The flag lent to `C_actor::SetActState` (GAME 0x406da0), which
    /// raises it before storing a changed state.
    pub fn act_state_changed_mut(&mut self) -> &mut bool {
        &mut self.act_state_changed
    }

    /// FUNCTION: GAME 0x47b540 (RVA 0x7b540, VA 0x47b540; `game.h:857-862`,
    /// `C_game::SetClearDiffData`): sets the cleared-differences flag
    /// (`CLEARDIFFERENCES`'; PS2's does nothing).
    pub fn set_clear_diff_data(&mut self) {
        self.clear_diff_data = true;
    }

    /// Reads the flag written by [`GameInlineState::set_clear_diff_data`].
    pub fn clear_diff_data(&self) -> bool {
        self.clear_diff_data
    }

    pub(crate) fn take_clear_diff_data(&mut self) -> bool {
        std::mem::take(&mut self.clear_diff_data)
    }

    /// The POD erases and stores at GAME 0x5a0d82-0x5a0de4, inside
    /// `C_game::Init` (REA ev_67ab357fe5f281740e780f4e3b413abe2cfe2da884f45c533a229c3b1ea9f020).
    /// Clears borrowed references, not the named frames/actors, then the
    /// +0x2ad9 byte and `C_crash_obj::count` dword. Working fragment name,
    /// not a separately reconstructed function or `ClearDiffData`.
    pub fn init_diff_clear(&mut self, lists: &mut GameInitLists, crash_object_count: &mut u32) {
        lists.diff_frames.clear();
        lists.diff_actors.clear();
        self.clear_diff_data = false;
        *crash_object_count = 0;
    }

    /// FUNCTION: GAME 0x47b560 (RVA 0x7b560, VA 0x47b560; `game.h:868-873`,
    /// `C_game::GetGameTime`): reads the game's time.
    pub fn get_game_time(&self) -> i32 {
        self.game_time.get()
    }

    /// Staging for [`GameInlineState::get_game_time`]; the `Tick` advance
    /// itself stays with the game-tick owner.
    pub fn set_game_time(&mut self, game_time: i32) {
        self.game_time.set(game_time);
    }

    /// Read-only observation of the represented signed PC game-frame counter.
    pub fn game_frame_count(&self) -> i32 {
        self.game_frames
    }

    /// Three consecutive counter writes in C_game::Tick (RVA 0x1a51c0),
    /// mafia-re fe7e7464 game.cpp. Weather, failure/death handling and deferred
    /// actor resolution precede this boundary. This fragment does not perform
    /// those dependencies or a complete Tick and claims no function credit.
    pub(crate) fn advance_tick_counters(&mut self, delta: u32) -> i32 {
        let time = self.get_game_time().wrapping_add(delta as i32);
        self.set_game_time(time);
        self.game_frames = self.game_frames.wrapping_add(1);
        self.init_frames = self.init_frames.wrapping_add(1);
        time
    }

    /// Non-owning live clock source for programs retained by this game.
    pub fn game_clock(&self) -> GameClockSource {
        self.game_time.reader()
    }

    /// Shared by script programs and `C_traffic_generator::GameInit`'s
    /// element shuffle; the other native rand() consumers are not yet bound
    /// to this stream (see the `game_random` module notes).
    pub fn random_source(&self) -> GameRandomSource {
        self.random.source()
    }

    /// Call at the original initialization boundary with its observed seed.
    /// Never seed at program Init or at each Tick.
    pub fn seed_random(&mut self, seed: u32) {
        self.random.seed(seed);
    }

    /// The CRT stream's `holdrand` word (GAME 0x63a200), read only
    /// (diagnostics and tests).
    pub fn random_state(&self) -> u32 {
        self.random.state()
    }

    /// FUNCTION: GAME 0x47b570 (RVA 0x7b570, VA 0x47b570; `game.h:874-878`,
    /// `C_game::GetInitFrames`): reads the frames counted since `Init`.
    pub fn get_init_frames(&self) -> u32 {
        self.init_frames
    }

    /// Staging for [`GameInlineState::get_init_frames`]; the `Tick`
    /// increment itself stays with the game-tick owner.
    pub fn set_init_frames(&mut self, init_frames: u32) {
        self.init_frames = init_frames;
    }

    /// FUNCTION: GAME 0x47b5a0 (RVA 0x7b5a0, VA 0x47b5a0; `game.h:888-894`,
    /// `C_game::SetTimeOutEvent`): stores the timeout script and event.
    pub fn set_timeout_event(&mut self, program: u32, event: i32) {
        self.timeout = EventBinding::external(program, event);
    }

    /// Actor-backed registrations never leak a numeric script pointer.
    pub fn timeout_event(&self) -> (u32, i32) {
        self.timeout.external_pair()
    }

    /// FUNCTION: GAME 0x47b5c0 (RVA 0x7b5c0, VA 0x47b5c0; `game.h:895-900`,
    /// `C_game::SetPlayerFireEvent`): stores the player-fire script and event.
    pub fn set_player_fire_event(&mut self, program: u32, event: i32) {
        self.player_fire = EventBinding::external(program, event);
    }

    /// Reads the pair written by [`GameInlineState::set_player_fire_event`].
    pub fn player_fire_event(&self) -> (u32, i32) {
        self.player_fire.external_pair()
    }

    /// FUNCTION: GAME 0x47b5e0 (RVA 0x7b5e0, VA 0x47b5e0; `game.h:901-906`,
    /// `C_game::SetPlayerHornEvent`): stores the player-horn script and event.
    pub fn set_player_horn_event(&mut self, program: u32, event: i32) {
        self.player_horn = EventBinding::external(program, event);
    }

    /// Reads the pair written by [`GameInlineState::set_player_horn_event`].
    pub fn player_horn_event(&self) -> (u32, i32) {
        self.player_horn.external_pair()
    }

    /// FUNCTION: GAME 0x47b600 (RVA 0x7b600, VA 0x47b600; `game.h:907-912`,
    /// `C_game::SetPlayerWFallEvent`): stores the player-fall script and event.
    pub fn set_player_wfall_event(&mut self, program: u32, event: i32) {
        self.player_wfall = EventBinding::external(program, event);
    }

    /// Reads the pair written by [`GameInlineState::set_player_wfall_event`].
    pub fn player_wfall_event(&self) -> (u32, i32) {
        self.player_wfall.external_pair()
    }

    /// FUNCTION: GAME 0x47b630 (RVA 0x7b630, VA 0x47b630; `game.h:917-922`,
    /// `C_game::SetMissionEnd`): stores how the mission ends (1 on
    /// `ENDOFMISSION`, 2 on failure-menu exit/retry).
    pub fn set_mission_end(&mut self, value: i32) {
        self.mission_end.mission_end = value;
    }

    /// Reads the value written by [`GameInlineState::set_mission_end`].
    pub fn mission_end(&self) -> i32 {
        self.mission_end.mission_end
    }

    /// FUNCTION: GAME 0x47b640 (RVA 0x7b640, VA 0x47b640; `game.h:922-927`,
    /// `C_game::SetRace6State`): `start` selects `RACING_MISSION6_START`'s
    /// `RACE6_STATE_STARTED`, otherwise `RACE6_STATE_NONE`.
    pub fn set_race6_state(&mut self, start: bool) {
        self.race6_state = if start {
            RACE6_STATE_STARTED
        } else {
            RACE6_STATE_NONE
        };
    }

    /// FUNCTION: GAME 0x47b660 (RVA 0x7b660, VA 0x47b660; `game.h:927-932`,
    /// `C_game::GetRace6State`): reads the race state.
    pub fn get_race6_state(&self) -> i32 {
        self.race6_state
    }

    /// The host drives the nested racing loop across interactive frames.
    pub(crate) fn enter_mission_race(&mut self) {
        self.race6_state = RACE6_STATE_RUNNING;
    }

    pub(crate) fn leave_mission_race(&mut self) {
        self.race6_state = RACE6_STATE_END;
    }

    /// FUNCTION: GAME 0x47b6c0 (RVA 0x7b6c0, VA 0x47b6c0; `game.h:957-961`,
    /// `C_game::SetMissionPassed`): stores whether the mission passed
    /// (`ENDOFMISSION`'s, cleared by `Init`); the garage's `GarageGameDone`
    /// lets the player choose the cars while it is set.
    pub fn set_mission_passed(&mut self, value: bool) {
        self.mission_passed = value;
    }

    /// Reads the gate written by [`GameInlineState::set_mission_passed`].
    pub fn mission_passed(&self) -> bool {
        self.mission_passed
    }

    /// FUNCTION: GAME 0x47b510 (RVA 0x7b510, VA 0x47b510; `game.h:842-846`,
    /// `C_game::GetCamera`): reads the staged camera handle. The native body
    /// returns the owned `G_Camera` reference; the object stays with its
    /// owner (DEFERRED) and `None` is the native NULL.
    pub fn get_camera(&self) -> Option<u32> {
        self.camera
    }

    /// Staging for [`GameInlineState::get_camera`]; the camera owner itself
    /// stays with the caller.
    pub fn stage_camera(&mut self, camera: Option<u32>) {
        self.camera = camera;
    }

    /// FUNCTION: GAME 0x47b530 (RVA 0x7b530, VA 0x47b530; `game.h:852-856`,
    /// `C_game::GetUsingObject`): reads the staged using-object handle. The
    /// native body returns the owned `C_using_object` reference; the object
    /// stays with its owner (DEFERRED).
    pub fn get_using_object(&self) -> Option<u32> {
        self.using_object
    }

    /// Staging for [`GameInlineState::get_using_object`].
    pub fn stage_using_object(&mut self, using_object: Option<u32>) {
        self.using_object = using_object;
    }

    /// FUNCTION: GAME 0x47b550 (RVA 0x7b550, VA 0x47b550; `game.h:863-867`,
    /// `C_game::GetSledovacka`): reads the staged sledovacka handle. The
    /// native body returns the owned `C_sledovacka` reference; the object
    /// stays with its owner (DEFERRED).
    pub fn get_sledovacka(&self) -> Option<u32> {
        self.sledovacka
    }

    /// Staging for [`GameInlineState::get_sledovacka`].
    pub fn stage_sledovacka(&mut self, sledovacka: Option<u32>) {
        self.sledovacka = sledovacka;
    }

    /// FUNCTION: GAME 0x47b580 (RVA 0x7b580, VA 0x47b580; `game.h:878-882`,
    /// `C_game::GetSoundArena`): reads the staged sound-arena handle. The
    /// native body returns the owned `soundArena` reference; the object
    /// stays with its owner (DEFERRED).
    pub fn get_sound_arena(&self) -> Option<u32> {
        self.sound_arena
    }

    /// Staging for [`GameInlineState::get_sound_arena`].
    pub fn stage_sound_arena(&mut self, sound_arena: Option<u32>) {
        self.sound_arena = sound_arena;
    }

    /// FUNCTION: GAME 0x47b620 (RVA 0x7b620, VA 0x47b620; `game.h:913-916`,
    /// `C_game::GetShvestky`): reads the staged shvestky (police) handle.
    /// The native body returns the owned `C_shvestky` reference; the object
    /// stays with its owner (DEFERRED).
    pub fn get_shvestky(&self) -> Option<u32> {
        self.shvestky
    }

    /// Staging for [`GameInlineState::get_shvestky`].
    pub fn stage_shvestky(&mut self, shvestky: Option<u32>) {
        self.shvestky = shvestky;
    }

    /// FUNCTION: GAME 0x47b680 (RVA 0x7b680, VA 0x47b680; `game.h:937-941`,
    /// `C_game::SetActorLightness`): stores the actor-lightness switch.
    pub fn set_actor_lightness(&mut self, on: bool) {
        self.actor_lightness = on;
    }

    /// Reads the switch written by [`GameInlineState::set_actor_lightness`].
    pub fn actor_lightness(&self) -> bool {
        self.actor_lightness
    }

    /// The live `score_on`/`score` pair.
    pub fn score(&self) -> ScoreState {
        self.score
    }

    /// Mutable access for the `ScoreSetOn`/`ScoreSet` writers.
    pub fn score_mut(&mut self) -> &mut ScoreState {
        &mut self.score
    }

    /// Reads `camera_rot_repair`.
    pub fn camera_rot_repair(&self) -> bool {
        self.camera_rot_repair.is_some()
    }

    /// Keep the exact WXYZ words captured by SetCameraRotRepair. An absent
    /// camera skips the store, preserving any earlier request.
    pub(crate) fn remember_camera_rotation(&mut self, rotation: crate::native_transform::SQuat) {
        self.camera_rot_repair = Some(rotation.wxyz.map(f32::to_bits));
    }

    pub(crate) fn take_camera_rotation(&mut self) -> Option<crate::native_transform::SQuat> {
        self.camera_rot_repair
            .take()
            .map(|bits| crate::native_transform::SQuat {
                wxyz: bits.map(f32::from_bits),
            })
    }

    #[cfg(test)]
    pub(crate) fn stage_camera_rot_repair(&mut self, on: bool) {
        self.camera_rot_repair = on.then_some([1.0_f32.to_bits(), 0, 0, 0]);
    }

    /// Reads `heal_cheat`.
    pub fn heal_cheat(&self) -> bool {
        self.heal_cheat
    }

    /// Reads `stacks_clear`.
    pub fn stacks_clear(&self) -> bool {
        self.stacks_clear
    }

    /// Reads `death_fade_time`.
    pub fn death_fade_time(&self) -> i32 {
        self.death_fade_time
    }

    /// The `C_game::Init` scalar stores between `score = 0` and
    /// `unknown_140.clear()` in Game.exe order (GAME 0x5a0960-0x5a097e):
    /// `camera_rot_repair = false`, `heal_cheat = true`, `stacks_clear =
    /// true`, `death_fade_time = 7000`, `actor_lightness = false`. Working
    /// name for an inline span of the occupied `Init` entry; no function
    /// credit is taken.
    pub fn game_init_flag_resets(&mut self) {
        self.camera_rot_repair = None;
        self.heal_cheat = game_init_heal_cheat();
        self.stacks_clear = true;
        self.death_fade_time = game_init_death_fade_time();
        self.set_actor_lightness(false);
    }

    /// FUNCTION: GAME 0x47b690 (RVA 0x7b690, VA 0x47b690; `game.h:942-946`,
    /// `C_game::SetAnimPreload`): stores the animation-preload switch.
    pub fn set_anim_preload(&mut self, on: bool) {
        self.anim_preload = on;
    }

    /// Reads the switch written by [`GameInlineState::set_anim_preload`].
    pub fn anim_preload(&self) -> bool {
        self.anim_preload
    }

    /// The inline `C_game::GetWheelAnimTime` (mafia-re c894500
    /// game/mission/game.h:1278-1281): `AutoRidicVolant.I3D`'s length.
    pub fn wheel_anim_time(&self) -> f32 {
        f32::from_bits(self.wheel_anim_time_bits)
    }

    /// `wheel_anim_time_formula`: `FormuleVolant.I3D`'s length.
    pub fn wheel_anim_time_formula(&self) -> f32 {
        f32::from_bits(self.wheel_anim_time_formula_bits)
    }

    /// `Init`'s stores `wheel_anim_time = 0.0f; wheel_anim_time_formula =
    /// 0.0f` (GAME 0x5a0fe2-0x5a0fe8, `mov [esi+0x2d88], ebx` with ebx 0).
    pub fn reset_wheel_anim_times(&mut self) {
        self.wheel_anim_time_bits = 0;
        self.wheel_anim_time_formula_bits = 0;
    }

    /// `wheel_anim_time = (float)set->GetEndTime()` (GAME 0x5a1081-0x5a1089:
    /// `fild dword`, `fstp float`): the int milliseconds rounded to binary32.
    pub fn set_wheel_anim_time(&mut self, end_time_ms: i32) {
        self.wheel_anim_time_bits = (end_time_ms as f32).to_bits();
    }

    /// The formula wheel's store (GAME 0x5a12ba-0x5a12c2).
    pub fn set_wheel_anim_time_formula(&mut self, end_time_ms: i32) {
        self.wheel_anim_time_formula_bits = (end_time_ms as f32).to_bits();
    }

    /// The inline `C_game::ResetIntern` (game.h:1014-1018, no outline body;
    /// inlined in `C_mission::Open` as the stores at GAME 0x5409f2 and 0x5409f9):
    /// `intern_load = true; intern_loaded = false`.
    pub fn reset_intern(&mut self) {
        self.intern_load = true;
        self.intern_loaded = false;
    }

    /// The live `intern_load` (+0x363c) that `Init`'s gates read.
    pub fn intern_load(&self) -> bool {
        self.intern_load
    }

    /// The live `intern_loaded` (+0x363d).
    pub fn intern_loaded(&self) -> bool {
        self.intern_loaded
    }

    /// FUNCTION: GAME 0x47b6a0 (RVA 0x7b6a0, VA 0x47b6a0; `game.h:947-951`,
    /// `C_game::SetWeatherBuffer`): stores the weather buffer value.
    pub fn set_weather_buffer(&mut self, value: i32) {
        self.weather_buffer = value;
    }

    /// Reads the value written by [`GameInlineState::set_weather_buffer`].
    pub fn weather_buffer(&self) -> i32 {
        self.weather_buffer
    }

    /// Staging for [`GameInlineState::get_cheats_bit6`]; the cheat-word
    /// writer itself stays with the cheat owner.
    pub fn set_cheats(&mut self, cheats: u32) {
        self.cheat_input.cheats = cheats;
    }

    /// Inline cheat-bit read (working name; `game.h:834-840` at pin 113b5b6,
    /// `C_game::GetCheatsBit6`): bit 6 of the cheat word, with which
    /// `C_shvestky::Tick` does nothing. The `GetCheatsBit6` spelling is an
    /// upstream working guess, disclosed here; the read itself is inline, so
    /// no outline RVA is claimed. The police tick stays with its owner
    /// (DEFERRED).
    pub fn get_cheats_bit6(&self) -> bool {
        (self.cheat_input.cheats >> 6) & 1 != 0
    }

    /// `cheat_keys` and the cheat word.
    pub fn cheat_input(&self) -> CheatKeysState {
        self.cheat_input
    }

    /// `game_done`, `mission_end` and `growing_projectors`.
    pub fn mission_end_flags(&self) -> MissionEndFlags {
        self.mission_end
    }

    // mafia-re 2a0d9f5 game/mission/game.cpp:1132, before GameDoneStart.
    pub(crate) fn begin_game_done(&mut self) {
        self.mission_end.game_done = true;
    }

    /// `diff_programs`, the game's own scripts.
    pub fn diff_programs(&self) -> &[DiffProgram] {
        &self.diff_programs
    }

    /// Ordered names for the live source programs owned by mission content.
    pub(crate) fn diff_programs_mut(&mut self) -> &mut Vec<DiffProgram> {
        &mut self.diff_programs
    }

    /// `lightness_next`.
    pub fn lightness_next(&self) -> i32 {
        self.lightness_next
    }

    /// Test staging of `lightness_next` while `LightnessTick` stays unported.
    #[cfg(test)]
    pub(crate) fn stage_lightness_next(&mut self, next: i32) {
        self.lightness_next = next;
    }

    /// The `C_game` part of `Init`'s `SoundAndLightness` span after
    /// `sound_arena.Init()`: `LightnessClear()` (GAME 0x5b5780, called at
    /// 0x5a0c5e), `lightness_next = 0` (0x5a0c69) and the POD erase of
    /// `invisible_actors` (0x5a0c6f-0x5a0c90, copy helper 0x538520).
    /// Working name, no function credit for the fragment itself.
    pub fn init_lightness_clear(&mut self, lists: &mut GameInitLists) {
        lightness_clear(&mut lists.lightness);
        lists.live_lightness.clear();
        self.lightness_next = 0;
        lists.invisible_actors.clear();
    }

    /// `next_i_show_id`, `next_sound_number`, `sounds_fading` and
    /// `sound_play_timer`.
    pub fn sound_counters(&self) -> (i32, i32, i32, SoundPlayTimer) {
        (
            self.next_i_show_id,
            self.next_sound_number,
            self.sounds_fading,
            self.sound_play_timer,
        )
    }

    pub(crate) fn allocate_sound_number(&mut self) -> i32 {
        let number = self.next_sound_number;
        self.next_sound_number = number.wrapping_add(1);
        number
    }

    pub(crate) fn begin_sound_fade(&mut self) {
        self.sounds_fading = self.sounds_fading.wrapping_add(1);
    }

    pub(crate) fn finish_sound_fade(&mut self) {
        self.sounds_fading = self.sounds_fading.wrapping_sub(1);
    }

    pub(crate) fn sound_effects_due(&mut self, elapsed_ms: u32) -> bool {
        self.sounds_fading != 0 || self.sound_play_timer.tick(elapsed_ms)
    }

    /// Test staging of the counters, timer and flags that `PhysicsClear`
    /// overwrites, independently of the real sound owners.
    #[cfg(test)]
    pub(crate) fn stage_physics_clear_state(
        &mut self,
        cheat_input: CheatKeysState,
        mission_end: MissionEndFlags,
        counters: (i32, i32, i32, SoundPlayTimer),
    ) {
        self.cheat_input = cheat_input;
        self.mission_end = mission_end;
        (
            self.next_i_show_id,
            self.next_sound_number,
            self.sounds_fading,
            self.sound_play_timer,
        ) = counters;
    }

    /// The `C_game` member stores of `Init`'s `PhysicsClear` span, GAME
    /// 0x5a0a3d-0x5a0c17 in native order (`game.cpp:299-325` at pin
    /// fe7e746), over this owner and the `Init` lists. Working name: a pure
    /// fragment of the occupied `Init` body, no function credit. Every
    /// vector clear is the POD `erase(begin, end)` (copy helpers 0x564750,
    /// 0x537130, 0x5bc900, 0x538520, 0x411b80, 0x5bc8d0 with the empty
    /// destroy 0x4d2040): nothing an entry names is released.
    pub fn init_physics_clear(&mut self, lists: &mut GameInitLists) {
        // 0x5a0a3d-0x5a0a62: strcpy(cheat_keys, "") stores one NUL; cheats=0.
        game_init_cheats_reset(&mut self.cheat_input);
        // 0x5a0a68-0x5a0a71: game_done, mission_end, growing_projectors.
        game_init_mission_end_clear(&mut self.mission_end);
        // 0x5a0a77-0x5a0a83: game_time, game_frames, init_frames.
        self.game_time.set(0);
        self.game_frames = 0;
        self.init_frames = 0;
        // 0x5a0a89: night_mission; 0x5a0a8f-0x5a0aa7: the four program
        // pointers (events untouched) and race6_state.
        self.night_mission = false;
        reset_race6_and_timeout_events(self);
        // 0x5a0aad: death_actors.
        lists.death_actors.clear();
        // 0x5a0acc-0x5a0afd: light_cache emptied (storage kept), then
        // light_cache_time = -1.
        if let Some(cache) = self.light_cache.as_mut() {
            cache.lights.clear();
            cache.header.end_token = cache.header.begin_token;
            // The header's raw +0x178 word is `light_cache_time` itself.
            cache.header.field_178 = u32::MAX;
        }
        self.light_cache_time = -1;
        // 0x5a0b07-0x5a0b4e: i_shows, i_show_fades.
        self.ishows.clear();
        self.stream_shows.clear();
        lists.i_show_fades.clear();
        // 0x5a0b57-0x5a0b6f: next_i_show_id, next_sound_number,
        // sounds_fading, then sound_play_timer.time = 0 before
        // period = 813 (the `S_timer` reset order).
        self.next_i_show_id = 0;
        self.next_sound_number = 0;
        self.sounds_fading = 0;
        self.sound_play_timer.reset(GAME_INIT_SOUND_PLAY_PERIOD);
        // 0x5a0b79-0x5a0bc0: enemy_talks, find_actors; 0x5a0bc9:
        // anim_preload = true; 0x5a0bd0-0x5a0c17: film_music_streams,
        // npc_kill_events.
        lists.enemy_talks.clear();
        lists.find_actors.clear();
        self.anim_preload = true;
        lists.film_music_streams.clear();
        lists.npc_kill_events.clear();
    }
}

/// STUB: GAME 0x5b7500 (RVA 0x1b7500, VA 0x5b7500; `game.cpp:3710-3715`,
/// `game.h:803-804`, `C_game::IsTelephoneExist`): whether the frame is one
/// of the telephones. The native body is unwritten (always false); the host
/// implements the named contract over the collected [`TelephoneEntry`]
/// list: linear scan, first match wins.
pub fn is_telephone_exist(telephones: &[TelephoneEntry], frame: FrameId) -> bool {
    telephones.iter().any(|entry| entry.frame == frame)
}

/// Explicit boundary for referenced-but-unwritten Game.exe entries: the
/// reference names the contract, but no original body is available, so the
/// host reports the entry instead of guessing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnwrittenGameEntry {
    Unsupported { entry: u32 },
}

impl core::fmt::Display for UnwrittenGameEntry {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            UnwrittenGameEntry::Unsupported { entry } => {
                write!(f, "unwritten Game.exe entry {entry:#x}")
            }
        }
    }
}

impl std::error::Error for UnwrittenGameEntry {}

/// Native `C_pumper::ScriptCanPump` entry (GAME RVA 0x81840, VA 0x481840).
pub const SCRIPT_CAN_PUMP_ENTRY: u32 = 0x481840;

/// `ACTOR_PUMPER` (mafia-re c894500 `game/actors/C_actor.h:44`).
pub const ACTOR_TYPE_PUMPER: u32 = 0x19;
/// `PUMPER_STATE_PANIC` (mafia-re c894500 `game/actors/C_pumper.h:40`).
pub const PUMPER_STATE_PANIC: i32 = 0x11;

/// Mission actor view read by `C_pumper::ScriptCanPump` (`C_pumper.cpp:1474-1483`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScriptPumperActor {
    pub actor_type: u32,
    pub pumper_id: u32,
    pub pumper_state: i32,
}

impl ScriptPumperActor {
    /// Mirrors `C_pumper::IsInPanic` (`C_pumper.cpp:1468-1471`): true iff
    /// `state == PUMPER_STATE_PANIC (0x11)`.
    pub fn is_in_panic(&self) -> bool {
        self.pumper_state == PUMPER_STATE_PANIC
    }
}

/// FUNCTION: GAME RVA 0x81840, VA 0x481840 (`game/actors/C_pumper.cpp:1473-1483`
/// at mafia-re pin c894500, `C_pumper::ScriptCanPump`): scans the mission actor
/// list forward for the first `ACTOR_PUMPER` (`0x19`) whose `id` matches;
/// returns `0` when the attendant is in `PUMPER_STATE_PANIC` (`0x11`), `1` when
/// it can pump, or `-1` when no matching pumper exists.
pub fn script_can_pump(actors: &[ScriptPumperActor], id: u32) -> i32 {
    for actor in actors {
        if actor.actor_type == ACTOR_TYPE_PUMPER && actor.pumper_id == id {
            return if actor.is_in_panic() { 0 } else { 1 };
        }
    }
    -1
}

/// Native `C_traffic_car::SebraliMiKaaaruSvine` entry (GAME RVA 0xba300, VA 0x4ba300).
pub const SEBRALI_MI_KAARU_SVINE_ENTRY: u32 = 0x4ba300;

/// Backend callbacks for [`sebrali_mi_kaaaru_svine`] (`C_trf_c.cpp:3804-3862`).
pub trait TrafficCarTakeoverBackend {
    fn car_get_tank_size(&self, car: ActorId) -> f32;
    fn car_set_fuel(&mut self, car: ActorId, fuel: f32);
    fn car_get_actual_level(&self, car: ActorId) -> i32;
    fn car_set_actual_level(&mut self, car: ActorId, level: i32);
    fn rnd_unit(&mut self) -> f32;
    fn alloc_car(&mut self) -> Option<ActorId>;
    fn create_model_frame(&mut self) -> Option<FrameId>;
    fn model_cache_open(&mut self, model: FrameId, file_name: &str) -> bool;
    fn model_set_name(&mut self, model: FrameId, name: &str);
    fn model_link_to_primary_sector(&mut self, model: FrameId);
    fn model_set_pos(&mut self, model: FrameId, pos: [f32; 3]);
    fn model_set_rot(&mut self, model: FrameId, rot: [f32; 4]);
    fn car_init(&mut self, copy: ActorId, model: FrameId) -> bool;
    fn car_init_from_source(&mut self, copy: ActorId, source_car: ActorId);
    fn add_temporary_actor(&mut self, actor: ActorId);
    fn car_set_temporary(&mut self, car: ActorId, temporary: bool);
    fn car_set_velocity(&mut self, car: ActorId, velocity: [f32; 3]);
    fn car_set_angular_velocity(&mut self, car: ActorId, angular_velocity: [f32; 3]);
    fn car_set_reset_at_rest(&mut self, car: ActorId, reset: bool);
    fn car_set_engine_on(&mut self, car: ActorId, on: bool, immediate: bool);
    fn car_set_main_lights(&mut self, car: ActorId, on: bool);
    fn frame_set_on(&mut self, frame: FrameId, on: bool);
    fn car_set_enter_protect(&mut self, car: ActorId, protect: bool);
    fn model_release(&mut self, model: FrameId);
    fn car_release(&mut self, car: ActorId);
}

/// FUNCTION: GAME RVA 0xba300, VA 0x4ba300 (`game/vehicles/C_trf_c.cpp:3803-3862`
/// at mafia-re pin c894500, `C_traffic_car::SebraliMiKaaaruSvine`): hands a
/// traffic car over to a human getting into it. Scans `v_elems` from the back
/// for `car`: if `swapped`, randomizes fuel (`tank * (rnd() * 0.8) + 0.02`),
/// re-applies `actual_level`, and returns `Some(car)`. Otherwise allocates a
/// temporary `C_car` copy with a fresh `"%s0%d.i3d"` model named
/// `"Corle auto<cores_count++>"` at the element's world pose, copies velocity,
/// angular velocity and engine state, marks `taken_over`, turns off the old
/// traffic car's lights/frame with `EnterProtect(true)`, randomizes the copy's
/// fuel, and returns `Some(copy)` (or `None` on model/init failure after
/// releasing partial allocations). Returns `Some(car)` when `car` is not in
/// `v_elems`.
pub fn sebrali_mi_kaaaru_svine(
    globals: &mut TrafficCarGlobals,
    car: ActorId,
    backend: &mut impl TrafficCarTakeoverBackend,
) -> Option<ActorId> {
    for index in (0..globals.v_elems.len()).rev() {
        if globals.v_elems[index].car != car {
            continue;
        }
        if globals.v_elems[index].swapped {
            let tank = backend.car_get_tank_size(car);
            let fuel = tank * (backend.rnd_unit() * 0.8) + 0.02;
            backend.car_set_fuel(car, fuel);
            let level = backend.car_get_actual_level(car);
            backend.car_set_actual_level(car, level);
            return Some(car);
        }
        if let Some(copy) = backend.alloc_car() {
            if let Some(model) = backend.create_model_frame() {
                let file_name = format!(
                    "{}0{}.i3d",
                    globals.v_elems[index].model_name, globals.v_elems[index].color
                );
                if backend.model_cache_open(model, &file_name) {
                    let model_name = format!("Corle auto{}", globals.cores_count);
                    globals.cores_count = globals.cores_count.wrapping_add(1);
                    backend.model_set_name(model, &model_name);
                    backend.model_link_to_primary_sector(model);
                    backend.model_set_pos(model, globals.v_elems[index].world_pos);
                    backend.model_set_rot(model, globals.v_elems[index].world_rot);
                    if backend.car_init(copy, model) {
                        let source_car = globals.v_elems[index].car;
                        let velocity = globals.v_elems[index].velocity;
                        let angular_velocity = globals.v_elems[index].angular_velocity;
                        let engine_on = globals.v_elems[index].engine_on;
                        let elem_frame = globals.v_elems[index].frame;
                        backend.car_init_from_source(copy, source_car);
                        backend.add_temporary_actor(copy);
                        backend.car_set_temporary(copy, true);
                        backend.car_set_velocity(copy, velocity);
                        backend.car_set_angular_velocity(copy, angular_velocity);
                        backend.car_set_reset_at_rest(copy, false);
                        backend.car_set_engine_on(copy, engine_on, true);
                        globals.v_elems[index].taken_over = true;
                        backend.car_set_main_lights(source_car, false);
                        if let Some(frame) = elem_frame {
                            backend.frame_set_on(frame, false);
                        }
                        backend.car_set_enter_protect(source_car, true);
                        backend.model_release(model);
                        let tank = backend.car_get_tank_size(copy);
                        let fuel = tank * (backend.rnd_unit() * 0.8) + 0.02;
                        backend.car_set_fuel(copy, fuel);
                        return Some(copy);
                    }
                }
                backend.model_release(model);
                backend.car_release(copy);
                return None;
            }
            backend.car_release(copy);
            return None;
        }
    }
    Some(car)
}

/// Marker for one road block (`C_game::S_RoadBlock`, `game.h:118-124`).
/// Only the stored `node` (roads' nearest node, `0xffff` for none) and the
/// `active` flag participate here; the `unknown_4` words stay with the roads
/// owner.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RoadBlockEntry {
    pub node: u16,
    pub active: bool,
}

/// FUNCTION: GAME RVA 0x1b69d0, VA 0x5b69d0 (`game.cpp:3595-3602`,
/// `C_game::LoadRoadBlocks`): reset half. Empties the list; the sector
/// enumeration (`EnumFrames` with `"ROADBLOCK*"`) stays with the scene owner.
/// Verified: Game.exe SHA256 `0839...ab27` `.text` entry bytes read the
/// `road_blocks` vector at `game.h:340`.
pub fn load_road_blocks_reset(blocks: &mut Vec<RoadBlockEntry>) {
    blocks.clear();
}

/// FUNCTION: GAME RVA 0x1b6a50, VA 0x5b6a50 (`game.cpp:3605-3614`,
/// `C_game::S_hlp::cbRoadBlock`): admission half. A block is kept only where
/// the roads owner found a node (`node != 0xffff`); the kept entry starts
/// inactive (`active = false`, raised later by the police owner). The
/// `GetNearNode` world-position lookup stays with the roads owner, so the
/// caller passes its result in. Returns whether an entry was pushed.
/// Verified: `.text` entry with the vector push-if-valid shape.
pub fn collect_road_block(node: u16, out: &mut Vec<RoadBlockEntry>) -> bool {
    if node == 0xffff {
        return false;
    }
    out.push(RoadBlockEntry {
        node,
        active: false,
    });
    true
}

/// FUNCTION: GAME RVA 0x1b6b10, VA 0x5b6b10 (`game.cpp:3617-3625`,
/// `C_game::LoadTaxiPoints`): reset half. Empties the list; the sector
/// enumeration (`EnumFrames` with `"taxi_point*"`) stays with the scene
/// owner. Verified: `.text` entry reads the `taxi_points` vector cap at
/// `game.h:346`.
pub fn load_taxi_points_reset(points: &mut Vec<FrameId>) {
    points.clear();
}

/// FUNCTION: GAME RVA 0x1b90b0, VA 0x5b90b0 (`game.cpp:3850-3855`,
/// `C_game::LoadScreamAreas`): reset half. Empties the list; the sector
/// enumeration runs through the already ported [`cb_scream_area`].
/// Verified: `.text` entry reads the `scream_areas` vector cap at
/// `game.h:505`.
pub fn load_scream_areas_reset(areas: &mut Vec<ScreamAreaEntry>) {
    areas.clear();
}

/// Traffic-sign model sets collected by `CreateSignalMarkIDX`
/// (`game.cpp:3736-3769`): `dopravni1B.I3D` through `dopravni8B.I3D`,
/// matched case-insensitively like the original `_stricmp` chain.
const SIGNAL_MARK_MODELS: [&str; 8] = [
    "dopravni1B.I3D",
    "dopravni2B.I3D",
    "dopravni3B.I3D",
    "dopravni4B.I3D",
    "dopravni5B.I3D",
    "dopravni6B.I3D",
    "dopravni7B.I3D",
    "dopravni8B.I3D",
];

/// Fragment of GAME RVA 0x1b7860 (no own entry; part of
/// `C_game::CreateSignalMarkIDX`): whether a base-cache model-set name is
/// one of the eight traffic-sign sets.
pub fn signal_mark_model_matches(name: &str) -> bool {
    SIGNAL_MARK_MODELS
        .iter()
        .any(|candidate| candidate.eq_ignore_ascii_case(name))
}

/// FUNCTION: GAME RVA 0x1b7860, VA 0x5b7860 (`game.cpp:3736-3769`,
/// `C_game::CreateSignalMarkIDX`): pure collection half. Scans the model-set
/// names from the back and pushes the index of every traffic-sign set, so
/// the result runs from the highest index down, as in the original.
/// The base-cache owner stays with the caller, which passes the names in.
/// Verified: `.text` entry reads the `signal_mark_idx` vector cap at
/// `game.h:345`.
pub fn collect_signal_mark_indices(model_sets: &[impl AsRef<str>]) -> Vec<u16> {
    let mut indices = Vec::new();
    for (index, name) in model_sets.iter().enumerate().rev() {
        if signal_mark_model_matches(name.as_ref()) {
            indices.push(index as u16);
        }
    }
    indices
}

/// Marker for one hydrant water entry (`C_game::S_hydrant`,
/// `game.h:152-160`). Only the compared `particle`, the released `frame`
/// (`None` is the native NULL) and the stored order participate here; the
/// `blocked`/`pos` tick reads stay with the tick owner.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HydrantEntry {
    pub particle: i32,
    pub frame: Option<FrameId>,
}

/// Native effects/frame sink for [`del_all_hydrants`]: destroying the
/// particle (`act_mission->GetEffects()->DestroyParticle`), then the
/// `SetOn(false)` + `Release` pair for a present frame. A backend refuses,
/// with an explicit error, an effect whose owner it does not hold.
pub trait HydrantBackend {
    type Error;
    fn destroy_particle(&mut self, particle: i32) -> Result<(), Self::Error>;
    fn release_frame(&mut self, frame: FrameId) -> Result<(), Self::Error>;
}

/// FUNCTION: GAME RVA 0x1b9ef0, VA 0x5b9ef0 (mafia-re c894500
/// game/mission/game.cpp:7070-7082, `C_game::DelAllHydrants`). Destroys every
/// hydrant particle from the back, releases every present frame through the
/// backend, then empties the list. Verified: `.text` entry reads the
/// `hydrants` vector (`C_game` +0x2c4). A refused effect stops the walk:
/// the entries below and the refused one stay listed, the completed ones
/// above it are dropped. The refused entry keeps no mark of an effect
/// already applied to it (its particle destroyed before a refused frame
/// release), so a second walk would repeat it; the caller must not replay
/// it (the session refuses a second `HydrantsAndWheels`).
pub fn del_all_hydrants<B: HydrantBackend>(
    hydrants: &mut Vec<HydrantEntry>,
    backend: &mut B,
) -> Result<(), B::Error> {
    for index in (0..hydrants.len()).rev() {
        let entry = hydrants[index];
        let effects = backend.destroy_particle(entry.particle).and_then(|()| {
            entry
                .frame
                .map_or(Ok(()), |frame| backend.release_frame(frame))
        });
        if let Err(error) = effects {
            hydrants.truncate(index + 1);
            return Err(error);
        }
    }
    hydrants.clear();
    Ok(())
}

/// Actor type constants from `game/actors/C_actor.h:19-46`.
pub const ACTOR_TYPE_PLAYER: u32 = 2;
pub const ACTOR_TYPE_UNKNOWN_B: u32 = 0xb;
pub const ACTOR_TYPE_ENTITY: u32 = 0x1b;
/// `ACTSTATE_NONE` (`game/actors/C_actor.h:68`).
pub const ACTOR_STATE_NONE: i32 = 2;
/// `HIT_EXPLOSION` (`game/actors/C_actor.h:78`).
pub const HIT_EXPLOSION: i32 = 2;
/// `OPTION_LOW` / `OPTION_MEDIUM` / `OPTION_HIGH` (`common/settings.h:21-25`).
pub const OPTION_LOW: i32 = 0;
pub const OPTION_MEDIUM: i32 = 1;
pub const OPTION_HIGH: i32 = 2;
/// `NUM_DELAYED_SOUNDS` (`game/mission/game.h:553`).
pub const NUM_DELAYED_SOUNDS: usize = 3;
/// `COLF2_SHOT_PASS_HALF` / `COLF2_SHOT_PASS` (`game/collision/g_colls.h:45-46`).
pub const COLF2_SHOT_PASS_HALF: u32 = 0x200000;
pub const COLF2_SHOT_PASS: u32 = 0x400000;
/// `COLLHF_*` collision header flags (`game/collision/g_colls.h:137-146`).
pub const COLLHF_DISABLED: u32 = 0x20;
pub const COLLHF_DYNAMIC: u32 = 0x40;
pub const COLLHF_NONFACE: u32 = 0x80;
pub const COLLHF_CONTROL_SIGNAL: u32 = 0x20000;
/// `MAT_GLASS` / `MAT_CRASH` (`game/g_material.h:16,19`).
pub const MAT_GLASS: u8 = 24;
pub const MAT_CRASH: u8 = 41;
/// `PARTICLE_EXPLOSION` / `PARTICLE_EXPLOSION_BIG` (`game/mission/game.h:118-119`).
pub const PARTICLE_EXPLOSION: i32 = 7;
pub const PARTICLE_EXPLOSION_BIG: i32 = 0x14;
/// `I3D_FRAME_TYPE` values (`ls3df/I3D/I3d_common.h:66-86`).
pub const FRAME_TYPE_VISUAL: i32 = 1;
pub const FRAME_TYPE_LIGHT: i32 = 2;
pub const FRAME_TYPE_SOUND: i32 = 4;
pub const FRAME_TYPE_SECTOR: i32 = 5;
pub const FRAME_TYPE_DUMMY: i32 = 6;
pub const FRAME_TYPE_MODEL: i32 = 9;
pub const FRAME_TYPE_JOINT: i32 = 10;

/// Minimal human state observed by [`is_valid_taxi_passenger`] (`game.cpp:6223-6230`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TaxiHumanView {
    pub dead: bool,
    pub car: Option<ActorId>,
}

/// FUNCTION: GAME RVA 0x1b6d10, VA 0x5b6d10 (`game.cpp:6222-6230`,
/// `C_game::IsValidTaxiPassenger`).
/// Returns `true` iff `taxi_passenger` is present, alive, and seated in a car,
/// `player` is present, and either the player is not in a car or is in the
/// same car as the taxi passenger.
pub fn is_valid_taxi_passenger(
    taxi_passenger: Option<TaxiHumanView>,
    player: Option<TaxiHumanView>,
) -> bool {
    let (Some(passenger), Some(player)) = (taxi_passenger, player) else {
        return false;
    };
    if passenger.dead || passenger.car.is_none() {
        return false;
    }
    if let Some(player_car) = player.car {
        if Some(player_car) != passenger.car {
            return false;
        }
    }
    true
}

/// Native `C_game::AddHumanTalk` entry (GAME RVA 0x1b7560, VA 0x5b7560).
pub const ADD_HUMAN_TALK_ENTRY: u32 = 0x5b7560;

/// FUNCTION: GAME RVA 0x1b7560, VA 0x5b7560 (`game.cpp:6352-6359`,
/// `C_game::AddHumanTalk`).
/// Appends a `(human, channel)` entry to `enemy_talks`.
pub fn add_human_talk(enemy_talks: &mut Vec<EnemyTalk>, human: ActorId, channel: i32) {
    enemy_talks.push(EnemyTalk {
        human,
        chanel: channel,
    });
}

/// Native `C_game::DelHumanTalk` entry (GAME RVA 0x1b7730, VA 0x5b7730).
pub const DEL_HUMAN_TALK_ENTRY: u32 = 0x5b7730;

/// FUNCTION: GAME RVA 0x1b7730, VA 0x5b7730 (`game.cpp:6363-6376`,
/// `C_game::DelHumanTalk`).
/// Swap-removes entries matching `channel` (`_human` is ignored, matching
/// native) while preserving the native `for (uint i = 0; i < size(); i++)`
/// plus `else i++` stepping quirk. Returns the count of removed entries.
pub fn del_human_talk(enemy_talks: &mut Vec<EnemyTalk>, _human: ActorId, channel: i32) -> usize {
    let mut removed = 0;
    let mut i = 0;
    while i < enemy_talks.len() {
        if enemy_talks[i].chanel == channel {
            enemy_talks.swap_remove(i);
            removed += 1;
        } else {
            i += 1;
        }
        i += 1;
    }
    removed
}

/// Dubbing stop sink for [`death_human_talk`] (`game.cpp:6381-6394`).
pub trait HumanTalkStopBackend {
    fn dabing_stop(&mut self, channel: i32);
}

/// Native `C_game::DeathHumanTalk` entry (GAME RVA 0x1b77c0, VA 0x5b77c0).
pub const DEATH_HUMAN_TALK_ENTRY: u32 = 0x5b77c0;

/// FUNCTION: GAME RVA 0x1b77c0, VA 0x5b77c0 (`game.cpp:6380-6394`,
/// `C_game::DeathHumanTalk`).
/// Stops dubbing (`DabingStop`) and swap-removes matching entries for `human`,
/// preserving the native `for (uint i = 0; i < size(); i++)` plus `else i++`
/// stepping quirk. Returns the number of stopped/removed talks.
pub fn death_human_talk(
    enemy_talks: &mut Vec<EnemyTalk>,
    human: ActorId,
    backend: &mut impl HumanTalkStopBackend,
) -> usize {
    let mut stopped = 0;
    let mut i = 0;
    while i < enemy_talks.len() {
        if enemy_talks[i].human == human {
            let channel = enemy_talks[i].chanel;
            backend.dabing_stop(channel);
            enemy_talks.swap_remove(i);
            stopped += 1;
        } else {
            i += 1;
        }
        i += 1;
    }
    stopped
}

/// Native `C_game::DeathActorAdd` entry (GAME RVA 0x1b4560, VA 0x5b4560).
pub const DEATH_ACTOR_ADD_ENTRY: u32 = 0x5b4560;

/// FUNCTION: GAME RVA 0x1b4560, VA 0x5b4560 (`game.cpp:5480-5488`,
/// `C_game::DeathActorAdd`).
/// Appends `actor` to `death_actors` unless already present (reverse scan).
/// Returns `true` when appended, `false` when deduplicated.
pub fn death_actor_add(death_actors: &mut Vec<ActorId>, actor: ActorId) -> bool {
    for &existing in death_actors.iter().rev() {
        if existing == actor {
            return false;
        }
    }
    death_actors.push(actor);
    true
}

/// Actor death-dispatch sink for [`death_actor_process`] (`game.cpp:5493-5506`).
pub trait DeathActorProcessBackend {
    fn actor_type(&self, actor: ActorId) -> u32;
    fn intern_force_death(&mut self, actor: ActorId);
}

/// Native `C_game::DeathActorProcess` entry (GAME RVA 0x1b4720, VA 0x5b4720).
pub const DEATH_ACTOR_PROCESS_ENTRY: u32 = 0x5b4720;

/// FUNCTION: GAME RVA 0x1b4720, VA 0x5b4720 (`game.cpp:5492-5506`,
/// `C_game::DeathActorProcess`).
/// Reverse-walks `death_actors`, calls `_intern_ForceDeath` on every
/// `ACTOR_PLAYER` or `ACTOR_ENTITY`, and clears `death_actors`. Returns the
/// count of forced deaths.
pub fn death_actor_process(
    death_actors: &mut Vec<ActorId>,
    backend: &mut impl DeathActorProcessBackend,
) -> usize {
    let mut killed = 0;
    for &actor in death_actors.iter().rev() {
        let actor_type = backend.actor_type(actor);
        if actor_type == ACTOR_TYPE_PLAYER || actor_type == ACTOR_TYPE_ENTITY {
            backend.intern_force_death(actor);
            killed += 1;
        }
    }
    death_actors.clear();
    killed
}

/// Global-actor entry pairing an actor handle with its `C_actor::number` GUID.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ActorGuidEntry {
    pub actor: ActorId,
    pub number: u32,
}

/// FUNCTION: GAME RVA 0x1b4790, VA 0x5b4790 (`game.cpp:5509-5516`,
/// `C_game::GetActorFromGUID`).
/// Reverse-scans `global_actors` and returns the last actor whose `number`
/// equals `id`, or `None` when absent.
pub fn get_actor_from_guid(global_actors: &[ActorGuidEntry], id: u32) -> Option<ActorId> {
    for entry in global_actors.iter().rev() {
        if entry.number == id {
            return Some(entry.actor);
        }
    }
    None
}

/// Native `C_game::InternTempActAdd` entry (GAME RVA 0x1a7b70, VA 0x5a7b70).
pub const INTERN_TEMP_ACT_ADD_ENTRY: u32 = 0x5a7b70;

/// FUNCTION: GAME RVA 0x1a7b70, VA 0x5a7b70 (`game.cpp:2479-2492`,
/// `C_game::InternTempActAdd`).
/// Deduplicates `actor` against `temporary_actors` (reverse scan), appends it
/// to `active_actors` when `act_state == ACTOR_STATE_ACTIVE` or
/// `inactive_actors` when `act_state == ACTOR_STATE_INACTIVE`, then appends it
/// to `temporary_actors` without calling `GameInit`. Returns `true` if added.
pub fn intern_temp_act_add(
    temporary_actors: &mut Vec<ActorId>,
    active_actors: &mut Vec<ActorId>,
    inactive_actors: &mut Vec<ActorId>,
    actor: ActorId,
    act_state: i32,
) -> bool {
    for &existing in temporary_actors.iter().rev() {
        if existing == actor {
            return false;
        }
    }
    if act_state == ACTOR_STATE_ACTIVE {
        active_actors.push(actor);
    } else if act_state == ACTOR_STATE_INACTIVE {
        inactive_actors.push(actor);
    }
    temporary_actors.push(actor);
    true
}

/// Inline-constructed `C_game` flag words (FUNCTION: GAME RVA 0x1472f0, VA
/// 0x5472f0; `game.h:558-569`). The initializer list runs in member order:
/// `initialized` false, the four `unknown_2eb*` words zero and the trailing
/// `unknown_2ec4` switch false. Scene, sound, actor and menu owners stay
/// deferred; only these scalar words are staged here.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct GameCtorState {
    initialized: bool,
    unknown_2eb0: u32,
    unknown_2eb8: u32,
    unknown_2ebc: u32,
    unknown_2ec0: u32,
    unknown_2ec4: bool,
}

impl GameCtorState {
    /// Mirrors the native `C_game()` initializer list.
    pub fn new() -> Self {
        Self {
            initialized: false,
            unknown_2eb0: 0,
            unknown_2eb8: 0,
            unknown_2ebc: 0,
            unknown_2ec0: 0,
            unknown_2ec4: false,
        }
    }

    /// Reads the `initialized` word the ctor clears.
    pub fn initialized(&self) -> bool {
        self.initialized
    }

    /// Reads the staged `unknown_2eb0` word.
    pub fn unknown_2eb0(&self) -> u32 {
        self.unknown_2eb0
    }

    /// Reads the staged `unknown_2eb8` word.
    pub fn unknown_2eb8(&self) -> u32 {
        self.unknown_2eb8
    }

    /// Reads the staged `unknown_2ebc` word.
    pub fn unknown_2ebc(&self) -> u32 {
        self.unknown_2ebc
    }

    /// Reads the staged `unknown_2ec0` word.
    pub fn unknown_2ec0(&self) -> u32 {
        self.unknown_2ec0
    }

    /// Reads the trailing `unknown_2ec4` switch the ctor clears.
    pub fn unknown_2ec4(&self) -> bool {
        self.unknown_2ec4
    }
}

/// Backend for [`add_temporary_actor`] (`game.cpp:2451-2464`).
pub trait AddTemporaryActorBackend {
    fn game_init(&mut self, actor: ActorId);
    fn get_act_state(&self, actor: ActorId) -> i32;
}

/// Native `C_game::AddTemporaryActor` entry (GAME RVA 0x1a77c0, VA 0x5a77c0).
pub const ADD_TEMPORARY_ACTOR_ENTRY: u32 = 0x5a77c0;

/// FUNCTION: GAME RVA 0x1a77c0, VA 0x5a77c0 (`game.cpp:2450-2464`,
/// `C_game::AddTemporaryActor`).
/// Deduplicates `actor` against `temporary_actors` (reverse scan), calls
/// `GameInit()`, appends `actor` to `active_actors` or `inactive_actors`
/// according to its resulting `GetActState()`, and pushes `actor` to
/// `temporary_actors`. Returns `true` if added.
pub fn add_temporary_actor(
    temporary_actors: &mut Vec<ActorId>,
    active_actors: &mut Vec<ActorId>,
    inactive_actors: &mut Vec<ActorId>,
    actor: ActorId,
    backend: &mut impl AddTemporaryActorBackend,
) -> bool {
    for &existing in temporary_actors.iter().rev() {
        if existing == actor {
            return false;
        }
    }
    backend.game_init(actor);
    let act_state = backend.get_act_state(actor);
    if act_state == ACTOR_STATE_ACTIVE {
        active_actors.push(actor);
    } else if act_state == ACTOR_STATE_INACTIVE {
        inactive_actors.push(actor);
    }
    temporary_actors.push(actor);
    true
}

/// Backend for [`remove_temporary_actor_private`] (`game.cpp:2535-2553`).
pub trait RemoveTemporaryActorBackend {
    fn invalidate_actor(&mut self, actor: ActorId, keep_regs: bool);
    fn game_done(&mut self, actor: ActorId);
    fn release(&mut self, actor: ActorId);
}

/// Native `C_game::_RemoveTemporaryActor` entry (GAME RVA 0x1a7ec0, VA 0x5a7ec0).
pub const REMOVE_TEMPORARY_ACTOR_PRIVATE_ENTRY: u32 = 0x5a7ec0;

/// FUNCTION: GAME RVA 0x1a7ec0, VA 0x5a7ec0 (`game.cpp:2534-2553`,
/// `C_game::_RemoveTemporaryActor`).
/// Reverse-scans `temporary_actors` for `actor`; if present, swap-removes it,
/// then invokes `InvalidateActor(act, false)`, `GameDone()`, and `Release()`
/// in exact native order. Returns `true` if removed.
pub fn remove_temporary_actor_private(
    temporary_actors: &mut Vec<ActorId>,
    actor: ActorId,
    backend: &mut impl RemoveTemporaryActorBackend,
) -> bool {
    let mut found_index = None;
    for index in (0..temporary_actors.len()).rev() {
        if temporary_actors[index] == actor {
            found_index = Some(index);
            break;
        }
    }
    let Some(index) = found_index else {
        return false;
    };
    temporary_actors.swap_remove(index);
    backend.invalidate_actor(actor, false);
    backend.game_done(actor);
    backend.release(actor);
    true
}

/// One `C_game::S_delayed_sound` slot (`game.h:397-401`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct DelayedSoundSlot {
    pub sound: Option<FrameId>,
    pub time: i32,
}

/// Static-line collision hit returned to [`new_shoot`] (`game.cpp:2814-2848`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StaticLineHit {
    pub coll: u32,
    pub hit_pos: [f32; 3],
    pub hit_normal: [f32; 3],
    pub material: u8,
    pub flags: u32,
    pub frame: Option<FrameId>,
}

/// One `S_shoot` entry appended by [`new_shoot`] (`game.h:93-108`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShootRecord {
    pub pos: [f32; 3],
    pub dir: [f32; 3],
    pub range: f32,
    pub curr_pos: [f32; 3],
    pub power: f32,
    pub actor: Option<ActorId>,
    pub frame: Option<FrameId>,
    pub coll: Option<u32>,
    pub hit_pos: [f32; 3],
    pub hit_normal: [f32; 3],
    pub hit: bool,
    pub sound: i32,
    pub material: u8,
}

/// Input parameters for [`new_shoot`] (`game.cpp:2757-2758`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NewShootParams {
    pub actor: Option<ActorId>,
    pub pos: [f32; 3],
    pub dir: [f32; 3],
    pub power: f32,
    pub particle: i32,
    pub frame: Option<FrameId>,
    pub count: i32,
}

/// Backend callbacks for [`new_shoot`] (`game.cpp:2757-2861`).
pub trait NewShootBackend {
    fn game_sounds_option(&self) -> i32;
    fn particles_option(&self) -> i32;
    fn camera_world_pos(&self) -> [f32; 3];
    fn sound_is_playing(&self, sound: FrameId, flag: bool) -> bool;
    fn sound_set_pos(&mut self, sound: FrameId, pos: [f32; 3]);
    fn sound_update(&mut self, sound: FrameId);
    fn sound_link_to_null(&mut self, sound: FrameId);
    fn scene_set_frame_sector(&mut self, frame: FrameId);
    fn rnd_unit(&mut self) -> f32;
    fn test_line_h_static(
        &mut self,
        pos: [f32; 3],
        dir: [f32; 3],
        flags: u32,
    ) -> Option<StaticLineHit>;
    fn material_shot_sound(&self, material: u8) -> i32;
    fn create_particle(
        &mut self,
        particle: i32,
        pos: [f32; 3],
        dir: [f32; 3],
        flags: u32,
        frame: Option<FrameId>,
    );
    fn sound_arena_emit(
        &mut self,
        pos: [f32; 3],
        radius: f32,
        volume: f32,
        kind: i32,
        actor: Option<ActorId>,
    );
    fn traffic_new_panic(&mut self, pos: [f32; 3]);
}

/// Native `C_game::NewShoot` entry (GAME RVA 0x1a84a0, VA 0x5a84a0).
pub const NEW_SHOOT_ENTRY: u32 = 0x5a84a0;

/// FUNCTION: GAME RVA 0x1a84a0, VA 0x5a84a0 (`game.cpp:2756-2861`,
/// `C_game::NewShoot`).
/// Schedules camera-whiz delayed sounds when `game_sounds >= OPTION_HIGH` and
/// the shot passes within 10 m of the camera beyond 12 m along `n`; casts one
/// shot (or `count` scattered shotgun pellets of `power / count` each when
/// `count > 1`) against static level collision; emits muzzle particle (when
/// `particle > 0 && particles >= OPTION_MEDIUM`), sound-arena alert, and
/// pedestrian panic. Returns `true`.
pub fn new_shoot(
    shoots: &mut Vec<ShootRecord>,
    delayed_sounds: &mut [DelayedSoundSlot; NUM_DELAYED_SOUNDS],
    params: NewShootParams,
    backend: &mut impl NewShootBackend,
) -> bool {
    let dir = params.dir;
    let range = dot_vec3(dir, dir).sqrt();
    let mut s = ShootRecord {
        pos: params.pos,
        dir: [0.0; 3],
        range,
        curr_pos: params.pos,
        power: params.power,
        actor: params.actor,
        frame: None,
        coll: None,
        hit_pos: [0.0; 3],
        hit_normal: [0.0; 3],
        hit: false,
        sound: -1,
        material: 0,
    };
    let mut n = dir;
    normalize_vec3_mrg(&mut n);

    if backend.game_sounds_option() >= OPTION_HIGH {
        let cam = backend.camera_world_pos();
        // S_vector::DistanceToPlane(pos, n) = cam.Dot(n) - pos.Dot(n).
        let t = dot_vec3(cam, n) - dot_vec3(params.pos, n);
        if t > 12.0f32 {
            let p = [
                params.pos[0] + n[0] * t,
                params.pos[1] + n[1] * t,
                params.pos[2] + n[2] * t,
            ];
            let delta = sub_vec3(p, cam);
            if dot_vec3(delta, delta) < 100.0f32 {
                for slot in delayed_sounds.iter_mut().rev() {
                    if let Some(snd) = slot.sound {
                        if slot.time < 0 && !backend.sound_is_playing(snd, false) {
                            slot.time = (t * 3.3333f32) as i32;
                            backend.sound_set_pos(snd, p);
                            backend.sound_update(snd);
                            backend.sound_link_to_null(snd);
                            backend.scene_set_frame_sector(snd);
                        }
                    }
                }
            }
        }
    }

    let test_flags = COLF2_SHOT_PASS_HALF | COLF2_SHOT_PASS;
    if params.count > 1 {
        s.power /= params.count as f32;
        let up_seed = [n[2], n[1], -n[0]];
        let side_unit = cross_vec(n, up_seed);
        let up_unit = cross_vec(side_unit, n);
        let len = dot_vec3(dir, dir).sqrt();
        let d = [n[0] * len, n[1] * len, n[2] * len];
        let scatter = len * 0.05f32;
        let side = [
            side_unit[0] * scatter,
            side_unit[1] * scatter,
            side_unit[2] * scatter,
        ];
        let up = [
            up_unit[0] * scatter,
            up_unit[1] * scatter,
            up_unit[2] * scatter,
        ];
        for _ in 0..params.count {
            let r_side = backend.rnd_unit() * 2.0f32 - 1.0f32;
            let r_up = backend.rnd_unit() * 2.0f32 - 1.0f32;
            let ray_dir = [
                d[0] + side[0] * r_side + up[0] * r_up,
                d[1] + side[1] * r_side + up[1] * r_up,
                d[2] + side[2] * r_side + up[2] * r_up,
            ];
            if let Some(hit) = backend.test_line_h_static(params.pos, ray_dir, test_flags) {
                s.coll = Some(hit.coll);
                s.hit_pos = hit.hit_pos;
                s.hit_normal = hit.hit_normal;
                s.hit = true;
                s.sound = backend.material_shot_sound(hit.material);
                s.material = hit.material;
                s.dir = sub_vec3(hit.hit_pos, params.pos);
                if (hit.material == MAT_GLASS || hit.material == MAT_CRASH)
                    && (hit.flags & (COLLHF_DYNAMIC | COLLHF_NONFACE)) != 0
                {
                    s.frame = hit.frame;
                }
            } else {
                s.coll = None;
                s.hit = false;
                s.dir = ray_dir;
            }
            shoots.push(s);
        }
    } else {
        if let Some(hit) = backend.test_line_h_static(params.pos, dir, test_flags) {
            s.coll = Some(hit.coll);
            s.hit_pos = hit.hit_pos;
            s.hit_normal = hit.hit_normal;
            s.hit = true;
            s.sound = backend.material_shot_sound(hit.material);
            s.material = hit.material;
            s.dir = sub_vec3(hit.hit_pos, params.pos);
            if (hit.material == MAT_GLASS || hit.material == MAT_CRASH)
                && (hit.flags & (COLLHF_DYNAMIC | COLLHF_NONFACE)) != 0
            {
                s.frame = hit.frame;
            }
        } else {
            s.coll = None;
            s.hit = false;
            s.dir = dir;
        }
        shoots.push(s);
    }

    if params.particle > 0 && backend.particles_option() >= OPTION_MEDIUM {
        backend.create_particle(
            params.particle,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            0,
            params.frame,
        );
    }
    backend.sound_arena_emit(params.pos, 50.0f32, 1.0f32, 2, params.actor);
    backend.traffic_new_panic(params.pos);
    true
}

/// Child frame view tested by `_explosion` line-of-sight (`game.cpp:3276-3286`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExplosionChildView {
    pub frame_type: i32,
    pub world_pos: [f32; 3],
}

/// Input parameters for [`new_explosion`] (`game.cpp:3167-3168`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NewExplosionParams<A = ActorId> {
    pub actor: Option<A>,
    pub pos: [f32; 3],
    pub range: f32,
    pub power: f32,
    pub damage: bool,
    pub big: bool,
    pub smoke: bool,
    pub sound: i32,
}

/// Hit payload delivered to an actor by [`new_explosion`] (`game.cpp:3179, 3192, 3294`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExplosionActorHit<A = ActorId> {
    pub target: A,
    pub hit_type: i32,
    pub v1: [f32; 3],
    pub v2: [f32; 3],
    pub v3: [f32; 3],
    pub power: f32,
    pub attacker: Option<A>,
}

/// Backend callbacks for [`new_explosion`] (`game.cpp:3167-3295`).
/// The live session uses generation-checked references. Reading positions
/// may update the transform hierarchy after an earlier actor's callback.
pub trait NewExplosionBackend<A = ActorId> {
    /// Locality queries return identities. An earlier crash may disable
    /// other volumes before the reverse walk reaches them.
    type LocalCollision: Copy;

    /// An embedded Hit callback can change the live actor lists. A host
    /// supplying immutable inputs directly needs no list override.
    fn explosion_actors(&self) -> Option<[&[A]; 2]> {
        None
    }

    fn receives_explosion(&mut self, _actor: A) -> bool {
        true
    }

    fn actor_type(&mut self, actor: A) -> u32;
    fn actor_world_pos(&mut self, actor: A) -> [f32; 3];
    fn actor_children(&mut self, actor: A) -> Vec<ExplosionChildView>;

    /// Live frame reads can refresh transform caches. Stop at the first
    /// exposed part, leaving subsequent children untouched.
    fn any_actor_child(
        &mut self,
        actor: A,
        mut visible: impl FnMut(&mut Self, ExplosionChildView) -> bool,
    ) -> bool
    where
        Self: Sized,
    {
        self.actor_children(actor)
            .into_iter()
            .any(|child| visible(self, child))
    }

    fn test_line_h_static_blocked(&mut self, pos: [f32; 3], dir: [f32; 3]) -> bool;
    fn actor_hit(&mut self, hit: ExplosionActorHit<A>);
    fn traffic_explosion(&mut self, pos: [f32; 3], range: f32, power: f32);
    fn find_static_colls_in_locality(
        &mut self,
        pos: [f32; 3],
        radius: f32,
        mat_min: u8,
        mat_max: u8,
    ) -> Vec<Self::LocalCollision>;
    fn local_collision_frame(&mut self, coll: Self::LocalCollision) -> Option<FrameId>;
    fn local_collision_flags(&mut self, coll: Self::LocalCollision) -> u32;
    fn local_frame_position(&mut self, frame: FrameId) -> [f32; 3];
    fn disable_static_coll(&mut self, coll: Self::LocalCollision);
    fn break_glass(&mut self, frame: FrameId, dir: [f32; 3], sound_name: &str, flag: bool);
    fn create_crash_model(&mut self, frame: FrameId, pos: [f32; 3], dir: [f32; 3], power: f32);
    fn create_particle(&mut self, particle: i32, pos: [f32; 3], dir: [f32; 3], flags: u32);
    fn game_effects_option(&self) -> i32;
    fn game_sounds_option(&self) -> i32;
    fn rnd_mod(&mut self, n: i32) -> i32;
    fn new_smoke_trail(&mut self, pos: [f32; 3], min_speed: f32, max_speed: f32);
    fn create_track_effect_grenade(&mut self, pos: [f32; 3]);
    fn traffic_new_panic(&mut self, pos: [f32; 3]);
    fn create_sound_frame(&mut self) -> Option<FrameId>;
    fn sound_set_pos(&mut self, sound: FrameId, pos: [f32; 3]);
    fn sound_update(&mut self, sound: FrameId);
    fn sound_table_construct(&mut self, sound: FrameId, sound_id: i32) -> bool;
    fn play_3d_sound(&mut self, sound: FrameId);
    fn release_sound(&mut self, sound: FrameId);
    fn add_shoot_light(&mut self, pos: [f32; 3], range: f32, time: i32, flags: u16);
}

// mafia-re 2a0d9f5 game/mission/game.cpp:3174-3200 and game/tools.cpp:242-261.
// Both area effects read each slot after the previous hit. Death callbacks
// can change the lists before the next slot or the inactive count is read.
pub(crate) fn visit_area_actors<A: Copy, B: NewExplosionBackend<A>>(
    inputs: [&[A]; 2],
    backend: &mut B,
    mut visit: impl FnMut(&mut B, A),
) {
    for list in 0..inputs.len() {
        let count = backend.explosion_actors().unwrap_or(inputs)[list].len();
        for index in (0..count).rev() {
            if let Some(&target) = backend.explosion_actors().unwrap_or(inputs)[list].get(index) {
                visit(backend, target);
            }
        }
    }
}

pub(crate) fn area_distance_squared(target: [f32; 3], origin: [f32; 3]) -> f32 {
    let delta = sub_vec3(target, origin);
    dot_vec3(delta, delta)
}

fn explosion_apply_actor<A: Copy>(
    target: A,
    dist2: f32,
    pos: [f32; 3],
    range: f32,
    power: f32,
    backend: &mut impl NewExplosionBackend<A>,
) {
    let mut dir = sub_vec3(backend.actor_world_pos(target), pos);
    if backend.test_line_h_static_blocked(pos, dir)
        && !backend.any_actor_child(target, |backend, child| {
            matches!(child.frame_type, FRAME_TYPE_VISUAL | FRAME_TYPE_JOINT)
                && !backend.test_line_h_static_blocked(pos, sub_vec3(child.world_pos, pos))
        })
    {
        return;
    }
    let mut f = if range != 0.0f32 {
        1.0f32 - (f64::from(dist2).sqrt() as f32) / range
    } else {
        0.0f32
    };
    if f < 0.0f32 {
        f = 0.0f32;
    }
    normalize_vec3_mrg(&mut dir);
    backend.actor_hit(ExplosionActorHit {
        target,
        hit_type: HIT_EXPLOSION,
        v1: dir,
        v2: pos,
        v3: pos,
        power: f * power,
        attacker: None,
    });
}

/// Native `C_game::NewExplosion` entry (GAME RVA 0x1aae10, VA 0x5aae10).
pub const NEW_EXPLOSION_ENTRY: u32 = 0x5aae10;

/// FUNCTION: GAME RVA 0x1aae10, VA 0x5aae10 (`game.cpp:3166-3262`,
/// `C_game::NewExplosion`).
/// When `damage` is set, damages active and inactive actors (excluding the
/// source actor), notifies pedestrian traffic, breaks glass within `range * 0.3`
/// with `"lustr1.wav"`, and spawns crash models for non-disabled `MAT_CRASH`
/// frames. Always emits explosion particle (`PARTICLE_EXPLOSION_BIG` or
/// `PARTICLE_EXPLOSION`), 8..=13 smoke trails at `game_effects >= OPTION_HIGH`
/// when `smoke` is set, grenade track effect, pedestrian panic, 3D sound at
/// `game_sounds >= OPTION_MEDIUM`, and a 12 m / 100 ms shoot light.
pub fn new_explosion<A: Copy + Eq>(
    active_actors: &[A],
    inactive_actors: &[A],
    params: NewExplosionParams<A>,
    backend: &mut impl NewExplosionBackend<A>,
) {
    if params.damage {
        apply_explosion_damage(
            [active_actors, inactive_actors],
            params.actor,
            params.pos,
            params.range,
            params.power,
            backend,
        );
    }
    present_explosion(params, backend);
}

/// Host projectiles and wrecks already own their fireball, smoke and flash.
/// Run only the damaging part of NewExplosion for those events.
pub(crate) fn apply_explosion_damage<A: Copy + Eq>(
    inputs: [&[A]; 2],
    source: Option<A>,
    pos: [f32; 3],
    range: f32,
    power: f32,
    backend: &mut impl NewExplosionBackend<A>,
) {
    let range2 = range * range;
    visit_area_actors(inputs, backend, |backend, target| {
        if source == Some(target) || !backend.receives_explosion(target) {
            return;
        }
        let actor_type = backend.actor_type(target);
        if actor_type == ACTOR_TYPE_TRAFFIC_CAR || actor_type == ACTOR_TYPE_UNKNOWN_B {
            backend.actor_hit(ExplosionActorHit {
                target,
                hit_type: HIT_EXPLOSION,
                v1: pos,
                v2: pos,
                v3: [range; 3],
                power,
                attacker: source,
            });
        } else {
            let dist2 = area_distance_squared(backend.actor_world_pos(target), pos);
            if dist2 < range2 {
                explosion_apply_actor(target, dist2, pos, range, power, backend);
            }
        }
    });
    backend.traffic_explosion(pos, range, power);

    let r = range * 0.3f32;
    let glass_colls = backend.find_static_colls_in_locality(pos, r, MAT_GLASS, MAT_GLASS);
    for coll in glass_colls.into_iter().rev() {
        if let Some(frame) = backend.local_collision_frame(coll) {
            let mut dir = sub_vec3(backend.local_frame_position(frame), pos);
            normalize_vec3_mrg(&mut dir);
            dir = [dir[0] * 2.0, dir[1] * 2.0, dir[2] * 2.0];
            backend.disable_static_coll(coll);
            backend.break_glass(frame, dir, "lustr1.wav", true);
        }
    }

    let crash_colls = backend.find_static_colls_in_locality(pos, r, MAT_CRASH, MAT_CRASH);
    for coll in crash_colls.into_iter().rev() {
        if let Some(frame) = backend.local_collision_frame(coll) {
            if (backend.local_collision_flags(coll) & COLLHF_DISABLED) == 0 {
                let mut dir = sub_vec3(backend.local_frame_position(frame), pos);
                normalize_vec3_mrg(&mut dir);
                dir = [dir[0] * 5.0, dir[1] * 5.0, dir[2] * 5.0];
                let to_frame = sub_vec3(pos, backend.local_frame_position(frame));
                let dist = dot_vec3(to_frame, to_frame).sqrt();
                let mut f = if r != 0.0f32 {
                    1.0f32 - dist / r
                } else {
                    0.0f32
                };
                if f < 0.0f32 {
                    f = 0.0f32;
                }
                f *= power;
                backend.create_crash_model(frame, pos, dir, f);
            }
        }
    }
}

fn present_explosion<A>(params: NewExplosionParams<A>, backend: &mut impl NewExplosionBackend<A>) {
    let particle = if params.big {
        PARTICLE_EXPLOSION_BIG
    } else {
        PARTICLE_EXPLOSION
    };
    backend.create_particle(particle, params.pos, [0.0, 0.0, 1.0], 0);
    if backend.game_effects_option() >= OPTION_HIGH && params.smoke {
        let count = backend.rnd_mod(6).saturating_add(8).max(0);
        for _ in 0..count {
            backend.new_smoke_trail(params.pos, 10.0f32, 15.0f32);
        }
    }
    backend.create_track_effect_grenade(params.pos);
    backend.traffic_new_panic(params.pos);
    if backend.game_sounds_option() >= OPTION_MEDIUM {
        if let Some(snd) = backend.create_sound_frame() {
            backend.sound_set_pos(snd, params.pos);
            backend.sound_update(snd);
            if backend.sound_table_construct(snd, params.sound) {
                backend.play_3d_sound(snd);
            } else {
                backend.release_sound(snd);
            }
        }
    }
    backend.add_shoot_light(params.pos, 12.0f32, 100, 0);
}

/// One `C_game::S_sound_play` record (`game.h:263-271`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SoundPlayEntry {
    pub sound: FrameId,
    pub number: i32,
    pub volume: f32,
    pub fade: f32,
    pub fading: bool,
    pub time: u32,
}

/// Sound-off backend for [`stop_3d_sound`] (`game.cpp:3580-3597`).
pub trait Stop3DSoundBackend {
    fn sound_set_on(&mut self, sound: FrameId, on: bool, immediate: bool);
}

/// Native `C_game::Stop3DSound` entry (GAME RVA 0x1acc00, VA 0x5acc00).
pub const STOP_3D_SOUND_ENTRY: u32 = 0x5acc00;

/// FUNCTION: GAME RVA 0x1acc00, VA 0x5acc00 (`game.cpp:3579-3597`,
/// `C_game::Stop3DSound`).
/// Reverse-scans `sound_play` for `sound`: marks `fading = fade`; when `fade`
/// is true sets `fade = -speed` and increments `*sounds_fading`; otherwise
/// stops the sound immediately via `SetOn(false, true)`. Returns `true` if a
/// matching entry was found.
pub fn stop_3d_sound(
    sound_play: &mut [SoundPlayEntry],
    sounds_fading: &mut i32,
    sound: i32,
    fade: bool,
    speed: f32,
    backend: &mut impl Stop3DSoundBackend,
) -> bool {
    for entry in sound_play.iter_mut().rev() {
        if entry.number == sound {
            entry.fading = fade;
            if fade {
                entry.fade = -speed;
                *sounds_fading = sounds_fading.wrapping_add(1);
            } else {
                backend.sound_set_on(entry.sound, false, true);
            }
            return true;
        }
    }
    false
}

/// STUB: GAME RVA 0x1ad2a0, VA 0x5ad2a0 (`game.cpp:2909-2915`,
/// `C_game::AddFrameForShadow`): files the frame for shadows and returns
/// the slot. Unwritten upstream; the shadow/frame owners are deferred. The
/// reference stub returns `0`; the host reports the boundary instead of
/// inventing the slot.
pub const ADD_FRAME_FOR_SHADOW_ENTRY: u32 = 0x5ad2a0;

/// Original `C_game::AddFrameForShadow` stub: always reports the boundary.
pub fn add_frame_for_shadow(
    _frame: FrameId,
    _type1: i32,
    _type2: i32,
    _replaced_frame: Option<FrameId>,
    _name: &str,
) -> Result<i32, UnwrittenGameEntry> {
    Err(UnwrittenGameEntry::Unsupported {
        entry: ADD_FRAME_FOR_SHADOW_ENTRY,
    })
}

/// STUB: GAME RVA 0x1ad7c0, VA 0x5ad7c0 (`game.cpp:2917-2921`,
/// `C_game::DelFrameForShadow`): drops the frame's shadow filing.
/// Unwritten upstream; the shadow/frame owners are deferred.
pub const DEL_FRAME_FOR_SHADOW_ENTRY: u32 = 0x5ad7c0;

/// Original `C_game::DelFrameForShadow` stub: always reports the boundary.
pub fn del_frame_for_shadow(_frame: FrameId, _shadow_type: i32) -> Result<(), UnwrittenGameEntry> {
    Err(UnwrittenGameEntry::Unsupported {
        entry: DEL_FRAME_FOR_SHADOW_ENTRY,
    })
}

impl GameInlineState {
    /// FUNCTION: GAME RVA 0x7b590, VA 0x47b590 (`game.h:883-887`,
    /// `C_game::SetNightMission`): stores the night-mission switch.
    pub fn set_night_mission(&mut self, night: bool) {
        self.night_mission = night;
    }

    /// Reads the switch stored by [`GameInlineState::set_night_mission`].
    pub fn night_mission(&self) -> bool {
        self.night_mission
    }

    /// FUNCTION: GAME RVA 0x7b670, VA 0x47b670 (`game.h:932-936`,
    /// `C_game::SetRace6Result`): stores the script float-register handle.
    pub fn set_race6_result(&mut self, result: Option<u32>) {
        self.race6_result = result;
    }

    /// Reads the handle stored by [`GameInlineState::set_race6_result`].
    pub fn race6_result(&self) -> Option<u32> {
        self.race6_result
    }

    /// Reads `C_game::semaphore_phase_x` (+0x19c, default `0`).
    pub fn semaphore_phase_x(&self) -> i32 {
        self.semaphore_phase_x
    }

    /// Writes `C_game::semaphore_phase_x` (+0x19c).
    pub fn set_semaphore_phase_x(&mut self, phase: i32) {
        self.semaphore_phase_x = phase;
    }

    /// Reads `C_game::semaphore_phase_z` (+0x1a0, default `0`).
    pub fn semaphore_phase_z(&self) -> i32 {
        self.semaphore_phase_z
    }

    /// Writes `C_game::semaphore_phase_z` (+0x1a0).
    pub fn set_semaphore_phase_z(&mut self, phase: i32) {
        self.semaphore_phase_z = phase;
    }

    /// Reads the staged mission objective ids.
    pub fn objectives(&self) -> &[u32] {
        &self.objectives
    }

    /// Reads the staged subtitle requests in call order.
    pub fn subtitles(&self) -> &[StagedSubtitle] {
        &self.subtitles
    }

    /// Reads the staged mission-help calls shadowing the indicator owner.
    pub fn mission_help_log(&self) -> &crate::game_loadsave_lifecycle::MissionHelpLog {
        &self.mission_help_log
    }

    /// `MISSION_OBJECTIVES` (opcode 164): appends `id` unless listed,
    /// through [`crate::game_loadsave_lifecycle::objectives_add`].
    /// The `u32` word matches the native pass-by-value conversion.
    pub fn mission_objectives_add(&mut self, id: u32) {
        crate::game_loadsave_lifecycle::objectives_add(
            &mut self.objectives,
            &mut self.mission_help_log,
            id,
        );
    }

    /// `MISSION_OBJECTIVESREMOVE` (opcode 165): erases `id` once, in order,
    /// through [`crate::game_loadsave_lifecycle::objectives_remove`].
    pub fn mission_objectives_remove(&mut self, id: u32) {
        crate::game_loadsave_lifecycle::objectives_remove(&mut self.objectives, id);
    }

    /// `MISSION_OBJECTIVESCLEAR` (opcode 166): drops every objective id,
    /// through [`crate::game_loadsave_lifecycle::objectives_clear`].
    pub fn mission_objectives_clear(&mut self) {
        crate::game_loadsave_lifecycle::objectives_clear(&mut self.objectives);
    }

    /// `INTRO_SUBTITLE_ADD` (opcode 239): stages an intro subtitle pair.
    /// Appended without dedup, mirroring the native list append; the `u32`
    /// words match the native pass-by-value conversion.
    pub fn mission_intro_subtitle_add(&mut self, first: u32, second: u32) {
        self.subtitles.push(StagedSubtitle::Intro(first, second));
    }

    /// `SUBTITLE_ADD` (opcode 240): stages a simple subtitle id.
    /// Appended without dedup, mirroring the native list append.
    pub fn mission_subtitle_add(&mut self, id: u32) {
        self.subtitles.push(StagedSubtitle::Simple(id));
    }

    /// `AUTOSAVEGAME` (opcode 129) / `AUTOSAVEGAMEFULL` (opcode 130): runs
    /// `G_LoadSaveClass::SaveGameFromScript(slot, full, message)` (GAME
    /// `0x6072f0`) against the session's save-slot state and staged log.
    pub fn save_game_from_script(&mut self, slot: u32, full: bool, message: bool) -> bool {
        self.autosave_state
            .save_game_from_script(slot, full, message, &mut self.autosave_log)
    }

    /// Reads the `mafiaLoadSave` autosave slot state.
    pub fn autosave_state(&self) -> &crate::game_loadsave_lifecycle::SaveGameSlotState {
        &self.autosave_state
    }

    /// Reads the staged autosave log (saves, profile-save counts, console
    /// notifications).
    pub fn autosave_log(&self) -> &crate::game_loadsave_lifecycle::StagedAutoSaveLog {
        &self.autosave_log
    }

    /// FUNCTION: GAME RVA 0x1b5e90, VA 0x5b5e90 (mafia-re `fe7e746`
    /// `game/mission/game.cpp:5980-5997`, `C_game::CreateIShow`): returns `-1`
    /// without advancing `next_i_show_id` when sound is disabled; otherwise
    /// allocates the next id, pushes the stream entry with own volume `1.0`
    /// and device volume `music_volume * 1.0`, and inserts the id into
    /// `ishows`.
    pub fn create_ishow(&mut self, flags: u32, disable_sound: bool, music_volume: f32) -> i32 {
        if disable_sound {
            return -1;
        }
        let id = self.next_i_show_id;
        self.next_i_show_id = self.next_i_show_id.wrapping_add(1);
        let token = self.stream_shows.next_token;
        self.stream_shows.next_token = self.stream_shows.next_token.wrapping_add(1);
        self.stream_shows.shows.push(GameStreamEntry {
            show: token,
            id,
            flags,
            name: None,
            own_volume_bits: 1.0_f32.to_bits(),
            device_volume_bits: (music_volume * 1.0_f32).to_bits(),
            playing: false,
            paused: false,
            position_ms: 0,
            sub_ms_frames: 0,
            vorbis: false,
            play_source: None,
        });
        self.ishows.insert(id);
        id
    }

    /// FUNCTION: GAME RVA 0x1b6110, VA 0x5b6110 (mafia-re `fe7e746`
    /// `game/mission/game.cpp:6002-6039`, `C_game::OpenIShow`): scans
    /// back-to-front for any other stream holding the same name (ASCII
    /// case-insensitive, matching `_stricmp`) and destroys the first hit;
    /// then stores `name` on `id` and returns `true` (or `false` if `id` is
    /// absent).
    pub fn open_ishow(&mut self, name: &[u8], id: i32) -> bool {
        let duplicate = self
            .stream_shows
            .shows
            .iter()
            .rev()
            .find(|entry| {
                entry.id != id
                    && entry
                        .name
                        .as_deref()
                        .is_some_and(|existing| existing.eq_ignore_ascii_case(name))
            })
            .map(|entry| entry.id);
        if let Some(doomed) = duplicate {
            self.destroy_ishow(doomed);
        }
        let Some(pos) = self.stream_shows.find_index(id) else {
            return false;
        };
        self.stream_shows.shows[pos].name = Some(name.to_vec());
        true
    }

    /// FUNCTION: GAME RVA 0x1b62c0, VA 0x5b62c0 (mafia-re `fe7e746`
    /// `game/mission/game.cpp:6044-6062`, `C_game::DestroyIShow`): scans
    /// `i_shows` back-to-front, stops/closes/releases the matching entry, and
    /// removes it via swap-with-back (`i_shows[i] = i_shows.back(); pop_back()`).
    pub fn destroy_ishow(&mut self, id: i32) -> bool {
        let Some(pos) = self.stream_shows.find_index(id) else {
            return false;
        };
        self.stream_shows.shows.swap_remove(pos);
        if self.stream_shows.find_index(id).is_none() {
            self.ishows.remove(&id);
        }
        true
    }

    /// FUNCTION: GAME RVA 0x1b6520, VA 0x5b6520 (mafia-re `fe7e746`
    /// `game/mission/game.cpp:6096-6106`, `C_game::IShowStoreVolume`): updates
    /// the own volume of the last matching entry with `id`.
    pub fn ishow_store_volume(&mut self, id: i32, volume: f32) {
        if let Some(pos) = self.stream_shows.find_index(id) {
            self.stream_shows.shows[pos].own_volume_bits = volume.to_bits();
        }
    }

    /// FUNCTION: GAME RVA 0x1b6580, VA 0x5b6580 (mafia-re `fe7e746`
    /// `game/mission/game.cpp:6110-6123`, `C_game::IShowLoop`): sets or clears
    /// `ISHOWF_LOOP` on the last matching entry with `id`.
    pub fn ishow_loop(&mut self, id: i32, looping: bool) {
        if let Some(pos) = self.stream_shows.find_index(id) {
            if looping {
                self.stream_shows.shows[pos].flags |= crate::ishow_renderer::ISHOWF_LOOP;
            } else {
                self.stream_shows.shows[pos].flags &= !crate::ishow_renderer::ISHOWF_LOOP;
            }
        }
    }

    /// FUNCTION: GAME RVA 0x1b6710, VA 0x5b6710 (mafia-re `fe7e746`
    /// `game/mission/game.cpp:6154-6178`, `C_game::IShowFade`): returns
    /// immediately when `time_ms < 1`; drops any existing fade for `id` by
    /// swap-with-back; checks `GetIShow(id)` (returning `false` if missing);
    /// sets the stream's immediate volume to `music_volume * from`; and appends
    /// a new fade `(id, from, to, time=0, length=time_ms as i16)`.
    pub fn ishow_fade(
        &mut self,
        id: i32,
        from: f32,
        to: f32,
        time_ms: i32,
        music_volume: f32,
    ) -> bool {
        if time_ms < 1 {
            return false;
        }
        if let Some(fade_pos) = (0..self.stream_shows.fades.len())
            .rev()
            .find(|&i| self.stream_shows.fades[i].id == id)
        {
            self.stream_shows.fades.swap_remove(fade_pos);
        }
        let Some(pos) = self.stream_shows.find_index(id) else {
            return false;
        };
        self.stream_shows.shows[pos].device_volume_bits = (music_volume * from).to_bits();
        self.stream_shows.fades.push(GameStreamFade {
            id,
            from_bits: from.to_bits(),
            to_bits: to.to_bits(),
            time: 0,
            length: time_ms as i16,
        });
        true
    }

    /// `STREAM_PLAY` (opcode 183, `C_program.cpp:5486-5501`): if `id` resolves
    /// to a live stream created through `create_ishow`, starts playback, sets
    /// volume to `music_volume`, calls `IShowStoreVolume(id, 1.0)`, and notes
    /// `CityMusicOff`. An orphan id manually inserted into `ishows` without a
    /// backing stream still reports unavailable; a missing id advances
    /// silently (native null guard).
    pub fn stream_play(&mut self, id: i32, music_volume: f32) -> Result<bool, &'static str> {
        if let Some(pos) = self.stream_shows.find_index(id) {
            let entry = &mut self.stream_shows.shows[pos];
            // mafia-re 2a0d9f5 ls3df/IGraph/IShow.cpp:605-611,692-718,724-771.
            // A drained or stopped Ogg is refilled from zero. Pause and a
            // positioning command keep the current cursor instead.
            if entry.vorbis && !entry.playing && !entry.paused {
                entry.seek_ms(0);
            }
            entry.playing = true;
            entry.paused = false;
            entry.device_volume_bits = music_volume.to_bits();
            entry.own_volume_bits = 1.0_f32.to_bits();
            self.stream_shows.city_music_off_calls =
                self.stream_shows.city_music_off_calls.wrapping_add(1);
            return Ok(true);
        }
        if self.ishows.contains(&id) {
            return Err("session stream audio owner unavailable");
        }
        Ok(false)
    }

    pub(crate) fn play_script_stream(&mut self, id: i32, source: String) -> Result<(), String> {
        if self.stream_play(id, 1.0).map_err(str::to_string)? {
            if let Some(pos) = self.stream_shows.find_index(id) {
                self.stream_shows.shows[pos].play_source = Some(source);
            }
        }
        Ok(())
    }

    /// `STREAM_PAUSE` (opcode 184, `C_program.cpp:5502-5512`): pauses a live
    /// stream if present; missing ids advance silently (native null guard).
    pub fn stream_pause(&mut self, id: i32) -> bool {
        let Some(pos) = self.stream_shows.find_index(id) else {
            return false;
        };
        let entry = &mut self.stream_shows.shows[pos];
        if entry.playing || !entry.vorbis {
            entry.playing = false;
            entry.paused = true;
        }
        true
    }

    /// `STREAM_STOP` (opcode 185, `C_program.cpp:5513-5526`): stops a live
    /// stream and resets its playback position to 0 if present.
    pub fn stream_stop(&mut self, id: i32) -> bool {
        let Some(pos) = self.stream_shows.find_index(id) else {
            return false;
        };
        let entry = &mut self.stream_shows.shows[pos];
        entry.playing = false;
        entry.seek_ms(0);
        entry.paused = false;
        true
    }

    /// `CITYMUSIC_OFF` (318) / `CITYMUSIC_ON` (319) ->
    /// `C_game::CityMusicPaused(bool)` (GAME RVA `0x1ae300`, VA `0x5ae300`,
    /// `game.cpp:3903-3911`).
    pub fn set_city_music_paused(&mut self, paused: bool) {
        self.stream_shows.city_music_paused = paused;
    }

    /// Reads the host-owned stream/show registry.
    pub fn stream_shows(&self) -> &GameStreamRegistry {
        &self.stream_shows
    }

    /// Reads the staged `city_music_paused` flag.
    pub fn city_music_paused(&self) -> bool {
        self.stream_shows.city_music_paused
    }

    /// `TIMEROFF` (opcode 51): clears any staged timer request.
    pub fn timer_off(&mut self) {
        self.timer_request = None;
    }

    /// `TIMERON` (opcode 50): stages the timer request words. Overwrites
    /// any earlier request. The live clock is kept by the indicators.
    pub fn timer_on(&mut self, hour: u32, minute: u32, second: u32, interval: u32) {
        self.timer_request = Some(StagedTimer {
            hour,
            minute,
            second,
            interval,
        });
    }

    /// Reads the staged timer request, if a `TIMERON` effect staged one.
    pub fn timer_request(&self) -> Option<StagedTimer> {
        self.timer_request
    }

    /// Reads the retained light-cache collection, if a `UseLightCache`
    /// effect has collected one.
    pub fn light_cache(&self) -> Option<&crate::mission_effects::SessionLightCache> {
        self.light_cache.as_ref()
    }

    /// Reads the light-cache countdown word.
    pub fn light_cache_time(&self) -> i32 {
        self.light_cache_time
    }

    /// Stores the light-cache countdown word. `UseLightCacheSystem`
    /// (mafia-re game/mission/game.cpp:5923-5928 at pin fe7e746) and
    /// `RecomputeLightCache` (GAME 0x5b5d40, `game.cpp:5949-5954`) store -1;
    /// the per-frame tick stores 2023 on expiry and subtracts the tick
    /// while positive.
    pub fn set_light_cache_time(&mut self, time: i32) {
        self.light_cache_time = time;
    }

    /// Working name (no outline RVA; flag read, `game.h:404`,
    /// `C_game::game_failed`): whether the player failed. No outline
    /// accessor exists in the reference; `C_human` sets the latch,
    /// `C_car` clears it and `Tick` consumes it, so no Game.exe function
    /// entry is claimed.
    pub fn is_game_failed(&self) -> bool {
        self.game_failed
    }

    /// Working name (no outline RVA; flag write, `game.h:404`): stages the
    /// failure latch `Tick` consumes. The failure-menu sequencing itself
    /// stays with the menu owner.
    pub fn set_game_failed(&mut self, failed: bool) {
        self.game_failed = failed;
    }
}

/// FUNCTION: GAME RVA 0x147a60, VA 0x547a60 (`game.h:584-590`, `~C_game`):
/// empties the inventory, character and float stacks through the three stack
/// clears, in native member order. Element types stay with their owners.
pub fn game_drop_stacks(
    inventory: &mut Vec<InventorySnapshot>,
    character: &mut Vec<u32>,
    float_stack: &mut Vec<f32>,
) {
    inventory_stack_clear(inventory);
    character_stack_clear(character);
    float_stack_clear(float_stack);
}

/// Native `C_actor::SetActState(ACTSTATE_NONE)` sink for
/// [`remove_temporary_actor`].
pub trait RemovedActorBackend {
    fn set_act_state_none(&mut self, actor: ActorId);
}

/// FUNCTION: GAME RVA 0x1a79a0, VA 0x5a79a0 (`game.cpp:2422-2432`,
/// `C_game::RemoveTemporaryActor`): no-op when the actor is already listed as
/// removed; otherwise the actor leaves the active set through the backend and
/// joins the removed list. The caller stages the removed list; act-state
/// ownership stays with the actor owner behind the backend.
pub fn remove_temporary_actor(
    removed: &mut Vec<ActorId>,
    actor: ActorId,
    backend: &mut impl RemovedActorBackend,
) {
    if removed.contains(&actor) {
        return;
    }
    backend.set_act_state_none(actor);
    removed.push(actor);
}

/// Native per-actor sink for [`clear_temporary_actors`]: `InvalidateActor`
/// (with `false`), `GameDone` and `Release`, in that order per actor from the
/// back of the list.
pub trait TemporaryActorBackend {
    fn invalidate_actor(&mut self, actor: ActorId);
    fn actor_game_done(&mut self, actor: ActorId);
    fn release_actor(&mut self, actor: ActorId);
}

/// FUNCTION: GAME RVA 0x1a7f60, VA 0x5a7f60 (`game.cpp:2484-2497`,
/// `C_game::ClearTemporaryActors`): every temporary actor but the next
/// mission's two (`NewMissionActors[0..2]`, staged here as `keep`) is
/// invalidated, ended and released from the back, then the list is emptied.
/// Frame invalidation, mission end and release stay with their owners behind
/// the backend.
pub fn clear_temporary_actors(
    temporary: &mut Vec<ActorId>,
    keep: [Option<ActorId>; 2],
    backend: &mut impl TemporaryActorBackend,
) {
    for index in (0..temporary.len()).rev() {
        let actor = temporary[index];
        if keep.contains(&Some(actor)) {
            continue;
        }
        backend.invalidate_actor(actor);
        backend.actor_game_done(actor);
        backend.release_actor(actor);
    }
    temporary.clear();
}

/// FUNCTION: GAME RVA 0x1acfe0, VA 0x5acfe0 (`C_game::AddShadowModel`,
/// mafia-re c894500 game/mission/game.cpp:3636-3650, 100% there).
pub const ADD_SHADOW_MODEL_ENTRY: u32 = 0x5acfe0;

/// The 43 `AddShadowModel` names `C_game::Init` loads when `intern_load` and
/// `anim_preload` are both set, in call order, with the Game.exe VA of each
/// pushed string (mafia-re c894500 game/mission/game.cpp:424-509; every
/// string checked against the Game.exe bytes at its VA). That `Init` scores
/// 76.81% there, so the order was confirmed on the binary: a byte scan of
/// GAME 0x5a12e5..0x5a14e9 finds exactly 43 `push imm32; mov ecx, esi;
/// call 0x5acfe0` sequences (the last push at 0x5a14dd) whose immediates are
/// this table's VAs in this order.
pub const INIT_SHADOW_MODELS: [(u32, &str); 43] = [
    (0x63769c, "models\\ShadowManHIGH.i3d"),
    (0x637680, "models\\ShadowGirlHIGH.i3d"),
    (0x637668, "models\\ShadowMan.i3d"),
    (0x637650, "models\\ShadowGirl.i3d"),
    (0x63763c, "models\\alfaS.i3d"),
    (0x637624, "models\\buick_coupS.i3d"),
    (0x63760c, "models\\car_shadow.i3d"),
    (0x6375f4, "models\\deliveryS.i3d"),
    (0x6375dc, "models\\fordAcabS.i3d"),
    (0x6375c4, "models\\fordAtudS.i3d"),
    (0x6375ac, "models\\fordor_bigS.i3d"),
    (0x637598, "models\\fordorS.i3d"),
    (0x637580, "models\\fordTrunS.i3d"),
    (0x63756c, "models\\hudCoupS.i3d"),
    (0x637554, "models\\chryslerS.i3d"),
    (0x637540, "models\\mercedS.i3d"),
    (0x63752c, "models\\phantomS.i3d"),
    (0x637518, "models\\pickupS.i3d"),
    (0x637504, "models\\pierceS.i3d"),
    (0x6374f0, "models\\truckAS.i3d"),
    (0x6374dc, "models\\truckBS.i3d"),
    (0x6374c8, "models\\bugattiS.i3d"),
    (0x6374ac, "models\\duesenRacingS.i3d"),
    (0x637498, "models\\milerS.i3d"),
    (0x637484, "models\\Fv8SHDW.i3d"),
    (0x637470, "models\\xedosS.i3d"),
    (0x63745c, "models\\broukS.i3d"),
    (0x637448, "models\\toyotaS.i3d"),
    (0x637430, "models\\cord_sedanhs.i3d"),
    (0x637418, "models\\flamer00s.i3d"),
    (0x637400, "models\\fordapicks.i3d"),
    (0x6373ec, "models\\fordthd.i3d"),
    (0x6373d4, "models\\fordtrons.i3d"),
    (0x6373bc, "models\\hotrodp2s.i3d"),
    (0x6373a4, "models\\hotrodp3s.i3d"),
    (0x63738c, "models\\hotrodp4s.i3d"),
    (0x637374, "models\\hotrodp5s.i3d"),
    (0x637358, "models\\chevroletm6hs.i3d"),
    (0x637340, "models\\hotrodp6sh.i3d"),
    (0x637328, "models\\deliverys.i3d"),
    (0x637314, "models\\thunders.i3d"),
    (0x637300, "models\\fordths.i3d"),
    (0x6372e8, "models\\hotrodp6s.i3d"),
];

/// The owners `AddShadowModel` and `DoneIntern`'s `shadow_temp` release
/// reach through the shadow's interface. `Err` is a host stop; the native
/// calls cannot fail.
pub trait ShadowModelOwners {
    /// `driver->CreateFrame(FRAME_SHADOW)` (LS3DF 0x193e0, type 0xf).
    fn create_shadow_frame(&mut self) -> Result<FrameKey, String>;
    /// `shadow->Open(name, flags, NULL, NULL)` (LS3DF 0x515e0): the native
    /// result word.
    fn open_shadow(&mut self, model: FrameKey, name: &[u8], flags: u32) -> Result<u32, String>;
    /// `shadow->LinkTo(NULL, 0)` (vtable +0x2c, LS3DF 0x513d0).
    fn unlink_shadow(&mut self, model: FrameKey) -> Result<(), String>;
    /// `shadow->Close()` (vtable +0x54, LS3DF 0x514e0).
    fn close_shadow(&mut self, model: FrameKey) -> Result<(), String>;
    /// `shadow->Release()` (vtable +0x0, LS3DF 0x1aae0).
    fn release_shadow(&mut self, model: FrameKey) -> Result<(), String>;
}

/// A host stop inside [`add_shadow_model`]: the frame created before it, if
/// any, is not in `shadow_temp` and stays live for its holder to release.
#[derive(Debug, Eq, PartialEq)]
pub struct AddShadowModelFailure {
    pub in_flight: Option<FrameKey>,
    pub detail: String,
}

/// `C_game::AddShadowModel` (GAME 0x5acfe0): a shadow frame from the
/// driver, `Open(name, 0, NULL, NULL)` with its result ignored (a missing
/// file keeps the shadow with an empty definition and still pushes it),
/// then the name after the last `\` (the whole name without one) copied into
/// a new buffer, and the entry pushed to `shadow_temp`. Returns `Open`'s
/// ignored result word for diagnostics only.
pub fn add_shadow_model(
    shadow_temp: &mut Vec<ShadowTemplateEntry>,
    name: &[u8],
    owners: &mut impl ShadowModelOwners,
) -> Result<u32, AddShadowModelFailure> {
    let model = owners
        .create_shadow_frame()
        .map_err(|detail| AddShadowModelFailure {
            in_flight: None,
            detail: format!("CreateFrame(FRAME_SHADOW): {detail}"),
        })?;
    let failure = |detail: String| AddShadowModelFailure {
        in_flight: Some(model),
        detail,
    };
    let opened = owners.open_shadow(model, name, 0).map_err(failure)?;
    let file = match name.iter().rposition(|&byte| byte == b'\\') {
        Some(slash) => &name[slash + 1..],
        None => name,
    };
    // `new char[strlen(file) + 1]`: the host bytes carry no NUL terminator.
    let mut copy = Vec::new();
    copy.try_reserve_exact(file.len())
        .map_err(|_| failure("new char[strlen(file) + 1] failed".into()))?;
    copy.extend_from_slice(file);
    shadow_temp
        .try_reserve(1)
        .map_err(|_| failure("shadow_temp.push_back allocation failed".into()))?;
    shadow_temp.push(ShadowTemplateEntry {
        model,
        name: Some(copy),
    });
    Ok(opened)
}

/// The `shadow_temp` release of `C_game::DoneIntern` (GAME 0x5a4d20;
/// mafia-re c894500 game/mission/game.cpp:1455-1467, confirmed on the REA
/// Ghidra body ev_b83683dc9061b92a2fd0c59b55c841a087ad6e4d7e4cb7f0c0ab5c06a606f65d
/// because that reference scores 93.31%): from the last entry,
/// `LinkTo(NULL, 0)` (vtable +0x2c), `Close` (+0x54), `Release` (+0x0) and
/// the name's `delete[]`, then `clear()`. An entry leaves the list once its
/// `Release` returns, so a host stop keeps exactly the entries whose frames
/// are still live. Working name for one span of `DoneIntern`; no function
/// credit.
pub fn done_intern_release_shadow_models(
    shadow_temp: &mut Vec<ShadowTemplateEntry>,
    owners: &mut impl ShadowModelOwners,
) -> Result<(), String> {
    while let Some(entry) = shadow_temp.last() {
        let model = entry.model;
        owners
            .unlink_shadow(model)
            .map_err(|error| format!("shadow_temp LinkTo(NULL, 0): {error}"))?;
        owners
            .close_shadow(model)
            .map_err(|error| format!("shadow_temp Close: {error}"))?;
        owners
            .release_shadow(model)
            .map_err(|error| format!("shadow_temp Release: {error}"))?;
        shadow_temp.pop();
    }
    Ok(())
}

/// One `S_shadow_temp` (mafia-re c894500 game/mission/game.h:223-228; member
/// names are mafia-re's): the driver-created shadow opened from a file and
/// the file's name without its path (`None` is the native NULL, which only
/// `DoneIntern`'s delete stores). `SetupShadow` duplicates from these.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShadowTemplateEntry {
    pub model: FrameKey,
    pub name: Option<Vec<u8>>,
}

/// Selected duplicate source for [`setup_shadow_select`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ShadowDuplicateSource {
    /// Duplicate `templates[index]` (basename match, scanned from the back).
    Template(usize),
    /// Duplicate `templates[model_index]` (nameless item fallback).
    ModelIndex(usize),
    /// Named item with no matching template: the original returns early and
    /// duplicates nothing.
    NoMatch,
}

/// FUNCTION: GAME RVA 0x1ad210, VA 0x5ad210 (`game.cpp:2890-2907`,
/// `C_game::SetupShadow`): pure source-selection half. A named item scans the
/// templates from the back for an ASCII-case-insensitive (`_stricmp`) match;
/// a nameless item falls back to `model_index`; a named item with no match
/// duplicates nothing. The `I3D_shadow::Duplicate` call stays with the scene
/// owner (DEFERRED).
pub fn setup_shadow_select(
    templates: &[ShadowTemplateEntry],
    name: Option<&[u8]>,
    model_index: usize,
) -> ShadowDuplicateSource {
    match name {
        Some(wanted) => {
            for (index, template) in templates.iter().enumerate().rev() {
                if let Some(candidate) = template.name.as_deref() {
                    if candidate.eq_ignore_ascii_case(wanted) {
                        return ShadowDuplicateSource::Template(index);
                    }
                }
            }
            ShadowDuplicateSource::NoMatch
        }
        None => ShadowDuplicateSource::ModelIndex(model_index),
    }
}

/// Minimum spare shadow-name buffer size (`SHADOW_NAME_SIZE = 32`, mafia-re
/// `c894500` `game/mission/game.h:699`).
pub const SHADOW_NAME_SIZE: usize = 32;

/// Full live record of `C_game::S_shadow_item` (mafia-re `c894500`
/// `game/mission/game.h:230-239`), paired with the marker-only [`ShadowItem`]
/// so existing `ShadowItem { dist }` test literals stay unbroken.
#[derive(Clone, Debug, PartialEq)]
pub struct LiveShadowItem {
    /// `+0x0`: owner frame casting the shadow.
    pub frame: FrameKey,
    /// `+0x4`: driver-created `I3D_shadow` frame (`FRAME_SHADOW`).
    pub model: FrameKey,
    /// `+0x8`: optional frame toggled off while the dynamic shadow is on.
    pub replaced_frame: Option<FrameKey>,
    /// `+0xc`: whether the dynamic shadow is currently linked/active on `frame`.
    pub on: bool,
    /// `+0x10`: optional custom shadow model basename (matched via `SetupShadow`),
    /// or `None` to duplicate `shadow_temp[model_index]`.
    pub name: Option<Vec<u8>>,
    /// `+0x14`: index into `shadow_temp`.
    pub model_index: u32,
    /// `+0x18`: distance from the camera, sorted by [`compare_shadows`].
    pub dist: f32,
}

impl LiveShadowItem {
    /// Projects `dist` to the marker [`ShadowItem`] for [`compare_shadows`].
    pub fn as_shadow_item(&self) -> ShadowItem {
        ShadowItem { dist: self.dist }
    }
}

/// Live frame/shadow backend for [`add_frame_for_shadow_live`] (GAME `0x5ad2a0`),
/// [`set_frame_for_shadow_live`] (GAME `0x5ad640`), and
/// [`del_frame_for_shadow_live`] (GAME `0x5ad7c0`).
pub trait ShadowFrameOwners {
    /// `driver->CreateFrame(FRAME_SHADOW)` (LS3DF `0x193e0`, type `0xf`).
    fn create_shadow_frame(&mut self) -> Result<FrameKey, String>;
    /// `shadow->LinkTo(NULL, 0)` (LS3DF `0x513d0`).
    fn unlink_shadow(&mut self, model: FrameKey) -> Result<(), String>;
    /// `shadow->LinkTo(parent, 0)` (LS3DF `0x513d0`).
    fn link_shadow_to_frame(&mut self, model: FrameKey, parent: FrameKey) -> Result<(), String>;
    /// `shadow->Close()` (LS3DF `0x514e0`).
    fn close_shadow(&mut self, model: FrameKey) -> Result<(), String>;
    /// `shadow->Release()` (LS3DF `0x1aae0` / `0x50b90`).
    fn release_shadow(&mut self, model: FrameKey) -> Result<(), String>;
    /// `dst->Duplicate(src)` (LS3DF `0x50c60`), used by `SetupShadow`.
    fn duplicate_shadow(&mut self, dst: FrameKey, src: FrameKey) -> Result<(), String>;
    /// `frame->Update()` (LS3DF `0x1ca60`).
    fn update_frame(&mut self, frame: FrameKey) -> Result<(), String>;
    /// `frame->SetOn(on)`.
    fn set_frame_on(&mut self, frame: FrameKey, on: bool) -> Result<(), String>;
}

/// FUNCTION: GAME `0x5ad2a0` (RVA `0x1ad2a0`, mafia-re `c894500`
/// `game/mission/game.cpp:3677-3722`, `C_game::AddFrameForShadow`).
///
/// Validates `(type2 as u32) < shadow_temp.len()`, non-null `frame`, and no
/// existing entry for `frame` in the selected list (`type1 == 0` ->
/// `live_shadow_items`, else `live_car_shadow_items`, reverse scan). Creates a
/// shadow frame via `owners.create_shadow_frame()`, appends a [`LiveShadowItem`]
/// with `on = false`, turns `replaced_frame` on if present, and returns the
/// newly created shadow `FrameKey` (`Ok(None)` mirrors native `0` return).
pub fn add_frame_for_shadow_live(
    lists: &mut GameInitLists,
    frame: Option<FrameKey>,
    type1: i32,
    type2: i32,
    replaced_frame: Option<FrameKey>,
    name: Option<&[u8]>,
    owners: &mut impl ShadowFrameOwners,
) -> Result<Option<FrameKey>, String> {
    if (type2 as u32) as usize >= lists.shadow_temp.len() {
        return Ok(None);
    }
    let Some(frame) = frame else {
        return Ok(None);
    };
    let list = if type1 == 0 {
        &mut lists.live_shadow_items
    } else {
        &mut lists.live_car_shadow_items
    };
    for item in list.iter().rev() {
        if item.frame == frame {
            return Ok(None);
        }
    }
    let model = owners.create_shadow_frame()?;
    list.push(LiveShadowItem {
        frame,
        model,
        replaced_frame,
        on: false,
        name: name.map(|bytes| bytes.to_vec()),
        model_index: type2 as u32,
        dist: 0.0,
    });
    if let Some(replaced) = replaced_frame {
        owners.set_frame_on(replaced, true)?;
    }
    Ok(Some(model))
}

/// FUNCTION: GAME `0x5ad640` (RVA `0x1ad640`, mafia-re `c894500`
/// `game/mission/game.cpp:3727-3752`, `C_game::SetFrameForShadow`).
///
/// Updates `model_index` for `frame`'s shadow entry in the `type1`-selected
/// list (reverse scan). When the shadow is currently `on`, unlinks, closes,
/// updates `frame`, runs `SetupShadow` (`setup_shadow_select` +
/// `duplicate_shadow`), links back to `frame`, and updates `frame` again in
/// exact native order. Returns `Ok(false)` when `type2` is out of range or
/// `frame` is not listed.
pub fn set_frame_for_shadow_live(
    lists: &mut GameInitLists,
    frame: FrameKey,
    type1: i32,
    type2: i32,
    owners: &mut impl ShadowFrameOwners,
) -> Result<bool, String> {
    if (type2 as u32) as usize >= lists.shadow_temp.len() {
        return Ok(false);
    }
    let list = if type1 == 0 {
        &mut lists.live_shadow_items
    } else {
        &mut lists.live_car_shadow_items
    };
    let Some(index) = list.iter().rposition(|item| item.frame == frame) else {
        return Ok(false);
    };
    list[index].model_index = type2 as u32;
    let on = list[index].on;
    let model = list[index].model;
    let item_frame = list[index].frame;
    let name_copy = list[index].name.clone();
    let model_index = list[index].model_index as usize;
    if on {
        owners.unlink_shadow(model)?;
        owners.close_shadow(model)?;
        owners.update_frame(item_frame)?;
        let template_index =
            match setup_shadow_select(&lists.shadow_temp, name_copy.as_deref(), model_index) {
                ShadowDuplicateSource::Template(idx) | ShadowDuplicateSource::ModelIndex(idx) => {
                    Some(idx)
                }
                ShadowDuplicateSource::NoMatch => None,
            };
        if let Some(template) = template_index.and_then(|idx| lists.shadow_temp.get(idx)) {
            owners.duplicate_shadow(model, template.model)?;
        }
        owners.link_shadow_to_frame(model, item_frame)?;
        owners.update_frame(item_frame)?;
    }
    Ok(true)
}

/// FUNCTION: GAME `0x5ad7c0` (RVA `0x1ad7c0`, mafia-re `c894500`
/// `game/mission/game.cpp:3757-3789`, `C_game::DelFrameForShadow`).
///
/// Removes `frame`'s shadow entry from the `shadow_type`-selected list
/// (reverse scan, swap-with-last removal): unlinks, closes, and releases
/// `item.model`, removes the list entry (preventing double release on a later
/// host error, matching native `item.model = NULL`), updates `item.frame`, and
/// calls `replaced_frame->SetOn(false)` when present. Returns `Ok(false)` when
/// `frame` has no entry in that list.
pub fn del_frame_for_shadow_live(
    lists: &mut GameInitLists,
    frame: FrameKey,
    shadow_type: i32,
    owners: &mut impl ShadowFrameOwners,
) -> Result<bool, String> {
    let list = if shadow_type == 0 {
        &mut lists.live_shadow_items
    } else {
        &mut lists.live_car_shadow_items
    };
    let Some(index) = list.iter().rposition(|item| item.frame == frame) else {
        return Ok(false);
    };
    let model = list[index].model;
    let item_frame = list[index].frame;
    let replaced_frame = list[index].replaced_frame;
    owners.unlink_shadow(model)?;
    owners.close_shadow(model)?;
    owners.release_shadow(model)?;
    list.swap_remove(index);
    owners.update_frame(item_frame)?;
    if let Some(replaced) = replaced_frame {
        owners.set_frame_on(replaced, false)?;
    }
    Ok(true)
}

/// Zero-leak host disposal for live shadow items: unlinks, closes, and
/// releases every shadow frame in `lists.live_shadow_items` and
/// `lists.live_car_shadow_items` (from the back of each list, popping each
/// item only once `release_shadow` succeeds so a host stop retains remaining
/// live frames for retry). Companion to [`done_intern_release_shadow_models`].
pub fn drain_shadow_items_for_disposal(
    lists: &mut GameInitLists,
    owners: &mut impl ShadowModelOwners,
) -> Result<(), String> {
    for (label, list) in [
        ("shadow_items", &mut lists.live_shadow_items),
        ("car_shadow_items", &mut lists.live_car_shadow_items),
    ] {
        while let Some(item) = list.last() {
            let model = item.model;
            owners
                .unlink_shadow(model)
                .map_err(|error| format!("{label} LinkTo(NULL, 0): {error}"))?;
            owners
                .close_shadow(model)
                .map_err(|error| format!("{label} Close: {error}"))?;
            owners
                .release_shadow(model)
                .map_err(|error| format!("{label} Release: {error}"))?;
            list.pop();
        }
    }
    Ok(())
}

/// Bit of `S_lightness::flags` (`LIGHTNESSF_SUBTREE = 0x1`, mafia-re `c894500`
/// `game/mission/game.h:339`): applies lightness across the frame's visual
/// subtree regardless of the frame's own type.
pub const LIGHTNESSF_SUBTREE: u16 = 0x1;

/// Full live record of `C_game::S_lightness` (mafia-re `c894500`
/// `game/mission/game.h:327-336`), paired with the marker-only
/// [`LightnessEntry`] so existing `LightnessEntry { marker }` test literals
/// stay unbroken.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LiveLightnessEntry {
    /// `+0x0`: owning actor (`None` for native `NULL`).
    pub actor: Option<crate::script_scheduler::ActorReferenceId>,
    /// `+0x4`: frame whose lightness is tracked.
    pub frame: FrameKey,
    /// `+0x8`: `LIGHTNESSF_*` flags.
    pub flags: u16,
    /// `+0xc`: local measurement offset from the actor's frame world position.
    pub pos: [f32; 3],
    /// `+0x18`: current lightness (`1.0` at add).
    pub lightness: f32,
    /// `+0x1c`: target scene lightness (`1.0` at add).
    pub target: f32,
    /// `+0x20`: `game_time` of the last target measurement (`0` at add).
    pub time: u32,
}

/// Returns whether a visual fourCC is one of the 9 visual types admitted by
/// `C_game::LightnessAdd` (GAME `0x5b5450`, `game.cpp:5777-5791`) when
/// [`LIGHTNESSF_SUBTREE`] is clear.
pub fn lightness_visual_type_admitted(visual_type: u32) -> bool {
    matches!(
        visual_type,
        crate::driver_strings::VISUAL_OBJECT
            | crate::driver_strings::VISUAL_LIT_OBJECT
            | crate::driver_strings::VISUAL_SINGLEMESH
            | crate::driver_strings::VISUAL_LENSF
            | crate::driver_strings::VISUAL_MORPH
            | crate::driver_strings::VISUAL_SINGLEMORPH
            | crate::driver_strings::VISUAL_PART_BASE
            | crate::driver_strings::VISUAL_PART_ELEMENT
            | crate::driver_strings::VISUAL_LANDPATCH
    )
}

/// Read-only frame-type query used by [`lightness_add_live`] (GAME `0x5b5450`)
/// when [`LIGHTNESSF_SUBTREE`] is clear.
pub trait LightnessFrameQuery {
    /// Returns `Some(visual_type_fourcc)` when `frame` is a `FRAME_VISUAL`
    /// (`GetType() == FRAME_VISUAL`), or `None` for any non-visual frame.
    fn visual_type(&self, frame: FrameKey) -> Option<u32>;
}

impl LightnessFrameQuery for crate::model_loading::ModelArena {
    fn visual_type(&self, frame: FrameKey) -> Option<u32> {
        let loaded = self.frame(frame).ok()?;
        let state = self.state(frame).ok()?;
        match state.kind {
            crate::frame_transform::FrameKind::Singlemesh => {
                Some(crate::driver_strings::VISUAL_SINGLEMESH)
            }
            crate::frame_transform::FrameKind::Lensflare => {
                Some(crate::driver_strings::VISUAL_LENSF)
            }
            crate::frame_transform::FrameKind::Projector => {
                Some(crate::driver_strings::VISUAL_PROJECTOR)
            }
            crate::frame_transform::FrameKind::Mesh => {
                if loaded.morph.is_some() {
                    Some(crate::driver_strings::VISUAL_MORPH)
                } else if loaded.mirror.is_some() {
                    Some(crate::driver_strings::VISUAL_MIRROR)
                } else if loaded.billboard.is_some() {
                    Some(crate::driver_strings::VISUAL_BILLBOARD)
                } else {
                    Some(crate::driver_strings::VISUAL_OBJECT)
                }
            }
            _ => None,
        }
    }
}

/// FUNCTION: GAME `0x5b5450` (RVA `0x1b5450`, mafia-re `c894500`
/// `game/mission/game.cpp:5766-5802`, `C_game::LightnessAdd`).
///
/// Rejects `None` frame, duplicate `frame` (reverse scan), and non-admitted
/// frames when `flags & LIGHTNESSF_SUBTREE == 0`. Otherwise appends a
/// [`LiveLightnessEntry`] initialized with `lightness = 1.0`, `target = 1.0`,
/// `time = 0`. Returns `true` if added, `false` if skipped.
pub fn lightness_add_live(
    lists: &mut GameInitLists,
    actor: Option<crate::script_scheduler::ActorReferenceId>,
    frame: Option<FrameKey>,
    flags: u16,
    pos: [f32; 3],
    query: &impl LightnessFrameQuery,
) -> bool {
    let Some(frame) = frame else {
        return false;
    };
    for entry in lists.live_lightness.iter().rev() {
        if entry.frame == frame {
            return false;
        }
    }
    if flags & LIGHTNESSF_SUBTREE == 0 {
        let Some(visual_type) = query.visual_type(frame) else {
            return false;
        };
        if !lightness_visual_type_admitted(visual_type) {
            return false;
        }
    }
    lists.live_lightness.push(LiveLightnessEntry {
        actor,
        frame,
        flags,
        pos,
        lightness: 1.0,
        target: 1.0,
        time: 0,
    });
    true
}

/// FUNCTION: GAME `0x5b56f0` (RVA `0x1b56f0`, mafia-re `c894500`
/// `game/mission/game.cpp:5806-5818`, `C_game::LightnessDel`).
///
/// Scans `lists.live_lightness` from the back for `frame`, swap-removes the
/// first match (`lightness[i] = lightness.back(); lightness.pop_back();`), and
/// returns `true`, or `false` if absent.
pub fn lightness_del_live(lists: &mut GameInitLists, frame: FrameKey) -> bool {
    for index in (0..lists.live_lightness.len()).rev() {
        if lists.live_lightness[index].frame == frame {
            lists.live_lightness.swap_remove(index);
            return true;
        }
    }
    false
}

/// Empties `lists.live_lightness` (`C_game::LightnessClear`, GAME `0x5b5780`).
pub fn lightness_clear_live(lists: &mut GameInitLists) {
    lists.live_lightness.clear();
}

/// Actor candidate for [`entity_block`]: only the `type == ACTOR_ENTITY`
/// filter participates here; the entity behavior stays with the actor owner
/// behind the backend.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BlockCandidate {
    pub actor: ActorId,
    pub is_entity: bool,
}

/// Native `C_entity` sink for [`entity_block`]: seating for the cinema versus
/// waking for the subtitles.
pub trait EntityBlockBackend {
    fn seat_for_cinema(&mut self, actor: ActorId, hide: bool);
    fn wake_for_subtitles(&mut self, actor: ActorId);
}

/// Share the native visit order with the live session without converting
/// owner-scoped references to the fixture backend's numeric actor IDs.
/// mafia-re 2a0d9f5 game/mission/game.cpp:6504-6527.
pub(crate) fn entity_block_order<'a, T>(
    active: &'a [T],
    inactive: &'a [T],
) -> impl Iterator<Item = &'a T> {
    active.iter().rev().chain(inactive.iter().rev())
}

/// FUNCTION: GAME RVA 0x1b7ed0, VA 0x5b7ed0 (`game.cpp:6504-6527`,
/// `C_game::EntityBlock`): every entity actor of the active list, then of the
/// inactive list, both scanned from the back, is seated for the cinema while
/// `block` holds (carrying `hide`) and woken for the subtitles otherwise.
/// Entity behavior stays with the actor owner behind the backend.
pub fn entity_block(
    block: bool,
    hide: bool,
    active: &[BlockCandidate],
    inactive: &[BlockCandidate],
    backend: &mut impl EntityBlockBackend,
) {
    for candidate in entity_block_order(active, inactive) {
        if !candidate.is_entity {
            continue;
        }
        if block {
            backend.seat_for_cinema(candidate.actor, hide);
        } else {
            backend.wake_for_subtitles(candidate.actor);
        }
    }
}

/// Native `C_actor::SoundsChange` sink for [`stop_all_sounds`].
pub trait ActorSoundBackend {
    fn sounds_change(&mut self, actor: ActorId, param: i32);
}

/// FUNCTION: GAME RVA 0x1b83f0, VA 0x5b83f0 (`game.cpp:3828-3834`,
/// `C_game::StopAllSounds`): every global actor, scanned from the back, gets
/// `SoundsChange(0)`. Actor/sound ownership stays behind the backend.
pub fn stop_all_sounds(actors: &[ActorId], backend: &mut impl ActorSoundBackend) {
    for index in (0..actors.len()).rev() {
        backend.sounds_change(actors[index], 0);
    }
}

/// Marker for one fading dead human (`C_game::S_death_human_fade`,
/// `game.h:549`). Only list membership participates here; the per-entry
/// `RemoveDeathHumanFade` (GAME 0x5baa40, unwritten upstream STUB) and the
/// fade tick stay with their owners.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DeathHumanFadeEntry {
    pub marker: u32,
}

/// FUNCTION: GAME RVA 0x1ba310, VA 0x5ba310 (`game.cpp:3994-4002`,
/// `C_game::ClearDeathHumanFade`): the original runs `RemoveDeathHumanFade(i,
/// false)` per entry from the back; that callee is unwritten upstream (STUB
/// GAME 0x5baa40, a `StubLog` no-op), so the observable effect here is the
/// emptied list plus the cleared item-blur switch.
pub fn clear_death_human_fade(fades: &mut Vec<DeathHumanFadeEntry>, item_blur: &mut bool) {
    fades.clear();
    *item_blur = false;
}

/// Owned weather-switch slice read and written by [`osefuj_pocasi`]
/// (`game.h:509-510`: `weather_on`, `weather_count`; `game_effects` selects
/// the divisor).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct WeatherSwitchState {
    pub initialized: bool,
    pub weather_on: bool,
    pub weather_count: i32,
    pub game_effects: i32,
}

/// Native scene weather-system sink for [`osefuj_pocasi`]:
/// `GetWeatherSystemParam` / `SetWeatherSystemParam`. The parameter ids
/// (`WS_PARAM_ON`, `WS_PARAM_COUNT`) live with the LS3DF scene owner; the
/// caller passes them in so no value is invented here.
pub trait WeatherSystemBackend {
    fn weather_param(&self, param: u32) -> i32;
    fn set_weather_param(&mut self, param: u32, value: i32);
}

/// FUNCTION: GAME RVA 0x1b9540, VA 0x5b9540 (`game.cpp:3896-3932`,
/// `C_game::OsefujPocasi`, "deal with the weather"): with `read`, copies the
/// scene's on/count switch into the stored pair (only the matching `param`)
/// and then applies the write pass; without `read` and while on, sets the
/// scene's on-switch and scales the count by the effects level (full, /8,
/// /20; other levels leave the scene untouched). Integer division truncates
/// toward zero as in the original. The scene weather system stays behind the
/// backend.
pub fn osefuj_pocasi(
    read: bool,
    param: u32,
    param_on: u32,
    param_count: u32,
    state: &mut WeatherSwitchState,
    backend: &mut impl WeatherSystemBackend,
) {
    if !state.initialized {
        return;
    }
    if read {
        if param == param_on {
            state.weather_on = backend.weather_param(param_on) != 0;
        } else if param == param_count {
            state.weather_count = backend.weather_param(param_count);
        }
    }
    if !state.weather_on {
        return;
    }
    match state.game_effects {
        0 => {
            backend.set_weather_param(param_on, 1);
            backend.set_weather_param(param_count, state.weather_count / 20);
        }
        1 => {
            backend.set_weather_param(param_on, 1);
            backend.set_weather_param(param_count, state.weather_count / 8);
        }
        2 => {
            backend.set_weather_param(param_on, 1);
            backend.set_weather_param(param_count, state.weather_count);
        }
        _ => {}
    }
}

/// Owned inter-city collision boxes (`game.h:550-556`): the collision array
/// (`None` is the native NULL), the frame array, the two plain `S_matrix`
/// arrays (presence only; the original deletes them as a whole with no
/// per-element work) and the arrays' count.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InterCityBoxes {
    pub colls: Option<Vec<Option<u32>>>,
    pub frames: Option<Vec<Option<FrameId>>>,
    pub matrices_present: bool,
    pub inv_matrices_present: bool,
    pub num: usize,
}

/// Native collision/frame sink for [`inter_city_game_done`]: `DynErase` per
/// present collision and `Release` per present frame. Collision and frame
/// ownership stays behind the backend.
pub trait InterCityBackend {
    fn erase_coll(&mut self, coll: u32);
    fn release_frame(&mut self, frame: FrameId);
}

/// FUNCTION: GAME RVA 0x1bbb20, VA 0x5bbb20 (`game.cpp:4084-4112`,
/// `C_game::InterCity_GameDoneInGameDone`): with no collision array, a no-op;
/// otherwise every present collision of the first `num` slots, scanned from
/// the back, is erased, every present frame released, the count cleared and
/// all four arrays dropped. The scan is bounded by the shortest staged array
/// (host accommodation; the original trusts the sizes to agree).
pub fn inter_city_game_done(boxes: &mut InterCityBoxes, backend: &mut impl InterCityBackend) {
    let Some(colls) = boxes.colls.as_mut() else {
        return;
    };
    let Some(frames) = boxes.frames.as_mut() else {
        return;
    };
    let count = boxes.num.min(colls.len()).min(frames.len());
    for index in (0..count).rev() {
        if let Some(coll) = colls[index] {
            backend.erase_coll(coll);
        }
        if let Some(frame) = frames[index] {
            backend.release_frame(frame);
        }
    }
    boxes.num = 0;
    boxes.colls = None;
    boxes.frames = None;
    boxes.matrices_present = false;
    boxes.inv_matrices_present = false;
}

/// Fragment of GAME RVA 0x1bab80, VA 0x5bab80 (`game.cpp:4024-4031, 4060-4070`,
/// `C_game::InterCity_GameInit`; no own entry): the box-count decision. The
/// base blocks closed around the city get nine collision boxes, and four more
/// in the `mise16-mesto` mission (ASCII-case-insensitive `_stricmp`). Array
/// allocation, box poses and collision/frame registration stay with the
/// collision and scene owners (DEFERRED).
pub fn inter_city_box_count(mission_name: &str) -> usize {
    if mission_name.eq_ignore_ascii_case("mise16-mesto") {
        13
    } else {
        9
    }
}

/// Diff-file chunk IDs (`game/mission/game.cpp:3962-3966`).
pub const CT_DIFF: u16 = 1234;
pub const CT_DIFF_FRAME: u16 = 100;
pub const CT_DIFF_FRAME_ACTOR: u16 = 200;
pub const CT_DIFF_ACTOR: u16 = 400;
pub const CT_DIFF_PROGRAMS: u16 = 500;

/// Native `C_game::LoadDiffData` entry (GAME RVA 0x1ae480, VA 0x5ae480).
pub const LOAD_DIFF_DATA_ENTRY: u32 = 0x5ae480;

/// Error returned by [`load_diff_data`] on malformed or untrusted diff bytes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DiffDataError {
    Truncated,
    InvalidChunkSize,
    InvalidStringLength,
    InvalidSectorCount,
    ChunkNestingOverflow,
    FrameUnavailable,
    ProgramLoadNoProgress,
    ActorLoadOverflow,
}

/// Sound parameters decoded from a `CT_DIFF_FRAME` `FRAME_SOUND` entry
/// (`game.cpp:4047-4078`).
#[derive(Clone, Debug, PartialEq)]
pub struct DiffSoundConfig {
    pub file_name: String,
    pub sound_type: i32,
    pub on: bool,
    pub range: [f32; 4],
    pub cone: [f32; 2],
    pub volume: f32,
    pub out_vol: f32,
    pub looped: bool,
    pub frequency: f32,
}

/// Light parameters decoded from a `CT_DIFF_FRAME` `FRAME_LIGHT` entry
/// (`game.cpp:4079-4117`).
#[derive(Clone, Debug, PartialEq)]
pub struct DiffLightConfig {
    pub light_type: i32,
    pub diffuse: [f32; 3],
    pub diffuse_power: f32,
    pub on: bool,
    pub range: [f32; 2],
    pub cone: [f32; 2],
    pub mode: u32,
    pub sector_names: Vec<String>,
}

/// Output collections populated by [`load_diff_data`] (`game.cpp:3980-4199`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiffDataState {
    pub diff_frames: Vec<FrameId>,
    pub diff_actors: Vec<ActorId>,
    pub active_actors: Vec<ActorId>,
    pub diff_programs: Vec<DiffProgram>,
}

/// Scene/file/actor/program backend for [`load_diff_data`] (`game.cpp:3980-4199`).
pub trait LoadDiffDataBackend {
    fn clear_diff_data(&mut self);
    fn open_diff_file(&mut self, path: &str) -> Option<Vec<u8>>;
    fn find_frame(&self, name: &str, sector_only: bool) -> Option<FrameId>;
    fn primary_sector(&self) -> FrameId;
    fn frame_has_actor(&self, frame: FrameId) -> bool;
    fn create_frame(&mut self, frame_type: i32) -> Option<FrameId>;
    fn frame_type(&self, frame: FrameId) -> i32;
    fn frame_set_transform(
        &mut self,
        frame: FrameId,
        pos: [f32; 3],
        scale: [f32; 3],
        rot: [f32; 4],
        name: &str,
    );
    fn frame_link_to(&mut self, frame: FrameId, parent: FrameId);
    fn model_cache_open(&mut self, frame: FrameId, file_name: &str);
    fn apply_sound_config(&mut self, frame: FrameId, config: &DiffSoundConfig);
    fn apply_light_config(&mut self, frame: FrameId, config: &DiffLightConfig);
    fn sector_add_light(&mut self, sector: FrameId, light: FrameId);
    fn frame_update(&mut self, frame: FrameId);
    fn scene_add_frame(&mut self, frame: FrameId);
    fn frame_release(&mut self, frame: FrameId);
    fn create_actor(&mut self, actor_type: i32) -> Option<ActorId>;
    fn actor_init(&mut self, actor: ActorId, frame: FrameId) -> bool;
    fn set_frame_actor(&mut self, frame: FrameId, actor: ActorId);
    fn actor_load_data(&mut self, actor: ActorId, as_human: bool, chunk_bytes: &[u8]) -> usize;
    fn actor_game_init(&mut self, actor: ActorId);
    fn mission_add_actor(&mut self, actor: ActorId, flag: bool);
    fn actor_set_not_saved(&mut self, actor: ActorId, not_saved: bool);
    fn actor_release(&mut self, actor: ActorId);
    /// Parses one script from `chunk_bytes` and returns `(program, bytes_consumed)`.
    fn load_program_from_chunk(&mut self, chunk_bytes: &[u8]) -> Option<(DiffProgram, usize)>;
}

pub(crate) struct DiffChunkReader<'a> {
    data: &'a [u8],
    pos: usize,
    stack: Vec<usize>,
}

impl<'a> DiffChunkReader<'a> {
    const MAX_STACK_DEPTH: usize = 64;
    const MAX_FIXED_STRING_LEN: usize = 255;
    const MAX_SECTOR_NAME_LEN: usize = 4096;

    pub(crate) fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            stack: Vec::new(),
        }
    }

    fn current_end(&self) -> usize {
        self.stack.last().copied().unwrap_or(self.data.len())
    }

    pub(crate) fn size(&self) -> usize {
        self.current_end().saturating_sub(self.pos)
    }

    pub(crate) fn remaining_slice(&self) -> &'a [u8] {
        let end = self.current_end().min(self.data.len());
        let start = self.pos.min(end);
        &self.data[start..end]
    }

    pub(crate) fn advance(&mut self, n: usize) -> Result<(), DiffDataError> {
        if n > self.size() {
            return Err(DiffDataError::Truncated);
        }
        self.pos = self.pos.checked_add(n).ok_or(DiffDataError::Truncated)?;
        Ok(())
    }

    pub(crate) fn r_ascend(&mut self) -> Result<u16, DiffDataError> {
        if self.stack.len() >= Self::MAX_STACK_DEPTH {
            return Err(DiffDataError::ChunkNestingOverflow);
        }
        let parent_end = self.current_end();
        let start = self.pos;
        if self.size() < 6 {
            return Err(DiffDataError::Truncated);
        }
        let chunk_type = u16::from_le_bytes([self.data[start], self.data[start + 1]]);
        let chunk_size = i32::from_le_bytes([
            self.data[start + 2],
            self.data[start + 3],
            self.data[start + 4],
            self.data[start + 5],
        ]);
        if chunk_size < 6 {
            return Err(DiffDataError::InvalidChunkSize);
        }
        let end = start
            .checked_add(chunk_size as usize)
            .ok_or(DiffDataError::InvalidChunkSize)?;
        if end > parent_end {
            return Err(DiffDataError::InvalidChunkSize);
        }
        self.pos = start + 6;
        self.stack.push(end);
        Ok(chunk_type)
    }

    pub(crate) fn descend(&mut self) {
        if let Some(end) = self.stack.pop() {
            self.pos = end;
        }
    }

    fn read_exact(&mut self, len: usize) -> Result<&'a [u8], DiffDataError> {
        if len > self.size() {
            return Err(DiffDataError::Truncated);
        }
        let next = self.pos.checked_add(len).ok_or(DiffDataError::Truncated)?;
        if next > self.data.len() {
            return Err(DiffDataError::Truncated);
        }
        let slice = &self.data[self.pos..next];
        self.pos = next;
        Ok(slice)
    }

    pub(crate) fn read_i32(&mut self) -> Result<i32, DiffDataError> {
        let b = self.read_exact(4)?;
        Ok(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub(crate) fn read_u32(&mut self) -> Result<u32, DiffDataError> {
        let b = self.read_exact(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub(crate) fn read_f32(&mut self) -> Result<f32, DiffDataError> {
        let b = self.read_exact(4)?;
        Ok(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub(crate) fn read_bool(&mut self) -> Result<bool, DiffDataError> {
        let b = self.read_exact(1)?;
        Ok(b[0] != 0)
    }

    pub(crate) fn read_vec3(&mut self) -> Result<[f32; 3], DiffDataError> {
        Ok([self.read_f32()?, self.read_f32()?, self.read_f32()?])
    }

    pub(crate) fn read_quat(&mut self) -> Result<[f32; 4], DiffDataError> {
        Ok([
            self.read_f32()?,
            self.read_f32()?,
            self.read_f32()?,
            self.read_f32()?,
        ])
    }

    fn read_len_string(&mut self) -> Result<String, DiffDataError> {
        Ok(String::from_utf8_lossy(self.read_name()?).into_owned())
    }

    pub(crate) fn position(&self) -> usize {
        self.pos
    }

    pub(crate) fn read_name(&mut self) -> Result<&'a [u8], DiffDataError> {
        let len = self.read_i32()?;
        if len < 0 || (len as usize) > Self::MAX_FIXED_STRING_LEN {
            return Err(DiffDataError::InvalidStringLength);
        }
        let bytes = self.read_exact(len as usize)?;
        Ok(bytes.split(|&b| b == 0).next().unwrap_or(bytes))
    }

    fn read_nul_string(&mut self) -> Result<String, DiffDataError> {
        Ok(String::from_utf8_lossy(self.read_sector_name()?).into_owned())
    }

    pub(crate) fn read_sector_name(&mut self) -> Result<&'a [u8], DiffDataError> {
        let len = self.read_i32()?;
        if len < 0 || (len as usize) > Self::MAX_SECTOR_NAME_LEN {
            return Err(DiffDataError::InvalidStringLength);
        }
        let total = (len as usize)
            .checked_add(1)
            .ok_or(DiffDataError::InvalidStringLength)?;
        let bytes = self.read_exact(total)?;
        Ok(bytes.split(|&b| b == 0).next().unwrap_or(bytes))
    }
}

/// FUNCTION: GAME RVA 0x1ae480, VA 0x5ae480 (`game.cpp:3979-4199`,
/// `C_game::LoadDiffData`).
/// Clears previous diff data, opens `"diff\\{name}"`, and decodes the `CT_DIFF`
/// (`1234`) chunk stream (`CT_DIFF_FRAME`, `CT_DIFF_FRAME_ACTOR`,
/// `CT_DIFF_ACTOR`, `CT_DIFF_PROGRAMS`). All untrusted chunk headers, string
/// lengths, and light-sector counts are bounds-checked against remaining chunk
/// bytes to prevent OOM, underflow, or infinite loops. Returns `Ok(false)` when
/// the file does not exist, `Ok(true)` when processed, or `Err(DiffDataError)`
/// on malformed input.
pub fn load_diff_data(
    name: &str,
    state: &mut DiffDataState,
    backend: &mut impl LoadDiffDataBackend,
) -> Result<bool, DiffDataError> {
    backend.clear_diff_data();
    let path = format!("diff\\{name}");
    let Some(bytes) = backend.open_diff_file(&path) else {
        return Ok(false);
    };
    let mut ck = DiffChunkReader::new(&bytes);
    let root_type = ck.r_ascend()?;
    if root_type != CT_DIFF {
        ck.descend();
        return Ok(true);
    }

    let mut last_frame: Option<FrameId> = None;
    while ck.size() > 0 {
        let chunk_type = ck.r_ascend()?;
        match chunk_type {
            CT_DIFF_FRAME => {
                let frame_type = ck.read_i32()?;
                let pos = ck.read_vec3()?;
                let scale = ck.read_vec3()?;
                let rot = ck.read_quat()?;
                let frame_name = ck.read_len_string()?;
                let mut created = true;
                let frm = if let Some(existing) = backend.find_frame(&frame_name, false) {
                    if backend.frame_has_actor(existing) {
                        None
                    } else {
                        created = false;
                        Some(existing)
                    }
                } else {
                    backend.create_frame(frame_type)
                };
                let Some(frm) = frm else {
                    return Err(DiffDataError::FrameUnavailable);
                };
                let configure_result = (|| -> Result<(), DiffDataError> {
                    backend.frame_set_transform(frm, pos, scale, rot, &frame_name);
                    let parent_name = ck.read_len_string()?;
                    let parent = backend
                        .find_frame(&parent_name, false)
                        .unwrap_or_else(|| backend.primary_sector());
                    backend.frame_link_to(frm, parent);

                    match backend.frame_type(frm) {
                        FRAME_TYPE_MODEL => {
                            let model_file = ck.read_len_string()?;
                            backend.model_cache_open(frm, &model_file);
                        }
                        FRAME_TYPE_SOUND => {
                            let file_name = ck.read_len_string()?;
                            let sound_type = ck.read_i32()?;
                            let on = ck.read_bool()?;
                            let range = [
                                ck.read_f32()?,
                                ck.read_f32()?,
                                ck.read_f32()?,
                                ck.read_f32()?,
                            ];
                            let cone = [ck.read_f32()?, ck.read_f32()?];
                            let volume = ck.read_f32()?;
                            let out_vol = ck.read_f32()?;
                            let looped = ck.read_bool()?;
                            let frequency = ck.read_f32()?;
                            let config = DiffSoundConfig {
                                file_name,
                                sound_type,
                                on,
                                range,
                                cone,
                                volume,
                                out_vol,
                                looped,
                                frequency,
                            };
                            backend.apply_sound_config(frm, &config);
                        }
                        FRAME_TYPE_LIGHT => {
                            let light_type = ck.read_i32()?;
                            let diffuse = ck.read_vec3()?;
                            let diffuse_power = ck.read_f32()?;
                            let on = ck.read_bool()?;
                            let range = [ck.read_f32()?, ck.read_f32()?];
                            let cone = [ck.read_f32()?, ck.read_f32()?];
                            let mode = ck.read_u32()?;
                            let sector_count = ck.read_i32()?;
                            if sector_count < 0 || (sector_count as usize) > ck.size() / 5 {
                                return Err(DiffDataError::InvalidSectorCount);
                            }
                            let mut sector_names = Vec::with_capacity(sector_count as usize);
                            for _ in 0..sector_count {
                                sector_names.push(ck.read_nul_string()?);
                            }
                            let config = DiffLightConfig {
                                light_type,
                                diffuse,
                                diffuse_power,
                                on,
                                range,
                                cone,
                                mode,
                                sector_names,
                            };
                            backend.apply_light_config(frm, &config);
                            for sector_name in &config.sector_names {
                                if let Some(sector) = backend.find_frame(sector_name, true) {
                                    backend.sector_add_light(sector, frm);
                                }
                            }
                            backend.frame_update(frm);
                        }
                        _ => {}
                    }
                    Ok(())
                })();
                if let Err(err) = configure_result {
                    if created {
                        backend.frame_release(frm);
                    }
                    return Err(err);
                }

                last_frame = Some(frm);
                state.diff_frames.push(frm);
                backend.scene_add_frame(frm);
                if created {
                    backend.frame_release(frm);
                }
            }
            CT_DIFF_FRAME_ACTOR => {
                if let Some(frm) = last_frame {
                    let file_type = ck.read_i32()?;
                    let act_type = if file_type == ACTOR_TYPE_PLAYER as i32 {
                        ACTOR_TYPE_ENTITY as i32
                    } else {
                        file_type
                    };
                    if let Some(act) = backend.create_actor(act_type) {
                        if backend.actor_init(act, frm) {
                            let consumed = backend.actor_load_data(
                                act,
                                file_type == ACTOR_TYPE_PLAYER as i32,
                                ck.remaining_slice(),
                            );
                            if consumed > ck.size() {
                                backend.actor_release(act);
                                return Err(DiffDataError::ActorLoadOverflow);
                            }
                            if let Err(err) = ck.advance(consumed) {
                                backend.actor_release(act);
                                return Err(err);
                            }
                            backend.set_frame_actor(frm, act);
                            backend.actor_game_init(act);
                            state.active_actors.push(act);
                            backend.mission_add_actor(act, true);
                            backend.actor_set_not_saved(act, true);
                        } else {
                            backend.actor_release(act);
                        }
                    }
                }
            }
            CT_DIFF_ACTOR => {
                let frame_name = ck.read_len_string()?;
                if let Some(frame) = backend.find_frame(&frame_name, false) {
                    if !backend.frame_has_actor(frame) {
                        let act_type = ck.read_i32()?;
                        if let Some(act) = backend.create_actor(act_type) {
                            if backend.actor_init(act, frame) {
                                backend.set_frame_actor(frame, act);
                                backend.actor_game_init(act);
                                state.active_actors.push(act);
                                backend.mission_add_actor(act, true);
                                state.diff_actors.push(act);
                                backend.actor_set_not_saved(act, true);
                            } else {
                                backend.actor_release(act);
                            }
                        }
                    }
                }
            }
            CT_DIFF_PROGRAMS => {
                while ck.size() > 0 {
                    let Some((program, consumed)) =
                        backend.load_program_from_chunk(ck.remaining_slice())
                    else {
                        return Err(DiffDataError::ProgramLoadNoProgress);
                    };
                    if consumed == 0 || consumed > ck.size() {
                        return Err(DiffDataError::ProgramLoadNoProgress);
                    }
                    ck.advance(consumed)?;
                    state.diff_programs.push(program);
                }
            }
            _ => {}
        }
        ck.descend();
    }
    ck.descend();
    Ok(true)
}

/// Intern-load handshake flags (`game.h:520-521`, `intern_load` /
/// `intern_loaded`).
///
/// Working name; no outline GAME entry is claimed. Reason: `ResetIntern`
/// (`game.h:829-833` at pin 113b5b6) is inline-only, so there is no
/// out-of-line RVA to pin. The mission opener and the `Init`/`DoneIntern`
/// swap stay with their owners; only the two stored flags are owned here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InternLoadFlags {
    pub intern_load: bool,
    pub intern_loaded: bool,
}

/// Working-name fragment of `C_game::ResetIntern` (`game.h:829-833`):
/// `intern_load = true`, `intern_loaded = false`. No function credit is
/// taken; the inline has no outline GAME entry.
pub fn reset_intern_flags(flags: &mut InternLoadFlags) {
    flags.intern_load = true;
    flags.intern_loaded = false;
}

/// Working-name fragment of `C_game::Init` (`game.cpp:269-271` at pin
/// 113b5b6): `score_on = false`, the `ScoreSetOn(false)` HUD effect, then
/// `score = 0` with no further HUD write because the switch is off. No
/// outline GAME entry is claimed for this fragment; no function credit is
/// taken. The occupied `Init` entry (GAME 0x5a0810, RVA 0x1a0810) keeps its
/// existing port.
pub fn game_init_score_reset(state: &mut ScoreState, hud: &mut impl HudBonusBackend) {
    score_set_on(state, false, hud);
    state.score = 0;
}

/// One `C_game::S_stop_sounds` record (`game.h:236-243`, 0x14 bytes): a sound
/// `PauseAllSounds` turned off, which `PlayAllSounds` restores. The sound is
/// the borrowed I3D_sound frame identity; the record never owns it, so
/// clearing the list releases nothing (the native `clear` frees only the
/// vector storage). Member names are mafia-re's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StoppedSound {
    pub sound: crate::frame_sound::SoundKey,
    pub volume: f32,
    pub volume_out: f32,
    pub looped: bool,
    pub time: u32,
}

/// Identity of one shadow-name buffer held by [`ShadowNameBuffers`]. Ids are
/// issued once per owner and never reused (no release is ported yet), so a
/// stale id cannot alias a later buffer.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ShadowNameBufferId(u32);

/// Owner of the shadow-name buffers `C_game::AddFrameForShadow` allocates
/// (`new char[Max(SHADOW_NAME_SIZE, strlen + 1)]`, mafia-re
/// game/mission/game.cpp:3677-3684 at pin fe7e746). `free_shadow_names`
/// only lists borrowed ids: `DelFrameForShadow` pushes a buffer's pointer
/// (game.cpp:3753-3756), `Done` deletes through the list (game.cpp:1432-1434),
/// and `Init`'s `clear()` drops the pointers without deleting the buffers.
/// Buffers whose ids `Init` dropped are unreachable natively; here they stay
/// alive in this owner, which is the only place that frees them.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ShadowNameBuffers {
    buffers: Vec<Box<[u8]>>,
}

impl ShadowNameBuffers {
    /// Take ownership of one name buffer and return its identity.
    pub fn allocate(&mut self, buffer: Box<[u8]>) -> ShadowNameBufferId {
        let id = ShadowNameBufferId(
            u32::try_from(self.buffers.len()).expect("shadow-name buffer ids exhausted"),
        );
        self.buffers.push(buffer);
        id
    }

    /// The live buffer behind `id`, when this owner issued it.
    pub fn get(&self, id: ShadowNameBufferId) -> Option<&[u8]> {
        self.buffers.get(id.0 as usize).map(|buffer| &buffer[..])
    }

    /// Number of buffers this owner keeps alive.
    pub fn live_count(&self) -> usize {
        self.buffers.len()
    }
}

/// The `C_game` vectors the reached `Init` prefix empties, held as the single
/// owner of each (`game.h`, pin fe7e746): `stop_sounds` (+0x2d4),
/// `paused_i_shows` (+0x2e4, signed IShow ids), `free_shadow_names` (+0x3674,
/// ids of spare name buffers owned by [`ShadowNameBuffers`]) and
/// `unknown_140` (+0x140, actors). Their writers (`PauseAllSounds`,
/// `DelFrameForShadow`, the `unknown_140` producers) are not ported yet, so
/// a new session holds them empty; `Init` still performs every clear, and
/// none of them releases what the entries name. `shadow_temp` is the
/// exception: it owns its shadows, which `DoneIntern` releases.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GameInitLists {
    /// `C_blood_manager` (+0x2d90): the authoritative active-stain list,
    /// not the (unported) stain allocations.
    pub blood_manager: BloodManager,
    /// `frame_placements` (+0x0): saved state of borrowed live frames.
    /// `AddFramePlacement` and `Done` restoration remain unported.
    pub frame_placements: Vec<SavedFramePlacement>,
    /// `hidden_frames` (+0x10): borrowed frames. Init does not turn them on.
    pub hidden_frames: Vec<crate::script_scheduler::FrameReferenceId>,
    /// `created_frames` (+0x20): borrowed frames. Init neither unlinks nor
    /// releases them; those operations belong to Done, not this clear.
    pub created_frames: Vec<crate::script_scheduler::FrameReferenceId>,
    /// `diff_frames` (+0x2adc): borrowed live-owner identities. Init drops
    /// references without releasing the frames.
    pub diff_frames: Vec<crate::script_scheduler::FrameReferenceId>,
    /// `diff_actors` (+0x2aec): borrowed actor incarnations, not allocations.
    pub diff_actors: Vec<crate::script_scheduler::ActorReferenceId>,
    pub stop_sounds: Vec<StoppedSound>,
    pub paused_i_shows: Vec<i32>,
    pub free_shadow_names: Vec<ShadowNameBufferId>,
    pub unknown_140: Vec<ActorId>,
    /// `death_actors` (+0x2ee4, declared `std::vector<uint>`): borrowed
    /// `C_actor*` identities, as its writer `DeathActorAdd` and its consumer
    /// `DeathActorProcess` use them; the actors stay with their owner.
    pub death_actors: Vec<ActorId>,
    /// `i_show_fades` (+0x2f28), in the existing `S_i_show_fade` projection.
    pub i_show_fades: Vec<crate::ishow_renderer::CGameIshowFade>,
    /// `enemy_talks` (+0x2f40).
    pub enemy_talks: Vec<EnemyTalk>,
    /// `find_actors` (+0x2f7c).
    pub find_actors: Vec<FindActor>,
    /// `film_music_streams` (+0x2fc4), IShow ids.
    pub film_music_streams: Vec<i32>,
    /// `npc_kill_events` (+0x2d68).
    pub npc_kill_events: Vec<NpcKillEvent>,
    /// `lightness` (+0x150), the owned entries `LightnessClear` deletes.
    pub lightness: Vec<LightnessEntry>,
    /// Live `S_lightness` entries owned by [`lightness_add_live`] /
    /// [`lightness_del_live`] (GAME `0x5b5450` / `0x5b56f0`).
    pub live_lightness: Vec<LiveLightnessEntry>,
    /// `invisible_actors` (+0x17c).
    pub invisible_actors: Vec<InvisibleActor>,
    /// `boxes` (+0x2e80, `std::vector<S_box_placement*>`): borrowed
    /// identities of the boxes the scripts place. `Done` takes each box out
    /// through `BoxPlacementDel`; `Init`'s `clear()` drops the pointers only.
    pub boxes: Vec<BoxPlacementRef>,
    /// `box_dests` (+0x2e90). Each destination borrows its scene frame.
    pub box_dests: Vec<BoxDestRef>,
    /// The game's single drop action, shared by carried and script-moved boxes.
    pub(crate) box_dest_object: Option<crate::using_object::UsingObjectRecord>,
    /// A frame's former mission actor waits for the script lease to return
    /// before InvalidateActor, GameDone and Release can run.
    pub(crate) removed_box_actors: Vec<crate::script_scheduler::ActorReferenceId>,
    pub(crate) interrupted_box_actor: Option<crate::script_scheduler::ActorReferenceId>,
    /// A failed pickup/drop can already have moved a model or released a clip.
    pub(crate) interrupted_box_action: Option<crate::using_object::UsingObjectId>,
    /// `box_placement_temp` (+0x30, `std::vector<S_box_placement_temp>`):
    /// the trivially-destructible records `BoxPlacement_SaveInfo` keeps.
    pub box_placement_temp: Vec<BoxPlacementTemp>,
    /// `hydrants` (+0x2c4): the hydrants' particles and frames, which
    /// `DelAllHydrants` destroys and releases. `AddHydrant` is unported, so
    /// the session holds none.
    pub hydrants: Vec<HydrantEntry>,
    /// `driver_men` (+0x2d78, `std::vector<S_driver_man>`), the list
    /// [`del_driver_man`] walks: borrowed identities; `Init`'s `clear()`
    /// releases nothing.
    pub driver_men: Vec<DriverManEntry>,
    /// `shadow_items` (+0x290) and `car_shadow_items` (+0x2a0), in the
    /// `S_shadow_item` projection; `Init`'s `clear()` releases nothing.
    pub shadow_items: Vec<ShadowItem>,
    pub car_shadow_items: Vec<ShadowItem>,
    /// Live `S_shadow_item` entries (`type1 == 0` humans vs `type1 != 0` cars)
    /// owned by [`add_frame_for_shadow_live`] / [`set_frame_for_shadow_live`] /
    /// [`del_frame_for_shadow_live`] and released via
    /// [`drain_shadow_items_for_disposal`].
    pub live_shadow_items: Vec<LiveShadowItem>,
    pub live_car_shadow_items: Vec<LiveShadowItem>,
    /// `shadow_temp` (+0x280, `std::vector<S_shadow_temp>`): the shadows
    /// `AddShadowModel` opens and owns (one creator reference each) until
    /// `DoneIntern` releases them; `SetupShadow` duplicates from them.
    pub shadow_temp: Vec<ShadowTemplateEntry>,
}

impl GameInitLists {
    /// `Init`'s `shadow_items.clear(); car_shadow_items.clear()` (GAME
    /// 0x5a14e9-0x5a153c, game.cpp:510-511): two erase(begin, end)
    /// sequences; the frames, models and names the items borrow stay put.
    pub fn init_shadow_items_clear(&mut self) {
        self.shadow_items.clear();
        self.car_shadow_items.clear();
        self.live_shadow_items.clear();
        self.live_car_shadow_items.clear();
    }

    /// The box-placement clears that open `Init`'s `EffectsStart` span,
    /// GAME 0x5a0cbd-0x5a0d34 (`game.cpp:342-344` at pin fe7e746): three
    /// inline `erase(begin, end)` sequences over `boxes` (+0x2e80, move
    /// helper 0x564750), `box_dests` (+0x2e90, same helper) and
    /// `box_placement_temp` (+0x30, move helper 0x5bc870), each followed by
    /// the range-destroy call 0x4d2040 and the store of the new end into
    /// the vector's `last` (+0x8). No `delete` runs: the
    /// pointees of `boxes` stay with their live owners and
    /// the temporary records are trivial. Working name, no function credit.
    pub fn init_box_placement_clear(&mut self) {
        self.boxes.clear();
        self.box_dests.clear();
        self.box_placement_temp.clear();
    }

    /// The four operations at GAME 0x5a0dea-0x5a0e4f inside `C_game::Init`
    /// (RVA 0x1a0dea-0x1a0e4f; game.cpp:357-360 at pin fe7e746):
    /// `blood_manager.GameInit`, then the placement, hidden and created
    /// vector clears. The native move helpers 0x5bc840/0x564750 copy
    /// 0x34-byte records/4-byte pointers; the destroy helper 0x4d2040
    /// is empty. All four clears retain capacity, with no pointee access,
    /// release, delete, unlink, state restoration or SetOn.
    /// This is a working-name fragment, not completion of GameInit.
    pub fn init_blood_and_frame_pools(&mut self) {
        clear_blood_and_frame_pools(self);
    }
}

/// `C_blood_manager`'s active `C_blood*` vector (C_blood.h, pin fe7e746).
/// AddBlood, Tick and GameDone, including the stain allocation owner, are
/// unported. Clearing this list must not stand in for their operations.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BloodManager {
    pub bloods: Vec<BloodRef>,
}

impl BloodManager {
    /// `C_blood_manager::GameInit`, GAME 0x412020 (RVA 0x12020;
    /// game/actors/C_blood.cpp:39 at pin fe7e746): clear the pointer vector
    /// only. Unlike GameDone (0x412050), it does not delete any stains.
    pub fn game_init(&mut self) {
        self.bloods.clear();
    }
}

/// A borrowed stain identity, not a native address or a stain object.
/// The host identity and owner discriminator grant no access to the
/// allocation. Runtime identity creation/validation stays with the unported
/// stain owner; only synthetic fixtures can currently create one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BloodRef(u32, u64);

#[cfg(test)]
impl BloodRef {
    pub(crate) const fn staged(identity: u32, owner: u64) -> Self {
        Self(identity, owner)
    }
}

/// Full value projection of `C_game::S_frame_placement` (game.h:345-353
/// at pin fe7e746), separate from the legacy marker [`FramePlacement`].
/// Native PC records occupy 0x34 bytes (move helper GAME 0x5bc840), but
/// this host projection is not a native-layout overlay. Frames and parent
/// are borrowed owner-scoped identities; the saved scalars stay f32 and
/// quaternion components retain native x/y/z/s order without normalization.
/// Scripted world items also save their original model placements here.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SavedFramePlacement {
    frame: crate::script_scheduler::FrameReferenceId,
    pos: [f32; 3],
    rot: [f32; 4],
    scale: [f32; 3],
    parent: Option<crate::script_scheduler::FrameReferenceId>,
    on: bool,
}

impl SavedFramePlacement {
    pub fn frame(&self) -> crate::script_scheduler::FrameReferenceId {
        self.frame
    }
    pub fn pos(&self) -> [f32; 3] {
        self.pos
    }
    pub fn rot(&self) -> [f32; 4] {
        self.rot
    }
    pub fn scale(&self) -> [f32; 3] {
        self.scale
    }
    pub fn parent(&self) -> Option<crate::script_scheduler::FrameReferenceId> {
        self.parent
    }
    pub fn on(&self) -> bool {
        self.on
    }
}

impl SavedFramePlacement {
    pub(crate) const fn new(
        frame: crate::script_scheduler::FrameReferenceId,
        pos: [f32; 3],
        rot: [f32; 4],
        scale: [f32; 3],
        parent: Option<crate::script_scheduler::FrameReferenceId>,
        on: bool,
    ) -> Self {
        Self {
            frame,
            pos,
            rot,
            scale,
            parent,
            on,
        }
    }
}

trait BloodAndFramePoolLists {
    fn blood_manager(&mut self) -> &mut BloodManager;
    fn frame_placements(&mut self) -> &mut Vec<SavedFramePlacement>;
    fn hidden_frames(&mut self) -> &mut Vec<crate::script_scheduler::FrameReferenceId>;
    fn created_frames(&mut self) -> &mut Vec<crate::script_scheduler::FrameReferenceId>;
}

impl BloodAndFramePoolLists for GameInitLists {
    fn blood_manager(&mut self) -> &mut BloodManager {
        &mut self.blood_manager
    }
    fn frame_placements(&mut self) -> &mut Vec<SavedFramePlacement> {
        &mut self.frame_placements
    }
    fn hidden_frames(&mut self) -> &mut Vec<crate::script_scheduler::FrameReferenceId> {
        &mut self.hidden_frames
    }
    fn created_frames(&mut self) -> &mut Vec<crate::script_scheduler::FrameReferenceId> {
        &mut self.created_frames
    }
}

fn clear_blood_and_frame_pools(lists: &mut impl BloodAndFramePoolLists) {
    lists.blood_manager().game_init();
    lists.frame_placements().clear();
    lists.hidden_frames().clear();
    lists.created_frames().clear();
}

/// One placement of one frame. Removing and replacing the box retires
/// the old collision and action even if the frame itself stays alive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BoxPlacementRef {
    frame: crate::script_scheduler::FrameReferenceId,
    generation: u64,
}

impl BoxPlacementRef {
    pub(crate) fn new(frame: crate::script_scheduler::FrameReferenceId) -> Self {
        Self {
            frame,
            generation: crate::frame_lookup::incarnation(),
        }
    }

    pub fn frame(self) -> crate::script_scheduler::FrameReferenceId {
        self.frame
    }

    /// Deliberately lacks an allocation in the live world.
    #[cfg(test)]
    pub(crate) const fn staged(identity: u32) -> Self {
        Self {
            frame: crate::script_scheduler::FrameReferenceId::from_existing(identity),
            generation: 0,
        }
    }
}

/// mafia-re 2a0d9f5 game/mission/game.h:340-361. The grid and action
/// list borrow this allocation by the same handle as the game's list.
#[derive(Debug)]
pub(crate) struct LiveBoxPlacement {
    pub(crate) id: i32,
    pub(crate) on: bool,
    pub(crate) coll: crate::game_collision::DynamicCollisionObject,
    pub(crate) inverse: crate::native_transform::SMatrix,
    pub(crate) action: Option<crate::using_object::UsingObjectRecord>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BoxDestRef {
    pub(crate) frame: crate::script_scheduler::FrameReferenceId,
    pub(crate) id: i32,
}

impl BoxDestRef {
    pub fn frame(self) -> crate::script_scheduler::FrameReferenceId {
        self.frame
    }

    pub fn id(self) -> i32 {
        self.id
    }

    #[cfg(test)]
    pub(crate) const fn staged(identity: u32) -> Self {
        Self {
            frame: crate::script_scheduler::FrameReferenceId::from_existing(identity),
            id: 0,
        }
    }
}

/// `C_game::S_box_placement_temp` (mafia-re game/mission/game.h:173-179 at
/// pin fe7e746, member names mafia-re's): where a box was when
/// `BoxPlacement_SaveInfo` (GAME 0x5b36b0) kept it. The frames are borrowed;
/// `parent` is `None` for a native NULL `GetParent()`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxPlacementTemp {
    frame: crate::script_scheduler::FrameReferenceId,
    parent: Option<crate::script_scheduler::FrameReferenceId>,
    /// +0x8, the local position.
    pos: [f32; 3],
    /// +0x14, the local direction.
    dir: [f32; 3],
}

impl BoxPlacementTemp {
    pub fn frame(&self) -> crate::script_scheduler::FrameReferenceId {
        self.frame
    }
    pub fn parent(&self) -> Option<crate::script_scheduler::FrameReferenceId> {
        self.parent
    }
    pub fn pos(&self) -> [f32; 3] {
        self.pos
    }
    pub fn dir(&self) -> [f32; 3] {
        self.dir
    }

    #[cfg(test)]
    pub(crate) const fn staged(
        frame: crate::script_scheduler::FrameReferenceId,
        parent: Option<crate::script_scheduler::FrameReferenceId>,
        pos: [f32; 3],
        dir: [f32; 3],
    ) -> Self {
        Self::new(frame, parent, pos, dir)
    }

    pub(crate) const fn new(
        frame: crate::script_scheduler::FrameReferenceId,
        parent: Option<crate::script_scheduler::FrameReferenceId>,
        pos: [f32; 3],
        dir: [f32; 3],
    ) -> Self {
        Self {
            frame,
            parent,
            pos,
            dir,
        }
    }
}

/// `C_game::S_invisible_actor` (mafia-re game/mission/game.h:182-186 at pin
/// fe7e746, member names mafia-re's): a borrowed actor and the
/// `game_frames` value when `Tick` last changed its state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvisibleActor {
    pub actor: ActorId,
    pub frame: u32,
}

/// C_game::sound_arena. Init, SoundEmit and InvalidateActor share this
/// ring (mafia-re 2a0d9f5 game/tools.cpp:855-936, game/tools.h:197-226).
pub use crate::game_tail_helpers::SoundArena;

impl SoundArena {
    /// Whether every member holds its `Init` zero.
    pub fn is_cleared(&self) -> bool {
        *self == Self::default()
    }

    /// Stage a nonempty ring before testing the game's Init reset.
    #[cfg(test)]
    pub(crate) fn stage(&mut self, id: u8, last: usize, next_clear: u32) {
        for sound in &mut self.sounds {
            sound.id = u32::from(id);
        }
        self.last = last;
        self.next_clear = next_clear;
    }
}

/// `C_game::S_enemy_talk` (mafia-re game/mission/game.h:291-295 at pin
/// fe7e746, member names mafia-re's): a borrowed human and its
/// dubbing channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnemyTalk {
    pub human: ActorId,
    pub chanel: i32,
}

/// `C_game::S_find_actor` (game.h:298-303): a program handle (the same
/// opaque handle the inline event setters store), its register and the
/// awaited actor id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FindActor {
    pub program: u32,
    pub reg: i32,
    pub id: u32,
}

/// Owner of the `mafiaIndicators` HUD global (GAME 0x6bf980, the `ECX` both
/// tail calls of `ScoreSetOn` load) for the `BonusSetCount` sink.
impl HudBonusBackend for crate::indicators::IndicatorsState {
    fn bonus_set_count(&mut self, count: i32) {
        crate::indicators::IndicatorsState::bonus_set_count(self, count);
    }
}

/// Tick counters cleared by `C_game::Init` (`game.h:411-415`,
/// `game_time` / `game_frames` / `init_frames`).
///
/// Working name; no outline GAME entry is claimed. Reason: pure fragment of
/// the occupied `Init` body (`game.cpp:297-299`), which keeps its existing
/// port. No function credit is taken.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GameTimeCounters {
    pub game_time: i32,
    pub game_frames: i32,
    pub init_frames: u32,
}

/// Working-name fragment of `C_game::Init` (`game.cpp:297-299`):
/// `game_time = 0`, `game_frames = 0`, `init_frames = 0`. No function credit
/// is taken.
pub fn game_init_time_clear(counters: &mut GameTimeCounters) {
    counters.game_time = 0;
    counters.game_frames = 0;
    counters.init_frames = 0;
}

/// End-of-mission flags cleared by `C_game::Init` (`game.h:304`,
/// `mission_end`; `game.h:455`, `game_done`; `game.h:390`,
/// `growing_projectors`).
///
/// Working name; no outline GAME entry is claimed. Reason: pure fragment of
/// the occupied `Init` body (`game.cpp:294-296`). No function credit is
/// taken.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MissionEndFlags {
    pub game_done: bool,
    pub mission_end: i32,
    pub growing_projectors: i32,
}

/// Working-name fragment of `C_game::Init` (`game.cpp:294-296`):
/// `game_done = false`, `mission_end = 0`, `growing_projectors = 0`. No
/// function credit is taken.
pub fn game_init_mission_end_clear(flags: &mut MissionEndFlags) {
    flags.game_done = false;
    flags.mission_end = 0;
    flags.growing_projectors = 0;
}

/// Working-name fragment of `C_game::Init` (`game.cpp:273`):
/// `heal_cheat = true`. No outline GAME entry is claimed for this single
/// scalar store; no function credit is taken.
pub fn game_init_heal_cheat() -> bool {
    true
}

/// `C_game::Init` death-fade timeout (`game.cpp:275` at pin 113b5b6,
/// `death_fade_time = 7000`, `game.h:501`). Working-name constant; the
/// store itself has no outline GAME entry, so no RVA is claimed.
pub const GAME_INIT_DEATH_FADE_TIME: i32 = 7000;

/// Working-name fragment of `C_game::Init` (`game.cpp:275`): returns the
/// `death_fade_time` value `Init` stores. No function credit is taken.
pub fn game_init_death_fade_time() -> i32 {
    GAME_INIT_DEATH_FADE_TIME
}

/// Cheat input state cleared by `C_game::Init` (`game.h:467-468`:
/// `cheat_keys[0x20]` / `cheats`).
///
/// Working name; no outline GAME entry is claimed. Reason: pure fragment of
/// the occupied `Init` body (`game.cpp:292-293`). No function credit is
/// taken.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CheatKeysState {
    pub keys: [u8; 32],
    pub cheats: u32,
}

/// Working-name fragment of `C_game::Init` (`game.cpp:292-293`):
/// `strcpy(cheat_keys, "")` then `cheats = 0`. `strcpy` only guarantees
/// `keys[0] == 0`, so the reset stores `0` at index 0 and leaves the
/// remaining bytes untouched, exactly like the original. No function credit
/// is taken.
pub fn game_init_cheats_reset(state: &mut CheatKeysState) {
    state.keys[0] = 0;
    state.cheats = 0;
}

/// Working-name fragment of `C_game::Init` (`game.cpp:300-305`):
/// `race6_state = RACE6_STATE_NONE` and the four timeout/player script
/// programs back to NULL, leaving the paired event words untouched (the
/// original stores only the program pointers here). No outline GAME entry
/// is claimed for this fragment; no function credit is taken.
pub fn reset_race6_and_timeout_events(state: &mut GameInlineState) {
    let (_, timeout_event) = state.timeout_event();
    state.set_timeout_event(0, timeout_event);
    let (_, fire_event) = state.player_fire_event();
    state.set_player_fire_event(0, fire_event);
    let (_, horn_event) = state.player_horn_event();
    state.set_player_horn_event(0, horn_event);
    let (_, wfall_event) = state.player_wfall_event();
    state.set_player_wfall_event(0, wfall_event);
    state.set_race6_state(false);
}

/// Working-name fragment of `C_game::Init` (`game.cpp:259`):
/// `weather_buffer = -1`. The scene-driven `weather_on` / `weather_count`
/// reads stay with the scene owner; only the buffer staging through the
/// existing [`GameInlineState::set_weather_buffer`] is owned here. No
/// outline GAME entry is claimed; no function credit is taken.
pub fn game_init_weather_buffer_reset(state: &mut GameInlineState) {
    state.set_weather_buffer(-1);
}

/// Working-name fragment of `C_game::Init` (`game.cpp:306`):
/// `death_actors.clear()`. The actor owner stays with the caller, which
/// passes the staged `uint` list. No outline GAME entry is claimed for this
/// fragment; no function credit is taken.
pub fn clear_death_actors(actors: &mut Vec<u32>) {
    actors.clear();
}

/// Working-name fragment of `C_game::Init` (`game.cpp:307-308`):
/// `light_cache.clear()` with `light_cache_time = -1`. Frames stay opaque
/// handles for the scene owner. No outline GAME entry is claimed for this
/// fragment; no function credit is taken.
pub fn clear_light_cache(cache: &mut Vec<FrameId>, cache_time: &mut i32) {
    cache.clear();
    *cache_time = -1;
}

/// FUNCTION: GAME RVA 0x178c60, VA 0x578c60 (`game/actors/C_human.cpp:4492-4533`
/// at pin 113b5b6, `C_human::IsPossibleColl`): whether the actor at `pos`
/// moving by `dir` runs into this human.
///
/// The human is a sphere of `radius + 0.7` around the chest
/// (`human_pos.y + 1.0`) swept by a tenth of `human_dir`; the function
/// reports the first-meet fraction in `dist` (`0` where they already meet)
/// and the human as the collider. The unused `C_actor *act` parameter of the
/// original has no effect and is not modeled. The `car` early-out (non-NULL
/// car refuses the collision without touching `dist`) arrives as `in_car`;
/// with `in_car` the function returns `None` meaning "return false, leave
/// `dist` unwritten". Otherwise it returns `Some((dist, hit))` where `hit`
/// is the original `t >= 0.0f` return.
///
/// Verified in reference: `game/actors/C_human.cpp` belongs to Game.exe and
/// the marker is `// FUNCTION: GAME 0x578c60` (code, not a data offset and
/// not another binary). RVA `0x178c60` = `0x578c60 - 0x400000`; VA
/// `0x400000 + 0x178c60` = `0x578c60`. The RVA appears in neither
/// `docs/rewrite-overlay.json` nor `docs/progress.json`. No original-runtime
/// validation is claimed.
pub fn is_possible_coll(
    in_car: bool,
    human_dir: [f32; 3],
    human_pos: [f32; 3],
    pos: [f32; 3],
    dir: [f32; 3],
    radius: f32,
) -> Option<(f32, bool)> {
    if in_car {
        return None;
    }
    let step = [human_dir[0] * 0.1, human_dir[1] * 0.1, human_dir[2] * 0.1];
    let center = [human_pos[0], human_pos[1] + 1.0, human_pos[2]];
    let a = [center[0] - pos[0], center[1] - pos[1], center[2] - pos[2]];
    let b = [step[0] - dir[0], step[1] - dir[1], step[2] - dir[2]];
    let r = radius + 0.7;
    let c = a[0] * a[0] + a[1] * a[1] + a[2] * a[2];
    let r2 = r * r;
    let t = if c <= r2 {
        0.0
    } else {
        let aa = b[0] * b[0] + b[1] * b[1] + b[2] * b[2];
        if aa <= 0.0 {
            -1.0
        } else {
            let bb = (b[0] * a[0] + b[1] * a[1] + b[2] * a[2]) * 2.0;
            let disc = bb * bb - (c - r2) * aa * 4.0;
            if disc < 0.0 {
                disc
            } else {
                // The original calls the double-precision CRT sqrt before
                // narrowing to the `float s` local; avoid changing that
                // conversion boundary into a host single-precision intrinsic.
                let s = f64::from(disc).sqrt() as f32;
                let inv = 1.0 / (aa * 2.0);
                let t1 = (s - bb) * inv;
                let mut t = (-bb - s) * inv;
                if t1 < t {
                    t = t1;
                }
                t
            }
        }
    };
    Some((t, t >= 0.0))
}

/// STUB: GAME RVA 0x16b180, VA 0x56b180 (`game/actors/C_human.cpp:42-48` at
/// pin 113b5b6, `C_human::AddToCutscene`): records the human in the cutscene
/// with record sizes `0x28, 0x2c, 0x38` and returns `true`. The cutscene
/// owner is DEFERRED, so the host reports the boundary instead of inventing
/// cutscene ownership. Explicit unsupported boundary.
///
/// Verified in reference: `game/actors/C_human.cpp` belongs to Game.exe and
/// the marker is `// FUNCTION: GAME 0x56b180` (code, not a data offset and
/// not another binary). RVA `0x16b180` = `0x56b180 - 0x400000`; VA
/// `0x400000 + 0x16b180` = `0x56b180`. The RVA appears in neither
/// `docs/rewrite-overlay.json` nor `docs/progress.json`.
pub const ADD_TO_CUTSCENE_ENTRY: u32 = 0x56b180;

/// Original `C_human::AddToCutscene` stub: always reports the boundary
/// instead of inventing the cutscene owner.
pub fn add_to_cutscene() -> Result<bool, UnwrittenGameEntry> {
    Err(UnwrittenGameEntry::Unsupported {
        entry: ADD_TO_CUTSCENE_ENTRY,
    })
}

/// Native `C_game::TickScreamAreas` entry (GAME RVA 0x1b9390, VA 0x5b9390).
pub const TICK_SCREAM_AREAS_ENTRY: u32 = 0x5b9390;

/// Scene/area/actor backend for [`tick_scream_areas`] (`game.cpp:6889-6926`).
pub trait ScreamAreasTickBackend {
    fn camera_world_pos(&self) -> [f32; 3];
    fn area_check_point(&self, area_frame: FrameId, pos: [f32; 3]) -> bool;
    fn actor_type(&self, actor: ActorId) -> u32;
    fn actor_world_pos(&self, actor: ActorId) -> [f32; 3];
    fn human_set_scream_areas(&mut self, actor: ActorId, ids: u16);
}

/// FUNCTION: GAME RVA 0x1b9390, VA 0x5b9390 (`game.cpp:6888-6926`,
/// `C_game::TickScreamAreas`).
/// Computes the bitwise OR of all `scream_areas` containing the active camera
/// (`1` when in none) and writes it into `*camera_scream_areas`. Then reverse-
/// scans `active_actors`: for each `ACTOR_PLAYER` or `ACTOR_ENTITY`, checks
/// `actor_world_pos + (0, 1, 0)` against `scream_areas` (`1` when in none) and
/// stores the mask via `SetScreamAreas`.
pub fn tick_scream_areas(
    scream_areas: &[ScreamAreaEntry],
    active_actors: &[ActorId],
    camera_scream_areas: &mut u16,
    backend: &mut impl ScreamAreasTickBackend,
) {
    let cam_pos = backend.camera_world_pos();
    let mut none = true;
    let mut cam_ids: u16 = 0;
    for area in scream_areas.iter().rev() {
        if backend.area_check_point(area.frame, cam_pos) {
            cam_ids |= area.id;
            none = false;
        }
    }
    *camera_scream_areas = if none { 1 } else { cam_ids };

    for &actor in active_actors.iter().rev() {
        let actor_type = backend.actor_type(actor);
        if actor_type == ACTOR_TYPE_PLAYER || actor_type == ACTOR_TYPE_ENTITY {
            let mut human_none = true;
            let mut ids: u16 = 0;
            let mut pos = backend.actor_world_pos(actor);
            pos[1] += 1.0f32;
            for area in scream_areas.iter().rev() {
                if backend.area_check_point(area.frame, pos) {
                    human_none = false;
                    ids |= area.id;
                }
            }
            if human_none {
                ids = 1;
            }
            backend.human_set_scream_areas(actor, ids);
        }
    }
}

/// Native `C_game::ItemBlurDelItem` (legacy alias `RemoveDeathHumanFade`) entry
/// (GAME RVA 0x1baa40, VA 0x5baa40).
pub const REMOVE_DEATH_HUMAN_FADE_ENTRY: u32 = 0x5baa40;

/// One `C_game::S_item_blur` record (`game.h:420-430`).
#[derive(Clone, Debug, PartialEq)]
pub struct ItemBlurEntry {
    pub actor: ActorId,
    pub frame: FrameId,
    pub frames: Vec<Option<FrameId>>,
    pub last_pos: [f32; 3],
    pub speed: f32,
    pub on: bool,
    pub spread: f32,
}

/// Frame release sink for [`remove_death_human_fade`] (`game.cpp:7290-7305`).
pub trait ItemBlurReleaseBackend {
    fn release_frame(&mut self, frame: FrameId);
}

/// FUNCTION: GAME RVA 0x1baa40, VA 0x5baa40 (`game.cpp:7289-7305`,
/// `C_game::ItemBlurDelItem`, legacy name `C_game::RemoveDeathHumanFade`).
/// Rejects out-of-range `index`; otherwise releases every present trailing
/// frame copy in reverse order, drops the frame array, and when `remove` is
/// `true` swap-removes the entry from `item_blurs`. Returns `true` when `index`
/// was valid.
pub fn remove_death_human_fade(
    item_blurs: &mut Vec<ItemBlurEntry>,
    index: i32,
    remove: bool,
    backend: &mut impl ItemBlurReleaseBackend,
) -> bool {
    if index < 0 || (index as usize) >= item_blurs.len() {
        return false;
    }
    let idx = index as usize;
    for frame in item_blurs[idx].frames.iter().rev() {
        if let Some(frame_id) = *frame {
            backend.release_frame(frame_id);
        }
    }
    item_blurs[idx].frames.clear();
    if remove {
        item_blurs.swap_remove(idx);
    }
    true
}

/// Native `C_game::AddInvisibleActor` entry (GAME RVA 0x1b7f70, VA 0x5b7f70).
pub const ADD_INVISIBLE_ACTOR_ENTRY: u32 = 0x5b7f70;

/// FUNCTION: GAME RVA 0x1b7f70, VA 0x5b7f70 (`game.cpp:6522-6536`,
/// `C_game::AddInvisibleActor`).
/// Ignores `None` or already-listed actors (reverse scan); otherwise appends
/// `InvisibleActor { actor, frame: 0 }` and returns `true`.
pub fn add_invisible_actor(
    invisible_actors: &mut Vec<InvisibleActor>,
    actor: Option<ActorId>,
) -> bool {
    let Some(actor) = actor else {
        return false;
    };
    for existing in invisible_actors.iter().rev() {
        if existing.actor == actor {
            return false;
        }
    }
    invisible_actors.push(InvisibleActor { actor, frame: 0 });
    true
}

/// Deferred actor-register resolver for [`find_actors_vect`] (`game.cpp:6541-6549`).
pub trait FindActorsVectBackend {
    fn find_actor_later(&mut self, program: u32, reg: i32, id: u32);
}

/// Native `C_game::FindActorsVect` entry (GAME RVA 0x1b8150, VA 0x5b8150).
pub const FIND_ACTORS_VECT_ENTRY: u32 = 0x5b8150;

/// FUNCTION: GAME RVA 0x1b8150, VA 0x5b8150 (`game.cpp:6540-6549`,
/// `C_game::FindActorsVect`).
/// Reverse-walks `find_actors`, calls `FindActorLater(reg, id)` for each entry
/// with a non-zero program handle, and clears `find_actors`. Returns the count
/// of dispatched entries.
pub fn find_actors_vect(
    find_actors: &mut Vec<FindActor>,
    backend: &mut impl FindActorsVectBackend,
) -> usize {
    let mut resolved = 0;
    for entry in find_actors.iter().rev() {
        if entry.program != 0 {
            backend.find_actor_later(entry.program, entry.reg, entry.id);
            resolved += 1;
        }
    }
    find_actors.clear();
    resolved
}

/// Native `C_game::AddCutsceneParticle` entry (GAME RVA 0x1b81e0, VA 0x5b81e0).
pub const ADD_CUTSCENE_PARTICLE_ENTRY: u32 = 0x5b81e0;

/// FUNCTION: GAME RVA 0x1b81e0, VA 0x5b81e0 (`game.cpp:6552-6556`,
/// `C_game::AddCutsceneParticle`).
/// Appends `particle` to `cutscene_particles`.
pub fn add_cutscene_particle(cutscene_particles: &mut Vec<i32>, particle: i32) {
    cutscene_particles.push(particle);
}

/// Particle destruction sink for [`destroy_cutscene_particles`] (`game.cpp:6560-6566`).
pub trait CutsceneParticlesBackend {
    fn destroy_particle(&mut self, particle: i32);
}

/// Native `C_game::DestroyCutsceneParticles` entry (GAME RVA 0x1b8390, VA 0x5b8390).
pub const DESTROY_CUTSCENE_PARTICLES_ENTRY: u32 = 0x5b8390;

/// FUNCTION: GAME RVA 0x1b8390, VA 0x5b8390 (`game.cpp:6559-6566`,
/// `C_game::DestroyCutsceneParticles`).
/// Destroys every particle in forward order (`begin()` to `end()`) and clears
/// `cutscene_particles`. Returns the number of destroyed particles.
pub fn destroy_cutscene_particles(
    cutscene_particles: &mut Vec<i32>,
    backend: &mut impl CutsceneParticlesBackend,
) -> usize {
    let count = cutscene_particles.len();
    for &particle in cutscene_particles.iter() {
        backend.destroy_particle(particle);
    }
    cutscene_particles.clear();
    count
}

/// Native `C_game::AddCreatedFrameToVector` entry (GAME RVA 0x1b8e70, VA 0x5b8e70).
pub const ADD_CREATED_FRAME_TO_VECTOR_ENTRY: u32 = 0x5b8e70;

/// FUNCTION: GAME RVA 0x1b8e70, VA 0x5b8e70 (`game.cpp:6814-6826`,
/// `C_game::AddCreatedFrameToVector`).
/// Returns `false` when `frame` is `None` or already in `created_frames`
/// (reverse scan); otherwise appends `frame` and returns `true`.
pub fn add_created_frame_to_vector(
    created_frames: &mut Vec<FrameId>,
    frame: Option<FrameId>,
) -> bool {
    let Some(frame) = frame else {
        return false;
    };
    for &existing in created_frames.iter().rev() {
        if existing == frame {
            return false;
        }
    }
    created_frames.push(frame);
    true
}

/// FUNCTION: GAME RVA 0x1b9040, VA 0x5b9040 (`game.cpp:6830-6845`,
/// `C_game::DelCreatedFrameToVector`).
/// Returns `false` when `frame` is `None` or absent; otherwise swap-removes
/// the last matching entry from `created_frames` (reverse scan) and returns
/// `true`.
pub fn del_created_frame_to_vector(
    created_frames: &mut Vec<FrameId>,
    frame: Option<FrameId>,
) -> bool {
    let Some(frame) = frame else {
        return false;
    };
    for index in (0..created_frames.len()).rev() {
        if created_frames[index] == frame {
            created_frames.swap_remove(index);
            return true;
        }
    }
    false
}

/// Native `C_game::SetCameraRotRepair` entry (GAME RVA 0x1ba010, VA 0x5ba010).
pub const SET_CAMERA_ROT_REPAIR_ENTRY: u32 = 0x5ba010;

/// Stored camera-rotation repair state (`C_game::camera_rot_repair` +
/// `camera_rot`; `game.h:676-678`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CameraRotRepairState {
    pub camera_rot_repair: bool,
    pub camera_rot: [f32; 4],
}

/// FUNCTION: GAME RVA 0x1ba010, VA 0x5ba010 (`game.cpp:7105-7114`,
/// `C_game::SetCameraRotRepair`).
/// When an active camera rotation is present, sets `camera_rot_repair = true`,
/// stores `camera_rot`, and returns `true`; leaves `state` unchanged and
/// returns `false` when there is no active camera.
pub fn set_camera_rot_repair(
    state: &mut CameraRotRepairState,
    active_camera_rot: Option<[f32; 4]>,
) -> bool {
    let Some(rot) = active_camera_rot else {
        return false;
    };
    state.camera_rot_repair = true;
    state.camera_rot = rot;
    true
}

/// `MAX_CARTRIDGES` / `MAX_SHOTGUN_SHELLS` (`game/mission/game.h:523,526`).
pub const MAX_CARTRIDGES: usize = 100;
pub const MAX_SHOTGUN_SHELLS: usize = 30;

/// Native `C_game::ClearCartridges` entry (GAME RVA 0x1ba080, VA 0x5ba080).
pub const CLEAR_CARTRIDGES_ENTRY: u32 = 0x5ba080;

/// Frame-unlink sink for [`clear_cartridges`] (`game.cpp:7118-7131`).
pub trait ClearCartridgesBackend {
    fn unlink_frame(&mut self, frame: FrameId);
}

/// FUNCTION: GAME RVA 0x1ba080, VA 0x5ba080 (`game.cpp:7117-7131`,
/// `C_game::ClearCartridges`).
/// Unlinks (`LinkTo(NULL, 0)`) every present cartridge frame (up to
/// `MAX_CARTRIDGES = 100`) and then every present shotgun-shell frame (up to
/// `MAX_SHOTGUN_SHELLS = 30`) in forward index order. Returns the count of
/// unlinked frames.
pub fn clear_cartridges(
    cartridges: &[Option<FrameId>],
    shotgun_shells: &[Option<FrameId>],
    backend: &mut impl ClearCartridgesBackend,
) -> usize {
    let mut unlinked = 0;
    for frame in cartridges.iter().take(MAX_CARTRIDGES).flatten() {
        backend.unlink_frame(*frame);
        unlinked += 1;
    }
    for frame in shotgun_shells.iter().take(MAX_SHOTGUN_SHELLS).flatten() {
        backend.unlink_frame(*frame);
        unlinked += 1;
    }
    unlinked
}

/// `SOUNDS_ON` (`game/mission/game.h:693`).
pub const SOUNDS_ON: u32 = 0x7b;

/// Native `C_game::TickCarSoundManager` entry (GAME RVA 0x1ba110, VA 0x5ba110).
pub const TICK_CAR_SOUND_MANAGER_ENTRY: u32 = 0x5ba110;

/// Scene/actor/sound backend for [`tick_car_sound_manager`] (`game.cpp:7156-7194`).
pub trait CarSoundManagerBackend {
    fn camera_world_pos(&self) -> [f32; 3];
    fn actor_type(&self, actor: ActorId) -> u32;
    fn actor_act_state(&self, actor: ActorId) -> i32;
    fn actor_world_pos(&self, actor: ActorId) -> [f32; 3];
    fn car_sounds_enabled(&self, car: ActorId) -> bool;
    fn car_sounds_change(&mut self, car: ActorId, mode: u32);
}

/// FUNCTION: GAME RVA 0x1ba110, VA 0x5ba110 (`game.cpp:7155-7194`,
/// `C_game::TickCarSoundManager`).
/// No-op when `car_sounds < 1`. Collects every `ACTOR_CAR` in `global_actors`
/// (reverse scan) whose state is not `ACTSTATE_NONE`, sorts by squared
/// distance from the camera ascending (`compare_car_snd`), then either enables
/// `SOUNDS_ON` (`0x7b`) on the nearest `car_sounds` cars (`car_sounds_short ==
/// true`) or disables (`0`) sounds on the remaining farther cars (`false`).
pub fn tick_car_sound_manager(
    global_actors: &[ActorId],
    car_sounds: i32,
    car_sounds_short: bool,
    backend: &mut impl CarSoundManagerBackend,
) {
    if car_sounds < 1 {
        return;
    }
    let cam_pos = backend.camera_world_pos();
    let mut cars: Vec<(ActorId, f32)> = Vec::new();
    for &actor in global_actors.iter().rev() {
        if backend.actor_type(actor) == ACTOR_TYPE_CAR
            && backend.actor_act_state(actor) != ACTOR_STATE_NONE
        {
            let diff = sub_vec3(backend.actor_world_pos(actor), cam_pos);
            let dist_sq = dot_vec3(diff, diff);
            cars.push((actor, dist_sq));
        }
    }
    cars.sort_by(|a, b| {
        if a.1 == b.1 {
            core::cmp::Ordering::Equal
        } else if a.1 < b.1 {
            core::cmp::Ordering::Less
        } else {
            core::cmp::Ordering::Greater
        }
    });
    let limit = car_sounds as usize;
    if car_sounds_short {
        for &(car, _) in cars.iter().take(limit) {
            if !backend.car_sounds_enabled(car) {
                backend.car_sounds_change(car, SOUNDS_ON);
            }
        }
    } else {
        for &(car, _) in cars.iter().skip(limit) {
            if backend.car_sounds_enabled(car) {
                backend.car_sounds_change(car, 0);
            }
        }
    }
}

/// STUB: GAME RVA 0x1b5450, VA 0x5b5450 (`game.cpp:4127-4131`,
/// `C_game::LightnessAdd`): unwritten upstream (`StubLog` only). The
/// lightness list and the actor/frame owners stay with their owners
/// (DEFERRED). Explicit unsupported boundary.
///
/// Verified in reference: `game/mission/game.cpp` belongs to Game.exe and
/// the marker is `// STUB: GAME 0x5b5450` (code, not a data offset and not
/// another binary). RVA `0x1b5450` = `0x5b5450 - 0x400000`; VA
/// `0x400000 + 0x1b5450` = `0x5b5450`. The RVA is not taken as a ported
/// entry by `docs/rewrite-overlay.json` or by any Rust symbol in this tree
/// (the frozen `docs/progress.json` inventory row carries no port).
pub const LIGHTNESS_ADD_ENTRY: u32 = 0x5b5450;

/// Original `C_game::LightnessAdd` stub: always reports the boundary
/// instead of inventing lightness ownership.
pub fn lightness_add(
    _actor: ActorId,
    _frame: FrameId,
    _unknown: u16,
    _pos: [f32; 3],
) -> Result<(), UnwrittenGameEntry> {
    Err(UnwrittenGameEntry::Unsupported {
        entry: LIGHTNESS_ADD_ENTRY,
    })
}

/// STUB: GAME RVA 0x1b56f0, VA 0x5b56f0 (`game.cpp:4133-4137`,
/// `C_game::LightnessDel`): unwritten upstream (`StubLog` only). The
/// lightness list stays with its owner (DEFERRED). Explicit unsupported
/// boundary.
///
/// Verified in reference: `game/mission/game.cpp` belongs to Game.exe and
/// the marker is `// STUB: GAME 0x5b56f0` (code, not a data offset and not
/// another binary). RVA `0x1b56f0` = `0x5b56f0 - 0x400000`; VA
/// `0x400000 + 0x1b56f0` = `0x5b56f0`. The RVA is not taken as a ported
/// entry by `docs/rewrite-overlay.json` or by any Rust symbol in this tree
/// (the frozen `docs/progress.json` inventory row carries no port).
pub const LIGHTNESS_DEL_ENTRY: u32 = 0x5b56f0;

/// Original `C_game::LightnessDel` stub: always reports the boundary
/// instead of inventing lightness ownership.
pub fn lightness_del(_frame: FrameId) -> Result<(), UnwrittenGameEntry> {
    Err(UnwrittenGameEntry::Unsupported {
        entry: LIGHTNESS_DEL_ENTRY,
    })
}

/// Native `C_game::DestroyControlSignal` entry (GAME RVA 0x1b7be0, VA 0x5b7be0).
pub const DESTROY_CONTROL_SIGNAL_ENTRY: u32 = 0x5b7be0;

/// One base-cache model instance scanned by [`destroy_control_signal`]
/// (`S_cache_model_inbb`; `game.cpp:6450-6488`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ControlSignalCacheModel {
    pub model: u16,
    pub instance: u16,
    pub visible: bool,
    pub pos: [f32; 3],
}

/// One base-cache block scanned by [`destroy_control_signal`] (`game.cpp:6446-6475`).
#[derive(Clone, Debug, PartialEq)]
pub struct ControlSignalCacheBlock {
    pub active: bool,
    pub models: Vec<ControlSignalCacheModel>,
}

/// Mutable collision header flags passed to [`destroy_control_signal`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ControlSignalColl {
    pub flags: u32,
}

/// Hit payload passed to [`destroy_control_signal`] (`game.cpp:6437`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ControlSignalHitParams {
    pub pos: [f32; 3],
    pub from: [f32; 3],
    pub dir: [f32; 3],
    pub human: Option<ActorId>,
}

/// Crash-actor request emitted by [`destroy_control_signal`] (`game.cpp:6485`).
#[derive(Clone, Debug, PartialEq)]
pub struct ControlSignalCrashRequest {
    pub frame: FrameId,
    pub pos: [f32; 3],
    pub dir: [f32; 3],
    pub speed: f32,
    pub file_name: String,
}

/// Base-cache/crash/police backend for [`destroy_control_signal`] (`game.cpp:6437-6492`).
pub trait DestroyControlSignalBackend {
    fn base_cache_is_open(&self) -> bool;
    fn base_cache_find_model(&self, model: u16, instance: u16) -> Option<(FrameId, String)>;
    fn create_crash_actors(&mut self, request: ControlSignalCrashRequest);
    fn base_cache_destroy_frame(&mut self, block_index: usize, model_index: usize);
    fn police_is_active(&self) -> bool;
    fn police_destroy_signal_mark(&mut self, human: Option<ActorId>);
}

/// FUNCTION: GAME RVA 0x1b7be0, VA 0x5b7be0 (`game.cpp:6436-6492`,
/// `C_game::DestroyControlSignal`).
/// Guards that `coll` is present, has `COLLHF_CONTROL_SIGNAL`, is not
/// `COLLHF_DISABLED`, and that `base_cache` is open. Reverse-scans active
/// blocks, visible models, and `signal_mark_idx` for the nearest sign within
/// 5 m vertically and 10 m horizontally; spawns crash actors along `dir`, marks
/// `coll.flags |= COLLHF_DISABLED`, destroys the base-cache frame, and notifies
/// active police. Returns `true` when a signal was destroyed.
pub fn destroy_control_signal(
    coll: Option<&mut ControlSignalColl>,
    blocks: &[ControlSignalCacheBlock],
    signal_mark_idx: &[u16],
    params: ControlSignalHitParams,
    backend: &mut impl DestroyControlSignalBackend,
) -> bool {
    let Some(coll) = coll else {
        return false;
    };
    if (coll.flags & COLLHF_CONTROL_SIGNAL) == 0 || (coll.flags & COLLHF_DISABLED) != 0 {
        return false;
    }
    if !backend.base_cache_is_open() {
        return false;
    }
    let mut best = f32::MAX;
    let mut found: Option<(usize, usize)> = None;
    for bi in (0..blocks.len()).rev() {
        if !blocks[bi].active {
            continue;
        }
        let models = &blocks[bi].models;
        for mi in (0..models.len()).rev() {
            let model = &models[mi];
            if !model.visible {
                continue;
            }
            for &sig_idx in signal_mark_idx.iter().rev() {
                if model.model == sig_idx && model.visible {
                    let d = sub_vec3(model.pos, params.pos);
                    if d[1] * d[1] < 25.0f32 {
                        let dist = d[0] * d[0] + d[2] * d[2];
                        if dist < best {
                            found = Some((bi, mi));
                            best = dist;
                        }
                    }
                    break;
                }
            }
        }
    }
    if let Some((bi, mi)) = found {
        if best < 100.0f32 {
            let item = blocks[bi].models[mi];
            if let Some((frame, raw_name)) =
                backend.base_cache_find_model(item.model, item.instance)
            {
                let base = raw_name
                    .rsplit('\\')
                    .next()
                    .unwrap_or(&raw_name)
                    .to_string();
                let speed = dot_vec3(params.dir, params.dir).sqrt();
                backend.create_crash_actors(ControlSignalCrashRequest {
                    frame,
                    pos: params.pos,
                    dir: params.dir,
                    speed,
                    file_name: base,
                });
            }
            coll.flags |= COLLHF_DISABLED;
            backend.base_cache_destroy_frame(bi, mi);
            if backend.police_is_active() {
                backend.police_destroy_signal_mark(params.human);
            }
            return true;
        }
    }
    false
}

/// Native `C_game::AddDeadHumanForTick` entry (GAME RVA 0x1b9690, VA 0x5b9690).
pub const ADD_DEAD_HUMAN_FOR_TICK_ENTRY: u32 = 0x5b9690;

/// FUNCTION: GAME RVA 0x1b9690, VA 0x5b9690 (`game.cpp:6970-6978`,
/// `C_game::AddDeadHumanForTick`).
/// Appends `human` to `dead_humans` unless already present (reverse scan).
/// Returns `true` when appended, `false` when deduplicated.
pub fn add_dead_human_for_tick(dead_humans: &mut Vec<ActorId>, human: ActorId) -> bool {
    for &existing in dead_humans.iter().rev() {
        if existing == human {
            return false;
        }
    }
    dead_humans.push(human);
    true
}

/// `GAMEITEM_SPECIAL_ACTION` (`game/g_material.h:174`) and
/// `USING_ACTION_SEARCH_DEAD_BODY` (`game/tools.h:61`).
pub const GAMEITEM_SPECIAL_ACTION: i32 = 1;
pub const USING_ACTION_SEARCH_DEAD_BODY: i32 = 2012;

/// Native `C_game::TickDeadHumanForTick` entry (GAME RVA 0x1b98c0, VA 0x5b98c0).
pub const TICK_DEAD_HUMAN_FOR_TICK_ENTRY: u32 = 0x5b98c0;

/// "Search dead body" using-object descriptor staged by [`tick_dead_human_for_tick`]
/// (`game.cpp:7022-7034`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeadBodyUsingObject {
    pub pos: [f32; 3],
    pub radius_sq: f32,
    pub flags: u32,
    pub actor: ActorId,
    pub item_id: i32,
    pub action: i32,
}

/// Human/model/animation/using-object backend for [`tick_dead_human_for_tick`]
/// (`game.cpp:7000-7039`).
pub trait DeadHumanTickBackend {
    fn model_tick(&mut self, human: ActorId, time: u32);
    fn anim_machine_is_active(&self, human: ActorId) -> bool;
    fn anim_machine_tick(&mut self, human: ActorId, time: u32);
    fn human_pos(&self, human: ActorId) -> [f32; 3];
    fn human_dir(&self, human: ActorId) -> [f32; 3];
    fn frame_set_pos(&mut self, human: ActorId, pos: [f32; 3]);
    fn frame_set_dir(&mut self, human: ActorId, dir: [f32; 3], roll: f32);
    fn frame_update(&mut self, human: ActorId);
    fn anim_machine_anim_index(&self, human: ActorId) -> u32;
    fn model_anim_is_on(&self, human: ActorId, anim_index: u32) -> bool;
    fn find_back1_world_pos(&self, human: ActorId) -> Option<[f32; 3]>;
    fn setup_search_dead_body_using_object(&mut self, human: ActorId, obj: DeadBodyUsingObject);
    fn human_in_car(&self, human: ActorId) -> bool;
    fn add_using_object(&mut self, human: ActorId);
}

/// FUNCTION: GAME RVA 0x1b98c0, VA 0x5b98c0 (`game.cpp:6999-7039`,
/// `C_game::TickDeadHumanForTick`).
/// Walks `dead_humans` forward: ticks each dead human's model, ticks his
/// animation machine and syncs frame pose while active, keeps him listed while
/// `AnimIsOn(anim_index)` holds, and once finished installs the `"back1"`
/// `"Search dead body"` using object (registering it unless in a car) and
/// swap-removes him from `dead_humans`.
pub fn tick_dead_human_for_tick(
    dead_humans: &mut Vec<ActorId>,
    time: u32,
    backend: &mut impl DeadHumanTickBackend,
) {
    let mut i = 0;
    while i < dead_humans.len() {
        let human = dead_humans[i];
        backend.model_tick(human, time);
        if backend.anim_machine_is_active(human) {
            backend.anim_machine_tick(human, time);
            let pos = backend.human_pos(human);
            let dir = backend.human_dir(human);
            backend.frame_set_pos(human, pos);
            backend.frame_set_dir(human, dir, 0.0f32);
            backend.frame_update(human);
        }
        let anim_index = backend.anim_machine_anim_index(human);
        if backend.model_anim_is_on(human, anim_index) {
            i += 1;
            continue;
        }
        if let Some(mut back_pos) = backend.find_back1_world_pos(human) {
            back_pos[1] += 0.5f32;
            backend.setup_search_dead_body_using_object(
                human,
                DeadBodyUsingObject {
                    pos: back_pos,
                    radius_sq: 0.7f32,
                    flags: 0,
                    actor: human,
                    item_id: GAMEITEM_SPECIAL_ACTION,
                    action: USING_ACTION_SEARCH_DEAD_BODY,
                },
            );
            if !backend.human_in_car(human) {
                backend.add_using_object(human);
            }
        }
        dead_humans.swap_remove(i);
    }
}

/// Native `C_game::ItemBlurTick` entry (GAME RVA 0x1ba390, VA 0x5ba390).
pub const ITEM_BLUR_TICK_ENTRY: u32 = 0x5ba390;

/// Scene/camera/frame backend for [`item_blur_tick`] (`game.cpp:7211-7285`).
pub trait ItemBlurTickBackend {
    fn camera_world_pos(&self) -> [f32; 3];
    fn camera_matrix(&self) -> [[f32; 4]; 4];
    fn actor_is_rendered(&self, actor: ActorId) -> bool;
    fn actor_frame_is_on(&self, actor: ActorId) -> bool;
    fn actor_frame_has_parent(&self, actor: ActorId) -> bool;
    fn actor_world_pos(&self, actor: ActorId) -> [f32; 3];
    fn frame_world_pos(&self, frame: FrameId) -> [f32; 3];
    fn frame_world_rot_quat(&self, frame: FrameId) -> [f32; 4];
    fn frame_unlink(&mut self, frame: FrameId);
    fn frame_set_pos(&mut self, frame: FrameId, pos: [f32; 3]);
    fn frame_set_rot(&mut self, frame: FrameId, rot: [f32; 4]);
    fn frame_update(&mut self, frame: FrameId);
    fn scene_set_frame_sector(&mut self, frame: FrameId);
}

fn i3d_identity_matrix() -> [[f32; 4]; 4] {
    [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

fn i3d_matrix_inverse(mat: &[[f32; 4]; 4]) -> ([[f32; 4]; 4], bool) {
    const MRG_ZERO: f32 = 1e-8;
    let c00 = mat[1][1] * mat[2][2] - mat[2][1] * mat[1][2];
    let c10 = mat[2][2] * mat[1][0] - mat[2][0] * mat[1][2];
    let c20 = mat[2][1] * mat[1][0] - mat[1][1] * mat[2][0];
    let det = mat[0][0] * c00 - c10 * mat[0][1] + c20 * mat[0][2];
    if det.abs() < MRG_ZERO {
        return (i3d_identity_matrix(), false);
    }
    let inv_det = 1.0f32 / det;
    let mut out = i3d_identity_matrix();
    out[0][0] = inv_det * c00;
    out[0][1] = -(mat[2][2] * mat[0][1] - mat[2][1] * mat[0][2]) * inv_det;
    out[0][2] = (mat[1][2] * mat[0][1] - mat[0][2] * mat[1][1]) * inv_det;
    out[0][3] = 0.0;
    out[1][0] = -inv_det * c10;
    out[1][1] = (mat[0][0] * mat[2][2] - mat[0][2] * mat[2][0]) * inv_det;
    out[1][2] = -(mat[0][0] * mat[1][2] - mat[0][2] * mat[1][0]) * inv_det;
    out[1][3] = 0.0;
    out[2][0] = inv_det * c20;
    out[2][1] = -(mat[2][1] * mat[0][0] - mat[2][0] * mat[0][1]) * inv_det;
    out[2][2] = (mat[1][1] * mat[0][0] - mat[1][0] * mat[0][1]) * inv_det;
    out[2][3] = 0.0;
    out[3][0] = -(mat[3][0] * out[0][0] + mat[3][1] * out[1][0] + mat[3][2] * out[2][0]);
    out[3][1] = -(mat[3][0] * out[0][1] + mat[3][1] * out[1][1] + mat[3][2] * out[2][1]);
    out[3][2] = -(mat[3][0] * out[0][2] + mat[3][1] * out[1][2] + mat[3][2] * out[2][2]);
    out[3][3] = 1.0;
    (out, true)
}

fn i3d_transform_point(v: [f32; 3], m: &[[f32; 4]; 4]) -> [f32; 3] {
    [
        v[0] * m[0][0] + v[1] * m[1][0] + v[2] * m[2][0] + m[3][0],
        v[0] * m[0][1] + v[1] * m[1][1] + v[2] * m[2][1] + m[3][1],
        v[0] * m[0][2] + v[1] * m[1][2] + v[2] * m[2][2] + m[3][2],
    ]
}

fn i3d_quat_from_axis_angle(axis: [f32; 3], angle_rad: f32) -> [f32; 4] {
    const MRG_ZERO: f32 = 1e-8;
    let half = angle_rad * 0.5f32;
    let mut s = half.cos();
    let sin_half = half.sin();
    let mut vx = axis[0] * sin_half;
    let mut vy = axis[1] * sin_half;
    let mut vz = axis[2] * sin_half;
    let sq = vx * vx + vy * vy + vz * vz + s * s;
    if (sq - 1.0f32).abs() < MRG_ZERO {
        return [s, vx, vy, vz];
    }
    if sq < MRG_ZERO {
        return [1.0, 0.0, 0.0, 0.0];
    }
    let inv = 1.0f32 / sq.sqrt();
    vx *= inv;
    vy *= inv;
    vz *= inv;
    s *= inv;
    [s, vx, vy, vz]
}

fn i3d_quat_rotation_matrix(q: [f32; 4]) -> [[f32; 4]; 4] {
    let [s, vx, vy, vz] = q;
    if s.abs() >= 1.0f32 {
        return i3d_identity_matrix();
    }
    let x2 = vx + vx;
    let y2 = vy + vy;
    let z2 = vz + vz;
    let xx = vx * x2;
    let xy = vx * y2;
    let xz = vx * z2;
    let yy = vy * y2;
    let yz = vy * z2;
    let zz = vz * z2;
    let wx = s * x2;
    let wy = s * y2;
    let wz = s * z2;
    [
        [1.0 - (yy + zz), xy - wz, xz + wy, 0.0],
        [xy + wz, 1.0 - (xx + zz), yz - wx, 0.0],
        [xz - wy, yz + wx, 1.0 - (xx + yy), 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

/// FUNCTION: GAME RVA 0x1ba390, VA 0x5ba390 (`game.cpp:7210-7285`,
/// `C_game::ItemBlurTick`).
/// No-op when `time < 1`. Reverse-walks `item_blurs`: unlinks trailing copies
/// whenever an item's actor is unrendered, off, unparented, >= 30 m from the
/// camera, or averaging `< 1.0 m/s` in camera space; otherwise spreads the
/// copies behind `entry.frame` over `min(v * speed * 0.01, spread)` along its
/// world-space motion delta and registers each copy's sector.
pub fn item_blur_tick(
    item_blurs: &mut [ItemBlurEntry],
    time: u32,
    backend: &mut impl ItemBlurTickBackend,
) {
    if time < 1 {
        return;
    }
    let dt = time as f32 * 0.001f32;
    let cam_pos = backend.camera_world_pos();
    let mut m = backend.camera_matrix();
    let (inv, _) = i3d_matrix_inverse(&m);
    m[3][0] = 0.0;
    m[3][1] = 0.0;
    m[3][2] = 0.0;

    for entry in item_blurs.iter_mut().rev() {
        let actor_pos = backend.actor_world_pos(entry.actor);
        let to_cam = sub_vec3(actor_pos, cam_pos);
        let ok = backend.actor_is_rendered(entry.actor)
            && backend.actor_frame_is_on(entry.actor)
            && backend.actor_frame_has_parent(entry.actor)
            && dot_vec3(to_cam, to_cam) < 30.0f32 * 30.0f32;
        if !ok {
            if entry.on {
                for frame in entry.frames.iter().rev() {
                    if let Some(frame_id) = *frame {
                        backend.frame_unlink(frame_id);
                    }
                }
                entry.on = false;
            }
            continue;
        }
        let p = i3d_transform_point(actor_pos, &inv);
        let d_cam = sub_vec3(p, entry.last_pos);
        entry.last_pos = p;
        let v = dot_vec3(d_cam, d_cam).sqrt() / dt;
        entry.speed = (entry.speed + v) * 0.5f32;
        let mut d = i3d_transform_point(d_cam, &m);
        if entry.speed < 1.0f32 {
            if entry.on {
                for frame in entry.frames.iter().rev() {
                    if let Some(frame_id) = *frame {
                        backend.frame_unlink(frame_id);
                    }
                }
                entry.on = false;
            }
            continue;
        }
        for frame in entry.frames.iter().rev() {
            if let Some(frame_id) = *frame {
                backend.frame_unlink(frame_id);
            }
        }
        entry.on = true;
        if entry.frames.is_empty() {
            continue;
        }
        let s = (v * entry.speed * 0.01f32).min(entry.spread);
        normalize_vec3_mrg(&mut d);
        let step_scale = s / (entry.frames.len() as f32);
        d = [d[0] * step_scale, d[1] * step_scale, d[2] * step_scale];
        let mut pos = backend.frame_world_pos(entry.frame);
        let q = backend.frame_world_rot_quat(entry.frame);
        for frame in &entry.frames {
            pos = sub_vec3(pos, d);
            if let Some(frame_id) = *frame {
                backend.frame_set_pos(frame_id, pos);
                backend.frame_set_rot(frame_id, q);
                backend.frame_update(frame_id);
                backend.scene_set_frame_sector(frame_id);
            }
        }
    }
}

/// Native `C_game::RecPrepareHumans` entry (GAME RVA 0x1bab20, VA 0x5bab20).
pub const REC_PREPARE_HUMANS_ENTRY: u32 = 0x5bab20;

/// Human weapon-reset backend for [`rec_prepare_humans`] (`game.cpp:7310-7325`).
pub trait RecPrepareHumansBackend {
    fn actor_type(&self, actor: ActorId) -> u32;
    fn reset_weapon_effects(&mut self, human: ActorId);
    fn set_weapon_displaced(&mut self, human: ActorId, displaced: bool);
    fn repair_weapon_position(&mut self, human: ActorId);
}

/// FUNCTION: GAME RVA 0x1bab20, VA 0x5bab20 (`game.cpp:7309-7325`,
/// `C_game::RecPrepareHumans`).
/// Reverse-walks `global_actors`; for every `ACTOR_PLAYER` or `ACTOR_ENTITY`,
/// calls `ResetWeaponEffects()`, `SetWeaponDisplaced(true)`, and
/// `RepairWeaponPosition()`. Returns the count of prepared humans.
pub fn rec_prepare_humans(
    global_actors: &[ActorId],
    backend: &mut impl RecPrepareHumansBackend,
) -> usize {
    let mut prepared = 0;
    for &actor in global_actors.iter().rev() {
        let actor_type = backend.actor_type(actor);
        if actor_type == ACTOR_TYPE_PLAYER || actor_type == ACTOR_TYPE_ENTITY {
            backend.reset_weapon_effects(actor);
            backend.set_weapon_displaced(actor, true);
            backend.repair_weapon_position(actor);
            prepared += 1;
        }
    }
    prepared
}

/// `DYNCOLL_OBB` (`game/collision/g_colls.h:52`) and `DYNCOLLF_TRIGGER` (`g_colls.h:98`).
pub const DYNCOLL_OBB: u32 = 0x40;
pub const DYNCOLLF_TRIGGER: u32 = 0x4000;

/// Native `AddInterCityBox` entry (GAME RVA 0x1bb570, VA 0x5bb570).
pub const ADD_INTER_CITY_BOX_ENTRY: u32 = 0x5bb570;

/// Pose parameters passed to [`add_inter_city_box`] (`game.cpp:7331-7332`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InterCityBoxParams {
    pub pos: [f32; 3],
    pub axis: [f32; 3],
    pub angle_deg: f32,
    pub scale: [f32; 3],
}

/// Dynamic OBB collision descriptor built and inserted by [`add_inter_city_box`]
/// (`game.cpp:7347-7365`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InterCityCollRecord {
    pub coll_type: u32,
    pub flags: u32,
    pub bsphere_pos: [f32; 3],
    pub bsphere_radius: f32,
    pub bbox_min: [f32; 3],
    pub bbox_max: [f32; 3],
    pub matrix: [[f32; 4]; 4],
    pub inv_matrix: [[f32; 4]; 4],
}

/// Dummy-frame / collision backend for [`add_inter_city_box`] (`game.cpp:7331-7367`).
pub trait AddInterCityBoxBackend {
    fn create_dummy_frame(&mut self) -> Option<FrameId>;
    fn dummy_set_bbox(&mut self, frame: FrameId, min: [f32; 3], max: [f32; 3]);
    fn frame_set_pos(&mut self, frame: FrameId, pos: [f32; 3]);
    fn frame_set_rot(&mut self, frame: FrameId, rot: [f32; 4]);
    fn frame_set_scale(&mut self, frame: FrameId, scale: [f32; 3]);
    fn frame_update(&mut self, frame: FrameId);
    fn frame_world_pos(&self, frame: FrameId) -> [f32; 3];
    fn frame_world_rot(&self, frame: FrameId) -> [f32; 4];
    fn frame_world_scale(&self, frame: FrameId) -> [f32; 3];
    fn dyn_insert(&mut self, coll: InterCityCollRecord) -> u32;
}

/// FUNCTION: GAME RVA 0x1bb570, VA 0x5bb570 (`game.cpp:7330-7367`,
/// `AddInterCityBox`).
/// Creates a unit-bbox (`[-0.5, 0.5]^3`) dummy frame at `pos`, rotated by
/// `angle_deg` degrees about `axis` and scaled by `scale`, builds the
/// `DYNCOLL_OBB | DYNCOLLF_TRIGGER` collision record with world matrix and
/// inverse, inserts it via `DynInsert`, records the frame and collision handle
/// into `boxes` at slot `boxes.num`, and increments `boxes.num`. Returns `true`
/// on success, `false` if dummy creation fails.
pub fn add_inter_city_box(
    boxes: &mut InterCityBoxes,
    params: InterCityBoxParams,
    backend: &mut impl AddInterCityBoxBackend,
) -> bool {
    let Some(frame) = backend.create_dummy_frame() else {
        return false;
    };
    let bb_min = [-0.5f32, -0.5f32, -0.5f32];
    let bb_max = [0.5f32, 0.5f32, 0.5f32];
    backend.dummy_set_bbox(frame, bb_min, bb_max);
    backend.frame_set_pos(frame, params.pos);
    let q = i3d_quat_from_axis_angle(
        params.axis,
        params.angle_deg * core::f32::consts::PI / 180.0f32,
    );
    backend.frame_set_rot(frame, q);
    backend.frame_set_scale(frame, params.scale);
    backend.frame_update(frame);

    let world_scale = backend.frame_world_scale(frame);
    let world_pos = backend.frame_world_pos(frame);
    let world_rot = backend.frame_world_rot(frame);

    let diag = sub_vec3(bb_max, bb_min);
    let base_radius = dot_vec3(diag, diag).sqrt() * 0.5f32;
    let ws_mag = dot_vec3(world_scale, world_scale).sqrt();
    let radius = base_radius * (ws_mag * 0.5f32);

    let scaled_min = [
        bb_min[0] * world_scale[0],
        bb_min[1] * world_scale[1],
        bb_min[2] * world_scale[2],
    ];
    let scaled_max = [
        bb_max[0] * world_scale[0],
        bb_max[1] * world_scale[1],
        bb_max[2] * world_scale[2],
    ];

    let mut matrix = i3d_quat_rotation_matrix(world_rot);
    matrix[3][0] = world_pos[0];
    matrix[3][1] = world_pos[1];
    matrix[3][2] = world_pos[2];
    let (inv_matrix, _) = i3d_matrix_inverse(&matrix);

    let coll_id = backend.dyn_insert(InterCityCollRecord {
        coll_type: DYNCOLL_OBB,
        flags: DYNCOLLF_TRIGGER,
        bsphere_pos: world_pos,
        bsphere_radius: radius,
        bbox_min: scaled_min,
        bbox_max: scaled_max,
        matrix,
        inv_matrix,
    });

    let slot = boxes.num;
    let frames = boxes.frames.get_or_insert_with(Vec::new);
    if frames.len() <= slot {
        frames.resize(slot + 1, None);
    }
    frames[slot] = Some(frame);

    let colls = boxes.colls.get_or_insert_with(Vec::new);
    if colls.len() <= slot {
        colls.resize(slot + 1, None);
    }
    colls[slot] = Some(coll_id);

    boxes.matrices_present = true;
    boxes.inv_matrices_present = true;
    boxes.num += 1;
    true
}

/// `ACTOR_CAR` (mafia-re c894500 `game/actors/C_actor.h:21`).
pub const ACTOR_TYPE_CAR: u32 = 4;
/// `ACTOR_TRAFFIC_CAR` (mafia-re c894500 `game/actors/C_actor.h:32`).
pub const ACTOR_TYPE_TRAFFIC_CAR: u32 = 0x0c;
/// `ACTOR_TRAFFIC_GENERATOR` (mafia-re c894500 `game/actors/C_actor.h:36`).
pub const ACTOR_TYPE_TRAFFIC_GENERATOR: u32 = 0x12;
/// `ACTOR_DON_OCAS` (mafia-re c894500 `game/actors/C_actor.h:38`).
pub const ACTOR_TYPE_DON_OCAS: u32 = 0x13;

/// `ACTSTATE_ACTIVE` / `ACTSTATE_INACTIVE` (`game/actors/C_actor.h:66-67`).
pub const ACTOR_STATE_ACTIVE: i32 = 0;
pub const ACTOR_STATE_INACTIVE: i32 = 1;

/// `ANIM_RUN1` / `ANIM_WALK1` (`game/actors/C_actor.h:592-593`).
pub const TRAFFIC_ANIM_RUN1: i32 = 5;
pub const TRAFFIC_ANIM_WALK1: i32 = 6;

/// `HIT_IN_CAR` / `HIT_PART_BODY` / `SOUND_RUN_OVER`
/// (`game/actors/C_actor.h:81`, `game/actors/C_human.h:33,61`).
pub const TRAFFIC_HIT_IN_CAR: i32 = 5;
pub const TRAFFIC_HIT_PART_BODY: u32 = 5;
pub const TRAFFIC_SOUND_RUN_OVER: u32 = 0xb8;

/// Pedestrian model-kind tags (`game/ai/C_person_traffic.h:17-20`).
pub const TRAFFIC_KIND_POLICE_B: u8 = 1;
pub const TRAFFIC_KIND_POLICE_D: u8 = 3;
pub const TRAFFIC_KIND_MAFIOSO: u8 = 4;

/// `WEBF_PEDESTRIAN` (`game/ai/pathweb.h:49`).
pub const TRAFFIC_WEBF_PEDESTRIAN: u16 = 0x1;

/// `TRAFFIC_MODEL_NAME_SIZE` and `TRAFFIC_DATA_VERSION`
/// (`game/ai/C_person_traffic.cpp:43-44`).
pub const TRAFFIC_MODEL_NAME_SIZE: usize = 0x11;
pub const TRAFFIC_DATA_VERSION: i32 = 1;

/// `TRAFFIC_SAVEGAME_VERSION` and packed binary record sizes
/// (`game/ai/C_person_traffic.h:503-552`).
pub const TRAFFIC_GENERATOR_SAVEGAME_VERSION: u8 = 1;
pub const TRAFFIC_GENERATOR_SAVEGAME_HEADER_SIZE: usize = 10;
pub const TRAFFIC_ELEMENT_SAVEGAME_RECORD_SIZE: usize = 188;

/// Returns whether a pedestrian `model_type[2]` byte marks a police model
/// (`IS_POLICE_KIND`, `C_person_traffic.h:20`).
pub fn is_traffic_police_kind(kind: u8) -> bool {
    kind == TRAFFIC_KIND_POLICE_B || kind == TRAFFIC_KIND_POLICE_D
}

/// Entry in `C_traffic_car::names` (`C_trf_c.h:81-89`, `S_CAR_NAME`).
#[derive(Clone, Debug, PartialEq)]
pub struct TrafficCarNameEntry {
    pub name: [u8; 0x14],
    pub weight: f32,
    pub max_colors: i32,
    pub police: bool,
    pub no_lane_change: bool,
    pub mafia: bool,
}

/// Entry in `C_traffic_car::v_bridges` (`C_trf_c.h:74-78`, `S_BRIDGE`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TrafficCarBridgeEntry {
    pub bridge: ActorId,
    pub node: u16,
}

/// Entry in `C_traffic_car::v_mafian` (`C_trf_c.h:66-71`, `S_MAFIAN`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TrafficCarMafianEntry {
    pub car: ActorId,
    pub human1: ActorId,
    pub human2: Option<ActorId>,
}

/// Active slot pointer in `C_traffic_car::elems` (`C_trf_c.h:176`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TrafficCarActiveSlot {
    pub active: bool,
    pub car: ActorId,
    pub frame: FrameId,
}

/// Car element record (`C_trf_c.h:32-64`, `C_traffic_car::S_ELEMENT`).
#[derive(Clone, Debug, PartialEq)]
pub struct TrafficCarElementRecord {
    pub active: bool,
    pub frame: Option<FrameId>,
    pub orig_frame: Option<FrameId>,
    pub car: ActorId,
    pub orig_car: Option<ActorId>,
    pub driver: Option<u32>,
    pub driver_model: Option<FrameId>,
    pub passenger_model: Option<FrameId>,
    pub swapped: bool,
    pub taken_over: bool,
    pub external: bool,
    pub model_name: String,
    pub color: i32,
    pub world_pos: [f32; 3],
    pub world_rot: [f32; 4],
    pub velocity: [f32; 3],
    pub angular_velocity: [f32; 3],
    pub engine_on: bool,
}

impl Default for TrafficCarElementRecord {
    fn default() -> Self {
        Self {
            active: false,
            frame: None,
            orig_frame: None,
            car: 0,
            orig_car: None,
            driver: None,
            driver_model: None,
            passenger_model: None,
            swapped: false,
            taken_over: false,
            external: false,
            model_name: String::new(),
            color: 0,
            world_pos: [0.0; 3],
            world_rot: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0; 3],
            angular_velocity: [0.0; 3],
            engine_on: false,
        }
    }
}

/// Static state of `C_traffic_car` (`C_trf_c.cpp:42-70`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrafficCarGlobals {
    pub chlupac_count: i32,
    pub mafian_count: i32,
    pub scipni_vcil: bool,
    pub dame_slofika_vcil: bool,
    pub police_coefff: f32,
    pub mafian_coefff: f32,
    pub elems_coefff: f32,
    pub cores_count: i32,
    pub v_bridges: Vec<TrafficCarBridgeEntry>,
    pub v_elems: Vec<TrafficCarElementRecord>,
    pub v_elems_parking: Vec<usize>,
    pub v_elems_external: Vec<TrafficCarElementRecord>,
    pub v_mafian: Vec<TrafficCarMafianEntry>,
}

/// Instance state of `C_traffic_car` (`C_trf_c.h:172-203`).
#[derive(Clone, Debug, PartialEq)]
pub struct TrafficCarState {
    pub actor_type: u32,
    pub act_state: i32,
    pub frame: Option<FrameId>,
    pub num_elems: i32,
    pub data_num_elems: i32,
    pub names: Option<Vec<TrafficCarNameEntry>>,
    pub num_names: i32,
    pub reach_min: f32,
    pub reach_max: f32,
    pub remove_dist: f32,
    pub elems: Option<Vec<Option<TrafficCarActiveSlot>>>,
    pub pools: Option<Vec<Option<Vec<TrafficCarElementRecord>>>>,
    pub pool_sizes: Option<Vec<usize>>,
}

/// Native `C_traffic_car::C_traffic_car` entry (GAME RVA 0x0aa7a0, VA 0x4aa7a0).
pub const TRAFFIC_CAR_CTOR_ENTRY: u32 = 0x4aa7a0;

/// FUNCTION: GAME RVA 0x0aa7a0, VA 0x4aa7a0 (`game/vehicles/C_trf_c.cpp:72-86`
/// at mafia-re pin c894500, `C_traffic_car::C_traffic_car`): initializes the
/// traffic-car actor (`ACTOR_TRAFFIC_CAR`, zeroed counts and `names = None`,
/// `reach_min = 150.0`, `reach_max = 170.0`, `remove_dist = 180.0`) and resets
/// the three static density coefficients (`police_coefff`, `mafian_coefff`,
/// `elems_coefff`) to `1.0`.
pub fn traffic_car_ctor(globals: &mut TrafficCarGlobals) -> TrafficCarState {
    globals.police_coefff = 1.0;
    globals.mafian_coefff = 1.0;
    globals.elems_coefff = 1.0;
    TrafficCarState {
        actor_type: ACTOR_TYPE_TRAFFIC_CAR,
        act_state: ACTOR_STATE_ACTIVE,
        frame: None,
        num_elems: 0,
        data_num_elems: 0,
        names: None,
        num_names: 0,
        reach_min: 150.0,
        reach_max: 170.0,
        remove_dist: 180.0,
        elems: None,
        pools: None,
        pool_sizes: None,
    }
}

/// Native `C_traffic_car::~C_traffic_car` entry (GAME RVA 0x0aa830, VA 0x4aa830).
pub const TRAFFIC_CAR_DTOR_ENTRY: u32 = 0x4aa830;

/// FUNCTION: GAME RVA 0x0aa830, VA 0x4aa830 (`game/vehicles/C_trf_c.cpp:88-93`
/// at mafia-re pin c894500, `C_traffic_car::~C_traffic_car`): releases the
/// owned `names` array (`delete[] names; names = NULL;`) without mutating
/// `num_names`, returning the number of freed entries.
pub fn traffic_car_dtor(state: &mut TrafficCarState) -> usize {
    let freed = state.names.take().map_or(0, |entries| entries.len());
    state.names = None;
    freed
}

/// Base `C_actor::Init` sink for [`traffic_car_init`].
pub trait TrafficCarInitBackend {
    fn actor_init(&mut self, frame: FrameId) -> bool;
}

/// Native `C_traffic_car::Init` entry (GAME RVA 0x0aa860, VA 0x4aa860).
pub const TRAFFIC_CAR_INIT_ENTRY: u32 = 0x4aa860;

/// FUNCTION: GAME RVA 0x0aa860, VA 0x4aa860 (`game/vehicles/C_trf_c.cpp:96-103`
/// at mafia-re pin c894500, `C_traffic_car::Init`): clears `v_bridges` first,
/// returns `false` for a null frame without calling base `C_actor::Init`, and
/// otherwise delegates to `C_actor::Init(frame)`.
pub fn traffic_car_init(
    state: &mut TrafficCarState,
    globals: &mut TrafficCarGlobals,
    frame: Option<FrameId>,
    backend: &mut impl TrafficCarInitBackend,
) -> bool {
    globals.v_bridges.clear();
    let frm = match frame {
        Some(frm) => frm,
        None => return false,
    };
    if backend.actor_init(frm) {
        state.frame = Some(frm);
        true
    } else {
        false
    }
}

/// Backend callbacks for [`traffic_car_change_state`] (`C_trf_c.cpp:108-138`).
pub trait TrafficCarChangeStateBackend {
    fn is_night_mission(&self) -> bool;
    fn car_set_main_lights(&mut self, car: ActorId, on: bool);
    fn car_update(&mut self, car: ActorId, dt: u32);
    fn frame_set_on(&mut self, frame: FrameId, on: bool);
    fn frame_update(&mut self, frame: FrameId);
    fn car_get_upper_coll_on(&self, car: ActorId) -> bool;
    fn car_set_dynamic_colls_on(&mut self, car: ActorId, on: bool, upper: bool);
}

/// Native `C_traffic_car::ChangeState` entry (GAME RVA 0x0aa8b0, VA 0x4aa8b0).
pub const TRAFFIC_CAR_CHANGE_STATE_ENTRY: u32 = 0x4aa8b0;

/// FUNCTION: GAME RVA 0x0aa8b0, VA 0x4aa8b0 (`game/vehicles/C_trf_c.cpp:107-138`
/// at mafia-re pin c894500, `C_traffic_car::ChangeState`): walks `elems` in
/// reverse (`num_elems - 1` down to `0`). When `ACTSTATE_ACTIVE`, enables main
/// lights, ticks `car->Update(1)`, shows/updates the frame, and enables dynamic
/// collisions preserving `GetUpperCollOn()`. When `ACTSTATE_INACTIVE`,
/// hides/updates the frame, turns main lights off on night missions only, and
/// disables dynamic collisions preserving `GetUpperCollOn()`.
pub fn traffic_car_change_state(
    state: &TrafficCarState,
    backend: &mut impl TrafficCarChangeStateBackend,
) {
    let elems = match state.elems.as_deref() {
        Some(elems) => elems,
        None => return,
    };
    let count = (state.num_elems.max(0) as usize).min(elems.len());
    if state.act_state == ACTOR_STATE_ACTIVE {
        for slot in elems[..count].iter().rev().flatten() {
            backend.car_set_main_lights(slot.car, true);
            backend.car_update(slot.car, 1);
            backend.frame_set_on(slot.frame, true);
            backend.frame_update(slot.frame);
            let upper = backend.car_get_upper_coll_on(slot.car);
            backend.car_set_dynamic_colls_on(slot.car, true, upper);
        }
    } else if state.act_state == ACTOR_STATE_INACTIVE {
        for slot in elems[..count].iter().rev().flatten() {
            backend.frame_set_on(slot.frame, false);
            backend.frame_update(slot.frame);
            if backend.is_night_mission() {
                backend.car_set_main_lights(slot.car, false);
            }
            let upper = backend.car_get_upper_coll_on(slot.car);
            backend.car_set_dynamic_colls_on(slot.car, false, upper);
        }
    }
}

/// STUB: GAME RVA 0x0b54a0, VA 0x4b54a0 (`game/vehicles/C_trf_c.cpp:131-136`,
/// `C_traffic_car::GameInit`): unwritten upstream (`StubLog` only, then the
/// `C_actor::GameInit` base call). The actor game-init stays with the actor
/// owner (DEFERRED). Explicit unsupported boundary.
///
/// Verified in reference: `game/vehicles/C_trf_c.cpp` belongs to Game.exe
/// and the marker is `// STUB: GAME 0x4b54a0` (code, not a data offset and
/// not another binary). RVA `0x0b54a0` = `0x4b54a0 - 0x400000`; VA
/// `0x400000 + 0x0b54a0` = `0x4b54a0`. The RVA is not taken as a ported
/// entry by `docs/rewrite-overlay.json` or by any Rust symbol in this tree
/// (the frozen `docs/progress.json` inventory row carries no port).
pub const TRAFFIC_CAR_GAME_INIT_ENTRY: u32 = 0x4b54a0;

/// Original `C_traffic_car::GameInit` stub: always reports the boundary
/// instead of inventing actor ownership.
pub fn traffic_car_game_init() -> Result<(), UnwrittenGameEntry> {
    Err(UnwrittenGameEntry::Unsupported {
        entry: TRAFFIC_CAR_GAME_INIT_ENTRY,
    })
}

/// Backend callbacks for [`traffic_car_game_done`] (`C_trf_c.cpp:3188-3291`).
pub trait TrafficCarGameDoneBackend {
    fn deactivate_elem(&mut self, index: usize, game_done: bool);
    fn delete_driver(&mut self, driver: u32);
    fn frm_act_buff_store_actor(&mut self, car: ActorId, store_flag: bool);
    fn del_driver_man(&mut self, model: FrameId);
    fn frame_unlink_and_release(&mut self, frame: FrameId);
    fn shvestky_free_temp_car(&mut self, car: ActorId) -> bool;
    fn add_temporary_actor(&mut self, car: ActorId);
    fn remove_temporary_actor(&mut self, car: ActorId);
    fn sledovacka_remove_car(&mut self, car: ActorId);
    fn actor_game_done(&mut self);
}

/// Native `C_traffic_car::GameDone` entry (GAME RVA 0x0b8010, VA 0x4b8010).
pub const TRAFFIC_CAR_GAME_DONE_ENTRY: u32 = 0x4b8010;

/// FUNCTION: GAME RVA 0x0b8010, VA 0x4b8010 (`game/vehicles/C_trf_c.cpp:3187-3291`
/// at mafia-re pin c894500, `C_traffic_car::GameDone`): tears down bridges,
/// active traffic slots, per-model pools, external traffic elements (releasing
/// driver/passenger models via `DelDriverMan`, freeing police temp cars or
/// removing temporary actors and running `ChlupatejVystrik`), mafia tracking
/// entries (`sledovacka->RemoveCar`), and finally base `C_actor::GameDone()`.
pub fn traffic_car_game_done(
    state: &mut TrafficCarState,
    globals: &mut TrafficCarGlobals,
    backend: &mut impl TrafficCarGameDoneBackend,
) {
    globals.v_bridges.clear();
    if let Some(elems) = state.elems.as_mut() {
        globals.v_elems_parking.clear();
        let count = (state.num_elems.max(0) as usize).min(elems.len());
        for index in (0..count).rev() {
            if let Some(slot) = elems[index].as_mut() {
                if slot.active {
                    backend.deactivate_elem(index, true);
                    slot.active = false;
                }
            }
        }
        if let (Some(pool_sizes), Some(pools)) = (state.pool_sizes.as_ref(), state.pools.as_mut()) {
            let name_count = (state.num_names.max(0) as usize)
                .min(pool_sizes.len())
                .min(pools.len());
            for name in (0..name_count).rev() {
                let n = pool_sizes[name];
                if n > 0 {
                    if let Some(pool) = pools[name].as_mut() {
                        let pool_count = n.min(pool.len());
                        for idx in (0..pool_count).rev() {
                            if let Some(frame) = pool[idx].frame {
                                for k in (0..globals.v_elems.len()).rev() {
                                    if globals.v_elems[k].frame == Some(frame) {
                                        globals.v_elems.remove(k);
                                        break;
                                    }
                                }
                                if let Some(drv) = pool[idx].driver.take() {
                                    backend.delete_driver(drv);
                                }
                                backend.frm_act_buff_store_actor(pool[idx].car, true);
                                if let Some(dm) = pool[idx].driver_model.take() {
                                    backend.frame_unlink_and_release(dm);
                                }
                                if let Some(pm) = pool[idx].passenger_model.take() {
                                    backend.frame_unlink_and_release(pm);
                                }
                            }
                            pool[idx].frame = None;
                        }
                    }
                }
                pools[name] = None;
            }
        }
    }
    state.pools = None;
    state.pool_sizes = None;
    state.elems = None;
    for ext in (0..globals.v_elems_external.len()).rev() {
        let elem = &mut globals.v_elems_external[ext];
        if let Some(drv) = elem.driver.take() {
            backend.delete_driver(drv);
        }
        if let Some(dm) = elem.driver_model.take() {
            backend.del_driver_man(dm);
            backend.frame_unlink_and_release(dm);
        }
        if let Some(pm) = elem.passenger_model.take() {
            backend.del_driver_man(pm);
            backend.frame_unlink_and_release(pm);
        }
        if !backend.shvestky_free_temp_car(elem.car) {
            backend.add_temporary_actor(elem.car);
            backend.remove_temporary_actor(elem.car);
            globals.chlupac_count = globals.chlupac_count.saturating_sub(1).max(0);
        }
    }
    for m in (0..globals.v_mafian.len()).rev() {
        backend.sledovacka_remove_car(globals.v_mafian[m].car);
    }
    globals.v_mafian.clear();
    globals.v_elems_external.clear();
    backend.actor_game_done();
}

/// Pedestrian element record (`C_person_traffic.h:25-185`, `C_traffic_element`).
#[derive(Clone, Debug, PartialEq)]
pub struct TrafficElementRecord {
    pub dead: bool,
    pub active: bool,
    pub pos: [f32; 3],
    pub dir: [f32; 3],
    pub velocity: [f32; 3],
    pub anim_pos: [f32; 3],
    pub frame: Option<FrameId>,
    pub frame_world_pos: [f32; 3],
    pub visible: bool,
    pub dist: f32,
    pub keep_alive: i32,
    pub node: i32,
    pub target: [f32; 3],
    pub node_width: f32,
    pub prev_node: i32,
    pub way: [[f32; 3]; 3],
    pub way_dir: [f32; 3],
    pub num_way: i32,
    pub alpha: f32,
    pub alpha_dir: i32,
    pub model_type: [u8; 3],
    pub energy: f32,
    pub anim: i32,
    pub anim_next: i32,
    pub anim_after: i32,
    pub anim_once: bool,
    pub anim_after_once: bool,
    pub anim_time: i32,
    pub anim_end: [f32; 3],
    pub machine_track: i32,
    pub ground_timer: i32,
    pub wait_time: i32,
    pub line_walk: bool,
    pub unknown_198: i32,
    pub running: bool,
    pub turning: bool,
    pub fleeing: bool,
    pub panic_time: i32,
    pub mega_panic: u8,
    pub made_human: bool,
    pub car: Option<ActorId>,
    pub hit_wait: bool,
    pub web_flags: u16,
    pub waving: bool,
}

impl Default for TrafficElementRecord {
    fn default() -> Self {
        Self {
            dead: false,
            active: false,
            pos: [0.0; 3],
            dir: [0.0, 0.0, 1.0],
            velocity: [0.0; 3],
            anim_pos: [0.0; 3],
            frame: None,
            frame_world_pos: [0.0; 3],
            visible: false,
            dist: 0.0,
            keep_alive: 0,
            node: 0,
            target: [0.0; 3],
            node_width: 0.0,
            prev_node: -1,
            way: [[0.0; 3]; 3],
            way_dir: [0.0; 3],
            num_way: -1,
            alpha: 1.0,
            alpha_dir: 0,
            model_type: [0; 3],
            energy: 60.0,
            anim: 0,
            anim_next: 0,
            anim_after: 0,
            anim_once: false,
            anim_after_once: false,
            anim_time: 0,
            anim_end: [0.0; 3],
            machine_track: -1,
            ground_timer: 0,
            wait_time: 0,
            line_walk: false,
            unknown_198: 0,
            running: false,
            turning: false,
            fleeing: false,
            panic_time: 0,
            mega_panic: 0,
            made_human: false,
            car: None,
            hit_wait: false,
            web_flags: 0,
            waving: false,
        }
    }
}

/// Instance state of `C_traffic_generator` (`C_person_traffic.h:654-678`).
#[derive(Clone, Debug, PartialEq)]
pub struct TrafficGeneratorState {
    pub actor_type: u32,
    pub act_state: i32,
    pub no_range: bool,
    pub range: f32,
    pub active: bool,
    pub elements: Vec<TrafficElementRecord>,
    pub num_active: i32,
    pub num_elements: i32,
    pub max_dist: f32,
    pub activate_min: f32,
    pub activate_max: f32,
    pub unknown_94: f32,
    pub models: Vec<[u8; TRAFFIC_MODEL_NAME_SIZE]>,
    pub model_counts: Vec<i32>,
    pub spawn_timer: u32,
    pub max_active: i32,
    pub max_active_orig: i32,
    pub next_try: i32,
    pub police_last: i32,
}

impl Default for TrafficGeneratorState {
    fn default() -> Self {
        Self {
            actor_type: ACTOR_TYPE_TRAFFIC_GENERATOR,
            act_state: ACTOR_STATE_ACTIVE,
            no_range: true,
            range: 100.0,
            active: false,
            elements: Vec::new(),
            num_active: 0,
            num_elements: 0,
            max_dist: 100.0,
            activate_min: 50.0,
            activate_max: 90.0,
            unknown_94: 50.0,
            models: Vec::new(),
            model_counts: Vec::new(),
            spawn_timer: 0,
            max_active: 10,
            max_active_orig: 10,
            next_try: 0,
            police_last: -1,
        }
    }
}

/// Static state of `C_traffic_generator` (`C_person_traffic.cpp:55-76`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrafficGeneratorGlobals {
    pub all_visible: bool,
    pub first_frame: bool,
    pub t_scream: i32,
}

impl Default for TrafficGeneratorGlobals {
    fn default() -> Self {
        Self {
            all_visible: true,
            first_frame: false,
            t_scream: 0,
        }
    }
}

/// Formats a fixed 17-byte NUL-terminated model name (`TRAFFIC_MODEL_NAME_SIZE`).
pub fn traffic_model_name_bytes(name: &str) -> [u8; TRAFFIC_MODEL_NAME_SIZE] {
    let mut out = [0u8; TRAFFIC_MODEL_NAME_SIZE];
    let bytes = name.as_bytes();
    let len = bytes.len().min(TRAFFIC_MODEL_NAME_SIZE - 1);
    out[..len].copy_from_slice(&bytes[..len]);
    out
}

fn copy_cstr_17(src: &[u8; TRAFFIC_MODEL_NAME_SIZE]) -> [u8; TRAFFIC_MODEL_NAME_SIZE] {
    let mut out = [0u8; TRAFFIC_MODEL_NAME_SIZE];
    let len = src
        .iter()
        .position(|&b| b == 0)
        .unwrap_or(TRAFFIC_MODEL_NAME_SIZE - 1);
    out[..len].copy_from_slice(&src[..len]);
    out
}

/// Base `C_actor::DuplicateFrom` sink for [`traffic_generator_duplicate_from`].
pub trait TrafficGeneratorDuplicateBackend {
    fn actor_duplicate_from(&mut self, source_actor: ActorId);
}

/// Native `C_traffic_generator::DuplicateFrom` entry (GAME RVA 0x4d510, VA 0x44d510).
pub const TRAFFIC_GENERATOR_DUPLICATE_FROM_ENTRY: u32 = 0x44d510;

/// FUNCTION: GAME RVA 0x4d510, VA 0x44d510 (`game/ai/C_person_traffic.cpp:314-343`
/// at mafia-re pin c894500, `C_traffic_generator::DuplicateFrom`): delegates to
/// `C_actor::DuplicateFrom`, copies `no_range`, `range`, `max_dist`,
/// `activate_min`, `activate_max`, and `unknown_94` (leaving `max_active`
/// unchanged as native does), and deep-copies the 17-byte model names and
/// `model_counts` arrays.
pub fn traffic_generator_duplicate_from(
    dst: &mut TrafficGeneratorState,
    src: &TrafficGeneratorState,
    src_actor: ActorId,
    backend: &mut impl TrafficGeneratorDuplicateBackend,
) {
    backend.actor_duplicate_from(src_actor);
    dst.no_range = src.no_range;
    dst.range = src.range;
    dst.max_dist = src.max_dist;
    dst.activate_min = src.activate_min;
    dst.activate_max = src.activate_max;
    dst.unknown_94 = src.unknown_94;
    let count = src.models.len().min(src.model_counts.len());
    dst.models.clear();
    dst.models.reserve(count);
    for name in &src.models[..count] {
        dst.models.push(copy_cstr_17(name));
    }
    dst.model_counts.clear();
    dst.model_counts
        .extend_from_slice(&src.model_counts[..count]);
}

/// Native `C_traffic_generator::SaveData` entry (GAME RVA 0x4d670, VA 0x44d670).
pub const TRAFFIC_GENERATOR_SAVE_DATA_ENTRY: u32 = 0x44d670;

/// FUNCTION: GAME RVA 0x4d670, VA 0x44d670 (`game/ai/C_person_traffic.cpp:346-364`
/// at mafia-re pin c894500, `C_traffic_generator::SaveData`): writes the v1
/// mission chunk layout (`version = 1`, `no_range` as 1 byte, 5 floats,
/// `max_active`, `num_models`, `num_models` 17-byte model names, and when
/// `num_models > 0` the `num_models` `i32` counts). Returns `false` without
/// writing if `models.len() != model_counts.len()` or the count overflows `i32`.
pub fn traffic_generator_save_data(state: &TrafficGeneratorState, out: &mut Vec<u8>) -> bool {
    if state.models.len() != state.model_counts.len() {
        return false;
    }
    let num_models = match i32::try_from(state.models.len()) {
        Ok(n) => n,
        Err(_) => return false,
    };
    out.extend_from_slice(&TRAFFIC_DATA_VERSION.to_le_bytes());
    out.push(u8::from(state.no_range));
    out.extend_from_slice(&state.range.to_le_bytes());
    out.extend_from_slice(&state.max_dist.to_le_bytes());
    out.extend_from_slice(&state.activate_min.to_le_bytes());
    out.extend_from_slice(&state.activate_max.to_le_bytes());
    out.extend_from_slice(&state.unknown_94.to_le_bytes());
    out.extend_from_slice(&state.max_active.to_le_bytes());
    out.extend_from_slice(&num_models.to_le_bytes());
    for name in &state.models {
        out.extend_from_slice(name);
    }
    if num_models > 0 {
        for &count in &state.model_counts {
            out.extend_from_slice(&count.to_le_bytes());
        }
    }
    true
}

/// Native `C_traffic_generator::SaveGameGetSize` entry (GAME RVA 0x4de00, VA 0x44de00).
pub const TRAFFIC_GENERATOR_SAVE_GAME_GET_SIZE_ENTRY: u32 = 0x44de00;

/// FUNCTION: GAME RVA 0x4de00, VA 0x44de00 (`game/ai/C_person_traffic.cpp:439-445`
/// at mafia-re pin c894500, `C_traffic_generator::SaveGameGetSize`): computes
/// `base_size + sizeof(S_traffic_generator_savegame) (10) + num_active * sizeof(S_traffic_element_savegame) (188)`
/// using checked arithmetic; returns `None` on negative inputs or `i32` overflow.
pub fn traffic_generator_save_game_get_size(
    state: &TrafficGeneratorState,
    base_size: i32,
) -> Option<i32> {
    if base_size < 0 || state.num_active < 0 {
        return None;
    }
    let header_size = i32::try_from(TRAFFIC_GENERATOR_SAVEGAME_HEADER_SIZE).ok()?;
    let record_size = i32::try_from(TRAFFIC_ELEMENT_SAVEGAME_RECORD_SIZE).ok()?;
    let elem_bytes = state.num_active.checked_mul(record_size)?;
    base_size.checked_add(header_size)?.checked_add(elem_bytes)
}

/// Backend callbacks for [`traffic_generator_save_game_save`]
/// (`C_person_traffic.cpp:449-505`).
pub trait TrafficGeneratorSaveGameSaveBackend {
    fn actor_save_game_save(&mut self, out: &mut Vec<u8>) -> bool;
    fn car_get_number(&self, car: ActorId) -> i32;
}

fn push_vec3_le(out: &mut Vec<u8>, v: [f32; 3]) {
    out.extend_from_slice(&v[0].to_le_bytes());
    out.extend_from_slice(&v[1].to_le_bytes());
    out.extend_from_slice(&v[2].to_le_bytes());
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

fn read_vec3_le(slice: &[u8], offset: usize) -> [f32; 3] {
    [
        read_f32_le(slice, offset),
        read_f32_le(slice, offset + 4),
        read_f32_le(slice, offset + 8),
    ]
}

/// Native `C_traffic_generator::SaveGameSave` entry (GAME RVA 0x4de20, VA 0x44de20).
pub const TRAFFIC_GENERATOR_SAVE_GAME_SAVE_ENTRY: u32 = 0x44de20;

/// FUNCTION: GAME RVA 0x4de20, VA 0x44de20 (`game/ai/C_person_traffic.cpp:448-505`
/// at mafia-re pin c894500, `C_traffic_generator::SaveGameSave`): writes base
/// `C_actor::SaveGameSave`, the packed 10-byte `S_traffic_generator_savegame`
/// header (`version = 1`), and one packed 188-byte `S_traffic_element_savegame`
/// record per active element. Rejects negative/mismatched `num_active`,
/// element indices above `u16::MAX`, or byte-count overflow without leaving
/// partial data in `out`.
pub fn traffic_generator_save_game_save(
    state: &TrafficGeneratorState,
    out: &mut Vec<u8>,
    backend: &mut impl TrafficGeneratorSaveGameSaveBackend,
) -> bool {
    let start_len = out.len();
    let expected_active = match usize::try_from(state.num_active) {
        Ok(n) => n,
        Err(_) => return false,
    };
    let mut active_indices = Vec::new();
    for (index, elem) in state.elements.iter().enumerate() {
        if elem.active {
            let idx16 = match u16::try_from(index) {
                Ok(v) => v,
                Err(_) => return false,
            };
            active_indices.push((index, idx16));
        }
    }
    if active_indices.len() != expected_active {
        return false;
    }
    let payload_bytes = match active_indices
        .len()
        .checked_mul(TRAFFIC_ELEMENT_SAVEGAME_RECORD_SIZE)
        .and_then(|n| n.checked_add(TRAFFIC_GENERATOR_SAVEGAME_HEADER_SIZE))
    {
        Some(bytes) => bytes,
        None => return false,
    };
    if !backend.actor_save_game_save(out) {
        out.truncate(start_len);
        return false;
    }
    out.reserve(payload_bytes);
    out.push(TRAFFIC_GENERATOR_SAVEGAME_VERSION);
    out.push(u8::from(state.active));
    out.extend_from_slice(&state.num_active.to_le_bytes());
    out.extend_from_slice(&state.spawn_timer.to_le_bytes());
    for (index, idx16) in active_indices {
        let elem = &state.elements[index];
        out.extend_from_slice(&idx16.to_le_bytes());
        out.push(u8::from(elem.dead));
        push_vec3_le(out, elem.pos);
        push_vec3_le(out, elem.dir);
        push_vec3_le(out, elem.velocity);
        push_vec3_le(out, elem.anim_pos);
        out.push(u8::from(elem.visible));
        out.extend_from_slice(&elem.dist.to_le_bytes());
        out.extend_from_slice(&elem.keep_alive.to_le_bytes());
        out.extend_from_slice(&elem.node.to_le_bytes());
        push_vec3_le(out, elem.target);
        out.extend_from_slice(&elem.node_width.to_le_bytes());
        out.extend_from_slice(&elem.prev_node.to_le_bytes());
        push_vec3_le(out, elem.way[0]);
        push_vec3_le(out, elem.way[1]);
        push_vec3_le(out, elem.way[2]);
        push_vec3_le(out, elem.way_dir);
        out.extend_from_slice(&elem.num_way.to_le_bytes());
        out.extend_from_slice(&elem.alpha.to_le_bytes());
        out.extend_from_slice(&elem.alpha_dir.to_le_bytes());
        out.extend_from_slice(&elem.energy.to_le_bytes());
        out.extend_from_slice(&elem.anim.to_le_bytes());
        out.extend_from_slice(&elem.anim_after.to_le_bytes());
        out.push(u8::from(elem.anim_once));
        out.push(u8::from(elem.anim_after_once));
        out.extend_from_slice(&elem.anim_time.to_le_bytes());
        out.extend_from_slice(&elem.ground_timer.to_le_bytes());
        out.extend_from_slice(&elem.wait_time.to_le_bytes());
        out.push(u8::from(elem.line_walk));
        out.extend_from_slice(&elem.unknown_198.to_le_bytes());
        out.push(u8::from(elem.running));
        out.push(u8::from(elem.turning));
        out.push(u8::from(elem.fleeing));
        out.extend_from_slice(&elem.panic_time.to_le_bytes());
        out.push(elem.mega_panic);
        out.push(u8::from(elem.made_human));
        let car_guid = match elem.car {
            Some(car) => backend.car_get_number(car),
            None => -1,
        };
        out.extend_from_slice(&car_guid.to_le_bytes());
    }
    true
}

/// Backend callbacks for [`traffic_generator_save_game_load`]
/// (`C_person_traffic.cpp:510-583`).
pub trait TrafficGeneratorSaveGameLoadBackend {
    fn elem_deactivate(&mut self, index: usize, elem: &mut TrafficElementRecord);
    fn actor_save_game_load(&mut self, buf: &[u8], cursor: &mut usize) -> bool;
    fn frame_set_pos(&mut self, frame: FrameId, pos: [f32; 3]);
    fn frame_set_dir(&mut self, frame: FrameId, dir: [f32; 3], roll: f32);
    fn frame_update(&mut self, frame: FrameId);
    fn elem_activate_free(
        &mut self,
        index: usize,
        elem: &mut TrafficElementRecord,
        both_nets: bool,
        look_ahead: bool,
    );
    fn get_actor_from_guid(&self, guid: i32) -> Option<(ActorId, u32)>;
    fn elem_set_alpha(&mut self, index: usize, frame: FrameId, alpha: f32);
}

/// Native `C_traffic_generator::SaveGameLoad` entry (GAME RVA 0x4e120, VA 0x44e120).
pub const TRAFFIC_GENERATOR_SAVE_GAME_LOAD_ENTRY: u32 = 0x44e120;

/// FUNCTION: GAME RVA 0x4e120, VA 0x44e120 (`game/ai/C_person_traffic.cpp:509-583`
/// at mafia-re pin c894500, `C_traffic_generator::SaveGameLoad`): deactivates
/// all active elements, reads base `C_actor::SaveGameLoad`, validates the
/// packed 10-byte header (`version == 1`), guards against negative counts,
/// multiplication/addition overflow, truncation, and out-of-bounds element
/// indices, then restores each element's pose, `WEBF_PEDESTRIAN` flags,
/// `ActivateFree(false, false)`, fields (forcing `alpha = 1.0`, `anim = 0`,
/// `anim_next = saved.anim`), and `ACTOR_CAR`-filtered car GUID link.
pub fn traffic_generator_save_game_load(
    state: &mut TrafficGeneratorState,
    buf: &[u8],
    cursor: &mut usize,
    backend: &mut impl TrafficGeneratorSaveGameLoadBackend,
) -> bool {
    for (index, elem) in state.elements.iter_mut().enumerate() {
        if elem.active {
            backend.elem_deactivate(index, elem);
            elem.active = false;
            state.num_active = state.num_active.saturating_sub(1);
        }
    }
    if !backend.actor_save_game_load(buf, cursor) {
        return false;
    }
    let header_end = match cursor.checked_add(TRAFFIC_GENERATOR_SAVEGAME_HEADER_SIZE) {
        Some(end) if end <= buf.len() => end,
        _ => return false,
    };
    let header = &buf[*cursor..header_end];
    if header[0] != TRAFFIC_GENERATOR_SAVEGAME_VERSION {
        return false;
    }
    let saved_active = header[1] != 0;
    let saved_num_active = read_i32_le(header, 2);
    let saved_spawn_timer = read_u32_le(header, 6);
    let record_count = match usize::try_from(saved_num_active) {
        Ok(n) => n,
        Err(_) => return false,
    };
    let records_bytes = match record_count.checked_mul(TRAFFIC_ELEMENT_SAVEGAME_RECORD_SIZE) {
        Some(bytes) => bytes,
        None => return false,
    };
    let total_end = match header_end.checked_add(records_bytes) {
        Some(end) if end <= buf.len() => end,
        _ => return false,
    };
    let mut seen_indices = vec![false; state.elements.len()];
    for j in 0..record_count {
        let rec_off = header_end + j * TRAFFIC_ELEMENT_SAVEGAME_RECORD_SIZE;
        let idx = read_u16_le(buf, rec_off) as usize;
        if idx >= state.elements.len() || seen_indices[idx] {
            return false;
        }
        seen_indices[idx] = true;
    }
    state.active = saved_active;
    state.num_active = 0;
    state.spawn_timer = saved_spawn_timer;
    *cursor = header_end;
    for _ in 0..record_count {
        let rec = &buf[*cursor..*cursor + TRAFFIC_ELEMENT_SAVEGAME_RECORD_SIZE];
        let n = read_u16_le(rec, 0x0) as usize;
        if let Some(frame) = state.elements[n].frame {
            let pos = read_vec3_le(rec, 0x3);
            let dir = read_vec3_le(rec, 0xf);
            backend.frame_set_pos(frame, pos);
            backend.frame_set_dir(frame, dir, 0.0);
            backend.frame_update(frame);
            state.elements[n].web_flags = TRAFFIC_WEBF_PEDESTRIAN;
            backend.elem_activate_free(n, &mut state.elements[n], false, false);
            let elem = &mut state.elements[n];
            elem.active = true;
            elem.dead = rec[0x2] != 0;
            elem.pos = pos;
            elem.dir = dir;
            elem.velocity = read_vec3_le(rec, 0x1b);
            elem.anim_pos = read_vec3_le(rec, 0x27);
            elem.visible = rec[0x33] != 0;
            elem.dist = read_f32_le(rec, 0x34);
            elem.keep_alive = read_i32_le(rec, 0x38);
            elem.node = read_i32_le(rec, 0x3c);
            elem.target = read_vec3_le(rec, 0x40);
            elem.node_width = read_f32_le(rec, 0x4c);
            elem.prev_node = read_i32_le(rec, 0x50);
            elem.way[0] = read_vec3_le(rec, 0x54);
            elem.way[1] = read_vec3_le(rec, 0x60);
            elem.way[2] = read_vec3_le(rec, 0x6c);
            elem.way_dir = read_vec3_le(rec, 0x78);
            elem.num_way = read_i32_le(rec, 0x84);
            elem.alpha = 1.0;
            elem.alpha_dir = read_i32_le(rec, 0x8c);
            elem.energy = read_f32_le(rec, 0x90);
            elem.anim = 0;
            elem.anim_next = read_i32_le(rec, 0x94);
            elem.anim_after = read_i32_le(rec, 0x98);
            elem.anim_once = rec[0x9c] != 0;
            elem.anim_after_once = rec[0x9d] != 0;
            elem.anim_time = read_i32_le(rec, 0x9e);
            elem.ground_timer = read_i32_le(rec, 0xa2);
            elem.wait_time = read_i32_le(rec, 0xa6);
            elem.line_walk = rec[0xaa] != 0;
            elem.unknown_198 = read_i32_le(rec, 0xab);
            elem.running = rec[0xaf] != 0;
            elem.turning = rec[0xb0] != 0;
            elem.fleeing = rec[0xb1] != 0;
            elem.panic_time = read_i32_le(rec, 0xb2);
            elem.mega_panic = rec[0xb6];
            elem.made_human = rec[0xb7] != 0;
            let car_guid = read_i32_le(rec, 0xb8);
            elem.car = match backend.get_actor_from_guid(car_guid) {
                Some((actor, actor_type)) if actor_type == ACTOR_TYPE_CAR => Some(actor),
                _ => None,
            };
            state.num_active = state.num_active.saturating_add(1);
            backend.elem_set_alpha(n, frame, 1.0);
        }
        *cursor += TRAFFIC_ELEMENT_SAVEGAME_RECORD_SIZE;
    }
    debug_assert_eq!(*cursor, total_end);
    true
}

/// Backend callbacks for [`traffic_generator_game_done`]
/// (`C_person_traffic.cpp:657-666`).
pub trait TrafficGeneratorGameDoneBackend {
    fn elem_destroy_model(&mut self, index: usize, elem: &mut TrafficElementRecord);
    fn actor_game_done(&mut self);
}

/// Native `C_traffic_generator::GameDone` entry (GAME RVA 0x4e7f0, VA 0x44e7f0).
pub const TRAFFIC_GENERATOR_GAME_DONE_ENTRY: u32 = 0x44e7f0;

/// FUNCTION: GAME RVA 0x4e7f0, VA 0x44e7f0 (`game/ai/C_person_traffic.cpp:656-666`
/// at mafia-re pin c894500, `C_traffic_generator::GameDone`): calls
/// `DestroyModel()` on every element in forward order, frees the elements array
/// and resets `num_elements = 0`, delegates to `C_actor::GameDone()`, and
/// restores `max_active = max_active_orig`.
pub fn traffic_generator_game_done(
    state: &mut TrafficGeneratorState,
    backend: &mut impl TrafficGeneratorGameDoneBackend,
) {
    let count = (state.num_elements.max(0) as usize).min(state.elements.len());
    for index in 0..count {
        backend.elem_destroy_model(index, &mut state.elements[index]);
    }
    state.elements.clear();
    state.num_elements = 0;
    state.num_active = 0;
    backend.actor_game_done();
    state.max_active = state.max_active_orig;
}

fn can_activate_traffic_element(
    elem: &TrafficElementRecord,
    index: usize,
    police_last: i32,
) -> bool {
    if is_traffic_police_kind(elem.model_type[2]) {
        police_last >= 0 && index <= police_last as usize
    } else {
        true
    }
}

/// Backend callbacks for [`traffic_generator_ai`] (`C_person_traffic.cpp:839-885`).
pub trait TrafficGeneratorAiBackend {
    fn elem_activate(
        &mut self,
        index: usize,
        elem: &mut TrafficElementRecord,
        forced: bool,
        activate_min: f32,
        activate_max: f32,
    ) -> bool;
    fn set_act_state(&mut self, state: i32);
}

/// Native `C_traffic_generator::AI` entry (GAME RVA 0x4edb0, VA 0x44edb0).
pub const TRAFFIC_GENERATOR_AI_ENTRY: u32 = 0x44edb0;

/// FUNCTION: GAME RVA 0x4edb0, VA 0x44edb0 (`game/ai/C_person_traffic.cpp:838-885`
/// at mafia-re pin c894500, `C_traffic_generator::AI`): returns immediately when
/// `!all_visible`. While `active && num_active < max_active`, activates all
/// eligible elements on `first_frame` (clearing `first_frame`), or otherwise
/// accumulates `spawn_timer` and at `>= 113` ms resets it and scans round-robin
/// from `next_try` to activate one element, advancing `next_try`. Switches to
/// `ACTSTATE_INACTIVE` when `num_active == 0 && !active`, and decrements
/// `t_scream` when positive.
pub fn traffic_generator_ai(
    state: &mut TrafficGeneratorState,
    globals: &mut TrafficGeneratorGlobals,
    time: u32,
    backend: &mut impl TrafficGeneratorAiBackend,
) {
    if !globals.all_visible {
        return;
    }
    let num_elements = (state.num_elements.max(0) as usize).min(state.elements.len());
    if state.active && state.num_active < state.max_active {
        if globals.first_frame {
            for i in 0..num_elements {
                let eligible = {
                    let e = &state.elements[i];
                    !e.active
                        && e.frame.is_some()
                        && can_activate_traffic_element(e, i, state.police_last)
                        && !e.made_human
                };
                if !eligible {
                    continue;
                }
                if backend.elem_activate(
                    i,
                    &mut state.elements[i],
                    true,
                    state.activate_min,
                    state.activate_max,
                ) {
                    state.elements[i].active = true;
                    state.num_active = state.num_active.saturating_add(1);
                }
                if state.num_active >= state.max_active {
                    break;
                }
            }
            globals.first_frame = false;
        } else {
            state.spawn_timer = state.spawn_timer.saturating_add(time);
            if state.spawn_timer >= 113 {
                state.spawn_timer = 0;
                if num_elements > 0 {
                    let start = if state.next_try >= 0 && (state.next_try as usize) < num_elements {
                        state.next_try as usize
                    } else {
                        0
                    };
                    let mut i = start;
                    loop {
                        let eligible = {
                            let e = &state.elements[i];
                            !e.active
                                && e.frame.is_some()
                                && !e.made_human
                                && can_activate_traffic_element(e, i, state.police_last)
                        };
                        if eligible
                            && backend.elem_activate(
                                i,
                                &mut state.elements[i],
                                false,
                                state.activate_min,
                                state.activate_max,
                            )
                        {
                            state.elements[i].active = true;
                            state.num_active = state.num_active.saturating_add(1);
                            break;
                        }
                        i += 1;
                        if i >= num_elements {
                            i = 0;
                        }
                        if i == start {
                            break;
                        }
                    }
                    let mut next = start + 1;
                    if next >= num_elements {
                        next = 0;
                    }
                    state.next_try = next as i32;
                }
            }
        }
    }
    if state.num_active == 0 && !state.active {
        state.act_state = ACTOR_STATE_INACTIVE;
        backend.set_act_state(ACTOR_STATE_INACTIVE);
    }
    if globals.t_scream > 0 {
        let reduced = i64::from(globals.t_scream) - i64::from(time);
        globals.t_scream = reduced.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    }
}

/// Instance state of `C_don_ocas` (`C_person_traffic.h:713-726`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DonOcasState {
    pub actor_type: u32,
    pub game_init_called: bool,
    pub not_saved: bool,
}

impl Default for DonOcasState {
    fn default() -> Self {
        Self {
            actor_type: ACTOR_TYPE_DON_OCAS,
            game_init_called: false,
            not_saved: false,
        }
    }
}

/// Base `C_actor::GameInit` sink for [`don_ocas_game_init`].
pub trait DonOcasGameInitBackend {
    fn actor_game_init(&mut self);
}

/// Native `C_don_ocas::GameInit` entry (GAME RVA 0x4c690, VA 0x44c690).
pub const DON_OCAS_GAME_INIT_ENTRY: u32 = 0x44c690;

/// FUNCTION: GAME RVA 0x4c690, VA 0x44c690 (`game/ai/C_person_traffic.cpp:90-95`
/// at mafia-re pin c894500, `C_don_ocas::GameInit`): calls base
/// `C_actor::GameInit()` and sets `not_saved = true`.
pub fn don_ocas_game_init(state: &mut DonOcasState, backend: &mut impl DonOcasGameInitBackend) {
    backend.actor_game_init();
    state.game_init_called = true;
    state.not_saved = true;
}

fn normalize_vec3_mrg(v: &mut [f32; 3]) {
    const MRG_ZERO: f32 = 1e-8;
    let sq = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if (sq - 1.0).abs() < MRG_ZERO {
        return;
    }
    if sq < MRG_ZERO {
        if v[0] != 0.0 {
            v[0] = if v[0] < 0.0 { -1.0 } else { 1.0 };
        } else if v[2] != 0.0 {
            v[2] = if v[2] < 0.0 { -1.0 } else { 1.0 };
        } else {
            v[1] = if v[1] < 0.0 { -1.0 } else { 1.0 };
        }
        return;
    }
    let inv = 1.0 / sq.sqrt();
    v[0] *= inv;
    v[1] *= inv;
    v[2] *= inv;
}

fn dot_vec3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub_vec3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// Native `C_don_ocas::IsPossibleColl` entry (GAME RVA 0x4c6a0, VA 0x44c6a0).
pub const DON_OCAS_IS_POSSIBLE_COLL_ENTRY: u32 = 0x44c6a0;

/// FUNCTION: GAME RVA 0x4c6a0, VA 0x44c6a0 (`game/ai/C_person_traffic.cpp:101-165`
/// at mafia-re pin c894500, `C_don_ocas::IsPossibleColl`): scans active, framed,
/// living, non-`hit_wait` pedestrians in `array` from the back. Sweeps a sphere
/// of `radius + 1.2` around `pos + (0, 0.7, 0)` moving by normalized `dir`
/// scaled by animation speed (`ANIM_RUN1 => 20.0`, `ANIM_WALK1 => 7.0`, else
/// `anim_end` when `machine.track != -1`, else `0.1`), updating `dist` and
/// returning `true` whenever the first-contact parameter satisfies
/// `t > *dist && t >= 0.0`.
pub fn don_ocas_is_possible_coll(
    elements: &[TrafficElementRecord],
    pos: [f32; 3],
    dir: [f32; 3],
    radius: f32,
    dist: &mut f32,
) -> bool {
    let mut ret = false;
    for elem in elements.iter().rev() {
        if !elem.active || elem.frame.is_none() || elem.dead {
            continue;
        }
        let mut d = elem.dir;
        normalize_vec3_mrg(&mut d);
        match elem.anim {
            TRAFFIC_ANIM_RUN1 => {
                d[0] *= 20.0;
                d[1] *= 20.0;
                d[2] *= 20.0;
            }
            TRAFFIC_ANIM_WALK1 => {
                d[0] *= 7.0;
                d[1] *= 7.0;
                d[2] *= 7.0;
            }
            _ => {
                if elem.machine_track != -1 {
                    d = elem.anim_end;
                } else {
                    d[0] *= 0.1;
                    d[1] *= 0.1;
                    d[2] *= 0.1;
                }
            }
        }
        if elem.hit_wait {
            continue;
        }
        let center = [elem.pos[0], elem.pos[1] + 0.7, elem.pos[2]];
        let a = sub_vec3(center, pos);
        let b = sub_vec3(d, dir);
        let r = radius + 1.2;
        let a_dot_a = dot_vec3(a, a);
        let r_sq = r * r;
        let t = if a_dot_a <= r_sq {
            0.0
        } else {
            let aa = dot_vec3(b, b);
            if aa <= 0.0 {
                -1.0
            } else {
                let bb = dot_vec3(b, a) * 2.0;
                let disc = bb * bb - (a_dot_a - r_sq) * aa * 4.0;
                if disc < 0.0 {
                    disc
                } else {
                    let s = disc.sqrt();
                    let inv = 1.0 / (aa * 2.0);
                    let t1 = (s - bb) * inv;
                    let t2 = (-bb - s) * inv;
                    if t1 < t2 {
                        t1
                    } else {
                        t2
                    }
                }
            }
        };
        if t > *dist && t >= 0.0 {
            *dist = t;
            ret = true;
        }
    }
    ret
}

/// Colliding actor summary for [`don_ocas_collision`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DonOcasCollider {
    pub actor: ActorId,
    pub actor_type: u32,
    /// `((C_car *)act)->GetOwner(0)` when `actor_type == ACTOR_TYPE_CAR`.
    pub car_driver_owner: Option<ActorId>,
}

/// Backend callbacks for [`don_ocas_collision`] (`C_person_traffic.cpp:170-217`).
pub trait DonOcasCollisionBackend {
    fn end_mavani_na_taxi(&mut self, index: usize, elem: &mut TrafficElementRecord);
    fn police_assault_officer(&mut self, offender: Option<ActorId>);
    fn elem_hit(
        &mut self,
        index: usize,
        elem: &mut TrafficElementRecord,
        hit_type: i32,
        hit_dir: [f32; 3],
        part: u32,
        attacker: Option<ActorId>,
        damage: f32,
    );
    fn create_sound_frame(&mut self) -> Option<FrameId>;
    fn play_run_over_sound(&mut self, sound: FrameId, pos: [f32; 3], sound_id: u32);
    fn police_is_active(&self) -> bool;
    fn police_next_na_sracky_soudruh(&mut self, offender: Option<ActorId>);
    fn elem_deactivate(&mut self, index: usize, elem: &mut TrafficElementRecord);
}

/// Native `C_don_ocas::Collision` entry (GAME RVA 0x4ca50, VA 0x44ca50).
pub const DON_OCAS_COLLISION_ENTRY: u32 = 0x44ca50;

/// FUNCTION: GAME RVA 0x4ca50, VA 0x44ca50 (`game/ai/C_person_traffic.cpp:169-217`
/// at mafia-re pin c894500, `C_don_ocas::Collision`): finds the pedestrian for
/// `frame` from the back of `elements` (`GetElemFromFrame`), returns `false` if
/// absent, otherwise cancels taxi waving, reports police assault for police
/// pedestrians (using `car->GetOwner(0)` for `ACTOR_CAR`), and when visible or
/// within 20 m (`< 400.0` squared) of `cam_pos` delivers a `HIT_IN_CAR` hit of
/// `|v2| * 4.2`, plays `SOUND_RUN_OVER` at `pos + (0, 1, 0)` when `|v2|^2 > 25`,
/// and reports vehicular homicide (`NextNaSrackySoudruh`) when `ACTOR_CAR`,
/// `energy <= 0`, and police are active; otherwise deactivates the pedestrian.
pub fn don_ocas_collision(
    elements: &mut [TrafficElementRecord],
    act: Option<DonOcasCollider>,
    v2: [f32; 3],
    frame: FrameId,
    cam_pos: [f32; 3],
    backend: &mut impl DonOcasCollisionBackend,
) -> bool {
    let index = match (0..elements.len())
        .rev()
        .find(|&i| elements[i].frame == Some(frame))
    {
        Some(i) => i,
        None => return false,
    };
    let elem = &mut elements[index];
    backend.end_mavani_na_taxi(index, elem);
    elem.waving = false;
    if let Some(collider) = act {
        if is_traffic_police_kind(elem.model_type[2]) {
            if collider.actor_type != ACTOR_TYPE_CAR {
                backend.police_assault_officer(Some(collider.actor));
            } else {
                backend.police_assault_officer(collider.car_driver_owner);
            }
        }
    }
    let near_cam = if elem.visible {
        true
    } else {
        let diff = sub_vec3(cam_pos, elem.frame_world_pos);
        dot_vec3(diff, diff) < 400.0
    };
    if near_cam {
        let v2_sq = dot_vec3(v2, v2);
        let damage = v2_sq.sqrt() * 4.2;
        backend.elem_hit(
            index,
            elem,
            TRAFFIC_HIT_IN_CAR,
            v2,
            TRAFFIC_HIT_PART_BODY,
            act.map(|c| c.actor),
            damage,
        );
        if v2_sq > 25.0 {
            if let Some(sound) = backend.create_sound_frame() {
                let sound_pos = [elem.pos[0], elem.pos[1] + 1.0, elem.pos[2]];
                backend.play_run_over_sound(sound, sound_pos, TRAFFIC_SOUND_RUN_OVER);
            }
        }
        if let Some(collider) = act {
            if collider.actor_type == ACTOR_TYPE_CAR
                && elem.energy <= 0.0
                && backend.police_is_active()
            {
                backend.police_next_na_sracky_soudruh(collider.car_driver_owner);
            }
        }
    } else {
        backend.elem_deactivate(index, elem);
    }
    true
}

/// FUNCTION: GAME RVA 0x1b05d0, VA 0x5b05d0 (`game/mission/game.cpp:4507-4519`,
/// `C_game::DelFramePlacement` at pin fe7e746): removes the single last-listed
/// placement of `frame` (swap-remove with `break`, scanning from the back).
/// Returns whether an entry was removed.
///
/// Verified in reference: `game/mission/game.cpp` belongs to Game.exe and the
/// marker is `// FUNCTION: GAME 0x5b05d0` (code, not a data offset and not
/// another binary). RVA `0x1b05d0` = `0x5b05d0 - 0x400000`; VA
/// `0x400000 + 0x1b05d0` = `0x5b05d0`. The RVA appears in neither
/// `docs/rewrite-overlay.json` nor `docs/progress.json`. No original-runtime
/// validation is claimed.
pub fn del_frame_placement(list: &mut Vec<FramePlacement>, frame: FrameId) -> bool {
    for index in (0..list.len()).rev() {
        if list[index].frame == frame {
            list.swap_remove(index);
            return true;
        }
    }
    false
}

/// Native `C_program::SetEvent` sink for the timeout/player script events
/// below (`Timer_TimeOut`, `PFire_Fire`, `PHorn_Horn`, `WFall_Player`).
pub trait ScriptEventBackend {
    fn set_event(&mut self, program: u32, event: i32);
}

impl GameInlineState {
    /// FUNCTION: GAME RVA 0x1b0660, VA 0x5b0660 (`game/mission/game.cpp:4522-4527`,
    /// `C_game::Timer_TimeOut` at pin fe7e746): fires the staged timeout event
    /// where a program is staged (`0` is the native NULL). Returns whether an
    /// event was fired.
    ///
    /// Verified in reference: `game/mission/game.cpp` belongs to Game.exe and
    /// the marker is `// FUNCTION: GAME 0x5b0660` (code, not a data offset and
    /// not another binary). RVA `0x1b0660` = `0x5b0660 - 0x400000`; VA
    /// `0x400000 + 0x1b0660` = `0x5b0660`. The RVA appears in neither
    /// `docs/rewrite-overlay.json` nor `docs/progress.json`. No
    /// original-runtime validation is claimed.
    pub fn timer_timeout(&self, backend: &mut impl ScriptEventBackend) -> bool {
        self.timeout.fire_external(backend)
    }

    /// FUNCTION: GAME RVA 0x1b0680, VA 0x5b0680 (`game/mission/game.cpp:4529-4534`,
    /// `C_game::PFire_Fire` at pin fe7e746): fires the staged player-fire event
    /// where a program is staged. Returns whether an event was fired.
    ///
    /// Verified in reference: `game/mission/game.cpp` belongs to Game.exe and
    /// the marker is `// FUNCTION: GAME 0x5b0680` (code, not a data offset and
    /// not another binary). RVA `0x1b0680` = `0x5b0680 - 0x400000`; VA
    /// `0x400000 + 0x1b0680` = `0x5b0680`. The RVA appears in neither
    /// `docs/rewrite-overlay.json` nor `docs/progress.json`. No
    /// original-runtime validation is claimed.
    pub fn pfire_fire(&self, backend: &mut impl ScriptEventBackend) -> bool {
        self.player_fire.fire_external(backend)
    }

    /// FUNCTION: GAME RVA 0x1b06a0, VA 0x5b06a0 (`game/mission/game.cpp:4536-4541`,
    /// `C_game::PHorn_Horn` at pin fe7e746): fires the staged player-horn event
    /// where a program is staged. Returns whether an event was fired.
    ///
    /// Verified in reference: `game/mission/game.cpp` belongs to Game.exe and
    /// the marker is `// FUNCTION: GAME 0x5b06a0` (code, not a data offset and
    /// not another binary). RVA `0x1b06a0` = `0x5b06a0 - 0x400000`; VA
    /// `0x400000 + 0x1b06a0` = `0x5b06a0`. The RVA appears in neither
    /// `docs/rewrite-overlay.json` nor `docs/progress.json`. No
    /// original-runtime validation is claimed.
    pub fn phorn_horn(&self, backend: &mut impl ScriptEventBackend) -> bool {
        self.player_horn.fire_external(backend)
    }

    /// FUNCTION: GAME RVA 0x1b06c0, VA 0x5b06c0 (`game/mission/game.cpp:4543-4548`,
    /// `C_game::WFall_Player` at pin fe7e746): fires the staged player-fall event
    /// where a program is staged. Returns whether an event was fired.
    ///
    /// Verified in reference: `game/mission/game.cpp` belongs to Game.exe and
    /// the marker is `// FUNCTION: GAME 0x5b06c0` (code, not a data offset and
    /// not another binary). RVA `0x1b06c0` = `0x5b06c0 - 0x400000`; VA
    /// `0x400000 + 0x1b06c0` = `0x5b06c0`. The RVA appears in neither
    /// `docs/rewrite-overlay.json` nor `docs/progress.json`. No
    /// original-runtime validation is claimed.
    pub fn wfall_player(&self, backend: &mut impl ScriptEventBackend) -> bool {
        self.player_wfall.fire_external(backend)
    }
}

/// Marker for one NPC-kill event (`game.h:255-260`, `S_npc_kill_event` at pin
/// fe7e746). Only the script handle, event and zero-padded 32-byte name
/// participate here; program lifetime stays with the mission owner.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NpcKillEvent {
    pub program: u32,
    pub event: i32,
    pub name: [u8; 32],
}

/// Builds the zero-padded 32-byte name for [`NpcKillEvent`], mirroring the
/// native `memset(0)` + `strcpy`. Names of 31 bytes or more are truncated to
/// 31 bytes plus the terminator (host accommodation; the reference callers
/// pass short frame names).
pub fn npc_kill_name_bytes(name: &str) -> [u8; 32] {
    let mut out = [0u8; 32];
    let bytes = name.as_bytes();
    let len = bytes.len().min(31);
    out[..len].copy_from_slice(&bytes[..len]);
    out
}

/// FUNCTION: GAME RVA 0x1b06e0, VA 0x5b06e0 (`game/mission/game.cpp:4550-4560`,
/// `C_game::AddNPCKillEvent` at pin fe7e746): appends the script, event and
/// name. The native `memset` + `strcpy` pair is the zero-padded name above.
///
/// Verified in reference: `game/mission/game.cpp` belongs to Game.exe and the
/// marker is `// FUNCTION: GAME 0x5b06e0` (code, not a data offset and not
/// another binary). RVA `0x1b06e0` = `0x5b06e0 - 0x400000`; VA
/// `0x400000 + 0x1b06e0` = `0x5b06e0`. The RVA appears in neither
/// `docs/rewrite-overlay.json` nor `docs/progress.json`. No original-runtime
/// validation is claimed.
pub fn add_npc_kill_event(events: &mut Vec<NpcKillEvent>, program: u32, event: i32, name: &str) {
    events.push(NpcKillEvent {
        program,
        event,
        name: npc_kill_name_bytes(name),
    });
}

fn npc_stored_name_len(stored: &[u8; 32]) -> usize {
    stored.iter().position(|&b| b == 0).unwrap_or(32)
}

fn npc_name_matches(stored: &[u8; 32], wanted: &str) -> bool {
    let len = npc_stored_name_len(stored);
    let stored_slice = &stored[..len];
    let wanted_bytes = wanted.as_bytes();
    if stored_slice.len() != wanted_bytes.len() {
        return false;
    }
    stored_slice
        .iter()
        .zip(wanted_bytes.iter())
        .all(|(&a, &b)| a.eq_ignore_ascii_case(&b))
}

/// FUNCTION: GAME RVA 0x1b0750, VA 0x5b0750 (`game/mission/game.cpp:4562-4576`,
/// `C_game::Do_NPCKillEvent` at pin fe7e746): fires every staged event whose
/// name matches the basename after the last `\` (ASCII-case-insensitive,
/// scanned from the back). Returns the number of fired events.
///
/// Verified in reference: `game/mission/game.cpp` belongs to Game.exe and the
/// marker is `// FUNCTION: GAME 0x5b0750` (code, not a data offset and not
/// another binary). RVA `0x1b0750` = `0x5b0750 - 0x400000`; VA
/// `0x400000 + 0x1b0750` = `0x5b0750`. The RVA appears in neither
/// `docs/rewrite-overlay.json` nor `docs/progress.json`. No original-runtime
/// validation is claimed.
pub fn do_npc_kill_event(
    events: &[NpcKillEvent],
    label: &str,
    backend: &mut impl ScriptEventBackend,
) -> usize {
    let base = label.rsplit('\\').next().unwrap_or(label);
    let mut fired = 0;
    for entry in events.iter().rev() {
        if npc_name_matches(&entry.name, base) {
            backend.set_event(entry.program, entry.event);
            fired += 1;
        }
    }
    fired
}

/// Small vector helpers for [`get_tangents`].
fn cross_vec(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// FUNCTION: GAME RVA 0x1b1b60, VA 0x5b1b60 (`game/mission/game.cpp:4787-4802`,
/// `C_game::GetTangents` at pin fe7e746): the two axes perpendicular to
/// `normal` and to each other (`u` horizontal, `v` completing them; world x/z
/// for a vertical normal).
///
/// Verified in reference: `game/mission/game.cpp` belongs to Game.exe and the
/// marker is `// FUNCTION: GAME 0x5b1b60` (code, not a data offset and not
/// another binary). RVA `0x1b1b60` = `0x5b1b60 - 0x400000`; VA
/// `0x400000 + 0x1b1b60` = `0x5b1b60`. The RVA appears in neither
/// `docs/rewrite-overlay.json` nor `docs/progress.json`. No original-runtime
/// validation is claimed.
pub fn get_tangents(normal: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    const MRG_ZERO: f32 = 1e-8;
    if normal[0].abs() < MRG_ZERO && normal[2].abs() < MRG_ZERO {
        return ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    }
    let up = [0.0, 1.0, 0.0];
    let mut u = cross_vec(normal, up);
    let v = cross_vec(u, normal);
    u = cross_vec(normal, v);
    (u, v)
}

/// Number of track-projector slots (`game.h:511`, `track_projectors[100]` at
/// pin fe7e746).
pub const TRACK_PROJECTOR_COUNT: i32 = 100;

/// FUNCTION: GAME RVA 0x1b1d50, VA 0x5b1d50 (`game/mission/game.cpp:4819-4824`,
/// `C_game::NextTrackProjector` at pin fe7e746): advances the projector index,
/// wrapping at 100.
///
/// Verified in reference: `game/mission/game.cpp` belongs to Game.exe and the
/// marker is `// FUNCTION: GAME 0x5b1d50` (code, not a data offset and not
/// another binary). RVA `0x1b1d50` = `0x5b1d50 - 0x400000`; VA
/// `0x400000 + 0x1b1d50` = `0x5b1d50`. The RVA appears in neither
/// `docs/rewrite-overlay.json` nor `docs/progress.json`. No original-runtime
/// validation is claimed.
pub fn advance_track_projector(next: &mut i32) {
    *next += 1;
    if *next >= TRACK_PROJECTOR_COUNT {
        *next = 0;
    }
}

/// Minimal projector slot for [`clear_projectors_for_frame`]: the projector
/// frame (`None` is the native NULL) and the frame the track is on.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TrackProjectorSlot {
    pub frame: Option<FrameId>,
    pub hit_frame: Option<FrameId>,
}

/// Native projector-frame sink for [`clear_projectors_for_frame`].
pub trait ProjectorFrameBackend {
    fn set_frame_off(&mut self, frame: FrameId);
}

/// FUNCTION: GAME RVA 0x1b1d70, VA 0x5b1d70 (`game/mission/game.cpp:4826-4834`,
/// `C_game::ClearProjectorsForFrame` at pin fe7e746): switches off every
/// projector frame whose track is on `frame`, scanning from the back. Slots
/// without a projector frame are skipped (host accommodation; the native
/// dereference assumes one is present).
///
/// Verified in reference: `game/mission/game.cpp` belongs to Game.exe and the
/// marker is `// FUNCTION: GAME 0x5b1d70` (code, not a data offset and not
/// another binary). RVA `0x1b1d70` = `0x5b1d70 - 0x400000`; VA
/// `0x400000 + 0x1b1d70` = `0x5b1d70`. The RVA appears in neither
/// `docs/rewrite-overlay.json` nor `docs/progress.json`. No original-runtime
/// validation is claimed.
pub fn clear_projectors_for_frame(
    slots: &[TrackProjectorSlot],
    frame: Option<FrameId>,
    backend: &mut impl ProjectorFrameBackend,
) {
    for slot in slots.iter().rev() {
        if slot.hit_frame == frame {
            if let Some(projector) = slot.frame {
                backend.set_frame_off(projector);
            }
        }
    }
}

/// Actor entry for [`invalidate_coll`]: only the entity filter and the last
/// move collision participate here; human behavior stays with the actor owner.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MoveCollActor {
    pub actor: ActorId,
    pub is_entity: bool,
    pub move_coll: Option<u32>,
}

/// FUNCTION: GAME RVA 0x1afdb0, VA 0x5afdb0 (`game/mission/game.cpp:4326-4342`,
/// `C_game::InvalidateColl` at pin fe7e746): every entity of the active list,
/// then of the inactive list, whose last move ran into `coll` forgets it.
///
/// Verified in reference: `game/mission/game.cpp` belongs to Game.exe and the
/// marker is `// FUNCTION: GAME 0x5afdb0` (code, not a data offset and not
/// another binary). RVA `0x1afdb0` = `0x5afdb0 - 0x400000`; VA
/// `0x400000 + 0x1afdb0` = `0x5afdb0`. The RVA appears in neither
/// `docs/rewrite-overlay.json` nor `docs/progress.json`. No original-runtime
/// validation is claimed.
pub fn invalidate_coll(active: &mut [MoveCollActor], inactive: &mut [MoveCollActor], coll: u32) {
    for list in [active, inactive] {
        for entry in list.iter_mut().rev() {
            if entry.is_entity && entry.move_coll == Some(coll) {
                entry.move_coll = None;
            }
        }
    }
}

/// FUNCTION: GAME RVA 0x1ae430, VA 0x5ae430 (`game/mission/game.cpp:3918-3934`,
/// `C_game::ClearFrameFromFireHole` at pin fe7e746): pure selection half.
/// Returns the holes whose parent chain contains `target`, in slot order. The
/// `LinkTo(NULL, 0)` unlink stays with the scene owner, which consumes the
/// returned list.
///
/// Verified in reference: `game/mission/game.cpp` belongs to Game.exe and the
/// marker is `// FUNCTION: GAME 0x5ae430` (code, not a data offset and not
/// another binary). RVA `0x1ae430` = `0x5ae430 - 0x400000`; VA
/// `0x400000 + 0x1ae430` = `0x5ae430`. The RVA appears in neither
/// `docs/rewrite-overlay.json` nor `docs/progress.json`. No original-runtime
/// validation is claimed.
pub fn clear_frame_from_fire_hole(
    holes: &[Option<FrameId>],
    parent_of: &impl Fn(FrameId) -> Option<FrameId>,
    target: FrameId,
) -> Vec<FrameId> {
    let mut out = Vec::new();
    for &hole in holes.iter() {
        let Some(start) = hole else {
            continue;
        };
        let mut cursor = parent_of(start);
        while let Some(frame) = cursor {
            if frame == target {
                out.push(start);
                break;
            }
            cursor = parent_of(frame);
        }
    }
    out
}

/// Which actor kind may be followed by [`set_human`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FollowableActorKind {
    Player,
    Entity,
    Other,
}

/// Native camera sink for [`set_human`].
pub trait CameraHumanBackend {
    fn set_player(&mut self, human: ActorId);
}

/// FUNCTION: GAME RVA 0x1a07e0, VA 0x5a07e0 (`game/mission/game.cpp:246-254`,
/// `C_game::SetHuman` at pin fe7e746): stages the camera human where `actor`
/// is a player or an entity and gives him to the camera behind the backend.
/// Returns whether the human was staged.
///
/// Verified in reference: `game/mission/game.cpp` belongs to Game.exe and the
/// marker is `// FUNCTION: GAME 0x5a07e0` (code, not a data offset and not
/// another binary). RVA `0x1a07e0` = `0x5a07e0 - 0x400000`; VA
/// `0x400000 + 0x1a07e0` = `0x5a07e0`. The RVA appears in neither
/// `docs/rewrite-overlay.json` nor `docs/progress.json`. No original-runtime
/// validation is claimed.
pub fn set_human(
    camera_human: &mut Option<ActorId>,
    actor: Option<ActorId>,
    kind: FollowableActorKind,
    backend: &mut impl CameraHumanBackend,
) -> bool {
    let Some(handle) = actor else {
        return false;
    };
    match kind {
        FollowableActorKind::Player | FollowableActorKind::Entity => {
            *camera_human = Some(handle);
            backend.set_player(handle);
            true
        }
        FollowableActorKind::Other => false,
    }
}

/// Marker for one driver model (`game.h:261-268`, `S_driver_man` at pin
/// fe7e746; game.h:280-286 at c894500). Only the compared model, car,
/// animation and formula flag participate here; animation and leg
/// visibility stay behind the backend. `S_driver_man` and its member names
/// are mafia-re working names, not original symbols.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DriverManEntry {
    pub model: FrameId,
    pub car: ActorId,
    pub anim: u32,
    pub formula: bool,
}

/// Native model sink for [`del_driver_man`].
pub trait DriverManBackend {
    fn stop_animation(&mut self, model: FrameId, anim: u32);
    fn show_legs(&mut self, model: FrameId);
}

/// FUNCTION: GAME RVA 0x1b0a80, VA 0x5b0a80 (`game/mission/game.cpp:4612-4626`,
/// `C_game::DelDriverMan` at pin fe7e746): stops the animation of the driver
/// model, shows its legs again and takes it out with the last entry in its
/// place. Returns whether an entry was removed.
///
/// Verified in reference: `game/mission/game.cpp` belongs to Game.exe and the
/// marker is `// FUNCTION: GAME 0x5b0a80` (code, not a data offset and not
/// another binary). RVA `0x1b0a80` = `0x5b0a80 - 0x400000`; VA
/// `0x400000 + 0x1b0a80` = `0x5b0a80`. The RVA appears in neither
/// `docs/rewrite-overlay.json` nor `docs/progress.json`. No original-runtime
/// validation is claimed.
pub fn del_driver_man(
    men: &mut Vec<DriverManEntry>,
    model: FrameId,
    backend: &mut impl DriverManBackend,
) -> bool {
    for index in (0..men.len()).rev() {
        if men[index].model == model {
            let entry = men[index];
            backend.stop_animation(entry.model, entry.anim);
            backend.show_legs(entry.model);
            men.swap_remove(index);
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    struct SectorLog {
        visited: Vec<FrameId>,
    }

    impl SectorLightBackend<FrameId> for SectorLog {
        fn add_sector_for_projector_lights(&mut self, sector: FrameId) {
            self.visited.push(sector);
        }
    }

    /// Indexed test graph: per frame its sector flag, its stored child
    /// count and its children by `GetChild` index (`None` is NULL). A frame
    /// id outside the table is an unreadable frame.
    struct SectorGraph {
        frames: Vec<(bool, u32, Vec<Option<FrameId>>)>,
    }

    impl SectorEnumFrames for SectorGraph {
        type Frame = FrameId;
        type Error = FrameId;

        fn is_sector(&self, frame: FrameId) -> Result<bool, FrameId> {
            Ok(self.frames.get(frame as usize).ok_or(frame)?.0)
        }
        fn num_children(&self, frame: FrameId) -> Result<u32, FrameId> {
            Ok(self.frames.get(frame as usize).ok_or(frame)?.1)
        }
        fn child(&self, frame: FrameId, index: u32) -> Result<Option<FrameId>, FrameId> {
            let children = &self.frames.get(frame as usize).ok_or(frame)?.2;
            Ok(children.get(index as usize).copied().flatten())
        }
    }

    struct TrackLog {
        loaded: Vec<String>,
    }

    impl AnimTrackBackend for TrackLog {
        type Handle = bool;

        fn load_track(&mut self, track: &str) -> bool {
            self.loaded.push(track.to_owned());
            true
        }
    }

    struct SubroutineLog {
        called: Vec<usize>,
    }

    impl DiffProgramBackend for SubroutineLog {
        fn call_subroutine(&mut self, index: usize) {
            self.called.push(index);
        }
    }

    fn placement(frame: FrameId) -> FramePlacement {
        FramePlacement { frame }
    }

    #[test]
    fn enum_sectors_registers_sectors_children_reversed() {
        // 0 (not a sector) -> [1 sector, 2 sector -> [3 sector], 4 plain].
        let graph = SectorGraph {
            frames: vec![
                (false, 3, vec![Some(1), Some(2), Some(4)]),
                (true, 0, vec![]),
                (true, 1, vec![Some(3)]),
                (true, 0, vec![]),
                (false, 0, vec![]),
            ],
        };
        let mut backend = SectorLog { visited: vec![] };
        assert_eq!(cb_enum_sectors(&graph, 0, &mut backend), Ok(()));
        // Self first, then GetChild(count-1) down to GetChild(0), depth first.
        assert_eq!(backend.visited, vec![2, 3, 1]);
    }

    #[test]
    fn enum_sectors_stops_at_null_child_or_unreadable_frame_keeping_prefix() {
        // The stored count names a third child GetChild cannot supply.
        let graph = SectorGraph {
            frames: vec![
                (true, 3, vec![Some(1), Some(2)]),
                (true, 0, vec![]),
                (true, 0, vec![]),
            ],
        };
        let mut backend = SectorLog { visited: vec![] };
        assert_eq!(
            cb_enum_sectors(&graph, 0, &mut backend),
            Err(CbEnumSectorsError::NullChild { index: 2 })
        );
        assert_eq!(backend.visited, vec![0]);
        // A child that cannot be read stops after the earlier sibling.
        let graph = SectorGraph {
            frames: vec![(false, 2, vec![Some(9), Some(1)]), (true, 0, vec![])],
        };
        let mut backend = SectorLog { visited: vec![] };
        assert_eq!(
            cb_enum_sectors(&graph, 0, &mut backend),
            Err(CbEnumSectorsError::Frame(9))
        );
        assert_eq!(backend.visited, vec![1]);
    }

    #[test]
    fn preload_anim_replaces_extension_with_tck() {
        let mut backend = TrackLog { loaded: vec![] };
        for (name, expected) in [
            ("walk.ani", "walk.tck"),
            ("walk", "walk.tck"),
            ("a.b.c", "a.tck"),
            ("", ".tck"),
        ] {
            assert!(preload_anim(&mut backend, name));
            assert_eq!(backend.loaded.last().unwrap(), expected);
        }
    }

    #[test]
    fn global_program_run_matches_last_case_insensitive_entry() {
        let programs = vec![
            DiffProgram {
                name: "Idle".to_owned(),
            },
            DiffProgram {
                name: "GameInit".to_owned(),
            },
            DiffProgram {
                name: "gameinit".to_owned(),
            },
        ];
        let mut backend = SubroutineLog { called: vec![] };
        assert!(global_program_run(&programs, "GAMEINIT", &mut backend));
        assert_eq!(backend.called, vec![2]);
    }

    #[test]
    fn global_program_run_reports_missing_program() {
        let mut backend = SubroutineLog { called: vec![] };
        assert!(!global_program_run(&[], "GameInit", &mut backend));
        let programs = vec![DiffProgram {
            name: "Idle".to_owned(),
        }];
        assert!(!global_program_run(&programs, "GameInit", &mut backend));
        assert!(backend.called.is_empty());
    }

    #[test]
    fn free_frame_placement_removes_single_occurrence_and_recurses() {
        let root = HousekeepingFrame {
            id: 7,
            is_sector: false,
            children: vec![HousekeepingFrame::leaf(9, false)],
        };
        let mut list = vec![placement(7), placement(9), placement(7)];
        cb_free_frame_placement(&root, &mut list);
        assert_eq!(list, vec![placement(7)]);
    }

    #[test]
    fn del_frame_removes_all_occurrences_but_skips_leaf_children() {
        let root = HousekeepingFrame {
            id: 7,
            is_sector: false,
            children: vec![
                HousekeepingFrame::leaf(9, false),
                HousekeepingFrame {
                    id: 11,
                    is_sector: false,
                    children: vec![HousekeepingFrame::leaf(13, false)],
                },
            ],
        };
        let mut list = vec![
            placement(7),
            placement(9),
            placement(7),
            placement(11),
            placement(13),
        ];
        cb_del_frame(&root, &mut list);
        // Both occurrences of the root and the non-leaf child go; the leaf
        // child (9) and the grandchild leaf (13) keep their placements,
        // matching the `if (child->m_pChild)` guard at `game.cpp:3221`.
        // Swap-remove order is significant: the trailing survivor moves first.
        assert_eq!(list, vec![placement(13), placement(9)]);
    }

    #[test]
    fn invalidate_frame_null_is_noop_and_some_delegates() {
        let mut list = vec![placement(7)];
        invalidate_frame(None, &mut list);
        assert_eq!(list, vec![placement(7)]);

        let frame = HousekeepingFrame::leaf(7, false);
        invalidate_frame(Some(&frame), &mut list);
        assert!(list.is_empty());
    }

    #[test]
    fn stacks_clear() {
        let mut inventory = vec![
            InventorySnapshot { marker: 1 },
            InventorySnapshot { marker: 2 },
        ];
        inventory_stack_clear(&mut inventory);
        assert!(inventory.is_empty());

        let mut floats = vec![1.0f32, 2.0];
        float_stack_clear(&mut floats);
        assert!(floats.is_empty());

        let mut characters = vec![3u32, 4];
        character_stack_clear(&mut characters);
        assert!(characters.is_empty());
    }

    #[test]
    fn compare_shadows_orders_by_distance() {
        let near = ShadowItem { dist: 1.0 };
        let far = ShadowItem { dist: 2.0 };
        assert_eq!(compare_shadows(&near, &near), 0);
        assert_eq!(compare_shadows(&near, &far), -1);
        assert_eq!(compare_shadows(&far, &near), 1);
    }

    #[test]
    fn rva_1b6b60_find_taxi_points_pushes_every_frame() {
        // C_game::S_hlp::cbFindTaxiPoints GAME RVA 0x1b6b60 (VA 0x5b6b60).
        let frame = HousekeepingFrame::leaf(5, false);
        let mut list = vec![1];
        cb_find_taxi_points(&frame, &mut list);
        assert_eq!(list, vec![1, 5]);
    }

    #[test]
    fn lightness_clear_empties() {
        let mut lightness = vec![LightnessEntry { marker: 1 }, LightnessEntry { marker: 2 }];
        lightness_clear(&mut lightness);
        assert!(lightness.is_empty());
    }

    struct BonusLog {
        counts: Vec<i32>,
    }

    impl HudBonusBackend for BonusLog {
        fn bonus_set_count(&mut self, count: i32) {
            self.counts.push(count);
        }
    }

    #[test]
    fn score_set_stores_and_updates_hud_only_when_on() {
        let mut hud = BonusLog { counts: vec![] };
        let mut state = ScoreState {
            score: 0,
            score_on: false,
        };
        score_set(&mut state, 42, &mut hud);
        assert_eq!(state.score, 42);
        assert!(hud.counts.is_empty());

        state.score_on = true;
        score_set(&mut state, 7, &mut hud);
        assert_eq!(state.score, 7);
        assert_eq!(hud.counts, vec![7]);
    }

    #[test]
    fn score_set_on_toggles_hud_counter() {
        let mut hud = BonusLog { counts: vec![] };
        let mut state = ScoreState {
            score: 11,
            score_on: false,
        };
        score_set_on(&mut state, true, &mut hud);
        assert!(state.score_on);
        assert_eq!(hud.counts, vec![11]);
        score_set_on(&mut state, false, &mut hud);
        assert!(!state.score_on);
        assert_eq!(hud.counts, vec![11, 0x7fffffff]);
    }

    #[test]
    fn intern_temp_act_del_swap_removes_single_occurrence() {
        let removed: Vec<ActorId> = vec![];
        let mut temporary = vec![1, 2, 3];
        let mut active = vec![2, 4];
        let mut inactive = vec![5, 2, 6];
        intern_temp_act_del(&removed, &mut temporary, &mut active, &mut inactive, 2);
        // Swap-remove: the trailing element moves into the hole.
        assert_eq!(temporary, vec![1, 3]);
        assert_eq!(active, vec![4]);
        assert_eq!(inactive, vec![5, 6]);
    }

    #[test]
    fn intern_temp_act_del_skips_removed_actor() {
        let removed = vec![9];
        let mut temporary = vec![9];
        let mut active = vec![9];
        let mut inactive = vec![9];
        intern_temp_act_del(&removed, &mut temporary, &mut active, &mut inactive, 9);
        assert_eq!(temporary, vec![9]);
        assert_eq!(active, vec![9]);
        assert_eq!(inactive, vec![9]);
    }

    #[test]
    fn telephone_model_indices_scan_back_and_keep_lowest_match() {
        // Pure model-set fragment of C_game::LoadTelephones (GAME 0x5b6e00).
        assert_eq!(
            telephone_model_indices(&["alarm01.i3d", "PHbox01.i3d"]),
            (Some(0), Some(1))
        );
        // Scanning from the back with plain assignment keeps the lowest
        // matching index; matching is case-insensitive past the last '\'.
        assert_eq!(
            telephone_model_indices(&[
                "models\\PHBOX01.I3D",
                "other.i3d",
                "alarm01.i3d",
                "ALARM01.I3D",
            ]),
            (Some(2), Some(0))
        );
        assert_eq!(
            telephone_model_indices(&["other.i3d"] as &[&str]),
            (None, None)
        );
        assert_eq!(telephone_model_indices(&[] as &[&str]), (None, None));
    }

    #[test]
    fn collect_block_telephones_pushes_null_frame_records_back_to_front() {
        // Pure block fragment of C_game::LoadTelephones (GAME 0x5b6e00).
        let out = collect_block_telephones(Some(3), Some(7), &[vec![1, 3], vec![7, 3, 9]]);
        // Back block first, back model first, alarm arm before box arm.
        assert_eq!(
            out,
            vec![
                TelephoneEntry {
                    frame: TELEPHONE_NULL_FRAME,
                    phone_box: false,
                },
                TelephoneEntry {
                    frame: TELEPHONE_NULL_FRAME,
                    phone_box: true,
                },
                TelephoneEntry {
                    frame: TELEPHONE_NULL_FRAME,
                    phone_box: false,
                },
            ]
        );
        // No indices, no records; unmatched models push nothing.
        assert!(collect_block_telephones(None, None, &[vec![3, 7]]).is_empty());
        assert!(collect_block_telephones(Some(3), Some(7), &[]).is_empty());
        assert_eq!(TELEPHONE_NULL_FRAME, 0);
    }

    #[test]
    fn get_cheats_bit6_reads_bit_six_only() {
        // Inline C_game::GetCheatsBit6 (game.h:834-840, no outline RVA).
        let mut state = GameInlineState::default();
        assert!(!state.get_cheats_bit6());
        state.set_cheats(1 << 6);
        assert!(state.get_cheats_bit6());
        state.set_cheats(u32::MAX & !(1 << 6));
        assert!(!state.get_cheats_bit6());
        state.set_cheats(u32::MAX);
        assert!(state.get_cheats_bit6());
    }

    #[test]
    fn telephones_map_models_case_insensitively() {
        let mut out = vec![];
        assert!(cb_telephones(1, "models\\alarm01.i3d", &mut out));
        assert!(cb_telephones(2, "PHBOX01.I3D", &mut out));
        assert!(!cb_telephones(3, "models\\other.i3d", &mut out));
        assert_eq!(
            out,
            vec![
                TelephoneEntry {
                    frame: 1,
                    phone_box: false,
                },
                TelephoneEntry {
                    frame: 2,
                    phone_box: true,
                },
            ]
        );
    }

    #[test]
    fn scream_area_parses_hex_id_or_zero() {
        let mut out = vec![];
        assert!(cb_scream_area(1, "enm_scrm_downtown(2A)", true, &mut out));
        assert!(cb_scream_area(2, "ENM_SCRM_park", true, &mut out));
        assert!(!cb_scream_area(3, "enm_scrm_park(1)", false, &mut out));
        assert!(!cb_scream_area(4, "other(5)", true, &mut out));
        assert!(!cb_scream_area(5, "enm_scrm_", true, &mut out));
        assert_eq!(
            out,
            vec![
                ScreamAreaEntry { frame: 1, id: 0x2a },
                ScreamAreaEntry { frame: 2, id: 0 },
            ]
        );
    }

    #[test]
    fn rva_1ad900_classify_semaphore_phase_matches_model_and_direction() {
        // C_game::S_hlp::cbFindSemaphores GAME RVA 0x1ad900 (VA 0x5ad900).
        assert_eq!(
            classify_semaphore_phase("models\\semafor.i3d", 1.0, 0.0),
            Some(SemaphorePhase::PhaseX)
        );
        assert_eq!(
            classify_semaphore_phase("SEMAFOR.I3D", 0.0, 1.0),
            Some(SemaphorePhase::PhaseZ)
        );
        // Equal components take the z branch (`>` is strict).
        assert_eq!(
            classify_semaphore_phase("semafor.i3d", 1.0, 1.0),
            Some(SemaphorePhase::PhaseZ)
        );
        assert_eq!(
            classify_semaphore_phase("semafor.i3d", -3.0, 2.0),
            Some(SemaphorePhase::PhaseX)
        );
        assert_eq!(
            classify_semaphore_phase("models\\alarm01.i3d", 5.0, 0.0),
            None
        );
        assert_eq!(classify_semaphore_phase("other.i3d", 0.0, 0.0), None);
        // Basename matching is case-insensitive past the last backslash.
        assert_eq!(
            classify_semaphore_phase("x\\SemAfor.I3D", 0.0, -2.0),
            Some(SemaphorePhase::PhaseZ)
        );
    }

    #[test]
    fn rva_1add10_load_semaphores_reset_empties() {
        // C_game::LoadSemaphores GAME RVA 0x1add10 (VA 0x5add10): reset half.
        let mut semaphores = vec![SemaphoreEntry {
            red: Some(1),
            orange: None,
            green: Some(3),
            use_phase_x: true,
        }];
        load_semaphores_reset(&mut semaphores);
        assert!(semaphores.is_empty());
        load_semaphores_reset(&mut semaphores);
        assert!(semaphores.is_empty());
    }

    struct SemaphoreLog {
        states: Vec<(FrameId, bool)>,
    }

    impl SemaphoreLightBackend for SemaphoreLog {
        fn set_light(&mut self, frame: FrameId, on: bool) {
            self.states.push((frame, on));
        }
    }

    #[test]
    fn rva_1ade20_tick_semaphores_applies_phase_table_back_to_front() {
        // C_game::TickSemaphores GAME RVA 0x1ade20 (VA 0x5ade20).
        assert_eq!(SEMAPHORE_LIGHTS[0], (true, false, false));
        assert_eq!(SEMAPHORE_LIGHTS[9], (false, true, false));
        let semaphores = vec![
            SemaphoreEntry {
                red: Some(1),
                orange: Some(2),
                green: Some(3),
                use_phase_x: true,
            },
            SemaphoreEntry {
                red: None,
                orange: Some(4),
                green: Some(5),
                use_phase_x: false,
            },
        ];
        // phase_x = 0 is red, phase_z = 5 is green; the back entry runs first.
        let mut backend = SemaphoreLog { states: vec![] };
        tick_semaphores(&semaphores, 0, 5, &mut backend);
        assert_eq!(
            backend.states,
            vec![(4, false), (5, true), (1, true), (2, false), (3, false)]
        );
        // The orange phase lights only the orange lamp.
        let mut backend = SemaphoreLog { states: vec![] };
        tick_semaphores(&semaphores, 9, 9, &mut backend);
        assert_eq!(
            backend.states,
            vec![(4, true), (5, false), (1, false), (2, true), (3, false)]
        );
        // Empty input drives no lamp.
        let mut backend = SemaphoreLog { states: vec![] };
        tick_semaphores(&[], 0, 5, &mut backend);
        assert!(backend.states.is_empty());
    }

    #[test]
    fn rva_1b6e00_load_telephones_reset_empties() {
        // C_game::LoadTelephones GAME RVA 0x1b6e00 (VA 0x5b6e00): reset half.
        let mut telephones = vec![TelephoneEntry {
            frame: 1,
            phone_box: false,
        }];
        load_telephones_reset(&mut telephones);
        assert!(telephones.is_empty());
        load_telephones_reset(&mut telephones);
        assert!(telephones.is_empty());
    }

    #[test]
    fn rnd_mod_rejects_non_positive_bound() {
        assert_eq!(rnd_mod(12345, 0), 0);
        assert_eq!(rnd_mod(12345, -7), 0);
        assert_eq!(rnd_mod(12345, i32::MIN), 0);
    }

    #[test]
    fn rnd_mod_stays_in_range_and_is_deterministic() {
        for random in 0..2000u32 {
            let value = rnd_mod(random, 10);
            assert!((0..10).contains(&value));
        }
        assert_eq!(rnd_mod(7, 10), rnd_mod(7, 10));
        assert_eq!(rnd_mod(7, 10), 7);
        assert_eq!(rnd_mod(32767, 10), 7);
        assert_eq!(rnd_mod(5, 1), 0);
    }

    #[test]
    fn rnd_unit_scales_rand_max_to_one() {
        assert_eq!(rnd_unit(0), 0.0);
        let unit = rnd_unit(0x7fff);
        assert!((unit - 1.0).abs() < 1e-6, "{unit}");
        for random in [1u32, 100, 16383, 32767] {
            let value = rnd_unit(random);
            assert!((0.0..=1.0).contains(&value), "{value}");
        }
    }

    #[test]
    fn rva_7b520_get_player_returns_staged_handle() {
        // C_game::GetPlayer GAME RVA 0x7b520 (VA 0x47b520).
        let mut state = GameInlineState::default();
        assert_eq!(state.get_player(), None);
        let player = crate::script_scheduler::ActorReferenceId::from_existing(9);
        state.set_player(Some(player));
        assert_eq!(state.get_player(), Some(player));
        state.set_player(None);
        assert_eq!(state.get_player(), None);
    }

    #[test]
    fn rva_7b540_set_clear_diff_data_sets_flag() {
        // C_game::SetClearDiffData GAME RVA 0x7b540 (VA 0x47b540).
        let mut state = GameInlineState::default();
        assert!(!state.clear_diff_data());
        state.set_clear_diff_data();
        assert!(state.clear_diff_data());
    }

    #[test]
    fn rva_7b560_get_game_time_returns_staged_time() {
        // C_game::GetGameTime GAME RVA 0x7b560 (VA 0x47b560).
        let mut state = GameInlineState::default();
        assert_eq!(state.get_game_time(), 0);
        state.set_game_time(-42);
        assert_eq!(state.get_game_time(), -42);
        state.set_game_time(i32::MAX);
        assert_eq!(state.get_game_time(), i32::MAX);
    }

    #[test]
    fn rva_7b570_get_init_frames_returns_staged_count() {
        // C_game::GetInitFrames GAME RVA 0x7b570 (VA 0x47b570).
        let mut state = GameInlineState::default();
        assert_eq!(state.get_init_frames(), 0);
        state.set_init_frames(7);
        assert_eq!(state.get_init_frames(), 7);
        state.set_init_frames(u32::MAX);
        assert_eq!(state.get_init_frames(), u32::MAX);
    }

    #[test]
    fn rva_7b5a0_set_timeout_event_stores_pair() {
        // C_game::SetTimeOutEvent GAME RVA 0x7b5a0 (VA 0x47b5a0).
        let mut state = GameInlineState::default();
        assert_eq!(state.timeout_event(), (0, 0));
        state.set_timeout_event(3, -1);
        assert_eq!(state.timeout_event(), (3, -1));
    }

    #[test]
    fn rva_7b5c0_set_player_fire_event_stores_pair() {
        // C_game::SetPlayerFireEvent GAME RVA 0x7b5c0 (VA 0x47b5c0).
        let mut state = GameInlineState::default();
        state.set_player_fire_event(11, 22);
        assert_eq!(state.player_fire_event(), (11, 22));
    }

    #[test]
    fn rva_7b5e0_set_player_horn_event_stores_pair() {
        // C_game::SetPlayerHornEvent GAME RVA 0x7b5e0 (VA 0x47b5e0).
        let mut state = GameInlineState::default();
        state.set_player_horn_event(5, 6);
        assert_eq!(state.player_horn_event(), (5, 6));
    }

    #[test]
    fn rva_7b600_set_player_wfall_event_stores_pair() {
        // C_game::SetPlayerWFallEvent GAME RVA 0x7b600 (VA 0x47b600).
        let mut state = GameInlineState::default();
        state.set_player_wfall_event(u32::MAX, i32::MIN);
        assert_eq!(state.player_wfall_event(), (u32::MAX, i32::MIN));
    }

    #[test]
    fn rva_7b630_set_mission_end_stores_value() {
        // C_game::SetMissionEnd GAME RVA 0x7b630 (VA 0x47b630).
        let mut state = GameInlineState::default();
        assert_eq!(state.mission_end(), 0);
        state.set_mission_end(1);
        assert_eq!(state.mission_end(), 1);
        state.set_mission_end(2);
        assert_eq!(state.mission_end(), 2);
    }

    #[test]
    fn rva_7b640_set_race6_state_maps_bool_to_started_or_none() {
        // C_game::SetRace6State GAME RVA 0x7b640 (VA 0x47b640).
        assert_eq!(RACE6_STATE_NONE, 0);
        assert_eq!(RACE6_STATE_RUNNING, 1);
        assert_eq!(RACE6_STATE_STARTED, 2);
        assert_eq!(RACE6_STATE_END, 10);
        let mut state = GameInlineState::default();
        state.set_race6_state(false);
        assert_eq!(state.get_race6_state(), RACE6_STATE_NONE);
        state.set_race6_state(true);
        assert_eq!(state.get_race6_state(), RACE6_STATE_STARTED);
    }

    #[test]
    fn rva_7b660_get_race6_state_returns_stored_state() {
        // C_game::GetRace6State GAME RVA 0x7b660 (VA 0x47b660).
        let state = GameInlineState::default();
        assert_eq!(state.get_race6_state(), RACE6_STATE_NONE);
    }

    #[test]
    fn rva_7b6c0_set_mission_passed_stores_garage_gate() {
        // C_game::SetMissionPassed GAME RVA 0x7b6c0 (VA 0x47b6c0).
        let mut state = GameInlineState::default();
        assert!(!state.mission_passed());
        state.set_mission_passed(true);
        assert!(state.mission_passed());
        state.set_mission_passed(false);
        assert!(!state.mission_passed());
    }

    #[test]
    fn rva_1b7500_is_telephone_exist_matches_by_frame() {
        // C_game::IsTelephoneExist GAME RVA 0x1b7500 (VA 0x5b7500).
        let telephones = vec![
            TelephoneEntry {
                frame: 1,
                phone_box: false,
            },
            TelephoneEntry {
                frame: 2,
                phone_box: true,
            },
        ];
        assert!(is_telephone_exist(&telephones, 1));
        assert!(is_telephone_exist(&telephones, 2));
        assert!(!is_telephone_exist(&telephones, 3));
        let empty: Vec<TelephoneEntry> = vec![];
        assert!(!is_telephone_exist(&empty, 1));
    }

    #[test]
    fn rva_81840_script_can_pump_queries_mission_pumpers() {
        // C_pumper::ScriptCanPump GAME RVA 0x81840 (VA 0x481840).
        assert_eq!(SCRIPT_CAN_PUMP_ENTRY, 0x481840);
        let actors = [
            ScriptPumperActor {
                actor_type: ACTOR_TYPE_CAR,
                pumper_id: 7,
                pumper_state: PUMPER_STATE_PANIC,
            },
            ScriptPumperActor {
                actor_type: ACTOR_TYPE_PUMPER,
                pumper_id: 7,
                pumper_state: 0,
            },
            ScriptPumperActor {
                actor_type: ACTOR_TYPE_PUMPER,
                pumper_id: 7,
                pumper_state: PUMPER_STATE_PANIC,
            },
            ScriptPumperActor {
                actor_type: ACTOR_TYPE_PUMPER,
                pumper_id: 9,
                pumper_state: PUMPER_STATE_PANIC,
            },
        ];
        // Skips non-pumper with id 7, returns first matching pumper (non-panic => 1).
        assert_eq!(script_can_pump(&actors, 7), 1);
        // Panicking pumper => 0.
        assert_eq!(script_can_pump(&actors, 9), 0);
        // Absent id => -1.
        assert_eq!(script_can_pump(&actors, 42), -1);
        assert_eq!(script_can_pump(&[], 7), -1);
    }

    #[test]
    fn rva_ba300_sebrali_mi_kaaaru_svine_handles_swapped_takeover_and_failures() {
        // C_traffic_car::SebraliMiKaaaruSvine GAME RVA 0xba300 (VA 0x4ba300).
        assert_eq!(SEBRALI_MI_KAARU_SVINE_ENTRY, 0x4ba300);

        #[derive(Default)]
        struct MockTakeover {
            tank_size: f32,
            rnd: f32,
            actual_level: i32,
            next_copy: Option<ActorId>,
            next_model: Option<FrameId>,
            cache_open_ok: bool,
            car_init_ok: bool,
            log: Vec<String>,
            fuel_set: Vec<(ActorId, f32)>,
        }

        impl TrafficCarTakeoverBackend for MockTakeover {
            fn car_get_tank_size(&self, _car: ActorId) -> f32 {
                self.tank_size
            }
            fn car_set_fuel(&mut self, car: ActorId, fuel: f32) {
                self.fuel_set.push((car, fuel));
                self.log.push(format!("set_fuel:{car}"));
            }
            fn car_get_actual_level(&self, _car: ActorId) -> i32 {
                self.actual_level
            }
            fn car_set_actual_level(&mut self, car: ActorId, level: i32) {
                self.log.push(format!("set_level:{car}:{level}"));
            }
            fn rnd_unit(&mut self) -> f32 {
                self.rnd
            }
            fn alloc_car(&mut self) -> Option<ActorId> {
                self.log.push("alloc_car".into());
                self.next_copy
            }
            fn create_model_frame(&mut self) -> Option<FrameId> {
                self.log.push("create_model".into());
                self.next_model
            }
            fn model_cache_open(&mut self, model: FrameId, file_name: &str) -> bool {
                self.log.push(format!("open:{model}:{file_name}"));
                self.cache_open_ok
            }
            fn model_set_name(&mut self, model: FrameId, name: &str) {
                self.log.push(format!("name:{model}:{name}"));
            }
            fn model_link_to_primary_sector(&mut self, model: FrameId) {
                self.log.push(format!("link:{model}"));
            }
            fn model_set_pos(&mut self, model: FrameId, pos: [f32; 3]) {
                self.log.push(format!("pos:{model}:{:?}", pos));
            }
            fn model_set_rot(&mut self, model: FrameId, rot: [f32; 4]) {
                self.log.push(format!("rot:{model}:{:?}", rot));
            }
            fn car_init(&mut self, copy: ActorId, model: FrameId) -> bool {
                self.log.push(format!("init:{copy}:{model}"));
                self.car_init_ok
            }
            fn car_init_from_source(&mut self, copy: ActorId, source_car: ActorId) {
                self.log.push(format!("init_car:{copy}:{source_car}"));
            }
            fn add_temporary_actor(&mut self, actor: ActorId) {
                self.log.push(format!("add_temp:{actor}"));
            }
            fn car_set_temporary(&mut self, car: ActorId, temporary: bool) {
                self.log.push(format!("set_temp:{car}:{temporary}"));
            }
            fn car_set_velocity(&mut self, car: ActorId, _velocity: [f32; 3]) {
                self.log.push(format!("set_vel:{car}"));
            }
            fn car_set_angular_velocity(&mut self, car: ActorId, _angular_velocity: [f32; 3]) {
                self.log.push(format!("set_angvel:{car}"));
            }
            fn car_set_reset_at_rest(&mut self, car: ActorId, reset: bool) {
                self.log.push(format!("reset_at_rest:{car}:{reset}"));
            }
            fn car_set_engine_on(&mut self, car: ActorId, on: bool, immediate: bool) {
                self.log.push(format!("engine:{car}:{on}:{immediate}"));
            }
            fn car_set_main_lights(&mut self, car: ActorId, on: bool) {
                self.log.push(format!("lights:{car}:{on}"));
            }
            fn frame_set_on(&mut self, frame: FrameId, on: bool) {
                self.log.push(format!("frame_on:{frame}:{on}"));
            }
            fn car_set_enter_protect(&mut self, car: ActorId, protect: bool) {
                self.log.push(format!("enter_protect:{car}:{protect}"));
            }
            fn model_release(&mut self, model: FrameId) {
                self.log.push(format!("release_model:{model}"));
            }
            fn car_release(&mut self, car: ActorId) {
                self.log.push(format!("release_car:{car}"));
            }
        }

        // 1. Swapped car keeps itself, sets randomized fuel, reapplies actual level.
        let mut globals = TrafficCarGlobals {
            cores_count: 5,
            v_elems: vec![
                TrafficCarElementRecord {
                    car: 100,
                    frame: Some(10),
                    swapped: true,
                    ..Default::default()
                },
                TrafficCarElementRecord {
                    car: 200,
                    frame: Some(20),
                    model_name: "ford".into(),
                    color: 3,
                    world_pos: [1.0, 2.0, 3.0],
                    world_rot: [0.0, 0.0, 0.0, 1.0],
                    velocity: [4.0, 0.0, 0.0],
                    angular_velocity: [0.0, 1.0, 0.0],
                    engine_on: true,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let mut backend = MockTakeover {
            tank_size: 50.0,
            rnd: 0.5,
            actual_level: 3,
            next_copy: Some(900),
            next_model: Some(90),
            cache_open_ok: true,
            car_init_ok: true,
            ..Default::default()
        };
        assert_eq!(
            sebrali_mi_kaaaru_svine(&mut globals, 100, &mut backend),
            Some(100)
        );
        assert_eq!(backend.fuel_set, vec![(100, 50.0 * (0.5 * 0.8) + 0.02)]);
        assert_eq!(backend.log, vec!["set_fuel:100", "set_level:100:3"]);

        // 2. Full takeover path allocates copy, opens "ford03.i3d", names "Corle auto5".
        backend.log.clear();
        backend.fuel_set.clear();
        assert_eq!(
            sebrali_mi_kaaaru_svine(&mut globals, 200, &mut backend),
            Some(900)
        );
        assert_eq!(globals.cores_count, 6);
        assert!(globals.v_elems[1].taken_over);
        assert_eq!(backend.fuel_set, vec![(900, 50.0 * (0.5 * 0.8) + 0.02)]);
        assert!(backend.log.contains(&"open:90:ford03.i3d".to_string()));
        assert!(backend.log.contains(&"name:90:Corle auto5".to_string()));
        assert!(backend.log.contains(&"enter_protect:200:true".to_string()));
        assert!(backend.log.contains(&"frame_on:20:false".to_string()));
        assert!(backend.log.contains(&"lights:200:false".to_string()));
        assert!(backend.log.contains(&"release_model:90".to_string()));

        // 3. Open failure releases both model and copy and returns None.
        backend.log.clear();
        backend.cache_open_ok = false;
        assert_eq!(
            sebrali_mi_kaaaru_svine(&mut globals, 200, &mut backend),
            None
        );
        assert_eq!(
            backend.log,
            vec![
                "alloc_car",
                "create_model",
                "open:90:ford03.i3d",
                "release_model:90",
                "release_car:900",
            ]
        );

        // 4. Car not in v_elems returns Some(car) untouched.
        backend.log.clear();
        assert_eq!(
            sebrali_mi_kaaaru_svine(&mut globals, 777, &mut backend),
            Some(777)
        );
        assert!(backend.log.is_empty());
    }

    #[test]
    fn rva_1b69d0_load_road_blocks_reset_empties() {
        // C_game::LoadRoadBlocks GAME RVA 0x1b69d0 (VA 0x5b69d0): reset half.
        let mut blocks = vec![
            RoadBlockEntry {
                node: 3,
                active: true,
            },
            RoadBlockEntry {
                node: 9,
                active: false,
            },
        ];
        load_road_blocks_reset(&mut blocks);
        assert!(blocks.is_empty());
        load_road_blocks_reset(&mut blocks);
        assert!(blocks.is_empty());
    }

    #[test]
    fn rva_1b6a50_collect_road_block_admits_only_valid_node() {
        // C_game::S_hlp::cbRoadBlock GAME RVA 0x1b6a50 (VA 0x5b6a50).
        let mut out = vec![];
        assert!(collect_road_block(0x1234, &mut out));
        assert!(!collect_road_block(0xffff, &mut out));
        assert_eq!(
            out,
            vec![RoadBlockEntry {
                node: 0x1234,
                active: false
            }]
        );
        assert!(collect_road_block(0, &mut out));
        assert_eq!(out.len(), 2);
    }

    #[test]
    fn rva_1b6b10_load_taxi_points_reset_empties() {
        // C_game::LoadTaxiPoints GAME RVA 0x1b6b10 (VA 0x5b6b10): reset half.
        let mut points = vec![1, 2, 3];
        load_taxi_points_reset(&mut points);
        assert!(points.is_empty());
    }

    #[test]
    fn rva_1b90b0_load_scream_areas_reset_empties() {
        // C_game::LoadScreamAreas GAME RVA 0x1b90b0 (VA 0x5b90b0): reset half.
        let mut areas = vec![ScreamAreaEntry { frame: 1, id: 7 }];
        load_scream_areas_reset(&mut areas);
        assert!(areas.is_empty());
    }

    #[test]
    fn rva_1b7860_collect_signal_mark_indices_scans_backwards() {
        // C_game::CreateSignalMarkIDX GAME RVA 0x1b7860 (VA 0x5b7860).
        assert!(signal_mark_model_matches("DOPRAVNI1b.i3d"));
        assert!(signal_mark_model_matches("dopravni8B.I3D"));
        assert!(!signal_mark_model_matches("dopravni9B.I3D"));
        assert!(!signal_mark_model_matches("alarm01.i3d"));
        let sets = ["other.i3d", "dopravni3B.I3D", "x.i3d", "DOPRAVNI1B.I3D"];
        assert_eq!(collect_signal_mark_indices(&sets), vec![3, 1]);
        let empty: [&str; 0] = [];
        assert!(collect_signal_mark_indices(&empty).is_empty());
    }

    struct HydrantLog {
        destroyed: Vec<i32>,
        released: Vec<FrameId>,
        refuse_frame: Option<FrameId>,
    }

    impl HydrantBackend for HydrantLog {
        type Error = FrameId;
        fn destroy_particle(&mut self, particle: i32) -> Result<(), FrameId> {
            self.destroyed.push(particle);
            Ok(())
        }

        fn release_frame(&mut self, frame: FrameId) -> Result<(), FrameId> {
            if self.refuse_frame == Some(frame) {
                return Err(frame);
            }
            self.released.push(frame);
            Ok(())
        }
    }

    #[test]
    fn rva_1b9ef0_del_all_hydrants_runs_back_to_front_then_clears() {
        // C_game::DelAllHydrants GAME RVA 0x1b9ef0 (VA 0x5b9ef0).
        let mut hydrants = vec![
            HydrantEntry {
                particle: 11,
                frame: Some(1),
            },
            HydrantEntry {
                particle: 22,
                frame: None,
            },
            HydrantEntry {
                particle: 33,
                frame: Some(3),
            },
        ];
        let original = hydrants.clone();
        let mut backend = HydrantLog {
            destroyed: vec![],
            released: vec![],
            refuse_frame: None,
        };
        del_all_hydrants(&mut hydrants, &mut backend).unwrap();
        assert!(hydrants.is_empty());
        assert_eq!(backend.destroyed, vec![33, 22, 11]);
        assert_eq!(backend.released, vec![3, 1]);
        // A refused frame release stops the walk: the completed last entry
        // is dropped, the refused one and those below stay listed. Entry 11
        // stays listed with its particle already destroyed: a replay would
        // destroy it again, so callers never replay.
        let mut hydrants = original.clone();
        let mut backend = HydrantLog {
            destroyed: vec![],
            released: vec![],
            refuse_frame: Some(1),
        };
        assert_eq!(del_all_hydrants(&mut hydrants, &mut backend), Err(1));
        assert_eq!(hydrants, original[..1].to_vec());
        assert_eq!(backend.destroyed, vec![33, 22, 11]);
        assert_eq!(backend.released, vec![3]);
    }

    #[test]
    fn rva_1b6d10_is_valid_taxi_passenger_checks_passenger_and_player_cars() {
        // C_game::IsValidTaxiPassenger GAME RVA 0x1b6d10 (VA 0x5b6d10).
        let alive_in_car = Some(TaxiHumanView {
            dead: false,
            car: Some(10),
        });
        let player_on_foot = Some(TaxiHumanView {
            dead: false,
            car: None,
        });
        let player_same_car = Some(TaxiHumanView {
            dead: false,
            car: Some(10),
        });
        let player_other_car = Some(TaxiHumanView {
            dead: false,
            car: Some(20),
        });
        assert!(!is_valid_taxi_passenger(None, player_on_foot));
        assert!(!is_valid_taxi_passenger(alive_in_car, None));
        assert!(!is_valid_taxi_passenger(
            Some(TaxiHumanView {
                dead: true,
                car: Some(10)
            }),
            player_same_car
        ));
        assert!(!is_valid_taxi_passenger(
            Some(TaxiHumanView {
                dead: false,
                car: None
            }),
            player_on_foot
        ));
        assert!(is_valid_taxi_passenger(alive_in_car, player_on_foot));
        assert!(is_valid_taxi_passenger(alive_in_car, player_same_car));
        assert!(!is_valid_taxi_passenger(alive_in_car, player_other_car));
    }

    #[test]
    fn rva_1b7560_add_human_talk_appends_entry() {
        // C_game::AddHumanTalk GAME RVA 0x1b7560 (VA 0x5b7560).
        assert_eq!(ADD_HUMAN_TALK_ENTRY, 0x5b7560);
        let mut talks = Vec::new();
        add_human_talk(&mut talks, 4, 2);
        add_human_talk(&mut talks, 9, 5);
        assert_eq!(
            talks,
            vec![
                EnemyTalk {
                    human: 4,
                    chanel: 2
                },
                EnemyTalk {
                    human: 9,
                    chanel: 5
                }
            ]
        );
    }

    #[test]
    fn rva_1b7730_del_human_talk_removes_channel_ignoring_human() {
        // C_game::DelHumanTalk GAME RVA 0x1b7730 (VA 0x5b7730).
        assert_eq!(DEL_HUMAN_TALK_ENTRY, 0x5b7730);
        let mut talks = vec![
            EnemyTalk {
                human: 4,
                chanel: 2,
            },
            EnemyTalk {
                human: 7,
                chanel: 9,
            },
            EnemyTalk {
                human: 8,
                chanel: 2,
            },
        ];
        // Native ignores human and matches channel; idx 0 swaps with idx 2 (ch 2),
        // then loop advances to idx 1 (ch 9, mismatch -> +2 -> exit).
        let removed = del_human_talk(&mut talks, 999, 2);
        assert_eq!(removed, 1);
        assert_eq!(talks.len(), 2);
        assert_eq!(talks[1].chanel, 9);
    }

    #[test]
    fn rva_1b77c0_death_human_talk_stops_dubbing_and_removes() {
        // C_game::DeathHumanTalk GAME RVA 0x1b77c0 (VA 0x5b77c0).
        assert_eq!(DEATH_HUMAN_TALK_ENTRY, 0x5b77c0);
        #[derive(Default)]
        struct StopLog(Vec<i32>);
        impl HumanTalkStopBackend for StopLog {
            fn dabing_stop(&mut self, channel: i32) {
                self.0.push(channel);
            }
        }
        let mut talks = vec![
            EnemyTalk {
                human: 9,
                chanel: 11,
            },
            EnemyTalk {
                human: 9,
                chanel: 22,
            },
            EnemyTalk {
                human: 3,
                chanel: 33,
            },
        ];
        let mut log = StopLog::default();
        let stopped = death_human_talk(&mut talks, 9, &mut log);
        assert_eq!(stopped, 2);
        assert_eq!(log.0, vec![11, 22]);
        assert_eq!(
            talks,
            vec![EnemyTalk {
                human: 3,
                chanel: 33
            }]
        );
    }

    #[test]
    fn rva_7b510_get_camera_returns_staged_handle() {
        // C_game::GetCamera GAME RVA 0x7b510 (VA 0x47b510).
        let mut state = GameInlineState::default();
        assert_eq!(state.get_camera(), None);
        state.stage_camera(Some(0xabcd));
        assert_eq!(state.get_camera(), Some(0xabcd));
        state.stage_camera(None);
        assert_eq!(state.get_camera(), None);
    }

    #[test]
    fn rva_7b530_get_using_object_returns_staged_handle() {
        // C_game::GetUsingObject GAME RVA 0x7b530 (VA 0x47b530).
        let mut state = GameInlineState::default();
        assert_eq!(state.get_using_object(), None);
        state.stage_using_object(Some(41));
        assert_eq!(state.get_using_object(), Some(41));
    }

    #[test]
    fn rva_7b550_get_sledovacka_returns_staged_handle() {
        // C_game::GetSledovacka GAME RVA 0x7b550 (VA 0x47b550).
        let mut state = GameInlineState::default();
        assert_eq!(state.get_sledovacka(), None);
        state.stage_sledovacka(Some(7));
        assert_eq!(state.get_sledovacka(), Some(7));
        state.stage_sledovacka(None);
        assert_eq!(state.get_sledovacka(), None);
    }

    #[test]
    fn rva_7b580_get_sound_arena_returns_staged_handle() {
        // C_game::GetSoundArena GAME RVA 0x7b580 (VA 0x47b580).
        let mut state = GameInlineState::default();
        assert_eq!(state.get_sound_arena(), None);
        state.stage_sound_arena(Some(u32::MAX));
        assert_eq!(state.get_sound_arena(), Some(u32::MAX));
    }

    #[test]
    fn rva_7b620_get_shvestky_returns_staged_handle() {
        // C_game::GetShvestky GAME RVA 0x7b620 (VA 0x47b620).
        let mut state = GameInlineState::default();
        assert_eq!(state.get_shvestky(), None);
        state.stage_shvestky(Some(99));
        assert_eq!(state.get_shvestky(), Some(99));
        state.stage_shvestky(None);
        assert_eq!(state.get_shvestky(), None);
    }

    #[test]
    fn rva_7b680_set_actor_lightness_stores_switch() {
        // C_game::SetActorLightness GAME RVA 0x7b680 (VA 0x47b680).
        let mut state = GameInlineState::default();
        assert!(!state.actor_lightness());
        state.set_actor_lightness(true);
        assert!(state.actor_lightness());
        state.set_actor_lightness(false);
        assert!(!state.actor_lightness());
    }

    #[test]
    fn rva_7b690_set_anim_preload_stores_switch() {
        // C_game::SetAnimPreload GAME RVA 0x7b690 (VA 0x47b690).
        let mut state = GameInlineState::default();
        assert!(!state.anim_preload());
        state.set_anim_preload(true);
        assert!(state.anim_preload());
        state.set_anim_preload(false);
        assert!(!state.anim_preload());
    }

    #[test]
    fn rva_7b6a0_set_weather_buffer_stores_value() {
        // C_game::SetWeatherBuffer GAME RVA 0x7b6a0 (VA 0x47b6a0).
        let mut state = GameInlineState::default();
        assert_eq!(state.weather_buffer(), 0);
        state.set_weather_buffer(-3);
        assert_eq!(state.weather_buffer(), -3);
        state.set_weather_buffer(i32::MAX);
        assert_eq!(state.weather_buffer(), i32::MAX);
    }

    #[test]
    fn rva_7b6b0_get_score_reads_stored_score() {
        // C_game::GetScore GAME RVA 0x7b6b0 (VA 0x47b6b0).
        let state = ScoreState {
            score: -12,
            score_on: false,
        };
        assert_eq!(state.get_score(), -12);
        let state = ScoreState {
            score: 0,
            score_on: true,
        };
        assert_eq!(state.get_score(), 0);
        let state = ScoreState {
            score: i32::MAX,
            score_on: true,
        };
        assert_eq!(state.get_score(), i32::MAX);
    }

    #[test]
    fn rva_1add70_free_semaphores_lights_all_on_then_clears() {
        // C_game::FreeSemaphores GAME RVA 0x1add70 (VA 0x5add70).
        let mut semaphores = vec![
            SemaphoreEntry {
                red: Some(1),
                orange: None,
                green: Some(3),
                use_phase_x: true,
            },
            SemaphoreEntry {
                red: None,
                orange: Some(4),
                green: None,
                use_phase_x: false,
            },
        ];
        let mut backend = SemaphoreLog { states: vec![] };
        free_semaphores(&mut semaphores, &mut backend);
        assert!(semaphores.is_empty());
        // Back entry first, every present lamp switched on.
        assert_eq!(backend.states, vec![(4, true), (1, true), (3, true)]);
        // Empty input drives no lamp and stays empty.
        let mut backend = SemaphoreLog { states: vec![] };
        free_semaphores(&mut semaphores, &mut backend);
        assert!(backend.states.is_empty());
    }

    #[test]
    fn rva_7b590_set_night_mission_stores_switch() {
        // C_game::SetNightMission GAME RVA 0x7b590 (VA 0x47b590).
        let mut state = GameInlineState::default();
        assert!(!state.night_mission());
        state.set_night_mission(true);
        assert!(state.night_mission());
        state.set_night_mission(false);
        assert!(!state.night_mission());
    }

    #[test]
    fn rva_7b670_set_race6_result_stores_handle() {
        // C_game::SetRace6Result GAME RVA 0x7b670 (VA 0x47b670).
        let mut state = GameInlineState::default();
        assert_eq!(state.race6_result(), None);
        state.set_race6_result(Some(7));
        assert_eq!(state.race6_result(), Some(7));
        state.set_race6_result(None);
        assert_eq!(state.race6_result(), None);
    }

    #[test]
    fn rva_147a60_game_drop_stacks_empties_all_three() {
        // ~C_game GAME RVA 0x147a60 (VA 0x547a60).
        let mut inventory = vec![
            InventorySnapshot { marker: 1 },
            InventorySnapshot { marker: 2 },
        ];
        let mut character = vec![3u32, 4u32];
        let mut floats = vec![0.5f32];
        game_drop_stacks(&mut inventory, &mut character, &mut floats);
        assert!(inventory.is_empty());
        assert!(character.is_empty());
        assert!(floats.is_empty());
        // Empty stacks stay empty.
        game_drop_stacks(&mut inventory, &mut character, &mut floats);
        assert!(inventory.is_empty() && character.is_empty() && floats.is_empty());
    }

    struct RemovedLog {
        none: Vec<ActorId>,
    }

    impl RemovedActorBackend for RemovedLog {
        fn set_act_state_none(&mut self, actor: ActorId) {
            self.none.push(actor);
        }
    }

    #[test]
    fn rva_1a79a0_remove_temporary_actor_queues_missing() {
        // C_game::RemoveTemporaryActor GAME RVA 0x1a79a0 (VA 0x5a79a0).
        let mut removed = vec![9u32];
        let mut backend = RemovedLog { none: vec![] };
        remove_temporary_actor(&mut removed, 4, &mut backend);
        assert_eq!(removed, vec![9, 4]);
        assert_eq!(backend.none, vec![4]);
    }

    #[test]
    fn rva_1a79a0_remove_temporary_actor_skips_listed() {
        // C_game::RemoveTemporaryActor GAME RVA 0x1a79a0 (VA 0x5a79a0).
        let mut removed = vec![4u32];
        let mut backend = RemovedLog { none: vec![] };
        remove_temporary_actor(&mut removed, 4, &mut backend);
        assert_eq!(removed, vec![4]);
        assert!(backend.none.is_empty());
    }

    struct TemporaryLog {
        order: Vec<(char, ActorId)>,
    }

    impl TemporaryActorBackend for TemporaryLog {
        fn invalidate_actor(&mut self, actor: ActorId) {
            self.order.push(('i', actor));
        }
        fn actor_game_done(&mut self, actor: ActorId) {
            self.order.push(('g', actor));
        }
        fn release_actor(&mut self, actor: ActorId) {
            self.order.push(('r', actor));
        }
    }

    #[test]
    fn rva_1a7f60_clear_temporary_actors_releases_unkept_back_first() {
        // C_game::ClearTemporaryActors GAME RVA 0x1a7f60 (VA 0x5a7f60).
        let mut temporary = vec![1u32, 2, 3];
        let mut backend = TemporaryLog { order: vec![] };
        clear_temporary_actors(&mut temporary, [Some(2), None], &mut backend);
        assert!(temporary.is_empty());
        // Back first, kept actor skipped, invalidate/GameDone/release per actor.
        assert_eq!(
            backend.order,
            vec![('i', 3), ('g', 3), ('r', 3), ('i', 1), ('g', 1), ('r', 1)]
        );
    }

    #[test]
    fn rva_1a7f60_clear_temporary_actors_empty_is_noop() {
        // C_game::ClearTemporaryActors GAME RVA 0x1a7f60 (VA 0x5a7f60).
        let mut temporary: Vec<ActorId> = vec![];
        let mut backend = TemporaryLog { order: vec![] };
        clear_temporary_actors(&mut temporary, [Some(1), Some(2)], &mut backend);
        assert!(temporary.is_empty());
        assert!(backend.order.is_empty());
    }

    fn shadow_template(name: Option<&str>) -> ShadowTemplateEntry {
        ShadowTemplateEntry {
            model: FrameKey(0),
            name: name.map(|name| name.as_bytes().to_vec()),
        }
    }

    #[test]
    fn rva_1ad210_setup_shadow_select_prefers_last_name_match() {
        // C_game::SetupShadow GAME RVA 0x1ad210 (VA 0x5ad210).
        let templates = vec![
            shadow_template(Some("car")),
            shadow_template(Some("CAR")),
            shadow_template(None),
            shadow_template(Some("tree")),
        ];
        // Last match wins, ASCII-case-insensitive.
        assert_eq!(
            setup_shadow_select(&templates, Some(b"car"), 0),
            ShadowDuplicateSource::Template(1)
        );
        assert_eq!(
            setup_shadow_select(&templates, Some(b"TREE"), 0),
            ShadowDuplicateSource::Template(3)
        );
    }

    #[test]
    fn rva_1ad210_setup_shadow_select_falls_back_or_misses() {
        // C_game::SetupShadow GAME RVA 0x1ad210 (VA 0x5ad210).
        let templates = vec![shadow_template(Some("car")), shadow_template(None)];
        // Nameless item falls back to the model index.
        assert_eq!(
            setup_shadow_select(&templates, None, 1),
            ShadowDuplicateSource::ModelIndex(1)
        );
        // Named item with no match duplicates nothing.
        assert_eq!(
            setup_shadow_select(&templates, Some(b"house"), 0),
            ShadowDuplicateSource::NoMatch
        );
        assert_eq!(
            setup_shadow_select(&[], Some(b"car"), 2),
            ShadowDuplicateSource::NoMatch
        );
    }

    #[derive(Default)]
    struct ShadowLog {
        next: u32,
        calls: Vec<(&'static str, FrameKey, Vec<u8>, u32)>,
        missing: Vec<&'static [u8]>,
        fail_open: bool,
        fail_release: Option<FrameKey>,
    }

    impl ShadowModelOwners for ShadowLog {
        fn create_shadow_frame(&mut self) -> Result<FrameKey, String> {
            self.next += 1;
            let key = FrameKey(self.next);
            self.calls.push(("create", key, Vec::new(), 0));
            Ok(key)
        }
        fn open_shadow(&mut self, model: FrameKey, name: &[u8], flags: u32) -> Result<u32, String> {
            self.calls.push(("open", model, name.to_vec(), flags));
            if self.fail_open {
                return Err("archive unreadable".into());
            }
            Ok(if self.missing.contains(&name) {
                0x8000_0001
            } else {
                0
            })
        }
        fn unlink_shadow(&mut self, model: FrameKey) -> Result<(), String> {
            self.calls.push(("unlink", model, Vec::new(), 0));
            Ok(())
        }
        fn close_shadow(&mut self, model: FrameKey) -> Result<(), String> {
            self.calls.push(("close", model, Vec::new(), 0));
            Ok(())
        }
        fn release_shadow(&mut self, model: FrameKey) -> Result<(), String> {
            self.calls.push(("release", model, Vec::new(), 0));
            if self.fail_release == Some(model) {
                return Err("held".into());
            }
            Ok(())
        }
    }

    #[test]
    fn rva_1acfe0_add_shadow_model_creates_opens_and_pushes_the_basename() {
        // C_game::AddShadowModel GAME RVA 0x1acfe0 (VA 0x5acfe0).
        assert_eq!(ADD_SHADOW_MODEL_ENTRY, 0x5acfe0);
        let mut owners = ShadowLog::default();
        let mut shadow_temp = Vec::new();
        let opened =
            add_shadow_model(&mut shadow_temp, b"models\\ShadowManHIGH.i3d", &mut owners).unwrap();
        assert_eq!(opened, 0);
        // CreateFrame, then Open with the full name and flags 0.
        assert_eq!(
            owners.calls,
            vec![
                ("create", FrameKey(1), Vec::new(), 0),
                (
                    "open",
                    FrameKey(1),
                    b"models\\ShadowManHIGH.i3d".to_vec(),
                    0
                ),
            ]
        );
        assert_eq!(
            shadow_temp,
            vec![ShadowTemplateEntry {
                model: FrameKey(1),
                name: Some(b"ShadowManHIGH.i3d".to_vec()),
            }]
        );
    }

    #[test]
    fn rva_1acfe0_add_shadow_model_basename_follows_the_last_backslash() {
        let mut owners = ShadowLog::default();
        let mut shadow_temp = Vec::new();
        for name in [&b"car.i3d"[..], b"a\\b\\c.i3d", b"dir\\", b"x/y.i3d"] {
            add_shadow_model(&mut shadow_temp, name, &mut owners).unwrap();
        }
        let names: Vec<_> = shadow_temp
            .iter()
            .map(|entry| entry.name.clone().unwrap())
            .collect();
        // No backslash keeps the whole name; only '\\' separates.
        assert_eq!(
            names,
            vec![
                b"car.i3d".to_vec(),
                b"c.i3d".to_vec(),
                Vec::new(),
                b"x/y.i3d".to_vec()
            ]
        );
    }

    #[test]
    fn rva_1acfe0_add_shadow_model_pushes_a_missing_file_in_call_order() {
        let mut owners = ShadowLog {
            missing: vec![b"models\\alfaS.i3d"],
            ..Default::default()
        };
        let mut shadow_temp = Vec::new();
        let results: Vec<u32> = INIT_SHADOW_MODELS[3..6]
            .iter()
            .map(|(_, name)| {
                add_shadow_model(&mut shadow_temp, name.as_bytes(), &mut owners).unwrap()
            })
            .collect();
        // Open's NOFILE is ignored: the entry is still pushed.
        assert_eq!(results, vec![0, 0x8000_0001, 0]);
        assert_eq!(
            shadow_temp,
            vec![
                ShadowTemplateEntry {
                    model: FrameKey(1),
                    name: Some(b"ShadowGirl.i3d".to_vec()),
                },
                ShadowTemplateEntry {
                    model: FrameKey(2),
                    name: Some(b"alfaS.i3d".to_vec()),
                },
                ShadowTemplateEntry {
                    model: FrameKey(3),
                    name: Some(b"buick_coupS.i3d".to_vec()),
                },
            ]
        );
        // SetupShadow can select from the pushed list.
        assert_eq!(
            setup_shadow_select(&shadow_temp, Some(b"ALFAS.I3D"), 0),
            ShadowDuplicateSource::Template(1)
        );
    }

    #[test]
    fn rva_1acfe0_add_shadow_model_host_stop_hands_back_the_created_frame() {
        let mut owners = ShadowLog {
            fail_open: true,
            ..Default::default()
        };
        let mut shadow_temp = Vec::new();
        let failure =
            add_shadow_model(&mut shadow_temp, b"models\\x.i3d", &mut owners).unwrap_err();
        assert_eq!(failure.in_flight, Some(FrameKey(1)));
        assert!(shadow_temp.is_empty());
    }

    #[test]
    fn init_shadow_model_table_matches_the_init_calls() {
        assert_eq!(
            INIT_SHADOW_MODELS[0],
            (0x63769c, "models\\ShadowManHIGH.i3d")
        );
        assert_eq!(INIT_SHADOW_MODELS.len(), 43);
        assert_eq!(INIT_SHADOW_MODELS[6], (0x63760c, "models\\car_shadow.i3d"));
        // Two entries name the same file in different case.
        assert_eq!(INIT_SHADOW_MODELS[7], (0x6375f4, "models\\deliveryS.i3d"));
        assert_eq!(INIT_SHADOW_MODELS[24], (0x637484, "models\\Fv8SHDW.i3d"));
        assert_eq!(INIT_SHADOW_MODELS[39], (0x637328, "models\\deliverys.i3d"));
        assert_eq!(INIT_SHADOW_MODELS[42], (0x6372e8, "models\\hotrodp6s.i3d"));
        assert!(INIT_SHADOW_MODELS
            .iter()
            .all(|(_, name)| name.starts_with("models\\") && name.ends_with(".i3d")));
    }

    #[test]
    fn done_intern_releases_shadow_models_from_the_last() {
        let mut owners = ShadowLog::default();
        let mut shadow_temp = Vec::new();
        add_shadow_model(&mut shadow_temp, b"a.i3d", &mut owners).unwrap();
        add_shadow_model(&mut shadow_temp, b"b.i3d", &mut owners).unwrap();
        owners.calls.clear();
        done_intern_release_shadow_models(&mut shadow_temp, &mut owners).unwrap();
        let order: Vec<_> = owners.calls.iter().map(|call| (call.0, call.1)).collect();
        assert_eq!(
            order,
            vec![
                ("unlink", FrameKey(2)),
                ("close", FrameKey(2)),
                ("release", FrameKey(2)),
                ("unlink", FrameKey(1)),
                ("close", FrameKey(1)),
                ("release", FrameKey(1)),
            ]
        );
        assert!(shadow_temp.is_empty());
    }

    #[test]
    fn done_intern_shadow_release_stop_keeps_the_live_entries() {
        let mut owners = ShadowLog::default();
        let mut shadow_temp = Vec::new();
        for name in [&b"a.i3d"[..], b"b.i3d", b"c.i3d"] {
            add_shadow_model(&mut shadow_temp, name, &mut owners).unwrap();
        }
        owners.fail_release = Some(FrameKey(2));
        let error = done_intern_release_shadow_models(&mut shadow_temp, &mut owners).unwrap_err();
        assert!(error.starts_with("shadow_temp Release"), "{error}");
        let kept: Vec<_> = shadow_temp.iter().map(|entry| entry.model).collect();
        assert_eq!(kept, vec![FrameKey(1), FrameKey(2)]);
    }

    struct EntityLog {
        order: Vec<(char, ActorId, bool)>,
    }

    impl EntityBlockBackend for EntityLog {
        fn seat_for_cinema(&mut self, actor: ActorId, unknown: bool) {
            self.order.push(('s', actor, unknown));
        }
        fn wake_for_subtitles(&mut self, actor: ActorId) {
            self.order.push(('w', actor, false));
        }
    }

    fn candidate(actor: ActorId, is_entity: bool) -> BlockCandidate {
        BlockCandidate { actor, is_entity }
    }

    #[test]
    fn rva_1b7ed0_entity_block_seats_entities_active_then_inactive() {
        // C_game::EntityBlock GAME RVA 0x1b7ed0 (VA 0x5b7ed0).
        let active = vec![candidate(1, true), candidate(2, false), candidate(3, true)];
        let inactive = vec![candidate(4, true), candidate(5, false)];
        let mut backend = EntityLog { order: vec![] };
        entity_block(true, true, &active, &inactive, &mut backend);
        // Back of active first, then back of inactive; non-entities skipped.
        assert_eq!(
            backend.order,
            vec![('s', 3, true), ('s', 1, true), ('s', 4, true)]
        );
    }

    #[test]
    fn rva_1b7ed0_entity_block_unblock_wakes_for_subtitles() {
        // C_game::EntityBlock GAME RVA 0x1b7ed0 (VA 0x5b7ed0).
        let active = vec![candidate(1, true)];
        let inactive = vec![candidate(2, true)];
        let mut backend = EntityLog { order: vec![] };
        entity_block(false, true, &active, &inactive, &mut backend);
        assert_eq!(backend.order, vec![('w', 1, false), ('w', 2, false)]);
    }

    struct SoundLog {
        changed: Vec<(ActorId, i32)>,
    }

    impl ActorSoundBackend for SoundLog {
        fn sounds_change(&mut self, actor: ActorId, param: i32) {
            self.changed.push((actor, param));
        }
    }

    #[test]
    fn rva_1b83f0_stop_all_sounds_zeroes_back_first() {
        // C_game::StopAllSounds GAME RVA 0x1b83f0 (VA 0x5b83f0).
        let mut backend = SoundLog { changed: vec![] };
        stop_all_sounds(&[5, 6, 7], &mut backend);
        assert_eq!(backend.changed, vec![(7, 0), (6, 0), (5, 0)]);
        // Empty input drives nothing.
        let mut backend = SoundLog { changed: vec![] };
        stop_all_sounds(&[], &mut backend);
        assert!(backend.changed.is_empty());
    }

    #[test]
    fn rva_1ba310_clear_death_human_fade_empties_and_clears_blur() {
        // C_game::ClearDeathHumanFade GAME RVA 0x1ba310 (VA 0x5ba310).
        let mut fades = vec![
            DeathHumanFadeEntry { marker: 1 },
            DeathHumanFadeEntry { marker: 2 },
        ];
        let mut blur = true;
        clear_death_human_fade(&mut fades, &mut blur);
        assert!(fades.is_empty());
        assert!(!blur);
    }

    struct WeatherLog {
        writes: Vec<(u32, i32)>,
        values: [i32; 2],
    }

    impl WeatherLog {
        fn new(on: i32, count: i32) -> Self {
            Self {
                writes: vec![],
                values: [on, count],
            }
        }
    }

    impl WeatherSystemBackend for WeatherLog {
        fn weather_param(&self, param: u32) -> i32 {
            if param == 0 {
                self.values[0]
            } else {
                self.values[1]
            }
        }
        fn set_weather_param(&mut self, param: u32, value: i32) {
            self.writes.push((param, value));
            if param == 0 {
                self.values[0] = value;
            } else {
                self.values[1] = value;
            }
        }
    }

    #[test]
    fn rva_1b9540_osefuj_pocasi_uninitialized_is_noop() {
        // C_game::OsefujPocasi GAME RVA 0x1b9540 (VA 0x5b9540).
        let mut state = WeatherSwitchState::default();
        let mut backend = WeatherLog::new(1, 80);
        osefuj_pocasi(false, 0, 0, 1, &mut state, &mut backend);
        osefuj_pocasi(true, 0, 0, 1, &mut state, &mut backend);
        assert!(backend.writes.is_empty());
        assert!(!state.weather_on);
    }

    #[test]
    fn rva_1b9540_osefuj_pocasi_read_then_write() {
        // C_game::OsefujPocasi GAME RVA 0x1b9540 (VA 0x5b9540).
        let mut state = WeatherSwitchState {
            initialized: true,
            ..WeatherSwitchState::default()
        };
        let mut backend = WeatherLog::new(1, 80);
        // Read on-switch, then apply the write pass (effects 0: full count).
        state.game_effects = 2;
        state.weather_count = 80;
        osefuj_pocasi(true, 0, 0, 1, &mut state, &mut backend);
        assert!(state.weather_on);
        assert_eq!(backend.writes, vec![(0, 1), (1, 80)]);
        // Read count-switch afterwards.
        backend.values = [0, 40];
        osefuj_pocasi(true, 1, 0, 1, &mut state, &mut backend);
        assert_eq!(state.weather_count, 40);
        // Scene switched off: read updates the switch, write pass skipped.
        backend.values = [0, 40];
        let len = backend.writes.len();
        osefuj_pocasi(true, 0, 0, 1, &mut state, &mut backend);
        assert!(!state.weather_on);
        assert_eq!(backend.writes.len(), len);
    }

    #[test]
    fn rva_1b9540_osefuj_pocasi_write_scales_by_effects() {
        // C_game::OsefujPocasi GAME RVA 0x1b9540 (VA 0x5b9540).
        let mut state = WeatherSwitchState {
            initialized: true,
            weather_on: true,
            weather_count: 81,
            game_effects: 0,
        };
        let mut backend = WeatherLog::new(1, 0);
        osefuj_pocasi(false, u32::MAX, 0, 1, &mut state, &mut backend);
        // 81 / 20 truncates toward zero.
        assert_eq!(backend.writes, vec![(0, 1), (1, 4)]);
        state.game_effects = 1;
        osefuj_pocasi(false, u32::MAX, 0, 1, &mut state, &mut backend);
        assert_eq!(backend.writes.last(), Some(&(1, 10)));
        // Unknown level leaves the scene untouched.
        state.game_effects = 9;
        let len = backend.writes.len();
        osefuj_pocasi(false, u32::MAX, 0, 1, &mut state, &mut backend);
        assert_eq!(backend.writes.len(), len);
        // Weather off: no writes at all.
        state.weather_on = false;
        osefuj_pocasi(false, u32::MAX, 0, 1, &mut state, &mut backend);
        assert_eq!(backend.writes.len(), len);
    }

    struct InterCityLog {
        erased: Vec<u32>,
        released: Vec<FrameId>,
    }

    impl InterCityBackend for InterCityLog {
        fn erase_coll(&mut self, coll: u32) {
            self.erased.push(coll);
        }
        fn release_frame(&mut self, frame: FrameId) {
            self.released.push(frame);
        }
    }

    #[test]
    fn rva_1bbb20_inter_city_game_done_releases_back_first() {
        // C_game::InterCity_GameDoneInGameDone GAME RVA 0x1bbb20 (VA 0x5bbb20).
        let mut boxes = InterCityBoxes {
            colls: Some(vec![Some(10), None, Some(30)]),
            frames: Some(vec![Some(1), Some(2), None]),
            matrices_present: true,
            inv_matrices_present: true,
            num: 3,
        };
        let mut backend = InterCityLog {
            erased: vec![],
            released: vec![],
        };
        inter_city_game_done(&mut boxes, &mut backend);
        // Back first; absent slots skipped.
        assert_eq!(backend.erased, vec![30, 10]);
        assert_eq!(backend.released, vec![2, 1]);
        assert_eq!(boxes.num, 0);
        assert!(boxes.colls.is_none() && boxes.frames.is_none());
        assert!(!boxes.matrices_present && !boxes.inv_matrices_present);
    }

    #[test]
    fn rva_1bbb20_inter_city_game_done_absent_is_noop() {
        // C_game::InterCity_GameDoneInGameDone GAME RVA 0x1bbb20 (VA 0x5bbb20).
        let mut boxes = InterCityBoxes::default();
        let mut backend = InterCityLog {
            erased: vec![],
            released: vec![],
        };
        inter_city_game_done(&mut boxes, &mut backend);
        assert!(backend.erased.is_empty() && backend.released.is_empty());
    }

    #[test]
    fn rva_1bab80_inter_city_box_count_city_gets_four_more() {
        // C_game::InterCity_GameInit GAME RVA 0x1bab80 (VA 0x5bab80), fragment.
        assert_eq!(inter_city_box_count("mise16-mesto"), 13);
        assert_eq!(inter_city_box_count("MISE16-MESTO"), 13);
        assert_eq!(inter_city_box_count("mise01"), 9);
        assert_eq!(inter_city_box_count(""), 9);
    }

    #[test]
    fn rva_1ae480_load_diff_data_parses_chunks_and_rejects_malformed_bytes() {
        // C_game::LoadDiffData GAME RVA 0x1ae480 (VA 0x5ae480).
        assert_eq!(LOAD_DIFF_DATA_ENTRY, 0x5ae480);

        fn make_chunk(chunk_type: u16, payload: &[u8]) -> Vec<u8> {
            let mut out = Vec::with_capacity(6 + payload.len());
            out.extend_from_slice(&chunk_type.to_le_bytes());
            out.extend_from_slice(&((6 + payload.len()) as i32).to_le_bytes());
            out.extend_from_slice(payload);
            out
        }
        fn push_len_str(out: &mut Vec<u8>, s: &str) {
            out.extend_from_slice(&(s.len() as i32).to_le_bytes());
            out.extend_from_slice(s.as_bytes());
        }

        #[derive(Default)]
        struct FakeDiffBackend {
            file_bytes: Option<Vec<u8>>,
            cleared: usize,
            opened_path: Option<String>,
            next_frame: FrameId,
            next_actor: ActorId,
            frame_types: std::collections::BTreeMap<FrameId, i32>,
            named_frames: std::collections::BTreeMap<String, FrameId>,
            frame_actors: std::collections::BTreeMap<FrameId, ActorId>,
            models_opened: Vec<(FrameId, String)>,
            lights_added: Vec<(FrameId, FrameId)>,
            created_actor_types: Vec<i32>,
            human_loads: Vec<(ActorId, bool)>,
            released_frames: Vec<FrameId>,
            sounds_applied: Vec<DiffSoundConfig>,
        }
        impl LoadDiffDataBackend for FakeDiffBackend {
            fn clear_diff_data(&mut self) {
                self.cleared += 1;
            }
            fn open_diff_file(&mut self, path: &str) -> Option<Vec<u8>> {
                self.opened_path = Some(path.to_string());
                self.file_bytes.clone()
            }
            fn find_frame(&self, name: &str, _sector_only: bool) -> Option<FrameId> {
                self.named_frames.get(name).copied()
            }
            fn primary_sector(&self) -> FrameId {
                1
            }
            fn frame_has_actor(&self, frame: FrameId) -> bool {
                self.frame_actors.contains_key(&frame)
            }
            fn create_frame(&mut self, frame_type: i32) -> Option<FrameId> {
                self.next_frame += 1;
                let id = 100 + self.next_frame;
                self.frame_types.insert(id, frame_type);
                Some(id)
            }
            fn frame_type(&self, frame: FrameId) -> i32 {
                self.frame_types.get(&frame).copied().unwrap_or(0)
            }
            fn frame_set_transform(
                &mut self,
                frame: FrameId,
                _pos: [f32; 3],
                _scale: [f32; 3],
                _rot: [f32; 4],
                name: &str,
            ) {
                self.named_frames.insert(name.to_string(), frame);
            }
            fn frame_link_to(&mut self, _frame: FrameId, _parent: FrameId) {}
            fn model_cache_open(&mut self, frame: FrameId, file_name: &str) {
                self.models_opened.push((frame, file_name.to_string()));
            }
            fn apply_sound_config(&mut self, _frame: FrameId, config: &DiffSoundConfig) {
                self.sounds_applied.push(config.clone());
            }
            fn apply_light_config(&mut self, _frame: FrameId, _config: &DiffLightConfig) {}
            fn sector_add_light(&mut self, sector: FrameId, light: FrameId) {
                self.lights_added.push((sector, light));
            }
            fn frame_update(&mut self, _frame: FrameId) {}
            fn scene_add_frame(&mut self, _frame: FrameId) {}
            fn frame_release(&mut self, frame: FrameId) {
                self.released_frames.push(frame);
            }
            fn create_actor(&mut self, actor_type: i32) -> Option<ActorId> {
                self.next_actor += 1;
                self.created_actor_types.push(actor_type);
                Some(200 + self.next_actor)
            }
            fn actor_init(&mut self, _actor: ActorId, _frame: FrameId) -> bool {
                true
            }
            fn set_frame_actor(&mut self, frame: FrameId, actor: ActorId) {
                self.frame_actors.insert(frame, actor);
            }
            fn actor_load_data(
                &mut self,
                actor: ActorId,
                as_human: bool,
                chunk_bytes: &[u8],
            ) -> usize {
                self.human_loads.push((actor, as_human));
                chunk_bytes.len()
            }
            fn actor_game_init(&mut self, _actor: ActorId) {}
            fn mission_add_actor(&mut self, _actor: ActorId, _flag: bool) {}
            fn actor_set_not_saved(&mut self, _actor: ActorId, _not_saved: bool) {}
            fn actor_release(&mut self, _actor: ActorId) {}
            fn load_program_from_chunk(
                &mut self,
                chunk_bytes: &[u8],
            ) -> Option<(DiffProgram, usize)> {
                if chunk_bytes.len() < 4 {
                    return None;
                }
                let n = u32::from_le_bytes([
                    chunk_bytes[0],
                    chunk_bytes[1],
                    chunk_bytes[2],
                    chunk_bytes[3],
                ]) as usize;
                if 4 + n > chunk_bytes.len() {
                    return None;
                }
                let name = String::from_utf8_lossy(&chunk_bytes[4..4 + n]).into_owned();
                Some((DiffProgram { name }, 4 + n))
            }
        }

        // Missing file clears diff data and returns Ok(false).
        let mut backend = FakeDiffBackend::default();
        let mut state = DiffDataState::default();
        assert_eq!(
            load_diff_data("missing.bin", &mut state, &mut backend),
            Ok(false)
        );
        assert_eq!(backend.cleared, 1);
        assert_eq!(backend.opened_path.as_deref(), Some("diff\\missing.bin"));

        // Valid diff stream with model frame + player-remapped frame actor + light + sound + diff actor + program.
        let mut model_payload = Vec::new();
        model_payload.extend_from_slice(&FRAME_TYPE_MODEL.to_le_bytes());
        for f in [1.0f32, 2.0, 3.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0] {
            model_payload.extend_from_slice(&f.to_le_bytes());
        }
        push_len_str(&mut model_payload, "crate01");
        push_len_str(&mut model_payload, "Primary");
        push_len_str(&mut model_payload, "bedna.i3d");

        let mut frame_actor_payload = Vec::new();
        frame_actor_payload.extend_from_slice(&(ACTOR_TYPE_PLAYER as i32).to_le_bytes());
        frame_actor_payload.extend_from_slice(&[0xaa, 0xbb]);

        let mut light_payload = Vec::new();
        light_payload.extend_from_slice(&FRAME_TYPE_LIGHT.to_le_bytes());
        for f in [0.0f32; 10] {
            light_payload.extend_from_slice(&f.to_le_bytes());
        }
        push_len_str(&mut light_payload, "lamp01");
        push_len_str(&mut light_payload, "Primary");
        light_payload.extend_from_slice(&1i32.to_le_bytes()); // ltype
        for f in [1.0f32, 0.5, 0.25, 2.0] {
            light_payload.extend_from_slice(&f.to_le_bytes());
        }
        light_payload.push(1); // on
        for f in [1.0f32, 10.0, 0.5, 1.0] {
            light_payload.extend_from_slice(&f.to_le_bytes());
        }
        light_payload.extend_from_slice(&0x3u32.to_le_bytes()); // mode
        light_payload.extend_from_slice(&1i32.to_le_bytes()); // 1 sector
        light_payload.extend_from_slice(&4i32.to_le_bytes());
        light_payload.extend_from_slice(b"sec1\0");

        let mut sound_payload = Vec::new();
        sound_payload.extend_from_slice(&FRAME_TYPE_SOUND.to_le_bytes());
        for f in [0.0f32; 10] {
            sound_payload.extend_from_slice(&f.to_le_bytes());
        }
        push_len_str(&mut sound_payload, "snd01");
        push_len_str(&mut sound_payload, "Primary");
        push_len_str(&mut sound_payload, "amb.wav");
        sound_payload.extend_from_slice(&2i32.to_le_bytes());
        sound_payload.push(1);
        for f in [1.0f32, 2.0, 3.0, 4.0, 0.2, 0.8, 0.9, 0.4] {
            sound_payload.extend_from_slice(&f.to_le_bytes());
        }
        sound_payload.push(1);
        sound_payload.extend_from_slice(&1.0f32.to_le_bytes());

        let mut diff_actor_payload = Vec::new();
        push_len_str(&mut diff_actor_payload, "existing_frm");
        diff_actor_payload.extend_from_slice(&(ACTOR_TYPE_CAR as i32).to_le_bytes());

        let mut prog_payload = Vec::new();
        prog_payload.extend_from_slice(&5u32.to_le_bytes());
        prog_payload.extend_from_slice(b"sub01");

        let mut body = Vec::new();
        body.extend_from_slice(&make_chunk(CT_DIFF_FRAME, &model_payload));
        body.extend_from_slice(&make_chunk(CT_DIFF_FRAME_ACTOR, &frame_actor_payload));
        body.extend_from_slice(&make_chunk(CT_DIFF_FRAME, &light_payload));
        body.extend_from_slice(&make_chunk(CT_DIFF_FRAME, &sound_payload));
        body.extend_from_slice(&make_chunk(CT_DIFF_ACTOR, &diff_actor_payload));
        body.extend_from_slice(&make_chunk(CT_DIFF_PROGRAMS, &prog_payload));
        let full = make_chunk(CT_DIFF, &body);

        let mut backend = FakeDiffBackend {
            file_bytes: Some(full),
            ..FakeDiffBackend::default()
        };
        backend.named_frames.insert("sec1".to_string(), 77);
        backend.named_frames.insert("existing_frm".to_string(), 88);
        let mut state = DiffDataState::default();
        assert_eq!(
            load_diff_data("m01.dif", &mut state, &mut backend),
            Ok(true)
        );
        assert_eq!(state.diff_frames.len(), 3);
        assert_eq!(backend.released_frames.len(), 3);
        assert_eq!(backend.models_opened, vec![(101, "bedna.i3d".to_string())]);
        assert_eq!(backend.lights_added, vec![(77, 102)]);
        assert_eq!(backend.sounds_applied.len(), 1);
        assert_eq!(backend.sounds_applied[0].file_name, "amb.wav");
        assert_eq!(
            backend.created_actor_types,
            vec![ACTOR_TYPE_ENTITY as i32, ACTOR_TYPE_CAR as i32]
        );
        assert_eq!(backend.human_loads, vec![(201, true)]);
        assert_eq!(state.diff_actors, vec![202]);
        assert_eq!(state.active_actors, vec![201, 202]);
        assert_eq!(
            state.diff_programs,
            vec![DiffProgram {
                name: "sub01".to_string()
            }]
        );

        // Untrusted / malformed inputs rejected cleanly without panic or OOM.
        let bad_cases: &[(&[u8], DiffDataError)] = &[
            (&[0x01, 0x02], DiffDataError::Truncated),
            (
                &[0xd2, 0x04, 0x02, 0x00, 0x00, 0x00],
                DiffDataError::InvalidChunkSize,
            ),
            (
                &[0xd2, 0x04, 0xff, 0xff, 0xff, 0x7f],
                DiffDataError::InvalidChunkSize,
            ),
        ];
        for (bytes, expected) in bad_cases {
            let mut b = FakeDiffBackend {
                file_bytes: Some(bytes.to_vec()),
                ..FakeDiffBackend::default()
            };
            let mut st = DiffDataState::default();
            assert_eq!(load_diff_data("bad", &mut st, &mut b), Err(*expected));
        }

        // Hostile negative string length inside CT_DIFF_FRAME rejected.
        let mut bad_str = Vec::new();
        bad_str.extend_from_slice(&FRAME_TYPE_MODEL.to_le_bytes());
        for f in [0.0f32; 10] {
            bad_str.extend_from_slice(&f.to_le_bytes());
        }
        bad_str.extend_from_slice(&(-5i32).to_le_bytes());
        let bad_str_file = make_chunk(CT_DIFF, &make_chunk(CT_DIFF_FRAME, &bad_str));
        let mut b = FakeDiffBackend {
            file_bytes: Some(bad_str_file),
            ..FakeDiffBackend::default()
        };
        assert_eq!(
            load_diff_data("bad_str", &mut DiffDataState::default(), &mut b),
            Err(DiffDataError::InvalidStringLength)
        );

        // Hostile huge sector count inside FRAME_LIGHT rejected (anti-OOM).
        let mut bad_sectors = Vec::new();
        bad_sectors.extend_from_slice(&FRAME_TYPE_LIGHT.to_le_bytes());
        for f in [0.0f32; 10] {
            bad_sectors.extend_from_slice(&f.to_le_bytes());
        }
        push_len_str(&mut bad_sectors, "l_oom");
        push_len_str(&mut bad_sectors, "Primary");
        bad_sectors.extend_from_slice(&1i32.to_le_bytes());
        for f in [0.0f32; 4] {
            bad_sectors.extend_from_slice(&f.to_le_bytes());
        }
        bad_sectors.push(1);
        for f in [0.0f32; 4] {
            bad_sectors.extend_from_slice(&f.to_le_bytes());
        }
        bad_sectors.extend_from_slice(&0u32.to_le_bytes());
        bad_sectors.extend_from_slice(&i32::MAX.to_le_bytes());
        let bad_sec_file = make_chunk(CT_DIFF, &make_chunk(CT_DIFF_FRAME, &bad_sectors));
        let mut b = FakeDiffBackend {
            file_bytes: Some(bad_sec_file),
            ..FakeDiffBackend::default()
        };
        assert_eq!(
            load_diff_data("bad_sec", &mut DiffDataState::default(), &mut b),
            Err(DiffDataError::InvalidSectorCount)
        );
    }

    #[test]
    fn reset_intern_flags_sets_load_and_clears_loaded() {
        // Working-name fragment of the inline-only C_game::ResetIntern
        // (game.h:829-833); no outline GAME entry exists, so no RVA is
        // claimed here.
        let mut flags = InternLoadFlags {
            intern_load: false,
            intern_loaded: true,
        };
        reset_intern_flags(&mut flags);
        assert_eq!(
            flags,
            InternLoadFlags {
                intern_load: true,
                intern_loaded: false,
            }
        );
    }

    #[test]
    fn game_init_score_reset_switches_off_and_zeroes() {
        // Working-name fragment of C_game::Init (game.cpp:269-271); the
        // occupied Init entry keeps its port, so no RVA is claimed here.
        struct Log {
            counts: Vec<i32>,
        }
        impl HudBonusBackend for Log {
            fn bonus_set_count(&mut self, count: i32) {
                self.counts.push(count);
            }
        }
        let mut hud = Log { counts: vec![] };
        let mut state = ScoreState {
            score: 41,
            score_on: true,
        };
        game_init_score_reset(&mut state, &mut hud);
        assert!(!state.score_on);
        assert_eq!(state.score, 0);
        assert_eq!(hud.counts, vec![0x7fffffff]);
    }

    #[test]
    fn game_init_time_clear_zeroes_all_counters() {
        // Working-name fragment of C_game::Init (game.cpp:297-299); no RVA
        // claimed.
        let mut counters = GameTimeCounters {
            game_time: 7,
            game_frames: 9,
            init_frames: 11,
        };
        game_init_time_clear(&mut counters);
        assert_eq!(
            counters,
            GameTimeCounters {
                game_time: 0,
                game_frames: 0,
                init_frames: 0,
            }
        );
    }

    #[test]
    fn game_init_mission_end_clear_resets_end_flags() {
        // Working-name fragment of C_game::Init (game.cpp:294-296); no RVA
        // claimed.
        let mut flags = MissionEndFlags {
            game_done: true,
            mission_end: 2,
            growing_projectors: 5,
        };
        game_init_mission_end_clear(&mut flags);
        assert_eq!(
            flags,
            MissionEndFlags {
                game_done: false,
                mission_end: 0,
                growing_projectors: 0,
            }
        );
    }

    #[test]
    fn blood_manager_game_init_clears_live_list_without_deleting_stains() {
        use std::{cell::Cell, rc::Rc};

        struct StainFixture {
            identity: u32,
            drops: Rc<Cell<usize>>,
        }

        impl Drop for StainFixture {
            fn drop(&mut self) {
                self.drops.set(self.drops.get() + 1);
            }
        }

        let drops = Rc::new(Cell::new(0));
        let stains = [
            Box::new(StainFixture {
                identity: 1,
                drops: drops.clone(),
            }),
            Box::new(StainFixture {
                identity: 2,
                drops: drops.clone(),
            }),
        ];
        let mut manager = BloodManager {
            bloods: Vec::with_capacity(8),
        };
        manager.bloods.extend(
            stains
                .iter()
                .map(|stain| BloodRef::staged(stain.identity, 7)),
        );
        manager.bloods.push(manager.bloods[0]);
        let capacity = manager.bloods.capacity();

        manager.game_init();
        assert!(manager.bloods.is_empty());
        assert_eq!(manager.bloods.capacity(), capacity);
        assert_eq!(drops.get(), 0);
        assert_eq!([stains[0].identity, stains[1].identity], [1, 2]);
        manager.game_init();
        assert!(manager.bloods.is_empty());
        assert_eq!(manager.bloods.capacity(), capacity);
        drop(manager);
        assert_eq!(drops.get(), 0);
        drop(stains);
        assert_eq!(drops.get(), 2);
    }

    #[test]
    fn blood_frame_pool_clears_follow_native_order() {
        use crate::script_scheduler::FrameReferenceId;

        #[derive(Default)]
        struct OrderedPools {
            lists: GameInitLists,
            trace: Vec<(&'static str, [usize; 4])>,
        }

        impl OrderedPools {
            fn record(&mut self, pool: &'static str) {
                self.trace.push((
                    pool,
                    [
                        self.lists.blood_manager.bloods.len(),
                        self.lists.frame_placements.len(),
                        self.lists.hidden_frames.len(),
                        self.lists.created_frames.len(),
                    ],
                ));
            }
        }

        impl BloodAndFramePoolLists for OrderedPools {
            fn blood_manager(&mut self) -> &mut BloodManager {
                self.record("blood");
                &mut self.lists.blood_manager
            }
            fn frame_placements(&mut self) -> &mut Vec<SavedFramePlacement> {
                self.record("placements");
                &mut self.lists.frame_placements
            }
            fn hidden_frames(&mut self) -> &mut Vec<FrameReferenceId> {
                self.record("hidden");
                &mut self.lists.hidden_frames
            }
            fn created_frames(&mut self) -> &mut Vec<FrameReferenceId> {
                self.record("created");
                &mut self.lists.created_frames
            }
        }

        let frame = FrameReferenceId::from_existing(5);
        let mut pools = OrderedPools::default();
        pools
            .lists
            .blood_manager
            .bloods
            .extend([BloodRef::staged(1, 7), BloodRef::staged(2, 7)]);
        pools.lists.frame_placements.push(SavedFramePlacement::new(
            frame,
            [1.0, 2.0, 3.0],
            [4.0, 5.0, 6.0, 7.0],
            [8.0, 9.0, 10.0],
            None,
            false,
        ));
        pools.lists.hidden_frames.extend([frame; 3]);
        pools.lists.created_frames.extend([frame; 2]);

        clear_blood_and_frame_pools(&mut pools);

        assert_eq!(
            pools.trace,
            [
                ("blood", [2, 1, 3, 2]),
                ("placements", [0, 1, 3, 2]),
                ("hidden", [0, 0, 3, 2]),
                ("created", [0, 0, 0, 2]),
            ]
        );
        assert!(pools.lists.blood_manager.bloods.is_empty());
        assert!(pools.lists.frame_placements.is_empty());
        assert!(pools.lists.hidden_frames.is_empty());
        assert!(pools.lists.created_frames.is_empty());
    }

    #[test]
    fn blood_frame_pool_init_preserves_live_frames_and_other_lists() {
        use crate::model_loading::ModelArena;

        let mut arena = ModelArena::default();
        let parent = arena.create_model().unwrap().root();
        let child = arena.create_sound_frame().unwrap();
        let saved_parent = arena.create_model().unwrap().root();
        arena.graph.link_to(child, Some(parent)).unwrap();
        arena.set_frame_on(parent, 1).unwrap();
        arena.set_frame_on(child, 0).unwrap();
        arena
            .graph
            .set_frame_position_xyz(child, 5.5, -2.0, 0.25)
            .unwrap();
        let parent_ref = arena.lookup_reference(parent);
        let child_ref = arena.lookup_reference(child);
        let saved_parent_ref = arena.lookup_reference(saved_parent);
        let keys = [parent, child, saved_parent];
        let states = keys.map(|key| *arena.state(key).unwrap());
        let links = keys.map(|key| arena.links(key).unwrap());
        let references = keys.map(|key| arena.frame(key).unwrap().references);
        let frame_count = arena.live_frame_count();

        let mut lists = GameInitLists {
            diff_frames: vec![child_ref],
            paused_i_shows: vec![11],
            death_actors: vec![12],
            film_music_streams: vec![13],
            box_placement_temp: vec![BoxPlacementTemp::staged(
                parent_ref,
                Some(child_ref),
                [1.0, 2.0, 3.0],
                [4.0, 5.0, 6.0],
            )],
            ..GameInitLists::default()
        };
        let cleared_lists = lists.clone();
        lists.blood_manager.bloods = Vec::with_capacity(8);
        lists
            .blood_manager
            .bloods
            .extend([BloodRef::staged(1, 7), BloodRef::staged(1, 7)]);
        lists.frame_placements = Vec::with_capacity(8);
        lists.frame_placements.push(SavedFramePlacement::new(
            child_ref,
            [75.0, 50.0, 25.0],
            [2.0, 3.0, 4.0, 5.0],
            [6.0, 7.0, 8.0],
            Some(saved_parent_ref),
            true,
        ));
        lists.hidden_frames = Vec::with_capacity(8);
        lists
            .hidden_frames
            .extend([child_ref, parent_ref, child_ref]);
        lists.created_frames = Vec::with_capacity(8);
        lists
            .created_frames
            .extend([parent_ref, child_ref, parent_ref]);
        let capacities = [
            lists.blood_manager.bloods.capacity(),
            lists.frame_placements.capacity(),
            lists.hidden_frames.capacity(),
            lists.created_frames.capacity(),
        ];

        for _ in 0..2 {
            lists.init_blood_and_frame_pools();

            assert_eq!(lists, cleared_lists);
            assert_eq!(
                [
                    lists.blood_manager.bloods.capacity(),
                    lists.frame_placements.capacity(),
                    lists.hidden_frames.capacity(),
                    lists.created_frames.capacity(),
                ],
                capacities
            );
            assert_eq!(arena.live_frame_count(), frame_count);
            for (index, key) in keys.into_iter().enumerate() {
                assert_eq!(*arena.state(key).unwrap(), states[index]);
                assert_eq!(arena.links(key).unwrap(), links[index]);
                assert_eq!(arena.frame(key).unwrap().references, references[index]);
            }
        }
    }

    #[test]
    fn blood_frame_placement_values_preserve_scalar_bits() {
        use crate::script_scheduler::FrameReferenceId;

        let frame = FrameReferenceId::from_existing(0);
        let parent = FrameReferenceId::from_existing(u32::MAX);
        let position_bits = [0x80000000, 0x00000001, 0x7fc000a1];
        let rotation_bits = [0x40000000, 0xc0400000, 0x80000000, 0x7fc000b2];
        let scale_bits = [0xffc000c3, 0x7f800000, 0x80000001];
        let placement = SavedFramePlacement::new(
            frame,
            position_bits.map(f32::from_bits),
            rotation_bits.map(f32::from_bits),
            scale_bits.map(f32::from_bits),
            Some(parent),
            true,
        );

        assert_eq!(placement.frame(), frame);
        assert_eq!(placement.parent(), Some(parent));
        assert!(placement.on());
        assert_eq!(placement.pos().map(f32::to_bits), position_bits);
        assert_eq!(placement.rot().map(f32::to_bits), rotation_bits);
        assert_eq!(placement.scale().map(f32::to_bits), scale_bits);

        let disabled = SavedFramePlacement::new(
            frame,
            placement.pos(),
            placement.rot(),
            placement.scale(),
            None,
            false,
        );
        assert_eq!(disabled.parent(), None);
        assert!(!disabled.on());
        assert_eq!(disabled.pos().map(f32::to_bits), position_bits);
        assert_eq!(disabled.rot().map(f32::to_bits), rotation_bits);
        assert_eq!(disabled.scale().map(f32::to_bits), scale_bits);
    }

    #[test]
    fn shadow_name_buffers_outlive_list_clears_with_distinct_ids() {
        let mut buffers = ShadowNameBuffers::default();
        let first = buffers.allocate(vec![b'a'; 32].into_boxed_slice());
        let second = buffers.allocate(vec![b'b'; 40].into_boxed_slice());
        assert_ne!(first, second);
        let mut lists = GameInitLists::default();
        lists.free_shadow_names.extend([first, second]);
        lists.free_shadow_names.clear();
        assert_eq!(buffers.live_count(), 2);
        assert_eq!(buffers.get(first), Some(&[b'a'; 32][..]));
        assert_eq!(buffers.get(second).map(<[u8]>::len), Some(40));
        assert_eq!(ShadowNameBuffers::default().get(first), None);
    }

    #[test]
    fn game_init_heal_cheat_is_enabled() {
        // Working-name fragment of C_game::Init (game.cpp:273); no RVA
        // claimed.
        assert!(game_init_heal_cheat());
    }

    #[test]
    fn game_init_death_fade_time_matches_init_store() {
        // Working-name fragment of C_game::Init (game.cpp:275); no RVA
        // claimed.
        assert_eq!(GAME_INIT_DEATH_FADE_TIME, 7000);
        assert_eq!(game_init_death_fade_time(), 7000);
    }

    #[test]
    fn game_init_cheats_reset_clears_first_key_and_word() {
        // Working-name fragment of C_game::Init (game.cpp:292-293); no RVA
        // claimed. Only keys[0] is guaranteed by strcpy("", ...).
        let mut state = CheatKeysState {
            keys: [b'X'; 32],
            cheats: 0x1234,
        };
        game_init_cheats_reset(&mut state);
        assert_eq!(state.keys[0], 0);
        assert_eq!(state.keys[1], b'X');
        assert_eq!(state.cheats, 0);
    }

    #[test]
    fn reset_race6_and_timeout_events_nulls_programs_keeps_events() {
        // Working-name fragment of C_game::Init (game.cpp:300-305); no RVA
        // claimed.
        let mut state = GameInlineState::default();
        state.set_timeout_event(11, 21);
        state.set_player_fire_event(12, 22);
        state.set_player_horn_event(13, 23);
        state.set_player_wfall_event(14, 24);
        state.set_race6_state(true);
        reset_race6_and_timeout_events(&mut state);
        assert_eq!(state.timeout_event(), (0, 21));
        assert_eq!(state.player_fire_event(), (0, 22));
        assert_eq!(state.player_horn_event(), (0, 23));
        assert_eq!(state.player_wfall_event(), (0, 24));
        assert_eq!(state.get_race6_state(), RACE6_STATE_NONE);
    }

    #[test]
    fn game_init_weather_buffer_reset_stages_minus_one() {
        // Working-name fragment of C_game::Init (game.cpp:259); no RVA
        // claimed.
        let mut state = GameInlineState::default();
        state.set_weather_buffer(8);
        game_init_weather_buffer_reset(&mut state);
        assert_eq!(state.weather_buffer(), -1);
    }

    #[test]
    fn clear_death_actors_drains_the_list() {
        // Working-name fragment of C_game::Init (game.cpp:306); no RVA
        // claimed.
        let mut actors = vec![3u32, 7u32];
        clear_death_actors(&mut actors);
        assert!(actors.is_empty());
    }

    #[test]
    fn clear_light_cache_drains_and_parks_time() {
        // Working-name fragment of C_game::Init (game.cpp:307-308); no RVA
        // claimed.
        let mut cache = vec![1u32, 2u32];
        let mut time = 41;
        clear_light_cache(&mut cache, &mut time);
        assert!(cache.is_empty());
        assert_eq!(time, -1);
    }

    #[test]
    fn rva_178c60_is_possible_coll_reports_hit_and_miss() {
        // C_human::IsPossibleColl GAME RVA 0x178c60 (VA 0x578c60).
        assert_eq!(
            is_possible_coll(true, [0.0; 3], [0.0; 3], [0.0; 3], [0.0; 3], 0.0),
            None
        );
        let overlap = is_possible_coll(false, [0.0; 3], [0.0; 3], [0.0, 1.0, 0.0], [0.0; 3], 0.0)
            .expect("overlap must report");
        assert_eq!(overlap, (0.0, true));
        let (dist, hit) =
            is_possible_coll(false, [0.0; 3], [0.0; 3], [10.0, 1.0, 0.0], [0.0; 3], 0.0)
                .expect("separated still writes dist");
        assert!(!hit);
        assert_eq!(dist, -1.0);
        let (dist, hit) = is_possible_coll(
            false,
            [1.0, 0.0, 0.0],
            [0.0; 3],
            [5.0, 1.0, 0.0],
            [-1.0, 0.0, 0.0],
            0.0,
        )
        .expect("approach must report");
        assert!(hit);
        assert!(dist > 0.0 && dist < 5.0);
    }

    #[test]
    fn rva_178c60_is_possible_coll_retains_negative_discriminant_and_unbounded_hit() {
        // GAME 0x578c60: the negative discriminant is stored as `dist`
        // rather than the `-1.0` used for zero relative motion.
        let (miss_dist, hit) =
            is_possible_coll(false, [0.; 3], [0.; 3], [4., 1., 0.], [0., 0., 1.], 0.3).unwrap();
        assert!(!hit);
        assert!(miss_dist < -1., "negative discriminant: {miss_dist}");

        // The native method does not clamp its intersection time to a
        // single simulation step. A tangent at t=2 is still a positive hit.
        let (dist, hit) =
            is_possible_coll(false, [0.; 3], [0.; 3], [2., 1., 1.], [-1., 0., 0.], 0.3).unwrap();
        assert!(hit);
        assert_eq!(dist, 2.);
    }

    #[test]
    fn rva_16b180_add_to_cutscene_reports_boundary() {
        // C_human::AddToCutscene GAME RVA 0x16b180 (VA 0x56b180).
        assert_eq!(ADD_TO_CUTSCENE_ENTRY, 0x56b180);
        assert_eq!(
            add_to_cutscene(),
            Err(UnwrittenGameEntry::Unsupported { entry: 0x56b180 })
        );
    }

    #[test]
    fn rva_1b9390_tick_scream_areas_or_masks_camera_and_active_humans() {
        // C_game::TickScreamAreas GAME RVA 0x1b9390 (VA 0x5b9390).
        assert_eq!(TICK_SCREAM_AREAS_ENTRY, 0x5b9390);
        struct FakeScream {
            cam: [f32; 3],
            written: Vec<(ActorId, u16)>,
        }
        impl ScreamAreasTickBackend for FakeScream {
            fn camera_world_pos(&self) -> [f32; 3] {
                self.cam
            }
            fn area_check_point(&self, area_frame: FrameId, pos: [f32; 3]) -> bool {
                match area_frame {
                    10 => pos[0] >= 0.0 && pos[1] >= 1.0,
                    20 => pos[0] >= 5.0,
                    _ => false,
                }
            }
            fn actor_type(&self, actor: ActorId) -> u32 {
                match actor {
                    1 => ACTOR_TYPE_PLAYER,
                    2 => ACTOR_TYPE_ENTITY,
                    _ => ACTOR_TYPE_CAR,
                }
            }
            fn actor_world_pos(&self, actor: ActorId) -> [f32; 3] {
                match actor {
                    1 => [6.0, 0.5, 0.0],  // +1.0y => 1.5 -> hits 10 (0x2) and 20 (0x4)
                    2 => [-5.0, 0.0, 0.0], // hits neither -> defaults to 1
                    _ => [10.0, 10.0, 0.0],
                }
            }
            fn human_set_scream_areas(&mut self, actor: ActorId, ids: u16) {
                self.written.push((actor, ids));
            }
        }
        let areas = [
            ScreamAreaEntry { frame: 10, id: 0x2 },
            ScreamAreaEntry { frame: 20, id: 0x4 },
        ];
        let mut cam_ids = 0u16;
        let mut backend = FakeScream {
            cam: [-1.0, 0.0, 0.0],
            written: Vec::new(),
        };
        tick_scream_areas(&areas, &[1, 2, 3], &mut cam_ids, &mut backend);
        assert_eq!(cam_ids, 1);
        assert_eq!(backend.written, vec![(2, 1), (1, 0x6)]);

        backend.cam = [6.0, 2.0, 0.0];
        backend.written.clear();
        tick_scream_areas(&areas, &[1], &mut cam_ids, &mut backend);
        assert_eq!(cam_ids, 0x6);
    }

    #[test]
    fn rva_1baa40_remove_death_human_fade_releases_and_swap_removes() {
        // C_game::ItemBlurDelItem (legacy RemoveDeathHumanFade) GAME RVA 0x1baa40 (VA 0x5baa40).
        assert_eq!(REMOVE_DEATH_HUMAN_FADE_ENTRY, 0x5baa40);
        #[derive(Default)]
        struct ReleaseLog(Vec<FrameId>);
        impl ItemBlurReleaseBackend for ReleaseLog {
            fn release_frame(&mut self, frame: FrameId) {
                self.0.push(frame);
            }
        }
        let mut blurs = vec![
            ItemBlurEntry {
                actor: 1,
                frame: 10,
                frames: vec![Some(100), None, Some(102)],
                last_pos: [0.0; 3],
                speed: 0.0,
                on: true,
                spread: 1.0,
            },
            ItemBlurEntry {
                actor: 2,
                frame: 20,
                frames: vec![Some(200)],
                last_pos: [0.0; 3],
                speed: 0.0,
                on: false,
                spread: 1.0,
            },
        ];
        let mut log = ReleaseLog::default();
        assert!(!remove_death_human_fade(&mut blurs, -1, true, &mut log));
        assert!(!remove_death_human_fade(&mut blurs, 2, true, &mut log));
        assert!(remove_death_human_fade(&mut blurs, 0, false, &mut log));
        assert_eq!(log.0, vec![102, 100]);
        assert!(blurs[0].frames.is_empty());
        assert_eq!(blurs.len(), 2);

        log.0.clear();
        assert!(remove_death_human_fade(&mut blurs, 0, true, &mut log));
        assert_eq!(blurs.len(), 1);
        assert_eq!(blurs[0].actor, 2);
    }

    #[test]
    fn rva_1b7f70_add_invisible_actor_deduplicates_and_guards_none() {
        // C_game::AddInvisibleActor GAME RVA 0x1b7f70 (VA 0x5b7f70).
        assert_eq!(ADD_INVISIBLE_ACTOR_ENTRY, 0x5b7f70);
        let mut list = Vec::new();
        assert!(!add_invisible_actor(&mut list, None));
        assert!(add_invisible_actor(&mut list, Some(7)));
        assert!(!add_invisible_actor(&mut list, Some(7)));
        assert!(add_invisible_actor(&mut list, Some(9)));
        assert_eq!(
            list,
            vec![
                InvisibleActor { actor: 7, frame: 0 },
                InvisibleActor { actor: 9, frame: 0 }
            ]
        );
    }

    #[test]
    fn rva_1b8150_find_actors_vect_resolves_in_reverse_and_clears() {
        // C_game::FindActorsVect GAME RVA 0x1b8150 (VA 0x5b8150).
        assert_eq!(FIND_ACTORS_VECT_ENTRY, 0x5b8150);
        #[derive(Default)]
        struct Log(Vec<(u32, i32, u32)>);
        impl FindActorsVectBackend for Log {
            fn find_actor_later(&mut self, program: u32, reg: i32, id: u32) {
                self.0.push((program, reg, id));
            }
        }
        let mut pending = vec![
            FindActor {
                program: 10,
                reg: 1,
                id: 100,
            },
            FindActor {
                program: 0,
                reg: 2,
                id: 200,
            },
            FindActor {
                program: 30,
                reg: 3,
                id: 300,
            },
        ];
        let mut log = Log::default();
        assert_eq!(find_actors_vect(&mut pending, &mut log), 2);
        assert!(pending.is_empty());
        assert_eq!(log.0, vec![(30, 3, 300), (10, 1, 100)]);
    }

    #[test]
    fn rva_1b81e0_add_cutscene_particle_pushes_id() {
        // C_game::AddCutsceneParticle GAME RVA 0x1b81e0 (VA 0x5b81e0).
        assert_eq!(ADD_CUTSCENE_PARTICLE_ENTRY, 0x5b81e0);
        let mut particles = Vec::new();
        add_cutscene_particle(&mut particles, 3);
        add_cutscene_particle(&mut particles, 8);
        assert_eq!(particles, vec![3, 8]);
    }

    #[test]
    fn rva_1b8390_destroy_cutscene_particles_destroys_forward_and_clears() {
        // C_game::DestroyCutsceneParticles GAME RVA 0x1b8390 (VA 0x5b8390).
        assert_eq!(DESTROY_CUTSCENE_PARTICLES_ENTRY, 0x5b8390);
        #[derive(Default)]
        struct Log(Vec<i32>);
        impl CutsceneParticlesBackend for Log {
            fn destroy_particle(&mut self, particle: i32) {
                self.0.push(particle);
            }
        }
        let mut particles = vec![3, 8, 12];
        let mut log = Log::default();
        assert_eq!(destroy_cutscene_particles(&mut particles, &mut log), 3);
        assert!(particles.is_empty());
        assert_eq!(log.0, vec![3, 8, 12]);
    }

    #[test]
    fn rva_1b8e70_add_created_frame_to_vector_deduplicates() {
        // C_game::AddCreatedFrameToVector GAME RVA 0x1b8e70 (VA 0x5b8e70).
        assert_eq!(ADD_CREATED_FRAME_TO_VECTOR_ENTRY, 0x5b8e70);
        let mut frames = Vec::new();
        assert!(!add_created_frame_to_vector(&mut frames, None));
        assert!(add_created_frame_to_vector(&mut frames, Some(11)));
        assert!(!add_created_frame_to_vector(&mut frames, Some(11)));
        assert!(add_created_frame_to_vector(&mut frames, Some(22)));
        assert_eq!(frames, vec![11, 22]);
    }

    #[test]
    fn rva_1b9040_del_created_frame_to_vector_swap_removes() {
        // C_game::DelCreatedFrameToVector GAME RVA 0x1b9040 (VA 0x5b9040).
        let mut frames = vec![11, 22, 33];
        assert!(!del_created_frame_to_vector(&mut frames, None));
        assert!(!del_created_frame_to_vector(&mut frames, Some(99)));
        assert!(del_created_frame_to_vector(&mut frames, Some(11)));
        assert_eq!(frames, vec![33, 22]);
    }

    #[test]
    fn rva_1ba010_set_camera_rot_repair_captures_active_camera_rot() {
        // C_game::SetCameraRotRepair GAME RVA 0x1ba010 (VA 0x5ba010).
        assert_eq!(SET_CAMERA_ROT_REPAIR_ENTRY, 0x5ba010);
        let mut state = CameraRotRepairState::default();
        assert!(!set_camera_rot_repair(&mut state, None));
        assert!(!state.camera_rot_repair);
        assert!(set_camera_rot_repair(
            &mut state,
            Some([1.0, 0.0, 0.5, 0.0])
        ));
        assert!(state.camera_rot_repair);
        assert_eq!(state.camera_rot, [1.0, 0.0, 0.5, 0.0]);
    }

    #[test]
    fn rva_1ba080_clear_cartridges_unlinks_present_frames_in_order() {
        // C_game::ClearCartridges GAME RVA 0x1ba080 (VA 0x5ba080).
        assert_eq!(CLEAR_CARTRIDGES_ENTRY, 0x5ba080);
        #[derive(Default)]
        struct Log(Vec<FrameId>);
        impl ClearCartridgesBackend for Log {
            fn unlink_frame(&mut self, frame: FrameId) {
                self.0.push(frame);
            }
        }
        let cartridges = [Some(1), None, Some(3)];
        let shells = [None, Some(10), Some(11)];
        let mut log = Log::default();
        assert_eq!(clear_cartridges(&cartridges, &shells, &mut log), 4);
        assert_eq!(log.0, vec![1, 3, 10, 11]);
    }

    #[test]
    fn rva_1ba110_tick_car_sound_manager_toggles_near_and_far_cars() {
        // C_game::TickCarSoundManager GAME RVA 0x1ba110 (VA 0x5ba110).
        assert_eq!(TICK_CAR_SOUND_MANAGER_ENTRY, 0x5ba110);
        struct FakeCarSound {
            enabled: std::collections::BTreeMap<ActorId, bool>,
            changes: Vec<(ActorId, u32)>,
        }
        impl CarSoundManagerBackend for FakeCarSound {
            fn camera_world_pos(&self) -> [f32; 3] {
                [0.0, 0.0, 0.0]
            }
            fn actor_type(&self, actor: ActorId) -> u32 {
                if actor == 99 {
                    ACTOR_TYPE_ENTITY
                } else {
                    ACTOR_TYPE_CAR
                }
            }
            fn actor_act_state(&self, actor: ActorId) -> i32 {
                if actor == 4 {
                    ACTOR_STATE_NONE
                } else {
                    ACTOR_STATE_ACTIVE
                }
            }
            fn actor_world_pos(&self, actor: ActorId) -> [f32; 3] {
                match actor {
                    1 => [30.0, 0.0, 0.0],
                    2 => [5.0, 0.0, 0.0],
                    3 => [15.0, 0.0, 0.0],
                    _ => [1.0, 0.0, 0.0],
                }
            }
            fn car_sounds_enabled(&self, car: ActorId) -> bool {
                self.enabled.get(&car).copied().unwrap_or(false)
            }
            fn car_sounds_change(&mut self, car: ActorId, mode: u32) {
                self.enabled.insert(car, mode != 0);
                self.changes.push((car, mode));
            }
        }
        let actors = [1, 2, 3, 4, 99];
        let mut backend = FakeCarSound {
            enabled: std::collections::BTreeMap::new(),
            changes: Vec::new(),
        };
        // car_sounds < 1 -> no-op.
        tick_car_sound_manager(&actors, 0, true, &mut backend);
        assert!(backend.changes.is_empty());

        // Short period: enables nearest 2 (cars 2 and 3).
        tick_car_sound_manager(&actors, 2, true, &mut backend);
        assert_eq!(backend.changes, vec![(2, SOUNDS_ON), (3, SOUNDS_ON)]);

        // Long period: disables farther car (car 1 if enabled).
        backend.enabled.insert(1, true);
        backend.changes.clear();
        tick_car_sound_manager(&actors, 2, false, &mut backend);
        assert_eq!(backend.changes, vec![(1, 0)]);
    }

    #[test]
    fn rva_1b5450_lightness_add_reports_unsupported() {
        // C_game::LightnessAdd GAME RVA 0x1b5450 (VA 0x5b5450): STUB.
        assert_eq!(LIGHTNESS_ADD_ENTRY, 0x5b5450);
        assert_eq!(
            lightness_add(1, 2, 3, [0.0; 3]),
            Err(UnwrittenGameEntry::Unsupported { entry: 0x5b5450 })
        );
        assert_eq!(
            lightness_add(u32::MAX, 0, u16::MAX, [1.0, 2.0, 3.0]),
            Err(UnwrittenGameEntry::Unsupported { entry: 0x5b5450 })
        );
    }

    #[test]
    fn rva_1b56f0_lightness_del_reports_unsupported() {
        // C_game::LightnessDel GAME RVA 0x1b56f0 (VA 0x5b56f0): STUB.
        assert_eq!(LIGHTNESS_DEL_ENTRY, 0x5b56f0);
        assert_eq!(
            lightness_del(11),
            Err(UnwrittenGameEntry::Unsupported { entry: 0x5b56f0 })
        );
    }

    #[test]
    fn rva_1b7be0_destroy_control_signal_breaks_nearest_sign_and_notifies_police() {
        // C_game::DestroyControlSignal GAME RVA 0x1b7be0 (VA 0x5b7be0).
        assert_eq!(DESTROY_CONTROL_SIGNAL_ENTRY, 0x5b7be0);
        #[derive(Default)]
        struct FakeSignal {
            open: bool,
            police: bool,
            crashes: Vec<ControlSignalCrashRequest>,
            destroyed: Vec<(usize, usize)>,
            police_hits: Vec<Option<ActorId>>,
        }
        impl DestroyControlSignalBackend for FakeSignal {
            fn base_cache_is_open(&self) -> bool {
                self.open
            }
            fn base_cache_find_model(
                &self,
                model: u16,
                instance: u16,
            ) -> Option<(FrameId, String)> {
                Some((
                    u32::from(model) * 100 + u32::from(instance),
                    "models\\dopravni1B.I3D".to_string(),
                ))
            }
            fn create_crash_actors(&mut self, request: ControlSignalCrashRequest) {
                self.crashes.push(request);
            }
            fn base_cache_destroy_frame(&mut self, block_index: usize, model_index: usize) {
                self.destroyed.push((block_index, model_index));
            }
            fn police_is_active(&self) -> bool {
                self.police
            }
            fn police_destroy_signal_mark(&mut self, human: Option<ActorId>) {
                self.police_hits.push(human);
            }
        }
        let blocks = [ControlSignalCacheBlock {
            active: true,
            models: vec![
                ControlSignalCacheModel {
                    model: 3,
                    instance: 1,
                    visible: true,
                    pos: [8.0, 0.0, 0.0],
                },
                ControlSignalCacheModel {
                    model: 3,
                    instance: 2,
                    visible: true,
                    pos: [2.0, 1.0, 0.0],
                },
            ],
        }];
        let params = ControlSignalHitParams {
            pos: [0.0, 0.0, 0.0],
            from: [0.0; 3],
            dir: [3.0, 0.0, 4.0],
            human: Some(4),
        };
        let mut coll = ControlSignalColl {
            flags: COLLHF_CONTROL_SIGNAL,
        };
        let mut backend = FakeSignal {
            open: true,
            police: true,
            ..FakeSignal::default()
        };
        assert!(destroy_control_signal(
            Some(&mut coll),
            &blocks,
            &[3],
            params,
            &mut backend
        ));
        assert_ne!(coll.flags & COLLHF_DISABLED, 0);
        assert_eq!(backend.destroyed, vec![(0, 1)]);
        assert_eq!(backend.crashes.len(), 1);
        assert_eq!(backend.crashes[0].file_name, "dopravni1B.I3D");
        assert!((backend.crashes[0].speed - 5.0).abs() < 1e-5);
        assert_eq!(backend.police_hits, vec![Some(4)]);
        // Second call rejected because COLLHF_DISABLED is now set.
        assert!(!destroy_control_signal(
            Some(&mut coll),
            &blocks,
            &[3],
            params,
            &mut backend
        ));
    }

    #[test]
    fn rva_1b9690_add_dead_human_for_tick_deduplicates() {
        // C_game::AddDeadHumanForTick GAME RVA 0x1b9690 (VA 0x5b9690).
        assert_eq!(ADD_DEAD_HUMAN_FOR_TICK_ENTRY, 0x5b9690);
        let mut dead = Vec::new();
        assert!(add_dead_human_for_tick(&mut dead, 7));
        assert!(!add_dead_human_for_tick(&mut dead, 7));
        assert!(add_dead_human_for_tick(&mut dead, 8));
        assert_eq!(dead, vec![7, 8]);
    }

    #[test]
    fn rva_1b98c0_tick_dead_human_for_tick_registers_search_body_when_anim_ends() {
        // C_game::TickDeadHumanForTick GAME RVA 0x1b98c0 (VA 0x5b98c0).
        assert_eq!(TICK_DEAD_HUMAN_FOR_TICK_ENTRY, 0x5b98c0);
        #[derive(Default)]
        struct FakeDeadTick {
            anim_on: std::collections::BTreeMap<ActorId, bool>,
            in_car: std::collections::BTreeMap<ActorId, bool>,
            ticked: Vec<(ActorId, u32)>,
            setups: Vec<DeadBodyUsingObject>,
            added_using: Vec<ActorId>,
        }
        impl DeadHumanTickBackend for FakeDeadTick {
            fn model_tick(&mut self, human: ActorId, time: u32) {
                self.ticked.push((human, time));
            }
            fn anim_machine_is_active(&self, _human: ActorId) -> bool {
                true
            }
            fn anim_machine_tick(&mut self, _human: ActorId, _time: u32) {}
            fn human_pos(&self, _human: ActorId) -> [f32; 3] {
                [1.0, 2.0, 3.0]
            }
            fn human_dir(&self, _human: ActorId) -> [f32; 3] {
                [0.0, 0.0, 1.0]
            }
            fn frame_set_pos(&mut self, _human: ActorId, _pos: [f32; 3]) {}
            fn frame_set_dir(&mut self, _human: ActorId, _dir: [f32; 3], _roll: f32) {}
            fn frame_update(&mut self, _human: ActorId) {}
            fn anim_machine_anim_index(&self, _human: ActorId) -> u32 {
                0
            }
            fn model_anim_is_on(&self, human: ActorId, _anim_index: u32) -> bool {
                self.anim_on.get(&human).copied().unwrap_or(false)
            }
            fn find_back1_world_pos(&self, _human: ActorId) -> Option<[f32; 3]> {
                Some([4.0, 1.0, 2.0])
            }
            fn setup_search_dead_body_using_object(
                &mut self,
                _human: ActorId,
                obj: DeadBodyUsingObject,
            ) {
                self.setups.push(obj);
            }
            fn human_in_car(&self, human: ActorId) -> bool {
                self.in_car.get(&human).copied().unwrap_or(false)
            }
            fn add_using_object(&mut self, human: ActorId) {
                self.added_using.push(human);
            }
        }
        let mut dead = vec![10, 20, 30];
        let mut backend = FakeDeadTick::default();
        backend.anim_on.insert(10, true);
        backend.anim_on.insert(20, false);
        backend.anim_on.insert(30, false);
        backend.in_car.insert(30, true);

        tick_dead_human_for_tick(&mut dead, 100, &mut backend);
        assert_eq!(dead, vec![10]);
        assert_eq!(backend.setups.len(), 2);
        assert_eq!(backend.setups[0].pos, [4.0, 1.5, 2.0]);
        assert_eq!(backend.setups[0].action, USING_ACTION_SEARCH_DEAD_BODY);
        assert_eq!(backend.added_using, vec![20]);
    }

    #[test]
    fn rva_1ba390_item_blur_tick_spreads_copies_and_unlinks_when_slow_or_off() {
        // C_game::ItemBlurTick GAME RVA 0x1ba390 (VA 0x5ba390).
        assert_eq!(ITEM_BLUR_TICK_ENTRY, 0x5ba390);
        #[derive(Default)]
        struct FakeBlur {
            actor_pos: [f32; 3],
            rendered: bool,
            unlinked: Vec<FrameId>,
            placed: Vec<(FrameId, [f32; 3])>,
        }
        impl ItemBlurTickBackend for FakeBlur {
            fn camera_world_pos(&self) -> [f32; 3] {
                [0.0, 0.0, 0.0]
            }
            fn camera_matrix(&self) -> [[f32; 4]; 4] {
                i3d_identity_matrix()
            }
            fn actor_is_rendered(&self, _actor: ActorId) -> bool {
                self.rendered
            }
            fn actor_frame_is_on(&self, _actor: ActorId) -> bool {
                true
            }
            fn actor_frame_has_parent(&self, _actor: ActorId) -> bool {
                true
            }
            fn actor_world_pos(&self, _actor: ActorId) -> [f32; 3] {
                self.actor_pos
            }
            fn frame_world_pos(&self, _frame: FrameId) -> [f32; 3] {
                self.actor_pos
            }
            fn frame_world_rot_quat(&self, _frame: FrameId) -> [f32; 4] {
                [1.0, 0.0, 0.0, 0.0]
            }
            fn frame_unlink(&mut self, frame: FrameId) {
                self.unlinked.push(frame);
            }
            fn frame_set_pos(&mut self, frame: FrameId, pos: [f32; 3]) {
                self.placed.push((frame, pos));
            }
            fn frame_set_rot(&mut self, _frame: FrameId, _rot: [f32; 4]) {}
            fn frame_update(&mut self, _frame: FrameId) {}
            fn scene_set_frame_sector(&mut self, _frame: FrameId) {}
        }
        let mut blurs = vec![ItemBlurEntry {
            actor: 1,
            frame: 10,
            frames: vec![Some(101), Some(102)],
            last_pos: [0.0, 0.0, 0.0],
            speed: 10.0,
            on: false,
            spread: 1.0,
        }];
        let mut backend = FakeBlur {
            actor_pos: [10.0, 0.0, 0.0],
            rendered: true,
            ..FakeBlur::default()
        };
        // time == 0 -> no-op.
        item_blur_tick(&mut blurs, 0, &mut backend);
        assert!(!blurs[0].on);

        // Moving 10 m in 500 ms -> v = 20, speed = 15, s = min(3.0, 1.0) = 1.0 -> step = 0.5 along +x.
        item_blur_tick(&mut blurs, 500, &mut backend);
        assert!(blurs[0].on);
        assert_eq!(backend.placed.len(), 2);
        assert!((backend.placed[0].1[0] - 9.5).abs() < 1e-4);
        assert!((backend.placed[1].1[0] - 9.0).abs() < 1e-4);

        // When no longer rendered, unlinks in reverse and turns off.
        backend.rendered = false;
        backend.unlinked.clear();
        item_blur_tick(&mut blurs, 500, &mut backend);
        assert!(!blurs[0].on);
        assert_eq!(backend.unlinked, vec![102, 101]);
    }

    #[test]
    fn rva_1bab20_rec_prepare_humans_resets_only_players_and_entities() {
        // C_game::RecPrepareHumans GAME RVA 0x1bab20 (VA 0x5bab20).
        assert_eq!(REC_PREPARE_HUMANS_ENTRY, 0x5bab20);
        #[derive(Default)]
        struct Log(Vec<(&'static str, ActorId)>);
        impl RecPrepareHumansBackend for Log {
            fn actor_type(&self, actor: ActorId) -> u32 {
                match actor {
                    1 => ACTOR_TYPE_PLAYER,
                    2 => ACTOR_TYPE_CAR,
                    _ => ACTOR_TYPE_ENTITY,
                }
            }
            fn reset_weapon_effects(&mut self, human: ActorId) {
                self.0.push(("reset", human));
            }
            fn set_weapon_displaced(&mut self, human: ActorId, displaced: bool) {
                assert!(displaced);
                self.0.push(("displace", human));
            }
            fn repair_weapon_position(&mut self, human: ActorId) {
                self.0.push(("repair", human));
            }
        }
        let mut log = Log::default();
        assert_eq!(rec_prepare_humans(&[1, 2, 3], &mut log), 2);
        assert_eq!(
            log.0,
            vec![
                ("reset", 3),
                ("displace", 3),
                ("repair", 3),
                ("reset", 1),
                ("displace", 1),
                ("repair", 1),
            ]
        );
    }

    #[test]
    fn rva_1bb570_add_inter_city_box_creates_dummy_and_inserts_obb() {
        // AddInterCityBox GAME RVA 0x1bb570 (VA 0x5bb570).
        assert_eq!(ADD_INTER_CITY_BOX_ENTRY, 0x5bb570);
        #[derive(Default)]
        struct FakeBoxBackend {
            next_frame: FrameId,
            next_coll: u32,
            pos: [f32; 3],
            rot: [f32; 4],
            scale: [f32; 3],
            inserted: Vec<InterCityCollRecord>,
        }
        impl AddInterCityBoxBackend for FakeBoxBackend {
            fn create_dummy_frame(&mut self) -> Option<FrameId> {
                self.next_frame += 1;
                Some(500 + self.next_frame)
            }
            fn dummy_set_bbox(&mut self, _frame: FrameId, _min: [f32; 3], _max: [f32; 3]) {}
            fn frame_set_pos(&mut self, _frame: FrameId, pos: [f32; 3]) {
                self.pos = pos;
            }
            fn frame_set_rot(&mut self, _frame: FrameId, rot: [f32; 4]) {
                self.rot = rot;
            }
            fn frame_set_scale(&mut self, _frame: FrameId, scale: [f32; 3]) {
                self.scale = scale;
            }
            fn frame_update(&mut self, _frame: FrameId) {}
            fn frame_world_pos(&self, _frame: FrameId) -> [f32; 3] {
                self.pos
            }
            fn frame_world_rot(&self, _frame: FrameId) -> [f32; 4] {
                self.rot
            }
            fn frame_world_scale(&self, _frame: FrameId) -> [f32; 3] {
                self.scale
            }
            fn dyn_insert(&mut self, coll: InterCityCollRecord) -> u32 {
                self.inserted.push(coll);
                self.next_coll += 1;
                700 + self.next_coll
            }
        }
        let mut boxes = InterCityBoxes::default();
        let mut backend = FakeBoxBackend::default();
        let ok = add_inter_city_box(
            &mut boxes,
            InterCityBoxParams {
                pos: [10.0, 2.0, -5.0],
                axis: [0.0, 1.0, 0.0],
                angle_deg: 90.0,
                scale: [4.0, 6.0, 2.0],
            },
            &mut backend,
        );
        assert!(ok);
        assert_eq!(boxes.num, 1);
        assert_eq!(boxes.frames, Some(vec![Some(501)]));
        assert_eq!(boxes.colls, Some(vec![Some(701)]));
        assert!(boxes.matrices_present && boxes.inv_matrices_present);
        let rec = backend.inserted[0];
        assert_eq!(rec.coll_type, DYNCOLL_OBB);
        assert_eq!(rec.flags, DYNCOLLF_TRIGGER);
        assert_eq!(rec.bsphere_pos, [10.0, 2.0, -5.0]);
        assert_eq!(rec.bbox_min, [-2.0, -3.0, -1.0]);
        assert_eq!(rec.bbox_max, [2.0, 3.0, 1.0]);
        // Verify matrix * inv_matrix transforms world_pos back to origin.
        let back = i3d_transform_point(rec.bsphere_pos, &rec.inv_matrix);
        assert!(back[0].abs() < 1e-4 && back[1].abs() < 1e-4 && back[2].abs() < 1e-4);
    }

    #[test]
    fn rva_0aa7a0_traffic_car_ctor_initializes_defaults_and_static_coeffs() {
        // C_traffic_car::C_traffic_car GAME RVA 0x0aa7a0 (VA 0x4aa7a0).
        assert_eq!(TRAFFIC_CAR_CTOR_ENTRY, 0x4aa7a0);
        let mut globals = TrafficCarGlobals {
            police_coefff: 0.25,
            mafian_coefff: 0.5,
            elems_coefff: 0.75,
            ..Default::default()
        };
        let state = traffic_car_ctor(&mut globals);
        assert_eq!(state.actor_type, ACTOR_TYPE_TRAFFIC_CAR);
        assert_eq!(state.num_elems, 0);
        assert_eq!(state.data_num_elems, 0);
        assert_eq!(state.names, None);
        assert_eq!(state.num_names, 0);
        assert_eq!(state.reach_min, 150.0);
        assert_eq!(state.reach_max, 170.0);
        assert_eq!(state.remove_dist, 180.0);
        assert_eq!(globals.police_coefff, 1.0);
        assert_eq!(globals.mafian_coefff, 1.0);
        assert_eq!(globals.elems_coefff, 1.0);
    }

    #[test]
    fn rva_0aa830_traffic_car_dtor_frees_names_array() {
        // C_traffic_car::~C_traffic_car GAME RVA 0x0aa830 (VA 0x4aa830).
        assert_eq!(TRAFFIC_CAR_DTOR_ENTRY, 0x4aa830);
        let mut globals = TrafficCarGlobals::default();
        let mut state = traffic_car_ctor(&mut globals);
        state.num_names = 2;
        state.names = Some(vec![
            TrafficCarNameEntry {
                name: [0; 0x14],
                weight: 1.0,
                max_colors: 3,
                police: false,
                no_lane_change: false,
                mafia: false,
            },
            TrafficCarNameEntry {
                name: [0; 0x14],
                weight: 0.5,
                max_colors: 1,
                police: true,
                no_lane_change: true,
                mafia: false,
            },
        ]);
        assert_eq!(traffic_car_dtor(&mut state), 2);
        assert_eq!(state.names, None);
        assert_eq!(state.num_names, 2);
        assert_eq!(traffic_car_dtor(&mut state), 0);
    }

    #[test]
    fn rva_0aa860_traffic_car_init_clears_bridges_before_null_check() {
        // C_traffic_car::Init GAME RVA 0x0aa860 (VA 0x4aa860).
        assert_eq!(TRAFFIC_CAR_INIT_ENTRY, 0x4aa860);
        struct MockInit {
            result: bool,
            calls: Vec<FrameId>,
        }
        impl TrafficCarInitBackend for MockInit {
            fn actor_init(&mut self, frame: FrameId) -> bool {
                self.calls.push(frame);
                self.result
            }
        }
        let mut globals = TrafficCarGlobals {
            v_bridges: vec![TrafficCarBridgeEntry {
                bridge: 11,
                node: 22,
            }],
            ..Default::default()
        };
        let mut state = traffic_car_ctor(&mut globals);
        let mut backend = MockInit {
            result: true,
            calls: Vec::new(),
        };
        assert!(!traffic_car_init(
            &mut state,
            &mut globals,
            None,
            &mut backend
        ));
        assert!(globals.v_bridges.is_empty());
        assert!(backend.calls.is_empty());
        assert_eq!(state.frame, None);

        globals.v_bridges.push(TrafficCarBridgeEntry {
            bridge: 33,
            node: 44,
        });
        assert!(traffic_car_init(
            &mut state,
            &mut globals,
            Some(9),
            &mut backend
        ));
        assert!(globals.v_bridges.is_empty());
        assert_eq!(backend.calls, vec![9]);
        assert_eq!(state.frame, Some(9));
    }

    #[test]
    fn rva_0aa8b0_traffic_car_change_state_updates_active_and_inactive_cars() {
        // C_traffic_car::ChangeState GAME RVA 0x0aa8b0 (VA 0x4aa8b0).
        assert_eq!(TRAFFIC_CAR_CHANGE_STATE_ENTRY, 0x4aa8b0);
        struct MockChange {
            night: bool,
            upper: bool,
            log: Vec<String>,
        }
        impl TrafficCarChangeStateBackend for MockChange {
            fn is_night_mission(&self) -> bool {
                self.night
            }
            fn car_set_main_lights(&mut self, car: ActorId, on: bool) {
                self.log.push(format!("lights:{car}:{on}"));
            }
            fn car_update(&mut self, car: ActorId, dt: u32) {
                self.log.push(format!("car_upd:{car}:{dt}"));
            }
            fn frame_set_on(&mut self, frame: FrameId, on: bool) {
                self.log.push(format!("frm_on:{frame}:{on}"));
            }
            fn frame_update(&mut self, frame: FrameId) {
                self.log.push(format!("frm_upd:{frame}"));
            }
            fn car_get_upper_coll_on(&self, _car: ActorId) -> bool {
                self.upper
            }
            fn car_set_dynamic_colls_on(&mut self, car: ActorId, on: bool, upper: bool) {
                self.log.push(format!("colls:{car}:{on}:{upper}"));
            }
        }

        let mut globals = TrafficCarGlobals::default();
        let mut state = traffic_car_ctor(&mut globals);
        state.num_elems = 3;
        state.elems = Some(vec![
            Some(TrafficCarActiveSlot {
                active: true,
                car: 10,
                frame: 100,
            }),
            None,
            Some(TrafficCarActiveSlot {
                active: true,
                car: 20,
                frame: 200,
            }),
        ]);

        // Active state: reverse order (20 then 10), exact 5-call sequence each.
        state.act_state = ACTOR_STATE_ACTIVE;
        let mut active_log = MockChange {
            night: false,
            upper: true,
            log: Vec::new(),
        };
        traffic_car_change_state(&state, &mut active_log);
        assert_eq!(
            active_log.log,
            vec![
                "lights:20:true",
                "car_upd:20:1",
                "frm_on:200:true",
                "frm_upd:200",
                "colls:20:true:true",
                "lights:10:true",
                "car_upd:10:1",
                "frm_on:100:true",
                "frm_upd:100",
                "colls:10:true:true",
            ]
        );

        // Inactive on day mission: does NOT call SetMainLights(false).
        state.act_state = ACTOR_STATE_INACTIVE;
        let mut day_log = MockChange {
            night: false,
            upper: false,
            log: Vec::new(),
        };
        traffic_car_change_state(&state, &mut day_log);
        assert_eq!(
            day_log.log,
            vec![
                "frm_on:200:false",
                "frm_upd:200",
                "colls:20:false:false",
                "frm_on:100:false",
                "frm_upd:100",
                "colls:10:false:false",
            ]
        );

        // Inactive on night mission: turns lights off between frame Update and colls.
        let mut night_log = MockChange {
            night: true,
            upper: true,
            log: Vec::new(),
        };
        traffic_car_change_state(&state, &mut night_log);
        assert_eq!(
            night_log.log,
            vec![
                "frm_on:200:false",
                "frm_upd:200",
                "lights:20:false",
                "colls:20:false:true",
                "frm_on:100:false",
                "frm_upd:100",
                "lights:10:false",
                "colls:10:false:true",
            ]
        );
    }

    #[test]
    fn rva_0b54a0_traffic_car_game_init_reports_unsupported() {
        // C_traffic_car::GameInit GAME RVA 0x0b54a0 (VA 0x4b54a0): STUB.
        assert_eq!(TRAFFIC_CAR_GAME_INIT_ENTRY, 0x4b54a0);
        assert_eq!(
            traffic_car_game_init(),
            Err(UnwrittenGameEntry::Unsupported { entry: 0x4b54a0 })
        );
    }

    #[test]
    fn rva_0b8010_traffic_car_game_done_tears_down_pools_externals_and_mafia() {
        // C_traffic_car::GameDone GAME RVA 0x0b8010 (VA 0x4b8010).
        assert_eq!(TRAFFIC_CAR_GAME_DONE_ENTRY, 0x4b8010);
        struct MockDone {
            free_temp_ok_car: ActorId,
            log: Vec<String>,
        }
        impl TrafficCarGameDoneBackend for MockDone {
            fn deactivate_elem(&mut self, index: usize, game_done: bool) {
                self.log.push(format!("deact:{index}:{game_done}"));
            }
            fn delete_driver(&mut self, driver: u32) {
                self.log.push(format!("del_drv:{driver}"));
            }
            fn frm_act_buff_store_actor(&mut self, car: ActorId, store_flag: bool) {
                self.log.push(format!("store_act:{car}:{store_flag}"));
            }
            fn del_driver_man(&mut self, model: FrameId) {
                self.log.push(format!("del_drv_man:{model}"));
            }
            fn frame_unlink_and_release(&mut self, frame: FrameId) {
                self.log.push(format!("unlink_rel:{frame}"));
            }
            fn shvestky_free_temp_car(&mut self, car: ActorId) -> bool {
                self.log.push(format!("free_temp:{car}"));
                car == self.free_temp_ok_car
            }
            fn add_temporary_actor(&mut self, car: ActorId) {
                self.log.push(format!("add_temp:{car}"));
            }
            fn remove_temporary_actor(&mut self, car: ActorId) {
                self.log.push(format!("rem_temp:{car}"));
            }
            fn sledovacka_remove_car(&mut self, car: ActorId) {
                self.log.push(format!("sled_rem:{car}"));
            }
            fn actor_game_done(&mut self) {
                self.log.push("actor_game_done".into());
            }
        }

        let mut globals = TrafficCarGlobals {
            chlupac_count: 1,
            v_bridges: vec![TrafficCarBridgeEntry { bridge: 1, node: 2 }],
            v_elems_parking: vec![0, 1],
            v_elems: vec![
                TrafficCarElementRecord {
                    car: 10,
                    frame: Some(100),
                    ..Default::default()
                },
                TrafficCarElementRecord {
                    car: 99,
                    frame: Some(999),
                    ..Default::default()
                },
            ],
            v_elems_external: vec![
                TrafficCarElementRecord {
                    car: 300,
                    driver: Some(31),
                    driver_model: Some(32),
                    passenger_model: Some(33),
                    ..Default::default()
                },
                TrafficCarElementRecord {
                    car: 400,
                    driver: Some(41),
                    ..Default::default()
                },
            ],
            v_mafian: vec![
                TrafficCarMafianEntry {
                    car: 500,
                    human1: 501,
                    human2: None,
                },
                TrafficCarMafianEntry {
                    car: 600,
                    human1: 601,
                    human2: Some(602),
                },
            ],
            ..Default::default()
        };
        let mut state = traffic_car_ctor(&mut globals);
        state.num_elems = 2;
        state.elems = Some(vec![
            Some(TrafficCarActiveSlot {
                active: false,
                car: 10,
                frame: 100,
            }),
            Some(TrafficCarActiveSlot {
                active: true,
                car: 20,
                frame: 200,
            }),
        ]);
        state.num_names = 1;
        state.pool_sizes = Some(vec![1]);
        state.pools = Some(vec![Some(vec![TrafficCarElementRecord {
            car: 10,
            frame: Some(100),
            driver: Some(11),
            driver_model: Some(12),
            passenger_model: Some(13),
            ..Default::default()
        }])]);

        let mut backend = MockDone {
            free_temp_ok_car: 400,
            log: Vec::new(),
        };
        traffic_car_game_done(&mut state, &mut globals, &mut backend);

        assert!(globals.v_bridges.is_empty());
        assert!(globals.v_elems_parking.is_empty());
        assert_eq!(globals.v_elems.len(), 1);
        assert_eq!(globals.v_elems[0].car, 99);
        assert!(globals.v_elems_external.is_empty());
        assert!(globals.v_mafian.is_empty());
        assert_eq!(globals.chlupac_count, 0);
        assert_eq!(state.elems, None);
        assert_eq!(state.pools, None);
        assert_eq!(state.pool_sizes, None);
        assert_eq!(
            backend.log,
            vec![
                "deact:1:true",
                "del_drv:11",
                "store_act:10:true",
                "unlink_rel:12",
                "unlink_rel:13",
                "del_drv:41",
                "free_temp:400",
                "del_drv:31",
                "del_drv_man:32",
                "unlink_rel:32",
                "del_drv_man:33",
                "unlink_rel:33",
                "free_temp:300",
                "add_temp:300",
                "rem_temp:300",
                "sled_rem:600",
                "sled_rem:500",
                "actor_game_done",
            ]
        );
    }

    #[test]
    fn rva_4d510_traffic_generator_duplicate_from_copies_settings_and_models() {
        // C_traffic_generator::DuplicateFrom GAME RVA 0x4d510 (VA 0x44d510).
        assert_eq!(TRAFFIC_GENERATOR_DUPLICATE_FROM_ENTRY, 0x44d510);
        struct MockDup {
            duplicated: Vec<ActorId>,
        }
        impl TrafficGeneratorDuplicateBackend for MockDup {
            fn actor_duplicate_from(&mut self, source_actor: ActorId) {
                self.duplicated.push(source_actor);
            }
        }
        let src = TrafficGeneratorState {
            no_range: false,
            range: 250.0,
            max_dist: 120.0,
            activate_min: 35.0,
            activate_max: 85.0,
            unknown_94: 42.0,
            max_active: 25,
            models: vec![
                traffic_model_name_bytes("civil01.i3d"),
                traffic_model_name_bytes("polic01.i3d"),
            ],
            model_counts: vec![4, 2],
            ..Default::default()
        };
        let mut dst = TrafficGeneratorState {
            max_active: 10,
            models: vec![traffic_model_name_bytes("old.i3d")],
            model_counts: vec![9],
            ..Default::default()
        };
        let mut backend = MockDup {
            duplicated: Vec::new(),
        };
        traffic_generator_duplicate_from(&mut dst, &src, 7, &mut backend);
        assert_eq!(backend.duplicated, vec![7]);
        assert!(!dst.no_range);
        assert_eq!(dst.range, 250.0);
        assert_eq!(dst.max_dist, 120.0);
        assert_eq!(dst.activate_min, 35.0);
        assert_eq!(dst.activate_max, 85.0);
        assert_eq!(dst.unknown_94, 42.0);
        // Native DuplicateFrom does not copy max_active.
        assert_eq!(dst.max_active, 10);
        assert_eq!(dst.models, src.models);
        assert_eq!(dst.model_counts, vec![4, 2]);
    }

    #[test]
    fn rva_4d670_traffic_generator_save_data_writes_exact_v1_layout() {
        // C_traffic_generator::SaveData GAME RVA 0x4d670 (VA 0x44d670).
        assert_eq!(TRAFFIC_GENERATOR_SAVE_DATA_ENTRY, 0x44d670);
        let state = TrafficGeneratorState {
            no_range: false,
            range: 120.0,
            max_dist: 95.0,
            activate_min: 40.0,
            activate_max: 80.0,
            unknown_94: 55.0,
            max_active: 14,
            models: vec![
                traffic_model_name_bytes("civil01.i3d"),
                traffic_model_name_bytes("civil02.i3d"),
            ],
            model_counts: vec![6, 3],
            ..Default::default()
        };
        let mut bytes = Vec::new();
        assert!(traffic_generator_save_data(&state, &mut bytes));
        assert_eq!(bytes.len(), 33 + 2 * (TRAFFIC_MODEL_NAME_SIZE + 4));
        assert_eq!(read_i32_le(&bytes, 0), TRAFFIC_DATA_VERSION);
        assert_eq!(bytes[4], 0);
        assert_eq!(read_f32_le(&bytes, 5), 120.0);
        assert_eq!(read_f32_le(&bytes, 9), 95.0);
        assert_eq!(read_f32_le(&bytes, 13), 40.0);
        assert_eq!(read_f32_le(&bytes, 17), 80.0);
        assert_eq!(read_f32_le(&bytes, 21), 55.0);
        assert_eq!(read_i32_le(&bytes, 25), 14);
        assert_eq!(read_i32_le(&bytes, 29), 2);
        assert_eq!(&bytes[33..50], &traffic_model_name_bytes("civil01.i3d"));
        assert_eq!(&bytes[50..67], &traffic_model_name_bytes("civil02.i3d"));
        assert_eq!(read_i32_le(&bytes, 67), 6);
        assert_eq!(read_i32_le(&bytes, 71), 3);

        // Zero models writes 33-byte header with no count payload.
        let empty_state = TrafficGeneratorState::default();
        let mut empty_bytes = Vec::new();
        assert!(traffic_generator_save_data(&empty_state, &mut empty_bytes));
        assert_eq!(empty_bytes.len(), 33);

        // Mismatched models/counts fails cleanly without writing.
        let mut bad = state;
        bad.model_counts.pop();
        let mut bad_bytes = Vec::new();
        assert!(!traffic_generator_save_data(&bad, &mut bad_bytes));
        assert!(bad_bytes.is_empty());
    }

    #[test]
    fn rva_4de00_traffic_generator_save_game_get_size_checks_bounds_and_overflow() {
        // C_traffic_generator::SaveGameGetSize GAME RVA 0x4de00 (VA 0x44de00).
        assert_eq!(TRAFFIC_GENERATOR_SAVE_GAME_GET_SIZE_ENTRY, 0x44de00);
        let mut state = TrafficGeneratorState {
            num_active: 0,
            ..Default::default()
        };
        assert_eq!(traffic_generator_save_game_get_size(&state, 0), Some(10));
        state.num_active = 3;
        assert_eq!(
            traffic_generator_save_game_get_size(&state, 16),
            Some(16 + 10 + 3 * 188)
        );
        // Negative inputs and overflow are rejected cleanly.
        assert_eq!(traffic_generator_save_game_get_size(&state, -1), None);
        state.num_active = -1;
        assert_eq!(traffic_generator_save_game_get_size(&state, 0), None);
        state.num_active = i32::MAX;
        assert_eq!(traffic_generator_save_game_get_size(&state, 0), None);
    }

    #[test]
    fn rva_4de20_and_4e120_traffic_generator_save_game_round_trip_and_guards() {
        // C_traffic_generator::SaveGameSave (0x4de20) & SaveGameLoad (0x4e120).
        assert_eq!(TRAFFIC_GENERATOR_SAVE_GAME_SAVE_ENTRY, 0x44de20);
        assert_eq!(TRAFFIC_GENERATOR_SAVE_GAME_LOAD_ENTRY, 0x44e120);

        struct MockSaveBackend {
            base_ok: bool,
        }
        impl TrafficGeneratorSaveGameSaveBackend for MockSaveBackend {
            fn actor_save_game_save(&mut self, out: &mut Vec<u8>) -> bool {
                if !self.base_ok {
                    return false;
                }
                out.extend_from_slice(&0x1122_3344u32.to_le_bytes());
                true
            }
            fn car_get_number(&self, car: ActorId) -> i32 {
                (car as i32) + 1000
            }
        }

        struct MockLoadBackend {
            base_ok: bool,
            deactivated: Vec<usize>,
            activated: Vec<usize>,
            alphas: Vec<(usize, FrameId, f32)>,
        }
        impl TrafficGeneratorSaveGameLoadBackend for MockLoadBackend {
            fn elem_deactivate(&mut self, index: usize, _elem: &mut TrafficElementRecord) {
                self.deactivated.push(index);
            }
            fn actor_save_game_load(&mut self, buf: &[u8], cursor: &mut usize) -> bool {
                if !self.base_ok || *cursor + 4 > buf.len() {
                    return false;
                }
                let magic = read_u32_le(buf, *cursor);
                *cursor += 4;
                magic == 0x1122_3344
            }
            fn frame_set_pos(&mut self, _frame: FrameId, _pos: [f32; 3]) {}
            fn frame_set_dir(&mut self, _frame: FrameId, _dir: [f32; 3], _roll: f32) {}
            fn frame_update(&mut self, _frame: FrameId) {}
            fn elem_activate_free(
                &mut self,
                index: usize,
                _elem: &mut TrafficElementRecord,
                _both_nets: bool,
                _look_ahead: bool,
            ) {
                self.activated.push(index);
            }
            fn get_actor_from_guid(&self, guid: i32) -> Option<(ActorId, u32)> {
                if guid == 1042 {
                    Some((42, ACTOR_TYPE_CAR))
                } else if guid == 1099 {
                    // Non-car actor GUID must be filtered out to None.
                    Some((99, ACTOR_TYPE_PUMPER))
                } else {
                    None
                }
            }
            fn elem_set_alpha(&mut self, index: usize, frame: FrameId, alpha: f32) {
                self.alphas.push((index, frame, alpha));
            }
        }

        let elem0 = TrafficElementRecord {
            active: false,
            frame: Some(10),
            ..Default::default()
        };
        let elem1 = TrafficElementRecord {
            dead: true,
            active: true,
            pos: [1.5, 2.5, 3.5],
            dir: [0.0, 0.0, -1.0],
            velocity: [0.5, 0.0, -0.5],
            anim_pos: [1.0, 2.0, 3.0],
            frame: Some(20),
            visible: true,
            dist: 64.0,
            keep_alive: 2,
            node: 17,
            target: [9.0, 2.5, 8.0],
            node_width: 3.25,
            prev_node: 16,
            way: [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0], [7.0, 8.0, 9.0]],
            way_dir: [0.0, 1.0, 0.0],
            num_way: 2,
            alpha: 0.4,
            alpha_dir: -1,
            energy: 37.5,
            anim: TRAFFIC_ANIM_RUN1,
            anim_after: TRAFFIC_ANIM_WALK1,
            anim_once: true,
            anim_after_once: false,
            anim_time: 750,
            ground_timer: 120,
            wait_time: 330,
            line_walk: true,
            unknown_198: 0x55aa,
            running: true,
            turning: true,
            fleeing: true,
            panic_time: 19500,
            mega_panic: 2,
            made_human: true,
            car: Some(42),
            ..Default::default()
        };
        let elem2 = TrafficElementRecord {
            active: true,
            frame: Some(30),
            car: Some(99),
            energy: 50.0,
            anim: TRAFFIC_ANIM_WALK1,
            ..Default::default()
        };
        let state = TrafficGeneratorState {
            active: true,
            num_active: 2,
            num_elements: 3,
            spawn_timer: 77,
            elements: vec![elem0.clone(), elem1.clone(), elem2.clone()],
            ..Default::default()
        };

        let expected_size = traffic_generator_save_game_get_size(&state, 4).unwrap() as usize;
        let mut buf = Vec::new();
        let mut save_backend = MockSaveBackend { base_ok: true };
        assert!(traffic_generator_save_game_save(
            &state,
            &mut buf,
            &mut save_backend
        ));
        assert_eq!(buf.len(), expected_size);

        // Load into a fresh generator with one previously active slot.
        let mut loaded = TrafficGeneratorState {
            active: false,
            num_active: 1,
            num_elements: 3,
            spawn_timer: 0,
            elements: vec![
                TrafficElementRecord {
                    active: true,
                    frame: Some(10),
                    ..Default::default()
                },
                TrafficElementRecord {
                    active: false,
                    frame: Some(20),
                    ..Default::default()
                },
                TrafficElementRecord {
                    active: false,
                    frame: Some(30),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let mut load_backend = MockLoadBackend {
            base_ok: true,
            deactivated: Vec::new(),
            activated: Vec::new(),
            alphas: Vec::new(),
        };
        let mut cursor = 0usize;
        assert!(traffic_generator_save_game_load(
            &mut loaded,
            &buf,
            &mut cursor,
            &mut load_backend
        ));
        assert_eq!(cursor, buf.len());
        assert_eq!(load_backend.deactivated, vec![0]);
        assert_eq!(load_backend.activated, vec![1, 2]);
        assert_eq!(load_backend.alphas, vec![(1, 20, 1.0), (2, 30, 1.0)]);
        assert!(loaded.active);
        assert_eq!(loaded.num_active, 2);
        assert_eq!(loaded.spawn_timer, 77);
        assert!(!loaded.elements[0].active);
        let r1 = &loaded.elements[1];
        assert!(r1.active);
        assert_eq!(r1.dead, elem1.dead);
        assert_eq!(r1.pos, elem1.pos);
        assert_eq!(r1.dir, elem1.dir);
        assert_eq!(r1.velocity, elem1.velocity);
        assert_eq!(r1.anim_pos, elem1.anim_pos);
        assert_eq!(r1.visible, elem1.visible);
        assert_eq!(r1.dist, elem1.dist);
        assert_eq!(r1.keep_alive, elem1.keep_alive);
        assert_eq!(r1.node, elem1.node);
        assert_eq!(r1.target, elem1.target);
        assert_eq!(r1.node_width, elem1.node_width);
        assert_eq!(r1.prev_node, elem1.prev_node);
        assert_eq!(r1.way, elem1.way);
        assert_eq!(r1.way_dir, elem1.way_dir);
        assert_eq!(r1.num_way, elem1.num_way);
        assert_eq!(r1.alpha, 1.0);
        assert_eq!(r1.alpha_dir, elem1.alpha_dir);
        assert_eq!(r1.energy, elem1.energy);
        assert_eq!(r1.anim, 0);
        assert_eq!(r1.anim_next, TRAFFIC_ANIM_RUN1);
        assert_eq!(r1.anim_after, elem1.anim_after);
        assert_eq!(r1.anim_once, elem1.anim_once);
        assert_eq!(r1.anim_after_once, elem1.anim_after_once);
        assert_eq!(r1.anim_time, elem1.anim_time);
        assert_eq!(r1.ground_timer, elem1.ground_timer);
        assert_eq!(r1.wait_time, elem1.wait_time);
        assert_eq!(r1.line_walk, elem1.line_walk);
        assert_eq!(r1.unknown_198, elem1.unknown_198);
        assert_eq!(r1.running, elem1.running);
        assert_eq!(r1.turning, elem1.turning);
        assert_eq!(r1.fleeing, elem1.fleeing);
        assert_eq!(r1.panic_time, elem1.panic_time);
        assert_eq!(r1.mega_panic, elem1.mega_panic);
        assert_eq!(r1.made_human, elem1.made_human);
        assert_eq!(r1.web_flags, TRAFFIC_WEBF_PEDESTRIAN);
        assert_eq!(r1.car, Some(42));
        // Element 2's non-car GUID 1099 was filtered out to None.
        assert_eq!(loaded.elements[2].car, None);

        // Guard tests: bad version, truncated buffer, overflow count, out-of-bounds index.
        let mut bad_ver = buf.clone();
        bad_ver[4] = 99;
        let mut cur = 0;
        assert!(!traffic_generator_save_game_load(
            &mut loaded,
            &bad_ver,
            &mut cur,
            &mut load_backend
        ));
        assert_eq!(cur, 4);

        let mut cur = 0;
        assert!(!traffic_generator_save_game_load(
            &mut loaded,
            &buf[..buf.len() - 1],
            &mut cur,
            &mut load_backend
        ));

        let mut huge_count = buf.clone();
        huge_count[6..10].copy_from_slice(&i32::MAX.to_le_bytes());
        let mut cur = 0;
        assert!(!traffic_generator_save_game_load(
            &mut loaded,
            &huge_count,
            &mut cur,
            &mut load_backend
        ));

        let mut oob_idx = buf.clone();
        oob_idx[14..16].copy_from_slice(&999u16.to_le_bytes());
        let mut cur = 0;
        assert!(!traffic_generator_save_game_load(
            &mut loaded,
            &oob_idx,
            &mut cur,
            &mut load_backend
        ));

        // Save guard: mismatched num_active leaves output untouched.
        let mut mismatched = state.clone();
        mismatched.num_active = 1;
        let mut scratch = vec![0xaa];
        assert!(!traffic_generator_save_game_save(
            &mismatched,
            &mut scratch,
            &mut save_backend
        ));
        assert_eq!(scratch, vec![0xaa]);
    }

    #[test]
    fn rva_4e7f0_traffic_generator_game_done_destroys_models_and_restores_max_active() {
        // C_traffic_generator::GameDone GAME RVA 0x4e7f0 (VA 0x44e7f0).
        assert_eq!(TRAFFIC_GENERATOR_GAME_DONE_ENTRY, 0x44e7f0);
        struct MockGenDone {
            log: Vec<String>,
        }
        impl TrafficGeneratorGameDoneBackend for MockGenDone {
            fn elem_destroy_model(&mut self, index: usize, _elem: &mut TrafficElementRecord) {
                self.log.push(format!("destroy:{index}"));
            }
            fn actor_game_done(&mut self) {
                self.log.push("actor_game_done".into());
            }
        }
        let mut state = TrafficGeneratorState {
            num_elements: 3,
            num_active: 2,
            max_active: 4,
            max_active_orig: 12,
            elements: vec![
                TrafficElementRecord::default(),
                TrafficElementRecord::default(),
                TrafficElementRecord::default(),
            ],
            ..Default::default()
        };
        let mut backend = MockGenDone { log: Vec::new() };
        traffic_generator_game_done(&mut state, &mut backend);
        assert_eq!(
            backend.log,
            vec!["destroy:0", "destroy:1", "destroy:2", "actor_game_done"]
        );
        assert!(state.elements.is_empty());
        assert_eq!(state.num_elements, 0);
        assert_eq!(state.num_active, 0);
        assert_eq!(state.max_active, 12);
    }

    #[test]
    fn rva_4edb0_traffic_generator_ai_runs_first_frame_and_round_robin_spawns() {
        // C_traffic_generator::AI GAME RVA 0x4edb0 (VA 0x44edb0).
        assert_eq!(TRAFFIC_GENERATOR_AI_ENTRY, 0x44edb0);
        struct MockAi {
            allow: Vec<bool>,
            activated: Vec<(usize, bool)>,
            states: Vec<i32>,
        }
        impl TrafficGeneratorAiBackend for MockAi {
            fn elem_activate(
                &mut self,
                index: usize,
                _elem: &mut TrafficElementRecord,
                forced: bool,
                _activate_min: f32,
                _activate_max: f32,
            ) -> bool {
                self.activated.push((index, forced));
                self.allow.get(index).copied().unwrap_or(true)
            }
            fn set_act_state(&mut self, state: i32) {
                self.states.push(state);
            }
        }

        let mut state = TrafficGeneratorState {
            active: true,
            num_active: 0,
            num_elements: 4,
            max_active: 3,
            police_last: 1,
            next_try: 2,
            elements: vec![
                TrafficElementRecord {
                    frame: Some(1),
                    model_type: [0, 0, TRAFFIC_KIND_POLICE_B],
                    ..Default::default()
                },
                TrafficElementRecord {
                    frame: Some(2),
                    made_human: true,
                    ..Default::default()
                },
                TrafficElementRecord {
                    frame: Some(3),
                    model_type: [0, 0, TRAFFIC_KIND_POLICE_D],
                    ..Default::default()
                },
                TrafficElementRecord {
                    frame: Some(4),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let mut globals = TrafficGeneratorGlobals {
            all_visible: false,
            first_frame: true,
            t_scream: 100,
        };
        let mut backend = MockAi {
            allow: vec![true, true, true, true],
            activated: Vec::new(),
            states: Vec::new(),
        };

        // Hidden: immediate no-op (even t_scream untouched).
        traffic_generator_ai(&mut state, &mut globals, 50, &mut backend);
        assert!(globals.first_frame);
        assert_eq!(globals.t_scream, 100);
        assert!(backend.activated.is_empty());

        // Visible first_frame: activates index 0 (police <= police_last=1) and 3 (civil);
        // skips index 1 (made_human) and index 2 (police > police_last=1).
        globals.all_visible = true;
        traffic_generator_ai(&mut state, &mut globals, 40, &mut backend);
        assert!(!globals.first_frame);
        assert_eq!(backend.activated, vec![(0, true), (3, true)]);
        assert_eq!(state.num_active, 2);
        assert_eq!(globals.t_scream, 60);

        // Steady-state: below 113 ms only accumulates spawn_timer.
        backend.activated.clear();
        state.elements[3].active = false;
        state.num_active = 1;
        traffic_generator_ai(&mut state, &mut globals, 100, &mut backend);
        assert_eq!(state.spawn_timer, 100);
        assert!(backend.activated.is_empty());

        // Reaching >= 113 ms resets spawn_timer and scans round-robin from next_try=2 -> activates 3.
        traffic_generator_ai(&mut state, &mut globals, 13, &mut backend);
        assert_eq!(state.spawn_timer, 0);
        assert_eq!(backend.activated, vec![(3, false)]);
        assert_eq!(state.next_try, 3);
        assert_eq!(state.num_active, 2);

        // Inactive with zero active elements switches actor state to ACTSTATE_INACTIVE.
        state.active = false;
        state.num_active = 0;
        traffic_generator_ai(&mut state, &mut globals, 16, &mut backend);
        assert_eq!(state.act_state, ACTOR_STATE_INACTIVE);
        assert_eq!(backend.states, vec![ACTOR_STATE_INACTIVE]);
    }

    #[test]
    fn rva_4c690_don_ocas_game_init_sets_not_saved_after_base_init() {
        // C_don_ocas::GameInit GAME RVA 0x4c690 (VA 0x44c690).
        assert_eq!(DON_OCAS_GAME_INIT_ENTRY, 0x44c690);
        struct MockInit {
            calls: usize,
        }
        impl DonOcasGameInitBackend for MockInit {
            fn actor_game_init(&mut self) {
                self.calls += 1;
            }
        }
        let mut state = DonOcasState::default();
        assert_eq!(state.actor_type, ACTOR_TYPE_DON_OCAS);
        assert!(!state.not_saved);
        let mut backend = MockInit { calls: 0 };
        don_ocas_game_init(&mut state, &mut backend);
        assert_eq!(backend.calls, 1);
        assert!(state.game_init_called);
        assert!(state.not_saved);
    }

    #[test]
    fn rva_4c6a0_don_ocas_is_possible_coll_sweeps_pedestrian_spheres() {
        // C_don_ocas::IsPossibleColl GAME RVA 0x4c6a0 (VA 0x44c6a0).
        assert_eq!(DON_OCAS_IS_POSSIBLE_COLL_ENTRY, 0x44c6a0);
        // Pedestrian at (10, 0, 0) standing still (default track=-1, dir=(0,0,1) -> d=(0,0,0.1)),
        // mover at (0, 0.7, 0) moving along +x at speed 10.
        let elements = [
            // Skipped: dead
            TrafficElementRecord {
                active: true,
                dead: true,
                frame: Some(1),
                pos: [0.0, 0.0, 0.0],
                ..Default::default()
            },
            // Skipped: hit_wait
            TrafficElementRecord {
                active: true,
                hit_wait: true,
                frame: Some(2),
                pos: [0.0, 0.0, 0.0],
                ..Default::default()
            },
            // Active walker at (10, 0, 0) walking toward mover (-x) at speed 7.
            TrafficElementRecord {
                active: true,
                frame: Some(3),
                pos: [10.0, 0.0, 0.0],
                dir: [-1.0, 0.0, 0.0],
                anim: TRAFFIC_ANIM_WALK1,
                ..Default::default()
            },
        ];
        // Combined radius r = 0.8 + 1.2 = 2.0. Relative velocity b = (-7 - 10, 0, 0) = (-17, 0, 0).
        // Contact when distance along x drops from 10 to 2 => t = 8 / 17.
        let mut dist = -1.0f32;
        let hit =
            don_ocas_is_possible_coll(&elements, [0.0, 0.7, 0.0], [10.0, 0.0, 0.0], 0.8, &mut dist);
        assert!(hit);
        assert!((dist - (8.0 / 17.0)).abs() < 1e-5, "dist={dist}");

        // Already overlapping sphere returns t = 0.0 when dist < 0.0.
        let overlap = [TrafficElementRecord {
            active: true,
            frame: Some(4),
            pos: [0.5, 0.0, 0.0],
            anim: TRAFFIC_ANIM_RUN1,
            dir: [1.0, 0.0, 0.0],
            ..Default::default()
        }];
        let mut overlap_dist = -1.0f32;
        assert!(don_ocas_is_possible_coll(
            &overlap,
            [0.0, 0.7, 0.0],
            [1.0, 0.0, 0.0],
            0.5,
            &mut overlap_dist,
        ));
        assert_eq!(overlap_dist, 0.0);

        // Moving away misses (negative t).
        let mut miss_dist = -1.0f32;
        assert!(!don_ocas_is_possible_coll(
            &elements,
            [0.0, 0.7, 0.0],
            [-30.0, 0.0, 0.0],
            0.8,
            &mut miss_dist,
        ));
        assert_eq!(miss_dist, -1.0);
    }

    #[test]
    fn rva_4ca50_don_ocas_collision_handles_hit_sound_police_and_far_deactivate() {
        // C_don_ocas::Collision GAME RVA 0x4ca50 (VA 0x44ca50).
        assert_eq!(DON_OCAS_COLLISION_ENTRY, 0x44ca50);
        struct MockColl {
            police_active: bool,
            sound_frame: Option<FrameId>,
            kill_on_hit: bool,
            log: Vec<String>,
        }
        impl DonOcasCollisionBackend for MockColl {
            fn end_mavani_na_taxi(&mut self, index: usize, _elem: &mut TrafficElementRecord) {
                self.log.push(format!("end_wave:{index}"));
            }
            fn police_assault_officer(&mut self, offender: Option<ActorId>) {
                self.log.push(format!("assault:{offender:?}"));
            }
            fn elem_hit(
                &mut self,
                index: usize,
                elem: &mut TrafficElementRecord,
                hit_type: i32,
                _hit_dir: [f32; 3],
                part: u32,
                attacker: Option<ActorId>,
                damage: f32,
            ) {
                if self.kill_on_hit {
                    elem.energy = 0.0;
                }
                self.log.push(format!(
                    "hit:{index}:{hit_type}:{part}:{attacker:?}:{damage:.1}"
                ));
            }
            fn create_sound_frame(&mut self) -> Option<FrameId> {
                self.sound_frame
            }
            fn play_run_over_sound(&mut self, sound: FrameId, pos: [f32; 3], sound_id: u32) {
                self.log.push(format!(
                    "sound:{sound}:{sound_id:#x}:{:.1},{:.1},{:.1}",
                    pos[0], pos[1], pos[2]
                ));
            }
            fn police_is_active(&self) -> bool {
                self.police_active
            }
            fn police_next_na_sracky_soudruh(&mut self, offender: Option<ActorId>) {
                self.log.push(format!("homicide:{offender:?}"));
            }
            fn elem_deactivate(&mut self, index: usize, elem: &mut TrafficElementRecord) {
                elem.active = false;
                self.log.push(format!("deactivate:{index}"));
            }
        }

        let mut elements = vec![
            TrafficElementRecord {
                active: true,
                frame: Some(50),
                visible: true,
                waving: true,
                pos: [3.0, 1.0, 4.0],
                energy: 50.0,
                model_type: [0, 0, TRAFFIC_KIND_POLICE_B],
                ..Default::default()
            },
            TrafficElementRecord {
                active: true,
                frame: Some(60),
                visible: false,
                frame_world_pos: [100.0, 0.0, 0.0],
                ..Default::default()
            },
        ];

        // Missing frame returns false.
        let mut backend = MockColl {
            police_active: true,
            sound_frame: Some(77),
            kill_on_hit: true,
            log: Vec::new(),
        };
        assert!(!don_ocas_collision(
            &mut elements,
            None,
            [10.0, 0.0, 0.0],
            999,
            [0.0; 3],
            &mut backend,
        ));
        assert!(backend.log.is_empty());

        // Visible police pedestrian hit by a car at speed 10 (sq=100 > 25, damage=42.0).
        let car_collider = DonOcasCollider {
            actor: 5,
            actor_type: ACTOR_TYPE_CAR,
            car_driver_owner: Some(1),
        };
        assert!(don_ocas_collision(
            &mut elements,
            Some(car_collider),
            [10.0, 0.0, 0.0],
            50,
            [0.0; 3],
            &mut backend,
        ));
        assert!(!elements[0].waving);
        assert_eq!(
            backend.log,
            vec![
                "end_wave:0",
                "assault:Some(1)",
                "hit:0:5:5:Some(5):42.0",
                "sound:77:0xb8:3.0,2.0,4.0",
                "homicide:Some(1)",
            ]
        );

        // Invisible pedestrian >= 20m from camera deactivates instead of taking a hit.
        backend.log.clear();
        assert!(don_ocas_collision(
            &mut elements,
            None,
            [10.0, 0.0, 0.0],
            60,
            [0.0; 3],
            &mut backend,
        ));
        assert!(!elements[1].active);
        assert_eq!(backend.log, vec!["end_wave:1", "deactivate:1"]);
    }

    #[test]
    fn score_on_working_name_tracks_hud_switch() {
        // C_game::score_on flag (game.h:522); no outline getter.
        let mut state = ScoreState {
            score: 7,
            score_on: false,
        };
        assert!(!state.is_score_on());
        struct BonusLog {
            counts: Vec<i32>,
        }
        impl HudBonusBackend for BonusLog {
            fn bonus_set_count(&mut self, count: i32) {
                self.counts.push(count);
            }
        }
        let mut hud = BonusLog { counts: Vec::new() };
        score_set_on(&mut state, true, &mut hud);
        assert!(state.is_score_on());
        assert_eq!(hud.counts, vec![7]);
        score_set_on(&mut state, false, &mut hud);
        assert!(!state.is_score_on());
        assert_eq!(hud.counts, vec![7, 0x7fffffff]);
    }

    #[test]
    fn game_failed_working_name_tracks_failure_latch() {
        // C_game::game_failed flag (game.h:404); no outline accessor.
        let mut state = GameInlineState::default();
        assert!(!state.is_game_failed());
        state.set_game_failed(true);
        assert!(state.is_game_failed());
        state.set_game_failed(false);
        assert!(!state.is_game_failed());
    }

    #[test]
    fn inventory_stack_push_and_pop_rva_1b1e10_1b20b0_round_trip_and_clear_on_first_push() {
        assert_eq!(INVENTORY_STACK_PUSH_ENTRY, 0x5b1e10);
        assert_eq!(INVENTORY_STACK_POP_ENTRY, 0x5b20b0);
        #[derive(Default)]
        struct FakeInvBackend {
            invs: std::collections::BTreeMap<ActorId, InventorySnapshot>,
            player: Option<ActorId>,
            in_car: bool,
            car_calls: Vec<(ActorId, bool)>,
        }
        impl InventoryStackBackend<InventorySnapshot> for FakeInvBackend {
            fn clone_inventory(&self, human: ActorId) -> InventorySnapshot {
                self.invs
                    .get(&human)
                    .cloned()
                    .unwrap_or(InventorySnapshot { marker: 0 })
            }
            fn set_inventory(&mut self, human: ActorId, inventory: InventorySnapshot) {
                self.invs.insert(human, inventory);
            }
            fn get_player(&self) -> Option<ActorId> {
                self.player
            }
            fn is_human_in_car_seat(&self, _human: ActorId) -> bool {
                self.in_car
            }
            fn set_inventory_in_car(&mut self, human: ActorId, in_car: bool) {
                self.car_calls.push((human, in_car));
            }
        }
        let mut stacks = InterMissionStacks {
            stacks_clear: true,
            inventory_stack: vec![InventorySnapshot { marker: 999 }],
            float_stack: vec![1.0],
            character_stack: vec![2.0],
        };
        let mut backend = FakeInvBackend {
            player: Some(7),
            in_car: true,
            ..FakeInvBackend::default()
        };
        backend.invs.insert(7, InventorySnapshot { marker: 42 });
        assert!(!inventory_stack_push(&mut stacks, None, &backend));
        assert!(stacks.stacks_clear); // None did not trigger clear
        assert!(inventory_stack_push(&mut stacks, Some(7), &backend));
        assert!(!stacks.stacks_clear);
        assert!(stacks.float_stack.is_empty());
        assert!(stacks.character_stack.is_empty());
        assert_eq!(
            stacks.inventory_stack,
            vec![InventorySnapshot { marker: 42 }]
        );

        backend.invs.insert(7, InventorySnapshot { marker: 0 });
        assert!(inventory_stack_pop(&mut stacks, Some(7), &mut backend));
        assert_eq!(
            backend.invs.get(&7),
            Some(&InventorySnapshot { marker: 42 })
        );
        assert_eq!(backend.car_calls, vec![(7, true)]);
        assert!(!inventory_stack_pop(&mut stacks, Some(7), &mut backend));
    }

    #[test]
    fn float_stack_push_and_pop_rva_1b2350_1b2530_lifo_and_empty_noop() {
        assert_eq!(FLOAT_STACK_PUSH_ENTRY, 0x5b2350);
        assert_eq!(FLOAT_STACK_POP_ENTRY, 0x5b2530);
        let mut stacks: InterMissionStacks = InterMissionStacks {
            stacks_clear: true,
            float_stack: vec![99.0],
            ..InterMissionStacks::default()
        };
        float_stack_push(&mut stacks, 1.5);
        float_stack_push(&mut stacks, 2.5);
        assert!(!stacks.stacks_clear);
        let mut value = -1.0f32;
        assert!(float_stack_pop(&mut stacks, &mut value));
        assert_eq!(value, 2.5);
        assert!(float_stack_pop(&mut stacks, &mut value));
        assert_eq!(value, 1.5);
        assert!(!float_stack_pop(&mut stacks, &mut value));
        assert_eq!(value, 1.5);
    }

    #[test]
    fn character_stack_push_and_pop_rva_1b25c0_1b2740_restores_energies_and_updates_hud() {
        assert_eq!(CHARACTER_STACK_PUSH_ENTRY, 0x5b25c0);
        assert_eq!(CHARACTER_STACK_POP_ENTRY, 0x5b2740);
        struct FakeCharBackend {
            props: [f32; NUM_HUMAN_PROPERTIES],
            max_energy: f32,
            dead: bool,
            forced_deaths: Vec<ActorId>,
            player_lives: Vec<u32>,
            wingman_lives: Vec<(i32, i32)>,
        }
        impl CharacterStackBackend for FakeCharBackend {
            fn get_property(&self, _human: ActorId, property: usize) -> f32 {
                self.props[property]
            }
            fn set_property(&mut self, _human: ActorId, property: usize, value: f32) {
                self.props[property] = value;
            }
            fn get_max_property(&self, _human: ActorId, _property: usize) -> f32 {
                self.max_energy
            }
            fn is_dead(&self, _human: ActorId) -> bool {
                self.dead
            }
            fn intern_force_death(&mut self, human: ActorId) {
                self.dead = true;
                self.forced_deaths.push(human);
            }
            fn get_player(&self) -> Option<ActorId> {
                Some(7)
            }
            fn get_wingman(&self, _human: ActorId) -> i32 {
                1
            }
            fn player_set_lives(&mut self, lives: u32) {
                self.player_lives.push(lives);
            }
            fn player_set_wingman_lives(&mut self, wingman: i32, lives: i32) {
                self.wingman_lives.push((wingman, lives));
            }
        }
        let mut backend = FakeCharBackend {
            props: [
                10.0, 50.0, 20.0, 30.0, 40.0, 60.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0,
                11.0,
            ],
            max_energy: 100.0,
            dead: false,
            forced_deaths: Vec::new(),
            player_lives: Vec::new(),
            wingman_lives: Vec::new(),
        };
        let mut stacks: InterMissionStacks = InterMissionStacks::default();
        assert!(character_stack_push(&mut stacks, Some(7), &backend));
        assert_eq!(stacks.character_stack.len(), 16);

        // Mutate every property; pop must restore ONLY the 5 energy properties.
        backend.props = [999.0; NUM_HUMAN_PROPERTIES];
        assert!(character_stack_pop(&mut stacks, Some(7), &mut backend));
        assert!(stacks.character_stack.is_empty());
        assert_eq!(backend.props[HUMAN_PROPERTY_ENERGY], 50.0);
        assert_eq!(backend.props[HUMAN_PROPERTY_ENERGY_HAND_L], 20.0);
        assert_eq!(backend.props[HUMAN_PROPERTY_ENERGY_HAND_R], 30.0);
        assert_eq!(backend.props[HUMAN_PROPERTY_ENERGY_LEG_L], 40.0);
        assert_eq!(backend.props[HUMAN_PROPERTY_ENERGY_LEG_R], 60.0);
        assert_eq!(backend.props[HUMAN_PROPERTY_STRENGTH], 999.0);
        assert_eq!(backend.player_lives, vec![50]);
        assert_eq!(backend.wingman_lives, vec![(1, 50)]);
        assert!(backend.forced_deaths.is_empty());

        // Energy < 0.01 triggers _intern_ForceDeath.
        backend.props[HUMAN_PROPERTY_ENERGY] = 0.005;
        assert!(character_stack_push(&mut stacks, Some(7), &backend));
        assert!(character_stack_pop(&mut stacks, Some(7), &mut backend));
        assert_eq!(backend.forced_deaths, vec![7]);
    }

    #[test]
    fn lightness_tick_rva_1b57e0_measures_and_interpolates_towards_target() {
        assert_eq!(LIGHTNESS_TICK_ENTRY, 0x5b57e0);
        #[derive(Default)]
        struct FakeLight {
            on_events: Vec<(FrameId, bool)>,
            measured_pos: Option<[f32; 3]>,
            measured_sector: Option<FrameId>,
            set_frame: Vec<(FrameId, f32)>,
            set_subtree: Vec<(FrameId, f32)>,
        }
        impl LightnessTickBackend for FakeLight {
            fn camera_world_pos(&self) -> [f32; 3] {
                [0.0, 0.0, 0.0]
            }
            fn frame_world_pos(&self, frame: FrameId) -> [f32; 3] {
                match frame {
                    10 => [5.0, 0.0, 0.0],
                    20 => [10.0, 1.0, 0.0],
                    _ => [0.0; 3],
                }
            }
            fn actor_frame(&self, _actor: ActorId) -> Option<FrameId> {
                Some(20)
            }
            fn actor_is_rendered(&self, _actor: ActorId) -> bool {
                true
            }
            fn actor_act_state(&self, _actor: ActorId) -> i32 {
                ACTOR_STATE_ACTIVE
            }
            fn frame_is_sector(&self, frame: FrameId) -> bool {
                frame == 99
            }
            fn frame_parent(&self, frame: FrameId) -> Option<FrameId> {
                if frame == 20 {
                    Some(99)
                } else {
                    None
                }
            }
            fn frame_is_on(&self, _frame: FrameId) -> bool {
                true
            }
            fn frame_set_on(&mut self, frame: FrameId, on: bool) {
                self.on_events.push((frame, on));
            }
            fn scene_get_lightness(
                &mut self,
                pos: [f32; 3],
                sector: Option<FrameId>,
                flags: u32,
                _exclude_frame: FrameId,
            ) -> f32 {
                assert_eq!(flags, I3D_LIGHTNESS_TESTCOL);
                self.measured_pos = Some(pos);
                self.measured_sector = sector;
                0.2
            }
            fn set_frame_lightness(&mut self, frame: FrameId, lightness: f32) {
                self.set_frame.push((frame, lightness));
            }
            fn set_subtree_lightness(&mut self, frame: FrameId, lightness: f32) {
                self.set_subtree.push((frame, lightness));
            }
        }
        let mut entries = vec![
            LightnessTickItem {
                actor: Some(1),
                frame: 10,
                flags: 0,
                pos: [0.0, 2.0, 0.0],
                lightness: 1.0,
                target: 1.0,
                time: 0,
            },
            LightnessTickItem {
                actor: Some(2),
                frame: 11,
                flags: LIGHTNESSF_SUBTREE,
                pos: [0.0; 3],
                lightness: 0.5,
                target: 1.0,
                time: 0,
            },
        ];
        let mut next = 0usize;
        let mut backend = FakeLight::default();
        lightness_tick(&mut entries, &mut next, 300, 100, &mut backend);
        assert_eq!(next, 1);
        assert_eq!(backend.measured_pos, Some([10.0, 3.0, 0.0]));
        assert_eq!(backend.measured_sector, Some(99));
        assert_eq!(backend.on_events, vec![(20, false), (20, true)]);
        // Step = 100 * 0.004 = 0.4: entry 0 moves 1.0 -> 0.6; entry 1 moves 0.5 -> 0.9.
        assert!((entries[0].lightness - 0.6).abs() < 1e-5);
        assert!((entries[1].lightness - 0.9).abs() < 1e-5);
        assert_eq!(backend.set_frame.len(), 1);
        assert_eq!(backend.set_subtree.len(), 1);
    }

    #[test]
    fn add_frame_placement_rva_1b0300_records_once_and_skips_actor_frames() {
        assert_eq!(ADD_FRAME_PLACEMENT_ENTRY, 0x5b0300);
        struct FakePlacement;
        impl FramePlacementBackend for FakePlacement {
            fn frame_has_actor(&self, frame: FrameId) -> bool {
                frame == 50
            }
            fn get_parent(&self, _frame: FrameId) -> Option<FrameId> {
                Some(1)
            }
            fn get_pos(&self, _frame: FrameId) -> [f32; 3] {
                [1.0, 2.0, 3.0]
            }
            fn get_rot(&self, _frame: FrameId) -> [f32; 4] {
                [1.0, 0.0, 0.0, 0.0]
            }
            fn get_scale(&self, _frame: FrameId) -> [f32; 3] {
                [2.0, 2.0, 2.0]
            }
            fn is_on(&self, _frame: FrameId) -> bool {
                true
            }
        }
        let mut list = Vec::new();
        assert!(!add_frame_placement(&mut list, None, &FakePlacement));
        assert!(!add_frame_placement(&mut list, Some(50), &FakePlacement));
        assert!(add_frame_placement(&mut list, Some(9), &FakePlacement));
        assert!(!add_frame_placement(&mut list, Some(9), &FakePlacement));
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].frame, 9);
        assert_eq!(list[0].parent, Some(1));
        assert_eq!(list[0].pos, [1.0, 2.0, 3.0]);
    }

    #[test]
    fn death_actor_add_and_process_rva_1b4560_1b4720_dedupe_and_force_death() {
        assert_eq!(DEATH_ACTOR_ADD_ENTRY, 0x5b4560);
        assert_eq!(DEATH_ACTOR_PROCESS_ENTRY, 0x5b4720);
        #[derive(Default)]
        struct KillLog(Vec<ActorId>);
        impl DeathActorProcessBackend for KillLog {
            fn actor_type(&self, actor: ActorId) -> u32 {
                match actor {
                    7 => ACTOR_TYPE_PLAYER,
                    8 => ACTOR_TYPE_CAR,
                    _ => ACTOR_TYPE_ENTITY,
                }
            }
            fn intern_force_death(&mut self, actor: ActorId) {
                self.0.push(actor);
            }
        }
        let mut death_actors = Vec::new();
        assert!(death_actor_add(&mut death_actors, 7));
        assert!(!death_actor_add(&mut death_actors, 7));
        assert!(death_actor_add(&mut death_actors, 8));
        assert!(death_actor_add(&mut death_actors, 9));
        let mut log = KillLog::default();
        assert_eq!(death_actor_process(&mut death_actors, &mut log), 2);
        assert!(death_actors.is_empty());
        assert_eq!(log.0, vec![9, 7]);
    }

    #[test]
    fn get_actor_from_guid_rva_1b4790_returns_last_match_or_none() {
        let actors = [
            ActorGuidEntry {
                actor: 1,
                number: 0x1234,
            },
            ActorGuidEntry {
                actor: 2,
                number: 0x5678,
            },
            ActorGuidEntry {
                actor: 3,
                number: 0x1234,
            },
        ];
        assert_eq!(get_actor_from_guid(&actors, 0x1234), Some(3));
        assert_eq!(get_actor_from_guid(&actors, 0x5678), Some(2));
        assert_eq!(get_actor_from_guid(&actors, 0x9999), None);
    }

    #[test]
    fn intern_temp_act_add_rva_1a7b70_routes_by_state_and_deduplicates() {
        assert_eq!(INTERN_TEMP_ACT_ADD_ENTRY, 0x5a7b70);
        let (mut temp, mut active, mut inactive) = (Vec::new(), Vec::new(), Vec::new());
        assert!(intern_temp_act_add(
            &mut temp,
            &mut active,
            &mut inactive,
            7,
            ACTOR_STATE_ACTIVE
        ));
        assert!(!intern_temp_act_add(
            &mut temp,
            &mut active,
            &mut inactive,
            7,
            ACTOR_STATE_ACTIVE
        ));
        assert!(intern_temp_act_add(
            &mut temp,
            &mut active,
            &mut inactive,
            8,
            ACTOR_STATE_INACTIVE
        ));
        assert!(intern_temp_act_add(
            &mut temp,
            &mut active,
            &mut inactive,
            9,
            ACTOR_STATE_NONE
        ));
        assert_eq!(temp, vec![7, 8, 9]);
        assert_eq!(active, vec![7]);
        assert_eq!(inactive, vec![8]);
    }

    #[test]
    fn game_ctor_rva_1472f0_matches_initializer_list() {
        // C_game() GAME RVA 0x1472f0 (VA 0x5472f0, game.h:560-569).
        let state = GameCtorState::new();
        assert!(!state.initialized());
        assert_eq!(state.unknown_2eb0(), 0);
        assert_eq!(state.unknown_2eb8(), 0);
        assert_eq!(state.unknown_2ebc(), 0);
        assert_eq!(state.unknown_2ec0(), 0);
        assert!(!state.unknown_2ec4());
        assert_eq!(GameCtorState::default(), state);
    }

    #[test]
    fn rva_1a77c0_add_temporary_actor_inits_and_routes_by_state() {
        // C_game::AddTemporaryActor GAME RVA 0x1a77c0 (VA 0x5a77c0).
        assert_eq!(ADD_TEMPORARY_ACTOR_ENTRY, 0x5a77c0);
        #[derive(Default)]
        struct FakeTemp {
            inited: Vec<ActorId>,
        }
        impl AddTemporaryActorBackend for FakeTemp {
            fn game_init(&mut self, actor: ActorId) {
                self.inited.push(actor);
            }
            fn get_act_state(&self, actor: ActorId) -> i32 {
                if actor == 7 {
                    ACTOR_STATE_ACTIVE
                } else {
                    ACTOR_STATE_INACTIVE
                }
            }
        }
        let (mut temp, mut active, mut inactive) = (Vec::new(), Vec::new(), Vec::new());
        let mut backend = FakeTemp::default();
        assert!(add_temporary_actor(
            &mut temp,
            &mut active,
            &mut inactive,
            7,
            &mut backend
        ));
        assert!(!add_temporary_actor(
            &mut temp,
            &mut active,
            &mut inactive,
            7,
            &mut backend
        ));
        assert!(add_temporary_actor(
            &mut temp,
            &mut active,
            &mut inactive,
            8,
            &mut backend
        ));
        assert_eq!(backend.inited, vec![7, 8]);
        assert_eq!(active, vec![7]);
        assert_eq!(inactive, vec![8]);
        assert_eq!(temp, vec![7, 8]);
    }

    #[test]
    fn rva_1a7ec0_remove_temporary_actor_private_invalidates_ends_and_releases() {
        // C_game::_RemoveTemporaryActor GAME RVA 0x1a7ec0 (VA 0x5a7ec0).
        assert_eq!(REMOVE_TEMPORARY_ACTOR_PRIVATE_ENTRY, 0x5a7ec0);
        #[derive(Default)]
        struct Log(Vec<(&'static str, ActorId)>);
        impl RemoveTemporaryActorBackend for Log {
            fn invalidate_actor(&mut self, actor: ActorId, keep_regs: bool) {
                assert!(!keep_regs);
                self.0.push(("invalidate", actor));
            }
            fn game_done(&mut self, actor: ActorId) {
                self.0.push(("done", actor));
            }
            fn release(&mut self, actor: ActorId) {
                self.0.push(("release", actor));
            }
        }
        let mut temp = vec![5, 7, 9];
        let mut log = Log::default();
        assert!(!remove_temporary_actor_private(&mut temp, 99, &mut log));
        assert!(remove_temporary_actor_private(&mut temp, 7, &mut log));
        assert_eq!(temp, vec![5, 9]);
        assert_eq!(log.0, vec![("invalidate", 7), ("done", 7), ("release", 7)]);
    }

    #[test]
    fn rva_1a84a0_new_shoot_handles_whiz_shotgun_scatter_and_glass_hit() {
        // C_game::NewShoot GAME RVA 0x1a84a0 (VA 0x5a84a0).
        assert_eq!(NEW_SHOOT_ENTRY, 0x5a84a0);
        #[derive(Default)]
        struct FakeShoot {
            particles: Vec<i32>,
            emits: usize,
            panics: usize,
            whiz_pos: Vec<[f32; 3]>,
        }
        impl NewShootBackend for FakeShoot {
            fn game_sounds_option(&self) -> i32 {
                OPTION_HIGH
            }
            fn particles_option(&self) -> i32 {
                OPTION_HIGH
            }
            fn camera_world_pos(&self) -> [f32; 3] {
                [20.0, 2.0, 0.0]
            }
            fn sound_is_playing(&self, _sound: FrameId, _flag: bool) -> bool {
                false
            }
            fn sound_set_pos(&mut self, _sound: FrameId, pos: [f32; 3]) {
                self.whiz_pos.push(pos);
            }
            fn sound_update(&mut self, _sound: FrameId) {}
            fn sound_link_to_null(&mut self, _sound: FrameId) {}
            fn scene_set_frame_sector(&mut self, _frame: FrameId) {}
            fn rnd_unit(&mut self) -> f32 {
                0.5
            }
            fn test_line_h_static(
                &mut self,
                _pos: [f32; 3],
                _dir: [f32; 3],
                flags: u32,
            ) -> Option<StaticLineHit> {
                assert_eq!(flags, COLF2_SHOT_PASS_HALF | COLF2_SHOT_PASS);
                Some(StaticLineHit {
                    coll: 42,
                    hit_pos: [10.0, 0.0, 0.0],
                    hit_normal: [-1.0, 0.0, 0.0],
                    material: MAT_GLASS,
                    flags: COLLHF_DYNAMIC,
                    frame: Some(77),
                })
            }
            fn material_shot_sound(&self, _material: u8) -> i32 {
                123
            }
            fn create_particle(
                &mut self,
                particle: i32,
                _pos: [f32; 3],
                _dir: [f32; 3],
                _flags: u32,
                _frame: Option<FrameId>,
            ) {
                self.particles.push(particle);
            }
            fn sound_arena_emit(
                &mut self,
                _pos: [f32; 3],
                _radius: f32,
                _volume: f32,
                _kind: i32,
                _actor: Option<ActorId>,
            ) {
                self.emits += 1;
            }
            fn traffic_new_panic(&mut self, _pos: [f32; 3]) {
                self.panics += 1;
            }
        }
        let mut shoots = Vec::new();
        let mut delayed = [
            DelayedSoundSlot {
                sound: Some(501),
                time: -1,
            },
            DelayedSoundSlot::default(),
            DelayedSoundSlot::default(),
        ];
        let mut backend = FakeShoot::default();
        assert!(new_shoot(
            &mut shoots,
            &mut delayed,
            NewShootParams {
                actor: Some(1),
                pos: [0.0, 0.0, 0.0],
                dir: [50.0, 0.0, 0.0],
                power: 12.0,
                particle: 5,
                frame: Some(9),
                count: 4,
            },
            &mut backend,
        ));
        assert_eq!(shoots.len(), 4);
        assert_eq!(shoots[0].power, 3.0);
        assert_eq!(shoots[0].frame, Some(77));
        assert_eq!(shoots[0].sound, 123);
        assert_eq!(delayed[0].time, (20.0f32 * 3.3333f32) as i32);
        assert_eq!(backend.particles, vec![5]);
        assert_eq!(backend.emits, 1);
        assert_eq!(backend.panics, 1);
    }

    #[test]
    fn rva_1aae10_new_explosion_damages_actors_breaks_glass_and_spawns_effects() {
        // C_game::NewExplosion GAME RVA 0x1aae10 (VA 0x5aae10).
        assert_eq!(NEW_EXPLOSION_ENTRY, 0x5aae10);
        #[derive(Default)]
        struct FakeExplosion {
            hits: Vec<ExplosionActorHit>,
            glass_broken: Vec<FrameId>,
            crashes: Vec<FrameId>,
            particles: Vec<i32>,
            smoke_trails: usize,
            played_sounds: Vec<FrameId>,
            lights: usize,
        }
        impl NewExplosionBackend for FakeExplosion {
            type LocalCollision = u32;

            fn actor_type(&mut self, actor: ActorId) -> u32 {
                if actor == 2 {
                    ACTOR_TYPE_TRAFFIC_CAR
                } else {
                    ACTOR_TYPE_ENTITY
                }
            }
            fn actor_world_pos(&mut self, _actor: ActorId) -> [f32; 3] {
                [5.0, 0.0, 0.0]
            }
            fn actor_children(&mut self, _actor: ActorId) -> Vec<ExplosionChildView> {
                vec![ExplosionChildView {
                    frame_type: FRAME_TYPE_VISUAL,
                    world_pos: [5.0, 1.0, 0.0],
                }]
            }
            fn test_line_h_static_blocked(&mut self, _pos: [f32; 3], dir: [f32; 3]) -> bool {
                // Direct line blocked, visual child line clear!
                dir[1] == 0.0
            }
            fn actor_hit(&mut self, hit: ExplosionActorHit) {
                self.hits.push(hit);
            }
            fn traffic_explosion(&mut self, _pos: [f32; 3], _range: f32, _power: f32) {}
            fn find_static_colls_in_locality(
                &mut self,
                _pos: [f32; 3],
                _radius: f32,
                mat_min: u8,
                _mat_max: u8,
            ) -> Vec<u32> {
                if mat_min == MAT_GLASS {
                    vec![10]
                } else {
                    // Creating crash 11 disables its sibling 12. Do not
                    // read the latter's transform after that side effect.
                    vec![12, 11]
                }
            }
            fn local_collision_frame(&mut self, coll: u32) -> Option<FrameId> {
                Some(match coll {
                    10 => 200,
                    11 => 300,
                    12 => 400,
                    _ => unreachable!(),
                })
            }
            fn local_collision_flags(&mut self, coll: u32) -> u32 {
                if coll == 12 && self.crashes.contains(&300) {
                    COLLHF_DISABLED
                } else {
                    0
                }
            }
            fn local_frame_position(&mut self, frame: FrameId) -> [f32; 3] {
                assert_ne!(frame, 400);
                [1.0, 0.0, 0.0]
            }
            fn disable_static_coll(&mut self, _coll: u32) {}
            fn break_glass(
                &mut self,
                frame: FrameId,
                _dir: [f32; 3],
                sound_name: &str,
                _flag: bool,
            ) {
                assert_eq!(sound_name, "lustr1.wav");
                self.glass_broken.push(frame);
            }
            fn create_crash_model(
                &mut self,
                frame: FrameId,
                _pos: [f32; 3],
                _dir: [f32; 3],
                _power: f32,
            ) {
                self.crashes.push(frame);
            }
            fn create_particle(
                &mut self,
                particle: i32,
                _pos: [f32; 3],
                _dir: [f32; 3],
                _flags: u32,
            ) {
                self.particles.push(particle);
            }
            fn game_effects_option(&self) -> i32 {
                OPTION_HIGH
            }
            fn game_sounds_option(&self) -> i32 {
                OPTION_MEDIUM
            }
            fn rnd_mod(&mut self, _n: i32) -> i32 {
                2
            }
            fn new_smoke_trail(&mut self, _pos: [f32; 3], _min_speed: f32, _max_speed: f32) {
                self.smoke_trails += 1;
            }
            fn create_track_effect_grenade(&mut self, _pos: [f32; 3]) {}
            fn traffic_new_panic(&mut self, _pos: [f32; 3]) {}
            fn create_sound_frame(&mut self) -> Option<FrameId> {
                Some(900)
            }
            fn sound_set_pos(&mut self, _sound: FrameId, _pos: [f32; 3]) {}
            fn sound_update(&mut self, _sound: FrameId) {}
            fn sound_table_construct(&mut self, _sound: FrameId, _sound_id: i32) -> bool {
                true
            }
            fn play_3d_sound(&mut self, sound: FrameId) {
                self.played_sounds.push(sound);
            }
            fn release_sound(&mut self, _sound: FrameId) {}
            fn add_shoot_light(&mut self, _pos: [f32; 3], _range: f32, _time: i32, _flags: u16) {
                self.lights += 1;
            }
        }
        let mut backend = FakeExplosion::default();
        new_explosion(
            &[1, 2],
            &[3],
            NewExplosionParams {
                actor: Some(1),
                pos: [0.0; 3],
                range: 10.0,
                power: 100.0,
                damage: true,
                big: true,
                smoke: true,
                sound: 0x12,
            },
            &mut backend,
        );
        // Actor 1 skipped (self), actor 2 hit directly (traffic), actor 3 hit via child LOS with 0.5 falloff.
        assert_eq!(backend.hits.len(), 2);
        assert_eq!(backend.hits[0].target, 2);
        assert_eq!(backend.hits[0].power, 100.0);
        assert_eq!(backend.hits[1].target, 3);
        assert!((backend.hits[1].power - 50.0).abs() < 1e-4);
        assert_eq!(backend.glass_broken, vec![200]);
        assert_eq!(backend.crashes, vec![300]);
        assert_eq!(backend.particles, vec![PARTICLE_EXPLOSION_BIG]);
        assert_eq!(backend.smoke_trails, 10);
        assert_eq!(backend.played_sounds, vec![900]);
        assert_eq!(backend.lights, 1);
    }

    #[test]
    fn rva_1acc00_stop_3d_sound_fades_or_stops_immediately() {
        // C_game::Stop3DSound GAME RVA 0x1acc00 (VA 0x5acc00).
        assert_eq!(STOP_3D_SOUND_ENTRY, 0x5acc00);
        #[derive(Default)]
        struct SoundLog(Vec<(FrameId, bool, bool)>);
        impl Stop3DSoundBackend for SoundLog {
            fn sound_set_on(&mut self, sound: FrameId, on: bool, immediate: bool) {
                self.0.push((sound, on, immediate));
            }
        }
        let mut sounds = [
            SoundPlayEntry {
                sound: 10,
                number: 3,
                volume: 1.0,
                fade: 0.0,
                fading: false,
                time: 0,
            },
            SoundPlayEntry {
                sound: 20,
                number: 4,
                volume: 1.0,
                fade: 0.0,
                fading: false,
                time: 0,
            },
        ];
        let mut fading = 0;
        let mut log = SoundLog::default();
        assert!(stop_3d_sound(
            &mut sounds,
            &mut fading,
            3,
            true,
            1.5,
            &mut log
        ));
        assert!(sounds[0].fading);
        assert_eq!(sounds[0].fade, -1.5);
        assert_eq!(fading, 1);
        assert!(log.0.is_empty());

        assert!(stop_3d_sound(
            &mut sounds,
            &mut fading,
            4,
            false,
            0.0,
            &mut log
        ));
        assert!(!sounds[1].fading);
        assert_eq!(log.0, vec![(20, false, true)]);
        assert!(!stop_3d_sound(
            &mut sounds,
            &mut fading,
            99,
            false,
            0.0,
            &mut log
        ));
    }

    #[test]
    fn rva_1ad2a0_add_frame_for_shadow_reports_unsupported() {
        // C_game::AddFrameForShadow GAME RVA 0x1ad2a0 (VA 0x5ad2a0): STUB.
        assert_eq!(ADD_FRAME_FOR_SHADOW_ENTRY, 0x5ad2a0);
        assert_eq!(
            add_frame_for_shadow(4, 1, 2, Some(8), "semafor.i3d"),
            Err(UnwrittenGameEntry::Unsupported { entry: 0x5ad2a0 })
        );
        assert_eq!(
            add_frame_for_shadow(4, 1, 2, None, "semafor.i3d"),
            Err(UnwrittenGameEntry::Unsupported { entry: 0x5ad2a0 })
        );
    }

    #[test]
    fn rva_1ad7c0_del_frame_for_shadow_reports_unsupported() {
        // C_game::DelFrameForShadow GAME RVA 0x1ad7c0 (VA 0x5ad7c0): STUB.
        assert_eq!(DEL_FRAME_FOR_SHADOW_ENTRY, 0x5ad7c0);
        assert_eq!(
            del_frame_for_shadow(4, 1),
            Err(UnwrittenGameEntry::Unsupported { entry: 0x5ad7c0 })
        );
    }

    struct ScriptEventLog {
        fired: Vec<(u32, i32)>,
    }

    impl ScriptEventBackend for ScriptEventLog {
        fn set_event(&mut self, program: u32, event: i32) {
            self.fired.push((program, event));
        }
    }

    #[test]
    fn rva_1b05d0_del_frame_placement_removes_last_only() {
        // C_game::DelFramePlacement GAME RVA 0x1b05d0 (VA 0x5b05d0).
        let mut list = vec![placement(7), placement(9), placement(7)];
        assert!(del_frame_placement(&mut list, 7));
        assert_eq!(list, vec![placement(7), placement(9)]);
        assert!(del_frame_placement(&mut list, 7));
        assert_eq!(list, vec![placement(9)]);
        assert!(!del_frame_placement(&mut list, 42));
        assert_eq!(list, vec![placement(9)]);
        let mut empty: Vec<FramePlacement> = vec![];
        assert!(!del_frame_placement(&mut empty, 7));
    }

    #[test]
    fn rva_1b0660_timer_timeout_fires_where_staged() {
        // C_game::Timer_TimeOut GAME RVA 0x1b0660 (VA 0x5b0660).
        let mut state = GameInlineState::default();
        let mut backend = ScriptEventLog { fired: vec![] };
        assert!(!state.timer_timeout(&mut backend));
        assert!(backend.fired.is_empty());
        state.set_timeout_event(11, 21);
        assert!(state.timer_timeout(&mut backend));
        assert_eq!(backend.fired, vec![(11, 21)]);
    }

    #[test]
    fn rva_1b0680_pfire_fire_fires_where_staged() {
        // C_game::PFire_Fire GAME RVA 0x1b0680 (VA 0x5b0680).
        let mut state = GameInlineState::default();
        let mut backend = ScriptEventLog { fired: vec![] };
        assert!(!state.pfire_fire(&mut backend));
        state.set_player_fire_event(5, 6);
        assert!(state.pfire_fire(&mut backend));
        assert_eq!(backend.fired, vec![(5, 6)]);
    }

    #[test]
    fn rva_1b06a0_phorn_horn_fires_where_staged() {
        // C_game::PHorn_Horn GAME RVA 0x1b06a0 (VA 0x5b06a0).
        let mut state = GameInlineState::default();
        let mut backend = ScriptEventLog { fired: vec![] };
        assert!(!state.phorn_horn(&mut backend));
        state.set_player_horn_event(7, 8);
        assert!(state.phorn_horn(&mut backend));
        assert_eq!(backend.fired, vec![(7, 8)]);
    }

    #[test]
    fn rva_1b06c0_wfall_player_fires_where_staged() {
        // C_game::WFall_Player GAME RVA 0x1b06c0 (VA 0x5b06c0).
        let mut state = GameInlineState::default();
        let mut backend = ScriptEventLog { fired: vec![] };
        assert!(!state.wfall_player(&mut backend));
        state.set_player_wfall_event(9, -3);
        assert!(state.wfall_player(&mut backend));
        assert_eq!(backend.fired, vec![(9, -3)]);
    }

    #[test]
    fn rva_1b06e0_add_npc_kill_event_appends_zero_padded() {
        // C_game::AddNPCKillEvent GAME RVA 0x1b06e0 (VA 0x5b06e0).
        let mut events = Vec::new();
        add_npc_kill_event(&mut events, 3, 4, "fred");
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].program, 3);
        assert_eq!(events[0].event, 4);
        assert_eq!(&events[0].name[..5], b"fred\0");
        assert!(events[0].name[5..].iter().all(|&b| b == 0));
        add_npc_kill_event(
            &mut events,
            5,
            6,
            "a\\very\\long\\name\\that\\exceeds\\thirty\\one\\chars",
        );
        assert_eq!(events.len(), 2);
        assert_eq!(events[1].name[31], 0);
    }

    #[test]
    fn rva_1b0750_do_npc_kill_event_matches_basename_back_first() {
        // C_game::Do_NPCKillEvent GAME RVA 0x1b0750 (VA 0x5b0750).
        let mut events = Vec::new();
        add_npc_kill_event(&mut events, 1, 10, "fred");
        add_npc_kill_event(&mut events, 2, 20, "FRED");
        add_npc_kill_event(&mut events, 3, 30, "bob");
        let mut backend = ScriptEventLog { fired: vec![] };
        let fired = do_npc_kill_event(&events, "models\\Fred", &mut backend);
        assert_eq!(fired, 2);
        assert_eq!(backend.fired, vec![(2, 20), (1, 10)]);
        let mut backend = ScriptEventLog { fired: vec![] };
        assert_eq!(do_npc_kill_event(&events, "nobody", &mut backend), 0);
        assert!(backend.fired.is_empty());
        let mut backend = ScriptEventLog { fired: vec![] };
        assert_eq!(do_npc_kill_event(&[], "fred", &mut backend), 0);
    }

    #[test]
    fn rva_1b1b60_get_tangents_vertical_and_tilted() {
        // C_game::GetTangents GAME RVA 0x1b1b60 (VA 0x5b1b60).
        let (u, v) = get_tangents([0.0, 1.0, 0.0]);
        assert_eq!(u, [1.0, 0.0, 0.0]);
        assert_eq!(v, [0.0, 0.0, 1.0]);
        let (u, v) = get_tangents([0.0, -1.0, 0.0]);
        assert_eq!(u, [1.0, 0.0, 0.0]);
        assert_eq!(v, [0.0, 0.0, 1.0]);
        // Tilted normal: u and v are perpendicular to the normal and to each other.
        let normal = [0.0, 0.0, 1.0];
        let (u, v) = get_tangents(normal);
        for vec in [u, v] {
            let dot = vec[0] * normal[0] + vec[1] * normal[1] + vec[2] * normal[2];
            assert!(dot.abs() < 1e-6, "{vec:?} dot {dot}");
        }
        let dot = u[0] * v[0] + u[1] * v[1] + u[2] * v[2];
        assert!(dot.abs() < 1e-6, "{dot}");
    }

    #[test]
    fn rva_1b1d50_advance_track_projector_wraps_at_100() {
        // C_game::NextTrackProjector GAME RVA 0x1b1d50 (VA 0x5b1d50).
        assert_eq!(TRACK_PROJECTOR_COUNT, 100);
        let mut next = 0;
        advance_track_projector(&mut next);
        assert_eq!(next, 1);
        let mut next = 99;
        advance_track_projector(&mut next);
        assert_eq!(next, 0);
        let mut next = 98;
        advance_track_projector(&mut next);
        assert_eq!(next, 99);
        advance_track_projector(&mut next);
        assert_eq!(next, 0);
    }

    struct ProjectorLog {
        off: Vec<FrameId>,
    }

    impl ProjectorFrameBackend for ProjectorLog {
        fn set_frame_off(&mut self, frame: FrameId) {
            self.off.push(frame);
        }
    }

    #[test]
    fn rva_1b1d70_clear_projectors_for_frame_switches_matching_off() {
        // C_game::ClearProjectorsForFrame GAME RVA 0x1b1d70 (VA 0x5b1d70).
        let slots = vec![
            TrackProjectorSlot {
                frame: Some(1),
                hit_frame: Some(9),
            },
            TrackProjectorSlot {
                frame: Some(2),
                hit_frame: Some(7),
            },
            TrackProjectorSlot {
                frame: Some(3),
                hit_frame: Some(9),
            },
            TrackProjectorSlot {
                frame: None,
                hit_frame: Some(9),
            },
        ];
        let mut backend = ProjectorLog { off: vec![] };
        clear_projectors_for_frame(&slots, Some(9), &mut backend);
        assert_eq!(backend.off, vec![3, 1]);
        let mut backend = ProjectorLog { off: vec![] };
        clear_projectors_for_frame(&slots, Some(42), &mut backend);
        assert!(backend.off.is_empty());
        let mut backend = ProjectorLog { off: vec![] };
        clear_projectors_for_frame(&[], Some(9), &mut backend);
        assert!(backend.off.is_empty());
    }

    #[test]
    fn rva_1afdb0_invalidate_coll_clears_matching_entities() {
        // C_game::InvalidateColl GAME RVA 0x1afdb0 (VA 0x5afdb0).
        let mut active = vec![
            MoveCollActor {
                actor: 1,
                is_entity: true,
                move_coll: Some(77),
            },
            MoveCollActor {
                actor: 2,
                is_entity: false,
                move_coll: Some(77),
            },
            MoveCollActor {
                actor: 3,
                is_entity: true,
                move_coll: Some(78),
            },
        ];
        let mut inactive = vec![
            MoveCollActor {
                actor: 4,
                is_entity: true,
                move_coll: Some(77),
            },
            MoveCollActor {
                actor: 5,
                is_entity: true,
                move_coll: None,
            },
        ];
        invalidate_coll(&mut active, &mut inactive, 77);
        assert_eq!(active[0].move_coll, None);
        assert_eq!(active[1].move_coll, Some(77));
        assert_eq!(active[2].move_coll, Some(78));
        assert_eq!(inactive[0].move_coll, None);
        assert_eq!(inactive[1].move_coll, None);
        // Unrelated collision leaves everything untouched.
        invalidate_coll(&mut active, &mut inactive, 999);
        assert_eq!(active[1].move_coll, Some(77));
        assert_eq!(active[2].move_coll, Some(78));
    }

    #[test]
    fn rva_1ae430_clear_frame_from_fire_hole_selects_descendants() {
        // C_game::ClearFrameFromFireHole GAME RVA 0x1ae430 (VA 0x5ae430).
        let holes = vec![Some(10), Some(11), None, Some(12)];
        let parent_of = |frame: FrameId| match frame {
            10 => Some(20),
            20 => Some(30),
            11 => Some(40),
            12 => Some(30),
            _ => None,
        };
        assert_eq!(
            clear_frame_from_fire_hole(&holes, &parent_of, 30),
            vec![10, 12]
        );
        assert!(clear_frame_from_fire_hole(&holes, &parent_of, 99).is_empty());
        assert!(clear_frame_from_fire_hole(&[], &parent_of, 30).is_empty());
    }

    struct CameraLog {
        players: Vec<ActorId>,
    }

    impl CameraHumanBackend for CameraLog {
        fn set_player(&mut self, human: ActorId) {
            self.players.push(human);
        }
    }

    #[test]
    fn rva_1a07e0_set_human_stages_player_and_entity_only() {
        // C_game::SetHuman GAME RVA 0x1a07e0 (VA 0x5a07e0).
        let mut camera_human = None;
        let mut backend = CameraLog { players: vec![] };
        assert!(set_human(
            &mut camera_human,
            Some(7),
            FollowableActorKind::Player,
            &mut backend
        ));
        assert_eq!(camera_human, Some(7));
        assert_eq!(backend.players, vec![7]);
        assert!(set_human(
            &mut camera_human,
            Some(9),
            FollowableActorKind::Entity,
            &mut backend
        ));
        assert_eq!(camera_human, Some(9));
        assert!(!set_human(
            &mut camera_human,
            Some(11),
            FollowableActorKind::Other,
            &mut backend
        ));
        assert_eq!(camera_human, Some(9));
        assert!(!set_human(
            &mut camera_human,
            None,
            FollowableActorKind::Player,
            &mut backend
        ));
        assert_eq!(backend.players, vec![7, 9]);
    }

    struct DriverLog {
        stopped: Vec<(FrameId, u32)>,
        legs: Vec<FrameId>,
    }

    impl DriverManBackend for DriverLog {
        fn stop_animation(&mut self, model: FrameId, anim: u32) {
            self.stopped.push((model, anim));
        }
        fn show_legs(&mut self, model: FrameId) {
            self.legs.push(model);
        }
    }

    #[test]
    fn rva_1b0a80_del_driver_man_stops_and_removes() {
        // C_game::DelDriverMan GAME RVA 0x1b0a80 (VA 0x5b0a80).
        let mut men = vec![
            DriverManEntry {
                model: 1,
                car: 10,
                anim: 3,
                formula: false,
            },
            DriverManEntry {
                model: 2,
                car: 11,
                anim: 4,
                formula: true,
            },
            DriverManEntry {
                model: 1,
                car: 12,
                anim: 5,
                formula: false,
            },
        ];
        let mut backend = DriverLog {
            stopped: vec![],
            legs: vec![],
        };
        assert!(del_driver_man(&mut men, 1, &mut backend));
        assert_eq!(backend.stopped, vec![(1, 5)]);
        assert_eq!(backend.legs, vec![1]);
        assert_eq!(men.len(), 2);
        assert!(men
            .iter()
            .all(|entry| !(entry.model == 1 && entry.car == 12)));
        let mut backend = DriverLog {
            stopped: vec![],
            legs: vec![],
        };
        assert!(!del_driver_man(&mut men, 99, &mut backend));
        assert!(backend.stopped.is_empty() && backend.legs.is_empty());
        assert_eq!(men.len(), 2);
    }

    #[derive(Default)]
    struct MockShadowFrameOwners {
        next_shadow: u32,
        log: Vec<String>,
        fail_release_on: Option<FrameKey>,
    }

    impl ShadowFrameOwners for MockShadowFrameOwners {
        fn create_shadow_frame(&mut self) -> Result<FrameKey, String> {
            self.next_shadow += 1;
            let key = FrameKey(100 + self.next_shadow);
            self.log.push(format!("create({})", key.0));
            Ok(key)
        }
        fn unlink_shadow(&mut self, model: FrameKey) -> Result<(), String> {
            self.log.push(format!("unlink({})", model.0));
            Ok(())
        }
        fn link_shadow_to_frame(
            &mut self,
            model: FrameKey,
            parent: FrameKey,
        ) -> Result<(), String> {
            self.log.push(format!("link({}->{})", model.0, parent.0));
            Ok(())
        }
        fn close_shadow(&mut self, model: FrameKey) -> Result<(), String> {
            self.log.push(format!("close({})", model.0));
            Ok(())
        }
        fn release_shadow(&mut self, model: FrameKey) -> Result<(), String> {
            self.log.push(format!("release({})", model.0));
            if self.fail_release_on == Some(model) {
                return Err("injected release fault".into());
            }
            Ok(())
        }
        fn duplicate_shadow(&mut self, dst: FrameKey, src: FrameKey) -> Result<(), String> {
            self.log.push(format!("dup({}<-{})", dst.0, src.0));
            Ok(())
        }
        fn update_frame(&mut self, frame: FrameKey) -> Result<(), String> {
            self.log.push(format!("update({})", frame.0));
            Ok(())
        }
        fn set_frame_on(&mut self, frame: FrameKey, on: bool) -> Result<(), String> {
            self.log.push(format!("on({},{on})", frame.0));
            Ok(())
        }
    }

    impl ShadowModelOwners for MockShadowFrameOwners {
        fn create_shadow_frame(&mut self) -> Result<FrameKey, String> {
            ShadowFrameOwners::create_shadow_frame(self)
        }
        fn open_shadow(
            &mut self,
            _model: FrameKey,
            _name: &[u8],
            _flags: u32,
        ) -> Result<u32, String> {
            Ok(0)
        }
        fn unlink_shadow(&mut self, model: FrameKey) -> Result<(), String> {
            ShadowFrameOwners::unlink_shadow(self, model)
        }
        fn close_shadow(&mut self, model: FrameKey) -> Result<(), String> {
            ShadowFrameOwners::close_shadow(self, model)
        }
        fn release_shadow(&mut self, model: FrameKey) -> Result<(), String> {
            ShadowFrameOwners::release_shadow(self, model)
        }
    }

    #[test]
    fn live_shadow_add_set_del_and_drain_follow_native_order() {
        let mut lists = GameInitLists {
            shadow_temp: vec![
                ShadowTemplateEntry {
                    model: FrameKey(10),
                    name: Some(b"ShadowManHIGH.i3d".to_vec()),
                },
                ShadowTemplateEntry {
                    model: FrameKey(11),
                    name: Some(b"ShadowCar.i3d".to_vec()),
                },
            ],
            ..GameInitLists::default()
        };
        let mut owners = MockShadowFrameOwners::default();

        // Rejects out-of-range / negative type2 and None frame.
        assert_eq!(
            add_frame_for_shadow_live(&mut lists, Some(FrameKey(1)), 0, 2, None, None, &mut owners)
                .unwrap(),
            None
        );
        assert_eq!(
            add_frame_for_shadow_live(
                &mut lists,
                Some(FrameKey(1)),
                0,
                -1,
                None,
                None,
                &mut owners
            )
            .unwrap(),
            None
        );
        assert_eq!(
            add_frame_for_shadow_live(&mut lists, None, 0, 0, None, None, &mut owners).unwrap(),
            None
        );

        // Add human shadow (type1 == 0) with replaced_frame -> SetOn(true).
        let sh_human = add_frame_for_shadow_live(
            &mut lists,
            Some(FrameKey(1)),
            0,
            0,
            Some(FrameKey(50)),
            None,
            &mut owners,
        )
        .unwrap()
        .unwrap();
        assert_eq!(sh_human, FrameKey(101));
        assert_eq!(lists.live_shadow_items.len(), 1);
        assert_eq!(owners.log, vec!["create(101)", "on(50,true)"]);

        // Duplicate frame in same list is rejected; same frame in car list (type1 != 0) is allowed.
        assert_eq!(
            add_frame_for_shadow_live(&mut lists, Some(FrameKey(1)), 0, 0, None, None, &mut owners)
                .unwrap(),
            None
        );
        let sh_car = add_frame_for_shadow_live(
            &mut lists,
            Some(FrameKey(1)),
            1,
            1,
            None,
            Some(b"shadowcar.i3d"),
            &mut owners,
        )
        .unwrap()
        .unwrap();
        assert_eq!(sh_car, FrameKey(102));
        assert_eq!(lists.live_car_shadow_items.len(), 1);

        // SetFrameForShadow when off updates model_index only; when on runs SetupShadow + relink.
        owners.log.clear();
        assert!(set_frame_for_shadow_live(&mut lists, FrameKey(1), 0, 1, &mut owners).unwrap());
        assert_eq!(lists.live_shadow_items[0].model_index, 1);
        assert!(owners.log.is_empty());

        lists.live_shadow_items[0].on = true;
        assert!(set_frame_for_shadow_live(&mut lists, FrameKey(1), 0, 0, &mut owners).unwrap());
        assert_eq!(
            owners.log,
            vec![
                "unlink(101)",
                "close(101)",
                "update(1)",
                "dup(101<-10)",
                "link(101->1)",
                "update(1)",
            ]
        );

        // DelFrameForShadow unlinks, closes, releases, updates frame, turns replaced_frame off.
        owners.log.clear();
        assert!(del_frame_for_shadow_live(&mut lists, FrameKey(1), 0, &mut owners).unwrap());
        assert!(lists.live_shadow_items.is_empty());
        assert_eq!(
            owners.log,
            vec![
                "unlink(101)",
                "close(101)",
                "release(101)",
                "update(1)",
                "on(50,false)",
            ]
        );
        assert!(!del_frame_for_shadow_live(&mut lists, FrameKey(1), 0, &mut owners).unwrap());

        // drain_shadow_items_for_disposal retains remaining items on host fault, then finishes cleanly.
        owners.log.clear();
        owners.fail_release_on = Some(sh_car);
        assert!(drain_shadow_items_for_disposal(&mut lists, &mut owners).is_err());
        assert_eq!(lists.live_car_shadow_items.len(), 1);
        owners.fail_release_on = None;
        owners.log.clear();
        drain_shadow_items_for_disposal(&mut lists, &mut owners).unwrap();
        assert!(lists.live_car_shadow_items.is_empty());
        assert_eq!(
            owners.log,
            vec!["unlink(102)", "close(102)", "release(102)"]
        );
    }

    #[test]
    fn live_lightness_add_and_del_filter_visuals_and_support_subtree_flag() {
        let mut arena = crate::model_loading::ModelArena::default();
        let dummy = arena.create_dummy_frame().unwrap();
        let mesh = arena
            .insert(
                crate::frame_transform::I3dFrameState::mesh(),
                None,
                Vec::new(),
                Vec::new(),
                None,
            )
            .unwrap();
        let lensflare = arena
            .insert(
                crate::frame_transform::I3dFrameState::lensflare(),
                None,
                Vec::new(),
                Vec::new(),
                None,
            )
            .unwrap();
        let mut lists = GameInitLists::default();
        let actor = Some(crate::script_scheduler::ActorReferenceId::from_existing(5));

        // Non-visual dummy rejected without LIGHTNESSF_SUBTREE, accepted with it.
        assert!(!lightness_add_live(
            &mut lists, actor, None, 0, [0.0; 3], &arena
        ));
        assert!(!lightness_add_live(
            &mut lists,
            actor,
            Some(dummy),
            0,
            [0.0, 1.0, 0.0],
            &arena
        ));
        assert!(lightness_add_live(
            &mut lists,
            actor,
            Some(dummy),
            LIGHTNESSF_SUBTREE,
            [0.0, 1.0, 0.0],
            &arena
        ));
        // Duplicate frame rejected even with different flags.
        assert!(!lightness_add_live(
            &mut lists,
            actor,
            Some(dummy),
            LIGHTNESSF_SUBTREE,
            [0.0; 3],
            &arena
        ));
        // Admitted visual types accepted without LIGHTNESSF_SUBTREE.
        assert!(lightness_add_live(
            &mut lists,
            actor,
            Some(mesh),
            0,
            [1.0, 2.0, 3.0],
            &arena
        ));
        assert!(lightness_add_live(
            &mut lists,
            actor,
            Some(lensflare),
            0,
            [0.0; 3],
            &arena
        ));
        assert_eq!(lists.live_lightness.len(), 3);
        assert_eq!(lists.live_lightness[0].lightness, 1.0);
        assert_eq!(lists.live_lightness[0].target, 1.0);
        assert_eq!(lists.live_lightness[0].time, 0);
        assert_eq!(lists.live_lightness[1].pos, [1.0, 2.0, 3.0]);

        // Projector/mirror/billboard visual types are rejected.
        assert!(!lightness_visual_type_admitted(
            crate::driver_strings::VISUAL_PROJECTOR
        ));
        assert!(!lightness_visual_type_admitted(
            crate::driver_strings::VISUAL_MIRROR
        ));
        assert!(!lightness_visual_type_admitted(
            crate::driver_strings::VISUAL_BILLBOARD
        ));
        assert!(lightness_visual_type_admitted(
            crate::driver_strings::VISUAL_LANDPATCH
        ));

        // LightnessDel swap-removes from the back.
        assert!(lightness_del_live(&mut lists, dummy));
        assert_eq!(lists.live_lightness.len(), 2);
        assert_eq!(lists.live_lightness[0].frame, lensflare);
        assert_eq!(lists.live_lightness[1].frame, mesh);
        assert!(!lightness_del_live(&mut lists, dummy));

        // init_lightness_clear empties live_lightness too.
        let mut inline = GameInlineState::default();
        inline.init_lightness_clear(&mut lists);
        assert!(lists.live_lightness.is_empty());
    }

    #[test]
    fn game_inline_state_semaphore_phases_default_zero_and_round_trip() {
        let mut state = GameInlineState::default();
        assert_eq!(state.semaphore_phase_x(), 0);
        assert_eq!(state.semaphore_phase_z(), 0);
        state.set_semaphore_phase_x(3);
        state.set_semaphore_phase_z(8);
        assert_eq!(state.semaphore_phase_x(), 3);
        assert_eq!(state.semaphore_phase_z(), 8);
    }

    #[test]
    fn stream_registry_create_open_destroy_fade_loop_and_clear() {
        let mut game = GameInlineState::default();
        // Sound disabled returns -1 without consuming next_i_show_id.
        assert_eq!(game.create_ishow(0, true, 0.8), -1);
        assert!(game.stream_shows().shows.is_empty());

        let s0 = game.create_ishow(0, false, 0.75);
        let s1 = game.create_ishow(0, false, 0.75);
        assert_eq!((s0, s1), (0, 1));
        assert!(game.ishows.contains(&s0));
        assert!(game.ishows.contains(&s1));
        assert!(game.open_ishow(b"music\\m01.ogg", s0));
        // Opening the same file case-insensitively on another id destroys the earlier show first.
        assert!(game.open_ishow(b"MUSIC\\M01.OGG", s1));
        assert!(!game.ishows.contains(&s0));
        assert_eq!(game.stream_shows().shows.len(), 1);
        assert_eq!(game.stream_shows().shows[0].id, s1);

        // Loop flag, play, fade (with time_ms < 1 guard and dedup), pause, stop.
        game.ishow_loop(s1, true);
        assert!(game.stream_shows().find(s1).unwrap().is_looping());
        assert_eq!(game.stream_play(s1, 0.5), Ok(true));
        let playing = game.stream_shows().find(s1).unwrap();
        assert!(playing.playing && !playing.paused);
        assert_eq!(playing.device_volume(), 0.5);
        assert_eq!(playing.own_volume(), 1.0);
        assert_eq!(game.stream_shows().city_music_off_calls, 1);

        assert!(!game.ishow_fade(s1, 0.2, 1.0, 0, 0.5));
        assert!(game.ishow_fade(s1, 0.2, 1.0, 2000, 0.5));
        assert!(game.ishow_fade(s1, 0.4, 0.8, 1500, 0.5));
        assert_eq!(game.stream_shows().fades.len(), 1);
        assert_eq!(game.stream_shows().fades[0].length, 1500);
        assert_eq!(game.stream_shows().find(s1).unwrap().device_volume(), 0.2);

        assert!(game.stream_pause(s1));
        assert!(game.stream_shows().find(s1).unwrap().paused);
        assert!(game.stream_stop(s1));
        assert!(!game.stream_shows().find(s1).unwrap().paused);
        assert!(!game.stream_shows().find(s1).unwrap().playing);

        // DestroyIShow (GAME 0x5b62c0) swap-removes the matching entry.
        let s2 = game.create_ishow(0, false, 1.0);
        let s3 = game.create_ishow(0, false, 1.0);
        assert!(game.destroy_ishow(s1));
        assert!(!game.ishows.contains(&s1));
        assert_eq!(game.stream_shows().shows[0].id, s3);
        assert_eq!(game.stream_shows().shows[1].id, s2);

        // CityMusicPaused & init_physics_clear.
        game.set_city_music_paused(true);
        assert!(game.city_music_paused());
        let mut lists = GameInitLists::default();
        game.init_physics_clear(&mut lists);
        assert!(game.ishows.is_empty());
        assert!(game.stream_shows().shows.is_empty());
        assert!(game.stream_shows().fades.is_empty());
        assert!(!game.city_music_paused());
    }
}
