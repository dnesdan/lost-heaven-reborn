//! C_door derived storage for the original PC actor lifecycle (kind 6).
//!
//! Game.exe SHA25608398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27;
//! constructor VA0x439290, Init0x4393a0, LoadData0x43b030,
//! vtable VA0x623b20, 0x1b8 bytes (PS2's 0x200). Actual PS2 SLUS_206.71
//! SHA256 adf4944c5cdac23fcc4e9af9ef3ec1ba6234497e57cec2af2ff1a7a15c62a46f
//! corroborates the class name only, not the PC member layout. Offsets below
//! are byte offsets into the derived object; the base C_actor occupies 0x70.
//! Member names are mafia-re's (c894500 game/actors/C_door.h:97-126); no
//! PS2 member layout is assumed.

use crate::game_collision::{DynamicCollisionKey, DynamicCollisionObject};
use crate::native_transform::{SMatrix, SQuat};
use crate::script_scheduler::ActorReferenceId;
use crate::using_object::{GameItem, UsingObjectRecord};

/// `ACTOR_DOOR` (mafia-re c894500 game/actors/C_actor.h:23), the type word
/// (+0x10) a constructed `C_door` carries.
pub const ACTOR_DOOR: u32 = 6;

/// Actual untouched allocation bytes of one 0x1b8-byte door object.
/// Pointer words overwritten by construction are not promoted into owners.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DoorSeed {
    pub bytes_00_1b7: [u8; 0x1b8],
}

/// `door_flags` (+0x110) bits, mafia-re c894500 game/actors/C_door.h:8-14
/// (`DOORF_*`, names mafia-re's).
pub const DOORF_IN_GAMEINIT: u32 = 0x1;
pub const DOORF_NO_COLL: u32 = 0x2;
pub const DOORF_NO_USE: u32 = 0x4;
pub const DOORF_SILENT: u32 = 0x8;
pub const DOORF_REVERSE: u32 = 0x10;
pub const DOORF_LOCKED: u32 = 0x20;
pub const DOORF_USING: u32 = 0x40;

/// `linked` (+0x114) or `master` (+0x118): the allocation's word until
/// `C_game::Init`'s `ResetLinks` stores NULL, then a door or NULL. An
/// allocation word is never read as a door.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DoorLink {
    Allocation(u32),
    Door(Option<ActorReferenceId>),
}

impl DoorLink {
    /// The door the word names, refusing an unwritten allocation word.
    pub fn door(self) -> Result<Option<ActorReferenceId>, String> {
        match self {
            Self::Door(door) => Ok(door),
            Self::Allocation(word) => Err(format!(
                "door link still holds its allocation word {word:#x} (ResetLinks has not run)"
            )),
        }
    }
}

/// `C_door` after construction, Init, LoadData and GameInit, member by
/// member (mafia-re c894500 game/actors/C_door.h:97-126 names them; offsets
/// are the PC object's). Members the constructor does not store keep their
/// allocation values, decoded from the seed. Floats compare bit for bit.
#[derive(Clone, Debug)]
pub struct DoorState {
    /// +0x70 `state` (an `E_state` once GameInit stored it).
    pub state: u32,
    /// +0x74 `angle`.
    pub angle: f32,
    /// +0x78 `coll`, cleared by the constructor.
    pub coll: DynamicCollisionObject,
    /// +0xc0 `inv_matrix`.
    pub inv_matrix: SMatrix,
    /// +0x100 `rot`, the closed door's world rotation.
    pub rot: SQuat,
    /// +0x110 `door_flags` (`DOORF_*`).
    pub flags: u32,
    /// +0x114 `linked` and +0x118 `master`.
    pub linked: DoorLink,
    pub master: DoorLink,
    /// +0x11c .. +0x164: the mission settings LoadData reads.
    pub passive: u8,
    pub open_away: u8,
    pub reverse: u8,
    pub max_angle: f32,
    pub open: u8,
    pub locked: u8,
    pub open_speed: f32,
    pub close_speed: f32,
    pub open_sound: [u8; 16],
    pub close_sound: [u8; 16],
    pub lock_sound: [u8; 16],
    /// +0x160 `lock_sound_time`.
    pub lock_sound_time: u32,
    /// +0x164 `in_omni_sector`.
    pub in_omni_sector: u8,
    /// +0x168 `normal` and +0x174 `leaf_end`.
    pub normal: [f32; 3],
    pub leaf_end: [f32; 3],
    /// +0x180 `using_object`.
    pub using_object: UsingObjectRecord,
    /// Host state, not a native member, that gates behaviour: a mirror of
    /// whether the session's `C_using_object` lists this door's
    /// `using_object`. GameInit's `AddObject` sets it and the host release's
    /// `DelObject` clears it; a deletion and a second GameInit refuse while
    /// it is set. It could drift only if another path took the entry out of
    /// the list: the session's one `ClearObjects` (`HydrantsAndWheels`,
    /// which refuses a replay) runs before `ActorsGameInit`, and nothing
    /// else removes a door's entry.
    pub using_listed: bool,
    /// Host state, not a native member, that gates behaviour: whether
    /// GameInit stored `normal`. Until then the native member holds the
    /// allocation's leftover memory, which the original reads and uses;
    /// this port refuses a read of it instead (SetState's `open_away`).
    /// Only GameInit sets it; nothing else writes `normal`.
    pub normal_known: bool,
}

impl PartialEq for DoorState {
    fn eq(&self, other: &Self) -> bool {
        let bits3 = |v: [f32; 3]| v.map(f32::to_bits);
        self.state == other.state
            && self.angle.to_bits() == other.angle.to_bits()
            && self.coll == other.coll
            && self.inv_matrix.elements.map(f32::to_bits)
                == other.inv_matrix.elements.map(f32::to_bits)
            && self.rot.wxyz.map(f32::to_bits) == other.rot.wxyz.map(f32::to_bits)
            && self.flags == other.flags
            && self.linked == other.linked
            && self.master == other.master
            && self.passive == other.passive
            && self.open_away == other.open_away
            && self.reverse == other.reverse
            && self.max_angle.to_bits() == other.max_angle.to_bits()
            && self.open == other.open
            && self.locked == other.locked
            && self.open_speed.to_bits() == other.open_speed.to_bits()
            && self.close_speed.to_bits() == other.close_speed.to_bits()
            && self.open_sound == other.open_sound
            && self.close_sound == other.close_sound
            && self.lock_sound == other.lock_sound
            && self.lock_sound_time == other.lock_sound_time
            && self.in_omni_sector == other.in_omni_sector
            && bits3(self.normal) == bits3(other.normal)
            && bits3(self.leaf_end) == bits3(other.leaf_end)
            && self.using_object == other.using_object
            && self.using_listed == other.using_listed
            && self.normal_known == other.normal_known
    }
}

fn seed_word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().expect("door word"))
}

fn seed_float(bytes: &[u8], at: usize) -> f32 {
    f32::from_bits(seed_word(bytes, at))
}

fn seed_vector(bytes: &[u8], at: usize) -> [f32; 3] {
    [0, 4, 8].map(|lane| seed_float(bytes, at + lane))
}

fn seed_name(bytes: &[u8], at: usize) -> [u8; 16] {
    bytes[at..at + 16].try_into().expect("door name")
}

/// The constructor's `strcpy` of a default name into a 16-byte member: the
/// name and its terminator; the bytes after it keep their allocation values.
fn copy_default_name(slot: &mut [u8; 16], name: &[u8]) {
    slot[..name.len()].copy_from_slice(name);
    slot[name.len()] = 0;
}

impl DoorState {
    /// GAME 0x439290 `C_door::C_door` after the base constructor (which the
    /// caller ran, see `ActorWorld::construct_door`), read on the binary:
    /// `coll` cleared (dwords +0x78..+0xc0); the open and close speeds
    /// 0.004f (0x3b83126f); `open_away` 1, `reverse` 0, `max_angle` PI/2f; `open`,
    /// `locked`, `passive` and `in_omni_sector` 0; the three default sound
    /// names copied into the object's own members (+0x130, +0x140, +0x150,
    /// 13 bytes each, the rest keeping the allocation); the using object's
    /// constructor (`matrix`, `frame`, `actor`, `sector` NULL, `scripted`
    /// false) and its item cleared (+0x1a8..+0x1b8). Every other member
    /// keeps its allocation value. `actor` keys the collision object.
    pub(crate) fn construct(seed: &DoorSeed, actor: ActorReferenceId) -> Self {
        let b = &seed.bytes_00_1b7;
        let mut state = Self {
            state: seed_word(b, 0x70),
            angle: seed_float(b, 0x74),
            coll: DynamicCollisionObject::zeroed(DynamicCollisionKey::Actor { actor, slot: 0 }),
            inv_matrix: SMatrix {
                elements: std::array::from_fn(|i| seed_float(b, 0xc0 + 4 * i)),
            },
            rot: SQuat {
                wxyz: std::array::from_fn(|i| seed_float(b, 0x100 + 4 * i)),
            },
            flags: seed_word(b, 0x110),
            linked: DoorLink::Allocation(seed_word(b, 0x114)),
            master: DoorLink::Allocation(seed_word(b, 0x118)),
            passive: 0,
            open_away: 1,
            reverse: 0,
            max_angle: f32::from_bits(0x3fc9_0fdb),
            open: 0,
            locked: 0,
            open_speed: f32::from_bits(0x3b83_126f),
            close_speed: f32::from_bits(0x3b83_126f),
            open_sound: seed_name(b, 0x130),
            close_sound: seed_name(b, 0x140),
            lock_sound: seed_name(b, 0x150),
            lock_sound_time: seed_word(b, 0x160),
            in_omni_sector: 0,
            normal: seed_vector(b, 0x168),
            leaf_end: seed_vector(b, 0x174),
            using_object: UsingObjectRecord {
                pos: seed_vector(b, 0x180),
                radius_sq: seed_float(b, 0x18c),
                matrix: None,
                flags: seed_word(b, 0x194),
                frame: None,
                actor: None,
                sector: None,
                scripted: false,
                item: GameItem::default(),
            },
            using_listed: false,
            normal_known: false,
        };
        copy_default_name(&mut state.open_sound, b"d_woodop.wav");
        copy_default_name(&mut state.close_sound, b"d_woodcl.wav");
        copy_default_name(&mut state.lock_sound, b"d_woodlo.wav");
        state
    }

    /// Open-sound name (+0x130) up to its terminator.
    pub fn open_sound(&self) -> &[u8] {
        nul_terminated(&self.open_sound)
    }

    /// Close-sound name (+0x140) up to its terminator.
    pub fn close_sound(&self) -> &[u8] {
        nul_terminated(&self.close_sound)
    }

    /// Locked-sound name (+0x150) up to its terminator.
    pub fn locked_sound(&self) -> &[u8] {
        nul_terminated(&self.lock_sound)
    }

    /// `door_flags` (+0x110, `DOORF_*`).
    pub fn door_flags(&self) -> u32 {
        self.flags
    }

    /// Whether `linked` (+0x114) and `master` (+0x118) are both NULL.
    pub fn links_null(&self) -> bool {
        self.linked == DoorLink::Door(None) && self.master == DoorLink::Door(None)
    }

    /// Test staging of `door_flags` and nonzero link words.
    #[cfg(test)]
    pub(crate) fn stage_links_for_test(&mut self, flags: u32, linked: u32, master: u32) {
        self.flags = flags;
        self.linked = DoorLink::Allocation(linked);
        self.master = DoorLink::Allocation(master);
    }

    /// Working name for the inline `C_door::ResetLinks` (mafia-re c894500
    /// game/actors/C_door.h:87-94; no out-of-line copy, so no RVA): `Init`
    /// stores NULL to `linked` (+0x114), NULL to `master` (+0x118), then 0
    /// to `door_flags` (+0x110), in that order (GAME 0x5a1adc-0x5a1b14).
    /// The door's GameInit finds its links again.
    pub fn reset_links(&mut self) {
        self.linked = DoorLink::Door(None);
        self.master = DoorLink::Door(None);
        self.flags = 0;
    }

    /// The `E_state` GameInit or SetState stored, `None` while `state`
    /// still holds another word.
    pub fn motion_state(&self) -> Option<DoorMotionState> {
        DoorMotionState::decode(self.state)
    }

    /// Whether this door holds GameInit state a deletion would leave
    /// dangling: its collision object in a grid cell or its using object
    /// listed.
    pub fn holds_game_init_state(&self) -> bool {
        self.coll.in_cell() || self.using_listed
    }
}

fn nul_terminated(slot: &[u8]) -> &[u8] {
    let length = slot
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(slot.len());
    &slot[..length]
}

/// Payload versions admitted by C_door::LoadData. Versions 5-7 populate
/// ascending field prefixes; version 8 populates the full flag/field set.
/// Any other version consumes only its own version word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DoorLoadVersion {
    V5,
    V6,
    V7,
    V8,
    Unknown,
}

impl DoorLoadVersion {
    pub fn decode(word: u32) -> Self {
        match word {
            5 => Self::V5,
            6 => Self::V6,
            7 => Self::V7,
            8 => Self::V8,
            _ => Self::Unknown,
        }
    }
}

/// Original `E_state` door positions (mafia-re 113b5b6
/// `game/actors/C_door.h:13-19`). Discriminants preserve the native
/// declaration order; the script's DOOR_OPEN (see `C_door.h:11-12`) opens a
/// closed door and closes an open one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum DoorMotionState {
    Open = 0,
    Closed = 1,
    Opening = 2,
    Closing = 3,
}

impl DoorMotionState {
    /// The `E_state` a stored word names, if any.
    pub fn decode(word: u32) -> Option<Self> {
        match word {
            0 => Some(Self::Open),
            1 => Some(Self::Closed),
            2 => Some(Self::Opening),
            3 => Some(Self::Closing),
            _ => None,
        }
    }
}

/// Host door control latch with no native counterpart: it stores a state
/// enum, a 0..=1 open amount and a using-object flag. None of its setters
/// is a native body (mafia-re c894500 game/actors/C_door.cpp): GAME
/// 0x43b810 `SetOpenAngle` stores `angle = open * max_angle`, `STATE_OPEN`
/// and turns the frame (:580-586); GAME 0x43bcc0 `ChangeState` erases the
/// collision from the grid on `ACTSTATE_NONE` (:601-611), not a toggle;
/// GAME 0x43add0 `EnableUsingObject` adds or deletes the using object
/// (:404-422). None of them is credited to this latch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DoorControlState {
    state: DoorMotionState,
    open_angle: f32,
    using_enabled: bool,
}

impl DoorControlState {
    /// Host-side neutral default (closed, shut, usable). The native default is
    /// unrecovered: the constructor is only evidenced through the `DoorState`
    /// byte stores above.
    pub fn new() -> Self {
        Self {
            state: DoorMotionState::Closed,
            open_angle: 0.0,
            using_enabled: true,
        }
    }

    /// The state enum store alone. This is not `C_door::SetState`
    /// (GAME 0x439610): that body, over the live actor world, is
    /// [`crate::actor_world::ActorWorld::door_set_state`].
    pub fn set_state(&mut self, state: DoorMotionState, _unknown1: bool, _unknown2: bool) {
        self.state = state;
    }

    /// Original `GetState` read (GAME 0x47b790; `C_door.h:68-71`).
    pub fn state(&self) -> DoorMotionState {
        self.state
    }

    /// Stores the open amount exactly as passed (not `C_door::SetOpenAngle`,
    /// GAME 0x43b810, see the type's doc).
    pub fn set_open_angle(&mut self, open: f32) {
        self.open_angle = open;
    }

    /// The stored open amount.
    pub fn open_angle(&self) -> f32 {
        self.open_angle
    }

    /// Host toggle: open rests shut and shut rests open, with the in-between
    /// directions mirroring each other (not `C_door::ChangeState`, GAME
    /// 0x43bcc0, see the type's doc).
    pub fn change_state(&mut self) {
        self.state = match self.state {
            DoorMotionState::Open => DoorMotionState::Closed,
            DoorMotionState::Closed => DoorMotionState::Open,
            DoorMotionState::Opening => DoorMotionState::Closing,
            DoorMotionState::Closing => DoorMotionState::Opening,
        };
    }

    /// Stores the flag (not `C_door::EnableUsingObject`, GAME 0x43add0, see
    /// the type's doc).
    pub fn enable_using_object(&mut self, enable: bool) {
        self.using_enabled = enable;
    }

    /// The stored using-object flag.
    pub fn using_enabled(&self) -> bool {
        self.using_enabled
    }
}

impl Default for DoorControlState {
    fn default() -> Self {
        Self::new()
    }
}

/// RVA 0x39390, VA 0x439390 (`C_door::~C_door`, mafia-re c894500
/// `game/actors/C_door.cpp:39-41`).
///
/// The declared destructor body is empty (the compiler emits only the vtable
/// reset before `C_actor::~C_actor()` runs in the caller's destruction chain).
pub fn door_destructor_empty() {}

/// Working-name projection of `C_door::ResetUnknown110` (mafia-re fe7e746
/// `game/actors/C_door.h:49-55`: `unknown_114/118/110 = 0`, invoked by
/// `C_game::Init`). No standalone GAME entry exists for the three stores, so
/// no RVA is claimed here.
impl DoorState {
    pub fn reset_unknown110(&mut self) {
        self.flags = 0;
        self.linked = DoorLink::Door(None);
        self.master = DoorLink::Door(None);
    }

    /// Working-name read of the `locked` byte at +0x125 (mafia-re fe7e746
    /// `game/actors/C_door.h:57-65`: `DOOR_LOCK`'s flag). The script path
    /// writes the byte in place and no standalone FUNCTION copy exists, so no
    /// RVA is claimed here.
    pub fn is_locked(&self) -> bool {
        self.locked != 0
    }

    /// Working-name store of the `locked` byte at +0x125. Same ownership note
    /// as [`DoorState::is_locked`].
    pub fn set_locked(&mut self, locked: bool) {
        self.locked = u8::from(locked);
    }
}

/// RVA 0x3bab0, VA 0x43bab0 (`C_door::GetBoundPoints2D`, mafia-re c894500
/// `game/actors/C_door.cpp:590-598`).
///
/// Transforms `door.leaf_end` (+0x174) by `frame->GetMatrix()` when the door's
/// frame is present (`leaf_end * frame->GetMatrix()`), appends the XZ world
/// projection `[v.x, v.z]` to `points`, and returns `true`. Returns `false`
/// without mutating `points` when `frame_world_matrix` is `None` (native
/// `!frame`). Matches the native body where the second `I3D_frame*` parameter
/// is ignored.
pub fn door_get_bound_points_2d(
    door: &DoorState,
    frame_world_matrix: Option<&SMatrix>,
    points: &mut Vec<[f32; 2]>,
) -> bool {
    let matrix = match frame_world_matrix {
        Some(matrix) => matrix,
        None => return false,
    };
    let world = matrix.transform_point(door.leaf_end);
    points.push([world[0], world[2]]);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn actor() -> ActorReferenceId {
        ActorReferenceId::scoped(7, 1)
    }

    fn constructed() -> DoorState {
        DoorState::construct(
            &DoorSeed {
                bytes_00_1b7: [0xaa; 0x1b8],
            },
            actor(),
        )
    }

    #[test]
    fn reset_links_clears_both_links_and_the_flags_only() {
        let mut state = constructed();
        assert_eq!(state.linked, DoorLink::Allocation(0xaaaa_aaaa));
        assert!(state.linked.door().is_err());
        state.reset_links();
        assert_eq!(state.door_flags(), 0);
        assert!(state.links_null());
        assert_eq!(state.linked.door(), Ok(None));
        assert_eq!(state.passive, 0);
    }

    #[test]
    fn constructor_stores_exact_members_and_keeps_the_allocation_elsewhere() {
        // GAME 0x439290, read on the binary.
        let state = constructed();
        assert_eq!(
            state.coll,
            DynamicCollisionObject::zeroed(DynamicCollisionKey::Actor {
                actor: actor(),
                slot: 0
            })
        );
        assert_eq!(state.open_speed.to_bits(), 0x3b83126f);
        assert_eq!(state.close_speed.to_bits(), 0x3b83126f);
        assert_eq!(state.open_away, 1);
        assert_eq!(state.reverse, 0);
        assert_eq!(state.max_angle.to_bits(), 0x3fc90fdb);
        assert_eq!((state.open, state.locked, state.passive), (0, 0, 0));
        assert_eq!(state.in_omni_sector, 0);
        assert_eq!(state.using_object.matrix, None);
        assert_eq!(state.using_object.frame, None);
        assert_eq!(state.using_object.actor, None);
        assert_eq!(state.using_object.sector, None);
        assert!(!state.using_object.scripted);
        assert_eq!(state.using_object.item, GameItem::default());
        // Untouched allocation survives outside the constructor writes.
        assert_eq!(state.state, 0xaaaa_aaaa);
        assert_eq!(state.angle.to_bits(), 0xaaaa_aaaa);
        assert_eq!(state.flags, 0xaaaa_aaaa);
        assert_eq!(state.lock_sound_time, 0xaaaa_aaaa);
        assert_eq!(state.normal.map(f32::to_bits), [0xaaaa_aaaa; 3]);
        assert_eq!(state.using_object.radius_sq.to_bits(), 0xaaaa_aaaa);
        assert_eq!(state.using_object.flags, 0xaaaa_aaaa);
        assert!(!state.holds_game_init_state());
    }

    #[test]
    fn constructor_copies_the_default_names_into_the_object() {
        // The strcpy writes 12 characters and the terminator; bytes 13..16
        // of each member keep the allocation.
        let state = constructed();
        assert_eq!(state.open_sound(), b"d_woodop.wav");
        assert_eq!(state.close_sound(), b"d_woodcl.wav");
        assert_eq!(state.locked_sound(), b"d_woodlo.wav");
        assert_eq!(state.open_sound[12], 0);
        assert_eq!(&state.open_sound[13..], &[0xaa; 3]);
        assert_eq!(&state.lock_sound[13..], &[0xaa; 3]);
    }

    #[test]
    fn motion_state_decodes_the_four_states_only() {
        assert_eq!(DoorMotionState::decode(0), Some(DoorMotionState::Open));
        assert_eq!(DoorMotionState::decode(1), Some(DoorMotionState::Closed));
        assert_eq!(DoorMotionState::decode(2), Some(DoorMotionState::Opening));
        assert_eq!(DoorMotionState::decode(3), Some(DoorMotionState::Closing));
        assert_eq!(DoorMotionState::decode(4), None);
        assert_eq!(constructed().motion_state(), None);
    }

    #[test]
    fn load_version_decodes_known_and_unknown_words() {
        assert_eq!(DoorLoadVersion::decode(5), DoorLoadVersion::V5);
        assert_eq!(DoorLoadVersion::decode(6), DoorLoadVersion::V6);
        assert_eq!(DoorLoadVersion::decode(7), DoorLoadVersion::V7);
        assert_eq!(DoorLoadVersion::decode(8), DoorLoadVersion::V8);
        assert_eq!(DoorLoadVersion::decode(0), DoorLoadVersion::Unknown);
        assert_eq!(DoorLoadVersion::decode(9), DoorLoadVersion::Unknown);
        assert_eq!(DoorLoadVersion::decode(u32::MAX), DoorLoadVersion::Unknown);
    }

    #[test]
    fn control_state_machine_stores_enum_and_angle() {
        // Host latch: keeps the E_state enum and the 0..=1 amount.
        let mut control = DoorControlState::new();
        assert_eq!(control.state(), DoorMotionState::Closed);
        assert_eq!(control.open_angle(), 0.0);
        assert!(control.using_enabled());
        control.set_state(DoorMotionState::Opening, false, false);
        assert_eq!(control.state(), DoorMotionState::Opening);
        control.set_open_angle(0.25);
        assert_eq!(control.open_angle(), 0.25);
        control.set_state(DoorMotionState::Open, true, false);
        assert_eq!(control.state(), DoorMotionState::Open);
    }

    #[test]
    fn control_change_state_toggles_round_trip() {
        // Host toggle: a closed door opens and an open one closes.
        let mut control = DoorControlState::new();
        control.change_state();
        assert_eq!(control.state(), DoorMotionState::Open);
        control.change_state();
        assert_eq!(control.state(), DoorMotionState::Closed);
        control.set_state(DoorMotionState::Opening, false, false);
        control.change_state();
        assert_eq!(control.state(), DoorMotionState::Closing);
        control.change_state();
        assert_eq!(control.state(), DoorMotionState::Opening);
    }

    #[test]
    fn control_using_flag_stores_enable() {
        // Host latch round-trip.
        let mut control = DoorControlState::new();
        control.enable_using_object(false);
        assert!(!control.using_enabled());
        control.enable_using_object(true);
        assert!(control.using_enabled());
    }

    #[test]
    fn door_destructor_empty_rva_39390_is_noop() {
        // FUNCTION: GAME 0x439390 (VA 0x439390), mafia-re fe7e746
        // game/actors/C_door.cpp:15-19: empty destructor body, no stores.
        let before = constructed();
        door_destructor_empty();
        assert_eq!(constructed(), before);
    }

    #[test]
    fn reset_unknown110_zeroes_three_words() {
        // Working name: C_door::ResetUnknown110 (mafia-re fe7e746
        // game/actors/C_door.h:49-55) has no standalone GAME entry.
        let mut state = constructed();
        state.reset_unknown110();
        assert_eq!(state.flags, 0);
        assert!(state.links_null());
        // Neighbouring constructor members survive the reset.
        assert_eq!(state.open_speed.to_bits(), 0x3b83126f);
    }

    #[test]
    fn locked_flag_round_trips() {
        // Working name: +0x125 locked byte (mafia-re fe7e746
        // game/actors/C_door.h:57-65), written in place by the script path.
        let mut state = constructed();
        assert!(!state.is_locked());
        state.set_locked(true);
        assert!(state.is_locked());
        assert_eq!(state.locked, 1);
        state.set_locked(false);
        assert!(!state.is_locked());
    }

    #[test]
    fn door_bound_points_rva_3bab0_transforms_leaf_end_to_xz() {
        // FUNCTION: GAME 0x43bab0 (RVA 0x3bab0), mafia-re c894500
        // game/actors/C_door.cpp:590-598.
        let mut state = constructed();
        state.leaf_end = [1.5, 2.0, -0.75];

        // Null frame returns false and leaves points untouched.
        let mut points = vec![[9.0, 8.0]];
        assert!(!door_get_bound_points_2d(&state, None, &mut points));
        assert_eq!(points, vec![[9.0, 8.0]]);

        // Identity matrix pushes [leaf_end.x, leaf_end.z] directly.
        let identity = SMatrix::identity();
        assert!(door_get_bound_points_2d(
            &state,
            Some(&identity),
            &mut points
        ));
        assert_eq!(points, vec![[9.0, 8.0], [1.5, -0.75]]);

        // 90-degree Y rotation + translation: row-vector * row-major matrix.
        // row0 = (0, 0, -1, 0), row1 = (0, 1, 0, 0), row2 = (1, 0, 0, 0), row3 = (10, 20, 30, 1)
        // v = (1.5, 2.0, -0.75) -> x' = -0.75 + 10 = 9.25, z' = -1.5 + 30 = 28.5
        let rot_translate = SMatrix {
            elements: [
                0.0, 0.0, -1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 10.0, 20.0, 30.0, 1.0,
            ],
        };
        let mut transformed = Vec::new();
        assert!(door_get_bound_points_2d(
            &state,
            Some(&rot_translate),
            &mut transformed
        ));
        assert_eq!(transformed.len(), 1);
        assert_eq!(transformed[0][0].to_bits(), 9.25f32.to_bits());
        assert_eq!(transformed[0][1].to_bits(), 28.5f32.to_bits());
    }
}
